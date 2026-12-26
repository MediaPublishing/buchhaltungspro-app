//! Die Leitung zu den AI-Anbietern. Ob etwas hinausgehen darf, entscheidet core/src/ki.rs, bevor hier etwas ankommt.
use bp_core::{
    anbieter::{Anfrage, Strom},
    ki::{Antwort, Leitung, Stoerung},
};
use std::time::Duration;

pub const VERBINDEN: Duration = Duration::from_secs(15);
/// Große Modelle denken lange nach
const ANTWORTEN: Duration = Duration::from_secs(180);
const MAX_ANTWORT: usize = 4_000_000;

enum Ziel {
    Internet,
    /// Nur Prüfungen: ein Server auf diesem Rechner. Der Name des Anbieters steht dann am Anfang des Pfads.
    Lokal(String),
    /// Prüfungen ohne nachgestellten Server erreichen niemanden
    Zu,
}

pub struct Netz {
    ziel: Ziel,
    zeit: Duration,
}

impl Netz {
    /// Eine Prüfung sendet nie etwas ins Internet, egal was sie anklickt. Den nachgestellten Server kennen nur Entwicklungsfassungen.
    pub fn neu(pruefung: bool) -> Netz {
        let lokal = if cfg!(debug_assertions) { std::env::var("BP_PRUEF_AI").ok() } else { None };
        let ziel = match lokal {
            _ if !pruefung => Ziel::Internet,
            Some(b) if b.starts_with("http://127.0.0.1:") => Ziel::Lokal(b),
            _ => Ziel::Zu,
        };
        Netz { ziel, zeit: ANTWORTEN }
    }

    /// Dieselbe Leitung mit eigener Frist, zum Beispiel für die Anmeldung
    pub fn mit_frist(self, zeit: Duration) -> Netz {
        Netz { zeit, ..self }
    }

    #[cfg(test)]
    pub fn lokal(ort: &str, zeit: Duration) -> Netz {
        Netz { ziel: Ziel::Lokal(ort.into()), zeit }
    }

    async fn hol(&self, a: &Anfrage, ziel: &str) -> Result<Antwort, reqwest::Error> {
        // Wer zuerst eine Verbindung braucht, legt die Verschlüsselung fest, genauso macht es die Suche nach Updates
        if rustls::crypto::CryptoProvider::get_default().is_none() {
            // Eine zweite Verschlüsselungsbibliothek nur dafür lohnt sich nicht
            #[allow(deprecated)]
            let _ = rustls::crypto::ring::default_provider().install_default();
        }
        // Ohne Umleitungen, sonst ginge der Schlüssel an eine andere Adresse
        let c = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).connect_timeout(VERBINDEN).timeout(self.zeit).https_only(matches!(self.ziel, Ziel::Internet)).build()?;
        let mut q = if a.inhalt.is_some() { c.post(ziel) } else { c.get(ziel) };
        for (k, v) in &a.kopf {
            q = q.header(*k, v);
        }
        if let Some(b) = &a.inhalt {
            q = q.body(b.clone());
        }
        let mut r = q.send().await?;
        let kopf = |k: &str| r.headers().get(k).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<f64>().ok());
        let warten = kopf("retry-after-ms").map(|ms| ms / 1000.0).or_else(|| kopf("retry-after")).map(|s| s.ceil() as u64);
        let status = r.status().as_u16();
        // Ein Fehler kommt auch bei einem Strom als gewöhnliche Antwort
        let strom = a.strom && r.status().is_success();
        let mut s = Strom::default();
        loop {
            let teil = match r.chunk().await {
                Ok(Some(t)) => t,
                Ok(None) => break,
                // Reißt der Strom ab, fehlt sein letztes Ereignis. Das meldet der Rechenkern genauer als ein Netzfehler.
                Err(e) if strom && !e.is_timeout() => break,
                Err(e) => return Err(e),
            };
            let fertig = if strom { s.dazu(&teil) } else { s.roh.extend_from_slice(&teil); false };
            // Was länger ist, war nicht gefragt. Der Rest bleibt liegen, der Anfang ist keine gültige Antwort.
            if fertig || s.roh.len() > MAX_ANTWORT { break }
        }
        Ok(Antwort { status, warten, inhalt: String::from_utf8_lossy(&s.roh).into_owned() })
    }
}

impl Leitung for Netz {
    fn senden(&self, a: &Anfrage) -> Result<Antwort, Stoerung> {
        let ziel = match &self.ziel {
            Ziel::Internet => a.url.clone(),
            Ziel::Lokal(b) => a.url.replacen("https:/", b, 1),
            Ziel::Zu => return Err(Stoerung::Netz),
        };
        // Der Text eines Fehlers nennt Adressen und bleibt hier
        tauri::async_runtime::block_on(self.hol(a, &ziel)).map_err(|e| if e.is_timeout() { Stoerung::Zeit } else { Stoerung::Netz })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
    };

    /// Antwortet einmal und liefert, was ankam
    fn server(antwort: &'static str, warte: u64) -> (String, std::thread::JoinHandle<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let ort = format!("http://{}", l.local_addr().unwrap());
        (ort, std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s);
            let (mut alles, mut laenge) = (String::new(), 0);
            loop {
                let mut z = String::new();
                r.read_line(&mut z).unwrap();
                if let Some(n) = z.to_lowercase().strip_prefix("content-length:") { laenge = n.trim().parse().unwrap(); }
                alles += &z;
                if z.trim().is_empty() { break }
            }
            let mut b = vec![0; laenge];
            r.read_exact(&mut b).unwrap();
            alles += &String::from_utf8(b).unwrap();
            std::thread::sleep(Duration::from_millis(warte));
            let _ = r.get_mut().write_all(antwort.as_bytes());
            alles
        }))
    }
    fn frage(ort: &str, inhalt: Option<&str>) -> Result<Antwort, Stoerung> {
        frage_mit(ort, inhalt, Duration::from_millis(700))
    }
    fn frage_mit(ort: &str, inhalt: Option<&str>, zeit: Duration) -> Result<Antwort, Stoerung> {
        let n = Netz { ziel: Ziel::Lokal(ort.into()), zeit };
        n.senden(&Anfrage { url: "https://api.example.org/v1/responses".into(), kopf: vec![("Authorization", "Bearer erfunden".into())], inhalt: inhalt.map(String::from), strom: false })
    }

    #[test]
    fn strom_endet_mit_dem_letzten_ereignis() {
        let frage = |ort: &str, zeit| Netz::lokal(ort, Duration::from_millis(zeit)).senden(&Anfrage { url: "https://api.example.org/v1/responses".into(), kopf: vec![], inhalt: Some("{}".into()), strom: true });
        const FERTIG: &str = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: 999\r\n\r\ndata: {\"type\":\"response.created\"}\n\ndata: {\"type\":\"response.completed\"}\n\n";
        // Der Server hält die Verbindung offen, die Antwort ist trotzdem sofort da
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let ort = format!("http://{}", l.local_addr().unwrap());
        let h = std::thread::spawn(move || { let (mut s, _) = l.accept().unwrap(); let _ = s.read(&mut [0; 4096]); s.write_all(FERTIG.as_bytes()).unwrap(); std::thread::sleep(Duration::from_millis(900)); });
        let r = frage(&ort, 700).ok().unwrap();
        assert!(r.status == 200 && r.inhalt.ends_with("response.completed\"}\n\n"));
        h.join().unwrap();
        // Mittendrin abgerissen: Was da ist, kommt an, und der Rechenkern sieht, dass das Ende fehlt
        let (ort, h) = server("HTTP/1.1 200 OK\r\nContent-Length: 999\r\n\r\ndata: {\"type\":\"response.created\"}\n\ndata: {\"type\":\"resp", 0);
        assert!(frage(&ort, 700).ok().unwrap().inhalt.ends_with("\"resp"));
        h.join().unwrap();
        // Die Frist gilt für den ganzen Strom, auch wenn immer wieder etwas kommt
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let ort = format!("http://{}", l.local_addr().unwrap());
        let h = std::thread::spawn(move || { let (mut s, _) = l.accept().unwrap(); let _ = s.read(&mut [0; 4096]); let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 99999\r\n\r\n"); while s.write_all(b"data: {}\n\n").is_ok() { std::thread::sleep(Duration::from_millis(60)); } });
        assert!(matches!(frage(&ort, 500), Err(Stoerung::Zeit)));
        h.join().unwrap();
        // Was größer ist als erlaubt, wird nicht zu Ende gelesen
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let ort = format!("http://{}", l.local_addr().unwrap());
        let h = std::thread::spawn(move || { let (mut s, _) = l.accept().unwrap(); let _ = s.read(&mut [0; 4096]); let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 99999999\r\n\r\n"); let viel = [b'x'; 65536]; while s.write_all(&viel).is_ok() {} });
        let r = frage(&ort, 20_000).ok().unwrap();
        assert!(r.inhalt.len() > MAX_ANTWORT && r.inhalt.len() < 2 * MAX_ANTWORT);
        h.join().unwrap();
    }

    #[test]
    fn sendet_genau_das_verlangte() {
        let (ort, h) = server("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}", 0);
        let r = frage(&ort, Some("{\"a\":\"ä\"}")).ok().unwrap();
        let kam = h.join().unwrap();
        assert_eq!((r.status, r.inhalt.as_str(), r.warten), (200, "{}", None));
        assert!(kam.starts_with("POST /api.example.org/v1/responses HTTP/1.1") && kam.to_lowercase().contains("authorization: bearer erfunden") && kam.ends_with("{\"a\":\"ä\"}"), "{kam}");
        // Nichts verrät die App oder den Rechner
        assert!(!kam.to_lowercase().contains("user-agent") && !kam.to_lowercase().contains("origin"), "{kam}");
        let (ort, h) = server("HTTP/1.1 429 X\r\nRetry-After: 20\r\nretry-after-ms: 1500\r\nContent-Length: 0\r\n\r\n", 0);
        assert_eq!(frage(&ort, None).ok().map(|r| (r.status, r.warten)), Some((429, Some(2))));
        assert!(h.join().unwrap().starts_with("GET "));
    }

    #[test]
    fn zeit_umleitung_und_tote_leitung() {
        let (ort, h) = server("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}", 1500);
        assert!(matches!(frage(&ort, None), Err(Stoerung::Zeit)));
        h.join().unwrap();
        // Einer Umleitung folgt die Leitung nicht
        let (ort, h) = server("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\n\r\n", 0);
        assert_eq!(frage(&ort, None).ok().map(|r| r.status), Some(302));
        h.join().unwrap();
        // Windows versucht eine abgelehnte Verbindung rund zwei Sekunden lang erneut, deshalb hier die Frist der App
        assert!(matches!(frage_mit("http://127.0.0.1:1", None, ANTWORTEN), Err(Stoerung::Netz)));
        // Eine Prüfung ohne nachgestellten Server erreicht niemanden
        assert!(matches!(Netz { ziel: Ziel::Zu, zeit: VERBINDEN }.senden(&Anfrage { url: "https://api.example.org".into(), kopf: vec![], inhalt: None, strom: false }), Err(Stoerung::Netz)));
    }
}
