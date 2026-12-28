//! Vorschläge einer AI. Sie liegen getrennt von der Buchhaltung und ändern nichts, bis ein Mensch sie in der App übernimmt.
//! Annehmen, Ablehnen und Zurücknehmen gibt es nur für die Oberfläche, nie für den Zugang von außen.
use crate::{
    db::{self, audit, e, exec, int, row, rows, text, Company, Res},
    documents, matching, posting::Split, suggest, tax, workspace as ws,
};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

/// So viele Vorschläge dürfen gleichzeitig warten. Mehr prüft niemand, und eine fehlgeleitete AI soll die App nicht fluten.
pub const MAX_OPEN: i64 = 500;
pub const TABLES: [&str; 5] = ["kontoauszug", "buchungen", "kontakte", "posten", "anfangsbestaende"];

/// Fremder Text wird nur angezeigt: ohne Steuerzeichen und auf eine lesbare Länge gekürzt.
pub fn plain(s: &str, max: usize) -> String {
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).filter(|c| !matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

/// Führt etwas ganz oder gar nicht aus, ohne den umgebenden Vorgang abzubrechen. Mit `keep = false` nur zur Probe.
fn step<T>(c: &Connection, keep: bool, f: impl FnOnce() -> Res<T>) -> Res<T> {
    c.execute_batch("SAVEPOINT vorschlag").map_err(e)?;
    let r = f();
    c.execute_batch(if keep && r.is_ok() { "RELEASE vorschlag" } else { "ROLLBACK TO vorschlag; RELEASE vorschlag" }).map_err(e)?;
    r
}

fn room(c: &Connection, co: &Company) -> Res<()> {
    if open_count(c, co)? >= MAX_OPEN {
        return Err(format!("Es warten schon {MAX_OPEN} Vorschläge. Prüfe sie zuerst in Buchhaltungspro."));
    }
    Ok(())
}

fn insert(c: &Connection, co: &Company, origin: &str, kind: &str, doc: Option<i64>, payload: &Value, bytes: Option<&[u8]>, reason: &str) -> Res<i64> {
    exec(c, "INSERT INTO ai_proposals(company_id, origin, kind, document_id, payload_json, bytes, reason, created) VALUES(?,?,?,?,?,?,?,?)", params![co.id, origin, kind, doc, payload.to_string(), bytes, plain(reason, 500), db::now()])?;
    Ok(c.last_insert_rowid())
}

/// Nur Konten der Firma und Steuerschlüssel ihres Landes. Fehlt der Schlüssel, gilt der übliche des Kontos.
fn known_tax(c: &Connection, co: &Company, account: &str, code: &str, tag: &str) -> Res<String> {
    let a = row(c, "SELECT auto, usual FROM accounts WHERE company_id=? AND no=?", params![co.id, account])?.ok_or_else(|| format!("Das Konto „{}“ gibt es nicht.", plain(account, 12)))?;
    let code = if code.is_empty() { co.adapt(co.land.am_tag(a["usual"].as_str().filter(|u| !u.is_empty()).unwrap_or("OHNE"), tag), tag) } else { code };
    if tax::get(code).is_none() {
        return Err(format!("Den Steuerschlüssel „{}“ gibt es nicht.", plain(code, 12)));
    }
    co.land.schluessel(code)?;
    suggest::fix_tax(c, co, account, code)
}

/// Kontierung für einen Beleg, der noch zu prüfen ist. Dieselbe Prüfung wie beim Buchen läuft einmal zur Probe.
pub fn for_document(c: &Connection, co: &Company, origin: &str, doc: i64, positions: Vec<Split>, reason: &str) -> Res<i64> {
    let d = documents::load(c, co, doc)?;
    if d.status != "neu" {
        return Err("Dieser Beleg ist schon bearbeitet. Vorschläge gibt es nur für Belege, die noch zu prüfen sind.".into());
    }
    if positions.is_empty() || positions.len() > 50 {
        return Err("Ein Vorschlag braucht 1 bis 50 Positionen.".into());
    }
    if !d.currency.is_empty() && !d.amount_ok {
        return Err(format!("Der Beleg lautet auf {}. Zuerst trägt der Mensch in Buchhaltungspro den Betrag in {} ein.", d.currency, co.regeln().waehrung));
    }
    let mut pos = vec![];
    let mut sum = 0i64;
    for p in positions {
        sum = sum.checked_add(p.gross).ok_or("Der Betrag ist zu groß.")?;
        pos.push(Split { tax: known_tax(c, co, &p.account, &p.tax, d.tag())?, text: plain(&p.text, 200), ..p });
    }
    if sum != d.gross {
        return Err(format!("Die Aufteilung ergibt {}, der Beleg {}.", co.geld(sum), co.geld(d.gross)));
    }
    step(c, false, || match documents::update(c, co, doc, &json!({ "positions": pos }))?["lines_error"].as_str() {
        Some(m) => Err(m.to_string()),
        None => suggest::deny_deduction(c, co, &pos),
    })?;
    // Ein neuer Vorschlag aus derselben Quelle ersetzt den alten
    exec(c, "UPDATE ai_proposals SET status='ersetzt', decided=? WHERE company_id=? AND document_id=? AND origin=? AND status='offen'", params![db::now(), co.id, doc, origin])?;
    room(c, co)?;
    insert(c, co, origin, "beleg", Some(doc), &json!({ "positions": pos }), None, reason)
}

/// Buchung ohne Beleg. Geprüft wird mit demselben Weg, der später bucht.
pub fn for_entry(c: &Connection, co: &Company, origin: &str, p: &Value, reason: &str) -> Res<i64> {
    room(c, co)?;
    let s = |k: &str, n: usize| plain(p[k].as_str().unwrap_or(""), n);
    let v = json!({ "date": s("date", 10), "text": s("text", 200), "reference": s("reference", 60), "amount": p["amount"], "soll": s("soll", 10), "haben": s("haben", 10), "tax": s("tax", 10) });
    if !db::valid_date(v["date"].as_str().unwrap_or("")) {
        return Err("Bitte ein gültiges Datum angeben, zum Beispiel 2026-03-31.".into());
    }
    if v["tax"] != "" && tax::get(v["tax"].as_str().unwrap_or("")).is_none() {
        return Err("Den Steuerschlüssel gibt es nicht.".into());
    }
    if v["tax"] != "" {
        co.land.schluessel(v["tax"].as_str().unwrap_or(""))?;
    }
    step(c, false, || ws::manual(c, co, &v))?;
    insert(c, co, origin, "buchung", None, &v, None, reason)
}

/// Eine Tabelle wartet, bis der Mensch sie im gewohnten Import mit Vorschau öffnet.
pub fn for_table(c: &Connection, co: &Company, origin: &str, name: &str, art: &str, bytes: &[u8], reason: &str) -> Res<i64> {
    room(c, co)?;
    if !TABLES.contains(&art) {
        return Err(format!("Unbekannte Art. Erlaubt sind {}.", TABLES.join(", ")));
    }
    if bytes.is_empty() || bytes.len() > 5_000_000 {
        return Err("Die Tabelle ist leer oder größer als 5 MB.".into());
    }
    let name = plain(name, 120).replace(['/', '\\', ':'], "-");
    let name = if name.is_empty() { "Tabelle.csv".to_string() } else { name };
    insert(c, co, origin, "tabelle", None, &json!({ "name": name, "art": art, "size": bytes.len() }), Some(bytes), reason)
}

/// Hast du einen Beleg inzwischen selbst gebucht, wartet sein Vorschlag nicht mehr.
pub fn open_count(c: &Connection, co: &Company) -> Res<i64> {
    int(c, "SELECT COUNT(*) FROM ai_proposals p LEFT JOIN documents d ON d.id=p.document_id WHERE p.company_id=? AND p.status='offen' AND COALESCE(d.status, 'neu')='neu'", params![co.id])
}

fn load(c: &Connection, co: &Company, id: i64) -> Res<Value> {
    row(c, "SELECT id, origin, kind, document_id, payload_json, reason, status, entry_id, before_json FROM ai_proposals WHERE id=? AND company_id=?", params![id, co.id])?.ok_or("Diesen Vorschlag gibt es nicht.".into())
}

/// Vorschläge mit allem, was die Oberfläche zum Prüfen braucht: Beleg, Kontonamen, Hinweise und ob sich etwas zurücknehmen lässt.
pub fn list(c: &Connection, co: &Company, open: bool) -> Res<Value> {
    let mut out = rows(c, "SELECT p.id, p.origin, p.kind, p.document_id, p.payload_json, p.reason, p.status, p.entry_id, p.before_json, p.created, p.decided FROM ai_proposals p LEFT JOIN documents d ON d.id=p.document_id
        WHERE p.company_id=?1 AND ((?2 AND p.status='offen' AND COALESCE(d.status, 'neu')='neu') OR (NOT ?2 AND p.status IN ('angenommen','abgelehnt'))) ORDER BY CASE WHEN ?2 THEN p.id ELSE -p.id END LIMIT 500", params![co.id, open])?;
    for v in &mut out {
        if let Some(l) = v["payload"]["positions"].as_array_mut() {
            for p in l {
                p["name"] = json!(db::account_name(c, co.id, p["account"].as_str().unwrap_or(""))?);
            }
        }
        for k in ["soll", "haben"] {
            if let Some(no) = v["payload"][k].as_str().map(String::from) {
                v["payload"][format!("{k}_name")] = json!(db::account_name(c, co.id, &no)?);
            }
        }
        if let Some(d) = v["document_id"].as_i64() {
            v["document"] = row(c, "SELECT id, partner, number, doc_date, gross, direction, status, entry_id, positions_json FROM documents WHERE id=?", params![d])?.unwrap_or(Value::Null);
        }
        v["undo"] = json!(v["status"] == "angenommen" && undoable(c, v)?.is_none());
    }
    Ok(json!(out))
}

/// Warum sich ein angenommener Vorschlag nicht mehr zurücknehmen lässt
fn undoable(c: &Connection, v: &Value) -> Res<Option<&'static str>> {
    const LOCKED: &str = "Die Buchung ist schon festgeschrieben. Storniere sie, dann bleibt der Weg nachvollziehbar.";
    let entry = v["entry_id"].as_i64();
    if let Some(id) = entry {
        match row(c, "SELECT locked FROM entries WHERE id=?", params![id])? {
            Some(r) if r["locked"] == 1 => return Ok(Some(LOCKED)),
            None => return Ok(Some("Diese Buchung hast du schon anders geändert.")),
            _ => {}
        }
        if int(c, "SELECT COUNT(*) FROM allocations a JOIN entries e ON e.id=a.entry_id WHERE a.item_entry=? AND e.locked=1", params![id])? > 0 {
            return Ok(Some("Eine Zahlung dazu ist schon festgeschrieben. Löse sie am Beleg."));
        }
    }
    Ok(match (v["kind"].as_str().unwrap_or(""), entry) {
        ("tabelle", _) => Some("Einen Import nimmst du unter Umstieg oder Bank zurück."),
        ("beleg", None) if text(c, "SELECT status FROM documents WHERE id=?", params![v["document_id"].as_i64()])? != "neu" => Some("Den Beleg hast du inzwischen bearbeitet. Ändere ihn dort."),
        _ => None,
    })
}

fn decide(c: &Connection, id: i64, status: &str, entry: Option<i64>, before: &Value) -> Res<()> {
    exec(c, "UPDATE ai_proposals SET status=?, entry_id=?, before_json=?, decided=? WHERE id=?", params![status, entry, before.to_string(), if status == "offen" { String::new() } else { db::now() }, id]).map(|_| ())
}

/// Trägt die Kontierung in den Beleg ein und merkt sich, was vorher dort stand.
fn fill(c: &Connection, co: &Company, v: &Value) -> Res<(i64, Value, Value)> {
    let doc = v["document_id"].as_i64().unwrap_or(0);
    let d = documents::load(c, co, doc)?;
    if d.status != "neu" {
        return Err("Der Beleg ist inzwischen bearbeitet.".into());
    }
    let sum: i64 = v["payload"]["positions"].as_array().into_iter().flatten().filter_map(|p| p["gross"].as_i64()).sum();
    if sum != d.gross {
        return Err(format!("Der Beleg hat jetzt {}, der Vorschlag {}.", co.geld(d.gross), co.geld(sum)));
    }
    let before = json!({ "positions": d.positions, "touched": int(c, "SELECT touched FROM documents WHERE id=?", params![doc])? });
    let now = documents::update(c, co, doc, &json!({ "positions": v["payload"]["positions"] }))?;
    Ok((doc, before, now))
}

fn accept_one(c: &Connection, co: &Company, id: i64) -> Res<()> {
    let v = load(c, co, id)?;
    if v["status"] != "offen" {
        return Err("Der Vorschlag ist schon erledigt.".into());
    }
    let from = v["origin"].as_str().unwrap_or("");
    match v["kind"].as_str() {
        Some("beleg") => {
            let (doc, before, now) = fill(c, co, &v)?;
            // Was einen Hinweis zeigt, prüft ein Mensch am Beleg selbst
            if let Some(w) = now["lines_error"].as_str().or(now["warnings"][0].as_str()) {
                return Err(w.to_string());
            }
            audit(c, co.id, "übernommen", "beleg", doc, &format!("Kontierung aus einem Vorschlag von {from} übernommen"), v["payload"].clone())?;
            documents::confirm(c, co, doc)?;
            decide(c, id, "angenommen", documents::load(c, co, doc)?.entry_id, &before)
        }
        Some("buchung") => {
            let entry = ws::manual(c, co, &v["payload"])?;
            audit(c, co.id, "übernommen", "buchung", entry, &format!("Buchung aus einem Vorschlag von {from} übernommen"), v["payload"].clone())?;
            decide(c, id, "angenommen", Some(entry), &Value::Null)
        }
        _ => Err("Eine Tabelle öffnest du einzeln, damit du die Vorschau siehst.".into()),
    }
}

fn ids(p: &Value) -> Vec<i64> {
    p["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect()
}

/// Führt etwas für jeden gewählten Vorschlag aus. Was nicht geht, bleibt unverändert und kommt mit seinem Grund zurück.
fn each(c: &Connection, co: &Company, p: &Value, f: impl Fn(i64) -> Res<()>) -> Res<Value> {
    let (mut done, mut skipped) = (vec![], vec![]);
    for id in ids(p) {
        match step(c, true, || f(id)) {
            Ok(()) => done.push(id),
            Err(m) => {
                let v = load(c, co, id)?;
                let name = match v["document_id"].as_i64() {
                    Some(d) => text(c, "SELECT partner FROM documents WHERE id=?", params![d])?,
                    None => v["payload"]["text"].as_str().or(v["payload"]["name"].as_str()).unwrap_or("").to_string(),
                };
                skipped.push(json!({ "id": id, "name": name, "reason": m }));
            }
        }
    }
    Ok(json!({ "done": done, "skipped": skipped }))
}

pub fn accept(c: &Connection, co: &Company, p: &Value) -> Res<Value> {
    each(c, co, p, |id| accept_one(c, co, id))
}

pub fn reject(c: &Connection, co: &Company, p: &Value) -> Res<Value> {
    each(c, co, p, |id| if load(c, co, id)?["status"] == "offen" { decide(c, id, "abgelehnt", None, &Value::Null) } else { Err("Der Vorschlag ist schon erledigt.".into()) })
}

/// Nur eintragen, ohne zu buchen. Danach prüft der Mensch den Beleg wie jeden anderen.
pub fn into_document(c: &Connection, co: &Company, id: i64) -> Res<Value> {
    let v = load(c, co, id)?;
    if v["status"] != "offen" || v["kind"] != "beleg" {
        return Err("Der Vorschlag ist schon erledigt.".into());
    }
    let (doc, before, _) = fill(c, co, &v)?;
    decide(c, id, "angenommen", None, &before)?;
    Ok(json!({ "document": doc }))
}

/// Gibt die Tabelle für den Import mit Vorschau heraus und legt den Vorschlag zu den erledigten.
pub fn table(c: &Connection, co: &Company, id: i64) -> Res<(String, String, Vec<u8>)> {
    let v = load(c, co, id)?;
    let bytes: Vec<u8> = c.query_row("SELECT bytes FROM ai_proposals WHERE id=? AND kind='tabelle'", [id], |r| r.get(0)).map_err(|_| "Diese Tabelle gibt es nicht.".to_string())?;
    if v["status"] == "offen" {
        decide(c, id, "angenommen", None, &Value::Null)?;
    }
    Ok((v["payload"]["name"].as_str().unwrap_or("Tabelle.csv").into(), v["payload"]["art"].as_str().unwrap_or("").into(), bytes))
}

fn undo_one(c: &Connection, co: &Company, id: i64) -> Res<()> {
    let v = load(c, co, id)?;
    match v["status"].as_str() {
        Some("abgelehnt") => return decide(c, id, "offen", None, &Value::Null),
        Some("angenommen") => {}
        _ => return Err("Hier gibt es nichts zurückzunehmen.".into()),
    }
    if let Some(m) = undoable(c, &v)? {
        return Err(m.into());
    }
    match (v["document_id"].as_i64(), v["entry_id"].as_i64()) {
        (Some(doc), entry) => {
            if entry.is_some() {
                if documents::load(c, co, doc)?.entry_id != entry {
                    return Err("Diese Buchung hast du schon anders geändert.".into());
                }
                // Zahlungen, die beim Buchen von selbst dazukamen, werden wieder offen
                matching::release_all(c, co, doc, &db::today())?;
                documents::unbook(c, co, doc)?;
            }
            documents::update(c, co, doc, &json!({ "positions": v["before"]["positions"] }))?;
            exec(c, "UPDATE documents SET touched=? WHERE id=?", params![v["before"]["touched"].as_i64().unwrap_or(1), doc])?;
        }
        (None, Some(entry)) => ws::storno(c, co, entry, &db::today())?,
        _ => {}
    }
    decide(c, id, "offen", None, &Value::Null)
}

pub fn undo(c: &Connection, co: &Company, p: &Value) -> Res<Value> {
    each(c, co, p, |id| undo_one(c, co, id))
}
