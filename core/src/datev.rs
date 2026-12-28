//! DATEV-Buchungsstapel als CSV.
//!
//! Aufbau (EXTF 700, Kategorie 21, Version 13) am 25.12.2026 mit Beschreibung und Musterdatei von DATEV verglichen (developer.datev.de).
//! Nicht mit dem DATEV-Prüfprogramm geprüft und nicht in einer Kanzlei importiert.
//! Die App weist darauf hin, die Datei vor echtem Einsatz mit der Steuerberatung zu testen.
use crate::{
    db::{self, de, rows, Company, Res},
    money::{self, Cents},
    posting::{self, Posting, Side, Split},
    reports, tax,
};
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

const VERSION: &str = "13";
const HEAD: &[&str] = &[
    "Umsatz (ohne Soll/Haben-Kz)", "Soll/Haben-Kennzeichen", "WKZ Umsatz", "Kurs", "Basis-Umsatz", "WKZ Basis-Umsatz", "Konto", "Gegenkonto (ohne BU-Schlüssel)", "BU-Schlüssel", "Belegdatum",
    "Belegfeld 1", "Belegfeld 2", "Skonto", "Buchungstext", "Postensperre", "Diverse Adressnummer", "Geschäftspartnerbank", "Sachverhalt", "Zinssperre", "Beleglink",
];
const MID: &[&str] = &[
    "KOST1 - Kostenstelle", "KOST2 - Kostenstelle", "Kost-Menge", "EU-Land u. UStID (Bestimmung)", "EU-Steuersatz (Bestimmung)", "Abw. Versteuerungsart", "Sachverhalt L+L", "Funktionsergänzung L+L",
    "BU 49 Hauptfunktionstyp", "BU 49 Hauptfunktionsnummer", "BU 49 Funktionsergänzung",
];
const TAIL: &[&str] = &[
    "Stück", "Gewicht", "Zahlweise", "Forderungsart", "Veranlagungsjahr", "Zugeordnete Fälligkeit", "Skontotyp", "Auftragsnummer", "Buchungstyp", "USt-Schlüssel (Anzahlungen)", "EU-Land (Anzahlungen)",
    "Sachverhalt L+L (Anzahlungen)", "EU-Steuersatz (Anzahlungen)", "Erlöskonto (Anzahlungen)", "Herkunft-Kz", "Buchungs GUID", "KOST-Datum", "SEPA-Mandatsreferenz", "Skontosperre", "Gesellschaftername",
    "Beteiligtennummer", "Identifikationsnummer", "Zeichnernummer", "Postensperre bis", "Bezeichnung SoBil-Sachverhalt", "Kennzeichen SoBil-Buchung", "Festschreibung", "Leistungsdatum",
    "Datum Zuord. Steuerperiode", "Fälligkeit", "Generalumkehr (GU)", "Steuersatz", "Land", "Abrechnungsreferenz", "BVV-Position", "EU-Land u. UStID (Ursprung)", "EU-Steuersatz (Ursprung)", "Abw. Skontokonto",
];

pub fn columns() -> Vec<String> {
    let mut v: Vec<String> = HEAD.iter().map(|s| s.to_string()).collect();
    for i in 1..=8 {
        v.push(format!("Beleginfo - Art {i}"));
        v.push(format!("Beleginfo - Inhalt {i}"));
    }
    v.extend(MID.iter().map(|s| s.to_string()));
    for i in 1..=20 {
        v.push(format!("Zusatzinformation - Art {i}"));
        v.push(format!("Zusatzinformation - Inhalt {i}"));
    }
    v.extend(TAIL.iter().map(|s| s.to_string()));
    v
}

#[derive(Debug, Clone, Serialize)]
pub struct Record {
    pub amount: Cents,
    /// S oder H, bezogen auf das Feld Konto
    pub side: char,
    pub account: String,
    pub counter: String,
    pub bu: String,
    pub date: String,
    pub reference: String,
    pub text: String,
    pub locked: bool,
    pub entry_id: i64,
}

#[derive(Debug, Serialize)]
pub struct Batch {
    pub records: Vec<Record>,
    pub warnings: Vec<String>,
    pub debit: Cents,
    /// Summe der enthaltenen Buchungen laut Journal
    pub journal_sum: Cents,
    /// Konto für Konto gegen das Journal gerechnet, ohne Abweichung
    pub checked: bool,
    pub file_name: String,
    #[serde(skip)]
    pub csv: String,
}

/// Belegfeld 1 erlaubt nur wenige Zeichen.
fn clean_ref(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric() || "$%&*+-/".contains(*c)).take(36).collect()
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\"").replace(['\r', '\n', ';'], " "))
}

pub fn build(c: &Connection, co: &Company, from: &str, to: &str, locked_only: bool) -> Res<Batch> {
    co.land.braucht("datev")?;
    if !db::valid_date(from) || !db::valid_date(to) || from > to {
        return Err("Bitte einen gültigen Zeitraum wählen.".into());
    }
    if from[..4] != to[..4] {
        return Err("Ein Buchungsstapel darf nur ein Wirtschaftsjahr umfassen. Exportiere die Jahre einzeln.".into());
    }
    let info = db::row(c, "SELECT datev_berater, datev_mandant FROM companies WHERE id=?", params![co.id])?.ok_or("Firma nicht gefunden.")?;
    let mut warnings = vec![];
    let num = |k: &str| info[k].as_str().unwrap_or("").trim().to_string();
    let (mut berater, mut mandant) = (num("datev_berater"), num("datev_mandant"));
    if berater.is_empty() || mandant.is_empty() {
        warnings.push("Berater- oder Mandantennummer fehlt. Es stehen Platzhalter in der Datei (1001 und 1). Trage die Nummern deiner Kanzlei in den Einstellungen ein.".to_string());
        berater = if berater.is_empty() { "1001".into() } else { berater };
        mandant = if mandant.is_empty() { "1".into() } else { mandant };
    }
    let mut records = vec![];
    let mut skipped = 0;
    let (mut draft, mut no_ref) = (0, 0);
    let mut journal_sum = 0;
    // Konto für Konto: Buchungen im Journal minus das, was ein Import aus der Datei buchen würde
    let mut diff: BTreeMap<String, Cents> = BTreeMap::new();
    let entries = rows(c, "SELECT id, date, CASE WHEN storno_of IS NOT NULL AND (SELECT kind FROM entries o WHERE o.id=entries.storno_of)='eroeffnung' THEN 'eroeffnung' ELSE kind END kind, text, reference, counter, locked FROM entries WHERE company_id=? AND date BETWEEN ? AND ? ORDER BY date, id", params![co.id, from, to])?;
    for en in entries {
        let s = |k: &str| en[k].as_str().unwrap_or("").to_string();
        let locked = en["locked"].as_i64() == Some(1);
        if s("kind") == "eroeffnung" {
            skipped += 1;
            continue;
        }
        if !locked {
            draft += 1;
            if locked_only {
                continue;
            }
        }
        if s("kind") == "beleg" && s("reference").is_empty() {
            no_ref += 1;
        }
        let id = en["id"].as_i64().unwrap_or(0);
        let lines = db::entry_lines(c, id)?;
        for l in &lines {
            *diff.entry(l.account.clone()).or_default() += l.debit - l.credit;
            if l.role == "counter" {
                journal_sum += l.debit + l.credit;
            }
        }
        for b in lines.iter().filter(|l| l.role == "base") {
            let code = tax::get(&b.tax).ok_or("Unbekannter Steuerschlüssel in einer Buchung.")?;
            let mut signed = b.debit - b.credit;
            // DATEV rechnet mit dem Bruttobetrag. Bei § 13b und Erwerb ist er gleich dem Nettobetrag.
            if matches!(code.kind, tax::Kind::Input | tax::Kind::Output) {
                signed += lines.iter().filter(|l| l.split == b.split && l.role.starts_with("tax_")).map(|l| l.debit - l.credit).sum::<Cents>();
            }
            let auto = db::text(c, "SELECT auto FROM accounts WHERE company_id=? AND no=?", params![co.id, b.account])?;
            let text = if b.text.is_empty() || b.text == s("text") { s("text") } else { format!("{} {}", s("text"), b.text) };
            let bu = if auto.is_empty() { code.bu } else { "" };
            // Der Import kennt nur Konten, Betrag, Seite und Schlüssel. Daraus muss dieselbe Buchung entstehen.
            let seen = if !auto.is_empty() { auto.as_str() } else { tax::TAX_CODES.iter().find(|t| !bu.is_empty() && t.bu == bu).map(|t| t.code).unwrap_or("OHNE") };
            let other = db::text(c, "SELECT auto FROM accounts WHERE company_id=? AND no=?", params![co.id, s("counter")])?;
            let side = if signed > 0 { Side::Haben } else { Side::Soll };
            // Steht ein Automatikkonto auf der anderen Seite, rechnet der Import dort Steuer heraus
            let seen_as = if auto.is_empty() && !other.is_empty() {
                Posting { counter: b.account.clone(), counter_side: side.other(), splits: vec![Split { account: s("counter"), tax: other, gross: signed.abs(), text: String::new() }] }
            } else {
                Posting { counter: s("counter"), counter_side: side, splits: vec![Split { account: b.account.clone(), tax: seen.into(), gross: signed.abs(), text: String::new() }] }
            };
            for l in posting::build(&co.chart, &seen_as)? {
                *diff.entry(l.account).or_default() -= l.debit - l.credit;
            }
            records.push(Record {
                amount: signed.abs(),
                // Das Sachkonto steht im Gegenkonto, also gilt für "Konto" die andere Seite.
                side: if signed > 0 { 'H' } else { 'S' },
                account: s("counter"),
                counter: b.account.clone(),
                bu: bu.into(),
                date: s("date"),
                reference: clean_ref(&s("reference")),
                text: text.chars().take(60).collect(),
                locked,
                entry_id: id,
            });
        }
    }
    if skipped > 0 {
        warnings.push(format!("{skipped} Eröffnungsbuchung(en) sind nicht enthalten. Anfangswerte stimmt die Kanzlei selbst ab."));
    }
    if draft > 0 {
        warnings.push(if locked_only { format!("{draft} Buchungen sind nicht festgeschrieben und fehlen in der Datei.") } else { format!("{draft} Buchungen sind noch nicht festgeschrieben.") });
    }
    if no_ref > 0 {
        warnings.push(format!("{no_ref} Buchungen haben keine Belegnummer."));
    }
    for (bu, what) in [("94", "§ 13b"), ("95", "§ 13b ohne Vorsteuerabzug")] {
        if records.iter().any(|r| r.bu == bu) {
            warnings.push(format!("Für {what} nutzt die Datei den Schlüssel {bu}. Lass die Zuordnung zu EU oder Drittland in der Kanzlei prüfen."));
        }
    }
    let old = if co.chart == "SKR04" { "4185" } else { "8195" };
    if records.iter().any(|r| r.counter == old && r.date.as_str() >= "2026") {
        warnings.push(format!("Auf dem Konto {old} stehen Erlöse aus einer früheren Fassung der App. Im DATEV-Kontenrahmen 2026 ist es gesperrt, sag deiner Kanzlei, dass sie auf {} gehören.", co.acc("erloese_klein")));
    }

    let shifted = db::int(c, "SELECT COUNT(*) FROM documents WHERE company_id=? AND direction='ausgang' AND status='gebucht' AND service_date<>'' AND doc_date BETWEEN ? AND ? AND substr(service_date,1,7)<>substr(doc_date,1,7)", params![co.id, from, to])?;
    if shifted > 0 && co.vat_method == "soll" {
        warnings.push(format!("Bei {} liegt die Leistung in einem anderen Monat als die Rechnung. Das Leistungsdatum steht nicht in der Datei, sag es deiner Kanzlei dazu.", if shifted == 1 { "einer Rechnung".to_string() } else { format!("{shifted} Rechnungen") }));
    }
    diff.retain(|_, v| *v != 0);
    if !diff.is_empty() {
        let list: Vec<String> = diff.iter().map(|(no, v)| format!("{no} um {} €", money::fmt(*v))).collect();
        warnings.insert(0, format!("Die Datei weicht vom Journal ab: {}.", reports::enumerate(&list)));
    }

    let debit: Cents = records.iter().map(|r| r.amount).sum();
    let all_locked = !records.is_empty() && records.iter().all(|r| r.locked);
    let d = |s: &str| s.replace('-', "");
    // Die Bezeichnung im Kopf darf laut Musterdatei keinen Bindestrich enthalten
    let title: String = if from[..7] == to[..7] { format!("Buchungen {}/{}", &from[5..7], &from[..4]) } else { format!("Buchungen {} bis {}/{}", &from[5..7], &to[5..7], &from[..4]) };
    let stamp = chrono::Local::now().format("%Y%m%d%H%M%S000").to_string();
    let header = [
        quote("EXTF"), "700".into(), "21".into(), quote("Buchungsstapel"), VERSION.into(), stamp, "".into(), quote("BP"), quote(""), quote(""), berater.clone(), mandant.clone(), format!("{}0101", &from[..4]), "4".into(),
        d(from), d(to), quote(&title), quote(""), "1".into(), "0".into(), if all_locked { "1" } else { "0" }.into(), quote("EUR"), "".into(), quote(""), "".into(), "".into(), quote(&co.chart[3..]), "".into(), "".into(), quote(""), quote(""),
    ];
    let cols = columns();
    let lock_col = cols.iter().position(|c| c == "Festschreibung").unwrap_or(0);
    let mut csv = header.join(";");
    csv.push_str("\r\n");
    csv.push_str(&cols.join(";"));
    csv.push_str("\r\n");
    for r in &records {
        let mut f = vec![String::new(); cols.len()];
        f[0] = money::fmt(r.amount).replace('.', "");
        f[1] = quote(&r.side.to_string());
        f[2] = quote("EUR");
        f[6] = r.account.clone();
        f[7] = r.counter.clone();
        f[8] = quote(&r.bu);
        f[9] = format!("{}{}", &r.date[8..10], &r.date[5..7]);
        f[10] = quote(&r.reference);
        f[13] = quote(&r.text);
        f[lock_col] = if r.locked { "1" } else { "0" }.into();
        csv.push_str(&f.join(";"));
        csv.push_str("\r\n");
    }
    Ok(Batch { records, warnings, debit, journal_sum, checked: diff.is_empty(), file_name: format!("EXTF_Buchungsstapel_{}_{}.csv", d(from), d(to)), csv })
}

/// DATEV erwartet Windows-1252. Zeichen außerhalb werden ersetzt.
pub fn encode(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| match c {
            '€' => 0x80,
            '„' => 0x84,
            '“' => 0x93,
            '”' => 0x94,
            '–' => 0x96,
            '—' => 0x97,
            '’' => 0x92,
            c if (c as u32) < 0x80 || (0xA0..=0xFF).contains(&(c as u32)) => c as u32 as u8,
            _ => b'?',
        })
        .collect()
}

pub fn describe(b: &Batch, from: &str, to: &str) -> Value {
    serde_json::json!({ "count": b.records.len(), "sum": b.debit, "journal_sum": b.journal_sum, "checked": b.checked, "warnings": b.warnings, "file_name": b.file_name, "period": format!("{} bis {}", de(from), de(to)), "records": b.records.iter().take(200).collect::<Vec<_>>() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spalten_stehen_an_ihrem_platz() {
        let c = columns();
        assert_eq!(c.len(), 125);
        assert_eq!(c[6], "Konto");
        assert_eq!(c[8], "BU-Schlüssel");
        assert_eq!(c[13], "Buchungstext");
        assert_eq!(c[36], "KOST1 - Kostenstelle");
        assert_eq!(c[113], "Festschreibung");
        assert_eq!(c[114], "Leistungsdatum");
    }

    #[test]
    fn zeichensatz_und_felder() {
        assert_eq!(encode("Ä€ß"), vec![0xC4, 0x80, 0xDF]);
        assert_eq!(clean_ref("RE 2026/01#ä"), "RE2026/01");
        assert_eq!(quote("a\"b;c"), "\"a\"\"b c\"");
    }
}
