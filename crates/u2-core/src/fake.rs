use std::collections::VecDeque;
use std::io;
use std::time::Duration;

use crate::protocol::{
    ANSWER_PAD, CMD_COMMIT, CMD_GET_THEME, CMD_INFO, CMD_READ, CMD_REPORT, CMD_SET_THEME,
    CMD_WRITE, COMMIT_KEY, PadStatus, QUERY_PAD, QUERY_VERSION, REPORT_SIZE, crc16,
};
use crate::transport::Transport;

pub struct Fake {
    pub cfg: Vec<u8>,
    pending: Vec<u8>,
    pub firmware: u16,
    pub beta: u8,
    pub report_pid: u16,
    pub theme: u8,
    pub edition: u8,
    pub pad: Option<PadStatus>,
    pub drop: usize,
    pub silent: Vec<u16>,
    pub corrupt_commit: bool,
    pub reports_on: bool,
    pub log: Vec<(u16, u16, u16, u32)>,
    queue: VecDeque<Vec<u8>>,
}

impl Fake {
    pub fn new(cfg: Vec<u8>) -> Self {
        Fake {
            pending: cfg.clone(),
            cfg,
            firmware: 110,
            beta: 0,
            report_pid: 0x6012,
            theme: 2,
            edition: 3,
            pad: None,
            drop: 0,
            silent: Vec::new(),
            corrupt_commit: false,
            reports_on: true,
            log: Vec::new(),
            queue: VecDeque::new(),
        }
    }

    fn push(&mut self, bytes: &[u8]) {
        let mut r = bytes.to_vec();
        r.resize(REPORT_SIZE, 0);
        self.queue.push_back(r);
    }

    fn reply(&mut self, cmd: u16, data: &[u8], length: usize, total: u32, offset: u32) {
        let mut r = vec![0x02, 0x04];
        r.extend_from_slice(&4u16.to_le_bytes());
        r.extend_from_slice(&cmd.to_le_bytes());
        r.extend_from_slice(&(length as u16).to_le_bytes());
        r.extend_from_slice(&crc16(data).to_le_bytes());
        r.extend_from_slice(&total.to_le_bytes());
        r.extend_from_slice(&offset.to_le_bytes());
        r.extend_from_slice(data);
        self.push(&r);
    }

    fn handle(&mut self, pkt: &[u8]) {
        if pkt.starts_with(QUERY_VERSION) {
            let [lo, hi] = self.firmware.to_le_bytes();
            self.push(&[0x02, 0x22, lo, hi, self.beta, 0, self.edition]);
            return;
        }
        if pkt.starts_with(QUERY_PAD) {
            if let Some(p) = self.pad {
                let [lo, hi] = p.firmware.to_le_bytes();
                let mut r = ANSWER_PAD.to_vec();
                r.resize(18, 0);
                r.extend_from_slice(&[p.battery, lo, hi, 0, 0, p.edition]);
                self.push(&r);
            }
            return;
        }
        if pkt.len() < 18 || pkt[..2] != [0x81, 0x04] {
            return;
        }
        let u16_at = |at: usize| u16::from_le_bytes([pkt[at], pkt[at + 1]]);
        let u32_at =
            |at: usize| u32::from_le_bytes([pkt[at], pkt[at + 1], pkt[at + 2], pkt[at + 3]]);
        let (cmd, sub, length, total, off) =
            (u16_at(2), u16_at(4), u16_at(6), u32_at(10), u32_at(14));
        self.log.push((cmd, sub, length, off));
        if self.drop > 0 {
            self.drop -= 1;
            return;
        }
        if self.silent.contains(&cmd) {
            return;
        }
        let (start, len) = (off as usize, usize::from(length));
        match cmd {
            CMD_INFO => {
                let mut body = [0u8; 8];
                body[..2].copy_from_slice(&self.firmware.to_le_bytes());
                body[2] = self.beta;
                body[4..6].copy_from_slice(&self.report_pid.to_le_bytes());
                self.reply(cmd, &body, 8, 0, 0);
            }
            CMD_READ => {
                let end = (start + len).min(self.cfg.len());
                let data = self.cfg[start.min(end)..end].to_vec();
                self.reply(cmd, &data, data.len(), total, off);
            }
            CMD_WRITE => {
                let data = pkt[18..18 + len].to_vec();
                self.pending[start..start + len].copy_from_slice(&data);
                self.reply(cmd, &[], len, total, off);
            }
            CMD_COMMIT if sub == COMMIT_KEY => {
                self.cfg = self.pending.clone();
                if self.corrupt_commit {
                    self.cfg[100] ^= 0xFF;
                }
                self.reply(cmd, &[], 0, 0, 0);
            }
            CMD_REPORT => {
                self.reports_on = sub == 1;
                self.reply(cmd, &[], 0, 0, 0);
            }
            CMD_SET_THEME => {
                self.theme = sub as u8;
                self.reply(cmd, &[], 0, 0, 0);
            }
            CMD_GET_THEME => {
                let theme = [self.theme];
                self.reply(cmd, &theme, 1, 0, 0);
            }
            _ => {}
        }
    }
}

impl Transport for Fake {
    fn send(&mut self, report: &[u8; REPORT_SIZE]) -> io::Result<()> {
        self.handle(report);
        Ok(())
    }

    fn recv(&mut self, _timeout: Duration) -> io::Result<Option<Vec<u8>>> {
        Ok(self.queue.pop_front())
    }
}
