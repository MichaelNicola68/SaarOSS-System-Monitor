// SPDX-License-Identifier: GPL-3.0-only
// SaarOSS System Monitor 1.6.0-RC1 · SaarOSS.de – Michael Nicola
// Programmiert von ChatGPT (OpenAI), Rust-Neufassung des Monitors 1.2.0.
#![cfg_attr(not(test), windows_subsystem = "windows")]
#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
compile_error!("Diese Oberfläche setzt Windows x64 voraus.");
mod analysis;
mod canvas;
mod dienst_setup;
mod hardware;
mod journal;
mod kanal;
mod kuehlung;
mod model;
#[cfg(test)]
mod regression151;
mod report;
mod ryzen;
mod settings;
mod setup;
#[cfg(test)]
mod tests;
mod tray;
mod view;
mod wmi;
use canvas::{Api, Canvas};
use hardware::{wide, Ptr, Workers};
use model::{span_title, SPANS};
use std::{
    cell::{Cell, RefCell},
    mem::{size_of, zeroed},
    ptr::null_mut as nil,
    time::{Duration, Instant},
};
use tray::documents;
use view::{Action, View};
#[repr(C)]
#[derive(Default, Copy, Clone)]
struct Rect {
    x: i32,
    y: i32,
    r: i32,
    b: i32,
}
#[repr(C)]
#[derive(Default, Copy, Clone)]
struct Pos {
    x: i32,
    y: i32,
}
#[repr(C)]
struct Msg {
    hwnd: Ptr,
    id: u32,
    w: usize,
    l: isize,
    time: u32,
    pt: Pos,
    private: u32,
}
#[repr(C)]
struct MinMax {
    reserved: Pos,
    max: Pos,
    at: Pos,
    min: Pos,
    limit: Pos,
}
#[repr(C)]
struct Watch {
    size: u32,
    flags: u32,
    hwnd: Ptr,
    hover: u32,
}
#[repr(C)]
struct Class {
    size: u32,
    style: u32,
    callback: unsafe extern "system" fn(Ptr, u32, usize, isize) -> isize,
    a: i32,
    b: i32,
    instance: Ptr,
    icon: Ptr,
    cursor: Ptr,
    background: Ptr,
    menu: Ptr,
    name: *const u16,
    small: Ptr,
}
#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(c: &Class) -> u16;
    fn CreateWindowExW(
        e: u32,
        cls: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Ptr,
        menu: Ptr,
        inst: Ptr,
        p: Ptr,
    ) -> Ptr;
    fn SetForegroundWindow(w: Ptr) -> i32;
    fn ShowWindow(w: Ptr, how: i32) -> i32;
    fn DestroyWindow(w: Ptr) -> i32;
    fn DefWindowProcW(w: Ptr, msg: u32, wp: usize, lp: isize) -> isize;
    fn GetClientRect(w: Ptr, r: &mut Rect) -> i32;
    fn GetWindowRect(w: Ptr, r: &mut Rect) -> i32;
    fn GetDC(w: Ptr) -> Ptr;
    fn ReleaseDC(w: Ptr, dc: Ptr) -> i32;
    fn ValidateRect(w: Ptr, r: Ptr) -> i32;
    fn GetCursorPos(p: &mut Pos) -> i32;
    fn LoadCursorW(inst: Ptr, name: usize) -> Ptr;
    fn LoadIconW(inst: Ptr, name: usize) -> Ptr;
    fn SetCursor(c: Ptr) -> Ptr;
    fn SetCapture(w: Ptr) -> Ptr;
    fn ReleaseCapture() -> i32;
    fn TrackMouseEvent(w: &mut Watch) -> i32;
    fn GetKeyState(k: i32) -> i16;
    fn IsIconic(w: Ptr) -> i32;
    fn IsZoomed(w: Ptr) -> i32;
    fn GetSystemMetrics(i: i32) -> i32;
    fn SetWindowPos(
        w: Ptr,
        after: isize,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> i32;
    fn PeekMessageW(msg: &mut Msg, w: Ptr, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(m: &Msg) -> i32;
    fn DispatchMessageW(m: &Msg) -> isize;
    fn MsgWaitForMultipleObjectsEx(
        count: u32,
        handles: Ptr,
        timeout: u32,
        mask: u32,
        flags: u32,
    ) -> u32;
    fn CreatePopupMenu() -> Ptr;
    fn AppendMenuW(menu: Ptr, flags: u32, id: usize, name: *const u16) -> i32;
    fn TrackPopupMenu(menu: Ptr, flags: u32, x: i32, y: i32, r: i32, w: Ptr, rect: Ptr) -> i32;
    fn DestroyMenu(menu: Ptr) -> i32;
    fn MessageBoxW(w: Ptr, text: *const u16, title: *const u16, flags: u32) -> i32;
    fn GetDpiForWindow(h: Ptr) -> u32;
    fn SetProcessDPIAware() -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: Ptr) -> Ptr;
    fn CreateWaitableTimerExW(sec: Ptr, name: Ptr, flags: u32, access: u32) -> Ptr;
    fn SetWaitableTimer(
        handle: Ptr,
        due: *const i64,
        period: i32,
        callback: Ptr,
        arg: Ptr,
        resume: i32,
    ) -> i32;
    fn CloseHandle(h: Ptr) -> i32;
    fn GetLocalTime(t: *mut [u16; 8]);
    fn SetDefaultDllDirectories(flags: u32) -> i32;
}
// Timer gilt nur für dieses Fenster. Die globale Timerauflösung bleibt unangetastet.
struct FrameTimer(Ptr);
impl FrameTimer {
    unsafe fn new() -> Self {
        Self(CreateWaitableTimerExW(nil(), nil(), 2, 0x100002))
    }
    unsafe fn wait(&self, delay: Duration, animate: bool) {
        if animate && !self.0.is_null() && delay > Duration::ZERO {
            let due = -((delay.as_nanos() / 100).max(1) as i64);
            if SetWaitableTimer(self.0, &due, 0, nil(), nil(), 0) != 0 {
                MsgWaitForMultipleObjectsEx(
                    1,
                    (&self.0 as *const Ptr).cast_mut().cast(),
                    250,
                    0x4ff,
                    4,
                );
                return;
            }
        }
        MsgWaitForMultipleObjectsEx(0, nil(), delay.as_millis().clamp(1, 220) as u32, 0x4ff, 4);
    }
}
impl Drop for FrameTimer {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}
fn date() -> String {
    let mut t = [0u16; 8];
    unsafe { GetLocalTime(&mut t) }
    format!("{:04}-{:02}-{:02}", t[0], t[1], t[3])
}
fn clock() -> String {
    let mut t = [0u16; 8];
    unsafe { GetLocalTime(&mut t) }
    format!("{:02}:{:02}:{:02}", t[4], t[5], t[6])
}
const TITLE: &str = "SaarOSS System Monitor 1.6.0-RC1";
enum Input {
    Move(f32, f32),
    Leave,
    Click(f32, f32),
    Wheel(f32),
    Key(usize, bool),
    Refresh,
    Close,
    Up(f32, f32),
    Cancel,
    Restore,
}
thread_local! {
 static EVENTS: RefCell<Vec<Input>>=const{RefCell::new(Vec::new())};
 static MINI:Cell<bool>=const{Cell::new(false)};
 static CURSOR:Cell<usize>=const{Cell::new(32512)};
}
fn post(e: Input) {
    EVENTS.with(|q| q.borrow_mut().push(e))
}
fn events() -> Vec<Input> {
    EVENTS.with(|q| std::mem::take(&mut *q.borrow_mut()))
}
unsafe extern "system" fn callback(w: Ptr, msg: u32, wp: usize, lp: isize) -> isize {
    let (x, y) = (lp as i16 as f32, (lp >> 16) as i16 as f32);
    match msg {
        0x24 => {
            let m = &mut *(lp as *mut MinMax);
            m.min = if MINI.get() {
                Pos { x: 356, y: 275 }
            } else {
                Pos { x: 740, y: 470 }
            };
            0
        }
        0x14 => 1,
        0x0f => {
            ValidateRect(w, nil());
            post(Input::Refresh);
            0
        }
        5 => {
            post(Input::Refresh);
            0
        }
        0x10 => {
            post(Input::Close);
            0
        }
        0x20 if (lp & 0xffff) == 1 => {
            SetCursor(LoadCursorW(nil(), CURSOR.get()));
            1
        }
        0x200 => {
            let mut t = Watch {
                size: size_of::<Watch>() as u32,
                flags: 2,
                hwnd: w,
                hover: 0,
            };
            TrackMouseEvent(&mut t);
            post(Input::Move(x, y));
            0
        }
        0x2a3 => {
            post(Input::Leave);
            0
        }
        0x201 => {
            post(Input::Click(x, y));
            0
        }
        0x8001 if matches!(lp, 0x202 | 0x205 | 0x405) => {
            post(Input::Restore);
            0
        }
        0x215 => {
            post(Input::Cancel);
            0
        }
        0x202 => {
            post(Input::Up(x, y));
            0
        }
        0x20a => {
            post(Input::Wheel(-((wp >> 16) as i16 as f32) * 0.4));
            0
        }
        0x100 => {
            if lp & (1 << 30) == 0 || matches!(wp, 0x21 | 0x22 | 0x26 | 0x28) {
                post(Input::Key(wp, GetKeyState(17) < 0));
            }
            0
        }
        _ => DefWindowProcW(w, msg, wp, lp),
    }
}
unsafe fn popup(w: Ptr, items: Vec<(String, bool)>) -> Option<usize> {
    let m = CreatePopupMenu();
    if m.is_null() {
        return None;
    }
    for (i, (s, on)) in items.into_iter().enumerate() {
        AppendMenuW(
            m,
            if on { 8 } else { 0 },
            i + 1,
            wide(&s.replace('&', "&&")).as_ptr(),
        );
    }
    let mut p = Pos::default();
    GetCursorPos(&mut p);
    let pos = TrackPopupMenu(m, 0x182, p.x, p.y, 0, w, nil());
    DestroyMenu(m);
    (pos > 0).then(|| pos as usize - 1)
}
fn hotkey(key: usize, ctrl: bool, v: &View) -> Option<Action> {
    if ctrl {
        Some(match key {
            0x35 if !v.mini => Action::Mode(0),
            0x31..=0x34 if !v.mini => Action::Page(key - 0x31),
            0x36 if !v.mini => Action::Mode(1),
            0x39 if !v.mini => Action::Page(7),
            0x38 if !v.mini => Action::Page(6),
            0x37 if !v.mini => Action::Mode(2),
            0xbc if !v.mini => Action::Page(5),
            0x4c => Action::Theme,
            0x4b => Action::Palette((v.scheme + 1) % 3),
            0x47 => Action::Auto(!v.auto),
            0x4e => Action::Adapter,
            0x5a => Action::Span,
            0x4d => Action::Mini,
            _ => return None,
        })
    } else if key == 27 {
        Some(if v.mini {
            Action::Mini
        } else if v.page == 7 {
            Action::Page(1)
        } else {
            Action::Page(0)
        })
    } else {
        None
    }
}
struct Window {
    hwnd: Ptr,
    saved: Rect,
    zoom: bool,
    drag: bool,
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}
impl Window {
    unsafe fn open() -> Option<Self> {
        let instance = GetModuleHandleW(nil());
        let name = wide("SaarOSSMonitor160RC1");
        let mut icon = LoadIconW(instance, 1);
        if icon.is_null() {
            icon = LoadIconW(nil(), 32512)
        }
        let cls = Class {
            size: size_of::<Class>() as u32,
            style: 3,
            callback,
            a: 0,
            b: 0,
            instance,
            icon,
            cursor: LoadCursorW(nil(), 32512),
            background: nil(),
            menu: nil(),
            name: name.as_ptr(),
            small: icon,
        };
        if RegisterClassExW(&cls) == 0 {
            return None;
        }
        let w = CreateWindowExW(
            0,
            name.as_ptr(),
            wide(TITLE).as_ptr(),
            0xcf0000,
            i32::MIN,
            i32::MIN,
            1166,
            877,
            nil(),
            nil(),
            instance,
            nil(),
        );
        if w.is_null() {
            return None;
        }
        let dpi = (GetDpiForWindow(w) as f32 / 96.).clamp(1., 2.);
        let (sw, sh) = (GetSystemMetrics(0), GetSystemMetrics(1));
        let (width, height) = (
            ((1166. * dpi) as i32).min(sw - 30),
            ((877. * dpi) as i32).min(sh - 86),
        );
        SetWindowPos(
            w,
            0,
            (sw - width) / 2,
            (sh - height) / 2 - 12,
            width,
            height,
            0x14,
        );
        Some(Self {
            hwnd: w,
            saved: Rect::default(),
            zoom: false,
            drag: false,
        })
    }
    unsafe fn perform(&mut self, v: &mut View, a: Action) {
        let w = self.hwnd;
        match a {
            Action::Pick(k) => {
                if let Some(i) = popup(w, v.choices(k)) {
                    v.pick(k, i)
                }
            }
            Action::Setup(job) => {
                if v.page == 7 && !v.mini {
                    v.setup.act(w, job, v.ryzen);
                    v.dirty = true;
                }
            }
            Action::CheckSetup => {
                MessageBoxW(
                    w,
                    wide(&ryzen::diagnose()).as_ptr(),
                    wide("SaarOSS · Ryzen-Einrichtung").as_ptr(),
                    64,
                );
                v.dirty = true;
            }
            Action::Import => {
                if let Some(path) = choose_csv(w) {
                    v.import_file(path);
                }
            }
            Action::Adapter => {
                let mut list = vec![("Alle Adapter".into(), v.data.adapter.is_none())];
                for n in &v.data.pc.net {
                    list.push((n.name.clone(), v.data.adapter == Some(n.id)))
                }
                if let Some(i) = popup(w, list) {
                    v.data.set_adapter(if i == 0 {
                        None
                    } else {
                        v.data.pc.net.get(i - 1).map(|a| a.id)
                    });
                    v.dirty = true;
                }
            }
            Action::Span => {
                if let Some(i) = popup(
                    w,
                    SPANS
                        .iter()
                        .enumerate()
                        .map(|(i, s)| (span_title(*s), i == v.span))
                        .collect(),
                ) {
                    v.span = i;
                    v.dirty = true
                }
            }
            Action::Mini => {
                v.apply(a);
                MINI.set(v.mini);
                if v.mini {
                    self.zoom = IsZoomed(w) != 0;
                    if self.zoom {
                        ShowWindow(w, 9);
                    }
                    GetWindowRect(w, &mut self.saved);
                    SetWindowPos(w, -1, 0, 0, (406. * v.dpi) as i32, (319. * v.dpi) as i32, 2);
                } else {
                    if IsZoomed(w) != 0 {
                        ShowWindow(w, 9);
                    }
                    let r = self.saved;
                    SetWindowPos(w, -2, r.x, r.y, r.r - r.x, r.b - r.y, 0);
                    if self.zoom {
                        ShowWindow(w, 3);
                    }
                }
            }
            Action::Nothing | Action::Plot => {}
            _ => v.apply(a),
        }
    }
    unsafe fn input(&mut self, e: Input, v: &mut View, w: i32, h: i32) -> bool {
        let scroll = |v: &mut View, y: f32| {
            let total = h as f32 / v.factor;
            let thumb = (total * total / (total + v.max_scroll)).max(35.);
            let frac =
                ((y / v.factor - 3. - thumb / 2.) / (total - thumb - 6.).max(1.)).clamp(0., 1.);
            v.wheel(frac * v.max_scroll - v.scroll)
        };
        match e {
            Input::Close => return false,
            Input::Refresh => v.dirty = true,
            Input::Leave => v.mouse = None,
            Input::Move(x, y) => {
                v.mouse = Some((x, y));
                if self.drag {
                    scroll(v, y)
                }
                let cursor = if x >= w as f32 - 12. * v.factor && v.max_scroll > 0.5 {
                    32649
                } else {
                    match v.hover().map(|h| h.action) {
                        Some(Action::Plot) => 32515,
                        Some(Action::Nothing) | None => 32512,
                        _ => 32649,
                    }
                };
                if CURSOR.replace(cursor) != cursor {
                    SetCursor(LoadCursorW(nil(), cursor));
                }
            }
            Input::Wheel(by) => v.wheel(by),
            Input::Restore => {
                if IsIconic(self.hwnd) != 0 {
                    ShowWindow(self.hwnd, 9);
                }
                SetForegroundWindow(self.hwnd);
            }
            Input::Cancel => {
                self.drag = false;
                v.drag_tile = None;
            }
            Input::Up(x, y) => {
                if v.drag_tile.is_some() {
                    v.mouse = Some((x, y));
                    v.drop_tile();
                    ReleaseCapture();
                }

                if self.drag {
                    self.drag = false;
                    ReleaseCapture();
                }
            }
            Input::Click(x, y) => {
                v.mouse = Some((x, y));
                if x >= w as f32 - 12. * v.factor && v.max_scroll > 0.5 {
                    self.drag = true;
                    SetCapture(self.hwnd);
                    scroll(v, y)
                } else if let Some(hit) = v.hover() {
                    let a = hit.action;
                    if matches!(a, Action::Tile(_)) {
                        SetCapture(self.hwnd);
                    } else {
                        v.mouse = None
                    }
                    self.perform(v, a)
                }
            }
            Input::Key(k, ctrl) => {
                if v.drag_tile.take().is_some() {
                    ReleaseCapture();
                }
                if let Some(a) = hotkey(k, ctrl, v) {
                    self.perform(v, a)
                } else {
                    match k {
                        0x21 => v.wheel(-0.75 * h as f32 / v.factor),
                        0x22 => v.wheel(0.75 * h as f32 / v.factor),
                        0x26 => v.wheel(-40.),
                        0x28 => v.wheel(40.),
                        0x24 => v.wheel(-v.max_scroll),
                        0x23 => v.wheel(v.max_scroll),
                        _ => {}
                    }
                }
            }
        }
        true
    }
}
unsafe fn run(silent: bool) -> Result<(), &'static str> {
    let api = Api::init().ok_or("Windows-Grafik konnte nicht geladen werden.")?;
    let mut window = Window::open().ok_or("Fenster konnte nicht angelegt werden.")?;
    let hwnd = window.hwnd;
    let mut v = View::new(hardware::cpu_name());
    if !silent {
        v.load_saved(false);
        v.data.book.open();
    }
    crate::ryzen::ENABLED.store(v.ryzen, std::sync::atomic::Ordering::Release);
    v.dpi = (GetDpiForWindow(hwnd) as f32 / 96.).clamp(1., 2.);
    #[cfg(test)]
    if silent {
        let mut before = Rect::default();
        GetWindowRect(hwnd, &mut before);
        window.perform(&mut v, Action::Mini);
        assert!(v.mini);
        window.perform(&mut v, Action::Mini);
        assert!(!v.mini);
        let mut after = Rect::default();
        GetWindowRect(hwnd, &mut after);
        assert_eq!(
            (after.r - after.x, after.b - after.y),
            (before.r - before.x, before.b - before.y)
        );
    }
    let endurance = silent && std::env::args_os().any(|a| a == "--dauerlauf");
    let zero = Instant::now();
    let workers = Workers::start(zero);
    if !silent {
        ShowWindow(hwnd, 5);
    }
    let mut surface: Option<Canvas> = None;
    let mut next = Instant::now();
    let mut frames = 0u32;
    let mut tray = tray::Tray::new(hwnd);
    let mut checks = [false; 8];
    let mut plots = 0;
    let timer = FrameTimer::new();
    #[cfg(test)]
    let mut stamps = Vec::<f64>::new();
    loop {
        let mut msg: Msg = zeroed();
        while PeekMessageW(&mut msg, nil(), 0, 0, 1) != 0 {
            if msg.id == 18 {
                return Ok(());
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let mut r = Rect::default();
        GetClientRect(hwnd, &mut r);
        let mut change = false;
        for e in events() {
            if !window.input(e, &mut v, r.r, r.b) {
                return Ok(());
            }
            change = true
        }
        let now = zero.elapsed().as_secs_f64();
        let old = v.data.revision;
        crate::ryzen::ENABLED.store(v.ryzen, std::sync::atomic::Ordering::Release);
        v.background(now);
        workers.poll(&mut v.data, now);
        if !silent {
            tray.poll(&v, now)
        }
        v.tick_jobs();
        let visible = IsIconic(hwnd) == 0 && r.r > 0 && r.b > 0;
        if visible || v.opts.games || v.data.lab.running_ai() {
            v.tasks(&workers.procs)
        } else {
            workers
                .procs
                .store(false, std::sync::atomic::Ordering::Relaxed)
        }
        let animated = (v.page == 0 || v.mini) && visible;
        let wait = if visible {
            if surface.as_ref().is_none_or(|s| s.w != r.r || s.h != r.b) {
                surface = Some(
                    Canvas::new(&api, r.r, r.b)
                        .ok_or("Fenster ist zu groß für den Grafikpuffer.")?,
                );
                v.dirty = true;
            }
            let time = clock();
            if time != v.clock {
                v.clock = time;
                change = true;
                v.dirty = true
            }
            if silent {
                let page = if endurance {
                    [6, 4, 5, 1, 7, 2, 3, 0, 0, 0][(now as usize / 3) % 10]
                } else {
                    match now {
                        t if t < 0.24 => 6,
                        t if t < 0.48 => 4,
                        t if t < 0.72 => 5,
                        t if t < 1.0 => 1,
                        t if t < 1.33 => 7,
                        t if t < 3.75 => 2,
                        t if t < 4.12 => 3,
                        _ => 0,
                    }
                };
                if page != v.page {
                    v.apply(Action::Page(page))
                }
            }
            if !animated && old != v.data.revision {
                v.dirty = true
            }
            if v.dirty || (!animated && change) || Instant::now() >= next {
                let s = surface.as_mut().unwrap();
                v.render(s, now);
                let dc = GetDC(hwnd);
                if !dc.is_null() {
                    s.show(dc);
                    ReleaseDC(hwnd, dc);
                }
                frames += 1;
                checks[v.page] = true;
                if v.page == 0 && v.data.pc.cpu.is_some() {
                    plots += 1;
                    #[cfg(test)]
                    if now > 4.42 {
                        stamps.push(now);
                    }
                }
                let step = if animated {
                    Duration::from_nanos(16_666_667)
                } else {
                    Duration::from_millis(220)
                };
                if Instant::now() >= next {
                    next += step;
                    if next < Instant::now() {
                        next = Instant::now() + step;
                    }
                }
            }
            next.saturating_duration_since(Instant::now())
        } else {
            Duration::from_millis(220)
        };
        if silent && now > if endurance { 300.0 } else { 5.52 } {
            #[cfg(test)]
            {
                println!(
                    "CPU-Temperatur {:?}, CPU-Watt {:?}, Quelle {:?}, GPU-Watt {:?}",
                    v.data.extra.temp, v.data.extra.power, v.data.extra.source, v.data.gpu.watt
                );
                let mut ms: Vec<f64> = stamps.windows(2).map(|a| (a[1] - a[0]) * 1000.).collect();
                ms.sort_by(|a, b| a.total_cmp(b));
                if ms.len() > 5 {
                    println!("Verdecktes Fenster, Hauptansicht, {} Bilder in {:.3} s, Abstand Median {:.2} ms, p95 {:.2} ms",stamps.len(),stamps.last().unwrap()-stamps[0],ms[ms.len()/2],ms[ms.len()*95/100]);
                }
                println!(
                    "Live: {} Threads, {} Laufwerke, {} GPU-Lüfter, Top CPU/RAM {}/{}",
                    v.data.cores.len(),
                    v.data.drives.len(),
                    v.data.gpu.fans.len(),
                    v.data.top.cpu.len(),
                    v.data.top.ram.len()
                );
            }
            let ok = (!endurance
                || (frames >= 1800
                    && plots >= 1200
                    && v.data.tracks[0].points.len() > 400
                    && v.data.times[2].is_some()))
                && checks.iter().all(|v| *v)
                && plots > 4
                && frames > 10
                && v.data.tracks[0].points.len() > 2
                && v.data.pc.cpu.is_some()
                && v.data.pc.ram.is_some()
                && v.data.times[3].is_some();
            return if ok {
                Ok(())
            } else {
                Err("Selbsttest fehlgeschlagen.")
            };
        }
        timer.wait(wait, animated);
    }
}
fn main() {
    let silent = std::env::args_os().any(|a| a == "--selbsttest");
    unsafe {
        SetDefaultDllDirectories(0x800);
        SetProcessDPIAware();
        if let Err(e) = run(silent) {
            if !silent {
                MessageBoxW(nil(), wide(e).as_ptr(), wide(TITLE).as_ptr(), 16);
            }
            std::process::exit(1)
        }
    }
}

#[repr(C)]
struct OpenFile {
    size: u32,
    owner: Ptr,
    inst: Ptr,
    filter: *const u16,
    custom: Ptr,
    ncustom: u32,
    idx: u32,
    file: *mut u16,
    nfile: u32,
    filename: Ptr,
    nfilename: u32,
    initial: Ptr,
    title: *const u16,
    flags: u32,
    offset: u16,
    ext: u16,
    def: Ptr,
    data: isize,
    hook: Ptr,
    template: Ptr,
    reserved: Ptr,
    unused: u32,
    extra: u32,
}
#[link(name = "comdlg32")]
extern "system" {
    fn GetOpenFileNameW(p: &mut OpenFile) -> i32;
}
unsafe fn choose_csv(w: Ptr) -> Option<std::path::PathBuf> {
    choose_file(
        w,
        "PresentMon-Aufzeichnung (*.csv)\0*.csv\0",
        "Bildzeiten aus einer lokalen CSV-Datei auswerten",
    )
}
unsafe fn choose_file(w: Ptr, filter: &str, title: &str) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let filter = wide(filter);
    let title = wide(title);
    let mut file = vec![0u16; 32768];
    let mut o: OpenFile = zeroed();
    o.size = size_of::<OpenFile>() as u32;
    o.owner = w;
    o.filter = filter.as_ptr();
    o.title = title.as_ptr();
    o.idx = 1;
    o.file = file.as_mut_ptr();
    o.nfile = file.len() as u32;
    o.flags = 0x80000 | 0x1000 | 0x800 | 8 | 4 | 0x02000000;
    if GetOpenFileNameW(&mut o) == 0 {
        return None;
    }
    let end = file.iter().position(|v| *v == 0)?;
    Some(std::ffi::OsString::from_wide(&file[..end]).into())
}
