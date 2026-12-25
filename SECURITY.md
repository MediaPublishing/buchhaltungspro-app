# Sicherheit

Melde Sicherheitslücken bitte vertraulich über **Security › Report a vulnerability** in diesem Projekt, nicht als öffentliches Issue. Schreib dazu, welche Version und welches System betroffen sind und wie sich das Problem mit der Demo-Firma zeigen lässt. Schick keine echte Datenbank, keine Belege und kein Kennwort.

Unterstützt wird jeweils die neueste Version.

## Was die App schützt und was nicht

- Belege und Buchungen liegen in einer SQLite-Datei auf dem Rechner. Diese Datei ist nicht verschlüsselt. Nutze FileVault oder BitLocker und ein gutes Anmeldekennwort.
- Die Sicherung in einen Cloud-Ordner wird vorher verschlüsselt (Argon2id, XChaCha20-Poly1305).
- Die Texterkennung läuft lokal über Bordmittel des Systems.
- Ins Netz geht die App nur für Rückmeldungen, die du abschickst, und für Fehlerberichte, wenn du sie eingeschaltet hast. Der Inhalt steht vorher im Fenster.
- Ein unabhängiges Sicherheitsaudit gab es noch nicht.
