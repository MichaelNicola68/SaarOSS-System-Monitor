// SPDX-License-Identifier: GPL-3.0-only
impl View {
    fn assistent(&mut self, c: &mut Canvas, t: Theme, w: F) -> F {
        use crate::setup::{Job, Part};
        let [p, _, blue, amber] = t.accent;
        let cpu = self.setup.cpu;
        let busy = self.setup.busy();
        let ready = cpu && self.setup.driver && self.setup.module;
        c.left(
            24.,
            101.,
            w - 510.,
            "Ryzen-Sensoren einrichten",
            23.,
            t.ink,
            true,
        );
        self.button(
            c,
            t,
            w - 198.,
            102.,
            174.,
            "Zurück zu Sensoren",
            false,
            Action::Page(1),
            "Esc · Zurück zu den Messwerten",
        );
        if !busy {
            self.button(
                c,
                t,
                w - 361.,
                102.,
                152.,
                "Erneut prüfen",
                false,
                Action::Setup(Job::Refresh),
                "Nur lokale Dateien und Prozessor prüfen",
            );
        }
        self.button(
            c,
            t,
            w - 499.,
            102.,
            127.,
            "Diagnose",
            false,
            Action::CheckSetup,
            "Details zu Prozessor, Treiber und Modul anzeigen",
        );
        card(c, t, 24., 137., w - 48., 76.);
        c.left(44., 161., w - 250., &self.cpu, 17., t.ink, true);
        c.right(
            w - 238.,
            161.,
            194.,
            if cpu {
                "Vermeer erkannt"
            } else {
                "Nicht unterstützt"
            },
            14.,
            if cpu { t.good } else { amber },
            true,
        );
        c.left(44.,190.,w-88.,if cpu{"Optional für CPU-Temperatur und Paketleistung. Der Monitor funktioniert auch ohne Treiber."}else{"Nur für AMD Vermeer (Familie 19h, Modell 21h). Für diese CPU bleibt die Einrichtung gesperrt."},14.,t.weak,false);
        for (i, part) in [Part::Module, Part::Driver].into_iter().enumerate() {
            let y = 225. + i as F * 112.;
            let driver = part == Part::Driver;
            let good = if driver {
                self.setup.driver
            } else {
                self.setup.module
            };
            let prepared = self.setup.prepared(part);
            let active = self.setup.allowed(part);
            let msg = if good {
                if driver {
                    "Installiert. Treiber und Bibliothek signiert."
                } else {
                    "Dateigröße und SHA-256 bestätigt."
                }
            } else if driver && busy && !self.setup.cancellable() {
                "Installation im separaten Fenster."
            } else if driver && self.setup.installed {
                "Vorhanden, Prüfung offen. Bitte Diagnose öffnen."
            } else if prepared {
                if driver {
                    "Installer geprüft. Start nur nach Bestätigung."
                } else {
                    "Modul geprüft. Noch nicht gespeichert."
                }
            } else if !driver && self.setup.conflict {
                "Vorhandene Datei abgelehnt. Bitte Diagnose öffnen."
            } else if driver && !self.setup.module {
                "Zuerst das Sensormodul prüfen und übernehmen."
            } else if driver {
                "PawnIO ist noch nicht installiert."
            } else {
                "AMDFamily17.bin fehlt im Ordner Sensoren."
            };
            card(c, t, 24., y, w - 48., 100.);
            let col = if good {
                t.good
            } else if prepared {
                blue
            } else {
                p
            };
            c.rect(43., y + 21., 34., 34., 10., mix(col, t.paper, 0.16));
            c.center(
                43.,
                y + 38.,
                34.,
                if driver { "2" } else { "1" },
                16.,
                col,
                true,
            );
            c.left(
                93.,
                y + 28.,
                w - 478.,
                if driver {
                    "PawnIO   ·   Treiber"
                } else {
                    "Sensormodul   ·   0.2.11"
                },
                17.,
                t.ink,
                true,
            );
            c.left(
                93.,
                y + 54.,
                w - 478.,
                msg,
                14.,
                if good { t.good } else { t.weak },
                false,
            );
            c.left(
                93.,
                y + 78.,
                w - 478.,
                if driver && good {
                    "Vorhandene Installation   /   Kein erneutes Setup nötig"
                } else if driver {
                    "Setup 2.2.0   /   SHA-256 und Windows-Signatur"
                } else {
                    "AMDFamily17.bin   /   10.652 Bytes und SHA-256"
                },
                12.5,
                t.weak,
                false,
            );
            if active && prepared {
                self.button(
                    c,
                    t,
                    w - 355.,
                    y + 49.,
                    135.,
                    "Verwerfen",
                    false,
                    Action::Setup(Job::Discard(part)),
                    "Vorbereitete Datei verwerfen",
                );
                if !self.ryzen {
                    self.button(
                        c,
                        t,
                        w - 210.,
                        y + 49.,
                        166.,
                        if driver {
                            "Installer öffnen …"
                        } else {
                            "Übernehmen …"
                        },
                        true,
                        Action::Setup(Job::Commit(part)),
                        if driver {
                            "Externe Installation nach Bestätigung starten"
                        } else {
                            "Nach Bestätigung im Sensoren-Ordner speichern"
                        },
                    );
                }
            } else if active {
                let prev = !driver && self.setup.previous;
                let by = if prev { y + 69. } else { y + 49. };
                if prev {
                    self.button(c,t,w-355.,y+30.,311.,"Vorhandenes Modul prüfen",true,Action::Setup(Job::Previous),"Vorhandene Datei neben diesem Versionsordner prüfen. Die alte Datei bleibt unverändert.");
                }
                self.button(
                    c,
                    t,
                    w - 355.,
                    by,
                    145.,
                    "Lokale Datei …",
                    false,
                    Action::Setup(Job::Local(part)),
                    if driver {
                        "Lokale Setup-EXE prüfen"
                    } else {
                        "Lokale BIN- oder ZIP-Datei prüfen"
                    },
                );
                self.button(
                    c,
                    t,
                    w - 200.,
                    by,
                    156.,
                    "Von GitHub laden",
                    !prev,
                    Action::Setup(Job::Fetch(part)),
                    if driver {
                        "PawnIO.Setup 2.2.0 von github.com/namazso laden und prüfen"
                    } else {
                        "PawnIO.Modules 0.2.11 von github.com/namazso laden und prüfen"
                    },
                );
            } else if good {
                c.right(w - 235., y + 49., 191., "Lokal geprüft", 14., t.good, true);
            }
        }
        card(c, t, 24., 449., w - 48., 100.);
        c.rect(43., 470., 34., 34., 10., mix(p, t.paper, 0.16));
        c.center(43., 487., 34., "3", 16., p, true);
        c.left(
            93.,
            477.,
            w - 400.,
            "Messung   ·   Temperatur und Leistung",
            17.,
            t.ink,
            true,
        );
        let s = &self.data.extra;
        let info = if self.ryzen {
            if s.temperature_source.is_empty() && s.power_source.is_empty() {
                if !s.status.is_empty() {
                    s.status.clone()
                } else {
                    "Noch keine Messwerte. Quellen unter Sensoren prüfen.".into()
                }
            } else {
                let origin = |source: &str| {
                    if source.contains("Sensordienst") {
                        "Dienst"
                    } else if source.contains("PawnIO") {
                        "PawnIO"
                    } else {
                        "Windows / WMI"
                    }
                };
                let temp = s
                    .temp
                    .map(|v| format!("{} °C ({})", num(v, 1), origin(&s.temperature_source)))
                    .unwrap_or_else(|| "Temperatur fehlt".into());
                let power = s
                    .power
                    .map(|v| format!("{} W ({})", num(v, 1), origin(&s.power_source)))
                    .unwrap_or_else(|| "Leistung ausstehend".into());
                format!("{temp}   ·   {power}")
            }
        } else if ready {
            "Bereit. Die Messung startet erst beim Einschalten.".into()
        } else {
            "Die Messung bleibt bis zur Einrichtung ausgeschaltet.".into()
        };
        c.left(93., 503., w - 380., &info, 14., t.weak, false);
        c.left(
            93.,
            527.,
            w - 380.,
            if self.ryzen && !ready {
                "Zur Einrichtung bitte die Messung zuerst ausschalten."
            } else {
                "Für den nächsten Start unter Einstellungen speichern."
            },
            12.5,
            if self.ryzen && !ready { amber } else { t.weak },
            false,
        );
        if self.ryzen || ready && !busy {
            self.button(
                c,
                t,
                w - 264.,
                498.,
                220.,
                if self.ryzen {
                    "Messung ausschalten"
                } else {
                    "Messung einschalten"
                },
                true,
                Action::Ryzen,
                "Lokalen Sensorzugriff umschalten und Messquellen prüfen",
            );
        }
        card(c, t, 24., 561., w - 48., 102.);
        let state = self.setup.service;
        let running = matches!(state, crate::kanal::State::Running(_));
        let desc = match state {
            crate::kanal::State::Running(_) => "Dienst läuft. Zugriff bei eingeschalteter Messung.",
            crate::kanal::State::Stopped => {
                "Dienst angehalten. Status prüfen oder Windows neu starten."
            }
            crate::kanal::State::Unknown => "Dienststatus nicht lesbar. Bitte erneut prüfen.",
            crate::kanal::State::Missing if !ready => "Zuerst Modul und Treiber prüfen.",
            crate::kanal::State::Missing if !crate::dienst_setup::available() => {
                "Dieser Entwicklungsbuild enthält kein Dienstpaket."
            }
            crate::kanal::State::Missing => {
                "Bei verweigertem Direktzugriff hier den Dienst installieren."
            }
        };
        c.left(
            44.,
            586.,
            w - 355.,
            "Optionaler Windows-Sensordienst",
            17.,
            t.ink,
            true,
        );
        c.left(
            44.,
            612.,
            w - 355.,
            desc,
            14.,
            if running { t.good } else { t.weak },
            false,
        );
        c.left(
            44.,
            637.,
            w - 355.,
            "Automatischer Start als Lokales System   ·   Messung nur auf Anfrage",
            12.5,
            t.weak,
            false,
        );
        let add = !self.setup.managed;
        if self.setup.can_service(add) {
            self.button(
                c,
                t,
                w - 264.,
                611.,
                220.,
                if add {
                    "Dienst installieren …"
                } else {
                    "Dienst entfernen …"
                },
                add,
                Action::Setup(Job::Service(add)),
                "Windows-Installer erst nach Bestätigung öffnen. PawnIO bleibt unverändert.",
            );
        }
        let cancel = self.setup.cancellable();
        c.left(28.,687.,w-if cancel{211.}else{56.},if self.setup.message.is_empty(){"Nur „Von GitHub laden“ startet einen Download. Eine lokale Datei wird direkt geprüft."}else{self.setup.message},14.,if self.setup.warning{amber}else{blue},true);
        if cancel {
            self.button(
                c,
                t,
                w - 167.,
                687.,
                143.,
                "Abbrechen",
                false,
                Action::Setup(Job::Cancel),
                "Abruf oder Prüfung abbrechen",
            );
        }
        c.left(28.,720.,w-56.,"Der Treiber wirkt systemweit. Nur die signierte Ausgabe wählen und „Unrestricted“ ausgeschaltet lassen.",13.5,t.ink,true);
        c.left(28.,744.,w-56.,"Quelle   github.com/namazso   ·   PawnIO.Modules und PawnIO.Setup   ·   Anleitung und Rückkehr im Ordner Sensoren",13.,t.weak,false);
        764.
    }
}
