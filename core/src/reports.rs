//! Auswertungen. Alle liefern dieselbe Tabellenform für Bildschirm und PDF.
use crate::{
    chart,
    db::{self, de, e, int, rows, Company, Res},
    money::{self, Cents},
    posting::Line,
    tax::{self, Kind},
};
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Cell {
    T(String),
    M(Cents),
}

#[derive(Debug, Clone, Serialize)]
pub struct Row {
    /// head, row, detail, sum, total
    pub kind: &'static str,
    pub cells: Vec<Cell>,
    /// Konto, dessen Einzelbuchungen sich öffnen lassen
    pub account: String,
    /// Beleg hinter der Zeile
    pub document: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Column {
    pub label: String,
    pub num: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub from: String,
    pub to: String,
    pub columns: Vec<Column>,
    pub rows: Vec<Row>,
    pub notes: Vec<String>,
    pub meta: Value,
}

pub(crate) fn t(s: impl Into<String>) -> Cell {
    Cell::T(s.into())
}
pub(crate) fn row(kind: &'static str, cells: Vec<Cell>) -> Row {
    Row { kind, cells, account: String::new(), document: None }
}
/// Spalten mit Namen und Zahlenspalte. „{}“ im Namen steht für das Währungszeichen der Firma.
pub(crate) fn cols(co: &Company, c: &[(&str, bool)]) -> Vec<Column> {
    c.iter().map(|(l, n)| Column { label: l.replace("{}", co.regeln().zeichen), num: *n }).collect()
}
fn percent(co: &Company, part: Cents, total: Cents) -> Cell {
    if total == 0 {
        return t("");
    }
    // Eine Nachkommastelle genügt
    let p = money::div_round(part as i128 * 1000, total as i128);
    let r = co.regeln();
    let whole = money::schreiben(p.abs() / 10 * 100, r.tausend, r.komma);
    t(format!("{}{}{}{} %", if p < 0 { "-" } else { "" }, &whole[..whole.len() - 3], r.komma, p.abs() % 10))
}

pub const DISCLAIMER: &str = "Vorschau aus den erfassten Buchungen. Sie ersetzt keine Steuerberatung und ist nicht amtlich.";

#[derive(Debug, Clone)]
pub struct Flow {
    pub date: String,
    pub entry_id: i64,
    pub line: Line,
}

/// Buchungszeilen nach Buchungsdatum.
pub fn accrual_lines(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Vec<Flow>> {
    let mut st = c
        .prepare_cached("SELECT e.date, e.id, l.account, l.debit, l.credit, l.tax, l.role, l.split, l.text FROM lines l JOIN entries e ON e.id=l.entry_id WHERE e.company_id=? AND e.date BETWEEN ? AND ? ORDER BY e.date, e.id, l.id")
        .map_err(e)?;
    let it = st
        .query_map(params![co.id, from, to], |r| {
            Ok(Flow {
                date: r.get(0)?,
                entry_id: r.get(1)?,
                line: Line { account: r.get(2)?, debit: r.get(3)?, credit: r.get(4)?, tax: r.get(5)?, role: r.get(6)?, split: r.get(7)?, text: r.get(8)? },
            })
        })
        .map_err(e)?;
    it.collect::<Result<_, _>>().map_err(e)
}

/// Zu- und Abflussprinzip: Belege zählen erst mit ihrer Zahlung, anteilig bei Teilzahlungen.
/// Buchungen ohne offenen Posten (Bank direkt, Abschreibung) zählen an ihrem Datum.
pub fn cash_lines(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Vec<Flow>> {
    let open_entries: std::collections::HashSet<i64> =
        rows(c, "SELECT id FROM entries WHERE company_id=? AND open_item=1", params![co.id])?.iter().filter_map(|r| r["id"].as_i64()).collect();
    let mut out: Vec<Flow> = accrual_lines(c, co, from, to)?.into_iter().filter(|f| !open_entries.contains(&f.entry_id)).collect();
    let allocs = rows(
        c,
        // Maßgeblich ist die Buchung, die damals bezahlt wurde, auch wenn der Beleg später neu gebucht ist
        "SELECT date, amount, entry_id, item_gross gross, item_entry FROM allocations WHERE company_id=? AND date<=? AND item_entry IS NOT NULL ORDER BY item_entry, date, id",
        params![co.id, to],
    )?;
    let mut item = 0;
    let mut paid: Cents = 0;
    let mut lines: Vec<Line> = vec![];
    for a in &allocs {
        let n = |k: &str| a[k].as_i64().unwrap_or(0);
        if n("item_entry") != item {
            item = n("item_entry");
            paid = 0;
            lines = db::entry_lines(c, item)?;
        }
        let before = paid;
        paid += n("amount");
        let date = a["date"].as_str().unwrap_or("").to_string();
        if date.as_str() < from {
            continue;
        }
        for l in lines.iter().filter(|l| l.role != "counter") {
            // Differenz der gerundeten Zwischenstände, damit die Summe am Ende auf den Cent stimmt
            let part = |v: Cents| money::share(v, paid, n("gross")) - money::share(v, before, n("gross"));
            let net = part(l.debit) - part(l.credit);
            let mut l = l.clone();
            (l.debit, l.credit) = if net >= 0 { (net, 0) } else { (0, -net) };
            out.push(Flow { date: date.clone(), entry_id: n("entry_id"), line: l });
        }
    }
    Ok(out)
}

pub(crate) struct Acc {
    pub name: String,
    pub kind: String,
    pub key: String,
    pub euer: String,
    pub bwa: String,
}

pub(crate) fn accounts(c: &Connection, co: &Company) -> Res<BTreeMap<String, Acc>> {
    let s = |r: &Value, k: &str| r[k].as_str().unwrap_or("").to_string();
    Ok(rows(c, "SELECT no, name, kind, key, euer, bwa FROM accounts WHERE company_id=?", params![co.id])?
        .iter()
        .map(|r| (s(r, "no"), Acc { name: s(r, "name"), kind: s(r, "kind"), key: s(r, "key"), euer: s(r, "euer"), bwa: s(r, "bwa") }))
        .collect())
}

/// Steuersalden aus einem Jahreswechsel sind Vorträge, kein Geld, das in diesem Zeitraum geflossen ist
pub(crate) fn carried(c: &Connection, co: &Company) -> Res<std::collections::HashSet<i64>> {
    Ok(rows(c, "SELECT id FROM entries WHERE company_id=? AND kind='eroeffnung' AND (date LIKE '%-12-31' OR date LIKE '%-01-01')", params![co.id])?.iter().filter_map(|r| r["id"].as_i64()).collect())
}

pub fn euer(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Report> {
    let acc = accounts(c, co)?;
    let mut groups: BTreeMap<&str, BTreeMap<String, Cents>> = BTreeMap::new();
    let mut owed = 0;
    let carried = carried(c, co)?;
    for f in cash_lines(c, co, from, to)? {
        // Geschuldete Steuer ohne Abzug fließt erst mit der Zahlung an das Finanzamt ab und zählt dort als Ausgabe
        if f.line.role == "tax_cost" {
            owed += f.line.debit - f.line.credit;
            continue;
        }
        let Some(a) = acc.get(&f.line.account) else { continue };
        if a.euer.is_empty() || a.kind == "steuer" && carried.contains(&f.entry_id) {
            continue;
        }
        let v = f.line.credit - f.line.debit;
        // Erstattungen des Finanzamts sind Einnahmen, Zahlungen Ausgaben
        // Ein Storno bleibt in der Zeile der stornierten Buchung
        let back = a.euer == "A_USTZ" && int(c, "SELECT COUNT(*) FROM entries WHERE id=? AND storno_of IS NOT NULL", params![f.entry_id])? > 0;
        let key = if a.euer == "A_USTZ" && (v > 0) != back { "E_ERST" } else { chart::EUER.iter().map(|x| x.0).find(|k| *k == a.euer).unwrap_or("A_NABZ") };
        *groups.entry(key).or_default().entry(f.line.account.clone()).or_default() += if key.starts_with("E_") { v } else { -v };
    }
    let total = |g: &BTreeMap<&str, BTreeMap<String, Cents>>, k: &str| g.get(k).map(|m| m.values().sum::<Cents>()).unwrap_or(0);
    let mut out = vec![];
    let mut sums = [0, 0];
    for (i, (prefix, title)) in [("E_", "Betriebseinnahmen"), ("A_", "Betriebsausgaben")].iter().enumerate() {
        out.push(row("head", vec![t(*title), t("")]));
        for (k, label) in chart::EUER.iter().filter(|x| x.0.starts_with(prefix)) {
            let Some(m) = groups.get(k).filter(|m| m.values().any(|v| *v != 0)) else { continue };
            sums[i] += total(&groups, k);
            out.push(row("row", vec![t(*label), Cell::M(total(&groups, k))]));
            for (no, v) in m.iter().filter(|x| *x.1 != 0) {
                out.push(Row { account: no.clone(), ..row("detail", vec![t(format!("{no} {}", acc[no].name)), Cell::M(*v)]) });
            }
        }
        out.push(row("sum", vec![t(format!("Summe {title}")), Cell::M(sums[i])]));
    }
    let profit = sums[0] - sums[1];
    out.push(row("total", vec![t(if profit >= 0 { "Gewinn" } else { "Verlust" }), Cell::M(profit)]));
    let mut notes = vec!["Gerechnet nach Zu- und Abfluss: Ein Beleg zählt, sobald er bezahlt ist.".to_string()];
    let nabz = total(&groups, "A_NABZ");
    if nabz != 0 {
        notes.push(format!("Nicht abziehbar und deshalb nicht enthalten: {} € (zum Beispiel 30 % der Bewirtung).", money::fmt(nabz)));
    }
    if owed != 0 {
        notes.push(format!("Als Empfänger von Auslandsleistungen schuldest du zu diesen Zahlungen {} € Umsatzsteuer (§ 13b und § 1a UStG). Sie zählt erst als Ausgabe, wenn du sie an das Finanzamt zahlst.", money::fmt(owed)));
    }
    if from[..4] == to[..4] {
        notes.push("Regelmäßige Zahlungen rund um den Jahreswechsel (10-Tage-Regel) ordnet diese Vorschau nicht automatisch um.".into());
    }
    notes.push(DISCLAIMER.into());
    Ok(Report {
        id: "euer".into(), title: "Einnahmenüberschussrechnung".into(), subtitle: format!("{} bis {}", de(from), de(to)), from: from.into(), to: to.into(),
        columns: cols(co, &[("Position", false), ("Betrag in {}", true)]), rows: out, notes, meta: json!({ "income": sums[0], "expense": sums[1], "profit": profit }),
    })
}

/// Ergebnisgruppen der BWA für einen Zeitraum, Ertrag positiv.
pub fn bwa_groups(c: &Connection, co: &Company, from: &str, to: &str) -> Res<BTreeMap<String, Cents>> {
    let acc = accounts(c, co)?;
    let mut g: BTreeMap<String, Cents> = BTreeMap::new();
    for f in accrual_lines(c, co, from, to)? {
        if let Some(a) = acc.get(&f.line.account).filter(|a| !a.bwa.is_empty()) {
            *g.entry(a.bwa.clone()).or_default() += f.line.credit - f.line.debit;
        }
    }
    Ok(g)
}

const COSTS: &[(&str, &str)] = &[
    ("personal", "Personalkosten"), ("raum", "Raumkosten"), ("steuern", "Betriebliche Steuern"), ("versicherung", "Versicherungen und Beiträge"), ("kfz", "Fahrzeugkosten"),
    ("werbung", "Werbe- und Reisekosten"), ("warenabgabe", "Kosten der Warenabgabe"), ("afa", "Abschreibungen"), ("reparatur", "Reparatur und Wartung"), ("sonst", "Sonstige Kosten"),
];

pub fn result_of(g: &BTreeMap<String, Cents>) -> Cents {
    g.values().sum()
}

pub fn bwa(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Report> {
    let start = format!("{}-01-01", &to[..4]);
    let g = [bwa_groups(c, co, from, to)?, bwa_groups(c, co, &start, to)?];
    let v = |i: usize, k: &str| g[i].get(k).copied().unwrap_or(0);
    let base = [v(0, "umsatz"), v(1, "umsatz")];
    let mut out = vec![];
    let mut push = |kind, label: &str, a: Cents, b: Cents| out.push(row(kind, vec![t(label), Cell::M(a), percent(co, a, base[0]), Cell::M(b), percent(co, b, base[1])]));
    push("row", "Umsatzerlöse", base[0], base[1]);
    push("row", "Material und Fremdleistungen", -v(0, "material"), -v(1, "material"));
    let roh = [base[0] + v(0, "material"), base[1] + v(1, "material")];
    push("sum", "Rohertrag", roh[0], roh[1]);
    push("row", "Sonstige betriebliche Erlöse", v(0, "sonst_ertrag"), v(1, "sonst_ertrag"));
    let mut sum = [0, 0];
    for (k, label) in COSTS {
        push("row", label, -v(0, k), -v(1, k));
        sum = [sum[0] - v(0, k), sum[1] - v(1, k)];
    }
    push("sum", "Gesamtkosten", sum[0], sum[1]);
    let bet = [roh[0] + v(0, "sonst_ertrag") - sum[0], roh[1] + v(1, "sonst_ertrag") - sum[1]];
    push("sum", "Betriebsergebnis", bet[0], bet[1]);
    push("row", "Zinsaufwand", -v(0, "zinsaufwand"), -v(1, "zinsaufwand"));
    push("row", "Zinsertrag", v(0, "zinsertrag"), v(1, "zinsertrag"));
    push("row", "Steuern vom Einkommen und Ertrag", -v(0, "ertragsteuer"), -v(1, "ertragsteuer"));
    let (r0, r1) = (result_of(&g[0]), result_of(&g[1]));
    push("total", "Vorläufiges Ergebnis", r0, r1);
    let shown = if from[..7] == to[..7] { format!("{}/{}", &from[5..7], &from[..4]) } else { "Zeitraum".to_string() };
    Ok(Report {
        id: "bwa".into(), title: "Betriebswirtschaftliche Auswertung".into(), subtitle: format!("{} bis {}", de(from), de(to)), from: from.into(), to: to.into(),
        columns: vec![Column { label: "Position".into(), num: false }, Column { label: shown, num: true }, Column { label: "Anteil".into(), num: true }, Column { label: format!("Jan bis {}/{}", &to[5..7], &to[..4]), num: true }, Column { label: "Anteil".into(), num: true }],
        rows: out,
        notes: vec!["Gerechnet nach Belegdatum, auch wenn noch nicht bezahlt wurde. Die Anteile beziehen sich auf den Umsatz.".into(), DISCLAIMER.into()],
        meta: json!({ "result": r0, "result_year": r1, "revenue": base[0], "revenue_year": base[1] }),
    })
}

fn saldo(co: &Company, v: Cents) -> Cell {
    t(if v == 0 { co.land.zahl(0) } else { format!("{} {}", co.land.zahl(v.abs()), if v > 0 { "S" } else { "H" }) })
}

pub fn susa(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Report> {
    let acc = accounts(c, co)?;
    let year = format!("{}-01-01", &from[..4]);
    let day_before = db::add_days(from, -1);
    // Eröffnungswert, Soll, Haben je Konto
    let mut m: BTreeMap<String, [Cents; 3]> = BTreeMap::new();
    let mut prior = 0;
    for f in accrual_lines(c, co, "0000-01-01", &day_before)? {
        let result = acc.get(&f.line.account).is_some_and(|a| a.kind == "ertrag" || a.kind == "aufwand");
        let v = f.line.debit - f.line.credit;
        if result && f.date < year {
            prior += v;
        } else {
            m.entry(f.line.account).or_default()[0] += v;
        }
    }
    let mut check = [0, 0];
    for f in accrual_lines(c, co, from, to)? {
        let x = m.entry(f.line.account).or_default();
        x[1] += f.line.debit;
        x[2] += f.line.credit;
        check = [check[0] + f.line.debit, check[1] + f.line.credit];
    }
    let cells = |no: String, name: String, x: [Cents; 3]| vec![t(no), t(name), saldo(co, x[0]), Cell::M(x[1]), Cell::M(x[2]), saldo(co, x[0] + x[1] - x[2])];
    let personal = |no: &String| no.len() == 5;
    let mut out = vec![row("head", vec![t("Sachkonten"), t(""), t(""), t(""), t(""), t("")])];
    // Personenkonten laufen verdichtet auf den Sammelkonten mit
    for (key, debtor) in [("forderungen", true), ("verbindlichkeiten", false)] {
        let mut s = [0; 3];
        for (_, x) in m.iter().filter(|(no, _)| personal(no) && (no.as_str() < "7") == debtor) {
            (0..3).for_each(|i| s[i] += x[i]);
        }
        if s != [0; 3] {
            m.insert(co.acc(key), s);
        }
    }
    let mut tot = [0; 3];
    if prior != 0 {
        tot[0] += prior;
        out.push(row("row", cells("".into(), "Ergebnis der Vorjahre (rechnerisch)".into(), [prior, 0, 0])));
    }
    for (no, x) in m.iter().filter(|(no, _)| !personal(no)) {
        (0..3).for_each(|i| tot[i] += x[i]);
        let name = acc.get(no).map(|a| a.name.clone()).unwrap_or_default();
        out.push(Row { account: no.clone(), ..row("row", cells(no.clone(), name, *x)) });
    }
    out.push(row("sum", cells("".into(), "Summe Sachkonten".into(), tot)));
    for (title, debtor) in [("Debitoren", true), ("Kreditoren", false)] {
        let list: Vec<_> = m.iter().filter(|(no, _)| personal(no) && (no.as_str() < "7") == debtor).collect();
        if list.is_empty() {
            continue;
        }
        out.push(row("head", vec![t(title), t(""), t(""), t(""), t(""), t("")]));
        let mut s = [0; 3];
        for (no, x) in list {
            (0..3).for_each(|i| s[i] += x[i]);
            out.push(Row { account: no.clone(), ..row("row", cells(no.clone(), db::account_name(c, co.id, no)?, *x)) });
        }
        out.push(row("sum", cells("".into(), format!("Summe {title}"), s)));
    }
    Ok(Report {
        id: "susa".into(), title: "Summen- und Saldenliste".into(), subtitle: format!("{} bis {} · {}", de(from), de(to), co.chart), from: from.into(), to: to.into(),
        columns: cols(co, &[("Konto", false), ("Bezeichnung", false), ("Anfangswert", true), ("Soll", true), ("Haben", true), ("Saldo", true)]),
        rows: out,
        notes: vec![
            if check[0] == check[1] { format!("Probe: Soll und Haben sind gleich ({}).", co.geld(check[0])) } else { "Achtung: Soll und Haben sind nicht gleich.".into() },
            "Debitoren und Kreditoren sind in den Sachkonten verdichtet enthalten und darunter einzeln aufgeführt.".into(), DISCLAIMER.into(),
        ],
        meta: json!({ "balanced": check[0] == check[1] && tot[0] + tot[1] - tot[2] == 0, "debit": check[0], "credit": check[1] }),
    })
}

const KZ: &[(&str, &str, &str)] = &[
    ("81", "Steuerpflichtige Umsätze zu 19 %", "Lieferungen und Leistungen"), ("86", "Steuerpflichtige Umsätze zu 7 %", ""), ("41", "Innergemeinschaftliche Lieferungen an Kunden mit USt-IdNr.", ""),
    ("43", "Weitere steuerfreie Umsätze mit Vorsteuerabzug", ""), ("48", "Steuerfreie Umsätze ohne Vorsteuerabzug", ""),
    ("89", "Innergemeinschaftliche Erwerbe zu 19 %", "Innergemeinschaftliche Erwerbe"), ("93", "Innergemeinschaftliche Erwerbe zu 7 %", ""),
    ("46", "Sonstige Leistungen aus dem übrigen EU-Gebiet (§ 13b)", "Leistungsempfänger als Steuerschuldner"), ("84", "Andere Leistungen (§ 13b)", ""),
    ("21", "Nicht steuerbare Leistungen an EU-Unternehmen (§ 18b)", "Ergänzende Angaben"), ("45", "Übrige nicht steuerbare Umsätze", ""),
];

#[derive(Debug, Default, Clone)]
pub struct Vat {
    /// Bemessungsgrundlage je Kennzahl
    pub base: BTreeMap<String, Cents>,
    /// gebuchte Steuer je Kennzahl der Grundlage
    pub tax: BTreeMap<String, Cents>,
    pub input: BTreeMap<String, Cents>,
}

/// Buchungszeilen mit ihrem Steuerschlüssel. `paid` sagt, welche Schlüssel erst mit der Zahlung zählen, alle anderen zählen mit dem Belegdatum.
pub(crate) fn tax_flows(c: &Connection, co: &Company, from: &str, to: &str, paid: &dyn Fn(&tax::TaxCode) -> bool) -> Res<Vec<(Flow, &'static tax::TaxCode)>> {
    let mut out = vec![];
    let mut add = |flows: Vec<Flow>, by_payment: bool| {
        for f in flows {
            if let Some(tc) = tax::get(&f.line.tax).filter(|t| t.kind != Kind::None && paid(t) == by_payment) {
                out.push((f, tc));
            }
        }
    };
    add(accrual_lines(c, co, from, to)?, false);
    if co.regeln().steuer.iter().any(paid) {
        add(cash_lines(c, co, from, to)?, true);
    }
    Ok(out)
}

impl Vat {
    pub(crate) fn add(&mut self, f: &Flow, tc: &tax::TaxCode) {
        let credit = f.line.credit - f.line.debit;
        match (f.line.role.as_str(), tc.kind) {
            ("base", Kind::Output | Kind::Exempt) => *self.base.entry(tc.kz_base.into()).or_default() += credit,
            ("base", Kind::Both | Kind::Owed) => *self.base.entry(tc.kz_base.into()).or_default() -= credit,
            ("tax_out", _) => *self.tax.entry(tc.kz_base.into()).or_default() += credit,
            ("tax_in", _) => *self.input.entry(tc.kz_input.into()).or_default() -= credit,
            _ => {}
        }
    }
}

pub fn vat(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Vat> {
    let mut v = Vat::default();
    // Umsätze an Unternehmen in der EU meldest du mit der Leistung, auch bei Ist-Versteuerung (§ 18b UStG)
    for (f, tc) in tax_flows(c, co, from, to, &|t| co.vat_method == "ist" && matches!(t.kind, Kind::Output | Kind::Exempt) && t.zm.is_empty())? {
        v.add(&f, tc);
    }
    Ok(v)
}

/// Zahllast: positiv heißt Zahlung ans Finanzamt.
/// Für 19 % und 7 % rechnet das Formular mit vollen Euro der Grundlage.
pub fn vat_due(v: &Vat) -> Cents {
    form_tax(v).values().sum::<Cents>() - v.input.values().sum::<Cents>()
}

fn form_tax(v: &Vat) -> BTreeMap<String, Cents> {
    let mut out = BTreeMap::new();
    for (kz, base) in &v.base {
        let rate: i64 = match kz.as_str() { "81" | "89" => 19, "86" | "93" => 7, _ => 0 };
        let tax = if rate > 0 { money::tax_from_net(base / 100 * 100, rate) } else { v.tax.get(kz).copied().unwrap_or(0) };
        if tax != 0 {
            out.insert(kz.clone(), tax);
        }
    }
    out
}

/// Eigene Rechnungen, bei denen Rechnung und Leistung nicht im selben Zeitraum liegen.
pub(crate) fn shifted_services(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Vec<String>> {
    Ok(rows(
        c,
        "SELECT number, partner, doc_date, service_date FROM documents WHERE company_id=?1 AND direction='ausgang' AND status='gebucht' AND service_date<>''
          AND (doc_date BETWEEN ?2 AND ?3) <> (service_date BETWEEN ?2 AND ?3) ORDER BY doc_date, id",
        params![co.id, from, to],
    )?
    .iter()
    .map(|r| {
        let s = |k: &str| r[k].as_str().unwrap_or("");
        format!("{} (Rechnung {}, Leistung {})", if s("number").is_empty() { s("partner") } else { s("number") }, de(s("doc_date")), de(s("service_date")))
    })
    .collect())
}

/// Zählt höchstens fünf Fälle einzeln auf.
pub fn enumerate(list: &[String]) -> String {
    let more = if list.len() > 5 { format!(" und {} weitere", list.len() - 5) } else { String::new() };
    format!("{}{more}", list.iter().take(5).cloned().collect::<Vec<_>>().join(", "))
}

pub fn ustva(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Report> {
    let v = vat(c, co, from, to)?;
    let ft = form_tax(&v);
    let mut out = vec![];
    let mut sum = 0;
    let mut pending_head = "";
    for (kz, label, head) in KZ {
        if !head.is_empty() {
            pending_head = head;
        }
        let base = v.base.get(*kz).copied().unwrap_or(0);
        if base == 0 {
            continue;
        }
        if !pending_head.is_empty() {
            out.push(row("head", vec![t(pending_head), t(""), t(""), t(""), t("")]));
            pending_head = "";
        }
        let tx = ft.get(*kz).copied().unwrap_or(0);
        sum += tx;
        let booked = v.tax.get(*kz).copied();
        let tax_kz = tax::TAX_CODES.iter().find(|x| x.kz_base == *kz).map(|x| x.kz_tax).unwrap_or("");
        let kz_text = if tax_kz.is_empty() { kz.to_string() } else { format!("{kz} / {tax_kz}") };
        out.push(row("row", vec![t(*label), t(kz_text), t(format!("{} €", money::fmt(base / 100 * 100).trim_end_matches(",00"))), if tx != 0 { Cell::M(tx) } else { t("") }, booked.map(Cell::M).unwrap_or(t(""))]));
    }
    out.push(row("sum", vec![t("Umsatzsteuer"), t(""), t(""), Cell::M(sum), t("")]));
    let mut inp = 0;
    let names = [("66", "Vorsteuer aus Rechnungen anderer Unternehmer"), ("61", "Vorsteuer aus innergemeinschaftlichen Erwerben"), ("67", "Vorsteuer aus Leistungen nach § 13b")];
    if v.input.values().any(|x| *x != 0) {
        out.push(row("head", vec![t("Abziehbare Vorsteuer"), t(""), t(""), t(""), t("")]));
    }
    for (kz, label) in names {
        let x = v.input.get(kz).copied().unwrap_or(0);
        if x != 0 {
            inp += x;
            out.push(row("row", vec![t(label), t(kz), t(""), Cell::M(-x), Cell::M(-x)]));
        }
    }
    let due = sum - inp;
    out.push(row("total", vec![t(if due >= 0 { "Verbleibende Zahlung an das Finanzamt" } else { "Verbleibender Überschuss (Erstattung)" }), t("83"), t(""), Cell::M(due), t("")]));
    let next = db::add_days(to, 10);
    let wd = chrono::NaiveDate::parse_from_str(&next, "%Y-%m-%d").map(|d| chrono::Datelike::weekday(&d).num_days_from_monday()).unwrap_or(0);
    let deadline = db::add_days(&next, match wd { 5 => 2, 6 => 1, _ => 0 });
    let mut notes = vec![
        "Nicht mit ELSTER verbunden: Diese Vorschau wird nirgendwohin übermittelt. Übertrage die Werte selbst oder gib sie deiner Steuerberatung.".to_string(),
        "Die Grundlagen stehen wie im Formular in vollen Euro, deshalb weicht die Steuer um einige Cent von den gebuchten Beträgen ab.".into(),
        if co.vat_method == "ist" { "Ist-Versteuerung: Umsätze zählen mit dem Geldeingang, Umsätze an Unternehmen in der EU mit dem Rechnungsdatum.".into() } else { "Soll-Versteuerung: Umsätze zählen mit dem Rechnungsdatum.".into() },
        format!("Übliche Frist ohne Dauerfristverlängerung: {} (Feiertage nicht berücksichtigt).", de(&deadline)),
    ];
    // Wer sonst keine Umsatzsteuer schuldet, meldet nur die Zeiträume mit Steuer als Leistungsempfänger (§ 18 Abs. 4a UStG)
    let owes = v.tax.values().any(|x| *x != 0);
    let who = if co.small_business { "als Kleinunternehmer" } else { "mit steuerfreiem Beruf" };
    if co.no_deduction() && owes {
        notes.insert(0, format!("Für diesen Zeitraum ist eine Voranmeldung fällig, auch {who}: Du schuldest {} € Umsatzsteuer (§ 18 Abs. 4a UStG). Zeiträume ohne solche Steuer meldest du nicht.", money::fmt(sum)));
    } else if co.no_deduction() {
        notes.insert(0, format!("Für diesen Zeitraum gibst du {who} in der Regel keine Voranmeldung ab. Es ist keine Umsatzsteuer angefallen."));
    }
    let drafts = int(c, "SELECT COUNT(*) FROM documents WHERE company_id=? AND status='neu' AND doc_date BETWEEN ? AND ?", params![co.id, from, to])?;
    if drafts > 0 {
        notes.insert(0, format!("{drafts} Belege aus diesem Zeitraum sind noch nicht gebucht und fehlen hier."));
    }
    let shifted = if co.vat_method == "ist" || co.no_deduction() { vec![] } else { shifted_services(c, co, from, to)? };
    if !shifted.is_empty() {
        notes.insert(0, format!("Bitte prüfen: Bei Soll-Versteuerung entsteht die Steuer mit der Leistung, diese Vorschau rechnet mit dem Rechnungsdatum. Beides liegt hier in verschiedenen Zeiträumen: {}.", enumerate(&shifted)));
    }
    notes.push(DISCLAIMER.into());
    Ok(Report {
        id: "ustva".into(), title: "Umsatzsteuer-Voranmeldung (Vorschau)".into(), subtitle: format!("{} bis {}", de(from), de(to)), from: from.into(), to: to.into(),
        columns: cols(co, &[("Position", false), ("Kennzahl", false), ("Grundlage", true), ("Steuer in {}", true), ("Gebucht in {}", true)]), rows: out, notes,
        meta: json!({ "due": due, "output": sum, "input": inp, "deadline": deadline, "needed": !co.no_deduction() || owes }),
    })
}

/// Offene Posten in der Form der übrigen Auswertungen. Es zählt das Ende des Zeitraums.
pub fn op(c: &Connection, co: &Company, _from: &str, to: &str) -> Res<Report> {
    open_items(c, co, to)
}

pub fn open_items(c: &Connection, co: &Company, date: &str) -> Res<Report> {
    let list = rows(
        c,
        // Aus den Buchungen statt aus dem heutigen Belegstand, damit ein alter Stichtag auch nach einem späteren Storno stimmt
        "SELECT d.id, CASE WHEN e.counter<'7' THEN 'ausgang' ELSE 'eingang' END direction, e.text partner, e.reference number, e.date doc_date, d.due_date, k.payment_days,
          CASE WHEN e.counter<'7' THEN l.debit-l.credit ELSE l.credit-l.debit END - COALESCE((SELECT SUM(amount) FROM allocations a WHERE a.item_entry=e.id AND a.date<=?2),0) open
         FROM entries e JOIN lines l ON l.entry_id=e.id AND l.role='counter' JOIN documents d ON d.id=e.document_id LEFT JOIN contacts k ON k.id=e.contact_id
         WHERE e.company_id=?1 AND e.open_item=1 AND e.storno_of IS NULL AND e.date<=?2 AND NOT EXISTS (SELECT 1 FROM entries x WHERE x.storno_of=e.id AND x.date<=?2)
         ORDER BY e.text COLLATE NOCASE, e.date, e.id",
        params![co.id, date],
    )?;
    let mut out = vec![];
    let mut totals = json!({});
    for (dir, title) in [("ausgang", "Forderungen an Kunden"), ("eingang", "Verbindlichkeiten bei Lieferanten")] {
        let items: Vec<&Value> = list.iter().filter(|d| d["direction"] == dir && d["open"].as_i64() != Some(0)).collect();
        out.push(row("head", vec![t(title), t(""), t(""), t(""), t(""), t("")]));
        let mut sum = 0;
        let mut age = [0; 4];
        for d in &items {
            let s = |k: &str| d[k].as_str().unwrap_or("").to_string();
            let open = d["open"].as_i64().unwrap_or(0);
            let due = if s("due_date").is_empty() { db::add_days(&s("doc_date"), d["payment_days"].as_i64().unwrap_or(co.payment_days)) } else { s("due_date") };
            let late = db::days_between(&due, date);
            age[match late { i64::MIN..=0 => 0, 1..=30 => 1, 31..=60 => 2, _ => 3 }] += open;
            sum += open;
            let state = if late > 0 { format!("{late} {} überfällig", if late == 1 { "Tag" } else { "Tage" }) } else { "nicht fällig".into() };
            out.push(Row { document: d["id"].as_i64(), ..row("row", vec![t(s("partner")), t(s("number")), t(de(&s("doc_date"))), t(de(&due)), t(state), Cell::M(open)]) });
        }
        if items.is_empty() {
            out.push(row("row", vec![t("Keine offenen Posten"), t(""), t(""), t(""), t(""), t("")]));
        }
        out.push(row("sum", vec![t(format!("Summe {title}")), t(""), t(""), t(""), t(""), Cell::M(sum)]));
        totals[dir] = json!({ "sum": sum, "age": age, "count": items.len(), "overdue": age[1] + age[2] + age[3] });
    }
    Ok(Report {
        id: "op".into(), title: "Offene Posten".into(), subtitle: format!("Stichtag {}", de(date)), from: date.into(), to: date.into(),
        columns: cols(co, &[("Kontakt", false), ("Nummer", false), ("Belegdatum", false), ("Fällig", false), ("Status", false), ("Offen in {}", true)]), rows: out,
        notes: vec!["Ohne Zahlungsziel auf dem Beleg gilt die Frist aus Kontakt oder Firmeneinstellungen.".into()], meta: totals,
    })
}

/// Kontenblatt mit laufendem Saldo.
pub fn ledger(c: &Connection, co: &Company, account: &str, from: &str, to: &str) -> Res<Report> {
    let name = db::account_name(c, co.id, account)?;
    let kind = db::text(c, "SELECT kind FROM accounts WHERE company_id=? AND no=?", params![co.id, account])?;
    // Sammelkonten füllen sich nur über die Personenkonten
    let of = if account == co.acc("forderungen") { "LENGTH(l.account)=5 AND l.account<'7' AND ?2<>''" } else if account == co.acc("verbindlichkeiten") { "LENGTH(l.account)=5 AND l.account>='7' AND ?2<>''" } else { "l.account=?2" };
    let start = if kind == "ertrag" || kind == "aufwand" { format!("{}-01-01", &from[..4]) } else { "0000-01-01".into() };
    let opening = int(c, &format!("SELECT SUM(l.debit-l.credit) FROM lines l JOIN entries e ON e.id=l.entry_id WHERE e.company_id=?1 AND {of} AND e.date>=?3 AND e.date<?4"), params![co.id, account, start, from])?;
    let mut bal = opening;
    let mut out = vec![row("sum", vec![t(de(from)), t(""), t("Anfangswert"), t(""), t(""), t(""), saldo(co, opening)])];
    let mut sums = [0, 0];
    for r in rows(
        c,
        &format!("SELECT e.date, e.no, e.text, e.reference, e.document_id, e.counter, l.debit, l.credit, l.role,
           (SELECT account FROM lines b WHERE b.entry_id=e.id AND b.role='base' ORDER BY b.id LIMIT 1) base
         FROM lines l JOIN entries e ON e.id=l.entry_id WHERE e.company_id=?1 AND {of} AND e.date BETWEEN ?3 AND ?4 ORDER BY e.date, e.id, l.id"),
        params![co.id, account, from, to],
    )? {
        let s = |k: &str| r[k].as_str().unwrap_or("").to_string();
        let (d, h) = (r["debit"].as_i64().unwrap_or(0), r["credit"].as_i64().unwrap_or(0));
        bal += d - h;
        sums = [sums[0] + d, sums[1] + h];
        let other = if r["role"] == "counter" { s("base") } else { s("counter") };
        let m = |v: Cents| if v == 0 { t("") } else { Cell::M(v) };
        out.push(Row { document: r["document_id"].as_i64(), ..row("row", vec![t(de(&s("date"))), t(s("reference")), t(s("text")), t(other), m(d), m(h), saldo(co, bal)]) });
    }
    out.push(row("total", vec![t(de(to)), t(""), t("Endsaldo"), t(""), Cell::M(sums[0]), Cell::M(sums[1]), saldo(co, bal)]));
    Ok(Report {
        id: "konto".into(), title: format!("Kontenblatt {account} {name}"), subtitle: format!("{} bis {}", de(from), de(to)), from: from.into(), to: to.into(),
        columns: cols(co, &[("Datum", false), ("Belegnummer", false), ("Text", false), ("Gegenkonto", false), ("Soll", true), ("Haben", true), ("Saldo", true)]), rows: out, notes: vec![], meta: json!({ "balance": bal }),
    })
}

/// Buchungsjournal
pub fn journal(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Report> {
    let acc = accounts(c, co)?;
    let mut out = vec![];
    let mut sums = [0, 0];
    for r in rows(c, "SELECT id, no, date, text, reference, locked FROM entries WHERE company_id=? AND date BETWEEN ? AND ? ORDER BY date, id", params![co.id, from, to])? {
        let s = |k: &str| r[k].as_str().unwrap_or("").to_string();
        let no = r["no"].as_i64().map(|n| n.to_string()).unwrap_or_else(|| "vorläufig".into());
        out.push(row("head", vec![t(format!("{} · {no}", de(&s("date")))), t(format!("{} {}", s("text"), s("reference"))), t(""), t("")]));
        for l in db::entry_lines(c, r["id"].as_i64().unwrap_or(0))? {
            let name = match acc.get(&l.account) { Some(a) => a.name.clone(), None => db::account_name(c, co.id, &l.account)? };
            let m = |v: Cents| if v == 0 { t("") } else { Cell::M(v) };
            sums = [sums[0] + l.debit, sums[1] + l.credit];
            out.push(row("row", vec![t(l.account), t(name), m(l.debit), m(l.credit)]));
        }
    }
    out.push(row("total", vec![t("Summe"), t(""), Cell::M(sums[0]), Cell::M(sums[1])]));
    Ok(Report {
        id: "journal".into(), title: "Buchungsjournal".into(), subtitle: format!("{} bis {}", de(from), de(to)), from: from.into(), to: to.into(),
        columns: cols(co, &[("Konto", false), ("Bezeichnung", false), ("Soll", true), ("Haben", true)]), rows: out, notes: vec![], meta: Value::Null,
    })
}

/// Zeilen der Zusammenfassenden Meldung mit Summe, Kunden ohne gültige Nummer und Zahl der Zeilen
pub(crate) fn zm_rows(c: &Connection, co: &Company, from: &str, to: &str) -> Res<(Vec<Row>, Vec<String>, usize)> {
    let code = |zeile: &str| co.regeln().steuer.iter().find(|t| t.zm == zeile).map_or("", |t| t.code);
    let codes = [(code("L"), "Innergemeinschaftliche Lieferungen", "L"), (code("S"), "Sonstige Leistungen", "S")];
    let list = rows(
        c,
        "SELECT l.tax, COALESCE(k.vat_id,'') vat_id, COALESCE(k.name, e.text) name, SUM(l.credit-l.debit) net FROM lines l JOIN entries e ON e.id=l.entry_id LEFT JOIN contacts k ON k.id=e.contact_id
         WHERE e.company_id=? AND e.date BETWEEN ? AND ? AND l.role='base' AND l.tax IN (?,?) GROUP BY l.tax, REPLACE(UPPER(COALESCE(k.vat_id,'')),' ',''), CASE WHEN COALESCE(k.vat_id,'')='' THEN COALESCE(k.name, e.text) END ORDER BY l.tax DESC, name",
        params![co.id, from, to, codes[0].0, codes[1].0],
    )?;
    let (mut out, mut sums, mut missing) = (vec![], [0, 0], vec![]);
    for (i, (code, title, mark)) in codes.iter().enumerate() {
        for (j, r) in list.iter().filter(|r| r["tax"] == *code && r["net"].as_i64() != Some(0)).enumerate() {
            if j == 0 {
                out.push(row("head", vec![t(*title), t(""), t(""), t(""), t("")]));
            }
            let s = |k: &str| r[k].as_str().unwrap_or("").to_string();
            let (id, net) = (s("vat_id").replace(' ', "").to_uppercase(), r["net"].as_i64().unwrap_or(0));
            let valid = id.len() > 4 && id[..2].chars().all(|c| c.is_ascii_uppercase());
            if !valid {
                missing.push(s("name"));
            }
            sums[i] += net;
            let (land, no) = if valid { (id[..2].to_string(), id[2..].to_string()) } else { (String::new(), "fehlt".into()) };
            // Das deutsche Formular verlangt volle Euro. Für Österreich ist keine Rundung belegt.
            let shown = if co.land == crate::land::Land::De { money::div_round(net as i128, 100) * 100 } else { net };
            out.push(row("row", vec![t(s("name")), t(land), t(no), t(*mark), Cell::M(shown)]));
        }
    }
    let count = out.iter().filter(|r| r.kind == "row").count();
    out.push(row("total", vec![t("Summe"), t(""), t(""), t(""), Cell::M(sums[0] + sums[1])]));
    Ok((out, missing, count))
}

/// Zusammenfassende Meldung (§ 18a UStG): Lieferungen und Leistungen an Unternehmen in der EU je USt-IdNr.
pub fn zm(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Report> {
    let (out, missing, count) = zm_rows(c, co, from, to)?;
    let deadline = db::add_days(to, 25);
    let mut notes = vec![
        "Nicht mit dem Bundeszentralamt für Steuern verbunden: Übertrage die Werte selbst über das BZSt-Onlineportal oder ELSTER.".to_string(),
        format!("Übliche Frist: {} (25 Tage nach Ende des Zeitraums, § 18a UStG). Wochenenden und Feiertage sind nicht berücksichtigt.", de(&deadline)),
        "Meldezeitraum ist in der Regel das Quartal. Bei Lieferungen über 50.000 € im Quartal gilt der Monat.".into(),
    ];
    if co.small_business {
        notes.insert(0, "Als Kleinunternehmer gibst du keine Zusammenfassende Meldung ab (§ 18a Abs. 4 UStG).".into());
    }
    if !missing.is_empty() {
        notes.insert(0, format!("Ohne gültige USt-IdNr. lässt sich nicht melden: {}. Trage sie beim Kontakt ein.", enumerate(&missing)));
    }
    Ok(Report {
        id: "zm".into(), title: "Zusammenfassende Meldung (Vorschau)".into(), subtitle: format!("{} bis {}", de(from), de(to)), from: from.into(), to: to.into(),
        columns: cols(co, &[("Kunde", false), ("Land", false), ("USt-IdNr. ohne Land", false), ("Art", false), ("Summe in {}", true)]), rows: out, notes,
        meta: json!({ "count": if co.small_business { 0 } else { count }, "deadline": deadline, "missing": missing.len() }),
    })
}

/// Kassenbuch zum Ausdrucken und Ablegen
pub fn cash_book(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Report> {
    let v = crate::cash::list(c, co, from, to)?;
    let n = |x: &Value| x.as_i64().unwrap_or(0);
    let mut out = vec![row("sum", vec![t(de(from)), t(""), t("Anfangsbestand"), t(""), t(""), t(""), Cell::M(n(&v["opening"]))])];
    for r in v["rows"].as_array().into_iter().flatten() {
        let s = |k: &str| r[k].as_str().unwrap_or("").to_string();
        let a = n(&r["amount"]);
        let no = r["no"].as_i64().map(|x| x.to_string()).unwrap_or_else(|| "vorläufig".into());
        out.push(Row { document: r["document_id"].as_i64(), ..row("row", vec![t(de(&s("date"))), t(no), t(s("text")), t(s("reference")), if a > 0 { Cell::M(a) } else { t("") }, if a < 0 { Cell::M(-a) } else { t("") }, Cell::M(n(&r["balance"]))]) });
    }
    out.push(row("total", vec![t(de(to)), t(""), t("Endbestand"), t(""), Cell::M(n(&v["in"])), Cell::M(-n(&v["out"])), Cell::M(n(&v["closing"]))]));
    let r = co.regeln();
    let mut notes = if r.kasse.is_empty() {
        vec!["Halte Einnahmen und Ausgaben in bar täglich fest (§ 146 Abs. 1 AO). Endgültig werden die Buchungen mit dem Festschreiben.".to_string()]
    } else {
        r.kasse.iter().map(|x| x.to_string()).chain(["Halte Einnahmen und Ausgaben in bar täglich fest. Endgültig werden die Buchungen mit dem Festschreiben.".to_string()]).collect()
    };
    if let Some(d) = v["negative"].as_str() {
        notes.insert(0, format!("Am {} ist der Bestand negativ. Das kann bei Bargeld nicht stimmen.", de(d)));
    }
    Ok(Report {
        id: "kasse".into(), title: r.worte.kassenbuch.into(), subtitle: format!("{} bis {}", de(from), de(to)), from: from.into(), to: to.into(),
        columns: cols(co, &[("Datum", false), ("Nr.", false), ("Text", false), ("Beleg", false), ("Einnahme", true), ("Ausgabe", true), ("Bestand", true)]), rows: out, notes, meta: json!({ "closing": v["closing"] }),
    })
}

/// Umsatzsteuer und Ergebnis mit der Auswertung, die das Land dafür vorsieht
pub fn steuer(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Report> {
    nach_land(c, co, co.regeln().steuerbericht, from, to)
}
pub fn ergebnis(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Report> {
    nach_land(c, co, co.regeln().ergebnisbericht, from, to)
}
fn nach_land(c: &Connection, co: &Company, id: &str, from: &str, to: &str) -> Res<Report> {
    (co.land.bericht(id).ok_or("Diese Auswertung gibt es nicht.")?.bauen)(c, co, from, to)
}

pub fn build(c: &Connection, co: &Company, p: &Value) -> Res<Report> {
    let (from, to) = (p["from"].as_str().unwrap_or(""), p["to"].as_str().unwrap_or(""));
    if !db::valid_date(from) || !db::valid_date(to) || from > to {
        return Err("Bitte einen gültigen Zeitraum wählen.".into());
    }
    let id = p["id"].as_str().unwrap_or("");
    let land = co.regeln();
    let mut r = match co.land.bericht(id) {
        Some(b) => (b.bauen)(c, co, from, to),
        None if id == "konto" => ledger(c, co, p["account"].as_str().unwrap_or(""), from, to),
        None => Err(if crate::land::ALLE.iter().any(|l| l.bericht(id).is_some()) { format!("Diese Auswertung gibt es für Firmen {} nicht.", land.ort) } else { "Diese Auswertung gibt es nicht.".into() }),
    }?;
    // Reine Listen brauchen den Hinweis nicht
    let plain = ["op", "journal", "konto", "kasse", "zm"].contains(&id);
    if !land.hinweis.is_empty() {
        if !plain {
            r.notes.insert(0, land.hinweis.into());
        }
    } else if let Some(n) = crate::pruefstand::tax_note(to).filter(|_| !plain) {
        r.notes.insert(0, n.into());
    }
    Ok(r)
}
