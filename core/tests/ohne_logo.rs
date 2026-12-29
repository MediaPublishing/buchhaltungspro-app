//! Wer kein Logo setzt, bekommt mit 0.5.1 dieselben Dateien wie mit 0.5.0. Die Prüfsummen unten stammen aus dem Stand 55cfba5,
//! der veröffentlichten Fassung 0.5.0, und decken ab, was deutschland.rs nicht prüft: Österreich, die Schweiz mit Zahlteil,
//! mehrere Seiten, lange Namen und Mahnungen. In der Mahnung ist nur das heutige Datum ausgetauscht.
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use bp_core::{
    api::App,
    db,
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

/// So steht ein Text im PDF
fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02X}")).collect()
}

fn summe(v: &Value) -> String {
    let b = B64.decode(v["b64"].as_str().unwrap()).unwrap();
    let mut s: String = b.iter().map(|x| *x as char).collect();
    let heute = db::today();
    for tag in [heute.clone(), db::add_days(&heute, 10)] {
        s = s.replace(&hex(&db::de(&tag)), &hex("TT.MM.JJJJ"));
    }
    Sha256::digest(s.chars().map(|c| c as u8).collect::<Vec<u8>>()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// Entwurf, Rechnung, lange Rechnung, Storno, Angebot, Mahnung und eine wiederkehrende Rechnung
fn dateien(land: &str, name: &str) -> Vec<String> {
    let app = App::open(None, Box::new(Leer)).unwrap();
    let mut p = match land {
        "DE" => json!({ "zip": "12345", "vat_id": "DE123456789", "tax_no": "12/345/67890", "iban": "DE89370400440532013000" }),
        "AT" => json!({ "zip": "1010", "vat_id": "ATU10223006", "iban": "AT611904300234573201" }),
        _ => json!({ "zip": "8000", "vat_id": "CHE-109.322.551", "iban": "CH4431999123000889012" }),
    };
    for (k, v) in [("name", name), ("land", land), ("owner", "Mia Moser"), ("street", "Prüfweg 2"), ("city", "Musterdorf"), ("email", "post@example.com"), ("bank_name", "Musterbank")] {
        p[k] = json!(v);
    }
    let co = app.call("company.create", &p).unwrap()["id"].clone();
    let call = |m: &str, mut p: Value| {
        p["company"] = co.clone();
        app.call(m, &p).unwrap_or_else(|e| panic!("{land} {m}: {e}"))
    };
    let kunde = call("contact.save", json!({ "name": "Kundin & Söhne", "is_customer": true, "street": "Hauptweg 1", "zip": "3000", "city": "Beispielort", "country": land }))["id"].clone();
    let satz = match land { "DE" => json!(19), "AT" => json!(20), _ => json!("8.1") };
    let save = |kind: &str, n: usize| {
        let items: Vec<Value> = (0..n).map(|i| json!({ "text": format!("Beratung, Termin {}", i + 1), "qty": 1500, "unit": "Std.", "price": 12_345 + i, "rate": satz })).collect();
        call("invoice.save", json!({ "kind": kind, "contact_id": kunde, "date": "2026-03-15", "service_date": "2026-03-10", "due_date": "2026-04-15", "tax_mode": "regel", "intro": "vielen Dank für Ihren Auftrag.", "outro": "Mit freundlichen Grüßen", "items": items }))["id"].clone()
    };
    let stellen = |id: &Value| {
        let fragen: Vec<Value> = call("invoice.check", json!({ "id": id }))["fragen"].as_array().unwrap().iter().map(|f| f["id"].clone()).collect();
        call("invoice.issue", json!({ "id": id, "bestaetigt": fragen }))["id"].clone()
    };
    let pdf = |id: &Value| summe(&call("invoice.pdf", json!({ "id": id })));
    let kurz = save("rechnung", 2);
    let mut out = vec![pdf(&kurz)];
    let kurz = stellen(&kurz);
    out.push(pdf(&kurz));
    let mahnung = call("invoice.dun", json!({ "id": kurz }));
    out.push(summe(&if mahnung["b64"].is_string() { mahnung } else { mahnung["file"].clone() }));
    out.push(pdf(&stellen(&save("rechnung", 24))));
    out.push(pdf(&stellen(&save("angebot", 2))));
    out.push(pdf(&call("invoice.cancel", json!({ "id": kurz, "date": "2026-05-01" }))["id"]));
    out
}

#[test]
fn ohne_logo_bleibt_jede_datei_wie_in_0_5_0() {
    let lang = "Prüfwerk für besonders lange Firmennamen mit Umlaut Äöü Moser Töchter und Partner";
    let ist: Vec<Vec<String>> = [("DE", "Prüfwerk Moser"), ("AT", "Prüfwerk Moser"), ("CH", "Prüfwerk Moser"), ("CH", lang)].iter().map(|(l, n)| dateien(l, n)).collect();
    let soll = [
        ["07ebb0db302698cb", "694154f6ab52cfeb", "074bcff1a14294f1", "924b26365a372352", "08c75bd8509c00f1", "81f420a789ba2150"],
        ["3f182b82dda351e8", "76a624771a7fd792", "9e0465edc989503a", "0fe15b2d59c10880", "64ad78075096a4c4", "8a7062ac2659a1d0"],
        ["bf7d9845af586c3e", "1267768f4cc072bc", "106d813f7fb7a64f", "768a4abbd5402bff", "0201c73805fa6e87", "b2447d68689d5e25"],
        ["3f794cf9a87eebd6", "80f21b266a2a8e9a", "9e39aef5b4820045", "9f878ae6791d791e", "ef463b5790052889", "a8a4910adfc4f28f"],
    ];
    assert_eq!(ist, soll);
}
