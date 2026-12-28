//! Buchungsvorschläge mit Begründung: gelernte Regel, Stichwort auf dem Beleg, sonst Auffangkonto.
use crate::{chart, db::{self, e, Company, Res}, extract::TaxPart, land::Land, money::{self, Cents, Satz}, posting::Split, tax};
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
    /// Leistungsdatum, sonst Belegdatum. Danach richtet sich, welcher Satz gilt.
    pub tag: &'a str,
    /// Land des Lieferanten. „?“ heißt: Der Beleg lässt es offen.
    pub herkunft: &'a str,
}

/// Weist der Beleg die Steuer eines anderen Landes aus? Solche Steuer ist nie Vorsteuer.
pub fn fremde_steuer(co: &Company, herkunft: &str, satz: bool) -> bool {
    satz && !herkunft.is_empty() && herkunft != co.land.id()
}

/// Konto-Schlüssel und Wörter, die darauf hindeuten. Reihenfolge entscheidet bei Gleichstand.
const WORDS: &[crate::land::Woerter] = &[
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

const BANK_WORDS: &[crate::land::Bankwoerter] = &[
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

/// Automatikkonten bringen ihren Steuerschlüssel mit. In der Schweiz folgt die Art der Vorsteuer dem Konto.
pub fn fix_tax(c: &Connection, co: &Company, account: &str, code: &str) -> Res<String> {
    Ok(match info(c, co.id, account)? {
        Some(a) if !a.auto.is_empty() => a.auto,
        _ if co.land.schluessel(code).is_ok() => co.land.passend(code, account).to_string(),
        _ => code.to_string(),
    })
}

/// Jeder Schlüssel muss zum Land gehören und am Tag der Leistung hinterlegt sein.
pub fn pruefe_datum(co: &Company, splits: &[Split], tag: &str) -> Res<()> {
    splits.iter().try_for_each(|s| co.land.pruefe_datum(&s.tax, tag))
}

/// Prüft, ob Konto und Schlüssel zusammen eine Buchung ergeben, die auch der DATEV-Import so versteht.
pub fn check(c: &Connection, co: &Company, splits: &[Split]) -> Res<()> {
    for s in splits {
        let Some(t) = tax::get(&s.tax).filter(|t| t.kind == tax::Kind::Owed) else { continue };
        if db::text(c, "SELECT kind FROM accounts WHERE company_id=? AND no=?", params![co.id, s.account])? == "aktiv" {
            return Err(format!("Bei Anlagen gehört die geschuldete Steuer ohne Abzug zu den Anschaffungskosten. Diesen Fall bucht die App nicht selbst, kläre ihn mit {}.", co.regeln().worte.mit_berater));
        }
        let own = chart::by_auto(t.code).map(|a| co.acc(a.key)).unwrap_or_default();
        if co.land.kann("datev") && t.bu.is_empty() && s.account != own {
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
            let without = tax::without_deduction(t.code);
            let Some(better) = chart::by_auto(without).map(|a| co.acc(a.key)) else {
                return Err(format!("{} Die Steuer schuldest du trotzdem: Wähle den Schlüssel „{}“.", co.status_text(), tax::get(without).map_or("", |t| t.label)));
            };
            return Err(format!("{} Die Steuer schuldest du trotzdem: Buche statt auf {} auf {better} {}.", co.status_text(), s.account, db::account_name(c, co.id, &better)?));
        }
        if matches!(t.kind, tax::Kind::Input | tax::Kind::Zoll) || (t.kind == tax::Kind::Output && co.no_output()) {
            let instead = co.adapt(t.code, "");
            return Err(if co.small_business {
                format!("Als Kleinunternehmer buchst du ohne Vorsteuer und Umsatzsteuer. Wähle „Keine Steuer“ und statt {} ein Konto ohne festen Steuersatz.", s.account)
            } else if instead != "OHNE" {
                format!("Mit Saldosteuersatz steht die MWST nicht in der Buchung. Wähle den Schlüssel „{}“.", tax::get(instead).map_or("", |t| t.label))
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
            let code = if !co.vat_mode.is_empty() { co.adapt(&t.tax, &db::today()) } else if no { tax::without_deduction(&t.tax) } else { tax::with_deduction(&t.tax) };
            t.tax = code.to_string();
            // Einnahmen nach Saldosteuersatz oder ohne Steuerpflicht tragen ihren Satz nicht mehr. Dann gilt wieder der übliche des Kontos.
            let ohne_satz = code.starts_with("CSALDO") || code == "OHNE" && co.regeln().status.iter().any(|s| s.0 == "saldo");
            if co.vat_mode.is_empty() && ohne_satz {
                let usual = db::text(c, "SELECT usual FROM accounts WHERE company_id=? AND no=?", params![co.id, t.account])?;
                if tax::get(&usual).is_some_and(|u| u.kind == tax::Kind::Output) {
                    t.tax = usual;
                }
            }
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
fn variant(co: &Company, key: &str, rate: Satz, tag: &str) -> String {
    // Ohne Vorsteuerabzug und Umsatzsteuer passen nur Konten ohne festen Steuersatz
    if co.no_deduction() && chart::without_deduction(key) != key {
        return co.acc(chart::without_deduction(key));
    }
    let fixed = key.strip_prefix("erloese").is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()));
    let sale = fixed || matches!(key, "erloese" | "erloese_klein");
    if sale && co.small_business {
        return co.acc("erloese_klein");
    }
    if sale && co.exempt() && rate == Satz::NULL {
        return co.acc("erloese_frei");
    }
    if fixed || matches!(key, "erloese_klein" | "erloese_frei") {
        if let Some(a) = chart::by_auto(co.land.umsatzsteuer(rate, tag)).filter(|_| rate != Satz::NULL) {
            return co.acc(a.key);
        }
        if key == "erloese_klein" || fixed && !neutral(co) {
            return co.acc(if neutral(co) { "erloese" } else { "sonst_ertrag" });
        }
    }
    let k = match (key, rate.in_zehnteln()) {
        ("wareneingang" | "wareneingang7" | "wareneingang19", 190) if !co.no_deduction() => "wareneingang19",
        ("wareneingang" | "wareneingang7" | "wareneingang19", 70) if !co.no_deduction() => "wareneingang7",
        _ => key,
    };
    co.acc(k)
}

/// Hat der Kontenrahmen ein Erlöskonto ohne festen Steuersatz?
fn neutral(co: &Company) -> bool {
    co.regeln().konten.iter().any(|a| a.key == "erloese")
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
    let (land, regeln, tag) = (co.land, co.regeln(), i.tag);
    let fremd = incoming && fremde_steuer(co, i.herkunft, i.taxes.iter().any(|t| t.rate != Satz::NULL));
    let parts: Vec<TaxPart> = if fremd {
        vec![TaxPart { rate: Satz::NULL, gross: i.gross, tax: 0 }]
    } else if i.taxes.iter().map(|t| t.gross).sum::<i64>() == i.gross && !i.taxes.is_empty() {
        i.taxes.to_vec()
    } else {
        vec![TaxPart { rate: i.taxes.first().map(|t| t.rate).unwrap_or_default(), gross: i.gross, tax: 0 }]
    };
    let code_for = |rate: Satz| -> String {
        let code = match (incoming, i.reverse_charge) {
            (true, "eu" | "drittland") => land.auslandsleistung(i.reverse_charge, tag),
            (true, _) => land.vorsteuer(rate, tag),
            (false, _) if co.exempt() && rate == Satz::NULL => regeln.befreit,
            (false, _) => land.umsatzsteuer(rate, tag),
        };
        co.adapt(code, tag).into()
    };
    // Kleinunternehmer und befreite Berufe schulden die Steuer auf Auslandsleistungen, ohne sie abzuziehen
    let owed_code = tax::get(&code_for(Satz::NULL)).filter(|t| incoming && !i.reverse_charge.is_empty() && t.kind == tax::Kind::Owed);
    let owed = owed_code.is_some();
    // Fremde Steuer darf auch ein Konto mit festem Schlüssel nicht zur Vorsteuer machen
    let without_code = |account: String, key: &str| -> Res<String> {
        Ok(match info(c, co.id, &account)? {
            Some(a) if fremd && !a.auto.is_empty() => co.acc(if key.starts_with("leistung") { "fremdleistung" } else { "wareneingang" }),
            _ => account,
        })
    };
    let excluded = |account: &str| -> Res<bool> { Ok(info(c, co.id, account)?.is_some_and(|a| regeln.ohne_vorsteuer.0.contains(&a.key.as_str()))) };
    let mut car = false;

    // 1. Gelernte Regel
    if let Some(id) = i.contact_id {
        let pattern = format!("{}:{id}", i.direction);
        if let Some(r) = db::row(c, "SELECT template_json, hits, corrected_from, updated FROM rules WHERE company_id=? AND kind='beleg' AND pattern=? AND active=1", params![co.id, pattern])? {
            let tpl: Vec<Template> = serde_json::from_value(r["template"].clone()).unwrap_or_default();
            if !tpl.is_empty() {
                let rate_of = |t: &Template| tax::get(&t.tax).map(|x| if matches!(x.kind, tax::Kind::Both | tax::Kind::Owed) { Satz::NULL } else { x.rate }).unwrap_or_default();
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
                        let known = co.adapt(land.am_tag(&t.tax, tag), tag);
                        // Eine früher ohne Steuer gebuchte Auslandsleistung bekommt jetzt ihren Schlüssel
                        let missing = owed && tax::get(known).is_none_or(|x| x.kind != tax::Kind::Owed);
                        let mut code = if exact && !missing { known.to_string() } else { code_for(p.rate) };
                        if fremd || !exact && i.reverse_charge.is_empty() && excluded(&t.account)? {
                            car |= !fremd && code != "OHNE";
                            code = "OHNE".into();
                        }
                        let account = match info(c, co.id, &t.account)? {
                            Some(a) if a.key.is_empty() => a.no,
                            Some(a) => without_code(variant(co, &a.key, p.rate, tag), &a.key)?,
                            None => t.account.clone(),
                        };
                        let code = fix_tax(c, co, &account, &code)?;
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
        let g = &regeln.grenzen;
        // Ohne Vorsteuerabzug zählt die Steuer zu den Kosten und damit auch zur Grenze, soweit das Land es so regelt
        let as_net = g.gwg_netto || !co.no_deduction();
        let net = parts.iter().map(|p| if as_net { p.gross - money::tax_from_gross(p.gross, p.rate) } else { p.gross }).sum::<i64>();
        let mut key = "";
        let mut why = String::new();
        let mut unsure = false;
        if let Some((w, _)) = find_word(&hay, DEVICE_WORDS) {
            let w = capitalize(w);
            let base = if as_net { "netto" } else { "brutto" };
            (key, why) = match (g.gwg.or(co.gwg_limit), g.kleingeraet) {
                (Some(limit), _) if net > limit => ("bueroeinrichtung", format!("„{w}“ über {} {base} gehört ins Anlagevermögen und wird abgeschrieben.", land.rund(limit))),
                (_, Some(small)) if net <= small => ("werkzeug", format!("„{w}“ bis {} {base} läuft als Kleingerät.", land.rund(small))),
                (Some(limit), _) if g.gwg.is_some() => ("gwg_sofort", format!("„{w}“ bis {} {base} lässt sich als {} sofort abschreiben.", land.rund(limit), regeln.worte.anlage_klein)),
                (Some(limit), _) => ("gwg_sofort", format!("„{w}“ liegt unter deiner eigenen Grenze von {} und zählt gleich als Aufwand.", land.rund(limit))),
                (None, _) => {
                    unsure = true;
                    ("bueroeinrichtung", format!("Für „{w}“ gibt es {} keine gesetzliche Grenze, bis zu der ein Gerät sofort als Aufwand zählt. Entscheide selbst, ob du es abschreibst, oder trage in den Einstellungen eine eigene Grenze ein.", regeln.ort))
                }
            };
        }
        let mut best = 0;
        for (k, words) in regeln.woerter.iter().chain(WORDS) {
            if let Some((w, n)) = find_word(&hay, words) {
                // Treffer im Namen des Lieferanten zählen doppelt.
                let score = n + usize::from(find_word(&i.partner.to_lowercase(), words).is_some()) * 2;
                if score > best && (key.is_empty() || score > 2) {
                    best = score;
                    key = k;
                    unsure = false;
                    why = format!("Auf dem Beleg steht „{}“.", capitalize(w));
                }
            }
        }
        if !key.is_empty() {
            out.source = "stichwort".into();
            out.confidence = if unsure { 40 } else if best >= 2 { 84 } else { 76 };
            if key == "bewirtung" && g.bewirtung < 100 {
                let (yes, no) = (g.bewirtung, 100 - g.bewirtung);
                for p in &parts {
                    let nabz = money::share(p.gross, no, 100);
                    // Zwei gerundete Hälften können einen Cent mehr Steuer ergeben als der Beleg ausweist. Dann rückt ein Cent auf die andere Seite.
                    let steuer = |g: Cents| money::tax_from_gross(g, p.rate);
                    let nabz = if co.land == Land::De { nabz } else { [nabz, nabz - 1, nabz + 1].into_iter().find(|n| steuer(*n) + steuer(p.gross - n) == steuer(p.gross)).unwrap_or(nabz) };
                    let code = code_for(p.rate);
                    out.positions.push(Split { account: co.acc("bewirtung"), tax: code.clone(), gross: p.gross - nabz, text: format!("{yes} % abziehbar") });
                    out.positions.push(Split { account: co.acc("bewirtung_nabz"), tax: code, gross: nabz, text: format!("{no} % nicht abziehbar") });
                }
                why.push_str(&if fremd { format!(" Bewirtung ist zu {yes} % abziehbar.") } else { format!(" Bewirtung ist zu {yes} % abziehbar, die Vorsteuer voll.") });
                why.push_str(" Anlass und Teilnehmer bitte in der Notiz festhalten.");
            } else {
                for p in &parts {
                    let account = match i.reverse_charge {
                        "" => without_code(variant(co, key, p.rate, tag), key)?,
                        "eu" => variant(co, "leistung_eu", p.rate, tag),
                        _ => variant(co, "leistung_dl", p.rate, tag),
                    };
                    let mut code = code_for(p.rate);
                    if i.reverse_charge.is_empty() && code != "OHNE" && excluded(&account)? {
                        car = true;
                        code = "OHNE".into();
                    }
                    out.positions.push(Split { tax: fix_tax(c, co, &account, &code)?, account, gross: p.gross, text: String::new() });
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
                match chart::by_auto(land.umsatzsteuer(p.rate, tag)) {
                    Some(a) if p.rate != Satz::NULL => a.key,
                    _ if neutral(co) || co.no_deduction() => "erloese",
                    _ => "sonst_ertrag",
                }
            } else if i.reverse_charge == "eu" { "leistung_eu" }
            else if i.reverse_charge == "drittland" { "leistung_dl" }
            else { "sonstige" };
            let account = variant(co, key, p.rate, tag);
            out.positions.push(Split { tax: fix_tax(c, co, &account, &code_for(p.rate))?, account, gross: p.gross, text: String::new() });
        }
        if !incoming && !neutral(co) && !co.no_deduction() && parts.iter().any(|p| p.rate == Satz::NULL) {
            out.confidence = 35;
            out.reasons.push("Auf der Rechnung steht keine Steuer. Wähle das Erlöskonto, das zum Grund passt, zum Beispiel Ausfuhr oder Leistungen an Unternehmen in der EU.".into());
        } else if incoming && i.reverse_charge.is_empty() {
            out.confidence = 35;
            out.reasons.push("Weder eine frühere Buchung noch ein Stichwort passt. Bitte wähle das Konto, ich merke es mir für diesen Lieferanten.".into());
        } else {
            out.confidence = if incoming { 72 } else { 85 };
            let acc = &out.positions[0].account;
            out.reasons.push(format!("{} {acc} {} passt zum Steuersatz.", if incoming { "Leistung aus dem Ausland:" } else { "Ausgangsrechnung:" }, db::account_name(c, co.id, acc)?));
        }
    }

    // Begründung der Steuer
    let w = &regeln.worte;
    let reason = if fremd {
        out.confidence = out.confidence.min(70);
        fremder_hinweis(co, i.herkunft)
    } else if let Some(t) = owed_code {
        format!("Der Beleg weist auf die Steuerschuld des Empfängers hin ({}). Du schuldest {} {} % Steuer{}. Abziehen kannst du sie nicht, deshalb zählt sie zu den Kosten.", w.empfaengersteuer, w.dem_amt, t.rate,
            match co.status() { "klein" => ", auch als Kleinunternehmer", "befreit" => ", auch mit steuerfreiem Beruf", _ => "" })
    } else if co.status() == "keine" {
        if incoming && !i.reverse_charge.is_empty() {
            format!("Deine Firma ist nicht steuerpflichtig. Ab {} Bezügen aus dem Ausland im Jahr schuldest du trotzdem Bezugsteuer. Die MWST-Auswertung zählt mit.", land.rund(crate::land::BEZUG_GRENZE))
        } else {
            "Deine Firma ist nicht steuerpflichtig, deshalb ohne MWST.".to_string()
        }
    } else if co.status() == "saldo" {
        if incoming { "Mit Saldosteuersatz ziehst du keine Vorsteuer ab. Der ganze Betrag zählt als Aufwand." } else { "Mit Saldosteuersatz buchst du den Umsatz samt MWST. Die Steuer rechnet die MWST-Abrechnung aus." }.to_string()
    } else if let Some(p) = parts.iter().find(|p| !land.kennt_satz(p.rate, tag) && regeln.saetze.contains(&p.rate.in_zehnteln())) {
        out.confidence = out.confidence.min(60);
        format!("{} % ist für den {} nicht hinterlegt. Prüfe Leistungsdatum und Steuersatz. Bis dahin bucht die App ohne Steuer.", p.rate, db::de(tag))
    } else if car {
        regeln.ohne_vorsteuer.1.to_string()
    } else if co.exempt() && (incoming || parts.iter().all(|p| p.rate == Satz::NULL)) {
        if incoming { "Deine Firma ist als steuerbefreit eingetragen, deshalb ohne Vorsteuer." } else { "Deine Firma ist als steuerbefreit eingetragen, deshalb steuerfreie Einnahme." }.to_string()
    } else if co.small_business {
        "Du bist als Kleinunternehmer eingetragen, deshalb ohne Vorsteuer und Umsatzsteuer.".to_string()
    } else if !i.reverse_charge.is_empty() && incoming {
        format!("Der Beleg weist auf die Steuerschuld des Empfängers hin ({}): Steuer und Vorsteuer gleichen sich aus.", w.empfaengersteuer)
    } else {
        let mut rates: Vec<Satz> = parts.iter().map(|p| p.rate).filter(|r| *r > Satz::NULL).collect();
        rates.dedup();
        let list = rates.iter().map(|r| format!("{r} %")).collect::<Vec<_>>().join(" und ");
        match (rates.is_empty(), incoming) {
            (true, true) => "Kein Steuerausweis auf dem Beleg, deshalb kein Vorsteuerabzug.".into(),
            (true, false) => "Kein Steuerausweis auf dem Beleg.".into(),
            (false, true) => format!("{list} {} sind ausgewiesen und als Vorsteuer abziehbar.", w.steuer),
            (false, false) => format!("{list} {} sind ausgewiesen.", w.steuer),
        }
    };
    out.reasons.push(reason);
    Ok(out)
}

/// Warum ausgewiesene Steuer eines anderen Landes keine Vorsteuer ist
pub fn fremder_hinweis(co: &Company, herkunft: &str) -> String {
    if herkunft == "?" {
        return "Der Beleg weist Steuer aus, aber nicht eindeutig, aus welchem Land. Wähle das Land des Lieferanten. Bis dahin zählt sie nicht als Vorsteuer.".into();
    }
    format!("Der Beleg weist Steuer {} aus. Sie ist für deine Firma {} keine Vorsteuer, deshalb zählt der ganze Betrag als Aufwand. Für solche Steuer gibt es ein Erstattungsverfahren. Ob es für dich in Frage kommt, klärst du mit {}.",
        crate::land::aus_land(herkunft), co.regeln().ort, co.regeln().worte.mit_berater)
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

fn land_code(co: &Company, code: &str, tag: &str) -> String {
    co.land.am_tag(code, tag).to_string()
}

/// Vorschlag für eine Zahlung, zu der kein Beleg gehört.
pub fn suggest_bank(c: &Connection, co: &Company, name: &str, iban: &str, purpose: &str, amount: Cents, tag: &str) -> Res<Option<Suggestion>> {
    let gross = amount.abs();
    let pattern = bank_pattern(name, purpose, amount);
    if let Some(r) = db::row(c, "SELECT template_json, hits, corrected_from FROM rules WHERE company_id=? AND kind='bank' AND pattern=? AND active=1", params![co.id, pattern])? {
        let tpl: Vec<Template> = serde_json::from_value(r["template"].clone()).unwrap_or_default();
        let mut rest = gross;
        let mut positions = vec![];
        for (n, t) in tpl.iter().enumerate() {
            let g = if n + 1 == tpl.len() { rest } else { money::share(gross, t.share, 1000) };
            rest -= g;
            positions.push(Split { account: t.account.clone(), tax: land_code(co, &t.tax, tag), gross: g, text: String::new() });
        }
        if let Some(p) = positions.first() {
            let hits = r["hits"].as_i64().unwrap_or(1);
            let mut reasons = vec![format!("Zahlungen dieser Art hast du {} auf {} {} gebucht.", times(hits), p.account, db::account_name(c, co.id, &p.account)?)];
            let mut confidence = (88 + hits.min(5) * 2) as u8;
            // Nach einem Satzwechsel gilt der gelernte Schlüssel nicht mehr
            if positions.iter().zip(&tpl).any(|(p, t)| p.tax == "OHNE" && t.tax != "OHNE") {
                confidence = 50;
                reasons.push("Der frühere Steuersatz ist an diesem Tag nicht hinterlegt. Wähle den passenden Schlüssel.".into());
            }
            return Ok(Some(Suggestion { positions, confidence, source: "gelernt".into(), reasons }));
        }
    }
    let one = |key: &str, confidence: u8, reason: String| -> Res<Option<Suggestion>> {
        let account = co.acc(key);
        let reason = format!("{reason} Deshalb {account} {}.", db::account_name(c, co.id, &account)?);
        Ok(Some(Suggestion { positions: vec![Split { account, tax: "OHNE".into(), gross, text: String::new() }], confidence, source: "stichwort".into(), reasons: vec![reason] }))
    };
    let clean = iban.replace(' ', "");
    if !clean.is_empty() && db::int(c, "SELECT COUNT(*) FROM bank_accounts WHERE company_id=? AND REPLACE(iban,' ','')=?", params![co.id, clean])? > 0 {
        return one("transit", 92, "Die Gegenseite ist dein eigenes Konto.".into());
    }
    let hay = format!("{} {}", name.to_lowercase(), purpose.to_lowercase());
    for (key, label, words) in co.regeln().bankwoerter.iter().chain(BANK_WORDS) {
        if (*key == "privatentnahme" || *key == "gehaelter") && amount > 0 || *key == "privateinlage" && amount < 0 {
            continue;
        }
        if let Some((w, _)) = find_word(&hay, words) {
            return one(key, 80, format!("Im Verwendungszweck steht „{}“: {label}.", capitalize(w)));
        }
    }
    Ok(None)
}
