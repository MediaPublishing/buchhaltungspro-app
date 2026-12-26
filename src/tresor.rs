//! Schlüssel der AI-Anbieter: im Schlüsselbund auf dem Mac, in der Anmeldeinformationsverwaltung unter Windows. Sie stehen nirgends sonst.
//! Die Oberfläche kann einen Schlüssel hinterlegen und entfernen, aber nie wieder auslesen.
use bp_core::{
    anbieter::{Anbieter, Zugang},
    ki::Tresor,
};
use std::{collections::HashMap, sync::Mutex};

pub enum Bund {
    System,
    /// Prüfungen berühren den Schlüsselspeicher des Systems nie. Ihre Schlüssel leben nur im Arbeitsspeicher.
    Pruefung(Mutex<HashMap<&'static str, String>>),
}

impl Bund {
    pub fn neu(pruefung: bool) -> Bund {
        if pruefung { Bund::Pruefung(Mutex::default()) } else { Bund::System }
    }

    /// Hinterlegt einen Schlüssel. Ein leerer entfernt den bisherigen. Liefert, ob danach einer da ist.
    pub fn setzen(&self, a: Anbieter, schluessel: &str) -> Result<bool, String> {
        let s = schluessel.trim();
        // Er steht später in einer Kopfzeile
        if s.len() > 1000 || !s.chars().all(|c| c.is_ascii_graphic()) {
            return Err("Das sieht nicht wie ein Schlüssel aus. Kopiere ihn noch einmal, ohne Leerzeichen und Zeilenumbrüche.".into());
        }
        match self {
            Bund::Pruefung(m) => {
                let mut m = m.lock().map_err(|_| "Der Schlüsselspeicher ist nicht bereit.")?;
                if s.is_empty() { m.remove(a.id()); } else { m.insert(a.id(), s.into()); }
            }
            Bund::System if s.is_empty() => system::loeschen(a.id())?,
            Bund::System => system::schreiben(a.id(), s)?,
        }
        Ok(!s.is_empty())
    }
}

impl Tresor for Bund {
    fn lesen(&self, a: Anbieter) -> Result<Option<Zugang>, String> {
        let s = match self {
            Bund::Pruefung(m) => m.lock().map_err(|_| "Der Schlüsselspeicher ist nicht bereit.")?.get(a.id()).cloned(),
            Bund::System => system::lesen(a.id())?,
        };
        Ok(s.map(Zugang::Schluessel))
    }
}

/// Unter diesem Namen steht der Eintrag im Schlüsselspeicher
#[cfg(any(target_os = "macos", target_os = "windows"))]
const DIENST: &str = "app.buchhaltungspro.desktop";

#[cfg(target_os = "macos")]
mod system {
    use super::DIENST;
    use security_framework::passwords as bund;

    /// So meldet macOS einen Eintrag, den es nicht gibt (errSecItemNotFound)
    const FEHLT: i32 = -25300;
    const NEIN: &str = "Der Schlüsselbund hat den Zugriff nicht erlaubt. Versuche es noch einmal und bestätige die Frage deines Macs.";

    pub fn schreiben(name: &str, s: &str) -> Result<(), String> {
        bund::set_generic_password(DIENST, name, s.as_bytes()).map_err(|_| NEIN.into())
    }
    pub fn lesen(name: &str) -> Result<Option<String>, String> {
        match bund::get_generic_password(DIENST, name) {
            Ok(b) => Ok(String::from_utf8(b).ok()),
            Err(e) if e.code() == FEHLT => Ok(None),
            Err(_) => Err(NEIN.into()),
        }
    }
    pub fn loeschen(name: &str) -> Result<(), String> {
        match bund::delete_generic_password(DIENST, name) {
            Err(e) if e.code() != FEHLT => Err(NEIN.into()),
            _ => Ok(()),
        }
    }
}

#[cfg(target_os = "windows")]
#[path = "tresor_win.rs"]
mod system;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod system {
    const NEIN: &str = "Auf diesem System gibt es noch keinen Schlüsselspeicher für Buchhaltungspro.";
    pub fn schreiben(_: &str, _: &str) -> Result<(), String> { Err(NEIN.into()) }
    pub fn lesen(_: &str) -> Result<Option<String>, String> { Err(NEIN.into()) }
    pub fn loeschen(_: &str) -> Result<(), String> { Err(NEIN.into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prüft nur den nachgestellten Speicher. Den echten Schlüsselbund berühren Tests nicht.
    #[test]
    fn hinterlegen_lesen_entfernen() {
        let b = Bund::neu(true);
        let lies = |a| b.lesen(a).unwrap().map(|Zugang::Schluessel(s)| s);
        assert_eq!(b.setzen(Anbieter::Grok, "  erfunden-1\n"), Ok(true));
        assert_eq!((lies(Anbieter::Grok).as_deref(), lies(Anbieter::Claude)), (Some("erfunden-1"), None));
        for falsch in ["zwei worte", "umlaut-ä", "zeile\nzwei", &"x".repeat(1001)] {
            assert!(b.setzen(Anbieter::Grok, falsch).is_err());
        }
        assert_eq!(b.setzen(Anbieter::Grok, " "), Ok(false));
        assert!(lies(Anbieter::Grok).is_none());
    }

    /// Legt einen erfundenen Eintrag in den Schlüsselspeicher des Systems und entfernt ihn wieder. Läuft nur auf ausdrücklichen Wunsch.
    #[test]
    #[ignore]
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn echter_speicher() {
        let name = format!("pruefung-{}", std::process::id());
        assert_eq!(system::lesen(&name), Ok(None));
        for s in ["erfunden-1", "erfunden-2-laenger"] {
            system::schreiben(&name, s).unwrap();
            assert_eq!(system::lesen(&name), Ok(Some(s.into())));
        }
        assert_eq!((system::loeschen(&name), system::loeschen(&name)), (Ok(()), Ok(())));
        assert_eq!(system::lesen(&name), Ok(None));
    }
}
