//! Geldbeträge sind immer ganze Cent (i64). Gleitkommazahlen kommen nirgends vor.

pub type Cents = i64;

/// 123456 -> "1.234,56"
pub fn fmt(c: Cents) -> String {
    let sign = if c < 0 { "-" } else { "" };
    let abs = c.unsigned_abs();
    let whole = (abs / 100).to_string();
    let mut out = String::new();
    for (i, ch) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    format!("{sign}{out},{:02}", abs % 100)
}

/// "1.234,56", "1234,5", "1,234.56", "-12,00 €", "12,00-" -> Cent
pub fn parse(input: &str) -> Option<Cents> {
    let s: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '€' && *c != '\'')
        .collect();
    let s = s.trim_start_matches("EUR").trim_end_matches("EUR");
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

/// Im Bruttobetrag enthaltene Steuer.
pub fn tax_from_gross(gross: Cents, rate: i64) -> Cents {
    div_round(gross as i128 * rate as i128, (100 + rate) as i128)
}

/// Steuer auf einen Nettobetrag.
pub fn tax_from_net(net: Cents, rate: i64) -> Cents {
    div_round(net as i128 * rate as i128, 100)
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
