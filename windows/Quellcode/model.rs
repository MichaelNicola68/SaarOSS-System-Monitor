// SPDX-License-Identifier: GPL-3.0-only
//! Messdaten und Auswertung, ohne Abhängigkeit vom Betriebssystem.
use std::collections::{BTreeMap, VecDeque};
pub type V = Option<f64>;
pub const SPANS: [u32; 5] = [60, 300, 900, 1800, 3600];
pub const LAG: f64 = 0.72;
pub const GIB: f64 = 1073741824.;
pub const TEMP: usize = 4;
pub const KEYS: [&str; 10] = [
    "CPU",
    "GPU",
    "Arbeitsspeicher",
    "Grafikspeicher",
    "GPU-Temperatur",
    "CPU-Temperatur",
    "GPU-Leistung",
    "CPU-Leistung",
    "Video-Encoder",
    "Video-Decoder",
];
pub const LIMITS: [u32; 10] = [90, 95, 90, 95, 85, 90, 250, 140, 95, 95];

#[derive(Default, Debug, Clone)]
pub struct Adapter {
    pub id: u64,
    pub name: String,
    pub rx: V,
    pub tx: V,
}
#[derive(Default, Debug, Clone)]
pub struct Pc {
    pub cpu: V,
    pub cores: Vec<V>,
    pub mhz: V,
    pub ram: Option<(u64, u64)>,
    pub net: Vec<Adapter>,
}
#[derive(Default, Debug, Clone)]
pub struct Gpu {
    pub name: String,
    pub load: V,
    pub temp: V,
    pub mem: Option<(u64, u64)>,
    pub watt: V,
    pub core: V,
    pub memory: V,
    pub fans: Vec<(V, V)>,
    pub enc: V,
    pub dec: V,
}
#[derive(Default, Debug, Clone)]
pub struct Sensors {
    pub temperature_source: String,
    pub power_source: String,
    pub status: String,
    pub temp: V,
    pub power: V,
    pub fan: V,
    pub cooling: crate::kuehlung::Cooling,
    pub source: String,
    pub clock: V,
}
#[derive(Default, Debug, Clone)]
pub struct Disk {
    pub path: String,
    pub space: Option<(u64, u64)>,
    pub read: V,
    pub write: V,
}
#[derive(Default, Debug, Clone)]
pub struct Proc {
    pub born: u64,
    pub change: V,
    pub name: String,
    pub id: u32,
    pub cpu: V,
    pub ram: V,
}
#[derive(Default, Debug, Clone)]
pub struct Top {
    pub detected: Option<&'static str>,
    pub all: Vec<Proc>,
    pub cpu: Vec<Proc>,
    pub ram: Vec<Proc>,
}
#[derive(Debug)]
pub enum Event {
    Pc(Pc),
    Gpu(Gpu),
    Sensors(Sensors),
    Drives(Vec<Disk>),
    Top(Top),
}

impl Top {
    pub fn ranked(all: Vec<Proc>) -> Self {
        let mut cpu: Vec<_> = all.iter().filter(|x| x.cpu.is_some()).cloned().collect();
        let mut ram: Vec<_> = all.iter().filter(|x| x.ram.is_some()).cloned().collect();
        cpu.sort_by(|a, b| {
            b.cpu
                .partial_cmp(&a.cpu)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        ram.sort_by(|a, b| {
            b.ram
                .partial_cmp(&a.ram)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        cpu.truncate(5);
        ram.truncate(5);
        Self {
            detected: all
                .iter()
                .find_map(|p| crate::journal::Games::identify(&p.name)),
            all,
            cpu,
            ram,
        }
    }
}
pub fn ratio(pair: Option<(u64, u64)>) -> V {
    pair.and_then(|(used, total)| {
        (total > 0 && used <= total).then(|| 100. * used as f64 / total as f64)
    })
}
pub fn delta(old: Option<u64>, new: u64, dt: f64) -> V {
    if !(0.001..=5.).contains(&dt) {
        return None;
    }
    Some(new.checked_sub(old?)? as f64 / dt)
}
pub fn core_load(prev: (u64, u64), current: (u64, u64)) -> V {
    let total = current.1.checked_sub(prev.1)?;
    let idle = current.0.checked_sub(prev.0)?;
    (total > 0).then(|| 100. * total.saturating_sub(idle) as f64 / total as f64)
}
pub fn pair_rates(id: u64, prev: &BTreeMap<u64, (u64, u64)>, now: (u64, u64), dt: f64) -> (V, V) {
    let before = prev.get(&id);
    (
        delta(before.map(|p| p.0), now.0, dt),
        delta(before.map(|p| p.1), now.1, dt),
    )
}
pub fn network(net: &[Adapter], id: Option<u64>) -> (V, V) {
    let sum = |f: fn(&Adapter) -> V| {
        net.iter()
            .filter(|n| id.is_none() || id == Some(n.id))
            .filter_map(f)
            .reduce(|a, b| a + b)
    };
    (sum(|a| a.rx), sum(|a| a.tx))
}
pub fn num(n: f64, d: usize) -> String {
    format!("{n:.d$}").replace('.', ",")
}
pub fn unit(n: V, d: usize, u: &str) -> String {
    n.map(|v| format!("{} {}", num(v, d), u))
        .unwrap_or_else(|| "–".into())
}
pub fn pct(n: V) -> String {
    unit(n, 0, "%")
}
pub fn pretty(i: usize, v: V) -> String {
    match i {
        4 | 5 => unit(v, 1, "°C"),
        6 | 7 => unit(v, 1, "W"),
        _ => pct(v),
    }
}
pub fn space(pair: Option<(u64, u64)>) -> String {
    match pair {
        Some((u, t)) => format!(
            "{} / {} GiB",
            num(u as f64 / GIB, 1),
            num(t as f64 / GIB, 1)
        ),
        _ => "Keine Messung".into(),
    }
}
pub fn speed(n: V) -> String {
    match n {
        Some(mut v) => {
            let mut i = 0;
            while v >= 1024. && i < 3 {
                v /= 1024.;
                i += 1;
            }
            unit(
                Some(v),
                if i == 0 { 0 } else { 1 },
                ["B/s", "KiB/s", "MiB/s", "GiB/s"][i],
            )
        }
        _ => "–".into(),
    }
}
pub fn span_title(n: u32) -> String {
    if n == 60 {
        "60 Sekunden".into()
    } else {
        format!("{} Minuten", n / 60)
    }
}
pub fn age(sec: f64) -> String {
    let s = sec.round() as u32;
    if s < 60 {
        format!("{s} s")
    } else if s % 60 == 0 {
        format!("{} min", s / 60)
    } else {
        format!("{}:{:02} min", s / 60, s % 60)
    }
}
pub fn scale_limit(peak: f64, auto: bool) -> f64 {
    if auto {
        (peak / 20.).ceil().clamp(1., 5.) * 20.
    } else {
        100.
    }
}
#[derive(Default, Debug, Clone, Copy)]
pub struct Range {
    pub low: V,
    pub high: V,
}
impl Range {
    pub fn add(&mut self, v: V) {
        if let Some(x) = v.filter(|n| n.is_finite()) {
            self.low = Some(x.min(self.low.unwrap_or(x)));
            self.high = Some(x.max(self.high.unwrap_or(x)))
        }
    }
}
#[derive(Default, Debug, Clone, Copy)]
pub struct Alert {
    pub limit: u32,
    pub enabled: bool,
    pub since: V,
    pub active: bool,
}
impl Alert {
    pub fn check(&mut self, now: f64, v: V) {
        if !self.enabled || !v.is_some_and(|x| x >= self.limit as f64) {
            self.since = None;
            self.active = false
        } else {
            let t = *self.since.get_or_insert(now);
            self.active = now - t >= 3.
        }
    }
}
#[derive(Default, Debug, Clone)]
pub struct Track {
    pub points: VecDeque<(f64, V)>,
    pub from: V,
    pub to: V,
    pub at: f64,
}
impl Track {
    pub fn push(&mut self, t: f64, v: V) {
        self.from = self.value(t);
        self.to = v;
        self.at = t;
        self.points.push_back((t, v));
        while self.points.len() > 7400 || self.points.front().is_some_and(|p| p.0 < t - 3603.) {
            self.points.pop_front();
        }
    }
    pub fn value(&self, t: f64) -> V {
        let b = self.to?;
        let a = self.from.unwrap_or(b);
        let x = ((t - self.at) / 0.46).clamp(0., 1.);
        Some(a + (b - a) * x * x * (3. - 2. * x))
    }
    pub fn near(&self, t: f64) -> V {
        let n = self.points.partition_point(|p| p.0 < t);
        [n.saturating_sub(1), n]
            .into_iter()
            .filter_map(|i| self.points.get(i))
            .min_by(|a, b| (a.0 - t).abs().total_cmp(&(b.0 - t).abs()))
            .and_then(|(at, v)| if (at - t).abs() < 0.86 { *v } else { None })
    }
}
#[derive(Default)]
pub struct Data {
    pub book: crate::journal::Book,
    pub games: crate::journal::Games,
    pub lab: crate::analysis::Lab,
    pub pc: Pc,
    pub gpu: Gpu,
    pub extra: Sensors,
    pub drives: Vec<Disk>,
    pub top: Top,
    pub tracks: [Track; 12],
    pub cores: Vec<Track>,
    pub ranges: BTreeMap<String, Range>,
    pub adapter: Option<u64>,
    pub alerts: [Alert; 10],
    pub times: [V; 5],
    pub revision: u64,
}
impl Data {
    pub fn new() -> Self {
        Self {
            alerts: LIMITS.map(|limit| Alert {
                limit,
                ..Default::default()
            }),
            ..Default::default()
        }
    }
    pub fn set_adapter(&mut self, id: Option<u64>) {
        self.adapter = id;
        self.tracks[10] = Track::default();
        self.tracks[11] = Track::default();
        let (a, b) = network(&self.pc.net, id);
        self.tracks[10].to = a;
        self.tracks[11].to = b;
        self.revision += 1;
    }
    pub fn net_name(&self) -> String {
        match self.adapter {
            None => "Alle Adapter".into(),
            Some(id) => self
                .pc
                .net
                .iter()
                .find(|a| a.id == id)
                .map(|a| a.name.clone())
                .unwrap_or("Adapter offline".into()),
        }
    }
    pub fn active(&self) -> Vec<usize> {
        (0..10).filter(|i| self.alerts[*i].active).collect()
    }
    pub fn val(&self, i: usize) -> V {
        self.tracks[i].to
    }
    fn push(&mut self, i: usize, t: f64, v: V) {
        if i < 10 {
            if t - self.tracks[i].at > if i == 5 || i == 7 { 4.5 } else { 2.6 } {
                self.alerts[i].since = None;
                self.alerts[i].active = false
            }
            self.alerts[i].check(t, v)
        }
        self.book.feed(i, t, v);
        self.lab.feed(i, t, v);
        self.tracks[i].push(t, v)
    }
    pub fn update(&mut self, t: f64, e: Event) {
        let k = match e {
            Event::Pc(p) => {
                self.push(0, t, p.cpu);
                self.push(2, t, ratio(p.ram));
                let (rx, tx) = network(&p.net, self.adapter);
                self.push(10, t, rx);
                self.push(11, t, tx);
                self.cores.resize_with(p.cores.len(), Default::default);
                for (a, x) in self.cores.iter_mut().zip(&p.cores) {
                    a.push(t, *x);
                    if a.points.len() > 3 {
                        a.points.pop_front();
                    }
                }
                self.lab.thread(t, &p.cores);
                self.pc = p;
                0
            }
            Event::Gpu(g) => {
                self.push(1, t, g.load);
                self.push(3, t, ratio(g.mem));
                self.push(TEMP, t, g.temp);
                self.push(6, t, g.watt);
                self.push(8, t, g.enc);
                self.push(9, t, g.dec);
                self.gpu = g;
                1
            }
            Event::Sensors(s) => {
                self.push(5, t, s.temp);
                self.push(7, t, s.power);
                self.extra = s;
                2
            }
            Event::Drives(d) => {
                self.drives = d;
                3
            }
            Event::Top(mut p) => {
                let old = self
                    .top
                    .all
                    .iter()
                    .map(|x| ((x.id, x.born), x.ram))
                    .collect::<BTreeMap<_, _>>();
                if self.times[4].is_some_and(|at| t - at < 4.5) {
                    for r in &mut p.all {
                        if r.born != 0 {
                            r.change = r
                                .ram
                                .zip(old.get(&(r.id, r.born)).copied().flatten())
                                .map(|(a, b)| a - b)
                        }
                    }
                }
                self.games.scan(t, p.detected, &mut self.lab.runs[0]);
                self.lab.apps(t, &p.all);
                self.top = p;
                4
            }
        };
        self.times[k] = Some(t);
        self.revision += 1;
        if k < 3 {
            self.record()
        }
    }
    pub fn record(&mut self) {
        for r in self.rows().into_iter().flatten() {
            self.ranges.entry(r.key).or_default().add(r.value);
        }
    }
    pub fn expire(&mut self, t: f64) {
        for (i, timeout) in [4., 4., 8., 12., 8.].iter().enumerate() {
            if self.times[i].is_some_and(|stamp| t - stamp > *timeout) {
                self.update(
                    t,
                    match i {
                        0 => Event::Pc(Pc::default()),
                        1 => Event::Gpu(Gpu::default()),
                        2 => Event::Sensors(Sensors::default()),
                        3 => Event::Drives(vec![]),
                        _ => Event::Top(Top::default()),
                    },
                );
                self.times[i] = None;
            }
        }
    }
    pub fn rows(&self) -> [Vec<Row>; 3] {
        let gpu = &self.gpu;
        let s = &self.extra;
        let cpu = vec![
            row(
                "CPU-Auslastung",
                self.pc.cpu,
                "%",
                0,
                "Durchschnitt der logischen Prozessoren",
            ),
            row(
                if s.clock.is_some() {
                    "CPU-Kerntakt"
                } else {
                    "CPU-Takt · Windows"
                },
                s.clock.or(self.pc.mhz),
                "MHz",
                0,
                if s.clock.is_some() {
                    "Mittlerer Kerntakt laut Hardwaremonitor"
                } else {
                    "Windows-Mittelwert. Kann auf dem Basistakt bleiben und Boost auslassen."
                },
            ),
            row(
                "CPU-Temperatur",
                s.temp,
                "°C",
                1,
                "CPU-Paket oder CPU-Zone · aktuelle Quelle unten im Abschnitt CPU-Messquellen",
            ),
            row(
                "CPU-Leistung",
                s.power,
                "W",
                1,
                "CPU-Paket über WMI oder optional aus dem Ryzen-Energiezähler",
            ),
            row(
                "Arbeitsspeicher",
                ratio(self.pc.ram),
                "%",
                0,
                "Belegter Anteil des physischen Speichers",
            ),
        ];
        let mut v = vec![
            row(
                "GPU-Auslastung",
                gpu.load,
                "%",
                0,
                "GPU-Auslastung laut NVIDIA-Treiber",
            ),
            row(
                "GPU-Temperatur",
                gpu.temp,
                "°C",
                0,
                "Temperatur des Grafikprozessors",
            ),
            row(
                "GPU-Leistung",
                gpu.watt,
                "W",
                1,
                "Leistungsaufnahme der Grafikkarte laut Treiber",
            ),
            row(
                "GPU-Takt",
                gpu.core,
                "MHz",
                0,
                "Aktueller Grafiktakt laut Treiber",
            ),
            row(
                "Speichertakt",
                gpu.memory,
                "MHz",
                0,
                "Takt des Grafikspeichers laut Treiber",
            ),
            row(
                "Grafikspeicher",
                ratio(gpu.mem),
                "%",
                0,
                "Belegter Anteil des Grafikspeichers",
            ),
            row(
                "Video-Encoder",
                gpu.enc,
                "%",
                0,
                "Auslastung der NVIDIA-Videokodierung, z. B. bei Aufnahmen",
            ),
            row(
                "Video-Decoder",
                gpu.dec,
                "%",
                0,
                "Auslastung der NVIDIA-Videodekodierung",
            ),
        ];
        for (i, (pct, rpm)) in gpu
            .fans
            .iter()
            .copied()
            .chain(if gpu.fans.is_empty() {
                Some((None, None))
            } else {
                None
            })
            .enumerate()
        {
            v.push(row(
                &format!("GPU-Lüfter {}", i + 1),
                pct,
                "%",
                0,
                "Lüfter-Sollwert des NVIDIA-Treibers",
            ));
            v.push(row(
                &format!("Drehzahl {}", i + 1),
                rpm,
                "U/min",
                0,
                "Vom Treiber angeforderte Drehzahl, kein Drehzahlsensor",
            ));
        }
        [cpu, v, self.cooling_rows()]
    }
    fn cooling_rows(&self) -> Vec<Row> {
        let s = &self.extra;
        let c = &s.cooling;
        [
            row("Kühlmittel",c.liquid,"°C",1,"Temperatur des Kühlmittels im Kreislauf"),
            row("CPU − Kühlmittel",c.delta(s.temp),"K",1,"CPU-Temperatur minus Kühlmitteltemperatur aus demselben Messzyklus. 1 K Unterschied entspricht 1 °C."),
            row("Pumpe",c.pump,"U/min",0,"Gemeldete Drehzahl der Pumpe bzw. des Pumpenanschlusses"),
            row("Radiatorlüfter 1",c.fans[0],"U/min",0,"Drehzahl am ersten Lüfterkanal der Kühlung"),
            row("Radiatorlüfter 2",c.fans[1],"U/min",0,"Drehzahl am zweiten Lüfterkanal der Kühlung"),
            row("CPU-Anschluss",s.fan,"U/min",0,"Separat gemeldeter CPU-Lüfteranschluss. Das angeschlossene Gerät ist nicht eindeutig bestimmt.")
        ].into_iter().filter(|r|r.value.is_some()).collect()
    }
}
pub struct Row {
    pub key: String,
    pub value: V,
    pub unit: &'static str,
    pub d: usize,
    pub tip: &'static str,
}
fn row(name: &str, value: V, unit: &'static str, d: usize, tip: &'static str) -> Row {
    Row {
        key: name.into(),
        value,
        unit,
        d,
        tip,
    }
}
