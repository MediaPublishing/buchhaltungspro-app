# Webseite

Statische Seite für https://buchhaltungspro.pages.dev/ mit einer kleinen Cloudflare-Funktion für Rückmeldungen.

- `npm ci`, dann `node build.mjs`: baut nach `dist/` und prüft Kopfzeile, Fußzeile und Favicons.
- `wrangler pages dev`: Vorschau auf dem eigenen Rechner.
- `wrangler pages deploy dist --project-name buchhaltungspro --branch main`: veröffentlicht die Seite.

Rückmeldungen von der Seite und aus der App landen in der D1-Datenbank `buchhaltungspro-rueckmeldungen-eu`, mit fester EU-Bindung angelegt und in `wrangler.toml` eingetragen. Lesen: `wrangler d1 execute buchhaltungspro-rueckmeldungen-eu --remote --command "SELECT * FROM rueckmeldungen ORDER BY angelegt DESC"`. Fehlt die Datenbank, bleibt das Formular versteckt. Gespeichert werden Art, Nachricht, Datum, die freiwillige E-Mail-Adresse und aus der App eine feste Liste technischer Angaben, keine IP-Adresse. `node pruefung.mjs` prüft die Annahme. Einträge älter als 180 Tage werden gelöscht.

Alle Bilder zeigen die echte App mit der erfundenen Demo-Firma. Für schärfere Bilder gibt es die Umgebungsvariable `BP_BILDBREITE`.
