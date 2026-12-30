// SPDX-License-Identifier: GPL-3.0-only
//! Optionale Leseschnittstelle für Vermeer (AMD 19h, Modell 21h).
//! Kein Installationscode. Nur drei feste Sensorabfragen an das offizielle Modul.
//! Siehe Sensoren/ANLEITUNG.txt für Bezugsquellen und Vertrauensgrenzen.
use crate::{
    hardware::{wide, Lib, Ptr},
    model::{Sensors, V},
};
use std::{
    io::Read,
    mem::{size_of, zeroed},
    path::{Path, PathBuf},
    ptr::null_mut as nil,
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};
pub static ENABLED: AtomicBool = AtomicBool::new(false);
include!("pawn.rs");
pub struct Monitor {
    device: Option<Device>,
    samples: Samples,
    start: Instant,
    attempt: V,
    problem: &'static str,
}
impl Default for Monitor {
    fn default() -> Self {
        Self {
            device: None,
            samples: Samples::default(),
            start: Instant::now(),
            attempt: None,
            problem: "",
        }
    }
}
impl Monitor {
    pub fn poll(&mut self, s: &mut Sensors) {
        if !ENABLED.load(Ordering::Acquire) {
            self.device = None;
            self.attempt = None;
            self.samples.last = None;
            return;
        }
        let state = crate::kanal::state();
        if let crate::kanal::State::Running(pid) = state {
            self.device = None;
            self.attempt = None;
            self.samples.last = None;
            apply_service(s, crate::kanal::fetch(pid));
            return;
        }
        let t = self.start.elapsed().as_secs_f64();
        if self.device.is_none() && self.attempt.is_none_or(|a| t - a >= 10.) {
            self.attempt = Some(t);
            match Device::open() {
                Ok(d) => self.device = Some(d),
                Err(e) => self.problem = e,
            }
        }
        if let Some(d) = &self.device {
            self.samples
                .update(d, self.start.elapsed().as_secs_f64(), s)
        } else {
            s.status = if state == crate::kanal::State::Stopped {
                "Der Sensordienst ist angehalten. Unter Strg+9 den Status prüfen."
            } else {
                self.problem
            }
            .into()
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zen3_temperatur() {
        assert_eq!(temperature(520 << 21), Some(65.));
        for flag in [0x80000, 0x30000] {
            assert_eq!(temperature((912 << 21) | flag), Some(65.))
        }
        assert_eq!(temperature(0), None);
        assert_eq!(temperature(u32::MAX), None);
        println!(
            "Vermeer auf Testsystem erkannt = {}, Installation = {:?}",
            platform(),
            dll()
        );
    }
    #[test]
    fn energie_ueberlauf_luecken() {
        let mut m = Samples::default();
        let u = Some(16 << 8);
        let a = u32::MAX - 1000;
        let b = a.wrapping_add(2 * 85 * 65536);
        assert_eq!(m.power(u, Some(a), 0.), None);
        assert_eq!(m.power(u, Some(b), 2.), Some(85.));
        assert_eq!(m.power(u, Some(3), 4.), None);
        assert_eq!(m.power(None, None, 6.), None);
        assert_eq!(m.power(u, Some(200), 8.), None);
        assert_eq!(m.power(u, Some(6553600), 20.), None);
        assert_eq!(m.power(Some(0), Some(0), 21.), None);
    }
    struct Fake(u32);
    impl Reader for Fake {
        fn value(&self, s: Sensor) -> Option<u32> {
            Some(match s {
                Sensor::Temperature => 512 << 21,
                Sensor::EnergyUnit => 16 << 8,
                Sensor::PackageEnergy => self.0,
            })
        }
    }
    #[test]
    fn paket_und_temperatur() {
        let mut m = Samples::default();
        let mut d = Sensors::default();
        m.update(&Fake(0), 0., &mut d);
        assert_eq!((d.temp, d.power), (Some(64.), None));
        let mut d = Sensors::default();
        m.update(&Fake(150 * 65536), 2., &mut d);
        assert_eq!((d.temp, d.power), (Some(64.), Some(75.)));
        assert_eq!(d.source, "PawnIO");
    }
    #[test]
    fn modulschutz() {
        assert_eq!(HASH.len(), 64);
        assert_eq!(
            digest(b"abc").unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let dir = std::env::temp_dir().join(format!("SaarOSS-sensortest-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let sub = dir.join("Sensoren");
        std::fs::create_dir(&sub).unwrap();
        let f = sub.join(MODULE);
        assert!(module(&dir).is_err());
        std::fs::write(&f, vec![0u8; LENGTH]).unwrap();
        assert!(module(&dir).is_err());
        assert!(!signed(f.to_str().unwrap()));
        std::fs::remove_file(f).unwrap();
        std::fs::remove_dir(sub).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn aufrufvertrag() {
        unsafe extern "system" fn read_only(
            _: Ptr,
            key: *const u8,
            input: *const u64,
            inputs: usize,
            out: *mut u64,
            outputs: usize,
            count: &mut usize,
        ) -> i32 {
            if inputs != 1 || outputs != 1 {
                return -1;
            }
            let key = std::ffi::CStr::from_ptr(key.cast()).to_bytes();
            *out = match (key, *input) {
                (b"ioctl_read_smn", 0x59800) => 520 << 21,
                (b"ioctl_read_msr", 0xc0010299) => 16 << 8,
                (b"ioctl_read_msr", 0xc001029b) => 12345,
                _ => return -1,
            };
            *count = 1;
            0
        }
        unsafe extern "system" fn close(_: Ptr) -> i32 {
            0
        }
        let dev = Device {
            handle: nil(),
            exec: read_only,
            close,
            _lib: Lib::open("kernel32.dll").unwrap(),
        };
        assert_eq!(
            dev.value(Sensor::Temperature).and_then(temperature),
            Some(65.)
        );
        assert_eq!(dev.value(Sensor::EnergyUnit), Some(4096));
        assert_eq!(dev.value(Sensor::PackageEnergy), Some(12345));
    }
    #[test]
    fn vertrauen() {
        assert_eq!(size_of::<Trust>(), 88);
        assert_eq!(size_of::<TrustFile>(), 32);
        let sys = directory(36).unwrap().join(r"System32\kernel32.dll");
        println!(
            "Authenticode-Prüfung einer lokalen Systemdatei: {}",
            signed(sys.to_str().unwrap())
        );
    }
}

/// Auf ausdrücklichen Klick. Öffnet weder Gerät noch Treiberbibliothek.
pub fn diagnose() -> String {
    let cpu = if platform() {
        "AMD Vermeer erkannt"
    } else {
        "Nicht unterstütztes CPU-Modell"
    };
    let driver = match dll() {
        Ok(_) => "Treiberpfad sowie Signaturen von Treiber und Bibliothek lokal bestätigt.",
        Err(why) => why,
    };
    let result = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(module));
    let m = match result {
        Some(Ok(_)) => "Dateigröße und SHA-256 stimmen mit der Freigabeliste überein.",
        Some(Err(e)) => e,
        None => "Programmverzeichnis nicht verfügbar.",
    };
    format!("Prozessor\n{cpu}\n\nTreiber\n{driver}\n\nModul\n{m}\n\nDiese Prüfung öffnet kein Gerät und installiert nichts.\nLive-Werte werden separat über den Schalter „Ryzen über PawnIO“ angefordert.")
}
#[test]
fn vorpruefung() {
    let s = diagnose();
    println!("{s}");
    assert!(s.contains("Treiber\n") && s.contains("Modul\n") && s.contains("Prozessor\n"));
}

#[test]
fn registrierte_pawnio_pfade() {
    let win = Path::new(r"C:\Windows");
    let pf = Path::new(r"C:\Program Files\PawnIO");
    let base = r"\SystemRoot\System32\DriverStore\FileRepository\pawnio.inf_amd64_a72a2f969b8b7496\PawnIO.sys";
    for raw in [
        base,
        r"System32\drivers\PawnIO.sys",
        r"\??\C:\Program Files\PawnIO\PawnIO.sys",
        r#""C:\Windows\System32\DriverStore\FileRepository\PAWNIO.INF_AMD64_0123456789ABCDEF\PawnIO.SYS""#,
    ] {
        assert!(driver_file(raw, win, pf).is_ok(), "{raw}");
    }
    for raw in [
        base.replace("a72a", "x72a"),
        base.replace("a72a", "a72"),
        base.replace("pawnio.inf", "fremd.inf"),
        base.replace("PawnIO.sys", r"..\PawnIO.sys"),
        base.replace("FileRepository", "Temp"),
        base.replace("PawnIO.sys", "PawnIO.sys.bak"),
        base.replace("amd64", "arm64"),
        r"D:\Temp\PawnIO.sys".into(),
        String::new(),
    ] {
        assert!(driver_file(&raw, win, pf).is_err(), "{raw}");
    }
}

fn apply_service(s: &mut Sensors, answer: crate::kanal::Answer) {
    let (temp, power) = match answer {
        Ok(v) => v,
        Err(reason) => {
            s.status = reason.into();
            return;
        }
    };
    if let Some(v) = temp {
        s.temp = Some(v);
        s.temperature_source = "Ryzen · Tctl/Tdie über Sensordienst".into();
    }
    if let Some(v) = power {
        s.power = Some(v);
        s.power_source = "Ryzen · Paketenergie über Sensordienst".into();
    }
    if !s.source.is_empty() {
        s.source.push_str(" + ")
    }
    s.source.push_str("PawnIO · Sensordienst");
    s.status = match (temp, power) {
        (Some(_), Some(_)) => {
            "Sensordienst aktiv. Temperatur und Paketleistung werden über PawnIO gelesen."
        }
        (Some(_), None) => "Sensordienst aktiv. Temperatur vorhanden, noch keine gültige Leistung.",
        _ => "Sensordienst aktiv. Paketleistung vorhanden, Temperatur fehlt.",
    }
    .into()
}
#[test]
fn dienst_ergaenzt_wmi() {
    let mut s = Sensors {
        power: Some(50.),
        power_source: "WMI".into(),
        ..Default::default()
    };
    apply_service(&mut s, Ok((Some(64.), None)));
    assert_eq!(
        (s.temp, s.power, s.power_source.as_str()),
        (Some(64.), Some(50.), "WMI")
    );
    apply_service(&mut s, Ok((Some(65.), Some(70.))));
    assert_eq!((s.temp, s.power), (Some(65.), Some(70.)));
    assert!(
        s.temperature_source.contains("Sensordienst") && s.power_source.contains("Sensordienst")
    );
    let mut s = Sensors::default();
    apply_service(&mut s, Err("getrennt"));
    assert!(s.temp.is_none() && s.power.is_none());
}
