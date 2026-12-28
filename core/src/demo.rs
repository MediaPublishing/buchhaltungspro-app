//! Frei erfundene Demo-Firma. Belege entstehen als echte PDF-Dateien und laufen durch dieselbe
//! Erkennung wie eigene Dateien. Namen, Adressen, Nummern und IBANs sind ausgedacht.
use crate::{
    bank_import,
    db::{self, exec, int, rows, Company, Res},
    documents,
    extract::Recognizer,
    invoices, matching,
    money::{self, Cents},
    pdf::{self, Font, Pdf, Rgb},
    suggest, workspace,
};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

const PHOTO_MEAL: &[u8] = include_bytes!("../../demo-assets/bewirtung.jpg");
const PHOTO_SHOP: &[u8] = include_bytes!("../../demo-assets/kassenbon.jpg");

/// IBAN mit gültiger Prüfziffer zu einer nicht vergebenen Bankleitzahl
pub fn iban(account: u64) -> String {
    let bban = format!("99999999{account:010}");
    let r = format!("{bban}131400").chars().fold(0u32, |r, c| (r * 10 + c.to_digit(10).unwrap_or(0)) % 97);
    format!("DE{:02}{bban}", 98 - r)
}

fn spaced(i: &str) -> String {
    i.chars().collect::<Vec<_>>().chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(" ")
}

struct Rec {
    file: &'static str,
    style: u8,
    color: Rgb,
    name: &'static str,
    addr: &'static str,
    number: &'static str,
    /// Tag.Monat, Jahr ist immer 2026
    date: &'static str,
    service: &'static str,
    items: &'static [(&'static str, Cents)],
    rate: i64,
    vat: &'static str,
    acct: u64,
    terms: &'static str,
    note: &'static str,
}

const BLUE: Rgb = (0.11, 0.28, 0.52);
const RED: Rgb = (0.62, 0.16, 0.18);
const GREEN: Rgb = (0.16, 0.42, 0.26);
const PLUM: Rgb = (0.36, 0.2, 0.44);
const DARK: Rgb = (0.12, 0.12, 0.14);
const ORANGE: Rgb = (0.75, 0.36, 0.08);

const fn miete(file: &'static str, number: &'static str, date: &'static str, item: &'static [(&'static str, Cents)]) -> Rec {
    Rec { file, style: 1, color: GREEN, name: "Hausverwaltung Kastanienhof GmbH", addr: "Kastanienallee 12, 12345 Musterstadt", number, date, service: "", items: item, rate: 19, vat: "DE999000101", acct: 1001, terms: "Zahlbar bis zum 3. Werktag des Monats.", note: "" }
}
const fn netz(file: &'static str, number: &'static str, date: &'static str) -> Rec {
    Rec { file, style: 0, color: BLUE, name: "Fernklang Netz GmbH", addr: "Sendeplatz 8, 54321 Beispielhausen", number, date, service: "", items: &[("Glasfaser 250, Monatspreis", 3400), ("Telefonie-Flatrate Festnetz", 800)], rate: 19, vat: "DE999000102", acct: 1002, terms: "Zahlbar innerhalb von 7 Tagen.", note: "" }
}
const fn software(file: &'static str, number: &'static str, date: &'static str) -> Rec {
    Rec { file, style: 2, color: PLUM, name: "Pixelwerkstatt Software GmbH", addr: "Rasterweg 21, 20000 Beispielstadt", number, date, service: "", items: &[("Studio-Lizenz, 1 Platz, Abonnement 1 Monat", 5999)], rate: 19, vat: "DE999000103", acct: 1003, terms: "Zahlbar innerhalb von 10 Tagen.", note: "" }
}
const fn hosting(file: &'static str, number: &'static str, date: &'static str) -> Rec {
    Rec { file, style: 3, color: DARK, name: "Nimbus Hosting Ltd.", addr: "4 Harbour Lane, Dublin, Ireland", number, date, service: "", items: &[("Cloud server S, monthly plan", 2400)], rate: 0, vat: "IE9999999X", acct: 0, terms: "", note: "Reverse charge: VAT to be accounted for by the recipient." }
}

const BOOKED: &[Rec] = &[
    miete("Miete-Oktober.pdf", "KH-2026-10", "01.10.", &[("Büromiete Oktober 2026, Beispielweg 4", 65000)]),
    netz("Fernklang-Oktober.pdf", "FK-88120-10", "05.10."),
    software("Pixelwerkstatt-Oktober.pdf", "PW-26-10417", "10.10."),
    Rec { file: "Papierwerk-Nord.pdf", style: 0, color: ORANGE, name: "Papierwerk Nord GmbH", addr: "Hafenweg 3, 20000 Beispielstadt", number: "PN-2026-4471", date: "14.10.", service: "13.10.", items: &[("Druckerpapier A4, 5 Kartons", 5490), ("Ordner breit, 10 Stück", 1957), ("Kugelschreiber blau, 20 Stück", 1200)], rate: 19, vat: "DE999000104", acct: 1004, terms: "Zahlbar innerhalb von 14 Tagen.", note: "" },
    Rec { file: "Rechnerhaus-Notebook.pdf", style: 2, color: RED, name: "Rechnerhaus Süd GmbH", addr: "Platinenstraße 77, 80000 Musterburg", number: "2026/90317", date: "19.10.", service: "19.10.", items: &[("Notebook Aero 14, 32 GB, 1 TB", 149900)], rate: 19, vat: "DE999000105", acct: 1005, terms: "Zahlbar innerhalb von 14 Tagen.", note: "Seriennummer DEMO-0001" },
    hosting("Nimbus-Oktober.pdf", "NH-20261022", "22 October"),
    Rec { file: "Lektorat-Holm.pdf", style: 1, color: DARK, name: "Textbüro Janne Holm", addr: "Lesezeile 5, 24000 Beispielhafen", number: "2026-17", date: "28.10.", service: "26.10.", items: &[("Lektorat Imagebroschüre, 8 Stunden", 48000)], rate: 0, vat: "", acct: 1007, terms: "Zahlbar innerhalb von 14 Tagen.", note: "Als Kleinunternehmer nach § 19 UStG wird keine Umsatzsteuer berechnet." },
    miete("Miete-November.pdf", "KH-2026-11", "01.11.", &[("Büromiete November 2026, Beispielweg 4", 65000)]),
    netz("Fernklang-November.pdf", "FK-88120-11", "05.11."),
    Rec { file: "Gutenblatt-Flyer.pdf", style: 0, color: RED, name: "Gutenblatt Druckerei GmbH", addr: "Setzerhof 2, 12345 Musterstadt", number: "GB-5521", date: "06.11.", service: "05.11.", items: &[("Flyer DIN lang, 5.000 Stück, 4/4-farbig", 31200)], rate: 19, vat: "DE999000108", acct: 1008, terms: "Zahlbar innerhalb von 30 Tagen. 2 % Skonto bei Zahlung in 10 Tagen.", note: "" },
    software("Pixelwerkstatt-November.pdf", "PW-26-11402", "10.11."),
    Rec { file: "Kanzlei-Ahorn.pdf", style: 1, color: BLUE, name: "Ahorn & Partner Steuerberatung PartG mbB", addr: "Paragrafenweg 1, 12345 Musterstadt", number: "24-1187", date: "12.11.", service: "31.10.", items: &[("Finanzbuchführung 3. Quartal 2026", 24000)], rate: 19, vat: "DE999000109", acct: 1009, terms: "Zahlbar innerhalb von 14 Tagen.", note: "" },
    Rec { file: "Seitenweise-Fachbuch.pdf", style: 2, color: GREEN, name: "Buchhandlung Seitenweise e.K.", addr: "Marktgasse 9, 12345 Musterstadt", number: "SW-30942", date: "18.11.", service: "18.11.", items: &[("Fachbuch Typografie im Raum, ISBN 000-0-00-000000-0", 4664)], rate: 7, vat: "DE999000110", acct: 1010, terms: "Zahlbar innerhalb von 14 Tagen.", note: "" },
    hosting("Nimbus-November.pdf", "NH-20261120", "20 November"),
];

const INBOX: &[Rec] = &[
    Rec { file: "Hansekontor-Haftpflicht.pdf", style: 1, color: RED, name: "Hansekontor Versicherung AG", addr: "Kontorhaus 30, 20000 Beispielstadt", number: "HV-770-2026", date: "01.12.", service: "", items: &[("Berufshaftpflicht, Beitragsrechnung 12/2026 bis 02/2027", 18640)], rate: 0, vat: "", acct: 1011, terms: "Zahlbar innerhalb von 14 Tagen.", note: "Der Beitrag enthält 19 % Versicherungsteuer und ist umsatzsteuerfrei." },
    miete("Miete-Dezember.pdf", "KH-2026-12", "01.12.", &[("Büromiete Dezember 2026, Beispielweg 4", 65000)]),
    Rec { file: "Schienenbus-Fahrkarte.pdf", style: 0, color: DARK, name: "Schienenbus Regional AG", addr: "Gleis 7, 54321 Beispielhausen", number: "SB-4711-0903", date: "03.12.", service: "04.12.", items: &[("Fahrkarte Musterstadt nach Beispielstadt und zurück", 5421)], rate: 7, vat: "DE999000112", acct: 1012, terms: "Zahlbar innerhalb von 7 Tagen.", note: "" },
    netz("Fernklang-Dezember.pdf", "FK-88120-12", "04.12."),
    Rec { file: "Tannholz.pdf", style: 2, color: ORANGE, name: "Tannholz Manufaktur GbR", addr: "Sägemühle 2, 87000 Musterwald", number: "0815-26", date: "08.12.", service: "07.12.", items: &[("Präsentationsleisten Eiche, 4 Stück nach Maß", 14000)], rate: 19, vat: "DE999000113", acct: 1013, terms: "Zahlbar innerhalb von 14 Tagen.", note: "" },
    software("Pixelwerkstatt-Dezember.pdf", "PW-26-12399", "10.12."),
];

/// Dateien zum Ausprobieren von Drag-and-drop
const SAMPLES: &[Rec] = &[
    Rec { file: "Beleg Stadtwerke Strom.pdf", style: 0, color: GREEN, name: "Stadtwerke Musterstadt GmbH", addr: "Turbinenstraße 1, 12345 Musterstadt", number: "SM-120-88431", date: "09.12.", service: "", items: &[("Stromlieferung Dezember 2026, Abschlag", 7900)], rate: 19, vat: "DE999000114", acct: 1014, terms: "Zahlbar innerhalb von 14 Tagen.", note: "" },
    Rec { file: "Beleg Akademie Seminar.pdf", style: 1, color: PLUM, name: "Akademie Weitblick GmbH", addr: "Lernufer 14, 50000 Beispielfurt", number: "AW-2026-338", date: "11.12.", service: "10.12.", items: &[("Seminar Barrierefreies Gestalten, 1 Tag", 39000), ("Seminarunterlagen", 2500)], rate: 19, vat: "DE999000115", acct: 1015, terms: "Zahlbar innerhalb von 14 Tagen.", note: "" },
    hosting("Beleg Nimbus Hosting.pdf", "NH-20261218", "18 December"),
];

fn render(r: &Rec) -> Vec<u8> {
    let mut p = Pdf::new();
    let f = if r.style == 1 { Font::Serif } else { Font::Sans };
    let en = r.rate == 0 && r.vat.starts_with("IE");
    let net: Cents = r.items.iter().map(|i| i.1).sum();
    let tax = money::tax_from_net(net, r.rate);
    let eur = |c: Cents| if en { format!("{}.{:02} EUR", c / 100, c % 100) } else { format!("{} €", money::fmt(c)) };
    let date = |d: &str| format!("{d}{}2026", if en { " " } else { "" });
    let ink = pdf::INK;
    let (l, rt) = (58.0, 540.0);
    match r.style {
        0 => {
            p.rect(0.0, 0.0, 595.0, 78.0, r.color);
            p.text(l, 46.0, 19.0, Font::Bold, (1.0, 1.0, 1.0), r.name);
            p.text(l, 62.0, 8.5, f, (0.92, 0.94, 0.96), r.addr);
        }
        1 => {
            p.text(l, 60.0, 18.0, f, r.color, r.name);
            p.text(l, 75.0, 9.0, f, pdf::GREY, r.addr);
            p.line(l, 84.0, rt, 84.0, 1.2, r.color);
        }
        2 => {
            p.rect(l, 42.0, 26.0, 26.0, r.color);
            p.rect(l + 13.0, 42.0, 13.0, 13.0, (1.0, 1.0, 1.0));
            p.text(l + 36.0, 54.0, 14.0, Font::Bold, ink, r.name);
            p.text(l + 36.0, 67.0, 8.5, f, pdf::GREY, r.addr);
        }
        _ => {
            p.right(rt, 56.0, 20.0, Font::Bold, r.color, r.name);
            p.right(rt, 72.0, 8.5, f, pdf::GREY, r.addr);
            p.right(rt, 84.0, 8.5, f, pdf::GREY, &format!("VAT ID {}", r.vat));
        }
    }
    for (i, s) in ["Studio Morgenlicht", "Mira Falkenberg", "Beispielweg 4", "12345 Musterstadt"].iter().enumerate() {
        p.text(l, 140.0 + i as f64 * 14.0, 10.5, f, ink, s);
    }
    p.text(l, 236.0, 16.0, if r.style == 1 { Font::Serif } else { Font::Bold }, ink, if en { "Invoice" } else { "Rechnung" });
    let mut facts = vec![(if en { "Invoice number" } else { "Rechnungsnummer" }, r.number.to_string()), (if en { "Invoice date" } else { "Rechnungsdatum" }, date(r.date))];
    if !r.service.is_empty() {
        facts.push(("Leistungsdatum", date(r.service)));
    }
    for (i, (k, v)) in facts.iter().enumerate() {
        let y = if r.style == 0 { 140.0 } else { 262.0 } + i as f64 * 15.0;
        let x = if r.style == 0 { 350.0 } else { l };
        p.text(x, y, 9.5, f, pdf::GREY, k);
        p.text(x + 105.0, y, 9.5, f, ink, v);
    }
    let mut y = 330.0;
    p.text(l, y, 9.0, Font::Bold, pdf::GREY, if en { "Description" } else { "Beschreibung" });
    p.right(rt, y, 9.0, Font::Bold, pdf::GREY, if en { "Amount" } else if r.rate > 0 { "Preis netto" } else { "Preis" });
    p.line(l, y + 6.0, rt, y + 6.0, 0.8, r.color);
    y += 24.0;
    for (t, c) in r.items {
        p.text(l, y, 10.0, f, ink, t);
        p.right(rt, y, 10.0, f, ink, &eur(*c));
        y += 19.0;
    }
    p.line(l, y - 4.0, rt, y - 4.0, 0.4, pdf::GREY);
    y += 16.0;
    if r.rate > 0 {
        p.text(330.0, y, 10.0, f, ink, "Nettobetrag");
        p.right(rt, y, 10.0, f, ink, &eur(net));
        y += 17.0;
        p.text(330.0, y, 10.0, f, ink, &format!("zzgl. {} % MwSt.", r.rate));
        p.right(rt, y, 10.0, f, ink, &eur(tax));
        y += 20.0;
    }
    p.text(330.0, y, 11.5, Font::Bold, ink, if en { "Total due" } else { "Rechnungsbetrag" });
    p.right(rt, y, 11.5, Font::Bold, ink, &eur(net + tax));
    y += 44.0;
    for s in [r.note, r.terms].iter().filter(|s| !s.is_empty()) {
        p.text(l, y, 9.5, f, ink, s);
        y += 17.0;
    }
    p.line(l, 770.0, rt, 770.0, 0.4, pdf::GREY);
    if r.acct > 0 {
        p.text(l, 784.0, 8.0, f, pdf::GREY, &format!("Demobank · IBAN {}", spaced(&iban(r.acct))));
    }
    if !r.vat.is_empty() && !en {
        p.text(330.0, 784.0, 8.0, f, pdf::GREY, &format!("USt-IdNr. {}", r.vat));
    }
    p.text(l, 797.0, 7.5, f, pdf::GREY, if en { "Fictional sample document" } else { "Frei erfundener Beispielbeleg" });
    p.finish()
}

type Bank = (&'static str, Cents, &'static str, u64, &'static str);

const OCT: &[Bank] = &[
    ("02.10.2026", -77350, "Hausverwaltung Kastanienhof GmbH", 1001, "Miete Buero Oktober KH-2026-10"),
    ("07.10.2026", -4998, "Fernklang Netz GmbH", 1002, "Rechnung FK-88120-10"),
    ("12.10.2026", -7139, "Pixelwerkstatt Software GmbH", 1003, "PW-26-10417"),
    ("12.10.2026", -41230, "Finanzamt Musterstadt", 1090, "Umsatzsteuer 08/2026 StNr 99/815/00000"),
    ("15.10.2026", -120000, "Mira Falkenberg", 1091, "Privatentnahme Oktober"),
    ("20.10.2026", 285600, "BAECKEREI SONNENKORN GMBH", 1051, "RE-2026-0041 Markenauftritt"),
    ("21.10.2026", -10290, "Papierwerk Nord GmbH", 1004, "Rechnung PN-2026-4471"),
    ("26.10.2026", -178381, "Rechnerhaus Süd GmbH", 1005, "Rechnung 2026/90317 Notebook"),
    ("27.10.2026", -2400, "NIMBUS HOSTING LTD", 0, "NH-20261022"),
    ("30.10.2026", -1290, "", 0, "Kontoführungsentgelt Oktober 2026"),
];
const NOV: &[Bank] = &[
    ("02.11.2026", -77350, "Hausverwaltung Kastanienhof GmbH", 1001, "Miete Buero November KH-2026-11"),
    ("03.11.2026", 373184, "Kaltenbach Maschinenbau AG", 1052, "RE-2026-0042 abzgl. 2% Skonto"),
    ("04.11.2026", -48000, "Janne Holm", 1007, "Lektorat Rechnung 2026-17"),
    ("06.11.2026", -4998, "Fernklang Netz GmbH", 1002, "Rechnung FK-88120-11"),
    ("10.11.2026", -61820, "Finanzamt Musterstadt", 1090, "Umsatzsteuer 09/2026 StNr 99/815/00000"),
    ("12.11.2026", -7139, "Pixelwerkstatt Software GmbH", 1003, "PW-26-11402"),
    ("13.11.2026", -36385, "Gutenblatt Druckerei GmbH", 1008, "GB-5521 abzgl. 2% Skonto"),
    ("16.11.2026", -120000, "Mira Falkenberg", 1091, "Privatentnahme November"),
    ("19.11.2026", -28560, "Ahorn und Partner Steuerberatung", 1009, "Rechnung 24-1187"),
    ("20.11.2026", -4990, "Buchhandlung Seitenweise", 1010, "SW-30942"),
    ("24.11.2026", -2400, "NIMBUS HOSTING LTD", 0, "NH-20261120"),
    ("25.11.2026", 100000, "Stadtmuseum am Fluss", 1053, "RE-2026-0043 Abschlag"),
    ("27.11.2026", -8640, "Gasthaus Zur alten Linde", 0, "Kartenzahlung 26.11. Musterstadt"),
    ("28.11.2026", -3995, "Schreibwaren Klex", 0, "Kartenzahlung 27.11. Musterstadt"),
    ("30.11.2026", -1290, "", 0, "Kontoführungsentgelt November 2026"),
];
const DEC: &[Bank] = &[
    ("01.12.2026", -77350, "Hausverwaltung Kastanienhof GmbH", 1001, "Miete Buero Dezember KH-2026-12"),
    ("01.12.2026", 98000, "ATELIER LUMIERE SARL", 0, "RE-2026-0044"),
    ("02.12.2026", -18640, "Hansekontor Versicherung AG", 1011, "HV-770-2026 Berufshaftpflicht"),
    ("07.12.2026", -4998, "Fernklang Netz GmbH", 1002, "Rechnung FK-88120-12"),
    ("07.12.2026", -5800, "Schienenbus Regional AG", 1012, "Fahrkarte SB-4711-0903"),
    ("10.12.2026", 92820, "BAECKEREI SONNENKORN GMBH", 1051, "RE-2026-0045 und RE-2026-0046"),
    ("10.12.2026", -53175, "Finanzamt Musterstadt", 1090, "Umsatzsteuer 10/2026 StNr 99/815/00000"),
    ("11.12.2026", -7139, "Pixelwerkstatt Software GmbH", 1003, "PW-26-12399"),
    ("14.12.2026", -16660, "Tannholz Manufaktur", 1013, "Rechnung 0815-26"),
    ("15.12.2026", -120000, "Mira Falkenberg", 1091, "Privatentnahme Dezember"),
    ("17.12.2026", -9401, "Stadtwerke Musterstadt GmbH", 1014, "SM-120-88431"),
    ("18.12.2026", -49385, "Akademie Weitblick GmbH", 1015, "AW-2026-338 Seminar"),
    ("21.12.2026", -2400, "NIMBUS HOSTING LTD", 0, "NH-20261218"),
];

fn iban_or(a: u64) -> String {
    if a == 0 { String::new() } else { iban(a) }
}

pub fn csv(list: &[Bank]) -> String {
    let mut s = String::from("Buchungstag;Wertstellung;Name Zahlungsbeteiligter;IBAN Zahlungsbeteiligter;Verwendungszweck;Betrag;Währung\r\n");
    for (d, a, n, i, p) in list {
        s.push_str(&format!("{d};{d};{n};{};{p};{};EUR\r\n", iban_or(*i), money::fmt(*a)));
    }
    s
}

fn camt(list: &[Bank]) -> String {
    let iso = |d: &str| format!("{}-{}-{}", &d[6..], &d[3..5], &d[..2]);
    let mut s = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:camt.053.001.08\"><BkToCstmrStmt><GrpHdr><MsgId>DEMO-2026-12</MsgId><CreDtTm>2026-12-22T06:00:00</CreDtTm></GrpHdr><Stmt><Id>DEMO-12</Id><Acct><Id><IBAN>{}</IBAN></Id><Ccy>EUR</Ccy></Acct>\n", iban(1234567));
    for (d, a, n, i, p) in list {
        let who = if *a < 0 { "Cdtr" } else { "Dbtr" };
        let acct = if *i > 0 { format!("<{who}Acct><Id><IBAN>{}</IBAN></Id></{who}Acct>", iban(*i)) } else { String::new() };
        s.push_str(&format!(
            "<Ntry><Amt Ccy=\"EUR\">{}.{:02}</Amt><CdtDbtInd>{}</CdtDbtInd><Sts><Cd>BOOK</Cd></Sts><BookgDt><Dt>{}</Dt></BookgDt><ValDt><Dt>{}</Dt></ValDt><NtryDtls><TxDtls><RltdPties><{who}><Pty><Nm>{n}</Nm></Pty></{who}>{acct}</RltdPties><RmtInf><Ustrd>{p}</Ustrd></RmtInf></TxDtls></NtryDtls></Ntry>\n",
            a.abs() / 100, a.abs() % 100, if *a < 0 { "DBIT" } else { "CRDT" }, iso(d), iso(d)
        ));
    }
    s.push_str("</Stmt></BkToCstmrStmt></Document>\n");
    s
}

/// Beispieldateien, die sich in die App ziehen lassen
pub fn sample_files() -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<(String, Vec<u8>)> = SAMPLES.iter().map(|r| (r.file.to_string(), render(r))).collect();
    v.push(("Beleg Kassenbon Foto.jpg".into(), PHOTO_SHOP.to_vec()));
    v.push(("Kontoauszug Dezember CAMT053.xml".into(), camt(DEC).into_bytes()));
    v.push(("Kontoauszug Dezember.csv".into(), csv(DEC).into_bytes()));
    v
}

fn import_rec(c: &Connection, co: &Company, rec: &dyn Recognizer, r: &Rec) -> Res<i64> {
    let bytes = render(r);
    let an = rec.analyze(&bytes, "application/pdf")?;
    let d = documents::import(c, co, r.file, "application/pdf", &bytes, &an, Some("eingang"))?;
    d["id"].as_i64().ok_or_else(|| "Demo-Beleg fehlt.".into())
}

pub(crate) fn book_open(c: &Connection, co: &Company, until: &str) -> Res<()> {
    for t in rows(c, "SELECT id FROM transactions WHERE company_id=? AND status='offen' AND date<=?", params![co.id, until])? {
        let tx = matching::load(c, co, t["id"].as_i64().unwrap_or(0))?;
        if let Some(sg) = suggest::suggest_bank(c, co, &tx.name, &tx.iban, &tx.purpose, tx.amount, &tx.date)? {
            matching::book(c, co, &tx, &sg.positions, "")?;
        }
    }
    Ok(())
}

pub fn seed(c: &Connection, rec: &dyn Recognizer, chart: &str) -> Res<i64> {
    let id = workspace::create_company(c, &json!({
        "name": "Studio Morgenlicht", "owner": "Inhaberin Mira Falkenberg", "legal_form": "", "chart": chart, "street": "Beispielweg 4", "zip": "12345", "city": "Musterstadt", "tax_no": "99/815/00000", "vat_id": "DE999999999",
        "email": "hallo@studio-morgenlicht.example", "phone": "0000 123456", "iban": iban(1234567), "bank_name": "Demobank", "datev_berater": "1001", "datev_mandant": "101", "invoice_next": 41, "vat_method": "soll", "vat_period": "monat",
    }))?;
    exec(c, "UPDATE companies SET is_demo=1 WHERE id=?", params![id])?;
    let co = db::company(c, id)?;
    let bank = matching::save_bank(c, &co, &json!({ "name": "Geschäftskonto", "iban": iban(1234567), "opening": 845000, "opening_date": "2026-10-01" }))?;

    let mut customers = vec![];
    for (name, street, zip, city, country, vat, acct, email) in [
        ("Bäckerei Sonnenkorn GmbH", "Mühlenstraße 18", "12345", "Musterstadt", "DE", "DE999000151", 1051, "buero@sonnenkorn.example"),
        ("Kaltenbach Maschinenbau AG", "Industriering 40", "70000", "Beispielingen", "DE", "DE999000152", 1052, "rechnung@kaltenbach.example"),
        ("Stadtmuseum am Fluss", "Uferpromenade 1", "12345", "Musterstadt", "DE", "", 1053, "verwaltung@museum-am-fluss.example"),
        ("Atelier Lumière SARL", "8 rue Imaginaire", "69000", "Lyon", "FR", "FR99999999999", 0, "bonjour@atelier-lumiere.example"),
    ] {
        customers.push(workspace::save_contact(c, &co, &json!({ "name": name, "is_customer": true, "street": street, "zip": zip, "city": city, "country": country, "vat_id": vat, "iban": iban_or(acct), "email": email }))?);
    }
    let intro = "vielen Dank für den Auftrag und die gute Zusammenarbeit. Ich berechne folgende Leistungen:";
    let outro = "Bitte überweisen Sie den Betrag bis zum angegebenen Datum. Vielen Dank!";
    let make = |kind: &str, cust: usize, date: &str, days: i64, mode: &str, items: Value| -> Res<i64> {
        invoices::save(c, &co, &json!({ "kind": kind, "contact_id": customers[cust], "date": date, "service_date": date, "due_date": db::add_days(date, days), "tax_mode": mode, "items": items,
            "intro": if kind == "angebot" { "vielen Dank für Ihre Anfrage. Gern biete ich Ihnen an:" } else { intro },
            "outro": if kind == "angebot" { "Ich freue mich auf Ihre Rückmeldung." } else { outro } }))
    };
    let item = |t: &str, qty: i64, unit: &str, price: i64, rate: i64| json!({ "text": t, "qty": qty, "unit": unit, "price": price, "rate": rate });
    for (cust, date, days, mode, items) in [
        (0, "2026-10-08", 14, "regel", json!([item("Markenauftritt: Konzept und Wortmarke", 24000, "Std.", 8000, 19), item("Geschäftsausstattung, Reinzeichnung", 1000, "pauschal", 48000, 19)])),
        (1, "2026-10-21", 14, "regel", json!([item("Imagebroschüre, 16 Seiten, Gestaltung und Satz", 1000, "pauschal", 320000, 19)])),
        (2, "2026-11-05", 21, "regel", json!([item("Ausstellungsgrafik „Leben am Wasser“", 1000, "pauschal", 185000, 19)])),
        (3, "2026-11-16", 21, "eudl", json!([item("Illustrationen für Webauftritt", 7000, "Stück", 14000, 0)])),
        (0, "2026-11-24", 21, "regel", json!([item("Etiketten Winterbrot, Entwurf und Druckdaten", 1000, "pauschal", 46000, 19)])),
        (0, "2026-12-02", 14, "regel", json!([item("Produktfotos bearbeiten", 4000, "Std.", 8000, 19)])),
        (1, "2026-12-04", 14, "regel", json!([item("Messestand: Grafik für 6 Wandelemente", 6000, "Stück", 62500, 19), item("Abstimmung vor Ort", 5000, "Std.", 8000, 19)])),
        (2, "2026-12-15", 21, "regel", json!([item("Nutzungsrechte Illustration, 1 Jahr", 1000, "pauschal", 60000, 7)])),
    ] {
        let i = make("rechnung", cust, date, days, mode, items)?;
        invoices::issue(c, &co, rec, i)?;
    }
    make("rechnung", 1, "2026-12-21", 14, "regel", json!([item("Produktkatalog 2027, Anzahlung Konzeptphase", 1000, "pauschal", 150000, 19)]))?;
    let offer = make("angebot", 2, "2026-12-16", 30, "regel", json!([item("Leitsystem Erdgeschoss, Konzept", 1000, "pauschal", 240000, 19), item("Umsetzung je Schild", 12000, "Stück", 6500, 19)]))?;
    invoices::issue(c, &co, rec, offer)?;

    for r in BOOKED {
        let d = import_rec(c, &co, rec, r)?;
        documents::confirm(c, &co, d)?;
    }
    bank_import::import(c, &co, bank, "Kontoauszug Oktober.csv", csv(OCT).as_bytes(), None)?;
    book_open(c, &co, "2026-10-31")?;
    bank_import::import(c, &co, bank, "Kontoauszug November.csv", csv(NOV).as_bytes(), None)?;
    book_open(c, &co, "2026-11-10")?;
    workspace::lock(c, &co, "2026-10-31")?;

    for r in INBOX {
        import_rec(c, &co, rec, r)?;
    }
    // Ein Foto zeigt die Texterkennung. Klappt sie gerade nicht, liegt es ungelesen im Eingang. Fehlt sie auf einem System ganz, bleibt der Beleg weg.
    if let Ok(an) = rec.analyze(PHOTO_MEAL, "image/jpeg") {
        documents::import(c, &co, "Foto Gasthaus.jpg", "image/jpeg", PHOTO_MEAL, &an, Some("eingang"))?;
    }
    Ok(id)
}

pub fn is_empty(c: &Connection) -> Res<bool> {
    Ok(int(c, "SELECT COUNT(*) FROM companies", &[])? == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::iban_ok;

    #[test]
    fn demodaten_sind_in_sich_stimmig() {
        assert!(iban_ok(&iban(1234567)) && iban_ok(&iban(1001)));
        let t = bank_import::parse_camt(&camt(DEC)).unwrap();
        assert_eq!(t.txs.len(), DEC.len());
        let tab = bank_import::read_table(&csv(DEC)).unwrap();
        let (list, bad) = bank_import::from_table(&tab, &bank_import::detect(&tab.header));
        assert_eq!(bad, 0);
        assert_eq!(list, t.txs);
        for r in BOOKED.iter().chain(INBOX).chain(SAMPLES) {
            let net: i64 = r.items.iter().map(|i| i.1).sum();
            let gross = net + money::tax_from_net(net, r.rate);
            let paid = OCT.iter().chain(NOV).chain(DEC).any(|b| b.1 == -gross || (r.number == "GB-5521" && b.1 == -36385));
            assert!(paid, "{} {}", r.number, money::fmt(gross));
        }
    }
}
