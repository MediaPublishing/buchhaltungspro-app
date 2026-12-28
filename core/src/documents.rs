//! Belege: Import, Prüfung, Bestätigung, Zahlung und Storno.
use crate::{
    db::{self, audit, e, exec, int, row, rows, text, Company, NewEntry, Res},
    einvoice::EInvoice,
    extract::{self, Analysis, Context, Extracted, KnownContact, TaxPart},
    matching,
    money::{self, Cents, Satz},
    posting::{self, Posting, Side, Split},
    qrrechnung,
    suggest::{self, Suggestion}, tax,
};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub fn context(c: &Connection, co: &Company) -> Res<Context> {
    let mut ctx = Context { land: co.land, own_name: co.name.clone(), own_vat: co.vat_id.clone(), own_ibans: vec![co.iban.replace(' ', "")], ..Default::default() };
    ctx.own_ibans.extend(rows(c, "SELECT iban FROM bank_accounts WHERE company_id=?", params![co.id])?.iter().filter_map(|r| r["iban"].as_str().map(|i| i.replace(' ', ""))));
    let mut st = c.prepare_cached("SELECT id, name, vat_id, iban FROM contacts WHERE company_id=?").map_err(e)?;
    let it = st.query_map([co.id], |r| Ok(KnownContact { id: r.get(0)?, name: r.get(1)?, vat_id: r.get(2)?, iban: r.get(3)? })).map_err(e)?;
    ctx.contacts = it.collect::<Result<_, _>>().map_err(e)?;
    let mut st = c.prepare_cached("SELECT alias, contact_id FROM aliases WHERE company_id=?").map_err(e)?;
    let it = st.query_map([co.id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).map_err(e)?;
    ctx.aliases = it.collect::<Result<_, _>>().map_err(e)?;
    Ok(ctx)
}

pub fn store_file(c: &Connection, co: &Company, name: &str, mime: &str, bytes: &[u8], an: &Analysis) -> Res<i64> {
    exec(c, "INSERT INTO files(company_id, sha256, name, mime, bytes, page_count, created) VALUES(?,?,?,?,?,?,?)", params![co.id, sha(bytes), name, mime, bytes, an.page_count as i64, db::now()])?;
    let id = c.last_insert_rowid();
    for (i, p) in an.pages.iter().enumerate() {
        exec(c, "INSERT INTO pages(file_id, page, mime, width, height, bytes) VALUES(?,?,?,?,?,?)", params![id, i as i64, p.mime, p.width, p.height, p.bytes])?;
    }
    Ok(id)
}

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Dieselbe Datei liegt schon als Beleg vor, gelesen oder nicht. Verworfene zählen nicht.
pub fn known(c: &Connection, co: &Company, name: &str, bytes: &[u8]) -> Res<Option<Value>> {
    let d = row(c, "SELECT d.id FROM documents d JOIN files f ON f.id=d.file_id WHERE d.company_id=? AND f.sha256=? AND d.status<>'verworfen'", params![co.id, sha(bytes)])?;
    Ok(d.map(|d| json!({ "id": d["id"], "duplicate": true, "name": name })))
}

/// Werte eines Belegs und alles, was die Oberfläche dazu zeigt. Eine E-Rechnung geht vor der Texterkennung.
fn read(ctx: &Context, mime: &str, an: &Analysis, e_invoice: Option<&EInvoice>) -> (Extracted, Value) {
    let mut seen = extract::extract(&an.lines, ctx);
    let mut problems = vec![];
    // Der Code einer QR-Rechnung geht vor dem Text. Die Referenz darin ist mit einer Prüfziffer gesichert.
    let qr = if e_invoice.is_none() { qrrechnung::finden(&an.codes) } else { None };
    if let Some(Ok(q)) = &qr {
        problems.extend(q.uebernehmen(ctx, &mut seen));
    }
    let x = match e_invoice {
        None => seen,
        Some(e) => {
            problems = e.probleme(ctx.land);
            // Zeigt das Bild etwas anderes als die Daten, soll ein Mensch hinsehen
            let shown = seen.fields.get("gross").filter(|f| f.confidence >= 94).and_then(|f| f.value.parse::<Cents>().ok());
            if let Some(g) = shown.filter(|g| mime != "application/xml" && g.abs() != e.gross.abs() && g.abs() != e.due.abs()) {
                problems.push(format!("Im PDF steht {}, in den Daten der E-Rechnung {}. Es gelten die Daten, frag im Zweifel beim Lieferanten nach.", e.geld(g), e.geld(e.gross)));
            }
            e.extracted(ctx, Some(seen))
        }
    };
    let mut meta = json!({ "fields": x.fields, "taxes": x.taxes, "reverse_charge": x.reverse_charge, "exempt": x.exempt });
    match qr {
        Some(Ok(q)) => meta["qr"] = json!({ "daten": q, "problems": problems }),
        Some(Err(m)) => meta["qr"] = json!({ "problems": [m] }),
        None => {}
    }
    if let Some(e) = e_invoice {
        meta["einvoice"] = json!({ "format": e.format_name(), "syntax": e.syntax, "profile": e.profile, "problems": problems, "lines": e.lines, "buyer": e.buyer.name });
    }
    if !an.unread.is_empty() {
        let next = if an.lines.is_empty() { "Das Original ist gespeichert. Lies den Beleg noch einmal oder trage die Felder selbst ein." } else { "Ein Teil der Seiten fehlt. Vergleiche die Felder mit dem Original oder lies den Beleg noch einmal." };
        meta["unread"] = json!(format!("{} {next}", an.unread));
    }
    (x, meta)
}

fn method(an: &Analysis) -> &str {
    match (an.unread.is_empty(), an.lines.is_empty()) {
        (true, _) => &an.method,
        (false, true) => "nicht gelesen",
        (false, false) => "teilweise gelesen",
    }
}

/// Lässt der Beleg das Land offen, gilt das Land, das bei früheren Belegen desselben Kontakts feststand.
fn land_vom_kontakt(c: &Connection, co: &Company, contact: Option<i64>, origin: &str) -> Res<String> {
    if origin != "?" || contact.is_none() {
        return Ok(origin.into());
    }
    let known = text(c, "SELECT origin FROM documents WHERE company_id=? AND contact_id=? AND status='gebucht' AND origin NOT IN ('','?') ORDER BY id DESC LIMIT 1", params![co.id, contact])?;
    Ok(if known.is_empty() { "?".into() } else { known })
}

pub fn import(c: &Connection, co: &Company, name: &str, mime: &str, bytes: &[u8], an: &Analysis, direction: Option<&str>) -> Res<Value> {
    import_with(c, co, name, mime, bytes, an, None, direction)
}

/// Nimmt einen Beleg auf. Liegt eine E-Rechnung vor, gelten ihre Daten statt der Texterkennung.
#[allow(clippy::too_many_arguments)]
pub fn import_with(c: &Connection, co: &Company, name: &str, mime: &str, bytes: &[u8], an: &Analysis, e_invoice: Option<&EInvoice>, direction: Option<&str>) -> Res<Value> {
    if let Some(d) = known(c, co, name, bytes)? {
        return Ok(d);
    }
    let (x, meta) = read(&context(c, co)?, mime, an, e_invoice);
    let direction = direction.map(str::to_string).unwrap_or_else(|| if x.outgoing { "ausgang".into() } else { "eingang".into() });
    let file = store_file(c, co, name, mime, bytes, an)?;
    let origin = if direction == "eingang" { land_vom_kontakt(c, co, x.contact_id, &x.herkunft)? } else { String::new() };
    let tag = tag_von(x.get("service_date"), x.get("doc_date"));
    let sg = suggest::suggest(c, co, &suggest::Input { direction: &direction, contact_id: x.contact_id, partner: x.get("partner"), text: &x.text, gross: x.gross(), taxes: &x.taxes, reverse_charge: &x.reverse_charge, tag, herkunft: &origin })?;
    let tax_amount: Cents = x.get("tax_amount").parse().unwrap_or(0);
    exec(c, "INSERT INTO documents(company_id, file_id, direction, contact_id, partner, number, doc_date, service_date, due_date, gross, tax_amount, tax_rate, iban, vat_id, paid_by, read_method, raw_partner, full_text, fields_json, suggestion_json, positions_json, created, currency, original_gross, origin, pay_ref)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
        params![co.id, file, direction, x.contact_id, x.get("partner"), x.get("number"), x.get("doc_date"), x.get("service_date"), x.get("due_date"), x.gross(), tax_amount, x.get("tax_rate"),
            x.get("iban"), x.get("vat_id"), if x.paid_cash { "kasse" } else { "offen" }, method(an), x.raw_partner, x.text, meta.to_string(), json!(sg).to_string(), json!(sg.positions).to_string(), db::now(), x.waehrung, x.original, origin, referenz(&meta)])?;
    let id = c.last_insert_rowid();
    let how = if an.unread.is_empty() { format!("gelesen per {}", an.method) } else { method(an).into() };
    audit(c, co.id, "hochgeladen", "beleg", id, &format!("Beleg „{name}“ hochgeladen, {how}"), json!({ "partner": x.get("partner"), "gross": x.gross() }))?;
    Ok(json!({ "id": id, "duplicate": false, "name": name, "unread": !an.unread.is_empty() }))
}

/// Zahlungsreferenz aus dem Code einer QR-Rechnung
fn referenz(meta: &Value) -> &str {
    meta["qr"]["daten"]["referenz"].as_str().unwrap_or("")
}

/// Maßgeblich für den Steuersatz ist das Leistungsdatum, sonst das Belegdatum.
fn tag_von<'a>(service: &'a str, doc: &'a str) -> &'a str {
    if service.is_empty() { doc } else { service }
}

/// Das Original eines Belegs, den die Texterkennung nicht lesen konnte
pub fn unread_file(c: &Connection, co: &Company, id: i64) -> Res<(String, Vec<u8>)> {
    let d = row(c, "SELECT status, fields_json, file_id FROM documents WHERE id=? AND company_id=?", params![id, co.id])?.ok_or("Beleg nicht gefunden.")?;
    if d["status"] != "neu" || !d["fields"]["unread"].is_string() {
        return Err("Dieser Beleg ist schon gelesen oder gebucht.".into());
    }
    c.query_row("SELECT mime, bytes FROM files WHERE id=? AND company_id=?", params![d["file_id"].as_i64(), co.id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)
}

/// Trägt ein, was ein neuer Leseversuch gebracht hat. Was jemand inzwischen von Hand eingetragen hat, bleibt stehen.
pub fn reread(c: &Connection, co: &Company, id: i64, mime: &str, an: &Analysis, e_invoice: Option<&EInvoice>) -> Res<Value> {
    // In der Zwischenzeit gebucht oder verworfen? Dann bleibt alles, wie es ist.
    unread_file(c, co, id)?;
    if !an.unread.is_empty() {
        return get(c, co, id);
    }
    let old = row(c, "SELECT direction, partner, number, doc_date, service_date, due_date, gross, tax_amount, tax_rate, paid_by, touched, fields_json, origin, currency FROM documents WHERE id=?", params![id])?.unwrap_or_default();
    let (x, meta) = read(&context(c, co)?, mime, an, e_invoice);
    if old["currency"] == "" {
        exec(c, "UPDATE documents SET currency=?, original_gross=? WHERE id=?", params![x.waehrung, x.original, id])?;
    }
    if old["origin"] == "" && old["direction"] == "eingang" && !x.outgoing {
        exec(c, "UPDATE documents SET origin=? WHERE id=?", params![land_vom_kontakt(c, co, x.contact_id, &x.herkunft)?, id])?;
    }
    let before = |k: &str| old["fields"]["fields"][k]["value"].as_str().unwrap_or("").to_string();
    let mut by_hand = old["touched"] == 1 || old["direction"] != "eingang" || old["paid_by"] != "offen";
    for k in ["partner", "number", "doc_date", "service_date", "due_date", "tax_rate"] {
        if old[k].as_str().unwrap_or("") != before(k) {
            by_hand = true;
            continue;
        }
        exec(c, &format!("UPDATE documents SET {k}=? WHERE id=?"), params![x.get(k), id])?;
        if k == "partner" {
            exec(c, "UPDATE documents SET contact_id=? WHERE id=?", params![x.contact_id, id])?;
        }
    }
    for k in ["gross", "tax_amount"] {
        let cents = |s: &str| s.parse::<Cents>().unwrap_or(0);
        if old[k].as_i64().unwrap_or(0) != cents(&before(k)) {
            by_hand = true;
            continue;
        }
        exec(c, &format!("UPDATE documents SET {k}=? WHERE id=?"), params![cents(x.get(k)), id])?;
    }
    if !by_hand {
        exec(c, "UPDATE documents SET direction=?, paid_by=? WHERE id=?", params![if x.outgoing { "ausgang" } else { "eingang" }, if x.paid_cash { "kasse" } else { "offen" }, id])?;
    }
    exec(c, "UPDATE documents SET iban=?, vat_id=?, raw_partner=?, full_text=?, read_method=?, fields_json=?, pay_ref=? WHERE id=?", params![x.get("iban"), x.get("vat_id"), x.raw_partner, x.text, an.method, meta.to_string(), referenz(&meta), id])?;
    if !resuggest(c, co, id)? {
        follow_gross(c, co, id)?;
    }
    audit(c, co.id, "gelesen", "beleg", id, &format!("Beleg {} noch einmal gelesen per {}", label(&load(c, co, id)?), an.method), Value::Null)?;
    get(c, co, id)
}

/// Von Hand kontiert: bei nur einer Zeile den Betrag mitziehen
fn follow_gross(c: &Connection, co: &Company, id: i64) -> Res<()> {
    let mut now = load(c, co, id)?;
    if now.positions.len() == 1 {
        now.positions[0].gross = now.gross;
        exec(c, "UPDATE documents SET positions_json=? WHERE id=?", params![json!(now.positions).to_string(), id])?;
    }
    Ok(())
}

pub struct Doc {
    pub id: i64,
    pub direction: String,
    pub status: String,
    pub contact_id: Option<i64>,
    pub partner: String,
    pub number: String,
    pub doc_date: String,
    pub due_date: String,
    pub gross: Cents,
    pub paid_by: String,
    pub iban: String,
    pub vat_id: String,
    pub raw_partner: String,
    pub positions: Vec<Split>,
    pub suggestion: Suggestion,
    pub entry_id: Option<i64>,
    pub invoice_id: Option<i64>,
    pub service_date: String,
    pub tax_rate: String,
    /// Fremde Währung und Betrag darin. `amount_ok` heißt: Den Betrag in der eigenen Währung hat jemand eingetragen.
    pub currency: String,
    pub original_gross: Cents,
    pub amount_ok: bool,
    pub origin: String,
}

impl Doc {
    pub fn tag(&self) -> &str {
        tag_von(&self.service_date, &self.doc_date)
    }
    /// Weist der Beleg Steuer aus?
    fn mit_steuer(&self) -> bool {
        self.tax_rate.split('+').any(|r| !matches!(r, "" | "0"))
    }
    /// Originalbetrag und der Kurs, der sich aus dem eingetragenen Betrag ergibt
    fn kurs(&self, co: &Company) -> String {
        if self.original_gross == 0 || self.gross == 0 {
            return String::new();
        }
        let k = money::div_round(self.gross as i128 * 10_000, self.original_gross as i128);
        let r = co.regeln();
        format!("1 {} = {}{}{:04} {}", self.currency, k / 10_000, r.komma, k % 10_000, r.waehrung)
    }
}

pub fn load(c: &Connection, co: &Company, id: i64) -> Res<Doc> {
    c.query_row("SELECT id, direction, status, contact_id, partner, number, doc_date, due_date, gross, paid_by, iban, vat_id, raw_partner, positions_json, suggestion_json, entry_id, invoice_id, service_date, tax_rate, currency, original_gross, amount_ok, origin FROM documents WHERE id=? AND company_id=?", [id, co.id], |r| {
        Ok(Doc {
            id: r.get(0)?, direction: r.get(1)?, status: r.get(2)?, contact_id: r.get(3)?, partner: r.get(4)?, number: r.get(5)?, doc_date: r.get(6)?, due_date: r.get(7)?, gross: r.get(8)?, paid_by: r.get(9)?,
            iban: r.get(10)?, vat_id: r.get(11)?, raw_partner: r.get(12)?, positions: serde_json::from_str(&r.get::<_, String>(13)?).unwrap_or_default(), suggestion: serde_json::from_str(&r.get::<_, String>(14)?).unwrap_or_default(),
            entry_id: r.get(15)?, invoice_id: r.get(16)?, service_date: r.get(17)?, tax_rate: r.get(18)?, currency: r.get(19)?, original_gross: r.get(20)?, amount_ok: r.get(21)?, origin: r.get(22)?,
        })
    }).map_err(|_| "Beleg nicht gefunden.".to_string())
}

pub fn open_amount(c: &Connection, d: &Doc) -> Res<Cents> {
    if d.status != "gebucht" {
        return Ok(0);
    }
    Ok(d.gross - int(c, "SELECT SUM(amount) FROM allocations WHERE document_id=?", params![d.id])?)
}

fn doc_posting(c: &Connection, co: &Company, d: &Doc, personal: &str) -> Res<Posting> {
    let mut splits = d.positions.clone();
    for s in &mut splits {
        s.tax = suggest::fix_tax(c, co, &s.account, &s.tax)?;
    }
    suggest::check(c, co, &splits)?;
    if !d.doc_date.is_empty() && d.invoice_id.is_none() {
        suggest::pruefe_datum(co, &splits, d.tag())?;
    }
    Ok(Posting { counter: personal.into(), counter_side: if d.direction == "eingang" { Side::Haben } else { Side::Soll }, splits })
}

pub fn get(c: &Connection, co: &Company, id: i64) -> Res<Value> {
    let d = load(c, co, id)?;
    let mut v = row(c, "SELECT d.id, d.direction, d.status, d.contact_id, d.partner, d.number, d.doc_date, d.service_date, d.due_date, d.gross, d.tax_amount, d.tax_rate, d.iban, d.vat_id, d.paid_by, d.note, d.read_method, d.fields_json, d.suggestion_json, d.positions_json, d.entry_id, d.invoice_id, d.file_id, d.created, d.booked_at, d.currency, d.original_gross, d.amount_ok, d.origin, d.pay_ref,
        f.name file_name, f.mime file_mime, f.page_count FROM documents d LEFT JOIN files f ON f.id=d.file_id WHERE d.id=?", params![id])?.unwrap();
    v["pages"] = json!(rows(c, "SELECT page, width, height FROM pages WHERE file_id=? ORDER BY page", params![v["file_id"].as_i64()])?);
    v["open"] = json!(open_amount(c, &d)?);
    v["kurs"] = json!(d.kurs(co));
    // Nach dem Land fragt die Oberfläche nur, wo es etwas ändert
    v["fremde_steuer"] = json!(d.direction == "eingang" && suggest::fremde_steuer(co, &d.origin, d.mit_steuer()));
    v["payments"] = json!(rows(c, "SELECT a.id, a.date, a.amount, a.tx_id, a.entry_id, e.locked, e.counter, e.kind, t.name, t.purpose, t.reason FROM allocations a JOIN entries e ON e.id=a.entry_id LEFT JOIN transactions t ON t.id=a.tx_id WHERE a.document_id=? ORDER BY a.date, a.id", params![id])?);
    v["entry_locked"] = json!(int(c, "SELECT locked FROM entries WHERE id=?", params![d.entry_id])?);
    // Buchungssatz zur Kontrolle
    let personal = match d.contact_id {
        Some(cid) => text(c, if d.direction == "eingang" { "SELECT creditor_no FROM contacts WHERE id=?" } else { "SELECT debtor_no FROM contacts WHERE id=?" }, params![cid])?,
        None => String::new(),
    };
    let personal = if personal.is_empty() { if d.direction == "eingang" { "Kreditor".into() } else { "Debitor".to_string() } } else { personal };
    match doc_posting(c, co, &d, &personal).and_then(|p| posting::build(&co.chart, &p)) {
        Ok(l) => {
            let mut lines = vec![];
            for x in &l {
                let name = if x.role == "counter" { d.partner.clone() } else { db::account_name(c, co.id, &x.account)? };
                lines.push(json!({ "account": x.account, "name": name, "debit": x.debit, "credit": x.credit, "role": x.role }));
            }
            let tax: Cents = l.iter().filter(|x| x.role == "tax_in" || (x.role == "tax_out" && d.direction == "ausgang")).map(|x| x.debit - x.credit).sum::<i64>().abs();
            v["calc_tax"] = json!(tax);
            v["lines"] = json!(lines);
        }
        Err(m) => v["lines_error"] = json!(m),
    }
    v["warnings"] = json!(warnings(c, co, &d, &v)?);
    v["history"] = json!(rows(c, "SELECT at, action, summary FROM audit WHERE company_id=? AND object='beleg' AND object_id=? ORDER BY id DESC LIMIT 30", params![co.id, id])?);
    Ok(v)
}

/// Was der Mensch klären muss, bevor sich der Beleg buchen lässt: Betrag in der eigenen Währung und Herkunft der Steuer.
fn offene_fragen(co: &Company, d: &Doc) -> Vec<String> {
    let mut w = vec![];
    if !d.currency.is_empty() && !d.amount_ok {
        let original = if d.currency == "?" { format!("{} in einer anderen Währung", co.land.zahl(d.original_gross)) } else { format!("{} {}", d.currency, co.land.zahl(d.original_gross)) };
        w.push(format!("Der Beleg lautet auf {original}. Trage den Betrag in {} ein, zum Beispiel wie ihn deine Bank abgebucht hat. Einen Kurs schlägt die App nicht vor.", co.regeln().waehrung));
    }
    if d.direction == "eingang" && suggest::fremde_steuer(co, &d.origin, d.mit_steuer()) {
        let vst = d.positions.iter().any(|p| tax::get(&p.tax).is_some_and(|t| matches!(t.kind, tax::Kind::Input | tax::Kind::Zoll)));
        if d.origin == "?" || vst {
            w.push(suggest::fremder_hinweis(co, &d.origin) + if vst && d.origin != "?" { " Wähle den Schlüssel „Keine Steuer“." } else { "" });
        }
    }
    w
}

fn warnings(c: &Connection, co: &Company, d: &Doc, v: &Value) -> Res<Vec<String>> {
    if d.status != "neu" {
        return Ok(vec![]);
    }
    let mut w = offene_fragen(co, d);
    let fremd = d.direction == "eingang" && suggest::fremde_steuer(co, &d.origin, d.mit_steuer());
    if d.partner.trim().is_empty() {
        w.push(if d.direction == "eingang" { "Lieferant fehlt." } else { "Kunde fehlt." }.to_string());
    }
    if d.doc_date.is_empty() {
        w.push("Datum fehlt.".into());
    } else if !co.locked_until.is_empty() && d.doc_date <= co.locked_until {
        w.push(format!("Der Zeitraum bis {} ist festgeschrieben. Mit diesem Belegdatum lässt sich nicht mehr buchen.", db::de(&co.locked_until)));
    } else if d.doc_date > db::add_days(&db::today(), 31) {
        w.push("Das Datum liegt mehr als einen Monat in der Zukunft.".into());
    }
    if d.gross == 0 && d.currency.is_empty() {
        w.push("Betrag fehlt.".into());
    }
    let small = co.regeln().grenzen.kleinbetrag;
    if d.number.is_empty() && d.gross.abs() > small && !co.no_deduction() && !fremd {
        w.push(format!("Ohne Rechnungsnummer ist der Vorsteuerabzug über {} gefährdet.", co.land.rund(small)));
    }
    let sum: Cents = d.positions.iter().map(|p| p.gross).sum();
    if d.gross != 0 && sum != d.gross {
        w.push(format!("Die Aufteilung ergibt {}, der Beleg {}.", co.geld(sum), co.geld(d.gross)));
    }
    let printed = v["tax_amount"].as_i64().unwrap_or(0);
    let calc = v["calc_tax"].as_i64().unwrap_or(0);
    let any = |k: &[tax::Kind]| d.positions.iter().any(|p| tax::get(&p.tax).is_some_and(|t| k.contains(&t.kind)));
    // Bei PKW in Österreich bleibt die Vorsteuer im Normalfall außen vor, das ist kein Widerspruch
    let left_out = !co.regeln().ohne_vorsteuer.0.is_empty() && calc == 0 && {
        let mut all = !d.positions.is_empty();
        for p in &d.positions {
            all &= co.regeln().ohne_vorsteuer.0.contains(&text(c, "SELECT key FROM accounts WHERE company_id=? AND no=?", params![co.id, p.account])?.as_str());
        }
        all
    };
    if !any(&[tax::Kind::Both, tax::Kind::Owed]) && !co.no_deduction() && !fremd && !left_out && d.currency.is_empty() && (printed.abs() - calc).abs() > 2 && sum == d.gross {
        w.push(format!("Der Beleg weist {} Steuer aus, die Buchung rechnet mit {}.", co.geld(printed), co.geld(calc)));
    }
    let abroad = d.direction == "eingang" && !matches!(d.origin.as_str(), "" | "?") && d.origin != co.land.id();
    if abroad && !d.mit_steuer() && co.status() != "keine" && !co.regeln().auslandshinweis.is_empty() && !any(&[tax::Kind::Both, tax::Kind::Owed]) {
        w.push(co.regeln().auslandshinweis.into());
    }
    if co.no_deduction() {
        let foreign = d.direction == "eingang" && matches!(v["tax_rate"].as_str(), Some("" | "0")) && v["fields"]["reverse_charge"].as_str().is_some_and(|r| !r.is_empty());
        if any(&[tax::Kind::Both]) {
            w.push(format!("{} Wähle für diese Auslandsleistung den Schlüssel mit dem Zusatz „ohne Abzug“, damit nur die geschuldete Steuer gebucht wird.", co.status_text()));
        } else if co.status() == "saldo" && any(&[tax::Kind::Output]) {
            w.push("Mit Saldosteuersatz steht die MWST nicht in der Buchung. Wähle den Schlüssel „Umsatz zum Saldosteuersatz“.".into());
        } else if any(&[tax::Kind::Input, tax::Kind::Zoll]) || (co.no_output() && any(&[tax::Kind::Output])) {
            w.push(format!("{} Wähle ein Konto ohne festen Steuersatz und „Keine Steuer“.", if co.small_business { "Als Kleinunternehmer buchst du ohne Vorsteuer und Umsatzsteuer." } else { co.status_text() }));
        } else if foreign && co.status() != "keine" && !any(&[tax::Kind::Owed]) {
            w.push(if co.land.kann("datev") {
                "Bei dieser Auslandsleistung schuldest du die Umsatzsteuer nach § 13b UStG, auch ohne Vorsteuerabzug. Wähle „§ 13b … ohne Abzug“, damit die App sie bucht.".into()
            } else {
                format!("Bei dieser Auslandsleistung schuldest du die Steuer selbst ({}), auch ohne Vorsteuerabzug. Wähle den Schlüssel mit dem Zusatz „ohne Abzug“, damit die App sie bucht.", co.regeln().worte.empfaengersteuer)
            });
        }
        if co.exempt() && d.direction == "ausgang" && (printed != 0 || any(&[tax::Kind::Output])) {
            w.push("Deine Firma ist als steuerbefreit eingetragen, diese Rechnung weist aber Umsatzsteuer aus. Ausgewiesene Steuer schuldest du dem Finanzamt, prüfe die Rechnung.".into());
        }
    }
    w.extend(["einvoice", "qr"].iter().flat_map(|k| v["fields"][*k]["problems"].as_array().into_iter().flatten()).filter_map(|p| p.as_str().map(String::from)));
    let (count, read) = (v["page_count"].as_i64().unwrap_or(0), v["pages"].as_array().map_or(0, |p| p.len() as i64));
    if read > 0 && count > read {
        w.push(format!("Gelesen sind nur die ersten {read} von {count} Seiten. Vergleiche den Betrag mit dem Original."));
    }
    if d.gross < 0 && d.direction == "eingang" {
        w.push("Als Gutschrift gelesen: Der Betrag steht mit Minus und senkt deine Kosten. Falls das nicht stimmt, trage ihn ohne Minus ein.".into());
    }
    if !d.number.is_empty() {
        let n = int(c, "SELECT COUNT(*) FROM documents WHERE company_id=? AND direction=? AND (contact_id=? OR partner=? COLLATE NOCASE) AND number=? AND id<>? AND status IN ('neu','gebucht')", params![co.id, d.direction, d.contact_id, d.partner, d.number, d.id])?;
        if n > 0 {
            w.push("Diese Rechnungsnummer gibt es bei diesem Kontakt schon. Vielleicht ist der Beleg doppelt.".into());
        }
    }
    Ok(w)
}

/// Schlägt die Kontierung neu vor, solange niemand sie von Hand geändert hat.
pub fn resuggest(c: &Connection, co: &Company, id: i64) -> Res<bool> {
    let d = load(c, co, id)?;
    let v = row(c, "SELECT fields_json, full_text, touched, tax_rate FROM documents WHERE id=?", params![id])?.unwrap();
    if d.status != "neu" || v["touched"].as_i64() == Some(1) {
        return Ok(false);
    }
    let mut taxes: Vec<TaxPart> = serde_json::from_value(v["fields"]["taxes"].clone()).unwrap_or_default();
    let wanted = v["tax_rate"].as_str().unwrap_or("");
    // Steuerzeilen in fremder Währung im selben Verhältnis auf den eingetragenen Betrag umrechnen
    let printed: Cents = taxes.iter().map(|t| t.gross).sum();
    if !d.currency.is_empty() && printed != 0 && d.gross != 0 {
        let mut rest = d.gross;
        let n = taxes.len();
        for (i, t) in taxes.iter_mut().enumerate() {
            t.gross = if i + 1 == n { rest } else { money::share(d.gross, t.gross, printed) };
            t.tax = money::tax_from_gross(t.gross, t.rate);
            rest -= t.gross;
        }
    }
    let mut rates: Vec<Satz> = taxes.iter().map(|t| t.rate).collect();
    rates.sort_by(|a, b| b.cmp(a));
    let label = rates.iter().map(|r| r.text()).collect::<Vec<_>>().join("+");
    if label != wanted || taxes.iter().map(|t| t.gross).sum::<i64>() != d.gross {
        let rate = wanted.split('+').next().and_then(Satz::lesen).unwrap_or_default();
        taxes = vec![TaxPart { rate, gross: d.gross, tax: money::tax_from_gross(d.gross, rate) }];
    }
    let rc = if wanted == "0" || wanted.is_empty() { v["fields"]["reverse_charge"].as_str().unwrap_or("") } else { "" };
    let sg = suggest::suggest(c, co, &suggest::Input { direction: &d.direction, contact_id: d.contact_id, partner: &d.partner, text: v["full_text"].as_str().unwrap_or(""), gross: d.gross, taxes: &taxes, reverse_charge: rc, tag: d.tag(), herkunft: &d.origin })?;
    let changed = sg.positions != d.positions;
    exec(c, "UPDATE documents SET suggestion_json=?, positions_json=? WHERE id=?", params![json!(sg).to_string(), json!(sg.positions).to_string(), id])?;
    Ok(changed)
}

const EDITABLE: &[(&str, &str)] = &[
    ("partner", "Name"), ("number", "Rechnungsnummer"), ("doc_date", "Datum"), ("service_date", "Leistungsdatum"), ("due_date", "Fälligkeit"), ("gross", "Betrag"),
    ("tax_amount", "Steuerbetrag"), ("tax_rate", "Steuersatz"), ("direction", "Richtung"), ("paid_by", "Zahlungsart"), ("note", "Notiz"),
    ("origin", "Land des Lieferanten"), ("currency", "Währung"), ("pay_ref", "Zahlungsreferenz"),
];
/// Währungen, die sich am Beleg wählen lassen. Leer steht für die eigene.
pub const WAEHRUNGEN: &[&str] = &["EUR", "CHF", "USD", "GBP", "SEK", "NOK", "DKK", "PLN", "CZK", "HUF", "JPY"];

pub fn update(c: &Connection, co: &Company, id: i64, patch: &Value) -> Res<Value> {
    let d = load(c, co, id)?;
    // Notiz und Zahlungsreferenz stehen nicht in der Buchung und bleiben auch danach änderbar
    let only_note = patch.as_object().is_some_and(|m| m.keys().all(|k| k == "note" || k == "pay_ref"));
    if d.status != "neu" && !only_note {
        return Err("Dieser Beleg ist schon gebucht. Nimm die Buchung zurück oder storniere sie, um etwas zu ändern.".into());
    }
    let before = row(c, "SELECT partner, number, doc_date, service_date, due_date, gross, tax_amount, tax_rate, direction, paid_by, note, positions_json, origin, currency, pay_ref FROM documents WHERE id=?", params![id])?.unwrap();
    let mut patch = patch.clone();
    if let Some(r) = patch["pay_ref"].as_str().map(|r| r.split_whitespace().collect::<String>().to_uppercase()) {
        co.land.braucht("qrrechnung")?;
        if !r.is_empty() && !qrrechnung::referenz_ok(&r) {
            return Err("Zahlungsreferenz: Die Prüfziffer stimmt nicht. Übernimm die 27 Ziffern der QR-Referenz oder die Referenz mit RF am Anfang genau so, wie sie auf der Rechnung steht.".into());
        }
        patch["pay_ref"] = json!(r);
    }
    if patch["currency"] == co.regeln().waehrung {
        patch["currency"] = json!("");
    }
    let patch = &patch;
    let mut changes = vec![];
    for (k, label) in EDITABLE {
        let Some(v) = patch.get(*k) else { continue };
        if *v == before[*k] {
            continue;
        }
        match *k {
            "doc_date" | "service_date" | "due_date" => {
                let s = v.as_str().unwrap_or("");
                if !s.is_empty() && !db::valid_date(s) {
                    return Err(format!("{label}: bitte ein gültiges Datum eingeben."));
                }
            }
            "gross" | "tax_amount" if v.as_i64().is_none() => return Err(format!("{label}: bitte einen Betrag eingeben.")),
            "direction" if !matches!(v.as_str(), Some("eingang" | "ausgang")) => return Err("Unbekannte Richtung.".into()),
            "paid_by" if !matches!(v.as_str(), Some("offen" | "kasse" | "privat")) => return Err("Unbekannte Zahlungsart.".into()),
            "tax_rate" if !v.as_str().is_some_and(|s| s.is_empty() || s.split('+').all(|r| Satz::lesen(r).is_some())) => return Err("Steuersatz: bitte eine Zahl wie 19 oder 8.1 eingeben.".into()),
            "origin" if !v.as_str().is_some_and(|s| s.is_empty() || s.len() == 2 && s.bytes().all(|b| b.is_ascii_uppercase())) => return Err("Bitte ein Land wählen.".into()),
            "currency" if !v.as_str().is_some_and(|s| s.is_empty() || WAEHRUNGEN.contains(&s)) => return Err("Diese Währung kennt die App nicht.".into()),
            _ => {}
        }
        let sql = format!("UPDATE documents SET {k}=? WHERE id=?");
        match v.as_i64() {
            Some(n) => exec(c, &sql, params![n, id])?,
            None => exec(c, &sql, params![v.as_str().unwrap_or(""), id])?,
        };
        changes.push(json!({ "field": label, "from": before[*k], "to": v }));
    }
    if let Some(to) = patch["currency"].as_str().filter(|x| before["currency"] != *x) {
        // Der gelesene Betrag gehört zur Währung des Belegs und zieht mit ihr um
        if to.is_empty() {
            exec(c, "UPDATE documents SET gross=CASE WHEN gross=0 THEN original_gross ELSE gross END, original_gross=0, amount_ok=0 WHERE id=?", params![id])?;
        } else if before["currency"] == "" {
            exec(c, "UPDATE documents SET original_gross=gross, gross=0, tax_amount=0, amount_ok=0 WHERE id=?", params![id])?;
        }
    }
    if patch["gross"].as_i64().is_some_and(|g| g != 0) {
        exec(c, "UPDATE documents SET amount_ok=1 WHERE id=? AND currency<>''", params![id])?;
    }
    if patch.get("partner").is_some() {
        // Name einem vorhandenen Kontakt zuordnen
        let name = patch["partner"].as_str().unwrap_or("");
        let cid = int(c, "SELECT id FROM contacts WHERE company_id=? AND name=? COLLATE NOCASE", params![co.id, name.trim()])?;
        exec(c, "UPDATE documents SET contact_id=? WHERE id=?", params![if cid > 0 { Some(cid) } else { None }, id])?;
    }
    if patch["reset_positions"].as_bool() == Some(true) {
        exec(c, "UPDATE documents SET touched=0 WHERE id=?", params![id])?;
    }
    if let Some(p) = patch.get("positions") {
        let mut pos: Vec<Split> = serde_json::from_value(p.clone()).map_err(|_| "Die Aufteilung ist unvollständig.".to_string())?;
        for s in &mut pos {
            co.land.schluessel(&s.tax)?;
            s.tax = suggest::fix_tax(c, co, &s.account, &s.tax)?;
        }
        if pos != d.positions {
            exec(c, "UPDATE documents SET positions_json=?, touched=1 WHERE id=?", params![json!(pos).to_string(), id])?;
            changes.push(json!({ "field": "Kontierung", "from": d.positions, "to": pos }));
        }
    } else if only_note {
    } else if !resuggest(c, co, id)? && (patch.get("gross").is_some() || patch.get("currency").is_some()) {
        follow_gross(c, co, id)?;
    }
    if !changes.is_empty() {
        let names: Vec<&str> = changes.iter().filter_map(|x| x["field"].as_str()).collect();
        audit(c, co.id, "geändert", "beleg", id, &format!("Beleg {} geändert: {}", label(&load(c, co, id)?), names.join(", ")), json!(changes))?;
    }
    get(c, co, id)
}

pub fn label(d: &Doc) -> String {
    let mut s = if d.partner.is_empty() { format!("#{}", d.id) } else { d.partner.clone() };
    if !d.number.is_empty() {
        s.push_str(&format!(" {}", d.number));
    }
    s
}

fn ensure_contact(c: &Connection, co: &Company, d: &Doc) -> Res<i64> {
    let id = match d.contact_id {
        Some(id) => id,
        None => {
            let name = d.partner.trim();
            let mut id = int(c, "SELECT id FROM contacts WHERE company_id=? AND name=? COLLATE NOCASE", params![co.id, name])?;
            if id == 0 {
                let country = if matches!(d.origin.as_str(), "" | "?" | "EU") { co.land.id() } else { &d.origin };
                exec(c, "INSERT INTO contacts(company_id, name, is_supplier, is_customer, created, country) VALUES(?,?,?,?,?,?)", params![co.id, name, d.direction == "eingang", d.direction == "ausgang", db::now(), country])?;
                id = c.last_insert_rowid();
                audit(c, co.id, "angelegt", "kontakt", id, &format!("Kontakt „{name}“ aus Beleg angelegt"), Value::Null)?;
            }
            exec(c, "UPDATE documents SET contact_id=? WHERE id=?", params![id, d.id])?;
            id
        }
    };
    // Kennungen und Schreibweise merken, damit der nächste Beleg sofort erkannt wird
    let vat_id = crate::land::uid::ordnen(&d.vat_id).unwrap_or_default();
    exec(c, "UPDATE contacts SET vat_id=CASE WHEN vat_id='' THEN ? ELSE vat_id END, iban=CASE WHEN iban='' THEN ? ELSE iban END WHERE id=?", params![vat_id, d.iban, id])?;
    // Der Code einer QR-Rechnung nennt die Anschrift des Empfängers. Eine Zahlungsdatei braucht sie später.
    let meta = row(c, "SELECT fields_json FROM documents WHERE id=?", params![d.id])?.unwrap_or_default();
    if let Some(a) = serde_json::from_value::<qrrechnung::QrRechnung>(meta["fields"]["qr"]["daten"].clone()).ok().map(|q| q.empfaenger).filter(|a| d.direction == "eingang" && !a.ort.is_empty()) {
        exec(c, "UPDATE contacts SET street=?, zip=?, city=?, country=? WHERE id=? AND street='' AND city=''", params![format!("{} {}", a.strasse, a.nr).trim(), a.plz, a.ort, a.land, id])?;
    }
    let alias = db::norm(&d.raw_partner);
    if alias.len() > 3 && alias != db::norm(&d.partner) {
        exec(c, "INSERT INTO aliases(company_id, alias, contact_id) VALUES(?,?,?) ON CONFLICT DO UPDATE SET contact_id=excluded.contact_id", params![co.id, alias, id])?;
    }
    Ok(id)
}

pub fn confirm(c: &Connection, co: &Company, id: i64) -> Res<Value> {
    let d = load(c, co, id)?;
    if d.status != "neu" {
        return Err("Dieser Beleg ist schon gebucht.".into());
    }
    if d.partner.trim().is_empty() {
        return Err(if d.direction == "eingang" { "Bitte trage den Lieferanten ein." } else { "Bitte trage den Kunden ein." }.into());
    }
    if let Some(m) = offene_fragen(co, &d).into_iter().next() {
        return Err(m);
    }
    if d.gross == 0 {
        return Err("Bitte trage den Betrag ein.".into());
    }
    let sum: Cents = d.positions.iter().map(|p| p.gross).sum();
    if sum != d.gross {
        return Err(format!("Die Aufteilung ergibt {}, der Beleg {}. Beides muss gleich sein.", co.geld(sum), co.geld(d.gross)));
    }
    let contact = ensure_contact(c, co, &d)?;
    let personal = db::personal_account(c, co, contact, &d.direction)?;
    let post = doc_posting(c, co, &d, &personal)?;
    let lines = posting::build(&co.chart, &post)?;
    let entry = db::insert_entry(c, co, &NewEntry { date: &d.doc_date, kind: "beleg", text: &d.partner, reference: &d.number, counter: &personal, document_id: Some(id), contact_id: Some(contact), open_item: true, ..Default::default() }, &lines)?;
    exec(c, "UPDATE documents SET status='gebucht', entry_id=?, booked_at=? WHERE id=?", params![entry, db::now(), id])?;
    let learned = suggest::learn_document(c, co, &d.direction, contact, &d.partner, &post.splits, &d.suggestion.positions)?;
    let first = &post.splits[0];
    let original = if d.currency.is_empty() { String::new() } else { format!(", im Original {} {}", d.currency, co.land.zahl(d.original_gross)) };
    audit(c, co.id, "gebucht", "beleg", id, &format!("Beleg {} über {}{original} auf {} gebucht", label(&d), co.geld(d.gross), first.account), json!({ "aufteilung": post.splits, "korrigiert": learned }))?;

    // Anlagegut gleich ins Verzeichnis übernehmen
    for s in &post.splits {
        let key = text(c, "SELECT key FROM accounts WHERE company_id=? AND no=?", params![co.id, s.account])?;
        let months = co.regeln().anlagen.iter().find(|a| a.0 == key).map(|a| a.1);
        if let (Some(months), true) = (months, d.direction == "eingang" && s.gross > 0) {
            let rate = tax::get(&s.tax).filter(|t| t.kind == tax::Kind::Input).map(|t| t.rate).unwrap_or_default();
            exec(c, "INSERT INTO assets(company_id, name, account, date, cost, months, document_id, created) VALUES(?,?,?,?,?,?,?,?)",
                params![co.id, format!("{} {}", d.partner, d.number).trim(), s.account, d.doc_date, s.gross - money::tax_from_gross(s.gross, rate), months, id, db::now()])?;
        }
    }
    let d = load(c, co, id)?;
    match d.paid_by.as_str() {
        "kasse" => { settle(c, co, &d, &d.doc_date, d.gross, 0, &co.acc("kasse"), None, "Bar aus der Kasse bezahlt")?; }
        "privat" => { settle(c, co, &d, &d.doc_date, d.gross, 0, &co.acc("privateinlage"), None, "Privat ausgelegt")?; }
        _ => {}
    }
    // Offene Belege desselben Kontakts profitieren sofort. Einen von Hand geänderten Namen überschreibt das nicht.
    let mut updated = 0;
    let mut others = vec![];
    for o in rows(c, "SELECT id FROM documents WHERE company_id=? AND status='neu' AND direction=? AND (contact_id=? OR partner=? COLLATE NOCASE OR (raw_partner<>'' AND raw_partner=? AND partner=json_extract(fields_json,'$.fields.partner.value')))", params![co.id, d.direction, contact, d.partner, d.raw_partner])? {
        let oid = o["id"].as_i64().unwrap();
        exec(c, "UPDATE documents SET contact_id=?, partner=? WHERE id=?", params![contact, d.partner, oid])?;
        if resuggest(c, co, oid)? {
            updated += 1;
            others.push(oid);
        }
    }
    let matched = matching::auto_match(c, co)?;
    Ok(json!({ "id": id, "learned": learned, "updated": updated, "matched": matched.len(), "matched_this": matched.iter().any(|m| m.1 == id), "account": first.account, "account_name": db::account_name(c, co.id, &first.account)? }))
}

/// Bucht eine Zahlung (und optional Skonto) gegen den offenen Posten.
#[allow(clippy::too_many_arguments)]
pub fn settle(c: &Connection, co: &Company, d: &Doc, date: &str, amount: Cents, skonto: Cents, money_account: &str, tx: Option<i64>, note: &str) -> Res<i64> {
    let open = open_amount(c, d)?;
    if amount == 0 || amount.signum() != open.signum() || amount.abs() > open.abs() {
        return Err(format!("Bei {} sind nur noch {} offen.", label(d), co.geld(open)));
    }
    if skonto != 0 && (skonto.signum() != amount.signum() || skonto.abs() >= amount.abs()) {
        return Err("Der Skontobetrag passt nicht zur Zahlung.".into());
    }
    let contact = d.contact_id.ok_or("Der Beleg hat keinen Kontakt.")?;
    let personal = db::personal_account(c, co, contact, &d.direction)?;
    // Ohne kleinere Münze wandert bar nur der gerundete Betrag. Die Differenz steht als eigene Zeile daneben.
    let paid = if money_account == co.acc("kasse") { co.land.bar(amount - skonto) } else { amount - skonto };
    let mut splits = vec![Split { account: money_account.into(), tax: "OHNE".into(), gross: paid, text: String::new() }];
    if paid != amount - skonto {
        splits.push(Split { account: co.acc(if d.direction == "eingang" { "sonstige" } else { "skonto_gewaehrt" }), tax: "OHNE".into(), gross: amount - skonto - paid, text: "Rundung auf 5 Rappen".into() });
        splits.retain(|s| s.gross != 0);
    }
    if skonto != 0 {
        // Skonto mindert Entgelt und Steuer im Verhältnis der Steuerschlüssel des Belegs, auch bei § 13b und EU-Umsätzen
        let mut by_code: Vec<(&str, Cents, &str)> = vec![];
        for p in &d.positions {
            match by_code.iter_mut().find(|x| x.0 == p.tax) {
                Some(x) => x.1 += p.gross,
                None => by_code.push((&p.tax, p.gross, &p.account)),
            }
        }
        let mut rest = skonto;
        let n = by_code.len();
        for (i, (code, g, from)) in by_code.into_iter().enumerate() {
            let part = if i + 1 == n { rest } else { money::share(skonto, g, d.gross) };
            rest -= part;
            if part == 0 {
                continue;
            }
            let base = if d.direction == "eingang" { "skonto_erhalten" } else { "skonto_gewaehrt" };
            let rate = tax::get(code).filter(|t| matches!(t.kind, tax::Kind::Input | tax::Kind::Output)).map(|t| t.rate).unwrap_or_default();
            // Ohne eigenen DATEV-Schlüssel mindert das Skonto direkt das Konto, das die Steuer fest mitbringt
            let fixed = tax::get(code).filter(|t| t.kind == tax::Kind::Owed && t.bu.is_empty()).and_then(|t| crate::chart::by_auto(t.code));
            let own = |k: &str| co.regeln().konten.iter().any(|a| a.key == k);
            let each = format!("{base}{rate}");
            // Je nach Land gibt es ein Skontokonto je Steuersatz, eines für alle oder keines. Dann mindert es das Konto des Belegs.
            let account = match fixed {
                Some(a) => co.acc(a.key),
                None if own(&each) => co.acc(&each),
                None if own(base) => co.acc(base),
                None => from.to_string(),
            };
            splits.push(Split { account, tax: code.into(), gross: part, text: "Skonto".into() });
        }
    }
    let side = if d.direction == "eingang" { Side::Soll } else { Side::Haben };
    let lines = posting::build(&co.chart, &Posting { counter: personal.clone(), counter_side: side, splits })?;
    let entry = db::insert_entry(c, co, &NewEntry { date, kind: "zahlung", text: &d.partner, reference: &d.number, counter: &personal, document_id: Some(d.id), tx_id: tx, contact_id: Some(contact), ..Default::default() }, &lines)?;
    exec(c, "INSERT INTO allocations(company_id, document_id, tx_id, entry_id, date, amount, item_entry, item_gross) VALUES(?,?,?,?,?,?,?,?)", params![co.id, d.id, tx, entry, date, amount, d.entry_id, d.gross])?;
    audit(c, co.id, "bezahlt", "beleg", d.id, &format!("Zahlung über {} zu {} zugeordnet. {note}", co.geld(paid), label(d)), json!({ "skonto": skonto }))?;
    Ok(entry)
}

/// Löst eine Zahlung vom Beleg. Festgeschriebene Zahlungen werden storniert.
pub fn unsettle(c: &Connection, co: &Company, entry: i64, date: &str) -> Res<()> {
    let en = row(c, "SELECT id, locked, tx_id, document_id FROM entries WHERE id=? AND company_id=? AND kind='zahlung'", params![entry, co.id])?.ok_or("Zahlung nicht gefunden.")?;
    if en["locked"].as_i64() == Some(1) {
        storno_entry(c, co, entry, date)?;
    } else {
        exec(c, "DELETE FROM entries WHERE id=?", params![entry])?;
    }
    if let Some(d) = en["document_id"].as_i64() {
        audit(c, co.id, "gelöst", "beleg", d, &format!("Zahlung von {} gelöst", label(&load(c, co, d)?)), Value::Null)?;
    }
    if let Some(t) = en["tx_id"].as_i64() {
        exec(c, "UPDATE transactions SET status='offen', auto=0, reason='' WHERE id=?", params![t])?;
    }
    Ok(())
}

/// Gegenbuchung mit vertauschten Seiten. Das Original bleibt unverändert stehen.
pub fn storno_entry(c: &Connection, co: &Company, entry: i64, date: &str) -> Res<i64> {
    let en = row(c, "SELECT * FROM entries WHERE id=? AND company_id=?", params![entry, co.id])?.ok_or("Buchung nicht gefunden.")?;
    if int(c, "SELECT COUNT(*) FROM entries WHERE storno_of=?", params![entry])? > 0 {
        return Err("Diese Buchung ist schon storniert.".into());
    }
    if en["storno_of"].is_number() {
        return Err("Eine Stornobuchung lässt sich nicht noch einmal stornieren. Buche stattdessen neu.".into());
    }
    if date < en["date"].as_str().unwrap_or("") {
        return Err("Der Storno darf nicht vor der ursprünglichen Buchung liegen.".into());
    }
    let s = |k: &str| en[k].as_str().unwrap_or("").to_string();
    let lines = posting::reverse(&db::entry_lines(c, entry)?);
    let id = db::insert_entry(c, co, &NewEntry { date, kind: "storno", text: &format!("Storno: {}", s("text")), reference: &s("reference"), counter: &s("counter"), document_id: en["document_id"].as_i64(), tx_id: en["tx_id"].as_i64(), contact_id: en["contact_id"].as_i64(), open_item: en["open_item"].as_i64() == Some(1), storno_of: Some(entry) }, &lines)?;
    // Eine stornierte Zahlung öffnet den Posten wieder
    for a in rows(c, "SELECT document_id, tx_id, amount, item_entry, item_gross FROM allocations WHERE entry_id=?", params![entry])? {
        exec(c, "INSERT INTO allocations(company_id, document_id, tx_id, entry_id, date, amount, item_entry, item_gross) VALUES(?,?,?,?,?,?,?,?)", params![co.id, a["document_id"].as_i64(), a["tx_id"].as_i64(), id, date, -a["amount"].as_i64().unwrap_or(0), a["item_entry"].as_i64(), a["item_gross"].as_i64()])?;
    }
    audit(c, co.id, "storniert", "buchung", entry, &format!("Buchung {} storniert", if s("reference").is_empty() { s("text") } else { format!("{} {}", s("text"), s("reference")) }), json!({ "storno": id }))?;
    Ok(id)
}

fn require_unpaid(c: &Connection, d: &Doc) -> Res<()> {
    if int(c, "SELECT SUM(amount) FROM allocations WHERE document_id=?", params![d.id])? != 0 {
        return Err("Zu diesem Beleg gibt es eine Zahlung. Löse zuerst die Zahlung.".into());
    }
    Ok(())
}

/// Nimmt die Anlage eines Belegs aus dem Verzeichnis. Eine gebuchte Abschreibung darf nicht ohne Anlage stehen bleiben.
fn drop_assets(c: &Connection, co: &Company, doc: i64) -> Res<()> {
    for a in rows(c, "SELECT id, name FROM assets WHERE document_id=? AND company_id=?", params![doc, co.id])? {
        if crate::workspace::depreciated(c, co, a["id"].as_i64().unwrap_or(0))? {
            return Err(format!("Für die Anlage „{}“ ist schon eine Abschreibung gebucht. Storniere zuerst die Abschreibung im Journal.", a["name"].as_str().unwrap_or("")));
        }
    }
    exec(c, "DELETE FROM assets WHERE document_id=? AND company_id=?", params![doc, co.id])?;
    Ok(())
}

/// Nicht festgeschriebene Buchung zurücknehmen, der Beleg landet wieder im Eingang.
pub fn unbook(c: &Connection, co: &Company, id: i64) -> Res<Value> {
    let d = load(c, co, id)?;
    let entry = d.entry_id.filter(|_| d.status == "gebucht").ok_or("Dieser Beleg ist nicht gebucht.")?;
    if d.invoice_id.is_some() {
        return Err("Diese Rechnung hast du hier geschrieben. Storniere sie unter Rechnungen.".into());
    }
    if text(c, "SELECT read_method FROM documents WHERE id=?", params![id])? == "umstieg" {
        return Err("Dieser Posten stammt aus einem anderen Programm. Storniere ihn oder nimm den ganzen Import unter Umstieg zurück.".into());
    }
    if int(c, "SELECT locked FROM entries WHERE id=?", params![entry])? == 1 {
        return Err("Die Buchung ist festgeschrieben und lässt sich nur stornieren.".into());
    }
    // Barzahlungen entstehen mit dem Beleg und gehen auch mit ihm.
    if d.paid_by != "offen" {
        for p in rows(c, "SELECT entry_id FROM allocations WHERE document_id=? AND tx_id IS NULL", params![id])? {
            exec(c, "DELETE FROM entries WHERE id=?", params![p["entry_id"].as_i64()])?;
        }
    }
    require_unpaid(c, &d)?;
    drop_assets(c, co, id)?;
    exec(c, "UPDATE documents SET status='neu', entry_id=NULL, booked_at=NULL, touched=1 WHERE id=?", params![id])?;
    if int(c, "SELECT COUNT(*) FROM allocations WHERE item_entry=?", params![entry])? > 0 {
        // Eine festgeschriebene, später gelöste Zahlung bezieht sich noch auf diese Buchung. Dann bleibt sie stehen und bekommt eine Gegenbuchung.
        let day = [db::today(), d.doc_date.clone(), db::add_days(&co.locked_until, 1)].into_iter().max().unwrap_or_default();
        storno_entry(c, co, entry, &day)?;
    } else {
        exec(c, "DELETE FROM entries WHERE id=?", params![entry])?;
    }
    audit(c, co.id, "zurückgenommen", "beleg", id, &format!("Buchung zu {} zurückgenommen", label(&d)), json!(d.positions))?;
    get(c, co, id)
}

pub fn storno_document(c: &Connection, co: &Company, id: i64, date: &str) -> Res<Value> {
    let d = load(c, co, id)?;
    let entry = d.entry_id.filter(|_| d.status == "gebucht").ok_or("Dieser Beleg ist nicht gebucht.")?;
    require_unpaid(c, &d)?;
    drop_assets(c, co, id)?;
    storno_entry(c, co, entry, date)?;
    exec(c, "UPDATE documents SET status='storniert' WHERE id=?", params![id])?;
    audit(c, co.id, "storniert", "beleg", id, &format!("Beleg {} storniert", label(&d)), Value::Null)?;
    get(c, co, id)
}

/// Verwerfen, wiederherstellen oder nach einem Storno neu buchen.
pub fn set_status(c: &Connection, co: &Company, id: i64, to: &str) -> Res<Value> {
    let d = load(c, co, id)?;
    match (d.status.as_str(), to) {
        ("neu", "verworfen") => audit(c, co.id, "verworfen", "beleg", id, &format!("Beleg {} verworfen", label(&d)), Value::Null)?,
        ("verworfen", "neu") => audit(c, co.id, "wiederhergestellt", "beleg", id, &format!("Beleg {} wiederhergestellt", label(&d)), Value::Null)?,
        ("storniert", "neu") if d.invoice_id.is_none() => {
            exec(c, "UPDATE documents SET entry_id=NULL, booked_at=NULL, touched=1 WHERE id=?", params![id])?;
            audit(c, co.id, "erneut geöffnet", "beleg", id, &format!("Beleg {} nach Storno neu geöffnet", label(&d)), Value::Null)?
        }
        _ => return Err("Das geht mit diesem Beleg nicht.".into()),
    }
    exec(c, "UPDATE documents SET status=? WHERE id=?", params![to, id])?;
    get(c, co, id)
}

pub fn list(c: &Connection, co: &Company, p: &Value) -> Res<Value> {
    let status = p["status"].as_str().unwrap_or("");
    let q = format!("%{}%", p["q"].as_str().unwrap_or("").to_lowercase());
    let v = rows(c, "SELECT d.id, d.direction, d.status, d.partner, d.number, d.doc_date, d.due_date, d.gross, d.tax_rate, d.contact_id, d.positions_json, d.paid_by, d.note, d.created, d.fields_json, d.invoice_id,
            json_object('confidence', json_extract(d.suggestion_json,'$.confidence'), 'source', json_extract(d.suggestion_json,'$.source')) suggestion_json,
            CASE WHEN d.status='gebucht' THEN d.gross - COALESCE((SELECT SUM(amount) FROM allocations a WHERE a.document_id=d.id),0) ELSE 0 END open
        FROM documents d WHERE d.company_id=?1 AND (?2='' OR d.status=?2) AND (?3='' OR d.direction=?3) AND (?4=0 OR d.contact_id=?4)
          AND (?5='%%' OR LOWER(d.partner||' '||d.number||' '||d.note||' '||d.full_text) LIKE ?5)
        ORDER BY CASE WHEN ?2='neu' THEN d.id END, d.doc_date DESC, d.id DESC",
        params![co.id, status, p["direction"].as_str().unwrap_or(""), p["contact_id"].as_i64().unwrap_or(0), q])?;
    let mut out = vec![];
    for mut d in v {
        // Kurzbewertung statt aller Einzelfelder
        let need = ["partner", "doc_date", "gross", "tax_rate"];
        let low: Vec<&str> = need.iter().copied().filter(|k| d["fields"]["fields"][*k]["confidence"].as_i64().unwrap_or(0) < 80).collect();
        let empty = d["partner"] == "" || d["doc_date"] == "" || d["gross"] == 0;
        d["unread"] = json!(d["fields"]["unread"].is_string());
        let clear = d["status"] == "neu" && d["unread"] == false && !empty && low.is_empty() && d["suggestion"]["confidence"].as_i64().unwrap_or(0) >= 76;
        // Was im Beleg einen Hinweis zeigt, bestätigt ein Mensch einzeln
        d["safe"] = json!(clear && get(c, co, d["id"].as_i64().unwrap_or(0))?["warnings"].as_array().is_some_and(|w| w.is_empty()));
        d["fields"] = Value::Null;
        out.push(d);
    }
    Ok(json!(out))
}
