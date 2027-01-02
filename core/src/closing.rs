//! Monatsabschluss: prüft einen Monat Punkt für Punkt und sagt, was noch fehlt.
use crate::{
    cash, db::{self, de, int, rows, Company, Res},
    reports,
};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

pub fn check(c: &Connection, co: &Company, month: &str) -> Res<Value> {
    let from = format!("{month}-01");
    if !db::valid_date(&from) {
        return Err("Bitte einen Monat wählen.".into());
    }
    let to = db::month_end(month);
    let today = db::today();
    let mut out: Vec<Value> = vec![];
    let mut add = |key: &str, state: &str, title: String, detail: String, view: &str| out.push(json!({ "key": key, "state": state, "title": title, "detail": detail, "view": view }));
    let n = |sql: &str| int(c, sql, params![co.id, from, to]);

    let docs = n("SELECT COUNT(*) FROM documents WHERE company_id=? AND status='neu' AND (doc_date='' OR doc_date BETWEEN ? AND ?)")?;
    if docs == 0 { add("belege", "ok", "Alle Belege sind gebucht".into(), String::new(), "eingang") } else { add("belege", "offen", format!("{docs} {} noch nicht gebucht", if docs == 1 { "Beleg ist" } else { "Belege sind" }), "Auch Belege ohne Datum zählen mit.".into(), "eingang") }

    let mut missing = vec![];
    for b in rows(c, "SELECT name, (SELECT MAX(date) FROM transactions t WHERE t.bank_id=b.id) last FROM bank_accounts b WHERE b.company_id=?", params![co.id])? {
        // Am Monatsende ist oft Wochenende, deshalb reicht ein Umsatz in den letzten Tagen
        if b["last"].as_str().unwrap_or("") < db::add_days(&to, -4).as_str() {
            missing.push(format!("{}{}", b["name"].as_str().unwrap_or(""), b["last"].as_str().map(|d| format!(" (bis {})", de(d))).unwrap_or(" (leer)".into())));
        }
    }
    if missing.is_empty() { add("auszug", "ok", "Kontoauszüge reichen bis zum Monatsende".into(), String::new(), "bank") } else { add("auszug", "offen", "Kontoauszug prüfen".into(), format!("Keine Umsätze in den letzten Tagen des Monats: {}.", missing.join(", ")), "bank") }

    let tx = n("SELECT COUNT(*) FROM transactions WHERE company_id=? AND status='offen' AND date BETWEEN ? AND ?")?;
    // Ohne vollständigen Auszug ist „alle“ nicht belegt, deshalb kein grüner Haken
    if tx == 0 && !missing.is_empty() { add("zahlungen", "info", "Die eingelesenen Zahlungen sind zugeordnet".into(), "Mit dem fehlenden Kontoauszug können weitere dazukommen.".into(), "aufgaben") } else if tx == 0 { add("zahlungen", "ok", "Alle Zahlungen sind zugeordnet".into(), String::new(), "aufgaben") } else { add("zahlungen", "offen", format!("{tx} {} offen", if tx == 1 { "Zahlung ist" } else { "Zahlungen sind" }), "Ordne sie einem Beleg zu oder buche sie direkt.".into(), "aufgaben") }

    // Ausgaben, die ohne Beleg direkt vom Konto gebucht sind und Vorsteuer enthalten
    let bare = rows(c, "SELECT DISTINCT e.text FROM entries e JOIN lines l ON l.entry_id=e.id WHERE e.company_id=? AND e.date BETWEEN ? AND ? AND e.document_id IS NULL AND e.tx_id IS NOT NULL AND e.storno_of IS NULL AND l.role='tax_in' AND NOT EXISTS (SELECT 1 FROM entries x WHERE x.storno_of=e.id)", params![co.id, from, to])?;
    if bare.is_empty() { add("ohne_beleg", "ok", "Zu jeder Vorsteuer gibt es einen Beleg".into(), String::new(), "bank") } else { add("ohne_beleg", "offen", format!("{} {} mit Vorsteuer, aber ohne Beleg", bare.len(), if bare.len() == 1 { "Zahlung" } else { "Zahlungen" }), reports::enumerate(&bare.iter().filter_map(|r| r["text"].as_str().map(String::from)).collect::<Vec<_>>()), "bank") }

    let transit = int(c, "SELECT SUM(l.debit-l.credit) FROM lines l JOIN entries e ON e.id=l.entry_id WHERE e.company_id=? AND l.account=? AND e.date<=?", params![co.id, co.acc("transit"), to])?;
    if transit != 0 { add("transit", "offen", format!("Auf dem Geldtransit stehen noch {}", co.geld(transit)), "Eine Umbuchung zwischen Konten oder Kasse hat noch keine Gegenbuchung.".into(), "buchungen") }

    if n("SELECT COUNT(*) FROM lines l JOIN entries e ON e.id=l.entry_id WHERE e.company_id=?1 AND e.date BETWEEN ?2 AND ?3 AND l.account=(SELECT no FROM accounts WHERE company_id=?1 AND key='kasse')")? > 0 {
        let counted = cash::last_count(c, co)?;
        if let Some(d) = cash::negative_day(c, co)? {
            add("kasse", "offen", format!("Die Kasse ist am {} im Minus", de(&d)), "Trage die fehlende Einlage oder Einnahme nach.".into(), "kasse");
        } else if counted >= from {
            add("kasse", "ok", format!("Kasse gezählt am {}", de(&counted)), String::new(), "kasse");
        } else {
            add("kasse", "offen", "Kasse zählen".into(), format!("Vergleiche den Bestand mit dem {} und halte das Ergebnis fest.", co.regeln().worte.kassenbuch), "kasse");
        }
    }

    let (vf, vt) = crate::planning::vat_period(&co.vat_period, &to);
    let (r, worte) = (co.regeln(), &co.regeln().worte);
    let v = reports::steuer(c, co, &vf, &vt)?;
    if v.meta["needed"] == true && vt == to {
        let due = v.meta["due"].as_i64().unwrap_or(0);
        add("ustva", "info", format!("{} {} bis {}: {} {}", worte.steuer, de(&vf), de(&vt), co.geld(due.abs()), if due >= 0 { "Zahlung" } else { "Erstattung" }), format!("Übertrage die Werte bis {} {} oder gib sie {}.", de(v.meta["deadline"].as_str().unwrap_or("")), worte.wohin, worte.mit_berater), r.steuerbericht);
    }
    let zm = co.land.bericht("zm").map(|b| (b.bauen)(c, co, &vf, &vt)).transpose()?;
    if let Some(zm) = zm.filter(|zm| vt == to && zm.meta["count"].as_i64().unwrap_or(0) > 0) {
        add("zm", "info", "Zusammenfassende Meldung abgeben".into(), format!("Du hattest Umsätze mit Unternehmen in der EU. Übliche Frist: {}.", de(zm.meta["deadline"].as_str().unwrap_or(""))), "zm");
    }
    if month.ends_with("-12") {
        let year = month[..4].parse::<i64>().unwrap_or(0);
        let open = crate::workspace::assets(c, co, year)?.as_array().into_iter().flatten().filter(|a| a["booked"] != true && a["year_amount"].as_i64().unwrap_or(0) > 0).count();
        if open > 0 { add("afa", "offen", "Abschreibungen buchen".into(), format!("Für {} fehlt die Abschreibung {year}.", if open == 1 { "eine Anlage".to_string() } else { format!("{open} Anlagen") }), "anlagen") }
    }
    let done = co.locked_until >= to;
    let open = out.iter().filter(|x| x["state"] == "offen").count();
    Ok(json!({ "month": month, "from": from, "to": to, "items": out, "open": open, "locked": done, "over": to < today, "locked_until": co.locked_until }))
}
