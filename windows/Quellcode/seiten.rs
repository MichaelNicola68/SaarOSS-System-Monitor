// SPDX-License-Identifier: GPL-3.0-only
// Weitere Ansichten verwenden die gleiche Zeichenfläche und dieselben Messdaten.
fn nice(v: V, u: &str) -> String {
    unit(v, 1, u)
}
fn differential(v: V) -> String {
    match v {
        Some(n) => format!(
            "{}{} MiB",
            if n > 0. { "+" } else { "" },
            num(n / 1048576., 1)
        ),
        None => "–".into(),
    }
}
impl View {
    pub fn import_file(&mut self, path: std::path::PathBuf) {
        if self.import.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.frames = None;
        self.import = Some(rx);
        self.dirty = true;
        std::thread::spawn(move || {
            let _ = tx.send(analysis::read_frames(&path));
        });
    }
    pub fn tick_jobs(&mut self) {
        if self.setup.poll() {
            self.dirty = true;
        }
        if let Some(rx) = &self.import {
            let result = match rx.try_recv() {
                Ok(v) => v,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    Err("Import abgebrochen.".into())
                }
                _ => return,
            };
            self.frames = Some(result);
            self.dirty = true;
            self.import = None;
        }
    }
    fn preferences(&mut self, c: &mut Canvas, t: Theme, w: F, now: f64) -> F {
        let [p, _, blue, _] = t.accent;
        c.left(24., 101., w - 56., "Einstellungen", 23., t.ink, true);
        card(c, t, 24., 140., w - 48., 199.);
        c.left(44., 170., w - 88., "Persönliche Ansicht", 17., t.ink, true);
        c.left(
            44.,
            203.,
            w - 88.,
            &format!(
                "{}   ·   {}   ·   {}   ·   Skala {}   ·   {}   ·   {} Warnungen aktiv",
                if self.dark { "Dunkel" } else { "Hell" },
                SCHEMES[self.scheme],
                span_title(SPANS[self.span]),
                if self.auto { "Auto" } else { "100 %" },
                self.data.net_name(),
                self.data.alerts.iter().filter(|a| a.enabled).count()
            ),
            14.,
            t.weak,
            false,
        );
        self.button(
            c,
            t,
            44.,
            249.,
            195.,
            "Einstellungen speichern",
            true,
            Action::Save,
            "Anzeige, Adapter, Analyseansicht und alle Warnschwellen lokal sichern",
        );
        self.button(
            c,
            t,
            250.,
            249.,
            172.,
            "Gespeicherte laden",
            false,
            Action::Load,
            "Letztes Profil erneut laden",
        );
        self.button(
            c,
            t,
            433.,
            249.,
            162.,
            "Standardwerte",
            false,
            Action::Defaults,
            "Werkseinstellungen nur in der laufenden Sitzung anwenden",
        );
        c.left(44., 299., w - 82., &self.notice, 13.5, p, true);
        let size = (w - 64.) / 2.;
        let up = self.platform.uptime + now as u64;
        let pc = &self.platform;
        let specs = [
            ("Prozessor", self.cpu.clone()),
            (
                "Kerne / Threads",
                format!(
                    "{} / {}",
                    pc.cores.map(|v| v.to_string()).unwrap_or("–".into()),
                    self.data.cores.len()
                ),
            ),
            (
                "Arbeitsspeicher",
                nice(self.data.pc.ram.map(|x| x.1 as f64 / GIB), "GiB"),
            ),
            ("Grafikkarte", self.data.gpu.name.clone()),
            (
                "Grafikspeicher",
                nice(self.data.gpu.mem.map(|x| x.1 as f64 / GIB), "GiB"),
            ),
        ];
        let system = [
            ("System", pc.os.clone()),
            ("Mainboard", pc.board.clone()),
            ("BIOS", pc.firmware.clone()),
            (
                "Laufzeit",
                format!(
                    "{} T   {:02} h   {:02} min",
                    up / 86400,
                    up / 3600 % 24,
                    up / 60 % 60
                ),
            ),
            ("Laufwerke", self.data.drives.len().to_string()),
        ];
        for (k, list) in [specs, system].iter().enumerate() {
            let x = 24. + k as F * (size + 16.);
            card(c, t, x, 355., size, 286.);
            icon(
                c,
                x + 31.,
                384.,
                25.,
                if k == 0 { 0 } else { 4 },
                if k == 0 { p } else { blue },
            );
            c.left(
                x + 54.,
                384.,
                size - 76.,
                ["Hardware", "Systeminformationen"][k],
                17.,
                t.ink,
                true,
            );
            for (j, (label, value)) in list.iter().enumerate() {
                let y = 430. + j as F * 43.;
                c.line(x + 20., y - 22., x + size - 20., y - 22., 1., t.edge);
                c.left(x + 18., y, 140., label, 13., t.weak, false);
                c.right(
                    x + 154.,
                    y,
                    size - 172.,
                    if value.is_empty() { "–" } else { value },
                    13.,
                    t.ink,
                    true,
                );
                if !value.is_empty() {
                    self.add(
                        x + 15.,
                        y - 19.,
                        size - 30.,
                        39.,
                        Action::Nothing,
                        &format!("{label}  ·  {value}"),
                    )
                }
            }
        }
        card(c, t, 24., 658., w - 48., 99.);
        c.left(
            44.,
            687.,
            w - 83.,
            "Das Profil enthält keine Prozessnamen, Verläufe oder Sitzungen.",
            14.,
            t.ink,
            true,
        );
        let file = settings::path()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "Kein Speicherort verfügbar".into());
        c.left(44., 720., w - 86., &file, 13., t.weak, false);
        self.add(40., 699., w - 80., 38., Action::Nothing, &file);
        self.switches(c, t, w, 774.);
        876.
    }
    fn process_list(&mut self, c: &mut Canvas, t: Theme, w: F) -> F {
        let [p, _, blue, _] = t.accent;
        let n = self.data.top.all.len();
        c.left(
            24.,
            100.,
            w - 365.,
            &format!("Prozesse   ·   {n} lesbar"),
            22.,
            t.ink,
            true,
        );
        self.button(
            c,
            t,
            w - 172.,
            100.,
            148.,
            "‹  Zur Top 5",
            true,
            Action::Detail(false),
            "Die größten CPU- und RAM-Verbraucher anzeigen",
        );
        card(c, t, 24., 135., w - 48., 122.);
        if let Some((id, born)) = self.data.lab.focus {
            let item = self
                .data
                .top
                .all
                .iter()
                .find(|r| r.id == id && r.born == born)
                .cloned();
            let r = item.as_ref();
            c.left(
                44.,
                161.,
                w - 255.,
                &format!(
                    "{}   ·   PID {id}",
                    r.map(|p| p.name.as_str())
                        .unwrap_or("Prozess nicht mehr lesbar")
                ),
                16.,
                p,
                true,
            );
            self.button(
                c,
                t,
                w - 212.,
                164.,
                168.,
                "Beobachtung lösen",
                false,
                Action::Watch(id, born),
                "Messreihe dieser Prozessinstanz verwerfen",
            );
            let history = &self.data.lab.focus_log;
            let max_cpu = history.iter().filter_map(|v| v.1).reduce(f64::max);
            let max_ram = history.iter().filter_map(|v| v.2).reduce(f64::max);
            let first = history.iter().find_map(|v| v.2);
            c.left(44.,199.,w-88.,&format!("CPU jetzt {}     ·     Spitze {}     ·     RAM jetzt {}     ·     Spitze {}     ·     Änderung {}",nice(r.and_then(|v|v.cpu),"%"),nice(max_cpu,"%"),nice(r.and_then(|v|v.ram).map(|v|v/1048576.),"MiB"),nice(max_ram.map(|v|v/1048576.),"MiB"),differential(first.zip(r.and_then(|v|v.ram)).map(|(a,b)|b-a))),14.,t.ink,true);
            c.left(44.,231.,w-88.,"Bis zu 3 Minuten Verlauf in dieser Ansicht. Die Zuordnung prüft Prozess-ID und Startzeit.",13.,t.weak,false)
        } else {
            c.left(44., 166., w - 88., "Prozess beobachten", 17., p, true);
            c.left(44.,198.,w-88.,"Ein Klick auf eine Zeile verfolgt die Spitzenwerte und die RAM-Änderung dieser Prozessinstanz.",14.,t.ink,false);
            c.left(44.,229.,w-88.,"Die Spaltenköpfe sortieren die Liste. Ein zweiter Klick kehrt die Reihenfolge um. Geschützte Einträge können fehlen.",13.,t.weak,false)
        }
        let y = 273.;
        card(c, t, 24., y, w - 48., 476.);
        let loc = [42., w * 0.42, w * 0.53, w * 0.66, w * 0.81, w - 43.];
        for (i, name) in ["Programm", "PID", "CPU", "RAM", "Δ RAM"]
            .iter()
            .enumerate()
        {
            let label = if self.sort == i {
                format!("{name}  {}", if self.reverse { "↑" } else { "↓" })
            } else {
                name.to_string()
            };
            self.button(
                c,
                t,
                loc[i],
                y + 31.,
                loc[i + 1] - loc[i] - 5.,
                &label,
                self.sort == i,
                Action::Sort(i),
                if i == 4 {
                    "Änderung seit dem letzten Messpunkt, gewöhnlich zwei Sekunden"
                } else {
                    "Nach dieser Spalte sortieren"
                },
            );
        }
        let mut list = self.data.top.all.iter().collect::<Vec<_>>();
        list.sort_by(|a, b| {
            let ord = match self.sort {
                0 => a.name.cmp(&b.name),
                1 => a.id.cmp(&b.id),
                i => {
                    let pick = |r: &Proc| [r.cpu, r.ram, r.change][i - 2];
                    match (pick(a), pick(b)) {
                        (Some(x), Some(y)) => y.total_cmp(&x),
                        (None, Some(_)) => return std::cmp::Ordering::Greater,
                        (Some(_), None) => return std::cmp::Ordering::Less,
                        _ => std::cmp::Ordering::Equal,
                    }
                }
            };
            (if self.reverse { ord.reverse() } else { ord }).then(a.id.cmp(&b.id))
        });
        self.offset = self.offset.min(n.saturating_sub(1) / 10 * 10);
        for (i, row) in list.iter().skip(self.offset).take(10).enumerate() {
            let cy = y + 70. + i as F * 36.;
            if self.data.lab.focus == Some((row.id, row.born)) {
                c.rect(36., cy - 16., w - 72., 32., 6., mix(p, t.paper, 0.12))
            } else if i > 0 {
                c.line(44., cy - 18., w - 43., cy - 18., 1., t.edge)
            }
            for (j, s) in [
                row.name.clone(),
                row.id.to_string(),
                nice(row.cpu, "%"),
                nice(row.ram.map(|n| n / 1048576.), "MiB"),
                differential(row.change),
            ]
            .iter()
            .enumerate()
            {
                c.text(
                    loc[j] + 3.,
                    cy,
                    loc[j + 1] - loc[j] - 12.,
                    s,
                    13.,
                    [t.ink, t.weak, p, blue, t.weak][j],
                    j != 1,
                    if j == 0 { 0 } else { 1 },
                )
            }
            self.hits.push(Hit {
                x: 40.,
                y: cy - 17.,
                w: w - 80.,
                h: 34.,
                action: if row.born != 0 {
                    Action::Watch(row.id, row.born)
                } else {
                    Action::Nothing
                },
                tip: format!(
                    "{}   ·   PID {}   ·   {}",
                    row.name,
                    row.id,
                    if row.born == 0 {
                        "Startzeit nicht lesbar"
                    } else {
                        "Beobachtung umschalten"
                    }
                ),
            })
        }
        if n == 0 {
            c.center(
                45.,
                y + 207.,
                w - 90.,
                "Keine lesbaren Prozessdaten",
                14.,
                t.weak,
                false,
            )
        }
        c.left(
            44.,
            y + 443.,
            w - 350.,
            &format!(
                "Seite {} von {}    ·    Nur lesender Zugriff",
                self.offset / 10 + 1,
                (n.max(1) + 9) / 10
            ),
            13.,
            t.weak,
            false,
        );
        if self.offset > 0 {
            self.button(
                c,
                t,
                w - 260.,
                y + 443.,
                104.,
                "‹  Zurück",
                false,
                Action::List(-1),
                "Vorherige zehn Prozesse",
            )
        }
        if self.offset + 10 < n {
            self.button(
                c,
                t,
                w - 146.,
                y + 443.,
                104.,
                "Weiter  ›",
                false,
                Action::List(1),
                "Nächste zehn Prozesse",
            )
        }
        749.
    }
    fn analysis_view(&mut self, c: &mut Canvas, t: Theme, w: F, now: f64) -> F {
        let [_, _, blue, gold] = t.accent;
        c.left(24., 103., w - 490., "Analyse", 23., t.ink, true);
        if self.mode == 0 {
            self.button(
                c,
                t,
                141.,
                103.,
                116.,
                "PDF erstellen",
                false,
                Action::Export,
                "Systemanalyse als PDF im Ordner Dokumente speichern",
            );
            c.left(266., 103., w - 685., &self.report, 12., t.weak, true);
            self.add(
                261.,
                86.,
                w - 676.,
                34.,
                Action::Nothing,
                &self.report.clone(),
            );
        } else if self.mode == 1 {
            self.button(
                c,
                t,
                141.,
                103.,
                198.,
                if self.opts.games {
                    "Spielerkennung an"
                } else {
                    "Spielerkennung aus"
                },
                self.opts.games,
                Action::Change(1),
                "Bekannte Spiele erkennen und Gaming-Messung automatisch starten",
            )
        }
        for (i, s) in ["System", "Gaming", "Lokale KI"].iter().enumerate() {
            self.button(
                c,
                t,
                w - 407. + i as F * 130.,
                103.,
                123.,
                s,
                self.mode == i,
                Action::Mode(i),
                &format!("{}   ·   Strg+{}", s, i + 5),
            );
        }
        if self.mode > 0 {
            return self.session(c, t, w, now);
        }
        let notes = analysis::diagnose(&self.data, now);
        let status = notes.iter().map(|v| v.level).max().unwrap_or(0);
        card(c, t, 24., 139., w - 48., 104.);
        let color = [t.good, blue, gold][status];
        c.rect(43., 161., 56., 59., 15., mix(color, t.paper, 0.13));
        icon(c, 71., 191., 33., 5, color);
        c.left(
            117.,
            173.,
            w - 163.,
            [
                "Last im Blick",
                "Ungewöhnlicher Lastanstieg",
                "Möglicher Engpass",
            ][status],
            20.,
            t.ink,
            true,
        );
        c.left(117.,207.,w-163.,"Automatische Auswertung der letzten 6 Sekunden. Lastsprünge werden mit den 20 Sekunden davor verglichen.",13.5,t.weak,false);
        let tw = (w - 96.) / 4.;
        for (i, k) in [0, 1, 2, 3].into_iter().enumerate() {
            let x = 24. + i as F * (tw + 16.);
            card(c, t, x, 259., tw, 133.);
            let tr = &self.data.tracks[k];
            let mut sum = 0.;
            let mut count = 0;
            let mut peak = 0f64;
            for (_, n) in tr.points.iter().rev().take_while(|a| now - a.0 <= 60.) {
                if let Some(v) = n {
                    sum += v;
                    count += 1;
                    peak = peak.max(*v)
                }
            }
            c.left(x + 15., 284., tw - 30., KEYS[k], 14., t.weak, true);
            c.left(x + 14., 319., tw - 26., &pct(tr.to), 27., t.accent[i], true);
            c.left(
                x + 15.,
                365.,
                tw - 23.,
                &format!(
                    "Ø {}   ·   Max. {}",
                    pct((count > 0).then(|| sum / count as f64)),
                    pct((count > 0).then_some(peak))
                ),
                13.,
                t.weak,
                false,
            );
            self.add(
                x,
                259.,
                tw,
                133.,
                Action::Page(1),
                "Jetzt, Mittelwert und Spitze der letzten Minute  ·  Sensoren",
            );
        }
        c.left(25., 425., w - 260., "Hinweise", 17., t.ink, true);
        self.button(
            c,
            t,
            w - 219.,
            426.,
            195.,
            "Prozesse ansehen   ›",
            false,
            Action::Page(2),
            "Verursacher über die Prozessliste prüfen",
        );
        let mut y = 453.;
        for n in notes {
            card(c, t, 24., y, w - 48., 80.);
            let col = [t.good, blue, gold][n.level];
            c.rect(42., y + 17., 4., 46., 2., col);
            c.left(60., y + 26., w - 105., &n.title, 15., col, true);
            c.left(60., y + 53., w - 105., &n.detail, 13.5, t.ink, false);
            self.add(35., y + 4., w - 70., 72., Action::Nothing, &n.detail);
            y += 92.;
        }

        c.left(25.,y+16.,w-50.,"Hohe Auslastung kann beabsichtigt sein. Die Hinweise lösen keine automatischen Eingriffe aus.",13.,t.weak,false);
        y + 40.
    }

    fn session(&mut self, c: &mut Canvas, t: Theme, w: F, now: f64) -> F {
        let idx = self.mode - 1;
        let ai = idx == 1;
        let [p, q, blue, gold] = t.accent;
        let active = self.data.lab.runs[idx].active();
        let exists = self.data.lab.runs[idx].current.is_some();
        let marker = self.data.lab.runs[idx]
            .current
            .as_ref()
            .map(|s| s.duration(now))
            .unwrap_or_else(|| "00:00:00".into());
        card(c, t, 24., 139., w - 48., 100.);
        let col = if active { t.good } else { p };
        c.dot(51., 171., 5., col);
        c.left(
            66.,
            171.,
            w - 320.,
            &format!(
                "{}   ·   {}   ·   {marker}",
                if ai {
                    "Lokale KI"
                } else {
                    self.data.games.name.unwrap_or("Gaming")
                },
                if active {
                    "Messung läuft"
                } else if exists {
                    "Auswertung"
                } else {
                    "Bereit"
                }
            ),
            18.,
            t.ink,
            true,
        );
        c.left(
            45.,
            207.,
            w - 275.,
            if ai {
                "Zwei Modellläufe vergleichen. In LM Studio jeweils dasselbe Szenario starten."
            } else if self.data.games.owned {
                "Automatisch gestartet. Nach Spielende stoppt die Messung selbstständig."
            } else if self.opts.games && !active && self.data.games.name.is_none() {
                "Warte auf ein bekanntes Spiel. Du kannst auch manuell starten."
            } else {
                "Messung vor dem Spielen starten und danach hier beenden. Auch minimiert aktiv."
            },
            13.5,
            t.weak,
            false,
        );
        self.button(
            c,
            t,
            w - 221.,
            188.,
            176.,
            if active {
                "Messung stoppen"
            } else if exists {
                "Neuer Vergleichslauf"
            } else {
                "Messung starten"
            },
            true,
            Action::Run(idx),
            if active {
                "Mittelwerte und Spitzen festhalten"
            } else {
                "Neuen Lauf starten. Der letzte bleibt zum Vergleich sichtbar."
            },
        );
        let tw = (w - 96.) / 4.;
        let free = self
            .data
            .gpu
            .mem
            .map(|(used, total)| total.saturating_sub(used) as f64 / GIB);
        let cards = if ai {
            [
                ("VRAM frei", nice(free, "GiB")),
                ("GPU", pct(self.data.val(1))),
                ("GPU-Leistung", nice(self.data.val(6), "W")),
                (
                    "LM Studio · RAM",
                    nice(self.data.lab.lm_ram.map(|b| b / GIB), "GiB"),
                ),
            ]
        } else {
            [
                ("GPU", pct(self.data.val(1))),
                ("Stärkster Thread", pct(self.data.lab.last_thread)),
                ("Video-Encoder", pct(self.data.val(8))),
                ("GPU-Temperatur", nice(self.data.val(4), "°C")),
            ]
        };
        for (i, (key, value)) in cards.into_iter().enumerate() {
            let x = 24. + i as F * (tw + 16.);
            card(c, t, x, 254., tw, 91.);
            c.left(x + 16., 277., tw - 28., key, 13., t.weak, true);
            c.left(
                x + 15.,
                315.,
                tw - 28.,
                &value,
                24.,
                [p, q, blue, gold][i],
                true,
            );
        }
        let y = 361.;
        let size = (w - 64.) * 0.60;
        let x = 40. + size;
        let rw = w - 24. - x;
        card(c, t, 24., y, size, 414.);
        c.left(
            43.,
            y + 28.,
            size - 35.,
            "Sitzungsvergleich",
            17.,
            t.ink,
            true,
        );
        let start = 24. + size * 0.36;
        let space = (size * 0.64 - 17.) / 3.;
        c.rect(35., y + 51., size - 22., 29., 6., t.sub);
        c.left(
            43.,
            y + 65.,
            size * 0.36 - 20.,
            "Messgröße",
            12.,
            t.weak,
            true,
        );
        for (j, s) in ["Ø Lauf", "Max. Lauf", "Ø davor"].iter().enumerate() {
            c.right(
                start + space * j as F,
                y + 65.,
                space - 3.,
                s,
                12.,
                t.weak,
                true,
            )
        }
        let run = &self.data.lab.runs[idx];
        let entries = if ai {
            [1, 3, 2, 6, 4, 0, 10, 11, 5]
        } else {
            [0, 10, 1, 3, 2, 8, 4, 6, 5]
        };
        for (i, k) in entries.iter().copied().enumerate() {
            let cy = y + 99. + i as F * 36.;
            if i > 0 {
                c.line(43., cy - 18., 24. + size - 18., cy - 18., 1., t.edge)
            }
            let name = if k < 10 {
                KEYS[k]
            } else if !ai {
                "Stärkster Thread"
            } else if k == 10 {
                "LM Studio · RAM"
            } else {
                "LM Studio · CPU"
            };
            c.left(42., cy, size * 0.36 - 20., name, 13., t.ink, false);
            let cur = run
                .current
                .as_ref()
                .map(|s| s.values[k])
                .unwrap_or_default();
            let prev = run.previous.as_ref().and_then(|s| s.values[k].mean());
            for (j, v) in [cur.mean(), cur.max, prev].into_iter().enumerate() {
                let text = if k == 10 && ai {
                    nice(v.map(|v| v / 1024.), "GiB")
                } else if k >= 10 {
                    nice(v, "%")
                } else {
                    pretty(k, v)
                };
                c.right(
                    start + space * j as F,
                    cy,
                    space - 3.,
                    &text,
                    13.,
                    if j == 0 { p } else { t.weak },
                    j == 0,
                )
            }
        }
        card(c, t, x, y, rw, 414.);
        icon(c, x + 31., y + 28., 24., if ai { 3 } else { 1 }, blue);
        c.left(
            x + 53.,
            y + 28.,
            rw - 68.,
            if ai {
                "LM Studio"
            } else {
                "Bildzeiten aus CSV"
            },
            17.,
            t.ink,
            true,
        );
        if ai {
            let l = &self.data.lab;
            let status = if l.lm_count == 0 {
                "Kein passender Prozess sichtbar".to_string()
            } else {
                format!("{} passende Prozesse", l.lm_count)
            };
            c.left(
                x + 18.,
                y + 74.,
                rw - 35.,
                &status,
                14.,
                if l.lm_count > 0 { t.good } else { t.weak },
                true,
            );
            for (i, (k, v)) in [
                ("CPU-Anteil", nice(l.lm_cpu, "%")),
                ("RAM gesamt", nice(l.lm_ram.map(|v| v / GIB), "GiB")),
                (
                    "VRAM belegt",
                    nice(self.data.gpu.mem.map(|v| v.0 as f64 / GIB), "GiB"),
                ),
                ("GPU-Temperatur", nice(self.data.gpu.temp, "°C")),
            ]
            .into_iter()
            .enumerate()
            {
                let cy = y + 117. + i as F * 40.;
                c.left(x + 17., cy, rw * 0.56, k, 13., t.weak, false);
                c.right(x + rw * 0.54, cy, rw * 0.46 - 17., &v, 14., t.ink, true)
            }
            c.line(x + 18., y + 267., x + rw - 18., y + 267., 1., t.edge);
            for (i, s) in [
                "Erkennung über Prozessnamen, ohne API.",
                "Gemeinsamer RAM kann mehrfach zählen.",
                "Die GPU-Werte gelten für die ganze Karte.",
            ]
            .iter()
            .enumerate()
            {
                c.left(
                    x + 17.,
                    y + 295. + 24. * i as F,
                    rw - 30.,
                    s,
                    13.,
                    t.weak,
                    false,
                )
            }
            self.button(
                c,
                t,
                x + 18.,
                y + 382.,
                rw - 36.,
                "Prozesse ansehen   ›",
                false,
                Action::Page(2),
                "Lokale Prozessmessungen öffnen",
            );
        } else {
            self.button(
                c,
                t,
                x + 18.,
                y + 80.,
                rw - 36.,
                if self.import.is_some() {
                    "Wird gelesen …"
                } else {
                    "PresentMon-CSV öffnen"
                },
                true,
                Action::Import,
                "Lokale Messdatei lesen, bis zu 64 MiB. Keine Online-Abfrage.",
            );
            if let Some(Ok(f)) = &self.frames {
                c.left(x + 17., y + 127., rw - 34., &f.app, 13., t.weak, true);
                for (i, (k, v)) in [
                    ("Ø FPS", num(f.fps, 1)),
                    ("1-%-Low", nice(f.low, "FPS")),
                    ("Ø Bildzeit", nice(Some(f.mean), "ms")),
                    ("Bilder", f.n.to_string()),
                ]
                .into_iter()
                .enumerate()
                {
                    let cy = y + 165. + i as F * 37.;
                    c.left(x + 17., cy, rw * 0.5, k, 14., t.weak, false);
                    c.right(
                        x + rw * 0.45,
                        cy,
                        rw * 0.55 - 17.,
                        &v,
                        16.,
                        if i == 0 { t.good } else { t.ink },
                        true,
                    )
                }
                c.left(
                    x + 17.,
                    y + 314.,
                    rw - 31.,
                    "Quelle mit den meisten Messpunkten.",
                    13.,
                    t.weak,
                    false,
                );
                c.left(
                    x + 17.,
                    y + 340.,
                    rw - 31.,
                    "1-%-Low ab 100 gültigen Bildzeiten.",
                    13.,
                    t.weak,
                    false,
                );
                self.add(
                    x + 15.,
                    y + 105.,
                    rw - 30.,
                    196.,
                    Action::Nothing,
                    &format!(
                        "{}   ·   Ø der langsamsten 1 % der Bildzeiten, in FPS umgerechnet",
                        f.app
                    ),
                )
            } else {
                for (i, s) in [
                    "FPS und 1-%-Lows kommen aus einer",
                    "separaten Aufzeichnung des Spiels.",
                    "",
                    "Unterstützte Spalten",
                    "MsBetweenPresents oder FrameTime",
                    "in Millisekunden.",
                ]
                .iter()
                .enumerate()
                {
                    c.left(
                        x + 17.,
                        y + 133. + i as F * 25.,
                        rw - 30.,
                        s,
                        13.5,
                        if i == 3 { t.ink } else { t.weak },
                        i == 3,
                    )
                }
                if let Some(Err(e)) = &self.frames {
                    c.left(x + 17., y + 314., rw - 30., e, 12., q, true);
                    self.add(
                        x + 12.,
                        y + 295.,
                        rw - 24.,
                        36.,
                        Action::Nothing,
                        &e.clone(),
                    )
                }
            }
            self.button(
                c,
                t,
                x + 18.,
                y + 382.,
                rw - 36.,
                "Mini-Monitor   ·   Strg+M",
                false,
                Action::Mini,
                "Kompaktes Fenster im Vordergrund anzeigen",
            )
        }
        775.
    }
}
