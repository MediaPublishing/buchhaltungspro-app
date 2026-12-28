//! QR-Rechnung hin und zurück: Der Code aus dem fertigen PDF wird gelesen und Zeile für Zeile verglichen.
//! Auf dem Mac liest zusätzlich Vision, das weder mit dem Schreiben noch mit dem Lesen der App etwas gemeinsam hat.
//! Namen sind erfunden, die IBAN sind die Muster aus den Vorgaben von SIX.
#![cfg(any(target_os = "macos", target_os = "windows"))]
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use bp_core::{
    api::App,
    extract::Recognizer,
    pdf::Pdf,
    qrrechnung::{self, Adresse, QrRechnung},
};
use bp_recognition::SystemRecognizer;
use serde_json::{json, Value};

const QR_IBAN: &str = "CH4431999123000889012";
const IBAN: &str = "CH5800791123000889012";

/// Unabhängiger Leser mit eigenem Seitenbild
#[cfg(target_os = "macos")]
fn vision(pdf: &[u8]) -> Vec<String> {
    use objc2::AllocAnyThread;
    use objc2_core_foundation::CGSize;
    use objc2_foundation::{NSArray, NSData, NSDictionary};
    use objc2_pdf_kit::{PDFDisplayBox, PDFDocument};
    use objc2_vision::{VNDetectBarcodesRequest, VNImageRequestHandler, VNRequest};
    // SAFETY: Alle Objekte leben bis zum Ende der Schleife, Optionen sind leer.
    unsafe {
        let doc = PDFDocument::initWithData(PDFDocument::alloc(), &NSData::with_bytes(pdf)).unwrap();
        let mut out = vec![];
        for i in 0..doc.pageCount() {
            let img = doc.pageAtIndex(i).unwrap().thumbnailOfSize_forBox(CGSize::new(2480.0, 3508.0), PDFDisplayBox::MediaBox);
            let req = VNDetectBarcodesRequest::new();
            let handler = VNImageRequestHandler::initWithData_options(VNImageRequestHandler::alloc(), &img.TIFFRepresentation().unwrap(), &NSDictionary::new());
            let anfrage: &VNRequest = &req;
            handler.performRequests_error(&NSArray::from_slice(&[anfrage])).unwrap();
            out.extend(req.results().iter().flat_map(|r| r.iter()).filter_map(|b| b.payloadStringValue().map(|s| s.to_string())));
        }
        out
    }
}

/// Liest das PDF mit allen Lesern und vergleicht Zeile für Zeile
fn zurueck(was: &str, pdf: &[u8], soll: &str) {
    let mut leser = vec![("App", SystemRecognizer.codes(pdf, "application/pdf"))];
    #[cfg(target_os = "macos")]
    leser.push(("Vision", objc2::rc::autoreleasepool(|_| vision(pdf))));
    for (wer, codes) in leser.drain(..) {
        assert_eq!(codes.len(), 1, "{was}, {wer}: {codes:?}");
        for (n, (a, b)) in codes[0].split('\n').zip(soll.split('\n')).enumerate() {
            assert_eq!(a, b, "{was}, {wer}, Zeile {}", n + 1);
        }
        assert_eq!(codes[0], soll, "{was}, {wer}");
    }
}

struct F {
    app: App,
    co: i64,
}
impl F {
    fn neu(name: &str, land: &str, iban: &str) -> F {
        let app = App::open(None, Box::new(SystemRecognizer)).unwrap();
        let co = app.call("company.create", &json!({ "name": name, "land": land, "street": "Prüfweg 2a", "zip": "8000", "city": "Musterdorf", "vat_id": if land == "CH" { "CHE-109.322.551" } else { "" }, "iban": iban })).unwrap()["id"].as_i64().unwrap();
        F { app, co }
    }
    fn call(&self, m: &str, mut p: Value) -> Value {
        p["company"] = json!(self.co);
        self.app.call(m, &p).unwrap_or_else(|e| panic!("{m}: {e}"))
    }
    /// Stellt eine Rechnung über netto `rappen` ohne Rundungsrest und liefert Nummer und PDF
    fn rechnung(&self, kunde: Value, posten: usize, rappen: i64) -> (String, Vec<u8>) {
        let k = self.call("contact.save", kunde)["id"].clone();
        let items: Vec<Value> = (0..posten).map(|i| json!({ "text": format!("Posten {}", i + 1), "qty": 1000, "unit": "", "price": rappen, "rate": 0 })).collect();
        let id = self.call("invoice.save", json!({ "kind": "rechnung", "contact_id": k, "date": "2026-11-03", "service_date": "2026-11-03", "due_date": "2026-12-03", "tax_mode": "ausfuhr", "intro": "", "outro": "", "items": items }))["id"].clone();
        let fragen: Vec<Value> = self.call("invoice.check", json!({ "id": id }))["fragen"].as_array().unwrap().iter().map(|f| f["id"].clone()).collect();
        let r = self.call("invoice.issue", json!({ "id": id, "bestaetigt": fragen }));
        let pdf = self.call("invoice.pdf", json!({ "id": r["id"] }));
        (r["number"].as_str().unwrap().into(), B64.decode(pdf["b64"].as_str().unwrap()).unwrap())
    }
}
fn kunde(name: &str) -> Value {
    json!({ "name": name, "is_customer": true, "street": "Gerbergasse 12 b", "zip": "4001", "city": "Beispielstadt", "country": "CH" })
}
fn soll(iban: &str, firma: &str, zahler: &str, betrag: &str, art: &str, referenz: &str, nummer: &str) -> String {
    format!("SPC\n0200\n1\n{iban}\nS\n{firma}\nPrüfweg\n2a\n8000\nMusterdorf\nCH\n\n\n\n\n\n\n\n{betrag}\nCHF\nS\n{zahler}\nGerbergasse\n12 b\n4001\nBeispielstadt\nCH\n{art}\n{referenz}\nRechnung {nummer}\nEPD")
}

#[test]
fn rechnungen_der_app_lassen_sich_zuruecklesen() {
    let f = F::neu("Prüfwerk Moser", "CH", QR_IBAN);
    // Einzelner Rappen, größter Betrag einer Rechnung, mehrere Seiten
    for (name, posten, rappen, betrag) in [("Kundin AG", 1, 1, "0.01"), ("Zoë & Söhne „Çelik“", 1, 99_999_999_999, "999999999.99"), ("Kundin mit vielen Posten GmbH", 45, 12_345, "5555.25")] {
        let (nr, pdf) = f.rechnung(kunde(name), posten, rappen);
        zurueck(name, &pdf, &soll(QR_IBAN, "Prüfwerk Moser", &name.replace(['„', '“'], "\""), betrag, "QRR", &qrrechnung::qrr(&nr).unwrap(), &nr));
    }
    // Normale IBAN: Creditor Reference. Beide Namen 70 Zeichen lang.
    let (lang, lang2) = (format!("Prüfwerk Moser {}", "Ü".repeat(55)), format!("Kundin {}", "ö".repeat(63)));
    let f = F::neu(&lang, "CH", IBAN);
    let (nr, pdf) = f.rechnung(kunde(&lang2), 1, 1_000_050);
    zurueck("lange Namen", &pdf, &soll(IBAN, &lang, &lang2, "10000.50", "SCOR", &qrrechnung::scor(&nr).unwrap(), &nr));
}

fn gezeichnet(q: &QrRechnung) -> Vec<u8> {
    let mut p = Pdf::new();
    qrrechnung::zeichnen(&mut p, q);
    p.finish()
}
fn fremd() -> QrRechnung {
    let a = |n: &str| Adresse { name: n.into(), strasse: "Musterstrasse".into(), nr: "1".into(), plz: "8000".into(), ort: "Seldwyla".into(), land: "CH".into() };
    QrRechnung { iban: IBAN.into(), empfaenger: a("Papeterie Muster AG"), betrag: None, waehrung: "CHF".into(), zahler: Some(a("Prüfwerk Moser")), ..Default::default() }
}

#[test]
fn offener_betrag_und_dichtester_code() {
    let mut q = fremd();
    assert!(q.pruefen().is_empty());
    zurueck("offener Betrag", &gezeichnet(&q), &q.inhalt());
    assert_eq!(q.inhalt().split('\n').nth(18), Some(""));
    // Alle Felder bis zur erlaubten Länge gefüllt, ohne Leerzeichen
    for (c, n) in [("m", 70), ("W", 70), ("e", 55), ("ü", 40), ("n", 25)] {
        let lang = |c: &str| Adresse { name: c.repeat(n), strasse: c.repeat(n), nr: "1".repeat(16), plz: "2".repeat(16), ort: c.repeat(n / 2), land: "CH".into() };
        let mut q = QrRechnung { betrag: Some(194_975), empfaenger: lang(c), zahler: Some(lang("W")), mitteilung: "x".repeat(140), verfahren: vec!["v".repeat(n), "w".repeat(n)], ..fremd() };
        assert_eq!(q.pruefen(), Vec::<String>::new());
        zurueck(&format!("dichter Code {c}"), &gezeichnet(&q), &q.inhalt());
    }
}

/// Eine eingehende QR-Rechnung: Was im Code steht, gilt vor dem Text auf dem Papier
#[test]
fn eingehende_rechnung_nimmt_die_daten_aus_dem_code() {
    let f = F::neu("Prüfwerk Moser", "CH", "");
    let beleg = |f: &F, name: &str, q: &QrRechnung| {
        let id = f.call("doc.import", json!({ "name": name, "b64": B64.encode(gezeichnet(q)) }))["id"].clone();
        f.call("doc.get", json!({ "id": id }))
    };
    let q = QrRechnung { iban: QR_IBAN.into(), betrag: Some(194_975), referenz: "210000000003139471430009017".into(), info: "//S1/10/R-77/11/261020/31/261015".into(), ..fremd() };
    let d = beleg(&f, "qr.pdf", &q);
    assert_eq!((d["direction"].as_str(), d["partner"].as_str(), d["iban"].as_str(), d["gross"].as_i64()), (Some("eingang"), Some("Papeterie Muster AG"), Some(QR_IBAN), Some(194_975)));
    assert_eq!((d["pay_ref"].as_str(), d["number"].as_str(), d["doc_date"].as_str(), d["service_date"].as_str()), (Some("210000000003139471430009017"), Some("R-77"), Some("2026-10-20"), Some("2026-10-15")));
    assert!(d["fields"]["fields"]["gross"]["hint"].as_str().unwrap().contains("QR-Code"), "{d}");
    // Dieselbe Rechnung als Bild
    let bild = SystemRecognizer.analyze(&gezeichnet(&q), "application/pdf").unwrap().pages.remove(0);
    assert_eq!(SystemRecognizer.codes(&bild.bytes, &bild.mime), [q.inhalt()]);
    assert!(SystemRecognizer.codes(b"kein Bild", "image/png").is_empty() && SystemRecognizer.codes(b"%PDF kaputt", "application/pdf").is_empty());
    // Rechnung in Euro: Der Betrag in Franken bleibt offen
    let d = beleg(&f, "euro.pdf", &QrRechnung { waehrung: "EUR".into(), betrag: Some(5_000), ..fremd() });
    assert_eq!((d["gross"].as_i64(), d["currency"].as_str(), d["original_gross"].as_i64()), (Some(0), Some("EUR"), Some(5_000)));
    // Kaputte Prüfziffer: nichts übernehmen und es sagen
    let d = beleg(&f, "falsch.pdf", &QrRechnung { betrag: Some(700), referenz: "RF19539007547034".into(), ..fremd() });
    assert_eq!(d["pay_ref"], "");
    assert!(d["warnings"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains("Referenz und IBAN passen nicht zusammen")), "{d}");
    // In Deutschland gibt es keine QR-Rechnung, dort sucht die App nicht danach
    let f = F::neu("Prüfwerk Moser", "DE", "");
    let d = beleg(&f, "qr.pdf", &q);
    assert!(d["fields"]["qr"].is_null() && d["pay_ref"] == "", "{d}");
}
