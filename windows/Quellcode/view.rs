// SPDX-License-Identifier: GPL-3.0-only
use crate::{analysis, settings};
use crate::{
    canvas::{mix, Canvas, Point},
    model::*,
};
use std::sync::atomic::Ordering;
include!("seiten.rs");
include!("assistent.rs");
include!("energie.rs");
type F = f32;
pub const TABS: [&str; 6] = [
    "Übersicht",
    "Sensoren",
    "Prozesse",
    "Warnungen",
    "Analyse",
    "Energie",
];
pub const SCHEMES: [&str; 3] = ["Violett", "Sonnenuntergang", "Türkis"];
#[derive(Copy, Clone)]
struct Theme {
    bg: u32,
    paper: u32,
    ink: u32,
    weak: u32,
    edge: u32,
    sub: u32,
    shade: u32,
    good: u32,
    accent: [u32; 4],
}
fn colors(dark: bool, p: usize) -> Theme {
    let (bg, paper, ink, weak, edge, sub, shade, good, accent) = if dark {
        (
            0x11101d,
            0x1d1b2c,
            0xf6f4ff,
            0xb3afca,
            0x37334d,
            0x2a273f,
            0x0d0d18,
            0x52dbb0,
            [
                [0xb393ff, 0xff839a, 0x69bcff, 0xffc468],
                [0xff9658, 0xd692fa, 0x58d6cb, 0xff7798],
                [0x50dcc0, 0x75adff, 0xc6a4ff, 0xedb877],
            ][p],
        )
    } else {
        (
            0xf2f3fa,
            0xffffff,
            0x201f36,
            0x605f79,
            0xe6e5f1,
            0xf5f4fb,
            0xe5e5f1,
            0x087f61,
            [
                [0x7846e0, 0xd33c5f, 0x296bd2, 0xa45605],
                [0xca5121, 0x9342b9, 0x087b85, 0xb53e65],
                [0x007e70, 0x2561cf, 0x8761bc, 0xb5630b],
            ][p],
        )
    };
    Theme {
        bg,
        paper,
        ink,
        weak,
        edge,
        sub,
        shade,
        good,
        accent,
    }
}
fn card(c: &mut Canvas, t: Theme, x: F, y: F, w: F, h: F) {
    c.rect(x, y + 2., w, h, 16., t.shade);
    c.rect(x, y, w, h, 16., t.edge);
    c.rect(x + 0.9, y + 0.9, w - 1.8, h - 1.8, 15.2, t.paper)
}
fn icon(c: &mut Canvas, x: F, y: F, size: F, i: usize, col: u32) {
    let z = size / 24.;
    let mut path = |a: &[(i32, i32)]| {
        c.path(
            &a.iter()
                .map(|(r, s)| Point(x + (*r as F - 12.) * z, y + (*s as F - 12.) * z))
                .collect::<Vec<_>>(),
            1.72 * z,
            col,
            None,
        )
    };
    match i {
        156 => {
            path(&[
                (12, 2),
                (6, 10),
                (5, 13),
                (5, 16),
                (7, 19),
                (10, 21),
                (14, 21),
                (17, 19),
                (19, 16),
                (19, 13),
                (18, 10),
                (12, 2),
            ]);
            path(&[(8, 14), (9, 16), (11, 17)])
        }
        0 => {
            path(&[
                (6, 5),
                (18, 5),
                (19, 6),
                (19, 18),
                (18, 19),
                (6, 19),
                (5, 18),
                (5, 6),
                (6, 5),
            ]);
            path(&[(9, 9), (15, 9), (15, 15), (9, 15), (9, 9)]);
            for t in (8..=16).step_by(4) {
                path(&[(2, t), (5, t)]);
                path(&[(19, t), (22, t)]);
                path(&[(t, 2), (t, 5)]);
                path(&[(t, 19), (t, 22)])
            }
        }
        1 => {
            path(&[(2, 5), (22, 5), (22, 17), (2, 17), (2, 5)]);
            path(&[(6, 17), (6, 20), (16, 20), (16, 17)]);
            path(&[(16, 9), (19, 9)]);
            path(&[(16, 13), (19, 13)]);
            c.arc(x - 3. * z, y - z, 3.3 * z, 0., 360., 1.7 * z, col)
        }
        2 => {
            path(&[(2, 6), (22, 6), (22, 17), (2, 17), (2, 6)]);
            for t in (6..=18).step_by(4) {
                path(&[(t, 10), (t, 13)]);
                path(&[(t, 17), (t, 20)])
            }
        }
        3 => {
            path(&[(2, 7), (12, 2), (22, 7), (12, 12), (2, 7)]);
            path(&[(2, 12), (12, 17), (22, 12)]);
            path(&[(2, 17), (12, 22), (22, 17)])
        }
        4 => {
            path(&[
                (2, 14),
                (5, 5),
                (19, 5),
                (22, 14),
                (22, 19),
                (2, 19),
                (2, 14),
                (22, 14),
            ]);
            path(&[(6, 16), (8, 16)])
        }
        5 => path(&[
            (1, 12),
            (6, 12),
            (10, 3),
            (14, 21),
            (18, 9),
            (20, 12),
            (23, 12),
        ]),
        6 | 7 => {
            let d = if i == 6 { 1 } else { -1 };
            path(&[(12, 12 - 9 * d), (12, 12 + 8 * d)]);
            path(&[(5, 12 + d), (12, 12 + 8 * d), (19, 12 + d)])
        }
        8 => {
            path(&[
                (9, 14),
                (9, 5),
                (10, 3),
                (12, 2),
                (14, 3),
                (15, 5),
                (15, 14),
            ]);
            path(&[(12, 9), (12, 17)]);
            c.arc(x, y + 5. * z, 4.4 * z, -45., 270., 1.7 * z, col);
            c.dot(x, y + 5. * z, 1.5 * z, col)
        }
        9 => {
            path(&[(3, 4), (21, 4), (21, 20), (3, 20), (3, 4)]);
            path(&[(12, 12), (18, 12), (18, 17), (12, 17), (12, 12)])
        }
        10 => {
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                c.line(
                    x + 7. * z * a.cos(),
                    y + 7. * z * a.sin(),
                    x + 10. * z * a.cos(),
                    y + 10. * z * a.sin(),
                    1.65 * z,
                    col,
                )
            }
            c.arc(x, y, 4.2 * z, 0., 360., 1.8 * z, col)
        }
        11 => {
            c.arc(x, y, 8.8 * z, 0., 270., 1.8 * z, col);
            c.arc(x + 8. * z, y - 8. * z, 8. * z, 90., 90., 1.8 * z, col)
        }
        _ => {}
    }
}
#[derive(Copy, Clone, PartialEq, Debug)]
pub enum Action {
    Nothing,
    Sources,
    Ryzen,
    CheckSetup,
    Setup(crate::setup::Job),
    Tile(usize),
    Pick(usize),
    Change(usize),
    Price(i32),
    Day(bool),
    Export,
    Page(usize),
    Theme,
    Palette(usize),
    Span,
    Auto(bool),
    Adapter,
    Reset,
    Mini,
    Toggle(usize),
    Step(usize, i32),
    Plot,
    Mode(usize),
    Save,
    Load,
    Defaults,
    Import,
    Run(usize),
    Sort(usize),
    Detail(bool),
    List(i32),
    Watch(u32, u64),
}
#[derive(Clone, Debug)]
pub struct Hit {
    pub x: F,
    pub y: F,
    pub w: F,
    pub h: F,
    pub action: Action,
    pub tip: String,
}
impl Hit {
    fn inside(&self, x: F, y: F) -> bool {
        x >= self.x && y >= self.y && x <= self.x + self.w && y <= self.y + self.h
    }
}
#[derive(Default, Clone, Copy)]
struct Plot {
    x: F,
    y: F,
    w: F,
    h: F,
    max: f64,
}
pub struct View {
    pub setup: crate::setup::Wizard,
    pub ryzen: bool,
    pub opts: crate::journal::Options,
    pub drag_tile: Option<usize>,
    pub report: String,
    pub data: Data,
    pub cpu: String,
    pub dark: bool,
    pub page: usize,
    pub scheme: usize,
    pub auto: bool,
    pub span: usize,
    pub mini: bool,
    pub hits: Vec<Hit>,
    pub mouse: Option<(F, F)>,
    pub scroll: F,
    pub max_scroll: F,
    pub factor: F,
    pub dpi: F,
    pub dirty: bool,
    bg: Vec<u32>,
    stamp: f64,
    rev: u64,
    plot: Plot,
    meters: Vec<(usize, F, F, F, u32)>,
    rings: Vec<(usize, F, F)>,
    pub clock: String,
    pub mode: usize,
    pub notice: String,
    pub platform: analysis::Platform,
    sort: usize,
    detail: bool,
    offset: usize,
    reverse: bool,
    now: f64,
    frames: Option<Result<analysis::Frames, String>>,
    import: Option<std::sync::mpsc::Receiver<Result<analysis::Frames, String>>>,
}
impl View {
    pub fn new(cpu: String) -> Self {
        Self {
            cpu,
            setup: Default::default(),
            ryzen: false,
            opts: Default::default(),
            drag_tile: None,
            report: String::new(),
            data: Data::new(),
            dark: true,
            page: 0,
            scheme: 0,
            auto: true,
            span: 0,
            mini: false,
            hits: vec![],
            mouse: None,
            scroll: 0.,
            max_scroll: 0.,
            factor: 1.,
            dpi: 1.,
            dirty: true,
            bg: vec![],
            stamp: -10.,
            rev: 0,
            plot: Plot::default(),
            meters: vec![],
            rings: vec![],
            clock: String::new(),
            mode: 0,
            notice: String::new(),
            platform: crate::hardware::platform(),
            sort: 0,
            detail: false,
            offset: 0,
            reverse: false,
            now: 0.,
            frames: None,
            import: None,
        }
    }
    pub fn apply(&mut self, a: Action) {
        self.dirty = true;
        match a {
            Action::Sources => self.wheel(self.max_scroll),
            Action::Ryzen => {
                self.ryzen ^= true;
                self.data.extra.status =
                    "Umschaltung läuft. Die Messwerte aktualisieren sich in wenigen Sekunden."
                        .into();
            }
            Action::Theme => self.dark = !self.dark,
            Action::Palette(i) => self.scheme = i % 3,
            Action::Auto(b) => self.auto = b,
            Action::Page(i) => {
                self.page = i % 8;
                if self.page == 7 {
                    self.setup.refresh();
                }
                self.drag_tile = None;
                self.scroll = 0.;
            }
            Action::Mode(m) => {
                self.mode = m;
                self.page = 4;
                self.scroll = 0.
            }
            Action::Save => self.save_settings(),
            Action::Load => self.load_saved(true),
            Action::Defaults => {
                settings::defaults(self);
                self.notice =
                    "Standardwerte für diese Sitzung aktiv. Speichern übernimmt sie dauerhaft."
                        .into()
            }
            Action::Run(i) => {
                if i == 0 {
                    self.data.games.manual()
                }
                self.data.lab.runs[i].toggle(self.now)
            }
            Action::Tile(i) => self.drag_tile = Some(i),
            Action::Day(prev) => self.data.book.navigate(prev),
            Action::Export => self.report = crate::report::save(self, self.now),
            Action::Change(i) => match i {
                0 => self.opts.log ^= true,
                1 => self.opts.games ^= true,
                2 => self.opts.tray ^= true,
                _ => self.opts.notify ^= true,
            },
            Action::Price(n) => {
                self.opts.price = (self.opts.price as i32 + n).clamp(0, 20000) as u32
            }
            Action::Watch(pid, born) => {
                self.data.lab.focus(pid, born);
                self.detail = true;
                self.scroll = 0.
            }
            Action::Detail(on) => {
                self.detail = on;
                self.scroll = 0.
            }
            Action::Sort(i) => {
                self.reverse = i == self.sort && !self.reverse;
                self.sort = i;
                self.offset = 0
            }
            Action::List(step) => {
                self.offset = (self.offset as i32 + step * 10).max(0) as usize;
            }
            Action::Reset => {
                self.data.ranges.clear();
                self.data.record()
            }
            Action::Toggle(i) => {
                let a = &mut self.data.alerts[i];
                a.enabled = !a.enabled;
                a.since = None;
                a.active = false
            }
            Action::Step(i, by) => {
                let a = &mut self.data.alerts[i];
                a.limit = (a.limit as i32 + by).clamp(
                    1,
                    match i {
                        4 | 5 => 125,
                        6 | 7 => 2000,
                        _ => 100,
                    },
                ) as u32;
                a.since = None;
                a.active = false
            }
            Action::Mini => {
                self.mini = !self.mini;
                self.scroll = 0.;
                self.mouse = None
            }
            Action::Span => self.span = (self.span + 1) % 5,
            _ => {}
        }
    }
    pub fn tasks(&self, flag: &std::sync::atomic::AtomicBool) {
        flag.store(
            ((self.page == 2 || self.page == 4 && self.mode == 2) && !self.mini)
                || self.opts.games
                || self.data.lab.running_ai(),
            Ordering::Relaxed,
        )
    }
    pub fn wheel(&mut self, by: F) {
        self.scroll = (self.scroll + by).clamp(0., self.max_scroll);
        self.dirty = true
    }
    fn add(&mut self, x: F, y: F, w: F, h: F, action: Action, tip: &str) {
        self.hits.push(Hit {
            x,
            y,
            w,
            h,
            action,
            tip: tip.into(),
        })
    }
    pub fn hover(&self) -> Option<&Hit> {
        let (x, y) = self.mouse?;
        self.hits
            .iter()
            .rev()
            .find(|h| h.inside(x / self.factor, y / self.factor + self.scroll))
    }
    fn button(
        &mut self,
        c: &mut Canvas,
        t: Theme,
        x: F,
        y: F,
        w: F,
        label: &str,
        on: bool,
        a: Action,
        tip: &str,
    ) {
        let p = t.accent[0];
        c.rect(
            x,
            y - 15.,
            w,
            30.,
            8.,
            if on { mix(p, t.paper, 0.17) } else { t.sub },
        );
        c.center(x, y, w, label, 12.5, if on { p } else { t.weak }, true);
        self.add(x, y - 16., w, 32., a, tip)
    }
    fn header(&mut self, c: &mut Canvas, t: Theme, w: F) {
        let p = t.accent[0];
        let narrow = w < 1320.;
        c.rect(24., 18., 42., 42., 12., p);
        icon(c, 45., 39., 31., 5, if self.dark { t.bg } else { t.paper });
        if w >= 1080. {
            c.left(77., 38., 95., "SaarOSS", 19., p, true);
        }
        if !narrow {
            c.left(167., 38., 166., "System Monitor", 20., t.ink, true)
        }
        let x = if w < 1080. {
            76.
        } else if narrow {
            169.
        } else {
            342.
        };
        let slot = ((w - x - 392.) / 6.).clamp(78., 114.);
        c.rect(x, 19., slot * 6. + 8., 40., 12., t.paper);
        for (i, s) in TABS.iter().enumerate() {
            let a = x + 4. + i as F * slot;
            let key = if i == 5 { 8 } else { i + 1 };
            let i = if i == 5 { 6 } else { i };
            if self.page == i {
                c.rect(a, 23., slot, 32., 9., mix(p, t.paper, 0.19));
            }
            let alert = i == 3 && !self.data.active().is_empty();
            c.center(
                a,
                39.,
                slot,
                &if alert {
                    if slot < 96. {
                        "! Alarm".into()
                    } else {
                        format!("! {s}")
                    }
                } else {
                    s.to_string()
                },
                13.,
                if alert {
                    0xf16a70
                } else if i == self.page {
                    p
                } else {
                    t.weak
                },
                true,
            );
            self.add(
                a,
                20.,
                slot,
                38.,
                Action::Page(i),
                &format!("{}  ·  Strg+{}", s, key),
            );
        }
        for (i, label) in SCHEMES.iter().enumerate() {
            let col = colors(self.dark, i).accent[0];
            let x = w - 366. + i as F * 29.;
            if self.scheme == i {
                c.arc(x, 39., 11., 0., 360., 1.65, col)
            }
            c.dot(x, 39., 7.4, col);
            self.add(
                x - 13.,
                23.,
                26.,
                32.,
                Action::Palette(i),
                &format!("{label}  ·  Strg+K"),
            )
        }
        c.line(w - 285., 26., w - 285., 52., 1., t.edge);
        let gx = w - 249.;
        c.rect(
            gx - 20.,
            21.,
            40.,
            36.,
            10.,
            if self.page == 5 {
                mix(p, t.paper, 0.2)
            } else {
                t.paper
            },
        );
        for i in 0..3 {
            let y = 32. + i as F * 7.;
            let a = gx + [-4., 4., -2.][i];
            c.line(gx - 9., y, gx + 9., y, 1.7, p);
            c.dot(a, y, 3.2, p);
            c.dot(a, y, 1.3, t.paper)
        }
        self.add(
            gx - 20.,
            21.,
            40.,
            36.,
            Action::Page(5),
            "Einstellungen speichern und laden  ·  Strg+,",
        );
        c.rect(w - 221., 21., 39., 36., 10., t.paper);
        icon(c, w - 201.5, 39., 22., 9, p);
        self.add(
            w - 221.,
            21.,
            39.,
            36.,
            Action::Mini,
            "Mini-Monitor im Vordergrund  ·  Strg+M",
        );
        c.rect(w - 174., 21., 39., 36., 10., t.paper);
        icon(c, w - 154.5, 39., 22., if self.dark { 10 } else { 11 }, p);
        self.add(
            w - 174.,
            21.,
            39.,
            36.,
            Action::Theme,
            if self.dark {
                "Hellmodus  ·  Strg+L"
            } else {
                "Dunkelmodus  ·  Strg+L"
            },
        );
        let live = self.data.pc.cpu.is_some();
        c.dot(w - 115., 39., 4., if live { t.good } else { t.weak });
        c.right(w - 108., 39., 85., &self.clock, 14., t.weak, true);
        self.add(
            w - 124.,
            20.,
            102.,
            38.,
            Action::Nothing,
            if live {
                "Live  ·  Messung alle 0,5 Sekunden"
            } else {
                "Warte auf CPU-Messwerte"
            },
        );
    }
    fn tiles(&mut self, c: &mut Canvas, t: Theme, w: F) {
        let tw = (w - 96.) / 4.;
        for k in 0..4 {
            let i = self.opts.tiles[k];
            let x = 24. + k as F * (tw + 16.);
            let id = [0, 1, 2, 3, 1, 0, 1, 0, 3, 3][i];
            let col = t.accent[id];
            card(c, t, x, 78., tw, 133.);
            c.left(x + 16., 103., tw - 56., KEYS[i], 15., t.weak, true);
            c.left(
                x + 14.,
                141.,
                tw - 100.,
                &pretty(i, self.data.val(i)),
                if (4..=7).contains(&i) { 21. } else { 33. },
                t.ink,
                true,
            );
            let s = match i {
                0 => self.cpu.clone(),
                1 => self.data.gpu.name.clone(),
                2 => space(self.data.pc.ram),
                3 => space(self.data.gpu.mem),
                4..=7 => format!(
                    "Ring bis {}",
                    pretty(i, Some(self.data.alerts[i].limit as f64))
                ),
                _ => "Video · GPU".into(),
            };
            c.left(
                x + 16.,
                186.,
                tw - 28.,
                if s.is_empty() {
                    "Warte auf Messung"
                } else {
                    &s
                },
                13.2,
                t.weak,
                false,
            );
            let a = x + tw - 53.;
            c.arc(a, 139., 31., 0., 360., 6., mix(col, t.paper, 0.17));
            icon(c, a, 139., 29., id, col);
            self.rings.push((i, a, 139.));
            self.add(
                x,
                78.,
                tw,
                133.,
                Action::Tile(k),
                "Ziehen zum Tauschen · Klicken für Sensordetails",
            );
            let r = x + tw - 20.;
            for off in [-5., 0., 5.] {
                c.dot(r + off, 94., 1.5, t.weak)
            }
            self.add(
                r - 18.,
                79.,
                36.,
                28.,
                Action::Pick(k),
                "Messwert auswählen · Auswahl über Einstellungen speichern",
            );
        }
    }
    fn overview(&mut self, c: &mut Canvas, t: Theme, w: F, h: F, now: f64) -> F {
        self.tiles(c, t, w);
        let rows = self.data.cores.len().max(1).div_ceil(4);
        let bottom_min = (70. + rows as F * 29.)
            .max(66. + self.data.drives.len() as F * 40.)
            .max(230.);
        let avail = h - 227. - 16. - 42.;
        let ch = (avail * 0.49).min(avail - bottom_min).max(226.);
        let bh = (avail - ch).max(bottom_min);
        let by = 227. + ch + 16.;
        let side = ((w - 64.) * 0.305).max(306.);
        let cw = w - 64. - side;
        let rx = 40. + cw;
        let [p, q, blue, gold] = t.accent;
        card(c, t, 24., 227., cw, ch);
        card(c, t, rx, 227., side, ch);
        c.left(42., 255., 120., "Auslastung", 18., t.ink, true);
        self.button(
            c,
            t,
            157.,
            255.,
            130.,
            &(span_title(SPANS[self.span]) + "  ▾"),
            false,
            Action::Span,
            "Zeitraum auswählen  ·  Strg+Z",
        );
        for i in 0..2 {
            let x = cw - 249. + i as F * 66.;
            c.dot(x, 255., 5., t.accent[i]);
            c.left(x + 11., 255., 50., KEYS[i], 13., t.ink, true)
        }
        for i in 0..2 {
            self.button(
                c,
                t,
                cw - 111. + i as F * 59.,
                255.,
                56.,
                ["Auto", "100 %"][i],
                self.auto == (i == 0),
                Action::Auto(i == 0),
                "Prozentskala wechseln  ·  Strg+G",
            )
        }
        let span = SPANS[self.span] as f64;
        let peak = self.data.tracks[..2]
            .iter()
            .flat_map(|tr| {
                tr.points
                    .iter()
                    .rev()
                    .take_while(|(ts, _)| *ts >= now - span - LAG)
                    .filter_map(|p| p.1)
            })
            .fold(0., f64::max);
        self.plot = Plot {
            x: 88.,
            y: 288.,
            w: cw - 96.,
            h: ch - 104.,
            max: scale_limit(peak, self.auto),
        };
        let a = self.plot;
        for i in 0..=4 {
            let f = i as F / 4.;
            let y = a.y + a.h * f;
            c.line(a.x, y, a.x + a.w, y, 1., t.edge);
            c.right(
                31.,
                y,
                46.,
                &pct(Some(a.max * (1. - f as f64))),
                12.,
                t.weak,
                false,
            );
            let label = if i == 4 {
                "Jetzt".into()
            } else {
                age(span * (1. - f as f64))
            };
            c.center(
                a.x + f * a.w - 37.,
                227. + ch - 22.,
                74.,
                &label,
                12.,
                t.weak,
                false,
            );
        }
        self.add(a.x, a.y, a.w, a.h, Action::Plot, "");
        c.left(rx + 17., 255., side - 154., "Netzwerk", 17., t.ink, true);
        let nic = self.data.net_name();
        self.button(
            c,
            t,
            rx + side - 163.,
            255.,
            145.,
            &format!("{nic}  ▾"),
            false,
            Action::Adapter,
            &format!("{nic}  ·  Netzwerkadapter wählen  ·  Strg+N"),
        );
        let step = (ch - 56.) / 3.;
        for (i, k) in [10usize, 11, 4].into_iter().enumerate() {
            let y = 274. + (i as F + 0.5) * step;
            let col = [p, blue, q][i];
            if i > 0 {
                c.line(rx + 18., y - step / 2., w - 42., y - step / 2., 1., t.edge)
            }
            c.rect(rx + 18., y - 18., 36., 36., 10., mix(col, t.paper, 0.13));
            icon(c, rx + 36., y, 24., 6 + i, col);
            c.left(
                rx + 65.,
                y - 11.,
                149.,
                ["Empfang", "Versand", "GPU-Temperatur"][i],
                12.5,
                t.weak,
                true,
            );
            let v = self.data.val(k);
            let s = if i == 2 { unit(v, 0, "°C") } else { speed(v) };
            c.left(rx + 65., y + 10., 143., &s, 18., t.ink, true);
            let tr = &self.data.tracks[k];
            let peak = tr
                .points
                .iter()
                .rev()
                .take_while(|p| now - p.0 <= 61.)
                .filter_map(|p| p.1)
                .fold(1., f64::max);
            let a = Plot {
                x: rx + 210.,
                y: y - 17.,
                w: side - 232.,
                h: 34.,
                max: if i < 2 { peak * 1.12 } else { peak.max(90.) },
            };
            curve(c, a, tr, now, 60., col, 1.7);
            self.add(
                rx + 12.,
                y - step / 2.,
                side - 24.,
                step,
                if i == 2 {
                    Action::Page(1)
                } else {
                    Action::Adapter
                },
                if i == 2 {
                    "GPU-Temperatur der letzten Minute  ·  Sensoren öffnen"
                } else {
                    "Letzte Minute  ·  Netzwerkadapter auswählen"
                },
            );
        }
        let lw = (w - 64.) * 0.568;
        let dx = (lw - 22.) / 4.;
        let dy = (bh - 68.) / rows as F;
        let x = 40. + lw;
        for (a, b, shape, title, sub, col) in [
            (
                24.,
                lw,
                0,
                "Logische Prozessoren",
                format!("{} Threads", self.data.cores.len()),
                p,
            ),
            (
                x,
                w - 64. - lw,
                4,
                "Lokale Laufwerke",
                "Belegt / Gesamt".into(),
                blue,
            ),
        ] {
            card(c, t, a, by, b, bh);
            icon(c, a + 31., by + 31., 26., shape, col);
            c.left(a + 52., by + 31., b - 180., title, 17., t.ink, true);
            c.right(a + b - 142., by + 31., 124., &sub, 12., t.weak, false);
            c.line(a + 19., by + 56., a + b - 19., by + 56., 1., t.edge)
        }
        for (i, core) in self.data.cores.iter().enumerate() {
            let a = 35. + (i % 4) as F * dx;
            let b = by + 58. + dy * ((i / 4) as F + 0.5);
            c.left(a + 6., b, 30., &format!("{:02}", i + 1), 12., t.weak, true);
            c.line(a + 35., b, a + dx - 55., b, 5., t.edge);
            self.meters.push((i, a + 35., b, dx - 90., p));
            c.right(a + dx - 50., b, 44., &pct(core.to), 12., t.ink, true);
        }
        let step = (bh - 67.) / self.data.drives.len().max(1) as F;
        if self.data.drives.is_empty() {
            c.left(
                x + 20.,
                by + 85.,
                300.,
                "Keine Laufwerksdaten",
                14.,
                t.weak,
                false,
            )
        }
        for (i, d) in self.data.drives.iter().enumerate() {
            let y = by + 57. + step * (i as F + 0.5);
            let v = ratio(d.space);
            c.left(x + 19., y - 7., 70., &d.path, 14., t.ink, true);
            c.right(
                x + 70.,
                y - 7.,
                w - x - 170.,
                &space(d.space),
                13.,
                t.weak,
                false,
            );
            c.right(w - 99., y - 7., 56., &pct(v), 13., t.ink, true);
            c.line(x + 23., y + 10., w - 46., y + 10., 5., t.edge);
            if let Some(value) = v.filter(|n| *n > 0.) {
                c.line(
                    x + 23.,
                    y + 10.,
                    x + 23. + (w - x - 69.) * value as F / 100.,
                    y + 10.,
                    5.,
                    if value >= 90. { gold } else { blue },
                )
            }
            self.hits.push(Hit {
                x: x + 12.,
                y: y - step / 2.,
                w: w - x - 48.,
                h: step,
                action: Action::Page(1),
                tip: format!(
                    "{}   Lesen {}   ·   Schreiben {}",
                    d.path,
                    speed(d.read),
                    speed(d.write)
                ),
            });
        }
        by + bh
    }

    fn sensors(&mut self, c: &mut Canvas, t: Theme, w: F) -> F {
        let [p, q, blue, _] = t.accent;
        let rows = self.data.rows();
        let extra = &self.data.extra;
        let short = match (extra.temp, extra.power) {
            (Some(_), Some(_)) => "CPU · °C und Watt",
            (Some(_), None) => "CPU · nur °C",
            (None, Some(_)) => "CPU · nur Watt",
            _ => "CPU · °C und Watt fehlen",
        };
        self.button(
            c,
            t,
            w - 453.,
            98.,
            218.,
            short,
            extra.temp.is_some() || extra.power.is_some(),
            Action::Sources,
            "Zur CPU-Diagnose und zu den erkannten Messquellen springen",
        );
        let size = (w - 64.) / 2.;
        let right = 40. + size;
        c.left(24., 98., w - 245., "Sensoren & Laufwerke", 23., t.ink, true);
        self.button(
            c,
            t,
            w - 221.,
            98.,
            197.,
            "Min./Max. zurücksetzen",
            false,
            Action::Reset,
            "Nur die Extremwerte dieser Sitzung neu starten",
        );
        let mut end = 0f32;
        let cooler = &self.data.extra.cooling;
        let usb = cooler.corsair;
        let blocked = usb && !cooler.any();
        let problem = if cooler.denied {
            "USB-Zugriff verweigert oder Gerät belegt."
        } else {
            "Keine gültige USB-Antwort. Neuer Versuch folgt."
        };
        let show = usb || !rows[2].is_empty();
        let height = |i: usize| 94. + rows[i].len() as F * 36.;
        let cpu_end = 131. + height(0);
        let y_cool = cpu_end + 15.;
        let cool_h = if blocked {
            if rows[2].is_empty() {
                94.
            } else {
                height(2) + 32.
            }
        } else {
            height(2)
        };
        let drives_at = if !show {
            0
        } else if y_cool + cool_h > 131. + height(1) {
            1
        } else {
            2
        };
        for (j, chunk) in rows.iter().enumerate() {
            if j == 2 && !show {
                continue;
            }
            let x = if j == 1 { right } else { 24. };
            let top = if j == 2 { y_cool } else { 131. };
            let y = top + if j == 2 { cool_h } else { height(j) };
            end = end.max(y);
            card(c, t, x, top, size, y - top);
            icon(c, x + 31., top + 28., 26., [0, 1, 156][j], t.accent[j]);
            c.left(
                x + 52.,
                top + 28.,
                size - 68.,
                if j == 2 {
                    if usb {
                        "CPU-Kühlung · Corsair H100i Platinum"
                    } else {
                        "CPU-Kühlung · WMI"
                    }
                } else if j == 0 {
                    &self.cpu
                } else if self.data.gpu.name.is_empty() {
                    "Grafikkarte"
                } else {
                    &self.data.gpu.name
                },
                16.,
                t.ink,
                true,
            );
            let top = if j == 2 && blocked {
                c.left(x + 18., top + 62., size - 36., problem, 13., t.weak, false);
                self.add(x+10.,top+45.,size-20.,34.,Action::Nothing,"Windows erkennt die Kühlung. Andere Sensorprogramme können den USB-Zugriff belegen. Die Steuerung bleibt unverändert.");
                top + 32.
            } else {
                top
            };
            if !chunk.is_empty() {
                c.rect(x + 10., top + 51., size - 20., 29., 6., t.sub);
                let col = (size * 0.21).min(168.);
                let l = size - 3. * col - 18.;
                c.left(x + 17., top + 65., l - 18., "Messgröße", 12., t.weak, true);
                for (i, s) in ["Aktuell", "Minimum", "Maximum"].iter().enumerate() {
                    c.right(
                        x + l + i as F * col,
                        top + 65.,
                        col - 3.,
                        s,
                        12.,
                        t.weak,
                        true,
                    )
                }
                for (i, r) in chunk.iter().enumerate() {
                    let cy = top + 100. + i as F * 36.;
                    if i > 0 {
                        c.line(x + 18., cy - 18., x + size - 18., cy - 18., 1., t.edge)
                    }
                    c.left(x + 17., cy, l - 15., &r.key, 13., t.ink, false);
                    let range = self.data.ranges.get(&r.key).copied().unwrap_or_default();
                    for (k, v) in [r.value, range.low, range.high].into_iter().enumerate() {
                        c.right(
                            x + l + k as F * col,
                            cy,
                            col - 3.,
                            &unit(v, r.d, r.unit),
                            13.,
                            if k == 0 && v.is_some() {
                                [p, q, blue][j]
                            } else {
                                t.weak
                            },
                            k == 0,
                        )
                    }
                    self.add(x + 10., cy - 17., size - 20., 34., Action::Nothing, r.tip);
                }
            }
            if j == drives_at {
                let y = y + 15.;
                let dh = 96. + self.data.drives.len().max(1) as F * 35.;
                end = end.max(y + dh);
                card(c, t, x, y, size, dh);
                icon(c, x + 31., y + 28., 26., 4, blue);
                c.left(
                    x + 52.,
                    y + 28.,
                    size - 73.,
                    "Laufwerksaktivität",
                    16.,
                    t.ink,
                    true,
                );
                c.rect(x + 10., y + 51., size - 20., 29., 6., t.sub);
                c.left(x + 17., y + 65., size * 0.23, "Laufwerk", 12., t.weak, true);
                for (i, s) in ["Lesen", "Schreiben", "Frei"].iter().enumerate() {
                    c.right(
                        x + size * (0.21 + i as F * 0.25),
                        y + 65.,
                        size * 0.25 - 5.,
                        s,
                        12.,
                        t.weak,
                        true,
                    )
                }
                if self.data.drives.is_empty() {
                    c.left(
                        x + 18.,
                        y + 102.,
                        size - 32.,
                        "Keine Messung",
                        13.,
                        t.weak,
                        false,
                    )
                }
                for (i, d) in self.data.drives.iter().enumerate() {
                    let cy = y + 100. + i as F * 35.;
                    c.left(x + 17., cy, 70., &d.path, 13., t.ink, true);
                    if i > 0 {
                        c.line(x + 18., cy - 17., x + size - 18., cy - 17., 1., t.edge)
                    }
                    let rate = |b: V| unit(b.map(|n| n / 1e6), 2, "MB/s");
                    for (k, v) in [
                        rate(d.read),
                        rate(d.write),
                        unit(d.space.map(|(u, t)| (t - u) as f64 / GIB), 1, "GiB"),
                    ]
                    .iter()
                    .enumerate()
                    {
                        c.right(
                            x + size * (0.21 + k as F * 0.25),
                            cy,
                            size * 0.25 - 5.,
                            v,
                            13.,
                            [blue, p, t.weak][k],
                            k < 2,
                        )
                    }
                }
            }
        }
        let y = end + 16.;
        card(c, t, 24., y, w - 48., 152.);
        self.button(
            c,
            t,
            w - 689.,
            y + 26.,
            190.,
            "Einrichtungsassistent",
            true,
            Action::Page(7),
            "Strg+9 · Ryzen-Sensoren Schritt für Schritt einrichten",
        );
        self.button(
            c,
            t,
            w - 295.,
            y + 26.,
            250.,
            if self.ryzen {
                "Ryzen über PawnIO · An"
            } else {
                "Ryzen über PawnIO · Aus"
            },
            self.ryzen,
            Action::Ryzen,
            "Optionalen Treiber nutzen · keine Installation · im Profil speicherbar",
        );
        self.button(
            c,
            t,
            w - 489.,
            y + 26.,
            184.,
            "Einrichtung prüfen",
            false,
            Action::CheckSetup,
            "CPU-Modell, Treibersignatur und Modul ohne Gerätezugriff prüfen",
        );
        let s = &self.data.extra;
        c.left(43., y + 24., w - 86., "CPU-Messquellen", 16., t.ink, true);
        for (i, (title, src, val)) in [
            ("Temperatur", &s.temperature_source, s.temp),
            ("Paketleistung", &s.power_source, s.power),
        ]
        .into_iter()
        .enumerate()
        {
            let cy = y + 56. + i as F * 28.;
            c.left(43., cy, 157., title, 14., t.weak, false);
            c.left(
                205.,
                cy,
                132.,
                &pretty(if i == 0 { 5 } else { 7 }, val),
                14.,
                if val.is_some() { t.good } else { t.weak },
                true,
            );
            c.left(
                340.,
                cy,
                w - 395.,
                if !src.is_empty() {
                    src
                } else if val.is_some() {
                    &s.source
                } else {
                    "Kein gültiger Messwert"
                },
                13.5,
                t.ink,
                false,
            );
        }
        let msg = if s.status.is_empty() {
            "Messquellen werden geprüft …"
        } else {
            &s.status
        };
        c.left(43., y + 122., w - 86., msg, 13., t.weak, false);
        let tip = msg.to_string();
        self.add(40., y + 105., w - 82., 34., Action::Nothing, &tip);
        y + 152.
    }
    fn processes(&mut self, c: &mut Canvas, t: Theme, w: F) -> F {
        if self.detail {
            return self.process_list(c, t, w);
        }
        self.button(
            c,
            t,
            w - 208.,
            102.,
            184.,
            "Alle Prozesse   ›",
            true,
            Action::Detail(true),
            "Sortieren, blättern und Prozesse beobachten",
        );
        c.left(
            24.,
            100.,
            w - 48.,
            "Prozesse mit der höchsten Auslastung",
            23.,
            t.ink,
            true,
        );
        let size = (w - 64.) / 2.;
        for (i, list) in [&self.data.top.cpu, &self.data.top.ram]
            .into_iter()
            .enumerate()
        {
            let x = 24. + i as F * (size + 16.);
            let col = t.accent[2 * i];
            card(c, t, x, 140., size, 430.);
            icon(c, x + 31., 172., 27., 2 * i, col);
            c.left(
                x + 54.,
                172.,
                size - 90.,
                ["Top 5  ·  CPU", "Top 5  ·  Arbeitsspeicher"][i],
                17.,
                t.ink,
                true,
            );
            c.line(x + 17., 198., x + size - 17., 198., 1., t.edge);
            if list.is_empty() {
                c.left(
                    x + 19.,
                    245.,
                    size - 40.,
                    if self.data.times[4].map_or(true, |v| v < 3.) {
                        "Warte auf Messwerte …"
                    } else {
                        "Keine lesbaren Prozessdaten"
                    },
                    14.,
                    t.weak,
                    false,
                )
            }
            for (j, row) in list.iter().enumerate() {
                let y = 235. + j as F * 69.;
                c.center(x + 13., y, 34., &format!("{:02}", j + 1), 14., col, true);
                c.left(x + 51., y - 9., size - 180., &row.name, 15., t.ink, true);
                c.left(
                    x + 51.,
                    y + 11.,
                    size - 180.,
                    &format!("PID {}", row.id),
                    12.,
                    t.weak,
                    false,
                );
                let txt = if i == 0 {
                    unit(row.cpu, 1, "%")
                } else {
                    unit(row.ram.map(|b| b / 1048576.), 1, "MiB")
                };
                c.right(x + size - 140., y, 121., &txt, 15., col, true);
                if j < 4 {
                    c.line(x + 20., y + 34., x + size - 20., y + 34., 1., t.edge)
                }
                self.hits.push(Hit {
                    x: x + 12.,
                    y: y - 32.,
                    w: size - 24.,
                    h: 64.,
                    action: if row.born != 0 {
                        Action::Watch(row.id, row.born)
                    } else {
                        Action::Detail(true)
                    },
                    tip: format!(
                        "{}  ·  PID {}  ·  {}  ·  Details öffnen",
                        row.name, row.id, txt
                    ),
                })
            }
        }
        card(c, t, 24., 586., w - 48., 91.);
        c.left(43., 615., w - 86., "Nur lesender Zugriff", 15., t.ink, true);
        c.left(43.,646.,w-86.,"Alle 2 Sekunden, solange diese Ansicht geöffnet ist. CPU bezogen auf alle Threads. RAM zeigt den Arbeitssatz. Geschützte Prozesse können fehlen.",13.,t.weak,false);
        677.
    }
    fn alerts(&mut self, c: &mut Canvas, t: Theme, w: F) -> F {
        c.left(24., 99., w - 50., "Warnungen", 23., t.ink, true);
        c.left(24.,134.,w-50.,"Ab drei Sekunden am Grenzwert erscheint ein Hinweis im Fenster. Die Auswahl lässt sich in den Einstellungen speichern.",14.,t.weak,false);
        let size = (w - 64.) / 2.;
        for (j, group) in [[0, 2, 5, 7, 3], [1, 4, 6, 8, 9]].into_iter().enumerate() {
            let x = 24. + j as F * (size + 16.);
            card(c, t, x, 165., size, 462.);
            c.left(
                x + 19.,
                197.,
                size - 38.,
                ["System & Speicher", "Grafik & Video"][j],
                17.,
                t.ink,
                true,
            );
            for (k, i) in group.into_iter().enumerate() {
                let y = 261. + k as F * 79.;
                let a = self.data.alerts[i];
                let val = self.data.val(i);
                let step = if i == 6 || i == 7 { 5 } else { 1 };
                c.line(x + 18., y - 39., x + size - 18., y - 39., 1., t.edge);
                c.left(x + 18., y - 11., size - 261., KEYS[i], 14., t.ink, true);
                c.left(
                    x + 18.,
                    y + 11.,
                    size - 261.,
                    &if val.is_none() {
                        "Kein Messwert".into()
                    } else {
                        format!("Aktuell {}", pretty(i, val))
                    },
                    12.,
                    if a.active { 0xf16a70 } else { t.weak },
                    false,
                );
                self.button(
                    c,
                    t,
                    x + size - 239.,
                    y,
                    33.,
                    "−",
                    false,
                    Action::Step(i, -step),
                    "Grenzwert senken",
                );
                c.center(
                    x + size - 205.,
                    y,
                    84.,
                    &pretty(i, Some(a.limit as f64)),
                    14.,
                    t.ink,
                    true,
                );
                self.button(
                    c,
                    t,
                    x + size - 120.,
                    y,
                    33.,
                    "+",
                    false,
                    Action::Step(i, step),
                    "Grenzwert erhöhen",
                );
                self.button(
                    c,
                    t,
                    x + size - 75.,
                    y,
                    57.,
                    if a.enabled { "Ein" } else { "Aus" },
                    a.enabled,
                    Action::Toggle(i),
                    "Warnung für diese Sitzung ein- oder ausschalten",
                );
            }
        }
        627.
    }
    fn compact(&mut self, c: &mut Canvas, t: Theme, w: F) -> F {
        c.left(
            15.,
            23.,
            w - 120.,
            "SaarOSS Monitor",
            16.,
            t.accent[0],
            true,
        );
        self.button(
            c,
            t,
            w - 109.,
            23.,
            94.,
            "Vergrößern",
            false,
            Action::Mini,
            "Zurück zur Übersicht  ·  Strg+M oder Esc",
        );
        for i in 0..4 {
            let y = 66. + 37. * i as F;
            let a = w * 0.41;
            let b = w - 80.;
            c.left(15., y, a - 19., KEYS[i], 13.5, t.ink, true);
            c.right(
                w - 73.,
                y,
                58.,
                &pct(self.data.val(i)),
                14.,
                t.accent[i],
                true,
            );
            c.line(a, y, b, y, 5., t.edge);
            self.meters.push((10000 + i, a, y, b - a, t.accent[i]));
        }
        c.line(15., 201., w - 15., 201., 1., t.edge);
        c.left(
            14.,
            222.,
            w - 28.,
            &format!(
                "GPU   {}     ·     {}     ·     {}",
                pretty(4, self.data.val(4)),
                pretty(6, self.data.val(6)),
                unit(self.data.gpu.core, 0, "MHz")
            ),
            13.,
            t.weak,
            true,
        );
        c.left(
            14.,
            250.,
            w - 28.,
            &if self.data.lab.runs.iter().any(|r| r.active()) {
                format!(
                    "{}   ·   Encoder {}   ·   VRAM frei {}",
                    if self.data.lab.running_ai() {
                        "KI aktiv"
                    } else {
                        "Gaming aktiv"
                    },
                    pct(self.data.gpu.enc),
                    unit(
                        self.data
                            .gpu
                            .mem
                            .map(|(u, t)| t.saturating_sub(u) as f64 / GIB),
                        1,
                        "GiB"
                    )
                )
            } else {
                format!(
                    "↓  {}      ↑  {}",
                    speed(self.data.val(10)),
                    speed(self.data.val(11))
                )
            },
            13.,
            t.weak,
            false,
        );
        270.
    }
    pub fn render(&mut self, c: &mut Canvas, now: f64) {
        self.now = now;
        let t = colors(self.dark, self.scheme);
        let (wp, hp) = (c.w as F, c.h as F);
        let z = if self.mini {
            (wp / 386.).min(hp / 274.).clamp(0.75, 2.)
        } else {
            self.dpi
                .max((wp / 1380.).min(hp / 900.).min(1.48))
                .min(wp / 960.)
                .max(0.5)
        };
        let (w, h) = (wp / z, hp / z);
        c.z = z;
        self.factor = z;
        c.sy = self.scroll;
        let d = &self.data;
        let refresh = self.dirty
            || self.bg.len() != (c.w * c.h) as usize
            || now - self.stamp >= 1.
            || (self.rev != d.revision && now - self.stamp > 0.38);
        if refresh {
            self.rev = d.revision;
            self.stamp = now;
            self.dirty = false;
            for _ in 0..2 {
                self.meters.clear();
                self.rings.clear();
                self.hits.clear();
                self.plot = Plot::default();
                c.sy = self.scroll;
                c.clear(t.bg);
                let end = if self.mini {
                    self.compact(c, t, w)
                } else {
                    self.header(c, t, w);
                    let y = match self.page {
                        0 => self.overview(c, t, w, h, now),
                        1 => self.sensors(c, t, w),
                        2 => self.processes(c, t, w),
                        3 => self.alerts(c, t, w),
                        7 => self.assistent(c, t, w),
                        6 => self.energy(c, t, w),
                        4 => self.analysis_view(c, t, w, now),
                        _ => self.preferences(c, t, w, now),
                    };
                    let footer = (y + 22.).max(h - 20.);
                    c.left(
                        25.,
                        footer,
                        380.,
                        "SaarOSS.de – Michael Nicola",
                        12.,
                        t.weak,
                        false,
                    );
                    c.right(
                        w - 455.,
                        footer,
                        430.,
                        "System Monitor  1.6.0-RC1     ·     Rust     ·     GPL-3.0",
                        12.,
                        t.weak,
                        false,
                    );
                    footer + 20.
                };
                self.max_scroll = (end - h).max(0.);
                if self.scroll > self.max_scroll + 0.1 {
                    self.scroll = self.max_scroll;
                    continue;
                }
                break;
            }
            if self.max_scroll > 0.5 {
                let len = (h * h / (self.max_scroll + h)).max(35.);
                c.rect(w - 8., self.scroll + 3., 5., h - 6., 2., t.edge);
                c.rect(
                    w - 8.,
                    self.scroll + 3. + (h - len - 6.) * self.scroll / self.max_scroll,
                    5.,
                    len,
                    2.,
                    t.weak,
                )
            }
            c.save_base(&mut self.bg);
        } else {
            c.restore(&self.bg)
        }
        for &(i, x, y) in &self.rings {
            if let Some(v) = self.data.tracks[i].value(now).filter(|v| *v > 0.) {
                let limit = if (4..=7).contains(&i) {
                    self.data.alerts[i].limit as f64
                } else {
                    100.
                };
                c.arc(
                    x,
                    y,
                    31.,
                    -90.,
                    (v / limit * 360.).min(360.) as F,
                    6.,
                    t.accent[[0, 1, 2, 3, 1, 0, 1, 0, 3, 3][i]],
                )
            }
        }
        for &(i, x, y, len, col) in &self.meters {
            let tr = if i >= 10000 {
                self.data.tracks.get(i - 10000)
            } else {
                self.data.cores.get(i)
            };
            if let Some(v) = tr.and_then(|m| m.value(now)).filter(|n| *n > 0.) {
                c.line(x, y, x + (len * v as F / 100.).max(0.7), y, 5., col)
            }
        }
        if self.plot.w > 0. {
            for i in 0..2 {
                curve(
                    c,
                    self.plot,
                    &self.data.tracks[i],
                    now - LAG,
                    SPANS[self.span] as f64,
                    t.accent[i],
                    2.2,
                )
            }
        }
        let alerts = self.data.active();
        if !alerts.is_empty() {
            let i = alerts[0];
            let s = if alerts.len() > 1 {
                format!("   + {}", alerts.len() - 1)
            } else {
                String::new()
            };
            let y = self.scroll + h - 21.;
            c.rect(8., y - 16., w - 16., 32., 9., 0xab344d);
            c.center(
                12.,
                y,
                w - 24.,
                &format!(
                    "Warnung   ·   {}   {}{}",
                    KEYS[i],
                    pretty(i, self.data.val(i)),
                    s
                ),
                13.,
                0xffffff,
                true,
            );
        }
        if let (Some(k), Some((px, py))) = (self.drag_tile, self.mouse) {
            let x = (px / z - 87.).clamp(8., w - 184.);
            let y = py / z + self.scroll;
            c.rect(x, y - 17., 174., 34., 9., t.ink);
            c.center(x, y, 174., KEYS[self.opts.tiles[k]], 14., t.paper, true)
        } else if let Some(hit) = self.hover() {
            let (px, py) = self.mouse.unwrap();
            let (x, y) = (px / z, py / z + self.scroll);
            let (tip, ty) = if hit.action == Action::Plot {
                let a = self.plot;
                let age_s = ((a.x + a.w - x) / a.w) as f64 * SPANS[self.span] as f64;
                let at = now - LAG - age_s;
                c.line(x, a.y, x, a.y + a.h, 1., t.weak);
                (
                    format!(
                        "Vor {}    CPU {}    GPU {}",
                        age(age_s),
                        pct(self.data.tracks[0].near(at)),
                        pct(self.data.tracks[1].near(at))
                    ),
                    a.y + 14.,
                )
            } else {
                (
                    hit.tip.clone(),
                    if y - self.scroll + 56. > h {
                        y - 27.
                    } else {
                        y + 30.
                    },
                )
            };
            if !tip.is_empty() {
                let len = (tip.chars().count() as F * 7.0 + 25.).min(w - 16.);
                let a = (x - len / 2.).clamp(8., (w - len - 8.).max(8.));
                let b = ty.clamp(self.scroll + 17., self.scroll + (h - 17.).max(17.));
                c.rect(a, b - 14., len, 28., 7., t.ink);
                c.center(a + 4., b, len - 8., &tip, 12., t.paper, true)
            }
        }
    }
}
fn curve(c: &mut Canvas, a: Plot, tr: &Track, now: f64, span: f64, col: u32, width: f32) {
    if a.w <= 1. || a.h <= 1. || tr.points.is_empty() || a.y + a.h < c.sy {
        return;
    }
    let mut v = vec![];
    let mut prev = None;
    let mut last = None;
    let start = tr
        .points
        .partition_point(|p| p.0 < now - span)
        .saturating_sub(1);
    c.clip(a.x - 0.1, a.y - 4., a.w + 0.2, a.h + 9.);
    let draw = |c: &mut Canvas, pts: &mut Vec<Point>| {
        c.path(pts, width, col, Some((a.y, a.y + a.h)));
        pts.clear()
    };
    let mut bucket = None;
    let mut lo = 0f32;
    let mut hi = 0f32;
    for &(t, value) in tr.points.range(start..) {
        if prev.is_some_and(|(ts, _): (f64, f32)| t - ts > 2.6) || value.is_none() {
            if bucket.is_some() {
                v.push(Point(bucket.unwrap(), lo));
                v.push(Point(bucket.unwrap(), hi));
                bucket = None
            }
            draw(c, &mut v);
            prev = None;
            last = None;
        }
        let Some(n) = value else { continue };
        let x = a.x + a.w * (1. - ((now - t) / span) as F);
        let y = a.y + a.h * (1. - (n / a.max).clamp(0., 1.) as F);
        if t > now {
            if let Some((before, oy)) = prev {
                let y = oy + (y - oy) * ((now - before) / (t - before)) as F;
                if let Some(b) = bucket.take() {
                    v.push(Point(b, lo));
                    v.push(Point(b, hi))
                }
                v.push(Point(a.x + a.w, y));
                last = Some((a.x + a.w, y, now));
            }
            break;
        }
        if span > 300. {
            let b = (x * c.z).floor() / c.z;
            if bucket == Some(b) {
                lo = lo.min(y);
                hi = hi.max(y)
            } else {
                if let Some(px) = bucket {
                    v.push(Point(px, lo));
                    if hi > lo {
                        v.push(Point(px, hi))
                    }
                }
                bucket = Some(b);
                lo = y;
                hi = y
            }
        } else {
            v.push(Point(x, y))
        }
        prev = Some((t, y));
        last = Some((x, y, t));
    }
    if let Some(b) = bucket {
        v.push(Point(b, lo));
        if hi > lo {
            v.push(Point(b, hi))
        }
    }
    draw(c, &mut v);
    c.unclip();
    if let Some((x, y, t)) = last {
        if now - t < 1.6 && x >= a.x {
            c.dot(x, y, width * 1.65, col)
        }
    }
}
