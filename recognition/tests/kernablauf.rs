//! Kernablauf 1 bis 5 mit echten PDF- und Bilddateien über denselben Zugang wie die Oberfläche.
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use bp_core::{api::App, db, money, reports};
use bp_recognition::SystemRecognizer;
use rusqlite::Connection;
use serde_json::{json, Value};

struct T {
    app: App,
    co: i64,
}

impl T {
    fn new(chart: &str) -> T {
        let app = App::open(None, Box::new(SystemRecognizer)).unwrap();
        let co = app.call("company.create", &json!({ "demo": true, "chart": chart })).unwrap()["id"].as_i64().unwrap();
        T { app, co }
    }
    fn try_call(&self, m: &str, mut p: Value) -> Result<Value, String> {
        p["company"] = json!(self.co);
        self.app.call(m, &p)
    }
    fn call(&self, m: &str, p: Value) -> Value {
        self.try_call(m, p).unwrap_or_else(|e| panic!("{m}: {e}"))
    }
    fn doc(&self, partner: &str, status: &str) -> Value {
        let l = self.call("doc.list", json!({ "status": status }));
        let d = l.as_array().unwrap().iter().find(|d| d["partner"].as_str().unwrap().contains(partner)).unwrap_or_else(|| panic!("{partner} fehlt in {l:#}")).clone();
        self.call("doc.get", json!({ "id": d["id"] }))
    }
    fn sample(&self, part: &str) -> Value {
        self.app.call("demo.files", &json!({})).unwrap().as_array().unwrap().iter().find(|f| f["name"].as_str().unwrap().contains(part)).unwrap().clone()
    }
    fn balanced(&self) {
        let r = self.call("report", json!({ "id": "susa", "from": "2026-10-01", "to": "2026-12-31" }));
        assert_eq!(r["meta"]["balanced"], true, "{r:#}");
    }
}

fn acc(chart: &str, a: &'static str, b: &'static str) -> &'static str {
    if chart == "SKR04" { b } else { a }
}

#[test]
fn kernablauf_in_beiden_kontenrahmen() {
    for chart in ["SKR03", "SKR04"] {
        let t = T::new(chart);
        t.balanced();

        // (1) Beleg hochladen, Felder erkennen
        for f in ["Strom", "Seminar", "Nimbus", "Foto"] {
            let s = t.sample(f);
            let r = t.call("doc.import", s.clone());
            assert_eq!(r["duplicate"], false);
            assert_eq!(t.call("doc.import", s)["duplicate"], true, "Dublette erkannt");
        }
        let d = t.doc("Stadtwerke", "neu");
        assert_eq!((&d["number"], &d["doc_date"], &d["gross"], &d["tax_rate"]), (&json!("SM-120-88431"), &json!("2026-12-09"), &json!(9401), &json!("19")));
        assert_eq!(d["due_date"], "2026-12-23");
        assert!(d["fields"]["fields"]["gross"]["box"].is_object(), "Fundstelle fehlt");
        assert_eq!(d["pages"].as_array().unwrap().len(), 1);

        // Fotos: gemischte Steuersätze und Bewirtung
        let bon = t.doc("Kaufhalle", "neu");
        assert_eq!((&bon["gross"], &bon["tax_rate"], &bon["number"], &bon["doc_date"], &bon["paid_by"]), (&json!(3726), &json!("19+7"), &json!("4711"), &json!("2026-12-16"), &json!("kasse")), "{bon:#}");
        let meal = t.doc("Gasthaus", "neu");
        assert_eq!((&meal["gross"], &meal["tax_amount"], &meal["tax_rate"]), (&json!(8640), &json!(1379), &json!("19")));
        assert_eq!(meal["positions"][0]["account"], acc(chart, "4650", "6640"));
        assert_eq!((&meal["positions"][0]["gross"], &meal["positions"][1]["gross"]), (&json!(6048), &json!(2592)));

        // (2) Vorschlag mit Begründung, Korrektur wird gelernt
        assert_eq!(d["positions"][0]["account"], acc(chart, "4240", "6325"));
        assert!(d["suggestion"]["reasons"][0].as_str().unwrap().contains("Strom"));
        let holz = t.doc("Tannholz", "neu");
        assert_eq!(holz["suggestion"]["source"], "standard");
        let ziel = acc(chart, "4600", "6600");
        t.call("doc.update", json!({ "id": holz["id"], "patch": { "positions": [{ "account": ziel, "tax": "VST19", "gross": 16660 }] } }));
        assert_eq!(t.call("doc.confirm", json!({ "id": holz["id"] }))["learned"], true);
        let rule = t.call("rule.list", json!({}));
        assert!(rule.as_array().unwrap().iter().any(|r| r["label"].as_str().unwrap().contains("Tannholz") && r["targets"][0]["account"] == ziel));
        // Falscher Betrag blockiert, Korrektur zieht die Aufteilung mit
        let s = t.doc("Hansekontor", "neu");
        let x = t.call("doc.update", json!({ "id": s["id"], "patch": { "gross": 20000 } }));
        assert_eq!(x["positions"][0]["gross"], 20000);
        t.call("doc.update", json!({ "id": s["id"], "patch": { "gross": 18640 } }));

        let ids: Vec<Value> = t.call("doc.list", json!({ "status": "neu" })).as_array().unwrap().iter().map(|d| d["id"].clone()).collect();
        for id in ids {
            t.call("doc.confirm", json!({ "id": id }));
        }
        t.balanced();

        // (3) Kontoauszug als CAMT.053, danach dieselben Umsätze als CSV: nichts doppelt
        let bank = t.call("bank.list", json!({}))[0]["id"].clone();
        let mut camt = t.sample("CAMT");
        camt["bank_id"] = bank.clone();
        assert_eq!(t.call("tx.preview", camt.clone())["count"], 13);
        let r = t.call("tx.import", camt);
        assert_eq!((&r["added"], &r["duplicates"]), (&json!(13), &json!(0)));
        assert_eq!(r["matched"], 11, "{:#}", t.call("tx.open", json!({})));
        let mut csv = t.sample(".csv");
        csv["bank_id"] = bank;
        let r = t.call("tx.import", csv);
        assert_eq!((&r["added"], &r["duplicates"]), (&json!(0), &json!(13)));

        // Offene Fälle: Teilzahlung mit Begründung, Rest über Kontovorschlag
        let open = t.call("tx.open", json!({}));
        let part = open.as_array().unwrap().iter().find(|x| x["amount"] == 100000).expect("Teilzahlung wartet auf Bestätigung").clone();
        assert_eq!(part["candidates"][0]["kind"], "teil");
        t.call("tx.assign", json!({ "id": part["id"], "parts": part["candidates"][0]["parts"] }));
        assert_eq!(t.doc("Stadtmuseum", "gebucht")["direction"], "ausgang");
        for x in t.call("tx.open", json!({})).as_array().unwrap() {
            let sg = &x["account_suggestion"]["positions"];
            let splits = if sg.is_array() { sg.clone() } else { json!([{ "account": acc(chart, "4930", "6815"), "tax": "OHNE", "gross": x["amount"].as_i64().unwrap().abs() }]) };
            t.call("tx.book", json!({ "id": x["id"], "splits": splits }));
        }
        assert_eq!(t.call("tx.open", json!({})).as_array().unwrap().len(), 0);
        t.balanced();

        // Alles zugeordnet: Banksaldo laut Auszug gleich Saldo in den Büchern
        let bank = &t.call("bank.list", json!({}))[0];
        let sheet = t.call("report", json!({ "id": "konto", "account": bank["account"], "from": "2026-10-01", "to": "2026-12-31" }));
        assert_eq!(bank["balance"], sheet["meta"]["balance"]);

        // (4) Auswertungen
        let q = json!({ "from": "2026-10-01", "to": "2026-12-31" });
        let rep = |id: &str| { let mut p = q.clone(); p["id"] = json!(id); t.call("report", p) };
        let bwa = rep("bwa");
        // Netto aller Rechnungen abzüglich 64 € Skonto (2 % von 3.200 €)
        assert_eq!(bwa["meta"]["revenue"], 240000 + 320000 + 185000 + 98000 + 46000 + 32000 + 415000 + 60000 - 6400);
        let euer = rep("euer");
        assert!(euer["meta"]["profit"].as_i64().unwrap() < bwa["meta"]["result"].as_i64().unwrap(), "offene Rechnungen zählen in der EÜR noch nicht");
        let vat = rep("ustva");
        let row = |kz: &str| vat["rows"].as_array().unwrap().iter().find(|r| r["cells"][1]["t"].as_str().is_some_and(|s| s.split(" / ").next() == Some(kz))).unwrap_or_else(|| panic!("Kennzahl {kz} fehlt")).clone();
        assert_eq!(row("81")["cells"][2]["t"], format!("{} €", money::fmt(240000 + 320000 + 185000 + 46000 + 32000 + 415000 - 6400).trim_end_matches(",00")));
        assert_eq!(row("86")["cells"][2]["t"], "600 €");
        assert_eq!(row("21")["cells"][2]["t"], "980 €");
        assert_eq!(row("46")["cells"][2]["t"], "72 €");
        assert_eq!(row("67")["cells"][3]["m"], -1368);
        let op = rep("op");
        assert_eq!(op["meta"]["ausgang"]["sum"], 493850 + 64200 + 120150);
        assert_eq!(op["meta"]["eingang"]["sum"], 0, "{op:#}");

        // Festschreiben, danach nur Storno
        let n = t.call("lock", json!({ "until": "2026-12-23" }))["count"].as_i64().unwrap();
        assert!(n > 30);
        let j = t.call("journal", json!({ "from": "2026-10-01", "to": "2026-12-31" }));
        let mut nos: Vec<i64> = j.as_array().unwrap().iter().filter_map(|e| e["no"].as_i64()).collect();
        nos.sort();
        assert_eq!(nos, (1..=nos.len() as i64).collect::<Vec<_>>(), "Journalnummern lückenlos");
        let locked = t.doc("Kaufhalle", "gebucht");
        assert!(t.try_call("doc.unbook", json!({ "id": locked["id"] })).unwrap_err().contains("stornieren"));

        // (5) DATEV und PDF
        let e = t.call("datev.export", q.clone());
        let raw = B64.decode(e["b64"].as_str().unwrap()).unwrap();
        check_datev(&t, chart, &raw);
        for id in ["euer", "bwa", "susa", "ustva", "op", "journal"] {
            let mut p = q.clone();
            p["id"] = json!(id);
            let f = t.call("report.pdf", p);
            assert!(B64.decode(f["b64"].as_str().unwrap()).unwrap().starts_with(b"%PDF"));
        }
    }
}

/// Liest die Datei wie ein fremdes Programm und rechnet sie gegen die Bücher.
fn check_datev(t: &T, chart: &str, raw: &[u8]) {
    let text = bp_core::bank_import::decode(raw);
    let lines: Vec<&str> = text.split("\r\n").filter(|l| !l.is_empty()).collect();
    let head: Vec<&str> = lines[0].split(';').collect();
    assert_eq!(head.len(), 31);
    assert_eq!(&head[..5], &["\"EXTF\"", "700", "21", "\"Buchungsstapel\"", "13"]);
    assert_eq!(&head[10..16], &["1001", "101", "20260101", "4", "20261001", "20261231"]);
    assert_eq!(head[16], "\"Buchungen 10 bis 12/2026\"", "in der Bezeichnung ist kein Bindestrich erlaubt");
    assert_eq!(head[26], format!("\"{}\"", &chart[3..]));
    let cols = lines[1].split(';').count();
    let mut saldo: std::collections::BTreeMap<String, i64> = Default::default();
    for l in &lines[2..] {
        let f: Vec<&str> = l.split(';').collect();
        assert_eq!(f.len(), cols);
        let v = money::parse(f[0]).unwrap();
        assert!(v > 0 && !f[0].contains('.'), "Umsatz positiv und ohne Tausenderpunkt: {}", f[0]);
        assert!(matches!(f[1], "\"S\"" | "\"H\""));
        assert_eq!(f[9].len(), 4);
        let s = if f[1] == "\"S\"" { v } else { -v };
        *saldo.entry(f[6].into()).or_default() += s;
        // Automatikkonten tragen keinen Schlüssel
        if f[7] == acc(chart, "8400", "4400") || f[7] == acc(chart, "3123", "5923") {
            assert_eq!(f[8], "\"\"");
        }
    }
    // Personenkonten und Bank müssen auf den Cent zu den Büchern passen
    let susa = t.call("report", json!({ "id": "susa", "from": "2026-10-01", "to": "2026-12-31" }));
    let mut checked = 0;
    for r in susa["rows"].as_array().unwrap() {
        let no = r["account"].as_str().unwrap();
        if no.len() == 5 {
            let (d, c) = (r["cells"][3]["m"].as_i64().unwrap(), r["cells"][4]["m"].as_i64().unwrap());
            assert_eq!(saldo.get(no).copied().unwrap_or(0), d - c, "Konto {no}");
            checked += 1;
        }
    }
    assert!(checked > 15);
    let fremd = lines.iter().find(|l| l.contains("Papierwerk") && l.contains("PN-2026-4471")).unwrap();
    assert!(fremd.starts_with("102,90;\"H\";\"EUR\";;;;7000"), "{fremd}");
    assert!(fremd.contains(&format!("{};\"9\";1410;\"PN-2026-4471\"", acc(chart, "4930", "6815"))), "{fremd}");
}

#[test]
fn storno_und_schutz_der_datenbank() {
    let t = T::new("SKR03");
    // Oktober ist festgeschrieben: Storno mit Datum im offenen Zeitraum
    let d = t.doc("Papierwerk", "gebucht");
    assert_eq!(d["entry_locked"], 1);
    assert!(t.try_call("doc.storno", json!({ "id": d["id"], "date": "2026-12-20" })).unwrap_err().contains("Zahlung"));
    t.call("doc.unsettle", json!({ "id": d["id"], "entry_id": d["payments"][0]["entry_id"], "date": "2026-12-20" }));
    assert!(t.try_call("doc.storno", json!({ "id": d["id"], "date": "2026-10-20" })).unwrap_err().contains("festgeschrieben"));
    let s = t.call("doc.storno", json!({ "id": d["id"], "date": "2026-12-20" }));
    assert_eq!(s["status"], "storniert");
    t.balanced();
    let k = t.call("report", json!({ "id": "konto", "account": "4930", "from": "2026-10-01", "to": "2026-12-31" }));
    assert_eq!(k["meta"]["balance"], 0);
    // Neu buchen geht danach mit neuem Datum
    t.call("doc.status", json!({ "id": d["id"], "to": "neu" }));
    t.call("doc.update", json!({ "id": d["id"], "patch": { "doc_date": "2026-12-20" } }));
    t.call("doc.confirm", json!({ "id": d["id"] }));
    t.balanced();
    let a = t.call("audit", json!({}));
    assert!(a.as_array().unwrap().iter().any(|x| x["action"] == "storniert"));
}

#[test]
fn sammelzahlung_wird_immer_ganz_geloest() {
    let t = T::new("SKR03");
    let mut camt = t.sample("CAMT");
    camt["bank_id"] = t.call("bank.list", json!({}))[0]["id"].clone();
    t.call("tx.import", camt);
    let find = |no: &str| t.call("doc.list", json!({ "status": "gebucht" })).as_array().unwrap().iter().find(|d| d["number"] == no).unwrap().clone();
    let (a, b) = (find("RE-2026-0045"), find("RE-2026-0046"));
    assert_eq!((&a["open"], &b["open"]), (&json!(0), &json!(0)), "eine Zahlung deckt beide Rechnungen");
    let entry = t.call("doc.get", json!({ "id": a["id"] }))["payments"][0]["entry_id"].clone();
    t.call("doc.unsettle", json!({ "id": a["id"], "entry_id": entry, "date": "2026-12-23" }));
    assert_eq!(find("RE-2026-0045")["open"], 54740);
    assert_eq!(find("RE-2026-0046")["open"], 38080, "auch die zweite Rechnung ist wieder offen");
    // Erneut zugeordnet bleibt jede Rechnung genau einmal bezahlt
    t.call("tx.match", json!({}));
    assert_eq!((&find("RE-2026-0045")["open"], &find("RE-2026-0046")["open"]), (&json!(0), &json!(0)));
    t.balanced();

    // Bezahlten, festgeschriebenen Beleg in einem Schritt stornieren
    let d = t.doc("Papierwerk", "gebucht");
    let s = t.call("doc.storno", json!({ "id": d["id"], "date": "2026-12-23", "release": true }));
    assert_eq!(s["status"], "storniert");
    assert!(t.call("tx.open", json!({})).as_array().unwrap().iter().any(|x| x["amount"] == -10290), "Zahlung liegt wieder bei den Aufgaben");
    t.balanced();
}

#[test]
fn rechnung_schreiben_stornieren_und_kopieren() {
    let t = T::new("SKR04");
    let list = t.call("invoice.list", json!({}));
    let draft = list.as_array().unwrap().iter().find(|i| i["state"] == "entwurf").unwrap();
    assert_eq!(t.call("invoice.preview", json!({ "id": draft["id"] })).as_array().unwrap().len(), 1);
    let i = t.call("invoice.issue", json!({ "id": draft["id"] }));
    assert_eq!((&i["number"], &i["gross"], &i["open"]), (&json!("RE-2026-0049"), &json!(178500), &json!(178500)));
    assert!(t.try_call("invoice.save", i.clone()).is_err());
    let s = t.call("invoice.cancel", json!({ "id": i["id"], "date": "2026-12-22" }));
    assert_eq!((&s["kind"], &s["gross"], &s["number"]), (&json!("storno"), &json!(-178500), &json!("RE-2026-0050")));
    let offer = list.as_array().unwrap().iter().find(|i| i["kind"] == "angebot").unwrap();
    let n = t.call("invoice.duplicate", json!({ "id": offer["id"], "kind": "rechnung" }));
    assert_eq!(t.call("invoice.get", json!({ "id": n["id"] }))["kind"], "rechnung");
    t.balanced();
}

#[test]
fn manuelle_buchung_anlagen_und_eigene_konten() {
    let t = T::new("SKR03");
    let a = t.call("assets", json!({ "year": 2026 }));
    assert_eq!((&a[0]["cost"], &a[0]["year_amount"]), (&json!(149900), &json!(12492)));
    t.call("asset.depreciate", json!({ "year": 2026 }));
    assert!(t.try_call("asset.depreciate", json!({ "year": 2026 })).is_err(), "nicht zweimal");
    t.call("account.add", json!({ "no": "4931", "name": "Druckmuster", "like": "4930" }));
    t.call("entry.manual", json!({ "date": "2026-12-20", "soll": "4931", "haben": "1000", "amount": 1190, "tax": "VST19", "text": "Muster bar" }));
    assert!(t.try_call("entry.manual", json!({ "date": "2026-12-20", "soll": "1400", "haben": "1000", "amount": 1190, "text": "x" })).unwrap_err().contains("Sammelkonto"));
    assert!(t.try_call("entry.manual", json!({ "date": "2026-10-20", "soll": "4931", "haben": "1000", "amount": 1190, "text": "x" })).unwrap_err().contains("festgeschrieben"));
    let r = t.call("report", json!({ "id": "euer", "from": "2026-12-01", "to": "2026-12-31" }));
    assert!(r["rows"].as_array().unwrap().iter().any(|x| x["account"] == "4931" && x["cells"][1]["m"] == 1000));
    t.balanced();
    // Suche findet Betrag, Text im Beleg und Konto
    for (q, kind) in [("102,90", "beleg"), ("kugelschreiber", "beleg"), ("4931", "konto"), ("kaltenbach", "kontakt"), ("0042", "rechnung")] {
        let s = t.call("search", json!({ "q": q }));
        assert!(s.as_array().unwrap().iter().any(|x| x["kind"] == kind), "{q}: {s:#}");
    }
}

#[test]
fn ist_versteuerung_folgt_der_zahlung() {
    let app = App::open(None, Box::new(SystemRecognizer)).unwrap();
    let co = app.call("company.create", &json!({ "demo": true })).unwrap()["id"].clone();
    app.call("company.update", &json!({ "company": co, "vat_method": "ist" })).unwrap();
    let kz81 = |from: &str, to: &str| {
        let r = app.call("report", &json!({ "company": co, "id": "ustva", "from": from, "to": to })).unwrap();
        r["rows"].as_array().unwrap().iter().find(|r| r["cells"][1]["t"] == "81").map(|r| r["cells"][2]["t"].as_str().unwrap().to_string()).unwrap_or_default()
    };
    // Oktober: nur die bezahlte Rechnung. November: 3.200 € abzüglich 64 € Skonto.
    assert_eq!(kz81("2026-10-01", "2026-10-31"), "2.400 €");
    assert_eq!(kz81("2026-11-01", "2026-11-30"), "3.136 €");
}

#[test]
fn daten_ueberstehen_neustart_und_sind_geschuetzt() {
    let dir = std::env::temp_dir().join(format!("bp-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.sqlite");
    let before = {
        let app = App::open(Some(&path), Box::new(SystemRecognizer)).unwrap();
        app.seed_if_empty().unwrap();
        app.call("journal", &json!({ "company": 1, "from": "2026-01-01", "to": "2026-12-31" })).unwrap()
    };
    let app = App::open(Some(&path), Box::new(SystemRecognizer)).unwrap();
    app.seed_if_empty().unwrap();
    assert_eq!(app.call("bootstrap", &json!({})).unwrap()["companies"].as_array().unwrap().len(), 1);
    assert_eq!(app.call("journal", &json!({ "company": 1, "from": "2026-01-01", "to": "2026-12-31" })).unwrap(), before);
    drop(app);

    // Auch am Programm vorbei lässt sich Festgeschriebenes nicht ändern
    let c: Connection = db::open(Some(&path)).unwrap();
    for sql in ["UPDATE entries SET text='x' WHERE locked=1", "DELETE FROM entries WHERE locked=1", "UPDATE lines SET debit=1 WHERE entry_id IN (SELECT id FROM entries WHERE locked=1)", "DELETE FROM audit"] {
        assert!(c.execute(sql, []).is_err(), "{sql}");
    }
    // Eine schiefe Buchung lässt sich nicht festschreiben
    c.execute("UPDATE lines SET debit=debit+1 WHERE id=(SELECT l.id FROM lines l JOIN entries e ON e.id=l.entry_id WHERE e.locked=0 AND l.debit>0 LIMIT 1)", []).unwrap();
    assert!(c.execute("UPDATE entries SET locked=1 WHERE locked=0", []).is_err());
    let co = db::company(&c, 1).unwrap();
    assert_eq!(reports::susa(&c, &co, "2026-10-01", "2026-12-31").unwrap().meta["balanced"], false);
    // Windows löscht keine geöffneten Dateien
    drop(c);
    std::fs::remove_dir_all(&dir).unwrap();
}
