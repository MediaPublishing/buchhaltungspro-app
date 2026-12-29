//! Einziger Zugang für jede Oberfläche: Methodenname plus JSON. Heute ruft ihn das Mac-Fenster auf,
//! später kann ein Webserver oder Windows denselben Zugang nutzen.
use crate::{
    bank_import, buchungsliste, cash, closing, datev, db::{self, params_of, Company, Res}, demo, demo_dach, documents, einvoice,
    extract::Recognizer,
    girocode, inbox, invoices, ki, land::Land, logo, matching, mcp, pdf, planning, posting::Split, recurring, reports, sepa, umstieg, vault, vorschlag, workspace as ws,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

pub struct App {
    conn: Mutex<Connection>,
    rec: Box<dyn Recognizer>,
    /// Ordner der Datenbank, leer bei Prüfungen im Speicher
    dir: Option<PathBuf>,
    path: Option<PathBuf>,
    /// Immer nur eine Sicherung zur Zeit
    saving: Mutex<()>,
    /// Region aus den Einstellungen des Betriebssystems. Sie belegt nur das Land einer neuen Firma vor.
    region: String,
}

/// Aufrufe, die eine Funktion brauchen, die es nicht in jedem Land gibt. Anfang des Namens und Kennung aus `land`.
const NUR_MANCHE: &[(&str, &str)] = &[("datev.", "datev"), ("buchungsliste.", "buchungsliste"),("invoice.xml", "xrechnung"), ("invoice.", "rechnungen"), ("recurring.", "rechnungen"), ("sepa.", "sepa"), ("doc.giro", "giro")];

fn bytes(p: &Value) -> Res<Vec<u8>> {
    B64.decode(p["b64"].as_str().unwrap_or("")).map_err(|_| "Die Datei konnte nicht gelesen werden.".into())
}
fn file(name: &str, data: &[u8]) -> Value {
    json!({ "name": name, "b64": B64.encode(data) })
}
fn id(p: &Value) -> i64 {
    p["id"].as_i64().unwrap_or(0)
}
fn st<'a>(p: &'a Value, k: &str) -> &'a str {
    p[k].as_str().unwrap_or("")
}
/// Datum für Stornos: Wunschdatum oder heute
fn date_or_today(p: &Value) -> String {
    let d = st(p, "date");
    if d.is_empty() { db::today() } else { d.to_string() }
}

fn mime_of(name: &str, data: &[u8]) -> Res<&'static str> {
    let n = name.to_lowercase();
    if data.starts_with(b"%PDF") {
        Ok("application/pdf")
    } else if data.starts_with(&[0xFF, 0xD8]) {
        Ok("image/jpeg")
    } else if data.starts_with(&[0x89, b'P', b'N', b'G']) {
        Ok("image/png")
    } else if data.get(4..8) == Some(b"ftyp") && (n.ends_with(".heic") || n.ends_with(".heif")) {
        Ok("image/heic")
    } else if data.starts_with(b"II*\0") || data.starts_with(b"MM\0*") {
        Ok("image/tiff")
    } else if n.ends_with(".xml") || einvoice::is_xml(data) {
        Ok("application/xml")
    } else {
        Err(format!("„{name}“ ist weder PDF, E-Rechnung noch Foto. Erlaubt sind PDF, XML, JPG, PNG, HEIC und TIFF."))
    }
}

impl App {
    pub fn open(path: Option<&Path>, rec: Box<dyn Recognizer>) -> Res<App> {
        Ok(App { conn: Mutex::new(db::open(path)?), rec, dir: path.and_then(|p| p.parent()).map(Path::to_path_buf), path: path.map(Path::to_path_buf), saving: Mutex::new(()), region: String::new() })
    }

    /// Die Fensterhülle liest die Region offline aus dem Betriebssystem und reicht sie hier herein.
    pub fn mit_region(mut self, region: &str) -> App {
        self.region = region.into();
        self
    }

    /// Zugang für die AI-App neben der laufenden App. Baut nichts um und sichert nichts.
    pub fn attach(path: &Path, rec: Box<dyn Recognizer>) -> Res<App> {
        Ok(App { conn: Mutex::new(db::attach(path)?), rec, dir: None, path: None, saving: Mutex::new(()), region: String::new() })
    }

    /// Legt beim allerersten Start die Demo-Firma an.
    pub fn seed_if_empty(&self) -> Res<()> {
        self.with(|c| if demo::is_empty(c)? { self.beispielfirma(c, Land::aus_region(&self.region), "").map(|_| ()) } else { Ok(()) })
    }

    fn beispielfirma(&self, c: &Connection, land: Land, chart: &str) -> Res<i64> {
        land.braucht("beispiele")?;
        if land == Land::De { demo::seed(c, self.rec.as_ref(), if chart == "SKR04" { "SKR04" } else { "SKR03" }) } else { demo_dach::seed(c, self.rec.as_ref(), land) }
    }

    /// Die Datenbank. Hat ein Programmfehler einen Vorgang abgebrochen, wird er hier zuerst zurückgerollt.
    fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| {
            let c = e.into_inner();
            if !c.is_autocommit() {
                let _ = c.execute_batch("ROLLBACK");
            }
            self.conn.clear_poison();
            c
        })
    }

    /// Merkt sich, ob der Schlüsselspeicher einen Schlüssel für diesen Anbieter hat. Den Schlüssel selbst bekommt die Datenbank nie.
    pub fn ki_hinterlegt(&self, a: crate::anbieter::Anbieter, da: bool) -> Res<()> {
        self.with(|c| ki::hinterlegt(c, a, da))
    }

    /// Vollständige Kopie der Datenbank in eine neue Datei
    pub fn backup(&self, path: &Path) -> Res<()> {
        let c = self.db();
        // SQLite schreibt nur in neue Dateien. Der Speicherdialog hat das Ersetzen bereits bestätigt.
        let tmp = path.with_extension("sqlite-neu");
        let _ = std::fs::remove_file(&tmp);
        c.execute("VACUUM INTO ?", [tmp.display().to_string()]).map_err(db::e)?;
        std::fs::rename(&tmp, path).map_err(|e| format!("Die Sicherung ließ sich nicht ablegen: {e}"))
    }

    /// Legt neben der Datenbank eine Kopie des heutigen Stands ab und prüft, ob sie sich zurückspielen ließe. Liefert ihren Pfad.
    pub fn keep_state(&self, why: &str) -> Res<Option<PathBuf>> {
        let Some(dir) = &self.dir else { return Ok(None) };
        let to = dir.join(format!("Stand-vor-{why}-{}.sqlite", chrono::Local::now().format("%Y-%m-%d-%H%M%S-%3f")));
        self.backup(&to)?;
        db::open_backup(&to).map_err(|m| format!("Die Sicherung ließ sich nicht prüfen: {m}"))?;
        Ok(Some(to))
    }

    /// Übernimmt Daten aus einem anderen Programm. Erst die Probe, dann die Sicherung, dann die Übernahme.
    fn takeover(&self, p: &Value) -> Res<Value> {
        let data = bytes(p)?;
        let company = p["company"].as_i64().unwrap_or(0);
        self.with(|c| umstieg::ready(&umstieg::preview(c, &db::company(c, company)?, &data, p)?, p))?;
        let kept = self.keep_state("Import")?.map(|f| f.display().to_string()).unwrap_or_default();
        self.with(|c| umstieg::import(c, &db::company(c, company)?, &data, p, &kept))
    }

    fn home(&self) -> Res<&Path> {
        self.dir.as_deref().ok_or("Ohne Datenordner gibt es keine Sicherung.".into())
    }

    /// Verschlüsselte Sicherung in alle eingerichteten Ordner
    pub fn vault_run(&self, force: bool) -> Res<Value> {
        let _one = self.saving.lock().unwrap_or_else(|e| e.into_inner());
        vault::run(self.home()?, force, |to| {
            let c = self.db();
            c.execute("VACUUM INTO ?", [to.display().to_string()]).map_err(db::e).map(|_| ())
        })
    }

    pub fn vault_due(&self) -> bool {
        self.dir.as_deref().zip(self.path.as_deref()).is_some_and(|(d, p)| vault::due(d, p))
    }

    /// Spielt eine verschlüsselte oder einfache Sicherung zurück.
    pub fn restore_any(&self, path: &Path, pass: &str) -> Res<Option<PathBuf>> {
        if !vault::is_vault(path) {
            return self.restore(path);
        }
        let tmp = vault::unpack(path, pass, self.home()?)?;
        self.restore(&tmp.0)
    }

    /// Was ohne Zutun passiert: fällige wiederkehrende Rechnungen und neue Dateien im Belegordner. Liefert, ob sich etwas geändert hat.
    pub fn housekeeping(&self) -> Res<bool> {
        let ids: Vec<i64> = self.with(|c| Ok(ws::companies(c)?.iter().filter_map(|x| x["id"].as_i64()).collect()))?;
        let mut changed = false;
        for id in ids {
            let r = self.with(|c| recurring::run(c, &db::company(c, id)?, self.rec.as_ref(), &db::today()));
            changed |= r.is_ok_and(|v| v["drafts"] != 0 || v["issued"] != 0);
            changed |= self.scan_inbox(id).is_ok_and(|v| v["added"] != 0);
        }
        Ok(changed)
    }

    pub(crate) fn import(&self, company: i64, name: &str, data: &[u8], direction: Option<&str>) -> Res<Value> {
        if data.len() > 40_000_000 {
            return Err("Die Datei ist größer als 40 MB.".into());
        }
        let mime = mime_of(name, data)?;
        // Eine Dublette braucht keine Texterkennung
        if let Some(d) = self.with(|c| documents::known(c, &db::company(c, company)?, name, data))? {
            return Ok(d);
        }
        // Die Erkennung läuft vor der Transaktion, damit die Oberfläche weiterarbeiten kann.
        let (mut an, e) = einvoice::analyze(self.rec.as_ref(), data, mime)?;
        an.codes = self.codes(company, data, mime)?;
        self.with(|c| documents::import_with(c, &db::company(c, company)?, name, mime, data, &an, e.as_ref(), direction))
    }

    /// Liest einen Beleg noch einmal, bei dem die Texterkennung ausgefallen war.
    fn reread(&self, company: i64, id: i64) -> Res<Value> {
        let (mime, data) = self.with(|c| documents::unread_file(c, &db::company(c, company)?, id))?;
        let (mut an, e) = einvoice::analyze(self.rec.as_ref(), &data, &mime)?;
        an.codes = self.codes(company, &data, &mime)?;
        self.with(|c| documents::reread(c, &db::company(c, company)?, id, &mime, &an, e.as_ref()))
    }

    /// QR-Codes liest die App nur, wo sie etwas damit anfängt. In anderen Ländern kostet der Import keine Zeit dafür.
    fn codes(&self, company: i64, data: &[u8], mime: &str) -> Res<Vec<String>> {
        let land = self.with(|c| db::company(c, company))?.land;
        Ok(if land.kann("qrrechnung") && mime != "application/xml" { self.rec.codes(data, mime) } else { vec![] })
    }

    /// Liest den Belegordner einer Firma ein.
    pub fn scan_inbox(&self, company: i64) -> Res<Value> {
        let dir = self.with(|c| db::text(c, "SELECT value FROM settings WHERE key=?", params_of(&[&format!("inbox:{company}")])))?;
        if dir.is_empty() {
            return Ok(json!({ "active": false, "added": 0 }));
        }
        let (mut added, mut double, mut unread, mut failed) = (0, 0, 0, vec![]);
        for f in inbox::waiting(Path::new(&dir))? {
            let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let r = std::fs::read(&f).map_err(|e| format!("Nicht lesbar: {e}")).and_then(|d| self.import(company, &name, &d, None)).and_then(|v| inbox::done(&f).map(|_| v));
            match r {
                Ok(v) if v["duplicate"] == true => double += 1,
                Ok(v) => {
                    added += 1;
                    unread += i64::from(v["unread"] == true);
                }
                Err(m) => failed.push(json!({ "name": name, "reason": m })),
            }
        }
        Ok(json!({ "active": true, "path": dir, "added": added, "duplicates": double, "unread": unread, "failed": failed }))
    }

    /// Spielt eine Sicherung zurück. Der bisherige Stand bleibt als eigene Datei neben der Datenbank liegen, ihr Pfad kommt zurück.
    pub fn restore(&self, path: &Path) -> Res<Option<PathBuf>> {
        let src = db::open_backup(path)?;
        let mut c = self.db();
        let old = c.path().filter(|p| !p.is_empty()).map(|p| Path::new(p).with_file_name(format!("Stand-vor-Wiederherstellung-{}.sqlite", chrono::Local::now().format("%Y-%m-%d-%H%M%S-%3f"))));
        if let Some(old) = &old {
            c.execute("VACUUM INTO ?", [old.display().to_string()]).map_err(db::e)?;
        }
        // Ob die App von selbst nach Updates sucht und ob ein AI-Schlüssel hinterlegt ist, gilt für dieses Gerät. Eine Sicherung ändert das nicht und bringt nichts davon mit.
        let kept = db::rows(&c, "SELECT key, value FROM settings WHERE key GLOB 'updates_*' OR key GLOB 'ki:da:*'", &[])?;
        db::restore(&mut c, &src)?;
        let t = c.transaction().map_err(db::e)?;
        db::exec(&t, "DELETE FROM settings WHERE key GLOB 'updates_*'", &[])?;
        // Firmennummern können in der Sicherung für andere Firmen stehen. Der Zugriff für AI-Apps ist danach aus.
        mcp::forget_rights(&t)?;
        ki::vergessen(&t)?;
        for r in &kept {
            db::exec(&t, "INSERT INTO settings(key, value) VALUES(?,?)", params_of(&[&st(r, "key"), &st(r, "value")]))?;
        }
        t.commit().map_err(db::e)?;
        Ok(old)
    }

    /// Jeder Aufruf ist eine Transaktion: ganz oder gar nicht.
    pub(crate) fn with<T>(&self, f: impl FnOnce(&Connection) -> Res<T>) -> Res<T> {
        let c = self.db();
        // Sofort zum Schreiben anmelden, dann wartet ein zweites Fenster, statt mitten im Vorgang zu scheitern
        c.execute_batch("BEGIN IMMEDIATE").map_err(db::e)?;
        match f(&c) {
            Ok(v) => {
                c.execute_batch("COMMIT").map_err(|x| {
                    // Sonst bliebe der Vorgang offen und jeder weitere Aufruf schlüge fehl
                    let _ = c.execute_batch("ROLLBACK");
                    db::e(x)
                })?;
                Ok(v)
            }
            Err(m) => {
                let _ = c.execute_batch("ROLLBACK");
                Err(m)
            }
        }
    }

    pub fn call(&self, method: &str, p: &Value) -> Res<Value> {
        // Diese Aufrufe arbeiten mit Dateien und öffnen ihre Transaktionen selbst
        match method {
            "doc.import" => return self.import(p["company"].as_i64().unwrap_or(0), st(p, "name"), &bytes(p)?, p["direction"].as_str()),
            "doc.reread" => return self.reread(p["company"].as_i64().unwrap_or(0), id(p)),
            "inbox.scan" => return self.scan_inbox(p["company"].as_i64().unwrap_or(0)),
            // Ein ganzer Ordner geht Datei für Datei, damit die Oberfläche den Fortschritt zeigt. Die Originale bleiben liegen.
            "ordner.liste" => return inbox::folder(Path::new(st(p, "path"))).map(|(files, more)| json!({ "files": files, "more": more })),
            "ordner.beleg" => {
                let (f, name) = inbox::pick(Path::new(st(p, "path")), st(p, "name"))?;
                return self.import(p["company"].as_i64().unwrap_or(0), &name, &std::fs::read(f).map_err(|_| format!("„{name}“ ist nicht lesbar."))?, None);
            }
            "umstieg.import" => return self.takeover(p),
            // Das Bild ist geprüft und umgerechnet, bevor die Datenbank gesperrt wird. So hält auch ein großes Foto nichts auf.
            "logo.set" => {
                let b = logo::lesen(&bytes(p)?)?;
                return self.with(|c| logo::setzen(c, &db::company(c, p["company"].as_i64().unwrap_or(0))?, &b));
            }
            "vault.status" => return Ok(self.dir.as_deref().map(vault::status).unwrap_or(json!({ "active": false }))),
            // Prüfungen setzen BP_HOME, damit sie nie die echten Cloud-Ordner berühren
            "vault.detect" => return Ok(json!(std::env::var_os("BP_HOME").map(PathBuf::from).or_else(std::env::home_dir).map(|h| vault::detect(&h)).unwrap_or_default())),
            "vault.code" => return Ok(json!({ "code": vault::new_code()? })),
            "vault.setup" => {
                let t: Vec<String> = serde_json::from_value(p["targets"].clone()).unwrap_or_default();
                // Ohne Kennwort ändern sich nur die Orte
                if st(p, "pass").is_empty() { vault::set_targets(self.home()?, &t)? } else { vault::setup(self.home()?, st(p, "pass"), &t)? }
                return self.vault_run(true);
            }
            "vault.run" => return self.vault_run(true),
            "vault.probe" => return vault::probe(self.home()?, st(p, "pass")),
            "vault.sheet" => return Ok(file("Notfallblatt Buchhaltungspro.pdf", &vault::sheet(self.home()?, st(p, "pass"))?)),
            "vault.off" => return vault::off(self.home()?).map(|_| Value::Null),
            _ => {}
        }
        if method.starts_with("tx.") && p["b64"].as_str().is_some_and(|b| b.len() > 28_000_000) {
            return Err("Der Kontoauszug ist größer als 20 MB. Teile ihn in kleinere Zeiträume.".into());
        }
        self.with(|c| self.run(c, method, p))
    }

    fn run(&self, c: &Connection, method: &str, p: &Value) -> Res<Value> {
        // Aufrufe ohne Firma
        match method {
            "bootstrap" => {
                let settings: serde_json::Map<String, Value> = db::rows(c, "SELECT key, value FROM settings", &[])?.into_iter().map(|r| (r["key"].as_str().unwrap_or("").to_string(), r["value"].clone())).collect();
                return Ok(json!({ "companies": ws::companies(c)?, "settings": settings, "lists": ws::static_lists(), "today": db::today(), "version": env!("CARGO_PKG_VERSION"), "land_vorgabe": Land::aus_region(&self.region).id() }));
            }
            "setting.set" => {
                db::exec(c, "INSERT INTO settings(key, value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params_of(&[&st(p, "key"), &st(p, "value")]))?;
                return Ok(Value::Null);
            }
            "company.create" => {
                let new = if p["demo"] == true { self.beispielfirma(c, Land::von(st(p, "land")).unwrap_or_default(), st(p, "chart"))? } else { ws::create_company(c, p)? };
                // Firma und erstes Bankkonto entstehen zusammen oder gar nicht
                if p["bank"].is_object() {
                    matching::save_bank(c, &db::company(c, new)?, &p["bank"])?;
                }
                return Ok(json!({ "id": new }));
            }
            "demo.files" => {
                // Die Dateien passen zum Land der offenen Firma
                let land = db::company(c, p["company"].as_i64().unwrap_or(0)).map(|co| co.land).unwrap_or_default();
                let files = if land == Land::De { demo::sample_files() } else { demo_dach::sample_files(land) };
                return Ok(json!(files.iter().map(|(n, b)| file(n, b)).collect::<Vec<_>>()));
            }
            _ => {}
        }
        let co: Company = db::company(c, p["company"].as_i64().unwrap_or(0))?;
        let co = &co;
        // Was es im Land der Firma nicht gibt, endet hier, egal welche Oberfläche fragt
        if let Some((_, funktion)) = NUR_MANCHE.iter().find(|x| method.starts_with(x.0)) {
            co.land.braucht(funktion)?;
        }
        Ok(match method {
            "land.vorschau" => ws::land_vorschau(c, co, st(p, "land"))?,
            "land.wechseln" => { ws::land_wechseln(c, co, st(p, "land"))?; Value::Null }
            "company.update" => { ws::update_company(c, co.id, p)?; Value::Null }
            "logo.get" => logo::zeigen(c, co)?,
            "logo.remove" => { logo::entfernen(c, co)?; Value::Null }
            "counts" => ws::counts(c, co)?,
            "dashboard" => ws::dashboard(c, co, st(p, "month"))?,
            "tasks" => ws::tasks(c, co)?,
            "search" => ws::search(c, co, st(p, "q"))?,
            "audit" => ws::audit_list(c, co, p)?,

            "doc.list" => documents::list(c, co, p)?,
            "doc.get" => documents::get(c, co, id(p))?,
            "doc.update" => documents::update(c, co, id(p), &p["patch"])?,
            "doc.confirm" => documents::confirm(c, co, id(p))?,
            "doc.confirm_safe" => {
                let list = documents::list(c, co, &json!({ "status": "neu" }))?;
                let (mut n, mut skipped) = (0, vec![]);
                for d in list.as_array().into_iter().flatten().filter(|d| d["safe"] == true) {
                    let doc = d["id"].as_i64().unwrap_or(0);
                    // Ein Beleg davor kann diesen unsicher gemacht haben, zum Beispiel als Dublette
                    let warnings = documents::get(c, co, doc)?["warnings"].clone();
                    let r = match warnings[0].as_str() {
                        Some(w) => Err(w.to_string()),
                        None => {
                            c.execute_batch("SAVEPOINT beleg").map_err(db::e)?;
                            let r = documents::confirm(c, co, doc);
                            c.execute_batch(if r.is_ok() { "RELEASE beleg" } else { "ROLLBACK TO beleg; RELEASE beleg" }).map_err(db::e)?;
                            r
                        }
                    };
                    match r {
                        Ok(_) => n += 1,
                        Err(m) => skipped.push(json!({ "id": doc, "partner": d["partner"], "reason": m })),
                    }
                }
                json!({ "count": n, "skipped": skipped })
            }
            "doc.status" => documents::set_status(c, co, id(p), st(p, "to"))?,
            "doc.unbook" => {
                if p["release"] == true { matching::release_all(c, co, id(p), &date_or_today(p))?; }
                documents::unbook(c, co, id(p))?
            }
            "doc.storno" => {
                if documents::load(c, co, id(p))?.invoice_id.is_some() {
                    return Err("Diese Rechnung hast du hier geschrieben. Storniere sie unter Rechnungen, dann entsteht auch die Stornorechnung.".into());
                }
                if p["release"] == true { matching::release_all(c, co, id(p), &date_or_today(p))?; }
                documents::storno_document(c, co, id(p), &date_or_today(p))?
            }
            "doc.unsettle" => { matching::release(c, co, p["entry_id"].as_i64().unwrap_or(0), &date_or_today(p))?; documents::get(c, co, id(p))? }
            "doc.page" => {
                let (data, mime): (Vec<u8>, String) = c.query_row("SELECT p.bytes, p.mime FROM pages p JOIN files f ON f.id=p.file_id WHERE p.file_id=? AND p.page=? AND f.company_id=?",
                    [p["file_id"].as_i64().unwrap_or(0), p["page"].as_i64().unwrap_or(0), co.id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(|_| "Seite nicht gefunden.".to_string())?;
                json!({ "mime": mime, "b64": B64.encode(data) })
            }
            "doc.file" => {
                let (name, data): (String, Vec<u8>) = c.query_row("SELECT name, bytes FROM files WHERE id=? AND company_id=?", [p["file_id"].as_i64().unwrap_or(0), co.id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(|_| "Datei nicht gefunden.".to_string())?;
                file(&name, &data)
            }

            "umstieg.recognize" => umstieg::recognize(&bytes(p)?, p)?,
            "umstieg.preview" => umstieg::preview(c, co, &bytes(p)?, p)?,
            "umstieg.list" => umstieg::list(c, co)?,
            "umstieg.undo" => umstieg::undo(c, co, id(p))?,

            "bank.list" => json!(matching::bank_accounts(c, co)?),
            "bank.save" => json!({ "id": matching::save_bank(c, co, p)? }),
            "tx.list" => matching::list(c, co, p)?,
            "tx.preview" => bank_import::preview(c, co, &bytes(p)?, serde_json::from_value(p["mapping"].clone()).ok())?,
            "tx.import" => bank_import::import(c, co, p["bank_id"].as_i64().unwrap_or(0), st(p, "name"), &bytes(p)?, serde_json::from_value(p["mapping"].clone()).ok())?,
            "tx.open" => json!(matching::open_cases(c, co)?),
            "tx.assign" => {
                let tx = matching::load(c, co, id(p))?;
                let parts: Vec<matching::Part> = p["parts"].as_array().into_iter().flatten()
                    .map(|x| matching::Part { document_id: x["document_id"].as_i64().unwrap_or(0), amount: x["amount"].as_i64().unwrap_or(0), skonto: x["skonto"].as_i64().unwrap_or(0) }).collect();
                let rest: Option<Split> = serde_json::from_value(p["rest"].clone()).ok();
                let reason = if st(p, "reason").is_empty() { "Von Hand zugeordnet" } else { st(p, "reason") };
                matching::assign_parts(c, co, &tx, &parts, rest, false, reason)?;
                Value::Null
            }
            "tx.book" => {
                let splits: Vec<Split> = serde_json::from_value(p["splits"].clone()).map_err(|_| "Bitte wähle ein Konto.".to_string())?;
                json!({ "learned": matching::book(c, co, &matching::load(c, co, id(p))?, &splits, st(p, "text"))? })
            }
            "tx.reset" => { matching::reset(c, co, &matching::load(c, co, id(p))?, &date_or_today(p))?; Value::Null }
            "tx.match" => json!({ "count": matching::auto_match(c, co)?.len() }),
            "tx.openitems" => json!(matching::open_items(c, co)?.iter().filter(|o| o.booked).map(|o| json!({ "id": o.id, "direction": if o.outgoing { "ausgang" } else { "eingang" }, "partner": o.partner, "number": o.number, "date": o.date, "open": o.open })).collect::<Vec<_>>()),

            "accounts" => ws::accounts(c, co)?,
            "account.add" => { ws::add_account(c, co, p)?; Value::Null }
            "journal" => ws::journal(c, co, p)?,
            "entry.get" => ws::entry(c, co, id(p))?,
            "entry.manual" => json!({ "id": ws::manual(c, co, p)? }),
            "entry.storno" => { ws::storno(c, co, id(p), &date_or_today(p))?; Value::Null }
            "lock.preview" => ws::lock_preview(c, co, st(p, "until"))?,
            "lock" => json!({ "count": ws::lock(c, co, st(p, "until"))? }),

            "assets" => ws::assets(c, co, p["year"].as_i64().unwrap_or(0))?,
            "asset.save" => { ws::save_asset(c, co, p)?; Value::Null }
            "asset.depreciate" => json!({ "count": ws::book_depreciation(c, co, p["year"].as_i64().unwrap_or(0))? }),

            "report" => json!(reports::build(c, co, p)?),
            "report.pdf" => {
                let r = reports::build(c, co, p)?;
                let day = if r.from == r.to { r.to.clone() } else { format!("{}_{}", r.from, r.to) };
                file(&format!("{} {day}.pdf", r.title.replace(['(', ')', '/'], "")), &pdf::report(co, &r))
            }
            "datev.preview" => datev::describe(&datev::build(c, co, st(p, "from"), st(p, "to"), p["locked_only"] == true)?, st(p, "from"), st(p, "to")),
            "datev.export" => {
                let b = datev::build(c, co, st(p, "from"), st(p, "to"), p["locked_only"] == true)?;
                if b.records.is_empty() {
                    return Err("In diesem Zeitraum gibt es keine Buchungen für den Export.".into());
                }
                if !b.checked {
                    return Err("Die Datei passt nicht zum Journal und wurde deshalb nicht erstellt. Die Abweichung steht in den Hinweisen.".into());
                }
                file(&b.file_name, &datev::encode(&b.csv))
            }
            "buchungsliste.preview" => buchungsliste::describe(&buchungsliste::build(c, co, st(p, "from"), st(p, "to"), p["locked_only"] == true)?, st(p, "from"), st(p, "to")),
            "buchungsliste.export" => {
                let l = buchungsliste::build(c, co, st(p, "from"), st(p, "to"), p["locked_only"] == true)?;
                if l.rows.is_empty() {
                    return Err("In diesem Zeitraum gibt es keine Buchungen für den Export.".into());
                }
                if !l.checked {
                    return Err("Die Datei passt nicht zum Journal und wurde deshalb nicht erstellt. Die Abweichung steht in den Hinweisen.".into());
                }
                if st(p, "format") == "xlsx" { file(&format!("{}.xlsx", l.file_name), &buchungsliste::xlsx(&l)?) } else { file(&format!("{}.csv", l.file_name), &buchungsliste::csv(&l)) }
            }
            "export.record" => {
                db::exec(c, "INSERT INTO exports(company_id, kind, name, detail, created) VALUES(?,?,?,?,?)", params_of(&[&co.id, &st(p, "kind"), &st(p, "name"), &st(p, "detail"), &db::now()]))?;
                db::audit(c, co.id, "exportiert", "export", c.last_insert_rowid(), &format!("{} gesichert: {}", st(p, "kind"), st(p, "name")), Value::Null)?;
                Value::Null
            }
            "export.list" => json!(db::rows(c, "SELECT * FROM exports WHERE company_id=? ORDER BY id DESC LIMIT 30", params_of(&[&co.id]))?),

            "doc.giro" => girocode::for_document(c, co, id(p))?,
            "inbox.set" => {
                let dir = st(p, "path");
                if !dir.is_empty() && !Path::new(dir).is_dir() {
                    return Err("Den Ordner gibt es nicht.".into());
                }
                db::exec(c, "INSERT INTO settings(key, value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params_of(&[&format!("inbox:{}", co.id), &dir]))?;
                Value::Null
            }
            "recurring.list" => recurring::list(c, co)?,
            "recurring.save" => json!({ "id": recurring::save(c, co, p)? }),
            "recurring.active" => { recurring::set_active(c, co, id(p), p["active"] == true)?; Value::Null }
            "recurring.delete" => { recurring::delete(c, co, id(p))?; Value::Null }
            "recurring.run" => recurring::run(c, co, self.rec.as_ref(), &db::today())?,
            "sepa.list" => sepa::payable(c, co)?,
            "sepa.create" => { let (n, b) = sepa::build(c, co, p)?; file(&n, &b) }
            "sepa.discard" => { sepa::discard(c, co, id(p))?; Value::Null }
            "plan" => planning::forecast(c, co, p["months"].as_i64().unwrap_or(6))?,
            "plan.save" => json!({ "id": planning::save_item(c, co, p)? }),
            "plan.delete" => { planning::delete_item(c, co, id(p))?; Value::Null }
            "cash.list" => cash::list(c, co, st(p, "from"), st(p, "to"))?,
            "cash.book" => json!({ "id": cash::book(c, co, p)? }),
            "cash.count" => cash::count(c, co, p)?,
            "closing" => closing::check(c, co, st(p, "month"))?,

            "mcp.status" => mcp::status(c, co)?,
            "mcp.rechte" => { mcp::set_rights(c, co, p["read"].as_bool(), p["propose"].as_bool())?; Value::Null }
            "mcp.protokoll" => mcp::log_list(c, co, p["before"].as_i64().unwrap_or(i64::MAX))?,
            "ki.status" => ki::status(c, co)?,
            "ki.waehlen" => { ki::waehlen(c, p)?; Value::Null }
            "ki.zustimmung" => { ki::zustimmen(c, co, p)?; Value::Null }
            "ki.vorschau" => ki::vorschau(c, co, p)?,
            "vorschlag.list" => vorschlag::list(c, co, p["open"] == true)?,
            "vorschlag.annehmen" => vorschlag::accept(c, co, p)?,
            "vorschlag.ablehnen" => vorschlag::reject(c, co, p)?,
            "vorschlag.zurueck" => vorschlag::undo(c, co, p)?,
            "vorschlag.eintragen" => vorschlag::into_document(c, co, id(p))?,
            "vorschlag.tabelle" => { let (name, art, data) = vorschlag::table(c, co, id(p))?; let mut f = file(&name, &data); f["art"] = json!(art); f }

            "contact.list" => ws::contacts(c, co, st(p, "q"))?,
            "contact.save" => json!({ "id": ws::save_contact(c, co, p)? }),
            "rule.list" => ws::rules(c, co)?,
            "rule.toggle" => { ws::toggle_rule(c, co, id(p), p["active"] == true)?; Value::Null }

            "invoice.list" => invoices::list(c, co)?,
            "invoice.get" => invoices::get(c, co, id(p))?,
            "invoice.save" => json!({ "id": invoices::save(c, co, p)? }),
            "invoice.check" => json!(invoices::check(c, co, id(p))?),
            "invoice.issue" => invoices::issue_with(c, co, self.rec.as_ref(), id(p), &serde_json::from_value::<Vec<String>>(p["bestaetigt"].clone()).unwrap_or_default())?,
            "invoice.cancel" => invoices::cancel(c, co, self.rec.as_ref(), id(p), &date_or_today(p))?,
            "invoice.duplicate" => json!({ "id": invoices::duplicate(c, co, id(p), if st(p, "kind") == "angebot" { "angebot" } else { "rechnung" })? }),
            "invoice.delete" => { invoices::delete_draft(c, co, id(p))?; Value::Null }
            "invoice.zins" => invoices::interest(c, co, id(p))?,
            "invoice.dun" => {
                let (n, b, missing) = invoices::dun(c, co, id(p), &serde_json::from_value(p.clone()).map_err(|_| "Diese Gebühr ist kein sinnvoller Betrag.".to_string())?)?;
                let mut f = file(&n, &b);
                f["fehlt"] = json!(missing);
                f
            }
            "invoice.pdf" => {
                let v = invoices::get(c, co, id(p))?;
                let n = st(&v, "number");
                file(&format!("{}.pdf", if n.is_empty() { "Entwurf" } else { n }), &invoices::pdf_bytes(c, co, id(p))?)
            }
            "invoice.xml" => { let (n, b) = einvoice::file(c, co, id(p))?; file(&n, &b) }
            "invoice.preview" => {
                let an = self.rec.analyze(&invoices::pdf_bytes(c, co, id(p))?, "application/pdf")?;
                json!(an.pages.iter().map(|x| json!({ "mime": x.mime, "width": x.width, "height": x.height, "b64": B64.encode(&x.bytes) })).collect::<Vec<_>>())
            }
            _ => return Err(format!("Unbekannter Aufruf „{method}“.")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Nie;
    impl Recognizer for Nie {
        fn analyze(&self, _: &[u8], _: &str) -> Res<crate::extract::Analysis> {
            Err("Hier wird nichts erkannt.".into())
        }
    }

    #[test]
    fn programmfehler_bricht_nur_einen_vorgang_ab() {
        let app = App::open(None, Box::new(Nie)).unwrap();
        let set = |k: &str| app.call("setting.set", &json!({ "key": k, "value": "1" }));
        set("vorher").unwrap();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            app.with(|c| -> Res<()> {
                db::exec(c, "INSERT INTO settings(key, value) VALUES('halb', '1')", &[])?;
                panic!("absichtlich")
            })
        }));
        assert!(r.is_err());
        set("nachher").unwrap();
        let s = app.call("bootstrap", &json!({})).unwrap()["settings"].clone();
        assert!(s["vorher"] == "1" && s["nachher"] == "1" && s["halb"].is_null(), "{s}");
    }
}
