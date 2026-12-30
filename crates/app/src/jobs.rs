//! Hintergrundarbeit. Ergebnisse kommen über einen Kanal zurück.

use eframe::egui;
use plotter_core::doc::PenJob;
use plotter_core::gcode::{self, Export};
use plotter_core::geom::Rect;
use plotter_core::profile::Profile;
use plotter_core::store::{self, LoadError};
use plotter_core::svg::{self, SvgError, SvgImport};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

pub enum Done {
    Import {
        name: String,
        result: Result<SvgImport, SvgError>,
    },
    ReadFailed {
        name: String,
        error: String,
    },
    Export {
        revision: u64,
        export: Box<Export>,
    },
    Saved(Result<PathBuf, String>),
    Profile {
        name: String,
        result: Result<Box<Profile>, LoadError>,
    },
    /// Dialog abgebrochen
    Cancelled,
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

fn read_svg(path: &Path, tolerance: f64) -> Done {
    let name = file_name(path);
    match std::fs::read(path) {
        Ok(data) => Done::Import {
            result: svg::import(&data, tolerance),
            name,
        },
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
                .add_filter("SVG", &["svg", "svgz"])
                .pick_file()
                .map_or(Done::Cancelled, |p| read_svg(&p, tolerance))
        });
    }

    pub fn import_path(&mut self, ctx: &egui::Context, path: PathBuf, tolerance: f64) {
        self.spawn(ctx, move || read_svg(&path, tolerance));
    }

    pub fn import_data(&mut self, ctx: &egui::Context, name: String, data: String, tol: f64) {
        self.spawn(ctx, move || Done::Import {
            name,
            result: svg::import(data.as_bytes(), tol),
        });
    }

    pub fn export(
        &mut self,
        ctx: &egui::Context,
        revision: u64,
        profile: Profile,
        jobs: impl FnOnce() -> Vec<PenJob> + Send + 'static,
        paper: Option<Rect>,
        date: String,
    ) {
        self.spawn(ctx, move || Done::Export {
            revision,
            export: Box::new(gcode::export(&profile, &jobs(), paper, &date)),
        });
    }

    pub fn import_profile(&mut self, ctx: &egui::Context) {
        self.spawn(ctx, || {
            let dialog = rfd::FileDialog::new().add_filter("Druckerprofil", &["json"]);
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
                .add_filter("Druckerprofil", &["json"])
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

    pub fn save(&mut self, ctx: &egui::Context, name: String, content: String) {
        self.spawn(ctx, move || {
            let Some(mut path) = rfd::FileDialog::new()
                .add_filter("G-Code", &["gcode"])
                .set_file_name(name)
                .save_file()
            else {
                return Done::Cancelled;
            };
            if path.extension().is_none() {
                path.set_extension("gcode");
            }
            let result = std::fs::write(&path, content);
            Done::Saved(result.map(|()| path).map_err(|e| e.to_string()))
        });
    }
}
