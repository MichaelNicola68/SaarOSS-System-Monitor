// SPDX-License-Identifier: GPL-3.0-only
//! Ergänzt hwmon bei Bedarf um einen lesbaren CPU-Paketzähler.
use super::{read, Sensors, V};
use std::path::{Path, PathBuf};
#[derive(Default)]
pub(super) struct Package {
    last: Option<(PathBuf, u64, f64)>,
}
impl Package {
    fn sample(&mut self, path: PathBuf, value: u64, now: f64) -> V {
        let (p, before, at) = self.last.replace((path.clone(), value, now))?;
        let dt = now - at;
        if path != p || !(0.1..=4.5).contains(&dt) {
            return None;
        }
        // Bei Rücksetzung oder Zählerüberlauf das betroffene Intervall auslassen.
        let watts = value.checked_sub(before)? as f64 / 1e6 / dt;
        (0.0..=2000.).contains(&watts).then_some(watts)
    }
    pub(super) fn fill(&mut self, s: &mut Sensors, root: &Path, now: f64) {
        if s.power.is_some() {
            self.last = None;
            return;
        }
        let mut blocked = false;
        let mut paths = std::fs::read_dir(root)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect::<Vec<_>>();
        paths.sort();
        for p in paths {
            let Some(dir) = p.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !(cfg!(all(test, windows)) && dir == "test-package")
                && (!(dir.starts_with("intel-rapl:") || dir.starts_with("amd-rapl:"))
                    || dir.matches(':').count() != 1)
            {
                continue;
            }
            if read(p.join("name")) != "package-0" {
                continue;
            }
            let path = p.join("energy_uj");
            let Ok(energy) = read(&path).parse::<u64>() else {
                blocked = true;
                continue;
            };
            s.power = self.sample(path, energy, now);
            s.power_source = if s.power.is_some() {
                "Linux powercap · package-0"
            } else {
                "Linux powercap · warte auf nächste Messung"
            }
            .into();
            if s.source.is_empty() {
                s.source = "powercap".into()
            }
            return;
        }
        self.last = None;
        if blocked {
            s.power_source = "Linux powercap · Zähler nicht lesbar".into()
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn package_power() {
        let mut p = Package::default();
        let feed = |p: &mut Package, n, t| p.sample("pkg".into(), n, t);
        assert_eq!(feed(&mut p, 100, 0.), None);
        assert_eq!(feed(&mut p, 160000100, 2.), Some(80.));
        assert_eq!(feed(&mut p, 30, 4.), None);
        assert_eq!(feed(&mut p, 60000030, 50.), None);
        assert_eq!(p.sample("other".into(), 100000030, 52.), None);
        assert_eq!(p.sample("other".into(), 9900000000, 54.), None);
    }
    #[test]
    fn sysfs_readonly() {
        let root =
            std::env::temp_dir().join(format!("SaarOSS-Test-Powercap-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let p = root.join(if cfg!(windows) {
            "test-package"
        } else {
            "intel-rapl:0"
        });
        std::fs::create_dir(&p).unwrap();
        let name = p.join("name");
        let cnt = p.join("energy_uj");
        std::fs::write(&name, "core").unwrap();
        std::fs::write(&cnt, "100").unwrap();
        let mut meter = Package::default();
        let mut s = Sensors::default();
        meter.fill(&mut s, &root, 0.);
        assert_eq!(meter.last, None);
        std::fs::write(&name, "package-0").unwrap();
        meter.fill(&mut s, &root, 2.);
        assert_eq!(s.power, None);
        std::fs::write(&cnt, "84000100").unwrap();
        meter.fill(&mut s, &root, 4.);
        assert_eq!(s.power, Some(42.));
        for f in [name, cnt] {
            std::fs::remove_file(f).unwrap()
        }
        std::fs::remove_dir(p).unwrap();
        std::fs::remove_dir(root).unwrap()
    }
}
