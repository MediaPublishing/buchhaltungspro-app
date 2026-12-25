//! Ausgangsrechnungen, Angebote, Storno und Mahnungen.
use crate::{
    db::{self, audit, de, exec, row, rows, text, Company, NewEntry, Res},
    documents,
    einvoice,
    extract::Recognizer,
    girocode, matching,
    money::{self, Cents},
    pdf::{self, Letter},
    posting::{self, Posting, Side, Split},
    tax,
};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub text: String,
    /// Menge in Tausendstel
    pub qty: i64,
    #[serde(default)]
    pub unit: String,
    /// Einzelpreis netto in Cent
    pub price: Cents,
    pub rate: i64,
}

impl Item {
    pub fn net(&self) -> Cents {
        money::div_round(self.qty as i128 * self.price as i128, 1000)
    }
}

pub struct Totals {
    pub net: Cents,
    pub taxes: Vec<(i64, Cents, Cents)>,
    pub gross: Cents,
}

/// Steuer je Satz auf die Summe, nicht je Position.
pub fn totals(items: &[Item], mode: &str) -> Totals {
    let mut by: std::collections::BTreeMap<i64, Cents> = Default::default();
    for i in items {
        *by.entry(if mode == "regel" { i.rate } else { 0 }).or_default() += i.net();
    }
    let taxes: Vec<(i64, Cents, Cents)> = by.into_iter().rev().map(|(r, n)| (r, n, money::tax_from_net(n, r))).collect();
    let net = taxes.iter().map(|t| t.1).sum();
    Totals { net, gross: net + taxes.iter().map(|t| t.2).sum::<Cents>(), taxes }
}

const SMALL: &str = "Als Kleinunternehmer darfst du keine Umsatzsteuer ausweisen. Wähle bei Umsatzsteuer „Kleinunternehmer (§ 19)“.";

/// Umsatzsteuer für Kunden im Inland, passend zum Status der Firma
fn home_mode(co: &Company) -> &'static str {
    if co.small_business { "klein" } else if co.exempt() { "befreit" } else { "regel" }
}

/// Die Umsatzsteuer der Rechnung muss zur Firma passen.
pub fn check_mode(co: &Company, mode: &str) -> Res<()> {
    match (mode, home_mode(co)) {
        ("regel", "klein") => Err(SMALL.into()),
        ("regel", "befreit") => Err("Deine Firma ist als steuerbefreit eingetragen. Wähle bei Umsatzsteuer „Steuerfrei (§ 4 UStG)“. Rechnest du auch steuerpflichtig ab, ändere die Angabe in den Einstellungen.".into()),
        ("klein", m) if m != "klein" => Err("Deine Firma ist nicht als Kleinunternehmer eingestellt. Wähle eine andere Umsatzsteuer oder ändere die Firmendaten.".into()),
        ("befreit", m) if m != "befreit" => Err("Deine Firma ist nicht als steuerbefreit eingestellt. Wähle eine andere Umsatzsteuer oder ändere die Firmendaten.".into()),
        _ => Ok(()),
    }
}

/// Pflichthinweis, warum keine Steuer auf der Rechnung steht (§ 14 Abs. 4 Nr. 8 UStG, § 34a UStDV)
pub fn mode_note(co: &Company, mode: &str) -> &'static str {
    match mode {
        "klein" => "Umsatzsteuerfrei: Es gilt die Steuerbefreiung für Kleinunternehmer nach § 19 UStG.",
        "befreit" => tax::exemption_note(&co.vat_exempt),
        "eudl" => "Steuerschuldnerschaft des Leistungsempfängers (Reverse Charge).",
        "igl" => "Steuerfreie innergemeinschaftliche Lieferung.",
        "drittland" => "Nicht im Inland steuerbare Leistung.",
        _ => "",
    }
}

fn qty(q: i64) -> String {
    let s = format!("{}{},{:03}", if q < 0 { "-" } else { "" }, q.abs() / 1000, q.abs() % 1000);
    s.trim_end_matches('0').trim_end_matches(',').to_string()
}

pub fn list(c: &Connection, co: &Company) -> Res<Value> {
    let today = db::today();
    let v = rows(
        c,
        "SELECT i.id, i.kind, i.status, i.number, i.date, i.due_date, i.gross, i.contact_id, i.document_id, i.dunning_level, i.dunning_date, k.name customer,
          CASE WHEN d.status='gebucht' THEN d.gross - COALESCE((SELECT SUM(amount) FROM allocations a WHERE a.document_id=d.id),0) ELSE 0 END open
         FROM invoices i LEFT JOIN contacts k ON k.id=i.contact_id LEFT JOIN documents d ON d.id=i.document_id WHERE i.company_id=? ORDER BY i.status='entwurf' DESC, i.date DESC, i.id DESC",
        params![co.id],
    )?;
    Ok(json!(v
        .into_iter()
        .map(|mut i| {
            let open = i["open"].as_i64().unwrap_or(0);
            let due = i["due_date"].as_str().unwrap_or("");
            let state = match (i["status"].as_str().unwrap_or(""), i["kind"].as_str().unwrap_or("")) {
                ("entwurf", _) => "entwurf",
                ("storniert", _) => "storniert",
                (_, "angebot") => "angebot",
                (_, "storno") => "stornorechnung",
                _ if open == 0 => "bezahlt",
                _ if !due.is_empty() && due < today.as_str() => "überfällig",
                _ if open < i["gross"].as_i64().unwrap_or(0) => "teilbezahlt",
                _ => "offen",
            };
            i["state"] = json!(state);
            i
        })
        .collect::<Vec<_>>()))
}

pub fn get(c: &Connection, co: &Company, id: i64) -> Res<Value> {
    let mut v = row(c, "SELECT i.*, k.name customer FROM invoices i LEFT JOIN contacts k ON k.id=i.contact_id WHERE i.id=? AND i.company_id=?", params![id, co.id])?.ok_or("Rechnung nicht gefunden.")?;
    let doc = v["document_id"].as_i64();
    v["open"] = json!(match doc { Some(d) => documents::open_amount(c, &documents::load(c, co, d)?)?, None => 0 });
    v["einvoice"] = einvoice::ready(c, co, id);
    v["history"] = json!(rows(c, "SELECT at, action, summary FROM audit WHERE company_id=? AND object='rechnung' AND object_id=? ORDER BY id DESC", params![co.id, id])?);
    Ok(v)
}

pub fn save(c: &Connection, co: &Company, p: &Value) -> Res<i64> {
    let items: Vec<Item> = serde_json::from_value(p["items"].clone()).map_err(|_| "Bitte prüfe die Positionen der Rechnung.".to_string())?;
    let s = |k: &str| p[k].as_str().unwrap_or("").trim().to_string();
    for k in ["date", "due_date", "service_date"] {
        if !s(k).is_empty() && !db::valid_date(&s(k)) {
            return Err("Bitte ein gültiges Datum eingeben.".into());
        }
    }
    let mode = if s("tax_mode").is_empty() { "regel".to_string() } else { s("tax_mode") };
    if mode == "regel" && items.iter().any(|i| !matches!(i.rate, 0 | 7 | 19)) {
        return Err("Erlaubt sind 19 %, 7 % und 0 % Umsatzsteuer.".into());
    }
    if mode == "regel" {
        check_mode(co, &mode)?;
    }
    let t = totals(&items, &mode);
    let contact = p["contact_id"].as_i64();
    let id = match p["id"].as_i64() {
        Some(id) => {
            if text(c, "SELECT status FROM invoices WHERE id=? AND company_id=?", params![id, co.id])? != "entwurf" {
                return Err("Gestellte Rechnungen lassen sich nicht mehr ändern. Storniere sie und schreibe eine neue.".into());
            }
            id
        }
        None => {
            exec(c, "INSERT INTO invoices(company_id, kind, created) VALUES(?,?,?)", params![co.id, if s("kind") == "angebot" { "angebot" } else { "rechnung" }, db::now()])?;
            c.last_insert_rowid()
        }
    };
    exec(
        c,
        "UPDATE invoices SET contact_id=?, date=?, service_date=?, due_date=?, tax_mode=?, intro=?, outro=?, items_json=?, net=?, tax=?, gross=? WHERE id=?",
        params![contact, s("date"), s("service_date"), s("due_date"), mode, s("intro"), s("outro"), json!(items).to_string(), t.net, t.gross - t.net, t.gross, id],
    )?;
    Ok(id)
}

/// Name mit Rechtsform, ohne sie doppelt zu nennen
pub fn legal_name(co: &Company, form: &str) -> String {
    format!("{} {}", co.name, if co.name.contains(form) { "" } else { form }).trim().to_string()
}

fn letter_base(c: &Connection, co: &Company, contact: Option<i64>) -> Res<Letter> {
    let k = row(c, "SELECT * FROM companies WHERE id=?", params![co.id])?.ok_or("Firma nicht gefunden.")?;
    let s = |k: &Value, f: &str| k[f].as_str().unwrap_or("").to_string();
    let mut to = vec![];
    if let Some(r) = contact.map(|id| row(c, "SELECT * FROM contacts WHERE id=?", params![id])).transpose()?.flatten() {
        to = vec![s(&r, "name"), s(&r, "street"), format!("{} {}", s(&r, "zip"), s(&r, "city")).trim().to_string()];
        if s(&r, "country") != "DE" {
            to.push(s(&r, "country"));
        }
        if !s(&r, "vat_id").is_empty() {
            to.push(format!("USt-IdNr. {}", s(&r, "vat_id")));
        }
    }
    let iban: String = s(&k, "iban").chars().collect::<Vec<_>>().chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(" ");
    let mut tax_line = vec![];
    if !s(&k, "tax_no").is_empty() {
        tax_line.push(format!("Steuernummer {}", s(&k, "tax_no")));
    }
    if !s(&k, "vat_id").is_empty() {
        tax_line.push(format!("USt-IdNr. {}", s(&k, "vat_id")));
    }
    Ok(Letter {
        name: legal_name(co, &s(&k, "legal_form")),
        owner: s(&k, "owner"),
        street: s(&k, "street"),
        place: format!("{} {}", s(&k, "zip"), s(&k, "city")).trim().to_string(),
        contact: [s(&k, "email"), s(&k, "phone")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n"),
        tax_line: tax_line.join("\n"),
        bank_line: if iban.is_empty() { String::new() } else { format!("{}\nIBAN {iban}\n{}", s(&k, "bank_name"), if s(&k, "bic").is_empty() { String::new() } else { format!("BIC {}", s(&k, "bic")) }) },
        to,
        title: String::new(),
        facts: vec![],
        intro: String::new(),
        items: vec![],
        sums: vec![],
        outro: String::new(),
        stamp: String::new(),
        qr: None,
    })
}

pub fn render(c: &Connection, co: &Company, id: i64) -> Res<Vec<u8>> {
    let v = row(c, "SELECT * FROM invoices WHERE id=? AND company_id=?", params![id, co.id])?.ok_or("Rechnung nicht gefunden.")?;
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let items: Vec<Item> = serde_json::from_value(v["items"].clone()).unwrap_or_default();
    let mode = s("tax_mode");
    let t = totals(&items, &mode);
    let mut l = letter_base(c, co, v["contact_id"].as_i64())?;
    let (name, label) = match s("kind").as_str() { "angebot" => ("Angebot", "Angebotsnummer"), "storno" => ("Stornorechnung", "Nummer"), _ => ("Rechnung", "Rechnungsnummer") };
    l.title = if s("number").is_empty() { name.into() } else { format!("{name} {}", s("number")) };
    if s("status") == "entwurf" {
        l.stamp = "ENTWURF".into();
    }
    l.facts = vec![(label.into(), if s("number").is_empty() { "wird vergeben".into() } else { s("number") }), ("Datum".into(), de(&s("date")))];
    if !s("service_date").is_empty() && s("kind") != "angebot" {
        l.facts.push(("Leistungsdatum".into(), de(&s("service_date"))));
    }
    if !s("due_date").is_empty() && s("kind") != "storno" {
        l.facts.push((if s("kind") == "angebot" { "Gültig bis" } else { "Zahlbar bis" }.into(), de(&s("due_date"))));
    }
    l.intro = s("intro");
    l.items = items.iter().enumerate().map(|(i, x)| [(i + 1).to_string(), x.text.clone(), format!("{} {}", qty(x.qty), x.unit).trim().to_string(), format!("{} €", money::fmt(x.price)), format!("{} €", money::fmt(x.net()))]).collect();
    if mode == "regel" {
        l.sums.push(("Nettobetrag".into(), format!("{} €", money::fmt(t.net)), false));
        for (r, n, x) in &t.taxes {
            let base = if t.taxes.len() > 1 { format!(" auf {}", money::fmt(*n)) } else { String::new() };
            if *r == 0 {
                l.sums.push((format!("steuerfrei, 0 % USt{base}"), format!("{} €", money::fmt(0)), false));
                continue;
            }
            l.sums.push((format!("zzgl.{r} % USt{base}"), format!("{} €", money::fmt(*x)), false));
        }
    }
    l.sums.push((if s("kind") == "angebot" { "Angebotssumme" } else { "Rechnungsbetrag" }.into(), format!("{} €", money::fmt(t.gross)), true));
    // Ohne Steuer verlangt § 14 UStG einen Hinweis auf die Befreiung
    let free = mode == "regel" && t.taxes.iter().any(|x| x.0 == 0 && x.1 != 0);
    let note = match (free, t.taxes.len()) {
        (true, 1) => "Steuerfreie Leistung nach § 4 UStG.",
        (true, _) => "Steuerfrei nach § 4 UStG sind die Positionen ohne Umsatzsteuer.",
        _ => mode_note(co, &mode),
    };
    l.outro = [note.to_string(), s("outro")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n\n");
    if s("kind") == "rechnung" && t.gross > 0 {
        l.qr = girocode::own(c, co, t.gross, &s("number"))?;
    }
    Ok(pdf::letter(&l))
}

/// Das PDF einer Rechnung. Gestellte Dokumente kommen aus der Ablage und bleiben, wie sie verschickt wurden.
pub fn pdf_bytes(c: &Connection, co: &Company, id: i64) -> Res<Vec<u8>> {
    use rusqlite::OptionalExtension;
    let stored = c.query_row("SELECT f.bytes FROM invoices i JOIN files f ON f.id=i.file_id WHERE i.id=? AND i.company_id=?", params![id, co.id], |r| r.get(0)).optional().map_err(db::e)?;
    match stored {
        Some(b) => Ok(b),
        None => render(c, co, id),
    }
}

/// Legt das PDF eines fertigen Dokuments unveränderlich ab.
fn freeze(c: &Connection, co: &Company, rec: &dyn Recognizer, id: i64, number: &str) -> Res<(i64, String)> {
    let bytes = render(c, co, id)?;
    let an = rec.analyze(&bytes, "application/pdf")?;
    let file = documents::store_file(c, co, &format!("{number}.pdf"), "application/pdf", &bytes, &an)?;
    exec(c, "UPDATE invoices SET file_id=? WHERE id=?", params![file, id])?;
    Ok((file, an.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")))
}

/// Positionen der Buchung aus den Steuersätzen der Rechnung.
fn revenue_splits(co: &Company, items: &[Item], mode: &str) -> Vec<Split> {
    totals(items, mode)
        .taxes
        .iter()
        .filter(|t| t.1 != 0)
        .map(|(rate, net, tax)| {
            let (key, code) = match (mode, rate) {
                ("klein", _) => ("erloese_klein", "OHNE"),
                ("befreit", _) => ("erloese_frei", "FREI"),
                ("eudl", _) => ("erloese_eudl", "EUDL"),
                ("igl", _) => ("erloese_igl", "IGL"),
                ("drittland", _) => ("erloese_dl", "NSTB"),
                (_, 19) => ("erloese19", "UST19"),
                (_, 7) => ("erloese7", "UST7"),
                _ => ("erloese_frei", "FREI"),
            };
            Split { account: co.acc(key), tax: code.into(), gross: net + tax, text: String::new() }
        })
        .collect()
}

fn next_number(c: &Connection, co: &Company, offer: bool, date: &str) -> Res<String> {
    let k = row(c, "SELECT invoice_prefix, invoice_next, offer_next FROM companies WHERE id=?", params![co.id])?.ok_or("Firma nicht gefunden.")?;
    let (col, prefix) = if offer { ("offer_next", "AN".to_string()) } else { ("invoice_next", k["invoice_prefix"].as_str().unwrap_or("RE").to_string()) };
    let n = k[col].as_i64().unwrap_or(1);
    exec(c, &format!("UPDATE companies SET {col}={col}+1 WHERE id=?"), params![co.id])?;
    Ok(format!("{prefix}-{}-{n:04}", &date[..4]))
}

/// Rechnung stellen: Nummer vergeben, PDF ablegen, buchen. Danach ist sie unveränderlich.
pub fn issue(c: &Connection, co: &Company, rec: &dyn Recognizer, id: i64) -> Res<Value> {
    let v = row(c, "SELECT * FROM invoices WHERE id=? AND company_id=?", params![id, co.id])?.ok_or("Rechnung nicht gefunden.")?;
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    if s("status") != "entwurf" {
        return Err("Diese Rechnung ist schon gestellt.".into());
    }
    let contact = v["contact_id"].as_i64().ok_or("Bitte wähle einen Kunden.")?;
    let k = row(c, "SELECT name, street, city, vat_id FROM contacts WHERE id=? AND company_id=?", params![contact, co.id])?.ok_or("Bitte wähle einen Kunden.")?;
    let items: Vec<Item> = serde_json::from_value(v["items"].clone()).unwrap_or_default();
    let offer = s("kind") == "angebot";
    if items.is_empty() || items.iter().any(|i| i.text.trim().is_empty() || i.qty == 0) {
        return Err("Jede Position braucht eine Beschreibung und eine Menge.".into());
    }
    if v["gross"].as_i64().unwrap_or(0) <= 0 {
        return Err("Der Rechnungsbetrag muss größer als 0 sein.".into());
    }
    if k["street"] == "" || k["city"] == "" {
        return Err("Beim Kunden fehlt die Anschrift. Sie gehört auf jede Rechnung.".into());
    }
    let mode = s("tax_mode");
    check_mode(co, &mode)?;
    if (mode == "eudl" || mode == "igl") && k["vat_id"] == "" {
        return Err("Für EU-Kunden ohne Steuer braucht der Kontakt eine USt-IdNr.".into());
    }
    if !db::valid_date(&s("date")) {
        return Err("Bitte ein Rechnungsdatum eingeben.".into());
    }
    if !offer {
        db::check_open_period(co, &s("date"))?;
        if s("service_date").is_empty() {
            return Err("Bitte ein Leistungsdatum eingeben. Es gehört auf jede Rechnung.".into());
        }
        let own = row(c, "SELECT street, city, tax_no, vat_id FROM companies WHERE id=?", params![co.id])?.unwrap_or_default();
        if own["street"] == "" || own["city"] == "" || (own["tax_no"] == "" && own["vat_id"] == "") {
            return Err("In den Firmendaten fehlen Anschrift oder Steuernummer. Ergänze sie in den Einstellungen.".into());
        }
    }
    let number = next_number(c, co, offer, &s("date"))?;
    exec(c, "UPDATE invoices SET number=?, status='gestellt' WHERE id=?", params![number, id])?;
    let customer = k["name"].as_str().unwrap_or("").to_string();
    let (file, full_text) = freeze(c, co, rec, id, &number)?;
    if offer {
        audit(c, co.id, "erstellt", "rechnung", id, &format!("Angebot {number} für {customer} erstellt"), Value::Null)?;
        return get(c, co, id);
    }
    let gross = v["gross"].as_i64().unwrap_or(0);
    let splits = revenue_splits(co, &items, &mode);
    let mut rates: Vec<String> = totals(&items, &mode).taxes.iter().map(|t| t.0.to_string()).collect();
    rates.dedup();
    exec(
        c,
        "INSERT INTO documents(company_id, file_id, direction, status, contact_id, partner, number, doc_date, service_date, due_date, gross, tax_amount, tax_rate, read_method, full_text, positions_json, invoice_id, created, booked_at)
         VALUES(?,?,'ausgang','gebucht',?,?,?,?,?,?,?,?,?,'Eigene Rechnung',?,?,?,?,?)",
        params![co.id, file, contact, customer, number, s("date"), s("service_date"), s("due_date"), gross, v["tax"].as_i64(), rates.join("+"), full_text, json!(splits).to_string(), id, db::now(), db::now()],
    )?;
    let doc = c.last_insert_rowid();
    let personal = db::personal_account(c, co, contact, "ausgang")?;
    let lines = posting::build(&co.chart, &Posting { counter: personal.clone(), counter_side: Side::Soll, splits })?;
    let entry = db::insert_entry(c, co, &NewEntry { date: &s("date"), kind: "rechnung", text: &customer, reference: &number, counter: &personal, document_id: Some(doc), contact_id: Some(contact), open_item: true, ..Default::default() }, &lines)?;
    exec(c, "UPDATE documents SET entry_id=? WHERE id=?", params![entry, doc])?;
    exec(c, "UPDATE invoices SET document_id=? WHERE id=?", params![doc, id])?;
    audit(c, co.id, "gestellt", "rechnung", id, &format!("Rechnung {number} an {customer} über {} € gestellt und gebucht", money::fmt(gross)), Value::Null)?;
    // Sind alle Angaben da, liegt die E-Rechnung gleich bereit. Fehlt etwas, nennt die Rechnung es und bleibt gültig.
    let _ = einvoice::file(c, co, id);
    matching::auto_match(c, co)?;
    get(c, co, id)
}

/// Storno mit eigener Nummer und Gegenbuchung.
pub fn cancel(c: &Connection, co: &Company, rec: &dyn Recognizer, id: i64, date: &str) -> Res<Value> {
    let v = get(c, co, id)?;
    if v["kind"] != "rechnung" || v["status"] != "gestellt" {
        return Err("Nur gestellte Rechnungen lassen sich stornieren.".into());
    }
    let doc = v["document_id"].as_i64().ok_or("Zur Rechnung fehlt die Buchung.")?;
    documents::storno_document(c, co, doc, date)?;
    let number = next_number(c, co, false, date)?;
    let old = v["number"].as_str().unwrap_or("").to_string();
    let mut items: Vec<Item> = serde_json::from_value(v["items"].clone()).unwrap_or_default();
    items.iter_mut().for_each(|i| i.qty = -i.qty);
    let neg = |k: &str| -v[k].as_i64().unwrap_or(0);
    exec(
        c,
        "INSERT INTO invoices(company_id, kind, status, contact_id, number, date, service_date, tax_mode, intro, items_json, net, tax, gross, cancels, created) VALUES(?,'storno','gestellt',?,?,?,?,?,?,?,?,?,?,?,?)",
        params![co.id, v["contact_id"].as_i64(), number, date, v["service_date"].as_str(), v["tax_mode"].as_str(), format!("hiermit stornieren wir die Rechnung {old} vom {}.", de(v["date"].as_str().unwrap_or(""))), json!(items).to_string(), neg("net"), neg("tax"), neg("gross"), id, db::now()],
    )?;
    let new = c.last_insert_rowid();
    freeze(c, co, rec, new, &number)?;
    if v["xml_file_id"].is_number() {
        let _ = einvoice::file(c, co, new);
    }
    exec(c, "UPDATE invoices SET status='storniert' WHERE id=?", params![id])?;
    // Die Gegenbuchung trägt die Nummer der Stornorechnung
    exec(c, "UPDATE entries SET reference=? WHERE storno_of=(SELECT entry_id FROM documents WHERE id=?)", params![number, doc])?;
    audit(c, co.id, "storniert", "rechnung", id, &format!("Rechnung {old} mit {number} storniert"), Value::Null)?;
    get(c, co, new)
}

/// Kopie als neuer Entwurf, auch vom Angebot zur Rechnung.
pub fn duplicate(c: &Connection, co: &Company, id: i64, kind: &str) -> Res<i64> {
    let v = get(c, co, id)?;
    let today = db::today();
    let mut n = v.clone();
    n["id"] = Value::Null;
    n["kind"] = json!(kind);
    n["date"] = json!(today);
    n["service_date"] = json!(today);
    n["due_date"] = json!(db::add_days(&today, co.payment_days));
    // Seit dem Original kann sich der Steuerstatus der Firma geändert haben
    let (was, now) = (v["tax_mode"].as_str().unwrap_or(""), home_mode(co));
    if matches!(was, "regel" | "klein" | "befreit") && was != now {
        n["tax_mode"] = json!(now);
        if now == "regel" {
            n["items"].as_array_mut().into_iter().flatten().for_each(|i| i["rate"] = json!(19));
        }
    }
    let from = v["number"].as_str().unwrap_or("").to_string();
    let new = save(c, co, &n)?;
    audit(c, co.id, "angelegt", "rechnung", new, &format!("Entwurf aus {from} angelegt"), Value::Null)?;
    Ok(new)
}

pub fn delete_draft(c: &Connection, co: &Company, id: i64) -> Res<()> {
    if exec(c, "DELETE FROM invoices WHERE id=? AND company_id=? AND status='entwurf'", params![id, co.id])? == 0 {
        return Err("Nur Entwürfe lassen sich löschen.".into());
    }
    audit(c, co.id, "gelöscht", "rechnung", id, "Entwurf gelöscht", Value::Null)
}

pub const LEVELS: [&str; 3] = ["Zahlungserinnerung", "1. Mahnung", "2. Mahnung"];

/// Nächste Mahnstufe als PDF.
pub fn dun(c: &Connection, co: &Company, id: i64) -> Res<(String, Vec<u8>)> {
    let v = get(c, co, id)?;
    let open = v["open"].as_i64().unwrap_or(0);
    let today = db::today();
    let due = v["due_date"].as_str().unwrap_or("").to_string();
    if v["kind"] != "rechnung" || v["status"] != "gestellt" || open <= 0 {
        return Err("Zu dieser Rechnung ist nichts offen.".into());
    }
    if due.is_empty() || due >= today {
        return Err("Die Rechnung ist noch nicht fällig.".into());
    }
    let level = (v["dunning_level"].as_i64().unwrap_or(0) as usize).min(2);
    let number = v["number"].as_str().unwrap_or("").to_string();
    let until = de(&db::add_days(&today, if level == 0 { 10 } else { 7 }));
    let mut l = letter_base(c, co, v["contact_id"].as_i64())?;
    l.title = format!("{} zur Rechnung {number}", LEVELS[level]);
    l.facts = vec![("Datum".into(), de(&today)), ("Rechnung vom".into(), de(v["date"].as_str().unwrap_or(""))), ("Fällig seit".into(), de(&due))];
    l.intro = match level {
        0 => format!("bestimmt ist es Ihnen nur entgangen: Unsere Rechnung {number} ist noch offen. Bitte überweisen Sie den Betrag bis zum {until}."),
        1 => format!("auf unsere Zahlungserinnerung zur Rechnung {number} haben wir noch keinen Geldeingang gesehen. Bitte überweisen Sie den Betrag bis zum {until}."),
        _ => format!("unsere Rechnung {number} ist trotz Erinnerung und Mahnung weiter offen. Bitte überweisen Sie den Betrag bis spätestens {until}."),
    };
    l.sums = vec![("Rechnungsbetrag".into(), format!("{} €", money::fmt(v["gross"].as_i64().unwrap_or(0))), false), ("Noch offen".into(), format!("{} €", money::fmt(open)), true)];
    l.qr = girocode::own(c, co, open, &number)?;
    l.outro = "Falls sich Ihre Zahlung mit diesem Schreiben überschnitten hat, betrachten Sie es bitte als erledigt.".into();
    exec(c, "UPDATE invoices SET dunning_level=?, dunning_date=? WHERE id=?", params![(level + 1).min(3) as i64, today, id])?;
    audit(c, co.id, "gemahnt", "rechnung", id, &format!("{} zu {number} erstellt", LEVELS[level]), Value::Null)?;
    Ok((format!("{} {number}.pdf", LEVELS[level]), pdf::letter(&l)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summen_je_steuersatz() {
        let it = |qty, price, rate| Item { text: "x".into(), qty, unit: String::new(), price, rate };
        let t = totals(&[it(1500, 8000, 19), it(1000, 333, 19), it(3000, 1000, 7)], "regel");
        assert_eq!(t.net, 12000 + 333 + 3000);
        assert_eq!(t.taxes, vec![(19, 12333, 2343), (7, 3000, 210)]);
        assert_eq!(t.gross, 15333 + 2553);
        assert_eq!(totals(&[it(1000, 5000, 19)], "klein").gross, 5000);
        assert_eq!(qty(1500), "1,5");
        assert_eq!(qty(2000), "2");
        assert_eq!((qty(-500), qty(-1500)), ("-0,5".to_string(), "-1,5".to_string()));
    }

    #[test]
    fn brutto_je_satz_fuehrt_zur_gleichen_steuer_in_der_buchung() {
        for net in 1..30_000 {
            for rate in [7, 19] {
                let tax = money::tax_from_net(net, rate);
                assert_eq!(money::tax_from_gross(net + tax, rate), tax);
            }
        }
    }
}
