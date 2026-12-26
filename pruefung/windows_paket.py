"""Prüft das fertige Windows-Paket: installieren, zweimal starten, Daten vergleichen, wieder entfernen.
Gedacht für einen frischen Prüfrechner, nicht für einen PC mit echten Daten."""
import hashlib
import os
import pathlib
import sqlite3
import subprocess
import sys
import time

from PIL import ImageGrab

if os.environ.get("GITHUB_ACTIONS") != "true":
    sys.exit("Nur für den Prüfrechner gedacht.")

OUT = pathlib.Path("out").resolve()
SETUP = OUT / "Buchhaltungspro-Setup.exe"
DIR = pathlib.Path(r"C:\Buchhaltungspro-Test")
EXE = DIR / "buchhaltungspro.exe"
DB = pathlib.Path(os.environ["APPDATA"]) / "app.buchhaltungspro.desktop" / "buchhaltungspro.sqlite"


def need(ok, what):
    print(("OK     " if ok else "FEHLER ") + what, flush=True)
    if not ok:
        sys.exit(1)


subprocess.run([SETUP, "/S", f"/D={DIR}"], timeout=300, check=True)
need(EXE.exists(), "installiert ohne Administratorrechte")
need((DIR / "buchhaltungspro-start.exe").exists(), "das Startprogramm für die Erweiterung in Claude liegt daneben")
menu = list((pathlib.Path(os.environ["APPDATA"]) / "Microsoft/Windows/Start Menu/Programs").rglob("Buchhaltungspro*.lnk"))
need(len(menu) == 1, "ein Eintrag im Startmenü")

for i in (1, 2):
    p = subprocess.Popen([EXE])
    begun = time.time()
    while not DB.exists() and p.poll() is None and time.time() - begun < 90:
        time.sleep(0.5)
    print(f"       Datenbank nach {time.time() - begun:.1f} s", flush=True)
    time.sleep(6)
    need(p.poll() is None, f"Start {i}: App läuft")
    title = subprocess.run(["tasklist", "/V", "/FO", "CSV", "/NH", "/FI", f"PID eq {p.pid}"], capture_output=True, text=True, errors="replace").stdout
    need('"Buchhaltungspro"' in title, f"Start {i}: Fenster ist offen")
    ImageGrab.grab().save(OUT / f"bildschirm-{i}.png")
    need(DB.exists(), f"Start {i}: Datenbank angelegt")
    subprocess.run(["taskkill", "/PID", str(p.pid)], check=True)
    need(p.wait(timeout=20) == 0, f"Start {i}: schließt sauber")

last = None
for i in (1, 2):
    r = subprocess.run([EXE, "--data-dir", OUT / "daten", "--screenshot", OUT / f"demo-{i}.png", "--theme", "light"], timeout=200)
    need(r.returncode == 0, f"Demo {i}: durchgelaufen")
    c = sqlite3.connect(OUT / "daten" / "buchhaltungspro.sqlite")
    now = [c.execute(f"SELECT COUNT(*) FROM {t}").fetchone()[0] for t in ("companies", "documents", "entries")] + [c.execute("SELECT created FROM companies").fetchone()[0]]
    c.close()
    print("       Firmen, Belege, Buchungen, angelegt:", *now)
    need(now[0] == 1 and now[1] > 20 and (last is None or now == last), f"Demo {i}: Bestand stimmt")
    last = now

subprocess.run([DIR / "uninstall.exe", "/S"], timeout=120, check=True)
time.sleep(8)
need(not EXE.exists(), "wieder entfernt")
need(DB.exists(), "eigene Daten bleiben beim Entfernen erhalten")
print("SHA-256", hashlib.sha256(SETUP.read_bytes()).hexdigest())
print("ENDE ohne Fehler")
