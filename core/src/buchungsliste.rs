//! Buchungen als Tabelle (CSV und Excel) für Firmen in Österreich und der Schweiz, wo es keinen DATEV-Stapel gibt.
//!
//! Das ist ein eigenes, offenes Format und keines einer Kanzlei-Software. Die App sagt das dazu.
//! Die Überschriften sind die, die der Umstieg erkennt. Eine gesicherte Liste lässt sich deshalb wieder einlesen.
use crate::{
    db::{self, de, rows, Company, Res},
    land::Land,
    money::Cents,
    posting::{self, Posting, Side, Split},
    reports, tax,
};
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap},
    io::{Cursor, Write},
};

pub const KOPF: [&str; 19] = [
    "Buchungsnummer", "Datum", "Belegnummer", "Buchungstext", "Konto", "Kontobezeichnung", "Gegenkonto", "Bezeichnung Gegenkonto", "Soll/Haben-Kennzeichen", "Betrag", "Währung", "Steuerschlüssel", "Steuerbezeichnung", "Steuersatz in %",
    "Steuerbetrag", "Land", "Art", "Belegdatei", "Festgeschrieben",
];
const BREITEN: [u32; 19] = [16, 12, 20, 42, 9, 32, 12, 32, 12, 13, 10, 15, 34, 12, 13, 7, 16, 34, 15];

#[derive(Debug, Serialize)]
pub struct Zeile {
    pub entry_id: i64,
    pub date: String,
    pub reference: String,
    pub text: String,
    pub account: String,
    pub account_name: String,
    pub counter: String,
    pub counter_name: String,
    /// S oder H, bezogen auf das Konto
    pub side: char,
    /// Betrag, der auf das Gegenkonto läuft. Ausgewiesene Steuer ist darin enthalten, selbst geschuldete kommt dazu.
    pub amount: Cents,
    pub tax: &'static str,
    pub tax_label: &'static str,
    #[serde(skip)]
    rate: i64,
    pub tax_amount: Cents,
    pub kind: &'static str,
    pub file: String,
    pub locked: bool,
}

pub struct Liste {
    pub rows: Vec<Zeile>,
    pub warnings: Vec<String>,
    /// Zeile für Zeile neu gebucht und gegen das Journal gerechnet, ohne Abweichung
    pub checked: bool,
    pub file_name: String,
    land: Land,
}

fn art(kind: &str) -> &'static str {
    match kind {
        "beleg" => "Beleg",
        "rechnung" => "Rechnung",
        "zahlung" => "Zahlung",
        "bank" => "Bank",
        "afa" => "Abschreibung",
        "storno" => "Storno",
        "eroeffnung" => "Anfangsbestand",
        _ => "Manuell",
    }
}

pub fn build(c: &Connection, co: &Company, from: &str, to: &str, locked_only: bool) -> Res<Liste> {
    co.land.braucht("buchungsliste")?;
    if !db::valid_date(from) || !db::valid_date(to) || from > to {
        return Err("Bitte einen gültigen Zeitraum wählen.".into());
    }
    let mut names: HashMap<String, String> = HashMap::new();
    let mut name = |no: &str| -> Res<String> {
        if let Some(n) = names.get(no) {
            return Ok(n.clone());
        }
        let n = db::account_name(c, co.id, no)?;
        names.insert(no.into(), n.clone());
        Ok(n)
    };
    let (mut out, mut draft, mut no_ref) = (vec![], 0, 0);
    // Konto für Konto: das Journal minus das, was aus den Zeilen der Tabelle wieder entsteht
    let mut diff: BTreeMap<String, Cents> = BTreeMap::new();
    let entries = rows(c, "SELECT e.id, e.date, e.kind, e.text, e.reference, e.counter, e.locked, COALESCE(f.name,'') file FROM entries e LEFT JOIN documents d ON d.id=e.document_id LEFT JOIN files f ON f.id=d.file_id WHERE e.company_id=? AND e.date BETWEEN ? AND ? ORDER BY e.date, e.id", params![co.id, from, to])?;
    for en in entries {
        let s = |k: &str| en[k].as_str().unwrap_or("").to_string();
        let locked = en["locked"].as_i64() == Some(1);
        if !locked {
            draft += 1;
            if locked_only {
                continue;
            }
        }
        no_ref += (s("kind") == "beleg" && s("reference").is_empty()) as i64;
        let id = en["id"].as_i64().unwrap_or(0);
        let lines = db::entry_lines(c, id)?;
        for l in &lines {
            *diff.entry(l.account.clone()).or_default() += l.debit - l.credit;
        }
        // Bei der Einfuhrsteuer gibt es keine Grundlage, die Steuerzeile ist selbst die Buchung
        for b in lines.iter().filter(|l| l.role == "base" || l.role == "tax_in" && !lines.iter().any(|x| x.role == "base" && x.split == l.split)) {
            let code = co.land.schluessel(&b.tax)?;
            let part = |f: &dyn Fn(&str) -> bool| lines.iter().filter(|l| l.split == b.split && l.role != "counter" && f(&l.role)).map(|l| l.debit - l.credit).sum::<Cents>();
            let signed = part(&|_| true);
            let owed = matches!(code.kind, tax::Kind::Both | tax::Kind::Owed);
            let steuer = part(&|r| if owed { r == "tax_out" } else { r.starts_with("tax_") });
            let side = if signed > 0 { Side::Haben } else { Side::Soll };
            let again = Posting { counter: s("counter"), counter_side: side, splits: vec![Split { account: b.account.clone(), tax: b.tax.clone(), gross: signed.abs(), text: String::new() }] };
            for l in posting::build(&co.chart, &again)? {
                *diff.entry(l.account).or_default() -= l.debit - l.credit;
            }
            out.push(Zeile {
                entry_id: id,
                date: s("date"),
                reference: s("reference"),
                text: if b.text.is_empty() || b.text == s("text") { s("text") } else { format!("{} {}", s("text"), b.text) },
                account_name: name(&b.account)?,
                account: b.account.clone(),
                counter_name: name(&s("counter"))?,
                counter: s("counter"),
                side: if signed > 0 { 'S' } else { 'H' },
                amount: signed.abs(),
                tax: code.code,
                tax_label: code.label,
                rate: if code.kind == tax::Kind::None { 0 } else { code.rate.in_zehnteln() },
                tax_amount: steuer.abs(),
                kind: art(&s("kind")),
                file: s("file"),
                locked,
            });
        }
    }
    let mut warnings = vec![];
    if draft > 0 {
        warnings.push(if locked_only { format!("{draft} Buchungen sind nicht festgeschrieben und fehlen in der Datei.") } else { format!("{draft} Buchungen sind noch nicht festgeschrieben.") });
    }
    if no_ref > 0 {
        warnings.push(format!("{no_ref} Buchungen haben keine Belegnummer."));
    }
    diff.retain(|_, v| *v != 0);
    if !diff.is_empty() {
        let list: Vec<String> = diff.iter().map(|(no, v)| format!("{no} um {}", co.geld(*v))).collect();
        warnings.insert(0, format!("Die Datei weicht vom Journal ab: {}.", reports::enumerate(&list)));
    }
    let d = |s: &str| s.replace('-', "");
    Ok(Liste { rows: out, warnings, checked: diff.is_empty(), file_name: format!("Buchungen_{}_{}_{}", co.land.id(), d(from), d(to)), land: co.land })
}

pub fn describe(l: &Liste, from: &str, to: &str) -> Value {
    json!({ "count": l.rows.len(), "sum": l.rows.iter().map(|r| r.amount).sum::<Cents>(), "checked": l.checked, "warnings": l.warnings, "file_name": l.file_name, "period": format!("{} bis {}", de(from), de(to)), "records": l.rows.iter().take(60).collect::<Vec<_>>() })
}

/// Ein Feld der Tabelle, für CSV als Text und für Excel mit seinem Typ
enum Feld<'a> {
    Text(&'a str),
    Betrag(Cents),
    Satz(i64),
    Tag(&'a str),
    Nummer(i64),
}

fn felder<'a>(z: &'a Zeile, land: Land) -> [Feld<'a>; 19] {
    use Feld::*;
    [
        Nummer(z.entry_id), Tag(&z.date), Text(&z.reference), Text(&z.text), Text(&z.account), Text(&z.account_name), Text(&z.counter), Text(&z.counter_name), Text(if z.side == 'S' { "S" } else { "H" }), Betrag(z.amount),
        Text(land.regeln().waehrung), Text(z.tax), Text(z.tax_label), Satz(z.rate), Betrag(z.tax_amount), Text(land.id()), Text(z.kind), Text(&z.file), Text(if z.locked { "ja" } else { "nein" }),
    ]
}

/// Texte stammen aus Belegen und Kontoauszügen. Beginnt einer wie eine Formel, rechnet die Tabellenkalkulation sie sonst aus.
fn harmlos(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    if s.starts_with(['=', '+', '-', '@']) { format!("'{s}") } else { s }
}

/// CSV mit Strichpunkt, in UTF-8 mit Kennung, damit Excel die Umlaute erkennt. Beträge ohne Tausenderzeichen, mit dem Dezimalzeichen des Landes.
pub fn csv(l: &Liste) -> Vec<u8> {
    let komma = l.land.regeln().komma;
    let quote = |s: &str| format!("\"{}\"", harmlos(s).replace('"', "\"\""));
    let mut out = String::from("\u{feff}");
    out.push_str(&KOPF.map(quote).join(";"));
    out.push_str("\r\n");
    for z in &l.rows {
        let f = felder(z, l.land).map(|f| match f {
            Feld::Text(t) => quote(t),
            Feld::Betrag(c) => format!("{}{komma}{:02}", c / 100, c % 100),
            Feld::Satz(s) => format!("{}{komma}{}", s / 10, s % 10),
            Feld::Tag(d) => de(d),
            Feld::Nummer(n) => n.to_string(),
        });
        out.push_str(&f.join(";"));
        out.push_str("\r\n");
    }
    out.into_bytes()
}

fn spalte(n: usize) -> char {
    (b'A' + n as u8) as char
}

fn xml(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Excel-Arbeitsmappe mit einem Blatt. Beträge sind Zahlen, Tage sind Datumswerte, Kontonummern bleiben Text.
pub fn xlsx(l: &Liste) -> Res<Vec<u8>> {
    let tag0 = chrono::NaiveDate::from_ymd_opt(1899, 12, 30).ok_or("Datum")?;
    let text = |r: usize, c: usize, style: u8, t: &str| if t.is_empty() { String::new() } else { format!("<c r=\"{}{r}\" s=\"{style}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", spalte(c), xml(t)) };
    let mut data = format!("<row r=\"1\">{}</row>", KOPF.iter().enumerate().map(|(c, t)| text(1, c, 1, t)).collect::<String>());
    for (i, z) in l.rows.iter().enumerate() {
        let r = i + 2;
        data.push_str(&format!("<row r=\"{r}\">"));
        for (c, f) in felder(z, l.land).into_iter().enumerate() {
            let zahl = |style: u8, v: String| format!("<c r=\"{}{r}\" s=\"{style}\"><v>{v}</v></c>", spalte(c));
            data.push_str(&match f {
                Feld::Text(t) => text(r, c, 0, t),
                Feld::Betrag(v) => zahl(2, format!("{}.{:02}", v / 100, v % 100)),
                Feld::Satz(s) => zahl(4, format!("{}.{}", s / 10, s % 10)),
                Feld::Tag(d) => zahl(3, chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").map(|d| (d - tag0).num_days().to_string()).map_err(db::e)?),
                Feld::Nummer(n) => zahl(0, n.to_string()),
            });
        }
        data.push_str("</row>");
    }
    let ns = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let (rel, pkg, typ) = ("http://schemas.openxmlformats.org/officeDocument/2006/relationships", "http://schemas.openxmlformats.org/package/2006", "application/vnd.openxmlformats-officedocument.spreadsheetml");
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    let cols: String = BREITEN.iter().enumerate().map(|(i, b)| format!("<col min=\"{0}\" max=\"{0}\" width=\"{b}\" customWidth=\"1\"/>", i + 1)).collect();
    let last = format!("{}{}", spalte(KOPF.len() - 1), l.rows.len() + 1);
    let files = [
        ("[Content_Types].xml", format!("<Types xmlns=\"{pkg}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"{typ}.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"{typ}.worksheet+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"{typ}.styles+xml\"/></Types>")),
        ("_rels/.rels", format!("<Relationships xmlns=\"{pkg}/relationships\"><Relationship Id=\"rId1\" Type=\"{rel}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")),
        ("xl/workbook.xml", format!("<workbook xmlns=\"{ns}\" xmlns:r=\"{rel}\"><sheets><sheet name=\"Buchungen\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>")),
        ("xl/_rels/workbook.xml.rels", format!("<Relationships xmlns=\"{pkg}/relationships\"><Relationship Id=\"rId1\" Type=\"{rel}/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"{rel}/styles\" Target=\"styles.xml\"/></Relationships>")),
        // Formate: 0 Standard, 1 Überschrift, 2 Betrag, 3 Tag, 4 Satz
        ("xl/styles.xml", format!("<styleSheet xmlns=\"{ns}\"><numFmts count=\"2\"><numFmt numFmtId=\"164\" formatCode=\"dd\\.mm\\.yyyy\"/><numFmt numFmtId=\"165\" formatCode=\"0.0\"/></numFmts><fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"5\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/><xf numFmtId=\"4\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/><xf numFmtId=\"164\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/><xf numFmtId=\"165\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/></cellXfs></styleSheet>")),
        ("xl/worksheets/sheet1.xml", format!("<worksheet xmlns=\"{ns}\"><sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews><cols>{cols}</cols><sheetData>{data}</sheetData><autoFilter ref=\"A1:{last}\"/></worksheet>")),
    ];
    let bad = |_| "Die Excel-Datei ließ sich nicht erstellen.".to_string();
    let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
    for (name, body) in files {
        z.start_file(name, zip::write::SimpleFileOptions::default()).map_err(|_| bad(()))?;
        z.write_all(format!("{head}{body}").as_bytes()).map_err(|_| bad(()))?;
    }
    Ok(z.finish().map_err(|_| bad(()))?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texte_werden_keine_formeln() {
        assert_eq!(harmlos("=SUMME(A1)"), "'=SUMME(A1)");
        assert_eq!(harmlos("Rechnung\n12"), "Rechnung 12");
        assert_eq!(xml("Müller & Söhne <GmbH>\u{7}"), "Müller &amp; Söhne &lt;GmbH&gt;");
        assert_eq!((KOPF.len(), spalte(KOPF.len() - 1)), (BREITEN.len(), 'S'));
    }
}
