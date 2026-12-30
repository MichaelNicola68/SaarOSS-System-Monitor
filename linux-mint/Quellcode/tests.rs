// SPDX-License-Identifier: GPL-3.0-only
use super::*;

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
    let mut v = View::new("Test".into());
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
