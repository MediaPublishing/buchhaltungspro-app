//! Alles, was vom Buchhaltungsland einer Firma abhängt, steht hier und in den drei Dateien daneben.
//! Der übrige Code fragt `co.regeln()` und vergleicht das Land nicht selbst. Die Oberfläche bekommt dieselben Angaben über `json`.
//!
//! Die Werte für Österreich und die Schweiz stammen aus reference/laender/oesterreich.md und schweiz.md, Stand 28.12.2026.
//! Dort steht zu jedem Wert die amtliche Seite. Eine Kanzlei hat sie nicht geprüft.
use crate::{
    chart::Acc,
    db::{Company, Res},
    money::{self, Cents, Satz},
    reports::Report,
    tax::{Kind, TaxCode},
};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value};

mod at;
mod ch;
mod de;
pub mod kalender;
pub mod rechnung;
pub mod uid;
pub use ch::{BEZUG_GRENZE, SALDO_STEUER, VEREINFACHT};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Land {
    #[default]
    De,
    At,
    Ch,
}

pub const ALLE: [Land; 3] = [Land::De, Land::At, Land::Ch];

/// Steht bei jeder Firma in Österreich und der Schweiz an den Auswertungen
const HINWEIS: &str = "Für Österreich und die Schweiz ist das die erste Fassung. Lass deine Steuerberatung oder deinen Treuhänder die erste Abrechnung ansehen. Die Regeln stammen überwiegend aus amtlichen Quellen, eine Kanzlei hat sie nicht geprüft.";

/// Eine Auswertung des Landes. `bauen` bekommt den Zeitraum.
pub struct Bericht {
    pub id: &'static str,
    /// Reiter in der Oberfläche
    pub reiter: &'static str,
    /// Voller Name in der Liste der PDF-Dateien
    pub titel: &'static str,
    pub bauen: fn(&Connection, &Company, &str, &str) -> Res<Report>,
}

/// Wörter, die in Sätzen des Programms je Land anders heißen
#[derive(Serialize)]
pub struct Worte {
    pub steuer: &'static str,
    pub steuer_kurz: &'static str,
    /// Umsatzsteuernummer der Firma und ein Muster dafür
    pub uid: &'static str,
    pub uid_muster: &'static str,
    /// Leer, wenn es im Land keine eigene Steuernummer für Rechnungen gibt
    pub steuernummer: &'static str,
    pub meldung: &'static str,
    pub meldung_kurz: &'static str,
    pub kennzahl: &'static str,
    pub amt: &'static str,
    pub an_amt: &'static str,
    pub vom_amt: &'static str,
    pub dem_amt: &'static str,
    pub berater: &'static str,
    pub mit_berater: &'static str,
    /// „für deine Steuerberatung“
    pub den_berater: &'static str,
    pub kasse: &'static str,
    /// Wo die Werte der Steuermeldung eingetragen werden
    pub wohin: &'static str,
    /// Bezeichnung für Steuer, die der Empfänger einer Auslandsleistung schuldet
    pub empfaengersteuer: &'static str,
    pub anlage_klein: &'static str,
    pub kassenbuch: &'static str,
    /// Zugang des Amtes, in den der Nutzer die Werte überträgt
    pub portal: &'static str,
    pub ergebnis: &'static str,
    /// Name des Feldes mit dem Grund der Steuerbefreiung, leer ohne solche Befreiungen
    pub befreiung: &'static str,
}

/// Sätze für Einstieg, Einstellungen und Fußzeilen. Leer heißt: Die Oberfläche lässt die Stelle weg.
#[derive(Serialize)]
pub struct Texte {
    /// Frage nach dem Steuerstatus und Hilfe zu „Weiß ich nicht“
    pub steuer_frage: &'static str,
    pub steuer_hilfe: &'static [&'static str],
    /// Frage nach dem Zeitraum der Meldung
    pub melde_frage: &'static str,
    pub melde_text: &'static str,
    pub melde_hilfe: &'static [&'static str],
    /// Statt der beiden Methoden nur ein Häkchen für die zweite: Titel und Erklärung
    pub haken: Option<(&'static str, &'static str)>,
    /// Hinweis zu Rechtsformen, die so beginnen
    pub formen: &'static [(&'static str, &'static str)],
    pub iban: &'static str,
    /// Steuerstatus in den Einstellungen. Der Eintrag „befreit“ steht vor jedem einzelnen Grund.
    pub status: &'static [(&'static str, &'static str)],
    /// Feld für die Ziffer der Befreiung, wo der Nutzer sie selbst einträgt
    pub ziffer: &'static str,
    pub ziffer_hilfe: &'static str,
    pub ohne_abzug: &'static str,
    /// Kurz auf der Übersicht, wenn keine Steuer anfällt: Status und Text
    pub keine_steuer: &'static [(&'static str, &'static str)],
    pub schutz: &'static str,
    pub aufbewahrung: &'static str,
    pub datenschutz: &'static str,
    pub speicherort: &'static str,
    pub kasse_leer: &'static str,
    pub kasse_fuss: &'static str,
    /// Wofür die Rücklage auf den Gewinn dient: Einzelunternehmen, Kapitalgesellschaft
    pub ruecklage: [&'static str; 2],
    pub anlagen_fuss: &'static str,
    pub nutzungsdauer: &'static str,
    /// Zusatz zum Gewinn auf der Übersicht: Einzelunternehmen, Kapitalgesellschaft
    pub gewinn: [&'static str; 2],
}

pub struct Grenzen {
    /// Bis zu diesem Betrag ist ein Gerät sofort abschreibbar. Ohne Wert gibt es keine gesetzliche Grenze.
    pub gwg: Option<Cents>,
    /// Zählt der Nettobetrag auch dann, wenn die Vorsteuer nicht abziehbar ist?
    pub gwg_netto: bool,
    /// Darunter läuft ein Gerät ohne Anlagenverzeichnis als Kleingerät
    pub kleingeraet: Option<Cents>,
    /// Bis hierher genügt eine vereinfachte Rechnung
    pub kleinbetrag: Cents,
    /// Anteil der Bewirtung, der den Gewinn mindert, in Prozent. 100 heißt: Das Land teilt sie nicht auf.
    pub bewirtung: i64,
    /// Umsatz im Jahr, ab dem die App etwas sagt, mit dem Satz dazu. Gilt für den Status in der ersten Spalte.
    pub umsatz: &'static [(&'static str, Cents, &'static str)],
}

/// Eine wählbare Antwort: Kennung, Anzeige und Erklärung
pub type Wahl = (&'static str, &'static str, &'static str);
/// Kontoschlüssel und Wörter auf dem Beleg, die darauf hindeuten
pub type Woerter = (&'static str, &'static [&'static str]);
/// Kontoschlüssel, Erklärung und Wörter im Verwendungszweck
pub type Bankwoerter = (&'static str, &'static str, &'static [&'static str]);

pub struct Regeln {
    pub land: Land,
    pub id: &'static str,
    pub name: &'static str,
    /// „in Deutschland“, „in Österreich“, „in der Schweiz“
    pub ort: &'static str,
    pub waehrung: &'static str,
    pub zeichen: &'static str,
    /// Steht das Währungszeichen vor dem Betrag?
    pub vorn: bool,
    pub tausend: char,
    pub komma: char,
    /// Kontenrahmen: Kennung, wie sie bei der Firma steht, und Name. Der erste ist die Vorgabe.
    pub rahmen: &'static [(&'static str, &'static str)],
    /// Nummern für das vierte und jedes weitere Bankkonto: Kontenrahmen, erste und letzte Nummer, Abstand.
    /// Das Sachkonto entsteht erst mit dem Bankkonto, siehe matching::weiteres_konto.
    pub banken: &'static [(&'static str, i64, i64, i64)],
    pub konten: &'static [Acc],
    /// Kontoschlüssel, die es im Land nicht als eigenes Konto gibt, und das Konto, das dafür dient
    pub ersatz: &'static [(&'static str, &'static str)],
    pub steuer: &'static [TaxCode],
    pub paare: &'static [(&'static str, &'static str)],
    /// Sätze, die ein Beleg ausweisen kann. Welcher an einem Tag gilt, steht bei den Schlüsseln.
    pub saetze: &'static [i64],
    /// Frühere Sätze ohne eigenen Schlüssel. Die Texterkennung liest sie, gebucht wird ohne Steuer.
    pub saetze_frueher: &'static [i64],
    /// Weitere Beschriftungen des Rechnungsbetrags mit ihrer Sicherheit und Wörter, die eine Summe ohne Steuer verraten
    pub summen: &'static [(&'static str, u8)],
    pub summen_netto: &'static [&'static str],
    /// Hinweis, wenn ein ausländischer Lieferant keine Steuer ausweist
    pub auslandshinweis: &'static str,
    /// Leistung aus dem Ausland, für die der Empfänger die Steuer schuldet: aus der EU, aus einem Drittland
    pub ausland: [&'static str; 2],
    /// Schlüssel für Einnahmen als Kleinunternehmer und für befreite Einnahmen
    pub klein: &'static str,
    pub befreit: &'static str,
    /// Steuerstatus zur Auswahl
    pub status: &'static [Wahl],
    /// Befreiungen mit fester Nummer. Leer, wenn der Nutzer die Nummer selbst einträgt oder es den Fall nicht gibt.
    pub befreiungen: &'static [(&'static str, &'static str, &'static str)],
    pub methoden: &'static [Wahl],
    pub perioden: &'static [(&'static str, &'static str)],
    /// Vorgaben für eine neue Firma
    pub vorgabe_methode: &'static str,
    pub vorgabe_periode: &'static str,
    pub formen: &'static [(&'static str, &'static str)],
    pub berichte: &'static [Bericht],
    /// Kennungen der Auswertungen für Umsatzsteuer und Ergebnis
    pub steuerbericht: &'static str,
    pub ergebnisbericht: &'static str,
    pub funktionen: &'static [&'static str],
    /// Wörter, die es nur im Land gibt. Sie gelten vor den gemeinsamen.
    pub woerter: &'static [Woerter],
    pub bankwoerter: &'static [Bankwoerter],
    /// Konten, auf denen die Vorsteuer im Normalfall nicht abziehbar ist, mit dem Hinweis dazu
    pub ohne_vorsteuer: (&'static [&'static str], &'static str),
    /// Anlagekonten und die Nutzungsdauer in Monaten, die die App zuerst vorschlägt. Ändern lässt sie sich im Verzeichnis.
    pub anlagen: &'static [(&'static str, i64)],
    pub anlagen_hinweis: &'static str,
    /// Abschreibung nach Halbjahren statt nach Monaten
    pub halbjahr: bool,
    /// Prüfziffer österreichischer und Schweizer Nummern beim Speichern verlangen
    pub uid_pruefen: bool,
    pub grenzen: Grenzen,
    pub rechnung: rechnung::Rechnung,
    pub worte: Worte,
    pub texte: Texte,
    /// Münzen und Scheine für die Zählung, in der kleinsten Einheit
    pub geldstuecke: &'static [i64],
    /// Der kleinste Schein
    pub schein_ab: i64,
    pub kleingeld: &'static str,
    /// Feste Hinweise im Kassenbuch, nicht wegklickbar
    pub kasse: &'static [&'static str],
    /// Hinweis zur ersten Fassung
    pub hinweis: &'static str,
    /// Fälligkeit der Umsatzsteuermeldung zum letzten Tag des Zeitraums
    pub frist: fn(&str) -> String,
    /// Fälligkeit der Zusammenfassenden Meldung, wo es sie gibt
    pub frist_zm: Option<fn(&str) -> String>,
}

/// Funktionen, die es nur in manchen Ländern gibt, und wie sie in einer Absage heißen
const FUNKTIONEN: &[(&str, &str)] = &[
    ("datev", "Der DATEV-Export"), ("rechnungen", "Rechnungen schreiben"), ("xrechnung", "E-Rechnungen ausgeben"), ("sepa", "Zahlungsdateien"), ("giro", "GiroCodes"),
    ("beispiele", "Die Beispielfirma"), ("steuersaetze_saldo", "Saldosteuersätze"), ("qrrechnung", "Die QR-Rechnung"), ("buchungsliste", "Die Buchungen als Tabelle"),
];

/// „aus Österreich“, „aus der Schweiz“ oder „aus dem Ausland (FR)“
pub fn aus_land(id: &str) -> String {
    match Land::von(id) {
        Some(l) => l.regeln().ort.replacen("in", "aus", 1),
        None => format!("aus dem Ausland ({id})"),
    }
}

impl Land {
    /// Kennung in der Datenbank
    pub fn von(id: &str) -> Option<Land> {
        ALLE.into_iter().find(|l| l.id() == id)
    }
    pub fn id(self) -> &'static str {
        self.regeln().id
    }
    /// Region aus den Einstellungen des Betriebssystems. Alles außer Österreich und der Schweiz ergibt Deutschland.
    pub fn aus_region(region: &str) -> Land {
        let r = region.trim();
        ALLE.into_iter().find(|l| r.eq_ignore_ascii_case(l.id())).unwrap_or(Land::De)
    }
    pub fn vom_rahmen(chart: &str) -> Land {
        ALLE.into_iter().find(|l| l.regeln().rahmen.iter().any(|r| r.0 == chart)).unwrap_or(Land::De)
    }
    pub fn regeln(self) -> &'static Regeln {
        match self {
            Land::De => &de::REGELN,
            Land::At => &at::REGELN,
            Land::Ch => &ch::REGELN,
        }
    }

    /// Betrag ohne Währung, in der Schreibweise des Landes
    pub fn zahl(self, c: Cents) -> String {
        let r = self.regeln();
        money::schreiben(c, r.tausend, r.komma)
    }
    /// Betrag mit Währung: „1.234,50 €“ oder „CHF 1’234.50“
    pub fn geld(self, c: Cents) -> String {
        let r = self.regeln();
        if r.vorn { format!("{} {}", r.zeichen, self.zahl(c)) } else { format!("{} {}", self.zahl(c), r.zeichen) }
    }

    /// Betrag, wie er bar über den Tisch geht. Fehlen kleine Münzen, wird auf die kleinste gerundet.
    pub fn bar(self, c: Cents) -> Cents {
        if self.regeln().geldstuecke.last() == Some(&5) { money::auf_fuenf_rappen(c) } else { c }
    }
    /// Runde Grenze im Satz: „800 €“ oder „CHF 1’000“
    pub fn rund(self, c: Cents) -> String {
        self.geld(c).replacen(&format!("{}00", self.regeln().komma), "", 1)
    }

    /// Ein Schlüssel dieses Landes. Schlüssel anderer Länder lehnt die App überall ab.
    pub fn schluessel(self, code: &str) -> Res<&'static TaxCode> {
        self.regeln().steuer.iter().find(|t| t.code == code).ok_or_else(|| match crate::tax::get(code) {
            Some(t) => format!("Den Steuerschlüssel „{}“ gibt es für Firmen {} nicht.", t.label, self.regeln().ort),
            None => format!("Unbekannter Steuerschlüssel „{code}“."),
        })
    }
    /// Der Satz muss am Tag der Leistung hinterlegt sein. Sonst rät die App nicht.
    pub fn pruefe_datum(self, code: &str, tag: &str) -> Res<()> {
        let t = self.schluessel(code)?;
        if t.gueltig(tag) {
            return Ok(());
        }
        let zeit = match (t.ab, t.bis) {
            (ab, "") => format!("ab dem {}", crate::db::de(ab)),
            ("", bis) => format!("bis zum {}", crate::db::de(bis)),
            (ab, bis) => format!("vom {} bis zum {}", crate::db::de(ab), crate::db::de(bis)),
        };
        Err(format!("„{}“ ist nur {zeit} hinterlegt. Der Beleg hat das Datum {}. Prüfe Datum und Steuersatz. Maßgeblich ist das Leistungsdatum, sonst das Belegdatum.", t.label, crate::db::de(tag)))
    }
    /// Derselbe Vorgang mit dem Schlüssel, der an diesem Tag gilt. Hat sich nur der Satz einer Rechnung geändert, entscheidet der Beleg, nicht die App.
    pub fn am_tag(self, code: &str, tag: &str) -> &'static str {
        let Ok(t) = self.schluessel(code) else { return "OHNE" };
        if t.gueltig(tag) {
            return t.code;
        }
        let gleich = |x: &&TaxCode| x.kind == t.kind && x.in_key == t.in_key && x.out_key == t.out_key && x.gueltig(tag) && !x.ab.is_empty();
        if matches!(t.kind, Kind::Input | Kind::Output) { "OHNE" } else { self.regeln().steuer.iter().find(gleich).map_or("OHNE", |x| x.code) }
    }
    fn normal(self, kind: Kind, satz: Satz, tag: &str) -> Option<&'static TaxCode> {
        self.regeln().steuer.iter().find(|t| t.kind == kind && t.rate == satz && satz != Satz::NULL && t.gueltig(tag))
    }
    /// Vorsteuerschlüssel zu einem ausgewiesenen Satz. „OHNE“, wenn der Satz an diesem Tag nicht hinterlegt ist.
    pub fn vorsteuer(self, satz: Satz, tag: &str) -> &'static str {
        self.normal(Kind::Input, satz, tag).map_or("OHNE", |t| t.code)
    }
    pub fn umsatzsteuer(self, satz: Satz, tag: &str) -> &'static str {
        self.normal(Kind::Output, satz, tag).map_or("OHNE", |t| t.code)
    }
    /// Gehört dieser Satz an diesem Tag zum Land?
    pub fn kennt_satz(self, satz: Satz, tag: &str) -> bool {
        satz == Satz::NULL || self.normal(Kind::Input, satz, tag).is_some()
    }
    /// Alle Sätze des Landes an diesem Tag, der Normalsatz zuerst
    pub fn saetze_am(self, tag: &str) -> Vec<Satz> {
        self.regeln().saetze.iter().map(|z| Satz::zehntel(*z)).filter(|s| self.kennt_satz(*s, tag)).collect()
    }
    /// „19, 7 und 0“ für Meldungen
    pub fn saetze_text(self, tag: &str) -> String {
        let l: Vec<String> = self.saetze_am(tag).iter().map(Satz::to_string).collect();
        if l.is_empty() { format!("0. Für den {} sind keine Sätze hinterlegt", crate::db::de(tag)) } else { format!("{} und 0", l.join(", ")) }
    }
    /// Schlüssel, deren Steuer auf diesem Steuerkonto steht
    pub fn schluessel_auf(self, konto: &str) -> Vec<&'static TaxCode> {
        let auf = |t: &&TaxCode| !konto.is_empty() && match t.kind { Kind::Input => t.in_key == konto, Kind::Output => t.out_key == konto, _ => false };
        self.regeln().steuer.iter().filter(auf).collect()
    }
    /// Schlüssel für eine Leistung aus dem Ausland, passend zum Tag
    pub fn auslandsleistung(self, art: &str, tag: &str) -> &'static str {
        self.am_tag(self.regeln().ausland[usize::from(art != "eu")], tag)
    }
    /// Verwandter Schlüssel, der zum Konto passt. In der Schweiz hängt die Vorsteuer an der Art des Aufwands (Ziffer 400 oder 405).
    pub fn passend(self, code: &str, konto: &str) -> &'static str {
        let Ok(t) = self.schluessel(code) else { return "OHNE" };
        if t.in_key.is_empty() || !matches!(t.in_key, "vst_material" | "vst_uebrig") {
            return t.code;
        }
        if t.kind == Kind::Zoll {
            // Einfuhrsteuer steht selbst auf dem Vorsteuerkonto
            let r = self.regeln();
            return r.steuer.iter().find(|x| x.kind == Kind::Zoll && self.konto(r.rahmen[0].0, x.in_key, "") == Some(konto)).map_or(t.code, |x| x.code);
        }
        let soll = if konto.starts_with('4') { "vst_material" } else { "vst_uebrig" };
        self.regeln().steuer.iter().find(|x| x.in_key == soll && x.kind == t.kind && x.rate == t.rate && x.ab == t.ab && x.out_key == t.out_key).map_or(t.code, |x| x.code)
    }

    /// Kontonummer zu einem Schlüssel. Fehlt das Konto im Land, gilt der hinterlegte Ersatz.
    pub fn konto(self, chart: &str, key: &str, form: &str) -> Option<&'static str> {
        let r = self.regeln();
        let direkt = |k: &str| r.konten.iter().find(|a| a.key == k && (a.form.is_empty() || a.form == form)).map(|a| if chart == "SKR04" { a.skr04 } else { a.skr03 });
        direkt(key).or_else(|| r.ersatz.iter().filter(|e| e.0 == key).find_map(|e| direkt(e.1)))
    }

    pub fn kann(self, funktion: &str) -> bool {
        self.regeln().funktionen.contains(&funktion)
    }
    /// Sperre im Rechenkern für Funktionen, die es im Land nicht oder noch nicht gibt
    pub fn braucht(self, funktion: &str) -> Res<()> {
        if self.kann(funktion) {
            return Ok(());
        }
        let name = FUNKTIONEN.iter().find(|f| f.0 == funktion).map_or("Diese Funktion", |f| f.1);
        let wo: Vec<&str> = ALLE.iter().filter(|l| l.kann(funktion)).map(|l| l.regeln().ort).collect();
        Err(format!("{name}: Das gibt es in dieser Version nur für Firmen {}.", if wo.is_empty() { "in anderen Ländern".to_string() } else { wo.join(" und ") }))
    }

    /// Nummer eines Kontakts oder der Firma vereinheitlichen und ihre Prüfziffer prüfen, wo das Land es verlangt
    pub fn uid(self, s: &str) -> Res<String> {
        if self.regeln().uid_pruefen { uid::ordnen(s) } else { Ok(s.replace(' ', "")) }
    }
    /// Zeitraum der Steuermeldung zum Steuerstatus. Mit Saldosteuersatz gilt immer das Halbjahr, sonst nie.
    pub fn periode(self, vat_mode: &str, wunsch: &str) -> &'static str {
        let r = self.regeln();
        let passt = |x: &str| (x == "halbjahr") == (vat_mode == "saldo");
        r.perioden.iter().map(|x| x.0).find(|x| *x == wunsch && passt(x)).or_else(|| r.perioden.iter().map(|x| x.0).find(|x| *x == "halbjahr" && passt(x))).unwrap_or(r.vorgabe_periode)
    }

    pub fn bericht(self, id: &str) -> Option<&'static Bericht> {
        self.regeln().berichte.iter().find(|b| b.id == id)
    }

    /// Angaben für die Oberfläche. Sie führt keine eigene Liste.
    pub fn json(self) -> Value {
        let r = self.regeln();
        let wahl = |l: &[Wahl]| json!(l.iter().map(|x| json!({ "id": x.0, "label": x.1, "text": x.2 })).collect::<Vec<_>>());
        json!({
            "id": r.id, "name": r.name, "ort": r.ort, "waehrung": r.waehrung, "zeichen": r.zeichen, "vorn": r.vorn, "tausend": r.tausend.to_string(), "komma": r.komma.to_string(),
            "rahmen": r.rahmen, "saetze": r.saetze.iter().map(|z| Satz::zehntel(*z)).collect::<Vec<_>>(), "status": wahl(r.status), "methoden": wahl(r.methoden), "perioden": r.perioden,
            "befreiungen": r.befreiungen.iter().map(|b| [b.0, b.1]).collect::<Vec<_>>(), "formen": r.formen, "vorgabe_methode": r.vorgabe_methode, "vorgabe_periode": r.vorgabe_periode,
            "berichte": r.berichte.iter().map(|b| [b.id, b.reiter, b.titel]).collect::<Vec<_>>(), "steuerbericht": r.steuerbericht, "ergebnisbericht": r.ergebnisbericht, "funktionen": r.funktionen,
            "geldstuecke": r.geldstuecke, "schein_ab": r.schein_ab,"kleingeld": r.kleingeld, "kasse": r.kasse, "hinweis": r.hinweis, "anlagen_hinweis": r.anlagen_hinweis, "gwg": r.grenzen.gwg, "kleinbetrag": r.grenzen.kleinbetrag,
            "worte": r.worte, "texte": r.texte,
            // Sätze für eigene Rechnungen mit ihrer Gültigkeit. Maßgeblich ist das Leistungsdatum.
            "verkaufssaetze": r.saetze.iter().filter_map(|z| r.steuer.iter().find(|t| t.kind == Kind::Output && t.rate == Satz::zehntel(*z))).map(|t| json!({ "satz": t.rate, "ab": t.ab, "bis": t.bis })).collect::<Vec<_>>(),
            "rechnung": {
                "faelle": r.rechnung.faelle.iter().map(|f| json!({ "id": f.id, "label": f.label, "status": f.status, "konto": f.konto })).collect::<Vec<_>>(), "null_satz": r.rechnung.null_satz, "konten": r.rechnung.konten,
                "mahnung": r.rechnung.mahnung.as_ref().map(|m| json!({ "gebuehr": m.gebuehr, "gebuehr_name": m.gebuehr_name, "hinweis": m.hinweis })),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn region_des_betriebssystems() {
        for (r, l) in [("DE", Land::De), ("AT", Land::At), ("CH", Land::Ch), ("ch", Land::Ch), ("US", Land::De), ("LI", Land::De), ("", Land::De), ("\u{0}\u{1}kaputt", Land::De), ("AUT", Land::De), ("756", Land::De)] {
            assert_eq!(Land::aus_region(r), l, "{r:?}");
        }
    }

    #[test]
    fn betraege_in_der_schreibweise_des_landes() {
        assert_eq!(Land::De.geld(123_450), "1.234,50 €");
        assert_eq!(Land::At.geld(123_450), "1.234,50 €");
        assert_eq!(Land::Ch.geld(123_450), "CHF 1’234.50");
        assert_eq!(Land::Ch.geld(-5), "CHF -0.05");
        assert_eq!((Land::De.rund(80_000), Land::At.rund(100_000), Land::Ch.rund(100_000), Land::Ch.rund(12_345)), ("800 €".into(), "1.000 €".into(), "CHF 1’000".into(), "CHF 123.45".into()));
    }

    #[test]
    fn tabellen_sind_vollstaendig_und_eindeutig() {
        let mut codes = HashSet::new();
        for l in ALLE {
            let r = l.regeln();
            for t in r.steuer {
                assert!(t.code == "OHNE" || codes.insert(t.code), "{} kommt in zwei Ländern vor", t.code);
                for k in [t.in_key, t.out_key] {
                    assert!(k.is_empty() || r.konten.iter().any(|a| a.key == k), "{}: Steuerkonto {k} fehlt", t.code);
                }
                assert!(t.kind != Kind::Both || r.paare.iter().any(|p| p.0 == t.code), "{} hat kein Gegenstück ohne Abzug", t.code);
            }
            for (chart, _) in r.rahmen {
                for form in ["", "E", "J"] {
                    let mut nummern = HashSet::new();
                    for a in r.konten.iter().filter(|a| a.form.is_empty() || a.form == form) {
                        let no = if *chart == "SKR04" { a.skr04 } else { a.skr03 };
                        assert!(no.len() == 4 && nummern.insert(no), "{chart} {no}");
                        assert!(l.schluessel(a.usual).is_ok() && (a.auto.is_empty() || l.schluessel(a.auto).is_ok()), "{} {}", r.id, a.key);
                    }
                }
                // Jeder Schlüssel, mit dem Vorschläge und Auswertungen arbeiten, führt in jedem Land auf ein Konto
                for a in crate::chart::ACCOUNTS {
                    assert!(l.konto(chart, a.key, "E").is_some() && l.konto(chart, a.key, "J").is_some(), "{} kennt „{}“ nicht", r.id, a.key);
                }
            }
            for f in r.funktionen {
                assert!(FUNKTIONEN.iter().any(|x| x.0 == *f), "{f}");
            }
            for id in [r.steuerbericht, r.ergebnisbericht] {
                assert!(l.bericht(id).is_some());
            }
        }
    }

    #[test]
    fn fremde_schluessel_und_falsche_zeitraeume() {
        assert!(Land::At.schluessel("VST19").unwrap_err().contains("in Österreich nicht"));
        assert!(Land::De.schluessel("CUST81").unwrap_err().contains("in Deutschland nicht"));
        assert!(Land::Ch.schluessel("QUATSCH").unwrap_err().contains("Unbekannt"));
        // 4,9 % gibt es erst ab dem 1.7.2026
        assert!(Land::At.pruefe_datum("AUST49", "2026-06-30").is_err() && Land::At.pruefe_datum("AUST49", "2026-07-01").is_ok());
        // Schweiz: Satzwechsel am 1.1.2024, vor 2018 ist nichts hinterlegt
        for (tag, satz, code) in [("2023-12-31", 77, "CUST77"), ("2024-01-01", 81, "CUST81"), ("2023-12-31", 81, "OHNE"), ("2024-01-01", 77, "OHNE"), ("2017-12-31", 77, "OHNE")] {
            assert_eq!(Land::Ch.umsatzsteuer(Satz::zehntel(satz), tag), code, "{tag} {satz}");
        }
        assert!(Land::Ch.pruefe_datum("CUST77", "2024-01-01").unwrap_err().contains("01.01.2018 bis zum 31.12.2023"));
        assert_eq!(Land::Ch.auslandsleistung("drittland", "2023-05-01"), "CBZ77I");
        // Deutschland bleibt ohne Zeitgrenze
        assert_eq!((Land::De.vorsteuer(Satz::from(19), "2015-01-01"), Land::De.umsatzsteuer(Satz::from(7), "")), ("VST19", "UST7"));
    }

    #[test]
    fn vorsteuer_folgt_in_der_schweiz_dem_konto() {
        assert_eq!(Land::Ch.passend("CVST81I", "4200"), "CVST81M");
        assert_eq!(Land::Ch.passend("CVST81M", "6500"), "CVST81I");
        assert_eq!(Land::Ch.passend("CBZ81I", "4400"), "CBZ81M");
        assert_eq!((Land::Ch.passend("CEINI", "1170"), Land::Ch.passend("CEINM", "1170"), Land::Ch.passend("CEINM", "1171")), ("CEINM", "CEINM", "CEINI"));
        assert_eq!(Land::At.passend("AVST20", "5000"), "AVST20");
    }
}
