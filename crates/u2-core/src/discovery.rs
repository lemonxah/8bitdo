use std::fs;
use std::path::{Path, PathBuf};

use crate::protocol::{PID_24G_IDLE, PID_ULTIMATE2, VID};

const CONFIG_DESCRIPTORS: [[u8; 3]; 2] = [[0x06, 0x7a, 0xff], [0x06, 0xa0, 0xff]];
const GAMEPAD_APP: &[u8] = &[0x05, 0x01, 0x09, 0x05, 0xa1, 0x01];
const BUS_USB: u16 = 0x0003;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigInterface {
    pub hidraw: PathBuf,
    pub pid: u16,
    pub usb_dir: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct Roots {
    pub sys: PathBuf,
    pub dev: PathBuf,
}

impl Default for Roots {
    fn default() -> Self {
        Roots {
            sys: PathBuf::from("/sys"),
            dev: PathBuf::from("/dev"),
        }
    }
}

fn read(path: &Path) -> Vec<u8> {
    fs::read(path).unwrap_or_default()
}

fn entries(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(prefix))
        })
        .collect();
    out.sort();
    out
}

pub fn parse_hid_id(uevent: &str) -> Option<(u16, u16, u16)> {
    let id = uevent.lines().find_map(|l| l.strip_prefix("HID_ID="))?;
    let mut parts = id.split(':').map(|x| {
        u32::from_str_radix(x.trim(), 16)
            .ok()
            .and_then(|v| u16::try_from(v).ok())
    });
    Some((parts.next()??, parts.next()??, parts.next()??))
}

impl Roots {
    fn hidraw_devices(&self) -> Vec<(PathBuf, (u16, u16, u16))> {
        entries(&self.sys.join("class/hidraw"), "hidraw")
            .into_iter()
            .filter_map(|d| {
                let uevent = String::from_utf8_lossy(&read(&d.join("device/uevent"))).into_owned();
                parse_hid_id(&uevent).map(|id| (d, id))
            })
            .collect()
    }

    fn dev_node(&self, sys_entry: &Path, sub: &str) -> PathBuf {
        self.dev
            .join(sub)
            .join(sys_entry.file_name().unwrap_or_default())
    }

    pub fn find_devices(&self) -> Vec<ConfigInterface> {
        self.hidraw_devices()
            .into_iter()
            .filter(|(_, (_, vid, pid))| *vid == VID && *pid != PID_24G_IDLE)
            .filter(|(d, _)| {
                let desc = read(&d.join("device/report_descriptor"));
                desc.len() >= 3 && CONFIG_DESCRIPTORS.iter().any(|c| desc[..3] == *c)
            })
            .map(|(d, (_, _, pid))| {
                let usb_dir = fs::canonicalize(d.join("device"))
                    .ok()
                    .and_then(|p| p.parent()?.parent().map(Path::to_path_buf));
                ConfigInterface {
                    hidraw: self.dev_node(&d, ""),
                    pid,
                    usb_dir,
                }
            })
            .collect()
    }

    pub fn find_input_node(&self, usb_dir: &Path) -> Option<PathBuf> {
        ["js", "event"].into_iter().find_map(|prefix| {
            entries(&self.sys.join("class/input"), prefix)
                .into_iter()
                .find_map(|n| {
                    let real = fs::canonicalize(n.join("device")).ok()?;
                    (real != usb_dir && real.starts_with(usb_dir))
                        .then(|| self.dev_node(&n, "input"))
                })
        })
    }

    pub fn find_dinput(&self) -> Option<PathBuf> {
        self.hidraw_devices().into_iter().find_map(|(d, id)| {
            (id == (BUS_USB, VID, PID_ULTIMATE2)
                && read(&d.join("device/report_descriptor")).starts_with(GAMEPAD_APP))
            .then(|| self.dev_node(&d, ""))
        })
    }
}

pub fn find_devices() -> Vec<ConfigInterface> {
    Roots::default().find_devices()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn tree() -> (tempfile::TempDir, Roots) {
        let tmp = tempfile::tempdir().unwrap();
        let sys = tmp.path().join("sys");
        let usb = sys.join("devices/usb5/5-1");
        let hid = usb.join("5-1:1.0/0003:2DC8:6013.0010");
        fs::create_dir_all(&hid).unwrap();
        fs::write(
            hid.join("uevent"),
            "DRIVER=hid-generic\nHID_ID=0003:00002DC8:00006013\nHID_NAME=8BitDo Ultimate 2\n",
        )
        .unwrap();
        fs::write(
            hid.join("report_descriptor"),
            [0x06, 0xa0, 0xff, 0x09, 0x01],
        )
        .unwrap();
        let hidraw = sys.join("class/hidraw/hidraw15");
        fs::create_dir_all(&hidraw).unwrap();
        symlink(&hid, hidraw.join("device")).unwrap();

        let other = sys.join("devices/usb1/1-1/1-1:1.0/0003:046D:C52B.0001");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("uevent"), "HID_ID=0003:0000046D:0000C52B\n").unwrap();
        fs::write(other.join("report_descriptor"), [0x05, 0x01]).unwrap();
        let hidraw0 = sys.join("class/hidraw/hidraw0");
        fs::create_dir_all(&hidraw0).unwrap();
        symlink(&other, hidraw0.join("device")).unwrap();

        let input_dev = usb.join("5-1:1.1/input/input42");
        fs::create_dir_all(&input_dev).unwrap();
        let js = sys.join("class/input/js0");
        fs::create_dir_all(&js).unwrap();
        symlink(&input_dev, js.join("device")).unwrap();

        let roots = Roots {
            sys,
            dev: PathBuf::from("/dev"),
        };
        (tmp, roots)
    }

    #[test]
    fn hid_id_parsing() {
        assert_eq!(
            parse_hid_id("A=1\nHID_ID=0003:00002DC8:00006013\n"),
            Some((3, 0x2DC8, 0x6013))
        );
        assert_eq!(parse_hid_id("HID_ID=garbage"), None);
        assert_eq!(parse_hid_id("NOPE=1"), None);
    }

    #[test]
    fn finds_dongle_config_interface_and_its_joystick() {
        let (_tmp, roots) = tree();
        let devs = roots.find_devices();
        assert_eq!(devs.len(), 1);
        assert_eq!(devs[0].hidraw, PathBuf::from("/dev/hidraw15"));
        assert_eq!(devs[0].pid, 0x6013);
        let usb_dir = devs[0].usb_dir.clone().unwrap();
        assert!(usb_dir.ends_with("devices/usb5/5-1"));
        assert_eq!(
            roots.find_input_node(&usb_dir),
            Some(PathBuf::from("/dev/input/js0"))
        );
        assert_eq!(roots.find_dinput(), None);
    }
}
