#!/bin/bash
# Bedienprüfung: startet die Entwicklungsfassung mit einem Prüfskript.
# Aufruf: pruefung/lauf.sh <skript ohne .js> <Datenordner> [weitere Schalter]
# Das Skript „onboarding“ braucht den Schalter --fresh: Start ohne Demo-Firma.
cd "$(dirname "$0")/.." || exit 1
mkdir -p "$2" "$(dirname "$2/$1")"
cat pruefung/helfer.js "pruefung/$1.js" > "$2/$1-gesamt.js"
# Cloud-Ordner nur nachgestellt, die echten bleiben unberührt
mkdir -p "$2/Benutzer"
# Vollständiger Pfad, unter Windows in dessen Schreibweise: die App nimmt nur solche Sicherungsorte an
export BP_HOME="$(cd "$2/Benutzer" && { pwd -W 2>/dev/null || pwd; })"
mkdir -p "$BP_HOME/Library/Mobile Documents/com~apple~CloudDocs" "$BP_HOME/Library/CloudStorage/GoogleDrive-demo@example.org/Meine Ablage"
# Der gewählte Belegordner enthält genau einen Beleg
if [ "$1" = funktionen ]; then mkdir -p "$2/Gewählter Ordner"; cp pruefung/muster/Papier.pdf "$2/Gewählter Ordner/"; fi
./target/debug/buchhaltungspro --script "$2/$1-gesamt.js" --data-dir "$2" --screenshot "$2/$1.png" --theme light "${@:3}"
