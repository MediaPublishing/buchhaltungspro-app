//! Firmenlogo: prüft ein gewähltes Bild, macht daraus ein sauberes PNG und legt es je Firma ab.
//! Gespeichert wird nie die gewählte Datei, sondern nur ihre Bildpunkte. Ort, Kamera und andere Zusatzdaten bleiben so draußen.
use crate::db::{self, audit, exec, Company, Res};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::io::Cursor;
use zune_jpeg::{
    zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
    JpegDecoder,
};

/// Größte Datei in Byte
const DATEI: usize = 10_000_000;
/// Größte Seite und größte Fläche in Bildpunkten. Beides steht im Kopf der Datei und wird geprüft, bevor die App etwas entpackt.
const SEITE: u32 = 10_000;
const FLAECHE: u64 = 25_000_000;
/// Kleinste Seite, darunter ist auf Papier nichts mehr zu erkennen
const MINDESTENS: u32 = 16;
/// Fester Bereich im Briefkopf in Punkt
pub const BREITE: f64 = 170.0;
pub const HOEHE: f64 = 72.0;
/// Mehr Bildpunkte bringt der Bereich bei 300 dpi nicht aufs Papier
const PIXEL: (u32, u32) = (708, 300);
/// Höchstens ein halber Punkt je Bildpunkt, also mindestens 144 dpi. Kleine Bilder bleiben klein, statt unscharf zu werden.
const GROESSTER_PUNKT: f64 = 0.5;

const KAPUTT: &str = "Dieses Bild ist beschädigt oder unvollständig. Speichere es neu als PNG oder JPG und wähle es noch einmal.";

/// Entpacktes Bild mit vier Werten je Punkt: Rot, Grün, Blau, Deckkraft
#[derive(Clone, Debug, PartialEq)]
pub struct Bild {
    pub breite: u32,
    pub hoehe: u32,
    pub rgba: Vec<u8>,
}

impl Bild {
    /// Breite und Höhe auf dem Papier in Punkt, mit dem Seitenverhältnis des Bildes
    pub fn mass(&self) -> (f64, f64) {
        let (b, h) = (self.breite as f64, self.hoehe as f64);
        let k = (BREITE / b).min(HOEHE / h).min(GROESSTER_PUNKT);
        (b * k, h * k)
    }
}

/// Prüft eine gewählte Datei und liefert das Bild so, wie es gespeichert wird. Was drin ist, entscheidet der Inhalt, nie die Endung.
pub fn lesen(datei: &[u8]) -> Res<Bild> {
    if datei.len() > DATEI {
        return Err("Die Datei ist größer als 10 MB. Nimm eine kleinere Fassung deines Logos.".into());
    }
    let art = |s: &str| Err(format!("Das ist {s}. Speichere dein Logo als PNG oder JPG und wähle es noch einmal."));
    let anfang = String::from_utf8_lossy(&datei[..datei.len().min(1000)]).to_lowercase();
    let png = datei.starts_with(b"\x89PNG\r\n\x1a\n");
    match datei {
        [] => return Err("Die Datei ist leer.".into()),
        _ if png || datei.starts_with(&[0xFF, 0xD8, 0xFF]) => {}
        _ if datei.starts_with(b"GIF8") => return art("ein GIF"),
        _ if datei.starts_with(b"RIFF") && datei.get(8..12) == Some(b"WEBP") => return art("ein WebP-Bild"),
        _ if datei.get(4..8) == Some(b"ftyp") => return art("ein HEIC- oder AVIF-Bild"),
        _ if datei.starts_with(b"%PDF") => return art("ein PDF"),
        _ if anfang.contains("<svg") => return art("eine SVG-Datei"),
        _ => return Err("Diese Datei ist weder PNG noch JPG. Nimm dein Logo in einem dieser beiden Formate.".into()),
    }
    // Die Entpacker melden Fehler sauber zurück. Sollte einer doch einmal abbrechen, bleibt es bei dieser einen Datei.
    let (bild, lage) = std::panic::catch_unwind(|| if png { aus_png(datei) } else { aus_jpg(datei) }).map_err(|_| KAPUTT.to_string())??;
    if bild.rgba.chunks_exact(4).all(|p| p[3] < 8) {
        return Err("Dieses Bild ist ganz durchsichtig, auf der Rechnung wäre nichts zu sehen.".into());
    }
    Ok(drehen(&verkleinern(&bild, lage >= 5), lage))
}

fn abmessungen(b: u32, h: u32) -> Res<()> {
    if b > SEITE || h > SEITE || b as u64 * h as u64 > FLAECHE {
        return Err(format!("Das Bild hat {b} mal {h} Bildpunkte, das ist zu groß. Erlaubt sind bis zu 10.000 je Seite und 25 Millionen insgesamt."));
    }
    if b < MINDESTENS || h < MINDESTENS {
        return Err(format!("Das Bild hat nur {b} mal {h} Bildpunkte. Für den Druck braucht es mindestens {MINDESTENS} je Seite, besser sind 700 in der Breite."));
    }
    Ok(())
}

/// PNG in jeder Farbart und Tiefe, auch verschachtelt. Palette, Grau und 16 Bit werden zu Rot, Grün, Blau mit 8 Bit.
fn aus_png(datei: &[u8]) -> Res<(Bild, u8)> {
    let k = |_| KAPUTT.to_string();
    let mut d = png::Decoder::new_with_limits(Cursor::new(datei), png::Limits { bytes: 32 << 20 });
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    d.set_ignore_text_chunk(true);
    d.set_ignore_iccp_chunk(true);
    let kopf = d.read_header_info().map_err(k)?;
    let (breite, hoehe) = (kopf.width, kopf.height);
    abmessungen(breite, hoehe)?;
    let mut r = d.read_info().map_err(k)?;
    let mut roh = vec![0; r.output_buffer_size().ok_or(KAPUTT)?];
    let art = r.next_frame(&mut roh).map_err(k)?.color_type;
    // Erst das Ende der Datei zeigt, ob sie vollständig ist
    r.finish().map_err(k)?;
    let lage = r.info().exif_metadata.as_deref().map_or(1, lage);
    let rgba: Vec<u8> = match art {
        png::ColorType::Rgba => roh,
        png::ColorType::Rgb => roh.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => roh.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Grayscale => roh.iter().flat_map(|g| [*g, *g, *g, 255]).collect(),
        png::ColorType::Indexed => return Err(KAPUTT.into()),
    };
    ganz(breite, hoehe, rgba).map(|b| (b, lage))
}

fn aus_jpg(datei: &[u8]) -> Res<(Bild, u8)> {
    let k = |_| KAPUTT.to_string();
    let wahl = DecoderOptions::default().set_strict_mode(true).set_max_width(1 << 16).set_max_height(1 << 16).jpeg_set_max_scans(64).jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut d = JpegDecoder::new_with_options(ZCursor::new(datei), wahl);
    d.decode_headers().map_err(k)?;
    let kopf = d.info().ok_or(KAPUTT)?;
    let (breite, hoehe) = (kopf.width as u32, kopf.height as u32);
    abmessungen(breite, hoehe)?;
    if kopf.components == 4 {
        return Err("Dieses JPG hat Druckfarben (CMYK), die am Bildschirm falsch aussehen können. Speichere es mit RGB-Farben oder als PNG und wähle es noch einmal.".into());
    }
    let roh = d.decode().map_err(k)?;
    let lage = d.exif().map_or(1, |e| lage(e));
    ganz(breite, hoehe, roh.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect()).map(|b| (b, lage))
}

fn ganz(breite: u32, hoehe: u32, rgba: Vec<u8>) -> Res<Bild> {
    if rgba.len() == breite as usize * hoehe as usize * 4 { Ok(Bild { breite, hoehe, rgba }) } else { Err(KAPUTT.into()) }
}

/// Drehung aus den Aufnahmedaten, 1 bis 8. Fehlt sie oder ist sie unsinnig, bleibt das Bild, wie es ist.
fn lage(exif: &[u8]) -> u8 {
    let t = exif.strip_prefix(b"Exif\0\0").unwrap_or(exif);
    let klein = t.starts_with(b"II");
    let zahl = |ab: usize, n: usize| -> Option<usize> {
        let b = t.get(ab..ab.checked_add(n)?)?;
        let folge = |a: usize, x: &u8| a << 8 | *x as usize;
        Some(if klein { b.iter().rev().fold(0, folge) } else { b.iter().fold(0, folge) })
    };
    let suche = || {
        let ab = zahl(4, 4)?;
        (0..zahl(ab, 2)?.min(500)).map(|i| ab + 2 + i * 12).find(|e| zahl(*e, 2) == Some(0x0112)).and_then(|e| zahl(e + 8, 2))
    };
    if !klein && !t.starts_with(b"MM") {
        return 1;
    }
    suche().filter(|n| (1..=8).contains(n)).unwrap_or(1) as u8
}

fn drehen(b: &Bild, lage: u8) -> Bild {
    if lage <= 1 {
        return b.clone();
    }
    let (w, h) = (b.breite as usize, b.hoehe as usize);
    let (nw, nh) = if lage >= 5 { (h, w) } else { (w, h) };
    let mut rgba = Vec::with_capacity(b.rgba.len());
    for y in 0..nh {
        for x in 0..nw {
            let (sx, sy) = match lage {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            let i = (sy * w + sx) * 4;
            rgba.extend_from_slice(&b.rgba[i..i + 4]);
        }
    }
    Bild { breite: nw as u32, hoehe: nh as u32, rgba }
}

/// Jeder Zielpunkt mit den Quellpunkten, die er überdeckt, und deren Anteil
fn anteile(von: u32, nach: u32) -> Vec<Vec<(usize, f32)>> {
    let k = von as f64 / nach as f64;
    (0..nach).map(|i| {
        let (a, e) = (i as f64 * k, (i + 1) as f64 * k);
        (a.floor() as usize..(e.ceil() as usize).min(von as usize)).map(|j| (j, ((e.min(j as f64 + 1.0) - a.max(j as f64)) / k) as f32)).filter(|x| x.1 > 0.0).collect()
    }).collect()
}

/// Rechnet ein großes Bild auf die Bildpunkte des Druckbereichs herunter. `quer` heißt: Breite und Höhe tauschen beim Drehen noch.
/// Gemittelt wird mit der Deckkraft, sonst bekämen durchsichtige Ränder einen dunklen Saum.
fn verkleinern(b: &Bild, quer: bool) -> Bild {
    let (pb, ph) = if quer { (PIXEL.1, PIXEL.0) } else { PIXEL };
    let k = (pb as f64 / b.breite as f64).min(ph as f64 / b.hoehe as f64);
    if k >= 1.0 {
        return b.clone();
    }
    let neu = |n: u32| ((n as f64 * k).round() as u32).max(1);
    let (nb, nh) = (neu(b.breite), neu(b.hoehe));
    let spalten = anteile(b.breite, nb);
    let mut rgba = Vec::with_capacity(nb as usize * nh as usize * 4);
    for zeile in anteile(b.hoehe, nh) {
        let mut summe = vec![[0f32; 4]; nb as usize];
        for (y, wy) in zeile {
            let quelle = &b.rgba[y * b.breite as usize * 4..(y + 1) * b.breite as usize * 4];
            for (s, sp) in summe.iter_mut().zip(&spalten) {
                for (x, wx) in sp {
                    let p = &quelle[x * 4..x * 4 + 4];
                    let a = p[3] as f32 * wx * wy;
                    s[3] += a;
                    (0..3).for_each(|i| s[i] += p[i] as f32 * a);
                }
            }
        }
        let rund = |x: f32| x.round().clamp(0.0, 255.0) as u8;
        rgba.extend(summe.iter().flat_map(|s| if s[3] < 0.5 { [255, 255, 255, 0] } else { [rund(s[0] / s[3]), rund(s[1] / s[3]), rund(s[2] / s[3]), rund(s[3])] }));
    }
    Bild { breite: nb, hoehe: nh, rgba }
}

/// Verpackt Bildpunkte als PNG ohne jede Zusatzangabe
fn als_png(breite: u32, hoehe: u32, art: png::ColorType, daten: &[u8]) -> Vec<u8> {
    let mut aus = vec![];
    let mut e = png::Encoder::new(&mut aus, breite, hoehe);
    e.set_color(art);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::High);
    // Schreibt nur in den Speicher, und zu jedem `Bild` passt die Zahl der Werte
    e.write_header().and_then(|mut w| w.write_image_data(daten).and_then(|_| w.finish())).expect("Bild im Speicher verpacken");
    aus
}

/// Nur die gepackten Zeilen eines PNG, so wie sie ein PDF aufnimmt
pub(crate) fn zeilen(breite: u32, hoehe: u32, art: png::ColorType, daten: &[u8]) -> Vec<u8> {
    let png = als_png(breite, hoehe, art, daten);
    let (mut rest, mut z) = (&png[8..], vec![]);
    while let Some((kopf, mehr)) = rest.split_first_chunk::<8>() {
        let n = u32::from_be_bytes([kopf[0], kopf[1], kopf[2], kopf[3]]) as usize;
        if &kopf[4..] == b"IDAT" {
            z.extend_from_slice(&mehr[..n]);
        }
        rest = &mehr[n + 4..];
    }
    z
}

fn gespeichert(c: &Connection, firma: i64) -> Res<Option<Vec<u8>>> {
    c.query_row("SELECT image FROM logos WHERE company_id=?", params![firma], |r| r.get(0)).optional().map_err(db::e)
}

/// Das Logo für ein neues Schreiben. Ist das gespeicherte Bild nicht lesbar, entsteht das Schreiben ohne Logo.
pub fn bild(c: &Connection, firma: i64) -> Res<Option<Bild>> {
    Ok(gespeichert(c, firma)?.and_then(|b| aus_png(&b).ok()).map(|b| b.0))
}

/// Für die Vorschau in den Einstellungen: das Bild und seine Größe auf dem Papier in Millimetern
pub fn zeigen(c: &Connection, co: &Company) -> Res<Value> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let Some(png) = gespeichert(c, co.id)? else { return Ok(Value::Null) };
    let Ok((b, _)) = aus_png(&png) else { return Ok(Value::Null) };
    let (w, h) = b.mass();
    let mm = |p: f64| (p * 25.4 / 72.0).round().max(1.0) as i64;
    // Füllt das Bild den Bereich wegen zu weniger Bildpunkte nicht aus, sagt das die Oberfläche
    let klein = (BREITE / b.breite as f64).min(HOEHE / b.hoehe as f64) > GROESSTER_PUNKT;
    Ok(json!({ "b64": STANDARD.encode(&png), "breite": b.breite, "hoehe": b.hoehe, "mm": [mm(w), mm(h)], "klein": klein }))
}

/// Speichert ein geprüftes Bild. Das Protokoll nennt nur die Maße.
pub fn setzen(c: &Connection, co: &Company, b: &Bild) -> Res<Value> {
    let png = als_png(b.breite, b.hoehe, png::ColorType::Rgba, &b.rgba);
    let alt = gespeichert(c, co.id)?;
    if alt.as_deref() != Some(&png[..]) {
        exec(c, "INSERT INTO logos(company_id, image, changed) VALUES(?,?,?) ON CONFLICT(company_id) DO UPDATE SET image=excluded.image, changed=excluded.changed", params![co.id, png, db::now()])?;
        let wort = if alt.is_some() { "ersetzt" } else { "gesetzt" };
        audit(c, co.id, "geändert", "firma", co.id, &format!("Logo {wort}, {} mal {} Bildpunkte", b.breite, b.hoehe), Value::Null)?;
    }
    zeigen(c, co)
}

pub fn entfernen(c: &Connection, co: &Company) -> Res<()> {
    if exec(c, "DELETE FROM logos WHERE company_id=?", params![co.id])? > 0 {
        audit(c, co.id, "entfernt", "firma", co.id, "Logo entfernt", Value::Null)?;
    }
    Ok(())
}
