// SPDX-License-Identifier: GPL-3.0-only
// Gemeinsame, auf drei Leseabfragen begrenzte PawnIO-Anbindung.
pub(crate) const HASH: &str = "dae74615761b78bdf064dfb3e136252ddcc6fc727d88f14738d0e5800d427a91";
pub(crate) const LENGTH: usize = 10652;
pub(crate) const MODULE: &str = "AMDFamily17.bin";
type Outcome<T> = Result<T, &'static str>;
#[link(name = "bcrypt")]
extern "system" {
    fn BCryptOpenAlgorithmProvider(
        h: &mut Ptr,
        alg: *const u16,
        impl_name: *const u16,
        flags: u32,
    ) -> i32;
    fn BCryptCloseAlgorithmProvider(h: Ptr, flags: u32) -> i32;
    fn BCryptHash(
        h: Ptr,
        secret: Ptr,
        l: u32,
        data: *const u8,
        n: u32,
        digest: *mut u8,
        len: u32,
    ) -> i32;
}
pub(crate) fn digest(data: &[u8]) -> Option<String> {
    let mut hash = [0u8; 32];
    let mut h = nil();
    unsafe {
        if BCryptOpenAlgorithmProvider(&mut h, wide("SHA256").as_ptr(), std::ptr::null(), 0) < 0 {
            return None;
        }
        let code = BCryptHash(
            h,
            nil(),
            0,
            data.as_ptr(),
            data.len() as u32,
            hash.as_mut_ptr(),
            32,
        );
        BCryptCloseAlgorithmProvider(h, 0);
        if code < 0 {
            return None;
        }
    }
    Some(hash.iter().map(|b| format!("{b:02x}")).collect())
}
#[repr(C)]
struct TrustFile {
    size: u32,
    path: *const u16,
    file: Ptr,
    subject: Ptr,
}
#[repr(C)]
struct Trust {
    size: u32,
    callback: Ptr,
    client: Ptr,
    ui: u32,
    revocation: u32,
    choice: u32,
    object: *mut TrustFile,
    action: u32,
    state: Ptr,
    url: Ptr,
    flags: u32,
    context: u32,
    signature: Ptr,
}
#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
pub(crate) fn signed(path: &str) -> bool {
    // Authenticode, nur lokaler Cache, keine Dialoge oder Netzwerkabfragen.
    let guid = Guid(
        0x00aac56b,
        0xcd44,
        0x11d0,
        [0x8c, 0xc2, 0, 0xc0, 0x4f, 0xc2, 0x95, 0xee],
    );
    let Some(lib) = Lib::open("wintrust.dll") else {
        return false;
    };
    let Some(sym) = (unsafe { lib.sym("WinVerifyTrust") }) else {
        return false;
    };
    let verify: unsafe extern "system" fn(isize, &Guid, &mut Trust) -> i32 =
        unsafe { std::mem::transmute(sym) };
    let p = wide(path);
    unsafe {
        let mut f = TrustFile {
            size: size_of::<TrustFile>() as u32,
            path: p.as_ptr(),
            file: nil(),
            subject: nil(),
        };
        let mut t: Trust = zeroed();
        t.size = size_of::<Trust>() as u32;
        t.choice = 1;
        t.ui = 2;
        t.object = &mut f;
        t.flags = 0x1000 | 0x10;
        t.action = 1;
        let ok = verify(-1, &guid, &mut t) == 0;
        t.action = 2;
        verify(-1, &guid, &mut t);
        ok
    }
}
pub(crate) fn platform() -> bool {
    use std::arch::x86_64::__cpuid;
    let id = __cpuid(0);
    let cpu = __cpuid(1);
    id.ebx == 0x68747541
        && id.edx == 0x69746e65
        && id.ecx == 0x444d4163
        && cpu.eax & 0x0fff0ff0 == 0x00A20F10
}
fn directory(id: i32) -> Option<PathBuf> {
    crate::tray::folder(id)
}
pub(crate) fn installation_present() -> bool {
    crate::hardware::pawnio_registered()
        || directory(38)
            .is_none_or(|d| d.join(r"PawnIO\PawnIOLib.dll").try_exists().unwrap_or(true))
}
// Nur die konkrete Dienstregistrierung verwenden, keine Suche nach älteren Paketen.
fn driver_file(raw: &str, windows: &Path, root: &Path) -> Outcome<PathBuf> {
    const ERR:&str="PawnIO-Treiberpfad nicht bestätigt. Keine Neuinstallation starten. Vorhandene Einrichtung prüfen.";
    let raw = raw.trim();
    let raw = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(raw);
    let raw = raw.strip_prefix(r"\??\").unwrap_or(raw);
    let lower = raw.to_ascii_lowercase();
    let driver = if lower.starts_with(r"\systemroot\") {
        windows.join(&raw[r"\systemroot\".len()..])
    } else if lower.starts_with(r"system32\") {
        windows.join(raw)
    } else {
        PathBuf::from(raw)
    };
    let same = |p: PathBuf| p.as_os_str().eq_ignore_ascii_case(driver.as_os_str());
    if !driver.is_absolute() {
        return Err(ERR);
    }
    if same(root.join("PawnIO.sys")) || same(windows.join(r"System32\drivers\PawnIO.sys")) {
        return Ok(driver);
    }
    let leaf = driver
        .parent()
        .and_then(Path::file_name)
        .and_then(|s| s.to_str())
        .ok_or(ERR)?;
    let lower_leaf = leaf.to_ascii_lowercase();
    let suffix = lower_leaf.strip_prefix("pawnio.inf_amd64_").ok_or(ERR)?;
    if suffix.len() != 16
        || !suffix.bytes().all(|c| c.is_ascii_hexdigit())
        || !same(
            windows
                .join(r"System32\DriverStore\FileRepository")
                .join(leaf)
                .join("PawnIO.sys"),
        )
    {
        return Err(ERR);
    }
    Ok(driver)
}
pub(crate) fn dll() -> Outcome<PathBuf> {
    let root = directory(38)
        .ok_or("Windows-Programmordner fehlt.")?
        .join("PawnIO");
    let path = root.join("PawnIOLib.dll");
    if !path.is_file() {
        return Err(if installation_present() {
            "PawnIO ist registriert, aber die Bibliothek fehlt. Einrichtung prüfen."
        } else {
            "PawnIO fehlt. Strg+9 öffnet die optionale Einrichtung."
        });
    }
    let windows = directory(36).ok_or("Windows-Verzeichnis nicht gefunden.")?;
    let driver = driver_file(&crate::hardware::driver_path(), &windows, &root)?;
    if !signed(driver.to_str().ok_or("Treiberpfad ungültig.")?) {
        return Err(
            "Windows konnte die Treibersignatur offline nicht bestätigen. Zugriff bleibt aus.",
        );
    }
    if !signed(path.to_str().ok_or("Bibliothekspfad ungültig.")?) {
        return Err("Windows konnte die Signatur der PawnIO-Bibliothek offline nicht bestätigen. Zugriff bleibt aus.");
    }
    Ok(path)
}
pub(crate) fn approved(bytes: &[u8]) -> bool {
    bytes.len() == LENGTH && digest(bytes).as_deref() == Some(HASH)
}
pub(crate) fn module(parent: &Path) -> Outcome<Vec<u8>> {
    let file = parent.join("Sensoren").join(MODULE);
    let mut bytes = Vec::new();
    std::fs::File::open(file)
        .and_then(|f| f.take((LENGTH + 1) as u64).read_to_end(&mut bytes))
        .map_err(|_| {
            "Sensoren\\AMDFamily17.bin fehlt. Bitte die Anleitung im Sensoren-Ordner beachten."
        })?;
    if !approved(&bytes) {
        return Err("Modul abgelehnt. Erwartet wird AMDFamily17.bin aus der Freigabe 0.2.11.");
    }
    Ok(bytes)
}
type Open = unsafe extern "system" fn(&mut Ptr) -> i32;
type Load = unsafe extern "system" fn(Ptr, *const u8, usize) -> i32;
type Execute = unsafe extern "system" fn(
    Ptr,
    *const u8,
    *const u64,
    usize,
    *mut u64,
    usize,
    &mut usize,
) -> i32;
type Close = unsafe extern "system" fn(Ptr) -> i32;
pub(crate) struct Device {
    handle: Ptr,
    exec: Execute,
    close: Close,
    _lib: Lib,
}
impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            (self.close)(self.handle);
        }
    }
}
impl Device {
    fn open() -> Outcome<Self> {
        let exe = std::env::current_exe().map_err(|_| "Programmordner fehlt.")?;
        let blob = module(exe.parent().ok_or("Programmordner fehlt.")?)?;
        Self::from_blob(&blob)
    }
    pub(crate) fn from_blob(blob: &[u8]) -> Outcome<Self> {
        if !approved(blob) {
            return Err("Modulprüfung fehlgeschlagen.");
        }
        if !platform() {
            return Err("Diese Option unterstützt AMD Ryzen Vermeer, Familie 19h, Modell 21h.");
        }
        let dll = dll()?;
        let lib = Lib::open(dll.to_str().ok_or("Bibliothekspfad ungültig.")?)
            .ok_or("Installierte PawnIOLib.dll nicht ladbar.")?;
        unsafe {
            let symbol = |k| {
                lib.sym(k)
                    .ok_or("Die installierte PawnIO-Schnittstelle ist nicht kompatibel.")
            };
            let open: Open = std::mem::transmute(symbol("pawnio_open")?);
            let load: Load = std::mem::transmute(symbol("pawnio_load")?);
            let exec: Execute = std::mem::transmute(symbol("pawnio_execute")?);
            let close: Close = std::mem::transmute(symbol("pawnio_close")?);
            let mut handle = nil();
            let result = open(&mut handle);
            if result as u32 == 0x80070005 {
                return Err("Windows verweigert den Direktzugriff. Strg+9 öffnet die Einrichtung des optionalen Sensordienstes.");
            }
            if result < 0 || handle.is_null() {
                return Err(
                    "PawnIO ist nicht erreichbar. Windows-Zugriffsrechte bleiben unverändert.",
                );
            }
            let dev = Self {
                handle,
                exec,
                close,
                _lib: lib,
            };
            if load(handle, blob.as_ptr(), blob.len()) < 0 {
                return Err(
                    "PawnIO hat das Sensormodul abgelehnt. Offizielle Ausgabe und Modul prüfen.",
                );
            }
            Ok(dev)
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Sensor {
    Temperature,
    EnergyUnit,
    PackageEnergy,
}
trait Reader {
    fn value(&self, s: Sensor) -> Option<u32>;
}
impl Reader for Device {
    fn value(&self, s: Sensor) -> Option<u32> {
        let (name, index): (&[u8], u64) = match s {
            Sensor::Temperature => (b"ioctl_read_smn\0", 0x59800),
            Sensor::EnergyUnit => (b"ioctl_read_msr\0", 0xc0010299),
            Sensor::PackageEnergy => (b"ioctl_read_msr\0", 0xc001029b),
        };
        let mut out = 0;
        let mut n = 0;
        let hr = unsafe { (self.exec)(self.handle, name.as_ptr(), &index, 1, &mut out, 1, &mut n) };
        (hr >= 0 && n == 1 && out != u64::MAX).then_some(out as u32)
    }
}

fn temperature(raw: u32) -> V {
    let adjust = if raw & 0x80000 != 0 || raw & 0x30000 == 0x30000 {
        49.
    } else {
        0.
    };
    let t = (raw >> 21) as f64 / 8. - adjust;
    (0.1..=125.).contains(&t).then_some(t)
}
#[derive(Default)]
pub(crate) struct Samples {
    last: Option<(u32, u32, f64)>,
}
impl Samples {
    fn power(&mut self, unit: Option<u32>, energy: Option<u32>, t: f64) -> V {
        let prev = self.last.take();
        let exponent = (unit? >> 8) & 31;
        if !(8..=24).contains(&exponent) {
            return None;
        }
        let count = energy?;
        self.last = Some((count, exponent, t));
        let (last, old, at) = prev?;
        let dt = t - at;
        if old != exponent || !(0.1..=4.5).contains(&dt) {
            return None;
        }
        let watts = count.wrapping_sub(last) as f64 / (1u64 << exponent) as f64 / dt;
        // Ein stehender Zähler liefert keine brauchbare Messung auf einem laufenden Ryzen.
        (0.01..=500.).contains(&watts).then_some(watts)
    }
    #[cfg(dienst)]
    pub(crate) fn sample(&mut self, d: &Device, t: f64) -> (V, V) {
        self.read(d, t)
    }
    fn read(&mut self, d: &impl Reader, t: f64) -> (V, V) {
        let temp = d.value(Sensor::Temperature).and_then(temperature);
        let power = self.power(
            d.value(Sensor::EnergyUnit),
            d.value(Sensor::PackageEnergy),
            t,
        );
        (temp, power)
    }
    fn update(&mut self, d: &impl Reader, t: f64, s: &mut Sensors) {
        let (temp, power) = self.read(d, t);
        if let Some(v) = temp {
            s.temp = Some(v);
            s.temperature_source = "Ryzen · Tctl/Tdie über PawnIO".into()
        }
        if let Some(v) = power {
            s.power = Some(v);
            s.power_source = "Ryzen · Paketenergie über PawnIO".into()
        }
        if temp.is_some() || power.is_some() {
            if s.source.is_empty() {
                s.source = "PawnIO".into()
            } else {
                s.source.push_str(" + PawnIO")
            }
        }
        s.status=match (temp.is_some(),power.is_some(),self.last.is_some()){
 (true,true,_)=>"Ryzen-Sensoren aktiv. Die Leistung ist der Mittelwert zwischen zwei Energiezählerständen.",
 (true,false,true)=>"Ryzen-Temperatur aktiv. Warte auf zwei gültige Energiezählerstände.",
 (true,false,_)=>"Ryzen-Temperatur aktiv. Der Paketenergiezähler ist nicht lesbar.",
 (false,true,_)=>"Ryzen-Paketleistung aktiv. Keine gültige Temperatur vom Treiber.",
 _=>"PawnIO verbunden. Warte auf gültige Ryzen-Sensordaten."
 }.into();
    }
}
