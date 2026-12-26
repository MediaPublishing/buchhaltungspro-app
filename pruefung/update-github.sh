#!/bin/bash
# Prüft auf dem Mac, was die App nach einer echten Suche bei GitHub sagt. Aufruf: pruefung/update-github.sh <neuer Ordner>
# Stellt eine Anfrage an GitHub, ohne Angaben aus der Buchhaltung. Gehört deshalb nicht zu alle.sh.
cd "$(dirname "$0")/.." || exit 1
[ -e "$1" ] && { echo "Den Ordner $1 gibt es schon. Bitte einen neuen nehmen."; exit 1; }
app="$1/Programme/Buchhaltungspro.app"
mkdir -p "$app/Contents/MacOS"
cp "${BP_PROGRAMM:-target/debug/buchhaltungspro}" "$app/Contents/MacOS/buchhaltungspro"
schluessel="$(python3 -I -c 'import json; print(json.load(open("tauri.conf.json"))["plugins"]["updater"]["pubkey"])')"
BP_PROGRAMM="$app/Contents/MacOS/buchhaltungspro" BP_PRUEF_SCHLUESSEL="$schluessel" bash pruefung/lauf.sh update-github "$1/Daten"
