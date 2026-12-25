//! Belegordner: Was du in den gewählten Ordner legst, landet im Belegeingang. Das klappt auch vom Telefon über einen Cloud-Ordner.
use crate::db::Res;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

pub const DONE: &str = "Übernommen";

/// Belege, die fertig geschrieben sind. Unterordner, versteckte und fremde Dateien bleiben unberührt.
pub fn waiting(dir: &Path) -> Res<Vec<PathBuf>> {
    let list = fs::read_dir(dir).map_err(|_| format!("Der Belegordner „{}“ ist gerade nicht erreichbar.", dir.display()))?;
    let mut v: Vec<PathBuf> = list
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            !n.starts_with('.') && [".pdf", ".xml", ".jpg", ".jpeg", ".png", ".heic", ".heif", ".tif", ".tiff"].iter().any(|x| n.ends_with(x))
        })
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
