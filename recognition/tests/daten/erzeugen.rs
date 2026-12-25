//! Legt eine Datenbank mit der Fassung an, in deren Quelltext dieses Beispiel liegt, und gibt aus, was diese Fassung selbst dazu sagt.
//! Wird hier nicht mitgebaut. In einer Kopie des alten Stands nach recognition/examples/ legen und aufrufen:
//! cargo run -p bp-recognition --example erzeugen -- <ziel ohne Endung> [v4] > <ziel>.json
use bp_core::api::App;
use bp_recognition::SystemRecognizer;
use serde_json::{json, Value};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let app = App::open(Some(format!("{}.sqlite", a[1]).as_ref()), Box::new(SystemRecognizer)).unwrap();
    let samples = app.call("demo.files", &json!({})).unwrap();
    let sample = |s: &str| samples.as_array().unwrap().iter().find(|f| f["name"].as_str().unwrap().contains(s)).unwrap().clone();
    for (name, chart, vat) in [("Müller & Söhne Holzbau", "SKR03", "ist"), ("Zweitfirma Größe", "SKR04", "soll")] {
        let co = app.call("company.create", &json!({ "name": name, "chart": chart, "vat_method": vat, "street": "Weg 1", "zip": "12345", "city": "Köln", "tax_no": "12/345/67890", "iban": "DE85999999990001234567", "bank": "Musterbank" })).unwrap()["id"].clone();
        let call = |m: &str, mut p: Value| {
            p["company"] = co.clone();
            app.call(m, &p).unwrap_or_else(|e| panic!("{m}: {e}"))
        };
        call("bank.save", json!({ "name": "Geschäftskonto", "iban": "DE85999999990001234567", "opening": 1_000_000, "opening_date": "2026-09-30" }));
        let bank = call("bank.list", json!({}))[0]["id"].clone();
        let k = call("contact.save", json!({ "name": "Jürgen Weiß GmbH", "is_customer": true, "street": "Straße 5", "zip": "54321", "city": "Würzburg", "country": "DE", "email": "a@b.example" }))["id"].clone();
        call("contact.save", json!({ "name": "Papierwerk Nord", "is_supplier": true, "iban": "DE02120300000000202051" }));
        let rechnung = |date: &str, price: i64| {
            let i = call("invoice.save", json!({ "kind": "rechnung", "contact_id": k, "date": date, "service_date": date, "due_date": date, "tax_mode": "regel", "items": [{ "text": "Tür mit Füllung", "qty": 1000, "unit": "Stück", "price": price, "rate": 19 }] }))["id"].clone();
            call("invoice.issue", json!({ "id": i }))
        };
        rechnung("2026-10-05", 100_000);
        let storno = rechnung("2026-10-08", 5_000);
        call("invoice.cancel", json!({ "id": storno["id"], "date": "2026-10-09" }));
        rechnung("2026-11-12", 20_000);
        call("invoice.save", json!({ "kind": "angebot", "contact_id": k, "date": "2026-12-01", "service_date": "", "due_date": "2026-12-31", "tax_mode": "regel", "items": [{ "text": "Entwurf", "qty": 1000, "unit": "", "price": 7_000, "rate": 19 }] }));
        for s in ["Strom", "Seminar"] {
            call("doc.import", sample(s));
        }
        let d = call("doc.list", json!({ "status": "neu" }))[0]["id"].clone();
        call("doc.confirm", json!({ "id": d }));
        call("account.add", json!({ "no": "4931", "name": "Druckmuster Größe", "like": if chart == "SKR03" { "4930" } else { "6815" } }));
        let kasse = if chart == "SKR03" { "1000" } else { "1600" };
        call("entry.manual", json!({ "date": "2026-10-20", "soll": "4931", "haben": kasse, "amount": 1190, "tax": "VST19", "text": "Muster bar" }));
        let mut camt = sample("CAMT");
        camt["bank_id"] = bank.clone();
        call("tx.import", camt);
        call("lock", json!({ "until": "2026-10-31" }));
        if a.get(2).is_some_and(|x| x == "v4") {
            call("recurring.save", json!({ "contact_id": k, "label": "Wartung", "tax_mode": "regel", "every": 1, "next_date": "2099-01-01", "items": [{ "text": "Wartung", "qty": 1000, "unit": "", "price": 5000, "rate": 19 }], "auto": false }));
            call("plan.save", json!({ "label": "Miete", "amount": -80_000, "date": "2099-01-01", "every": 1 }));
            call("cash.book", json!({ "kind": "einlage", "amount": 10_000, "date": "2026-11-01", "text": "Einlage" }));
        }
    }
    println!("{}", bestand(&app));
}

/// Derselbe Abzug steht in fassung010.rs. Er enthält nur Aufrufe, die es in der ersten 0.1.0 schon gab.
fn bestand(app: &App) -> Value {
    let mut out = vec![];
    for co in app.call("bootstrap", &json!({})).unwrap()["companies"].as_array().unwrap() {
        let call = |m: &str, mut p: Value| {
            p["company"] = co["id"].clone();
            app.call(m, &p).unwrap_or_else(|e| panic!("{m}: {e}"))
        };
        let mut o = json!({ "firma": co });
        for m in ["contact.list", "doc.list", "invoice.list", "bank.list", "tx.list", "accounts", "rule.list", "audit"] {
            o[m] = call(m, json!({}));
        }
        // Interne Kontonamen hält die Suche nach Zugangsdaten für Schlüssel. Der Test vergleicht sie direkt in der Datenbank.
        o["accounts"].as_array_mut().unwrap().iter_mut().for_each(|a| drop(a.as_object_mut().unwrap().remove("key")));
        o["journal"] = call("journal", json!({ "from": "2000-01-01", "to": "2099-12-31" }));
        o["buchungen"] = o["journal"].as_array().unwrap().iter().map(|e| call("entry.get", json!({ "id": e["id"] }))).collect();
        o["belege"] = o["doc.list"].as_array().unwrap().iter().map(|d| call("doc.get", json!({ "id": d["id"] }))).collect();
        for id in ["euer", "bwa", "susa", "ustva", "op"] {
            o[id] = call("report", json!({ "id": id, "from": "2026-10-01", "to": "2026-12-31" }));
        }
        out.push(o);
    }
    json!(out)
}
