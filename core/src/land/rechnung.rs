//! Was eine eigene Rechnung je Land braucht: Steuerfälle, Hinweistexte, Pflichtangaben und Sätze für Mahnungen.
//! Die Texte und Grenzen für Österreich stehen in reference/laender/oesterreich.md Abschnitt 8 und 14, für die Schweiz in schweiz.md Abschnitt 7 und 14.
use super::Land;
use crate::money::Cents;
use serde::Serialize;

/// So kann eine Rechnung mit der Steuer umgehen
pub struct Fall {
    /// Steht in der Datenbank bei der Rechnung
    pub id: &'static str,
    /// Auswahl in der Oberfläche
    pub label: &'static str,
    /// Erlöskonto und Steuerschlüssel. Ohne Schlüssel entscheidet der Satz jeder Position.
    pub konto: &'static str,
    pub schluessel: &'static str,
    /// Satz auf der Rechnung, warum keine Steuer darauf steht. `{ziffer}` wird zur Befreiung der Firma.
    pub hinweis: &'static str,
    /// Steuerstatus der Firma, für die es den Fall gibt. Leer heißt: für alle.
    pub status: &'static [&'static str],
    /// Braucht die Umsatzsteuernummer des Kunden
    pub uid_kunde: bool,
    /// Bis zur Kleinbetragsgrenze genügt eine kurze Rechnung
    pub kurz: bool,
}

pub struct Rechnung {
    pub faelle: &'static [Fall],
    /// Darf eine Position ohne Steuer neben steuerpflichtigen stehen?
    pub null_satz: bool,
    /// Meldung bei einem Fall, der nicht zum Steuerstatus passt: Fall, Status (leer für jeden anderen) und Text
    pub falsch: &'static [(&'static str, &'static str, &'static str)],
    /// Erlöskonten, zwischen denen eine Position wählen kann: Schlüssel und Name. Leer, wenn der Steuersatz das Konto bestimmt.
    pub konten: &'static [(&'static str, &'static str)],
    /// Rechtsformen, die zum Firmennamen gehören. Ohne Liste steht jede dabei.
    pub formen: Option<&'static [&'static str]>,
    /// Zeile für die Steuer in den Summen, vor dem Satz
    pub zuzueglich: &'static str,
    /// Bezeichnung der Nummer beim Kunden
    pub uid_kunde: &'static str,
    /// Zusatz an der eigenen Nummer
    pub uid_zusatz: &'static str,
    /// Prüft die Pflichtangaben vor dem Stellen
    pub pruefen: fn(&Angaben, &mut Pruefung),
    /// Zinssatz und Gebühr für Mahnungen. Ohne Eintrag stehen Mahnungen ohne beides da.
    pub mahnung: Option<Mahnung>,
}

pub struct Mahnung {
    /// Zinssatz in Hundertsteln Prozent ab diesem Tag. Vor dem ersten Eintrag rechnet die App keinen Zins.
    pub zins: &'static [(&'static str, i64)],
    /// Vorbelegte Gebühr
    pub gebuehr: Cents,
    pub hinweis: &'static str,
    /// Woran sich die Gebühr auf dem Schreiben erkennen lässt
    pub gebuehr_name: &'static str,
}

/// Alles, was auf der Rechnung steht oder stehen müsste
#[derive(Default)]
pub struct Angaben {
    pub fall: String,
    pub status: &'static str,
    pub angebot: bool,
    pub brutto: Cents,
    pub kunde: String,
    pub kunde_strasse: String,
    pub kunde_ort: String,
    pub kunde_uid: String,
    pub datum_ok: bool,
    pub leistung: String,
    pub strasse: String,
    pub ort: String,
    pub steuernummer: String,
    pub uid: String,
    /// Erlöse des Jahres vor dieser Rechnung
    pub jahresumsatz: Cents,
}

/// Eine Frage, die der Mensch vor dem Stellen beantwortet
#[derive(Debug, Clone, Serialize)]
pub struct Frage {
    pub id: &'static str,
    pub text: String,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct Pruefung {
    /// Damit lässt sich die Rechnung nicht stellen
    pub fehlt: Vec<String>,
    /// Das bestätigt der Mensch ausdrücklich
    pub fragen: Vec<Frage>,
}

impl Pruefung {
    pub fn fehlt(&mut self, wenn: bool, text: impl Into<String>) {
        if wenn {
            self.fehlt.push(text.into());
        }
    }
    pub fn frage(&mut self, wenn: bool, id: &'static str, text: impl Into<String>) {
        if wenn {
            self.fragen.push(Frage { id, text: text.into() });
        }
    }
}

impl Mahnung {
    /// Zinssatz an einem Tag, in Hundertsteln Prozent
    pub fn satz_am(&self, tag: &str) -> Option<i64> {
        self.zins.iter().rev().find(|z| z.0 <= tag).map(|z| z.1)
    }
    /// Verzugszins für die Tage nach der Fälligkeit. Gerechnet wird mit 365 Tagen, das ist eine Annahme der App.
    pub fn zins(&self, offen: Cents, faellig: &str, heute: &str) -> Cents {
        let (mut summe, mut tag) = (0i128, crate::db::add_days(faellig, 1));
        while tag.as_str() <= heute {
            summe += self.satz_am(&tag).unwrap_or(0) as i128;
            tag = crate::db::add_days(&tag, 1);
        }
        crate::money::div_round(offen as i128 * summe, 365 * 10_000)
    }
}

impl Land {
    pub fn fall(self, id: &str) -> Option<&'static Fall> {
        self.regeln().rechnung.faelle.iter().find(|f| f.id == id)
    }
    /// Der übliche Fall für Kunden im Inland, passend zum Steuerstatus
    pub fn hausfall(self, status: &str) -> &'static Fall {
        let f = self.regeln().rechnung.faelle;
        f.iter().find(|f| f.status.contains(&status)).unwrap_or(&f[0])
    }
}

/// Deutschland, Wortlaut und Reihenfolge wie seit Fassung 0.1
pub fn pruefen_de(a: &Angaben, p: &mut Pruefung) {
    p.fehlt(a.kunde_strasse.is_empty() || a.kunde_ort.is_empty(), "Beim Kunden fehlt die Anschrift. Sie gehört auf jede Rechnung.");
    p.fehlt((a.fall == "eudl" || a.fall == "igl") && a.kunde_uid.is_empty(), "Für EU-Kunden ohne Steuer braucht der Kontakt eine USt-IdNr.");
    p.fehlt(!a.datum_ok, "Bitte ein Rechnungsdatum eingeben.");
    if !a.angebot {
        p.fehlt(a.leistung.is_empty(), "Bitte ein Leistungsdatum eingeben. Es gehört auf jede Rechnung.");
        p.fehlt(a.strasse.is_empty() || a.ort.is_empty() || (a.steuernummer.is_empty() && a.uid.is_empty()), "In den Firmendaten fehlen Anschrift oder Steuernummer. Ergänze sie in den Einstellungen.");
    }
}

/// § 11 UStG. Kleinunternehmern genügt seit 2025 die kurze Form ohne Betragsgrenze.
pub fn pruefen_at(a: &Angaben, p: &mut Pruefung) {
    let r = Land::At.regeln();
    let fall = Land::At.fall(&a.fall);
    let kurz = fall.is_some_and(|f| f.kurz) && (a.brutto <= r.grenzen.kleinbetrag || a.status == "klein");
    let ab = Land::At.rund(r.grenzen.kleinbetrag);
    p.fehlt(!a.datum_ok, "Bitte ein Rechnungsdatum eingeben.");
    p.fehlt(!kurz && (a.kunde_strasse.is_empty() || a.kunde_ort.is_empty()), format!("Beim Kunden „{}“ fehlt die Anschrift. Über {ab} gehört sie auf die Rechnung.", a.kunde));
    p.fehlt(fall.is_some_and(|f| f.uid_kunde) && a.kunde_uid.is_empty(), format!("Beim Kunden „{}“ fehlt die UID. Sie gehört bei „{}“ auf die Rechnung.", a.kunde, fall.map_or("", |f| f.label)));
    if a.angebot {
        return;
    }
    p.fehlt(a.leistung.is_empty(), "Bitte ein Leistungsdatum eingeben. Es gehört auf jede Rechnung.");
    p.fehlt(a.strasse.is_empty() || a.ort.is_empty(), "In den Firmendaten fehlt deine Anschrift. Ergänze sie in den Einstellungen.");
    let eigene = a.uid.is_empty() && !kurz;
    let ohne_steuer = a.fall == "befreit";
    p.fehlt(eigene && !ohne_steuer, if fall.is_some_and(|f| f.kurz) { format!("In den Firmendaten fehlt deine UID. Über {ab} gehört sie auf die Rechnung.") } else { "In den Firmendaten fehlt deine UID. Sie gehört auf diese Rechnung.".into() });
    p.frage(eigene && ohne_steuer, "eigene_uid", format!("Über {ab} gehört deine UID auf die Rechnung, in den Firmendaten steht keine. Hast du keine, weil deine Umsätze steuerfrei sind, kläre das mit deiner Steuerberatung."));
    p.frage(!kurz && fall.is_some_and(|f| !f.uid_kunde) && a.kunde_uid.is_empty() && a.brutto > UID_AB && a.status != "klein", "kunden_uid", format!("Über {} gehört die UID des Kunden auf die Rechnung, wenn er Unternehmer ist. Bei „{}“ steht keine. Stelle die Rechnung nur so, wenn der Kunde eine Privatperson ist.", Land::At.rund(UID_AB), a.kunde));
    // Die Rechnung, mit der die Grenze überschritten wird, ist selbst schon steuerpflichtig
    p.frage(a.fall == "klein" && a.jahresumsatz + a.brutto > TOLERANZ, "kleinunternehmer", format!("Mit dieser Rechnung liegt dein Umsatz in diesem Jahr bei {}, also über {}. Diese Rechnung braucht deshalb schon Umsatzsteuer. Stelle zuerst in den Einstellungen den Steuerstatus um und sprich mit deiner Steuerberatung. Ohne Umsatzsteuer stellst du sie nur, wenn du sicher bist, dass ein Teil deiner Umsätze nicht mitzählt.", Land::At.geld(a.jahresumsatz + a.brutto), Land::At.rund(TOLERANZ)));
}

/// Ab diesem Bruttobetrag gehört in Österreich die UID eines Unternehmers als Kunde auf die Rechnung
const UID_AB: Cents = 1_000_000;
/// Bis hierher bleibt das Jahr für Kleinunternehmer in Österreich steuerfrei
const TOLERANZ: Cents = 6_050_000;

/// Art. 26 MWSTG und Art. 57 MWSTV
pub fn pruefen_ch(a: &Angaben, p: &mut Pruefung) {
    let klein = Land::Ch.regeln().grenzen.kleinbetrag;
    p.fehlt(!a.datum_ok, "Bitte ein Rechnungsdatum eingeben.");
    p.fehlt(a.kunde_ort.is_empty() && a.brutto > klein && a.status != "keine", format!("Beim Kunden „{}“ fehlt der Ort. Über {} gehören Name und Ort auf die Rechnung.", a.kunde, Land::Ch.rund(klein)));
    if a.angebot {
        return;
    }
    p.fehlt(a.leistung.is_empty(), "Bitte ein Leistungsdatum eingeben. Es gehört auf jede Rechnung.");
    p.fehlt(a.ort.is_empty(), "In den Firmendaten fehlt dein Ort. Ergänze ihn in den Einstellungen.");
    p.fehlt(a.uid.is_empty() && a.status != "keine", "In den Firmendaten fehlt deine MWST-Nummer. Sie gehört auf jede Rechnung mit MWST. Ergänze sie in den Einstellungen.");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voll(fall: &str, status: &'static str, brutto: Cents) -> Angaben {
        Angaben {
            fall: fall.into(), status, brutto, kunde: "Kunde".into(), kunde_strasse: "Weg 1".into(), kunde_ort: "Ort".into(), kunde_uid: "ATU10223006".into(), datum_ok: true, leistung: "2026-07-01".into(),
            strasse: "Gasse 2".into(), ort: "Wien".into(), uid: "ATU10223006".into(), ..Default::default()
        }
    }
    fn p(f: fn(&Angaben, &mut Pruefung), a: &Angaben) -> (Vec<String>, Vec<&'static str>) {
        let mut x = Pruefung::default();
        f(a, &mut x);
        (x.fehlt, x.fragen.iter().map(|f| f.id).collect())
    }

    #[test]
    fn oesterreich_nach_betrag() {
        assert_eq!(p(pruefen_at, &voll("regel", "regel", 40_001)), (vec![], vec![]));
        // Bis 400 € brutto fehlen dürfen Empfänger und eigene UID, einen Cent darüber nicht mehr
        let ohne = |brutto| Angaben { kunde_strasse: String::new(), kunde_ort: String::new(), uid: String::new(), kunde_uid: String::new(), ..voll("regel", "regel", brutto) };
        assert_eq!(p(pruefen_at, &ohne(40_000)), (vec![], vec![]));
        let (f, _) = p(pruefen_at, &ohne(40_001));
        assert!(f.len() == 2 && f[0].contains("Anschrift") && f[0].contains("400 €") && f[1].contains("deine UID"), "{f:?}");
        // Die kurze Form gilt nicht für Lieferungen in die EU
        let (f, _) = p(pruefen_at, &Angaben { kunde_uid: String::new(), ..voll("igl", "regel", 10_000) });
        assert!(f.len() == 1 && f[0].contains("UID"), "{f:?}");
        assert_eq!(p(pruefen_at, &Angaben { kunde_uid: String::new(), ..voll("regel", "regel", 1_000_000) }).1, Vec::<&str>::new());
        assert_eq!(p(pruefen_at, &Angaben { kunde_uid: String::new(), ..voll("regel", "regel", 1_000_001) }).1, ["kunden_uid"]);
        assert_eq!(p(pruefen_at, &Angaben { uid: String::new(), ..voll("befreit", "befreit", 50_000) }), (vec![], vec!["eigene_uid"]));
    }

    #[test]
    fn oesterreich_kleinunternehmer_an_der_grenze() {
        let a = |vorher, brutto| Angaben { jahresumsatz: vorher, uid: String::new(), kunde_strasse: String::new(), ..voll("klein", "klein", brutto) };
        // 60.000 € und 500 € ergeben genau 60.500 €, das ist noch erlaubt
        assert_eq!(p(pruefen_at, &a(6_000_000, 50_000)), (vec![], vec![]));
        let mut x = Pruefung::default();
        pruefen_at(&a(6_000_000, 50_001), &mut x);
        assert!(x.fehlt.is_empty() && x.fragen[0].id == "kleinunternehmer" && x.fragen[0].text.contains("60.500,01 €") && x.fragen[0].text.contains("schon Umsatzsteuer"), "{x:?}");
    }

    #[test]
    fn schweiz_mit_und_ohne_steuerpflicht() {
        let a = |brutto| Angaben { uid: String::new(), kunde_ort: String::new(), kunde_strasse: String::new(), ..voll("regel", "regel", brutto) };
        let (f, _) = p(pruefen_ch, &a(40_001));
        assert!(f.len() == 2 && f[0].contains("CHF 400") && f[1].contains("MWST-Nummer"), "{f:?}");
        assert_eq!(p(pruefen_ch, &a(40_000)).0.len(), 1, "bis CHF 400 darf der Kunde fehlen, die eigene Nummer nicht");
        assert_eq!(p(pruefen_ch, &Angaben { status: "keine", fall: "keine".into(), ..a(90_000) }), (vec![], vec![]));
    }

    /// Schweiz: 1000.00 seit 73 Tagen fällig, 5 %: 1000 × 0,05 × 73 / 365 = 10.00
    /// Österreich: 1000,00 €, fällig am 21.12.2026, gemahnt am 10.1.2027: zehn Tage zu 10,73 % und zehn Tage zu 11,23 %.
    /// 1000 × (10 × 0,1073 + 10 × 0,1123) / 365 = 1000 × 2,196 / 365 = 6,0164, gerundet 6,02
    #[test]
    fn verzugszins_von_hand() {
        let ch = Land::Ch.regeln().rechnung.mahnung.as_ref().unwrap();
        assert_eq!(ch.zins(100_000, "2026-01-01", "2026-03-15"), 1_000);
        assert_eq!(ch.zins(100_000, "2026-01-01", "2026-01-01"), 0);
        let at = Land::At.regeln().rechnung.mahnung.as_ref().unwrap();
        assert_eq!(at.zins(100_000, "2026-12-21", "2027-01-10"), 602);
        assert_eq!((at.satz_am("2024-12-31"), at.satz_am("2025-06-30"), at.satz_am("2026-12-31"), at.satz_am("2027-01-01")), (None, Some(1_173), Some(1_073), Some(1_123)));
        assert!(Land::De.regeln().rechnung.mahnung.is_none());
    }

    #[test]
    fn faelle_fuehren_auf_konten_und_schluessel_des_landes() {
        for l in super::super::ALLE {
            let r = l.regeln();
            for s in r.status {
                assert!(l.hausfall(s.0).status.contains(&s.0), "{} hat keinen Fall für {}", r.id, s.0);
            }
            for f in r.rechnung.faelle {
                assert!(f.schluessel.is_empty() || l.schluessel(f.schluessel).is_ok(), "{} {}", r.id, f.id);
                assert!(f.konto.is_empty() || l.konto(r.rahmen[0].0, f.konto, "E").is_some(), "{} {}", r.id, f.konto);
                assert!(f.status.iter().all(|s| r.status.iter().any(|x| x.0 == *s)), "{} {}", r.id, f.id);
                // Eigene Texte auf Schweizer Rechnungen kommen ohne ß aus
                assert!(r.id != "CH" || !f.hinweis.contains('ß'));
            }
        }
    }
}
