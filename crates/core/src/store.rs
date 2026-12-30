//! Druckerprofile als Dateien.

use crate::profile::Profile;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

const FORMAT: u32 = 1;

#[derive(Serialize, Deserialize)]
struct ProfileFile {
    plotter_studio_profile: u32,
    profile: Profile,
}

#[derive(Debug)]
pub enum LoadError {
    Io(io::Error),
    /// Keine Profildatei oder beschädigt
    Format(String),
    /// Von einer neueren App-Version
    TooNew,
}

/// Schreibt erst daneben und benennt dann um. So bleibt nie eine halbe Datei zurück.
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)
}

pub fn save_profile(path: &Path, profile: &Profile) -> io::Result<()> {
    let file = ProfileFile {
        plotter_studio_profile: FORMAT,
        profile: profile.clone(),
    };
    write_atomic(path, serde_json::to_string_pretty(&file)?.as_bytes())
}

pub fn load_profile(path: &Path) -> Result<Profile, LoadError> {
    let data = std::fs::read(path).map_err(LoadError::Io)?;
    let file: ProfileFile =
        serde_json::from_slice(&data).map_err(|e| LoadError::Format(e.to_string()))?;
    if file.plotter_studio_profile > FORMAT {
        return Err(LoadError::TooNew);
    }
    Ok(file.profile)
}

/// Ordner für Einstellungen des angemeldeten Nutzers.
pub fn config_dir() -> Option<PathBuf> {
    let var = |k| std::env::var_os(k).filter(|v| !v.is_empty());
    let base = if cfg!(windows) {
        PathBuf::from(var("APPDATA")?)
    } else {
        var("XDG_CONFIG_HOME").map_or_else(
            || Some(PathBuf::from(var("HOME")?).join(".config")),
            |d| Some(PathBuf::from(d)),
        )?
    };
    Some(base.join("plotter-studio"))
}

/// Gespeicherte Profile im Ordner, nach Namen sortiert.
pub fn list_profiles(dir: &Path) -> Vec<(PathBuf, String)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut all: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .filter_map(|p| load_profile(&p).ok().map(|f| (p, f.name)))
        .collect();
    all.sort_by_key(|p| p.1.to_lowercase());
    all
}

/// Dateiname zu einem Profilnamen, ohne Zeichen, die ein Dateisystem ablehnt.
pub fn file_stem(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let s = s.trim();
    // Das Präfix umgeht reservierte Namen unter Windows (CON, NUL …).
    format!("profil-{}", if s.is_empty() { "unbenannt" } else { s })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speichern_und_laden() {
        let dir = std::env::temp_dir().join(format!("plotter-studio-{}", std::process::id()));
        let p = Profile {
            name: "Werkstatt / links".into(),
            contact_z: 4.35,
            ..Profile::default()
        };
        let path = dir.join(file_stem(&p.name)).with_extension("json");
        save_profile(&path, &p).unwrap();
        assert_eq!(load_profile(&path).unwrap(), p);
        assert_eq!(list_profiles(&dir), [(path.clone(), p.name)]);
        std::fs::write(&path, "{}").unwrap();
        assert!(matches!(load_profile(&path), Err(LoadError::Format(_))));
        std::fs::write(&path, r#"{"plotter_studio_profile":99,"profile":{}}"#).unwrap();
        assert!(matches!(load_profile(&path), Err(LoadError::TooNew)));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
