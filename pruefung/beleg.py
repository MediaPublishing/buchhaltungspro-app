"""Führt die Prüfungen aus, sichert deren Ausgaben und schreibt den Nachweis nur bei Erfolg als bestanden."""
import datetime
import hashlib
import json
import pathlib
import subprocess
import sys

APP = pathlib.Path(__file__).resolve().parent.parent
OUT = APP / "belege"
OUT.mkdir(exist_ok=True)
stamp = datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
data = f"target/pruefung/beleg-{stamp}"

# Name, Art, geprüfte Datei, Befehl, Text, der in der Ausgabe stehen muss
RUNS = [
    ("tests", "test", "recognition/tests/kernablauf.rs", ["cargo", "test", "--workspace"], "test result: ok. 7 passed; 0 failed"),
    ("kernablauf", "test", "pruefung/kernablauf.js", ["bash", "pruefung/lauf.sh", "kernablauf", data], "ENDE ohne Fehler"),
    ("neustart", "test", "pruefung/neustart.js", ["bash", "pruefung/lauf.sh", "neustart", data], "ENDE ohne Fehler"),
    ("rest", "test", "pruefung/rest.js", ["bash", "pruefung/lauf.sh", "rest", data + "-rest"], "ENDE ohne Fehler"),
    ("fertige-app", "test", "Buchhaltungspro.app/Contents/Info.plist", ["bash", "pruefung/fertige-app.sh", data + "-app"], "OK: Bestand nach dem Neustart gleich"),
]


def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


checks, ok = [], True
for name, kind, target, cmd, must in RUNS:
    r = subprocess.run(cmd, cwd=APP, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    log = OUT / f"{name}.log"
    log.write_text(r.stdout)
    good = r.returncode == 0 and must in r.stdout and "FEHLER" not in r.stdout
    ok &= good
    print(name, "bestanden" if good else "NICHT bestanden", "exit", r.returncode)
    checks.append({"kind": kind, "status": "pass" if good else "fail", "target": str(APP / target), "command": " ".join(cmd), "exit_code": r.returncode, "output_path": str(log), "output_sha256": sha(log)})

files = sorted({c["target"] for c in checks} | {str(APP / p) for p in ("core/src/datev.rs", "core/src/matching.rs", "core/src/reports.rs", "ui/dist/index.html", "README.md")})
receipt = {
    "schema": "task-complete-evidence/v1",
    "cwd": str(APP),
    "checked_at": datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds"),
    "status": "pass" if ok else "fail",
    "summary": "Buchhaltungspro als Mac-App: automatische Tests (Steuer, Soll/Haben, Zahlungsabgleich, DATEV-Export), Kernablauf 1 bis 5 in der Entwicklungsfassung per Skript bedient, Neustart mit gleichen Daten, fertige App zweimal über macOS gestartet. "
    "Nicht geprüft: DATEV-Format gegen die offizielle Beschreibung, Konten und Kennzahlen für 2027, andere Macs.",
    "artifacts": [{"path": f, "sha256": sha(pathlib.Path(f))} for f in files],
    "checks": checks,
}
(OUT / "receipt.json").write_text(json.dumps(receipt, ensure_ascii=False, indent=2))
sys.exit(0 if ok else 1)
