#!/bin/bash
# Bilder vom Logo in den Einstellungen, auf der Rechnung und von fünf und acht Bankkonten, groß und schmal. Aufruf: pruefung/bilder-logo-bank.sh <neuer Ordner>
cd "$(dirname "$0")/.." || exit 1
[ -e "$1" ] && { echo "Den Ordner $1 gibt es schon. Bitte einen neuen nehmen."; exit 1; }
mkdir -p "$1/daten"
bild() { # Ansicht, Farbschema, Größe
  local n="$1-$2-$3" d="$OUT/daten/$1-$2-$3"
  mkdir -p "$d"
  { cat pruefung/helfer.js; echo "const BILD = '$1'"; cat pruefung/bilder/logo-bank.js; } > "$d/skript.js"
  BP_HOME="$PWD/$d" BP_PRUEF_SCHLUESSEL=" " ./target/debug/buchhaltungspro --script "$d/skript.js" --data-dir "$d" --screenshot "$OUT/$n.png" --fresh --region DE --theme "$2" --size "$3" > "$d/lauf.log" 2>&1
  grep -q "ENDE ohne Fehler" "$d/lauf.log" && [ -s "$OUT/$n.png" ] || { echo "FEHLT: $n"; tail -3 "$d/lauf.log"; }
}
OUT="$1"
bild bank-5 light 1440x900 & bild bank-8 light 1440x900 & bild bank-5 light 1040x660 & bild bank-8 light 1040x660 & wait
bild logo light 1440x900 & bild logo dark 1040x660 & bild logo-leer light 1040x660 & bild rechnung light 1440x900 & wait
echo "Bilder: $(ls "$OUT"/*.png | wc -l)"
