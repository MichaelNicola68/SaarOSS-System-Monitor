// SPDX-License-Identifier: GPL-3.0-only
//! Eigenständiger, lokaler PDF-Export ohne externe Ressourcen.
use crate::{model::*, view::View};
use std::{io::Write, path::PathBuf};
fn hex(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '€' => 128,
            '–' => 150,
            '—' => 151,
            '…' => 133,
            ' '..='~' | '\u{a0}'..='ÿ' => c as u8,
            _ => b'?',
        })
        .map(|a| format!("{a:02X}"))
        .collect()
}
const INK: &str = "0.077 0.13 0.22";
const DIM: &str = "0.28 0.35 0.46";
const WHITE: &str = "1 1 1";
const TEAL: &str = "0 0.42 0.43";
fn line(s: &mut String, x: i32, y: i32, size: i32, col: &str, bold: bool, txt: &str) {
    *s += &format!(
        "BT /F{} {size} Tf {col} rg {x} {} Td <{}> Tj ET\n",
        if bold { 2 } else { 1 },
        842 - y,
        hex(txt)
    )
}
fn rect(s: &mut String, x: i32, y: i32, w: i32, h: i32, col: &str) {
    *s += &format!("{col} rg {x} {} {w} {h} re f\n", 842 - y - h)
}
fn cut(s: &str, n: usize) -> String {
    if s.chars().count() > n {
        s.chars().take(n - 1).collect::<String>() + "…"
    } else {
        s.into()
    }
}
pub fn bytes(v: &View, t: f64) -> Vec<u8> {
    let d = &v.data;
    let mut s = String::new();
    rect(&mut s, 0, 0, 595, 105, INK);
    rect(&mut s, 0, 104, 595, 4, "0.12 0.72 0.67");
    line(
        &mut s,
        38,
        34,
        11,
        "0.51 0.94 0.88",
        true,
        "SaarOSS   /   SYSTEM MONITOR     1.6.0-RC1",
    );
    line(&mut s, 38, 77, 27, WHITE, true, "Systemanalyse");
    line(
        &mut s,
        408,
        76,
        12,
        WHITE,
        false,
        &format!("{}   {}", crate::date(), v.clock),
    );
    for (r, (title, value)) in [
        ("CPU", &v.cpu),
        ("GPU", &d.gpu.name),
        ("System", &v.platform.os),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 138 + r as i32 * 19;
        line(&mut s, 38, y, 10, DIM, true, title);
        line(
            &mut s,
            119,
            y,
            10,
            INK,
            false,
            &if value.is_empty() {
                "–".into()
            } else {
                cut(value, 68)
            },
        )
    }
    let day = d.book.days.get(&d.book.today).copied().unwrap_or_default();
    rect(&mut s, 36, 199, 523, 27, INK);
    for (x, a) in [
        (47, "Messwert"),
        (221, "Jetzt"),
        (325, "Ø heute"),
        (435, "Spitze heute"),
    ] {
        line(&mut s, x, 217, 10, WHITE, true, a)
    }
    for i in 0..10 {
        let y = 245 + i as i32 * 22;
        if i % 2 == 0 {
            rect(&mut s, 36, y - 15, 523, 22, "0.94 0.96 0.98")
        }
        line(&mut s, 47, y, 10, INK, false, KEYS[i]);
        line(&mut s, 221, y, 10, TEAL, true, &pretty(i, d.val(i)));
        if let Some(m) = day.0.get(i) {
            line(&mut s, 325, y, 10, INK, false, &pretty(i, m.mean()));
            line(
                &mut s,
                435,
                y,
                10,
                INK,
                false,
                &pretty(i, m.mean().map(|_| m.max)),
            )
        } else {
            line(&mut s, 325, y, 10, DIM, false, "nicht protokolliert")
        }
    }
    line(
        &mut s,
        38,
        465,
        9,
        DIM,
        false,
        &format!(
            "Temperatur   {}     /     Leistung   {}",
            if d.extra.temperature_source.is_empty() {
                "–".into()
            } else {
                cut(&d.extra.temperature_source, 35)
            },
            if d.extra.power_source.is_empty() {
                "–".into()
            } else {
                cut(&d.extra.power_source, 35)
            }
        ),
    );
    rect(&mut s, 36, 483, 523, 96, "0.89 0.96 0.95");
    line(
        &mut s,
        47,
        503,
        11,
        TEAL,
        true,
        &format!("Energie heute    /    {}", day.scope()),
    );
    line(
        &mut s,
        47,
        525,
        12,
        INK,
        true,
        &format!(
            "{}      ·      Kosten {}      ·      Tarif {}",
            unit(day.energy(), 5, "kWh"),
            unit(day.costs(v.opts.price), 4, "€"),
            unit(
                (v.opts.price > 0).then_some(v.opts.price as f64 / 100.),
                2,
                "ct/kWh"
            )
        ),
    );
    line(
        &mut s,
        47,
        545,
        10,
        DIM,
        false,
        &format!(
            "Leistungsmessung     CPU {}     /     GPU {}",
            day.0[7].duration(),
            day.0[6].duration()
        ),
    );
    line(&mut s,47,564,9,DIM,false,"Schätzung für die erfassten Komponenten. Messlücken und Netzteilverluste sind ausgenommen.");
    line(&mut s, 38, 610, 15, INK, true, "Beobachtungen");
    let mut notes = crate::analysis::diagnose(d, t);
    notes.sort_by_key(|x| std::cmp::Reverse(x.level));
    for (i, n) in notes.iter().take(3).enumerate() {
        let y = 635 + i as i32 * 45;
        line(&mut s, 38, y, 11, TEAL, true, &n.title);
        line(&mut s, 38, y + 16, 9, INK, false, &n.detail)
    }
    if notes.len() > 3 {
        line(
            &mut s,
            38,
            766,
            9,
            DIM,
            false,
            "Weitere Beobachtungen in der Live-Analyse.",
        )
    }
    rect(&mut s, 36, 784, 523, 1, "0.78 0.84 0.9");
    line(
        &mut s,
        38,
        805,
        9,
        DIM,
        false,
        "SaarOSS.de   ·   Michael Nicola",
    );
    line(&mut s, 437, 805, 9, DIM, true, "SYSTEMANALYSE   1 / 1");
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = vec![];
    for obj in ["<< /Type /Catalog /Pages 2 0 R >>".to_string(),"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 4 0 R /F2 5 0 R >> >> /Contents 6 0 R >>".into(),"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".into(),format!("<< /Length {} >>\nstream\n{s}endstream",s.len())]{
 offsets.push(out.len());out.extend(format!("{} 0 obj\n{obj}\nendobj\n",offsets.len()).as_bytes())
 }
    let x = out.len();
    out.extend(b"xref\n0 7\n0000000000 65535 f \n");
    for a in offsets {
        out.extend(format!("{a:010} 00000 n \n").as_bytes())
    }
    out.extend(format!("trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{x}\n%%EOF\n").as_bytes());
    out
}
fn create(v: &View, t: f64, dir: PathBuf) -> std::io::Result<String> {
    if !dir.is_absolute() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let file = format!(
        "SaarOSS-Analyse-{}-{}.pdf",
        crate::date(),
        v.clock.replace(':', "")
    );
    let path = dir.join(file);
    let mut opt = std::fs::OpenOptions::new();
    opt.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opt.mode(0o600);
    }
    let mut f = opt.open(&path)?;
    if let Err(e) = f.write_all(&bytes(v, t)).and_then(|_| f.sync_all()) {
        drop(f);
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    Ok(format!("PDF gespeichert in {}", path.display()))
}
pub fn save(v: &View, t: f64) -> String {
    match crate::documents()
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
        .and_then(|dir| create(v, t, dir))
    {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            "PDF bereits vorhanden. Bitte eine Sekunde warten.".into()
        }
        Err(_) => "PDF nicht gespeichert. Dokumentenordner prüfen.".into(),
    }
}
#[test]
fn export() {
    let mut v = View::new("Test CPU (8 Kerne)".into());
    v.clock = "12:13:14".into();
    let p = std::env::temp_dir().join(format!("SaarOSS-PDF-{}", std::process::id()));
    std::fs::create_dir(&p).unwrap();
    create(&v, 0., p.clone()).unwrap();
    assert_eq!(
        create(&v, 0., p.clone()).unwrap_err().kind(),
        std::io::ErrorKind::AlreadyExists
    );
    let f = std::fs::read_dir(&p)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(std::fs::read(&f).unwrap().ends_with(b"%%EOF\n"));
    std::fs::remove_file(f).unwrap();
    std::fs::remove_dir(p).unwrap()
}
