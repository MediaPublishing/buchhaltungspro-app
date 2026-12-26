//! ChatGPT-Abo, OpenAI, Claude, Gemini, Grok und OpenRouter: Adressen, Kopfzeilen, Felder, Modell-Listen und Fehler.
//! Alles folgt den offiziellen Seiten, Stand 26.12.2026, siehe docs/ENTWICKLUNG.md. Was dort nicht belegt ist, steht hier nicht.
//! Dieses Modul baut Anfragen und liest Antworten. Es öffnet keine Verbindung und kennt keinen Speicher für Schlüssel.
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Anbieter {
    OpenAi,
    Claude,
    Gemini,
    Grok,
    OpenRouter,
    /// OpenAI über das Abo des Menschen. Ein eigener Eintrag, damit weder Zustimmung noch Zugang für `OpenAi` gelten und umgekehrt.
    ChatGpt,
}

pub const ALLE: [Anbieter; 6] = [Anbieter::OpenAi, Anbieter::Claude, Anbieter::Gemini, Anbieter::Grok, Anbieter::OpenRouter, Anbieter::ChatGpt];

/// Womit sich die App anmeldet
#[derive(Clone, PartialEq)]
pub enum Zugang {
    Schluessel(String),
    /// Der kurzlebige Zugang aus der Anmeldung mit ChatGPT
    Abo(String),
}

impl Zugang {
    pub fn wert(&self) -> &str {
        match self {
            Zugang::Schluessel(s) | Zugang::Abo(s) => s,
        }
    }
}

/// Was die AI bekommt: feste Anweisungen der App, getrennt davon die Daten und die Form der Antwort.
/// Das Schema enthält nie Daten, denn Anbieter speichern es zwischen.
pub struct Auftrag {
    pub anweisung: &'static str,
    pub daten: String,
    pub schema: Value,
    /// Ohne Feld für die Form steht das Schema in der Anweisung. Das braucht nur das ChatGPT-Abo, wenn es das Feld ablehnt.
    pub formfeld: bool,
}

/// Eine fertige Anfrage. Der Schlüssel steht nur in den Kopfzeilen und lebt nur für diese Anfrage. Ohne Inhalt ist es ein GET.
pub struct Anfrage {
    pub url: String,
    pub kopf: Vec<(&'static str, String)>,
    pub inhalt: Option<String>,
    /// Die Antwort kommt als Strom von Ereignissen und endet mit einem davon, siehe `Strom`
    pub strom: bool,
}

/// Warum aus einer angenommenen Anfrage kein Ergebnis wurde
#[derive(Debug, PartialEq)]
pub enum Unbrauchbar {
    Abgelehnt,
    Abgeschnitten,
    Unklar,
    /// Der Fehler steckt in einer Antwort, die erst gut aussah
    Fehler(Grund),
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
    /// Die Anmeldung gilt nicht mehr
    Anmeldung,
    /// Das Konto darf sein Abo hier nicht nutzen
    Konto,
    /// Die Grenze des Abos ist erreicht
    Grenze,
    /// Bei der Anmeldung fehlte eine Freigabe
    Freigabe,
    /// Dieses Feld der Anfrage geht mit dem Abo nicht
    Feld(String),
}

/// Text mit diesem Feldnamen aus allen Inhalten einer Art
fn texte(inhalte: &Value, art: &str) -> String {
    inhalte.as_array().into_iter().flatten().filter(|x| x["type"] == art).filter_map(|x| x["text"].as_str()).collect()
}

/// Für Werte in einer Adresse oder einem Formular
pub fn url(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Sammelt einen Strom von Ereignissen ein und merkt, wann er zu Ende ist. Danach kommt nichts mehr, was zählt.
#[derive(Default)]
pub struct Strom {
    pub roh: Vec<u8>,
    /// Hier beginnt das erste Ereignis, das noch nicht vollständig ist
    ab: usize,
}

impl Strom {
    /// Nimmt das nächste Stück. Liefert `true`, sobald das letzte Ereignis vollständig da ist.
    pub fn dazu(&mut self, teil: &[u8]) -> bool {
        let mut i = self.roh.len().saturating_sub(3).max(self.ab);
        self.roh.extend_from_slice(teil);
        while i < self.roh.len() {
            let rest = &self.roh[i..];
            let ende = if rest.starts_with(b"\n\n") { 2 } else if rest.starts_with(b"\r\n\r\n") { 4 } else { i += 1; continue };
            i += ende;
            let block = String::from_utf8_lossy(&self.roh[self.ab..i]).into_owned();
            self.ab = i;
            if ereignisse(&block).iter().any(|e| ["response.completed", "response.failed", "response.incomplete", "error"].contains(&e["type"].as_str().unwrap_or(""))) {
                return true;
            }
        }
        false
    }
}

/// Die vollständigen Ereignisse eines Stroms. Was nicht mit einer Leerzeile endet, ist abgerissen und zählt nicht.
fn ereignisse(s: &str) -> Vec<Value> {
    let s = s.replace("\r\n", "\n");
    let mut bloecke: Vec<&str> = s.split("\n\n").collect();
    bloecke.pop();
    bloecke.iter().filter_map(|b| {
        let daten: Vec<&str> = b.lines().filter_map(|z| z.strip_prefix("data:")).map(|z| z.strip_prefix(' ').unwrap_or(z)).collect();
        serde_json::from_str(&daten.join("\n")).ok()
    }).collect()
}

/// Der Text aus einer Antwort in der Form von `/responses`. So antworten OpenAI, Grok und OpenRouter.
fn antworttext(v: &Value) -> Result<String, Unbrauchbar> {
    let teile = letzter(&v["output"], "message");
    if teile.as_array().into_iter().flatten().any(|t| t["type"] == "refusal") {
        return Err(Unbrauchbar::Abgelehnt);
    }
    match v["status"].as_str() {
        Some("completed") => Ok(texte(&teile, "output_text")),
        Some("incomplete") => Err(Unbrauchbar::Abgeschnitten),
        _ => Err(Unbrauchbar::Unklar),
    }
}

fn letzter(l: &Value, art: &str) -> Value {
    l.as_array().into_iter().flatten().rfind(|x| x["type"] == art).map(|x| x["content"].clone()).unwrap_or_default()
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
            Anbieter::OpenRouter => "openrouter",
            Anbieter::ChatGpt => "chatgpt",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Anbieter::OpenAi => "OpenAI",
            Anbieter::Claude => "Claude",
            Anbieter::Gemini => "Gemini",
            Anbieter::Grok => "Grok",
            Anbieter::OpenRouter => "OpenRouter",
            Anbieter::ChatGpt => "ChatGPT",
        }
    }

    /// Nutzt ein Abo statt eines Schlüssels
    pub fn abo(self) -> bool {
        self == Anbieter::ChatGpt
    }

    fn basis(self) -> &'static str {
        match self {
            Anbieter::OpenAi | Anbieter::ChatGpt => "https://api.openai.com/v1",
            Anbieter::Claude => "https://api.anthropic.com/v1",
            Anbieter::Gemini => "https://generativelanguage.googleapis.com/v1beta",
            Anbieter::Grok => "https://api.grok.com/v1",
            Anbieter::OpenRouter => "https://openrouter.ai/api/v1",
        }
    }

    /// Vorschlag, bis der Mensch selbst wählt. Zuordnen und Auslesen braucht kein großes Modell.
    /// Leer heißt: Es gibt keinen Vorschlag, die Liste des Kontos entscheidet.
    pub fn standard(self) -> &'static str {
        match self {
            Anbieter::OpenAi => "gpt-6-luna",
            Anbieter::Claude => "claude-haiku-5-5",
            Anbieter::Gemini => "gemini-3.5-flash-lite",
            Anbieter::Grok => "grok-4.7",
            Anbieter::OpenRouter | Anbieter::ChatGpt => "",
        }
    }

    /// Was die Oberfläche über den Anbieter sagt
    pub fn info(self) -> Value {
        let (firma, stark, daten) = match self {
            Anbieter::OpenAi => ("OpenAI", "gpt-6.2-sol", "OpenAI nutzt Daten aus diesem Weg laut eigener Angabe nur zum Training, wenn du dort ausdrücklich zustimmst. Zur Missbrauchsprüfung bewahrt OpenAI sie bis zu 30 Tage auf."),
            Anbieter::Claude => ("Anthropic", "claude-opus-5-6", "Anthropic nutzt Daten aus diesem Weg laut eigener Angabe nur zum Training, wenn du dort ausdrücklich zustimmst. Rechne mit bis zu 30 Tagen Aufbewahrung, bei Verstößen gegen die Richtlinien länger."),
            Anbieter::Gemini => ("Google", "gemini-4-neon", "Mit aktiver Abrechnung nutzt Google die Daten laut eigener Angabe nicht zur Verbesserung seiner Produkte. Für Missbrauchsprüfung und rechtliche Pflichten protokolliert Google sie begrenzt."),
            Anbieter::Grok => ("xAI", "grok-4.7", "xAI nutzt Daten aus diesem Weg laut eigener Angabe nur zum Training, wenn du ausdrücklich zustimmst. Zur Missbrauchsprüfung bewahrt xAI sie 30 Tage auf. Eine Verarbeitung in der EU sagt xAI nicht zu."),
            Anbieter::OpenRouter => ("OpenRouter", "", "OpenRouter kostet Guthaben und gibt die Daten an den Anbieter des gewählten Modells weiter. Buchhaltungspro verlangt bei jeder Anfrage, dass nur Anbieter infrage kommen, die keine Daten sammeln."),
            Anbieter::ChatGpt => ("OpenAI", "", "Die Anfragen laufen über dein ChatGPT-Abo und zählen zu dessen Nutzung. Sieh in den Einstellungen deines ChatGPT-Kontos nach, ob OpenAI deine Daten zum Training nutzen darf."),
        };
        let hinweis = match self {
            Anbieter::Gemini => "Der Schlüssel braucht eine aktive Abrechnung bei Google.",
            Anbieter::Grok => "Lade vorher Guthaben auf dein Konto bei xAI.",
            Anbieter::OpenRouter => "OpenRouter ist kein Abo. Jede Anfrage kostet Guthaben, und die Daten gehen über OpenRouter an den Anbieter des gewählten Modells.",
            _ => "",
        };
        json!({ "id": self.id(), "name": self.name(), "firma": firma, "abo": self.abo(), "standard": self.standard(), "stark": stark, "daten": daten, "hinweis": hinweis, "adresse": self.basis().split('/').nth(2) })
    }

    fn kopf(self, z: &Zugang) -> Vec<(&'static str, String)> {
        let k = z.wert();
        match self {
            Anbieter::OpenAi | Anbieter::Grok | Anbieter::OpenRouter | Anbieter::ChatGpt => vec![("Authorization", format!("Bearer {k}"))],
            Anbieter::Claude => vec![("Authorization", format!("Bearer {k}")), ("anthropic-version", "2026-10-21".into())],
            Anbieter::Gemini => vec![("x-goog-api-key", k.into()), ("Api-Revision", "2026-05-20".into())],
        }
    }

    /// Anweisung und Daten gehen getrennt voneinander hinaus.
    pub fn anfrage(self, z: &Zugang, modell: &str, a: &Auftrag) -> Anfrage {
        let form = || json!({ "format": { "type": "json_schema", "name": "antwort", "strict": true, "schema": a.schema } });
        let (weg, inhalt) = match self {
            Anbieter::OpenAi | Anbieter::Grok | Anbieter::OpenRouter => {
                let mut v = json!({ "model": modell, "store": false,
                    "input": [{ "role": "user", "content": [{ "type": "input_text", "text": a.anweisung }, { "type": "input_text", "text": a.daten }] }], "text": form() });
                if self == Anbieter::OpenRouter {
                    v["provider"] = json!({ "data_collection": "deny", "require_parameters": true });
                }
                ("responses", v)
            }
            // Das Abo sperrt viele Felder. Hier steht nur, was es kennt, dazu `text`. Lehnt es das ab, geht es ohne, siehe `App::fragen`.
            Anbieter::ChatGpt => {
                let mut v = json!({ "model": modell, "store": false, "stream": true, "instructions": a.anweisung,
                    "input": [{ "role": "user", "content": [{ "type": "input_text", "text": a.daten }] }] });
                if a.formfeld {
                    v["text"] = form();
                } else {
                    v["instructions"] = json!(format!("{}\n\nAntworte nur mit einem JSON-Objekt nach diesem Schema, ohne Text davor oder danach:\n{}", a.anweisung, a.schema));
                }
                ("responses", v)
            }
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
        Anfrage { url: format!("{}/{weg}", self.basis()), kopf, inhalt: Some(inhalt.to_string()), strom: self == Anbieter::ChatGpt }
    }

    /// Holt den Antworttext aus der Hülle des Anbieters. Nur eine vollständige Antwort zählt.
    pub fn antwort(self, inhalt: &str) -> Result<String, Unbrauchbar> {
        let text = if self == Anbieter::ChatGpt { self.aus_strom(inhalt)? } else { self.aus_json(&serde_json::from_str(inhalt).map_err(|_| Unbrauchbar::Unklar)?)? };
        if text.trim().is_empty() { Err(Unbrauchbar::Unklar) } else { Ok(text) }
    }

    fn aus_json(self, v: &Value) -> Result<String, Unbrauchbar> {
        match self {
            // OpenRouter meldet Fehler auch in einer Antwort mit Status 200
            Anbieter::OpenRouter if v["error"].is_object() => Err(Unbrauchbar::Fehler(self.grund(v["error"]["code"].as_u64().map_or(500, |c| c as u16), &v.to_string()))),
            Anbieter::OpenAi | Anbieter::Grok | Anbieter::OpenRouter | Anbieter::ChatGpt => antworttext(v),
            Anbieter::Claude => match v["stop_reason"].as_str() {
                Some("end_turn") => Ok(v["content"].as_array().into_iter().flatten().rfind(|x| x["type"] == "text").and_then(|x| x["text"].as_str()).unwrap_or("").to_string()),
                Some("refusal") => Err(Unbrauchbar::Abgelehnt),
                Some("max_tokens") => Err(Unbrauchbar::Abgeschnitten),
                _ => Err(Unbrauchbar::Unklar),
            },
            Anbieter::Gemini if v["status"] == "completed" => Ok(texte(&letzter(&v["steps"], "model_output"), "text")),
            Anbieter::Gemini => Err(Unbrauchbar::Unklar),
        }
    }

    /// Fertig ist der Strom erst mit `response.completed`. Alles, was vorher kam, zählt ohne dieses Ereignis nicht.
    fn aus_strom(self, inhalt: &str) -> Result<String, Unbrauchbar> {
        let mut teile = vec![];
        for e in ereignisse(inhalt) {
            match e["type"].as_str() {
                Some("response.output_item.done") => teile.push(e["item"].clone()),
                Some("response.completed") => {
                    let r = &e["response"];
                    // Fehlen die Teile am Ende, gelten die, die einzeln als fertig gemeldet wurden
                    let ganz = r["output"].as_array().is_some_and(|o| o.iter().any(|x| x["type"] == "message"));
                    return antworttext(&json!({ "status": r["status"].as_str().unwrap_or("completed"), "output": if ganz { r["output"].clone() } else { json!(teile) } }));
                }
                Some("response.incomplete") => return Err(Unbrauchbar::Abgeschnitten),
                Some("response.failed" | "error") => return Err(Unbrauchbar::Fehler(self.grund(500, &e.to_string()))),
                _ => {}
            }
        }
        Err(Unbrauchbar::Abgeschnitten)
    }

    /// Eine Seite der Modell-Liste. `weiter` ist die Marke aus der Seite davor, am Anfang leer.
    pub fn modelle(self, z: &Zugang, weiter: &str) -> Anfrage {
        let ab = |feld: &str| if weiter.is_empty() { String::new() } else { format!("{feld}={}", url(weiter)) };
        let frage = match self {
            Anbieter::OpenAi => ab("after"),
            Anbieter::Claude => ab("after_id"),
            Anbieter::Gemini => ab("pageToken"),
            Anbieter::OpenRouter => "supported_parameters=structured_outputs".into(),
            Anbieter::Grok | Anbieter::ChatGpt => String::new(),
        };
        Anfrage { url: format!("{}/models{}{frage}", self.basis(), if frage.is_empty() { "" } else { "?" }), kopf: self.kopf(z), inhalt: None, strom: false }
    }

    /// Modelle einer Seite als Kennung und Name, dazu die Marke der nächsten Seite
    pub fn modell_liste(self, inhalt: &str) -> Option<(Vec<(String, String)>, String)> {
        let v: Value = serde_json::from_str(inhalt).ok()?;
        let s = |x: &Value| x.as_str().unwrap_or("").to_string();
        let (feld, id, name) = match self {
            Anbieter::Gemini => ("models", "name", "displayName"),
            Anbieter::ChatGpt => ("models", "slug", "display_name"),
            Anbieter::OpenRouter => ("data", "id", "name"),
            _ => ("data", "id", "display_name"),
        };
        let liste: Vec<(String, String)> = v[feld].as_array()?.iter()
            // Ohne geordnete Antwort nützt ein Modell hier nichts. Claude nennt das je Modell.
            .filter(|m| m["capabilities"]["structured_outputs"] != false && m["capabilities"]["structured_outputs"]["supported"] != false)
            // Das Konto nennt auch Modelle, die nicht zur Auswahl gedacht sind
            .filter(|m| self != Anbieter::ChatGpt || m["visibility"] == "list")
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
        // Im Strom steht der Fehler im Ereignis selbst oder in der Antwort darin
        let fehler = [&v["error"], &v["response"]["error"], &v].into_iter().find(|f| f["code"].is_string()).unwrap_or(&v["error"]);
        let code = [&fehler["code"], &v["error"]["details"]["error_code"]].iter().find_map(|x| x.as_str()).unwrap_or("");
        if self == Anbieter::ChatGpt {
            match code {
                "subscription_sharing_user_not_eligible" => return Grund::Konto,
                "subscription_sharing_usage_limit_exceeded" => return Grund::Grenze,
                "subscription_sharing_usage_unavailable" | "subscription_sharing_user_unavailable" => return Grund::Stoerung,
                "subscription_sharing_unsupported_capability" => return Grund::Feld(fehler["param"].as_str().unwrap_or("").into()),
                "subscription_sharing_invalid_user" => return Grund::Anmeldung,
                "chatpass_v2_scope_not_authorized" | "chatpass_v2_invalid_authorization_context" => return Grund::Freigabe,
                _ if status == 401 => return Grund::Anmeldung,
                _ => {}
            }
        }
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
