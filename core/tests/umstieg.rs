//! Umstieg von anderen Programmen: Kontakte, offene Posten, Buchungen und Anfangsbestände, dazu Rücknahme, Sicherung und alte Datenbanken.
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use bp_core::{
    api::App,
    datev, db,
    extract::{Analysis, PageImage, Recognizer},
};
use serde_json::{json, Value};
use std::{io::Write, path::PathBuf};

struct Leer;
impl Recognizer for Leer {
    fn analyze(&self, _: &[u8], _: &str) -> Result<Analysis, String> {
        Ok(Analysis { pages: vec![PageImage { mime: "image/png".into(), width: 10, height: 14, bytes: vec![1] }], page_count: 1, lines: vec![], method: "Test".into(), ..Default::default() })
    }
}

struct T {
    app: App,
    co: i64,
}

const JAHR: (&str, &str) = ("2026-01-01", "2026-12-31");

impl T {
    fn neu(extra: Value) -> T {
        Self::mit(App::open(None, Box::new(Leer)).unwrap(), extra)
    }
    fn mit(app: App, extra: Value) -> T {
        let mut p = json!({ "name": "Umzugswerk", "chart": "SKR03", "vat_method": "ist" });
        for (k, v) in extra.as_object().unwrap() {
            p[k] = v.clone();
        }
        let co = app.call("company.create", &p).unwrap()["id"].as_i64().unwrap();
        T { app, co }
    }
    fn versuch(&self, m: &str, mut p: Value) -> Result<Value, String> {
        p["company"] = json!(self.co);
        self.app.call(m, &p)
    }
    fn call(&self, m: &str, p: Value) -> Value {
        self.versuch(m, p).unwrap_or_else(|e| panic!("{m}: {e}"))
    }
    fn vorschau(&self, kind: &str, data: &[u8], extra: Value) -> Value {
        self.call("umstieg.preview", angaben(kind, data, extra))
    }
    fn nimm(&self, kind: &str, data: &[u8], extra: Value) -> Value {
        // Vorschau und Übernahme müssen dasselbe sagen
        let v = self.vorschau(kind, data, extra.clone());
        let r = self.versuch("umstieg.import", angaben(kind, data, extra)).unwrap_or_else(|e| panic!("{e}\n{:#}", v["issues"]));
        for k in ["count", "errors", "duplicates", "debit", "credit", "issues"] {
            assert_eq!(v[k], r[k], "{k}");
        }
        r
    }
    fn report(&self, id: &str, (from, to): (&str, &str)) -> Value {
        self.call("report", json!({ "id": id, "from": from, "to": to }))
    }
    fn saldo(&self, account: &str) -> i64 {
        self.call("report", json!({ "id": "konto", "account": account, "from": JAHR.0, "to": JAHR.1 }))["meta"]["balance"].as_i64().unwrap()
    }
    fn kontakte(&self) -> Vec<Value> {
        self.call("contact.list", json!({})).as_array().unwrap().clone()
    }
    fn kontakt(&self, name: &str) -> Value {
        self.kontakte().into_iter().find(|k| k["name"] == name).unwrap_or_else(|| panic!("{name} fehlt"))
    }
    fn journal(&self) -> Vec<Value> {
        self.call("journal", json!({ "from": "2000-01-01", "to": "2099-12-31" })).as_array().unwrap().clone()
    }
    /// Alles, was eine Rücknahme wiederherstellen muss
    fn stand(&self) -> Value {
        json!({
            "kontakte": self.kontakte(), "journal": self.journal(), "belege": self.call("doc.list", json!({})), "bank": self.call("bank.list", json!({})),
            "umsaetze": self.call("tx.list", json!({})), "konten": self.call("accounts", json!({})), "susa": self.report("susa", JAHR), "euer": self.report("euer", JAHR), "op": self.report("op", JAHR),
        })
    }
}

fn angaben(kind: &str, data: &[u8], extra: Value) -> Value {
    let mut p = json!({ "kind": kind, "name": "umzug.csv", "b64": B64.encode(data) });
    for (k, v) in extra.as_object().unwrap() {
        p[k] = v.clone();
    }
    p
}

fn meldungen(v: &Value, level: &str) -> Vec<(i64, String)> {
    v["issues"].as_array().unwrap().iter().filter(|i| i["level"] == level).map(|i| (i["line"].as_i64().unwrap(), i["text"].as_str().unwrap().to_string())).collect()
}

/// Kleine Excel-Datei: Texte über die gemeinsame Liste, Zahlen und Datumswerte wie aus Excel
fn xlsx(rows: &[Vec<Value>]) -> Vec<u8> {
    mappe(rows, false)
}

/// Mit Deckblatt steht die Tabelle erst auf dem zweiten Blatt
fn mappe(rows: &[Vec<Value>], deckblatt: bool) -> Vec<u8> {
    let mut shared = vec![];
    let mut data = String::new();
    for (r, row) in rows.iter().enumerate() {
        data += &format!("<row r=\"{}\">", r + 1);
        for (c, v) in row.iter().enumerate() {
            let at = format!("{}{}", (b'A' + c as u8) as char, r + 1);
            match v {
                Value::String(s) if s.starts_with("datum:") => data += &format!("<c r=\"{at}\" s=\"1\"><v>{}</v></c>", &s[6..]),
                Value::String(s) => {
                    data += &format!("<c r=\"{at}\" t=\"s\"><v>{}</v></c>", shared.len());
                    shared.push(s.replace('&', "&amp;").replace('<', "&lt;"));
                }
                Value::Null => {}
                n => data += &format!("<c r=\"{at}\"><v>{n}</v></c>"),
            }
        }
        data += "</row>";
    }
    let ns = "xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"";
    let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let files = [
        ("[Content_Types].xml", "<?xml version=\"1.0\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/><Override PartName=\"/xl/worksheets/sheet2.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/><Override PartName=\"/xl/sharedStrings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml\"/></Types>".to_string()),
        ("_rels/.rels", format!("<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{rel}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")),
        ("xl/workbook.xml", format!("<?xml version=\"1.0\"?><workbook {ns} xmlns:r=\"{rel}\"><sheets>{}<sheet name=\"Übersicht\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>", if deckblatt { "<sheet name=\"Deckblatt\" sheetId=\"2\" r:id=\"rId4\"/>" } else { "" })),
        ("xl/_rels/workbook.xml.rels", format!("<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{rel}/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"{rel}/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId3\" Type=\"{rel}/sharedStrings\" Target=\"sharedStrings.xml\"/><Relationship Id=\"rId4\" Type=\"{rel}/worksheet\" Target=\"worksheets/sheet2.xml\"/></Relationships>")),
        ("xl/styles.xml", format!("<?xml version=\"1.0\"?><styleSheet {ns}><fonts count=\"1\"><font/></fonts><fills count=\"1\"><fill/></fills><borders count=\"1\"><border/></borders><cellStyleXfs count=\"1\"><xf/></cellStyleXfs><cellXfs count=\"2\"><xf numFmtId=\"0\"/><xf numFmtId=\"14\" applyNumberFormat=\"1\"/></cellXfs></styleSheet>")),
        ("xl/sharedStrings.xml", format!("<?xml version=\"1.0\"?><sst {ns}>{}</sst>", shared.iter().map(|s| format!("<si><t>{s}</t></si>")).collect::<String>())),
        ("xl/worksheets/sheet1.xml", format!("<?xml version=\"1.0\"?><worksheet {ns}><sheetData>{data}</sheetData></worksheet>")),
        ("xl/worksheets/sheet2.xml", format!("<?xml version=\"1.0\"?><worksheet {ns}><sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>Export für</t></is></c><c r=\"B1\" t=\"inlineStr\"><is><t>Umzugswerk</t></is></c></row></sheetData></worksheet>")),
    ];
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (name, text) in files {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

/// DATEV-Buchungsstapel, wie ihn ein anderes Programm schreibt. Felder je Zeile: Umsatz, S/H, Konto, Gegenkonto, BU, TTMM, Belegfeld, Text
fn stapel(rows: &[[&str; 8]]) -> String {
    let mut out = "\"EXTF\";700;21;\"Buchungsstapel\";13;20261001120000000;;\"XX\";\"\";\"\";1001;1;20260101;4;20260101;20261231;\"Alt\";\"\";1;0;0;\"EUR\";;\"\";;;\"03\";;;\"\";\"\"\r\n".to_string();
    out += &datev::columns().join(";");
    for r in rows {
        let mut f = vec![String::new(); 125];
        for (i, v) in [0, 1, 6, 7, 8, 9, 10, 13].into_iter().zip(r) {
            f[i] = if [1, 8, 10, 13].contains(&i) { format!("\"{v}\"") } else { v.to_string() };
        }
        f[2] = "\"EUR\"".into();
        out += &format!("\r\n{}", f.join(";"));
    }
    out + "\r\n"
}

fn ordner(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

const KONTAKTE: &str = "Export vom 01.10.2026\n\nFirma;Vorname;Nachname;Kontakttyp;Konto;Straße;PLZ;Ort;Land;USt-IdNr.;IBAN;E-Mail;Zahlungsziel\nMüller & Söhne GmbH;;;Kunde;10007;Königsweg 5;01067;Dresden;Deutschland;DE111111111;DE89 3704 0044 0532 0130 00;buero@mueller.example;30 Tage\n;Jörg;Äpfelbach;Lieferant;70003;Größe 1;1010;Wien;Österreich;;DE00 0000;;\n;;;Kunde;;;;;;;;;\nMÜLLER & SÖHNE GmbH;;;Kunde;;;;;;;;;\nHafenkontor;;;;;;;;;;;;\nK-Werk;;;Lieferant;K-1001;;;;;;;;\n";

#[test]
fn kontakte_mit_umlauten_fehlern_und_doppelten() {
    let t = T::neu(json!({}));
    let alt: Vec<u8> = datev::encode(KONTAKTE);
    // Dieselbe Datei in Windows-1252 und UTF-8 ergibt dasselbe
    let (a, b) = (t.vorschau("kontakte", &alt, json!({})), t.vorschau("kontakte", KONTAKTE.as_bytes(), json!({})));
    assert_eq!((&a["count"], &a["issues"], &a["sample"]), (&b["count"], &b["issues"], &b["sample"]));
    assert_eq!((a["count"].as_i64(), a["errors"].as_i64(), a["duplicates"].as_i64()), (Some(3), Some(2), Some(1)), "{:#}", a["issues"]);
    assert_eq!(meldungen(&a, "fehler").iter().map(|m| m.0).collect::<Vec<_>>(), [6, 8], "Zeilennummern wie in der Datei");
    assert_eq!(meldungen(&a, "doppelt")[0].0, 7);
    assert!(t.kontakte().is_empty(), "die Vorschau ändert nichts");
    let e = t.versuch("umstieg.import", angaben("kontakte", &alt, json!({}))).unwrap_err();
    assert!(e.contains("Fehler"), "{e}");
    t.nimm("kontakte", &alt, json!({ "skip": true }));
    let k = t.kontakt("Müller & Söhne GmbH");
    assert_eq!((k["zip"].as_str(), k["city"].as_str(), k["debtor_no"].as_str(), k["iban"].as_str(), k["payment_days"].as_i64(), k["is_customer"].as_i64()), (Some("01067"), Some("Dresden"), Some("10007"), Some("DE89370400440532013000"), Some(30), Some(1)));
    let k = t.kontakt("Jörg Äpfelbach");
    assert_eq!((k["country"].as_str(), k["iban"].as_str(), k["creditor_no"].as_str(), k["is_supplier"].as_i64()), (Some("AT"), Some(""), Some("70003"), Some(1)));
    // Dieselbe Datei noch einmal
    let e = t.versuch("umstieg.import", angaben("kontakte", &alt, json!({ "skip": true }))).unwrap_err();
    assert!(e.contains("schon übernommen"), "{e}");
    // Mit anderer Art für alle Zeilen ohne Angabe geht auch Hafenkontor
    let v = t.vorschau("kontakte", &alt, json!({ "direction": "ausgang" }));
    assert_eq!(v["errors"], 1);
}

#[test]
fn vorhandene_kontakte_werden_nur_ergaenzt_und_nach_ruecknahme_wie_vorher() {
    let t = T::neu(json!({}));
    t.call("contact.save", json!({ "name": "Müller & Söhne GmbH", "is_supplier": true, "city": "Leipzig" }));
    let vorher = t.stand();
    let r = t.nimm("kontakte", KONTAKTE.as_bytes(), json!({ "skip": true }));
    let k = t.kontakt("Müller & Söhne GmbH");
    assert_eq!((k["city"].as_str(), k["zip"].as_str(), k["is_supplier"].as_i64(), k["is_customer"].as_i64()), (Some("Leipzig"), Some("01067"), Some(1), Some(1)), "die eigene Angabe gewinnt");
    t.call("umstieg.undo", json!({ "id": r["id"] }));
    assert_eq!(t.stand(), vorher);
    assert!(t.versuch("umstieg.undo", json!({ "id": r["id"] })).unwrap_err().contains("schon"));
    t.nimm("kontakte", KONTAKTE.as_bytes(), json!({ "skip": true }));
}

#[test]
fn excel_mit_vorspann_datum_und_umlauten() {
    let t = T::neu(json!({}));
    // 46037 ist der 15.01.2026, 46067 der 14.02.2026
    let datei = xlsx(&[
        vec![json!("Offene Posten Schön & Söhne")],
        vec![],
        vec![json!("Kunde"), json!("Rechnungsnr."), json!("Rechnungsdatum"), json!("Fällig am"), json!("Offener Betrag"), json!("USt-Satz")],
        vec![json!("Bäckerei Größenwahn"), json!("RE-1"), json!("datum:46037"), json!("datum:46067"), json!(1190.5), json!(0.19)],
        vec![json!("Bäckerei Größenwahn"), json!("RE-2"), json!("20.01.2026"), Value::Null, json!(107), json!("7 %")],
        vec![json!("Bäckerei Größenwahn"), json!("RE-3"), json!("20.13.2026"), Value::Null, json!(50), json!(19)],
        vec![json!("Bäckerei Größenwahn"), json!("RE-4"), json!("20.01.2026"), Value::Null, json!("viel"), json!(19)],
        vec![json!("Bäckerei Größenwahn"), json!("re-1"), json!("21.01.2026"), Value::Null, json!(10), json!(19)],
        vec![json!("Bäckerei Größenwahn"), json!("RE-5"), json!("20.01.2026"), Value::Null, json!(50), json!(16)],
    ]);
    let v = t.vorschau("posten", &datei, json!({ "direction": "ausgang" }));
    assert_eq!((v["format"].as_str(), v["sheet"].as_str()), (Some("Excel"), Some("Übersicht")));
    assert_eq!((v["count"].as_i64(), v["errors"].as_i64(), v["duplicates"].as_i64(), v["debit"].as_i64()), (Some(2), Some(3), Some(1), Some(129750)), "{:#}", v["issues"]);
    assert_eq!(meldungen(&v, "fehler").iter().map(|m| m.0).collect::<Vec<_>>(), [6, 7, 9]);
    t.nimm("posten", &datei, json!({ "direction": "ausgang", "skip": true }));
    let op = t.report("op", JAHR);
    assert_eq!((op["meta"]["ausgang"]["sum"].as_i64(), op["meta"]["ausgang"]["count"].as_i64()), (Some(129750), Some(2)));
    assert!(op["rows"].to_string().contains("14.02.2026") && op["rows"].to_string().contains("Größenwahn"));
    // Kaputte und fremde Dateien nennen einen Grund und ändern nichts
    for (bad, want) in [(&datei[..datei.len() / 2], "Excel"), (b"\xD0\xCF\x11\xE0xls", "Kennwort"), (b"%PDF-1.7", "PDF"), (b"", "leer"), (b"nur;zwei\n", "Ordne noch zu")] {
        let e = t.versuch("umstieg.import", angaben("posten", bad, json!({}))).unwrap_err();
        assert!(e.contains(want), "{e}");
    }
}

const POSTEN: &str = "Art;Kontakt;Rechnungsnummer;Datum;Fällig;Offen;Steuersatz\nKunde;Alpha AG;R-100;15.11.2025;29.11.2025;1.190,00;19 %\nLieferant;Beta KG;B-7;01.12.2025;;238,00;19 %\nKunde;Alpha AG;G-1;02.12.2025;;-119,00;19 %\n";

/// „Kontakttyp“ ist die Art und nie der Name, auch wenn die Spalte „Nachname“ fehlt
#[test]
fn genaue_ueberschriften_gehen_vor() {
    let t = T::neu(json!({}));
    let v = t.vorschau("kontakte", "Kontakttyp;Firma;Ort\nKunde;Öko GmbH;Köln\nKunde;;Bonn\n".as_bytes(), json!({}));
    assert_eq!((&v["mapping"]["role"], &v["mapping"]["company"], &v["mapping"]["name"]), (&json!(0), &json!(1), &Value::Null));
    assert_eq!((v["count"].as_i64(), v["errors"].as_i64()), (Some(1), Some(1)), "{:#}", v["issues"]);
}

#[test]
fn offene_posten_zaehlen_mit_der_zahlung_und_lassen_sich_ganz_zuruecknehmen() {
    let t = T::neu(json!({}));
    t.call("bank.save", json!({ "name": "Konto", "opening": 100000, "opening_date": "2026-01-01" }));
    let vorher = t.stand();
    let r = t.nimm("posten", POSTEN.as_bytes(), json!({ "expense": "4930" }));
    assert_eq!((r["count"].as_i64(), r["debit"].as_i64(), r["credit"].as_i64()), (Some(3), Some(119000), Some(35700)));
    assert_eq!(t.report("euer", JAHR)["meta"]["profit"], 0, "noch ist nichts geflossen");
    // Die Zahlung im neuen Jahr findet den alten Posten von selbst
    let bank = t.call("bank.list", json!({}))[0]["id"].clone();
    let csv = "Buchungstag;Name;IBAN;Verwendungszweck;Betrag\n05.01.2026;Alpha AG;;R-100;1190,00\n06.01.2026;Beta KG;;B-7;-238,00\n";
    let m = t.call("tx.import", json!({ "bank_id": bank, "name": "a.csv", "b64": B64.encode(csv) }));
    assert_eq!(m["matched"], 2);
    let e = t.report("euer", JAHR);
    assert_eq!((e["meta"]["income"].as_i64(), e["meta"]["expense"].as_i64()), (Some(119000), Some(23800)), "{:#}", e["rows"]);
    // Ist-Versteuerung: Die Steuer entsteht mit dem Geldeingang im Januar
    assert_eq!(t.report("ustva", ("2026-01-01", "2026-01-31"))["meta"]["output"], 19000);
    assert_eq!(t.report("susa", JAHR)["meta"]["balanced"], true);
    // Rückgängig: Die beiden Bankbewegungen bleiben und sind wieder offen
    let liste = t.call("umstieg.list", json!({}));
    assert_eq!((liste[0]["payments"].as_i64(), liste[0]["stuck"].as_str()), (Some(2), Some("")));
    let u = t.call("umstieg.undo", json!({ "id": r["id"] }));
    assert_eq!((u["released"].as_i64(), u["kept"].as_array().unwrap().len()), (Some(2), 0));
    let mut nachher = t.stand();
    let offen = nachher["umsaetze"].as_array().unwrap().iter().filter(|x| x["status"] == "offen").count();
    assert_eq!(offen, 2);
    nachher["umsaetze"] = vorher["umsaetze"].clone();
    nachher["bank"] = vorher["bank"].clone();
    assert_eq!(nachher, vorher);
}

#[test]
fn schon_gezaehlte_posten_laufen_gegen_den_vortrag() {
    let t = T::neu(json!({ "vat_method": "soll" }));
    t.nimm("posten", POSTEN.as_bytes(), json!({ "count": "vortrag" }));
    assert_eq!(t.report("ustva", ("2025-11-01", "2025-11-30"))["meta"]["output"], 0);
    let op = t.report("op", JAHR);
    assert_eq!((op["meta"]["ausgang"]["sum"].as_i64(), op["meta"]["eingang"]["sum"].as_i64()), (Some(107100), Some(23800)));
    assert_eq!(t.saldo("9000"), -(107100 - 23800));
    // Einen einzelnen Posten stornieren geht, ihn in den Eingang zurücklegen nicht
    let d = t.call("doc.list", json!({ "q": "B-7" }))[0]["id"].clone();
    assert!(t.versuch("doc.unbook", json!({ "id": d })).unwrap_err().contains("anderen Programm"));
    let e = t.journal().into_iter().find(|e| e["reference"] == "B-7").unwrap();
    t.call("entry.storno", json!({ "id": e["id"], "date": "2026-01-10" }));
    assert_eq!(t.report("op", JAHR)["meta"]["eingang"]["sum"], 0);
    assert_eq!(t.call("doc.get", json!({ "id": d }))["status"], "storniert");
    let kanzlei = t.call("datev.preview", json!({ "from": "2026-01-01", "to": "2026-12-31" }));
    assert_eq!((kanzlei["count"].as_i64(), kanzlei["checked"].as_bool()), (Some(0), Some(true)), "Vorträge und ihr Storno gehören nicht in den Export");
    let id = t.call("umstieg.list", json!({}))[0]["id"].clone();
    t.call("umstieg.undo", json!({ "id": id }));
    assert!(t.journal().is_empty() && t.kontakte().is_empty());
}

const SUSA: &str = "Summen- und Saldenliste\nKonto;Bezeichnung;Saldo\n0420;Büroeinrichtung;5.000,00 S\n1200;Sparkasse Köln;12.345,67 S\n1000;Kasse;150,00 S\n1400;Forderungen;1.190,00 S\n1600;Verbindlichkeiten;238,00 H\n1790;Umsatzsteuer Vorjahr;500,00 H\n0800;Gezeichnetes Kapital;17.947,67 H\n10001;Alpha AG;1.190,00 S\nSumme;;0,00\n";

#[test]
fn anfangsbestaende_nur_wenn_soll_gleich_haben() {
    let t = T::neu(json!({}));
    let o = json!({ "date": "2025-12-31" });
    // Ein Konto fehlt: Die Summenprobe hält den Import auf, auch mit „Fehler auslassen“
    let schief = SUSA.replace("1000;Kasse;150,00 S\n", "");
    let v = t.vorschau("anfangsbestaende", schief.as_bytes(), o.clone());
    assert!(meldungen(&v, "fehler")[0].1.contains("150,00"), "{:#}", v["issues"]);
    let mut p = angaben("anfangsbestaende", schief.as_bytes(), o.clone());
    p["skip"] = json!(true);
    assert!(t.versuch("umstieg.import", p).is_err());
    let doppelt = SUSA.replace("Summe;;0,00\n", "1000;Kasse;1,00 S\n");
    assert!(meldungen(&t.vorschau("anfangsbestaende", doppelt.as_bytes(), o.clone()), "fehler").iter().any(|m| m.1.contains("schon in Zeile 5")));
    let vorher = t.stand();
    let r = t.nimm("anfangsbestaende", SUSA.as_bytes(), o);
    assert_eq!((r["count"].as_i64(), r["debit"].as_i64(), r["credit"].as_i64()), (Some(5), Some(1868567), Some(1868567)), "{:#}", r["issues"]);
    // Kapital 0800 kennt der mitgelieferte Kontenrahmen nicht, es entsteht mit Vorschlag
    assert_eq!((r["accounts"][0]["no"].as_str(), r["accounts"][0]["name"].as_str()), (Some("0800"), Some("Gezeichnetes Kapital")));
    assert_eq!(meldungen(&r, "hinweis").iter().filter(|m| m.1.contains("offene Posten")).count(), 2);
    let bank = &t.call("bank.list", json!({}))[0];
    assert_eq!((bank["balance"].as_i64(), bank["opening_date"].as_str()), (Some(1234567), Some("2025-12-31")));
    assert_eq!((t.saldo("1200"), t.saldo("1000"), t.saldo("9000")), (1234567, 15000, 95200), "auf dem Vortrag bleiben genau die offenen Posten");
    assert_eq!(t.report("euer", JAHR)["meta"]["profit"], 0, "ein Vortrag ist keine Einnahme");
    assert_eq!(t.report("euer", ("2025-01-01", "2025-12-31"))["meta"]["profit"], 0);
    // Mit den passenden offenen Posten geht der Vortrag auf null
    let op = "Kontakt;Art;Nummer;Datum;Betrag\nAlpha AG;Kunde;R-1;15.11.2025;1190,00\nBeta KG;Lieferant;B-7;01.12.2025;238,00\n";
    let r2 = t.nimm("posten", op.as_bytes(), json!({ "count": "vortrag" }));
    assert_eq!((t.saldo("9000"), t.saldo("1400"), t.saldo("1600")), (0, 119000, -23800));
    // Dieselbe Liste in anderer Datei: nichts doppelt
    let neu = format!("{SUSA}\n");
    let e = t.versuch("umstieg.import", angaben("anfangsbestaende", neu.as_bytes(), json!({ "date": "2025-12-31" }))).unwrap_err();
    assert!(e.contains("schon da"), "{e}");
    for id in [&r2["id"], &r["id"]] {
        t.call("umstieg.undo", json!({ "id": id }));
    }
    assert_eq!(t.stand(), vorher);
    // Salden zum 1. Januar sind der Stand vom 31. Dezember
    let v = t.vorschau("anfangsbestaende", SUSA.as_bytes(), json!({ "date": "2026-01-01" }));
    assert!(meldungen(&v, "hinweis")[0].1.contains("31.12.2025"));
    assert!(t.versuch("umstieg.preview", angaben("anfangsbestaende", SUSA.as_bytes(), json!({}))).is_err());
}

const BUCHUNGEN: [[&str; 8]; 10] = [
    ["1190,00", "S", "10001", "8400", "", "1503", "R-1", "Beratung März"],
    ["238,00", "S", "10001", "8400", "", "1503", "R-1", "Reisekosten"],
    ["119,00", "H", "70001", "4930", "9", "2003", "B-1", "Bürobedarf Köln"],
    ["1428,00", "S", "1200", "10001", "", "0204", "R-1", "Zahlung"],
    ["116,62", "H", "1200", "70001", "", "0304", "B-1", "Überweisung"],
    ["2,38", "S", "70001", "3736", "", "0304", "B-1", "Skonto"],
    ["500,00", "H", "1200", "1360", "", "0504", "", "Abhebung"],
    ["500,00", "S", "1000", "1360", "", "0504", "", "Einlage Kasse"],
    ["11,90", "S", "4910", "1000", "9", "0604", "K-1", "Päckchen"],
    ["59,50", "S", "4909", "1200", "9", "0704", "F-1", "Aushilfe Grüße"],
];

#[test]
fn datev_stapel_mit_belegen_zahlungen_und_skonto() {
    let t = T::neu(json!({}));
    let datei = datev::encode(&stapel(&BUCHUNGEN));
    let vorher = t.stand();
    let r = t.nimm("kontakte", &datei, json!({}));
    assert_eq!((r["kind"].as_str(), r["format"].as_str(), r["count"].as_i64(), r["errors"].as_i64()), (Some("buchungen"), Some("DATEV"), Some(10), Some(0)), "ein Stapel wird immer als Buchungen erkannt: {:#}", r["issues"]);
    assert_eq!((r["debit"].as_i64(), r["credit"].as_i64()), (Some(416540), Some(416540)));
    // Zwei Zeilen mit derselben Nummer sind ein Beleg, Zahlung und Skonto gleichen aus
    let belege = t.call("doc.list", json!({}));
    assert_eq!(belege.as_array().unwrap().iter().map(|d| (d["number"].as_str().unwrap(), d["gross"].as_i64().unwrap(), d["open"].as_i64().unwrap())).collect::<Vec<_>>(), [("B-1", 11900, 0), ("R-1", 142800, 0)]);
    assert_eq!(t.report("susa", JAHR)["meta"]["balanced"], true);
    assert_eq!((t.saldo("1200"), t.saldo("1000"), t.saldo("10001"), t.saldo("70001"), t.saldo("1360")), (142800 - 11662 - 50000 - 5950, 50000 - 1190, 0, 0, 0));
    assert_eq!(t.call("bank.list", json!({}))[0]["balance"], 75188, "Kontostand gleich Bankkonto in den Büchern");
    let e = t.report("euer", JAHR);
    assert_eq!((e["meta"]["income"].as_i64(), e["meta"]["expense"].as_i64()), (Some(142800), Some(11662 + 1190 + 5950)), "{:#}", e["rows"]);
    assert!(t.kontakt("Kunde 10001")["is_customer"] == 1);
    // Der Export aus der übernommenen Buchhaltung ergibt wieder dieselben Buchungen
    let x = t.call("datev.preview", json!({ "from": JAHR.0, "to": JAHR.1 }));
    assert_eq!((x["count"].as_i64(), x["sum"].as_i64(), x["checked"].as_bool()), (Some(10), Some(416540), Some(true)), "{:#}", x["warnings"]);
    // Ein späterer Kontoauszug mit denselben Tagen legt nichts doppelt an
    let bank = t.call("bank.list", json!({}))[0]["id"].clone();
    let csv = "Buchungstag;Name;IBAN;Verwendungszweck;Betrag\n02.04.2026;Kunde;;Rechnung R-1 danke;1428,00\n08.04.2026;Neu;;Neu;10,00\n";
    let m = t.call("tx.import", json!({ "bank_id": bank, "name": "a.csv", "b64": B64.encode(csv) }));
    assert_eq!((m["added"].as_i64(), m["duplicates"].as_i64()), (Some(1), Some(1)));
    let u = t.call("umstieg.undo", json!({ "id": r["id"] }));
    assert_eq!(u["kept"], json!(["Bankkonto Bank"]), "das Bankkonto trägt inzwischen einen eigenen Umsatz");
    assert_eq!((t.journal().len(), t.kontakte().len(), t.call("doc.list", json!({})).as_array().unwrap().len()), (0, 0, 0));
    assert_eq!((t.stand()["konten"].clone(), t.stand()["susa"].clone()), (vorher["konten"].clone(), vorher["susa"].clone()));
}

#[test]
fn datev_stapel_mit_fehlern_und_doppelten_zeilen() {
    let t = T::neu(json!({}));
    let mut rows = BUCHUNGEN.to_vec();
    rows.extend([
        ["10,00", "S", "4930", "1200", "77", "0101", "X", "Unbekannter Schlüssel"],
        ["10,00", "S", "1400", "8400", "", "0101", "X", "Sammelkonto"],
        ["zehn", "S", "4930", "1200", "9", "0101", "X", "Kein Betrag"],
        ["10,00", "S", "4930", "1200", "9", "3102", "X", "31. Februar"],
        ["10,00", "S", "8400", "8300", "", "0101", "X", "Zwei feste Steuern"],
        ["10,00", "S", "ABC", "1200", "", "0101", "X", "Kein Konto"],
        ["10,00", "S", "4920", "1200", "9", "0102", "T", "Telefon"],
        ["10,00", "S", "4920", "1200", "9", "0102", "T", "Telefon"],
    ]);
    let v = t.vorschau("buchungen", stapel(&rows).as_bytes(), json!({}));
    assert_eq!((v["count"].as_i64(), v["errors"].as_i64()), (Some(12), Some(6)), "{:#}", v["issues"]);
    assert_eq!(meldungen(&v, "fehler").iter().map(|m| m.0).collect::<Vec<_>>(), [13, 14, 15, 16, 17, 18]);
    assert!(meldungen(&v, "hinweis").iter().any(|m| m.1.contains("Zeilen 19 und 20 sind gleich")));
    t.nimm("buchungen", stapel(&rows[..5]).as_bytes(), json!({}));
    // Der längere Stapel enthält die ersten fünf Zeilen noch einmal
    let r = t.nimm("buchungen", stapel(&BUCHUNGEN).as_bytes(), json!({}));
    assert_eq!((r["count"].as_i64(), r["duplicates"].as_i64()), (Some(5), Some(5)), "{:#}", r["issues"]);
    assert_eq!((t.saldo("70001"), t.saldo("1200"), t.report("op", JAHR)["meta"]["eingang"]["sum"].as_i64()), (0, 75188, Some(0)));
    // Falscher Kontenrahmen, falsche Art
    let e = t.versuch("umstieg.preview", angaben("buchungen", stapel(&BUCHUNGEN).replacen(";\"03\";", ";\"04\";", 1).as_bytes(), json!({}))).unwrap_err();
    assert!(e.contains("SKR04"), "{e}");
    let e = t.versuch("umstieg.preview", angaben("buchungen", stapel(&[]).replacen(";21;\"Buchungsstapel\"", ";46;\"Zahlungsbedingungen\"", 1).as_bytes(), json!({}))).unwrap_err();
    assert!(e.contains("kein Buchungsstapel"), "{e}");
}

#[test]
fn buchungen_mit_betraegen_im_soll_und_haben() {
    let t = T::neu(json!({}));
    let csv = "Buchungsnr;Datum;Konto;Soll;Haben;Buchungstext;Belegnr\n1;01.03.2026;10005;119,00;;Verkauf Öl;A-1\n1;01.03.2026;8400;;100,00;Verkauf Öl;A-1\n1;01.03.2026;1776;;19,00;Verkauf Öl;A-1\n2;02.03.2026;4930;50,00;;Papier;P\n2;02.03.2026;1576;9,50;;Papier;P\n2;02.03.2026;1000;;59,50;Papier;P\n3;03.03.2026;4930;50,00;;Schief;S\n3;03.03.2026;1000;;49,00;Schief;S\n4;04.03.2026;8400;;100,00;Ohne Steuer;O\n4;04.03.2026;1000;100,00;;Ohne Steuer;O\n5;05.03.2026;XY;1,00;;Kaputt;K\n5;05.03.2026;1000;;1,00;Kaputt;K\n";
    let v = t.vorschau("buchungen", csv.as_bytes(), json!({}));
    let fehler = meldungen(&v, "fehler");
    assert_eq!((v["count"].as_i64(), fehler.len()), (Some(2), 4), "{:#}", v["issues"]);
    assert!(fehler.iter().any(|m| m.0 == 8 && m.1.contains("1,00")) && fehler.iter().any(|m| m.0 == 10 && m.1.contains("Steuerzeile")));
    t.nimm("buchungen", csv.as_bytes(), json!({ "skip": true }));
    assert_eq!((t.saldo("8400"), t.saldo("1776"), t.saldo("10005"), t.saldo("4930"), t.saldo("1576"), t.saldo("1000")), (-10000, -1900, 11900, 5000, 950, -5950));
    let ust = t.report("ustva", ("2026-03-01", "2026-03-31"));
    assert_eq!(ust["meta"]["input"], 950, "die Vorsteuer kommt in der Voranmeldung an");
    // Zwei Kontospalten und Steuersatz in Prozent, Spalten von Hand zugeordnet
    let csv = "Tag,A,B,Wert,Satz,Notiz\n2026-04-01,4920,1000,\"23,80\",19 %,Telefon\n2026-04-02,1000,8300,\"10,70\",7,Buch\n";
    let e = t.versuch("umstieg.import", angaben("buchungen", csv.as_bytes(), json!({}))).unwrap_err();
    assert!(e.contains("Ordne noch zu"), "{e}");
    let m = json!({ "mapping": { "date": 0, "soll": 1, "haben": 2, "amount": 3, "tax": 4, "text": 5, "account": null } });
    t.nimm("buchungen", csv.as_bytes(), m);
    assert_eq!((t.saldo("4920"), t.saldo("8300")), (2000, -1000));
}

#[test]
fn festgeschriebenes_und_zahlungsdateien_halten_die_ruecknahme_auf() {
    let t = T::neu(json!({}));
    let r = t.nimm("buchungen", stapel(&BUCHUNGEN[..3]).as_bytes(), json!({}));
    t.call("lock", json!({ "until": "2026-03-31" }));
    let e = t.versuch("umstieg.undo", json!({ "id": r["id"] })).unwrap_err();
    assert!(e.contains("festgeschrieben"), "{e}");
    assert_eq!(t.call("umstieg.list", json!({}))[0]["stuck"], "Ein Teil davon ist festgeschrieben.");
    // In den festen Zeitraum kommt auch nichts mehr hinein
    let v = t.vorschau("buchungen", stapel(&BUCHUNGEN[..3]).replace("R-1", "R-9").replace("B-1", "B-9").as_bytes(), json!({}));
    assert_eq!((v["count"].as_i64(), v["errors"].as_i64()), (Some(0), Some(3)));

    let t = T::neu(json!({ "iban": "DE89370400440532013000" }));
    t.call("bank.save", json!({ "name": "Konto", "iban": "DE89370400440532013000" }));
    t.call("contact.save", json!({ "name": "Beta KG", "is_supplier": true, "iban": "DE02120300000000202051" }));
    let r = t.nimm("posten", POSTEN.as_bytes(), json!({}));
    let d = t.call("sepa.list", json!({}))["items"][0]["id"].clone();
    t.call("sepa.create", json!({ "bank_id": t.call("bank.list", json!({}))[0]["id"], "date": db::today(), "ids": [d] }));
    let e = t.versuch("umstieg.undo", json!({ "id": r["id"] })).unwrap_err();
    assert!(e.contains("Zahlungsdatei"), "{e}");
    let lauf = t.call("sepa.list", json!({}))["runs"][0]["id"].clone();
    t.call("sepa.discard", json!({ "id": lauf }));
    t.call("umstieg.undo", json!({ "id": r["id"] }));
    assert!(t.journal().is_empty());
}

#[test]
fn neue_konten_folgen_der_auswahl() {
    let t = T::neu(json!({}));
    let datei = stapel(&[["119,00", "S", "1000", "8405", "", "0101", "V", "Verkauf"], ["119,00", "S", "4909", "1000", "9", "0201", "F", "Fremd"]]);
    let v = t.vorschau("buchungen", datei.as_bytes(), json!({}));
    let konten = v["accounts"].as_array().unwrap();
    assert_eq!(konten.iter().map(|k| (k["no"].as_str().unwrap(), k["like"].as_str().unwrap(), k["auto"].as_bool().unwrap())).collect::<Vec<_>>(), [("4909", "4900", false), ("8405", "8400", true)]);
    let wahl = json!({ "accounts": { "4909": { "name": "Fremdleistungen Büro", "like": "3100", "auto": false }, "8405": { "name": "Erlöse Laden", "like": "8400", "auto": true } } });
    t.nimm("buchungen", datei.as_bytes(), wahl);
    assert_eq!((t.saldo("8405"), t.saldo("1776"), t.saldo("4909")), (-10000, -1900, 10000));
    assert!(t.report("bwa", JAHR)["rows"][1]["cells"].to_string().contains("10000"), "4909 steht wie 3100 bei den Fremdleistungen");
    // Jede Zeile zählt je Konto einmal, auch wenn sie beim Buchen mehrfach nachschlägt
    assert_eq!(konten.iter().map(|k| k["count"].as_i64().unwrap()).collect::<Vec<_>>(), [1, 1]);
    // Ohne brauchbares Vorbild bleibt die Zeile liegen
    let v = T::neu(json!({})).vorschau("buchungen", datei.as_bytes(), json!({ "accounts": { "4909": { "name": "", "like": "9999" } } }));
    assert_eq!((v["errors"].as_i64(), v["accounts"].as_array().unwrap().len()), (Some(1), 2));
}

#[test]
fn vor_dem_import_entsteht_eine_brauchbare_sicherung() {
    let dir = ordner("umstieg");
    let path = dir.join("buch.sqlite");
    let t = T::mit(App::open(Some(&path), Box::new(Leer)).unwrap(), json!({}));
    let kopien = || std::fs::read_dir(&dir).unwrap().filter_map(|f| f.ok()).map(|f| f.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("Stand-vor-Import-")).collect::<Vec<_>>();
    // Vorschau und abgelehnter Import lassen keine Kopie zurück
    t.vorschau("posten", POSTEN.as_bytes(), json!({}));
    assert!(t.versuch("umstieg.import", angaben("kontakte", KONTAKTE.as_bytes(), json!({}))).is_err());
    assert!(kopien().is_empty());
    let r = t.nimm("posten", POSTEN.as_bytes(), json!({}));
    assert_eq!((kopien().len(), t.journal().len()), (1, 3));
    let kopie = PathBuf::from(r["backup"].as_str().unwrap());
    assert_eq!(kopie, dir.join(&kopien()[0]));
    t.app.restore(&kopie).unwrap();
    assert!(t.journal().is_empty() && t.kontakte().is_empty(), "die Sicherung stammt von vor dem Import");
    drop(t);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn lange_dateien_laufen_zuegig_durch() {
    let t = T::neu(json!({}));
    let mut csv = "Datum;Konto;Gegenkonto;Betrag;S/H;BU-Schlüssel;Belegnummer;Buchungstext\n".to_string();
    for i in 0..1500 {
        let (d, m) = (i % 28 + 1, i % 9 + 1);
        csv += &format!("{d:02}.{m:02}.2026;{};8400;{},19;S;;R-{i};Verkauf\n{d:02}.{:02}.2026;1200;{};{},19;S;;R-{i};Eingang\n", 10001 + i % 40, i + 100, m + 1, 10001 + i % 40, i + 100);
    }
    let start = std::time::Instant::now();
    let r = t.nimm("buchungen", csv.as_bytes(), json!({}));
    assert_eq!((r["count"].as_i64(), r["errors"].as_i64()), (Some(3000), Some(0)));
    assert_eq!(t.report("op", JAHR)["meta"]["ausgang"]["count"], 0, "jede Zahlung fand ihre Rechnung");
    t.call("umstieg.undo", json!({ "id": r["id"] }));
    assert!(t.journal().is_empty());
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}

/// Ohne Angabe erkennt der Import an den Überschriften, was in der Datei steckt
#[test]
fn erkennt_selbst_was_in_der_datei_steckt() {
    let t = T::neu(json!({}));
    for (kind, csv) in [
        ("kontakte", "Firma;Kontakttyp;Konto;Straße;PLZ;Ort;Saldo\nÖko GmbH;Kunde;10007;Weg 1;50667;Köln;0,00\n"),
        ("kontakte", "Vorname,Nachname,E-Mail\nJürgen,Größe,j@example.org\n"),
        ("kontakte", "Name;IBAN;Zahlungsziel\nÖko GmbH;DE02120300000000202051;14\n"),
        ("posten", POSTEN),
        ("posten", "Kundenname;Rechnungsnr.;Rechnungsdatum;Fälligkeit;Bruttobetrag;Ort\nÖko GmbH;R-1;01.12.2025;15.12.2025;119,00;Köln\n"),
        ("anfangsbestaende", SUSA),
        ("anfangsbestaende", "Kontonummer;Kontobezeichnung;Saldo Soll;Saldo Haben\n1200;Bank;100,00;\n0800;Kapital;;100,00\n"),
        ("buchungen", "Datum;Konto;Gegenkonto;Betrag;Buchungstext\n01.11.2026;4910;1000;59,50;Porto\n"),
        ("buchungen", "Belegdatum;Sollkonto;Habenkonto;Betrag;Beleg-Nr.\n01.11.2026;4910;1000;59,50;7\n"),
        ("buchungen", "Datum;Konto;Soll;Haben;Text\n01.11.2026;4910;59,50;;Porto\n"),
        ("buchungen", &stapel(&[["119,00", "S", "10001", "8400", "", "0111", "R-1", "Öl"]])),
    ] {
        let v = t.versuch("umstieg.preview", angaben("", csv.as_bytes(), json!({ "date": "2025-12-31" }))).unwrap_or_else(|e| panic!("{e}: {csv}"));
        assert_eq!(v["kind"], kind, "{csv}");
        assert_eq!(t.call("umstieg.recognize", angaben("", csv.as_bytes(), json!({})))["files"][0]["kind"], kind);
    }
    // Beide Angaben zusammen zählen nur, wenn die Art auch stimmt
    assert!(t.versuch("umstieg.preview", angaben("rezepte", b"a;b\n1;2\n", json!({}))).is_err());
    // Unklares und Kontoauszüge: lieber fragen als raten
    let e = |csv: &str| t.versuch("umstieg.preview", angaben("", csv.as_bytes(), json!({}))).unwrap_err();
    assert!(e("Buchungstag;Name;IBAN;Verwendungszweck;Betrag;Saldo\n05.01.2026;Alpha AG;;R-100;1190,00;5,00\n").contains("Kontoauszug"));
    assert!(e("Artikel;Lagerplatz;Menge\nSchraube;A1;5\n").contains("erkenne nicht"));
}

/// Vorne liegt ein Deckblatt: Der Import nimmt das Blatt, das er versteht, und liest danach auch von dort
#[test]
fn deckblatt_in_excel_stoert_nicht() {
    let t = T::neu(json!({}));
    let datei = mappe(&[vec![json!("Konto"), json!("Bezeichnung"), json!("Saldo Soll"), json!("Saldo Haben")], vec![json!("1200"), json!("Bank Köln"), json!(1234.5), Value::Null], vec![json!("0800"), json!("Kapital"), Value::Null, json!(1234.5)]], true);
    let v = t.vorschau("", &datei, json!({ "name": "umzug.xlsx", "date": "2025-12-31" }));
    assert_eq!((v["kind"].as_str(), v["sheet"].as_str(), v["sheets"].as_array().unwrap().len(), v["count"].as_i64()), (Some("anfangsbestaende"), Some("Übersicht"), 2, Some(2)), "{:#}", v["issues"]);
    t.nimm("", &datei, json!({ "name": "umzug.xlsx", "date": "2025-12-31" }));
    assert_eq!(t.saldo("1200"), 123450);
    // Mit fester Art, aber ohne Blatt, gilt dasselbe Blatt wie in der Vorschau
    let v = t.vorschau("anfangsbestaende", &datei, json!({ "name": "umzug.xlsx", "date": "2025-12-31" }));
    assert_eq!(v["sheet"], "Übersicht");
}

/// Die Vorschau zeigt die Nummer, die der Kontakt nach dem Import trägt, nicht die aus der Datei
#[test]
fn vorschau_zeigt_die_nummer_die_der_kontakt_wirklich_bekommt() {
    let t = T::neu(json!({}));
    t.nimm("kontakte", "Firma;Konto;Ort\nAlt AG;10001;Köln\nBestand KG;10002;Bonn\n".as_bytes(), json!({}));
    let csv = "Firma;Konto;Ort;Straße\nNeu GmbH;10001;Kiel;Weg 1\nBestand KG;10009;;Weg 2\nFrisch OHG;10010;Ulm;Weg 3\nOhne Nummer;;Ulm;Weg 4\n";
    let v = t.vorschau("kontakte", csv.as_bytes(), json!({ "direction": "ausgang" }));
    let zeilen = |v: &Value| v["sample"].as_array().unwrap().iter().map(|s| (s["cells"][0].as_str().unwrap().to_string(), s["cells"][3].as_str().unwrap().to_string())).collect::<Vec<_>>();
    // 10001 gehört schon Alt AG, Bestand KG hat schon 10002
    let soll = [("Neu GmbH", ""), ("Bestand KG", "10002"), ("Frisch OHG", "10010"), ("Ohne Nummer", "")].map(|(a, b)| (a.to_string(), b.to_string()));
    assert_eq!(zeilen(&v), soll);
    assert_eq!(meldungen(&v, "hinweis").iter().filter(|m| m.1.contains("schon vergeben")).count(), 2);
    let r = t.nimm("kontakte", csv.as_bytes(), json!({ "direction": "ausgang" }));
    for (name, nummer) in zeilen(&r) {
        assert_eq!(t.kontakt(&name)["debtor_no"].as_str().unwrap_or(""), nummer, "{name}");
    }
}

/// ZIP mit beliebigen Namen, auch solchen, die kein ordentliches Programm schreibt
fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (name, data) in files {
        z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap().into_inner()
}

/// DATEV-Kopf für Stammdaten. Zeitraum und Kontenrahmen bleiben dort leer.
fn datev_kopf(kategorie: &str, name: &str, version: &str) -> String {
    format!("\"EXTF\";700;{kategorie};\"{name}\";{version};20261001120000000;;\"XX\";\"\";\"\";1001;1;20260101;4;;;\"\";\"\";;;;\"\";;\"\";;;\"\";;;\"\";\"\"\r\n")
}

/// NACHGEBAUT, nicht mit einem echten Export geprüft: DATEV-Export von Lexware Office, alle Daten erfunden.
/// Belegt sind die Dateinamen und die ersten zehn Spalten der Kategorie 16. Die Anschrift dahinter zählt nur nach Überschrift.
fn lexware_zip() -> Vec<u8> {
    let stamm = datev_kopf("16", "Debitoren/Kreditoren", "5")
        + "Konto;Name (Adressatentyp Unternehmen);Unternehmensgegenstand;Name (Adressatentyp natürl. Person);Vorname (Adressatentyp natürl. Person);Name (Adressatentyp keine Angabe);Adressatentyp;Kurzbezeichnung;EU-Land;EU-UStID;Anrede;Straße;Postleitzahl;Ort;Land\r\n"
        + "10001;\"Müller & Söhne GmbH\";;;;;\"2\";\"Müller\";\"DE\";\"111111111\";;\"Königsweg 5\";\"01067\";\"Dresden\";\"DE\"\r\n"
        + "10002;;;\"Größe\";\"Jürgen\";;\"1\";\"Größe\";;;\"Herr\";;;;\r\n"
        + "70001;;;;;\"Bürobedarf Köln\";\"0\";;;;;;;;\r\n"
        // Dieselbe Firma ist auch Lieferant
        + "70002;\"Müller & Söhne GmbH\";;;;;\"2\";;;;;;;;\r\n";
    let konten = datev_kopf("20", "Kontenbeschriftungen", "3") + "Konto;Kontenbeschriftung;Sprach-ID\r\n4909;\"Fremdleistungen Büro\";\"de-DE\"\r\n4909;\"External services\";\"en-GB\"\r\n4910;\"Eigener Name für Porto\";\"de-DE\"\r\n";
    let buchungen = stapel(&BUCHUNGEN);
    zip(&[("EXTF_SKBeschrift_2026.csv", &datev::encode(&konten)), ("EXTF_Buchungsstapel_2026.csv", &datev::encode(&buchungen)), ("EXTF_GP_Stamm_2026.csv", &datev::encode(&stamm)), ("Liesmich.pdf", b"%PDF-1.4"), ("__MACOSX/._x.csv", b"x")])
}

fn entpackt(t: &T, name: &str, data: &[u8]) -> Result<Value, String> {
    t.versuch("umstieg.recognize", json!({ "name": name, "b64": B64.encode(data) }))
}

#[test]
fn nachgebauter_lexware_export_als_zip() {
    let t = T::neu(json!({}));
    let vorher = t.stand();
    let p = entpackt(&t, "DATEV-Export.zip", &lexware_zip()).unwrap();
    let teile = p["files"].as_array().unwrap();
    assert_eq!(teile.iter().map(|f| (f["name"].as_str().unwrap(), f["kind"].as_str().unwrap())).collect::<Vec<_>>(), [("EXTF_Buchungsstapel_2026.csv", "buchungen"), ("EXTF_GP_Stamm_2026.csv", "kontakte")]);
    assert_eq!(p["skipped"], json!(["Liesmich.pdf"]));
    assert_eq!(p["labels"]["4909"], "Fremdleistungen Büro", "Deutsch gewinnt");
    let datei = |i: usize| B64.decode(teile[i]["b64"].as_str().unwrap()).unwrap();
    let r = t.nimm("kontakte", &datei(1), json!({ "labels": p["labels"] }));
    assert_eq!((r["format"].as_str(), r["count"].as_i64(), r["errors"].as_i64(), r["ask_role"].as_bool()), (Some("DATEV"), Some(4), Some(0), Some(false)), "{:#}", r["issues"]);
    let k = t.kontakt("Müller & Söhne GmbH");
    assert_eq!((k["debtor_no"].as_str(), k["creditor_no"].as_str(), k["city"].as_str(), k["zip"].as_str(), k["vat_id"].as_str()), (Some("10001"), Some("70002"), Some("Dresden"), Some("01067"), Some("DE111111111")));
    assert_eq!(t.kontakt("Jürgen Größe")["is_customer"], 1);
    assert_eq!(t.kontakt("Bürobedarf Köln")["creditor_no"], "70001");
    let b = t.nimm("buchungen", &datei(0), json!({ "labels": p["labels"] }));
    assert_eq!((b["count"].as_i64(), b["errors"].as_i64()), (Some(10), Some(0)), "{:#}", b["issues"]);
    assert_eq!((b["accounts"].as_array().unwrap().len(), b["accounts"][0]["name"].as_str()), (1, Some("Fremdleistungen Büro")), "nur gebrauchte Konten entstehen, mit ihrem Namen");
    assert!(!t.kontakte().iter().any(|k| k["name"].as_str().unwrap().starts_with("Kunde ")), "die Namen kommen aus den Stammdaten");
    let konten = t.call("accounts", json!({}));
    assert!(!konten.to_string().contains("Eigener Name für Porto"), "vorhandene Konten behalten ihren Namen");
    for id in [&b["id"], &r["id"]] {
        t.call("umstieg.undo", json!({ "id": id }));
    }
    assert_eq!(t.stand(), vorher);
    // Kontenbeschriftungen allein sind kein Import
    let nur = zip(&[("EXTF_SKBeschrift.csv", (datev_kopf("20", "Kontenbeschriftungen", "3") + "Konto;Kontenbeschriftung;Sprach-ID\r\n4909;X;\r\n").as_bytes())]);
    assert_eq!(entpackt(&t, "x.zip", &nur).unwrap()["files"], json!([]));
    let e = t.versuch("umstieg.preview", angaben("", (datev_kopf("20", "Kontenbeschriftungen", "3") + "Konto\r\n4909\r\n").as_bytes(), json!({}))).unwrap_err();
    assert!(e.contains("zusammen mit dem Buchungsstapel"), "{e}");
}

#[test]
fn zip_mit_boesen_pfaden_und_zu_viel_inhalt_wird_abgelehnt() {
    let t = T::neu(json!({}));
    let csv = b"Firma;Ort\nX;Y\n";
    for name in ["../boese.csv", "/etc/boese.csv", "a/../../boese.csv", "..\\boese.csv", "C:\\boese.csv", "\\\\server\\boese.csv"] {
        let e = entpackt(&t, "x.zip", &zip(&[("gut.csv", csv), (name, csv)])).unwrap_err();
        assert!(e.contains("ZIP"), "{name}: {e}");
    }
    // Unterordner sind erlaubt
    assert_eq!(entpackt(&t, "x.zip", &zip(&[("Export 2026/Kontakte.csv", csv)])).unwrap()["files"][0]["name"], "Kontakte.csv");
    let namen: Vec<String> = (0..501).map(|i| format!("{i}.csv")).collect();
    let viele: Vec<(&str, &[u8])> = namen.iter().map(|n| (n.as_str(), &csv[..])).collect();
    assert!(entpackt(&t, "x.zip", &zip(&viele)).unwrap_err().contains("mehr als 500"));
    // Klein gepackt, riesig entpackt
    let bombe = zip(&[("gross.csv", &vec![b'a'; 21_000_000])]);
    assert!(bombe.len() < 100_000);
    assert!(entpackt(&t, "x.zip", &bombe).unwrap_err().contains("zu groß"));
    let halb = vec![b'a'; 16_000_000];
    let e = entpackt(&t, "x.zip", &zip(&[("1.csv", &halb), ("2.csv", &halb), ("3.csv", &halb), ("4.csv", &halb)])).unwrap_err();
    assert!(e.contains("zu groß"), "{e}");
    let gut = lexware_zip();
    assert!(entpackt(&t, "x.zip", &gut[..gut.len() / 2]).unwrap_err().contains("ZIP"));
    assert!(entpackt(&t, "x.zip", &zip(&[("bild.png", b"x")])).unwrap_err().contains("keine Tabelle"));
    assert!(t.kontakte().is_empty());
}

/// NACHGEBAUT nach den bekannten Überschriften, nicht mit einem echten Export geprüft. Alle Daten sind erfunden.
fn lexware_vorlage(nummer: &str, zeilen: &str) -> String {
    let ort = |a: &str| ["Straße", "Adresszusatz", "Ort", "PLZ", "Land"].map(|f| format!("{f} ({a})")).join(";");
    format!("{nummer};Firmenname;Steuernummer;Umsatzsteuer ID;Anrede;Vorname;Nachname;Notiz;{};{};Geschäftlich (Rufnummer);Mobil (Rufnummer);Geschäftlich (E-Mail);Bankname;Kontoinhaber;IBAN;BIC\n{zeilen}", ort("Lieferadresse"), ort("Rechnungsadresse"))
}

#[test]
fn nachgebaute_lexware_kontaktvorlage() {
    let t = T::neu(json!({}));
    let kunden = lexware_vorlage("Kundennummer", "10001;Müller & Söhne GmbH;;DE111111111;;;;Stammkunde;Lager 1;;Hamburg;20095;Deutschland;Königsweg 5;Hof 2;Dresden;01067;Deutschland;0351 1;0170 1;buero@mueller.example;Beispielbank;Müller;DE89370400440532013000;COBADEFFXXX\n10002;;;;Frau;Jörgina;Äpfelbach;;Hafen 3;;Wien;1010;Österreich;;;;;;;0170 2;;;;;\n");
    let v = t.vorschau("", kunden.as_bytes(), json!({ "direction": "eingang" }));
    assert_eq!((v["kind"].as_str(), v["count"].as_i64(), v["errors"].as_i64(), v["ask_role"].as_bool()), (Some("kontakte"), Some(2), Some(0), Some(false)), "{:#}", v["issues"]);
    let hinweis = &meldungen(&v, "hinweis")[0].1;
    assert!(hinweis.contains("Adresszusatz (Rechnungsadresse)") && hinweis.contains("BIC") && !hinweis.contains("Mobil"), "{hinweis}");
    t.nimm("", kunden.as_bytes(), json!({ "direction": "eingang" }));
    let k = t.kontakt("Müller & Söhne GmbH");
    assert_eq!((k["street"].as_str(), k["zip"].as_str(), k["city"].as_str(), k["phone"].as_str(), k["email"].as_str(), k["vat_id"].as_str()), (Some("Königsweg 5"), Some("01067"), Some("Dresden"), Some("0351 1"), Some("buero@mueller.example"), Some("DE111111111")), "die Rechnungsadresse geht vor");
    assert_eq!((k["is_customer"].as_i64(), k["is_supplier"].as_i64(), k["debtor_no"].as_str()), (Some(1), Some(0), Some("10001")), "die Rolle kommt aus der Nummernspalte");
    let k = t.kontakt("Jörgina Äpfelbach");
    assert_eq!((k["street"].as_str(), k["city"].as_str(), k["country"].as_str(), k["phone"].as_str()), (Some("Hafen 3"), Some("Wien"), Some("AT"), Some("0170 2")), "ohne Rechnungsadresse zählt die Lieferadresse");
    // Lieferanten stehen in einer eigenen Datei, auch ohne Nummer sind es Lieferanten
    let lieferanten = lexware_vorlage("Lieferantennummer", "70001;Müller & Söhne GmbH;;;;;;;;;;;;;;;;;;;;;;;\n;Papier Nord KG;;;;;;;;;;;;;;;;;;;;;;;\n10005;Falsche Nummer AG;;;;;;;;;;;;;;;;;;;;;;;\n");
    let r = t.nimm("", lieferanten.as_bytes(), json!({ "direction": "ausgang" }));
    assert_eq!(r["count"], 3, "{:#}", r["issues"]);
    let k = t.kontakt("Müller & Söhne GmbH");
    assert_eq!((k["creditor_no"].as_str(), k["debtor_no"].as_str(), k["is_supplier"].as_i64()), (Some("70001"), Some("10001"), Some(1)));
    assert_eq!((t.kontakt("Papier Nord KG")["is_supplier"].as_i64(), t.kontakt("Papier Nord KG")["is_customer"].as_i64()), (Some(1), Some(0)));
    let k = t.kontakt("Falsche Nummer AG");
    assert_eq!((k["is_supplier"].as_i64(), k["is_customer"].as_i64(), k["debtor_no"].as_str().unwrap_or("")), (Some(1), Some(0), ""));
}

/// NACHGEBAUT, nicht mit einem echten Export geprüft. Belegt sind nur Kategorie, Organisation, Kundennummer, das ausgeschriebene Land
/// und eigene Zeilen für Ansprechpartner mit derselben Kundennummer. Wie deren Namensspalten heißen, ist nicht belegt.
#[test]
fn nachgebaute_sevdesk_kontakte() {
    let t = T::neu(json!({}));
    let csv = "Kategorie;Organisation;Kundennummer;Land\nKunde;Öko Größe GmbH;1001;Österreich\nKunde;;1001;Österreich\nLieferant;Papier Nord KG;1002;Schweden\n";
    let r = t.nimm("", csv.as_bytes(), json!({ "direction": "ausgang" }));
    assert_eq!((r["kind"].as_str(), r["count"].as_i64(), r["errors"].as_i64()), (Some("kontakte"), Some(2), Some(0)), "{:#}", r["issues"]);
    assert!(meldungen(&r, "hinweis").iter().any(|m| m.0 == 3 && m.1.contains("Öko Größe GmbH") && m.1.contains("Ansprechpartner")));
    assert_eq!(t.kontakte().len(), 2, "ein Ansprechpartner ist kein eigener Kontakt");
    assert_eq!((t.kontakt("Öko Größe GmbH")["country"].as_str(), t.kontakt("Papier Nord KG")["country"].as_str()), (Some("AT"), Some("SE")));
    assert_eq!((t.kontakt("Papier Nord KG")["is_supplier"].as_i64(), t.kontakt("Papier Nord KG")["is_customer"].as_i64()), (Some(1), Some(0)), "die Kategorie geht vor");
}

#[test]
fn ansprechpartner_mit_derselben_nummer_stehen_beim_kontakt() {
    let t = T::neu(json!({}));
    t.call("contact.save", json!({ "name": "Beta KG", "is_customer": true, "note": "Alt" }));
    let vorher = t.stand();
    // Die Person darf auch vor ihrer Firma stehen
    let csv = "Firma;Vorname;Nachname;Kundennummer;E-Mail\n;Jörg;Äpfelbach;K-7;j@alpha.example\nAlpha AG;;;K-7;\n;Mia;Weiß;K-7;\nBeta KG;;;K-8;\nBeta KG;Uwe;Öl;K-8;\nBeta KG;Ida;Öl;K-8;\n;Rita;Allein;K-9;\n";
    let r = t.nimm("kontakte", csv.as_bytes(), json!({ "direction": "ausgang" }));
    assert_eq!((r["errors"].as_i64(), t.kontakte().len()), (Some(0), 3), "{:#}", r["issues"]);
    assert_eq!(t.kontakt("Alpha AG")["note"], "Ansprechpartner: Jörg Äpfelbach, j@alpha.example; Ansprechpartner: Mia Weiß");
    assert_eq!(t.kontakt("Beta KG")["note"], "Alt; Ansprechpartner: Uwe Öl; Ansprechpartner: Ida Öl");
    assert_eq!(t.kontakt("Rita Allein")["is_customer"], 1, "ohne Firma mit dieser Nummer ist die Person selbst der Kontakt");
    t.call("umstieg.undo", json!({ "id": r["id"] }));
    assert_eq!(t.stand(), vorher);
}
