#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Kleines Startprogramm für die Erweiterung in Claude, siehe erweiterung.rs. Claude startet es aus seinem eigenen Ordner,
//! es startet das installierte Buchhaltungspro mit dem Wort „mcp“ und reicht Ein- und Ausgabe unverändert durch.
//! Weil es selbst nichts über die Buchhaltung weiß, bleibt die Verbindung nach einem Update der App bestehen.
//! Aufruf: buchhaltungspro-start --programm <Pfad> [weitere Angaben für Buchhaltungspro]
use std::{path::PathBuf, process::Command};

/// Zuerst der Ort, an dem die App beim Einrichten lag, danach die üblichen Orte
fn orte(eingerichtet: Option<String>) -> Vec<PathBuf> {
    let mut l: Vec<PathBuf> = eingerichtet.map(PathBuf::from).into_iter().collect();
    let umgebung = |k: &str| std::env::var_os(k).map(PathBuf::from);
    if cfg!(windows) {
        l.extend(["LOCALAPPDATA", "ProgramFiles"].iter().filter_map(|k| umgebung(k)).map(|p| p.join("Buchhaltungspro").join("buchhaltungspro.exe")));
    } else {
        let app = "Applications/Buchhaltungspro.app/Contents/MacOS/buchhaltungspro";
        l.push(PathBuf::from("/").join(app));
        l.extend(umgebung("HOME").map(|p| p.join(app)));
    }
    l
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let eingerichtet = match args.iter().position(|a| a == "--programm") {
        Some(i) if i + 1 < args.len() => args.drain(i..i + 2).nth(1),
        _ => None,
    };
    let Some(programm) = orte(eingerichtet).into_iter().find(|p| p.is_file()) else {
        // Claude zeigt diese Zeile in seinem Protokoll
        eprintln!("Buchhaltungspro wurde nicht gefunden. Öffne die App und richte die Verbindung unter „AI-Zugriff“ neu ein.");
        std::process::exit(1);
    };
    let mut c = Command::new(programm);
    c.arg("mcp").args(args);
    #[cfg(unix)]
    {
        // Ersetzt dieses Programm. Beendet Claude es, endet damit auch Buchhaltungspro.
        use std::os::unix::process::CommandExt;
        eprintln!("Buchhaltungspro ließ sich nicht starten: {}", c.exec().kind());
        std::process::exit(1);
    }
    #[cfg(not(unix))]
    std::process::exit(match c.status() {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            eprintln!("Buchhaltungspro ließ sich nicht starten: {}", e.kind());
            1
        }
    });
}
