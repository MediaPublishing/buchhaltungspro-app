//! Mehr als drei Bankkonten je Firma: Nummern, Kontoauszüge, Umbuchungen, Auswertungen, Zahlungsdatei, Export, Umstieg und Landwechsel.
//! Alle Firmen und Namen sind erfunden, die IBAN haben nur eine passende Prüfziffer.
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use bp_core::{
    api::App,
    db,
    extract::{Analysis, PageImage, Recognizer},
};
use serde_json::{json, Value};

struct Leer;
impl Recognizer for Leer {
    fn analyze(&self, _: &[u8], _: &str) -> Result<Analysis, String> {
        Ok(Analysis { pages: vec![PageImage { mime: "image/png".into(), width: 10, height: 14, bytes: vec![1] }], page_count: 1, method: "Test".into(), ..Default::default() })
    }
}

/// IBAN mit passender Prüfziffer
fn iban(land: &str, n: u64) -> String {
    let bban = match land { "DE" => format!("50010517{n:010}"), "AT" => format!("12000{n:011}"), _ => format!("00791{n:012}") };
    let ziffern: String = format!("{bban}{land}00").chars().map(|c| c.to_digit(36).unwrap().to_string()).collect();
    let rest = ziffern.bytes().fold(0u64, |r, b| (r * 10 + (b - b'0') as u64) % 97);
    format!("{land}{:02}{bban}", 98 - rest)
}

struct T {
    app: App,
    co: i64,
    land: &'static str,
}

impl T {
    fn neu(land: &'static str, rahmen: &str) -> T {
        let app = App::open(None, Box::new(Leer)).unwrap();
        let co = app.call("company.create", &json!({ "name": "Prüfwerk Moser", "land": land, "chart": rahmen, "street": "Weg 1", "zip": "1010", "city": "Musterort" })).unwrap()["id"].as_i64().unwrap();
        T { app, co, land }
    }
    fn versuch(&self, m: &str, mut p: Value) -> Result<Value, String> {
        p["company"] = json!(self.co);
        self.app.call(m, &p)
    }
    fn call(&self, m: &str, p: Value) -> Value {
        self.versuch(m, p).unwrap_or_else(|e| panic!("{} {m}: {e}", self.land))
    }
    /// Konto `n` mit Anfangsbestand von n mal 1.000
    fn bank(&self, n: u64) -> i64 {
        self.call("bank.save", json!({ "name": format!("Konto {n}"), "iban": iban(self.land, n), "opening": n * 100_000, "opening_date": "2026-01-01" }))["id"].as_i64().unwrap()
    }
    fn banken(&self) -> Vec<Value> {
        self.call("bank.list", json!({})).as_array().unwrap().clone()
    }
    fn nummern(&self) -> Vec<String> {
        self.banken().iter().map(|b| b["account"].as_str().unwrap().to_string()).collect()
    }
    fn konten(&self) -> Vec<Value> {
        self.call("accounts", json!({})).as_array().unwrap().clone()
    }
    fn report(&self, id: &str) -> Value {
        self.call("report", json!({ "id": id, "from": "2026-01-01", "to": "2026-12-31" }))
    }
    fn saldo(&self, konto: &str) -> i64 {
        self.call("report", json!({ "id": "konto", "account": konto, "from": "2026-01-01", "to": "2026-12-31" }))["meta"]["balance"].as_i64().unwrap()
    }
}

/// Ein Auszug, wie ihn viele Banken liefern: die eigene IBAN über der Tabelle, die der Gegenseite in der Zeile
fn csv(eigene: &str, zeilen: &[(&str, &str, &str, &str)]) -> String {
    let mut s = format!("Umsätze Girokonto;{eigene}\n\nBuchungstag;Name;IBAN;Verwendungszweck;Betrag\n");
    zeilen.iter().for_each(|(tag, gegen, zweck, betrag)| s += &format!("{tag};Gegenseite;{gegen};{zweck};{betrag}\n"));
    s
}

const LAENDER: [(&str, &str, [&str; 5], usize); 4] = [
    ("DE", "SKR03", ["1200", "1210", "1220", "1230", "1240"], 9),
    ("DE", "SKR04", ["1800", "1810", "1820", "1830", "1840"], 9),
    ("AT", "EKR", ["2800", "2801", "2802", "2803", "2804"], 85),
    ("CH", "KMU", ["1020", "1021", "1010", "1022", "1023"], 26),
];

#[test]
fn nummern_je_kontenrahmen_bis_zur_grenze() {
    for (land, rahmen, nummern, platz) in LAENDER {
        let t = T::neu(land, rahmen);
        let vorher = t.konten();
        for n in 0..platz {
            // Das Sachkonto kommt mit dem Bankkonto, vorher gibt es kein leeres
            assert_eq!(t.konten().len(), vorher.len() + n.saturating_sub(3), "{rahmen} vor Konto {}", n + 1);
            t.bank(n as u64 + 1);
        }
        assert_eq!(t.nummern()[..5], nummern, "{rahmen}");
        let konten = t.konten();
        for (n, b) in t.banken().iter().enumerate().skip(3) {
            let k = konten.iter().find(|k| k["no"] == b["account"]).unwrap();
            assert_eq!((k["key"].clone(), k["name"].clone(), k["kind"].as_str(), k["custom"].as_i64()), (json!(format!("bank{}", n + 1)), json!(format!("Bank {}", n + 1)), Some("aktiv"), Some(0)));
        }
        let mut alle = t.nummern();
        alle.sort();
        alle.dedup();
        assert_eq!(alle.len(), platz, "{rahmen}: jede Nummer nur einmal");
        let m = t.versuch("bank.save", json!({ "name": "Eins zu viel" })).unwrap_err();
        assert!(m.contains(&format!("höchstens {platz}")) && m.contains(rahmen) && !m.contains("anderes Konto"), "{m}");
        assert_eq!(t.konten().len(), konten.len(), "nach der Absage bleibt nichts liegen");
    }
    // Die Grenzen liegen neben den festen Konten: 2885 und 1045 bleiben frei für ihren Zweck
    let t = T::neu("AT", "EKR");
    (0..85).for_each(|n| { t.bank(n + 1); });
    assert_eq!(t.nummern()[84], "2884");
}

#[test]
fn vergebene_nummern_bleiben_was_sie_sind() {
    for (land, rahmen, [_, zwei, _, vier, fuenf], platz) in LAENDER {
        let t = T::neu(land, rahmen);
        t.call("account.add", json!({ "no": vier, "name": "Treuhandkonto", "like": zwei }));
        (1..=4).for_each(|n| { t.bank(n); });
        assert_eq!(t.nummern()[3], fuenf, "{rahmen}");
        let k = t.konten().into_iter().find(|k| k["no"] == vier).unwrap();
        assert_eq!((k["name"].as_str(), k["key"].as_str(), k["custom"].as_i64()), (Some("Treuhandkonto"), Some(""), Some(1)));
        (5..platz as u64).for_each(|n| { t.bank(n); });
        let m = t.versuch("bank.save", json!({ "name": "Eins zu viel" })).unwrap_err();
        assert!(m.contains("Eine der Nummern dafür benutzt du schon für ein anderes Konto."), "{m}");
    }
}

#[test]
fn fuenf_konten_vom_auszug_bis_zum_export() {
    for (land, rahmen, nummern, _) in LAENDER {
        let t = T::neu(land, rahmen);
        let ids: Vec<i64> = (1..=5).map(|n| t.bank(n)).collect();
        let w = if land == "CH" { "CHF" } else { "EUR" };

        // Jeder Auszug findet sein Konto über die IBAN. In der ersten Zeile steht eine Umbuchung, also auch die IBAN eines anderen eigenen Kontos.
        for n in 1..=5u64 {
            let anderes = iban(land, n % 5 + 1);
            let datei = csv(&iban(land, n), &[("02.03.2026", &anderes, "Umbuchung", &format!("-{n}0,00")), ("03.03.2026", &iban(land, 900 + n), "Einkauf", &format!("-{n},00"))]);
            let b64 = B64.encode(&datei);
            let v = t.call("tx.preview", json!({ "b64": b64 }));
            assert_eq!((v["bank_id"].as_i64(), v["count"].as_i64()), (Some(ids[n as usize - 1]), Some(2)), "{rahmen}: Auszug {n}");
            // Ohne eigene IBAN in der Datei rät die App nicht das Konto der Gegenseite
            let ohne = datei.replace(&format!("Umsätze Girokonto;{}", iban(land, n)), "Umsätze Girokonto");
            assert!(t.call("tx.preview", json!({ "b64": B64.encode(ohne) }))["bank_id"].is_null(), "{rahmen}: Auszug {n} ohne eigene IBAN");
            let i = t.call("tx.import", json!({ "bank_id": v["bank_id"], "name": "a.csv", "b64": b64 }));
            assert_eq!((i["added"].as_i64(), i["duplicates"].as_i64()), (Some(2), Some(0)));
            let i = t.call("tx.import", json!({ "bank_id": v["bank_id"], "name": "a.csv", "b64": b64 }));
            assert_eq!((i["added"].as_i64(), i["duplicates"].as_i64()), (Some(0), Some(2)), "{rahmen}: derselbe Auszug noch einmal");
        }
        // Die Gegenseite der Umbuchungen kommt als CAMT.053. Das Konto steht im Auszug, ein falsches lehnt die App ab.
        for n in 1..=5u64 {
            let von = (n + 3) % 5 + 1;
            let xml = format!("<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:camt.053.001.08\"><BkToCstmrStmt><Stmt><Acct><Id><IBAN>{}</IBAN></Id><Ccy>{w}</Ccy></Acct><Ntry><Amt Ccy=\"{w}\">{von}0.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts><Cd>BOOK</Cd></Sts><BookgDt><Dt>2026-03-02</Dt></BookgDt><NtryDtls><TxDtls><RltdPties><DbtrAcct><Id><IBAN>{}</IBAN></Id></DbtrAcct></RltdPties><RmtInf><Ustrd>Umbuchung</Ustrd></RmtInf></TxDtls></NtryDtls></Ntry></Stmt></BkToCstmrStmt></Document>", iban(land, n), iban(land, von));
            let b64 = B64.encode(xml);
            let v = t.call("tx.preview", json!({ "b64": b64 }));
            assert_eq!(v["bank_id"].as_i64(), Some(ids[n as usize - 1]), "{rahmen}: CAMT {n}");
            assert!(t.versuch("tx.import", json!({ "bank_id": ids[n as usize % 5], "name": "a.xml", "b64": b64 })).unwrap_err().contains("gehört zu"));
            assert_eq!(t.call("tx.import", json!({ "bank_id": v["bank_id"], "name": "a.xml", "b64": b64 }))["added"], 1);
            assert_eq!(t.call("tx.import", json!({ "bank_id": v["bank_id"], "name": "a.xml", "b64": b64 }))["duplicates"], 1);
        }

        // Umbuchungen laufen auf beiden Seiten über den Geldtransit, der Einkauf ist Aufwand
        let aufwand = t.konten().into_iter().find(|k| k["key"] == "buerobedarf" || k["key"] == "sonstige").unwrap()["no"].clone();
        let offen = t.call("tasks", json!({}))["transactions"].as_array().unwrap().clone();
        assert_eq!(offen.len(), 15);
        for x in &offen {
            let konto = if x["purpose"] == "Umbuchung" {
                let s = &x["account_suggestion"];
                assert!(s["reasons"][0].as_str().unwrap().contains("dein eigenes Konto") || s["source"] == "gelernt", "{rahmen}: {s}");
                s["positions"][0]["account"].clone()
            } else {
                aufwand.clone()
            };
            t.call("tx.book", json!({ "id": x["id"], "text": "", "splits": [{ "account": konto, "tax": "OHNE", "gross": x["amount"].as_i64().unwrap().abs(), "text": "" }] }));
        }
        let transit = t.konten().into_iter().find(|k| k["key"] == "transit").unwrap()["no"].as_str().unwrap().to_string();
        assert_eq!(t.saldo(&transit), 0, "{rahmen}: jede Umbuchung ist auf beiden Seiten angekommen");
        let (ergebnis, ein, aus) = match land { "DE" => ("euer", "income", "expense"), "AT" => ("ear", "income", "expense"), _ => ("einnahmen", "income", "expense") };
        let m = &t.report(ergebnis)["meta"];
        if m[ein].is_number() {
            assert_eq!((m[ein].as_i64(), m[aus].as_i64()), (Some(0), Some(1500)), "{rahmen}: Umbuchungen sind weder Einnahme noch Ausgabe {m}");
        }
        assert_eq!(m["profit"].as_i64(), Some(-1500), "{rahmen}: {m}");

        // Saldo je Konto in der App und in den Büchern: Anfang, minus Umbuchung, minus Einkauf, plus Umbuchung vom Nachbarn
        let mut summe = 0;
        for (i, b) in t.banken().iter().enumerate() {
            let n = i as i64 + 1;
            let soll = n * 100_000 - n * 1_000 - n * 100 + ((n + 3) % 5 + 1) * 1_000;
            assert_eq!((b["account"].as_str(), b["balance"].as_i64(), t.saldo(nummern[i])), (Some(nummern[i]), Some(soll), soll), "{rahmen}: Konto {n}");
            summe += soll;
        }
        assert_eq!(summe, 1_500_000 - 1_500);
        assert_eq!(t.report("susa")["meta"]["balanced"], true);
        assert_eq!(t.call("plan", json!({ "months": 3 }))["bank"].as_i64(), Some(summe), "{rahmen}: Die Liquidität zählt alle fünf");
        if land == "CH" {
            let v = t.report("vermoegen");
            assert_eq!((v["meta"]["assets"].as_i64(), v["meta"]["balanced"].as_bool()), (Some(summe), Some(true)));
            assert!(v["rows"].to_string().contains("1023 Bank 5"), "{}", v["rows"]);
        }
        let monat = t.call("closing", json!({ "month": "2026-03" })).to_string();
        assert!((1..=5).all(|n| monat.contains(&format!("Konto {n}"))), "{rahmen}: Der Monatsabschluss nennt jedes Konto mit fehlendem Auszug: {monat}");

        // Von Hand geht auf ein weiteres Bankkonto genauso wenig wie auf das erste
        for k in [nummern[0], nummern[4]] {
            let m = t.versuch("entry.manual", json!({ "date": "2026-03-04", "soll": aufwand, "haben": k, "amount": 100, "tax": "OHNE", "text": "Versuch" })).unwrap_err();
            assert!(m.contains("Kontoauszug"), "{m}");
        }

        // Zahlungsdatei vom fünften Konto
        let d = t.call("doc.import", json!({ "name": "r.pdf", "b64": B64.encode("%PDF r") }))["id"].clone();
        t.call("contact.save", json!({ "name": "Papierhaus Muster", "is_supplier": true, "country": land, "city": "Musterort", "zip": "1010", "street": "Weg 2", "iban": iban(land, 77) }));
        t.call("doc.update", json!({ "id": d, "patch": { "partner": "Papierhaus Muster", "number": "R-1", "doc_date": "2026-03-05", "gross": 4_200, "positions": [{ "account": aufwand, "tax": "OHNE", "gross": 4_200, "text": "" }] } }));
        t.call("doc.confirm", json!({ "id": d }));
        let z = t.call("sepa.create", json!({ "bank_id": ids[4], "date": db::today(), "ids": [d] }));
        let xml = String::from_utf8(B64.decode(z["b64"].as_str().unwrap()).unwrap()).unwrap();
        assert!(xml.contains(&format!("<DbtrAcct><Id><IBAN>{}</IBAN>", iban(land, 5))) && !xml.contains(&iban(land, 1)), "{xml}");
        assert_eq!(t.call("sepa.list", json!({}))["runs"][0]["bank"], "Konto 5");

        // Export: alle fünf Konten, und die Gegenrechnung mit dem Journal geht auf
        let zeit = json!({ "from": "2026-01-01", "to": "2026-12-31", "format": "csv" });
        let art = if land == "DE" { "datev" } else { "buchungsliste" };
        assert_eq!(t.call(&format!("{art}.preview"), zeit.clone())["checked"], true, "{rahmen}");
        let x = B64.decode(t.call(&format!("{art}.export"), zeit)["b64"].as_str().unwrap()).unwrap();
        let x: String = x.iter().map(|b| *b as char).collect();
        assert!(nummern.iter().all(|n| x.contains(n)), "{rahmen}: {x}");
    }
}

#[test]
fn umstieg_macht_aus_sachkonten_keine_bankkonten() {
    let buchungen = "Datum;Belegnummer;Text;Konto;Gegenkonto;Betrag\n05.03.2026;1;Festgeld;1230;1200;500,00\n06.03.2026;2;Zinsen;1230;2650;12,00\n";
    let nimm = |t: &T| t.call("umstieg.import", json!({ "kind": "buchungen", "name": "a.csv", "b64": B64.encode(buchungen) }));
    // Wie in 0.5.0: 1230 ist dem Kontenrahmen fremd und kommt als Sachkonto an
    let t = T::neu("DE", "SKR03");
    let r = nimm(&t);
    assert_eq!((r["count"].as_i64(), r["errors"].as_i64()), (Some(2), Some(0)), "{r:#}");
    assert_eq!(t.nummern(), ["1200"], "nur das Konto aus dem Kontenrahmen ist ein Bankkonto");
    assert_eq!((t.saldo("1230"), t.konten().iter().find(|k| k["no"] == "1230").unwrap()["key"].as_str()), (51_200, Some("")));
    // Weitere Bankkonten lassen es stehen
    (2..=4).for_each(|n| { t.bank(n); });
    assert_eq!(t.nummern(), ["1200", "1210", "1220", "1240"]);
    assert_eq!(t.saldo("1230"), 51_200);

    // Ist 1230 in der Firma schon ein Bankkonto, bekommt es auch die Umsätze. Sonst stimmte der Kontostand nicht.
    let t = T::neu("DE", "SKR03");
    (1..=4).for_each(|n| { t.bank(n); });
    let r = nimm(&t);
    assert_eq!(r["errors"].as_i64(), Some(0), "{r:#}");
    let b = t.banken();
    assert_eq!((b.len(), b[3]["account"].as_str(), b[3]["balance"].as_i64(), t.saldo("1230")), (4, Some("1230"), Some(451_200), 451_200));
    // Die Rücknahme lässt das selbst angelegte Bankkonto stehen
    t.call("umstieg.undo", json!({ "id": r["id"] }));
    assert_eq!((t.nummern()[3].as_str(), t.banken()[3]["balance"].as_i64(), t.saldo("1230")), ("1230", Some(400_000), 400_000));
}

#[test]
fn landwechsel_behaelt_alle_konten() {
    let t = T::neu("DE", "SKR04");
    for n in 1..=6 {
        t.call("bank.save", json!({ "name": format!("Konto {n}") }));
    }
    let ids: Vec<Value> = t.banken().iter().map(|b| b["id"].clone()).collect();
    for (land, nummern) in [("AT", ["2800", "2801", "2802", "2803", "2804", "2805"]), ("CH", ["1020", "1021", "1010", "1022", "1023", "1024"]), ("DE", ["1200", "1210", "1220", "1230", "1240", "1250"])] {
        assert!(t.call("land.vorschau", json!({ "land": land }))["sperre"].is_null());
        t.call("land.wechseln", json!({ "land": land }));
        assert_eq!(t.nummern(), nummern, "{land}");
        assert_eq!(t.banken().iter().map(|b| b["id"].clone()).collect::<Vec<_>>(), ids);
        let konten = t.konten();
        assert!(nummern.iter().all(|n| konten.iter().any(|k| k["no"] == *n)) && konten.iter().filter(|k| k["name"].as_str().unwrap().starts_with("Bank ") && k["custom"] == 0 && k["key"].as_str().unwrap().len() < 7).count() <= 6, "{land}");
    }
    // Mehr Konten, als das andere Land zulässt: Die App sagt es vorher und ändert nichts
    let t = T::neu("AT", "EKR");
    (0..10).for_each(|n| { t.call("bank.save", json!({ "name": format!("Konto {n}") })); });
    let v = t.call("land.vorschau", json!({ "land": "DE" }));
    assert!(v["sperre"].as_str().unwrap().contains("hat 10 Bankkonten, in Deutschland sind höchstens 9 möglich"), "{v}");
    assert_eq!(t.versuch("land.wechseln", json!({ "land": "DE" })).unwrap_err(), v["sperre"].as_str().unwrap());
    assert_eq!((t.nummern()[9].as_str(), t.call("land.vorschau", json!({ "land": "CH" }))["sperre"].is_null()), ("2809", true));
}
