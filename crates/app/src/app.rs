//! Zustand der App und Ablauf eines Bildes.

use crate::canvas::View;
use crate::jobs::{Done, Jobs};
use crate::{canvas, panels, text};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use plotter_core::doc::{Layer, Project};
use plotter_core::gcode::Export;
use plotter_core::geom::{Rect, bounds, pt};
use plotter_core::svg::SvgImport;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stage {
    #[default]
    Image,
    Preview,
    Export,
}

#[derive(Debug, Clone)]
pub struct Notice {
    pub text: String,
    pub error: bool,
}

pub struct Studio {
    pub project: Project,
    pub stage: Stage,
    pub selected: Option<u32>,
    pub(crate) view: View,
    pub tolerance: f64,
    pub show_travel: bool,
    pub profile_open: bool,
    pub(crate) profile_tab: usize,
    pub notice: Option<Notice>,
    pub(crate) jobs: Jobs,
    /// Zählt jede Änderung am Projekt
    revision: u64,
    export: Option<(u64, Box<Export>)>,
    export_running: bool,
    name: String,
}

impl Default for Studio {
    fn default() -> Self {
        Self {
            project: Project::default(),
            stage: Stage::Image,
            selected: None,
            view: View::default(),
            tolerance: 0.05,
            show_travel: true,
            profile_open: false,
            profile_tab: 0,
            notice: None,
            jobs: Jobs::default(),
            revision: 1,
            export: None,
            export_running: false,
            name: "Zeichnung".into(),
        }
    }
}

fn now() -> String {
    let t = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    let format = time::macros::format_description!("[year]-[month]-[day] [hour]:[minute]");
    t.format(&format).unwrap_or_default()
}

/// Pfad aus der Zwischenablage, wie ihn Dateimanager beim Kopieren ablegen.
fn pasted_path(text: &str) -> Option<PathBuf> {
    let first = text.lines().next()?.trim();
    let path = match first.strip_prefix("file://") {
        Some(url) => PathBuf::from(percent_decode(url)),
        None => PathBuf::from(first),
    };
    (path.is_absolute() && path.is_file()).then_some(path)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| b.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Studio {
    /// Nach jeder Änderung am Projekt aufrufen.
    pub fn touch(&mut self) {
        self.revision += 1;
    }

    /// Das Ergebnis, sofern es zum aktuellen Stand gehört.
    pub fn current_export(&self) -> Option<&Export> {
        self.export
            .as_ref()
            .filter(|(r, _)| *r == self.revision)
            .map(|(_, e)| e.as_ref())
    }

    /// Letztes Ergebnis, auch wenn es veraltet ist.
    pub(crate) fn last_export(&self) -> Option<&Export> {
        self.export.as_ref().map(|(_, e)| e.as_ref())
    }

    pub fn busy(&self) -> bool {
        self.jobs.running > 0 || self.current_export().is_none()
    }

    pub(crate) fn info(&mut self, text: String) {
        self.notice = Some(Notice { text, error: false });
    }

    fn error(&mut self, text: String) {
        self.notice = Some(Notice { text, error: true });
    }

    pub(crate) fn selected_layer(&mut self) -> Option<&mut Layer> {
        let id = self.selected?;
        self.project.layers.iter_mut().find(|l| l.id == id)
    }

    pub(crate) fn delete_layer(&mut self, id: u32) {
        self.project.layers.retain(|l| l.id != id);
        if self.selected == Some(id) {
            self.selected = None;
        }
        self.touch();
    }

    /// Bereich, in den neue Objekte eingepasst werden.
    pub(crate) fn usable(&self) -> Rect {
        let (a, p) = (
            self.project.profile.drawing_area(),
            self.project.paper.rect(),
        );
        let r = Rect::new(
            a.min.x.max(p.min.x),
            a.min.y.max(p.min.y),
            a.max.x.min(p.max.x),
            a.max.y.min(p.max.y),
        );
        if r.width() > 1.0 && r.height() > 1.0 {
            r
        } else {
            a
        }
    }

    pub fn add_import(&mut self, name: &str, import: SvgImport) {
        let all = import.groups.iter().filter_map(|g| bounds(&g.lines));
        let Some(b) = all.reduce(|a, b| a.union(&b)) else {
            return;
        };
        let target = self.usable();
        // Zu Großes wird verkleinert und gemeldet, nie abgeschnitten.
        let k = (target.width() / b.width().max(1e-9))
            .min(target.height() / b.height().max(1e-9))
            .min(1.0);
        let stem = name.rsplit_once('.').map_or(name, |(s, _)| s).to_string();
        let pen = self.project.pens.first().map_or(1, |p| p.id);
        let several = import.groups.len() > 1;
        let mut count = 0;
        for g in import.groups {
            count += g.lines.len();
            let id = self.project.next_layer_id();
            let [r, gr, bl] = g.color;
            let label = if several {
                format!("{stem} #{r:02x}{gr:02x}{bl:02x}")
            } else {
                stem.clone()
            };
            let mut layer = Layer::from_lines(id, label, pen, g.lines);
            let c = layer.placement.center;
            layer.placement.center = target.center() + (c - b.center()) * k;
            layer.placement.scale = pt(k, k);
            self.project.layers.push(layer);
            self.selected = Some(id);
        }
        self.name = stem;
        let mut msg = text::imported(name, count);
        if k < 1.0 {
            msg += &format!(", {}", text::scaled(k * 100.0));
        }
        for n in import.notes {
            msg += &format!(", {}", text::svg_note(n));
        }
        self.info(msg);
        self.stage = Stage::Image;
        self.touch();
    }

    pub(crate) fn save_gcode(&mut self, ctx: &egui::Context) {
        let Some(e) = self.current_export() else {
            return;
        };
        if e.report.blocked() {
            let n = e.report.errors().count();
            self.error(text::blocked(n));
            self.stage = Stage::Export;
            return;
        }
        let content = e.gcode.clone();
        self.jobs.save(ctx, format!("{}.gcode", self.name), content);
    }

    fn poll_jobs(&mut self) {
        while let Some(done) = self.jobs.poll() {
            match done {
                Done::Import { name, result } => match result {
                    Ok(i) => self.add_import(&name, i),
                    Err(e) => self.error(text::svg_error(&name, &e)),
                },
                Done::ReadFailed { name, error } => self.error(text::read_failed(&name, &error)),
                Done::Export { revision, export } => {
                    self.export_running = false;
                    self.export = Some((revision, export));
                }
                Done::Saved(Ok(path)) => self.info(text::saved(&path)),
                Done::Saved(Err(e)) => self.error(text::save_failed(&e)),
                Done::Cancelled => {}
            }
        }
    }

    /// Immer nur ein Lauf gleichzeitig. Ist sein Ergebnis veraltet, folgt der nächste.
    fn update_export(&mut self, ctx: &egui::Context) {
        if self.export_running || self.current_export().is_some() {
            return;
        }
        self.export_running = true;
        let project = self.project.clone();
        self.jobs.export(
            ctx,
            self.revision,
            project.profile.clone(),
            move || project.jobs(),
            self.project.paper.rect(),
            now(),
        );
    }

    fn input(&mut self, ctx: &egui::Context) {
        let tol = self.tolerance;
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            let files = i.raw.dropped_files.iter();
            files.map(|f| f.path().to_path_buf()).collect()
        });
        for path in dropped {
            self.jobs.import_path(ctx, path, tol);
        }
        if self.profile_open || ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        let pasted = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Paste(s) => Some(s.clone()),
                _ => None,
            })
        });
        if let Some(s) = pasted {
            if let Some(path) = pasted_path(&s) {
                self.jobs.import_path(ctx, path, tol);
            } else if s.contains("<svg") {
                self.jobs
                    .import_data(ctx, "Zwischenablage.svg".into(), s, tol);
            }
        }
        let hit = |m, k| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
        if hit(Modifiers::COMMAND, Key::O) {
            self.jobs.open_dialog(ctx, tol);
        }
        if hit(Modifiers::COMMAND, Key::E) {
            self.save_gcode(ctx);
        }
        if hit(Modifiers::NONE, Key::F) {
            self.view.fit();
        }
        if hit(Modifiers::NONE, Key::Escape) {
            self.selected = None;
        }
        if (hit(Modifiers::NONE, Key::Delete) || hit(Modifiers::NONE, Key::Backspace))
            && self.stage == Stage::Image
            && let Some(id) = self.selected
        {
            self.delete_layer(id);
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.poll_jobs();
        self.input(&ctx);
        panels::top(self, ui);
        panels::bottom(self, ui);
        panels::left(self, ui);
        panels::right(self, ui);
        canvas::show(self, ui);
        panels::profile_window(self, &ctx);
        self.update_export(&ctx);
    }
}

impl eframe::App for Studio {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dateipfade_aus_der_zwischenablage() {
        assert_eq!(percent_decode("/a%20b/%C3%BC%"), "/a b/ü%");
        assert_eq!(pasted_path("<svg/>"), None);
        assert_eq!(pasted_path("file:///gibt/es/nicht.svg"), None);
    }
}
