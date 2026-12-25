//! Liest den Text einer PDF-Seite samt Lage, ohne Betriebssystem. Windows nutzt das, weil es dafür kein Bordmittel gibt.
//! Auf dem Mac prüft ein Test, dass dabei dieselben Belegdaten herauskommen wie mit PDFKit.
use bp_core::extract::TextLine;
use pdf_extract::{output_doc_page, Dictionary, Document, MediaBox, Object, OutputDev, OutputError, Transform};
use std::panic::{catch_unwind, AssertUnwindSafe};

pub struct PdfText {
    doc: Document,
}

struct Glyph {
    x: f64,
    end: f64,
    base: f64,
    size: f64,
    text: String,
}

#[derive(Default)]
struct Collect(Vec<Glyph>);

impl OutputDev for Collect {
    fn begin_page(&mut self, _: u32, _: &MediaBox, _: Option<(f64, f64, f64, f64)>) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn output_character(&mut self, t: &Transform, width: f64, _: f64, font_size: f64, text: &str) -> Result<(), OutputError> {
        // Gedrehter Text, etwa am Seitenrand, gehört zu keiner Zeile
        if t.m12.abs() > 0.05 * t.m11.abs() || t.m11 * font_size <= 0.0 {
            return Ok(());
        }
        self.0.push(Glyph { x: t.m31, end: t.m31 + width * font_size * t.m11, base: t.m32, size: (font_size * t.m22).abs(), text: text.into() });
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}

fn number(doc: &Document, o: &Object) -> Option<f64> {
    match doc.dereference(o).ok()?.1 {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(r) => Some(*r as f64),
        _ => None,
    }
}

/// Eigenschaft einer Seite, notfalls von den übergeordneten Seitengruppen geerbt
fn inherited<'a>(doc: &'a Document, page: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    let mut d = page;
    for _ in 0..32 {
        if let Ok(o) = d.get(key) {
            return doc.dereference(o).ok().map(|x| x.1);
        }
        d = doc.dereference(d.get(b"Parent").ok()?).ok()?.1.as_dict().ok()?;
    }
    None
}

impl PdfText {
    /// Fehlerhafte Dateien bringen die Bibliothek manchmal aus dem Tritt. Dann übernimmt die Texterkennung.
    pub fn open(bytes: &[u8]) -> Option<PdfText> {
        let doc = catch_unwind(|| Document::load_mem(bytes).ok()).ok()??;
        (!doc.is_encrypted()).then_some(PdfText { doc })
    }

    /// Sichtbarer Bereich als x, y, Breite, Höhe. Bei gedrehten Seiten nichts, die liest die Texterkennung.
    fn area(&self, n: u32) -> Option<(f64, f64, f64, f64)> {
        let id = *self.doc.get_pages().get(&n)?;
        let page = self.doc.get_dictionary(id).ok()?;
        if inherited(&self.doc, page, b"Rotate").and_then(|r| number(&self.doc, r)).is_some_and(|r| r as i64 % 360 != 0) {
            return None;
        }
        let rect = |key: &[u8]| -> Option<(f64, f64, f64, f64)> {
            let v: Vec<f64> = inherited(&self.doc, page, key)?.as_array().ok()?.iter().filter_map(|o| number(&self.doc, o)).collect();
            let [a, b, c, d] = v[..] else { return None };
            Some((a.min(c), b.min(d), a.max(c), b.max(d)))
        };
        let m = rect(b"MediaBox")?;
        let c = rect(b"CropBox").map_or(m, |c| (c.0.max(m.0), c.1.max(m.1), c.2.min(m.2), c.3.min(m.3)));
        (c.2 - c.0 > 1.0 && c.3 - c.1 > 1.0).then_some((c.0, c.1, c.2 - c.0, c.3 - c.1))
    }

    /// Textzeilen einer Seite, gezählt ab 0. Leer, wenn die Seite keinen lesbaren Text enthält.
    pub fn page(&self, index: usize) -> Vec<TextLine> {
        catch_unwind(AssertUnwindSafe(|| {
            let n = index as u32 + 1;
            let area = self.area(n)?;
            let mut c = Collect::default();
            output_doc_page(&self.doc, &mut c, n).ok()?;
            Some(lines(c.0, area, index))
        }))
        .ok()
        .flatten()
        .unwrap_or_default()
    }
}

fn lines(mut glyphs: Vec<Glyph>, (ax, ay, aw, ah): (f64, f64, f64, f64), page: usize) -> Vec<TextLine> {
    glyphs.retain(|g| g.size > 0.5 && g.x < ax + aw && g.end > ax && g.base > ay && g.base < ay + ah);
    // Schriften ohne Zeichentabelle liefern nur Platzhalter, dann ist die Texterkennung besser
    let odd = glyphs.iter().flat_map(|g| g.text.chars()).filter(|c| *c == '\u{fffd}' || (c.is_control() && !c.is_whitespace()) || ('\u{e000}'..='\u{f8ff}').contains(c)).count();
    if odd * 5 > glyphs.len() {
        return vec![];
    }
    glyphs.sort_by(|a, b| b.base.total_cmp(&a.base));
    let mut rows: Vec<Vec<Glyph>> = vec![];
    for g in glyphs {
        match rows.last_mut() {
            Some(r) if (r[0].base - g.base).abs() < 0.25 * r[0].size.min(g.size) => r.push(g),
            _ => rows.push(vec![g]),
        }
    }
    let mut out = vec![];
    for mut row in rows {
        row.sort_by(|a, b| a.x.total_cmp(&b.x));
        // Weit auseinander stehende Teile sind Spalten und bleiben getrennt
        let mut parts: Vec<(f64, f64, f64, f64, String)> = vec![];
        let mut last = (f64::MIN, String::new());
        for g in row {
            if g.text.trim().is_empty() {
                continue;
            }
            // Manche Programme zeichnen Fettschrift durch doppeltes Setzen
            if g.text == last.1 && (g.x - last.0).abs() < 0.1 * g.size {
                continue;
            }
            last = (g.x, g.text.clone());
            match parts.last_mut() {
                Some(p) if g.x - p.1 < 1.2 * g.size.max(p.3) => {
                    if g.x - p.1 > 0.16 * g.size.min(p.3) {
                        p.4.push(' ');
                    }
                    p.4.push_str(&g.text);
                    p.1 = p.1.max(g.end);
                    p.3 = p.3.max(g.size);
                }
                _ => parts.push((g.x, g.end, g.base, g.size, g.text)),
            }
        }
        out.extend(parts.into_iter().map(|(x, end, base, size, text)| TextLine {
            page,
            x: (x - ax) / aw,
            y: 1.0 - (base + 0.85 * size - ay) / ah,
            w: (end - x) / aw,
            h: 1.1 * size / ah,
            text,
        }));
    }
    out
}
