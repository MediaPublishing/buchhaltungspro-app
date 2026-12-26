#!/bin/bash
# AI über das eigene Abo: ChatGPT und OpenRouter, der Umstieg aus 0.3.0 und die Erweiterung für Claude. Aufruf: pruefung/abo.sh <neuer Ordner>
# OpenAI, OpenRouter und den Browser spielt ein Skript auf diesem Rechner, den Schlüsselspeicher ersetzt der Arbeitsspeicher. Es geht nichts ins Internet.
cd "$(dirname "$0")/.." || exit 1
[ -e "$1" ] && { echo "Den Ordner $1 gibt es schon. Bitte einen neuen nehmen."; exit 1; }
mkdir -p "$1/abo" "$1/von-030" "$1/mit Claude"
d="$(cd "$1" && { pwd -W 2>/dev/null || pwd; })"
python="$(command -v python3 || command -v python)"
export PYTHONUTF8=1
unset BP_PRUEF_AI
lauf() { bash pruefung/lauf.sh "$1" "$2" 2>&1 | tee "$2/$3.log"; grep -q "ENDE ohne Fehler" "$2/$3.log"; }
# Ein Lauf mit eigenem nachgestellten Dienst
mit_dienst() {
  "$python" pruefung/ai-dienst.py "$2" & dienst=$!
  for _ in $(seq 100); do [ -f "$2/dienst.txt" ] && break; sleep 0.1; done
  BP_PRUEF_AI="$(cat "$2/dienst.txt")" lauf "$@"; r=$?
  kill $dienst 2>/dev/null
  return $r
}

(mit_dienst abo "$d/abo" abo & l=$!; wait $l; r=$?; "$python" pruefung/ai-dienst.py "$d/abo" pruefen-abo && exit $r) > "$d/abo.txt" 2>&1 & eins=$!
(
  lauf erweiterung "$d/mit Claude" mit || exit 1
  # Dieselbe Datenbank, dazu die Einträge, die 0.3.0 geschrieben hat
  cp "$d/mit Claude/buchhaltungspro.sqlite" "$d/von-030/"
  "$python" - "$d/von-030/buchhaltungspro.sqlite" <<'PY' || exit 1
import sqlite3, sys
c = sqlite3.connect(sys.argv[1])
c.execute("DELETE FROM settings WHERE key GLOB 'ki:*' OR key GLOB 'mcp:*' OR key='abo_erklaert'")
firma = c.execute("SELECT id FROM companies ORDER BY id LIMIT 1").fetchone()[0]
c.executemany("INSERT INTO settings(key, value) VALUES(?,?)", [("ki:anbieter", "openai"), ("ki:da:openai", "1"), ("ki:modell:openai", "gpt-6.2-sol"), (f"ki:ja:{firma}:openai:kategorien", "ja"), (f"ki:ja:{firma}:openai:chat", "ja"), (f"mcp:{firma}", "lesen")])
c.commit()
c.close()
PY
  mit_dienst abo-umstieg "$d/von-030" umstieg > "$d/umstieg.txt" 2>&1 & umstieg=$!
  bad=0
  BP_PRUEF_OHNE_CLAUDE=1 lauf erweiterung "$d/mit Claude" ohne || bad=1
  # Die Datei auspacken und so starten, wie ihr Manifest es verlangt
  "$python" pruefung/ai-app.py "$d/mit Claude/Claude-Erweiterung/Buchhaltungspro.mcpb" "$d/mit Claude" neu || bad=1
  wait $umstieg || bad=1
  cat "$d/umstieg.txt"
  exit $bad
) > "$d/claude.txt" 2>&1 & zwei=$!
bad=0
wait $eins || bad=1
wait $zwei || bad=1
cat "$d/abo.txt" "$d/claude.txt"
[ $bad = 0 ] && echo "Alle Wege: ENDE ohne Fehler" || echo "Alle Wege: ENDE mit Fehlern"
exit $bad
