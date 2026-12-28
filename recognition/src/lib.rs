//! Texterkennung und Seitenbilder. Läuft vollständig auf dem Gerät, nichts wird übertragen.
//! macOS nutzt PDFKit und Vision, Windows seine eigenen Bordmittel (`win.rs`). Andere Systeme fehlen noch, die App sagt das dort klar.
use bp_core::{
    db::Res,
    extract::{Analysis, Recognizer},
};

pub mod pdftext;
#[cfg(target_os = "windows")]
mod win;

/// Mehr Seiten speichert die Vorschau nicht. Das Original bleibt vollständig erhalten.
pub const MAX_PAGES: usize = 12;

pub struct SystemRecognizer;

/// macOS richtet die Texterkennung beim ersten Einsatz eines Programms manchmal erst ein. Gemessen bei neuen Testprogrammen: rund 40 Sekunden.
/// Beim Start angestoßen, ist sie bereit, bevor der erste fotografierte Beleg kommt.
pub fn warm_up() {
    let _ = SystemRecognizer.analyze(include_bytes!("aufwaermen.tiff"), "image/tiff");
}

/// Pausen zwischen den Versuchen. Vor dem ersten Lesen richtet macOS sein Lesemodell für dieses Programm ein und bricht dabei manchmal ab.
/// Gemessen am 25.12.2026: Manchmal scheitert danach im selben Programm jeder weitere Versuch, auch nach 45 Sekunden, siehe docs/ENTWICKLUNG.md.
/// Deshalb kommt der Beleg ungelesen in den Eingang, statt noch länger zu warten.
const PAUSES: [u64; 5] = [250, 500, 1000, 2000, 4000];

/// Liest mit wachsenden Pausen mehrmals. Den Systemtext des Fehlers sieht nur die Entwicklungsfassung, er ist oft englisch.
#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn patient<T>(pauses: &[u64], mut read: impl FnMut() -> Result<T, String>) -> Res<T> {
    let start = std::time::Instant::now();
    for n in 0..=pauses.len() {
        match if out_of_order() { Err("absichtlicher Ausfall".into()) } else { read() } {
            Ok(v) => return Ok(v),
            Err(m) if cfg!(debug_assertions) => eprintln!("Texterkennung, Versuch {} nach {:.1} s: {m}", n + 1, start.elapsed().as_secs_f32()),
            Err(_) => {}
        }
        if let Some(ms) = pauses.get(n) {
            std::thread::sleep(std::time::Duration::from_millis(*ms));
        }
    }
    Err("Die Texterkennung hat auch nach mehreren Versuchen nicht geklappt.".into())
}

/// Nur für Prüfungen der Entwicklungsfassung: Solange die genannte Datei fehlt, scheitert jedes Lesen.
#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn out_of_order() -> bool {
    cfg!(debug_assertions) && std::env::var_os("BP_PRUEF_TEXTERKENNUNG").is_some_and(|p| !std::path::Path::new(&p).exists())
}

/// Breite einer PDF-Seite beim Suchen nach QR-Codes. Der dichteste Code einer QR-Rechnung hat 117 Felder auf 46 mm, das sind hier rund fünf Bildpunkte je Feld.
#[cfg(any(target_os = "macos", target_os = "windows"))]
const CODE_WIDTH: u32 = 2900;

/// QR-Codes in einem Graubild. Sehr dichte Codes findet der Leser nicht in jeder Größe, unscharfe Fotos oft nur verkleinert.
/// Deshalb folgen weitere Größen, bis der Code einer QR-Rechnung da ist.
#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn qr(w: usize, h: usize, px: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    if px.len() < w * h {
        return out;
    }
    for teil in [1.0, 0.75, 0.5, 0.87] {
        let (n, m) = ((w as f64 * teil) as usize, (h as f64 * teil) as usize);
        if n < 21 || m < 21 {
            break;
        }
        // Mittel aus vier Stellen des Feldes, das zu einem Bildpunkt des kleineren Bildes gehört
        let at = |x: usize, y: usize| {
            let p = |v: usize, d: f64, max: usize| (((v as f64 + d) / teil) as usize).min(max - 1);
            let (a, b, c, d) = (p(x, 0.25, w), p(x, 0.75, w), p(y, 0.25, h) * w, p(y, 0.75, h) * w);
            ((px[c + a] as u16 + px[c + b] as u16 + px[d + a] as u16 + px[d + b] as u16) / 4) as u8
        };
        // Ein Fehler in der Bibliothek darf den Import des Belegs nicht abbrechen
        let found: Vec<String> = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            rqrr::PreparedImage::prepare_from_greyscale(n, m, at).detect_grids().iter().filter_map(|g| g.decode().ok()).map(|(_, t)| t).collect()
        }))
        .unwrap_or_default();
        out.extend(found);
        if out.iter().any(|t| bp_core::qrrechnung::QrRechnung::erkannt(t)) {
            break;
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Windows trennt Satzzeichen als eigene Wörter ab und liest Bindestriche als lange Striche: „9 , 02“, „Bon—Nr .“
#[cfg(any(target_os = "windows", test))]
fn tidy(line: &str) -> String {
    let words: Vec<&str> = line.split_whitespace().collect();
    let digits = |w: Option<&&str>| w.is_some_and(|w| w.chars().all(|c| c.is_ascii_digit()));
    let mut out = String::new();
    for (i, w) in words.iter().enumerate() {
        let mark = |w: &str| w == "." || w == ",";
        // Nach dem Komma gehören genau zwei Ziffern noch zum Betrag
        let cents = i > 1 && mark(words[i - 1]) && digits(words.get(i - 2)) && w.len() == 2 && digits(Some(w));
        if i > 0 && !mark(w) && !cents {
            out.push(' ');
        }
        out.push_str(w);
    }
    let c: Vec<char> = out.chars().collect();
    (0..c.len()).map(|i| if matches!(c[i], '—' | '–') && i > 0 && c[i - 1].is_alphanumeric() && c.get(i + 1).is_some_and(|n| n.is_alphanumeric()) { '-' } else { c[i] }).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn versucht_es_mehrmals_und_gibt_dann_auf() {
        let mut n = 0;
        let r = super::patient(&[1, 1, 1], || { n += 1; if n < 4 { Err("CRImageReaderError error 1".into()) } else { Ok(n) } });
        assert_eq!(r, Ok(4));
        let mut n = 0;
        let r: Result<(), String> = super::patient(&[1, 1, 1], || { n += 1; Err("CRImageReaderError error 1".into()) });
        assert_eq!(n, 4);
        let m = r.unwrap_err();
        assert!(m.contains("Texterkennung") && !m.contains("error"), "{m}");
        // Kurz anfangen, dann länger warten, zusammen unter zehn Sekunden
        assert!(super::PAUSES.windows(2).all(|p| p[0] < p[1]) && super::PAUSES.iter().sum::<u64>() < 10_000);
    }

    #[test]
    fn satzzeichen_ruecken_wieder_zusammen() {
        for (raw, want) in [("Netto 9 , 02", "Netto 9,02"), ("Bon—Nr .", "Bon-Nr."), ("Musterweg 3, 12345 Ort", "Musterweg 3, 12345 Ort"), ("12.11. — 14.11.", "12.11. — 14.11."), ("Tisch 7 , 3 Personen", "Tisch 7, 3 Personen")] {
            assert_eq!(super::tidy(raw), want);
        }
    }
}

#[cfg(target_os = "windows")]
impl Recognizer for SystemRecognizer {
    fn analyze(&self, bytes: &[u8], mime: &str) -> Res<Analysis> {
        if mime == "application/pdf" { win::pdf(bytes) } else { win::photo(bytes) }
    }
    fn codes(&self, bytes: &[u8], mime: &str) -> Vec<String> {
        win::codes(bytes, mime == "application/pdf").unwrap_or_default()
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl Recognizer for SystemRecognizer {
    fn analyze(&self, _: &[u8], _: &str) -> Res<Analysis> {
        Err("Die Belegerkennung gibt es bisher nur auf Mac und Windows.".into())
    }
}

#[cfg(target_os = "macos")]
impl Recognizer for SystemRecognizer {
    fn analyze(&self, bytes: &[u8], mime: &str) -> Res<Analysis> {
        objc2::rc::autoreleasepool(|_| if mime == "application/pdf" { mac::pdf(bytes) } else { mac::photo(bytes) })
    }
    fn codes(&self, bytes: &[u8], mime: &str) -> Vec<String> {
        objc2::rc::autoreleasepool(|_| mac::codes(bytes, mime == "application/pdf"))
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use bp_core::extract::{PageImage, TextLine};
    use objc2::{rc::Retained, runtime::AnyObject, AllocAnyThread};
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImageCompressionFactor};
    use objc2_core_foundation::{CFBoolean, CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGFloat, CGPoint, CGRect, CGSize};
    use objc2_core_graphics::{CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo};
    use objc2_foundation::{NSArray, NSData, NSDictionary, NSNumber, NSString};
    use objc2_image_io::{kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceThumbnailMaxPixelSize, CGImageSource};
    use objc2_pdf_kit::{PDFDisplayBox, PDFDocument, PDFPage};
    use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel};

    const WIDTH: f64 = 1400.0;

    fn encode(img: &CGImage, jpeg: bool) -> Res<Vec<u8>> {
        let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), img);
        let q: Retained<AnyObject> = NSNumber::new_f64(0.82).into();
        // SAFETY: Der Schlüssel erwartet eine NSNumber zwischen 0 und 1.
        let data = unsafe {
            let props = NSDictionary::from_retained_objects(&[NSImageCompressionFactor], &[q]);
            rep.representationUsingType_properties(if jpeg { NSBitmapImageFileType::JPEG } else { NSBitmapImageFileType::PNG }, &props)
        };
        Ok(data.ok_or("Die Vorschau ließ sich nicht erzeugen.")?.to_vec())
    }

    /// Helligkeit je Bildpunkt, von oben links nach unten rechts
    fn grey(img: &CGImage) -> Option<(usize, usize, Vec<u8>)> {
        let (w, h) = (CGImage::width(Some(img)), CGImage::height(Some(img)));
        let mut px = vec![255u8; w * h];
        let space = CGColorSpace::new_device_gray()?;
        // SAFETY: Der Speicher fasst genau h Zeilen zu w Bytes und lebt länger als die Zeichenfläche.
        let ctx = unsafe { CGBitmapContextCreate(px.as_mut_ptr().cast(), w, h, 8, w, Some(&space), CGImageAlphaInfo::None.0) }?;
        CGContext::draw_image(Some(&ctx), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as CGFloat, h as CGFloat)), Some(img));
        drop(ctx);
        Some((w, h, px))
    }

    pub fn codes(bytes: &[u8], pdf: bool) -> Vec<String> {
        let images: Vec<_> = if pdf {
            // SAFETY: wie in `pdf`
            let Some(doc) = (unsafe { PDFDocument::initWithData(PDFDocument::alloc(), &NSData::with_bytes(bytes)) }) else { return vec![] };
            let count = if unsafe { doc.isLocked() } { 0 } else { unsafe { doc.pageCount() } };
            let mut out = vec![];
            for i in 0..count.min(MAX_PAGES) {
                // Eine Seite nach der anderen, sonst liegen alle Bilder zugleich im Speicher
                if let Some((w, h, px)) = unsafe { doc.pageAtIndex(i) }.and_then(|p| render(&p, CODE_WIDTH as f64).ok()).and_then(|(img, ..)| grey(&img)) {
                    out.extend(qr(w, h, &px));
                }
            }
            return out;
        } else {
            frames(bytes).map(|(i, _)| i).unwrap_or_default()
        };
        images.iter().filter_map(|i| grey(i)).flat_map(|(w, h, px)| qr(w, h, &px)).collect()
    }

    fn render(page: &PDFPage, width: f64) -> Res<(CFRetained<CGImage>, u32, u32)> {
        // SAFETY: reine Lesezugriffe auf eine gültige Seite
        let (b, rot) = unsafe { (page.boundsForBox(PDFDisplayBox::CropBox), page.rotation()) };
        let (pw, ph) = if rot % 180 == 0 { (b.size.width, b.size.height) } else { (b.size.height, b.size.width) };
        if pw < 1.0 || ph < 1.0 {
            return Err("Die PDF-Seite hat keine Größe.".into());
        }
        let scale = width / pw;
        let (w, h) = (width as usize, (ph * scale).round().clamp(1.0, 8000.0) as usize);
        let space = CGColorSpace::new_device_rgb().ok_or("Farbraum fehlt.")?;
        // SAFETY: Null als Speicher heißt, dass das System ihn selbst verwaltet.
        let ctx = unsafe { CGBitmapContextCreate(std::ptr::null_mut(), w, h, 8, 0, Some(&space), CGImageAlphaInfo::PremultipliedLast.0) }.ok_or("Zu wenig Speicher für die Vorschau.")?;
        let c = Some(&*ctx);
        CGContext::set_rgb_fill_color(c, 1.0, 1.0, 1.0, 1.0);
        CGContext::fill_rect(c, CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as CGFloat, h as CGFloat)));
        CGContext::scale_ctm(c, scale, scale);
        // SAFETY: Seite und Zeichenfläche leben bis zum Ende des Aufrufs.
        unsafe { page.drawWithBox_toContext(PDFDisplayBox::CropBox, &ctx) };
        let img = CGBitmapContextCreateImage(c).ok_or("Die Vorschau ließ sich nicht erzeugen.")?;
        Ok((img, w as u32, h as u32))
    }

    fn ocr(img: &CGImage, page: usize) -> Res<Vec<TextLine>> {
        patient(&PAUSES, || read(img, page))
    }

    /// Ein Versuch mit eigener Anfrage. Eine abgebrochene Anfrage scheitert beim zweiten Mal gern wieder.
    fn read(img: &CGImage, page: usize) -> Res<Vec<TextLine>> {
        let req = VNRecognizeTextRequest::new();
        req.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        req.setRecognitionLanguages(&NSArray::from_retained_slice(&[NSString::from_str("de-DE"), NSString::from_str("en-US")]));
        // Sprachkorrektur verfälscht Nummern und Beträge
        req.setUsesLanguageCorrection(false);
        // SAFETY: Bild und leere Optionen sind gültig.
        let handler = unsafe { VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), img, &NSDictionary::new()) };
        let list: Retained<NSArray<VNRequest>> = NSArray::from_slice(&[&**req]);
        handler.performRequests_error(&list).map_err(|e| e.localizedDescription().to_string())?;
        let mut out = vec![];
        for o in req.results().iter().flat_map(|r| r.iter()) {
            if let Some(t) = o.topCandidates(1).firstObject() {
                // SAFETY: einfacher Lesezugriff
                let b = unsafe { o.boundingBox() };
                out.push(TextLine { page, x: b.origin.x, y: 1.0 - b.origin.y - b.size.height, w: b.size.width, h: b.size.height, text: t.string().to_string() });
            }
        }
        Ok(out)
    }

    fn page_lines(page: &PDFPage, n: usize) -> Vec<TextLine> {
        let mut out = vec![];
        // SAFETY: Lesezugriffe, alle Objekte gehören zum selben geöffneten Dokument.
        unsafe {
            let b = page.boundsForBox(PDFDisplayBox::CropBox);
            let Some(sel) = page.selectionForRect(b) else { return out };
            for l in sel.selectionsByLine().iter() {
                let r = l.boundsForPage(page);
                let text = l.string().map(|s| s.to_string()).unwrap_or_default();
                if text.trim().is_empty() {
                    continue;
                }
                out.push(TextLine {
                    page: n,
                    x: (r.origin.x - b.origin.x) / b.size.width,
                    y: 1.0 - (r.origin.y - b.origin.y + r.size.height) / b.size.height,
                    w: r.size.width / b.size.width,
                    h: r.size.height / b.size.height,
                    text: text.trim().into(),
                });
            }
        }
        out
    }

    pub fn pdf(bytes: &[u8]) -> Res<Analysis> {
        // SAFETY: NSData kopiert die Bytes, das Dokument bleibt während der Schleife am Leben.
        let doc = unsafe { PDFDocument::initWithData(PDFDocument::alloc(), &NSData::with_bytes(bytes)) }.ok_or("Das PDF ist beschädigt.")?;
        let count = unsafe { doc.pageCount() };
        if count == 0 || unsafe { doc.isLocked() } {
            return Err("Das PDF ist leer oder mit einem Passwort geschützt.".into());
        }
        let (mut pages, mut lines, mut scanned, mut unread) = (vec![], vec![], false, String::new());
        for i in 0..count.min(MAX_PAGES) {
            let page = unsafe { doc.pageAtIndex(i) }.ok_or("Eine PDF-Seite fehlt.")?;
            let (img, width, height) = render(&page, WIDTH)?;
            let mut l = if unsafe { page.rotation() } == 0 { page_lines(&page, i) } else { vec![] };
            // Gescannte Seiten haben keinen brauchbaren Text
            if l.iter().map(|x| x.text.len()).sum::<usize>() < 20 {
                // Scheitert eine Seite, bleibt es dabei. Weitere Versuche ließen den Menschen nur warten.
                l = if unread.is_empty() { ocr(&img, i).unwrap_or_else(|m| { unread = m; vec![] }) } else { vec![] };
                scanned |= !l.is_empty();
            }
            lines.extend(l);
            pages.push(PageImage { mime: "image/png".into(), width, height, bytes: encode(&img, false)? });
        }
        Ok(Analysis { pages, page_count: count, lines, method: if scanned { "Texterkennung (Scan)" } else { "PDF-Text" }.into(), unread, codes: vec![] })
    }

    /// Die Bilder einer Datei, richtig herum gedreht, und wie viele es insgesamt sind
    fn frames(bytes: &[u8]) -> Res<(Vec<CFRetained<CGImage>>, usize)> {
        let data = CFData::from_bytes(bytes);
        // SAFETY: Optionen enthalten die von ImageIO erwarteten Typen.
        let (images, count) = unsafe {
            let src = CGImageSource::with_data(&data, None).ok_or("Das Bild ließ sich nicht öffnen.")?;
            let size = CFNumber::new_i32(2400);
            let yes = CFBoolean::new(true);
            let keys: [&CFString; 3] = [kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceThumbnailMaxPixelSize];
            let vals: [&CFType; 3] = [yes.as_ref(), yes.as_ref(), size.as_ref()];
            let opts = CFDictionary::<CFString, CFType>::from_slices(&keys, &vals);
            // Nur bei TIFF sind weitere Bilder auch weitere Seiten
            let count = if bytes.starts_with(b"II*") || bytes.starts_with(b"MM\0") { src.count().max(1) } else { 1 };
            let images: Vec<_> = (0..count.min(MAX_PAGES)).filter_map(|i| src.thumbnail_at_index(i, Some(opts.as_opaque()))).collect();
            (images, count)
        };
        if images.is_empty() {
            return Err("Das Bild ließ sich nicht öffnen.".into());
        }
        Ok((images, count))
    }

    pub fn photo(bytes: &[u8]) -> Res<Analysis> {
        let (images, count) = frames(bytes)?;
        let (mut pages, mut lines, mut unread) = (vec![], vec![], String::new());
        for (i, img) in images.iter().enumerate() {
            let (width, height) = (CGImage::width(Some(img)) as u32, CGImage::height(Some(img)) as u32);
            if unread.is_empty() {
                lines.extend(ocr(img, i).unwrap_or_else(|m| { unread = m; vec![] }));
            }
            pages.push(PageImage { mime: "image/jpeg".into(), width, height, bytes: encode(img, true)? });
        }
        Ok(Analysis { pages, page_count: count, lines, method: "Texterkennung (Foto)".into(), unread, codes: vec![] })
    }
}
