//! Geldbeträge sind immer ganze Cent (i64). Gleitkommazahlen kommen nirgends vor.

pub type Cents = i64;

/// 123456 -> "1.234,56"
pub fn fmt(c: Cents) -> String {
    schreiben(c, '.', ',')
}

/// Betrag mit den Trennzeichen eines Landes, zum Beispiel "1’234.50"
pub fn schreiben(c: Cents, tausend: char, komma: char) -> String {
    let sign = if c < 0 { "-" } else { "" };
    let abs = c.unsigned_abs();
    let whole = (abs / 100).to_string();
    let mut out = String::new();
    for (i, ch) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(tausend);
        }
        out.push(ch);
    }
    format!("{sign}{out}{komma}{:02}", abs % 100)
}

/// "1.234,56", "1234,5", "1,234.56", "1’234.50", "CHF 1 234.50", "-12,00 €", "12,00-" -> Cent
pub fn parse(input: &str) -> Option<Cents> {
    let s: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '€' | '\'' | '’' | '`' | '´'))
        .collect();
    let s = s.trim_start_matches("EUR").trim_end_matches("EUR").trim_start_matches("CHF").trim_end_matches("CHF").trim_start_matches("Fr.");
    // „12.–“ und „12.--“ stehen in der Schweiz für volle Franken
    let s = ["--", "–", "—", "-"].iter().find_map(|x| s.strip_suffix(x).and_then(|r| r.strip_suffix(['.', ',']))).unwrap_or(s);
    let neg = s.starts_with('-') || s.ends_with('-') || s.starts_with('−');
    let s = s.trim_matches(|c| c == '-' || c == '+' || c == '−');
    if s.is_empty() || !s.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
        return None;
    }
    let (comma, dot) = (s.rfind(','), s.rfind('.'));
    let dec = match (comma, dot) {
        (Some(c), Some(d)) => Some(c.max(d)),
        (Some(c), None) => Some(c),
        // Ein einzelner Punkt mit genau drei Stellen dahinter trennt Tausender.
        (None, Some(d)) if s.len() - d - 1 != 3 && s.matches('.').count() == 1 => Some(d),
        _ => None,
    };
    let (whole, frac) = match dec {
        Some(p) => (&s[..p], &s[p + 1..]),
        None => (s, ""),
    };
    if frac.len() > 2 || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let whole: String = whole.chars().filter(|c| c.is_ascii_digit()).collect();
    let whole: i64 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    let frac: i64 = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().ok()? * 10,
        _ => frac.parse().ok()?,
    };
    let v = whole.checked_mul(100)?.checked_add(frac)?;
    Some(if neg { -v } else { v })
}

/// Kaufmännisch gerundete Division (halbe Cent vom Nullpunkt weg).
pub fn div_round(num: i128, den: i128) -> i64 {
    let (n, d) = if den < 0 { (-num, -den) } else { (num, den) };
    let r = if n >= 0 { (2 * n + d) / (2 * d) } else { -((-2 * n + d) / (2 * d)) };
    r as i64
}

/// Prozentsatz mit einer Nachkommastelle, gespeichert in ganzen Zehnteln: 19 % ist 190, 8,1 % ist 81.
/// Eine ganze Zahl wird als voller Prozentsatz verstanden. Nach außen steht 19 oder 8.1, damit alte Daten lesbar bleiben.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Satz(i64);

impl Satz {
    pub const NULL: Satz = Satz(0);

    pub const fn zehntel(z: i64) -> Satz {
        Satz(z)
    }
    pub const fn in_zehnteln(self) -> i64 {
        self.0
    }
    /// „19“, „8,1“ oder „4.9“. Mehr als eine Nachkommastelle gibt es bei keinem hinterlegten Satz.
    pub fn lesen(s: &str) -> Option<Satz> {
        let s = s.trim().trim_end_matches('%').trim();
        let (ganz, rest) = s.split_once([',', '.']).unwrap_or((s, ""));
        let rest = rest.trim_end_matches('0');
        if ganz.is_empty() || ganz.len() > 3 || rest.len() > 1 || !ganz.bytes().chain(rest.bytes()).all(|b| b.is_ascii_digit()) {
            return None;
        }
        Some(Satz(ganz.parse::<i64>().ok()? * 10 + if rest.is_empty() { 0 } else { rest.parse::<i64>().ok()? }))
    }
    fn als_text(self, komma: char) -> String {
        if self.0 % 10 == 0 { (self.0 / 10).to_string() } else { format!("{}{komma}{}", self.0 / 10, self.0 % 10) }
    }
    /// Schreibweise in der Datenbank: „19“ oder „8.1“
    pub fn text(self) -> String {
        self.als_text('.')
    }
}

/// „19“ oder „8,1“, wie man es liest
impl std::fmt::Display for Satz {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.als_text(','))
    }
}

impl From<i64> for Satz {
    fn from(prozent: i64) -> Satz {
        Satz(prozent * 10)
    }
}

impl serde::Serialize for Satz {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        // Nur die Schreibweise. Gerechnet wird mit den Zehnteln.
        if self.0 % 10 == 0 { s.serialize_i64(self.0 / 10) } else { s.serialize_f64(self.0 as f64 / 10.0) }
    }
}

impl<'de> serde::Deserialize<'de> for Satz {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Satz, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        let text = match &v {
            serde_json::Value::Number(n) => n.to_string(),
            serde_json::Value::String(s) => s.clone(),
            _ => String::new(),
        };
        Satz::lesen(&text).ok_or_else(|| serde::de::Error::custom("kein gültiger Steuersatz"))
    }
}

/// Im Bruttobetrag enthaltene Steuer.
pub fn tax_from_gross(gross: Cents, rate: impl Into<Satz>) -> Cents {
    let z = rate.into().0 as i128;
    div_round(gross as i128 * z, 1000 + z)
}

/// Steuer auf einen Nettobetrag.
pub fn tax_from_net(net: Cents, rate: impl Into<Satz>) -> Cents {
    div_round(net as i128 * rate.into().0 as i128, 1000)
}

/// Barzahlung in Franken: auf fünf Rappen gerundet, weil es keine kleinere Münze gibt.
pub fn auf_fuenf_rappen(c: Cents) -> Cents {
    c.signum() * ((c.abs() + 2) / 5) * 5
}

/// Anteil part/total von amount.
pub fn share(amount: Cents, part: Cents, total: Cents) -> Cents {
    if total == 0 {
        0
    } else {
        div_round(amount as i128 * part as i128, total as i128)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deutsche_zahlen() {
        assert_eq!(fmt(123456789), "1.234.567,89");
        assert_eq!(fmt(-5), "-0,05");
        assert_eq!(fmt(100000), "1.000,00");
        for (s, v) in [
            ("1.234,56", 123456), ("1234,5", 123450), ("1,234.56", 123456), ("-12,00 €", -1200),
            ("12,00-", -1200), ("1.234", 123400), ("12.50", 1250), ("7", 700), ("1.234.567,89", 123456789),
        ] {
            assert_eq!(parse(s), Some(v), "{s}");
        }
        assert_eq!(parse("abc"), None);
        assert_eq!(parse("1,2345"), None);
    }

    #[test]
    fn schweizer_schreibweisen() {
        assert_eq!(schreiben(123450, '’', '.'), "1’234.50");
        assert_eq!(schreiben(-123456789, '’', '.'), "-1’234’567.89");
        for (s, v) in [("1’234.50", 123450), ("1'234.50", 123450), ("CHF 1 234.50", 123450), ("1.234,50 €", 123450), ("Fr. 12.–", 1200), ("12.--", 1200), ("CHF 12.-", 1200), ("1’234", 123400), ("0.05", 5)] {
            assert_eq!(parse(s), Some(v), "{s}");
        }
        for (genau, bar) in [(1000, 1000), (1001, 1000), (1002, 1000), (1003, 1005), (1007, 1005), (1008, 1010), (-1003, -1005), (0, 0)] {
            assert_eq!(auf_fuenf_rappen(genau), bar, "{genau}");
        }
    }

    #[test]
    fn saetze_mit_nachkommastelle() {
        for (s, z) in [("19", 190), ("8,1", 81), ("8.1", 81), ("4,9 %", 49), ("20,0", 200), ("7.0", 70), ("0", 0)] {
            assert_eq!(Satz::lesen(s), Some(Satz::zehntel(z)), "{s}");
        }
        for s in ["", "8,15", "x", "-7", "1000"] {
            assert_eq!(Satz::lesen(s), None, "{s}");
        }
        assert_eq!((Satz::zehntel(81).to_string(), Satz::zehntel(81).text(), Satz::from(19).to_string()), ("8,1".into(), "8.1".into(), "19".into()));
        assert_eq!(serde_json::to_string(&[Satz::from(19), Satz::zehntel(81), Satz::zehntel(49)]).unwrap(), "[19,8.1,4.9]");
        assert_eq!(serde_json::from_str::<Vec<Satz>>("[19,8.1,\"4,9\",7.0]").unwrap(), [Satz::from(19), Satz::zehntel(81), Satz::zehntel(49), Satz::from(7)]);
        // CHF 1000 Bezugsteuer mit 8,1 % sind 81.00, siehe schweiz.md Abschnitt 3.3
        assert_eq!(tax_from_net(100_000, Satz::zehntel(81)), 8_100);
        assert_eq!(tax_from_gross(108_100, Satz::zehntel(81)), 8_100);
        // Saldosteuersatz: 200 000 netto sind 216 200 mit Steuer, davon 6,2 % sind 13 404.40
        assert_eq!(tax_from_net(21_620_000, Satz::zehntel(62)), 1_340_440);
    }

    /// Die Rechnung bis 0.4.1, Wort für Wort. Jeder Betrag muss auf den Cent gleich bleiben.
    #[test]
    fn neunzehn_und_sieben_prozent_wie_bisher() {
        let alt_brutto = |gross: Cents, rate: i64| div_round(gross as i128 * rate as i128, (100 + rate) as i128);
        let alt_netto = |net: Cents, rate: i64| div_round(net as i128 * rate as i128, 100);
        for rate in [0, 5, 7, 16, 19] {
            for c in (-300_000..300_000).chain((0..200_000).map(|i| i * 7_919 + 13)).chain([i64::MAX / 1000, i64::MIN / 1000]) {
                assert_eq!(tax_from_gross(c, rate), alt_brutto(c, rate), "{c} brutto {rate}");
                assert_eq!(tax_from_net(c, rate), alt_netto(c, rate), "{c} netto {rate}");
            }
        }
    }

    #[test]
    fn steuer_aus_brutto_und_netto() {
        assert_eq!(tax_from_gross(11900, 19), 1900);
        assert_eq!(tax_from_gross(10700, 7), 700);
        assert_eq!(tax_from_gross(9999, 19), 1596); // 15,9647…
        assert_eq!(tax_from_gross(100, 19), 16);
        assert_eq!(tax_from_gross(-11900, 19), -1900);
        assert_eq!(tax_from_net(10050, 7), 704); // 7,035 -> 7,04
        assert_eq!(tax_from_net(-10050, 7), -704);
        assert_eq!(tax_from_gross(5000, 0), 0);
    }

    #[test]
    fn netto_plus_steuer_ergibt_immer_brutto() {
        for gross in 1..20_000 {
            for rate in [7, 19] {
                let tax = tax_from_gross(gross, rate);
                let net = gross - tax;
                assert!((tax_from_net(net, rate) - tax).abs() <= 1, "{gross} {rate}");
            }
        }
    }
}
