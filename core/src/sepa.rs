//! Zahlungsdatei für offene Lieferantenrechnungen (SEPA-Überweisung, pain.001.001.09).
//! Die App überweist nichts. Die Datei lädst du selbst im Online-Banking hoch und gibst sie dort frei.
use crate::{
    db::{self, audit, de, exec, row, rows, Company, Res},
    einvoice::Xml,
    extract::iban_ok,
    money::{self, Cents},
};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

/// Nur Zeichen, die jede Bank im SEPA-Zahlungsverkehr annimmt
pub fn plain(t: &str, max: usize) -> String {
    let mut o = String::new();
    for c in t.chars() {
        match c {
            'ä' => o.push_str("ae"), 'ö' => o.push_str("oe"), 'ü' => o.push_str("ue"), 'Ä' => o.push_str("Ae"), 'Ö' => o.push_str("Oe"), 'Ü' => o.push_str("Ue"), 'ß' => o.push_str("ss"), '&' => o.push('+'),
            'é' | 'è' | 'ê' | 'ë' => o.push('e'), 'á' | 'à' | 'â' | 'å' => o.push('a'), 'ó' | 'ò' | 'ô' => o.push('o'), 'ú' | 'ù' | 'û' => o.push('u'), 'í' | 'ì' | 'î' => o.push('i'), 'ç' => o.push('c'), 'ñ' => o.push('n'),
            c if c.is_ascii_alphanumeric() || "/-?:().,'+ ".contains(c) => o.push(c),
            _ => o.push(' '),
        }
    }
    o.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect::<String>().trim().to_string()
}

pub fn payable(c: &Connection, co: &Company) -> Res<Value> {
    let mut v = rows(
        c,
        "SELECT d.id, d.partner, d.number, d.doc_date, d.due_date, d.gross, COALESCE(NULLIF(d.iban,''), k.iban, '') iban, COALESCE(k.iban,'') known_iban,
          d.gross - COALESCE((SELECT SUM(amount) FROM allocations a WHERE a.document_id=d.id),0) open,
          (SELECT MAX(r.date) FROM payment_items i JOIN payment_runs r ON r.id=i.run_id WHERE i.document_id=d.id) in_file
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
    }
    let runs = rows(c, "SELECT r.*, b.name bank FROM payment_runs r JOIN bank_accounts b ON b.id=r.bank_id WHERE r.company_id=? ORDER BY r.id DESC LIMIT 20", params![co.id])?;
    Ok(json!({ "items": v, "runs": runs }))
}

pub fn build(c: &Connection, co: &Company, p: &Value) -> Res<(String, Vec<u8>)> {
    let bank = row(c, "SELECT id, name, iban FROM bank_accounts WHERE id=? AND company_id=?", params![p["bank_id"].as_i64(), co.id])?.ok_or("Bitte wähle das Konto, von dem du zahlst.")?;
    let from = bank["iban"].as_str().unwrap_or("").replace(' ', "");
    if !iban_ok(&from) {
        return Err(format!("Beim Bankkonto „{}“ fehlt die IBAN. Trage sie unter Bank ein.", bank["name"].as_str().unwrap_or("")));
    }
    let date = p["date"].as_str().unwrap_or("");
    if !db::valid_date(date) || date < db::today().as_str() {
        return Err("Das Ausführungsdatum muss heute oder später sein.".into());
    }
    let ids: std::collections::BTreeSet<i64> = p["ids"].as_array().into_iter().flatten().filter_map(|x| x.as_i64()).collect();
    if ids.is_empty() {
        return Err("Bitte wähle mindestens eine Rechnung.".into());
    }
    let list = payable(c, co)?;
    let mut items: Vec<(i64, String, String, Cents, String)> = vec![];
    for id in &ids {
        let d = list["items"].as_array().into_iter().flatten().find(|d| d["id"].as_i64() == Some(*id)).ok_or("Eine der Rechnungen ist nicht mehr offen. Lade die Liste neu.")?;
        let t = |k: &str| d[k].as_str().unwrap_or("").to_string();
        if d["iban_ok"] != true {
            return Err(format!("Bei „{}“ fehlt eine gültige IBAN.", t("partner")));
        }
        if d["in_file"].is_string() && p["again"] != true {
            return Err(format!("„{}“ steht schon in einer Zahlungsdatei zum {}. Prüfe erst im Online-Banking, ob sie ausgeführt wurde.", t("partner"), de(&t("in_file"))));
        }
        if d["iban_changed"] == true && p["trust"] != true {
            return Err(format!("Bei „{}“ weicht die IBAN auf der Rechnung von der gespeicherten ab. Frag beim Lieferanten unter der bekannten Nummer nach, bevor du zahlst.", t("partner")));
        }
        items.push((*id, t("partner"), t("iban").replace(' ', ""), d["open"].as_i64().unwrap_or(0), t("number")));
    }
    let total: Cents = items.iter().map(|i| i.3).sum();
    let dec = |v: Cents| format!("{}.{:02}", v / 100, v % 100);
    let now = chrono::Local::now();
    exec(c, "INSERT INTO payment_runs(company_id, bank_id, date, message_id, count, total, created) VALUES(?,?,?,'',?,?,?)", params![co.id, bank["id"].as_i64(), date, items.len() as i64, total, db::now()])?;
    let run = c.last_insert_rowid();
    let msg = format!("BP-{}-{run}", now.format("%Y%m%d%H%M%S"));
    exec(c, "UPDATE payment_runs SET message_id=? WHERE id=?", params![msg, run])?;
    let own = plain(&co.name, 70);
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
            x.wrap("PmtTpInf", |x| x.wrap("SvcLvl", |x| x.el("Cd", "SEPA")));
            x.wrap("ReqdExctnDt", |x| x.el("Dt", date));
            x.wrap("Dbtr", |x| x.el("Nm", &own));
            x.wrap("DbtrAcct", |x| x.wrap("Id", |x| x.el("IBAN", &from)));
            x.wrap("DbtrAgt", |x| x.wrap("FinInstnId", |x| x.wrap("Othr", |x| x.el("Id", "NOTPROVIDED"))));
            x.el("ChrgBr", "SLEV");
            for (id, name, iban, amount, number) in &items {
                x.wrap("CdtTrfTxInf", |x| {
                    x.wrap("PmtId", |x| x.el("EndToEndId", &format!("BP-{run}-{id}")));
                    x.wrap("Amt", |x| x.at("InstdAmt", "Ccy=\"EUR\"", &dec(*amount)));
                    x.wrap("Cdtr", |x| x.el("Nm", &plain(name, 70)));
                    x.wrap("CdtrAcct", |x| x.wrap("Id", |x| x.el("IBAN", iban)));
                    let text = if number.is_empty() { format!("Rechnung vom Beleg {id}") } else { number.clone() };
                    x.wrap("RmtInf", |x| x.el("Ustrd", &plain(&text, 140)));
                });
            }
        });
    });
    x.0.push_str("</Document>\n");
    for (id, _, _, amount, _) in &items {
        exec(c, "INSERT INTO payment_items(run_id, document_id, amount) VALUES(?,?,?)", params![run, id, amount])?;
    }
    audit(c, co.id, "erstellt", "zahlungsdatei", run, &format!("Zahlungsdatei {msg} mit {} Überweisungen über {} € zum {} erstellt", items.len(), money::fmt(total), de(date)), json!(ids))?;
    Ok((format!("SEPA-Ueberweisung {date} {}.xml", items.len()), x.0.into_bytes()))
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
        assert_eq!(plain("Müller & Söhne GmbH – „Café“ <x>", 70), "Mueller + Soehne GmbH Cafe x");
        assert_eq!(plain("a".repeat(200).as_str(), 140).len(), 140);
    }
}
