# Entwicklung

Für alle, die am Code arbeiten. Die Anleitung für Nutzer steht in [ANLEITUNG.md](ANLEITUNG.md).

Buchhaltungspro läuft auf Mac (Apple Silicon, ab macOS 12) und Windows (64 Bit, ab Windows 10), beide aus demselben Code. Offline, Daten in einer SQLite-Datei.

## Aufbau

| Ordner | Inhalt |
|---|---|
| `core/` | Rechenkern ohne Oberfläche: Konten, Steuern, Buchungen, Abgleich, Auswertungen, DATEV, PDF, QR-Rechnung, Demo-Firmen. Einziger Zugang: `App::call(methode, json)` |
| `recognition/` | Texterkennung und Seitenbilder mit Bordmitteln: PDFKit und Vision auf dem Mac, Windows.Data.Pdf und Windows.Media.Ocr unter Windows (`win.rs`). PDF-Text liest dort `pdftext.rs` |
| `src/` | Tauri-Hülle: Fenster, Dateidialoge, Prüfbilder, Links nach außen (`links.rs`), Updates (`update.rs`), Start für die eigene AI-App (`mcp.rs`), Leitung, Schlüsselspeicher und Anmeldung für AI-Anbieter (`netz.rs`, `tresor.rs`, `anmeldung.rs`) |
| `ui/` | Oberfläche in React und TypeScript. Nur `ui/src/host.ts` kennt die Hülle |
| `hilfe/` | `hilfe.json` mit allen Hilfetexten und häufigen Fragen, `at.json` und `ch.json` mit dem, was dort anders ist |
| `pruefung/` | Skripte, die die laufende App bedienen |
| `site/` | Webseite und Empfang der Rückmeldungen, unabhängig von der App |
| `herausgeben/` | Mac-App signieren und bei Apple prüfen lassen, Dateien für die Update-Suche erzeugen |
| `adressen.json` | Webseite und GitHub-Projekt. Der Link zu den Issues braucht nur diese Adressen, die Suche nach Updates zusätzlich den Schlüssel |

## Erster Start

Ohne Firma zeigt die App den geführten Einstieg (`ui/src/views/Start.tsx`): eine Frage je Bildschirm, danach der erste Beleg. Derselbe Ablauf legt jede weitere Firma an. Die ersten Schritte in Übersicht und Seitenleiste stehen in `useSteps` (`ui/src/views/Home.tsx`). Die Demo-Firma entsteht nur auf Wunsch, Prüfungen bekommen sie automatisch, außer mit `--fresh`.

## Länder

Jede Firma hat ein Buchhaltungsland (`companies.land`: DE, AT oder CH). Es ist unabhängig von `country`, das ist nur die Anschrift. Alles, was vom Land abhängt, steht in `core/src/land/`:

| Datei | Inhalt |
|---|---|
| `mod.rs` | Aufbau der Angaben (`Regeln`), Zahlenformat, Suche nach Schlüsseln und Sätzen, Sperren |
| `de.rs`, `at.rs`, `ch.rs` | Konten, Steuerschlüssel mit Gültigkeit, Grenzen, Fristen, Begriffe, Texte und Funktionen eines Landes |
| `kalender.rs` | Feiertage und verschobene Fristen |
| `rechnung.rs` | Pflichtangaben, Hinweistexte und Steuerfälle auf Rechnungen |
| `uid.rs` | UID-Formate und Prüfziffern |

Der übrige Kern fragt `land.regeln()`, die Oberfläche bekommt dieselben Angaben über `Land::json` und führt keine eigene Liste (`Land` in `ui/src/app.tsx`, Beträge in `ui/src/fmt.ts`). Sätze stehen in Zehnteln eines Prozents (`Satz`), gerechnet wird nur mit ganzen Zahlen.

Welche Funktionen es im Land gibt, steht in `funktionen`. `Land::braucht` sperrt im Kern, die Oberfläche blendet nach derselben Liste aus.

| Land | Geht | Geht nicht |
|---|---|---|
| Deutschland | alles außer QR-Rechnung, Buchungsliste und Saldosteuersätzen | Übertragung an ELSTER, Bilanz |
| Österreich | Rechnungen, GiroCode, SEPA-Datei, UVA, ZM, Einnahmen-Ausgaben-Rechnung, Buchungsliste | DATEV, XRechnung, ebInterface, RKSV, FinanzOnline, Bilanz |
| Schweiz | Rechnungen mit QR-Zahlteil, pain.001 im Inland, MWST effektiv und Saldo, Buchungsliste | DATEV, XRechnung, eCH-0217, Fremdwährung, eBill, Bilanz und Anhang |

Die vollständige Liste der Lücken steht in der [Anleitung](ANLEITUNG.md#dein-land), in `land-luecken` in `hilfe/at.json` und `hilfe/ch.json` und in `site/faq.html`. Wer eine Lücke schließt, ändert alle drei. Für die Hilfe hält `core/tests/hilfe.rs` die Liste fest.

Neue Firmen bekommen das Land aus der Region des Betriebssystems (`src/region.rs`), nicht aus der Sprache. Prüfungen setzen sie mit `--region AT`, ohne Angabe gilt Deutschland. Wechseln lässt sich das Land nur ohne Buchungen, Belege, Rechnungen, Bankumsätze und übernommene Daten (`land_sperre` in `core/src/workspace.rs`). Ein gebuchter Anfangsbestand sperrt ebenfalls, auf 0 gesetzt gibt er den Wechsel wieder frei.

Wann eine Steuer zählt, entscheidet `bezahlt` in `auswertung_at.rs` und `auswertung_ch.rs`. Bei Versteuerung nach Zahlung zählt in beiden Ländern auch die Vorsteuer mit der Zahlung (AT: § 12 Abs. 1 UStG, CH: Art. 40 Abs. 2 MWSTG). Die österreichische Ausnahme ab über 2.000.000 € Vorjahresumsatz rechnet die App nicht. Schweizer Einfuhrsteuer zählt immer mit dem Datum des Zollbelegs, Bezugsteuer einer Firma ohne Steuerpflicht immer mit der Zahlung (Art. 48 MWSTG).

### Einen neuen Steuersatz eintragen

Beispiel: Der Schweizer Normalsatz steigt am 1. Januar 2028 von 8,1 auf 8,5 %. Alles in `core/src/land/ch.rs`:

1. Beim alten Schlüssel das Ende eintragen, bei `CUST81` und den Vorsteuerschlüsseln: `.gilt(NEU, "2027-12-31")`. Den Satz selbst nie ändern, sonst rechnen alte Buchungen anders.
2. Darunter einen neuen Schlüssel mit eigener Kennung anlegen, zum Beispiel `ust("CUST85", …, 85, …).gilt("2028-01-01", "")`. Der Satz steht in Zehnteln eines Prozents. Ein leeres Ende heißt: gilt weiter.
3. Den Satz in `saetze` aufnehmen, damit die Texterkennung ihn auf Belegen sucht. Gehören Umsatz- und Vorsteuerschlüssel zusammen, kommt das Paar in `paare`.
4. Das Feld des Steuerformulars am Schlüssel eintragen und die Auswertung prüfen (`auswertung_ch.rs`, `auswertung_at.rs` oder `reports.rs`).
5. Einen Test mit einem Beleg am letzten alten und am ersten neuen Tag schreiben, mit Rechenweg im Kommentar (`core/tests/laender.rs`).

Maßgeblich ist das Leistungsdatum, ohne Angabe das Belegdatum. Konten verweisen auf ihren üblichen Schlüssel. Ist er am Tag der Buchung abgelaufen, sucht der Kern den gültigen mit derselben Art und denselben Feldern (`am_tag`). Datenbank und Oberfläche bleiben unverändert.

### Ein Land ergänzen

1. In `core/src/land/mod.rs` `Land` und `ALLE` erweitern und eine Datei wie `at.rs` anlegen. Sie füllt `Regeln` vollständig, fehlende Felder meldet der Compiler. Jede Zahl braucht eine amtliche Quelle, daneben als Kommentar.
2. In `core/src/db.rs` das Land und seinen Kontenrahmen in der Prüfregel der Tabelle `companies` zulassen. Das ist eine neue Schemafassung mit Umbau der Tabelle, vorher legt die App eine Kopie an.
3. Feiertage in `kalender.rs`, das Format der Steuernummer in `uid.rs`, Pflichtangaben in `rechnung.rs`.
4. Eine Auswertung für die Umsatzsteuer und das Ergebnis schreiben und in `berichte` eintragen.
5. In `funktionen` nur aufnehmen, was wirklich geht. Alles andere sperrt und verbirgt die App.
6. Demo-Firma in `demo_dach.rs`, Hilfe in `hilfe/<land>.json`, eingebunden in `ui/src/help.tsx`. Die Region verarbeitet `Land::von`.
7. `core/tests/laender.rs` und `core/tests/hilfe.rs` erweitern, dazu `pruefung/land.js` und `pruefung/demo-land.js`. Beide suchen in der laufenden App nach Wörtern, die im Land nichts zu suchen haben.

## Rechnungen und Zahlungen in Österreich und der Schweiz

- Vor dem Stellen prüft der Kern die Pflichtangaben des Landes und nennt, was fehlt (`core/src/land/rechnung.rs`, `core/src/invoices.rs`).
- `core/src/qrrechnung.rs` baut den Inhalt des Schweizer QR-Codes und prüft IBAN, Referenz, Zeichen und Längen. `core/src/pdf.rs` zeichnet Zahlteil und Empfangsschein. Fehlt etwas, gibt es eine Absage und keinen halben Zahlteil. `core/tests/rechnungen.rs` vergleicht mit den Mustern von SIX, `recognition/tests/qrcode.rs` liest den Code aus dem gerenderten PDF zurück.
- Eingehende QR-Rechnungen liest `rqrr`. Werte aus dem Code gehen den Werten aus der Texterkennung vor. Die Referenz steht in `documents.pay_ref`, die eines Bankumsatzes in `transactions.reference`.
- `core/src/sepa.rs` schreibt für Deutschland und Österreich die SEPA-Datei und für die Schweiz pain.001 nach Swiss Payment Standards 2026, nur Zahlungen in Franken im Inland.
- `core/src/buchungsliste.rs` ersetzt in Österreich und der Schweiz den DATEV-Export: 19 Spalten, als XLSX oder CSV mit Semikolon in UTF-8 mit BOM.

## Logo

`core/src/logo.rs` liest PNG (`png`) und JPG (`zune-jpeg`) nach dem Inhalt, nicht nach der Endung. Dateigröße und Abmessungen prüft es vor dem Entpacken. Gespeichert wird nie die gewählte Datei, immer ein neu geschriebenes PNG mit höchstens 708 mal 300 Bildpunkten (60 mal 25 mm bei 300 dpi). So fallen Ort, Kamera und Farbprofil weg. Die Drehung aus den Bilddaten ist dann schon angewendet.

Das Bild liegt seit Datenbankfassung 9 in der Tabelle `logos`, getrennt von `companies`. Wer Firmendaten für AI, MCP oder Rückmeldungen zusammenstellt, bekommt es dadurch nicht mit, `das_logo_geht_nirgends_hin` in `core/tests/ki.rs` prüft das. Mit der Firma löscht die Datenbank auch das Logo, eine Funktion zum Löschen einer Firma hat die App bisher nicht.

`core/src/pdf.rs` setzt es oben rechts und bricht den Firmennamen daneben um. Ohne Logo bleibt jedes PDF wie in 0.5.0, darüber wachen die Prüfsummen in `core/tests/ohne_logo.rs`. Eine gestellte Rechnung ohne gespeichertes PDF zeichnet die App ohne Logo nach. Die Testbilder erzeugt `core/tests/daten/bilder.swift`. Zum Ansehen legt `PDF_ABLAGE=<Ordner> cargo test -p bp-core --test musterbelege` 25 Schreiben mit breitem, hohem und durchsichtigem Logo ab.

## Sicherung

`core/src/vault.rs` packt Datenbank und Belege in eine verschlüsselte Datei und legt sie in jeden gewählten Ordner, zum Beispiel in iCloud Drive, Google Drive, Dropbox, OneDrive oder Nextcloud. Verschlüsselt wird vor dem Ablegen (Argon2id, XChaCha20-Poly1305). Der Zeitgeber in `src/main.rs` sichert alle 15 Minuten nach Änderungen und beim Beenden. Ob der Cloud-Dienst schon hochgeladen hat, sieht die App nicht. Prüfungen setzen `BP_HOME`, damit sie nie echte Cloud-Ordner berühren.

## Umstieg

`core/src/umstieg.rs` liest Kontakte, Anfangsbestände, offene Posten und Buchungen, `tabelle.rs` öffnet CSV (UTF-8, Windows-1252, UTF-16) und XLSX, die Oberfläche steht in `ui/src/views/Umstieg.tsx`. Die Vorschau führt den Import vollständig aus und verwirft ihn wieder, Vorschau und Übernahme nutzen also denselben Weg. Vor der Übernahme entsteht `Stand-vor-Import-….sqlite`. Jeder Import merkt sich, was er angelegt hat, und lässt sich als Ganzes zurücknehmen, solange nichts davon festgeschrieben ist. Kontakte und Konten, die inzwischen anderswo gebraucht werden, bleiben dabei stehen und werden genannt.

Spalten erkennt `detect` zuerst an genau gleichen, dann an ähnlichen Überschriften. Neue Schreibweisen gehören in die Namensliste des jeweiligen Feldes. Was in einer Datei steckt, entscheidet `guess` nach denselben Listen. Kontoauszüge und unklare Tabellen lehnt es ab, dann wählt der Mensch.

Ein ZIP zerlegt `tabelle::unpack` im Arbeitsspeicher, auf die Platte schreibt es nichts. Grenzen: 20 MB gepackt, 500 Einträge, 20 MB je Tabelle und 60 MB zusammen, gezählt beim Entpacken. Pfade mit `..`, Laufwerk oder Schrägstrich am Anfang führen zur Absage. Danach läuft jede Tabelle einzeln durch die Vorschau und lässt sich einzeln zurücknehmen.

Aus dem DATEV-Format liest der Import drei Kategorien: 21 (Buchungsstapel), 16 (Debitoren und Kreditoren) und 20 (Kontenbeschriftungen). Bei 16 stehen die ersten zehn Spalten nach der Beschreibung von DATEV fest. Anschrift, Telefon, E-Mail und IBAN dahinter zählen nur, wenn ihre Überschrift passt. Beschriftungen sind kein eigener Import, sie benennen nur Konten, die durch Buchungen neu entstehen.

**Lexware Office und sevDesk sind nur mit nachgebauten Dateien geprüft, nicht mit einem echten Export.** Alle Daten darin sind erfunden (`core/tests/umstieg.rs`, Tests mit `nachgebaut` im Namen). Belegt sind bei Lexware die Dateinamen im ZIP und die Überschriften der Kontaktvorlage, bei sevDesk nur Kategorie, Organisation, Kundennummer, das ausgeschriebene Land und eigene Zeilen für Ansprechpartner mit derselben Kundennummer. Weitere Spaltennamen von sevDesk erst eintragen, wenn ein echter Export vorliegt.

Ältere Datenbanken stellt `core/src/db.rs` beim Öffnen um und legt vorher eine Kopie an. `recognition/tests/daten/` enthält Datenbanken, die 0.1.0 selbst geschrieben hat, dazu deren eigene Ausgaben. Der Generator `erzeugen.rs` läuft nur im alten Quellstand. Diese Dateien nie neu erzeugen, sonst prüft der Test nur noch sich selbst.

## AI-Zugriff (MCP)

Die AI-App startet das Programm mit dem Wort `mcp` und spricht mit ihm über Ein- und Ausgabe, eine JSON-Zeile je Nachricht. Es entsteht kein Fenster und kein Netzwerkanschluss.

- `src/mcp.rs` startet den Zugang und baut die Zeilen zum Kopieren. Jeder Aufruf öffnet die Datenbank neu (`App::attach`) und baut sie nie um.
- `core/src/mcp.rs` enthält Protokoll, Rechte und die acht Werkzeuge. Es führt nur diese Liste aus, nie `App::call`. Ein Werkzeug, das bucht, ändert oder festschreibt, gehört nicht hinein.
- Die Rechte stehen je Firma in den Einstellungen (`mcp:<Firma>`), ohne Eintrag ist alles aus. Eine zurückgespielte Sicherung löscht sie.
- Jeder Aufruf steht in `ai_access`, bevor die Antwort hinausgeht, auch jede Absage. Die Einträge nennen keine Inhalte und lassen sich nicht ändern.
- `core/src/vorschlag.rs` verwahrt Vorschläge in `ai_proposals`. Vor dem Ablegen läuft die Buchung einmal zur Probe und wird zurückgerollt. Annehmen, Ablehnen und Zurücknehmen kann nur die Oberfläche.
- Dateien vom Rechner nimmt der Zugang nur aus dem Belegordner, den der Mensch gewählt hat, sonst muss der Inhalt mitkommen.

- Das Protokoll spricht zwei Fassungen: 2026-07-28 ohne Anmeldung, bei der jede Anfrage ihre Fassung in `_meta` nennt, und die ältere bis 2025-11-25 mit `initialize`. Die Rechte liest jeder Aufruf neu, ein ausgeschalteter Schalter gilt also auch für eine stehende Verbindung.
- Jedes Werkzeug nennt alle vier Annotationen. Sie sind nur Hinweise für die AI-App, erlaubt wird allein über die Rechte.

Die Schritte zum Verbinden stehen in `steps` (`src/mcp.rs`) und folgen der Dokumentation der Hersteller, Stand 25.12.2026. Eine neue App kommt erst dazu, wenn ihr Weg belegt ist. Für Windows ist der Speicherort nur bei Claude Desktop belegt, sonst nennt die App keinen.

Für Claude Desktop baut `src/erweiterung.rs` eine Desktop-Erweiterung (`.mcpb`, Manifest 0.3, Typ `binary`) in den Datenordner und öffnet sie nach Bestätigung mit der Claude-App. Ob ein Manifest auf ein Programm außerhalb des Pakets zeigen darf, ist nicht belegt. Deshalb liegt ein kleines Startprogramm im Paket (`src/start.rs`, gebaut als `buchhaltungspro-start` neben der App). Es sucht Buchhaltungspro dort, wo es beim Einrichten lag, dann an den üblichen Orten, und reicht Ein- und Ausgabe durch. Nach einem Update der App bleibt es gültig. Einstellungen fremder Programme ändert die App nicht.

### AI-Anbieter

Alles steht hinter einem Schalter, der von Haus aus aus ist. Die Angaben zu Adressen, Kopfzeilen, Feldern und Fehlern stammen aus der Dokumentation der Anbieter, Stand 26.12.2026.

- `core/src/anbieter.rs` kennt die Eigenheiten von OpenAI, Claude, Gemini, Grok, OpenRouter und dem ChatGPT-Abo: Anfrage bauen, Antwort oder Strom auspacken, Modell-Liste, Fehlergründe. Es verbindet sich nie selbst. `Zugang` ist entweder `Schluessel` oder `Abo`.
- `core/src/ki.rs` entscheidet. `App::fragen` ist der einzige Weg hinaus: Zustimmung für Firma, Anbieter und Zweck, dann Schlüssel oder Anmeldung, dann Protokoll, dann Senden. Ein anderer Anbieter springt nie ein. Die Vorschau baut die Daten mit denselben Funktionen wie die Anfrage.
- Antworten kommen in einem festen Schema. Alles darüber hinaus zählt nicht, und mehr als ein Vorschlag in `ai_proposals` wird nie daraus. Der Chat wählt Werkzeuge über ein Feld dieses Schemas. Seine Leseergebnisse gehen erst hinaus, wenn der Mensch sie freigibt.
- `ui/src/antwort.tsx` zeigt Antworten im Chat mit Fett, Kursiv, Code, Listen und Tabellen. Es erzeugt nur React-Elemente, nie HTML, Bilder oder Links, denn eine Antwort kann Text aus Belegen enthalten. Was sich nicht sicher lesen lässt, bleibt als Text stehen. Unterpunkte erkennt es an der Einrückung, bis zu drei Ebenen. Der Rechenkern lässt dafür höchstens zwölf Leerzeichen am Zeilenanfang stehen.
- Beim Abo gilt: `store:false`, `stream:true`, keine gesperrten Felder. Fertig ist eine Antwort erst mit `response.completed`. Ob das Abo `text.format` annimmt, ist nicht belegt. Lehnt es das Feld ab, geht dieselbe Anfrage genau einmal ohne es hinaus, mit dem Schema in der Anweisung. Lehnt es den Zugang ab, wird er einmal erneuert.
- `src/anmeldung.rs` meldet mit PKCE, `state` und `nonce` im Systembrowser an und verbindet OpenRouter. Der Empfänger lauscht auf 127.0.0.1, nur während der Anmeldung und höchstens fünf Minuten, und zeigt für jeden Aufruf dieselbe Seite. Das ID-Token prüft `jsonwebtoken`. Erneuert wird fünf Minuten vor Ablauf unter einer Dateisperre (`anmeldung.sperre`), damit nie zwei Programme zugleich erneuern. Die Gerätekennung steht in `geraet.txt` neben der Datenbank und kommt in keine Sicherung.
- `src/netz.rs` sendet ohne Umleitungen, ohne Kennung der App und ohne Wiederholung, mit Frist und Größengrenze auch für den Strom. Prüfungen (`--script`, `--screenshot`) erreichen nie das Internet, nur einen Dienst unter `BP_PRUEF_AI=http://127.0.0.1:<Port>`.
- `src/tresor.rs` und `src/tresor_win.rs` legen Schlüssel im Schlüsselbund oder in der Anmeldeinformationsverwaltung ab, Dienst `app.buchhaltungspro.desktop`. In der Datenbank steht nur, dass es einen gibt (`ki:da:<Anbieter>`). Die Anmeldung mit ChatGPT ist ein ganzer Satz aus mehreren Werten. Windows fasst 2.560 Bytes je Eintrag, deshalb liegt er in Teilen in einem von zwei Fächern. Der Zeiger mit Prüfsumme wechselt erst, wenn alle Teile stehen, ein abgebrochenes Schreiben mischt also nie alt und neu. Prüfungen nehmen immer den Arbeitsspeicher.
- Eine zurückgespielte Sicherung schaltet die AI aus und löscht alle Zustimmungen.

Voreingestellte Modelle stehen in `Anbieter::standard`. Der Mensch kann jedes aus der Liste des Anbieters wählen oder eine Kennung eintragen. Beim ChatGPT-Abo gibt es nur, was das Konto anbietet, in dessen Reihenfolge.

Nicht gebaut: eine Claude-Anmeldung in der App, weil Anthropic sie fremden Apps untersagt, und Aufrufe der Programme von Claude, Google oder xAI im Hintergrund. Anmeldedaten anderer Programme liest die App nie, auch nicht die von Codex.

## Hilfe

`hilfe/hilfe.json` hat zwei Teile. `bildschirme` ist nach dem Namen der Ansicht aus `ui/src/main.tsx` geordnet: `titel`, `kurz`, `schritte` und `faq` mit den Kennungen passender Fragen. `faq` ist eine Liste mit `id`, `thema`, `frage`, `antwort` (Absätze) und `suche` (weitere Suchwörter). Alles ist reiner Text ohne Auszeichnung, auch die Webseite kann die Datei so lesen. `core/tests/hilfe.rs` meldet eine Ansicht ohne Hilfe und Verweise ins Leere.

`hilfe/at.json` und `hilfe/ch.json` ersetzen für Firmen dort einzelne Bildschirme und Fragen und lassen andere weg, zum Beispiel alles zu ELSTER, DATEV und XRechnung. Zusammengeführt wird in `ui/src/help.tsx`. Wer in `hilfe.json` eine Frage ergänzt, die nur für Deutschland stimmt, trägt sie in beiden Dateien unter `ohne` ein. Der Test findet deutsche Begriffe, die durchrutschen.

## Noch nicht geprüft

`core/src/pruefstand.rs` führt XRechnung, SEPA, DATEV sowie Konten und Kennzahlen 2027, dazu die Anmeldung mit ChatGPT, OpenRouter und die Erweiterung für Claude. Die drei Sätze zur AI stehen genauso in der Anleitung unter „Was bei der AI noch nicht geprüft ist“ und sonst nirgends. Ist einer davon mit einem echten Konto geprüft, trägst du den Nachweis in `proof` ein und löschst den Satz in der Anleitung. Ein Test hält beides zusammen, die Hinweise in der App verschwinden von selbst. Solange `proof` leer ist, zeigt die App den Hinweis an allen passenden Stellen. Er verschwindet erst, wenn dort eine vorhandene Datei unter `docs/nachweise/` steht, ein Test vergleicht beides. Ein Nachweis enthält: was geprüft wurde, womit (Prüfprogramm samt Version oder Name der prüfenden Stelle), wann, mit welcher Version der App, die geprüften Dateien aus der Demo-Firma und das vollständige Ergebnis. Eine eigene Durchsicht zählt nicht.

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

Haben sich Bibliotheken geändert, erzeugt `python3 herausgeben/lizenzen.py` die Liste `DRITTANBIETER.md` neu. Das Skript bricht ab, wenn eine Lizenz nicht zu GPL-3.0 passt.

`herausgeben/mac.sh` baut die Mac-App, signiert sie mit einer vorhandenen Developer ID und erstellt die Installationsdatei. Mit dem Namen eines `notarytool`-Profils reicht es App und Datei bei Apple ein und heftet das Ergebnis an, ohne Profil wird nichts hochgeladen. Das Windows-Programm kommt aus dem Windows-Lauf. Beide Dateien und `SHA256SUMS.txt` gehören in ein Release mit der Versionsnummer aus `tauri.conf.json`. Danach in `site/_redirects` beide Ziele und in `site/index.html` Version und Dateigrößen anpassen und die Webseite neu veröffentlichen, sonst laden die Knöpfe weiter die alte Version.

## Updates

`src/update.rs` nutzt den Updater von Tauri. Die Adresse der Suche entsteht aus `adressen.json`: `<github>/releases/download/updates/latest.json`. Fehlt der öffentliche Schlüssel (`plugins.updater.pubkey` in `tauri.conf.json`), stellt die App keine Anfrage. Der Link zu den Issues geht auch ohne ihn.

`latest.json` liegt immer im selben Release mit dem festen Namen `updates`, die Programme selbst liegen im Release ihrer Version. Der übliche Weg über `releases/latest` scheidet aus, weil GitHub dort Vorabversionen übergeht und bisher alle Ausgaben welche sind. Die Alternative wäre die Liste aller Releases über die Schnittstelle von GitHub. Sie braucht eigenen Code zum Auswählen und ist je Internetadresse auf wenige Anfragen in der Stunde begrenzt, das trifft Büros mit gemeinsamem Anschluss. Der feste Name kommt mit einer Anfrage aus, und der Herausgeber entscheidet bei jeder Ausgabe selbst, ob sie als Update angeboten wird.

Von selbst sucht die App nur nach Zustimmung. Die Antwort steht in den Einstellungen unter `updates_auto`: `ja`, `nein`, alles andere heißt noch nicht gefragt. Das ältere `updates_aus` war nie veröffentlicht und zählt nicht. `vormerken` in `src/update.rs` prüft die Antwort und trägt den Tag (`updates_versuch`) vor der Anfrage ein, deshalb zählt auch eine gescheiterte Suche. „Jetzt suchen“ fragt immer und ändert die Antwort nicht. Beim Zurückspielen einer Sicherung bleiben alle Werte mit `updates_` so, wie sie auf dem Gerät waren (`restore` in `core/src/api.rs`).

Die Frage stellt `UpdateAsk` in `ui/src/update.tsx`, sobald eine Firma offen ist und kein anderes Fenster im Weg steht. Ohne Schlüssel oder Adresse erscheint sie nicht. Sie wartet auf das Speichern: Scheitert es, bleibt sie mit einem Hinweis offen und es geht keine Anfrage hinaus.

Die Anfrage enthält nur die Adresse und den Namen der Update-Bibliothek, keine Kennung und nicht einmal die eigene Version. Ein Test liest mit, was beim Server ankommt.

Ablauf: laden, Signatur prüfen, Buchhaltung sichern (`Stand-vor-Update-….sqlite`), einspielen. Bricht ein Schritt ab, bleibt die alte Version stehen. Die Version gehört mit zur Signatur (`requireSignedVersion`), eine alte Version lässt sich also nicht als neue ausgeben. Unter Windows übernimmt das Installationsprogramm das Einspielen.

### Updates herausgeben

Für die Ausgaben aus diesem Projekt sind die Schritte 1 und 2 erledigt, der öffentliche Schlüssel ist eingetragen. Wer eine eigene Fassung herausgibt, braucht einen eigenen Schlüssel und eigene Adressen in `adressen.json`.

1. **Schlüssel anlegen.** Das macht der Herausgeber einmal selbst, mit Kennwort und außerhalb des Projekts: `ui/node_modules/.bin/tauri signer generate -w <Ordner außerhalb>/buchhaltungspro-update.key`. Dieser Schlüssel ist unabhängig von der Developer ID von Apple.
2. **Schlüssel aufbewahren.** Privater Schlüssel und Kennwort gehören an zwei getrennte sichere Orte und nie in Git. Geht der Schlüssel verloren, nehmen installierte Apps kein Update mehr an und alle müssen von Hand neu installieren. Wer ihn stiehlt, kann Updates unterschreiben.
3. **Eintragen.** Inhalt der `.pub`-Datei in `tauri.conf.json`, vor dem Bauen. Die Projektadresse steht schon in `adressen.json`. Dann einmal ein Release mit dem Namen `updates` anlegen, als Vorabversion, damit es nie als neueste Ausgabe erscheint.
4. **Je Version.** Nummer in `tauri.conf.json` und den drei `Cargo.toml` erhöhen, Mac-App bauen, signieren und bei Apple prüfen lassen, Windows-Programm holen. Erst danach `herausgeben/update.mjs` aufrufen, weil jede spätere Änderung an der App die Signatur ungültig macht. Das Skript schreibt Pakete und `latest.json` in einen neuen Ordner und lädt nichts hoch. Die Pakete kommen in das Release `v<Version>`. Erst wenn sie dort liegen, ersetzt `latest.json` die alte Datei im Release `updates`. Die Einstellung „Immutable releases“ von GitHub muss dafür aus sein.

0.1.0 kennt keine Updates. Wer sie nutzt, installiert die erste Version mit Updates einmal von Hand.

`pruefung/update-echt.sh` spielt den ganzen Weg auf dem Mac mit Wegwerfschlüsseln durch. Nur die Entwicklungsfassung liest dafür `BP_PRUEF_GITHUB`, `BP_PRUEF_UPDATE` und `BP_PRUEF_SCHLUESSEL`. `pruefung/update-github.sh` sucht wirklich bei GitHub und zeigt, was die App danach sagt.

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
pruefung/lauf.sh umstieg target/pruefung/umstieg --fresh      # Import mit Fehlern, Dubletten, Umlauten, Rücknahme
pruefung/lauf.sh umstieg-mehrere target/pruefung/umstieg2 --fresh # Mehrere Dateien auf einmal, Inhalt erkennen
pruefung/lauf.sh hilfe target/pruefung/hilfe                  # Hilfe je Bildschirm, Suche, Hinweise „nicht amtlich geprüft“
pruefung/lauf.sh update target/pruefung/update                # Link zu GitHub, ohne Schlüssel keine Suche, kein toter Knopf
pruefung/lauf.sh unlesbar target/pruefung/unlesbar            # Texterkennung fällt aus, Beleg bleibt und wird später gelesen
pruefung/lauf.sh land target/pruefung/land-at --fresh --region AT # Österreich, mit CH dasselbe für die Schweiz
pruefung/lauf.sh demo-land target/pruefung/demo-at --fresh --region AT # Ein Monat mit der Demo-Firma, vom Beleg bis zur Steuer, ebenso mit CH
pruefung/lauf.sh logo-bank target/pruefung/logo-bank --fresh --region DE # Logo setzen, ersetzen, entfernen, fünf Bankkonten mit Auszügen
pruefung/bilder-logo-bank.sh target/pruefung/bilder-logo-bank # 8 Bilder: Logo, Rechnung, fünf und acht Bankkonten
pruefung/bilder-land.sh target/pruefung/bilder-land           # 48 Bilder beider Länder, hell und dunkel, groß und schmal
pruefung/ai.sh target/pruefung/ai                             # AI-Zugriff mit nachgestellter AI-App, ruft danach ki.sh auf
pruefung/ki.sh target/pruefung/ki                             # Alle vier AI-Anbieter, gespielt von einem lokalen Dienst
pruefung/abo.sh target/pruefung/abo                           # ChatGPT-Abo, OpenRouter, Umstieg aus 0.3.0, Erweiterung für Claude
pruefung/update-frage.sh target/pruefung/update-frage         # Zustimmung zur Suche, ein lokaler Server zählt die Anfragen
pruefung/update-echt.sh target/pruefung/update-echt           # Nur Mac: richtig und falsch signiertes Update ganz einspielen
pruefung/fertige-app.sh target/pruefung/fertig
target/debug/buchhaltungspro --screenshot shots/now.png --view inbox --theme dark --size 1360x860
```

Skripte laufen nur in der Entwicklungsfassung. Prüfbilder ohne `--data-dir` nutzen eine Datenbank im Arbeitsspeicher.

## Bekannte Grenzen

- Der Aufbau der DATEV-Datei ist mit Beschreibung und Musterdatei von DATEV verglichen (developer.datev.de, 25.12.2026), nicht mit dem DATEV-Prüfprogramm geprüft und nicht in einer Kanzlei importiert (`core/src/datev.rs`).
- Kontonummern und Kennzahlen der Voranmeldung vor echtem Einsatz abgleichen (`core/src/chart.rs`, `core/src/reports.rs`).
- Österreich und die Schweiz sind mit von Hand gerechneten Beispielen geprüft (`core/tests/laender.rs`, der Rechenweg steht im Test). Kein Steuerberater, kein Treuhänder und keine Behörde hat die Werte abgenommen, kein Formular wurde in FinanzOnline oder im ePortal der ESTV eingetragen.
- Einige Nummern hat die App selbst vergeben, sie sind keine amtliche Vorgabe: in Österreich 4005, 4013 und 4055 für Erlöse und 2801 bis 2884 für das zweite und jedes weitere Bankkonto, in der Schweiz 1022 bis 1044 ab dem vierten Bankkonto. In Deutschland liegen weitere Bankkonten in den Bereichen für Bankguthaben: SKR03 1230 bis 1280, SKR04 1830 bis 1880, in Zehnerschritten. Die Tabelle steht je Land in `core/src/land/` (`banken`), das Sachkonto entsteht erst mit dem Bankkonto. Vergebene Nummern überspringt die App.
- Das Schema für die Schweizer Zahlungsdatei (`pain.001.001.09.ch.03`) liegt nicht im Projekt. Die Datei ist deshalb nur gegen die Regeln in `core/tests/zahlungen.rs` geprüft, nicht gegen das Schema und nicht bei einer Bank.
- Eine QR-Rechnung aus der App ist mit dem Leser der App (`rqrr`) und mit Vision von Apple zurückgelesen, aber noch nicht in einem echten E-Banking bezahlt worden.
- Weicht der Leistungsmonat vom Rechnungsmonat ab, warnt die App. In die DATEV-Datei schreibt sie das Leistungsdatum nicht.
- Geschuldete Steuer nach § 13b UStG bucht die App auch für Kleinunternehmer. Auf Anlagekonten lehnt sie das ab. Der DATEV-Schlüssel 95 ist nur an einer Tabelle von 2023 geprüft. Die Erwerbsschwelle überwacht sie nicht.
- Reihenfolge, Namen und Kontraste der Bedienelemente prüft `zugang`. Mit VoiceOver selbst ist die App nicht geprüft.
- Die XRechnung (CII) folgt den veröffentlichten Regeln der KoSIT. Beispielrechnungen mit dem Prüfprogramm der KoSIT (1.6.3, XRechnung 3.0.2) geprüft: 14 von 14 bestanden, auch beide Rabattfälle (Stand `7f759ab`, 25.12.2026). Ein negativer Einzelpreis verstößt gegen BR-27, deshalb steht das Minus an der Menge. Das ist keine Prüfung durch eine amtliche Stelle. Die Dateien schreibt `XML_ABLAGE=<Ordner> cargo test -p bp-core --test funktionen e_rechnung` (`rabatt.xml`, `rabatt-storno.xml` und die Steuerfälle). ZUGFeRD-PDFs liest die App, sie schreibt keine.
- Zur SEPA-Datei (pain.001.001.09): Beispieldateien gegen das Schema der Deutschen Kreditwirtschaft für die Fassungen 3.7 und 3.8 geprüft, mit der Spezifikation 3.9 verglichen, noch nicht bei einer Bank getestet. Vor dem ersten echten Lauf mit einer kleinen Überweisung testen.
- Namen in der SEPA-Datei und im GiroCode wandelt `latin` in `core/src/sepa.rs` in lateinische Grundbuchstaben um. Gingen dabei Buchstaben verloren, gibt es keine Datei und keinen Code, sondern einen Hinweis auf den Kontakt oder die Firmendaten.
- Fällt die Texterkennung aus, versucht `recognition/` es sechsmal über knapp acht Sekunden. Danach liegt der Beleg ungelesen im Eingang (`fields.unread`), `doc.reread` liest ihn neu. Auf dem Mac richtet das System sein Lesemodell für jedes neue Programm rund 45 Sekunden lang ein und legt es unter `~/Library/Caches` ab. In Messungen am 25.12.2026 missglückte das bei 12 GB freiem Platz (Platte zu 99 % voll) oft mit `CRImageReaderError error 1`. Danach scheiterte im selben Programm jeder Versuch, auch mit neuer Anfrage, älterer Fassung oder nach 45 Sekunden, und ein neuer Start half nicht immer. Mit 26 GB frei lief `cargo test` zweimal ohne diesen Fehler. Richteten sich im gemeinsamen Lauf von `pruefung/alle.sh` drei frisch gebaute Programme zugleich ein, kam er wieder: Einmal gelang der dritte Versuch, zweimal lag der Beleg ungelesen im Eingang. Die Ursache liegt in macOS und ist nicht geklärt. Tests mit echten Fotos (`recognition/tests/kernablauf.rs`, `seiten.rs`, `ausfall.rs`) können deshalb auf einem ausgelasteten Mac scheitern. Für Prüfungen lässt `BP_PRUEF_TEXTERKENNUNG=<Datei>` in der Entwicklungsfassung jedes Lesen scheitern, solange die Datei fehlt.
- Die Anmeldung mit ChatGPT ist auf dem Mac mit einem echten Abo geprüft, siehe `docs/nachweise/chatgpt-abo.md`. OpenRouter und die vier Schlüsselwege sind nur mit nachgestellten Antworten geprüft. Den Schlüsselbund und die Anmeldeinformationsverwaltung prüft `cargo test -p buchhaltungspro echter_speicher -- --ignored` mit einem erfundenen Eintrag, den es wieder entfernt. Nicht geprüft sind ganze Sitzungen mit echten AI-Apps.
- Die Kasse ist ein Kassenbuch für eine offene Ladenkasse, keine Registrierkasse mit technischer Sicherheitseinrichtung.
- Nicht enthalten: Bank-, ELSTER-, DATEV- und E-Mail-Verbindung, Lohn, Shop-Anbindung, Kostenstellen, mehrere Nutzer. Umsatzsteuer und EU-Meldung überträgst du selbst.
- Updates auf dem Mac sind mit einem echten Release geprüft. Unter Windows spielt `pruefung/windows_update.py` ein ganzes Update mit Wegwerfschlüsseln auf dem Prüfrechner durch.
- Selbst gebaute Apps sind nur lokal signiert.
- Das Windows-Programm ist nicht signiert, Windows warnt beim ersten Start. HEIC-Fotos brauchen dort die HEIF-Erweiterung aus dem Microsoft Store.
- Für den Browser fehlen ein Serverteil, ein Ersatz für `recognition/` und eine passende `host.ts`.
