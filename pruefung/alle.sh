#!/bin/bash
# Alle Bedienprüfungen, auf Mac und Windows gleich. Aufruf: pruefung/alle.sh <neuer Ordner>
cd "$(dirname "$0")/.." || exit 1
# Reste eines früheren Laufs verfälschen das Ergebnis: alte Daten in der App, altes „ENDE ohne Fehler“ im Protokoll
[ -e "$1" ] && { echo "Den Ordner $1 gibt es schon. Bitte einen neuen nehmen."; exit 1; }
mkdir -p "$1"
run() { bash pruefung/lauf.sh "$1" "$2" "${@:4}" 2>&1 | tee "$3" | grep -E "FEHLER|ENDE|Texterkennung bereit" | sed "s/^/$1: /"; }
(run kernablauf "$1/kern" "$1/kernablauf.log"; run neustart "$1/kern" "$1/neustart.log") &
run rest "$1/rest" "$1/rest.log" &
run steuerstatus "$1/steuer" "$1/steuerstatus.log" --fresh &
run funktionen "$1/funk" "$1/funktionen.log" &
wait
run nachpruefung "$1/nach" "$1/nachpruefung.log" &
run zugang "$1/zugang" "$1/zugang.log" &
run onboarding "$1/start" "$1/onboarding.log" --fresh &
run befunde "$1/befunde" "$1/befunde.log" --fresh &
run rueckmeldung "$1/meldung" "$1/rueckmeldung.log" &
wait
run umstieg "$1/umstieg" "$1/umstieg.log" --fresh &
run umstieg-mehrere "$1/umstieg2" "$1/umstieg-mehrere.log" --fresh &
run hilfe "$1/hilfe" "$1/hilfe.log" &
run update "$1/update" "$1/update.log" &
run unlesbar "$1/unlesbar" "$1/unlesbar.log" &
wait
# Einstieg, Einstellungen und Rundgang für Firmen in Österreich und der Schweiz
run land "$1/land-at" "$1/land-at.log" --fresh --region AT &
run land "$1/land-ch" "$1/land-ch.log" --fresh --region CH &
wait
# Logo setzen, ersetzen, entfernen und fünf Bankkonten mit ihren Auszügen
run logo-bank "$1/logo-bank" "$1/logo-bank.log" --fresh --region DE
# Mit den Demo-Firmen beider Länder einmal durch den Monat, vom Beleg bis zur Steuerauswertung
run demo-land "$1/demo-at" "$1/demo-at.log" --fresh --region AT &
run demo-land "$1/demo-ch" "$1/demo-ch.log" --fresh --region CH &
wait
# AI-Zugriff mit einer nachgestellten AI-App: aus, an, Vorschläge prüfen, wieder aus
(bash pruefung/ai.sh "$1/ai" > "$1/ai.log" 2>&1; grep -E "FEHLER|Alle Teile" "$1/ai.log" | sed "s/^/ai: /") &
# Das eigene AI-Abo: ChatGPT, OpenRouter, Umstieg aus 0.3.0 und die Erweiterung für Claude
(bash pruefung/abo.sh "$1/abo" > "$1/abo.log" 2>&1; grep -E "FEHLER|Alle Wege" "$1/abo.log" | sed "s/^/abo: /") &
# Zählt die Anfragen vor und nach der Antwort auf „Darf die App von selbst suchen?“
(bash pruefung/update-frage.sh "$1/update-frage" > "$1/update-frage.log" 2>&1; grep -E "FEHLER|Alle Starte" "$1/update-frage.log" | sed "s/^/update-frage: /") &
# Das ganze Einspielen gibt es nur auf dem Mac, unter Windows übernimmt es das Installationsprogramm
more=""
if [ "$(uname)" = Darwin ]; then more=update-echt; bash pruefung/update-echt.sh "$1/update-echt" > "$1/update-echt.log" 2>&1; grep -E "FEHLER|ENDE" "$1/update-echt.log" | sed "s/^/update-echt: /"; fi
wait
bad=0
for s in kernablauf neustart rest nachpruefung onboarding befunde steuerstatus zugang funktionen rueckmeldung umstieg umstieg-mehrere hilfe update unlesbar land-at land-ch logo-bank demo-at demo-ch ai abo update-frage $more; do
  { grep -q "ENDE ohne Fehler" "$1/$s.log" && ! grep -qE "FEHLER|ENDE mit" "$1/$s.log"; } || { echo "NICHT bestanden: $s"; tail -5 "$1/$s.log"; bad=1; }
done
exit $bad
