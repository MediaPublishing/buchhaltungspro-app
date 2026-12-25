//! Prüfbild des Fensters unter Windows, direkt aus der Webansicht.
use std::path::{Path, PathBuf};
use tauri::Manager;
use webview2_com::{CallDevToolsProtocolMethodCompletedHandler, CapturePreviewCompletedHandler, Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG};
use windows::{
    core::{Result, HSTRING},
    Win32::{
        System::Com::{IStream, STGM_CREATE, STGM_SHARE_EXCLUSIVE, STGM_WRITE},
        UI::Shell::SHCreateStreamOnFileEx,
    },
};

fn file(path: &Path) -> Result<IStream> {
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let path = std::path::absolute(path).unwrap_or_else(|_| path.into());
    // SAFETY: Der Pfad lebt bis zum Ende des Aufrufs.
    unsafe { SHCreateStreamOnFileEx(&HSTRING::from(path.as_path()), (STGM_CREATE | STGM_WRITE | STGM_SHARE_EXCLUSIVE).0, 0x80, true, None) }
}

/// Mehrere Prüffenster laufen gleichzeitig, aber nur eines hat den Fokus. Ohne ihn meldet die Webansicht kein Verlassen von Feldern.
/// In Prüfungen verhält sich deshalb jedes Fenster so, als wäre es vorne.
pub fn act_focused(w: &tauri::WebviewWindow) {
    let r = w.with_webview(|pw| {
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|r, _| r));
        let (name, params) = (HSTRING::from("Emulation.setFocusEmulationEnabled"), HSTRING::from("{\"enabled\":true}"));
        // SAFETY: with_webview läuft im Hauptthread und liefert die lebende Webansicht.
        let r = unsafe { pw.controller().CoreWebView2().and_then(|v| v.CallDevToolsProtocolMethod(&name, &params, &done)) };
        if let Err(e) = r {
            eprintln!("Fokus für die Prüfung nicht gesetzt: {e}");
        }
    });
    if let Err(e) = r {
        eprintln!("Fokus für die Prüfung nicht gesetzt: {e}");
    }
}

pub fn take(w: &tauri::WebviewWindow, path: PathBuf) {
    let h = w.app_handle().clone();
    let r = w.with_webview(move |pw| {
        let run = || -> Result<()> {
            let out = file(&path)?;
            let keep = out.clone();
            let done = CapturePreviewCompletedHandler::create(Box::new(move |r| {
                // Erst schließen, dann beenden, sonst fehlt das Ende der Datei
                drop(keep);
                if let Err(e) = &r {
                    eprintln!("Prüfbild fehlgeschlagen: {e}");
                }
                h.exit(r.is_err() as i32);
                Ok(())
            }));
            // SAFETY: with_webview läuft im Hauptthread und liefert die lebende Webansicht.
            unsafe { pw.controller().CoreWebView2()?.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &out, &done) }
        };
        if let Err(e) = run() {
            eprintln!("Prüfbild fehlgeschlagen: {e}");
            std::process::exit(1);
        }
    });
    if let Err(e) = r {
        eprintln!("Prüfbild fehlgeschlagen: {e}");
        std::process::exit(1);
    }
}
