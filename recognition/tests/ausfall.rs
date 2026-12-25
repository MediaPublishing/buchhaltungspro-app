//! Die echte Texterkennung des Systems fällt aus und kommt wieder. Eigene Datei, weil die Umgebungsvariable für das ganze Testprogramm gilt.
#![cfg(any(target_os = "macos", target_os = "windows"))]
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use bp_core::api::App;
use bp_recognition::SystemRecognizer;
use serde_json::{json, Value};

#[test]
fn beleg_uebersteht_den_ausfall_der_texterkennung() {
    let dir = std::env::temp_dir().join(format!("bp-ausfall-{}", std::process::id()));
    let ordner = dir.join("Belege");
    std::fs::create_dir_all(&ordner).unwrap();
    let geht = dir.join("geht.txt");
    std::env::set_var("BP_PRUEF_TEXTERKENNUNG", &geht);

    let app = App::open(None, Box::new(SystemRecognizer)).unwrap();
    let co = app.call("company.create", &json!({ "name": "Prüfwerk", "chart": "SKR03" })).unwrap()["id"].clone();
    let call = |m: &str, mut p: Value| {
        p["company"] = co.clone();
        app.call(m, &p).unwrap_or_else(|e| panic!("{m}: {e}"))
    };
    let foto = include_bytes!("../../demo-assets/kassenbon.jpg");
    let r = call("doc.import", json!({ "name": "Bon.jpg", "b64": B64.encode(foto) }));
    assert_eq!((&r["duplicate"], &r["unread"]), (&json!(false), &json!(true)));
    let d = call("doc.get", json!({ "id": r["id"] }));
    assert_eq!((&d["status"], &d["partner"], &d["gross"], &d["read_method"]), (&json!("neu"), &json!(""), &json!(0), &json!("nicht gelesen")));
    // Das Bild ist trotzdem da, der Hinweis ist deutsch
    assert_eq!(d["pages"].as_array().unwrap().len(), 1);
    let hinweis = d["fields"]["unread"].as_str().unwrap();
    assert!(hinweis.contains("Texterkennung") && !hinweis.to_lowercase().contains("error"), "{hinweis}");
    let datei = call("doc.file", json!({ "file_id": d["file_id"] }));
    assert_eq!(B64.decode(datei["b64"].as_str().unwrap()).unwrap(), foto);

    // Belegordner: ein zweites Foto kommt genauso an, dasselbe Foto bleibt eine Dublette
    std::fs::write(ordner.join("Essen.jpg"), include_bytes!("../../demo-assets/bewirtung.jpg")).unwrap();
    std::fs::write(ordner.join("Bon noch einmal.jpg"), foto).unwrap();
    call("inbox.set", json!({ "path": ordner.display().to_string() }));
    // Halb geschriebene Dateien wartet der Belegordner ab
    std::thread::sleep(std::time::Duration::from_millis(2500));
    let s = call("inbox.scan", json!({}));
    assert_eq!((s["added"].as_i64(), s["unread"].as_i64(), s["duplicates"].as_i64(), s["failed"].as_array().unwrap().len()), (Some(1), Some(1), Some(1), 0), "{s}");
    assert_eq!(call("doc.list", json!({ "status": "neu" })).as_array().unwrap().len(), 2);

    // Die Texterkennung geht wieder
    std::fs::write(&geht, "ja").unwrap();
    let d = call("doc.reread", json!({ "id": r["id"] }));
    assert!(d["fields"]["unread"].is_null() && d["gross"].as_i64().unwrap() > 0 && d["read_method"] == "Texterkennung (Foto)", "{d}");
    let _ = std::fs::remove_file(ordner.join("Übernommen/Essen.jpg"));
    let _ = std::fs::remove_file(ordner.join("Übernommen/Bon noch einmal.jpg"));
    for p in [geht.clone(), ordner.join("Übernommen"), ordner.clone(), dir.clone()] {
        let _ = if p.is_dir() { std::fs::remove_dir(p) } else { std::fs::remove_file(p) };
    }
}
