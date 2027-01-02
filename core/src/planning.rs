//! Liquidität: Was ist da, was kommt, was geht und was davon gehört dem Finanzamt?
//! Gerechnet wird nur mit bekannten Posten. Künftige Umsätze schätzt die App nicht.
use crate::{
    cash, db::{self, audit, de, exec, int, rows, Company, Res},
    matching, money::{self, Cents},
    recurring, reports,
};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

fn event(date: &str, kind: &str, label: String, amount: Cents, late: bool, doc: Option<i64>) -> Value {
    json!({ "date": date, "kind": kind, "label": label, "amount": amount, "late": late, "document": doc })
}

/// Voranmeldungszeitraum, in dem ein Tag liegt
pub fn vat_period(kind: &str, day: &str) -> (String, String) {
    let (y, m) = (&day[..4], day[5..7].parse::<i64>().unwrap_or(1));
    match kind {
        "quartal" => {
            let q = (m - 1) / 3 * 3 + 1;
            (format!("{y}-{q:02}-01"), db::month_end(&format!("{y}-{:02}", q + 2)))
        }
        "halbjahr" if m <= 6 => (format!("{y}-01-01"), format!("{y}-06-30")),
        "halbjahr" => (format!("{y}-07-01"), format!("{y}-12-31")),
        "jahr" => (format!("{y}-01-01"), format!("{y}-12-31")),
        _ => (format!("{y}-{m:02}-01"), db::month_end(&day[..7])),
    }
}

/// Umsatzsteuer, die für abgeschlossene Zeiträume und den laufenden noch zu zahlen ist
fn vat_events(c: &Connection, co: &Company, today: &str) -> Res<Vec<Value>> {
    let kind = co.vat_period.as_str();
    if kind == "jahr" {
        return Ok(vec![]);
    }
    let mut out = vec![];
    let (now_from, now_to) = vat_period(kind, today);
    let (old_from, old_to) = vat_period(kind, &db::add_days(&now_from, -1));
    for (from, to, open) in [(old_from, old_to, false), (now_from, now_to, true)] {
        let r = reports::steuer(c, co, &from, &to)?;
        let (due, day) = (r.meta["due"].as_i64().unwrap_or(0), r.meta["deadline"].as_str().unwrap_or("").to_string());
        if due == 0 || day.as_str() < today || r.meta["needed"] != true {
            continue;
        }
        // Ist die Zahllast schon überwiesen, zählt sie nicht noch einmal
        let paid = int(c, "SELECT SUM(l.debit-l.credit) FROM lines l JOIN entries e ON e.id=l.entry_id WHERE e.company_id=? AND l.account=? AND e.date>?", params![co.id, co.acc("ustva"), to])?;
        if !open && due > 0 && paid >= due - 100 {
            continue;
        }
        out.push(event(&day, "steuer", format!("{} {} bis {}{}", co.regeln().worte.steuer, de(&from), de(&to), if open { ", bisheriger Stand" } else { "" }), -due, false, None));
    }
    Ok(out)
}

/// Gewinn des Jahres und die Rücklage für die Steuer darauf
fn reserve(c: &Connection, co: &Company, today: &str) -> Res<Value> {
    let year: i64 = today[..4].parse().unwrap_or(0);
    let (pct, form) = (int(c, "SELECT tax_reserve FROM companies WHERE id=?", params![co.id])?, db::text(c, "SELECT legal_form FROM companies WHERE id=?", params![co.id])?);
    // Kapitalgesellschaften bilanzieren, für alle anderen zählt die Ergebnisrechnung des Landes
    let accrual = ["GmbH", "UG", "AG"].iter().any(|f| form.starts_with(f));
    // Gewinn, gewünschte Rücklage und gezahlte Steuern eines Jahres
    let jahr = |y: i64, bis: &str| -> Res<(Cents, Cents, Cents)> {
        let (from, to) = (format!("{y}-01-01"), format!("{y}-12-31"));
        let profit = if accrual { reports::result_of(&reports::bwa_groups(c, co, &from, bis)?) } else { reports::ergebnis(c, co, &from, bis)?.meta["profit"].as_i64().unwrap_or(0) };
        let paid = int(c, "SELECT SUM(l.debit-l.credit) FROM lines l JOIN entries e ON e.id=l.entry_id WHERE e.company_id=? AND l.account=? AND e.date BETWEEN ? AND ?", params![co.id, co.acc("privatsteuern"), from, to])?;
        Ok((profit, money::div_round(profit.max(0) as i128 * pct as i128, 100), paid))
    };
    let (profit, want, paid) = jahr(year, today)?;
    // Die Steuer auf den Gewinn des Vorjahres ist am 1. Januar noch nicht gezahlt. Was seither ans Amt ging, deckt zuerst sie.
    let (old_profit, old_want, old_paid) = jahr(year - 1, &format!("{}-12-31", year - 1))?;
    let done = db::text(c, "SELECT value FROM settings WHERE key=?", params![format!("steuer:fertig:{}:{}", co.id, year - 1)])? == "1";
    let old_open = if done { 0 } else { (old_want - old_paid.max(0)).max(0) };
    let old = (old_open - paid.max(0)).max(0);
    let now = (want - (paid.max(0) - (old_open - old))).max(0);
    Ok(json!({
        "year": year, "profit": profit, "percent": pct, "target": want, "paid": paid, "current": now, "amount": old + now,
        "previous": { "year": year - 1, "profit": old_profit, "paid": old_paid, "amount": old, "done": done, "needed": old_want > 0 },
    }))
}

pub fn forecast(c: &Connection, co: &Company, months: i64) -> Res<Value> {
    let today = db::today();
    let until = db::add_months(&today, months.clamp(1, 12), 31);
    let banks = matching::bank_accounts(c, co)?;
    let bank: Cents = banks.iter().filter_map(|b| b["balance"].as_i64()).sum();
    let cash = cash::balance(c, co, &today)?;
    let start = bank + cash;
    let mut ev = vec![];
    for o in matching::open_items(c, co)?.iter().filter(|o| o.booked && o.open != 0) {
        let d = rows(c, "SELECT d.due_date, d.doc_date, k.payment_days FROM documents d LEFT JOIN contacts k ON k.id=d.contact_id WHERE d.id=?", params![o.id])?.pop().unwrap_or_default();
        let s = |k: &str| d[k].as_str().unwrap_or("");
        let due = if s("due_date").is_empty() { db::add_days(s("doc_date"), d["payment_days"].as_i64().unwrap_or(co.payment_days)) } else { s("due_date").to_string() };
        let late = due < today;
        // Überfälliges bezahlst du sofort. Bei Kunden rechnet die Planung vorsichtig mit zwei Wochen.
        let day = if !late { due } else if o.outgoing { db::add_days(&today, 14) } else { today.clone() };
        let label = format!("{}{}", o.partner, if o.number.is_empty() { String::new() } else { format!(" · {}", o.number) });
        ev.push(event(&day, if o.outgoing { "kunde" } else { "lieferant" }, label, if o.outgoing { o.open } else { -o.open }, late, Some(o.id)));
    }
    for (day, label, gross) in recurring::upcoming(c, co, &until)? {
        ev.push(event(&day.max(today.clone()), "abo", label, gross, false, None));
    }
    let plan = rows(c, "SELECT * FROM plan_items WHERE company_id=? ORDER BY date, id", params![co.id])?;
    for p in &plan {
        let (every, day) = (p["every"].as_i64().unwrap_or(0), p["date"].as_str().unwrap_or("").to_string());
        let (dom, end) = (day.get(8..10).and_then(|x| x.parse().ok()).unwrap_or(1), p["end_date"].as_str().unwrap_or("").to_string());
        for i in 0..240 {
            let d = if i == 0 { day.clone() } else { db::add_months(&day, every * i, dom) };
            if d > until || (!end.is_empty() && d > end) {
                break;
            }
            if d >= today {
                ev.push(event(&d, "plan", p["label"].as_str().unwrap_or("").to_string(), p["amount"].as_i64().unwrap_or(0), false, None));
            }
            if every == 0 {
                break;
            }
        }
    }
    ev.extend(vat_events(c, co, &today)?);
    ev.retain(|e| e["date"].as_str().unwrap_or("") <= until.as_str());
    ev.sort_by(|a, b| (a["date"].as_str(), a["amount"].as_i64()).cmp(&(b["date"].as_str(), b["amount"].as_i64())));
    let (mut bal, mut low) = (start, json!({ "date": today, "balance": start }));
    let mut points = vec![json!({ "date": today, "balance": start })];
    for e in &mut ev {
        bal += e["amount"].as_i64().unwrap_or(0);
        e["balance"] = json!(bal);
        if bal < low["balance"].as_i64().unwrap_or(0) {
            low = json!({ "date": e["date"], "balance": bal });
        }
        match points.last_mut() {
            Some(p) if p["date"] == e["date"] => p["balance"] = json!(bal),
            _ => points.push(json!({ "date": e["date"], "balance": bal })),
        }
    }
    points.push(json!({ "date": until, "balance": bal }));
    let tax = reserve(c, co, &today)?;
    let vat: Cents = ev.iter().filter(|e| e["kind"] == "steuer").filter_map(|e| e["amount"].as_i64()).map(|a| (-a).max(0)).sum();
    let soon = db::add_days(&today, 30);
    let bills: Cents = ev.iter().filter(|e| e["kind"] == "lieferant" && e["date"].as_str().unwrap_or("") <= soon.as_str()).filter_map(|e| e["amount"].as_i64()).map(|a| -a).sum();
    let mut notes = vec![format!("Enthalten sind nur bekannte Posten: offene Rechnungen, wiederkehrende Rechnungen, geplante Posten und die {}. Neue Umsätze schätzt die App nicht.", co.regeln().worte.steuer)];
    if let Some(old) = banks.iter().filter_map(|b| b["last_date"].as_str()).min().filter(|d| db::days_between(d, &today) > 7) {
        notes.push(format!("Der älteste Kontostand ist vom {}. Lies den aktuellen Auszug ein, dann stimmt der Startwert.", de(old)));
    }
    Ok(json!({
        "today": today, "until": until, "bank": bank, "cash": cash, "start": start, "end": bal, "lowest": low, "events": ev, "points": points, "plan": plan, "notes": notes,
        "vat": vat, "bills": bills, "reserve": tax, "free": start - vat - bills - tax["amount"].as_i64().unwrap_or(0),
    }))
}

pub fn save_item(c: &Connection, co: &Company, p: &Value) -> Res<i64> {
    let (label, date, end) = (p["label"].as_str().unwrap_or("").trim(), p["date"].as_str().unwrap_or(""), p["end_date"].as_str().unwrap_or(""));
    let (amount, every) = (p["amount"].as_i64().unwrap_or(0), p["every"].as_i64().unwrap_or(0));
    if label.is_empty() || amount == 0 {
        return Err("Bitte Bezeichnung und Betrag eingeben.".into());
    }
    if !db::valid_date(date) || (!end.is_empty() && (!db::valid_date(end) || end < date)) {
        return Err("Bitte ein gültiges Datum eingeben.".into());
    }
    if !(0..=12).contains(&every) {
        return Err("Möglich sind Abstände von einem bis zwölf Monaten.".into());
    }
    let id = match p["id"].as_i64() {
        Some(id) => {
            if exec(c, "UPDATE plan_items SET label=?, amount=?, date=?, every=?, end_date=? WHERE id=? AND company_id=?", params![label, amount, date, every, end, id, co.id])? == 0 {
                return Err("Der geplante Posten ist nicht mehr da.".into());
            }
            id
        }
        None => {
            exec(c, "INSERT INTO plan_items(company_id, label, amount, date, every, end_date, created) VALUES(?,?,?,?,?,?,?)", params![co.id, label, amount, date, every, end, db::now()])?;
            c.last_insert_rowid()
        }
    };
    audit(c, co.id, "gespeichert", "planung", id, &format!("Geplanter Posten „{label}“ über {}", co.geld(amount)), Value::Null)?;
    Ok(id)
}

pub fn delete_item(c: &Connection, co: &Company, id: i64) -> Res<()> {
    exec(c, "DELETE FROM plan_items WHERE id=? AND company_id=?", params![id, co.id]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zeitraeume() {
        assert_eq!(vat_period("monat", "2028-02-10"), ("2028-02-01".into(), "2028-02-29".into()));
        assert_eq!(vat_period("quartal", "2026-12-24"), ("2026-10-01".into(), "2026-12-31".into()));
        assert_eq!(vat_period("halbjahr", "2026-06-30"), ("2026-01-01".into(), "2026-06-30".into()));
        assert_eq!(vat_period("halbjahr", "2026-07-01"), ("2026-07-01".into(), "2026-12-31".into()));
    }
}
