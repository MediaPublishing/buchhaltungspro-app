//! Auswertungen für die Schweiz: MWST-Abrechnung effektiv und mit Saldosteuersatz, Erfolgsrechnung, Vermögensübersicht, Einnahmen und Ausgaben.
//! Ziffern und Gliederung stehen in reference/laender/schweiz.md, Abschnitte 3 und 4.
use crate::{
    db::{self, de, int, Company, Res},
    land::Land,
    money::{self, Cents, Satz},
    reports::{self, cols, enumerate, row, t, Cell, Report, Row, DISCLAIMER},
    tax::{Kind, TaxCode},
};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const UMSATZ: &[(&str, &str)] = &[
    ("303", "Normalsatz 8,1 %"), ("302", "Normalsatz 7,7 % (Leistungen bis 2023)"), ("313", "Reduzierter Satz 2,6 %"), ("312", "Reduzierter Satz 2,5 % (Leistungen bis 2023)"),
    ("343", "Beherbergung 3,8 %"), ("342", "Beherbergung 3,7 % (Leistungen bis 2023)"),
];
const ABZUG: &[(&str, &str)] = &[("220", "Von der Steuer befreite Leistungen, zum Beispiel Ausfuhr"), ("221", "Leistungen mit Ort im Ausland"), ("230", "Von der Steuer ausgenommene Leistungen"), ("235", "Entgeltsminderungen wie Skonto und Rabatt")];
const BEZUG: &[(&str, &str)] = &[("383", "Bezugsteuer 8,1 %"), ("382", "Bezugsteuer 7,7 % (Leistungen bis 2023)")];
const VORSTEUER: &[(&str, &str)] = &[("400", "Vorsteuer auf Material und Dienstleistungen"), ("405", "Vorsteuer auf Investitionen und übrigem Betriebsaufwand")];
/// Diese Ziffern rechnet die App nicht
const SELBST: &[(&str, &str)] = &[
    ("205", "Optierte Leistungen"), ("225", "Übertragung im Meldeverfahren"), ("280", "Diverses"), ("410", "Einlageentsteuerung"), ("415", "Vorsteuerkorrektur"), ("420", "Vorsteuerkürzung"),
    ("900", "Subventionen und Ähnliches"), ("910", "Spenden, Dividenden, Schadenersatz"),
];

#[derive(Debug, Default)]
pub struct Mwst {
    /// Umsatz, Steuer oder Vorsteuer je Ziffer, in Rappen und ungerundet
    pub ziffer: BTreeMap<String, Cents>,
    /// Steuer je Umsatzziffer: errechnet und gebucht
    pub steuer: BTreeMap<String, (Cents, Cents)>,
    /// Saldosteuersatz: Umsatz inklusive MWST und Steuer je bewilligtem Satz
    pub saldo: Vec<(Satz, Cents, Cents)>,
    /// Erlöskonten ohne zugeordneten Saldosteuersatz, mit ihrem Umsatz
    pub offen: Vec<(String, Cents)>,
    pub schuld: Cents,
    pub vorsteuer: Cents,
    /// Positiv: zu bezahlen (Ziffer 500), negativ: Guthaben (510)
    pub zahllast: Cents,
}

/// Bewilligte Saldosteuersätze der Firma
pub fn saldosaetze(co: &Company) -> Vec<Satz> {
    co.saldo["saetze"].as_array().into_iter().flatten().filter_map(|x| x.as_str().and_then(Satz::lesen)).collect()
}

/// Der Satz eines Erlöskontos. Bei nur einem bewilligten Satz gilt er für alle Konten.
fn saldosatz(co: &Company, konto: &str) -> Option<Satz> {
    let alle = saldosaetze(co);
    match alle.as_slice() {
        [einer] => Some(*einer),
        _ => co.saldo["konten"][konto].as_str().and_then(Satz::lesen).filter(|s| alle.contains(s)),
    }
}

/// Wann ein Schlüssel zählt (MWSTG Art. 40 und 48). Bei vereinnahmten Entgelten zählt alles mit der Zahlung, bei vereinbarten mit dem Belegdatum.
/// Die Einfuhrsteuer zählt immer mit dem Datum des Zollbelegs. Bezugsteuer ohne eigene Steuerpflicht entsteht immer mit der Zahlung.
fn bezahlt(co: &Company, tc: &TaxCode) -> bool {
    match tc.kind {
        Kind::Zoll => false,
        Kind::Both | Kind::Owed if co.status() == "keine" => true,
        _ => co.vat_method == "ist",
    }
}

pub fn mwst_werte(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Mwst> {
    let acc = reports::accounts(c, co)?;
    let mut v = reports::Vat::default();
    let mut m = Mwst::default();
    let mut minderung = 0;
    let mut je_satz: BTreeMap<Satz, Cents> = BTreeMap::new();
    let mut offen: BTreeMap<String, Cents> = BTreeMap::new();
    for (f, tc) in reports::tax_flows(c, co, from, to, &|t| bezahlt(co, t))? {
        v.add(&f, tc);
        let l = &f.line;
        let credit = l.credit - l.debit;
        let saldo = matches!(tc.kz_base, "323" | "322");
        if l.role == "base" && (tc.kind == Kind::Output || saldo) && acc.get(&l.account).is_some_and(|a| ["skonto_gewaehrt", "debitorenverlust"].contains(&a.key.as_str())) {
            minderung -= credit;
        }
        if l.role == "base" && saldo {
            match saldosatz(co, &l.account) {
                Some(s) => *je_satz.entry(s).or_default() += credit,
                None => *offen.entry(l.account.clone()).or_default() += credit,
            }
        }
    }
    let base = |z: &str| v.base.get(z).copied().unwrap_or(0);
    let mut set = |z: &str, x: Cents| {
        if x != 0 {
            m.ziffer.insert(z.into(), x);
        }
    };
    let steuerbar: Cents = UMSATZ.iter().map(|x| base(x.0)).sum::<Cents>() + base("323") + base("322");
    let frei: Cents = ["220", "221", "230"].iter().map(|z| base(z)).sum();
    set("200", steuerbar + minderung + frei);
    for z in ["220", "221", "230"] {
        set(z, base(z));
    }
    set("235", minderung);
    set("289", frei + minderung);
    set("299", steuerbar);
    let satz = |z: &str| co.regeln().steuer.iter().find(|x| x.kz_base == z).map(|x| x.rate).unwrap_or_default();
    for (z, _) in UMSATZ.iter().chain(BEZUG) {
        let b = base(z);
        set(z, b);
        let tax = money::tax_from_net(b, satz(z));
        let booked = v.tax.get(*z).copied().unwrap_or(0);
        if tax != 0 || booked != 0 {
            m.steuer.insert(z.to_string(), (tax, booked));
            m.schuld += tax;
        }
    }
    for z in ["323", "322"] {
        set(z, base(z));
    }
    for (s, umsatz) in je_satz {
        let tax = money::tax_from_net(umsatz, s);
        m.schuld += tax;
        m.saldo.push((s, umsatz, tax));
    }
    m.offen = offen.into_iter().filter(|x| x.1 != 0).collect();
    for (z, _) in VORSTEUER {
        let x = v.input.get(*z).copied().unwrap_or(0);
        set(z, x);
        m.vorsteuer += x;
    }
    set("399", m.schuld);
    set("479", m.vorsteuer);
    m.zahllast = m.schuld - m.vorsteuer;
    set(if m.zahllast >= 0 { "500" } else { "510" }, m.zahllast.abs());
    Ok(m)
}

/// Umsatz eines Jahres nach Belegdatum, ohne Zinsen und betriebsfremde Erträge
pub fn jahresumsatz(c: &Connection, co: &Company, bis: &str) -> Res<Cents> {
    Ok(reports::bwa_groups(c, co, &format!("{}-01-01", &bis[..4]), bis)?.get("umsatz").copied().unwrap_or(0))
}

/// Gebuchte Einkäufe bei Lieferanten im Ausland in diesem Jahr, laut Beleg
pub fn auslandsbezug(c: &Connection, co: &Company, bis: &str) -> Res<Cents> {
    int(c, "SELECT SUM(gross) FROM documents WHERE company_id=? AND direction='eingang' AND status='gebucht' AND origin NOT IN ('','?',?) AND doc_date BETWEEN ? AND ?", params![co.id, co.regeln().id, format!("{}-01-01", &bis[..4]), bis])
}

/// Hinweise zu den Grenzen des Jahres, für den Bericht und die Übersicht
pub fn grenzen(c: &Connection, co: &Company, bis: &str) -> Res<Vec<String>> {
    let mut out = vec![];
    match co.status() {
        "saldo" => {
            let m = mwst_werte(c, co, &format!("{}-01-01", &bis[..4]), bis)?;
            let steuer: Cents = m.saldo.iter().map(|x| x.2).sum();
            if steuer > crate::land::SALDO_STEUER {
                out.push(format!("Die Steuer nach Saldosteuersatz liegt in diesem Jahr bei {}, erlaubt sind höchstens CHF 108’000. Sprich mit deinem Treuhänder über den Wechsel zur effektiven Methode.", co.geld(steuer)));
            }
        }
        "keine" => {
            let x = auslandsbezug(c, co, bis)?;
            if x > crate::land::BEZUG_GRENZE {
                out.push(format!("Du hast in diesem Jahr für {} bei Lieferanten im Ausland eingekauft. Bei Bezügen über CHF 10’000 im Jahr kann Bezugsteuer anfallen, auch ohne Steuerpflicht. Kläre das mit deinem Treuhänder.", co.geld(x)));
            }
        }
        _ => {}
    }
    Ok(out)
}

pub fn mwst(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Report> {
    let m = mwst_werte(c, co, from, to)?;
    let z = |k: &str| m.ziffer.get(k).copied().unwrap_or(0);
    let status = co.status();
    let franken = |x: Cents| t(co.geld(money::div_round(x as i128, 100) * 100).trim_end_matches(".00").to_string());
    let leer = || t("");
    let head = |s: &str| row("head", vec![t(s), leer(), leer(), leer(), leer()]);
    let mut out = vec![head("Umsatz"), row("row", vec![t(if status == "saldo" { "Total der Entgelte, inklusive MWST" } else { "Total der Entgelte" }), t("200"), franken(z("200")), leer(), leer()])];
    for (k, label) in ABZUG.iter().filter(|x| z(x.0) != 0) {
        out.push(row("row", vec![t(*label), t(*k), franken(z(k)), leer(), leer()]));
    }
    if z("289") != 0 {
        out.push(row("sum", vec![t("Total Abzüge"), t("289"), franken(z("289")), leer(), leer()]));
    }
    out.push(row("sum", vec![t("Steuerbarer Gesamtumsatz"), t("299"), franken(z("299")), leer(), leer()]));
    out.push(head("Steuerberechnung"));
    let steuer = |out: &mut Vec<Row>, list: &[(&str, &str)]| {
        for (k, label) in list {
            if let Some((tax, booked)) = m.steuer.get(*k) {
                out.push(row("row", vec![t(*label), t(*k), franken(z(k)), Cell::M(*tax), Cell::M(*booked)]));
            }
        }
    };
    steuer(&mut out, UMSATZ);
    for k in ["323", "322"].into_iter().filter(|k| z(k) != 0) {
        out.push(row("row", vec![t(if k == "323" { "Umsatz zum Saldosteuersatz" } else { "Umsatz zum Saldosteuersatz (Leistungen bis 2023)" }), t(k), franken(z(k)), leer(), leer()]));
    }
    for (s, umsatz, tax) in &m.saldo {
        out.push(row("detail", vec![t(format!("davon mit {s} %")), leer(), franken(*umsatz), Cell::M(*tax), leer()]));
    }
    steuer(&mut out, BEZUG);
    out.push(row("sum", vec![t("Total geschuldete Steuer"), t("399"), leer(), Cell::M(m.schuld), leer()]));
    if VORSTEUER.iter().any(|x| z(x.0) != 0) {
        out.push(head("Vorsteuer"));
        for (k, label) in VORSTEUER.iter().filter(|x| z(x.0) != 0) {
            out.push(row("row", vec![t(*label), t(*k), leer(), Cell::M(-z(k)), Cell::M(-z(k))]));
        }
        out.push(row("sum", vec![t("Total Vorsteuer"), t("479"), leer(), Cell::M(-m.vorsteuer), leer()]));
    }
    out.push(row("total", vec![t(if m.zahllast >= 0 { "Zu bezahlen" } else { "Guthaben" }), t(if m.zahllast >= 0 { "500" } else { "510" }), leer(), Cell::M(m.zahllast), leer()]));
    let owes = m.steuer.values().any(|x| x.0 != 0);
    if status != "keine" || owes {
        out.push(head("Diese Ziffern rechnet die App nicht"));
        for (k, label) in SELBST {
            out.push(row("row", vec![t(*label), t(*k), t("trägst du selbst ein"), leer(), leer()]));
        }
    }

    let deadline = (co.regeln().frist)(to);
    let mut notes = vec![];
    match status {
        "keine" => notes.push("Deine Firma ist als nicht steuerpflichtig eingetragen und reicht keine MWST-Abrechnung ein. Die Pflicht beginnt in der Regel ab CHF 100’000 Umsatz im Jahr.".to_string()),
        "saldo" => {
            notes.push("Saldosteuersatz: Der Umsatz zählt inklusive MWST, die Steuer ist Umsatz mal bewilligter Satz. Vorsteuer ziehst du nicht ab. Abgerechnet wird halbjährlich.".into());
            if saldosaetze(co).is_empty() {
                notes.insert(0, "Trage deine bewilligten Saldosteuersätze in den Einstellungen unter „Firma und Steuer“ ein. Ohne sie rechnet die App keine Steuer.".into());
            } else if !m.offen.is_empty() {
                notes.insert(0, format!("Diesen Erlöskonten ist noch kein Saldosteuersatz zugeordnet, ihr Umsatz fehlt in der Steuer: {}.", enumerate(&m.offen.iter().map(|(no, x)| format!("{no} mit {}", co.geld(*x))).collect::<Vec<_>>())));
            }
            let steuer: Cents = m.saldo.iter().map(|x| x.2).sum();
            if steuer != 0 {
                notes.push(format!("Vorschlag für die Buchung zum Ende der Periode: {} im Soll auf {}, im Haben auf {}.", co.geld(steuer), co.acc("mwst_saldo"), co.acc("ustva")));
            }
        }
        _ => {}
    }
    if status == "keine" && owes {
        notes.push("Bezugsteuer entsteht bei dir mit der Zahlung an den Lieferanten im Ausland, nicht schon mit seiner Rechnung (Art. 48 MWSTG).".into());
    }
    if status != "keine" {
        let was = if status == "saldo" { "Umsatz und Bezugsteuer zählen" } else { "Umsatz, Bezugsteuer und Vorsteuer zählen" };
        notes.push(if co.vat_method == "ist" { format!("Vereinnahmte Entgelte: {was} mit der Zahlung (Art. 40 MWSTG).") } else { format!("Vereinbarte Entgelte: {was} mit dem Rechnungsdatum (Art. 40 MWSTG).") });
        if status != "saldo" {
            notes.push("Einfuhrsteuer zählt unabhängig davon mit dem Datum des Zollbelegs. Erfasse ihn mit seinem eigenen Datum, nicht mit dem der Zahlung.".into());
        }
        notes.push("Umsätze stehen in ganzen Franken, die Steuer auf den Rappen. Sie ist aus dem Umsatz errechnet und kann um einige Rappen von den gebuchten Beträgen abweichen.".into());
        notes.push(format!("Einreichen und bezahlen bis {}, das sind 60 Tage nach dem Ende der Periode.", de(&deadline)));
    }
    notes.push("Nicht mit der ESTV verbunden: Die App übermittelt nichts und erzeugt keine Datei dafür. Übertrage die Werte selbst oder gib sie deinem Treuhänder.".into());
    for x in grenzen(c, co, to)?.into_iter().rev() {
        notes.insert(0, x);
    }
    let drafts = int(c, "SELECT COUNT(*) FROM documents WHERE company_id=? AND status='neu' AND doc_date BETWEEN ? AND ?", params![co.id, from, to])?;
    if drafts > 0 {
        notes.insert(0, format!("{drafts} Belege aus diesem Zeitraum sind noch nicht gebucht und fehlen hier."));
    }
    let shifted = if co.vat_method == "ist" || status == "keine" { vec![] } else { reports::shifted_services(c, co, from, to)? };
    if !shifted.is_empty() {
        notes.push(format!("Rechnung und Leistung liegen hier in verschiedenen Zeiträumen: {}. Für den Steuersatz zählt der Tag der Leistung.", enumerate(&shifted)));
    }
    notes.push(DISCLAIMER.into());
    let title = if status == "saldo" { "MWST-Abrechnung mit Saldosteuersatz (Vorschau)" } else { "MWST-Abrechnung (Vorschau)" };
    Ok(Report {
        id: "mwst".into(), title: title.into(), subtitle: format!("{} bis {}", de(from), de(to)), from: from.into(), to: to.into(),
        columns: cols(co, &[("Position", false), ("Ziffer", false), ("Umsatz", true), ("Steuer in {}", true), ("Gebucht in {}", true)]), rows: out, notes,
        meta: json!({ "due": m.zahllast, "output": m.schuld, "input": m.vorsteuer, "deadline": deadline, "needed": status != "keine" || owes, "kz": m.ziffer }),
    })
}

/// Gliederung der Erfolgsrechnung nach OR Art. 959b. Bestandesänderungen führt die App nicht.
const ERFOLG: &[(&str, &str)] = &[
    ("R_ERLOES", "Nettoerlöse aus Lieferungen und Leistungen"), ("R_MATERIAL", "Materialaufwand"), ("R_PERSONAL", "Personalaufwand"), ("R_UEBRIG", "Übriger betrieblicher Aufwand"), ("R_AFA", "Abschreibungen"),
    ("R_FINAUFWAND", "Finanzaufwand"), ("R_FINERTRAG", "Finanzertrag"), ("R_FREMD", "Betriebsfremder Aufwand und Ertrag"), ("R_AO", "Außerordentlicher Aufwand und Ertrag"), ("R_STEUER", "Direkte Steuern"),
];

type Gruppen = BTreeMap<String, BTreeMap<String, Cents>>;

fn zeilen(co: &Company, acc: &BTreeMap<String, reports::Acc>, g: &Gruppen, list: &[(&str, &str)], out: &mut Vec<Row>) -> Cents {
    let mut sum = 0;
    for (key, label) in list {
        let Some(m) = g.get(*key).filter(|m| m.values().any(|v| *v != 0)) else { continue };
        let s: Cents = m.values().sum();
        sum += s;
        out.push(row("row", vec![t(*label), Cell::M(s)]));
        for (no, v) in m.iter().filter(|x| *x.1 != 0) {
            let name = acc.get(no).map_or("", |a| &a.name);
            out.push(Row { account: no.clone(), ..row("detail", vec![t(format!("{no} {name}")), Cell::M(*v)]) });
        }
    }
    debug_assert_eq!(co.land, Land::Ch);
    sum
}

pub fn erfolgsrechnung(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Report> {
    let acc = reports::accounts(c, co)?;
    let mut g = Gruppen::new();
    for f in reports::accrual_lines(c, co, from, to)? {
        if let Some(a) = acc.get(&f.line.account).filter(|a| !a.euer.is_empty()) {
            *g.entry(a.euer.clone()).or_default().entry(f.line.account.clone()).or_default() += f.line.credit - f.line.debit;
        }
    }
    let mut out = vec![];
    let betrieb = zeilen(co, &acc, &g, &ERFOLG[..5], &mut out);
    out.push(row("sum", vec![t("Betriebliches Ergebnis"), Cell::M(betrieb)]));
    let rest = zeilen(co, &acc, &g, &ERFOLG[5..], &mut out);
    let result = betrieb + rest;
    out.push(row("total", vec![t(if result >= 0 { "Gewinn" } else { "Verlust" }), Cell::M(result)]));
    let income: Cents = ["R_ERLOES", "R_FINERTRAG"].iter().filter_map(|k| g.get(*k)).flat_map(|m| m.values()).sum();
    Ok(Report {
        id: "erfolg".into(), title: "Erfolgsrechnung".into(), subtitle: format!("{} bis {}", de(from), de(to)), from: from.into(), to: to.into(),
        columns: cols(co, &[("Position", false), ("Betrag in {}", true)]), rows: out,
        notes: vec![
            "Gliederung nach OR Art. 959b, Aufwand mit Minus. Gerechnet nach Belegdatum, auch wenn noch nicht bezahlt wurde.".into(),
            "Bestandesänderungen, Rückstellungen und Abgrenzungen führt die App nicht. Einen Jahresabschluss mit Anhang macht dein Treuhänder.".into(), DISCLAIMER.into(),
        ],
        meta: json!({ "income": income, "expense": income - result, "profit": result }),
    })
}

/// Bestände der Klassen 1 und 2 zum Ende des Zeitraums. Das ist keine Bilanz im Sinn des OR.
pub fn vermoegen(c: &Connection, co: &Company, _from: &str, to: &str) -> Res<Report> {
    let acc = reports::accounts(c, co)?;
    let (mut m, mut result): (BTreeMap<String, Cents>, Cents) = Default::default();
    for f in reports::accrual_lines(c, co, "0000-01-01", to)? {
        let v = f.line.debit - f.line.credit;
        // Kunden und Lieferanten laufen auf ihren Sammelkonten zusammen
        let no = if f.line.account.len() == 5 { co.acc(if f.line.account.as_str() < "7" { "forderungen" } else { "verbindlichkeiten" }) } else { f.line.account };
        match acc.get(&no).map(|a| a.kind.as_str()) {
            Some("ertrag" | "aufwand") => result -= v,
            _ => *m.entry(no).or_default() += v,
        }
    }
    let mut out = vec![];
    let mut block = |title: &str, sum: &str, sign: i64, pick: &dyn Fn(&str, &str) -> bool, extra: Option<(&str, Cents)>| {
        out.push(row("head", vec![t(title), t("")]));
        let mut s = 0;
        for (no, v) in m.iter().filter(|(no, v)| **v != 0 && pick(no, acc.get(*no).map_or("", |a| &a.kind))) {
            s += sign * v;
            out.push(Row { account: no.clone(), ..row("row", vec![t(format!("{no} {}", acc.get(no).map_or("", |a| &a.name))), Cell::M(sign * v)]) });
        }
        if let Some((label, v)) = extra.filter(|x| x.1 != 0) {
            s += v;
            out.push(row("row", vec![t(label), Cell::M(v)]));
        }
        out.push(row("sum", vec![t(sum), Cell::M(s)]));
        s
    };
    let aktiven = block("Aktiven", "Summe Aktiven", 1, &|no, _| no.starts_with('1'), None);
    let schulden = block("Schulden", "Summe Schulden", -1, &|no, kind| !no.starts_with('1') && kind != "eigen", None);
    let eigen = block("Eigenkapital", "Summe Eigenkapital", -1, &|no, kind| !no.starts_with('1') && kind == "eigen", Some(("Ergebnis bis zu diesem Tag (rechnerisch)", result)));
    out.push(row("total", vec![t("Schulden und Eigenkapital"), Cell::M(schulden + eigen)]));
    Ok(Report {
        id: "vermoegen".into(), title: "Vermögensübersicht".into(), subtitle: format!("Stand {}", de(to)), from: to.into(), to: to.into(),
        columns: cols(co, &[("Position", false), ("Betrag in {}", true)]), rows: out,
        notes: vec!["Bestände aus den erfassten Buchungen. Diese Übersicht ersetzt keinen Jahresabschluss, den macht dein Treuhänder.".into(), DISCLAIMER.into()],
        meta: json!({ "assets": aktiven, "liabilities": schulden, "equity": eigen, "balanced": aktiven == schulden + eigen }),
    })
}

/// Einnahmen und Ausgaben nach Zahlung für die vereinfachte Buchführung (OR Art. 957)
pub fn einnahmen(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Report> {
    let acc = reports::accounts(c, co)?;
    let carried = reports::carried(c, co)?;
    let mut g = Gruppen::new();
    for f in reports::cash_lines(c, co, from, to)? {
        let l = &f.line;
        let Some(a) = acc.get(&l.account) else { continue };
        let kind = crate::tax::get(&l.tax).map_or(Kind::None, |x| x.kind);
        if l.role == "tax_cost" || l.role.starts_with("tax_") && matches!(kind, Kind::Both | Kind::Owed) || carried.contains(&f.entry_id) {
            continue;
        }
        let v = l.credit - l.debit;
        let key = match a.euer.as_str() {
            // Eine Abschreibung ist keine Zahlung, die Anschaffung schon
            "R_AFA" => continue,
            "" if l.role == "tax_out" => "MWST_EIN",
            "" if l.role == "tax_in" => "MWST_VST",
            "" if a.key == "ustva" && l.role != "counter" => "MWST_ZAHL",
            "" if l.role == "base" && a.kind == "aktiv" && (l.account.starts_with("15") || l.account.starts_with("17")) => "ANLAGE",
            "" => continue,
            x => x,
        };
        *g.entry(key.into()).or_default().entry(l.account.clone()).or_default() += v;
    }
    let list: Vec<(&str, &str)> = ERFOLG.iter().copied().chain([("MWST_EIN", "Eingenommene MWST"), ("MWST_VST", "Bezahlte Vorsteuer"), ("MWST_ZAHL", "Zahlungen an die ESTV"), ("ANLAGE", "Anschaffungen")]).collect();
    // Einnahme oder Ausgabe entscheidet die Summe der Zeile
    let total = |k: &str| g.get(k).map_or(0, |m| m.values().sum::<Cents>());
    let mut out = vec![];
    let mut sums = [0, 0];
    for (i, (title, plus)) in [("Einnahmen", true), ("Ausgaben", false)].into_iter().enumerate() {
        out.push(row("head", vec![t(title), t("")]));
        let part: Vec<(&str, &str)> = list.iter().copied().filter(|x| total(x.0) != 0 && (total(x.0) > 0) == plus).collect();
        sums[i] = zeilen(co, &acc, &g, &part, &mut out);
        out.push(row("sum", vec![t(format!("Summe {title}")), Cell::M(sums[i])]));
    }
    let result = sums[0] + sums[1];
    out.push(row("total", vec![t(if result >= 0 { "Überschuss" } else { "Fehlbetrag" }), Cell::M(result)]));
    let mut notes = vec!["Ein Beleg zählt, sobald er bezahlt ist. Private Einlagen und Rückzüge, Darlehen und Überträge zählen nicht mit.".to_string()];
    let umsatz = jahresumsatz(c, co, to)?;
    if co.form() == "J" {
        notes.insert(0, "Eine GmbH oder AG braucht immer eine vollständige Buchführung mit Jahresabschluss. Diese Rechnung reicht dafür nicht.".into());
    } else if umsatz >= crate::land::VEREINFACHT {
        notes.insert(0, format!("Der Umsatz liegt in diesem Jahr bei {}. Diese einfache Rechnung genügt nur unter CHF 500’000 Umsatz im letzten Geschäftsjahr.", co.geld(umsatz)));
    }
    notes.push("Zur vereinfachten Buchführung gehört auch die Vermögenslage, siehe „Vermögen“.".into());
    notes.push(DISCLAIMER.into());
    Ok(Report {
        id: "einnahmen".into(), title: "Einnahmen- und Ausgabenrechnung".into(), subtitle: format!("{} bis {}", de(from), de(to)), from: from.into(), to: to.into(),
        columns: cols(co, &[("Position", false), ("Betrag in {}", true)]), rows: out, notes, meta: json!({ "income": sums[0], "expense": -sums[1], "profit": result }),
    })
}

/// Prüft die eingetragenen Saldosteuersätze: „6,2“ oder „6.2“, dazu die Zuordnung Konto zu Satz.
pub fn saldo_pruefen(c: &Connection, co: &Company, v: &Value) -> Res<Value> {
    let mut saetze: Vec<Satz> = vec![];
    for x in v["saetze"].as_array().into_iter().flatten() {
        let text = x.as_str().map(String::from).unwrap_or_else(|| x.to_string());
        let s = Satz::lesen(&text).filter(|s| (1..=81).contains(&s.in_zehnteln())).ok_or_else(|| format!("„{text}“ ist kein Saldosteuersatz. Trage ihn so ein, wie er in der Bewilligung der ESTV steht, zum Beispiel 6,2."))?;
        if saetze.contains(&s) {
            return Err(format!("Der Satz {s} % steht schon in der Liste."));
        }
        saetze.push(s);
    }
    let mut konten = serde_json::Map::new();
    for (no, x) in v["konten"].as_object().into_iter().flatten() {
        let Some(s) = x.as_str().filter(|x| !x.is_empty()).map(|x| Satz::lesen(x).ok_or("Unbekannter Satz.")).transpose()? else { continue };
        if !saetze.contains(&s) {
            continue;
        }
        if db::text(c, "SELECT kind FROM accounts WHERE company_id=? AND no=?", params![co.id, no])? != "ertrag" {
            return Err(format!("{no} ist kein Erlöskonto."));
        }
        konten.insert(no.clone(), json!(s.text()));
    }
    Ok(json!({ "saetze": saetze.iter().map(|s| s.text()).collect::<Vec<_>>(), "konten": konten }))
}
