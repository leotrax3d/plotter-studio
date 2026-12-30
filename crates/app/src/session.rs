//! Rückgängig, Speichern, Öffnen und automatische Sicherung.

use crate::app::{Stage, Studio};
use crate::{text, widgets};
use eframe::egui::{self, ViewportCommand};
use plotter_core::doc::Project;
use plotter_core::profile::Profile;
use plotter_core::store::Autosave;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const MAX_STEPS: usize = 200;
/// Tippen in einem Feld zählt nach dieser Pause als ein Schritt.
const TYPING: Duration = Duration::from_millis(800);

/// Was nach der Frage zu ungespeicherten Änderungen geschehen soll
pub(crate) enum Next {
    New,
    Open(PathBuf, Box<Project>),
    Quit,
}

pub(crate) struct Session {
    undo: Vec<Project>,
    redo: Vec<Project>,
    /// Stand nach dem letzten Schritt
    base: Project,
    /// Stand der Projektdatei
    saved: Project,
    pub path: Option<PathBuf>,
    pub asking: Option<Next>,
    after_save: Option<Next>,
    quitting: bool,
    title: String,
    seen: u64,
    changed: Instant,
    pub autosave: Option<Autosave>,
    autosaved: Option<u64>,
    autosaving: bool,
    pub autosave_delay: Duration,
    /// Druckerprofil aus der geöffneten Datei, falls es vom eigenen abweicht
    pub file_profile: Option<Profile>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            base: Project::default(),
            saved: Project::default(),
            path: None,
            asking: None,
            after_save: None,
            quitting: false,
            title: String::new(),
            seen: 0,
            changed: Instant::now(),
            autosave: None,
            autosaved: None,
            autosaving: false,
            autosave_delay: Duration::from_secs(5),
            file_profile: None,
        }
    }
}

impl Session {
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

impl Studio {
    pub(crate) fn reset_history(&mut self) {
        self.session.base = self.project.clone();
        self.session.saved = self.project.clone();
    }

    pub fn dirty(&self) -> bool {
        !self.project.same_drawing(&self.session.saved)
    }

    /// Hält fest, was sich seit dem letzten Schritt geändert hat.
    fn commit(&mut self) {
        let s = &mut self.session;
        if !self.project.same(&s.base) {
            s.undo.push(std::mem::take(&mut s.base));
            if s.undo.len() > MAX_STEPS {
                s.undo.remove(0);
            }
            s.redo.clear();
        }
        s.base = self.project.clone();
    }

    pub fn set_autosave_delay(&mut self, delay: Duration) {
        self.session.autosave_delay = delay;
    }

    pub fn undo(&mut self) {
        self.commit();
        if let Some(p) = self.session.undo.pop() {
            let now = std::mem::replace(&mut self.session.base, p);
            self.session.redo.push(now);
            self.restore_base();
        }
    }

    pub fn redo(&mut self) {
        self.commit();
        if let Some(p) = self.session.redo.pop() {
            let now = std::mem::replace(&mut self.session.base, p);
            self.session.undo.push(now);
            self.restore_base();
        }
    }

    fn restore_base(&mut self) {
        self.project = self.session.base.clone();
        self.reuse_lines();
        let known = |id| self.project.layers.iter().any(|l| l.id == id);
        self.selected = self.selected.filter(|&id| known(id));
        self.touch();
    }

    /// Neues Dokument ohne Verlauf. Das Druckerprofil bleibt, es gehört zum Gerät.
    fn replace(&mut self, mut project: Project, path: Option<PathBuf>) {
        let own = self.project.profile.clone();
        let theirs = std::mem::replace(&mut project.profile, own);
        self.session.file_profile = (path.is_some() && theirs != project.profile).then_some(theirs);
        self.project = project;
        self.session.undo.clear();
        self.session.redo.clear();
        self.session.base = self.project.clone();
        self.session.saved = self.project.clone();
        self.session.path = path;
        self.selected = self.project.layers.last().map(|l| l.id);
        self.set_stage(Stage::Image);
        self.touch();
    }

    /// Nach einem Absturz: übernimmt die Sicherung als ungespeichertes Projekt.
    pub(crate) fn recover(&mut self) {
        let Some(result) = self.session.autosave.as_ref().and_then(Autosave::leftover) else {
            return;
        };
        match result {
            Ok(p) => {
                self.replace(p, None);
                self.session.saved = Project::default();
                // Die gefundene Datei zählt als eigene Sicherung, sonst bliebe sie ewig liegen.
                self.session.autosaved = Some(0);
                self.info(text::RECOVERED.into());
            }
            Err(e) => {
                let aside = self.session.autosave.as_ref().map(Autosave::set_aside);
                let kept = aside.and_then(Result::ok);
                self.error(text::recovery_failed(&e, kept.as_deref()));
            }
        }
    }

    /// Führt etwas aus, das das Projekt verwirft. Fragt vorher, wenn etwas verloren ginge.
    pub(crate) fn request(&mut self, ctx: &egui::Context, next: Next) {
        if self.dirty() {
            self.session.asking = Some(next);
        } else {
            self.perform(ctx, next);
        }
    }

    fn perform(&mut self, ctx: &egui::Context, next: Next) {
        match next {
            Next::New => {
                self.replace(Project::default(), None);
                self.name = text::UNTITLED.into();
            }
            Next::Open(path, project) => {
                self.name = stem(&path);
                self.replace(*project, Some(path));
                match &self.session.file_profile {
                    Some(p) => self.info(text::other_profile(&self.name, &p.name)),
                    None => self.info(text::opened(&self.name)),
                }
            }
            Next::Quit => {
                self.session.quitting = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    pub(crate) fn save_project(&mut self, ctx: &egui::Context, ask: bool) {
        let path = self.session.path.clone().filter(|_| !ask);
        let name = format!("{}.{}", self.name, crate::jobs::PROJECT_EXT);
        self.jobs
            .save_project(ctx, path, name, self.project.clone());
    }

    pub(crate) fn project_saved(
        &mut self,
        ctx: &egui::Context,
        path: PathBuf,
        project: Project,
        result: Result<(), String>,
    ) {
        let next = self.session.after_save.take();
        match result {
            Ok(()) => {
                self.info(text::saved(&path));
                self.name = stem(&path);
                self.session.path = Some(path);
                self.session.saved = project;
                if let Some(next) = next {
                    // Fragt erneut, falls inzwischen weitergearbeitet wurde.
                    self.request(ctx, next);
                }
            }
            Err(e) => self.error(text::save_failed(&e)),
        }
    }

    pub(crate) fn project_not_saved(&mut self) {
        self.session.after_save = None;
    }

    pub(crate) fn autosaved(&mut self, result: Result<(), String>) {
        self.session.autosaving = false;
        if let Err(e) = result {
            self.error(text::autosave_failed(&e));
        }
    }

    /// Einmal je Bild, nach allen Änderungen.
    pub(crate) fn update_session(&mut self, ctx: &egui::Context) {
        if self.session.seen != self.revision {
            self.session.seen = self.revision;
            self.session.changed = Instant::now();
        }
        let (down, focus) = (
            ctx.input(|i| i.pointer.any_down()),
            ctx.memory(|m| m.focused().is_some()),
        );
        let quiet = self.session.changed.elapsed();
        if !down && !self.project.same(&self.session.base) {
            if focus && quiet < TYPING {
                ctx.request_repaint_after(TYPING - quiet);
            } else {
                self.commit();
            }
        } else if !down {
            // Frisch berechnete Linien gehören zum selben Schritt.
            self.session.base = self.project.clone();
        }
        self.update_autosave(ctx, quiet);
        self.update_window(ctx);
        self.ask(ctx);
    }

    fn update_autosave(&mut self, ctx: &egui::Context, quiet: Duration) {
        let dirty = self.dirty();
        let revision = self.revision;
        let s = &mut self.session;
        let Some(autosave) = &s.autosave else {
            return;
        };
        if !dirty {
            if s.autosaved.take().is_some() {
                autosave.discard();
            }
        } else if s.autosaved != Some(revision) && !s.autosaving {
            if let Some(left) = s.autosave_delay.checked_sub(quiet).filter(|d| !d.is_zero()) {
                ctx.request_repaint_after(left);
                return;
            }
            s.autosaved = Some(revision);
            s.autosaving = true;
            let writer = autosave.writer();
            self.jobs.autosave(ctx, writer, self.project.clone());
        }
    }

    fn update_window(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.dirty() && !self.session.quitting {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.session.asking = Some(Next::Quit);
            } else if let Some(a) = &self.session.autosave {
                a.discard();
            }
        }
        let title = text::title(&self.name, self.dirty());
        if title != self.session.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.session.title = title;
        }
    }

    fn ask(&mut self, ctx: &egui::Context) {
        if self.session.asking.is_none() {
            return;
        }
        let modal = egui::Modal::new(egui::Id::unique("unsaved")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(text::unsaved(&self.name));
            ui.add_space(10.0);
            let mut choice = None;
            ui.horizontal(|ui| {
                for (i, label) in text::UNSAVED_CHOICES.into_iter().enumerate() {
                    let w = (ui.available_width() - 6.0 * (2 - i) as f32) / (3 - i) as f32;
                    ui.scope(|ui| {
                        ui.set_max_width(w);
                        if widgets::wide_button(ui, label, i == 0, true).clicked() {
                            choice = Some(i);
                        }
                    });
                }
            });
            choice
        });
        let choice = if modal.should_close() {
            Some(2)
        } else {
            modal.inner
        };
        match choice {
            Some(0) => {
                self.session.after_save = self.session.asking.take();
                self.save_project(ctx, false);
            }
            Some(1) => {
                if let Some(next) = self.session.asking.take() {
                    self.perform(ctx, next);
                }
            }
            Some(_) => self.session.asking = None,
            None => {}
        }
    }
}

fn stem(path: &std::path::Path) -> String {
    path.file_stem().map_or_else(
        || text::UNTITLED.into(),
        |s| s.to_string_lossy().into_owned(),
    )
}
