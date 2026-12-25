#!/bin/bash
# Bilder der wichtigsten Ansichten. Aufruf: pruefung/bilder.sh <Ordner>
cd "$(dirname "$0")/.." || exit 1
mkdir -p "$1"
pic() { ./target/debug/buchhaltungspro --screenshot "$1/bild-$2.png" "${@:3}" ; [ -s "$1/bild-$2.png" ] || echo "kein Bild: $2"; }
# Je drei gleichzeitig
for v in home inbox tasks; do pic "$1" "$v-hell" --view "$v" --theme light & done; wait
for v in reports settings; do pic "$1" "$v-hell" --view "$v" --theme light & done; wait
pic "$1" inbox-dunkel --view inbox --theme dark
pic "$1" home-dunkel --view home --theme dark
pic "$1" inbox-klein --view inbox --theme light --size 1040x660
pic "$1" start --fresh --theme light
[ "$(ls "$1"/bild-*.png | wc -l)" -eq 9 ]
