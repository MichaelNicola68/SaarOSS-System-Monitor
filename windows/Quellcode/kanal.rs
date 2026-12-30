// SPDX-License-Identifier: GPL-3.0-only
// Lokale Nachrichten. Keine Dateipfade, Befehle, Geräteadressen oder Logdaten.
use crate::{
    hardware::{wide, Ptr},
    ryzen,
};
use std::{
    ptr::null_mut as nil,
    thread,
    time::{Duration, Instant},
};
pub const NAME: &str = "SaarOSSRyzenSensor";
pub const PIPE: &str = r"\\.\pipe\SaarOSS.RyzenSensor.v1";
pub type Values = (Option<f64>, Option<f64>);
#[cfg(any(not(dienst), test))]
pub type Answer = Result<Values, &'static str>;
#[cfg(any(not(dienst), test))]
pub const FAILED: &str = "Sensordienst nicht erreichbar. Unter Strg+9 den Status prüfen.";
#[cfg(any(not(dienst), test))]
const INVALID: &str = "Ungültige Antwort vom Sensordienst.";
const LEN: usize = 24;
#[link(name = "kernel32")]
extern "system" {
    fn CloseHandle(h: Ptr) -> i32;
    fn PeekNamedPipe(
        h: Ptr,
        buf: Ptr,
        n: u32,
        read: *mut u32,
        avail: &mut u32,
        left: *mut u32,
    ) -> i32;
    fn ReadFile(h: Ptr, buf: *mut u8, len: u32, n: &mut u32, ov: Ptr) -> i32;
    fn WriteFile(h: Ptr, buf: *const u8, len: u32, n: &mut u32, ov: Ptr) -> i32;
}
struct Handle(Ptr);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
impl Handle {
    fn available(&self) -> Option<u32> {
        let mut avail = 0;
        (unsafe { PeekNamedPipe(self.0, nil(), 0, nil(), &mut avail, nil()) } != 0).then_some(avail)
    }
    fn receive(&self, buf: &mut [u8], limit: Duration) -> bool {
        let start = Instant::now();
        loop {
            match self.available() {
                Some(n) if n as usize == buf.len() => break,
                Some(0) if start.elapsed() < limit => thread::sleep(Duration::from_millis(12)),
                _ => return false,
            }
        }
        let mut got = 0;
        unsafe {
            ReadFile(self.0, buf.as_mut_ptr(), buf.len() as u32, &mut got, nil()) != 0
                && got as usize == buf.len()
        }
    }
    fn send(&self, buf: &[u8]) -> bool {
        let mut sent = 0;
        unsafe {
            WriteFile(self.0, buf.as_ptr(), buf.len() as u32, &mut sent, nil()) != 0
                && sent as usize == buf.len()
        }
    }
}
#[cfg(any(dienst, test))]
fn packet(data: Result<Values, u8>) -> [u8; LEN] {
    let mut b = [0u8; LEN];
    b[..4].copy_from_slice(b"SRY1");
    match data {
        Ok((temp, power)) => {
            for (i, v) in [temp, power].into_iter().enumerate() {
                if let Some(value) = v {
                    b[5] |= 1 << i;
                    b[8 + 8 * i..16 + 8 * i].copy_from_slice(&value.to_le_bytes());
                }
            }
        }
        Err(e) => b[4] = e,
    }
    b
}
#[cfg(any(not(dienst), test))]
fn decode(b: &[u8; LEN]) -> Answer {
    if &b[..4] != b"SRY1" || b[5] > 3 || b[6..8] != [0, 0] {
        return Err(INVALID);
    }
    match b[4] {
        0 => {}
        1 => return Err("Sensordienst hat die Modulprüfung abgelehnt."),
        2 => return Err("Sensordienst kann PawnIO nicht öffnen. Treiber und Signaturen prüfen."),
        3 => return Err("Sensordienst erhält keine gültigen Ryzen-Werte."),
        _ => return Err(INVALID),
    }
    let mut v = [None, None];
    for (i, (min, max)) in [(0.1, 125.), (0.01, 500.)].into_iter().enumerate() {
        let n = f64::from_le_bytes(b[8 + 8 * i..16 + 8 * i].try_into().unwrap());
        if b[5] & (1 << i) != 0 {
            if !(min..=max).contains(&n) {
                return Err(INVALID);
            }
            v[i] = Some(n)
        } else if n != 0. {
            return Err(INVALID);
        }
    }
    if v == [None, None] {
        return Err(INVALID);
    }
    Ok((v[0], v[1]))
}
#[cfg(any(not(dienst), test))]
fn exchange(path: &str, pid: u32, blob: &[u8]) -> Answer {
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            path: *const u16,
            access: u32,
            share: u32,
            sec: Ptr,
            creation: u32,
            flags: u32,
            template: Ptr,
        ) -> Ptr;
        fn GetNamedPipeServerProcessId(h: Ptr, pid: &mut u32) -> i32;
    }
    if pid == 0 || blob.len() != ryzen::LENGTH {
        return Err(FAILED);
    }
    // FILE_GENERIC_READ und ausschließlich FILE_WRITE_DATA. Kein Erstellen weiterer
    // Instanzen, keine Übernahme der Identität des Clients (SECURITY_ANONYMOUS).
    let h = unsafe {
        CreateFileW(
            wide(path).as_ptr(),
            0x80000002,
            0,
            nil(),
            3,
            0x100000,
            nil(),
        )
    };
    if h as isize == -1 {
        #[cfg(test)]
        eprintln!("Verbindung: {:?}", std::io::Error::last_os_error());
        return Err(FAILED);
    }
    let pipe = Handle(h);
    let mut server = 0;
    if unsafe { GetNamedPipeServerProcessId(h, &mut server) } == 0 || server != pid {
        return Err("Sensordienst konnte nicht eindeutig zugeordnet werden.");
    }
    let mut bytes = [0u8; LEN];
    if !pipe.send(blob) || !pipe.receive(&mut bytes, Duration::from_secs(3)) {
        #[cfg(test)]
        eprintln!("Antwort: {:?}", std::io::Error::last_os_error());
        return Err(FAILED);
    }
    decode(&bytes)
}
#[cfg(not(dienst))]
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum State {
    #[default]
    Missing,
    Stopped,
    Running(u32),
    Unknown,
}
#[cfg(not(dienst))]
pub fn state() -> State {
    #[link(name = "advapi32")]
    extern "system" {
        fn OpenSCManagerW(machine: *const u16, db: *const u16, access: u32) -> Ptr;
        fn OpenServiceW(m: Ptr, name: *const u16, access: u32) -> Ptr;
        fn QueryServiceStatusEx(
            h: Ptr,
            level: u32,
            data: *mut u8,
            len: u32,
            needed: &mut u32,
        ) -> i32;
        fn CloseServiceHandle(h: Ptr) -> i32;
    }
    unsafe {
        let manager = OpenSCManagerW(std::ptr::null(), std::ptr::null(), 1);
        if manager.is_null() {
            return State::Unknown;
        }
        let service = OpenServiceW(manager, wide(NAME).as_ptr(), 4);
        let error = std::io::Error::last_os_error().raw_os_error();
        CloseServiceHandle(manager);
        if service.is_null() {
            return if error == Some(1060) {
                State::Missing
            } else {
                State::Unknown
            };
        }
        let mut status = [0u32; 9];
        let mut len = 0;
        let ok = QueryServiceStatusEx(service, 0, status.as_mut_ptr().cast(), 36, &mut len);
        CloseServiceHandle(service);
        if ok == 0 || status[0] & 0x30 != 0x10 {
            State::Unknown
        } else if status[1] == 4 && status[7] != 0 {
            State::Running(status[7])
        } else {
            State::Stopped
        }
    }
}
#[cfg(not(dienst))]
pub fn fetch(pid: u32) -> Answer {
    let base = std::env::current_exe().map_err(|_| FAILED)?;
    let blob = ryzen::module(base.parent().ok_or(FAILED)?)?;
    exchange(PIPE, pid, &blob)
}
#[cfg(any(dienst, test))]
pub struct Server(Handle);
#[cfg(any(dienst, test))]
impl Server {
    pub fn start(path: &str) -> Option<Self> {
        #[repr(C)]
        struct Sec {
            len: u32,
            descriptor: Ptr,
            inherit: i32,
        }
        #[link(name = "advapi32")]
        extern "system" {
            fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
                s: *const u16,
                rev: u32,
                p: &mut Ptr,
                n: *mut u32,
            ) -> i32;
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn LocalFree(p: Ptr) -> Ptr;
            fn CreateNamedPipeW(
                name: *const u16,
                mode: u32,
                kind: u32,
                count: u32,
                out: u32,
                input: u32,
                timeout: u32,
                sa: *const Sec,
            ) -> Ptr;
        }
        let mut sd = nil();
        // In Produktion erstellt nur SYSTEM die einzige Instanz. Interaktiv
        // angemeldete Benutzer dürfen genau lesen und Anfragedaten schreiben.
        let acl = "D:P(A;;GA;;;SY)(A;;0x12008b;;;IU)";
        // Die Integrationstests laufen ohne SYSTEM unter einem isolierten
        // Token. Nur der prozessbezogene Testkanal nutzt die Windows-Standard-ACL.
        unsafe {
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide(acl).as_ptr(),
                1,
                &mut sd,
                nil(),
            ) == 0
            {
                return None;
            }
            let sa = Sec {
                len: std::mem::size_of::<Sec>() as u32,
                descriptor: sd,
                inherit: 0,
            };
            // DUPLEX | FIRST_PIPE_INSTANCE, MESSAGE | READMODE_MESSAGE | NOWAIT | REJECT_REMOTE_CLIENTS
            let h = CreateNamedPipeW(
                wide(path).as_ptr(),
                0x80003,
                0xf,
                1,
                4096,
                16384,
                500,
                if cfg!(test) && path.starts_with(r"\\.\pipe\SaarOSS.Test.") {
                    std::ptr::null()
                } else {
                    &sa
                },
            );
            LocalFree(sd);
            (h as isize != -1).then(|| Self(Handle(h)))
        }
    }
    pub fn step(&self, produce: impl FnOnce(&[u8]) -> Result<Values, u8>) -> bool {
        #[link(name = "kernel32")]
        extern "system" {
            fn ConnectNamedPipe(h: Ptr, ov: Ptr) -> i32;
            fn DisconnectNamedPipe(h: Ptr) -> i32;
        }
        let pipe = &self.0;
        let ok = unsafe { ConnectNamedPipe(pipe.0, nil()) };
        let err = std::io::Error::last_os_error().raw_os_error();
        // Bei PIPE_NOWAIT bedeutet ERROR_PIPE_CONNECTED einen vorhandenen Client.
        if ok != 0 || err == Some(536) {
            return false;
        }
        if err == Some(535) {
            let mut b = [0u8; ryzen::LENGTH];
            if pipe.receive(&mut b, Duration::from_millis(600)) {
                let answer = if ryzen::approved(&b) {
                    produce(&b)
                } else {
                    Err(1)
                };
                if pipe.send(&packet(answer)) {
                    let at = Instant::now();
                    while at.elapsed() < Duration::from_millis(600) && pipe.available() == Some(0) {
                        thread::sleep(Duration::from_millis(12));
                    }
                }
            }
        }
        unsafe {
            DisconnectNamedPipe(pipe.0);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn antwortgrenzen() {
        for pair in [(Some(65.), Some(75.)), (None, Some(12.)), (Some(42.), None)] {
            assert_eq!(decode(&packet(Ok(pair))), Ok(pair));
        }
        for pair in [
            (None, None),
            (Some(0.), Some(1.)),
            (Some(f64::NAN), None),
            (Some(66.), Some(501.)),
            (None, Some(f64::INFINITY)),
        ] {
            assert!(decode(&packet(Ok(pair))).is_err());
        }
        for n in [0, 4, 5, 6, 7] {
            let mut b = packet(Ok((Some(48.), Some(80.))));
            b[n] = 255;
            assert!(decode(&b).is_err());
        }
    }
    #[test]
    fn lokale_anfrage_ohne_treiber() {
        let pid = std::process::id();
        let path = format!(r"\\.\pipe\SaarOSS.Test.{pid}");
        let server = Server::start(&path).expect("Lokaler Testkanal");
        assert!(Server::start(&path).is_none());
        let worker = thread::spawn(move || exchange(&path, pid, &vec![0; ryzen::LENGTH]));
        let at = Instant::now();
        while !worker.is_finished() && at.elapsed() < Duration::from_secs(5) {
            server.step(|_| panic!("Falsches Modul akzeptiert"));
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            worker.join().unwrap(),
            Err("Sensordienst hat die Modulprüfung abgelehnt.")
        );
    }
}
