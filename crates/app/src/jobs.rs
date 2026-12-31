//! Hintergrundarbeit. Ergebnisse kommen über einen Kanal zurück.

use eframe::egui::{self, ColorImage};
use plotter_core::doc::{Generated, ImageSource, Project};
use plotter_core::gcode::thumb::Thumb;
use plotter_core::gcode::{Export, bgcode};
use plotter_core::method::{Cancelled, Control};
use plotter_core::portrait::{self, NetError};
use plotter_core::profile::Profile;
use plotter_core::raster::{Face, ImageError, Mask, Picture};
use plotter_core::store::{self, AutosaveWriter, LoadError};
use plotter_core::svg::{self, SvgError, SvgImport};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// Wozu ein Bild untersucht wird
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    HideBackground,
    /// Hintergrund für das zweite Verfahren
    SecondArea,
    Faces,
}

pub enum Found {
    Subject(Option<Mask>),
    Faces(Vec<Face>),
}

pub enum Done {
    /// Ergebnis der Bilderkennung, `picture` zeigt, zu welchem Bild es gehört
    Portrait {
        layer: u32,
        picture: Arc<Picture>,
        wish: Wish,
        result: Result<Found, NetError>,
    },
    Import {
        name: String,
        result: Result<SvgImport, SvgError>,
    },
    Image {
        name: String,
        result: Result<Picture, ImageError>,
    },
    /// Linien zu einem Bild. `source` zeigt, zu welchem Stand sie gehören.
    Lines {
        layer: u32,
        source: Box<ImageSource>,
        result: Result<Generated, Cancelled>,
    },
    ReadFailed {
        name: String,
        error: String,
    },
    Export {
        revision: u64,
        /// `None` nach Abbruch
        export: Option<Box<Export>>,
    },
    Saved(Result<PathBuf, String>),
    Profile {
        name: String,
        result: Result<Box<Profile>, LoadError>,
    },
    Project {
        path: PathBuf,
        result: Result<Box<Project>, LoadError>,
    },
    ProjectSaved {
        path: PathBuf,
        project: Box<Project>,
        result: Result<(), String>,
    },
    /// Speichern-Dialog für das Projekt abgebrochen
    ProjectNotSaved,
    Autosaved(Result<(), String>),
    /// Dialog abgebrochen
    Cancelled,
}

pub const PROJECT_EXT: &str = "plotter";

fn load_project(path: PathBuf) -> Done {
    Done::Project {
        result: store::load_project(&path).map(Box::new),
        path,
    }
}

pub struct Jobs {
    tx: Sender<Done>,
    rx: Receiver<Done>,
    pub running: usize,
}

impl Default for Jobs {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self { tx, rx, running: 0 }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// SVG oder Rasterbild, unabhängig von der Dateiendung.
fn import(name: String, data: &[u8], tolerance: f64) -> Done {
    let head = &data[..data.len().min(4096)];
    let is_svg = head.starts_with(&[0x1f, 0x8b]) || head.windows(4).any(|w| w == b"<svg");
    if is_svg || name.to_lowercase().ends_with(".svg") {
        Done::Import {
            result: svg::import(data, tolerance),
            name,
        }
    } else {
        Done::Image {
            result: Picture::decode(data),
            name,
        }
    }
}

fn read_file(path: &Path, tolerance: f64) -> Done {
    if path.extension().is_some_and(|e| e == PROJECT_EXT) {
        return load_project(path.to_path_buf());
    }
    let name = file_name(path);
    match std::fs::read(path) {
        Ok(data) => import(name, &data, tolerance),
        Err(e) => Done::ReadFailed {
            name,
            error: e.to_string(),
        },
    }
}

impl Jobs {
    fn spawn(&mut self, ctx: &egui::Context, work: impl FnOnce() -> Done + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        self.running += 1;
        std::thread::spawn(move || {
            // Ein Absturz im Hintergrund darf die Oberfläche nicht hängen lassen.
            let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
                .unwrap_or(Done::Cancelled);
            // Schlägt nur fehl, wenn die App schon beendet ist.
            let _ = tx.send(done);
            ctx.request_repaint();
        });
    }

    pub fn poll(&mut self) -> Option<Done> {
        let done = self.rx.try_recv().ok()?;
        self.running = self.running.saturating_sub(1);
        Some(done)
    }

    pub fn open_dialog(&mut self, ctx: &egui::Context, tolerance: f64) {
        self.spawn(ctx, move || {
            rfd::FileDialog::new()
                .add_filter(
                    "Images and SVG",
                    &["svg", "svgz", "png", "jpg", "jpeg", "webp", "bmp"],
                )
                .pick_file()
                .map_or(Done::Cancelled, |p| read_file(&p, tolerance))
        });
    }

    pub fn import_path(&mut self, ctx: &egui::Context, path: PathBuf, tolerance: f64) {
        self.spawn(ctx, move || read_file(&path, tolerance));
    }

    pub fn import_data(&mut self, ctx: &egui::Context, name: String, data: String, tol: f64) {
        self.spawn(ctx, move || import(name, data.as_bytes(), tol));
    }

    pub fn import_pixels(&mut self, ctx: &egui::Context, name: String, image: Arc<ColorImage>) {
        self.spawn(ctx, move || {
            let rgba = image
                .pixels()
                .iter()
                .flat_map(|p| p.to_srgba_unmultiplied());
            let [w, h] = image.resolution().map(|s| s as u32);
            Done::Image {
                result: Picture::from_rgba(w, h, rgba.collect()),
                name,
            }
        });
    }

    pub fn generate(&mut self, ctx: &egui::Context, layer: u32, source: ImageSource, ctl: Control) {
        self.spawn(ctx, move || Done::Lines {
            layer,
            result: source.generate(&ctl),
            source: Box::new(source),
        });
    }

    pub fn portrait(&mut self, ctx: &egui::Context, layer: u32, picture: Arc<Picture>, wish: Wish) {
        self.spawn(ctx, move || Done::Portrait {
            layer,
            result: match wish {
                Wish::Faces => portrait::faces(&picture).map(Found::Faces),
                _ => portrait::subject(&picture).map(Found::Subject),
            },
            picture,
            wish,
        });
    }

    pub fn export(
        &mut self,
        ctx: &egui::Context,
        revision: u64,
        make: impl FnOnce() -> Result<Export, Cancelled> + Send + 'static,
    ) {
        self.spawn(ctx, move || Done::Export {
            revision,
            export: make().ok().map(Box::new),
        });
    }

    pub fn open_project(&mut self, ctx: &egui::Context) {
        self.spawn(ctx, || {
            let dialog = rfd::FileDialog::new().add_filter("Plotter project", &[PROJECT_EXT]);
            dialog.pick_file().map_or(Done::Cancelled, load_project)
        });
    }

    /// Ohne Pfad fragt ein Dialog danach.
    pub fn save_project(
        &mut self,
        ctx: &egui::Context,
        path: Option<PathBuf>,
        name: String,
        project: Project,
    ) {
        self.spawn(ctx, move || {
            let ask = || {
                rfd::FileDialog::new()
                    .add_filter("Plotter project", &[PROJECT_EXT])
                    .set_file_name(name)
                    .save_file()
            };
            let Some(mut path) = path.or_else(ask) else {
                return Done::ProjectNotSaved;
            };
            if path.extension().is_none() {
                path.set_extension(PROJECT_EXT);
            }
            Done::ProjectSaved {
                result: store::save_project(&path, &project).map_err(|e| e.to_string()),
                project: Box::new(project),
                path,
            }
        });
    }

    pub fn autosave(&mut self, ctx: &egui::Context, to: AutosaveWriter, project: Project) {
        self.spawn(ctx, move || {
            Done::Autosaved(to.write(&project).map_err(|e| e.to_string()))
        });
    }

    pub fn import_profile(&mut self, ctx: &egui::Context) {
        self.spawn(ctx, || {
            let dialog = rfd::FileDialog::new().add_filter("Printer profile", &["json"]);
            dialog
                .pick_file()
                .map_or(Done::Cancelled, |p| Done::Profile {
                    name: file_name(&p),
                    result: store::load_profile(&p).map(Box::new),
                })
        });
    }

    pub fn export_profile(&mut self, ctx: &egui::Context, profile: Profile) {
        self.spawn(ctx, move || {
            let name = format!("{}.json", store::file_stem(&profile.name));
            let dialog = rfd::FileDialog::new()
                .add_filter("Printer profile", &["json"])
                .set_file_name(name);
            let Some(mut path) = dialog.save_file() else {
                return Done::Cancelled;
            };
            if path.extension().is_none() {
                path.set_extension("json");
            }
            let result = store::save_profile(&path, &profile);
            Done::Saved(result.map(|()| path).map_err(|e| e.to_string()))
        });
    }

    pub fn save(&mut self, ctx: &egui::Context, name: String, file: GcodeFile) {
        self.spawn(ctx, move || {
            let mut kinds = [("G-code", "gcode"), ("Binary G-code", "bgcode")];
            if file.binary {
                kinds.reverse();
            }
            let mut dialog = rfd::FileDialog::new();
            for (label, ext) in kinds {
                dialog = dialog.add_filter(label, &[ext]);
            }
            let name = format!("{name}.{}", kinds[0].1);
            let Some(mut path) = dialog.set_file_name(name).save_file() else {
                return Done::Cancelled;
            };
            if path.extension().is_none() {
                path.set_extension(kinds[0].1);
            }
            Done::Saved(file.write(&path).map(|()| path))
        });
    }
}

/// Fertiger, geprüfter G-Code auf dem Weg in eine Datei
pub struct GcodeFile {
    pub text: String,
    pub seconds: f64,
    /// Vorschlag für das Format. Es entscheidet die Endung der Datei.
    pub binary: bool,
    /// Vorschaubilder, nur in der gepackten Datei
    pub thumbs: Vec<Thumb>,
}

impl GcodeFile {
    pub fn write(&self, path: &Path) -> Result<(), String> {
        let ext = path.extension().unwrap_or_default().to_ascii_lowercase();
        let packed;
        let data = if ext == "bgcode" || ext == "bgc" {
            packed = bgcode::pack(&self.text, self.seconds, &crate::app::now(), &self.thumbs)
                .ok_or(crate::text::PACK_FAILED)?;
            &packed
        } else {
            self.text.as_bytes()
        };
        store::write_atomic(path, data).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endung_bestimmt_das_format() {
        let file = GcodeFile {
            text: "G90\nM84\n".repeat(50),
            seconds: 5.0,
            binary: false,
            thumbs: Vec::new(),
        };
        let dir = std::env::temp_dir().join(format!("plotter-format-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["a.gcode", "b.bgcode", "c.BGC"] {
            let path = dir.join(name);
            file.write(&path).unwrap();
            let data = std::fs::read(&path).unwrap();
            let text = match name {
                "a.gcode" => data,
                _ => bgcode::unpack(&data).unwrap(),
            };
            assert_eq!(text, file.text.as_bytes());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
