//! E-Rechnung nach EN 16931: lesen (XRechnung und ZUGFeRD, beide Schreibweisen CII und UBL), prüfen, anzeigen und schreiben.
//! Geschrieben wird XRechnung 3.0 in der Schreibweise CII. Alle Angaben stammen aus der gestellten Rechnung.
use crate::{
    db::{self, audit, de, exec, row, text, Company, Res},
    extract::{Analysis, Context, Extracted, Field, Recognizer, TaxPart},
    documents,
    herkunft,
    invoices::{self, Item},
    land::Land,
    money::{self, Cents, Satz},
    pdf::{self, Letter},
};
use roxmltree::{Document, Node};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const XRECHNUNG: &str = "urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0";
const PROCESS: &str = "urn:fdc:peppol.eu:2017:poacc:billing:01:1.0";

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Party {
    pub name: String,
    pub contact: String,
    pub phone: String,
    pub email: String,
    pub street: String,
    pub zip: String,
    pub city: String,
    pub country: String,
    pub vat_id: String,
    pub tax_no: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub text: String,
    /// Menge und Einzelpreis so, wie sie in der Datei stehen
    pub qty: String,
    pub unit: String,
    pub price: String,
    pub net: Cents,
    pub category: String,
    pub rate: Satz,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Tax {
    pub category: String,
    pub rate: Satz,
    pub base: Cents,
    pub tax: Cents,
    pub reason: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EInvoice {
    pub syntax: String,
    pub profile: String,
    pub type_code: String,
    pub number: String,
    pub date: String,
    pub due_date: String,
    pub service_date: String,
    pub period: (String, String),
    pub currency: String,
    pub reference: String,
    pub notes: Vec<String>,
    pub seller: Party,
    pub buyer: Party,
    pub iban: String,
    pub bic: String,
    pub terms: String,
    pub preceding: String,
    pub lines: Vec<Line>,
    pub taxes: Vec<Tax>,
    pub line_total: Cents,
    pub allowances: Cents,
    pub charges: Cents,
    pub net: Cents,
    pub tax: Cents,
    pub gross: Cents,
    pub prepaid: Cents,
    pub rounding: Cents,
    pub due: Cents,
}

// ---------- Lesen ----------

fn child<'a>(n: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    n.children().find(|x| x.tag_name().name() == name)
}
fn path<'a>(n: Node<'a, 'a>, p: &str) -> Option<Node<'a, 'a>> {
    p.split('/').try_fold(n, child)
}
fn txt(n: Node, p: &str) -> String {
    path(n, p).and_then(|x| x.text()).map(|t| t.trim().to_string()).unwrap_or_default()
}
fn each<'a>(n: Node<'a, 'a>, name: &'static str) -> impl Iterator<Item = Node<'a, 'a>> {
    n.children().filter(move |x| x.tag_name().name() == name)
}

/// Dezimalzahl mit Punkt in Cent, kaufmännisch gerundet
fn cents(s: &str) -> Cents {
    let s = s.trim();
    let (neg, s) = match s.strip_prefix('-') { Some(r) => (true, r), None => (false, s.strip_prefix('+').unwrap_or(s)) };
    let (a, b) = s.split_once('.').unwrap_or((s, ""));
    if a.len() > 13 || !a.chars().chain(b.chars()).all(|c| c.is_ascii_digit()) {
        return 0;
    }
    let whole: i64 = a.parse().unwrap_or(0);
    let digits: Vec<i64> = b.chars().filter_map(|c| c.to_digit(10)).map(i64::from).chain([0, 0, 0]).take(3).collect();
    let v = whole * 100 + digits[0] * 10 + digits[1] + i64::from(digits[2] >= 5);
    if neg { -v } else { v }
}
fn percent(s: &str) -> Satz {
    Satz::zehntel(money::div_round(cents(s) as i128, 10))
}
/// 20260131 oder 2026-01-31
fn day(s: &str) -> String {
    let d: String = s.chars().filter(|c| c.is_ascii_digit()).take(8).collect();
    let iso = if d.len() == 8 { format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..]) } else { String::new() };
    if db::valid_date(&iso) { iso } else { String::new() }
}

/// Text einer XML-Datei, auch mit Kennzeichen am Anfang oder in UTF-16
pub fn decode(b: &[u8]) -> String {
    let wide = |le: bool| {
        let u: Vec<u16> = b[2..].chunks_exact(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
        String::from_utf16_lossy(&u)
    };
    match b {
        [0xFF, 0xFE, ..] => wide(true),
        [0xFE, 0xFF, ..] => wide(false),
        _ => match std::str::from_utf8(b) {
            Ok(s) => s.trim_start_matches('\u{feff}').to_string(),
            // Ältere Programme schreiben Latin-1
            Err(_) => b.iter().map(|x| *x as char).collect(),
        },
    }
}

/// Sieht die Datei nach XML aus? Entscheidet nur, welcher Leser sie bekommt.
pub fn is_xml(b: &[u8]) -> bool {
    decode(&b[..b.len().min(400) & !1]).trim_start().starts_with('<')
}

pub fn parse(bytes: &[u8]) -> Res<EInvoice> {
    let t = decode(bytes);
    let doc = Document::parse(&t).map_err(|_| "Die XML-Datei ist beschädigt und lässt sich nicht lesen.".to_string())?;
    let root = doc.root_element();
    match root.tag_name().name() {
        "CrossIndustryInvoice" => Ok(cii(root)),
        "Invoice" | "CreditNote" if root.tag_name().namespace().is_some_and(|n| n.starts_with("urn:oasis:names:specification:ubl")) => Ok(ubl(root)),
        "CrossIndustryDocument" => Err("Das ist eine ZUGFeRD-Datei der alten Version 1.0. Sie zählt nicht als E-Rechnung. Bitte den Lieferanten um eine aktuelle Fassung.".into()),
        "Document" => Err("Diese XML-Datei ist keine Rechnung. Kontoauszüge importierst du unter „Bank“.".into()),
        _ => Err("Diese XML-Datei ist keine E-Rechnung. Lesen kann die App XRechnung und ZUGFeRD.".into()),
    }
}

/// Gutschriften tragen positive Beträge und mindern trotzdem die Kosten.
fn credit(mut e: EInvoice) -> EInvoice {
    for x in [&mut e.line_total, &mut e.allowances, &mut e.charges, &mut e.net, &mut e.tax, &mut e.gross, &mut e.prepaid, &mut e.rounding, &mut e.due] {
        *x = -*x;
    }
    e.lines.iter_mut().for_each(|l| l.net = -l.net);
    e.taxes.iter_mut().for_each(|t| (t.base, t.tax) = (-t.base, -t.tax));
    e
}

fn cii(root: Node) -> EInvoice {
    let party = |n: Option<Node>| -> Party {
        let Some(n) = n else { return Party::default() };
        let reg = |scheme: &str| each(n, "SpecifiedTaxRegistration").filter_map(|r| child(r, "ID")).find(|i| i.attribute("schemeID") == Some(scheme)).and_then(|i| i.text()).unwrap_or("").trim().to_string();
        let k = child(n, "DefinedTradeContact");
        let g = |p: &str| k.map(|k| txt(k, p)).unwrap_or_default();
        Party {
            name: txt(n, "Name"),
            contact: [g("PersonName"), g("DepartmentName")].into_iter().find(|s| !s.is_empty()).unwrap_or_default(),
            phone: g("TelephoneUniversalCommunication/CompleteNumber"),
            email: [g("EmailURIUniversalCommunication/URIID"), txt(n, "URIUniversalCommunication/URIID")].into_iter().find(|s| s.contains('@')).unwrap_or_default(),
            street: txt(n, "PostalTradeAddress/LineOne"),
            zip: txt(n, "PostalTradeAddress/PostcodeCode"),
            city: txt(n, "PostalTradeAddress/CityName"),
            country: txt(n, "PostalTradeAddress/CountryID"),
            vat_id: reg("VA").replace(' ', ""),
            tax_no: reg("FC"),
        }
    };
    let mut e = EInvoice { syntax: "CII".into(), ..Default::default() };
    e.profile = txt(root, "ExchangedDocumentContext/GuidelineSpecifiedDocumentContextParameter/ID");
    if let Some(d) = child(root, "ExchangedDocument") {
        e.number = txt(d, "ID");
        e.type_code = txt(d, "TypeCode");
        e.date = day(&txt(d, "IssueDateTime/DateTimeString"));
        e.notes = each(d, "IncludedNote").map(|n| txt(n, "Content")).filter(|s| !s.is_empty()).collect();
    }
    let Some(t) = child(root, "SupplyChainTradeTransaction") else { return e };
    for l in each(t, "IncludedSupplyChainTradeLineItem") {
        let name = txt(l, "SpecifiedTradeProduct/Name");
        let more = txt(l, "SpecifiedTradeProduct/Description");
        let q = path(l, "SpecifiedLineTradeDelivery/BilledQuantity");
        e.lines.push(Line {
            text: if more.is_empty() { name } else { format!("{name}\n{more}") },
            qty: q.and_then(|q| q.text()).unwrap_or("").trim().into(),
            unit: q.and_then(|q| q.attribute("unitCode")).unwrap_or("").into(),
            price: txt(l, "SpecifiedLineTradeAgreement/NetPriceProductTradePrice/ChargeAmount"),
            net: cents(&txt(l, "SpecifiedLineTradeSettlement/SpecifiedTradeSettlementLineMonetarySummation/LineTotalAmount")),
            category: txt(l, "SpecifiedLineTradeSettlement/ApplicableTradeTax/CategoryCode"),
            rate: percent(&txt(l, "SpecifiedLineTradeSettlement/ApplicableTradeTax/RateApplicablePercent")),
        });
    }
    if let Some(a) = child(t, "ApplicableHeaderTradeAgreement") {
        e.reference = txt(a, "BuyerReference");
        e.seller = party(child(a, "SellerTradeParty"));
        e.buyer = party(child(a, "BuyerTradeParty"));
    }
    if let Some(d) = child(t, "ApplicableHeaderTradeDelivery") {
        e.service_date = day(&txt(d, "ActualDeliverySupplyChainEvent/OccurrenceDateTime/DateTimeString"));
    }
    if let Some(s) = child(t, "ApplicableHeaderTradeSettlement") {
        e.currency = txt(s, "InvoiceCurrencyCode");
        for m in each(s, "SpecifiedTradeSettlementPaymentMeans") {
            if e.iban.is_empty() {
                e.iban = txt(m, "PayeePartyCreditorFinancialAccount/IBANID").replace(' ', "");
                e.bic = txt(m, "PayeeSpecifiedCreditorFinancialInstitution/BICID");
            }
        }
        for x in each(s, "ApplicableTradeTax") {
            e.taxes.push(Tax { category: txt(x, "CategoryCode"), rate: percent(&txt(x, "RateApplicablePercent")), base: cents(&txt(x, "BasisAmount")), tax: cents(&txt(x, "CalculatedAmount")), reason: txt(x, "ExemptionReason") });
        }
        e.period = (day(&txt(s, "BillingSpecifiedPeriod/StartDateTime/DateTimeString")), day(&txt(s, "BillingSpecifiedPeriod/EndDateTime/DateTimeString")));
        for p in each(s, "SpecifiedTradePaymentTerms") {
            if e.terms.is_empty() {
                e.terms = txt(p, "Description");
            }
            if e.due_date.is_empty() {
                e.due_date = day(&txt(p, "DueDateDateTime/DateTimeString"));
            }
        }
        e.preceding = txt(s, "InvoiceReferencedDocument/IssuerAssignedID");
        if let Some(m) = child(s, "SpecifiedTradeSettlementHeaderMonetarySummation") {
            let v = |k: &str| cents(&txt(m, k));
            e.line_total = v("LineTotalAmount");
            e.charges = v("ChargeTotalAmount");
            e.allowances = v("AllowanceTotalAmount");
            e.net = v("TaxBasisTotalAmount");
            // Die Steuer kann zusätzlich in einer zweiten Währung dastehen
            e.tax = each(m, "TaxTotalAmount").find(|x| x.attribute("currencyID").is_none_or(|c| c == e.currency)).and_then(|x| x.text()).map(cents).unwrap_or(0);
            e.rounding = v("RoundingAmount");
            e.gross = v("GrandTotalAmount");
            e.prepaid = v("TotalPrepaidAmount");
            e.due = v("DuePayableAmount");
        }
    }
    if matches!(e.type_code.as_str(), "381" | "261" | "396" | "308") { credit(e) } else { e }
}

fn ubl(root: Node) -> EInvoice {
    let note = root.tag_name().name() == "CreditNote";
    let party = |n: Option<Node>| -> Party {
        let Some(n) = n.and_then(|n| child(n, "Party")) else { return Party::default() };
        let mut p = Party {
            name: [txt(n, "PartyLegalEntity/RegistrationName"), txt(n, "PartyName/Name")].into_iter().find(|s| !s.is_empty()).unwrap_or_default(),
            contact: txt(n, "Contact/Name"),
            phone: txt(n, "Contact/Telephone"),
            email: [txt(n, "Contact/ElectronicMail"), txt(n, "EndpointID")].into_iter().find(|s| s.contains('@')).unwrap_or_default(),
            street: txt(n, "PostalAddress/StreetName"),
            zip: txt(n, "PostalAddress/PostalZone"),
            city: txt(n, "PostalAddress/CityName"),
            country: txt(n, "PostalAddress/Country/IdentificationCode"),
            ..Default::default()
        };
        for s in each(n, "PartyTaxScheme") {
            let id = txt(s, "CompanyID");
            if txt(s, "TaxScheme/ID") == "VAT" { p.vat_id = id.replace(' ', "") } else { p.tax_no = id }
        }
        p
    };
    let mut e = EInvoice { syntax: "UBL".into(), ..Default::default() };
    e.profile = txt(root, "CustomizationID");
    e.number = txt(root, "ID");
    e.date = day(&txt(root, "IssueDate"));
    e.due_date = day(&txt(root, "DueDate"));
    e.type_code = txt(root, if note { "CreditNoteTypeCode" } else { "InvoiceTypeCode" });
    e.notes = each(root, "Note").filter_map(|n| n.text()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
    e.currency = txt(root, "DocumentCurrencyCode");
    e.reference = txt(root, "BuyerReference");
    e.period = (day(&txt(root, "InvoicePeriod/StartDate")), day(&txt(root, "InvoicePeriod/EndDate")));
    e.preceding = txt(root, "BillingReference/InvoiceDocumentReference/ID");
    e.seller = party(child(root, "AccountingSupplierParty"));
    e.buyer = party(child(root, "AccountingCustomerParty"));
    e.service_date = day(&txt(root, "Delivery/ActualDeliveryDate"));
    for m in each(root, "PaymentMeans") {
        if e.iban.is_empty() {
            e.iban = txt(m, "PayeeFinancialAccount/ID").replace(' ', "");
            e.bic = txt(m, "PayeeFinancialAccount/FinancialInstitutionBranch/ID");
        }
        if e.due_date.is_empty() {
            e.due_date = day(&txt(m, "PaymentDueDate"));
        }
    }
    e.terms = txt(root, "PaymentTerms/Note");
    let amount_of = |x: Node| x.text().map(cents).unwrap_or(0);
    for t in each(root, "TaxTotal") {
        let Some(a) = child(t, "TaxAmount") else { continue };
        if a.attribute("currencyID").is_some_and(|c| c != e.currency) {
            continue;
        }
        e.tax = amount_of(a);
        for x in each(t, "TaxSubtotal") {
            e.taxes.push(Tax { category: txt(x, "TaxCategory/ID"), rate: percent(&txt(x, "TaxCategory/Percent")), base: cents(&txt(x, "TaxableAmount")), tax: cents(&txt(x, "TaxAmount")), reason: txt(x, "TaxCategory/TaxExemptionReason") });
        }
    }
    if let Some(m) = child(root, "LegalMonetaryTotal") {
        let v = |k: &str| cents(&txt(m, k));
        e.line_total = v("LineExtensionAmount");
        e.net = v("TaxExclusiveAmount");
        e.gross = v("TaxInclusiveAmount");
        e.allowances = v("AllowanceTotalAmount");
        e.charges = v("ChargeTotalAmount");
        e.prepaid = v("PrepaidAmount");
        e.rounding = v("PayableRoundingAmount");
        e.due = v("PayableAmount");
    }
    let (line, quantity) = if note { ("CreditNoteLine", "CreditedQuantity") } else { ("InvoiceLine", "InvoicedQuantity") };
    for l in each(root, line) {
        let (name, more) = (txt(l, "Item/Name"), txt(l, "Item/Description"));
        let q = child(l, quantity);
        e.lines.push(Line {
            text: if more.is_empty() { name } else { format!("{name}\n{more}") },
            qty: q.and_then(|q| q.text()).unwrap_or("").trim().into(),
            unit: q.and_then(|q| q.attribute("unitCode")).unwrap_or("").into(),
            price: txt(l, "Price/PriceAmount"),
            net: cents(&txt(l, "LineExtensionAmount")),
            category: txt(l, "Item/ClassifiedTaxCategory/ID"),
            rate: percent(&txt(l, "Item/ClassifiedTaxCategory/Percent")),
        });
    }
    if note { credit(e) } else { e }
}

/// Holt die Rechnungsdaten aus einem ZUGFeRD-PDF. Andere PDFs ergeben nichts.
pub fn embedded(pdf: &[u8]) -> Option<(Vec<u8>, EInvoice)> {
    // Ohne diese Zeichenfolge gibt es keinen Anhang oder er steckt in einem gepackten Verzeichnis
    let has = |w: &[u8]| pdf.windows(w.len()).any(|x| x == w);
    if !has(b"/Filespec") && !has(b"/EmbeddedFile") && !has(b"/ObjStm") {
        return None;
    }
    let doc = lopdf::Document::load_mem(pdf).ok()?;
    for o in doc.objects.values() {
        let Ok(d) = o.as_dict() else { continue };
        let Ok(ef) = d.get(b"EF").and_then(|x| doc.dereference(x)).and_then(|x| x.1.as_dict()) else { continue };
        for k in [b"F".as_slice(), b"UF"] {
            let Ok(s) = ef.get(k).and_then(|x| doc.dereference(x)).and_then(|x| x.1.as_stream()) else { continue };
            let data = s.decompressed_content().unwrap_or_else(|_| s.content.clone());
            if data.len() < 20_000_000 && is_xml(&data) {
                if let Ok(e) = parse(&data) {
                    return Some((data, e));
                }
            }
        }
    }
    None
}

impl EInvoice {
    pub fn format_name(&self) -> &'static str {
        if self.profile.contains("xrechnung") { "XRechnung" } else if self.syntax == "CII" { "ZUGFeRD" } else { "E-Rechnung" }
    }
    /// Kurzprofile ohne Positionen zählen nicht als E-Rechnung im Sinne des Gesetzes.
    pub fn short_profile(&self) -> bool {
        let p = self.profile.to_lowercase();
        p.contains("minimum") || p.contains("basicwl")
    }

    /// Betrag in der Währung der Rechnung
    pub fn geld(&self, c: Cents) -> String {
        match self.currency.as_str() {
            "" | "EUR" => Land::De.geld(c),
            "CHF" => Land::Ch.geld(c),
            w => format!("{} {w}", money::fmt(c)),
        }
    }

    /// Rechnet nach und sucht fehlende Pflichtangaben, aus Sicht einer deutschen Firma. Leere Liste heißt: nichts gefunden.
    pub fn problems(&self) -> Vec<String> {
        self.probleme(Land::De)
    }
    pub fn probleme(&self, land: Land) -> Vec<String> {
        let mut w = vec![];
        let eur = |c: Cents| self.geld(c);
        if self.short_profile() {
            w.push("Die Datei enthält nur ein Kurzprofil ohne Positionen. Es gilt nicht als E-Rechnung, maßgeblich ist das PDF.".to_string());
        } else {
            let sum: Cents = self.lines.iter().map(|l| l.net).sum();
            if self.lines.is_empty() {
                w.push("In der E-Rechnung fehlen die Positionen.".into());
            } else if (sum - self.line_total).abs() > 1 {
                w.push(format!("Die Positionen ergeben {}, in der Summe stehen {}.", eur(sum), eur(self.line_total)));
            }
        }
        if !self.short_profile() && self.line_total - self.allowances + self.charges != self.net {
            w.push(format!("Die Nettosumme {} passt nicht zu Positionen, Nachlässen und Zuschlägen.", eur(self.net)));
        }
        if self.net + self.tax != self.gross {
            w.push(format!("Netto {} und Steuer {} ergeben nicht den Gesamtbetrag {}.", eur(self.net), eur(self.tax), eur(self.gross)));
        }
        if !self.taxes.is_empty() && self.taxes.iter().map(|t| t.tax).sum::<Cents>() != self.tax {
            w.push("Die Steuerbeträge je Satz ergeben nicht die Steuersumme.".into());
        }
        for t in self.taxes.iter().filter(|t| t.rate != Satz::NULL && crate::land::ALLE.iter().any(|l| l.regeln().saetze.contains(&t.rate.in_zehnteln()))) {
            if (money::tax_from_net(t.base, t.rate) - t.tax).abs() > 1 {
                w.push(format!("{} % auf {} wären {} Steuer, ausgewiesen sind {}.", t.rate, eur(t.base), eur(money::tax_from_net(t.base, t.rate)), eur(t.tax)));
            }
        }
        let mut miss = vec![];
        for (v, n) in [(&self.number, "Rechnungsnummer"), (&self.date, "Rechnungsdatum"), (&self.seller.name, "Name des Lieferanten"), (&self.seller.city, "Anschrift des Lieferanten"), (&self.buyer.name, "Name des Empfängers")] {
            if v.is_empty() {
                miss.push(n);
            }
        }
        if self.seller.vat_id.is_empty() && self.seller.tax_no.is_empty() {
            miss.push("Steuernummer oder USt-IdNr. des Lieferanten");
        }
        if !miss.is_empty() {
            w.push(format!("In der E-Rechnung fehlt: {}.", miss.join(", ")));
        }
        // Bei fremder Währung fragt der Beleg selbst nach dem Betrag, siehe documents.rs
        if self.prepaid != 0 {
            w.push(format!("Vom Gesamtbetrag sind {} schon angezahlt, offen sind {}.", eur(self.prepaid), eur(self.due)));
        }
        let cat = |c: &str| self.taxes.iter().any(|t| t.category == c);
        let worte = &land.regeln().worte;
        if cat("AE") && self.seller.country == land.id() {
            w.push(format!("Der Lieferant sitzt im Inland und verweist auf die Steuerschuld des Empfängers ({}). Prüfe den Steuerschlüssel mit {}.", worte.empfaengersteuer, worte.mit_berater));
        }
        if cat("K") {
            w.push(match land {
                Land::De => "Innergemeinschaftliche Lieferung: Wähle beim Steuerschlüssel „Innergem. Erwerb“.",
                Land::At => "Innergemeinschaftliche Lieferung: Wähle beim Steuerschlüssel „Ig Erwerb“ mit dem Satz, der in Österreich gilt.",
                Land::Ch => "Der Lieferant hat steuerfrei ausgeführt. Die Einfuhrsteuer steht auf dem Beleg des Zolls, nicht auf dieser Rechnung.",
            }.into());
        }
        w
    }

    /// Felder für den Beleg. Was in den Daten steht, braucht niemand mehr abzulesen.
    pub fn extracted(&self, ctx: &Context, seen: Option<Extracted>) -> Extracted {
        let mut out = Extracted::default();
        let clean = |s: &str| s.replace(' ', "").to_uppercase();
        let own = |p: &Party| (!p.vat_id.is_empty() && clean(&p.vat_id) == clean(&ctx.own_vat)) || (!ctx.own_name.is_empty() && db::norm(&p.name) == db::norm(&ctx.own_name));
        // Abrechnung per Gutschrift (389): Der Kunde schreibt die Rechnung für uns
        out.outgoing = own(&self.seller) && !own(&self.buyer);
        let other = if out.outgoing { &self.buyer } else { &self.seller };
        let hint = "Aus den Daten der E-Rechnung";
        let mut put = |k: &str, v: String, c: u8, h: &str| {
            if v.is_empty() {
                return;
            }
            let bbox = seen.as_ref().and_then(|s| s.fields.get(k)).filter(|f| f.value == v).and_then(|f| f.bbox.clone());
            out.fields.insert(k.into(), Field { value: v, confidence: c, hint: h.into(), bbox });
        };
        let known = ctx.contacts.iter().find(|c| !other.vat_id.is_empty() && clean(&c.vat_id) == clean(&other.vat_id))
            .or_else(|| ctx.contacts.iter().find(|c| !out_iban(self).is_empty() && clean(&c.iban) == out_iban(self)))
            .or_else(|| ctx.contacts.iter().find(|c| db::norm(&c.name) == db::norm(&other.name)))
            .or_else(|| ctx.aliases.get(&db::norm(&other.name)).and_then(|id| ctx.contacts.iter().find(|c| c.id == *id)));
        let (name, h) = match known { Some(c) => (c.name.clone(), "Bekannter Kontakt aus der E-Rechnung"), None => (other.name.clone(), hint) };
        put("partner", name, 99, h);
        put("number", self.number.clone(), 99, hint);
        put("doc_date", self.date.clone(), 99, hint);
        put("service_date", if self.service_date.is_empty() { self.period.1.clone() } else { self.service_date.clone() }, 99, hint);
        put("due_date", self.due_date.clone(), 99, hint);
        let land = ctx.land;
        let own_currency = land.regeln().waehrung;
        let foreign = self.currency != own_currency && !(self.currency.is_empty() && own_currency == "EUR");
        if !foreign {
            put("gross", self.gross.to_string(), 99, hint);
        }
        put("tax_amount", if foreign { "0".into() } else { self.tax.to_string() }, 99, hint);
        put("iban", if crate::extract::iban_ok(&self.iban) { self.iban.clone() } else { String::new() }, 99, hint);
        put("vat_id", clean(&other.vat_id), 99, hint);
        let mut by: std::collections::BTreeMap<Satz, (Cents, Cents)> = Default::default();
        for t in &self.taxes {
            let x = by.entry(t.rate).or_default();
            *x = (x.0 + t.base + t.tax, x.1 + t.tax);
        }
        if by.is_empty() {
            by.insert(Satz::NULL, (self.gross, self.tax));
        }
        // Rundung und Differenzen gehen in den höchsten Satz, damit die Aufteilung den Gesamtbetrag trifft
        let rest = self.gross - by.values().map(|v| v.0).sum::<Cents>();
        if let Some(mut last) = by.last_entry() {
            last.get_mut().0 += rest;
        }
        put("tax_rate", by.keys().rev().map(|r| r.text()).collect::<Vec<_>>().join("+"), 99, hint);
        out.taxes = by.iter().rev().map(|(r, v)| TaxPart { rate: *r, gross: v.0, tax: v.1 }).collect();
        let cat = |c: &str| self.taxes.iter().any(|t| t.category == c);
        if cat("AE") && other.country != land.id() && !out.outgoing {
            out.reverse_charge = if EU.contains(&other.country.as_str()) { "eu" } else { "drittland" }.into();
        }
        if foreign {
            (out.waehrung, out.original) = (if self.currency.is_empty() { "EUR".into() } else { self.currency.clone() }, self.gross);
            out.fields.insert("gross".into(), Field { value: String::new(), confidence: 30, hint: format!("Die Rechnung lautet auf {}. Trage den Betrag in {own_currency} ein", out.waehrung), bbox: None });
        }
        if !out.outgoing {
            let country = if other.country.is_empty() { herkunft::vat_land(&other.vat_id) } else { other.country.clone() };
            let rates: Vec<Satz> = by.keys().copied().collect();
            out.herkunft = herkunft::bestimmen(land, &rates, &herkunft::Spuren { nummer: &country, iban: &self.iban, waehrung: &out.waehrung, text: "" });
        }
        out.exempt = self.tax == 0 && !cat("AE") && !cat("K");
        out.contact_id = known.map(|c| c.id);
        out.raw_partner = other.name.clone();
        out.text = seen.map(|s| s.text).unwrap_or_default();
        if out.text.trim().is_empty() {
            out.text = [self.seller.name.clone(), self.number.clone()].into_iter().chain(self.lines.iter().map(|l| l.text.clone())).chain(self.notes.iter().cloned()).collect::<Vec<_>>().join("\n");
        }
        out
    }

    /// Lesbare Ansicht für Dateien ohne eigenes Bild
    pub fn view(&self) -> Vec<u8> {
        let e = |c: Cents| self.geld(c);
        let s = &self.seller;
        let b = &self.buyer;
        let num = |s: &str| { let t = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { s }; t.replace('.', ",") };
        let mut facts = vec![("Rechnungsnummer".to_string(), self.number.clone()), ("Datum".into(), de(&self.date))];
        if !self.service_date.is_empty() {
            facts.push(("Leistungsdatum".into(), de(&self.service_date)));
        }
        if !self.period.0.is_empty() {
            facts.push(("Zeitraum".into(), format!("{} bis {}", de(&self.period.0), de(&self.period.1))));
        }
        if !self.due_date.is_empty() {
            facts.push(("Zahlbar bis".into(), de(&self.due_date)));
        }
        if !self.reference.is_empty() {
            facts.push(("Referenz".into(), self.reference.clone()));
        }
        let mut sums = vec![("Nettobetrag".to_string(), e(self.net), false)];
        for t in &self.taxes {
            sums.push((if t.rate == Satz::NULL { "ohne Umsatzsteuer".into() } else { format!("{} % USt auf {}", t.rate, money::fmt(t.base)) }, e(t.tax), false));
        }
        sums.push(("Rechnungsbetrag".into(), e(self.gross), true));
        let reasons: Vec<String> = self.taxes.iter().map(|t| t.reason.clone()).filter(|r| !r.is_empty()).collect();
        let credit = self.gross < 0;
        pdf::letter(&Letter {
            name: s.name.clone(),
            owner: s.contact.clone(),
            street: s.street.clone(),
            place: format!("{} {}", s.zip, s.city),
            contact: [s.email.clone(), s.phone.clone()].join("\n"),
            tax_line: [if s.tax_no.is_empty() { String::new() } else { format!("Steuernummer {}", s.tax_no) }, if s.vat_id.is_empty() { String::new() } else { format!("USt-IdNr. {}", s.vat_id) }].join("\n"),
            bank_line: if self.iban.is_empty() { String::new() } else { format!("IBAN {}\n{}", self.iban, if self.bic.is_empty() { String::new() } else { format!("BIC {}", self.bic) }) },
            to: vec![b.name.clone(), b.street.clone(), format!("{} {}", b.zip, b.city)],
            title: format!("{} {}", if credit { "Gutschrift" } else { "Rechnung" }, self.number),
            facts,
            intro: format!("Lesbare Ansicht der {}. Maßgeblich sind die Daten in der XML-Datei.", self.format_name()),
            items: self.lines.iter().enumerate().map(|(i, l)| [(i + 1).to_string(), l.text.clone(), format!("{} {}", num(&l.qty), unit_name(&l.unit)).trim().to_string(), num(&l.price), e(l.net)]).collect(),
            sums,
            outro: reasons.into_iter().chain([self.terms.clone()]).chain(self.notes.iter().cloned()).filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n\n"),
            stamp: self.format_name().into(),
            qr: None,
            zahlteil: None,
            logo: None,
        })
    }
}

fn out_iban(e: &EInvoice) -> String {
    e.iban.replace(' ', "").to_uppercase()
}

pub const EU: &[&str] = &["AT", "BE", "BG", "CY", "CZ", "DK", "EE", "ES", "FI", "FR", "GR", "EL", "HR", "HU", "IE", "IT", "LT", "LU", "LV", "MT", "NL", "PL", "PT", "RO", "SE", "SI", "SK"];

const UNITS: &[(&str, &str, &[&str])] = &[
    ("HUR", "Std.", &["std", "stunde", "stunden", "h"]),
    ("DAY", "Tage", &["tag", "tage", "pt"]),
    ("MON", "Monate", &["monat", "monate", "mon"]),
    ("ANN", "Jahre", &["jahr", "jahre"]),
    ("H87", "Stück", &["stk", "stück", "st"]),
    ("KMT", "km", &["km", "kilometer"]),
    ("KGM", "kg", &["kg"]),
    ("MTR", "m", &["m", "meter"]),
    ("MTK", "m²", &["m²", "qm", "m2"]),
    ("LTR", "l", &["l", "liter"]),
    ("LS", "pauschal", &["pauschal", "pauschale", "psch"]),
    ("C62", "", &[]),
];
fn unit_code(u: &str) -> &'static str {
    let u = u.trim().trim_end_matches('.').to_lowercase();
    UNITS.iter().find(|x| x.2.contains(&u.as_str())).map(|x| x.0).unwrap_or("C62")
}
fn unit_name(code: &str) -> &str {
    UNITS.iter().find(|x| x.0 == code).map(|x| x.1).unwrap_or(code)
}

// ---------- Schreiben ----------

fn dec(c: Cents) -> String {
    format!("{}{}.{:02}", if c < 0 { "-" } else { "" }, c.abs() / 100, c.abs() % 100)
}
fn dec_qty(q: i64) -> String {
    let s = format!("{}{}.{:03}", if q < 0 { "-" } else { "" }, q.abs() / 1000, q.abs() % 1000);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Kleiner XML-Schreiber, der Sonderzeichen immer maskiert
#[derive(Default)]
pub struct Xml(pub String);
impl Xml {
    pub fn esc(s: &str) -> String {
        s.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
    }
    pub fn el(&mut self, tag: &str, value: &str) {
        if !value.is_empty() {
            self.at(tag, "", value);
        }
    }
    pub fn at(&mut self, tag: &str, attr: &str, value: &str) {
        self.0.push_str(&format!("<{tag}{}{attr}>{}</{tag}>", if attr.is_empty() { "" } else { " " }, Self::esc(value)));
    }
    pub fn wrap(&mut self, tag: &str, f: impl FnOnce(&mut Xml)) {
        self.0.push_str(&format!("<{tag}>"));
        f(self);
        self.0.push_str(&format!("</{tag}>"));
    }
}

pub fn to_xml(e: &EInvoice) -> String {
    let date = |x: &mut Xml, tag: &str, d: &str| x.wrap(tag, |x| x.at("udt:DateTimeString", "format=\"102\"", &d.replace('-', "")));
    let party = |x: &mut Xml, tag: &str, p: &Party, seller: bool| {
        x.wrap(tag, |x| {
            x.el("ram:Name", &p.name);
            if seller {
                x.wrap("ram:DefinedTradeContact", |x| {
                    x.el("ram:PersonName", &p.contact);
                    x.wrap("ram:TelephoneUniversalCommunication", |x| x.el("ram:CompleteNumber", &p.phone));
                    x.wrap("ram:EmailURIUniversalCommunication", |x| x.el("ram:URIID", &p.email));
                });
            }
            x.wrap("ram:PostalTradeAddress", |x| {
                x.el("ram:PostcodeCode", &p.zip);
                x.el("ram:LineOne", &p.street);
                x.el("ram:CityName", &p.city);
                x.el("ram:CountryID", &p.country);
            });
            if !p.email.is_empty() {
                x.wrap("ram:URIUniversalCommunication", |x| x.at("ram:URIID", "schemeID=\"EM\"", &p.email));
            }
            for (id, scheme) in [(&p.tax_no, "FC"), (&p.vat_id, "VA")] {
                if !id.is_empty() {
                    x.wrap("ram:SpecifiedTaxRegistration", |x| x.at("ram:ID", &format!("schemeID=\"{scheme}\""), id));
                }
            }
        });
    };
    let mut x = Xml("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rsm:CrossIndustryInvoice xmlns:rsm=\"urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100\" xmlns:ram=\"urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100\" xmlns:qdt=\"urn:un:unece:uncefact:data:standard:QualifiedDataType:100\" xmlns:udt=\"urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100\">".into());
    x.wrap("rsm:ExchangedDocumentContext", |x| {
        x.wrap("ram:BusinessProcessSpecifiedDocumentContextParameter", |x| x.el("ram:ID", PROCESS));
        x.wrap("ram:GuidelineSpecifiedDocumentContextParameter", |x| x.el("ram:ID", &e.profile));
    });
    x.wrap("rsm:ExchangedDocument", |x| {
        x.el("ram:ID", &e.number);
        x.el("ram:TypeCode", &e.type_code);
        date(x, "ram:IssueDateTime", &e.date);
        for n in &e.notes {
            x.wrap("ram:IncludedNote", |x| x.el("ram:Content", n));
        }
    });
    x.wrap("rsm:SupplyChainTradeTransaction", |x| {
        for (i, l) in e.lines.iter().enumerate() {
            x.wrap("ram:IncludedSupplyChainTradeLineItem", |x| {
                x.wrap("ram:AssociatedDocumentLineDocument", |x| x.el("ram:LineID", &(i + 1).to_string()));
                x.wrap("ram:SpecifiedTradeProduct", |x| {
                    let (name, more) = l.text.split_once('\n').unwrap_or((&l.text, ""));
                    x.el("ram:Name", name.trim());
                    x.el("ram:Description", more.trim());
                });
                x.wrap("ram:SpecifiedLineTradeAgreement", |x| x.wrap("ram:NetPriceProductTradePrice", |x| x.el("ram:ChargeAmount", &l.price)));
                x.wrap("ram:SpecifiedLineTradeDelivery", |x| x.at("ram:BilledQuantity", &format!("unitCode=\"{}\"", l.unit), &l.qty));
                x.wrap("ram:SpecifiedLineTradeSettlement", |x| {
                    x.wrap("ram:ApplicableTradeTax", |x| {
                        x.el("ram:TypeCode", "VAT");
                        x.el("ram:CategoryCode", &l.category);
                        x.el("ram:RateApplicablePercent", &l.rate.text());
                    });
                    x.wrap("ram:SpecifiedTradeSettlementLineMonetarySummation", |x| x.el("ram:LineTotalAmount", &dec(l.net)));
                });
            });
        }
        x.wrap("ram:ApplicableHeaderTradeAgreement", |x| {
            x.el("ram:BuyerReference", &e.reference);
            party(x, "ram:SellerTradeParty", &e.seller, true);
            party(x, "ram:BuyerTradeParty", &e.buyer, false);
        });
        x.wrap("ram:ApplicableHeaderTradeDelivery", |x| {
            // Bei Lieferungen in die EU ist das Bestimmungsland Pflicht
            if e.taxes.iter().any(|t| t.category == "K") {
                x.wrap("ram:ShipToTradeParty", |x| {
                    x.wrap("ram:PostalTradeAddress", |x| {
                        x.el("ram:PostcodeCode", &e.buyer.zip);
                        x.el("ram:LineOne", &e.buyer.street);
                        x.el("ram:CityName", &e.buyer.city);
                        x.el("ram:CountryID", &e.buyer.country);
                    })
                });
            }
            if !e.service_date.is_empty() {
                x.wrap("ram:ActualDeliverySupplyChainEvent", |x| date(x, "ram:OccurrenceDateTime", &e.service_date));
            }
        });
        x.wrap("ram:ApplicableHeaderTradeSettlement", |x| {
            x.el("ram:PaymentReference", &e.number);
            x.el("ram:InvoiceCurrencyCode", &e.currency);
            x.wrap("ram:SpecifiedTradeSettlementPaymentMeans", |x| {
                x.el("ram:TypeCode", "58");
                x.wrap("ram:PayeePartyCreditorFinancialAccount", |x| {
                    x.el("ram:IBANID", &e.iban);
                    x.el("ram:AccountName", &e.seller.name);
                });
                if !e.bic.is_empty() {
                    x.wrap("ram:PayeeSpecifiedCreditorFinancialInstitution", |x| x.el("ram:BICID", &e.bic));
                }
            });
            for t in &e.taxes {
                x.wrap("ram:ApplicableTradeTax", |x| {
                    x.el("ram:CalculatedAmount", &dec(t.tax));
                    x.el("ram:TypeCode", "VAT");
                    x.el("ram:ExemptionReason", &t.reason);
                    x.el("ram:BasisAmount", &dec(t.base));
                    x.el("ram:CategoryCode", &t.category);
                    x.el("ram:RateApplicablePercent", &t.rate.text());
                });
            }
            if !e.terms.is_empty() || !e.due_date.is_empty() {
                x.wrap("ram:SpecifiedTradePaymentTerms", |x| {
                    x.el("ram:Description", &e.terms);
                    if !e.due_date.is_empty() {
                        date(x, "ram:DueDateDateTime", &e.due_date);
                    }
                });
            }
            x.wrap("ram:SpecifiedTradeSettlementHeaderMonetarySummation", |x| {
                x.el("ram:LineTotalAmount", &dec(e.line_total));
                x.el("ram:TaxBasisTotalAmount", &dec(e.net));
                x.at("ram:TaxTotalAmount", "currencyID=\"EUR\"", &dec(e.tax));
                x.el("ram:GrandTotalAmount", &dec(e.gross));
                x.el("ram:DuePayableAmount", &dec(e.due));
            });
            if !e.preceding.is_empty() {
                x.wrap("ram:InvoiceReferencedDocument", |x| x.el("ram:IssuerAssignedID", &e.preceding));
            }
        });
    });
    x.0.push_str("</rsm:CrossIndustryInvoice>\n");
    x.0
}

/// Baut die E-Rechnung zu einer eigenen Rechnung und nennt, was dafür noch fehlt.
pub fn from_invoice(c: &Connection, co: &Company, id: i64) -> Res<(EInvoice, Vec<String>)> {
    co.land.braucht("xrechnung")?;
    let v = row(c, "SELECT * FROM invoices WHERE id=? AND company_id=?", params![id, co.id])?.ok_or("Rechnung nicht gefunden.")?;
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").trim().to_string();
    if s(&v, "kind") == "angebot" {
        return Err("Angebote gibt es nicht als E-Rechnung.".into());
    }
    let mode = s(&v, "tax_mode");
    if mode == "drittland" {
        return Err("Für Kunden außerhalb der EU ist keine E-Rechnung vorgesehen. Verschicke das PDF.".into());
    }
    let k = row(c, "SELECT * FROM companies WHERE id=?", params![co.id])?.unwrap_or_default();
    let b = row(c, "SELECT * FROM contacts WHERE id=? AND company_id=?", params![v["contact_id"].as_i64(), co.id])?.unwrap_or_default();
    let items: Vec<Item> = serde_json::from_value(v["items"].clone()).unwrap_or_default();
    let t = invoices::totals(&items, &mode);
    let note = invoices::mode_note(co, &mode);
    let category = |rate: Satz| match mode.as_str() { "eudl" => "AE", "igl" => "K", "regel" if rate == 19.into() || rate == 7.into() => "S", _ => "E" };
    let reason = |rate: Satz| match category(rate) { "AE" => "Reverse charge: Steuerschuldnerschaft des Leistungsempfängers".into(), "K" => "Intra-community supply: Steuerfreie innergemeinschaftliche Lieferung".into(), "E" if note.is_empty() => "Steuerfreie Leistung nach § 4 UStG".to_string(), "E" => note.trim_end_matches('.').to_string(), _ => String::new() };
    let storno = s(&v, "kind") == "storno";
    let due_date = if storno { String::new() } else { s(&v, "due_date") };
    let e = EInvoice {
        syntax: "CII".into(),
        profile: XRECHNUNG.into(),
        type_code: if storno { "384" } else { "380" }.into(),
        number: s(&v, "number"),
        date: s(&v, "date"),
        service_date: s(&v, "service_date"),
        terms: if storno { "Storno, keine Zahlung nötig".into() } else if due_date.is_empty() { "Zahlbar sofort ohne Abzug".into() } else { format!("Zahlbar bis {} ohne Abzug", de(&due_date)) },
        due_date,
        currency: "EUR".into(),
        // Ohne Vorgabe des Kunden dient unsere Kundennummer als Referenz
        reference: [s(&b, "buyer_ref"), s(&b, "debtor_no")].into_iter().find(|x| !x.is_empty()).unwrap_or_default(),
        notes: [s(&v, "intro"), note.to_string(), s(&v, "outro")].into_iter().filter(|x| !x.is_empty()).collect(),
        seller: Party {
            name: invoices::legal_name(co, &s(&k, "legal_form")),
            contact: if s(&k, "owner").is_empty() { co.name.clone() } else { s(&k, "owner") },
            phone: s(&k, "phone"), email: s(&k, "email"), street: s(&k, "street"), zip: s(&k, "zip"), city: s(&k, "city"), country: s(&k, "country"), vat_id: s(&k, "vat_id").replace(' ', ""), tax_no: s(&k, "tax_no"),
        },
        buyer: Party { name: s(&b, "name"), email: s(&b, "email"), street: s(&b, "street"), zip: s(&b, "zip"), city: s(&b, "city"), country: s(&b, "country"), vat_id: s(&b, "vat_id").replace(' ', ""), ..Default::default() },
        iban: s(&k, "iban").replace(' ', ""),
        bic: s(&k, "bic").replace(' ', ""),
        preceding: match v["cancels"].as_i64() { Some(i) => text(c, "SELECT number FROM invoices WHERE id=?", params![i])?, None => String::new() },
        lines: items.iter().map(|i| {
            let rate = if mode == "regel" { i.rate } else { Satz::NULL };
            // Der Einzelpreis darf nicht negativ sein (BR-27). Das Vorzeichen wandert deshalb in die Menge, der Betrag der Position bleibt gleich.
            let (qty, price) = if i.price < 0 { (-i.qty, -i.price) } else { (i.qty, i.price) };
            Line { text: i.text.trim().into(), qty: dec_qty(qty), unit: unit_code(&i.unit).into(), price: dec(price), net: i.net(), category: category(rate).into(), rate: rate.into() }
        }).collect(),
        taxes: t.taxes.iter().map(|(r, n, x)| Tax { category: category(*r).into(), rate: (*r).into(), base: *n, tax: *x, reason: reason(*r) }).collect(),
        line_total: t.net, net: t.net, tax: t.gross - t.net, gross: t.gross, due: t.gross,
        ..Default::default()
    };
    let mut miss = vec![];
    let mut need = |ok: bool, what: &str| if !ok { miss.push(what.to_string()) };
    need(e.seller.phone.chars().filter(|c| c.is_ascii_digit()).count() >= 3, "deine Telefonnummer (Einstellungen)");
    need(e.seller.email.contains('@'), "deine E-Mail-Adresse (Einstellungen)");
    need(!e.seller.zip.is_empty() && !e.seller.city.is_empty(), "deine Postleitzahl und dein Ort (Einstellungen)");
    need(!e.iban.is_empty(), "deine IBAN (Einstellungen)");
    need(!e.seller.vat_id.is_empty() || !e.seller.tax_no.is_empty(), "deine Steuernummer (Einstellungen)");
    need(e.buyer.email.contains('@'), "die E-Mail-Adresse des Kunden");
    need(!e.buyer.zip.is_empty() && !e.buyer.city.is_empty(), "Postleitzahl und Ort des Kunden");
    need(!e.reference.is_empty(), "die Referenz des Kunden (Leitweg-ID oder Kundennummer)");
    if matches!(mode.as_str(), "eudl" | "igl") {
        need(!e.seller.vat_id.is_empty(), "deine USt-IdNr. (Einstellungen)");
        need(!e.buyer.vat_id.is_empty(), "die USt-IdNr. des Kunden");
    }
    Ok((e, miss))
}

/// Datei der E-Rechnung. Beim ersten Mal entsteht sie und bleibt danach unverändert.
pub fn file(c: &Connection, co: &Company, id: i64) -> Res<(String, Vec<u8>)> {
    use rusqlite::OptionalExtension;
    let stored = c.query_row("SELECT f.name, f.bytes FROM invoices i JOIN files f ON f.id=i.xml_file_id WHERE i.id=? AND i.company_id=?", params![id, co.id], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(db::e)?;
    if let Some(f) = stored {
        return Ok(f);
    }
    if text(c, "SELECT status FROM invoices WHERE id=? AND company_id=?", params![id, co.id])? == "entwurf" {
        return Err("Stelle die Rechnung zuerst, dann bekommt sie ihre Nummer.".into());
    }
    let (e, miss) = from_invoice(c, co, id)?;
    if !miss.is_empty() {
        return Err(format!("Für die E-Rechnung fehlt noch: {}.", miss.join(", ")));
    }
    let xml = to_xml(&e);
    // Gegenprobe: Die fertige Datei wird gelesen und nachgerechnet, bevor sie jemand bekommt
    let back = parse(xml.as_bytes())?;
    let bad: Vec<String> = back.problems().into_iter().filter(|p| !p.starts_with("Innergemeinschaftliche") && !p.starts_with("Der Lieferant sitzt")).collect();
    if back.gross != e.gross || back.lines.len() != e.lines.len() || !bad.is_empty() {
        return Err(format!("Die E-Rechnung besteht die Gegenprobe nicht und wurde nicht erstellt. {}", bad.join(" ")));
    }
    let name = format!("{}.xml", e.number);
    let file = documents::store_file(c, co, &name, "application/xml", xml.as_bytes(), &Analysis { page_count: 1, ..Default::default() })?;
    exec(c, "UPDATE invoices SET xml_file_id=? WHERE id=?", params![file, id])?;
    audit(c, co.id, "erstellt", "rechnung", id, &format!("E-Rechnung {} im Format XRechnung erstellt", e.number), Value::Null)?;
    Ok((name, xml.into_bytes()))
}

/// Was für die E-Rechnung zu einer Rechnung noch fehlt, für die Anzeige
pub fn ready(c: &Connection, co: &Company, id: i64) -> Value {
    match from_invoice(c, co, id) {
        Ok((_, miss)) => json!({ "possible": true, "missing": miss }),
        Err(m) => json!({ "possible": false, "reason": m }),
    }
}

/// Liest eine Belegdatei. Bei E-Rechnungen kommen die Daten aus der Datei, sonst nur das Bild mit Text.
pub fn analyze(rec: &dyn Recognizer, data: &[u8], mime: &str) -> Res<(Analysis, Option<EInvoice>)> {
    if mime == "application/xml" {
        let e = parse(data)?;
        let mut an = rec.analyze(&e.view(), "application/pdf")?;
        an.method = format!("E-Rechnung ({})", e.format_name());
        an.unread.clear();
        return Ok((an, Some(e)));
    }
    let mut an = rec.analyze(data, mime)?;
    let e = if mime == "application/pdf" { embedded(data).map(|x| x.1) } else { None };
    if let Some(e) = &e {
        an.method = format!("E-Rechnung ({})", e.format_name());
        // Die Werte stehen in den Daten, die Texterkennung wird nicht gebraucht
        if !e.short_profile() {
            an.unread.clear();
        }
    }
    Ok((an, e.filter(|e| !e.short_profile())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn betraege_und_daten() {
        assert_eq!((cents("1234.5"), cents("0.005"), cents("-12.34"), cents("100"), cents("99.994")), (123450, 1, -1234, 10000, 9999));
        assert_eq!((day("20260131"), day("2026-01-31"), day("20261331")), ("2026-01-31".into(), "2026-01-31".into(), String::new()));
        assert_eq!((dec(-5), dec(123456), dec_qty(1500), dec_qty(2000), dec_qty(-500)), ("-0.05".into(), "1234.56".into(), "1.5".into(), "2".into(), "-0.5".into()));
        assert_eq!((percent("19.00"), percent("7")), (19.into(), 7.into()));
        assert_eq!((percent("8.1"), percent("4.90")), (Satz::zehntel(81), Satz::zehntel(49)));
        assert_eq!((unit_code("Std."), unit_code("Stück"), unit_code("Kiste")), ("HUR", "H87", "C62"));
    }

    #[test]
    fn schreibt_und_liest_dasselbe() {
        let e = EInvoice {
            syntax: "CII".into(), profile: XRECHNUNG.into(), type_code: "380".into(), number: "RE-1 & <2>".into(), date: "2026-12-01".into(), due_date: "2026-12-15".into(), service_date: "2026-11-30".into(), currency: "EUR".into(),
            seller: Party { name: "Müller & Söhne".into(), city: "Köln".into(), country: "DE".into(), vat_id: "DE123456789".into(), ..Default::default() },
            buyer: Party { name: "Kunde".into(), ..Default::default() },
            lines: vec![Line { text: "Beratung\nVor Ort".into(), qty: "1.5".into(), unit: "HUR".into(), price: "80.00".into(), net: 12000, category: "S".into(), rate: 19.into() }],
            taxes: vec![Tax { category: "S".into(), rate: 19.into(), base: 12000, tax: 2280, reason: String::new() }],
            line_total: 12000, net: 12000, tax: 2280, gross: 14280, due: 14280, ..Default::default()
        };
        let b = parse(to_xml(&e).as_bytes()).unwrap();
        assert_eq!((b.number.as_str(), b.seller.name.as_str(), b.gross, b.due_date.as_str(), b.lines[0].text.as_str()), ("RE-1 & <2>", "Müller & Söhne", 14280, "2026-12-15", "Beratung\nVor Ort"));
        assert!(b.problems().is_empty(), "{:?}", b.problems());
        let mut wrong = b.clone();
        wrong.tax = 2281;
        assert!(wrong.problems().len() >= 2);
    }

    #[test]
    fn fremde_dateien_bekommen_eine_klare_antwort() {
        assert!(parse(b"<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:camt.053.001.08\"/>").unwrap_err().contains("Bank"));
        assert!(parse(b"<html/>").unwrap_err().contains("keine E-Rechnung"));
        assert!(parse(b"<!DOCTYPE x [<!ENTITY a \"b\">]><Invoice>&a;</Invoice>").is_err());
        assert!(embedded(b"%PDF-1.4 kaputt /Filespec").is_none());
    }
}
