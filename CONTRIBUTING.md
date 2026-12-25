# Mitmachen

Schön, dass du helfen willst.

- **Fehler und Ideen:** Lege ein [Issue](../../issues/new/choose) an. Bitte nie mit echten Belegen, Kundennamen, Kontonummern oder deiner Datenbank. Die Demo-Firma reicht fast immer, um etwas zu zeigen.
- **Fachliche Korrekturen:** Falsches Konto, falsche Kennzahl, falscher Steuerschlüssel? Nenne bitte die Quelle, zum Beispiel den amtlichen Vordruck. Diese Hinweise helfen am meisten.
- **Sicherheitslücken:** Bitte nicht öffentlich, siehe [SECURITY.md](SECURITY.md).
- **Größere Änderungen:** Sprich sie vorher in einem Issue ab.

## Ablauf für Änderungen am Code

1. Projekt nach [docs/ENTWICKLUNG.md](docs/ENTWICKLUNG.md) bauen.
2. Änderung mit Test. Bei Steuer, Buchung, Abgleich und Export ist ein Test Pflicht.
3. `cargo test --workspace` und `bash pruefung/alle.sh target/pruefung/meine` müssen ohne Fehler durchlaufen.
4. Pull Request mit zwei Sätzen: Was ändert sich für die Nutzer, und wie hast du es geprüft?

## Grundregeln

- Beträge sind ganze Cent (`i64`), nie Kommazahlen.
- Jede Buchung hat gleich viel Soll wie Haben. Festgeschriebenes ändert nur ein Storno.
- Der Rechenkern in `core/` kennt weder Fenster noch Betriebssystem.
- Texte in der App sind deutsch, per du und ohne Fachchinesisch. Was nicht verbunden oder nicht geprüft ist, steht auch so da.
- Nur erfundene Beispieldaten.
