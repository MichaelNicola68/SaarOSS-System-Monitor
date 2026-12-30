// SPDX-License-Identifier: GPL-3.0-only
//! Native Linux-Quellen für Mint x86_64.
use crate::model::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
    fs,
    ptr::null_mut,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};
pub type Ptr = *mut c_void;
#[cfg(unix)]
#[link(name = "dl")]
extern "C" {
    fn dlopen(name: *const u8, mode: i32) -> Ptr;
    fn dlsym(lib: Ptr, sym: *const u8) -> Ptr;
    fn dlclose(lib: Ptr) -> i32;
    fn sysconf(name: i32) -> i64;
}
struct Lib(Ptr);
impl Lib {
    #[cfg(unix)]
    fn open(s: &str) -> Option<Self> {
        unsafe {
            let p = dlopen(format!("{s}\0").as_ptr(), 2);
            (!p.is_null()).then(|| Lib(p))
        }
    }
    #[cfg(unix)]
    unsafe fn sym(&self, n: &str) -> Option<Ptr> {
        let p = dlsym(self.0, format!("{n}\0").as_ptr());
        (!p.is_null()).then_some(p)
    }
    #[cfg(not(unix))]
    fn open(_: &str) -> Option<Self> {
        None
    }
    #[cfg(not(unix))]
    unsafe fn sym(&self, _: &str) -> Option<Ptr> {
        let _ = self.0;
        None
    }
}
#[cfg(unix)]
impl Drop for Lib {
    fn drop(&mut self) {
        unsafe {
            dlclose(self.0);
        }
    }
}
include!("workers.rs");
fn read(p: impl AsRef<std::path::Path>) -> String {
    fs::read_to_string(p).unwrap_or_default().trim().to_owned()
}
fn field<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    s.lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(k, _)| k.trim() == key)
        .map(|p| p.1.trim())
}
pub fn cpu_name() -> String {
    field(&read("/proc/cpuinfo"), "model name")
        .unwrap_or("Prozessor")
        .to_owned()
}
pub fn platform() -> crate::analysis::Platform {
    let info = read("/proc/cpuinfo");
    let cores = info
        .split("\n\n")
        .filter_map(|p| Some((field(p, "physical id")?, field(p, "core id")?)))
        .collect::<BTreeSet<_>>()
        .len();
    let os = read("/etc/os-release")
        .lines()
        .find_map(|p| p.strip_prefix("PRETTY_NAME="))
        .unwrap_or("Linux")
        .trim_matches('"')
        .to_owned();
    let uptime = read("/proc/uptime")
        .split_whitespace()
        .next()
        .unwrap_or("0")
        .parse::<f64>()
        .unwrap_or(0.) as u64;
    crate::analysis::Platform {
        os,
        board: read("/sys/class/dmi/id/board_name"),
        firmware: read("/sys/class/dmi/id/bios_version"),
        cores: (cores > 0).then_some(cores),
        uptime,
    }
}
fn cpu_ticks(line: &str) -> Option<(u64, u64)> {
    let mut parts = line.split_whitespace();
    let key = parts.next()?;
    if !key.starts_with("cpu") || key[3..].parse::<u32>().is_err() {
        return None;
    }
    let v = parts
        .take(8)
        .map(|x| x.parse::<u64>())
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    Some((
        v.get(3)?.checked_add(v.get(4).copied().unwrap_or(0))?,
        v.iter().try_fold(0u64, |a, n| a.checked_add(*n))?,
    ))
}
fn ram(s: &str) -> Option<(u64, u64)> {
    let val = |name| {
        field(s, name)?
            .split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()?
            .checked_mul(1024)
    };
    let t = val("MemTotal")?;
    Some((t.checked_sub(val("MemAvailable")?)?, t))
}
fn netline(line: &str) -> Option<(&str, (u64, u64))> {
    let (name, fields) = line.rsplit_once(':')?;
    let mut f = fields.split_ascii_whitespace();
    Some((
        name.trim(),
        (f.next()?.parse().ok()?, f.nth(7)?.parse().ok()?),
    ))
}
fn id(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |v, b| {
        (v ^ b as u64).wrapping_mul(0x100000001b3)
    })
}
fn pc_reader() -> impl FnMut() -> Event {
    let mut old = BTreeMap::new();
    let mut cpus = vec![];
    let mut last = Instant::now();
    move || {
        let t = Instant::now();
        let dt = (t - last).as_secs_f64();
        last = t;
        let vals: Vec<_> = read("/proc/stat").lines().filter_map(cpu_ticks).collect();
        let cores = vals
            .iter()
            .enumerate()
            .map(|(i, x)| cpus.get(i).and_then(|v| core_load(*v, *x)))
            .collect::<Vec<_>>();
        cpus = vals;
        let n = cores.iter().flatten().count();
        let cpu = (n > 0).then(|| cores.iter().flatten().sum::<f64>() / n as f64);
        let freq = read("/proc/cpuinfo")
            .lines()
            .filter_map(|l| field(l, "cpu MHz")?.parse::<f64>().ok())
            .collect::<Vec<_>>();
        let mhz = (!freq.is_empty()).then(|| freq.iter().sum::<f64>() / freq.len() as f64);
        let mut net = vec![];
        let mut next = BTreeMap::new();
        for (name, curr) in read("/proc/net/dev").lines().filter_map(netline) {
            let key = id(name);
            let (rx, tx) = pair_rates(key, &old, curr, dt);
            next.insert(key, curr);
            net.push(Adapter {
                id: key,
                name: name.to_string(),
                rx,
                tx,
            })
        }
        old = next;
        Event::Pc(Pc {
            cpu,
            cores,
            mhz,
            ram: ram(&read("/proc/meminfo")),
            net,
        })
    }
}
fn mountstats(line: &str) -> Option<(&str, (u64, u64))> {
    let f: Vec<_> = line.split_ascii_whitespace().collect();
    Some((
        f.get(2)?,
        (
            f.get(5)?.parse::<u64>().ok()?.checked_mul(512)?,
            f.get(9)?.parse::<u64>().ok()?.checked_mul(512)?,
        ),
    ))
}
fn mounts() -> Vec<(String, String, Option<(u64, u64)>)> {
    let out = std::process::Command::new("/usr/bin/df")
        .env("LC_ALL", "C")
        .args(["-l", "-B1", "--output=source,size,used,target"])
        .output();
    let Ok(out) = out else { return vec![] };
    let mut list = vec![];
    let mut seen = BTreeSet::new();
    for l in String::from_utf8_lossy(&out.stdout).lines() {
        let mut f = l.split_whitespace();
        let Some(dev) = f.next().filter(|s| {
            s.starts_with("/dev/") && !s.starts_with("/dev/loop") && !s.starts_with("/dev/sr")
        }) else {
            continue;
        };
        let (Some(t), Some(u)) = (
            f.next().and_then(|x| x.parse::<u64>().ok()),
            f.next().and_then(|x| x.parse::<u64>().ok()),
        ) else {
            continue;
        };
        let canonical = fs::canonicalize(dev).unwrap_or_else(|_| dev.into());
        let name = canonical
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if seen.insert(name.clone()) {
            list.push((
                name,
                f.collect::<Vec<_>>().join(" "),
                (t >= u && t != 0).then_some((u, t)),
            ))
        }
    }
    list
}
fn disk_reader() -> impl FnMut() -> Event {
    let mut list = vec![];
    let mut tick = 0;
    let mut old = BTreeMap::new();
    let mut last = Instant::now();
    move || {
        if tick == 0 {
            list = mounts()
        }
        tick = (tick + 1) % 10;
        let t = Instant::now();
        let dt = (t - last).as_secs_f64();
        last = t;
        let stats = read("/proc/diskstats")
            .lines()
            .filter_map(mountstats)
            .map(|(name, data)| (id(name), data))
            .collect::<BTreeMap<_, _>>();
        let drives = list
            .iter()
            .map(|(name, path, space)| {
                let key = id(name);
                let (read, write) = stats
                    .get(&key)
                    .map(|v| pair_rates(key, &old, *v, dt))
                    .unwrap_or_default();
                Disk {
                    path: path.clone(),
                    space: *space,
                    read,
                    write,
                }
            })
            .collect();
        old = stats;
        Event::Drives(drives)
    }
}
#[path = "package.rs"]
mod package;
fn extra_reader() -> impl FnMut() -> Event {
    let start = Instant::now();
    let mut package = package::Package::default();
    let mut cooler = crate::kuehlung::Reader::default();
    move || {
        let mut s = Sensors::default();
        for dev in fs::read_dir("/sys/class/hwmon")
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = dev.path();
            let kind = read(path.join("name"));
            let cpu = matches!(
                kind.as_str(),
                "coretemp" | "k10temp" | "zenpower" | "k8temp"
            );
            for ent in fs::read_dir(&path).into_iter().flatten().flatten() {
                let entry = ent.file_name();
                let n = entry.to_string_lossy();
                let Some(base) = n.strip_suffix("_input") else {
                    continue;
                };
                if !(cpu && (base.starts_with("temp") || base.starts_with("power"))
                    || base.starts_with("fan"))
                {
                    continue;
                }
                let label = read(path.join(format!("{base}_label"))).to_lowercase();
                let Ok(v) = read(ent.path()).parse::<f64>() else {
                    continue;
                };
                if !v.is_finite() {
                    continue;
                }
                if base.starts_with("temp")
                    && (label.contains("package") || label == "tctl" || label == "tdie")
                    && (0.1..140.).contains(&(v / 1000.))
                {
                    if s.temp.map_or(true, |prev| prev < v / 1000.) {
                        s.temp = Some(v / 1000.);
                        s.temperature_source = format!("{kind} · {label}");
                    }
                    s.source = kind.clone()
                } else if base.starts_with("power")
                    && label.contains("package")
                    && (0.0..=2.0e9).contains(&v)
                {
                    s.power = Some(v / 1e6);
                    s.power_source = format!("{kind} · {label}");
                    s.source = kind.clone()
                } else if base.starts_with("fan")
                    && (0.0..=30000.).contains(&v)
                    && !kind.contains("gpu")
                    && !label.contains("gpu")
                {
                    match label.replace([' ', '_', '-'], "").as_str() {
                        "wpump" | "wpump+" | "aiopump" | "cpupump" | "cpupumpe" => {
                            s.cooling.pump = Some(v)
                        }
                        "cpuradiatorfan1" | "aioradiatorfan1" => s.cooling.fans[0] = Some(v),
                        "cpuradiatorfan2" | "aioradiatorfan2" => s.cooling.fans[1] = Some(v),
                        _ if label.contains("cpu")
                            && !label.contains("pump")
                            && !label.contains("radiator") =>
                        {
                            s.fan = Some(v);
                            if s.source.is_empty() {
                                s.source = kind.clone()
                            }
                        }
                        _ => (),
                    }
                }
            }
        }
        if let Some(usb) = cooler.poll() {
            if usb.any() || !s.cooling.any() {
                s.cooling = usb
            }
        }
        package.fill(
            &mut s,
            std::path::Path::new("/sys/class/powercap"),
            start.elapsed().as_secs_f64(),
        );
        s.status=if s.temp.is_none(){"Kein CPU-Paketwert über hwmon. Für Ryzen wird ein lesbarer k10temp-Sensor benötigt."}else if s.power.is_none(){"Leistung erfordert einen lesbaren Paketwert über hwmon oder zwei gültige powercap-Messungen."}else{"Lokale CPU-Sensoren aktiv. Der Energiezähler gilt für das CPU-Paket."}.into();
        Event::Sensors(s)
    }
}
fn proc_line(s: &str) -> Option<(u32, String, u64, u64, u64)> {
    let (pid, part) = s.split_once(" (")?;
    let (name, fields) = part.rsplit_once(") ")?;
    let f = fields.split_whitespace().collect::<Vec<_>>();
    let val = |i: usize| f.get(i)?.parse::<u64>().ok();
    Some((
        pid.parse().ok()?,
        name.chars().filter(|c| !c.is_control()).collect(),
        val(19)?,
        val(11)?.checked_add(val(12)?)?,
        val(21)?,
    ))
}
fn process_reader() -> impl FnMut() -> Event {
    #[cfg(unix)]
    let (hz, page) = unsafe { (sysconf(2) as f64, sysconf(30) as f64) };
    #[cfg(not(unix))]
    let (hz, page) = (100., 4096.);
    let count = read("/proc/stat")
        .lines()
        .filter_map(cpu_ticks)
        .count()
        .max(1);
    let mut old = BTreeMap::new();
    let mut last = Instant::now();
    move || {
        let t = Instant::now();
        let dt = (t - last).as_secs_f64();
        last = t;
        let mut next = BTreeMap::new();
        let mut all = vec![];
        for dir in fs::read_dir("/proc").into_iter().flatten().flatten() {
            if dir.file_name().to_string_lossy().parse::<u32>().is_err() {
                continue;
            }
            if let Some((id, name, born, ticks, rss)) = proc_line(&read(dir.path().join("stat"))) {
                let key = (id, born);
                let cpu = delta(old.get(&key).copied(), ticks, dt)
                    .filter(|_| hz > 0.)
                    .map(|n| (n * 100. / hz / count as f64).min(100.));
                next.insert(key, ticks);
                all.push(Proc {
                    name,
                    id,
                    born,
                    cpu,
                    ram: (page > 0.).then_some(rss as f64 * page),
                    change: None,
                })
            }
        }
        old = next;
        Event::Top(Top::ranked(all))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kernel_werte() {
        assert_eq!(cpu_ticks("cpu8 10 5 10 270 5 0 0 0 0"), Some((275, 300)));
        assert_eq!(
            ram("MemTotal: 4000 kB\nMemAvailable: 1000 kB"),
            Some((3072000, 4096000))
        );
        assert_eq!(
            netline(" eth0: 140 1 0 0 0 0 0 0 170 1"),
            Some(("eth0", (140, 170)))
        );
        assert_eq!(
            mountstats("259 1 nvme0n1p1 1 2 3 4 5 6 7 8"),
            Some(("nvme0n1p1", (1536, 3584)))
        );
        let s = format!(
            "123 (Test ) Programm) R {}",
            (4..=25)
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        );
        assert_eq!(
            proc_line(&s),
            Some((123, "Test ) Programm".into(), 22, 29, 24))
        );
        assert_eq!(proc_line("x"), None);
        assert_eq!(cpu_ticks("cpu0"), None);
    }
}
