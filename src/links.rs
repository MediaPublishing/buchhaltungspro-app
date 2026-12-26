//! Feste Adressen aus `adressen.json`, dazu die Seiten der AI-Anbieter für Schlüssel. Die App öffnet im Browser nur, was hier steht.
//! Der Link zu den Issues braucht nur die Adresse bei GitHub. Die Suche nach Updates braucht zusätzlich den Schlüssel, siehe update.rs.
use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Deserialize)]
struct Adressen {
    webseite: String,
    github: String,
    issues: String,
}

fn adressen() -> &'static Adressen {
    static A: OnceLock<Adressen> = OnceLock::new();
    A.get_or_init(|| {
        let mut a: Adressen = serde_json::from_str(include_str!("../adressen.json")).expect("adressen.json ist gültig, das prüft ein Test");
        // Nur Entwicklungsfassungen lassen sich für Prüfungen umlenken
        if let (true, Ok(g)) = (cfg!(debug_assertions), std::env::var("BP_PRUEF_GITHUB")) {
            a.issues = format!("{g}/issues");
            a.github = g;
        }
        a
    })
}

/// Nimmt nur `https://github.com/<Besitzer>/<Projekt>` an, ein Tippfehler schaltet den Link also ab statt ihn irgendwohin zu führen.
fn projekt(adresse: &str) -> Option<String> {
    let rest = adresse.trim().trim_end_matches('/').strip_prefix("https://github.com/")?;
    let teile: Vec<&str> = rest.split('/').collect();
    let gut = |t: &&str| !t.is_empty() && !t.starts_with('.') && t.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    (teile.len() == 2 && teile.iter().all(gut)).then(|| format!("https://github.com/{rest}"))
}

pub fn github() -> Option<String> {
    projekt(&adressen().github)
}

/// Seiten, die die Oberfläche öffnen darf
pub fn seite(name: &str) -> Result<String, String> {
    let fehlt = || "Dafür ist noch keine Adresse eingetragen.".to_string();
    match name {
        "" | "mitmachen" => Ok(format!("{}/{name}", adressen().webseite)),
        "issues" => github().map(|_| adressen().issues.clone()).ok_or_else(fehlt),
        "versionen" => github().map(|g| format!("{g}/releases")).ok_or_else(fehlt),
        // Hier legt der Mensch bei seinem AI-Anbieter einen Schlüssel an
        "schluessel-openai" => Ok("https://platform.openai.com/api-keys".into()),
        "schluessel-claude" => Ok("https://platform.claude.com/keys/api-keys".into()),
        "schluessel-gemini" => Ok("https://aistudio.google.com/apikey".into()),
        "schluessel-grok" => Ok("https://console.x.ai/team/default/api-keys".into()),
        "schluessel-openrouter" => Ok("https://openrouter.ai/keys".into()),
        "nutzung-chatgpt" => Ok("https://chatgpt.com/settings/usage".into()),
        _ => Err("Diese Seite gibt es nicht.".into()),
    }
}

/// Öffnet eine Adresse im Browser des Systems. Woher sie kommt, entscheidet der Aufrufer, nie die Oberfläche.
pub fn browser(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("/usr/bin/open").arg(url).spawn();
    // Der Explorer liest Kommas in einer Adresse als Trennzeichen, dieser Weg nicht
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("rundll32").arg("url.dll,FileProtocolHandler").arg(url).spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    r.map(|_| ()).map_err(|_| "Der Browser ließ sich nicht öffnen.".into())
}

/// Beschreibung der neuesten Version. Sie liegt immer im selben Release mit dem festen Namen „updates“.
/// `releases/latest` übergeht Vorabversionen, dieser Weg nicht.
pub fn updates() -> Option<String> {
    github().map(|g| format!("{g}/releases/download/updates/latest.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nur_echte_projektadressen_zaehlen() {
        assert_eq!(projekt("https://github.com/beispiel/buch.pro/").as_deref(), Some("https://github.com/beispiel/buch.pro"));
        for falsch in ["", "https://github.com/", "https://github.com/beispiel", "https://github.com/a/b/c", "https://github.com/a/..", "http://github.com/a/b", "https://github.com.example.org/a/b", "https://github.com/a/b?x=1", "https://github.com/a/b#x"] {
            assert_eq!(projekt(falsch), None, "{falsch}");
        }
    }

    #[test]
    fn adressen_passen_zur_uebrigen_app() {
        let a: Adressen = serde_json::from_str(include_str!("../adressen.json")).unwrap();
        // Die Oberfläche darf nur dorthin senden, wo auch die Webseite liegt
        assert!(a.webseite.starts_with("https://") && !a.webseite.ends_with('/'));
        assert!(include_str!("../tauri.conf.json").contains(&format!("ipc: http://ipc.localhost {}\"", a.webseite)));
        assert!(a.github.is_empty() || projekt(&a.github).is_some(), "Die Adresse bei GitHub ist unvollständig");
        assert_eq!(a.issues, if a.github.is_empty() { String::new() } else { format!("{}/issues", a.github) }, "Fehler und Ideen gehören zum selben Projekt");
        assert_eq!(updates().is_some(), !a.github.is_empty());
        assert!(updates().is_none_or(|u| !u.contains("/releases/latest/") && !u.contains(['?', '{'])), "Vorabversionen zählen mit, und die Adresse verrät nichts über dich");
        assert!(seite("mitmachen").unwrap().ends_with("/mitmachen"));
        assert!(bp_core::anbieter::ALLE.iter().filter(|a| !a.abo()).all(|a| seite(&format!("schluessel-{}", a.id())).is_ok_and(|u| u.starts_with("https://"))));
        assert!(seite("https://example.org").is_err());
    }
}
