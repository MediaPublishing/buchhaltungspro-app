//! Datenbanken aus 0.2.0, 0.3.0, 0.4.0 und 0.4.1 laufen nach dem Umbau auf mehrere Länder ohne eine einzige Abweichung weiter.
//! Angelegt mit daten/erzeugen_voll.rs: vier deutsche Firmen, alle Steuerschlüssel, zwei Zeiträume. Die JSON-Datei ist die Ausgabe der alten Fassung.
use bp_core::{api::App, db};
use bp_recognition::SystemRecognizer;
use rusqlite::{types::Value as Sql, Connection};
use serde_json::{json, Value};
use std::{
    io::Read,
    path::{Path, PathBuf},
};

struct Ordner(PathBuf);
impl Drop for Ordner {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn open(p: &Path) -> App {
    App::open(Some(p), Box::new(SystemRecognizer)).unwrap()
}

type Tabelle = (String, Vec<String>, Vec<Vec<Sql>>);

/// Jede Tabelle mit allen Spalten und Zeilen, so wie sie in der Datei steht
fn bild(p: &Path) -> Vec<Tabelle> {
    let c = Connection::open(p).unwrap();
    let mut s = c.prepare("SELECT name FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name").unwrap();
    let namen: Vec<String> = s.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    namen
        .into_iter()
        .map(|t| {
            let spalten: Vec<String> = c.prepare(&format!("SELECT * FROM {t}")).unwrap().column_names().iter().map(|s| s.to_string()).collect();
            let z = zeilen(&c, &t, &spalten);
            (t, spalten, z)
        })
        .collect()
}
fn zeilen(c: &Connection, tabelle: &str, spalten: &[String]) -> Vec<Vec<Sql>> {
    let folge = (1..=spalten.len()).map(|i| i.to_string()).collect::<Vec<_>>().join(",");
    let mut s = c.prepare(&format!("SELECT {} FROM {tabelle} ORDER BY {folge}", spalten.join(","))).unwrap();
    let r = s.query_map([], |r| (0..spalten.len()).map(|i| r.get(i)).collect()).unwrap().map(Result::unwrap).collect();
    r
}

/// Jeder alte Wert steht noch da, auch in Berichten und Hinweisen. Neue Felder dürfen dazukommen.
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

/// Dieselben Aufrufe wie `bestand` in erzeugen_voll.rs, verglichen mit der Ausgabe der alten Fassung
fn vergleiche(app: &App, soll: &Value, v: &str) {
    let firmen = app.call("bootstrap", &json!({})).unwrap()["companies"].clone();
    assert_eq!((soll.as_array().unwrap().len(), firmen.as_array().unwrap().len()), (4, 4));
    for (f, jetzt) in soll.as_array().unwrap().iter().zip(firmen.as_array().unwrap()) {
        let wo = format!("{v} {}", f["firma"]["name"].as_str().unwrap());
        enthalten(&f["firma"], jetzt, &wo);
        assert_eq!(jetzt["land"], "DE", "{wo}: Die Anschrift darf das Buchungsland nicht bestimmen");
        let call = |m: &str, mut p: Value| {
            p["company"] = f["firma"]["id"].clone();
            app.call(m, &p).unwrap_or_else(|e| panic!("{wo} {m}: {e}"))
        };
        for m in ["contact.list", "doc.list", "invoice.list", "bank.list", "tx.list", "accounts", "rule.list", "audit", "recurring.list"] {
            enthalten(&f[m], &call(m, json!({})), &format!("{wo} {m}"));
        }
        enthalten(&f["assets"], &call("assets", json!({ "year": 2026 })), &format!("{wo} Anlagen"));
        enthalten(&f["journal"], &call("journal", json!({ "from": "2000-01-01", "to": "2099-12-31" })), &format!("{wo} Journal"));
        for (liste, m) in [("buchungen", "entry.get"), ("belege", "doc.get")] {
            for e in f[liste].as_array().unwrap() {
                enthalten(e, &call(m, json!({ "id": e["id"] })), &format!("{wo} {m} {}", e["id"]));
            }
        }
        enthalten(&f["kasse"], &call("cash.list", json!({ "from": "2026-10-01", "to": "2026-12-31" })), &format!("{wo} Kasse"));
        let berichte = f["berichte"].as_array().unwrap();
        // Acht Auswertungen für fünf Zeiträume und ein Kontenblatt je benutztem Konto
        assert!(berichte.len() > 50, "{wo}: {}", berichte.len());
        for r in berichte {
            // Das Konto hat der Erzeuger nur dazugeschrieben, um denselben Aufruf machen zu können
            let mut alt = r.clone();
            alt.as_object_mut().unwrap().remove("account");
            enthalten(&alt, &call("report", json!({ "id": r["id"], "from": r["from"], "to": r["to"], "account": r["account"] })), &format!("{wo} {} {} bis {}", r["id"], r["from"], r["to"]));
        }
        enthalten(&f["datev"], &call("datev.preview", json!({ "from": "2026-01-01", "to": "2026-12-31" })), &format!("{wo} DATEV"));
    }
}

fn pruefe(v: &str, fassung: i64) {
    let o = Ordner(std::env::temp_dir().join(format!("bp-fassung-{v}-{}", std::process::id())));
    std::fs::create_dir_all(&o.0).unwrap();
    let mut z = zip::ZipArchive::new(std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/daten/fassung-").to_string() + v + ".zip").unwrap()).unwrap();
    let mut lies = |endung: &str| {
        let mut b = vec![];
        z.by_name(&format!("fassung-{v}.{endung}")).unwrap().read_to_end(&mut b).unwrap();
        b
    };
    let (daten, soll) = (lies("sqlite"), lies("json"));
    let soll: Value = serde_json::from_slice(&soll).unwrap();
    let datei = |n: &str| o.0.join(n);
    for n in ["daten.sqlite", "vergleich.sqlite", "alt.sqlite"] {
        std::fs::write(datei(n), &daten).unwrap();
    }
    let version = |n: &str| Connection::open(datei(n)).unwrap().query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(version("vergleich.sqlite"), fassung);
    let alt = bild(&datei("vergleich.sqlite"));
    assert!(alt.iter().filter(|t| !t.2.is_empty()).count() >= 18, "die Vorlage ist zu leer");

    // Der MCP-Server fasst eine alte Datei nicht an, danach geht er wieder
    assert!(db::attach(&datei("alt.sqlite")).is_err());

    vergleiche(&open(&datei("daten.sqlite")), &soll, v);

    // Jede Zeile jeder Tabelle, mit denselben Nummern. Dazu gehören nur neue Konten und Protokolleinträge, die es vorher nicht gab.
    assert_eq!(version("daten.sqlite"), db::VERSION);
    let c = Connection::open(datei("daten.sqlite")).unwrap();
    for (sql, soll) in [("PRAGMA integrity_check", "ok"), ("SELECT COUNT(*)||'' FROM pragma_foreign_key_check", "0")] {
        assert_eq!(c.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap(), soll, "{sql}");
    }
    for (tabelle, spalten, vorher) in &alt {
        let jetzt = zeilen(&c, tabelle, spalten);
        assert_eq!(vorher.len(), jetzt.len(), "{v} {tabelle}: Anzahl der Zeilen");
        for (a, b) in vorher.iter().zip(&jetzt) {
            assert_eq!(a, b, "{v} {tabelle}");
        }
    }
    drop(c);
    db::attach(&datei("daten.sqlite")).unwrap();

    // Die alte Datei als Sicherung in eine laufende, neue Datenbank einspielen
    let app = open(&datei("neu.sqlite"));
    app.call("company.create", &json!({ "name": "Wird ersetzt", "land": "CH" })).unwrap();
    app.restore(&datei("alt.sqlite")).unwrap();
    vergleiche(&app, &soll, &format!("{v} Sicherung"));
}

#[test]
fn stand_0_2_0() {
    pruefe("020", 5);
}

#[test]
fn stand_0_3_0() {
    pruefe("030", 6);
}

#[test]
fn stand_0_4_0() {
    pruefe("040", 6);
}

#[test]
fn stand_0_4_1() {
    pruefe("041", 6);
}
