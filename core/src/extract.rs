//! Felder aus erkannten Textzeilen lesen. Jedes Feld merkt sich Fundstelle, Sicherheit und Begründung.
use crate::{db::{self, norm, Res}, herkunft::{self, kern}, land::{uid, Land}, money::{self, Cents, Satz}};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::LazyLock};

/// Eine Textzeile mit Lage auf der Seite (0..1, Ursprung oben links).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextLine {
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub text: String,
}

pub struct PageImage {
    pub mime: String,
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
}

#[derive(Default)]
pub struct Analysis {
    pub pages: Vec<PageImage>,
    pub page_count: usize,
    pub lines: Vec<TextLine>,
    pub method: String,
    /// Warum Seiten nicht gelesen wurden, auf Deutsch. Leer heißt: alles gelesen. Die Seitenbilder sind trotzdem da.
    pub unread: String,
    /// Inhalt der QR-Codes auf dem Beleg, nur für Firmen, deren Land die QR-Rechnung kennt
    pub codes: Vec<String>,
}

/// Texterkennung ist austauschbar: Bordmittel von Mac oder Windows, andere Systeme später.
pub trait Recognizer: Send + Sync {
    fn analyze(&self, bytes: &[u8], mime: &str) -> Res<Analysis>;
    /// Text aller QR-Codes. Findet sich keiner oder scheitert das Lesen, bleibt die Liste leer und der Beleg kommt trotzdem an.
    fn codes(&self, _bytes: &[u8], _mime: &str) -> Vec<String> {
        vec![]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Bbox {
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Field {
    pub value: String,
    pub confidence: u8,
    pub hint: String,
    #[serde(rename = "box")]
    pub bbox: Option<Bbox>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaxPart {
    pub rate: Satz,
    pub gross: Cents,
    pub tax: Cents,
}

#[derive(Debug, Clone)]
pub struct KnownContact {
    pub id: i64,
    pub name: String,
    pub vat_id: String,
    pub iban: String,
}

#[derive(Debug, Default)]
pub struct Context {
    /// Buchungsland der Firma, die den Beleg bekommt
    pub land: Land,
    pub own_name: String,
    pub own_vat: String,
    pub own_ibans: Vec<String>,
    pub contacts: Vec<KnownContact>,
    /// normalisierter Name auf dem Beleg -> Kontakt
    pub aliases: BTreeMap<String, i64>,
}

#[derive(Debug, Default)]
pub struct Extracted {
    pub fields: BTreeMap<String, Field>,
    pub taxes: Vec<TaxPart>,
    pub contact_id: Option<i64>,
    pub raw_partner: String,
    pub outgoing: bool,
    /// "eu", "drittland" oder leer
    pub reverse_charge: String,
    pub exempt: bool,
    pub paid_cash: bool,
    pub text: String,
    /// Land, dessen Steuer der Beleg ausweist, sonst das Land des Lieferanten. „?“ heißt unklar, leer heißt ohne Angabe.
    pub herkunft: String,
    /// Fremde Währung und der Betrag darin. Der Betrag in der eigenen Währung bleibt dann leer.
    pub waehrung: String,
    pub original: Cents,
}

impl Extracted {
    pub fn get(&self, k: &str) -> &str {
        self.fields.get(k).map(|f| f.value.as_str()).unwrap_or("")
    }
    pub fn gross(&self) -> Cents {
        self.get("gross").parse().unwrap_or(0)
    }
}

macro_rules! re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).unwrap());
    };
}
re!(AMOUNT, r"(?:CHF|Fr\.)\s?\d{1,3}(?:[ \u{a0}\u{202f}]\d{3})+\.\d{2}|(?:CHF|Fr\.)\s?\d{1,3}(?:['’´`]\d{3})*\.(?:–|—|--|-)|-?\d{1,3}(?:['’´`]\d{3})+\.\d{2}|-?\d{1,3}(?:[. ]\d{3})+,\d{2}|-?\d+,\d{2}|-?\d{1,3}(?:,\d{3})+\.\d{2}|-?\d+\.\d{2}");
re!(DATE_DE, r"\b(\d{1,2})\.\s?(\d{1,2})\.\s?(\d{4}|\d{2})\b");
re!(DATE_ISO, r"\b(20\d{2})-(\d{2})-(\d{2})\b");
re!(DATE_WORD, r"(?i)\b(\d{1,2})\.?\s+(jan|feb|mär|maer|mar|apr|mai|may|jun|jul|aug|sep|okt|oct|nov|dez|dec)[a-zä]*\.?\s+(20\d{2})\b");
re!(NUMBER, r"(?i)(rechnungs?[-\s]?(?:nummer|nr\.?|no\.?)|rechnung\s+nr\.?|re[-\s]?nr\.?|invoice\s+(?:no\.?|number|#)|beleg[-\s]?(?:nr\.?|nummer)|bon[-\s]?(?:nr\.?|nummer)|ticket[-\s]?(?:nr\.?|nummer))\s*[:#]?\s*([A-Z0-9][A-Z0-9\-/._]*)?");
re!(NUMBER_LOOSE, r"(?i)\b(rechnung|invoice)\s+([A-Z]{0,4}[-/]?\d[A-Z0-9\-/._]{2,})");
re!(VALUE_ONLY, r"(?i)^\s*([A-Z0-9][A-Z0-9\-/._]*\d[A-Z0-9\-/._]*)");
re!(IBAN, r"\b([A-Z]{2}\d{2}(?:\s?[A-Z0-9]{4}){3,7}(?:\s?[A-Z0-9]{1,4})?)\b");
re!(VATID, r"\b(DE\s?\d{3}\s?\d{3}\s?\d{3}|ATU\s?\d{4}\s?\d{4}|CHE[-\s]?\d{3}[.\s]?\d{3}[.\s]?\d{3}|IE\s?\d{7}[A-Z]{1,2}|FR\s?[A-Z0-9]{2}\s?\d{9}|NL\d{9}B\d{2}|LU\d{8}|EU\d{9}|ESB?\d{8,9}[A-Z]?|IT\d{11}|PL\d{10})\b");
re!(COMPANY, r"(?i)\b(gmbh|ag|e\.\s?k\.|ug|kg|ohg|gbr|ltd\.?|limited|inc\.?|s\.?a\.?r\.?l\.?|b\.?v\.?|se|eg|partg|mbb|llc|s\.?a\.?)(?:\s|$|,|\)|·)");
// Diese Zusätze stehen in Deutschland auch als Stockwerk oder Ortsteil auf Belegen und zählen deshalb nur in den Nachbarländern
re!(COMPANY_ATCH, r"(?i)\b(og|e\.\s?u\.|gesmbh|ges\.\s?m\.\s?b\.\s?h\.?|sàrl|sagl)(?:\s|$|,|\)|·)");
re!(PROZENT, r"\b(\d{1,2}(?:[,.]\d{1,2})?)\s?%");
re!(KOMMA_WEG, r"(?:^|\s)(\d{1,4})[,.]? (\d{2})(?:\s|$)");
re!(DAYS, r"(?i)(?:innerhalb(?:\s+von)?|innert|zahlungsziel:?|zahlbar\s+(?:in|binnen|innert))\s+(\d{1,2})\s+tag");

/// Steuersätze in einer Zeile. Was mehr als eine Nachkommastelle hat, ist kein Steuersatz.
fn saetze_in(s: &str) -> Vec<Satz> {
    PROZENT.captures_iter(s).filter_map(|c| Satz::lesen(&c[1])).collect()
}

pub fn dates_in(s: &str) -> Vec<(String, usize, usize)> {
    let mut out = vec![];
    let mk = |y: i64, m: u32, d: u32| {
        let y = if y < 100 { 2000 + y } else { y };
        let s = format!("{y:04}-{m:02}-{d:02}");
        db::valid_date(&s).then_some(s)
    };
    for c in DATE_DE.captures_iter(s) {
        if let Some(d) = mk(c[3].parse().unwrap_or(0), c[2].parse().unwrap_or(0), c[1].parse().unwrap_or(0)) {
            let m = c.get(0).unwrap();
            out.push((d, m.start(), m.end()));
        }
    }
    for c in DATE_ISO.captures_iter(s) {
        if let Some(d) = mk(c[1].parse().unwrap_or(0), c[2].parse().unwrap_or(0), c[3].parse().unwrap_or(0)) {
            let m = c.get(0).unwrap();
            out.push((d, m.start(), m.end()));
        }
    }
    for c in DATE_WORD.captures_iter(s) {
        let key = c[2].to_lowercase();
        let m = ["jan", "feb", "mär", "apr", "mai", "jun", "jul", "aug", "sep", "okt", "nov", "dez"].iter().position(|x| *x == key).or(match key.as_str() {
            "maer" | "mar" => Some(2),
            "may" => Some(4),
            "oct" => Some(9),
            "dec" => Some(11),
            _ => None,
        });
        if let Some(d) = m.and_then(|m| mk(c[3].parse().unwrap_or(0), m as u32 + 1, c[1].parse().unwrap_or(0))) {
            let m = c.get(0).unwrap();
            out.push((d, m.start(), m.end()));
        }
    }
    out.sort_by_key(|d| d.1);
    out
}

pub fn amounts_in(s: &str) -> Vec<(Cents, usize, usize)> {
    AMOUNT
        .find_iter(s)
        .filter(|m| {
            let before = s[..m.start()].chars().next_back();
            let after = s[m.end()..].chars().next();
            let after2 = s[m.end()..].chars().nth(1);
            !before.is_some_and(|c| c.is_ascii_digit() || c == '.' || c == ',')
                && !after.is_some_and(|c| c.is_ascii_digit() || c == '%' || (matches!(c, '.' | ',') && after2.is_some_and(|d| d.is_ascii_digit())))
                && !s[m.end()..].trim_start().starts_with('%')
        })
        .filter_map(|m| money::parse(m.as_str()).map(|v| (v, m.start(), m.end())))
        .collect()
}

pub fn iban_ok(s: &str) -> bool {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let length = [("DE", 22), ("AT", 20), ("CH", 21), ("LI", 21)].iter().find(|l| s.starts_with(l.0)).map(|l| l.1);
    if s.len() < 15 || s.len() > 34 || !s.chars().all(|c| c.is_ascii_alphanumeric()) || length.is_some_and(|n| s.len() != n) {
        return false;
    }
    let mut r = 0u32;
    for ch in s[4..].chars().chain(s[..4].chars()) {
        let v = ch.to_digit(36).unwrap();
        r = if v > 9 { (r * 100 + v) % 97 } else { (r * 10 + v) % 97 };
    }
    r == 1
}

struct Row<'a> {
    page: usize,
    text: String,
    segs: Vec<(usize, usize, &'a TextLine)>,
}

impl Row<'_> {
    fn bbox(&self, start: usize, end: usize) -> Option<Bbox> {
        let mut out: Option<(f64, f64, f64, f64)> = None;
        for (s, e, l) in &self.segs {
            let (a, b) = (start.max(*s), end.min(*e));
            if a >= b {
                continue;
            }
            // Position im Text näherungsweise auf die Zeilenbreite umrechnen.
            let len = self.text[*s..*e].chars().count().max(1) as f64;
            let ca = self.text[*s..a].chars().count() as f64;
            let cb = self.text[*s..b].chars().count() as f64;
            let r = (l.x + l.w * ca / len, l.y, l.x + l.w * cb / len, l.y + l.h);
            out = Some(match out {
                None => r,
                Some(o) => (o.0.min(r.0), o.1.min(r.1), o.2.max(r.2), o.3.max(r.3)),
            });
        }
        out.map(|o| Bbox { page: self.page, x: o.0, y: o.1, w: o.2 - o.0, h: o.3 - o.1 })
    }
}

/// Zeilen auf gleicher Höhe zusammenfassen, damit Beschriftung und Wert zusammenfinden.
fn to_rows(lines: &[TextLine]) -> Vec<Row<'_>> {
    let mut sorted: Vec<&TextLine> = lines.iter().filter(|l| !l.text.trim().is_empty()).collect();
    sorted.sort_by(|a, b| (a.page, a.y + a.h / 2.0).partial_cmp(&(b.page, b.y + b.h / 2.0)).unwrap());
    let mut groups: Vec<Vec<&TextLine>> = vec![];
    for l in sorted {
        let mid = l.y + l.h / 2.0;
        match groups.last_mut() {
            Some(g) if g[0].page == l.page && {
                let last = g.last().unwrap();
                (last.y + last.h / 2.0 - mid).abs() < 0.45 * last.h.min(l.h)
            } => g.push(l),
            _ => groups.push(vec![l]),
        }
    }
    groups
        .into_iter()
        .map(|mut g| {
            g.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
            let mut text = String::new();
            let mut segs = vec![];
            for l in &g {
                if !text.is_empty() {
                    text.push_str("  ");
                }
                let s = text.len();
                text.push_str(l.text.trim());
                segs.push((s, text.len(), *l));
            }
            Row { page: g[0].page, text, segs }
        })
        .collect()
}

/// „8, 94“ und „2 41“: Auf Fotos geht das Komma manchmal verloren. Diese Beträge zählen nur in Steuerzeilen und nur, wenn der Satz auf den Cent passt.
fn ohne_komma(row: &str) -> Vec<Cents> {
    KOMMA_WEG.captures_iter(row).filter_map(|c| Some(c[1].parse::<Cents>().ok()? * 100 + c[2].parse::<Cents>().ok()?)).collect()
}

/// Auf Fotos ist der Prozentsatz oft unleserlich. Passen die Beträge der Steuerzeile auf den Cent zu genau einem Satz, steht er trotzdem fest.
fn rate_from_amounts(land: Land, tag: &str, row: &str, vals: &[Cents], total: Cents) -> Option<Satz> {
    // „USt“ nur als eigenes Wort, „USt-IdNr.“ ist keine Steuerzeile
    let ust = row.split_whitespace().any(|w| w.trim_matches(['.', ':', ',']) == "ust");
    if row.contains('%') || !ust && !["mwst", "mehrwertsteuer", "umsatzsteuer"].iter().any(|w| row.contains(w)) {
        return None;
    }
    let fits = |rate: Satz| {
        vals.iter().any(|&t| t >= 50 && (money::tax_from_gross(total, rate) == t || vals.iter().any(|&o| o > t && (money::tax_from_net(o, rate) == t || money::tax_from_gross(o, rate) == t))))
    };
    let mut hits = land.regeln().saetze.iter().map(|z| Satz::zehntel(*z)).filter(|r| land.kennt_satz(*r, tag) && fits(*r));
    match (hits.next(), hits.next()) {
        (Some(r), None) => Some(r),
        _ => None,
    }
}

/// Ein Satz, den das eigene Land nicht kennt, zählt nur, wenn Netto oder Brutto und Steuer in der Zeile oder zum Gesamtbetrag genau passen.
fn fremder_teil(rate: Satz, vals: &[Cents], total: Cents) -> Option<TaxPart> {
    for &t in vals.iter().filter(|t| **t >= 10) {
        for &o in vals.iter().filter(|o| **o > t) {
            if (money::tax_from_net(o, rate) - t).abs() <= 1 {
                return Some(TaxPart { rate, gross: o + t, tax: t });
            }
            if (money::tax_from_gross(o, rate) - t).abs() <= 1 {
                return Some(TaxPart { rate, gross: o, tax: t });
            }
        }
        if (money::tax_from_gross(total, rate) - t).abs() <= 1 {
            return Some(TaxPart { rate, gross: total, tax: t });
        }
    }
    None
}

pub fn extract(lines: &[TextLine], ctx: &Context) -> Extracted {
    let rows = to_rows(lines);
    let mut out = Extracted { text: rows.iter().map(|r| r.text.clone()).collect::<Vec<_>>().join("\n"), ..Default::default() };
    let low = out.text.to_lowercase();
    let (land, regeln) = (ctx.land, ctx.land.regeln());
    let nachbar = !land.kann("datev");
    let set =|out: &mut Extracted, k: &str, value: String, confidence: u8, hint: &str, bbox: Option<Bbox>| {
        out.fields.insert(k.into(), Field { value, confidence, hint: hint.into(), bbox });
    };

    // Kennungen
    let mut own_iban = false;
    for r in &rows {
        for m in IBAN.find_iter(&r.text) {
            let v: String = m.as_str().chars().filter(|c| !c.is_whitespace()).collect();
            if !iban_ok(&v) {
                continue;
            }
            if ctx.own_ibans.contains(&v) {
                own_iban = true;
            } else if !out.fields.contains_key("iban") {
                set(&mut out, "iban", v, 97, "IBAN mit gültiger Prüfziffer", r.bbox(m.start(), m.end()));
            }
        }
        for m in VATID.find_iter(&r.text) {
            let v: String = m.as_str().chars().filter(|c| !c.is_whitespace()).collect();
            if !out.fields.contains_key("vat_id") && kern(&v) != kern(&ctx.own_vat) {
                let (v, conf, hint) = match uid::ordnen(&v) {
                    Ok(v) => (v, 92, format!("{} auf dem Beleg", regeln.worte.uid)),
                    Err(_) => (v, 40, "Die Prüfziffer dieser Nummer passt nicht, bitte prüfen".into()),
                };
                set(&mut out, "vat_id", v, conf, &hint, r.bbox(m.start(), m.end()));
            }
        }
    }

    // Die eigene IBAN steht auf eigenen Rechnungen, aber auch auf fremden mit Lastschrift
    let debit = ["lastschrift", "abgebucht", "abbuch", "einzug", "eingezogen", "mandat"].iter().any(|w| low.contains(w));
    out.outgoing = own_iban && !debit && !out.fields.contains_key("iban");

    // Lieferant oder Kunde
    let own = norm(&ctx.own_name);
    let is_own = |s: &str| { let n = norm(s); !own.is_empty() && n.len() > 3 && (n.contains(&own) || own.contains(&n)) };
    let find_name = |name: &str| {
        let n = norm(name);
        rows.iter().find_map(|r| {
            let lower = r.text.to_lowercase();
            if let Some(p) = lower.find(&name.to_lowercase()) {
                if r.text.is_char_boundary(p) && r.text.is_char_boundary((p + name.len()).min(r.text.len())) {
                    return r.bbox(p, (p + name.len()).min(r.text.len()));
                }
            }
            (n.len() > 5 && norm(&r.text).contains(&n)).then(|| r.bbox(0, r.text.len())).flatten()
        })
    };
    let mut partner: Option<(String, u8, String, Option<Bbox>, Option<i64>)> = None;
    for c in &ctx.contacts {
        if !c.vat_id.is_empty() && kern(&c.vat_id) == kern(out.get("vat_id")) {
            partner = Some((c.name.clone(), 99, format!("Über die {} wiedererkannt", regeln.worte.uid), find_name(&c.name).or(out.fields["vat_id"].bbox.clone()), Some(c.id)));
        } else if partner.is_none() && !c.iban.is_empty() && c.iban.replace(' ', "") == out.get("iban") {
            partner = Some((c.name.clone(), 98, "Über die IBAN wiedererkannt".into(), find_name(&c.name).or(out.fields["iban"].bbox.clone()), Some(c.id)));
        }
    }
    if partner.is_none() {
        let hit = ctx.contacts.iter().filter(|c| norm(&c.name).len() > 4 && !is_own(&c.name)).find_map(|c| find_name(&c.name).map(|b| (c, b)));
        if let Some((c, b)) = hit {
            partner = Some((c.name.clone(), 95, "Bekannter Kontakt, Name steht auf dem Beleg".into(), Some(b), Some(c.id)));
        }
    }
    // Name aus dem Briefkopf, auch um spätere Namenskorrekturen zu lernen
    let mut raw: Option<(String, u8, String, Option<Bbox>)> = None;
    for r in rows.iter().filter(|r| r.page == 0) {
        for (s, e, _) in &r.segs {
            let seg = &r.text[*s..*e];
            let piece = seg.split(['·', '•', '|']).next().unwrap_or(seg).split(", ").next().unwrap_or(seg).trim();
            if piece.chars().filter(|c| c.is_alphabetic()).count() < 4 || is_own(piece) || piece.len() > 60 {
                continue;
            }
            if COMPANY.is_match(&format!("{piece} ")) || nachbar && COMPANY_ATCH.is_match(&format!("{piece} ")) {
                raw = Some((piece.into(), 86, "Firmenname mit Rechtsform im Briefkopf".into(), r.bbox(*s, *s + piece.len())));
                break;
            }
        }
        if raw.is_some() {
            break;
        }
    }
    if raw.is_none() {
        // Sonst die größte Schrift im oberen Drittel
        let best = rows.iter().filter(|r| r.page == 0).flat_map(|r| r.segs.iter().map(move |s| (r, s)))
            .filter(|(r, (s, e, l))| {
                let t = &r.text[*s..*e];
                l.y < 0.35 && t.chars().filter(|c| c.is_alphabetic()).count() >= 4 && !is_own(t)
                    && !["rechnung", "invoice", "quittung", "kassenbon", "beleg", "datum"].iter().any(|w| t.to_lowercase().starts_with(w))
            })
            .fold(None::<(&Row, &(usize, usize, &TextLine))>, |b, x| match b {
                Some(o) if o.1 .2.h * 1.15 >= x.1 .2.h => Some(o),
                _ => Some(x),
            });
        if let Some((r, (s, e, _))) = best {
            raw = Some((r.text[*s..*e].trim().into(), 58, "Auffälligste Zeile im Kopf des Belegs, bitte prüfen".into(), r.bbox(*s, *e)));
        }
    }
    if let Some((n, ..)) = &raw {
        out.raw_partner = n.clone();
        if partner.is_none() {
            if let Some(c) = ctx.aliases.get(&norm(n)).and_then(|id| ctx.contacts.iter().find(|c| c.id == *id)) {
                partner = Some((c.name.clone(), 96, "Du hast diesen Namen früher schon zugeordnet".into(), raw.as_ref().unwrap().3.clone(), Some(c.id)));
            }
        }
    }
    let partner = partner.or(raw.map(|(n, c, h, b)| (n, c, h, b, None)));
    if let Some((name, conf, hint, bbox, id)) = partner {
        out.contact_id = id;
        set(&mut out, "partner", name, conf, &hint, bbox);
    }

    // Rechnungsnummer
    let mut number: Option<(String, u8, String, Option<Bbox>)> = None;
    for (i, r) in rows.iter().enumerate() {
        for c in NUMBER.captures_iter(&r.text) {
            let label = c.get(1).unwrap().as_str();
            let conf = if label.to_lowercase().starts_with("re") || label.to_lowercase().starts_with("inv") { 95 } else { 82 };
            let found = match c.get(2) {
                Some(m) if m.as_str().chars().any(|c| c.is_ascii_digit()) && dates_in(m.as_str()).is_empty() => Some((m.as_str().trim_end_matches(['.', '-']).to_string(), r.bbox(m.start(), m.end()))),
                // Beschriftung steht über dem Wert
                None => rows.get(i + 1).and_then(|n| {
                    let label_x = r.bbox(c.get(1).unwrap().start(), c.get(1).unwrap().end())?.x;
                    n.segs.iter().find(|s| (s.2.x - label_x).abs() < 0.04).and_then(|(s, e, _)| {
                        let m = VALUE_ONLY.captures(&n.text[*s..*e])?.get(1)?;
                        dates_in(m.as_str()).is_empty().then(|| (m.as_str().to_string(), n.bbox(s + m.start(), s + m.end())))
                    })
                }),
                _ => None,
            };
            if let Some((v, b)) = found {
                if number.as_ref().is_none_or(|n| n.1 < conf) {
                    number = Some((v, conf, format!("Neben „{}“ gefunden", label.trim()), b));
                }
            }
        }
    }
    if number.is_none() {
        number = rows.iter().find_map(|r| NUMBER_LOOSE.captures(&r.text).and_then(|c| {
            let m = c.get(2)?;
            dates_in(m.as_str()).is_empty().then(|| (m.as_str().to_string(), 74, "Steht hinter dem Wort Rechnung".into(), r.bbox(m.start(), m.end())))
        }));
    }
    if let Some((v, c, h, b)) = number {
        set(&mut out, "number", v, c, &h, b);
    }

    // Datumsfelder
    let mut best: Option<(u8, String, String, Option<Bbox>)> = None;
    let mut due: Option<(String, Option<Bbox>)> = None;
    for r in &rows {
        let l = r.text.to_lowercase();
        for (d, s, e) in dates_in(&r.text) {
            let before = r.text[..s].to_lowercase();
            let b = r.bbox(s, e);
            if ["zahlbar", "fällig", "zahlungsziel", "zu zahlen bis", "due", "abgebucht", "einzug"].iter().any(|w| before.contains(w)) {
                due.get_or_insert((d, b));
                continue;
            }
            if ["leistung", "liefer", "reisedatum", "service"].iter().any(|w| before.contains(w)) && !before.contains("rechnungsdatum") {
                if !out.fields.contains_key("service_date") {
                    set(&mut out, "service_date", d, 90, "Leistungs- oder Lieferdatum auf dem Beleg", b);
                }
                continue;
            }
            let (conf, hint) = if before.contains("rechnungsdatum") || before.contains("invoice date") {
                (97, "Neben „Rechnungsdatum“ gefunden")
            } else if before.contains("datum") || before.contains("date") {
                (90, "Neben „Datum“ gefunden")
            } else if l.contains("uhr") || Regex::new(r"\d{1,2}:\d{2}").unwrap().is_match(&l) {
                (85, "Datum mit Uhrzeit auf dem Bon")
            } else {
                (64, "Erstes Datum auf dem Beleg, bitte prüfen")
            };
            if best.as_ref().is_none_or(|x| x.0 < conf) {
                best = Some((conf, d, hint.into(), b));
            }
        }
    }
    if let Some((c, d, h, b)) = best {
        set(&mut out, "doc_date", d, c, &h, b);
    }
    if let Some((d, b)) = due {
        set(&mut out, "due_date", d, 92, "Zahlungsziel auf dem Beleg", b);
    } else if let (Some(c), false) = (DAYS.captures(&out.text), out.get("doc_date").is_empty()) {
        let n: i64 = c[1].parse().unwrap_or(14);
        let d = db::add_days(out.get("doc_date"), n);
        set(&mut out, "due_date", d, 85, &format!("Rechnungsdatum plus {n} Tage Zahlungsziel"), None);
    }

    // Bruttobetrag
    const LABELS: &[(&str, u8)] = &[
        ("zu zahlen", 97), ("zahlbetrag", 97), ("rechnungsbetrag", 96), ("gesamtbetrag", 95), ("bruttobetrag", 95), ("endbetrag", 95),
        ("gesamtsumme", 94), ("summe brutto", 94), ("gesamt brutto", 94), ("amount due", 94), ("grand total", 93), ("summe eur", 92),
        ("total", 86), ("summe", 84), ("gesamt", 84), ("betrag", 70),
    ];
    let eigen = |r: Satz| herkunft::eigene_saetze(land).any(|x| x == r);
    let mut gross: Option<(Cents, u8, String, Option<Bbox>)> = None;
    let mut summe = String::new();
    // Steht derselbe Betrag in zwei Währungen da, zählt zuerst die eigene
    for andere in [false, true] {
        for r in &rows {
            let l = r.text.to_lowercase();
            if l.contains("netto") || l.contains("zwischensumme") || l.contains("subtotal") || l.contains("mwst-betrag") || l.contains("summe positionen") || l.contains("positionssumme") || l.contains("warenwert") || regeln.summen_netto.iter().any(|w| l.contains(w)) {
                continue;
            }
            let w = herkunft::waehrungen(&r.text);
            if (!w.is_empty() && !w.contains(regeln.waehrung)) != andere {
                continue;
            }
            let Some((label, conf)) = regeln.summen.iter().chain(LABELS).find(|(w, _)| l.contains(w)) else { continue };
            let is_tax_row = saetze_in(&l).into_iter().any(eigen) && !l.contains("inkl") && !l.contains("brutto");
            if let (Some((v, s, e)), false) = (amounts_in(&r.text).last().copied(), is_tax_row) {
                if gross.as_ref().is_none_or(|g| g.1 <= *conf) {
                    gross = Some((v, *conf, format!("Neben „{}“ gefunden", label), r.bbox(s, e)));
                    summe = r.text.clone();
                }
            }
        }
        if gross.is_some() {
            break;
        }
    }
    if gross.is_none() {
        gross = rows.iter().flat_map(|r| amounts_in(&r.text).into_iter().map(move |a| (r, a))).max_by_key(|(_, a)| a.0)
            .map(|(r, a)| (a.0, 55, "Höchster Betrag auf dem Beleg, bitte prüfen".into(), r.bbox(a.1, a.2)));
    }
    let g = gross.as_ref().map(|g| g.0).unwrap_or(0);
    out.waehrung = herkunft::fremde_waehrung(land, &summe, &out.text);
    if let Some((v, c, h, b)) = gross {
        if out.waehrung.is_empty() {
            set(&mut out, "gross", v.to_string(), c, &h, b);
        } else {
            // Ein fremder Betrag steht nie still als eigener im Beleg
            out.original = v;
            let fremd = if out.waehrung == "?" { "eine andere Währung".to_string() } else { out.waehrung.clone() };
            set(&mut out, "gross", String::new(), 30, &format!("Der Beleg lautet auf {fremd}. Trage den Betrag in {} ein", regeln.waehrung), b);
        }
    }

    // Steuer
    if ["reverse charge", "reverse-charge", "steuerschuldnerschaft des leistungsempfängers", "übergang der steuerschuld", "§ 13b", "§13b", "bezugsteuer"].iter().any(|w| low.contains(w)) {
        let v = herkunft::vat_land(out.get("vat_id"));
        // Das eigene Land steht schon in der Anschrift des Empfängers
        let eu = !v.is_empty() && v != land.id() && v != "CH" || [("IE", "ireland"), ("IE", "irland"), ("FR", "france"), ("NL", "niederlande"), ("AT", "österreich"), ("LU", "luxemb"), ("DE", "deutschland")].iter().any(|(l, w)| *l != land.id() && low.contains(w));
        out.reverse_charge = if eu { "eu".into() } else { "drittland".into() };
    }
    let all_amounts: Vec<Cents> = rows.iter().flat_map(|r| amounts_in(&r.text)).map(|a| a.0).collect();
    let mut tax_box = None;
    let mut tax_hint = String::new();
    let mut doubt = false;
    let tag = [out.get("service_date"), out.get("doc_date")].into_iter().find(|d| !d.is_empty()).unwrap_or("").to_string();
    if out.reverse_charge.is_empty() {
        for r in &rows {
            let l = r.text.to_lowercase();
            let am = amounts_in(&r.text);
            let mut vals: Vec<Cents> = am.iter().map(|a| a.0).collect();
            let printed = saetze_in(&l);
            let mut satz = printed.iter().copied().find(|r| eigen(*r)).or_else(|| rate_from_amounts(land, &tag, &l, &vals, g));
            if satz.is_none() {
                let mehr = [vals.clone(), ohne_komma(&l)].concat();
                satz = rate_from_amounts(land, &tag, &l, &mehr, g);
                if satz.is_some() {
                    vals = mehr;
                }
            }
            let Some(rate) = satz else {
                let known = ["mwst", "ust", "umsatzsteuer", "mehrwertsteuer", "vat", "tva"].iter().any(|w| l.contains(w));
                let part = printed.iter().find(|r| known && **r != Satz::NULL).and_then(|r| fremder_teil(*r, &vals, g));
                if let Some(p) = part.filter(|p| out.taxes.iter().all(|t| t.rate != p.rate)) {
                    let (s, e) = am.iter().find(|a| a.0 == p.tax).map(|a| (a.1, a.2)).unwrap_or((0, r.text.len()));
                    tax_box = tax_box.or(r.bbox(s, e));
                    out.taxes.push(p);
                }
                continue;
            };
            if !["mwst", "ust", "umsatzsteuer", "mehrwertsteuer", "steuer", "vat", "a ", "b ", "a=", "b="].iter().any(|w| l.contains(w)) || out.taxes.iter().any(|t| t.rate == rate) {
                continue;
            }
            // Andere Steuern sind keine Vorsteuer, auch wenn 19 % danebenstehen
            if ["versicherungsteuer", "versicherungssteuer", "vers.-steuer", "versst", "einkommensteuer", "lohnsteuer", "kfz-steuer", "kraftfahrzeugsteuer"].iter().any(|w| l.contains(w)) && !["mwst", "umsatzsteuer", "mehrwertsteuer"].iter().any(|w| l.contains(w)) {
                continue;
            }
            // Passendes Paar in der Zeile: Netto und Steuer oder Brutto und Steuer
            let mut part = None;
            for &t in &vals {
                for &o in &vals {
                    if t != o && (money::tax_from_net(o, rate) - t).abs() <= 1 {
                        part = Some(TaxPart { rate, gross: o + t, tax: t });
                    } else if part.is_none() && t != o && (money::tax_from_gross(o, rate) - t).abs() <= 1 {
                        part = Some(TaxPart { rate, gross: o, tax: t });
                    }
                }
            }
            if part.is_none() {
                if let Some(&t) = vals.last() {
                    let whole = (money::tax_from_gross(g, rate) - t).abs() <= 2;
                    let net = all_amounts.iter().copied().find(|&n| n > t && (money::tax_from_net(n, rate) - t).abs() <= 1);
                    let gross = if whole { g } else { net.map(|n| n + t).unwrap_or_else(|| t + money::div_round(t as i128 * 1000, rate.in_zehnteln() as i128)) };
                    if t != g || whole {
                        part = Some(TaxPart { rate, gross, tax: t });
                    }
                }
            }
            if part.is_none() && l.contains("inkl") {
                part = Some(TaxPart { rate, gross: g, tax: money::tax_from_gross(g, rate) });
            }
            if let Some(p) = part.filter(|p| p.tax != 0) {
                let (s, e) = am.iter().find(|a| a.0 == p.tax).map(|a| (a.1, a.2)).unwrap_or((0, r.text.len()));
                tax_box = tax_box.or(r.bbox(s, e));
                out.taxes.push(p);
            }
        }
        // Rest ohne Steuer, zum Beispiel Trinkgeld oder Pfand
        let covered: Cents = out.taxes.iter().map(|t| t.gross).sum();
        if out.taxes.len() == 1 && (covered - g).abs() <= 2 {
            out.taxes[0].gross = g;
        } else if !out.taxes.is_empty() && covered < g && g - covered > 2 {
            out.taxes.push(TaxPart { rate: Satz::NULL, gross: g - covered, tax: 0 });
        } else if out.taxes.len() > 1 && covered != g && (covered - g).abs() <= 2 {
            out.taxes[0].gross += g - covered;
        } else if covered > g + 2 && g > 0 {
            // Unplausibel: Satz und gedruckte Steuer behalten, damit der Widerspruch sichtbar bleibt
            let (rate, tax) = (out.taxes[0].rate, out.taxes.iter().map(|t| t.tax).sum());
            out.taxes = vec![TaxPart { rate, gross: g, tax }];
            doubt = true;
        }
        if !out.taxes.is_empty() {
            tax_hint = "Steuerausweis auf dem Beleg, rechnerisch geprüft".into();
        }
    }
    if out.taxes.is_empty() && g != 0 {
        out.exempt = ["kleinunternehmer", "§ 19", "§19", "steuerfrei", "versicherungsteuer", "versicherungssteuer", "umsatzsteuerfrei"].iter().any(|w| low.contains(w));
        tax_hint = if !out.reverse_charge.is_empty() {
            format!("Hinweis auf Steuerschuldnerschaft des Empfängers ({})", regeln.worte.empfaengersteuer.trim_end_matches(" UStG"))
        } else if out.exempt {
            "Beleg weist auf Steuerfreiheit hin".into()
        } else {
            "Kein Steuerausweis gefunden, bitte prüfen".into()
        };
        out.taxes.push(TaxPart { rate: Satz::NULL, gross: g, tax: 0 });
    }
    if !out.taxes.is_empty() {
        let mut rates: Vec<Satz> = out.taxes.iter().map(|t| t.rate).collect();
        rates.sort_by(|a, b| b.cmp(a));
        let conf = if out.taxes.iter().any(|t| t.rate > Satz::NULL) || out.exempt || !out.reverse_charge.is_empty() { 93 } else { 45 };
        let label = rates.iter().map(|r| r.text()).collect::<Vec<_>>().join("+");
        set(&mut out, "tax_rate", label, conf, &tax_hint, tax_box.clone());
        let tax: Cents = out.taxes.iter().map(|t| t.tax).sum();
        // Steuer in fremder Währung steht nur im Original, nicht im Feld für die eigene
        let tax = if out.waehrung.is_empty() { tax } else { 0 };
        set(&mut out, "tax_amount", tax.to_string(), conf, &tax_hint, tax_box);
    }
    if !out.outgoing {
        let rates: Vec<Satz> = out.taxes.iter().map(|t| t.rate).collect();
        let (nummer, iban) = (herkunft::vat_land(out.get("vat_id")), out.get("iban").to_string());
        out.herkunft = herkunft::bestimmen(land, &rates, &herkunft::Spuren { nummer: &nummer, iban: &iban, waehrung: &out.waehrung, text: &low });
    }

    if doubt {
        for k in ["gross", "tax_rate", "tax_amount"] {
            if let Some(f) = out.fields.get_mut(k) {
                f.confidence = f.confidence.min(60);
                f.hint = "Betrag und Steuer auf dem Beleg passen nicht zusammen, bitte prüfen".into();
            }
        }
    }

    // Gutschriften drucken ihre Beträge meist ohne Vorzeichen. Es zählt die Überschrift, kein Abzug in der Aufstellung.
    let credit = rows.iter().any(|r| {
        let l = r.text.trim().to_lowercase();
        ["gutschrift", "rechnungskorrektur", "korrekturrechnung", "stornorechnung", "credit note"].iter().any(|w| l.starts_with(w))
            && l.split_whitespace().count() <= 4
            && !l.contains("konto")
            && amounts_in(&r.text).is_empty()
            && r.bbox(0, r.text.len()).is_some_and(|b| b.page == 0 && b.y < 0.5)
    });
    if credit && g > 0 {
        for t in &mut out.taxes {
            (t.gross, t.tax) = (-t.gross, -t.tax);
        }
        out.original = -out.original;
        for k in ["gross", "tax_amount"] {
            if let Some(f) = out.fields.get_mut(k).filter(|f| !f.value.is_empty()) {
                f.value = (-f.value.parse::<Cents>().unwrap_or(0)).to_string();
                f.confidence = f.confidence.min(70);
                f.hint = "Der Beleg ist eine Gutschrift, deshalb steht der Betrag mit Minus. Bitte prüfen".into();
            }
        }
    }

    out.paid_cash = rows.iter().any(|r| {
        let l = r.text.to_lowercase();
        !amounts_in(&l).is_empty() && (l.starts_with("bar") || l.contains("gegeben bar") || l.contains("bar eur") || l.contains("bar chf") || l.contains("kassa bar") || l.contains("rückgeld"))
    }) && !["girocard", "kartenzahlung", "ec-karte", "visa", "mastercard", "bankomat", "twint"].iter().any(|w| low.contains(w));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(lines: &[(f64, f64, &str)]) -> Vec<TextLine> {
        lines.iter().map(|(x, y, t)| TextLine { page: 0, x: *x, y: *y, w: 0.01 * t.chars().count() as f64, h: 0.015, text: t.to_string() }).collect()
    }
    fn ctx() -> Context {
        Context { own_name: "Studio Beispiel".into(), own_vat: "DE999999999".into(), ..Default::default() }
    }

    #[test]
    fn rechnung_mit_beschriftung_links_und_wert_rechts() {
        let x = extract(&page(&[
            (0.1, 0.05, "Papierwerk Nord GmbH · Hafenweg 3 · 20000 Beispielstadt"),
            (0.1, 0.12, "Studio Beispiel"),
            (0.6, 0.20, "Rechnungsnummer"), (0.8, 0.20, "PN-2026-0815"),
            (0.6, 0.22, "Rechnungsdatum"), (0.8, 0.22, "03.11.2026"),
            (0.1, 0.60, "Nettobetrag"), (0.8, 0.60, "1.000,00 €"),
            (0.1, 0.62, "zzgl. 19 % MwSt."), (0.8, 0.62, "190,00 €"),
            (0.1, 0.64, "Rechnungsbetrag"), (0.8, 0.64, "1.190,00 €"),
            (0.1, 0.70, "Zahlbar innerhalb von 14 Tagen ohne Abzug."),
        ]), &ctx());
        assert_eq!(x.get("partner"), "Papierwerk Nord GmbH");
        assert_eq!(x.get("number"), "PN-2026-0815");
        assert_eq!(x.get("doc_date"), "2026-11-03");
        assert_eq!(x.get("due_date"), "2026-11-17");
        assert_eq!(x.gross(), 119000);
        assert_eq!(x.taxes, vec![TaxPart { rate: 19.into(), gross: 119000, tax: 19000 }]);
        let b = x.fields["number"].bbox.as_ref().unwrap();
        assert!((b.x - 0.8).abs() < 0.01);
    }

    #[test]
    fn bon_mit_zwei_steuersaetzen() {
        let x = extract(&page(&[
            (0.3, 0.05, "Kaufhalle Mitte"), (0.1, 0.5, "SUMME EUR"), (0.7, 0.5, "33,50"), (0.1, 0.52, "Gegeben Bar 40,00"), (0.1, 0.54, "Rückgeld 6,50"),
            (0.1, 0.6, "A 19,0% MwSt  Netto 10,00  Steuer 1,90"), (0.1, 0.62, "B 7,0% MwSt  Netto 20,19  Steuer 1,41"),
            (0.1, 0.7, "12.11.2026 14:22 Uhr Bon-Nr. 4711"),
        ]), &ctx());
        assert_eq!(x.gross(), 3350);
        assert_eq!(x.get("tax_rate"), "19+7");
        assert_eq!(x.taxes.iter().map(|t| t.gross).sum::<i64>(), 3350);
        assert!(x.paid_cash);
        assert_eq!(x.get("number"), "4711");
        assert_eq!(x.get("doc_date"), "2026-11-12");
    }

    #[test]
    fn unleserlicher_steuersatz_folgt_aus_den_betraegen() {
        // So liest Windows den Bon, wenn „19,0%“ auf dem Foto zu klein ist
        let bon = |a: &str, b: &str| extract(&page(&[(0.1, 0.5, "SUMME EUR 37,26"), (0.1, 0.6, a), (0.1, 0.62, b)]), &ctx());
        let x = bon("A 19,  MwSt  Netto 9,02  1,71", "B  MwSt  Netto 24,79  1,74");
        assert_eq!((x.get("tax_rate"), x.get("tax_amount")), ("19+7", "345"));
        assert_eq!(bon("MwSt  5,95", "").get("tax_rate"), "19");
        // Passt kein Satz genau, bleibt die Frage offen
        assert_eq!(bon("MwSt  Netto 9,02  1,50", "").get("tax_rate"), "0");
        assert_eq!(bon("Pfand 9,02  1,71", "").get("tax_rate"), "0");
    }

    #[test]
    fn unleserlicher_steuersatz_in_oesterreich() {
        // Dort steht „USt“ auf dem Bon, und Windows lässt den Prozentsatz weg
        let at = Context { land: Land::At, own_name: "Studio Beispiel".into(), ..Default::default() };
        let bon = |a: &str, b: &str| extract(&page(&[(0.1, 0.5, "SUMME EUR 37,26"), (0.1, 0.6, a), (0.1, 0.62, b)]), &at);
        let x = bon("A  USt  Netto 8,94  1,79", "B  USt  Netto 24,12  2,41");
        assert_eq!((x.get("tax_rate"), x.get("tax_amount")), ("20+10", "420"));
        // Genau so liest Windows den Beispielbon: Prozent und Komma fehlen
        let windows = [
            (0.202, 0.491, "SUMME EUR"), (0.702, 0.493, "37,26"), (0.201, 0.536, "Gegeben Bar"), (0.726, 0.538, "50,00"), (0.200, 0.563, "Rückgeld"), (0.726, 0.564, "12,74"),
            (0.198, 0.602, "A 20,"), (0.308, 0.602, "USt"), (0.374, 0.602, "Netto 8, 94"), (0.738, 0.602, "1,79"),
            (0.199, 0.629, "B 10,"), (0.307, 0.629, "USt"), (0.374, 0.629, "Netto 24,12"), (0.737, 0.629, "2 41"),
        ];
        let x = extract(&page(&windows), &at);
        assert_eq!((x.gross(), x.get("tax_rate"), x.get("tax_amount")), (3726, "20+10", "420"));
        assert_eq!(bon("A  USt  Netto 8, 94  1 50", "").get("tax_rate"), "0");
        // Die Nummer ist keine Steuerzeile, und ein unpassender Betrag bleibt offen
        assert_eq!(bon("USt-IdNr. 8,94  1,79", "").get("tax_rate"), "0");
        assert_eq!(bon("A  USt  Netto 8,94  1,50", "").get("tax_rate"), "0");
    }

    #[test]
    fn reverse_charge_und_iban_pruefung() {
        let x = extract(&page(&[
            (0.1, 0.05, "Nimbus Hosting Ltd."), (0.1, 0.07, "VAT IE1234567T"), (0.1, 0.1, "Invoice No. NH-778"), (0.1, 0.12, "Invoice date 1 Dec 2026"),
            (0.1, 0.5, "Total 29.00 EUR"), (0.1, 0.55, "Reverse charge: customer to account for VAT"),
        ]), &ctx());
        assert_eq!(x.reverse_charge, "eu");
        assert_eq!(x.gross(), 2900);
        assert_eq!(x.get("doc_date"), "2026-12-01");
        assert!(iban_ok("DE89 3704 0044 0532 0130 00"));
        assert!(!iban_ok("DE89 3704 0044 0532 0130 01"));
    }
}
