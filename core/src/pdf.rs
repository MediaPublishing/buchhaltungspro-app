//! Kleiner PDF-Erzeuger mit den eingebauten Standardschriften. Maße in Punkt, Ursprung oben links.
use crate::{
    datev,
    db::Company,
    logo::{self, Bild},
    qrrechnung,
    reports::{Cell, Report},
};

pub const W: f64 = 595.0;
pub const H: f64 = 842.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Font {
    Sans,
    Bold,
    Mono,
    Serif,
}

const SANS: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667,
    556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722,
    500, 500, 500, 334, 260, 334, 584,
];
const BOLD: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722,
    611, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556, 278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778,
    556, 556, 500, 389, 280, 389, 584,
];

fn char_width(c: char, f: Font) -> f64 {
    if f == Font::Mono {
        return 600.0;
    }
    let table = if f == Font::Bold { &BOLD } else { &SANS };
    let base = match c {
        'ä' | 'á' | 'à' | 'â' => 'a',
        'ö' | 'ó' | 'ô' => 'o',
        'ü' | 'ú' | 'û' => 'u',
        'é' | 'è' | 'ê' | '€' | '§' | '–' => 'e',
        'Ä' => 'A',
        'Ö' => 'O',
        'Ü' => 'U',
        'ß' => 'b',
        '„' | '“' | '”' => '(',
        '·' | '’' => '.',
        '×' => '+',
        c => c,
    };
    let i = base as u32;
    if (32..127).contains(&i) { table[(i - 32) as usize] as f64 } else { 556.0 }
}

pub fn width(s: &str, size: f64, f: Font) -> f64 {
    s.chars().map(|c| char_width(c, f)).sum::<f64>() * size / 1000.0
}

#[derive(Default)]
pub struct Pdf {
    pages: Vec<String>,
    /// Bilder mit der Seite, auf der sie stehen. Ohne Bild sieht die Datei Byte für Byte so aus wie vor dieser Funktion.
    bilder: Vec<(usize, Bild)>,
}

pub type Rgb = (f64, f64, f64);
pub const INK: Rgb = (0.09, 0.13, 0.13);
pub const GREY: Rgb = (0.42, 0.47, 0.47);
pub const ACCENT: Rgb = (0.05, 0.36, 0.34);

impl Pdf {
    pub fn new() -> Self {
        Pdf { pages: vec![String::new()], bilder: vec![] }
    }
    pub fn add_page(&mut self) {
        self.pages.push(String::new());
    }
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }
    fn out(&mut self, s: String) {
        let p = self.pages.last_mut().expect("mindestens eine Seite");
        p.push_str(&s);
        p.push('\n');
    }
    pub fn text(&mut self, x: f64, y: f64, size: f64, f: Font, color: Rgb, s: &str) {
        // Die Standardschriften kennen nur westeuropäische Zeichen. „ć“ steht als „c“ da, nicht als Fragezeichen.
        let known = |c: char| c == '?' || datev::encode(&c.to_string()) != b"?";
        let s: String = s.chars().map(|c| if known(c) { c.to_string() } else { Some(crate::sepa::latin(&c.to_string(), false).0).filter(|t| !t.is_empty()).unwrap_or_else(|| "?".into()) }).collect();
        let hex: String = datev::encode(&s).iter().map(|b| format!("{b:02X}")).collect();
        let n = match f { Font::Sans => 1, Font::Bold => 2, Font::Mono => 3, Font::Serif => 4 };
        self.out(format!("BT /F{n} {size} Tf {:.3} {:.3} {:.3} rg 1 0 0 1 {x:.2} {:.2} Tm <{hex}> Tj ET", color.0, color.1, color.2, H - y));
    }
    pub fn right(&mut self, x: f64, y: f64, size: f64, f: Font, color: Rgb, s: &str) {
        self.text(x - width(s, size, f), y, size, f, color, s);
    }
    pub fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, w: f64, c: Rgb) {
        self.out(format!("{:.3} {:.3} {:.3} RG {w} w {x1:.2} {:.2} m {x2:.2} {:.2} l S", c.0, c.1, c.2, H - y1, H - y2));
    }
    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, c: Rgb) {
        self.out(format!("{:.3} {:.3} {:.3} rg {x:.2} {:.2} {w:.2} {h:.2} re f", c.0, c.1, c.2, H - y - h));
    }
    /// Bild auf die aktuelle Seite, linke obere Ecke und Größe in Punkt
    pub fn bild(&mut self, x: f64, y: f64, w: f64, h: f64, b: &Bild) {
        self.bilder.push((self.pages.len() - 1, b.clone()));
        let n = self.bilder.len();
        self.out(format!("q {w:.2} 0 0 {h:.2} {x:.2} {:.2} cm /Im{n} Do Q", H - y - h));
    }
    /// Umbruch nach Wörtern, liefert die nächste freie Höhe.
    #[allow(clippy::too_many_arguments)]
    pub fn paragraph(&mut self, x: f64, mut y: f64, max: f64, size: f64, f: Font, c: Rgb, s: &str) -> f64 {
        for l in wrap(s, max, size, f) {
            self.text(x, y, size, f, c, &l);
            y += size * 1.42;
        }
        y
    }
    pub fn finish(self) -> Vec<u8> {
        let n = self.pages.len();
        let mut objs: Vec<Vec<u8>> = vec![b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()];
        let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 7 + i * 2)).collect();
        objs.push(format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")).into_bytes());
        for name in ["Helvetica", "Helvetica-Bold", "Courier", "Times-Roman"] {
            objs.push(format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>").into_bytes());
        }
        // Bilder stehen hinter den Seiten, damit deren Nummern gleich bleiben
        let (mut anhang, mut verweise) = (vec![], vec![String::new(); n]);
        for (i, (seite, b)) in self.bilder.iter().enumerate() {
            let nr = 7 + n * 2 + anhang.len();
            verweise[*seite].push_str(&format!("/Im{} {nr} 0 R ", i + 1));
            anhang.extend(bild_objekte(b, nr));
        }
        for (i, p) in self.pages.iter().enumerate() {
            let bilder = if verweise[i].is_empty() { String::new() } else { format!(" /XObject << {}>>", verweise[i]) };
            objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {W} {H}] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R /F4 6 0 R >>{bilder} >> /Contents {} 0 R >>", 8 + i * 2).into_bytes());
            objs.push(format!("<< /Length {} >>\nstream\n{p}endstream", p.len()).into_bytes());
        }
        objs.extend(anhang);
        let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offs = vec![];
        for (i, o) in objs.iter().enumerate() {
            offs.push(out.len());
            out.extend(format!("{} 0 obj\n", i + 1).bytes());
            out.extend(o);
            out.extend(b"\nendobj\n");
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).bytes());
        for o in offs {
            out.extend(format!("{o:010} 00000 n \n").bytes());
        }
        out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).bytes());
        out
    }
}

/// Ein Bild als PDF-Objekte ab der Nummer `nr`: die Farben und, wenn etwas durchsichtig ist, die Deckkraft als zweites Bild.
fn bild_objekte(b: &Bild, nr: usize) -> Vec<Vec<u8>> {
    let teil = |farben: usize, art, raum: &str, daten: &[u8], mehr: &str| {
        // PDF liest die gepackten Zeilen eines PNG unverändert
        let z = logo::zeilen(b.breite, b.hoehe, art, daten);
        let w = b.breite;
        let mut o = format!("<< /Type /XObject /Subtype /Image /Width {w} /Height {} /ColorSpace /{raum} /BitsPerComponent 8 /Filter /FlateDecode /DecodeParms << /Predictor 15 /Colors {farben} /BitsPerComponent 8 /Columns {w} >>{mehr} /Length {} >>\nstream\n", b.hoehe, z.len()).into_bytes();
        o.extend(z);
        o.extend(b"\nendstream");
        o
    };
    let farbe: Vec<u8> = b.rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    let deckkraft: Vec<u8> = b.rgba.chunks_exact(4).map(|p| p[3]).collect();
    if deckkraft.iter().all(|a| *a == 255) {
        return vec![teil(3, png::ColorType::Rgb, "DeviceRGB", &farbe, "")];
    }
    vec![teil(3, png::ColorType::Rgb, "DeviceRGB", &farbe, &format!(" /SMask {} 0 R", nr + 1)), teil(1, png::ColorType::Grayscale, "DeviceGray", &deckkraft, "")]
}

/// Umbruch wie `wrap`, trennt aber auch ein einzelnes Wort, das allein zu breit ist.
fn wrap_eng(s: &str, max: f64, size: f64, f: Font) -> Vec<String> {
    let mut out = vec![];
    for l in wrap(s, max, size, f) {
        let mut cur = String::new();
        for z in l.chars() {
            if !cur.is_empty() && width(&format!("{cur}{z}"), size, f) > max {
                out.push(std::mem::take(&mut cur));
            }
            cur.push(z);
        }
        out.push(cur);
    }
    out
}

/// Firmenname und Inhaber links neben einem Logo
struct Kopf {
    size: f64,
    abstand: f64,
    name: Vec<String>,
    inhaber: Vec<String>,
}

/// Der Name wird erst kleiner, dann bricht er um. Beides endet über der Absenderzeile, sonst gibt es kein Ergebnis.
fn kopf_neben_logo(name: &str, owner: &str, max: f64) -> Option<Kopf> {
    let inhaber = if owner.is_empty() { vec![] } else { wrap_eng(owner, max, 9.0, Font::Sans) };
    let unten = if owner.is_empty() { 0.0 } else { 15.0 + (inhaber.len() - 1) as f64 * 11.0 };
    (7..=17).rev().map(f64::from).find_map(|size| {
        let zeilen = wrap_eng(name, max, size, Font::Bold);
        let abstand = if size < 11.0 { size * 1.27 } else { 14.0 };
        let passt = (size <= 11.0 || zeilen.len() == 1) && 58.0 + (zeilen.len() - 1) as f64 * abstand + unten <= 124.0;
        passt.then(|| Kopf { size, abstand, name: zeilen, inhaber: inhaber.clone() })
    })
}

pub fn wrap(s: &str, max: f64, size: f64, f: Font) -> Vec<String> {
    let mut out = vec![];
    for para in s.split('\n') {
        let mut cur = String::new();
        for w in para.split(' ') {
            let next = if cur.is_empty() { w.to_string() } else { format!("{cur} {w}") };
            if !cur.is_empty() && width(&next, size, f) > max {
                out.push(std::mem::replace(&mut cur, w.to_string()));
            } else {
                cur = next;
            }
        }
        out.push(cur);
    }
    out
}

/// Text auf eine Breite kürzen.
fn fit(s: &str, max: f64, size: f64, f: Font) -> String {
    if width(s, size, f) <= max {
        return s.into();
    }
    let mut t = s.to_string();
    while !t.is_empty() && width(&t, size, f) + width("...", size, f) > max {
        t.pop();
    }
    format!("{}...", t.trim_end())
}

/// Auswertung als mehrseitige Tabelle.
pub fn report(co: &Company, r: &Report) -> Vec<u8> {
    let mut p = Pdf::new();
    let (l, rgt) = (42.0, W - 42.0);
    let size = 8.6;
    let show = |c: &Cell| match c { Cell::T(s) => s.clone(), Cell::M(v) => co.land.zahl(*v) };
    // Zahlenspalten nach Inhalt, Textspalten teilen sich den Rest nach Bedarf
    let mut w: Vec<f64> = r.columns.iter().enumerate().map(|(i, c)| {
        let widest = r.rows.iter().filter(|x| x.kind != "head").filter_map(|x| x.cells.get(i)).map(|x| width(&show(x), size, Font::Bold)).fold(width(&c.label, 7.6, Font::Bold), f64::max);
        widest + 14.0
    }).collect();
    let avail = rgt - l;
    let num: f64 = w.iter().zip(&r.columns).filter(|(_, c)| c.num).map(|(w, _)| w).sum();
    let txt: f64 = w.iter().zip(&r.columns).filter(|(_, c)| !c.num).map(|(w, _)| w).sum();
    for (x, c) in w.iter_mut().zip(&r.columns) {
        if !c.num {
            *x *= (avail - num) / txt;
        }
    }
    let head = |p: &mut Pdf| {
        p.text(l, 46.0, 8.5, Font::Sans, GREY, &co.name);
        p.right(rgt, 46.0, 8.5, Font::Sans, GREY, &format!("Beträge in {}", co.regeln().waehrung));
        p.text(l, 70.0, 16.0, Font::Bold, INK, &r.title);
        p.text(l, 86.0, 9.5, Font::Sans, GREY, &r.subtitle);
        let mut x = l;
        for (i, c) in r.columns.iter().enumerate() {
            if c.num { p.right(x + w[i], 112.0, 7.6, Font::Bold, GREY, &c.label) } else { p.text(x, 112.0, 7.6, Font::Bold, GREY, &c.label) }
            x += w[i];
        }
        p.line(l, 118.0, rgt, 118.0, 0.8, INK);
        133.0
    };
    let mut y = head(&mut p);
    for row in &r.rows {
        if y > H - 64.0 {
            p.add_page();
            y = head(&mut p);
        }
        let (font, color) = match row.kind { "head" | "sum" | "total" => (Font::Bold, INK), "detail" => (Font::Sans, GREY), _ => (Font::Sans, INK) };
        if row.kind == "head" {
            y += 5.0;
        }
        if row.kind == "sum" || row.kind == "total" {
            p.line(l, y - 9.5, rgt, y - 9.5, if row.kind == "total" { 0.9 } else { 0.4 }, INK);
        }
        let mut x = l;
        let indent = if row.kind == "detail" { 12.0 } else { 0.0 };
        for (i, c) in row.cells.iter().enumerate() {
            let s = show(c);
            if r.columns.get(i).is_some_and(|c| c.num) {
                p.right(x + w[i], y, size, font, color, &s);
            } else {
                let room = if row.kind == "head" && i == 0 && row.cells[1..].iter().all(|c| show(c).is_empty()) { avail } else { w[i] - 6.0 - indent };
                p.text(x + indent, y, size, font, color, &fit(&s, room, size, font));
            }
            x += w[i];
        }
        y += if row.kind == "sum" { 17.0 } else { 14.0 };
    }
    y += 10.0;
    for n in &r.notes {
        if y > H - 70.0 {
            p.add_page();
            y = 60.0;
        }
        y = p.paragraph(l, y, avail, 7.8, Font::Sans, GREY, n) + 2.0;
    }
    footer(&mut p, &format!("Erstellt mit Buchhaltungspro am {}", crate::db::de(&crate::db::today())));
    p.finish()
}

fn footer(p: &mut Pdf, text: &str) {
    let n = p.page_count();
    for (i, page) in p.pages.iter_mut().enumerate() {
        let mut one = Pdf { pages: vec![std::mem::take(page)], bilder: vec![] };
        one.text(42.0, H - 30.0, 7.4, Font::Sans, GREY, text);
        one.right(W - 42.0, H - 30.0, 7.4, Font::Sans, GREY, &format!("Seite {} von {n}", i + 1));
        *page = one.pages.remove(0);
    }
}

#[derive(Default)]
pub struct Letter {
    /// Absender
    pub name: String,
    pub owner: String,
    pub street: String,
    pub place: String,
    pub contact: String,
    pub tax_line: String,
    pub bank_line: String,
    pub to: Vec<String>,
    pub title: String,
    pub facts: Vec<(String, String)>,
    pub intro: String,
    /// Pos, Text, Menge, Einzelpreis, Gesamt
    pub items: Vec<[String; 5]>,
    pub sums: Vec<(String, String, bool)>,
    pub outro: String,
    pub stamp: String,
    /// Inhalt des GiroCodes neben den Summen
    pub qr: Option<String>,
    /// Zahlteil der Schweizer QR-Rechnung am unteren Rand
    pub zahlteil: Option<qrrechnung::QrRechnung>,
    /// Firmenlogo oben rechts auf der ersten Seite
    pub logo: Option<Bild>,
}

/// Geschäftsbrief für Rechnung, Angebot, Storno und Mahnung.
pub fn letter(d: &Letter) -> Vec<u8> {
    let mut p = Pdf::new();
    let (l, r) = (62.0, W - 52.0);
    // Über einem Zahlteil rückt die Fußzeile nach oben
    let foot_at = |p: &mut Pdf, lift: f64| {
        p.line(l, H - 74.0 - lift, r, H - 74.0 - lift, 0.5, (0.8, 0.84, 0.83));
        let col = (r - l) / 3.0;
        let a = [vec![d.name.clone(), d.street.clone(), d.place.clone()], d.contact.split('\n').chain(d.tax_line.split('\n')).map(String::from).collect(), d.bank_line.split('\n').map(String::from).collect()];
        for (i, lines) in a.iter().enumerate() {
            for (n, s) in lines.iter().filter(|s| !s.is_empty()).take(4).enumerate() {
                p.text(l + col * i as f64, H - 60.0 - lift + n as f64 * 10.0, 7.4, Font::Sans, GREY, &fit(s, col - 8.0, 7.4, Font::Sans));
            }
        }
    };
    let foot = |p: &mut Pdf| foot_at(p, 0.0);
    p.rect(0.0, 0.0, W, 5.0, ACCENT);
    // Ein langer Firmenname wird kleiner und bricht notfalls um, damit er auf dem Blatt bleibt
    let name = |p: &mut Pdf| {
        let size = (11..=17).rev().map(f64::from).find(|s| width(&d.name, *s, Font::Bold) <= r - l).unwrap_or(11.0);
        let lines = wrap(&d.name, r - l, size, Font::Bold);
        for (i, s) in lines.iter().enumerate() {
            p.text(l, 58.0 + i as f64 * 14.0, size, Font::Bold, ACCENT, s);
        }
        (lines.len() - 1) as f64 * 14.0
    };
    // Das Logo steht rechtsbündig in seinem festen Bereich, der über der Absenderzeile endet. Name und Inhaber bekommen die Breite links davon.
    // Ist der Name selbst dafür zu lang, bleibt das Logo weg. Der Name ist Pflicht, das Logo nicht.
    let mit_logo = d.logo.as_ref().and_then(|b| kopf_neben_logo(&d.name, &d.owner, r - l - b.mass().0 - 14.0).map(|k| (b, k)));
    if let Some((b, k)) = mit_logo {
        let (bw, bh) = b.mass();
        p.bild(r - bw, 56.0 - bh / 2.0, bw, bh, b);
        for (i, s) in k.name.iter().enumerate() {
            p.text(l, 58.0 + i as f64 * k.abstand, k.size, Font::Bold, ACCENT, s);
        }
        for (i, s) in k.inhaber.iter().enumerate() {
            p.text(l, 73.0 + (k.name.len() - 1) as f64 * k.abstand + i as f64 * 11.0, 9.0, Font::Sans, GREY, s);
        }
    } else {
        let extra = name(&mut p);
        if !d.owner.is_empty() {
            p.text(l, 73.0 + extra, 9.0, Font::Sans, GREY, &d.owner);
        }
    }
    p.text(l, 138.0, 7.0, Font::Sans, GREY, &fit(&format!("{} · {} · {}", d.name, d.street, d.place), r - l, 7.0, Font::Sans));
    // Die Anschrift endet vor den Angaben zur Rechnung, die bei 368 beginnen
    let to: Vec<String> = d.to.iter().filter(|s| !s.is_empty()).flat_map(|s| wrap(s, 368.0 - l - 12.0, 10.5, Font::Sans)).collect();
    for (i, s) in to.iter().enumerate() {
        p.text(l, 156.0 + i as f64 * 14.0, 10.5, Font::Sans, INK, s);
    }
    for (i, (k, v)) in d.facts.iter().enumerate() {
        let y = 156.0 + i as f64 * 14.0;
        p.text(368.0, y, 9.0, Font::Sans, GREY, k);
        p.right(r, y, 9.0, Font::Sans, INK, v);
    }
    // Mit Zahlteil beginnt der Text höher. So passt eine kurze Rechnung auf eine Seite.
    let mut y = f64::max(if d.zahlteil.is_some() { 232.0 } else { 262.0 }, 156.0 + to.len() as f64 * 14.0 + 6.0);
    p.text(l, y, 15.0, Font::Bold, INK, &d.title);
    if !d.stamp.is_empty() {
        p.right(r, y, 11.0, Font::Bold, (0.72, 0.28, 0.16), &d.stamp);
    }
    y = p.paragraph(l, y + 24.0, r - l, 10.0, Font::Sans, INK, &d.intro) + 12.0;
    let table = |p: &mut Pdf, y: f64| {
        p.text(l, y, 8.0, Font::Bold, GREY, "Pos.");
        p.text(l + 28.0, y, 8.0, Font::Bold, GREY, "Leistung");
        p.right(r - 160.0, y, 8.0, Font::Bold, GREY, "Menge");
        p.right(r - 78.0, y, 8.0, Font::Bold, GREY, "Einzelpreis");
        p.right(r, y, 8.0, Font::Bold, GREY, "Gesamt");
        p.line(l, y + 6.0, r, y + 6.0, 0.8, INK);
        y + 21.0
    };
    if !d.items.is_empty() {
        y = table(&mut p, y);
        for it in &d.items {
            let lines = wrap(&it[1], r - l - 28.0 - 225.0, 9.5, Font::Sans);
            if y + lines.len() as f64 * 13.0 > H - 110.0 {
                foot(&mut p);
                p.add_page();
                y = table(&mut p, 70.0);
            }
            p.text(l, y, 9.5, Font::Sans, GREY, &it[0]);
            p.right(r - 160.0, y, 9.5, Font::Sans, INK, &it[2]);
            p.right(r - 78.0, y, 9.5, Font::Sans, INK, &it[3]);
            p.right(r, y, 9.5, Font::Sans, INK, &it[4]);
            for s in &lines {
                p.text(l + 28.0, y, 9.5, Font::Sans, INK, s);
                y += 13.0;
            }
            p.line(l, y - 4.0, r, y - 4.0, 0.3, (0.8, 0.84, 0.83));
            y += 11.0;
        }
    }
    let outro = wrap(&d.outro, r - l, 9.8, Font::Sans);
    if y + (d.sums.len() as f64 * 16.0).max(if d.qr.is_some() { 74.0 } else { 0.0 }) + outro.len() as f64 * 14.0 + 40.0 > H - 84.0 {
        foot(&mut p);
        p.add_page();
        y = 80.0;
    }
    y += 4.0;
    let code = d.qr.as_deref().and_then(crate::girocode::matrix);
    let top = y;
    if let Some(m) = &code {
        let dot = 74.0 / m.len() as f64;
        for (j, line) in m.iter().enumerate() {
            for (i, _) in line.iter().enumerate().filter(|x| *x.1) {
                p.rect(l + i as f64 * dot, top - 6.0 + j as f64 * dot, dot + 0.05, dot + 0.05, (0.0, 0.0, 0.0));
            }
        }
        p.text(l + 84.0, top + 6.0, 8.6, Font::Bold, INK, "Bequem bezahlen");
        for (i, s) in ["GiroCode mit der", "Banking-App scannen,", "Daten prüfen, fertig."].iter().enumerate() {
            p.text(l + 84.0, top + 19.0 + i as f64 * 11.0, 8.2, Font::Sans, GREY, s);
        }
    }
    for (k, v, strong) in &d.sums {
        let f = if *strong { Font::Bold } else { Font::Sans };
        let s = if *strong { 11.0 } else { 9.5 };
        if *strong {
            p.line(r - 220.0, y - 11.0, r, y - 11.0, 0.8, INK);
            y += 3.0;
        }
        p.text(r - 220.0, y, s, f, INK, k);
        p.right(r, y, s, f, INK, v);
        y += 16.0;
    }
    if code.is_some() {
        y = y.max(top + 70.0);
    }
    let end = p.paragraph(l, y + 18.0, r - l, 9.8, Font::Sans, INK, &d.outro);
    match &d.zahlteil {
        Some(q) => {
            let lift = qrrechnung::HOEHE - 14.0;
            // Passt der Zahlteil nicht mehr unter den Text, bekommt er eine eigene Seite
            if end + 6.0 < H - 74.0 - lift {
                foot_at(&mut p, lift);
            } else {
                foot(&mut p);
                p.add_page();
                let extra = name(&mut p);
                p.text(l, 84.0 + extra, 11.0, Font::Sans, INK, &format!("Zahlteil zu: {}", d.title));
            }
            qrrechnung::zeichnen(&mut p, q);
        }
        None => foot(&mut p),
    }
    p.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Jeder Text im PDF mit Lage, Größe und rechtem Rand
    fn texte(pdf: &[u8]) -> Vec<(f64, f64, f64, f64, String)> {
        String::from_utf8_lossy(pdf).lines().filter(|z| z.starts_with("BT ")).map(|z| {
            let w: Vec<&str> = z.split(' ').collect();
            let hex = w[15].trim_matches(['<', '>']);
            let s: String = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap() as char).collect();
            let (size, x, y) = (w[2].parse::<f64>().unwrap(), w[12].parse::<f64>().unwrap(), H - w[13].parse::<f64>().unwrap());
            (x, y, size, x + width(&s, size, if w[1] == "/F2" { Font::Bold } else { Font::Sans }), s)
        }).collect()
    }

    #[test]
    fn lange_namen_bleiben_auf_dem_blatt() {
        let brief = |name: &str, kunde: &str| letter(&Letter {
            name: name.into(), owner: "Inhaberin".into(), street: "Prüfweg 2".into(), place: "8000 Musterdorf".into(),
            to: vec![kunde.into(), "Weg 1".into(), "3000 Ort".into()], title: "Rechnung 7".into(), facts: vec![("Rechnungsnummer".into(), "7".into())], ..Letter::default()
        });
        // Übliche Namen stehen genau da, wo sie immer standen
        let t = texte(&brief("Prüfwerk Moser", "Kundin AG"));
        let wo = |t: &[(f64, f64, f64, f64, String)], s: &str| t.iter().find(|x| x.4 == s).map(|x| (x.0, x.1, x.2)).unwrap_or_else(|| panic!("{s} fehlt"));
        assert_eq!([wo(&t, "Prüfwerk Moser"), wo(&t, "Inhaberin"), wo(&t, "Kundin AG"), wo(&t, "Rechnung 7")], [(62.0, 58.0, 17.0), (62.0, 73.0, 9.0), (62.0, 156.0, 10.5), (62.0, 262.0, 15.0)]);
        let firma = "Prüfwerk für besonders lange Firmennamen mit Umlaut Äöü Moser Töchter";
        for name in [firma.to_string(), format!("{firma} und Partner Gesellschaft für Beratung im Handwerk mbH")] {
            let t = texte(&brief(&name, "Kundin mit einem ebenfalls sehr langen Namen für Sondermaschinen und Zubehör im Hochgebirge AG"));
            for x in &t {
                assert!(x.3 <= W - 51.0, "läuft aus dem Blatt: {x:?}");
                assert!(!(x.0 < 100.0 && (150.0..162.0).contains(&x.1) && x.3 > 362.0), "überdeckt die Angaben rechts: {x:?}");
            }
            // Nichts fehlt: Der Kopf ergibt wieder den ganzen Namen
            let kopf: Vec<&str> = t.iter().filter(|x| x.1 < 73.0 && x.4 != "Inhaberin").map(|x| x.4.as_str()).collect();
            assert_eq!(kopf.join(" "), name);
        }
    }

    #[test]
    fn umbruch_und_breite() {
        assert!((width("0,00", 10.0, Font::Sans) - 19.46).abs() < 0.01);
        assert_eq!(wrap("eins zwei drei", 45.0, 10.0, Font::Sans), vec!["eins zwei", "drei"]);
        let b = Pdf::new().finish();
        assert!(b.starts_with(b"%PDF-1.4") && b.ends_with(b"%%EOF\n"));
    }
}
