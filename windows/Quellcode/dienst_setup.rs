// SPDX-License-Identifier: GPL-3.0-only
// Windows Installer für den optionalen Dienst, kein Aufruf beim Programmstart.
use crate::{
    hardware::{wide, Lib},
    setup::nonce,
    tray::folder,
};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Child, Command},
};
const PRODUCT: &str = "{28D4DC01-A4B2-4A87-92B5-4708E9E3D155}";
const IO: &str = "Dienstpaket konnte nicht sicher vorbereitet werden. Lokalen Speicher prüfen.";
const FAIL: &str =
    "Windows-Installer meldet einen Fehler. Bitte Dienststatus und Windows-Meldung prüfen.";
#[cfg(mit_dienstpaket)]
static MSI: &[u8] = include_bytes!(env!("SAAROSS_DIENST_MSI"));
#[cfg(not(mit_dienstpaket))]
static MSI: &[u8] = &[];
pub fn available() -> bool {
    MSI.starts_with(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1") && MSI.len() < 8 * 1024 * 1024
}
pub fn installed() -> bool {
    let Some(lib) = Lib::open("msi.dll") else {
        return false;
    };
    unsafe {
        let Some(p) = lib.sym("MsiQueryProductStateW") else {
            return false;
        };
        let query: unsafe extern "system" fn(*const u16) -> i32 = std::mem::transmute(p);
        query(wide(PRODUCT).as_ptr()) == 5
    }
}
pub fn question(add: bool) -> &'static str {
    if add {
        "Optionalen SaarOSS Sensordienst 1.5.5 systemweit installieren?\n\nWindows startet den Dienst automatisch als Lokales System. Er liest Temperatur und Paketleistung nur bei lokaler Anfrage. Interaktiv angemeldete Benutzer können diese CPU-Werte abrufen. Der Monitor behält seine Benutzerrechte.\n\nDas eingebettete MSI ist nicht digital signiert. Nur bei geprüftem SaarOSS-Paket fortfahren. Windows kann eine Administratorbestätigung verlangen.\n\nDer Dienst kann hier wieder entfernt werden. Jetzt Windows-Installer öffnen?"
    } else {
        "SaarOSS Sensordienst 1.5.5 für alle Benutzer stoppen und entfernen?\n\nDie Ryzen-Messung über den Dienst endet. PawnIO, Sensormodul und Profile bleiben erhalten. Windows kann eine Administratorbestätigung verlangen."
    }
}
struct CopyLock {
    file: Option<File>,
    path: PathBuf,
}
impl Drop for CopyLock {
    fn drop(&mut self) {
        self.file.take();
        let _ = fs::remove_file(&self.path);
        if let Some(dir) = self.path.parent() {
            let _ = fs::remove_dir(dir);
        }
    }
}
impl CopyLock {
    fn prepare(root: &Path, bytes: &[u8]) -> Result<Self, &'static str> {
        let dir = root.join(format!("SaarOSS-Dienst-{:032x}", nonce()?));
        fs::create_dir(&dir).map_err(|_| IO)?;
        let path = dir.join("SaarOSS-Sensordienst.msi");
        let mut f = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(&path)
        {
            Ok(f) => f,
            Err(_) => {
                let _ = fs::remove_dir(dir);
                return Err(IO);
            }
        };
        let mut copy = Self { file: None, path };
        let done = f.write_all(bytes).and_then(|_| f.sync_all());
        drop(f);
        done.map_err(|_| IO)?;
        let mut zone = copy.path.as_os_str().to_os_string();
        zone.push(":Zone.Identifier");
        fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n").map_err(|_| IO)?;
        let file = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&copy.path)
            .map_err(|_| IO)?;
        let mut read = Vec::new();
        (&file)
            .take(bytes.len() as u64 + 1)
            .read_to_end(&mut read)
            .map_err(|_| IO)?;
        if read != bytes {
            return Err(IO);
        }
        copy.file = Some(file);
        Ok(copy)
    }
}
pub struct Operation {
    pub add: bool,
    child: Child,
    _copy: Option<CopyLock>,
}
impl Operation {
    pub fn begin(add: bool) -> Result<Self, &'static str> {
        let sys = folder(37).ok_or(IO)?;
        let mut cmd = Command::new(sys.join("msiexec.exe"));
        cmd.current_dir(&sys);
        let mut stage = None;
        if add {
            if !available() || installed() {
                return Err(IO);
            }
            let copy = CopyLock::prepare(&folder(28).ok_or(IO)?, MSI)?;
            cmd.arg("/i").arg(&copy.path);
            stage = Some(copy);
        } else {
            if !installed() {
                return Err(FAIL);
            }
            cmd.args(["/x", PRODUCT]);
        }
        let child = cmd.arg("/norestart").spawn().map_err(|_| FAIL)?;
        Ok(Self {
            add,
            child,
            _copy: stage,
        })
    }
    pub fn poll(&mut self) -> Option<Result<(), &'static str>> {
        match self.child.try_wait() {
            Ok(None) => None,
            Ok(Some(status)) => Some(interpret(status.code())),
            Err(_) => Some(Err(FAIL)),
        }
    }
}
fn interpret(code: Option<i32>) -> Result<(), &'static str> {
    match code {
        Some(0) => Ok(()),
        Some(1602 | 1223) => Err("Windows-Installer abgebrochen. Dienststatus erneut prüfen."),
        Some(3010) => Err("Windows verlangt einen Neustart. Danach erneut prüfen."),
        Some(1618) => Err("Eine andere Installation läuft. Bitte später erneut versuchen."),
        _ => Err(FAIL),
    }
}
#[test]
fn dienstpaket_gesperrt_und_aufgeraeumt() {
    let bytes = if available() { MSI } else { b"nur Testdaten" };
    let stage = CopyLock::prepare(&std::env::temp_dir(), bytes).unwrap();
    let path = stage.path.clone();
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert!(OpenOptions::new().write(true).open(&path).is_err());
    drop(stage);
    assert!(!path.exists() && !path.parent().unwrap().exists());
    assert!(interpret(Some(0)).is_ok());
    for c in [1223, 1602, 1618, 3010, 1603] {
        assert!(interpret(Some(c)).is_err())
    }
}
