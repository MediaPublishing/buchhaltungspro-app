#!/bin/bash
# Bilder für Firmen in Österreich und der Schweiz: hell und dunkel, groß und schmal. Aufruf: pruefung/bilder-land.sh <neuer Ordner>
cd "$(dirname "$0")/.." || exit 1
[ -e "$1" ] && { echo "Den Ordner $1 gibt es schon. Bitte einen neuen nehmen."; exit 1; }
mkdir -p "$1/daten"
bild() { # Land, Ansicht, Farbschema, Größe
  local n="$1-$2-$3-$4" d="$OUT/daten/$1-$2-$3-$4"
  mkdir -p "$d"
  { cat pruefung/helfer.js; echo "const BILD = '$2'"; cat pruefung/bilder/land.js; } > "$d/skript.js"
  BP_HOME="$PWD/$d" BP_PRUEF_SCHLUESSEL=" " ./target/debug/buchhaltungspro --script "$d/skript.js" --data-dir "$d" --screenshot "$OUT/$n.png" --fresh --region "$1" --theme "$3" --size "$4" > "$d/lauf.log" 2>&1
  grep -q "ENDE ohne Fehler" "$d/lauf.log" && [ -s "$OUT/$n.png" ] || echo "FEHLT: $n"
}
OUT="$1"
for v in einstieg steuer einstellungen uebersicht umsatzsteuer kasse; do
  for t in light dark; do
    bild AT "$v" "$t" 1440x900 & bild CH "$v" "$t" 1440x900 & bild AT "$v" "$t" 1040x660 & bild CH "$v" "$t" 1040x660 & wait
  done
done
echo "Bilder: $(ls "$OUT"/*.png | wc -l)"
