//! Legt mit der Fassung, in deren Quelltext dieses Beispiel liegt, vier Firmen mit allen deutschen Steuerfällen an und schreibt auf, was sie selbst dazu ausgibt.
//! Wird hier nicht mitgebaut. In einer Kopie des alten Stands nach recognition/examples/ legen und aufrufen:
//! cargo run -p bp-recognition --example erzeugen_voll -- <ziel ohne Endung> > <ziel>.json
//! Benutzt für 0.2.0 (6ab8bd8), 0.3.0 (aa1c24d), 0.4.0 (1d59889) und 0.4.1 (2550562). Den Vergleich macht fassungen.rs.
use bp_core::{api::App, extract::{Analysis, Recognizer}};
use bp_recognition::SystemRecognizer;
use serde_json::{json, Value};

const FIRMEN: [(&str, &str, &str, bool, &str); 4] = [
    ("Müller Holzbau", "SKR03", "soll", false, ""),
    ("Atelier Größe", "SKR04", "ist", false, ""),
    ("Kleine Werkstatt", "SKR03", "soll", true, ""),
    ("Praxis Lindenhof", "SKR04", "soll", false, "14"),
];

/// Echte Texterkennung, aber ohne die großen Seitenbilder. Sonst wären die Dateien im Repo viermal zehn Megabyte groß.
struct OhneBilder;
impl Recognizer for OhneBilder {
    fn analyze(&self, bytes: &[u8], mime: &str) -> Result<Analysis, String> {
        let mut a = SystemRecognizer.analyze(bytes, mime)?;
        a.pages.iter_mut().for_each(|p| p.bytes.truncate(64));
        Ok(a)
    }
}

fn main() {
    let ziel = std::env::args().nth(1).unwrap();
    let app = App::open(Some(format!("{ziel}.sqlite").as_ref()), Box::new(OhneBilder)).unwrap();
    let samples = app.call("demo.files", &json!({})).unwrap();
    let sample = |s: &str| samples.as_array().unwrap().iter().find(|f| f["name"].as_str().unwrap().contains(s)).unwrap().clone();
    for (i, (name, chart, vat, klein, frei)) in FIRMEN.into_iter().enumerate() {
        let co = app
            .call("company.create", &json!({ "name": name, "chart": chart, "vat_method": vat, "small_business": klein, "vat_exempt": frei, "street": "Weg 1", "zip": "12345", "city": "Köln", "tax_no": "12/345/67890", "iban": "DE85999999990001234567" }))
            .unwrap()["id"]
            .clone();
        let versuch = |m: &str, mut p: Value| {
            p["company"] = co.clone();
            app.call(m, &p)
        };
        let call = |m: &str, p: Value| versuch(m, p).unwrap_or_else(|e| panic!("{name} {m}: {e}"));
        // Die Anschrift in Österreich darf nach dem Update nichts am Buchungsland ändern
        if i == 0 {
            call("company.update", json!({ "country": "AT" }));
        }
        let konten = call("accounts", json!({}));
        let no = |key: &str| konten.as_array().unwrap().iter().find(|a| a["key"] == key).unwrap_or_else(|| panic!("{key}"))["no"].clone();
        call("bank.save", json!({ "name": "Geschäftskonto", "iban": "DE85999999990001234567", "opening": 1_000_000, "opening_date": "2026-09-30" }));
        let bank = call("bank.list", json!({}))[0]["id"].clone();
        let kunde = |n: &str, land: &str, uid: &str| call("contact.save", json!({ "name": n, "is_customer": true, "street": "Straße 5", "zip": "54321", "city": "Würzburg", "country": land, "vat_id": uid }))["id"].clone();
        let (inland, eu, dritt) = (kunde("Jürgen Weiß GmbH", "DE", ""), kunde("Donau Handel", "AT", "ATU10223006"), kunde("Alpen AG", "CH", ""));
        call("cash.book", json!({ "kind": "einlage", "amount": 5_000_000, "date": "2026-10-01", "text": "Einlage in die Kasse" }));

        // Jeder Steuerschlüssel bar, in zwei Zeiträumen und mit krummen Beträgen
        for (date, plus) in [("2026-10-20", 0), ("2026-11-18", 1_337)] {
            for (k, code) in ["VST19", "VST7", "RCEU19", "RCDL19", "IGE19", "IGE7", "RCEU19X", "RCDL19X", "IGE19X", "IGE7X", "OHNE"].iter().enumerate() {
                let _ = versuch("entry.manual", json!({ "date": date, "soll": no("sonstige"), "haben": no("kasse"), "amount": 12_345 + plus + 111 * k as i64, "tax": code, "text": format!("Einkauf {code}") }));
            }
            for (k, code) in ["UST19", "UST7", "IGL", "EUDL", "EXPORT", "NSTB", "FREI", "OHNE"].iter().enumerate() {
                let _ = versuch("entry.manual", json!({ "date": date, "soll": no("kasse"), "haben": no("erloese"), "amount": 45_678 + plus + 333 * k as i64, "tax": code, "text": format!("Verkauf {code}") }));
            }
        }
        // Rechnungen in den Arten, die zur Firma passen, eine davon storniert
        let mut nr = vec![];
        for (mode, wer) in [("regel", &inland), ("klein", &inland), ("befreit", &inland), ("igl", &eu), ("eudl", &eu), ("drittland", &dritt)] {
            for date in ["2026-10-05", "2026-11-12"] {
                let items = json!([{ "text": "Tür mit Füllung", "qty": 1500, "unit": "Stück", "price": 66_667, "rate": if mode == "regel" { 19 } else { 0 } }, { "text": "Fachbuch", "qty": 3000, "unit": "Stück", "price": 1_999, "rate": if mode == "regel" { 7 } else { 0 } }]);
                let Ok(r) = versuch("invoice.save", json!({ "kind": "rechnung", "contact_id": wer, "date": date, "service_date": date, "due_date": date, "tax_mode": mode, "items": items })) else { continue };
                match versuch("invoice.issue", json!({ "id": r["id"] })) {
                    Ok(_) => nr.push(r["id"].clone()),
                    Err(_) => drop(call("invoice.delete", json!({ "id": r["id"] }))),
                }
            }
        }
        call("invoice.cancel", json!({ "id": nr[0], "date": "2026-10-09" }));

        // Belege einlesen, einen buchen, einen als Anlage
        for s in ["Strom", "Seminar"] {
            let d = call("doc.import", sample(s));
            let d = call("doc.get", json!({ "id": d["id"] }));
            if s == "Seminar" {
                let mut p = d["positions"].clone();
                p[0]["account"] = no("bga");
                call("doc.update", json!({ "id": d["id"], "patch": { "positions": p } }));
            }
            call("doc.confirm", json!({ "id": d["id"] }));
        }
        call("asset.depreciate", json!({ "year": 2026 }));
        call("account.add", json!({ "no": "4931", "name": "Druckmuster Größe", "like": no("buerobedarf") }));
        call("entry.manual", json!({ "date": "2026-10-21", "soll": "4931", "haben": no("kasse"), "amount": 1_190, "tax": if klein || !frei.is_empty() { "OHNE" } else { "VST19" }, "text": "Muster bar" }));

        // Kontoauszug mit Zuordnung, eine Teilzahlung und eine Zahlung ohne Beleg
        let csv = "Buchungstag;Betrag;Name;IBAN;Verwendungszweck\n15.10.2026;-49,90;Telefonwerk;DE02120300000000202051;Telefon Oktober\n20.11.2026;500,00;Jürgen Weiß GmbH;;Abschlag Rechnung November\n25.11.2026;-12,50;Bankhaus;;Kontoführung\n";
        call("tx.import", json!({ "bank_id": bank, "name": "umsatz.csv", "b64": b64(csv.as_bytes()) }));
        let offen = call("tx.list", json!({ "filter": "offen" }));
        for t in offen.as_array().unwrap() {
            let (id, betrag) = (&t["id"], t["amount"].as_i64().unwrap());
            if betrag > 0 {
                let posten = call("tx.openitems", json!({}));
                let p = posten.as_array().unwrap().iter().find(|p| p["direction"] == "ausgang" && p["date"] == "2026-11-12").unwrap().clone();
                call("tx.assign", json!({ "id": id, "parts": [{ "document_id": p["id"], "amount": betrag, "skonto": 0 }] }));
            } else {
                call("tx.book", json!({ "id": id, "splits": [{ "account": no(if betrag == -1_250 { "bankgebuehren" } else { "telefon" }), "tax": "OHNE", "gross": -betrag, "text": "" }], "text": "" }));
            }
        }
        call("recurring.save", json!({ "contact_id": inland, "label": "Wartung", "tax_mode": if klein { "klein" } else if frei.is_empty() { "regel" } else { "befreit" }, "every": 1, "next_date": "2099-01-01", "items": [{ "text": "Wartung", "qty": 1000, "unit": "", "price": 5000, "rate": if klein || !frei.is_empty() { 0 } else { 19 } }], "auto": false }));
        call("plan.save", json!({ "label": "Miete", "amount": -80_000, "date": "2099-01-01", "every": 1 }));
        call("lock", json!({ "until": "2026-10-31" }));
    }
    println!("{}", bestand(&app));
}

fn b64(b: &[u8]) -> String {
    const Z: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    b.chunks(3)
        .flat_map(|c| {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            (0..4).map(move |i| if i > c.len() { '=' } else { Z[(n >> (18 - 6 * i)) as usize & 63] as char })
        })
        .collect()
}

/// Alles, was diese Fassung zu ihren Daten sagt und was nicht vom heutigen Tag abhängt. Dieselben Aufrufe macht fassungen.rs mit der neuen Fassung.
fn bestand(app: &App) -> Value {
    let mut out = vec![];
    for co in app.call("bootstrap", &json!({})).unwrap()["companies"].as_array().unwrap() {
        let call = |m: &str, mut p: Value| {
            p["company"] = co["id"].clone();
            app.call(m, &p).unwrap_or_else(|e| panic!("{m}: {e}"))
        };
        let mut o = json!({ "firma": co });
        for m in ["contact.list", "doc.list", "invoice.list", "bank.list", "tx.list", "accounts", "rule.list", "audit", "recurring.list"] {
            o[m] = call(m, json!({}));
        }
        // Interne Kontonamen hält die Suche nach Zugangsdaten für Schlüssel. Der Test vergleicht sie direkt in der Datenbank.
        let mut konten = o["accounts"].take();
        konten.as_array_mut().unwrap().iter_mut().for_each(|a| drop(a.as_object_mut().unwrap().remove("key")));
        o["accounts"] = konten.clone();
        o["assets"] = call("assets", json!({ "year": 2026 }));
        o["journal"] = call("journal", json!({ "from": "2000-01-01", "to": "2099-12-31" }));
        o["buchungen"] = o["journal"].as_array().unwrap().iter().map(|e| call("entry.get", json!({ "id": e["id"] }))).collect();
        o["belege"] = o["doc.list"].as_array().unwrap().iter().map(|d| call("doc.get", json!({ "id": d["id"] }))).collect();
        o["kasse"] = call("cash.list", json!({ "from": "2026-10-01", "to": "2026-12-31" }));
        let mut berichte = vec![];
        for (from, to) in [("2026-10-01", "2026-10-31"), ("2026-11-01", "2026-11-30"), ("2026-10-01", "2026-12-31"), ("2026-01-01", "2026-12-31"), ("2027-01-01", "2027-03-31")] {
            for id in ["euer", "bwa", "susa", "ustva", "op", "journal", "zm", "kasse"] {
                berichte.push(call("report", json!({ "id": id, "from": from, "to": to })));
            }
        }
        for a in konten.as_array().unwrap().iter().filter(|a| a["used"] != 0) {
            let mut r = call("report", json!({ "id": "konto", "account": a["no"], "from": "2026-10-01", "to": "2026-12-31" }));
            r["account"] = a["no"].clone();
            berichte.push(r);
        }
        o["berichte"] = json!(berichte);
        let mut d = call("datev.preview", json!({ "from": "2026-01-01", "to": "2026-12-31" }));
        d.as_object_mut().unwrap().remove("name");
        o["datev"] = d;
        out.push(o);
    }
    json!(out)
}
