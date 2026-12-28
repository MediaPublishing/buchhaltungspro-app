//! Was an amtlicher oder offizieller Stelle geprüft ist und was nicht. Oberfläche, Auswertungen und PDF lesen den Stand nur hier.
//!
//! Ein Eintrag gilt erst als geprüft, wenn unter docs/nachweise/ ein Beleg liegt und hier eingetragen ist.
//! Wie ein Beleg aussehen muss, steht in docs/ENTWICKLUNG.md. Die Tests unten halten beides zusammen.
use serde_json::{json, Value};

pub struct Stand {
    pub id: &'static str,
    pub title: &'static str,
    /// Hinweis, solange der Beleg fehlt
    pub open: &'static str,
    /// Was die Prüfung bestätigen muss
    pub needed: &'static str,
    /// Datei unter docs/nachweise/, leer heißt ungeprüft
    pub proof: &'static str,
}

pub const LIST: [Stand; 8] = [
    Stand {
        id: "xrechnung",
        title: "XRechnung",
        open: "Die XRechnung ist nicht amtlich geprüft. Stand: Beispielrechnungen mit dem Prüfprogramm der KoSIT (1.6.3, XRechnung 3.0.2) geprüft. Teste die erste Datei mit deinem Empfänger, bevor du dich darauf verlässt.",
        needed: "Prüfbericht des KoSIT-Validators mit der gültigen XRechnung-Konfiguration für Rechnungen mit allen Steuerarten der App.",
        proof: "",
    },
    Stand {
        id: "sepa",
        title: "SEPA-Zahlungsdatei",
        open: "Die SEPA-Datei ist nicht amtlich geprüft. Stand: Beispieldateien gegen das Schema der Deutschen Kreditwirtschaft für die Fassungen 3.7 und 3.8 geprüft, mit der Spezifikation 3.9 verglichen, noch nicht bei einer Bank getestet. Teste sie beim ersten Mal mit einer einzelnen kleinen Rechnung.",
        needed: "Prüfung gegen das Schema der gültigen Fassung der Deutschen Kreditwirtschaft und eine angenommene Testüberweisung bei einer Bank.",
        proof: "",
    },
    Stand {
        id: "datev",
        title: "DATEV-Buchungsstapel",
        open: "Die DATEV-Datei ist nicht amtlich geprüft. Ihr Aufbau ist mit Beschreibung und Musterdatei von DATEV verglichen, nicht mit dem DATEV-Prüfprogramm geprüft und nicht in einer Kanzlei importiert. Teste sie vor echtem Einsatz mit deiner Steuerberatung.",
        needed: "Fehlerfreier Import in DATEV Rechnungswesen oder Protokoll des DATEV-Prüfprogramms.",
        proof: "",
    },
    Stand {
        id: "steuer2027",
        title: "Konten und Kennzahlen 2027",
        open: "Kontonummern und Kennzahlen für 2027 sind nicht amtlich geprüft. Vergleiche sie mit dem Formular des Finanzamts, bevor du etwas überträgst.",
        needed: "Abgleich mit den veröffentlichten Kontenrahmen und den amtlichen Vordrucken für Umsatzsteuer und EÜR 2027.",
        proof: "",
    },
    // Die drei Wege zur AI. Dieselben Sätze stehen in docs/ANLEITUNG.md unter „Was bei der AI noch nicht geprüft ist“ und sonst nirgends.
    Stand {
        id: "chatgpt",
        title: "Anmeldung mit ChatGPT",
        open: "Die Anmeldung mit ChatGPT ist noch nicht mit einem echten Abo geprüft, bisher nur mit einem nachgestellten Dienst.",
        needed: "Anmelden, Konten vorschlagen lassen, chatten, Zugang erneuern und abmelden mit einem echten ChatGPT-Abo auf dem Mac.",
        proof: "chatgpt-abo.md",
    },
    Stand {
        id: "openrouter",
        title: "OpenRouter",
        open: "Die Verbindung mit OpenRouter ist noch nicht mit einem echten Konto geprüft, bisher nur mit einem nachgestellten Dienst.",
        needed: "Verbinden per Klick mit Limit und eine Anfrage mit einem echten Konto bei OpenRouter.",
        proof: "",
    },
    Stand {
        id: "claude-erweiterung",
        title: "Erweiterung für Claude",
        open: "Die Erweiterung für Claude ist noch nicht mit der echten Claude-App geprüft. Klappt sie bei dir nicht, nimm den Weg von Hand.",
        needed: "Installieren in Claude auf Mac und Windows, ein Aufruf und ein weiterer nach einem Update von Buchhaltungspro.",
        proof: "",
    },
    Stand {
        id: "zahlung-ch",
        title: "Zahlungsdatei für die Schweiz",
        open: "Noch bei keiner Schweizer Bank getestet. Die Zahlungsdatei ist nicht amtlich geprüft. Ihr Aufbau folgt den Swiss Payment Standards 2026, das Schema dazu lag beim Bau nicht vor. Teste sie beim ersten Mal mit einer einzelnen kleinen Rechnung.",
        needed: "Prüfung gegen das Schema pain.001.001.09.ch.03 und eine angenommene Testzahlung bei einer Schweizer Bank.",
        proof: "",
    },
];

pub fn get(id: &str) -> Option<&'static Stand> {
    LIST.iter().find(|s| s.id == id)
}

/// Hinweis für Zeiträume, deren Kennzahlen noch niemand abgeglichen hat
pub fn tax_note(to: &str) -> Option<&'static str> {
    get("steuer2027").filter(|s| s.proof.is_empty() && to >= "2027-01-01").map(|s| s.open)
}

pub fn list() -> Value {
    LIST.iter().map(|s| json!({ "id": s.id, "title": s.title, "checked": !s.proof.is_empty(), "open": s.open, "needed": s.needed, "proof": s.proof })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nichts gilt als geprüft ohne einen Beleg, der wirklich im Projekt liegt
    #[test]
    fn ohne_beleg_gilt_nichts_als_geprueft() {
        let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs");
        let dir = docs.join("nachweise");
        for s in &LIST {
            assert!((s.open.contains("nicht amtlich geprüft") || s.open.contains("noch nicht mit ")) && !s.needed.is_empty(), "{}", s.id);
            // Die Sätze zur AI stehen genau so lange in der Anleitung, wie sie gelten
            if s.open.contains("noch nicht mit ") {
                let anleitung = std::fs::read_to_string(docs.join("ANLEITUNG.md")).unwrap();
                assert_eq!(anleitung.contains(s.open), s.proof.is_empty(), "{}: docs/ANLEITUNG.md passt nicht zum Prüfstand", s.id);
            }
            if !s.proof.is_empty() {
                let f = dir.join(s.proof);
                assert!(f.is_file() && f.metadata().is_ok_and(|m| m.len() > 200), "{}: Beleg {} fehlt", s.id, f.display());
            }
        }
        let l = list();
        for (id, s) in ["xrechnung", "sepa", "datev", "steuer2027", "chatgpt", "openrouter", "claude-erweiterung"].iter().zip(l.as_array().unwrap()) {
            assert_eq!((s["id"].as_str(), s["checked"].as_bool()), (Some(*id), Some(!s["proof"].as_str().unwrap().is_empty())));
        }
    }

    #[test]
    fn hinweis_erst_ab_2027() {
        assert!(tax_note("2026-12-31").is_none());
        assert_eq!(tax_note("2027-01-31").is_some(), get("steuer2027").unwrap().proof.is_empty());
    }
}
