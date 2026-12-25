//! Zeichnet die beiden erfundenen Kassenbons als PDF. Daraus entstehen die Fotos in demo-assets.
use bp_core::pdf::{Font, Pdf, W};

fn bon(lines: &[(&str, &str, f64, bool)]) -> Vec<u8> {
    let mut p = Pdf::new();
    let (l, r, ink) = (40.0, W - 40.0, (0.13, 0.13, 0.15));
    let mut y = 60.0;
    for (a, b, size, center) in lines {
        let f = Font::Mono;
        if *center {
            let w = bp_core::pdf::width(a, *size, f);
            p.text((W - w) / 2.0, y, *size, f, ink, a);
        } else if *a == "-" {
            p.line(l, y - 6.0, r, y - 6.0, 1.2, ink);
        } else {
            p.text(l, y, *size, f, ink, a);
            p.right(r, y, *size, f, ink, b);
        }
        y += size * 1.45;
    }
    p.finish()
}

fn main() {
    let dir = std::env::args().nth(1).expect("Zielordner angeben");
    let meal = bon(&[
        ("Gasthaus Zur alten Linde", "", 30.0, true), ("Lindenplatz 1, 12345 Musterstadt", "", 19.0, true), ("USt-IdNr. DE999000120", "", 19.0, true), ("", "", 14.0, true),
        ("Tisch 7", "Bewirtungsbeleg", 21.0, false), ("-", "", 14.0, false),
        ("2 x Tagesgericht", "37,00", 21.0, false), ("1 x Gemüsepfanne", "16,50", 21.0, false), ("3 x Apfelschorle 0,4", "13,50", 21.0, false), ("3 x Kaffee", "12,00", 21.0, false), ("1 x Apfelkuchen", "7,40", 21.0, false),
        ("-", "", 14.0, false), ("SUMME EUR", "86,40", 28.0, false), ("", "", 10.0, true),
        ("19,00% MwSt", "13,79", 20.0, false), ("Netto", "72,61", 20.0, false), ("", "", 10.0, true),
        ("Kartenzahlung girocard", "86,40", 20.0, false), ("26.11.2026  13:42 Uhr", "Bon-Nr. 20931", 20.0, false), ("", "", 14.0, true),
        ("Vielen Dank und bis bald!", "", 20.0, true), ("Frei erfundener Beispielbeleg", "", 16.0, true),
    ]);
    let shop = bon(&[
        ("Kaufhalle Mitte e.K.", "", 32.0, true), ("Marktplatz 3, 12345 Musterstadt", "", 19.0, true), ("USt-IdNr. DE999000121", "", 19.0, true), ("", "", 14.0, true), ("-", "", 14.0, false),
        ("Kaffeebohnen 1 kg      B", "16,99", 21.0, false), ("Hafermilch 6 x 1 l     B", "9,54", 21.0, false), ("Spülmittel             A", "2,49", 21.0, false), ("Küchenrolle            A", "4,95", 21.0, false), ("Müllbeutel             A", "3,29", 21.0, false),
        ("-", "", 14.0, false), ("SUMME EUR", "37,26", 28.0, false), ("Gegeben Bar", "50,00", 20.0, false), ("Rückgeld", "12,74", 20.0, false), ("", "", 10.0, true),
        ("A 19,0% MwSt  Netto  9,02", "1,71", 20.0, false), ("B  7,0% MwSt  Netto 24,79", "1,74", 20.0, false), ("", "", 10.0, true),
        ("16.12.2026  09:17 Uhr", "Bon-Nr. 4711", 20.0, false), ("", "", 14.0, true), ("Danke für Ihren Einkauf", "", 20.0, true), ("Frei erfundener Beispielbeleg", "", 16.0, true),
    ]);
    std::fs::write(format!("{dir}/bewirtung.pdf"), meal).unwrap();
    std::fs::write(format!("{dir}/kassenbon.pdf"), shop).unwrap();
}
