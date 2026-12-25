//! Kassenbuch: Einnahmen und Ausgaben in bar mit laufendem Bestand, dazu die Kassenzählung.
//! Das ist ein Kassenbuch für die offene Ladenkasse, keine Registrierkasse mit technischer Sicherheitseinrichtung.
use crate::{
    db::{self, audit, de, exec, int, row, rows, text, Company, Res},
    money::{self, Cents},
    workspace,
};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

pub fn balance(c: &Connection, co: &Company, until: &str) -> Res<Cents> {
    int(c, "SELECT SUM(l.debit-l.credit) FROM lines l JOIN entries e ON e.id=l.entry_id WHERE e.company_id=? AND l.account=? AND e.date<=?", params![co.id, co.acc("kasse"), until])
}

/// Bewegungen der Kasse mit Bestand nach jeder Buchung. Einnahmen eines Tages stehen vor den Ausgaben.
fn moves(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Vec<Value>> {
    let k = co.acc("kasse");
    let mut bal = balance(c, co, &db::add_days(from, -1))?;
    let mut v = rows(
        c,
        "SELECT e.id, e.no, e.date, e.text, e.reference, e.document_id, e.locked, e.kind, e.storno_of, SUM(l.debit-l.credit) amount,
          (SELECT x.id FROM entries x WHERE x.storno_of=e.id) reversed_by,
          CASE WHEN e.counter=?2 THEN (SELECT account FROM lines b WHERE b.entry_id=e.id AND b.role='base' ORDER BY b.id LIMIT 1) ELSE e.counter END other
         FROM lines l JOIN entries e ON e.id=l.entry_id WHERE e.company_id=?1 AND l.account=?2 AND e.date BETWEEN ?3 AND ?4 GROUP BY e.id ORDER BY e.date, SUM(l.debit-l.credit)<0, e.id",
        params![co.id, k, from, to],
    )?;
    for r in &mut v {
        bal += r["amount"].as_i64().unwrap_or(0);
        r["balance"] = json!(bal);
        r["other_name"] = json!(db::account_name(c, co.id, r["other"].as_str().unwrap_or("")).unwrap_or_default());
    }
    Ok(v)
}

/// Erster Tag, an dem weniger als nichts in der Kasse läge
pub fn negative_day(c: &Connection, co: &Company) -> Res<Option<String>> {
    Ok(row(
        c,
        "SELECT date FROM (SELECT date, SUM(day) OVER (ORDER BY date) bal FROM (SELECT e.date, SUM(l.debit-l.credit) day FROM lines l JOIN entries e ON e.id=l.entry_id WHERE e.company_id=? AND l.account=? GROUP BY e.date)) WHERE bal<0 ORDER BY date LIMIT 1",
        params![co.id, co.acc("kasse")],
    )?
    .and_then(|r| r["date"].as_str().map(String::from)))
}

pub fn book(c: &Connection, co: &Company, p: &Value) -> Res<i64> {
    let kasse = co.acc("kasse");
    let kind = p["kind"].as_str().unwrap_or("");
    let own = p["account"].as_str().unwrap_or("").to_string();
    let (income, account) = match kind {
        "einnahme" => (true, own),
        "ausgabe" => (false, own),
        "einlage" => (true, co.acc("privateinlage")),
        "entnahme" => (false, co.acc("privatentnahme")),
        "von_bank" => (true, co.acc("transit")),
        "zur_bank" => (false, co.acc("transit")),
        _ => return Err("Bitte wähle, was in der Kasse passiert ist.".into()),
    };
    if account.is_empty() || account == kasse {
        return Err("Bitte wähle ein Konto für die Einnahme oder Ausgabe.".into());
    }
    let date = p["date"].as_str().unwrap_or("");
    if date > db::today().as_str() {
        return Err("Eine Barbewegung in der Zukunft gibt es nicht. Bitte prüfe das Datum.".into());
    }
    let (soll, haben) = if income { (kasse, account) } else { (account, kasse) };
    let before = negative_day(c, co)?;
    let id = workspace::manual(c, co, &json!({ "soll": soll, "haben": haben, "amount": p["amount"], "tax": p["tax"], "date": date, "text": p["text"], "reference": p["reference"] }))?;
    if let Some(d) = negative_day(c, co)?.filter(|d| before.as_ref().is_none_or(|b| d < b)) {
        return Err(format!("Am {} wäre die Kasse im Minus. Das geht in bar nicht. Prüfe Betrag und Datum oder trage erst die fehlende Einlage ein.", de(&d)));
    }
    Ok(id)
}

pub fn list(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Value> {
    if !db::valid_date(from) || !db::valid_date(to) || from > to {
        return Err("Bitte einen gültigen Zeitraum wählen.".into());
    }
    let m = moves(c, co, from, to)?;
    let sum = |f: fn(&i64) -> bool| m.iter().filter_map(|r| r["amount"].as_i64()).filter(f).sum::<Cents>();
    let today = db::today();
    Ok(json!({
        "opening": balance(c, co, &db::add_days(from, -1))?, "closing": balance(c, co, to)?, "today": balance(c, co, &today)?, "in": sum(|x| *x > 0), "out": sum(|x| *x < 0), "rows": m,
        "negative": negative_day(c, co)?,
        "counts": rows(c, "SELECT * FROM cash_counts WHERE company_id=? ORDER BY date DESC, id DESC LIMIT 12", params![co.id])?,
        "used": int(c, "SELECT COUNT(*) FROM lines l JOIN entries e ON e.id=l.entry_id WHERE e.company_id=? AND l.account=?", params![co.id, co.acc("kasse")])? > 0,
    }))
}

const COINS: [i64; 15] = [50000, 20000, 10000, 5000, 2000, 1000, 500, 200, 100, 50, 20, 10, 5, 2, 1];

/// Hält eine Zählung fest. Eine Differenz bleibt sichtbar, gebucht wird sie nur von Hand.
pub fn count(c: &Connection, co: &Company, p: &Value) -> Res<Value> {
    let date = p["date"].as_str().unwrap_or("");
    if !db::valid_date(date) || date > db::today().as_str() {
        return Err("Bitte ein gültiges Datum wählen, höchstens heute.".into());
    }
    let mut sum = 0;
    for (k, v) in p["detail"].as_object().into_iter().flatten() {
        let (coin, n) = (k.parse::<i64>().unwrap_or(0), v.as_i64().unwrap_or(-1));
        if !COINS.contains(&coin) || !(0..=100_000).contains(&n) {
            return Err("Bitte prüfe die Stückzahlen.".into());
        }
        sum += coin * n;
    }
    let book = balance(c, co, date)?;
    exec(c, "INSERT INTO cash_counts(company_id, date, counted, book, detail_json, created) VALUES(?,?,?,?,?,?)", params![co.id, date, sum, book, p["detail"].to_string(), db::now()])?;
    let id = c.last_insert_rowid();
    let diff = sum - book;
    audit(c, co.id, "gezählt", "kasse", id, &format!("Kasse am {} gezählt: {} €, laut Kassenbuch {} €{}", de(date), money::fmt(sum), money::fmt(book), if diff == 0 { String::new() } else { format!(", Differenz {} €", money::fmt(diff)) }), p["detail"].clone())?;
    Ok(json!({ "id": id, "counted": sum, "book": book, "difference": diff }))
}

pub fn last_count(c: &Connection, co: &Company) -> Res<String> {
    text(c, "SELECT MAX(date) FROM cash_counts WHERE company_id=?", params![co.id])
}
