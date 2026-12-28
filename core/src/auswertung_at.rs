//! Auswertungen für Österreich: UVA-Vorschau, Zusammenfassende Meldung und Einnahmen-Ausgaben-Rechnung.
//! Kennzahlen und Prüfregeln stehen in reference/laender/oesterreich.md, Abschnitte 3 und 5.
use crate::{
    db::{self, de, int, Company, Res},
    money::{self, Cents},
    reports::{self, cols, enumerate, row, t, Cell, Report, Row, DISCLAIMER},
    tax::{Kind, TaxCode},
};
use rusqlite::{params, Connection};
use serde_json::json;
use std::collections::BTreeMap;

/// Steuerpflichtige Umsätze und Erwerbe: Kennzahl der Grundlage und Bezeichnung
const SAETZE: &[(&str, &str)] = &[("022", "Umsätze mit 20 %"), ("029", "Umsätze mit 10 %"), ("006", "Umsätze mit 13 %"), ("124", "Umsätze mit 4,9 %")];
const ERWERBE: &[(&str, &str)] = &[("072", "Erwerbe mit 20 %"), ("073", "Erwerbe mit 10 %"), ("008", "Erwerbe mit 13 %"), ("125", "Erwerbe mit 4,9 %")];
/// Steuerfrei mit und ohne Vorsteuerabzug
const FREI: &[(&str, &str)] = &[
    ("011", "Steuerfrei: Ausfuhr"), ("015", "Steuerfrei: § 6 Abs. 1 Z 2 bis 6 UStG"), ("017", "Steuerfrei: innergemeinschaftliche Lieferungen"), ("019", "Steuerfrei ohne Vorsteuer: Grundstücksumsätze"),
    ("016", "Steuerfrei ohne Vorsteuer: Kleinunternehmer"), ("020", "Steuerfrei ohne Vorsteuer: übrige"),
];
const SCHULD: &[(&str, &str, &str)] = &[("RC057", "057", "Steuerschuld für Leistungen aus dem Ausland (§ 19 Abs. 1 UStG)"), ("RC048", "048", "Steuerschuld für bezogene Bauleistungen (§ 19 Abs. 1a UStG)")];
const VORSTEUER: &[(&str, &str)] = &[
    ("060", "Vorsteuer aus Rechnungen"), ("061", "Bezahlte Einfuhrumsatzsteuer"), ("065", "Vorsteuer aus innergemeinschaftlichen Erwerben"), ("066", "Vorsteuer zu Leistungen aus dem Ausland"), ("082", "Vorsteuer zu Bauleistungen"),
];

/// Wann ein Schlüssel zählt: Bei Istbesteuerung zählen eigene Umsätze und die Vorsteuer aus Rechnungen mit der Zahlung.
/// Leistungen aus dem Ausland, Erwerbe und Umsätze in der EU zählen immer mit dem Belegdatum, die Einfuhrumsatzsteuer immer mit der Zahlung.
/// Vorsteuer bei Istbesteuerung: § 12 Abs. 1 Z 1 lit. a UStG. Die Ausnahme ab über 2.000.000 € Vorjahresumsatz rechnet die App nicht, der Bericht nennt sie.
fn bezahlt(co: &Company, tc: &TaxCode) -> bool {
    match tc.kind {
        Kind::Zoll => true,
        Kind::Output | Kind::Exempt | Kind::Input => co.vat_method == "ist" && tc.zm.is_empty(),
        _ => false,
    }
}

/// Die Kennzahlen eines Zeitraums, so wie sie ins Formular gehören. Alle Beträge in Cent, nichts ist gerundet.
#[derive(Debug, Default)]
pub struct Uva {
    pub kz: BTreeMap<String, Cents>,
    /// Steuer je Kennzahl der Grundlage: errechnet und gebucht
    pub steuer: BTreeMap<String, (Cents, Cents)>,
    pub ust: Cents,
    pub vst: Cents,
    /// Vorauszahlung (positiv) oder Überschuss, Kennzahl 095
    pub zahllast: Cents,
    /// Kennzahlen, deren Grundlage im Minus lag
    pub negativ: Vec<String>,
}

pub fn uva_werte(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Uva> {
    let mut v = reports::Vat::default();
    for (f, tc) in reports::tax_flows(c, co, from, to, &|t| bezahlt(co, t))? {
        if !tc.kz_base.is_empty() || !tc.kz_input.is_empty() {
            v.add(&f, tc);
        }
    }
    let mut u = Uva::default();
    let satz = |kz: &str| co.regeln().steuer.iter().find(|x| x.kz_base == kz && matches!(x.kind, Kind::Output | Kind::Both)).map(|x| x.rate).unwrap_or_default();
    let base = |kz: &str| v.base.get(kz).copied().unwrap_or(0);
    let gebucht = |kz: &str| v.tax.get(kz).copied().unwrap_or(0);
    let set = |u: &mut Uva, kz: &str, x: Cents| {
        if x != 0 {
            *u.kz.entry(kz.into()).or_default() += x;
        }
    };
    let mut korrektur = 0;
    // Umsätze. Eine negative Grundlage kommt nicht ins Formular, ihre Steuer steht in 090.
    for (kz, _) in SAETZE.iter().chain(ERWERBE) {
        let b = base(kz);
        if b < 0 {
            korrektur += gebucht(kz);
            u.negativ.push(kz.to_string());
        } else if b > 0 {
            let tax = money::tax_from_net(b, satz(kz));
            set(&mut u, kz, b);
            set(&mut u, if ERWERBE.iter().any(|e| e.0 == *kz) { "070" } else { "000" }, b);
            u.steuer.insert(kz.to_string(), (tax, gebucht(kz)));
            u.ust += tax;
        } else {
            korrektur += gebucht(kz);
        }
    }
    for kz in FREI.iter().map(|x| x.0).chain(["021"]) {
        let b = base(kz);
        if b > 0 {
            set(&mut u, kz, b);
            set(&mut u, "000", b);
        } else if b < 0 {
            u.negativ.push(kz.into());
        }
    }
    for (key, kz, _) in SCHULD {
        let x = gebucht(key);
        if x < 0 {
            korrektur += x;
            u.negativ.push(kz.to_string());
        } else {
            set(&mut u, kz, x);
            u.ust += x;
        }
    }
    let mut berichtigung = 0;
    for (kz, _) in VORSTEUER {
        let x = v.input.get(*kz).copied().unwrap_or(0);
        if x < 0 {
            berichtigung += x;
            u.negativ.push(kz.to_string());
        } else {
            set(&mut u, kz, x);
            u.vst += x;
        }
    }
    set(&mut u, "090", korrektur);
    set(&mut u, "067", berichtigung);
    u.vst += berichtigung;
    u.zahllast = u.ust - u.vst + korrektur;
    Ok(u)
}

/// Prüfregeln des BMF für die UVA, soweit die App die Felder füllt. Liefert die Verstöße.
pub fn uva_pruefen(co: &Company, u: &Uva, to: &str) -> Vec<String> {
    let k = |kz: &str| u.kz.get(kz).copied().unwrap_or(0);
    let sum = |l: &[&str]| l.iter().map(|x| k(x)).sum::<Cents>();
    let a = k("000") + k("001") - k("021");
    let f = sum(&["011", "012", "015", "016", "017", "018", "019", "020"]);
    let mut out = vec![];
    if f > a {
        out.push("Die steuerfreien Umsätze sind höher als der Gesamtbetrag (Kennzahl 000).".to_string());
    }
    if sum(&["006", "007", "022", "029", "037", "052", "124"]) != a - f {
        out.push("Die Umsätze je Steuersatz ergeben nicht den steuerpflichtigen Gesamtbetrag.".into());
    }
    if sum(&["008", "072", "073", "088", "125"]) != k("070") - k("071") {
        out.push("Die Erwerbe je Steuersatz ergeben nicht Kennzahl 070.".into());
    }
    for (vst, ust) in [("066", "057"), ("082", "048")] {
        if k(vst) > k(ust) {
            out.push(format!("Kennzahl {vst} ist höher als Kennzahl {ust}."));
        }
    }
    if k("020") != 0 && ["", "andere"].contains(&co.vat_exempt.as_str()) {
        out.push("Zu Kennzahl 020 gehört die Ziffer der Befreiung aus § 6 Abs. 1 UStG. Trage sie in den Einstellungen unter „Firma und Steuer“ ein.".into());
    }
    if to < "2026-07-01" && (k("124") != 0 || k("125") != 0) {
        out.push("Die Kennzahlen 124 und 125 gibt es erst ab Juli 2026.".into());
    }
    out
}

pub fn uva(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Report> {
    let u = uva_werte(c, co, from, to)?;
    let k = |kz: &str| u.kz.get(kz).copied().unwrap_or(0);
    let mut out = vec![];
    let leer = || t("");
    let head = |s: &str| row("head", vec![t(s), t(""), t(""), t(""), t("")]);
    let zeile = |label: &str, kz: &str, base: Option<Cents>, tax: Option<Cents>, booked: Option<Cents>| row("row", vec![t(label), t(kz), base.map_or(leer(), Cell::M), tax.map_or(leer(), Cell::M), booked.map_or(leer(), Cell::M)]);
    out.push(head("Lieferungen und Leistungen"));
    out.push(zeile("Gesamtbetrag der Lieferungen und sonstigen Leistungen", "000", Some(k("000")), None, None));
    if k("021") != 0 {
        out.push(zeile("Abzüglich Umsätze, bei denen der Empfänger die Steuer schuldet", "021", Some(k("021")), None, None));
    }
    for (kz, label) in FREI.iter().filter(|x| k(x.0) != 0) {
        let label = if *kz == "020" && !co.vat_exempt.is_empty() && co.vat_exempt != "andere" { format!("{label} (§ 6 Abs. 1 Z {} UStG)", co.vat_exempt) } else { label.to_string() };
        out.push(zeile(&label, kz, Some(k(kz)), None, None));
    }
    let steuer = |out: &mut Vec<Row>, list: &[(&str, &str)]| {
        for (kz, label) in list.iter().filter(|x| k(x.0) != 0) {
            let (tax, booked) = u.steuer.get(*kz).copied().unwrap_or_default();
            out.push(zeile(label, kz, Some(k(kz)), Some(tax), Some(booked)));
        }
    };
    steuer(&mut out, SAETZE);
    if SCHULD.iter().any(|x| k(x.1) != 0) {
        out.push(head("Du schuldest die Steuer als Empfänger"));
        for (_, kz, label) in SCHULD.iter().filter(|x| k(x.1) != 0) {
            out.push(zeile(label, kz, None, Some(k(kz)), Some(k(kz))));
        }
    }
    if k("070") != 0 {
        out.push(head("Innergemeinschaftliche Erwerbe"));
        out.push(zeile("Gesamtbetrag der Erwerbe", "070", Some(k("070")), None, None));
        steuer(&mut out, ERWERBE);
    }
    out.push(row("sum", vec![t("Umsatzsteuer"), leer(), leer(), Cell::M(u.ust), leer()]));
    if VORSTEUER.iter().any(|x| k(x.0) != 0) || k("067") != 0 {
        out.push(head("Vorsteuer"));
        for (kz, label) in VORSTEUER.iter().filter(|x| k(x.0) != 0) {
            out.push(zeile(label, kz, None, Some(-k(kz)), Some(-k(kz))));
        }
        if k("067") != 0 {
            out.push(zeile("Berichtigung der Vorsteuer (§ 16 UStG)", "067", None, Some(-k("067")), Some(-k("067"))));
        }
    }
    if k("090") != 0 {
        out.push(zeile("Sonstige Berichtigungen", "090", None, Some(k("090")), Some(k("090"))));
    }
    out.push(row("total", vec![t(if u.zahllast >= 0 { "Vorauszahlung" } else { "Überschuss (Gutschrift)" }), t("095"), leer(), Cell::M(u.zahllast), leer()]));

    let deadline = (co.regeln().frist)(to);
    let ist = co.vat_method == "ist";
    let mut notes = vec!["Nicht mit FinanzOnline verbunden: Die App übermittelt nichts und erzeugt keine Datei dafür. Übertrage die Werte selbst oder gib sie deiner Steuerberatung.".to_string()];
    notes.push(if ist {
        "Istbesteuerung: Umsätze zählen mit dem Geldeingang. Leistungen aus dem Ausland, Erwerbe und Umsätze in der EU zählen mit dem Belegdatum.".into()
    } else {
        "Sollbesteuerung: Umsätze zählen mit dem Rechnungsdatum.".into()
    });
    if ist && !co.no_deduction() {
        notes.push("Die Vorsteuer aus Rechnungen zählt bei Istbesteuerung erst, wenn du bezahlt hast (§ 12 Abs. 1 UStG). Lag dein Umsatz im Vorjahr über 2.000.000 €, gilt das nicht. Diesen Fall rechnet die App nicht.".into());
    }
    notes.push("Beträge stehen in Euro und Cent, das Formular rundet nicht. Die Steuer ist aus der Grundlage errechnet und kann um einige Cent von den gebuchten Beträgen abweichen.".into());
    notes.push(format!("Fällig am {}, Feiertage sind berücksichtigt.", de(&deadline)));
    if !co.no_deduction() {
        notes.push("Voranmeldungszeitraum: über 100.000 € Umsatz im Vorjahr der Monat, sonst das Quartal. Bis 55.000 € Vorjahresumsatz entfällt die Abgabe, wenn du rechtzeitig zahlst. Erstelle die Berechnung trotzdem für deine Unterlagen.".into());
    }
    let owes = u.kz.keys().any(|x| ["057", "048", "070"].contains(&x.as_str())) || u.steuer.values().any(|x| x.0 != 0);
    if co.no_deduction() {
        let who = if co.small_business { "als Kleinunternehmer" } else { "mit steuerfreien Umsätzen" };
        notes.insert(0, if owes { format!("Für diesen Zeitraum ist eine UVA nötig, auch {who}: Du schuldest {} Umsatzsteuer.", co.geld(u.ust)) } else { format!("Für diesen Zeitraum gibst du {who} in der Regel keine UVA ab. Es ist keine Umsatzsteuer angefallen.") });
    }
    if !u.negativ.is_empty() {
        notes.insert(0, format!("Bei {} liegt der Betrag im Minus. Die Kennzahl bleibt auf 0, der Steuerbetrag steht in 090 und bei Vorsteuer in 067. Prüfe das Vorzeichen in FinanzOnline, es ist hier nicht amtlich belegt.", u.negativ.iter().map(|x| format!("Kennzahl {x}")).collect::<Vec<_>>().join(", ")));
    }
    for m in uva_pruefen(co, &u, to).into_iter().rev() {
        notes.insert(0, format!("Prüfregel: {m}"));
    }
    if to >= db::today().as_str() {
        notes.insert(0, "Der Zeitraum ist noch nicht zu Ende. Eine UVA gibst du erst danach ab.".into());
    }
    let drafts = int(c, "SELECT COUNT(*) FROM documents WHERE company_id=? AND status='neu' AND doc_date BETWEEN ? AND ?", params![co.id, from, to])?;
    if drafts > 0 {
        notes.insert(0, format!("{drafts} Belege aus diesem Zeitraum sind noch nicht gebucht und fehlen hier."));
    }
    let shifted = if ist || co.no_deduction() { vec![] } else { reports::shifted_services(c, co, from, to)? };
    if !shifted.is_empty() {
        notes.insert(0, format!("Bitte prüfen: Bei Sollbesteuerung entsteht die Steuer mit der Leistung, diese Vorschau rechnet mit dem Rechnungsdatum. Beides liegt hier in verschiedenen Zeiträumen: {}.", enumerate(&shifted)));
    }
    notes.push(DISCLAIMER.into());
    Ok(Report {
        id: "uva".into(), title: "Umsatzsteuervoranmeldung (Vorschau)".into(), subtitle: format!("{} bis {}", de(from), de(to)), from: from.into(), to: to.into(),
        columns: cols(co, &[("Position", false), ("Kennzahl", false), ("Grundlage in {}", true), ("Steuer in {}", true), ("Gebucht in {}", true)]), rows: out, notes,
        meta: json!({ "due": u.zahllast, "output": u.ust, "input": u.vst, "deadline": deadline, "needed": !co.no_deduction() || owes, "kz": u.kz }),
    })
}

/// Zusammenfassende Meldung (U13) nach Art. 21 UStG
pub fn zm(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Report> {
    let (out, missing, count) = reports::zm_rows(c, co, from, to)?;
    let deadline = co.regeln().frist_zm.map(|f| f(to)).unwrap_or_default();
    let mut notes = vec![
        "Nicht mit FinanzOnline verbunden: Übertrage die Werte selbst oder gib sie deiner Steuerberatung.".to_string(),
        format!("Fällig am {}, Feiertage sind berücksichtigt. Ohne solche Umsätze ist keine Meldung nötig.", de(&deadline)),
        "Meldezeitraum ist der Monat, wenn der Umsatz im Vorjahr über 100.000 € lag, sonst das Quartal.".into(),
        "L steht für Lieferungen, S für sonstige Leistungen. Dreiecksgeschäfte, Verbringungen und Konsignationslager erfasst die App nicht.".into(),
    ];
    if !missing.is_empty() {
        notes.insert(0, format!("Ohne gültige UID lässt sich nicht melden: {}. Trage sie beim Kontakt ein.", enumerate(&missing)));
    }
    Ok(Report {
        id: "zm".into(), title: "Zusammenfassende Meldung (Vorschau)".into(), subtitle: format!("{} bis {}", de(from), de(to)), from: from.into(), to: to.into(),
        columns: cols(co, &[("Kunde", false), ("Land", false), ("UID ohne Land", false), ("Art", false), ("Summe in {}", true)]), rows: out, notes,
        meta: json!({ "count": count, "deadline": deadline, "missing": missing.len() }),
    })
}

/// Zeilen der Einnahmen-Ausgaben-Rechnung mit den Kennzahlen der Beilage E1a
const E1A: &[(&str, &str)] = &[
    ("9040", "Erträge aus Waren und Leistungen"), ("9050", "Erträge mit Mitteilung nach § 109a EStG"), ("9060", "Anlagenerträge"), ("9090", "Übrige Erträge, Umsatzsteuer-Gutschriften"),
    ("9100", "Waren, Rohstoffe, Hilfsstoffe"), ("9110", "Beigestelltes Personal und Fremdleistungen"), ("9120", "Personalaufwand"), ("9130", "Abschreibungen und geringwertige Güter"), ("9150", "Instandhaltung von Gebäuden"),
    ("9160", "Reise- und Fahrtspesen, Kilometergeld, Diäten"), ("9170", "Tatsächliche Kfz-Kosten"), ("9180", "Miete, Pacht und Leasing"), ("9190", "Provisionen und Lizenzgebühren"), ("9200", "Werbung, Repräsentation, Spenden, Trinkgelder"),
    ("9210", "Buchwert verkaufter Anlagen"), ("9220", "Zinsen und ähnliche Aufwendungen"), ("9225", "Eigene Pflichtversicherung"), ("9230", "Übrige Betriebsausgaben, Umsatzsteuer-Zahlungen, Vorsteuer aus Anlagen"),
];
const EINNAHMEN: usize = 4;

/// Bruttosystem nach Zu- und Abfluss: Einnahmen und Ausgaben samt Umsatzsteuer, die Zahlung an das Finanzamt ist eine Ausgabe.
pub fn ear(c: &Connection, co: &Company, from: &str, to: &str) -> Res<Report> {
    let acc = reports::accounts(c, co)?;
    let carried = reports::carried(c, co)?;
    let mut groups: BTreeMap<&str, BTreeMap<String, Cents>> = BTreeMap::new();
    let (mut owed, mut bewirtung) = (0, 0);
    // Zuletzt gelesene Grundlage. Die Steuerzeile folgt ihr immer direkt und gehört in dieselbe Kennzahl.
    let mut last: (i64, i64, String) = Default::default();
    for f in reports::cash_lines(c, co, from, to)? {
        let l = &f.line;
        if l.role == "tax_cost" {
            // Fließt erst mit der Zahlung an das Finanzamt ab
            owed += l.debit - l.credit;
            continue;
        }
        if l.role == "base" {
            last = (f.entry_id, l.split, l.account.clone());
        }
        let kind = crate::tax::get(&l.tax).map_or(Kind::None, |x| x.kind);
        if l.role.starts_with("tax_") && matches!(kind, Kind::Both | Kind::Owed) {
            continue;
        }
        let Some(a) = acc.get(&l.account) else { continue };
        let v = l.credit - l.debit;
        let (kz, account) = if l.role.starts_with("tax_") && kind != Kind::Zoll {
            // Steht die Grundlage selbst nicht in der Rechnung, zum Beispiel bei einer Anlage, zählt die Vorsteuer für sich
            match acc.get(&last.2).filter(|b| !b.euer.is_empty() && (last.0, last.1) == (f.entry_id, l.split)) {
                Some(b) => (b.euer.as_str(), last.2.clone()),
                None => (if v > 0 && l.role == "tax_out" { "9090" } else { "9230" }, l.account.clone()),
            }
        } else if a.kind == "steuer" && carried.contains(&f.entry_id) {
            continue;
        } else if a.key == "ustva" {
            // Gutschriften des Finanzamts sind Einnahmen, Zahlungen Ausgaben. Ein Storno bleibt in der Zeile der stornierten Buchung.
            let back = int(c, "SELECT COUNT(*) FROM entries WHERE id=? AND storno_of IS NOT NULL", params![f.entry_id])? > 0;
            (if (v > 0) != back { "9090" } else { "9230" }, l.account.clone())
        } else {
            (a.euer.as_str(), l.account.clone())
        };
        let Some(i) = E1A.iter().position(|x| x.0 == kz) else { continue };
        if a.key == "bewirtung_nabz" {
            bewirtung -= v;
        }
        *groups.entry(E1A[i].0).or_default().entry(account).or_default() += if i < EINNAHMEN { v } else { -v };
    }
    let (mut out, mut sums) = (vec![], [0, 0]);
    for (i, (title, list)) in [("Betriebseinnahmen", &E1A[..EINNAHMEN]), ("Betriebsausgaben", &E1A[EINNAHMEN..])].into_iter().enumerate() {
        out.push(row("head", vec![t(title), t(""), t("")]));
        for (kz, label) in list {
            let m = groups.get(kz);
            let sum: Cents = m.map_or(0, |m| m.values().sum());
            // 9040 und 9050 sind Pflichtfelder, notfalls mit 0
            if !["9040", "9050"].contains(kz) && m.is_none_or(|m| m.values().all(|v| *v == 0)) {
                continue;
            }
            sums[i] += sum;
            out.push(row("row", vec![t(*label), t(*kz), Cell::M(sum)]));
            for (no, v) in m.into_iter().flatten().filter(|x| *x.1 != 0) {
                out.push(Row { account: no.clone(), ..row("detail", vec![t(format!("{no} {}", acc[no].name)), t(""), Cell::M(*v)]) });
            }
        }
        out.push(row("sum", vec![t(format!("Summe {title}")), t(""), Cell::M(sums[i])]));
    }
    if bewirtung != 0 {
        out.push(row("head", vec![t("Steuerliche Korrektur"), t(""), t("")]));
        out.push(row("row", vec![t("Bewirtung, nicht abziehbare Hälfte"), t("9280"), Cell::M(bewirtung)]));
    }
    let profit = sums[0] - sums[1] + bewirtung;
    out.push(row("total", vec![t(if profit >= 0 { "Gewinn" } else { "Verlust" }), t(""), Cell::M(profit)]));
    let mut notes = vec![
        "Gerechnet nach Zu- und Abfluss im Bruttosystem: Ein Beleg zählt, sobald er bezahlt ist, und zwar samt Umsatzsteuer.".to_string(),
        "Die Zuordnung der Konten zu den Kennzahlen der E1a ist ein Vorschlag. Gewinnfreibetrag, Investitionsfreibetrag, Pauschalen und Privatanteile rechnet die App nicht.".into(),
    ];
    if co.form() == "J" {
        notes.insert(0, "Eine GmbH muss bilanzieren. Diese Rechnung reicht dafür nicht, einen Jahresabschluss macht die App nicht.".into());
    }
    if owed != 0 {
        notes.push(format!("Als Empfänger von Auslandsleistungen schuldest du zu diesen Zahlungen {} Umsatzsteuer. Sie zählt erst als Ausgabe, wenn du sie an das Finanzamt zahlst.", co.geld(owed)));
    }
    if from[..4] == to[..4] {
        notes.push("Regelmäßige Zahlungen rund um den Jahreswechsel ordnet diese Vorschau nicht automatisch um.".into());
    }
    notes.push(DISCLAIMER.into());
    let kz: BTreeMap<&str, Cents> = groups.iter().map(|(k, m)| (*k, m.values().sum())).chain((bewirtung != 0).then_some(("9280", bewirtung))).collect();
    Ok(Report {
        id: "ear".into(), title: "Einnahmen-Ausgaben-Rechnung".into(), subtitle: format!("{} bis {}", de(from), de(to)), from: from.into(), to: to.into(),
        columns: cols(co, &[("Position", false), ("Kennzahl E1a", false), ("Betrag in {}", true)]), rows: out, notes, meta: json!({ "income": sums[0], "expense": sums[1], "profit": profit, "kz": kz }),
    })
}
