//! Kontoauszüge lesen: CSV in den gängigen deutschen Varianten und CAMT.053.
use crate::{
    db::{self, audit, exec, int, norm, Company, Res},
    extract, matching,
    money::{self, Cents},
    qrrechnung,
};
use regex::Regex;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, sync::LazyLock};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawTx {
    pub date: String,
    pub value_date: String,
    pub amount: Cents,
    pub name: String,
    pub iban: String,
    pub purpose: String,
    /// QR-Referenz oder Creditor Reference mit gültiger Prüfziffer, nur aus CAMT
    pub reference: String,
}

/// Spaltennummern einer CSV-Datei
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Mapping {
    pub date: Option<usize>,
    pub value_date: Option<usize>,
    pub amount: Option<usize>,
    pub debit: Option<usize>,
    pub credit: Option<usize>,
    pub sign: Option<usize>,
    pub name: Option<usize>,
    pub iban: Option<usize>,
    pub purpose: Option<usize>,
}

pub struct Table {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// UTF-8 oder Windows-1252, wie Banken es eben liefern.
pub fn decode(bytes: &[u8]) -> String {
    let b = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => b
            .iter()
            .map(|&x| match x {
                0x80 => '€',
                0x84 => '„',
                0x85 => '…',
                0x91 => '‘',
                0x92 => '’',
                0x93 => '“',
                0x94 => '”',
                0x96 => '–',
                0x97 => '—',
                _ => x as char,
            })
            .collect(),
    }
}

pub(crate) fn parse_csv(text: &str, sep: char) -> Vec<Vec<String>> {
    let mut out = vec![];
    let mut line: Vec<String> = vec![];
    let mut cell = String::new();
    let mut quoted = false;
    let mut it = text.chars().peekable();
    while let Some(ch) = it.next() {
        match ch {
            '"' if quoted && it.peek() == Some(&'"') => {
                cell.push('"');
                it.next();
            }
            '"' if quoted => quoted = false,
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = true;
            }
            c if c == sep && !quoted => line.push(std::mem::take(&mut cell).trim().to_string()),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                line.push(std::mem::take(&mut cell).trim().to_string());
                out.push(std::mem::take(&mut line));
            }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !line.is_empty() {
        line.push(cell.trim().to_string());
        out.push(line);
    }
    out
}

const DATE: &[&str] = &["buchungstag", "buchungsdatum", "buchung", "datum", "date"];
const VALUE: &[&str] = &["valutadatum", "valuta", "wertstellung", "wertstellungsdatum"];
const AMOUNT: &[&str] = &["betrag", "betrageur", "umsatz", "umsatzineur", "betragineur", "amount", "wert"];
const DEBIT: &[&str] = &["soll", "belastung", "ausgang", "lastschriftbetrag", "lastschriftinchf"];
const CREDIT: &[&str] = &["haben", "gutschrift", "eingang"];
const SIGN: &[&str] = &["sollhaben", "shkennzeichen", "sollhabenkennzeichen", "kennzeichen"];
const NAME: &[&str] = &[
    "namezahlungsbeteiligter", "auftraggeberempfänger", "empfängerauftraggeber", "beguenstigterzahlungspflichtiger", "begünstigterzahlungspflichtiger",
    "zahlungsempfängerin", "zahlungsempfänger", "zahlungspflichtiger", "empfänger", "auftraggeber", "name", "gegenseite", "partnername",
];
const IBANS: &[&str] = &["ibanzahlungsbeteiligter", "kontonummeriban", "ibanempfänger", "gegeniban", "iban", "kontonummer", "partneriban"];
const PURPOSE: &[&str] = &["verwendungszweck", "zweck", "buchungstext", "vorgangverwendungszweck", "beschreibung", "buchungsdetails", "avisierungstext"];

pub(crate) fn find(header: &[String], names: &[&str]) -> Option<usize> {
    find_by(header, names, true)
}

/// `loose` lässt auch Überschriften gelten, die mit einem der Namen nur beginnen
pub(crate) fn find_by(header: &[String], names: &[&str], loose: bool) -> Option<usize> {
    let fold = |s: &str| s.replace('ä', "ae").replace('ö', "oe").replace('ü', "ue").replace('ß', "ss");
    let h: Vec<String> = header.iter().map(|x| fold(&norm(x))).collect();
    let names: Vec<String> = names.iter().map(|n| fold(n)).collect();
    names
        .iter()
        .find_map(|n| h.iter().position(|x| x == n))
        .or_else(|| names.iter().filter(|n| loose && n.len() > 5).find_map(|n| h.iter().position(|x| x.starts_with(n))))
}

pub fn detect(header: &[String]) -> Mapping {
    let debit = find(header, DEBIT);
    let credit = find(header, CREDIT);
    let both = debit.is_some() && credit.is_some();
    Mapping {
        date: find(header, DATE),
        value_date: find(header, VALUE),
        amount: find(header, AMOUNT),
        debit: debit.filter(|_| both),
        credit: credit.filter(|_| both),
        sign: find(header, SIGN),
        name: find(header, NAME),
        iban: find(header, IBANS),
        purpose: find(header, PURPOSE),
    }
}

impl Mapping {
    pub fn complete(&self) -> bool {
        self.date.is_some() && (self.amount.is_some() || (self.debit.is_some() && self.credit.is_some()))
    }
}

/// Sucht Trennzeichen und Kopfzeile. Viele Banken setzen Kontoinfos davor.
pub fn read_table(text: &str) -> Res<Table> {
    let mut best: Option<(usize, Table)> = None;
    for sep in [';', ',', '\t'] {
        let all = parse_csv(text, sep);
        for (i, r) in all.iter().take(30).enumerate() {
            let m = detect(r);
            let n = [m.date, m.amount.or(m.debit), m.name, m.purpose, m.iban].iter().flatten().count();
            if r.len() >= 3 && n >= 2 && best.as_ref().is_none_or(|b| n > b.0) {
                let w = r.len();
                let rows = all[i + 1..].iter().filter(|x| x.len() + 1 >= w && x.iter().any(|c| !c.is_empty())).cloned().collect();
                best = Some((n, Table { header: r.clone(), rows }));
            }
        }
    }
    if let Some((_, t)) = best {
        return Ok(t);
    }
    // Unbekannter Aufbau: erste breite Zeile als Kopf nehmen, die Zuordnung macht der Mensch
    [';', ',', '\t']
        .iter()
        .filter_map(|s| {
            let mut all = parse_csv(text, *s);
            let i = all.iter().position(|r| r.len() >= 3)?;
            let rows = all.split_off(i + 1);
            Some(Table { header: all.pop()?, rows })
        })
        .max_by_key(|t| t.header.len())
        .ok_or_else(|| "In der Datei stecken keine Spalten. Ist das ein Kontoauszug als CSV?".into())
}

fn date(s: &str) -> Option<String> {
    extract::dates_in(s).first().map(|d| d.0.clone())
}

/// Liefert die Umsätze und die Zahl der Zeilen, die sich nicht lesen ließen.
pub fn from_table(t: &Table, m: &Mapping) -> (Vec<RawTx>, usize) {
    let mut out = vec![];
    let mut bad = 0;
    for r in &t.rows {
        let g = |i: Option<usize>| i.and_then(|i| r.get(i)).map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
        let amount = if m.amount.is_some() {
            let minus = matches!(g(m.sign).to_uppercase().as_str(), "S" | "SOLL" | "D");
            money::parse(&g(m.amount)).map(|v| if minus { -v.abs() } else { v })
        } else {
            let (d, c) = (money::parse(&g(m.debit)).unwrap_or(0), money::parse(&g(m.credit)).unwrap_or(0));
            if d == 0 && c == 0 { None } else { Some(c.abs() - d.abs()) }
        };
        match (date(&g(m.date)), amount) {
            (Some(_), Some(0)) => {}
            (Some(d), Some(a)) => out.push(RawTx {
                value_date: date(&g(m.value_date)).unwrap_or_else(|| d.clone()),
                date: d,
                amount: a,
                name: g(m.name),
                iban: g(m.iban).replace(' ', ""),
                purpose: g(m.purpose),
                reference: String::new(),
            }),
            _ => bad += 1,
        }
    }
    (out, bad)
}

pub struct Camt {
    pub iban: String,
    pub txs: Vec<RawTx>,
    pub pending: usize,
}

type Node<'a, 'b> = roxmltree::Node<'a, 'b>;

fn child<'a, 'b>(n: Node<'a, 'b>, name: &str) -> Option<Node<'a, 'b>> {
    n.children().find(|c| c.tag_name().name() == name)
}
fn path<'a, 'b>(n: Node<'a, 'b>, p: &str) -> Option<Node<'a, 'b>> {
    p.split('/').try_fold(n, |n, s| child(n, s))
}
fn txt(n: Node, p: &str) -> String {
    path(n, p).and_then(|x| x.text()).unwrap_or("").trim().to_string()
}
fn sign_of(n: Node) -> Option<i64> {
    match txt(n, "CdtDbtInd").as_str() {
        "DBIT" => Some(-1),
        "CRDT" => Some(1),
        _ => None,
    }
}
/// CAMT schreibt Punkt als Dezimalzeichen, auch mit einer Nachkommastelle. Beträge in fremder Währung liefern nichts.
fn camt_amount(n: Node, sign: i64, currency: &str) -> Option<Cents> {
    let a = child(n, "Amt")?;
    if a.attribute("Ccy").is_some_and(|c| c != currency) {
        return None;
    }
    let t = a.text()?.trim();
    let (w, f) = t.split_once('.').unwrap_or((t, ""));
    let f = format!("{f:0<2}");
    Some(sign * (w.parse::<i64>().ok()? * 100 + f.get(..2)?.parse::<i64>().ok()?))
}

/// Eine Firma, eine Währung: Einen fremden Auszug liest die App nicht ein, statt seine Beträge als eigene zu buchen.
fn foreign(currency: &str, own: &str) -> String {
    format!("Der Kontoauszug lautet auf {currency}, die Bücher dieser Firma auf {own}. Auszüge in fremder Währung liest die App nicht ein, sonst stünden falsche Beträge in den Büchern.")
}

const CURRENCIES: &str = "EUR|CHF|USD|GBP|SEK|NOK|DKK|PLN|CZK|HUF|JPY";
static HEAD_CURRENCY: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r#"(?i:währung|waehrung|currency)["':;,\s]{{1,6}}({CURRENCIES})\b"#)).unwrap());

/// Fremde Währung in einer Tabelle: aus der Spalte „Währung“ einer Zeile
pub(crate) fn row_currency(header: &[String], row: &[String], own: &str) -> Option<String> {
    let i = header.iter().position(|h| ["währung", "waehrung", "currency", "kontowährung", "kontowaehrung", "whg"].contains(&norm(h).as_str()))?;
    row.get(i).map(|v| v.trim().to_uppercase()).filter(|v| !v.is_empty() && v != own && !(v == "€" && own == "EUR"))
}

/// Fremde Währung in der Überschrift einer Betragsspalte: „Betrag EUR“, „Gutschrift in CHF“
pub(crate) fn head_currency(head: &str, own: &str) -> Option<String> {
    let found = head.split(|c: char| !c.is_alphanumeric()).find(|w| w.len() == 3 && CURRENCIES.split('|').any(|c| c == *w)).or(head.contains('€').then_some("EUR"))?;
    (found != own).then(|| found.to_string())
}

/// Lehnt eine Tabelle ab, die an irgendeiner Stelle eine fremde Währung nennt
fn check_currency(text: &str, t: &Table, m: &Mapping, own: &str) -> Res<()> {
    let columns = [m.amount, m.debit, m.credit].into_iter().flatten().filter_map(|i| t.header.get(i)).find_map(|h| head_currency(h, own));
    let above = || {
        let first = text.lines().take_while(|l| !t.header.iter().filter(|h| !h.is_empty()).all(|h| l.contains(h.as_str()))).take(30).collect::<Vec<_>>().join("\n");
        HEAD_CURRENCY.captures(&first).map(|c| c[1].to_uppercase()).filter(|c| c != own)
    };
    match columns.or_else(|| t.rows.iter().find_map(|r| row_currency(&t.header, r, own))).or_else(above) {
        Some(c) => Err(foreign(&c, own)),
        None => Ok(()),
    }
}

pub fn parse_camt(text: &str) -> Res<Camt> {
    read_camt(text, "EUR")
}

/// Liest einen Auszug, der auf die Währung `own` lautet
pub fn read_camt(text: &str, own: &str) -> Res<Camt> {
    let doc = roxmltree::Document::parse(text).map_err(|_| "Die XML-Datei ist beschädigt.".to_string())?;
    let stmts: Vec<_> = doc.descendants().filter(|n| matches!(n.tag_name().name(), "Stmt" | "Rpt")).collect();
    if stmts.is_empty() {
        return Err("Das ist kein CAMT.053-Kontoauszug.".into());
    }
    let mut out = Camt { iban: String::new(), txs: vec![], pending: 0 };
    for s in stmts {
        let account = txt(s, "Acct/Ccy");
        if !account.is_empty() && account != own {
            return Err(foreign(&account, own));
        }
        let iban = txt(s, "Acct/Id/IBAN");
        if out.iban.is_empty() {
            out.iban = iban;
        } else if !iban.is_empty() && iban != out.iban {
            return Err("Die Datei enthält Auszüge für mehrere Konten. Bitte je Konto eine Datei importieren.".into());
        }
        for n in s.children().filter(|n| n.tag_name().name() == "Ntry") {
            let mut status = txt(n, "Sts/Cd");
            if status.is_empty() {
                status = txt(n, "Sts");
            }
            if status == "PDNG" || status == "INFO" {
                out.pending += 1;
                continue;
            }
            let sign = sign_of(n).unwrap_or(1);
            let day = |p: &str| {
                let d = txt(n, &format!("{p}/Dt"));
                if d.is_empty() { txt(n, &format!("{p}/DtTm")).chars().take(10).collect() } else { d }
            };
            let value = day("ValDt");
            let booked = Some(day("BookgDt")).filter(|d| !d.is_empty()).unwrap_or_else(|| value.clone());
            let total = camt_amount(n, sign, own).ok_or_else(|| match child(n, "Amt").and_then(|a| a.attribute("Ccy")).filter(|c| *c != own) {
                Some(c) => foreign(c, own),
                None => "Im Auszug ist ein Betrag nicht lesbar.".to_string(),
            })?;
            let details: Vec<Node> = n
                .children()
                .filter(|x| x.tag_name().name() == "NtryDtls")
                .flat_map(|d| d.children().filter(|x| x.tag_name().name() == "TxDtls"))
                .collect();
            let read = |d: Option<Node>, amount: Cents| {
                let mut t = RawTx { date: booked.clone(), value_date: value.clone(), amount, ..Default::default() };
                if let Some(d) = d {
                    // Bei Geldeingang interessiert der Zahler, bei Ausgang der Empfänger
                    let who = if amount < 0 { "Cdtr" } else { "Dbtr" };
                    let get = |p: &str| child(d, "RltdPties").map(|r| txt(r, p)).unwrap_or_default();
                    t.name = [get(&format!("{who}/Nm")), get(&format!("{who}/Pty/Nm"))].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
                    t.iban = get(&format!("{who}Acct/Id/IBAN"));
                    if let Some(r) = child(d, "RmtInf") {
                        let parts: Vec<&str> = r.descendants().filter(|x| matches!(x.tag_name().name(), "Ustrd" | "Ref")).filter_map(|x| x.text()).map(str::trim).collect();
                        t.purpose = parts.join(" ");
                        // Nennt eine Zahlung mehrere Rechnungen, gibt es keine eindeutige Referenz
                        let refs: HashSet<String> = r.descendants().filter(|x| x.tag_name().name() == "CdtrRefInf").map(|x| txt(x, "Ref").replace(' ', "").to_uppercase()).filter(|x| qrrechnung::referenz_ok(x)).collect();
                        if refs.len() == 1 {
                            t.reference = refs.into_iter().next().unwrap_or_default();
                        }
                    }
                }
                if t.purpose.is_empty() {
                    t.purpose = txt(n, "AddtlNtryInf");
                }
                t
            };
            let parts: Vec<Option<Cents>> = details
                .iter()
                .map(|d| {
                    let s = sign_of(*d).unwrap_or(sign);
                    camt_amount(*d, s, own).or_else(|| path(*d, "AmtDtls/TxAmt").and_then(|a| camt_amount(a, s, own)))
                })
                .collect();
            // Sammelbuchung nur aufteilen, wenn die Einzelbeträge den Gesamtbetrag ergeben
            if details.len() > 1 && parts.iter().all(|p| p.is_some()) && parts.iter().flatten().sum::<i64>() == total {
                for (d, p) in details.iter().zip(&parts) {
                    out.txs.push(read(Some(*d), p.unwrap_or(0)));
                }
            } else {
                out.txs.push(read(details.first().copied(), total));
            }
        }
    }
    if out.txs.iter().any(|t| !db::valid_date(&t.date)) {
        return Err("Im Auszug fehlen Buchungsdaten.".into());
    }
    Ok(out)
}

fn is_xml(t: &str) -> bool {
    t.trim_start().starts_with('<')
}

/// Vorschau vor dem Import, mit erkannter Spaltenzuordnung.
pub fn preview(c: &Connection, co: &Company, bytes: &[u8], mapping: Option<Mapping>) -> Res<Value> {
    let text = decode(bytes);
    let banks = matching::bank_accounts(c, co)?;
    let show = |t: &[RawTx]| t.iter().take(8).map(|t| json!({ "date": t.date, "amount": t.amount, "name": t.name, "purpose": t.purpose })).collect::<Vec<_>>();
    let sum = |t: &[RawTx]| t.iter().map(|t| t.amount).sum::<i64>();
    let own = co.regeln().waehrung;
    if is_xml(&text) {
        let k = read_camt(&text, own)?;
        let bank = banks.iter().find(|b| !k.iban.is_empty() && b["iban"] == k.iban.as_str()).map(|b| b["id"].clone());
        return Ok(json!({ "format": "CAMT.053", "iban": k.iban, "bank_id": bank, "count": k.txs.len(), "pending": k.pending, "unreadable": 0,
            "sum": sum(&k.txs), "sample": show(&k.txs), "complete": true }));
    }
    let t = read_table(&text)?;
    let m = mapping.unwrap_or_else(|| detect(&t.header));
    check_currency(&text, &t, &m, own)?;
    let (txs, bad) = if m.complete() { from_table(&t, &m) } else { (vec![], t.rows.len()) };
    // Die eigene IBAN steht oft in den Zeilen über der Tabelle
    let mut head = text.lines().take(12).collect::<Vec<_>>().join(" ").replace(' ', "");
    // Bei einer Umbuchung nennt die Datei auch die IBAN des anderen eigenen Kontos. In der Spalte der Gegenseite zählt sie nicht,
    // außer dort steht in jeder Zeile dieselbe: Dann ist es die Spalte mit dem eigenen Konto.
    let gegen: Vec<String> = m.iban.map(|i| t.rows.iter().filter_map(|r| r.get(i)).map(|x| x.replace(' ', "")).filter(|x| !x.is_empty()).collect()).unwrap_or_default();
    if gegen.len() < 2 || gegen.iter().any(|x| *x != gegen[0]) {
        for x in gegen.iter().take(12) {
            head = head.replacen(x, "", 1);
        }
    }
    let bank = banks.iter().filter_map(|b| Some((head.find(b["iban"].as_str().filter(|i| !i.is_empty())?)?, b["id"].clone()))).min_by_key(|x| x.0).map(|x| x.1);
    Ok(json!({ "format": "CSV", "bank_id": bank, "count": txs.len(), "unreadable": bad, "pending": 0, "sum": sum(&txs), "sample": show(&txs),
        "header": t.header, "rows": t.rows.iter().take(3).collect::<Vec<_>>(), "mapping": m, "complete": m.complete() }))
}

/// Nur ein klarer Widerspruch macht zwei sonst gleiche Umsätze verschieden. Nicht jede Bank liefert Name und IBAN.
fn same_party(a: (&str, &str), b: (&str, &str)) -> bool {
    let (ia, ib) = (a.1.replace(' ', ""), b.1.replace(' ', ""));
    if !ia.is_empty() && !ib.is_empty() {
        return ia == ib;
    }
    let (na, nb) = (norm(a.0), norm(b.0));
    na.is_empty() || nb.is_empty() || na.contains(&nb) || nb.contains(&na)
}

pub fn import(c: &Connection, co: &Company, bank: i64, name: &str, bytes: &[u8], mapping: Option<Mapping>) -> Res<Value> {
    let b = db::row(c, "SELECT id, iban, name FROM bank_accounts WHERE id=? AND company_id=?", params![bank, co.id])?.ok_or("Bitte wähle ein Bankkonto.")?;
    let text = decode(bytes);
    let (format, txs) = if is_xml(&text) {
        let k = read_camt(&text, co.regeln().waehrung)?;
        let own = b["iban"].as_str().unwrap_or("").replace(' ', "");
        if !own.is_empty() && !k.iban.is_empty() && own != k.iban {
            return Err(format!("Der Auszug gehört zu {}, nicht zu „{}“.", k.iban, b["name"].as_str().unwrap_or("")));
        }
        ("CAMT.053", k.txs)
    } else {
        let t = read_table(&text)?;
        let m = mapping.unwrap_or_else(|| detect(&t.header));
        if !m.complete() {
            return Err("Datum und Betrag sind noch keiner Spalte zugeordnet.".into());
        }
        check_currency(&text, &t, &m, co.regeln().waehrung)?;
        ("CSV", from_table(&t, &m).0)
    };
    if txs.is_empty() {
        return Err("In der Datei stehen keine Umsätze.".into());
    }
    exec(c, "INSERT INTO imports(company_id, bank_id, name, format, added, duplicates, created) VALUES(?,?,?,?,0,0,?)", params![co.id, bank, name, format, db::now()])?;
    let imp = c.last_insert_rowid();
    // Jeder vorhandene Umsatz zählt nur einmal als Dublette. Zwei gleiche Umsätze in einer Datei bleiben so beide erhalten.
    let mut used: HashSet<i64> = HashSet::new();
    let (mut added, mut dup) = (0, 0);
    for t in &txs {
        let known = db::rows(c, "SELECT id, name, iban, purpose, takeover_id FROM transactions WHERE company_id=? AND bank_id=? AND date=? AND amount=? AND (import_id IS NULL OR import_id<>?) ORDER BY name=? DESC, id", params![co.id, bank, t.date, t.amount, imp, t.name])?;
        let hit = known.iter().find(|r| {
            let s = |k: &str| r[k].as_str().unwrap_or("");
            // Aus einem anderen Programm übernommene Zahlungen tragen einen anderen Text. Dort zählen Tag und Betrag.
            let taken = r["takeover_id"].is_number();
            !used.contains(&r["id"].as_i64().unwrap_or(0)) && (taken || norm(s("purpose")) == norm(&t.purpose) && same_party((s("name"), s("iban")), (&t.name, &t.iban)))
        });
        if let Some(r) = hit {
            used.insert(r["id"].as_i64().unwrap_or(0));
            dup += 1;
            continue;
        }
        let base = format!("{}|{}|{}|{}|{}", t.date, t.amount, norm(&t.purpose), norm(&t.name), t.iban);
        let mut n = 1;
        let hash = loop {
            let h: String = Sha256::digest(format!("{base}|{n}").as_bytes()).iter().take(16).map(|b| format!("{b:02x}")).collect();
            if int(c, "SELECT COUNT(*) FROM transactions WHERE company_id=? AND bank_id=? AND hash=?", params![co.id, bank, h])? == 0 {
                break h;
            }
            n += 1;
        };
        exec(
            c,
            "INSERT INTO transactions(company_id, bank_id, import_id, date, value_date, amount, name, iban, purpose, hash, reference) VALUES(?,?,?,?,?,?,?,?,?,?,?)",
            params![co.id, bank, imp, t.date, t.value_date, t.amount, t.name, t.iban, t.purpose, hash, t.reference],
        )?;
        added += 1;
    }
    exec(c, "UPDATE imports SET added=?, duplicates=? WHERE id=?", params![added, dup, imp])?;
    audit(c, co.id, "importiert", "kontoauszug", imp, &format!("Kontoauszug „{name}“ importiert: {added} neu, {dup} schon vorhanden"), json!({ "format": format }))?;
    matching::auto_match(c, co)?;
    let count = |status: &str| int(c, "SELECT COUNT(*) FROM transactions WHERE import_id=? AND status=?", params![imp, status]);
    Ok(json!({ "added": added, "duplicates": dup, "matched": count("erledigt")?, "open": count("offen")? }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_mit_vorspann_und_anfuehrungszeichen() {
        let t = read_table("Konto;DE00\nZeitraum;01.11.2026 - 30.11.2026\n\nBuchungstag;Wertstellung;Name Zahlungsbeteiligter;IBAN Zahlungsbeteiligter;Verwendungszweck;Betrag;Waehrung\n03.11.2026;03.11.2026;\"Muster; Söhne\";DE89370400440532013000;\"RE \"\"7\"\"\";-1.234,50;EUR\n").unwrap();
        let m = detect(&t.header);
        assert!(m.complete());
        let (r, bad) = from_table(&t, &m);
        assert_eq!(bad, 0);
        let want = RawTx {
            date: "2026-11-03".into(), value_date: "2026-11-03".into(), amount: -123450, name: "Muster; Söhne".into(),
            iban: "DE89370400440532013000".into(), purpose: "RE \"7\"".into(), reference: String::new(),
        };
        assert_eq!(r[0], want);
    }

    #[test]
    fn csv_mit_soll_und_haben_spalten_und_windows_zeichensatz() {
        let bytes = b"Datum,Empf\xe4nger,Verwendungszweck,Soll,Haben\n2026-11-03,M\xfcller,Miete,\"500,00\",\n2026-11-04,Kunde,Rechnung,,\"1.000,00\"\n";
        let t = read_table(&decode(bytes)).unwrap();
        let (r, _) = from_table(&t, &detect(&t.header));
        assert_eq!((r[0].amount, r[0].name.as_str()), (-50000, "Müller"));
        assert_eq!(r[1].amount, 100000);
    }

    #[test]
    fn camt_mit_sammelbuchung_und_vormerkung() {
        let x = r#"<Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.08"><BkToCstmrStmt><Stmt><Acct><Id><IBAN>DE89370400440532013000</IBAN></Id></Acct>
        <Ntry><Amt Ccy="EUR">150.5</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts><Cd>BOOK</Cd></Sts><BookgDt><Dt>2026-12-01</Dt></BookgDt><ValDt><Dt>2026-12-01</Dt></ValDt><NtryDtls>
          <TxDtls><Amt Ccy="EUR">100.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><RltdPties><Dbtr><Pty><Nm>Kunde A</Nm></Pty></Dbtr><DbtrAcct><Id><IBAN>DE1</IBAN></Id></DbtrAcct></RltdPties><RmtInf><Ustrd>RE-1</Ustrd><Ustrd>Danke</Ustrd></RmtInf></TxDtls>
          <TxDtls><Amt Ccy="EUR">50.50</Amt><CdtDbtInd>CRDT</CdtDbtInd><RltdPties><Dbtr><Nm>Kunde B</Nm></Dbtr></RltdPties></TxDtls></NtryDtls></Ntry>
        <Ntry><Amt Ccy="EUR">9.99</Amt><CdtDbtInd>DBIT</CdtDbtInd><Sts>PDNG</Sts></Ntry></Stmt></BkToCstmrStmt></Document>"#;
        let k = parse_camt(x).unwrap();
        assert_eq!((k.txs.len(), k.pending), (2, 1));
        assert_eq!((k.txs[0].amount, k.txs[0].name.as_str(), k.txs[0].purpose.as_str()), (10000, "Kunde A", "RE-1 Danke"));
        assert_eq!((k.txs[1].amount, k.txs[1].name.as_str()), (5050, "Kunde B"));
        assert!(parse_camt("<a/>").is_err());
    }
}
