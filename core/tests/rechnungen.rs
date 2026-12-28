//! Rechnungen, Angebote, Stornos und Mahnungen in Österreich und der Schweiz.
//! Jeder Steuerfall entsteht als PDF, die Prüfung liest den Text wieder heraus und vergleicht ihn mit den Pflichtangaben
//! aus reference/laender/oesterreich.md Abschnitt 8 und schweiz.md Abschnitt 7. Namen und Nummern sind erfunden, die IBAN sind Muster.
//! Mit BP_PDF_ORDNER legt der Test alle PDF-Dateien zum Ansehen dort ab.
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

const QR_IBAN: &str = "CH4431999123000889012";
const IBAN_CH: &str = "CH5800791123000889012";
const UID_AT: &str = "ATU10223006";
const UID_CH: &str = "CHE-109.322.551";

/// Text aller Seiten in der Reihenfolge, in der er geschrieben wurde. Eine Zeile je Textstück.
fn text(pdf: &[u8]) -> Vec<String> {
    let roh = String::from_utf8_lossy(pdf);
    let zeichen = |b: u8| match b { 0x80 => '€', 0x82 => '‚', 0x84 => '„', 0x91 => '‘', 0x92 => '’', 0x93 => '“', 0x94 => '”', 0x96 => '–', b => b as char };
    roh.lines().filter_map(|l| l.split_once("Tm <")?.1.split_once("> Tj")).map(|(h, _)| h.as_bytes().chunks(2).map(|c| zeichen(u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap())).collect()).collect()
}

struct F {
    app: App,
    co: i64,
    name: String,
    kunde: i64,
}

impl F {
    fn neu(name: &str, land: &str, extra: Value) -> F {
        let app = App::open(None, Box::new(Leer)).unwrap();
        let mut p = if land == "AT" {
            json!({ "street": "Prüfgasse 2", "zip": "1010", "city": "Musterstadt", "vat_id": UID_AT, "iban": "AT611904300234573201", "tax_no": "" })
        } else {
            json!({ "street": "Prüfweg 2a", "zip": "8000", "city": "Musterdorf", "vat_id": UID_CH, "iban": QR_IBAN })
        };
        p["name"] = json!("Prüfwerk Moser");
        p["land"] = json!(land);
        extra.as_object().unwrap().iter().for_each(|(k, v)| p[k] = v.clone());
        let co = app.call("company.create", &p).unwrap()["id"].as_i64().unwrap();
        F { app, co, name: format!("{land}-{name}"), kunde: 0 }
    }
    fn versuch(&self, m: &str, mut p: Value) -> Result<Value, String> {
        p["company"] = json!(self.co);
        self.app.call(m, &p)
    }
    fn call(&self, m: &str, p: Value) -> Value {
        self.versuch(m, p).unwrap_or_else(|e| panic!("{} {m}: {e}", self.name))
    }
    fn kunde(&mut self, p: Value) {
        self.kunde = self.call("contact.save", p)["id"].as_i64().unwrap();
    }
    fn entwurf(&self, kind: &str, fall: &str, datum: &str, items: Value) -> i64 {
        self.call("invoice.save", json!({ "kind": kind, "contact_id": self.kunde, "date": datum, "service_date": datum, "due_date": "2026-12-15", "tax_mode": fall, "intro": "vielen Dank für den Auftrag.", "outro": "Bis bald.", "items": items }))["id"].as_i64().unwrap()
    }
    fn fragen(&self, id: i64) -> Vec<String> {
        self.call("invoice.check", json!({ "id": id }))["fragen"].as_array().unwrap().iter().map(|f| f["id"].as_str().unwrap().to_string()).collect()
    }
    fn fehlt(&self, id: i64) -> Vec<String> {
        self.call("invoice.check", json!({ "id": id }))["fehlt"].as_array().unwrap().iter().map(|f| f.as_str().unwrap().to_string()).collect()
    }
    fn stellen(&self, id: i64) -> Value {
        self.call("invoice.issue", json!({ "id": id, "bestaetigt": self.fragen(id) }))
    }
    fn bytes(&self, was: &str, v: &Value) -> Vec<u8> {
        let b = B64.decode(v["b64"].as_str().unwrap()).unwrap();
        if let Some(o) = std::env::var_os("BP_PDF_ORDNER") {
            std::fs::write(std::path::Path::new(&o).join(format!("{}-{was}.pdf", self.name)), &b).unwrap();
        }
        b
    }
    fn pdf(&self, was: &str, id: &Value) -> Vec<String> {
        text(&self.bytes(was, &self.call("invoice.pdf", json!({ "id": id }))))
    }
    /// Konto, Soll, Haben und Steuerschlüssel der Buchung zu einer Rechnung, Kundenkonto ausgenommen
    fn erloese(&self, r: &Value) -> Vec<(String, i64)> {
        let d = self.call("doc.get", json!({ "id": r["document_id"] }));
        let e = self.call("entry.get", json!({ "id": d["entry_id"] }));
        e["lines"].as_array().unwrap().iter().filter(|l| l["credit"].as_i64().unwrap_or(0) != 0).map(|l| (l["account"].as_str().unwrap().to_string(), l["credit"].as_i64().unwrap())).collect()
    }
}

/// Drei Stunden zu 100 und zwei Bücher zu 25, netto 350
fn posten(erster: Value, zweiter: Value) -> Value {
    json!([{ "text": "Beratung", "qty": 3000, "unit": "Std.", "price": 10000, "rate": erster }, { "text": "Fachbuch", "qty": 2000, "unit": "Stk.", "price": 2500, "rate": zweiter }])
}
fn hat(t: &[String], was: &[&str]) {
    let alles = t.join(" ");
    for w in was {
        assert!(alles.contains(w), "„{w}“ fehlt in:\n{}", t.join("\n"));
    }
}
fn hat_nicht(t: &[String], was: &[&str]) {
    let alles = t.join(" ");
    for w in was {
        assert!(!alles.contains(w), "„{w}“ steht in:\n{}", t.join("\n"));
    }
}

/// Jeder Steuerfall in Österreich. 20 % von 300,00 sind 60,00 und 10 % von 50,00 sind 5,00, zusammen 415,00.
#[test]
fn oesterreich_jeder_steuerfall() {
    let kunde = json!({ "name": "Kundin GmbH", "is_customer": true, "street": "Weg 9", "zip": "80000", "city": "Beispielort", "country": "DE", "vat_id": "DE999000151" });
    let mut f = F::neu("faelle", "AT", json!({}));
    f.kunde(kunde.clone());
    // Fall, Hinweis, Buchung
    for (fall, hinweis, buchung) in [
        ("regel", "", vec![("4000", 30000), ("3500", 6000), ("4010", 5000), ("3500", 500)]),
        ("bau", "Die Umsatzsteuerschuld geht auf den Leistungsempfänger über (Reverse Charge System)", vec![("4070", 35000)]),
        ("eudl", "Die Umsatzsteuerschuld geht auf den Leistungsempfänger über (Reverse Charge System)", vec![("4111", 35000)]),
        ("igl", "Umsatzsteuerfreie innergemeinschaftliche Lieferung", vec![("4100", 35000)]),
        ("ausfuhr", "Steuerfreie Ausfuhrlieferung", vec![("4050", 35000)]),
        ("drittland", "Leistung in Österreich nicht steuerbar", vec![("4210", 35000)]),
    ] {
        let voll = fall == "regel";
        let items = if voll { posten(json!(20), json!(10)) } else { posten(json!(0), json!(0)) };
        let r = f.stellen(f.entwurf("rechnung", fall, "2026-11-03", items.clone()));
        let t = f.pdf(&format!("{fall}-rechnung"), &r["id"]);
        hat(&t, &["Prüfwerk Moser", "Prüfgasse 2", "1010 Musterstadt", UID_AT, "Kundin GmbH", "Weg 9", "80000 Beispielort", "UID DE999000151", r["number"].as_str().unwrap(), "03.11.2026", "Leistungsdatum", "Beratung", "3 Std.", "Bequem bezahlen"]);
        if voll {
            hat(&t, &["Nettobetrag 350,00 €", "zzgl. 20 % USt auf 300,00 60,00 €", "zzgl. 10 % USt auf 50,00 5,00 €", "Rechnungsbetrag 415,00 €"]);
        } else {
            hat(&t, &["Rechnungsbetrag 350,00 €"]);
            hat(&[t.join(" ").replace("  ", " ")], &[hinweis]);
            hat_nicht(&t, &["zzgl.", "20 %"]);
        }
        hat_nicht(&t, &["§ 13b", "§ 19 UStG", "§ 4 UStG", "USt-IdNr", "Zahlteil", "MWST"]);
        assert_eq!(f.erloese(&r), buchung.iter().map(|(k, b)| (k.to_string(), *b)).collect::<Vec<_>>(), "{fall}");
        // Storno und Angebot tragen dieselben Angaben
        let s = f.call("invoice.cancel", json!({ "id": r["id"], "date": "2026-11-04" }));
        let t = f.pdf(&format!("{fall}-storno"), &s["id"]);
        hat(&t, &["Stornorechnung", UID_AT, r["number"].as_str().unwrap(), if voll { "-415,00 €" } else { "-350,00 €" }, hinweis]);
        let a = f.stellen(f.entwurf("angebot", fall, "2026-11-03", items));
        hat(&f.pdf(&format!("{fall}-angebot"), &a["id"]), &["Angebotssumme", hinweis]);
    }

    let mut f = F::neu("klein", "AT", json!({ "small_business": true, "vat_id": "" }));
    f.kunde(kunde.clone());
    let r = f.stellen(f.entwurf("rechnung", "klein", "2026-11-03", posten(json!(0), json!(0))));
    let t = f.pdf("rechnung", &r["id"]);
    hat(&t, &["Umsatzsteuerfrei aufgrund der Kleinunternehmerregelung", "350,00 €"]);
    assert_eq!(f.erloese(&r), [("4062".to_string(), 35000)]);

    let mut f = F::neu("befreit", "AT", json!({ "vat_exempt": "19" }));
    f.kunde(kunde);
    let r = f.stellen(f.entwurf("rechnung", "befreit", "2026-11-03", posten(json!(0), json!(0))));
    hat(&f.pdf("rechnung", &r["id"]), &["Umsatzsteuerfrei gemäß § 6 Abs. 1 Z 19 UStG 1994"]);
    assert_eq!(f.erloese(&r), [("4064".to_string(), 35000)]);
}

/// Jeder Steuerfall in der Schweiz. 8.1 % von 300.00 sind 24.30 und 2.6 % von 50.00 sind 1.30, zusammen 375.60.
#[test]
fn schweiz_jeder_steuerfall() {
    let kunde = json!({ "name": "Kundin AG", "is_customer": true, "street": "Dorfplatz 9", "zip": "3000", "city": "Beispielort", "country": "CH", "vat_id": "" });
    let mut f = F::neu("faelle", "CH", json!({}));
    f.kunde(kunde.clone());
    for (fall, hinweis, buchung) in [
        ("regel", "", vec![("3400", 30000), ("2200", 2430), ("3200", 5000), ("2200", 130)]),
        ("ausfuhr", "Ausfuhrlieferung, von der Steuer befreit (Art. 23 MWSTG)", vec![("3200", 35000)]),
        ("ausland", "Leistungsort im Ausland, nicht der Schweizer MWST unterliegend (Art. 8 MWSTG)", vec![("3400", 35000)]),
        ("ausgenommen", "Von der Steuer ausgenommen (Art. 21 MWSTG)", vec![("3400", 35000)]),
    ] {
        let voll = fall == "regel";
        let mut items = if voll { posten(json!(8.1), json!(2.6)) } else { posten(json!(0), json!(0)) };
        if voll {
            items[1]["konto"] = json!("erloese_handel");
        }
        let r = f.stellen(f.entwurf("rechnung", fall, "2026-11-03", items.clone()));
        let t = f.pdf(&format!("{fall}-rechnung"), &r["id"]);
        hat(&t, &["Prüfwerk Moser", "8000 Musterdorf", "CHE-109.322.551 MWST", "Kundin AG", "3000 Beispielort", r["number"].as_str().unwrap(), "03.11.2026", "Leistungsdatum", "Zahlteil", "Empfangsschein", "Annahmestelle", "Vor der Einzahlung abzutrennen", "Zahlbar durch"]);
        if voll {
            hat(&t, &["Nettobetrag CHF 350.00", "zzgl. 8,1 % MWST auf 300.00 CHF 24.30", "zzgl. 2,6 % MWST auf 50.00 CHF 1.30", "Rechnungsbetrag CHF 375.60", "Betrag CHF 375.60"]);
        } else {
            hat(&t, &["Rechnungsbetrag CHF 350.00", hinweis]);
            hat_nicht(&t, &["zzgl.", "8,1 %"]);
        }
        hat_nicht(&t, &["€", "§", "USt", "Umsatzsteuer", "GiroCode", "ß"]);
        assert_eq!(f.erloese(&r), buchung.iter().map(|(k, b)| (k.to_string(), *b)).collect::<Vec<_>>(), "{fall}");
        let s = f.call("invoice.cancel", json!({ "id": r["id"], "date": "2026-11-04" }));
        let t = f.pdf(&format!("{fall}-storno"), &s["id"]);
        hat(&t, &["Stornorechnung", "CHE-109.322.551 MWST", if voll { "CHF -375.60" } else { "CHF -350.00" }, hinweis]);
        hat_nicht(&t, &["Zahlteil"]);
        let a = f.stellen(f.entwurf("angebot", fall, "2026-11-03", items));
        let t = f.pdf(&format!("{fall}-angebot"), &a["id"]);
        hat(&t, &["Angebotssumme", hinweis]);
        hat_nicht(&t, &["Zahlteil"]);
    }

    // Saldosteuersatz: Auf der Rechnung steht der gesetzliche Satz, gebucht wird brutto ohne Steuerzeile
    let mut f = F::neu("saldo", "CH", json!({ "vat_mode": "saldo" }));
    f.call("company.update", json!({ "saldo": { "saetze": ["6.2"] } }));
    f.kunde(kunde.clone());
    let r = f.stellen(f.entwurf("rechnung", "regel", "2026-11-03", posten(json!(8.1), json!(8.1))));
    // 8.1 % von 350.00 sind 28.35
    hat(&f.pdf("rechnung", &r["id"]), &["zzgl. 8,1 % MWST CHF 28.35", "CHF 378.35", "CHE-109.322.551 MWST"]);
    assert_eq!(f.erloese(&r), [("3400".to_string(), 37835)]);

    // Ohne Steuerpflicht steht nirgends ein Wort zur MWST, auch nicht hinter der eigenen Nummer
    let mut f = F::neu("ohne", "CH", json!({ "vat_mode": "keine", "iban": IBAN_CH }));
    f.kunde(kunde);
    let r = f.stellen(f.entwurf("rechnung", "keine", "2026-11-03", posten(json!(0), json!(0))));
    let t = f.pdf("rechnung", &r["id"]);
    hat(&t, &["CHF 350.00", UID_CH, "Zahlteil", "RF"]);
    hat_nicht(&t, &["MWST", "Steuer", "zzgl."]);
    assert_eq!(f.erloese(&r), [("3400".to_string(), 35000)]);
}

/// Fehlt eine Pflichtangabe, bleibt es beim Entwurf und die App nennt sie beim Namen.
#[test]
fn vor_dem_stellen_sagt_die_app_was_fehlt() {
    let mut f = F::neu("fehlt", "AT", json!({ "vat_id": "" }));
    f.kunde(json!({ "name": "Ohne Anschrift", "is_customer": true, "country": "AT" }));
    // 345,00 netto sind 414,00 brutto und damit über 400 €
    let eine = |preis: i64, satz: Value| json!([{ "text": "Beratung", "qty": 1000, "unit": "", "price": preis, "rate": satz }]);
    let gross = f.entwurf("rechnung", "regel", "2026-11-03", eine(34500, json!(20)));
    let l = f.fehlt(gross);
    assert!(l.len() == 2 && l[0].contains("„Ohne Anschrift“ fehlt die Anschrift") && l[1].contains("deine UID"), "{l:?}");
    assert_eq!(f.versuch("invoice.issue", json!({ "id": gross })).unwrap_err(), l[0]);
    assert_eq!(f.call("invoice.get", json!({ "id": gross }))["status"], "entwurf");
    // 300,00 netto sind 360,00 brutto, dafür genügt die kurze Rechnung
    let klein = f.entwurf("rechnung", "regel", "2026-11-03", eine(30000, json!(20)));
    assert_eq!(f.fehlt(klein), Vec::<String>::new());
    f.stellen(klein);
    let l = f.fehlt(f.entwurf("rechnung", "igl", "2026-11-03", eine(10000, json!(0))));
    assert!(l.iter().any(|m| m.contains("fehlt die UID") && m.contains("Warenlieferung")), "{l:?}");
    // Der Satz muss am Tag der Leistung gelten: 4,9 % gibt es seit dem 1.7.2026
    let l = f.fehlt(f.entwurf("rechnung", "regel", "2026-06-30", eine(1000, json!(4.9))));
    assert!(l.len() == 1 && l[0].contains("30.06.2026") && l[0].contains("4,9 %"), "{l:?}");
    assert_eq!(f.fehlt(f.entwurf("rechnung", "regel", "2026-07-01", eine(1000, json!(4.9)))), Vec::<String>::new());
    // Ohne Satz geht in Österreich keine Position
    assert!(f.fehlt(f.entwurf("rechnung", "regel", "2026-11-03", eine(1000, json!(0))))[0].contains("keinen Steuersatz"));
    assert!(f.versuch("invoice.save", json!({ "tax_mode": "regel", "items": eine(1000, json!(19)) })).unwrap_err().contains("20 %"));

    // Schweiz: Ohne IBAN gibt es keinen Zahlteil. Die App fragt, statt ihn still wegzulassen.
    let mut f = F::neu("fehlt", "CH", json!({ "iban": "" }));
    f.kunde(json!({ "name": "Kundin AG", "is_customer": true, "street": "Weg 1", "zip": "3000", "city": "Ort", "country": "CH" }));
    let r = f.entwurf("rechnung", "regel", "2026-11-03", eine(50000, json!(8.1)));
    assert_eq!((f.fehlt(r), f.fragen(r)), (vec![], vec!["zahlteil".to_string()]));
    let m = f.versuch("invoice.issue", json!({ "id": r })).unwrap_err();
    assert!(m.contains("keinen Zahlteil") && m.contains("IBAN"), "{m}");
    let r = f.stellen(r);
    let t = f.pdf("ohne-iban", &r["id"]);
    hat_nicht(&t, &["Zahlteil", "Empfangsschein"]);
    // Satzwechsel am 1.1.2024
    let l = f.fehlt(f.entwurf("rechnung", "regel", "2024-01-01", eine(1000, json!(7.7))));
    assert!(l[0].contains("01.01.2024") && l[0].contains("8,1, 2,6, 3,8"), "{l:?}");
}

/// Mahnung mit Zins und Gebühr. Der Zahlteil trägt den ganzen Betrag, gebucht wird davon nichts.
#[test]
fn mahnung_je_land() {
    for (land, satz) in [("AT", json!(20)), ("CH", json!(8.1))] {
        let mut f = F::neu("mahnung", land, json!({}));
        f.kunde(json!({ "name": "Kundin", "is_customer": true, "street": "Weg 1", "zip": "3000", "city": "Ort", "country": land, "vat_id": if land == "AT" { UID_AT } else { "" } }));
        let r = f.stellen(f.entwurf("rechnung", "regel", "2026-01-05", json!([{ "text": "Beratung", "qty": 1000, "unit": "", "price": 100000, "rate": satz }])));
        let z = f.call("invoice.zins", json!({ "id": r["id"] }));
        let zins = z["zins"].as_i64().unwrap();
        let heute = f.app.call("bootstrap", &json!({})).unwrap()["today"].as_str().unwrap().to_string();
        assert_eq!(zins > 0, heute.as_str() > "2026-12-15", "{z}");
        let n = f.call("journal", json!({ "from": "2000-01-01", "to": "2099-12-31" })).as_array().unwrap().len();
        let m = f.call("invoice.dun", json!({ "id": r["id"], "zins": true, "gebuehr": 4000 }));
        assert_eq!(m["fehlt"], json!([]));
        let t = text(&f.bytes("mahnung", &m));
        let offen = r["open"].as_i64().unwrap();
        let geld = |c: i64| bp_core::land::Land::von(land).unwrap().geld(c);
        hat(&t, &["Zahlungserinnerung", &geld(offen), &geld(zins), &geld(4000), &format!("Zu zahlen {}", geld(offen + zins + 4000)), "Verzugszins seit 15.12.2026"]);
        if land == "CH" {
            hat(&t, &["Zahlteil", &geld(offen + zins + 4000), "Mahngebühr"]);
            hat_nicht(&t, &["€", "ß"]);
        } else {
            hat(&t, &["Bequem bezahlen", "Betreibungskosten"]);
        }
        assert_eq!(f.call("journal", json!({ "from": "2000-01-01", "to": "2099-12-31" })).as_array().unwrap().len(), n);
        // Ohne Angaben bleibt es beim offenen Betrag
        let t = text(&f.bytes("mahnung-2", &f.call("invoice.dun", json!({ "id": r["id"] }))));
        hat(&t, &["1. Mahnung"]);
        hat_nicht(&t, &["Verzugszins", "Zu zahlen"]);
        assert!(f.versuch("invoice.dun", json!({ "id": r["id"], "gebuehr": -1 })).is_err());
    }
}

/// Lange Rechnungen: Der Zahlteil steht genau einmal, ganz unten auf der letzten Seite, und überdeckt keinen Text.
#[test]
fn zahlteil_auf_jeder_laenge_genau_einmal() {
    // 69 Zeichen, erlaubt sind 70
    let mut f = F::neu("lang", "CH", json!({ "name": "Prüfwerk für besonders lange Firmennamen mit Umlaut Äöü Moser Töchter" }));
    f.kunde(json!({ "name": "Kundin mit einem ebenfalls sehr langen Namen für Sondermaschinen AG", "is_customer": true, "street": "Lange Strasse im hinteren Industriequartier 123b", "zip": "3000", "city": "Beispielort an der Aare", "country": "CH" }));
    let mut seiten = std::collections::BTreeSet::new();
    for n in [1usize, 4, 6, 7, 8, 9, 10, 18, 45] {
        let items: Vec<Value> = (0..n).map(|i| json!({ "text": format!("Position {}", i + 1), "qty": 1000, "unit": "", "price": 10000, "rate": 8.1 })).collect();
        let r = f.stellen(f.entwurf("rechnung", "regel", "2026-11-03", json!(items)));
        let b = f.bytes(&format!("{n:02}-posten"), &f.call("invoice.pdf", json!({ "id": r["id"] })));
        let roh = String::from_utf8_lossy(&b).to_string();
        let p: Vec<&str> = roh.split("stream\n").filter(|s| s.contains(" Tj")).collect();
        let mit: Vec<usize> = p.iter().enumerate().filter(|(_, s)| text(s.as_bytes()).iter().any(|t| t == "Empfangsschein")).map(|x| x.0).collect();
        assert_eq!(mit, [p.len() - 1], "{n} Positionen");
        // Oberhalb des Zahlteils (105 mm sind 297,6 pt) steht nichts, was nicht dazugehört
        let hoehe = |l: &str| l.split("Tm <").next().and_then(|a| a.split_whitespace().last().map(str::to_string)).and_then(|y| y.parse::<f64>().ok());
        for l in p[p.len() - 1].lines().filter(|l| l.contains(" Tj")) {
            let t = text(l.as_bytes()).concat();
            let y = hoehe(l).unwrap();
            assert!(y > 297.6 || !["Position", "Rechnungsbetrag", "Bis bald", "QR-IBAN"].iter().any(|w| t.contains(w)), "{n}: {t} bei {y}");
        }
        seiten.insert(p.len());
    }
    assert!(seiten.contains(&1) && seiten.contains(&2) && seiten.len() > 2, "{seiten:?}");
}

/// Wiederkehrende Rechnungen stellen sich nur von selbst, wenn nichts fehlt und nichts zu bestätigen ist.
#[test]
fn wiederkehrende_rechnung_wartet_bei_offenen_fragen() {
    for (iban, gestellt) in [(QR_IBAN, 1), ("", 0)] {
        let mut f = F::neu("abo", "CH", json!({ "iban": iban }));
        f.kunde(json!({ "name": "Kundin", "is_customer": true, "street": "Weg 1", "zip": "3000", "city": "Ort", "country": "CH" }));
        let heute = f.app.call("bootstrap", &json!({})).unwrap()["today"].clone();
        f.call("recurring.save", json!({ "label": "Wartung", "contact_id": f.kunde, "every": 1, "next_date": heute, "auto": true, "tax_mode": "regel", "items": [{ "text": "Wartung", "qty": 1000, "unit": "", "price": 10000, "rate": 8.1 }] }));
        let r = f.call("recurring.run", json!({}));
        assert_eq!(r["issued"], gestellt, "{r}");
        let l = f.call("invoice.list", json!({}));
        assert_eq!(l.as_array().unwrap().len(), 1);
        assert_eq!(l[0]["status"], if gestellt == 1 { "gestellt" } else { "entwurf" });
    }
}
