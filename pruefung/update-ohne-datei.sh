#!/bin/bash
# Prüft auf dem Mac, was die App sagt, solange im Release „updates“ keine Datei liegt. Aufruf: pruefung/update-ohne-datei.sh <neuer Ordner>
# Stellt zwei echte Anfragen an GitHub, ohne Angaben aus der Buchhaltung. Gehört deshalb nicht zu alle.sh.
cd "$(dirname "$0")/.." || exit 1
[ -e "$1" ] && { echo "Den Ordner $1 gibt es schon. Bitte einen neuen nehmen."; exit 1; }
app="$1/Programme/Buchhaltungspro.app"
mkdir -p "$app/Contents/MacOS"
cp target/debug/buchhaltungspro "$app/Contents/MacOS/"
schluessel="$(python3 -I -c 'import json; print(json.load(open("tauri.conf.json"))["plugins"]["updater"]["pubkey"])')"
BP_PROGRAMM="$app/Contents/MacOS/buchhaltungspro" BP_PRUEF_SCHLUESSEL="$schluessel" bash pruefung/lauf.sh update-ohne-datei "$1/Daten"
