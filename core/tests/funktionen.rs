#![allow(dead_code, unused_imports)]
//! Zusatzfunktionen: E-Rechnung, wiederkehrende Rechnungen, Zahlungsdatei, Kasse, Planung, Abschluss, Belegordner und Sicherung.
//! Die Texterkennung ist hier ein Ersatz, der Textzeilen direkt aus der Datei liest. So bleibt jeder Fall klein und nachvollziehbar.
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use bp_core::{
    api::App,
    db,
    extract::{Analysis, PageImage, Recognizer, TextLine},
};
use serde_json::{json, Value};

/// Zeilen der Form `x|y|Text` nach dem PDF-Kennzeichen. Echte PDF-Dateien (eigene Rechnungen) bleiben ohne Text.
struct Zeilen;
impl Recognizer for Zeilen {
    fn analyze(&self, bytes: &[u8], _: &str) -> Result<Analysis, String> {
        let text = String::from_utf8_lossy(bytes);
        let lines = match text.strip_prefix("%PDF-TEST\n") {
            Some(t) => t
                .lines()
                .map(|l| {
                    let p: Vec<&str> = l.splitn(3, '|').collect();
                    TextLine { page: 0, x: p[0].parse().unwrap(), y: p[1].parse().unwrap(), w: 0.01 * p[2].chars().count() as f64, h: 0.015, text: p[2].into() }
                })
                .collect(),
            None => vec![],
        };
        Ok(Analysis { pages: vec![PageImage { mime: "image/png".into(), width: 10, height: 14, bytes: vec![1] }], page_count: 1, lines, method: "Test".into(), ..Default::default() })
    }
}

struct T {
    app: App,
    co: i64,
}

impl T {
    fn new(extra: Value) -> T {
        let app = App::open(None, Box::new(Zeilen)).unwrap();
        let mut p = json!({ "name": "Prüfwerk", "chart": "SKR03", "street": "Weg 1", "zip": "12345", "city": "Musterstadt", "tax_no": "99/815/00000" });
        for (k, v) in extra.as_object().unwrap() {
            p[k] = v.clone();
        }
        let co = app.call("company.create", &p).unwrap()["id"].as_i64().unwrap();
        let t = T { app, co };
        t.call("bank.save", json!({ "name": "Konto", "opening": 1_000_000, "opening_date": "2026-01-01" }));
        t
    }
    fn try_call(&self, m: &str, mut p: Value) -> Result<Value, String> {
        p["company"] = json!(self.co);
        self.app.call(m, &p)
    }
    fn call(&self, m: &str, p: Value) -> Value {
        self.try_call(m, p).unwrap_or_else(|e| panic!("{m}: {e}"))
    }
    fn bank(&self) -> Value {
        self.call("bank.list", json!({}))[0]["id"].clone()
    }
    fn beleg(&self, lines: &[&str]) -> Value {
        let text = format!("%PDF-TEST\n{}", lines.iter().enumerate().map(|(i, l)| format!("0.1|{:.3}|{l}", 0.05 + i as f64 * 0.03)).collect::<Vec<_>>().join("\n"));
        let r = self.call("doc.import", json!({ "name": "beleg.pdf", "b64": B64.encode(text), "direction": "eingang" }));
        assert_eq!(r["duplicate"], false);
        self.call("doc.get", json!({ "id": r["id"] }))
    }
    fn patch(&self, d: &Value, p: Value) -> Value {
        self.call("doc.update", json!({ "id": d["id"], "patch": p }))
    }
    fn umsatz(&self, date: &str, amount: &str, name: &str, purpose: &str) -> Value {
        let csv = format!("Buchungstag;Name;IBAN;Verwendungszweck;Betrag\n{date};{name};;{purpose};{amount}\n");
        self.call("tx.import", json!({ "bank_id": self.bank(), "name": "a.csv", "b64": B64.encode(csv) }))
    }
    fn kunde(&self, name: &str, land: &str, ust: &str) -> Value {
        self.call("contact.save", json!({ "name": name, "is_customer": true, "street": "Straße 5", "zip": "54321", "city": "Ort", "country": land, "vat_id": ust }))["id"].clone()
    }
    fn rechnung(&self, kunde: &Value, date: &str, service: &str, mode: &str, net: i64, rate: i64) -> Result<Value, String> {
        let i = self.try_call("invoice.save", json!({ "kind": "rechnung", "contact_id": kunde, "date": date, "service_date": service, "due_date": date, "tax_mode": mode, "items": [{ "text": "Leistung", "qty": 1000, "unit": "", "price": net, "rate": rate }] }))?;
        self.try_call("invoice.issue", json!({ "id": i["id"] }))
    }
    fn report(&self, id: &str, from: &str, to: &str) -> Value {
        self.call("report", json!({ "id": id, "from": from, "to": to }))
    }
    fn grundlage(&self, kz: &str, from: &str, to: &str) -> String {
        self.report("ustva", from, to)["rows"].as_array().unwrap().iter()
            .find(|r| r["cells"][1]["t"].as_str().is_some_and(|s| s.split(" / ").next() == Some(kz)))
            .map(|r| r["cells"][2]["t"].as_str().unwrap().to_string()).unwrap_or_default()
    }
    fn saldo(&self, account: &str) -> i64 {
        self.call("report", json!({ "id": "konto", "account": account, "from": "2026-01-01", "to": "2026-12-31" }))["meta"]["balance"].as_i64().unwrap()
    }
    fn balanced(&self) {
        assert_eq!(self.report("susa", "2026-01-01", "2026-12-31")["meta"]["balanced"], true);
    }
}


const IBAN_A: &str = "DE89370400440532013000";
const IBAN_B: &str = "DE02120300000000202051";

fn firma() -> Value {
    json!({ "legal_form": "Einzelunternehmen", "owner": "Pia Probe", "email": "pia@pruefwerk.example", "phone": "0000 123456", "iban": IBAN_A, "vat_id": "DE123456789" })
}
fn heute(n: i64) -> String {
    db::add_days(&db::today(), n)
}
fn text(v: &Value) -> String {
    String::from_utf8(B64.decode(v["b64"].as_str().unwrap()).unwrap()).unwrap()
}
/// Eine einfache Rechnung in der zweiten Schreibweise (UBL)
fn ubl(number: &str, net: &str, tax: &str, gross: &str) -> String {
    format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2" xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2" xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
<cbc:CustomizationID>urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0</cbc:CustomizationID><cbc:ID>{number}</cbc:ID><cbc:IssueDate>2026-11-03</cbc:IssueDate><cbc:DueDate>2026-11-17</cbc:DueDate><cbc:InvoiceTypeCode>380</cbc:InvoiceTypeCode><cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>
<cac:AccountingSupplierParty><cac:Party><cac:PostalAddress><cbc:StreetName>Hafen 1</cbc:StreetName><cbc:CityName>Kiel</cbc:CityName><cbc:PostalZone>24103</cbc:PostalZone><cac:Country><cbc:IdentificationCode>DE</cbc:IdentificationCode></cac:Country></cac:PostalAddress><cac:PartyTaxScheme><cbc:CompanyID>DE999999999</cbc:CompanyID><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:PartyTaxScheme><cac:PartyLegalEntity><cbc:RegistrationName>Papierwerk Nord GmbH</cbc:RegistrationName></cac:PartyLegalEntity></cac:Party></cac:AccountingSupplierParty>
<cac:AccountingCustomerParty><cac:Party><cac:PartyLegalEntity><cbc:RegistrationName>Prüfwerk</cbc:RegistrationName></cac:PartyLegalEntity></cac:Party></cac:AccountingCustomerParty>
<cac:PaymentMeans><cbc:PaymentMeansCode>58</cbc:PaymentMeansCode><cac:PayeeFinancialAccount><cbc:ID>{IBAN_B}</cbc:ID></cac:PayeeFinancialAccount></cac:PaymentMeans>
<cac:TaxTotal><cbc:TaxAmount currencyID="EUR">{tax}</cbc:TaxAmount><cac:TaxSubtotal><cbc:TaxableAmount currencyID="EUR">{net}</cbc:TaxableAmount><cbc:TaxAmount currencyID="EUR">{tax}</cbc:TaxAmount><cac:TaxCategory><cbc:ID>S</cbc:ID><cbc:Percent>19</cbc:Percent></cac:TaxCategory></cac:TaxSubtotal></cac:TaxTotal>
<cac:LegalMonetaryTotal><cbc:LineExtensionAmount currencyID="EUR">{net}</cbc:LineExtensionAmount><cbc:TaxExclusiveAmount currencyID="EUR">{net}</cbc:TaxExclusiveAmount><cbc:TaxInclusiveAmount currencyID="EUR">{gross}</cbc:TaxInclusiveAmount><cbc:PayableAmount currencyID="EUR">{gross}</cbc:PayableAmount></cac:LegalMonetaryTotal>
<cac:InvoiceLine><cbc:ID>1</cbc:ID><cbc:InvoicedQuantity unitCode="H87">4</cbc:InvoicedQuantity><cbc:LineExtensionAmount currencyID="EUR">{net}</cbc:LineExtensionAmount><cac:Item><cbc:Name>Druckerpapier</cbc:Name><cac:ClassifiedTaxCategory><cbc:ID>S</cbc:ID><cbc:Percent>19</cbc:Percent></cac:ClassifiedTaxCategory></cac:Item><cac:Price><cbc:PriceAmount currencyID="EUR">25</cbc:PriceAmount></cac:Price></cac:InvoiceLine>
</Invoice>"#)
}
impl T {
    fn datei(&self, name: &str, data: &[u8]) -> Value {
        let r = self.call("doc.import", json!({ "name": name, "b64": B64.encode(data) }));
        self.call("doc.get", json!({ "id": r["id"] }))
    }
    /// Gebuchter Lieferantenbeleg mit IBAN
    fn lieferant(&self, number: &str, due: &str) -> i64 {
        let d = self.datei("r.xml", ubl(number, "100.00", "19.00", "119.00").as_bytes());
        self.patch(&d, json!({ "due_date": due }));
        self.call("doc.confirm", json!({ "id": d["id"] }));
        d["id"].as_i64().unwrap()
    }
}

#[test]
fn e_rechnung_lesen_buchen_und_warnen() {
    let t = T::new(json!({}));
    let d = t.datei("rechnung.xml", ubl("PN-7", "100.00", "19.00", "119.00").as_bytes());
    assert_eq!((d["partner"].as_str(), d["number"].as_str(), d["gross"].as_i64(), d["due_date"].as_str(), d["iban"].as_str()), (Some("Papierwerk Nord GmbH"), Some("PN-7"), Some(11900), Some("2026-11-17"), Some(IBAN_B)));
    assert_eq!((d["direction"].as_str(), d["fields"]["einvoice"]["format"].as_str(), d["warnings"].as_array().unwrap().len()), (Some("eingang"), Some("XRechnung"), 0), "{}", d["warnings"]);
    t.call("doc.confirm", json!({ "id": d["id"] }));
    assert_eq!(t.grundlage("66", "2026-11-01", "2026-11-30"), "");
    assert_eq!(t.report("ustva", "2026-11-01", "2026-11-30")["meta"]["input"], 1900);
    // Falsche Summe: Der Beleg kommt an, gilt aber nicht als sicher
    let d = t.datei("falsch.xml", ubl("PN-8", "100.00", "19.00", "120.00").as_bytes());
    assert!(d["warnings"].to_string().contains("ergeben nicht den Gesamtbetrag"), "{}", d["warnings"]);
    assert!(t.try_call("doc.import", json!({ "name": "x.xml", "b64": B64.encode("<html/>") })).unwrap_err().contains("keine E-Rechnung"));
    t.balanced();
}

#[test]
fn zugferd_steckt_im_pdf() {
    use lopdf::{dictionary, Document, Object, Stream};
    let mut p = Document::with_version("1.7");
    let xml = p.add_object(Stream::new(dictionary! { "Type" => "EmbeddedFile" }, ubl("ZF-1", "100.00", "19.00", "119.00").into_bytes()));
    let spec = p.add_object(dictionary! { "Type" => "Filespec", "F" => Object::string_literal("factur-x.xml"), "EF" => dictionary! { "F" => xml } });
    let pages = p.add_object(dictionary! { "Type" => "Pages", "Kids" => Vec::<Object>::new(), "Count" => 0 });
    let root = p.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages, "AF" => vec![spec.into()] });
    p.trailer.set("Root", root);
    let mut data = vec![];
    p.save_to(&mut data).unwrap();
    let t = T::new(json!({}));
    let d = t.datei("zugferd.pdf", &data);
    assert_eq!((d["number"].as_str(), d["gross"].as_i64()), (Some("ZF-1"), Some(11900)));
}

#[test]
fn e_rechnung_schreiben() {
    let t = T::new(json!({ "phone": "" }));
    let k = t.kunde("Kunde GmbH", "DE", "DE111111111");
    let r = t.rechnung(&k, "2026-11-05", "2026-11-04", "regel", 33_333, 19).unwrap();
    assert_eq!((r["einvoice"]["possible"].as_bool(), r["xml_file_id"].is_null()), (Some(true), true));
    let e = t.try_call("invoice.xml", json!({ "id": r["id"] })).unwrap_err();
    assert!(e.contains("Telefonnummer") && e.contains("E-Mail-Adresse des Kunden"), "{e}");
    t.call("company.update", firma());
    t.call("contact.save", json!({ "id": k, "name": "Kunde GmbH", "is_customer": true, "street": "Straße 5", "zip": "54321", "city": "Ort", "country": "DE", "vat_id": "DE111111111", "email": "rechnung@kunde.example", "buyer_ref": "04011000-12345-34" }));
    let x = t.call("invoice.xml", json!({ "id": r["id"] }));
    let xml = text(&x);
    for s in ["xrechnung_3.0", "04011000-12345-34", "<ram:GrandTotalAmount>396.66</ram:GrandTotalAmount>", "<ram:CategoryCode>S</ram:CategoryCode>", "schemeID=\"EM\""] {
        assert!(xml.contains(s), "{s} fehlt");
    }
    // Danach ändert sich die Datei nicht mehr, auch nicht mit neuen Firmendaten
    t.call("company.update", json!({ "phone": "0000 999999" }));
    assert_eq!(text(&t.call("invoice.xml", json!({ "id": r["id"] }))), xml);
    // Storno mit Bezug auf die alte Rechnung
    let r = t.rechnung(&k, "2026-11-06", "2026-11-06", "regel", 10_000, 19).unwrap();
    assert!(r["xml_file_id"].is_i64());
    t.call("invoice.cancel", json!({ "id": r["id"], "date": "2026-11-07" }));
    let s = t.call("invoice.list", json!({})).as_array().unwrap().iter().find(|i| i["kind"] == "storno").unwrap()["id"].clone();
    let xml = text(&t.call("invoice.xml", json!({ "id": s })));
    assert!(xml.contains("<ram:TypeCode>384</ram:TypeCode>") && xml.contains(&format!("<ram:IssuerAssignedID>{}</ram:IssuerAssignedID>", r["number"].as_str().unwrap())) && xml.contains("-119.00"), "{xml}");
    // Außerhalb der EU gibt es keine
    let ch = t.kunde("Alpen AG", "CH", "");
    let r = t.rechnung(&ch, "2026-11-08", "2026-11-08", "drittland", 10_000, 0).unwrap();
    assert_eq!(r["einvoice"]["possible"], false);
}

/// BR-27: Der Einzelpreis einer E-Rechnung darf nicht negativ sein. Rabatt steht dort als negative Menge.
/// Mit XML_ABLAGE=<Ordner> bleiben die Dateien für das Prüfprogramm der KoSIT liegen.
#[test]
fn rabatt_steht_in_der_e_rechnung_als_negative_menge() {
    let t = T::new(firma());
    let k = t.call("contact.save", json!({ "name": "Kunde GmbH", "is_customer": true, "street": "Weg 5", "zip": "54321", "city": "Ort", "country": "DE", "email": "a@b.example" }))["id"].clone();
    let items = json!([{ "text": "Beratung", "qty": 2000, "unit": "Std.", "price": 10_000, "rate": 19 }, { "text": "Rabatt", "qty": 1000, "unit": "", "price": -5_000, "rate": 19 }, { "text": "Rückgabe", "qty": -1500, "unit": "Stk", "price": -2_000, "rate": 19 }]);
    let i = t.call("invoice.save", json!({ "kind": "rechnung", "contact_id": k, "date": "2026-11-05", "service_date": "2026-11-04", "due_date": "2026-11-19", "tax_mode": "regel", "items": items }));
    let r = t.call("invoice.issue", json!({ "id": i["id"] }));
    let pruefe = |id: &Value, name: &str, mengen: [&str; 3], summen: [&str; 3], brutto: &str| {
        let xml = text(&t.call("invoice.xml", json!({ "id": id })));
        assert!(!xml.contains("<ram:ChargeAmount>-"), "{xml}");
        let werte = |tag: &str| xml.split(&format!("<ram:{tag}")).skip(1).map(|p| p.split_once('>').unwrap().1.split('<').next().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(werte("ChargeAmount"), ["100.00", "50.00", "20.00"]);
        assert_eq!(werte("BilledQuantity"), mengen);
        assert_eq!(werte("LineTotalAmount")[..3], summen);
        assert_eq!(werte("GrandTotalAmount"), [brutto]);
        let e = bp_core::einvoice::parse(xml.as_bytes()).unwrap();
        assert!(e.problems().is_empty(), "{:?}", e.problems());
        if let Ok(dir) = std::env::var("XML_ABLAGE") {
            std::fs::write(format!("{dir}/{name}.xml"), xml).unwrap();
        }
    };
    pruefe(&r["id"], "rabatt", ["2", "-1", "1.5"], ["200.00", "-50.00", "30.00"], "214.20");
    // Rechnung und PDF zeigen den Rabatt weiter so, wie er eingegeben wurde
    let g = t.call("invoice.get", json!({ "id": r["id"] }));
    assert_eq!((g["items"][1]["qty"].as_i64(), g["items"][1]["price"].as_i64()), (Some(1000), Some(-5_000)));
    let pdf = B64.decode(t.call("invoice.pdf", json!({ "id": r["id"] }))["b64"].as_str().unwrap()).unwrap();
    let hex: String = "-50,00".bytes().map(|b| format!("{b:02X}")).collect();
    assert!(String::from_utf8_lossy(&pdf).to_uppercase().contains(&hex), "im PDF steht der Einzelpreis mit Minus");
    let s = t.call("invoice.cancel", json!({ "id": r["id"], "date": "2026-11-07" }));
    pruefe(&s["id"], "rabatt-storno", ["-2", "1", "-1.5"], ["-200.00", "50.00", "-30.00"], "-214.20");
}

#[test]
fn e_rechnung_je_steuerfall() {
    for (extra, land, mode, rate, cat, reason) in [
        (json!({}), "FR", "eudl", 0, "AE", "Reverse charge"), (json!({}), "FR", "igl", 0, "K", "Intra-community supply"),
        (json!({ "small_business": true }), "DE", "klein", 0, "E", "19"), (json!({ "vat_exempt": "14" }), "DE", "befreit", 0, "E", "§ 4"),
    ] {
        let mut f = firma();
        for (k, v) in extra.as_object().unwrap() { f[k] = v.clone(); }
        let t = T::new(f);
        let k = t.call("contact.save", json!({ "name": "Kunde", "is_customer": true, "street": "Weg 5", "zip": "54321", "city": "Ort", "country": land, "vat_id": if land == "FR" { "FR12345678901" } else { "" }, "email": "a@b.example" }))["id"].clone();
        let r = t.rechnung(&k, "2026-11-05", "2026-11-04", mode, 10_000, rate).unwrap();
        let xml = text(&t.call("invoice.xml", json!({ "id": r["id"] })));
        assert!(xml.contains(&format!("<ram:CategoryCode>{cat}</ram:CategoryCode>")) && xml.contains(reason), "{mode}: {xml}");
        assert_eq!(xml.contains("ram:ShipToTradeParty"), mode == "igl");
        if let Ok(dir) = std::env::var("XML_ABLAGE") {
            std::fs::write(format!("{dir}/{mode}.xml"), xml).unwrap();
        }
    }
}

#[test]
fn wiederkehrende_rechnungen() {
    let t = T::new(firma());
    let k = t.kunde("Abo Kunde", "DE", "");
    let first = db::add_months(&db::today(), -2, 1);
    let mut p = json!({ "contact_id": k, "label": "Wartung", "tax_mode": "regel", "every": 1, "next_date": first, "items": [{ "text": "Wartung {MONAT} {JAHR}", "qty": 1000, "unit": "", "price": 5000, "rate": 19 }], "auto": false });
    let id = t.call("recurring.save", p.clone())["id"].clone();
    let r = t.call("recurring.run", json!({}));
    assert_eq!((r["drafts"].as_i64(), r["issued"].as_i64()), (Some(3), Some(0)));
    // Ein zweiter Lauf erzeugt nichts doppelt
    assert_eq!(t.call("recurring.run", json!({}))["drafts"], 0);
    let l = t.call("recurring.list", json!({}));
    assert_eq!((l[0]["made"].as_i64(), l[0]["next_date"].as_str().unwrap() > db::today().as_str()), (Some(3), true));
    let inv = t.call("invoice.list", json!({}));
    assert!(inv.as_array().unwrap().iter().all(|i| i["status"] == "entwurf"));
    // Sofort stellen, mit Ende nach zwei Rechnungen
    p["auto"] = json!(true);
    p["end_date"] = json!(db::add_months(&first, 1, 2));
    p["label"] = json!("Hosting");
    t.call("recurring.save", p.clone());
    let r = t.call("recurring.run", json!({}));
    assert_eq!((r["issued"].as_i64(), r["failed"].as_array().unwrap().len()), (Some(2), 0), "{r}");
    // Fehlt eine Pflichtangabe, bleibt ein Entwurf und die Vorlage nennt den Grund
    let kahl = t.call("contact.save", json!({ "name": "Ohne Anschrift", "is_customer": true }))["id"].clone();
    p["contact_id"] = kahl;
    p["next_date"] = json!(db::today());
    p["end_date"] = json!("");
    t.call("recurring.save", p.clone());
    let r = t.call("recurring.run", json!({}));
    assert_eq!((r["issued"].as_i64(), r["drafts"].as_i64(), r["failed"].as_array().unwrap().len()), (Some(0), Some(1), 1), "{r}");
    t.call("recurring.active", json!({ "id": id, "active": false }));
    t.call("recurring.delete", json!({ "id": id }));
    p["every"] = json!(0);
    assert!(t.try_call("recurring.save", p).is_err());
    t.balanced();
}

#[test]
fn zahlungsdatei() {
    let t = T::new(firma());
    let a = t.lieferant("PN-1", &heute(5));
    let bank = t.bank();
    let p = |ids: Value| json!({ "bank_id": bank, "date": heute(1), "ids": ids });
    assert!(t.try_call("sepa.create", p(json!([a]))).unwrap_err().contains("fehlt die IBAN"));
    t.call("bank.save", json!({ "id": bank, "name": "Konto", "iban": IBAN_A, "opening": 1_000_000, "opening_date": "2026-01-01" }));
    let xml = text(&t.call("sepa.create", p(json!([a, a]))));
    for s in ["pain.001.001.09", "<NbOfTxs>1</NbOfTxs>", "<CtrlSum>119.00</CtrlSum>", "<InstdAmt Ccy=\"EUR\">119.00</InstdAmt>", IBAN_B, "<Ustrd>PN-1</Ustrd>"] {
        assert!(xml.contains(s), "{s} fehlt: {xml}");
    }
    if let Ok(dir) = std::env::var("XML_ABLAGE") {
        std::fs::write(format!("{dir}/sepa.xml"), &xml).unwrap();
    }
    // Kein zweites Mal ohne ausdrückliche Bestätigung
    assert!(t.try_call("sepa.create", p(json!([a]))).unwrap_err().contains("schon in einer Zahlungsdatei"));
    let run = t.call("sepa.list", json!({}))["runs"][0]["id"].clone();
    t.call("sepa.discard", json!({ "id": run }));
    t.call("sepa.create", p(json!([a])));
    // Eine abweichende IBAN hält die Zahlung an
    let b = t.lieferant("PN-2", &heute(5));
    let c = t.call("contact.list", json!({ "q": "Papierwerk" }))[0].clone();
    let mut c2 = c.clone();
    c2["iban"] = json!(IBAN_A);
    t.call("contact.save", c2);
    assert!(t.try_call("sepa.create", p(json!([b]))).unwrap_err().contains("weicht die IBAN"));
    assert!(t.try_call("sepa.create", json!({ "bank_id": bank, "date": heute(-1), "ids": [b] })).is_err());
    // Der GiroCode trägt denselben Betrag
    let g = t.call("doc.giro", json!({ "id": b }));
    assert_eq!((g["amount"].as_i64(), g["rows"].as_array().unwrap().len() > 20), (Some(11900), true));
}

#[test]
fn zahlungsdatei_mit_fremden_schriftzeichen() {
    let t = T::new(firma());
    let bank = t.bank();
    t.call("bank.save", json!({ "id": bank, "name": "Konto", "iban": IBAN_A, "opening": 1_000_000, "opening_date": "2026-01-01" }));
    let p = |ids: Value| json!({ "bank_id": bank, "date": heute(1), "ids": ids });
    // Eine gebuchte Rechnung unter anderem Namen, ohne Rechnungsnummer
    let rechnung = |name: &str, number: &str| {
        let d = t.beleg(&["Papierwerk GmbH", &format!("Rechnungsnummer: {}", db::now()), &format!("Notiz {name}"), "Rechnungsdatum: 01.12.2026", "Netto 100,00", "zzgl. 19 % MwSt. 19,00", "Gesamtbetrag 119,00 EUR", &format!("IBAN {IBAN_B}")]);
        let k = t.patch(&d, json!({ "partner": name, "number": number }));
        assert_eq!(k["partner"], name);
        t.call("doc.confirm", json!({ "id": d["id"] }));
        d["id"].clone()
    };
    let a = rechnung("Łódź Ščit s.r.o.", "FV/Ž-7");
    let b = rechnung("日本文化", "");
    let xml = text(&t.call("sepa.create", p(json!([a]))));
    for s in ["<Cdtr><Nm>Lodz Scit s.r.o.</Nm></Cdtr>", "<Ustrd>FV/Z-7</Ustrd>", "<Dbtr><Nm>Pruefwerk</Nm></Dbtr>"] {
        assert!(xml.split_whitespace().collect::<Vec<_>>().join(" ").replace("> <", "><").contains(s), "{s} fehlt: {xml}");
    }
    // Ohne lateinischen Namen entsteht nichts, auch kein Eintrag über eine Datei
    let laeufe = || t.call("sepa.list", json!({}))["runs"].as_array().unwrap().len();
    let m = t.try_call("sepa.create", p(json!([b]))).unwrap_err();
    assert!(m.contains("„日本文化“") && m.contains("lateinische Schreibweise") && m.contains("„Kontakte“"), "{m}");
    assert_eq!(laeufe(), 1);
    let g = t.try_call("doc.giro", json!({ "id": b })).unwrap_err();
    assert!(g.contains("„日本文化“") && g.contains("„Kontakte“"), "{g}");
    assert_eq!(t.call("doc.giro", json!({ "id": a }))["name"], "Lodz Scit s.r.o.");

    // Der genannte Weg hilft: Name beim Kontakt ändern. Der gebuchte Beleg bleibt, wie er war.
    let mut k = t.call("contact.list", json!({ "q": "日本文化" }))[0].clone();
    k["name"] = json!("Nihon Bunka K.K.");
    t.call("contact.save", k);
    let xml = text(&t.call("sepa.create", p(json!([b]))));
    assert!(xml.contains("<Nm>Nihon Bunka K.K.</Nm>") && xml.contains(&format!("<Ustrd>Rechnung vom Beleg {b}</Ustrd>")), "{xml}");
    let g = t.call("doc.giro", json!({ "id": b }));
    assert_eq!((&g["name"], &g["purpose"]), (&json!("Nihon Bunka K.K."), &json!(format!("Rechnung vom Beleg {b}"))));
    assert_eq!(t.call("doc.get", json!({ "id": b }))["partner"], "日本文化");

    // Dasselbe für die eigene Firma
    t.call("company.update", json!({ "name": "Ёлка" }));
    let mut q = p(json!([a]));
    q["again"] = json!(true);
    let m = t.try_call("sepa.create", q).unwrap_err();
    assert!(m.contains("deine Firma „Ёлка“") && m.contains("„Einstellungen“"), "{m}");
    assert_eq!(laeufe(), 2);
}

/// Liest wie `Zeilen`, fällt aber auf Wunsch aus
struct Launisch(std::sync::Arc<std::sync::atomic::AtomicBool>, std::sync::Arc<std::sync::atomic::AtomicUsize>);
impl Recognizer for Launisch {
    fn analyze(&self, bytes: &[u8], mime: &str) -> Result<Analysis, String> {
        self.1.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let an = Zeilen.analyze(bytes, mime)?;
        // Erste Zeile „teil“: eine von zwei Seiten geht noch
        let part = an.lines.iter().any(|l| l.text == "teil");
        Ok(match self.0.load(std::sync::atomic::Ordering::SeqCst) {
            true => Analysis { lines: if part { an.lines } else { vec![] }, unread: "Die Texterkennung hat nicht geklappt.".into(), ..Default::default() },
            false => an,
        })
    }
}

#[test]
fn ungelesener_beleg_bleibt_im_eingang() {
    use std::sync::{atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst}, Arc};
    let (aus, zahl) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicUsize::new(0)));
    let mut t = T::new(firma());
    t.app = App::open(None, Box::new(Launisch(aus.clone(), zahl.clone()))).unwrap();
    t.co = t.app.call("company.create", &json!({ "name": "Prüfwerk", "chart": "SKR03" })).unwrap()["id"].as_i64().unwrap();
    let datei = |n: u32, extra: &str| json!({ "name": "Foto.pdf", "b64": B64.encode(format!("%PDF-TEST\n0.1|0.05|Papierwerk GmbH\n0.1|0.1|Rechnungsnummer: PN-{n}\n0.1|0.15|Rechnungsdatum: 01.12.2026\n0.1|0.3|zzgl. 19 % MwSt. 19,00\n0.1|0.35|Gesamtbetrag 119,00 EUR{extra}")) });

    let r = t.call("doc.import", datei(1, ""));
    assert_eq!((&r["duplicate"], &r["unread"]), (&json!(false), &json!(true)));
    let d = t.call("doc.get", json!({ "id": r["id"] }));
    assert_eq!((&d["partner"], &d["number"], &d["doc_date"], &d["gross"]), (&json!(""), &json!(""), &json!(""), &json!(0)));
    assert!(d["fields"]["unread"].as_str().unwrap().contains("Original ist gespeichert"));
    assert!(d["history"][0]["summary"].as_str().unwrap().contains("nicht gelesen"));
    let l = t.call("doc.list", json!({ "status": "neu" }));
    assert_eq!((&l[0]["unread"], &l[0]["safe"]), (&json!(true), &json!(false)));
    // Dieselbe Datei noch einmal: Dublette, ohne dass die Texterkennung wieder anläuft
    let n = zahl.load(SeqCst);
    assert_eq!(t.call("doc.import", datei(1, ""))["duplicate"], true);
    assert_eq!(zahl.load(SeqCst), n);

    // Weiter gestört: Der Beleg bleibt, wie er ist
    assert!(t.call("doc.reread", json!({ "id": r["id"] }))["fields"]["unread"].is_string());
    // Von Hand Eingetragenes überschreibt der neue Versuch nicht
    t.patch(&d, json!({ "number": "Von Hand 7" }));
    aus.store(false, SeqCst);
    let d = t.call("doc.reread", json!({ "id": r["id"] }));
    assert_eq!((&d["partner"], &d["number"], &d["doc_date"], &d["gross"], &d["tax_rate"]), (&json!("Papierwerk GmbH"), &json!("Von Hand 7"), &json!("2026-12-01"), &json!(11900), &json!("19")));
    assert!(d["fields"]["unread"].is_null() && d["positions"][0]["gross"] == 11900, "{d}");
    assert!(t.try_call("doc.reread", json!({ "id": r["id"] })).unwrap_err().contains("schon gelesen"));

    // Nach dem zweiten Anlauf steht alles so da, als hätte es gleich geklappt
    aus.store(true, SeqCst);
    let spaet = t.call("doc.import", datei(2, ""))["id"].clone();
    aus.store(false, SeqCst);
    let spaet = t.call("doc.reread", json!({ "id": spaet }));
    let gleich = t.call("doc.import", datei(3, ""))["id"].clone();
    let gleich = t.call("doc.get", json!({ "id": gleich }));
    for k in ["partner", "contact_id", "doc_date", "due_date", "gross", "tax_amount", "tax_rate", "direction", "paid_by", "iban", "read_method", "positions", "suggestion", "warnings"] {
        assert_eq!(spaet[k], gleich[k], "{k}");
    }
    t.patch(&spaet, json!({ "partner": "Papierwerk GmbH" }));
    t.call("doc.confirm", json!({ "id": spaet["id"] }));

    // Fehlt nur ein Teil, bleiben die gelesenen Felder. Sicher ist der Beleg damit nicht.
    aus.store(true, SeqCst);
    let teil = t.call("doc.import", datei(4, "\n0.1|0.9|teil"))["id"].clone();
    let d = t.call("doc.get", json!({ "id": teil }));
    assert!(d["gross"] == 11900 && d["read_method"] == "teilweise gelesen" && d["fields"]["unread"].as_str().unwrap().contains("Ein Teil der Seiten fehlt"), "{d}");
    assert_eq!(t.call("doc.list", json!({ "status": "neu" })).as_array().unwrap().iter().find(|d| d["id"] == teil).unwrap()["safe"], false);
    // Gebucht wird nichts mehr neu gelesen
    t.call("doc.confirm", json!({ "id": teil }));
    assert!(t.try_call("doc.reread", json!({ "id": teil })).is_err());
    t.balanced();
}

#[test]
fn kassenbuch() {
    let t = T::new(firma());
    let konto = |k: &str| t.call("accounts", json!({})).as_array().unwrap().iter().find(|a| a["key"] == k).unwrap()["no"].clone();
    let porto = konto("porto");
    let book = |kind: &str, amount: i64, date: &str, acc: &Value| t.try_call("cash.book", json!({ "kind": kind, "amount": amount, "date": date, "account": acc, "tax": "OHNE", "text": "Test" }));
    assert!(book("ausgabe", 500, "2026-11-02", &porto).unwrap_err().contains("im Minus"));
    book("einlage", 10_000, "2026-11-01", &Value::Null).unwrap();
    book("ausgabe", 2_500, "2026-11-10", &porto).unwrap();
    // Auch nachträglich darf kein Tag dazwischen ins Minus rutschen
    assert!(book("zur_bank", 8_000, "2026-11-05", &Value::Null).unwrap_err().contains("10.11.2026"));
    assert!(book("einlage", 100, &heute(1), &Value::Null).is_err());
    let l = t.call("cash.list", json!({ "from": "2026-11-01", "to": "2026-11-30" }));
    assert_eq!((l["opening"].as_i64(), l["in"].as_i64(), l["out"].as_i64(), l["closing"].as_i64(), l["rows"][1]["balance"].as_i64()), (Some(0), Some(10_000), Some(-2_500), Some(7_500), Some(7_500)));
    let z = t.call("cash.count", json!({ "date": "2026-11-30", "detail": { "5000": 1, "2000": 1, "100": 4 } }));
    assert_eq!((z["counted"].as_i64(), z["difference"].as_i64()), (Some(7_400), Some(-100)));
    assert!(t.try_call("cash.count", json!({ "date": "2026-11-30", "detail": { "3": 1 } })).is_err());
    let r = t.report("kasse", "2026-11-01", "2026-11-30");
    assert_eq!(r["meta"]["closing"], 7_500);
    t.balanced();
}

#[test]
fn planung_rechnet_nach() {
    let t = T::new(firma());
    let k = t.kunde("Kunde", "DE", "");
    t.rechnung(&k, &heute(0), &heute(0), "regel", 100_000, 19).unwrap();
    // Der Beleg trägt das heutige Datum, sonst zählt er nach dem Jahreswechsel zum Vorjahr
    let d = t.datei("r.xml", ubl("PN-3", "100.00", "19.00", "119.00").as_bytes());
    t.patch(&d, json!({ "doc_date": heute(0), "due_date": heute(10) }));
    t.call("doc.confirm", json!({ "id": d["id"] }));
    t.call("plan.save", json!({ "label": "Miete", "amount": -80_000, "date": heute(3), "every": 1 }));
    assert!(t.try_call("plan.save", json!({ "label": "", "amount": 1, "date": heute(3) })).is_err());
    let f = t.call("plan", json!({ "months": 3 }));
    let ev = f["events"].as_array().unwrap();
    assert_eq!(f["start"], 1_000_000);
    assert_eq!(f["start"].as_i64().unwrap() + ev.iter().map(|e| e["amount"].as_i64().unwrap()).sum::<i64>(), f["end"].as_i64().unwrap());
    assert!(ev.iter().filter(|e| e["kind"] == "plan").count() >= 3);
    assert!(ev.iter().any(|e| e["kind"] == "lieferant" && e["amount"] == -11_900) && ev.iter().any(|e| e["kind"] == "kunde" && e["amount"] == 119_000));
    let free = f["start"].as_i64().unwrap() - f["vat"].as_i64().unwrap() - f["bills"].as_i64().unwrap() - f["reserve"]["amount"].as_i64().unwrap();
    assert_eq!(f["free"], free);
    // Nach Zahlungen gerechnet ist noch nichts verdient
    assert_eq!(f["reserve"]["target"], 0);
    // Eine GmbH bilanziert: 30 % von 1.000 € Umsatz minus 100 € Papier
    t.call("company.update", json!({ "legal_form": "GmbH" }));
    let f = t.call("plan", json!({ "months": 3 }));
    assert_eq!(f["reserve"]["target"], 27_000);
    t.call("company.update", json!({ "tax_reserve": 0 }));
    assert_eq!(t.call("plan", json!({}))["reserve"]["target"], 0);
    assert!(t.try_call("company.update", json!({ "tax_reserve": 90 })).is_err());
}

#[test]
fn meldung_fuer_die_eu_und_monatsabschluss() {
    let t = T::new(firma());
    let fr = t.kunde("Lyon SARL", "FR", "FR12345678901");
    t.rechnung(&fr, "2026-11-05", "2026-11-05", "eudl", 123_450, 0).unwrap();
    t.rechnung(&fr, "2026-11-06", "2026-11-06", "eudl", 50_049, 0).unwrap();
    let z = t.report("zm", "2026-10-01", "2026-12-31");
    let r = z["rows"].as_array().unwrap().iter().find(|r| r["kind"] == "row").unwrap();
    assert_eq!((r["cells"][1]["t"].as_str(), r["cells"][2]["t"].as_str(), r["cells"][3]["t"].as_str(), r["cells"][4]["m"].as_i64()), (Some("FR"), Some("12345678901"), Some("S"), Some(173_500)));
    let d = t.beleg(&["Papierwerk Nord GmbH", "Rechnungsnummer: PN-1001", "Rechnungsdatum: 03.11.2026", "Rechnungsbetrag 119,00"]);
    let c = t.call("closing", json!({ "month": "2026-11" }));
    let state = |c: &Value, k: &str| c["items"].as_array().unwrap().iter().find(|i| i["key"] == k).map(|i| i["state"].as_str().unwrap().to_string());
    assert_eq!((state(&c, "belege"), state(&c, "auszug"), state(&c, "zahlungen")), (Some("offen".into()), Some("offen".into()), Some("info".into())));
    t.call("doc.status", json!({ "id": d["id"], "to": "verworfen" }));
    t.umsatz("28.11.2026", "-10,00", "Laden", "Einkauf");
    let c = t.call("closing", json!({ "month": "2026-11" }));
    assert_eq!((state(&c, "belege"), state(&c, "auszug"), state(&c, "zahlungen")), (Some("ok".into()), Some("ok".into()), Some("offen".into())));
    assert!(t.try_call("closing", json!({ "month": "2026-13" })).is_err());
}

fn ordner(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("bp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn belegordner() {
    let d = ordner("beleg");
    let t = T::new(json!({}));
    std::fs::write(d.join("a.xml"), ubl("PN-1", "100.00", "19.00", "119.00")).unwrap();
    std::fs::write(d.join("b.xml"), ubl("PN-1", "100.00", "19.00", "119.00")).unwrap();
    std::fs::write(d.join("kaputt.xml"), "<html/>").unwrap();
    std::fs::write(d.join("notiz.txt"), "bleibt").unwrap();
    std::fs::create_dir(d.join("Übernommen")).unwrap();
    std::fs::write(d.join("Übernommen/a.xml"), "alt").unwrap();
    t.call("inbox.set", json!({ "path": d }));
    // Frisch geschriebene Dateien warten
    assert_eq!(t.call("inbox.scan", json!({}))["added"], 0);
    std::thread::sleep(std::time::Duration::from_secs(3));
    let r = t.call("inbox.scan", json!({}));
    assert_eq!((r["added"].as_i64(), r["duplicates"].as_i64(), r["failed"].as_array().unwrap().len()), (Some(1), Some(1), 1), "{r}");
    assert_eq!(std::fs::read_to_string(d.join("Übernommen/a.xml")).unwrap(), "alt");
    assert!(d.join("Übernommen/a 2.xml").exists() && d.join("kaputt.xml").exists() && d.join("notiz.txt").exists() && !d.join("a.xml").exists());
    assert!(t.try_call("inbox.set", json!({ "path": "/gibt/es/nicht" })).is_err());
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn verschluesselte_sicherung_und_rueckweg() {
    let (d, wolke, neu) = (ordner("daten"), ordner("wolke"), ordner("neu"));
    let app = App::open(Some(&d.join("buchhaltungspro.sqlite")), Box::new(Zeilen)).unwrap();
    app.call("company.create", &json!({ "name": "Geheimfirma", "chart": "SKR03" })).unwrap();
    let code = app.call("vault.code", &json!({})).unwrap()["code"].as_str().unwrap().to_string();
    assert!(app.call("vault.setup", &json!({ "pass": "kurz", "targets": [wolke] })).is_err());
    assert!(app.call("vault.setup", &json!({ "pass": code, "targets": [d] })).unwrap_err().contains("anderen Ort"));
    assert_eq!(app.call("vault.setup", &json!({ "pass": code, "targets": [wolke] })).unwrap()["saved"], 1);
    let files = || std::fs::read_dir(wolke.join("Buchhaltungspro Sicherungen")).unwrap().map(|f| f.unwrap().path()).collect::<Vec<_>>();
    assert_eq!(files().len(), 1);
    let raw = std::fs::read(&files()[0]).unwrap();
    assert!(!raw.windows(11).any(|w| w == b"Geheimfirma") && !raw.windows(6).any(|w| w == b"SQLite"));
    // Weder Kennwort noch Code stehen im Klartext in den Einstellungen, und nur das eigene Konto darf sie lesen
    let cfg = std::fs::read_to_string(d.join("sicherung.json")).unwrap();
    assert!(!cfg.contains(&code));
    #[cfg(unix)]
    assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(d.join("sicherung.json")).unwrap().permissions()) & 0o777, 0o600);
    // Ohne Änderung keine neue Datei, mit Änderung schon
    assert_eq!(app.vault_run(false).unwrap()["unchanged"], true);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    app.call("company.create", &json!({ "name": "Zweite", "chart": "SKR04" })).unwrap();
    assert_eq!(app.vault_run(false).unwrap()["saved"], 1);
    assert_eq!(files().len(), 2);
    // Probe mit abgetipptem Code
    assert_eq!(app.call("vault.probe", &json!({ "pass": code.to_lowercase() })).unwrap()["companies"], 2);
    assert!(app.call("vault.probe", &json!({ "pass": "ein falsches kennwort" })).unwrap_err().contains("passt nicht"));
    let sheet = app.call("vault.sheet", &json!({ "pass": code })).unwrap();
    assert!(B64.decode(sheet["b64"].as_str().unwrap()).unwrap().starts_with(b"%PDF"));
    // Neuer Rechner, leere App
    let frisch = App::open(Some(&neu.join("buchhaltungspro.sqlite")), Box::new(Zeilen)).unwrap();
    let mut f = files();
    f.sort();
    assert!(frisch.restore_any(&f[1], "ein falsches kennwort").is_err());
    frisch.restore_any(&f[1], &code).unwrap();
    assert_eq!(frisch.call("bootstrap", &json!({})).unwrap()["companies"].as_array().unwrap().len(), 2);
    // Keine unverschlüsselte Zwischendatei bleibt liegen
    for o in [&d, &neu] {
        assert!(!std::fs::read_dir(o).unwrap().any(|f| f.unwrap().file_name().to_string_lossy().starts_with(".zwischen")));
    }
    // Fremde Dateien bleiben, ein fehlendes Ziel wird gemeldet
    std::fs::write(wolke.join("Buchhaltungspro Sicherungen/fremd.txt"), "x").unwrap();
    std::fs::remove_dir_all(&wolke).unwrap();
    assert!(app.vault_run(true).unwrap_err().contains("nicht erreichbar"));
    assert!(app.call("vault.status", &json!({})).unwrap()["targets"][0]["error"].as_str().unwrap().contains("nicht erreichbar"));
    app.call("vault.off", &json!({})).unwrap();
    // Windows löscht keine geöffnete Datenbank
    drop((app, frisch));
    for o in [d, neu] {
        std::fs::remove_dir_all(o).unwrap();
    }
}

/// Am 1. Januar fiel die Rücklage auf null, obwohl die Steuer auf den Vorjahresgewinn noch offen war.
#[test]
fn ruecklage_bleibt_ueber_den_jahreswechsel() {
    let t = T::new(firma());
    let jahr: i64 = heute(0)[..4].parse().unwrap();
    let t_alt = format!("{}-06-15", jahr - 1);
    t.umsatz(&de_tag(&t_alt), "1000,00", "Kunde", "Honorar");
    t.umsatz(&de_tag(&t_alt), "-50,00", "Finanzamt", "Einkommensteuer Vorauszahlung");
    let buche = |betrag: i64, konto: &str| {
        let offen = t.call("tx.list", json!({ "filter": "offen" }));
        let id = offen.as_array().unwrap().iter().find(|x| x["amount"] == betrag).unwrap()["id"].clone();
        t.call("tx.book", json!({ "id": id, "text": "", "splits": [{ "account": konto, "tax": "OHNE", "gross": betrag.abs(), "text": "" }] }));
    };
    let konto = |key: &str| bp_core::chart::no("SKR03", key).to_string();
    buche(100_000, &konto("zinsertrag"));
    buche(-5_000, &konto("privatsteuern"));
    let r = || t.call("plan", json!({ "months": 3 }))["reserve"].clone();
    let v = r();
    // 30 % von 1.000 € minus 50 € Vorauszahlung, das neue Jahr hat noch keinen Gewinn
    assert_eq!((v["previous"]["amount"].as_i64(), v["current"].as_i64(), v["amount"].as_i64()), (Some(25_000), Some(0), Some(25_000)), "{v}");
    // Eine Zahlung im neuen Jahr deckt zuerst die alte Steuer
    t.umsatz(&de_tag(&heute(0)), "-100,00", "Finanzamt", "Einkommensteuer Nachzahlung");
    buche(-10_000, &konto("privatsteuern"));
    assert_eq!(r()["amount"], 15_000);
    // Ist der Bescheid da und bezahlt, endet die Rücklage
    t.call("setting.set", json!({ "key": format!("steuer:fertig:{}:{}", t.co, jahr - 1), "value": "1" }));
    assert_eq!((r()["amount"].as_i64(), r()["previous"]["done"].as_bool()), (Some(0), Some(true)));
}

fn de_tag(iso: &str) -> String {
    format!("{}.{}.{}", &iso[8..10], &iso[5..7], &iso[..4])
}
