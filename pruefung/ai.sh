#!/bin/bash
# AI-Zugriff von Anfang bis Ende: aus, eingeschaltet, Vorschläge prüfen, wieder aus. Aufruf: pruefung/ai.sh <neuer Ordner>
# Die AI-App spielt ein Skript. Es geht nichts ins Internet und an keinen Anbieter.
cd "$(dirname "$0")/.." || exit 1
[ -e "$1" ] && { echo "Den Ordner $1 gibt es schon. Bitte einen neuen nehmen."; exit 1; }
mkdir -p "$1/Gewählter Ordner/März"
d="$(cd "$1" && pwd)"
cp pruefung/muster/Papier.pdf "$d/Gewählter Ordner/März/"
echo "keine Rechnung" > "$d/Gewählter Ordner/notiz.txt"
echo "kaputt" > "$d/Gewählter Ordner/kaputt.pdf"
python="$(command -v python3 || command -v python)"
programm="${BP_PROGRAMM:-$PWD/target/debug/buchhaltungspro}"
# Unter Windows startet Python nur den vollständigen Namen
[ -f "$programm.exe" ] && programm="$programm.exe"
export PYTHONUTF8=1
bad=0
lauf() { bash pruefung/lauf.sh "ai/$1" "$d" 2>&1 | tee "$d/$1.log"; grep -q "ENDE ohne Fehler" "$d/$1.log" || bad=1; }
app() { "$python" pruefung/ai-app.py "$programm" "$d" "$1" 2>&1 || bad=1; }
lauf anfang
app zu
lauf ein
app an
app neu
# Diese Verbindung steht schon, wenn der Mensch in „pruefen“ ausschaltet
"$python" pruefung/ai-app.py "$programm" "$d" wechsel > "$d/wechsel.log" 2>&1 & steht=$!
lauf pruefen
wait $steht || bad=1
cat "$d/wechsel.log"
app zu
# Der Anbieter direkt in der App, mit einem nachgestellten Dienst auf diesem Rechner
bash pruefung/ki.sh "$d/ki" || bad=1
[ $bad = 0 ] && echo "Alle Teile: ENDE ohne Fehler" || echo "Alle Teile: ENDE mit Fehlern"
exit $bad
