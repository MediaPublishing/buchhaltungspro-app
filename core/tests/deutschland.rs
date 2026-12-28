//! Für Firmen in Deutschland ändert die Fassung 0.5.0 nichts an Rechnungen. Die Prüfsummen unten stammen aus dem Stand 8200bf4,
//! also von vor dem Umbau der Rechnungen für Österreich und die Schweiz. PDF und XRechnung müssen Byte für Byte gleich bleiben.
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use bp_core::{
    api::App,
    extract::{Analysis, PageImage, Recognizer},
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

struct Leer;
impl Recognizer for Leer {
    fn analyze(&self, _: &[u8], _: &str) -> Result<Analysis, String> {
        Ok(Analysis { pages: vec![PageImage { mime: "image/png".into(), width: 10, height: 14, bytes: vec![1] }], page_count: 1, method: "Test".into(), ..Default::default() })
    }
}

fn summe(v: &Value) -> String {
    Sha256::digest(B64.decode(v["b64"].as_str().unwrap()).unwrap()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// Stellt je Steuerfall eine Rechnung, storniert sie und schreibt ein Angebot. Ergebnis sind die Prüfsummen aller Dateien.
fn dateien(firma: Value, faelle: &[&str]) -> Vec<String> {
    let app = App::open(None, Box::new(Leer)).unwrap();
    let mut p = json!({ "name": "Prüfwerk Müller", "legal_form": "Einzelunternehmen", "owner": "Mia Müller", "street": "Werkstraße 7", "zip": "12345", "city": "Musterstadt", "tax_no": "12/345/67890", "vat_id": "DE123456789",
        "email": "post@example.com", "phone": "030 1234567", "iban": "DE89370400440532013000", "bic": "COBADEFFXXX", "bank_name": "Musterbank" });
    firma.as_object().unwrap().iter().for_each(|(k, v)| p[k] = v.clone());
    let co = app.call("company.create", &p).unwrap()["id"].clone();
    let call = |m: &str, mut p: Value| {
        p["company"] = co.clone();
        app.call(m, &p).unwrap_or_else(|e| panic!("{m}: {e}"))
    };
    let kunde = call("contact.save", json!({ "name": "Kunde & Söhne GmbH", "is_customer": true, "street": "Hauptstraße 1", "zip": "54321", "city": "Beispielstadt", "country": "FR", "vat_id": "FR12345678901", "email": "kunde@example.com" }))["id"].clone();
    let mut out = vec![];
    for (n, fall) in faelle.iter().enumerate() {
        let voll = *fall == "regel";
        let items = json!([
            { "text": "Beratung vor Ort,\nzwei Termine", "qty": 1500, "unit": "Std.", "price": 123456, "rate": if voll { 19 } else { 0 } },
            { "text": "Buch „Zahlen für alle“", "qty": 3000, "unit": "Stk.", "price": 1995, "rate": if voll { 7 } else { 0 } },
            { "text": "Durchlaufender Posten", "qty": 1000, "unit": "", "price": 5000, "rate": 0 },
        ]);
        let tag = format!("2026-0{}-15", n + 1);
        let save = |kind: &str| call("invoice.save", json!({ "kind": kind, "contact_id": kunde, "date": tag, "service_date": "2026-01-10", "due_date": "2026-12-31", "tax_mode": fall, "intro": "vielen Dank für Ihren Auftrag.", "outro": "Mit freundlichen Grüßen", "items": items }))["id"].clone();
        let entwurf = save("rechnung");
        out.push(summe(&call("invoice.pdf", json!({ "id": entwurf }))));
        let r = call("invoice.issue", json!({ "id": entwurf }));
        out.push(summe(&call("invoice.pdf", json!({ "id": r["id"] }))));
        if *fall != "drittland" {
            out.push(summe(&call("invoice.xml", json!({ "id": r["id"] }))));
        }
        let s = call("invoice.cancel", json!({ "id": r["id"], "date": tag }));
        out.push(summe(&call("invoice.pdf", json!({ "id": s["id"] }))));
        let a = call("invoice.issue", json!({ "id": save("angebot") }));
        out.push(summe(&call("invoice.pdf", json!({ "id": a["id"] }))));
    }
    out
}

#[test]
fn rechnungen_bleiben_byte_fuer_byte_gleich() {
    let regel = dateien(json!({}), &["regel", "eudl", "igl", "drittland"]);
    let klein = dateien(json!({ "small_business": true, "chart": "SKR04" }), &["klein"]);
    let befreit = dateien(json!({ "vat_exempt": "14" }), &["befreit"]);
    // Je Fall: Entwurf, Rechnung, XRechnung (nicht bei Drittland), Stornorechnung, Angebot
    assert_eq!(regel, [
        "f6361a88e184f709", "8cff9cd9a56012af", "429072c0699bcdbe", "5e2e023189e847f5", "b3a4df89a3200555",
        "c1196ef3e94d55ff", "8284c0a14df5372f", "c5006fe5762886e4", "416b22e397422732", "215a85d38f744621",
        "f7176330408e562f", "2ad9400da13fba97", "0c4f989c1bc4d84d", "776584f7c9a266e7", "a1a26be2782c910b",
        "6f3fd90740c73754", "408fd43073dc03a2", "8d3a13062fc7858c", "a352f2545a948ac5",
    ]);
    assert_eq!(klein, ["d9af456df3942569", "4b1f7cc19f3ac759", "7b2f4e8ab1349c27", "162b568b02121a18", "2dfd565cef72149e"]);
    assert_eq!(befreit, ["cf9054d42ebcc538", "89b3b79994491b33", "9cd8e6a661d4ab89", "7fbce3ecae8227f5", "033e55e374230b32"]);
}
