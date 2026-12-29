//! SQLite-Ablage: Schema, Schutz festgeschriebener Buchungen, Protokoll und kleine Helfer.
use crate::{chart, land::{Land, Regeln}, money::Cents, posting::{self, Line}, tax};
use rusqlite::{params, types::ValueRef, Connection, OptionalExtension, ToSql};
use serde_json::{json, Map, Value};
use std::path::Path;

pub type Res<T> = Result<T, String>;

pub fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

const SCHEMA: &str = r#"
CREATE TABLE companies(
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, legal_form TEXT NOT NULL DEFAULT '', owner TEXT NOT NULL DEFAULT '',
  street TEXT NOT NULL DEFAULT '', zip TEXT NOT NULL DEFAULT '', city TEXT NOT NULL DEFAULT '', country TEXT NOT NULL DEFAULT 'DE',
  tax_no TEXT NOT NULL DEFAULT '', vat_id TEXT NOT NULL DEFAULT '', email TEXT NOT NULL DEFAULT '', phone TEXT NOT NULL DEFAULT '',
  iban TEXT NOT NULL DEFAULT '', bic TEXT NOT NULL DEFAULT '', bank_name TEXT NOT NULL DEFAULT '',
  chart TEXT NOT NULL CHECK(chart IN ('SKR03','SKR04')), vat_method TEXT NOT NULL DEFAULT 'soll' CHECK(vat_method IN ('soll','ist')),
  vat_period TEXT NOT NULL DEFAULT 'monat', small_business INTEGER NOT NULL DEFAULT 0,
  datev_berater TEXT NOT NULL DEFAULT '', datev_mandant TEXT NOT NULL DEFAULT '',
  invoice_prefix TEXT NOT NULL DEFAULT 'RE', invoice_next INTEGER NOT NULL DEFAULT 1, offer_next INTEGER NOT NULL DEFAULT 1,
  payment_days INTEGER NOT NULL DEFAULT 14, locked_until TEXT NOT NULL DEFAULT '', is_demo INTEGER NOT NULL DEFAULT 0,
  created TEXT NOT NULL);
CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE accounts(
  company_id INTEGER NOT NULL REFERENCES companies(id), no TEXT NOT NULL, name TEXT NOT NULL, kind TEXT NOT NULL, key TEXT NOT NULL DEFAULT '',
  auto TEXT NOT NULL DEFAULT '', usual TEXT NOT NULL DEFAULT 'OHNE', euer TEXT NOT NULL DEFAULT '', bwa TEXT NOT NULL DEFAULT '',
  custom INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(company_id, no)) WITHOUT ROWID;
CREATE TABLE contacts(
  id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL REFERENCES companies(id), name TEXT NOT NULL,
  is_supplier INTEGER NOT NULL DEFAULT 0, is_customer INTEGER NOT NULL DEFAULT 0,
  street TEXT NOT NULL DEFAULT '', zip TEXT NOT NULL DEFAULT '', city TEXT NOT NULL DEFAULT '', country TEXT NOT NULL DEFAULT 'DE',
  vat_id TEXT NOT NULL DEFAULT '', iban TEXT NOT NULL DEFAULT '', email TEXT NOT NULL DEFAULT '', phone TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '', payment_days INTEGER, creditor_no TEXT, debtor_no TEXT, created TEXT NOT NULL);
CREATE INDEX contacts_company ON contacts(company_id, name);
CREATE TABLE aliases(company_id INTEGER NOT NULL, alias TEXT NOT NULL, contact_id INTEGER NOT NULL REFERENCES contacts(id), PRIMARY KEY(company_id, alias));
CREATE TABLE files(id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL, sha256 TEXT NOT NULL, name TEXT NOT NULL, mime TEXT NOT NULL,
  bytes BLOB NOT NULL, page_count INTEGER NOT NULL DEFAULT 1, created TEXT NOT NULL);
CREATE TABLE pages(file_id INTEGER NOT NULL REFERENCES files(id), page INTEGER NOT NULL, mime TEXT NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL,
  bytes BLOB NOT NULL, PRIMARY KEY(file_id, page));
CREATE TABLE documents(
  id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL REFERENCES companies(id), file_id INTEGER REFERENCES files(id),
  direction TEXT NOT NULL CHECK(direction IN ('eingang','ausgang')), status TEXT NOT NULL DEFAULT 'neu' CHECK(status IN ('neu','gebucht','storniert','verworfen')),
  contact_id INTEGER REFERENCES contacts(id), partner TEXT NOT NULL DEFAULT '', number TEXT NOT NULL DEFAULT '',
  doc_date TEXT NOT NULL DEFAULT '', service_date TEXT NOT NULL DEFAULT '', due_date TEXT NOT NULL DEFAULT '',
  gross INTEGER NOT NULL DEFAULT 0, tax_amount INTEGER NOT NULL DEFAULT 0, tax_rate TEXT NOT NULL DEFAULT '', iban TEXT NOT NULL DEFAULT '', vat_id TEXT NOT NULL DEFAULT '',
  paid_by TEXT NOT NULL DEFAULT 'offen', note TEXT NOT NULL DEFAULT '', read_method TEXT NOT NULL DEFAULT '',
  raw_partner TEXT NOT NULL DEFAULT '', full_text TEXT NOT NULL DEFAULT '', fields_json TEXT NOT NULL DEFAULT '{}', suggestion_json TEXT NOT NULL DEFAULT '{}',
  positions_json TEXT NOT NULL DEFAULT '[]', touched INTEGER NOT NULL DEFAULT 0, entry_id INTEGER, invoice_id INTEGER, created TEXT NOT NULL, booked_at TEXT);
CREATE INDEX documents_company ON documents(company_id, status, doc_date);
CREATE TABLE entries(
  id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL REFERENCES companies(id), no INTEGER, date TEXT NOT NULL, kind TEXT NOT NULL,
  text TEXT NOT NULL DEFAULT '', reference TEXT NOT NULL DEFAULT '', counter TEXT NOT NULL, document_id INTEGER REFERENCES documents(id),
  tx_id INTEGER, contact_id INTEGER, open_item INTEGER NOT NULL DEFAULT 0, locked INTEGER NOT NULL DEFAULT 0, locked_at TEXT,
  storno_of INTEGER REFERENCES entries(id), created TEXT NOT NULL);
CREATE INDEX entries_company ON entries(company_id, date);
CREATE UNIQUE INDEX entries_storno ON entries(storno_of) WHERE storno_of IS NOT NULL;
CREATE TABLE lines(
  id INTEGER PRIMARY KEY, entry_id INTEGER NOT NULL REFERENCES entries(id) ON DELETE CASCADE, account TEXT NOT NULL,
  debit INTEGER NOT NULL CHECK(debit >= 0), credit INTEGER NOT NULL CHECK(credit >= 0), tax TEXT NOT NULL, role TEXT NOT NULL,
  split INTEGER NOT NULL, text TEXT NOT NULL DEFAULT '');
CREATE INDEX lines_entry ON lines(entry_id);
CREATE INDEX lines_account ON lines(account);
CREATE TABLE bank_accounts(
  id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL REFERENCES companies(id), name TEXT NOT NULL, iban TEXT NOT NULL DEFAULT '',
  account TEXT NOT NULL, opening INTEGER NOT NULL DEFAULT 0, opening_date TEXT NOT NULL DEFAULT '', created TEXT NOT NULL);
CREATE TABLE imports(id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL, bank_id INTEGER NOT NULL, name TEXT NOT NULL, format TEXT NOT NULL,
  added INTEGER NOT NULL, duplicates INTEGER NOT NULL, created TEXT NOT NULL);
CREATE TABLE transactions(
  id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL, bank_id INTEGER NOT NULL REFERENCES bank_accounts(id), import_id INTEGER,
  date TEXT NOT NULL, value_date TEXT NOT NULL DEFAULT '', amount INTEGER NOT NULL, name TEXT NOT NULL DEFAULT '', iban TEXT NOT NULL DEFAULT '',
  purpose TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'offen' CHECK(status IN ('offen','erledigt')), auto INTEGER NOT NULL DEFAULT 0,
  reason TEXT NOT NULL DEFAULT '', hash TEXT NOT NULL, UNIQUE(company_id, bank_id, hash));
CREATE INDEX transactions_company ON transactions(company_id, status, date);
CREATE TABLE allocations(
  id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL, document_id INTEGER NOT NULL REFERENCES documents(id), tx_id INTEGER,
  entry_id INTEGER NOT NULL REFERENCES entries(id) ON DELETE CASCADE, date TEXT NOT NULL, amount INTEGER NOT NULL);
CREATE INDEX allocations_doc ON allocations(document_id, date);
CREATE TABLE rules(
  id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL, kind TEXT NOT NULL CHECK(kind IN ('beleg','bank')), pattern TEXT NOT NULL, label TEXT NOT NULL,
  template_json TEXT NOT NULL, hits INTEGER NOT NULL DEFAULT 1, corrected_from TEXT NOT NULL DEFAULT '', active INTEGER NOT NULL DEFAULT 1,
  updated TEXT NOT NULL, UNIQUE(company_id, kind, pattern));
CREATE TABLE invoices(
  id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL, kind TEXT NOT NULL DEFAULT 'rechnung' CHECK(kind IN ('rechnung','angebot','storno')),
  status TEXT NOT NULL DEFAULT 'entwurf' CHECK(status IN ('entwurf','gestellt','storniert')), contact_id INTEGER REFERENCES contacts(id),
  number TEXT NOT NULL DEFAULT '', date TEXT NOT NULL DEFAULT '', service_date TEXT NOT NULL DEFAULT '', due_date TEXT NOT NULL DEFAULT '',
  tax_mode TEXT NOT NULL DEFAULT 'regel', intro TEXT NOT NULL DEFAULT '', outro TEXT NOT NULL DEFAULT '', items_json TEXT NOT NULL DEFAULT '[]',
  net INTEGER NOT NULL DEFAULT 0, tax INTEGER NOT NULL DEFAULT 0, gross INTEGER NOT NULL DEFAULT 0, document_id INTEGER, cancels INTEGER,
  dunning_level INTEGER NOT NULL DEFAULT 0, dunning_date TEXT NOT NULL DEFAULT '', created TEXT NOT NULL);
CREATE TABLE assets(
  id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL, name TEXT NOT NULL, account TEXT NOT NULL, date TEXT NOT NULL, cost INTEGER NOT NULL,
  months INTEGER NOT NULL, document_id INTEGER, created TEXT NOT NULL);
CREATE TABLE exports(id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL, kind TEXT NOT NULL, name TEXT NOT NULL, detail TEXT NOT NULL, created TEXT NOT NULL);
CREATE TABLE audit(
  id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL, at TEXT NOT NULL, action TEXT NOT NULL, object TEXT NOT NULL, object_id INTEGER NOT NULL,
  summary TEXT NOT NULL, detail_json TEXT NOT NULL DEFAULT 'null');
CREATE INDEX audit_company ON audit(company_id, id);

CREATE TRIGGER entry_locked_update BEFORE UPDATE ON entries WHEN OLD.locked = 1
BEGIN SELECT RAISE(ABORT, 'Festgeschriebene Buchungen lassen sich nur per Storno ändern.'); END;
CREATE TRIGGER entry_locked_delete BEFORE DELETE ON entries WHEN OLD.locked = 1
BEGIN SELECT RAISE(ABORT, 'Festgeschriebene Buchungen lassen sich nur per Storno ändern.'); END;
CREATE TRIGGER entry_balance BEFORE UPDATE OF locked ON entries
WHEN NEW.locked = 1 AND (SELECT COALESCE(SUM(debit) - SUM(credit), 1) FROM lines WHERE entry_id = NEW.id) <> 0
BEGIN SELECT RAISE(ABORT, 'Soll und Haben sind nicht gleich, die Buchung kann nicht festgeschrieben werden.'); END;
CREATE TRIGGER line_locked_insert BEFORE INSERT ON lines WHEN (SELECT locked FROM entries WHERE id = NEW.entry_id) = 1
BEGIN SELECT RAISE(ABORT, 'Festgeschriebene Buchungen lassen sich nur per Storno ändern.'); END;
CREATE TRIGGER line_locked_update BEFORE UPDATE ON lines WHEN (SELECT locked FROM entries WHERE id = OLD.entry_id) = 1
BEGIN SELECT RAISE(ABORT, 'Festgeschriebene Buchungen lassen sich nur per Storno ändern.'); END;
CREATE TRIGGER line_locked_delete BEFORE DELETE ON lines WHEN (SELECT locked FROM entries WHERE id = OLD.entry_id) = 1
BEGIN SELECT RAISE(ABORT, 'Festgeschriebene Buchungen lassen sich nur per Storno ändern.'); END;
CREATE TRIGGER audit_update BEFORE UPDATE ON audit BEGIN SELECT RAISE(ABORT, 'Das Änderungsprotokoll ist nicht veränderbar.'); END;
CREATE TRIGGER audit_delete BEFORE DELETE ON audit BEGIN SELECT RAISE(ABORT, 'Das Änderungsprotokoll ist nicht veränderbar.'); END;
PRAGMA user_version = 1;
"#;

pub fn open(path: Option<&Path>) -> Res<Connection> {
    let conn = match path {
        Some(p) => Connection::open(p),
        None => Connection::open_in_memory(),
    }
    .map_err(e)?;
    conn.busy_timeout(std::time::Duration::from_secs(5)).map_err(e)?;
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL;").map_err(e)?;
    if let Some(p) = path {
        keep_old(&conn, p)?;
    }
    migrate(&conn)?;
    Ok(conn)
}

/// Bevor eine neue Version die Datenbank umbaut, bleibt der bisherige Stand als Kopie liegen. Die alte Version kann ihn weiter öffnen.
fn keep_old(c: &Connection, path: &Path) -> Res<()> {
    let v = version(c)?;
    if !(1..VERSION).contains(&v) {
        return Ok(());
    }
    let copy = path.with_file_name(format!("Stand-vor-Aktualisierung-{}.sqlite", chrono::Local::now().format("%Y-%m-%d-%H%M%S-%3f")));
    c.execute("VACUUM INTO ?", [copy.display().to_string()])
        .map(|_| ())
        .map_err(|m| format!("Vor der Aktualisierung ließ sich keine Sicherung anlegen, deshalb blieb alles beim alten Stand: {m}"))
}

/// Neue Spalten statt neuer Tabellen: Zahlungen merken sich, welche Buchung sie ausgleichen, und gestellte Rechnungen ihr PDF.
/// So ändert ein späterer Storno oder ein Umzug des Kunden nichts an alten Zeiträumen und Dokumenten.
const V2: &str = r#"
ALTER TABLE allocations ADD COLUMN item_entry INTEGER;
ALTER TABLE allocations ADD COLUMN item_gross INTEGER NOT NULL DEFAULT 0;
UPDATE allocations SET item_entry=(SELECT MAX(e.id) FROM entries e WHERE e.document_id=allocations.document_id AND e.open_item=1 AND e.storno_of IS NULL AND e.id<allocations.entry_id);
UPDATE allocations SET item_gross=COALESCE((SELECT CASE WHEN e.counter<'7' THEN l.debit-l.credit ELSE l.credit-l.debit END FROM entries e JOIN lines l ON l.entry_id=e.id AND l.role='counter' WHERE e.id=item_entry), 0);
CREATE INDEX allocations_item ON allocations(item_entry, date);
ALTER TABLE invoices ADD COLUMN file_id INTEGER;
UPDATE invoices SET file_id=(SELECT d.file_id FROM documents d WHERE d.id=document_id) WHERE document_id IS NOT NULL;
PRAGMA user_version = 2;
"#;
/// Eigener Steuerstatus für befreite Berufe (§ 4 UStG). Leer heißt: nicht befreit.
const V3: &str = r#"
ALTER TABLE companies ADD COLUMN vat_exempt TEXT NOT NULL DEFAULT '';
PRAGMA user_version = 3;
"#;
/// E-Rechnung, wiederkehrende Rechnungen, Zahlungsdateien, Planung und Kassenzählung
const V4: &str = r#"
ALTER TABLE contacts ADD COLUMN buyer_ref TEXT NOT NULL DEFAULT '';
ALTER TABLE companies ADD COLUMN tax_reserve INTEGER NOT NULL DEFAULT 30;
ALTER TABLE invoices ADD COLUMN xml_file_id INTEGER;
ALTER TABLE invoices ADD COLUMN recurring_id INTEGER;
CREATE TABLE recurring(
  id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL REFERENCES companies(id), contact_id INTEGER NOT NULL REFERENCES contacts(id), label TEXT NOT NULL,
  tax_mode TEXT NOT NULL, intro TEXT NOT NULL DEFAULT '', outro TEXT NOT NULL DEFAULT '', items_json TEXT NOT NULL, gross INTEGER NOT NULL,
  every INTEGER NOT NULL CHECK(every BETWEEN 1 AND 12), day INTEGER NOT NULL, next_date TEXT NOT NULL, end_date TEXT NOT NULL DEFAULT '', arrears INTEGER NOT NULL DEFAULT 0,
  auto INTEGER NOT NULL DEFAULT 0, active INTEGER NOT NULL DEFAULT 1, last_error TEXT NOT NULL DEFAULT '', created TEXT NOT NULL);
CREATE TABLE payment_runs(
  id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL REFERENCES companies(id), bank_id INTEGER NOT NULL REFERENCES bank_accounts(id), date TEXT NOT NULL,
  message_id TEXT NOT NULL, count INTEGER NOT NULL, total INTEGER NOT NULL, created TEXT NOT NULL);
CREATE TABLE payment_items(
  id INTEGER PRIMARY KEY, run_id INTEGER NOT NULL REFERENCES payment_runs(id) ON DELETE CASCADE, document_id INTEGER NOT NULL REFERENCES documents(id), amount INTEGER NOT NULL);
CREATE INDEX payment_items_doc ON payment_items(document_id);
CREATE TABLE plan_items(
  id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL REFERENCES companies(id), label TEXT NOT NULL, amount INTEGER NOT NULL, date TEXT NOT NULL,
  every INTEGER NOT NULL DEFAULT 0, end_date TEXT NOT NULL DEFAULT '', created TEXT NOT NULL);
CREATE TABLE cash_counts(
  id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL REFERENCES companies(id), date TEXT NOT NULL, counted INTEGER NOT NULL, book INTEGER NOT NULL,
  detail_json TEXT NOT NULL DEFAULT '{}', created TEXT NOT NULL);
PRAGMA user_version = 4;
"#;
/// Umstieg von anderen Programmen: Jede übernommene Zeile merkt sich ihren Import, damit er sich ganz zurücknehmen lässt.
const V5: &str = r#"
CREATE TABLE takeovers(
  id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL REFERENCES companies(id), kind TEXT NOT NULL, name TEXT NOT NULL, format TEXT NOT NULL, sha256 TEXT NOT NULL,
  count INTEGER NOT NULL DEFAULT 0, debit INTEGER NOT NULL DEFAULT 0, credit INTEGER NOT NULL DEFAULT 0, backup TEXT NOT NULL DEFAULT '', detail_json TEXT NOT NULL DEFAULT '{}',
  created TEXT NOT NULL, undone TEXT NOT NULL DEFAULT '');
CREATE TABLE takeover_changes(
  id INTEGER PRIMARY KEY, takeover_id INTEGER NOT NULL REFERENCES takeovers(id), object TEXT NOT NULL, object_id INTEGER NOT NULL, field TEXT NOT NULL, before TEXT, after TEXT);
ALTER TABLE accounts ADD COLUMN takeover_id INTEGER;
ALTER TABLE contacts ADD COLUMN takeover_id INTEGER;
ALTER TABLE documents ADD COLUMN takeover_id INTEGER;
ALTER TABLE entries ADD COLUMN takeover_id INTEGER;
ALTER TABLE transactions ADD COLUMN takeover_id INTEGER;
ALTER TABLE bank_accounts ADD COLUMN takeover_id INTEGER;
CREATE INDEX entries_takeover ON entries(takeover_id) WHERE takeover_id IS NOT NULL;
CREATE INDEX documents_takeover ON documents(takeover_id) WHERE takeover_id IS NOT NULL;
CREATE INDEX documents_contact ON documents(contact_id, number);
CREATE INDEX transactions_day ON transactions(bank_id, date, amount);
CREATE INDEX entries_document ON entries(document_id) WHERE document_id IS NOT NULL;
CREATE INDEX entries_tx ON entries(tx_id) WHERE tx_id IS NOT NULL;
CREATE INDEX allocations_entry ON allocations(entry_id);
PRAGMA user_version = 5;
"#;
/// Vorschläge einer AI warten hier auf dich, bis dahin ändern sie nichts. Jeder Zugriff von außen steht in einem Protokoll, das sich nicht verändern lässt.
const V6: &str = r#"
CREATE TABLE ai_proposals(
  id INTEGER PRIMARY KEY, company_id INTEGER NOT NULL REFERENCES companies(id), origin TEXT NOT NULL, kind TEXT NOT NULL CHECK(kind IN ('beleg','buchung','tabelle')),
  document_id INTEGER REFERENCES documents(id), payload_json TEXT NOT NULL, bytes BLOB, reason TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'offen' CHECK(status IN ('offen','angenommen','abgelehnt','ersetzt')), entry_id INTEGER, before_json TEXT NOT NULL DEFAULT 'null',
  created TEXT NOT NULL, decided TEXT NOT NULL DEFAULT '');
CREATE INDEX ai_proposals_company ON ai_proposals(company_id, status);
CREATE TABLE ai_access(
  id INTEGER PRIMARY KEY, at TEXT NOT NULL, client TEXT NOT NULL, tool TEXT NOT NULL, company_id INTEGER, ok INTEGER NOT NULL, detail TEXT NOT NULL);
CREATE TRIGGER ai_access_update BEFORE UPDATE ON ai_access BEGIN SELECT RAISE(ABORT, 'Das Zugriffsprotokoll ist nicht veränderbar.'); END;
CREATE TRIGGER ai_access_delete BEFORE DELETE ON ai_access BEGIN SELECT RAISE(ABORT, 'Das Zugriffsprotokoll ist nicht veränderbar.'); END;
PRAGMA user_version = 6;
"#;
/// Buchungsland je Firma. SQLite kann eine Bedingung nicht nachträglich ändern, deshalb entsteht die Firmentabelle neu, mit denselben Zeilen und Nummern.
/// Läuft mit ausgeschalteten Verweisen, sonst nähme das Löschen der alten Tabelle die abhängigen Zeilen mit. `migrate` prüft sie danach.
const V7: &str = r#"
CREATE TABLE companies_neu(
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, legal_form TEXT NOT NULL DEFAULT '', owner TEXT NOT NULL DEFAULT '',
  street TEXT NOT NULL DEFAULT '', zip TEXT NOT NULL DEFAULT '', city TEXT NOT NULL DEFAULT '', country TEXT NOT NULL DEFAULT 'DE',
  tax_no TEXT NOT NULL DEFAULT '', vat_id TEXT NOT NULL DEFAULT '', email TEXT NOT NULL DEFAULT '', phone TEXT NOT NULL DEFAULT '',
  iban TEXT NOT NULL DEFAULT '', bic TEXT NOT NULL DEFAULT '', bank_name TEXT NOT NULL DEFAULT '',
  chart TEXT NOT NULL CHECK(chart IN ('SKR03','SKR04','EKR','KMU')), vat_method TEXT NOT NULL DEFAULT 'soll' CHECK(vat_method IN ('soll','ist')),
  vat_period TEXT NOT NULL DEFAULT 'monat', small_business INTEGER NOT NULL DEFAULT 0,
  datev_berater TEXT NOT NULL DEFAULT '', datev_mandant TEXT NOT NULL DEFAULT '',
  invoice_prefix TEXT NOT NULL DEFAULT 'RE', invoice_next INTEGER NOT NULL DEFAULT 1, offer_next INTEGER NOT NULL DEFAULT 1,
  payment_days INTEGER NOT NULL DEFAULT 14, locked_until TEXT NOT NULL DEFAULT '', is_demo INTEGER NOT NULL DEFAULT 0,
  created TEXT NOT NULL, vat_exempt TEXT NOT NULL DEFAULT '', tax_reserve INTEGER NOT NULL DEFAULT 30,
  land TEXT NOT NULL DEFAULT 'DE' CHECK(land IN ('DE','AT','CH')), vat_mode TEXT NOT NULL DEFAULT '' CHECK(vat_mode IN ('','saldo','keine')),
  gwg_limit INTEGER, saldo_json TEXT NOT NULL DEFAULT '{}',
  CHECK((land='DE') = (chart IN ('SKR03','SKR04')) AND (land='AT') = (chart='EKR') AND (land='CH') = (chart='KMU')));
INSERT INTO companies_neu(id, name, legal_form, owner, street, zip, city, country, tax_no, vat_id, email, phone, iban, bic, bank_name, chart, vat_method, vat_period, small_business, datev_berater,
    datev_mandant, invoice_prefix, invoice_next, offer_next, payment_days, locked_until, is_demo, created, vat_exempt, tax_reserve)
  SELECT id, name, legal_form, owner, street, zip, city, country, tax_no, vat_id, email, phone, iban, bic, bank_name, chart, vat_method, vat_period, small_business, datev_berater,
    datev_mandant, invoice_prefix, invoice_next, offer_next, payment_days, locked_until, is_demo, created, vat_exempt, tax_reserve FROM companies;
DROP TABLE companies;
ALTER TABLE companies_neu RENAME TO companies;
ALTER TABLE documents ADD COLUMN currency TEXT NOT NULL DEFAULT '';
ALTER TABLE documents ADD COLUMN original_gross INTEGER NOT NULL DEFAULT 0;
ALTER TABLE documents ADD COLUMN amount_ok INTEGER NOT NULL DEFAULT 0;
ALTER TABLE documents ADD COLUMN origin TEXT NOT NULL DEFAULT '';
PRAGMA user_version = 7;
"#;
/// Zahlungsreferenz der Schweizer QR-Rechnung am Beleg und am Bankumsatz. Sie ordnet eine Zahlung sicher zu.
const V8: &str = r#"
ALTER TABLE documents ADD COLUMN pay_ref TEXT NOT NULL DEFAULT '';
ALTER TABLE transactions ADD COLUMN reference TEXT NOT NULL DEFAULT '';
PRAGMA user_version = 8;
"#;
/// Firmenlogo als sauberes PNG. Eine eigene Tabelle, damit das Bild nicht bei jeder Abfrage der Firma mitläuft. Es geht mit seiner Firma.
const V9: &str = r#"
CREATE TABLE logos(company_id INTEGER PRIMARY KEY REFERENCES companies(id) ON DELETE CASCADE, image BLOB NOT NULL, changed TEXT NOT NULL);
PRAGMA user_version = 9;
"#;
pub const VERSION: i64 = 9;

/// Öffnet die vorhandene Datenbank neben der laufenden App. Legt nichts an und baut nichts um, das macht nur die App selbst.
pub fn attach(path: &Path) -> Res<Connection> {
    let c = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|_| "Buchhaltungspro ist noch nicht eingerichtet. Öffne die App einmal.".to_string())?;
    c.busy_timeout(std::time::Duration::from_secs(5)).map_err(e)?;
    c.execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = FULL;").map_err(e)?;
    let v = version(&c)?;
    if v > VERSION {
        return Err("Buchhaltungspro wurde inzwischen aktualisiert. Beende deine AI-App ganz und öffne sie neu, dann passt die Verbindung wieder.".into());
    }
    if v != VERSION {
        return Err("Die Datenbank passt nicht zu dieser Version von Buchhaltungspro. Öffne die App einmal, dann ist sie aktuell.".into());
    }
    Ok(c)
}

fn version(c: &Connection) -> Res<i64> {
    c.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(e)
}

/// Bringt eine leere oder ältere Datenbank auf den aktuellen Stand.
fn migrate(c: &Connection) -> Res<()> {
    let v = version(c)?;
    if v > VERSION {
        return Err("Diese Datenbank stammt aus einer neueren Version von Buchhaltungspro.".into());
    }
    if v == VERSION {
        return Ok(());
    }
    // Innerhalb einer Transaktion ließe sich das nicht mehr umschalten, siehe V7
    c.execute_batch("PRAGMA foreign_keys = OFF; BEGIN IMMEDIATE").map_err(e)?;
    let run = || -> Res<()> {
        for (n, sql) in [(0, SCHEMA), (1, V2), (2, V3), (3, V4), (4, V5), (5, V6), (6, V7), (7, V8), (8, V9)] {
            if version(c)? <= n {
                c.execute_batch(sql).map_err(e)?;
            }
        }
        add_accounts(c)?;
        if !rows(c, "PRAGMA foreign_key_check", &[])?.is_empty() {
            return Err("In der Datenbank fehlen Zeilen, auf die andere verweisen. Es bleibt alles beim alten Stand.".into());
        }
        c.execute_batch("COMMIT").map_err(e)
    };
    let done = run().inspect_err(|_| {
        let _ = c.execute_batch("ROLLBACK");
    });
    c.execute_batch("PRAGMA foreign_keys = ON").map_err(e)?;
    done
}

/// Ergänzt neue Konten des Kontenrahmens in vorhandenen Firmen. Bestehende Nummern, auch eigene, bleiben unverändert.
fn add_accounts(c: &Connection) -> Res<()> {
    for co in rows(c, "SELECT id FROM companies", &[])? {
        let id = co["id"].as_i64().unwrap_or(0);
        seed_accounts(c, &company(c, id)?)?;
        // 8195 und 4185 sind im DATEV-Kontenrahmen 2026 gesperrt. Alte Buchungen bleiben dort, neue laufen auf 8192 und 4184.
        exec(c, "UPDATE accounts SET name='Erlöse als Kleinunternehmer, bisheriges Konto' WHERE company_id=? AND key='erloese_klein' AND no IN ('8195','4185')", params![id])?;
    }
    Ok(())
}

/// Tabellen, Indizes und Schutzregeln einer Datenbank
fn objects(c: &Connection) -> Res<std::collections::BTreeSet<String>> {
    Ok(rows(c, "SELECT type||' '||name o FROM sqlite_master WHERE sql IS NOT NULL", &[])?.iter().filter_map(|r| r["o"].as_str().map(String::from)).collect())
}

/// Kopiert eine Sicherung in eine Zwischendatei, bringt sie dort auf den aktuellen Stand und prüft sie. Vorher ändert sich nichts.
pub fn open_backup(path: &Path) -> Res<Connection> {
    let bad = |_| "Diese Datei ist keine Sicherung von Buchhaltungspro. An deinen Daten hat sich nichts geändert.".to_string();
    let src = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(bad)?;
    let tables: i64 = src
        .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('companies','entries','lines','documents','allocations','audit')", [], |r| r.get(0))
        .map_err(bad)?;
    let v = version(&src)?;
    if tables != 6 || v < 1 {
        return Err(bad(rusqlite::Error::InvalidQuery));
    }
    if v > VERSION {
        return Err("Diese Sicherung stammt aus einer neueren Version von Buchhaltungspro. An deinen Daten hat sich nichts geändert.".into());
    }
    let broken = || "Diese Sicherung ist beschädigt. An deinen Daten hat sich nichts geändert.".to_string();
    // Ein leerer Name ergibt eine private Datei, die SQLite beim Schließen selbst entfernt
    let mut copy = Connection::open("").map_err(e)?;
    copy_all(&src, &mut copy).map_err(|_| broken())?;
    migrate(&copy).map_err(|_| broken())?;
    let check: String = copy.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0)).map_err(|_| broken())?;
    let orphans = rows(&copy, "PRAGMA foreign_key_check", &[]).map_err(|_| broken())?;
    if check != "ok" || !orphans.is_empty() || !objects(&open(None)?)?.is_subset(&objects(&copy)?) {
        return Err(broken());
    }
    Ok(copy)
}

fn copy_all(from: &Connection, to: &mut Connection) -> Res<()> {
    rusqlite::backup::Backup::new(from, to).map_err(e)?.run_to_completion(500, std::time::Duration::ZERO, None).map_err(e)
}

/// Ersetzt den Inhalt der laufenden Datenbank durch eine geprüfte Sicherung.
pub fn restore(c: &mut Connection, src: &Connection) -> Res<()> {
    c.flush_prepared_statement_cache();
    copy_all(src, c)?;
    c.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL;").map_err(e)
}

pub fn now() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// Liest Zeilen als JSON-Objekte. Spalten mit Endung `_json` werden ausgepackt.
pub fn rows(c: &Connection, sql: &str, p: &[&dyn ToSql]) -> Res<Vec<Value>> {
    let mut st = c.prepare_cached(sql).map_err(e)?;
    let names: Vec<String> = st.column_names().iter().map(|s| s.to_string()).collect();
    let mut q = st.query(p).map_err(e)?;
    let mut out = vec![];
    while let Some(r) = q.next().map_err(e)? {
        let mut m = Map::new();
        for (i, n) in names.iter().enumerate() {
            let v = match r.get_ref(i).map_err(e)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(x) => json!(x),
                ValueRef::Real(x) => json!(x),
                ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                ValueRef::Blob(_) => Value::Null,
            };
            match n.strip_suffix("_json") {
                Some(base) => m.insert(base.into(), v.as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null)),
                None => m.insert(n.clone(), v),
            };
        }
        out.push(Value::Object(m));
    }
    Ok(out)
}

pub fn row(c: &Connection, sql: &str, p: &[&dyn ToSql]) -> Res<Option<Value>> {
    Ok(rows(c, sql, p)?.into_iter().next())
}

pub fn int(c: &Connection, sql: &str, p: &[&dyn ToSql]) -> Res<i64> {
    Ok(c.query_row(sql, p, |r| r.get::<_, Option<i64>>(0)).optional().map_err(e)?.flatten().unwrap_or(0))
}

pub fn text(c: &Connection, sql: &str, p: &[&dyn ToSql]) -> Res<String> {
    Ok(c.query_row(sql, p, |r| r.get::<_, Option<String>>(0)).optional().map_err(e)?.flatten().unwrap_or_default())
}

pub fn exec(c: &Connection, sql: &str, p: &[&dyn ToSql]) -> Res<usize> {
    c.prepare_cached(sql).map_err(e)?.execute(p).map_err(|err| match err {
        rusqlite::Error::SqliteFailure(_, Some(msg)) => msg,
        other => other.to_string(),
    })
}

pub fn audit(c: &Connection, company: i64, action: &str, object: &str, id: i64, summary: &str, detail: Value) -> Res<()> {
    exec(c, "INSERT INTO audit(company_id, at, action, object, object_id, summary, detail_json) VALUES(?,?,?,?,?,?,?)",
        params![company, now(), action, object, id, summary, detail.to_string()])?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Company {
    pub id: i64,
    pub name: String,
    /// Buchungsland. Das Feld `country` der Tabelle ist nur die Anschrift.
    pub land: Land,
    pub legal_form: String,
    pub chart: String,
    pub vat_method: String,
    pub vat_period: String,
    pub small_business: bool,
    /// Nummer der Befreiung nach § 4 UStG oder „andere“, in Österreich die Ziffer aus § 6 Abs. 1 UStG, leer ohne Befreiung
    pub vat_exempt: String,
    /// Nur Schweiz: „saldo“ mit Saldosteuersatz, „keine“ ohne Steuerpflicht
    pub vat_mode: String,
    /// Eigene Grenze für geringwertige Anlagen, wo das Gesetz keine nennt
    pub gwg_limit: Option<i64>,
    /// Bewilligte Saldosteuersätze und ihre Zuordnung zu Erlöskonten
    pub saldo: Value,
    pub vat_id: String,
    pub iban: String,
    pub locked_until: String,
    pub payment_days: i64,
}

pub fn company(c: &Connection, id: i64) -> Res<Company> {
    c.query_row(
        "SELECT id, name, chart, vat_method, small_business, vat_id, iban, locked_until, payment_days, vat_exempt, land, legal_form, vat_period, vat_mode, gwg_limit, saldo_json FROM companies WHERE id=?", [id],
        |r| {
            Ok(Company {
                id: r.get(0)?, name: r.get(1)?, chart: r.get(2)?, vat_method: r.get(3)?, small_business: r.get(4)?, vat_id: r.get(5)?, iban: r.get(6)?, locked_until: r.get(7)?, payment_days: r.get(8)?, vat_exempt: r.get(9)?,
                land: Land::von(&r.get::<_, String>(10)?).unwrap_or(Land::De), legal_form: r.get(11)?, vat_period: r.get(12)?, vat_mode: r.get(13)?, gwg_limit: r.get(14)?, saldo: serde_json::from_str(&r.get::<_, String>(15)?).unwrap_or_default(),
            })
        },
    )
    .map_err(|_| "Firma nicht gefunden.".to_string())
}

impl Company {
    pub fn regeln(&self) -> &'static Regeln {
        self.land.regeln()
    }
    /// Betrag mit der Währung der Firma
    pub fn geld(&self, c: Cents) -> String {
        self.land.geld(c)
    }
    /// J für Kapitalgesellschaften, E für alle anderen. Danach richtet sich die Vorlage für das Eigenkapital.
    pub fn form(&self) -> &'static str {
        let f = &self.legal_form;
        if f.contains("GmbH") || f.starts_with("UG") || f == "AG" { "J" } else { "E" }
    }
    pub fn acc(&self, key: &str) -> String {
        self.land.konto(&self.chart, key, self.form()).unwrap_or_else(|| chart::no(&self.chart, key)).to_string()
    }
    /// Hat das Land für diesen Schlüssel ein eigenes Konto? Sonst liefert `acc` den Ersatz.
    pub fn hat(&self, key: &str) -> bool {
        self.regeln().konten.iter().any(|a| a.key == key)
    }
    pub fn exempt(&self) -> bool {
        !self.vat_exempt.is_empty()
    }
    /// Kennung aus der Auswahl des Landes
    pub fn status(&self) -> &'static str {
        match (self.vat_mode.as_str(), self.small_business, self.exempt()) {
            ("saldo", ..) => "saldo",
            ("keine", ..) => "keine",
            (_, true, _) => "klein",
            (_, _, true) => "befreit",
            _ => "regel",
        }
    }
    /// Kein Vorsteuerabzug: Kleinunternehmer (§ 19 UStG) und befreite Berufe (§ 15 Abs. 2 UStG), in der Schweiz Saldosteuersatz und fehlende Steuerpflicht
    pub fn no_deduction(&self) -> bool {
        self.status() != "regel"
    }
    /// Eigene Umsätze ohne Steuerzeile
    pub fn no_output(&self) -> bool {
        matches!(self.status(), "klein" | "saldo" | "keine")
    }
    /// Steuerschlüssel passend zum Status der Firma. Der Tag zählt, wo ein Satz nur für einen Zeitraum gilt.
    pub fn adapt(&self, code: &str, tag: &str) -> &'static str {
        let Some(t) = tax::get(code) else { return "OHNE" };
        match (self.status(), t.kind) {
            ("saldo", tax::Kind::Output) => self.regeln().steuer.iter().find(|x| x.code.starts_with("CSALDO") && x.gueltig(tag)).map_or("OHNE", |x| x.code),
            // Bezugsteuer kann auch eine nicht steuerpflichtige Firma schulden. Wer sie einmal gewählt hat, behält sie.
            ("keine", tax::Kind::Owed) => t.code,
            ("keine", _) => "OHNE",
            ("klein", tax::Kind::Output) => self.regeln().klein,
            ("regel", _) => t.code,
            _ => tax::without_deduction(t.code),
        }
    }
    /// Steuerschlüssel, die zum Status der Firma passen. Nur diese bietet die Oberfläche an.
    pub fn waehlbar(&self) -> Vec<&'static str> {
        use tax::Kind;
        let status = self.status();
        let passt = |t: &tax::TaxCode| match t.kind {
            Kind::None => true,
            Kind::Input | Kind::Both | Kind::Zoll => status == "regel",
            Kind::Owed => status != "regel",
            Kind::Output => matches!(status, "regel" | "befreit"),
            // Der Umsatz zum Saldosteuersatz gehört nur zu dieser Methode
            Kind::Exempt => if t.code.starts_with("CSALDO") { status == "saldo" } else { status != "keine" },
        };
        self.regeln().steuer.iter().filter(|t| passt(t)).map(|t| t.code).collect()
    }
    /// Satzanfang für Hinweise zum fehlenden Vorsteuerabzug
    pub fn status_text(&self) -> &'static str {
        match self.status() {
            "klein" => "Als Kleinunternehmer ziehst du keine Vorsteuer ab.",
            "saldo" => "Mit Saldosteuersatz ziehst du keine Vorsteuer ab.",
            "keine" => "Deine Firma ist nicht steuerpflichtig und zieht keine Vorsteuer ab.",
            _ => "Deine Firma ist als steuerbefreit eingetragen und zieht keine Vorsteuer ab.",
        }
    }
}

/// Legt die Konten an, die der Kontenrahmen für Land und Rechtsform vorsieht. Vorhandene Nummern bleiben, wie sie sind.
pub fn seed_accounts(c: &Connection, co: &Company) -> Res<()> {
    for a in co.regeln().konten.iter().filter(|a| a.form.is_empty() || a.form == co.form()) {
        exec(c, "INSERT OR IGNORE INTO accounts(company_id, no, name, kind, key, auto, usual, euer, bwa) VALUES(?,?,?,?,?,?,?,?,?)",
            params![co.id, co.acc(a.key), a.name, a.kind, a.key, a.auto, a.usual, a.euer, a.bwa])?;
    }
    Ok(())
}

pub fn account_name(c: &Connection, company: i64, no: &str) -> Res<String> {
    let n = text(c, "SELECT name FROM accounts WHERE company_id=? AND no=?", params![company, no])?;
    if !n.is_empty() {
        return Ok(n);
    }
    text(c, "SELECT name FROM contacts WHERE company_id=?1 AND (creditor_no=?2 OR debtor_no=?2)", params![company, no])
}

pub fn valid_date(d: &str) -> bool {
    d.len() == 10 && chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok()
}

pub fn de(d: &str) -> String {
    if d.len() >= 10 { format!("{}.{}.{}", &d[8..10], &d[5..7], &d[0..4]) } else { d.to_string() }
}

pub fn add_days(d: &str, n: i64) -> String {
    chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d")
        .map(|x| (x + chrono::Duration::days(n)).format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

/// Monate weiterzählen. `day` ist der gewünschte Tag, kürzere Monate enden früher.
pub fn add_months(d: &str, n: i64, day: i64) -> String {
    let (Some(y), Some(m)) = (d.get(..4).and_then(|x| x.parse::<i64>().ok()), d.get(5..7).and_then(|x| x.parse::<i64>().ok())) else { return String::new() };
    let k = y * 12 + m - 1 + n;
    let (y, m) = (k.div_euclid(12), k.rem_euclid(12) + 1);
    (1..=day.clamp(1, 31)).rev().map(|t| format!("{y:04}-{m:02}-{t:02}")).find(|x| valid_date(x)).unwrap_or_default()
}

/// Letzter Tag des Monats „2026-02“
pub fn month_end(month: &str) -> String {
    add_months(&format!("{month}-01"), 0, 31)
}

pub fn days_between(a: &str, b: &str) -> i64 {
    let p = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
    match (p(a), p(b)) {
        (Some(x), Some(y)) => (y - x).num_days(),
        _ => 0,
    }
}

#[derive(Default)]
pub struct NewEntry<'a> {
    pub date: &'a str,
    pub kind: &'a str,
    pub text: &'a str,
    pub reference: &'a str,
    pub counter: &'a str,
    pub document_id: Option<i64>,
    pub tx_id: Option<i64>,
    pub contact_id: Option<i64>,
    /// Buchung eröffnet einen offenen Posten (zählt in der EÜR erst mit der Zahlung)
    pub open_item: bool,
    pub storno_of: Option<i64>,
}

pub fn check_open_period(co: &Company, date: &str) -> Res<()> {
    if !valid_date(date) {
        return Err("Bitte ein gültiges Datum angeben.".into());
    }
    if !co.locked_until.is_empty() && date <= co.locked_until.as_str() {
        return Err(format!("Der Zeitraum bis {} ist festgeschrieben. Bitte ein späteres Datum wählen.", de(&co.locked_until)));
    }
    Ok(())
}

pub fn insert_entry(c: &Connection, co: &Company, n: &NewEntry, lines: &[Line]) -> Res<i64> {
    posting::check(lines)?;
    check_open_period(co, n.date)?;
    for l in lines {
        co.land.schluessel(&l.tax)?;
        if account_name(c, co.id, &l.account)?.is_empty() {
            return Err(format!("Das Konto {} gibt es in dieser Firma nicht.", l.account));
        }
        if l.account == co.acc("forderungen") || l.account == co.acc("verbindlichkeiten") {
            return Err(format!("{} ist ein Sammelkonto. Es füllt sich über Belege und Zahlungen von selbst.", l.account));
        }
    }
    exec(c, "INSERT INTO entries(company_id, date, kind, text, reference, counter, document_id, tx_id, contact_id, open_item, storno_of, created) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",
        params![co.id, n.date, n.kind, n.text, n.reference, n.counter, n.document_id, n.tx_id, n.contact_id, n.open_item, n.storno_of, now()])?;
    let id = c.last_insert_rowid();
    for l in lines {
        exec(c, "INSERT INTO lines(entry_id, account, debit, credit, tax, role, split, text) VALUES(?,?,?,?,?,?,?,?)",
            params![id, l.account, l.debit, l.credit, l.tax, l.role, l.split, l.text])?;
    }
    Ok(id)
}

/// Entfernt eine noch nicht festgeschriebene Buchung. Festgeschriebene schützt der Trigger.
pub fn remove_draft_entry(c: &Connection, id: i64) -> Res<()> {
    exec(c, "DELETE FROM entries WHERE id=?", params![id])?;
    Ok(())
}

pub fn entry_lines(c: &Connection, id: i64) -> Res<Vec<Line>> {
    let mut st = c.prepare_cached("SELECT account, debit, credit, tax, role, split, text FROM lines WHERE entry_id=? ORDER BY id").map_err(e)?;
    let r = st.query_map([id], |r| Ok(Line { account: r.get(0)?, debit: r.get(1)?, credit: r.get(2)?, tax: r.get(3)?, role: r.get(4)?, split: r.get(5)?, text: r.get(6)? })).map_err(e)?;
    r.collect::<Result<_, _>>().map_err(e)
}

/// Personenkonto des Kontakts, wird beim ersten Bedarf vergeben.
pub fn personal_account(c: &Connection, co: &Company, contact: i64, direction: &str) -> Res<String> {
    let (col, start, flag) = if direction == "ausgang" { ("debtor_no", 10000, "is_customer") } else { ("creditor_no", 70000, "is_supplier") };
    let cur = text(c, &format!("SELECT {col} FROM contacts WHERE id=? AND company_id=?"), params![contact, co.id])?;
    if !cur.is_empty() {
        return Ok(cur);
    }
    let max = int(c, &format!("SELECT MAX(CAST({col} AS INTEGER)) FROM contacts WHERE company_id=?"), params![co.id])?.max(start);
    // Debitoren reichen bis 69999, Kreditoren bis 99999. Danach füllt die App Lücken.
    let taken = |n: i64| int(c, &format!("SELECT COUNT(*) FROM contacts WHERE company_id=? AND {col}=?"), params![co.id, n.to_string()]).map(|x| x > 0);
    let mut no = max + 1;
    if no > if start < 70000 { 69999 } else { 99999 } {
        no = start + 1;
        while taken(no)? {
            no += 1;
        }
    }
    let no = no.to_string();
    exec(c, &format!("UPDATE contacts SET {col}=?, {flag}=1 WHERE id=? AND company_id=?"), params![no, contact, co.id])?;
    Ok(no)
}

/// Kürzere Schreibweise für gemischte Parameterlisten
pub fn params_of<'a>(p: &'a [&'a dyn ToSql]) -> &'a [&'a dyn ToSql] {
    p
}

pub fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Auch Zwischenstände, die nie veröffentlicht wurden, kommen auf den heutigen Aufbau. Echte alte Dateien prüft recognition/tests.
    #[test]
    fn jede_fassung_bekommt_die_tabelle_fuer_logos() {
        let dir = std::env::temp_dir().join(format!("bp-stufen-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let soll = objects(&open(None).unwrap()).unwrap();
        for (n, bis) in [SCHEMA, V2, V3, V4, V5, V6, V7, V8].iter().scan(String::new(), |s, x| { s.push_str(x); Some(s.clone()) }).enumerate() {
            let p = dir.join(format!("v{n}.sqlite"));
            {
                let c = Connection::open(&p).unwrap();
                // Die Firma entsteht in der ersten Fassung und macht jeden Umbau mit
                let (erst, rest) = bis.split_at(SCHEMA.len());
                c.execute_batch(&format!("{erst} INSERT INTO companies(id, name, chart, created) VALUES(7, 'Probe', 'SKR04', '2026-01-01'); {rest}")).unwrap();
                assert_eq!(version(&c).unwrap(), n as i64 + 1);
            }
            let c = open(Some(&p)).unwrap();
            assert_eq!((version(&c).unwrap(), objects(&c).unwrap()), (VERSION, soll.clone()), "Fassung {}", n + 1);
            assert_eq!((text(&c, "SELECT name FROM companies WHERE id=7", &[]).unwrap().as_str(), int(&c, "SELECT COUNT(*) FROM logos", &[]).unwrap()), ("Probe", 0));
            exec(&c, "INSERT INTO logos(company_id, image, changed) VALUES(7, x'00', '')", &[]).unwrap();
            assert!(exec(&c, "INSERT INTO logos(company_id, image, changed) VALUES(8, x'00', '')", &[]).is_err(), "kein Logo ohne Firma");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
