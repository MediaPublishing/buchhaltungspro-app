//! Ausgangsrechnungen, Angebote, Storno und Mahnungen.
use crate::{
    db::{self, audit, de, exec, row, rows, text, Company, NewEntry, Res},
    documents,
    einvoice,
    extract::Recognizer,
    girocode,
    land::rechnung::{Angaben, Fall, Pruefung},
    logo, matching,
    money::{self, Cents, Satz},
    pdf::{self, Letter},
    posting::{self, Posting, Side, Split},
    qrrechnung, tax,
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
    pub rate: Satz,
    /// Schlüssel des Erlöskontos, wo nicht der Steuersatz darüber entscheidet. Leer steht für das übliche Konto des Falls.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub konto: String,
}

impl Item {
    pub fn net(&self) -> Cents {
        money::div_round(self.qty as i128 * self.price as i128, 1000)
    }
}

pub struct Totals {
    pub net: Cents,
    pub taxes: Vec<(Satz, Cents, Cents)>,
    pub gross: Cents,
}

/// Steuer je Satz auf die Summe, nicht je Position.
pub fn totals(items: &[Item], mode: &str) -> Totals {
    let mut by: std::collections::BTreeMap<Satz, Cents> = Default::default();
    for i in items {
        *by.entry(if mode == "regel" { i.rate } else { Satz::NULL }).or_default() += i.net();
    }
    let taxes: Vec<(Satz, Cents, Cents)> = by.into_iter().rev().map(|(r, n)| (r, n, money::tax_from_net(n, r))).collect();
    let net = taxes.iter().map(|t| t.1).sum();
    Totals { net, gross: net + taxes.iter().map(|t| t.2).sum::<Cents>(), taxes }
}

/// Umsatzsteuer für Kunden im Inland, passend zum Status der Firma
fn home_mode(co: &Company) -> &'static str {
    co.land.hausfall(co.status()).id
}

fn fall(co: &Company, mode: &str) -> Res<&'static Fall> {
    co.land.fall(mode).ok_or_else(|| format!("Wähle bei {} aus, wie du abrechnest. Den bisherigen Eintrag gibt es für Firmen {} nicht.", co.regeln().worte.steuer, co.regeln().ort))
}

/// Die Umsatzsteuer der Rechnung muss zur Firma passen.
pub fn check_mode(co: &Company, mode: &str) -> Res<()> {
    let (f, r, status) = (fall(co, mode)?, co.regeln(), co.status());
    if f.status.is_empty() || f.status.contains(&status) {
        return Ok(());
    }
    let own = r.rechnung.falsch.iter().find(|x| x.0 == mode && (x.1 == status || x.1.is_empty()));
    Err(own.map_or_else(|| format!("„{}“ passt nicht zum Steuerstatus deiner Firma. Wähle bei {} „{}“ oder ändere den Status in den Einstellungen.", f.label, r.worte.steuer, co.land.hausfall(status).label), |x| x.2.into()))
}

/// Pflichthinweis, warum keine Steuer auf der Rechnung steht (§ 14 Abs. 4 Nr. 8 UStG, § 34a UStDV)
pub fn mode_note(co: &Company, mode: &str) -> String {
    if mode == "befreit" && !co.regeln().befreiungen.is_empty() {
        return tax::exemption_note(&co.vat_exempt).into();
    }
    co.land.fall(mode).map_or("", |f| f.hinweis).replace("{ziffer}", &co.vat_exempt)
}

/// Der Tag, der über den Steuersatz entscheidet: Leistung, sonst Rechnung
fn rate_day<'a>(service: &'a str, date: &'a str) -> &'a str {
    if service.is_empty() { date } else { service }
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
    co.land.braucht("rechnungen")?;
    let items: Vec<Item> = serde_json::from_value(p["items"].clone()).map_err(|_| "Bitte prüfe die Positionen der Rechnung.".to_string())?;
    let s = |k: &str| p[k].as_str().unwrap_or("").trim().to_string();
    for k in ["date", "due_date", "service_date"] {
        if !s(k).is_empty() && !db::valid_date(&s(k)) {
            return Err("Bitte ein gültiges Datum eingeben.".into());
        }
    }
    let mode = if s("tax_mode").is_empty() { "regel".to_string() } else { s("tax_mode") };
    // Ob ein Satz am Tag der Leistung gilt, prüft erst das Stellen. Ein Entwurf darf unterwegs unvollständig sein.
    let known = &co.regeln().saetze;
    if mode == "regel" && items.iter().any(|i| i.rate != Satz::NULL && !known.contains(&i.rate.in_zehnteln())) {
        let list: Vec<String> = known.iter().map(|z| format!("{} %", Satz::zehntel(*z))).collect();
        return Err(format!("Erlaubt sind {} und 0 % {}.", list.join(", "), co.regeln().worte.steuer));
    }
    if items.iter().any(|i| !i.konto.is_empty() && !co.regeln().rechnung.konten.iter().any(|k| k.0 == i.konto)) {
        return Err("Dieses Erlöskonto gibt es für Rechnungen nicht.".into());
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
    let form = if co.regeln().rechnung.formen.is_some_and(|f| !f.contains(&form)) { "" } else { form };
    format!("{} {}", co.name, if co.name.contains(form) { "" } else { form }).trim().to_string()
}

fn letter_base(c: &Connection, co: &Company, contact: Option<i64>) -> Res<Letter> {
    let k = row(c, "SELECT * FROM companies WHERE id=?", params![co.id])?.ok_or("Firma nicht gefunden.")?;
    let s = |k: &Value, f: &str| k[f].as_str().unwrap_or("").to_string();
    let mut to = vec![];
    if let Some(r) = contact.map(|id| row(c, "SELECT * FROM contacts WHERE id=?", params![id])).transpose()?.flatten() {
        to = vec![s(&r, "name"), s(&r, "street"), format!("{} {}", s(&r, "zip"), s(&r, "city")).trim().to_string()];
        if s(&r, "country") != co.land.id() {
            to.push(s(&r, "country"));
        }
        if !s(&r, "vat_id").is_empty() {
            to.push(format!("{} {}", co.regeln().rechnung.uid_kunde, s(&r, "vat_id")));
        }
    }
    let iban: String = s(&k, "iban").chars().collect::<Vec<_>>().chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(" ");
    let w = &co.regeln().worte;
    let mut tax_line = vec![];
    if !s(&k, "tax_no").is_empty() && !w.steuernummer.is_empty() {
        tax_line.push(format!("{} {}", w.steuernummer, s(&k, "tax_no")));
    }
    if !s(&k, "vat_id").is_empty() {
        // Wer nicht steuerpflichtig ist, schreibt auch an seine Nummer keinen Hinweis auf die Steuer
        let (label, suffix) = if co.status() == "keine" { ("UID", "") } else { (w.uid, co.regeln().rechnung.uid_zusatz) };
        tax_line.push(format!("{label} {}{suffix}", s(&k, "vat_id")));
    }
    Ok(Letter {
        name: legal_name(co, &s(&k, "legal_form")),
        owner: s(&k, "owner"),
        street: s(&k, "street"),
        place: format!("{} {}", s(&k, "zip"), s(&k, "city")).trim().to_string(),
        contact: [s(&k, "email"), s(&k, "phone")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n"),
        tax_line: tax_line.join("\n"),
        bank_line: if iban.is_empty() { String::new() } else { format!("{}\n{} {iban}\n{}", s(&k, "bank_name"), if qrrechnung::ist_qr_iban(&iban) { "QR-IBAN" } else { "IBAN" }, if s(&k, "bic").is_empty() { String::new() } else { format!("BIC {}", s(&k, "bic")) }) },
        to,
        title: String::new(),
        facts: vec![],
        intro: String::new(),
        items: vec![],
        sums: vec![],
        outro: String::new(),
        stamp: String::new(),
        qr: None,
        zahlteil: None,
        logo: None,
    })
}

/// Hängt den Weg zum Bezahlen an: GiroCode oder Zahlteil. Fehlt für den Zahlteil etwas, liefert der Aufruf, was.
fn payment_part(c: &Connection, co: &Company, l: &mut Letter, contact: Option<i64>, amount: Cents, number: &str) -> Res<Vec<String>> {
    if co.land.kann("qrrechnung") {
        match qrrechnung::eigene(c, co, contact, amount, number)? {
            // Ohne Nummer gäbe es keine Referenz. Ein Entwurf zeigt deshalb nur, dass der Zahlteil noch kommt.
            Ok(q) if !number.is_empty() => l.zahlteil = Some(q),
            Ok(_) => {}
            Err(missing) => return Ok(missing),
        }
    } else {
        l.qr = girocode::own(c, co, amount, number)?;
    }
    Ok(vec![])
}

/// Zeichnet Rechnung, Angebot oder Stornorechnung. Das Logo kommt nur dazu, solange das Dokument neu entsteht.
fn render(c: &Connection, co: &Company, id: i64, mit_logo: bool) -> Res<Vec<u8>> {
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
    l.items = items.iter().enumerate().map(|(i, x)| [(i + 1).to_string(), x.text.clone(), format!("{} {}", qty(x.qty), x.unit).trim().to_string(), co.geld(x.price), co.geld(x.net())]).collect();
    let r = co.regeln();
    if mode == "regel" {
        l.sums.push(("Nettobetrag".into(), co.geld(t.net), false));
        let short = r.worte.steuer_kurz;
        for (rate, n, x) in &t.taxes {
            let base = if t.taxes.len() > 1 { format!(" auf {}", co.land.zahl(*n)) } else { String::new() };
            if *rate == Satz::NULL {
                l.sums.push((format!("steuerfrei, 0 % {short}{base}"), co.geld(0), false));
                continue;
            }
            l.sums.push((format!("{}{rate} % {short}{base}", r.rechnung.zuzueglich), co.geld(*x), false));
        }
    }
    l.sums.push((if s("kind") == "angebot" { "Angebotssumme" } else { "Rechnungsbetrag" }.into(), co.geld(t.gross), true));
    // Ohne Steuer verlangt § 14 UStG einen Hinweis auf die Befreiung. Gemischte Rechnungen gibt es nur in Deutschland.
    let free = r.rechnung.null_satz && mode == "regel" && t.taxes.iter().any(|x| x.0 == Satz::NULL && x.1 != 0);
    let note = match (free, t.taxes.len()) {
        (true, 1) => "Steuerfreie Leistung nach § 4 UStG.".into(),
        (true, _) => "Steuerfrei nach § 4 UStG sind die Positionen ohne Umsatzsteuer.".into(),
        _ => mode_note(co, &mode),
    };
    let mut notes = vec![note, s("outro")];
    if s("kind") == "rechnung" && t.gross > 0 {
        payment_part(c, co, &mut l, v["contact_id"].as_i64(), t.gross, &s("number"))?;
        if s("status") == "entwurf" && co.land.kann("qrrechnung") {
            notes.push("Entwurf ohne Zahlteil. Der Zahlteil entsteht beim Stellen der Rechnung.".into());
        }
    }
    l.outro = notes.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n\n");
    if mit_logo {
        l.logo = logo::bild(c, co.id)?;
    }
    Ok(pdf::letter(&l))
}

/// Das PDF einer Rechnung. Gestellte Dokumente kommen aus der Ablage und bleiben, wie sie verschickt wurden.
pub fn pdf_bytes(c: &Connection, co: &Company, id: i64) -> Res<Vec<u8>> {
    use rusqlite::OptionalExtension;
    let stored = c.query_row("SELECT f.bytes FROM invoices i JOIN files f ON f.id=i.file_id WHERE i.id=? AND i.company_id=?", params![id, co.id], |r| r.get(0)).optional().map_err(db::e)?;
    match stored {
        Some(b) => Ok(b),
        // Ein altes gestelltes Dokument ohne abgelegtes PDF hatte kein Logo und bekommt auch jetzt keins
        None => render(c, co, id, text(c, "SELECT status FROM invoices WHERE id=?", params![id])? == "entwurf"),
    }
}

/// Legt das PDF eines fertigen Dokuments unveränderlich ab.
fn freeze(c: &Connection, co: &Company, rec: &dyn Recognizer, id: i64, number: &str) -> Res<(i64, String)> {
    let bytes = render(c, co, id, true)?;
    let an = rec.analyze(&bytes, "application/pdf")?;
    let file = documents::store_file(c, co, &format!("{number}.pdf"), "application/pdf", &bytes, &an)?;
    exec(c, "UPDATE invoices SET file_id=? WHERE id=?", params![file, id])?;
    Ok((file, an.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")))
}

/// Positionen der Buchung aus den Steuersätzen der Rechnung.
fn revenue_splits(co: &Company, items: &[Item], mode: &str, day: &str) -> Res<Vec<Split>> {
    let (f, r) = (fall(co, mode)?, co.regeln());
    let choice = r.rechnung.konten;
    let mut out = vec![];
    for (rate, net, tax) in totals(items, mode).taxes.into_iter().filter(|t| t.1 != 0) {
        let code = match (f.schluessel, rate) {
            ("", Satz::NULL) => r.befreit,
            // Mit Saldosteuersatz steht die Steuer auf der Rechnung, aber nicht in der Buchung
            ("", _) => co.adapt(co.land.umsatzsteuer(rate, day), day),
            (code, _) => code,
        };
        let usual = match (f.konto, choice.first()) {
            ("", Some(first)) => first.0,
            ("", None) if rate == Satz::NULL => "erloese_frei",
            ("", None) => r.konten.iter().find(|a| a.auto == code && a.key.starts_with("erloese")).map_or("erloese", |a| a.key),
            (key, _) => key,
        };
        // Netto je Erlöskonto. Die Steuer verteilt sich im selben Verhältnis, der Rest geht an die letzte Zeile.
        let mut parts: Vec<(&str, Cents)> = vec![];
        for i in items.iter().filter(|i| mode != "regel" || i.rate == rate) {
            let key = choice.iter().map(|k| k.0).find(|k| *k == i.konto).unwrap_or(usual);
            match parts.iter_mut().find(|p| p.0 == key) {
                Some(p) => p.1 += i.net(),
                None => parts.push((key, i.net())),
            }
        }
        parts.retain(|p| p.1 != 0);
        // Ein Nachlass auf einem anderen Konto ergäbe eine negative Zeile. Dann läuft alles auf das Konto mit dem größten Anteil.
        if parts.iter().any(|p| p.1.signum() != net.signum()) {
            let main = parts.iter().max_by_key(|p| p.1).map_or(usual, |p| p.0);
            parts = vec![(main, net)];
        }
        let (n, mut rest) = (parts.len(), tax);
        for (k, (key, part)) in parts.into_iter().enumerate() {
            let t = if k + 1 == n { rest } else { money::share(tax, part, net) };
            rest -= t;
            out.push(Split { account: co.acc(key), tax: code.into(), gross: part + t, text: String::new() });
        }
    }
    Ok(out)
}

/// Prüft eine Rechnung vor dem Stellen: was fehlt und was der Mensch ausdrücklich bestätigen muss
pub fn check(c: &Connection, co: &Company, id: i64) -> Res<Pruefung> {
    let v = row(c, "SELECT * FROM invoices WHERE id=? AND company_id=?", params![id, co.id])?.ok_or("Rechnung nicht gefunden.")?;
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let contact = v["contact_id"].as_i64().ok_or("Bitte wähle einen Kunden.")?;
    let k = row(c, "SELECT name, street, city, vat_id FROM contacts WHERE id=? AND company_id=?", params![contact, co.id])?.ok_or("Bitte wähle einen Kunden.")?;
    let own = row(c, "SELECT street, city, tax_no, vat_id FROM companies WHERE id=?", params![co.id])?.unwrap_or_default();
    let items: Vec<Item> = serde_json::from_value(v["items"].clone()).unwrap_or_default();
    let (mode, offer, gross, date) = (s("tax_mode"), s("kind") == "angebot", v["gross"].as_i64().unwrap_or(0), s("date"));
    let mut p = Pruefung::default();
    p.fehlt(items.is_empty() || items.iter().any(|i| i.text.trim().is_empty() || i.qty == 0), "Jede Position braucht eine Beschreibung und eine Menge.");
    p.fehlt(gross <= 0, "Der Rechnungsbetrag muss größer als 0 sein.");
    if let Err(m) = check_mode(co, &mode) {
        p.fehlt(true, m);
    }
    let t = |v: &Value, k: &str| v[k].as_str().unwrap_or("").trim().to_string();
    let date_ok = db::valid_date(&date);
    let a = Angaben {
        fall: mode.clone(), status: co.status(), angebot: offer, brutto: gross, kunde: t(&k, "name"), kunde_strasse: t(&k, "street"), kunde_ort: t(&k, "city"), kunde_uid: t(&k, "vat_id"), datum_ok: date_ok, leistung: s("service_date"),
        strasse: t(&own, "street"), ort: t(&own, "city"), steuernummer: t(&own, "tax_no"), uid: t(&own, "vat_id"),
        jahresumsatz: if date_ok && !offer { crate::auswertung_ch::jahresumsatz(c, co, &format!("{}-12-31", &date[..4]))? } else { 0 },
    };
    (co.regeln().rechnung.pruefen)(&a, &mut p);
    if mode == "regel" && date_ok {
        let service = s("service_date");
        let day = rate_day(&service, &date);
        for i in &items {
            let name = i.text.lines().next().unwrap_or("").to_string();
            p.fehlt(i.rate == Satz::NULL && !co.regeln().rechnung.null_satz, format!("Die Position „{name}“ hat keinen Steuersatz. Wähle einen."));
            p.fehlt(i.rate != Satz::NULL && co.land.umsatzsteuer(i.rate, day) == "OHNE", format!("Am {} gelten {} %. Die Position „{name}“ hat {} %. Prüfe Leistungsdatum und Satz.", de(day), co.land.saetze_text(day), i.rate));
        }
    }
    if co.land.kann("qrrechnung") && !offer && gross > 0 {
        if let Err(missing) = qrrechnung::eigene(c, co, Some(contact), gross, "")? {
            p.frage(true, "zahlteil", format!("Die Rechnung bekommt keinen Zahlteil. {} Ohne Zahlteil überweist der Kunde von Hand.", missing.join(" ")));
        }
    }
    Ok(p)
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
    issue_with(c, co, rec, id, &[])
}

/// `confirmed` nennt die Fragen aus `check`, die der Mensch bestätigt hat. Ohne Bestätigung bleibt es beim Entwurf.
pub fn issue_with(c: &Connection, co: &Company, rec: &dyn Recognizer, id: i64, confirmed: &[String]) -> Res<Value> {
    co.land.braucht("rechnungen")?;
    let v = row(c, "SELECT * FROM invoices WHERE id=? AND company_id=?", params![id, co.id])?.ok_or("Rechnung nicht gefunden.")?;
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    if s("status") != "entwurf" {
        return Err("Diese Rechnung ist schon gestellt.".into());
    }
    let p = check(c, co, id)?;
    if let Some(m) = p.fehlt.into_iter().next() {
        return Err(m);
    }
    if let Some(f) = p.fragen.into_iter().find(|f| !confirmed.iter().any(|x| x == f.id)) {
        return Err(f.text);
    }
    let contact = v["contact_id"].as_i64().ok_or("Bitte wähle einen Kunden.")?;
    let items: Vec<Item> = serde_json::from_value(v["items"].clone()).unwrap_or_default();
    let offer = s("kind") == "angebot";
    let mode = s("tax_mode");
    if !offer {
        db::check_open_period(co, &s("date"))?;
    }
    let number = next_number(c, co, offer, &s("date"))?;
    exec(c, "UPDATE invoices SET number=?, status='gestellt' WHERE id=?", params![number, id])?;
    let customer = text(c, "SELECT name FROM contacts WHERE id=?", params![contact])?;
    let (file, full_text) = freeze(c, co, rec, id, &number)?;
    if offer {
        audit(c, co.id, "erstellt", "rechnung", id, &format!("Angebot {number} für {customer} erstellt"), Value::Null)?;
        return get(c, co, id);
    }
    let gross = v["gross"].as_i64().unwrap_or(0);
    let splits = revenue_splits(co, &items, &mode, rate_day(&s("service_date"), &s("date")))?;
    let mut rates: Vec<String> = totals(&items, &mode).taxes.iter().map(|t| t.0.text()).collect();
    rates.dedup();
    let pay_ref = if co.land.kann("qrrechnung") { qrrechnung::eigene_referenz(&co.iban, &number) } else { String::new() };
    exec(
        c,
        "INSERT INTO documents(company_id, file_id, direction, status, contact_id, partner, number, doc_date, service_date, due_date, gross, tax_amount, tax_rate, read_method, full_text, positions_json, invoice_id, created, booked_at, pay_ref)
         VALUES(?,?,'ausgang','gebucht',?,?,?,?,?,?,?,?,?,'Eigene Rechnung',?,?,?,?,?,?)",
        params![co.id, file, contact, customer, number, s("date"), s("service_date"), s("due_date"), gross, v["tax"].as_i64(), rates.join("+"), full_text, json!(splits).to_string(), id, db::now(), db::now(), pay_ref],
    )?;
    let doc = c.last_insert_rowid();
    let personal = db::personal_account(c, co, contact, "ausgang")?;
    let lines = posting::build(&co.chart, &Posting { counter: personal.clone(), counter_side: Side::Soll, splits })?;
    let entry = db::insert_entry(c, co, &NewEntry { date: &s("date"), kind: "rechnung", text: &customer, reference: &number, counter: &personal, document_id: Some(doc), contact_id: Some(contact), open_item: true, ..Default::default() }, &lines)?;
    exec(c, "UPDATE documents SET entry_id=? WHERE id=?", params![entry, doc])?;
    exec(c, "UPDATE invoices SET document_id=? WHERE id=?", params![doc, id])?;
    audit(c, co.id, "gestellt", "rechnung", id, &format!("Rechnung {number} an {customer} über {} gestellt und gebucht", co.geld(gross)), Value::Null)?;
    // Sind alle Angaben da, liegt die E-Rechnung gleich bereit. Fehlt etwas oder gibt es sie im Land nicht, bleibt die Rechnung trotzdem gültig.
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
    if check_mode(co, was).is_err() {
        n["tax_mode"] = json!(now);
        if now == "regel" {
            let normal = co.land.saetze_am(&today).first().copied().unwrap_or_default();
            n["items"].as_array_mut().into_iter().flatten().for_each(|i| i["rate"] = json!(normal));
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

/// Was zu einer Mahnung dazukommen kann. Beides steht nur im Schreiben und wird nicht gebucht.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Extra {
    pub zins: bool,
    pub gebuehr: Cents,
}

/// Verzugszins bis heute, für die Vorschau vor der Mahnung
pub fn interest(c: &Connection, co: &Company, id: i64) -> Res<Value> {
    let v = get(c, co, id)?;
    let (due, today, open) = (v["due_date"].as_str().unwrap_or(""), db::today(), v["open"].as_i64().unwrap_or(0));
    let m = co.regeln().rechnung.mahnung.as_ref().ok_or("Verzugszins rechnet die App für dieses Land nicht.")?;
    let rate = m.satz_am(&today).map(|z| co.land.zahl(z).trim_end_matches('0').trim_end_matches([',', '.']).to_string());
    Ok(json!({ "zins": if due.is_empty() { 0 } else { m.zins(open, due, &today) }, "satz": rate, "offen": open, "ab": due }))
}

/// Nächste Mahnstufe als PDF. Der dritte Wert nennt, was für den Zahlteil fehlt.
pub fn dun(c: &Connection, co: &Company, id: i64, extra: &Extra) -> Res<(String, Vec<u8>, Vec<String>)> {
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
    let (mut zins, mut gebuehr, mut fee_name) = (0, 0, "");
    if let Some(m) = &co.regeln().rechnung.mahnung {
        if !(0..=1_000_000).contains(&extra.gebuehr) {
            return Err("Diese Gebühr ist kein sinnvoller Betrag.".into());
        }
        (zins, gebuehr, fee_name) = (if extra.zins { m.zins(open, &due, &today) } else { 0 }, extra.gebuehr, m.gebuehr_name);
    }
    let total = open + zins + gebuehr;
    l.sums = vec![("Rechnungsbetrag".into(), co.geld(v["gross"].as_i64().unwrap_or(0)), false), ("Noch offen".into(), co.geld(open), total == open)];
    if zins > 0 {
        l.sums.push((format!("Verzugszins seit {}", de(&due)), co.geld(zins), false));
    }
    if gebuehr > 0 {
        l.sums.push((fee_name.into(), co.geld(gebuehr), false));
    }
    if total != open {
        l.sums.push(("Zu zahlen".into(), co.geld(total), true));
    }
    l.logo = logo::bild(c, co.id)?;
    let missing = payment_part(c, co, &mut l, v["contact_id"].as_i64(), total, &number)?;
    l.outro = "Falls sich Ihre Zahlung mit diesem Schreiben überschnitten hat, betrachten Sie es bitte als erledigt.".into();
    exec(c, "UPDATE invoices SET dunning_level=?, dunning_date=? WHERE id=?", params![(level + 1).min(3) as i64, today, id])?;
    audit(c, co.id, "gemahnt", "rechnung", id, &format!("{} zu {number} erstellt", LEVELS[level]), Value::Null)?;
    Ok((format!("{} {number}.pdf", LEVELS[level]), pdf::letter(&l), missing))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summen_je_steuersatz() {
        let it = |qty, price, rate: i64| Item { text: "x".into(), qty, unit: String::new(), price, rate: rate.into(), konto: String::new() };
        let t = totals(&[it(1500, 8000, 19), it(1000, 333, 19), it(3000, 1000, 7)], "regel");
        assert_eq!(t.net, 12000 + 333 + 3000);
        assert_eq!(t.taxes, vec![(19.into(), 12333, 2343), (7.into(), 3000, 210)]);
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
