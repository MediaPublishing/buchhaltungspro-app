//! Firmen, Kontakte, Journal, Festschreibung, Anlagen, Aufgaben, Übersicht und Suche.
use crate::{
    chart,
    db::{self, audit, de, exec, int, row, rows, text, Company, NewEntry, Res},
    documents, extract, matching,
    money::{self, Cents},
    posting::{self, Posting, Side, Split},
    reports, suggest, tax,
};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").trim().to_string()
}

// ---------- Firmen ----------

pub fn companies(c: &Connection) -> Res<Vec<Value>> {
    rows(
        c,
        "SELECT c.*, (SELECT MAX(date) FROM entries e WHERE e.company_id=c.id) last_activity, (SELECT COUNT(*) FROM entries e WHERE e.company_id=c.id) entries FROM companies c ORDER BY c.id",
        &[],
    )
}

const COMPANY_FIELDS: &[&str] = &[
    "name", "legal_form", "owner", "street", "zip", "city", "country", "tax_no", "vat_id", "email", "phone", "iban", "bic", "bank_name", "vat_method", "vat_period", "vat_exempt", "datev_berater", "datev_mandant", "invoice_prefix",
];

fn check_company(p: &Value) -> Res<()> {
    if p.get("name").is_some() && s(p, "name").is_empty() {
        return Err("Bitte gib der Firma einen Namen.".into());
    }
    let iban = s(p, "iban");
    if !iban.is_empty() && !extract::iban_ok(&iban) {
        return Err("Die IBAN stimmt nicht, die Prüfziffer passt nicht.".into());
    }
    for (k, max, label) in [("datev_berater", 7, "Beraternummer"), ("datev_mandant", 5, "Mandantennummer")] {
        let v = s(p, k);
        if v.len() > max || !v.chars().all(|c| c.is_ascii_digit()) {
            return Err(format!("Die {label} darf nur aus bis zu {max} Ziffern bestehen."));
        }
    }
    let prefix = s(p, "invoice_prefix");
    if !prefix.chars().all(|c| c.is_ascii_alphanumeric()) || prefix.len() > 6 {
        return Err("Das Kürzel für Rechnungsnummern darf bis zu sechs Buchstaben oder Ziffern haben.".into());
    }
    Ok(())
}

pub fn create_company(c: &Connection, p: &Value) -> Res<i64> {
    check_company(p)?;
    let name = s(p, "name");
    if name.is_empty() {
        return Err("Bitte gib der Firma einen Namen.".into());
    }
    let chart_name = if s(p, "chart") == "SKR04" { "SKR04" } else { "SKR03" };
    exec(c, "INSERT INTO companies(name, chart, created) VALUES(?,?,?)", params![name, chart_name, db::now()])?;
    let id = c.last_insert_rowid();
    db::seed_accounts(c, id, chart_name)?;
    update_company(c, id, p)?;
    audit(c, id, "angelegt", "firma", id, &format!("Firma „{name}“ mit {chart_name} angelegt"), Value::Null)?;
    Ok(id)
}

pub fn update_company(c: &Connection, id: i64, p: &Value) -> Res<()> {
    check_company(p)?;
    let before = row(c, "SELECT * FROM companies WHERE id=?", params![id])?.ok_or("Firma nicht gefunden.")?;
    if let Some(x) = p["vat_exempt"].as_str().filter(|x| !x.is_empty()) {
        if !tax::EXEMPTIONS.iter().any(|e| e.0 == x) {
            return Err("Diese Steuerbefreiung kennt die App nicht.".into());
        }
        if p["small_business"].as_bool() == Some(true) {
            return Err("Bitte wähle entweder Kleinunternehmer oder eine Steuerbefreiung nach § 4 UStG.".into());
        }
    }
    // Kleinunternehmer und Befreiung schließen sich aus, die neue Angabe löst die alte ab
    let mut p = p.clone();
    if p["small_business"].as_bool() == Some(true) {
        p["vat_exempt"] = json!("");
    } else if p["vat_exempt"].as_str().is_some_and(|x| !x.is_empty()) {
        p["small_business"] = json!(false);
    }
    let p = &p;
    let mut changed = vec![];
    for k in COMPANY_FIELDS {
        if let Some(v) = p.get(*k).and_then(|v| v.as_str()) {
            let v = if *k == "iban" { v.replace(' ', "").to_uppercase() } else { v.trim().to_string() };
            if before[*k] != v.as_str() {
                exec(c, &format!("UPDATE companies SET {k}=? WHERE id=?"), params![v, id])?;
                changed.push(json!({ "field": k, "from": before[*k], "to": v }));
            }
        }
    }
    if let Some(b) = p["small_business"].as_bool() {
        let was = before["small_business"].as_i64() == Some(1);
        if was != b {
            exec(c, "UPDATE companies SET small_business=? WHERE id=?", params![b, id])?;
            let word = |x| if x { "ja" } else { "nein" };
            changed.push(json!({ "field": "small_business", "from": word(was), "to": word(b) }));
        }
    }
    let status = |v: &Value| (v["small_business"].as_i64() == Some(1), v["vat_exempt"].as_str().unwrap_or("").to_string());
    let after = row(c, "SELECT small_business, vat_exempt FROM companies WHERE id=?", params![id])?.unwrap_or_default();
    if status(&after) != status(&before) {
        // Gelernte Regeln und offene Belege sofort nach dem neuen Status vorschlagen
        let co = db::company(c, id)?;
        suggest::realign(c, &co)?;
        for d in rows(c, "SELECT id FROM documents WHERE company_id=? AND status='neu'", params![id])? {
            documents::resuggest(c, &co, d["id"].as_i64().unwrap_or(0))?;
        }
    }
    for k in ["payment_days", "invoice_next", "tax_reserve"] {
        if let Some(n) = p[k].as_i64() {
            if k == "tax_reserve" && !(0..=60).contains(&n) {
                return Err("Die Rücklage liegt zwischen 0 und 60 Prozent.".into());
            }
            if n < 0 || (k == "invoice_next" && n < before[k].as_i64().unwrap_or(1)) {
                return Err(if k == "invoice_next" { "Die nächste Rechnungsnummer darf nicht kleiner werden, sonst gibt es Nummern doppelt." } else { "Das Zahlungsziel darf nicht negativ sein." }.into());
            }
            if before[k] != n {
                exec(c, &format!("UPDATE companies SET {k}=? WHERE id=?"), params![n, id])?;
                changed.push(json!({ "field": k, "from": before[k].to_string(), "to": n.to_string() }));
            }
        }
    }
    if !changed.is_empty() {
        audit(c, id, "geändert", "firma", id, "Firmendaten geändert", json!(changed))?;
    }
    Ok(())
}

// ---------- Kontakte ----------

pub fn contacts(c: &Connection, co: &Company, q: &str) -> Res<Value> {
    let q = format!("%{}%", q.to_lowercase());
    Ok(json!(rows(
        c,
        "SELECT k.*, (SELECT COUNT(*) FROM documents d WHERE d.contact_id=k.id AND d.status IN ('neu','gebucht')) docs,
          COALESCE((SELECT SUM(d.gross) FROM documents d WHERE d.contact_id=k.id AND d.status='gebucht' AND d.direction='eingang'),0) spent,
          COALESCE((SELECT SUM(d.gross) FROM documents d WHERE d.contact_id=k.id AND d.status='gebucht' AND d.direction='ausgang'),0) earned
         FROM contacts k WHERE k.company_id=?1 AND (?2='%%' OR LOWER(k.name||' '||k.city||' '||k.email||' '||k.vat_id) LIKE ?2) ORDER BY k.name COLLATE NOCASE",
        params![co.id, q],
    )?))
}

pub fn save_contact(c: &Connection, co: &Company, p: &Value) -> Res<i64> {
    let name = s(p, "name");
    if name.is_empty() {
        return Err("Bitte gib dem Kontakt einen Namen.".into());
    }
    let iban = s(p, "iban").replace(' ', "").to_uppercase();
    if !iban.is_empty() && !extract::iban_ok(&iban) {
        return Err("Die IBAN stimmt nicht, die Prüfziffer passt nicht.".into());
    }
    let id = p["id"].as_i64();
    if int(c, "SELECT COUNT(*) FROM contacts WHERE company_id=? AND name=? COLLATE NOCASE AND id<>?", params![co.id, name, id.unwrap_or(0)])? > 0 {
        return Err(format!("Einen Kontakt „{name}“ gibt es schon."));
    }
    let is_new = id.is_none();
    let id = match id {
        Some(id) => id,
        None => {
            exec(c, "INSERT INTO contacts(company_id, name, created) VALUES(?,?,?)", params![co.id, name, db::now()])?;
            c.last_insert_rowid()
        }
    };
    exec(
        c,
        "UPDATE contacts SET name=?, is_supplier=?, is_customer=?, street=?, zip=?, city=?, country=?, vat_id=?, iban=?, email=?, phone=?, note=?, payment_days=? WHERE id=? AND company_id=?",
        params![name, p["is_supplier"].as_bool().unwrap_or(p["is_supplier"].as_i64() == Some(1)), p["is_customer"].as_bool().unwrap_or(p["is_customer"].as_i64() == Some(1)), s(p, "street"), s(p, "zip"), s(p, "city"),
            if s(p, "country").is_empty() { "DE".into() } else { s(p, "country").to_uppercase() }, s(p, "vat_id").replace(' ', ""), iban, s(p, "email"), s(p, "phone"), s(p, "note"), p["payment_days"].as_i64(), id, co.id],
    )?;
    if let Some(r) = p["buyer_ref"].as_str() {
        exec(c, "UPDATE contacts SET buyer_ref=? WHERE id=? AND company_id=?", params![r.trim(), id, co.id])?;
    }
    audit(c, co.id, if is_new { "angelegt" } else { "geändert" }, "kontakt", id, &format!("Kontakt „{name}“ {}", if is_new { "angelegt" } else { "geändert" }), Value::Null)?;
    Ok(id)
}

// ---------- Konten ----------

pub fn accounts(c: &Connection, co: &Company) -> Res<Value> {
    Ok(json!(rows(c, "SELECT a.no, a.name, a.kind, a.key, a.auto, a.usual, a.custom, (SELECT COUNT(*) FROM lines l JOIN entries e ON e.id=l.entry_id WHERE e.company_id=a.company_id AND l.account=a.no) used FROM accounts a WHERE a.company_id=? ORDER BY a.no", params![co.id])?))
}

/// Eigenes Konto anlegen. Auswertungsgruppen kommen vom gewählten Vorbildkonto.
pub fn add_account(c: &Connection, co: &Company, p: &Value) -> Res<()> {
    let (no, name, like) = (s(p, "no"), s(p, "name"), s(p, "like"));
    if no.len() != 4 || !no.chars().all(|c| c.is_ascii_digit()) {
        return Err("Die Kontonummer braucht genau vier Ziffern.".into());
    }
    if name.is_empty() {
        return Err("Bitte gib dem Konto einen Namen.".into());
    }
    if int(c, "SELECT COUNT(*) FROM accounts WHERE company_id=? AND no=?", params![co.id, no])? > 0 {
        return Err(format!("Das Konto {no} gibt es schon."));
    }
    let n = exec(c, "INSERT INTO accounts(company_id, no, name, kind, auto, usual, euer, bwa, custom) SELECT company_id, ?, ?, kind, '', usual, euer, bwa, 1 FROM accounts WHERE company_id=? AND no=?", params![no, name, co.id, like])?;
    if n == 0 {
        return Err("Bitte wähle ein ähnliches Konto als Vorbild. Es bestimmt, wo das neue Konto in den Auswertungen steht.".into());
    }
    audit(c, co.id, "angelegt", "konto", no.parse().unwrap_or(0), &format!("Konto {no} {name} angelegt"), json!({ "vorbild": like }))
}

// ---------- Journal ----------

pub fn journal(c: &Connection, co: &Company, p: &Value) -> Res<Value> {
    let q = format!("%{}%", s(p, "q").to_lowercase());
    Ok(json!(rows(
        c,
        "SELECT e.id, e.no, e.date, e.kind, e.text, e.reference, e.counter, e.document_id, e.tx_id, e.locked, e.storno_of, (SELECT id FROM entries x WHERE x.storno_of=e.id) reversed_by,
          (SELECT debit+credit FROM lines l WHERE l.entry_id=e.id AND l.role='counter') amount,
          (SELECT debit>0 FROM lines l WHERE l.entry_id=e.id AND l.role='counter') counter_debit,
          (SELECT group_concat(account, ', ') FROM lines l WHERE l.entry_id=e.id AND l.role='base') bases
         FROM entries e WHERE e.company_id=?1 AND e.date BETWEEN ?2 AND ?3 AND (?4='' OR e.kind=?4) AND (?5='%%' OR LOWER(e.text||' '||e.reference||' '||e.counter) LIKE ?5 OR EXISTS (SELECT 1 FROM lines l WHERE l.entry_id=e.id AND l.account LIKE ?5))
         ORDER BY e.date DESC, e.id DESC",
        params![co.id, s(p, "from"), s(p, "to"), s(p, "kind"), q],
    )?))
}

pub fn entry(c: &Connection, co: &Company, id: i64) -> Res<Value> {
    let mut v = row(c, "SELECT e.*, (SELECT id FROM entries x WHERE x.storno_of=e.id) reversed_by FROM entries e WHERE e.id=? AND e.company_id=?", params![id, co.id])?.ok_or("Buchung nicht gefunden.")?;
    let mut lines = vec![];
    for l in db::entry_lines(c, id)? {
        lines.push(json!({ "account": l.account, "name": db::account_name(c, co.id, &l.account)?, "debit": l.debit, "credit": l.credit, "tax": l.tax, "role": l.role }));
    }
    v["lines"] = json!(lines);
    Ok(v)
}

pub fn manual(c: &Connection, co: &Company, p: &Value) -> Res<i64> {
    let (soll, haben, code, date, label) = (s(p, "soll"), s(p, "haben"), s(p, "tax"), s(p, "date"), s(p, "text"));
    let amount = p["amount"].as_i64().unwrap_or(0);
    if amount <= 0 {
        return Err("Bitte einen Betrag größer als 0 eingeben.".into());
    }
    if label.is_empty() {
        return Err("Bitte einen Buchungstext eingeben, damit die Buchung später verständlich bleibt.".into());
    }
    for a in [&soll, &haben] {
        let key = text(c, "SELECT key FROM accounts WHERE company_id=? AND no=?", params![co.id, a])?;
        if int(c, "SELECT COUNT(*) FROM accounts WHERE company_id=? AND no=?", params![co.id, a])? == 0 {
            return Err("Bitte Soll- und Haben-Konto wählen.".into());
        }
        if key.starts_with("bank") && key != "bankgebuehren" {
            return Err("Bankkonten bebuchst du über den Kontoauszug. So bleibt der Saldo mit der Bank gleich.".into());
        }
    }
    let code = if code.is_empty() { "OHNE".to_string() } else { code };
    // Die Steuer hängt am Sachkonto, nicht an der Seite. Bei einer Erstattung steht der Erlös im Soll und die Steuer dreht sich mit.
    let of = |no: &str| -> Res<(String, String)> { Ok((text(c, "SELECT kind FROM accounts WHERE company_id=? AND no=?", params![co.id, no])?, text(c, "SELECT auto FROM accounts WHERE company_id=? AND no=?", params![co.id, no])?)) };
    let ((soll_kind, soll_auto), (haben_kind, haben_auto)) = (of(&soll)?, of(&haben)?);
    if !soll_auto.is_empty() && !haben_auto.is_empty() {
        return Err(format!("{soll} und {haben} rechnen die Steuer beide selbst aus. Buche in zwei Schritten über das Konto {} Geldtransit.", co.acc("transit")));
    }
    let on_haben = if !soll_auto.is_empty() || !haben_auto.is_empty() {
        !haben_auto.is_empty()
    } else {
        match tax::get(&code).map(|t| t.kind) {
            Some(tax::Kind::Output | tax::Kind::Exempt) => haben_kind == "ertrag" || soll_kind != "ertrag",
            Some(tax::Kind::Input | tax::Kind::Both | tax::Kind::Owed) => haben_kind == "aufwand" && soll_kind != "aufwand",
            _ => false,
        }
    };
    let (acc, counter, side) = if on_haben { (haben, soll, Side::Soll) } else { (soll, haben, Side::Haben) };
    let code = suggest::fix_tax(c, co.id, &acc, &code)?;
    let split = Split { tax: code, account: acc, gross: amount, text: String::new() };
    suggest::deny_deduction(c, co, std::slice::from_ref(&split))?;
    suggest::check(c, co, std::slice::from_ref(&split))?;
    let lines = posting::build(&co.chart, &Posting { counter: counter.clone(), counter_side: side, splits: vec![split] })?;
    let id = db::insert_entry(c, co, &NewEntry { date: &date, kind: "manuell", text: &label, reference: &s(p, "reference"), counter: &counter, ..Default::default() }, &lines)?;
    audit(c, co.id, "gebucht", "buchung", id, &format!("Buchung „{label}“ über {} € erfasst", money::fmt(amount)), Value::Null)?;
    Ok(id)
}

/// Storno über den passenden Weg, damit Beleg und Zahlung ihren Stand behalten.
pub fn storno(c: &Connection, co: &Company, id: i64, date: &str) -> Res<()> {
    let e = entry(c, co, id)?;
    match e["kind"].as_str().unwrap_or("") {
        "rechnung" => Err("Diese Buchung gehört zu einer eigenen Rechnung. Storniere sie unter Rechnungen.".into()),
        "beleg" => documents::storno_document(c, co, e["document_id"].as_i64().unwrap_or(0), date).map(|_| ()),
        // Übernommener offener Posten
        "eroeffnung" if e["document_id"].is_number() => documents::storno_document(c, co, e["document_id"].as_i64().unwrap_or(0), date).map(|_| ()),
        "zahlung" | "bank" if e["tx_id"].is_number() => matching::reset(c, co, &matching::load(c, co, e["tx_id"].as_i64().unwrap_or(0))?, date),
        "zahlung" => documents::unsettle(c, co, id, date),
        _ if e["locked"].as_i64() == Some(1) => documents::storno_entry(c, co, id, date).map(|_| ()),
        "manuell" | "afa" => {
            db::remove_draft_entry(c, id)?;
            audit(c, co.id, "entfernt", "buchung", id, &format!("Nicht festgeschriebene Buchung „{}“ entfernt", s(&e, "text")), e["lines"].clone())
        }
        _ => documents::storno_entry(c, co, id, date).map(|_| ()),
    }
}

pub fn lock_preview(c: &Connection, co: &Company, until: &str) -> Res<Value> {
    if !db::valid_date(until) {
        return Err("Bitte ein gültiges Datum wählen.".into());
    }
    Ok(json!({
        "entries": int(c, "SELECT COUNT(*) FROM entries WHERE company_id=? AND locked=0 AND date<=?", params![co.id, until])?,
        "documents": int(c, "SELECT COUNT(*) FROM documents WHERE company_id=? AND status='neu' AND doc_date<>'' AND doc_date<=?", params![co.id, until])?,
        "transactions": int(c, "SELECT COUNT(*) FROM transactions WHERE company_id=? AND status='offen' AND date<=?", params![co.id, until])?,
        "locked_until": co.locked_until,
    }))
}

/// Schreibt alles bis zum Datum fest und vergibt lückenlose Journalnummern.
pub fn lock(c: &Connection, co: &Company, until: &str) -> Res<i64> {
    if !db::valid_date(until) || until > db::today().as_str() && until > db::add_days(&db::today(), 31).as_str() {
        return Err("Bitte ein gültiges Datum wählen, höchstens einen Monat in der Zukunft.".into());
    }
    if until <= co.locked_until.as_str() {
        return Err(format!("Bis {} ist schon festgeschrieben.", de(&co.locked_until)));
    }
    let mut no = int(c, "SELECT MAX(no) FROM entries WHERE company_id=?", params![co.id])?;
    let mut n = 0;
    for e in rows(c, "SELECT id FROM entries WHERE company_id=? AND locked=0 AND date<=? ORDER BY date, id", params![co.id, until])? {
        no += 1;
        n += 1;
        exec(c, "UPDATE entries SET no=?, locked=1, locked_at=? WHERE id=?", params![no, db::now(), e["id"].as_i64()])?;
    }
    exec(c, "UPDATE companies SET locked_until=? WHERE id=?", params![until, co.id])?;
    audit(c, co.id, "festgeschrieben", "zeitraum", 0, &format!("{n} Buchungen bis {} festgeschrieben", de(until)), Value::Null)?;
    Ok(n)
}

// ---------- Anlagen ----------

/// Abschreibung eines Jahres, monatsgenau und ohne Rundungsrest am Ende.
pub fn depreciation(cost: Cents, months: i64, bought: &str, year: i64) -> Cents {
    let by: i64 = bought.get(..4).and_then(|y| y.parse().ok()).unwrap_or(0);
    let bm: i64 = bought.get(5..7).and_then(|m| m.parse().ok()).unwrap_or(1);
    let used = |end_year: i64| ((end_year - by) * 12 + 13 - bm).clamp(0, months);
    if months <= 0 {
        return 0;
    }
    money::share(cost, used(year), months) - money::share(cost, used(year - 1), months)
}

pub fn assets(c: &Connection, co: &Company, year: i64) -> Res<Value> {
    let mut out = vec![];
    for mut a in rows(c, "SELECT a.*, k.name account_name FROM assets a LEFT JOIN accounts k ON k.company_id=a.company_id AND k.no=a.account WHERE a.company_id=? ORDER BY a.date", params![co.id])? {
        let (cost, months, date) = (a["cost"].as_i64().unwrap_or(0), a["months"].as_i64().unwrap_or(0), s(&a, "date"));
        let from: i64 = date[..4].parse().unwrap_or(year);
        let until: Cents = (from..=year).map(|y| depreciation(cost, months, &date, y)).sum();
        a["year_amount"] = json!(depreciation(cost, months, &date, year));
        a["rest"] = json!(cost - if from <= year { until } else { 0 });
        a["booked"] = json!(afa_booked(c, co, a["id"].as_i64().unwrap_or(0), year)?);
        a["plan"] = json!((from..=from + months / 12 + 1).map(|y| json!({ "year": y, "amount": depreciation(cost, months, &date, y) })).filter(|x| x["amount"] != 0).collect::<Vec<_>>());
        out.push(a);
    }
    Ok(json!(out))
}

fn afa_booked(c: &Connection, co: &Company, asset: i64, year: i64) -> Res<bool> {
    Ok(int(c, "SELECT COUNT(*) FROM entries e WHERE company_id=? AND kind='afa' AND reference=? AND NOT EXISTS (SELECT 1 FROM entries x WHERE x.storno_of=e.id)", params![co.id, format!("AFA-{asset}-{year}")])? > 0)
}

/// Gibt es für die Anlage eine Abschreibung, die noch gilt?
pub fn depreciated(c: &Connection, co: &Company, asset: i64) -> Res<bool> {
    Ok(int(c, "SELECT COUNT(*) FROM entries e WHERE company_id=? AND kind='afa' AND reference LIKE ? AND NOT EXISTS (SELECT 1 FROM entries x WHERE x.storno_of=e.id)", params![co.id, format!("AFA-{asset}-%")])? > 0)
}

pub fn save_asset(c: &Connection, co: &Company, p: &Value) -> Res<()> {
    let id = p["id"].as_i64().ok_or("Anlage nicht gefunden.")?;
    let months = p["months"].as_i64().unwrap_or(0);
    if !(1..=600).contains(&months) || s(p, "name").is_empty() {
        return Err("Bitte Bezeichnung und Nutzungsdauer (1 bis 600 Monate) angeben.".into());
    }
    let old = int(c, "SELECT months FROM assets WHERE id=? AND company_id=?", params![id, co.id])?;
    if old != months && text(c, "SELECT account FROM assets WHERE id=? AND company_id=?", params![id, co.id])? == co.acc("gwg") {
        return Err("Geringwertige Wirtschaftsgüter werden im Jahr des Kaufs voll abgeschrieben. Für eine längere Dauer buche den Beleg auf ein anderes Anlagekonto.".into());
    }
    if old != months && depreciated(c, co, id)? {
        return Err("Für diese Anlage ist schon eine Abschreibung gebucht. Storniere sie zuerst, um die Nutzungsdauer zu ändern.".into());
    }
    exec(c, "UPDATE assets SET name=?, months=? WHERE id=? AND company_id=?", params![s(p, "name"), months, id, co.id])?;
    audit(c, co.id, "geändert", "anlage", id, &format!("Anlage „{}“ geändert, Nutzungsdauer {months} Monate", s(p, "name")), Value::Null)
}

pub fn book_depreciation(c: &Connection, co: &Company, year: i64) -> Res<i64> {
    let mut n = 0;
    for a in rows(c, "SELECT * FROM assets WHERE company_id=?", params![co.id])? {
        let id = a["id"].as_i64().unwrap_or(0);
        let v = depreciation(a["cost"].as_i64().unwrap_or(0), a["months"].as_i64().unwrap_or(0), &s(&a, "date"), year);
        if v == 0 || afa_booked(c, co, id, year)? {
            continue;
        }
        let key = match s(&a, "account") {
            x if x == co.acc("software_anlage") => "afa_immateriell",
            x if x == co.acc("gwg") => "gwg_sofort",
            _ => "afa",
        };
        let split = Split { account: co.acc(key), tax: "OHNE".into(), gross: v, text: String::new() };
        let lines = posting::build(&co.chart, &Posting { counter: s(&a, "account"), counter_side: Side::Haben, splits: vec![split] })?;
        db::insert_entry(c, co, &NewEntry { date: &format!("{year}-12-31"), kind: "afa", text: &format!("Abschreibung {year} {}", s(&a, "name")), reference: &format!("AFA-{id}-{year}"), counter: &s(&a, "account"), ..Default::default() }, &lines)?;
        n += 1;
    }
    if n == 0 {
        return Err(format!("Für {year} gibt es nichts mehr abzuschreiben."));
    }
    audit(c, co.id, "gebucht", "anlage", 0, &format!("Abschreibung {year} für {n} Anlagen gebucht"), Value::Null)?;
    Ok(n)
}

// ---------- Aufgaben und Übersicht ----------

pub fn tasks(c: &Connection, co: &Company) -> Res<Value> {
    let today = db::today();
    let docs = documents::list(c, co, &json!({ "status": "neu" }))?;
    let mut overdue = rows(
        c,
        "SELECT d.id, d.direction, d.partner, d.number, d.due_date, d.invoice_id, i.dunning_level, i.dunning_date, d.gross - COALESCE((SELECT SUM(amount) FROM allocations a WHERE a.document_id=d.id),0) open
         FROM documents d LEFT JOIN invoices i ON i.id=d.invoice_id WHERE d.company_id=? AND d.status='gebucht' AND d.due_date<>'' AND d.due_date<? ORDER BY d.due_date",
        params![co.id, today],
    )?;
    overdue.retain(|d| d["open"].as_i64().unwrap_or(0) != 0);
    for d in &mut overdue {
        d["days"] = json!(db::days_between(d["due_date"].as_str().unwrap_or(""), &today));
    }
    Ok(json!({ "documents": docs, "transactions": matching::open_cases(c, co)?, "overdue": overdue }))
}

fn count_tasks(c: &Connection, co: &Company) -> Res<(i64, i64)> {
    Ok((
        int(c, "SELECT COUNT(*) FROM documents WHERE company_id=? AND status='neu'", params![co.id])?,
        int(c, "SELECT COUNT(*) FROM transactions WHERE company_id=? AND status='offen'", params![co.id])?,
    ))
}

pub fn counts(c: &Connection, co: &Company) -> Res<Value> {
    let (d, t) = count_tasks(c, co)?;
    Ok(json!({ "documents": d, "transactions": t, "proposals": crate::vorschlag::open_count(c, co)?, "setup": setup(c, co)? }))
}

/// Was eine neue Firma schon erledigt hat. Führt durch die ersten Schritte.
fn setup(c: &Connection, co: &Company) -> Res<Value> {
    Ok(json!({
        "bank": !matching::bank_accounts(c, co)?.is_empty(), "tx": int(c, "SELECT COUNT(*) FROM transactions WHERE company_id=?", params![co.id])? > 0,
        "doc": int(c, "SELECT COUNT(*) FROM documents WHERE company_id=? AND status<>'verworfen'", params![co.id])? > 0,
        // Dieselben Angaben, die eine eigene Rechnung verlangt
        "address": int(c, "SELECT COUNT(*) FROM companies WHERE id=? AND street<>'' AND zip<>'' AND city<>'' AND (tax_no<>'' OR vat_id<>'')", params![co.id])? > 0,
        "booked": int(c, "SELECT COUNT(*) FROM documents WHERE company_id=? AND status IN ('gebucht','storniert')", params![co.id])? > 0,
    }))
}

pub fn dashboard(c: &Connection, co: &Company, month: &str) -> Res<Value> {
    if month.len() != 7 || !db::valid_date(&format!("{month}-01")) {
        return Err("Unbekannter Monat.".into());
    }
    let year = &month[..4];
    let end = |m: &str| {
        let y: i32 = m[..4].parse().unwrap_or(2026);
        let n: u32 = m[5..7].parse().unwrap_or(1);
        let next = if n == 12 { chrono::NaiveDate::from_ymd_opt(y + 1, 1, 1) } else { chrono::NaiveDate::from_ymd_opt(y, n + 1, 1) };
        next.map(|d| db::add_days(&d.format("%Y-%m-%d").to_string(), -1)).unwrap_or_default()
    };
    let mut months = vec![];
    for m in 1..=12 {
        let key = format!("{year}-{m:02}");
        let g = reports::bwa_groups(c, co, &format!("{key}-01"), &end(&key))?;
        let income: Cents = ["umsatz", "sonst_ertrag", "zinsertrag"].iter().filter_map(|k| g.get(*k)).sum();
        months.push(json!({ "month": key, "income": income, "expense": income - reports::result_of(&g), "result": reports::result_of(&g) }));
    }
    let to = end(month);
    let op = reports::open_items(c, co, &to)?;
    let eur = reports::euer(c, co, &format!("{year}-01-01"), &to)?;
    // Voranmeldung für den Monat oder das Quartal
    let quarter = text(c, "SELECT vat_period FROM companies WHERE id=?", params![co.id])? == "quartal";
    let m: u32 = month[5..7].parse().unwrap_or(1);
    let (vf, vt) = if quarter {
        let q = (m - 1) / 3 * 3 + 1;
        (format!("{year}-{q:02}-01"), end(&format!("{year}-{:02}", q + 2)))
    } else {
        (format!("{month}-01"), to.clone())
    };
    let vat = reports::ustva(c, co, &vf, &vt)?;
    let acc = rows(
        c,
        "SELECT a.no, a.name, SUM(l.debit-l.credit) v FROM lines l JOIN entries e ON e.id=l.entry_id JOIN accounts a ON a.company_id=e.company_id AND a.no=l.account
         WHERE e.company_id=? AND a.kind='aufwand' AND e.date BETWEEN ? AND ? GROUP BY a.no HAVING v>0 ORDER BY v DESC LIMIT 6",
        params![co.id, format!("{year}-01-01"), to],
    )?;
    let (d, t) = count_tasks(c, co)?;
    let safe = documents::list(c, co, &json!({ "status": "neu" }))?.as_array().map(|a| a.iter().filter(|d| d["safe"] == true).count()).unwrap_or(0);
    let banks = matching::bank_accounts(c, co)?;
    Ok(json!({
        "month": month, "months": months, "banks": banks, "open": op.meta, "cash_profit": eur.meta["profit"], "vat": { "due": vat.meta["due"], "deadline": vat.meta["deadline"], "needed": vat.meta["needed"], "from": vf, "to": vt },
        "top_costs": acc, "tasks": { "documents": d, "transactions": t, "safe": safe }, "locked_until": co.locked_until,
        "recent": rows(c, "SELECT at, action, object, object_id, summary FROM audit WHERE company_id=? ORDER BY id DESC LIMIT 6", params![co.id])?,
    }))
}

// ---------- Suche ----------

pub fn search(c: &Connection, co: &Company, q: &str) -> Res<Value> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return Ok(json!([]));
    }
    let like = format!("%{q}%");
    // "119,00" findet auch den Betrag
    let cents = money::parse(&q).map(i64::abs).unwrap_or(-1);
    let mut out = vec![];
    let mut push = |list: Vec<Value>, kind: &str| out.extend(list.into_iter().map(|mut v| { v["kind"] = json!(kind); v }));
    push(rows(c, "SELECT id, partner title, number||CASE WHEN doc_date<>'' THEN ' · '||substr(doc_date,9,2)||'.'||substr(doc_date,6,2)||'.'||substr(doc_date,1,4) ELSE '' END detail, gross amount, status FROM documents WHERE company_id=?1 AND status<>'verworfen' AND (LOWER(partner||' '||number||' '||note||' '||full_text) LIKE ?2 OR ABS(gross)=?3) ORDER BY LOWER(partner||' '||number) LIKE ?2 DESC, doc_date DESC LIMIT 8", params![co.id, like, cents])?, "beleg");
    push(rows(c, "SELECT id, CASE WHEN name='' THEN purpose ELSE name END title, purpose detail, amount, status FROM transactions WHERE company_id=?1 AND (LOWER(name||' '||purpose||' '||iban) LIKE ?2 OR ABS(amount)=?3) ORDER BY date DESC LIMIT 6", params![co.id, like, cents])?, "zahlung");
    push(rows(c, "SELECT id, name title, city detail FROM contacts WHERE company_id=?1 AND LOWER(name||' '||city||' '||email||' '||vat_id) LIKE ?2 ORDER BY name LIMIT 5", params![co.id, like])?, "kontakt");
    push(rows(c, "SELECT i.id, i.kind||' '||i.number title, k.name detail, i.gross amount, i.status FROM invoices i LEFT JOIN contacts k ON k.id=i.contact_id WHERE i.company_id=?1 AND (LOWER(i.number||' '||COALESCE(k.name,'')||' '||i.items_json) LIKE ?2 OR ABS(i.gross)=?3) ORDER BY i.date DESC LIMIT 5", params![co.id, like, cents])?, "rechnung");
    push(rows(c, "SELECT no id, no||' '||name title, '' detail FROM accounts WHERE company_id=?1 AND LOWER(no||' '||name) LIKE ?2 ORDER BY no LIMIT 6", params![co.id, like])?, "konto");
    push(rows(c, "SELECT id, text title, reference detail, date FROM entries WHERE company_id=?1 AND kind IN ('manuell','afa','bank') AND LOWER(text||' '||reference) LIKE ?2 ORDER BY date DESC LIMIT 5", params![co.id, like])?, "buchung");
    Ok(json!(out))
}

// ---------- Protokoll und Regeln ----------

pub fn audit_list(c: &Connection, co: &Company, p: &Value) -> Res<Value> {
    let q = format!("%{}%", s(p, "q").to_lowercase());
    let before = p["before"].as_i64().unwrap_or(i64::MAX);
    Ok(json!(rows(c, "SELECT id, at, action, object, object_id, summary, detail_json FROM audit WHERE company_id=?1 AND id<?2 AND (?3='' OR object=?3) AND (?4='%%' OR LOWER(summary||' '||action) LIKE ?4) ORDER BY id DESC LIMIT 100", params![co.id, before, s(p, "object"), q])?))
}

pub fn rules(c: &Connection, co: &Company) -> Res<Value> {
    let mut v = rows(c, "SELECT id, kind, label, template_json, hits, corrected_from, active, updated FROM rules WHERE company_id=? ORDER BY kind, label COLLATE NOCASE", params![co.id])?;
    for r in &mut v {
        let mut names = vec![];
        for t in r["template"].as_array().cloned().unwrap_or_default() {
            let no = t["account"].as_str().unwrap_or("").to_string();
            let tx = tax::get(t["tax"].as_str().unwrap_or("")).map(|t| t.short).unwrap_or("");
            names.push(json!({ "account": no, "name": db::account_name(c, co.id, &no)?, "tax": tx, "share": t["share"] }));
        }
        r["targets"] = json!(names);
    }
    Ok(json!(v))
}

pub fn toggle_rule(c: &Connection, co: &Company, id: i64, active: bool) -> Res<()> {
    exec(c, "UPDATE rules SET active=? WHERE id=? AND company_id=?", params![active, id, co.id])?;
    let label = text(c, "SELECT label FROM rules WHERE id=?", params![id])?;
    audit(c, co.id, "geändert", "regel", id, &format!("Gelernte Regel „{label}“ {}", if active { "eingeschaltet" } else { "ausgeschaltet" }), Value::Null)
}

pub fn static_lists() -> Value {
    json!({ "taxes": tax::TAX_CODES, "euer": chart::EUER, "checks": crate::pruefstand::list() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abschreibung_monatsgenau_und_vollstaendig() {
        // Kauf im Oktober: drei von 36 Monaten im ersten Jahr
        assert_eq!(depreciation(180000, 36, "2026-10-05", 2026), 15000);
        assert_eq!(depreciation(180000, 36, "2026-10-05", 2027), 60000);
        let sum: i64 = (2026..2032).map(|y| depreciation(149999, 36, "2026-10-05", y)).sum();
        assert_eq!(sum, 149999);
        assert_eq!(depreciation(180000, 36, "2026-10-05", 2025), 0);
    }
}
