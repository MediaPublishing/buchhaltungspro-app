//! Wiederkehrende Rechnungen. Die Vorlage erzeugt je Zeitraum einen Entwurf oder stellt die Rechnung gleich.
use crate::{
    db::{self, audit, de, exec, int, row, rows, Company, Res},
    extract::Recognizer,
    invoices::{self, Item},
    money::Cents,
};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

const MONTHS: [&str; 12] = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").trim().to_string()
}
fn n(v: &Value, k: &str) -> i64 {
    v[k].as_i64().unwrap_or(0)
}

/// Zeitraum einer Rechnung: im Voraus ab dem Termin, rückwirkend bis zum Tag davor
fn period(next: &str, every: i64, day: i64, arrears: bool) -> (String, String) {
    if arrears {
        (db::add_months(next, -every, day), db::add_days(next, -1))
    } else {
        (next.to_string(), db::add_days(&db::add_months(next, every, day), -1))
    }
}

fn fill(t: &str, from: &str, to: &str) -> String {
    let m: usize = from.get(5..7).and_then(|x| x.parse().ok()).unwrap_or(1);
    t.replace("{MONAT}", MONTHS[(m - 1).min(11)]).replace("{JAHR}", from.get(..4).unwrap_or("")).replace("{QUARTAL}", &format!("Q{}", (m - 1) / 3 + 1)).replace("{ZEITRAUM}", &format!("{} bis {}", de(from), de(to)))
}

pub fn list(c: &Connection, co: &Company) -> Res<Value> {
    let mut v = rows(c, "SELECT r.*, k.name customer, (SELECT COUNT(*) FROM invoices i WHERE i.recurring_id=r.id) made FROM recurring r JOIN contacts k ON k.id=r.contact_id WHERE r.company_id=? ORDER BY r.active DESC, r.next_date", params![co.id])?;
    for r in &mut v {
        let (a, b) = period(&s(r, "next_date"), n(r, "every"), n(r, "day"), n(r, "arrears") == 1);
        r["period"] = json!([a, b]);
        r["done"] = json!(!s(r, "end_date").is_empty() && s(r, "next_date") > s(r, "end_date"));
    }
    Ok(json!(v))
}

pub fn save(c: &Connection, co: &Company, p: &Value) -> Res<i64> {
    co.land.braucht("rechnungen")?;
    let items: Vec<Item> = serde_json::from_value(p["items"].clone()).map_err(|_| "Bitte prüfe die Positionen.".to_string())?;
    if items.is_empty() || items.iter().any(|i| i.text.trim().is_empty() || i.qty == 0) {
        return Err("Jede Position braucht eine Beschreibung und eine Menge.".into());
    }
    let contact = p["contact_id"].as_i64().ok_or("Bitte wähle einen Kunden.")?;
    if int(c, "SELECT COUNT(*) FROM contacts WHERE id=? AND company_id=?", params![contact, co.id])? == 0 {
        return Err("Bitte wähle einen Kunden.".into());
    }
    let next = s(p, "next_date");
    let end = s(p, "end_date");
    if !db::valid_date(&next) || (!end.is_empty() && !db::valid_date(&end)) {
        return Err("Bitte ein gültiges Datum eingeben.".into());
    }
    if !end.is_empty() && end < next {
        return Err("Das Ende liegt vor der nächsten Rechnung.".into());
    }
    let every = n(p, "every");
    if !(1..=12).contains(&every) {
        return Err("Möglich sind Abstände von einem bis zwölf Monaten.".into());
    }
    let mode = s(p, "tax_mode");
    invoices::check_mode(co, &mode)?;
    let gross = invoices::totals(&items, &mode).gross;
    if gross <= 0 {
        return Err("Der Rechnungsbetrag muss größer als 0 sein.".into());
    }
    let label = if s(p, "label").is_empty() { items[0].text.lines().next().unwrap_or("").to_string() } else { s(p, "label") };
    let day: i64 = next[8..10].parse().unwrap_or(1);
    let id = match p["id"].as_i64() {
        Some(id) => id,
        None => {
            exec(c, "INSERT INTO recurring(company_id, contact_id, label, tax_mode, items_json, gross, every, day, next_date, created) VALUES(?,?,?,?,'[]',0,1,1,?,?)", params![co.id, contact, label, mode, next, db::now()])?;
            c.last_insert_rowid()
        }
    };
    // Ein Termin am 31. bleibt am Monatsende, auch wenn die Vorlage im Februar gespeichert wird
    let old = row(c, "SELECT day, next_date FROM recurring WHERE id=? AND company_id=?", params![id, co.id])?.ok_or("Vorlage nicht gefunden.")?;
    let day = if s(&old, "next_date") == next && n(&old, "day") > day { n(&old, "day") } else { day };
    exec(
        c,
        "UPDATE recurring SET contact_id=?, label=?, tax_mode=?, intro=?, outro=?, items_json=?, gross=?, every=?, day=?, next_date=?, end_date=?, arrears=?, auto=?, last_error='' WHERE id=?",
        params![contact, label, mode, s(p, "intro"), s(p, "outro"), json!(items).to_string(), gross, every, day, next, end, p["arrears"] == true || p["arrears"] == 1, p["auto"] == true || p["auto"] == 1, id],
    )?;
    audit(c, co.id, if p["id"].is_number() { "geändert" } else { "angelegt" }, "vorlage", id, &format!("Wiederkehrende Rechnung „{label}“ über {} {}", co.geld(gross), if p["id"].is_number() { "geändert" } else { "angelegt" }), Value::Null)?;
    Ok(id)
}

pub fn set_active(c: &Connection, co: &Company, id: i64, active: bool) -> Res<()> {
    let r = row(c, "SELECT label, next_date, every, day FROM recurring WHERE id=? AND company_id=?", params![id, co.id])?.ok_or("Vorlage nicht gefunden.")?;
    // Nach einer Pause geht es mit dem nächsten Termin weiter, nicht mit allen verpassten
    let (mut next, today) = (s(&r, "next_date"), db::today());
    while active && next < today && !next.is_empty() {
        next = db::add_months(&next, n(&r, "every"), n(&r, "day"));
    }
    exec(c, "UPDATE recurring SET active=?, next_date=?, last_error='' WHERE id=?", params![active, next, id])?;
    audit(c, co.id, "geändert", "vorlage", id, &format!("Wiederkehrende Rechnung „{}“ {}", s(&r, "label"), if active { "fortgesetzt" } else { "angehalten" }), Value::Null)
}

pub fn delete(c: &Connection, co: &Company, id: i64) -> Res<()> {
    let r = row(c, "SELECT label FROM recurring WHERE id=? AND company_id=?", params![id, co.id])?.ok_or("Vorlage nicht gefunden.")?;
    exec(c, "UPDATE invoices SET recurring_id=NULL WHERE recurring_id=?", params![id])?;
    exec(c, "DELETE FROM recurring WHERE id=?", params![id])?;
    audit(c, co.id, "gelöscht", "vorlage", id, &format!("Wiederkehrende Rechnung „{}“ gelöscht. Vorhandene Rechnungen bleiben.", s(&r, "label")), Value::Null)
}

/// Erzeugt alle fälligen Rechnungen. Jede läuft für sich: Scheitert eine, bleiben die anderen bestehen.
pub fn run(c: &Connection, co: &Company, rec: &dyn Recognizer, today: &str) -> Res<Value> {
    let (mut drafts, mut issued, mut failed) = (0, 0, vec![]);
    for r in rows(c, "SELECT * FROM recurring WHERE company_id=? AND active=1 AND next_date<=? ORDER BY next_date, id", params![co.id, today])? {
        let (id, every, day, end) = (n(&r, "id"), n(&r, "every"), n(&r, "day"), s(&r, "end_date"));
        let mut next = s(&r, "next_date");
        // Höchstens zwei Jahre nachholen
        for _ in 0..24 {
            if next.as_str() > today || (!end.is_empty() && next > end) {
                break;
            }
            let (from, to) = period(&next, every, day, n(&r, "arrears") == 1);
            let mut items = r["items"].clone();
            let mut named = s(&r, "intro").contains("{ZEITRAUM}");
            for i in items.as_array_mut().into_iter().flatten() {
                let t = s(i, "text");
                named = named || t.contains('{');
                i["text"] = json!(fill(&t, &from, &to));
            }
            let mut intro = fill(&s(&r, "intro"), &from, &to);
            if !named {
                intro = format!("{intro}\nLeistungszeitraum: {} bis {}.", de(&from), de(&to)).trim().to_string();
            }
            let pay = int(c, "SELECT payment_days FROM contacts WHERE id=? AND payment_days IS NOT NULL", params![n(&r, "contact_id")])?;
            let days = if pay > 0 { pay } else { co.payment_days };
            let inv = json!({ "kind": "rechnung", "contact_id": r["contact_id"], "date": today, "service_date": if n(&r, "arrears") == 1 { &to } else { &from }, "due_date": db::add_days(today, days),
                "tax_mode": r["tax_mode"], "intro": intro, "outro": fill(&s(&r, "outro"), &from, &to), "items": items });
            let new = invoices::save(c, co, &inv)?;
            exec(c, "UPDATE invoices SET recurring_id=? WHERE id=?", params![id, new])?;
            next = db::add_months(&next, every, day);
            exec(c, "UPDATE recurring SET next_date=?, last_error='' WHERE id=?", params![next, id])?;
            audit(c, co.id, "angelegt", "rechnung", new, &format!("Entwurf aus der wiederkehrenden Rechnung „{}“ für {} bis {}", s(&r, "label"), de(&from), de(&to)), Value::Null)?;
            if n(&r, "auto") != 1 {
                drafts += 1;
                continue;
            }
            c.execute_batch("SAVEPOINT vorlage").map_err(db::e)?;
            let res = invoices::issue(c, co, rec, new);
            c.execute_batch(if res.is_ok() { "RELEASE vorlage" } else { "ROLLBACK TO vorlage; RELEASE vorlage" }).map_err(db::e)?;
            match res {
                Ok(_) => issued += 1,
                Err(m) => {
                    exec(c, "UPDATE recurring SET last_error=? WHERE id=?", params![m, id])?;
                    failed.push(json!({ "label": r["label"], "invoice": new, "reason": m }));
                    drafts += 1;
                }
            }
        }
    }
    Ok(json!({ "drafts": drafts, "issued": issued, "failed": failed }))
}

/// Künftige Termine für die Planung: Datum des Geldeingangs, Bezeichnung, Betrag
pub fn upcoming(c: &Connection, co: &Company, until: &str) -> Res<Vec<(String, String, Cents)>> {
    let mut out = vec![];
    for r in rows(c, "SELECT r.*, k.name customer, k.payment_days FROM recurring r JOIN contacts k ON k.id=r.contact_id WHERE r.company_id=? AND r.active=1", params![co.id])? {
        let mut next = s(&r, "next_date");
        let days = r["payment_days"].as_i64().unwrap_or(co.payment_days);
        for _ in 0..60 {
            let paid = db::add_days(&next, days);
            if paid.as_str() > until || (!s(&r, "end_date").is_empty() && next > s(&r, "end_date")) {
                break;
            }
            out.push((paid, format!("{} · {}", s(&r, "customer"), s(&r, "label")), n(&r, "gross")));
            next = db::add_months(&next, n(&r, "every"), n(&r, "day"));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zeitraeume_und_platzhalter() {
        assert_eq!(period("2027-02-01", 1, 1, false), ("2027-02-01".into(), "2027-02-28".into()));
        assert_eq!(period("2027-04-01", 3, 1, true), ("2027-01-01".into(), "2027-03-31".into()));
        assert_eq!(db::add_months("2027-01-31", 1, 31), "2027-02-28");
        assert_eq!(db::add_months("2027-02-28", 1, 31), "2027-03-31");
        assert_eq!(db::add_months("2026-12-15", 1, 15), "2027-01-15");
        assert_eq!(db::add_months("2027-01-15", -1, 15), "2026-12-15");
        assert_eq!(fill("Wartung {MONAT} {JAHR}, {QUARTAL}", "2027-03-01", "2027-03-31"), "Wartung März 2027, Q1");
        assert_eq!(db::month_end("2028-02"), "2028-02-29");
    }
}
