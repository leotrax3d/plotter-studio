//! Druckerprofile, Projekte und automatische Sicherung als Dateien.

use crate::doc::Project;
use crate::profile::Profile;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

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

/// Eigene Vorlagen oder Stifte. Fehlt die Datei, gibt es noch keine.
pub fn load_list<T: DeserializeOwned>(path: &Path) -> Result<Vec<T>, LoadError> {
    match std::fs::read(path) {
        Ok(data) => serde_json::from_slice(&data).map_err(|e| LoadError::Format(e.to_string())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(LoadError::Io(e)),
    }
}

pub fn save_list<T: Serialize>(path: &Path, list: &[T]) -> io::Result<()> {
    write_atomic(path, &serde_json::to_vec_pretty(list)?)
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
    let mut profile = file.profile;
    profile.upgrade();
    Ok(profile)
}

#[derive(Serialize, Deserialize)]
struct ProjectFile<P> {
    plotter_studio_project: u32,
    project: P,
}

pub fn save_project(path: &Path, project: &Project) -> io::Result<()> {
    let file = ProjectFile {
        plotter_studio_project: FORMAT,
        project,
    };
    write_atomic(path, &serde_json::to_vec(&file)?)
}

pub fn load_project(path: &Path) -> Result<Project, LoadError> {
    let data = std::fs::read(path).map_err(LoadError::Io)?;
    let format = |e: serde_json::Error| LoadError::Format(e.to_string());
    // Erst die Version, denn eine neuere Datei kann anders aufgebaut sein.
    let head: ProjectFile<serde::de::IgnoredAny> = serde_json::from_slice(&data).map_err(format)?;
    if head.plotter_studio_project > FORMAT {
        return Err(LoadError::TooNew);
    }
    let file: ProjectFile<Project> = serde_json::from_slice(&data).map_err(format)?;
    let mut project = file.project;
    project.repair();
    Ok(project)
}

/// Sicherung einer laufenden App. Eine Sperrdatei je Instanz zeigt, welche noch laufen.
pub struct Autosave {
    path: PathBuf,
    /// Zählt Verwerfungen, damit ein später Schreibvorgang nichts wiederbelebt
    epoch: Arc<Mutex<u64>>,
    _lock: File,
}

pub struct AutosaveWriter {
    path: PathBuf,
    epoch: Arc<Mutex<u64>>,
    started: u64,
}

impl Autosave {
    /// Belegt einen Platz. Bevorzugt einen, auf dem eine abgestürzte App etwas zurückließ.
    pub fn claim(dir: &Path) -> io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let mut free = None;
        for i in 0..16 {
            let lock = File::create(dir.join(format!("sicherung-{i}.lock")))?;
            if lock.try_lock().is_err() {
                continue;
            }
            let path = dir.join(format!("sicherung-{i}.json"));
            let found = path.exists();
            if found || free.is_none() {
                free = Some(Self {
                    path,
                    epoch: Arc::default(),
                    _lock: lock,
                });
            }
            if found {
                break;
            }
        }
        free.ok_or_else(|| io::Error::other("no free slot"))
    }

    /// Von einem Absturz übrig gebliebenes Projekt
    pub fn leftover(&self) -> Option<Result<Project, LoadError>> {
        self.path.exists().then(|| load_project(&self.path))
    }

    /// Hebt eine unlesbare Sicherung unter anderem Namen auf.
    pub fn set_aside(&self) -> io::Result<PathBuf> {
        let to = self.path.with_extension("defekt.json");
        std::fs::rename(&self.path, &to).map(|()| to)
    }

    pub fn writer(&self) -> AutosaveWriter {
        AutosaveWriter {
            path: self.path.clone(),
            epoch: self.epoch.clone(),
            started: *self.epoch.lock().unwrap_or_else(PoisonError::into_inner),
        }
    }

    pub fn discard(&self) {
        let mut epoch = self.epoch.lock().unwrap_or_else(PoisonError::into_inner);
        *epoch += 1;
        // Fehlt die Datei, ist das Ziel schon erreicht.
        let _ = std::fs::remove_file(&self.path);
    }
}

impl AutosaveWriter {
    pub fn write(&self, project: &Project) -> io::Result<()> {
        let epoch = self.epoch.lock().unwrap_or_else(PoisonError::into_inner);
        if *epoch == self.started {
            save_project(&self.path, project)?;
        }
        Ok(())
    }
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
    format!("profil-{}", if s.is_empty() { "unnamed" } else { s })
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

    #[test]
    fn projekt_und_sicherung() {
        use crate::doc::Layer;
        use crate::geom::pt;
        let dir = std::env::temp_dir().join(format!("plotter-studio-p-{}", std::process::id()));
        let mut p = Project::default();
        let lines = vec![vec![pt(0.0, 0.0), pt(10.0, 5.0)]];
        p.layers.push(Layer::from_lines(1, "a".into(), 1, lines));
        let path = dir.join("a.plotter");
        save_project(&path, &p).unwrap();
        assert_eq!(load_project(&path).unwrap(), p);
        std::fs::write(&path, r#"{"plotter_studio_project":9,"project":[]}"#).unwrap();
        assert!(matches!(load_project(&path), Err(LoadError::TooNew)));

        let one = Autosave::claim(&dir).unwrap();
        let two = Autosave::claim(&dir).unwrap();
        assert!(one.leftover().is_none() && one.path != two.path);
        two.writer().write(&p).unwrap();
        // Absturz der zweiten App, während die erste weiterläuft
        drop(two);
        let three = Autosave::claim(&dir).unwrap();
        assert_eq!(three.leftover().unwrap().unwrap(), p);
        let late = three.writer();
        three.discard();
        late.write(&p).unwrap();
        assert!(three.leftover().is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
