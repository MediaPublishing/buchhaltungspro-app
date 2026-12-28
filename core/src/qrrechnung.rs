//! Schweizer QR-Rechnung: Inhalt des Codes, Referenzen mit Prüfziffer und der Zahlteil mit Empfangsschein auf dem PDF.
//! Felder, Längen, Zeichen und Maße stehen in reference/laender/schweiz.md Abschnitt 8 (SIX, Implementation Guidelines und Style Guide, Version 0200).
//! Gelesen und geschrieben wird nur der Adresstyp „S“. Eine Rechnung in Euro liest die App, schreibt aber keine.
use crate::{
    db::{self, row, Company, Res},
    extract::{iban_ok, Context, Extracted, Field, TaxPart},
    girocode,
    money::{self, Cents},
    pdf::{self, width, Font, Pdf, Rgb},
    sepa,
};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Adresse {
    pub name: String,
    pub strasse: String,
    pub nr: String,
    pub plz: String,
    pub ort: String,
    pub land: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct QrRechnung {
    pub iban: String,
    pub empfaenger: Adresse,
    /// Ohne Betrag trägt ihn der Zahler ein
    pub betrag: Option<Cents>,
    pub waehrung: String,
    pub zahler: Option<Adresse>,
    /// QR-Referenz oder Creditor Reference, leer ohne Referenz. Welche es ist, ergibt sich aus der IBAN.
    pub referenz: String,
    pub mitteilung: String,
    /// Rechnungsinformationen und Alternative Verfahren. Die App schreibt keine, liest sie aber mit.
    pub info: String,
    pub verfahren: Vec<String>,
}

/// Der höchste Betrag, den der Code fasst: 999 999 999.99
const HOECHSTENS: Cents = 99_999_999_999;
const LEER: &str = "NICHT ZUR ZAHLUNG VERWENDEN";

fn knapp(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase()
}
fn schweizer_iban(iban: &str) -> bool {
    (iban.starts_with("CH") || iban.starts_with("LI")) && iban_ok(iban)
}

/// QR-IBAN: Die Stellen 5 bis 9 liegen zwischen 30000 und 31999. Zu ihr gehört immer eine QR-Referenz, zu jeder anderen nie.
pub fn ist_qr_iban(iban: &str) -> bool {
    let i = knapp(iban);
    schweizer_iban(&i) && i.get(4..9).and_then(|x| x.parse::<u32>().ok()).is_some_and(|n| (30_000..32_000).contains(&n))
}

/// Prüfziffer Modulo 10, rekursiv
fn mod10(ziffern: &str) -> Option<u32> {
    const T: [u32; 10] = [0, 9, 4, 6, 8, 2, 7, 1, 3, 5];
    let c = ziffern.chars().try_fold(0, |c, z| Some(T[((c + z.to_digit(10)?) % 10) as usize]))?;
    Some((10 - c) % 10)
}
/// QR-Referenz aus den Ziffern einer Rechnungsnummer: links mit Nullen auf 26 Stellen, dazu die Prüfziffer
pub fn qrr(nummer: &str) -> Option<String> {
    let z: String = nummer.chars().filter(char::is_ascii_digit).collect();
    let z = z.trim_start_matches('0');
    if z.is_empty() || z.len() > 26 {
        return None;
    }
    let z = format!("{z:0>26}");
    Some(format!("{z}{}", mod10(&z)?))
}
pub fn qrr_ok(r: &str) -> bool {
    r.len() == 27 && r.bytes().all(|b| b.is_ascii_digit()) && r.bytes().any(|b| b != b'0') && mod10(&r[..26]) == r[26..].parse().ok()
}

fn mod97(s: &str) -> Option<u32> {
    s.chars().try_fold(0, |r, c| {
        let v = c.to_digit(36)?;
        Some(if v > 9 { (r * 100 + v) % 97 } else { (r * 10 + v) % 97 })
    })
}
/// Creditor Reference nach ISO 11649 aus einer Rechnungsnummer
pub fn scor(nummer: &str) -> Option<String> {
    let t: String = nummer.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_uppercase();
    if t.is_empty() || t.len() > 21 {
        return None;
    }
    Some(format!("RF{:02}{t}", 98 - mod97(&format!("{t}RF00"))?))
}
pub fn scor_ok(r: &str) -> bool {
    r.is_ascii() && (5..=25).contains(&r.len()) && r.starts_with("RF") && r[2..4].bytes().all(|b| b.is_ascii_digit()) && r.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) && mod97(&format!("{}{}", &r[4..], &r[..4])) == Some(1)
}
/// Eine der beiden Arten mit gültiger Prüfziffer. Leerzeichen zählen nicht.
pub fn referenz_ok(r: &str) -> bool {
    let r = knapp(r);
    qrr_ok(&r) || scor_ok(&r)
}

/// Passt die Referenz zur Art der IBAN? Liefert, was falsch ist.
pub fn kombination(iban: &str, referenz: &str) -> Result<(), String> {
    match (ist_qr_iban(iban), referenz) {
        (true, r) if qrr_ok(r) => Ok(()),
        (true, "") => Err("Zu einer QR-IBAN gehört immer eine QR-Referenz mit 27 Ziffern.".into()),
        (true, r) => Err(format!("Zu einer QR-IBAN gehört eine QR-Referenz mit 27 Ziffern und richtiger Prüfziffer. „{r}“ passt nicht.")),
        (false, "") => Ok(()),
        (false, r) if scor_ok(r) => Ok(()),
        (false, r) if qrr_ok(r) => Err("Eine QR-Referenz geht nur mit einer QR-IBAN. Diese IBAN ist keine.".into()),
        (false, r) => Err(format!("Die Referenz „{r}“ stimmt nicht, die Prüfziffer passt nicht.")),
    }
}

/// Zeichen, die Code und PDF gleich darstellen. Aus „Petrović“ wird „Petrovic“, im Code wie auf dem Papier.
/// `None`, wenn Buchstaben anderer Schriften verloren gingen.
fn zeichen(s: &str) -> Option<String> {
    let mut o = String::new();
    for c in s.nfc() {
        match c {
            '„' | '“' | '”' => o.push('"'),
            '‚' | '‘' | '’' => o.push('\''),
            '–' | '—' => o.push('-'),
            ' '..='~' | '\u{a1}'..='\u{ac}' | '\u{ae}'..='\u{ff}' | '€' => o.push(c),
            c if c.is_whitespace() => o.push(' '),
            c => match sepa::latin(&c.to_string(), false) {
                (_, true) => return None,
                (t, false) => o.push_str(if t.is_empty() { " " } else { &t }),
            },
        }
    }
    Some(o.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// „Musterstrasse 12a“ in Straße und Hausnummer. Ohne erkennbare Nummer bleibt alles in der Straße, das ist erlaubt.
fn hausnummer(s: &str) -> (String, String) {
    let s = s.trim();
    match s.rsplit_once(' ') {
        Some((a, b)) if b.starts_with(|c: char| c.is_ascii_digit()) && b.chars().count() <= 16 && a.chars().any(char::is_alphabetic) => (a.trim().into(), b.into()),
        // „Hauptstrasse 12 a“
        Some((a, b)) if b.len() == 1 && b.starts_with(|c: char| c.is_ascii_alphabetic()) => match a.rsplit_once(' ') {
            Some((c, d)) if !d.is_empty() && d.bytes().all(|x| x.is_ascii_digit()) => (c.trim().into(), format!("{d} {b}")),
            _ => (s.into(), String::new()),
        },
        _ => (s.into(), String::new()),
    }
}

impl Adresse {
    /// Aus einer Zeile mit `street`, `zip`, `city` und `country`
    pub fn aus(v: &Value, name: String) -> Adresse {
        let s = |k: &str| v[k].as_str().unwrap_or("").trim().to_string();
        let (strasse, nr) = hausnummer(&s("street"));
        Adresse { name, strasse, nr, plz: s("zip"), ort: s("city"), land: s("country").to_uppercase() }
    }
    /// Prüft Zeichen und Längen und liefert, was nicht passt. Gekürzt wird nie.
    fn ordnen(&mut self, wessen: &str) -> Vec<String> {
        let mut p = vec![];
        for (feld, was, max) in [(&mut self.name, "Der Name", 70), (&mut self.strasse, "Die Strasse", 70), (&mut self.nr, "Die Hausnummer", 16), (&mut self.plz, "Die Postleitzahl", 16), (&mut self.ort, "Der Ort", 35)] {
            match zeichen(feld) {
                None => p.push(format!("{was} {wessen} enthält Buchstaben, die in der QR-Rechnung nicht erlaubt sind. Schreibe ihn lateinisch.")),
                Some(t) => {
                    let n = t.chars().count();
                    if n > max {
                        p.push(format!("{was} {wessen} ist mit {n} Zeichen zu lang für die QR-Rechnung, erlaubt sind {max}."));
                    }
                    *feld = t;
                }
            }
        }
        p
    }
    fn vollstaendig(&self) -> bool {
        !self.name.is_empty() && !self.plz.is_empty() && !self.ort.is_empty() && self.land.len() == 2 && self.land.bytes().all(|b| b.is_ascii_uppercase())
    }
    fn zeilen(&self) -> [&str; 7] {
        ["S", &self.name, &self.strasse, &self.nr, &self.plz, &self.ort, &self.land]
    }
    /// So steht die Adresse auf dem Papier
    fn druck(&self) -> Vec<String> {
        let ort = format!("{} {}", self.plz, self.ort);
        [self.name.clone(), format!("{} {}", self.strasse, self.nr).trim().to_string(), if self.land == "CH" || self.land == "LI" { ort } else { format!("{}-{ort}", self.land) }].into_iter().filter(|x| !x.is_empty()).collect()
    }
}

/// Zeilen eines Belegs aus dem Code: Name, Strasse, PLZ und Ort des Empfängers
fn zeilenteil(z: &[&str]) -> Adresse {
    let t = |i: usize| z.get(i).map(|s| s.trim().to_string()).unwrap_or_default();
    Adresse { name: t(1), strasse: t(2), nr: t(3), plz: t(4), ort: t(5), land: t(6) }
}

impl QrRechnung {
    /// Was einem gültigen Zahlteil fehlt. Bringt dabei die Zeichen in die erlaubte Form.
    pub fn pruefen(&mut self) -> Vec<String> {
        self.iban = knapp(&self.iban);
        self.referenz = knapp(&self.referenz);
        let mut p = vec![];
        if self.iban.is_empty() {
            p.push("In den Firmendaten fehlt deine IBAN.".to_string());
        } else if !schweizer_iban(&self.iban) {
            p.push("Die IBAN in den Firmendaten gehört zu keinem Konto in der Schweiz oder in Liechtenstein.".into());
        } else if let Err(m) = kombination(&self.iban, &self.referenz) {
            p.push(m);
        }
        p.extend(self.empfaenger.ordnen("deiner Firma"));
        if !self.empfaenger.vollstaendig() {
            p.push("In den Firmendaten fehlen Postleitzahl, Ort oder Land deiner Anschrift.".into());
        }
        if let Some(z) = &mut self.zahler {
            let wer = format!("des Kunden „{}“", z.name);
            p.extend(z.ordnen(&wer));
        }
        // Eine unvollständige Adresse des Zahlers bleibt ganz weg, dafür druckt der Zahlteil ein Feld zum Ausfüllen
        self.zahler = self.zahler.take().filter(Adresse::vollstaendig);
        if self.betrag.is_some_and(|b| !(0..=HOECHSTENS).contains(&b)) {
            p.push("Der Betrag passt nicht in eine QR-Rechnung. Erlaubt sind CHF 0.01 bis CHF 999’999’999.99.".into());
        }
        if self.betrag == Some(0) {
            self.mitteilung = LEER.into();
        }
        match zeichen(&self.mitteilung) {
            Some(t) => {
                let n = t.chars().count() + self.info.chars().count();
                if n > 140 {
                    p.push(format!("Die Mitteilung ist mit {n} Zeichen zu lang für die QR-Rechnung, erlaubt sind 140."));
                }
                self.mitteilung = t;
            }
            None => p.push("Die Mitteilung enthält Buchstaben, die in der QR-Rechnung nicht erlaubt sind.".into()),
        }
        if p.is_empty() && self.inhalt().chars().count() > 997 {
            p.push("Die Angaben sind zusammen zu lang für den Code.".into());
        }
        p
    }

    fn referenzart(&self) -> &'static str {
        if self.referenz.is_empty() { "NON" } else if self.referenz.starts_with("RF") { "SCOR" } else { "QRR" }
    }

    /// Der Text im Code, Zeile für Zeile nach Abschnitt 8.2
    pub fn inhalt(&self) -> String {
        let mut z: Vec<String> = ["SPC", "0200", "1", &self.iban].map(String::from).to_vec();
        z.extend(self.empfaenger.zeilen().map(String::from));
        // Endgültiger Empfänger: immer sieben leere Zeilen
        z.extend(std::iter::repeat_n(String::new(), 7));
        z.push(self.betrag.map(|b| format!("{}.{:02}", b / 100, b % 100)).unwrap_or_default());
        z.push(self.waehrung.clone());
        match &self.zahler {
            Some(a) => z.extend(a.zeilen().map(String::from)),
            None => z.extend(std::iter::repeat_n(String::new(), 7)),
        }
        z.extend([self.referenzart().into(), self.referenz.clone(), self.mitteilung.clone(), "EPD".into()]);
        if !self.info.is_empty() || !self.verfahren.is_empty() {
            z.push(self.info.clone());
            z.extend(self.verfahren.iter().cloned());
        }
        z.join("\n")
    }

    /// Ist das überhaupt der Inhalt einer QR-Rechnung?
    pub fn erkannt(text: &str) -> bool {
        text.starts_with("SPC\n") || text.starts_with("SPC\r\n")
    }

    /// Liest den Code einer fremden QR-Rechnung. Was nicht den Vorgaben entspricht, wird abgelehnt statt geraten.
    pub fn lesen(text: &str) -> Res<QrRechnung> {
        let z: Vec<&str> = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
        let g = |i: usize| z.get(i).map(|s| s.trim()).unwrap_or("");
        let nein = |m: &str| Err(format!("Der QR-Code der Rechnung ist nicht verwendbar: {m} Vergleiche alle Angaben mit dem Beleg."));
        if g(0) != "SPC" || !g(1).starts_with("02") || g(2) != "1" || z.len() < 31 || g(30) != "EPD" {
            return nein("Der Aufbau stimmt nicht.");
        }
        if g(4) != "S" || !matches!(g(20), "S" | "") {
            return nein("Er nutzt eine Adressform, die seit November 2025 nicht mehr gilt.");
        }
        let iban = knapp(g(3));
        if !schweizer_iban(&iban) {
            return nein("Die IBAN stimmt nicht.");
        }
        let referenz = knapp(g(28));
        let art_ok = match g(27) { "QRR" => qrr_ok(&referenz), "SCOR" => scor_ok(&referenz), "NON" => referenz.is_empty(), _ => false };
        if !art_ok || kombination(&iban, &referenz).is_err() {
            return nein("Referenz und IBAN passen nicht zusammen.");
        }
        let betrag = match g(18) {
            "" => None,
            b => match b.split_once('.').filter(|(w, f)| !w.is_empty() && w.len() <= 9 && f.len() == 2 && w.bytes().chain(f.bytes()).all(|x| x.is_ascii_digit())) {
                Some((w, f)) => Some(w.parse::<i64>().unwrap_or(0) * 100 + f.parse::<i64>().unwrap_or(0)),
                None => return nein("Der Betrag ist nicht lesbar."),
            },
        };
        if !matches!(g(19), "CHF" | "EUR") {
            return nein("Die Währung ist unbekannt.");
        }
        let empfaenger = zeilenteil(&z[4..11]);
        if empfaenger.name.is_empty() {
            return nein("Der Empfänger fehlt.");
        }
        Ok(QrRechnung {
            iban, empfaenger, betrag, waehrung: g(19).into(), zahler: (g(20) == "S").then(|| zeilenteil(&z[20..27])), referenz, mitteilung: g(29).into(), info: g(31).into(),
            verfahren: z.iter().skip(32).take(2).filter(|s| !s.is_empty()).map(|s| s.to_string()).collect(),
        })
    }

    /// Trägt die Daten aus dem Code in die gelesenen Felder ein. Liefert Widersprüche zum Text, die ein Mensch ansehen soll.
    pub fn uebernehmen(&self, ctx: &Context, x: &mut Extracted) -> Vec<String> {
        const HINT: &str = "Aus dem QR-Code der Rechnung";
        let mut p = vec![];
        let own = ctx.own_ibans.iter().any(|i| knapp(i) == self.iban);
        x.outgoing = own;
        let other = if own { self.zahler.as_ref().map(|z| z.name.clone()).unwrap_or_default() } else { self.empfaenger.name.clone() };
        let gleich = |a: &str, b: &str| !b.is_empty() && db::norm(a) == db::norm(b);
        let known = ctx.contacts.iter().find(|k| !own && knapp(&k.iban) == self.iban)
            .or_else(|| ctx.contacts.iter().find(|k| gleich(&k.name, &other)))
            .or_else(|| ctx.aliases.get(&db::norm(&other)).and_then(|id| ctx.contacts.iter().find(|k| k.id == *id)));
        let mut put = |k: &str, v: String, hint: &str| {
            if !v.is_empty() {
                let bbox = x.fields.get(k).filter(|f| f.value == v).and_then(|f| f.bbox.clone());
                x.fields.insert(k.into(), Field { value: v, confidence: 99, hint: hint.into(), bbox });
            }
        };
        if !other.is_empty() {
            put("partner", known.map_or(other.clone(), |k| k.name.clone()), if known.is_some() { "Bekannter Kontakt aus dem QR-Code der Rechnung" } else { HINT });
            x.contact_id = known.map(|k| k.id);
            x.raw_partner = other;
        }
        if !own {
            put("iban", self.iban.clone(), HINT);
        }
        let s = swico(&self.info);
        let tag = |k: &str| s.get(k).filter(|v| v.len() == 6 && v.bytes().all(|b| b.is_ascii_digit())).map(|v| format!("20{}-{}-{}", &v[..2], &v[2..4], &v[4..])).filter(|d| db::valid_date(d)).unwrap_or_default();
        put("number", s.get("10").cloned().unwrap_or_default(), HINT);
        put("doc_date", tag("11"), HINT);
        put("service_date", tag("31"), HINT);
        if x.herkunft.is_empty() || x.herkunft == "?" {
            // Liechtenstein gehört zum Schweizer Mehrwertsteuergebiet
            x.herkunft = if self.empfaenger.land == "LI" { "CH".into() } else { self.empfaenger.land.clone() };
        }
        let Some(b) = self.betrag else { return p };
        let land = ctx.land;
        if self.waehrung != land.regeln().waehrung {
            x.fields.remove("gross");
            (x.waehrung, x.original) = (self.waehrung.clone(), b);
            return p;
        }
        let shown = x.fields.get("gross").filter(|f| f.confidence >= 94).and_then(|f| f.value.parse::<Cents>().ok());
        if let Some(g) = shown.filter(|g| g.abs() != b) {
            p.push(format!("Im Beleg steht {}, im QR-Code {}. Es gilt der Betrag aus dem Code, frag im Zweifel beim Lieferanten nach.", land.geld(g), land.geld(b)));
        }
        (x.waehrung, x.original) = (String::new(), 0);
        x.fields.insert("gross".into(), Field { value: b.to_string(), confidence: 99, hint: HINT.into(), bbox: x.fields.get("gross").filter(|f| f.value == b.to_string()).and_then(|f| f.bbox.clone()) });
        if x.taxes.iter().map(|t| t.gross).sum::<Cents>() != b {
            let rate = x.taxes.first().map(|t| t.rate).unwrap_or_default();
            x.taxes = vec![TaxPart { rate, gross: b, tax: money::tax_from_gross(b, rate) }];
            x.fields.insert("tax_amount".into(), Field { value: x.taxes[0].tax.to_string(), confidence: 60, hint: "Aus Betrag und Steuersatz gerechnet".into(), bbox: None });
        }
        p
    }

    /// „21 00000 00003 13947 14300 09017“ oder „RF18 5390 0754 7034“
    pub fn referenz_druck(&self) -> String {
        if self.referenzart() == "QRR" { format!("{} {}", &self.referenz[..2], gruppen(&self.referenz[2..], 5)) } else { gruppen(&self.referenz, 4) }
    }
}

/// Die QR-Rechnung unter allen Codes eines Belegs. Mehrere verschiedene sind nicht eindeutig.
pub fn finden(codes: &[String]) -> Option<Result<QrRechnung, String>> {
    let mut l: Vec<&String> = codes.iter().filter(|c| QrRechnung::erkannt(c)).collect();
    l.sort();
    l.dedup();
    match l.len() {
        0 => None,
        1 => Some(QrRechnung::lesen(l[0])),
        n => Some(Err(format!("Der Beleg enthält {n} verschiedene QR-Rechnungen. Vergleiche alle Angaben mit dem Beleg und lege für jede einen eigenen Beleg an."))),
    }
}

/// Rechnungsinformationen nach Swico S1: „//S1/10/4711/11/260301“ als Kennung und Wert. Ein Backslash schützt das folgende Zeichen.
fn swico(info: &str) -> BTreeMap<String, String> {
    let Some(rest) = info.strip_prefix("//S1/") else { return BTreeMap::new() };
    let mut parts = vec![String::new()];
    let mut it = rest.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => parts.last_mut().unwrap().extend(it.next()),
            '/' => parts.push(String::new()),
            c => parts.last_mut().unwrap().push(c),
        }
    }
    parts.chunks(2).filter(|p| p.len() == 2).map(|p| (p[0].clone(), p[1].trim().to_string())).collect()
}

fn gruppen(s: &str, n: usize) -> String {
    s.chars().collect::<Vec<_>>().chunks(n).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(" ")
}

/// Zahlungsreferenz einer eigenen Rechnung, passend zur IBAN der Firma: QR-Referenz zur QR-IBAN, sonst Creditor Reference
pub fn eigene_referenz(iban: &str, nummer: &str) -> String {
    if ist_qr_iban(iban) { qrr(nummer) } else { scor(nummer) }.unwrap_or_default()
}

/// Zahlteil zu einer eigenen Rechnung oder das, was dafür noch fehlt
pub fn eigene(c: &Connection, co: &Company, kontakt: Option<i64>, betrag: Cents, nummer: &str) -> Res<Result<QrRechnung, Vec<String>>> {
    let k = row(c, "SELECT * FROM companies WHERE id=?", params![co.id])?.unwrap_or_default();
    let kunde = match kontakt { Some(i) => row(c, "SELECT * FROM contacts WHERE id=? AND company_id=?", params![i, co.id])?, None => None };
    let mut q = QrRechnung {
        iban: co.iban.clone(),
        empfaenger: Adresse::aus(&k, crate::invoices::legal_name(co, &co.legal_form)),
        betrag: Some(betrag),
        waehrung: co.regeln().waehrung.into(),
        zahler: kunde.map(|v| Adresse::aus(&v, v["name"].as_str().unwrap_or("").trim().into())),
        // Ein Entwurf hat noch keine Nummer. Geprüft wird dann mit einer beliebigen.
        referenz: eigene_referenz(&co.iban, if nummer.is_empty() { "1" } else { nummer }),
        mitteilung: format!("Rechnung {nummer}").trim().into(),
        ..Default::default()
    };
    let p = q.pruefen();
    Ok(if p.is_empty() { Ok(q) } else { Err(p) })
}

/// Millimeter in Punkt
const MM: f64 = 72.0 / 25.4;
/// Höhe des Zahlteils auf der Seite
pub const HOEHE: f64 = 105.0 * MM;
const SCHWARZ: Rgb = (0.0, 0.0, 0.0);
const WEISS: Rgb = (1.0, 1.0, 1.0);

/// Überschrift und Zeilen. Ohne Zeilen folgt ein leeres Feld zum Ausfüllen.
type Block = (&'static str, Vec<String>);

/// Umbruch, der auch ein Wort ohne Leerzeichen teilt. Sonst liefe es in den Code hinein und machte ihn unlesbar.
fn umbruch(s: &str, breite: f64, groesse: f64) -> Vec<String> {
    let passt = |t: &str| width(t, groesse, Font::Sans) <= breite;
    let (mut out, mut zeile) = (vec![], String::new());
    for wort in s.split(' ') {
        let zusammen = if zeile.is_empty() { wort.to_string() } else { format!("{zeile} {wort}") };
        if passt(&zusammen) {
            zeile = zusammen;
        } else if passt(wort) {
            out.push(std::mem::replace(&mut zeile, wort.into()));
        } else {
            zeile.clear();
            for c in zusammen.chars() {
                if !zeile.is_empty() && !passt(&format!("{zeile}{c}")) {
                    out.push(std::mem::take(&mut zeile));
                }
                zeile.push(c);
            }
        }
    }
    out.push(zeile);
    out
}

/// Größen: Überschrift, Wert, Zeilenabstand
fn hoehe(b: &[Block], g: (f64, f64, f64), breite: f64, feld: f64) -> f64 {
    b.iter().map(|(_, z)| g.2 + if z.is_empty() { feld } else { z.iter().map(|l| umbruch(l, breite, g.1).len() as f64 * g.2).sum() }).sum::<f64>() + (b.len().saturating_sub(1)) as f64 * g.2 * 0.8
}

fn schreiben(p: &mut Pdf, x: f64, oben: f64, groesse: f64, f: Font, s: &str) {
    p.text(x, oben + groesse * 0.78, groesse, f, SCHWARZ, s);
}

/// Vier Eckmarken um ein leeres Feld, Schenkel 3 mm
fn ecken(p: &mut Pdf, x: f64, y: f64, b: f64, h: f64) {
    let s = 3.0 * MM;
    for (ex, ey, dx, dy) in [(x, y, s, s), (x + b, y, -s, s), (x, y + h, s, -s), (x + b, y + h, -s, -s)] {
        p.line(ex, ey, ex + dx, ey, 0.75, SCHWARZ);
        p.line(ex, ey, ex, ey + dy, 0.75, SCHWARZ);
    }
}

fn spalte(p: &mut Pdf, b: &[Block], x: f64, oben: f64, breite: f64, max: f64, groessen: &[(f64, f64, f64)], feld: (f64, f64)) {
    // Sehr lange Namen brauchen eine kleinere Schrift. Weggelassen wird nichts.
    let g = groessen.iter().copied().find(|g| hoehe(b, *g, breite, feld.1) <= max).unwrap_or(groessen[groessen.len() - 1]);
    let mut y = oben;
    for (titel, zeilen) in b {
        schreiben(p, x, y, g.0, Font::Bold, titel);
        y += g.2;
        if zeilen.is_empty() {
            ecken(p, x, y, feld.0, feld.1);
            y += feld.1;
        }
        for l in zeilen.iter().flat_map(|l| umbruch(l, breite, g.1)) {
            schreiben(p, x, y, g.1, Font::Sans, &l);
            y += g.2;
        }
        y += g.2 * 0.8;
    }
}

/// Zeichnet Empfangsschein und Zahlteil an den unteren Rand der letzten Seite
pub fn zeichnen(p: &mut Pdf, q: &QrRechnung) {
    let null = pdf::H - HOEHE;
    let x = |mm: f64| mm * MM;
    let y = |mm: f64| null + mm * MM;
    p.line(0.0, null, pdf::W, null, 0.5, SCHWARZ);
    p.line(x(62.0), null, x(62.0), pdf::H, 0.5, SCHWARZ);
    let hinweis = "Vor der Einzahlung abzutrennen";
    p.text((pdf::W - width(hinweis, 7.0, Font::Sans)) / 2.0, null - 4.0, 7.0, Font::Sans, SCHWARZ, hinweis);

    let zahler: Block = match &q.zahler { Some(a) => ("Zahlbar durch", a.druck()), None => ("Zahlbar durch (Name/Adresse)", vec![]) };
    let mut bloecke: Vec<Block> = vec![("Konto / Zahlbar an", [vec![gruppen(&q.iban, 4)], q.empfaenger.druck()].concat())];
    if !q.referenz.is_empty() {
        bloecke.push(("Referenz", vec![q.referenz_druck()]));
    }
    let schein: Vec<Block> = bloecke.iter().cloned().chain([zahler.clone()]).collect();
    let zusatz: Vec<String> = [&q.mitteilung, &q.info].into_iter().filter(|s| !s.is_empty()).cloned().collect();
    if !zusatz.is_empty() {
        bloecke.push(("Zusätzliche Informationen", zusatz));
    }
    bloecke.push(zahler);
    let betrag = q.betrag.map(|b| money::schreiben(b, ' ', '.'));

    // Empfangsschein: 62 mm breit
    schreiben(p, x(5.0), y(5.0), 11.0, Font::Bold, "Empfangsschein");
    spalte(p, &schein, x(5.0), y(12.0), x(52.0), x(56.0), &[(6.0, 8.0, 9.0), (6.0, 7.0, 7.8), (6.0, 6.0, 6.8), (6.0, 6.0, 6.2)], (x(52.0), x(20.0)));
    schreiben(p, x(5.0), y(68.0), 6.0, Font::Bold, "Währung");
    schreiben(p, x(17.0), y(68.0), 6.0, Font::Bold, "Betrag");
    schreiben(p, x(5.0), y(71.2), 8.0, Font::Sans, &q.waehrung);
    match &betrag {
        Some(b) => schreiben(p, x(17.0), y(71.2), 8.0, Font::Sans, b),
        None => ecken(p, x(27.0), y(68.5), x(30.0), x(10.0)),
    }
    let stelle = "Annahmestelle";
    schreiben(p, x(57.0) - width(stelle, 6.0, Font::Bold), y(82.0), 6.0, Font::Bold, stelle);

    // Zahlteil: 148 mm breit
    schreiben(p, x(67.0), y(5.0), 11.0, Font::Bold, "Zahlteil");
    if let Some(m) = girocode::matrix_bis(&q.inhalt(), 25) {
        let (kante, n) = (x(46.0), m.len());
        let dot = kante / n as f64;
        for (j, zeile) in m.iter().enumerate() {
            // Nebeneinander liegende Felder als ein Rechteck, dann bleiben beim Drucken keine Haarlinien
            let mut i = 0;
            while i < n {
                let ende = (i..n).find(|k| !zeile[*k]).unwrap_or(n);
                if ende > i {
                    p.rect(x(67.0) + i as f64 * dot, y(17.0) + j as f64 * dot, (ende - i) as f64 * dot, dot + 0.02, SCHWARZ);
                }
                i = ende.max(i) + 1;
            }
        }
        // Schweizerkreuz, 7 × 7 mm samt weißem Rand, genau in der Mitte
        let (mx, my) = (x(90.0), y(40.0));
        let mut quadrat = |b: f64, h: f64, c: Rgb| p.rect(mx - x(b) / 2.0, my - x(h) / 2.0, x(b), x(h), c);
        quadrat(7.0, 7.0, WEISS);
        quadrat(6.47, 6.47, SCHWARZ);
        quadrat(1.17, 3.89, WEISS);
        quadrat(3.89, 1.17, WEISS);
    }
    schreiben(p, x(67.0), y(68.0), 8.0, Font::Bold, "Währung");
    schreiben(p, x(81.0), y(68.0), 8.0, Font::Bold, "Betrag");
    schreiben(p, x(67.0), y(72.0), 10.0, Font::Sans, &q.waehrung);
    match &betrag {
        Some(b) => schreiben(p, x(81.0), y(72.0), 10.0, Font::Sans, b),
        None => ecken(p, x(77.5), y(72.0), x(40.0), x(15.0)),
    }
    for (i, v) in q.verfahren.iter().take(2).enumerate() {
        schreiben(p, x(67.0), y(90.0 + i as f64 * 3.5), 7.0, Font::Sans, v);
    }
    spalte(p, &bloecke, x(118.0), y(5.0), x(87.0), x(85.0), &[(8.0, 10.0, 11.0), (7.0, 9.0, 10.0), (6.0, 8.0, 9.0), (6.0, 7.0, 7.8)], (x(65.0), x(25.0)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Beispiel 2 der SIX-Richtlinie, siehe schweiz.md Abschnitt 8.5
    pub const MUSTER: &str = "SPC\n0200\n1\nCH4431999123000889012\nS\nMax Muster & Söhne\nMusterstrasse\n123\n8000\nSeldwyla\nCH\n\n\n\n\n\n\n\n1949.75\nCHF\nS\nSimon Muster\nMusterstrasse\n1\n8000\nSeldwyla\nCH\nQRR\n210000000003139471430009017\nAuftrag vom 15.10.2020\nEPD\n//S1/10/1234/11/201021/30/102673386/32/7.7/40/0:30\neBill/B/simon.muster@example.com";

    fn adresse(name: &str, strasse: &str, nr: &str) -> Adresse {
        Adresse { name: name.into(), strasse: strasse.into(), nr: nr.into(), plz: "8000".into(), ort: "Seldwyla".into(), land: "CH".into() }
    }
    fn muster() -> QrRechnung {
        QrRechnung {
            iban: "CH44 3199 9123 0008 8901 2".into(), empfaenger: adresse("Max Muster & Söhne", "Musterstrasse", "123"), betrag: Some(194_975), waehrung: "CHF".into(), zahler: Some(adresse("Simon Muster", "Musterstrasse", "1")),
            referenz: "21 00000 00003 13947 14300 09017".into(), mitteilung: "Auftrag vom 15.10.2020".into(), info: "//S1/10/1234/11/201021/30/102673386/32/7.7/40/0:30".into(), verfahren: vec!["eBill/B/simon.muster@example.com".into()],
        }
    }

    #[test]
    fn inhalt_wie_im_amtlichen_muster() {
        let mut q = muster();
        assert_eq!(q.pruefen(), Vec::<String>::new());
        let ist = q.inhalt();
        for (n, (a, b)) in ist.split('\n').zip(MUSTER.split('\n')).enumerate() {
            assert_eq!(a, b, "Zeile {}", n + 1);
        }
        assert_eq!(ist, MUSTER);
        assert_eq!(QrRechnung::lesen(MUSTER).unwrap(), q);
        assert_eq!(QrRechnung::lesen(&MUSTER.replace('\n', "\r\n")).unwrap(), q);
        assert_eq!(q.referenz_druck(), "21 00000 00003 13947 14300 09017");
    }

    #[test]
    fn referenzen_mit_pruefziffer() {
        for r in ["210000000003139471430009017", "000008207791225857421286694"] {
            assert!(qrr_ok(r), "{r}");
            assert_eq!(qrr(&r[..26]).as_deref(), Some(r));
        }
        for r in ["210000000003139471430009018", "000000000000000000000000000", "21000000000313947143000901", "21000000000313947143000901X", ""] {
            assert!(!qrr_ok(r), "{r}");
        }
        assert!(scor_ok("RF18539007547034") && referenz_ok("RF18 5390 0754 7034"));
        assert_eq!(scor("539007547034").as_deref(), Some("RF18539007547034"));
        // Das Beispiel 4 der SIX besteht die Prüfung nicht: Mit 72 bleibt der Rest 49 statt 1, also fehlen 48 und richtig ist 72 − 48 = 24.
        // In der Recherche steht dafür 07, das ist ein Rechenfehler: 07 ergibt den Rest 49 − 65 + 97 = 81.
        assert!(!scor_ok("RF720191230100405JSH0438") && !scor_ok("RF070191230100405JSH0438"));
        assert_eq!(scor("0191230100405JSH0438").as_deref(), Some("RF240191230100405JSH0438"));
        assert!(!scor_ok("RF19539007547034") && !scor_ok("RF18") && !scor_ok("rf18539007547034") && scor(&"A".repeat(22)).is_none() && scor("–").is_none());
        // Eigene Nummern: nur Ziffern für die QR-Referenz, Buchstaben und Ziffern für die Creditor Reference
        // Prüfziffer 5, gerechnet mit dem Verfahren aus schweiz.md Abschnitt 8.3
        assert_eq!(qrr("RE-2027-0012").as_deref(), Some("000000000000000000202700125"));
        assert!(scor("RE-2027-0012").is_some_and(|r| r.ends_with("RE20270012") && scor_ok(&r)));
        assert!(qrr("RE").is_none() && qrr(&"9".repeat(27)).is_none());
    }

    #[test]
    fn iban_und_referenz_muessen_zusammenpassen() {
        for (i, qr) in [("CH4431999123000889012", true), ("CH6431961000004421557", true), ("CH5204835012345671000", false), ("CH5800791123000889012", false), ("DE89370400440532013000", false)] {
            assert_eq!(ist_qr_iban(i), qr, "{i}");
        }
        let (qr, normal) = ("CH4431999123000889012", "CH5800791123000889012");
        let (qrr, scor) = ("210000000003139471430009017", "RF18539007547034");
        assert!(kombination(qr, qrr).is_ok() && kombination(normal, scor).is_ok() && kombination(normal, "").is_ok());
        for (i, r) in [(qr, scor), (qr, ""), (normal, qrr), (normal, "RF19539007547034"), (qr, "210000000003139471430009018")] {
            assert!(kombination(i, r).is_err(), "{i} {r}");
            let mut q = QrRechnung { iban: i.into(), referenz: r.into(), ..muster() };
            assert!(!q.pruefen().is_empty(), "{i} {r}");
        }
        assert!(eigene_referenz(qr, "RE-1").starts_with("0000") && eigene_referenz(normal, "RE-1").starts_with("RF"));
    }

    #[test]
    fn nichts_wird_still_gekuerzt() {
        let mut q = QrRechnung { empfaenger: adresse(&"Ä".repeat(70), &"b".repeat(70), &"1".repeat(16)), ..muster() };
        assert_eq!(q.pruefen(), Vec::<String>::new());
        let mut q = QrRechnung { empfaenger: adresse(&"Ä".repeat(71), "Weg", "1"), ..muster() };
        assert_eq!(q.pruefen(), ["Der Name deiner Firma ist mit 71 Zeichen zu lang für die QR-Rechnung, erlaubt sind 70."]);
        let mut q = QrRechnung { zahler: Some(adresse("Kunde", &"s".repeat(71), "1")), ..muster() };
        assert!(q.pruefen()[0].contains("des Kunden „Kunde“ ist mit 71 Zeichen zu lang"));
        let mut q = QrRechnung { mitteilung: "x".repeat(141), info: String::new(), ..muster() };
        assert!(q.pruefen()[0].contains("141"));
        // Akzente werden im Code und auf dem Papier gleich geschrieben, andere Schriften abgelehnt
        let mut q = QrRechnung { zahler: Some(adresse("Dragan Petrović – „Bau“", "Rue de l’Église", "3")), ..muster() };
        assert!(q.pruefen().is_empty());
        assert_eq!((q.zahler.as_ref().unwrap().name.as_str(), q.zahler.as_ref().unwrap().strasse.as_str()), ("Dragan Petrovic - \"Bau\"", "Rue de l'Église"));
        let mut q = QrRechnung { zahler: Some(adresse("日本", "Weg", "3")), ..muster() };
        assert!(q.pruefen()[0].contains("nicht erlaubt"));
    }

    #[test]
    fn betraege_und_fehlende_angaben() {
        for (b, text) in [(Some(1), "0.01"), (Some(HOECHSTENS), "999999999.99"), (Some(0), "0.00"), (None, "")] {
            let mut q = QrRechnung { betrag: b, info: String::new(), ..muster() };
            assert!(q.pruefen().is_empty());
            assert_eq!(q.inhalt().split('\n').nth(18), Some(text));
            assert_eq!(QrRechnung::lesen(&q.inhalt()).unwrap().betrag, b);
            assert_eq!(q.mitteilung == LEER, b == Some(0));
        }
        assert!(!QrRechnung { betrag: Some(HOECHSTENS + 1), ..muster() }.pruefen().is_empty());
        assert_eq!(QrRechnung { iban: String::new(), ..muster() }.pruefen(), ["In den Firmendaten fehlt deine IBAN."]);
        assert!(QrRechnung { iban: "DE89370400440532013000".into(), referenz: String::new(), ..muster() }.pruefen()[0].contains("Schweiz"));
        let mut q = QrRechnung { empfaenger: Adresse { ort: String::new(), ..adresse("A", "B", "1") }, ..muster() };
        assert!(q.pruefen()[0].contains("Ort"));
        // Ohne Ort des Kunden bleiben die Zeilen 21 bis 27 leer
        let mut q = QrRechnung { zahler: Some(Adresse { ort: String::new(), ..adresse("A", "B", "1") }), ..muster() };
        assert!(q.pruefen().is_empty() && q.zahler.is_none());
        assert!(q.inhalt().split('\n').skip(20).take(7).all(str::is_empty));
    }

    #[test]
    fn fremde_codes_werden_geprueft() {
        let mit = |zeile: usize, neu: &str| MUSTER.split('\n').enumerate().map(|(i, l)| if i + 1 == zeile { neu } else { l }).collect::<Vec<_>>().join("\n");
        for (z, neu) in [(2, "0100"), (3, "2"), (4, "CH4431999123000889013"), (4, "CH5800791123000889012"), (5, "K"), (6, ""), (19, "12,50"), (19, "1.5"), (20, "USD"), (28, "SCOR"), (29, "210000000003139471430009018"), (31, "END")] {
            assert!(QrRechnung::lesen(&mit(z, neu)).is_err(), "Zeile {z}: {neu}");
        }
        assert_eq!(QrRechnung::lesen(&mit(20, "EUR")).unwrap().waehrung, "EUR");
        assert!(QrRechnung::erkannt(MUSTER) && !QrRechnung::erkannt("BCD\n002") && QrRechnung::lesen("SPC").is_err());
    }

    #[test]
    fn rechnungsinformationen() {
        let s = swico("//S1/10/X.66711\\/8824/11/200712/20/MW-2020-04/30/107978798/32/2.5:117.22/40/3:5;1.5:20;1:40;0:60");
        assert_eq!((s["10"].as_str(), s["11"].as_str(), s["30"].as_str()), ("X.66711/8824", "200712", "107978798"));
        assert!(swico("Danke").is_empty() && swico("//S1/").is_empty());
        assert!(finden(&["BCD".into()]).is_none() && finden(&[MUSTER.into(), MUSTER.into()]).unwrap().is_ok());
        assert!(finden(&[MUSTER.into(), MUSTER.replace("1949.75", "1.00")]).unwrap().unwrap_err().contains("2 verschiedene"));
    }

    #[test]
    fn strasse_und_hausnummer() {
        for (s, a, b) in [("Musterstrasse 12a", "Musterstrasse", "12a"), ("Rue du 4 Août 12", "Rue du 4 Août", "12"), ("Hauptstrasse 12 a", "Hauptstrasse", "12 a"), ("Im Winkel", "Im Winkel", ""), ("Weg 3-5", "Weg", "3-5"), ("Postfach", "Postfach", ""), ("12", "12", "")] {
            assert_eq!(hausnummer(s), (a.into(), b.into()), "{s}");
        }
    }

    /// Auch mit den längsten erlaubten Angaben bleibt jede Spalte in ihrem Feld
    #[test]
    fn laengste_angaben_passen_in_den_zahlteil() {
        let lang = |c: &str| Adresse { name: format!("{} {}", c.repeat(34), c.repeat(35)), strasse: format!("{} {}", c.repeat(34), c.repeat(35)), nr: "1234567890123456".into(), plz: "1234567890123456".into(), ort: c.repeat(35), land: "CH".into() };
        let q = QrRechnung { empfaenger: lang("m"), zahler: Some(lang("W")), mitteilung: format!("{} {}", "Mitteilung ".repeat(12), "Ende"), info: String::new(), ..muster() };
        let a = |x: &Adresse| x.druck();
        let schein: Vec<Block> = vec![("Konto / Zahlbar an", [vec![gruppen(&q.iban, 4)], a(&q.empfaenger)].concat()), ("Referenz", vec!["21 00000 00003 13947 14300 09017".into()]), ("Zahlbar durch", a(q.zahler.as_ref().unwrap()))];
        assert!(hoehe(&schein, (6.0, 6.0, 6.2), 52.0 * MM, 20.0 * MM) <= 56.0 * MM);
        let mut teil = schein.clone();
        teil.insert(2, ("Zusätzliche Informationen", vec![q.mitteilung.clone()]));
        assert!(hoehe(&teil, (6.0, 7.0, 7.8), 87.0 * MM, 25.0 * MM) <= 85.0 * MM);
        // Ohne ein einziges Leerzeichen und in den breitesten Buchstaben bleibt jede Zeile schmal genug
        let z = umbruch(&"W".repeat(70), 52.0 * MM, 6.0);
        assert!(z.len() == 3 && z.concat() == "W".repeat(70) && z.iter().all(|l| width(l, 6.0, Font::Sans) <= 52.0 * MM), "{z:?}");
        assert_eq!(umbruch("Max Muster & Söhne", 52.0 * MM, 8.0), ["Max Muster & Söhne"]);
    }
}
