//! Anmeldung mit dem ChatGPT-Abo und Verbinden mit OpenRouter, beides im Browser des Systems.
//! Alles folgt den offiziellen Seiten von OpenAI und OpenRouter, Stand 26.12.2026, siehe docs/ENTWICKLUNG.md.
//! Tokens stehen nur im Schlüsselspeicher. Keine Meldung wiederholt etwas aus einer Adresse, einer Antwort oder einem Token.
use crate::{netz::Netz, tresor::Bund};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use bp_core::{
    anbieter::{url, Anbieter, Anfrage, Zugang},
    ki::{Antwort, Leitung, Stoerung, Tresor},
};
use jsonwebtoken::{decode, decode_header, jwk::{Jwk, JwkSet, PublicKeyUse}, AlgorithmFamily, DecodingKey, Validation};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Write},
    net::{Ipv6Addr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

const AUSSTELLER: &str = "https://auth.openai.com";
const ANMELDEN: &str = "https://auth.openai.com/api/accounts/authorize";
const TAUSCHEN: &str = "https://auth.openai.com/api/accounts/oauth/token";
const AUSKUNFT: &str = "https://auth.openai.com/.well-known/openid-configuration";
const RESSOURCE: &str = "https://api.openai.com/v1";
const UMFANG: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
/// Ohne diesen Teil des Umfangs bleibt die Anmeldung, die Nutzung ist aus
const NUTZUNG: &str = "chatgpt.tokens.use.direct";
/// Damit beginnt die erste Anmeldung. Danach gilt die Kennung, die OpenAI ausgibt.
const ERSTE_KENNUNG: &str = "dynamic_agent_client";
/// Nach diesen Fehlern gibt es nur noch eine neue Anmeldung
const ENDGUELTIG: [&str; 6] = ["invalid_grant", "invalid_refresh_token", "token_expired", "refresh_token_expired", "refresh_token_invalidated", "refresh_token_reused"];

/// Länger wartet die App nicht auf den Browser
const FRIST: Duration = Duration::from_secs(300);
/// So lange vor dem Ablauf holt die App einen neuen Zugang, in Sekunden
const VORLAUF: i64 = 300;
const SATZ: &str = "chatgpt";

const NEU: &str = "Deine Anmeldung bei ChatGPT gilt nicht mehr. Melde dich in den Einstellungen unter „AI-Zugriff“ neu an.";
const OHNE_NUTZUNG: &str = "Bei deiner Anmeldung fehlt die Freigabe, dein ChatGPT-Abo zu nutzen. Melde dich ab und neu an und stimme ihr im Browser zu.";
const ABGEBROCHEN: &str = "Anmeldung abgebrochen.";
const ZU_SPAET: &str = "Im Browser kam fünf Minuten lang keine Bestätigung. Beginne noch einmal.";
const NICHT_GEKLAPPT: &str = "Die Anmeldung hat nicht geklappt. Beginne noch einmal.";

/// Alles, was zu einer Anmeldung gehört. Es liegt nur im Schlüsselspeicher und wird immer als Ganzes ersetzt.
#[derive(Serialize, Deserialize, Clone, Default)]
struct Satz {
    kennung: String,
    /// Die Person bei OpenAI. Die E-Mail dient nur der Anzeige.
    person: String,
    email: String,
    ausweis: String,
    zugang: String,
    erneuerung: String,
    /// Ablauf des Zugangs, Sekunden seit 1970
    bis: i64,
    nutzung: bool,
    /// Endgültig ungültig. Kennung und Ausweis bleiben für die neue Anmeldung.
    ende: bool,
}

#[derive(Deserialize)]
struct Ausweis {
    sub: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    nonce: String,
    #[serde(default)]
    azp: String,
    aud: Value,
}

/// Wo OpenAI Schlüssel und Widerruf anbietet
struct Auskunft {
    schluessel: String,
    widerruf: Option<String>,
}

enum Fehlschlag {
    /// Die Anmeldung gilt nicht mehr
    Ende,
    /// Später noch einmal, die Anmeldung bleibt
    Spaeter(String),
}

/// Solange es lebt, erneuert niemand sonst, auch kein zweites Fenster und kein anderes Programm
struct Sperre<'a> {
    _hier: MutexGuard<'a, ()>,
    _ueberall: Option<File>,
}

type Oeffner = Box<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

pub struct Konten {
    pub bund: Bund,
    netz: Netz,
    /// Datenordner für die Gerätekennung und die Sperre
    ordner: Option<PathBuf>,
    sperre: Mutex<()>,
    abbruch: Mutex<Arc<AtomicBool>>,
    oeffner: Oeffner,
    frist: Duration,
}

fn jetzt() -> i64 {
    chrono::Utc::now().timestamp()
}

fn zufall<const N: usize>() -> Result<[u8; N], String> {
    let mut b = [0; N];
    getrandom::fill(&mut b).map_err(|_| "Dein System liefert gerade keine Zufallszahlen.")?;
    Ok(b)
}

/// 256 Bit Zufall in Zeichen, die in jede Adresse passen
fn marke() -> Result<String, String> {
    Ok(URL_SAFE_NO_PAD.encode(zufall::<32>()?))
}

fn pkce(geheim: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(geheim))
}

fn paare(l: &[(&str, &str)]) -> String {
    l.iter().map(|(k, v)| format!("{k}={}", url(v))).collect::<Vec<_>>().join("&")
}

/// Der Fehlercode einer Antwort, egal ob er als Text oder in einem Objekt steht. Er wird nur verglichen, nie gezeigt.
fn code(r: &Antwort) -> String {
    let v: Value = serde_json::from_str(&r.inhalt).unwrap_or_default();
    [&v["error"], &v["error"]["code"], &v["code"]].iter().find_map(|x| x.as_str()).unwrap_or("").to_string()
}

fn gut(r: &Antwort) -> bool {
    (200..300).contains(&r.status)
}

fn nicht_erreichbar(wer: &str, s: Stoerung) -> String {
    match s {
        Stoerung::Zeit => format!("{wer} hat nicht rechtzeitig geantwortet. Versuche es später noch einmal."),
        Stoerung::Netz => format!("{wer} ist gerade nicht erreichbar. Versuche es später noch einmal."),
    }
}

// ---- Empfänger für den Rückruf aus dem Browser ----

/// Für jeden Aufruf dieselbe Seite. Sie verrät nicht, ob er gültig war, und nennt nichts aus der Adresse.
const SEITE: &str = "<!doctype html><html lang=\"de\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>Buchhaltungspro</title><body style=\"font:17px/1.5 system-ui,sans-serif;max-width:26em;margin:18vh auto;padding:0 1.5em\"><h1 style=\"font-size:1.4em\">Zurück zu Buchhaltungspro</h1><p>Du kannst dieses Fenster schließen. In der App siehst du, wie es weitergeht.</p></body></html>";

/// Werte aus dem Rückruf. Kommt ein Name doppelt vor, zählt der ganze Rückruf nicht.
struct Rueckruf(Vec<(String, String)>);

impl Rueckruf {
    fn wert(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty())
    }
}

/// Liest höchstens den Kopf einer Anfrage und höchstens zwei Sekunden lang. Liefert Pfad und Werte eines GET.
fn lies(s: &mut TcpStream) -> Option<(String, Rueckruf)> {
    let bis = Instant::now() + Duration::from_secs(2);
    let mut kopf = vec![];
    let mut teil = [0; 2048];
    while !kopf.windows(4).any(|w| w == b"\r\n\r\n") {
        let rest = bis.checked_duration_since(Instant::now()).filter(|d| !d.is_zero())?;
        s.set_read_timeout(Some(rest)).ok()?;
        let n = s.read(&mut teil).ok().filter(|n| *n > 0)?;
        kopf.extend_from_slice(&teil[..n]);
        if kopf.len() > 16_384 {
            return None;
        }
    }
    let kopf = String::from_utf8(kopf).ok()?;
    let mut zeile = kopf.lines().next()?.split(' ');
    if zeile.next()? != "GET" {
        return None;
    }
    let ziel = zeile.next()?.strip_prefix('/')?;
    let u = tauri::Url::parse(&format!("http://127.0.0.1/{ziel}")).ok()?;
    let werte: Vec<(String, String)> = u.query_pairs().into_owned().collect();
    let doppelt = werte.iter().enumerate().any(|(i, a)| werte[..i].iter().any(|b| a.0 == b.0));
    (!doppelt).then(|| (u.path().to_string(), Rueckruf(werte)))
}

/// Steht hinter `localhost` mit diesem Port schon ein anderes Programm? Browser versuchen dort zuerst IPv6.
fn belegt(port: u16) -> bool {
    TcpStream::connect_timeout(&(Ipv6Addr::LOCALHOST, port).into(), Duration::from_millis(150)).is_ok()
}

fn empfaenger(localhost: bool) -> Result<(TcpListener, u16), String> {
    for _ in 0..10 {
        // Das System vergibt einen freien Port, erreichbar nur von diesem Rechner
        let Ok(l) = TcpListener::bind("127.0.0.1:0") else { continue };
        let Ok(port) = l.local_addr().map(|a| a.port()) else { continue };
        if !(localhost && belegt(port)) && l.set_nonblocking(true).is_ok() {
            return Ok((l, port));
        }
    }
    Err("Auf diesem Rechner ließ sich kein Empfänger für die Antwort des Browsers öffnen.".into())
}

/// Wartet auf genau einen gültigen Rückruf und schließt dann. Alles andere bekommt dieselbe Seite und ändert nichts.
fn warten(l: TcpListener, bis: Instant, abbruch: &AtomicBool, gueltig: impl Fn(&str, &Rueckruf) -> bool) -> Result<Rueckruf, String> {
    loop {
        if abbruch.load(Ordering::Relaxed) {
            return Err(ABGEBROCHEN.into());
        }
        if Instant::now() >= bis {
            return Err(ZU_SPAET.into());
        }
        let Ok((mut s, _)) = l.accept() else {
            std::thread::sleep(Duration::from_millis(40));
            continue;
        };
        let _ = s.set_nonblocking(false);
        let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
        let r = lies(&mut s);
        let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{SEITE}", SEITE.len()).as_bytes());
        let _ = s.shutdown(std::net::Shutdown::Write);
        if let Some((_, r)) = r.filter(|(pfad, r)| gueltig(pfad, r)) {
            return Ok(r);
        }
    }
}

// ---- Ausweis prüfen ----

#[derive(Debug, PartialEq)]
enum Pruefung {
    /// Der Schlüssel zur Unterschrift ist nicht dabei. Vielleicht hat OpenAI ihn gerade gewechselt.
    SchluesselFehlt,
    Ungueltig,
}

/// Prüft Unterschrift, Aussteller, Empfänger, Ablauf und bei einer Anmeldung die `nonce`. Die Kryptografie macht `jsonwebtoken`.
fn ausweis_pruefen(token: &str, kennung: &str, nonce: Option<&str>, alle: &JwkSet) -> Result<Ausweis, Pruefung> {
    let kopf = decode_header(token).map_err(|_| Pruefung::Ungueltig)?;
    let zum_pruefen: Vec<&Jwk> = alle.keys.iter().filter(|k| !matches!(k.common.public_key_use, Some(PublicKeyUse::Encryption))).collect();
    let jwk = match &kopf.kid {
        Some(id) => zum_pruefen.into_iter().find(|k| k.common.key_id.as_ref() == Some(id)),
        None => Some(zum_pruefen).filter(|l| l.len() == 1).map(|l| l[0]),
    }.ok_or(Pruefung::SchluesselFehlt)?;
    let k = DecodingKey::from_jwk(jwk).map_err(|_| Pruefung::Ungueltig)?;
    // Der Schlüssel bestimmt das Verfahren, nicht das Token. Ein öffentlicher Schlüssel darf nie als gemeinsames Geheimnis zählen.
    if k.family() == AlgorithmFamily::Hmac {
        return Err(Pruefung::Ungueltig);
    }
    let mut v = Validation::new_for_family(k.family());
    v.set_issuer(&[AUSSTELLER]);
    v.set_audience(&[kennung]);
    v.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    let a = decode::<Ausweis>(token, &k, &v).map_err(|_| Pruefung::Ungueltig)?.claims;
    let mehrere = a.aud.as_array().is_some_and(|l| l.len() > 1);
    let gut = !a.sub.is_empty() && nonce.is_none_or(|n| a.nonce == n) && (a.azp.is_empty() && !mehrere || a.azp == kennung);
    if gut { Ok(a) } else { Err(Pruefung::Ungueltig) }
}

impl Konten {
    pub fn neu(bund: Bund, netz: Netz, ordner: Option<PathBuf>, oeffner: Oeffner) -> Konten {
        Konten { bund, netz: netz.mit_frist(Duration::from_secs(30)), ordner, sperre: Mutex::default(), abbruch: Mutex::default(), oeffner, frist: FRIST }
    }

    fn satz(&self) -> Result<Option<Satz>, String> {
        Ok(self.bund.satz_lesen(SATZ)?.and_then(|s| serde_json::from_str(&s).ok()))
    }

    fn ablegen(&self, s: &Satz) -> Result<(), String> {
        let text = serde_json::to_string(s).map_err(|_| NICHT_GEKLAPPT)?;
        // Der alte Erneuerungswert ist nach einer Erneuerung verbraucht, deshalb ein zweiter Versuch
        self.bund.satz_setzen(SATZ, &text).or_else(|_| self.bund.satz_setzen(SATZ, &text))
    }

    fn sperren(&self) -> Result<Sperre<'_>, String> {
        let hier = self.sperre.lock().unwrap_or_else(|e| e.into_inner());
        let ueberall = match &self.ordner {
            None => None,
            Some(d) => {
                let nein = |_| "Der Datenordner lässt sich gerade nicht beschreiben.".to_string();
                std::fs::create_dir_all(d).map_err(nein)?;
                let f = File::create(d.join("anmeldung.sperre")).map_err(nein)?;
                f.lock().map_err(nein)?;
                Some(f)
            }
        };
        Ok(Sperre { _hier: hier, _ueberall: ueberall })
    }

    /// Kennung dieser Installation, einmal erzeugt und dann immer gleich. Sie steht neben der Datenbank und damit in keiner Sicherung.
    fn geraet(&self) -> Result<String, String> {
        let _s = self.sperren()?;
        let datei = self.ordner.as_ref().map(|d| d.join("geraet.txt"));
        let gut = |s: &String| s.len() == 45 && s.starts_with("urn:uuid:") && s[9..].chars().all(|c| c.is_ascii_hexdigit() || c == '-');
        if let Some(s) = datei.as_ref().and_then(|d| std::fs::read_to_string(d).ok()).filter(gut) {
            return Ok(s);
        }
        // UUID der Fassung 4: 122 Bit Zufall, der Rest nennt Fassung und Variante
        let mut b = zufall::<16>()?;
        b[6] = b[6] & 0x0f | 0x40;
        b[8] = b[8] & 0x3f | 0x80;
        let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
        let s = format!("urn:uuid:{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]);
        if let Some(d) = datei {
            std::fs::write(d, &s).map_err(|_| "Der Datenordner lässt sich gerade nicht beschreiben.")?;
        }
        Ok(s)
    }

    fn hole(&self, adresse: &str) -> Result<Value, String> {
        let r = self.netz.senden(&Anfrage { url: adresse.into(), kopf: vec![], inhalt: None, strom: false }).map_err(|s| nicht_erreichbar("OpenAI", s))?;
        Some(r).filter(gut).and_then(|r| serde_json::from_str(&r.inhalt).ok()).ok_or_else(|| "OpenAI hat gerade eine Störung. Versuche es später noch einmal.".into())
    }

    fn formular(&self, adresse: &str, felder: &[(&str, &str)]) -> Result<Antwort, Stoerung> {
        self.netz.senden(&Anfrage { url: adresse.into(), kopf: vec![("Content-Type", "application/x-www-form-urlencoded".into())], inhalt: Some(paare(felder)), strom: false })
    }

    fn auskunft(&self) -> Result<Auskunft, String> {
        let v = self.hole(AUSKUNFT)?;
        let ort = |k: &str| v[k].as_str().filter(|u| u.starts_with("https://")).map(String::from);
        match ort("jwks_uri") {
            Some(schluessel) if v["issuer"] == AUSSTELLER => Ok(Auskunft { schluessel, widerruf: ort("revocation_endpoint") }),
            _ => Err(NICHT_GEKLAPPT.into()),
        }
    }

    fn schluessel(&self, a: &Auskunft) -> Result<JwkSet, String> {
        serde_json::from_value(self.hole(&a.schluessel)?).map_err(|_| NICHT_GEKLAPPT.into())
    }

    /// Bricht eine laufende Anmeldung ab und liefert die Marke für die nächste
    fn beginnen(&self) -> Arc<AtomicBool> {
        let neu = Arc::new(AtomicBool::new(false));
        std::mem::replace(&mut *self.abbruch.lock().unwrap_or_else(|e| e.into_inner()), neu.clone()).store(true, Ordering::Relaxed);
        neu
    }

    pub fn abbrechen(&self) {
        self.abbruch.lock().unwrap_or_else(|e| e.into_inner()).store(true, Ordering::Relaxed);
    }

    // ---- ChatGPT ----

    /// Was die Oberfläche wissen darf
    pub fn status(&self) -> Result<Value, String> {
        Ok(match self.satz()? {
            None => json!({ "angemeldet": false, "abgelaufen": false }),
            Some(s) => json!({ "angemeldet": !s.ende, "abgelaufen": s.ende, "nutzung": s.nutzung, "email": s.email }),
        })
    }

    /// Meldet im Browser an und wartet auf die Rückkehr. Läuft bis zum Ergebnis, zum Abbruch oder zum Ende der Frist.
    pub fn anmelden(&self) -> Result<Value, String> {
        let abbruch = self.beginnen();
        let bisher = self.satz()?;
        if bisher.as_ref().is_some_and(|s| !s.ende) {
            return Err("Du bist schon angemeldet. Für ein anderes Konto melde dich zuerst ab.".into());
        }
        let geraet = self.geraet()?;
        // Scheitert schon das, muss niemand umsonst durch den Browser
        let auskunft = self.auskunft()?;
        let mut alle = self.schluessel(&auskunft)?;
        let (state, nonce, geheim) = (marke()?, marke()?, marke()?);
        let (l, port) = empfaenger(false)?;
        let zurueck = format!("http://127.0.0.1:{port}/auth/callback");
        let pruefwert = pkce(&geheim);
        let mut felder = vec![
            ("client_id", bisher.as_ref().map_or(ERSTE_KENNUNG, |s| &s.kennung)), ("ext_agent_host_id", &geraet), ("response_type", "code"), ("redirect_uri", &zurueck), ("scope", UMFANG),
            ("resource", RESSOURCE), ("state", &state), ("nonce", &nonce), ("code_challenge_method", "S256"), ("code_challenge", &pruefwert),
        ];
        match &bisher {
            None => felder.push(("agent_name_hint", "Buchhaltungspro")),
            Some(s) => {
                if !s.email.is_empty() {
                    felder.push(("login_hint", &s.email));
                }
                // Windows reicht nur kurze Adressen an den Browser weiter. Der Hinweis ist dann verzichtbar, die Person prüft die App selbst.
                if !cfg!(windows) || paare(&felder).len() + s.ausweis.len() < 1900 {
                    felder.push(("id_token_hint", &s.ausweis));
                }
            }
        }
        (self.oeffner)(&format!("{ANMELDEN}?{}", paare(&felder)))?;
        let r = warten(l, Instant::now() + self.frist, &abbruch, |pfad, r| pfad == "/auth/callback" && r.wert("state") == Some(&state))?;
        match r.wert("error") {
            Some("access_denied") => return Err("Du hast im Browser abgelehnt. Es wurde nichts verbunden.".into()),
            Some(_) => return Err(NICHT_GEKLAPPT.into()),
            None => {}
        }
        let kennung_gut = |k: &str| k != ERSTE_KENNUNG && k.len() <= 200 && k.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        let unvollstaendig = "OpenAI hat die Anmeldung nicht vollständig bestätigt. Beginne noch einmal.";
        let kennung = match (r.wert("client_id"), &bisher) {
            (Some(k), Some(s)) if k != s.kennung => return Err("Die Bestätigung gehört zu einer anderen Anmeldung. Beginne noch einmal.".into()),
            (_, Some(s)) => s.kennung.clone(),
            (Some(k), None) if kennung_gut(k) => k.to_string(),
            _ => return Err(unvollstaendig.into()),
        };
        let einmal = r.wert("code").ok_or(unvollstaendig)?;
        let r = self.formular(TAUSCHEN, &[("grant_type", "authorization_code"), ("client_id", &kennung), ("code", einmal), ("code_verifier", &geheim), ("redirect_uri", &zurueck), ("resource", RESSOURCE)]).map_err(|s| nicht_erreichbar("OpenAI", s))?;
        if !gut(&r) {
            return Err(if r.status >= 500 { "OpenAI hat gerade eine Störung. Versuche es später noch einmal." } else { NICHT_GEKLAPPT }.into());
        }
        let v: Value = serde_json::from_str(&r.inhalt).map_err(|_| NICHT_GEKLAPPT)?;
        let feld = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(String::from);
        let (Some(zugang), Some(erneuerung), Some(ausweis)) = (feld("access_token"), feld("refresh_token"), feld("id_token")) else { return Err(unvollstaendig.into()) };
        let mut geprueft = ausweis_pruefen(&ausweis, &kennung, Some(&nonce), &alle);
        if matches!(geprueft, Err(Pruefung::SchluesselFehlt)) {
            alle = self.schluessel(&auskunft)?;
            geprueft = ausweis_pruefen(&ausweis, &kennung, Some(&nonce), &alle);
        }
        let person = geprueft.map_err(|_| "Die Bestätigung von OpenAI ließ sich nicht prüfen. Aus Sicherheitsgründen wurde nichts gespeichert.")?;
        if bisher.as_ref().is_some_and(|s| s.person != person.sub) {
            self.widerrufen(&auskunft, &kennung, &erneuerung);
            return Err("Das ist ein anderes Konto als bisher. Melde dich zuerst ab, dann kannst du wechseln.".into());
        }
        let s = Satz { kennung, person: person.sub, email: person.email.chars().filter(|c| !c.is_control()).take(200).collect(), ausweis, zugang, erneuerung, bis: ablauf(&v), nutzung: umfang(&v).unwrap_or(false), ende: false };
        let _sperre = self.sperren()?;
        if abbruch.load(Ordering::Relaxed) {
            self.widerrufen(&auskunft, &s.kennung, &s.erneuerung);
            return Err(ABGEBROCHEN.into());
        }
        self.ablegen(&s)?;
        drop(_sperre);
        self.status()
    }

    /// Liefert, ob OpenAI den Widerruf bestätigt hat
    fn widerrufen(&self, a: &Auskunft, kennung: &str, erneuerung: &str) -> bool {
        let Some(ort) = &a.widerruf else { return false };
        self.formular(ort, &[("token", erneuerung), ("token_type_hint", "refresh_token"), ("client_id", kennung)]).is_ok_and(|r| r.status == 200)
    }

    /// Widerruft bei OpenAI und löscht hier in jedem Fall. Liefert, ob der Widerruf bestätigt ist.
    pub fn abmelden(&self) -> Result<bool, String> {
        self.abbrechen();
        let _sperre = self.sperren()?;
        // Ein unlesbarer Satz lässt sich nicht widerrufen, gelöscht wird er trotzdem
        let bestaetigt = match self.satz() {
            Ok(Some(s)) if !s.erneuerung.is_empty() => self.auskunft().is_ok_and(|a| self.widerrufen(&a, &s.kennung, &s.erneuerung)),
            Ok(_) => true,
            Err(_) => false,
        };
        self.bund.satz_weg(SATZ)?;
        Ok(bestaetigt)
    }

    /// Der gültige Zugang. Kurz vor dem Ablauf holt genau einer einen neuen, alle anderen warten und nehmen dessen Ergebnis.
    /// `abgelehnt` ist ein Zugang, den OpenAI trotz gültiger Zeit nicht mehr annimmt.
    fn abo(&self, abgelehnt: Option<&str>) -> Result<Option<Zugang>, String> {
        let nutzbar = |s: &Satz| if s.ende { Err(NEU.to_string()) } else if !s.nutzung { Err(OHNE_NUTZUNG.to_string()) } else { Ok(()) };
        let frisch = |s: &Satz| s.bis - jetzt() > VORLAUF && abgelehnt != Some(&s.zugang);
        let Some(s) = self.satz()? else { return Ok(None) };
        nutzbar(&s)?;
        if frisch(&s) {
            return Ok(Some(Zugang::Abo(s.zugang)));
        }
        let _sperre = self.sperren()?;
        let Some(mut s) = self.satz()? else { return Ok(None) };
        nutzbar(&s)?;
        if frisch(&s) {
            return Ok(Some(Zugang::Abo(s.zugang)));
        }
        match self.erneuert(&s) {
            Ok(neu) => {
                self.ablegen(&neu)?;
                nutzbar(&neu)?;
                Ok(Some(Zugang::Abo(neu.zugang)))
            }
            Err(Fehlschlag::Ende) => {
                (s.zugang, s.erneuerung, s.ende) = (String::new(), String::new(), true);
                self.ablegen(&s)?;
                Err(NEU.into())
            }
            // Der bisherige gilt noch ein paar Minuten
            Err(Fehlschlag::Spaeter(_)) if abgelehnt.is_none() && s.bis > jetzt() => Ok(Some(Zugang::Abo(s.zugang))),
            Err(Fehlschlag::Spaeter(m)) => Err(m),
        }
    }

    fn erneuert(&self, s: &Satz) -> Result<Satz, Fehlschlag> {
        let r = self.formular(TAUSCHEN, &[("grant_type", "refresh_token"), ("client_id", &s.kennung), ("refresh_token", &s.erneuerung), ("resource", RESSOURCE)]).map_err(|x| Fehlschlag::Spaeter(format!("{} Deine Anmeldung bleibt erhalten.", nicht_erreichbar("OpenAI", x))))?;
        let spaeter = || Fehlschlag::Spaeter("OpenAI hat gerade eine Störung. Versuche es später noch einmal. Deine Anmeldung bleibt erhalten.".into());
        if !gut(&r) {
            return Err(if ENDGUELTIG.contains(&code(&r).as_str()) { Fehlschlag::Ende } else { spaeter() });
        }
        let v: Value = serde_json::from_str(&r.inhalt).map_err(|_| spaeter())?;
        let feld = |k: &str| v[k].as_str().filter(|x| !x.is_empty()).map(String::from);
        let mut neu = Satz { zugang: feld("access_token").ok_or_else(spaeter)?, bis: ablauf(&v), nutzung: umfang(&v).unwrap_or(s.nutzung), ..s.clone() };
        if let Some(e) = feld("refresh_token") {
            neu.erneuerung = e;
        }
        // Auch ein neuer Ausweis zählt nur geprüft. Ist OpenAI dafür gerade nicht erreichbar, bleibt der alte, die neuen Tokens gelten trotzdem.
        if let (Some(a), Ok(alle)) = (feld("id_token"), self.auskunft().and_then(|x| self.schluessel(&x))) {
            match ausweis_pruefen(&a, &s.kennung, None, &alle) {
                Ok(p) if p.sub == s.person => neu.ausweis = a,
                Err(Pruefung::SchluesselFehlt) => {}
                _ => return Err(Fehlschlag::Ende),
            }
        }
        Ok(neu)
    }

    // ---- OpenRouter ----

    /// Holt im Browser einen Schlüssel für OpenRouter, auf Wunsch mit einem Limit in US-Dollar, und hinterlegt ihn.
    pub fn openrouter(&self, limit: Option<f64>) -> Result<(), String> {
        if limit.is_some_and(|l| !l.is_finite() || l <= 0.0 || l > 100_000.0) {
            return Err("Das Limit ist eine Zahl über 0, zum Beispiel 5.".into());
        }
        let abbruch = self.beginnen();
        let (state, geheim) = (marke()?, marke()?);
        let (l, port) = empfaenger(true)?;
        // Bei einer Ablehnung schickt OpenRouter `state` nicht mit. Deshalb trägt schon der Pfad einen Zufallswert.
        let pfad = format!("/openrouter/{}", marke()?);
        let zurueck = format!("http://localhost:{port}{pfad}");
        let (pruefwert, dollar) = (pkce(&geheim), limit.map(|l| l.to_string()));
        let mut felder = vec![("callback_url", zurueck.as_str()), ("code_challenge", &pruefwert), ("code_challenge_method", "S256"), ("state", &state), ("key_label", "Buchhaltungspro")];
        if let Some(d) = &dollar {
            felder.push(("limit", d));
        }
        (self.oeffner)(&format!("https://openrouter.ai/auth?{}", paare(&felder)))?;
        let r = warten(l, Instant::now() + self.frist, &abbruch, |p, r| p == pfad && (r.wert("state") == Some(&state) || r.wert("state").is_none() && r.wert("error").is_some()))?;
        if r.wert("error").is_some() {
            return Err("Im Browser wurde abgelehnt. Es wurde nichts verbunden.".into());
        }
        let einmal = r.wert("code").ok_or(NICHT_GEKLAPPT)?;
        let inhalt = json!({ "code": einmal, "code_verifier": geheim, "code_challenge_method": "S256" }).to_string();
        let r = self.netz.senden(&Anfrage { url: "https://openrouter.ai/api/v1/auth/keys".into(), kopf: vec![("Content-Type", "application/json".into())], inhalt: Some(inhalt), strom: false }).map_err(|s| nicht_erreichbar("OpenRouter", s))?;
        let v: Value = serde_json::from_str(&r.inhalt).unwrap_or_default();
        let schluessel = v["key"].as_str().filter(|k| gut(&r) && !k.is_empty()).ok_or(if r.status >= 500 { "OpenRouter hat gerade eine Störung. Versuche es später noch einmal." } else { "OpenRouter hat die Verbindung nicht bestätigt. Beginne noch einmal." })?;
        if abbruch.load(Ordering::Relaxed) {
            return Err(ABGEBROCHEN.into());
        }
        self.bund.setzen(Anbieter::OpenRouter, schluessel).map(|_| ())
    }
}

/// Ablauf des neuen Zugangs. Nennt OpenAI keinen, gilt die dokumentierte Stunde.
fn ablauf(v: &Value) -> i64 {
    jetzt() + v["expires_in"].as_i64().filter(|s| (1..=86_400).contains(s)).unwrap_or(3600)
}

fn umfang(v: &Value) -> Option<bool> {
    v["scope"].as_str().map(|s| s.split(' ').any(|x| x == NUTZUNG))
}

impl Tresor for Konten {
    fn lesen(&self, a: Anbieter) -> Result<Option<Zugang>, String> {
        if a.abo() { self.abo(None) } else { self.bund.schluessel(a) }
    }

    fn erneuern(&self, a: Anbieter, alt: &Zugang) -> Result<Option<Zugang>, String> {
        if a.abo() { self.abo(Some(alt.wert())) } else { Ok(None) }
    }
}

#[cfg(test)]
#[path = "anmeldung_tests.rs"]
mod tests;
