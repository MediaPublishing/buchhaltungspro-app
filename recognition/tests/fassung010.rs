//! Datenbanken, die eine veröffentlichte oder verteilte 0.1.0 selbst angelegt hat (Fassung 3 und 4), laufen ohne Verlust weiter.
//! Angelegt mit daten/erzeugen.rs, die JSON-Datei daneben ist die Ausgabe der alten Fassung zu ihren eigenen Daten.
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use bp_core::{api::App, db};
use bp_recognition::SystemRecognizer;
use rusqlite::{types::Value as Sql, Connection};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

struct Ordner(PathBuf);
impl Ordner {
    fn neu(name: &str) -> Ordner {
        let d = std::env::temp_dir().join(format!("bp-010-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        Ordner(d)
    }
    fn sicherungen(&self) -> Vec<PathBuf> {
        std::fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().path()).filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("Stand-vor-")).collect()
    }
}
impl Drop for Ordner {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn open(p: &Path) -> App {
    App::open(Some(p), Box::new(SystemRecognizer)).unwrap()
}

/// Alle Tabellen mit allen Spalten und Zeilen, die in der alten Datei stehen
fn tabellen(c: &Connection) -> Vec<(String, Vec<String>)> {
    let mut s = c.prepare("SELECT name FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name").unwrap();
    let names: Vec<String> = s.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    names.into_iter().map(|n| (n.clone(), c.prepare(&format!("SELECT * FROM {n}")).unwrap().column_names().iter().map(|s| s.to_string()).collect())).collect()
}
fn zeilen(c: &Connection, table: &str, cols: &[String]) -> Vec<Vec<Sql>> {
    let mut s = c.prepare(&format!("SELECT {} FROM {table} ORDER BY {}", cols.join(","), (1..=cols.len()).map(|i| i.to_string()).collect::<Vec<_>>().join(","))).unwrap();
    let rows = s.query_map([], |r| (0..cols.len()).map(|i| r.get(i)).collect()).unwrap().map(Result::unwrap).collect();
    rows
}

/// Jeder alte Wert steht noch da. Neue Felder dürfen dazukommen.
fn enthalten(alt: &Value, neu: &Value, wo: &str) {
    match (alt, neu) {
        (Value::Object(a), Value::Object(b)) => a.iter().for_each(|(k, v)| enthalten(v, b.get(k).unwrap_or_else(|| panic!("{wo}.{k} fehlt")), &format!("{wo}.{k}"))),
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{wo}: Anzahl");
            a.iter().zip(b).enumerate().for_each(|(i, (x, y))| enthalten(x, y, &format!("{wo}[{i}]")));
        }
        _ => assert_eq!(alt, neu, "{wo}"),
    }
}

fn pruefe_fassung(v: i64) {
    let o = Ordner::neu(&format!("v{v}"));
    let quelle = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/daten")).join(format!("version{v}.sqlite"));
    let pfad = o.0.join("buchhaltung.sqlite");
    std::fs::copy(&quelle, &pfad).unwrap();
    // Vergleichsbild direkt aus der alten Datei, ohne die App
    let roh = o.0.join("vergleich.sqlite");
    std::fs::copy(&quelle, &roh).unwrap();
    let alt = Connection::open(&roh).unwrap();
    assert_eq!(alt.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), v);
    let bild: Vec<_> = tabellen(&alt).into_iter().map(|(t, cols)| (zeilen(&alt, &t, &cols), t, cols)).collect();
    drop(alt);
    assert!(bild.iter().filter(|(z, _, _)| !z.is_empty()).count() >= 14);

    let app = open(&pfad);
    // Dieselben Zahlen und Listen, die 0.1.0 selbst ausgegeben hat. Was vom heutigen Tag abhängt, zählt nicht mit.
    let soll: Value = serde_json::from_slice(&std::fs::read(quelle.with_extension("json")).unwrap()).unwrap();
    let ids: Vec<Value> = soll.as_array().unwrap().iter().map(|f| f["firma"]["id"].clone()).collect();
    assert_eq!(ids.len(), 2);
    for f in soll.as_array().unwrap() {
        let call = |m: &str, mut p: Value| {
            p["company"] = f["firma"]["id"].clone();
            app.call(m, &p).unwrap_or_else(|e| panic!("{m}: {e}"))
        };
        for m in ["contact.list", "doc.list", "invoice.list", "bank.list", "tx.list", "accounts", "rule.list", "audit"] {
            enthalten(&f[m], &call(m, json!({})), &format!("v{v} {m}"));
        }
        enthalten(&f["journal"], &call("journal", json!({ "from": "2000-01-01", "to": "2099-12-31" })), "journal");
        for e in f["buchungen"].as_array().unwrap() {
            enthalten(e, &call("entry.get", json!({ "id": e["id"] })), "buchung");
        }
        for d in f["belege"].as_array().unwrap() {
            enthalten(d, &call("doc.get", json!({ "id": d["id"] })), "beleg");
            let datei = call("doc.file", json!({ "file_id": d["file_id"] }));
            assert!(B64.decode(datei["b64"].as_str().unwrap()).unwrap().starts_with(b"%PDF"));
        }
        for id in ["euer", "bwa", "susa", "ustva", "op"] {
            enthalten(&f[id]["rows"], &call("report", json!({ "id": id, "from": "2026-10-01", "to": "2026-12-31" }))["rows"], &format!("v{v} {id}"));
        }
    }

    // Vor der Umstellung liegt die alte Datei unverändert als Sicherung daneben und lässt sich zurückspielen
    let s = o.sicherungen();
    assert_eq!(s.len(), 1, "{s:?}");
    let alt = Connection::open(&s[0]).unwrap();
    assert_eq!(alt.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), v);
    for (z, t, cols) in &bild {
        assert_eq!(z, &zeilen(&alt, t, cols), "Sicherung: {t}");
    }
    drop(alt);

    // Neues funktioniert auf den alten Daten und lässt sich zurücknehmen, danach steht jede alte Zeile noch da
    let csv = B64.encode("Name;Ort;Rolle\nÄrztehaus Öhringen;Öhringen;Kunde\nJürgen Weiß GmbH;Würzburg;Kunde\n");
    let r = app.call("umstieg.import", &json!({ "company": ids[0], "kind": "kontakte", "name": "alt.csv", "b64": csv })).unwrap();
    assert_eq!((r["count"].as_i64(), r["duplicates"].as_i64()), (Some(1), Some(1)), "{r:#}");
    app.call("umstieg.undo", &json!({ "company": ids[0], "id": r["id"] })).unwrap();
    let e = app.call("entry.manual", &json!({ "company": ids[0], "date": "2026-12-20", "soll": "4931", "haben": "1000", "amount": 1190, "tax": "VST19", "text": "Nach der Umstellung" })).unwrap();
    assert!(e["id"].is_i64());
    drop(app);
    let neu = Connection::open(&pfad).unwrap();
    assert_eq!(neu.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), db::VERSION);
    assert_eq!(neu.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
    for (z, t, cols) in &bild {
        let jetzt = zeilen(&neu, t, cols);
        for alt in z {
            assert!(jetzt.contains(alt), "v{v} {t}: {alt:?} fehlt oder hat sich geändert");
        }
    }
    drop(neu);

    // Zweiter Start: keine weitere Umstellung, keine weitere Sicherung
    let vorher = o.sicherungen().len();
    drop(open(&pfad));
    assert_eq!(o.sicherungen().len(), vorher);
}

#[test]
fn erste_0_1_0_laeuft_ohne_verlust_weiter() {
    pruefe_fassung(3);
}

#[test]
fn letzte_0_1_0_laeuft_ohne_verlust_weiter() {
    pruefe_fassung(4);
}

/// Die Demofirma geht als DATEV-Stapel hinaus und kommt in einer leeren Firma mit denselben Zahlen an.
fn demofirma_zieht_um(chart: &str) {
    let app = App::open(None, Box::new(SystemRecognizer)).unwrap();
    let firma = |p: Value| app.call("company.create", &p).unwrap()["id"].clone();
    let call = |co: &Value, m: &str, mut p: Value| {
        p["company"] = co.clone();
        app.call(m, &p).unwrap_or_else(|e| panic!("{m}: {e}"))
    };
    let alt = firma(json!({ "demo": true, "chart": chart }));
    let neu = firma(json!({ "name": "Nachfolger", "chart": chart, "vat_method": "soll" }));
    let jahr = json!({ "from": "2026-01-01", "to": "2026-12-31" });
    let p = call(&alt, "datev.preview", jahr.clone());
    assert!(p["count"].as_i64().unwrap() > 20);
    let x = call(&alt, "datev.export", jahr.clone());
    let r = call(&neu, "umstieg.import", json!({ "kind": "buchungen", "name": x["name"], "b64": x["b64"] }));
    assert_eq!((r["errors"].as_i64(), r["count"].as_i64()), (Some(0), p["count"].as_i64()), "{:#}", r["issues"]);
    let q = call(&neu, "datev.preview", jahr.clone());
    assert_eq!((&q["sum"], &q["journal_sum"], &q["checked"]), (&p["sum"], &p["journal_sum"], &json!(true)));
    // Umsatzsteuer und BWA hängen an Konten und Schlüsseln. Beides muss den Umzug überstehen.
    for id in ["bwa", "ustva"] {
        let mut p = jahr.clone();
        p["id"] = json!(id);
        assert_eq!(call(&neu, "report", p.clone())["rows"], call(&alt, "report", p)["rows"], "{id} {chart}");
    }
}

#[test]
fn demofirma_zieht_ueber_datev_um_skr03() {
    demofirma_zieht_um("SKR03");
}

#[test]
fn demofirma_zieht_ueber_datev_um_skr04() {
    demofirma_zieht_um("SKR04");
}
