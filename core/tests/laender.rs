//! Von Hand gerechnete Beispiele für Deutschland, Österreich und die Schweiz.
//! Der Rechenweg steht jeweils über dem Test. Alle erwarteten Werte sind mit Papier und Taschenrechner entstanden, nicht mit der App.
//! Beträge stehen als Text in der Einheit der Firma, damit sie sich leicht nachrechnen lassen: „1200,00“ sind 1.200 Euro oder Franken.
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use bp_core::{
    api::App,
    extract::{Analysis, PageImage, Recognizer},
};
use serde_json::{json, Value};

/// Liest nichts. Die Belege in diesen Tests trägt der Test selbst ein.
struct Leer;
impl Recognizer for Leer {
    fn analyze(&self, _: &[u8], _: &str) -> Result<Analysis, String> {
        Ok(Analysis { pages: vec![PageImage { mime: "image/png".into(), width: 10, height: 14, bytes: vec![1] }], page_count: 1, method: "Test".into(), ..Default::default() })
    }
}

/// „1200,00“ in Cent oder Rappen
fn b(s: &str) -> i64 {
    let (minus, s) = (s.starts_with('-'), s.trim_start_matches('-'));
    let (ganz, rest) = s.split_once(',').unwrap_or_else(|| panic!("{s}: zwei Nachkommastellen"));
    assert_eq!(rest.len(), 2, "{s}");
    let v = ganz.parse::<i64>().unwrap() * 100 + rest.parse::<i64>().unwrap();
    if minus { -v } else { v }
}

struct Firma {
    app: App,
    co: i64,
    konten: Value,
}

impl Firma {
    fn neu(land: &str, extra: Value) -> Firma {
        let app = App::open(None, Box::new(Leer)).unwrap();
        let mut p = json!({ "name": "Rechenprobe", "land": land, "street": "Weg 1", "zip": "1010", "city": "Musterort" });
        extra.as_object().unwrap().iter().for_each(|(k, v)| p[k] = v.clone());
        let co = app.call("company.create", &p).unwrap()["id"].as_i64().unwrap();
        let mut f = Firma { app, co, konten: Value::Null };
        f.konten = f.call("accounts", json!({}));
        f.call("bank.save", json!({ "name": "Geschäftskonto", "opening": b("50000,00"), "opening_date": "2025-12-31" }));
        f
    }
    fn versuch(&self, m: &str, mut p: Value) -> Result<Value, String> {
        p["company"] = json!(self.co);
        self.app.call(m, &p)
    }
    fn call(&self, m: &str, p: Value) -> Value {
        self.versuch(m, p).unwrap_or_else(|e| panic!("{m}: {e}"))
    }

    fn kontakt(&self, name: &str, land: &str, uid: &str) {
        self.call("contact.save", json!({ "name": name, "is_customer": true, "country": land, "vat_id": uid }));
    }
    /// Beleg mit fertigen Zeilen buchen. `zeilen`: Konto, Steuerschlüssel, Betrag, der auf das Kunden- oder Lieferantenkonto läuft.
    fn beleg(&self, richtung: &str, partner: &str, nummer: &str, datum: &str, leistung: &str, zeilen: &[(&str, &str, &str)]) -> i64 {
        let d = self.call("doc.import", json!({ "name": format!("{nummer}.pdf"), "b64": B64.encode(format!("%PDF {nummer}")), "direction": richtung }))["id"].clone();
        let positionen: Vec<Value> = zeilen.iter().map(|(konto, code, betrag)| json!({ "account": konto, "tax": code, "gross": b(betrag), "text": "" })).collect();
        let summe: i64 = zeilen.iter().map(|z| b(z.2)).sum();
        self.call("doc.update", json!({ "id": d, "patch": { "partner": partner, "number": nummer, "doc_date": datum, "service_date": leistung, "gross": summe, "positions": positionen } }));
        self.call("doc.confirm", json!({ "id": d }));
        d.as_i64().unwrap()
    }
    fn umsatz(&self, datum: &str, betrag: &str, zweck: &str) -> Value {
        let bank = self.call("bank.list", json!({}))[0]["id"].clone();
        let csv = format!("Buchungstag;Betrag;Name;Verwendungszweck\n{datum};{betrag};Bank;{zweck}\n");
        self.call("tx.import", json!({ "bank_id": bank, "name": "a.csv", "b64": B64.encode(csv) }));
        self.call("tx.list", json!({})).as_array().unwrap().iter().find(|t| t["purpose"] == zweck).unwrap().clone()
    }
    /// Zahlung zu einem Beleg über die Bank. Der Beleg ist danach um Zahlung und Skonto kleiner.
    fn zahlung(&self, beleg: i64, datum: &str, betrag: &str, skonto: &str) {
        let t = self.umsatz(datum, betrag, &format!("Zahlung {beleg}"));
        if t["status"] == "offen" {
            self.call("tx.assign", json!({ "id": t["id"], "parts": [{ "document_id": beleg, "amount": b(betrag).abs() + b(skonto), "skonto": b(skonto) }] }));
        }
    }
    /// Bankumsatz ohne Beleg
    fn bank(&self, datum: &str, betrag: &str, konto: &str, code: &str, zweck: &str) {
        let t = self.umsatz(datum, betrag, zweck);
        assert_eq!(t["status"], "offen", "{zweck}");
        self.call("tx.book", json!({ "id": t["id"], "splits": [{ "account": konto, "tax": code, "gross": b(betrag).abs(), "text": "" }], "text": zweck }));
    }
    fn hand(&self, datum: &str, soll: &str, haben: &str, betrag: &str, code: &str, text: &str) -> i64 {
        self.call("entry.manual", json!({ "date": datum, "soll": soll, "haben": haben, "amount": b(betrag), "tax": code, "text": text }))["id"].as_i64().unwrap()
    }

    /// Buchungszeilen als „Konto S Betrag“ und „Konto H Betrag“, sortiert. Personenkonten heißen Kunde und Lieferant.
    fn zeilen(&self, buchung: i64) -> Vec<String> {
        let mut out: Vec<String> = self.call("entry.get", json!({ "id": buchung }))["lines"].as_array().unwrap().iter()
            .map(|l| {
                let no = l["account"].as_str().unwrap();
                let name = if no.len() < 5 { no } else if no < "7" { "Kunde" } else { "Lieferant" };
                let (soll, haben) = (l["debit"].as_i64().unwrap(), l["credit"].as_i64().unwrap());
                let v = soll.max(haben);
                format!("{name} {} {},{:02}", if soll > 0 { "S" } else { "H" }, v / 100, v % 100)
            })
            .collect();
        out.sort();
        out
    }
    fn beleg_zeilen(&self, beleg: i64) -> Vec<String> {
        self.zeilen(self.call("doc.get", json!({ "id": beleg }))["entry_id"].as_i64().unwrap())
    }
    fn bericht(&self, id: &str, von: &str, bis: &str) -> Value {
        self.call("report", json!({ "id": id, "from": von, "to": bis }))
    }
    /// Vergleicht alle Kennzahlen eines Berichts. Fehlt eine oder kommt eine dazu, fällt der Test durch.
    fn kennzahlen(&self, id: &str, von: &str, bis: &str, soll: &[(&str, &str)]) {
        let r = self.bericht(id, von, bis);
        let mut ist: Vec<(String, i64)> = r["meta"]["kz"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_i64().unwrap())).filter(|x| x.1 != 0).collect();
        let mut soll: Vec<(String, i64)> = soll.iter().map(|(k, v)| (k.to_string(), b(v))).filter(|x| x.1 != 0).collect();
        ist.sort();
        soll.sort();
        assert_eq!(ist, soll, "{id} {von} bis {bis}");
    }
    /// Soll minus Haben aller Umsatzsteuerkonten, ohne das Konto für die Zahlungen an das Amt
    fn steuerkonten(&self, bis: &str) -> i64 {
        self.konten.as_array().unwrap().iter().filter(|a| a["kind"] == "steuer" && !["ustva", "ustvj"].contains(&a["key"].as_str().unwrap()))
            .map(|a| self.call("report", json!({ "id": "konto", "account": a["no"], "from": "2026-01-01", "to": bis }))["meta"]["balance"].as_i64().unwrap())
            .sum()
    }
    fn ausgeglichen(&self) {
        assert_eq!(self.bericht("susa", "2026-01-01", "2026-12-31")["meta"]["balanced"], true);
    }
}

fn liste(x: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = x.iter().map(|s| s.to_string()).collect();
    v.sort();
    v
}

/// Zeile einer deutschen Voranmeldung: Grundlage laut Formular (ganze Euro) und Steuer
fn ustva(r: &Value, kz: &str) -> (String, i64) {
    let zeile = r["rows"].as_array().unwrap().iter().find(|z| z["cells"][1]["t"].as_str().is_some_and(|k| k.split(" / ").any(|k| k == kz))).unwrap_or_else(|| panic!("Kennzahl {kz} fehlt: {r:#}"));
    (zeile["cells"][2]["t"].as_str().unwrap_or("").trim_end_matches(" €").to_string(),zeile["cells"][3]["m"].as_i64().unwrap_or(0))
}

// ---------- Deutschland ----------

/// Deutschland, SKR03, Sollversteuerung, zwei Monate.
///
/// Oktober
///  1. Rechnung 19 %:          1.000,00 + 190,00 = 1.190,00
///  2. Barverkauf 7 %:         107,00 / 1,07 = 100,00 und 7,00
///  3. Leistung an EU-Firma:   800,00, steht nur in Kennzahl 21
///  4. Material 19 % bar:      238,00 / 1,19 = 200,00 und 38,00 Vorsteuer
///  5. Fachbuch 7 % bar:       53,50 / 1,07 = 50,00 und 3,50 Vorsteuer
///  6. § 13b EU 19 %:          100,00 x 19 % = 19,00 geschuldet und abgezogen
///  7. Erwerb aus der EU 19 %: 300,00 x 19 % = 57,00 geschuldet und abgezogen
///     Steuer:    190,00 + 7,00 + 19,00 + 57,00          = 273,00
///     Vorsteuer: 38,00 + 3,50 + 19,00 + 57,00           = 117,50
///     Zahllast:  273,00 - 117,50                        = 155,50
///
/// November
///  8. Lieferung in die EU:    1.500,00, Kennzahl 41, noch nicht bezahlt
///  9. Ausfuhr:                700,00, Kennzahl 43
/// 10. Rechnung 19 %:          595,00 / 1,19 = 500,00 und 95,00
/// 11. § 13b Drittland:        50,00 x 19 % = 9,50 geschuldet und abgezogen
/// 12. Versicherung:           80,00 ohne Steuer
/// 13. Zahlung zu 1 mit 2 % Skonto: 1.190,00 x 2 % = 23,80, davon 20,00 Erlös und 3,80 Steuer. Es kommen 1.166,20 an.
/// 14. Rückgabe von Material:  119,00 zurück, also -100,00 und -19,00 Vorsteuer
///     Kennzahl 81: 500,00 - 20,00 = 480,00 x 19 %       = 91,20
///     Steuer:    91,20 + 9,50                           = 100,70
///     Vorsteuer: -19,00 + 9,50                          = -9,50
///     Zahllast:  100,70 + 9,50                          = 110,20
///
/// Gewinn nach Zahlung (EÜR), beide Monate
///     Einnahmen netto: 980,00 + 100,00 + 800,00 + 700,00 + 500,00 = 3.080,00
///     dazu Umsatzsteuer: 186,20 + 7,00 + 95,00                    =   288,20
///     Ausgaben netto: 200 + 50 + 100 + 300 + 50 + 80 - 100        =   680,00
///     dazu Vorsteuer: 38,00 + 3,50 - 19,00                        =    22,50
///     Gewinn: 3.368,20 - 702,50                                   = 2.665,70
#[test]
fn deutschland_zwei_monate() {
    let f = Firma::neu("DE", json!({ "chart": "SKR03", "vat_method": "soll", "vat_period": "monat" }));
    f.kontakt("Donau Handel", "AT", "ATU10223006");
    f.call("cash.book", json!({ "kind": "einlage", "amount": b("1000,00"), "date": "2026-10-01", "text": "Startgeld" }));
    let r1 = f.beleg("ausgang", "Jürgen Weiß", "R1", "2026-10-05", "", &[("8400", "UST19", "1190,00")]);
    assert_eq!(f.beleg_zeilen(r1), liste(&["Kunde S 1190,00", "8400 H 1000,00", "1776 H 190,00"]));
    let b2 = f.hand("2026-10-06", "1000", "8300", "107,00", "UST7", "Barverkauf");
    assert_eq!(f.zeilen(b2), liste(&["1000 S 107,00", "8300 H 100,00", "1771 H 7,00"]));
    let r3 = f.beleg("ausgang", "Donau Handel", "R3", "2026-10-08", "", &[("8336", "EUDL", "800,00")]);
    f.zahlung(r3, "2026-10-20", "800,00", "0,00");
    f.hand("2026-10-10", "4980", "1000", "238,00", "VST19", "Material");
    f.hand("2026-10-12", "4940", "1000", "53,50", "VST7", "Fachbuch");
    let b6 = f.hand("2026-10-15", "4980", "1000", "100,00", "RCEU19", "Onlinedienst aus Irland");
    assert_eq!(f.zeilen(b6), liste(&["4980 S 100,00", "1000 H 100,00", "1577 S 19,00", "1787 H 19,00"]));
    f.hand("2026-10-20", "4980", "1000", "300,00", "IGE19", "Ware aus Österreich");

    f.beleg("ausgang", "Donau Handel", "R8", "2026-11-03", "", &[("8125", "IGL", "1500,00")]);
    f.hand("2026-11-04", "1000", "8120", "700,00", "EXPORT", "Ausfuhr");
    let r10 = f.beleg("ausgang", "Jürgen Weiß", "R10", "2026-11-06", "", &[("8400", "UST19", "595,00")]);
    f.zahlung(r10, "2026-11-10", "595,00", "0,00");
    f.hand("2026-11-10", "4980", "1000", "50,00", "RCDL19", "Onlinedienst aus den USA");
    f.bank("2026-11-12", "-80,00", "4360", "OHNE", "Haftpflicht");
    f.zahlung(r1, "2026-11-15", "1166,20", "23,80");
    f.hand("2026-11-20", "1000", "4980", "119,00", "VST19", "Rückgabe Material");

    let okt = f.bericht("ustva", "2026-10-01", "2026-10-31");
    for (kz, basis, steuer) in [("81", "1.000", "190,00"), ("86", "100", "7,00"), ("21", "800", "0,00"), ("46", "100", "19,00"), ("89", "300", "57,00")] {
        assert_eq!(ustva(&okt, kz), (basis.into(), b(steuer)), "Oktober {kz}");
    }
    assert_eq!([&okt["meta"]["output"], &okt["meta"]["input"], &okt["meta"]["due"]], [&json!(b("273,00")), &json!(b("117,50")), &json!(b("155,50"))]);
    let nov = f.bericht("ustva", "2026-11-01", "2026-11-30");
    for (kz, basis, steuer) in [("41", "1.500", "0,00"), ("43", "700", "0,00"), ("81", "480", "91,20"), ("84", "50", "9,50")] {
        assert_eq!(ustva(&nov, kz), (basis.into(), b(steuer)), "November {kz}");
    }
    assert_eq!([&nov["meta"]["output"], &nov["meta"]["input"], &nov["meta"]["due"]], [&json!(b("100,70")), &json!(b("-9,50")), &json!(b("110,20"))]);
    // Summenprobe: Die Steuerkonten schulden dem Finanzamt genau beide Zahllasten
    assert_eq!(-f.steuerkonten("2026-10-31"), b("155,50"));
    assert_eq!(-f.steuerkonten("2026-11-30"), b("155,50") + b("110,20"));
    assert_eq!(f.bericht("euer", "2026-10-01", "2026-11-30")["meta"]["profit"], b("2665,70"));
    f.ausgeglichen();
}

// ---------- Österreich ----------

/// Die Vorgänge des österreichischen Beispiels. Istbesteuerung und Sollbesteuerung rechnen mit denselben Belegen.
fn atelier_donau(methode: &str) -> Firma {
    let f = Firma::neu("AT", json!({ "legal_form": "Einzelunternehmen", "vat_method": methode, "vat_period": "quartal" }));
    f.kontakt("Berlin Medien", "DE", "DE136695976");
    f.kontakt("Milano Moda", "IT", "IT00743110157");
    f.call("cash.book", json!({ "kind": "einlage", "amount": b("1000,00"), "date": "2026-04-01", "text": "Startgeld" }));

    // Zweites Quartal
    let r1 = f.beleg("ausgang", "Gerda Kunde", "R1", "2026-04-10", "", &[("4000", "AUST20", "1200,00")]);
    assert_eq!(f.beleg_zeilen(r1), liste(&["Kunde S 1200,00", "4000 H 1000,00", "3500 H 200,00"]));
    f.zahlung(r1, "2026-05-05", "1200,00", "0,00");
    let b2 = f.hand("2026-04-15", "2700", "4010", "110,00", "AUST10", "Buchverkauf bar");
    assert_eq!(f.zeilen(b2), liste(&["2700 S 110,00", "4010 H 100,00", "3500 H 10,00"]));
    let r3 = f.beleg("ausgang", "Berlin Medien", "R3", "2026-04-20", "", &[("4111", "AEUDL", "800,00")]);
    f.zahlung(r3, "2026-05-30", "800,00", "0,00");
    let b4 = f.hand("2026-05-12", "7600", "2700", "120,00", "AVST20", "Büromaterial");
    assert_eq!(f.zeilen(b4), liste(&["7600 S 100,00", "2500 S 20,00", "2700 H 120,00"]));
    let e5 = f.beleg("eingang", "Cloud Dublin", "E5", "2026-05-20", "", &[("7480", "ARC20", "50,00")]);
    assert_eq!(f.beleg_zeilen(e5), liste(&["7480 S 50,00", "2502 S 10,00", "3502 H 10,00", "Lieferant H 50,00"]));
    f.zahlung(e5, "2026-06-02", "-50,00", "0,00");
    f.bank("2026-05-28", "-80,00", "7700", "OHNE", "Haftpflicht");
    let e7 = f.beleg("eingang", "Papier Passau", "E7", "2026-06-08", "", &[("5000", "AIGE20", "300,00")]);
    assert_eq!(f.beleg_zeilen(e7), liste(&["5000 S 300,00", "2501 S 60,00", "3501 H 60,00", "Lieferant H 300,00"]));
    f.zahlung(e7, "2026-06-20", "-300,00", "0,00");
    let e8 = f.beleg("eingang", "Gasthof Krone", "E8", "2026-06-10", "", &[("7660", "AVST20", "48,00"), ("7661", "AVST20", "48,00")]);
    assert_eq!(f.beleg_zeilen(e8), liste(&["7660 S 40,00", "2500 S 8,00", "7661 S 40,00", "2500 S 8,00", "Lieferant H 96,00"]));
    f.zahlung(e8, "2026-06-11", "-96,00", "0,00");
    f.hand("2026-06-15", "7323", "2700", "60,00", "OHNE", "Diesel für den PKW");
    let r10 = f.beleg("ausgang", "Gerda Kunde", "R10", "2026-06-20", "", &[("4000", "AUST20", "600,00")]);
    let e11 = f.beleg("eingang", "Telefonwerk", "E11", "2026-06-25", "", &[("7380", "AVST20", "48,00")]);

    // Drittes Quartal
    let b12 = f.hand("2026-07-03", "2700", "4005", "104,90", "AUST49", "Mehl und Milch bar");
    assert_eq!(f.zeilen(b12), liste(&["2700 S 104,90", "4005 H 100,00", "3500 H 4,90"]));
    f.zahlung(e11, "2026-07-10", "-48,00", "0,00");
    f.zahlung(r10, "2026-07-15", "600,00", "0,00");
    f.hand("2026-07-20", "2700", "4013", "56,50", "AUST13", "Schnittblumen bar");
    let r14 = f.beleg("ausgang", "Alpen AG", "R14", "2026-08-05", "", &[("4050", "AEXP", "700,00")]);
    f.zahlung(r14, "2026-08-25", "700,00", "0,00");
    f.bank("2026-08-12", "-45,00", "2510", "AEUST", "Einfuhrumsatzsteuer Zollamt");
    f.bank("2026-08-17", "-174,00", "3520", "OHNE", "Umsatzsteuer 2. Quartal");
    let e17 = f.beleg("eingang", "Maurer Huber", "E17", "2026-08-20", "", &[("5770", "ABZB20", "400,00")]);
    assert_eq!(f.beleg_zeilen(e17), liste(&["5770 S 400,00", "2504 S 80,00", "3504 H 80,00", "Lieferant H 400,00"]));
    f.zahlung(e17, "2026-08-28", "-400,00", "0,00");
    f.beleg("ausgang", "Milano Moda", "R18", "2026-09-02", "", &[("4100", "AIGL", "1500,00")]);
    f.hand("2026-09-10", "7630", "2700", "22,00", "AVST10", "Fachbuch");
    f
}

/// Österreich, Einzelunternehmen, Istbesteuerung, zwei Quartale.
///
/// Zweites Quartal
///  1. Rechnung 20 %: 1.000,00 + 200,00 = 1.200,00, bezahlt am 5.5.        Kennzahl 022: 1.000,00
///  2. Buch bar 10 %: 110,00 / 1,10 = 100,00 und 10,00                     Kennzahl 029: 100,00
///  3. Leistung an EU-Firma 800,00: nicht in der UVA, nur in der ZM        ZM: 800, Art S
///  4. Büromaterial 20 % bar: 120,00 / 1,20 = 100,00 und 20,00             Kennzahl 060: 20,00
///  5. Dienst aus Irland: 50,00 x 20 % = 10,00                             Kennzahlen 057 und 066: 10,00
///  6. Versicherung 80,00 ohne Steuer
///  7. Ware aus Deutschland: 300,00 x 20 % = 60,00                         Kennzahlen 070 und 072: 300,00, 065: 60,00
///  8. Bewirtung 96,00: 80,00 und 16,00, je zur Hälfte abziehbar           Kennzahl 060: 16,00
///  9. Diesel PKW 60,00: keine Vorsteuer
/// 10. Rechnung 20 %: 500,00 + 100,00 = 600,00, bezahlt erst am 15.7.      zählt erst im dritten Quartal
/// 11. Telefon 48,00: 40,00 und 8,00, bezahlt erst am 10.7.                zählt erst im dritten Quartal
///     000:       1.000,00 + 100,00                      = 1.100,00
///     Steuer:    200,00 + 10,00 + 10,00 + 60,00         =   280,00
///     Vorsteuer: 36,00 (060) + 60,00 + 10,00            =   106,00
///     095:       280,00 - 106,00                        =   174,00, fällig am 15.8.2026. Das ist Samstag und Feiertag, also Montag, 17.8.
///
/// Drittes Quartal
/// 12. Mehl bar 4,9 %: 104,90 / 1,049 = 100,00 und 4,90                    Kennzahl 124: 100,00
/// 13. Zahlung zu 11: 8,00 Vorsteuer                                       Kennzahl 060
/// 14. Zahlung zu 10: 500,00 und 100,00                                    Kennzahl 022
/// 15. Blumen 13 %: 56,50 / 1,13 = 50,00 und 6,50                          Kennzahl 006: 50,00
/// 16. Ausfuhr 700,00                                                      Kennzahl 011
/// 17. Einfuhrumsatzsteuer 45,00                                           Kennzahl 061
/// 18. Zahlung an das Finanzamt 174,00
/// 19. Bauleistung: 400,00 x 20 % = 80,00                                  Kennzahlen 048 und 082
/// 20. Lieferung nach Italien 1.500,00, noch nicht bezahlt                 Kennzahl 017, ZM: 1.500, Art L
/// 21. Fachbuch 10 %: 22,00 / 1,10 = 20,00 und 2,00                        Kennzahl 060
///     000:       100 + 500 + 50 + 700 + 1.500           = 2.850,00
///     Steuer:    4,90 + 100,00 + 6,50 + 80,00           =   191,40
///     Vorsteuer: 10,00 (060) + 45,00 + 80,00            =   135,00
///     095:       191,40 - 135,00                        =    56,40, fällig am 15.11.2026. Das ist Sonntag, also Montag, 16.11.
///
/// Einnahmen-Ausgaben-Rechnung über beide Quartale, brutto nach Zahlung
///     9040: 1.200 + 110 + 800 + 600 + 104,90 + 56,50 + 700 = 3.571,40 (Italien hat nicht bezahlt)
///     9100: 300,00   9110: 400,00   9170: 60,00   9190: 50,00   9200: 96,00
///     9230: 120 + 80 + 48 + 45 + 174 + 22                  =   489,00
///     Ausgaben                                             = 1.395,00
///     9280: nicht abziehbare Hälfte der Bewirtung, netto   =    40,00
///     Gewinn: 3.571,40 - 1.395,00 + 40,00                  = 2.216,40
///     Gegenprobe netto: 3.250,00 Einnahmen - 1.090,00 abziehbare Ausgaben = 2.160,00. Dazu 56,40 Umsatzsteuer, die erst im Folgequartal abfließt.
#[test]
fn oesterreich_zwei_quartale_istbesteuerung() {
    let f = atelier_donau("ist");
    f.kennzahlen("uva", "2026-04-01", "2026-06-30", &[("000", "1100,00"), ("022", "1000,00"), ("029", "100,00"), ("057", "10,00"), ("070", "300,00"), ("072", "300,00"), ("060", "36,00"), ("065", "60,00"), ("066", "10,00")]);
    let q2 = f.bericht("uva", "2026-04-01", "2026-06-30");
    assert_eq!([&q2["meta"]["output"], &q2["meta"]["input"], &q2["meta"]["due"], &q2["meta"]["deadline"]], [&json!(b("280,00")), &json!(b("106,00")), &json!(b("174,00")), &json!("2026-08-17")]);
    f.kennzahlen("uva", "2026-07-01", "2026-09-30", &[("000", "2850,00"), ("022", "500,00"), ("124", "100,00"), ("006", "50,00"), ("011", "700,00"), ("017", "1500,00"), ("048", "80,00"), ("060", "10,00"), ("061", "45,00"), ("082", "80,00")]);
    let q3 = f.bericht("uva", "2026-07-01", "2026-09-30");
    assert_eq!([&q3["meta"]["output"], &q3["meta"]["input"], &q3["meta"]["due"], &q3["meta"]["deadline"]], [&json!(b("191,40")), &json!(b("135,00")), &json!(b("56,40")), &json!("2026-11-16")]);

    // Summenprobe: Ende September ist alles bezahlt, was Steuer trägt. Die Steuerkonten schulden genau beide Quartale.
    assert_eq!(-f.steuerkonten("2026-09-30"), b("174,00") + b("56,40"));
    // Ende Juni stehen Rechnung 10 mit 100,00 und Telefon mit 8,00 schon in den Büchern, zählen aber noch nicht
    assert_eq!(-f.steuerkonten("2026-06-30"), b("174,00") + b("100,00") - b("8,00"));

    // Zusammenfassende Meldung
    for (von, bis, zeile, summe) in [("2026-04-01", "2026-06-30", ["DE", "136695976", "S"], "800,00"), ("2026-07-01", "2026-09-30", ["IT", "00743110157", "L"], "1500,00")] {
        let zm = f.bericht("zm", von, bis);
        let r: Vec<&Value> = zm["rows"].as_array().unwrap().iter().filter(|r| r["kind"] == "row").collect();
        assert_eq!((r.len(), &r[0]["cells"][4]["m"]), (1, &json!(b(summe))), "{zm:#}");
        assert_eq!([&r[0]["cells"][1]["t"], &r[0]["cells"][2]["t"], &r[0]["cells"][3]["t"]], [&json!(zeile[0]), &json!(zeile[1]), &json!(zeile[2])]);
    }

    f.kennzahlen("ear", "2026-04-01", "2026-09-30", &[("9040", "3571,40"), ("9100", "300,00"), ("9110", "400,00"), ("9170", "60,00"), ("9190", "50,00"), ("9200", "96,00"), ("9230", "489,00"), ("9280", "40,00")]);
    let ear = f.bericht("ear", "2026-04-01", "2026-09-30");
    assert_eq!([&ear["meta"]["income"], &ear["meta"]["expense"], &ear["meta"]["profit"]], [&json!(b("3571,40")), &json!(b("1395,00")), &json!(b("2216,40"))]);
    f.ausgeglichen();
}

/// Dieselben Belege mit Sollbesteuerung: Es zählt das Rechnungsdatum.
///     Zweites Quartal: 022 = 1.000,00 + 500,00, Vorsteuer 060 = 36,00 + 8,00
///       Steuer 280,00 + 100,00 = 380,00, Vorsteuer 106,00 + 8,00 = 114,00, 095 = 266,00
///     Drittes Quartal ohne 022, Vorsteuer 060 = 2,00
///       Steuer 4,90 + 6,50 + 80,00 = 91,40, Vorsteuer 2,00 + 45,00 + 80,00 = 127,00, 095 = -35,60 (Gutschrift)
///     Zusammen 266,00 - 35,60 = 230,40, genau wie bei Istbesteuerung mit 174,00 + 56,40.
#[test]
fn oesterreich_zwei_quartale_sollbesteuerung() {
    let f = atelier_donau("soll");
    f.kennzahlen("uva", "2026-04-01", "2026-06-30", &[("000", "1600,00"), ("022", "1500,00"), ("029", "100,00"), ("057", "10,00"), ("070", "300,00"), ("072", "300,00"), ("060", "44,00"), ("065", "60,00"), ("066", "10,00")]);
    f.kennzahlen("uva", "2026-07-01", "2026-09-30", &[("000", "2350,00"), ("124", "100,00"), ("006", "50,00"), ("011", "700,00"), ("017", "1500,00"), ("048", "80,00"), ("060", "2,00"), ("061", "45,00"), ("082", "80,00")]);
    let due = |von: &str, bis: &str| f.bericht("uva", von, bis)["meta"]["due"].as_i64().unwrap();
    assert_eq!((due("2026-04-01", "2026-06-30"), due("2026-07-01", "2026-09-30")), (b("266,00"), b("-35,60")));
    assert_eq!(-f.steuerkonten("2026-06-30"), b("266,00"));
    assert_eq!(-f.steuerkonten("2026-09-30"), b("266,00") - b("35,60"));
}

/// Kleinunternehmer in Österreich: Der Verkauf über 500,00 steht steuerfrei in 000 und 016. Für den Dienst aus Irland über 100,00
/// schuldet auch er 100,00 x 20 % = 20,00, ohne Abzug. Der Einkauf über 120,00 bleibt brutto im Aufwand.
///     095 = 20,00. Kosten: 120,00 und 100,00 + 20,00 geschuldete Steuer.
#[test]
fn oesterreich_kleinunternehmer() {
    let f = Firma::neu("AT", json!({ "small_business": true }));
    f.call("cash.book", json!({ "kind": "einlage", "amount": b("1000,00"), "date": "2026-07-01", "text": "Startgeld" }));
    f.hand("2026-07-05", "2700", "4062", "500,00", "OHNE", "Verkauf");
    f.hand("2026-07-06", "7600", "2700", "120,00", "OHNE", "Büromaterial");
    let e = f.hand("2026-07-07", "7480", "2700", "100,00", "ARC20X", "Onlinedienst aus Irland");
    assert_eq!(f.zeilen(e), liste(&["7480 S 100,00", "7480 S 20,00", "3502 H 20,00", "2700 H 100,00"]));
    f.kennzahlen("uva", "2026-07-01", "2026-09-30", &[("000", "500,00"), ("016", "500,00"), ("057", "20,00")]);
    let r = f.bericht("uva", "2026-07-01", "2026-09-30");
    assert_eq!((&r["meta"]["due"], &r["meta"]["needed"]), (&json!(b("20,00")), &json!(true)));
    assert!(f.versuch("entry.manual", json!({ "date": "2026-07-08", "soll": "7600", "haben": "2700", "amount": 1200, "tax": "AVST20", "text": "x" })).unwrap_err().contains("Kleinunternehmer"));
    // Die Steuer von 20,00 fließt erst mit der Zahlung an das Finanzamt ab
    assert_eq!(f.bericht("ear", "2026-07-01", "2026-09-30")["meta"]["profit"], b("280,00"));
}

// ---------- Schweiz ----------

/// Schweiz, effektive Methode, vereinbarte Entgelte, zwei Quartale.
///
/// Erstes Quartal
///  1. Beratung 8,1 %: 2’000.00 + 162.00 = 2’162.00                       Ziffer 303
///  2. Bücher bar 2,6 %: 102.60 / 1.026 = 100.00 und 2.60                 Ziffer 313
///  3. Übernachtung 3,8 %: 207.60 / 1.038 = 200.00 und 7.60               Ziffer 343
///  4. Ausfuhr 1’500.00                                                   Ziffer 220
///  5. Dienst für Kunden in Deutschland 800.00                            Ziffer 221
///  6. Kurs, ausgenommen 300.00                                           Ziffer 230
///  7. Handelsware 8,1 %: 540.50 / 1.081 = 500.00 und 40.50               Ziffer 400
///  8. Büromaterial 8,1 % bar: 108.10 / 1.081 = 100.00 und 8.10           Ziffer 405
///  9. Notebook 8,1 %: 1’621.50 / 1.081 = 1’500.00 und 121.50             Ziffer 405
/// 10. Onlinedienst aus den USA: 200.00 x 8,1 % = 16.20                   Ziffern 383 und 405
/// 11. Bankgebühr 12.00
/// 12. Zahlung zu 1 mit 2 % Skonto: 2’162.00 x 2 % = 43.24, davon 40.00 und 3.24. Es kommen 2’118.76 an.  Ziffer 235: 40.00
///     200: 2’000 + 100 + 200 + 1’500 + 800 + 300        = 4’900.00
///     289: 1’500 + 800 + 300 + 40                       = 2’640.00
///     299: 4’900 - 2’640                                = 2’260.00
///     303: 2’000 - 40 = 1’960.00 x 8,1 %                =   158.76
///     399: 158.76 + 2.60 + 7.60 + 16.20                 =   185.16
///     405: 8.10 + 121.50 + 16.20                        =   145.80
///     479: 40.50 + 145.80                               =   186.30
///     510: 186.30 - 185.16                              =     1.14 Guthaben. Frist: 31.3. plus 60 Tage = 30.5.2026, ein Samstag. In der Schweiz verschiebt sich nichts.
///
/// Zweites Quartal
/// 13. Beratung 8,1 %: 5’000.00 + 405.00 = 5’405.00
/// 14. Gutschrift: -500.00 - 40.50 = -540.50
/// 15. Beratung aus dem Dezember 2023, jetzt berechnet, 7,7 %: 1’000.00 + 77.00 = 1’077.00                Ziffer 302
/// 16. Einfuhrsteuer auf Ware laut Zoll 64.80                             Ziffer 400
/// 17. Essen mit Kunden 86.50: 86.50 x 8,1 / 108,1 = 6.4815, also 6.48 und 80.02                          Ziffer 405
/// 18. Löhne 1’000.00
/// 19. Kaffee bar 23.87: 23.87 x 2,6 / 102,6 = 0.6049, also 0.60 und 23.27. Bar gehen 23.85 über den Tisch, 0.02 sind Rundung.
/// 20. Die ESTV überweist 1.14
///     200 und 299: 5’000 - 500 + 1’000                  = 5’500.00
///     303: 4’500.00 x 8,1 %                             =   364.50
///     302: 1’000.00 x 7,7 %                             =    77.00
///     399: 364.50 + 77.00                               =   441.50
///     405: 6.48 + 0.60                                  =     7.08
///     479: 64.80 + 7.08                                 =    71.88
///     500: 441.50 - 71.88                               =   369.62, Frist 29.8.2026
///
/// Erfolgsrechnung erstes Halbjahr, nach Belegdatum und ohne MWST
///     Erlöse: 4’900 - 40 + 5’500                        = 10’360.00
///     Material -500.00, Personal -1’000.00
///     Übriger Aufwand: 100 + 200 + 80.02 + 23.27 - 0.02 =    403.27
///     Betriebliches Ergebnis                            =  8’456.73
///     Finanzaufwand -12.00, Gewinn                      =  8’444.73
#[test]
fn schweiz_zwei_quartale_effektiv() {
    let f = Firma::neu("CH", json!({ "legal_form": "Einzelunternehmen" }));
    f.call("cash.book", json!({ "kind": "einlage", "amount": b("1000,00"), "date": "2026-01-02", "text": "Startgeld" }));
    let r1 = f.beleg("ausgang", "Zürich Kunde", "R1", "2026-01-15", "", &[("3400", "CUST81", "2162,00")]);
    assert_eq!(f.beleg_zeilen(r1), liste(&["Kunde S 2162,00", "3400 H 2000,00", "2200 H 162,00"]));
    let b2 = f.hand("2026-01-20", "1000", "3200", "102,60", "CUST26", "Bücher bar");
    assert_eq!(f.zeilen(b2), liste(&["1000 S 102,60", "3200 H 100,00", "2200 H 2,60"]));
    let e7 = f.beleg("eingang", "Grosshandel Bern", "E7", "2026-01-25", "", &[("4200", "CVST81M", "540,50")]);
    assert_eq!(f.beleg_zeilen(e7), liste(&["4200 S 500,00", "1170 S 40,50", "Lieferant H 540,50"]));
    let r3 = f.beleg("ausgang", "Gast", "R3", "2026-02-05", "", &[("3400", "CUST38", "207,60")]);
    assert_eq!(f.beleg_zeilen(r3), liste(&["Kunde S 207,60", "3400 H 200,00", "2200 H 7,60"]));
    f.beleg("ausgang", "Ulm Kunde", "R4", "2026-02-10", "", &[("3200", "CEXP", "1500,00")]);
    f.beleg("ausgang", "Ulm Kunde", "R5", "2026-02-12", "", &[("3400", "CAUSL", "800,00")]);
    f.beleg("ausgang", "Volkshochschule", "R6", "2026-02-18", "", &[("3400", "CAUSG", "300,00")]);
    f.hand("2026-02-20", "6500", "1000", "108,10", "CVST81I", "Papeterie");
    let e9 = f.beleg("eingang", "Rechnerhaus", "E9", "2026-03-01", "", &[("1520", "CVST81I", "1621,50")]);
    assert_eq!(f.beleg_zeilen(e9), liste(&["1520 S 1500,00", "1171 S 121,50", "Lieferant H 1621,50"]));
    let e10 = f.beleg("eingang", "Cloud Seattle", "E10", "2026-03-05", "", &[("6570", "CBZ81I", "200,00")]);
    assert_eq!(f.beleg_zeilen(e10), liste(&["6570 S 200,00", "1171 S 16,20", "2203 H 16,20", "Lieferant H 200,00"]));
    f.bank("2026-03-10", "-12,00", "6900", "OHNE", "Gebühr der Bank");
    f.zahlung(r1, "2026-03-15", "2118,76", "43,24");

    f.beleg("ausgang", "Zürich Kunde", "R13", "2026-04-10", "", &[("3400", "CUST81", "5405,00")]);
    f.beleg("ausgang", "Zürich Kunde", "G14", "2026-04-22", "", &[("3400", "CUST81", "-540,50")]);
    let r15 = f.beleg("ausgang", "Zürich Kunde", "R15", "2026-04-30", "2023-12-20", &[("3400", "CUST77", "1077,00")]);
    assert_eq!(f.beleg_zeilen(r15), liste(&["Kunde S 1077,00", "3400 H 1000,00", "2200 H 77,00"]));
    f.bank("2026-05-02", "-64,80", "1170", "CEINM", "Zoll Einfuhr");
    let e17 = f.beleg("eingang", "Gasthaus Krone", "E17", "2026-05-06", "", &[("6600", "CVST81I", "86,50")]);
    assert_eq!(f.beleg_zeilen(e17), liste(&["6600 S 80,02", "1171 S 6,48", "Lieferant H 86,50"]));
    f.bank("2026-05-10", "-1000,00", "5000", "OHNE", "Lohn Mai");
    let b19 = f.hand("2026-06-15", "6500", "1000", "23,87", "CVST26I", "Kaffee");
    assert_eq!(f.zeilen(b19), liste(&["6500 S 23,27", "1171 S 0,60", "1000 H 23,85", "6700 H 0,02"]));
    f.bank("2026-06-20", "1,14", "2201", "OHNE", "Guthaben 1. Quartal");

    f.kennzahlen("mwst", "2026-01-01", "2026-03-31", &[
        ("200", "4900,00"), ("220", "1500,00"), ("221", "800,00"), ("230", "300,00"), ("235", "40,00"), ("289", "2640,00"), ("299", "2260,00"), ("303", "1960,00"), ("313", "100,00"), ("343", "200,00"), ("383", "200,00"),
        ("399", "185,16"), ("400", "40,50"), ("405", "145,80"), ("479", "186,30"), ("510", "1,14"),
    ]);
    f.kennzahlen("mwst", "2026-04-01", "2026-06-30", &[("200", "5500,00"), ("299", "5500,00"), ("303", "4500,00"), ("302", "1000,00"), ("399", "441,50"), ("400", "64,80"), ("405", "7,08"), ("479", "71,88"), ("500", "369,62")]);
    let frist = |von: &str, bis: &str| f.bericht("mwst", von, bis)["meta"]["deadline"].clone();
    assert_eq!((frist("2026-01-01", "2026-03-31"), frist("2026-04-01", "2026-06-30")), (json!("2026-05-30"), json!("2026-08-29")));

    // Summenprobe
    assert_eq!(-f.steuerkonten("2026-03-31"), b("-1,14"));
    assert_eq!(-f.steuerkonten("2026-06-30"), b("-1,14") + b("369,62"));

    let er = f.bericht("erfolg", "2026-01-01", "2026-06-30");
    let zeile = |label: &str| er["rows"].as_array().unwrap().iter().find(|r| r["cells"][0]["t"].as_str().unwrap().starts_with(label)).unwrap_or_else(|| panic!("{label}: {er:#}"))["cells"][1]["m"].as_i64().unwrap();
    for (label, soll) in [("Nettoerlöse", "10360,00"), ("Materialaufwand", "-500,00"), ("Personalaufwand", "-1000,00"), ("Übriger betrieblicher", "-403,27"), ("Betriebliches Ergebnis", "8456,73"), ("Finanzaufwand", "-12,00"), ("Gewinn", "8444,73")] {
        assert_eq!(zeile(label), b(soll), "{label}");
    }
    // Aktiven und Passiven gleichen sich aus
    assert_eq!(f.bericht("vermoegen", "2026-01-01", "2026-06-30")["meta"]["balanced"], true);
    f.ausgeglichen();
}

/// Schweiz, Saldosteuersatz, ein Halbjahr. Erlöse stehen inklusive MWST in den Büchern.
///     Beratung: 200’000.00 + 8,1 % = 216’200.00, bewilligt sind 6,2 %: 216’200.00 x 6,2 % = 13’404.40 (Beispiel aus reference/laender/schweiz.md)
///     Handel:    10’000.00 + 2,6 % =  10’260.00, bewilligt sind 2,1 %:  10’260.00 x 2,1 % =    215.46
///     Bezugsteuer: 1’000.00 x 8,1 % = 81.00, ohne Abzug
///     Büromaterial 108.10 bleibt ganz im Aufwand, Vorsteuer gibt es nicht
///     323: 216’200 + 10’260 = 226’460.00, ebenso 200 und 299
///     399 und 500: 13’404.40 + 215.46 + 81.00 = 13’700.86. Frist: 30.6. plus 60 Tage = 29.8.2026
#[test]
fn schweiz_saldosteuersatz() {
    let f = Firma::neu("CH", json!({ "vat_mode": "saldo" }));
    f.call("company.update", json!({ "saldo": { "saetze": ["6,2", "2.1"], "konten": { "3400": "6.2", "3200": "2.1" } } }));
    f.beleg("ausgang", "Kunde", "R1", "2026-02-01", "", &[("3400", "CSALDO", "216200,00")]);
    f.beleg("ausgang", "Kunde", "R2", "2026-03-01", "", &[("3200", "CSALDO", "10260,00")]);
    f.beleg("eingang", "Cloud Seattle", "E3", "2026-04-01", "", &[("6570", "CBZ81X", "1000,00")]);
    let e4 = f.beleg("eingang", "Papeterie", "E4", "2026-05-01", "", &[("6500", "OHNE", "108,10")]);
    assert_eq!(f.beleg_zeilen(e4), liste(&["6500 S 108,10", "Lieferant H 108,10"]));
    f.kennzahlen("mwst", "2026-01-01", "2026-06-30", &[("200", "226460,00"), ("299", "226460,00"), ("323", "226460,00"), ("383", "1000,00"), ("399", "13700,86"), ("500", "13700,86")]);
    assert_eq!(f.bericht("mwst", "2026-01-01", "2026-06-30")["meta"]["deadline"], "2026-08-29");
    assert!(f.versuch("entry.manual", json!({ "date": "2026-05-02", "soll": "6500", "haben": "1000", "amount": 1080, "tax": "CVST81I", "text": "x" })).unwrap_err().contains("Saldosteuersatz"));
}

/// Vereinnahmte Entgelte: Dieselbe Rechnung vom März zählt erst mit der Zahlung im April.
///     1’081.00 = 1’000.00 + 81.00. Erstes Quartal 0.00, zweites Quartal 81.00.
#[test]
fn schweiz_vereinnahmte_entgelte() {
    let f = Firma::neu("CH", json!({ "vat_method": "ist" }));
    let r = f.beleg("ausgang", "Kunde", "R1", "2026-03-20", "", &[("3400", "CUST81", "1081,00")]);
    f.zahlung(r, "2026-04-05", "1081,00", "0,00");
    f.kennzahlen("mwst", "2026-01-01", "2026-03-31", &[]);
    f.kennzahlen("mwst", "2026-04-01", "2026-06-30", &[("200", "1000,00"), ("299", "1000,00"), ("303", "1000,00"), ("399", "81,00"), ("500", "81,00")]);
}

/// Vorsteuer bei Istbesteuerung, § 12 Abs. 1 Z 1 lit. a UStG: Eine Einkaufsrechnung vom 20.6. über 240,00, zur Hälfte am 28.6. und zur Hälfte am 3.7. bezahlt.
///     240,00 / 1,20 = 200,00 und 40,00 Vorsteuer. Je Hälfte 120,00: 100,00 und 20,00.
///     Zweites Quartal: 060 = 20,00, also 20,00 Gutschrift. Drittes Quartal: 060 = 20,00, ebenso.
///     Bei Sollbesteuerung zählen alle 40,00 im zweiten Quartal.
#[test]
fn oesterreich_vorsteuer_erst_mit_der_zahlung() {
    for (methode, q2, q3) in [("ist", "20,00", "20,00"), ("soll", "40,00", "0,00")] {
        let f = Firma::neu("AT", json!({ "vat_method": methode, "vat_period": "quartal" }));
        let e = f.beleg("eingang", "Papier Wien", "E1", "2026-06-20", "", &[("7600", "AVST20", "240,00")]);
        f.zahlung(e, "2026-06-28", "-120,00", "0,00");
        f.zahlung(e, "2026-07-03", "-120,00", "0,00");
        f.kennzahlen("uva", "2026-04-01", "2026-06-30", &[("060", q2)]);
        f.kennzahlen("uva", "2026-07-01", "2026-09-30", &[("060", q3)]);
        let r = f.bericht("uva", "2026-04-01", "2026-06-30");
        assert_eq!(r["meta"]["due"], -b(q2));
        let text = r["notes"].to_string();
        assert!(!text.contains("Annahme"), "{text}");
        assert_eq!(text.contains("2.000.000 €"), methode == "ist", "{text}");
    }
}

/// Zeitpunkt von Vorsteuer, Einfuhrsteuer und Bezugsteuer, MWSTG Art. 40 und 48.
///  1. Büromaterial, Rechnung 20.3., bezahlt 5.4.:   108.10 / 1.081 = 100.00 und 8.10     Ziffer 405
///  2. Zollbeleg 25.3., bezahlt 10.4.:               64.80, ganz Vorsteuer                 Ziffer 400
///  3. Dienst aus den USA, Rechnung 28.3., bezahlt 12.4.: 200.00 x 8,1 % = 16.20           Ziffern 383 und 405
///
/// Vereinbarte Entgelte, alles im ersten Quartal:
///     399 = 16.20, 405 = 8.10 + 16.20 = 24.30, 400 = 64.80, 479 = 89.10, 510 = 89.10 - 16.20 = 72.90
/// Vereinnahmte Entgelte:
///     Erstes Quartal nur die Einfuhrsteuer: 400 = 64.80, 479 und 510 = 64.80
///     Zweites Quartal: 399 = 16.20, 405 und 479 = 24.30, 510 = 24.30 - 16.20 = 8.10
///     Zusammen 64.80 + 8.10 = 72.90, genau wie oben.
#[test]
fn schweiz_vorsteuer_einfuhr_und_bezugsteuer_zur_richtigen_zeit() {
    for methode in ["soll", "ist"] {
        let f = Firma::neu("CH", json!({ "vat_method": methode }));
        let e1 = f.beleg("eingang", "Papeterie", "E1", "2026-03-20", "", &[("6500", "CVST81I", "108,10")]);
        let e2 = f.beleg("eingang", "Zoll", "E2", "2026-03-25", "", &[("1170", "CEINM", "64,80")]);
        let e3 = f.beleg("eingang", "Cloud Seattle", "E3", "2026-03-28", "", &[("6570", "CBZ81I", "200,00")]);
        f.zahlung(e1, "2026-04-05", "-108,10", "0,00");
        f.zahlung(e2, "2026-04-10", "-64,80", "0,00");
        f.zahlung(e3, "2026-04-12", "-200,00", "0,00");
        let (q1, q2): (&[(&str, &str)], &[(&str, &str)]) = if methode == "soll" {
            (&[("383", "200,00"), ("399", "16,20"), ("400", "64,80"), ("405", "24,30"), ("479", "89,10"), ("510", "72,90")], &[])
        } else {
            (&[("400", "64,80"), ("479", "64,80"), ("510", "64,80")], &[("383", "200,00"), ("399", "16,20"), ("405", "24,30"), ("479", "24,30"), ("510", "8,10")])
        };
        f.kennzahlen("mwst", "2026-01-01", "2026-03-31", q1);
        f.kennzahlen("mwst", "2026-04-01", "2026-06-30", q2);
        // Summenprobe: Alles ist bezahlt, die Steuerkonten zeigen das Guthaben beider Quartale
        assert_eq!(f.steuerkonten("2026-06-30"), b("72,90"));
    }
}

/// Ohne Steuerpflicht entsteht die Bezugsteuer mit der Zahlung (Art. 48 MWSTG), auch wenn die Firma sonst nach Rechnungsdatum geführt wird.
///     Dienst aus den USA, Rechnung 28.3., bezahlt 12.4.: 200.00 x 8,1 % = 16.20. Erstes Quartal nichts, zweites Quartal 383, 399 und 500.
///     Eine Firma mit Saldosteuersatz ist steuerpflichtig: Bei vereinbarten Entgelten zählt dieselbe Rechnung schon im ersten Quartal.
#[test]
fn schweiz_bezugsteuer_ohne_steuerpflicht_mit_der_zahlung() {
    let faellig: &[(&str, &str)] = &[("383", "200,00"), ("399", "16,20"), ("500", "16,20")];
    for (status, q1, q2) in [("keine", &[][..], faellig), ("saldo", faellig, &[][..])] {
        let f = Firma::neu("CH", json!({ "vat_mode": status, "vat_method": "soll" }));
        let e = f.beleg("eingang", "Cloud Seattle", "E1", "2026-03-28", "", &[("6570", "CBZ81X", "200,00")]);
        f.zahlung(e, "2026-04-12", "-200,00", "0,00");
        f.kennzahlen("mwst", "2026-01-01", "2026-03-31", q1);
        f.kennzahlen("mwst", "2026-04-01", "2026-06-30", q2);
        assert_eq!(f.bericht("mwst", "2026-04-01", "2026-06-30")["notes"].to_string().contains("Art. 48 MWSTG"), status == "keine");
    }
}

/// Nicht steuerpflichtig: keine MWST in Verkauf und Einkauf, keine Abrechnung.
#[test]
fn schweiz_nicht_steuerpflichtig() {
    let f = Firma::neu("CH", json!({ "vat_mode": "keine" }));
    f.beleg("ausgang", "Kunde", "R1", "2026-02-01", "", &[("3400", "OHNE", "500,00")]);
    let e = f.beleg("eingang", "Papeterie", "E1", "2026-02-02", "", &[("6500", "OHNE", "108,10")]);
    assert_eq!(f.beleg_zeilen(e), liste(&["6500 S 108,10", "Lieferant H 108,10"]));
    let r = f.bericht("mwst", "2026-01-01", "2026-03-31");
    assert_eq!((&r["meta"]["needed"], &r["meta"]["due"]), (&json!(false), &json!(0)));
    assert_eq!(f.bericht("erfolg", "2026-01-01", "2026-03-31")["meta"]["profit"], b("391,90"));
    for code in ["CUST81", "CVST81I"] {
        assert!(f.versuch("entry.manual", json!({ "date": "2026-05-02", "soll": if code == "CUST81" { "1000" } else { "6500" }, "haben": if code == "CUST81" { "3400" } else { "1000" }, "amount": 1080, "tax": code, "text": "x" })).is_err(), "{code}");
    }
}
