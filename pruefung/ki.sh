#!/bin/bash
# AI-Anbieter direkt in der App: Schlüssel, Modelle, Zustimmung, Konten, Spalten und Chat. Aufruf: pruefung/ki.sh <neuer Ordner>
# Alle vier Anbieter spielt ein Skript auf diesem Rechner, den Schlüsselspeicher ersetzt der Arbeitsspeicher. Es geht nichts ins Internet.
cd "$(dirname "$0")/.." || exit 1
[ -e "$1" ] && { echo "Den Ordner $1 gibt es schon. Bitte einen neuen nehmen."; exit 1; }
mkdir -p "$1/Gewählter Ordner"
d="$(cd "$1" && { pwd -W 2>/dev/null || pwd; })"
cp pruefung/muster/Papier.pdf "$d/Gewählter Ordner/"
python="$(command -v python3 || command -v python)"
export PYTHONUTF8=1
"$python" pruefung/ai-dienst.py "$d" & dienst=$!
trap 'kill $dienst 2>/dev/null' EXIT
for _ in $(seq 100); do [ -f "$d/dienst.txt" ] && break; sleep 0.1; done
export BP_PRUEF_AI="$(cat "$d/dienst.txt")"
bad=0
bash pruefung/lauf.sh ki "$d" 2>&1 | tee "$d/ki.log"
grep -q "ENDE ohne Fehler" "$d/ki.log" || bad=1
"$python" pruefung/ai-dienst.py "$d" pruefen || bad=1
exit $bad
