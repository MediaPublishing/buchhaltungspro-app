//! Zeigt, was die Texterkennung dieses Systems aus Dateien liest: `cargo run -p bp-recognition --example lesen -- datei.jpg`
use bp_core::extract::Recognizer;

fn main() {
    for path in std::env::args().skip(1) {
        let data = std::fs::read(&path).expect("Datei lesen");
        let mime = if data.starts_with(b"%PDF") { "application/pdf" } else { "image/jpeg" };
        let a = bp_recognition::SystemRecognizer.analyze(&data, mime).expect("Erkennung");
        println!("{path}: {}", a.method);
        for l in &a.lines {
            println!("{} {:.3} {:.3} {:.3} {:.3} {}", l.page, l.x, l.y, l.w, l.h, l.text);
        }
    }
}
