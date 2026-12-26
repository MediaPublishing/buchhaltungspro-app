"""Spielt unter Windows ein ganzes Update durch: einmal falsch, einmal richtig signiert.
Eine veröffentlichte Version wird installiert und legt eine Buchhaltung an. Danach sucht dort eine Entwicklungsfassung,
denn nur sie nimmt Schlüssel und Adresse für Prüfungen an. Das Installationsprogramm der neuen Version ist das echte.
Gedacht für einen frischen Prüfrechner. Aufruf: windows_update.py <Setup> <Entwicklungsfassung.exe> <Ordner mit falsch/, gut/ und echt.pub> <Port> <Version des Setups>"""
import http.server
import os
import pathlib
import shutil
import sqlite3
import subprocess
import sys
import threading
import time

if os.environ.get("GITHUB_ACTIONS") != "true":
    sys.exit("Nur für den Prüfrechner gedacht.")

setup, entwicklung, web = (pathlib.Path(p).resolve() for p in sys.argv[1:4])
port = int(sys.argv[4])
von = sys.argv[5]
wurzel = pathlib.Path(__file__).resolve().parent
DIR = pathlib.Path(r"C:\Buchhaltungspro-Update")
EXE = DIR / "buchhaltungspro.exe"
ORT = pathlib.Path("update-pruefung").resolve()
DATEN = ORT / "daten"
DB = DATEN / "buchhaltungspro.sqlite"


def need(ok, what):
    print(("OK     " if ok else "FEHLER ") + what, flush=True)
    if not ok:
        sys.exit(1)


def ps(befehl):
    return subprocess.run(["powershell", "-NoProfile", "-Command", befehl], capture_output=True, text=True, errors="replace").stdout.strip()


def version():
    return ps(f"(Get-Item '{EXE}').VersionInfo.ProductVersion")


def bestand():
    c = sqlite3.connect(DB, timeout=20)
    try:
        return [c.execute(f"SELECT COUNT(*) FROM {t}").fetchone()[0] for t in ("companies", "documents", "entries", "contacts")] + list(c.execute("SELECT name, created FROM companies").fetchone())
    finally:
        c.close()


def laufende():
    return [int(p) for p in ps(f"Get-Process buchhaltungspro -ErrorAction SilentlyContinue | Where-Object {{ $_.Path -eq '{EXE}' }} | ForEach-Object {{ $_.Id }}").split()]


def kopien():
    return sorted(DATEN.glob("Stand-vor-Update-*.sqlite"))


ORT.mkdir()
subprocess.run([setup, "/S", f"/D={DIR}"], timeout=300, check=True)
alt = version()
need(alt.startswith(von), f"Veröffentlichte Version installiert: {alt}")
subprocess.run([EXE, "--data-dir", DATEN, "--screenshot", ORT / "vorher.png", "--theme", "light"], timeout=200, check=True)
c = sqlite3.connect(DB)
c.execute("INSERT OR REPLACE INTO settings(key, value) VALUES('updates_auto', 'nein')")
c.commit()
c.close()
vorher = bestand()
need(vorher[1] > 20, f"Sie hat eine Buchhaltung angelegt: {vorher}")

shutil.copy(entwicklung, EXE)
alt = version()
skript = ORT / "skript.js"
skript.write_text((wurzel / "helfer.js").read_text(encoding="utf-8") + (wurzel / "update-windows.js").read_text(encoding="utf-8"), encoding="utf-8")


class Still(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a):
        super().__init__(*a, directory=str(web))

    def log_message(self, *a):
        pass


server = http.server.ThreadingHTTPServer(("127.0.0.1", port), Still)
threading.Thread(target=server.serve_forever, daemon=True).start()


def start(fall):
    """Startet die App mit dem Skript und wartet, bis sie fertig oder beendet ist"""
    log = ORT / f"{fall}.log"
    env = {**os.environ, "BP_PRUEF_UPDATE": f"http://127.0.0.1:{port}/{fall}/latest.json", "BP_PRUEF_SCHLUESSEL": (web / "echt.pub").read_text().strip()}
    with open(log, "wb") as f:
        p = subprocess.Popen([EXE, "--data-dir", DATEN, "--script", skript, "--theme", "light"], stdout=f, stderr=subprocess.STDOUT, env=env)
    ende = time.time() + 240
    while time.time() < ende and p.poll() is None and "FERTIG" not in log.read_text(encoding="utf-8", errors="replace"):
        time.sleep(0.5)
    text = log.read_text(encoding="utf-8", errors="replace")
    print("       " + text.strip().replace("\n", "\n       "), flush=True)
    return p, text


p, text = start("falsch")
need("ABSAGE Die Signatur des Updates stimmt nicht" in text and p.poll() is None, "Falsch signiert: abgelehnt, die App läuft weiter")
subprocess.run(["taskkill", "/PID", str(p.pid)], check=True, capture_output=True)
p.wait(timeout=30)
need(version() == alt and not kopien(), "Falsch signiert: Version unverändert, keine Sicherung nötig")
need(bestand() == vorher, "Falsch signiert: Buchhaltung unverändert")

# Eine verbundene AI-App lässt dasselbe Programm im Hintergrund laufen und hielte die Datei fest
mcp = subprocess.Popen([EXE, "mcp", "--data-dir", DATEN], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
time.sleep(3)
need(mcp.poll() is None, "Der Zugang für eine AI-App läuft nebenher")
p, text = start("gut")
need("BEREIT" in text and "FERTIG" not in text and p.poll() == 0, "Richtig signiert: Die App beendet sich für das Installationsprogramm")
ende = time.time() + 180
while time.time() < ende and not (version().startswith("9.9.9") and laufende()):
    time.sleep(1)
need(version().startswith("9.9.9"), f"Die neue Version liegt am selben Ort: {version()}")
need(mcp.poll() is not None, "Der alte Zugang für die AI-App ist beendet")
neu = laufende()
need(len(neu) == 1, "Sie ist von selbst wieder gestartet")
time.sleep(10)
need(laufende() == neu, "Sie läuft weiter")
need(len(kopien()) == 1, "Eine Sicherung von vor dem Update liegt im Datenordner")
subprocess.run(["taskkill", "/PID", str(neu[0])], check=True, capture_output=True)
time.sleep(5)
need(bestand() == vorher, f"Alle Daten sind noch da: {bestand()}")
subprocess.run([EXE, "--data-dir", DATEN, "--screenshot", ORT / "nachher.png", "--theme", "light"], timeout=200, check=True)
need(bestand() == vorher and (ORT / "nachher.png").stat().st_size > 10000, "Die neue Version zeigt die alte Buchhaltung")
eintraege = ps(r"Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\* | Where-Object { $_.DisplayName -like 'Buchhaltungspro*' } | ForEach-Object { $_.DisplayVersion }").split()
need(eintraege == ["9.9.9"], f"Ein Eintrag unter den installierten Apps: {eintraege}")
print("ENDE ohne Fehler")
