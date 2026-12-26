#!/bin/bash
# Baut die Mac-App zum Weitergeben, signiert mit einer vorhandenen Developer ID und prüft sie.
# Ohne Profil endet der Lauf vor Apple: Es wird nichts hochgeladen.
#   herausgeben/mac.sh <neuer Ordner> "<Developer ID Application: …>"
#   herausgeben/mac.sh <neuer Ordner> "<Developer ID Application: …>" <notarytool-Profil>
set -euo pipefail
cd "$(dirname "$0")/.."
out="$1"; identity="$2"; profile="${3:-}"
[ -e "$out" ] && { echo "Den Ordner $out gibt es schon. Bitte einen neuen nehmen."; exit 1; }
mkdir -p "$out/dmg"
out="$(cd "$out" && pwd)"
version="$(plutil -extract version raw -o - tauri.conf.json)"
app="$out/dmg/Buchhaltungspro.app"
dmg="$out/Buchhaltungspro-$version-arm64.dmg"

# Sonst stehen Ordnernamen des Baurechners im fertigen Programm
export RUSTFLAGS="--remap-path-prefix=$HOME=bau"
APPLE_SIGNING_IDENTITY="$identity" ui/node_modules/.bin/tauri build --bundles app
ditto target/release/bundle/macos/Buchhaltungspro.app "$app"
codesign --verify --deep --strict "$app"
# Das Startprogramm für die Erweiterung in Claude muss dabei sein
[ -x "$app/Contents/MacOS/buchhaltungspro-start" ] || { echo "FEHLER Startprogramm für Claude fehlt"; exit 1; }
grep -qaF "$HOME" "$app/Contents/MacOS/"* && { echo "FEHLER Programm enthält lokale Ordnernamen"; exit 1; }
info="$(codesign -dv --verbose=4 "$app" 2>&1)"
for want in "Authority=Developer ID Application" "(runtime)" "Timestamp="; do
  grep -qF "$want" <<< "$info" || { echo "FEHLER Signatur ohne $want"; exit 1; }
done
echo "OK     App mit Developer ID, gehärteter Laufzeit und Zeitstempel signiert"

# Apple prüft die Datei auf Schadsoftware. Nur „Accepted“ zählt.
notarize() {
  xcrun notarytool submit "$1" --keychain-profile "$profile" --wait --timeout 30m --output-format json > "$2"
  [ "$(plutil -extract status raw -o - "$2")" = Accepted ] || { echo "FEHLER Apple hat abgelehnt, siehe $2"; exit 1; }
}
if [ -n "$profile" ]; then
  ditto -c -k --sequesterRsrc --keepParent "$app" "$out/einreichung.zip"
  notarize "$out/einreichung.zip" "$out/apple-app.json"
  xcrun stapler staple "$app"
fi

ln -s /Applications "$out/dmg/Programme"
hdiutil create -quiet -volname Buchhaltungspro -srcfolder "$out/dmg" -format UDZO "$dmg"
codesign --sign "$identity" --timestamp "$dmg"
codesign --verify --strict "$dmg"
echo "OK     Installationsdatei erstellt und signiert"

if [ -n "$profile" ]; then
  notarize "$dmg" "$out/apple-dmg.json"
  xcrun stapler staple "$dmg"
  xcrun stapler validate "$app"
  xcrun stapler validate "$dmg"
  spctl --assess --type execute --verbose "$app"
  spctl --assess --type open --context context:primary-signature --verbose "$dmg"
  echo "OK     Von Apple notarisiert"
else
  echo "HINWEIS Nicht notarisiert, noch nicht weitergeben"
fi
(cd "$out" && shasum -a 256 "$(basename "$dmg")" | tee SHA256SUMS.txt)
