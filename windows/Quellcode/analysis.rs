// SPDX-License-Identifier: GPL-3.0-only
//! Lokale Auswertung von Messreihen. Keine Steuerung des Systems und kein KI-Dienst.
use crate::model::*;
use std::collections::{BTreeMap, VecDeque};
pub struct Platform {
    pub os: String,
    pub board: String,
    pub firmware: String,
    pub cores: Option<usize>,
    pub uptime: u64,
}
#[derive(Default, Clone, Copy)]
pub struct Stat {
    n: u64,
    sum: f64,
    pub max: V,
}
impl Stat {
    fn push(&mut self, v: V) {
        if let Some(x) = v.filter(|n| n.is_finite()) {
            self.n += 1;
            self.sum += x;
            self.max = Some(self.max.unwrap_or(x).max(x))
        }
    }
    pub fn mean(&self) -> V {
        (self.n > 0).then(|| self.sum / self.n as f64)
    }
}
#[derive(Clone, Default)]
pub struct Session {
    pub start: f64,
    pub stop: V,
    pub values: [Stat; 12],
}
impl Session {
    pub fn duration(&self, now: f64) -> String {
        let n = (self.stop.unwrap_or(now) - self.start).max(0.) as u64;
        format!("{:02}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
    }
}
#[derive(Default)]
pub struct Runs {
    pub current: Option<Session>,
    pub previous: Option<Session>,
}
impl Runs {
    pub fn active(&self) -> bool {
        self.current.as_ref().is_some_and(|s| s.stop.is_none())
    }
    pub fn toggle(&mut self, t: f64) {
        if self.active() {
            self.current.as_mut().unwrap().stop = Some(t)
        } else {
            self.previous = self.current.take();
            self.current = Some(Session {
                start: t,
                ..Default::default()
            })
        }
    }
    fn push(&mut self, i: usize, t: f64, v: V) {
        if let Some(s) = self.current.as_mut() {
            if s.stop.is_none() && t >= s.start {
                s.values[i].push(v)
            }
        }
    }
}
#[derive(Default)]
pub struct Lab {
    pub runs: [Runs; 2],
    pub lm_count: usize,
    pub lm_ram: V,
    pub lm_cpu: V,
    pub last_thread: V,
    pub core_max: Track,
    pub focus: Option<(u32, u64)>,
    pub focus_log: VecDeque<(f64, V, V)>,
}
pub fn lm(name: &str) -> bool {
    let s = name.to_lowercase();
    let s = s.trim_end_matches(".exe");
    matches!(
        s,
        "lm studio"
            | "lmstudio"
            | "lm-studio"
            | "llmster"
            | "lms"
            | "lm studio helper"
            | "lmstudio-cli"
            | "lm studio local server"
    ) || s.starts_with("lm studio helpe")
}
impl Lab {
    pub fn running_ai(&self) -> bool {
        self.runs[1].active()
    }
    pub fn feed(&mut self, i: usize, t: f64, v: V) {
        if i < 10 {
            for r in &mut self.runs {
                r.push(i, t, v)
            }
        }
    }
    pub fn thread(&mut self, t: f64, cores: &[V]) {
        let max = cores.iter().copied().flatten().reduce(f64::max);
        self.last_thread = max;
        self.core_max.push(t, max);
        self.runs[0].push(10, t, max)
    }
    pub fn focus(&mut self, id: u32, born: u64) {
        if self.focus == Some((id, born)) {
            self.focus = None
        } else {
            self.focus = Some((id, born))
        }
        self.focus_log.clear()
    }
    pub fn apps(&mut self, t: f64, rows: &[Proc]) {
        let list: Vec<_> = rows.iter().filter(|x| lm(&x.name)).collect();
        self.lm_count = list.len();
        self.lm_ram = list.iter().filter_map(|x| x.ram).reduce(|a, b| a + b);
        self.lm_cpu = list.iter().filter_map(|x| x.cpu).reduce(|a, b| a + b);
        self.runs[1].push(10, t, self.lm_ram.map(|x| x / 1048576.));
        self.runs[1].push(11, t, self.lm_cpu);
        if let Some(key) = self.focus {
            let r = rows.iter().find(|p| (p.id, p.born) == key && p.born != 0);
            self.focus_log
                .push_back((t, r.and_then(|a| a.cpu), r.and_then(|a| a.ram)));
            while self.focus_log.len() > 90
                || self.focus_log.front().is_some_and(|v| t - v.0 > 180.)
            {
                self.focus_log.pop_front();
            }
        }
    }
}
pub struct Note {
    pub title: String,
    pub detail: String,
    pub level: usize,
}
const MAX_GAP: f64 = 1.3;
// Die Uhr der Oberfläche darf eine fehlende Messung nicht ersetzen.
// Für die Dauer zählen die tatsächlichen Zeitpunkte der hohen Proben.
fn sustained(tr: &Track, now: f64, threshold: f64) -> bool {
    let mut samples = tr.points.iter().rev().copied().filter(|(t, _)| *t <= now);
    let Some((latest, Some(value))) = samples.next() else {
        return false;
    };
    if now - latest > MAX_GAP || !value.is_finite() || value < threshold {
        return false;
    }
    let mut previous = latest;
    for (t, v) in samples {
        if previous - t > MAX_GAP || !v.is_some_and(|x| x.is_finite() && x >= threshold) {
            return false;
        }
        // Instant liefert Sekunden als f64. Bei versetztem Start kann die
        // Addition von 6 s um einen Rundungsschritt über der letzten Probe
        // landen. Erst die Differenz auf die Auflösung von Duration runden.
        if std::time::Duration::try_from_secs_f64(latest - t)
            .is_ok_and(|elapsed| elapsed >= std::time::Duration::from_secs(6))
        {
            return true;
        }
        previous = t;
    }
    false
}
fn summary(tr: &Track, now: f64, new: f64, old: f64) -> Option<(f64, f64)> {
    if now < old {
        return None;
    }
    let mut sum = 0.;
    let mut count = 0;
    let mut near = now - new;
    let mut lo = 101_f64;
    for &(t, v) in tr.points.iter().rev() {
        if t > now - new || (new > 0. && t == now - new) {
            // Die erste Probe des jüngeren Fensters zählt nur für die
            // Lückenprüfung, nie doppelt für den Mittelwert.
            if new > 0. && t <= now {
                near = t;
            }
            continue;
        }
        if t < now - old {
            break;
        }
        if near - t > MAX_GAP {
            return None;
        }
        let n = v.filter(|x| x.is_finite())?;
        sum += n;
        count += 1;
        near = t;
        lo = lo.min(n);
    }
    if count < 3 || near > now - old + 0.9 {
        return None;
    }
    Some((sum / count as f64, lo))
}
pub fn diagnose(d: &Data, t: f64) -> Vec<Note> {
    let mut notes = vec![];
    let mut covered = 0;
    for (i,key,threshold,help) in [
  (3,"Grafikspeicher",95.,"Texturqualität oder Modellgröße prüfen. Eine hohe Belegung allein belegt noch keinen Engpass."),
  (2,"Arbeitsspeicher",90.,"Unter Prozesse nach dem größten Arbeitssatz suchen und die Speicherentwicklung beobachten."),
  (0,"Prozessor",90.,"Unter Prozesse die CPU-Liste prüfen. Gleichzeitige Aufgaben können sich ausbremsen."),
  (1,"Grafikkarte",95.,"Bei Spielen Auflösung oder Bildlimit vergleichen. Bei KI-Berechnungen kann diese Last erwünscht sein."),
  (8,"Video-Encoder",90.,"Bei Aufnahmeproblemen Auflösung oder Bildrate der Aufnahme prüfen."),
  (10,"Stärkster CPU-Thread",95.,"Mindestens ein Thread arbeitet fast durchgehend unter hoher Last. Die Gesamtlast kann dabei niedrig bleiben.")
 ]{
  let tr=if i==10{&d.lab.core_max}else{&d.tracks[i]};
  if let Some((mean,low))=summary(tr,t,0.,6.){
   covered+=1;
   if low>=threshold && sustained(tr,t,threshold){
     if i==10&&summary(&d.tracks[0],t,0.,6.).is_some_and(|x|x.0>85.){continue}
     notes.push(Note{title:format!("{key} · Ø {} seit 6 s",pct(Some(mean))),detail:help.into(),level:2})
   }else if matches!(i,0|1|8) &&mean>=50.{
    if let Some((before,_))=summary(tr,t,6.,26.){
     if mean-before>=35.{
      notes.push(Note{title:format!("{key} · {} Prozentpunkte mehr Last",num(mean-before,0)),detail:format!("Ø {} in den letzten 6 s gegenüber {} in den 20 s davor. Geplante Lastwechsel können das erklären.",pct(Some(mean)),pct(Some(before))),level:1})
     }
    }
   }
  }
 }
    if notes.is_empty() {
        let ready = covered > 0;
        notes.push(Note{title:if ready{"Keine anhaltend hohe Last erkannt".into()}else{"Messreihe wird aufgebaut".into()},detail:if ready{format!("{} von 6 Messreihen auswertbar. Der Vergleich mit der vorherigen Last benötigt 26 s ohne Lücken.",covered)}else{"Für die erste Auswertung werden sechs Sekunden zusammenhängende Messwerte benötigt.".into()},level:0})
    }
    notes
}
#[derive(Debug)]
pub struct Frames {
    pub app: String,
    pub fps: f64,
    pub low: V,
    pub mean: f64,
    pub n: usize,
}
fn fields(s: &str, delim: char) -> Vec<String> {
    let (mut out, mut word, mut quoted) = (vec![], String::new(), false);
    let mut closed = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c != '"' {
                word.push(c);
            } else if chars.peek() == Some(&'"') {
                chars.next();
                word.push('"');
            } else {
                quoted = false;
                closed = true;
            }
        } else if c == delim {
            out.push(word.trim().to_owned());
            word.clear();
            closed = false;
            if out.len() >= 256 {
                return vec![];
            }
        } else if closed {
            if !c.is_whitespace() {
                return vec![];
            }
        } else if c == '"' {
            if !word.trim().is_empty() {
                return vec![];
            }
            word.clear();
            quoted = true;
        } else {
            word.push(c)
        }
    }
    if quoted {
        return vec![];
    }
    out.push(word.trim().to_owned());
    out
}
pub fn read_frames(path: &std::path::Path) -> Result<Frames, String> {
    use std::io::Read;
    let bad = "Lokale CSV-Datei bis 64 MiB auswählen.";
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("csv"))
        || !path.is_file()
    {
        return Err(bad.into());
    }
    let file = std::fs::File::open(path).map_err(|_| bad)?;
    let mut s = String::new();
    let max = 64 * 1024 * 1024;
    file.take(max + 1)
        .read_to_string(&mut s)
        .map_err(|_| "Die CSV-Datei muss als UTF-8 vorliegen.")?;
    if s.len() > max as usize {
        return Err(bad.into());
    }
    parse_frames(&s)
}
pub fn parse_frames(s: &str) -> Result<Frames, String> {
    let mut lines = s.trim_start_matches('\u{feff}').lines();
    let h = lines.next().ok_or("Datei ist leer.")?;
    if h.len() > 65536 {
        return Err("Kopfzeile zu lang.".into());
    }
    // Ein Semikolon in einem zitierten Spaltennamen ist kein Trenner.
    let (sep, cols) = [',', ';']
        .into_iter()
        .map(|sep| (sep, fields(h, sep)))
        .find(|(_, cols)| {
            cols.iter().any(|s| {
                s.eq_ignore_ascii_case("FrameTime") || s.eq_ignore_ascii_case("MsBetweenPresents")
            })
        })
        .ok_or("Spalte MsBetweenPresents oder FrameTime fehlt.")?;
    let find = |k: &str| cols.iter().position(|v| v.eq_ignore_ascii_case(k));
    let idx = find("MsBetweenPresents")
        .or_else(|| find("FrameTime"))
        .ok_or("Spalte MsBetweenPresents oder FrameTime fehlt.")?;
    let app = find("Application");
    let pid = find("ProcessID");
    let swap = find("SwapChainAddress");
    let mut groups = BTreeMap::<(String, String, String), Vec<f64>>::new();
    for l in lines {
        if l.len() > 65536 {
            continue;
        }
        let r = fields(l, sep);
        if r.len() != cols.len() {
            continue;
        }
        let Some(v) = r
            .get(idx)
            .and_then(|v| v.replace(',', ".").parse::<f64>().ok())
            .filter(|n| n.is_finite() && *n > 0. && *n < 1e6 && (1000.0 / *n).is_finite())
        else {
            continue;
        };
        // Den vollständigen Quellenschlüssel vergleichen. Nur die Anzeige
        // wird später gekürzt. Die Zeilen- und Dateigrenzen gelten weiterhin.
        let get = |k: Option<usize>| k.and_then(|i| r.get(i)).cloned().unwrap_or_default();
        let key = (get(app), get(pid), get(swap));
        if groups.len() >= 1024 && !groups.contains_key(&key) {
            return Err("Zu viele Bildquellen. Einzelaufzeichnung wählen.".into());
        }
        groups.entry(key).or_default().push(v)
    }
    let ((name, pid, _), mut v) = groups
        .into_iter()
        .max_by_key(|(_, a)| a.len())
        .ok_or("Keine gültigen Bildzeiten in Millisekunden gefunden.")?;
    let n = v.len();
    let mean = v.iter().sum::<f64>() / n as f64;
    v.sort_unstable_by(|a, b| b.total_cmp(a));
    let count = (n + 99) / 100;
    let low = (n >= 100).then(|| 1000. * count as f64 / v[..count].iter().sum::<f64>());
    if !(1000. / mean).is_finite() || low.is_some_and(|v| !v.is_finite()) {
        return Err("Ungültige Bildzeiten.".into());
    }
    let mut app = if name.is_empty() {
        "CSV".to_owned()
    } else {
        display_key(&name)
    };
    if !pid.is_empty() {
        app.push_str(&format!(" · PID {}", display_key(&pid)))
    }
    Ok(Frames {
        app,
        fps: 1000. / mean,
        low,
        mean,
        n,
    })
}
fn display_key(s: &str) -> String {
    if s.chars().nth(128).is_none() {
        return s.to_owned();
    }
    let head: String = s.chars().take(63).collect();
    let tail: String = s.chars().rev().take(64).collect();
    format!("{head}…{}", tail.chars().rev().collect::<String>())
}
