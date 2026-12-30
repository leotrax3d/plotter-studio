//! Zustand der App und Ablauf eines Bildes.

use crate::calibrate::Calibration;
use crate::canvas::View;
use crate::jobs::{Done, GcodeFile, Jobs};
use crate::player::Player;
use crate::session::{Next, Session};
use crate::{canvas, panels, player, text};
use eframe::egui::{
    self, ColorImage, Key, KeyboardShortcut, Modifiers, TextureHandle, TextureOptions,
};
use plotter_core::doc::{Generated, ImageSource, Layer, Project};
use plotter_core::font::Text;
use plotter_core::gcode::{self, Export};
use plotter_core::geom::{Point, Polyline, Rect, bounds, pt};
use plotter_core::method::Control;
use plotter_core::profile::Profile;
use plotter_core::raster::Picture;
use plotter_core::store;
use plotter_core::svg::SvgImport;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stage {
    #[default]
    Image,
    Lines,
    Pens,
    Preview,
    Export,
    Calibrate,
}

impl Stage {
    /// Lassen sich Ebenen auf der Zeichenfläche anfassen?
    pub(crate) fn edits(self) -> bool {
        matches!(self, Self::Image | Self::Lines | Self::Pens)
    }
}

/// Ein Feld der geteilten Ansicht
#[derive(Default)]
pub(crate) struct Pane {
    pub stage: Stage,
    pub view: View,
}

/// Werkzeug auf der Zeichenfläche
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Select,
    Freehand,
    Line,
    Rectangle,
    Ellipse,
    Text,
}

#[derive(Debug, Clone)]
pub struct Notice {
    pub text: String,
    pub error: bool,
}

/// Fertig berechnetes Bild einer Ebene
struct Ready {
    source: ImageSource,
    texture: TextureHandle,
    threshold: Option<f32>,
    lines: Arc<Vec<Polyline>>,
}

struct Running {
    source: ImageSource,
    control: Control,
    since: Instant,
}

/// So lange darf eine überholte Berechnung noch fertig werden. Das hält die Anzeige beim
/// Ziehen eines Reglers in Bewegung.
const GRACE: Duration = Duration::from_millis(250);

pub struct Studio {
    pub project: Project,
    pub stage: Stage,
    pub selected: Option<u32>,
    pub(crate) view: View,
    /// Felder der geteilten Ansicht. Das aktive steht in `stage` und `view`.
    pub(crate) panes: Vec<Pane>,
    pub(crate) active: usize,
    /// Alle Felder zeigen denselben Ausschnitt
    pub(crate) linked: bool,
    pub tolerance: f64,
    pub show_travel: bool,
    /// Bild blass unter den Linien zeigen
    pub show_image: bool,
    generated: HashMap<u32, Ready>,
    generating: HashMap<u32, Running>,
    pub profile_open: bool,
    pub(crate) profile_tab: usize,
    pub notice: Option<Notice>,
    pub(crate) jobs: Jobs,
    /// Zählt jede Änderung am Projekt
    pub(crate) revision: u64,
    pub(crate) session: Session,
    pub selected_pen: Option<u32>,
    pub tool: Tool,
    /// Punkte der Form, die gerade gezogen wird
    pub(crate) draft: Vec<Point>,
    /// Textfeld beim nächsten Bild zum Tippen öffnen
    pub(crate) focus_text: bool,
    /// An Blattkanten einrasten
    pub snap: bool,
    /// Rasterweite in mm, 0 schaltet es aus
    pub grid: f64,
    /// Ebene, deren Name gerade geändert wird
    pub(crate) renaming: Option<u32>,
    export: Option<(u64, Box<Export>)>,
    /// Laufende Berechnung und der Stand, zu dem sie gehört
    exporting: Option<(u64, Control)>,
    pub(crate) player: Player,
    pub(crate) name: String,
    pub calibration: Calibration,
    /// Ordner für Einstellungen. Ohne ihn wird nichts gemerkt.
    config: Option<PathBuf>,
    saved_profile: Profile,
    pub(crate) profiles: Vec<(PathBuf, String)>,
}

impl Default for Studio {
    fn default() -> Self {
        Self {
            project: Project::default(),
            stage: Stage::Image,
            selected: None,
            view: View::default(),
            panes: vec![Pane::default()],
            active: 0,
            linked: true,
            tolerance: 0.05,
            show_travel: true,
            show_image: false,
            generated: HashMap::new(),
            generating: HashMap::new(),
            profile_open: false,
            profile_tab: 0,
            notice: None,
            jobs: Jobs::default(),
            revision: 1,
            session: Session::default(),
            selected_pen: None,
            tool: Tool::Select,
            draft: Vec::new(),
            focus_text: false,
            snap: true,
            grid: 0.0,
            renaming: None,
            export: None,
            exporting: None,
            player: Player::default(),
            name: text::UNTITLED.into(),
            calibration: Calibration::default(),
            config: None,
            saved_profile: Profile::default(),
            profiles: Vec::new(),
        }
    }
}

pub(crate) fn now() -> String {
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
    /// Startet mit dem zuletzt benutzten Druckerprofil.
    pub fn with_config(config: Option<PathBuf>) -> Self {
        let mut app = Self {
            config,
            ..Self::default()
        };
        if let Some(path) = app.current_profile_path()
            && path.exists()
        {
            match store::load_profile(&path) {
                Ok(p) => app.project.profile = p,
                Err(e) => app.error(text::load_error(text::LAST_PROFILE, &e)),
            }
        }
        app.saved_profile = app.project.profile.clone();
        app.reset_history();
        if let Some(dir) = &app.config {
            match store::Autosave::claim(dir) {
                Ok(a) => {
                    app.session.autosave = Some(a);
                    app.recover();
                }
                Err(e) => app.error(text::autosave_failed(&e.to_string())),
            }
        }
        app.refresh_profiles();
        app
    }

    fn current_profile_path(&self) -> Option<PathBuf> {
        Some(self.config.as_ref()?.join("aktuelles-profil.json"))
    }

    fn profile_dir(&self) -> Option<PathBuf> {
        Some(self.config.as_ref()?.join("profile"))
    }

    pub(crate) fn refresh_profiles(&mut self) {
        self.profiles = self
            .profile_dir()
            .map_or_else(Vec::new, |d| store::list_profiles(&d));
    }

    pub(crate) fn store_profile(&mut self) {
        let Some(dir) = self.profile_dir() else {
            return;
        };
        let p = &self.project.profile;
        let path = dir.join(format!("{}.json", store::file_stem(&p.name)));
        match store::save_profile(&path, p) {
            Ok(()) => self.info(text::saved(&path)),
            Err(e) => self.error(text::save_failed(&e.to_string())),
        }
        self.refresh_profiles();
    }

    pub(crate) fn load_profile(&mut self, path: &std::path::Path, name: &str) {
        match store::load_profile(path) {
            Ok(p) => self.use_profile(p),
            Err(e) => self.error(text::load_error(name, &e)),
        }
    }

    pub(crate) fn use_profile(&mut self, p: Profile) {
        self.info(text::profile_loaded(&p.name));
        self.project.profile = p;
        self.touch();
    }

    /// Merkt sich eingemessene Werte sofort, damit sie einen Neustart überstehen.
    fn remember_profile(&mut self, ctx: &egui::Context) {
        if self.project.profile == self.saved_profile || ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        self.saved_profile = self.project.profile.clone();
        if let Some(path) = self.current_profile_path()
            && let Err(e) = store::save_profile(&path, &self.saved_profile)
        {
            self.error(text::save_failed(&e.to_string()));
        }
    }

    pub fn set_stage(&mut self, stage: Stage) {
        // Beim Einmessen entsteht eine andere Datei als sonst.
        if (stage == Stage::Calibrate) != (self.stage == Stage::Calibrate) {
            self.touch();
        }
        self.stage = stage;
    }

    /// Tauscht ein Feld mit dem aktiven Zustand. Zweimal aufgerufen ist alles wie vorher.
    pub(crate) fn swap_pane(&mut self, i: usize) {
        if i != self.active
            && let Some(p) = self.panes.get_mut(i)
        {
            std::mem::swap(&mut self.stage, &mut p.stage);
            std::mem::swap(&mut self.view, &mut p.view);
        }
    }

    pub(crate) fn activate(&mut self, i: usize) {
        if i < self.panes.len() && i != self.active {
            let old = self.active;
            self.swap_pane(i);
            // Was eben noch aktiv war, liegt jetzt im Feld `i` und gehört an seinen Platz.
            self.panes.swap(i, old);
            self.active = i;
        }
    }

    /// Schritte aller sichtbaren Felder
    pub(crate) fn stages(&self) -> impl Iterator<Item = Stage> {
        let split = self.stage != Stage::Calibrate;
        let all = self.panes.iter().enumerate();
        all.filter_map(move |(i, p)| match i == self.active {
            true => Some(self.stage),
            false => split.then_some(p.stage),
        })
    }

    pub fn visible_stages(&self) -> Vec<Stage> {
        self.stages().collect()
    }

    pub fn set_pane_count(&mut self, n: usize) {
        while self.panes.len() > n.max(1) {
            let last = self.panes.len() - 1;
            if self.active == last {
                self.activate(last - 1);
                // Das zuletzt benutzte Feld bleibt, sein Nachbar geht.
                self.swap_pane(last);
            }
            self.panes.pop();
        }
        while self.panes.len() < n {
            let shown: Vec<Stage> = self.stages().collect();
            let next = [Stage::Image, Stage::Lines, Stage::Preview, Stage::Pens];
            let stage = next.into_iter().find(|s| !shown.contains(s));
            self.panes.push(Pane {
                stage: stage.unwrap_or_default(),
                view: View::default(),
            });
        }
        self.view.fit();
        self.panes.iter_mut().for_each(|p| p.view.fit());
    }

    pub(crate) fn close_pane(&mut self, i: usize) {
        if self.panes.len() < 2 || i >= self.panes.len() {
            return;
        }
        if i == self.active {
            self.activate(if i == 0 { 1 } else { i - 1 });
        }
        self.panes.remove(i);
        if self.active > i {
            self.active -= 1;
        }
        self.view.fit();
        self.panes.iter_mut().for_each(|p| p.view.fit());
    }

    /// Nach jeder Änderung am Projekt aufrufen.
    pub fn touch(&mut self) {
        self.revision += 1;
    }

    /// Das Ergebnis, sofern es zum aktuellen Stand gehört.
    pub fn current_export(&self) -> Option<&Export> {
        self.export
            .as_ref()
            .filter(|(r, _)| *r == self.revision && !self.lines_pending())
            .map(|(_, e)| e.as_ref())
    }

    /// Letztes Ergebnis, auch wenn es veraltet ist.
    pub(crate) fn last_export(&self) -> Option<&Export> {
        self.export.as_ref().map(|(_, e)| e.as_ref())
    }

    fn is_ready(&self, l: &Layer) -> bool {
        let done = self.generated.get(&l.id);
        l.image
            .as_ref()
            .is_none_or(|i| done.is_some_and(|r| !r.source.differs(i)))
    }

    fn lines_pending(&self) -> bool {
        self.project.layers.iter().any(|l| !self.is_ready(l))
    }

    pub(crate) fn texture(&self, layer: u32) -> Option<&TextureHandle> {
        self.generated.get(&layer).map(|r| &r.texture)
    }

    pub(crate) fn used_threshold(&self, layer: u32) -> Option<f32> {
        self.generated.get(&layer)?.threshold
    }

    /// Fortschritt der langsamsten laufenden Berechnung
    pub(crate) fn progress(&self) -> Option<f32> {
        let all = self.generating.values().map(|r| r.control.progress());
        all.reduce(f32::min)
            .or(self.exporting.as_ref().map(|(_, c)| c.progress()))
    }

    /// Startet fehlende Berechnungen und bricht überholte ab.
    fn update_lines(&mut self, ctx: &egui::Context) {
        let mut baked = false;
        if !ctx.input(|i| i.pointer.any_down()) {
            for l in &mut self.project.layers {
                baked |= l.bake_scale();
            }
        }
        if baked {
            self.touch();
        }
        let ids: Vec<u32> = self.project.layers.iter().map(|l| l.id).collect();
        self.generated.retain(|id, _| ids.contains(id));
        for (id, r) in &self.generating {
            if !ids.contains(id) {
                r.control.cancel();
            }
        }
        for l in &self.project.layers {
            let Some(image) = l.image.as_ref().filter(|_| !self.is_ready(l)) else {
                continue;
            };
            if let Some(r) = self.generating.get(&l.id) {
                if r.source.differs(image) {
                    match GRACE.checked_sub(r.since.elapsed()) {
                        Some(left) => ctx.request_repaint_after(left),
                        None => r.control.cancel(),
                    }
                }
                continue;
            }
            let control = Control::default();
            self.jobs
                .generate(ctx, l.id, image.clone(), control.clone());
            let running = Running {
                source: image.clone(),
                control,
                since: Instant::now(),
            };
            self.generating.insert(l.id, running);
        }
    }

    fn accept_lines(&mut self, ctx: &egui::Context, id: u32, source: ImageSource, g: Generated) {
        // Unter derselben Nummer kann inzwischen eine andere Ebene liegen.
        let same = |l: &&mut Layer| {
            let image = l.image.as_ref();
            l.id == id && image.is_some_and(|i| Arc::ptr_eq(&i.picture, &source.picture))
        };
        let Some(l) = self.project.layers.iter_mut().find(same) else {
            return;
        };
        let size = [g.gray.width, g.gray.height];
        let pixels = g.gray.data.iter().map(|v| (v * 255.0).round() as u8);
        let image = ColorImage::from_gray_iter(size, pixels);
        let texture = ctx.load_texture("bild", image, TextureOptions::LINEAR);
        let lines = Arc::new(g.lines);
        l.lines = lines.clone();
        let ready = Ready {
            source,
            texture,
            threshold: g.threshold,
            lines,
        };
        self.generated.insert(id, ready);
        self.touch();
    }

    /// Setzt nach dem Rückgängigmachen schon berechnete Linien wieder ein.
    pub(crate) fn reuse_lines(&mut self) {
        for l in &mut self.project.layers {
            if let Some(r) = self.generated.get(&l.id)
                && l.image.as_ref().is_some_and(|i| !r.source.differs(i))
            {
                l.lines = r.lines.clone();
            }
        }
    }

    pub(crate) fn duplicate(&mut self) {
        if let Some(id) = self.selected.and_then(|id| self.project.duplicate(id)) {
            self.selected = Some(id);
            self.touch();
        }
    }

    /// Stift für neue Formen: der im Schritt „Stifte“ gewählte, sonst der dunkelste.
    pub(crate) fn drawing_pen(&self) -> u32 {
        let known = |id: &u32| self.project.pens.iter().any(|p| p.id == *id);
        let chosen = self.selected_pen.filter(known);
        chosen.unwrap_or_else(|| self.project.nearest_pen([0; 3]))
    }

    pub(crate) fn add_shape(&mut self, name: &str, lines: Vec<Polyline>, sketch: bool) {
        if sketch && let Some(l) = self.selected_layer().filter(|l| l.sketch && !l.locked) {
            l.append(lines);
        } else {
            let id = self.project.next_layer_id();
            let mut layer = Layer::from_lines(id, name.into(), self.drawing_pen(), lines);
            layer.sketch = sketch;
            self.project.layers.push(layer);
            self.selected = Some(id);
        }
        self.touch();
    }

    pub(crate) fn add_text(&mut self, at: Point) {
        let id = self.project.next_layer_id();
        let text = Text {
            text: text::NEW_TEXT.into(),
            ..Text::default()
        };
        let layer = Layer::from_text(id, self.drawing_pen(), text, at);
        self.project.layers.push(layer);
        self.selected = Some(id);
        self.tool = Tool::Select;
        self.set_stage(Stage::Image);
        self.focus_text = true;
        self.touch();
    }

    fn add_picture(&mut self, name: &str, picture: Picture) {
        self.info(text::image_imported(name, picture.width, picture.height));
        let stem = name.rsplit_once('.').map_or(name, |(s, _)| s).to_string();
        let id = self.project.next_layer_id();
        let pen = self.project.nearest_pen([0; 3]);
        let layer = Layer::from_image(id, stem.clone(), pen, picture, self.usable());
        self.project.layers.push(layer);
        self.selected = Some(id);
        self.name = stem;
        self.set_stage(Stage::Image);
        self.touch();
    }

    pub fn busy(&self) -> bool {
        self.jobs.running > 0 || self.current_export().is_none()
    }

    pub(crate) fn info(&mut self, text: String) {
        self.notice = Some(Notice { text, error: false });
    }

    pub(crate) fn error(&mut self, text: String) {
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
            let mut layer =
                Layer::from_lines(id, label, self.project.nearest_pen(g.color), g.lines);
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
        self.set_stage(Stage::Lines);
        self.touch();
    }

    pub(crate) fn save_gcode(&mut self, ctx: &egui::Context) {
        let Some(e) = self.current_export() else {
            return;
        };
        if e.report.blocked() {
            let n = e.report.errors().count();
            self.error(text::blocked(n));
            if self.stage != Stage::Calibrate {
                self.stage = Stage::Export;
            }
            return;
        }
        let content = GcodeFile {
            text: e.gcode.clone(),
            seconds: e.trace.total_time(),
            binary: self.project.profile.binary,
        };
        let name = if self.stage == Stage::Calibrate {
            text::calibration_file(self.calibration.step).to_string()
        } else {
            self.name.clone()
        };
        self.jobs.save(ctx, name, content);
    }

    fn poll_jobs(&mut self, ctx: &egui::Context) {
        while let Some(done) = self.jobs.poll() {
            match done {
                Done::Import { name, result } => match result {
                    Ok(i) => self.add_import(&name, i),
                    Err(e) => self.error(text::svg_error(&name, &e)),
                },
                Done::Image { name, result } => match result {
                    Ok(p) => self.add_picture(&name, p),
                    Err(e) => self.error(text::image_error(&name, &e)),
                },
                Done::Lines {
                    layer,
                    source,
                    result,
                } => {
                    self.generating.remove(&layer);
                    if let Ok(g) = result {
                        self.accept_lines(ctx, layer, *source, g);
                    }
                }
                Done::ReadFailed { name, error } => self.error(text::read_failed(&name, &error)),
                Done::Export { revision, export } => {
                    self.exporting = None;
                    if let Some(e) = export {
                        self.export = Some((revision, e));
                        self.player.stop();
                    }
                }
                Done::Profile { name, result } => match result {
                    Ok(p) => self.use_profile(*p),
                    Err(e) => self.error(text::load_error(&name, &e)),
                },
                Done::Saved(Ok(path)) => self.info(text::saved(&path)),
                Done::Saved(Err(e)) => self.error(text::save_failed(&e)),
                Done::Project { path, result } => match result {
                    Ok(p) => self.request(ctx, Next::Open(path, p)),
                    Err(e) => self.error(text::project_error(&path, &e)),
                },
                Done::ProjectSaved {
                    path,
                    project,
                    result,
                } => self.project_saved(ctx, path, *project, result),
                Done::ProjectNotSaved => self.project_not_saved(),
                Done::Autosaved(result) => self.autosaved(result),
                Done::Cancelled => {}
            }
        }
    }

    /// Immer nur ein Lauf gleichzeitig. Ein überholter wird abgebrochen, dann folgt der nächste.
    fn update_export(&mut self, ctx: &egui::Context) {
        if let Some((revision, control)) = &self.exporting {
            if *revision != self.revision {
                control.cancel();
            }
            return;
        }
        if self.lines_pending()
            || self.current_export().is_some()
            || ctx.input(|i| i.pointer.any_down())
        {
            return;
        }
        let control = Control::default();
        self.exporting = Some((self.revision, control.clone()));
        let project = self.project.clone();
        let calibration = (self.stage == Stage::Calibrate).then_some(self.calibration);
        let date = now();
        self.jobs.export(ctx, self.revision, move || {
            let p = &project.profile;
            match calibration {
                // Testdateien bleiben, wie sie sind, und müssen nicht aufs Blatt passen.
                Some(c) => Ok(gcode::export(p, &c.jobs(&project), None, &date)),
                None => gcode::export_optimized(
                    p,
                    project.jobs(),
                    &project.optimize,
                    Some(project.paper.rect()),
                    &date,
                    &control,
                ),
            }
        });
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
        if self.profile_open
            || self.session.asking.is_some()
            || ctx.memory(|m| m.focused().is_some())
        {
            return;
        }
        let image = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::PasteImage(img) => Some(img.clone()),
                _ => None,
            })
        });
        if let Some(image) = image {
            self.jobs.import_pixels(ctx, text::CLIPBOARD.into(), image);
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
                self.jobs.import_data(ctx, text::CLIPBOARD.into(), s, tol);
            }
        }
        let hit = |m, k| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
        // Mit Umschalt zuerst, sonst greift das kürzere Kürzel.
        let shift = Modifiers::COMMAND | Modifiers::SHIFT;
        if hit(shift, Key::S) {
            self.save_project(ctx, true);
        }
        if hit(Modifiers::COMMAND, Key::S) {
            self.save_project(ctx, false);
        }
        if hit(shift, Key::Z) || hit(Modifiers::COMMAND, Key::Y) {
            self.redo();
        }
        if hit(Modifiers::COMMAND, Key::Z) {
            self.undo();
        }
        if hit(Modifiers::COMMAND, Key::N) {
            self.request(ctx, Next::New);
        }
        if hit(Modifiers::COMMAND, Key::O) {
            self.jobs.open_project(ctx);
        }
        if hit(Modifiers::COMMAND, Key::I) {
            self.jobs.open_dialog(ctx, tol);
        }
        if hit(Modifiers::COMMAND, Key::D) {
            self.duplicate();
        }
        if hit(Modifiers::COMMAND, Key::E) {
            self.save_gcode(ctx);
        }
        if hit(Modifiers::NONE, Key::F) {
            self.view.fit();
        }
        if hit(Modifiers::NONE, Key::Escape) {
            if self.tool == Tool::Select {
                self.selected = None;
            }
            self.tool = Tool::Select;
            self.draft.clear();
        }
        if self.stage.edits() {
            for (tool, _, key) in text::TOOLS {
                if hit(Modifiers::NONE, key) {
                    self.tool = tool;
                }
            }
        }
        if (hit(Modifiers::NONE, Key::Delete) || hit(Modifiers::NONE, Key::Backspace))
            && self.stage.edits()
            && self.selected_layer().is_some_and(|l| !l.locked)
            && let Some(id) = self.selected
        {
            self.delete_layer(id);
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.poll_jobs(&ctx);
        self.input(&ctx);
        panels::top(self, ui);
        panels::bottom(self, ui);
        player::show(self, ui);
        panels::left(self, ui);
        panels::right(self, ui);
        panels::tools(self, ui);
        canvas::show(self, ui);
        panels::profile_window(self, &ctx);
        self.update_lines(&ctx);
        if !ctx.input(|i| i.pointer.any_down()) && self.project.sort_pens() {
            self.touch();
        }
        self.update_session(&ctx);
        self.remember_profile(&ctx);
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
