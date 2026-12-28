//! Zahlungsdatei für offene Lieferantenrechnungen (SEPA-Überweisung, pain.001.001.09).
//! In der Schweiz entsteht dieselbe Meldung nach den Swiss Payment Standards, nur für Franken im Inland. Ihr Schema liegt nicht im Projekt.
//! Die App überweist nichts. Die Datei lädst du selbst im Online-Banking hoch und gibst sie dort frei.
use crate::{
    db::{self, audit, de, exec, row, rows, Company, Res},
    einvoice::Xml,
    extract::iban_ok,
    money::Cents,
    qrrechnung::{self, Adresse, QrRechnung},
};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

/// Lateinische Schreibweise für Banken: Akzente und Sonderformen werden zum Grundbuchstaben, übrige Zeichen zu Leerzeichen.
/// Der zweite Wert sagt, ob dabei Buchstaben oder Ziffern anderer Schriften verloren gingen.
/// `wide` lässt für den GiroCode Umlaute, ß und alle Zeichen der Tastatur stehen.
pub(crate) fn latin(t: &str, wide: bool) -> (String, bool) {
    let (mut o, mut lost) = (String::new(), false);
    // Aus „u“ und losem Trema wird erst wieder „ü“. So schreibt macOS Dateinamen.
    for c in t.nfc() {
        if wide && (c.is_ascii_graphic() || "äöüÄÖÜß".contains(c)) {
            o.push(c);
            continue;
        }
        match c {
            'ä' => o.push_str("ae"), 'ö' => o.push_str("oe"), 'ü' => o.push_str("ue"), 'Ä' => o.push_str("Ae"), 'Ö' => o.push_str("Oe"), 'Ü' => o.push_str("Ue"), '&' => o.push('+'), 'µ' => o.push('u'),
            _ => {
                for d in std::iter::once(c).nfkd() {
                    match d {
                        'ß' => o.push_str("ss"), 'ẞ' => o.push_str("SS"), 'æ' => o.push_str("ae"), 'Æ' => o.push_str("Ae"), 'œ' => o.push_str("oe"), 'Œ' => o.push_str("Oe"), 'þ' => o.push_str("th"), 'Þ' => o.push_str("Th"),
                        'ø' => o.push('o'), 'Ø' => o.push('O'), 'ł' => o.push('l'), 'Ł' => o.push('L'), 'đ' | 'ð' => o.push('d'), 'Đ' | 'Ð' => o.push('D'), 'ħ' => o.push('h'), 'Ħ' => o.push('H'), 'ŧ' => o.push('t'), 'Ŧ' => o.push('T'),
                        'ı' => o.push('i'), 'ĸ' => o.push('k'), 'ŋ' => o.push('n'), 'Ŋ' => o.push('N'), 'ə' => o.push('e'), 'Ə' => o.push('E'), 'ƒ' => o.push('f'),
                        // Hauchzeichen und Auslassung aus Umschriften, etwa in Hawaiʻi
                        'ʼ' | 'ʻ' | 'ʾ' | 'ʿ' => o.push('\''),
                        d if d.is_ascii_alphanumeric() || "/-?:().,'+ ".contains(d) => o.push(d),
                        d if is_combining_mark(d) => {}
                        d => {
                            lost |= d.is_alphanumeric();
                            o.push(' ');
                        }
                    }
                }
            }
        }
    }
    (o.split_whitespace().collect::<Vec<_>>().join(" "), lost)
}

fn cut(t: &str, max: usize) -> String {
    t.chars().take(max).collect::<String>().trim().to_string()
}

/// Name für eine Überweisung. Der erste, der sich ohne Verlust lateinisch schreiben lässt, gilt. Bei keinem gibt es keine Zahlung.
pub fn name(options: &[&str], wide: bool) -> Option<String> {
    options.iter().map(|n| latin(n, wide)).find(|(s, lost)| !lost && s.chars().any(char::is_alphanumeric)).map(|(s, _)| cut(&s, 70))
}

/// Verwendungszweck. Ohne lesbare Rechnungsnummer steht dort der Beleg.
pub fn purpose(number: &str, document: i64, wide: bool) -> String {
    let t = cut(&latin(number, wide).0, 140);
    if t.chars().any(char::is_alphanumeric) { t } else { format!("Rechnung vom Beleg {document}") }
}

/// Was zu tun ist, wenn sich Empfänger nicht lateinisch schreiben lassen
pub fn name_missing(names: &[String]) -> String {
    let list = names.iter().map(|n| if n.trim().is_empty() { "einen Kontakt ohne Namen".into() } else { format!("„{n}“") }).collect::<Vec<_>>().join(", ");
    format!("Für {list} fehlt eine lateinische Schreibweise. Banken nehmen bei Überweisungen keine anderen Buchstaben an. Öffne den Kontakt unter „Kontakte“ und schreibe den Namen dort mit lateinischen Buchstaben, so wie er beim Konto des Empfängers steht.")
}

/// In der Schweiz gelten eigene Vorgaben (SPS): Franken im Inland, Anschrift in Feldern, QR- oder Creditor-Referenz.
fn schweiz(co: &Company) -> bool {
    co.regeln().waehrung == "CHF"
}

/// Anschrift des Empfängers: aus dem Code der QR-Rechnung, solange die IBAN dieselbe ist, sonst vom Kontakt
fn empfaenger(d: &Value, iban: &str) -> Adresse {
    let qr = d["qr"].as_str().and_then(|s| serde_json::from_str::<QrRechnung>(s).ok()).filter(|q| q.iban == iban && !q.empfaenger.ort.is_empty() && q.empfaenger.land.len() == 2);
    let mut a = qr.map(|q| q.empfaenger).unwrap_or_else(|| Adresse::aus(d, String::new()));
    for f in [&mut a.strasse, &mut a.nr, &mut a.plz, &mut a.ort] {
        *f = latin(f, false).0;
    }
    a.land.make_ascii_uppercase();
    a
}

/// Warum die App eine Rechnung in der Schweiz nicht in die Zahlungsdatei nimmt. Leer heißt, dass alles passt.
fn sperre(d: &Value, iban: &str, a: &Adresse) -> String {
    let s = |k: &str| d[k].as_str().unwrap_or("");
    if !s("currency").is_empty() {
        return format!("Die Rechnung lautet auf {}. Zahlungen in anderen Währungen kann die App nicht. Zahle sie im E-Banking.", if s("currency") == "?" { "eine andere Währung" } else { s("currency") });
    }
    if iban.is_empty() {
        return "Die IBAN fehlt. Trage sie beim Kontakt ein.".into();
    }
    if !iban_ok(iban) {
        return "Die IBAN stimmt nicht. Vergleiche sie mit der Rechnung.".into();
    }
    if !iban.starts_with("CH") && !iban.starts_with("LI") {
        return "Das Konto liegt im Ausland. Die Zahlungsdatei geht nur für Konten in der Schweiz und in Liechtenstein.".into();
    }
    if let Err(m) = qrrechnung::kombination(iban, s("pay_ref")) {
        return format!("{m} Trage die Zahlungsreferenz beim Beleg ein.");
    }
    if a.ort.is_empty() || a.land.len() != 2 {
        return "Beim Kontakt fehlen Ort oder Land. Beides ist seit November 2026 Pflicht.".into();
    }
    String::new()
}

pub fn payable(c: &Connection, co: &Company) -> Res<Value> {
    let mut v = rows(
        c,
        "SELECT d.id, d.partner, d.number, d.doc_date, d.due_date, d.gross, COALESCE(NULLIF(d.iban,''), k.iban, '') iban, COALESCE(k.iban,'') known_iban, COALESCE(k.name,'') contact,
          d.gross - COALESCE((SELECT SUM(amount) FROM allocations a WHERE a.document_id=d.id),0) open,
          (SELECT MAX(r.date) FROM payment_items i JOIN payment_runs r ON r.id=i.run_id WHERE i.document_id=d.id) in_file,
          d.pay_ref, d.currency, json_extract(d.fields_json, '$.qr.daten') qr, k.street, k.zip, k.city, k.country
         FROM documents d LEFT JOIN contacts k ON k.id=d.contact_id WHERE d.company_id=? AND d.direction='eingang' AND d.status='gebucht' ORDER BY d.due_date='', d.due_date, d.id",
        params![co.id],
    )?;
    v.retain(|d| d["open"].as_i64().unwrap_or(0) > 0);
    for d in &mut v {
        let iban = d["iban"].as_str().unwrap_or("").replace(' ', "");
        d["iban_ok"] = json!(iban_ok(&iban));
        let known = d["known_iban"].as_str().unwrap_or("").replace(' ', "");
        // Eine geänderte Bankverbindung ist das häufigste Zeichen für eine gefälschte Rechnung
        d["iban_changed"] = json!(!known.is_empty() && !iban.is_empty() && known != iban);
        let a = empfaenger(d, &iban);
        if schweiz(co) {
            d["sperre"] = json!(sperre(d, &iban, &a));
            d["adresse"] = json!(a);
        }
        for k in ["qr", "street", "zip", "city", "country"] {
            d.as_object_mut().unwrap().remove(k);
        }
    }
    let runs = rows(c, "SELECT r.*, b.name bank FROM payment_runs r JOIN bank_accounts b ON b.id=r.bank_id WHERE r.company_id=? ORDER BY r.id DESC LIMIT 20", params![co.id])?;
    Ok(json!({ "items": v, "runs": runs }))
}

pub fn build(c: &Connection, co: &Company, p: &Value) -> Res<(String, Vec<u8>)> {
    co.land.braucht("sepa")?;
    let bank = row(c, "SELECT id, name, iban FROM bank_accounts WHERE id=? AND company_id=?", params![p["bank_id"].as_i64(), co.id])?.ok_or("Bitte wähle das Konto, von dem du zahlst.")?;
    let from = bank["iban"].as_str().unwrap_or("").replace(' ', "");
    if !iban_ok(&from) {
        return Err(format!("Beim Bankkonto „{}“ fehlt die IBAN. Trage sie unter Bank ein.", bank["name"].as_str().unwrap_or("")));
    }
    let ch = schweiz(co);
    if ch && (!(from.starts_with("CH") || from.starts_with("LI")) || qrrechnung::ist_qr_iban(&from)) {
        return Err(format!("Das Bankkonto „{}“ braucht eine normale IBAN aus der Schweiz oder Liechtenstein. Eine QR-IBAN ist nur zum Empfangen da.", bank["name"].as_str().unwrap_or("")));
    }
    let date = p["date"].as_str().unwrap_or("");
    if !db::valid_date(date) || date < db::today().as_str() {
        return Err("Das Ausführungsdatum muss heute oder später sein.".into());
    }
    let ids: std::collections::BTreeSet<i64> = p["ids"].as_array().into_iter().flatten().filter_map(|x| x.as_i64()).collect();
    if ids.is_empty() {
        return Err("Bitte wähle mindestens eine Rechnung.".into());
    }
    let own = name(&[&co.name], false).ok_or_else(|| format!("Für deine Firma „{}“ fehlt eine lateinische Schreibweise. Banken nehmen bei Überweisungen keine anderen Buchstaben an. Trage sie unter „Einstellungen“, „Firma“ beim Namen ein.", co.name))?;
    let list = payable(c, co)?;
    let mut nameless: Vec<String> = vec![];
    let mut items: Vec<(i64, String, String, Cents, String)> = vec![];
    let mut inland: Vec<(String, Adresse)> = vec![];
    for id in &ids {
        let d = list["items"].as_array().into_iter().flatten().find(|d| d["id"].as_i64() == Some(*id)).ok_or("Eine der Rechnungen ist nicht mehr offen. Lade die Liste neu.")?;
        let t = |k: &str| d[k].as_str().unwrap_or("").to_string();
        if let Some(m) = d["sperre"].as_str().filter(|m| !m.is_empty()) {
            return Err(format!("„{}“ geht nicht in die Zahlungsdatei: {m}", t("partner")));
        }
        if d["iban_ok"] != true {
            return Err(format!("Bei „{}“ fehlt eine gültige IBAN.", t("partner")));
        }
        if d["in_file"].is_string() && p["again"] != true {
            return Err(format!("„{}“ steht schon in einer Zahlungsdatei zum {}. Prüfe erst im {}, ob sie ausgeführt wurde.", t("partner"), de(&t("in_file")), if schweiz(co) { "E-Banking" } else { "Online-Banking" }));
        }
        if d["iban_changed"] == true && p["trust"] != true {
            return Err(format!("Bei „{}“ weicht die IBAN auf der Rechnung von der gespeicherten ab. Frag beim Lieferanten unter der bekannten Nummer nach, bevor du zahlst.", t("partner")));
        }
        // Am gebuchten Beleg ist der Name fest. Eine lateinische Schreibweise steht dann beim Kontakt.
        match name(&[&t("partner"), &t("contact")], false) {
            Some(n) => {
                items.push((*id, n, t("iban").replace(' ', ""), d["open"].as_i64().unwrap_or(0), purpose(&t("number"), *id, false)));
                inland.push((t("pay_ref"), serde_json::from_value(d["adresse"].clone()).unwrap_or_default()));
            }
            None if !nameless.contains(&t("partner")) => nameless.push(t("partner")),
            None => {}
        }
    }
    if !nameless.is_empty() {
        return Err(name_missing(&nameless));
    }
    let total: Cents = items.iter().map(|i| i.3).sum();
    let dec = |v: Cents| format!("{}.{:02}", v / 100, v % 100);
    let now = chrono::Local::now();
    exec(c, "INSERT INTO payment_runs(company_id, bank_id, date, message_id, count, total, created) VALUES(?,?,?,'',?,?,?)", params![co.id, bank["id"].as_i64(), date, items.len() as i64, total, db::now()])?;
    let run = c.last_insert_rowid();
    let msg = format!("BP-{}-{run}", now.format("%Y%m%d%H%M%S"));
    exec(c, "UPDATE payment_runs SET message_id=? WHERE id=?", params![msg, run])?;
    let mut x = Xml("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:pain.001.001.09\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">".into());
    x.wrap("CstmrCdtTrfInitn", |x| {
        x.wrap("GrpHdr", |x| {
            x.el("MsgId", &msg);
            x.el("CreDtTm", &now.format("%Y-%m-%dT%H:%M:%S").to_string());
            x.el("NbOfTxs", &items.len().to_string());
            x.el("CtrlSum", &dec(total));
            x.wrap("InitgPty", |x| x.el("Nm", &own));
        });
        x.wrap("PmtInf", |x| {
            x.el("PmtInfId", &format!("{msg}-1"));
            x.el("PmtMtd", "TRF");
            // Jede Überweisung einzeln auf dem Kontoauszug, damit der Abgleich sie wiederfindet
            x.el("BtchBookg", "false");
            x.el("NbOfTxs", &items.len().to_string());
            x.el("CtrlSum", &dec(total));
            if !ch {
                x.wrap("PmtTpInf", |x| x.wrap("SvcLvl", |x| x.el("Cd", "SEPA")));
            }
            x.wrap("ReqdExctnDt", |x| x.el("Dt", date));
            x.wrap("Dbtr", |x| x.el("Nm", &own));
            x.wrap("DbtrAcct", |x| x.wrap("Id", |x| x.el("IBAN", &from)));
            if ch {
                // Die Clearingnummer der Bank steht in der IBAN, Stellen 5 bis 9
                let bc = from[4..9].trim_start_matches('0');
                x.wrap("DbtrAgt", |x| x.wrap("FinInstnId", |x| x.wrap("ClrSysMmbId", |x| {
                    x.wrap("ClrSysId", |x| x.el("Cd", "CHBCC"));
                    x.el("MmbId", bc);
                })));
                for ((id, name, iban, amount, text), (reference, a)) in items.iter().zip(&inland) {
                    x.wrap("CdtTrfTxInf", |x| ueberweisung_ch(x, &format!("BP-{run}-{id}"), name, iban, &dec(*amount), text, reference, a));
                }
                return;
            }
            x.wrap("DbtrAgt", |x| x.wrap("FinInstnId", |x| x.wrap("Othr", |x| x.el("Id", "NOTPROVIDED"))));
            x.el("ChrgBr", "SLEV");
            for (id, name, iban, amount, text) in &items {
                x.wrap("CdtTrfTxInf", |x| {
                    x.wrap("PmtId", |x| x.el("EndToEndId", &format!("BP-{run}-{id}")));
                    x.wrap("Amt", |x| x.at("InstdAmt", "Ccy=\"EUR\"", &dec(*amount)));
                    x.wrap("Cdtr", |x| x.el("Nm", name));
                    x.wrap("CdtrAcct", |x| x.wrap("Id", |x| x.el("IBAN", iban)));
                    x.wrap("RmtInf", |x| x.el("Ustrd", text));
                });
            }
        });
    });
    x.0.push_str("</Document>\n");
    for (id, _, _, amount, _) in &items {
        exec(c, "INSERT INTO payment_items(run_id, document_id, amount) VALUES(?,?,?)", params![run, id, amount])?;
    }
    audit(c, co.id, "erstellt", "zahlungsdatei", run, &format!("Zahlungsdatei {msg} mit {} Überweisungen über {} zum {} erstellt", items.len(), co.geld(total), de(date)), json!(ids))?;
    Ok((format!("{} {date} {}.xml", if ch { "Zahlungsauftrag" } else { "SEPA-Ueberweisung" }, items.len()), x.0.into_bytes()))
}

/// Eine Überweisung in Franken im Inland nach SPS, siehe reference/laender/schweiz.md Abschnitt 9. Leere Felder sind dort nicht erlaubt.
#[allow(clippy::too_many_arguments)]
fn ueberweisung_ch(x: &mut Xml, id: &str, name: &str, iban: &str, betrag: &str, text: &str, referenz: &str, a: &Adresse) {
    x.wrap("PmtId", |x| {
        x.el("InstrId", id);
        x.el("EndToEndId", id);
    });
    x.wrap("Amt", |x| x.at("InstdAmt", "Ccy=\"CHF\"", betrag));
    x.wrap("Cdtr", |x| {
        x.el("Nm", name);
        x.wrap("PstlAdr", |x| {
            for (k, v) in [("StrtNm", &a.strasse), ("BldgNb", &a.nr), ("PstCd", &a.plz), ("TwnNm", &a.ort), ("Ctry", &a.land)] {
                if !v.is_empty() {
                    x.el(k, v);
                }
            }
        });
    });
    x.wrap("CdtrAcct", |x| x.wrap("Id", |x| x.el("IBAN", iban)));
    x.wrap("RmtInf", |x| {
        if referenz.is_empty() {
            return x.el("Ustrd", text);
        }
        x.wrap("Strd", |x| x.wrap("CdtrRefInf", |x| {
            x.wrap("Tp", |x| x.wrap("CdOrPrtry", |x| if referenz.starts_with("RF") { x.el("Cd", "SCOR") } else { x.el("Prtry", "QRR") }));
            x.el("Ref", referenz);
        }));
    });
}

/// Nimmt eine nicht verwendete Datei zurück. Die Rechnungen gelten dann wieder als nicht beauftragt.
pub fn discard(c: &Connection, co: &Company, run: i64) -> Res<()> {
    let r = row(c, "SELECT message_id FROM payment_runs WHERE id=? AND company_id=?", params![run, co.id])?.ok_or("Zahlungsdatei nicht gefunden.")?;
    exec(c, "DELETE FROM payment_runs WHERE id=?", params![run])?;
    audit(c, co.id, "verworfen", "zahlungsdatei", run, &format!("Zahlungsdatei {} als nicht verwendet markiert", r["message_id"].as_str().unwrap_or("")), Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nur_erlaubte_zeichen() {
        for (raw, want) in [
            ("Müller & Söhne GmbH – „Café“ <x>", "Mueller + Soehne GmbH Cafe x"),
            ("Łódź Ščit s.r.o.", "Lodz Scit s.r.o."),
            ("Őri Kft. Ødegård Æble œuvre", "Ori Kft. Odegard Aeble oeuvre"),
            ("Þór Đorđević Işık Ţîrlea Nguyễn GROẞ", "Thor Dordevic Isik Tirlea Nguyen GROSS"),
            // Loses Trema und loser Akzent, volle Breite, Ligatur
            ("Mu\u{308}ller Cafe\u{301} ＡＢＣ ﬁx", "Mueller Cafe ABC fix"),
        ] {
            assert_eq!(name(&[raw], false).as_deref(), Some(want));
        }
        assert_eq!(name(&["a".repeat(200).as_str()], false).unwrap().len(), 70);
        assert_eq!(purpose(&"a".repeat(200), 7, false).len(), 140);
    }

    #[test]
    fn verlorene_buchstaben_ergeben_keinen_namen() {
        for raw in ["日本", "Ёлка GmbH", "Αθήνα", "Nihon 日本 K.K.", "", " – ", "…", "한국", "شركة"] {
            assert_eq!((name(&[raw], false), name(&[raw], true)), (None, None), "{raw}");
        }
        assert_eq!(name(&["日本", "Nihon K.K."], false).as_deref(), Some("Nihon K.K."));
        // Der GiroCode ist UTF-8 und behält Umlaute
        assert_eq!(name(&["Łódź  Müller & Söhne"], true).as_deref(), Some("Lodz Müller & Söhne"));
        assert_eq!((purpose("", 7, false), purpose("日本", 7, true), purpose(" – ", 7, false)), ("Rechnung vom Beleg 7".into(), "Rechnung vom Beleg 7".into(), "Rechnung vom Beleg 7".into()));
        assert_eq!((purpose("RE_1/Š", 7, false), purpose("RE_1/Š", 7, true)), ("RE 1/S".into(), "RE_1/S".into()));
    }
}
