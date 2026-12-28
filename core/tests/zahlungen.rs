//! Zahlungsdateien und Kontoauszüge in Österreich und der Schweiz, siehe reference/laender/umfang.md und schweiz.md Abschnitt 9.
//! Das Schweizer Schema liegt nicht vor. Geprüft wird deshalb der Aufbau Feld für Feld gegen das Muster aus der Recherche.
//! Namen sind erfunden, IBAN und Referenzen sind Muster.
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use bp_core::{
    api::App,
    db,
    extract::{Analysis, PageImage, Recognizer},
};
use serde_json::{json, Value};

/// Der „Beleg“ enthält nur den Text des QR-Codes
struct Codes;
impl Recognizer for Codes {
    fn analyze(&self, _: &[u8], _: &str) -> Result<Analysis, String> {
        Ok(Analysis { pages: vec![PageImage { mime: "image/png".into(), width: 10, height: 14, bytes: vec![1] }], page_count: 1, method: "Test".into(), ..Default::default() })
    }
    fn codes(&self, b: &[u8], _: &str) -> Vec<String> {
        String::from_utf8_lossy(b).split_once("QR:").map(|x| vec![x.1.to_string()]).unwrap_or_default()
    }
}

const QR_IBAN: &str = "CH4431999123000889012";
const IBAN_CH: &str = "CH5800791123000889012";
const IBAN_AT: &str = "AT611904300234573201";
const IBAN_DE: &str = "DE89370400440532013000";
const QRR: &str = "210000000003139471430009017";
const SCOR: &str = "RF18539007547034";

struct T {
    app: App,
    co: i64,
}
impl T {
    fn neu(land: &str, iban: &str) -> T {
        let app = App::open(None, Box::new(Codes)).unwrap();
        let co = app.call("company.create", &json!({ "name": "Prüfwerk Moser", "land": land, "street": "Prüfweg 2a", "zip": "8000", "city": "Musterdorf", "vat_id": if land == "CH" { "CHE-109.322.551" } else { "" }, "iban": iban })).unwrap()["id"].as_i64().unwrap();
        T { app, co }
    }
    fn versuch(&self, m: &str, mut p: Value) -> Result<Value, String> {
        p["company"] = json!(self.co);
        self.app.call(m, &p)
    }
    fn call(&self, m: &str, p: Value) -> Value {
        self.versuch(m, p).unwrap_or_else(|e| panic!("{m}: {e}"))
    }
    fn bank(&self, iban: &str) -> i64 {
        self.call("bank.save", json!({ "name": "Geschäftskonto", "iban": iban, "opening": 1_000_000, "opening_date": "2026-01-01" }))["id"].as_i64().unwrap()
    }
    fn beleg(&self, name: &str, code: &str) -> Value {
        let id = self.call("doc.import", json!({ "name": name, "b64": B64.encode(format!("%PDF-1.4\n{name}\n{}{code}", if code.is_empty() { "" } else { "QR:" })) }))["id"].clone();
        self.call("doc.get", json!({ "id": id }))
    }
    /// Bucht einen Beleg auf das erste passende Aufwandskonto
    fn buchen(&self, id: &Value, mehr: Value) {
        let mut patch = json!({ "doc_date": "2026-11-03", "tax_rate": "0" });
        mehr.as_object().unwrap().iter().for_each(|(k, v)| patch[k] = v.clone());
        let d = self.call("doc.update", json!({ "id": id, "patch": patch }));
        let konten = self.call("accounts", json!({}));
        let konto = konten.as_array().unwrap().iter().find(|a| a["kind"] == "aufwand").unwrap()["no"].clone();
        self.call("doc.update", json!({ "id": id, "patch": { "positions": [{ "account": konto, "tax": "OHNE", "gross": d["gross"], "text": "" }] } }));
        self.call("doc.confirm", json!({ "id": id }));
    }
    fn liste(&self) -> Vec<Value> {
        self.call("sepa.list", json!({}))["items"].as_array().unwrap().clone()
    }
}
fn datei(v: &Value) -> String {
    String::from_utf8(B64.decode(v["b64"].as_str().unwrap()).unwrap()).unwrap()
}
fn code(iban: &str, name: &str, ort: &str, betrag: &str, waehrung: &str, art: &str, referenz: &str) -> String {
    format!("SPC\n0200\n1\n{iban}\nS\n{name}\nRue du Lac\n1268\n2501\n{ort}\nCH\n\n\n\n\n\n\n\n{betrag}\n{waehrung}\n\n\n\n\n\n\n\n{art}\n{referenz}\n\nEPD")
}
/// Baum als Text, eine Zeile je Blatt: „PmtInf/CdtTrfTxInf/Cdtr/Nm=…“
fn blaetter(xml: &str) -> Vec<String> {
    fn rein(n: roxmltree::Node, pfad: &str, out: &mut Vec<String>) {
        for k in n.children().filter(|k| k.is_element()) {
            let p = format!("{pfad}/{}", k.tag_name().name());
            if k.children().any(|x| x.is_element()) {
                rein(k, &p, out);
            } else {
                out.push(format!("{p}{}={}", k.attributes().map(|a| format!("[{}]", a.value())).collect::<String>(), k.text().unwrap_or("")));
            }
        }
    }
    let d = roxmltree::Document::parse(xml).unwrap();
    let mut out = vec![];
    rein(d.root_element(), "", &mut out);
    out
}

#[test]
fn schweiz_zahlt_im_inland_mit_der_referenz_aus_dem_code() {
    let t = T::neu("CH", IBAN_CH);
    let bank = t.bank(IBAN_CH);
    let a = t.beleg("a.pdf", &code(QR_IBAN, "Müller & Söhne AG", "Biel/Bienne", "3949.75", "CHF", "QRR", QRR));
    let b = t.beleg("b.pdf", &code("CH9300762011623852957", "Papeterie Muster", "Olten", "50.00", "CHF", "SCOR", SCOR));
    let c = t.beleg("c.pdf", &code("CH9300762011623852957", "Papeterie Muster", "Olten", "0.05", "CHF", "NON", ""));
    t.buchen(&a["id"], json!({}));
    t.buchen(&b["id"], json!({}));
    t.buchen(&c["id"], json!({ "number": "R-3" }));
    // Die Anschrift aus dem Code steht jetzt beim Kontakt
    let k = t.call("contact.list", json!({ "q": "Söhne" }))[0].clone();
    assert_eq!((k["street"].as_str(), k["zip"].as_str(), k["city"].as_str(), k["country"].as_str()), (Some("Rue du Lac 1268"), Some("2501"), Some("Biel/Bienne"), Some("CH")));
    assert!(t.liste().iter().all(|x| x["sperre"] == "" && x["iban_ok"] == true), "{:#?}", t.liste());
    let v = t.call("sepa.create", json!({ "bank_id": bank, "date": db::today(), "ids": [a["id"], b["id"], c["id"]] }));
    assert!(v["name"].as_str().unwrap().starts_with("Zahlungsauftrag"));
    let xml = datei(&v);
    assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>") && !xml.contains("SEPA") && !xml.contains("SLEV") && !xml.contains("EUR") && !xml.contains("><\\/"), "{xml}");
    let bl = blaetter(&xml);
    let kopf: Vec<&String> = bl.iter().filter(|l| !l.contains("CdtTrfTxInf")).collect();
    for soll in ["GrpHdr/NbOfTxs=3", "GrpHdr/CtrlSum=3999.80", "PmtInf/PmtMtd=TRF", "PmtInf/Dbtr/Nm=Pruefwerk Moser", "PmtInf/DbtrAcct/Id/IBAN=CH5800791123000889012", "PmtInf/DbtrAgt/FinInstnId/ClrSysMmbId/ClrSysId/Cd=CHBCC", "PmtInf/DbtrAgt/FinInstnId/ClrSysMmbId/MmbId=791"] {
        assert!(kopf.iter().any(|l| l.ends_with(soll)), "{soll}: {kopf:#?}");
    }
    let zahlung: Vec<String> = bl.iter().filter_map(|l| l.split_once("CdtTrfTxInf/").map(|x| x.1.to_string())).collect();
    let id = |v: &Value| zahlung.iter().find(|l| l.starts_with("PmtId/EndToEndId=") && l.ends_with(&format!("-{v}"))).unwrap().split_once('=').unwrap().1.to_string();
    let soll = |v: &Value, betrag: &str, rest: &[&str]| [vec![format!("PmtId/InstrId={}", id(v)), format!("PmtId/EndToEndId={}", id(v)), format!("Amt/InstdAmt[CHF]={betrag}")], rest.iter().map(|s| s.to_string()).collect()].concat();
    let adresse = ["Cdtr/PstlAdr/StrtNm=Rue du Lac", "Cdtr/PstlAdr/BldgNb=1268", "Cdtr/PstlAdr/PstCd=2501"];
    let will = [
        soll(&a["id"], "3949.75", &[&["Cdtr/Nm=Mueller + Soehne AG"], &adresse[..], &["Cdtr/PstlAdr/TwnNm=Biel/Bienne", "Cdtr/PstlAdr/Ctry=CH", "CdtrAcct/Id/IBAN=CH4431999123000889012", "RmtInf/Strd/CdtrRefInf/Tp/CdOrPrtry/Prtry=QRR", "RmtInf/Strd/CdtrRefInf/Ref=210000000003139471430009017"]].concat()),
        soll(&b["id"], "50.00", &[&["Cdtr/Nm=Papeterie Muster"], &adresse[..], &["Cdtr/PstlAdr/TwnNm=Olten", "Cdtr/PstlAdr/Ctry=CH", "CdtrAcct/Id/IBAN=CH9300762011623852957", "RmtInf/Strd/CdtrRefInf/Tp/CdOrPrtry/Cd=SCOR", "RmtInf/Strd/CdtrRefInf/Ref=RF18539007547034"]].concat()),
        soll(&c["id"], "0.05", &[&["Cdtr/Nm=Papeterie Muster"], &adresse[..], &["Cdtr/PstlAdr/TwnNm=Olten", "Cdtr/PstlAdr/Ctry=CH", "CdtrAcct/Id/IBAN=CH9300762011623852957", "RmtInf/Ustrd=R-3"]].concat()),
    ]
    .concat();
    assert_eq!(zahlung, will);
}

#[test]
fn schweiz_sperrt_was_nicht_dazugehoert() {
    let t = T::neu("CH", IBAN_CH);
    let bank = t.bank(IBAN_CH);
    let hand = |name: &str, iban: &str, mehr: Value| {
        let d = t.beleg(&format!("{name}.pdf"), "");
        let mut k = json!({ "name": name, "is_supplier": true, "iban": iban, "country": "CH", "city": "Olten" });
        mehr.as_object().unwrap().iter().for_each(|(a, b)| k[a] = b.clone());
        t.call("contact.save", k);
        t.buchen(&d["id"], json!({ "partner": name, "gross": 1000 }));
        d["id"].clone()
    };
    let grund = |id: &Value| t.liste().into_iter().find(|x| x["id"] == *id).unwrap()["sperre"].as_str().unwrap().to_string();
    let ausland = hand("Büro München", IBAN_DE, json!({}));
    let ohne_ort = hand("Ohne Ort", "CH9300762011623852957", json!({ "city": "" }));
    let ohne_ref = hand("QR ohne Referenz", QR_IBAN, json!({}));
    let ohne_iban = hand("Ohne IBAN", "", json!({}));
    let gut = hand("Mit Ort", IBAN_CH, json!({}));
    assert!(grund(&ausland).contains("Ausland") && grund(&ohne_ort).contains("Ort oder Land") && grund(&ohne_ref).contains("QR-Referenz") && grund(&ohne_iban).contains("IBAN fehlt"));
    assert_eq!(grund(&gut), "");
    let eur = t.beleg("eur.pdf", &code("CH5604835012345678009", "Euro AG", "Olten", "10.00", "EUR", "NON", ""));
    t.buchen(&eur["id"], json!({ "gross": 950 }));
    assert!(grund(&eur["id"]).contains("lautet auf EUR"));
    for id in [&ausland, &ohne_ort, &ohne_ref, &ohne_iban, &eur["id"]] {
        assert!(t.versuch("sepa.create", json!({ "bank_id": bank, "date": db::today(), "ids": [gut, id] })).unwrap_err().contains("geht nicht in die Zahlungsdatei"));
    }
    // Die Referenz lässt sich auch nach dem Buchen nachtragen, aber nur mit richtiger Prüfziffer
    assert!(t.versuch("doc.update", json!({ "id": ohne_ref, "patch": { "pay_ref": "21 00000 00003 13947 14300 09018" } })).unwrap_err().contains("Prüfziffer"));
    t.call("doc.update", json!({ "id": ohne_ref, "patch": { "pay_ref": "21 00000 00003 13947 14300 09017" } }));
    assert_eq!(grund(&ohne_ref), "");
    assert!(t.versuch("doc.update", json!({ "id": ohne_ref, "patch": { "gross": 1 } })).is_err());
    // Von einem Konto außerhalb der Schweiz oder einer QR-IBAN geht nichts ab
    let fremd = t.bank(IBAN_AT);
    assert!(t.versuch("sepa.create", json!({ "bank_id": fremd, "date": db::today(), "ids": [gut] })).unwrap_err().contains("normale IBAN"));
    assert!(t.versuch("bank.save", json!({ "name": "QR", "iban": QR_IBAN })).unwrap_err().contains("QR-IBAN"));
    // Den GiroCode gibt es dort nicht
    assert!(t.versuch("doc.giro", json!({ "id": gut })).is_err());
}

#[test]
fn oesterreich_zahlt_wie_deutschland() {
    let mut dateien = vec![];
    for land in ["DE", "AT"] {
        let t = T::neu(land, IBAN_AT);
        let bank = t.bank(IBAN_AT);
        t.call("contact.save", json!({ "name": "Bürohaus Donau", "is_supplier": true, "iban": IBAN_DE }));
        let d = t.beleg("a.pdf", "");
        t.buchen(&d["id"], json!({ "partner": "Bürohaus Donau", "number": "R-7", "gross": 12_000 }));
        let g = t.call("doc.giro", json!({ "id": d["id"] }));
        assert_eq!((g["iban"].as_str(), g["amount"].as_i64()), (Some(IBAN_DE), Some(12_000)));
        assert!(t.liste()[0]["sperre"].is_null());
        let v = t.call("sepa.create", json!({ "bank_id": bank, "date": db::today(), "ids": [d["id"]] }));
        assert!(v["name"].as_str().unwrap().starts_with("SEPA-Ueberweisung"));
        // Zeitpunkt und Kennung der Datei sind immer anders
        dateien.push(blaetter(&datei(&v)).into_iter().filter(|l| !["MsgId", "CreDtTm", "PmtInfId"].iter().any(|w| l.contains(w))).collect::<Vec<_>>());
    }
    assert_eq!(dateien[0], dateien[1]);
    assert!(dateien[1].iter().any(|l| l.ends_with("SvcLvl/Cd=SEPA")) && dateien[1].iter().any(|l| l.ends_with("InstdAmt[EUR]=120.00")));
}

/// Kontoauszug in Franken: Die Referenz ordnet zu, auch wenn Name und Verwendungszweck nichts hergeben. Bei falschem Betrag fragt die App.
#[test]
fn schweizer_kontoauszug_ordnet_ueber_die_referenz_zu() {
    for iban in [QR_IBAN, IBAN_CH] {
        let t = T::neu("CH", iban);
        let bank = t.bank(IBAN_CH);
        let kunde = t.call("contact.save", json!({ "name": "Kundin AG", "is_customer": true, "street": "Weg 9", "zip": "4001", "city": "Beispielstadt", "country": "CH" }))["id"].clone();
        let mut belege = vec![];
        for netto in [10_000, 10_000, 20_000] {
            let id = t.call("invoice.save", json!({ "kind": "rechnung", "contact_id": kunde, "date": "2026-11-03", "service_date": "2026-11-03", "due_date": "2026-12-03", "tax_mode": "regel", "intro": "", "outro": "", "items": [{ "text": "Arbeit", "qty": 1000, "unit": "", "price": netto, "rate": 8.1 }] }))["id"].clone();
            let r = t.call("invoice.issue", json!({ "id": id, "bestaetigt": [] }));
            belege.push(t.call("doc.get", json!({ "id": r["document_id"] })));
        }
        let referenz = |d: &Value| d["pay_ref"].as_str().unwrap().to_string();
        assert!(belege.iter().all(|d| referenz(d).starts_with("RF") == (iban == IBAN_CH)));
        let umsatz = |betrag: &str, r: &str| format!("<Ntry><Amt Ccy=\"CHF\">{betrag}</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts><Cd>BOOK</Cd></Sts><BookgDt><Dt>2026-11-20</Dt></BookgDt><NtryDtls><TxDtls><Amt Ccy=\"CHF\">{betrag}</Amt><CdtDbtInd>CRDT</CdtDbtInd><RltdPties><Dbtr><Pty><Nm>Treuhand Zahlstelle</Nm></Pty></Dbtr></RltdPties><RmtInf><Strd><CdtrRefInf><Ref>{r}</Ref></CdtrRefInf></Strd></RmtInf></TxDtls></NtryDtls></Ntry>");
        // Zwei gleich hohe Rechnungen: Nur die Referenz unterscheidet sie
        let xml = format!("<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:camt.053.001.08\"><BkToCstmrStmt><Stmt><Acct><Id><IBAN>{IBAN_CH}</IBAN></Id><Ccy>CHF</Ccy></Acct>{}{}{}</Stmt></BkToCstmrStmt></Document>",
            umsatz("108.10", &referenz(&belege[1])), umsatz("216.00", &referenz(&belege[2])), umsatz("108.10", if iban == QR_IBAN { QRR } else { SCOR }));
        t.call("tx.import", json!({ "bank_id": bank, "name": "auszug.xml", "b64": B64.encode(xml) }));
        let offen = |d: &Value| t.call("doc.get", json!({ "id": d["id"] }))["open"].as_i64().unwrap();
        assert_eq!((offen(&belege[0]), offen(&belege[1]), offen(&belege[2])), (10_810, 0, 21_620), "{iban}");
        assert_eq!(t.call("tx.open", json!({})).as_array().unwrap().len(), 2, "{iban}");
    }
}
