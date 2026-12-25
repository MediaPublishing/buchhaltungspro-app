#!/bin/bash
# Startet die fertige App zweimal über macOS, mit eigenem Datenordner, und vergleicht den Bestand.
# Ein leerer Ordner bleibt ohne Firma, bis jemand den Einstieg durchläuft. Mit vorhandener Datenbank muss alles erhalten bleiben.
# Aufruf: pruefung/fertige-app.sh <Datenordner>
cd "$(dirname "$0")/.." || exit 1
mkdir -p "$1"
d="$(cd "$1" && pwd)"; app="$PWD/Buchhaltungspro.app"; db="$d/buchhaltungspro.sqlite"
codesign --verify --deep --strict "$app" || exit 1
echo "Signatur gültig (lokal, ohne Apple-Freigabe)"
file -b "$app/Contents/MacOS/buchhaltungspro"
shasum -a 256 "$app/Contents/MacOS/buchhaltungspro"
q="SELECT (SELECT COUNT(*) FROM companies)||' Firma, '||(SELECT COUNT(*) FROM documents)||' Belege, '||(SELECT COUNT(*) FROM entries)||' Buchungen, angelegt '||COALESCE((SELECT created FROM companies LIMIT 1),'noch nie')"
before=""
for i in 1 2; do
  open -g -n "$app" --args --data-dir "$d" || exit 1
  for _ in $(seq 1 90); do n=$(sqlite3 "$db" "SELECT COUNT(*) FROM companies" 2>/dev/null); [ -n "$n" ] && break; sleep 1; done
  sleep 2
  pid=$(pgrep -f "MacOS/buchhaltungspro --data-dir $d"); [ -n "$pid" ] || { echo "FEHLER: App läuft nicht"; exit 1; }
  now=$(sqlite3 "$db" "$q"); echo "Start $i: App läuft, $now"
  kill "$pid"; sleep 2
  [ -n "$now" ] || { echo "FEHLER: keine Daten"; exit 1; }
  [ $i = 2 ] && [ "$now" != "$before" ] && { echo "FEHLER: Daten verändert"; exit 1; }
  before="$now"
done
echo "OK: Bestand nach dem Neustart gleich"
