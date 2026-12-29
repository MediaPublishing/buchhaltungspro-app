//! Schreiben mit breitem, hohem und durchsichtigem Logo in allen drei Ländern, zum Ansehen.
//! `PDF_ABLAGE=<Ordner> cargo test -p bp-core --test musterbelege` legt die Dateien dort ab. Firmen und Logos sind erfunden.
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use bp_core::{
    api::App,
    extract::{Analysis, PageImage, Recognizer},
};
use serde_json::{json, Value};

struct Leer;
impl Recognizer for Leer {
    fn analyze(&self, _: &[u8], _: &str) -> Result<Analysis, String> {
        Ok(Analysis { pages: vec![PageImage { mime: "image/png".into(), width: 10, height: 14, bytes: vec![1] }], page_count: 1, method: "Test".into(), ..Default::default() })
    }
}

type Farbe = [f64; 4];
const KLAR: Farbe = [0.0; 4];
const GRUEN: Farbe = [15.0, 105.0, 90.0, 255.0];
const GELB: Farbe = [240.0, 180.0, 40.0, 255.0];
const ROT: Farbe = [200.0, 60.0, 50.0, 150.0];
const BLAU: Farbe = [40.0, 90.0, 200.0, 150.0];
const WEISS: Farbe = [255.0; 4];

/// Zeichnet mit neun Proben je Bildpunkt, damit Rundungen glatt sind
fn bild(b: u32, h: u32, f: impl Fn(f64, f64) -> Farbe) -> Vec<u8> {
    let mut roh = Vec::with_capacity((b * h * 4) as usize);
    for y in 0..h {
        for x in 0..b {
            let mut s = [0.0; 4];
            for i in 0..9 {
                let p = f(x as f64 + (i % 3) as f64 / 3.0 + 1.0 / 6.0, y as f64 + (i / 3) as f64 / 3.0 + 1.0 / 6.0);
                (0..3).for_each(|k| s[k] += p[k] * p[3]);
                s[3] += p[3];
            }
            roh.extend((0..3).map(|k| if s[3] > 0.0 { (s[k] / s[3]).round() as u8 } else { 0 }));
            roh.push((s[3] / 9.0).round() as u8);
        }
    }
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, b, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&roh).unwrap();
    out
}

fn kreis(x: f64, y: f64, mx: f64, my: f64, r: f64) -> bool {
    (x - mx).hypot(y - my) < r
}

/// Volle Fläche mit einer Reihe von Bögen, viermal so breit wie hoch
fn breit() -> Vec<u8> {
    bild(1200, 260, |x, y| if (0..5).any(|i| kreis(x, y, 160.0 + 220.0 * i as f64, 190.0, 95.0) && y < 190.0) { GELB } else { GRUEN })
}

/// Turm mit Fenstern auf weißem Grund
fn hoch() -> Vec<u8> {
    bild(300, 900, |x, y| {
        if y < 200.0 {
            return if (x - 150.0).abs() < y * 0.6 { GELB } else { WEISS };
        }
        let fenster = (1..5).any(|i| kreis(x, y, 150.0, 140.0 + 160.0 * i as f64, 38.0));
        if (40.0..260.0).contains(&x) && !fenster { GRUEN } else { WEISS }
    })
}

/// Zwei halb durchsichtige Ringe ohne Hintergrund
fn klar() -> Vec<u8> {
    let ring = |x, y, mx| kreis(x, y, mx, 200.0, 190.0) && !kreis(x, y, mx, 200.0, 110.0);
    bild(620, 400, |x, y| match (ring(x, y, 200.0), ring(x, y, 420.0)) {
        (true, true) => GRUEN,
        (true, _) => ROT,
        (_, true) => BLAU,
        _ => KLAR,
    })
}

fn ablegen(name: &str, v: &Value) {
    let datei = B64.decode(v["b64"].as_str().unwrap()).unwrap();
    assert!(datei.windows(14).any(|w| w == b"/Subtype/Image" || w == b"/Subtype /Imag"), "{name}: das Logo fehlt");
    if let Ok(o) = std::env::var("PDF_ABLAGE") {
        std::fs::write(std::path::Path::new(&o).join(format!("{name}.pdf")), datei).unwrap();
    }
}

#[test]
fn jedes_schreiben_mit_jedem_logo() {
    let langer_name = "Mühlentaler Werkstatt für Möbel, Innenausbau und Restaurierung historischer Fenster Moser und Töchter";
    for (land, ort) in [("DE", ("12345", "Musterstadt")), ("AT", ("1010", "Beispielort")), ("CH", ("8000", "Beispielort"))] {
        let mut firma = match land {
            "DE" => json!({ "vat_id": "DE123456789", "tax_no": "12/345/67890", "iban": "DE89370400440532013000" }),
            "AT" => json!({ "vat_id": "ATU10223006", "iban": "AT611904300234573201" }),
            _ => json!({ "vat_id": "CHE-109.322.551", "iban": "CH4431999123000889012" }),
        };
        for (k, v) in [("name", "Atelier Lindenhof"), ("land", land), ("owner", "Mia Moser"), ("street", "Prüfweg 2"), ("zip", ort.0), ("city", ort.1), ("email", "post@example.com"), ("phone", "0123 456789"), ("bank_name", "Musterbank")] {
            firma[k] = json!(v);
        }
        let app = App::open(None, Box::new(Leer)).unwrap();
        let co = app.call("company.create", &firma).unwrap()["id"].clone();
        let call = |m: &str, mut p: Value| {
            p["company"] = co.clone();
            app.call(m, &p).unwrap_or_else(|e| panic!("{land} {m}: {e}"))
        };
        let kunde = call("contact.save", json!({ "name": "Kundin & Söhne", "is_customer": true, "street": "Hauptweg 1", "zip": ort.0, "city": ort.1, "country": land }))["id"].clone();
        let satz = match land { "DE" => json!(19), "AT" => json!(20), _ => json!("8.1") };
        let stellen = |art: &str, n: usize| {
            let items: Vec<Value> = (0..n).map(|i| json!({ "text": format!("Beratung und Entwurf, Termin {}", i + 1), "qty": 1500, "unit": "Std.", "price": 8_500 + i, "rate": satz })).collect();
            let id = call("invoice.save", json!({ "kind": art, "contact_id": kunde, "date": "2026-03-15", "service_date": "2026-03-10", "due_date": "2026-04-15", "tax_mode": "regel", "intro": "vielen Dank für Ihren Auftrag.", "outro": "Mit freundlichen Grüßen", "items": items }))["id"].clone();
            let fragen: Vec<Value> = call("invoice.check", json!({ "id": id }))["fragen"].as_array().unwrap().iter().map(|f| f["id"].clone()).collect();
            call("invoice.issue", json!({ "id": id, "bestaetigt": fragen }))["id"].clone()
        };
        let pdf = |name: &str, id: &Value| ablegen(&format!("{}-{name}", land.to_lowercase()), &call("invoice.pdf", json!({ "id": id })));
        let mut letzte = Value::Null;
        for (name, datei) in [("breit", breit()), ("hoch", hoch()), ("durchsichtig", klar())] {
            call("logo.set", json!({ "b64": B64.encode(datei) }));
            letzte = stellen("rechnung", 2);
            pdf(&format!("rechnung-{name}"), &letzte);
        }
        let mahnung = call("invoice.dun", json!({ "id": letzte }));
        ablegen(&format!("{}-mahnung", land.to_lowercase()), if mahnung["b64"].is_string() { &mahnung } else { &mahnung["file"] });
        pdf("storno", &call("invoice.cancel", json!({ "id": letzte, "date": "2026-05-01" }))["id"]);
        pdf("angebot", &stellen("angebot", 2));
        call("logo.set", json!({ "b64": B64.encode(breit()) }));
        pdf("zwei-seiten", &stellen("rechnung", 24));
        call("company.update", json!({ "name": langer_name }));
        pdf("langer-name", &stellen("rechnung", 2));
        if land == "CH" {
            // Der QR-Code fasst 70 Zeichen für den Namen. Darüber druckt die App keinen Zahlteil.
            let name = "Mühlentaler Werkstatt für Möbel und Innenausbau Moser und Töchter GmbH";
            assert_eq!(name.chars().count(), 70);
            call("company.update", json!({ "name": name }));
            pdf("langer-name-zahlteil", &stellen("rechnung", 2));
        }
    }
}
