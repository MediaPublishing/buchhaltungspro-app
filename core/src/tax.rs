//! Steuerschlüssel. Die BU-Schlüssel und Kennzahlen entsprechen dem gängigen Stand,
//! sind aber nicht an amtlicher Quelle geprüft (in der App so gekennzeichnet).
//! Die Schlüssel „ohne Abzug“ folgen der DATEV-Tabelle 0907049 (Stand 2023): 95 für § 13b mit 19 %.
//! Für Erwerbe ohne Abzug nennt sie keinen eigenen Schlüssel, dort trägt das Automatikkonto die Steuer.
//! Diese Datei enthält die deutschen Schlüssel und die gemeinsame Form. Österreich und die Schweiz stehen unter land/.
use crate::money::Satz;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    None,
    /// Vorsteuer aus Eingangsrechnungen
    Input,
    /// Umsatzsteuer auf Ausgangsumsätze
    Output,
    /// Steuer wird zugleich geschuldet und abgezogen (§ 13b, innergemeinschaftlicher Erwerb)
    Both,
    /// Steuer wird geschuldet, aber nicht abgezogen: Kleinunternehmer und steuerbefreite Umsätze (§ 15 Abs. 2 UStG)
    Owed,
    /// Umsatz ohne Steuer, der trotzdem in die Voranmeldung gehört
    Exempt,
    /// Einfuhrsteuer laut Zoll: Der ganze Betrag ist Vorsteuer
    Zoll,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct TaxCode {
    pub code: &'static str,
    pub label: &'static str,
    pub short: &'static str,
    pub rate: Satz,
    pub kind: Kind,
    /// DATEV-BU-Schlüssel für Konten ohne Automatik
    pub bu: &'static str,
    /// Kennzahl der Bemessungsgrundlage in der Voranmeldung
    pub kz_base: &'static str,
    /// Kennzahl der Steuer (nur wenn sie getrennt eingetragen wird)
    pub kz_tax: &'static str,
    /// Kennzahl des Vorsteuerabzugs
    pub kz_input: &'static str,
    /// Rollen der Steuerkonten im Kontenrahmen
    pub in_key: &'static str,
    pub out_key: &'static str,
    pub help: &'static str,
    /// Erster und letzter Tag, für den der Satz hinterlegt ist. Leer heißt: in dieser Richtung unbegrenzt.
    pub ab: &'static str,
    pub bis: &'static str,
    /// Zeile der Zusammenfassenden Meldung: L für Lieferungen, S für sonstige Leistungen
    pub zm: &'static str,
}

/// Ein Schlüssel. `rate` steht in Zehntelprozent.
pub(crate) const fn neu(
    code: &'static str, label: &'static str, short: &'static str, rate: i64, kind: Kind,
    kz: [&'static str; 3], acc: [&'static str; 2], help: &'static str,
) -> TaxCode {
    TaxCode { code, label, short, rate: Satz::zehntel(rate), kind, bu: "", kz_base: kz[0], kz_tax: kz[1], kz_input: kz[2], in_key: acc[0], out_key: acc[1], help, ab: "", bis: "", zm: "" }
}

impl TaxCode {
    pub(crate) const fn gilt(mut self, ab: &'static str, bis: &'static str) -> TaxCode {
        (self.ab, self.bis) = (ab, bis);
        self
    }
    pub(crate) const fn zm(mut self, zeile: &'static str) -> TaxCode {
        self.zm = zeile;
        self
    }
    /// Ist der Satz an diesem Tag hinterlegt? Ohne Datum zählt der Schlüssel als gültig.
    pub fn gueltig(&self, tag: &str) -> bool {
        tag.is_empty() || tag >= self.ab && (self.bis.is_empty() || tag <= self.bis)
    }
}

const fn t(
    code: &'static str, label: &'static str, short: &'static str, rate: i64, kind: Kind, bu: &'static str,
    kz: [&'static str; 3], acc: [&'static str; 2], help: &'static str,
) -> TaxCode {
    let mut x = neu(code, label, short, rate * 10, kind, kz, acc, help);
    x.bu = bu;
    x
}

pub const TAX_CODES: &[TaxCode] = &[
    t("OHNE", "Keine Steuer", "0 %", 0, Kind::None, "", ["", "", ""], ["", ""], "Kein Steuerausweis, zum Beispiel Versicherung, Löhne oder Kleinunternehmer."),
    t("VST19", "Vorsteuer 19 %", "VSt 19 %", 19, Kind::Input, "9", ["", "", "66"], ["vst19", ""], "Normaler Einkauf mit 19 % Umsatzsteuer auf der Rechnung."),
    t("VST7", "Vorsteuer 7 %", "VSt 7 %", 7, Kind::Input, "8", ["", "", "66"], ["vst7", ""], "Einkauf mit ermäßigtem Satz, zum Beispiel Bücher oder Bahnfahrten."),
    t("UST19", "Umsatzsteuer 19 %", "USt 19 %", 19, Kind::Output, "3", ["81", "", ""], ["", "ust19"], "Verkauf mit Regelsteuersatz."),
    t("UST7", "Umsatzsteuer 7 %", "USt 7 %", 7, Kind::Output, "2", ["86", "", ""], ["", "ust7"], "Verkauf mit ermäßigtem Steuersatz."),
    t("RCEU19", "§ 13b EU-Leistung 19 %", "§ 13b EU", 19, Kind::Both, "94", ["46", "47", "67"], ["vst13b", "ust13b"], "Dienstleistung aus einem EU-Land ohne ausgewiesene Steuer. Du schuldest die Steuer und ziehst sie zugleich ab."),
    t("RCDL19", "§ 13b Drittland 19 %", "§ 13b Drittland", 19, Kind::Both, "94", ["84", "85", "67"], ["vst13b", "ust13b"], "Dienstleistung aus einem Land außerhalb der EU. Du schuldest die Steuer und ziehst sie zugleich ab."),
    t("IGE19", "Innergem. Erwerb 19 %", "igE 19 %", 19, Kind::Both, "19", ["89", "", "61"], ["vstige19", "ustige19"], "Ware aus einem EU-Land ohne ausgewiesene Steuer."),
    t("IGE7", "Innergem. Erwerb 7 %", "igE 7 %", 7, Kind::Both, "18", ["93", "", "61"], ["vstige7", "ustige7"], "Ermäßigt besteuerte Ware aus einem EU-Land."),
    t("RCEU19X", "§ 13b EU 19 %, ohne Abzug", "§ 13b EU o. Abzug", 19, Kind::Owed, "95", ["46", "47", ""], ["", "ust13b"], "Dienstleistung aus einem EU-Land. Du schuldest die Steuer und darfst sie nicht abziehen, sie zählt zu den Kosten."),
    t("RCDL19X", "§ 13b Drittland 19 %, ohne Abzug", "§ 13b Drittl. o. Abzug", 19, Kind::Owed, "95", ["84", "85", ""], ["", "ust13b"], "Dienstleistung aus einem Land außerhalb der EU. Du schuldest die Steuer und darfst sie nicht abziehen, sie zählt zu den Kosten."),
    t("IGE19X", "Innergem. Erwerb 19 %, ohne Abzug", "igE 19 % o. Abzug", 19, Kind::Owed, "", ["89", "", ""], ["", "ustige19"], "Ware aus einem EU-Land. Ohne Vorsteuerabzug gilt das ab 12.500 € Einkauf im Jahr oder wenn du dem Lieferanten deine USt-IdNr. gibst (§ 1a UStG)."),
    t("IGE7X", "Innergem. Erwerb 7 %, ohne Abzug", "igE 7 % o. Abzug", 7, Kind::Owed, "", ["93", "", ""], ["", "ustige7"], "Ermäßigt besteuerte Ware aus einem EU-Land. Ohne Vorsteuerabzug gilt das ab 12.500 € Einkauf im Jahr oder wenn du dem Lieferanten deine USt-IdNr. gibst (§ 1a UStG)."),
    t("IGL", "Innergem. Lieferung steuerfrei", "igL frei", 0, Kind::Exempt, "11", ["41", "", ""], ["", ""], "Warenverkauf an Unternehmen in der EU mit USt-IdNr.").zm("L"),
    t("EUDL", "Leistung an EU-Unternehmen", "EU § 18b", 0, Kind::Exempt, "", ["21", "", ""], ["", ""], "Dienstleistung an Unternehmen in der EU. Der Kunde schuldet die Steuer.").zm("S"),
    t("EXPORT", "Ausfuhr steuerfrei", "Ausfuhr", 0, Kind::Exempt, "1", ["43", "", ""], ["", ""], "Warenlieferung in ein Land außerhalb der EU."),
    t("NSTB", "Nicht steuerbar Drittland", "nicht steuerbar", 0, Kind::Exempt, "", ["45", "", ""], ["", ""], "Dienstleistung an Unternehmen außerhalb der EU."),
    t("FREI", "Steuerfrei ohne Vorsteuerabzug", "steuerfrei", 0, Kind::Exempt, "", ["48", "", ""], ["", ""], "Steuerfreie Umsätze nach § 4 Nr. 8 bis 28 UStG."),
];

/// Sucht in allen Ländern. Die Schlüssel heißen überall verschieden, nur „OHNE“ ist gemeinsam.
/// Ob eine Firma den Schlüssel benutzen darf, entscheidet ihr Land, siehe `Land::schluessel`.
pub fn get(code: &str) -> Option<&'static TaxCode> {
    crate::land::ALLE.iter().find_map(|l| l.regeln().steuer.iter().find(|t| t.code == code))
}

/// Schlüssel mit Abzug und sein Gegenstück ohne Abzug
pub const PAIRS: &[(&str, &str)] = &[("RCEU19", "RCEU19X"), ("RCDL19", "RCDL19X"), ("IGE19", "IGE19X"), ("IGE7", "IGE7X")];

fn pairs() -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    crate::land::ALLE.iter().flat_map(|l| l.regeln().paare)
}

/// Derselbe Vorgang ohne Vorsteuerabzug. Normale Vorsteuer entfällt, sie steckt dann in den Kosten.
pub fn without_deduction(code: &str) -> &'static str {
    match get(code) {
        Some(t) if t.kind == Kind::Both => pairs().find(|p| p.0 == code).map_or(t.code, |p| p.1),
        Some(t) if !matches!(t.kind, Kind::Input | Kind::Zoll) => t.code,
        _ => "OHNE",
    }
}

pub fn with_deduction(code: &str) -> &'static str {
    pairs().find(|p| p.1 == code).map_or(get(code).map_or("OHNE", |t| t.code), |p| p.0)
}

/// Befreiungen nach § 4 UStG, die den Vorsteuerabzug ausschließen: Nummer und Hinweis auf der Rechnung (§ 14 Abs. 4 Nr. 8 UStG)
pub const EXEMPTIONS: &[(&str, &str, &str)] = &[
    ("14", "Heilberuf, zum Beispiel Arztpraxis oder Physiotherapie (Nr. 14)", "Umsatzsteuerfreie Heilbehandlung nach § 4 Nr. 14 UStG."),
    ("21", "Unterricht und Bildung (Nr. 21)", "Umsatzsteuerfreie Bildungsleistung nach § 4 Nr. 21 UStG."),
    ("11", "Versicherungen oder Bausparen vermitteln (Nr. 11)", "Umsatzsteuerfreie Vermittlung nach § 4 Nr. 11 UStG."),
    ("16", "Pflege und Betreuung (Nr. 16)", "Umsatzsteuerfreie Pflege- oder Betreuungsleistung nach § 4 Nr. 16 UStG."),
    ("12", "Vermietung von Wohnungen oder Grundstücken (Nr. 12)", "Umsatzsteuerfreie Vermietung nach § 4 Nr. 12 UStG."),
    ("20", "Kultur, zum Beispiel Theater oder Orchester (Nr. 20)", "Umsatzsteuerfreie kulturelle Leistung nach § 4 Nr. 20 UStG."),
    ("8", "Kredite und Finanzgeschäfte (Nr. 8)", "Umsatzsteuerfreier Finanzumsatz nach § 4 Nr. 8 UStG."),
    ("andere", "Andere Befreiung nach § 4 UStG", "Umsatzsteuerfreie Leistung nach § 4 UStG."),
];

pub fn exemption_note(reason: &str) -> &'static str {
    EXEMPTIONS.iter().find(|x| x.0 == reason).map_or("Umsatzsteuerfreie Leistung nach § 4 UStG.", |x| x.2)
}
