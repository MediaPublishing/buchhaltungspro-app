//! Eine Datenbank, die die erste Fassung der App selbst angelegt hat, muss nach dem Umbau dieselben Zahlen liefern.
use bp_core::api::App;
use bp_recognition::SystemRecognizer;
use serde_json::{json, Value};

#[test]
fn datenbank_der_ersten_fassung_liefert_dieselben_zahlen() {
    let dir = std::env::temp_dir().join(format!("bp-v1-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("alt.sqlite");
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/daten/version1.sqlite"), &path).unwrap();
    let old = App::open(Some(&path), Box::new(SystemRecognizer)).unwrap();
    // Dieselben Demodaten, mit der heutigen Fassung angelegt
    let new = App::open(None, Box::new(SystemRecognizer)).unwrap();
    new.seed_if_empty().unwrap();
    let both = |m: &str, p: Value| {
        let mut p = p;
        p["company"] = json!(1);
        (old.call(m, &p).unwrap(), new.call(m, &p).unwrap())
    };
    for (from, to) in [("2026-10-01", "2026-10-31"), ("2026-11-01", "2026-11-30"), ("2026-12-01", "2026-12-31"), ("2026-01-01", "2026-12-31")] {
        for id in ["euer", "bwa", "susa", "ustva", "op"] {
            let (a, b) = both("report", json!({ "id": id, "from": from, "to": to }));
            let cells = |r: &Value| r["rows"].as_array().unwrap().iter().map(|x| x["cells"].clone()).collect::<Vec<_>>();
            assert_eq!(cells(&a), cells(&b), "{id} {from}");
        }
    }
    // Gestellte Rechnungen zeigen weiter ihr abgelegtes PDF
    let list = old.call("invoice.list", &json!({ "company": 1 })).unwrap();
    let booked: Vec<&Value> = list.as_array().unwrap().iter().filter(|i| i["document_id"].is_i64()).collect();
    assert!(!booked.is_empty());
    for i in booked {
        let d = old.call("doc.get", &json!({ "company": 1, "id": i["document_id"] })).unwrap();
        let file = old.call("doc.file", &json!({ "company": 1, "file_id": d["file_id"] })).unwrap();
        let pdf = old.call("invoice.pdf", &json!({ "company": 1, "id": i["id"] })).unwrap();
        assert!(file["b64"] == pdf["b64"], "PDF zu {}", i["number"]);
    }
    // Windows löscht keine geöffneten Dateien
    drop(old);
    std::fs::remove_dir_all(&dir).unwrap();
}
