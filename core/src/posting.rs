//! Aus einer Buchung mit Gegenkonto und Aufteilung werden ausgeglichene Soll/Haben-Zeilen.
use crate::{chart, land::Land, money::{self, Cents}, tax};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Soll,
    Haben,
}

impl Side {
    pub fn other(self) -> Side {
        if self == Side::Soll { Side::Haben } else { Side::Soll }
    }
}

/// Eine Zeile der Aufteilung. `gross` ist der Betrag, der auf das Gegenkonto läuft.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Split {
    pub account: String,
    pub tax: String,
    pub gross: Cents,
    #[serde(default)]
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Posting {
    pub counter: String,
    /// Seite, auf der das Gegenkonto steht
    pub counter_side: Side,
    pub splits: Vec<Split>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Line {
    pub account: String,
    pub debit: Cents,
    pub credit: Cents,
    pub tax: String,
    /// counter, base, tax_in, tax_out, tax_cost (geschuldete Steuer ohne Abzug, Teil der Kosten)
    pub role: String,
    pub split: i64,
    pub text: String,
}

fn line(account: &str, side: Side, amount: Cents, tax: &str, role: &str, split: i64, text: &str) -> Line {
    // Negative Beträge (Gutschriften) wechseln die Seite.
    let (side, amount) = if amount < 0 { (side.other(), -amount) } else { (side, amount) };
    let (debit, credit) = if side == Side::Soll { (amount, 0) } else { (0, amount) };
    Line { account: account.into(), debit, credit, tax: tax.into(), role: role.into(), split, text: text.into() }
}

pub fn build(chart: &str, p: &Posting) -> Result<Vec<Line>, String> {
    if p.splits.is_empty() {
        return Err("Die Buchung hat keine Aufteilung.".into());
    }
    let total: Cents = p.splits.iter().map(|s| s.gross).sum();
    let side = p.counter_side.other();
    let land = Land::vom_rahmen(chart);
    let mut out = vec![line(&p.counter, p.counter_side, total, "OHNE", "counter", 0, "")];
    for (i, s) in p.splits.iter().enumerate() {
        let n = i as i64 + 1;
        if s.gross == 0 {
            return Err(format!("Zeile {n} der Aufteilung hat keinen Betrag."));
        }
        if s.account.is_empty() {
            return Err(format!("Zeile {n} der Aufteilung hat kein Konto."));
        }
        if s.account == p.counter {
            return Err(format!("Konto und Gegenkonto sind gleich ({}).", s.account));
        }
        // Der Kontenrahmen bestimmt das Land. Schlüssel anderer Länder kommen hier nicht durch, egal woher die Buchung stammt.
        let code = land.schluessel(&s.tax)?;
        match code.kind {
            tax::Kind::Zoll => {
                let own = chart::no(chart, code.in_key);
                if s.account != own {
                    return Err(format!("Bei „{}“ ist der ganze Betrag Vorsteuer. Buche ihn auf das Konto {own}.", code.label));
                }
                out.push(line(own, side, s.gross, code.code, "tax_in", n, &s.text));
            }
            tax::Kind::None | tax::Kind::Exempt => {
                out.push(line(&s.account, side, s.gross, code.code, "base", n, &s.text));
            }
            tax::Kind::Input | tax::Kind::Output => {
                let t = money::tax_from_gross(s.gross, code.rate);
                let (key, role) = if code.kind == tax::Kind::Input { (code.in_key, "tax_in") } else { (code.out_key, "tax_out") };
                out.push(line(&s.account, side, s.gross - t, code.code, "base", n, &s.text));
                if t != 0 {
                    out.push(line(chart::no(chart, key), side, t, code.code, role, n, ""));
                }
            }
            tax::Kind::Both => {
                let t = money::tax_from_net(s.gross, code.rate);
                out.push(line(&s.account, side, s.gross, code.code, "base", n, &s.text));
                if t != 0 {
                    out.push(line(chart::no(chart, code.in_key), side, t, code.code, "tax_in", n, ""));
                    out.push(line(chart::no(chart, code.out_key), side.other(), t, code.code, "tax_out", n, ""));
                }
            }
            tax::Kind::Owed => {
                let t = money::tax_from_net(s.gross, code.rate);
                out.push(line(&s.account, side, s.gross, code.code, "base", n, &s.text));
                if t != 0 {
                    out.push(line(&s.account, side, t, code.code, "tax_cost", n, ""));
                    out.push(line(chart::no(chart, code.out_key), side.other(), t, code.code, "tax_out", n, ""));
                }
            }
        }
    }
    check(&out)?;
    Ok(out)
}

/// Soll muss immer gleich Haben sein.
pub fn check(lines: &[Line]) -> Result<(), String> {
    let (d, c) = lines.iter().fold((0, 0), |(d, c), l| (d + l.debit, c + l.credit));
    if d != c {
        return Err("Soll und Haben sind nicht gleich.".into());
    }
    if lines.iter().any(|l| l.debit < 0 || l.credit < 0) {
        return Err("Negative Beträge sind in Buchungszeilen nicht erlaubt.".into());
    }
    Ok(())
}

/// Spiegelbild für einen Storno.
pub fn reverse(lines: &[Line]) -> Vec<Line> {
    lines.iter().cloned().map(|mut l| { std::mem::swap(&mut l.debit, &mut l.credit); l }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(account: &str, tax: &str, gross: Cents) -> Split {
        Split { account: account.into(), tax: tax.into(), gross, text: String::new() }
    }
    fn p(counter: &str, side: Side, splits: Vec<Split>) -> Posting {
        Posting { counter: counter.into(), counter_side: side, splits }
    }
    fn get(l: &[Line], acc: &str) -> (Cents, Cents) {
        l.iter().filter(|x| x.account == acc).fold((0, 0), |(d, c), x| (d + x.debit, c + x.credit))
    }

    #[test]
    fn eingangsrechnung_in_beiden_kontenrahmen() {
        let l = build("SKR03", &p("70001", Side::Haben, vec![s("4930", "VST19", 11900)])).unwrap();
        assert_eq!(get(&l, "4930"), (10000, 0));
        assert_eq!(get(&l, "1576"), (1900, 0));
        assert_eq!(get(&l, "70001"), (0, 11900));
        let l = build("SKR04", &p("70001", Side::Haben, vec![s("6815", "VST19", 11900)])).unwrap();
        assert_eq!(get(&l, "1406"), (1900, 0));
    }

    #[test]
    fn reverse_charge_ist_steuerneutral() {
        let l = build("SKR03", &p("70002", Side::Haben, vec![s("3123", "RCEU19", 2900)])).unwrap();
        assert_eq!(get(&l, "3123"), (2900, 0));
        assert_eq!(get(&l, "1577"), (551, 0));
        assert_eq!(get(&l, "1787"), (0, 551));
        assert_eq!(get(&l, "70002"), (0, 2900));
    }

    #[test]
    fn geschuldete_steuer_ohne_abzug_wird_kosten() {
        let l = build("SKR03", &p("70002", Side::Haben, vec![s("3143", "RCEU19X", 2900)])).unwrap();
        assert_eq!(get(&l, "3143"), (3451, 0));
        assert_eq!(get(&l, "1787"), (0, 551));
        assert_eq!(get(&l, "70002"), (0, 2900));
        let l = build("SKR04", &p("70002", Side::Haben, vec![s("5435", "IGE19X", -10000)])).unwrap();
        assert_eq!((get(&l, "5435"), get(&l, "3804")), ((0, 11900), (1900, 0)));
    }

    #[test]
    fn gutschrift_wechselt_die_seite() {
        let l = build("SKR03", &p("10001", Side::Soll, vec![s("8400", "UST19", -11900)])).unwrap();
        assert_eq!(get(&l, "10001"), (0, 11900));
        assert_eq!(get(&l, "8400"), (10000, 0));
        assert_eq!(get(&l, "1776"), (1900, 0));
    }

    #[test]
    fn soll_gleich_haben_fuer_alle_steuerschluessel_und_betraege() {
        for chart in ["SKR03", "SKR04"] {
            for t in tax::TAX_CODES {
                for gross in (1..5000).step_by(7).chain([-1, -999, 123456789]) {
                    for side in [Side::Soll, Side::Haben] {
                        let l = build(chart, &p("70001", side, vec![s("4900", t.code, gross), s("4930", "VST7", 333)])).unwrap();
                        check(&l).unwrap();
                        check(&reverse(&l)).unwrap();
                    }
                }
            }
        }
    }

    #[test]
    fn fehlerhafte_buchungen_werden_abgelehnt() {
        assert!(build("SKR03", &p("1200", Side::Haben, vec![])).is_err());
        assert!(build("SKR03", &p("1200", Side::Haben, vec![s("4930", "VST19", 0)])).is_err());
        assert!(build("SKR03", &p("1200", Side::Haben, vec![s("1200", "OHNE", 100)])).is_err());
        assert!(build("SKR03", &p("1200", Side::Haben, vec![s("4930", "QUATSCH", 100)])).is_err());
        let schief = vec![line("1200", Side::Soll, 100, "OHNE", "base", 1, ""), line("8400", Side::Haben, 99, "OHNE", "base", 1, "")];
        assert!(check(&schief).is_err());
    }
}
