//! Umstieg von anderen Programmen: Kontakte, offene Posten, Buchungen und Anfangsbestände aus CSV, Excel und DATEV-Buchungsstapel.
//!
//! Vorschau und Übernahme laufen durch denselben Code. Die Vorschau bucht probeweise und nimmt alles wieder zurück.
//! So zeigt sie genau das, was die Übernahme später tut.
//!
//! DATEV-Format: Buchungsstapel (Kategorie 21), Debitoren und Kreditoren (16) und Kontenbeschriftungen (20), einzeln oder im ZIP.
//! Der Aufbau folgt der veröffentlichten Beschreibung von DATEV. Echte Exporte aus Lexware Office und sevDesk lagen nicht vor,
//! die Tests nutzen nachgebaute Dateien mit erfundenen Daten.
use crate::{
    bank_import, chart, datev,
    db::{self, audit, de, exec, int, norm, row, rows, text, Company, NewEntry, Res},
    extract,
    land::Land,
    matching,
    money::{self, Cents, Satz},
    posting::{self, Posting, Side, Split},
    suggest, tabelle, tax,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};

type Row = Vec<String>;
type Mapping = BTreeMap<String, Option<usize>>;

// ---------- Was sich zuordnen lässt ----------

struct Field {
    key: &'static str,
    label: &'static str,
    names: &'static [&'static str],
}
const fn f(key: &'static str, label: &'static str, names: &'static [&'static str]) -> Field {
    Field { key, label, names }
}

const CONTACTS: &[Field] = &[
    f("company", "Firma", &["firma", "firmenname", "firmaname", "unternehmen", "organisation", "kundenname", "lieferantenname", "company"]),
    f("name", "Name oder Nachname", &["nachname", "kontaktname", "kontakt", "name", "bezeichnung"]),
    f("first_name", "Vorname", &["vorname", "firstname"]),
    f("role", "Art (Kunde oder Lieferant)", &["kontaktart", "kontakttyp", "rolle", "typ", "art", "kategorie", "gruppe"]),
    f("account", "Debitoren- oder Kreditorennummer", &["personenkonto", "debitorennummer", "kreditorennummer", "debitorenkonto", "kreditorenkonto", "debitor", "kreditor", "kontonummer", "konto", "kundennummer", "lieferantennummer"]),
    f("street", "Straße", &["straßerechnungsadresse", "straße", "straßehausnummer", "straßeundhausnummer", "adresse", "anschrift", "street"]),
    f("zip", "PLZ", &["plzrechnungsadresse", "plz", "postleitzahl", "zip"]),
    f("city", "Ort", &["ortrechnungsadresse", "ort", "stadt", "city"]),
    f("country", "Land", &["landrechnungsadresse", "land", "länderkürzel", "ländercode", "country"]),
    f("vat_id", "USt-IdNr.", &["ustidnr", "ustid", "umsatzsteuerid", "umsatzsteueridentifikationsnummer", "vatid", "euustid", "uidnummer", "uidnr", "mwstnummer", "mwstnr", "uid"]),
    f("iban", "IBAN", &["iban"]),
    f("email", "E-Mail", &["email", "emailadresse", "mail", "geschäftlichemail"]),
    f("phone", "Telefon", &["telefon", "telefonnummer", "phone", "geschäftlichrufnummer", "mobil"]),
    f("payment_days", "Zahlungsziel in Tagen", &["zahlungsziel", "zahlungszieltage", "zahlungsfristtage", "zahlungsfrist"]),
    f("note", "Notiz", &["notiz", "bemerkung", "anmerkung", "kommentar"]),
];
const ITEMS: &[Field] = &[
    f("name", "Kunde oder Lieferant", &["kunde", "lieferant", "kontakt", "kundenname", "lieferantenname", "kontaktname", "geschäftspartner", "firma", "empfänger", "name"]),
    f("account", "Debitoren- oder Kreditorennummer", &["personenkonto", "debitorennummer", "kreditorennummer", "debitor", "kreditor", "kontonummer", "konto"]),
    f("role", "Art (Kunde oder Lieferant)", &["art", "typ", "richtung", "belegart", "postenart"]),
    f("number", "Rechnungsnummer", &["rechnungsnummer", "rechnungsnr", "belegnummer", "belegnr", "belegfeld1", "belegfeld", "nummer", "rechnung"]),
    f("date", "Rechnungsdatum", &["rechnungsdatum", "belegdatum", "datum", "ausstellungsdatum"]),
    f("due", "Fällig am", &["fälligam", "fälligkeit", "fälligkeitsdatum", "fällig", "zahlbarbis"]),
    f("amount", "Offener Betrag", &["offenerbetrag", "offen", "offenerposten", "restbetrag", "saldo", "offenbrutto", "bruttobetrag", "betragbrutto", "betrag", "brutto", "gesamtbetrag"]),
    f("side", "Soll/Haben-Kennzeichen", &["sollhabenkennzeichen", "sollhaben", "shkennzeichen", "sh", "shkz"]),
    f("tax", "Steuersatz", &["steuersatz", "ustsatz", "mwstsatz", "umsatzsteuersatz", "mwst", "ust"]),
];
const ENTRIES: &[Field] = &[
    f("date", "Datum", &["buchungsdatum", "belegdatum", "datum", "date"]),
    f("soll", "Soll-Konto", &["sollkonto", "kontosoll", "soll"]),
    f("haben", "Haben-Konto", &["habenkonto", "kontohaben", "haben"]),
    f("account", "Konto", &["konto", "kontonummer", "kontonr"]),
    f("counter", "Gegenkonto", &["gegenkontoohnebuschlüssel", "gegenkonto"]),
    f("amount", "Betrag", &["umsatzohnesollhabenkz", "betrag", "umsatz", "buchungsbetrag", "bruttobetrag", "betrageur", "brutto"]),
    f("side", "Soll/Haben-Kennzeichen", &["sollhabenkennzeichen", "shkennzeichen", "sollhabenkz", "sh", "shkz"]),
    f("debit", "Betrag im Soll", &["sollbetrag", "betragsoll", "sollineur", "solleur"]),
    f("credit", "Betrag im Haben", &["habenbetrag", "betraghaben", "habenineur", "habeneur"]),
    f("group", "Buchungsnummer", &["buchungsnummer", "buchungsnr", "journalnummer", "lfdnr", "satznummer"]),
    f("tax", "Steuerschlüssel oder Steuersatz", &["buschlüssel", "steuerschlüssel", "bu", "steuersatz", "ustsatz", "mwstsatz"]),
    f("reference", "Belegnummer", &["belegfeld1", "belegnummer", "belegnr", "rechnungsnummer", "beleg", "referenz"]),
    f("text", "Buchungstext", &["buchungstext", "beschreibung", "verwendungszweck", "bezeichnung", "text"]),
];
const BALANCES: &[Field] = &[
    f("account", "Konto", &["konto", "kontonummer", "kontonr", "sachkonto"]),
    f("name", "Kontobezeichnung", &["bezeichnung", "kontobezeichnung", "kontoname", "beschriftung", "name", "beschreibung"]),
    f("saldo", "Saldo", &["saldo", "endsaldo", "schlusssaldo", "endbestand", "anfangsbestand", "ebwert", "eröffnungswert", "betrag"]),
    f("side", "Soll/Haben-Kennzeichen", &["sollhabenkennzeichen", "shkennzeichen", "sollhaben", "sh", "shkz"]),
    f("debit", "Saldo im Soll", &["saldosoll", "sollsaldo", "soll", "ebwertsoll"]),
    f("credit", "Saldo im Haben", &["saldohaben", "habensaldo", "haben", "ebwerthaben"]),
];

fn fields(kind: &str) -> Res<&'static [Field]> {
    Ok(match kind {
        "kontakte" => CONTACTS,
        "posten" => ITEMS,
        "buchungen" => ENTRIES,
        "anfangsbestaende" => BALANCES,
        _ => return Err("Bitte wähle, was du übernehmen möchtest.".into()),
    })
}

pub fn title(kind: &str) -> &'static str {
    match kind {
        "kontakte" => "Kontakte",
        "posten" => "Offene Posten",
        "buchungen" => "Buchungen",
        _ => "Anfangsbestände",
    }
}

fn has(m: &Mapping, k: &str) -> bool {
    m.get(k).copied().flatten().is_some()
}

fn detect(kind: &str, header: &Row) -> Res<Mapping> {
    let mut used = HashSet::new();
    let mut m = Mapping::new();
    // Erst genaue Überschriften für alle Felder, dann ähnliche. Sonst nimmt „Kontakt“ die Spalte „Kontakttyp“ weg.
    for loose in [false, true] {
        for x in fields(kind)? {
            if !has(&m, x.key) {
                // Eine Spalte gehört nur zu einem Feld, das erste gewinnt
                let hit = x.names.iter().filter_map(|n| bank_import::find_by(header, &[*n], loose)).find(|i| !used.contains(i));
                used.extend(hit);
                m.insert(x.key.to_string(), hit);
            }
        }
    }
    if kind == "buchungen" && has(&m, "account") && !has(&m, "counter") {
        // „Konto, Soll, Haben“ meint Beträge, „Soll, Haben, Betrag“ meint Konten
        for (from, to) in [("soll", "debit"), ("haben", "credit")] {
            if has(&m, from) && !has(&m, to) {
                let i = m.insert(from.into(), None).flatten();
                m.insert(to.into(), i);
            }
        }
    }
    Ok(m)
}

/// Fehlende Pflichtspalten in Worten
fn missing(kind: &str, m: &Mapping) -> Vec<&'static str> {
    let has = |k: &str| has(m, k);
    let need: &[(bool, &'static str)] = &match kind {
        "kontakte" => vec![(has("name") || has("company"), "Firma oder Name")],
        "posten" => vec![(has("name") || has("account"), "Kunde oder Lieferant"), (has("date"), "Rechnungsdatum"), (has("amount"), "Offener Betrag")],
        "buchungen" => vec![
            (has("date"), "Datum"),
            (
                has("amount") && (has("soll") && has("haben") || has("account") && has("counter")) || has("account") && has("debit") && has("credit"),
                "Konten und Betrag (Soll-Konto, Haben-Konto und Betrag, oder Konto, Gegenkonto und Betrag, oder Konto mit Betrag im Soll und im Haben)",
            ),
        ],
        _ => vec![(has("account"), "Konto"), (has("saldo") || has("debit") && has("credit"), "Saldo (oder Soll und Haben)")],
    };
    need.iter().filter(|x| !x.0).map(|x| x.1).collect()
}

// ---------- Eingaben und Zwischenstände ----------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NewAccount {
    pub name: String,
    /// Vorbildkonto, von dem Art und Platz in den Auswertungen kommen
    pub like: String,
    /// Das Konto rechnet die Steuer selbst aus wie sein Vorbild
    pub auto: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Options {
    pub kind: String,
    pub name: String,
    pub sheet: String,
    pub mapping: Option<Mapping>,
    /// ausgang (Kunden) oder eingang (Lieferanten), wenn die Datei es nicht selbst sagt
    pub direction: String,
    /// Offene Posten: zahlung (zählen mit der Zahlung) oder vortrag (im alten Programm schon gezählt)
    pub count: String,
    /// Offene Posten: Steuersatz, wenn die Datei keinen nennt
    pub rate: Option<Satz>,
    pub income: String,
    pub expense: String,
    /// Anfangsbestände: Stand am Ende dieses Tages
    pub date: String,
    pub accounts: BTreeMap<String, NewAccount>,
    /// Kontenbeschriftungen aus derselben Übergabe. Neue Konten bekommen daraus ihren Namen.
    pub labels: BTreeMap<String, String>,
    /// Zeilen mit Fehlern auslassen
    pub skip: bool,
}

#[derive(Debug, Serialize)]
struct Issue {
    line: usize,
    /// fehler, doppelt oder hinweis
    level: &'static str,
    text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Konto {
    Sach(String),
    Person(String),
}

impl Konto {
    fn no(&self) -> &str {
        match self {
            Konto::Sach(n) | Konto::Person(n) => n,
        }
    }
    fn person(&self) -> bool {
        matches!(self, Konto::Person(_))
    }
    fn direction(&self) -> &'static str {
        if self.no() < "7" { "ausgang" } else { "eingang" }
    }
    /// Seite, auf der eine Rechnung an diesem Personenkonto steht
    fn usual(&self) -> Side {
        if self.direction() == "ausgang" { Side::Soll } else { Side::Haben }
    }
}

/// Kontonummer lesen. `len` ist die Länge der Sachkonten im fremden Programm.
fn konto(raw: &str, len: usize) -> Res<Konto> {
    let word = raw.trim().split(|c: char| c.is_whitespace() || c == '-').next().unwrap_or("");
    if word.is_empty() {
        return Err("Das Konto fehlt.".into());
    }
    let v: u64 = word.parse().ok().filter(|v| *v > 0 && word.len() <= 9 && word.bytes().all(|b| b.is_ascii_digit())).ok_or_else(|| format!("„{raw}“ ist keine Kontonummer."))?;
    let digits = v.to_string().len();
    // Längere Nummern enden im Alltag auf Nullen: 84000 ist 8400
    let cut = 10u64.pow(len.saturating_sub(4) as u32);
    if v % cut != 0 || digits > len + 1 {
        return Err(format!("Das Konto {raw} hat mehr Stellen, als Buchhaltungspro kennt. Möglich sind vier Stellen für Sachkonten und fünf für Kunden und Lieferanten."));
    }
    let v = v / cut;
    Ok(if digits > len {
        Konto::Person(v.to_string())
    } else if v == 9008 || v == 9009 {
        // Saldenvorträge der Personenkonten laufen hier auf dem gemeinsamen Vortragskonto
        Konto::Sach("9000".into())
    } else {
        Konto::Sach(format!("{v:04}"))
    })
}

/// Ein Sachkonto der Firma, wie es für die Buchung gebraucht wird
#[derive(Debug, Clone, Default)]
struct Info {
    kind: String,
    key: String,
    auto: String,
}

impl Info {
    fn bank(&self) -> bool {
        matches!(self.key.as_str(), "bank" | "bank2" | "bank3")
    }
    fn money(&self) -> bool {
        self.bank() || matches!(self.key.as_str(), "kasse" | "transit" | "kreditkarte")
    }
}

/// Eine Zeile der Aufteilung
#[derive(Debug, Clone, PartialEq, Eq)]
struct Part {
    konto: Konto,
    code: String,
    gross: Cents,
    text: String,
}

/// Eine Buchung, wie sie auch von Hand entstünde: ein Gegenkonto, eine oder mehrere Zeilen
#[derive(Debug, Clone)]
struct Booking {
    line: usize,
    date: String,
    counter: Konto,
    side: Side,
    parts: Vec<Part>,
    reference: String,
    text: String,
}

impl Booking {
    fn total(&self) -> Cents {
        self.parts.iter().map(|p| p.gross).sum()
    }
    /// Betrag, um den der Posten des Personenkontos wächst
    fn grows(&self) -> Cents {
        if self.side == self.counter.usual() { self.total() } else { -self.total() }
    }
    fn splits(&self) -> Vec<Split> {
        self.parts.iter().map(|p| Split { account: p.konto.no().into(), tax: p.code.clone(), gross: p.gross, text: p.text.clone() }).collect()
    }
}

/// Offener Posten im Speicher, damit auch lange Dateien schnell durchlaufen
#[derive(Debug, Clone)]
struct Item {
    id: i64,
    number: String,
    date: String,
    open: Cents,
    gross: Cents,
    entry: i64,
}

struct Run<'a> {
    c: &'a Connection,
    co: &'a Company,
    o: &'a Options,
    /// Nummer dieses Imports
    id: i64,
    len: usize,
    issues: Vec<Issue>,
    accounts: HashMap<String, Info>,
    names: HashMap<String, i64>,
    numbers: HashMap<String, i64>,
    items: HashMap<String, Vec<Item>>,
    unknown: BTreeMap<String, NewAccount>,
    /// Vorhandene Buchungszeilen und Zahlungen, die schon einmal als Dublette gezählt haben
    used: HashSet<i64>,
    used_tx: HashSet<i64>,
    txs: usize,
    ok: usize,
    debit: Cents,
    credit: Cents,
    sample: Vec<Value>,
}

const SAMPLE: usize = 40;

impl<'a> Run<'a> {
    fn new(c: &'a Connection, co: &'a Company, o: &'a Options, id: i64, len: usize) -> Res<Self> {
        let mut r = Run {
            c, co, o, id, len, issues: vec![], accounts: HashMap::new(), names: HashMap::new(), numbers: HashMap::new(), items: HashMap::new(), unknown: BTreeMap::new(),
            used: HashSet::new(), used_tx: HashSet::new(), txs: 0, ok: 0, debit: 0, credit: 0, sample: vec![],
        };
        r.reload()?;
        Ok(r)
    }

    fn reload(&mut self) -> Res<()> {
        self.accounts = rows(self.c, "SELECT no, kind, key, auto FROM accounts WHERE company_id=?", params![self.co.id])?
            .iter()
            .map(|r| (s(r, "no"), Info { kind: s(r, "kind"), key: s(r, "key"), auto: s(r, "auto") }))
            .collect();
        self.names.clear();
        self.numbers.clear();
        self.items.clear();
        for r in rows(self.c, "SELECT id, name, debtor_no, creditor_no FROM contacts WHERE company_id=? ORDER BY id DESC", params![self.co.id])? {
            let id = r["id"].as_i64().unwrap_or(0);
            self.names.insert(norm(&s(&r, "name")), id);
            for k in ["debtor_no", "creditor_no"] {
                if !s(&r, k).is_empty() {
                    self.numbers.insert(s(&r, k), id);
                }
            }
        }
        Ok(())
    }

    fn say(&mut self, line: usize, level: &'static str, text: impl Into<String>) {
        self.issues.push(Issue { line, level, text: text.into() });
    }

    /// Verarbeitet eine Zeile ganz oder gar nicht. Ein Fehler landet in der Liste, der Rest läuft weiter.
    fn step(&mut self, line: usize, f: impl FnOnce(&mut Self) -> Res<bool>) -> Res<()> {
        self.c.execute_batch("SAVEPOINT zeile").map_err(db::e)?;
        let r = f(self);
        self.c.execute_batch(if r.is_ok() { "RELEASE zeile" } else { "ROLLBACK TO zeile; RELEASE zeile" }).map_err(db::e)?;
        match r {
            Ok(true) => self.ok += 1,
            Ok(false) => {}
            Err(m) => {
                self.say(line, "fehler", m);
                self.reload()?;
            }
        }
        Ok(())
    }

    fn show(&mut self, line: usize, cells: Value) {
        if self.sample.len() < SAMPLE {
            self.sample.push(json!({ "line": line, "cells": cells }));
        }
    }

    // ---------- Konten und Kontakte ----------

    /// Sachkonto der Firma. Unbekannte Konten entstehen nach einem ähnlichen Konto, der Mensch kann das vorher ändern.
    fn sach(&mut self, no: &str, name: &str) -> Res<Info> {
        if let Some(i) = self.accounts.get(no) {
            return Ok(i.clone());
        }
        if no.starts_with('9') {
            return Err(format!("{no} ist ein Vortrags- oder Statistikkonto, das Buchhaltungspro nicht führt."));
        }
        let guess = like(self.co, no);
        let mut n = self.o.accounts.get(no).cloned().unwrap_or_else(|| NewAccount { name: String::new(), like: self.co.acc(guess.key), auto: !guess.auto.is_empty() && self.co.acc(guess.key)[..3] == no[..3] });
        if n.name.trim().is_empty() {
            let name = Some(name.trim()).filter(|v| !v.is_empty()).or(self.o.labels.get(no).map(|v| v.trim()).filter(|v| !v.is_empty()));
            n.name = name.map_or_else(|| format!("Konto {no}"), |v| v.chars().take(80).collect());
        }
        self.unknown.insert(no.into(), n.clone());
        let model = row(self.c, "SELECT kind, key, auto, usual, euer, bwa FROM accounts WHERE company_id=? AND no=?", params![self.co.id, n.like])?.ok_or_else(|| format!("Bitte wähle für das neue Konto {no} ein ähnliches Konto."))?;
        if ["forderungen", "verbindlichkeiten"].contains(&s(&model, "key").as_str()) {
            return Err(format!("Bitte wähle für das neue Konto {no} ein anderes ähnliches Konto, {} ist ein Sammelkonto.", n.like));
        }
        let auto = if n.auto { s(&model, "auto") } else { String::new() };
        exec(self.c, "INSERT INTO accounts(company_id, no, name, kind, auto, usual, euer, bwa, custom, takeover_id) VALUES(?,?,?,?,?,?,?,?,1,?)",
            params![self.co.id, no, n.name, s(&model, "kind"), auto, s(&model, "usual"), s(&model, "euer"), s(&model, "bwa"), self.id])?;
        let info = Info { kind: s(&model, "kind"), key: String::new(), auto };
        self.accounts.insert(no.into(), info.clone());
        Ok(info)
    }

    fn info(&mut self, k: &Konto) -> Res<Info> {
        match k {
            Konto::Person(_) => Ok(Info::default()),
            Konto::Sach(no) if *no == self.co.acc("forderungen") || *no == self.co.acc("verbindlichkeiten") => {
                Err(format!("{no} ist ein Sammelkonto. Die Buchung braucht das Konto des Kunden oder Lieferanten (fünf Stellen)."))
            }
            Konto::Sach(no) => self.sach(no, ""),
        }
    }

    /// Kontakt zum Personenkonto, notfalls mit vorläufigem Namen
    fn person(&mut self, no: &str, name: &str) -> Res<i64> {
        if let Some(id) = self.numbers.get(no) {
            return Ok(*id);
        }
        let id = match self.names.get(&norm(name)).filter(|_| !norm(name).is_empty()) {
            Some(id) => *id,
            None if name.trim().is_empty() => self.contact(&format!("{} {no}", if no < "7" { "Kunde" } else { "Lieferant" }))?,
            None => self.contact(name.trim())?,
        };
        self.number(id, no)?;
        Ok(id)
    }

    fn contact(&mut self, name: &str) -> Res<i64> {
        exec(self.c, "INSERT INTO contacts(company_id, name, created, takeover_id) VALUES(?,?,?,?)", params![self.co.id, name, db::now(), self.id])?;
        let id = self.c.last_insert_rowid();
        self.names.insert(norm(name), id);
        Ok(id)
    }

    /// Trägt die Kontonummer ein, wenn der Kontakt noch keine hat
    fn number(&mut self, contact: i64, no: &str) -> Res<bool> {
        let (col, flag) = if no < "7" { ("debtor_no", "is_customer") } else { ("creditor_no", "is_supplier") };
        let old = text(self.c, &format!("SELECT {col} FROM contacts WHERE id=?"), params![contact])?;
        if old == no {
            return Ok(true);
        }
        if !old.is_empty() || self.numbers.contains_key(no) {
            return Ok(false);
        }
        self.change("contacts", contact, col, no)?;
        self.change("contacts", contact, flag, "1")?;
        self.numbers.insert(no.into(), contact);
        Ok(true)
    }

    /// Ändert ein Feld und merkt sich bei vorhandenen Einträgen den alten Wert für die Rücknahme.
    fn change(&self, table: &str, id: i64, field: &str, value: &str) -> Res<()> {
        exec(self.c, &format!("INSERT INTO takeover_changes(takeover_id, object, object_id, field, before, after) SELECT ?1, ?2, id, ?3, CAST({field} AS TEXT), ?4 FROM {table} WHERE id=?5 AND takeover_id IS NOT ?1 AND COALESCE(CAST({field} AS TEXT),'')<>?4"),
            params![self.id, table, field, value, id])?;
        exec(self.c, &format!("UPDATE {table} SET {field}=? WHERE id=?"), params![value, id])?;
        Ok(())
    }

    /// Bankkonto der App zum Sachkonto, damit Kontostand und Buchhaltung gleich bleiben
    fn bank(&mut self, no: &str, date: &str) -> Res<i64> {
        let id = int(self.c, "SELECT id FROM bank_accounts WHERE company_id=? AND account=?", params![self.co.id, no])?;
        if id != 0 {
            return Ok(id);
        }
        let name = db::account_name(self.c, self.co.id, no)?;
        exec(self.c, "INSERT INTO bank_accounts(company_id, name, account, opening, opening_date, created, takeover_id) VALUES(?,?,?,0,?,?,?)", params![self.co.id, name, no, date, db::now(), self.id])?;
        let id = self.c.last_insert_rowid();
        self.say(0, "hinweis", format!("Für das Konto {no} entsteht das Bankkonto „{name}“. Name und IBAN ergänzt du danach unter Bank."));
        Ok(id)
    }

    // ---------- Kontakte ----------

    fn contacts(&mut self, list: &[(usize, Row)], m: &Mapping, head: &Row) -> Res<()> {
        let full = |r: &Row| [get(r, m, "first_name"), get(r, m, "name")].into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" ");
        let head_role = column_role(head, m);
        let spare = Spare::new(head, m);
        self.unused(list, m, head, &spare);
        // Steht eine Kundennummer mehrfach da, gehört die Zeile mit der Firma dem Kontakt. Die übrigen sind Ansprechpartner.
        let mut owner: HashMap<String, (usize, String)> = HashMap::new();
        for (line, r) in list {
            let (no, firm) = (get(r, m, "account"), get(r, m, "company"));
            if !no.is_empty() && !firm.is_empty() {
                owner.entry(no).or_insert((*line, norm(&firm)));
            }
        }
        let is_partner = |line: usize, r: &Row| {
            let firm = norm(&get(r, m, "company"));
            owner.get(&get(r, m, "account")).is_some_and(|o| o.0 != line && (firm.is_empty() || firm == o.1 && !full(r).is_empty()))
        };
        let (partners, main): (Vec<_>, Vec<_>) = list.iter().partition(|(line, r)| is_partner(*line, r));
        let mut by_no: HashMap<String, i64> = HashMap::new();
        let mut seen: HashMap<(String, &str), usize> = HashMap::new();
        for (line, r) in main {
            let g = |k: &str| spare.get(r, m, k);
            let line = *line;
            self.step(line, |x| {
                let name = Some(g("company")).filter(|v| !v.is_empty()).unwrap_or_else(|| full(r));
                if name.is_empty() {
                    return Err("Der Name fehlt.".into());
                }
                let raw_no = g("account");
                let mut no = konto(&raw_no, x.len).ok().filter(Konto::person);
                let role = direction(&g("role")).or(head_role).or(no.as_ref().map(Konto::direction)).or(Some(x.o.direction.as_str()).filter(|d| !d.is_empty()));
                let role = role.ok_or("Ist das ein Kunde oder ein Lieferant? Ordne die Spalte „Art“ zu oder wähle es oben für alle Zeilen.")?;
                let both = role == "beide";
                let roles: &[&str] = if both { &["ausgang", "eingang"] } else if role == "ausgang" { &["ausgang"] } else { &["eingang"] };
                let earlier = |r: &&str| seen.get(&(norm(&name), *r)).copied();
                if let Some(first) = roles.iter().map(earlier).min().flatten() {
                    x.say(line, "doppelt", format!("„{name}“ steht schon in Zeile {first}. Diese Zeile lasse ich aus."));
                    return Ok(false);
                }
                // Dieselbe Firma als Kunde und als Lieferant ist ein Kontakt mit zwei Nummern
                let twin = ["ausgang", "eingang"].iter().find_map(earlier);
                if no.as_ref().is_some_and(|k| !both && k.direction() != role) {
                    x.say(line, "hinweis", format!("Die Nummer {raw_no} liegt im Bereich der {}. „{name}“ bekommt bei der ersten Buchung eine eigene Nummer.", if role == "ausgang" { "Lieferanten" } else { "Kunden" }));
                    no = None;
                } else if no.is_none() && !raw_no.is_empty() {
                    x.say(line, "hinweis", format!("„{raw_no}“ ist kein fünfstelliges Personenkonto. „{name}“ bekommt bei der ersten Buchung eine eigene Nummer."));
                }
                let mut iban = g("iban").replace(' ', "").to_uppercase();
                if !iban.is_empty() && !extract::iban_ok(&iban) {
                    x.say(line, "hinweis", format!("Die IBAN von „{name}“ stimmt nicht und bleibt leer."));
                    iban.clear();
                }
                let days: String = g("payment_days").chars().take_while(char::is_ascii_digit).take(3).collect();
                let known = x.names.get(&norm(&name)).copied();
                let id = match known {
                    Some(id) => id,
                    None => x.contact(&name)?,
                };
                let mut filled = known.is_none();
                let vat_id = x.co.land.uid(&g("vat_id")).unwrap_or_else(|m| {
                    x.say(line, "hinweis", format!("{m} Das Feld bleibt bei „{name}“ leer."));
                    String::new()
                });
                for (k, v) in [("street", g("street")), ("zip", g("zip")), ("city", g("city")), ("vat_id", vat_id), ("iban", iban), ("email", g("email")), ("phone", g("phone")), ("note", g("note")), ("payment_days", days)] {
                    // Bei vorhandenen Kontakten füllt der Import nur leere Felder
                    if !v.is_empty() && text(x.c, &format!("SELECT CAST({k} AS TEXT) FROM contacts WHERE id=?"), params![id])?.is_empty() {
                        x.change("contacts", id, k, &v)?;
                        filled = true;
                    }
                }
                if known.is_none() {
                    let land = g("country");
                    let own = x.co.land.id();
                    let code = country(&land, own).unwrap_or_else(|| {
                        x.say(line, "hinweis", format!("Das Land „{land}“ kenne ich nicht als Kürzel. „{name}“ steht deshalb mit {own} in der Liste."));
                        own.into()
                    });
                    exec(x.c, "UPDATE contacts SET country=? WHERE id=?", params![code, id])?;
                }
                for (flag, d) in [("is_customer", "ausgang"), ("is_supplier", "eingang")] {
                    if (role == d || both) && int(x.c, &format!("SELECT {flag} FROM contacts WHERE id=?"), params![id])? == 0 {
                        x.change("contacts", id, flag, "1")?;
                        filled = true;
                    }
                }
                if let Some(k) = &no {
                    let had = x.numbers.get(k.no()) == Some(&id);
                    if !x.number(id, k.no())? {
                        x.say(line, "hinweis", format!("Die Nummer {} ist schon vergeben oder „{name}“ hat schon eine andere. Die Nummern bleiben, wie sie sind.", k.no()));
                    } else {
                        filled |= !had;
                    }
                }
                for r in roles {
                    seen.entry((norm(&name), *r)).or_insert(line);
                }
                if !raw_no.is_empty() {
                    by_no.entry(raw_no).or_insert(id);
                }
                if !filled {
                    x.say(line, "doppelt", format!("„{name}“ gibt es schon, nichts zu ergänzen."));
                    return Ok(false);
                }
                if let Some(first) = twin {
                    x.say(line, "hinweis", format!("„{name}“ steht auch in Zeile {first}. Beide Zeilen werden ein Kontakt."));
                } else if known.is_some() {
                    x.say(line, "hinweis", format!("„{name}“ gibt es schon. Ich fülle nur leere Felder."));
                }
                let word = if both { "Kunde und Lieferant" } else if role == "ausgang" { "Kunde" } else { "Lieferant" };
                x.show(line, json!([name, word, format!("{} {}", g("zip"), g("city")).trim(), x.numbers_of(id)?]));
                Ok(true)
            })?;
        }
        for (line, r) in partners {
            let g = |k: &str| get(r, m, k);
            let line = *line;
            self.step(line, |x| {
                let no = g("account");
                let id = *by_no.get(&no).ok_or_else(|| format!("Die Firma mit der Nummer {no} fehlt, deshalb finde ich zu diesem Ansprechpartner keinen Kontakt."))?;
                let firm = text(x.c, "SELECT name FROM contacts WHERE id=?", params![id])?;
                let who = full(r);
                if who.is_empty() {
                    x.say(line, "hinweis", format!("Diese Zeile gehört zu „{firm}“, dieselbe Nummer steht dort schon. Ordne Vor- und Nachname zu, wenn du den Ansprechpartner übernehmen willst."));
                    return Ok(false);
                }
                let entry = [who.clone(), g("email"), g("phone")].into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(", ");
                let note = text(x.c, "SELECT note FROM contacts WHERE id=?", params![id])?;
                if note.contains(&entry) {
                    x.say(line, "doppelt", format!("{who} steht schon als Ansprechpartner bei „{firm}“."));
                    return Ok(false);
                }
                let entry = format!("Ansprechpartner: {entry}");
                x.change("contacts", id, "note", &if note.is_empty() { entry } else { format!("{note}; {entry}") })?;
                x.show(line, json!([firm, format!("Ansprechpartner {who}"), "", x.numbers_of(id)?]));
                Ok(true)
            })?;
        }
        Ok(())
    }

    /// Nummern, die der Kontakt in den Büchern wirklich trägt. In der Datei kann etwas anderes stehen.
    fn numbers_of(&self, contact: i64) -> Res<String> {
        let r = row(self.c, "SELECT debtor_no, creditor_no FROM contacts WHERE id=?", params![contact])?.unwrap_or_default();
        Ok(["debtor_no", "creditor_no"].map(|k| s(&r, k)).into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(", "))
    }

    /// Nennt gefüllte Spalten, für die es hier kein Feld gibt. Sonst ginge etwas still verloren.
    fn unused(&mut self, list: &[(usize, Row)], m: &Mapping, head: &Row, spare: &Spare) {
        let taken = |i: usize| m.values().flatten().any(|x| *x == i) || spare.0.values().any(|x| *x == i);
        let filled = |i: usize| list.iter().any(|(_, r)| r.get(i).is_some_and(|v| !v.trim().is_empty()));
        let names: Vec<&str> = head.iter().enumerate().filter(|(i, h)| !h.trim().is_empty() && !taken(*i) && filled(*i)).map(|x| x.1.trim()).collect();
        if !names.is_empty() {
            self.say(0, "hinweis", format!("Diese Spalten übernehme ich nicht: {}.", names.join(", ")));
        }
    }

    // ---------- Offene Posten ----------

    fn open_items(&mut self, list: &[(usize, Row)], m: &Mapping) -> Res<()> {
        let cash = self.o.count != "vortrag";
        let mut taxed = false;
        for (line, r) in list {
            let g = |k: &str| get(r, m, k);
            let line = *line;
            self.step(line, |x| {
                let no = match g("account") {
                    v if v.is_empty() => None,
                    v => Some(konto(&v, x.len)?).filter(Konto::person),
                };
                let name = g("name");
                if name.is_empty() && no.is_none() {
                    return Err("Der Kunde oder Lieferant fehlt.".into());
                }
                let dir = no.as_ref().map(Konto::direction).or(direction(&g("role"))).filter(|d| *d != "beide").or(Some(x.o.direction.as_str()).filter(|d| !d.is_empty()));
                let dir = dir.ok_or("Ist das eine Kunden- oder eine Lieferantenrechnung? Ordne die Spalte „Art“ zu oder wähle es oben für alle Zeilen.")?;
                let date = tabelle::date(&g("date")).ok_or_else(|| unread("Rechnungsdatum", &g("date")))?;
                let due = match g("due") {
                    v if v.is_empty() => String::new(),
                    v => tabelle::date(&v).ok_or_else(|| unread("Fälligkeitsdatum", &v))?,
                };
                let (mut open, mark) = amount(&g("amount"), &g("side")).ok_or_else(|| unread("Betrag", &g("amount")))?;
                if open == 0 {
                    x.say(line, "hinweis", "Der offene Betrag ist 0. Diese Zeile lasse ich aus.");
                    return Ok(false);
                }
                // Mit Kennzeichen steht eine Kundenrechnung im Soll und eine Lieferantenrechnung im Haben
                let usual = if dir == "ausgang" { Side::Soll } else { Side::Haben };
                if mark.is_some_and(|w| w != usual) {
                    open = -open;
                }
                let contact = match &no {
                    Some(k) => x.person(k.no(), &name)?,
                    None => match x.names.get(&norm(&name)) {
                        Some(id) => *id,
                        None => x.contact(&name)?,
                    },
                };
                let number = g("number");
                let double = if number.is_empty() {
                    int(x.c, "SELECT COUNT(*) FROM documents WHERE contact_id=? AND number='' AND direction=? AND doc_date=? AND gross=? AND status IN ('neu','gebucht')", params![contact, dir, date, open])?
                } else {
                    int(x.c, "SELECT COUNT(*) FROM documents WHERE contact_id=? AND number=? COLLATE NOCASE AND direction=? AND status IN ('neu','gebucht')", params![contact, number, dir])?
                };
                let partner = text(x.c, "SELECT name FROM contacts WHERE id=?", params![contact])?;
                if double > 0 {
                    x.say(line, "doppelt", format!("{partner} {number} gibt es schon. Diese Zeile lasse ich aus."));
                    return Ok(false);
                }
                let personal = db::personal_account(x.c, x.co, contact, dir)?;
                x.numbers.insert(personal.clone(), contact);
                let split = if cash {
                    let rate = match g("tax") {
                        v if v.is_empty() => x.o.rate.unwrap_or(x.usual_rate(dir, &date)),
                        v => percent(&v).ok_or_else(|| unread("Steuersatz", &v))?,
                    };
                    x.item_split(dir, rate, open, &date)?
                } else {
                    Split { account: x.co.acc("vortrag"), tax: "OHNE".into(), gross: open, text: String::new() }
                };
                taxed |= dir == "ausgang" && tax::get(&split.tax).is_some_and(|t| t.kind == tax::Kind::Output);
                let b = Booking { line, date: date.clone(), counter: Konto::Person(personal), side: usual, parts: vec![], reference: number.clone(), text: String::new() };
                x.document("eroeffnung", &b, contact, &[split], &due)?;
                if (dir == "ausgang") == (open > 0) { x.debit += open.abs() } else { x.credit += open.abs() }
                x.show(line, json!([partner, if dir == "ausgang" { "Kunde schuldet dir" } else { "du schuldest" }, number, de(&date), de(&due), open]));
                Ok(true)
            })?;
        }
        if taxed && self.co.vat_method == "soll" {
            self.say(0, "hinweis", "Die Umsatzsteuer dieser Kundenrechnungen steht in der Vorschau im Monat der Rechnung. Diese Monate hast du schon im alten Programm gemeldet, melde sie nicht noch einmal.");
        }
        Ok(())
    }

    /// Normaler Satz des Landes an diesem Tag, ohne Steuer für Firmen, die keine abziehen. Mit Saldosteuersatz steht sie trotzdem auf den Rechnungen.
    fn usual_rate(&self, dir: &str, date: &str) -> Satz {
        let co = self.co;
        if co.no_deduction() && !(dir == "ausgang" && co.status() == "saldo") {
            return Satz::NULL;
        }
        co.land.saetze_am(date).first().copied().unwrap_or(Satz::zehntel(co.regeln().saetze[0]))
    }

    fn item_split(&self, dir: &str, rate: Satz, gross: Cents, date: &str) -> Res<Split> {
        let co = self.co;
        if !co.land.kennt_satz(rate, date) {
            return Err(format!("Den Steuersatz {rate} % kennt die App nicht. Möglich sind {}.", co.land.saetze_text(date)));
        }
        let (account, code) = if dir == "ausgang" {
            let code = co.land.umsatzsteuer(rate, date);
            let fixed = chart::by_auto(code).filter(|a| a.key.starts_with("erloese")).map_or("erloese_frei", |a| a.key);
            let key = if co.small_business { "erloese_klein" } else if code != "OHNE" && fixed == "erloese_frei" { "erloese" } else { fixed };
            let own = !self.o.income.is_empty() && rate == self.o.rate.unwrap_or(self.usual_rate(dir, date));
            (if own { self.o.income.clone() } else { co.acc(key) }, if co.small_business { "OHNE" } else { co.adapt(code, date) })
        } else {
            (if self.o.expense.is_empty() { co.acc("sonstige") } else { self.o.expense.clone() }, if co.no_deduction() { "OHNE" } else { co.land.vorsteuer(rate, date) })
        };
        let tax = suggest::fix_tax(self.c, co, &account, code)?;
        let sp = Split { account, tax, gross, text: String::new() };
        self.allowed(std::slice::from_ref(&sp), date)?;
        Ok(sp)
    }

    /// Beleg ohne Datei samt Buchung. So funktionieren Zahlungsabgleich, Mahnung und Auswertungen wie bei eigenen Belegen.
    fn document(&mut self, kind: &str, b: &Booking, contact: i64, splits: &[Split], due: &str) -> Res<i64> {
        let (c, co) = (self.c, self.co);
        let dir = b.counter.direction();
        let partner = text(c, "SELECT name FROM contacts WHERE id=?", params![contact])?;
        let lines = posting::build(&co.chart, &Posting { counter: b.counter.no().into(), counter_side: b.side, splits: splits.to_vec() })?;
        let gross: Cents = splits.iter().map(|s| s.gross).sum();
        let tax: Cents = lines.iter().filter(|l| l.role == "tax_in" || l.role == "tax_out" && dir == "ausgang").map(|l| l.debit - l.credit).sum::<Cents>().abs();
        let mut rates: Vec<String> = splits.iter().map(|s| tax::get(&s.tax).filter(|t| matches!(t.kind, tax::Kind::Input | tax::Kind::Output)).map_or(Satz::NULL, |t| t.rate).text()).collect();
        rates.sort();
        rates.dedup();
        exec(c, "INSERT INTO documents(company_id, direction, status, contact_id, partner, number, doc_date, due_date, gross, tax_amount, tax_rate, note, read_method, positions_json, touched, created, booked_at, takeover_id)
            VALUES(?,?,'gebucht',?,?,?,?,?,?,?,?,?,'umstieg',?,1,?,?,?)",
            params![co.id, dir, contact, partner, b.reference, b.date, due, gross, tax, rates.join("+"), b.text, json!(splits).to_string(), db::now(), db::now(), self.id])?;
        let doc = c.last_insert_rowid();
        let entry = db::insert_entry(c, co, &NewEntry { date: &b.date, kind, text: &partner, reference: &b.reference, counter: b.counter.no(), document_id: Some(doc), contact_id: Some(contact), open_item: true, ..Default::default() }, &lines)?;
        exec(c, "UPDATE entries SET takeover_id=? WHERE id=?", params![self.id, entry])?;
        exec(c, "UPDATE documents SET entry_id=? WHERE id=?", params![entry, doc])?;
        if let Some(list) = self.items.get_mut(b.counter.no()) {
            list.push(Item { id: doc, number: norm(&b.reference), date: b.date.clone(), open: gross, gross, entry });
        }
        Ok(doc)
    }

    // ---------- Buchungen ----------

    fn allowed(&self, splits: &[Split], date: &str) -> Res<()> {
        suggest::pruefe_datum(self.co, splits, date)?;
        suggest::deny_deduction(self.c, self.co, splits)?;
        suggest::check(self.c, self.co, splits)
    }

    /// Welche Seite trägt die Steuer? Das andere Konto wird zum Gegenkonto.
    fn orient(&mut self, soll: Konto, haben: Konto, code: Option<&str>) -> Res<(Konto, String, Konto, Side)> {
        if soll == haben {
            return Err(format!("Soll- und Haben-Konto sind gleich ({}).", soll.no()));
        }
        let (si, hi) = (self.info(&soll)?, self.info(&haben)?);
        if !si.auto.is_empty() && !hi.auto.is_empty() {
            return Err(format!("{} und {} rechnen die Steuer beide selbst aus. Diese Buchung erfasst du von Hand in zwei Schritten.", soll.no(), haben.no()));
        }
        let weight = |k: &Konto, i: &Info| match k {
            Konto::Person(_) => 4,
            _ if i.money() => 3,
            _ if i.kind == "ertrag" || i.kind == "aufwand" => 1,
            _ => 2,
        };
        let (ws, wh) = (weight(&soll, &si), weight(&haben, &hi));
        let taxed = code.and_then(tax::get).filter(|t| t.kind != tax::Kind::None);
        let on_haben = if !si.auto.is_empty() || !hi.auto.is_empty() {
            !hi.auto.is_empty()
        } else if ws != wh {
            ws > wh
        } else {
            matches!(taxed.map(|t| t.kind), Some(tax::Kind::Output | tax::Kind::Exempt))
        };
        let (acc, info, counter, side) = if on_haben { (haben, hi, soll, Side::Soll) } else { (soll, si, haben, Side::Haben) };
        if taxed.is_some() && (acc.person() || info.money()) {
            return Err("Der Steuerschlüssel passt nicht zu diesen Konten.".into());
        }
        if !info.auto.is_empty() && taxed.is_some_and(|t| t.code != info.auto) {
            return Err(format!("{} bringt seine Steuer selbst mit, in der Datei steht dazu ein anderer Steuerschlüssel.", acc.no()));
        }
        // In der Schweiz hängt die Art der Vorsteuer am Konto
        let code = if info.auto.is_empty() { self.co.land.passend(code.unwrap_or("OHNE"), acc.no()).to_string() } else { info.auto };
        Ok((acc, code, counter, side))
    }

    /// Steht genau diese Zeile schon in der Buchhaltung?
    fn known(&mut self, b: &Booking) -> Res<bool> {
        let lines = posting::build(&self.co.chart, &Posting { counter: b.counter.no().into(), counter_side: b.side, splits: b.splits()[..1].to_vec() })?;
        let base = &lines[1];
        let hits = rows(self.c, "SELECT l.id FROM entries e JOIN lines l ON l.entry_id=e.id WHERE e.company_id=? AND e.date=? AND e.reference=? AND e.counter=? AND l.role='base' AND l.account=? AND l.debit=? AND l.credit=? AND e.takeover_id IS NOT ?",
            params![self.co.id, b.date, b.reference, b.counter.no(), base.account, base.debit, base.credit, self.id])?;
        let hit = hits.iter().filter_map(|r| r["id"].as_i64()).find(|id| !self.used.contains(id));
        self.used.extend(hit);
        Ok(hit.is_some())
    }

    fn bookings(&mut self, list: &[(usize, Row)], m: &Mapping, info: &Datev) -> Res<()> {
        let ledger = has(m, "debit") && has(m, "credit") && !has(m, "counter") && !has(m, "soll");
        let mut all = if ledger { self.ledger_rows(list, m)? } else { self.pair_rows(list, m, info)? };
        all.sort_by(|a, b| (&a.date, a.line).cmp(&(&b.date, b.line)));
        // Doppelte aussortieren, bevor Zeilen zu Belegen zusammenwachsen
        let mut same: HashMap<String, usize> = HashMap::new();
        let mut fresh = vec![];
        for b in all {
            if self.known(&b)? {
                self.say(b.line, "doppelt", format!("Diese Buchung vom {} über {} gibt es schon. Ich lasse die Zeile aus.", de(&b.date), self.co.geld(b.total())));
                continue;
            }
            let key = format!("{}|{}|{:?}|{:?}|{}|{}", b.date, b.counter.no(), b.side, b.parts, b.reference, b.text);
            if let Some(first) = same.get(&key) {
                self.say(b.line, "hinweis", format!("Die Zeilen {first} und {} sind gleich. Ich übernehme beide.", b.line));
            }
            same.entry(key).or_insert(b.line);
            fresh.push(b);
        }
        // Belege zuerst, damit Zahlungen und Korrekturen ihren Posten finden. Zeilen derselben Rechnung werden ein Beleg.
        let mut first: HashSet<(String, String)> = HashSet::new();
        for b in &fresh {
            if b.grows() > 0 && !b.reference.is_empty() && self.invoice_like(b)? {
                first.insert((b.counter.no().into(), norm(&b.reference)));
            }
        }
        let mut docs: Vec<Vec<Booking>> = vec![];
        let mut group: HashMap<(String, String, String), usize> = HashMap::new();
        let mut rest = vec![];
        for b in fresh {
            let id = (b.counter.no().to_string(), norm(&b.reference));
            if !self.invoice_like(&b)? || b.grows() < 0 && !b.reference.is_empty() && (first.contains(&id) || self.open_doc(&b)?.is_some()) {
                rest.push(b);
            } else if b.reference.is_empty() {
                docs.push(vec![b]);
            } else {
                match group.get(&(id.0.clone(), id.1.clone(), b.date.clone())) {
                    Some(i) => docs[*i].push(b),
                    None => {
                        group.insert((id.0, id.1, b.date.clone()), docs.len());
                        docs.push(vec![b]);
                    }
                }
            }
        }
        for d in docs {
            let before = self.ok;
            self.step(d[0].line, |x| {
                let contact = x.person(d[0].counter.no(), "")?;
                // Belege stehen immer auf ihrer üblichen Seite, bei Gutschriften ist der Betrag negativ
                let mut b = d[0].clone();
                b.side = b.counter.usual();
                b.parts.clear();
                for o in &d {
                    let turn = if o.side == b.side { 1 } else { -1 };
                    b.parts.extend(o.parts.iter().cloned().map(|p| Part { gross: p.gross * turn, ..p }));
                }
                let splits = b.splits();
                x.allowed(&splits, &b.date)?;
                let kind = if splits.iter().all(|s| s.account == x.co.acc("vortrag")) { "eroeffnung" } else { "beleg" };
                x.document(kind, &b, contact, &splits, "")?;
                d.iter().for_each(|b| x.note(b));
                Ok(true)
            })?;
            if self.ok > before {
                self.ok += d.len() - 1;
            }
        }
        let mut loose = 0;
        for b in rest {
            self.step(b.line, |x| {
                loose += x.plain(&b)? as usize;
                x.note(&b);
                Ok(true)
            })?;
        }
        if loose > 0 {
            self.say(0, "hinweis", format!("{loose} {} auf Kunden- oder Lieferantenkonten passen zu keiner Rechnung. Sie stehen auf dem Konto, ein offener Posten wird dadurch aber nicht kleiner. Übernimm fehlende Rechnungen vorher als offene Posten.", if loose == 1 { "Buchung" } else { "Buchungen" }));
        }
        let made = int(self.c, "SELECT COUNT(*) FROM contacts WHERE takeover_id=? AND (name='Kunde '||debtor_no OR name='Lieferant '||creditor_no)", params![self.id])?;
        if made > 0 {
            self.say(0, "hinweis", format!("Für {made} {} nennt die Datei keinen Namen. Die Kontakte heißen vorläufig „Kunde 10001“ oder „Lieferant 70001“. Übernimmst du zuerst die Kontakte mit ihren Nummern, stimmen die Namen gleich.", if made == 1 { "Personenkonto" } else { "Personenkonten" }));
        }
        let day = text(self.c, "SELECT MAX(date) FROM transactions WHERE takeover_id=?", params![self.id])?;
        if !day.is_empty() {
            self.say(0, "hinweis", format!("Die Datei enthält Bankbuchungen bis {}. Lies Kontoauszüge erst ab dem Tag danach ein.", de(&day)));
        }
        Ok(())
    }

    fn note(&mut self, b: &Booking) {
        let t = b.total();
        self.debit += t.abs();
        self.credit += t.abs();
        let other = b.parts.iter().map(|p| p.konto.no()).collect::<Vec<_>>().join(", ");
        let counter = b.counter.no().to_string();
        let (soll, haben) = if (b.side == Side::Soll) == (t >= 0) { (counter, other) } else { (other, counter) };
        let code = b.parts.iter().filter_map(|p| tax::get(&p.code)).find(|t| t.kind != tax::Kind::None).map(|t| t.short).unwrap_or("");
        self.show(b.line, json!([de(&b.date), b.reference, b.text, soll, haben, code, t.abs()]));
    }

    /// Rechnung, Gutschrift oder vorgetragener Posten: Personenkonto gegen Ertrag, Aufwand, Anlage, Steuer oder Vortrag
    fn invoice_like(&mut self, b: &Booking) -> Res<bool> {
        if !b.counter.person() {
            return Ok(false);
        }
        for p in &b.parts {
            if p.konto.person() {
                return Ok(false);
            }
            let i = self.info(&p.konto)?;
            if i.money() || i.kind == "eigen" && i.key != "vortrag" {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Offener Posten, den diese Buchung verringert: gleiche Nummer, sonst ein einziger Posten mit genau diesem Betrag
    fn open_doc(&mut self, b: &Booking) -> Res<Option<(String, usize)>> {
        let no = b.counter.no().to_string();
        let Some(contact) = self.numbers.get(&no) else { return Ok(None) };
        if !self.items.contains_key(&no) {
            let list = rows(self.c, "SELECT d.id, d.number, d.doc_date, d.gross, d.entry_id, d.gross - COALESCE((SELECT SUM(amount) FROM allocations a WHERE a.document_id=d.id),0) open FROM documents d WHERE d.contact_id=? AND d.direction=? AND d.status='gebucht' ORDER BY d.doc_date, d.id", params![contact, b.counter.direction()])?
                .iter()
                .map(|r| {
                    let n = |k: &str| r[k].as_i64().unwrap_or(0);
                    Item { id: n("id"), number: norm(&s(r, "number")), date: s(r, "doc_date"), open: n("open"), gross: n("gross"), entry: n("entry_id") }
                })
                .collect();
            self.items.insert(no.clone(), list);
        }
        let less = -b.grows();
        let number = norm(&b.reference);
        let list = &self.items[&no];
        let fits = |i: &&Item| i.open.signum() == less.signum() && less != 0 && less.abs() <= i.open.abs();
        let hit = list.iter().position(|i| fits(&i) && !number.is_empty() && i.number == number).or_else(|| {
            let mut exact = list.iter().enumerate().filter(|(_, i)| fits(i) && i.open == less && i.date <= b.date).map(|x| x.0);
            exact.next().filter(|_| exact.next().is_none())
        });
        Ok(hit.map(|i| (no, i)))
    }

    /// Bucht Zahlungen, Umbuchungen und alles ohne Beleg. Liefert, ob eine Buchung auf ein Personenkonto keinen Posten fand.
    fn plain(&mut self, b: &Booking) -> Res<bool> {
        let (c, co) = (self.c, self.co);
        let sign = if b.side == Side::Soll { 1 } else { -1 };
        let mut banks = vec![];
        if self.info(&b.counter)?.bank() {
            banks.push((b.counter.no().to_string(), sign * b.total()));
        }
        for p in &b.parts {
            if self.info(&p.konto)?.bank() {
                banks.push((p.konto.no().to_string(), -sign * p.gross));
            }
        }
        if banks.len() == 2 && b.parts.len() == 1 {
            // Umbuchung zwischen zwei Bankkonten: wie sonst auch in zwei Schritten über den Geldtransit
            let step = |k: &Konto, side| Booking { counter: k.clone(), side, parts: vec![Part { konto: Konto::Sach(co.acc("transit")), code: "OHNE".into(), gross: b.total(), text: String::new() }], ..b.clone() };
            self.plain(&step(&b.counter, b.side))?;
            self.plain(&step(&b.parts[0].konto, b.side.other()))?;
            return Ok(false);
        }
        if banks.len() > 1 {
            return Err("Diese Buchung berührt mehrere Bankkonten. Erfasse sie von Hand.".into());
        }
        let splits = b.splits();
        self.allowed(&splits, &b.date)?;
        let mut contact = None;
        for k in std::iter::once(&b.counter).chain(b.parts.iter().map(|p| &p.konto)).filter(|k| k.person()) {
            let id = self.person(k.no(), "")?;
            contact = contact.or(Some(id));
        }
        let item = if b.counter.person() { self.open_doc(b)? } else { None };
        let doc = item.as_ref().map(|(no, i)| self.items[no][*i].clone());
        let partner = match contact {
            Some(id) => text(c, "SELECT name FROM contacts WHERE id=?", params![id])?,
            None => String::new(),
        };
        let label = [&b.text, &partner, &b.reference].into_iter().find(|t| !t.is_empty()).cloned().unwrap_or_else(|| "Übernommene Buchung".into());
        let tx = match banks.first() {
            Some((no, amount)) => Some(self.transaction(b, no, *amount, if partner.is_empty() { &label } else { &partner })?),
            None => None,
        };
        let lines = posting::build(&co.chart, &Posting { counter: b.counter.no().into(), counter_side: b.side, splits })?;
        let carried = std::iter::once(&b.counter).chain(b.parts.iter().map(|p| &p.konto)).any(|k| k.no() == co.acc("vortrag"));
        let kind = if doc.is_some() { "zahlung" } else if tx.is_some() { "bank" } else if carried { "eroeffnung" } else { "manuell" };
        let entry = db::insert_entry(c, co, &NewEntry { date: &b.date, kind, text: if doc.is_some() { &partner } else { &label }, reference: &b.reference, counter: b.counter.no(), document_id: doc.as_ref().map(|d| d.id), tx_id: tx, contact_id: contact, ..Default::default() }, &lines)?;
        exec(c, "UPDATE entries SET takeover_id=? WHERE id=?", params![self.id, entry])?;
        if let (Some(d), Some((no, i))) = (&doc, item) {
            let paid = -b.grows();
            exec(c, "INSERT INTO allocations(company_id, document_id, tx_id, entry_id, date, amount, item_entry, item_gross) VALUES(?,?,?,?,?,?,?,?)", params![co.id, d.id, tx, entry, b.date, paid, d.entry, d.gross])?;
            if let Some(x) = self.items.get_mut(&no).and_then(|l| l.get_mut(i)) {
                x.open -= paid;
            }
        }
        Ok(doc.is_none() && b.counter.person())
    }

    /// Zu jeder Bankbuchung gehört ein Umsatz, sonst passt der Kontostand nicht zur Buchhaltung.
    fn transaction(&mut self, b: &Booking, account: &str, amount: Cents, name: &str) -> Res<i64> {
        let bank = self.bank(account, &b.date)?;
        for r in rows(self.c, "SELECT id, status FROM transactions WHERE bank_id=? AND date=? AND amount=? AND takeover_id IS NOT ? ORDER BY status DESC, id", params![bank, b.date, amount, self.id])? {
            let id = r["id"].as_i64().unwrap_or(0);
            if !self.used_tx.insert(id) {
                continue;
            }
            if r["status"] == "offen" {
                exec(self.c, "UPDATE transactions SET status='erledigt', reason='Aus dem Import zugeordnet' WHERE id=?", params![id])?;
                return Ok(id);
            }
            return Err(format!("Eine Bankbewegung vom {} über {} ist schon gebucht. Nimm diese Zeile aus der Datei oder löse die vorhandene Zuordnung.", de(&b.date), self.co.geld(amount)));
        }
        self.txs += 1;
        let purpose = [&b.reference, &b.text].into_iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(" ");
        exec(self.c, "INSERT INTO transactions(company_id, bank_id, date, value_date, amount, name, purpose, status, reason, hash, takeover_id) VALUES(?,?,?,?,?,?,?,'erledigt','Aus einem anderen Programm übernommen',?,?)",
            params![self.co.id, bank, b.date, b.date, amount, name, purpose, format!("umstieg|{}|{}", self.id, self.txs), self.id])?;
        Ok(self.c.last_insert_rowid())
    }

    /// Eine Zeile je Buchungssatz
    fn pair_rows(&mut self, list: &[(usize, Row)], m: &Mapping, info: &Datev) -> Res<Vec<Booking>> {
        let mut out = vec![];
        for (line, r) in list {
            let g = |k: &str| get(r, m, k);
            let line = *line;
            self.step(line, |x| {
                let date = info.date(&g("date")).ok_or_else(|| unread("Datum", &g("date")))?;
                let (raw, mut turn) = info.amount(r, &g("amount"))?;
                let (gross, mark) = amount(&raw, &g("side")).ok_or_else(|| unread("Betrag", &raw))?;
                if gross == 0 {
                    x.say(line, "hinweis", "Der Betrag ist 0. Diese Zeile lasse ich aus.");
                    return Ok(false);
                }
                let (mut soll, mut haben) = if g("soll").is_empty() && g("haben").is_empty() {
                    turn ^= mark == Some(Side::Haben);
                    (konto(&g("account"), x.len)?, konto(&g("counter"), x.len)?)
                } else {
                    (konto(&g("soll"), x.len)?, konto(&g("haben"), x.len)?)
                };
                if turn ^ (gross < 0) {
                    std::mem::swap(&mut soll, &mut haben);
                }
                db::check_open_period(x.co, &date)?;
                let mut income = false;
                for k in [&soll, &haben] {
                    income |= x.info(k)?.kind == "ertrag";
                }
                let code = tax_code(x.co.land, &g("tax"), info.bu, income, &date)?;
                let (konto, code, counter, side) = x.orient(soll, haben, code)?;
                out.push(Booking { line, date, counter, side, parts: vec![Part { konto, code, gross: gross.abs(), text: g("text") }], reference: g("reference"), text: g("text") });
                Ok(false)
            })?;
        }
        Ok(out)
    }

    /// Mehrere Zeilen je Buchungssatz, eine je Konto. Steuerzeilen wandern zurück in ihre Kosten- oder Erlöszeile.
    fn ledger_rows(&mut self, list: &[(usize, Row)], m: &Mapping) -> Res<Vec<Booking>> {
        struct Leg {
            line: usize,
            konto: Konto,
            /// Soll positiv
            amount: Cents,
            text: String,
        }
        #[derive(Default)]
        struct Group {
            line: usize,
            date: String,
            reference: String,
            text: String,
            legs: Vec<Leg>,
            broken: bool,
        }
        let mut groups: Vec<Group> = vec![];
        let mut index: HashMap<String, usize> = HashMap::new();
        let numbered = has(m, "group");
        for (line, r) in list {
            let g = |k: &str| get(r, m, k);
            let line = *line;
            let date = tabelle::date(&g("date"));
            let key = format!("{}|{}", if numbered { g("group") } else { g("reference") }, date.clone().unwrap_or_default());
            let i = *index.entry(key).or_insert_with(|| {
                groups.push(Group { line, date: date.clone().unwrap_or_default(), reference: g("reference"), text: g("text"), ..Default::default() });
                groups.len() - 1
            });
            // Fehlt eine Zeile, stimmt die ganze Buchung nicht
            let whole = std::mem::replace(&mut groups[i].broken, true);
            let group = &mut groups[i];
            self.step(line, |x| {
                date.ok_or_else(|| unread("Datum", &g("date")))?;
                let side = |k: &str| match g(k) {
                    v if v.is_empty() => Ok(0),
                    v => money::parse(&v).ok_or_else(|| unread("Betrag", &v)),
                };
                let leg = Leg { line, konto: konto(&g("account"), x.len)?, amount: side("debit")? - side("credit")?, text: g("text") };
                x.info(&leg.konto)?;
                if leg.amount != 0 {
                    group.legs.push(leg);
                }
                group.broken = whole;
                Ok(false)
            })?;
        }
        let mut out = vec![];
        for g in groups {
            self.step(g.line, |x| {
                if g.broken {
                    return Err("Eine Zeile dieser Buchung hat einen Fehler, deshalb fehlt die ganze Buchung.".into());
                }
                if g.legs.is_empty() {
                    return Ok(false);
                }
                let sum: Cents = g.legs.iter().map(|p| p.amount).sum();
                if sum != 0 {
                    return Err(format!("Soll und Haben dieser Buchung unterscheiden sich um {}.", x.co.geld(sum.abs())));
                }
                db::check_open_period(x.co, &g.date)?;
                struct Base<'b> {
                    leg: &'b Leg,
                    info: Info,
                    code: &'static str,
                    gross: Cents,
                }
                // Auf einem Steuerkonto können mehrere Sätze laufen. Welcher gemeint ist, zeigt der Nettobetrag daneben.
                let (mut base, mut taxes): (Vec<Base>, Vec<(&Leg, Vec<&'static tax::TaxCode>)>) = (vec![], vec![]);
                for leg in &g.legs {
                    let info = x.info(&leg.konto)?;
                    let codes = x.co.land.schluessel_auf(&info.key);
                    if codes.is_empty() { base.push(Base { leg, info, code: "OHNE", gross: leg.amount }) } else { taxes.push((leg, codes)) }
                }
                for (t, codes) in taxes {
                    let off = |b: &Base, k: &tax::TaxCode| (money::tax_from_net(b.leg.amount, k.rate) - t.amount).abs();
                    let free = |b: &Base| b.code == "OHNE" && !b.leg.konto.person() && !b.info.money() && b.leg.amount.signum() == t.amount.signum();
                    let hit = base.iter().enumerate().filter(|(_, b)| free(b)).flat_map(|(i, b)| codes.iter().map(move |k| (i, *k, off(b, k)))).filter(|h| h.2 <= 2 && h.1.gueltig(&g.date)).min_by_key(|h| (if codes.len() > 1 { h.2 } else { 0 }, h.0));
                    let (i, code, _) = hit.ok_or_else(|| format!("Die Steuer von {} auf Konto {} passt zu keiner anderen Zeile der Buchung.", x.co.geld(t.amount.abs()), t.konto.no()))?;
                    let hit = &mut base[i];
                    hit.code = code.code;
                    hit.gross += t.amount;
                    if money::tax_from_gross(hit.gross, code.rate) != t.amount {
                        x.say(t.line, "hinweis", "Netto und Steuer runden sich hier um einen Cent anders. Der Bruttobetrag bleibt gleich.");
                    }
                }
                // Das Gegenkonto steht allein auf seiner Seite, am liebsten ein Kunde, Lieferant oder Geldkonto
                let alone = |i: usize| base.iter().enumerate().all(|(j, o)| i == j || o.gross.signum() != base[i].gross.signum());
                let rank = |b: &Base| if b.leg.konto.person() { 3 } else if b.info.money() { 2 } else { (b.code == "OHNE" && b.info.auto.is_empty()) as i32 };
                let pick = (0..base.len()).filter(|i| alone(*i)).max_by_key(|i| rank(&base[*i])).filter(|_| base.len() > 1);
                let pick = pick.ok_or("Diese Buchung hat mehrere Konten auf beiden Seiten. Teile sie in der Datei auf oder erfasse sie von Hand.")?;
                let c = base.remove(pick);
                let side = if c.gross > 0 { Side::Soll } else { Side::Haben };
                let mut parts = vec![];
                for b in base {
                    let auto = b.info.auto.clone();
                    // Bei fester Steuer im Konto muss die Steuerzeile dazugehören, sonst wäre der Betrag netto
                    if !auto.is_empty() && b.code != auto && tax::get(&auto).is_some_and(|t| matches!(t.kind, tax::Kind::Input | tax::Kind::Output)) {
                        return Err(format!("Zum Konto {} fehlt in dieser Buchung die passende Steuerzeile.", b.leg.konto.no()));
                    }
                    parts.push(Part { konto: b.leg.konto.clone(), code: if auto.is_empty() { b.code.into() } else { auto }, gross: b.gross.abs(), text: b.leg.text.clone() });
                }
                out.push(Booking { line: g.line, date: g.date.clone(), counter: c.leg.konto.clone(), side, parts, reference: g.reference.clone(), text: g.text.clone() });
                Ok(false)
            })?;
        }
        Ok(out)
    }

    // ---------- Anfangsbestände ----------

    fn balances(&mut self, list: &[(usize, Row)], m: &Mapping) -> Res<()> {
        let date = match self.o.date.as_str() {
            d if !db::valid_date(d) => return Err("Bitte gib an, von welchem Tag die Salden sind.".into()),
            // Der Anfangsbestand am 1. Januar ist der Endbestand am 31. Dezember
            d if d.ends_with("-01-01") => {
                let d = db::add_days(d, -1);
                self.say(0, "hinweis", format!("Salden zum 1. Januar sind der Stand am Ende des Vortags. Ich buche sie zum {}, dann stehen sie im neuen Jahr als Anfangswert.", de(&d)));
                d
            }
            d => d.to_string(),
        };
        db::check_open_period(self.co, &date)?;
        let mut read = vec![];
        for (line, r) in list {
            let g = |k: &str| get(r, m, k);
            let line = *line;
            let no = g("account");
            if !no.starts_with(|c: char| c.is_ascii_digit()) {
                // Überschriften und Summenzeilen gehören zu fast jeder Saldenliste
                continue;
            }
            self.step(line, |x| {
                let k = konto(&no, x.len)?;
                let v = match g("saldo") {
                    v if !v.is_empty() => amount(&v, &g("side")).map(|(v, side)| if side == Some(Side::Haben) { -v } else { v }).ok_or_else(|| unread("Saldo", &v))?,
                    _ => {
                        let side = |k: &str| match g(k) {
                            v if v.is_empty() => Ok(0),
                            v => money::parse(&v).ok_or_else(|| unread("Betrag", &v)),
                        };
                        side("debit")? - side("credit")?
                    }
                };
                read.push((line, k, g("name"), v));
                Ok(false)
            })?;
        }
        // Kunden und Lieferanten stehen verdichtet auf dem Sammelkonto. Ist es dabei, zählen die Einzelkonten nicht noch einmal.
        let control = [self.co.acc("forderungen"), self.co.acc("verbindlichkeiten")];
        let listed = [0, 1].map(|i| read.iter().any(|r| r.1 == Konto::Sach(control[i].clone())));
        let mut seen: HashMap<String, usize> = HashMap::new();
        let mut open = [0, 0];
        for (line, k, name, v) in read {
            let side = (k.direction() == "eingang") as usize;
            if k.person() && listed[side] {
                continue;
            }
            if v > 0 { self.debit += v } else { self.credit -= v }
            // Österreich führt die Privatkonten in der Neunerklasse, sie gehören zum Anfangsbestand
            let book = self.accounts.get(k.no()).is_some_and(|i| !i.key.is_empty() && i.key != "vortrag");
            if k.no().starts_with('9') && !k.person() && !book {
                continue;
            }
            if let Some(first) = seen.insert(k.no().into(), line) {
                self.say(line, "fehler", format!("Das Konto {} steht schon in Zeile {first}.", k.no()));
                continue;
            }
            if k.person() {
                open[side] += v;
                continue;
            }
            if let Some(i) = control.iter().position(|c| c == k.no()) {
                open[i] += v;
                continue;
            }
            if v == 0 {
                continue;
            }
            self.step(line, |x| {
                let info = x.sach(k.no(), &name)?;
                let had = row(x.c, "SELECT SUM(l.debit-l.credit) v FROM entries e JOIN lines l ON l.entry_id=e.id AND l.role='counter' WHERE e.company_id=? AND e.kind='eroeffnung' AND e.open_item=0 AND e.counter=? AND NOT EXISTS (SELECT 1 FROM entries x WHERE x.storno_of=e.id)", params![x.co.id, k.no()])?;
                if let Some(had) = had.and_then(|r| r["v"].as_i64()) {
                    if had == v {
                        x.say(line, "doppelt", format!("Der Anfangsbestand von {} ist schon gebucht.", k.no()));
                        return Ok(false);
                    }
                    return Err(format!("Für das Konto {} steht schon ein anderer Anfangsbestand von {} in den Büchern. Ändere ihn zuerst oder nimm den früheren Import zurück.", k.no(), x.co.geld(had)));
                }
                if info.bank() {
                    let bank = x.bank(k.no(), &date)?;
                    x.change("bank_accounts", bank, "opening", &v.to_string())?;
                    x.change("bank_accounts", bank, "opening_date", &date)?;
                }
                let split = Split { account: x.co.acc("vortrag"), tax: "OHNE".into(), gross: v.abs(), text: String::new() };
                let side = if v > 0 { Side::Soll } else { Side::Haben };
                let lines = posting::build(&x.co.chart, &Posting { counter: k.no().into(), counter_side: side, splits: vec![split] })?;
                let label = db::account_name(x.c, x.co.id, k.no())?;
                let entry = db::insert_entry(x.c, x.co, &NewEntry { date: &date, kind: "eroeffnung", text: &format!("Anfangsbestand {label}"), counter: k.no(), ..Default::default() }, &lines)?;
                exec(x.c, "UPDATE entries SET takeover_id=? WHERE id=?", params![x.id, entry])?;
                x.show(line, json!([k.no(), label, v.max(0), (-v).max(0)]));
                Ok(true)
            })?;
        }
        for (i, what) in ["Forderungen an Kunden", "Verbindlichkeiten bei Lieferanten"].iter().enumerate() {
            if open[i] != 0 {
                self.say(0, "hinweis", format!("{what} ({}) entstehen aus den einzelnen Rechnungen. Übernimm sie als offene Posten, hier stehen sie nur in der Summenprobe.", self.co.geld(open[i].abs())));
            }
        }
        let gap = self.debit - self.credit;
        if gap != 0 {
            self.say(0, "fehler", format!("Soll und Haben unterscheiden sich um {}. Es fehlt ein Konto oder ein Vorzeichen ist falsch.", self.co.geld(gap.abs())));
        }
        Ok(())
    }
}

// ---------- Kleine Helfer ----------

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}

fn get(r: &Row, m: &Mapping, k: &str) -> String {
    m.get(k).copied().flatten().and_then(|i| r.get(i)).map(|v| v.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default()
}

fn unread(what: &str, v: &str) -> String {
    if v.trim().is_empty() { format!("{what} fehlt.") } else { format!("{what} „{}“ ist nicht lesbar.", v.chars().take(40).collect::<String>()) }
}

fn side_of(v: &str) -> Option<Side> {
    match v.trim().to_uppercase().as_str() {
        "S" | "SOLL" | "D" => Some(Side::Soll),
        "H" | "HABEN" | "C" => Some(Side::Haben),
        _ => None,
    }
}

/// Betrag mit Kennzeichen aus eigener Spalte oder direkt dahinter („1.234,56 H“)
fn amount(v: &str, side: &str) -> Option<(Cents, Option<Side>)> {
    let v = v.trim();
    let digits = v.trim_end_matches(char::is_alphabetic);
    let tail = side_of(&v[digits.len()..]);
    Some((money::parse(if tail.is_some() { digits } else { v })?, side_of(side).or(tail)))
}

/// ausgang (Kunde), eingang (Lieferant) oder beide
fn direction(v: &str) -> Option<&'static str> {
    let v = norm(v);
    let any = |w: &[&str]| w.iter().any(|x| v.contains(x));
    match (any(&["kund", "debitor", "ausgang", "forderung", "customer", "verkauf"]), any(&["lieferant", "kreditor", "eingang", "verbindlichkeit", "supplier", "vendor", "einkauf"])) {
        (true, true) => Some("beide"),
        (true, false) => Some("ausgang"),
        (false, true) => Some("eingang"),
        _ => None,
    }
}

/// Sagt die Überschrift der Nummernspalte, ob es Kunden oder Lieferanten sind? Nur, wenn es nicht beide Spalten gibt.
fn column_role(head: &Row, m: &Mapping) -> Option<&'static str> {
    let of = |h: &String| direction(h).filter(|d| *d != "beide");
    let own = m.get("account").copied().flatten().and_then(|i| head.get(i)).and_then(of)?;
    let numbers = ["kundennummer", "lieferantennummer", "debitorennummer", "kreditorennummer"];
    let clash = head.iter().filter(|h| numbers.contains(&norm(h).as_str())).filter_map(of).any(|d| d != own);
    (!clash).then_some(own)
}

/// Ausweichspalten der Lexware-Vorlage: Lieferadresse, wenn die Rechnungsadresse leer ist, und Mobil- statt Geschäftsnummer
#[derive(Default)]
struct Spare(HashMap<&'static str, usize>);

const PLACE: [&str; 4] = ["street", "zip", "city", "country"];

impl Spare {
    fn new(head: &Row, m: &Mapping) -> Spare {
        let mapped = |k: &str| m.get(k).copied().flatten().and_then(|i| head.get(i)).map(|h| norm(h)).unwrap_or_default();
        let at = |n: &str| head.iter().position(|h| norm(h) == n);
        let mut out = Spare::default();
        if mapped("street").ends_with("rechnungsadresse") {
            out.0.extend(PLACE.into_iter().zip(["straßelieferadresse", "plzlieferadresse", "ortlieferadresse", "landlieferadresse"]).filter_map(|(k, n)| at(n).map(|i| (k, i))));
        }
        if mapped("phone") == "geschäftlichrufnummer" {
            out.0.extend(at("mobilrufnummer").map(|i| ("phone", i)));
        }
        out
    }

    /// Wert der zugeordneten Spalte, sonst der Ausweichspalte. Eine Anschrift bleibt dabei zusammen.
    fn get(&self, r: &Row, m: &Mapping, k: &str) -> String {
        let v = get(r, m, k);
        let empty = if PLACE.contains(&k) { PLACE[..3].iter().all(|k| get(r, m, k).is_empty()) } else { v.is_empty() };
        match self.0.get(k).filter(|_| empty).and_then(|i| r.get(*i)) {
            Some(x) => x.split_whitespace().collect::<Vec<_>>().join(" "),
            None => v,
        }
    }
}

/// Ländernamen, wie andere Programme sie ausschreiben: die EU, die Nachbarn und häufige Handelspartner. Ohne Angabe gilt das eigene Land.
fn country(v: &str, own: &'static str) -> Option<String> {
    let v = norm(v);
    let known = [
        ("deutschland", "DE"), ("germany", "DE"), ("d", "DE"), ("", own), ("österreich", "AT"), ("austria", "AT"), ("a", "AT"), ("schweiz", "CH"), ("switzerland", "CH"), ("liechtenstein", "LI"),
        ("niederlande", "NL"), ("frankreich", "FR"), ("italien", "IT"), ("spanien", "ES"), ("portugal", "PT"), ("polen", "PL"), ("belgien", "BE"), ("luxemburg", "LU"), ("dänemark", "DK"), ("irland", "IE"),
        ("schweden", "SE"), ("finnland", "FI"), ("norwegen", "NO"), ("island", "IS"), ("tschechien", "CZ"), ("tschechischerepublik", "CZ"), ("slowakei", "SK"), ("ungarn", "HU"), ("slowenien", "SI"), ("kroatien", "HR"),
        ("rumänien", "RO"), ("bulgarien", "BG"), ("griechenland", "GR"), ("zypern", "CY"), ("malta", "MT"), ("estland", "EE"), ("lettland", "LV"), ("litauen", "LT"),
        ("vereinigteskönigreich", "GB"), ("großbritannien", "GB"), ("england", "GB"), ("türkei", "TR"), ("ukraine", "UA"), ("vereinigtestaaten", "US"), ("vereinigtestaatenvonamerika", "US"), ("usa", "US"), ("kanada", "CA"), ("china", "CN"), ("japan", "JP"),
    ];
    known.iter().find(|x| x.0 == v).map(|x| x.1.to_string()).or_else(|| (v.len() == 2 && v.is_ascii()).then(|| v.to_uppercase()))
}

/// „19 %“, „19,00“, „8,1“ und die Excel-Schreibweisen „0,19“ und „0,081“
fn percent(v: &str) -> Option<Satz> {
    let t = v.replace('%', "");
    let t = t.trim();
    let part = t.strip_prefix("0,").or(t.strip_prefix("0.")).map(|r| r.trim_end_matches('0')).filter(|r| !v.contains('%') && !r.is_empty());
    match part {
        Some(r) if r.len() <= 3 && r.bytes().all(|b| b.is_ascii_digit()) => format!("{r:0<3}").parse().ok().map(Satz::zehntel),
        Some(_) => None,
        None => Satz::lesen(t),
    }
}

/// Steuerschlüssel aus der Datei. `bu` heißt: Die Spalte enthält DATEV-Schlüssel, keine Prozentsätze.
fn tax_code(land: Land, v: &str, bu: bool, income: bool, date: &str) -> Res<Option<&'static str>> {
    let v = v.trim();
    if v.chars().all(|c| c == '0') {
        return Ok(None);
    }
    if tax::get(&v.to_uppercase()).is_some() {
        return land.schluessel(&v.to_uppercase()).map(|t| Some(t.code));
    }
    if bu {
        let key = v.trim_start_matches('0');
        return land.regeln().steuer.iter().find(|t| !t.bu.is_empty() && t.bu == key).map(|t| Some(t.code)).ok_or_else(|| format!("Den Steuerschlüssel {v} kennt Buchhaltungspro nicht. Erfasse diese Buchung von Hand oder frag deine Steuerberatung."));
    }
    let digits: String = v.chars().filter(|c| c.is_ascii_digit() || ",.%".contains(*c)).collect();
    match percent(digits.trim_start_matches(['.', ','])) {
        Some(Satz::NULL) => Ok(None),
        Some(r) if land.kennt_satz(r, date) => {
            let up = v.to_lowercase();
            let out = if up.contains("vorsteuer") || up.contains("vst") { false } else { income || up.contains("umsatzsteuer") || up.contains("ust") };
            Ok(Some(if out { land.umsatzsteuer(r, date) } else { land.vorsteuer(r, date) }))
        }
        _ => Err(format!("Den Steuersatz „{v}“ kennt Buchhaltungspro nicht. Möglich sind {} Prozent.", land.saetze_text(date))),
    }
}

/// Das ähnlichste Konto aus dem mitgelieferten Kontenrahmen
fn like(co: &Company, no: &str) -> &'static chart::Acc {
    let n: i64 = no.parse().unwrap_or(0);
    let all = co.regeln().konten;
    all.iter()
        .filter(|a| a.form.is_empty() || a.form == co.form())
        .filter(|a| !["forderungen", "verbindlichkeiten", "vortrag", "bank", "bank2", "bank3"].contains(&a.key))
        .min_by_key(|a| {
            let m = co.acc(a.key);
            let same = m.bytes().zip(no.bytes()).take_while(|(a, b)| a == b).count();
            let gap = n - m.parse::<i64>().unwrap_or(0);
            // Gleicher Anfang zählt am meisten, danach das nächstkleinere Konto
            (3 - same.min(3), gap < 0, gap.abs())
        })
        .unwrap_or(&all[0])
}

// ---------- DATEV-Format ----------

#[derive(Default)]
struct Datev {
    is: bool,
    /// Die Steuerspalte enthält Schlüssel statt Prozentsätze
    bu: bool,
    from: String,
    to: String,
    year: String,
    /// Spalte der Generalumkehr
    reversal: usize,
}

impl Datev {
    /// Was die Datei enthält, steht als Kategorie in ihrem Kopf
    fn kind(all: &[Row]) -> Res<&'static str> {
        let g = |i: usize| all.first().and_then(|h| h.get(i)).map(|v| v.trim()).unwrap_or("");
        match g(2) {
            "21" => Ok("buchungen"),
            "16" => Ok("kontakte"),
            "20" => Err("Das sind Kontenbeschriftungen. Zieh sie zusammen mit dem Buchungsstapel ins Fenster, dann bekommen neue Konten daraus ihren Namen.".into()),
            _ => Err(format!("Das ist kein Buchungsstapel, sondern ein anderer DATEV-Export ({}). Lesen kann ich Buchungsstapel und die Stammdaten der Debitoren und Kreditoren.", if g(3).is_empty() { "ohne Bezeichnung" } else { g(3) })),
        }
    }

    /// Länge der Sachkonten laut Kopf
    fn digits(all: &[Row]) -> Res<usize> {
        let len = all.first().and_then(|h| h.get(13)).and_then(|v| v.trim().parse().ok()).unwrap_or(4);
        if (4..=8).contains(&len) { Ok(len) } else { Err("Die Länge der Sachkonten in der DATEV-Datei passt nicht. Möglich sind vier bis acht Stellen.".into()) }
    }

    /// Bringt Debitoren und Kreditoren (Kategorie 16) in die Form einer gewöhnlichen Kontaktliste.
    /// Die ersten zehn Spalten stehen nach der Beschreibung von DATEV fest, die übrigen zählen nur mit passender Überschrift.
    fn partners(all: &[Row]) -> Vec<Row> {
        let head = all.get(1).cloned().unwrap_or_default();
        let at = |names: &[&str]| head.iter().skip(10).position(|h| names.contains(&norm(h).as_str())).map(|i| i + 10);
        let (street, zip, city, land) = (at(&["straße"]), at(&["postleitzahl", "plz"]), at(&["ort"]), at(&["land"]));
        let (phone, mail, iban) = (at(&["telefon"]), at(&["email"]), at(&["ibannr1", "iban1", "iban"]));
        let title = ["Konto", "Firma", "Vorname", "Nachname", "Straße", "PLZ", "Ort", "Land", "USt-IdNr.", "Telefon", "E-Mail", "IBAN"].map(String::from).to_vec();
        let mut out = vec![all.first().cloned().unwrap_or_default(), title];
        out.extend(all.iter().skip(2).map(|r| {
            let g = |i: usize| r.get(i).map(|v| v.trim().to_string()).unwrap_or_default();
            let o = |i: Option<usize>| i.map(&g).unwrap_or_default();
            let pick = |l: [String; 2]| l.into_iter().find(|v| !v.is_empty()).unwrap_or_default();
            if r.iter().all(|v| v.trim().is_empty()) {
                return vec![];
            }
            let (firm, mut last) = (g(1), pick([g(3), g(5)]));
            if firm.is_empty() && last.is_empty() {
                last = g(7);
            }
            let vat = if g(9).is_empty() || g(9).starts_with(char::is_alphabetic) { g(9) } else { format!("{}{}", g(8), g(9)) };
            vec![g(0), firm, g(4), last, o(street), o(zip), o(city), pick([o(land), g(8)]), vat, o(phone), o(mail), o(iban)]
        }));
        out
    }

    /// Kontenbeschriftungen (Kategorie 20): Konto, Beschriftung, Sprache
    fn labels(all: &[Row]) -> Res<BTreeMap<String, String>> {
        let len = Datev::digits(all)?;
        let mut out = BTreeMap::new();
        for r in all.iter().skip(2) {
            let g = |i: usize| r.get(i).map(|v| v.trim()).unwrap_or("");
            let Ok(Konto::Sach(no)) = konto(g(0), len) else { continue };
            if g(1).is_empty() {
                continue;
            }
            // Gibt es ein Konto in mehreren Sprachen, gewinnt Deutsch
            if g(2).starts_with("de") { out.insert(no, g(1).to_string()); } else { out.entry(no).or_insert_with(|| g(1).to_string()); }
        }
        Ok(out)
    }

    /// Liest den Kopf der Datei: Zeitraum, Länge der Sachkonten und was die Vorschau dazu zeigt
    fn read(all: &[Row], co: &Company) -> Res<(Datev, usize, Value)> {
        let h = all.first().ok_or("Die Datei ist leer.")?;
        let g = |i: usize| h.get(i).map(|v| v.trim()).unwrap_or("");
        let len = Datev::digits(all)?;
        if g(2) == "16" {
            // Personenkonten haben in jedem Kontenrahmen dieselbe Bedeutung, ein Zeitraum fehlt hier
            return Ok((Datev { is: true, ..Default::default() }, len, json!({ "berater": g(10), "mandant": g(11), "from": "", "to": "", "title": g(3), "chart": "" })));
        }
        let skr = g(26);
        if !skr.is_empty() && format!("SKR{skr:0>2}") != co.chart {
            return Err(format!("Der Stapel nutzt den Kontenrahmen SKR{skr:0>2}, deine Firma {}. Dieselben Nummern bedeuten dort andere Konten. Lege für die Übernahme eine Firma mit dem passenden Kontenrahmen an.", co.chart));
        }
        let day = |i: usize| tabelle::date(g(i)).unwrap_or_default();
        let (from, to, start) = (day(14), day(15), day(12));
        if start.is_empty() && from.is_empty() {
            return Err("Im Kopf des Stapels fehlt das Wirtschaftsjahr. Ohne Jahr lassen sich die Belegdaten nicht lesen.".into());
        }
        let reversal = datev::columns().iter().position(|c| c.starts_with("Generalumkehr")).unwrap_or(usize::MAX);
        let year = if from.is_empty() { start[..4].to_string() } else { from[..4].to_string() };
        let info = json!({ "berater": g(10), "mandant": g(11), "from": from, "to": to, "title": g(16), "chart": co.chart });
        Ok((Datev { is: true, bu: true, from, to, year, reversal }, len, info))
    }

    fn mapping() -> Mapping {
        [("amount", 0), ("side", 1), ("account", 6), ("counter", 7), ("tax", 8), ("date", 9), ("reference", 10), ("text", 13)].into_iter().map(|(k, i)| (k.to_string(), Some(i))).collect()
    }

    /// Im Stapel steht nur Tag und Monat. Das Jahr kommt aus dem Zeitraum im Kopf.
    fn date(&self, v: &str) -> Option<String> {
        if !self.is {
            return tabelle::date(v);
        }
        let v = format!("{:0>4}", v.trim());
        if v.len() != 4 || !v.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let years = [self.year.as_str(), self.to.get(..4).unwrap_or(&self.year)].map(|y| format!("{y}-{}-{}", &v[2..], &v[..2]));
        let inside = |d: &&String| db::valid_date(d) && (self.from.is_empty() || **d >= self.from) && (self.to.is_empty() || **d <= self.to);
        years.iter().find(inside).or(years.iter().find(|d| db::valid_date(d))).cloned()
    }

    /// Betrag der Zeile und ob eine Generalumkehr die Seiten tauscht
    fn amount(&self, r: &Row, v: &str) -> Res<(String, bool)> {
        if !self.is {
            return Ok((v.into(), false));
        }
        let g = |i: usize| r.get(i).map(|v| v.trim()).unwrap_or("");
        if money::parse(g(12)).unwrap_or(0) != 0 {
            return Err("Diese Zeile enthält Skonto in einer eigenen Spalte. Erfasse sie von Hand.".into());
        }
        let foreign = !g(2).is_empty() && g(2) != "EUR";
        if foreign && (g(4).is_empty() || g(5) != "EUR") {
            return Err(format!("Der Betrag steht in {}. Für die Übernahme brauche ich Euro.", g(2)));
        }
        Ok((if foreign { g(4).into() } else { v.into() }, ["1", "G"].contains(&g(self.reversal))))
    }
}

// ---------- Vorschau, Übernahme und Rücknahme ----------

/// Kopfzeile finden: die Zeile, in der die meisten bekannten Spaltennamen stehen. Davor stehen oft Firmenname und Zeitraum.
fn head(kind: &str, all: &[Row]) -> Res<usize> {
    let mut best = (1, None);
    for (i, r) in all.iter().take(30).enumerate() {
        let n = detect(kind, r)?.values().flatten().count();
        if n > best.0 {
            best = (n, Some(i));
        }
    }
    Ok(best.1.or_else(|| all.iter().position(|r| r.iter().filter(|c| !c.is_empty()).count() >= 2)).unwrap_or(0))
}

/// Erkennt an den Überschriften, was in einer Tabelle steckt. Reicht das nicht, entscheidet der Mensch.
fn guess(all: &[Row]) -> Res<&'static str> {
    // Kontoauszüge haben einen Tag und einen Betrag, aber keine Buchungskonten
    let bank = bank_import::detect(&all[head("buchungen", all)?]);
    let bank = bank.date.is_some() && (bank.amount.is_some() || bank.debit.is_some());
    for kind in ["buchungen", "posten", "anfangsbestaende", "kontakte"] {
        let r = &all[head(kind, all)?];
        let m = detect(kind, r)?;
        let person = detect("kontakte", r)?;
        let any = |m: &Mapping, l: &[&str]| l.iter().any(|k| has(m, k));
        let fits = match kind {
            "buchungen" => true,
            "posten" => any(&m, &["number", "due"]),
            "anfangsbestaende" => !bank && !any(&person, &["street", "zip", "email", "phone"]),
            _ => !bank && any(&person, &["first_name", "role", "street", "zip", "city", "vat_id", "iban", "email", "phone"]),
        };
        if fits && missing(kind, &m).is_empty() {
            return Ok(kind);
        }
    }
    Err(if bank {
        "Das sieht nach einem Kontoauszug aus. Den liest du unter „Bank“ ein. Ist es etwas anderes, wähle aus, was sie enthält.".into()
    } else {
        "Ich erkenne nicht, was in dieser Datei steckt. Wähle aus, was sie enthält.".into()
    })
}

/// Liest die Tabelle. Hat niemand gesagt, was darin steckt, entscheiden die Überschriften.
fn open(bytes: &[u8], o: &Options) -> Res<(tabelle::Sheet, String)> {
    let mut t = tabelle::read(bytes, &o.sheet)?;
    if t.format == "DATEV" {
        let kind = Datev::kind(&t.rows)?;
        if kind == "kontakte" {
            t.rows = Datev::partners(&t.rows);
        }
        return Ok((t, kind.into()));
    }
    let kind = |t: &tabelle::Sheet| -> Res<String> {
        if o.kind.is_empty() {
            return guess(&t.rows).map(String::from);
        }
        let miss = missing(&o.kind, &detect(&o.kind, &t.rows[head(&o.kind, &t.rows)?])?);
        if miss.is_empty() { Ok(o.kind.clone()) } else { Err(miss.join(", ")) }
    };
    match kind(&t) {
        Ok(k) => Ok((t, k)),
        Err(m) => {
            // Vorne in einer Arbeitsmappe steht oft nur ein Deckblatt
            if o.sheet.is_empty() {
                for n in t.sheets.iter().skip(1) {
                    if let Some((x, k)) = tabelle::read(bytes, n).ok().and_then(|x| kind(&x).ok().map(|k| (x, k))) {
                        return Ok((x, k));
                    }
                }
            }
            // Mit fester Art ordnet der Mensch die Spalten selbst zu
            if o.kind.is_empty() { Err(m) } else { Ok((t, o.kind.clone())) }
        }
    }
}

/// Was in der Datei steckt, ohne sie zu prüfen. Ein ZIP zerfällt in seine Tabellen, jede davon läuft danach einzeln durch die Vorschau.
/// Kontenbeschriftungen sind kein eigener Import, sie benennen nur neue Konten. Eine leere Art heißt: Das entscheidet der Mensch.
pub fn recognize(bytes: &[u8], p: &Value) -> Res<Value> {
    let o = options(p)?;
    let zip = bytes.starts_with(b"PK") && !o.name.to_lowercase().ends_with(".xlsx");
    let mut pack = if zip { tabelle::unpack(bytes)? } else { tabelle::Packed { files: vec![(o.name.clone(), bytes.to_vec())], skipped: vec![] } };
    // In der Reihenfolge der Namen, damit dasselbe ZIP immer gleich abläuft
    pack.files.sort_by(|a, b| a.0.cmp(&b.0));
    let (mut files, mut labels) = (vec![], BTreeMap::new());
    for (name, data) in pack.files {
        let head = tabelle::read(&data, "").ok().filter(|t| t.format == "DATEV" && t.rows.first().and_then(|r| r.get(2)).is_some_and(|c| c.trim() == "20"));
        if let Some(t) = head {
            labels.extend(Datev::labels(&t.rows)?);
            continue;
        }
        let kind = open(&data, &Options::default()).map(|x| x.1).unwrap_or_default();
        files.push(json!({ "name": name, "kind": kind, "b64": if zip { B64.encode(&data) } else { String::new() } }));
    }
    Ok(json!({ "files": files, "labels": labels, "skipped": pack.skipped }))
}

/// Führt die Übernahme aus und beschreibt sie. Ob sie bleibt, entscheidet der Aufrufer.
fn run(c: &Connection, co: &Company, bytes: &[u8], o: &Options) -> Res<Value> {
    let (t, kind) = open(bytes, o)?;
    if t.format == "DATEV" && !co.land.kann("datev") {
        return Err(format!("Das ist eine Datei im DATEV-Format. Für Firmen {} lese ich sie nicht, weil ihre Konten und Schlüssel dort nicht gelten. Nimm eine Tabelle als CSV oder Excel.", co.regeln().ort));
    }
    let mut info = Datev::default();
    let (mut len, mut about) = (4, Value::Null);
    let at;
    let mapping;
    if t.format == "DATEV" {
        (info, len, about) = Datev::read(&t.rows, co)?;
        at = 1;
        mapping = if kind == "kontakte" { detect(&kind, &t.rows[1])? } else { Datev::mapping() };
    } else {
        at = head(&kind, &t.rows)?;
        mapping = match &o.mapping {
            Some(m) => m.clone(),
            None => detect(&kind, &t.rows[at])?,
        };
    }
    let header = t.rows.get(at).cloned().unwrap_or_default();
    // Ob eine Spalte Schlüssel oder Prozentsätze enthält, sagt ihre Überschrift
    let tax_head = mapping.get("tax").copied().flatten().and_then(|i| header.get(i)).map(|h| norm(h)).unwrap_or_default();
    info.bu |= tax_head.contains("schlüssel") || tax_head.starts_with("bu");
    let list: Vec<(usize, Row)> = t.rows.iter().enumerate().skip(at + 1).filter(|(_, r)| r.iter().any(|x| !x.trim().is_empty())).map(|(i, r)| (i + 1, r.clone())).collect();
    let own = co.regeln().waehrung;
    let foreign = |c: &str| format!("Der Betrag lautet auf {c}, die Bücher dieser Firma auf {own}. Trage ihn in {own} in die Datei ein.");
    let mut abroad = vec![];
    if !info.is && kind != "kontakte" {
        if let Some(c) = ["amount", "debit", "credit", "saldo"].iter().filter_map(|k| mapping.get(*k).copied().flatten().and_then(|i| header.get(i))).find_map(|h| bank_import::head_currency(h, own)) {
            return Err(foreign(&c));
        }
        abroad = list.iter().filter_map(|(line, r)| bank_import::row_currency(&header, r, own).map(|c| (*line, foreign(&c)))).collect();
    }
    let list: Vec<(usize, Row)> = list.into_iter().filter(|(line, _)| !abroad.iter().any(|a| a.0 == *line)).collect();
    let miss = missing(&kind, &mapping);
    let hash: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    let known = row(c, "SELECT created FROM takeovers WHERE company_id=? AND sha256=? AND kind=? AND undone=''", params![co.id, format!("{hash}{}", t.sheet), kind])?;
    exec(c, "INSERT INTO takeovers(company_id, kind, name, format, sha256, created) VALUES(?,?,?,?,?,?)", params![co.id, kind, o.name, t.format, format!("{hash}{}", t.sheet), db::now()])?;
    let id = c.last_insert_rowid();
    let mut x = Run::new(c, co, o, id, len)?;
    let total = list.len() + abroad.len();
    abroad.into_iter().for_each(|(line, m)| x.say(line, "fehler", m));
    if miss.is_empty() {
        match kind.as_str() {
            "kontakte" => x.contacts(&list, &mapping, &header)?,
            "posten" => x.open_items(&list, &mapping)?,
            "buchungen" => x.bookings(&list, &mapping, &info)?,
            _ => x.balances(&list, &mapping)?,
        }
    }
    let count = |l: &str| x.issues.iter().filter(|i| i.level == l).count();
    let (errors, doubles) = (count("fehler"), count("doppelt"));
    let blocked = if !miss.is_empty() {
        format!("Ordne noch zu: {}.", miss.join(", "))
    } else if let Some(k) = &known {
        format!("Diese Datei hast du am {} schon übernommen. Nimm den früheren Import zurück, wenn du sie noch einmal einlesen willst.", de(&s(k, "created")))
    } else if kind == "anfangsbestaende" && errors > 0 {
        "Anfangsbestände übernehme ich nur vollständig. Behebe zuerst die Fehler in der Liste.".into()
    } else if x.ok > 0 {
        String::new()
    } else if errors > 0 {
        "In keiner Zeile stimmen alle Angaben. Prüfe die Zuordnung der Spalten.".into()
    } else if doubles > 0 {
        "Alles aus dieser Datei ist schon da.".into()
    } else {
        "In der Datei stehen keine Zeilen zum Übernehmen.".into()
    };
    x.issues.sort_by_key(|i| (match i.level { "fehler" => 0, "doppelt" => 1, _ => 2 }, i.line));
    exec(c, "UPDATE takeovers SET count=?, debit=?, credit=?, detail_json=? WHERE id=?", params![x.ok as i64, x.debit, x.credit, json!({ "fehler": errors, "doppelt": doubles, "zeilen": total }).to_string(), id])?;
    let sample_head: &[&str] = match kind.as_str() {
        "kontakte" => &["Name", "Art", "Ort", "Konto"],
        "posten" => &["Kontakt", "Art", "Nummer", "Datum", "Fällig", "Offen"],
        "buchungen" => &["Datum", "Beleg", "Text", "Soll", "Haben", "Steuer", "Betrag"],
        _ => &["Konto", "Bezeichnung", "Soll", "Haben"],
    };
    // Ohne Art, ohne sprechende Nummernspalte und ohne DATEV-Nummern muss der Mensch sagen, ob es Kunden oder Lieferanten sind
    let ask_role = kind == "kontakte" && !info.is && !has(&mapping, "role") && column_role(&header, &mapping).is_none();
    let fields: Vec<Value> = if info.is { vec![] } else { fields(&kind)?.iter().map(|x| json!([x.key, x.label])).collect() };
    let mut uses: HashMap<String, usize> = HashMap::new();
    if !x.unknown.is_empty() {
        for (_, r) in &list {
            let nos: HashSet<String> = ["account", "counter", "soll", "haben"].iter().filter_map(|k| konto(&get(r, &mapping, k), len).ok()).map(|k| k.no().to_string()).collect();
            nos.into_iter().for_each(|no| *uses.entry(no).or_default() += 1);
        }
    }
    let accounts: Vec<Value> = x.unknown.iter().map(|(no, n)| json!({ "no": no, "name": n.name, "like": n.like, "auto": n.auto, "count": uses.get(no) })).collect();
    Ok(json!({
        "id": id, "kind": kind, "title": title(&kind), "format": t.format, "sheets": t.sheets, "sheet": t.sheet, "header": header, "rows": list.iter().take(3).map(|r| &r.1).collect::<Vec<_>>(),
        "fields": fields, "mapping": mapping, "about": about, "total": total, "count": x.ok, "errors": errors, "duplicates": doubles, "issues": x.issues.iter().take(300).collect::<Vec<_>>(), "more_issues": x.issues.len().saturating_sub(300),
        "debit": x.debit, "credit": x.credit, "accounts": accounts, "sample_head": sample_head, "sample": x.sample, "blocked": blocked, "ask_role": ask_role,
    }))
}

fn options(p: &Value) -> Res<Options> {
    serde_json::from_value(p.clone()).map_err(|_| "Die Angaben zum Import sind unvollständig.".to_string())
}

/// Bucht zur Probe und nimmt alles wieder zurück.
pub fn preview(c: &Connection, co: &Company, bytes: &[u8], p: &Value) -> Res<Value> {
    let o = options(p)?;
    c.execute_batch("SAVEPOINT probe").map_err(db::e)?;
    let r = run(c, co, bytes, &o);
    c.execute_batch("ROLLBACK TO probe; RELEASE probe").map_err(db::e)?;
    r
}

/// Darf die Übernahme so laufen? Der Grund steht im Fehler.
pub fn ready(v: &Value, p: &Value) -> Res<()> {
    if let Some(m) = v["blocked"].as_str().filter(|m| !m.is_empty()) {
        return Err(m.into());
    }
    if v["errors"] != 0 && p["skip"] != true {
        return Err("Einige Zeilen haben Fehler. Bestätige, dass ich sie auslassen darf, oder korrigiere die Datei.".into());
    }
    Ok(())
}

pub fn import(c: &Connection, co: &Company, bytes: &[u8], p: &Value, backup: &str) -> Res<Value> {
    let o = options(p)?;
    let mut v = run(c, co, bytes, &o)?;
    ready(&v, p)?;
    let id = v["id"].as_i64().unwrap_or(0);
    exec(c, "UPDATE takeovers SET backup=? WHERE id=?", params![backup, id])?;
    audit(c, co.id, "übernommen", "umstieg", id, &format!("{} aus „{}“ übernommen: {} Zeilen", title(&s(&v, "kind")), o.name, v["count"]),
        json!({ "format": v["format"], "fehler": v["errors"], "doppelt": v["duplicates"], "soll": v["debit"], "haben": v["credit"], "sicherung": backup }))?;
    // Offene Zahlungen passen jetzt vielleicht zu einem der neuen Posten
    v["matched"] = json!(matching::auto_match(c, co)?.len());
    v["backup"] = json!(backup);
    Ok(v)
}

/// Warum sich ein Import nicht mehr zurücknehmen lässt. Leer heißt: es geht.
fn stuck(c: &Connection, id: i64) -> Res<String> {
    // Auch Storni und Zahlungen, die später dazukamen, gehören dazu
    let locked = int(c, "SELECT COUNT(*) FROM entries e WHERE e.locked=1 AND (e.takeover_id=?1 OR e.storno_of IN (SELECT id FROM entries WHERE takeover_id=?1) OR e.document_id IN (SELECT id FROM documents WHERE takeover_id=?1) OR e.tx_id IN (SELECT id FROM transactions WHERE takeover_id=?1))", params![id])?;
    if locked > 0 {
        return Ok("Ein Teil davon ist festgeschrieben.".into());
    }
    if int(c, "SELECT COUNT(*) FROM payment_items WHERE document_id IN (SELECT id FROM documents WHERE takeover_id=?)", params![id])? > 0 {
        return Ok("Ein Posten daraus steht in einer Zahlungsdatei. Nimm sie zuerst unter „Rechnungen bezahlen“ mit „Nicht verwendet“ zurück.".into());
    }
    Ok(String::new())
}

pub fn list(c: &Connection, co: &Company) -> Res<Value> {
    let mut out = rows(c, "SELECT t.id, t.kind, t.name, t.format, t.count, t.debit, t.credit, t.backup, t.detail_json, t.created, t.undone,
        (SELECT COUNT(DISTINCT a.entry_id) FROM allocations a JOIN documents d ON d.id=a.document_id JOIN entries e ON e.id=a.entry_id WHERE d.takeover_id=t.id AND e.takeover_id IS NOT t.id) payments
        FROM takeovers t WHERE t.company_id=? ORDER BY t.id DESC", params![co.id])?;
    for t in &mut out {
        t["title"] = json!(title(&s(t, "kind")));
        t["stuck"] = json!(if s(t, "undone").is_empty() { stuck(c, t["id"].as_i64().unwrap_or(0))? } else { String::new() });
    }
    Ok(json!(out))
}

/// Nimmt einen Import ganz zurück. Was inzwischen anderswo gebraucht wird, bleibt stehen und wird genannt.
pub fn undo(c: &Connection, co: &Company, id: i64) -> Res<Value> {
    let t = row(c, "SELECT * FROM takeovers WHERE id=? AND company_id=?", params![id, co.id])?.ok_or("Diesen Import gibt es nicht.")?;
    if !s(&t, "undone").is_empty() {
        return Err("Dieser Import ist schon zurückgenommen.".into());
    }
    let why = stuck(c, id)?;
    if !why.is_empty() {
        return Err(format!("Dieser Import lässt sich nicht mehr zurücknehmen. {why}"));
    }
    let today = db::today();
    let p = params![id];
    // Spätere Zahlungen auf übernommene Posten lösen, die Bankbewegung wird wieder offen
    let mut released = 0;
    while let Some(e) = row(c, "SELECT e.id FROM entries e JOIN allocations a ON a.entry_id=e.id JOIN documents d ON d.id=a.document_id WHERE d.takeover_id=?1 AND e.takeover_id IS NOT ?1 AND e.kind='zahlung' LIMIT 1", p)? {
        matching::release(c, co, e["id"].as_i64().unwrap_or(0), &today)?;
        released += 1;
    }
    // Eigene Buchungen, die inzwischen an übernommenen Bankbewegungen hängen
    for e in rows(c, "SELECT DISTINCT tx_id FROM entries WHERE takeover_id IS NOT ?1 AND tx_id IN (SELECT id FROM transactions WHERE takeover_id=?1)", p)? {
        matching::reset(c, co, &matching::load(c, co, e["tx_id"].as_i64().unwrap_or(0))?, &today)?;
    }
    exec(c, "UPDATE transactions SET status='offen', auto=0, reason='' WHERE takeover_id IS NOT ?1 AND id IN (SELECT tx_id FROM entries WHERE takeover_id=?1)", p)?;
    exec(c, "DELETE FROM entries WHERE storno_of IN (SELECT id FROM entries WHERE takeover_id=?1 OR document_id IN (SELECT id FROM documents WHERE takeover_id=?1))", p)?;
    exec(c, "DELETE FROM entries WHERE takeover_id=?1 OR document_id IN (SELECT id FROM documents WHERE takeover_id=?1)", p)?;
    exec(c, "DELETE FROM documents WHERE takeover_id=?1", p)?;
    exec(c, "DELETE FROM transactions WHERE takeover_id=?1", p)?;
    // Geänderte Felder nur zurücksetzen, wenn sie noch so sind, wie der Import sie gesetzt hat
    for x in rows(c, "SELECT object, object_id, field, before, after FROM takeover_changes WHERE takeover_id=? ORDER BY id DESC", p)? {
        let (table, field, after) = (s(&x, "object"), s(&x, "field"), s(&x, "after"));
        // Eine Kontonummer, auf der inzwischen gebucht ist, muss bleiben
        if field.ends_with("tor_no") && int(c, "SELECT COUNT(*) FROM lines l JOIN entries e ON e.id=l.entry_id WHERE e.company_id=? AND l.account=?", params![co.id, after])? > 0 {
            continue;
        }
        exec(c, &format!("UPDATE {table} SET {field}=? WHERE id=? AND CAST({field} AS TEXT)=?"), params![x["before"].as_str(), x["object_id"].as_i64(), after])?;
    }
    let mut kept = vec![];
    // Ein Bankkonto mit eigenen Umsätzen bleibt, ohne den übernommenen Anfangsbestand
    exec(c, "UPDATE bank_accounts SET opening=0 WHERE takeover_id=?1 AND NOT EXISTS (SELECT 1 FROM entries e WHERE e.company_id=bank_accounts.company_id AND e.kind='eroeffnung' AND e.counter=bank_accounts.account)", p)?;
    for b in rows(c, "SELECT id, name, opening<>0 OR iban<>'' OR EXISTS(SELECT 1 FROM transactions t WHERE t.bank_id=b.id) OR EXISTS(SELECT 1 FROM payment_runs r WHERE r.bank_id=b.id) used FROM bank_accounts b WHERE takeover_id=?1", p)? {
        if b["used"] == 1 {
            kept.push(format!("Bankkonto {}", s(&b, "name")));
        } else {
            exec(c, "DELETE FROM bank_accounts WHERE id=?", params![b["id"].as_i64()])?;
        }
    }
    for k in rows(c, "SELECT id, name, EXISTS(SELECT 1 FROM documents d WHERE d.contact_id=k.id) OR EXISTS(SELECT 1 FROM invoices i WHERE i.contact_id=k.id) OR EXISTS(SELECT 1 FROM recurring r WHERE r.contact_id=k.id) OR EXISTS(SELECT 1 FROM entries e WHERE e.contact_id=k.id) used FROM contacts k WHERE takeover_id=?1", p)? {
        if k["used"] == 1 {
            kept.push(s(&k, "name"));
        } else {
            exec(c, "DELETE FROM aliases WHERE contact_id=?", params![k["id"].as_i64()])?;
            exec(c, "DELETE FROM contacts WHERE id=?", params![k["id"].as_i64()])?;
        }
    }
    for a in rows(c, "SELECT no FROM accounts WHERE takeover_id=?1", p)? {
        let no = s(&a, "no");
        let used = int(c, "SELECT EXISTS(SELECT 1 FROM lines l JOIN entries e ON e.id=l.entry_id WHERE e.company_id=?1 AND l.account=?2) OR EXISTS(SELECT 1 FROM documents WHERE company_id=?1 AND positions_json LIKE '%\"'||?2||'\"%') OR EXISTS(SELECT 1 FROM rules WHERE company_id=?1 AND template_json LIKE '%\"'||?2||'\"%')", params![co.id, no])?;
        if used == 1 {
            kept.push(format!("Konto {no}"));
        } else {
            exec(c, "DELETE FROM accounts WHERE company_id=? AND no=?", params![co.id, no])?;
        }
    }
    // Was bleibt, gehört ab jetzt dir und nicht mehr zum Import
    for table in ["bank_accounts", "contacts", "accounts"] {
        exec(c, &format!("UPDATE {table} SET takeover_id=NULL WHERE takeover_id=?1"), p)?;
    }
    exec(c, "UPDATE takeovers SET undone=? WHERE id=?", params![db::now(), id])?;
    audit(c, co.id, "zurückgenommen", "umstieg", id, &format!("Import „{}“ mit {} Zeilen zurückgenommen", s(&t, "name"), t["count"]), json!({ "geblieben": kept, "geloeste_zahlungen": released }))?;
    Ok(json!({ "kept": kept, "released": released }))
}
