// SPDX-License-Identifier: GPL-3.0-only
//! Windows x64. Alle Abfragen laufen getrennt vom Fenster.
use crate::model::*;
use std::{
    collections::BTreeMap,
    ffi::c_void,
    mem::{size_of, zeroed},
    ptr::null_mut,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};
include!("system.rs");
#[link(name = "kernel32")]
extern "system" {
    fn GlobalMemoryStatusEx(data: *mut Memory) -> i32;
    fn GetActiveProcessorCount(group: u16) -> u32;
    fn GetLogicalDrives() -> u32;
    fn GetDriveTypeW(path: *const u16) -> u32;
    fn GetDiskFreeSpaceExW(
        path: *const u16,
        avail: *mut u64,
        total: *mut u64,
        free: *mut u64,
    ) -> i32;
    fn CreateFileW(
        path: *const u16,
        access: u32,
        share: u32,
        sec: Ptr,
        creation: u32,
        flags: u32,
        template: Ptr,
    ) -> Ptr;
    fn DeviceIoControl(
        f: Ptr,
        op: u32,
        input: Ptr,
        i: u32,
        output: Ptr,
        o: u32,
        returned: *mut u32,
        ov: Ptr,
    ) -> i32;
    fn CloseHandle(h: Ptr) -> i32;
    fn SetThreadErrorMode(mode: u32, old: *mut u32) -> i32;
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Ptr;
    fn Process32FirstW(h: Ptr, p: *mut Entry) -> i32;
    fn Process32NextW(h: Ptr, p: *mut Entry) -> i32;
    fn OpenProcess(access: u32, inherit: i32, id: u32) -> Ptr;
    fn GetProcessTimes(h: Ptr, created: *mut u64, exit: *mut u64, k: *mut u64, u: *mut u64) -> i32;
    fn K32GetProcessMemoryInfo(h: Ptr, p: *mut ProcessMem, size: u32) -> i32;
}
#[link(name = "iphlpapi")]
extern "system" {
    fn GetIfTable2(t: *mut Ptr) -> u32;
    fn FreeMibTable(t: Ptr);
}
#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(kind: u32, p: Ptr, len: u32, used: *mut u32) -> i32;
}
struct Handle(Ptr);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub fn cpu_name() -> String {
    unsafe {
        let mut b = [0u16; 256];
        let mut len = 512;
        if RegGetValueW(
            -2147483646,
            &wide(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")[0],
            &wide("ProcessorNameString")[0],
            2,
            null_mut(),
            b.as_mut_ptr().cast(),
            &mut len,
        ) == 0
        {
            string(&b)
                .trim()
                .split(" Processor")
                .next()
                .unwrap_or("")
                .replace(" 12-Core", "")
        } else {
            "Prozessor".into()
        }
    }
}
#[repr(C)]
struct Memory {
    length: u32,
    percent: u32,
    total: u64,
    avail: u64,
    rest: [u64; 5],
}
#[repr(C)]
struct IfRow {
    luid: u64,
    index: u32,
    guid: [u32; 4],
    alias: [u16; 257],
    description: [u16; 257],
    alen: u32,
    addresses: [u8; 64],
    mtu: u32,
    kind: u32,
    types: [u32; 5],
    flags: u8,
    status: u32,
    admin: u32,
    state: u32,
    nguid: [u32; 4],
    connection: u32,
    txspeed: u64,
    rxspeed: u64,
    rx: u64,
    inrest: [u64; 8],
    tx: u64,
    outrest: [u64; 8],
}
const _: () = assert!(
    size_of::<IfRow>() == 1352
        && std::mem::offset_of!(IfRow, rx) == 1208
        && std::mem::offset_of!(IfRow, tx) == 1280
);
type Net = BTreeMap<u64, (u64, u64)>;
fn adapters(prev: &mut Net, dt: f64) -> Vec<Adapter> {
    unsafe {
        let mut table = null_mut();
        let mut result = vec![];
        let mut next = Net::new();
        if GetIfTable2(&mut table) == 0 && !table.is_null() {
            let count = *(table as *const u32);
            if count <= 65535 {
                let rows = std::slice::from_raw_parts(
                    (table as *const u8).add(8).cast::<IfRow>(),
                    count as usize,
                );
                for r in rows {
                    if r.status != 1
                        || r.flags & 2 != 0
                        || string(&r.description).starts_with("WAN Miniport")
                        || string(&r.description).starts_with("Hyper-V Virtual Switch Extension")
                    {
                        continue;
                    }
                    let curr = (r.rx, r.tx);
                    let (rx, tx) = pair_rates(r.luid, prev, curr, dt);
                    result.push(Adapter {
                        id: r.luid,
                        name: string(&r.alias),
                        rx,
                        tx,
                    });
                    next.insert(r.luid, curr);
                }
            }
            FreeMibTable(table);
        }
        *prev = next;
        result.sort_by(|a, b| a.name.cmp(&b.name));
        result
    }
}
fn ncpu() -> usize {
    unsafe { GetActiveProcessorCount(0xffff).clamp(1, 4096) as usize }
}
fn pc_reader() -> impl FnMut() -> Event {
    let mut previous = Vec::new();
    let mut net = Net::new();
    let mut last = Instant::now();
    let lib = Lib::open("powrprof.dll");
    move || unsafe {
        let now = Instant::now();
        let dt = (now - last).as_secs_f64();
        last = now;
        let count = ncpu();
        let mut ram: Memory = zeroed();
        ram.length = size_of::<Memory>() as _;
        let mem = (GlobalMemoryStatusEx(&mut ram) != 0 && ram.total >= ram.avail)
            .then(|| (ram.total - ram.avail, ram.total));
        let mut counters = vec![[0u64; 6]; count];
        let mut used = 0;
        let mut cpu = vec![];
        if NtQuerySystemInformation(
            8,
            counters.as_mut_ptr().cast(),
            (count * 48) as _,
            &mut used,
        ) == 0
            && used as usize <= count * 48
        {
            for (i, c) in counters.iter().take(used as usize / 48).enumerate() {
                let val = (c[0], c[1] + c[2]);
                cpu.push(previous.get(i).and_then(|v| core_load(*v, val)));
            }
            previous = counters
                .iter()
                .take(cpu.len())
                .map(|x| (x[0], x[1] + x[2]))
                .collect();
        } else {
            previous.clear();
        }
        let n = cpu.iter().flatten().count();
        let avg = (n > 0).then(|| cpu.iter().flatten().sum::<f64>() / n as f64);
        let mhz = lib.as_ref().and_then(|l| {
            let f: unsafe extern "system" fn(u32, Ptr, u32, Ptr, u32) -> i32 =
                std::mem::transmute(l.sym("CallNtPowerInformation")?);
            let mut power = vec![[0u32; 6]; count];
            if f(
                11,
                null_mut(),
                0,
                power.as_mut_ptr().cast(),
                (count * 24) as _,
            ) == 0
            {
                let vals: Vec<_> = power
                    .iter()
                    .map(|p| p[2])
                    .filter(|x| *x > 0 && *x < 20000)
                    .collect();
                if !vals.is_empty() {
                    return Some(vals.iter().sum::<u32>() as f64 / vals.len() as f64);
                }
            }
            None
        });
        Event::Pc(Pc {
            cpu: avg,
            cores: cpu,
            mhz,
            ram: mem,
            net: adapters(&mut net, dt),
        })
    }
}
fn volume(letter: char) -> Option<(u64, u64)> {
    unsafe {
        let path = wide(&format!(r"\\.\{letter}:"));
        // Nur Zähler, keine Sektor- oder Dateizugriffe. Kein offenes Handle zwischen Abfragen.
        let f = CreateFileW(path.as_ptr(), 0, 7, null_mut(), 3, 0, null_mut());
        if f as isize == -1 {
            return None;
        }
        let h = Handle(f);
        let mut data = [0u64; 11];
        let mut size = 0;
        if DeviceIoControl(
            h.0,
            0x70020,
            null_mut(),
            0,
            data.as_mut_ptr().cast(),
            88,
            &mut size,
            null_mut(),
        ) == 0
        {
            return None;
        }
        // Jede erfolgreiche Anforderung gibt genau ihre eigene Zählerreferenz frei.
        let mut unused = 0;
        DeviceIoControl(
            h.0,
            0x70060,
            null_mut(),
            0,
            null_mut(),
            0,
            &mut unused,
            null_mut(),
        );
        (size >= 16).then(|| (data[0], data[1]))
    }
}
fn disk_reader() -> impl FnMut() -> Event {
    let mut prev = Net::new();
    let mut old = Instant::now();
    let mut cache = BTreeMap::new();
    let mut tick = 0;
    unsafe {
        SetThreadErrorMode(1, null_mut());
    }
    move || unsafe {
        let now = Instant::now();
        let dt = (now - old).as_secs_f64();
        old = now;
        let mask = GetLogicalDrives();
        let mut disks = vec![];
        let mut next = Net::new();
        if tick == 0 {
            cache.clear()
        }
        tick = (tick + 1) % 10;
        for i in 0..26 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let letter = (b'A' + i) as char;
            let path = format!("{letter}:\\");
            let p = wide(&path);
            let ty = GetDriveTypeW(p.as_ptr());
            if !matches!(ty, 2 | 3 | 6) {
                continue;
            }
            let space = *cache.entry(i).or_insert_with(|| {
                let (mut total, mut free) = (0u64, 0u64);
                if GetDiskFreeSpaceExW(p.as_ptr(), null_mut(), &mut total, &mut free) != 0
                    && total > 0
                    && total >= free
                {
                    Some((total - free, total))
                } else {
                    None
                }
            });
            let key = letter as u64;
            let (read, write) = if let Some(curr) = volume(letter) {
                next.insert(key, curr);
                pair_rates(key, &prev, curr, dt)
            } else {
                (None, None)
            };
            disks.push(Disk {
                path,
                space,
                read,
                write,
            });
        }
        prev = next;
        cache.retain(|i, _| mask & (1 << *i) != 0);
        Event::Drives(disks)
    }
}
#[repr(C)]
struct Entry {
    size: u32,
    usage: u32,
    id: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    base: i32,
    flags: u32,
    name: [u16; 260],
}
#[repr(C)]
struct ProcessMem {
    size: u32,
    faults: u32,
    peak: usize,
    working: usize,
    rest: [usize; 6],
}
fn process_reader() -> impl FnMut() -> Event {
    let mut old: BTreeMap<(u32, u64), u64> = BTreeMap::new();
    let mut last = Instant::now();
    move || unsafe {
        let now = Instant::now();
        let dt = (now - last).as_secs_f64();
        last = now;
        let mut next = BTreeMap::new();
        let mut top = Top::default();
        let cpus = ncpu() as f64;
        let snap = CreateToolhelp32Snapshot(2, 0);
        if snap as isize != -1 {
            let h = Handle(snap);
            let mut e: Entry = zeroed();
            e.size = size_of::<Entry>() as u32;
            let mut ok = Process32FirstW(h.0, &mut e);
            while ok != 0 {
                let name = string(&e.name);
                if top.detected.is_none() {
                    top.detected = crate::journal::Games::identify(&name)
                }
                let raw = OpenProcess(0x1000, 0, e.id);
                if !raw.is_null() {
                    let p = Handle(raw);
                    let (mut born, mut end, mut k, mut u) = (0, 0, 0, 0);
                    let cpu = if GetProcessTimes(p.0, &mut born, &mut end, &mut k, &mut u) != 0 {
                        let key = (e.id, born);
                        next.insert(key, k + u);
                        delta(old.get(&key).copied(), k + u, dt)
                            .map(|d| (d / 100000. / cpus).min(100.))
                    } else {
                        None
                    };
                    let mut m: ProcessMem = zeroed();
                    m.size = size_of::<ProcessMem>() as _;
                    let ram = (K32GetProcessMemoryInfo(p.0, &mut m, m.size) != 0)
                        .then_some(m.working as f64);
                    let row = Proc {
                        name,
                        born,
                        change: None,
                        id: e.id,
                        cpu,
                        ram,
                    };
                    if cpu.is_some() || ram.is_some() {
                        top.all.push(row)
                    }
                }
                ok = Process32NextW(h.0, &mut e);
            }
        }
        old = next;
        let mut ranked = Top::ranked(top.all);
        ranked.detected = top.detected;
        Event::Top(ranked)
    }
}

// NVML ist optional. Exportnamen und ABI entsprechen der offiziellen NVIDIA-Schnittstelle.
struct Nv {
    lib: Lib,
    dev: Ptr,
    name: String,
}
impl Drop for Nv {
    fn drop(&mut self) {
        unsafe {
            if let Some(p) = self.lib.sym("nvmlShutdown") {
                let shutdown: unsafe extern "C" fn() -> i32 = std::mem::transmute(p);
                shutdown();
            }
        }
    }
}
impl Nv {
    fn open() -> Option<Self> {
        unsafe {
            let lib = Lib::open("nvml.dll")?;
            let init: unsafe extern "C" fn() -> i32 = std::mem::transmute(lib.sym("nvmlInit_v2")?);
            if init() != 0 {
                return None;
            }
            let mut gpu = Nv {
                lib,
                dev: null_mut(),
                name: String::new(),
            };
            let count: unsafe extern "C" fn(*mut u32) -> i32 =
                std::mem::transmute(gpu.lib.sym("nvmlDeviceGetCount_v2")?);
            let at: unsafe extern "C" fn(u32, *mut Ptr) -> i32 =
                std::mem::transmute(gpu.lib.sym("nvmlDeviceGetHandleByIndex_v2")?);
            let name: unsafe extern "C" fn(Ptr, *mut u8, u32) -> i32 =
                std::mem::transmute(gpu.lib.sym("nvmlDeviceGetName")?);
            let mut n = 0;
            if count(&mut n) != 0 {
                return None;
            }
            for i in 0..n.min(128) {
                let mut h = null_mut();
                let mut b = [0u8; 128];
                if at(i, &mut h) == 0 && name(h, b.as_mut_ptr(), 128) == 0 {
                    let text = String::from_utf8_lossy(
                        &b[..b.iter().position(|v| *v == 0).unwrap_or(128)],
                    )
                    .into_owned();
                    if gpu.dev.is_null() || text.contains("RTX 5070") {
                        gpu.dev = h;
                        gpu.name = text;
                    }
                    if gpu.name.contains("RTX 5070") {
                        break;
                    }
                }
            }
            (!gpu.dev.is_null()).then_some(gpu)
        }
    }
    fn simple(&self, n: &'static str) -> V {
        unsafe {
            let f: unsafe extern "C" fn(Ptr, *mut u32) -> i32 =
                std::mem::transmute(self.lib.sym(n)?);
            let mut x = 0;
            (f(self.dev, &mut x) == 0).then_some(x as f64)
        }
    }
    fn kind(&self, n: &'static str, k: u32) -> V {
        unsafe {
            let f: unsafe extern "C" fn(Ptr, u32, *mut u32) -> i32 =
                std::mem::transmute(self.lib.sym(n)?);
            let mut x = 0;
            (f(self.dev, k, &mut x) == 0).then_some(x as f64)
        }
    }
    fn codec(&self, n: &'static str) -> V {
        unsafe {
            let f: unsafe extern "C" fn(Ptr, *mut u32, *mut u32) -> i32 =
                std::mem::transmute(self.lib.sym(n)?);
            let (mut x, mut us) = (0, 0);
            (f(self.dev, &mut x, &mut us) == 0 && x <= 100).then_some(x as f64)
        }
    }
    fn rpm(&self, i: u32) -> V {
        unsafe {
            let f: unsafe extern "C" fn(Ptr, *mut [u32; 3]) -> i32 =
                std::mem::transmute(self.lib.sym("nvmlDeviceGetFanSpeedRPM")?);
            let mut v = [0x0100000c, i, 0];
            (f(self.dev, &mut v) == 0).then_some(v[2] as f64)
        }
    }
    fn read(&self) -> Gpu {
        unsafe {
            let load = self.lib.sym("nvmlDeviceGetUtilizationRates").and_then(|p| {
                let f: unsafe extern "C" fn(Ptr, *mut [u32; 2]) -> i32 = std::mem::transmute(p);
                let mut a = [0; 2];
                (f(self.dev, &mut a) == 0 && a[0] <= 100).then_some(a[0] as f64)
            });
            let mem = self.lib.sym("nvmlDeviceGetMemoryInfo").and_then(|p| {
                let f: unsafe extern "C" fn(Ptr, *mut [u64; 3]) -> i32 = std::mem::transmute(p);
                let mut a = [0; 3];
                (f(self.dev, &mut a) == 0 && a[0] > 0 && a[2] <= a[0]).then_some((a[2], a[0]))
            });
            let count = self.simple("nvmlDeviceGetNumFans").unwrap_or(1.) as u32;
            let fans = (0..count.min(12))
                .map(|i| {
                    let rate = self.kind("nvmlDeviceGetFanSpeed_v2", i).or_else(|| {
                        if i == 0 {
                            self.simple("nvmlDeviceGetFanSpeed")
                        } else {
                            None
                        }
                    });
                    (rate, self.rpm(i))
                })
                .collect();
            Gpu {
                name: self.name.clone(),
                load,
                mem,
                temp: self.kind("nvmlDeviceGetTemperature", 0),
                watt: self.simple("nvmlDeviceGetPowerUsage").map(|v| v / 1000.),
                core: self.kind("nvmlDeviceGetClockInfo", 0),
                memory: self.kind("nvmlDeviceGetClockInfo", 2),
                fans,
                enc: self.codec("nvmlDeviceGetEncoderUtilization"),
                dec: self.codec("nvmlDeviceGetDecoderUtilization"),
            }
        }
    }
}
fn gpu_reader() -> impl FnMut() -> Event {
    let mut card = None;
    let mut retry = Instant::now();
    move || {
        if card.is_none() && Instant::now() >= retry {
            card = Nv::open();
            retry = Instant::now() + Duration::from_secs(15)
        }
        let v = card.as_ref().map(Nv::read).unwrap_or_else(|| Gpu {
            name: "NVIDIA nicht verfügbar".into(),
            ..Gpu::default()
        });
        if v.load.is_none() && v.temp.is_none() && v.mem.is_none() {
            card = None
        }
        Event::Gpu(v)
    }
}
pub struct Workers {
    pub rx: mpsc::Receiver<(f64, Event)>,
    pub procs: Arc<AtomicBool>,
    end: Arc<AtomicBool>,
    handles: Vec<thread::JoinHandle<()>>,
}
impl Workers {
    pub fn start(zero: Instant) -> Self {
        let (tx, rx) = mpsc::sync_channel(48);
        let procs = Arc::new(AtomicBool::new(false));
        let end = Arc::new(AtomicBool::new(false));
        let mut handles = vec![];
        for i in 0..5 {
            let (tx, stop, show) = (tx.clone(), end.clone(), procs.clone());
            handles.push(thread::spawn(move || {
                let mut read: Box<dyn FnMut() -> Event> = match i {
                    0 => Box::new(pc_reader()),
                    1 => Box::new(gpu_reader()),
                    2 => Box::new(disk_reader()),
                    3 => Box::new(crate::wmi::reader()),
                    _ => Box::new(process_reader()),
                };
                let mut next = Instant::now();
                while !stop.load(Ordering::Relaxed) {
                    if i == 4 && !show.load(Ordering::Relaxed) {
                        thread::park_timeout(Duration::from_millis(220));
                        next = Instant::now();
                        continue;
                    }
                    let data = read();
                    let ms = match &data {
                        Event::Sensors(s)
                            if s.source.is_empty()
                                && !s.cooling.any()
                                && !crate::ryzen::ENABLED.load(Ordering::Acquire) =>
                        {
                            5000
                        }
                        Event::Sensors(_) | Event::Top(_) => 2000,
                        Event::Drives(_) => 1000,
                        _ => 500,
                    };
                    if matches!(
                        tx.try_send((zero.elapsed().as_secs_f64(), data)),
                        Err(mpsc::TrySendError::Disconnected(_))
                    ) {
                        break;
                    }
                    next += Duration::from_millis(ms);
                    if next <= Instant::now() {
                        next = Instant::now() + Duration::from_millis(150)
                    }
                    thread::park_timeout(next.saturating_duration_since(Instant::now()));
                }
            }));
        }
        Self {
            rx,
            procs,
            end,
            handles,
        }
    }
    pub fn poll(&self, data: &mut Data, t: f64) {
        while let Ok((stamp, event)) = self.rx.try_recv() {
            data.update(stamp, event)
        }
        data.expire(t)
    }
}
impl Drop for Workers {
    fn drop(&mut self) {
        self.end.store(true, Ordering::Relaxed);
        for t in &self.handles {
            t.thread().unpark()
        }
        let deadline = Instant::now() + Duration::from_millis(450);
        while Instant::now() < deadline && self.handles.iter().any(|h| !h.is_finished()) {
            thread::sleep(Duration::from_millis(5))
        }
        for h in self.handles.drain(..) {
            if h.is_finished() {
                let _ = h.join();
            }
        }
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLogicalProcessorInformationEx(relation: u32, buffer: Ptr, len: *mut u32) -> i32;
    fn GetTickCount64() -> u64;
}
fn physical() -> Option<usize> {
    unsafe {
        let mut n = 0;
        GetLogicalProcessorInformationEx(0, null_mut(), &mut n);
        if n == 0 || n > 4 * 1024 * 1024 {
            return None;
        }
        let mut buf = vec![0u64; (n as usize + 7) / 8];
        if GetLogicalProcessorInformationEx(0, buf.as_mut_ptr().cast(), &mut n) == 0 {
            return None;
        }
        let (mut i, mut count) = (0, 0);
        while i < n as usize {
            let h = *buf.get(i / 8)?;
            let size = (h >> 32) as usize;
            if size < 8 || size % 8 != 0 || i + size > n as usize {
                return None;
            }
            if h as u32 == 0 {
                count += 1
            }
            i += size;
        }
        (count > 0).then_some(count)
    }
}
pub fn platform() -> crate::analysis::Platform {
    let bios = r"HARDWARE\DESCRIPTION\System\BIOS";
    let nt = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let build = registry(nt, "CurrentBuildNumber");
    let os = if build.parse::<u32>().unwrap_or(0) >= 22000 {
        "Windows 11"
    } else {
        "Windows"
    };
    crate::analysis::Platform {
        os: format!(
            "{} {} · Build {}",
            os,
            registry(nt, "DisplayVersion"),
            build
        ),
        board: format!(
            "{} {}",
            registry(bios, "BaseBoardManufacturer"),
            registry(bios, "BaseBoardProduct")
        )
        .trim()
        .to_owned(),
        firmware: registry(bios, "BIOSVersion"),
        cores: physical(),
        uptime: unsafe { GetTickCount64() / 1000 },
    }
}
