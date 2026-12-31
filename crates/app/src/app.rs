//! Zustand der App und Ablauf eines Bildes.

use crate::calibrate::Calibration;
use crate::canvas::{View, ZOOM_STEP};
use crate::jobs::{Done, Found, GcodeFile, Jobs, Wish};
use crate::player::Player;
use crate::session::{Next, Session};
use crate::{canvas, panels, player, text};
use eframe::egui::{
    self, ColorImage, Key, KeyboardShortcut, Modifiers, TextureHandle, TextureOptions,
};
use plotter_core::doc::{Generated, ImageSource, Layer, PenKind, Project};
use plotter_core::font::Text;
use plotter_core::gcode::{self, Export};
use plotter_core::geom::{Point, Polyline, Rect, pt};
use plotter_core::method::{Control, Preset};
use plotter_core::portrait::NetError;
use plotter_core::profile::Profile;
use plotter_core::raster::{Brush, Picture};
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
    /// Blendet Bildteile aus oder verdichtet sie
    Brush,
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
    /// Hauptauswahl. Ihre Einstellungen zeigen die Leisten.
    pub selected: Option<u32>,
    /// Weitere gewählte Ebenen. Gilt nur, solange die Hauptauswahl dieselbe ist.
    also: (Option<u32>, Vec<u32>),
    /// Beim Ausrichten zählt der Umriss der Auswahl statt des Blatts.
    pub(crate) align_to_selection: bool,
    pub brush: Brush,
    /// Durchmesser in mm
    pub brush_size: f64,
    pub presets: Vec<Preset>,
    /// Eigene Stifte für alle Projekte
    pub library: Vec<PenKind>,
    /// Die Leiste zeigt das zweite Verfahren
    pub second_area: bool,
    /// Gewünschte und laufende Bilderkennung
    pub(crate) wish: Option<(u32, Wish)>,
    looking: Vec<(u32, Wish)>,
    /// Name der Vorlage, die gerade gespeichert wird
    pub(crate) preset_name: Option<String>,
    pub view: View,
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
    pub player: Player,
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
            also: (None, Vec::new()),
            align_to_selection: false,
            brush: Brush::default(),
            brush_size: 12.0,
            presets: Vec::new(),
            library: Vec::new(),
            second_area: false,
            wish: None,
            looking: Vec::new(),
            preset_name: None,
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
        if let Some(path) = app.preset_path() {
            match store::load_list(&path) {
                Ok(p) => app.presets = p,
                Err(e) => app.error(text::load_error(text::PRESETS, &e)),
            }
        }
        if let Some(path) = app.library_path() {
            match store::load_list(&path) {
                Ok(p) => app.library = p,
                Err(e) => app.error(text::load_error(text::LIBRARY_FILE, &e)),
            }
        }
        app
    }

    fn current_profile_path(&self) -> Option<PathBuf> {
        Some(self.config.as_ref()?.join("aktuelles-profil.json"))
    }

    fn preset_path(&self) -> Option<PathBuf> {
        Some(self.config.as_ref()?.join("verfahren.json"))
    }

    fn library_path(&self) -> Option<PathBuf> {
        Some(self.config.as_ref()?.join("stifte.json"))
    }

    pub(crate) fn store_library(&mut self) {
        if let Some(path) = self.library_path()
            && let Err(e) = store::save_list(&path, &self.library)
        {
            self.error(text::save_failed(&e.to_string()));
        }
    }

    pub(crate) fn store_presets(&mut self) {
        if let Some(path) = self.preset_path()
            && let Err(e) = store::save_list(&path, &self.presets)
        {
            self.error(text::save_failed(&e.to_string()));
        }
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
        if self.project.fit_pens() || baked {
            self.touch();
        }
        let ids: Vec<u32> = self.project.layers.iter().map(|l| l.id).collect();
        self.generated.retain(|id, _| ids.contains(id));
        for (id, r) in &self.generating {
            if !ids.contains(id) {
                r.control.cancel();
            }
        }
        self.look(ctx);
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

    /// Startet die Bilderkennung, wo sie gebraucht wird.
    fn look(&mut self, ctx: &egui::Context) {
        let missing = self.project.layers.iter().filter_map(|l| {
            let i = l.image.as_ref()?;
            (i.focus > 0.0 && i.faces.is_none()).then_some((l.id, Wish::Faces))
        });
        let all: Vec<_> = missing.chain(self.wish.take()).collect();
        for (id, wish) in all {
            let layer = self.project.layers.iter().find(|l| l.id == id);
            let Some(image) = layer.and_then(|l| l.image.as_ref()) else {
                continue;
            };
            if !self.looking.contains(&(id, wish)) {
                self.looking.push((id, wish));
                self.jobs.portrait(ctx, id, image.picture.clone(), wish);
            }
        }
    }

    fn accept_portrait(
        &mut self,
        id: u32,
        picture: &Arc<Picture>,
        wish: Wish,
        result: Result<Found, NetError>,
    ) {
        self.looking.retain(|l| *l != (id, wish));
        let layer = self.project.layers.iter_mut().find(|l| l.id == id);
        let image = layer.and_then(|l| l.image.as_mut());
        // Inzwischen kann die Ebene weg sein oder ein anderes Bild zeigen.
        let Some(image) = image.filter(|i| Arc::ptr_eq(&i.picture, picture)) else {
            return;
        };
        let mut missing = None;
        match result {
            Ok(Found::Faces(f)) => {
                missing = f.is_empty().then_some(text::NO_FACE);
                image.faces = Some(Arc::new(f));
            }
            Ok(Found::Subject(None)) => {
                missing = Some(match wish {
                    Wish::SecondArea => text::NO_SUBJECT_AREA,
                    _ => text::NO_SUBJECT,
                });
            }
            Ok(Found::Subject(Some(m))) => match (wish, &mut image.second) {
                (Wish::SecondArea, Some(s)) => s.mask = Arc::new(m.inverted()),
                (Wish::SecondArea, None) => {}
                _ => image.hide_background(&m),
            },
            Err(e) => {
                // Sonst begänne die Suche nach jedem Fehler von vorn.
                if wish == Wish::Faces {
                    image.faces = Some(Arc::default());
                }
                self.error(text::portrait_failed(&e.0));
                self.touch();
                return;
            }
        }
        if let Some(t) = missing {
            self.error(t.into());
        }
        self.touch();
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

    /// Alle gewählten Ebenen samt ihren Gruppen, von unten nach oben.
    pub fn selection(&self) -> Vec<u32> {
        let picked = |id: u32| {
            self.selected == Some(id) || (self.also.0 == self.selected && self.also.1.contains(&id))
        };
        let layers = &self.project.layers;
        let on = layers.iter().filter(|l| picked(l.id));
        let groups: Vec<u32> = on.filter_map(|l| l.group).collect();
        let all = layers
            .iter()
            .filter(|l| picked(l.id) || l.group.is_some_and(|g| groups.contains(&g)));
        all.map(|l| l.id).collect()
    }

    /// Gewählte Ebenen, die sich ändern lassen
    pub(crate) fn movable(&self) -> Vec<u32> {
        let ids = self.selection();
        let free = self.project.layers.iter().filter(|l| !l.locked);
        free.map(|l| l.id).filter(|id| ids.contains(id)).collect()
    }

    /// Ebene, deren Einstellungen eine Leiste zeigt: die Hauptauswahl, wenn sie passt, sonst
    /// die erste passende der Auswahl.
    pub(crate) fn lead(&self, fits: impl Fn(&Layer) -> bool) -> Option<u32> {
        let ids = self.selection();
        let main = self.selected.into_iter().chain(ids);
        let layers = &self.project.layers;
        main.into_iter()
            .find(|id| layers.iter().any(|l| l.id == *id && fits(l)))
    }

    pub(crate) fn layer_mut(&mut self, id: u32) -> Option<&mut Layer> {
        self.project.layers.iter_mut().find(|l| l.id == id)
    }

    /// Wendet eine Änderung an `lead` auch auf den Rest der Auswahl an.
    pub(crate) fn follow(&mut self, lead: u32, change: impl Fn(&mut Layer)) {
        let mut ids = self.movable();
        ids.retain(|id| *id != lead);
        self.layers_of(&ids).for_each(change);
    }

    pub fn select_all(&mut self, ids: Vec<u32>) {
        self.selected = ids.last().copied();
        self.also = (self.selected, ids);
    }

    /// Nimmt eine Ebene samt Gruppe in die Auswahl auf oder heraus.
    pub(crate) fn toggle_selected(&mut self, id: u32) {
        let mut ids = self.selection();
        let group = self.project.layers.iter().find(|l| l.id == id);
        let group = group.and_then(|l| l.group);
        let same = |i: &u32| {
            let l = self.project.layers.iter().find(|l| l.id == *i);
            *i == id || (group.is_some() && l.is_some_and(|l| l.group == group))
        };
        if ids.contains(&id) {
            ids.retain(|i| !same(i));
        } else {
            ids.push(id);
        }
        self.select_all(ids);
    }

    fn layers_of<'a>(&'a mut self, ids: &'a [u32]) -> impl Iterator<Item = &'a mut Layer> {
        let all = self.project.layers.iter_mut();
        all.filter(|l| ids.contains(&l.id))
    }

    /// Umriss mehrerer Ebenen
    pub(crate) fn bounds_of(&self, ids: &[u32]) -> Option<Rect> {
        let all = self.project.layers.iter().filter(|l| ids.contains(&l.id));
        let boxes = all.filter_map(Layer::placed_bounds);
        boxes.reduce(|a, b| a.union(&b))
    }

    pub(crate) fn move_by(&mut self, ids: &[u32], d: Point) {
        for l in self.layers_of(ids) {
            l.placement.center = l.placement.center + d;
        }
        self.touch();
    }

    /// Vergrößert um einen gemeinsamen Mittelpunkt.
    pub(crate) fn scale_by(&mut self, ids: &[u32], center: Point, k: f64) {
        if !(k.is_finite() && k > 0.0) {
            return;
        }
        for l in self.layers_of(ids) {
            l.placement.center = center + (l.placement.center - center) * k;
            l.placement.scale = l.placement.scale * k;
        }
        self.touch();
    }

    /// Am Blatt wandert die Auswahl als Ganzes, sonst jede Ebene für sich.
    pub(crate) fn align_selection(&mut self, vertical: bool, at: usize) {
        let ids = self.movable();
        let Some(b) = self.bounds_of(&ids) else {
            return;
        };
        if self.align_to_selection && ids.len() > 1 {
            self.layers_of(&ids).for_each(|l| l.align(&b, vertical, at));
            self.touch();
        } else {
            let to = self.project.paper.rect();
            let d = [to.min - b.min, to.center() - b.center(), to.max - b.max];
            let d = if vertical {
                pt(0.0, d[2 - at.min(2)].y)
            } else {
                pt(d[at.min(2)].x, 0.0)
            };
            self.move_by(&ids, d);
        }
    }

    pub(crate) fn select_everything(&mut self) {
        let free = self.project.layers.iter();
        let free = free.filter(|l| l.visible && !l.locked);
        self.select_all(free.map(|l| l.id).collect());
    }

    pub fn group(&mut self, on: bool) {
        let ids = self.selection();
        if ids.len() > 1 {
            self.project.set_group(&ids, on);
            self.select_all(ids);
            self.touch();
        }
    }

    pub(crate) fn duplicate(&mut self) {
        let new = self.project.duplicate(&self.selection());
        if !new.is_empty() {
            self.select_all(new);
            self.touch();
        }
    }

    pub(crate) fn delete_selection(&mut self) {
        let ids = self.movable();
        if !ids.is_empty() {
            self.project.layers.retain(|l| !ids.contains(&l.id));
            self.selected = self.selected.filter(|s| !ids.contains(s));
            self.touch();
        }
    }

    /// Wechselt das Werkzeug. Der Pinsel braucht ein Bild und nimmt notfalls das oberste.
    pub fn set_tool(&mut self, tool: Tool) {
        self.tool = tool;
        if tool == Tool::Brush && self.selected_layer().is_none_or(|l| l.image.is_none()) {
            let mut top = self.project.layers.iter().rev();
            let image = top.find(|l| l.image.is_some() && l.visible && !l.locked);
            if let Some(id) = image.map(|l| l.id) {
                self.selected = Some(id);
            }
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

    /// Bereich, in den neue Objekte eingepasst werden.
    pub(crate) fn usable(&self) -> Rect {
        self.project.usable()
    }

    pub fn add_import(&mut self, name: &str, import: SvgImport) {
        let all = import.groups.iter().filter_map(|g| {
            let own = g.areas.iter().filter(|a| a.own);
            let area = own.flat_map(|a| a.rings.iter()).flatten();
            Rect::around(g.lines.iter().flatten().chain(area).copied())
        });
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
        let mut new = Vec::new();
        for g in import.groups {
            let id = self.project.next_layer_id();
            let [r, gr, bl] = g.color;
            let label = if several {
                format!("#{r:02x}{gr:02x}{bl:02x} {stem}")
            } else {
                stem.clone()
            };
            let pen = self.project.nearest_pen(g.color);
            let pen = self.project.pens.iter().find(|p| p.id == pen);
            let pen = pen.cloned().unwrap_or_default();
            let mut layer = Layer::from_vector(id, label, &pen, g, several.then_some(b));
            let c = layer.placement.center;
            layer.placement.center = target.center() + (c - b.center()) * k;
            layer.placement.scale = pt(k, k);
            layer.fit_pen(pen.width);
            count += layer.lines.len();
            self.project.layers.push(layer);
            new.push(id);
        }
        // Alle Farben einer Datei gehören zusammen und bleiben beim Verschieben deckungsgleich.
        self.select_all(new);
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
        let name = if self.stage == Stage::Calibrate {
            text::calibration_file(self.calibration.step).to_string()
        } else {
            self.name.clone()
        };
        let file = self.gcode_file(e);
        self.jobs.save(ctx, name, file);
    }

    fn gcode_file(&self, e: &Export) -> GcodeFile {
        let p = &self.project;
        let sheet = if self.stage == Stage::Calibrate {
            p.profile.bed()
        } else {
            p.paper.rect()
        };
        GcodeFile {
            text: e.gcode.clone(),
            seconds: e.trace.total_time(),
            binary: p.profile.binary,
            thumbs: gcode::thumb::render(&e.trace.strokes, &e.pens, sheet),
        }
    }

    /// Was ab der gewählten Stelle der Zeitleiste noch fehlt, als fertige Datei
    pub fn rest(&self) -> Option<Export> {
        let (e, time) = self.current_export().zip(self.player.time)?;
        let p = &self.project;
        gcode::export_rest(&p.profile, e, time, &p.plan(), &now())
    }

    pub(crate) fn save_rest(&mut self, ctx: &egui::Context) {
        let Some(e) = self.rest() else {
            self.error(text::NOTHING_LEFT.into());
            return;
        };
        if e.report.blocked() {
            self.error(text::blocked(e.report.errors().count()));
            return;
        }
        let file = self.gcode_file(&e);
        self.jobs
            .save(ctx, format!("{}-{}", self.name, text::REST), file);
    }

    /// Springt in der Zeitleiste zu dem Strich an dieser Stelle.
    pub(crate) fn seek(&mut self, at: Point, reach: f64) {
        let time = self.last_export().and_then(|e| e.trace.time_at(at, reach));
        if time.is_some() {
            (self.player.time, self.player.playing) = (time, false);
        }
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
                Done::Portrait {
                    layer,
                    picture,
                    wish,
                    result,
                } => self.accept_portrait(layer, &picture, wish, result),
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
                None => {
                    gcode::export_optimized(p, project.jobs(), &project.plan(), &date, &control)
                }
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
        if hit(Modifiers::COMMAND, Key::A) {
            self.select_everything();
        }
        if hit(shift, Key::G) {
            self.group(false);
        }
        if hit(Modifiers::COMMAND, Key::G) {
            self.group(true);
        }
        if self.stage.edits() {
            let far = |k| hit(Modifiers::SHIFT, k);
            let near = |k| hit(Modifiers::NONE, k);
            let mut d = pt(0.0, 0.0);
            for (key, way) in [
                (Key::ArrowLeft, pt(-1.0, 0.0)),
                (Key::ArrowRight, pt(1.0, 0.0)),
                (Key::ArrowUp, pt(0.0, 1.0)),
                (Key::ArrowDown, pt(0.0, -1.0)),
            ] {
                if far(key) {
                    d = d + way * 10.0;
                } else if near(key) {
                    d = d + way;
                }
            }
            if d != pt(0.0, 0.0) {
                self.move_by(&self.movable(), d);
            }
        }
        if hit(Modifiers::COMMAND, Key::E) {
            self.save_gcode(ctx);
        }
        for (key, factor) in [
            (Key::Plus, ZOOM_STEP),
            (Key::Equals, ZOOM_STEP),
            (Key::Minus, 1.0 / ZOOM_STEP),
        ] {
            if hit(Modifiers::NONE, key) {
                self.view.zoom_by(factor);
            }
        }
        let numbers = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5];
        for (key, (stage, _)) in numbers.into_iter().zip(text::STAGES) {
            if hit(Modifiers::COMMAND, key) {
                self.set_stage(stage);
            }
        }
        if self.stages().any(|s| s == Stage::Preview) && hit(Modifiers::NONE, Key::K) {
            self.player.toggle();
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
                    self.set_tool(tool);
                }
            }
        }
        if (hit(Modifiers::NONE, Key::Delete) || hit(Modifiers::NONE, Key::Backspace))
            && self.stage.edits()
        {
            self.delete_selection();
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
