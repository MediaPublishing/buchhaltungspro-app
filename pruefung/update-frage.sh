#!/bin/bash
# Fragt die App vor der ersten Suche nach Updates? Ein Server auf diesem Rechner zählt jede Anfrage. Aufruf: pruefung/update-frage.sh <neuer Ordner>
# Es geht nichts ins Internet, und es entsteht kein Schlüssel: Zum Suchen genügt ein Platzhalter, eingespielt wird hier nichts.
cd "$(dirname "$0")/.." || exit 1
[ -e "$1" ] && { echo "Den Ordner $1 gibt es schon. Bitte einen neuen nehmen."; exit 1; }
mkdir -p "$1/web"
d="$(cd "$1" && pwd)"

# Auf dem Mac bekommt nur ein Programmpaket Updates
programm=target/debug/buchhaltungspro
if [ "$(uname)" = Darwin ]; then
  p="$d/Programme/Buchhaltungspro.app/Contents"; mkdir -p "$p/MacOS"; cp "$programm" "$p/MacOS/"; programm="$p/MacOS/buchhaltungspro"
  cat > "$p/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>CFBundleExecutable</key><string>buchhaltungspro</string><key>CFBundleIdentifier</key><string>app.buchhaltungspro.pruefung</string><key>CFBundleName</key><string>Buchhaltungspro</string><key>CFBundlePackageType</key><string>APPL</string><key>CFBundleShortVersionString</key><string>0.2.0</string></dict></plist>
PLIST
fi

for w in ja nein alt ohne; do
  mkdir -p "$d/web/$w"
  cat > "$d/web/$w/latest.json" <<JSON
{ "version": "9.9.9", "notes": "Nur zum Zählen", "platforms": { "darwin-aarch64": { "url": "http://127.0.0.1:9/x", "signature": "x" }, "darwin-x86_64": { "url": "http://127.0.0.1:9/x", "signature": "x" }, "windows-x86_64": { "url": "http://127.0.0.1:9/x", "signature": "x" } } }
JSON
done
python="$(command -v python3 || command -v python)"
"$python" -u -m http.server 0 --bind 127.0.0.1 --directory "$d/web" > "$d/server.log" 2>&1 &
server=$!
trap 'kill $server 2>/dev/null' EXIT
for _ in $(seq 1 50); do port=$(sed -n 's/.*port \([0-9]*\).*/\1/p' "$d/server.log"); [ -n "$port" ] && break; sleep 0.1; done
[ -n "$port" ] || { echo "FEHLER Server startet nicht"; exit 1; }

# Ein Start: <Datenordner> <Skript> <Anfragen, die der Server danach insgesamt gesehen hat> [weitere Schalter]
start() {
  BP_PROGRAMM="$programm" BP_PRUEF_GITHUB=https://github.com/beispiel/buchhaltungspro BP_PRUEF_UPDATE="${adresse-http://127.0.0.1:$port/$1/latest.json}" BP_PRUEF_SCHLUESSEL="${schluessel-Platzhalter}" \
    bash pruefung/lauf.sh "frage/$2" "$d/$1" "${@:4}" > "$d/$1-$2.log" 2>&1
  { echo "--- $1: $2"; cat "$d/$1-$2.log"; } >> "$d/$1.log"
  grep -q "ENDE ohne Fehler" "$d/$1-$2.log" || echo "FEHLER $1: $2 lief nicht durch" >> "$d/$1.log"
  n=$(grep -c "GET /$1/" "$d/server.log")
  [ "$n" = "$3" ] && echo "OK     $1: nach $2 insgesamt $n Anfragen" >> "$d/$1.log" || echo "FEHLER $1: nach $2 $n Anfragen statt $3" >> "$d/$1.log"
}
(start ja schliessen 0; start ja ja 1; start ja ja-danach 1) &
a=$!
(start nein einrichtung 0 --fresh; start nein nein-danach 1) &
b=$!
# Diese Buchhaltung hat 0.1.0 selbst angelegt. Nur mit der Kopie arbeiten.
mkdir -p "$d/alt"; cp recognition/tests/daten/version4.sqlite "$d/alt/buchhaltungspro.sqlite"
(start alt alt 1; start alt schliessen 1) &
c=$!
(schluessel=; start ohne ohne 0; unset schluessel; adresse=; start ohne ohne 0) &
e=$!
wait $a $b $c $e

cat "$d/ja.log" "$d/nein.log" "$d/alt.log" "$d/ohne.log"
! grep -q "FEHLER\|ENDE mit" "$d/ja.log" "$d/nein.log" "$d/alt.log" "$d/ohne.log" && echo "Alle Starte: ENDE ohne Fehler" && exit 0
echo "Alle Starte: ENDE mit Fehlern"
exit 1
