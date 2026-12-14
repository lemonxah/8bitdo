pub const VID: u16 = 0x2DC8;
pub const PID_WIRED: u16 = 0x310B;
pub const PID_ULTIMATE2: u16 = 0x6012;
pub const PID_DONGLE: u16 = 0x6013;
pub const PID_24G_IDLE: u16 = 0x3109;

pub const CFG_SIZE: usize = 1592;
pub const CHUNK: usize = 45;
pub const REPORT_SIZE: usize = 64;
const HEADER: usize = 18;

pub const CMD_WRITE: u16 = 1;
pub const CMD_READ: u16 = 2;
pub const CMD_KEYS: u16 = 3;
pub const CMD_COMMIT: u16 = 6;
pub const CMD_RUMBLE: u16 = 8;
pub const CMD_REPORT: u16 = 7;
pub const CMD_SET_THEME: u16 = 0x40;
pub const CMD_GET_THEME: u16 = 0x41;
pub const CMD_INFO: u16 = 0x0100;
pub const CMD_PAD_CONNECTED: u16 = 0x0120;
pub const COMMIT_KEY: u16 = 0x123;

pub const QUERY_INFO: &[u8] = &[0x81, 0x04, 0x00, 0x01];
pub const ANSWER_INFO: &[u8] = &[0x02, 0x04, 0x04, 0x00, 0x00, 0x01];
pub const QUERY_VERSION: &[u8] = &[0x81, 0x05, 0x00, 0x21, 0x01];
pub const ANSWER_VERSION: &[u8] = &[0x02, 0x22];
pub const QUERY_PAD: &[u8] = &[0x81, 0x04, 0x21, 0x01, 0x00, 0x00, 0x06];
pub const ANSWER_PAD: &[u8] = &[0x02, 0x04, 0x04, 0x00, 0x21, 0x01];

pub fn product_name(pid: u16) -> &'static str {
    match pid {
        PID_WIRED => "XInput",
        PID_ULTIMATE2 => "Ultimate 2",
        PID_DONGLE => "2.4G dongle",
        _ => "?",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Dynamic,
    Hotwheel,
    Custom,
    Off,
}

impl Theme {
    pub const ALL: [Theme; 4] = [Theme::Dynamic, Theme::Hotwheel, Theme::Custom, Theme::Off];

    pub fn code(self) -> u16 {
        match self {
            Theme::Dynamic => 2,
            Theme::Hotwheel => 3,
            Theme::Custom => 4,
            Theme::Off => 5,
        }
    }

    pub fn from_code(code: u8) -> Option<Theme> {
        Theme::ALL.into_iter().find(|t| t.code() == u16::from(code))
    }

    pub fn name(self) -> &'static str {
        match self {
            Theme::Dynamic => "dynamic",
            Theme::Hotwheel => "hotwheel",
            Theme::Custom => "custom",
            Theme::Off => "off",
        }
    }

    pub fn from_name(name: &str) -> Option<Theme> {
        Theme::ALL.into_iter().find(|t| t.name() == name)
    }
}

pub fn crc16(data: &[u8]) -> u16 {
    let mut c: u16 = 0xFFFF;
    for &byte in data {
        let mut b = byte;
        for _ in 0..8 {
            c = (c >> 1)
                ^ if (c ^ u16::from(b)) & 1 != 0 {
                    0xA001
                } else {
                    0
                };
            b >>= 1;
        }
    }
    c
}

#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    pub cmd: u16,
    pub sub: u16,
    pub data: &'a [u8],
    pub length: usize,
    pub total: u32,
    pub offset: u32,
    pub with_crc: bool,
}

impl<'a> Request<'a> {
    pub fn new(cmd: u16) -> Self {
        Request {
            cmd,
            sub: 0,
            data: &[],
            length: 0,
            total: 0,
            offset: 0,
            with_crc: true,
        }
    }

    pub fn subcommand(mut self, sub: u16) -> Self {
        self.sub = sub;
        self
    }

    pub fn data(mut self, data: &'a [u8]) -> Self {
        self.data = data;
        self.length = self.length.max(data.len());
        self
    }

    pub fn length(mut self, length: usize) -> Self {
        self.length = length.max(self.data.len());
        self
    }

    pub fn at(mut self, total: usize, offset: usize) -> Self {
        self.total = total as u32;
        self.offset = offset as u32;
        self
    }

    pub fn no_crc(mut self) -> Self {
        self.with_crc = false;
        self
    }

    pub fn build(&self) -> [u8; REPORT_SIZE] {
        assert!(
            2 + 16 + self.length <= REPORT_SIZE,
            "request payload of {} bytes does not fit a report",
            self.length
        );
        let mut payload = [0u8; REPORT_SIZE];
        payload[..self.data.len()].copy_from_slice(self.data);
        let payload = &payload[..self.length];
        let crc = if self.with_crc { crc16(payload) } else { 0 };
        let mut pkt = [0u8; REPORT_SIZE];
        pkt[0] = 0x81;
        pkt[1] = 0x04;
        pkt[2..4].copy_from_slice(&self.cmd.to_le_bytes());
        pkt[4..6].copy_from_slice(&self.sub.to_le_bytes());
        pkt[6..8].copy_from_slice(&(self.length as u16).to_le_bytes());
        pkt[8..10].copy_from_slice(&crc.to_le_bytes());
        pkt[10..14].copy_from_slice(&self.total.to_le_bytes());
        pkt[14..18].copy_from_slice(&self.offset.to_le_bytes());
        pkt[HEADER..HEADER + self.length].copy_from_slice(payload);
        pkt
    }
}

pub fn rumble_request(left: u8, right: u8, millis: u16) -> [u8; REPORT_SIZE] {
    let mut pkt = Request::new(CMD_RUMBLE).subcommand(millis).no_crc().build();
    pkt[6] = left;
    pkt[7] = right;
    pkt
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keys {
    pub buttons: u32,
    pub left: [u8; 2],
    pub right: [u8; 2],
    pub rt: u8,
    pub lt: u8,
    pub raw: Vec<u8>,
}

pub const KEY_BITS: [(u32, &str); 21] = [
    (0x0001, "Start"),
    (0x0002, "L3"),
    (0x0004, "R3"),
    (0x0008, "Select"),
    (0x0010, "X"),
    (0x0020, "Y"),
    (0x0040, "Right"),
    (0x0080, "Left"),
    (0x0100, "Down"),
    (0x0200, "Up"),
    (0x0400, "LB"),
    (0x0800, "RB"),
    (0x1000, "B"),
    (0x2000, "A"),
    (0x4000, "LT"),
    (0x8000, "RT"),
    (0x0002_0000, "Home"),
    (0x0020_0000, "P3"),
    (0x0200_0000, "P1"),
    (0x0400_0000, "P2"),
    (0x4000_0000, "P4"),
];

impl Keys {
    pub fn parse(data: &[u8]) -> Option<Keys> {
        let d = data.get(..10)?;
        Some(Keys {
            buttons: u32::from_le_bytes([d[0], d[1], d[2], d[3]]),
            left: [d[4], d[5]],
            right: [d[6], d[7]],
            rt: d[8],
            lt: d[9],
            raw: data.to_vec(),
        })
    }

    pub fn pressed(&self) -> Vec<&'static str> {
        KEY_BITS
            .iter()
            .filter(|(bit, _)| self.buttons & bit != 0)
            .map(|(_, name)| *name)
            .collect()
    }

    pub fn unknown_bits(&self) -> u32 {
        KEY_BITS
            .iter()
            .fold(self.buttons, |left, (bit, _)| left & !bit)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub length: usize,
    pub offset: u32,
    pub data: Vec<u8>,
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

pub fn parse_reply(report: &[u8], cmd: u16) -> Option<Reply> {
    if report.len() < HEADER
        || report[0] != 2
        || report[1] != 4
        || u16_at(report, 2) != 4
        || u16_at(report, 4) != cmd
    {
        return None;
    }
    let length = usize::from(u16_at(report, 6));
    let end = (HEADER + length).min(report.len());
    let offset = u32::from_le_bytes([report[14], report[15], report[16], report[17]]);
    Some(Reply {
        length,
        offset,
        data: report[HEADER..end].to_vec(),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub firmware: u16,
    pub beta: u8,
    pub device_pid: u16,
}

pub fn parse_info(report: &[u8]) -> Option<Info> {
    (report.len() >= 24).then(|| Info {
        firmware: u16_at(report, 18),
        beta: report[20],
        device_pid: u16_at(report, 22),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PadStatus {
    pub battery: u8,
    pub firmware: u16,
    pub edition: u8,
}

pub fn parse_pad(report: &[u8]) -> Option<PadStatus> {
    (report.len() >= 24).then(|| PadStatus {
        battery: report[18],
        firmware: u16_at(report, 19),
        edition: report[23],
    })
}

pub fn pad_query(raw: &[u8]) -> [u8; REPORT_SIZE] {
    let mut pkt = [0u8; REPORT_SIZE];
    pkt[..raw.len()].copy_from_slice(raw);
    pkt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc16_is_modbus() {
        assert_eq!(crc16(b"123456789"), 0x4B37);
        assert_eq!(crc16(b""), 0xFFFF);
    }

    #[test]
    fn read_request_layout() {
        let pkt = Request::new(CMD_READ).length(20).at(20, 0).build();
        assert_eq!(&pkt[..2], &[0x81, 0x04]);
        assert_eq!(u16_at(&pkt, 2), CMD_READ);
        assert_eq!(u16_at(&pkt, 6), 20);
        assert_eq!(u16_at(&pkt, 8), crc16(&[0u8; 20]));
        assert_eq!(&pkt[10..14], &20u32.to_le_bytes());
        assert!(pkt[18..].iter().all(|&b| b == 0));
    }

    #[test]
    fn write_request_carries_data_and_crc() {
        let data = [1u8, 2, 3];
        let pkt = Request::new(CMD_WRITE)
            .data(&data)
            .at(CFG_SIZE, 100)
            .build();
        assert_eq!(u16_at(&pkt, 6), 3);
        assert_eq!(u16_at(&pkt, 8), crc16(&data));
        assert_eq!(&pkt[14..18], &100u32.to_le_bytes());
        assert_eq!(&pkt[18..21], &data);
    }

    #[test]
    fn header_only_requests() {
        assert_eq!(u16_at(&Request::new(CMD_GET_THEME).build(), 8), 0xFFFF);
        assert_eq!(
            u16_at(&Request::new(CMD_REPORT).subcommand(1).no_crc().build(), 8),
            0
        );
    }

    #[test]
    fn reply_parsing() {
        let mut r = [0u8; REPORT_SIZE];
        r[..8].copy_from_slice(&[2, 4, 4, 0, CMD_READ as u8, 0, 3, 0]);
        r[14..18].copy_from_slice(&45u32.to_le_bytes());
        r[18..21].copy_from_slice(&[9, 8, 7]);
        let reply = parse_reply(&r, CMD_READ).unwrap();
        assert_eq!(
            reply,
            Reply {
                length: 3,
                offset: 45,
                data: vec![9, 8, 7]
            }
        );
        assert!(parse_reply(&r, CMD_WRITE).is_none());
    }

    #[test]
    fn rumble_packs_strengths_into_the_length_field() {
        let pkt = rumble_request(0x33, 0xCC, 1000);
        assert_eq!(
            &pkt[..10],
            &[0x81, 0x04, 8, 0, 0xE8, 0x03, 0x33, 0xCC, 0, 0]
        );
        assert!(pkt[10..].iter().all(|b| *b == 0));
    }

    #[test]
    fn keys_reply_decodes_buttons_sticks_and_triggers() {
        let k = Keys::parse(&[
            0x01, 0x20, 0x02, 0x02, 0x80, 0x7F, 0x10, 0xF0, 0x40, 0xFF, 0, 0,
        ])
        .unwrap();
        assert_eq!(k.pressed(), vec!["Start", "A", "Home", "P1"]);
        assert_eq!(k.unknown_bits(), 0);
        assert_eq!(
            (k.left, k.right, k.rt, k.lt),
            ([0x80, 0x7F], [0x10, 0xF0], 0x40, 0xFF)
        );
        assert_eq!(Keys::parse(&[0; 9]), None);
    }

    #[test]
    fn themes_round_trip() {
        for t in Theme::ALL {
            assert_eq!(Theme::from_code(t.code() as u8), Some(t));
            assert_eq!(Theme::from_name(t.name()), Some(t));
        }
        assert_eq!(Theme::from_code(9), None);
    }
}
