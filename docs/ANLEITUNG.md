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

## Dein Land

Buchhaltungspro kennt Deutschland, Österreich und die Schweiz. Vom Land hängen Konten, Steuersätze, Währung, Rechnungen, Auswertungen, Fristen und die Hilfe in der App ab. Du kannst Firmen aus allen drei Ländern nebeneinander führen.

**So entsteht die Vorgabe.** Bei einer neuen Firma nimmt die App die Region deines Computers. Auf dem Mac steht sie unter **Systemeinstellungen › Allgemein › Sprache & Region**, unter Windows in den Einstellungen bei **Zeit und Sprache**. Die Sprache und dein Standort zählen nicht. Bei jeder anderen Region ist Deutschland voreingestellt.

**So änderst du es.** Beim Anlegen der Firma und bei „Erst mit Beispielen ausprobieren“ wählst du ein anderes Land. Später geht es unter **Einstellungen › Firma und Steuer**, solange die Firma leer ist. Mit der ersten Buchung, dem ersten Beleg, der ersten Rechnung oder dem ersten Bankumsatz steht das Land fest. Dann legst du eine neue Firma an.

Für Österreich und die Schweiz ist das die erste Fassung. Lass deine Steuerberatung oder deinen Treuhänder die erste Abrechnung ansehen. Die Regeln stammen überwiegend aus amtlichen Quellen, eine Kanzlei hat sie nicht geprüft.

### Deutschland

**Das geht:** SKR03 und SKR04, 19 und 7 %, Kleinunternehmer, EÜR, BWA, Werte für die Umsatzsteuer-Voranmeldung und die Zusammenfassende Meldung. Rechnungen als PDF mit GiroCode oder als XRechnung, SEPA-Datei, Buchungsdatei im DATEV-Format.

**Das geht nicht:** Übertragung an ELSTER, Bilanz und Jahresabschluss. Für GmbH und UG erstellt den Abschluss deine Kanzlei. Der Rest steht unter [Was die App nicht kann](#was-die-app-nicht-kann).

### Österreich

**Das geht:** 20, 13, 10 und 4,9 % Umsatzsteuer, Kleinunternehmer, Übergang der Steuerschuld, Lieferungen und Leistungen in die EU, Ausfuhr. UVA und Zusammenfassende Meldung als Werte zum Übertragen, Einnahmen-Ausgaben-Rechnung, Rechnungen mit GiroCode, SEPA-Datei, Kassabuch, Anlagen. Für deine Kanzlei gibt es die Buchungen als CSV und Excel.

**Das geht nicht:**

- Registrierkasse und Signatur nach RKSV. Du brauchst eine ab 15.000 € Jahresumsatz, wenn davon mehr als 7.500 € bar eingehen. Karte vor Ort zählt als bar. Einen Beleg gibst du ab dem ersten Barumsatz.
- Übermittlung an FinanzOnline und eine XML-Datei dafür.
- E-Rechnungen an den Bund (ebInterface, Peppol).
- Bilanz und Jahresabschluss. Für eine GmbH und alle anderen, die bilanzieren, ist die App nicht gedacht.
- 19 % in Jungholz und Mittelberg, pauschalierte Landwirtschaft, Photovoltaik mit 0 %, Dreiecksgeschäfte, Differenzbesteuerung.
- Investitionsfreibetrag, Gewinnfreibetrag, Basispauschalierung, Arbeitsplatzpauschale, degressive Abschreibung.
- Lohnverrechnung.
- Rechnungen über einzelne steuerfreie Umsätze, wenn du sonst umsatzsteuerpflichtig bist. Die schreibst du außerhalb und buchst sie hier.
- Istbesteuerung mit über 2.000.000 € Vorjahresumsatz. Dann zählt die Vorsteuer schon mit der Rechnung, die App rechnet sie mit der Zahlung.
- Kennzahlen der UVA für 2027. Die App nutzt die von 2026, die Vorgaben waren noch nicht veröffentlicht.

### Schweiz

Noch nie Buchhaltung gemacht? Die ersten Schritte in der richtigen Reihenfolge und wann du einen Treuhänder brauchst, stehen in der Hilfe der App unter „Wie fange ich in der Schweiz an?“.

**Das geht:** Franken, 8,1, 2,6 und 3,8 % MWST, für Leistungen bis Ende 2023 die früheren Sätze. Abrechnung effektiv oder mit Saldosteuersatz, nach vereinbarten oder vereinnahmten Entgelten. Rechnungen mit QR-Zahlteil, eingehende QR-Rechnungen aus PDF und Foto, Zahlungsdatei im Inland (pain.001), Kontoauszug camt.053, Erfolgsrechnung, Kassabuch, Anlagen. Für deinen Treuhänder gibt es die Buchungen als CSV und Excel.

**Das geht nicht:**

- Übermittlung an die ESTV und eine XML-Datei nach eCH-0217.
- Jahresrechnung mit Bilanz und Anhang. Eine GmbH oder AG kann laufend buchen, der Abschluss bleibt beim Treuhänder.
- Rechnungen, Konten und Zahlungen in Euro oder anderen Währungen.
- Jährliche MWST-Abrechnung mit Raten, Gruppen, Meldeverfahren, Margenbesteuerung, Option, Einlageentsteuerung, Vorsteuerkorrektur und -kürzung, Privatanteile. Die Ziffern 205, 225, 280, 410, 415, 420, 900 und 910 trägst du selbst ein.
- Pauschalsteuersätze für Gemeinwesen.
- Lohnbuchhaltung, Verrechnungssteuer, kantonale Regeln.
- eBill, Lastschrift und Alternative Verfahren im Zahlteil.
- Oberfläche und Rechnungen in anderen Sprachen als Deutsch.

Die Zahlungsdatei ist noch bei keiner Schweizer Bank getestet, das Schema dafür lag beim Bau nicht vor. Teste sie zuerst mit einem kleinen Betrag.

## Aus einem anderen Programm umsteigen

Unter **Einstellungen › Sicherung und Daten › Daten übernehmen** holst du Kontakte, Anfangsbestände, offene Posten und Buchungen in die App. Exportiere sie im alten Programm als CSV oder Excel (XLSX), in Deutschland geht auch das DATEV-Format. Ein ZIP öffnet die App selbst. In Österreich und der Schweiz nimmst du für Buchungen die Konten und Steuerschlüssel deines Landes.

Für Deutschland gilt: Das ZIP aus dem DATEV-Export von Lexware Office, dessen Kontaktvorlage und Kontakte aus sevDesk erkennt die App. Geprüft ist das nur mit nachgebauten Beispieldateien, nicht mit einem echten Export.

1. Zieh alle Dateien zusammen ins Fenster. Die App erkennt an den Überschriften, was darin steckt, und geht sie in der richtigen Reihenfolge mit dir durch. Liegt sie daneben, stellst du unter **Enthält** um. Übernimmst du alle Buchungen des Jahres, stecken die offenen Rechnungen schon darin, dann lass die Liste der offenen Posten weg.
2. Prüfe die Zuordnung der Spalten. Unter jedem Feld steht ein Wert aus deiner Datei.
3. Die Prüfung zeigt Fehler, Doppeltes und bei Zahlen die Summenprobe Soll gleich Haben. Bis hierher ist nichts gespeichert.
4. Mit **übernehmen** sichert die App zuerst den bisherigen Stand und übernimmt dann alles auf einmal.

Unter **Bisherige Importe** machst du einen ganzen Import rückgängig, solange nichts davon festgeschrieben ist. Vergleiche danach die Summen mit deinem alten Programm.

## Der erste Beleg

1. Beim ersten Start wählst du, ob du deine Firma einrichtest oder mit einer erfundenen Demo-Firma aus deinem Land übst. In der Demo kannst du nichts kaputtmachen.
2. Zieh eine PDF-Rechnung oder ein Foto ins Fenster. Die App liest Lieferant, Datum, Betrag, Steuersatz und Rechnungsnummer. Gelb markiert ist, was sie gelesen hat.
3. Vergleiche die Felder mit dem Original und ändere, was nicht stimmt.
4. Darunter steht der Buchungsvorschlag mit Konto, Steuerschlüssel und Begründung. Passt das Konto nicht, wähle ein anderes. Die App merkt es sich für diesen Lieferanten.
5. Mit **Buchen** ist der Beleg erledigt. Direkt danach lässt sich das noch zurücknehmen.

## Kontoauszug abgleichen

1. Lade bei deiner Bank den Auszug als CAMT.053 oder CSV herunter.
2. Zieh ihn ins Fenster. Bei CSV prüfst du kurz die Zuordnung der Spalten. Doppelte Umsätze erkennt die App.
3. Zahlungen mit passendem Beleg ordnet sie selbst zu. Was übrig bleibt, steht unter **Aufgaben**: Beleg nachreichen, Vorschlag annehmen oder ohne Beleg auf ein Konto buchen.

Der Auszug muss in der Währung deiner Firma sein, sonst lehnt die App ihn ab. In der Schweiz ordnet sie Zahlungen auch über die QR- oder Creditor-Referenz zu, wenn Betrag und Firma passen.

### Mehrere Bankkonten

Unter **Bank › Konto anlegen** legst du jedes Konto mit IBAN und Anfangsbestand an. Je Konto liest du eine eigene Datei ein. Bei CAMT.053 erkennt die App das Konto an der IBAN, bei CSV wählst du es aus. So viele Konten passen in eine Firma:

| Land | Bankkonten | Nummern ab dem vierten Konto |
|---|---|---|
| Deutschland, SKR03 | 9 | 1230 bis 1280 in Zehnerschritten |
| Deutschland, SKR04 | 9 | 1830 bis 1880 in Zehnerschritten |
| Österreich | 85 | 2803 bis 2884 |
| Schweiz | 26 | 1022 bis 1044 |

In Österreich und der Schweiz hat die App diese Nummern selbst zugeordnet, sie sind keine amtliche Vorgabe. Ist eine Nummer in deiner Firma schon vergeben, überspringt die App sie, und es passen entsprechend weniger Konten hinein. Das Sachkonto entsteht erst, wenn du das Bankkonto anlegst.

Überweist du Geld zwischen deinen eigenen Konten, schlägt die App unter **Aufgaben** ein Zwischenkonto vor, den Geldtransit. In Österreich heißt es „Schwebende Geldbewegungen“. Buche beide Seiten darauf, dann zählt die Umbuchung weder als Einnahme noch als Ausgabe.

## Rechnungen schreiben

Neue Rechnung mit `⌘N` oder `Strg+N`. Solange sie Entwurf ist, kannst du alles ändern. Mit **Rechnung stellen** bekommt sie ihre Nummer und wird gebucht, danach geht nur noch Storno. Du sicherst sie als PDF, in Deutschland auch als XRechnung, und verschickst sie aus deinem Mailprogramm. Fehlt eine Pflichtangabe deines Landes, sagt die App vorher, welche.

In der Schweiz druckt die App Zahlteil und Empfangsschein auf das PDF. Dafür trägst du unter **Einstellungen › Firma und Steuer** Adresse und IBAN ein. Ob es eine QR-IBAN ist, erkennt sie selbst. Fehlt etwas, steht statt des Zahlteils ein Hinweis in der App.

### Dein Logo

Unter **Einstellungen › Firma und Steuer › Logo** wählst du ein Bild, ersetzt es oder entfernst es wieder. Das Logo gilt für diese Firma und steht oben rechts auf Rechnungen, Angeboten, Stornorechnungen und Mahnungen.

- PNG oder JPG, höchstens 10 MB, 10.000 Bildpunkte je Seite und 25 Millionen Bildpunkte insgesamt, mindestens 16 je Seite. JPG in Druckfarben (CMYK) lehnt die App ab.
- Es wird höchstens 60 mm breit und 25 mm hoch. Kleine Bilder bleiben kleiner, damit sie scharf sind. Ab 340 Bildpunkten Breite oder 144 Höhe nutzt es den ganzen Platz.
- Durchsichtige Stellen bleiben durchsichtig. Farbprofile übernimmt die App nicht, kräftige Farben können deshalb leicht abweichen.
- Ort, Kamera und andere Zusatzdaten entfernt sie vor dem Speichern.
- Ist der Firmenname so lang, dass kein Platz bleibt, hat er Vorrang und das Logo fehlt.
- Schon gestellte Rechnungen ändern sich nicht.
- Sicherungen nehmen das Logo mit. An eine AI, über MCP oder in eine Rückmeldung geht es nie.

## Monat abschließen

**Monatsabschluss** zeigt, was noch fehlt, zum Beispiel ungebuchte Belege oder ein lückenhafter Auszug. Danach schreibst du den Monat fest. Festgeschriebene Buchungen änderst du nur noch per Storno, das Protokoll hält jede Änderung fest.

- **Umsatzsteuer:** Unter **Auswertungen** stehen die Werte je Kennzahl oder Ziffer. Du überträgst sie selbst, in Deutschland in ELSTER, in Österreich in FinanzOnline, in der Schweiz in das Portal der ESTV.
- **Steuerberatung:** Unter **Export** sicherst du in Deutschland eine Buchungsdatei im DATEV-Format, in Österreich und der Schweiz die Buchungen als CSV oder Excel. Lass den ersten Export von deiner Kanzlei testen.

## Sichern

Unter **Einstellungen › Sicherung und Daten** richtest du eine verschlüsselte Sicherung ein, zum Beispiel auf einem USB-Stick, einer externen Platte oder in einem anderen Ordner. Eine Cloud wie iCloud Drive, OneDrive oder Nextcloud geht auch, nötig ist sie nicht. Nimm nicht die Platte, auf der die App läuft, sonst ist die Sicherung bei einem Geräteschaden auch weg. Bewahre Kennwort und Notfallblatt getrennt davon auf. Ohne sie kommt niemand mehr an die Sicherung, auch wir nicht.

## Updates

Gibt es eine neue Version, steht das unten in der Seitenleiste. Du entscheidest, wann sie eingespielt wird. Die App prüft vorher die Signatur und sichert deine Buchhaltung als `Stand-vor-Update-….sqlite` in den Datenordner. Klappt etwas nicht, läuft deine bisherige Version weiter.

Sind Updates eingerichtet, fragt die App beim ersten Start einmal, ob sie täglich nach neuen Versionen suchen darf. Ohne dein Ja sucht sie nie von selbst. Schließt du die Frage ohne Antwort, kommt sie beim nächsten Start wieder.

Unter **Einstellungen › Sicherung und Daten** änderst du deine Antwort. **Jetzt suchen** geht dort jederzeit, egal wie du geantwortet hast. Steht dort, dass noch keine Updates eingerichtet sind, installierst du neue Versionen von Hand über die alte. Auch von 0.1.0 wechselst du von Hand, diese Version hatte noch keine Suche. Deine Daten bleiben dabei erhalten.

## AI nutzen

AI ist freiwillig und von Haus aus aus. Alles in Buchhaltungspro funktioniert auch ohne sie. Hast du ein AI-Abo, brauchst du keinen API-Schlüssel. Alle Wege stehen unter **Einstellungen › AI-Zugriff**.

| Dein Abo | So geht es |
|---|---|
| ChatGPT | direkt in Buchhaltungspro, ab Version 0.4.0 |
| Claude | über die Claude-App |
| Gemini | über Antigravity, die AI-App von Google |
| Grok | über Grok Build, die AI-App von xAI |

Claude erlaubt die Anmeldung mit dem Abo in fremden Apps nicht. Bei Gemini und Grok ist der Weg ebenfalls die eigene AI-App, siehe [Eigene AI-App verbinden](#eigene-ai-app-verbinden). Anmeldedaten anderer Programme liest Buchhaltungspro nie.

### Mit ChatGPT anmelden

1. Klicke bei ChatGPT auf **Continue with ChatGPT**. Dein Browser öffnet sich, dort meldest du dich an und stimmst zu.
2. Geh zurück zu Buchhaltungspro. Dort stehen jetzt die E-Mail deines Kontos und die Modelle, die es anbietet.
3. Klicke im Belegeingang auf **AI fragen**, beim Import einer Tabelle auf **AI ordnet zu** oder öffne links den **AI-Chat**.

Die Anfragen zählen zur Nutzung deines ChatGPT-Abos. Ist seine Grenze erreicht, sagt es die App, und **Nutzung verwalten** öffnet die passende Seite bei ChatGPT. Auf einen API-Schlüssel weicht sie nie von selbst aus. Für ein anderes Konto meldest du dich ab und neu an. Beim Abmelden gibt die App den Zugang bei OpenAI zurück und löscht ihn von deinem Rechner.

### API-Schlüssel oder OpenRouter

Dieser Weg steht eingeklappt unter den Abos. Ein API-Schlüssel von OpenAI, Claude, Gemini oder Grok rechnet jede Anfrage einzeln mit dir ab. Bei Gemini braucht er eine aktive Abrechnung, bei Grok Guthaben.

OpenRouter ist kein Abo. Es kostet Guthaben und gibt die Daten an den Anbieter des gewählten Modells weiter. Du verbindest es per Klick, auf Wunsch mit einem Limit in US-Dollar, oder trägst einen Schlüssel von Hand ein.

Anmeldung und Schlüssel liegen auf dem Mac im Schlüsselbund, unter Windows in der Anmeldeinformationsverwaltung.

### Was hinausgeht

Vor dem ersten Senden siehst du den Empfänger und die Daten im Wortlaut. Ohne dein Ja geht nichts hinaus. Die Zustimmung gilt je Firma, Anbieter und Zweck, und du kannst sie widerrufen. Für dein ChatGPT-Abo und einen Schlüssel von OpenAI gibst du sie getrennt. Bilder und PDF-Dateien verlassen den Rechner dabei nicht, nur der gelesene Text.

Die AI schlägt vor, du bestätigst unter **Vorschläge**. Ihre Antworten können falsch sein.

### Was bei der AI noch nicht geprüft ist

- Die Anmeldung mit ChatGPT ist auf dem Mac mit einem echten Abo geprüft, unter Windows bisher nur mit einem nachgestellten Dienst.
- Die Verbindung mit OpenRouter ist noch nicht mit einem echten Konto geprüft, bisher nur mit einem nachgestellten Dienst.
- Die Erweiterung für Claude ist noch nicht mit der echten Claude-App geprüft. Klappt sie bei dir nicht, nimm den Weg von Hand.

## Eigene AI-App verbinden

MCP ist eine gemeinsame Sprache, über die eine AI-App andere Programme auf deinem Rechner benutzen kann. Die Verbindung läuft nur auf deinem Rechner und ist aus dem Netzwerk nicht erreichbar.

1. Öffne **Einstellungen › AI-Zugriff** und klicke auf **Claude verbinden**, **Gemini verbinden** oder **Grok verbinden**. Die App fragt, ob deine AI-App lesen darf. Die Freigabe gilt für die Firma, die gerade offen ist. **Vorschlagen** erlaubst du mit dem Schalter darunter.
2. Folge den Schritten für deine AI-App, alles Nötige lässt sich dort kopieren. Es gibt sie für Claude Desktop, Claude Code, ChatGPT-Desktop, Codex, Antigravity, Gemini CLI und Grok Build. Für andere Apps stehen dort Programm und Argument.
3. Starte die AI-App neu.

Bei Claude Desktop geht es ab Version 0.4.0 kürzer: **Erweiterung für Claude öffnen** legt eine Datei an und öffnet sie mit der Claude-App, dort bestätigst du die Installation. Die Verbindung bleibt nach einem Update von Buchhaltungspro bestehen. Die Einstellungen anderer Programme ändert Buchhaltungspro nicht.

ChatGPT im Browser und Grok im Browser oder in den Grok-Apps können sich nicht verbinden, weil sie kein Programm auf deinem Rechner starten.

Was deine AI-App liest, schickt sie in der Regel an ihren Anbieter: Anthropic, OpenAI, Google oder xAI. Dazu gehören Namen, Beträge und oft IBAN und Adressen aus deinen Belegen. Kläre vorher, ob du das mit den Daten deiner Kunden und Lieferanten darfst.

Buchen, ändern und festschreiben kann die AI-App nie. Ihre Vorschläge warten unter **Vorschläge** in der linken Leiste. Du bestätigst sie einzeln oder zusammen und nimmst sie unter **Erledigt** zurück, solange nichts festgeschrieben ist. Jeder Aufruf steht unter **Zugriffe**. Zum Trennen schaltest du beide Rechte aus.

## Hilfe in der App

Das Fragezeichen oben rechts oder `F1` erklärt den Bildschirm, auf dem du gerade bist. Darunter durchsuchst du alle häufigen Fragen. Du siehst die Artikel für das Land der offenen Firma. Das geht ohne Internet.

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

Belege und Buchungen verlassen den Rechner nur, wenn du sie exportierst oder für die Sicherung freiwillig einen Cloud-Ordner wählst. Auch an eine AI gehen Daten nur, wenn du dem Senden an einen Anbieter zustimmst oder deiner AI-App das Lesen erlaubst. Nach Updates sucht die App nur, wenn du zugestimmt hast oder selbst auf **Jetzt suchen** klickst. GitHub sieht dabei deine Internetadresse, aber nichts aus deiner Buchhaltung. Eine Rückmeldung sendet sie erst, wenn du sie abschickst. Fehlerberichte ohne Nachfrage gibt es nur, wenn du sie in den Einstellungen einschaltest.

## Was die App nicht kann

Das gilt in allen drei Ländern. Was nur in deinem Land fehlt, steht unter [Dein Land](#dein-land).

- Bank, ELSTER, FinanzOnline, das Portal der ESTV, DATEV und E-Mail sind nicht direkt verbunden.
- Die AI bucht nicht. Sie braucht dein eigenes AI-Abo oder einen API-Schlüssel.
- Lohnabrechnung, Shop-Anbindung, Kostenstellen und mehrere Nutzer gibt es nicht.
- Die Kasse ist ein Kassenbuch, keine Registrierkasse mit technischer Sicherheitseinrichtung.
- DATEV-Datei, XRechnung und Zahlungsdateien sind nicht amtlich geprüft. Teste die erste Datei jeder Art mit deiner Kanzlei, deinem Empfänger und deiner Bank.
- Kontonummern und Kennzahlen für 2027 sind nicht amtlich abgeglichen.
- Die App hat kein GoBD-Testat und ersetzt weder Steuerberatung noch Treuhänder.
