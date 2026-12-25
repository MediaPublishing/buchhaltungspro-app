//! Prüfbild des Fensters, ohne der Person den Fokus zu nehmen.
use block2::RcBlock;
use objc2::{rc::Retained, runtime::AnyObject, MainThreadMarker};
use objc2_app_kit::{NSApplicationActivationOptions, NSBitmapImageFileType, NSBitmapImageRep, NSImage, NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSDictionary, NSError, NSNumber};
use objc2_web_kit::{WKSnapshotConfiguration, WKWebView};
use std::path::PathBuf;
use tauri::Manager;

/// Prozess, der vor dem Start vorne war
pub fn frontmost() -> Option<i32> {
    NSWorkspace::sharedWorkspace().frontmostApplication().map(|a| a.processIdentifier())
}

pub fn give_back_focus(pid: Option<i32>) {
    if let Some(a) = pid.and_then(NSRunningApplication::runningApplicationWithProcessIdentifier) {
        a.activateWithOptions(NSApplicationActivationOptions::empty());
    }
}

fn write(img: *mut NSImage, path: &PathBuf) -> Result<(), String> {
    // SAFETY: WebKit übergibt ein gültiges Bild oder null.
    let img = unsafe { img.as_ref() }.ok_or("kein Bild erhalten")?;
    let tiff = img.TIFFRepresentation().ok_or("Bild ohne Daten")?;
    let rep = NSBitmapImageRep::imageRepWithData(&tiff).ok_or("Bild nicht lesbar")?;
    // SAFETY: leere Einstellungen sind erlaubt.
    let png = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::<_, AnyObject>::new()) }.ok_or("PNG fehlgeschlagen")?;
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    std::fs::write(path, png.to_vec()).map_err(|e| e.to_string())
}

pub fn take(w: &tauri::WebviewWindow, path: PathBuf) {
    let h = w.app_handle().clone();
    let r = w.with_webview(move |pw| {
        // SAFETY: with_webview läuft im Hauptthread und liefert die lebende WKWebView.
        unsafe {
            let web: Retained<WKWebView> = Retained::retain(pw.inner().cast()).expect("Webansicht fehlt");
            let conf = WKSnapshotConfiguration::new(MainThreadMarker::new().expect("Hauptthread"));
            // BP_BILDBREITE zeichnet schärfer als der Bildschirm, zum Beispiel für die Webseite
            if let Some(b) = std::env::var("BP_BILDBREITE").ok().and_then(|b| b.parse::<f64>().ok()) {
                conf.setSnapshotWidth(Some(&NSNumber::new_f64(b)));
            }
            let done = RcBlock::new(move |img: *mut NSImage, err: *mut NSError| {
                let code = match write(img, &path) {
                    Ok(()) => 0,
                    Err(m) => {
                        eprintln!("Prüfbild fehlgeschlagen: {m} {:?}", err.as_ref().map(|e| e.localizedDescription().to_string()));
                        1
                    }
                };
                h.exit(code);
            });
            web.takeSnapshotWithConfiguration_completionHandler(Some(&conf), &done);
        }
    });
    if let Err(e) = r {
        eprintln!("Prüfbild fehlgeschlagen: {e}");
        std::process::exit(1);
    }
}
