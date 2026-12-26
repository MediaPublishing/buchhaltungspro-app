//! Anmeldung gegen einen nachgestellten Server auf diesem Rechner. Schlüssel, Tokens und Konten sind erfunden, der Schlüsselbund bleibt zu.
use super::*;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use rsa::{pkcs1::EncodeRsaPrivateKey, Generate};
use std::{
    io::{BufRead, BufReader},
    sync::OnceLock,
};

const ERNEUERUNG: &str = "erfundene-erneuerung";
const ZUGANG: &str = "erfundener-zugang";

/// Zwei erfundene RSA-Schlüssel, je Lauf neu
fn schluessel(n: usize) -> &'static EncodingKey {
    static S: OnceLock<Vec<EncodingKey>> = OnceLock::new();
    &S.get_or_init(|| {
        let neu = || std::thread::spawn(|| EncodingKey::from_rsa_der(rsa::PrivateKey::generate().to_pkcs1_der().unwrap().as_bytes()));
        [neu(), neu()].into_iter().map(|h| h.join().unwrap()).collect()
    })[n]
}

/// Was der nachgestellte Server antwortet und was er erlebt hat
#[derive(Clone)]
struct Lage {
    nonce: String,
    /// Überschreibt Angaben im Ausweis, `null` entfernt sie
    ausweis: Value,
    /// Ganzer Ausweis, falls er anders entstehen soll
    fertig: Option<String>,
    unterschrift: usize,
    jwks: Vec<usize>,
    /// Schlüssel erst beim zweiten Abruf
    spaeter: Vec<usize>,
    umfang: &'static str,
    tausch: Option<(u16, String)>,
    erneuern: Option<(u16, String)>,
    widerruf: u16,
    warte: u64,
    runde: usize,
    log: Vec<(String, String)>,
}

impl Default for Lage {
    fn default() -> Lage {
        Lage { nonce: String::new(), ausweis: json!({}), fertig: None, unterschrift: 0, jwks: vec![0], spaeter: vec![], umfang: UMFANG, tausch: None, erneuern: None, widerruf: 200, warte: 0, runde: 0, log: vec![] }
    }
}

struct Server {
    ort: String,
    lage: Arc<Mutex<Lage>>,
    ordner: PathBuf,
}

fn jwks(l: &[usize]) -> Value {
    json!({ "keys": l.iter().map(|n| { let mut k = Jwk::from_encoding_key(schluessel(*n), Algorithm::RS256).unwrap(); k.common.key_id = Some("k1".into()); k }).collect::<Vec<_>>() })
}

fn unterschrieben(l: &Lage, nonce: bool) -> String {
    let mut a = json!({ "iss": AUSSTELLER, "aud": "oaiapp_1", "sub": "person-1", "exp": jetzt() + 600, "iat": jetzt(), "email": "erfunden@example.org", "name": "Erfundener Name", "picture": "https://example.org/bild.png" });
    if nonce { a["nonce"] = json!(l.nonce); }
    for (k, v) in l.ausweis.as_object().unwrap() {
        if v.is_null() { a.as_object_mut().unwrap().remove(k); } else { a[k] = v.clone(); }
    }
    let mut h = Header::new(Algorithm::RS256);
    h.kid = Some("k1".into());
    encode(&h, &a, schluessel(l.unterschrift)).unwrap()
}

fn antworte(lage: &Mutex<Lage>, pfad: &str, inhalt: String) -> (u16, String) {
    let mut l = lage.lock().unwrap();
    l.log.push((pfad.into(), inhalt.clone()));
    let ist = |ziel: &str| pfad == ziel.trim_start_matches("https:/");
    if ist(AUSKUNFT) {
        return (200, json!({ "issuer": AUSSTELLER, "jwks_uri": "https://auth.openai.com/jwks", "revocation_endpoint": "https://auth.openai.com/widerruf" }).to_string());
    }
    if pfad == "/auth.openai.com/jwks" {
        let k = jwks(&l.jwks);
        if !l.spaeter.is_empty() { l.jwks = std::mem::take(&mut l.spaeter); }
        return (200, k.to_string());
    }
    if pfad == "/auth.openai.com/widerruf" {
        return (l.widerruf, String::new());
    }
    if ist(TAUSCHEN) {
        let neu = inhalt.contains("grant_type=refresh_token");
        if let Some(r) = if neu { &l.erneuern } else { &l.tausch } { return r.clone() }
        l.runde += 1;
        let r = l.runde;
        let ausweis = l.fertig.clone().unwrap_or_else(|| unterschrieben(&l, !neu));
        let warte = l.warte;
        let b = json!({ "access_token": format!("{ZUGANG}-{r}"), "refresh_token": format!("{ERNEUERUNG}-{r}"), "id_token": ausweis, "token_type": "Bearer", "expires_in": 3600, "scope": l.umfang, "earliest_refresh_at": 0 });
        drop(l);
        std::thread::sleep(Duration::from_millis(warte));
        return (200, b.to_string());
    }
    if pfad == "/openrouter.ai/api/v1/auth/keys" {
        return l.tausch.clone().unwrap_or((200, json!({ "key": "erfundener-schluessel" }).to_string()));
    }
    (404, String::new())
}

impl Server {
    fn neu(name: &str) -> Server {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let ort = format!("http://{}", l.local_addr().unwrap());
        let lage: Arc<Mutex<Lage>> = Arc::default();
        let hier = lage.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let hier = hier.clone();
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s);
                    let (mut erste, mut laenge) = (String::new(), 0);
                    r.read_line(&mut erste).unwrap();
                    loop {
                        let mut z = String::new();
                        if r.read_line(&mut z).unwrap() < 3 { break }
                        if let Some(n) = z.to_lowercase().strip_prefix("content-length:") { laenge = n.trim().parse().unwrap(); }
                    }
                    let mut b = vec![0; laenge];
                    r.read_exact(&mut b).unwrap();
                    let (status, text) = antworte(&hier, erste.split(' ').nth(1).unwrap(), String::from_utf8(b).unwrap());
                    let _ = r.get_mut().write_all(format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len()).as_bytes());
                });
            }
        });
        let ordner = std::env::temp_dir().join(format!("bp-anmeldung-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&ordner);
        std::fs::create_dir_all(&ordner).unwrap();
        Server { ort, lage, ordner }
    }

    fn stelle(&self, f: impl FnOnce(&mut Lage)) {
        f(&mut self.lage.lock().unwrap());
    }

    fn zahl(&self, enthaelt: &str) -> usize {
        self.lage.lock().unwrap().log.iter().filter(|(p, b)| p.contains(enthaelt) || b.contains(enthaelt)).count()
    }

    /// Ein Programm mit eigenem Browser. `browser` bekommt Rückadresse und Werte der Anfrage und schickt selbst, was es will.
    fn programm(&self, bund: &Bund, browser: impl Fn(&str, &dyn Fn(&str) -> String) + Send + Sync + 'static) -> Konten {
        let lage = self.lage.clone();
        let browser = Arc::new(browser);
        let mut k = Konten::neu(bund.clone(), Netz::lokal(&self.ort, Duration::from_secs(5)), Some(self.ordner.clone()), Box::new(move |u| {
            let u = tauri::Url::parse(u).unwrap();
            let werte: Vec<(String, String)> = u.query_pairs().into_owned().collect();
            let mut l = lage.lock().unwrap();
            l.log.push((format!("BROWSER {}{}", u.host_str().unwrap(), u.path()), u.query().unwrap().into()));
            l.nonce = werte.iter().find(|w| w.0 == "nonce").map(|w| w.1.clone()).unwrap_or_default();
            let browser = browser.clone();
            std::thread::spawn(move || {
                let w = |n: &str| werte.iter().find(|w| w.0 == n).map(|w| w.1.clone()).unwrap_or_default();
                let zurueck = if w("redirect_uri").is_empty() { w("callback_url") } else { w("redirect_uri") };
                browser(&zurueck, &w)
            });
            Ok(())
        }));
        k.frist = Duration::from_secs(8);
        k
    }

    /// Der übliche Weg: angemeldet und alles gut
    fn angemeldet(&self, bund: &Bund) -> Konten {
        let k = self.programm(bund, |z, w| drop(ruf(&format!("{z}?code=c1&client_id=oaiapp_1&state={}", w("state")))));
        k.anmelden().unwrap();
        k
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.ordner);
    }
}

/// Schickt genau diese Zeichen und liefert die Antwort. `None`, wenn niemand mehr lauscht.
fn roh(port: u16, was: &str) -> Option<String> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).ok()?;
    s.write_all(was.as_bytes()).ok()?;
    let mut t = String::new();
    s.read_to_string(&mut t).ok()?;
    Some(t)
}

fn ruf(adresse: &str) -> Option<String> {
    let u = tauri::Url::parse(adresse).unwrap();
    let ziel = &adresse[adresse.find(&format!(":{}", u.port().unwrap())).unwrap() + 1 + u.port().unwrap().to_string().len()..];
    roh(u.port().unwrap(), &format!("GET {ziel} HTTP/1.1\r\nHost: x\r\n\r\n"))
}

fn leer(b: &Bund) -> bool {
    let Bund::Pruefung(m) = b else { unreachable!() };
    m.lock().unwrap().is_empty()
}

/// Stellt den Ablauf des Zugangs um
fn altern(k: &Konten, sekunden: i64) {
    let mut s = k.satz().unwrap().unwrap();
    s.bis = jetzt() + sekunden;
    k.ablegen(&s).unwrap();
}

fn wert(k: &Konten) -> Result<String, String> {
    k.lesen(Anbieter::ChatGpt).map(|z| z.map(|z| z.wert().to_string()).unwrap_or_default())
}

#[test]
fn anmeldung_folgt_der_dokumentation() {
    let s = Server::neu("gut");
    let b = Bund::neu(true);
    let k = s.programm(&b, |z, w| {
        assert!(z.starts_with("http://127.0.0.1:") && z.ends_with("/auth/callback"));
        let seite = ruf(&format!("{z}?code=geheimer-code&client_id=oaiapp_1&state={}", w("state"))).unwrap();
        assert!(seite.contains("Zurück zu Buchhaltungspro") && !seite.contains("geheimer-code") && !seite.contains(&w("state")) && !seite.contains("oaiapp"));
        // Danach lauscht dort niemand mehr
        std::thread::sleep(Duration::from_millis(50));
        assert!(ruf(&format!("{z}?code=zweiter&client_id=oaiapp_1&state={}", w("state"))).is_none());
        s_ok();
    });
    static ZWEITER: AtomicBool = AtomicBool::new(false);
    fn s_ok() { ZWEITER.store(true, Ordering::Relaxed) }
    let r = k.anmelden().unwrap();
    assert_eq!(r, json!({ "angemeldet": true, "abgelaufen": false, "nutzung": true, "email": "erfunden@example.org" }));
    assert_eq!(wert(&k).unwrap(), format!("{ZUGANG}-1"));
    let l = s.lage.lock().unwrap().clone();
    let (wo, frage) = l.log.iter().find(|x| x.0.starts_with("BROWSER")).unwrap();
    assert_eq!(wo, "BROWSER auth.openai.com/api/accounts/authorize");
    let w = |t: &str, n: &str| tauri::Url::parse(&format!("http://x/?{t}")).unwrap().query_pairs().find(|p| p.0 == n).map(|p| p.1.into_owned());
    for (n, soll) in [("client_id", ERSTE_KENNUNG), ("agent_name_hint", "Buchhaltungspro"), ("response_type", "code"), ("scope", UMFANG), ("resource", RESSOURCE), ("code_challenge_method", "S256")] {
        assert_eq!(w(frage, n).as_deref(), Some(soll), "{n}");
    }
    assert!(w(frage, "id_token_hint").is_none() && w(frage, "login_hint").is_none());
    let tausch = &l.log.iter().find(|x| x.1.contains("authorization_code")).unwrap().1;
    for (n, soll) in [("client_id", "oaiapp_1"), ("code", "geheimer-code"), ("resource", RESSOURCE), ("redirect_uri", w(frage, "redirect_uri").unwrap().as_str())] {
        assert_eq!(w(tausch, n).as_deref(), Some(soll), "{n}");
    }
    assert_eq!(w(frage, "code_challenge"), Some(pkce(&w(tausch, "code_verifier").unwrap())));
    assert!(w(tausch, "client_secret").is_none() && w(tausch, "code_verifier").unwrap().len() == 43);
    // Die Gerätekennung bleibt über Neustarts gleich und ist eine UUID der Fassung 4
    let g = w(frage, "ext_agent_host_id").unwrap();
    assert!(g.starts_with("urn:uuid:") && g.as_bytes()[23] == b'4' && b"89ab".contains(&g.as_bytes()[28]), "{g}");
    assert_eq!(s.programm(&b, |_, _| ()).geraet().unwrap(), g);
    // Name und Bild werden nicht gespeichert, im Datenordner steht kein Token
    let Bund::Pruefung(m) = &b else { unreachable!() };
    let alles: String = m.lock().unwrap().values().cloned().collect();
    assert!(!alles.contains("Erfundener Name") && !alles.contains("bild.png"));
    for d in std::fs::read_dir(&s.ordner).unwrap().flatten() {
        let t = std::fs::read_to_string(d.path()).unwrap();
        assert!(!t.contains("erfunden") && !t.contains("geheimer"), "{:?}", d.path());
    }
    // Ein zweites Konto daneben gibt es nicht
    assert!(k.anmelden().unwrap_err().contains("schon angemeldet"));
    // Windows lehnt eine Verbindung zu einem geschlossenen Port erst nach rund zwei Sekunden ab
    let bis = Instant::now() + Duration::from_secs(10);
    while !ZWEITER.load(Ordering::Relaxed) && Instant::now() < bis {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(ZWEITER.load(Ordering::Relaxed), "der zweite Rückruf wurde abgewiesen");
}

#[test]
fn falsche_rueckrufe_beenden_und_verraten_nichts() {
    let s = Server::neu("falsch");
    let b = Bund::neu(true);
    let k = s.programm(&b, |z, w| {
        let (st, port) = (w("state"), tauri::Url::parse(z).unwrap().port().unwrap());
        let mut seiten = vec![];
        for ziel in [format!("/?code=c&client_id=oaiapp_1&state={st}"), format!("/auth/callback/x?code=c&state={st}"), "/auth/callback?code=c&client_id=oaiapp_1".into(), "/auth/callback?code=c&state=falsch".into(), "/auth/callback?error=access_denied&state=falsch".into(),
            "/auth/callback?error=access_denied".into(), format!("/auth/callback?state={st}&state=x&code=c"), format!("/auth/callback?code=a&code=b&client_id=oaiapp_1&state={st}"), "/favicon.ico".into()] {
            seiten.push(roh(port, &format!("GET {ziel} HTTP/1.1\r\n\r\n")).unwrap());
        }
        seiten.push(roh(port, &format!("POST /auth/callback?code=c&client_id=oaiapp_1&state={st} HTTP/1.1\r\n\r\n")).unwrap());
        seiten.push(roh(port, "Unsinn\r\n\r\n").unwrap());
        // Eine Leitung, die nichts sagt, hält den Empfänger nicht auf Dauer auf
        let stumm = TcpStream::connect(("127.0.0.1", port)).unwrap();
        seiten.push(ruf(&format!("{z}?code=c1&client_id=oaiapp_1&state={st}")).unwrap());
        drop(stumm);
        assert!(seiten.iter().all(|x| *x == seiten[0]), "jeder Aufruf bekommt dieselbe Seite");
        FERTIG.store(true, Ordering::Relaxed);
    });
    static FERTIG: AtomicBool = AtomicBool::new(false);
    assert_eq!(k.anmelden().unwrap()["angemeldet"], true);
    std::thread::sleep(Duration::from_millis(200));
    assert!(FERTIG.load(Ordering::Relaxed));
    assert_eq!(s.zahl("authorization_code"), 1);
}

#[test]
fn ungueltige_anmeldungen_hinterlassen_nichts() {
    type Aendern = fn(&mut Lage);
    let hmac = |l: &mut Lage| {
        // Der öffentliche Schlüssel als gemeinsames Geheimnis: ein bekannter Angriff auf schlechte Prüfungen
        let n = jwks(&[0])["keys"][0]["n"].as_str().unwrap().to_string();
        let mut h = Header::new(Algorithm::HS256);
        h.kid = Some("k1".into());
        l.fertig = Some(encode(&h, &json!({ "iss": AUSSTELLER, "aud": "oaiapp_1", "sub": "p", "exp": jetzt() + 600, "nonce": l.nonce }), &EncodingKey::from_secret(n.as_bytes()).unwrap()).unwrap());
    };
    let ohne = |l: &mut Lage| {
        let teil = |v: Value| URL_SAFE_NO_PAD.encode(v.to_string());
        l.fertig = Some(format!("{}.{}.", teil(json!({ "alg": "none", "kid": "k1" })), teil(json!({ "iss": AUSSTELLER, "aud": "oaiapp_1", "sub": "p", "exp": jetzt() + 600 }))));
    };
    let gut = "code=c1&client_id=oaiapp_1";
    let mut faelle: Vec<(&str, &str, &str, Aendern)> = vec![
        ("abgelehnt", "error=access_denied&error_description=geheimer-text", "abgelehnt", |_| ()),
        ("anderer Fehler", "error=server_error", "nicht geklappt", |_| ()),
        ("Kennung fehlt", "code=c1", "nicht vollständig", |_| ()),
        ("Kennung unverändert", "code=c1&client_id=dynamic_agent_client", "nicht vollständig", |_| ()),
        ("Code fehlt", "client_id=oaiapp_1", "nicht vollständig", |_| ()),
        ("Kennung fremd", "code=c1&client_id=oaiapp_2", "nicht prüfen", |_| ()),
        ("Code verbraucht", gut, "nicht geklappt", |l| l.tausch = Some((400, json!({ "error": "invalid_grant", "error_description": "geheimer-text" }).to_string()))),
        ("Störung", gut, "Störung", |l| l.tausch = Some((503, "geheimer-text".into()))),
        ("Unsinn", gut, "nicht geklappt", |l| l.tausch = Some((200, "geheimer-text".into()))),
        ("Token fehlt", gut, "nicht vollständig", |l| l.tausch = Some((200, json!({ "access_token": "erfunden" }).to_string()))),
        ("Schlüssel unbekannt", gut, "nicht prüfen", |l| l.jwks = vec![]),
        ("falsch unterschrieben", gut, "nicht prüfen", |l| l.unterschrift = 1),
    ];
    // Nur der Ausweis ist jeweils falsch
    let ausweise: [(&str, Aendern); 11] = [
        ("nonce falsch", |l| l.ausweis = json!({ "nonce": "falsch" })), ("nonce fehlt", |l| l.ausweis = json!({ "nonce": null })),
        ("Aussteller falsch", |l| l.ausweis = json!({ "iss": "https://auth.example.org" })), ("Aussteller fehlt", |l| l.ausweis = json!({ "iss": null })),
        ("Empfänger falsch", |l| l.ausweis = json!({ "aud": "oaiapp_9" })), ("Empfänger fehlt", |l| l.ausweis = json!({ "aud": null })), ("für mehrere", |l| l.ausweis = json!({ "aud": ["oaiapp_1", "oaiapp_9"] })),
        ("abgelaufen", |l| l.ausweis = json!({ "exp": jetzt() - 120 })), ("ohne Ablauf", |l| l.ausweis = json!({ "exp": null })), ("ohne Person", |l| l.ausweis = json!({ "sub": "" })), ("fremder Nutzer", |l| l.ausweis = json!({ "azp": "oaiapp_9" })),
    ];
    faelle.extend(ausweise.map(|(n, f)| (n, gut, "nicht prüfen", f)));
    for (name, rueck, wort, f) in faelle {
        let s = Server::neu("ungueltig");
        s.stelle(f);
        let b = Bund::neu(true);
        let k = s.programm(&b, move |z, w| drop(ruf(&format!("{z}?{rueck}&state={}", w("state")))));
        let e = k.anmelden().unwrap_err();
        assert!(e.contains(wort) && !e.contains("geheim") && !e.contains("erfunden") && !e.contains("oaiapp"), "{name}: {e}");
        assert!(leer(&b) && k.status().unwrap()["angemeldet"] == false && wert(&k) == Ok(String::new()), "{name}");
        assert_eq!(s.zahl("authorization_code") > 0, rueck.contains("code=") && rueck.contains("oaiapp"), "{name}");
    }
    for (name, f) in [("HS256", &hmac as &(dyn Fn(&mut Lage) + Sync)), ("ohne Unterschrift", &ohne)] {
        let mut l = Lage { nonce: "n".into(), ..Lage::default() };
        f(&mut l);
        let alle: JwkSet = serde_json::from_value(jwks(&[0])).unwrap();
        assert!(ausweis_pruefen(l.fertig.as_ref().unwrap(), "oaiapp_1", None, &alle).is_err(), "{name}");
    }
}

#[test]
fn fehlende_freigabe_und_gewechselter_schluessel() {
    let s = Server::neu("umfang");
    s.stelle(|l| { l.umfang = "openid profile email offline_access"; l.jwks = vec![]; l.spaeter = vec![0] });
    let b = Bund::neu(true);
    let k = s.angemeldet(&b);
    // Den Schlüssel gab es erst beim zweiten Nachsehen. Angemeldet ja, nutzen nein.
    assert_eq!((s.zahl("/jwks"), k.status().unwrap()["angemeldet"].clone(), k.status().unwrap()["nutzung"].clone()), (2, json!(true), json!(false)));
    assert!(wert(&k).unwrap_err().contains("fehlt die Freigabe"));
}

#[test]
fn abbruch_zeitablauf_und_belegter_port() {
    let s = Server::neu("abbruch");
    let b = Bund::neu(true);
    let port = Arc::new(Mutex::new(0));
    let p = port.clone();
    let mut k = s.programm(&b, move |z, _| *p.lock().unwrap() = tauri::Url::parse(z).unwrap().port().unwrap());
    std::thread::scope(|t| {
        let h = t.spawn(|| k.anmelden());
        while *port.lock().unwrap() == 0 { std::thread::sleep(Duration::from_millis(10)) }
        k.abbrechen();
        assert_eq!(h.join().unwrap(), Err(ABGEBROCHEN.into()));
    });
    assert!(roh(*port.lock().unwrap(), "GET / HTTP/1.1\r\n\r\n").is_none(), "nach dem Abbruch lauscht niemand");
    // Eine zweite Anmeldung beendet die erste
    *port.lock().unwrap() = 0;
    std::thread::scope(|t| {
        let h = t.spawn(|| k.anmelden());
        while *port.lock().unwrap() == 0 { std::thread::sleep(Duration::from_millis(10)) }
        let zwei = t.spawn(|| k.openrouter(None));
        assert_eq!(h.join().unwrap(), Err(ABGEBROCHEN.into()));
        std::thread::sleep(Duration::from_millis(100));
        k.abbrechen();
        assert!(zwei.join().unwrap().is_err());
    });
    k.frist = Duration::from_millis(200);
    assert_eq!(k.anmelden(), Err(ZU_SPAET.into()));
    assert!(roh(*port.lock().unwrap(), "GET / HTTP/1.1\r\n\r\n").is_none() && leer(&b));
    assert_eq!(FRIST, Duration::from_secs(300));
    // Hinter „localhost“ steht auf diesem Port schon jemand, nur über IPv6
    if let Ok(l) = TcpListener::bind((Ipv6Addr::LOCALHOST, 0)) {
        let p = l.local_addr().unwrap().port();
        assert!(belegt(p));
        drop(l);
        assert!(!belegt(p));
    }
    // Zwei Empfänger bekommen verschiedene Ports, beide nur auf 127.0.0.1
    let (a, c) = (empfaenger(false).unwrap(), empfaenger(true).unwrap());
    assert!(a.1 != c.1 && a.0.local_addr().unwrap().ip().to_string() == "127.0.0.1" && c.0.local_addr().unwrap().ip().to_string() == "127.0.0.1");
    // Ist OpenAI nicht erreichbar, öffnet sich gar kein Browser
    let k = Konten::neu(b, Netz::lokal("http://127.0.0.1:1", Duration::from_secs(5)), None, Box::new(|_| panic!("kein Browser")));
    assert!(k.anmelden().unwrap_err().contains("nicht erreichbar"));
}

#[test]
fn erneuern_nur_einmal_auch_aus_zwei_programmen() {
    let s = Server::neu("gleichzeitig");
    let b = Bund::neu(true);
    let (k, zweites) = (s.angemeldet(&b), s.programm(&b, |_, _| ()));
    assert_eq!((wert(&zweites).unwrap(), s.zahl("refresh_token&")), (format!("{ZUGANG}-1"), 0));
    altern(&k, 200);
    s.stelle(|l| l.warte = 150);
    std::thread::scope(|t| {
        let alle: Vec<_> = (0..12).map(|i| { let k = if i % 2 == 0 { &k } else { &zweites }; t.spawn(move || wert(k)) }).collect();
        for h in alle { assert_eq!(h.join().unwrap().unwrap(), format!("{ZUGANG}-2")); }
    });
    assert_eq!(s.zahl("grant_type=refresh_token"), 1);
    let l = s.lage.lock().unwrap().log.iter().find(|x| x.1.contains("grant_type=refresh_token")).unwrap().1.clone();
    assert!(l.contains(&format!("refresh_token={ERNEUERUNG}-1")) && l.contains("client_id=oaiapp_1") && l.contains("resource=") && !l.contains("scope="), "{l}");
    assert_eq!(k.satz().unwrap().unwrap().erneuerung, format!("{ERNEUERUNG}-2"));
    // OpenAI lehnt einen Zugang ab, der noch gelten müsste: Auch dann erneuert nur einer
    let alt = Zugang::Abo(format!("{ZUGANG}-2"));
    std::thread::scope(|t| {
        let alle: Vec<_> = [&k, &zweites, &k, &zweites].map(|k| t.spawn(|| k.erneuern(Anbieter::ChatGpt, &alt))).into_iter().collect();
        for h in alle { assert_eq!(h.join().unwrap().unwrap().unwrap().wert(), format!("{ZUGANG}-3")); }
    });
    assert_eq!(s.zahl("grant_type=refresh_token"), 2);
}

#[test]
fn erneuern_bei_stoerung_und_endgueltig_ungueltig() {
    let s = Server::neu("stoerung");
    let b = Bund::neu(true);
    let k = s.angemeldet(&b);
    let ohne_netz = Konten::neu(b.clone(), Netz::lokal("http://127.0.0.1:1", Duration::from_secs(5)), Some(s.ordner.clone()), Box::new(|_| Ok(())));
    // Der Zugang gilt noch kurz: Er wird weiter benutzt
    altern(&k, 100);
    assert_eq!(wert(&ohne_netz).unwrap(), format!("{ZUGANG}-1"));
    // Er ist abgelaufen: klare Meldung, die Anmeldung bleibt
    altern(&k, -5);
    assert!(wert(&ohne_netz).unwrap_err().contains("bleibt erhalten"));
    for (status, inhalt) in [(500, "<html>".to_string()), (503, "{}".into()), (429, "{}".into()), (400, json!({ "error": "temporarily_unavailable" }).to_string()), (200, "{}".into())] {
        s.stelle(|l| l.erneuern = Some((status, inhalt)));
        let e = wert(&k).unwrap_err();
        assert!(e.contains("bleibt erhalten") && k.status().unwrap()["angemeldet"] == true, "{status}: {e}");
    }
    s.stelle(|l| l.erneuern = None);
    assert_eq!(wert(&k).unwrap(), format!("{ZUGANG}-2"));
    // Ein neuer Ausweis für eine andere Person beendet die Anmeldung
    for (was, f) in ENDGUELTIG.map(|c| (c, json!({ "error": c }).to_string())).into_iter().chain([("im Objekt", json!({ "error": { "code": "refresh_token_reused" } }).to_string()), ("fremd", String::new())]) {
        let s = Server::neu("endgueltig");
        let b = Bund::neu(true);
        let k = s.angemeldet(&b);
        altern(&k, -5);
        s.stelle(|l| if f.is_empty() { l.ausweis = json!({ "sub": "person-2" }) } else { l.erneuern = Some((400, f)) });
        assert!(wert(&k).unwrap_err().contains("neu an"), "{was}");
        let vorher = s.zahl("grant_type=refresh_token");
        assert!(wert(&k).unwrap_err().contains("neu an") && s.zahl("grant_type=refresh_token") == vorher, "danach fragt die App nicht weiter bei OpenAI nach");
        let satz = k.satz().unwrap().unwrap();
        assert!(satz.zugang.is_empty() && satz.erneuerung.is_empty());
        assert_eq!((k.status().unwrap()["angemeldet"].clone(), k.status().unwrap()["abgelaufen"].clone()), (json!(false), json!(true)));
    }
}

#[test]
fn erneute_anmeldung_bleibt_beim_selben_konto() {
    for (rueck, person, gut) in [("code=c", "person-1", true), ("code=c&client_id=oaiapp_1", "person-1", true), ("code=c&client_id=oaiapp_2", "person-1", false), ("code=c", "person-2", false)] {
        let s = Server::neu("erneut");
        let b = Bund::neu(true);
        let k = s.angemeldet(&b);
        altern(&k, -5);
        s.stelle(|l| l.erneuern = Some((400, json!({ "error": "invalid_grant" }).to_string())));
        assert!(wert(&k).is_err());
        s.stelle(|l| { l.log.clear(); l.ausweis = json!({ "sub": person }) });
        let k = s.programm(&b, move |z, w| drop(ruf(&format!("{z}?{rueck}&state={}", w("state")))));
        assert_eq!(k.anmelden().is_ok(), gut, "{rueck} {person}");
        let l = s.lage.lock().unwrap().clone();
        let frage = &l.log.iter().find(|x| x.0.starts_with("BROWSER")).unwrap().1;
        assert!(frage.contains("client_id=oaiapp_1") && frage.contains("login_hint=erfunden%40example.org") && !frage.contains("agent_name_hint"));
        assert!(frage.contains("id_token_hint=") || cfg!(windows));
        assert_eq!(k.status().unwrap()["angemeldet"], gut);
        // Was für ein fremdes Konto ausgestellt wurde, gibt die App gleich wieder zurück
        assert_eq!(l.log.iter().any(|x| x.0.ends_with("/widerruf")), person == "person-2");
    }
}

#[test]
fn abmelden_loescht_immer_und_sagt_ob_widerrufen_ist() {
    for (status, netz, bestaetigt) in [(200, true, true), (500, true, false), (400, true, false), (200, false, false)] {
        let s = Server::neu("abmelden");
        let b = Bund::neu(true);
        let k = s.angemeldet(&b);
        s.stelle(|l| l.widerruf = status);
        let ohne = Konten::neu(b.clone(), Netz::lokal("http://127.0.0.1:1", Duration::from_secs(5)), Some(s.ordner.clone()), Box::new(|_| Ok(())));
        assert_eq!(if netz { &k } else { &ohne }.abmelden(), Ok(bestaetigt));
        assert!(leer(&b) && wert(&k) == Ok(String::new()));
        if netz {
            let l = s.lage.lock().unwrap().log.iter().find(|x| x.0.ends_with("/widerruf")).unwrap().1.clone();
            assert_eq!(l, format!("token={ERNEUERUNG}-1&token_type_hint=refresh_token&client_id=oaiapp_1"));
        }
        // Eine Anmeldung danach beginnt von vorn, auch mit einem anderen Konto
        s.stelle(|l| l.ausweis = json!({ "sub": "person-2", "email": "zweites@example.org" }));
        assert_eq!(s.angemeldet(&b).status().unwrap()["email"], "zweites@example.org");
    }
}

#[test]
fn openrouter_verbinden() {
    let s = Server::neu("openrouter");
    let b = Bund::neu(true);
    let k = s.programm(&b, |z, w| {
        assert!(z.starts_with("http://localhost:"));
        let port = tauri::Url::parse(z).unwrap().port().unwrap();
        // Ohne den Zufallswert im Pfad beendet auch eine Ablehnung nichts
        for ziel in ["/?error=access_denied", "/openrouter/x?error=access_denied", "/openrouter/x?code=c"] { roh(port, &format!("GET {ziel} HTTP/1.1\r\n\r\n")).unwrap(); }
        ruf(&format!("{z}?code=c&state=falsch")).unwrap();
        ruf(&format!("{z}?code=c")).unwrap();
        ruf(&format!("{z}?code=c1&state={}", w("state")));
    });
    k.openrouter(Some(5.5)).unwrap();
    assert_eq!(k.lesen(Anbieter::OpenRouter).unwrap().unwrap().wert(), "erfundener-schluessel");
    let l = s.lage.lock().unwrap().clone();
    let (wo, frage) = &l.log[0];
    assert!(wo == "BROWSER openrouter.ai/auth" && frage.contains("limit=5.5") && frage.contains("key_label=Buchhaltungspro") && frage.contains("code_challenge_method=S256"));
    let v: Value = serde_json::from_str(&l.log[1].1).unwrap();
    assert!(frage.contains(&format!("code_challenge={}&", pkce(v["code_verifier"].as_str().unwrap()))));
    assert_eq!((l.log.len(), &v["code"], &v["code_challenge_method"]), (2, &json!("c1"), &json!("S256")));
    for (rueck, tausch, wort) in [("error=access_denied", None, "abgelehnt"), ("code=c", Some((403, "geheim".to_string())), "nicht bestätigt"), ("code=c", Some((400, "geheim".into())), "nicht bestätigt"), ("code=c", Some((405, "geheim".into())), "nicht bestätigt"), ("code=c", Some((502, "geheim".into())), "Störung"), ("code=c", Some((200, "{}".into())), "nicht bestätigt")] {
        let s = Server::neu("openrouter-fehler");
        s.stelle(|l| l.tausch = tausch);
        let b = Bund::neu(true);
        // Bei einer Ablehnung fehlt `state`
        let k = s.programm(&b, move |z, w| drop(ruf(&if rueck.starts_with("error") { format!("{z}?{rueck}") } else { format!("{z}?{rueck}&state={}", w("state")) })));
        let e = k.openrouter(None).unwrap_err();
        assert!(e.contains(wort) && !e.contains("geheim") && leer(&b), "{e}");
        assert_eq!(s.zahl("limit="), 0);
    }
    for falsch in [0.0, -1.0, f64::NAN, 1e9] { assert!(k.openrouter(Some(falsch)).unwrap_err().contains("Limit")); }
}
