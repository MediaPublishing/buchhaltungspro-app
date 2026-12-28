//! Frei erfundene Demo-Firmen für Österreich und die Schweiz, aufgebaut wie die deutsche in `demo.rs`.
//! Die Postleitzahl 9999, die Bankleitzahl 99999 und die UID ab 999.99 sind nicht vergeben. Nur die Prüfziffern stimmen.
use crate::{
    bank_import,
    db::{self, exec, Company, Res},
    demo::book_open,
    documents,
    extract::Recognizer,
    invoices,
    land::Land,
    matching,
    money::{self, Cents, Satz},
    pdf::{self, Font, Pdf, Rgb},
    qrrechnung::{self, Adresse, QrRechnung},
    workspace,
};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

#[derive(Clone, Copy)]
struct Rec {
    file: &'static str,
    style: u8,
    color: Rgb,
    name: &'static str,
    /// Straße und Nummer, Postleitzahl und Ort
    addr: (&'static str, &'static str),
    number: &'static str,
    /// Tag und Monat, das Jahr ist immer 2026
    date: &'static str,
    service: &'static str,
    items: &'static [(&'static str, Cents)],
    /// In Zehntelprozent
    rate: i64,
    uid: &'static str,
    /// 0 heißt ohne Bankverbindung, also ohne Zahlteil
    acct: u64,
    terms: &'static str,
    note: &'static str,
    /// Leer heißt Landeswährung
    waehrung: &'static str,
}

/// Datum, Betrag (0 = Betrag des Belegs in der letzten Spalte), Name, Kontonummer, Text, Belegnummer
type Zahlung = (&'static str, Cents, &'static str, u64, &'static str, &'static str);

struct Kulisse {
    land: Land,
    firma: &'static str,
    inhaber: &'static str,
    strasse: &'static str,
    plz_ort: &'static str,
    gebucht: &'static [Rec],
    eingang: &'static [Rec],
    beispiele: &'static [Rec],
    auszuege: [&'static [Zahlung]; 3],
    bewirtung: &'static [u8],
    kassenbon: &'static [u8],
}

const BLUE: Rgb = (0.11, 0.28, 0.52);
const RED: Rgb = (0.62, 0.16, 0.18);
const GREEN: Rgb = (0.16, 0.42, 0.26);
const PLUM: Rgb = (0.36, 0.2, 0.44);
const DARK: Rgb = (0.12, 0.12, 0.14);
const ORANGE: Rgb = (0.75, 0.36, 0.08);
const TAGE14: &str = "Zahlbar innerhalb von 14 Tagen.";
const LEER: Rec = Rec { file: "", style: 0, color: DARK, name: "", addr: ("", ""), number: "", date: "", service: "", items: &[], rate: 0, uid: "", acct: 0, terms: TAGE14, note: "", waehrung: "" };

const fn von(vorlage: Rec, file: &'static str, number: &'static str, date: &'static str) -> Rec {
    Rec { file, number, date, ..vorlage }
}

// ---------- Österreich ----------

const AT_MIETE: Rec = Rec { style: 1, color: GREEN, name: "Hausverwaltung Lindenhof GmbH", addr: ("Lindengasse 12", "9999 Musterdorf"), rate: 200, uid: "ATU99999001", acct: 1001, terms: "Zahlbar bis zum 5. des Monats.", ..LEER };
const AT_NETZ: Rec = Rec { color: BLUE, name: "Bergfunk Netz GmbH", addr: ("Sendeplatz 8", "9998 Beispielberg"), items: &[("Glasfaser 250, Monatspreis", 3400), ("Telefonie, Festnetz", 800)], rate: 200, uid: "ATU99999010", acct: 1002, terms: "Zahlbar innerhalb von 7 Tagen.", ..LEER };
const AT_LIZENZ: Rec = Rec { style: 2, color: PLUM, name: "Bildschmiede Software GmbH", addr: ("Rastergasse 21", "9997 Beispielstadt"), items: &[("Studio-Lizenz, 1 Platz, Abonnement 1 Monat", 5999)], rate: 200, uid: "ATU99999029", acct: 1003, terms: "Zahlbar innerhalb von 10 Tagen.", ..LEER };
const AT_WOLKE: Rec = Rec { style: 3, color: DARK, name: "Nimbus Hosting Ltd.", addr: ("4 Harbour Lane", "Dublin, Ireland"), items: &[("Cloud server S, monthly plan", 2400)], uid: "IE9999999X", terms: "", note: "Reverse charge: VAT to be accounted for by the recipient.", ..LEER };

const AT: Kulisse = Kulisse {
    land: Land::At,
    firma: "Studio Abendlicht",
    inhaber: "Inhaberin Valerie Moosgruber",
    strasse: "Beispielgasse 4",
    plz_ort: "9999 Musterdorf",
    gebucht: &[
        Rec { items: &[("Büromiete Oktober 2026, Beispielgasse 4", 65000)], ..von(AT_MIETE, "Miete-Oktober.pdf", "LH-2026-10", "01.10.") },
        von(AT_NETZ, "Bergfunk-Oktober.pdf", "BF-88120-10", "05.10."),
        von(AT_LIZENZ, "Bildschmiede-Oktober.pdf", "BS-26-10417", "10.10."),
        Rec { color: ORANGE, name: "Papierwerk Au GmbH", addr: ("Mühlgasse 3", "9997 Beispielstadt"), service: "13.10.", items: &[("Druckerpapier A4, 5 Kartons", 5490), ("Ordner breit, 10 Stück", 1957), ("Kugelschreiber blau, 20 Stück", 1200)], rate: 200, uid: "ATU99999038", acct: 1004, ..von(LEER, "Papierwerk-Au.pdf", "PA-2026-4471", "14.10.") },
        Rec { style: 2, color: RED, name: "Rechnerhaus Tal GmbH", addr: ("Platinenstraße 77", "9996 Beispielburg"), service: "19.10.", items: &[("Notebook Aero 14, 32 GB, 1 TB", 149900)], rate: 200, uid: "ATU99999047", acct: 1005, note: "Seriennummer DEMO-0001", ..von(LEER, "Rechnerhaus-Notebook.pdf", "RT-90317", "19.10.") },
        von(AT_WOLKE, "Nimbus-Oktober.pdf", "NH-20261022", "22 October"),
        Rec { style: 1, name: "Textbüro Janne Holm", addr: ("Lesezeile 5", "9995 Beispielsee"), service: "26.10.", items: &[("Lektorat Imagebroschüre, 8 Stunden", 48000)], acct: 1007, note: "Umsatzsteuerfrei aufgrund der Kleinunternehmerregelung.", ..von(LEER, "Lektorat-Holm.pdf", "2026-17", "28.10.") },
        Rec { items: &[("Büromiete November 2026, Beispielgasse 4", 65000)], ..von(AT_MIETE, "Miete-November.pdf", "LH-2026-11", "01.11.") },
        von(AT_NETZ, "Bergfunk-November.pdf", "BF-88120-11", "05.11."),
        Rec { color: RED, name: "Gutenblatt Druckerei GmbH", addr: ("Setzerhof 2", "9999 Musterdorf"), service: "05.11.", items: &[("Flyer DIN lang, 5.000 Stück, 4/4-farbig", 31200)], rate: 200, uid: "ATU99999056", acct: 1008, terms: "Zahlbar innerhalb von 30 Tagen. 2 % Skonto bei Zahlung in 10 Tagen.", ..von(LEER, "Gutenblatt-Flyer.pdf", "GB-5521", "06.11.") },
        von(AT_LIZENZ, "Bildschmiede-November.pdf", "BS-26-11402", "10.11."),
        Rec { style: 1, color: BLUE, name: "Ahorn Steuerberatung GmbH", addr: ("Paragrafengasse 1", "9999 Musterdorf"), service: "31.10.", items: &[("Laufende Buchhaltung 3. Quartal 2026", 24000)], rate: 200, uid: "ATU99999065", acct: 1009, ..von(LEER, "Kanzlei-Ahorn.pdf", "24-1187", "12.11.") },
        Rec { style: 2, color: GREEN, name: "Buchhandlung Seitenweise e.U.", addr: ("Marktgasse 9", "9999 Musterdorf"), service: "18.11.", items: &[("Fachbuch Typografie im Raum, ISBN 000-0-00-000000-0", 4664)], rate: 100, uid: "ATU99999074", acct: 1010, ..von(LEER, "Seitenweise-Fachbuch.pdf", "SW-30942", "18.11.") },
        von(AT_WOLKE, "Nimbus-November.pdf", "NH-20261120", "20 November"),
    ],
    eingang: &[
        Rec { style: 1, color: RED, name: "Donaukontor Versicherung AG", addr: ("Kontorplatz 30", "9997 Beispielstadt"), items: &[("Berufshaftpflicht, Prämie 12/2026 bis 02/2027", 18640)], acct: 1011, note: "Versicherungen sind von der Umsatzsteuer befreit.", ..von(LEER, "Donaukontor-Haftpflicht.pdf", "DV-770-2026", "01.12.") },
        Rec { items: &[("Büromiete Dezember 2026, Beispielgasse 4", 65000)], ..von(AT_MIETE, "Miete-Dezember.pdf", "LH-2026-12", "01.12.") },
        Rec { name: "Talbahn Regional GmbH", addr: ("Gleis 7", "9998 Beispielberg"), service: "04.12.", items: &[("Fahrkarte Musterdorf nach Beispielstadt und zurück", 5421)], rate: 100, uid: "ATU99999083", acct: 1012, terms: "Zahlbar innerhalb von 7 Tagen.", ..von(LEER, "Talbahn-Fahrkarte.pdf", "TB-4711-0903", "03.12.") },
        von(AT_NETZ, "Bergfunk-Dezember.pdf", "BF-88120-12", "04.12."),
        Rec { style: 2, color: ORANGE, name: "Tischlerei Tannholz OG", addr: ("Sägewerk 2", "9994 Beispielwald"), service: "07.12.", items: &[("Präsentationsleisten Eiche, 4 Stück nach Maß", 14000)], rate: 200, uid: "ATU99999092", acct: 1013, ..von(LEER, "Tannholz.pdf", "0815-26", "08.12.") },
        von(AT_LIZENZ, "Bildschmiede-Dezember.pdf", "BS-26-12399", "10.12."),
    ],
    beispiele: &[
        Rec { color: GREEN, name: "Stadtwerke Musterdorf GmbH", addr: ("Turbinenstraße 1", "9999 Musterdorf"), items: &[("Stromlieferung Dezember 2026, Teilbetrag", 7900)], rate: 200, uid: "ATU99999109", acct: 1014, ..von(LEER, "Beleg Stadtwerke Strom.pdf", "SM-120-88431", "09.12.") },
        Rec { style: 1, color: PLUM, name: "Akademie Weitblick GmbH", addr: ("Lernufer 14", "9993 Beispielfurt"), service: "10.12.", items: &[("Seminar Barrierefreies Gestalten, 1 Tag", 39000), ("Seminarunterlagen", 2500)], rate: 200, uid: "ATU99999118", acct: 1015, ..von(LEER, "Beleg Akademie Seminar.pdf", "AW-2026-338", "11.12.") },
        von(AT_WOLKE, "Beleg Nimbus Hosting.pdf", "NH-20261218", "18 December"),
    ],
    auszuege: [
        &[
            ("02.10.2026", 0, "Hausverwaltung Lindenhof GmbH", 1001, "Miete Buero Oktober LH-2026-10", "LH-2026-10"),
            ("07.10.2026", 0, "Bergfunk Netz GmbH", 1002, "Rechnung BF-88120-10", "BF-88120-10"),
            ("12.10.2026", 0, "Bildschmiede Software GmbH", 1003, "BS-26-10417", "BS-26-10417"),
            ("15.10.2026", -41230, "Finanzamt", 1090, "UVA 08/2026 St.Nr. 99 999/9999", ""),
            ("15.10.2026", -120000, "Valerie Moosgruber", 1091, "Privatentnahme Oktober", ""),
            ("20.10.2026", 288000, "BAECKEREI MORGENKORN GMBH", 1051, "RE-2026-0041 Markenauftritt", ""),
            ("21.10.2026", 0, "Papierwerk Au GmbH", 1004, "Rechnung PA-2026-4471", "PA-2026-4471"),
            ("26.10.2026", 0, "Rechnerhaus Tal GmbH", 1005, "Rechnung RT-90317 Notebook", "RT-90317"),
            ("27.10.2026", 0, "NIMBUS HOSTING LTD", 0, "NH-20261022", "NH-20261022"),
            ("30.10.2026", -1290, "", 0, "Kontoführungsentgelt Oktober 2026", ""),
        ],
        &[
            ("02.11.2026", 0, "Hausverwaltung Lindenhof GmbH", 1001, "Miete Buero November LH-2026-11", "LH-2026-11"),
            ("03.11.2026", 376320, "Kaltenbach Maschinenbau GmbH", 1052, "RE-2026-0042 abzgl. 2% Skonto", ""),
            ("04.11.2026", 0, "Janne Holm", 1007, "Lektorat Rechnung 2026-17", "2026-17"),
            ("06.11.2026", 0, "Bergfunk Netz GmbH", 1002, "Rechnung BF-88120-11", "BF-88120-11"),
            ("10.11.2026", -61820, "Finanzamt", 1090, "UVA 09/2026 St.Nr. 99 999/9999", ""),
            ("12.11.2026", 0, "Bildschmiede Software GmbH", 1003, "BS-26-11402", "BS-26-11402"),
            ("13.11.2026", -36691, "Gutenblatt Druckerei GmbH", 1008, "GB-5521 abzgl. 2% Skonto", ""),
            ("16.11.2026", -120000, "Valerie Moosgruber", 1091, "Privatentnahme November", ""),
            ("19.11.2026", 0, "Ahorn Steuerberatung", 1009, "Rechnung 24-1187", "24-1187"),
            ("20.11.2026", 0, "Buchhandlung Seitenweise", 1010, "SW-30942", "SW-30942"),
            ("24.11.2026", 0, "NIMBUS HOSTING LTD", 0, "NH-20261120", "NH-20261120"),
            ("25.11.2026", 100000, "Dorfmuseum am Bach", 1053, "RE-2026-0043 Abschlag", ""),
            ("27.11.2026", -8640, "Gasthaus Zum Kupferkessel", 0, "Kartenzahlung 26.11. Musterdorf", ""),
            ("28.11.2026", -3995, "Schreibwaren Klex", 0, "Kartenzahlung 27.11. Musterdorf", ""),
            ("30.11.2026", -48370, "Sozialversicherung der Selbständigen", 1092, "SVS Beitrag 4. Quartal 2026", ""),
            ("30.11.2026", -1290, "", 0, "Kontoführungsentgelt November 2026", ""),
        ],
        &[
            ("01.12.2026", 0, "Hausverwaltung Lindenhof GmbH", 1001, "Miete Buero Dezember LH-2026-12", "LH-2026-12"),
            ("01.12.2026", 98000, "ATELIER LUMIERE SARL", 0, "RE-2026-0044", ""),
            ("02.12.2026", 0, "Donaukontor Versicherung AG", 1011, "DV-770-2026 Berufshaftpflicht", "DV-770-2026"),
            ("07.12.2026", 0, "Bergfunk Netz GmbH", 1002, "Rechnung BF-88120-12", "BF-88120-12"),
            ("07.12.2026", 0, "Talbahn Regional GmbH", 1012, "Fahrkarte TB-4711-0903", "TB-4711-0903"),
            ("10.12.2026", 93600, "BAECKEREI MORGENKORN GMBH", 1051, "RE-2026-0045 und RE-2026-0046", ""),
            ("10.12.2026", -53175, "Finanzamt", 1090, "UVA 10/2026 St.Nr. 99 999/9999", ""),
            ("11.12.2026", 0, "Bildschmiede Software GmbH", 1003, "BS-26-12399", "BS-26-12399"),
            ("14.12.2026", 0, "Tischlerei Tannholz", 1013, "Rechnung 0815-26", "0815-26"),
            ("15.12.2026", -120000, "Valerie Moosgruber", 1091, "Privatentnahme Dezember", ""),
            ("17.12.2026", 0, "Stadtwerke Musterdorf GmbH", 1014, "SM-120-88431", "SM-120-88431"),
            ("18.12.2026", 0, "Akademie Weitblick GmbH", 1015, "AW-2026-338 Seminar", "AW-2026-338"),
            ("21.12.2026", 0, "NIMBUS HOSTING LTD", 0, "NH-20261218", "NH-20261218"),
        ],
    ],
    bewirtung: include_bytes!("../../demo-assets/bewirtung-at.jpg"),
    kassenbon: include_bytes!("../../demo-assets/kassenbon-at.jpg"),
};

// ---------- Schweiz ----------

const CH_MIETE: Rec = Rec { style: 1, color: GREEN, name: "Verwaltung Lindenhof AG", addr: ("Lindenweg 12", "9999 Musterlingen"), acct: 1001, terms: "Zahlbar bis zum 5. des Monats.", note: "Miete ohne MWST.", ..LEER };
const CH_NETZ: Rec = Rec { color: BLUE, name: "Bergfunk Netz AG", addr: ("Sendeplatz 8", "9998 Beispielwil"), items: &[("Internet Glasfaser, Monatspreis", 6900), ("Telefonie, Festnetz", 2000)], rate: 81, uid: "CHE-999.999.016", acct: 1002, ..LEER };
const CH_LIZENZ: Rec = Rec { style: 2, color: PLUM, name: "Bildschmiede Software GmbH", addr: ("Rasterstrasse 21", "9997 Beispielikon"), items: &[("Studio-Lizenz, 1 Platz, Abonnement 1 Monat", 5999)], rate: 81, uid: "CHE-999.999.022", acct: 1003, ..LEER };
const CH_WOLKE: Rec = Rec { style: 3, color: DARK, name: "Nimbus Hosting Ltd.", addr: ("4 Harbour Lane", "Dublin, Ireland"), items: &[("Cloud server S, monthly plan", 2600)], uid: "IE9999999X", terms: "", note: "Reverse charge: VAT to be accounted for by the recipient.", ..LEER };

const CH: Kulisse = Kulisse {
    land: Land::Ch,
    firma: "Atelier Seelicht",
    inhaber: "Inhaberin Flurina Caprez",
    strasse: "Seeweg 4",
    plz_ort: "9999 Musterlingen",
    gebucht: &[
        Rec { items: &[("Miete Atelier Oktober 2026, Seeweg 4", 90000)], ..von(CH_MIETE, "Miete-Oktober.pdf", "LH-2026-10", "01.10.") },
        von(CH_NETZ, "Bergfunk-Oktober.pdf", "BF-88120-10", "05.10."),
        von(CH_LIZENZ, "Bildschmiede-Oktober.pdf", "BS-26-10417", "10.10."),
        Rec { color: ORANGE, name: "Papeterie Rebberg AG", addr: ("Rebbergstrasse 3", "9997 Beispielikon"), service: "13.10.", items: &[("Druckerpapier A4, 5 Kartons", 5490), ("Ordner breit, 10 Stück", 1957), ("Kugelschreiber blau, 20 Stück", 1200)], rate: 81, uid: "CHE-999.999.039", acct: 1004, ..von(LEER, "Papeterie-Rebberg.pdf", "PR-2026-4471", "14.10.") },
        Rec { style: 2, color: RED, name: "Rechnerhaus Tal AG", addr: ("Platinenweg 77", "9996 Beispielbach"), service: "19.10.", items: &[("Notebook Aero 14, 32 GB, 1 TB", 149900)], rate: 81, uid: "CHE-999.999.045", acct: 1005, note: "Seriennummer DEMO-0001", ..von(LEER, "Rechnerhaus-Notebook.pdf", "RT-90317", "19.10.") },
        von(CH_WOLKE, "Nimbus-Oktober.pdf", "NH-20261022", "22 October"),
        Rec { style: 1, name: "Textbüro Janne Holm", addr: ("Lesezeile 5", "9995 Beispielsee"), service: "26.10.", items: &[("Lektorat Imagebroschüre, 8 Stunden", 48000)], acct: 1007, note: "Nicht mehrwertsteuerpflichtig.", ..von(LEER, "Lektorat-Holm.pdf", "2026-17", "28.10.") },
        Rec { items: &[("Miete Atelier November 2026, Seeweg 4", 90000)], ..von(CH_MIETE, "Miete-November.pdf", "LH-2026-11", "01.11.") },
        von(CH_NETZ, "Bergfunk-November.pdf", "BF-88120-11", "05.11."),
        Rec { color: RED, name: "Gutenblatt Druckerei AG", addr: ("Setzerhof 2", "9999 Musterlingen"), service: "05.11.", items: &[("Flyer A6, 5000 Stück, 4/4-farbig", 31200)], rate: 81, uid: "CHE-999.999.051", acct: 1008, terms: "Zahlbar innerhalb von 30 Tagen. 2 % Skonto bei Zahlung in 10 Tagen.", ..von(LEER, "Gutenblatt-Flyer.pdf", "GB-5521", "06.11.") },
        von(CH_LIZENZ, "Bildschmiede-November.pdf", "BS-26-11402", "10.11."),
        Rec { style: 1, color: BLUE, name: "Ahorn Treuhand GmbH", addr: ("Paragrafenweg 1", "9999 Musterlingen"), service: "31.10.", items: &[("Treuhand und Beratung 3. Quartal 2026", 24000)], rate: 81, uid: "CHE-999.999.068", acct: 1009, ..von(LEER, "Treuhand-Ahorn.pdf", "24-1187", "12.11.") },
        Rec { style: 2, color: GREEN, name: "Buchhandlung Seitenweise GmbH", addr: ("Marktgasse 9", "9999 Musterlingen"), service: "18.11.", items: &[("Fachbuch Typografie im Raum, ISBN 000-0-00-000000-0", 4664)], rate: 26, uid: "CHE-999.999.074", acct: 1010, ..von(LEER, "Seitenweise-Fachbuch.pdf", "SW-30942", "18.11.") },
        von(CH_WOLKE, "Nimbus-November.pdf", "NH-20261120", "20 November"),
    ],
    eingang: &[
        Rec { style: 1, color: RED, name: "Seekontor Versicherung AG", addr: ("Kontorplatz 30", "9997 Beispielikon"), items: &[("Betriebshaftpflicht, Prämienrechnung 12/2026 bis 02/2027", 18640)], acct: 1011, note: "Versicherungen sind von der MWST ausgenommen.", ..von(LEER, "Seekontor-Haftpflicht.pdf", "SV-770-2026", "01.12.") },
        Rec { items: &[("Miete Atelier Dezember 2026, Seeweg 4", 90000)], ..von(CH_MIETE, "Miete-Dezember.pdf", "LH-2026-12", "01.12.") },
        Rec { name: "Talbahn Regional AG", addr: ("Gleis 7", "9998 Beispielwil"), service: "04.12.", items: &[("Billett Musterlingen nach Beispielikon retour", 5421)], rate: 81, uid: "CHE-999.999.080", acct: 1012, ..von(LEER, "Talbahn-Billett.pdf", "TB-4711-0903", "03.12.") },
        von(CH_NETZ, "Bergfunk-Dezember.pdf", "BF-88120-12", "04.12."),
        Rec { style: 2, color: ORANGE, name: "Schreinerei Tannholz GmbH", addr: ("Sägerei 2", "9994 Beispielwald"), service: "07.12.", items: &[("Präsentationsleisten Eiche, 4 Stück nach Mass", 14000)], rate: 81, uid: "CHE-999.999.097", acct: 1013, ..von(LEER, "Tannholz.pdf", "0815-26", "08.12.") },
        von(CH_LIZENZ, "Bildschmiede-Dezember.pdf", "BS-26-12399", "10.12."),
        // Eine Rechnung in Euro: Hier fragt die App nach dem Betrag in Franken
        Rec { style: 3, name: "Lumen Fonts SARL", addr: ("8 rue Imaginaire", "69000 Lyon, France"), items: &[("Font license, 1 year", 9000)], uid: "FR98999999999", terms: "", note: "Reverse charge: VAT to be accounted for by the recipient.", waehrung: "EUR", ..von(LEER, "Lumen-Fonts-Euro.pdf", "LF-1209", "9 December") },
    ],
    beispiele: &[
        Rec { color: GREEN, name: "Gemeindewerke Musterlingen AG", addr: ("Turbinenstrasse 1", "9999 Musterlingen"), items: &[("Stromlieferung Dezember 2026, Akontobetrag", 7900)], rate: 81, uid: "CHE-999.999.105", acct: 1014, ..von(LEER, "Beleg Gemeindewerke Strom.pdf", "GM-120-88431", "09.12.") },
        Rec { style: 1, color: PLUM, name: "Akademie Weitblick AG", addr: ("Lernufer 14", "9993 Beispielfurt"), service: "10.12.", items: &[("Seminar Barrierefreies Gestalten, 1 Tag", 39000), ("Seminarunterlagen", 2500)], rate: 81, uid: "CHE-999.999.111", acct: 1015, ..von(LEER, "Beleg Akademie Seminar.pdf", "AW-2026-338", "11.12.") },
        von(CH_WOLKE, "Beleg Nimbus Hosting.pdf", "NH-20261218", "18 December"),
    ],
    auszuege: [
        &[
            ("02.10.2026", 0, "Verwaltung Lindenhof AG", 1001, "Miete Atelier Oktober LH-2026-10", "LH-2026-10"),
            ("07.10.2026", 0, "Bergfunk Netz AG", 1002, "Rechnung BF-88120-10", "BF-88120-10"),
            ("12.10.2026", 0, "Bildschmiede Software GmbH", 1003, "BS-26-10417", "BS-26-10417"),
            ("15.10.2026", -120000, "Flurina Caprez", 1091, "Privatentnahme Oktober", ""),
            ("20.10.2026", 259440, "BAECKEREI MORGENKORN AG", 1051, "RE-2026-0041", ""),
            ("21.10.2026", 0, "Papeterie Rebberg AG", 1004, "Rechnung PR-2026-4471", "PR-2026-4471"),
            ("26.10.2026", 0, "Rechnerhaus Tal AG", 1005, "Rechnung RT-90317 Notebook", "RT-90317"),
            ("27.10.2026", 0, "NIMBUS HOSTING LTD", 0, "NH-20261022", "NH-20261022"),
            ("30.10.2026", -500, "", 0, "Kontoführungsgebühr Oktober 2026", ""),
        ],
        &[
            ("02.11.2026", 0, "Verwaltung Lindenhof AG", 1001, "Miete Atelier November LH-2026-11", "LH-2026-11"),
            ("03.11.2026", 339002, "Kaltenbach Maschinenbau AG", 1052, "RE-2026-0042 abzgl. 2% Skonto", ""),
            ("04.11.2026", 0, "Janne Holm", 1007, "Lektorat Rechnung 2026-17", "2026-17"),
            ("06.11.2026", 0, "Bergfunk Netz AG", 1002, "Rechnung BF-88120-11", "BF-88120-11"),
            ("10.11.2026", -112035, "Eidg. Steuerverwaltung", 1090, "MWST 3. Quartal 2026", ""),
            ("12.11.2026", 0, "Bildschmiede Software GmbH", 1003, "BS-26-11402", "BS-26-11402"),
            ("13.11.2026", -33052, "Gutenblatt Druckerei AG", 1008, "GB-5521 abzgl. 2% Skonto", ""),
            ("16.11.2026", -120000, "Flurina Caprez", 1091, "Privatentnahme November", ""),
            ("19.11.2026", 0, "Ahorn Treuhand GmbH", 1009, "Rechnung 24-1187", "24-1187"),
            ("20.11.2026", 0, "Buchhandlung Seitenweise GmbH", 1010, "SW-30942", "SW-30942"),
            ("24.11.2026", 0, "NIMBUS HOSTING LTD", 0, "NH-20261120", "NH-20261120"),
            ("25.11.2026", 100000, "Dorfmuseum am Bach", 1053, "RE-2026-0043 Akonto", ""),
            ("27.11.2026", -11450, "Restaurant Kupferkessel", 0, "Kartenzahlung 26.11. Musterlingen", ""),
            ("28.11.2026", -3995, "Papeterie Klex", 0, "Kartenzahlung 27.11. Musterlingen", ""),
            ("30.11.2026", -500, "", 0, "Kontoführungsgebühr November 2026", ""),
        ],
        &[
            ("01.12.2026", 0, "Verwaltung Lindenhof AG", 1001, "Miete Atelier Dezember LH-2026-12", "LH-2026-12"),
            ("01.12.2026", 98000, "ATELIER LUMIERE SARL", 0, "RE-2026-0044", ""),
            ("02.12.2026", 0, "Seekontor Versicherung AG", 1011, "SV-770-2026 Betriebshaftpflicht", "SV-770-2026"),
            ("07.12.2026", 0, "Bergfunk Netz AG", 1002, "Rechnung BF-88120-12", "BF-88120-12"),
            ("07.12.2026", 0, "Talbahn Regional AG", 1012, "Billett TB-4711-0903", "TB-4711-0903"),
            ("10.12.2026", 49726, "BAECKEREI MORGENKORN AG", 1051, "RE-2026-0045", ""),
            ("10.12.2026", 34592, "BAECKEREI MORGENKORN AG", 1051, "RE-2026-0046", ""),
            ("11.12.2026", 0, "Bildschmiede Software GmbH", 1003, "BS-26-12399", "BS-26-12399"),
            ("14.12.2026", 0, "Schreinerei Tannholz GmbH", 1013, "Rechnung 0815-26", "0815-26"),
            ("15.12.2026", -120000, "Flurina Caprez", 1091, "Privatentnahme Dezember", ""),
            ("16.12.2026", -8514, "LUMEN FONTS SARL", 0, "LF-1209 EUR 90.00", ""),
            ("17.12.2026", 0, "Gemeindewerke Musterlingen AG", 1014, "GM-120-88431", "GM-120-88431"),
            ("18.12.2026", 0, "Akademie Weitblick AG", 1015, "AW-2026-338 Seminar", "AW-2026-338"),
            ("21.12.2026", 0, "NIMBUS HOSTING LTD", 0, "NH-20261218", "NH-20261218"),
        ],
    ],
    bewirtung: include_bytes!("../../demo-assets/bewirtung-ch.jpg"),
    kassenbon: include_bytes!("../../demo-assets/kassenbon-ch.jpg"),
};

fn kulisse(land: Land) -> &'static Kulisse {
    if land == Land::Ch { &CH } else { &AT }
}

/// Bankstelle der erfundenen Konten. Eine QR-IBAN braucht eine Nummer von 30000 bis 31999, 31999 ist die der amtlichen Muster.
fn iban(land: Land, konto: u64, qr: bool) -> String {
    let (bban, zahl) = if land == Land::Ch { (format!("{}{konto:012}", if qr { "31999" } else { "99999" }), "121700") } else { (format!("99999{konto:011}"), "102900") };
    let r = format!("{bban}{zahl}").chars().fold(0u32, |r, c| (r * 10 + c.to_digit(10).unwrap_or(0)) % 97);
    format!("{}{:02}{bban}", land.id(), 98 - r)
}

fn spaced(i: &str) -> String {
    i.chars().collect::<Vec<_>>().chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(" ")
}

fn ort(s: &str) -> (String, String) {
    s.split_once(' ').map(|(a, b)| (a.into(), b.into())).unwrap_or_default()
}

impl Rec {
    fn netto(&self) -> Cents {
        self.items.iter().map(|i| i.1).sum()
    }
    fn brutto(&self) -> Cents {
        self.netto() + money::tax_from_net(self.netto(), Satz::zehntel(self.rate))
    }
    /// Der Zahlteil einer Schweizer Rechnung. Bei der Miete steht eine QR-IBAN, sonst eine normale mit oder ohne Referenz.
    fn zahlteil(&self, k: &Kulisse) -> Option<QrRechnung> {
        if k.land != Land::Ch || self.acct == 0 {
            return None;
        }
        let adr = |name: &str, strasse: &str, o: &str| {
            let (s, nr) = strasse.rsplit_once(' ').unwrap_or((strasse, ""));
            let (plz, ort) = ort(o);
            Adresse { name: name.into(), strasse: s.into(), nr: nr.into(), plz, ort, land: "CH".into() }
        };
        let qr = self.acct % 2 == 1;
        let mut q = QrRechnung {
            iban: iban(k.land, self.acct, qr),
            empfaenger: adr(self.name, self.addr.0, self.addr.1),
            betrag: Some(self.brutto()),
            waehrung: "CHF".into(),
            zahler: Some(adr(k.firma, k.strasse, k.plz_ort)),
            referenz: if qr { qrrechnung::qrr(&format!("{}{}", self.acct, self.number.replace(|c: char| !c.is_ascii_digit(), ""))) } else if self.acct % 4 == 0 { qrrechnung::scor(self.number) } else { None }.unwrap_or_default(),
            mitteilung: format!("Rechnung {}", self.number),
            ..Default::default()
        };
        q.pruefen().is_empty().then_some(q)
    }
}

fn render(k: &Kulisse, r: &Rec) -> Vec<u8> {
    let regeln = k.land.regeln();
    let mut p = Pdf::new();
    let f = if r.style == 1 { Font::Serif } else { Font::Sans };
    let en = r.style == 3;
    let waehrung = if r.waehrung.is_empty() { regeln.waehrung } else { r.waehrung };
    let geld = |c: Cents| if en { format!("{}.{:02} {waehrung}", c / 100, c % 100) } else { k.land.geld(c) };
    let date = |d: &str| format!("{d}{}2026", if en { " " } else { "" });
    let ink = pdf::INK;
    let (l, rt) = (58.0, 540.0);
    let addr = format!("{}, {}", r.addr.0, r.addr.1);
    match r.style {
        0 => {
            p.rect(0.0, 0.0, 595.0, 70.0, r.color);
            p.text(l, 40.0, 19.0, Font::Bold, (1.0, 1.0, 1.0), r.name);
            p.text(l, 56.0, 8.5, f, (0.92, 0.94, 0.96), &addr);
        }
        1 => {
            p.text(l, 50.0, 18.0, f, r.color, r.name);
            p.text(l, 64.0, 9.0, f, pdf::GREY, &addr);
            p.line(l, 72.0, rt, 72.0, 1.2, r.color);
        }
        2 => {
            p.rect(l, 36.0, 26.0, 26.0, r.color);
            p.rect(l + 13.0, 36.0, 13.0, 13.0, (1.0, 1.0, 1.0));
            p.text(l + 36.0, 48.0, 14.0, Font::Bold, ink, r.name);
            p.text(l + 36.0, 61.0, 8.5, f, pdf::GREY, &addr);
        }
        _ => {
            p.right(rt, 48.0, 20.0, Font::Bold, r.color, r.name);
            p.right(rt, 62.0, 8.5, f, pdf::GREY, &addr);
            p.right(rt, 74.0, 8.5, f, pdf::GREY, &format!("VAT ID {}", r.uid));
        }
    }
    for (i, s) in [k.firma, k.inhaber.trim_start_matches("Inhaberin "), k.strasse, k.plz_ort].iter().enumerate() {
        p.text(l, 108.0 + i as f64 * 14.0, 10.5, f, ink, s);
    }
    p.text(l, 192.0, 16.0, if r.style == 1 { Font::Serif } else { Font::Bold }, ink, if en { "Invoice" } else { "Rechnung" });
    let mut facts = vec![(if en { "Invoice number" } else { "Rechnungsnummer" }, r.number.to_string()), (if en { "Invoice date" } else { "Rechnungsdatum" }, date(r.date))];
    if !r.service.is_empty() {
        facts.push(("Leistungsdatum", date(r.service)));
    }
    if !r.uid.is_empty() && !en {
        facts.push(("UID", if k.land == Land::Ch { format!("{} MWST", r.uid) } else { r.uid.into() }));
    }
    for (i, (a, b)) in facts.iter().enumerate() {
        let y = if r.style == 0 { 108.0 } else { 214.0 } + i as f64 * 14.0;
        let x = if r.style == 0 { 350.0 } else { l };
        p.text(x, y, 9.5, f, pdf::GREY, a);
        p.text(x + 105.0, y, 9.5, f, ink, b);
    }
    let mut y = 284.0;
    p.text(l, y, 9.0, Font::Bold, pdf::GREY, if en { "Description" } else { "Beschreibung" });
    p.right(rt, y, 9.0, Font::Bold, pdf::GREY, if en { "Amount" } else if r.rate > 0 { "Preis netto" } else { "Preis" });
    p.line(l, y + 6.0, rt, y + 6.0, 0.8, r.color);
    y += 22.0;
    for (t, c) in r.items {
        p.text(l, y, 10.0, f, ink, t);
        p.right(rt, y, 10.0, f, ink, &geld(*c));
        y += 17.0;
    }
    p.line(l, y - 4.0, rt, y - 4.0, 0.4, pdf::GREY);
    y += 14.0;
    if r.rate > 0 {
        p.text(330.0, y, 10.0, f, ink, "Nettobetrag");
        p.right(rt, y, 10.0, f, ink, &geld(r.netto()));
        y += 16.0;
        p.text(330.0, y, 10.0, f, ink, &format!("zzgl. {} % {}", Satz::zehntel(r.rate), if k.land == Land::Ch { "MWST" } else { "USt" }));
        p.right(rt, y, 10.0, f, ink, &geld(r.brutto() - r.netto()));
        y += 19.0;
    }
    p.text(330.0, y, 11.5, Font::Bold, ink, if en { "Total due" } else { "Rechnungsbetrag" });
    p.right(rt, y, 11.5, Font::Bold, ink, &geld(r.brutto()));
    y += 34.0;
    let zahlteil = r.zahlteil(k);
    let hinweis = if en { "Fictional sample document" } else { "Frei erfundener Beispielbeleg" };
    for s in [r.note, r.terms, if zahlteil.is_some() { hinweis } else { "" }].iter().filter(|s| !s.is_empty()) {
        p.text(l, y, 9.5, f, ink, s);
        y += 15.0;
    }
    match zahlteil {
        Some(q) => qrrechnung::zeichnen(&mut p, &q),
        None => {
            p.line(l, 770.0, rt, 770.0, 0.4, pdf::GREY);
            if r.acct > 0 {
                p.text(l, 784.0, 8.0, f, pdf::GREY, &format!("Demobank · IBAN {}", spaced(&iban(k.land, r.acct, false))));
            }
            p.text(l, 797.0, 7.5, f, pdf::GREY, hinweis);
        }
    }
    p.finish()
}

fn alle(k: &Kulisse) -> impl Iterator<Item = &Rec> {
    k.gebucht.iter().chain(k.eingang).chain(k.beispiele)
}

/// Betrag einer Bankzeile, bei Belegen aus dem Beleg
fn betrag(k: &Kulisse, z: &Zahlung) -> Cents {
    if z.1 != 0 { z.1 } else { -alle(k).find(|r| r.number == z.5).map_or(0, Rec::brutto) }
}

fn csv(k: &Kulisse, list: &[Zahlung]) -> String {
    let w = k.land.regeln().waehrung;
    let mut s = String::from("Buchungstag;Wertstellung;Name Zahlungsbeteiligter;IBAN Zahlungsbeteiligter;Verwendungszweck;Betrag;Währung\r\n");
    for z in list {
        let b = betrag(k, z);
        let b = if k.land == Land::Ch { format!("{}{}.{:02}", if b < 0 { "-" } else { "" }, b.abs() / 100, b.abs() % 100) } else { money::fmt(b) };
        s.push_str(&format!("{0};{0};{1};{2};{3};{b};{w}\r\n", z.0, z.2, if z.3 == 0 { String::new() } else { iban(k.land, z.3, false) }, z.4));
    }
    s
}

/// Kontoauszug als camt.053. In der Schweiz tragen Eingänge die QR-Referenz der eigenen Rechnung.
fn camt(k: &Kulisse, list: &[Zahlung], name: &str) -> String {
    let iso = |d: &str| format!("{}-{}-{}", &d[6..], &d[3..5], &d[..2]);
    let w = k.land.regeln().waehrung;
    let mut s = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:camt.053.001.08\"><BkToCstmrStmt><GrpHdr><MsgId>DEMO-{name}</MsgId><CreDtTm>2026-12-22T06:00:00</CreDtTm></GrpHdr><Stmt><Id>DEMO-{name}</Id><Acct><Id><IBAN>{}</IBAN></Id><Ccy>{w}</Ccy></Acct>\n", iban(k.land, 1_234_567, false));
    for z in list {
        let b = betrag(k, z);
        let who = if b < 0 { "Cdtr" } else { "Dbtr" };
        let acct = if z.3 > 0 { format!("<{who}Acct><Id><IBAN>{}</IBAN></Id></{who}Acct>", iban(k.land, z.3, false)) } else { String::new() };
        let mut zweck = format!("<Ustrd>{}</Ustrd>", z.4);
        if k.land == Land::Ch && b > 0 && z.3 > 0 {
            let nummer: String = z.4.chars().take(12).collect();
            zweck.push_str(&format!("<Strd><CdtrRefInf><Tp><CdOrPrtry><Prtry>QRR</Prtry></CdOrPrtry></Tp><Ref>{}</Ref></CdtrRefInf></Strd>", qrrechnung::qrr(&nummer).unwrap_or_default()));
        }
        let (tag, art, wer) = (iso(z.0), if b < 0 { "DBIT" } else { "CRDT" }, z.2);
        let summe = format!("{}.{:02}", b.abs() / 100, b.abs() % 100);
        s.push_str(&format!("<Ntry><Amt Ccy=\"{w}\">{summe}</Amt><CdtDbtInd>{art}</CdtDbtInd><Sts><Cd>BOOK</Cd></Sts><BookgDt><Dt>{tag}</Dt></BookgDt><ValDt><Dt>{tag}</Dt></ValDt><NtryDtls><TxDtls><RltdPties><{who}><Pty><Nm>{wer}</Nm></Pty></{who}>{acct}</RltdPties><RmtInf>{zweck}</RmtInf></TxDtls></NtryDtls></Ntry>\n"));
    }
    s.push_str("</Stmt></BkToCstmrStmt></Document>\n");
    s
}

/// Beispieldateien, die sich in die App ziehen lassen
pub fn sample_files(land: Land) -> Vec<(String, Vec<u8>)> {
    let k = kulisse(land);
    let mut v: Vec<(String, Vec<u8>)> = k.beispiele.iter().map(|r| (r.file.to_string(), render(k, r))).collect();
    v.push(("Beleg Kassenbon Foto.jpg".into(), k.kassenbon.to_vec()));
    v.push(("Kontoauszug Dezember CAMT053.xml".into(), camt(k, k.auszuege[2], "2026-12").into_bytes()));
    v.push(("Kontoauszug Dezember.csv".into(), csv(k, k.auszuege[2]).into_bytes()));
    v
}

fn import_rec(c: &Connection, co: &Company, rec: &dyn Recognizer, k: &Kulisse, r: &Rec) -> Res<i64> {
    let bytes = render(k, r);
    let mut an = rec.analyze(&bytes, "application/pdf")?;
    // Den Inhalt des Codes kennt die App hier schon. Ihn aus dem Bild zu lesen, dauerte bei allen Belegen zusammen zu lang.
    an.codes = r.zahlteil(k).map(|q| q.inhalt()).into_iter().collect();
    let d = documents::import(c, co, r.file, "application/pdf", &bytes, &an, Some("eingang"))?;
    d["id"].as_i64().ok_or_else(|| "Demo-Beleg fehlt.".into())
}

pub fn seed(c: &Connection, rec: &dyn Recognizer, land: Land) -> Res<i64> {
    let (k, ch) = (kulisse(land), land == Land::Ch);
    let regeln = land.regeln();
    let (plz, stadt) = ort(k.plz_ort);
    let id = workspace::create_company(c, &json!({
        "land": land.id(), "name": k.firma, "owner": k.inhaber, "legal_form": "Einzelunternehmen", "street": k.strasse, "zip": plz, "city": stadt,
        "tax_no": if ch { "" } else { "99 999/9999" }, "vat_id": if ch { "CHE-999.999.140" } else { "ATU99999145" }, "email": "hallo@demo-firma.example", "phone": "000 000 00 00",
        // Auf Schweizer Rechnungen steht die QR-IBAN, das Bankkonto selbst hat eine normale
        "iban": iban(land, 1_234_567, ch), "bank_name": "Demobank", "invoice_next": 41, "vat_method": regeln.vorgabe_methode, "vat_period": if ch { "quartal" } else { "monat" },
    }))?;
    exec(c, "UPDATE companies SET is_demo=1 WHERE id=?", params![id])?;
    let co = db::company(c, id)?;
    let bank = matching::save_bank(c, &co, &json!({ "name": "Geschäftskonto", "iban": iban(land, 1_234_567, false), "opening": 845000, "opening_date": "2026-10-01" }))?;

    let kunden: [(&str, &str, &str, &str, &str, u64, &str); 4] = if ch {
        [
            ("Bäckerei Morgenkorn AG", "Mühlestrasse 18", "9999 Musterlingen", "CH", "CHE-999.999.157", 1051, "buero@morgenkorn.example"),
            ("Kaltenbach Maschinenbau AG", "Industriering 40", "9992 Beispieltal", "CH", "CHE-999.999.163", 1052, "rechnung@kaltenbach.example"),
            ("Dorfmuseum am Bach", "Bachweg 1", "9999 Musterlingen", "CH", "", 1053, "verwaltung@museum-am-bach.example"),
            ("Atelier Lumière SARL", "8 rue Imaginaire", "69000 Lyon", "FR", "FR99999999999", 0, "bonjour@atelier-lumiere.example"),
        ]
    } else {
        [
            ("Bäckerei Morgenkorn GmbH", "Mühlgasse 18", "9999 Musterdorf", "AT", "ATU99999154", 1051, "buero@morgenkorn.example"),
            ("Kaltenbach Maschinenbau GmbH", "Industriering 40", "9992 Beispieltal", "AT", "ATU99999163", 1052, "rechnung@kaltenbach.example"),
            ("Dorfmuseum am Bach", "Bachweg 1", "9999 Musterdorf", "AT", "", 1053, "verwaltung@museum-am-bach.example"),
            ("Atelier Lumière SARL", "8 rue Imaginaire", "69000 Lyon", "FR", "FR99999999999", 0, "bonjour@atelier-lumiere.example"),
        ]
    };
    let mut customers = vec![];
    for (name, street, o, country, vat, acct, email) in kunden {
        let (zip, city) = ort(o);
        customers.push(workspace::save_contact(c, &co, &json!({ "name": name, "is_customer": true, "street": street, "zip": zip, "city": city, "country": country, "vat_id": vat, "iban": if acct == 0 { String::new() } else { iban(land, acct, false) }, "email": email }))?);
    }
    let make = |kind: &str, cust: usize, date: &str, days: i64, mode: &str, items: Value| -> Res<i64> {
        let angebot = kind == "angebot";
        invoices::save(c, &co, &json!({ "kind": kind, "contact_id": customers[cust], "date": date, "service_date": date, "due_date": db::add_days(date, days), "tax_mode": mode, "items": items,
            "intro": if angebot { "vielen Dank für Ihre Anfrage. Gern biete ich Ihnen an:" } else { "vielen Dank für den Auftrag und die gute Zusammenarbeit. Ich berechne folgende Leistungen:" },
            "outro": if angebot { "Ich freue mich auf Ihre Rückmeldung." } else { "Bitte überweisen Sie den Betrag bis zum angegebenen Datum. Vielen Dank!" } }))
    };
    let (voll, buch) = if ch { (Satz::zehntel(81), Satz::zehntel(26)) } else { (Satz::zehntel(200), Satz::zehntel(100)) };
    let item = |t: &str, qty: i64, unit: &str, price: i64, rate: Satz| json!({ "text": t, "qty": qty, "unit": unit, "price": price, "rate": rate });
    for (cust, date, days, mode, items) in [
        (0, "2026-10-08", 14, "regel", json!([item("Markenauftritt: Konzept und Wortmarke", 24000, "Std.", 8000, voll), item("Geschäftsausstattung, Reinzeichnung", 1000, "pauschal", 48000, voll)])),
        (1, "2026-10-21", 14, "regel", json!([item("Imagebroschüre, 16 Seiten, Gestaltung und Satz", 1000, "pauschal", 320000, voll)])),
        (2, "2026-11-05", 21, "regel", json!([item("Ausstellungsgrafik „Leben am Bach“", 1000, "pauschal", 185000, voll)])),
        (3, "2026-11-16", 21, if ch { "ausland" } else { "eudl" }, json!([item("Illustrationen für Webauftritt", 7000, "Stück", 14000, Satz::NULL)])),
        (0, "2026-11-24", 21, "regel", json!([item("Etiketten Winterbrot, Entwurf und Druckdaten", 1000, "pauschal", 46000, voll)])),
        (0, "2026-12-02", 14, "regel", json!([item("Produktfotos bearbeiten", 4000, "Std.", 8000, voll)])),
        (1, "2026-12-04", 14, "regel", json!([item("Messestand: Grafik für 6 Wandelemente", 6000, "Stück", 62500, voll), item("Abstimmung vor Ort", 5000, "Std.", 8000, voll)])),
        (2, "2026-12-15", 21, "regel", json!([item("Bildband „Leben am Bach“, gedruckt", 30000, "Stück", 2000, buch)])),
    ] {
        let i = make("rechnung", cust, date, days, mode, items)?;
        invoices::issue(c, &co, rec, i)?;
    }
    make("rechnung", 1, "2026-12-21", 14, "regel", json!([item("Produktkatalog 2027, Konzeptphase", 1000, "pauschal", 150000, voll)]))?;
    let offer = make("angebot", 2, "2026-12-16", 30, "regel", json!([item("Leitsystem Erdgeschoss, Konzept", 1000, "pauschal", 240000, voll), item("Umsetzung je Schild", 12000, "Stück", 6500, voll)]))?;
    invoices::issue(c, &co, rec, offer)?;

    for r in k.gebucht {
        let d = import_rec(c, &co, rec, k, r)?;
        documents::confirm(c, &co, d).map_err(|e| format!("{}: {e}", r.file))?;
    }
    // In der Schweiz liefern Banken den Auszug als camt.053 mit Referenz, in Österreich laden viele eine CSV-Datei
    let auszug = |n: usize, monat: &str, name: &str| if ch { (format!("Kontoauszug {name}.xml"), camt(k, k.auszuege[n], monat)) } else { (format!("Kontoauszug {name}.csv"), csv(k, k.auszuege[n])) };
    for (n, monat, name, bis) in [(0, "2026-10", "Oktober", "2026-10-31"), (1, "2026-11", "November", "2026-11-10")] {
        let (datei, inhalt) = auszug(n, monat, name);
        bank_import::import(c, &co, bank, &datei, inhalt.as_bytes(), None)?;
        book_open(c, &co, bis)?;
    }
    workspace::lock(c, &co, "2026-10-31")?;

    for r in k.eingang {
        import_rec(c, &co, rec, k, r)?;
    }
    // Ein Foto zeigt die Texterkennung, siehe `demo::seed`
    if let Ok(an) = rec.analyze(k.bewirtung, "image/jpeg") {
        documents::import(c, &co, "Foto Bewirtung.jpg", "image/jpeg", k.bewirtung, &an, Some("eingang"))?;
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::iban_ok;

    #[test]
    fn demodaten_sind_in_sich_stimmig() {
        for k in [&AT, &CH] {
            let land = k.land;
            let w = land.regeln().waehrung;
            assert!(iban_ok(&iban(land, 1_234_567, false)) && iban_ok(&iban(land, 1_001, true)));
            assert_eq!(qrrechnung::ist_qr_iban(&iban(land, 1_001, true)), land == Land::Ch);
            let dez = k.auszuege[2];
            let t = bank_import::read_camt(&camt(k, dez, "2026-12"), w).unwrap();
            let tab = bank_import::read_table(&csv(k, dez)).unwrap();
            let (list, bad) = bank_import::from_table(&tab, &bank_import::detect(&tab.header));
            assert_eq!((bad, t.txs.len(), list.len()), (0, dez.len(), dez.len()));
            for (a, b) in list.iter().zip(&t.txs) {
                // Im camt.053 steht hinter dem Text noch die Referenz
                assert_eq!((a.amount, &a.date, &a.name), (b.amount, &b.date, &b.name));
                assert!(b.purpose.starts_with(&a.purpose) && b.reference.is_empty() == (land == Land::At || b.amount < 0 || b.iban.is_empty()), "{} {}", b.purpose, b.reference);
            }
            for z in k.auszuege.iter().flat_map(|l| l.iter()) {
                assert_ne!(betrag(k, z), 0, "{}", z.4);
            }
            let mut arten = std::collections::BTreeSet::new();
            for r in alle(k) {
                // Jeder Beleg kommt in einem Auszug vor
                assert!(r.number == "GB-5521" || r.number == "LF-1209" || k.auszuege.iter().flat_map(|l| l.iter()).any(|z| z.5 == r.number), "{}", r.number);
                assert!(r.uid.is_empty() || crate::land::uid::ordnen(r.uid).is_ok(), "{} {}", r.name, r.uid);
                assert_eq!(r.zahlteil(k).is_some(), land == Land::Ch && r.acct > 0, "{}", r.number);
                arten.extend(r.zahlteil(k).map(|q| q.referenz.chars().take(2).collect::<String>().replace(|c: char| c.is_ascii_digit(), "")));
            }
            // QR-Referenz, Creditor Reference und ohne Referenz kommen alle vor
            assert!(land == Land::At && arten.is_empty() || arten.len() == 2, "{arten:?}");
        }
        // Von Hand: 2 % Skonto auf 374,40 und auf 337.27
        let b = |k: &Kulisse| alle(k).find(|r| r.number == "GB-5521").unwrap().brutto();
        assert_eq!((b(&AT), b(&AT) - 749, b(&CH), b(&CH) - 675), (37_440, 36_691, 33_727, 33_052));
    }
}
