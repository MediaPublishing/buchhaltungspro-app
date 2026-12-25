# Anleitung

Für alle, die mit Buchhaltungspro arbeiten. Wie die App gebaut ist, steht in [ENTWICKLUNG.md](ENTWICKLUNG.md).

## Installieren

### Mac (Apple-Chip, ab macOS 12)

1. Lade die [Datei für den Mac](https://buchhaltungspro.pages.dev/download/mac).
2. Öffne sie und zieh Buchhaltungspro in den Ordner „Programme“.
3. Starte die App von dort. macOS fragt beim ersten Mal, ob du sie öffnen möchtest.

### Windows (64 Bit, ab Windows 10)

1. Lade [Buchhaltungspro-Setup.exe](https://buchhaltungspro.pages.dev/download/windows) und starte sie. Administratorrechte brauchst du nicht.
2. Das Programm hat noch kein Herausgeber-Zertifikat. Windows zeigt deshalb wahrscheinlich „Der Computer wurde durch Windows geschützt“. Vergleiche vorher die Prüfsumme mit der Datei [`SHA256SUMS.txt`](../../../releases): `certutil -hashfile Buchhaltungspro-Setup.exe SHA256`. Stimmt sie, geht es über „Weitere Informationen“ und „Trotzdem ausführen“ weiter.
3. Für HEIC-Fotos vom iPhone braucht Windows die HEIF-Bilderweiterungen aus dem Microsoft Store. JPG, PNG und PDF gehen ohne.

Die Windows-Version ist automatisch geprüft, aber noch wenig von Hand erprobt. Kommt dir etwas komisch vor, [melde es](../../../issues/new/choose).

## Der erste Beleg

1. Beim ersten Start wählst du, ob du deine Firma einrichtest oder mit einer erfundenen Demo-Firma übst. In der Demo kannst du nichts kaputtmachen.
2. Zieh eine PDF-Rechnung oder ein Foto ins Fenster. Die App liest Lieferant, Datum, Betrag, Steuersatz und Rechnungsnummer. Gelb markiert ist, was sie gelesen hat.
3. Vergleiche die Felder mit dem Original und ändere, was nicht stimmt.
4. Darunter steht der Buchungsvorschlag mit Konto, Steuerschlüssel und Begründung. Passt das Konto nicht, wähle ein anderes. Die App merkt es sich für diesen Lieferanten.
5. Mit **Buchen** ist der Beleg erledigt. Direkt danach lässt sich das noch zurücknehmen.

## Kontoauszug abgleichen

1. Lade bei deiner Bank den Auszug als CAMT.053 oder CSV herunter.
2. Zieh ihn ins Fenster. Bei CSV prüfst du kurz die Zuordnung der Spalten. Doppelte Umsätze erkennt die App.
3. Zahlungen mit passendem Beleg ordnet sie selbst zu. Was übrig bleibt, steht unter **Aufgaben**: Beleg nachreichen, Vorschlag annehmen oder ohne Beleg auf ein Konto buchen.

## Rechnungen schreiben

Neue Rechnung mit `⌘N` oder `Strg+N`. Solange sie Entwurf ist, kannst du alles ändern. Mit **Rechnung stellen** bekommt sie ihre Nummer und wird gebucht, danach geht nur noch Storno. Du sicherst sie als PDF oder XRechnung und verschickst sie aus deinem Mailprogramm.

## Monat abschließen

**Monatsabschluss** zeigt, was noch fehlt, zum Beispiel ungebuchte Belege oder ein lückenhafter Auszug. Danach schreibst du den Monat fest. Festgeschriebene Buchungen änderst du nur noch per Storno, das Protokoll hält jede Änderung fest.

- **Umsatzsteuer:** Unter **Auswertungen** stehen die Werte je Kennzahl. Du überträgst sie selbst in ELSTER.
- **Steuerberatung:** Unter **Export** sicherst du eine Buchungsdatei im DATEV-Format. Lass den ersten Export von deiner Kanzlei testen.

## Sichern

Unter **Einstellungen › Sicherung und Daten** richtest du eine verschlüsselte Sicherung ein, zum Beispiel in einem Ordner von iCloud Drive, OneDrive oder Nextcloud. Bewahre Kennwort und Notfallblatt getrennt davon auf. Ohne sie kommt niemand mehr an die Sicherung, auch wir nicht.

## Tastenkürzel

Unter Windows steht `Strg` für `⌘` und `Alt` für `⌥`. Mit `?` zeigt die App die ganze Liste.

| Kürzel | Wirkung |
|---|---|
| `⌘K` | Suchen und springen |
| `⌘1` bis `⌘9` | Bereich wechseln |
| `⌘O` | Belege hochladen |
| `⌘I` | Kontoauszug importieren |
| `⌘N` | Neue Rechnung |
| `↑` `↓` | Im Belegeingang den Beleg wechseln |
| `↩` | In die Felder springen |
| `A` | Konto ändern |
| `⌘↩` | Buchen und weiter zum nächsten |
| `⌘Z` | Letzte Buchung zurücknehmen, solange der Hinweis zu sehen ist |

## Wo liegen meine Daten?

In einer einzigen Datei auf deinem Rechner:

- Mac: `~/Library/Application Support/app.buchhaltungspro.desktop/`
- Windows: `%APPDATA%\app.buchhaltungspro.desktop\`

Belege und Buchungen verlassen den Rechner nur, wenn du sie exportierst oder einen Cloud-Ordner für die Sicherung wählst. Eine Rückmeldung sendet die App erst, wenn du sie abschickst. Fehlerberichte ohne Nachfrage gibt es nur, wenn du sie in den Einstellungen einschaltest.

## Was die App nicht kann

- Bank, ELSTER, DATEV und E-Mail sind nicht direkt verbunden.
- Lohnabrechnung, Shop-Anbindung, Kostenstellen und mehrere Nutzer gibt es nicht.
- Die Kasse ist ein Kassenbuch, keine Registrierkasse mit technischer Sicherheitseinrichtung.
- DATEV-Datei, XRechnung und SEPA-Datei folgen den bekannten Vorgaben, sind aber nicht mit den offiziellen Prüfprogrammen geprüft.
- Kontonummern und Kennzahlen für 2027 sind nicht amtlich abgeglichen.
- Die App ist nicht GoBD-zertifiziert und ersetzt keine Steuerberatung.
