// SPDX-License-Identifier: GPL-3.0-only
//! Lokale WMI-Messwerte und optional die gesondert aktivierte Ryzen-Abfrage.
use crate::{
    hardware::{wide, Ptr},
    model::*,
};
use std::ptr::null_mut as nil;
#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const LOC: Guid = Guid(
    0x4590f811,
    0x1d3a,
    0x11d0,
    [0x89, 0x1f, 0, 0xaa, 0, 0x4b, 0x2e, 0x24],
);
const IID: Guid = Guid(
    0xdc12a687,
    0x737f,
    0x11cf,
    [0x88, 0x4d, 0, 0xaa, 0, 0x4b, 0x2e, 0x24],
);
#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(p: Ptr, mode: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(class: &Guid, outer: Ptr, mode: u32, iid: &Guid, object: *mut Ptr) -> i32;
    fn CoSetProxyBlanket(
        obj: Ptr,
        auth: u32,
        authz: u32,
        name: Ptr,
        level: u32,
        imp: u32,
        user: Ptr,
        cap: u32,
    ) -> i32;
}
#[link(name = "oleaut32")]
extern "system" {
    fn SysAllocString(s: *const u16) -> Ptr;
    fn SysFreeString(b: Ptr);
    fn SysStringLen(b: Ptr) -> u32;
    fn VariantClear(v: &mut Variant) -> i32;
}
#[repr(C)]
struct Variant {
    ty: u16,
    pad: [u16; 3],
    val: u64,
    rest: u64,
}
impl Drop for Variant {
    fn drop(&mut self) {
        unsafe {
            VariantClear(self);
        }
    }
}
struct Bstr(Ptr);
impl Bstr {
    fn new(s: &str) -> Option<Self> {
        unsafe {
            let b = SysAllocString(wide(s).as_ptr());
            (!b.is_null()).then(|| Bstr(b))
        }
    }
}
impl Drop for Bstr {
    fn drop(&mut self) {
        unsafe { SysFreeString(self.0) }
    }
}
struct Com(bool);
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}
struct Obj(Ptr);
impl Drop for Obj {
    fn drop(&mut self) {
        unsafe {
            let release: unsafe extern "system" fn(Ptr) -> u32 =
                std::mem::transmute(self.method(2));
            release(self.0);
        }
    }
}
impl Obj {
    unsafe fn method(&self, i: usize) -> Ptr {
        *(*(self.0 as *const *const Ptr)).add(i)
    }
    fn prop(&self, name: &str) -> Option<Variant> {
        unsafe {
            // IWbemClassObject::Get
            let get: unsafe extern "system" fn(
                Ptr,
                *const u16,
                i32,
                &mut Variant,
                Ptr,
                Ptr,
            ) -> i32 = std::mem::transmute(self.method(4));
            let mut v: Variant = std::mem::zeroed();
            (get(self.0, wide(name).as_ptr(), 0, &mut v, nil(), nil()) >= 0).then_some(v)
        }
    }
    fn text(&self, key: &str) -> String {
        if let Some(v) = self.prop(key) {
            if v.ty == 8 && v.val != 0 {
                unsafe {
                    let s = v.val as Ptr;
                    return String::from_utf16_lossy(std::slice::from_raw_parts(
                        s.cast(),
                        SysStringLen(s).min(512) as usize,
                    ));
                }
            }
        }
        String::new()
    }
    fn num(&self, key: &str) -> V {
        let v = self.prop(key)?;
        let n = match v.ty {
            4 => f32::from_bits(v.val as u32) as f64,
            5 => f64::from_bits(v.val),
            19 => v.val as u32 as f64,
            3 => v.val as i32 as f64,
            _ => return None,
        };
        n.is_finite().then_some(n)
    }
}
fn query(provider: &str) -> Option<Sensors> {
    unsafe {
        let mut raw = nil();
        if CoCreateInstance(&LOC, nil(), 1, &IID, &mut raw) < 0 || raw.is_null() {
            return None;
        }
        let loc = Obj(raw);
        let ns = Bstr::new(&format!(r"ROOT\{provider}"))?;
        // IWbemLocator::ConnectServer
        let connect: unsafe extern "system" fn(
            Ptr,
            Ptr,
            Ptr,
            Ptr,
            Ptr,
            i32,
            Ptr,
            Ptr,
            *mut Ptr,
        ) -> i32 = std::mem::transmute(loc.method(3));
        let mut raw = nil();
        if connect(
            loc.0,
            ns.0,
            nil(),
            nil(),
            nil(),
            0x80,
            nil(),
            nil(),
            &mut raw,
        ) < 0
            || raw.is_null()
        {
            return None;
        }
        let svc = Obj(raw);
        if CoSetProxyBlanket(svc.0, 10, 0, nil(), 3, 3, nil(), 0) < 0 {
            return None;
        }
        // IWbemServices::ExecQuery, nur die benötigten Felder, nur lokal
        let exec: unsafe extern "system" fn(Ptr, Ptr, Ptr, i32, Ptr, *mut Ptr) -> i32 =
            std::mem::transmute(svc.method(20));
        let lang = Bstr::new("WQL")?;
        let perf = provider == "CIMV2";
        let zone = provider == "WMI";
        let q = Bstr::new(if perf {
            "SELECT Name,Temperature FROM Win32_PerfFormattedData_Counters_ThermalZoneInformation"
        } else if zone {
            "SELECT InstanceName,CurrentTemperature FROM MSAcpi_ThermalZoneTemperature"
        } else {
            "SELECT SensorType, Identifier, Name, Value FROM Sensor WHERE SensorType='Temperature' OR SensorType='Power' OR SensorType='Fan' OR SensorType='Clock'"
        })?;
        let mut raw = nil();
        if exec(svc.0, lang.0, q.0, 0x30, nil(), &mut raw) < 0 || raw.is_null() {
            return None;
        }
        let items = Obj(raw);
        // IEnumWbemClassObject::Next mit begrenzter Wartezeit
        let next: unsafe extern "system" fn(Ptr, i32, u32, *mut Ptr, *mut u32) -> i32 =
            std::mem::transmute(items.method(4));
        let mut set = Selector::default();
        for _ in 0..1024 {
            let mut row = nil();
            let mut count = 0;
            if next(items.0, 300, 1, &mut row, &mut count) < 0 || count != 1 || row.is_null() {
                break;
            }
            let obj = Obj(row);
            if perf {
                if let Some(t) = obj
                    .num("Temperature")
                    .and_then(|k| cpu_zone(&obj.text("Name"), k * 10.))
                {
                    set.data.temp = Some(set.data.temp.unwrap_or(t).max(t))
                }
            } else if zone {
                if let Some(t) = obj
                    .num("CurrentTemperature")
                    .and_then(|k| cpu_zone(&obj.text("InstanceName"), k))
                {
                    set.data.temp = Some(set.data.temp.unwrap_or(t).max(t))
                }
            } else if let Some(v) = obj.num("Value") {
                set.accept(
                    &obj.text("Identifier"),
                    &obj.text("SensorType"),
                    &obj.text("Name"),
                    v,
                )
            }
        }
        let mut s = set.finish();
        if s.temp.is_none()
            && s.power.is_none()
            && s.clock.is_none()
            && s.fan.is_none()
            && !s.cooling.any()
        {
            return None;
        }
        s.source = match provider {
            "CIMV2" => "Windows CPU-Zone",
            "WMI" => "ACPI-CPU-Zone",
            p => p,
        }
        .into();
        if s.temp.is_some() {
            s.temperature_source = s.source.clone()
        }
        if s.power.is_some() {
            s.power_source = s.source.clone()
        }
        Some(s)
    }
}
#[derive(Default)]
struct Selector {
    data: Sensors,
    priority: u8,
    clocks: Vec<f64>,
}
impl Selector {
    fn accept(&mut self, id: &str, ty: &str, name: &str, v: f64) {
        if !v.is_finite() {
            return;
        }
        let id = id.to_lowercase();
        let name = name.trim().to_lowercase();
        let cpu =
            id.starts_with("/amdcpu/") || id.starts_with("/intelcpu/") || id.starts_with("/cpu/");
        match ty.to_lowercase().as_str() {
            "temperature" if cpu && (0.1..=140.).contains(&v) => {
                let rank = if name.contains("tctl/tdie") || name == "cpu package" {
                    3
                } else if name.contains("tdie") || name == "cpu (tctl)" {
                    2
                } else if name == "core (tctl/tdie)" || name == "cpu cores" || name == "core (tctl)"
                {
                    1
                } else {
                    0
                };
                if rank > self.priority {
                    self.priority = rank;
                    self.data.temp = Some(v)
                }
            }
            "power"
                if cpu
                    && (0.0..=2000.).contains(&v)
                    && (name.contains("package") || name == "cpu ppt") =>
            {
                self.data.power = Some(v)
            }
            "fan"
                if !id.contains("gpu") && !name.contains("gpu") && (0.0..=30000.).contains(&v) =>
            {
                match name.replace(['_', '-', ' '], "").as_str() {
                    "aiopump" | "cpupump" | "wpump" | "wpump+" | "waterpump" | "cpupumpe"
                    | "aiopumpe" => self.data.cooling.pump = Some(v),
                    "cpuradiatorfan"
                    | "cpuradiatorfan1"
                    | "aioradiatorfan1"
                    | "cpuradiatorlüfter1" => self.data.cooling.fans[0] = Some(v),
                    "cpuradiatorfan2" | "aioradiatorfan2" | "cpuradiatorlüfter2" => {
                        self.data.cooling.fans[1] = Some(v)
                    }
                    _ if name.contains("cpu")
                        && !name.contains("pump")
                        && !name.contains("radiator") =>
                    {
                        self.data.fan = Some(v)
                    }
                    _ => (),
                }
            }
            "temperature"
                if !id.contains("gpu")
                    && (0.1..=100.).contains(&v)
                    && matches!(
                        name.as_str(),
                        "cpu coolant"
                            | "cpu liquid temperature"
                            | "aio coolant"
                            | "aio liquid temperature"
                            | "cpu-kühlmittel"
                            | "aio-kühlmittel"
                    ) =>
            {
                self.data.cooling.liquid = Some(v)
            }
            "clock"
                if cpu
                    && name.contains("core")
                    && !name.contains("effective")
                    && (1.0..=15000.).contains(&v) =>
            {
                self.clocks.push(v)
            }
            _ => (),
        }
    }
    fn finish(mut self) -> Sensors {
        if !self.clocks.is_empty() {
            self.data.clock = Some(self.clocks.iter().sum::<f64>() / self.clocks.len() as f64)
        }
        self.data
    }
}
fn cpu_zone(name: &str, k: f64) -> V {
    let upper = name.to_ascii_uppercase();
    let label = upper.rsplit(['\\', '.']).next()?.split('_').next()?;
    let c = k / 10. - 273.15;
    (matches!(label, "CPU" | "CPU0" | "CPU1" | "CPUZ" | "TCPU" | "CPUT")
        && (1.0..=125.).contains(&c))
    .then_some(c)
}
#[test]
fn acpi() {
    assert!(cpu_zone(r"ACPI\ThermalZone\TZ00_0", 3290.).is_none());
    assert!(cpu_zone("CPU0_0", 0.).is_none());
    assert!((cpu_zone(r"ACPI\ThermalZone\CPUZ_0", 3290.).unwrap() - 55.85).abs() < 0.01)
}
fn merge(a: &mut Sensors, b: Sensors) {
    let mut changed = false;
    if a.temp.is_none() && b.temp.is_some() {
        a.temp = b.temp;
        a.temperature_source = b.temperature_source;
        changed = true
    }
    if a.power.is_none() && b.power.is_some() {
        a.power = b.power;
        a.power_source = b.power_source;
        changed = true
    }
    if a.fan.is_none() && b.fan.is_some() {
        a.fan = b.fan;
        changed = true
    }
    if !a.cooling.any() && b.cooling.any() {
        a.cooling = b.cooling;
    }
    if a.clock.is_none() && b.clock.is_some() {
        a.clock = b.clock;
        changed = true
    }
    if changed {
        if !a.source.is_empty() {
            a.source.push_str(" + ")
        }
        a.source.push_str(&b.source)
    }
}
pub fn reader() -> impl FnMut() -> Event {
    let com = Com(unsafe { CoInitializeEx(nil(), 0) >= 0 });
    let mut cooler = crate::kuehlung::Reader::default();
    let mut ryzen = crate::ryzen::Monitor::default();
    move || {
        let _keep = &com;
        let mut s = Sensors::default();
        if com.0 {
            for name in [
                "LibreHardwareMonitor",
                "OpenHardwareMonitor",
                "WMI",
                "CIMV2",
            ] {
                if (name == "WMI" || name == "CIMV2") && s.temp.is_some() {
                    continue;
                }
                if name == "OpenHardwareMonitor"
                    && s.temp.is_some()
                    && s.power.is_some()
                    && s.cooling.any()
                {
                    continue;
                }
                if let Some(values) = query(name) {
                    merge(&mut s, values)
                }
            }
        }
        s.status=if s.power.is_some()&&s.temp.is_some(){"Beide Messwerte werden lokal über WMI bereitgestellt."}else{"Optional für Ryzen 5000 Vermeer · Hinweise im Programmordner unter Sensoren / ANLEITUNG.txt"}.into();
        ryzen.poll(&mut s);
        if let Some(usb) = cooler.poll() {
            if usb.any() || !s.cooling.any() {
                s.cooling = usb
            }
        }
        Event::Sensors(s)
    }
}
#[test]
fn verschiedene_quellen() {
    let mut a = Sensors {
        temp: Some(61.),
        temperature_source: "A".into(),
        source: "A".into(),
        ..Default::default()
    };
    let b = Sensors {
        power: Some(75.),
        temp: Some(48.),
        power_source: "B".into(),
        source: "B".into(),
        ..Default::default()
    };
    merge(&mut a, b);
    assert_eq!((a.temp, a.power), (Some(61.), Some(75.)));
    assert_eq!(a.temperature_source, "A");
    assert_eq!(a.power_source, "B");
}
#[test]
fn sensor_names() {
    let mut s = Selector::default();
    s.accept(
        "/gpu-nvidia/0/temperature/0",
        "Temperature",
        "CPU Package",
        95.,
    );
    s.accept(
        "/amdcpu/0/temperature/0",
        "Temperature",
        "Core (Tctl/Tdie)",
        66.5,
    );
    s.accept("/amdcpu/0/power/0", "Power", "CPU Package", 65.);
    s.accept("/gpu-nvidia/0/fan/0", "Fan", "GPU Fan", 980.);
    s.accept(
        "/amdcpu/0/temperature/2",
        "Temperature",
        "CPU Package",
        f64::NAN,
    );
    let v = s.finish();
    assert_eq!((v.temp, v.power, v.fan), (Some(66.5), Some(65.), None))
}

#[test]
fn kuehlkanal_zuordnung() {
    let mut a = Selector::default();
    a.accept("/gpu/0", "Fan", "AIO Pump", 2800.);
    a.accept("/board/0", "Temperature", "Water", 26.);
    a.accept("/board/0", "Fan", "CPU_FAN", 834.);
    assert!(!a.data.cooling.any());
    a.accept("/board/0", "Fan", "CPU Pump", 2000.);
    a.accept("/board/0", "Temperature", "CPU Coolant", 30.);
    a.accept("/board/0", "Fan", "CPU radiator fan 1", 1066.);
    a.accept("/board/0", "Fan", "CPU radiator fan 2", f64::NAN);
    let mut s = Sensors::default();
    merge(&mut s, a.finish());
    assert_eq!(
        (s.fan, s.cooling.pump, s.cooling.liquid, s.cooling.fans),
        (Some(834.), Some(2000.), Some(30.), [Some(1066.), None])
    );
}
