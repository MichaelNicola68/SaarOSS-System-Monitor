// SPDX-License-Identifier: GPL-3.0-only
//! Fügt ausschließlich dem frisch gebauten Programm sein ursprüngliches Symbol,
//! VERSIONINFO und ein Manifest für Benutzerrechte hinzu. Kein Ressourcencompiler nötig.
use std::{ffi::c_void, mem::size_of, os::windows::ffi::OsStrExt, ptr::null};
#[link(name = "kernel32")]
extern "system" {
    fn BeginUpdateResourceW(path: *const u16, delete: i32) -> *mut c_void;
    fn UpdateResourceW(
        handle: *mut c_void,
        ty: usize,
        name: usize,
        language: u16,
        data: *const u8,
        len: u32,
    ) -> i32;
    fn EndUpdateResourceW(handle: *mut c_void, discard: i32) -> i32;
}
fn word(buf: &mut Vec<u8>, n: u16) {
    buf.extend(n.to_le_bytes())
}
fn text(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain(Some(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}
fn pad(v: &mut Vec<u8>) {
    while v.len() % 4 != 0 {
        v.push(0)
    }
}
fn block(name: &str, kind: u16, body: &[u8], children: Vec<Vec<u8>>) -> Vec<u8> {
    let mut v = vec![0, 0];
    word(
        &mut v,
        if kind == 1 {
            (body.len() / size_of::<u16>()) as u16
        } else {
            body.len() as u16
        },
    );
    word(&mut v, kind);
    v.extend(text(name));
    pad(&mut v);
    v.extend(body);
    for child in children {
        pad(&mut v);
        v.extend(child)
    }
    let len = v.len() as u16;
    v[..2].copy_from_slice(&len.to_le_bytes());
    v
}
fn version(service: bool) -> Vec<u8> {
    let mut values = vec![];
    for (n, v) in [
        ("CompanyName", "SaarOSS.de - Michael Nicola"),
        ("FileDescription", "SaarOSS System Monitor"),
        ("FileVersion", "1.5.5.0"),
        ("ProductName", "SaarOSS System Monitor"),
        ("ProductVersion", "1.5.5"),
        ("InternalName", "SaarOSS-System-Monitor"),
        ("OriginalFilename", "SaarOSS-System-Monitor.exe"),
        (
            "LegalCopyright",
            "SaarOSS.de - Michael Nicola · GPL-3.0-only",
        ),
        ("Comments", "Programmiert von ChatGPT (OpenAI) · Rust"),
    ] {
        let v = if service {
            v.replace("SaarOSS System Monitor", "SaarOSS Sensordienst")
                .replace("SaarOSS-System-Monitor", "SaarOSS-Sensordienst")
        } else {
            v.replace("1.5.5.0", "1.6.0.1")
                .replace("1.5.5", "1.6.0-RC1")
        };
        values.push(block(n, 1, &text(&v), vec![]))
    }
    let s = block(
        "StringFileInfo",
        1,
        &[],
        vec![block("040704B0", 1, &[], values)],
    );
    let l = block(
        "VarFileInfo",
        1,
        &[],
        vec![block("Translation", 0, &[7, 4, 0xb0, 4], vec![])],
    );
    let fixed = [
        0xfeef04bdu32,
        0x10000,
        if service { 0x10005 } else { 0x10006 },
        if service { 0x50000 } else { 1 },
        if service { 0x10005 } else { 0x10006 },
        if service { 0x50000 } else { 1 },
        0x3f,
        if service { 0 } else { 2 },
        0x40004,
        1,
        0,
        0,
        0,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect::<Vec<_>>();
    block("VS_VERSION_INFO", 0, &fixed, vec![s, l])
}
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<assemblyIdentity name="SaarOSS.SystemMonitor" version="1.5.5.0" processorArchitecture="amd64" type="win32"/>
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
<requestedExecutionLevel level="asInvoker" uiAccess="false"/>
</requestedPrivileges></security></trustInfo>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
<supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
</application></compatibility>
<application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
<dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true</dpiAware>
</windowsSettings></application></assembly>"#;
fn main() {
    let path = std::env::args_os().nth(1).expect("Pfad zum Neubau fehlt");
    let path = std::path::Path::new(&path);
    let service = path.file_name().unwrap() == "SaarOSS-Sensordienst.exe";
    assert!(service || path.file_name().unwrap() == "SaarOSS-System-Monitor.exe");
    let manifest = if service {
        MANIFEST.replace("SaarOSS.SystemMonitor", "SaarOSS.Sensordienst")
    } else {
        MANIFEST.replace("1.5.5.0", "1.6.0.1")
    };
    let name = path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let ico = include_bytes!("monitor.ico");
    let n = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut group = ico[..6].to_vec();
    let mut icons = vec![];
    for i in 0..n {
        let off = 6 + i * 16;
        let bytes = u32::from_le_bytes(ico[off + 8..off + 12].try_into().unwrap()) as usize;
        let pos = u32::from_le_bytes(ico[off + 12..off + 16].try_into().unwrap()) as usize;
        group.extend(&ico[off..off + 12]);
        word(&mut group, (i + 1) as u16);
        icons.push(&ico[pos..pos + bytes])
    }
    unsafe {
        let h = BeginUpdateResourceW(name.as_ptr(), 0);
        assert!(!h.is_null(), "{:?}", std::io::Error::last_os_error());
        let put = |ty, id, lang, b: &[u8]| {
            UpdateResourceW(
                h,
                ty,
                id,
                lang,
                if b.is_empty() { null() } else { b.as_ptr() },
                b.len() as u32,
            ) != 0
        };
        let success = icons.iter().enumerate().all(|(i, b)| put(3, i + 1, 0, b))
            && put(14, 1, 0, &group)
            && put(16, 1, 0x407, &version(service))
            && put(24, 1, 0, manifest.as_bytes());
        assert!(
            EndUpdateResourceW(h, (!success) as i32) != 0 && success,
            "Einbetten der Ressourcen fehlgeschlagen"
        );
    }
}
