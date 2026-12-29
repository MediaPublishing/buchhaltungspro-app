//! Auswahl gängiger Konten aus SKR03 und SKR04. Jede Zeile hat einen Schlüssel ("role"),
//! über den Vorschläge, Regeln und Auswertungen unabhängig vom Kontenrahmen arbeiten.
//! Die Kontenrahmen für Österreich und die Schweiz stehen unter land/ und benutzen dieselben Schlüssel.
use crate::land::Land;

pub struct Acc {
    pub key: &'static str,
    pub name: &'static str,
    pub skr03: &'static str,
    pub skr04: &'static str,
    /// aktiv, passiv, eigen, steuer, ertrag, aufwand
    pub kind: &'static str,
    /// Automatikkonto: Steuer ist fest mit dem Konto verbunden
    pub auto: &'static str,
    /// üblicher Steuerschlüssel als Vorbelegung
    pub usual: &'static str,
    /// Zeile der Einnahmenüberschussrechnung, in Österreich die Kennzahl der E1a, in der Schweiz die Zeile der Erfolgsrechnung
    pub euer: &'static str,
    pub bwa: &'static str,
    /// Nur für diese Rechtsformen: E für Einzelunternehmen und Personengesellschaften, J für juristische Personen, leer für alle
    pub form: &'static str,
}

const fn a(
    key: &'static str, skr03: &'static str, skr04: &'static str, name: &'static str, kind: &'static str,
    auto: &'static str, usual: &'static str, euer: &'static str, bwa: &'static str,
) -> Acc {
    Acc { key, name, skr03, skr04, kind, auto, usual, euer, bwa, form: "" }
}

/// Konto in einem Land mit nur einem Kontenrahmen
#[allow(clippy::too_many_arguments)]
pub(crate) const fn k(
    key: &'static str, no: &'static str, name: &'static str, kind: &'static str,
    auto: &'static str, usual: &'static str, zeile: &'static str, bwa: &'static str,
) -> Acc {
    a(key, no, no, name, kind, auto, usual, zeile, bwa)
}

impl Acc {
    pub(crate) const fn nur(mut self, form: &'static str) -> Acc {
        self.form = form;
        self
    }
}

pub const ACCOUNTS: &[Acc] = &[
    // Anlagevermögen
    a("software_anlage", "0027", "0135", "EDV-Software (Anlagevermögen)", "aktiv", "", "VST19", "", ""),
    a("pkw", "0320", "0520", "Pkw", "aktiv", "", "VST19", "", ""),
    a("bga", "0410", "0635", "Geschäftsausstattung", "aktiv", "", "VST19", "", ""),
    a("bueroeinrichtung", "0420", "0650", "Büroeinrichtung und EDV-Geräte", "aktiv", "", "VST19", "", ""),
    a("gwg", "0480", "0670", "Geringwertige Wirtschaftsgüter", "aktiv", "", "VST19", "", ""),
    // Umlaufvermögen
    a("kasse", "1000", "1600", "Kasse", "aktiv", "", "OHNE", "", ""),
    a("bank", "1200", "1800", "Bank", "aktiv", "", "OHNE", "", ""),
    a("bank2", "1210", "1810", "Bank 2", "aktiv", "", "OHNE", "", ""),
    a("bank3", "1220", "1820", "Bank 3", "aktiv", "", "OHNE", "", ""),
    a("transit", "1360", "1460", "Geldtransit", "aktiv", "", "OHNE", "", ""),
    a("forderungen", "1400", "1200", "Forderungen aus Lieferungen und Leistungen", "aktiv", "", "OHNE", "", ""),
    a("kaution", "1525", "1350", "Kautionen", "aktiv", "", "OHNE", "", ""),
    a("durchlaufend", "1590", "1370", "Durchlaufende Posten", "aktiv", "", "OHNE", "", ""),
    // Steuerkonten
    a("vst7", "1571", "1401", "Abziehbare Vorsteuer 7 %", "steuer", "", "OHNE", "A_VST", ""),
    a("vst19", "1576", "1406", "Abziehbare Vorsteuer 19 %", "steuer", "", "OHNE", "A_VST", ""),
    a("vstige7", "1572", "1402", "Vorsteuer innergem. Erwerb 7 %", "steuer", "", "OHNE", "", ""),
    a("vstige19", "1574", "1404", "Vorsteuer innergem. Erwerb 19 %", "steuer", "", "OHNE", "", ""),
    a("vst13b", "1577", "1407", "Vorsteuer nach § 13b UStG 19 %", "steuer", "", "OHNE", "", ""),
    a("ust7", "1771", "3801", "Umsatzsteuer 7 %", "steuer", "", "OHNE", "E_UST", ""),
    a("ust19", "1776", "3806", "Umsatzsteuer 19 %", "steuer", "", "OHNE", "E_UST", ""),
    a("ustige7", "1772", "3802", "Umsatzsteuer innergem. Erwerb 7 %", "steuer", "", "OHNE", "", ""),
    a("ustige19", "1774", "3804", "Umsatzsteuer innergem. Erwerb 19 %", "steuer", "", "OHNE", "", ""),
    a("ust13b", "1787", "3837", "Umsatzsteuer nach § 13b UStG 19 %", "steuer", "", "OHNE", "", ""),
    a("ustva", "1780", "3820", "Umsatzsteuer-Vorauszahlungen", "steuer", "", "OHNE", "A_USTZ", ""),
    a("ustvj", "1790", "3841", "Umsatzsteuer Vorjahr", "steuer", "", "OHNE", "A_USTZ", ""),
    // Verbindlichkeiten
    a("verbindlichkeiten", "1600", "3300", "Verbindlichkeiten aus Lieferungen und Leistungen", "passiv", "", "OHNE", "", ""),
    a("kreditkarte", "1730", "3610", "Kreditkartenabrechnung", "passiv", "", "OHNE", "", ""),
    a("darlehen", "0630", "3150", "Verbindlichkeiten gegenüber Kreditinstituten", "passiv", "", "OHNE", "", ""),
    a("lohnverb", "1740", "3720", "Verbindlichkeiten aus Lohn und Gehalt", "passiv", "", "OHNE", "", ""),
    a("lohnsteuer", "1741", "3730", "Verbindlichkeiten aus Lohn- und Kirchensteuer", "passiv", "", "OHNE", "", ""),
    a("sozialverb", "1742", "3740", "Verbindlichkeiten soziale Sicherheit", "passiv", "", "OHNE", "", ""),
    // Eigenkapital und Vorträge
    a("privatentnahme", "1800", "2100", "Privatentnahmen", "eigen", "", "OHNE", "", ""),
    a("privatsteuern", "1810", "2150", "Privatsteuern", "eigen", "", "OHNE", "", ""),
    a("privateinlage", "1890", "2180", "Privateinlagen", "eigen", "", "OHNE", "", ""),
    a("vortrag", "9000", "9000", "Saldenvorträge Sachkonten", "eigen", "", "OHNE", "", ""),
    // Erträge
    a("erloese_frei", "8100", "4100", "Steuerfreie Umsätze § 4 Nr. 8 ff. UStG", "ertrag", "FREI", "FREI", "E_FREI", "umsatz"),
    a("erloese_export", "8120", "4120", "Steuerfreie Ausfuhrlieferungen", "ertrag", "EXPORT", "EXPORT", "E_FREI", "umsatz"),
    a("erloese_igl", "8125", "4125", "Steuerfreie innergemeinschaftliche Lieferungen", "ertrag", "IGL", "IGL", "E_FREI", "umsatz"),
    a("erloese_klein", "8192", "4184", "Erlöse als Kleinunternehmer § 19 UStG", "ertrag", "", "OHNE", "E_KLEIN", "umsatz"),
    a("erloese", "8200", "4200", "Erlöse", "ertrag", "", "UST19", "E_STPFL", "umsatz"),
    a("erloese7", "8300", "4300", "Erlöse 7 % USt", "ertrag", "UST7", "UST7", "E_STPFL", "umsatz"),
    a("erloese_eudl", "8336", "4336", "Leistungen an EU-Unternehmen (§ 18b UStG)", "ertrag", "EUDL", "EUDL", "E_FREI", "umsatz"),
    a("erloese_dl", "8338", "4338", "Im Drittland steuerbare Leistungen", "ertrag", "NSTB", "NSTB", "E_FREI", "umsatz"),
    a("erloese19", "8400", "4400", "Erlöse 19 % USt", "ertrag", "UST19", "UST19", "E_STPFL", "umsatz"),
    a("skonto_gewaehrt7", "8731", "4731", "Gewährte Skonti 7 % USt", "ertrag", "UST7", "UST7", "E_STPFL", "umsatz"),
    a("skonto_gewaehrt19", "8736", "4736", "Gewährte Skonti 19 % USt", "ertrag", "UST19", "UST19", "E_STPFL", "umsatz"),
    a("skonto_gewaehrt0", "8730", "4730", "Gewährte Skonti", "ertrag", "", "OHNE", "E_FREI", "umsatz"),
    a("zinsertrag", "2650", "7100", "Sonstige Zinsen und ähnliche Erträge", "ertrag", "", "OHNE", "E_FREI", "zinsertrag"),
    a("sonst_ertrag", "2700", "4830", "Sonstige betriebliche Erträge", "ertrag", "", "OHNE", "E_FREI", "sonst_ertrag"),
    // Wareneinsatz und Fremdleistungen
    a("wareneingang7", "3300", "5300", "Wareneingang 7 % Vorsteuer", "aufwand", "VST7", "VST7", "A_WARE", "material"),
    a("wareneingang19", "3400", "5400", "Wareneingang 19 % Vorsteuer", "aufwand", "VST19", "VST19", "A_WARE", "material"),
    a("wareneingang", "3200", "5200", "Wareneingang", "aufwand", "", "OHNE", "A_WARE", "material"),
    a("fremdleistung", "3100", "5900", "Fremdleistungen", "aufwand", "", "VST19", "A_FREMD", "material"),
    a("leistung_eu", "3123", "5923", "Leistungen von EU-Unternehmen § 13b 19 %", "aufwand", "RCEU19", "RCEU19", "A_FREMD", "material"),
    a("leistung_dl", "3125", "5925", "Leistungen aus dem Drittland § 13b 19 %", "aufwand", "RCDL19", "RCDL19", "A_FREMD", "material"),
    a("igerwerb19", "3425", "5425", "Innergemeinschaftlicher Erwerb 19 %", "aufwand", "IGE19", "IGE19", "A_WARE", "material"),
    // Dieselben Vorgänge ohne Vorsteuerabzug, Nummern nach DATEV-Kontenrahmen 2026
    a("leistung_eu_ohne", "3143", "5943", "Leistungen von EU-Unternehmen § 13b 19 %, ohne Vorsteuer", "aufwand", "RCEU19X", "RCEU19X", "A_FREMD", "material"),
    a("leistung_dl_ohne", "3145", "5945", "Leistungen aus dem Drittland § 13b 19 %, ohne Vorsteuer", "aufwand", "RCDL19X", "RCDL19X", "A_FREMD", "material"),
    a("igerwerb19_ohne", "3435", "5435", "Innergemeinschaftlicher Erwerb 19 %, ohne Vorsteuer", "aufwand", "IGE19X", "IGE19X", "A_WARE", "material"),
    a("igerwerb7_ohne", "3430", "5430", "Innergemeinschaftlicher Erwerb 7 %, ohne Vorsteuer", "aufwand", "IGE7X", "IGE7X", "A_WARE", "material"),
    a("skonto_erhalten7", "3731", "5731", "Erhaltene Skonti 7 % Vorsteuer", "aufwand", "VST7", "VST7", "A_WARE", "material"),
    a("skonto_erhalten19", "3736", "5736", "Erhaltene Skonti 19 % Vorsteuer", "aufwand", "VST19", "VST19", "A_WARE", "material"),
    a("skonto_erhalten0", "3730", "5730", "Erhaltene Skonti", "aufwand", "", "OHNE", "A_WARE", "material"),
    a("bezugskosten", "3800", "5800", "Bezugsnebenkosten", "aufwand", "", "VST19", "A_WARE", "material"),
    // Personal
    a("loehne", "4110", "6010", "Löhne", "aufwand", "", "OHNE", "A_PERS", "personal"),
    a("gehaelter", "4120", "6020", "Gehälter", "aufwand", "", "OHNE", "A_PERS", "personal"),
    a("sozial", "4130", "6110", "Gesetzliche soziale Aufwendungen", "aufwand", "", "OHNE", "A_PERS", "personal"),
    a("bg", "4138", "6120", "Beiträge zur Berufsgenossenschaft", "aufwand", "", "OHNE", "A_PERS", "personal"),
    a("aushilfe", "4190", "6030", "Aushilfslöhne", "aufwand", "", "OHNE", "A_PERS", "personal"),
    // Raumkosten
    a("raumkosten", "4200", "6305", "Raumkosten", "aufwand", "", "VST19", "A_RAUM", "raum"),
    a("miete", "4210", "6310", "Miete, unbewegliche Wirtschaftsgüter", "aufwand", "", "OHNE", "A_RAUM", "raum"),
    a("heizung", "4230", "6320", "Heizung", "aufwand", "", "VST19", "A_RAUM", "raum"),
    a("strom", "4240", "6325", "Gas, Strom, Wasser", "aufwand", "", "VST19", "A_RAUM", "raum"),
    a("reinigung", "4250", "6330", "Reinigung", "aufwand", "", "VST19", "A_RAUM", "raum"),
    a("instandhaltung_raum", "4260", "6335", "Instandhaltung betrieblicher Räume", "aufwand", "", "VST19", "A_RAUM", "raum"),
    // Steuern, Versicherungen, Beiträge
    a("gewerbesteuer", "4320", "7610", "Gewerbesteuer", "aufwand", "", "OHNE", "A_NABZ", "ertragsteuer"),
    a("kfzsteuer", "4510", "7685", "Kfz-Steuer", "aufwand", "", "OHNE", "A_KFZ", "steuern"),
    a("versicherung", "4360", "6400", "Versicherungen", "aufwand", "", "OHNE", "A_VERS", "versicherung"),
    a("beitraege", "4380", "6420", "Beiträge", "aufwand", "", "OHNE", "A_VERS", "versicherung"),
    a("abgaben", "4390", "6430", "Sonstige Abgaben", "aufwand", "", "OHNE", "A_VERS", "versicherung"),
    // Kfz
    a("kfz_versicherung", "4520", "6520", "Kfz-Versicherungen", "aufwand", "", "OHNE", "A_KFZ", "kfz"),
    a("kfz_betrieb", "4530", "6530", "Laufende Kfz-Betriebskosten", "aufwand", "", "VST19", "A_KFZ", "kfz"),
    a("kfz_reparatur", "4540", "6540", "Kfz-Reparaturen", "aufwand", "", "VST19", "A_KFZ", "kfz"),
    a("kfz_leasing", "4570", "6560", "Mietleasing Kfz", "aufwand", "", "VST19", "A_KFZ", "kfz"),
    a("kfz_sonst", "4580", "6570", "Sonstige Kfz-Kosten", "aufwand", "", "VST19", "A_KFZ", "kfz"),
    // Werbung und Reise
    a("werbung", "4600", "6600", "Werbekosten", "aufwand", "", "VST19", "A_WERB", "werbung"),
    a("geschenke", "4630", "6610", "Geschenke abzugsfähig", "aufwand", "", "VST19", "A_WERB", "werbung"),
    a("geschenke_nabz", "4635", "6620", "Geschenke nicht abzugsfähig", "aufwand", "", "OHNE", "A_NABZ", "werbung"),
    a("bewirtung", "4650", "6640", "Bewirtungskosten (70 % abziehbar)", "aufwand", "", "VST19", "A_BEWIRT", "werbung"),
    a("bewirtung_nabz", "4654", "6644", "Bewirtungskosten nicht abziehbar (30 %)", "aufwand", "", "VST19", "A_NABZ", "werbung"),
    a("aufmerksamkeiten", "4653", "6643", "Aufmerksamkeiten", "aufwand", "", "VST7", "A_SONST", "werbung"),
    a("reise_an", "4660", "6650", "Reisekosten Arbeitnehmer", "aufwand", "", "VST19", "A_REISE", "werbung"),
    a("reise_fahrt", "4673", "6673", "Reisekosten Unternehmer, Fahrtkosten", "aufwand", "", "VST7", "A_REISE", "werbung"),
    a("reise_verpflegung", "4674", "6674", "Reisekosten Unternehmer, Verpflegung", "aufwand", "", "OHNE", "A_REISE", "werbung"),
    a("reise_hotel", "4676", "6680", "Reisekosten Unternehmer, Übernachtung", "aufwand", "", "VST7", "A_REISE", "werbung"),
    a("versand", "4730", "6740", "Ausgangsfrachten", "aufwand", "", "VST19", "A_SONST", "warenabgabe"),
    // Abschreibung
    a("afa_immateriell", "4822", "6200", "Abschreibungen auf immaterielle Vermögensgegenstände", "aufwand", "", "OHNE", "A_AFA", "afa"),
    a("afa", "4830", "6220", "Abschreibungen auf Sachanlagen", "aufwand", "", "OHNE", "A_AFA", "afa"),
    a("gwg_sofort", "4855", "6260", "Sofortabschreibung geringwertiger Wirtschaftsgüter", "aufwand", "", "VST19", "A_GWG", "afa"),
    // Übrige Kosten
    a("wartung_edv", "4806", "6495", "Wartungskosten für Hard- und Software", "aufwand", "", "VST19", "A_SOFT", "reparatur"),
    a("sonstige", "4900", "6300", "Sonstige betriebliche Aufwendungen", "aufwand", "", "VST19", "A_SONST", "sonst"),
    a("porto", "4910", "6800", "Porto", "aufwand", "", "OHNE", "A_BUERO", "sonst"),
    a("telefon", "4920", "6805", "Telefon", "aufwand", "", "VST19", "A_TEL", "sonst"),
    a("internet", "4925", "6810", "Internetkosten", "aufwand", "", "VST19", "A_TEL", "sonst"),
    a("buerobedarf", "4930", "6815", "Bürobedarf", "aufwand", "", "VST19", "A_BUERO", "sonst"),
    a("buecher", "4940", "6820", "Zeitschriften, Bücher", "aufwand", "", "VST7", "A_FORT", "sonst"),
    a("fortbildung", "4945", "6821", "Fortbildungskosten", "aufwand", "", "VST19", "A_FORT", "sonst"),
    a("beratung", "4950", "6825", "Rechts- und Beratungskosten", "aufwand", "", "VST19", "A_BERAT", "sonst"),
    a("buchfuehrung", "4955", "6830", "Buchführungskosten", "aufwand", "", "VST19", "A_BERAT", "sonst"),
    a("abschluss", "4957", "6827", "Abschluss- und Prüfungskosten", "aufwand", "", "VST19", "A_BERAT", "sonst"),
    a("mieten_geraete", "4960", "6835", "Mieten für Einrichtungen", "aufwand", "", "VST19", "A_MIETE", "sonst"),
    a("lizenzen", "4964", "6837", "Lizenzen und befristete Softwarenutzung", "aufwand", "", "VST19", "A_SOFT", "sonst"),
    a("bankgebuehren", "4970", "6855", "Nebenkosten des Geldverkehrs", "aufwand", "", "OHNE", "A_SONST", "sonst"),
    a("betriebsbedarf", "4980", "6850", "Sonstiger Betriebsbedarf", "aufwand", "", "VST19", "A_SONST", "sonst"),
    a("werkzeug", "4985", "6845", "Werkzeuge und Kleingeräte", "aufwand", "", "VST19", "A_SONST", "sonst"),
    a("zinsen", "2100", "7300", "Zinsen und ähnliche Aufwendungen", "aufwand", "", "OHNE", "A_ZINS", "zinsaufwand"),
];

/// Das Konto, das einen Steuerschlüssel fest mitbringt
pub fn by_auto(code: &str) -> Option<&'static Acc> {
    crate::land::ALLE.iter().flat_map(|l| l.regeln().konten).find(|a| !code.is_empty() && a.auto == code)
}

/// Konto für denselben Vorgang ohne Vorsteuerabzug und zurück
const WITHOUT: &[(&str, &str)] = &[
    ("leistung_eu", "leistung_eu_ohne"), ("leistung_dl", "leistung_dl_ohne"), ("igerwerb19", "igerwerb19_ohne"), ("wareneingang19", "wareneingang"), ("wareneingang7", "wareneingang"),
];

pub fn without_deduction(key: &str) -> &str {
    WITHOUT.iter().find(|p| p.0 == key).map_or(key, |p| p.1)
}

pub fn with_deduction(key: &str) -> &str {
    WITHOUT.iter().find(|p| p.1 == key && p.1 != "wareneingang").map_or(key, |p| p.0)
}

/// Gehört der Schlüssel zu einem Bankkonto? Die ersten drei stehen im Kontenrahmen, „bank4“ und alle weiteren entstehen mit dem Bankkonto.
pub fn ist_bank(key: &str) -> bool {
    key.strip_prefix("bank").is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
}

/// Nummer zu einem Schlüssel. Der Kontenrahmen bestimmt das Land.
pub fn no(chart: &str, key: &str) -> &'static str {
    Land::vom_rahmen(chart).konto(chart, key, "E").unwrap_or_else(|| panic!("Konto-Schlüssel fehlt: {key}"))
}

/// Zeilen der Einnahmenüberschussrechnung in Anzeigereihenfolge.
pub const EUER: &[(&str, &str)] = &[
    ("E_KLEIN", "Einnahmen als Kleinunternehmer"),
    ("E_STPFL", "Umsatzsteuerpflichtige Einnahmen"),
    ("E_FREI", "Steuerfreie und nicht steuerbare Einnahmen"),
    ("E_UST", "Vereinnahmte Umsatzsteuer"),
    ("E_ERST", "Vom Finanzamt erstattete Umsatzsteuer"),
    ("A_WARE", "Waren, Roh- und Hilfsstoffe"),
    ("A_FREMD", "Bezogene Fremdleistungen"),
    ("A_PERS", "Personalkosten"),
    ("A_AFA", "Abschreibungen (AfA)"),
    ("A_GWG", "Geringwertige Wirtschaftsgüter"),
    ("A_RAUM", "Raumkosten"),
    ("A_KFZ", "Fahrzeugkosten"),
    ("A_REISE", "Reisekosten"),
    ("A_BEWIRT", "Bewirtung, abziehbarer Anteil"),
    ("A_WERB", "Werbung und Geschenke"),
    ("A_TEL", "Telefon und Internet"),
    ("A_SOFT", "Software, Lizenzen, EDV-Wartung"),
    ("A_BUERO", "Bürobedarf und Porto"),
    ("A_FORT", "Fortbildung und Fachliteratur"),
    ("A_BERAT", "Rechts-, Steuerberatung, Buchführung"),
    ("A_VERS", "Versicherungen, Beiträge, Abgaben"),
    ("A_MIETE", "Miete und Leasing beweglicher Güter"),
    ("A_ZINS", "Zinsen"),
    ("A_SONST", "Übrige Betriebsausgaben"),
    ("A_VST", "Gezahlte Vorsteuer"),
    ("A_USTZ", "An das Finanzamt gezahlte Umsatzsteuer"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn kontenrahmen_ohne_dubletten_und_mit_gueltigen_schluesseln() {
        for f in [|a: &Acc| a.skr03, |a: &Acc| a.skr04, |a: &Acc| a.key] {
            let set: HashSet<_> = ACCOUNTS.iter().map(f).collect();
            assert_eq!(set.len(), ACCOUNTS.len());
        }
        for a in ACCOUNTS {
            assert!(a.auto.is_empty() || crate::tax::get(a.auto).is_some(), "{}", a.key);
            assert!(crate::tax::get(a.usual).is_some(), "{}", a.key);
            assert!(a.euer.is_empty() || a.euer == "A_NABZ" || EUER.iter().any(|e| e.0 == a.euer), "{}", a.key);
            assert_eq!(a.skr03.len(), 4);
            assert_eq!(a.skr04.len(), 4);
        }
        for t in crate::tax::TAX_CODES {
            for k in [t.in_key, t.out_key] {
                if !k.is_empty() {
                    no("SKR03", k);
                }
            }
        }
    }
}
