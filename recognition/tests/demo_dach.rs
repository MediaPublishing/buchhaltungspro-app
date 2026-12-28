//! Die Demo-Firmen für Österreich und die Schweiz mit echten PDF-Dateien, vom Beleg bis zur Steuerauswertung.
//! Fotos bleiben hier außen vor, damit der Test ohne Texterkennung läuft. Die prüft `kernablauf.rs` und die Bedienprüfung.
#![cfg(any(target_os = "macos", target_os = "windows"))]
use bp_core::{
    api::App,
    extract::{Analysis, Recognizer},
};
use bp_recognition::SystemRecognizer;
use serde_json::{json, Value};

struct NurPdf;
impl Recognizer for NurPdf {
    fn analyze(&self, b: &[u8], mime: &str) -> Result<Analysis, String> {
        if mime == "application/pdf" { SystemRecognizer.analyze(b, mime) } else { Err("Fotos liest dieser Test nicht.".into()) }
    }
    fn codes(&self, b: &[u8], mime: &str) -> Vec<String> {
        SystemRecognizer.codes(b, mime)
    }
}

struct T {
    app: App,
    co: i64,
}
impl T {
    fn neu(land: &str) -> T {
        let app = App::open(None, Box::new(NurPdf)).unwrap();
        let co = app.call("company.create", &json!({ "demo": true, "land": land })).unwrap()["id"].as_i64().unwrap();
        T { app, co }
    }
    fn call(&self, m: &str, mut p: Value) -> Value {
        p["company"] = json!(self.co);
        self.app.call(m, &p).unwrap_or_else(|e| panic!("{m}: {e}"))
    }
    fn belege(&self, status: &str) -> Vec<Value> {
        self.call("doc.list", json!({ "status": status })).as_array().unwrap().iter().map(|d| self.call("doc.get", json!({ "id": d["id"] }))).collect()
    }
    fn bericht(&self, id: &str) -> Value {
        self.call("report", json!({ "id": id, "from": "2026-10-01", "to": "2026-12-31" }))
    }
}
/// Alle Texte einer Antwort
fn texte(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(l) => l.iter().for_each(|x| texte(x, out)),
        Value::Object(m) => m.values().for_each(|x| texte(x, out)),
        _ => {}
    }
}

fn durch_den_monat(land: &str) -> T {
    let t = T::neu(land);
    let co = t.app.call("bootstrap", &json!({})).unwrap()["companies"][0].clone();
    assert_eq!((co["land"].as_str(), co["is_demo"].as_i64()), (Some(land), Some(1)));
    // Belege im Eingang sind gelesen und haben einen Vorschlag
    let neu = t.belege("neu");
    assert_eq!(neu.len(), if land == "CH" { 7 } else { 6 });
    for d in &neu {
        let euro = d["currency"] == "EUR";
        assert!(d["number"] != "" && d["doc_date"].as_str().unwrap().starts_with("2026-12-") && (euro || d["gross"].as_i64().unwrap() > 0 && !d["positions"].as_array().unwrap().is_empty()), "{d:#}");
    }
    let soll = |w: &str| neu.iter().find(|d| d["partner"].as_str().unwrap().contains(w)).unwrap_or_else(|| panic!("{w}: {:#?}", neu.iter().map(|d| (d["file_name"].clone(), d["partner"].clone(), d["origin"].clone())).collect::<Vec<_>>()));
    let zug = soll("Talbahn");
    assert_eq!((zug["gross"].as_i64(), zug["tax_rate"].as_str()), if land == "CH" { (Some(5860), Some("8.1")) } else { (Some(5963), Some("10")) });
    if land == "CH" {
        assert_eq!((soll("Lumen")["gross"].as_i64(), soll("Lumen")["original_gross"].as_i64()), (Some(0), Some(9000)));
        t.call("doc.update", json!({ "id": soll("Lumen")["id"], "patch": { "gross": 8514 } }));
        assert!(neu.iter().filter(|d| d["currency"] == "").all(|d| d["iban"] != "" && d["fields"]["fields"]["gross"]["hint"].as_str().unwrap().contains("QR-Code")));
    }
    for d in &neu {
        t.call("doc.confirm", json!({ "id": d["id"] }));
    }
    // Beispieldateien hineinziehen, darunter ein Zahlteil, den die App wirklich aus dem PDF liest
    let dateien = t.call("demo.files", json!({}));
    let datei = |w: &str| dateien.as_array().unwrap().iter().find(|f| f["name"].as_str().unwrap().contains(w)).unwrap().clone();
    for w in ["Strom", "Seminar", "Nimbus"] {
        let id = t.call("doc.import", datei(w))["id"].clone();
        let d = t.call("doc.get", json!({ "id": id }));
        assert_eq!(d["fields"]["qr"].is_object(), land == "CH" && w != "Nimbus", "{w}");
        t.call("doc.confirm", json!({ "id": id }));
    }
    // Der Auszug vom Dezember ordnet sich den Belegen zu
    let bank = t.call("bank.list", json!({}))[0]["id"].clone();
    let mut auszug = datei("CAMT053");
    auszug["bank_id"] = bank;
    t.call("tx.import", auszug);
    let offen = t.call("tx.open", json!({}));
    let namen: Vec<String> = offen.as_array().unwrap().iter().map(|x| format!("{} {}", x["tx"]["date"].as_str().or(x["date"].as_str()).unwrap_or(""), x["tx"]["name"].as_str().or(x["name"].as_str()).unwrap_or(""))).collect();
    // Übrig bleibt nur, wozu es keinen Beleg gibt oder wo die Zahlung nicht passt
    let rest: &[&str] = if land == "CH" { &["Flurina Caprez", "Papeterie Klex", "Restaurant Kupferkessel", "Dorfmuseum"] } else { &["Valerie Moosgruber", "Finanzamt", "Sozialversicherung", "Schreibwaren Klex", "Gasthaus", "Dorfmuseum"] };
    assert!(namen.iter().all(|n| n.ends_with(' ') || rest.iter().any(|r| n.contains(r))) && rest.iter().all(|r| namen.iter().any(|n| n.contains(r))), "{namen:#?}");
    // Kein deutscher Begriff und in der Schweiz kein Euro
    let mut alles = vec![];
    let list = |t: &T, m: &str| t.call(m, json!({}));
    for v in [json!(t.belege("gebucht")), list(&t, "invoice.list"), list(&t, "tx.open"), list(&t, "sepa.list"), list(&t, "tasks"), t.call("dashboard", json!({ "month": "2026-12" }))] {
        texte(&v, &mut alles);
    }
    let berichte: &[&str] = if land == "CH" { &["erfolg", "vermoegen", "einnahmen", "bwa", "susa", "mwst", "op", "journal", "kasse"] } else { &["ear", "bwa", "susa", "uva", "zm", "op", "journal", "kasse"] };
    for b in berichte {
        texte(&t.bericht(b), &mut alles);
    }
    let verboten = ["ELSTER", "DATEV", "XRechnung", "SKR0", "EÜR", "§ 13b", "§ 19 UStG"];
    for s in &alles {
        assert!(verboten.iter().all(|w| !s.contains(w)), "{land}: {s}");
        assert!(land == "AT" || !s.contains("Finanzamt") && !s.contains('€'), "{land}: {s}");
    }
    let susa = t.bericht("susa");
    assert_eq!(susa["meta"]["balanced"], true);
    t
}

/// Istbesteuerung, von Hand gerechnet:
/// Eingänge netto 2400,00 + 3136,00 (3200,00 abzüglich 2 % Skonto) + 460,00 + 320,00 = 6316,00, davon 20 % = 1263,20.
/// Dreimal Nimbus 24,00, davon 20 % je 4,80 = 14,40, als Schuld und als Vorsteuer.
/// Bezahlte Vorsteuer: Miete 3 × 130,00, Netz 3 × 8,40, Lizenz 3 × 12,00, Papier 17,29, Notebook 299,80, Flyer 366,91 / 6 = 61,15,
/// Kanzlei 48,00, Buch 4,66, Bahn 5,42, Tischlerei 28,00, Strom 15,80, Seminar 83,00 = 1014,32.
#[test]
fn oesterreich_einmal_durch_den_monat() {
    let t = durch_den_monat("AT");
    let m = t.bericht("uva")["meta"].clone();
    assert_eq!(m["kz"], json!({ "000": 631_600, "022": 631_600, "057": 1_440, "060": 101_432, "066": 1_440 }));
    // 1263,20 + 14,40 - 1014,32 - 14,40
    assert_eq!((m["due"].as_i64(), m["deadline"].as_str()), (Some(24_888), Some("2027-02-15")));
    // Illustrationen 7 × 140,00 an das Atelier in Lyon, eine sonstige Leistung. Land und Nummer stehen in getrennten Spalten.
    let zm = t.bericht("zm")["rows"].clone();
    let zeile = zm.as_array().unwrap().iter().map(|r| r["cells"].clone()).find(|z| z[1]["t"] == "FR").unwrap_or_else(|| panic!("{zm}"));
    assert_eq!((zeile[2]["t"].as_str(), zeile[3]["t"].as_str(), zeile[4]["m"].as_i64()), (Some("99999999999"), Some("S"), Some(98_000)), "{zeile}");
}

/// Vereinbarte Entgelte, von Hand gerechnet:
/// Rechnungen 2400 + 3200 + 1850 + 980 (Ausland) + 460 + 320 + 4150 + 600 (Buch) = 13 960, Skonto 2 % von 3200 = 64.
/// 8,1 % von 12 316 = 997.60, 2,6 % von 600 = 15.60, 8,1 % von 163.14 (3 × 26.00 und 85.14) = 13.21.
/// Vorsteuer: Netz 3 × 7.21, Lizenz 3 × 4.86, Papier 7.00, Notebook 121.42, Flyer 25.27 - 0.51, Treuhand 19.44, Buch 1.21,
/// Bahn 4.39, Schreinerei 11.34, Strom 6.40, Seminar 33.62 = 265.79, dazu 13.23 aus der Bezugsteuer.
#[test]
fn schweiz_einmal_durch_den_monat() {
    let t = durch_den_monat("CH");
    let m = t.bericht("mwst")["meta"].clone();
    let soll = [("200", 1_396_000), ("221", 98_000), ("235", 6_400), ("289", 104_400), ("299", 1_291_600), ("303", 1_231_600), ("313", 60_000), ("383", 16_314), ("399", 102_641), ("400", 1_323), ("405", 26_579), ("479", 27_902), ("500", 74_739)];
    for (ziffer, wert) in soll {
        assert_eq!(m["kz"][ziffer].as_i64(), Some(wert), "Ziffer {ziffer}");
    }
    assert_eq!((m["kz"].as_object().unwrap().len(), m["deadline"].as_str()), (soll.len(), Some("2027-03-01")));
}
