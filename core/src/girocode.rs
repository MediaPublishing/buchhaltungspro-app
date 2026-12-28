//! GiroCode (EPC-QR-Code): Empfänger, IBAN, Betrag und Zweck als Bildcode für die Banking-App.
use crate::{
    db::{self, row, Company, Res},
    money::Cents, sepa,
};
use qrcodegen::{QrCode, QrCodeEcc, QrSegment, Version};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

/// Inhalt nach EPC069-12, Version 002, ohne Pflicht zur BIC. Lässt sich der Name nicht lateinisch schreiben, gibt es keinen Code.
pub fn payload(name: &str, bic: &str, iban: &str, amount: Cents, purpose: &str) -> Option<String> {
    let name = sepa::name(&[name], true)?;
    let iban = iban.replace(' ', "").to_uppercase();
    if !crate::extract::iban_ok(&iban) || !(1..=99_999_999_999).contains(&amount) {
        return None;
    }
    Some(format!("BCD\n002\n1\nSCT\n{}\n{}\n{iban}\nEUR{}.{:02}\n\n\n{}", bic.replace(' ', ""), name, amount / 100, amount % 100, purpose))
}

/// Zeilen aus dunklen (wahr) und hellen Feldern
pub fn matrix(text: &str) -> Option<Vec<Vec<bool>>> {
    matrix_bis(text, 13)
}
/// Mit der höchsten erlaubten Codegröße: 13 beim GiroCode, 25 bei der Schweizer QR-Rechnung
pub fn matrix_bis(text: &str, version: u8) -> Option<Vec<Vec<bool>>> {
    let seg = [QrSegment::make_bytes(text.as_bytes())];
    let q = QrCode::encode_segments_advanced(&seg, QrCodeEcc::Medium, Version::new(1), Version::new(version), None, false).ok()?;
    Some((0..q.size()).map(|y| (0..q.size()).map(|x| q.get_module(x, y)).collect()).collect())
}

/// Code zum Bezahlen der eigenen Rechnung. Ohne IBAN oder lateinischen Namen in den Firmendaten entfällt er.
pub fn own(c: &Connection, co: &Company, amount: Cents, number: &str) -> Res<Option<String>> {
    if !co.land.kann("giro") {
        return Ok(None);
    }
    let k = row(c, "SELECT name, bic, iban FROM companies WHERE id=?", params![co.id])?.unwrap_or_default();
    let s = |f: &str| k[f].as_str().unwrap_or("");
    Ok(payload(s("name"), s("bic"), s("iban"), amount, number))
}

/// Code, um einen offenen Lieferantenbeleg mit dem Telefon zu bezahlen
pub fn for_document(c: &Connection, co: &Company, id: i64) -> Res<Value> {
    co.land.braucht("giro")?;
    let d = crate::documents::load(c, co, id)?;
    let k = match d.contact_id { Some(i) => row(c, "SELECT name, iban FROM contacts WHERE id=?", params![i])?.unwrap_or_default(), None => Value::Null };
    let iban = if d.iban.is_empty() { k["iban"].as_str().unwrap_or("").to_string() } else { d.iban.clone() };
    let open = if d.status == "neu" { d.gross } else { crate::documents::open_amount(c, &d)? };
    if d.direction != "eingang" || open <= 0 {
        return Err("Für diesen Beleg ist nichts zu bezahlen.".into());
    }
    let name = sepa::name(&[&d.partner, k["name"].as_str().unwrap_or("")], true).ok_or_else(|| sepa::name_missing(std::slice::from_ref(&d.partner)))?;
    let purpose = sepa::purpose(&d.number, id, true);
    let text = payload(&name, "", &iban, open, &purpose).ok_or("Für den GiroCode fehlt eine gültige IBAN des Lieferanten.")?;
    let m = matrix(&text).ok_or("Der GiroCode ließ sich nicht erzeugen.")?;
    Ok(json!({ "rows": m.iter().map(|r| r.iter().map(|b| if *b { '1' } else { '0' }).collect::<String>()).collect::<Vec<_>>(), "name": name, "iban": iban, "amount": open, "purpose": purpose, "due_date": d.due_date, "today": db::today() }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inhalt_nach_epc() {
        let t = payload("Müller  & Söhne", "", "DE89 3704 0044 0532 0130 00", 11900, "RE-1").unwrap();
        assert_eq!(t, "BCD\n002\n1\nSCT\n\nMüller & Söhne\nDE89370400440532013000\nEUR119.00\n\n\nRE-1");
        assert!(payload("Łódź Ščit s.r.o.", "", "DE89370400440532013000", 100, "RE-1").unwrap().contains("\nLodz Scit s.r.o.\n"));
        assert!(payload("日本", "", "DE89370400440532013000", 100, "RE-1").is_none());
        let m = matrix(&t).unwrap();
        // Die drei Suchmuster beginnen dunkel, der Code ist quadratisch
        assert!(m[0][0] && m[0][m.len() - 1] && m[m.len() - 1][0] && m.iter().all(|r| r.len() == m.len()));
        assert!(payload("X", "", "DE00", 100, "").is_none() && payload("X", "", "DE89370400440532013000", 0, "").is_none());
    }
}
