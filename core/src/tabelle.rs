//! Tabellen aus fremden Programmen lesen: CSV (UTF-8 oder Windows-1252) und Excel (XLSX), auch aus einem ZIP.
use crate::{
    bank_import::{decode, parse_csv},
    db::Res,
    extract, db,
};
use calamine::{Data, Reader, Xlsx};
use std::io::{Cursor, Read};

pub const MAX_BYTES: usize = 20_000_000;
const MAX_ROWS: usize = 50_000;
const MAX_ENTRIES: usize = 500;
/// Alle Tabellen eines ZIP zusammen, entpackt
const MAX_UNPACKED: usize = 60_000_000;

pub struct Sheet {
    /// CSV, Excel oder DATEV
    pub format: &'static str,
    pub sheets: Vec<String>,
    pub sheet: String,
    /// Alle Zeilen der Datei. Die Zeilennummer für Menschen ist der Index plus eins.
    pub rows: Vec<Vec<String>>,
}

/// Excel speichert Beträge als Gleitkommazahl. Hier entsteht daraus wieder die Schreibweise mit Komma.
fn number(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        return format!("{v:.0}");
    }
    format!("{v:.6}").trim_end_matches('0').trim_end_matches('.').replace('.', ",")
}

fn cell(d: &Data) -> String {
    match d {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Float(v) => number(*v),
        Data::Int(v) => v.to_string(),
        Data::Bool(v) => if *v { "ja" } else { "nein" }.into(),
        Data::DateTime(t) if t.is_datetime() => {
            let (y, m, d, ..) = t.to_ymd_hms_milli();
            format!("{y:04}-{m:02}-{d:02}")
        }
        Data::DateTime(t) => number(t.as_f64()),
        Data::DateTimeIso(s) => s.chars().take(10).collect(),
        Data::DurationIso(s) => s.clone(),
        Data::Error(e) => e.to_string(),
    }
}

fn excel(bytes: &[u8], want: &str) -> Res<Sheet> {
    let bad = "Die Excel-Datei lässt sich nicht lesen. Öffne sie in Excel und speichere sie neu als „Excel-Arbeitsmappe (.xlsx)“, ohne Kennwort.";
    let mut book: Xlsx<_> = calamine::open_workbook_from_rs(Cursor::new(bytes)).map_err(|_| bad.to_string())?;
    let sheets = book.sheet_names();
    let sheet = sheets.iter().find(|s| *s == want).or(sheets.first()).cloned().ok_or(bad)?;
    let range = book.worksheet_range(&sheet).map_err(|_| bad.to_string())?;
    let (top, left) = range.start().map(|(r, c)| (r as usize, c as usize)).unwrap_or((0, 0));
    if top + range.height() > MAX_ROWS || left + range.width() > 500 {
        return Err(too_long());
    }
    // Leere Zeilen und Spalten am Anfang bleiben stehen, damit Zeilennummern zu Excel passen
    let mut rows = vec![vec![]; top];
    rows.extend(range.rows().map(|r| std::iter::repeat_n(String::new(), left).chain(r.iter().map(cell)).collect::<Vec<_>>()));
    Ok(Sheet { format: "Excel", sheets, sheet, rows })
}

fn too_long() -> String {
    format!("Die Tabelle hat mehr als {MAX_ROWS} Zeilen. Teile sie in kleinere Zeiträume.")
}

pub fn read(bytes: &[u8], sheet: &str) -> Res<Sheet> {
    if bytes.len() > MAX_BYTES {
        return Err("Die Datei ist größer als 20 MB. Teile sie in kleinere Zeiträume.".into());
    }
    if bytes.starts_with(b"PK") {
        return excel(bytes, sheet);
    }
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return Err("Das ist eine alte oder mit Kennwort geschützte Excel-Datei. Speichere sie in Excel als „Excel-Arbeitsmappe (.xlsx)“ ohne Kennwort.".into());
    }
    if bytes.starts_with(b"%PDF") {
        return Err("Das ist ein PDF. Für den Umstieg brauche ich eine Tabelle als CSV oder Excel.".into());
    }
    // Excel schreibt „Unicode-Text“ als UTF-16
    let text = match bytes {
        [0xFF, 0xFE, rest @ ..] => String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect::<Vec<_>>()),
        [0xFE, 0xFF, rest @ ..] => String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|b| u16::from_be_bytes(*b)).collect::<Vec<_>>()),
        _ => decode(bytes),
    };
    if text.contains('\0') {
        return Err("Die Datei enthält keinen lesbaren Text. Exportiere sie als CSV oder Excel.".into());
    }
    if text.trim().is_empty() {
        return Err("Die Datei ist leer.".into());
    }
    let datev = text.trim_start_matches(['"', '\u{feff}']).get(..4).is_some_and(|x| x == "EXTF" || x == "DTVF");
    if datev {
        return Ok(Sheet { format: "DATEV", sheets: vec![], sheet: String::new(), rows: limit(parse_csv(&text, ';'))? });
    }
    // Das Trennzeichen mit den meisten gleich breiten Zeilen gewinnt
    let rows = [';', '\t', ',']
        .iter()
        .map(|sep| parse_csv(&text, *sep))
        .max_by_key(|rows| {
            let wide = rows.iter().take(200).map(Vec::len).max().unwrap_or(0);
            if wide < 2 { 0 } else { rows.iter().take(200).filter(|r| r.len() == wide).count() * wide.min(6) }
        })
        .unwrap_or_default();
    if rows.iter().all(|r| r.len() < 2) {
        return Err("In der Datei stecken keine Spalten. Ist das eine Tabelle als CSV oder Excel?".into());
    }
    Ok(Sheet { format: "CSV", sheets: vec![], sheet: String::new(), rows: limit(rows)? })
}

/// Inhalt eines ZIP, nur im Arbeitsspeicher. Auf die Platte schreibt der Import nichts davon.
pub struct Packed {
    pub files: Vec<(String, Vec<u8>)>,
    /// Was keine Tabelle ist und deshalb liegen bleibt
    pub skipped: Vec<String>,
}

/// Holt die Tabellen aus einem ZIP. Größen zählen beim Lesen, die Angaben im ZIP selbst könnten falsch sein.
pub fn unpack(bytes: &[u8]) -> Res<Packed> {
    let bad = |_| "Das ZIP lässt sich nicht lesen. Lade es im alten Programm noch einmal herunter.".to_string();
    if bytes.len() > MAX_BYTES {
        return Err("Das ZIP ist größer als 20 MB. Exportiere kleinere Zeiträume.".into());
    }
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(bad)?;
    if z.len() > MAX_ENTRIES {
        return Err(format!("In dem ZIP stecken mehr als {MAX_ENTRIES} Dateien. Exportiere nur die Buchungsdaten, ohne Belegbilder."));
    }
    let mut out = Packed { files: vec![], skipped: vec![] };
    let mut total = 0;
    for i in 0..z.len() {
        let (name, dir, locked) = {
            let f = z.by_index_raw(i).map_err(bad)?;
            (f.name().map_err(bad)?.to_string(), f.is_dir(), f.encrypted())
        };
        let parts: Vec<&str> = name.split(['/', '\\']).collect();
        if parts[0].is_empty() || parts.contains(&"..") || name.contains([':', '\0']) {
            return Err("Das ZIP enthält einen Pfad, der aus dem Ordner hinausführt. So etwas schreibt kein Buchhaltungsprogramm, ich lese es nicht.".into());
        }
        let base = parts[parts.len() - 1].to_string();
        // macOS legt beim Packen eigene Begleitdateien dazu
        if dir || base.starts_with('.') || parts[0] == "__MACOSX" {
            continue;
        }
        let low = base.to_lowercase();
        if ![".csv", ".txt", ".xlsx"].iter().any(|x| low.ends_with(x)) {
            out.skipped.push(base);
            continue;
        }
        if locked {
            return Err("Das ZIP ist mit einem Kennwort geschützt. Entpacke es zuerst und zieh die Dateien daraus ins Fenster.".into());
        }
        let mut data = vec![];
        z.by_index(i).map_err(bad)?.take(MAX_BYTES as u64 + 1).read_to_end(&mut data).map_err(|_| format!("„{base}“ im ZIP ist beschädigt. Lade es im alten Programm noch einmal herunter."))?;
        total += data.len();
        if data.len() > MAX_BYTES || total > MAX_UNPACKED {
            return Err("Der Inhalt des ZIP ist zu groß. Exportiere kleinere Zeiträume.".into());
        }
        out.files.push((base, data));
    }
    if out.files.is_empty() {
        return Err("In dem ZIP steckt keine Tabelle als CSV oder Excel.".into());
    }
    Ok(out)
}

fn limit(rows: Vec<Vec<String>>) -> Res<Vec<Vec<String>>> {
    if rows.len() > MAX_ROWS { Err(too_long()) } else { Ok(rows) }
}

/// Datum in den üblichen Schreibweisen, auch „31012026“ und „20260131“
pub fn date(s: &str) -> Option<String> {
    let s = s.trim();
    if s.len() == 8 && s.bytes().all(|b| b.is_ascii_digit()) {
        let iso = format!("{}-{}-{}", &s[..4], &s[4..6], &s[6..]);
        let de = format!("{}-{}-{}", &s[4..], &s[2..4], &s[..2]);
        return [iso, de].into_iter().find(|d| db::valid_date(d) && ("1990".."2100").contains(&&d[..4]));
    }
    extract::dates_in(s).first().map(|d| d.0.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zahlen_aus_excel_werden_beträge() {
        for (v, t) in [(1200.0, "1200"), (1234.5, "1234,5"), (0.1 + 0.2, "0,3"), (-99.99, "-99,99"), (1234.567, "1234,567")] {
            assert_eq!(number(v), t);
        }
        assert_eq!(crate::money::parse(&number(1234.567)), None, "drei Nachkommastellen sind kein Geldbetrag");
    }

    #[test]
    fn trennzeichen_und_zeichensatz() {
        let r = read("Name;Ort\nMüller, Söhne & Co.;Köln\n".as_bytes(), "").unwrap();
        assert_eq!(r.rows[1], ["Müller, Söhne & Co.", "Köln"]);
        let r = read(b"Name,Ort\n\"M\xfcller, S\xf6hne\",K\xf6ln\n", "").unwrap();
        assert_eq!(r.rows[1], ["Müller, Söhne", "Köln"]);
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain("Name\tOrt\nGröße\tÜlm\n".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(read(&utf16, "").unwrap().rows[1], ["Größe", "Ülm"]);
        for bad in [&b""[..], b"nur Text ohne Spalten", b"%PDF-1.4", b"PK\x03\x04kaputt", b"\xD0\xCF\x11\xE0alt"] {
            assert!(read(bad, "").is_err());
        }
    }

    #[test]
    fn datumsformen() {
        for s in ["31.01.2026", "2026-01-31", "20260131", "31012026", "31.1.26"] {
            assert_eq!(date(s).as_deref(), Some("2026-01-31"), "{s}");
        }
        assert_eq!(date("31.02.2026"), None);
        assert_eq!(date("99999999"), None);
    }
}
