// SPDX-License-Identifier: GPL-3.0-only
//! Tageswerte aus benachbarten Messungen. Kein Auffüllen von Ausfällen.
use crate::{model::*, settings};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    thread::JoinHandle,
};
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub tiles: [usize; 4],
    pub log: bool,
    pub price: u32,
    pub games: bool,
    pub tray: bool,
    pub notify: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            tiles: [0, 1, 2, 3],
            price: 0,
            log: false,
            games: false,
            tray: false,
            notify: false,
        }
    }
}
#[derive(Clone, Copy, Default)]
pub struct Meter {
    pub seconds: f64,
    pub sum: f64,
    pub max: f64,
}
impl Meter {
    pub fn mean(self) -> V {
        (self.seconds > 0.).then(|| self.sum / self.seconds)
    }
    pub fn energy(self) -> V {
        (self.seconds > 0.).then(|| self.sum / 3600000.)
    }
    fn merge(&mut self, m: Self) {
        self.seconds += m.seconds;
        self.sum += m.sum;
        self.max = self.max.max(m.max)
    }
    pub fn duration(self) -> String {
        let s = self.seconds as u64;
        if s == 0 && self.seconds == 0. {
            "–".into()
        } else {
            format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
        }
    }
}
#[derive(Clone, Copy, Default)]
pub struct Day(pub [Meter; 8]);
impl Day {
    pub fn energy(&self) -> V {
        [6, 7]
            .into_iter()
            .filter_map(|i| self.0[i].energy())
            .reduce(|a, b| a + b)
    }
    pub fn costs(&self, price: u32) -> V {
        self.energy()
            .filter(|_| price > 0)
            .map(|k| k * price as f64 / 10000.)
    }
    pub fn scope(&self) -> &'static str {
        match (self.0[7].seconds > 0., self.0[6].seconds > 0.) {
            (true, true) => "CPU + GPU",
            (true, false) => "Nur CPU",
            (false, true) => "Nur GPU",
            _ => "Keine Leistungsmessung",
        }
    }
    fn merge(&mut self, d: Self) {
        for (m, n) in self.0.iter_mut().zip(d.0) {
            m.merge(n)
        }
    }
    fn encode(self) -> String {
        let mut s = "SaarOSS-Tag-1\n".to_string();
        for m in self.0 {
            s += &format!("{} {} {}\n", m.seconds, m.sum, m.max)
        }
        s
    }
    fn parse(s: &str) -> Option<Self> {
        let mut it = s.split_ascii_whitespace();
        if it.next()? != "SaarOSS-Tag-1" {
            return None;
        }
        let mut d = Self::default();
        for (i, m) in d.0.iter_mut().enumerate() {
            let mut get = || {
                it.next()?
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && *v >= 0.)
            };
            let cap = [100., 100., 100., 100., 150., 150., 3000., 3000.][i];
            *m = Meter {
                seconds: get()?,
                sum: get()?,
                max: get()?,
            };
            if m.seconds > 100000. || m.max > cap || m.sum > m.seconds * m.max + 0.001 {
                return None;
            }
        }
        it.next().is_none().then_some(d)
    }
}
#[derive(Default)]
pub struct Book {
    pub today: String,
    pub selected: Option<String>,
    pub days: BTreeMap<String, Day>,
    pub failed: bool,
    prev: [Option<(f64, f64)>; 8],
    saving: bool,
    part: Day,
    file: Option<PathBuf>,
    last: f64,
    job: Option<JoinHandle<bool>>,
    dir: Option<PathBuf>,
    checked: bool,
    written: f64,
}
impl Book {
    pub fn open(&mut self) {
        self.dir = settings::path().map(|p| p.with_file_name("Tageswerte"));
        if let Some(dir) = self.dir.clone() {
            self.read(&dir)
        }
    }
    fn read(&mut self, dir: &Path) {
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(e) => {
                self.failed = e.kind() != std::io::ErrorKind::NotFound;
                return;
            }
        };
        for f in entries.flatten() {
            let name = f.file_name();
            let Some(name) = name.to_str() else { continue };
            let Some((key, id)) = name.split_once('_') else {
                continue;
            };
            if key.len() != 10
                || !key.bytes().enumerate().all(|(i, b)| {
                    if i == 4 || i == 7 {
                        b == b'-'
                    } else {
                        b.is_ascii_digit()
                    }
                })
                || !id.ends_with(".tag")
            {
                continue;
            }
            let result = (|| {
                if !f.file_type().ok()?.is_file() || f.metadata().ok()?.len() > 2048 {
                    return None;
                }
                use std::io::Read;
                let mut s = String::new();
                std::fs::File::open(f.path())
                    .ok()?
                    .take(2049)
                    .read_to_string(&mut s)
                    .ok()?;
                if s.len() > 2048 {
                    return None;
                }
                Day::parse(&s)
            })();
            if let Some(d) = result {
                self.days.entry(key.to_string()).or_default().merge(d)
            } else {
                self.failed = true
            }
        }
    }
    pub fn day(&self) -> Day {
        self.days
            .get(self.selected.as_ref().unwrap_or(&self.today))
            .copied()
            .unwrap_or_default()
    }
    pub fn navigate(&mut self, prev: bool) {
        use std::ops::Bound::*;
        let key = self.selected.as_ref().unwrap_or(&self.today).clone();
        let next = if prev {
            self.days.range(..key).next_back()
        } else {
            self.days.range((Excluded(key), Unbounded)).next()
        };
        if let Some((d, _)) = next {
            self.selected = (d != &self.today).then(|| d.clone())
        }
    }
    pub fn tick(&mut self, now: f64, enabled: bool) {
        if !self.checked || now - self.last >= 0.5 || enabled != self.saving {
            self.checked = true;
            self.last = now;
            self.change(crate::date(), enabled);
            if self.job.as_ref().is_some_and(|j| j.is_finished()) {
                self.join()
            }
            if self.saving && self.job.is_none() && now >= self.next_flush() {
                self.flush();
                self.written = now
            }
        }
    }
    fn next_flush(&self) -> f64 {
        self.written + 60.
    }
    fn change(&mut self, date: String, enabled: bool) {
        if date.is_empty() || (date == self.today && enabled == self.saving) {
            return;
        }
        self.finish();
        self.file = None;
        self.part = Day::default();
        self.prev = [None; 8];
        self.today = date;
        self.days.entry(self.today.clone()).or_default();
        self.saving = enabled;
        if enabled {
            let ns = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            self.file = self
                .dir
                .as_ref()
                .map(|p| p.join(format!("{}_{}.tag", self.today, ns)));
            self.failed |= self.file.is_none()
        }
    }
    pub fn feed(&mut self, i: usize, t: f64, v: V) {
        if i >= 8 || self.today.is_empty() {
            return;
        }
        let prev = self.prev[i];
        self.prev[i] = v.filter(|x| x.is_finite() && *x >= 0.).map(|x| (t, x));
        if let (Some((a, x)), Some((_, y))) = (prev, self.prev[i]) {
            let dt = t - a;
            if dt > 0. && dt <= if i == 5 || i == 7 { 4.5 } else { 2.6 } {
                let m = Meter {
                    seconds: dt,
                    sum: dt * (x + y) / 2.,
                    max: x.max(y),
                };
                if let Some(d) = self.days.get_mut(&self.today) {
                    d.0[i].merge(m)
                }
                if self.saving {
                    self.part.0[i].merge(m)
                }
            }
        }
    }
    fn join(&mut self) {
        if let Some(j) = self.job.take() {
            self.failed |= !j.join().unwrap_or(false)
        }
    }
    fn flush(&mut self) {
        if let Some(p) = self.file.clone() {
            if self.part.0.iter().any(|m| m.seconds > 0.) {
                let bytes = self.part.encode();
                self.job = std::thread::Builder::new()
                    .name("Tageswerte".into())
                    .spawn(move || settings::save(&p, &bytes).is_ok())
                    .ok();
                self.failed |= self.job.is_none()
            }
        }
    }
    pub fn finish(&mut self) {
        self.join();
        self.flush();
        self.join()
    }
}
impl Drop for Book {
    fn drop(&mut self) {
        self.finish()
    }
}
#[derive(Default)]
pub struct Games {
    pub enabled: bool,
    pub name: Option<&'static str>,
    pub owned: bool,
    miss: u8,
    paused: bool,
}
impl Games {
    pub fn manual(&mut self) {
        self.owned = false;
        self.paused = self.name.is_some()
    }
    pub fn identify(name: &str) -> Option<&'static str> {
        let lower = name.to_ascii_lowercase();
        match lower.strip_suffix(".exe").unwrap_or(&lower) {
            "bf6" | "bf6game" => Some("Battlefield 6"),
            "diablo iv" | "diabloiv" => Some("Diablo IV"),
            "bf2042" => Some("Battlefield 2042"),
            "cs2" => Some("Counter-Strike 2"),
            "eldenring" => Some("Elden Ring"),
            "cyberpunk2077" => Some("Cyberpunk 2077"),
            "gta5" | "gta5_enhanced" => Some("GTA V"),
            "dota2" => Some("Dota 2"),
            "r5apex" | "r5apex_dx12" => Some("Apex Legends"),
            "bg3" | "bg3_dx11" => Some("Baldur’s Gate 3"),
            _ => None,
        }
    }
    pub fn scan(
        &mut self,
        t: f64,
        detected: Option<&'static str>,
        run: &mut crate::analysis::Runs,
    ) {
        let found = detected.filter(|_| self.enabled);
        if self.enabled && found.is_none() && self.name.is_some() && self.miss < 1 {
            self.miss += 1;
            return;
        }
        self.miss = 0;
        if found != self.name {
            if self.owned && run.active() {
                run.toggle(t)
            }
            self.owned = false;
            self.paused = false;
            self.name = found;
        }
        if found.is_some() && !self.paused && !run.active() {
            run.toggle(t);
            self.owned = true
        }
    }
}
#[derive(Default)]
pub struct Alerts {
    was: [bool; 10],
    last: [V; 10],
}
impl Alerts {
    pub fn check(&mut self, t: f64, d: &Data, enabled: bool) -> Option<String> {
        let mut out = vec![];
        for (i, a) in d.alerts.iter().enumerate() {
            if enabled && a.active && !self.was[i] && self.last[i].map_or(true, |x| t - x >= 60.) {
                out.push(format!(
                    "{} {} (Grenze {})",
                    KEYS[i],
                    pretty(i, d.val(i)),
                    pretty(i, Some(a.limit as f64))
                ));
                self.last[i] = Some(t)
            }
            self.was[i] = a.active && enabled
        }
        (!out.is_empty()).then(|| out.join(" · "))
    }
}
pub fn tooltip(d: &Data) -> String {
    format!(
        "SaarOSS System Monitor\nCPU {}  ·  GPU {}  ·  RAM {}\nCPU {}  ·  GPU {}",
        pct(d.val(0)),
        pct(d.val(1)),
        pct(d.val(2)),
        pretty(5, d.val(5)),
        pretty(4, d.val(4))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{Action, View};
    #[test]
    fn leistung_kosten_luecken() {
        let mut b = Book::default();
        b.change("2026-12-30".into(), false);
        for n in 0..=3600 {
            b.feed(6, n as f64, Some(250.))
        }
        assert_eq!(b.day().energy(), Some(0.25));
        assert_eq!(b.day().costs(3200), Some(0.08));
        assert_eq!(b.day().costs(0), None);
        b.feed(6, 3601., None);
        b.feed(6, 3602., Some(500.));
        b.feed(6, 3800., Some(500.));
        assert_eq!(b.day().energy(), Some(0.25));
        b.feed(7, 3800., Some(0.));
        b.feed(7, 3802., Some(0.));
        assert_eq!(b.day().0[7].energy(), Some(0.));
        assert_eq!(b.day().scope(), "CPU + GPU");
        b.change("2026-12-31".into(), false);
        b.feed(6, 3801., Some(500.));
        assert_eq!(b.day().energy(), None);
        b.navigate(true);
        assert_eq!(b.day().energy(), Some(0.25));
        b.navigate(false);
        assert!(b.selected.is_none());
    }
    #[test]
    fn tagesdateien() {
        let dir = std::env::temp_dir().join(format!(
            "SaarOSS-Tageswerte-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let key = "2026-12-30";
        let mut b = Book::default();
        b.dir = Some(dir.clone());
        b.change(key.into(), false);
        b.feed(6, 0., Some(300.));
        b.feed(6, 1., Some(300.));
        b.finish();
        assert!(!dir.exists());
        b.change(key.into(), true);
        b.feed(6, 2., Some(100.));
        b.feed(6, 4., Some(200.));
        b.flush();
        b.feed(6, 5., Some(200.));
        b.change(key.into(), false);
        assert!(!b.failed);
        drop(b);
        let mut b = Book::default();
        b.read(&dir);
        b.change(key.into(), false);
        assert_eq!(b.day().0[6].sum, 500.);
        assert_eq!(b.day().0[6].seconds, 3.);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let f = std::fs::read_dir(&dir)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        std::fs::write(&f, "SaarOSS-Tag-1\nNaN 2 3").unwrap();
        b.read(&dir);
        assert!(b.failed);
        assert_eq!(b.day().0[6].sum, 500.);
        std::fs::remove_file(f).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn automatische_spiele() {
        let mut v = View::new("Test".into());
        v.opts.games = true;
        v.background(1.);
        let sample = |s: &str| {
            Event::Top(Top::ranked(vec![Proc {
                name: s.into(),
                ..Default::default()
            }]))
        };
        v.data.update(1., sample("BF6Launcher.exe"));
        assert!(!v.data.lab.runs[0].active());
        v.data.update(3., sample("BF6.EXE"));
        assert!(v.data.games.owned && v.data.lab.runs[0].active());
        v.data.update(5., sample(""));
        assert!(v.data.lab.runs[0].active());
        v.data.update(7., sample(""));
        assert!(!v.data.lab.runs[0].active());
        v.apply(Action::Run(0));
        v.data.update(10., sample("Diablo IV.exe"));
        assert_eq!(v.data.games.name, Some("Diablo IV"));
        assert!(!v.data.games.owned);
        v.opts.games = false;
        v.background(11.);
        assert!(v.data.lab.runs[0].active());
        v.apply(Action::Run(0));
        v.opts.games = true;
        v.background(12.);
        v.data.update(14., sample("Diablo IV.exe"));
        v.apply(Action::Run(0));
        v.data.update(16., sample("Diablo IV.exe"));
        assert!(!v.data.lab.runs[0].active());
    }
    #[test]
    fn warnsperre() {
        let mut d = Data::new();
        let mut a = Alerts::default();
        d.alerts[0].enabled = true;
        for n in 0..=3 {
            d.update(
                n as f64,
                Event::Pc(Pc {
                    cpu: Some(95.),
                    ..Default::default()
                }),
            );
            assert_eq!(a.check(n as f64, &d, true).is_some(), n == 3)
        }
        assert_eq!(a.check(6., &d, true), None);
        d.alerts[0].active = false;
        a.check(7., &d, true);
        d.alerts[0].active = true;
        assert!(a.check(8., &d, true).is_none());
        d.alerts[0].active = false;
        a.check(65., &d, true);
        d.alerts[0].active = true;
        assert!(a.check(68., &d, true).is_some());
        assert!(tooltip(&d).contains("95 %"));
    }
    #[test]
    fn profil_migration() {
        let mut v = View::new("Test".into());
        let old = settings::encode(&v)
            .lines()
            .take(12)
            .collect::<Vec<_>>()
            .join("\n")
            .replace("SaarOSS-152", "SaarOSS-140");
        v.opts = Options {
            tiles: [7, 6, 9, 0],
            price: 3523,
            log: true,
            games: true,
            tray: true,
            notify: true,
        };
        let saved = settings::encode(&v);
        assert!(settings::decode(&mut v, &saved.replace("7 6 9 0", "7 7 9 0")).is_none());
        assert_eq!(settings::encode(&v), saved);
        settings::decode(&mut v, &old).unwrap();
        assert_eq!(v.opts, Options::default());
        settings::decode(&mut v, &saved).unwrap();
        assert_eq!(settings::encode(&v), saved);
        v.pick(0, 6);
        assert_eq!(v.opts.tiles, [6, 7, 9, 0]);
        v.pick(1, 1);
        assert_eq!(v.opts.tiles, [6, 1, 9, 0])
    }
}
