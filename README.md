# SaarOSS System Monitor

**1.6.0 RC1** · Deutsch · Rust · [GPL-3.0-only](LICENSE) · [SaarOSS.de](https://saaross.de/)

Was passiert im PC, wenn ein Spiel ruckelt oder ein lokales KI-Modell den Grafikspeicher füllt? Der SaarOSS System Monitor zeigt, wie sich CPU, GPU, Speicher und Netzwerk im selben Zeitraum verändern. Du kannst einen Prozess verfolgen, zwei Messläufe vergleichen und die Ergebnisse als PDF sichern.

[**Windows x64 herunterladen**](https://github.com/MichaelNicola68/SaarOSS-System-Monitor/releases/download/v1.6.0-rc.1/SaarOSS-System-Monitor-1.6.0-RC1-Windows-x64.zip) · [**Linux Mint x64 · Quellpaket**](https://github.com/MichaelNicola68/SaarOSS-System-Monitor/releases/download/v1.6.0-rc.1/SaarOSS-System-Monitor-1.6.0-RC1-Linux-Mint-x64-Quellpaket.zip) · [Alle Downloads und Prüfsummen](https://github.com/MichaelNicola68/SaarOSS-System-Monitor/releases/tag/v1.6.0-rc.1)

[![Übersicht mit vier frei belegbaren Kacheln, Lastverlauf, Netzwerk und Laufwerken](docs/bilder/uebersicht.png)](docs/bilder/uebersicht.png)

*Die Bilder zeigen die deutsche Windows-Oberfläche mit simulierten Messwerten. Ein Klick öffnet die jeweilige Ansicht in voller Größe.*

## In wenigen Schritten starten

| Plattform | Paket und Prüfsumme | Erste Schritte |
| --- | --- | --- |
| Windows x64 | [ZIP](https://github.com/MichaelNicola68/SaarOSS-System-Monitor/releases/download/v1.6.0-rc.1/SaarOSS-System-Monitor-1.6.0-RC1-Windows-x64.zip) · [SHA-256](https://github.com/MichaelNicola68/SaarOSS-System-Monitor/releases/download/v1.6.0-rc.1/SaarOSS-System-Monitor-1.6.0-RC1-Windows-x64.zip.sha256) | Vollständig entpacken und `SaarOSS-System-Monitor.exe` starten. Alternativ legt der Installer im Ordner `Setup` Verknüpfungen auf dem Desktop und im Startmenü an. |
| Linux Mint 22 x86_64 | [Quellen](https://github.com/MichaelNicola68/SaarOSS-System-Monitor/releases/download/v1.6.0-rc.1/SaarOSS-System-Monitor-1.6.0-RC1-Linux-Mint-x64-Quellpaket.zip) · [SHA-256](https://github.com/MichaelNicola68/SaarOSS-System-Monitor/releases/download/v1.6.0-rc.1/SaarOSS-System-Monitor-1.6.0-RC1-Linux-Mint-x64-Quellpaket.zip.sha256) | Entpacken, im Hauptordner ein Terminal öffnen und `bash Starten.sh` ausführen. Beim ersten Start werden Rust, ein Linker und GTK 3 benötigt. |

> **Vorabversion.** EXE und MSI sind unsigniert. Bitte prüfe die ZIP vor dem Entpacken und behalte die vorherige Version. Die Mint-Ausgabe wird lokal gebaut. Die RC1 lief im ersten Praxistest unter Linux Mint erfolgreich.

Die automatisch von GitHub erzeugten Quellarchive enthalten den Entwicklungsstand. Für die portable Windows-App oder den Mint-Starter oben das passende Paket wählen.

## Was möchtest du untersuchen?

### Wie reagiert die Kühlung auf Last?

Mit **Strg+2** siehst du aktuelle Werte, Minima und Maxima. Für die **Corsair Hydro H100i Platinum** zeigt die App Kühlmitteltemperatur, Pumpendrehzahl und beide Radiatorlüfter, sofern der USB-Zugriff möglich ist. Sobald beide Temperaturen vorliegen, berechnet sie die Differenz zwischen CPU und Kühlmittel. Die Lüfterkurven bleiben unverändert.

[![Sensoransicht mit CPU, GPU, Kühlmittel, Pumpe und beiden Radiatorlüftern](docs/bilder/kuehlung.png)](docs/bilder/kuehlung.png)

Die verfügbaren Messwerte hängen von Hardware und Treibern ab. Für NVIDIA-Grafikkarten nutzt der Monitor NVML. Unter Windows kann der Assistent mit **Strg+9** die zusätzliche Ryzen-Messung für unterstützte Vermeer-Prozessoren einrichten. PawnIO, Sensormodul und Windows-Dienst sind optional. [Sensoren und Berechtigungen](windows/Sensoren/ANLEITUNG.txt)

### Welcher Prozess belegt den Speicher?

Unter **Strg+3** kannst du einen Prozess auswählen und seine CPU- und RAM-Werte verfolgen. **Strg+5** zeigt anhaltende Last und Lastsprünge. Mit **Strg+4** legst du eigene Warnschwellen fest.

| Einen Prozess beobachten | Lastspitzen untersuchen |
| --- | --- |
| [![Prozessliste und Speicheränderung](docs/bilder/prozesse.png)](docs/bilder/prozesse.png) | [![Systemanalyse und PDF-Export](docs/bilder/analyse.png)](docs/bilder/analyse.png) |

### Was ändert eine andere Grafikeinstellung?

Starte mit **Strg+6** eine Messung, spiele dieselbe Szene mit zwei Einstellungen und vergleiche Mittelwerte und Spitzen. Eine vorhandene PresentMon-CSV liefert zusätzlich Bildzeiten, durchschnittliche FPS und ab 100 gültigen Messpunkten den 1-%-Low. Die FPS stammen ausschließlich aus der importierten Aufnahme.

| Zwei Gaming-Läufe vergleichen | Verbrauch nach Tagen auswerten |
| --- | --- |
| [![Sitzungsvergleich und importierte Bildzeiten](docs/bilder/gaming.png)](docs/bilder/gaming.png) | [![Energie, Messdauer und geschätzte Kosten](docs/bilder/energie.png)](docs/bilder/energie.png) |

- **Strg+7 · Lokale KI** zeigt freien Grafikspeicher und die Auslastung während eines Modelllaufs. LM-Studio-Prozesse werden anhand ihres Namens erkannt. Prompts und Modelle bleiben ungelesen.
- **Strg+8 · Energie** schätzt die Kosten der erfassten CPU- und GPU-Leistung zum eingestellten Strompreis. Weitere Komponenten und Netzteilverluste sind darin nicht enthalten.
- **Strg+M · Mini-Monitor** hält die wichtigsten Anzeigen im Vordergrund. Auf der Übersicht kannst du Kacheln verschieben und die Zeitachse von einer Minute bis zu einer Stunde einstellen.

## Daten und Rückkehr zur vorherigen Version

Die Auswertung erfolgt lokal. Das Tagesprotokoll ist standardmäßig ausgeschaltet. Aktiviere es bei parallelen Versionen nur in einer Instanz, weil beide dasselbe Tagesarchiv nutzen. Ein eigenes RC1-Profil entsteht beim Speichern der Einstellungen. Für die Rückkehr schließt du die RC1 und öffnest die bisherige Version. Prüfe PDF-Berichte vor der Weitergabe auf Hardwareangaben.

## Dokumentation und Mitarbeit

[Windows-Handbuch](windows/BEDIENUNG-160-RC1.txt) · [Mint-Handbuch](linux-mint/BEDIENUNG-160-RC1.txt) · [Selbst bauen und prüfen](BUILD.md) · [Prüfstand und bekannte Grenzen](RELEASE.md)

Wenn ein Sensor fehlt oder eine Anzeige unerwartet reagiert, kannst du [ein Issue eröffnen](https://github.com/MichaelNicola68/SaarOSS-System-Monitor/issues/new). Nenne die Version, das Betriebssystem, die betroffene Hardware und die Schritte zum Nachstellen. Bitte schwärze private Angaben in Screenshots.

**Hersteller** [SaarOSS.de](https://saaross.de/) – Michael Nicola  
**Programmiert von** ChatGPT (OpenAI)  
**Lizenz** [GNU GPL Version 3](LICENSE) · Hinweise zu mitgelieferten Laufzeitkomponenten unter [Lizenzen](windows/Lizenzen).
