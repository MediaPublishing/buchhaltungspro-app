//! Zahlungsabgleich: bewertet, welche offenen Belege zu einer Zahlung passen, und begründet es.
use crate::{
    chart,
    db::{self, audit, exec, int, norm, row, rows, Company, NewEntry, Res},
    documents,
    land::Land,
    money::{self, Cents},
    posting::{self, Posting, Side, Split},
    suggest,
};
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::{json, Value};

pub const AUTO: i64 = 70;
const GAP: i64 = 15;

#[derive(Debug, Clone)]
pub struct Tx {
    pub id: i64,
    pub date: String,
    pub amount: Cents,
    pub name: String,
    pub iban: String,
    pub purpose: String,
    pub status: String,
    pub bank_id: i64,
    /// Zahlungsreferenz aus dem Kontoauszug
    pub reference: String,
}

#[derive(Debug, Clone)]
pub struct Open {
    pub id: i64,
    pub outgoing: bool,
    pub contact_id: Option<i64>,
    pub partner: String,
    pub iban: String,
    pub number: String,
    pub date: String,
    pub open: Cents,
    pub gross: Cents,
    pub booked: bool,
    /// QR-Referenz oder Creditor Reference der Rechnung
    pub pay_ref: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Part {
    pub document_id: i64,
    /// Betrag, um den der offene Posten sinkt (mit Skonto)
    pub amount: Cents,
    pub skonto: Cents,
}

#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    pub parts: Vec<Part>,
    pub score: i64,
    pub reasons: Vec<String>,
    pub kind: String,
    /// Beleg liegt noch unbestätigt im Eingang
    pub pending: bool,
    pub title: String,
}

/// Sucht die Nummer im Text. Trennzeichen sind egal, aber "RE-1" steckt nicht in "RE-19".
fn number_in(purpose: &str, number: &str) -> bool {
    let n: Vec<char> = norm(number).chars().collect();
    if n.len() < 4 || n.iter().filter(|c| c.is_ascii_digit()).count() < 3 {
        return false;
    }
    let p: Vec<char> = purpose.to_lowercase().chars().collect();
    let digit = |i: usize| p.get(i).is_some_and(|c| c.is_ascii_digit());
    (0..p.len()).filter(|&i| p[i] == n[0] && !(digit(i) && i > 0 && digit(i - 1))).any(|start| {
        let (mut i, mut k) = (start, 0);
        while i < p.len() && k < n.len() {
            if p[i] == n[k] {
                k += 1;
            } else if p[i].is_alphanumeric() {
                return false;
            }
            i += 1;
        }
        k == n.len() && !(digit(i) && n[k - 1].is_ascii_digit())
    })
}

/// Findet eine Nummer im selben Muster, die eine andere Rechnung meint: "RE-2026-0002" statt "RE-2026-0001".
fn other_number(purpose: &str, number: &str) -> Option<String> {
    if !number.chars().any(char::is_alphabetic) || number.chars().filter(char::is_ascii_digit).count() < 3 || number_in(purpose, number) {
        return None;
    }
    let mut pat = String::from(r"(?i)(?:^|[^\p{L}\d])(");
    let mut last = ' ';
    for ch in number.chars() {
        let kind = if ch.is_ascii_digit() { '0' } else if ch.is_alphabetic() { 'a' } else { '-' };
        match kind {
            '0' if last != '0' => pat.push_str(r"[\s\-/._]*\d+"),
            'a' => pat.push_str(&regex::escape(&ch.to_string())),
            '-' if last != '-' => pat.push_str(r"[\s\-/._]*"),
            _ => {}
        }
        last = kind;
    }
    pat.push(')');
    Some(regex::Regex::new(&pat).ok()?.captures(purpose)?[1].to_string())
}

fn name_score(tx: &Tx, partner: &str) -> i64 {
    const NOISE: &[&str] = &["gmbh", "ag", "kg", "ug", "ohg", "gbr", "ltd", "inc", "und", "the", "co", "sarl"];
    // Banken schreiben Umlaute oft aus
    let flat = |s: &str| s.replace('ä', "ae").replace('ö', "oe").replace('ü', "ue").replace('ß', "ss");
    let hay = flat(&format!("{} {}", tx.name, tx.purpose).to_lowercase());
    let words: Vec<String> = partner
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3 && !NOISE.contains(w))
        .map(flat)
        .collect();
    if words.is_empty() {
        return 0;
    }
    let n = words.iter().filter(|w| hay.contains(w.as_str())).count() as i64;
    20 * n / words.len() as i64
}

/// Bewertet einen einzelnen offenen Posten gegen eine Zahlung.
fn score(land: Land, tx: &Tx, o: &Open) -> Option<Candidate> {
    let sign = if o.outgoing { 1 } else { -1 };
    let want = sign * o.open;
    if want == 0 || want.signum() != tx.amount.signum() {
        return None;
    }
    let mut s = 0;
    let mut reasons = vec![];
    let diff = want.abs() - tx.amount.abs();
    let mut part = Part { document_id: o.id, amount: o.open, skonto: 0 };
    let mut kind = "voll";
    // Die Referenz trägt eine Prüfziffer und gehört zu genau einer Rechnung. Sie schlägt jeden Text.
    let referenced = !o.pay_ref.is_empty() && o.pay_ref == tx.reference;
    let numbered = referenced || number_in(&tx.purpose, &o.number);
    let purpose = tx.purpose.to_lowercase();
    let named = purpose.contains("skonto");
    let partial = ["teilzahlung", "teilbetrag", "abschlag", "anzahlung", "einbehalt", "ratenzahlung"].iter().any(|w| purpose.contains(w));
    if diff == 0 {
        s += 50;
        reasons.push("Betrag stimmt genau".to_string());
    } else if diff > 0 && !partial && o.open == o.gross && diff * 1000 <= want.abs() * 35 && db::days_between(&o.date, &tx.date) <= 21 {
        // bis 3,5 % weniger und zeitnah bezahlt: Skonto
        // Ohne das Wort Skonto könnte es auch ein Einbehalt oder ein anderer Betrag sein
        s += if named { 32 } else { 12 };
        kind = "skonto";
        part.skonto = diff * o.open.signum();
        let pct = money::fmt(money::div_round(diff as i128 * 10000, want.abs() as i128));
        reasons.push(format!("{} weniger, das entspricht {} % Skonto", land.geld(diff), pct.trim_end_matches('0').trim_end_matches(',')));
    } else if diff > 0 && numbered {
        s += 15;
        kind = "teil";
        part.amount = sign * tx.amount;
        reasons.push(format!("Teilzahlung, danach bleiben {} offen", land.geld(diff)));
    } else if diff < 0 && numbered {
        s += 5;
        kind = "ueber";
        reasons.push(format!("{} mehr als offen", land.geld(-diff)));
    } else {
        return None;
    }
    if referenced {
        s += 80;
        reasons.push(format!("Zahlungsreferenz gehört zu Rechnung {}", o.number));
    } else if numbered {
        s += 40;
        reasons.push(format!("Rechnungsnummer {} steht im Verwendungszweck", o.number));
    }
    if !referenced && !o.pay_ref.is_empty() && !tx.reference.is_empty() {
        s -= 60;
        reasons.push("Die Zahlungsreferenz gehört zu einer anderen Rechnung".into());
    } else if let Some(n) = other_number(&tx.purpose, &o.number).filter(|_| !referenced) {
        s -= 60;
        reasons.push(format!("Im Verwendungszweck steht eine andere Nummer: {n}"));
    }
    if !o.iban.is_empty() && o.iban.replace(' ', "") == tx.iban.replace(' ', "") {
        s += 25;
        reasons.push("IBAN gehört zu diesem Kontakt".into());
    }
    let n = name_score(tx, &o.partner);
    if n > 0 {
        s += n;
        reasons.push(if n == 20 { "Name stimmt überein".into() } else { "Name stimmt teilweise überein".into() });
    }
    let days = db::days_between(&o.date, &tx.date);
    if (-3..=90).contains(&days) {
        s += 5;
    } else if days < -10 {
        s -= 25;
        reasons.push("Zahlung liegt vor dem Belegdatum".into());
    }
    if !o.booked {
        reasons.push("Beleg wartet noch im Eingang".into());
    }
    if kind == "skonto" && !named {
        // Skonto mindert die Steuer. Ohne ausdrücklichen Hinweis entscheidet das ein Mensch.
        s = s.min(AUTO - 1);
    }
    let title = if o.number.is_empty() { o.partner.clone() } else { format!("{} · {}", o.partner, o.number) };
    Some(Candidate { parts: vec![part], score: s, reasons, kind: kind.into(), pending: !o.booked, title })
}

/// Sammelzahlung: mehrere Posten desselben Kontakts ergeben zusammen den Betrag.
fn combos(tx: &Tx, open: &[Open]) -> Vec<Candidate> {
    let sign = |o: &Open| if o.outgoing { 1 } else { -1 };
    let mut contacts: Vec<i64> = open.iter().filter(|o| o.booked).filter_map(|o| o.contact_id).collect();
    contacts.sort();
    contacts.dedup();
    let mut out = vec![];
    for cid in contacts {
        let items: Vec<&Open> = open.iter().filter(|o| o.booked && o.contact_id == Some(cid)).take(12).collect();
        if items.len() < 2 {
            continue;
        }
        let same_iban = !items[0].iban.is_empty() && items[0].iban.replace(' ', "") == tx.iban.replace(' ', "");
        let known = name_score(tx, &items[0].partner) >= 10 || same_iban;
        for mask in 1u32..(1 << items.len()) {
            if !(2..=5).contains(&mask.count_ones()) {
                continue;
            }
            let sel: Vec<&Open> = items.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, o)| *o).collect();
            if sel.iter().map(|o| sign(o) * o.open).sum::<i64>() != tx.amount {
                continue;
            }
            let numbered = sel.iter().filter(|o| number_in(&tx.purpose, &o.number)).count();
            if !known && numbered == 0 {
                continue;
            }
            let mut reasons = vec![format!("{} Belege ergeben zusammen genau den Betrag", sel.len())];
            if numbered > 0 {
                reasons.push(format!("{numbered} von {} Rechnungsnummern stehen im Verwendungszweck", sel.len()));
            }
            if known {
                reasons.push("Name oder IBAN passt".into());
            }
            out.push(Candidate {
                parts: sel.iter().map(|o| Part { document_id: o.id, amount: o.open, skonto: 0 }).collect(),
                // Alle Nummern genannt und Summe genau: schlägt jeden Einzeltreffer
                score: if numbered == sel.len() { 125 } else if numbered > 0 { 72 } else { 60 },
                reasons,
                kind: "sammel".into(),
                pending: false,
                title: format!("{} · {} Belege", sel[0].partner, sel.len()),
            });
        }
    }
    out
}

pub fn candidates(tx: &Tx, open: &[Open]) -> Vec<Candidate> {
    kandidaten(Land::De, tx, open)
}
/// Das Land bestimmt nur, wie Beträge in den Begründungen stehen.
pub fn kandidaten(land: Land, tx: &Tx, open: &[Open]) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = open.iter().filter_map(|o| score(land, tx, o)).collect();
    out.extend(combos(tx, open));
    out.sort_by_key(|c| (-c.score, c.pending, c.parts[0].document_id));
    out
}

/// Eindeutiger Treffer: hohe Punktzahl und klarer Abstand zum nächsten.
pub fn best_auto(cands: &[Candidate]) -> Option<&Candidate> {
    let b = cands.first()?;
    let next = cands.get(1).map(|c| c.score).unwrap_or(0);
    (b.score >= AUTO && b.score - next >= GAP && !b.pending && matches!(b.kind.as_str(), "voll" | "skonto" | "sammel")).then_some(b)
}

pub fn open_items(c: &Connection, co: &Company) -> Res<Vec<Open>> {
    Ok(rows(
        c,
        "SELECT d.id, d.direction, d.contact_id, d.partner, COALESCE(NULLIF(k.iban,''), d.iban) iban, d.number, d.doc_date, d.gross, d.status, d.pay_ref,
            d.gross - COALESCE((SELECT SUM(amount) FROM allocations a WHERE a.document_id=d.id),0) open
        FROM documents d LEFT JOIN contacts k ON k.id=d.contact_id
        WHERE d.company_id=? AND (d.status='gebucht' OR (d.status='neu' AND d.paid_by='offen')) AND d.gross<>0 ORDER BY d.doc_date, d.id",
        params![co.id],
    )?
    .into_iter()
    .filter(|r| r["open"].as_i64() != Some(0))
    .map(|r| {
        let s = |k: &str| r[k].as_str().unwrap_or("").to_string();
        Open {
            id: r["id"].as_i64().unwrap_or(0),
            outgoing: r["direction"] == "ausgang",
            contact_id: r["contact_id"].as_i64(),
            partner: s("partner"),
            iban: s("iban"),
            number: s("number"),
            date: s("doc_date"),
            open: r["open"].as_i64().unwrap_or(0),
            gross: r["gross"].as_i64().unwrap_or(0),
            booked: r["status"] == "gebucht",
            pay_ref: s("pay_ref"),
        }
    })
    .collect())
}

fn to_tx(r: &Value) -> Tx {
    let s = |k: &str| r[k].as_str().unwrap_or("").to_string();
    let n = |k: &str| r[k].as_i64().unwrap_or(0);
    Tx { id: n("id"), date: s("date"), amount: n("amount"), name: s("name"), iban: s("iban"), purpose: s("purpose"), status: s("status"), bank_id: n("bank_id"), reference: s("reference") }
}

pub fn load(c: &Connection, co: &Company, id: i64) -> Res<Tx> {
    Ok(to_tx(&row(c, "SELECT * FROM transactions WHERE id=? AND company_id=?", params![id, co.id])?.ok_or("Zahlung nicht gefunden.")?))
}

fn bank_ledger(c: &Connection, bank: i64) -> Res<String> {
    db::text(c, "SELECT account FROM bank_accounts WHERE id=?", params![bank])
}

/// Ordnet alle eindeutigen Fälle zu. Liefert Paare aus Zahlung und Beleg.
pub fn auto_match(c: &Connection, co: &Company) -> Res<Vec<(i64, i64)>> {
    let mut done = vec![];
    let txs: Vec<Tx> = rows(c, "SELECT * FROM transactions WHERE company_id=? AND status='offen' ORDER BY date, id", params![co.id])?.iter().map(to_tx).collect();
    if txs.is_empty() {
        return Ok(done);
    }
    let mut open = open_items(c, co)?;
    for tx in txs {
        if !co.locked_until.is_empty() && tx.date <= co.locked_until {
            continue;
        }
        let cands = kandidaten(co.land, &tx, &open);
        let Some(best) = best_auto(&cands).cloned() else { continue };
        assign_parts(c, co, &tx, &best.parts, None, true, &best.reasons.join(" · "))?;
        done.extend(best.parts.iter().map(|p| (tx.id, p.document_id)));
        open = open_items(c, co)?;
    }
    Ok(done)
}

/// Zahlung auf einen oder mehrere Belege verteilen, ein Rest läuft auf ein Konto.
pub fn assign_parts(c: &Connection, co: &Company, tx: &Tx, parts: &[Part], rest: Option<Split>, auto: bool, reason: &str) -> Res<()> {
    if tx.status != "offen" {
        return Err("Diese Zahlung ist schon zugeordnet.".into());
    }
    if parts.is_empty() {
        return Err("Bitte wähle mindestens einen Beleg.".into());
    }
    let account = bank_ledger(c, tx.bank_id)?;
    let mut sum = 0;
    for p in parts {
        let d = documents::load(c, co, p.document_id)?;
        if d.status != "gebucht" {
            return Err(format!("Bestätige zuerst den Beleg {}.", documents::label(&d)));
        }
        sum += (p.amount - p.skonto) * if d.direction == "ausgang" { 1 } else { -1 };
        documents::settle(c, co, &d, &tx.date, p.amount, p.skonto, &account, Some(tx.id), reason)?;
    }
    let left = tx.amount - sum;
    match rest {
        Some(r) if left != 0 => {
            post_direct(c, co, tx, &account, left, &[Split { gross: left.abs(), ..r }], "Rest der Zahlung")?;
        }
        _ if left != 0 => return Err(format!("Es bleiben {} übrig. Wähle weitere Belege oder ein Konto für den Rest.", co.geld(left))),
        _ => {}
    }
    exec(c, "UPDATE transactions SET status='erledigt', auto=?, reason=? WHERE id=?", params![auto, reason, tx.id])?;
    Ok(())
}

fn post_direct(c: &Connection, co: &Company, tx: &Tx, bank: &str, amount: Cents, splits: &[Split], text: &str) -> Res<i64> {
    let mut splits = splits.to_vec();
    for s in &mut splits {
        s.tax = suggest::fix_tax(c, co, &s.account, &s.tax)?;
    }
    suggest::pruefe_datum(co, &splits, &tx.date)?;
    suggest::deny_deduction(c, co, &splits)?;
    suggest::check(c, co, &splits)?;
    let side = if amount < 0 { Side::Haben } else { Side::Soll };
    let lines = posting::build(&co.chart, &Posting { counter: bank.into(), counter_side: side, splits })?;
    db::insert_entry(c, co, &NewEntry { date: &tx.date, kind: "bank", text, counter: bank, tx_id: Some(tx.id), ..Default::default() }, &lines)
}

/// Zahlung ohne Beleg direkt auf ein Konto buchen.
pub fn book(c: &Connection, co: &Company, tx: &Tx, splits: &[Split], text: &str) -> Res<bool> {
    if tx.status != "offen" {
        return Err("Diese Zahlung ist schon zugeordnet.".into());
    }
    let sum: Cents = splits.iter().map(|s| s.gross).sum();
    if splits.is_empty() || sum != tx.amount.abs() {
        return Err(format!("Die Aufteilung ergibt {}, die Zahlung {}.", co.geld(sum), co.geld(tx.amount.abs())));
    }
    let bank = bank_ledger(c, tx.bank_id)?;
    let text = match (text.trim().is_empty(), tx.name.is_empty()) {
        (false, _) => text,
        (true, false) => &tx.name,
        (true, true) => &tx.purpose,
    };
    let suggested = suggest::suggest_bank(c, co, &tx.name, &tx.iban, &tx.purpose, tx.amount, &tx.date)?;
    post_direct(c, co, tx, &bank, tx.amount, splits, text)?;
    let before = suggested.as_ref().map(|s| s.positions.as_slice()).unwrap_or(&[]);
    let learned = suggest::learn_bank(c, co, &tx.name, &tx.purpose, tx.amount, splits, before)?;
    let name = db::account_name(c, co.id, &splits[0].account)?;
    exec(c, "UPDATE transactions SET status='erledigt', auto=0, reason=? WHERE id=?", params![format!("Gebucht auf {} {name}", splits[0].account), tx.id])?;
    audit(c, co.id, "gebucht", "zahlung", tx.id, &format!("Zahlung {} über {} auf {} {name} gebucht", text, co.geld(tx.amount), splits[0].account), json!(splits))?;
    Ok(learned)
}

/// Zuordnung vollständig lösen. Festgeschriebenes wird storniert.
pub fn reset(c: &Connection, co: &Company, tx: &Tx, date: &str) -> Res<()> {
    let active = rows(
        c,
        "SELECT e.id, e.kind, e.locked FROM entries e WHERE e.tx_id=? AND e.company_id=? AND e.storno_of IS NULL AND NOT EXISTS (SELECT 1 FROM entries s WHERE s.storno_of=e.id)",
        params![tx.id, co.id],
    )?;
    for en in active {
        let id = en["id"].as_i64().unwrap_or(0);
        if en["kind"] == "zahlung" {
            documents::unsettle(c, co, id, date)?;
        } else if en["locked"].as_i64() == Some(1) {
            documents::storno_entry(c, co, id, date)?;
        } else {
            db::remove_draft_entry(c, id)?;
        }
    }
    exec(c, "UPDATE transactions SET status='offen', auto=0, reason='' WHERE id=?", params![tx.id])?;
    audit(c, co.id, "gelöst", "zahlung", tx.id, &format!("Zuordnung der Zahlung {} über {} gelöst", tx.name, co.geld(tx.amount)), Value::Null)
}

/// Löst eine Zahlung vom Beleg. Eine Bankzahlung wird immer ganz gelöst, auch wenn sie mehrere Belege deckt.
pub fn release(c: &Connection, co: &Company, entry: i64, date: &str) -> Res<()> {
    match int(c, "SELECT COALESCE(tx_id, 0) FROM entries WHERE id=? AND company_id=?", params![entry, co.id])? {
        0 => documents::unsettle(c, co, entry, date),
        tx => reset(c, co, &load(c, co, tx)?, date),
    }
}

/// Löst alle Zahlungen eines Belegs, damit er storniert oder zurückgenommen werden kann.
pub fn release_all(c: &Connection, co: &Company, doc: i64, date: &str) -> Res<()> {
    loop {
        let next = int(
            c,
            "SELECT COALESCE(MIN(e.id), 0) FROM entries e WHERE e.document_id=? AND e.company_id=? AND e.kind='zahlung' AND NOT EXISTS (SELECT 1 FROM entries s WHERE s.storno_of=e.id)",
            params![doc, co.id],
        )?;
        if next == 0 {
            return Ok(());
        }
        release(c, co, next, date)?;
    }
}

/// Offene Zahlungen mit bestem Beleg- und Kontovorschlag.
pub fn open_cases(c: &Connection, co: &Company) -> Res<Vec<Value>> {
    let open = open_items(c, co)?;
    let mut out = vec![];
    for r in rows(c, "SELECT * FROM transactions WHERE company_id=? AND status='offen' ORDER BY date DESC, id DESC", params![co.id])? {
        let tx = to_tx(&r);
        let mut cands = kandidaten(co.land, &tx, &open);
        cands.truncate(5);
        let mut v = r.clone();
        v["account_suggestion"] = json!(suggest::suggest_bank(c, co, &tx.name, &tx.iban, &tx.purpose, tx.amount, &tx.date)?);
        v["candidates"] = json!(cands);
        out.push(v);
    }
    Ok(out)
}

pub fn list(c: &Connection, co: &Company, p: &Value) -> Res<Value> {
    let q = format!("%{}%", p["q"].as_str().unwrap_or("").to_lowercase());
    Ok(json!(rows(
        c,
        "SELECT t.id, t.bank_id, t.date, t.amount, t.name, t.iban, t.purpose, t.status, t.auto, t.reason, b.name bank,
            (SELECT group_concat(a.document_id) FROM allocations a WHERE a.tx_id=t.id AND a.amount<>0) docs
        FROM transactions t JOIN bank_accounts b ON b.id=t.bank_id WHERE t.company_id=?1 AND (?2=0 OR t.bank_id=?2)
          AND (?3='' OR (?3='offen' AND t.status='offen') OR (?3='ohne' AND NOT EXISTS (SELECT 1 FROM allocations a WHERE a.tx_id=t.id)))
          AND (?4='%%' OR LOWER(t.name||' '||t.purpose||' '||t.iban) LIKE ?4) ORDER BY t.date DESC, t.id DESC",
        params![co.id, p["bank_id"].as_i64().unwrap_or(0), p["filter"].as_str().unwrap_or(""), q],
    )?))
}

pub fn bank_accounts(c: &Connection, co: &Company) -> Res<Vec<Value>> {
    rows(
        c,
        "SELECT b.*, b.opening + COALESCE((SELECT SUM(amount) FROM transactions t WHERE t.bank_id=b.id),0) balance,
        (SELECT MAX(date) FROM transactions t WHERE t.bank_id=b.id) last_date, (SELECT COUNT(*) FROM transactions t WHERE t.bank_id=b.id AND t.status='offen') open
        FROM bank_accounts b WHERE b.company_id=? ORDER BY b.id",
        params![co.id],
    )
}

fn book_opening(c: &Connection, co: &Company, name: &str, account: &str, opening: Cents, date: &str) -> Res<()> {
    if opening == 0 {
        return Ok(());
    }
    let side = if opening > 0 { Side::Soll } else { Side::Haben };
    let split = Split { account: co.acc("vortrag"), tax: "OHNE".into(), gross: opening.abs(), text: String::new() };
    let lines = posting::build(&co.chart, &Posting { counter: account.into(), counter_side: side, splits: vec![split] })?;
    db::insert_entry(c, co, &NewEntry { date, kind: "eroeffnung", text: &format!("Anfangsbestand {name}"), counter: account, ..Default::default() }, &lines)?;
    Ok(())
}

/// Diese drei Bankkonten stehen in jedem Kontenrahmen.
pub const ERSTE_BANKEN: [&str; 3] = ["bank", "bank2", "bank3"];

/// Nummern für weitere Bankkonten im Kontenrahmen
fn weitere_nummern(land: Land, rahmen: &str) -> impl Iterator<Item = i64> {
    let (von, bis, schritt) = land.regeln().banken.iter().find(|b| b.0 == rahmen).map_or((1, 0, 1), |b| (b.1, b.2, b.3));
    (von..=bis).step_by(schritt as usize)
}

/// So viele Bankkonten haben im Kontenrahmen Platz.
pub fn platz(land: Land, rahmen: &str) -> usize {
    ERSTE_BANKEN.len() + weitere_nummern(land, rahmen).count()
}

/// Legt das Sachkonto für ein weiteres Bankkonto an und liefert seine Nummer. Vergebene Nummern bleiben, was sie sind.
pub fn weiteres_konto(c: &Connection, co: &Company) -> Res<String> {
    let mut fremd = 0;
    for no in weitere_nummern(co.land, &co.chart) {
        if let Some(a) = row(c, "SELECT key FROM accounts WHERE company_id=? AND no=?", params![co.id, no.to_string()])? {
            fremd += !chart::ist_bank(a["key"].as_str().unwrap_or("")) as i64;
            continue;
        }
        let mut n = ERSTE_BANKEN.len() + 1;
        while int(c, "SELECT COUNT(*) FROM accounts WHERE company_id=? AND key=?", params![co.id, format!("bank{n}")])? > 0 {
            n += 1;
        }
        exec(c, "INSERT INTO accounts(company_id, no, name, kind, key) VALUES(?,?,?,'aktiv',?)", params![co.id, no.to_string(), format!("Bank {n}"), format!("bank{n}")])?;
        return Ok(no.to_string());
    }
    let belegt = match fremd {
        0 => String::new(),
        1 => " Eine der Nummern dafür benutzt du schon für ein anderes Konto.".into(),
        n => format!(" {n} der Nummern dafür benutzt du schon für andere Konten."),
    };
    Err(format!("Mehr Bankkonten passen nicht in diese Firma. Im Kontenrahmen {} sind höchstens {} möglich.{belegt}", co.chart, platz(co.land, &co.chart)))
}

pub fn save_bank(c: &Connection, co: &Company, p: &Value) -> Res<i64> {
    let name = p["name"].as_str().unwrap_or("").trim();
    if name.is_empty() {
        return Err("Bitte gib dem Bankkonto einen Namen.".into());
    }
    let iban = p["iban"].as_str().unwrap_or("").replace(' ', "").to_uppercase();
    if !iban.is_empty() && !crate::extract::iban_ok(&iban) {
        return Err("Die IBAN stimmt nicht, die Prüfziffer passt nicht.".into());
    }
    if co.land.kann("qrrechnung") && crate::qrrechnung::ist_qr_iban(&iban) {
        return Err("Das ist eine QR-IBAN. Sie steht nur auf Rechnungen und gehört in die Einstellungen unter „Rechnungen“. Trage hier die normale IBAN des Kontos ein, sie steht auf dem Kontoauszug.".into());
    }
    if let Some(id) = p["id"].as_i64() {
        let old = row(c, "SELECT account, opening, opening_date FROM bank_accounts WHERE id=? AND company_id=?", params![id, co.id])?.ok_or("Bankkonto nicht gefunden.")?;
        exec(c, "UPDATE bank_accounts SET name=?, iban=? WHERE id=?", params![name, iban, id])?;
        let was = (old["opening"].as_i64().unwrap_or(0), old["opening_date"].as_str().unwrap_or("").to_string());
        let new = (p["opening"].as_i64().unwrap_or(was.0), p["opening_date"].as_str().filter(|d| db::valid_date(d)).map(String::from).unwrap_or_else(|| was.1.clone()));
        let mut detail = Value::Null;
        if new != was {
            let account = old["account"].as_str().unwrap_or("").to_string();
            for e in rows(c, "SELECT id, locked FROM entries WHERE company_id=? AND kind='eroeffnung' AND counter=?", params![co.id, account])? {
                if e["locked"].as_i64() == Some(1) {
                    return Err("Der Anfangsbestand ist festgeschrieben und lässt sich nicht mehr ändern.".into());
                }
                db::remove_draft_entry(c, e["id"].as_i64().unwrap_or(0))?;
            }
            exec(c, "UPDATE bank_accounts SET opening=?, opening_date=? WHERE id=?", params![new.0, new.1, id])?;
            book_opening(c, co, name, &account, new.0, &new.1)?;
            detail = json!({ "anfangsbestand": { "vorher": was.0, "nachher": new.0 }, "stand_vom": { "vorher": was.1, "nachher": new.1 } });
        }
        audit(c, co.id, "geändert", "bankkonto", id, &format!("Bankkonto „{name}“ geändert"), detail)?;
        return Ok(id);
    }
    let mut account = None;
    for k in ERSTE_BANKEN {
        let a = co.acc(k);
        if int(c, "SELECT COUNT(*) FROM bank_accounts WHERE company_id=? AND account=?", params![co.id, a])? == 0 {
            account = Some(a);
            break;
        }
    }
    let account = match account {
        Some(a) => a,
        None => weiteres_konto(c, co)?,
    };
    let opening = p["opening"].as_i64().unwrap_or(0);
    let date = p["opening_date"].as_str().filter(|d| db::valid_date(d)).map(String::from).unwrap_or_else(|| format!("{}-01-01", &db::today()[..4]));
    exec(
        c,
        "INSERT INTO bank_accounts(company_id, name, iban, account, opening, opening_date, created) VALUES(?,?,?,?,?,?,?)",
        params![co.id, name, iban, account, opening, date, db::now()],
    )?;
    let id = c.last_insert_rowid();
    book_opening(c, co, name, &account, opening, &date)?;
    audit(c, co.id, "angelegt", "bankkonto", id, &format!("Bankkonto „{name}“ angelegt"), json!({ "anfangsbestand": opening }))?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tx(amount: Cents, name: &str, purpose: &str) -> Tx {
        Tx { id: 1, date: "2026-11-20".into(), amount, name: name.into(), iban: String::new(), purpose: purpose.into(), status: "offen".into(), bank_id: 1, reference: String::new() }
    }
    fn open(id: i64, outgoing: bool, partner: &str, number: &str, open: Cents) -> Open {
        Open {
            id, outgoing, contact_id: Some(if partner.starts_with('B') { 7 } else { 8 }), partner: partner.into(), iban: String::new(),
            number: number.into(), date: "2026-11-10".into(), open, gross: open, booked: true, pay_ref: String::new(),
        }
    }

    /// Die Referenz entscheidet auch dann, wenn Name und Text nichts hergeben. Betrag und Referenz müssen beide passen.
    #[test]
    fn zahlungsreferenz_ordnet_sicher_zu() {
        let r = |n: &str| crate::qrrechnung::qrr(n).unwrap();
        let o = [Open { pay_ref: r("20260001"), ..open(1, true, "Bäckerei", "RE-2026-0001", 5000) }, Open { pay_ref: r("20260002"), ..open(2, true, "Bäckerei", "RE-2026-0002", 5000) }];
        let zahlung = |betrag, referenz: String| Tx { reference: referenz, ..tx(betrag, "Unbekannte Person", "") };
        let c = kandidaten(Land::Ch, &zahlung(5000, r("20260002")), &o);
        let b = best_auto(&c).unwrap();
        assert_eq!(b.parts[0].document_id, 2);
        assert!(b.reasons.iter().any(|t| t.contains("Zahlungsreferenz") && t.contains("RE-2026-0002")));
        // Falscher Betrag: Vorschlag ja, aber der Mensch entscheidet
        for betrag in [4000, 6000] {
            let c = kandidaten(Land::Ch, &zahlung(betrag, r("20260002")), &o);
            assert_eq!(c[0].parts[0].document_id, 2);
            assert!(best_auto(&c).is_none(), "{betrag}");
        }
        // Eine fremde Referenz ordnet nichts zu, auch wenn der Betrag passt
        assert!(best_auto(&kandidaten(Land::Ch, &zahlung(5000, r("999")), &o[..1])).is_none());
        // Dieselbe Referenz an zwei Rechnungen ist nicht eindeutig
        let doppelt = [o[0].clone(), Open { pay_ref: r("20260001"), ..o[1].clone() }];
        assert!(best_auto(&kandidaten(Land::Ch, &zahlung(5000, r("20260001")), &doppelt)).is_none());
    }

    #[test]
    fn betrag_und_nummer_ordnen_automatisch_zu() {
        let o = [open(1, true, "Bäckerei Sonnenkorn", "RE-2026-101", 119000), open(2, true, "Kaltenbach AG", "RE-2026-102", 119000)];
        let c = candidates(&tx(119000, "BAECKEREI SONNENKORN", "RE 2026 101 vom 10.11."), &o);
        let b = best_auto(&c).unwrap();
        assert_eq!(b.parts[0].document_id, 1);
        assert!(b.reasons.iter().any(|r| r.contains("RE-2026-101")));
    }

    #[test]
    fn nummern_im_verwendungszweck() {
        for (p, hit) in [("RE-2026-0001", true), ("Rg re 2026/0001 vom 2.11.", true), ("RE-2026-00 01", true), ("RE-2026-00019", false), ("RE-2026-0001 2 % Skonto", true), ("RE-2026-0002", false)] {
            assert_eq!(number_in(p, "RE-2026-0001"), hit, "{p}");
        }
        assert!(!number_in("Kunde 12345678", "2345"));
        assert_eq!(other_number("Zahlung RE-2026-0002 danke", "RE-2026-0001").as_deref(), Some("RE-2026-0002"));
        assert_eq!(other_number("Zahlung RE 2026 0001", "RE-2026-0001"), None);
        assert_eq!(other_number("Danke für November 2026", "RE-2026-0001"), None);
        assert_eq!(other_number("Miete 11/2026", "4711"), None, "reine Zahlen sagen zu wenig");
    }

    #[test]
    fn gleicher_betrag_ohne_hinweis_bleibt_offen() {
        let o = [open(1, true, "Bäckerei", "A-1", 5000), open(2, true, "Kaltenbach", "A-2", 5000)];
        let c = candidates(&tx(5000, "", "Danke"), &o);
        assert_eq!(c.len(), 2);
        assert!(best_auto(&c).is_none());
    }

    #[test]
    fn falsche_richtung_passt_nie() {
        assert!(candidates(&tx(5000, "Bäckerei", "A-1000"), &[open(1, false, "Bäckerei", "A-1000", 5000)]).is_empty());
        assert_eq!(candidates(&tx(-5000, "Bäckerei", "A-1000"), &[open(1, false, "Bäckerei", "A-1000", 5000)]).len(), 1);
        // Gutschrift eines Lieferanten kommt als Eingang
        assert_eq!(candidates(&tx(5000, "Bäckerei", "A-1000"), &[open(1, false, "Bäckerei", "A-1000", -5000)]).len(), 1);
    }

    #[test]
    fn skonto_teilzahlung_und_sammelzahlung() {
        let o = [open(1, true, "Bäckerei Sonnenkorn", "RE-2026-101", 100000), open(2, true, "Bäckerei Sonnenkorn", "RE-2026-103", 25000)];
        let c = candidates(&tx(98000, "Bäckerei Sonnenkorn", "RE-2026-101 abzgl. Skonto"), &o);
        let b = best_auto(&c).unwrap();
        assert_eq!((b.kind.as_str(), b.parts[0].amount, b.parts[0].skonto), ("skonto", 100000, 2000));
        assert!(b.reasons[0].contains("2 % Skonto"), "{:?}", b.reasons);
        let c = candidates(&tx(40000, "Bäckerei Sonnenkorn", "RE-2026-101 Abschlag"), &o);
        assert_eq!((c[0].kind.as_str(), c[0].parts[0].amount), ("teil", 40000));
        assert!(best_auto(&c).is_none(), "Teilzahlungen bestätigt ein Mensch");
        let c = candidates(&tx(125000, "Bäckerei Sonnenkorn", "RE-2026-101 und RE-2026-103"), &o);
        assert_eq!(best_auto(&c).unwrap().parts.len(), 2);
    }
}
