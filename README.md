# Buchhaltungspro

Buchhaltung für Selbstständige und kleine Firmen, die auf deinem Rechner bleibt. Beleg hineinziehen, Vorschlag prüfen, buchen. Ohne Konto, ohne Abo, ohne Internet. Für Firmen in Deutschland, ab Version 0.5.0 auch in Österreich und der Schweiz.

![Belegeingang: links die Belege, in der Mitte das Original mit gelben Markierungen, rechts die erkannten Felder](site/assets/bilder/eingang-hell.webp)

> **Vorabversion.** Probiere sie mit der erfundenen Demo-Firma aus und lass Exporte prüfen, bevor du dich darauf verlässt. Die App hat kein GoBD-Testat und ersetzt keine Steuerberatung.

## Herunterladen

[Für Mac laden](https://buchhaltungspro.pages.dev/download/mac) · [Für Windows laden](https://buchhaltungspro.pages.dev/download/windows) · [Alle Versionen](../../releases)

| System | Datei | Hinweis |
|---|---|---|
| Mac mit Apple-Chip, ab macOS 12 | `.dmg` | Von Apple geprüft (notarisiert) |
| Windows 64 Bit, ab Windows 10 | `Buchhaltungspro-Setup.exe` | Noch ohne Herausgeber-Zertifikat, Windows warnt beim ersten Start |

Installation und erste Schritte: **[Anleitung](docs/ANLEITUNG.md)**

## Was sie kann

- **Belege:** PDF oder Foto einlesen. Die Texterkennung läuft lokal, gelesene Stellen sind markiert.
- **Buchungsvorschläge:** Konto, Steuerschlüssel und Begründung. Aus deinen Korrekturen lernt die App.
- **Bank:** Auszüge als CSV oder CAMT.053 importieren, Zahlungen automatisch zuordnen, offene Fälle als Aufgabenliste. Mehrere Konten je Firma.
- **Rechnungen:** schreiben, wiederholen, mahnen, als PDF sichern, mit deinem Logo.
- **Auswertungen:** Ergebnis, Summen und Salden, offene Posten, Werte für die Umsatzsteuer.
- **Monatsende:** Checkliste, Festschreibung, Storno statt Löschen, Änderungsprotokoll, Export für die Kanzlei.
- **Umstieg:** Kontakte, offene Posten, Buchungen und Anfangsbestände aus CSV oder Excel, auch als ZIP, mit Prüfung vorab und Rücknahme.
- **Hilfe:** Erklärung je Bildschirm und durchsuchbare Fragen, ohne Internet.
- **AI:** Auf Wunsch schlägt eine AI Konten vor und beantwortet Fragen, mit dem Abo, das du schon hast. ChatGPT geht direkt in der App, Claude, Gemini und Grok über deren eigene AI-App und MCP. API-Schlüssel und OpenRouter gehen auch. Von Haus aus ist das aus, vor dem ersten Senden fragt die App, und buchen kannst nur du. Was davon noch nicht mit echten Konten geprüft ist, steht in der [Anleitung](docs/ANLEITUNG.md#was-bei-der-ai-noch-nicht-geprüft-ist).
- **Updates:** Ab 0.2.0 fragt die App beim ersten Start, ob sie einmal am Tag nach neuen Versionen suchen darf. Eingespielt wird nur, was du bestätigst.
- **Außerdem:** Kassenbuch, Liquiditätsplanung, Zahlungsdatei, mehrere Firmen, verschlüsselte Sicherung, Bedienung komplett per Tastatur, hell und dunkel.

<table><tr>
<td><img src="site/assets/bilder/uebersicht-hell.webp" alt="Übersicht mit Einnahmen, Ausgaben und offenen Aufgaben"></td>
<td><img src="site/assets/bilder/bank-dunkel.webp" alt="Kontoumsätze mit zugeordneten Belegen im dunklen Modus"></td>
</tr></table>

## Was in deinem Land geht

| | Das geht | Das geht nicht |
|---|---|---|
| **Deutschland** | SKR03 und SKR04, EÜR und BWA, Werte für die Voranmeldung, E-Rechnungen lesen, XRechnung schreiben, GiroCode, SEPA-Datei, Buchungsdatei im DATEV-Format | Übertragung an ELSTER, Bilanz |
| **Österreich** | 20, 13, 10 und 4,9 % USt, Kleinunternehmer, UVA und ZM als Werte, Einnahmen-Ausgaben-Rechnung, GiroCode, SEPA-Datei, Buchungen als CSV und Excel | Registrierkasse mit RKSV-Signatur, Übertragung an FinanzOnline, E-Rechnung an den Bund, Bilanz und damit GmbH, Lohn |
| **Schweiz** | Franken, 8,1, 2,6 und 3,8 % MWST, effektiv oder mit Saldosteuersatz, QR-Rechnung schreiben und lesen, Zahlungsdatei, Buchungen als CSV und Excel | Übertragung an die ESTV, Jahresrechnung mit Bilanz und Anhang, Euro und andere Währungen, jährliche MWST-Abrechnung, eBill, Lohn |

Für Österreich und die Schweiz ist das die erste Fassung. Lass deine Steuerberatung oder deinen Treuhänder die erste Abrechnung ansehen. Alle Lücken stehen in der Anleitung für [Österreich](docs/ANLEITUNG.md#österreich) und die [Schweiz](docs/ANLEITUNG.md#schweiz).

Bei einer neuen Firma ist das Land aus der Region deines Computers voreingestellt, sonst Deutschland. Du änderst es beim Anlegen oder später unter **Einstellungen › Firma und Steuer**, solange die Firma leer ist.

## Was sie nirgends kann

Bank, Steuerportale, Kanzlei und E-Mail sind nicht direkt verbunden. Lohn, Shops und mehrere Nutzer gibt es nicht. DATEV-Datei, XRechnung und Zahlungsdateien sind nicht amtlich geprüft, Kontonummern und Kennzahlen für 2027 nicht amtlich abgeglichen. Die ganze Liste steht in der [Anleitung](docs/ANLEITUNG.md#was-die-app-nicht-kann).

## Selbst bauen

```sh
npm --prefix ui install
npm --prefix ui run build
cargo run
```

Du brauchst Rust und Node, Details stehen unter [Entwicklung](docs/ENTWICKLUNG.md). Technik: Tauri 2, Rust, React, SQLite. Mac und Windows teilen sich denselben Code.

## Mitmachen

[Fehler und Ideen melden](../../issues/new/choose) · [Regeln für Beiträge](CONTRIBUTING.md) · [Sicherheitslücken vertraulich melden](SECURITY.md)

## Lizenz

Buchhaltungspro steht unter der [GNU General Public License, Version 3](LICENSE). Du darfst die App nutzen, untersuchen und verändern. Gibst du sie weiter, auch verändert, gehört der Quellcode unter derselben Lizenz dazu. Eine Gewährleistung gibt es nicht.

Verwendete Bibliotheken und ihre Lizenztexte stehen in [DRITTANBIETER.md](DRITTANBIETER.md). Die Webkomponenten unter `site/vendor/` haben eine eigene Lizenz.

DATEV, ELSTER, FinanzOnline und andere genannte Namen gehören ihren Inhabern. Es gibt keine Verbindung zu ihnen.
