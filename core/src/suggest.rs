//! Buchungsvorschläge mit Begründung: gelernte Regel, Stichwort auf dem Beleg, sonst Auffangkonto.
use crate::{chart, db::{self, e, Company, Res}, extract::TaxPart, money::{self, Cents}, posting::Split, tax};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Suggestion {
    pub positions: Vec<Split>,
    pub confidence: u8,
    /// gelernt, stichwort, standard
    pub source: String,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Template {
    pub account: String,
    pub tax: String,
    /// Anteil in Promille innerhalb des Belegs
    pub share: i64,
}

pub struct Input<'a> {
    pub direction: &'a str,
    pub contact_id: Option<i64>,
    pub partner: &'a str,
    pub text: &'a str,
    pub gross: Cents,
    pub taxes: &'a [TaxPart],
    pub reverse_charge: &'a str,
}

/// Konto-Schlüssel und Wörter, die darauf hindeuten. Reihenfolge entscheidet bei Gleichstand.
const WORDS: &[(&str, &[&str])] = &[
    ("bewirtung", &["bewirtung", "gasthaus", "restaurant", "gaststätte", "ristorante", "café", "speisen", "trinkgeld", "tisch"]),
    ("reise_fahrt", &["fahrkarte", "bahnfahrt", "zugfahrt", "bahnticket", "flugticket", "taxi", "reisedatum", "hinfahrt", "rückfahrt", "nahverkehr"]),
    ("reise_hotel", &["hotel", "übernachtung", "pension", "zimmer"]),
    ("kfz_betrieb", &["tankstelle", "super e10", "super e5", "diesel", "kraftstoff", "liter", "ladestrom"]),
    ("kfz_reparatur", &["kfz-werkstatt", "inspektion", "reifenwechsel", "ölwechsel"]),
    ("miete", &["gewerbemiete", "büromiete", "miete", "mietvertrag", "kaltmiete", "nebenkostenvorauszahlung"]),
    ("strom", &["strom", "stromlieferung", "erdgas", "kwh", "abschlag energie", "wasserwerk"]),
    ("telefon", &["mobilfunk", "telefon", "festnetz", "rufnummer", "mobiltarif"]),
    ("internet", &["internetanschluss", "glasfaser", "hosting", "webhosting", "domain", "server", "cloud"]),
    ("lizenzen", &["lizenz", "software", "abonnement", "subscription", "nutzer/monat", "update-service"]),
    ("buchfuehrung", &["finanzbuchführung", "buchführung", "lohnbuchhaltung", "steuerberatung", "steuerberater"]),
    ("beratung", &["rechtsanwalt", "rechtsberatung", "beratungshonorar", "kanzlei", "notar"]),
    ("versicherung", &["versicherung", "haftpflicht", "versicherungsschein", "beitragsrechnung"]),
    ("beitraege", &["mitgliedsbeitrag", "industrie- und handelskammer", "verband", "innung"]),
    ("fortbildung", &["seminar", "workshop", "fortbildung", "kursgebühr", "schulung", "konferenz"]),
    ("buecher", &["buchhandlung", "fachbuch", "zeitschrift", "isbn", "paperback", "taschenbuch"]),
    ("porto", &["porto", "briefmarken", "postfiliale", "paketmarke"]),
    ("versand", &["fracht", "spedition", "paketversand"]),
    ("werbung", &["anzeige", "flyer", "werbung", "druckerei", "visitenkarten", "kampagne", "plakat"]),
    ("fremdleistung", &["honorar", "freie mitarbeit", "lektorat", "texterstellung", "übersetzung", "fotografie", "subunternehmer", "programmierung"]),
    ("reinigung", &["gebäudereinigung", "reinigung", "unterhaltsreinigung"]),
    ("buerobedarf", &["bürobedarf", "büromaterial", "papier", "toner", "ordner", "druckerpatrone", "schreibwaren", "stifte", "kugelschreiber"]),
    ("wareneingang", &["handelsware", "wareneinkauf", "großhandel"]),
];
const DEVICE_WORDS: &[&str] = &["notebook", "laptop", "monitor", "computer", "drucker", "tablet", "kamera", "smartphone", "schreibtisch", "bürostuhl"];

const BANK_WORDS: &[(&str, &str, &[&str])] = &[
    ("ustva", "Umsatzsteuerzahlung an das Finanzamt", &["umsatzsteuer", "ust-va", "ust-voranmeldung", "umsatzst"]),
    ("privatsteuern", "Einkommensteuer ist Privatsache", &["einkommensteuer", "eink.st"]),
    ("gewerbesteuer", "Gewerbesteuer an die Gemeinde", &["gewerbesteuer"]),
    ("bankgebuehren", "Gebühr der Bank", &["kontoführung", "kontofuehrung", "entgeltabschluss", "rechnungsabschluss", "kartenentgelt", "buchungsentgelt"]),
    ("privatentnahme", "Entnahme für private Zwecke", &["privatentnahme", "entnahme"]),
    ("privateinlage", "Einlage aus Privatvermögen", &["privateinlage", "einlage"]),
    ("sozial", "Beitrag zur Sozialversicherung", &["krankenkasse", "sozialversicherung", "minijob-zentrale"]),
    ("lohnsteuer", "Lohnsteuer an das Finanzamt", &["lohnsteuer"]),
    ("gehaelter", "Gehaltszahlung", &["gehalt", "lohnzahlung"]),
    ("miete", "Mietzahlung", &["miete"]),
    ("versicherung", "Versicherungsbeitrag", &["versicherung", "haftpflicht"]),
    ("darlehen", "Zahlung zu einem Darlehen", &["darlehen", "tilgung", "kreditrate"]),
    ("zinsertrag", "Zinsgutschrift", &["habenzinsen", "zinsgutschrift"]),
    ("zinsen", "Zinsen", &["sollzinsen", "überziehungszinsen"]),
    ("transit", "Übertrag zwischen eigenen Konten", &["umbuchung", "übertrag", "bargeldauszahlung"]),
];

struct AccountInfo {
    no: String,
    auto: String,
    key: String,
}

fn info(c: &Connection, company: i64, no: &str) -> Res<Option<AccountInfo>> {
    use rusqlite::OptionalExtension;
    c.query_row("SELECT no, auto, key FROM accounts WHERE company_id=? AND no=?", params![company, no],
        |r| Ok(AccountInfo { no: r.get(0)?, auto: r.get(1)?, key: r.get(2)? })).optional().map_err(e)
}

/// Automatikkonten bringen ihren Steuerschlüssel mit.
pub fn fix_tax(c: &Connection, company: i64, account: &str, code: &str) -> Res<String> {
    Ok(match info(c, company, account)? {
        Some(a) if !a.auto.is_empty() => a.auto,
        _ => code.to_string(),
    })
}

/// Prüft, ob Konto und Schlüssel zusammen eine Buchung ergeben, die auch der DATEV-Import so versteht.
pub fn check(c: &Connection, co: &Company, splits: &[Split]) -> Res<()> {
    for s in splits {
        let Some(t) = tax::get(&s.tax).filter(|t| t.kind == tax::Kind::Owed) else { continue };
        if db::text(c, "SELECT kind FROM accounts WHERE company_id=? AND no=?", params![co.id, s.account])? == "aktiv" {
            return Err("Bei Anlagen gehört die geschuldete Steuer ohne Abzug zu den Anschaffungskosten. Diesen Fall bucht die App nicht selbst, kläre ihn mit deiner Steuerberatung.".into());
        }
        let own = chart::by_auto(t.code).map(|a| co.acc(a.key)).unwrap_or_default();
        if t.bu.is_empty() && s.account != own {
            return Err(format!("Ware aus der EU ohne Vorsteuerabzug buchst du auf {own}. Nur dieses Konto bringt die Steuer auch in der DATEV-Datei richtig mit."));
        }
    }
    Ok(())
}

/// Ohne Vorsteuerabzug lehnt die App Schlüssel mit Abzug ab, wenn kein Beleg zur Prüfung vorliegt.
pub fn deny_deduction(c: &Connection, co: &Company, splits: &[Split]) -> Res<()> {
    if !co.no_deduction() {
        return Ok(());
    }
    for s in splits {
        let Some(t) = tax::get(&s.tax) else { continue };
        if t.kind == tax::Kind::Both {
            let better = chart::by_auto(tax::without_deduction(t.code)).map(|a| co.acc(a.key)).unwrap_or_default();
            return Err(format!("{} Die Steuer schuldest du trotzdem: Buche statt auf {} auf {better} {}.", co.status_text(), s.account, db::account_name(c, co.id, &better)?));
        }
        if t.kind == tax::Kind::Input || (t.kind == tax::Kind::Output && co.small_business) {
            return Err(if co.small_business {
                format!("Als Kleinunternehmer buchst du ohne Vorsteuer und Umsatzsteuer. Wähle „Keine Steuer“ und statt {} ein Konto ohne festen Steuersatz.", s.account)
            } else {
                format!("{} Wähle „Keine Steuer“ und statt {} ein Konto ohne festen Steuersatz.", co.status_text(), s.account)
            });
        }
    }
    Ok(())
}

/// Nach einem Wechsel des Steuerstatus: gelernte Regeln auf Konten und Schlüssel mit oder ohne Abzug umstellen.
pub fn realign(c: &Connection, co: &Company) -> Res<()> {
    for r in db::rows(c, "SELECT id, template_json FROM rules WHERE company_id=?", params![co.id])? {
        let mut tpl: Vec<Template> = serde_json::from_value(r["template"].clone()).unwrap_or_default();
        for t in &mut tpl {
            let no = co.no_deduction();
            t.tax = if no { tax::without_deduction(&t.tax) } else { tax::with_deduction(&t.tax) }.to_string();
            if let Some(a) = info(c, co.id, &t.account)?.filter(|a| !a.key.is_empty()) {
                let key = if no { chart::without_deduction(&a.key) } else { chart::with_deduction(&a.key) };
                if key != a.key {
                    t.account = co.acc(key);
                }
            }
        }
        db::exec(c, "UPDATE rules SET template_json=? WHERE id=?", params![json!(tpl).to_string(), r["id"].as_i64()])?;
    }
    Ok(())
}

/// Konto wechseln, wenn es für den Steuersatz ein eigenes Automatikkonto gibt.
fn variant(co: &Company, key: &str, rate: i64) -> String {
    // Ohne Vorsteuerabzug und Umsatzsteuer passen nur Konten ohne festen Steuersatz
    if co.no_deduction() && chart::without_deduction(key) != key {
        return co.acc(chart::without_deduction(key));
    }
    let sale = matches!(key, "erloese" | "erloese7" | "erloese19" | "erloese_klein");
    if sale && co.small_business {
        return co.acc("erloese_klein");
    }
    if sale && co.exempt() && rate == 0 {
        return co.acc("erloese_frei");
    }
    let k = match (key, rate) {
        ("wareneingang" | "wareneingang7" | "wareneingang19", 19) if !co.no_deduction() => "wareneingang19",
        ("wareneingang" | "wareneingang7" | "wareneingang19", 7) if !co.no_deduction() => "wareneingang7",
        ("erloese19" | "erloese7" | "erloese_klein" | "erloese_frei", 19) => "erloese19",
        ("erloese19" | "erloese7" | "erloese_klein" | "erloese_frei", 7) => "erloese7",
        ("erloese_klein", _) => "erloese",
        _ => key,
    };
    co.acc(k)
}

fn find_word<'a>(text: &str, words: &[&'a str]) -> Option<(&'a str, usize)> {
    let mut hit = None;
    let mut n = 0;
    for w in words {
        // Nur ganze Wortanfänge zählen, "tisch" soll nicht in "statistisch" anschlagen.
        let found = text.match_indices(w).any(|(p, _)| !text[..p].chars().next_back().is_some_and(char::is_alphanumeric));
        if found {
            n += 1;
            hit = hit.or(Some(*w));
        }
    }
    hit.map(|h| (h, n))
}

fn times(n: i64) -> String {
    if n == 1 { "schon einmal".into() } else { format!("schon {n}-mal") }
}

fn capitalize(w: &str) -> String {
    let mut c = w.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

pub fn suggest(c: &Connection, co: &Company, i: &Input) -> Res<Suggestion> {
    let mut out = Suggestion::default();
    if i.gross == 0 {
        out.reasons.push("Ohne Betrag gibt es noch keinen Vorschlag.".into());
        return Ok(out);
    }
    let incoming = i.direction == "eingang";
    let parts: Vec<TaxPart> = if i.taxes.iter().map(|t| t.gross).sum::<i64>() == i.gross && !i.taxes.is_empty() {
        i.taxes.to_vec()
    } else {
        vec![TaxPart { rate: i.taxes.first().map(|t| t.rate).unwrap_or(0), gross: i.gross, tax: 0 }]
    };
    let code_for = |rate: i64| -> String {
        let code = match (incoming, i.reverse_charge) {
            (true, "eu") => "RCEU19",
            (true, "drittland") => "RCDL19",
            (true, _) => tax::input_code(rate),
            (false, _) if co.exempt() && rate == 0 => "FREI",
            (false, _) => tax::output_code(rate),
        };
        co.adapt(code).into()
    };
    // Kleinunternehmer und befreite Berufe schulden die Steuer nach § 13b, ohne sie abzuziehen
    let owed = incoming && co.no_deduction() && !i.reverse_charge.is_empty();

    // 1. Gelernte Regel
    if let Some(id) = i.contact_id {
        let pattern = format!("{}:{id}", i.direction);
        if let Some(r) = db::row(c, "SELECT template_json, hits, corrected_from, updated FROM rules WHERE company_id=? AND kind='beleg' AND pattern=? AND active=1", params![co.id, pattern])? {
            let tpl: Vec<Template> = serde_json::from_value(r["template"].clone()).unwrap_or_default();
            if !tpl.is_empty() {
                let rate_of = |t: &Template| tax::get(&t.tax).map(|x| if matches!(x.kind, tax::Kind::Both | tax::Kind::Owed) { 0 } else { x.rate }).unwrap_or(0);
                for p in &parts {
                    let same: Vec<&Template> = tpl.iter().filter(|t| rate_of(t) == p.rate).collect();
                    let exact = !same.is_empty();
                    let mut use_tpl: Vec<Template> = if exact { same.into_iter().cloned().collect() } else { tpl.clone() };
                    if !exact {
                        let mut seen = std::collections::HashSet::new();
                        use_tpl.retain(|t| seen.insert(t.account.clone()));
                    }
                    let total: i64 = use_tpl.iter().map(|t| t.share).sum::<i64>().max(1);
                    let mut rest = p.gross;
                    for (n, t) in use_tpl.iter().enumerate() {
                        let g = if n + 1 == use_tpl.len() { rest } else { money::share(p.gross, t.share, total) };
                        rest -= g;
                        let known = co.adapt(&t.tax);
                        // Eine früher ohne Steuer gebuchte Auslandsleistung bekommt jetzt ihren Schlüssel
                        let missing = owed && tax::get(known).is_none_or(|x| x.kind != tax::Kind::Owed);
                        let code = if exact && !missing { known.to_string() } else { code_for(p.rate) };
                        let account = info(c, co.id, &t.account)?.map(|a| if a.key.is_empty() { a.no } else { variant(co, &a.key, p.rate) }).unwrap_or(t.account.clone());
                        let code = fix_tax(c, co.id, &account, &code)?;
                        out.positions.push(Split { account, tax: code, gross: g, text: String::new() });
                    }
                }
                out.positions.retain(|p| p.gross != 0);
                let hits = r["hits"].as_i64().unwrap_or(1);
                out.source = "gelernt".into();
                out.confidence = (88 + hits.min(5) * 2) as u8;
                let acc = &out.positions[0].account;
                let name = db::account_name(c, co.id, acc)?;
                let corrected = r["corrected_from"].as_str().unwrap_or("");
                if corrected.is_empty() {
                    out.reasons.push(format!("„{}“ hast du {} auf {acc} {name} gebucht.", i.partner, times(hits)));
                } else {
                    out.reasons.push(format!("Gelernt aus deiner Korrektur vom {}: {acc} {name} statt {corrected}.", db::de(r["updated"].as_str().unwrap_or(""))));
                }
            }
        }
    }

    // 2. Stichwort auf dem Beleg
    if out.positions.is_empty() && incoming {
        let hay = format!("{}\n{}", i.partner.to_lowercase(), i.text.to_lowercase());
        let net = parts.iter().map(|p| p.gross - money::tax_from_gross(p.gross, p.rate)).sum::<i64>();
        let mut key = "";
        let mut why = String::new();
        if let Some((w, _)) = find_word(&hay, DEVICE_WORDS) {
            let w = capitalize(w);
            (key, why) = if net > 80_000 {
                ("bueroeinrichtung", format!("„{w}“ über 800 € netto gehört ins Anlagevermögen und wird abgeschrieben."))
            } else if net > 25_000 {
                ("gwg_sofort", format!("„{w}“ bis 800 € netto lässt sich als geringwertiges Wirtschaftsgut sofort abschreiben."))
            } else {
                ("werkzeug", format!("„{w}“ bis 250 € netto läuft als Kleingerät."))
            };
        }
        let mut best = 0;
        for (k, words) in WORDS {
            if let Some((w, n)) = find_word(&hay, words) {
                // Treffer im Namen des Lieferanten zählen doppelt.
                let score = n + usize::from(find_word(&i.partner.to_lowercase(), words).is_some()) * 2;
                if score > best && (key.is_empty() || score > 2) {
                    best = score;
                    key = k;
                    why = format!("Auf dem Beleg steht „{}“.", capitalize(w));
                }
            }
        }
        if !key.is_empty() {
            out.source = "stichwort".into();
            out.confidence = if best >= 2 { 84 } else { 76 };
            if key == "bewirtung" {
                for p in &parts {
                    let nabz = money::share(p.gross, 30, 100);
                    let code = code_for(p.rate);
                    out.positions.push(Split { account: co.acc("bewirtung"), tax: code.clone(), gross: p.gross - nabz, text: "70 % abziehbar".into() });
                    out.positions.push(Split { account: co.acc("bewirtung_nabz"), tax: code, gross: nabz, text: "30 % nicht abziehbar".into() });
                }
                why.push_str(" Bewirtung ist zu 70 % abziehbar, die Vorsteuer voll. Anlass und Teilnehmer bitte in der Notiz festhalten.");
            } else {
                for p in &parts {
                    let account = match i.reverse_charge {
                        "" => variant(co, key, p.rate),
                        "eu" => variant(co, "leistung_eu", p.rate),
                        _ => variant(co, "leistung_dl", p.rate),
                    };
                    out.positions.push(Split { tax: fix_tax(c, co.id, &account, &code_for(p.rate))?, account, gross: p.gross, text: String::new() });
                }
            }
            out.positions.retain(|p| p.gross != 0);
            let acc = &out.positions[0].account;
            why.push_str(&format!(" Deshalb {acc} {}.", db::account_name(c, co.id, acc)?));
            out.reasons.push(why);
        }
    }

    // 3. Auffangkonto
    if out.positions.is_empty() {
        out.source = "standard".into();
        for p in &parts {
            let key = if !incoming {
                if p.rate == 7 { "erloese7" } else if p.rate == 19 { "erloese19" } else { "erloese" }
            } else if i.reverse_charge == "eu" { "leistung_eu" }
            else if i.reverse_charge == "drittland" { "leistung_dl" }
            else { "sonstige" };
            let account = variant(co, key, p.rate);
            out.positions.push(Split { tax: fix_tax(c, co.id, &account, &code_for(p.rate))?, account, gross: p.gross, text: String::new() });
        }
        if incoming && i.reverse_charge.is_empty() {
            out.confidence = 35;
            out.reasons.push("Weder eine frühere Buchung noch ein Stichwort passt. Bitte wähle das Konto, ich merke es mir für diesen Lieferanten.".into());
        } else {
            out.confidence = if incoming { 72 } else { 85 };
            let acc = &out.positions[0].account;
            out.reasons.push(format!("{} {acc} {} passt zum Steuersatz.", if incoming { "Leistung aus dem Ausland:" } else { "Ausgangsrechnung:" }, db::account_name(c, co.id, acc)?));
        }
    }

    // Begründung der Steuer
    let reason = if owed {
        format!("Der Beleg weist auf die Steuerschuld des Empfängers hin (§ 13b UStG). Du schuldest dem Finanzamt 19 % Steuer{}. Abziehen kannst du sie nicht, deshalb zählt sie zu den Kosten.", if co.small_business { ", auch als Kleinunternehmer" } else { ", auch mit steuerfreiem Beruf" })
    } else if co.exempt() && (incoming || parts.iter().all(|p| p.rate == 0)) {
        if incoming { "Deine Firma ist als steuerbefreit eingetragen, deshalb ohne Vorsteuer." } else { "Deine Firma ist als steuerbefreit eingetragen, deshalb steuerfreie Einnahme." }.to_string()
    } else if co.small_business {
        "Du bist als Kleinunternehmer eingetragen, deshalb ohne Vorsteuer und Umsatzsteuer.".to_string()
    } else if !i.reverse_charge.is_empty() && incoming {
        "Der Beleg weist auf die Steuerschuld des Empfängers hin (§ 13b UStG): Steuer und Vorsteuer gleichen sich aus.".into()
    } else {
        let mut rates: Vec<i64> = parts.iter().map(|p| p.rate).filter(|r| *r > 0).collect();
        rates.dedup();
        let list = rates.iter().map(|r| format!("{r} %")).collect::<Vec<_>>().join(" und ");
        match (rates.is_empty(), incoming) {
            (true, true) => "Kein Steuerausweis auf dem Beleg, deshalb kein Vorsteuerabzug.".into(),
            (true, false) => "Kein Steuerausweis auf dem Beleg.".into(),
            (false, true) => format!("{list} Umsatzsteuer sind ausgewiesen und als Vorsteuer abziehbar."),
            (false, false) => format!("{list} Umsatzsteuer sind ausgewiesen."),
        }
    };
    out.reasons.push(reason);
    Ok(out)
}

/// Merkt sich die bestätigte Kontierung. Liefert true, wenn sich dadurch etwas geändert hat.
pub fn learn_document(c: &Connection, co: &Company, direction: &str, contact: i64, label: &str, positions: &[Split], suggested: &[Split]) -> Res<bool> {
    let total: i64 = positions.iter().map(|p| p.gross).sum();
    let tpl: Vec<Template> = positions.iter().map(|p| Template { account: p.account.clone(), tax: p.tax.clone(), share: money::share(1000, p.gross, total) }).collect();
    learn(c, co, "beleg", &format!("{direction}:{contact}"), label, &tpl, positions, suggested)
}

#[allow(clippy::too_many_arguments)]
fn learn(c: &Connection, co: &Company, kind: &str, pattern: &str, label: &str, tpl: &[Template], positions: &[Split], suggested: &[Split]) -> Res<bool> {
    let sig = |p: &[Split]| p.iter().map(|s| (s.account.clone(), s.tax.clone())).collect::<Vec<_>>();
    let corrected = !suggested.is_empty() && sig(positions) != sig(suggested);
    let old = db::row(c, "SELECT id, hits, template_json FROM rules WHERE company_id=? AND kind=? AND pattern=?", params![co.id, kind, pattern])?;
    let tpl_json = json!(tpl).to_string();
    let from = if corrected {
        let a = &suggested[0].account;
        let n = db::account_name(c, co.id, a)?;
        if suggested[0].account == positions[0].account { format!("{} mit {}", a, tax::get(&suggested[0].tax).map(|t| t.label).unwrap_or("")) } else { format!("{a} {n}") }
    } else {
        String::new()
    };
    match old {
        Some(o) if !corrected => {
            db::exec(c, "UPDATE rules SET hits=hits+1, template_json=?, label=?, active=1 WHERE id=?", params![tpl_json, label, o["id"].as_i64()])?;
        }
        Some(o) => {
            db::exec(c, "UPDATE rules SET hits=1, template_json=?, label=?, corrected_from=?, active=1, updated=? WHERE id=?", params![tpl_json, label, from, db::now(), o["id"].as_i64()])?;
        }
        None => {
            db::exec(c, "INSERT INTO rules(company_id, kind, pattern, label, template_json, corrected_from, updated) VALUES(?,?,?,?,?,?,?)", params![co.id, kind, pattern, label, tpl_json, from, db::now()])?;
        }
    }
    Ok(corrected)
}

pub fn bank_pattern(name: &str, purpose: &str, amount: Cents) -> String {
    let base = if db::norm(name).len() >= 3 { db::norm(name) } else { purpose.to_lowercase().chars().filter(|c| c.is_alphabetic()).take(24).collect() };
    format!("{}:{base}", if amount < 0 { "aus" } else { "ein" })
}

pub fn learn_bank(c: &Connection, co: &Company, name: &str, purpose: &str, amount: Cents, positions: &[Split], suggested: &[Split]) -> Res<bool> {
    let total: i64 = positions.iter().map(|p| p.gross).sum();
    let tpl: Vec<Template> = positions.iter().map(|p| Template { account: p.account.clone(), tax: p.tax.clone(), share: money::share(1000, p.gross, total) }).collect();
    let label = if name.is_empty() { purpose } else { name };
    learn(c, co, "bank", &bank_pattern(name, purpose, amount), label, &tpl, positions, suggested)
}

/// Vorschlag für eine Zahlung, zu der kein Beleg gehört.
pub fn suggest_bank(c: &Connection, co: &Company, name: &str, iban: &str, purpose: &str, amount: Cents) -> Res<Option<Suggestion>> {
    let gross = amount.abs();
    let pattern = bank_pattern(name, purpose, amount);
    if let Some(r) = db::row(c, "SELECT template_json, hits, corrected_from FROM rules WHERE company_id=? AND kind='bank' AND pattern=? AND active=1", params![co.id, pattern])? {
        let tpl: Vec<Template> = serde_json::from_value(r["template"].clone()).unwrap_or_default();
        let mut rest = gross;
        let mut positions = vec![];
        for (n, t) in tpl.iter().enumerate() {
            let g = if n + 1 == tpl.len() { rest } else { money::share(gross, t.share, 1000) };
            rest -= g;
            positions.push(Split { account: t.account.clone(), tax: t.tax.clone(), gross: g, text: String::new() });
        }
        if let Some(p) = positions.first() {
            let hits = r["hits"].as_i64().unwrap_or(1);
            let reason = format!("Zahlungen dieser Art hast du {} auf {} {} gebucht.", times(hits), p.account, db::account_name(c, co.id, &p.account)?);
            return Ok(Some(Suggestion { positions, confidence: (88 + hits.min(5) * 2) as u8, source: "gelernt".into(), reasons: vec![reason] }));
        }
    }
    let one = |key: &str, confidence: u8, reason: String| -> Res<Option<Suggestion>> {
        let account = co.acc(key);
        let reason = format!("{reason} Deshalb {account} {}.", chart::by_key(key).name);
        Ok(Some(Suggestion { positions: vec![Split { account, tax: "OHNE".into(), gross, text: String::new() }], confidence, source: "stichwort".into(), reasons: vec![reason] }))
    };
    let clean = iban.replace(' ', "");
    if !clean.is_empty() && db::int(c, "SELECT COUNT(*) FROM bank_accounts WHERE company_id=? AND REPLACE(iban,' ','')=?", params![co.id, clean])? > 0 {
        return one("transit", 92, "Die Gegenseite ist dein eigenes Konto.".into());
    }
    let hay = format!("{} {}", name.to_lowercase(), purpose.to_lowercase());
    for (key, label, words) in BANK_WORDS {
        if (*key == "privatentnahme" || *key == "gehaelter") && amount > 0 || *key == "privateinlage" && amount < 0 {
            continue;
        }
        if let Some((w, _)) = find_word(&hay, words) {
            return one(key, 80, format!("Im Verwendungszweck steht „{}“: {label}.", capitalize(w)));
        }
    }
    Ok(None)
}
