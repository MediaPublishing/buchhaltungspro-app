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

## Aus einem anderen Programm umsteigen

Unter **Einstellungen › Sicherung und Daten › Daten übernehmen** holst du Kontakte, Anfangsbestände, offene Posten und Buchungen in die App. Exportiere sie im alten Programm als CSV, Excel (XLSX) oder im DATEV-Format. Ein ZIP öffnet die App selbst.

Das ZIP aus dem DATEV-Export von Lexware Office, dessen Kontaktvorlage und Kontakte aus sevDesk erkennt die App. Geprüft ist das nur mit nachgebauten Beispieldateien, nicht mit einem echten Export.

1. Zieh alle Dateien zusammen ins Fenster. Die App erkennt an den Überschriften, was darin steckt, und geht sie in der richtigen Reihenfolge mit dir durch. Liegt sie daneben, stellst du unter **Enthält** um. Übernimmst du alle Buchungen des Jahres, stecken die offenen Rechnungen schon darin, dann lass die Liste der offenen Posten weg.
2. Prüfe die Zuordnung der Spalten. Unter jedem Feld steht ein Wert aus deiner Datei.
3. Die Prüfung zeigt Fehler, Doppeltes und bei Zahlen die Summenprobe Soll gleich Haben. Bis hierher ist nichts gespeichert.
4. Mit **übernehmen** sichert die App zuerst den bisherigen Stand und übernimmt dann alles auf einmal.

Unter **Bisherige Importe** machst du einen ganzen Import rückgängig, solange nichts davon festgeschrieben ist. Vergleiche danach die Summen mit deinem alten Programm.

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

## Updates

Gibt es eine neue Version, steht das unten in der Seitenleiste. Du entscheidest, wann sie eingespielt wird. Die App prüft vorher die Signatur und sichert deine Buchhaltung als `Stand-vor-Update-….sqlite` in den Datenordner. Klappt etwas nicht, läuft deine bisherige Version weiter.

Sind Updates eingerichtet, fragt die App beim ersten Start einmal, ob sie täglich nach neuen Versionen suchen darf. Ohne dein Ja sucht sie nie von selbst. Schließt du die Frage ohne Antwort, kommt sie beim nächsten Start wieder.

Unter **Einstellungen › Sicherung und Daten** änderst du deine Antwort. **Jetzt suchen** geht dort jederzeit, egal wie du geantwortet hast. Steht dort, dass noch keine Updates eingerichtet sind, installierst du neue Versionen von Hand über die alte. Auch von 0.1.0 wechselst du von Hand, diese Version hatte noch keine Suche. Deine Daten bleiben dabei erhalten.

## AI nutzen

Ab Version 0.3.0. AI ist freiwillig und von Haus aus aus. Alles in Buchhaltungspro funktioniert auch ohne sie. Es gibt zwei Wege: einen AI-Anbieter direkt in der App oder deine eigene AI-App.

Für den Anbieter brauchst du einen eigenen API-Schlüssel von OpenAI, Claude, Gemini oder Grok. Der Anbieter rechnet die Nutzung mit dir ab.

1. Öffne **Einstellungen › AI-Zugriff** und wähle den Anbieter. Der Knopf dort öffnet die Seite, auf der du den Schlüssel anlegst. Bei Gemini braucht der Schlüssel eine aktive Abrechnung.
2. Hinterlege den Schlüssel. Er liegt auf dem Mac im Schlüsselbund, unter Windows in der Anmeldeinformationsverwaltung.
3. Klicke im Belegeingang auf **AI fragen**, beim Import einer Tabelle auf **AI ordnet zu** oder öffne links den **AI-Chat**.

Vor dem ersten Senden siehst du den Empfänger und die Daten im Wortlaut. Ohne dein Ja geht nichts hinaus. Die Zustimmung gilt je Firma, Anbieter und Zweck, und du kannst sie widerrufen. Bilder und PDF-Dateien verlassen den Rechner dabei nicht, nur der gelesene Text.

Die AI schlägt vor, du bestätigst unter **Vorschläge**. Ihre Antworten können falsch sein.

Ein Abo wie Claude Pro oder ChatGPT Plus lässt sich hier in der App nicht nutzen. Verbinde dafür deine eigene AI-App.

## Eigene AI-App verbinden

Ab Version 0.3.0. MCP ist eine gemeinsame Sprache, über die eine AI-App andere Programme auf deinem Rechner benutzen kann. Die Verbindung läuft nur auf deinem Rechner und ist aus dem Netzwerk nicht erreichbar.

1. Öffne **Einstellungen › AI-Zugriff** und erlaube **Lesen**, **Vorschlagen** oder beides. Die Freigabe gilt für die Firma, die gerade offen ist.
2. Wähle deine AI-App und folge den Schritten, alles Nötige lässt sich dort kopieren. Es gibt sie für Claude Desktop, Claude Code, ChatGPT-Desktop, Codex, Antigravity, Gemini CLI und Grok Build. Für andere Apps stehen dort Programm und Argument.
3. Starte die AI-App neu.

ChatGPT im Browser und Grok im Browser oder in den Grok-Apps können sich nicht verbinden, weil sie kein Programm auf deinem Rechner starten.

Was deine AI-App liest, schickt sie in der Regel an ihren Anbieter: Anthropic, OpenAI, Google oder xAI. Dazu gehören Namen, Beträge und oft IBAN und Adressen aus deinen Belegen. Kläre vorher, ob du das mit den Daten deiner Kunden und Lieferanten darfst.

Buchen, ändern und festschreiben kann die AI-App nie. Ihre Vorschläge warten unter **Vorschläge** in der linken Leiste. Du bestätigst sie einzeln oder zusammen und nimmst sie unter **Erledigt** zurück, solange nichts festgeschrieben ist. Jeder Aufruf steht unter **Zugriffe**. Zum Trennen schaltest du beide Rechte aus.

## Hilfe in der App

Das Fragezeichen oben rechts oder `F1` erklärt den Bildschirm, auf dem du gerade bist. Darunter durchsuchst du alle häufigen Fragen. Das geht ohne Internet.

## Tastenkürzel

Unter Windows steht `Strg` für `⌘` und `Alt` für `⌥`. Mit `?` zeigt die App die ganze Liste.

| Kürzel | Wirkung |
|---|---|
| `F1` | Hilfe zum aktuellen Bildschirm |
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

Belege und Buchungen verlassen den Rechner nur, wenn du sie exportierst oder einen Cloud-Ordner für die Sicherung wählst. Auch an eine AI gehen Daten nur, wenn du dem Senden an einen Anbieter zustimmst oder deiner AI-App das Lesen erlaubst. Nach Updates sucht die App nur, wenn du zugestimmt hast oder selbst auf **Jetzt suchen** klickst. GitHub sieht dabei deine Internetadresse, aber nichts aus deiner Buchhaltung. Eine Rückmeldung sendet sie erst, wenn du sie abschickst. Fehlerberichte ohne Nachfrage gibt es nur, wenn du sie in den Einstellungen einschaltest.

## Was die App nicht kann

- Bank, ELSTER, DATEV und E-Mail sind nicht direkt verbunden.
- Die AI bucht nicht. Sie braucht deinen eigenen API-Schlüssel oder deine eigene AI-App.
- Lohnabrechnung, Shop-Anbindung, Kostenstellen und mehrere Nutzer gibt es nicht.
- Die Kasse ist ein Kassenbuch, keine Registrierkasse mit technischer Sicherheitseinrichtung.
- DATEV-Datei, XRechnung und SEPA-Datei sind nicht amtlich geprüft. Teste die erste Datei jeder Art mit deiner Kanzlei, deinem Empfänger und deiner Bank.
- Kontonummern und Kennzahlen für 2027 sind nicht amtlich abgeglichen.
- Die App ist nicht GoBD-zertifiziert und ersetzt keine Steuerberatung.
