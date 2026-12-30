// SPDX-License-Identifier: GPL-3.0-only
impl View {
    pub fn background(&mut self, now: f64) {
        self.data.book.tick(now, self.opts.log);
        let d = &mut self.data;
        if d.games.enabled != self.opts.games {
            d.games.enabled = self.opts.games;
            if !self.opts.games {
                d.games.scan(now, None, &mut d.lab.runs[0]);
            }
        }
    }
    pub fn drop_tile(&mut self) {
        if let Some(i) = self.drag_tile.take() {
            if let Some(Action::Tile(j) | Action::Pick(j)) = self.hover().map(|h| h.action) {
                if i == j {
                    self.apply(Action::Page(1))
                } else {
                    self.opts.tiles.swap(i, j)
                }
            }
            self.dirty = true
        }
    }
    pub fn choices(&self, k: usize) -> Vec<(String, bool)> {
        KEYS.iter()
            .enumerate()
            .map(|(i, name)| (name.to_string(), self.opts.tiles[k] == i))
            .collect()
    }
    pub fn pick(&mut self, k: usize, i: usize) {
        if let Some(j) = self.opts.tiles.iter().position(|v| *v == i) {
            self.opts.tiles.swap(j, k)
        } else if i < KEYS.len() {
            self.opts.tiles[k] = i
        }
        self.dirty = true
    }
    fn switches(&mut self, c: &mut Canvas, t: Theme, w: F, y: F) {
        card(c, t, 24., y, w - 48., 102.);
        c.left(
            44.,
            y + 26.,
            w - 90.,
            "Optionen   ·   Für den nächsten Start in den Einstellungen speichern",
            14.,
            t.ink,
            true,
        );
        let width = (w - 116.) / 4.;
        for (i, (s, on, tip)) in [
            (
                "Tagesprotokoll",
                self.opts.log,
                "Ab jetzt Tageswerte lokal speichern. Keine Prozessnamen oder Rohdaten.",
            ),
            (
                "Spielerkennung",
                self.opts.games,
                "Bekannte Prozessnamen lokal prüfen und Gaming-Messung automatisch starten",
            ),
            (
                "Infobereich",
                self.opts.tray,
                "Symbol mit Live-Werten im Infobereich anzeigen",
            ),
            (
                "Desktop-Hinweise",
                self.opts.notify,
                "Bei aktiven Warnungen eine Systemmeldung anzeigen",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            self.button(
                c,
                t,
                44. + i as F * (width + 9.),
                y + 65.,
                width,
                &format!("{s}  ·  {}", if on { "An" } else { "Aus" }),
                on,
                Action::Change(i),
                tip,
            )
        }
    }
    fn energy(&mut self, c: &mut Canvas, t: Theme, w: F) -> F {
        let d = self.data.book.day();
        let price = self.opts.price;
        let date = self
            .data
            .book
            .selected
            .clone()
            .unwrap_or_else(|| self.data.book.today.clone());
        let label = if date.len() == 10 && date.is_ascii() {
            format!("{}.{}.{}", &date[8..], &date[5..7], &date[..4])
        } else {
            "Heute".into()
        };
        c.left(
            24.,
            101.,
            w - 363.,
            "Energie und Tagesstatistik",
            23.,
            t.ink,
            true,
        );
        self.button(
            c,
            t,
            w - 512.,
            102.,
            180.,
            if self.opts.log {
                "Protokoll aktiv"
            } else {
                "Protokoll aus"
            },
            self.opts.log,
            Action::Change(0),
            "Nur bei eingeschaltetem Protokoll werden neue Tageswerte gespeichert.",
        );
        self.button(
            c,
            t,
            w - 314.,
            102.,
            62.,
            "Zurück",
            false,
            Action::Day(true),
            "Vorheriger erfasster Tag",
        );
        c.center(w - 248., 102., 148., &label, 16., t.ink, true);
        self.button(
            c,
            t,
            w - 96.,
            102.,
            72.,
            "Weiter",
            false,
            Action::Day(false),
            "Nächster erfasster Tag",
        );
        let width = (w - 80.) / 3.;
        let power = [6, 7]
            .into_iter()
            .filter_map(|i| self.data.val(i))
            .reduce(|a, b| a + b);
        for (i, (head, txt, sub)) in [
            (
                "Leistung jetzt",
                unit(power, 1, "W"),
                format!(
                    "CPU {}   ·   GPU {}",
                    pretty(7, self.data.val(7)),
                    pretty(6, self.data.val(6))
                ),
            ),
            (
                "Energie am gewählten Tag",
                unit(d.energy(), 5, "kWh"),
                d.scope().to_string(),
            ),
            (
                "Geschätzte Kosten",
                unit(d.costs(price), 4, "€"),
                if price == 0 {
                    "Bitte Strompreis einstellen".into()
                } else {
                    format!("{} ct/kWh", num(price as f64 / 100., 2))
                },
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 24. + i as F * (width + 16.);
            card(c, t, x, 139., width, 126.);
            c.left(x + 18., 165., width - 34., head, 14., t.weak, true);
            c.left(x + 17., 203., width - 32., &txt, 27., t.accent[i], true);
            c.left(x + 18., 241., width - 32., &sub, 13., t.weak, false)
        }
        card(c, t, 24., 280., w - 48., 68.);
        c.left(44., 314., 165., "Preis pro kWh", 16., t.ink, true);
        c.left(
            200.,
            314.,
            131.,
            &if price == 0 {
                "Nicht gesetzt".into()
            } else {
                format!("{} ct", num(price as f64 / 100., 2))
            },
            16.,
            t.accent[0],
            true,
        );
        let bw = (w - 394.) / 8.;
        for (i, n) in [-1000i32, -100, -10, -1, 1, 10, 100, 1000]
            .into_iter()
            .enumerate()
        {
            let s = format!(
                "{} {}",
                if n < 0 { "−" } else { "+" },
                num(n.abs() as f64 / 100., if n.abs() >= 100 { 0 } else { 2 })
            );
            self.button(
                c,
                t,
                338. + i as F * (bw + 2.),
                314.,
                bw - 4.,
                &s,
                false,
                Action::Price(n),
                "Strompreis in Cent ändern. 0 deaktiviert die Schätzung.",
            )
        }
        card(c, t, 24., 363., w - 48., 386.);
        let cols = [0., 0.32, 0.49, 0.65, 0.82];
        let inner = w - 88.;
        for (j, h) in ["Messwert", "Messdauer", "Mittelwert", "Spitze", "Energie"]
            .iter()
            .enumerate()
        {
            c.left(
                44. + cols[j] * inner,
                390.,
                inner * 0.17,
                h,
                14.,
                t.weak,
                true,
            );
        }
        for (r, i) in [7, 6, 0, 1, 2, 3, 5, 4].into_iter().enumerate() {
            let m = d.0[i];
            let y = 432. + r as F * 35.;
            c.line(44., y - 17., w - 44., y - 17., 1., t.edge);
            if let Some(avg) = m.mean() {
                let ratio = if i < 4 {
                    avg / 100.
                } else {
                    avg / m.max.max(1.)
                };
                let x = 204.;
                let len = inner * 0.32 - 182.;
                c.line(x, y, x + len, y, 4., t.sub);
                if ratio > 0. {
                    c.line(
                        x,
                        y,
                        x + len * ratio.min(1.) as F,
                        y,
                        4.,
                        t.accent[[0, 1, 2, 3, 1, 0, 1, 0][i]],
                    )
                }
                self.add(
                    x - 4.,
                    y - 13.,
                    len + 8.,
                    26.,
                    Action::Nothing,
                    if i < 4 {
                        "Mittelwert auf der Skala bis 100 %"
                    } else {
                        "Mittelwert im Verhältnis zur Tagesspitze"
                    },
                )
            }
            let values = [
                KEYS[i].to_string(),
                m.duration(),
                pretty(i, m.mean()),
                pretty(i, m.mean().map(|_| m.max)),
                if i >= 6 {
                    unit(m.energy(), 5, "kWh")
                } else {
                    String::new()
                },
            ];
            for (j, v) in values.iter().enumerate() {
                c.left(
                    44. + cols[j] * inner,
                    y,
                    inner * (if j == 0 { 0.3 } else { 0.16 }),
                    v,
                    14.,
                    if j == 4 { t.accent[1] } else { t.ink },
                    j == 0 || j == 4,
                )
            }
        }
        c.left(44.,720.,w-88.,"Nur gemeldete CPU- und GPU-Leistung. Andere Komponenten, Netzteilverluste und Messlücken sind nicht enthalten.",13.,t.weak,false);
        self.switches(c, t, w, 764.);
        let msg = if self.data.book.failed {
            "Tagesdatei nicht lesbar oder nicht gespeichert. Bitte den Profilordner prüfen."
        } else if self.opts.log {
            "Protokoll aktiv. Neue Tageswerte werden minütlich und beim Beenden im Profilordner gespeichert."
        } else {
            "Protokoll aus. Neue Werte bleiben bis zum Beenden im Arbeitsspeicher."
        };
        c.left(
            26.,
            892.,
            w - 55.,
            msg,
            14.,
            if self.data.book.failed {
                0xe57752
            } else {
                t.weak
            },
            true,
        );
        913.
    }
}
