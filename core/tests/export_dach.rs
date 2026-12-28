//! Buchungen als Tabelle und Umstieg in Österreich und der Schweiz. Namen und Nummern sind erfunden, jeder Betrag ist von Hand gerechnet.
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use bp_core::{
    api::App,
    extract::{Analysis, PageImage, Recognizer},
    tabelle,
};
use serde_json::{json, Value};

struct Leer;
impl Recognizer for Leer {
    fn analyze(&self, _: &[u8], _: &str) -> Result<Analysis, String> {
        Ok(Analysis { pages: vec![PageImage { mime: "image/png".into(), width: 10, height: 14, bytes: vec![1] }], page_count: 1, method: "Test".into(), ..Default::default() })
    }
}

struct T {
    app: App,
    co: i64,
}
impl T {
    fn neu(land: &str) -> T {
        let app = App::open(None, Box::new(Leer)).unwrap();
        let co = app.call("company.create", &json!({ "name": "Umzugswerk", "land": land })).unwrap()["id"].as_i64().unwrap();
        T { app, co }
    }
    fn versuch(&self, m: &str, mut p: Value) -> Result<Value, String> {
        p["company"] = json!(self.co);
        self.app.call(m, &p)
    }
    fn call(&self, m: &str, p: Value) -> Value {
        self.versuch(m, p).unwrap_or_else(|e| panic!("{m}: {e}"))
    }
    /// Vorschau und Übernahme müssen dasselbe sagen
    fn nimm(&self, kind: &str, name: &str, data: &[u8], extra: Value) -> Value {
        let mut p = json!({ "kind": kind, "name": name, "b64": B64.encode(data) });
        extra.as_object().unwrap().iter().for_each(|(k, v)| p[k] = v.clone());
        let v = self.call("umstieg.preview", p.clone());
        let r = self.versuch("umstieg.import", p).unwrap_or_else(|e| panic!("{e}\n{:#}", v["issues"]));
        for k in ["count", "errors", "debit", "credit"] {
            assert_eq!(v[k], r[k], "{k}");
        }
        r
    }
    fn susa(&self) -> Value {
        self.call("report", json!({ "id": "susa", "from": "2026-01-01", "to": "2026-12-31" }))["rows"].clone()
    }
    fn saldo(&self, konto: &str) -> i64 {
        self.call("report", json!({ "id": "konto", "account": konto, "from": "2025-01-01", "to": "2026-12-31" }))["meta"]["balance"].as_i64().unwrap()
    }
    fn datei(&self, format: &str) -> (String, Vec<u8>) {
        let f = self.call("buchungsliste.export", json!({ "from": "2026-01-01", "to": "2026-12-31", "locked_only": false, "format": format }));
        (f["name"].as_str().unwrap().into(), B64.decode(f["b64"].as_str().unwrap()).unwrap())
    }
}

/// Rechnungen, Zahlungen, Auslandsleistung, Einfuhrsteuer und Bargeld aus einer Tabelle, je Land mit seinen Konten und Schlüsseln
const AT: &str = "Datum;Konto;Gegenkonto;Betrag;Soll/Haben-Kennzeichen;Steuerschlüssel;Belegnummer;Buchungstext
02.03.2026;7600;70001;120,00;S;AVST20;E-1;Papier
03.03.2026;4000;10001;1.200,00;H;AUST20;A-1;Gestaltung
05.03.2026;10001;2800;1.200,00;H;;A-1;Zahlung A-1
06.03.2026;7600;70002;50,00;S;ARC20;E-2;Dienst aus dem Ausland
07.03.2026;4010;2700;110,00;H;AUST10;K-1;=1+1 Buch bar verkauft
";
const CH: &str = "Datum;Konto;Gegenkonto;Betrag;Soll/Haben-Kennzeichen;Steuerschlüssel;Belegnummer;Buchungstext
02.03.2026;6500;70001;108.10;S;CVST81I;E-1;Papier
03.03.2026;3400;10001;1’081.00;H;CUST81;A-1;Gestaltung
05.03.2026;10001;1020;1’081.00;H;;A-1;Zahlung A-1
06.03.2026;6570;70002;100.00;S;CBZ81I;E-2;Dienst aus dem Ausland
07.03.2026;1171;1000;40.50;S;CEINI;Z-1;=1+1 Einfuhrsteuer laut Zoll
";

fn befuellt(land: &str) -> T {
    let t = T::neu(land);
    let r = t.nimm("buchungen", "alt.csv", if land == "AT" { AT } else { CH }.as_bytes(), json!({}));
    assert_eq!((r["count"].as_i64(), r["errors"].as_i64()), (Some(5), Some(0)), "{land}: {:#}", r["issues"]);
    t
}

#[test]
fn liste_nennt_land_waehrung_konten_steuer_und_beleg() {
    for (land, erwartet) in [
        ("AT", ["7600;;70001;S;120,00;EUR;AVST20;20,0;20,00;AT", "4000;;10001;H;1200,00;EUR;AUST20;20,0;200,00;AT", "2800;;10001;S;1200,00;EUR;OHNE;0,0;0,00;AT", "7600;;70002;S;50,00;EUR;ARC20;20,0;10,00;AT", "4010;;2700;H;110,00;EUR;AUST10;10,0;10,00;AT"]),
        ("CH", ["6500;;70001;S;108.10;CHF;CVST81I;8.1;8.10;CH", "3400;;10001;H;1081.00;CHF;CUST81;8.1;81.00;CH", "1020;;10001;S;1081.00;CHF;OHNE;0.0;0.00;CH", "6570;;70002;S;100.00;CHF;CBZ81I;8.1;8.10;CH", "1171;;1000;S;40.50;CHF;CEINI;0.0;40.50;CH"]),
    ] {
        let t = befuellt(land);
        let v = t.call("buchungsliste.preview", json!({ "from": "2026-01-01", "to": "2026-12-31", "locked_only": false }));
        assert_eq!((v["checked"].as_bool(), v["count"].as_i64()), (Some(true), Some(5)), "{v:#}");
        assert!(v["warnings"][0].as_str().unwrap().contains("noch nicht festgeschrieben"));
        let (name, bytes) = t.datei("csv");
        assert_eq!(name, format!("Buchungen_{land}_20260101_20261231.csv"));
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "Kennung für Excel");
        let text = String::from_utf8(bytes.clone()).unwrap();
        let tab = tabelle::read(&bytes, "").unwrap().rows;
        assert_eq!(tab[0].join(";"), "Buchungsnummer;Datum;Belegnummer;Buchungstext;Konto;Kontobezeichnung;Gegenkonto;Bezeichnung Gegenkonto;Soll/Haben-Kennzeichen;Betrag;Währung;Steuerschlüssel;Steuerbezeichnung;Steuersatz in %;Steuerbetrag;Land;Art;Belegdatei;Festgeschrieben");
        let mut zeilen: Vec<&Vec<String>> = tab[1..].iter().collect();
        zeilen.sort_by_key(|r| r[1].clone());
        // Bei der Zahlung steht der Kunde als Gegenkonto: Bank im Soll an Kunde. Das ist dieselbe Buchung wie in der Quelle.
        for (r, soll) in zeilen.iter().zip(erwartet) {
            assert!(!r[5].is_empty() && !r[7].is_empty(), "Kontobezeichnungen: {r:?}");
            assert_eq!([&r[4], "", &r[6], &r[8], &r[9], &r[10], &r[11], &r[13], &r[14], &r[15]].join(";"), soll);
        }
        // Ein Text aus einem Beleg darf in der Tabelle nicht als Formel starten
        assert!(text.contains("\"'=1+1 ") && !text.contains("\"=1+1"));
        // Excel: dieselben Werte, Beträge als Zahl und Tage als Datum
        let (name, bytes) = t.datei("xlsx");
        assert!(name.ends_with(".xlsx"));
        let x = tabelle::read(&bytes, "").unwrap();
        assert_eq!((x.sheets, x.rows.len()), (vec!["Buchungen".to_string()], 6));
        for (a, b) in tab[1..].iter().zip(&x.rows[1..]) {
            assert_eq!((&a[4], &a[6], &a[11], &a[15]), (&b[4], &b[6], &b[11], &b[15]));
            assert_eq!(bp_core::money::parse(&a[9]), bp_core::money::parse(&b[9]));
            assert_eq!(tabelle::date(&a[1]), tabelle::date(&b[1]));
        }
        // Nur festgeschriebene Buchungen: hier noch keine
        let leer = t.versuch("buchungsliste.export", json!({ "from": "2026-01-01", "to": "2026-12-31", "locked_only": true })).unwrap_err();
        assert!(leer.contains("keine Buchungen"));
    }
}

#[test]
fn gesicherte_liste_laesst_sich_wieder_einlesen() {
    for land in ["AT", "CH"] {
        let t = befuellt(land);
        for format in ["csv", "xlsx"] {
            let (name, bytes) = t.datei(format);
            let neu = T::neu(land);
            // Ohne Angabe, was darin steckt: Die Überschriften reichen
            let r = neu.nimm("", &name, &bytes, json!({}));
            assert_eq!((r["kind"].as_str(), r["count"].as_i64(), r["errors"].as_i64()), (Some("buchungen"), Some(5), Some(0)), "{land} {format}: {:#}", r["issues"]);
            assert_eq!(neu.susa(), t.susa(), "{land} {format}");
        }
        // Dieselbe Datei gehört nicht in eine Firma aus einem anderen Land
        let (name, bytes) = t.datei("csv");
        for anderes in ["DE", "AT", "CH"].iter().filter(|x| **x != land) {
            let f = T::neu(anderes);
            let e = f.versuch("umstieg.import", json!({ "kind": "buchungen", "name": name, "b64": B64.encode(&bytes) }));
            assert!(e.is_err(), "{land} nach {anderes}");
        }
    }
}

#[test]
fn deutsche_firmen_bleiben_beim_datev_stapel() {
    let t = T::neu("DE");
    assert!(t.versuch("buchungsliste.preview", json!({ "from": "2026-01-01", "to": "2026-12-31" })).unwrap_err().contains("nur für Firmen in Österreich und in der Schweiz"));
}

#[test]
fn umstieg_mit_kontakten_salden_und_offenen_posten() {
    // Offene Kundenrechnung: AT 240,00 mit 20 % = 40,00 Steuer. CH 216.20 mit 8,1 % = 16.20 Steuer.
    for (land, salden, summe, posten, forderung, uid, plz, ort) in [
        ("AT", "Konto;Bezeichnung;Saldo Soll;Saldo Haben\n2800;Bank;5.000,00;\n0660;Geräte;1.500,00;\n9600;Privatkonto;;6.500,00\n", 650_000, "Kunde;Art;Rechnungsnummer;Rechnungsdatum;Offener Betrag;Steuersatz\nMusterbau GmbH;Kunde;R-7;15.12.2025;240,00;20\n", 24_000, "ATU10223006", "9999", "Musterdorf"),
        ("CH", "Konto;Bezeichnung;Saldo Soll;Saldo Haben\n1020;Bank;5’000.00;\n1520;Geräte;1’500.00;\n2800;Eigenkapital;;6’500.00\n", 650_000, "Kunde;Art;Rechnungsnummer;Rechnungsdatum;Offener Betrag;Steuersatz\nMusterbau GmbH;Kunde;R-7;15.12.2025;216.20;8,1\n", 21_620, "CHE-109.322.551", "9999", "Musterlingen"),
    ] {
        let t = T::neu(land);
        let kontakte = format!("Firma;Art;Straße;PLZ;Ort;Land;UID\nMusterbau GmbH;Kunde;Bauweg 1;{plz};{ort};;{uid}\nPapier Muster;Lieferant;Papierweg 2;{plz};{ort};;\n");
        let r = t.nimm("", "kontakte.csv", kontakte.as_bytes(), json!({}));
        assert_eq!((r["kind"].as_str(), r["count"].as_i64()), (Some("kontakte"), Some(2)), "{land}: {:#}", r["issues"]);
        let k = t.call("contact.list", json!({}));
        let k = k.as_array().unwrap().iter().find(|k| k["name"] == "Musterbau GmbH").unwrap().clone();
        assert_eq!((k["country"].as_str(), k["vat_id"].as_str()), (Some(land), Some(uid)), "Land und Nummer der Firma");

        let r = t.nimm("anfangsbestaende", "salden.csv", salden.as_bytes(), json!({ "date": "2025-12-31" }));
        assert_eq!((r["count"].as_i64(), r["debit"].as_i64(), r["credit"].as_i64()), (Some(3), Some(summe), Some(summe)), "{land}: {:#}", r["issues"]);
        assert_eq!(t.saldo(if land == "AT" { "2800" } else { "1020" }), 500_000, "{land}");

        let r = t.nimm("", "posten.csv", posten.as_bytes(), json!({}));
        assert_eq!((r["kind"].as_str(), r["count"].as_i64(), r["debit"].as_i64()), (Some("posten"), Some(1), Some(forderung)), "{land}: {:#}", r["issues"]);
        let op = t.call("report", json!({ "id": "op", "from": "2025-01-01", "to": "2026-12-31" }));
        assert!(op["rows"].to_string().contains("Musterbau") && op["rows"].to_string().contains(&forderung.to_string()), "{op:#}");

        // Eine DATEV-Datei nennt den Grund und den Weg, der hier geht
        let e = t.versuch("umstieg.preview", json!({ "kind": "", "name": "EXTF.csv", "b64": B64.encode("\"EXTF\";700;21;\"Buchungsstapel\";13\n") })).unwrap_err();
        assert!(e.contains("DATEV") && e.contains("CSV oder Excel") && e.contains(if land == "AT" { "in Österreich" } else { "in der Schweiz" }), "{e}");
    }
}
