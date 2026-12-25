#!/bin/bash
# Spielt auf dem Mac ein ganzes Update durch: einmal richtig, einmal falsch signiert. Aufruf: pruefung/update-echt.sh <neuer Ordner>
# Schlüssel, Pakete und Server entstehen nur für diesen Lauf. Es geht keine Anfrage ins Internet.
cd "$(dirname "$0")/.." || exit 1
[ -e "$1" ] && { echo "Den Ordner $1 gibt es schon. Bitte einen neuen nehmen."; exit 1; }
mkdir -p "$1/web" "$1/schluessel"
d="$(cd "$1" && pwd)"
cli=ui/node_modules/@tauri-apps/cli/tauri.js
for k in echt fremd; do node "$cli" signer generate --ci -p "" -w "$d/schluessel/$k" > /dev/null || exit 1; done

# Programmpaket um die Entwicklungsfassung: <Ziel> <Version>
app() {
  mkdir -p "$1/Contents/MacOS"
  cp target/debug/buchhaltungspro "$1/Contents/MacOS/"
  cat > "$1/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>CFBundleExecutable</key><string>buchhaltungspro</string><key>CFBundleIdentifier</key><string>app.buchhaltungspro.pruefung</string><key>CFBundleName</key><string>Buchhaltungspro</string><key>CFBundlePackageType</key><string>APPL</string><key>CFBundleShortVersionString</key><string>$2</string></dict></plist>
PLIST
}
version() { /usr/bin/plutil -extract CFBundleShortVersionString raw -o - "$1/Contents/Info.plist"; }

python3 -u -m http.server 0 --bind 127.0.0.1 --directory "$d/web" > "$d/server.log" 2>&1 &
server=$!
trap 'kill $server 2>/dev/null' EXIT
for _ in $(seq 1 50); do port=$(sed -n 's/.*port \([0-9]*\).*/\1/p' "$d/server.log"); [ -n "$port" ] && break; sleep 0.1; done
[ -n "$port" ] || { echo "FEHLER Server startet nicht"; exit 1; }

app "$d/neu/Buchhaltungspro.app" 9.9.9
bad=0
for fall in gut falsch; do
  [ $fall = gut ] && { k=echt; text="Richtig signiert"; } || { k=fremd; text="Falsch signiert"; }
  TAURI_SIGNING_PRIVATE_KEY_PATH="$d/schluessel/$k" node herausgeben/update.mjs "$d/web/$fall" "$d/neu/Buchhaltungspro.app" - "http://127.0.0.1:$port/$fall" "$text" || exit 1
  alt="$d/$fall/Programme/Buchhaltungspro.app"; app "$alt" 0.2.0
  BP_PROGRAMM="$alt/Contents/MacOS/buchhaltungspro" BP_PRUEF_GITHUB=https://github.com/beispiel/buchhaltungspro BP_PRUEF_UPDATE="http://127.0.0.1:$port/$fall/latest.json" BP_PRUEF_SCHLUESSEL="$(cat "$d/schluessel/echt.pub")" \
    bash pruefung/lauf.sh update-echt "$d/$fall" 2>&1 | tee "$d/$fall.log"
  grep -q "ENDE ohne Fehler" "$d/$fall.log" || bad=1
  kopien=$(find "$d/$fall" -maxdepth 1 -name 'Stand-vor-Update-*.sqlite' | wc -l | tr -d ' ')
  [ $fall = gut ] && want="9.9.9 1" || want="0.2.0 0"
  if [ "$(version "$alt") $kopien" = "$want" ]; then echo "OK     $text: Version $(version "$alt"), Sicherungen davor: $kopien"; else echo "FEHLER $text: Version $(version "$alt"), Sicherungen: $kopien"; bad=1; fi
  # Die App auf der Platte startet mit denselben Daten
  "$alt/Contents/MacOS/buchhaltungspro" --data-dir "$d/$fall" --screenshot "$d/$fall/danach.png" --theme light > /dev/null 2>&1
  [ -s "$d/$fall/danach.png" ] && echo "OK     Danach startet die App mit ihren Daten" || { echo "FEHLER App startet danach nicht"; bad=1; }
done
# Abgeschaltet und am selben Tag: je Lauf nur die erlaubte tägliche und die eine Suche von Hand
n=$(grep -c "GET /gut/latest.json" "$d/server.log"); [ "$n" = 2 ] && echo "OK     Zwei Suchen, zwei Anfragen" || { echo "FEHLER $n Anfragen statt 2"; bad=1; }
[ $bad = 0 ] && echo "ENDE ohne Fehler" || echo "ENDE mit Fehlern"
exit $bad
