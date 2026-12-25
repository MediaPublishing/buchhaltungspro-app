//! Neue Versionen über GitHub Releases. Reihenfolge: laden, Signatur prüfen, Buchhaltung sichern, einspielen.
//! Scheitert ein Schritt, bleibt die laufende Version unverändert. Ohne Adresse oder Schlüssel geht keine Anfrage hinaus.
//! Von selbst sucht die App nur, wenn der Mensch zugestimmt hat.
use crate::{links, Shell};
use bp_core::api::App;
use serde_json::{json, Value};
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tauri::{AppHandle, Manager, Runtime, State};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

/// Die gefundene Version, bis der Mensch sich entscheidet
#[derive(Default)]
pub struct Gefunden(Mutex<Option<Update>>);

pub struct Quelle {
    pub adresse: String,
    pub schluessel: String,
    pub programm: PathBuf,
}

/// Woher Updates kommen. Der Fehler sagt, warum es für diese Fassung keine gibt.
fn quelle<R: Runtime>(h: &AppHandle<R>) -> Result<Quelle, String> {
    let pruefung = |k: &str| std::env::var(k).ok().filter(|_| cfg!(debug_assertions));
    let schluessel = pruefung("BP_PRUEF_SCHLUESSEL").or_else(|| h.config().plugins.0.get("updater")?["pubkey"].as_str().map(String::from)).unwrap_or_default();
    let adresse = pruefung("BP_PRUEF_UPDATE").or_else(links::updates).unwrap_or_default();
    if adresse.is_empty() || schluessel.trim().is_empty() {
        return Err("Für diese Fassung sind noch keine Updates eingerichtet. Neue Versionen installierst du von Hand.".into());
    }
    let programm = std::env::current_exe().map_err(|e| e.to_string())?;
    ort(&programm)?;
    Ok(Quelle { adresse, schluessel, programm })
}

/// Auf dem Mac ersetzt das Update das ganze Programmpaket. Außerhalb eines Pakets träfe es den Ordner darüber.
fn ort(programm: &Path) -> Result<(), String> {
    if !cfg!(target_os = "macos") {
        return Ok(());
    }
    let paket = programm.ancestors().nth(3);
    let im_paket = programm.parent().is_some_and(|p| p.ends_with("Contents/MacOS")) && paket.and_then(|p| p.extension()).is_some_and(|x| x == "app");
    if !im_paket {
        return Err("Diese Fassung ist nicht als App installiert und bekommt keine Updates.".into());
    }
    // macOS startet frisch geladene Apps aus einem schreibgeschützten Zwischenort
    if programm.components().any(|c| c.as_os_str() == "AppTranslocation") {
        return Err(VERSCHIEBEN.into());
    }
    Ok(())
}

const VERSCHIEBEN: &str = "Lege Buchhaltungspro in den Ordner „Programme“ und starte es von dort. Dann lassen sich Updates einspielen.";
const UNVERAENDERT: &str = "Deine Version läuft unverändert weiter.";

fn klartext(e: &Error) -> String {
    match e {
        Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) | Error::SignedVersionMismatch { .. } | Error::MissingSignedVersion => {
            format!("Die Signatur des Updates stimmt nicht. Ich habe es verworfen. {UNVERAENDERT}")
        }
        Error::ReleaseNotFound | Error::Reqwest(_) | Error::Network(_) => "GitHub antwortet nicht wie erwartet. Prüfe deine Internetverbindung und versuche es später noch einmal.".into(),
        Error::TargetNotFound(_) | Error::TargetsNotFound(_) => "Die neue Version gibt es für dein System noch nicht.".into(),
        Error::PreviousAppNotRestored(p) => format!("Das Update ließ sich nicht einspielen. Deine bisherige App liegt jetzt hier: {}", p.display()),
        Error::Io(e) if e.kind() == ErrorKind::ReadOnlyFilesystem => VERSCHIEBEN.into(),
        Error::Io(e) if e.kind() == ErrorKind::PermissionDenied => format!("Für das Einspielen fehlen die Rechte. {UNVERAENDERT}"),
        _ => format!("Das Update ließ sich nicht einspielen. {UNVERAENDERT}"),
    }
}

pub async fn suchen<R: Runtime>(h: &AppHandle<R>, q: &Quelle) -> Result<Option<Update>, String> {
    let adresse = q.adresse.parse().map_err(|_| "Die Adresse für Updates ist ungültig.".to_string())?;
    let bauen = || {
        h.updater_builder()
            .endpoints(vec![adresse])?
            .pubkey(&q.schluessel)
            .executable_path(&q.programm)
            // Eine Gesamtfrist träfe auch den Download, deshalb zählt nur die Stille dazwischen
            .configure_client(|c| c.connect_timeout(Duration::from_secs(10)).read_timeout(Duration::from_secs(30)))
            .build()
    };
    let u = bauen().map_err(|e| klartext(&e))?.check().await.map_err(|e| klartext(&e))?;
    if u.as_ref().is_some_and(|u| u.download_url.scheme() != "https" && !cfg!(debug_assertions)) {
        return Err(format!("Das Update liegt an einer unsicheren Adresse. Ich lade es nicht. {UNVERAENDERT}"));
    }
    Ok(u)
}

/// Lädt, prüft, sichert, spielt ein. `sichern` läuft erst, wenn die Signatur stimmt, und ohne Sicherung geht es nicht weiter.
pub async fn einspielen(u: &Update, sichern: impl FnOnce() -> Result<PathBuf, String>, mut geladen: impl FnMut(u64)) -> Result<PathBuf, String> {
    let (mut da, mut vorher) = (0u64, 0u64);
    let paket = u
        .download(
            |n, alle| {
                da += n as u64;
                let p = alle.filter(|a| *a > 0).map_or(0, |a| (da * 100 / a).min(100));
                if p > vorher {
                    vorher = p;
                    geladen(p);
                }
            },
            || (),
        )
        .await
        .map_err(|e| klartext(&e))?;
    let kopie = sichern().map_err(|m| format!("Vor dem Update ließ sich deine Buchhaltung nicht sichern, deshalb habe ich nichts verändert. {m}"))?;
    u.install(paket).map_err(|e| klartext(&e))?;
    Ok(kopie)
}

/// Darf die App von selbst suchen? Die Antwort steht in den Einstellungen unter `updates_auto`.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Erlaubnis {
    Offen,
    Ja,
    Nein,
}

impl Erlaubnis {
    /// Nur die ausdrückliche Antwort zählt. Alles andere heißt: noch nicht gefragt.
    fn aus(wert: &str) -> Self {
        match wert {
            "ja" => Self::Ja,
            "nein" => Self::Nein,
            _ => Self::Offen,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Offen => "offen",
            Self::Ja => "ja",
            Self::Nein => "nein",
        }
    }
}

fn einstellungen(buch: &App) -> Result<Value, String> {
    Ok(buch.call("bootstrap", &json!({}))?["settings"].take())
}

fn wert<'a>(s: &'a Value, key: &str) -> &'a str {
    s[key].as_str().unwrap_or("")
}

fn merken(buch: &App, key: &str, value: &str) -> Result<(), String> {
    buch.call("setting.set", &json!({ "key": key, "value": value })).map(|_| ())
}

/// Die eigentliche Suche. Von selbst (`auto`) fragt sie nur mit Zustimmung und höchstens einmal am Tag. `None` heißt: keine Anfrage.
async fn anfragen<R: Runtime>(h: &AppHandle<R>, q: &Quelle, auto: bool, buch: &App, jetzt: &str) -> Result<Option<Option<Update>>, String> {
    if auto && !vormerken(buch, &jetzt[..10])? {
        return Ok(None);
    }
    let u = suchen(h, q).await?;
    merken(buch, "updates_zuletzt", jetzt)?;
    Ok(Some(u))
}

/// Trägt den Versuch vor der Anfrage ein. So bleibt es auch dann bei einer am Tag, wenn sie scheitert oder zwei zugleich starten.
fn vormerken(buch: &App, heute: &str) -> Result<bool, String> {
    static EINZELN: Mutex<()> = Mutex::new(());
    let _allein = EINZELN.lock().map_err(|e| e.to_string())?;
    let s = einstellungen(buch)?;
    if !faellig(Erlaubnis::aus(wert(&s, "updates_auto")), wert(&s, "updates_zuletzt"), wert(&s, "updates_versuch"), heute) {
        return Ok(false);
    }
    merken(buch, "updates_versuch", heute)?;
    Ok(true)
}

fn faellig(darf: Erlaubnis, zuletzt: &str, versuch: &str, heute: &str) -> bool {
    darf == Erlaubnis::Ja && zuletzt.get(..10) != Some(heute) && versuch != heute
}

#[tauri::command]
pub fn update_status(h: AppHandle, sh: State<'_, Shell>) -> Result<Value, String> {
    let grund = quelle(&h).err().unwrap_or_default();
    let s = einstellungen(&*sh.app()?)?;
    Ok(json!({ "ready": grund.is_empty(), "why": grund, "version": h.package_info().version.to_string(), "consent": Erlaubnis::aus(wert(&s, "updates_auto")).name(), "last": wert(&s, "updates_zuletzt") }))
}

/// Sucht nach einer neuen Version. `auto` ist die tägliche Suche, sonst hat der Mensch den Knopf gedrückt.
#[tauri::command]
pub async fn update_check(h: AppHandle, sh: State<'_, Shell>, found: State<'_, Gefunden>, auto: bool) -> Result<Option<Value>, String> {
    let q = quelle(&h)?;
    let jetzt = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    let buch = sh.app()?;
    let Some(u) = anfragen(&h, &q, auto, &buch, &jetzt).await? else { return Ok(None) };
    let out = u.as_ref().map(|u| json!({ "version": u.version, "current": u.current_version, "notes": u.body.as_deref().unwrap_or("").chars().take(4000).collect::<String>() }));
    *found.0.lock().map_err(|e| e.to_string())? = u;
    Ok(out)
}

/// Spielt die gefundene Version ein und nennt die Sicherung davor. Unter Windows übernimmt danach das Installationsprogramm und startet die App neu.
#[tauri::command]
pub async fn update_install(h: AppHandle, sh: State<'_, Shell>, found: State<'_, Gefunden>) -> Result<String, String> {
    let u = found.0.lock().map_err(|e| e.to_string())?.clone().ok_or("Bitte suche zuerst nach Updates.")?;
    let app = sh.app()?;
    let fenster = h.get_webview_window("main");
    let sichern = || app.keep_state("Update")?.ok_or_else(|| "Es gibt keinen Datenordner.".to_string());
    let kopie = einspielen(&u, sichern, |p| {
        if let Some(w) = &fenster {
            let _ = w.eval(format!("window.dispatchEvent(new CustomEvent('bp-update-progress', {{ detail: {p} }}))"));
        }
    })
    .await?;
    *found.0.lock().map_err(|e| e.to_string())? = None;
    Ok(kopie.display().to_string())
}

/// Startet die neue Version. Beim Beenden läuft wie immer die verschlüsselte Sicherung.
#[tauri::command]
pub fn update_restart(h: AppHandle, sh: State<'_, Shell>) {
    // Prüfungen sehen sich das Ergebnis selbst an
    if sh.args.screenshot.is_none() {
        h.request_restart();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minisign::{KeyAlgorithm, KeyPair};
    use std::{
        io::{Cursor, Read, Write},
        net::TcpListener,
        sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        },
    };
    use tauri::test::{mock_builder, mock_context, noop_assets, MockRuntime};

    fn b64(s: &str) -> String {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.encode(s)
    }

    /// Wegwerfschlüssel, er lebt nur für einen Test im Arbeitsspeicher
    fn schluessel() -> KeyPair {
        KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap()
    }
    fn oeffentlich(k: &KeyPair) -> String {
        b64(&k.pk.to_box().unwrap().to_string())
    }
    /// Signatur wie von `tauri signer sign`, mit der Version im unterschriebenen Kommentar
    fn unterschrift(k: &KeyPair, data: &[u8], version: Option<&str>) -> String {
        let v = version.map(|v| format!("\tversion:{v}")).unwrap_or_default();
        b64(&minisign::sign(None, &k.sk, Cursor::new(data), Some(&format!("timestamp:1\tfile:x{v}")), None).unwrap().to_string())
    }

    struct Server {
        url: String,
        anfragen: Arc<AtomicUsize>,
        /// Alles, was die App dem Server mitgeteilt hat
        koepfe: Arc<Mutex<Vec<String>>>,
    }

    fn server(antwort: impl Fn(&str, &str) -> Option<Vec<u8>> + Send + 'static) -> Server {
        server_bis(usize::MAX, antwort)
    }

    /// Kleiner Server auf diesem Rechner. `antwort` bekommt den Pfad und die eigene Adresse. Nach `ende` Bytes reißt die Verbindung ab.
    fn server_bis(ende: usize, antwort: impl Fn(&str, &str) -> Option<Vec<u8>> + Send + 'static) -> Server {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let anfragen = Arc::new(AtomicUsize::new(0));
        let koepfe = Arc::new(Mutex::new(vec![]));
        let (u, n, k) = (url.clone(), anfragen.clone(), koepfe.clone());
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let mut kopf = vec![];
                let mut b = [0u8; 1];
                while !kopf.ends_with(b"\r\n\r\n") && s.read(&mut b).unwrap_or(0) == 1 {
                    kopf.push(b[0]);
                }
                n.fetch_add(1, Ordering::SeqCst);
                let kopf = String::from_utf8_lossy(&kopf).to_string();
                k.lock().unwrap().push(kopf.clone());
                let (status, body) = match antwort(kopf.split(' ').nth(1).unwrap_or(""), &u) {
                    Some(b) => ("200 OK", b),
                    None => ("404 Not Found", vec![]),
                };
                let _ = s.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes());
                let _ = s.write_all(&body[..body.len().min(ende)]);
            }
        });
        Server { url, anfragen, koepfe }
    }

    fn app() -> tauri::App<MockRuntime> {
        let mut c = mock_context(noop_assets());
        // Dieselbe Einstellung wie in der ausgelieferten App
        let conf: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        c.config_mut().plugins.0.insert("updater".into(), conf["plugins"]["updater"].clone());
        mock_builder().plugin(tauri_plugin_updater::Builder::new().build()).build(c).unwrap()
    }

    /// Ordner mit installierter App der alten Version und einer Buchhaltung daneben
    struct Rechner {
        dir: PathBuf,
        programm: PathBuf,
        buch: bp_core::api::App,
    }

    struct Leer;
    impl bp_core::extract::Recognizer for Leer {
        fn analyze(&self, _: &[u8], _: &str) -> Result<bp_core::extract::Analysis, String> {
            Err("wird hier nicht gebraucht".into())
        }
    }

    impl Rechner {
        fn neu(name: &str) -> Rechner {
            let dir = std::env::temp_dir().join(format!("bp-update-{name}-{}-{}", std::process::id(), chrono::Local::now().format("%H%M%S%f")));
            let programm = dir.join("Programme/Buchhaltungspro.app/Contents/MacOS/buchhaltungspro");
            std::fs::create_dir_all(programm.parent().unwrap()).unwrap();
            std::fs::create_dir_all(dir.join("Daten")).unwrap();
            std::fs::write(&programm, "alte Version").unwrap();
            let buch = bp_core::api::App::open(Some(&dir.join("Daten/buchhaltungspro.sqlite")), Box::new(Leer)).unwrap();
            buch.call("company.create", &json!({ "name": "Müller & Söhne", "chart": "SKR03" })).unwrap();
            Rechner { dir, programm, buch }
        }
        fn version(&self) -> String {
            std::fs::read_to_string(&self.programm).unwrap()
        }
        fn kopien(&self) -> Vec<PathBuf> {
            std::fs::read_dir(self.dir.join("Daten")).unwrap().map(|f| f.unwrap().path()).filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("Stand-vor-Update")).collect()
        }
        /// Inhalt der Buchhaltung, Byte für Byte
        fn daten(&self) -> Vec<Vec<u8>> {
            ["buchhaltungspro.sqlite", "buchhaltungspro.sqlite-wal"].map(|f| std::fs::read(self.dir.join("Daten").join(f)).unwrap_or_default()).to_vec()
        }
        fn sichern(&self) -> Result<PathBuf, String> {
            self.buch.keep_state("Update")?.ok_or_else(|| "kein Ordner".into())
        }
    }

    impl Drop for Rechner {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// Neue Version als Paket, so wie `herausgeben/update.mjs` es packt
    fn paket(inhalt: &str) -> Vec<u8> {
        let mut t = tar::Builder::new(flate2::write::GzEncoder::new(vec![], flate2::Compression::fast()));
        let mut h = tar::Header::new_gnu();
        h.set_size(inhalt.len() as u64);
        h.set_mode(0o755);
        h.set_cksum();
        t.append_data(&mut h, "Buchhaltungspro.app/Contents/MacOS/buchhaltungspro", inhalt.as_bytes()).unwrap();
        t.into_inner().unwrap().finish().unwrap()
    }

    fn beschreibung(url: &str, version: &str, signature: &str) -> Vec<u8> {
        let p = json!({ "url": format!("{url}/paket"), "signature": signature });
        json!({ "version": version, "notes": "Neu: schneller", "platforms": { "darwin-aarch64": p, "darwin-x86_64": p, "windows-x86_64": p, "linux-x86_64": p } }).to_string().into_bytes()
    }

    /// Sucht und spielt ein, was der Server anbietet: angekündigte Version, ausgeliefertes Paket, Unterschrift
    fn versuch(r: &Rechner, vertraut: &KeyPair, angekuendigt: &str, geliefert: Vec<u8>, signatur: String) -> Result<PathBuf, String> {
        versuch_bis(usize::MAX, r, vertraut, angekuendigt, geliefert, signatur)
    }

    /// Wie `versuch`, aber die Verbindung reißt nach `ende` Bytes ab
    fn versuch_bis(ende: usize, r: &Rechner, vertraut: &KeyPair, angekuendigt: &str, geliefert: Vec<u8>, signatur: String) -> Result<PathBuf, String> {
        let v = angekuendigt.to_string();
        let s = server_bis(ende, move |pfad, url| Some(if pfad == "/paket" { geliefert.clone() } else { beschreibung(url, &v, &signatur) }));
        let a = app();
        let q = Quelle { adresse: format!("{}/latest.json", s.url), schluessel: oeffentlich(vertraut), programm: r.programm.clone() };
        tauri::async_runtime::block_on(async {
            let u = suchen(a.handle(), &q).await?.expect("eine neue Version");
            einspielen(&u, || r.sichern(), |_| ()).await
        })
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn richtig_signiertes_update_sichert_erst_und_ersetzt_dann() {
        let (r, k) = (Rechner::neu("gut"), schluessel());
        let p = paket("neue Version");
        let kopie = versuch(&r, &k, "9.9.9", p.clone(), unterschrift(&k, &p, Some("9.9.9"))).unwrap();
        assert_eq!(r.version(), "neue Version");
        assert_eq!(r.kopien(), [kopie.clone()]);
        // Die Kopie ist eine vollständige Buchhaltung
        let ziel = r.dir.join("probe.sqlite");
        std::fs::copy(kopie, &ziel).unwrap();
        let alt = bp_core::api::App::open(Some(&ziel), Box::new(Leer)).unwrap();
        assert_eq!(alt.call("bootstrap", &json!({})).unwrap()["companies"][0]["name"], "Müller & Söhne");
    }

    #[test]
    fn falsch_signiertes_update_wird_abgelehnt() {
        let (r, k, fremd) = (Rechner::neu("falsch"), schluessel(), schluessel());
        let p = paket("Schadprogramm");
        let vorher = r.daten();
        let mut verfaelscht = p.clone();
        *verfaelscht.last_mut().unwrap() ^= 1;
        for (was, geliefert, signatur) in [
            ("fremder Schlüssel", p.clone(), unterschrift(&fremd, &p, Some("9.9.9"))),
            ("nachträglich verändert", verfaelscht, unterschrift(&k, &p, Some("9.9.9"))),
            // Eine alte, echte Version unter neuer Nummer wäre ein Rückschritt durch die Hintertür
            ("andere Version unterschrieben", p.clone(), unterschrift(&k, &p, Some("0.1.0"))),
            ("Version fehlt in der Unterschrift", p.clone(), unterschrift(&k, &p, None)),
            ("keine Unterschrift", p.clone(), String::new()),
            ("Unsinn als Unterschrift", p.clone(), b64("ganz sicher echt")),
        ] {
            let e = versuch(&r, &k, "9.9.9", geliefert, signatur).unwrap_err();
            assert!(e.contains("verworfen") && e.contains("unverändert"), "{was}: {e}");
            assert_eq!(r.version(), "alte Version", "{was}");
            assert!(r.kopien().is_empty(), "{was}: Geprüft wird vor dem Sichern");
            assert_eq!(r.daten(), vorher, "{was}: Die Daten bleiben unverändert");
        }
        assert_eq!(r.buch.call("bootstrap", &json!({})).unwrap()["companies"][0]["name"], "Müller & Söhne");
    }

    #[test]
    fn ohne_sicherung_oder_mit_kaputtem_paket_bleibt_die_alte_version() {
        let (r, k) = (Rechner::neu("kaputt"), schluessel());
        let p = paket("neue Version");
        let sig = unterschrift(&k, &p, Some("9.9.9"));
        let s = server(move |pfad, url| Some(if pfad == "/paket" { p.clone() } else { beschreibung(url, "9.9.9", &sig) }));
        let a = app();
        let q = Quelle { adresse: format!("{}/latest.json", s.url), schluessel: oeffentlich(&k), programm: r.programm.clone() };
        let e = tauri::async_runtime::block_on(async { einspielen(&suchen(a.handle(), &q).await.unwrap().unwrap(), || Err("Die Festplatte ist voll.".into()), |_| ()).await }).unwrap_err();
        assert!(e.contains("nichts verändert") && e.contains("Festplatte"), "{e}");
        assert_eq!(r.version(), "alte Version");
        // Richtig unterschrieben, aber kein lesbares Paket. Unter Windows würde das den Installer starten.
        if cfg!(target_os = "macos") {
            let schrott = b"kein Archiv".to_vec();
            let sig = unterschrift(&k, &schrott, Some("9.9.9"));
            let e = versuch(&r, &k, "9.9.9", schrott, sig).unwrap_err();
            assert!(e.contains("unverändert"), "{e}");
            assert_eq!(r.version(), "alte Version");
            assert_eq!(r.kopien().len(), 1, "Die Sicherung davor bleibt");
        }
    }

    #[test]
    fn abbruch_beim_laden_laesst_alles_wie_es_war() {
        let (r, k) = (Rechner::neu("abbruch"), schluessel());
        let vorher = r.daten();
        // Groß genug, damit die Beschreibung noch ganz ankommt und erst das Paket abreißt
        let p = paket(&(0u32..40_000).map(|i| format!("{:08x}", i.wrapping_mul(2_654_435_761).rotate_left(i % 32))).collect::<String>());
        assert!(p.len() > 50_000);
        let e = versuch_bis(20_000, &r, &k, "9.9.9", p.clone(), unterschrift(&k, &p, Some("9.9.9"))).unwrap_err();
        assert!(e.contains("Internetverbindung"), "{e}");
        assert_eq!((r.version().as_str(), r.kopien().len()), ("alte Version", 0));
        assert_eq!(r.daten(), vorher);
        // Zwischen Suche und Klick kann das Internet ganz wegfallen
        let s = server(move |_, _| Some(beschreibung("http://127.0.0.1:9", "9.9.9", "x")));
        let a = app();
        let q = Quelle { adresse: format!("{}/latest.json", s.url), schluessel: oeffentlich(&k), programm: r.programm.clone() };
        let e = tauri::async_runtime::block_on(async { einspielen(&suchen(a.handle(), &q).await.unwrap().unwrap(), || r.sichern(), |_| ()).await }).unwrap_err();
        assert!(e.contains("Internetverbindung"), "{e}");
        assert_eq!((r.version().as_str(), r.kopien().len()), ("alte Version", 0));
        assert_eq!(r.daten(), vorher);
    }

    /// Die Sicherung selbst scheitert, nicht nur ein Ersatz dafür: Der Datenordner nimmt keine neue Datei an
    #[test]
    #[cfg(unix)]
    fn gescheiterte_sicherung_haelt_das_update_auf() {
        use std::os::unix::fs::PermissionsExt;
        let (r, k) = (Rechner::neu("voll"), schluessel());
        let vorher = r.daten();
        let ordner = r.dir.join("Daten");
        let rechte = |m| std::fs::set_permissions(&ordner, std::fs::Permissions::from_mode(m)).unwrap();
        let p = paket("neue Version");
        rechte(0o555);
        let e = versuch(&r, &k, "9.9.9", p.clone(), unterschrift(&k, &p, Some("9.9.9")));
        rechte(0o755);
        assert!(e.unwrap_err().contains("nichts verändert"));
        assert_eq!((r.version().as_str(), r.kopien().len()), ("alte Version", 0));
        assert_eq!(r.daten(), vorher);
    }

    #[test]
    fn von_selbst_sucht_die_app_nur_nach_einem_ja() {
        let (r, k) = (Rechner::neu("frage"), schluessel());
        let s = server(|_, url| Some(beschreibung(url, "9.9.9", "x")));
        let a = app();
        let q = Quelle { adresse: format!("{}/latest.json", s.url), schluessel: oeffentlich(&k), programm: r.programm.clone() };
        let suche = |auto, jetzt: &str| tauri::async_runtime::block_on(anfragen(a.handle(), &q, auto, &r.buch, jetzt)).map(|x| x.is_some());
        let antwort = || wert(&einstellungen(&r.buch).unwrap(), "updates_auto").to_string();
        let zahl = || s.anfragen.load(Ordering::SeqCst);
        assert_eq!(Erlaubnis::aus(&antwort()), Erlaubnis::Offen, "Neue Daten: noch nicht gefragt");
        assert_eq!(suche(true, "2026-12-25T08:00:00"), Ok(false));
        // `updates_aus` stammt aus einer nie veröffentlichten Fassung und sagt nichts über eine Zustimmung
        for alt in ["", "0", "1", "ja"] {
            merken(&r.buch, "updates_aus", alt).unwrap();
            assert_eq!(suche(true, "2026-12-25T08:00:00"), Ok(false), "updates_aus = {alt:?}");
        }
        for unklar in ["", "1", "0", "true", "Ja", "ja ", "an"] {
            merken(&r.buch, "updates_auto", unklar).unwrap();
            assert_eq!(Erlaubnis::aus(&antwort()).name(), "offen", "{unklar:?}");
            assert_eq!(suche(true, "2026-12-25T08:00:00"), Ok(false), "updates_auto = {unklar:?}");
        }
        merken(&r.buch, "updates_auto", "nein").unwrap();
        assert_eq!(suche(true, "2026-12-25T08:00:00"), Ok(false));
        assert_eq!(zahl(), 0, "Ohne Ja verlässt nichts den Rechner");
        // Der Knopf geht in jedem Zustand und lässt die Antwort stehen
        for (n, a) in ["", "nein", "ja"].into_iter().enumerate() {
            merken(&r.buch, "updates_auto", a).unwrap();
            assert_eq!(suche(false, "2026-12-25T09:00:00"), Ok(true));
            assert_eq!((antwort().as_str(), zahl()), (a, n + 1));
        }
        assert_eq!((suche(true, "2026-12-25T10:00:00"), zahl()), (Ok(false), 3), "Heute wurde schon gesucht");
        assert_eq!((suche(true, "2026-12-26T00:01:00"), zahl()), (Ok(true), 4), "Am nächsten Tag wieder");
        assert_eq!((suche(true, "2026-12-26T23:59:00"), zahl()), (Ok(false), 4));
    }

    #[test]
    fn gescheiterte_suche_zaehlt_und_ohne_speichern_geht_nichts_hinaus() {
        let (r, k) = (Rechner::neu("versuch"), schluessel());
        let s = server(|_, _| None);
        let a = app();
        let q = Quelle { adresse: format!("{}/latest.json", s.url), schluessel: oeffentlich(&k), programm: r.programm.clone() };
        let suche = |auto, jetzt: &str| tauri::async_runtime::block_on(anfragen(a.handle(), &q, auto, &r.buch, jetzt)).map(|x| x.is_some());
        let zahl = || s.anfragen.load(Ordering::SeqCst);
        merken(&r.buch, "updates_auto", "ja").unwrap();
        assert!(suche(true, "2026-12-25T08:00:00").is_err());
        assert_eq!((suche(true, "2026-12-25T08:05:00"), zahl()), (Ok(false), 1));
        assert!(suche(false, "2026-12-25T08:10:00").is_err());
        assert_eq!(zahl(), 2, "Von Hand geht es trotzdem");
        assert_eq!(wert(&einstellungen(&r.buch).unwrap(), "updates_zuletzt"), "", "Gesucht ist erst, wenn eine Antwort kam");
        // Lässt sich der Versuch nicht eintragen, fragt die App lieber gar nicht
        let db = rusqlite::Connection::open(r.dir.join("Daten/buchhaltungspro.sqlite")).unwrap();
        db.execute_batch("CREATE TRIGGER voll BEFORE INSERT ON settings WHEN NEW.key='updates_versuch' BEGIN SELECT RAISE(ABORT, 'voll'); END;").unwrap();
        assert!(suche(true, "2026-12-26T08:00:00").is_err());
        assert_eq!(zahl(), 2);
    }

    #[test]
    fn zwei_suchen_zugleich_ergeben_eine_anfrage() {
        let r = Rechner::neu("zugleich");
        merken(&r.buch, "updates_auto", "ja").unwrap();
        let n = std::thread::scope(|t| {
            let l: Vec<_> = (0..8).map(|_| t.spawn(|| vormerken(&r.buch, "2026-12-25").unwrap())).collect();
            l.into_iter().map(|x| x.join().unwrap()).filter(|x| *x).count()
        });
        assert_eq!(n, 1);
    }

    #[test]
    fn sicherung_zurueckspielen_aendert_die_antwort_nicht() {
        let r = Rechner::neu("zurueck");
        merken(&r.buch, "updates_auto", "ja").unwrap();
        merken(&r.buch, "updates_versuch", "2026-12-24").unwrap();
        merken(&r.buch, "theme", "dark").unwrap();
        let alt = r.sichern().unwrap();
        merken(&r.buch, "updates_auto", "nein").unwrap();
        merken(&r.buch, "updates_versuch", "2026-12-25").unwrap();
        merken(&r.buch, "theme", "light").unwrap();
        r.buch.restore(&alt).unwrap();
        let s = einstellungen(&r.buch).unwrap();
        assert_eq!((wert(&s, "updates_auto"), wert(&s, "updates_versuch")), ("nein", "2026-12-25"));
        assert_eq!(wert(&s, "theme"), "dark", "Alles andere kommt aus der Sicherung");
        // Auf einem Gerät ohne Antwort bringt die Sicherung keine Zustimmung mit
        let neu = Rechner::neu("zurueck-neu");
        neu.buch.restore(&alt).unwrap();
        let s = einstellungen(&neu.buch).unwrap();
        assert_eq!((wert(&s, "updates_auto"), wert(&s, "theme")), ("", "dark"));
    }

    #[test]
    fn eine_suche_verraet_nichts() {
        let (r, k) = (Rechner::neu("still"), schluessel());
        let s = server(|_, url| Some(beschreibung(url, "9.9.9", "x")));
        let a = app();
        let q = Quelle { adresse: format!("{}/latest.json", s.url), schluessel: oeffentlich(&k), programm: r.programm.clone() };
        merken(&r.buch, "updates_auto", "ja").unwrap();
        for (auto, jetzt) in [(true, "2026-12-25T08:00:00"), (false, "2026-12-25T09:00:00")] {
            assert!(tauri::async_runtime::block_on(anfragen(a.handle(), &q, auto, &r.buch, jetzt)).unwrap().flatten().is_some());
        }
        let koepfe = s.koepfe.lock().unwrap();
        assert_eq!(koepfe.len(), 2);
        for kopf in koepfe.iter() {
            let mut zeilen = kopf.lines();
            assert_eq!(zeilen.next(), Some("GET /latest.json HTTP/1.1"));
            for z in zeilen.filter(|z| !z.is_empty()) {
                let (name, wert) = z.split_once(": ").unwrap();
                assert!(["host", "accept", "accept-encoding", "user-agent"].contains(&name.to_lowercase().as_str()), "{z}");
                assert!(!name.eq_ignore_ascii_case("user-agent") || wert.starts_with("tauri-plugin-updater/"), "{z}");
            }
        }
    }

    #[test]
    fn suche_meldet_nur_neuere_versionen_und_erklaert_fehler() {
        let (r, k) = (Rechner::neu("suche"), schluessel());
        let a = app();
        let such = |url: String| tauri::async_runtime::block_on(suchen(a.handle(), &Quelle { adresse: url, schluessel: oeffentlich(&k), programm: r.programm.clone() }));
        for (version, neu) in [("0.0.9", false), ("0.1.0", false), ("0.1.1", true), ("v0.10.0", true)] {
            let s = server(move |_, url| Some(beschreibung(url, version, "x")));
            assert_eq!(such(format!("{}/latest.json", s.url)).unwrap().is_some(), neu, "{version}");
            assert_eq!(s.anfragen.load(Ordering::SeqCst), 1, "Suchen lädt noch nichts herunter");
        }
        for s in [server(|_, _| None), server(|_, _| Some(b"<html>".to_vec()))] {
            assert!(such(format!("{}/latest.json", s.url)).is_err_and(|e| e.contains("GitHub")));
        }
        // Niemand hört zu, zum Beispiel ohne Internet
        assert!(such("http://127.0.0.1:9/latest.json".into()).is_err_and(|e| e.contains("Internetverbindung")));
    }

    #[test]
    fn ohne_schluessel_gibt_es_keine_suche() {
        let conf: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let u = &conf["plugins"]["updater"];
        assert_eq!(u["requireSignedVersion"], true, "sonst ließe sich eine alte Version unterschieben");
        assert!(u["endpoints"].as_array().unwrap().is_empty(), "Die Adresse kommt aus adressen.json");
        for k in ["dangerousInsecureTransportProtocol", "dangerousAcceptInvalidCerts", "dangerousAcceptInvalidHostnames", "allowDowngrades"] {
            assert!(u[k].is_null(), "{k}");
        }
        // Der Link zu GitHub kommt ohne Schlüssel aus, die Suche nicht. Ohne Quelle entsteht gar keine Anfrage.
        assert!(links::seite("issues").is_ok_and(|s| s.ends_with("/issues")));
        if u["pubkey"].as_str().unwrap().is_empty() {
            assert!(quelle(app().handle()).is_err_and(|e| e.contains("von Hand")));
        } else {
            assert!(links::github().is_some(), "Ein Schlüssel ohne Adresse findet nichts");
        }
    }

    #[test]
    fn faellig_ist_die_suche_nur_mit_ja_und_einmal_am_tag() {
        use Erlaubnis::*;
        assert!(faellig(Ja, "", "", "2026-12-25"));
        assert!(faellig(Ja, "2026-12-24T23:59:00", "2026-12-24", "2026-12-25"));
        assert!(!faellig(Ja, "2026-12-25T00:01:00", "", "2026-12-25"));
        assert!(!faellig(Ja, "", "2026-12-25", "2026-12-25"));
        assert!(!faellig(Offen, "", "", "2026-12-25") && !faellig(Nein, "", "", "2026-12-25"));
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn nur_installierte_apps_bekommen_updates() {
        assert!(ort(Path::new("/Applications/Buchhaltungspro.app/Contents/MacOS/buchhaltungspro")).is_ok());
        assert!(ort(Path::new("/Users/x/projekt/target/debug/buchhaltungspro")).is_err());
        assert!(ort(Path::new("/x/Contents/MacOS/buchhaltungspro")).is_err());
        assert!(ort(Path::new("/private/var/folders/a/AppTranslocation/B/d/Buchhaltungspro.app/Contents/MacOS/buchhaltungspro")).is_err_and(|e| e.contains("Programme")));
    }
}
