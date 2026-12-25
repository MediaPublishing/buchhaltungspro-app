//! Verschlüsselte Sicherung in einen Ordner deiner Wahl, zum Beispiel iCloud Drive oder eine externe Platte.
//! Verschlüsselt wird auf diesem Rechner, bevor die Datei den Zielordner erreicht. Der Cloud-Anbieter sieht nur Größe und Zeitpunkt.
//!
//! Aufbau einer Datei: Kennung, Länge des Kopfs, Kopf als JSON, verschlüsselter Inhalt. Kennung und Kopf sind gegen Änderungen gesichert.
//! Schlüssel: Argon2id aus dem Kennwort. Inhalt: XChaCha20-Poly1305.
use crate::{
    db::{self, Res},
    pdf::{self, Letter},
};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    XChaCha20Poly1305, XNonce,
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const MAGIC: &[u8] = b"BPSICHERUNG1\n";
pub const FOLDER: &str = "Buchhaltungspro Sicherungen";
pub const EXT: &str = "bpsicherung";
/// Buchstaben und Ziffern, die sich beim Abschreiben nicht verwechseln lassen
const CODE: &[u8] = b"ABCDEFGHJKMNPQRSTVWXYZ23456789";
const CODE_LEN: usize = 28;

#[derive(Clone, Serialize, Deserialize)]
struct Kdf {
    m: u32,
    t: u32,
    p: u32,
    salt: String,
}

#[derive(Serialize, Deserialize)]
struct Header {
    v: u32,
    created: String,
    app: String,
    kdf: Kdf,
    nonce: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct Target {
    path: String,
    #[serde(default)]
    last_ok: String,
    #[serde(default)]
    last_file: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    error: String,
}

/// Liegt neben der Datenbank und nur für dieses Benutzerkonto lesbar. In der Datenbank stünde der Schlüssel auch in unverschlüsselten Kopien.
#[derive(Clone, Serialize, Deserialize)]
struct Config {
    id: String,
    kdf: Kdf,
    key: String,
    targets: Vec<Target>,
    #[serde(default)]
    last_hash: String,
    #[serde(default)]
    last_check: String,
    #[serde(default)]
    probed: String,
}

fn random<const N: usize>() -> Res<[u8; N]> {
    let mut b = [0; N];
    getrandom::fill(&mut b).map_err(|_| "Das System liefert gerade keine Zufallszahlen.".to_string())?;
    Ok(b)
}
fn sha(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// Erzeugter Code in Vierergruppen
pub fn new_code() -> Res<String> {
    let mut out = String::new();
    while out.len() < CODE_LEN {
        for b in random::<32>()? {
            // Werte oberhalb des letzten vollen Vielfachen verwerfen, sonst kämen manche Zeichen häufiger vor
            if (b as usize) < 256 / CODE.len() * CODE.len() && out.len() < CODE_LEN {
                out.push(CODE[b as usize % CODE.len()] as char);
            }
        }
    }
    Ok(out.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).to_string()).collect::<Vec<_>>().join("-"))
}

/// Ein abgetippter Code gilt auch klein geschrieben und ohne Striche. Eigene Kennwörter bleiben, wie sie sind.
fn canonical(pass: &str) -> String {
    let bare: String = pass.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_uppercase();
    if bare.len() == CODE_LEN && bare.bytes().all(|b| CODE.contains(&b)) { bare } else { pass.trim().to_string() }
}

fn derive(pass: &str, k: &Kdf) -> Res<[u8; 32]> {
    // Grenzen, damit eine manipulierte Datei den Rechner nicht lahmlegt
    if k.m > 1 << 20 || k.t > 12 || k.p > 8 {
        return Err("Diese Sicherung hat unzulässige Einstellungen und wird nicht geöffnet.".into());
    }
    let salt = B64.decode(&k.salt).map_err(db::e)?;
    let mut key = [0; 32];
    let p = Params::new(k.m, k.t, k.p, Some(32)).map_err(db::e)?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, p).hash_password_into(canonical(pass).as_bytes(), &salt, &mut key).map_err(db::e)?;
    Ok(key)
}

fn seal(plain: &[u8], key: &[u8; 32], kdf: &Kdf) -> Res<Vec<u8>> {
    let nonce = random::<24>()?;
    let head = serde_json::to_vec(&Header { v: 1, created: db::now(), app: env!("CARGO_PKG_VERSION").into(), kdf: kdf.clone(), nonce: B64.encode(nonce) }).map_err(db::e)?;
    let mut out = MAGIC.to_vec();
    out.extend((head.len() as u32).to_le_bytes());
    out.extend(head);
    let body = XChaCha20Poly1305::new(key.into()).encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad: &out }).map_err(|_| "Die Sicherung ließ sich nicht verschlüsseln.".to_string())?;
    out.extend(body);
    Ok(out)
}

fn split(data: &[u8]) -> Res<(Header, usize)> {
    let bad = || "Diese Datei ist keine verschlüsselte Sicherung von Buchhaltungspro.".to_string();
    let rest = data.strip_prefix(MAGIC).ok_or_else(bad)?;
    let len = u32::from_le_bytes(rest.get(..4).ok_or_else(bad)?.try_into().map_err(|_| bad())?) as usize;
    let head: Header = serde_json::from_slice(rest.get(4..4usize.saturating_add(len)).ok_or_else(bad)?).map_err(|_| bad())?;
    if head.v != 1 {
        return Err("Diese Sicherung stammt aus einer neueren Version von Buchhaltungspro.".into());
    }
    Ok((head, MAGIC.len() + 4 + len))
}

fn unseal(data: &[u8], key: &[u8; 32]) -> Res<Vec<u8>> {
    let (h, at) = split(data)?;
    let nonce = B64.decode(&h.nonce).ok().filter(|n| n.len() == 24).ok_or("Diese Sicherung ist beschädigt.")?;
    XChaCha20Poly1305::new(key.into())
        .decrypt(XNonce::from_slice(&nonce), Payload { msg: &data[at..], aad: &data[..at] })
        .map_err(|_| "Das Kennwort passt nicht zu dieser Sicherung, oder die Datei ist beschädigt.".to_string())
}

pub fn is_vault(path: &Path) -> bool {
    use std::io::Read;
    let mut b = vec![0; MAGIC.len()];
    fs::File::open(path).and_then(|mut f| f.read_exact(&mut b)).is_ok() && b == MAGIC
}
pub fn created(path: &Path) -> String {
    fs::read(path).ok().and_then(|d| split(&d).ok()).map(|x| x.0.created).unwrap_or_default()
}

/// Entschlüsselt in eine Datei, die nur dieses Benutzerkonto lesen darf. Der Aufrufer löscht sie wieder.
pub fn unpack(path: &Path, pass: &str, dir: &Path) -> Res<Temp> {
    let data = fs::read(path).map_err(|e| format!("Die Sicherung lässt sich nicht lesen: {e}"))?;
    let (h, _) = split(&data)?;
    let plain = unseal(&data, &derive(pass, &h.kdf)?)?;
    let t = Temp::new(dir)?;
    write_private(&t.0, &plain)?;
    Ok(t)
}

/// Zwischendatei, die auch bei Fehlern wieder verschwindet
pub struct Temp(pub PathBuf);
impl Temp {
    pub fn new(dir: &Path) -> Res<Temp> {
        let r = random::<8>()?;
        Ok(Temp(dir.join(format!(".zwischen-{}.sqlite", r.iter().map(|b| format!("{b:02x}")).collect::<String>()))))
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn write_private(path: &Path, data: &[u8]) -> Res<()> {
    let mut o = fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(path).map_err(|e| format!("Schreiben fehlgeschlagen: {e}"))?;
    f.write_all(data).and_then(|_| f.sync_all()).map_err(|e| format!("Schreiben fehlgeschlagen: {e}"))
}

fn config_path(dir: &Path) -> PathBuf {
    dir.join("sicherung.json")
}
fn load(dir: &Path) -> Option<Config> {
    serde_json::from_slice(&fs::read(config_path(dir)).ok()?).ok()
}
fn store(dir: &Path, c: &Config) -> Res<()> {
    let tmp = dir.join("sicherung.json.neu");
    write_private(&tmp, &serde_json::to_vec_pretty(c).map_err(db::e)?)?;
    fs::rename(&tmp, config_path(dir)).map_err(db::e)
}

/// Ordner von Cloud-Diensten, die auf diesem Rechner eingerichtet sind
pub fn detect(home: &Path) -> Vec<Value> {
    let mut out = vec![];
    let icloud = home.join("Library/Mobile Documents/com~apple~CloudDocs");
    if icloud.is_dir() {
        out.push(json!({ "name": "iCloud Drive", "path": icloud.display().to_string() }));
    }
    let mut more: Vec<PathBuf> = fs::read_dir(home.join("Library/CloudStorage")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    more.extend(["iCloudDrive", "OneDrive","Dropbox", "Nextcloud", "HiDrive"].iter().map(|n| home.join(n)).filter(|p| p.is_dir() && !p.is_symlink()));
    more.sort();
    for p in more {
        let raw = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if raw.starts_with('.') {
            continue;
        }
        // Google Drive legt nur in „Meine Ablage“ Dateien an
        let inner = ["Meine Ablage", "My Drive"].iter().map(|n| p.join(n)).find(|x| x.is_dir());
        let name = raw.split(['-', '@']).next().unwrap_or(&raw).replace("GoogleDrive", "Google Drive").replace("iCloudDrive", "iCloud Drive");
        out.push(json!({ "name": name, "path": inner.unwrap_or(p).display().to_string() }));
    }
    out
}

fn place(path: &str) -> &'static str {
    let p = path.to_lowercase();
    if p.contains("com~apple~clouddocs") { "iCloud Drive" } else if p.contains("googledrive") { "Google Drive" } else if p.contains("dropbox") { "Dropbox" } else if p.contains("onedrive") { "OneDrive" } else if p.contains("nextcloud") { "Nextcloud" } else if p.contains("hidrive") { "HiDrive" } else if p.starts_with("/volumes/") { "Externes Laufwerk" } else { "Ordner" }
}

pub fn status(dir: &Path) -> Value {
    let Some(c) = load(dir) else { return json!({ "active": false }) };
    let targets: Vec<Value> = c.targets.iter().map(|t| {
        json!({ "path": t.path, "name": place(&t.path), "last_ok": t.last_ok, "last_file": t.last_file, "size": t.size, "error": t.error, "count": own_files(&c.id, &Path::new(&t.path).join(FOLDER)).len() })
    }).collect();
    let last = c.targets.iter().map(|t| t.last_ok.clone()).max().unwrap_or_default();
    json!({ "active": true, "targets": targets, "last_ok": last, "last_check": c.last_check, "probed": c.probed })
}

fn check_target(path: &str, dir: &Path) -> Res<()> {
    let p = Path::new(path);
    if !p.is_absolute() || !p.is_dir() {
        return Err(format!("Den Ordner „{path}“ gibt es nicht."));
    }
    if fs::canonicalize(p).ok().zip(fs::canonicalize(dir).ok()).is_some_and(|(a, b)| a == b) {
        return Err("Bitte wähle einen anderen Ort als den Datenordner der App. Sonst wäre beides zusammen weg.".into());
    }
    Ok(())
}

/// Richtet die Sicherung ein oder vergibt ein neues Kennwort.
pub fn setup(dir: &Path, pass: &str, targets: &[String]) -> Res<()> {
    if canonical(pass).chars().count() < 12 {
        return Err("Das Kennwort braucht mindestens 12 Zeichen. Am sichersten ist der erzeugte Code.".into());
    }
    let kdf = Kdf { m: 65536, t: 3, p: 1, salt: B64.encode(random::<16>()?) };
    let key = derive(pass, &kdf)?;
    let old = load(dir);
    let id = old.as_ref().map(|c| c.id.clone()).unwrap_or(random::<3>()?.iter().map(|b| format!("{b:02x}")).collect());
    let mut c = Config { id, kdf, key: B64.encode(key), targets: vec![], last_hash: String::new(), last_check: String::new(), probed: String::new() };
    merge(&mut c, old.map(|o| o.targets).unwrap_or_default(), targets, dir)?;
    store(dir, &c)
}

fn merge(c: &mut Config, old: Vec<Target>, targets: &[String], dir: &Path) -> Res<()> {
    let mut seen = HashSet::new();
    let list: Vec<&String> = targets.iter().filter(|t| seen.insert(t.as_str())).collect();
    if list.is_empty() || list.len() > 3 {
        return Err("Wähle einen bis drei Orte für die Sicherung.".into());
    }
    c.targets = vec![];
    for t in list {
        check_target(t, dir)?;
        c.targets.push(old.iter().find(|o| o.path == *t).cloned().unwrap_or(Target { path: t.clone(), last_ok: String::new(), last_file: String::new(), size: 0, error: String::new() }));
    }
    c.last_hash.clear();
    Ok(())
}

/// Andere Orte, gleiches Kennwort
pub fn set_targets(dir: &Path, targets: &[String]) -> Res<()> {
    let mut c = load(dir).ok_or("Die Sicherung ist noch nicht eingerichtet.")?;
    let old = c.targets.clone();
    merge(&mut c, old, targets, dir)?;
    store(dir, &c)
}

/// Schaltet ab. Vorhandene Sicherungen bleiben liegen.
pub fn off(dir: &Path) -> Res<()> {
    fs::remove_file(config_path(dir)).map_err(|_| "Die Sicherung ist nicht eingerichtet.".into())
}

/// Eigene Dateien dieses Rechners, neueste zuerst. Andere Dateien im Ordner fasst die App nicht an.
fn own_files(id: &str, folder: &Path) -> Vec<String> {
    let (head, tail) = ("Buchhaltungspro ", format!(" {id}.{EXT}"));
    let mut v: Vec<String> = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.strip_prefix(head).and_then(|r| r.strip_suffix(tail.as_str())).is_some_and(|d| d.len() == 19 && db::valid_date(d.get(..10).unwrap_or("")))).collect();
    v.sort_by(|a, b| b.cmp(a));
    v
}

/// Behält die neuesten 5, dazu je eine von 14 Tagen, 12 Monaten und 10 Jahren.
fn keep(files: &[String]) -> HashSet<String> {
    let mut out: HashSet<String> = files.iter().take(5).cloned().collect();
    for (len, max) in [(10, 14), (7, 12), (4, 10)] {
        let mut seen = HashSet::new();
        for f in files {
            let Some(k) = f.get(16..16 + len) else { continue };
            if seen.len() == max && !seen.contains(k) {
                break;
            }
            if seen.insert(k.to_string()) {
                out.insert(f.clone());
            }
        }
    }
    out
}

fn deliver(c: &Config, key: &[u8; 32], sealed: &[u8], hash: &str, target: &Path, stamp: &str) -> Res<String> {
    if !target.is_dir() {
        return Err("Der Ordner ist gerade nicht erreichbar. Ist das Laufwerk angeschlossen oder der Cloud-Dienst gestartet?".into());
    }
    let folder = target.join(FOLDER);
    fs::create_dir_all(&folder).map_err(|e| format!("Der Zielordner lässt sich nicht anlegen: {e}"))?;
    let name = format!("Buchhaltungspro {stamp} {}.{EXT}", c.id);
    let tmp = folder.join(format!(".{name}.teil"));
    let r = write_private(&tmp, sealed).and_then(|_| fs::rename(&tmp, folder.join(&name)).map_err(|e| format!("Die Sicherung ließ sich nicht ablegen: {e}")));
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r?;
    // Erst wenn die abgelegte Datei sich wieder öffnen lässt, gilt die Sicherung
    let back = fs::read(folder.join(&name)).map_err(|e| format!("Die Sicherung lässt sich nicht zurücklesen: {e}"))?;
    if sha(&unseal(&back, key)?) != hash {
        return Err("Die abgelegte Sicherung stimmt nicht mit den Daten überein.".into());
    }
    let files = own_files(&c.id, &folder);
    let keep = keep(&files);
    for f in files.iter().filter(|f| !keep.contains(*f)) {
        let _ = fs::remove_file(folder.join(f));
    }
    Ok(name)
}

/// Sichert in alle Ziele. Ohne `force` nur, wenn sich seit der letzten Sicherung etwas geändert hat.
/// `snapshot` schreibt eine vollständige Kopie der Datenbank in die genannte Datei.
pub fn run(dir: &Path, force: bool, snapshot: impl FnOnce(&Path) -> Res<()>) -> Res<Value> {
    let Some(mut c) = load(dir) else { return Err("Die Sicherung ist noch nicht eingerichtet.".into()) };
    let tmp = Temp::new(dir)?;
    write_private(&tmp.0, b"")?;
    snapshot(&tmp.0)?;
    let plain = fs::read(&tmp.0).map_err(db::e)?;
    drop(tmp);
    let hash = sha(&plain);
    c.last_check = db::now();
    let complete = c.targets.iter().all(|t| t.error.is_empty() && !t.last_ok.is_empty());
    if !force && complete && hash == c.last_hash {
        store(dir, &c)?;
        return Ok(json!({ "saved": 0, "unchanged": true }));
    }
    let key: [u8; 32] = B64.decode(&c.key).ok().and_then(|k| k.try_into().ok()).ok_or("Die Einstellungen der Sicherung sind beschädigt. Richte sie neu ein.")?;
    let sealed = seal(&plain, &key, &c.kdf)?;
    let stamp = chrono::Local::now().format("%Y-%m-%d %H-%M-%S").to_string();
    let snap = c.clone();
    let mut saved = 0;
    for t in &mut c.targets {
        match deliver(&snap, &key, &sealed, &hash, Path::new(&t.path), &stamp) {
            Ok(name) => {
                saved += 1;
                (t.last_ok, t.last_file, t.size, t.error) = (db::now(), name, sealed.len() as u64, String::new());
            }
            Err(m) => t.error = m,
        }
    }
    if saved > 0 {
        c.last_hash = hash;
    }
    store(dir, &c)?;
    let errors: Vec<String> = c.targets.iter().filter(|t| !t.error.is_empty()).map(|t| format!("{}: {}", place(&t.path), t.error)).collect();
    if saved == 0 {
        return Err(errors.join(" "));
    }
    Ok(json!({ "saved": saved, "errors": errors }))
}

/// Ist es Zeit für die nächste automatische Sicherung? Große Datenbanken laufen seltener, damit der Cloud-Ordner nicht ständig lädt.
pub fn due(dir: &Path, database: &Path) -> bool {
    let Some(c) = load(dir) else { return false };
    let size = fs::metadata(database).map(|m| m.len()).unwrap_or(0);
    let wait = if size > 50_000_000 { 60 } else { 15 };
    chrono::NaiveDateTime::parse_from_str(&c.last_check, "%Y-%m-%dT%H:%M:%S").map(|t| (chrono::Local::now().naive_local() - t).num_minutes().abs() >= wait).unwrap_or(true)
}

/// Öffnet die neueste Sicherung mit dem eingetippten Kennwort und zählt nach. Am Bestand ändert sich nichts.
pub fn probe(dir: &Path, pass: &str) -> Res<Value> {
    let mut c = load(dir).ok_or("Die Sicherung ist noch nicht eingerichtet.")?;
    let t = c.targets.iter().filter(|t| !t.last_file.is_empty()).max_by_key(|t| t.last_ok.clone()).ok_or("Es gibt noch keine Sicherung zum Prüfen.")?;
    let path = Path::new(&t.path).join(FOLDER).join(&t.last_file);
    let tmp = unpack(&path, pass, dir)?;
    let db: Connection = db::open_backup(&tmp.0)?;
    let n = |t: &str| db::int(&db, &format!("SELECT COUNT(*) FROM {t}"), &[]);
    let out = json!({ "file": t.last_file, "created": t.last_ok, "companies": n("companies")?, "documents": n("documents")?, "entries": n("entries")?, "transactions": n("transactions")? });
    c.probed = db::now();
    store(dir, &c)?;
    Ok(out)
}

/// Blatt zum Ausdrucken: Code, Ablageorte und die Schritte für den Ernstfall
pub fn sheet(dir: &Path, pass: &str) -> Res<Vec<u8>> {
    let c = load(dir).ok_or("Die Sicherung ist noch nicht eingerichtet.")?;
    if B64.encode(derive(pass, &c.kdf)?) != c.key {
        return Err("Das Kennwort passt nicht zur eingerichteten Sicherung.".into());
    }
    let mut facts = vec![("Erstellt am".to_string(), db::de(&db::today()))];
    facts.extend(c.targets.iter().map(|t| ("Ort".to_string(), place(&t.path).to_string())));
    Ok(pdf::letter(&Letter {
        name: "Buchhaltungspro".into(),
        title: "Notfallblatt für deine Sicherung".into(),
        facts,
        intro: format!("Dein Kennwort für die Sicherung:\n\n{}", pass.trim()),
        outro: format!("So kommst du wieder an deine Daten:\n\n1. Installiere Buchhaltungspro auf dem neuen Rechner und starte es.\n2. Wähle beim Start „Sicherung zurückspielen“.\n3. Öffne im Ordner „{FOLDER}“ die neueste Datei mit der Endung .{EXT}.\n4. Gib das Kennwort von diesem Blatt ein.\n\nBewahre das Blatt getrennt vom Rechner auf. Ohne Kennwort kann niemand die Sicherung öffnen, auch wir nicht."),
        ..Default::default()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fast() -> Kdf {
        Kdf { m: 64, t: 1, p: 1, salt: B64.encode([7; 16]) }
    }

    #[test]
    fn nur_mit_kennwort_und_unveraendert() {
        let k = derive("ein langes kennwort", &fast()).unwrap();
        let mut f = seal(b"geheim", &k, &fast()).unwrap();
        assert_eq!(unseal(&f, &k).unwrap(), b"geheim");
        assert!(!f.windows(6).any(|w| w == b"geheim"));
        assert!(unseal(&f, &derive("falsch", &fast()).unwrap()).is_err());
        // Ein geändertes Zeichen im Kopf oder im Inhalt fällt auf
        let last = f.len() - 1;
        f[last] ^= 1;
        assert!(unseal(&f, &k).is_err());
        f[last] ^= 1;
        let at = f.windows(7).position(|w| w == b"created").unwrap();
        f[at] = b'C';
        assert!(unseal(&f, &k).is_err());
        assert!(unseal(b"BPSICHERUNG1\n\xff\xff\xff\xff", &k).is_err());
    }

    #[test]
    fn code_laesst_sich_abtippen() {
        let c = new_code().unwrap();
        assert_eq!(c.len(), CODE_LEN + 6);
        assert_eq!(canonical(&c), canonical(&c.to_lowercase().replace('-', " ")));
        assert_eq!(canonical(" Mein-eigenes Kennwort "), "Mein-eigenes Kennwort");
        assert_ne!(c, new_code().unwrap());
    }

    #[test]
    fn aufbewahrung() {
        // Zwei Jahre lang jeden Tag drei Sicherungen
        let mut files = vec![];
        for d in 0..730 {
            for h in ["09", "13", "18"] {
                files.push(format!("Buchhaltungspro {} {h}-00-00 abcdef.{EXT}", db::add_days("2025-01-01", d)));
            }
        }
        files.sort_by(|a, b| b.cmp(a));
        let k = keep(&files);
        assert!(k.contains(&files[0]) && k.contains(&files[4]));
        assert!((20..=40).contains(&k.len()), "{}", k.len());
        assert!(k.iter().any(|f| f.contains(" 2025-")));
    }
}
