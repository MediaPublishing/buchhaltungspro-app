//! Desktop-Erweiterung für Claude: eine `.mcpb`-Datei, also ein ZIP mit `manifest.json` und dem Startprogramm aus start.rs.
//! Ob das Manifest auf ein Programm außerhalb des Pakets zeigen darf, ist nicht belegt. Deshalb zeigt es auf das Startprogramm im Paket.
use serde_json::{json, Value};
use std::{
    io::{Cursor, Write},
    path::{Path, PathBuf},
};
use zip::{write::SimpleFileOptions, ZipWriter};

/// So heißt das Startprogramm neben der App und im Paket
const START: &str = "buchhaltungspro-start";

/// Nur Felder, die für Fassung 0.3 belegt sind
fn manifest(programm: &str, args: &[String]) -> Value {
    // „mcp“ ergänzt das Startprogramm selbst
    let args: Vec<&str> = ["--programm", programm].into_iter().chain(args.iter().map(String::as_str).filter(|a| *a != crate::mcp::WORD)).collect();
    json!({
        "manifest_version": "0.3", "name": "buchhaltungspro", "version": env!("CARGO_PKG_VERSION"),
        "description": "Belege, Konten und Auswertungen aus Buchhaltungspro lesen und Buchungen vorschlagen. Was erlaubt ist, legst du in Buchhaltungspro fest.",
        "author": { "name": "Buchhaltungspro" },
        "server": { "type": "binary", "entry_point": format!("server/{START}"), "mcp_config": { "command": format!("${{__dirname}}/server/{START}"), "args": args, "env": {} } }
    })
}

fn paket(start: &[u8], manifest: &Value) -> Result<Vec<u8>, String> {
    let packen = || -> zip::result::ZipResult<Vec<u8>> {
        let mut z = ZipWriter::new(Cursor::new(vec![]));
        let o = SimpleFileOptions::default();
        z.start_file("manifest.json", o.unix_permissions(0o644))?;
        z.write_all(serde_json::to_string_pretty(manifest).unwrap_or_default().as_bytes())?;
        // Unter Windows hängt Claude die Endung selbst an
        z.start_file(format!("server/{START}{}", std::env::consts::EXE_SUFFIX), o.unix_permissions(0o755))?;
        z.write_all(start)?;
        Ok(z.finish()?.into_inner())
    };
    packen().map_err(|_| "Die Erweiterung ließ sich nicht zusammenstellen.".into())
}

/// Stellt die Erweiterung zusammen und legt sie in den Datenordner. Liefert ihren Pfad.
pub fn erstellen(ordner: &Path, eigener: Option<&Path>) -> Result<PathBuf, String> {
    let s = crate::mcp::setup(eigener)?;
    let programm = s["program"].as_str().unwrap_or_default();
    let args: Vec<String> = s["args"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(String::from)).collect();
    let start = std::fs::read(Path::new(programm).with_file_name(format!("{START}{}", std::env::consts::EXE_SUFFIX))).map_err(|_| "In deiner Installation fehlt das Startprogramm für Claude. Installiere Buchhaltungspro neu oder nimm den Weg zum Kopieren.")?;
    let b = paket(&start, &manifest(programm, &args))?;
    let nein = |_| "Die Erweiterung ließ sich nicht ablegen.".to_string();
    let ziel = ordner.join("Claude-Erweiterung");
    std::fs::create_dir_all(&ziel).map_err(nein)?;
    let ziel = std::path::absolute(ziel.join("Buchhaltungspro.mcpb")).map_err(nein)?;
    std::fs::write(&ziel, b).map_err(nein)?;
    Ok(ziel)
}

/// Öffnet die Datei mit der Claude-App. Liefert, ob das System die App gefunden hat. Installiert wird erst nach der Frage von Claude.
pub fn oeffnen(datei: &Path) -> bool {
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("/usr/bin/open").args(["-a", "Claude"]).arg(datei).status().is_ok_and(|s| s.success());
    // Windows öffnet die Datei mit dem Programm, das für diese Endung zuständig ist, und meldet nicht, ob es eines gibt
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("explorer").arg(datei).spawn().is_ok();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let r = std::process::Command::new("xdg-open").arg(datei).spawn().is_ok();
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn paket_zeigt_nur_auf_sich_selbst() {
        let m = manifest("/Applications/Buchhaltungspro.app/Contents/MacOS/buchhaltungspro", &["mcp".into(), "--data-dir".into(), "/a b".into()]);
        for f in ["name", "version", "description"] { assert!(!m[f].as_str().unwrap().is_empty()); }
        assert_eq!((&m["manifest_version"], &m["author"]["name"], &m["server"]["type"]), (&json!("0.3"), &json!("Buchhaltungspro"), &json!("binary")));
        assert_eq!(m["server"]["mcp_config"]["command"], "${__dirname}/server/buchhaltungspro-start");
        assert_eq!(m["server"]["mcp_config"]["args"], json!(["--programm", "/Applications/Buchhaltungspro.app/Contents/MacOS/buchhaltungspro", "--data-dir", "/a b"]));
        let mut z = zip::ZipArchive::new(Cursor::new(paket(b"programm", &m).unwrap())).unwrap();
        let mut s = String::new();
        z.by_name("manifest.json").unwrap().read_to_string(&mut s).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&s).unwrap(), m);
        let mut p = z.by_name(&format!("server/{START}{}", std::env::consts::EXE_SUFFIX)).unwrap();
        // Unter Windows gibt es kein Ausführungsrecht, dort zählt die Endung .exe
        if cfg!(unix) { assert_eq!(p.unix_mode().map(|m| m & 0o777), Some(0o755)); }
        let mut b = vec![];
        p.read_to_end(&mut b).unwrap();
        assert_eq!(b, b"programm");
    }
}
