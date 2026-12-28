//! Umsatzsteuernummern aus Österreich und der Schweiz mit ihrer Prüfziffer. Eine richtige Prüfziffer beweist nicht, dass die Nummer vergeben ist.

fn ziffern(s: &str) -> Vec<i64> {
    s.chars().filter_map(|c| c.to_digit(10)).map(i64::from).collect()
}

/// „ATU 1022 3006“ -> „ATU10223006“. Rechenregel des BMF, Stand November 2020.
pub fn at(s: &str) -> Option<String> {
    let s: String = s.chars().filter(|c| !c.is_whitespace() && !matches!(c, '.' | '-')).collect::<String>().to_uppercase();
    let rest = s.strip_prefix("ATU")?;
    let z = ziffern(rest);
    if rest.len() != 8 || z.len() != 8 {
        return None;
    }
    let quer = |x: i64| x / 5 + (x * 2) % 10;
    let r = quer(z[1]) + quer(z[3]) + quer(z[5]);
    ((10 - (r + z[0] + z[2] + z[4] + z[6] + 4) % 10) % 10 == z[7]).then_some(s)
}

/// „CHE 109322551 MWST“ -> „CHE-109.322.551“. Rechenregel aus eCH-0097, Modulo 11.
pub fn ch(s: &str) -> Option<String> {
    let s: String = s.to_uppercase().chars().filter(|c| !c.is_whitespace() && !matches!(c, '.' | '-')).collect();
    let rest = s.strip_prefix("CHE")?;
    let rest = ["MWST", "TVA", "IVA"].iter().find_map(|x| rest.strip_suffix(x)).unwrap_or(rest);
    let z = ziffern(rest);
    if rest.len() != 9 || z.len() != 9 {
        return None;
    }
    let summe: i64 = [5, 4, 3, 2, 7, 6, 5, 4].iter().zip(&z).map(|(g, x)| g * x).sum();
    // Der Rest 10 wird nicht vergeben und passt zu keiner Ziffer
    ((11 - summe % 11) % 11 == z[8]).then(|| format!("CHE-{}.{}.{}", &rest[..3], &rest[3..6], &rest[6..]))
}

/// Prüft und vereinheitlicht eine Nummer, wenn ihre Prüfziffer bekannt ist. Andere Länder bleiben, wie sie sind.
pub fn ordnen(s: &str) -> Result<String, String> {
    let knapp: String = s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
    let (name, r) = if knapp.starts_with("ATU") { ("UID", at(&knapp)) } else if knapp.starts_with("CHE") { ("UID", ch(&knapp)) } else { return Ok(knapp) };
    r.ok_or_else(|| format!("Die {name} „{}“ stimmt nicht. Prüfe die Ziffern, die Prüfziffer passt nicht.", s.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oesterreich() {
        // Beispiel des BMF, von Hand: R = S(0)+S(2)+S(0) = 0+4+0 = 4; 4+1+2+3+0+4 = 14; 10-4 = 6
        assert_eq!(at("ATU10223006").as_deref(), Some("ATU10223006"));
        assert_eq!(at("atu 1022 3006").as_deref(), Some("ATU10223006"));
        for s in ["ATU10223007", "ATU1022300", "ATU102230066", "AT10223006", "ATU1022300X", "DE10223006", ""] {
            assert_eq!(at(s), None, "{s}");
        }
        // Zu sieben Ziffern passt genau eine Prüfziffer
        for n in [1022300, 7654321, 0, 9999999] {
            assert_eq!((0..10).filter(|p| at(&format!("ATU{n:07}{p}")).is_some()).count(), 1, "{n}");
        }
    }

    #[test]
    fn schweiz() {
        for (s, soll) in [("CHE-109.322.551", "CHE-109.322.551"), ("CHE-100.155.212", "CHE-100.155.212"), ("che109322551mwst", "CHE-109.322.551"), ("CHE-100.155.212 MWST", "CHE-100.155.212"), ("CHE 100 155 212 TVA", "CHE-100.155.212")] {
            assert_eq!(ch(s).as_deref(), Some(soll), "{s}");
        }
        for s in ["CHE-100.155.213", "CHE-123.456.789", "CHE-109.322.55", "109.322.551", "CHE-109.322.5511", ""] {
            assert_eq!(ch(s), None, "{s}");
        }
        assert_eq!(ch("CHE-123.456.788").as_deref(), Some("CHE-123.456.788"));
    }

    #[test]
    fn andere_nummern_bleiben() {
        assert_eq!(ordnen("de 123456789").as_deref(), Ok("DE123456789"));
        assert_eq!(ordnen("").as_deref(), Ok(""));
        assert!(ordnen("ATU12345678").is_err() && ordnen("CHE-123.456.789").is_err());
    }
}
