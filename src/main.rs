#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Schlanke Fensterhülle: reicht Aufrufe der Oberfläche an die Kernlogik weiter und sichert Dateien.
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use bp_core::{anbieter::Anbieter, api::App};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
};
use tauri::{Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

mod anmeldung;
mod erweiterung;
mod links;
mod mcp;
mod netz;
mod region;
mod tresor;
mod update;
#[cfg(target_os = "macos")]
mod snapshot;
#[cfg(target_os = "windows")]
#[path = "snapshot_win.rs"]
mod snapshot;

#[derive(Default, Clone)]
struct Args {
    screenshot: Option<PathBuf>,
    data_dir: Option<PathBuf>,
    view: String,
    theme: String,
    size: Option<(f64, f64)>,
    /// Nur in Entwicklungsfassungen: Skript, das die Oberfläche für Prüfungen bedient
    script: Option<PathBuf>,
    /// Prüfungen ohne Demo-Firma, also so, wie ein neuer Nutzer die App sieht
    fresh: bool,
    /// Region statt der des Rechners. Zählt nur in Prüfungen, damit sie überall dasselbe ergeben.
    region: String,
}

impl Args {
    /// Prüfungen erreichen weder AI-Anbieter noch den Schlüsselspeicher des Systems, und sie öffnen keinen Browser
    fn pruefung(&self) -> bool {
        self.screenshot.is_some() || self.script.is_some()
    }
}

/// Konten für die AI. In einer Prüfung ruft die App die Seite selbst ab, und nur bei einem nachgestellten Server auf diesem Rechner.
fn ki_konten(args: &Args) -> anmeldung::Konten {
    let pruefung = args.pruefung();
    let ordner = args.data_dir.clone().or_else(|| mcp::data_dir().filter(|_| !pruefung));
    let oeffner: Box<dyn Fn(&str) -> Result<(), String> + Send + Sync> = if pruefung {
        Box::new(|url| {
            let a = bp_core::anbieter::Anfrage { url: url.into(), kopf: vec![], inhalt: None, strom: false };
            std::thread::spawn(move || drop(bp_core::ki::Leitung::senden(&netz::Netz::neu(true), &a)));
            Ok(())
        })
    } else {
        Box::new(links::browser)
    };
    anmeldung::Konten::neu(tresor::Bund::neu(pruefung), netz::Netz::neu(pruefung), ordner, oeffner)
}

fn parse_args() -> Args {
    let mut a = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        match k.as_str() {
            "--screenshot" => a.screenshot = it.next().map(PathBuf::from),
            "--data-dir" => a.data_dir = it.next().map(PathBuf::from),
            "--view" => a.view = it.next().unwrap_or_default(),
            "--theme" => a.theme = it.next().unwrap_or_default(),
            "--size" => a.size = it.next().and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))),
            "--script" if cfg!(debug_assertions) => a.script = it.next().map(PathBuf::from),
            "--fresh" => a.fresh = true,
            "--region" => a.region = it.next().unwrap_or_default(),
            _ => {}
        }
    }
    a
}

struct Shell {
    app: OnceLock<Result<Arc<App>, String>>,
    args: Args,
    /// Sicherung, die der Mensch gerade im Dialog gewählt hat
    picked: Mutex<Option<PathBuf>>,
    /// Leitung und Konten für die AI in der App
    ki: Arc<(netz::Netz, anmeldung::Konten)>,
}

impl Shell {
    fn pruefung(&self) -> bool {
        self.args.pruefung()
    }

    fn app(&self) -> Result<Arc<App>, String> {
        self.app.get().cloned().unwrap_or_else(|| Err("Die Datenbank ist noch nicht bereit.".into()))
    }
}

fn data_dir(h: &tauri::AppHandle, args: &Args) -> Result<PathBuf, String> {
    match &args.data_dir {
        Some(d) => Ok(d.clone()),
        None => h.path().app_data_dir().map_err(|e| e.to_string()),
    }
}

/// Öffnet die Datenbank. Beim ersten Start fragt die Oberfläche, wie es losgeht. Nur Prüfungen bekommen die Demo-Firma sofort.
#[tauri::command]
async fn init(h: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let sh = h.state::<Shell>();
        sh.app
            .get_or_init(|| {
                // Prüfbilder entstehen im Speicher und berühren nie echte Daten.
                let path = if sh.args.screenshot.is_some() && sh.args.data_dir.is_none() {
                    None
                } else {
                    let dir = data_dir(&h, &sh.args)?;
                    std::fs::create_dir_all(&dir).map_err(|e| format!("Der Datenordner lässt sich nicht anlegen: {e}"))?;
                    watch_crashes(dir.clone());
                    Some(dir.join("buchhaltungspro.sqlite"))
                };
                let region = if sh.pruefung() { sh.args.region.clone() } else { region::lesen() };
                let app = App::open(path.as_deref(), Box::new(bp_recognition::SystemRecognizer))?.mit_region(&region);
                if sh.args.screenshot.is_some() && !sh.args.fresh {
                    app.seed_if_empty()?;
                }
                std::thread::spawn(|| {
                    let t = std::time::Instant::now();
                    bp_recognition::warm_up();
                    if cfg!(debug_assertions) {
                        println!("Texterkennung bereit nach {:.1} s", t.elapsed().as_secs_f32());
                    }
                });
                let app = Arc::new(app);
                if sh.args.screenshot.is_none() {
                    background(h.clone(), app.clone());
                }
                Ok(app)
            })
            .clone()
            .map(|_| ())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Belegordner, wiederkehrende Rechnungen und Sicherung laufen nebenher, solange die App offen ist.
fn background(h: tauri::AppHandle, app: Arc<App>) {
    std::thread::spawn(move || {
        // Der Start gehört der Oberfläche
        std::thread::sleep(std::time::Duration::from_secs(20));
        let tell = || {
            if let Some(w) = h.get_webview_window("main") {
                let _ = w.eval("window.dispatchEvent(new Event('bp-changed'))");
            }
        };
        loop {
            if app.housekeeping().unwrap_or(false) {
                tell();
            }
            if app.vault_due() {
                // Fehler stehen je Ziel in den Einstellungen der Sicherung und erscheinen in der Oberfläche
                let _ = app.vault_run(false);
            }
            // Was die eigene AI-App übergibt, erscheint nach wenigen Sekunden
            let mut seen = app.outside();
            for _ in 0..12 {
                std::thread::sleep(std::time::Duration::from_secs(5));
                let now = app.outside();
                if now != seen {
                    seen = now;
                    tell();
                }
            }
        }
    });
}

#[tauri::command]
async fn api(sh: State<'_, Shell>, method: String, params: Value) -> Result<Value, String> {
    let app = sh.app()?;
    // Eine Panik bricht nur diesen einen Aufruf ab, seine Änderungen werden zurückgerollt
    tauri::async_runtime::spawn_blocking(move || app.call(&method, &params)).await.map_err(|_| "Programmfehler: Dieser Schritt hat nicht geklappt. Deine Daten sind unverändert.".to_string())?
}

#[derive(Deserialize)]
struct OutFile {
    name: String,
    b64: String,
}

fn safe_name(n: &str) -> String {
    let name = n.replace(['/', '\\', ':'], "-");
    // „..“ würde den gewählten Ordner verlassen
    if name.trim_matches(['.', ' ']).is_empty() { "Export".into() } else { name }
}

/// Fragt nach dem Speicherort. Ohne Auswahl passiert nichts.
#[tauri::command]
async fn save_file(h: tauri::AppHandle, sh: State<'_, Shell>, file: OutFile) -> Result<Option<String>, String> {
    let data = B64.decode(&file.b64).map_err(|e| e.to_string())?;
    let name = safe_name(&file.name);
    // Automatische Prüfungen speichern ohne Dialog in den Prüfordner
    let path = match (&sh.args.script, &sh.args.data_dir) {
        (Some(_), Some(d)) => Some(d.join(&name)),
        _ => tauri::async_runtime::spawn_blocking(move || h.dialog().file().set_file_name(name).blocking_save_file()).await.map_err(|e| e.to_string())?.and_then(|p| p.into_path().ok()),
    };
    let Some(path) = path else { return Ok(None) };
    std::fs::write(&path, data).map_err(|e| format!("Speichern fehlgeschlagen: {e}"))?;
    Ok(Some(path.display().to_string()))
}

/// Mehrere Dateien in einen gewählten Ordner legen.
#[tauri::command]
async fn save_folder(h: tauri::AppHandle, sh: State<'_, Shell>, folder: String, files: Vec<OutFile>) -> Result<Option<String>, String> {
    let base = match (&sh.args.script, &sh.args.data_dir) {
        (Some(_), Some(d)) => Some(d.clone()),
        _ => tauri::async_runtime::spawn_blocking(move || h.dialog().file().blocking_pick_folder()).await.map_err(|e| e.to_string())?.and_then(|p| p.into_path().ok()),
    };
    let Some(base) = base else { return Ok(None) };
    let dir = base.join(safe_name(&folder));
    std::fs::create_dir_all(&dir).map_err(|e| format!("Speichern fehlgeschlagen: {e}"))?;
    for f in files {
        let data = B64.decode(&f.b64).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(safe_name(&f.name)), data).map_err(|e| format!("Speichern fehlgeschlagen: {e}"))?;
    }
    Ok(Some(dir.display().to_string()))
}

/// Lässt einen Ordner wählen, für Sicherung oder Belegordner.
#[tauri::command]
async fn pick_folder(h: tauri::AppHandle, sh: State<'_, Shell>) -> Result<Option<String>, String> {
    if let (Some(_), Some(d)) = (&sh.args.script, &sh.args.data_dir) {
        let d = d.join("Gewählter Ordner");
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        return Ok(Some(d.display().to_string()));
    }
    let p = tauri::async_runtime::spawn_blocking(move || h.dialog().file().blocking_pick_folder()).await.map_err(|e| e.to_string())?;
    Ok(p.and_then(|p| p.into_path().ok()).map(|p| p.display().to_string()))
}

/// Lässt eine Sicherung wählen und sagt, ob sie ein Kennwort braucht. Zurückgespielt wird erst mit `restore`.
#[tauri::command]
async fn pick_backup(h: tauri::AppHandle, sh: State<'_, Shell>, path: Option<String>) -> Result<Option<Value>, String> {
    // Einen fertigen Pfad nehmen nur automatische Prüfungen an, sonst wählt immer der Mensch
    let auto = path.filter(|_| sh.args.script.is_some()).map(PathBuf::from);
    let path = match auto {
        Some(p) => Some(p),
        None => tauri::async_runtime::spawn_blocking(move || h.dialog().file().add_filter("Sicherung", &["bpsicherung", "sqlite"]).blocking_pick_file()).await.map_err(|e| e.to_string())?.and_then(|p| p.into_path().ok()),
    };
    let Some(path) = path else { return Ok(None) };
    let out = json!({ "name": path.file_name().map(|n| n.to_string_lossy().to_string()), "encrypted": bp_core::vault::is_vault(&path), "created": bp_core::vault::created(&path) });
    *sh.picked.lock().map_err(|e| e.to_string())? = Some(path);
    Ok(Some(out))
}

#[tauri::command]
async fn backup(h: tauri::AppHandle, sh: State<'_, Shell>) -> Result<Option<String>, String> {
    let app = sh.app()?;
    let name = format!("Buchhaltungspro-Sicherung-{}.sqlite", chrono::Local::now().format("%Y-%m-%d-%H%M"));
    let auto = match (&sh.args.script, &sh.args.data_dir) { (Some(_), Some(d)) => Some(d.join(&name)), _ => None };
    tauri::async_runtime::spawn_blocking(move || {
        let path = auto.or_else(|| h.dialog().file().set_file_name(name).blocking_save_file().and_then(|p| p.into_path().ok()));
        let Some(path) = path else { return Ok(None) };
        app.backup(&path)?;
        Ok(Some(path.display().to_string()))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Spielt die gewählte Sicherung zurück und meldet, wo der bisherige Stand liegt.
#[tauri::command]
async fn restore(sh: State<'_, Shell>, pass: String) -> Result<String, String> {
    let app = sh.app()?;
    let path = sh.picked.lock().map_err(|e| e.to_string())?.clone().ok_or("Bitte wähle zuerst eine Sicherung.")?;
    let old = tauri::async_runtime::spawn_blocking(move || app.restore_any(&path, &pass)).await.map_err(|e| e.to_string())??;
    *sh.picked.lock().map_err(|e| e.to_string())? = None;
    Ok(old.map(|p| p.display().to_string()).unwrap_or_default())
}

/// Zeigt eine gerade gesicherte Datei oder den Datenordner im Finder oder Explorer.
#[tauri::command]
fn reveal(h: tauri::AppHandle, sh: State<'_, Shell>, path: Option<String>) -> Result<(), String> {
    let p = match path {
        Some(p) => PathBuf::from(p),
        None => data_dir(&h, &sh.args)?.join("buchhaltungspro.sqlite"),
    };
    if !p.exists() {
        return Err("Die Datei gibt es nicht mehr an diesem Ort.".into());
    }
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("/usr/bin/open").arg("-R").arg(&p).spawn();
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("explorer").arg("/select,").arg(&p).spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let r = std::process::Command::new("xdg-open").arg(p.parent().unwrap_or(&p)).spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

/// Die Oberfläche meldet, dass die Ansicht vollständig steht.
#[tauri::command]
fn view_ready(w: tauri::WebviewWindow, sh: State<'_, Shell>) {
    if let Some(p) = sh.args.screenshot.clone() {
        shoot(w, p, 2000);
    }
}

/// Stelle eines Programmfehlers ohne Pfade des Rechners, zum Beispiel „core/src/db.rs:120“
fn place(file: &str, line: u32) -> String {
    let f = file.replace('\\', "/");
    let f = match f.split_once("/registry/src/") {
        Some((_, rest)) => rest.split_once('/').map_or(rest, |x| x.1),
        None if f.starts_with('/') || f.contains(':') => f.rsplit('/').next().unwrap_or(""),
        None => &f,
    };
    format!("{f}:{line}")
}

const CRASH: &str = "absturz.txt";

/// Merkt sich bei einem Programmfehler nur die Stelle im Programm. Der Meldungstext könnte Daten enthalten und bleibt weg.
fn watch_crashes(dir: PathBuf) {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        if let Some(l) = i.location() {
            let _ = std::fs::write(dir.join(CRASH), place(l.file(), l.line()));
        }
        before(i);
    }));
}

#[tauri::command]
fn diagnose(h: tauri::AppHandle, sh: State<'_, Shell>) -> Value {
    #[cfg(target_os = "macos")]
    let os = std::process::Command::new("/usr/bin/sw_vers").arg("-productVersion").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    #[cfg(not(target_os = "macos"))]
    let os = String::new();
    let crash = data_dir(&h, &sh.args).ok().and_then(|d| std::fs::read_to_string(d.join(CRASH)).ok()).unwrap_or_default();
    json!({ "version": env!("CARGO_PKG_VERSION"), "os_version": os, "arch": std::env::consts::ARCH, "database": bp_core::db::VERSION, "crash": crash })
}

#[tauri::command]
fn forget_crash(h: tauri::AppHandle, sh: State<'_, Shell>) {
    if let Ok(d) = data_dir(&h, &sh.args) {
        let _ = std::fs::remove_file(d.join(CRASH));
    }
}

/// Öffnet eine feste Seite von Buchhaltungspro oder des Projekts bei GitHub im Browser, nie eine beliebige Adresse.
#[tauri::command]
fn open_page(sh: State<'_, Shell>, page: String) -> Result<(), String> {
    let url = links::seite(&page)?;
    if sh.args.screenshot.is_some() { Ok(()) } else { links::browser(&url) }
}

/// Fragt den gewählten AI-Anbieter. Ohne Zustimmung und Schlüssel endet der Aufruf im Rechenkern.
#[tauri::command]
async fn ki(sh: State<'_, Shell>, was: String, params: Value) -> Result<Value, String> {
    let (app, k) = (sh.app()?, sh.ki.clone());
    tauri::async_runtime::spawn_blocking(move || app.ki(&was, &params, &k.0, &k.1)).await.map_err(|_| "Programmfehler: Dieser Schritt hat nicht geklappt. Deine Daten sind unverändert.".to_string())?
}

/// Hinterlegt oder entfernt den Schlüssel eines Anbieters. Zurück kommt er nie.
#[tauri::command]
async fn ki_schluessel(sh: State<'_, Shell>, anbieter: String, schluessel: String) -> Result<bool, String> {
    let (app, k) = (sh.app()?, sh.ki.clone());
    let a = Anbieter::von(&anbieter).ok_or("Diesen Anbieter gibt es nicht.")?;
    tauri::async_runtime::spawn_blocking(move || {
        if a.abo() {
            return Err("Bei ChatGPT meldest du dich an, einen Schlüssel gibt es dort nicht.".into());
        }
        let da = k.1.bund.setzen(a, &schluessel)?;
        app.ki_hinterlegt(a, da).map(|_| da)
    })
    .await
    .map_err(|_| "Der Schlüssel ließ sich nicht hinterlegen.".to_string())?
}

/// Führt etwas mit den Konten aus, ohne das Fenster anzuhalten
async fn konten<T: Send + 'static>(sh: State<'_, Shell>, f: impl FnOnce(&App, &anmeldung::Konten) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    let (app, k) = (sh.app()?, sh.ki.clone());
    tauri::async_runtime::spawn_blocking(move || f(&app, &k.1)).await.map_err(|_| "Programmfehler: Dieser Schritt hat nicht geklappt. Deine Daten sind unverändert.".to_string())?
}

/// Ob ChatGPT angemeldet ist und mit welcher E-Mail. Tokens kommen nie in die Oberfläche.
#[tauri::command]
async fn abo_status(sh: State<'_, Shell>) -> Result<Value, String> {
    konten(sh, |app, k| {
        let s = k.status()?;
        // Der Schlüsselspeicher entscheidet, die Datenbank merkt es sich nur
        app.ki_hinterlegt(Anbieter::ChatGpt, s["angemeldet"] == true || s["abgelaufen"] == true)?;
        Ok(s)
    })
    .await
}

/// Meldet im Browser bei ChatGPT an. Endet mit dem Ergebnis, einem Abbruch oder nach fünf Minuten.
#[tauri::command]
async fn abo_anmelden(sh: State<'_, Shell>) -> Result<Value, String> {
    konten(sh, |app, k| {
        let s = k.anmelden()?;
        app.ki_hinterlegt(Anbieter::ChatGpt, true).map(|_| s)
    })
    .await
}

/// Bricht das Warten auf den Browser ab, bei ChatGPT und bei OpenRouter
#[tauri::command]
fn abo_abbrechen(sh: State<'_, Shell>) {
    sh.ki.1.abbrechen();
}

/// Meldet ab. Liefert, ob OpenAI den Widerruf bestätigt hat.
#[tauri::command]
async fn abo_abmelden(sh: State<'_, Shell>) -> Result<bool, String> {
    konten(sh, |app, k| {
        let bestaetigt = k.abmelden()?;
        app.ki_hinterlegt(Anbieter::ChatGpt, false).map(|_| bestaetigt)
    })
    .await
}

/// Verbindet OpenRouter im Browser, auf Wunsch mit einem Limit in US-Dollar
#[tauri::command]
async fn openrouter_verbinden(sh: State<'_, Shell>, limit: Option<f64>) -> Result<(), String> {
    konten(sh, move |app, k| {
        k.openrouter(limit)?;
        app.ki_hinterlegt(Anbieter::OpenRouter, true)
    })
    .await
}

/// Stellt die Erweiterung für Claude zusammen und öffnet sie mit der Claude-App
#[tauri::command]
async fn claude_erweiterung(h: tauri::AppHandle, sh: State<'_, Shell>) -> Result<Value, String> {
    let (dir, eigener, pruefung) = (data_dir(&h, &sh.args)?, sh.args.data_dir.clone(), sh.pruefung());
    tauri::async_runtime::spawn_blocking(move || {
        let datei = erweiterung::erstellen(&dir, eigener.as_deref())?;
        // Prüfungen öffnen nie eine fremde App
        let offen = if pruefung { cfg!(debug_assertions) && std::env::var_os("BP_PRUEF_OHNE_CLAUDE").is_none() } else { erweiterung::oeffnen(&datei) };
        Ok(json!({ "datei": datei.display().to_string(), "offen": offen }))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Was die eigene AI-App braucht, um Buchhaltungspro zu starten
#[tauri::command]
fn mcp_setup(sh: State<'_, Shell>) -> Result<Value, String> {
    mcp::setup(sh.args.data_dir.as_deref())
}

#[tauri::command]
fn script_log(text: String) {
    println!("{text}");
}

static SHOT: OnceLock<()> = OnceLock::new();

fn shoot(w: tauri::WebviewWindow, path: PathBuf, wait_ms: u64) {
    std::thread::spawn(move || {
        // rund 120 Bilder lang weiterzeichnen
        std::thread::sleep(std::time::Duration::from_millis(wait_ms));
        if SHOT.set(()).is_err() {
            return;
        }
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        snapshot::take(&w, path);
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            eprintln!("Prüfbilder gibt es bisher nur auf Mac und Windows ({}).", path.display());
            w.app_handle().exit(1);
        }
    });
}

fn main() {
    let args = parse_args();
    if std::env::args().nth(1).as_deref() == Some(mcp::WORD) {
        std::process::exit(mcp::run(args.data_dir));
    }
    let quiet = args.screenshot.is_some();
    #[cfg(target_os = "macos")]
    let front = if quiet { snapshot::frontmost() } else { None };
    let run = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(update::Gefunden::default())
        .manage(Shell { app: OnceLock::new(), args: args.clone(), picked: Mutex::new(None), ki: Arc::new((netz::Netz::neu(args.pruefung()), ki_konten(&args))) })
        .invoke_handler(tauri::generate_handler![init, api, save_file, save_folder, pick_folder, pick_backup, backup, restore, reveal, view_ready, script_log, diagnose, forget_crash, open_page, mcp_setup, ki, ki_schluessel, abo_status, abo_anmelden, abo_abbrechen, abo_abmelden, openrouter_verbinden, claude_erweiterung, update::update_status, update::update_check, update::update_install, update::update_restart])
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            if quiet {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            }
            let script = args.script.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
            let start = json!({ "view": args.view, "theme": args.theme, "check": quiet, "script": script.is_some(), "os": std::env::consts::OS, "github": links::github().is_some() });
            let test = script.map(|s| format!("window.__TEST__ = async () => {{ {s}\n}};")).unwrap_or_default();
            let (w, h) = args.size.unwrap_or((1360.0, 860.0));
            let b = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Buchhaltungspro")
                .inner_size(w, h)
                .min_inner_size(1040.0, 660.0)
                .focused(!quiet)
                .disable_drag_drop_handler()
                .initialization_script(format!("window.__START__ = {start}; {test}"));
            #[cfg(target_os = "macos")]
            let b = b.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true).traffic_light_position(tauri::LogicalPosition::new(18.0, 22.0));
            // Prüfungen laufen auch bei verdecktem Fenster in normaler Geschwindigkeit
            let b = if quiet { b.background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled) } else { b };
            #[cfg(target_os = "windows")]
            let b = b.always_on_bottom(quiet).browser_accelerator_keys(false);
            let win = b.build()?;
            #[cfg(target_os = "macos")]
            if quiet {
                snapshot::give_back_focus(front.clone());
            }
            #[cfg(target_os = "windows")]
            if args.script.is_some() {
                snapshot::act_focused(&win);
            }
            // Falls die Ansicht nie fertig wird, trotzdem ein Bild liefern
            if let Some(p) = args.screenshot.clone() {
                shoot(win, p, if args.script.is_some() { 600_000 } else { 90_000 });
            }
            Ok(())
        })
        .build(tauri::generate_context!());
    match run {
        Ok(app) => app.run(move |h, e| {
            // Beim Beenden noch sichern, was seit der letzten Sicherung dazukam. Das Fenster ist dann schon zu.
            if let (tauri::RunEvent::Exit, false) = (e, quiet) {
                if let Ok(app) = h.state::<Shell>().app() {
                    if app.call("vault.status", &Value::Null).is_ok_and(|v| v["active"] == true) {
                        let _ = app.vault_run(false);
                    }
                }
            }
        }),
        Err(e) => {
            eprintln!("Buchhaltungspro konnte nicht starten: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn dateinamen_verlassen_den_ordner_nicht() {
        for (name, want) in [("..", "Export"), (".", "Export"), ("", "Export"), ("a/../b.pdf", "a-..-b.pdf"), ("Rechnung 1.pdf", "Rechnung 1.pdf")] {
            assert_eq!(super::safe_name(name), want);
        }
    }
}
