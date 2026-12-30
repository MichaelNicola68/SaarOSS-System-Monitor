// SPDX-License-Identifier: GPL-3.0-only
//! Optionale Windows-Einrichtung. Die Vorprüfung öffnet kein Sensorgerät.
#[path = "download.rs"]
mod download;
use crate::{
    hardware::{wide, Ptr},
    ryzen,
    tray::folder,
};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, Write},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};
type Outcome<T> = Result<T, &'static str>;
const MAX: usize = 8 * 1024 * 1024;
const SIZE: &str = "Datei zu groß. Höchstens 8 MiB sind zulässig.";
const PIN: &str = "1f519a22e47187f70a1379a48ca604981c4fcf694f4e65b734aaa74a9fba3032";
const BAD: &str = "SHA-256 stimmt nicht mit der freigegebenen Version überein. Datei abgelehnt.";
const ZIP: &str =
    "ZIP nicht lesbar oder Modul nicht eindeutig. Bitte AMDFamily17.bin direkt auswählen.";
const IO: &str = "Datei nicht verfügbar. Ordner und Schreibrechte prüfen.";
const STAGE: &str = "Geschützte Arbeitskopie nicht möglich. Lokales NTFS-Verzeichnis erforderlich.";
const EXISTS: &str = "Modul bereits vorhanden. Es wurde nichts überschrieben.";
const TRUST: &str = "Windows bestätigt die Signatur des Installers offline nicht. Start gesperrt.";
const CANCEL: &str = "Abgebrochen. Keine Installation gestartet.";
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    Module,
    Driver,
}
impl Part {
    fn url(self) -> &'static str {
        match self{
        Self::Module=>"https://github.com/namazso/PawnIO.Modules/releases/download/0.2.11/release_0_2_11.zip",
        Self::Driver=>"https://github.com/namazso/PawnIO.Setup/releases/download/2.2.0/PawnIO_setup.exe"
    }
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Job {
    Refresh,
    Previous,
    Service(bool),
    Fetch(Part),
    Local(Part),
    Commit(Part),
    Cancel,
    Discard(Part),
}
fn root() -> Outcome<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_owned))
        .ok_or(IO)
}
fn previous_file(base: &Path) -> Option<PathBuf> {
    [
        "SaarOSS-System-Monitor-1.5.6-Windows-x64",
        "SaarOSS-System-Monitor-1.5.5-Windows-x64",
        "SaarOSS-System-Monitor-1.5.4-Windows-x64",
        "SaarOSS-System-Monitor-1.5.3-Windows-x64",
    ]
    .into_iter()
    .find_map(|name| nearby(base, name))
}
fn nearby(base: &Path, name: &str) -> Option<PathBuf> {
    // Ausschließlich ein benachbarter Versionsordner. Keine Suche auf Laufwerken.
    let mut path = base.parent()?.to_path_buf();
    for item in [name, "Sensoren", ryzen::MODULE] {
        path.push(item);
        let m = fs::symlink_metadata(&path).ok()?;
        if m.file_attributes() & 0x400 != 0
            || if item == ryzen::MODULE {
                !m.is_file() || m.len() != ryzen::LENGTH as u64
            } else {
                !m.is_dir()
            }
        {
            return None;
        }
    }
    Some(path)
}
fn bounded(f: &File) -> Outcome<Vec<u8>> {
    if !f.metadata().is_ok_and(|m| m.is_file()) {
        return Err(IO);
    }
    let mut b = Vec::new();
    f.take((MAX + 1) as u64)
        .read_to_end(&mut b)
        .map_err(|_| IO)?;
    if b.len() > MAX {
        return Err(SIZE);
    }
    Ok(b)
}
fn verify(part: Part, b: &[u8]) -> Outcome<()> {
    let pin = match part {
        Part::Module if b.len() != ryzen::LENGTH => return Err(BAD),
        Part::Module => ryzen::HASH,
        Part::Driver => PIN,
    };
    if b.is_empty() || b.len() > MAX || ryzen::digest(b).as_deref() != Some(pin) {
        Err(BAD)
    } else {
        Ok(())
    }
}
// Nur einen regulären, relativ benannten Eintrag über stdout lesen.
// Kein Pfad aus dem ZIP wird zum Schreiben auf die Festplatte verwendet.
fn extract(b: Vec<u8>) -> Outcome<Vec<u8>> {
    fn word(b: &[u8], i: usize) -> Outcome<usize> {
        Ok(u16::from_le_bytes(b.get(i..i + 2).ok_or(ZIP)?.try_into().unwrap()) as usize)
    }
    fn dword(b: &[u8], i: usize) -> Outcome<usize> {
        Ok(u32::from_le_bytes(b.get(i..i + 4).ok_or(ZIP)?.try_into().unwrap()) as usize)
    }
    let end = b.windows(4).rposition(|w| w == b"PK\x05\x06").ok_or(ZIP)?;
    let count = word(&b, end + 10)?;
    let mut pos = dword(&b, end + 16)?;
    if count > 512 || end + 22 + word(&b, end + 20)? != b.len() || pos + dword(&b, end + 12)? != end
    {
        return Err(ZIP);
    }
    let mut file = None;
    for _ in 0..count {
        if b.get(pos..pos + 4) != Some(b"PK\x01\x02") {
            return Err(ZIP);
        }
        let next = pos + 46 + word(&b, pos + 28)?;
        let name = std::str::from_utf8(b.get(pos + 46..next).ok_or(ZIP)?).map_err(|_| ZIP)?;
        if name.rsplit('/').next() == Some(ryzen::MODULE) {
            if file.is_some()
                || dword(&b, pos + 24)? != ryzen::LENGTH
                || word(&b, pos + 8)? & 1 != 0
                || !matches!(word(&b, pos + 10)?, 0 | 8)
                || name.len() > 180
                || name.split('/').any(|p| {
                    matches!(p, "" | "." | "..")
                        || p.starts_with('-')
                        || !p
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
                })
            {
                return Err(ZIP);
            }
            file = Some(name);
        }
        pos = next + word(&b, pos + 30)? + word(&b, pos + 32)?;
    }
    if pos != end {
        return Err(ZIP);
    }
    let member = file.ok_or(ZIP)?;
    // Windows-tar benötigt für ZIP eine positionierbare Eingabe. Windows löscht
    // die Archivkopie beim Schließen des letzten Dateihandles automatisch.
    let path = std::env::temp_dir().join(format!("SaarOSS-{:032x}.tmp", nonce()?));
    let mut input = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .share_mode(0)
        .custom_flags(0x04000000)
        .attributes(0x100)
        .open(path)
        .map_err(|_| ZIP)?;
    input
        .write_all(&b)
        .and_then(|_| input.rewind())
        .map_err(|_| ZIP)?;
    let sys = folder(37).ok_or(ZIP)?;
    let mut child = Command::new(sys.join("tar.exe"))
        .current_dir(&sys)
        .args(["-xOf", "-", "--", member])
        .env_remove("TAR_OPTIONS")
        .creation_flags(0x08000000)
        .stdin(Stdio::from(input))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| ZIP)?;
    let out = child.stdout.take().ok_or(ZIP)?;
    let reader = thread::spawn(move || {
        let mut buf = Vec::new();
        out.take((ryzen::LENGTH + 1) as u64)
            .read_to_end(&mut buf)
            .map_err(|_| ZIP)?;
        Ok::<_, &str>(buf)
    });
    let deadline = Instant::now() + Duration::from_secs(12);
    let ok = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let data = reader.join().map_err(|_| ZIP)??;
    if ok && data.len() == ryzen::LENGTH {
        Ok(data)
    } else {
        Err(ZIP)
    }
}
fn save_module(base: &Path, b: &[u8]) -> Outcome<()> {
    verify(Part::Module, b)?;
    let dir = base.join("Sensoren");
    let meta = fs::symlink_metadata(&dir).map_err(|_| IO)?;
    if !meta.is_dir() || meta.file_attributes() & 0x400 != 0 {
        return Err(IO);
    }
    let path = dir.join(ryzen::MODULE);
    write_new(&path, b)?;
    ryzen::module(base).map(|_| ())
}
fn write_new(path: &Path, b: &[u8]) -> Outcome<()> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(path)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                EXISTS
            } else {
                IO
            }
        })?;
    let result = f.write_all(b).and_then(|_| f.sync_all());
    drop(f);
    if result.is_err() {
        let _ = fs::remove_file(path);
        return Err(IO);
    }
    Ok(())
}
#[link(name = "bcrypt")]
extern "system" {
    fn BCryptGenRandom(h: Ptr, b: *mut u8, len: u32, flags: u32) -> i32;
}
pub(crate) fn nonce() -> Outcome<u128> {
    let mut rand = [0u8; 16];
    if unsafe { BCryptGenRandom(std::ptr::null_mut(), rand.as_mut_ptr(), 16, 2) } < 0 {
        return Err(STAGE);
    }
    Ok(u128::from_le_bytes(rand))
}
struct Staged {
    path: PathBuf,
    lock: Option<File>,
}
impl Drop for Staged {
    fn drop(&mut self) {
        self.lock.take();
        if self.path.is_file() {
            let _ = fs::remove_file(&self.path);
        }
        if let Some(dir) = self.path.parent() {
            let _ = fs::remove_dir(dir);
        }
    }
}
impl Staged {
    fn new(b: &[u8]) -> Outcome<Self> {
        verify(Part::Driver, b)?;
        let dir = folder(28)
            .ok_or(STAGE)?
            .join(format!("SaarOSS-PawnIO-{:032x}", nonce()?));
        fs::create_dir(&dir).map_err(|_| STAGE)?;
        let path = dir.join("PawnIO_setup.exe");
        if let Err(e) = write_new(&path, b) {
            let _ = fs::remove_dir(&dir);
            return Err(e);
        }
        let mut staged = Self { path, lock: None };
        let mut zone = staged.path.as_os_str().to_os_string();
        zone.push(":Zone.Identifier");
        fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n").map_err(|_| STAGE)?;
        staged.lock = Some(
            OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(&staged.path)
                .map_err(|_| STAGE)?,
        );
        staged.check()?;
        Ok(staged)
    }
    fn check(&self) -> Outcome<()> {
        let f = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&self.path)
            .map_err(|_| STAGE)?;
        verify(Part::Driver, &bounded(&f)?)?;
        if self.lock.is_none() || !ryzen::signed(self.path.to_str().ok_or(STAGE)?) {
            return Err(TRUST);
        }
        Ok(())
    }
}

#[repr(C)]
struct ShellInfo {
    size: u32,
    mask: u32,
    owner: Ptr,
    verb: *const u16,
    file: *const u16,
    params: *const u16,
    dir: *const u16,
    show: i32,
    instance: Ptr,
    id: Ptr,
    class: *const u16,
    key: Ptr,
    hotkey: u32,
    icon: Ptr,
    process: Ptr,
}
#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteExW(info: *mut ShellInfo) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn WaitForSingleObject(h: Ptr, ms: u32) -> u32;
    fn GetExitCodeProcess(h: Ptr, code: &mut u32) -> i32;
    fn CloseHandle(h: Ptr) -> i32;
}
struct Running(Ptr);
impl Drop for Running {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
impl Running {
    fn status(&self) -> Option<&'static str> {
        let mut code = 0;
        unsafe {
            match WaitForSingleObject(self.0, 0) {
                258 => return None,
                0 if GetExitCodeProcess(self.0, &mut code) != 0 => {}
                _ => return Some("Installerstatus unbekannt. Bitte nach Abschluss erneut prüfen."),
            }
        }
        Some(match code {
            0 => "Installer beendet. Der lokale Prüfstatus steht oben.",
            3010 => "Der Installer fordert einen Neustart an. Danach erneut prüfen.",
            1223 | 1602 => CANCEL,
            _ => "Installer ohne Erfolgsbestätigung beendet. Bitte den Prüfstatus beachten.",
        })
    }
}
fn launch(owner: Ptr, staged: &Staged) -> Outcome<Running> {
    staged.check()?;
    let path = wide(staged.path.to_str().ok_or(STAGE)?);
    let work = wide(staged.path.parent().and_then(Path::to_str).ok_or(STAGE)?);
    let verb = wide("open");
    unsafe {
        let mut info: ShellInfo = std::mem::zeroed();
        info.size = std::mem::size_of::<ShellInfo>() as u32;
        info.mask = 0x40 | 0x100;
        info.owner = owner;
        info.verb = verb.as_ptr();
        info.file = path.as_ptr();
        info.dir = work.as_ptr();
        info.show = 1;
        if ShellExecuteExW(&mut info) == 0 || info.process.is_null() {
            return Err("Start abgebrochen oder nicht bestätigt. Bitte Windows-Hinweise beachten.");
        }
        Ok(Running(info.process))
    }
}
enum Ready {
    Module(Vec<u8>),
    Driver(Staged),
}
fn prepare(p: Part, path: Option<PathBuf>, stop: &AtomicBool) -> Outcome<Ready> {
    let mut b = match path {
        Some(f) => bounded(&File::open(f).map_err(|_| IO)?)?,
        None => download::get(p, stop)?,
    };
    if stop.load(Ordering::Acquire) {
        return Err(CANCEL);
    }
    match p {
        Part::Module => {
            if b.starts_with(b"PK\x03\x04") {
                b = extract(b)?;
            }
            verify(p, &b)?;
            Ok(Ready::Module(b))
        }
        Part::Driver => Ok(Ready::Driver(Staged::new(&b)?)),
    }
}
struct Work {
    rx: mpsc::Receiver<Outcome<Ready>>,
    stop: Arc<AtomicBool>,
}
impl Drop for Work {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release)
    }
}
#[derive(Default)]
pub struct Wizard {
    pub cpu: bool,
    pub driver: bool,
    pub installed: bool,
    pub service: crate::kanal::State,
    pub managed: bool,
    change: Option<crate::dienst_setup::Operation>,
    pub previous: bool,
    pub module: bool,
    pub conflict: bool,
    pub message: &'static str,
    pub warning: bool,
    blob: Option<Vec<u8>>,
    exe: Option<Staged>,
    task: Option<Work>,
    running: Option<Running>,
}
impl Wizard {
    pub fn refresh(&mut self) {
        self.service = crate::kanal::state();
        self.managed = crate::dienst_setup::installed();
        self.cpu = ryzen::platform();
        self.driver = ryzen::dll().is_ok();
        self.installed = self.driver || ryzen::installation_present();
        self.module = root().and_then(|d| ryzen::module(&d)).is_ok();
        self.conflict = !self.module
            && root().is_ok_and(|d| {
                d.join("Sensoren")
                    .join(ryzen::MODULE)
                    .try_exists()
                    .unwrap_or(true)
            });
        self.previous = self.cpu
            && !self.module
            && !self.conflict
            && root().is_ok_and(|base| previous_file(&base).is_some());
        if self.module {
            self.blob = None;
        }
        if self.installed && self.running.is_none() {
            self.exe = None;
        }
    }
    pub fn prepared(&self, p: Part) -> bool {
        match p {
            Part::Driver => self.exe.is_some(),
            Part::Module => self.blob.is_some(),
        }
    }
    pub fn busy(&self) -> bool {
        self.running.is_some() || self.task.is_some() || self.change.is_some()
    }
    pub fn cancellable(&self) -> bool {
        self.task.is_some()
    }
    pub fn can_service(&self, add: bool) -> bool {
        !self.busy()
            && if add {
                self.cpu
                    && self.module
                    && self.driver
                    && !self.managed
                    && self.service == crate::kanal::State::Missing
                    && crate::dienst_setup::available()
            } else {
                self.managed
            }
    }
    pub fn allowed(&self, p: Part) -> bool {
        self.cpu
            && !self.busy()
            && match p {
                Part::Module => !self.module && !self.conflict,
                Part::Driver => !self.installed && !self.driver && self.module,
            }
    }
    fn begin(&mut self, p: Part, path: Option<PathBuf>) {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        self.task = Some(Work {
            rx,
            stop: stop.clone(),
        });
        self.message = if path.is_some() {
            "Lokale Datei wird geprüft …"
        } else {
            "GitHub-Download und Prüfung laufen …"
        };
        thread::spawn(move || {
            let _ = tx.send(prepare(p, path, &stop));
        });
    }
    pub fn poll(&mut self) -> bool {
        if let Some(op) = &mut self.change {
            let Some(result) = op.poll() else {
                return false;
            };
            let add = op.add;
            self.change = None;
            self.refresh();
            self.warning = true;
            self.message = match result {
                Ok(())
                    if add
                        && self.managed
                        && matches!(self.service, crate::kanal::State::Running(_)) =>
                {
                    self.warning = false;
                    "Sensordienst läuft. Bei aktiver Messung kommen die Werte in wenigen Sekunden."
                }
                Ok(()) if !add && !self.managed && self.service == crate::kanal::State::Missing => {
                    self.warning = false;
                    "Sensordienst entfernt. PawnIO und das Modul bleiben erhalten."
                }
                Ok(()) => "Windows-Installer beendet. Status noch offen. Bitte erneut prüfen.",
                Err(why) => why,
            };
            return true;
        }
        if let Some(proc) = &self.running {
            if let Some(result) = proc.status() {
                self.running = None;
                self.exe = None;
                self.refresh();
                self.message = result;
                self.warning = !self.driver;
                return true;
            }
        }
        let Some(work) = self.task.as_ref() else {
            return false;
        };
        let result = match work.rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err("Dateiprüfung unterbrochen."),
        };
        let cancelled = work.stop.load(Ordering::Acquire);
        self.task = None;
        self.warning = false;
        self.message = match result {
            _ if cancelled => CANCEL,
            Ok(Ready::Module(b)) => {
                self.blob = Some(b);
                "Modul geprüft. Zum Speichern „Übernehmen“ wählen."
            }
            Ok(Ready::Driver(file)) => {
                self.exe = Some(file);
                "SHA-256 und Windows-Signatur bestätigt. Installer noch nicht gestartet."
            }
            Err(e) => {
                self.warning = true;
                e
            }
        };
        self.refresh();
        true
    }
    pub fn act(&mut self, w: Ptr, job: Job, enabled: bool) {
        if let Some(task) = &self.task {
            if job == Job::Cancel {
                task.stop.store(true, Ordering::Release);
                self.message = "Abbruch angefordert. Die laufende Prüfung wird beendet …";
            }
            return;
        }
        if self.running.is_some() || self.change.is_some() {
            return;
        }
        self.warning = false;
        self.refresh();
        let result = self.do_job(w, job, enabled, |question| unsafe {
            crate::MessageBoxW(
                w,
                wide(question).as_ptr(),
                wide("SaarOSS · Ryzen-Sensoren").as_ptr(),
                0x134,
            ) == 6
        });
        if let Err(e) = result {
            self.warning = true;
            self.message = e
        }
    }
    fn do_job(
        &mut self,
        w: Ptr,
        job: Job,
        enabled: bool,
        ask: impl FnOnce(&str) -> bool,
    ) -> Outcome<()> {
        match job {
            Job::Service(add) => {
                if !self.can_service(add) {
                    return Err("Dienststatus geändert. Bitte erneut prüfen.");
                }
                if !ask(crate::dienst_setup::question(add)) {
                    self.message = "Abgebrochen. Dienst unverändert.";
                    return Ok(());
                }
                self.refresh();
                if !self.can_service(add) {
                    return Err("Dienststatus geändert. Bitte erneut prüfen.");
                }
                self.change = Some(crate::dienst_setup::Operation::begin(add)?);
                self.message = "Windows-Installer geöffnet. Bitte die Windows-Abfrage beachten.";
            }
            Job::Refresh => {
                self.message = "Lokale Prüfung abgeschlossen. Es wurde kein Gerät geöffnet."
            }
            Job::Previous
                if self.allowed(Part::Module) && !self.prepared(Part::Module) && self.previous =>
            {
                let file = previous_file(&root()?).ok_or(IO)?;
                self.begin(Part::Module, Some(file));
            }
            Job::Fetch(p) | Job::Local(p) if self.allowed(p) && !self.prepared(p) => {
                let path = if job == Job::Local(p) {
                    let filter = match p {
                        Part::Driver => "PawnIO Setup 2.2.0\0*.exe\0",
                        Part::Module => "Modul 0.2.11 oder Freigabearchiv\0*.bin;*.zip\0",
                    };
                    let Some(path) = (unsafe {
                        crate::choose_file(w, filter, "Lokale Datei zur Prüfung auswählen")
                    }) else {
                        return Ok(());
                    };
                    Some(path)
                } else {
                    None
                };
                self.begin(p, path);
            }
            Job::Discard(p) => {
                match p {
                    Part::Driver => self.exe = None,
                    Part::Module => self.blob = None,
                }
                self.message = "Vorbereitung verworfen."
            }
            Job::Commit(p) if self.allowed(p) && self.prepared(p) => {
                if enabled {
                    return Err("Bitte zuerst die Ryzen-Messung ausschalten. Danach die Einrichtung fortsetzen.");
                }
                let question=match p{
                    Part::Module=>"Geprüftes AMDFamily17.bin (0.2.11) im Unterordner Sensoren speichern?\n\nVorhandene Dateien bleiben unverändert. Die Messung bleibt aus.",
                    Part::Driver=>"Geprüften PawnIO-Installer 2.2.0 jetzt öffnen?\n\nDer optionale Kernel-Treiber wirkt systemweit. Eine vorhandene Installation kann verändert werden. Windows kann Administratorrechte anfordern. Nur die offizielle signierte Ausgabe wählen. „Unrestricted“ ausgeschaltet lassen. Bei einer Warnung abbrechen.\n\nDie Installation wird im sichtbaren Setup bestätigt. Die Messung bleibt aus."
                };
                if !ask(question) {
                    self.message = CANCEL;
                    return Ok(());
                }
                match p {
                    Part::Module => {
                        save_module(&root()?, self.blob.as_ref().ok_or(IO)?)?;
                        self.refresh();
                        self.message = "Modul gespeichert und erneut geprüft.";
                    }
                    Part::Driver => {
                        if ryzen::installation_present() {
                            self.refresh();
                            return Err("PawnIO bereits vorhanden. Installer gesperrt. Bitte Diagnose öffnen.");
                        }
                        self.running = Some(launch(w, self.exe.as_ref().ok_or(STAGE)?)?);
                        self.message="Installer geöffnet. Nur die signierte Ausgabe wählen. „Unrestricted“ ausgeschaltet lassen.";
                    }
                }
            }
            _ => return Err("Voraussetzungen haben sich geändert. Bitte erneut prüfen."),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Vec<u8> {
        // Künstliches ZIP mit abc/AMDFamily17.bin aus 10.652 Nullbytes (DEFLATE).
        let hex="504b03041400000008003c6c9e5da6f76afa1b0000009c290000130000006162632f414d4446616d696c7931372e62696eedc13101000000c2a0f54f6d094fa0000000000000000000007819504b010214001400000008003c6c9e5da6f76afa1b0000009c2900001300000000000000000000008001000000006162632f414d4446616d696c7931372e62696e504b05060000000001000100410000004c0000000000";
        (0..hex.len())
            .step_by(2)
            .map(|k| u8::from_str_radix(&hex[k..k + 2], 16).unwrap())
            .collect()
    }
    #[test]
    fn archiv_modul_nur_im_speicher() {
        let bytes = extract(sample()).unwrap();
        assert_eq!(bytes, vec![0; ryzen::LENGTH]);
        assert_eq!(verify(Part::Module, &bytes), Err(BAD));
    }
    #[test]
    fn archiv_fehler_und_pfade() {
        let mut b = sample();
        for n in 0..b.len() {
            assert!(extract(b[..n].to_vec()).is_err())
        }
        let at = b.windows(4).rposition(|w| w == b"abc/").unwrap();
        b[at..at + 4].copy_from_slice(b"..//");
        assert_eq!(extract(b), Err(ZIP));
        let mut b = sample();
        let at = b.windows(4).rposition(|w| w == b"PK\x01\x02").unwrap();
        b[at + 24] = 0;
        assert_eq!(extract(b), Err(ZIP));
    }
    #[test]
    fn keine_freigabe_ohne_pruefung() {
        assert_eq!(std::mem::size_of::<ShellInfo>(), 112);
        assert_eq!(PIN.len(), 64);
        assert_eq!(verify(Part::Driver, b"MZ"), Err(BAD));
        assert!(Staged::new(b"kein Installer").is_err());
        let mut wiz = Wizard::default();
        for p in [Part::Module, Part::Driver] {
            assert!(!wiz.allowed(p));
            assert!(wiz
                .do_job(std::ptr::null_mut(), Job::Commit(p), false, |_| panic!())
                .is_err());
        }
        wiz.cpu = true;
        assert!(wiz.allowed(Part::Module));
        assert!(!wiz.allowed(Part::Driver));
        wiz.conflict = true;
        assert!(!wiz.allowed(Part::Module));
    }
    #[test]
    fn kein_ueberschreiben() {
        let dir = std::env::temp_dir().join(format!(
            "SaarOSS-Test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("Test.txt");
        write_new(&file, b"vorhanden").unwrap();
        assert_eq!(write_new(&file, b"neu"), Err(EXISTS));
        assert_eq!(fs::read(&file).unwrap(), b"vorhanden");
        let mut wiz = Wizard::default();
        wiz.begin(Part::Driver, Some(file.clone()));
        let start = Instant::now();
        while !wiz.poll() {
            assert!(start.elapsed().as_secs() < 5);
            thread::sleep(Duration::from_millis(10));
        }
        assert!(wiz.warning && wiz.exe.is_none() && wiz.running.is_none());
        assert_eq!(wiz.message, BAD);
        fs::remove_file(file).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn abbrechen_und_nein() {
        let mut wiz = Wizard {
            cpu: true,
            blob: Some(vec![0]),
            ..Default::default()
        };
        let w = std::ptr::null_mut();
        assert!(wiz
            .do_job(w, Job::Commit(Part::Module), true, |_| panic!())
            .is_err());
        wiz.do_job(w, Job::Commit(Part::Module), false, |_| false)
            .unwrap();
        assert_eq!(wiz.message, CANCEL);
        wiz.module = true;
        // Leerpfad hat weder Datei noch Elternordner. Der Dialog wird nur simuliert.
        wiz.exe = Some(Staged {
            path: PathBuf::new(),
            lock: None,
        });
        wiz.message = "";
        wiz.do_job(w, Job::Commit(Part::Driver), false, |q| {
            assert!(q.contains("systemweit"));
            false
        })
        .unwrap();
        assert_eq!(wiz.message, CANCEL);
        assert!(wiz.running.is_none());
        wiz.exe = None;
        let (tx, rx) = mpsc::channel();
        wiz.task = Some(Work {
            rx,
            stop: Arc::new(AtomicBool::new(false)),
        });
        wiz.blob = None;
        wiz.act(w, Job::Cancel, false);
        assert!(tx.send(Ok(Ready::Module(vec![1]))).is_ok());
        assert!(wiz.poll() && wiz.blob.is_none() && !wiz.busy());
        assert_eq!(wiz.message, CANCEL);
    }
}

#[test]
fn kein_zweites_setup_bei_ungeklaerter_signatur() {
    let mut w = Wizard {
        cpu: true,
        module: true,
        installed: true,
        driver: false,
        ..Default::default()
    };
    assert!(!w.allowed(Part::Driver));
    for job in [
        Job::Fetch(Part::Driver),
        Job::Local(Part::Driver),
        Job::Commit(Part::Driver),
    ] {
        assert!(w
            .do_job(std::ptr::null_mut(), job, false, |_| panic!())
            .is_err());
    }
    assert!(!w.busy());
}
#[test]
fn vorversion_nur_pruefen() {
    let base = std::env::temp_dir().join(format!("SaarOSS-Test-{:032x}", nonce().unwrap()));
    fs::create_dir(&base).unwrap();
    let new = base.join("1.6.0-RC1");
    let old = base.join("SaarOSS-System-Monitor-1.5.6-Windows-x64");
    fs::create_dir(&new).unwrap();
    assert!(previous_file(&new).is_none());
    let dir = old.join("Sensoren");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(ryzen::MODULE);
    write_new(&path, &vec![0; ryzen::LENGTH]).unwrap();
    assert_eq!(previous_file(&new).as_ref(), Some(&path));
    assert!(matches!(
        prepare(Part::Module, previous_file(&new), &AtomicBool::new(false)),
        Err(BAD)
    ));
    assert_eq!(fs::read(&path).unwrap(), vec![0; ryzen::LENGTH]);
    assert!(!new.join("Sensoren").exists());
    fs::remove_file(path).unwrap();
    for folder in [dir, old, new, base] {
        fs::remove_dir(folder).unwrap();
    }
}

#[test]
fn dienst_nur_nach_zustimmung() {
    use crate::kanal::State;
    let mut wizard = Wizard {
        cpu: true,
        module: true,
        driver: true,
        installed: true,
        service: State::Missing,
        ..Default::default()
    };
    assert_eq!(wizard.can_service(true), crate::dienst_setup::available());
    if wizard.can_service(true) {
        wizard
            .do_job(std::ptr::null_mut(), Job::Service(true), true, |q| {
                assert!(q.contains("systemweit") && q.contains("nicht digital signiert"));
                false
            })
            .unwrap();
        assert!(!wizard.busy());
    }
    wizard.service = State::Running(123);
    assert!(!wizard.can_service(true) && !wizard.can_service(false));
    wizard.managed = true;
    wizard
        .do_job(std::ptr::null_mut(), Job::Service(false), false, |q| {
            assert!(q.contains("alle Benutzer"));
            false
        })
        .unwrap();
    assert!(!wizard.busy() && wizard.managed);
    wizard.service = State::Unknown;
    assert!(!wizard.can_service(true));
    wizard.managed = false;
    wizard.module = false;
    wizard.service = State::Missing;
    assert!(!wizard.can_service(true));
}
