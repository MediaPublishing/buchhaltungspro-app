//! Region aus den Einstellungen des Betriebssystems, offline gelesen. Sie belegt im Einstieg das Land der Firma vor.
//! Es zählt die Region und nicht die Sprache: Ein Rechner auf Deutsch mit Region Schweiz ergibt „CH“.

/// Region als Kürzel wie „CH“. Leer, wenn das System nichts Brauchbares sagt.
#[cfg(target_os = "macos")]
pub fn lesen() -> String {
    aus_kennung(&objc2_foundation::NSLocale::currentLocale().localeIdentifier().to_string())
}

#[cfg(target_os = "windows")]
pub fn lesen() -> String {
    // Das ist „Land oder Region“ aus den Einstellungen, unabhängig von der Anzeigesprache
    let mut puffer = [0u16; 16];
    let n = unsafe { windows::Win32::Globalization::GetUserDefaultGeoName(&mut puffer) };
    let ende = usize::try_from(n).unwrap_or(0).saturating_sub(1).min(puffer.len());
    kuerzel(&String::from_utf16_lossy(&puffer[..ende]))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn lesen() -> String {
    String::new()
}

/// Zwei Buchstaben oder nichts
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn kuerzel(s: &str) -> String {
    if s.len() == 2 && s.bytes().all(|b| b.is_ascii_alphabetic()) { s.to_uppercase() } else { String::new() }
}

/// Kennung wie „de_CH“. Passt die Region nicht zur Sprachliste, hängt macOS sie an: „de_DE@rg=chzzzz“.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn aus_kennung(kennung: &str) -> String {
    let (vorn, zusatz) = kennung.split_once('@').unwrap_or((kennung, ""));
    if let Some(rg) = zusatz.split(';').find_map(|z| z.strip_prefix("rg=")) {
        return kuerzel(rg.get(..2).unwrap_or(""));
    }
    // Nach der Sprache kann noch die Schrift stehen: „zh-Hans_CH“
    vorn.split(['_', '-']).skip(1).map(kuerzel).find(|k| !k.is_empty()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bp_core::land::Land;

    #[test]
    fn region_aus_der_kennung() {
        for (kennung, region, land) in [
            ("de_DE", "DE", "DE"), ("de_AT", "AT", "AT"), ("de_CH", "CH", "CH"), ("en_CH", "CH", "CH"), ("fr-CH", "CH", "CH"), ("en_US", "US", "DE"),
            // Deutsch eingestellt, Region Schweiz
            ("de_DE@rg=chzzzz", "CH", "CH"), ("en_US@calendar=gregorian;rg=atzzzz", "AT", "AT"), ("de_CH@calendar=gregorian", "CH", "CH"),
            ("zh-Hans_CH", "CH", "CH"), ("de", "", "DE"), ("", "", "DE"), ("@", "", "DE"), ("de_DE@rg=", "", "DE"), ("de_DE@rg=ü", "", "DE"), ("___", "", "DE"), ("de_756", "", "DE"), ("\u{0}\u{fffd}kaputt", "", "DE"),
        ] {
            let r = aus_kennung(kennung);
            assert_eq!((r.as_str(), Land::aus_region(&r).id()), (region, land), "{kennung:?}");
        }
        for (s, soll) in [("CH", "CH"), ("at", "AT"), ("", ""), ("756", ""), ("001", ""), ("C1", ""), ("CHE", "")] {
            assert_eq!(kuerzel(s), soll, "{s:?}");
        }
    }

    #[test]
    fn das_system_antwortet_ohne_absturz() {
        let r = lesen();
        assert!(r.is_empty() || r.len() == 2, "{r}");
    }
}
