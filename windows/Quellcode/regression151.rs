// SPDX-License-Identifier: GPL-3.0-only
//! Reproduzierbare Grenzfälle für die Systemanalyse und den Gaming-Import.
use crate::{
    analysis::{diagnose, parse_frames},
    model::Data,
};
fn dauer(d: &Data, t: f64) -> bool {
    diagnose(d, t)
        .iter()
        .any(|n| n.level == 2 && n.title.contains("Prozessor"))
}
#[test]
fn erste_hohe_probe_startet_die_frist() {
    let mut d = Data::new();
    d.tracks[0].push(0., Some(20.));
    for i in 1..=12 {
        d.tracks[0].push(i as f64 / 2., Some(90.));
    }
    let zu_frueh = dauer(&d, 6.1);
    let ohne_probe = dauer(&d, 6.5);
    d.tracks[0].push(6.5, Some(93.));
    assert_eq!((zu_frueh, ohne_probe, dauer(&d, 6.5)), (false, false, true));
}
#[test]
fn sechs_sekunden_mit_versetztem_start() {
    let start = 5. / 31.;
    for (delta, erwartet) in [(-0.000_000_001, false), (0., true), (0.000_000_001, true)] {
        let mut d = Data::new();
        for i in 20..32 {
            d.tracks[0].push(start + i as f64 / 2., Some(93.));
        }
        let t = start + 16. + delta;
        d.tracks[0].push(t, Some(93.));
        assert_eq!(dauer(&d, t), erwartet, "Zeitversatz {delta}");
    }
}
#[test]
fn dauer_bleibt_zwischen_aktualisierungen() {
    let mut d = Data::new();
    for i in 0..=12 {
        d.tracks[0].push(0.13 + i as f64 / 2., Some(93.));
    }
    assert!(dauer(&d, 6.13) && dauer(&d, 6.36));
    assert!(!dauer(&d, 7.7));
}
#[test]
fn dauer_nach_luecke_und_nach_abfall() {
    for abbruch in [None, Some(89.)] {
        let mut d = Data::new();
        for i in 0..=20 {
            d.tracks[0].push(i as f64 / 2., if i == 8 { abbruch } else { Some(98.) });
        }
        let vor = dauer(&d, 10.1);
        d.tracks[0].push(10.5, Some(98.));
        assert_eq!((vor, dauer(&d, 10.5)), (false, true));
    }
}
#[test]
fn lastwechsel_ueber_fensterluecke() {
    let mut d = Data::new();
    for i in 0..=38 {
        d.tracks[0].push(4. + i as f64 / 2., Some(10.));
    }
    for i in 0..=10 {
        d.tracks[0].push(24.8 + i as f64 / 2., Some(75.));
    }
    // 1,8 s zwischen den benachbarten Messungen, geteilt durch die 24-s-Grenze.
    assert!(!diagnose(&d, 30.).iter().any(|n| n.level == 1));
}
#[test]
fn quelle_erst_nach_gruppierung_kuerzen() {
    let p = "A".repeat(128);
    let mut s = "Application,ProcessID,SwapChainAddress,FrameTime\n".to_string();
    for _ in 0..3 {
        s += &format!("{p}X,42,1,10\n");
    }
    for _ in 0..2 {
        s += &format!("{p}Y,42,1,40\n");
    }
    let f = parse_frames(&s).unwrap();
    assert_eq!((f.n, f.mean, f.fps), (3, 10., 100.));
}
#[test]
fn unabhaengige_schluesselbestandteile() {
    let p = "Ä".repeat(128);
    for col in ["Application", "ProcessID", "SwapChainAddress"] {
        let f = parse_frames(&format!("{col};FrameTime\n{p}X;8\n{p}X;8\n{p}Y;20\n")).unwrap();
        assert_eq!((f.n, f.fps), (2, 125.));
    }
}
#[test]
fn genau_1024_quellen_und_wiederholung() {
    let mut s = "Application,FrameTime\n".to_string();
    for i in 0..1024 {
        s += &format!("Quelle{i},12\n");
    }
    s += "Quelle0,8\n";
    let f = parse_frames(&s).unwrap();
    assert_eq!((f.n, f.fps), (2, 100.));
    s += "Quelle1024,14\n";
    assert!(
        parse_frames(&s).is_err(),
        "1025. Quelle in letzter Zeile angenommen"
    );
    s += "Quelle1,12\n";
    assert!(parse_frames(&s).is_err());
}
#[test]
fn maskierte_anfuehrungszeichen() {
    let s = "Application,FrameTime\n\"Test\"\"A\",10\n\"Test\"\"A\",10\nTestA,40\n";
    let f = parse_frames(s).unwrap();
    assert_eq!((f.app.as_str(), f.n, f.fps), ("Test\"A", 2, 100.));
}
#[test]
fn getrennte_spalten_trotz_zitiertem_semikolon() {
    let f = parse_frames("\"Kommentar;Text\",FrameTime\nTest,10\n").unwrap();
    assert_eq!(f.fps, 100.);
}
#[test]
fn fehlende_oder_offene_felder() {
    let s = "FrameTime,Application,ProcessID\n10,Spiel,1\n20,\"offen,2\n40,Halb\n";
    assert_eq!(parse_frames(s).unwrap().n, 1);
    assert!(parse_frames("FrameTime,Application\n10,\"offen\n").is_err());
}
#[test]
fn normale_csv_werte_und_ein_prozent() {
    let mut s = "\u{feff}FrameTime;Application\r\n".to_string();
    for _ in 0..99 {
        s += "10,0;\"A; B\"\r\n";
    }
    s += "20;\"A; B\"\r\n30;\"A; B\"\r\nNaN;\"A; B\"\r\n0;\"A; B\"\r\n";
    let f = parse_frames(&s).unwrap();
    assert_eq!((f.n, f.low, f.app.as_str()), (101, Some(40.), "A; B"));
}

#[test]
fn beispiel_im_paket() {
    let frames = parse_frames(include_str!("../Testdaten/Bildzeiten.csv")).unwrap();
    assert_eq!(frames.n, 3);
    assert!((frames.fps - 100.).abs() < 1e-8);
}
