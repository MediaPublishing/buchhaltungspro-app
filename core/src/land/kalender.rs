//! Fristen: deutsche und Schweizer Fristen als einfache Rechnung, österreichische mit Feiertagen nach §§ 108 und 210 BAO.
use crate::db;
use chrono::{Datelike, Duration, NaiveDate};

fn tag(d: &str) -> NaiveDate {
    NaiveDate::parse_from_str(d, "%Y-%m-%d").unwrap_or_default()
}
fn iso(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// Ostersonntag nach dem gregorianischen Kalender (Verfahren von Gauß in der Fassung von Lichtenberg)
fn ostern(jahr: i32) -> NaiveDate {
    let (k, a) = (jahr / 100, jahr % 19);
    let m = 15 + (3 * k + 3) / 4 - (8 * k + 13) / 25;
    let s = 2 - (3 * k + 3) / 4;
    let d = (19 * a + m) % 30;
    let r = (d + a / 11) / 29;
    let og = 21 + d - r;
    let sz = 7 - (jahr + jahr / 4 + s).rem_euclid(7);
    let oe = 7 - (og - sz).rem_euclid(7);
    NaiveDate::from_ymd_opt(jahr, 3, 1).unwrap_or_default() + Duration::days(i64::from(og + oe - 1))
}

/// Feiertag in ganz Österreich, dazu Karfreitag und der 24. Dezember. Der 31. Dezember verschiebt keine Frist.
fn ruhetag(d: NaiveDate) -> bool {
    const FEST: &[(u32, u32)] = &[(1, 1), (1, 6), (5, 1), (8, 15), (10, 26), (11, 1), (12, 8), (12, 24), (12, 25), (12, 26)];
    // Karfreitag, Ostermontag, Christi Himmelfahrt, Pfingstmontag, Fronleichnam
    const BEWEGLICH: &[i64] = &[-2, 1, 39, 50, 60];
    let o = ostern(d.year());
    d.weekday().num_days_from_monday() >= 5 || FEST.contains(&(d.month(), d.day())) || BEWEGLICH.iter().any(|n| o + Duration::days(*n) == d)
}

/// Nächster Tag, der weder Wochenende noch Feiertag noch Karfreitag oder 24. Dezember ist
fn verschieben(d: &str) -> String {
    let mut d = tag(d);
    while ruhetag(d) {
        d += Duration::days(1);
    }
    iso(d)
}

/// UVA: der 15. des zweitfolgenden Monats
pub fn uva(bis: &str) -> String {
    verschieben(&db::add_months(bis, 2, 15))
}
/// Österreichische ZM: Ende des Folgemonats
pub fn zm_at(bis: &str) -> String {
    verschieben(&db::add_months(bis, 1, 31))
}
/// MWST-Abrechnung: 60 Tage nach Ende der Periode. Zu einer Verschiebung auf den nächsten Werktag ist nichts belegt.
pub fn mwst(bis: &str) -> String {
    db::add_days(bis, 60)
}
/// Deutsche Voranmeldung: der zehnte Tag danach, vom Wochenende auf Montag. Feiertage sind nicht berücksichtigt.
pub fn ustva(bis: &str) -> String {
    let n = db::add_days(bis, 10);
    db::add_days(&n, match tag(&n).weekday().num_days_from_monday() { 5 => 2, 6 => 1, _ => 0 })
}
/// Deutsche ZM: 25 Tage nach Ende des Zeitraums
pub fn zm_de(bis: &str) -> String {
    db::add_days(bis, 25)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Die Tabelle aus oesterreich.md, Abschnitt 3.4
    #[test]
    fn oesterreichische_fristen() {
        for (bis, soll_uva, soll_zm) in [
            ("2026-11-30", "2027-01-15", "2026-12-31"), ("2026-12-31", "2027-02-15", "2027-02-01"), ("2027-01-31", "2027-03-15", "2027-03-01"), ("2027-02-28", "2027-04-15", "2027-03-31"),
            ("2027-03-31", "2027-05-18", "2027-04-30"), ("2027-04-30", "2027-06-15", "2027-05-31"), ("2027-05-31", "2027-07-15", "2027-06-30"), ("2027-06-30", "2027-08-16", "2027-08-02"),
            ("2027-07-31", "2027-09-15", "2027-08-31"), ("2027-08-31", "2027-10-15", "2027-09-30"), ("2027-09-30", "2027-11-15", "2027-11-02"), ("2027-10-31", "2027-12-15", "2027-11-30"),
            ("2027-11-30", "2028-01-17", "2027-12-31"), ("2027-12-31", "2028-02-15", "2028-01-31"),
        ] {
            assert_eq!((uva(bis).as_str(), zm_at(bis).as_str()), (soll_uva, soll_zm), "{bis}");
        }
    }

    /// Feiertage 2027 aus oesterreich.md, Abschnitt 15
    #[test]
    fn feiertage_2027() {
        let frei = ["2027-01-01", "2027-01-06", "2027-03-26", "2027-03-29", "2027-05-01", "2027-05-06", "2027-05-17", "2027-05-27", "2027-08-15", "2027-10-26", "2027-11-01", "2027-12-08", "2027-12-24", "2027-12-25", "2027-12-26"];
        let mut d = tag("2027-01-01");
        while d.year() == 2027 {
            let s = iso(d);
            assert_eq!(ruhetag(d), frei.contains(&s.as_str()) || d.weekday().num_days_from_monday() >= 5, "{s}");
            d += Duration::days(1);
        }
        for (j, o) in [(2024, "2024-03-31"), (2025, "2025-04-20"), (2026, "2026-04-05"), (2027, "2027-03-28"), (2028, "2028-04-16"), (2038, "2038-04-25")] {
            assert_eq!(iso(ostern(j)), o);
        }
    }

    #[test]
    fn schweiz_und_deutschland() {
        // 60 Tage nach dem 31.12.2026: 31 im Januar, 28 im Februar, bleibt der 1. März
        assert_eq!((mwst("2026-12-31").as_str(), mwst("2027-03-31").as_str(), mwst("2027-06-30").as_str()), ("2027-03-01", "2027-05-30", "2027-08-29"));
        assert_eq!((ustva("2026-11-30").as_str(), ustva("2026-12-31").as_str(), zm_de("2026-12-31").as_str()), ("2026-12-10", "2027-01-11", "2027-01-25"));
    }
}
