# SaarOSS System Monitor 1.6.0 RC1

Die erste Vorabversion der Reihe 1.6 bündelt die deutsche Rust-Oberfläche, Hardwareüberwachung, Prozessanalyse, Gaming-Vergleiche, lokale KI-Messungen und Tagesstatistik. Enthalten sind ein Mini-Monitor und der PDF-Export.

## Pakete

- **Windows x64** enthält die portable EXE, das optionale Benutzer-MSI, das Handbuch und den Rust-Quellcode. Das MSI legt ein Desktop-Symbol und einen Startmenüeintrag an. EXE und MSI sind unsigniert.
- **Linux Mint 22 x86_64** – Quellpaket mit Starter für den lokalen Build. Die RC1 lief am 30. Dezember 2026 bei einem ersten Praxistest unter Linux Mint.

## Prüfstand

70 Monitortests und 3 Diensttests unter Windows bestanden. Der fünfminütige Dauerlauf und der Selbsttest der vorherigen Version waren erfolgreich. Im Zeitraffer wurden 48 Stunden Messdaten verarbeitet. Für die Mint-Quellen liefen 36 Tests und ein GTK-Fenstertest unter Windows.

Noch offen sind der längere Speichertest und eine vollständige MSI-Installation mit anschließender Deinstallation. Für die Corsair H100i Platinum wurde der USB-Leser mit 1.5.6 live überprüft. Die RC1 wurde mit simulierten Kühlwerten geprüft.

[Windows-Prüfbericht](windows/PRUEFBERICHT.txt) · [Mint-Prüfbericht](linux-mint/PRUEFBERICHT.txt)

## SHA-256

```text
2ce5fe5aae5806e0aada560cdd54138e8315a960adbc6862bb5a971eaa3c452c  SaarOSS-System-Monitor-1.6.0-RC1-Windows-x64.zip
edd0ff3a28c66e4782cb3d6917ac6d87e0d93f2d569778d0b047566d016c783c  SaarOSS-System-Monitor-1.6.0-RC1-Linux-Mint-x64-Quellpaket.zip
```
