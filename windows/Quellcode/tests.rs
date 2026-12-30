// SPDX-License-Identifier: GPL-3.0-only
use super::*;
use model::*;
#[test]
fn zaehler_und_luecken() {
    assert_eq!(delta(Some(100), 300, 2.), Some(100.));
    assert_eq!(delta(Some(100), 99, 2.), None);
    assert_eq!(delta(None, 500, 0.), None);
    assert_eq!(delta(Some(100), 500, 35.), None);
    assert_eq!(core_load((50, 60), (60, 110)), Some(80.));
    assert_eq!(core_load((60, 65), (0, 0)), None);
    assert_eq!(ratio(Some((24, 32))), Some(75.));
    assert_eq!(ratio(Some((0, 0))), None);
    assert_eq!(speed(Some(1048576.)), "1,0 MiB/s");
    assert_eq!(pct(None), "–");
    assert_eq!(pct(Some(0.)), "0 %");
    assert_eq!(scale_limit(21., true), 40.);
    assert_eq!(scale_limit(0., false), 100.);
}
#[test]
fn netz_ohne_spitzen() {
    let mut d = Data::new();
    d.update(
        1.,
        Event::Pc(Pc {
            net: vec![
                Adapter {
                    id: 1,
                    name: "WLAN".into(),
                    rx: Some(80.),
                    tx: Some(15.),
                },
                Adapter {
                    id: 2,
                    name: "LAN".into(),
                    rx: Some(40.),
                    tx: Some(90.),
                },
            ],
            ..Default::default()
        }),
    );
    assert_eq!((d.val(10), d.val(11)), (Some(120.), Some(105.)));
    d.set_adapter(Some(1));
    assert_eq!(d.val(10), Some(80.));
    assert!(d.tracks[10].points.is_empty());
    d.set_adapter(Some(3));
    assert_eq!(d.val(10), None);
    assert_eq!(d.net_name(), "Adapter offline");
    d.set_adapter(None);
    assert_eq!(d.val(10), Some(120.));
}
#[test]
fn warnschwelle_und_ausfall() {
    let mut d = Data::new();
    d.alerts[4].enabled = true;
    let gpu = || {
        Event::Gpu(Gpu {
            temp: Some(90.),
            ..Default::default()
        })
    };
    d.update(1., gpu());
    d.update(2., gpu());
    d.update(3.9, gpu());
    assert!(d.active().is_empty());
    d.update(4., gpu());
    assert_eq!(d.active(), vec![4]);
    d.update(
        4.5,
        Event::Gpu(Gpu {
            temp: Some(65.),
            ..Default::default()
        }),
    );
    assert_eq!(d.ranges[KEYS[4]].low, Some(65.));
    assert_eq!(d.ranges[KEYS[4]].high, Some(90.));
    assert!(d.active().is_empty());
    d.update(5., gpu());
    d.update(30., gpu());
    assert!(d.active().is_empty());
    d.expire(35.);
    assert_eq!(d.val(4), None);
    assert_eq!(d.ranges[KEYS[4]].high, Some(90.));
    assert!(d.active().is_empty());
}
#[test]
fn zeit_und_animation() {
    let mut tr = Track::default();
    tr.push(0., Some(0.));
    tr.push(0.5, Some(100.));
    assert_eq!(tr.value(0.5), Some(0.));
    assert!((tr.value(0.73).unwrap() - 50.).abs() < 0.01);
    assert_eq!(tr.value(1.), Some(100.));
    assert_eq!(tr.near(0.45), Some(100.));
    assert_eq!(tr.near(3.), None);
    for n in 2..20000 {
        tr.push(n as f64 / 2., Some(50.))
    }
    assert!((7200..=7210).contains(&tr.points.len()));
}
fn demo() -> View {
    let mut v = View::new("AMD Ryzen 9 5900X".into());
    v.clock = "12:34:56".into();
    for i in 0..=160 {
        let t = i as f64 * 0.5;
        let a =
            22. + (t * 0.47).sin() * 7. + (t * 1.1).cos() * 3. + if i % 17 < 2 { 14. } else { 0. };
        let b =
            42. + (t * 0.3).sin() * 13. + (t * 0.65).sin() * 6. + if i % 23 < 4 { 11. } else { 0. };
        v.data.update(
            t,
            Event::Pc(Pc {
                cpu: Some(a),
                cores: (0..24).map(|k| Some((a + k as f64 * 10.) % 98.)).collect(),
                mhz: Some(3701.),
                ram: Some((19 * 1073741824, 32 * 1073741824)),
                net: vec![Adapter {
                    id: 1,
                    name: "Ethernet".into(),
                    rx: Some(a * 35123.),
                    tx: Some(b * 1024.),
                }],
            }),
        );
        v.data.update(
            t,
            Event::Gpu(Gpu {
                name: "NVIDIA GeForce RTX 5070".into(),
                load: Some(b),
                temp: Some(32. + b / 3.),
                mem: Some((9 * 1073741824, 12 * 1073741824)),
                watt: Some(34. + b),
                core: Some(2505.),
                memory: Some(14201.),
                fans: vec![(Some(30.), Some(1300.)), (Some(31.), Some(1303.))],
                enc: Some(0.),
                dec: Some(1.),
            }),
        );
    }
    v.data.update(
        80.,
        Event::Drives(
            (0..5)
                .map(|i| Disk {
                    path: format!("{}:\\", (b'C' + i) as char),
                    space: Some(((21 + i as u64 * 17) * 10000000000, 1000000000000)),
                    read: Some(14570000.),
                    write: Some(391000.),
                })
                .collect(),
        ),
    );
    let list = (0..5)
        .map(|n| Proc {
            name: format!("Beispiel-{}.exe", n + 1),
            id: n + 20,
            born: 42,
            change: Some(1024. * 1024.),
            cpu: Some(25. - n as f64),
            ram: Some(1540000000.),
        })
        .collect::<Vec<_>>();
    v.data.top = Top {
        detected: None,
        all: list.clone(),
        cpu: list.clone(),
        ram: list,
    };
    v
}
#[test]
fn layout_und_tasten() {
    let api = Api::init().unwrap();
    let mut v = demo();
    v.data.book.tick(0., false);
    v.opts.price = 3225;
    for i in 0..8 {
        for sec in 0..600 {
            v.data.book.feed(i, sec as f64, v.data.val(i));
        }
    }
    if std::env::var_os("MONITOR_BILDER").is_some() {
        std::fs::write("bericht156.pdf", crate::report::bytes(&v, 80.)).unwrap();
    }

    for (w, h) in [
        (1150, 838),
        (724, 430),
        (960, 640),
        (1380, 900),
        (5100, 1290),
    ] {
        let mut c = Canvas::new(&api, w, h).unwrap();
        for p in 0..8 {
            v.apply(Action::Page(p));
            v.render(&mut c, 80.1);
            for hit in &v.hits {
                assert!(
                    hit.x >= 0. && hit.x + hit.w <= w as f32 / v.factor + 1.,
                    "{w} {hit:?}"
                );
            }
            assert!(v.hits.iter().any(|a| a.action == Action::Page(3)));
            if w == 724 && p == 0 {
                assert!(v.max_scroll > 0.);
                v.wheel(2500.);
                assert_eq!(v.scroll, v.max_scroll)
            }
            if w == 1150 && p == 0 {
                assert!(v.max_scroll < 1.);
            }
            if std::env::var_os("MONITOR_BILDER").is_some() && matches!(w, 1150 | 724 | 960) {
                c.bmp(&format!("neu-{w}-{p}.bmp"))
            }
        }
        for k in 0..3 {
            v.apply(Action::Palette(k));
            for _ in 0..2 {
                v.apply(Action::Theme);
                v.apply(Action::Page(0));
                v.render(&mut c, 80.);
            }
        }
    }
    assert_eq!(hotkey(0x4c, true, &v), Some(Action::Theme));
    assert_eq!(hotkey(0x4d, true, &v), Some(Action::Mini));
    v.apply(Action::Mini);
    let mut c = Canvas::new(&api, 390, 280).unwrap();
    v.render(&mut c, 80.);
    if std::env::var_os("MONITOR_BILDER").is_some() {
        c.bmp("mini151.bmp")
    }
    assert!(v.hits.iter().any(|h| h.action == Action::Mini));
    assert_eq!(hotkey(27, false, &v), Some(Action::Mini));
    v.apply(Action::Mini);
    v.apply(Action::Toggle(4));
    assert!(v.data.alerts[4].enabled);
    for _ in 0..200 {
        v.apply(Action::Step(4, -1))
    }
    assert_eq!(v.data.alerts[4].limit, 1);
    v.apply(Action::Reset);
    assert_eq!(v.data.ranges["GPU-Temperatur"].low, v.data.val(4));
}
#[test]
fn renderzeit() {
    let api = Api::init().unwrap();
    let mut v = demo();
    let mut c = Canvas::new(&api, 1150, 838).unwrap();
    let mut times = vec![];
    for i in 0..120 {
        let start = Instant::now();
        v.render(&mut c, 79. + i as f64 / 60.);
        c.flush();
        times.push(start.elapsed().as_micros())
    }
    times.sort();
    println!(
        "1150x838, 120 Bilder, nur Zeichnen inkl. Puffer, Median {} us, p95 {} us",
        times[60], times[114]
    );
    let mut points = Track::default();
    for n in 0..=7200 {
        points.push(n as f64 / 2., Some((n % 75) as f64))
    }
    v.data.tracks[0] = points.clone();
    v.data.tracks[1] = points;
    for i in 0..5 {
        v.span = i;
        v.dirty = true;
        v.render(&mut c, 3600.);
        c.flush()
    }
}
#[test]
fn ohne_sensoren() {
    let mut v = View::new("Unbekannt".into());
    let api = Api::init().unwrap();
    let mut c = Canvas::new(&api, 850, 590).unwrap();
    for i in 0..4 {
        v.apply(Action::Page(i));
        v.render(&mut c, 5.);
        assert!(!v.hits.is_empty())
    }
}

#[test]
fn fenster_und_live_messung() {
    unsafe {
        SetProcessDPIAware();
        run(true).unwrap()
    }
}
#[test]
fn auswahl_und_zeitraeume() {
    let mut v = demo();
    let api = Api::init().unwrap();
    let mut c = Canvas::new(&api, 1150, 838).unwrap();
    v.render(&mut c, 80.);
    for a in [
        Action::Palette(1),
        Action::Theme,
        Action::Auto(false),
        Action::Page(3),
        Action::Toggle(0),
        Action::Step(0, 1),
        Action::Page(0),
    ] {
        let hit = v.hits.iter().find(|h| h.action == a).unwrap();
        v.mouse = Some((
            (hit.x + hit.w / 2.) * v.factor,
            (hit.y + hit.h / 2.) * v.factor,
        ));
        assert_eq!(v.hover().unwrap().action, a);
        v.apply(a);
        v.render(&mut c, 80.);
    }
    assert_eq!((v.scheme, v.dark, v.auto, v.page), (1, false, false, 0));
    assert_eq!(v.data.alerts[0].limit, 91);
    assert!(v.data.alerts[0].enabled);
    for i in 0..5 {
        assert_eq!(v.span, i);
        v.apply(Action::Span);
        v.render(&mut c, 80.)
    }
    assert_eq!(v.span, 0);
    let plot = v.hits.iter().find(|h| h.action == Action::Plot).unwrap();
    v.mouse = Some((plot.x + 15., plot.y + 25.));
    assert_eq!(v.hover().unwrap().action, Action::Plot);
    v.render(&mut c, 80.03);
}

#[test]
fn engpaesse_lastwechsel_luecken() {
    let mut d = Data::new();
    for i in 0..=60 {
        let t = i as f64 / 2.;
        d.update(
            t,
            Event::Pc(Pc {
                cpu: Some(if t >= 24. { 75. } else { 12. }),
                cores: vec![Some(99.), Some(34.)],
                ram: Some((94, 100)),
                ..Default::default()
            }),
        );
    }
    let result = analysis::diagnose(&d, 30.);
    assert_eq!(result.len(), 3);
    assert!(result
        .iter()
        .any(|r| r.level == 1 && r.title.contains("63 Prozentpunkte")));
    assert!(result
        .iter()
        .any(|r| r.level == 2 && r.title.contains("Arbeitsspeicher")));
    assert!(result
        .iter()
        .any(|r| r.level == 2 && r.title.contains("Thread")));
    assert_eq!(analysis::diagnose(&d, 36.)[0].level, 0);
    d.update(30.5, Event::Pc(Pc::default()));
    assert_eq!(analysis::diagnose(&d, 30.5)[0].level, 0);
}
#[test]
fn gaming_csv() {
    let mut s = "Application,ProcessID,SwapChainAddress,MsBetweenPresents\n".to_string();
    for i in 0..100 {
        s += &format!("\"Spiel, Test\",4,foo,{}\n", if i == 0 { 20 } else { 10 })
    }
    s += "Overlay,5,bar,140\nOverlay,5,bar,NaN\n";
    let r = analysis::parse_frames(&s).unwrap();
    assert_eq!(r.n, 100);
    assert!(r.app.contains("Spiel, Test"));
    assert_eq!(r.low, Some(50.));
    assert!((r.mean - 10.1).abs() < 0.001);
    let r = analysis::parse_frames("FrameTime;ProcessID\n12,5;12\n0;12\n").unwrap();
    assert_eq!(r.fps, 80.);
    assert_eq!(r.low, None);
    assert!(analysis::parse_frames("Wrong\n123").is_err());
}
#[test]
fn sitzung_und_ki() {
    let mut d = Data::new();
    d.lab.runs[1].toggle(0.);
    d.lab.runs[0].toggle(0.);
    for s in 1..=4 {
        d.update(
            s as f64,
            Event::Gpu(Gpu {
                load: Some(10. * s as f64),
                ..Default::default()
            }),
        )
    }
    let app = Proc {
        id: 7,
        born: 1,
        ram: Some(1048576.),
        name: "LM Studio.exe".into(),
        ..Default::default()
    };
    let other = Proc {
        id: 6,
        born: 1,
        ram: Some(500000.),
        name: "Browser".into(),
        ..Default::default()
    };
    d.update(3., Event::Top(Top::ranked(vec![app.clone(), other])));
    assert_eq!(d.lab.lm_count, 1);
    assert_eq!(d.lab.lm_ram, Some(1048576.));
    d.lab.focus(7, 1);
    let mut next = app.clone();
    next.ram = Some(2097152.);
    d.update(5., Event::Top(Top::ranked(vec![next.clone()])));
    assert_eq!(d.top.all[0].change, Some(1048576.));
    next.born = 2;
    d.update(7., Event::Top(Top::ranked(vec![next])));
    assert_eq!(d.top.all[0].change, None);
    assert!(d.lab.focus_log.back().unwrap().2.is_none());
    d.lab.runs[0].toggle(8.);
    d.lab.runs[0].toggle(9.);
    assert_eq!(
        d.lab.runs[0].previous.as_ref().unwrap().values[1].mean(),
        Some(25.)
    );
    assert!(d.lab.running_ai());
}
#[test]
fn profil_sicher_laden() {
    let dir = std::env::temp_dir().join(format!(
        "SaarOSS-Test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("Testprofil.txt");
    let mut v = demo();
    v.span = 4;
    v.scheme = 2;
    v.mode = 2;
    v.data.alerts[5].enabled = true;
    v.data.alerts[5].limit = 82;
    let text = settings::encode(&v);
    assert!(!text.contains("Beispiel"));
    settings::save(&path, &text).unwrap();
    settings::defaults(&mut v);
    assert_ne!(settings::encode(&v), text);
    settings::load(&mut v, &path).unwrap();
    assert_eq!(settings::encode(&v), text);
    assert!(settings::decode(&mut v, &text.replace("1 82", "1 999")).is_none());
    assert_eq!(settings::encode(&v), text);
    settings::save(&path, &text).unwrap();
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
#[test]
fn analyse_ansichten() {
    let api = Api::init().unwrap();
    for (w, h) in [(724, 480), (1150, 838), (1420, 950)] {
        let mut v = demo();
        let mut c = Canvas::new(&api, w, h).unwrap();
        for mode in [1, 2, 3] {
            if mode == 3 {
                v.apply(Action::Page(2));
                v.apply(Action::Watch(21, 42))
            } else {
                v.apply(Action::Mode(mode));
                v.apply(Action::Run(mode - 1));
            }
            v.render(&mut c, 80.);
            if std::env::var_os("MONITOR_BILDER").is_some() {
                c.bmp(&format!("mehr-{w}-{mode}.bmp"))
            }
            for hit in &v.hits {
                assert!(
                    hit.x >= 0. && hit.x + hit.w <= w as f32 / v.factor + 1.,
                    "{w} {hit:?}"
                );
            }
        }
    }
}

#[test]
fn kacheln_verschieben() {
    let api = Api::init().unwrap();
    let mut v = demo();
    let mut c = Canvas::new(&api, 960, 640).unwrap();
    v.render(&mut c, 80.);
    v.apply(Action::Tile(0));
    v.mouse = Some((350., 133.));
    v.drop_tile();
    assert_eq!(v.opts.tiles, [1, 0, 2, 3]);
    v.apply(Action::Tile(1));
    v.mouse = None;
    v.drop_tile();
    assert_eq!(v.opts.tiles, [1, 0, 2, 3]);
    v.opts.tiles = [4, 5, 6, 7];
    v.dirty = true;
    v.render(&mut c, 80.1);
    if std::env::var_os("MONITOR_BILDER").is_some() {
        c.bmp("kacheln151.bmp")
    }
    v.apply(Action::Tile(0));
    v.mouse = Some((110., 140.));
    v.drop_tile();
    assert_eq!(v.page, 1);
    assert_eq!(hotkey(0x38, true, &v), Some(Action::Page(6)))
}

#[test]
fn option_und_rueckkehr() {
    let api = Api::init().unwrap();
    let mut v = demo();
    assert!(!v.ryzen);
    let mut c = Canvas::new(&api, 960, 640).unwrap();
    v.apply(Action::Page(1));
    v.render(&mut c, 80.1);
    v.apply(Action::Sources);
    v.render(&mut c, 80.2);
    assert_eq!(v.scroll, v.max_scroll);
    assert!(v.hits.iter().any(|h| h.action == Action::Ryzen));
    assert!(v.hits.iter().any(|h| h.action == Action::CheckSetup));
    v.apply(Action::Ryzen);
    assert!(v.ryzen);
    let saved = settings::encode(&v);
    settings::defaults(&mut v);
    assert!(!v.ryzen);
    settings::decode(&mut v, &saved).unwrap();
    assert!(v.ryzen);
    let old = saved
        .lines()
        .take(13)
        .collect::<Vec<_>>()
        .join("\n")
        .replace("SaarOSS-152", "SaarOSS-150");
    settings::decode(&mut v, &old).unwrap();
    assert!(!v.ryzen);
    v.apply(Action::Ryzen);
    v.data.extra.status = "PawnIO fehlt. Siehe Sensoren\\ANLEITUNG.txt im Programmordner.".into();
    v.render(&mut c, 80.3);
    if std::env::var_os("MONITOR_BILDER").is_some() {
        c.bmp("quellen156.bmp")
    }
}

#[test]
fn assistent_ohne_automatik() {
    use crate::setup::{Job, Part};
    let api = Api::init().unwrap();
    let mut v = demo();
    let mut c = Canvas::new(&api, 960, 720).unwrap();
    assert_eq!(hotkey(0x39, true, &v), Some(Action::Page(7)));
    v.apply(Action::Page(1));
    v.render(&mut c, 80.);
    assert!(v.hits.iter().any(|h| h.action == Action::Page(7)));
    v.apply(Action::Page(7));
    assert_eq!(hotkey(27, false, &v), Some(Action::Page(1)));
    assert!(!v.setup.busy() && !v.ryzen);
    v.setup.cpu = true;
    v.setup.driver = false;
    v.setup.installed = false;
    v.setup.previous = true;
    v.setup.module = false;
    v.setup.conflict = false;
    v.render(&mut c, 80.1);
    assert!(v
        .hits
        .iter()
        .any(|h| h.action == Action::Setup(Job::Local(Part::Module))));
    assert!(!v
        .hits
        .iter()
        .any(|h| matches!(h.action, Action::Ryzen | Action::Setup(Job::Commit(_)))));
    if std::env::var_os("MONITOR_BILDER").is_some() {
        c.bmp("wizard156.bmp")
    }
    v.setup.module = true;
    v.apply(Action::Theme);
    v.render(&mut c, 80.2);
    assert!(v
        .hits
        .iter()
        .any(|h| h.action == Action::Setup(Job::Fetch(Part::Driver))));
    v.setup.installed = true;
    v.dirty = true;
    v.render(&mut c, 80.25);
    assert!(!v.hits.iter().any(|h| matches!(
        h.action,
        Action::Setup(
            Job::Fetch(Part::Driver) | Job::Local(Part::Driver) | Job::Commit(Part::Driver)
        ) | Action::Ryzen
    )));
    v.setup.driver = true;
    v.dirty = true;
    v.render(&mut c, 80.3);
    assert!(v.hits.iter().any(|h| h.action == Action::Ryzen));
    assert!(!v.ryzen);
    if std::env::var_os("MONITOR_BILDER").is_some() {
        c.bmp("wizard156bereit.bmp")
    }
}

#[test]
fn sensordienst_ansicht() {
    let api = Api::init().unwrap();
    let mut v = demo();
    v.apply(Action::Page(7));
    v.setup.cpu = true;
    v.setup.installed = true;
    v.setup.driver = true;
    v.setup.module = true;
    v.setup.service = kanal::State::Missing;
    v.setup.managed = false;
    let mut c = Canvas::new(&api, 1130, 834).unwrap();
    v.ryzen = true;
    v.data.extra=Sensors{status:"Windows verweigert den Direktzugriff. Strg+9 öffnet die Einrichtung des optionalen Sensordienstes.".into(),..Default::default()};
    v.render(&mut c, 80.);
    assert_eq!(
        v.hits
            .iter()
            .any(|h| h.action == Action::Setup(setup::Job::Service(true))),
        dienst_setup::available()
    );
    if std::env::var_os("MONITOR_BILDER").is_some() {
        c.bmp("install155.bmp")
    }
    v.setup.service = kanal::State::Running(123);
    v.setup.managed = true;
    v.data.extra = Sensors {
        temp: Some(65.),
        power: Some(75.),
        temperature_source: "Sensordienst".into(),
        power_source: "Sensordienst".into(),
        ..Default::default()
    };
    v.dirty = true;
    v.render(&mut c, 81.);
    assert!(v
        .hits
        .iter()
        .any(|h| h.action == Action::Setup(setup::Job::Service(false))));
    if std::env::var_os("MONITOR_BILDER").is_some() {
        c.bmp("dienst155.bmp")
    }
}

#[test]
fn kuehlung_anzeige_und_ausfall() {
    let api = Api::init().unwrap();
    let mut v = demo();
    let mut c = Canvas::new(&api, 960, 760).unwrap();
    v.apply(Action::Page(1));
    let mut s = Sensors {
        temp: Some(59.5),
        cooling: kuehlung::Cooling {
            corsair: true,
            liquid: Some(32.),
            pump: Some(2250.),
            fans: [Some(912.), Some(1148.)],
            ..Default::default()
        },
        ..Default::default()
    };
    v.data.update(80., Event::Sensors(s.clone()));
    assert_eq!(v.data.rows()[2].len(), 5);
    assert_eq!(v.data.ranges["CPU − Kühlmittel"].low, Some(27.5));
    v.render(&mut c, 80.1);
    if std::env::var_os("MONITOR_BILDER").is_some() {
        c.bmp("kuehlung156.bmp")
    }
    s.temp = None;
    v.data.update(81., Event::Sensors(s.clone()));
    assert_eq!(v.data.rows()[2].len(), 4);
    s.cooling = kuehlung::Cooling {
        corsair: true,
        denied: true,
        ..Default::default()
    };
    v.data.update(82., Event::Sensors(s));
    assert!(v.data.rows()[2].is_empty());
    v.dirty = true;
    v.render(&mut c, 82.1);
    if std::env::var_os("MONITOR_BILDER").is_some() {
        c.bmp("zugriff156.bmp")
    }
    v.data.expire(91.);
    assert!(!v.data.extra.cooling.corsair);
    assert!(v.data.rows()[2].is_empty());
}

// RC1 · Zeitraffer mit 48 Stunden Messdaten und kontrollierten Ausfällen.
#[test]
fn verlauf_48_stunden() {
    let mut d = Data::new();
    for i in 0..345600u32 {
        let t = i as f64 / 2.;
        d.update(
            t,
            Event::Pc(Pc {
                cpu: Some((i % 101) as f64),
                ram: Some((2, 4)),
                ..Default::default()
            }),
        );
        if i % 4 == 0 {
            let mut s = Sensors {
                temp: Some(55.),
                power: Some(80.),
                ..Default::default()
            };
            if i % 1200 != 0 {
                s.cooling.liquid = Some(34.);
                s.cooling.pump = Some(2250.);
            }
            d.update(t, Event::Sensors(s));
        }
        if i % 7200 == 0 {
            assert!(d.tracks.iter().all(|tr| tr.points.len() <= 7400));
            assert!(d.ranges.len() < 40);
        }
    }
    assert_eq!(d.ranges["CPU − Kühlmittel"].low, Some(21.));
    assert_eq!(d.tracks[0].points.len(), 7207);
    d.expire(172820.);
    assert!(d.rows()[2].is_empty());
    assert_eq!(d.val(0), None);
    assert_eq!(d.val(5), None);
    d.update(
        172821.,
        Event::Sensors(Sensors {
            temp: Some(47.),
            ..Default::default()
        }),
    );
    assert!(d.rows()[2].is_empty());
    assert_eq!(d.val(5), Some(47.));
}
#[test]
fn bildzeiten_endlich() {
    for x in ["0", "-1", "NaN", "inf", "1e-310", "-inf", "1e999"] {
        assert!(crate::analysis::parse_frames(&format!("FrameTime\n{x}\n")).is_err());
    }
    let v = crate::analysis::parse_frames("FrameTime\n1e-310\n10\n").unwrap();
    assert_eq!(v.n, 1);
    assert_eq!(v.fps, 100.);
}
#[test]
fn profil_zu_gross_unveraendert() {
    let mut v = View::new("Test".into());
    let old = settings::encode(&v);
    let p = std::env::temp_dir().join(format!("saaross-rc1-{}-profiltest", std::process::id()));
    let mut f = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&p)
        .unwrap();
    std::io::Write::write_all(&mut f, &[b'x'; 2049]).unwrap();
    drop(f);
    assert!(settings::load(&mut v, &p).is_err());
    assert!(settings::save(&p, &old).is_err());
    assert_eq!(settings::encode(&v), old);
    assert_eq!(std::fs::read(&p).unwrap(), vec![b'x'; 2049]);
    std::fs::remove_file(p).unwrap();
}
