// SPDX-License-Identifier: GPL-3.0-only
// SaarOSS System Monitor 1.6.0-RC1 · Linux Mint x64 · GTK 3
mod analysis;
mod canvas;
mod hardware;
mod journal;
mod kuehlung;
mod model;
#[cfg(test)]
mod regression151;
mod report;
mod settings;
#[cfg(test)]
mod tests;
mod view;
use crate::{
    canvas::Canvas,
    hardware::{Ptr, Workers},
    model::*,
    view::{Action, View},
};
use std::{
    cell::RefCell,
    ffi::{CStr, CString},
    ptr::null_mut as nil,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};
include!("keys.rs");
extern "C" {
    fn gtk_status_icon_new_from_icon_name(name: *const u8) -> Ptr;
    fn gtk_status_icon_set_visible(icon: Ptr, on: i32);
    fn gtk_status_icon_set_tooltip_text(icon: Ptr, msg: *const u8);
    fn gtk_window_present(w: Ptr);
    fn g_object_unref(o: Ptr);
    fn g_get_user_special_dir(i: i32) -> *const i8;
    fn gtk_init_check(argc: Ptr, argv: Ptr) -> i32;
    fn gtk_window_new(ty: i32) -> Ptr;
    fn gtk_window_set_title(w: Ptr, s: *const u8);
    fn gtk_window_set_default_size(w: Ptr, width: i32, height: i32);
    fn gtk_window_resize(w: Ptr, width: i32, height: i32);
    fn gtk_window_set_transient_for(w: Ptr, parent: Ptr);
    fn gtk_window_set_keep_above(w: Ptr, on: i32);
    fn gtk_window_is_maximized(w: Ptr) -> i32;
    fn gtk_window_unmaximize(w: Ptr);
    fn gtk_window_maximize(w: Ptr);
    fn gtk_window_get_position(w: Ptr, x: *mut i32, y: *mut i32);
    fn gtk_window_move(w: Ptr, x: i32, y: i32);
    fn gtk_window_set_icon_name(w: Ptr, s: *const u8);
    fn gtk_drawing_area_new() -> Ptr;
    fn gtk_container_add(w: Ptr, child: Ptr);
    fn gtk_widget_set_size_request(w: Ptr, width: i32, height: i32);
    fn gtk_widget_get_allocated_width(w: Ptr) -> i32;
    fn gtk_widget_get_allocated_height(w: Ptr) -> i32;
    fn gtk_widget_add_events(w: Ptr, flags: i32);
    fn gtk_widget_realize(w: Ptr);
    fn gtk_widget_show_all(w: Ptr);
    fn gtk_widget_destroy(w: Ptr);
    fn gtk_widget_queue_draw(w: Ptr);
    fn gtk_events_pending() -> i32;
    fn gtk_main_iteration_do(block: i32) -> i32;
    fn gtk_widget_get_window(w: Ptr) -> Ptr;
    fn gdk_window_get_state(w: Ptr) -> u32;
    fn g_signal_connect_data(
        w: Ptr,
        s: *const u8,
        f: Ptr,
        data: Ptr,
        destroy: Ptr,
        flags: u32,
    ) -> std::os::raw::c_ulong;
    fn gdk_event_get_coords(e: Ptr, x: *mut f64, y: *mut f64) -> i32;
    fn gdk_event_get_button(e: Ptr, button: *mut u32) -> i32;
    fn gdk_event_get_scroll_direction(e: Ptr, direction: *mut i32) -> i32;
    fn gdk_event_get_scroll_deltas(e: Ptr, dx: *mut f64, dy: *mut f64) -> i32;
    fn gdk_event_get_keyval(e: Ptr, key: *mut u32) -> i32;
    fn gdk_event_get_state(e: Ptr, state: *mut u32) -> i32;
    fn gtk_dialog_new() -> Ptr;
    fn gtk_dialog_add_button(d: Ptr, text: *const u8, id: i32) -> Ptr;
    fn gtk_dialog_run(d: Ptr) -> i32;
    fn gtk_dialog_get_content_area(d: Ptr) -> Ptr;
    fn gtk_combo_box_text_new() -> Ptr;
    fn gtk_combo_box_text_append_text(w: Ptr, s: *const u8);
    fn gtk_combo_box_set_active(w: Ptr, i: i32);
    fn gtk_combo_box_get_active(w: Ptr) -> i32;
    fn gtk_file_chooser_dialog_new(
        title: *const u8,
        parent: Ptr,
        action: i32,
        first: *const u8,
        ...
    ) -> Ptr;
    fn gtk_file_chooser_set_local_only(d: Ptr, on: i32);
    fn gtk_file_chooser_get_filename(d: Ptr) -> *mut u8;
    fn g_free(p: Ptr);
    fn g_date_time_new_now_local() -> Ptr;
    fn g_date_time_format(d: Ptr, fmt: *const u8) -> *mut u8;
    fn g_date_time_unref(d: Ptr);
}
fn documents() -> Option<std::path::PathBuf> {
    unsafe {
        let dir = g_get_user_special_dir(1);
        if !dir.is_null() {
            if let Ok(s) = CStr::from_ptr(dir).to_str() {
                if std::path::Path::new(s).is_dir() {
                    return Some(s.into());
                }
            }
        }
    }
    std::env::var_os("HOME").map(Into::into)
}
unsafe extern "C" fn restore(_: Ptr, w: Ptr) {
    gtk_window_present(w)
}
enum Input {
    Move(f32, f32),
    Click(f32, f32),
    Up(f32, f32),
    Wheel(f32),
    Key(usize, bool),
    Leave,
    Close,
}
thread_local! {
 static SURFACE:RefCell<Option<Canvas>>=RefCell::new(None);
 static INPUT:RefCell<Vec<Input>>=RefCell::new(vec![]);
}
fn push(e: Input) {
    INPUT.with(|q| q.borrow_mut().push(e))
}
unsafe extern "C" fn draw(_: Ptr, cr: Ptr, _: Ptr) -> i32 {
    SURFACE.with(|c| {
        if let Some(s) = c.borrow().as_ref() {
            s.show(cr)
        }
    });
    1
}
unsafe extern "C" fn event(_: Ptr, e: Ptr, which: Ptr) -> i32 {
    let (mut x, mut y) = (0., 0.);
    match which as usize {
        1 => push(Input::Close),
        2 | 3 => {
            gdk_event_get_coords(e, &mut x, &mut y);
            if which as usize == 2 {
                push(Input::Move(x as f32, y as f32))
            } else {
                let mut b = 0;
                gdk_event_get_button(e, &mut b);
                if b == 1 {
                    push(Input::Click(x as f32, y as f32))
                }
            }
        }
        4 => push(Input::Leave),
        5 => {
            let mut d = 0;
            if gdk_event_get_scroll_deltas(e, &mut x, &mut y) != 0 {
                push(Input::Wheel((y * 40.) as f32))
            } else if gdk_event_get_scroll_direction(e, &mut d) != 0 {
                push(Input::Wheel(if d == 0 { -48. } else { 48. }))
            }
        }
        6 => {
            let (mut state, mut key) = (0, 0);
            gdk_event_get_keyval(e, &mut key);
            gdk_event_get_state(e, &mut state);
            let code = match key {
                0xff1b => 27,
                0xff55 => 33,
                0xff56 => 34,
                0xff50 => 36,
                0xff57 => 35,
                0xff52 => 38,
                0xff54 => 40,
                44 => 188,
                97..=122 => key - 32,
                _ => key,
            };
            push(Input::Key(code as usize, state & 4 != 0))
        }
        _ => {
            gdk_event_get_coords(e, &mut x, &mut y);
            push(Input::Up(x as f32, y as f32))
        }
    }
    1
}
unsafe fn text_free(p: *mut u8) -> String {
    if p.is_null() {
        return String::new();
    }
    let s = CStr::from_ptr(p.cast()).to_string_lossy().to_string();
    g_free(p.cast());
    s
}
fn date() -> String {
    unsafe {
        let dt = g_date_time_new_now_local();
        if dt.is_null() {
            return String::new();
        }
        let s = text_free(g_date_time_format(dt, b"%Y-%m-%d\0".as_ptr()));
        g_date_time_unref(dt);
        s
    }
}
unsafe fn clock() -> String {
    let dt = g_date_time_new_now_local();
    if dt.is_null() {
        return String::new();
    }
    let s = text_free(g_date_time_format(dt, b"%H:%M:%S\0".as_ptr()));
    g_date_time_unref(dt);
    s
}
unsafe fn dialog(w: Ptr, items: Option<Vec<(String, bool)>>, v: &mut View, act: Action) {
    let (d, combo) = if let Some(list) = items {
        let d = gtk_dialog_new();
        gtk_window_set_transient_for(d, w);
        gtk_window_set_title(
            d,
            if matches!(act, Action::Pick(_)) {
                b"Messwert\0".as_ptr()
            } else if act == Action::Span {
                b"Zeitraum\0".as_ptr()
            } else {
                b"Netzwerkadapter\0".as_ptr()
            },
        );
        let combo = gtk_combo_box_text_new();
        gtk_widget_set_size_request(combo, 330, 43);
        gtk_container_add(gtk_dialog_get_content_area(d), combo);
        for (i, (name, selected)) in list.into_iter().enumerate() {
            let s = CString::new(name).unwrap_or_default();
            gtk_combo_box_text_append_text(combo, s.as_ptr().cast());
            if selected {
                gtk_combo_box_set_active(combo, i as i32)
            }
        }
        (d, combo)
    } else {
        let d = gtk_file_chooser_dialog_new(b"PresentMon-CSV\0".as_ptr(), w, 0, std::ptr::null());
        gtk_file_chooser_set_local_only(d, 1);
        (d, nil())
    };
    gtk_dialog_add_button(d, b"Abbrechen\0".as_ptr(), -6);
    gtk_dialog_add_button(d, "Auswählen\0".as_ptr(), -5);
    gtk_widget_show_all(d);
    if gtk_dialog_run(d) == -5 {
        if combo.is_null() {
            let s = text_free(gtk_file_chooser_get_filename(d));
            if !s.is_empty() {
                v.import_file(s.into())
            }
        } else {
            let pos = gtk_combo_box_get_active(combo);
            if pos >= 0 {
                let i = pos as usize;
                if act == Action::Span && i < SPANS.len() {
                    v.span = i
                } else if let Action::Pick(k) = act {
                    v.pick(k, i)
                } else if act == Action::Adapter {
                    v.data.set_adapter(if i == 0 {
                        None
                    } else {
                        v.data.pc.net.get(i - 1).map(|p| p.id)
                    })
                }
            }
        }
    }
    gtk_widget_destroy(d);
    v.dirty = true;
    v.mouse = None;
}
fn selfcheck() -> bool {
    let zero = Instant::now();
    let workers = Workers::start(zero);
    let mut v = View::new(hardware::cpu_name());
    let Some(mut c) = Canvas::new(1150, 838) else {
        return false;
    };
    for i in 0..32 {
        std::thread::sleep(Duration::from_millis(100));
        let t = zero.elapsed().as_secs_f64();
        workers.poll(&mut v.data, t);
        if i % 4 == 0 {
            v.apply(Action::Page(i / 4 % 7));
            v.render(&mut c, t)
        }
    }
    v.data.pc.cpu.is_some() && v.data.pc.ram.is_some() && v.data.tracks[0].points.len() > 2
}
unsafe fn run() {
    if gtk_init_check(nil(), nil()) == 0 {
        eprintln!("Keine grafische Sitzung gefunden.");
        std::process::exit(1)
    }
    let w = gtk_window_new(0);
    let area = gtk_drawing_area_new();
    gtk_window_set_title(w, b"SaarOSS System Monitor 1.6.0-RC1\0".as_ptr());
    gtk_window_set_icon_name(w, b"utilities-system-monitor\0".as_ptr());
    gtk_window_set_default_size(w, 1150, 838);
    gtk_widget_set_size_request(area, 724, 430);
    gtk_container_add(w, area);
    gtk_widget_add_events(
        area,
        (1 << 2) | (1 << 8) | (1 << 9) | (1 << 13) | (1 << 21) | (1 << 23),
    );
    for (i, (widget, name)) in [
        (w, "delete-event"),
        (area, "motion-notify-event"),
        (area, "button-press-event"),
        (area, "leave-notify-event"),
        (area, "scroll-event"),
        (w, "key-press-event"),
        (area, "button-release-event"),
    ]
    .into_iter()
    .enumerate()
    {
        let s = CString::new(name).unwrap();
        g_signal_connect_data(
            widget,
            s.as_ptr().cast(),
            event as *const () as Ptr,
            (i + 1) as Ptr,
            nil(),
            0,
        );
    }
    g_signal_connect_data(
        area,
        b"draw\0".as_ptr(),
        draw as *const () as Ptr,
        nil(),
        nil(),
        0,
    );
    gtk_widget_realize(w);
    if std::env::args_os().any(|a| a == "--fenstertest") {
        let ok = !gtk_widget_get_window(w).is_null() && !clock().is_empty();
        gtk_widget_destroy(w);
        if !ok {
            std::process::exit(1)
        }
        return;
    }
    gtk_widget_show_all(w);
    let mut v = View::new(hardware::cpu_name());
    let mut tray: Ptr = nil();
    let mut next_tip = 0.;
    let mut alerts = journal::Alerts::default();
    v.load_saved(false);
    v.data.book.open();
    let zero = Instant::now();
    let workers = Workers::start(zero);
    let mut saved = (1150, 838, 0, 0, false);
    let mut next = Instant::now();
    let mut drag = false;
    'app: loop {
        for _ in 0..80 {
            if gtk_events_pending() == 0 {
                break;
            }
            gtk_main_iteration_do(0);
        }
        let width = gtk_widget_get_allocated_width(area);
        let height = gtk_widget_get_allocated_height(area);
        let events = INPUT.with(|q| std::mem::take(&mut *q.borrow_mut()));
        let changed = !events.is_empty();
        for e in events {
            let mut action = None;
            let mut move_scroll = None;
            match e {
                Input::Close => break 'app,
                Input::Leave => v.mouse = None,
                Input::Up(x, y) => {
                    drag = false;
                    v.mouse = Some((x, y));
                    v.drop_tile()
                }
                Input::Wheel(n) => v.wheel(n),
                Input::Move(x, y) => {
                    v.mouse = Some((x, y));
                    if drag {
                        move_scroll = Some(y)
                    }
                }
                Input::Click(x, y) => {
                    v.mouse = Some((x, y));
                    if x >= width as f32 - 12. * v.factor && v.max_scroll > 0.5 {
                        drag = true;
                        move_scroll = Some(y)
                    } else {
                        action = v.hover().map(|h| h.action)
                    }
                }
                Input::Key(k, ctrl) => {
                    action = hotkey(k, ctrl, &v);
                    if action.is_none() {
                        match k {
                            33 => v.wheel(-0.75 * height as f32 / v.factor),
                            34 => v.wheel(0.75 * height as f32 / v.factor),
                            36 => v.wheel(-v.max_scroll),
                            35 => v.wheel(v.max_scroll),
                            38 => v.wheel(-40.),
                            40 => v.wheel(40.),
                            _ => {}
                        }
                    }
                }
            }
            if let Some(y) = move_scroll {
                let h = height as f32 / v.factor;
                let bar = (h * h / (h + v.max_scroll)).max(35.);
                v.wheel((y / v.factor - bar / 2.) / (h - bar).max(1.) * v.max_scroll - v.scroll)
            }
            if let Some(a) = action {
                if !matches!(a, Action::Tile(_)) {
                    v.mouse = None
                }
                match a {
                    Action::Mini => {
                        v.apply(a);
                        if v.mini {
                            let (mut x, mut y) = (0, 0);
                            gtk_window_get_position(w, &mut x, &mut y);
                            saved = (width, height, x, y, gtk_window_is_maximized(w) != 0);
                            gtk_window_unmaximize(w);
                            gtk_widget_set_size_request(area, 335, 240);
                            gtk_window_resize(w, 390, 280);
                            gtk_window_set_keep_above(w, 1)
                        } else {
                            gtk_window_set_keep_above(w, 0);
                            gtk_widget_set_size_request(area, 724, 430);
                            gtk_window_resize(w, saved.0, saved.1);
                            gtk_window_move(w, saved.2, saved.3);
                            if saved.4 {
                                gtk_window_maximize(w)
                            }
                        }
                    }
                    Action::Span => dialog(
                        w,
                        Some(
                            SPANS
                                .iter()
                                .enumerate()
                                .map(|(i, s)| (span_title(*s), v.span == i))
                                .collect(),
                        ),
                        &mut v,
                        a,
                    ),
                    Action::Pick(k) => dialog(w, Some(v.choices(k)), &mut v, a),
                    Action::Adapter => {
                        let mut names = vec![("Alle Adapter".to_owned(), v.data.adapter.is_none())];
                        for n in &v.data.pc.net {
                            names.push((n.name.clone(), v.data.adapter == Some(n.id)))
                        }
                        dialog(w, Some(names), &mut v, a)
                    }
                    Action::Import => dialog(w, None, &mut v, a),
                    _ => v.apply(a),
                }
            }
        }
        let now = zero.elapsed().as_secs_f64();
        let old = v.data.revision;
        v.background(now);
        workers.poll(&mut v.data, now);
        v.tick_jobs();
        if v.opts.tray && now >= next_tip {
            if tray.is_null() {
                tray = gtk_status_icon_new_from_icon_name(b"utilities-system-monitor\0".as_ptr());
                if !tray.is_null() {
                    g_signal_connect_data(
                        tray,
                        b"activate\0".as_ptr(),
                        restore as *const () as Ptr,
                        w,
                        nil(),
                        0,
                    );
                }
            }
            if !tray.is_null() {
                let tip = CString::new(journal::tooltip(&v.data)).unwrap_or_default();
                gtk_status_icon_set_tooltip_text(tray, tip.as_ptr().cast());
                gtk_status_icon_set_visible(tray, 1)
            }
            next_tip = now + 1.
        } else if !v.opts.tray && !tray.is_null() {
            gtk_status_icon_set_visible(tray, 0);
            g_object_unref(tray);
            tray = nil();
            next_tip = 0.
        }
        if let Some(msg) = alerts.check(now, &v.data, v.opts.notify) {
            let _ = std::thread::Builder::new().spawn(move || {
                let _ = std::process::Command::new("/usr/bin/notify-send")
                    .args([
                        "--app-name=SaarOSS System Monitor",
                        "SaarOSS · Grenzwert erreicht",
                        &msg,
                    ])
                    .status();
            });
        }

        let widget = gtk_widget_get_window(w);
        let visible =
            !widget.is_null() && gdk_window_get_state(widget) & 2 == 0 && width > 0 && height > 0;
        if visible || v.opts.games || v.data.lab.running_ai() {
            v.tasks(&workers.procs)
        } else {
            workers.procs.store(false, Ordering::Relaxed)
        }
        let animated = v.page == 0 || v.mini;
        if !animated && old != v.data.revision {
            v.dirty = true
        }
        if visible && (v.dirty || changed && !animated || Instant::now() >= next) {
            let s = clock();
            if s != v.clock {
                v.clock = s;
                v.dirty = true
            }
            SURFACE.with(|surface| {
                let mut c = surface.borrow_mut();
                if c.as_ref().map_or(true, |a| a.w != width || a.h != height) {
                    *c = Canvas::new(width, height);
                    v.dirty = true
                }
                if let Some(a) = c.as_mut() {
                    v.render(a, now)
                }
            });
            gtk_widget_queue_draw(area);
            let step = if animated {
                Duration::from_nanos(16666667)
            } else {
                Duration::from_millis(170)
            };
            next += step;
            if next < Instant::now() || next > Instant::now() + step {
                next = Instant::now() + step
            }
        }
        std::thread::sleep(if !visible {
            Duration::from_millis(85)
        } else {
            next.saturating_duration_since(Instant::now())
                .min(Duration::from_millis(if animated { 6 } else { 16 }))
        })
    }
    if !tray.is_null() {
        gtk_status_icon_set_visible(tray, 0);
        g_object_unref(tray);
    }
    gtk_widget_destroy(w);
}
fn main() {
    if std::env::args_os().any(|s| s == "--selbsttest") {
        if !selfcheck() {
            std::process::exit(1)
        }
    } else {
        unsafe { run() }
    }
}
#[cfg(test)]
#[test]
fn cairo_ansichten() {
    let mut c = Canvas::new(1150, 838).unwrap();
    let mut v = View::new("Testprozessor".into());
    v.clock = "12:34:56".into();
    for n in 0..60 {
        let t = n as f64 / 2.;
        v.data.update(
            t,
            Event::Pc(Pc {
                cpu: Some(50. + 15. * t.sin()),
                ram: Some((1073741824, 4294967296)),
                cores: vec![Some(55.); 16],
                ..Default::default()
            }),
        )
    }
    v.data.update(
        29.9,
        Event::Sensors(Sensors {
            temp: Some(59.),
            cooling: kuehlung::Cooling {
                corsair: true,
                liquid: Some(32.),
                pump: Some(2220.),
                fans: [Some(811.), Some(822.)],
                ..Default::default()
            },
            ..Default::default()
        }),
    );
    assert_eq!(v.data.rows()[2].len(), 5);
    for i in 0..9 {
        if i == 8 {
            v.apply(Action::Page(6))
        } else if i < 6 {
            v.apply(Action::Page(i))
        } else {
            v.apply(Action::Mode(i - 5))
        }
        v.render(&mut c, 30.);
        v.render(&mut c, 30.1);
        if std::env::var_os("MONITOR_BILDER").is_some() {
            c.png(&format!("mint-{i}.png"))
        }
        assert!(!v.hits.is_empty());
    }
}
