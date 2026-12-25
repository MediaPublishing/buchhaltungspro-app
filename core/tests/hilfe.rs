//! Die Hilfetexte liegen in hilfe/hilfe.json, für App und Webseite. Hier steht, was für sie gelten muss.
use serde_json::Value;
use std::collections::HashSet;

fn projekt(datei: &str) -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(datei)).unwrap()
}

#[test]
fn jeder_bildschirm_hat_hilfe_und_jeder_verweis_ein_ziel() {
    let h: Value = serde_json::from_str(&projekt("hilfe/hilfe.json")).unwrap();
    // Die Bildschirme stehen in main.tsx, der erste Start kommt dazu
    let main = projekt("ui/src/main.tsx");
    let views = main.split_once("const VIEWS").unwrap().1.split_once("= {").unwrap().1.split_once('}').unwrap().0;
    let mut soll: HashSet<&str> = views.split(',').map(|x| x.split(':').next().unwrap().trim()).collect();
    soll.insert("start");
    let screens = h["bildschirme"].as_object().unwrap();
    assert!(soll.len() > 20);
    assert_eq!(screens.keys().map(String::as_str).collect::<HashSet<_>>(), soll);

    let faq = h["faq"].as_array().unwrap();
    let ids: HashSet<&str> = faq.iter().map(|f| f["id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), faq.len(), "jede Frage hat ihren eigenen Namen");
    for f in faq {
        assert!(["frage", "thema", "suche"].iter().all(|k| f[k].as_str().is_some_and(|s| !s.is_empty())), "{f}");
        assert!(f["antwort"].as_array().is_some_and(|a| !a.is_empty()), "{f}");
    }
    for (name, s) in screens {
        let kurz = s["kurz"].as_str().unwrap();
        assert!(!kurz.is_empty() && kurz.chars().count() < 200, "{name}: kurz bleiben");
        assert!((1..=4).contains(&s["schritte"].as_array().unwrap().len()), "{name}");
        for id in s["faq"].as_array().unwrap() {
            assert!(ids.contains(id.as_str().unwrap()), "{name} verweist auf {id}");
        }
    }
}

/// Solange der Prüfstand offen ist, sagt es auch die Hilfe
#[test]
fn hilfe_verspricht_keine_amtliche_pruefung() {
    let h: Value = serde_json::from_str(&projekt("hilfe/hilfe.json")).unwrap();
    let text = |id: &str| h["faq"].as_array().unwrap().iter().find(|f| f["id"] == id).unwrap()["antwort"].to_string();
    for (stand, frage) in [("xrechnung", "e-rechnung"), ("sepa", "sepa"), ("datev", "steuerberatung")] {
        if bp_core::pruefstand::get(stand).unwrap().proof.is_empty() {
            assert!(text(frage).contains("nicht amtlich geprüft"), "{frage}");
        }
    }
    assert!(text("gobd").starts_with("[\"Nein."));
    assert!(text("umstieg-lexware-sevdesk").contains("nicht mit einem echten Export"));
}
