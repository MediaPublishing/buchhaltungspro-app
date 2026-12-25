CREATE TABLE IF NOT EXISTS rueckmeldungen (id TEXT PRIMARY KEY, art TEXT NOT NULL, text TEXT NOT NULL, kontakt TEXT NOT NULL DEFAULT '', technik TEXT NOT NULL DEFAULT '', angelegt TEXT NOT NULL DEFAULT (datetime('now')));
CREATE INDEX IF NOT EXISTS rueckmeldungen_angelegt ON rueckmeldungen(angelegt);
