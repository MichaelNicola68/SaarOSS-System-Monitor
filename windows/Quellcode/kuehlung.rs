// SPDX-License-Identifier: GPL-3.0-only
//! Ausschließlich Statusabfrage der Hydro H100i Platinum.
//! Protokollreferenz: https://github.com/liquidctl/liquidctl/blob/main/liquidctl/driver/hydro_platinum.py
use std::ffi::c_void;
use std::ptr::null_mut;
type Handle = *mut c_void;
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
#[repr(C)]
struct Io {
    internal: usize,
    high: usize,
    offset: u64,
    event: Handle,
}
#[repr(C)]
struct Attributes {
    size: u32,
    vendor: u16,
    product: u16,
    version: u16,
}
use crate::hardware::Lib;
macro_rules! api {
    ($lib:ident,$name:ident,$sig:ty) => {
        std::mem::transmute::<Handle, $sig>($lib.sym(stringify!($name))?)
    };
}
#[link(name = "kernel32")]
extern "system" {
    fn CreateFileW(
        path: *const u16,
        access: u32,
        share: u32,
        sa: Handle,
        mode: u32,
        flags: u32,
        tmp: Handle,
    ) -> Handle;
    fn CloseHandle(h: Handle) -> i32;
    fn CreateEventW(sa: Handle, manual: i32, state: i32, name: *const u16) -> Handle;
    fn WriteFile(h: Handle, buf: *const u8, len: u32, n: &mut u32, io: Handle) -> i32;
    fn ReadFile(h: Handle, buf: *mut u8, len: u32, n: &mut u32, io: Handle) -> i32;
    fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
    fn CancelIoEx(h: Handle, io: *mut Io) -> i32;
    fn GetOverlappedResult(h: Handle, io: *mut Io, n: *mut u32, wait: i32) -> i32;
}
struct Owned(Handle);
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn device_path() -> Option<Vec<u16>> {
    // GUID_DEVINTERFACE_HID, nur aktuell vorhandene Geräte
    let guid = [0x4d1e55b2u32, 0x11cff16f, 0x1100cb88, 0x30000011];
    let mut len = 0;
    let cfg = Lib::open("cfgmgr32.dll")?;
    unsafe {
        if api!(
            cfg,
            CM_Get_Device_Interface_List_SizeW,
            unsafe extern "system" fn(*mut u32, *const u32, *const u16, u32) -> u32
        )(&mut len, guid.as_ptr(), std::ptr::null(), 0)
            != 0
            || !(2..=1_000_000).contains(&len)
        {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        if api!(
            cfg,
            CM_Get_Device_Interface_ListW,
            unsafe extern "system" fn(*const u32, *const u16, *mut u16, u32, u32) -> u32
        )(guid.as_ptr(), std::ptr::null(), buf.as_mut_ptr(), len, 0)
            != 0
        {
            return None;
        }
        let mut matches = buf.split(|&v| v == 0).filter(|s| {
            String::from_utf16_lossy(s)
                .to_ascii_lowercase()
                .starts_with(r"\\?\hid#vid_1b1c&pid_0c18#")
        });
        let mut path = matches.next()?.to_vec();
        if matches.next().is_some() {
            return None;
        }
        path.push(0);
        Some(path)
    }
}
fn transfer(dev: &Owned, buf: &mut [u8; 65], send: bool) -> Option<()> {
    unsafe {
        let event = Owned(CreateEventW(null_mut(), 1, 0, std::ptr::null()));
        if event.0.is_null() {
            return None;
        }
        let mut op = Io {
            internal: 0,
            high: 0,
            offset: 0,
            event: event.0,
        };
        let mut n = 0;
        let done = if send {
            WriteFile(
                dev.0,
                buf.as_ptr(),
                65,
                &mut n,
                std::ptr::addr_of_mut!(op).cast(),
            )
        } else {
            ReadFile(
                dev.0,
                buf.as_mut_ptr(),
                65,
                &mut n,
                std::ptr::addr_of_mut!(op).cast(),
            )
        };
        if done == 0 {
            if std::io::Error::last_os_error().raw_os_error() != Some(997) {
                return None;
            }
            if WaitForSingleObject(event.0, 350) != 0 {
                CancelIoEx(dev.0, &mut op);
                // Puffer bis zur Abschlussmeldung am Leben halten.
                GetOverlappedResult(dev.0, &mut op, &mut n, 1);
                return None;
            }
        }
        (GetOverlappedResult(dev.0, &mut op, &mut n, 1) != 0 && n == 65).then_some(())
    }
}
fn query(path: &[u16], seq: u8) -> Option<Cooling> {
    unsafe {
        let h = CreateFileW(
            path.as_ptr(),
            0xc0000000,
            3,
            null_mut(),
            3,
            0x40000000,
            null_mut(),
        );
        if h as isize == -1 {
            let code = std::io::Error::last_os_error().raw_os_error();
            return Some(Cooling {
                corsair: true,
                denied: matches!(code, Some(5 | 32)),
                ..Default::default()
            });
        }
        let dev = Owned(h);
        let hid = Lib::open("hid.dll")?;
        let attributes = api!(
            hid,
            HidD_GetAttributes,
            unsafe extern "system" fn(Handle, *mut Attributes) -> u8
        );
        let prepare = api!(
            hid,
            HidD_GetPreparsedData,
            unsafe extern "system" fn(Handle, *mut Handle) -> u8
        );
        let free = api!(
            hid,
            HidD_FreePreparsedData,
            unsafe extern "system" fn(Handle) -> u8
        );
        let capabilities = api!(
            hid,
            HidP_GetCaps,
            unsafe extern "system" fn(Handle, *mut u16) -> i32
        );
        let mut a = Attributes {
            size: std::mem::size_of::<Attributes>() as u32,
            vendor: 0,
            product: 0,
            version: 0,
        };
        if attributes(h, &mut a) == 0 || (a.vendor, a.product) != (0x1b1c, 0x0c18) {
            return None;
        }
        let mut data = null_mut();
        if prepare(h, &mut data) == 0 {
            return None;
        }
        let mut caps = [0u16; 32];
        let result = capabilities(data, caps.as_mut_ptr());
        free(data);
        if result != 0x110000 || caps[2..4] != [65, 65] {
            return None;
        }
        transfer(&dev, &mut status(seq), true)?;
        let mut reply = [0; 65];
        transfer(&dev, &mut reply, false)?;
        #[cfg(test)]
        if std::env::var_os("SAAROSS_KUEHLTEST").is_some() {
            println!("HID Kopf {:02x?}, CRC {}", &reply[..5], crc(&reply[2..]));
        }
        decode(&reply, seq)
    }
}
#[derive(Default)]
pub struct Reader {
    seq: u8,
}
impl Reader {
    pub fn poll(&mut self) -> Option<Cooling> {
        let path = device_path()?;
        self.seq = self.seq % 31 + 1;
        Some(query(&path, self.seq).unwrap_or(Cooling {
            corsair: true,
            ..Default::default()
        }))
    }
}
#[test]
#[ignore = "Optionale Geräteprüfung, Ausgabe am angeschlossenen Gerät prüfen"]
fn live_optional() {
    println!("H100i Platinum vorhanden = {}", device_path().is_some());
    let mut r = Reader::default();
    for _ in 0..2 {
        let v = r.poll();
        println!("Status {:?}, OS {:?}", v, std::io::Error::last_os_error());
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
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
