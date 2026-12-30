// SPDX-License-Identifier: GPL-3.0-only
//! Explizite lokale Speicherung. Nur geprüfte Werte anwenden, keine Prozess- oder Messdaten.
use crate::model::{Alert, LIMITS};
use crate::view::View;
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
pub fn path() -> Option<PathBuf> {
    #[cfg(windows)]
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    #[cfg(not(windows))]
    let root = match std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        Some(p) => p,
        None => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    };
    root.is_absolute().then(|| {
        root.join("SaarOSS")
            .join("SystemMonitor")
            .join("Einstellungen-1.6.0-RC1.txt")
    })
}
pub fn encode(v: &View) -> String {
    let mut s = format!(
        "SaarOSS-152\n{} {} {} {} {} {}\n",
        v.dark as u8,
        v.scheme,
        v.auto as u8,
        v.span,
        v.data.adapter.unwrap_or(0),
        v.mode
    );
    for a in v.data.alerts {
        s += &format!("{} {}\n", a.enabled as u8, a.limit)
    }
    let o = &v.opts;
    for i in o.tiles {
        s += &format!("{i} ")
    }
    s += &format!(
        "{} {} {} {} {}\n",
        o.price, o.log as u8, o.games as u8, o.tray as u8, o.notify as u8
    );
    s += &format!("{}\n", v.ryzen as u8);
    s
}
pub fn decode(v: &mut View, s: &str) -> Option<()> {
    let mut it = s.split_ascii_whitespace();
    let version = it.next()?;
    if !matches!(version, "SaarOSS-140" | "SaarOSS-150" | "SaarOSS-152") {
        return None;
    }
    let mut value = |max: u64| it.next()?.parse::<u64>().ok().filter(|x| *x <= max);
    let dark = value(1)? == 1;
    let scheme = value(2)? as usize;
    let auto = value(1)? == 1;
    let span = value(4)? as usize;
    let adapter = value(u64::MAX)?;
    let mode = value(2)? as usize;
    let mut alerts = [Alert::default(); 10];
    for (i, a) in alerts.iter_mut().enumerate() {
        a.enabled = value(1)? == 1;
        a.limit = value(match i {
            4 | 5 => 125,
            6 | 7 => 2000,
            _ => 100,
        })? as u32;
        if a.limit == 0 {
            return None;
        }
    }
    let mut opts = crate::journal::Options::default();
    if version != "SaarOSS-140" {
        for k in 0..4 {
            let n = value(9)? as usize;
            if opts.tiles[..k].contains(&n) {
                return None;
            }
            opts.tiles[k] = n
        }
        opts.price = value(20000)? as u32;
        opts.log = value(1)? != 0;
        opts.games = value(1)? != 0;
        opts.tray = value(1)? != 0;
        opts.notify = value(1)? != 0;
    }
    let ryzen = version == "SaarOSS-152" && value(1)? == 1;
    if it.next().is_some() {
        return None;
    }
    v.ryzen = ryzen;
    v.opts = opts;
    v.dark = dark;
    v.scheme = scheme;
    v.auto = auto;
    v.span = span;
    v.mode = mode;
    v.data.alerts = alerts;
    let id = (adapter != 0).then_some(adapter);
    if v.data.adapter != id {
        v.data.set_adapter(id)
    }
    v.dirty = true;
    Some(())
}
pub fn defaults(v: &mut View) {
    v.ryzen = false;
    v.opts = Default::default();
    v.dark = true;
    v.scheme = 0;
    v.auto = true;
    v.span = 0;
    v.mode = 0;
    v.data.alerts = LIMITS.map(|limit| Alert {
        limit,
        ..Default::default()
    });
    if v.data.adapter.is_some() {
        v.data.set_adapter(None)
    }
    v.dirty = true;
}
fn safe_file(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if !m.is_file() || m.len() > 2048 => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Ungültiges Profil",
        )),
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
pub fn load(v: &mut View, path: &Path) -> io::Result<()> {
    safe_file(path)?;
    let mut s = String::new();
    fs::File::open(path)?.take(2049).read_to_string(&mut s)?;
    if s.len() > 2048 || decode(v, &s).is_none() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Profil defekt"));
    }
    Ok(())
}
pub fn save(path: &Path, data: &str) -> io::Result<()> {
    fs::create_dir_all(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    safe_file(path)?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp)?;
    let res = (|| {
        f.write_all(data.as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = fs::remove_file(tmp);
    }
    res
}
impl View {
    pub fn load_saved(&mut self, explicit: bool) {
        let Some(p) = path() else {
            self.notice = "Konfigurationsordner nicht verfügbar.".into();
            return;
        };
        self.load_from_profile(p, explicit);
    }
    fn load_from_profile(&mut self, p: PathBuf, explicit: bool) {
        self.notice = match load(self, &p) {
            Ok(()) => "Gespeicherte Einstellungen geladen.".into(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if load(self, &p.with_file_name("Einstellungen-1.5.6.txt")).is_ok() {
                    "Profil aus 1.5.6 übernommen. Speichern legt ein eigenes 1.6.0-RC1-Profil an."
                        .into()
                } else if load(self, &p.with_file_name("Einstellungen-1.5.5.txt")).is_ok() {
                    "Profil aus 1.5.5 übernommen. Speichern legt ein eigenes 1.6.0-RC1-Profil an."
                        .into()
                } else if load(self, &p.with_file_name("Einstellungen-1.5.4.txt")).is_ok() {
                    "Profil aus 1.5.4 übernommen. Speichern legt ein eigenes 1.6.0-RC1-Profil an."
                        .into()
                } else if load(self, &p.with_file_name("Einstellungen-1.5.3.txt")).is_ok() {
                    "Profil aus 1.5.3 übernommen. Speichern legt ein eigenes 1.6.0-RC1-Profil an."
                        .into()
                } else if load(self, &p.with_file_name("Einstellungen-1.5.2.txt")).is_ok() {
                    "Profil aus 1.5.2 übernommen. Speichern legt ein eigenes 1.6.0-RC1-Profil an."
                        .into()
                } else if load(self, &p.with_file_name("Einstellungen-1.5.txt")).is_ok() {
                    "Profil aus 1.5.0 übernommen. Speichern legt ein eigenes 1.6.0-RC1-Profil an."
                        .into()
                } else if load(self, &p.with_file_name("Einstellungen-1.4.txt")).is_ok() {
                    "Profil aus 1.4 übernommen. Speichern legt eine eigene Datei für 1.6.0-RC1 an."
                        .into()
                } else if explicit {
                    "Noch kein Profil gespeichert.".into()
                } else {
                    "Bis zum ersten Speichern gelten Änderungen nur für diese Sitzung.".into()
                }
            }
            Err(_) => "Profil nicht lesbar. Die aktuellen Einstellungen bleiben erhalten.".into(),
        };
        self.dirty = true
    }
    pub fn save_settings(&mut self) {
        self.notice = if path().is_some_and(|p| save(&p, &encode(self)).is_ok()) {
            "Einstellungen lokal gespeichert. Sie gelten beim nächsten Start.".into()
        } else {
            "Speichern fehlgeschlagen. Bitte den Konfigurationsordner prüfen.".into()
        };
        self.dirty = true
    }
}

#[test]
fn profil_152_bleibt_unveraendert() {
    let dir = std::env::temp_dir().join(format!(
        "SaarOSS-Profiltest-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let old = dir.join("Einstellungen-1.5.2.txt");
    let last = dir.join("Einstellungen-1.5.6.txt");
    let new = dir.join("Einstellungen-1.6.0-RC1.txt");
    let mut v = View::new("Test".into());
    v.scheme = 2;
    let original = encode(&v);
    save(&old, &original).unwrap();
    v.scheme = 0;
    v.load_from_profile(new.clone(), false);
    assert_eq!(v.scheme, 2);
    assert!(!new.exists());
    v.scheme = 0;
    let recent = encode(&v);
    save(&last, &recent).unwrap();
    v.scheme = 2;
    v.load_from_profile(new.clone(), false);
    assert_eq!(v.scheme, 0);
    assert!(!new.exists());
    v.scheme = 1;
    save(&new, &encode(&v)).unwrap();
    v.scheme = 0;
    v.load_from_profile(new.clone(), false);
    assert_eq!(v.scheme, 1);
    assert_eq!(fs::read_to_string(&old).unwrap(), original);
    assert_eq!(fs::read_to_string(&last).unwrap(), recent);
    fs::remove_file(last).unwrap();
    fs::remove_file(old).unwrap();
    fs::remove_file(new).unwrap();
    fs::remove_dir(dir).unwrap();
}
