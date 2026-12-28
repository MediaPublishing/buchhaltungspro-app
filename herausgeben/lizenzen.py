"""Erzeugt DRITTANBIETER.md neu: alle Bibliotheken der App mit Lizenz und Lizenztext, für alle Systeme.
Aufruf im Projektordner: python3 herausgeben/lizenzen.py
Liest nur, was `cargo fetch` und `npm ci` schon geladen haben. Eine Lizenz, die nicht zu GPL-3.0 passt oder hier fehlt, beendet das Skript mit einem Fehler."""
import json
import pathlib
import re
import subprocess
import sys

# Freizügige Lizenzen und die MPL-2.0. Sie lassen sich mit GPL-3.0 verbinden. Eine neue kommt erst nach eigener Prüfung dazu.
PASST = {"0BSD", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-1-Clause", "BSD-2-Clause", "BSD-3-Clause", "BSL-1.0", "CC0-1.0", "CDLA-Permissive-2.0", "ISC", "MIT", "MIT-0", "MPL-2.0", "NCSA", "Unicode-3.0", "Unicode-DFS-2016", "Unlicense", "Zlib", "bzip2-1.0.6"}
DATEI = re.compile(r"^(licen[cs]e|copying|copyright|notice|unlicense)", re.I)


def passt(lizenz):
    """Von einer Auswahl muss eine Lizenz passen, von einer Aufzählung jede"""
    s = lizenz.replace("/", " OR ")
    while (t := re.sub(r"\(([^()]*)\)", lambda m: "MIT" if passt(m[1]) else "nein", s)) != s:
        s = t
    return any(all(x.strip() in PASST for x in o.split(" AND ")) for o in s.split(" OR "))


def texte(ordner):
    """Lizenzdateien eines Pakets, ohne Leerraum an den Zeilenenden"""
    for p in sorted(ordner.iterdir()):
        if p.is_file() and DATEI.match(p.name) and p.suffix.lower() not in (".html", ".json", ".toml", ".rs", ".spdx"):
            t = "\n".join(z.rstrip() for z in p.read_text(encoding="utf-8", errors="replace").replace("\f", "").splitlines()).strip("\n")
            if len(t) > 100:
                yield t


meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", "--offline"], capture_output=True, check=True, text=True).stdout)
rust = sorted((p for p in meta["packages"] if p["source"]), key=lambda p: (p["name"], p["version"]))
module = pathlib.Path("ui/node_modules")
offen, npm = list(json.loads(pathlib.Path("ui/package.json").read_text(encoding="utf-8"))["dependencies"]), {}
while offen:
    n = offen.pop()
    if n not in npm:
        npm[n] = json.loads((module / n / "package.json").read_text(encoding="utf-8"))
        offen += npm[n].get("dependencies", {})

pakete = [(f"{p['name']} {p['version']}", p["license"] or "", pathlib.Path(p["manifest_path"]).parent) for p in rust] + [(f"{n} {p['version']}", p["license"], module / n) for n, p in npm.items()]
schlecht = [f"{n}: {l or 'ohne Angabe'}" for n, l, _ in pakete if not passt(l)]
if schlecht:
    sys.exit("Diese Lizenzen passen nicht oder sind neu:\n" + "\n".join(schlecht))
gruppen, ohne = {}, []
for name, _, ordner in sorted(pakete):
    l = list(dict.fromkeys(texte(ordner)))
    if not l:
        ohne.append(name)
    for t in l:
        gruppen.setdefault(t, []).append(name)

tabelle = "| Paket | Version | Lizenz |\n|---|---|---|\n"
aus = ["# Bibliotheken von Drittanbietern", "Diese Bibliotheken stecken in der App oder werden zum Bauen und Prüfen gebraucht. Die Liste umfasst alle Systeme, für die Rust-Pakete eingetragen sind.",
       "## Schweizer Kontenrahmen", "Aufbau und Nummern der Schweizer Konten folgen dem [Schulkontenrahmen KMU](https://www.kmu.admin.ch/dam/de/sd-web/Q2HAXEngBfiW/schulkontenrahmen-kmu.pdf) von Mattle, Helbling und Pfaff. Hauptwerk: Helbling, Schweizer Kontenrahmen KMU, 2. Auflage 2023, ISBN 978-3-286-51076-0. Die Bezeichnungen in der App sind eigene Kurzformen, die Auswahl der Konten ist gekürzt und um übliche Konten ergänzt.",
       "## Rust", tabelle + "\n".join(f"| {'[' + p['name'] + '](' + p['repository'] + ')' if p.get('repository') else p['name']} | {p['version']} | {p['license']} |" for p in rust),
       "## Oberfläche", tabelle + "\n".join(f"| {n} | {p['version']} | {p['license']} |" for n, p in sorted(npm.items())),
       "## Ohne eigene Lizenzdatei im Paket", ", ".join(ohne) + ". Es gilt die oben genannte Lizenz, der Text steht im verlinkten Projekt.",
       "## Lizenztexte", *(f"**{', '.join(n)}**\n\n" + "\n".join("    " + z for z in t.split("\n")) for t, n in sorted(gruppen.items(), key=lambda g: (g[1][0], g[0])))]
pathlib.Path("DRITTANBIETER.md").write_text("\n\n".join(aus) + "\n", encoding="utf-8")
print(f"{len(rust)} Rust-Pakete, {len(npm)} für die Oberfläche, {len(gruppen)} Lizenztexte, {len(ohne)} ohne eigene Datei. Alle Lizenzen passen zu GPL-3.0.")
