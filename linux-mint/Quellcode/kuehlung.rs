// SPDX-License-Identifier: GPL-3.0-only
//! Ausschließlich Statusabfrage der Hydro H100i Platinum.
//! Protokollreferenz: https://github.com/liquidctl/liquidctl/blob/main/liquidctl/driver/hydro_platinum.py
type Value = Option<f64>;
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cooling {
    pub liquid: Value,
    pub pump: Value,
    pub fans: [Value; 2],
    pub corsair: bool,
    pub denied: bool,
}
impl Cooling {
    pub fn any(&self) -> bool {
        self.liquid.is_some() || self.pump.is_some() || self.fans.iter().any(Option::is_some)
    }
    pub fn delta(&self, cpu: Value) -> Value {
        cpu.zip(self.liquid).map(|(c, w)| c - w)
    }
}
fn crc(data: &[u8]) -> u8 {
    let mut c = 0u8;
    for &v in data {
        c ^= v;
        for _ in 0..8 {
            c = (c << 1) ^ if c & 128 != 0 { 7 } else { 0 };
        }
    }
    c
}
fn status(seq: u8) -> [u8; 65] {
    let mut cmd = [0; 65];
    cmd[1] = 0x3f;
    cmd[2] = seq << 3;
    cmd[3] = 0xff;
    cmd[64] = crc(&cmd[2..64]);
    cmd
}
fn decode(report: &[u8], seq: u8) -> Option<Cooling> {
    if report.len() != 65 || report[0] != 0 {
        return None;
    }
    let r = &report[1..];
    if !matches!(r[0], 0xff | 0x3f)
        || r[1] != seq << 3
        || crc(&r[1..]) != 0
        || r[3..63].iter().all(|&b| b == 0)
    {
        return None;
    }
    let rpm = |i: usize| {
        let v = u16::from_le_bytes([r[i], r[i + 1]]);
        (v <= 15000).then_some(v as f64)
    };
    let t = r[8] as f64 + r[7] as f64 / 255.;
    let c = Cooling {
        liquid: (0.1..=100.).contains(&t).then_some(t),
        pump: rpm(29),
        fans: [rpm(15), rpm(22)],
        corsair: true,
        denied: false,
    };
    c.any().then_some(c)
}
#[test]
fn status_und_pruefsumme() {
    assert_eq!(crc(b"123456789"), 0xf4);
    let req = status(3);
    assert_eq!(req[..4], [0, 0x3f, 24, 0xff]);
    assert!(req[4..64].iter().all(|v| *v == 0));
    assert_eq!(crc(&req[2..]), 0);
    assert!(decode(&req, 3).is_none());
    let mut reply = [0u8; 65];
    reply[1] = 0xff;
    reply[2] = 24;
    reply[8] = 51;
    reply[9] = 32;
    reply[16..18].copy_from_slice(&1234u16.to_le_bytes());
    reply[30..32].copy_from_slice(&2450u16.to_le_bytes());
    reply[64] = crc(&reply[2..64]);
    let v = decode(&reply, 3).unwrap();
    assert_eq!(v.liquid, Some(32.2));
    assert_eq!(v.pump, Some(2450.));
    assert_eq!(v.fans, [Some(1234.), Some(0.)]);
    assert_eq!(v.delta(None), None);
    assert_eq!(v.delta(Some(31.2)).unwrap().round(), -1.);
    assert!(decode(&reply[..64], 3).is_none());
    assert!(decode(&reply, 2).is_none());
    reply[8] ^= 1;
    assert!(decode(&reply, 3).is_none());
    reply[9] = 255;
    reply[30] = 255;
    reply[31] = 255;
    reply[64] = crc(&reply[2..64]);
    let v = decode(&reply, 3).unwrap();
    assert_eq!((v.liquid, v.pump, v.delta(Some(52.))), (None, None, None));
    assert_eq!(v.fans[0], Some(1234.));
}

// https://docs.kernel.org/hid/hidraw.html
// Anzeige ohne Änderungen an udev, Berechtigungen oder Gerätesteuerung.
use std::{
    io::{ErrorKind, Read, Write},
    path::Path,
};
#[derive(Default)]
pub struct Reader {
    seq: u8,
}
fn matches_device(node: &str, uevent: &str) -> bool {
    let Some(s) = node.strip_prefix("hidraw") else {
        return false;
    };
    !s.is_empty()
        && s.bytes().all(|c| c.is_ascii_digit())
        && uevent
            .lines()
            .any(|l| l.eq_ignore_ascii_case("HID_ID=0003:00001B1C:00000C18"))
}
fn request(dev: &mut (impl Read + Write), seq: u8) -> Option<Cooling> {
    let cmd = status(seq);
    if dev.write(&cmd).ok()? != cmd.len() {
        return None;
    }
    let mut buf = [0u8; 66];
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(350);
    while std::time::Instant::now() < deadline {
        match dev.read(&mut buf[1..]) {
            Ok(64) => return decode(&buf[..65], seq),
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(10))
            }
            _ => return None,
        }
    }
    None
}
#[cfg(target_os = "linux")]
fn open_device(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::{
        fd::AsRawFd,
        unix::fs::{FileTypeExt, OpenOptionsExt},
    };
    // O_NONBLOCK | O_NOFOLLOW. Nach dem Öffnen nochmals Bus, VID und PID prüfen.
    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(0x800 | 0x20000)
        .open(path)?;
    if !f.metadata()?.file_type().is_char_device() {
        return Err(ErrorKind::InvalidData.into());
    }
    #[repr(C)]
    struct Info {
        bus: u32,
        vendor: u16,
        product: u16,
    }
    extern "C" {
        fn ioctl(fd: i32, op: usize, ...) -> i32;
    }
    let mut info = Info {
        bus: 0,
        vendor: 0,
        product: 0,
    };
    // HIDIOCGRAWINFO = _IOR('H', 3, struct hidraw_devinfo), Linux x86_64.
    if unsafe { ioctl(f.as_raw_fd(), 0x80084803, &mut info as *mut Info) } != 0
        || (info.bus, info.vendor, info.product) != (3, 0x1b1c, 0x0c18)
    {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(f)
}
#[cfg(not(target_os = "linux"))]
fn open_device(_: &Path) -> std::io::Result<std::fs::File> {
    Err(ErrorKind::Unsupported.into())
}
impl Reader {
    pub fn poll(&mut self) -> Option<Cooling> {
        let mut found = None;
        for e in std::fs::read_dir("/sys/class/hidraw").ok()?.flatten() {
            let name = e.file_name();
            let id = std::fs::read_to_string(e.path().join("device/uevent")).unwrap_or_default();
            if matches_device(name.to_str()?, &id) {
                if found.is_some() {
                    return None;
                }
                found = Some(Path::new("/dev").join(name));
            }
        }
        let mut missing = Cooling {
            corsair: true,
            ..Default::default()
        };
        match open_device(&found?) {
            Err(e) => {
                missing.denied = e.kind() == ErrorKind::PermissionDenied;
                Some(missing)
            }
            Ok(mut f) => {
                self.seq = self.seq % 31 + 1;
                Some(request(&mut f, self.seq).unwrap_or(missing))
            }
        }
    }
}
#[test]
fn hidraw_auswahl_und_antwort() {
    let id = "HID_ID=0003:00001B1C:00000C18";
    assert!(matches_device("hidraw10", id));
    assert!(!matches_device("hidraw9/other", id));
    assert!(!matches_device("hidraw0", "HID_ID=0003:00001B1C:00000C19"));
    struct Mock;
    impl Write for Mock {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            assert_eq!(b, status(1));
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl Read for Mock {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            b[0] = 255;
            b[1] = 8;
            b[8] = 33;
            b[29..31].copy_from_slice(&2210u16.to_le_bytes());
            b[63] = crc(&b[1..63]);
            Ok(64)
        }
    }
    let c = request(&mut Mock, 1).unwrap();
    assert_eq!((c.pump, c.liquid), (Some(2210.), Some(33.)));
}
