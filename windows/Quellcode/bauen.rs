// SPDX-License-Identifier: GPL-3.0-only
//! Offline-Neubau in einem neuen Ordner. Aufruf im Quellcode-Verzeichnis.
use std::{
    ffi::OsStr,
    fs,
    path::Path,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};
fn check(cmd: &mut Command) {
    let result = cmd.status().expect("Prozess konnte nicht gestartet werden");
    if !result.success() {
        eprintln!("Abbruch. Rückgabewert {result}");
        std::process::exit(1)
    }
}
fn compile(source: &str, target: &Path, flags: &[&str]) {
    check(
        Command::new("rustc")
            .arg(source)
            .args([
                "--edition=2021",
                "-C",
                "opt-level=3",
                "-C",
                "strip=symbols",
                "-C",
                "codegen-units=1",
            ])
            .args(flags)
            .arg("-o")
            .arg(target),
    )
}
fn main() {
    assert!(
        cfg!(all(target_os = "windows", target_arch = "x86_64")),
        "Windows x64 erforderlich"
    );
    assert!(
        Path::new("main.rs").is_file() && Path::new("monitor.ico").is_file(),
        "Bitte im Quellcode-Ordner starten."
    );
    let name = std::env::args_os().nth(1).unwrap_or_else(|| {
        format!(
            "Neubau-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_millis()
        )
        .into()
    });
    let path = Path::new(OsStr::new(&name));
    fs::create_dir(path).expect("Neuer Zielordner erforderlich");
    let tests = path.join("pruefen.exe");
    let res = path.join("ressourcen.exe");
    let exe = path.join("SaarOSS-System-Monitor.exe");
    compile("ressourcen.rs", &res, &[]);
    let service = path.join("SaarOSS-Sensordienst.exe");
    let service_test = path.join("Diensttest.exe");
    let package = path.join("SaarOSS-Sensordienst.msi");
    compile(
        "dienst.rs",
        &service_test,
        &["--test", "--cfg", "dienst", "-D", "warnings"],
    );
    check(Command::new(service_test).arg("--test-threads=1"));
    compile(
        "dienst.rs",
        &service,
        &["--cfg", "dienst", "-D", "warnings", "-C", "panic=abort"],
    );
    check(Command::new(&res).arg(&service));
    check(
        Command::new("wix.exe")
            .args(["build", "dienst.wxs", "-arch", "x64", "-d"])
            .arg(format!(
                "SensorExe={}",
                service
                    .canonicalize()
                    .unwrap()
                    .display()
                    .to_string()
                    .trim_start_matches(r"\\?\")
            ))
            .args(["-pdbtype", "none", "-o"])
            .arg(&package),
    );
    std::env::set_var("SAAROSS_DIENST_MSI", package.canonicalize().unwrap());
    compile(
        "main.rs",
        &tests,
        &["--test", "--cfg", "mit_dienstpaket", "-D", "warnings"],
    );
    check(Command::new(tests).args(["--test-threads=1", "--nocapture"]));
    compile(
        "main.rs",
        &exe,
        &[
            "--cfg",
            "mit_dienstpaket",
            "-D",
            "warnings",
            "-C",
            "panic=abort",
        ],
    );
    check(Command::new(res).arg(&exe));
    check(Command::new(&exe).arg("--selbsttest"));
    println!(
        "Neubau und Selbsttest erfolgreich. Programm unter {}",
        exe.display()
    );
}
