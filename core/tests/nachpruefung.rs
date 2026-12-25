//! Unabhängige Nachprüfung: Grenzfälle, die der Kernablauf nicht abdeckt.
//! Die Texterkennung ist hier ein Ersatz, der Textzeilen direkt aus der Datei liest. So bleibt jeder Fall klein und nachvollziehbar.
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use bp_core::{
    api::App,
    db,
    extract::{Analysis, PageImage, Recognizer, TextLine},
};
use serde_json::{json, Value};

/// Zeilen der Form `x|y|Text` nach dem PDF-Kennzeichen. Echte PDF-Dateien (eigene Rechnungen) bleiben ohne Text.
struct Zeilen;
impl Recognizer for Zeilen {
    fn analyze(&self, bytes: &[u8], _: &str) -> Result<Analysis, String> {
        let text = String::from_utf8_lossy(bytes);
        let lines = match text.strip_prefix("%PDF-TEST\n") {
            Some(t) => t
                .lines()
                .map(|l| {
                    let p: Vec<&str> = l.splitn(3, '|').collect();
                    TextLine { page: 0, x: p[0].parse().unwrap(), y: p[1].parse().unwrap(), w: 0.01 * p[2].chars().count() as f64, h: 0.015, text: p[2].into() }
                })
                .collect(),
            None => vec![],
        };
        Ok(Analysis { pages: vec![PageImage { mime: "image/png".into(), width: 10, height: 14, bytes: vec![1] }], page_count: 1, lines, method: "Test".into(), ..Default::default() })
    }
}

struct T {
    app: App,
    co: i64,
}

impl T {
    fn new(extra: Value) -> T {
        let app = App::open(None, Box::new(Zeilen)).unwrap();
        let mut p = json!({ "name": "Prüfwerk", "chart": "SKR03", "street": "Weg 1", "zip": "12345", "city": "Musterstadt", "tax_no": "99/815/00000" });
        for (k, v) in extra.as_object().unwrap() {
            p[k] = v.clone();
        }
        let co = app.call("company.create", &p).unwrap()["id"].as_i64().unwrap();
        let t = T { app, co };
        t.call("bank.save", json!({ "name": "Konto", "opening": 1_000_000, "opening_date": "2026-01-01" }));
        t
    }
    fn try_call(&self, m: &str, mut p: Value) -> Result<Value, String> {
        p["company"] = json!(self.co);
        self.app.call(m, &p)
    }
    fn call(&self, m: &str, p: Value) -> Value {
        self.try_call(m, p).unwrap_or_else(|e| panic!("{m}: {e}"))
    }
    fn bank(&self) -> Value {
        self.call("bank.list", json!({}))[0]["id"].clone()
    }
    fn beleg(&self, lines: &[&str]) -> Value {
        let text = format!("%PDF-TEST\n{}", lines.iter().enumerate().map(|(i, l)| format!("0.1|{:.3}|{l}", 0.05 + i as f64 * 0.03)).collect::<Vec<_>>().join("\n"));
        let r = self.call("doc.import", json!({ "name": "beleg.pdf", "b64": B64.encode(text), "direction": "eingang" }));
        assert_eq!(r["duplicate"], false);
        self.call("doc.get", json!({ "id": r["id"] }))
    }
    fn patch(&self, d: &Value, p: Value) -> Value {
        self.call("doc.update", json!({ "id": d["id"], "patch": p }))
    }
    fn umsatz(&self, date: &str, amount: &str, name: &str, purpose: &str) -> Value {
        let csv = format!("Buchungstag;Name;IBAN;Verwendungszweck;Betrag\n{date};{name};;{purpose};{amount}\n");
        self.call("tx.import", json!({ "bank_id": self.bank(), "name": "a.csv", "b64": B64.encode(csv) }))
    }
    fn kunde(&self, name: &str, land: &str, ust: &str) -> Value {
        self.call("contact.save", json!({ "name": name, "is_customer": true, "street": "Straße 5", "zip": "54321", "city": "Ort", "country": land, "vat_id": ust }))["id"].clone()
    }
    fn rechnung(&self, kunde: &Value, date: &str, service: &str, mode: &str, net: i64, rate: i64) -> Result<Value, String> {
        let i = self.try_call("invoice.save", json!({ "kind": "rechnung", "contact_id": kunde, "date": date, "service_date": service, "due_date": date, "tax_mode": mode, "items": [{ "text": "Leistung", "qty": 1000, "unit": "", "price": net, "rate": rate }] }))?;
        self.try_call("invoice.issue", json!({ "id": i["id"] }))
    }
    fn report(&self, id: &str, from: &str, to: &str) -> Value {
        self.call("report", json!({ "id": id, "from": from, "to": to }))
    }
    fn grundlage(&self, kz: &str, from: &str, to: &str) -> String {
        self.report("ustva", from, to)["rows"].as_array().unwrap().iter()
            .find(|r| r["cells"][1]["t"].as_str().is_some_and(|s| s.split(" / ").next() == Some(kz)))
            .map(|r| r["cells"][2]["t"].as_str().unwrap().to_string()).unwrap_or_default()
    }
    fn saldo(&self, account: &str) -> i64 {
        self.call("report", json!({ "id": "konto", "account": account, "from": "2026-01-01", "to": "2026-12-31" }))["meta"]["balance"].as_i64().unwrap()
    }
    fn balanced(&self) {
        assert_eq!(self.report("susa", "2026-01-01", "2026-12-31")["meta"]["balanced"], true);
    }
}

const RECHNUNG: &[&str] = &["Papierwerk Nord GmbH", "Rechnungsnummer: PN-1001", "Rechnungsdatum: 03.11.2026", "Druckerpapier", "Nettobetrag 100,00", "zzgl. 19 % MwSt. 19,00", "Rechnungsbetrag 119,00"];

fn mit<'a>(replace: &[(usize, &'a str)]) -> Vec<&'a str> {
    let mut v: Vec<&'a str> = RECHNUNG.to_vec();
    for (i, s) in replace {
        v[*i] = s;
    }
    v
}

#[test]
fn doppelte_rechnungsnummer_gilt_nicht_als_sicher() {
    let t = T::new(json!({}));
    let a = t.beleg(RECHNUNG);
    t.call("doc.confirm", json!({ "id": a["id"] }));
    // Dieselbe Rechnung noch einmal, aber als andere Datei
    let mut zwei = RECHNUNG.to_vec();
    zwei.push("Kopie");
    let b = t.beleg(&zwei);
    assert!(b["warnings"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains("doppelt")), "{:#}", b["warnings"]);
    let l = t.call("doc.list", json!({ "status": "neu" }));
    assert_eq!(l[0]["safe"], false, "Beleg mit Warnung darf nicht im Stapel gebucht werden");
    assert_eq!(t.call("doc.confirm_safe", json!({}))["count"], 0);
}

#[test]
fn stapel_bucht_den_rest_wenn_ein_beleg_nicht_geht() {
    let t = T::new(json!({}));
    t.call("lock", json!({ "until": "2026-10-31" }));
    t.beleg(RECHNUNG);
    // Liegt im festgeschriebenen Zeitraum
    t.beleg(&mit(&[(1, "Rechnungsnummer: PN-0900"), (2, "Rechnungsdatum: 03.10.2026")]));
    let r = t.call("doc.confirm_safe", json!({}));
    assert_eq!(r["count"], 1, "{r:#}");
}

#[test]
fn gutschrift_mindert_kosten() {
    let t = T::new(json!({}));
    let d = t.beleg(&["Papierwerk Nord GmbH", "Gutschrift", "Belegnummer: GS-2001", "Datum: 10.11.2026", "Rücknahme Druckerpapier zu Rechnung PN-1001", "Nettobetrag 100,00", "zzgl. 19 % MwSt. 19,00", "Gutschriftbetrag 119,00", "Gesamtbetrag 119,00"]);
    assert_eq!(d["gross"], -11900, "Eine Gutschrift ist kein Aufwand");
    assert_eq!(d["positions"][0]["gross"], -11900);
    let l = t.call("doc.list", json!({ "status": "neu" }));
    assert_eq!(l[0]["safe"], false, "Gutschriften bestätigt ein Mensch");
    t.call("doc.confirm", json!({ "id": d["id"] }));
    assert_eq!(t.saldo("1576"), -1900, "Vorsteuer sinkt");
    t.balanced();
}

#[test]
fn abschreibung_bleibt_nach_storno_nicht_verwaist() {
    let t = T::new(json!({}));
    let d = t.beleg(&["Rechnerhaus Süd GmbH", "Rechnungsnummer: RH-77", "Rechnungsdatum: 03.10.2026", "Notebook Aero", "Nettobetrag 1.800,00", "zzgl. 19 % MwSt. 342,00", "Rechnungsbetrag 2.142,00"]);
    assert_eq!(d["positions"][0]["account"], "0420");
    t.call("doc.confirm", json!({ "id": d["id"] }));
    t.call("asset.depreciate", json!({ "year": 2026 }));
    assert_eq!(t.saldo("4830"), 15000);
    match t.try_call("doc.unbook", json!({ "id": d["id"] })) {
        Err(e) => assert!(e.contains("Abschreibung"), "{e}"),
        Ok(_) => {
            assert_eq!(t.saldo("0420"), 0, "Abschreibung ohne Anlage");
            assert_eq!(t.saldo("4830"), 0);
        }
    }
}

#[test]
fn gwg_auf_bestandskonto_wird_abgeschrieben() {
    let t = T::new(json!({}));
    let d = t.beleg(RECHNUNG);
    t.patch(&d, json!({ "positions": [{ "account": "0480", "tax": "VST19", "gross": 11900 }] }));
    t.call("doc.confirm", json!({ "id": d["id"] }));
    let a = t.call("assets", json!({ "year": 2026 }));
    assert_eq!(a.as_array().unwrap().len(), 1, "GWG fehlt im Anlagenverzeichnis und wirkt nie als Ausgabe");
    assert_eq!(a[0]["year_amount"], 10000, "GWG im Jahr der Anschaffung voll");
    t.call("asset.depreciate", json!({ "year": 2026 }));
    assert_eq!((t.saldo("0480"), t.saldo("4855")), (0, 10000));
}

#[test]
fn skonto_mindert_auch_13b() {
    let t = T::new(json!({}));
    let d = t.beleg(&["Nimbus Hosting Ltd.", "VAT IE1234567T", "Invoice No. NH-7781", "Invoice date 1 Nov 2026", "Total 1000.00 EUR", "Reverse charge: customer to account for VAT"]);
    assert_eq!(d["positions"][0]["tax"], "RCEU19", "{:#}", d["positions"]);
    t.call("doc.confirm", json!({ "id": d["id"] }));
    let x = t.umsatz("10.11.2026", "-980,00", "Nimbus Hosting", "NH-7781 abzgl. 2 % Skonto");
    assert_eq!(x["matched"], 1);
    assert_eq!(t.grundlage("46", "2026-11-01", "2026-11-30"), "980 €");
    t.balanced();
}

#[test]
fn skonto_mindert_auch_eu_leistungen() {
    let t = T::new(json!({}));
    let k = t.kunde("Atelier SARL", "FR", "FR99999999999");
    let i = t.rechnung(&k, "2026-11-02", "2026-11-02", "eudl", 100000, 0).unwrap();
    t.umsatz("10.11.2026", "980,00", "Atelier", &format!("{} abzgl. Skonto", i["number"].as_str().unwrap()));
    assert_eq!(t.grundlage("21", "2026-11-01", "2026-11-30"), "980 €");
}

#[test]
fn kein_skonto_ohne_hinweis_automatisch() {
    let t = T::new(json!({}));
    let d = t.beleg(&["Fernklang Netz GmbH", "Rechnungsnummer: FK-1101", "Rechnungsdatum: 03.11.2026", "Telefon", "Nettobetrag 100,00", "zzgl. 19 % MwSt. 19,00", "Rechnungsbetrag 119,00", "DE89 3704 0044 0532 0130 00"]);
    t.call("doc.confirm", json!({ "id": d["id"] }));
    let csv = "Buchungstag;Name;IBAN;Verwendungszweck;Betrag\n10.11.2026;Fernklang Netz GmbH;DE89370400440532013000;Abschlag November;-116,00\n";
    let r = t.call("tx.import", json!({ "bank_id": t.bank(), "name": "a.csv", "b64": B64.encode(csv) }));
    assert_eq!(r["matched"], 0, "3 € Differenz ohne Rechnungsnummer und ohne Skontohinweis ist nicht eindeutig");
}

#[test]
fn andere_rechnungsnummer_im_verwendungszweck_wird_nicht_uebergangen() {
    let t = T::new(json!({}));
    let k = t.kunde("Kaltenbach AG", "DE", "");
    let a = t.rechnung(&k, "2026-11-02", "2026-11-02", "regel", 10000, 19).unwrap();
    assert_eq!(a["number"], "RE-2026-0001");
    // Der Kunde bezahlt ausdrücklich eine andere Rechnung gleicher Höhe
    let r = t.umsatz("12.11.2026", "119,00", "Kaltenbach AG", "RE-2026-0002");
    assert_eq!(r["matched"], 0, "Nummer widerspricht der offenen Rechnung");
    // Eine Nummer, die nur Anfang einer längeren ist, zählt nicht als Treffer
    let r = t.umsatz("13.11.2026", "119,00", "Unbekannt", "RE-2026-00019");
    assert_eq!(r["matched"], 0);
}

#[test]
fn gestellte_rechnung_bleibt_wie_sie_war() {
    let t = T::new(json!({}));
    let k = t.kunde("Alt GmbH", "DE", "");
    let i = t.rechnung(&k, "2026-11-02", "2026-11-02", "regel", 10000, 19).unwrap();
    let before = t.call("invoice.pdf", json!({ "id": i["id"] }));
    let s = t.call("invoice.cancel", json!({ "id": i["id"], "date": "2026-11-05" }));
    let storno = t.call("invoice.pdf", json!({ "id": s["id"] }));
    t.call("contact.save", json!({ "id": k, "name": "Neu GmbH", "is_customer": true, "street": "Anderswo 9", "zip": "99999", "city": "Neustadt" }));
    t.call("company.update", json!({ "street": "Umzug 7" }));
    assert_eq!(t.call("invoice.pdf", json!({ "id": i["id"] }))["b64"], before["b64"], "PDF einer gestellten Rechnung hat sich nachträglich geändert");
    assert_eq!(t.call("invoice.pdf", json!({ "id": s["id"] }))["b64"], storno["b64"], "PDF der Stornorechnung hat sich nachträglich geändert");
}

#[test]
fn kleinunternehmer_weist_keine_steuer_aus() {
    let t = T::new(json!({ "small_business": true }));
    let k = t.kunde("Kunde GmbH", "DE", "");
    let r = t.rechnung(&k, "2026-11-02", "2026-11-02", "regel", 10000, 19);
    assert!(r.is_err(), "Rechnung mit 19 % USt trotz § 19: {:#}", r.unwrap());
    assert!(t.rechnung(&k, "2026-11-02", "2026-11-02", "klein", 10000, 19).is_ok());
}

#[test]
fn steuersatz_null_nennt_den_grund() {
    let t = T::new(json!({}));
    let k = t.kunde("Kunde GmbH", "DE", "");
    let i = t.rechnung(&k, "2026-11-02", "2026-11-02", "regel", 10000, 0).unwrap();
    let pdf = B64.decode(t.call("invoice.pdf", json!({ "id": i["id"] }))["b64"].as_str().unwrap()).unwrap();
    // Text steht im PDF als Hexfolge
    let hex: String = "Steuerfreie Leistung".bytes().map(|b| format!("{b:02X}")).collect();
    assert!(String::from_utf8_lossy(&pdf).to_uppercase().contains(&hex),"Rechnung ohne Steuer braucht einen Hinweis auf die Befreiung");
}

#[test]
fn abweichender_leistungsmonat_wird_genannt() {
    let t = T::new(json!({}));
    let k = t.kunde("Kunde GmbH", "DE", "");
    t.rechnung(&k, "2026-12-02", "2026-11-20", "regel", 100000, 19).unwrap();
    for (from, to) in [("2026-11-01", "2026-11-30"), ("2026-12-01", "2026-12-31")] {
        let r = t.report("ustva", from, to);
        assert!(r["notes"].as_array().unwrap().iter().any(|n| n.as_str().unwrap().contains("RE-2026-0001")), "{from}: {:#}", r["notes"]);
    }
}

#[test]
fn steuerliche_einstellungen_stehen_im_protokoll() {
    let t = T::new(json!({}));
    t.call("company.update", json!({ "small_business": true, "payment_days": 30, "invoice_next": 50 }));
    let a = t.call("audit", json!({}));
    let e = a.as_array().unwrap().iter().find(|x| x["object"] == "firma" && x["action"] == "geändert").expect("kein Eintrag im Protokoll");
    for k in ["small_business", "payment_days", "invoice_next"] {
        assert!(e["detail"].as_array().unwrap().iter().any(|d| d["field"] == k), "{k} fehlt");
    }
}

#[test]
fn datev_probe_rechnet_gegen_die_buecher() {
    let t = T::new(json!({}));
    let d = t.beleg(RECHNUNG);
    t.call("doc.confirm", json!({ "id": d["id"] }));
    let p = t.call("datev.preview", json!({ "from": "2026-11-01", "to": "2026-11-30" }));
    assert_eq!(p["journal_sum"], 11900, "Vergleichswert aus dem Journal fehlt");
    assert_eq!(p["checked"], true);
}

#[test]
fn storno_veraendert_keine_alten_zeitraeume() {
    let t = T::new(json!({}));
    let d = t.beleg(RECHNUNG);
    t.call("doc.confirm", json!({ "id": d["id"] }));
    t.umsatz("10.11.2026", "-119,00", "Papierwerk", "PN-1001");
    t.call("lock", json!({ "until": "2026-11-30" }));
    let before = t.report("euer", "2026-11-01", "2026-11-30")["meta"].clone();
    assert_eq!(before["expense"], 11900);
    t.call("doc.storno", json!({ "id": d["id"], "date": "2026-12-05", "release": true }));
    assert_eq!(t.report("euer", "2026-11-01", "2026-11-30")["meta"], before, "nach Storno");
    t.call("doc.status", json!({ "id": d["id"], "to": "neu" }));
    assert_eq!(t.report("euer", "2026-11-01", "2026-11-30")["meta"], before, "nach erneutem Öffnen");
    let year = t.report("euer", "2026-01-01", "2026-12-31")["meta"].clone();
    assert_eq!(year["expense"], 0);
}

#[test]
fn erneutes_buchen_auf_anderes_konto_laesst_alten_zeitraum_stehen() {
    let t = T::new(json!({}));
    let d = t.beleg(RECHNUNG);
    t.call("doc.confirm", json!({ "id": d["id"] }));
    t.umsatz("10.11.2026", "-119,00", "Papierwerk", "PN-1001");
    t.call("lock", json!({ "until": "2026-11-30" }));
    let rows = |t: &T| t.report("euer", "2026-11-01", "2026-11-30")["rows"].clone();
    let before = rows(&t);
    t.call("doc.storno", json!({ "id": d["id"], "date": "2026-12-05", "release": true }));
    t.call("doc.status", json!({ "id": d["id"], "to": "neu" }));
    t.patch(&d, json!({ "doc_date": "2026-12-05", "positions": [{ "account": "4600", "tax": "VST19", "gross": 11900 }] }));
    t.call("doc.confirm", json!({ "id": d["id"] }));
    assert_eq!(rows(&t), before);
}

#[test]
fn sicherung_laesst_sich_zurueckspielen() {
    let dir = std::env::temp_dir().join(format!("bp-sicherung-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let app = App::open(Some(&dir.join("a.sqlite")), Box::new(Zeilen)).unwrap();
    app.call("company.create", &json!({ "name": "Vorher" })).unwrap();
    let copy = dir.join("kopie.sqlite");
    app.backup(&copy).unwrap();
    app.call("company.create", &json!({ "name": "Nachher" })).unwrap();
    let names = |a: &App| a.call("bootstrap", &json!({})).unwrap()["companies"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(&app), ["Vorher", "Nachher"]);
    // Fremde oder kaputte Dateien ändern nichts
    std::fs::write(dir.join("kaputt.sqlite"), b"keine Datenbank").unwrap();
    rusqlite::Connection::open(dir.join("fremd.sqlite")).unwrap().execute_batch("CREATE TABLE x(a); PRAGMA user_version=1;").unwrap();
    for f in ["kaputt.sqlite", "fremd.sqlite", "fehlt.sqlite"] {
        assert!(app.restore(&dir.join(f)).is_err(), "{f}");
    }
    assert!(!dir.join("fehlt.sqlite").exists());
    assert_eq!(names(&app), ["Vorher", "Nachher"]);
    let old = app.restore(&copy).unwrap().expect("der bisherige Stand bleibt als Datei");
    assert_eq!(names(&App::open(Some(&old), Box::new(Zeilen)).unwrap()), ["Vorher", "Nachher"]);
    assert_eq!(names(&app), ["Vorher"]);
    drop(app);
    assert_eq!(names(&App::open(Some(&dir.join("a.sqlite")), Box::new(Zeilen)).unwrap()), ["Vorher"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn offene_posten_zum_alten_stichtag_bleiben_nach_storno_gleich() {
    let t = T::new(json!({}));
    let k = t.kunde("Kunde GmbH", "DE", "");
    let i = t.rechnung(&k, "2026-11-02", "2026-11-02", "regel", 100000, 19).unwrap();
    let d = t.beleg(RECHNUNG);
    t.call("doc.confirm", json!({ "id": d["id"] }));
    t.call("lock", json!({ "until": "2026-11-30" }));
    let op = |date: &str| t.report("op", date, date)["meta"].clone();
    let before = op("2026-11-30");
    assert_eq!((&before["ausgang"]["sum"], &before["eingang"]["sum"]), (&json!(119000), &json!(11900)));
    t.call("invoice.cancel", json!({ "id": i["id"], "date": "2026-12-05" }));
    t.call("doc.storno", json!({ "id": d["id"], "date": "2026-12-05" }));
    assert_eq!(op("2026-11-30"), before, "Stichtag vor dem Storno");
    let later = op("2026-12-31");
    assert_eq!((&later["ausgang"]["sum"], &later["eingang"]["sum"]), (&json!(0), &json!(0)));
}

#[test]
fn abzug_einer_gutschrift_macht_die_rechnung_nicht_zur_gutschrift() {
    let t = T::new(json!({}));
    assert_eq!(t.beleg(&mit(&[(3, "Gutschrift aus Vormonat -10,00")]))["gross"], 11900);
    assert_eq!(t.beleg(&mit(&[(1, "Rechnungsnummer: PN-1002"), (3, "Zinsgutschrift folgt separat")]))["gross"], 11900);
}

#[test]
fn datev_probe_geht_mit_jedem_steuerschluessel_auf() {
    for (chart, kosten, erloes) in [("SKR03", "4930", "8200"), ("SKR04", "6815", "4200")] {
        let t = T::new(json!({ "chart": chart }));
        let ein = ["OHNE", "VST19", "VST7", "RCEU19", "RCDL19", "IGE19", "IGE7"].map(|c| (c, kosten));
        let aus = ["UST19", "UST7", "IGL", "EUDL", "EXPORT", "NSTB", "FREI"].map(|c| (c, erloes));
        let mut n = 0;
        for (code, konto) in ein.into_iter().chain(aus) {
            for gross in [11901, -4999] {
                n += 1;
                let nr = format!("Rechnungsnummer: PN-{}", 2000 + n);
                let d = t.beleg(&mit(&[(1, nr.as_str())]));
                t.patch(&d, json!({ "gross": gross, "direction": if konto == erloes { "ausgang" } else { "eingang" } }));
                t.patch(&d, json!({ "positions": [{ "account": konto, "tax": code, "gross": gross }] }));
                t.call("doc.confirm", json!({ "id": d["id"] }));
            }
        }
        let p = t.call("datev.preview", json!({ "from": "2026-11-01", "to": "2026-11-30" }));
        assert_eq!((&p["checked"], &p["count"]), (&json!(true), &json!(n)), "{chart}: {:#}", p["warnings"]);
    }
}

#[test]
fn betraege_stimmen_auch_bei_zufaelligen_belegen() {
    // Fester Startwert, damit ein Fehler wiederholbar bleibt
    let mut x: u64 = 20261223;
    let mut rnd = |n: u64| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x % n };
    let t = T::new(json!({}));
    for i in 0..120 {
        let d = t.beleg(&["Zufall Handel GmbH", &format!("Rechnungsnummer: Z-{:05}", i * 7 + 10000), &format!("Rechnungsdatum: {:02}.{:02}.2026", rnd(28) + 1, rnd(12) + 1), "Ware", "Rechnungsbetrag 10,00"]);
        let gross = rnd(500_000) as i64 + 5;
        let a = (rnd(gross as u64 - 1) + 1) as i64;
        t.patch(&d, json!({ "gross": gross }));
        t.patch(&d, json!({ "positions": [{ "account": "4900", "tax": "VST19", "gross": a }, { "account": "4940", "tax": "VST7", "gross": gross - a }] }));
        t.call("doc.confirm", json!({ "id": d["id"] }));
        if i % 2 == 0 {
            let n = format!("Z-{:05}", i * 7 + 10000);
            t.umsatz("30.12.2026", &format!("-{},{:02}", gross / 100, gross % 100), "Zufall Handel", &n);
        }
    }
    t.balanced();
    let bank = &t.call("bank.list", json!({}))[0];
    let open = t.call("tx.open", json!({}));
    let offen: i64 = open.as_array().unwrap().iter().map(|o| o["amount"].as_i64().unwrap()).sum();
    assert_eq!(bank["balance"].as_i64().unwrap(), t.saldo("1200") + offen);
    // EÜR je Monat ergibt zusammen das Jahr
    let end = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let sum: i64 = (1..=12).map(|m| t.report("euer", &format!("2026-{m:02}-01"), &format!("2026-{m:02}-{}", end[m - 1]))["meta"]["profit"].as_i64().unwrap()).sum();
    assert_eq!(sum, t.report("euer", "2026-01-01", "2026-12-31")["meta"]["profit"].as_i64().unwrap());
    let _ = db::today();
}

// ---------- Befunde aus dem Review mit Gemini 4 Neon ----------

impl T {
    fn sicher(&self) -> Value {
        self.call("doc.list", json!({ "status": "neu" }))[0]["safe"].clone()
    }
    fn warnt(&self, d: &Value, wort: &str) -> bool {
        d["warnings"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains(wort))
    }
    fn hand(&self, soll: &str, haben: &str, tax: &str, amount: i64) -> Result<Value, String> {
        self.try_call("entry.manual", json!({ "soll": soll, "haben": haben, "tax": tax, "amount": amount, "date": "2026-11-10", "text": "Probe" }))
    }
}

#[test]
fn neon_anfangsbestand_laesst_sich_berichtigen() {
    let t = T::new(json!({}));
    let id = t.bank();
    let stand = |t: &T| (t.call("bank.list", json!({}))[0]["balance"].as_i64().unwrap(), t.saldo("1200"));
    assert_eq!(stand(&t), (1_000_000, 1_000_000));
    t.call("bank.save", json!({ "id": id, "name": "Konto", "opening": 250_000, "opening_date": "2026-02-01" }));
    assert_eq!(stand(&t), (250_000, 250_000), "alte Buchung ersetzt, nicht verdoppelt");
    t.call("bank.save", json!({ "id": id, "name": "Neuer Name" }));
    assert_eq!(stand(&t), (250_000, 250_000), "nur umbenannt");
    t.call("bank.save", json!({ "id": id, "name": "Konto", "opening": 0, "opening_date": "2026-02-01" }));
    assert_eq!(stand(&t), (0, 0));
    t.call("bank.save", json!({ "id": id, "name": "Konto", "opening": 5_000, "opening_date": "2026-02-01" }));
    t.call("lock", json!({ "until": "2026-03-31" }));
    assert!(t.try_call("bank.save", json!({ "id": id, "name": "Konto", "opening": 9_000, "opening_date": "2026-02-01" })).is_err(), "festgeschrieben");
    assert_eq!(stand(&t), (5_000, 5_000));
}

#[test]
fn neon_erste_schritte_zaehlen_nur_erledigtes() {
    let t = T::new(json!({ "zip": "", "tax_no": "" }));
    let setup = |t: &T| t.call("counts", json!({}))["setup"].clone();
    assert_eq!(setup(&t)["address"], false, "die Straße allein genügt nicht");
    t.call("company.update", json!({ "zip": "12345", "tax_no": "99/815/00000" }));
    assert_eq!(setup(&t)["address"], true);
    let d = t.beleg(RECHNUNG);
    assert_eq!(setup(&t)["doc"], true);
    t.call("doc.status", json!({ "id": d["id"], "to": "verworfen" }));
    assert_eq!(setup(&t)["doc"], false, "verworfener Beleg zählt nicht");
}

#[test]
fn neon_01_erstattung_von_hand_dreht_die_steuer_mit() {
    let t = T::new(json!({}));
    // Kunde bekommt 119 € bar zurück
    t.hand("8400", "1000", "UST19", 11900).unwrap();
    assert_eq!((t.saldo("1000"), t.saldo("8400"), t.saldo("1776")), (-11900, 10000, 1900));
    // Lieferant erstattet 119 € bar
    t.hand("1000", "3400", "VST19", 11900).unwrap();
    assert_eq!((t.saldo("1000"), t.saldo("3400"), t.saldo("1576")), (0, -10000, -1900));
    // Automatikkonto auch dann, wenn jemand „keine Steuer“ wählt
    t.hand("1000", "3400", "OHNE", 11900).unwrap();
    assert_eq!((t.saldo("3400"), t.saldo("1576")), (-20000, -3800));
    let p = t.call("datev.preview", json!({ "from": "2026-11-01", "to": "2026-11-30" }));
    assert_eq!(p["checked"], true, "{:#}", p["warnings"]);
    assert!(t.hand("8400", "8300", "OHNE", 11900).is_err(), "zwei Automatikkonten in einer Buchung sind nicht eindeutig");
    t.balanced();
}

#[test]
fn neon_02_kleinunternehmer_ziehen_keine_vorsteuer() {
    let t = T::new(json!({ "small_business": true }));
    let d = t.beleg(&["Muster Großhandel GmbH", "Rechnungsnummer: MG-1001", "Rechnungsdatum: 03.11.2026", "Handelsware", "Nettobetrag 100,00", "zzgl. 19 % MwSt. 19,00", "Rechnungsbetrag 119,00"]);
    assert_eq!((&d["positions"][0]["account"], &d["positions"][0]["tax"]), (&json!("3200"), &json!("OHNE")), "{:#}", d["positions"]);
    let falsch = t.patch(&d, json!({ "positions": [{ "account": "3400", "tax": "VST19", "gross": 11900 }] }));
    assert!(t.warnt(&falsch, "Kleinunternehmer"), "{:#}", falsch["warnings"]);
    assert_eq!(t.sicher(), false);
    let d = t.patch(&d, json!({ "positions": [{ "account": "3200", "tax": "OHNE", "gross": 11900 }] }));
    t.call("doc.confirm", json!({ "id": d["id"] }));
    assert_eq!((t.saldo("3200"), t.saldo("1576")), (11900, 0));
}

#[test]
fn neon_03_lastschrift_macht_keine_ausgangsrechnung() {
    let t = T::new(json!({}));
    t.call("bank.save", json!({ "id": t.bank(), "name": "Konto", "iban": "DE89370400440532013000" }));
    let lesen = |t: &T, zeilen: &[&str]| {
        let text = format!("%PDF-TEST\n{}", zeilen.iter().enumerate().map(|(i, l)| format!("0.1|{:.3}|{l}", 0.05 + i as f64 * 0.03)).collect::<Vec<_>>().join("\n"));
        let r = t.call("doc.import", json!({ "name": "a.pdf", "b64": B64.encode(text) }));
        t.call("doc.get", json!({ "id": r["id"] }))
    };
    let d = lesen(&t, &["Stadtwerke Musterstadt GmbH", "Rechnungsnummer: SW-1001", "Rechnungsdatum: 03.11.2026", "Strom", "Nettobetrag 100,00", "zzgl. 19 % MwSt. 19,00", "Rechnungsbetrag 119,00", "Wird per SEPA-Lastschrift von Ihrem Konto DE89 3704 0044 0532 0130 00 eingezogen"]);
    assert_eq!((d["direction"].as_str(), d["iban"].as_str()), (Some("eingang"), Some("")), "die eigene IBAN ist nicht die des Lieferanten");
    let d = lesen(&t, &["Prüfwerk", "Rechnungsnummer: RE-1001", "Rechnungsdatum: 03.11.2026", "Beratung", "Nettobetrag 100,00", "zzgl. 19 % MwSt. 19,00", "Rechnungsbetrag 119,00", "Bitte überweise auf DE89 3704 0044 0532 0130 00"]);
    assert_eq!(d["direction"], "ausgang", "eigene Rechnungen erkennt die App weiterhin");
}

#[test]
fn neon_04_endbetrag_schlaegt_positionssumme() {
    let t = T::new(json!({}));
    let d = t.beleg(&mit(&[(4, "Summe Positionen 1.000,00"), (5, "zzgl. 19 % MwSt. 190,00"), (6, "Gesamt 1.190,00")]));
    assert_eq!((d["gross"].as_i64(), d["tax_amount"].as_i64()), (Some(119000), Some(19000)));
}

#[test]
fn neon_04_gedruckte_steuer_wird_nie_ueberschrieben() {
    let t = T::new(json!({}));
    // Der falsche Betrag trägt die stärkere Beschriftung
    let d = t.beleg(&mit(&[(4, "Rechnungsbetrag 1.000,00"), (5, "zzgl. 19 % MwSt. 190,00"), (6, "Gesamt 1.190,00")]));
    assert_eq!(d["tax_amount"], 19000);
    assert_eq!(t.sicher(), false, "widersprüchliche Beträge prüft ein Mensch");
}

#[test]
fn neon_05_versicherungsteuer_ist_keine_vorsteuer() {
    let t = T::new(json!({}));
    let d = t.beleg(&["Musterschutz Versicherung AG", "Rechnungsnummer: MV-1001", "Rechnungsdatum: 03.11.2026", "Haftpflicht", "Beitrag netto 156,64", "zzgl. 19 % Versicherungsteuer 29,76", "Rechnungsbetrag 186,40"]);
    assert_eq!((d["positions"][0]["tax"].as_str(), d["tax_amount"].as_i64()), (Some("OHNE"), Some(0)));
}

#[test]
fn neon_06_andere_nummer_verhindert_automatik_auch_bei_gleicher_iban() {
    let t = T::new(json!({}));
    let d = t.beleg(&["Hausverwaltung Kastanienhof GmbH", "Rechnungsnummer: KH-2026-10", "Rechnungsdatum: 01.10.2026", "Miete", "Nettobetrag 650,00", "zzgl. 19 % MwSt. 123,50", "Rechnungsbetrag 773,50", "DE89 3704 0044 0532 0130 00"]);
    t.call("doc.confirm", json!({ "id": d["id"] }));
    let csv = "Buchungstag;Name;IBAN;Verwendungszweck;Betrag\n02.11.2026;Hausverwaltung Kastanienhof GmbH;DE89370400440532013000;Miete November KH-2026-11;-773,50\n";
    let r = t.call("tx.import", json!({ "bank_id": t.bank(), "name": "a.csv", "b64": B64.encode(csv) }));
    assert_eq!(r["matched"], 0);
}

#[test]
fn neon_07_teilzahlung_ist_kein_skonto() {
    let t = T::new(json!({}));
    let k = t.kunde("Kaltenbach AG", "DE", "");
    let i = t.rechnung(&k, "2026-11-02", "2026-11-02", "regel", 840336, 19).unwrap();
    let n = i["number"].as_str().unwrap();
    let r = t.umsatz("12.11.2026", "9.700,00", "Kaltenbach AG", &format!("{n} Teilzahlung"));
    assert_eq!(r["matched"], 0, "300 € sind weiter offen");
    let r = t.umsatz("13.11.2026", "9.700,00", "Kaltenbach AG", n);
    assert_eq!(r["matched"], 0, "ohne das Wort Skonto entscheidet ein Mensch");
    let r = t.umsatz("14.11.2026", "9.800,00", "Kaltenbach AG", &format!("{n} abzgl. 2 % Skonto"));
    assert_eq!(r["matched"], 1);
}

#[test]
fn neon_09_defekte_sicherung_aendert_nichts() {
    let dir = std::env::temp_dir().join(format!("bp-neon-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let app = App::open(Some(&dir.join("daten.sqlite")), Box::new(Zeilen)).unwrap();
    app.call("company.create", &json!({ "name": "Alt", "chart": "SKR03" })).unwrap();
    let defekt = dir.join("defekt.sqlite");
    app.backup(&defekt).unwrap();
    app.call("company.create", &json!({ "name": "Neu", "chart": "SKR03" })).unwrap();
    // Eine alte Sicherung, der eine Tabelle fehlt
    rusqlite::Connection::open(&defekt).unwrap().execute_batch("DROP TABLE invoices; PRAGMA user_version = 1;").unwrap();
    assert!(app.restore(&defekt).is_err());
    let firmen = app.call("bootstrap", &json!({})).unwrap()["companies"].as_array().unwrap().len();
    assert_eq!(firmen, 2, "die laufenden Daten sind überschrieben");
    // Eine Sicherung ohne Schutz des Änderungsprotokolls
    let offen = dir.join("offen.sqlite");
    app.backup(&offen).unwrap();
    rusqlite::Connection::open(&offen).unwrap().execute_batch("DROP TRIGGER audit_delete;").unwrap();
    assert!(app.restore(&offen).is_err());
    // Eine gute Sicherung geht weiterhin, danach arbeitet die Datenbank im sicheren Modus
    let gut = dir.join("gut.sqlite");
    app.backup(&gut).unwrap();
    app.restore(&gut).unwrap();
    let modus: String = rusqlite::Connection::open(dir.join("daten.sqlite")).unwrap().query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
    assert_eq!(modus, "wal");
}

#[test]
fn neon_10_gleiche_zahlung_von_zwei_personen() {
    let t = T::new(json!({}));
    assert_eq!(t.umsatz("15.11.2026", "100,00", "Anna Muster", "Beitrag")["added"], 1);
    assert_eq!(t.umsatz("15.11.2026", "100,00", "Bernd Probe", "Beitrag")["added"], 1, "zweite Person ging verloren");
    assert_eq!(t.umsatz("15.11.2026", "100,00", "Anna Muster", "Beitrag")["added"], 0, "derselbe Auszug noch einmal");
    assert_eq!(t.umsatz("15.11.2026", "100,00", "", "Beitrag")["added"], 0, "derselbe Umsatz aus einer Datei ohne Namen");
}

#[test]
fn neon_11_eigene_rechnung_nicht_ueber_den_beleg_stornieren() {
    let t = T::new(json!({}));
    let k = t.kunde("Kaltenbach AG", "DE", "");
    t.rechnung(&k, "2026-11-02", "2026-11-02", "regel", 10000, 19).unwrap();
    let d = t.call("doc.list", json!({ "direction": "ausgang" }))[0]["id"].clone();
    assert!(t.try_call("doc.storno", json!({ "id": d, "date": "2026-11-05" })).is_err());
    let i = &t.call("invoice.list", json!({}))[0];
    assert_ne!(i["state"], "bezahlt");
}

#[test]
fn neon_12_storno_einer_steuerzahlung_hebt_sich_auf() {
    let t = T::new(json!({}));
    let e = t.hand("1780", "1890", "OHNE", 50000).unwrap();
    let id = e["id"].as_i64().or(e.as_i64()).unwrap_or_else(|| t.call("journal", json!({ "from": "2026-11-10", "to": "2026-11-10" }))[0]["id"].as_i64().unwrap());
    t.call("lock", json!({ "until": "2026-11-30" }));
    t.call("entry.storno", json!({ "id": id, "date": "2026-12-01" }));
    let r = t.report("euer", "2026-01-01", "2026-12-31");
    let text = r["rows"].to_string();
    assert!(!text.contains("erstattete Umsatzsteuer") && !text.contains("gezahlte Umsatzsteuer"), "{:#}", r["rows"]);
}

#[test]
fn neon_13_eigene_korrektur_am_lieferanten_bleibt() {
    let t = T::new(json!({}));
    let a = t.beleg(&mit(&[(0, "PayPal"), (1, "Rechnungsnummer: A-1001")]));
    let b = t.beleg(&mit(&[(0, "PayPal"), (1, "Rechnungsnummer: B-1002")]));
    t.patch(&b, json!({ "partner": "Druckerei Meier" }));
    t.patch(&a, json!({ "partner": "Software Müller" }));
    t.call("doc.confirm", json!({ "id": a["id"] }));
    assert_eq!(t.call("doc.get", json!({ "id": b["id"] }))["partner"], "Druckerei Meier");
}

#[test]
fn neon_17_sammelkonto_zeigt_seine_buchungen() {
    let t = T::new(json!({}));
    let k = t.kunde("Kaltenbach AG", "DE", "");
    t.rechnung(&k, "2026-11-02", "2026-11-02", "regel", 10000, 19).unwrap();
    assert_eq!(t.saldo("1400"), 11900);
}

#[test]
fn neon_18_eu_leistung_zaehlt_auch_bei_ist_versteuerung_mit_der_rechnung() {
    let t = T::new(json!({ "vat_method": "ist" }));
    let k = t.kunde("Atelier SARL", "FR", "FR99999999999");
    let i = t.rechnung(&k, "2026-11-16", "2026-11-16", "eudl", 98000, 0).unwrap();
    t.umsatz("01.12.2026", "980,00", "Atelier", i["number"].as_str().unwrap());
    assert_eq!(t.grundlage("21", "2026-11-01", "2026-11-30"), "980 €");
    assert_eq!(t.grundlage("21", "2026-12-01", "2026-12-31"), "");
}

#[test]
fn neon_08_zwei_fenster_schreiben_gleichzeitig() {
    let dir = std::env::temp_dir().join(format!("bp-neon-08-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("zwei.sqlite");
    let first = App::open(Some(&file), Box::new(Zeilen)).unwrap();
    let co = first.call("company.create", &json!({ "name": "Prüfwerk", "chart": "SKR03" })).unwrap()["id"].as_i64().unwrap();
    std::thread::scope(|s| {
        for w in 0..3 {
            let file = &file;
            s.spawn(move || {
                let app = App::open(Some(file), Box::new(Zeilen)).unwrap();
                for i in 0..40 {
                    app.call("contact.save", &json!({ "company": co, "name": format!("Kontakt {w}-{i}"), "is_customer": true })).unwrap();
                }
            });
        }
    });
    assert_eq!(first.call("contact.list", &json!({ "company": co })).unwrap().as_array().unwrap().len(), 120);
}

#[test]
fn neon_14_nicht_gelesene_seiten_ergeben_einen_hinweis() {
    struct Lang;
    impl Recognizer for Lang {
        fn analyze(&self, b: &[u8], n: &str) -> Result<Analysis, String> {
            Ok(Analysis { page_count: 30, ..Zeilen.analyze(b, n)? })
        }
    }
    let app = App::open(None, Box::new(Lang)).unwrap();
    let co = app.call("company.create", &json!({ "name": "Prüfwerk", "chart": "SKR03" })).unwrap()["id"].clone();
    let text = format!("%PDF-TEST\n{}", mit(&[]).iter().enumerate().map(|(i, l)| format!("0.1|{:.3}|{l}", 0.05 + i as f64 * 0.03)).collect::<Vec<_>>().join("\n"));
    let id = app.call("doc.import", &json!({ "company": co, "name": "lang.pdf", "b64": B64.encode(text), "direction": "eingang" })).unwrap()["id"].clone();
    let d = app.call("doc.get", &json!({ "company": co, "id": id })).unwrap();
    assert!(d["warnings"].to_string().contains("nur die ersten 1 von 30 Seiten"), "{}", d["warnings"]);
    assert_ne!(d["safe"], true);
}

// ---------- § 13b ohne Vorsteuerabzug, Kleinunternehmer und steuerbefreite Berufe ----------

const NIMBUS: &[&str] = &["Nimbus Hosting Ltd.", "VAT IE1234567T", "Invoice No. NH-7781", "Invoice date 1 Nov 2026", "Hosting", "Total 1000.00 EUR", "Reverse charge: customer to account for VAT"];
const NOV: (&str, &str) = ("2026-11-01", "2026-11-30");

impl T {
    fn notiz(&self, id: &str, wort: &str) -> bool {
        self.report(id, NOV.0, NOV.1)["notes"].as_array().unwrap().iter().any(|n| n.as_str().unwrap().contains(wort))
    }
    fn datev_stimmt(&self) -> Value {
        let p = self.call("datev.preview", json!({ "from": "2026-11-01", "to": "2026-12-31" }));
        assert_eq!(p["checked"], true, "{:#}", p["warnings"]);
        p
    }
    fn ausgabe(&self) -> i64 {
        self.report("euer", "2026-11-01", "2026-12-31")["meta"]["expense"].as_i64().unwrap()
    }
}

#[test]
fn kleinunternehmer_buchen_die_13b_steuer() {
    let t = T::new(json!({ "small_business": true }));
    let d = t.beleg(NIMBUS);
    assert_eq!((&d["positions"][0]["account"], &d["positions"][0]["tax"]), (&json!("3143"), &json!("RCEU19X")), "{:#}", d["positions"]);
    assert_eq!(d["warnings"], json!([]), "richtig vorgeschlagen, also kein Hinweis");
    assert!(d["suggestion"]["reasons"].to_string().contains("§ 13b"), "{:#}", d["suggestion"]);
    t.call("doc.confirm", json!({ "id": d["id"] }));
    // 1.000 € Leistung und 190 € Steuer sind Kosten, 190 € schuldet die Firma dem Finanzamt, abziehbar ist nichts
    assert_eq!((t.saldo("3143"), t.saldo("1787"), t.saldo("1577")), (119000, -19000, 0));
    let u = t.report("ustva", NOV.0, NOV.1);
    assert_eq!((&u["meta"]["due"], &u["meta"]["input"], &u["meta"]["needed"]), (&json!(19000), &json!(0), &json!(true)), "{:#}", u["meta"]);
    assert_eq!(t.grundlage("46", NOV.0, NOV.1), "1.000 €");
    assert!(t.notiz("ustva", "§ 18 Abs. 4a"));
    assert!(!t.notiz("ustva", "in der Regel keine Voranmeldung"));
    // Im Folgemonat ist nichts zu melden
    let dez = t.report("ustva", "2026-12-01", "2026-12-31");
    assert_eq!(dez["meta"]["needed"], false);
    assert_eq!(t.datev_stimmt()["records"][0]["bu"], "");
    // Zufluss und Abfluss: erst die Rechnung, dann die Steuer an das Finanzamt, zusammen genau 1.190 €
    t.umsatz("10.11.2026", "-1000,00", "Nimbus Hosting", "NH-7781");
    assert_eq!(t.ausgabe(), 100000);
    assert!(t.notiz("euer", "§ 13b"));
    t.umsatz("10.12.2026", "-190,00", "Finanzamt", "Umsatzsteuer November");
    let tx = t.call("tx.open", json!({}))[0]["id"].clone();
    t.call("tx.book", json!({ "id": tx, "splits": [{ "account": "1780", "tax": "OHNE", "gross": 19000 }], "text": "Umsatzsteuer" }));
    assert_eq!(t.ausgabe(), 119000);
    t.datev_stimmt();
    t.balanced();
    // Festschreiben und Storno drehen auch die Steuer zurück
    t.call("lock", json!({ "until": "2026-11-30" }));
    t.call("doc.storno", json!({ "id": d["id"], "date": "2026-12-20", "release": true }));
    assert_eq!((t.saldo("3143"), t.saldo("1787")), (0, 0));
    t.balanced();
}

#[test]
fn dreizehnb_ohne_abzug_in_skr04_und_drittland() {
    let t = T::new(json!({ "small_business": true, "chart": "SKR04" }));
    let mut z = NIMBUS.to_vec();
    z[1] = "San Francisco, USA";
    let d = t.beleg(&z);
    assert_eq!((&d["positions"][0]["account"], &d["positions"][0]["tax"]), (&json!("5945"), &json!("RCDL19X")), "{:#}", d["positions"]);
    t.call("doc.confirm", json!({ "id": d["id"] }));
    assert_eq!((t.saldo("5945"), t.saldo("3837"), t.saldo("1407")), (119000, -19000, 0));
    assert_eq!(t.grundlage("84", NOV.0, NOV.1), "1.000 €");
    t.datev_stimmt();
}

#[test]
fn dreizehnb_ohne_abzug_auf_anderem_konto_und_mit_skonto() {
    let t = T::new(json!({ "small_business": true }));
    let d = t.beleg(NIMBUS);
    let d = t.patch(&d, json!({ "positions": [{ "account": "4925", "tax": "RCEU19X", "gross": 100000 }] }));
    assert_eq!(d["warnings"], json!([]));
    t.call("doc.confirm", json!({ "id": d["id"] }));
    assert_eq!(t.datev_stimmt()["records"][0]["bu"], "95");
    let x = t.umsatz("10.11.2026", "-980,00", "Nimbus Hosting", "NH-7781 abzgl. 2 % Skonto");
    assert_eq!(x["matched"], 1);
    assert_eq!((t.grundlage("46", NOV.0, NOV.1), t.saldo("1787")), ("980 €".into(), -18620));
    assert_eq!(t.ausgabe(), 98000);
    t.datev_stimmt();
    t.balanced();
}

#[test]
fn eu_ware_ohne_abzug_nur_auf_ihrem_konto() {
    let t = T::new(json!({ "small_business": true }));
    let d = t.beleg(NIMBUS);
    let falsch = t.patch(&d, json!({ "positions": [{ "account": "4930", "tax": "IGE19X", "gross": 100000 }] }));
    assert!(falsch["lines_error"].as_str().unwrap_or("").contains("3435"), "{:#}", falsch["lines_error"]);
    assert!(t.try_call("doc.confirm", json!({ "id": d["id"] })).is_err());
    t.patch(&d, json!({ "positions": [{ "account": "3435", "tax": "OHNE", "gross": 100000 }] }));
    t.call("doc.confirm", json!({ "id": d["id"] }));
    assert_eq!((t.saldo("3435"), t.saldo("1774"), t.saldo("1574")), (119000, -19000, 0));
    assert_eq!(t.grundlage("89", NOV.0, NOV.1), "1.000 €");
    t.umsatz("10.11.2026", "-980,00", "Nimbus Hosting", "NH-7781 abzgl. 2 % Skonto");
    assert_eq!(t.saldo("3435"), 116620);
    t.datev_stimmt();
}

#[test]
fn anlage_mit_geschuldeter_steuer_wird_abgelehnt() {
    let t = T::new(json!({ "small_business": true }));
    let d = t.beleg(NIMBUS);
    let d = t.patch(&d, json!({ "positions": [{ "account": "0420", "tax": "RCEU19X", "gross": 100000 }] }));
    let e = t.try_call("doc.confirm", json!({ "id": d["id"] })).unwrap_err();
    assert!(e.contains("Anschaffungskosten"), "{e}");
}

#[test]
fn falsche_kontierung_der_13b_steuer_faellt_auf() {
    let t = T::new(json!({ "small_business": true }));
    let d = t.beleg(NIMBUS);
    for (account, tax) in [("4925", "OHNE"), ("3123", "RCEU19"), ("4925", "VST19")] {
        let d = t.patch(&d, json!({ "positions": [{ "account": account, "tax": tax, "gross": 100000 }] }));
        assert!(t.warnt(&d, "§ 13b") || t.warnt(&d, "Vorsteuer"), "{account} {tax}: {:#}", d["warnings"]);
        assert_eq!(t.sicher(), false);
    }
    // Einmal ohne Steuer gebucht und so gelernt: Der nächste Beleg schlägt die Steuer trotzdem vor
    t.patch(&d, json!({ "positions": [{ "account": "4925", "tax": "OHNE", "gross": 100000 }] }));
    t.call("doc.confirm", json!({ "id": d["id"] }));
    let mut z = NIMBUS.to_vec();
    z[2] = "Invoice No. NH-7782";
    let d = t.beleg(&z);
    assert_eq!((&d["positions"][0]["account"], &d["positions"][0]["tax"]), (&json!("4925"), &json!("RCEU19X")), "{:#}", d["positions"]);
}

#[test]
fn hand_und_bank_buchen_die_geschuldete_steuer() {
    let t = T::new(json!({ "small_business": true }));
    let e = t.hand("3123", "1000", "OHNE", 10000).unwrap_err();
    assert!(e.contains("3143"), "{e}");
    assert!(t.hand("4925", "1000", "VST19", 11900).is_err());
    t.hand("3143", "1000", "OHNE", 10000).unwrap();
    // Erstattung des Anbieters
    t.hand("1000", "3143", "OHNE", 1000).unwrap();
    assert_eq!((t.saldo("3143"), t.saldo("1787"), t.saldo("1000")), (10710, -1710, -9000));
    t.umsatz("12.11.2026", "-24,00", "Cloudwerk", "Abo");
    let tx = t.call("tx.open", json!({}))[0]["id"].clone();
    assert!(t.try_call("tx.book", json!({ "id": tx, "splits": [{ "account": "3123", "tax": "RCEU19", "gross": 2400 }], "text": "Abo" })).is_err());
    t.call("tx.book", json!({ "id": tx, "splits": [{ "account": "3143", "tax": "OHNE", "gross": 2400 }], "text": "Abo" }));
    assert_eq!(t.saldo("1787"), -2166);
    // Direkt bezahlt zählt sofort, die Steuer erst mit der Zahlung an das Finanzamt
    assert_eq!(t.ausgabe(), 9000 + 2400);
    t.datev_stimmt();
    t.balanced();
}

#[test]
fn ohne_geschuldete_steuer_keine_voranmeldung() {
    let t = T::new(json!({ "small_business": true }));
    let k = t.kunde("Kunde GmbH", "DE", "");
    t.rechnung(&k, "2026-11-02", "2026-11-02", "klein", 100000, 0).unwrap();
    let u = t.report("ustva", NOV.0, NOV.1);
    assert_eq!((&u["meta"]["needed"], &u["meta"]["due"]), (&json!(false), &json!(0)));
    assert!(t.notiz("ustva", "in der Regel keine Voranmeldung"));
    assert_eq!(t.call("dashboard", json!({ "month": "2026-11" }))["vat"]["needed"], false);
    // Erlöse auf dem Konto, das der Kontenrahmen 2026 dafür vorsieht
    assert_eq!(t.saldo("8192"), -100000);
    t.datev_stimmt();
    // Regelbesteuerte Firmen melden immer
    assert_eq!(T::new(json!({})).report("ustva", NOV.0, NOV.1)["meta"]["needed"], true);
}

fn steht_im_pdf(t: &T, id: &Value, text: &str) -> bool {
    let pdf = B64.decode(t.call("invoice.pdf", json!({ "id": id }))["b64"].as_str().unwrap()).unwrap();
    // Windows-1252 entspricht hier Latin-1
    let hex: String = text.chars().map(|c| format!("{:02X}", c as u32)).collect();
    String::from_utf8_lossy(&pdf).to_uppercase().contains(&hex)
}

#[test]
fn befreiter_beruf_schreibt_steuerfreie_rechnungen() {
    let t = T::new(json!({ "vat_exempt": "14" }));
    let k = t.kunde("Patient", "DE", "");
    for mode in ["regel", "klein"] {
        assert!(t.rechnung(&k, "2026-11-02", "2026-11-02", mode, 10000, 0).is_err(), "{mode}");
    }
    let i = t.rechnung(&k, "2026-11-02", "2026-11-02", "befreit", 10000, 19).unwrap();
    assert_eq!((&i["gross"], &i["tax"]), (&json!(10000), &json!(0)));
    assert!(steht_im_pdf(&t, &i["id"], "§ 4 Nr. 14 UStG"));
    assert_eq!(t.saldo("8100"), -10000);
    let u = t.report("ustva", NOV.0, NOV.1);
    assert_eq!((t.grundlage("48", NOV.0, NOV.1), &u["meta"]["needed"]), ("100 €".into(), &json!(false)));
    assert!(!u["notes"].to_string().contains("Kleinunternehmer"), "{:#}", u["notes"]);
    // Storno nennt weiter denselben Grund
    let s = t.call("invoice.cancel", json!({ "id": i["id"], "date": "2026-11-20" }));
    assert!(steht_im_pdf(&t, &s["id"], "§ 4 Nr. 14 UStG"));
    t.datev_stimmt();
    // Andere Firmen dürfen diese Art nicht wählen
    let n = T::new(json!({}));
    let k = n.kunde("Kunde", "DE", "");
    assert!(n.rechnung(&k, "2026-11-02", "2026-11-02", "befreit", 10000, 0).is_err());
}

#[test]
fn befreiter_beruf_zieht_keine_vorsteuer_und_bucht_13b() {
    let t = T::new(json!({ "vat_exempt": "21" }));
    let d = t.beleg(RECHNUNG);
    assert_eq!((&d["positions"][0]["account"], &d["positions"][0]["tax"], &d["warnings"]), (&json!("4930"), &json!("OHNE"), &json!([])));
    assert!(!d["suggestion"]["reasons"].to_string().contains("Kleinunternehmer"), "{:#}", d["suggestion"]);
    let falsch = t.patch(&d, json!({ "positions": [{ "account": "4930", "tax": "VST19", "gross": 11900 }] }));
    assert!(t.warnt(&falsch, "steuerbefreit"), "{:#}", falsch["warnings"]);
    t.patch(&d, json!({ "positions": [{ "account": "4930", "tax": "OHNE", "gross": 11900 }] }));
    t.call("doc.confirm", json!({ "id": d["id"] }));
    let d = t.beleg(NIMBUS);
    assert_eq!(d["positions"][0]["tax"], "RCEU19X");
    t.call("doc.confirm", json!({ "id": d["id"] }));
    assert_eq!((t.saldo("4930"), t.saldo("3143"), t.saldo("1787")), (11900, 119000, -19000));
    let u = t.report("ustva", NOV.0, NOV.1);
    assert_eq!((&u["meta"]["due"], &u["meta"]["needed"]), (&json!(19000), &json!(true)));
    // Eingelesene eigene Rechnung ohne Steuer
    let text = "%PDF-TEST\n".to_string() + &["Prüfwerk", "Rechnungsnummer: RE-1001", "Rechnungsdatum: 03.11.2026", "Klavierunterricht", "Rechnungsbetrag 100,00"].iter().enumerate().map(|(i, l)| format!("0.1|{:.3}|{l}", 0.05 + i as f64 * 0.03)).collect::<Vec<_>>().join("\n");
    let id = t.call("doc.import", json!({ "name": "a.pdf", "b64": B64.encode(text), "direction": "ausgang" }))["id"].clone();
    let d = t.call("doc.get", json!({ "id": id }));
    assert_eq!((&d["positions"][0]["account"], &d["positions"][0]["tax"]), (&json!("8100"), &json!("FREI")), "{:#}", d["positions"]);
    t.datev_stimmt();
    t.balanced();
}

#[test]
fn steuerstatus_schliesst_sich_aus_und_steht_im_protokoll() {
    let t = T::new(json!({ "small_business": true }));
    let firma = || t.call("bootstrap", json!({}))["companies"][0].clone();
    t.call("company.update", json!({ "vat_exempt": "11" }));
    assert_eq!((&firma()["small_business"], &firma()["vat_exempt"]), (&json!(0), &json!("11")));
    t.call("company.update", json!({ "small_business": true }));
    assert_eq!((&firma()["small_business"], &firma()["vat_exempt"]), (&json!(1), &json!("")));
    assert!(t.try_call("company.update", json!({ "small_business": true, "vat_exempt": "14" })).is_err());
    assert!(t.try_call("company.update", json!({ "vat_exempt": "99" })).is_err());
    let a = t.call("audit", json!({}));
    assert!(a.as_array().unwrap().iter().any(|x| x["detail"].as_array().is_some_and(|d| d.iter().any(|f| f["field"] == "vat_exempt"))));
}

#[test]
fn wechsel_des_steuerstatus_zieht_regeln_und_offene_belege_mit() {
    let t = T::new(json!({}));
    let d = t.beleg(NIMBUS);
    t.call("doc.confirm", json!({ "id": d["id"] }));
    let mut z = NIMBUS.to_vec();
    z[2] = "Invoice No. NH-7782";
    let offen = t.beleg(&z);
    assert_eq!(offen["positions"][0]["tax"], "RCEU19");
    let stand = |t: &T| { let d = t.call("doc.get", json!({ "id": offen["id"] })); (d["positions"][0]["account"].clone(), d["positions"][0]["tax"].clone()) };
    t.call("company.update", json!({ "small_business": true }));
    assert_eq!(stand(&t), (json!("3143"), json!("RCEU19X")));
    t.call("company.update", json!({ "small_business": false }));
    assert_eq!(stand(&t), (json!("3123"), json!("RCEU19")));
    t.call("company.update", json!({ "vat_exempt": "14" }));
    assert_eq!(stand(&t), (json!("3143"), json!("RCEU19X")));
    // Kopien alter Rechnungen passen sich dem neuen Status an
    let n = T::new(json!({}));
    let k = n.kunde("Kunde GmbH", "DE", "");
    let i = n.rechnung(&k, "2026-11-02", "2026-11-02", "regel", 10000, 19).unwrap();
    let kopie = |n: &T, id: &Value| { let c = n.call("invoice.duplicate", json!({ "id": id, "kind": "rechnung" })); n.call("invoice.get", json!({ "id": c["id"] })) };
    n.call("company.update", json!({ "vat_exempt": "14" }));
    let c = kopie(&n, &i["id"]);
    assert_eq!((&c["tax_mode"], &c["gross"]), (&json!("befreit"), &json!(10000)));
    n.call("company.update", json!({ "small_business": true }));
    let c = kopie(&n, &c["id"]);
    assert_eq!(c["tax_mode"], "klein");
    n.call("company.update", json!({ "small_business": false }));
    let c = kopie(&n, &c["id"]);
    assert_eq!((&c["tax_mode"], &c["gross"]), (&json!("regel"), &json!(11900)));
}

#[test]
fn aeltere_datenbank_bekommt_neue_konten_ohne_eigene_zu_ueberschreiben() {
    let dir = std::env::temp_dir().join(format!("bp-umzug-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("alt.sqlite");
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/../recognition/tests/daten/version1.sqlite"), &path).unwrap();
    {
        // So lag ein Kleinunternehmer mit eigenem Konto 3143 und Erlösen auf 8195 bisher in der Datenbank
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch("UPDATE companies SET small_business=1;
            INSERT INTO accounts(company_id, no, name, kind, key, auto, usual, euer, bwa, custom) SELECT company_id, '3143', 'Mein Fremdkonto', kind, '', '', 'OHNE', euer, bwa, 1 FROM accounts WHERE no='3100';
            INSERT OR IGNORE INTO accounts(company_id, no, name, kind, key, auto, usual, euer, bwa) SELECT company_id, '8195', 'Erlöse als Kleinunternehmer § 19 UStG', 'ertrag', 'erloese_klein', '', 'OHNE', 'E_KLEIN', 'umsatz' FROM accounts WHERE no='3100';").unwrap();
    }
    for _ in 0..2 {
        let app = App::open(Some(&path), Box::new(Zeilen)).unwrap();
        let list = app.call("accounts", &json!({ "company": 1 })).unwrap();
        let find = |no: &str| list.as_array().unwrap().iter().filter(|a| a["no"] == no).map(|a| (a["name"].as_str().unwrap().to_string(), a["auto"].as_str().unwrap().to_string())).collect::<Vec<_>>();
        assert_eq!(find("3143"), vec![("Mein Fremdkonto".into(), "".into())], "eigenes Konto bleibt");
        assert_eq!(find("3145")[0].1, "RCDL19X");
        assert_eq!(find("3435")[0].1, "IGE19X");
        assert_eq!((find("8192").len(), find("8195").len()), (1, 1));
        assert!(find("8195")[0].0.contains("bisheriges"));
        assert_eq!(app.call("bootstrap", &json!({})).unwrap()["companies"][0]["vat_exempt"], "");
    }
    // Auch auf dem eigenen Konto 3143 entsteht die Steuer, dann über den Schlüssel 95
    let app = App::open(Some(&path), Box::new(Zeilen)).unwrap();
    let t = T { app, co: 1 };
    let d = t.beleg(NIMBUS);
    assert_eq!((&d["positions"][0]["account"], &d["positions"][0]["tax"]), (&json!("3143"), &json!("RCEU19X")));
    t.call("doc.confirm", json!({ "id": d["id"] }));
    let p = t.call("datev.preview", json!({ "from": "2026-11-01", "to": "2026-11-30" }));
    assert_eq!(p["checked"], true, "{:#}", p["warnings"]);
    assert!(p["records"].as_array().unwrap().iter().any(|r| r["counter"] == "3143" && r["bu"] == "95"));
    // Windows löscht keine geöffneten Dateien
    drop(t);
    std::fs::remove_dir_all(&dir).unwrap();
}
