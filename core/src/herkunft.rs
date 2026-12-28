//! Woher ein Beleg kommt und auf welche Währung er lautet. Danach entscheidet sich, ob ausgewiesene Steuer Vorsteuer sein kann.
//! Bleibt es unklar, steht hier „?“, und die App fragt.
use crate::{
    land::{uid, Land, ALLE},
    money::Satz,
};
use regex::Regex;
use std::{collections::BTreeSet, sync::LazyLock};

static WAEHRUNG: LazyLock<Regex> = LazyLock::new(|| {
    let geld = r"-?\d[\d.,'’´` ]*(?:[.,]\d{2}|[.,](?:–|—|--|-))";
    let kuerzel = r"EUR|CHF|USD|GBP|SEK|NOK|DKK|PLN|CZK|HUF|JPY|SFr\.?|Fr\.|€|\$|£";
    Regex::new(&format!(r"(?:({kuerzel})\s?{geld})|(?:{geld}\s?({kuerzel}))")).unwrap()
});

fn kennung(s: &str) -> &str {
    match s {
        "€" => "EUR",
        "$" => "USD",
        "£" => "GBP",
        "Fr." | "SFr" | "SFr." => "CHF",
        x => x,
    }
}

/// Währungen, die in einer Zeile unmittelbar an einem Betrag stehen
pub fn waehrungen(s: &str) -> BTreeSet<String> {
    WAEHRUNG.captures_iter(s).filter_map(|c| c.get(1).or(c.get(2)).map(|m| kennung(m.as_str()).to_string())).collect()
}

/// Währung des Belegs. Leer heißt: die eigene oder keine Angabe.
/// Es zählt zuerst die Zeile mit dem Rechnungsbetrag, danach der ganze Beleg.
pub fn fremde_waehrung(land: Land, summe: &str, text: &str) -> String {
    let eigene = land.regeln().waehrung;
    for s in [summe, text] {
        let w = waehrungen(s);
        // „Betrag in CHF“ über der Spalte steht nicht direkt am Betrag
        let w = if w.is_empty() && s == summe { ["EUR", "CHF", "USD", "GBP"].iter().filter(|x| s.split(|c: char| !c.is_alphanumeric()).any(|p| p == **x)).map(|x| x.to_string()).collect() } else { w };
        if w.contains(eigene) {
            return String::new();
        }
        if w.len() == 1 {
            return w.into_iter().next().unwrap_or_default();
        }
        if w.len() > 1 {
            return "?".into();
        }
    }
    String::new()
}

/// Land einer Umsatzsteuernummer
pub fn vat_land(v: &str) -> String {
    let v = kern(v);
    match v.get(..2) {
        Some("CH") => "CH".into(),
        Some("EL") => "GR".into(),
        Some(p) if v.len() > 4 && p.bytes().all(|b| b.is_ascii_uppercase()) => p.into(),
        _ => String::new(),
    }
}

/// Zum Vergleichen: „CHE-109.322.551 MWST“ und „CHE109322551“ sind dieselbe Nummer
pub fn kern(v: &str) -> String {
    match uid::ch(v) {
        Some(s) => s.replace(['-', '.'], ""),
        None => v.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_uppercase(),
    }
}

/// Sätze des Landes, auch frühere
pub fn eigene_saetze(land: Land) -> impl Iterator<Item = Satz> {
    let r = land.regeln();
    r.saetze.iter().chain(r.saetze_frueher).map(|z| Satz::zehntel(*z))
}

pub struct Spuren<'a> {
    /// Land aus der Umsatzsteuernummer oder der Anschrift, leer ohne Angabe
    pub nummer: &'a str,
    pub iban: &'a str,
    pub waehrung: &'a str,
    /// Text des Belegs in Kleinbuchstaben
    pub text: &'a str,
}

/// Land, dessen Steuer der Beleg ausweist. Ohne Steuer das Land des Lieferanten, soweit es feststeht.
pub fn bestimmen(land: Land, saetze: &[Satz], s: &Spuren) -> String {
    let heim = land.id();
    let gedruckt: Vec<Satz> = saetze.iter().copied().filter(|r| *r != Satz::NULL).collect();
    let iban = s.iban.get(..2).unwrap_or("").to_string();
    if gedruckt.is_empty() {
        return if !s.nummer.is_empty() { s.nummer.into() } else if !iban.is_empty() { iban } else if s.waehrung == "CHF" { "CH".into() } else { String::new() };
    }
    if gedruckt.iter().all(|r| eigene_saetze(land).any(|x| x == *r)) {
        return heim.into();
    }
    // Eine ausländische Nummer sagt mehr als der Satz: 20 % gibt es auch in Frankreich
    if !s.nummer.is_empty() && s.nummer != heim {
        return s.nummer.into();
    }
    let passt = ALLE.into_iter().filter(|l| *l != land).find(|l| gedruckt.iter().all(|r| eigene_saetze(*l).any(|x| x == *r)));
    match passt {
        // Die Schweizer Sätze gibt es sonst nirgends
        Some(Land::Ch) => "CH".into(),
        Some(l) if iban == l.id() || worte(l).iter().any(|w| s.text.contains(w)) => l.id().into(),
        _ => "?".into(),
    }
}

/// Wörter, die auf Belegen eines Landes üblich sind und anderswo kaum vorkommen
fn worte(l: Land) -> &'static [&'static str] {
    match l {
        Land::De => &["deutschland", "germany", "hrb ", "amtsgericht", "ust-idnr. de"],
        Land::At => &["österreich", "austria", "firmenbuch", "fn-nr", "uid-nr. atu"],
        Land::Ch => &["schweiz", "suisse", "svizzera"],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s<'a>(nummer: &'a str, iban: &'a str, waehrung: &'a str, text: &'a str) -> Spuren<'a> {
        Spuren { nummer, iban, waehrung, text }
    }
    fn z(l: &[i64]) -> Vec<Satz> {
        l.iter().map(|x| Satz::zehntel(*x)).collect()
    }

    #[test]
    fn land_der_steuer() {
        // Eigene Sätze entscheiden, auch wenn die Nummer aus einem anderen Land stammt
        assert_eq!(bestimmen(Land::De, &z(&[190, 70]), &s("AT", "", "", "")), "DE");
        assert_eq!(bestimmen(Land::At, &z(&[200]), &s("DE", "", "", "")), "AT");
        // Fremde Sätze
        assert_eq!(bestimmen(Land::At, &z(&[190]), &s("DE", "", "", "")), "DE");
        assert_eq!(bestimmen(Land::De, &z(&[200]), &s("AT", "", "", "")), "AT");
        assert_eq!(bestimmen(Land::De, &z(&[200]), &s("FR", "", "", "")), "FR");
        assert_eq!(bestimmen(Land::At, &z(&[81]), &s("", "", "", "")), "CH");
        assert_eq!(bestimmen(Land::Ch, &z(&[190]), &s("", "DE89", "", "")), "DE");
        assert_eq!(bestimmen(Land::At, &z(&[190]), &s("", "", "", "bäckerei, amtsgericht münchen hrb 123")), "DE");
        // Unklar: fragen
        assert_eq!(bestimmen(Land::At, &z(&[190]), &s("", "", "", "bäckerei")), "?");
        assert_eq!(bestimmen(Land::De, &z(&[200]), &s("", "", "", "café")), "?");
        assert_eq!(bestimmen(Land::De, &z(&[190, 200]), &s("", "", "", "")), "?");
        // Ohne Steuer zählt nur, was feststeht
        assert_eq!(bestimmen(Land::Ch, &[], &s("", "", "", "")), "");
        assert_eq!(bestimmen(Land::Ch, &z(&[0]), &s("IE", "", "", "")), "IE");
    }

    #[test]
    fn waehrung_am_betrag() {
        for (t, soll) in [("Total CHF 1’234.50", "CHF"), ("Summe 12,00 €", "EUR"), ("Total USD 35.00", "USD"), ("Fr. 12.50", "CHF"), ("$ 5.00", "USD"), ("CHF 120.–", "CHF"), ("Summe 12,00", "")] {
            assert_eq!(waehrungen(t).into_iter().next().unwrap_or_default(), soll, "{t}");
        }
        assert_eq!(fremde_waehrung(Land::De, "Gesamt 12,00", "Gesamt 12,00"), "");
        assert_eq!(fremde_waehrung(Land::De, "Total 29.00 EUR", "Total 29.00 EUR\nUSD 31.00"), "");
        assert_eq!(fremde_waehrung(Land::De, "Total 29.00", "CHF 10.00\nTotal 29.00"), "CHF");
        assert_eq!(fremde_waehrung(Land::Ch, "Total 29.00", "10,00 €\nTotal 29,00"), "EUR");
        assert_eq!(fremde_waehrung(Land::Ch, "Total CHF 29.00", "10,00 €\nTotal CHF 29.00"), "");
        assert_eq!(fremde_waehrung(Land::Ch, "Total 29.00", "10,00 €\n$ 11.00"), "?");
    }

    #[test]
    fn nummern_verschiedener_laender() {
        for (v, l) in [("ATU10223006", "AT"), ("CHE-109.322.551 MWST", "CH"), ("DE123456789", "DE"), ("EL123456789", "GR"), ("", ""), ("123", "")] {
            assert_eq!(vat_land(v), l, "{v}");
        }
        assert_eq!(kern("CHE-109.322.551 MWST"), kern("CHE109322551"));
    }
}
