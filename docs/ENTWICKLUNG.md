# Entwicklung

Für alle, die am Code arbeiten. Die Anleitung für Nutzer steht in [ANLEITUNG.md](ANLEITUNG.md).

Buchhaltungspro läuft auf Mac (Apple Silicon, ab macOS 12) und Windows (64 Bit, ab Windows 10), beide aus demselben Code. Offline, Daten in einer SQLite-Datei.

## Aufbau

| Ordner | Inhalt |
|---|---|
| `core/` | Rechenkern ohne Oberfläche: Konten, Steuern, Buchungen, Abgleich, Auswertungen, DATEV, PDF, Demo-Firma. Einziger Zugang: `App::call(methode, json)` |
| `recognition/` | Texterkennung und Seitenbilder mit Bordmitteln: PDFKit und Vision auf dem Mac, Windows.Data.Pdf und Windows.Media.Ocr unter Windows (`win.rs`). PDF-Text liest dort `pdftext.rs` |
| `src/` | Tauri-Hülle: Fenster, Dateidialoge, Prüfbilder |
| `ui/` | Oberfläche in React und TypeScript. Nur `ui/src/host.ts` kennt die Hülle |
| `pruefung/` | Skripte, die die laufende App bedienen |
| `site/` | Webseite und Empfang der Rückmeldungen, unabhängig von der App |
| `herausgeben/` | Mac-App signieren und bei Apple prüfen lassen |

## Erster Start

Ohne Firma zeigt die App den geführten Einstieg (`ui/src/views/Start.tsx`): eine Frage je Bildschirm, danach der erste Beleg. Derselbe Ablauf legt jede weitere Firma an. Die ersten Schritte in Übersicht und Seitenleiste stehen in `useSteps` (`ui/src/views/Home.tsx`). Die Demo-Firma entsteht nur auf Wunsch, Prüfungen bekommen sie automatisch, außer mit `--fresh`.

## Sicherung

`core/src/vault.rs` packt Datenbank und Belege in eine verschlüsselte Datei und legt sie in jeden gewählten Ordner, zum Beispiel in iCloud Drive, Google Drive, Dropbox, OneDrive oder Nextcloud. Verschlüsselt wird vor dem Ablegen (Argon2id, XChaCha20-Poly1305). Der Zeitgeber in `src/main.rs` sichert alle 15 Minuten nach Änderungen und beim Beenden. Ob der Cloud-Dienst schon hochgeladen hat, sieht die App nicht. Prüfungen setzen `BP_HOME`, damit sie nie echte Cloud-Ordner berühren.

## Bauen

Du brauchst Rust ab 1.92, Node ab 22 und auf dem Mac die Xcode Command Line Tools. Unter Windows kommen die Visual Studio Build Tools mit C++ dazu.

```sh
npm --prefix ui install
npm --prefix ui run build            # erzeugt ui/dist, danach reicht cargo build
cargo build
ui/node_modules/.bin/tauri build     # fertige App unter target/release/bundle
```

### Windows

Entsteht auf einem Windows-Rechner von GitHub, nur auf Knopfdruck: `gh workflow run windows.yml`. Der Lauf testet, bedient die App mit allen Prüfskripten, macht Bilder und baut das Installationsprogramm (`tauri.windows.conf.json`). Ergebnis holen mit `gh run download`. Tastenkürzel und Systemnamen unterscheidet `ui/src/host.ts` (`mod`, `keyLabel`, `DEVICE`).

### Herausgeben

`herausgeben/mac.sh` baut die Mac-App, signiert sie mit einer vorhandenen Developer ID und erstellt die Installationsdatei. Mit dem Namen eines `notarytool`-Profils reicht es App und Datei bei Apple ein und heftet das Ergebnis an, ohne Profil wird nichts hochgeladen. Das Windows-Programm kommt aus dem Windows-Lauf. Beide Dateien und `SHA256SUMS.txt` gehören in ein Release mit der Versionsnummer aus `tauri.conf.json`. Danach in `site/_redirects` beide Ziele und in `site/index.html` Version und Dateigrößen anpassen und die Webseite neu veröffentlichen, sonst laden die Knöpfe weiter die alte Version.

## Rückmeldungen

„Rückmeldung“ unten in der Seitenleiste (`ui/src/report.tsx`) schickt Fehler, Ideen und Fragen an `site/functions/api/rueckmeldung.js`. Der Bericht steht vor dem Senden vollständig im Fenster. Die technischen Angaben sind eine feste Liste: Version, System, Ansicht, Größenordnung der offenen Belege, Art und Stelle des Fehlers, Namen der letzten zwölf Schritte. Meldungstexte bleiben weg, weil sie Eingaben enthalten können. Die Gegenstelle lehnt jedes andere Feld ab. Von selbst meldet die App nur mit Häkchen in den Einstellungen, höchstens dreimal je Start. Neue Felder immer auf beiden Seiten ergänzen, `node site/pruefung.mjs <Protokoll von rueckmeldung>` vergleicht sie.

Gespeichert wird in der Cloudflare-Datenbank `buchhaltungspro-rueckmeldungen-eu`, siehe `site/README.md`. Antwortet die Gegenstelle nicht, zeigt die App die Absage und bietet das Sichern als Datei an. `pruefung/lauf.sh empfang <Ordner>` prüft den Weg von der App bis zur Gegenstelle, ohne etwas zu speichern. `empfang-eintrag` legt einen echten Eintrag an, der danach gelöscht werden muss.


## Prüfen

```sh
cargo test --workspace
pruefung/alle.sh target/pruefung/alle             # alle Bedienprüfungen, neuer Ordner
pruefung/lauf.sh kernablauf target/pruefung/neu   # neuer, leerer Datenordner
pruefung/lauf.sh neustart target/pruefung/neu     # gleicher Ordner: Daten noch da?
pruefung/lauf.sh rest target/pruefung/rest
pruefung/lauf.sh nachpruefung target/pruefung/nach
pruefung/lauf.sh onboarding target/pruefung/start --fresh   # erster Start ohne Demo-Firma
pruefung/lauf.sh befunde target/pruefung/befunde --fresh     # Fehler aus dem Review der Oberfläche
pruefung/lauf.sh steuerstatus target/pruefung/steuer --fresh # § 13b, Kleinunternehmer, steuerfreie Berufe
pruefung/lauf.sh zugang target/pruefung/zugang               # Tastatur, Namen, Kontraste
pruefung/lauf.sh funktionen target/pruefung/funktionen       # E-Rechnung, SEPA, Kasse, Planung, Abschluss, Sicherung
pruefung/lauf.sh rueckmeldung target/pruefung/meldung         # Rückmeldung und Fehlerberichte, sendet nichts
pruefung/fertige-app.sh target/pruefung/fertig
target/debug/buchhaltungspro --screenshot shots/now.png --view inbox --theme dark --size 1360x860
```

Skripte laufen nur in der Entwicklungsfassung. Prüfbilder ohne `--data-dir` nutzen eine Datenbank im Arbeitsspeicher.

## Bekannte Grenzen

- Aufbau und Steuerschlüssel der DATEV-Datei beruhen auf allgemein bekanntem Wissen und sind nicht offiziell geprüft (`core/src/datev.rs`).
- Kontonummern und Kennzahlen der Voranmeldung vor echtem Einsatz abgleichen (`core/src/chart.rs`, `core/src/reports.rs`).
- Weicht der Leistungsmonat vom Rechnungsmonat ab, warnt die App. In die DATEV-Datei schreibt sie das Leistungsdatum nicht.
- Geschuldete Steuer nach § 13b UStG bucht die App auch für Kleinunternehmer. Auf Anlagekonten lehnt sie das ab. Der DATEV-Schlüssel 95 ist nur an einer Tabelle von 2023 geprüft. Die Erwerbsschwelle überwacht sie nicht.
- Reihenfolge, Namen und Kontraste der Bedienelemente prüft `zugang`. Mit VoiceOver selbst ist die App nicht geprüft.
- Die XRechnung (CII) folgt den veröffentlichten Regeln der KoSIT, der offizielle Prüfer lief nicht darüber. ZUGFeRD-PDFs liest die App, sie schreibt keine.
- Die SEPA-Datei (pain.001.001.09) ist nicht gegen das Schema der Deutschen Kreditwirtschaft geprüft. Vor dem ersten echten Lauf mit einer kleinen Überweisung testen.
- Die Kasse ist ein Kassenbuch für eine offene Ladenkasse, keine Registrierkasse mit technischer Sicherheitseinrichtung.
- Nicht enthalten: Bank-, ELSTER-, DATEV- und E-Mail-Verbindung, Lohn, Shop-Anbindung, Kostenstellen, mehrere Nutzer. Umsatzsteuer und EU-Meldung überträgst du selbst.
- Selbst gebaute Apps sind nur lokal signiert.
- Das Windows-Programm ist nicht signiert, Windows warnt beim ersten Start. HEIC-Fotos brauchen dort die HEIF-Erweiterung aus dem Microsoft Store.
- Für den Browser fehlen ein Serverteil, ein Ersatz für `recognition/` und eine passende `host.ts`.
