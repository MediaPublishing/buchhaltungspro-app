//! Windows-Bordmittel: Seitenbilder über Windows.Data.Pdf, Texterkennung über Windows.Media.Ocr. Beides läuft offline.
use crate::{patient, pdftext::PdfText, tidy, MAX_PAGES, PAUSES};
use bp_core::{
    db::Res,
    extract::{Analysis, PageImage, TextLine},
};
use windows::{
    core::HSTRING,
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Globalization::Language,
    Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapEncoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::{Buffer, DataReader, DataWriter, InMemoryRandomAccessStream},
};

const WIDTH: u32 = 1400;

/// Der Systemtext kommt in der Sprache von Windows und hilft niemandem. Nur die Entwicklungsfassung zeigt ihn.
fn say(what: &'static str) -> impl Fn(windows::core::Error) -> String {
    move |e| {
        if cfg!(debug_assertions) {
            eprintln!("{what} {}", e.message().trim());
        }
        what.into()
    }
}

fn stream(bytes: &[u8]) -> windows::core::Result<InMemoryRandomAccessStream> {
    let s = InMemoryRandomAccessStream::new()?;
    let w = DataWriter::CreateDataWriter(&s)?;
    w.WriteBytes(bytes)?;
    w.StoreAsync()?.join()?;
    w.DetachStream()?;
    s.Seek(0)?;
    Ok(s)
}

fn content(s: &InMemoryRandomAccessStream) -> windows::core::Result<Vec<u8>> {
    let len = s.Size()? as u32;
    let r = DataReader::CreateDataReader(&s.GetInputStreamAt(0)?)?;
    r.LoadAsync(len)?.join()?;
    let mut out = vec![0; len as usize];
    r.ReadBytes(&mut out)?;
    Ok(out)
}

/// Deutsch bevorzugt, sonst die Sprachen, die in Windows eingerichtet sind
fn engine() -> Res<OcrEngine> {
    let german = Language::CreateLanguage(&HSTRING::from("de-DE")).and_then(|l| OcrEngine::TryCreateFromLanguage(&l));
    german
        .or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages())
        .map_err(|_| "In Windows ist keine Texterkennung eingerichtet. Füge in den Windows-Einstellungen unter „Zeit und Sprache“ das deutsche Sprachpaket hinzu.".into())
}

fn ocr(img: &SoftwareBitmap, page: usize) -> Res<Vec<TextLine>> {
    // Ein fehlendes Sprachpaket ändert sich durch Warten nicht
    let engine = engine()?;
    let run = || -> windows::core::Result<Vec<TextLine>> {
        let (w, h) = (img.PixelWidth()? as f64, img.PixelHeight()? as f64);
        let mut out = vec![];
        for l in engine.RecognizeAsync(img)?.join()?.Lines()? {
            // Weit auseinander stehende Wörter sind Spalten und bleiben getrennt
            let mut parts: Vec<TextLine> = vec![];
            for word in l.Words()? {
                let (r, text) = (word.BoundingRect()?, word.Text()?.to_string_lossy());
                let (x, y, ww, hh) = (r.X as f64 / w, r.Y as f64 / h, r.Width as f64 / w, r.Height as f64 / h);
                match parts.last_mut() {
                    Some(p) if (x - p.x - p.w) * w < 2.0 * hh.max(p.h) * h => {
                        p.text.push(' ');
                        p.text.push_str(&text);
                        let bottom = (p.y + p.h).max(y + hh);
                        p.y = p.y.min(y);
                        p.h = bottom - p.y;
                        p.w = x + ww - p.x;
                    }
                    _ => parts.push(TextLine { page, x, y, w: ww, h: hh, text }),
                }
            }
            out.extend(parts.into_iter().map(|p| TextLine { text: tidy(&p.text), ..p }));
        }
        Ok(out)
    };
    patient(&PAUSES, || run().map_err(|e| e.message().trim().to_string()))
}

/// Ein Bild der Datei, richtig herum gedreht und höchstens `max` Pixel lang
fn frame(dec: &BitmapDecoder, i: u32, max: f64) -> windows::core::Result<SoftwareBitmap> {
    let f = dec.GetFrameAsync(i)?.join()?;
    let (w, h) = (f.PixelWidth()? as f64, f.PixelHeight()? as f64);
    let scale = (max / w.max(h)).min(1.0);
    let t = BitmapTransform::new()?;
    t.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    t.SetScaledWidth((w * scale).round().max(1.0) as u32)?;
    t.SetScaledHeight((h * scale).round().max(1.0) as u32)?;
    f.GetSoftwareBitmapTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &t, ExifOrientationMode::RespectExifOrientation, ColorManagementMode::DoNotColorManage)?.join()
}

fn jpeg(img: &SoftwareBitmap) -> windows::core::Result<Vec<u8>> {
    let s = InMemoryRandomAccessStream::new()?;
    let e = BitmapEncoder::CreateAsync(BitmapEncoder::JpegEncoderId()?, &s)?.join()?;
    e.SetSoftwareBitmap(img)?;
    e.FlushAsync()?.join()?;
    content(&s)
}

/// Eine PDF-Seite als PNG in der gewünschten Breite
fn render(doc: &PdfDocument, i: usize, width: u32) -> windows::core::Result<(InMemoryRandomAccessStream, BitmapDecoder)> {
    let page = doc.GetPage(i as u32)?;
    let size = page.Size()?;
    let o = PdfPageRenderOptions::new()?;
    o.SetDestinationWidth(width)?;
    o.SetDestinationHeight((size.Height as f64 * width as f64 / (size.Width as f64).max(1.0)).round().clamp(1.0, 8000.0) as u32)?;
    let s = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&s, &o)?.join()?;
    s.Seek(0)?;
    let d = BitmapDecoder::CreateAsync(&s)?.join()?;
    Ok((s, d))
}

/// QR-Codes eines Bildes. Das Bild liegt als Blau, Grün, Rot, Deckkraft vor.
fn scan(img: &SoftwareBitmap) -> windows::core::Result<Vec<String>> {
    let (w, h) = (img.PixelWidth()? as usize, img.PixelHeight()? as usize);
    let b = Buffer::Create((w * h * 4) as u32)?;
    img.CopyToBuffer(&b)?;
    let mut px = vec![0; b.Length()? as usize];
    DataReader::FromBuffer(&b)?.ReadBytes(&mut px)?;
    let grey: Vec<u8> = px.chunks_exact(4).map(|p| ((p[0] as u32 * 29 + p[1] as u32 * 150 + p[2] as u32 * 77) >> 8) as u8).collect();
    Ok(crate::qr(w, h, &grey))
}

pub fn codes(bytes: &[u8], pdf: bool) -> windows::core::Result<Vec<String>> {
    let s = stream(bytes)?;
    let mut out = vec![];
    if pdf {
        let doc = PdfDocument::LoadFromStreamAsync(&s)?.join()?;
        for i in 0..(doc.PageCount()? as usize).min(MAX_PAGES) {
            let (_png, dec) = render(&doc, i, crate::CODE_WIDTH)?;
            out.extend(scan(&frame(&dec, 0, 8000.0)?)?);
        }
    } else {
        let dec = BitmapDecoder::CreateAsync(&s)?.join()?;
        let count = if bytes.starts_with(b"II*") || bytes.starts_with(b"MM\0") { dec.FrameCount()? as usize } else { 1 };
        for i in 0..count.min(MAX_PAGES) {
            out.extend(scan(&frame(&dec, i as u32, 2400.0)?)?);
        }
    }
    Ok(out)
}

pub fn pdf(bytes: &[u8]) -> Res<Analysis> {
    const ENCRYPTED: i32 = 0x8007052Bu32 as i32; // ERROR_WRONG_PASSWORD
    let doc = stream(bytes).and_then(|s| PdfDocument::LoadFromStreamAsync(&s)?.join()).map_err(|e| if e.code().0 == ENCRYPTED { "Das PDF ist leer oder mit einem Passwort geschützt.".to_string() } else { "Das PDF ist beschädigt.".to_string() })?;
    let count = doc.PageCount().map_err(say("Das PDF ist beschädigt."))? as usize;
    if count == 0 {
        return Err("Das PDF ist leer oder mit einem Passwort geschützt.".into());
    }
    let text = PdfText::open(bytes);
    let (mut pages, mut lines, mut scanned, mut unread) = (vec![], vec![], false, String::new());
    for i in 0..count.min(MAX_PAGES) {
        let (s, dec) = render(&doc, i, WIDTH).map_err(say("Die Vorschau ließ sich nicht erzeugen."))?;
        let mut l = text.as_ref().map(|t| t.page(i)).unwrap_or_default();
        // Gescannte Seiten haben keinen brauchbaren Text
        if l.iter().map(|x| x.text.len()).sum::<usize>() < 20 {
            // Scheitert eine Seite, bleibt es dabei. Weitere Versuche ließen den Menschen nur warten.
            let img = frame(&dec, 0, 8000.0).map_err(say("Die Vorschau ließ sich nicht erzeugen."))?;
            l = if unread.is_empty() { ocr(&img, i).unwrap_or_else(|m| { unread = m; vec![] }) } else { vec![] };
            scanned |= !l.is_empty();
        }
        lines.extend(l);
        let image = || Ok(PageImage { mime: "image/png".into(), width: dec.PixelWidth()?, height: dec.PixelHeight()?, bytes: content(&s)? });
        pages.push(image().map_err(say("Die Vorschau ließ sich nicht erzeugen."))?);
    }
    Ok(Analysis { pages, page_count: count, lines, method: if scanned { "Texterkennung (Scan)" } else { "PDF-Text" }.into(), unread, codes: vec![] })
}

pub fn photo(bytes: &[u8]) -> Res<Analysis> {
    let heic = bytes.get(4..8) == Some(b"ftyp");
    let broken = |_| if heic { "Windows kann dieses HEIC-Foto nicht öffnen. Speichere es als JPG oder installiere die HEIF-Bilderweiterungen aus dem Microsoft Store.".to_string() } else { "Das Bild ließ sich nicht öffnen.".to_string() };
    let dec = stream(bytes).and_then(|s| BitmapDecoder::CreateAsync(&s)?.join()).map_err(broken)?;
    // Nur bei TIFF sind weitere Bilder auch weitere Seiten
    let count = if bytes.starts_with(b"II*") || bytes.starts_with(b"MM\0") { dec.FrameCount().map_err(broken)?.max(1) as usize } else { 1 };
    let (mut pages, mut lines, mut unread) = (vec![], vec![], String::new());
    for i in 0..count.min(MAX_PAGES) {
        let img = frame(&dec, i as u32, 2400.0).map_err(broken)?;
        if unread.is_empty() {
            lines.extend(ocr(&img, i).unwrap_or_else(|m| { unread = m; vec![] }));
        }
        let image = || Ok(PageImage { mime: "image/jpeg".into(), width: img.PixelWidth()? as u32, height: img.PixelHeight()? as u32, bytes: jpeg(&img)? });
        pages.push(image().map_err(say("Die Vorschau ließ sich nicht erzeugen."))?);
    }
    Ok(Analysis { pages, page_count: count, lines, method: "Texterkennung (Foto)".into(), unread, codes: vec![] })
}
