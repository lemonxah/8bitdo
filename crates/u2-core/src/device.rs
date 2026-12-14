use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::discovery::{ConfigInterface, Roots};
use crate::error::{Error, Result};
use crate::protocol::{
    ANSWER_INFO, ANSWER_PAD, ANSWER_VERSION, CFG_SIZE, CHUNK, CMD_COMMIT, CMD_GET_THEME, CMD_KEYS,
    CMD_PAD_CONNECTED, CMD_READ, CMD_REPORT, CMD_RUMBLE, CMD_SET_THEME, CMD_WRITE, COMMIT_KEY,
    Info, Keys, PadStatus, QUERY_INFO, QUERY_PAD, QUERY_VERSION, Reply, Request, Theme, pad_query,
    parse_info, parse_pad, parse_reply, rumble_request,
};
use crate::transport::{Hidraw, Transport};

pub const RETRIES: u32 = 30;
const ANSWER_WAIT: Duration = Duration::from_millis(500);
const PAD_WAIT: Duration = Duration::from_millis(250);
const RUMBLE_WAIT: Duration = Duration::from_millis(60);
const DRAIN_WAIT: Duration = Duration::from_millis(20);
const SAVE_WAIT: Duration = Duration::from_secs(3);
const COMMIT_DELAY: Duration = Duration::from_millis(100);

pub struct Device<T: Transport = Hidraw> {
    transport: T,
    pub path: PathBuf,
    pub pid: u16,
    pub warning: Option<String>,
}

impl Device<Hidraw> {
    pub fn open(path: Option<&Path>) -> Result<Self> {
        Self::open_with(&Roots::default(), path)
    }

    pub fn open_with(roots: &Roots, path: Option<&Path>) -> Result<Self> {
        let found = roots.find_devices();
        let iface = match path {
            Some(p) => found
                .into_iter()
                .find(|d| d.hidraw == p)
                .unwrap_or_else(|| ConfigInterface {
                    hidraw: p.to_path_buf(),
                    pid: 0,
                    usb_dir: None,
                }),
            None => found.into_iter().next().ok_or(Error::NotFound)?,
        };
        let mut warning = None;
        let input = iface
            .usb_dir
            .as_deref()
            .and_then(|u| roots.find_input_node(u))
            .and_then(|node| {
                Hidraw::open_input(&node)
                    .map_err(|e| {
                        warning = Some(format!(
                            "cannot open {} ({e}); the controller may not answer",
                            node.display()
                        ))
                    })
                    .ok()
            });
        let transport = Hidraw::open(&iface.hidraw, input).map_err(|e| match e.kind() {
            io::ErrorKind::PermissionDenied => Error::Permission(iface.hidraw.clone()),
            _ => Error::Io(e),
        })?;
        let mut dev = Device::new(transport, iface.hidraw, iface.pid)?;
        dev.warning = warning;
        Ok(dev)
    }
}

impl<T: Transport> Device<T> {
    pub fn new(transport: T, path: PathBuf, pid: u16) -> Result<Self> {
        let mut dev = Device {
            transport,
            path,
            pid,
            warning: None,
        };
        dev.drain()?;
        Ok(dev)
    }

    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    fn drain(&mut self) -> Result<()> {
        while self.transport.recv(DRAIN_WAIT)?.is_some() {}
        Ok(())
    }

    fn send(&mut self, req: Request) -> Result<()> {
        self.transport.send(&req.build())?;
        Ok(())
    }

    fn wait_for<F: FnMut(Vec<u8>) -> Option<R>, R>(
        &mut self,
        timeout: Duration,
        mut accept: F,
    ) -> Result<Option<R>> {
        let end = Instant::now() + timeout;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            match self.transport.recv(left)? {
                None => return Ok(None),
                Some(report) => {
                    if let Some(r) = accept(report) {
                        return Ok(Some(r));
                    }
                }
            }
        }
    }

    fn recv(&mut self, cmd: u16, timeout: Duration) -> Result<Option<Reply>> {
        self.wait_for(timeout, |report| parse_reply(&report, cmd))
    }

    pub fn query(&mut self, raw: &[u8], want: &[u8], timeout: Duration) -> Result<Option<Vec<u8>>> {
        self.drain()?;
        self.transport.send(&pad_query(raw))?;
        self.wait_for(timeout, |report| report.starts_with(want).then_some(report))
    }

    pub fn info(&mut self) -> Result<Option<Info>> {
        Ok(self
            .query(QUERY_INFO, ANSWER_INFO, ANSWER_WAIT)?
            .and_then(|r| parse_info(&r)))
    }

    pub fn edition(&mut self) -> Result<Option<u8>> {
        Ok(self
            .query(QUERY_VERSION, ANSWER_VERSION, ANSWER_WAIT)?
            .and_then(|r| r.get(6).copied()))
    }

    pub fn pad_status(&mut self) -> Result<Option<PadStatus>> {
        Ok(self
            .query(QUERY_PAD, ANSWER_PAD, PAD_WAIT)?
            .and_then(|r| parse_pad(&r)))
    }

    pub fn pad_connected(&mut self) -> Result<Option<bool>> {
        self.drain()?;
        self.send(Request::new(CMD_PAD_CONNECTED))?;
        Ok(self
            .recv(CMD_PAD_CONNECTED, PAD_WAIT)?
            .filter(|r| r.length > 0)
            .and_then(|r| r.data.first().map(|&b| b == 1)))
    }

    pub fn keys(&mut self) -> Result<Option<Keys>> {
        self.send(Request::new(CMD_KEYS).subcommand(COMMIT_KEY).no_crc())?;
        Ok(self
            .recv(CMD_KEYS, PAD_WAIT)?
            .filter(|r| r.length >= 10)
            .and_then(|r| Keys::parse(&r.data[..r.length.min(r.data.len())])))
    }

    pub fn rumble(&mut self, left: u8, right: u8, millis: u16) -> Result<()> {
        self.transport.send(&rumble_request(left, right, millis))?;
        self.recv(CMD_RUMBLE, RUMBLE_WAIT)?;
        Ok(())
    }

    pub fn report(&mut self, on: bool) -> Result<()> {
        self.send(Request::new(CMD_REPORT).subcommand(u16::from(on)).no_crc())?;
        self.recv(CMD_REPORT, ANSWER_WAIT)?;
        Ok(())
    }

    pub fn theme(&mut self) -> Result<Option<u8>> {
        self.send(Request::new(CMD_GET_THEME))?;
        Ok(self
            .recv(CMD_GET_THEME, ANSWER_WAIT)?
            .filter(|r| r.length > 0)
            .and_then(|r| r.data.first().copied()))
    }

    pub fn set_theme(&mut self, theme: Theme) -> Result<()> {
        self.send(Request::new(CMD_SET_THEME).subcommand(theme.code()))?;
        self.recv(CMD_SET_THEME, ANSWER_WAIT)?
            .map(|_| ())
            .ok_or(Error::ThemeUnconfirmed)
    }

    pub fn current_slot(&mut self) -> Result<Option<u16>> {
        self.send(Request::new(CMD_READ).length(20).at(20, 0))?;
        Ok(self
            .recv(CMD_READ, ANSWER_WAIT)?
            .filter(|r| r.length >= 20 && r.data.len() >= 20)
            .map(|r| u16::from_le_bytes([r.data[18], r.data[19]])))
    }

    pub fn read_config(&mut self) -> Result<Vec<u8>> {
        let mut buf = Vec::with_capacity(CFG_SIZE + CHUNK);
        let mut tries = 0;
        while buf.len() < CFG_SIZE {
            let n = CHUNK.min(CFG_SIZE - buf.len());
            self.send(Request::new(CMD_READ).length(n).at(CFG_SIZE, buf.len()))?;
            match self.recv(CMD_READ, ANSWER_WAIT)? {
                Some(r) if r.length > 0 && !r.data.is_empty() => {
                    tries = 0;
                    buf.extend_from_slice(&r.data);
                }
                _ => {
                    tries += 1;
                    if tries >= RETRIES {
                        return Err(Error::ReadFailed(buf.len()));
                    }
                }
            }
        }
        buf.truncate(CFG_SIZE);
        Ok(buf)
    }

    fn write_chunks(&mut self, data: &[u8], span: Range<usize>) -> Result<()> {
        let (mut off, mut tries) = (span.start, 0);
        while off < span.end {
            let end = (off + CHUNK).min(span.end);
            self.send(
                Request::new(CMD_WRITE)
                    .data(&data[off..end])
                    .at(CFG_SIZE, off),
            )?;
            match self.recv(CMD_WRITE, ANSWER_WAIT)? {
                Some(r) if r.length > 0 => {
                    tries = 0;
                    off += r.length;
                }
                _ => {
                    tries += 1;
                    if tries >= RETRIES {
                        return Err(Error::WriteFailed(off));
                    }
                }
            }
        }
        sleep(COMMIT_DELAY);
        self.send(Request::new(CMD_COMMIT).subcommand(COMMIT_KEY).no_crc())?;
        self.recv(CMD_COMMIT, SAVE_WAIT)?
            .map(|_| ())
            .ok_or(Error::SaveUnconfirmed)
    }

    pub fn write_config(&mut self, data: &[u8], span: Option<Range<usize>>) -> Result<()> {
        if data.len() != CFG_SIZE {
            return Err(Error::RecordSize(data.len()));
        }
        let span = span.unwrap_or(0..CFG_SIZE);
        if span.start >= span.end || span.end > CFG_SIZE {
            return Err(Error::Field {
                path: "span".into(),
                message: format!("{span:?} is not inside the record"),
            });
        }
        self.report(false)?;
        let written = self.write_chunks(data, span);
        let restored = self.report(true);
        written.and(restored)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::Fake;
    use crate::protocol::{CMD_INFO, PID_DONGLE};
    use crate::record;

    fn sample() -> Vec<u8> {
        (0..CFG_SIZE).map(|i| (i * 7 % 251) as u8).collect()
    }

    fn open(fake: Fake) -> Device<Fake> {
        Device::new(fake, PathBuf::from("/dev/hidraw-fake"), PID_DONGLE).unwrap()
    }

    #[test]
    fn info_edition_and_slot() {
        let mut cfg = sample();
        cfg[18..20].copy_from_slice(&1u16.to_le_bytes());
        let mut dev = open(Fake::new(cfg));
        assert_eq!(
            dev.info().unwrap(),
            Some(Info {
                firmware: 110,
                beta: 0,
                device_pid: 0x6012
            })
        );
        assert_eq!(dev.edition().unwrap(), Some(3));
        assert_eq!(dev.current_slot().unwrap(), Some(1));
    }

    #[test]
    fn pad_status_through_the_dongle() {
        let mut fake = Fake::new(sample());
        fake.pad = Some(PadStatus {
            battery: 87,
            firmware: 110,
            edition: 3,
        });
        let mut dev = open(fake);
        assert_eq!(
            dev.pad_status().unwrap(),
            Some(PadStatus {
                battery: 87,
                firmware: 110,
                edition: 3
            })
        );
        dev.transport_mut().pad = None;
        assert_eq!(dev.pad_status().unwrap(), None);
    }

    #[test]
    fn reads_the_whole_record_in_chunks() {
        let cfg = sample();
        let mut dev = open(Fake::new(cfg.clone()));
        assert_eq!(dev.read_config().unwrap(), cfg);
        let reads: Vec<u32> = dev
            .transport_mut()
            .log
            .iter()
            .filter(|l| l.0 == CMD_READ)
            .map(|l| l.3)
            .collect();
        assert_eq!(reads.len(), CFG_SIZE.div_ceil(CHUNK));
        assert_eq!(reads[1], CHUNK as u32);
    }

    #[test]
    fn lost_answers_are_retried() {
        let cfg = sample();
        let mut fake = Fake::new(cfg.clone());
        fake.drop = 5;
        let mut dev = open(fake);
        assert_eq!(dev.read_config().unwrap(), cfg);
    }

    #[test]
    fn read_gives_up_after_the_retries() {
        let mut fake = Fake::new(sample());
        fake.silent.push(CMD_READ);
        let mut dev = open(fake);
        assert!(matches!(dev.read_config(), Err(Error::ReadFailed(0))));
    }

    #[test]
    fn write_commits_with_reports_off_and_back_on() {
        let base = sample();
        let mut dev = open(Fake::new(base.clone()));
        let mut doc = record::decode(&base).unwrap();
        doc["slots"][0]["led_hotwheel"]["speed"] = 3.into();
        let (new, _) = record::encode(&doc, &base).unwrap();
        dev.write_config(&new, None).unwrap();
        assert_eq!(dev.read_config().unwrap(), new);
        let cmds: Vec<(u16, u16)> = dev.transport_mut().log.iter().map(|l| (l.0, l.1)).collect();
        assert_eq!(cmds.first(), Some(&(CMD_REPORT, 0)));
        let commit = cmds
            .iter()
            .position(|c| *c == (CMD_COMMIT, COMMIT_KEY))
            .unwrap();
        assert_eq!(cmds[commit + 1], (CMD_REPORT, 1));
        assert!(dev.transport_mut().reports_on);
    }

    #[test]
    fn partial_write_sends_only_the_span() {
        let base = sample();
        let mut dev = open(Fake::new(base.clone()));
        let mut new = base.clone();
        new[1250] ^= 0xFF;
        dev.write_config(&new, record::changed_span(&base, &new))
            .unwrap();
        let writes: Vec<(u16, u32)> = dev
            .transport_mut()
            .log
            .iter()
            .filter(|l| l.0 == CMD_WRITE)
            .map(|l| (l.2, l.3))
            .collect();
        assert_eq!(writes, [(1, 1250)]);
        assert_eq!(dev.read_config().unwrap(), new);
    }

    #[test]
    fn unconfirmed_save_is_an_error_and_reports_come_back() {
        let mut fake = Fake::new(sample());
        fake.silent.push(CMD_COMMIT);
        let mut dev = open(fake);
        let data = sample();
        assert!(matches!(
            dev.write_config(&data, None),
            Err(Error::SaveUnconfirmed)
        ));
        assert!(dev.transport_mut().reports_on);
    }

    #[test]
    fn verify_catches_a_corrupted_save() {
        let base = sample();
        let mut fake = Fake::new(base.clone());
        fake.corrupt_commit = true;
        let mut dev = open(fake);
        dev.write_config(&base, None).unwrap();
        assert!(!record::same(&base, &dev.read_config().unwrap(), None));
    }

    #[test]
    fn theme_get_and_set() {
        let mut dev = open(Fake::new(sample()));
        assert_eq!(dev.theme().unwrap(), Some(2));
        dev.set_theme(Theme::Hotwheel).unwrap();
        assert_eq!(
            dev.theme().unwrap().and_then(Theme::from_code),
            Some(Theme::Hotwheel)
        );
        dev.transport_mut().silent.push(CMD_SET_THEME);
        assert!(matches!(
            dev.set_theme(Theme::Off),
            Err(Error::ThemeUnconfirmed)
        ));
    }

    #[test]
    fn no_info_answer() {
        let mut fake = Fake::new(sample());
        fake.silent.push(CMD_INFO);
        let mut dev = open(fake);
        assert_eq!(dev.info().unwrap(), None);
    }

    #[test]
    fn wrong_record_size_is_refused() {
        let mut dev = open(Fake::new(sample()));
        assert!(matches!(
            dev.write_config(&[0; 10], None),
            Err(Error::RecordSize(10))
        ));
    }
}
