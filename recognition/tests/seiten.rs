//! Mehrseitige TIFF-Scans: Jede Seite wird gelesen, nicht nur die erste.
#![cfg(any(target_os = "macos", target_os = "windows"))]
use bp_core::extract::Recognizer;
use bp_recognition::SystemRecognizer;

#[test]
fn tiff_mit_zwei_seiten_wird_ganz_gelesen() {
    let a = SystemRecognizer.analyze(include_bytes!("daten/zwei-seiten.tiff"), "image/tiff").unwrap();
    assert_eq!((a.pages.len(), a.page_count), (2, 2));
    let page = |n: usize| a.lines.iter().filter(|l| l.page == n).map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ");
    assert!(page(0).contains("Papierwerk") && page(1).contains("119,00"), "{} / {}", page(0), page(1));
}
