//! Der eingebaute PDF-Leser (Windows) muss dieselben Belegdaten liefern wie PDFKit (Mac).
#![cfg(any(target_os = "macos", target_os = "windows"))]
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use bp_core::{api::App, extract::{extract, Context, Recognizer}};
use bp_recognition::{pdftext::PdfText, SystemRecognizer};
use serde_json::json;

#[test]
fn pdf_leser_findet_dieselben_felder_wie_das_system() {
    let app = App::open(None, Box::new(SystemRecognizer)).unwrap();
    let co = app.call("company.create", &json!({ "demo": true, "chart": "SKR03" })).unwrap()["id"].clone();
    let mut files: Vec<(String, Vec<u8>)> = vec![];
    for f in app.call("demo.files", &json!({})).unwrap().as_array().unwrap() {
        files.push((f["name"].as_str().unwrap().into(), B64.decode(f["b64"].as_str().unwrap()).unwrap()));
    }
    for status in ["neu", "gebucht"] {
        for d in app.call("doc.list", &json!({ "company": co, "status": status })).unwrap().as_array().unwrap() {
            let d = app.call("doc.get", &json!({ "company": co, "id": d["id"] })).unwrap();
            let f = app.call("doc.file", &json!({ "company": co, "file_id": d["file_id"] })).unwrap();
            files.push((format!("{} {}", d["partner"], d["number"]), B64.decode(f["b64"].as_str().unwrap()).unwrap()));
        }
    }
    files.retain(|f| f.1.starts_with(b"%PDF"));
    assert!(files.len() > 15, "nur {} PDFs", files.len());
    let check = |(name, bytes): &(String, Vec<u8>)| {
        let own = PdfText::open(bytes).expect(name);
        let sys = SystemRecognizer.analyze(bytes, "application/pdf").unwrap();
        let mine: Vec<_> = (0..sys.page_count).flat_map(|i| own.page(i)).collect();
        let (a, b) = (extract(&mine, &Context::default()), extract(&sys.lines, &Context::default()));
        let values = |e: &bp_core::extract::Extracted| e.fields.iter().map(|(k, f)| (k.clone(), f.value.clone())).collect::<Vec<_>>();
        assert_eq!(values(&a), values(&b), "{name}\n--- eigener Leser\n{}\n--- System\n{}", a.text, b.text);
        assert_eq!(a.taxes, b.taxes, "{name}");
        // Die markierte Fundstelle liegt an derselben Stelle. PDFKit fasst Beschriftung und Wert zusammen, dort ist sie nur geschätzt.
        for (k, f) in &a.fields {
            if let (Some(x), Some(y)) = (&f.bbox, &b.fields[k].bbox) {
                assert!(x.x < y.x + y.w && y.x < x.x + x.w && (x.y - y.y).abs() < 0.012, "{name} {k}: {x:?} / {y:?}");
            }
        }
    };
    std::thread::scope(|s| {
        for part in files.chunks(files.len().div_ceil(4)) {
            s.spawn(move || part.iter().for_each(check));
        }
    });
}

#[test]
fn kaputte_pdfs_bringen_nichts_zum_absturz() {
    assert!(PdfText::open(b"%PDF-1.7 kaputt").is_none_or(|p| p.page(0).is_empty()));
}
