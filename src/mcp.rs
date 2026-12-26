//! Zugang für die eigene AI-App. Sie startet dieses Programm mit dem Wort „mcp“ und spricht mit ihm über Ein- und Ausgabe.
//! Dabei entsteht kein Fenster und kein Netzwerkanschluss. Was erlaubt ist, entscheidet core/src/mcp.rs.
use bp_core::{api::App, mcp::Server};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Das erste Wort nach dem Programmnamen
pub const WORD: &str = "mcp";
const CONF: &str = include_str!("../tauri.conf.json");

/// Derselbe Ordner, den auch das Fenster nimmt
pub fn data_dir() -> Option<PathBuf> {
    let conf: Value = serde_json::from_str(CONF).ok()?;
    Some(dirs::data_dir()?.join(conf["identifier"].as_str()?))
}

/// Läuft, bis die AI-App die Verbindung schließt. Liefert den Rückgabewert des Programms.
pub fn run(dir: Option<PathBuf>) -> i32 {
    let Some(db) = dir.or_else(data_dir).map(|d| d.join("buchhaltungspro.sqlite")) else { return 1 };
    // Die Ausgabe gehört dem Protokoll. Meldungen zu Programmfehlern könnten Daten enthalten und bleiben weg.
    std::panic::set_hook(Box::new(|_| {}));
    let open = || App::attach(&db, Box::new(bp_recognition::SystemRecognizer));
    match Server::new(open).serve(std::io::stdin().lock(), std::io::stdout().lock()) {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

/// Ein Wert für die Befehlszeile. Auf dem Mac in einfachen, unter Windows in doppelten Anführungszeichen.
fn quote(s: &str, windows: bool) -> String {
    if windows { format!("\"{s}\"") } else { format!("'{}'", s.replace('\'', r"'\''")) }
}

/// Der Weg je AI-App nach der Dokumentation ihres Anbieters, Stand 25.12.2026, siehe docs/ENTWICKLUNG.md.
/// Eine App kommt erst dazu, wenn ihr Weg belegt ist. Steht dort für Windows kein Speicherort, nennt die App auch keinen.
/// Ein Schritt ist ein Satz, dazu oft etwas zum Kopieren.
fn steps(program: &str, args: &[String], windows: bool) -> Vec<Value> {
    let run = std::iter::once(quote(program, windows)).chain(args.iter().map(|a| if a.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') { a.clone() } else { quote(a, windows) })).collect::<Vec<_>>().join(" ");
    let config = serde_json::to_string_pretty(&json!({ "mcpServers": { "buchhaltungspro": { "command": program, "args": args, "env": {} } } })).unwrap_or_default();
    let terminal = if windows { "Öffne im Startmenü „Terminal“ oder „PowerShell“, füge die Zeile ein und drücke die Eingabetaste." } else { "Öffne das Programm „Terminal“, füge die Zeile ein und drücke die Eingabetaste." };
    let merge = "Füge das ein und speichere. Steht dort schon etwas unter „mcpServers“, ergänze nur den Teil ab „buchhaltungspro“.";
    let s = |text: &str| json!({ "text": text });
    let copy = |text: &str, line: &str| json!({ "text": text, "line": line });
    let ask = |app: &str| s(&format!("Starte {app} neu und frage zum Beispiel: „Welche Belege warten in Buchhaltungspro?“"));
    let cli = |app: &str, line: String| vec![copy("Kopiere diese Zeile.", &line), s(terminal), ask(app)];
    let desktop = if windows { r"%APPDATA%\Claude\claude_desktop_config.json" } else { "~/Library/Application Support/Claude/claude_desktop_config.json" };
    let app = |app: &str, to: &str, note: &str, steps: Vec<Value>| json!({ "app": app, "to": to, "note": note, "steps": steps });
    vec![
        app("Claude Desktop", "Anthropic", "", vec![
            copy("Öffne in Claude „Einstellungen“, „Developer“, „Edit Config“. Das zeigt dir diese Datei:", desktop),
            copy(merge, &config),
            s("Beende Claude ganz und starte es neu. Frage zum Beispiel: „Welche Belege warten in Buchhaltungspro?“"),
        ]),
        app("Claude Code", "Anthropic", "", cli("Claude Code", format!("claude mcp add --transport stdio --scope user buchhaltungspro -- {run}"))),
        app("ChatGPT-Desktop", "OpenAI", "ChatGPT im Browser kann keine Programme auf deinem Rechner starten, dort geht es nicht. Die Desktop-App und Codex teilen sich ihre Einstellungen, ein Eintrag gilt für beide.", vec![
            s("Öffne „Settings“, „MCP servers“, „Add server“ und wähle „STDIO“."),
            copy("Name", "buchhaltungspro"),
            copy("Befehl (Command)", program),
            copy("Argumente", &args.join(" ")),
            s("Speichere, wähle „Restart“ und frage zum Beispiel: „Welche Belege warten in Buchhaltungspro?“"),
        ]),
        app("Codex", "OpenAI", "Codex und die ChatGPT-Desktop-App teilen sich ihre Einstellungen, ein Eintrag gilt für beide.", cli("Codex", format!("codex mcp add buchhaltungspro -- {run}"))),
        app("Antigravity", "Google", if windows { "Google nennt den Speicherort dieser Datei für Windows nicht ausdrücklich." } else { "" }, vec![
            if windows { s("Öffne in Antigravity die Datei „mcp_config.json“ mit den MCP-Servern.") } else { copy("Öffne diese Datei in einem Texteditor. Gibt es sie noch nicht, lege sie an.", "~/.gemini/config/mcp_config.json") },
            copy(merge, &config),
            ask("Antigravity"),
        ]),
        app("Gemini CLI", "Google", "Google löst die Gemini CLI durch Antigravity ab. Nutzt du schon Antigravity, nimm den Weg dort.", cli("die Gemini CLI", format!("gemini mcp add -s user buchhaltungspro {run}"))),
        app("Grok Build", "xAI", "Mit Grok im Browser und in den Grok-Apps geht es nicht. Sie erreichen nur Dienste im Internet, und deine Buchhaltung gehört dort nicht hin.", cli("Grok Build", format!("grok mcp add buchhaltungspro -- {run}"))),
    ]
}

/// Liegt das Programm an einem Ort, den das System bald wieder entfernt, wäre die Verbindung morgen kaputt.
fn moving(p: &Path) -> bool {
    let p = p.to_string_lossy();
    p.contains("/AppTranslocation/") || p.starts_with("/Volumes/")
}

pub fn setup(dir: Option<&Path>) -> Result<Value, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if moving(&exe) {
        return Err("Zieh Buchhaltungspro zuerst in den Ordner „Programme“ und starte es von dort. Sonst findet deine AI-App es später nicht mehr.".into());
    }
    let program = exe.display().to_string();
    let mut args = vec![WORD.to_string()];
    if let Some(d) = dir {
        args.extend(["--data-dir".into(), std::path::absolute(d).unwrap_or(d.into()).display().to_string()]);
    }
    Ok(json!({ "program": program, "args": args, "steps": steps(&program, &args, cfg!(windows)) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn befehle_bleiben_ein_befehl() {
        let nimm = |l: &[Value], app: &str, n: usize| l.iter().find(|s| s["app"] == app).unwrap()["steps"][n]["line"].as_str().unwrap().to_string();
        let l = steps("/Applications/Meine App's/bp", &["mcp".into()], false);
        assert_eq!(nimm(&l, "Claude Code", 0), r"claude mcp add --transport stdio --scope user buchhaltungspro -- '/Applications/Meine App'\''s/bp' mcp");
        assert_eq!((nimm(&l, "Claude Desktop", 0).as_str(), nimm(&l, "Antigravity", 0).as_str()), ("~/Library/Application Support/Claude/claude_desktop_config.json", "~/.gemini/config/mcp_config.json"));
        let l = steps(r"C:\Program Files\bp.exe", &["mcp".into(), "--data-dir".into(), r"C:\a b".into()], true);
        assert_eq!(nimm(&l, "Codex", 0), r#"codex mcp add buchhaltungspro -- "C:\Program Files\bp.exe" mcp --data-dir "C:\a b""#);
        // In der Datei stehen Pfade so, dass die AI-App genau dasselbe Programm startet
        for app in ["Claude Desktop", "Antigravity"] {
            let v: Value = serde_json::from_str(&nimm(&l, app, 1)).unwrap();
            assert_eq!(v["mcpServers"]["buchhaltungspro"], json!({ "command": r"C:\Program Files\bp.exe", "args": ["mcp", "--data-dir", r"C:\a b"], "env": {} }));
        }
        // Für Windows ist dieser Ort nicht belegt
        assert!(!json!(l).to_string().contains(".gemini") && nimm(&l, "Claude Desktop", 0).starts_with("%APPDATA%"));
        assert!(l.iter().all(|s| ["Anthropic", "OpenAI", "Google", "xAI"].contains(&s["to"].as_str().unwrap())), "jede Einrichtung sagt, an wen die Daten gehen");
        assert!(moving(Path::new("/private/var/folders/x/AppTranslocation/y/bp")) && !moving(Path::new("/Applications/bp")));
    }

    #[test]
    fn datenordner_wie_im_fenster() {
        assert!(data_dir().unwrap().ends_with("app.buchhaltungspro.desktop"));
    }
}
