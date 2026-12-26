//! Schlüssel und Anmeldungen der AI-Anbieter: im Schlüsselbund auf dem Mac, in der Anmeldeinformationsverwaltung unter Windows. Sie stehen nirgends sonst.
//! Die Oberfläche kann einen Schlüssel hinterlegen und entfernen, aber nie wieder auslesen.
use bp_core::anbieter::{Anbieter, Zugang};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

/// Mehr fasst ein Eintrag unter Windows nicht
const GRENZE: usize = 2560;
/// So viele Teile hat eine Anmeldung höchstens
const TEILE: usize = 12;

#[derive(Clone)]
pub enum Bund {
    System,
    /// Prüfungen berühren den Schlüsselspeicher des Systems nie. Ihre Einträge leben nur im Arbeitsspeicher, mit derselben Grenze wie unter Windows.
    Pruefung(Arc<Mutex<HashMap<String, String>>>),
}

/// Wo die gültige Anmeldung liegt: Fach „a“ oder „b“, Zahl der Teile und Prüfsumme über alle zusammen
struct Zeiger {
    fach: char,
    teile: usize,
    summe: String,
}

fn summe(s: &str) -> String {
    Sha256::digest(s).iter().map(|b| format!("{b:02x}")).collect()
}

impl Bund {
    pub fn neu(pruefung: bool) -> Bund {
        if pruefung { Bund::Pruefung(Arc::default()) } else { Bund::System }
    }

    fn schreiben(&self, name: &str, s: &str) -> Result<(), String> {
        match self {
            Bund::System => system::schreiben(name, s),
            Bund::Pruefung(_) if s.len() > GRENZE => Err("Der Eintrag ist zu groß.".into()),
            Bund::Pruefung(m) => m.lock().map(|mut m| { m.insert(name.into(), s.into()); }).map_err(|_| "Der Schlüsselspeicher ist nicht bereit.".into()),
        }
    }

    fn holen(&self, name: &str) -> Result<Option<String>, String> {
        match self {
            Bund::System => system::lesen(name),
            Bund::Pruefung(m) => m.lock().map(|m| m.get(name).cloned()).map_err(|_| "Der Schlüsselspeicher ist nicht bereit.".into()),
        }
    }

    fn loeschen(&self, name: &str) -> Result<(), String> {
        match self {
            Bund::System => system::loeschen(name),
            Bund::Pruefung(m) => m.lock().map(|mut m| { m.remove(name); }).map_err(|_| "Der Schlüsselspeicher ist nicht bereit.".into()),
        }
    }

    fn zeiger(&self, name: &str) -> Result<Option<Zeiger>, String> {
        let lies = |s: String| {
            let mut t = s.split(':');
            let z = Zeiger { fach: t.next()?.chars().next().filter(|f| "ab".contains(*f))?, teile: t.next()?.parse().ok().filter(|n| *n <= TEILE)?, summe: t.next()?.into() };
            Some(z)
        };
        Ok(self.holen(name)?.and_then(lies))
    }

    /// Legt eine Anmeldung ab, die für einen Eintrag zu groß sein kann. Der neue Satz kommt vollständig in das freie Fach, erst danach wechselt der Zeiger.
    /// Bricht das Schreiben ab, gilt der alte Satz unverändert weiter.
    pub fn satz_setzen(&self, name: &str, s: &str) -> Result<(), String> {
        let alt = self.zeiger(name)?;
        let fach = if alt.as_ref().is_some_and(|z| z.fach == 'a') { 'b' } else { 'a' };
        // Auf dem Mac genügt ein Eintrag, unter Windows bleibt etwas Abstand zur Grenze
        let groesse = if matches!(self, Bund::System) && !cfg!(windows) { s.len() } else { GRENZE - 160 };
        let (mut rest, mut teile) = (s, 0);
        while !rest.is_empty() {
            if teile == TEILE {
                return Err("Die Anmeldung ist zu groß für den Schlüsselspeicher.".into());
            }
            let mut n = groesse.min(rest.len());
            while !rest.is_char_boundary(n) { n -= 1 }
            self.schreiben(&format!("{name}-{fach}{teile}"), &rest[..n])?;
            (rest, teile) = (&rest[n..], teile + 1);
        }
        self.schreiben(name, &format!("{fach}:{teile}:{}", summe(s)))?;
        // Der neue Satz gilt schon. Bleibt vom alten etwas liegen, überschreibt es der nächste.
        for (z, i) in alt.iter().flat_map(|z| (0..z.teile).map(move |i| (z, i))) {
            let _ = self.loeschen(&format!("{name}-{}{i}", z.fach));
        }
        Ok(())
    }

    /// Liest eine Anmeldung. Ein unvollständiger oder gemischter Satz zählt nicht.
    pub fn satz_lesen(&self, name: &str) -> Result<Option<String>, String> {
        for _ in 0..4 {
            let Some(z) = self.zeiger(name)? else { return Ok(None) };
            let mut s = String::new();
            for i in 0..z.teile {
                s += &self.holen(&format!("{name}-{}{i}", z.fach))?.unwrap_or_default();
            }
            if summe(&s) == z.summe {
                return Ok(Some(s));
            }
            // Ein anderes Fenster hat zwischendurch einen neuen Satz abgelegt
            std::thread::sleep(Duration::from_millis(60));
        }
        Ok(None)
    }

    /// Entfernt die Anmeldung mit allem, was ein abgebrochenes Schreiben hinterlassen haben kann
    pub fn satz_weg(&self, name: &str) -> Result<(), String> {
        let alle = (0..TEILE).flat_map(|i| [format!("{name}-a{i}"), format!("{name}-b{i}")]).chain([name.to_string()]);
        alle.map(|n| self.loeschen(&n)).fold(Ok(()), |r, x| r.and(x))
    }

    /// Hinterlegt einen Schlüssel. Ein leerer entfernt den bisherigen. Liefert, ob danach einer da ist.
    pub fn setzen(&self, a: Anbieter, schluessel: &str) -> Result<bool, String> {
        let s = schluessel.trim();
        // Er steht später in einer Kopfzeile
        if s.len() > 1000 || !s.chars().all(|c| c.is_ascii_graphic()) {
            return Err("Das sieht nicht wie ein Schlüssel aus. Kopiere ihn noch einmal, ohne Leerzeichen und Zeilenumbrüche.".into());
        }
        if s.is_empty() { self.loeschen(a.id())? } else { self.schreiben(a.id(), s)? }
        Ok(!s.is_empty())
    }

    pub fn schluessel(&self, a: Anbieter) -> Result<Option<Zugang>, String> {
        Ok(self.holen(a.id())?.map(Zugang::Schluessel))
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
        let lies = |a| b.schluessel(a).unwrap().map(|z| z.wert().to_string());
        assert_eq!(b.setzen(Anbieter::Grok, "  erfunden-1\n"), Ok(true));
        assert_eq!((lies(Anbieter::Grok).as_deref(), lies(Anbieter::Claude)), (Some("erfunden-1"), None));
        for falsch in ["zwei worte", "umlaut-ä", "zeile\nzwei", &"x".repeat(1001)] {
            assert!(b.setzen(Anbieter::Grok, falsch).is_err());
        }
        assert_eq!(b.setzen(Anbieter::Grok, " "), Ok(false));
        assert!(lies(Anbieter::Grok).is_none());
    }

    /// Eine große Anmeldung passt in Einträge zu höchstens 2.560 Bytes, und ein abgebrochenes Schreiben mischt nie zwei Sätze
    #[test]
    fn anmeldung_in_teilen() {
        let b = Bund::neu(true);
        let Bund::Pruefung(m) = &b else { unreachable!() };
        let (alt, neu) = ("ä".repeat(4000), "n".repeat(9001));
        assert_eq!(b.satz_lesen("abo"), Ok(None));
        b.satz_setzen("abo", &alt).unwrap();
        assert_eq!(b.satz_lesen("abo"), Ok(Some(alt.clone())));
        assert!(m.lock().unwrap().values().all(|v| v.len() <= GRENZE));
        // Abbruch an jeder Stelle: Die neuen Teile liegen schon da, der Zeiger noch nicht
        let vorher = m.lock().unwrap().clone();
        b.satz_setzen("abo", &neu).unwrap();
        assert_eq!(b.satz_lesen("abo"), Ok(Some(neu.clone())));
        let nachher = m.lock().unwrap().clone();
        let teile: Vec<_> = nachher.iter().filter(|(k, _)| k.as_str() != "abo").collect();
        assert!(teile.len() == 4 && teile.iter().all(|(k, _)| !vorher.contains_key(*k)), "vom alten Satz bleibt nichts liegen");
        for n in 0..=teile.len() {
            let mut halb = vorher.clone();
            halb.extend(teile[..n].iter().map(|(k, v)| (k.to_string(), v.to_string())));
            *m.lock().unwrap() = halb;
            assert_eq!(b.satz_lesen("abo"), Ok(Some(alt.clone())), "nach {n} Teilen gilt der alte Satz");
        }
        // Fehlt ein Teil, zählt der ganze Satz nicht
        *m.lock().unwrap() = nachher.clone();
        m.lock().unwrap().remove(teile[0].0);
        assert_eq!(b.satz_lesen("abo"), Ok(None));
        *m.lock().unwrap() = nachher.into_iter().chain(vorher).collect();
        b.satz_weg("abo").unwrap();
        assert!(m.lock().unwrap().is_empty());
        assert!(b.satz_setzen("abo", &"x".repeat(40_000)).is_err());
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
        // Eine ganze Anmeldung, so groß, wie sie mit drei Tokens werden kann
        let satz = Bund::System;
        for s in ["erfunden-".repeat(800), "neu-".repeat(1500)] {
            satz.satz_setzen(&name, &s).unwrap();
            assert_eq!(satz.satz_lesen(&name), Ok(Some(s)));
        }
        satz.satz_weg(&name).unwrap();
        assert_eq!((satz.satz_lesen(&name), system::lesen(&format!("{name}-a0")), system::lesen(&format!("{name}-b0"))), (Ok(None), Ok(None), Ok(None)));
    }
}
