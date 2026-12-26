//! Belegordner: Was du in den gewählten Ordner legst, landet im Belegeingang. Das klappt auch vom Telefon über einen Cloud-Ordner.
use crate::db::Res;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

pub const DONE: &str = "Übernommen";

/// Versteckte Dateien und fremde Dateiarten sind keine Belege
fn is_receipt(name: &str) -> bool {
    let n = name.to_lowercase();
    !n.starts_with('.') && [".pdf", ".xml", ".jpg", ".jpeg", ".png", ".heic", ".heif", ".tif", ".tiff"].iter().any(|x| n.ends_with(x))
}

/// Alle Belege eines Ordners samt Unterordnern, als Namen ab diesem Ordner. Höchstens 500, das zweite Feld meldet weitere.
pub fn folder(dir: &Path) -> Res<(Vec<String>, bool)> {
    const MAX: usize = 500;
    let mut out = vec![];
    let mut open = vec![(dir.to_path_buf(), String::new(), 0)];
    while let Some((d, before, depth)) = open.pop() {
        let list = match fs::read_dir(&d) {
            Ok(l) => l,
            Err(_) if depth > 0 => continue,
            Err(_) => return Err(format!("Der Ordner „{}“ ist nicht erreichbar.", dir.display())),
        };
        for f in list.flatten() {
            let name = f.file_name().to_string_lossy().to_string();
            // Verweise auf andere Orte folgt die App nicht
            match f.file_type() {
                Ok(t) if t.is_dir() && !name.starts_with('.') && depth < 5 => open.push((f.path(), format!("{before}{name}/"), depth + 1)),
                Ok(t) if t.is_file() && is_receipt(&name) => out.push(format!("{before}{name}")),
                _ => {}
            }
        }
        if out.len() > 20 * MAX {
            break;
        }
    }
    out.sort();
    let more = out.len() > MAX;
    out.truncate(MAX);
    Ok((out, more))
}

/// Eine Datei aus der Liste. Namen, die aus dem Ordner hinausführen, gelten nicht.
pub fn pick(dir: &Path, name: &str) -> Res<(PathBuf, String)> {
    let last = name.rsplit('/').next().unwrap_or("").to_string();
    if !dir.is_dir() || !is_receipt(&last) || name.split('/').any(|x| x.is_empty() || x.starts_with('.') || x.contains(['\\', ':'])) {
        return Err(format!("„{last}“ gehört nicht zu diesem Ordner."));
    }
    let f = name.split('/').fold(dir.to_path_buf(), |p, x| p.join(x));
    if fs::symlink_metadata(&f).is_ok_and(|m| m.is_file()) { Ok((f, last)) } else { Err(format!("„{last}“ gibt es nicht mehr.")) }
}

/// Belege, die fertig geschrieben sind. Unterordner, versteckte und fremde Dateien bleiben unberührt.
pub fn waiting(dir: &Path) -> Res<Vec<PathBuf>> {
    let list = fs::read_dir(dir).map_err(|_| format!("Der Belegordner „{}“ ist gerade nicht erreichbar.", dir.display()))?;
    let mut v: Vec<PathBuf> = list
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| is_receipt(&e.file_name().to_string_lossy()))
        // Halb kopierte Dateien kommen beim nächsten Mal dran
        .filter(|e| e.metadata().is_ok_and(|m| m.len() > 0 && m.modified().ok().and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|d| d > Duration::from_secs(2))))
        .map(|e| e.path())
        .collect();
    v.sort();
    v.truncate(50);
    Ok(v)
}

/// Verschiebt eine übernommene Datei in den Unterordner. Gleiche Namen bekommen eine Nummer, nichts wird überschrieben.
pub fn done(file: &Path) -> Res<()> {
    let bad = |e: std::io::Error| format!("Die Datei ließ sich nicht verschieben: {e}");
    let dir = file.parent().unwrap_or(file).join(DONE);
    fs::create_dir_all(&dir).map_err(bad)?;
    let part = |p: Option<&std::ffi::OsStr>| p.map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let (stem, ext) = (part(file.file_stem()), part(file.extension()));
    let to = (1..).map(|i| dir.join(if i == 1 { format!("{stem}.{ext}") } else { format!("{stem} {i}.{ext}") })).find(|p| !p.exists()).unwrap_or(dir);
    fs::rename(file, to).map_err(bad)
}
