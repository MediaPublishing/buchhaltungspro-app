//! Firmenlogo: welche Bilder die App nimmt, was sie davon speichert und wo es auf den Schreiben steht.
//! Alle Firmen und Bilder sind erfunden. Die JPG-Dateien zeichnet daten/bilder.swift, die PNG-Dateien entstehen hier.
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use bp_core::{
    api::App,
    db,
    extract::{Analysis, PageImage, Recognizer},
    logo::{self, Bild},
    pdf::{self, Font, Letter},
};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const FOTO: &[u8] = include_bytes!("daten/foto.jpg");
const PROGRESSIV: &[u8] = include_bytes!("daten/progressiv.jpg");
const GRAU: &[u8] = include_bytes!("daten/grau.jpg");
const CMYK: &[u8] = include_bytes!("daten/cmyk.jpg");

struct Leer;
impl Recognizer for Leer {
    fn analyze(&self, _: &[u8], _: &str) -> Result<Analysis, String> {
        Ok(Analysis { pages: vec![PageImage { mime: "image/png".into(), width: 10, height: 14, bytes: vec![1] }], page_count: 1, method: "Test".into(), ..Default::default() })
    }
}

// ---- PNG-Dateien Byte für Byte, damit auch jede kaputte Fassung geht ----

fn stueck(name: &[u8; 4], daten: &[u8]) -> Vec<u8> {
    let mut v = (daten.len() as u32).to_be_bytes().to_vec();
    v.extend(name);
    v.extend(daten);
    let mut crc = !0u32;
    for b in &v[4..] {
        crc ^= *b as u32;
        (0..8).for_each(|_| crc = if crc & 1 == 1 { crc >> 1 ^ 0xEDB8_8320 } else { crc >> 1 });
    }
    v.extend((!crc).to_be_bytes());
    v
}

/// Verpackt ohne zu packen
fn zlib(roh: &[u8]) -> Vec<u8> {
    let mut v = vec![0x78, 1];
    let mut teile = roh.chunks(65_535).peekable();
    while let Some(t) = teile.next() {
        v.push(teile.peek().is_none() as u8);
        v.extend((t.len() as u16).to_le_bytes());
        v.extend((!(t.len() as u16)).to_le_bytes());
        v.extend(t);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for x in roh {
        a = (a + *x as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    v.extend((b << 16 | a).to_be_bytes());
    v
}

fn png(b: u32, h: u32, tiefe: u8, art: u8, verschachtelt: bool, mehr: &[Vec<u8>], zeilen: &[u8]) -> Vec<u8> {
    let mut kopf = [b.to_be_bytes(), h.to_be_bytes()].concat();
    kopf.extend([tiefe, art, 0, 0, verschachtelt as u8]);
    let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
    v.extend(stueck(b"IHDR", &kopf));
    mehr.iter().for_each(|m| v.extend(m));
    v.extend(stueck(b"IDAT", &zlib(zeilen)));
    v.extend(stueck(b"IEND", &[]));
    v
}

/// PNG mit Deckkraft, jede Farbe aus Spalte und Zeile
fn gemalt(b: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let zeilen: Vec<u8> = (0..h).flat_map(|y| std::iter::once(0).chain((0..b).flat_map(|x| f(x, y)).collect::<Vec<_>>())).collect();
    png(b, h, 8, 6, false, &[], &zeilen)
}

fn punkt(b: &Bild, x: u32, y: u32) -> [u8; 4] {
    let i = (y * b.breite + x) as usize * 4;
    b.rgba[i..i + 4].try_into().unwrap()
}

/// Links rot, rechts durchsichtig
fn halb(x: u32, b: u32) -> [u8; 4] {
    if x < b / 2 { [200, 30, 40, 255] } else { [0, 0, 0, 0] }
}

#[test]
fn jede_farbart_von_png() {
    let (b, h) = (40u32, 20u32);
    let zeile = |f: &dyn Fn(u32) -> Vec<u8>| -> Vec<u8> { (0..h).flat_map(|_| std::iter::once(0).chain((0..b).flat_map(f))).collect() };
    let palette = [stueck(b"PLTE", &[200, 30, 40, 10, 20, 30]), stueck(b"tRNS", &[255, 0])];
    let faelle = [
        ("RGB", png(b, h, 8, 2, false, &[], &zeile(&|x| if x < 20 { vec![200, 30, 40] } else { vec![10, 20, 30] })), [200, 30, 40, 255], [10, 20, 30, 255]),
        ("Deckkraft", gemalt(b, h, |x, _| halb(x, b)), [200, 30, 40, 255], [0, 0, 0, 0]),
        ("16 Bit", png(b, h, 16, 6, false, &[], &zeile(&|x| if x < 20 { vec![200, 1, 30, 2, 40, 3, 255, 255] } else { vec![0; 8] })), [200, 30, 40, 255], [0, 0, 0, 0]),
        ("Grau", png(b, h, 8, 0, false, &[], &zeile(&|x| vec![if x < 20 { 90 } else { 250 }])), [90, 90, 90, 255], [250, 250, 250, 255]),
        ("Grau mit Deckkraft", png(b, h, 8, 4, false, &[], &zeile(&|x| if x < 20 { vec![90, 255] } else { vec![250, 7] })), [90, 90, 90, 255], [250, 250, 250, 7]),
        ("Schwarzweiß", png(b, h, 1, 0, false, &[], &(0..h).flat_map(|_| [0, 0, 0, 0x0F, 0xFF, 0xFF]).collect::<Vec<_>>()), [0, 0, 0, 255], [255, 255, 255, 255]),
        ("Palette", png(b, h, 8, 3, false, &palette, &zeile(&|x| vec![(x >= 20) as u8])), [200, 30, 40, 255], [10, 20, 30, 0]),
    ];
    for (name, datei, links, rechts) in faelle {
        let r = logo::lesen(&datei).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!((r.breite, r.hoehe, punkt(&r, 0, 0), punkt(&r, b - 1, h - 1)), (b, h, links, rechts), "{name}");
    }
    // Verschachtelt: sieben Durchgänge, jeder mit eigenen Zeilen
    let mut v = vec![];
    for (x0, y0, dx, dy) in [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)] {
        for y in (y0..h).step_by(dy) {
            v.push(0);
            (x0..b).step_by(dx).for_each(|x| v.extend([x as u8, y as u8, 7]));
        }
    }
    let r = logo::lesen(&png(b, h, 8, 2, true, &[], &v)).unwrap();
    assert!((0..h).all(|y| (0..b).all(|x| punkt(&r, x, y) == [x as u8, y as u8, 7, 255])));
}

#[test]
fn jpg_mit_jeder_drehung() {
    let nah = |a: [u8; 4], b: [u8; 3]| (0..3).all(|i| a[i].abs_diff(b[i]) < 12) && a[3] == 255;
    const R: [u8; 3] = [255, 0, 0];
    const G: [u8; 3] = [0, 255, 0];
    const B: [u8; 3] = [0, 0, 255];
    const W: [u8; 3] = [255, 255, 255];
    let ecken = |b: &Bild| [punkt(b, 4, 4), punkt(b, b.breite - 5, 4), punkt(b, 4, b.hoehe - 5), punkt(b, b.breite - 5, b.hoehe - 5)];
    let r = logo::lesen(PROGRESSIV).unwrap();
    assert!((r.breite, r.hoehe) == (96, 64) && ecken(&r).into_iter().zip([R, G, B, W]).all(|(a, b)| nah(a, b)), "{:?}", ecken(&r));
    // Die Lage steht als dritter Wert im Eintrag 0x0112 der Aufnahmedaten
    let ort = FOTO.windows(8).position(|w| w == [1, 0x12, 0, 3, 0, 0, 0, 1]).unwrap() + 9;
    assert_eq!(FOTO[ort], 6);
    for (lage, soll) in [(0, [R, G, B, W]), (1, [R, G, B, W]), (2, [G, R, W, B]), (3, [W, B, G, R]), (4, [B, W, R, G]), (5, [R, B, G, W]), (6, [B, R, W, G]), (7, [W, G, B, R]), (8, [G, W, R, B]), (9, [R, G, B, W])] {
        let mut d = FOTO.to_vec();
        d[ort] = lage;
        let r = logo::lesen(&d).unwrap();
        assert_eq!((r.breite, r.hoehe), if (5..=8).contains(&lage) { (64, 96) } else { (96, 64) }, "Lage {lage}");
        assert!(ecken(&r).into_iter().zip(soll).all(|(a, b)| nah(a, b)), "Lage {lage}: {:?}", ecken(&r));
    }
    let g = logo::lesen(GRAU).unwrap();
    assert!(g.rgba.chunks(4).all(|p| p[0] == p[1] && p[1] == p[2] && p[3] == 255) && punkt(&g, 90, 60)[0] > 245);
    assert!(logo::lesen(CMYK).unwrap_err().contains("CMYK"));
    // Auch ein PNG kann die Lage mitbringen
    let zeilen: Vec<u8> = (0..20u8).flat_map(|y| std::iter::once(0).chain((0..40u8).flat_map(move |x| [x, y, 0]))).collect();
    let lage = |n: u8| stueck(b"eXIf", &[b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".as_slice(), &[n, 0, 0, 0, 0, 0, 0, 0]].concat());
    let r = logo::lesen(&png(40, 20, 8, 2, false, &[lage(6)], &zeilen)).unwrap();
    assert_eq!((r.breite, r.hoehe, punkt(&r, 0, 0), punkt(&r, 19, 0)), (20, 40, [0, 19, 0, 255], [0, 0, 0, 255]));
}

#[test]
fn kaputte_und_boesartige_dateien() {
    let gut = gemalt(40, 20, |x, _| halb(x, 40));
    for (datei, wort) in [
        (&b""[..], "leer"), (b"GIF89a.......", "GIF"), (b"RIFF\0\0\0\0WEBPVP8 ", "WebP"), (b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"/>", "SVG"),
        (b"\0\0\0\x18ftypheic", "HEIC"), (b"%PDF-1.4", "PDF"), (b"BM......", "weder PNG noch JPG"), (b"\x89PNG\r\n\x1a\n", "beschädigt"), (b"\xFF\xD8\xFF", "beschädigt"),
    ] {
        let e = logo::lesen(datei).unwrap_err();
        assert!(e.contains(wort), "{wort}: {e}");
    }
    assert!(logo::lesen(&vec![0; 10_000_001]).unwrap_err().contains("10 MB"));
    // Riesige Abmessungen in einer winzigen Datei. Der Kopf entscheidet, entpackt wird nichts.
    let start = std::time::Instant::now();
    let mut jpg = FOTO.to_vec();
    let sof = jpg.windows(4).position(|w| w == [0xFF, 0xC0, 0, 17]).unwrap() + 5;
    jpg[sof..sof + 4].copy_from_slice(&[0xEA, 0x60, 0xEA, 0x60]);
    for d in [png(100_000, 100_000, 16, 6, false, &[], &[0]), png(u32::MAX >> 1, 20, 8, 6, false, &[], &[0]), png(9_000, 9_000, 8, 2, false, &[], &[0]), png(10_001, 20, 8, 2, false, &[], &[0]), jpg.clone()] {
        let e = logo::lesen(&d).unwrap_err();
        assert!(e.contains("zu groß") || e.contains("beschädigt"), "{e}");
    }
    assert!(logo::lesen(&jpg).unwrap_err().contains("60000 mal 60000"));
    // Erlaubte Abmessungen, aber keine Bildpunkte dazu
    assert!(logo::lesen(&png(5_000, 5_000, 8, 6, false, &[], &[0; 100])).unwrap_err().contains("beschädigt"));
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    assert!(logo::lesen(&gemalt(40, 8, |x, _| halb(x, 40))).unwrap_err().contains("nur 40 mal 8"));
    assert!(logo::lesen(&gemalt(40, 20, |_, _| [9, 9, 9, 0])).unwrap_err().contains("durchsichtig"));
    // Palette ohne Farben, Farbe außerhalb der Palette, erfundene Farbart
    for d in [png(20, 20, 8, 3, false, &[], &[0; 420]), png(20, 20, 8, 3, false, &[stueck(b"PLTE", &[1, 2, 3])], &[9; 420]), png(20, 20, 8, 5, false, &[], &[0; 420]), png(20, 20, 3, 2, false, &[], &[0; 420])] {
        let _ = logo::lesen(&d).map(|b| assert_eq!(b.rgba.len(), 1600));
    }
    // An jeder Stelle abgeschnitten: nie ein halbes Bild, nie ein Absturz
    for (name, d) in [("PNG", &gut[..]), ("Foto", FOTO), ("progressiv", PROGRESSIV)] {
        assert!(logo::lesen(d).is_ok(), "{name}");
        let ende = if name == "PNG" { d.len() } else { d.len() - 2 };
        for n in 0..ende {
            assert!(logo::lesen(&d[..n]).is_err(), "{name} nach {n} von {} Byte", d.len());
        }
        // Jedes Byte einmal verfälscht: Ergebnis oder verständlicher Satz, aber kein Absturz
        for i in 0..d.len() {
            for x in [0u8, 0xFF, d[i] ^ 0x55] {
                let mut k = d.to_vec();
                k[i] = x;
                match logo::lesen(&k) {
                    Ok(b) => assert_eq!(b.rgba.len(), (b.breite * b.hoehe * 4) as usize),
                    Err(e) => assert!(e.ends_with('.') && !e.contains("panick"), "{e}"),
                }
            }
        }
    }
}

#[test]
fn gross_wird_klein_und_klein_bleibt_scharf() {
    // Der durchsichtige Rand mischt sich nicht in die Farbe
    let r = logo::lesen(&gemalt(2_001, 500, |x, _| halb(x, 2_001))).unwrap();
    assert_eq!((r.breite, r.hoehe), (708, 177));
    assert!(r.rgba.chunks(4).all(|p| p[3] == 0 || p[..3] == [200, 30, 40]), "kein dunkler Saum");
    let (w, h) = r.mass();
    assert!((w - 170.0).abs() < 0.01 && (w / h - 4.0).abs() < 0.01);
    let r = logo::lesen(&gemalt(300, 1_200, |x, _| halb(x, 300))).unwrap();
    assert_eq!((r.breite, r.hoehe, r.mass().1), (75, 300, 72.0));
    // Ein kleines Bild behält jeden Punkt und füllt den Bereich nicht aus
    let klein = |x: u32, y: u32| [x as u8 * 3, y as u8 * 5, 99, 255];
    let r = logo::lesen(&gemalt(60, 30, klein)).unwrap();
    assert!((0..30).all(|y| (0..60).all(|x| punkt(&r, x, y) == klein(x, y))));
    assert_eq!(r.mass(), (30.0, 15.0));
}

// ---- Firma, Schreiben und Datenbank ----

struct Ordner(PathBuf);
impl Ordner {
    fn neu(name: &str) -> Ordner {
        let d = std::env::temp_dir().join(format!("bp-logo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Ordner(d)
    }
    fn datei(&self) -> PathBuf {
        self.0.join("buchhaltungspro.sqlite")
    }
}
impl Drop for Ordner {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct T {
    app: App,
    co: Value,
    kunde: Value,
    satz: Value,
}

fn firma(app: App, land: &str, name: &str) -> T {
    let mut p = match land {
        "DE" => json!({ "zip": "12345", "vat_id": "DE123456789", "tax_no": "12/345/67890", "iban": "DE89370400440532013000" }),
        "AT" => json!({ "zip": "1010", "vat_id": "ATU10223006", "iban": "AT611904300234573201" }),
        _ => json!({ "zip": "8000", "vat_id": "CHE-109.322.551", "iban": "CH4431999123000889012" }),
    };
    for (k, v) in [("name", name), ("land", land), ("owner", "Mia Moser"), ("street", "Prüfweg 2"), ("city", "Musterdorf")] {
        p[k] = json!(v);
    }
    let co = app.call("company.create", &p).unwrap()["id"].clone();
    let kunde = app.call("contact.save", &json!({ "company": co, "name": "Kundin & Söhne", "is_customer": true, "street": "Hauptweg 1", "zip": "3000", "city": "Beispielort", "country": land })).unwrap()["id"].clone();
    T { app, co, kunde, satz: match land { "DE" => json!(19), "AT" => json!(20), _ => json!("8.1") } }
}

impl T {
    fn ruf(&self, m: &str, mut p: Value) -> Result<Value, String> {
        p["company"] = self.co.clone();
        self.app.call(m, &p)
    }
    fn call(&self, m: &str, p: Value) -> Value {
        self.ruf(m, p).unwrap_or_else(|e| panic!("{m}: {e}"))
    }
    fn logo(&self, datei: &[u8]) -> Value {
        self.call("logo.set", json!({ "b64": B64.encode(datei) }))
    }
    fn entwurf(&self, art: &str) -> Value {
        self.call("invoice.save", json!({ "kind": art, "contact_id": self.kunde, "date": "2026-03-15", "service_date": "2026-03-10", "due_date": "2026-04-15", "tax_mode": "regel", "items": [{ "text": "Beratung", "qty": 1000, "unit": "Std.", "price": 12_345, "rate": self.satz }] }))["id"].clone()
    }
    fn stellen(&self, id: &Value) -> Value {
        let fragen: Vec<Value> = self.call("invoice.check", json!({ "id": id }))["fragen"].as_array().unwrap().iter().map(|f| f["id"].clone()).collect();
        self.call("invoice.issue", json!({ "id": id, "bestaetigt": fragen }))["id"].clone()
    }
    fn pdf(&self, id: &Value) -> Vec<u8> {
        inhalt(&self.call("invoice.pdf", json!({ "id": id })))
    }
    fn mahnung(&self, id: &Value) -> Vec<u8> {
        let v = self.call("invoice.dun", json!({ "id": id }));
        inhalt(if v["b64"].is_string() { &v } else { &v["file"] })
    }
    fn protokoll(&self) -> Vec<Value> {
        self.call("audit", json!({})).as_array().unwrap().iter().filter(|a| a["summary"].as_str().unwrap().contains("Logo")).cloned().collect()
    }
}
fn inhalt(v: &Value) -> Vec<u8> {
    B64.decode(v["b64"].as_str().unwrap()).unwrap()
}
fn hat(b: &[u8], s: &str) -> bool {
    b.windows(s.len()).any(|w| w == s.as_bytes())
}
fn zahl(p: &Path, sql: &str) -> i64 {
    Connection::open(p).unwrap().query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn steht_auf_jedem_neuen_schreiben_und_aendert_kein_altes() {
    for land in ["DE", "AT", "CH"] {
        let t = firma(App::open(None, Box::new(Leer)).unwrap(), land, "Prüfwerk Moser");
        let alt = t.stellen(&t.entwurf("rechnung"));
        let vorher = t.pdf(&alt);
        assert!(!hat(&vorher, "/XObject") && t.call("logo.get", json!({})).is_null());
        t.logo(&gemalt(600, 200, |x, _| halb(x, 600)));
        assert_eq!(t.pdf(&alt), vorher, "{land}: gestellt bleibt gestellt");
        // Entwurf in der Vorschau, Angebot, Rechnung, Storno, Mahnung
        let e = t.entwurf("rechnung");
        let mut neu = vec![t.pdf(&e)];
        let r = t.stellen(&e);
        neu.extend([t.pdf(&r), t.mahnung(&r), t.pdf(&t.stellen(&t.entwurf("angebot")))]);
        let s = t.call("invoice.cancel", json!({ "id": r, "date": "2026-05-01" }))["id"].clone();
        neu.push(t.pdf(&s));
        // Die Mahnung zu einer alten Rechnung ist ein neues Schreiben
        neu.push(t.mahnung(&alt));
        t.call("recurring.save", json!({ "contact_id": t.kunde, "label": "Wartung", "tax_mode": "regel", "every": 12, "next_date": db::today(), "items": [{ "text": "Wartung", "qty": 1000, "unit": "", "price": 5_000, "rate": t.satz }], "auto": true }));
        t.call("recurring.run", json!({}));
        let wieder = t.call("invoice.list", json!({})).as_array().unwrap().iter().map(|i| i["id"].clone()).max_by_key(|i| i.as_i64()).unwrap();
        neu.push(t.pdf(&wieder));
        for (i, p) in neu.iter().enumerate() {
            assert!(hat(p, "/XObject << /Im1 ") && hat(p, " Do Q") && hat(p, "/SMask "), "{land}, Schreiben {i}");
            let d = lopdf::Document::load_mem(p).unwrap();
            assert_eq!(d.get_pages().len(), p.windows(12).filter(|w| w == b"/Type /Page ").count());
        }
        // Mit Logo gestellt bleibt mit Logo, auch wenn es wechselt oder verschwindet
        let mit = t.pdf(&r);
        t.logo(FOTO);
        assert_eq!(t.pdf(&r), mit);
        t.call("logo.remove", json!({}));
        assert!(t.pdf(&r) == mit && t.pdf(&alt) == vorher && !hat(&t.pdf(&t.entwurf("rechnung")), "/XObject"));
    }
}

#[test]
fn alte_rechnung_ohne_abgelegtes_pdf_bleibt_ohne_logo() {
    let o = Ordner::neu("alt");
    let t = firma(App::open(Some(&o.datei()), Box::new(Leer)).unwrap(), "DE", "Prüfwerk Moser");
    let id = t.stellen(&t.entwurf("rechnung"));
    let vorher = t.pdf(&id);
    Connection::open(o.datei()).unwrap().execute("UPDATE invoices SET file_id=NULL", []).unwrap();
    t.logo(FOTO);
    assert_eq!(t.pdf(&id), vorher);
}

#[test]
fn nur_bildpunkte_werden_gespeichert() {
    let o = Ordner::neu("daten");
    let t = firma(App::open(Some(&o.datei()), Box::new(Leer)).unwrap(), "CH", "Prüfwerk Moser");
    assert!(hat(FOTO, "Erfundene Kamera"));
    let v = t.logo(FOTO);
    assert_eq!((v["breite"].as_i64(), v["hoehe"].as_i64(), &v["klein"], &v["mm"]), (Some(64), Some(96), &json!(true), &json!([11, 17])));
    let text = [stueck(b"tEXt", b"Comment\0Erfundene Kamera in Musterdorf"), stueck(b"iTXt", b"XML:com.adobe.xmp\0\0\0\0\0Erfundene Kamera")];
    let zeilen = |n: usize| (0..200).flat_map(move |y| std::iter::once(0).chain((0..n * 3).map(move |x| (x + y) as u8))).collect::<Vec<u8>>();
    for datei in [FOTO.to_vec(), png(300, 200, 8, 2, false, &text, &zeilen(300))] {
        t.logo(&datei);
        let b: Vec<u8> = Connection::open(o.datei()).unwrap().query_row("SELECT image FROM logos", [], |r| r.get(0)).unwrap();
        // Im gespeicherten PNG stehen nur Kopf, Bildpunkte und Ende
        let (mut ab, mut namen) = (8, vec![]);
        while ab < b.len() {
            namen.push(String::from_utf8(b[ab + 4..ab + 8].to_vec()).unwrap());
            ab += u32::from_be_bytes(b[ab..ab + 4].try_into().unwrap()) as usize + 12;
        }
        namen.dedup();
        assert_eq!(namen, ["IHDR", "IDAT", "IEND"]);
        let pdf = t.pdf(&t.entwurf("rechnung"));
        assert!(!hat(&pdf, "Kamera") && !hat(&pdf, "Exif") && !hat(&b, "Kamera"));
        assert_eq!(B64.decode(t.call("logo.get", json!({}))["b64"].as_str().unwrap()).unwrap(), b);
    }
    // Eine abgelehnte Datei lässt das bisherige Logo stehen
    let vorher = t.call("logo.get", json!({}));
    assert!(t.ruf("logo.set", json!({ "b64": B64.encode(&FOTO[..500]) })).unwrap_err().contains("beschädigt"));
    assert!(t.ruf("logo.set", json!({ "b64": B64.encode(CMYK) })).is_err() && t.ruf("logo.set", json!({ "b64": "%%%" })).is_err());
    assert_eq!(t.call("logo.get", json!({})), vorher);
}

#[test]
fn protokoll_ohne_bild() {
    let t = firma(App::open(None, Box::new(Leer)).unwrap(), "AT", "Prüfwerk Moser");
    let gross = gemalt(600, 200, |x, _| halb(x, 600));
    t.logo(&gross);
    t.logo(&gross); // dasselbe Bild ist keine Änderung
    t.logo(FOTO);
    t.call("logo.remove", json!({}));
    t.call("logo.remove", json!({}));
    let l = t.protokoll();
    let kurz: Vec<(&str, &str, &str)> = l.iter().map(|a| (a["action"].as_str().unwrap(), a["object"].as_str().unwrap(), a["summary"].as_str().unwrap())).collect();
    assert_eq!(kurz, [("entfernt", "firma", "Logo entfernt"), ("geändert", "firma", "Logo ersetzt, 64 mal 96 Bildpunkte"), ("geändert", "firma", "Logo gesetzt, 600 mal 200 Bildpunkte")]);
    assert!(l.iter().all(|a| a.to_string().len() < 400));
    // Es läuft bei keiner Abfrage der Firma mit
    t.logo(&gross);
    let b64 = t.call("logo.get", json!({}))["b64"].as_str().unwrap().to_string();
    for m in ["bootstrap", "dashboard", "counts", "audit", "ki.status", "mcp.status"] {
        if let Ok(v) = t.ruf(m, json!({ "month": "2026-03" })) {
            assert!(!v.to_string().contains(&b64[..40]), "{m}");
        }
    }
}

#[test]
fn jede_firma_hat_ihr_eigenes() {
    let o = Ordner::neu("firmen");
    let a = firma(App::open(Some(&o.datei()), Box::new(Leer)).unwrap(), "DE", "Erste Probe");
    let zweite = a.app.call("company.create", &json!({ "name": "Zweite Probe", "land": "CH" })).unwrap()["id"].clone();
    a.logo(FOTO);
    assert!(a.app.call("logo.get", &json!({ "company": zweite })).unwrap().is_null());
    a.app.call("logo.set", &json!({ "company": zweite, "b64": B64.encode(PROGRESSIV) })).unwrap();
    assert!(a.app.call("logo.set", &json!({ "company": 999, "b64": B64.encode(FOTO) })).is_err());
    assert_eq!(zahl(&o.datei(), "SELECT COUNT(*) FROM logos"), 2);
    // Ein Landwechsel ändert am Logo nichts
    let vorher = a.app.call("logo.get", &json!({ "company": zweite })).unwrap();
    a.app.call("land.wechseln", &json!({ "company": zweite, "land": "AT" })).unwrap();
    assert_eq!(a.app.call("logo.get", &json!({ "company": zweite })).unwrap(), vorher);
    // Verschwindet die Firma, geht ihr Logo mit
    let c = Connection::open(o.datei()).unwrap();
    c.execute_batch(&format!("PRAGMA foreign_keys = ON; DELETE FROM accounts WHERE company_id={zweite}; DELETE FROM companies WHERE id={zweite};")).unwrap();
    assert_eq!(c.query_row("SELECT COUNT(*), SUM(company_id) FROM logos", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).unwrap(), (1, a.co.as_i64().unwrap()));
}

#[test]
fn sicherung_einfach_und_verschluesselt_nimmt_es_mit() {
    let (o, wolke, neu) = (Ordner::neu("sicherung"), Ordner::neu("wolke"), Ordner::neu("rechner"));
    let t = firma(App::open(Some(&o.datei()), Box::new(Leer)).unwrap(), "CH", "Prüfwerk Moser");
    let soll = t.logo(&gemalt(600, 200, |x, _| halb(x, 600)));
    let kopie = o.0.join("kopie.sqlite");
    t.app.backup(&kopie).unwrap();
    let code = t.app.call("vault.code", &json!({})).unwrap()["code"].as_str().unwrap().to_string();
    t.app.call("vault.setup", &json!({ "pass": code, "targets": [wolke.0] })).unwrap();
    let tresor = std::fs::read_dir(wolke.0.join("Buchhaltungspro Sicherungen")).unwrap().next().unwrap().unwrap().path();
    t.call("logo.remove", json!({}));
    t.app.restore(&kopie).unwrap();
    assert_eq!(t.call("logo.get", json!({})), soll);
    let frisch = App::open(Some(&neu.datei()), Box::new(Leer)).unwrap();
    frisch.restore_any(&tresor, &code).unwrap();
    assert_eq!(frisch.call("logo.get", &json!({ "company": t.co })).unwrap(), soll);
}

#[test]
fn datenbank_aus_0_5_0_bekommt_die_neue_tabelle() {
    let o = Ordner::neu("umbau");
    let (id, vorher) = {
        let t = firma(App::open(Some(&o.datei()), Box::new(Leer)).unwrap(), "CH", "Prüfwerk Moser");
        let id = t.stellen(&t.entwurf("rechnung"));
        (id.clone(), t.pdf(&id))
    };
    // Fassung 8 unterscheidet sich nur durch die fehlende Tabelle
    Connection::open(o.datei()).unwrap().execute_batch("DROP TABLE logos; PRAGMA user_version = 8;").unwrap();
    assert!(db::attach(&o.datei()).is_err());
    let app = App::open(Some(&o.datei()), Box::new(Leer)).unwrap();
    assert_eq!((zahl(&o.datei(), "PRAGMA user_version"), zahl(&o.datei(), "SELECT COUNT(*) FROM logos")), (db::VERSION, 0));
    let kopien: Vec<PathBuf> = std::fs::read_dir(&o.0).unwrap().map(|f| f.unwrap().path()).filter(|p| p.to_string_lossy().contains("Stand-vor-Aktualisierung")).collect();
    assert_eq!((kopien.len(), zahl(&kopien[0], "PRAGMA user_version"), zahl(&kopien[0], "SELECT COUNT(*) FROM sqlite_schema WHERE name='logos'")), (1, 8, 0));
    let pdf = |app: &App| inhalt(&app.call("invoice.pdf", &json!({ "company": 1, "id": id })).unwrap());
    assert_eq!(pdf(&app), vorher);
    app.call("logo.set", &json!({ "company": 1, "b64": B64.encode(FOTO) })).unwrap();
    // Auch eine Sicherung aus 0.5.0 lässt sich noch einspielen, dann ohne Logo
    app.restore(&kopien[0]).unwrap();
    assert!(app.call("logo.get", &json!({ "company": 1 })).unwrap().is_null() && pdf(&app) == vorher);
}

// ---- Lage auf dem Blatt ----

/// Alle Texte der ersten Seite als Kasten und der Kasten des Logos, jeweils links, oben, rechts, unten
type Kasten = (f64, f64, f64, f64);
fn seite(pdf: &[u8]) -> (Vec<(Kasten, String)>, Option<Kasten>) {
    let s: String = pdf.iter().map(|b| *b as char).collect();
    let erste = s.split("endstream").next().unwrap();
    let (mut texte, mut logo) = (vec![], None);
    for z in erste.lines() {
        let w: Vec<&str> = z.split(' ').collect();
        let n = |i: usize| w[i].parse::<f64>().unwrap();
        if z.starts_with("BT ") {
            let h = w[15].trim_matches(['<', '>']);
            let t: String = (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap() as char).collect();
            let (size, x, y) = (n(2), n(12), pdf::H - n(13));
            let breite = pdf::width(&t, size, if w[1] == "/F2" { Font::Bold } else { Font::Sans });
            texte.push(((x, y - size * 0.75, x + breite, y + size * 0.22), t));
        } else if z.ends_with(" Do Q") {
            let (bw, bh, x, y) = (n(1), n(4), n(5), n(6));
            logo = Some((x, pdf::H - y - bh, x + bw, pdf::H - y));
        }
    }
    (texte, logo)
}

#[test]
fn ueberdeckt_nichts_auch_nicht_bei_langen_namen() {
    let namen = ["Moser", "Prüfwerk für besonders lange Firmennamen mit Umlaut Äöü Moser Töchter",
        "Prüfwerk für besonders lange Firmennamen mit Umlaut Äöü Moser Töchter und Partner Gesellschaft für Beratung im Handwerk mbH und Compagnie Kommanditgesellschaft",
        "Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamtengesellschaftmitbeschränkterhaftung"];
    let bild = |b: u32, h: u32| Bild { breite: b, hoehe: h, rgba: vec![120; (b * h * 4) as usize] };
    for name in namen.iter().map(|n| n.to_string()).chain(["Sehr lang ".repeat(120).trim().to_string()]) {
        for owner in ["", "Mia Moser", "Mia Moser, Ella Beispiel, Ria Muster, Lea Probe und Eva Erfunden als gemeinschaftliche Inhaberinnen"] {
            for logo in [bild(708, 100), bild(75, 300), bild(425, 180), bild(16, 16), bild(708, 300)] {
                let (soll_b, soll_h) = logo.mass();
                let (t, l) = seite(&pdf::letter(&Letter { name: name.clone(), owner: owner.into(), street: "Prüfweg 2".into(), place: "8000 Musterdorf".into(), to: vec!["Kundin AG".into(), "Weg 1".into(), "3000 Ort".into()],
                    title: "Rechnung 7".into(), facts: vec![("Rechnungsnummer".into(), "7".into())], stamp: "ENTWURF".into(), logo: Some(logo), ..Letter::default() }));
                let kopf: Vec<&(Kasten, String)> = t.iter().filter(|x| x.0.3 < 130.0).collect();
                let wort = |s: &str| s.replace(' ', "");
                let gelesen: String = kopf.iter().map(|x| wort(&x.1)).collect();
                // Der ganze Name und der ganze Inhaber stehen da, mit und ohne Logo
                if name.len() < 1_000 {
                    assert_eq!(gelesen, wort(&name) + &wort(owner));
                    let l = l.expect("das Logo passt neben den Namen");
                    assert!((l.2 - l.0 - soll_b).abs() < 0.02 && (l.3 - l.1 - soll_h).abs() < 0.02, "Seitenverhältnis");
                    assert!(l.0 >= 373.0 - 0.02 && l.1 >= 20.0 - 0.02 && l.2 <= pdf::W - 52.0 + 0.02 && l.3 <= 92.0 + 0.02, "fester Bereich: {l:?}");
                    for (k, s) in &t {
                        assert!(k.2 <= l.0 || k.0 >= l.2 || k.3 <= l.1 || k.1 >= l.3, "„{s}“ liegt unter dem Logo: {k:?} {l:?}");
                    }
                    // Name und Inhaber enden über der Absenderzeile
                    assert!(kopf.iter().all(|x| x.0.3 < 128.0));
                } else {
                    assert!(l.is_none(), "ein Name, der neben keinem Logo Platz hat, geht vor");
                }
            }
        }
    }
}

#[test]
fn nur_auf_der_ersten_seite_und_nie_im_zahlteil() {
    let t = firma(App::open(None, Box::new(Leer)).unwrap(), "CH", "Prüfwerk Moser");
    t.logo(&gemalt(600, 200, |x, _| halb(x, 600)));
    let items: Vec<Value> = (0..40).map(|i| json!({ "text": format!("Termin {i}"), "qty": 1000, "unit": "Std.", "price": 12_345, "rate": "8.1" })).collect();
    let id = t.call("invoice.save", json!({ "kind": "rechnung", "contact_id": t.kunde, "date": "2026-03-15", "service_date": "2026-03-10", "due_date": "2026-04-15", "tax_mode": "regel", "items": items }))["id"].clone();
    let p = t.pdf(&t.stellen(&id));
    let d = lopdf::Document::load_mem(&p).unwrap();
    let seiten: Vec<bool> = d.get_pages().values().map(|s| hat(&d.get_page_content(*s).unwrap(), " Do Q")).collect();
    assert!(seiten.len() >= 2 && seiten[0] && seiten[1..].iter().all(|x| !x), "{seiten:?}");
}
