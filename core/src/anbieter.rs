//! OpenAI, Claude, Gemini und Grok: Adressen, Kopfzeilen, Felder, Modell-Listen und Fehler.
//! Alles folgt den offiziellen Seiten, Stand 25.12.2026, siehe docs/ENTWICKLUNG.md. Was dort nicht belegt ist, steht hier nicht.
//! Dieses Modul baut Anfragen und liest Antworten. Es öffnet keine Verbindung und kennt keinen Speicher für Schlüssel.
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Anbieter {
    OpenAi,
    Claude,
    Gemini,
    Grok,
}

pub const ALLE: [Anbieter; 4] = [Anbieter::OpenAi, Anbieter::Claude, Anbieter::Gemini, Anbieter::Grok];

/// Womit sich die App anmeldet. Eine zweite Art wie „Sign in with ChatGPT“ käme als weiterer Fall hierher und nach `kopf`.
pub enum Zugang {
    Schluessel(String),
}

/// Was die AI bekommt: feste Anweisungen der App, getrennt davon die Daten und die Form der Antwort.
/// Das Schema enthält nie Daten, denn Anbieter speichern es zwischen.
pub struct Auftrag {
    pub anweisung: &'static str,
    pub daten: String,
    pub schema: Value,
}

/// Eine fertige Anfrage. Der Schlüssel steht nur in den Kopfzeilen und lebt nur für diese Anfrage. Ohne Inhalt ist es ein GET.
pub struct Anfrage {
    pub url: String,
    pub kopf: Vec<(&'static str, String)>,
    pub inhalt: Option<String>,
}

/// Warum aus einer angenommenen Anfrage kein Ergebnis wurde
#[derive(Debug, PartialEq)]
pub enum Unbrauchbar {
    Abgelehnt,
    Abgeschnitten,
    Unklar,
}

/// Was ein Fehlercode für den Menschen bedeutet
#[derive(Debug, PartialEq)]
pub enum Grund {
    Schluessel,
    Zugriff,
    Abrechnung,
    Modell,
    Gross,
    Warten,
    Stoerung,
    Anfrage,
}

/// Text mit diesem Feldnamen aus allen Inhalten einer Art
fn texte(inhalte: &Value, art: &str) -> String {
    inhalte.as_array().into_iter().flatten().filter(|x| x["type"] == art).filter_map(|x| x["text"].as_str()).collect()
}

/// Für Werte in einer Adresse, zum Beispiel die Marke der nächsten Seite
fn url(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

impl Anbieter {
    pub fn von(id: &str) -> Option<Anbieter> {
        ALLE.into_iter().find(|a| a.id() == id)
    }

    pub fn id(self) -> &'static str {
        match self {
            Anbieter::OpenAi => "openai",
            Anbieter::Claude => "claude",
            Anbieter::Gemini => "gemini",
            Anbieter::Grok => "grok",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Anbieter::OpenAi => "OpenAI",
            Anbieter::Claude => "Claude",
            Anbieter::Gemini => "Gemini",
            Anbieter::Grok => "Grok",
        }
    }

    fn basis(self) -> &'static str {
        match self {
            Anbieter::OpenAi => "https://api.openai.com/v1",
            Anbieter::Claude => "https://api.anthropic.com/v1",
            Anbieter::Gemini => "https://generativelanguage.googleapis.com/v1beta",
            Anbieter::Grok => "https://api.grok.com/v1",
        }
    }

    /// Vorschlag, bis der Mensch selbst wählt. Zuordnen und Auslesen braucht kein großes Modell.
    pub fn standard(self) -> &'static str {
        match self {
            Anbieter::OpenAi => "gpt-6-luna",
            Anbieter::Claude => "claude-haiku-5-5",
            Anbieter::Gemini => "gemini-3.5-flash-lite",
            Anbieter::Grok => "grok-4.7",
        }
    }

    /// Was die Oberfläche über den Anbieter sagt
    pub fn info(self) -> Value {
        let (firma, stark, daten) = match self {
            Anbieter::OpenAi => ("OpenAI", "gpt-6.2-sol", "OpenAI nutzt Daten aus diesem Weg laut eigener Angabe nur zum Training, wenn du dort ausdrücklich zustimmst. Zur Missbrauchsprüfung bewahrt OpenAI sie bis zu 30 Tage auf."),
            Anbieter::Claude => ("Anthropic", "claude-opus-5-6", "Anthropic nutzt Daten aus diesem Weg laut eigener Angabe nur zum Training, wenn du dort ausdrücklich zustimmst. Rechne mit bis zu 30 Tagen Aufbewahrung, bei Verstößen gegen die Richtlinien länger."),
            Anbieter::Gemini => ("Google", "gemini-4-neon", "Mit aktiver Abrechnung nutzt Google die Daten laut eigener Angabe nicht zur Verbesserung seiner Produkte. Für Missbrauchsprüfung und rechtliche Pflichten protokolliert Google sie begrenzt."),
            Anbieter::Grok => ("xAI", "grok-4.7", "xAI nutzt Daten aus diesem Weg laut eigener Angabe nur zum Training, wenn du ausdrücklich zustimmst. Zur Missbrauchsprüfung bewahrt xAI sie 30 Tage auf. Eine Verarbeitung in der EU sagt xAI nicht zu."),
        };
        let hinweis = match self {
            Anbieter::Gemini => "Der Schlüssel braucht eine aktive Abrechnung bei Google.",
            Anbieter::Grok => "Lade vorher Guthaben auf dein Konto bei xAI.",
            _ => "",
        };
        // Ein Abo in fremden Apps ist bei Claude untersagt, für Gemini und Grok ist kein erlaubter Weg belegt. Für OpenAI ist die Anmeldung noch nicht gebaut.
        json!({ "id": self.id(), "name": self.name(), "firma": firma, "standard": self.standard(), "stark": stark, "daten": daten, "hinweis": hinweis, "adresse": self.basis().split('/').nth(2) })
    }

    fn kopf(self, z: &Zugang) -> Vec<(&'static str, String)> {
        let Zugang::Schluessel(k) = z;
        match self {
            Anbieter::OpenAi | Anbieter::Grok => vec![("Authorization", format!("Bearer {k}"))],
            Anbieter::Claude => vec![("Authorization", format!("Bearer {k}")), ("anthropic-version", "2026-10-21".into())],
            Anbieter::Gemini => vec![("x-goog-api-key", k.clone()), ("Api-Revision", "2026-05-20".into())],
        }
    }

    /// Anweisung und Daten gehen als zwei getrennte Teile derselben Nachricht hinaus.
    pub fn anfrage(self, z: &Zugang, modell: &str, a: &Auftrag) -> Anfrage {
        let (weg, inhalt) = match self {
            Anbieter::OpenAi | Anbieter::Grok => ("responses", json!({ "model": modell, "store": false,
                "input": [{ "role": "user", "content": [{ "type": "input_text", "text": a.anweisung }, { "type": "input_text", "text": a.daten }] }],
                "text": { "format": { "type": "json_schema", "name": "antwort", "strict": true, "schema": a.schema } } })),
            // Das Nachdenken zählt bei großen Modellen in `max_tokens`, deshalb die hohe Grenze
            Anbieter::Claude => ("messages", json!({ "model": modell, "max_tokens": 16000,
                "messages": [{ "role": "user", "content": [{ "type": "text", "text": a.anweisung }, { "type": "text", "text": a.daten }] }],
                "output_config": { "format": { "type": "json_schema", "schema": a.schema } } })),
            Anbieter::Gemini => ("interactions", json!({ "model": modell, "store": false,
                "input": [{ "type": "text", "text": a.anweisung }, { "type": "text", "text": a.daten }],
                "response_format": { "type": "text", "mime_type": "application/json", "schema": a.schema } })),
        };
        let mut kopf = self.kopf(z);
        kopf.push(("Content-Type", "application/json".into()));
        Anfrage { url: format!("{}/{weg}", self.basis()), kopf, inhalt: Some(inhalt.to_string()) }
    }

    /// Holt den Antworttext aus der Hülle des Anbieters. Nur eine vollständige Antwort zählt.
    pub fn antwort(self, inhalt: &str) -> Result<String, Unbrauchbar> {
        let v: Value = serde_json::from_str(inhalt).map_err(|_| Unbrauchbar::Unklar)?;
        let letzter = |l: &Value, art: &str| l.as_array().into_iter().flatten().rfind(|x| x["type"] == art).map(|x| x["content"].clone()).unwrap_or_default();
        let text = match self {
            Anbieter::OpenAi | Anbieter::Grok => {
                let teile = letzter(&v["output"], "message");
                if teile.as_array().into_iter().flatten().any(|t| t["type"] == "refusal") {
                    return Err(Unbrauchbar::Abgelehnt);
                }
                match v["status"].as_str() {
                    Some("completed") => texte(&teile, "output_text"),
                    Some("incomplete") => return Err(Unbrauchbar::Abgeschnitten),
                    _ => return Err(Unbrauchbar::Unklar),
                }
            }
            Anbieter::Claude => match v["stop_reason"].as_str() {
                Some("end_turn") => v["content"].as_array().into_iter().flatten().rfind(|x| x["type"] == "text").and_then(|x| x["text"].as_str()).unwrap_or("").to_string(),
                Some("refusal") => return Err(Unbrauchbar::Abgelehnt),
                Some("max_tokens") => return Err(Unbrauchbar::Abgeschnitten),
                _ => return Err(Unbrauchbar::Unklar),
            },
            Anbieter::Gemini if v["status"] == "completed" => texte(&letzter(&v["steps"], "model_output"), "text"),
            Anbieter::Gemini => return Err(Unbrauchbar::Unklar),
        };
        if text.trim().is_empty() { Err(Unbrauchbar::Unklar) } else { Ok(text) }
    }

    /// Eine Seite der Modell-Liste. `weiter` ist die Marke aus der Seite davor, am Anfang leer.
    pub fn modelle(self, z: &Zugang, weiter: &str) -> Anfrage {
        let ab = |feld: &str| if weiter.is_empty() { String::new() } else { format!("{feld}={}", url(weiter)) };
        let frage = match self {
            Anbieter::OpenAi => ab("after"),
            Anbieter::Claude => ab("after_id"),
            Anbieter::Gemini => ab("pageToken"),
            Anbieter::Grok => String::new(),
        };
        Anfrage { url: format!("{}/models{}{frage}", self.basis(), if frage.is_empty() { "" } else { "?" }), kopf: self.kopf(z), inhalt: None }
    }

    /// Modelle einer Seite als Kennung und Name, dazu die Marke der nächsten Seite
    pub fn modell_liste(self, inhalt: &str) -> Option<(Vec<(String, String)>, String)> {
        let v: Value = serde_json::from_str(inhalt).ok()?;
        let s = |x: &Value| x.as_str().unwrap_or("").to_string();
        let (feld, id, name) = if self == Anbieter::Gemini { ("models", "name", "displayName") } else { ("data", "id", "display_name") };
        let liste: Vec<(String, String)> = v[feld].as_array()?.iter()
            // Ohne geordnete Antwort nützt ein Modell hier nichts. Claude nennt das je Modell.
            .filter(|m| m["capabilities"]["structured_outputs"] != false && m["capabilities"]["structured_outputs"]["supported"] != false)
            .map(|m| (s(&m[id]).trim_start_matches("models/").to_string(), s(&m[name]))).filter(|m| modell_ok(&m.0)).collect();
        let weiter = match self {
            Anbieter::OpenAi if v["has_more"] == true => s(&v["last_id"]),
            // Die Seiten von Claude enden, wenn keine Modelle mehr kommen
            Anbieter::Claude => v["data"].as_array()?.last().map(|m| s(&m["id"])).unwrap_or_default(),
            Anbieter::Gemini => s(&v["nextPageToken"]),
            _ => String::new(),
        };
        Some((liste, weiter))
    }

    pub fn grund(self, status: u16, inhalt: &str) -> Grund {
        let v: Value = serde_json::from_str(inhalt).unwrap_or_default();
        let code = [&v["error"]["code"], &v["error"]["details"]["error_code"]].iter().find_map(|x| x.as_str()).unwrap_or("");
        match status {
            401 => Grund::Schluessel,
            // Grok meldet auch einen falschen Schlüssel als 400
            400 if self == Anbieter::Grok => Grund::Schluessel,
            402 => Grund::Abrechnung,
            403 => Grund::Zugriff,
            404 => Grund::Modell,
            413 => Grund::Gross,
            429 if ["credit_balance_exhausted", "enforced_spend_limit_reached", "quota_exceeded"].contains(&code) => Grund::Abrechnung,
            429 => Grund::Warten,
            408 | 500.. => Grund::Stoerung,
            _ => Grund::Anfrage,
        }
    }
}

/// Kennungen von Modellen gehen in jede Anfrage und dürfen nichts anderes enthalten
pub fn modell_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 100 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:/@()".contains(c))
}
