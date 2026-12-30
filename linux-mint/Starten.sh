#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail
umask 077
cd -- "$(dirname -- "${BASH_SOURCE[0]}")"
hinweis() {
    printf '%s\n' "$1" >&2
    if [[ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]] && command -v zenity >/dev/null; then
        zenity --error --title="SaarOSS System Monitor" --text="$1" || true
    fi
    exit 1
}
[[ "$(uname -s)" == Linux && "$(uname -m)" == x86_64 ]] || hinweis "Bitte unter Linux Mint x86_64 starten."
[[ "$EUID" != 0 ]] || hinweis "Bitte als normaler Benutzer starten."
sha256sum --status -c SHA256SUMS.txt || hinweis "Die Paketprüfung ist fehlgeschlagen. Bitte das Originalpaket erneut entpacken."
modus="${1:-start}"
case "$modus" in
    start|--selbsttest|--neu-bauen) ;;
    *) hinweis "Mögliche Aufrufe sind ./Starten.sh, ./Starten.sh --selbsttest oder ./Starten.sh --neu-bauen." ;;
esac
basis="${XDG_CACHE_HOME:-$HOME/.cache}/SaarOSS/SystemMonitor"
mkdir -p -- "$basis"
kennung="$(sha256sum SHA256SUMS.txt | cut -d ' ' -f1)"
ziel="$basis/1.6.0-RC1-$kennung"
if [[ ! -x "$ziel/SaarOSS-System-Monitor" || "$modus" == --neu-bauen ]]; then
    command -v rustc >/dev/null && command -v cc >/dev/null || hinweis "Für den ersten Start werden Rust und der Linker benötigt. Unter Mint 22 im Terminal ausführen
sudo apt install rustc build-essential"
    temp="$(mktemp -d "$basis/bau.XXXXXXXX")"
    trap 'if [[ -n "${temp:-}" && "$temp" == "$basis"/bau.* ]]; then rm -f -- "$temp/pruefen" "$temp/SaarOSS-System-Monitor" "$temp/EXE.sha256"; rmdir -- "$temp" 2>/dev/null || true; fi' EXIT
    libs=(-Clink-arg=-l:libgtk-3.so.0 -Clink-arg=-l:libgdk-3.so.0 -Clink-arg=-l:libcairo.so.2 -Clink-arg=-l:libgobject-2.0.so.0 -Clink-arg=-l:libglib-2.0.so.0)
    echo "Lokaler Test und Neubau mit $(rustc --version)"
    rustc --edition=2021 Quellcode/main.rs --test "${libs[@]}" -o "$temp/pruefen" || hinweis "Testbau fehlgeschlagen. Bitte Terminalausgabe prüfen."
    "$temp/pruefen" --test-threads=1 || hinweis "Mindestens ein Test ist fehlgeschlagen."
    rustc --edition=2021 -C opt-level=3 -C strip=symbols Quellcode/main.rs "${libs[@]}" -o "$temp/SaarOSS-System-Monitor" || hinweis "Neubau fehlgeschlagen."
    "$temp/SaarOSS-System-Monitor" --selbsttest || hinweis "Live-Selbsttest fehlgeschlagen. Die bisherige Ausgabe bleibt erhalten."
    (cd -- "$temp" && sha256sum SaarOSS-System-Monitor > EXE.sha256)
    rm -f -- "$temp/pruefen"
    if [[ -d "$ziel" ]]; then
        backup="$ziel-vorher-$(date +%Y%m%d-%H%M%S)-$$"
        mv -T -- "$ziel" "$backup"
        if ! mv -T -- "$temp" "$ziel"; then
            mv -T -- "$backup" "$ziel"
            hinweis "Die neue Ausgabe konnte nicht übernommen werden."
        fi
        printf 'Vorige Ausgabe liegt unter %s\n' "$backup"
    else
        mv -T -- "$temp" "$ziel"
    fi
    temp=""
fi
(cd -- "$ziel" && sha256sum --status -c EXE.sha256) || hinweis "Lokale Programmdatei stimmt nicht mehr. Bitte ./Starten.sh --neu-bauen nutzen."
if [[ "$modus" == --selbsttest ]]; then
    "$ziel/SaarOSS-System-Monitor" --selbsttest
    echo "Selbsttest bestanden."
else
    exec "$ziel/SaarOSS-System-Monitor"
fi
