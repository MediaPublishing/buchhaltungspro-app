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

/// Hilfe eines Landes, zusammengesetzt wie in ui/src/help.tsx
fn hilfe_des_landes(datei: &str, land: bp_core::land::Land) -> Value {
    let (mut h, x): (Value, Value) = (serde_json::from_str(&projekt("hilfe/hilfe.json")).unwrap(), serde_json::from_str(&projekt(datei)).unwrap());
    let ohne: Vec<&str> = x["ohne"].as_array().unwrap().iter().map(|i| i.as_str().unwrap()).collect();
    let basis = h["faq"].as_array().unwrap().clone();
    for id in &ohne {
        assert!(basis.iter().any(|f| f["id"] == *id), "{id} gibt es nicht");
    }
    let eigene = x["faq"].as_array().unwrap();
    let mut faq: Vec<Value> = basis.into_iter().filter(|f| !ohne.contains(&f["id"].as_str().unwrap())).map(|f| eigene.iter().find(|e| e["id"] == f["id"]).cloned().unwrap_or(f)).collect();
    for e in eigene {
        if !faq.iter().any(|f| f["id"] == e["id"]) {
            faq.push(e.clone());
        }
    }
    h["faq"] = Value::Array(faq);
    for (name, s) in x["bildschirme"].as_object().unwrap() {
        assert!(h["bildschirme"].get(name).is_some(), "Bildschirm {name} gibt es nicht");
        for (k, v) in s.as_object().unwrap() {
            assert!(h["bildschirme"][name].get(k).is_some(), "{name}: {k} gibt es nicht");
            h["bildschirme"][name][k] = v.clone();
        }
    }
    let w = &land.regeln().worte;
    serde_json::from_str(&h.to_string().replace("deiner Steuerberatung", w.mit_berater).replace("deine Steuerberatung", w.den_berater)).unwrap()
}

/// In Österreich und der Schweiz nennt die Hilfe weder deutsches Recht noch deutsche Programme, und jede Lücke steht darin
#[test]
fn hilfe_passt_zum_land_der_firma() {
    let deutsch = ["ELSTER", "DATEV", "XRechnung", "ZUGFeRD", "SKR0", "EÜR", "§", "GoBD", "KoSIT", "Lexware", "sevDesk", "Umsatzsteuer-ID", "800 Euro", "Gewerbesteuer", "zertifi", "amtlich geprüft und", "rechtssicher"];
    let schweiz = ["Finanzamt", "Umsatzsteuer", "€", "GiroCode", "SEPA", "Kleinunternehmer", "Voranmeldung", "FinanzOnline", "Steuerberatung", "Kanzlei", "Kassenbuch", "Mehrwertsteuer-ID"];
    let luecken_at = ["Registrierkasse", "RKSV", "FinanzOnline", "XML", "ebInterface", "Peppol", "Bilanz", "Jahresabschluss", "GmbH", "Jungholz und Mittelberg", "pauschalierte Landwirtschaft", "Photovoltaik", "Dreiecksgeschäfte", "Differenzbesteuerung", "Investitionsfreibetrag", "Gewinnfreibetrag", "Basispauschalierung", "Arbeitsplatzpauschale", "degressive Abschreibung", "Lohnverrechnung", "2027"];
    let luecken_ch = ["ESTV", "eCH-0217", "Jahresrechnung mit Bilanz und Anhang", "Treuhänder", "nicht in Euro oder anderen Währungen", "jährliche Abrechnung mit Raten", "Gruppen", "Meldeverfahren", "Margenbesteuerung", "Option", "Einlageentsteuerung", "Vorsteuerkorrektur und -kürzung", "Privatanteile", "205, 225, 280, 410, 415, 420, 900 und 910", "Pauschalsteuersätze für Gemeinwesen", "Lohnbuchhaltung", "Verrechnungssteuer", "kantonale Regeln", "nur auf Deutsch", "eBill", "Lastschrift", "Alternativen Verfahren"];
    for (datei, land, nie, luecken) in [("hilfe/at.json", bp_core::land::Land::At, vec![], &luecken_at[..]), ("hilfe/ch.json", bp_core::land::Land::Ch, schweiz.to_vec(), &luecken_ch[..])] {
        let h = hilfe_des_landes(datei, land);
        let faq = h["faq"].as_array().unwrap();
        let ids: HashSet<&str> = faq.iter().map(|f| f["id"].as_str().unwrap()).collect();
        assert_eq!(ids.len(), faq.len(), "{datei}: jede Frage hat ihren eigenen Namen");
        for (name, s) in h["bildschirme"].as_object().unwrap() {
            assert!(s["kurz"].as_str().unwrap().chars().count() < 200 && (1..=4).contains(&s["schritte"].as_array().unwrap().len()), "{datei}, {name}: kurz bleiben");
            for id in s["faq"].as_array().unwrap() {
                // Ein Verweis auf ein Thema, das es im Land nicht gibt, fällt in der App weg. Eines muss bleiben.
                assert!(ids.contains(id.as_str().unwrap()) || id == "umstieg-lexware-sevdesk", "{datei}, {name} verweist auf {id}");
            }
            assert!(s["faq"].as_array().unwrap().iter().any(|id| ids.contains(id.as_str().unwrap())), "{datei}, {name}");
        }
        for text in faq.iter().map(|f| format!("{} {} {}", f["thema"], f["frage"], f["antwort"])).chain(h["bildschirme"].as_object().unwrap().iter().map(|(k, s)| format!("{k}: {s}"))) {
            for w in deutsch.iter().chain(&nie) {
                // Die erste Fassung wird in beiden Ländern mit demselben Satz erklärt, er nennt Steuerberatung und Kanzlei
                let ohne_satz = text.replace("Lass deine Steuerberatung oder deinen Treuhänder die erste Abrechnung ansehen.", "").replace("Lass deinen Treuhänder oder deinen Treuhänder die erste Abrechnung ansehen.", "").replace("eine Kanzlei hat sie nicht geprüft", "");
                assert!(!ohne_satz.contains(w), "{datei}: „{w}“ in {text}");
            }
        }
        let text = |id: &str| faq.iter().find(|f| f["id"] == id).unwrap_or_else(|| panic!("{datei}: {id} fehlt"))["antwort"].to_string();
        for l in luecken {
            assert!(text("land-luecken").contains(l), "{datei}: Lücke „{l}“ fehlt");
        }
        assert!(text("land-luecken").contains("die erste Fassung") && text("gobd").starts_with("[\"Nein."), "{datei}");
        assert!(["Region", "leer", "Deutschland, Österreich und der Schweiz"].iter().all(|w| text("land").contains(w)));
    }
    let ch = projekt("hilfe/ch.json");
    assert!(ch.contains("Noch bei keiner Schweizer Bank getestet.") && ch.contains("Mattle, Helbling und Pfaff"));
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
