# Bauen und prüfen

## Windows x64

Die portable Ausgabe enthält die fertige EXE. Für einen eigenen Build sind Rust mit Linker und WiX Toolset nötig. Getestet wurden Rust 1.101.0 für x86_64-pc-windows-gnu und WiX 7.0.1.

Aus dem Hauptordner in PowerShell ausführen.

```powershell
Set-Location windows/Quellcode
rustc --edition=2021 bauen.rs -o Neubau.exe
if ($LASTEXITCODE -ne 0) { throw 'Buildwerkzeug konnte nicht erstellt werden' }
.\Neubau.exe
```

Alternativ im selben Ordner `Neu-bauen.cmd` starten. Der Build legt einen neuen Ausgabeordner an, prüft den Dienst, baut das Dienst-MSI und die Monitor-EXE einschließlich Ressourcen und führt den Selbsttest aus. Ein reiner Cargo-Build enthält das Dienst-MSI und die Windows-Ressourcen nicht. Die RC1 im Download enthält das unveränderte Dienstpaket der 1.5.5.

Für das optionale Benutzer-MSI in einer Arbeitskopie die neu gebaute EXE nach `windows/SaarOSS-System-Monitor.exe` kopieren. Dann in `windows/Quellcode` ausführen.

```powershell
wix.exe build monitor.wxs -arch x64 -pdbtype none -o Testausgabe.msi
```

Die Installation gehört nicht zum Build. [Einrichtung, Selbsttest und Rückkehr](windows/ZUERST-LESEN.txt)

## Linux Mint 22 x86_64

Installierte GTK-3-Laufzeit mit GDK, GLib, GObject und Cairo, Rust ab 1.73 sowie C-Linker vorausgesetzt. Den Starter als normaler Benutzer ausführen.

```bash
cd linux-mint
sha256sum -c SHA256SUMS.txt
bash Starten.sh --selbsttest
bash Starten.sh
```

Im unveränderten Checkout oder Mint-Quellpaket prüft der Starter die Dateien und baut die Anwendung im Benutzer-Cache. Bei eigenen Quelländerungen in `linux-mint/Quellcode` mit `cargo test -- --test-threads=1` und `cargo build --release` arbeiten. [Mint-Anleitung](linux-mint/ZUERST-LESEN.txt)

## Downloads prüfen

Vergleiche bei Windows die Ausgabe mit der passenden Datei aus dem Release.

```powershell
Get-FileHash -Algorithm SHA256 .\SaarOSS-System-Monitor-1.6.0-RC1-Windows-x64.zip
```

Unter Mint die ZIP und die zugehörige .sha256-Datei in denselben Ordner laden und dort ausführen.

```bash
sha256sum -c SaarOSS-System-Monitor-1.6.0-RC1-Linux-Mint-x64-Quellpaket.zip.sha256
```

Bei einer Abweichung die Datei nicht starten.
