//! Das Dokument: Papier, Stifte, Ebenen.

use crate::font::Text;
use crate::geom::{Placement, Point, Polyline, Rect, bounds, pt};
use crate::method::{Cancelled, Control, Field, Method, run};
use crate::optimize;
use crate::profile::Profile;
use crate::raster::{Adjust, Gray, Picture, output_size, process};
use crate::smooth;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pen {
    pub id: u32,
    pub name: String,
    pub color: [u8; 3],
    /// Strichbreite in mm
    pub width: f64,
    /// mm/s
    pub speed: f64,
    /// Wird auf alle Z-Höhen dieses Stifts addiert
    pub z_offset: f64,
}

impl Pen {
    /// Wahrgenommene Helligkeit, 0 bis 255
    pub fn lightness(&self) -> f64 {
        let [r, g, b] = self.color.map(f64::from);
        0.299 * r + 0.587 * g + 0.114 * b
    }
}

impl Default for Pen {
    fn default() -> Self {
        Self {
            id: 1,
            name: "Schwarz".into(),
            color: [25, 25, 28],
            width: 0.5,
            speed: 40.0,
            z_offset: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Paper {
    pub width: f64,
    pub height: f64,
    /// Linke vordere Ecke auf dem Bett
    pub origin: Point,
}

impl Default for Paper {
    fn default() -> Self {
        Self {
            width: 210.0,
            height: 148.0,
            origin: pt(12.0, 1.0),
        }
    }
}

impl Paper {
    pub fn rect(&self) -> Rect {
        Rect {
            min: self.origin,
            max: self.origin + pt(self.width, self.height),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: u32,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub pen: u32,
    pub placement: Placement,
    /// Linien um den eigenen Mittelpunkt, vor der Platzierung
    pub lines: Arc<Vec<Polyline>>,
    /// Bild, aus dem die Linien entstehen
    #[serde(default)]
    pub image: Option<ImageSource>,
    /// Text, aus dem die Linien entstehen
    #[serde(default)]
    pub text: Option<Text>,
    /// Freihandebene, die weitere Striche aufnimmt
    #[serde(default)]
    pub sketch: bool,
}

/// Ein Bild samt Bearbeitung und Verfahren. Daraus werden die Linien berechnet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageSource {
    pub picture: Arc<Picture>,
    pub adjust: Adjust,
    pub method: Method,
    /// Maßstab. Strichabstände bleiben beim Skalieren gleich, deshalb steckt die Größe hier.
    pub mm_per_px: f64,
    #[serde(default)]
    pub split: Option<Split>,
    #[serde(default)]
    pub smooth: smooth::Settings,
}

/// Farbauszug: Jeder Bildpunkt geht an den Stift, mit dem er sich am besten mischen lässt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Split {
    pub own: usize,
    pub palette: Vec<[u8; 3]>,
}

impl Split {
    /// Helligkeit für den eigenen Stift. 1 heißt, dass er hier nichts zeichnet.
    pub fn tone(&self, rgb: [u8; 3]) -> f32 {
        let ink = |c: [u8; 3]| c.map(|v| 255.0 - f32::from(v));
        let want = ink(rgb);
        let mut best = (f32::INFINITY, usize::MAX, 0.0);
        for (i, pen) in self.palette.iter().enumerate() {
            let p = ink(*pen);
            let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let t = (dot(want, p) / dot(p, p).max(1.0)).clamp(0.0, 1.0);
            let rest = [0, 1, 2].map(|k| want[k] - p[k] * t);
            let d = dot(rest, rest);
            if d < best.0 {
                best = (d, i, t);
            }
        }
        if best.1 == self.own {
            1.0 - best.2
        } else {
            1.0
        }
    }
}

/// Ergebnis einer Berechnung im Hintergrund.
pub struct Generated {
    pub lines: Vec<Polyline>,
    pub gray: Gray,
    pub threshold: Option<f32>,
}

impl ImageSource {
    /// Größe in mm nach Zuschneiden und Drehen.
    pub fn size(&self) -> Point {
        let (w, h) = output_size(&self.picture, &self.adjust);
        pt(w as f64, h as f64) * self.mm_per_px
    }

    pub fn generate(&self, ctl: &Control) -> Result<Generated, Cancelled> {
        ctl.check()?;
        let p = process(&self.picture, &self.adjust, self.split.as_ref());
        let smoothing = self.smooth.on && self.method.follows_edges();
        let fine = smoothing.then(|| smooth::refine(&p.gray, self.mm_per_px));
        let fine = fine.flatten();
        let field = match &fine {
            Some((gray, mm_per_px)) => Field {
                gray,
                mm_per_px: *mm_per_px,
            },
            None => Field {
                gray: &p.gray,
                mm_per_px: self.mm_per_px,
            },
        };
        let mut method = self.method;
        if let (Method::Sketch(s), true) = (&mut method, smoothing) {
            // Unterhalb eines Bildpunkts gibt es keine Einzelheiten, nur Treppen.
            s.detail = s.detail.max(self.mm_per_px);
        }
        let mut lines = run(&method, &field, ctl)?;
        if smoothing {
            let reach = self.smooth.strength * self.mm_per_px.max(0.15);
            let half = self.size() * 0.5;
            lines.par_iter_mut().try_for_each(|l| {
                ctl.check()?;
                *l = smooth::smooth(l, reach);
                for p in l {
                    *p = pt(p.x.clamp(-half.x, half.x), p.y.clamp(-half.y, half.y));
                }
                Ok(())
            })?;
        }
        Ok(Generated {
            lines,
            gray: p.gray,
            threshold: p.threshold,
        })
    }

    /// Hängt das Ergebnis von etwas anderem ab als bei `other`?
    pub fn differs(&self, other: &Self) -> bool {
        !Arc::ptr_eq(&self.picture, &other.picture)
            || (self.adjust, self.method, self.mm_per_px)
                != (other.adjust, other.method, other.mm_per_px)
            || self.split != other.split
            || self.smooth != other.smooth
    }
}

impl Layer {
    /// Bildebene ohne Linien. Die werden im Hintergrund berechnet.
    pub fn from_image(id: u32, name: String, pen: u32, picture: Picture, target: Rect) -> Self {
        let (w, h) = (picture.width as f64, picture.height as f64);
        let mm_per_px = (target.width() / w).min(target.height() / h);
        let mut adjust = Adjust::default();
        adjust.auto_tones(&picture);
        let mut layer = Self::from_lines(id, name, pen, Vec::new());
        layer.placement.center = target.center();
        layer.image = Some(ImageSource {
            picture: Arc::new(picture),
            adjust,
            method: Method::default(),
            mm_per_px,
            split: None,
            smooth: smooth::Settings::default(),
        });
        layer
    }

    /// Textebene, deren erste Grundlinie bei `at` beginnt.
    pub fn from_text(id: u32, pen: u32, text: Text, at: Point) -> Self {
        let mut lines = text.lines().0;
        for p in lines.iter_mut().flatten() {
            *p = *p + at;
        }
        let mut layer = Self::from_lines(id, String::new(), pen, lines);
        layer.text = Some(text);
        layer.name_by_text();
        layer
    }

    fn name_by_text(&mut self) {
        if let Some(line) = self.text.as_ref().and_then(|t| t.text.lines().next()) {
            self.name = line.chars().take(30).collect();
        }
    }

    /// Nach einer Änderung am Text. Die obere Ecke der Ausrichtung bleibt stehen.
    pub fn rebuild_text(&mut self) {
        let Some(text) = &self.text else {
            return;
        };
        let fresh = Self::from_lines(self.id, String::new(), self.pen, text.lines().0);
        let side = |b: Rect| match text.align {
            0 => pt(b.min.x, b.max.y),
            1 => pt(b.center().x, b.max.y),
            _ => b.max,
        };
        let before = self.placed_bounds().map(side);
        self.lines = fresh.lines;
        if let (Some(a), Some(b)) = (before, self.placed_bounds().map(side)) {
            self.placement.center = self.placement.center + (a - b);
        }
        self.name_by_text();
    }

    /// Nimmt weitere Striche in Bettkoordinaten auf.
    pub fn append(&mut self, lines: Vec<Polyline>) {
        let mut all = self.placed();
        all.extend(lines);
        let fresh = Self::from_lines(self.id, String::new(), self.pen, all);
        self.lines = fresh.lines;
        self.placement = fresh.placement;
    }

    /// Übernimmt die Skalierung eines Bildes in dessen Maßstab. Liefert, ob sich etwas änderte.
    pub fn bake_scale(&mut self) -> bool {
        let k = self.placement.scale.x.abs();
        let Some(image) = &mut self.image else {
            return false;
        };
        if (k - 1.0).abs() < 1e-9 || !(k.is_finite() && k > 0.0) {
            return false;
        }
        image.mm_per_px *= k;
        // Bis die neuen Linien da sind, passen die alten so zur Größe.
        for p in Arc::make_mut(&mut self.lines).iter_mut().flatten() {
            *p = *p * k;
        }
        self.placement.scale = pt(1.0, 1.0);
        true
    }

    /// Größtmöglich und mittig in ein Rechteck setzen.
    pub fn fit_into(&mut self, target: Rect) {
        if let Some(b) = self.placed_bounds() {
            let w = target.width() / b.width().max(1e-6);
            let h = target.height() / b.height().max(1e-6);
            self.placement.scale = self.placement.scale * w.min(h);
        }
        if let Some(b) = self.placed_bounds() {
            self.placement.center = self.placement.center + (target.center() - b.center());
        }
    }

    /// Richtet waagrecht oder senkrecht aus: 0 links/oben, 1 mittig, 2 rechts/unten.
    pub fn align(&mut self, to: &Rect, vertical: bool, at: usize) {
        let Some(b) = self.placed_bounds() else {
            return;
        };
        let d = [to.min - b.min, to.center() - b.center(), to.max - b.max];
        let c = &mut self.placement.center;
        if vertical {
            c.y += d[2 - at.min(2)].y;
        } else {
            c.x += d[at.min(2)].x;
        }
    }

    /// Rückt an Kanten oder Mitte von `edges`, sonst aufs Raster. `reach` ist der Fangabstand.
    pub fn snap(&mut self, edges: Option<&Rect>, grid: f64, reach: f64) {
        let Some(b) = self.placed_bounds() else {
            return;
        };
        let axis = |own: [f64; 3], to: Option<[f64; 3]>| {
            let near = to.and_then(|to| {
                let pairs = [(0, 0), (1, 1), (2, 2), (0, 2), (2, 0)];
                let all = pairs.map(|(i, j)| to[j] - own[i]);
                let best = all.into_iter().min_by(|a, b| a.abs().total_cmp(&b.abs()));
                best.filter(|d| d.abs() <= reach)
            });
            near.unwrap_or(if grid > 0.0 {
                (own[0] / grid).round() * grid - own[0]
            } else {
                0.0
            })
        };
        let x = |r: &Rect| [r.min.x, r.center().x, r.max.x];
        let y = |r: &Rect| [r.min.y, r.center().y, r.max.y];
        let d = pt(axis(x(&b), edges.map(x)), axis(y(&b), edges.map(y)));
        self.placement.center = self.placement.center + d;
    }

    /// Umriss um den eigenen Mittelpunkt, vor der Platzierung.
    fn local_bounds(&self) -> Option<Rect> {
        match &self.image {
            Some(i) => {
                let h = i.size() * 0.5;
                Some(Rect::new(-h.x, -h.y, h.x, h.y))
            }
            None => bounds(&self.lines),
        }
    }

    /// Nimmt Linien in Bettkoordinaten und zentriert sie um den eigenen Ursprung.
    pub fn from_lines(id: u32, name: String, pen: u32, mut lines: Vec<Polyline>) -> Self {
        let center = bounds(&lines).map_or(pt(0.0, 0.0), |b| b.center());
        for p in lines.iter_mut().flatten() {
            *p = *p - center;
        }
        Self {
            id,
            name,
            visible: true,
            locked: false,
            pen,
            placement: Placement {
                center,
                ..Placement::default()
            },
            lines: Arc::new(lines),
            image: None,
            text: None,
            sketch: false,
        }
    }

    pub fn placed(&self) -> Vec<Polyline> {
        self.lines
            .iter()
            .map(|l| l.iter().map(|&p| self.placement.apply(p)).collect())
            .collect()
    }

    pub fn placed_bounds(&self) -> Option<Rect> {
        if self.image.is_some() {
            let b = self.local_bounds()?;
            let corners = [b.min, b.max, pt(b.min.x, b.max.y), pt(b.max.x, b.min.y)];
            return Rect::around(corners.map(|p| self.placement.apply(p)));
        }
        Rect::around(
            self.lines
                .iter()
                .flatten()
                .map(|&p| self.placement.apply(p)),
        )
    }

    /// Größe ohne Drehung.
    pub fn size(&self) -> Point {
        self.local_bounds().map_or(pt(0.0, 0.0), |b| {
            pt(
                b.width() * self.placement.scale.x.abs(),
                b.height() * self.placement.scale.y.abs(),
            )
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub profile: Profile,
    pub paper: Paper,
    /// Reihenfolge ist Zeichenreihenfolge
    pub pens: Vec<Pen>,
    pub layers: Vec<Layer>,
    /// Stifte selbsttätig von hell nach dunkel ordnen
    pub light_first: bool,
    pub optimize: optimize::Settings,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            profile: Profile::default(),
            paper: Paper::default(),
            pens: vec![Pen::default()],
            layers: Vec::new(),
            light_first: true,
            optimize: optimize::Settings::default(),
        }
    }
}

impl Layer {
    /// Gleicher Inhalt? Berechnete Linien zählen nicht, sie folgen aus dem Bild.
    fn same(&self, o: &Self) -> bool {
        let content = match (&self.image, &o.image) {
            (Some(a), Some(b)) => !a.differs(b),
            (None, None) => Arc::ptr_eq(&self.lines, &o.lines),
            _ => false,
        };
        content
            && self.placement == o.placement
            && self.name == o.name
            && self.text == o.text
            && self.sketch == o.sketch
            && (self.id, self.pen, self.visible, self.locked) == (o.id, o.pen, o.visible, o.locked)
    }
}

impl Project {
    /// Gleiche Zeichnung, das Druckerprofil bleibt außen vor.
    pub fn same_drawing(&self, o: &Self) -> bool {
        self.paper == o.paper
            && self.pens == o.pens
            && self.light_first == o.light_first
            && self.optimize == o.optimize
            && self.layers.len() == o.layers.len()
            && self.layers.iter().zip(&o.layers).all(|(a, b)| a.same(b))
    }

    pub fn same(&self, o: &Self) -> bool {
        self.profile == o.profile && self.same_drawing(o)
    }

    /// Macht Daten aus einer fremden Datei benutzbar.
    pub fn repair(&mut self) {
        if self.pens.is_empty() {
            self.pens.push(Pen::default());
        }
        let first = self.pens[0].id;
        let mut seen = Vec::new();
        for i in 0..self.layers.len() {
            if seen.contains(&self.layers[i].id) {
                self.layers[i].id = self.next_layer_id();
            }
            let l = &mut self.layers[i];
            seen.push(l.id);
            if !self.pens.iter().any(|p| p.id == l.pen) {
                l.pen = first;
            }
            if let Some(image) = &mut l.image
                && !(image.mm_per_px.is_finite() && image.mm_per_px > 0.0)
            {
                image.mm_per_px = 0.1;
            }
        }
    }

    /// Stift, dessen Farbe am nächsten liegt.
    pub fn nearest_pen(&self, color: [u8; 3]) -> u32 {
        let dist = |p: &&Pen| -> i32 {
            let d = |i: usize| i32::from(p.color[i]) - i32::from(color[i]);
            (0..3).map(|i| d(i) * d(i)).sum()
        };
        self.pens.iter().min_by_key(dist).map_or(1, |p| p.id)
    }

    pub fn add_pen(&mut self, name: String, color: [u8; 3]) -> u32 {
        let id = self.pens.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        self.pens.push(Pen {
            id,
            name,
            color,
            ..Pen::default()
        });
        self.sort_pens();
        id
    }

    /// Entfernt einen Stift. Seine Ebenen bekommen den ähnlichsten anderen. Einer bleibt immer.
    pub fn remove_pen(&mut self, id: u32) {
        let Some(i) = self.pens.iter().position(|p| p.id == id) else {
            return;
        };
        if self.pens.len() < 2 {
            return;
        }
        let color = self.pens.remove(i).color;
        let other = self.nearest_pen(color);
        for l in self.layers.iter_mut().filter(|l| l.pen == id) {
            l.pen = other;
        }
    }

    /// Liefert, ob sich die Reihenfolge änderte.
    pub fn sort_pens(&mut self) -> bool {
        if !self.light_first
            || self
                .pens
                .is_sorted_by(|a, b| a.lightness() >= b.lightness())
        {
            return false;
        }
        self.pens
            .sort_by(|a, b| b.lightness().total_cmp(&a.lightness()));
        true
    }

    pub fn duplicate(&mut self, id: u32) -> Option<u32> {
        let i = self.layers.iter().position(|l| l.id == id)?;
        let mut copy = self.layers[i].clone();
        copy.id = self.next_layer_id();
        copy.locked = false;
        copy.placement.center = copy.placement.center + pt(5.0, -5.0);
        let new = copy.id;
        self.layers.insert(i + 1, copy);
        Some(new)
    }

    /// Ersetzt eine Bildebene durch einen Farbauszug je Stift.
    pub fn split_by_pens(&mut self, id: u32) -> Option<u32> {
        let i = self.layers.iter().position(|l| l.id == id)?;
        let base = self.layers[i].clone();
        let source = base.image.as_ref()?;
        if source.split.is_some() || self.pens.len() < 2 {
            return None;
        }
        let palette: Vec<_> = self.pens.iter().map(|p| p.color).collect();
        let first = self.next_layer_id();
        let parts = self.pens.iter().enumerate().map(|(k, pen)| {
            let mut l = base.clone();
            l.id = first + k as u32;
            l.name = format!("{} · {}", base.name, pen.name);
            l.pen = pen.id;
            l.lines = Arc::default();
            if let Some(image) = &mut l.image {
                // Schwarzpunkt und Gamma galten der Helligkeit, nicht der Farbdeckung.
                (image.adjust.black, image.adjust.gamma) = (0.0, 1.0);
                image.split = Some(Split {
                    own: k,
                    palette: palette.clone(),
                });
            }
            l
        });
        let parts: Vec<Layer> = parts.collect();
        self.layers.splice(i..=i, parts);
        Some(first)
    }

    pub fn next_layer_id(&self) -> u32 {
        self.layers.iter().map(|l| l.id).max().unwrap_or(0) + 1
    }

    /// Sichtbare Linien je Stift, in Zeichenreihenfolge. Stifte ohne Linien fehlen.
    pub fn jobs(&self) -> Vec<PenJob> {
        self.pens
            .iter()
            .filter_map(|pen| {
                let lines: Vec<Polyline> = self
                    .layers
                    .iter()
                    .filter(|l| l.visible && l.pen == pen.id)
                    .flat_map(Layer::placed)
                    .filter(|l| !l.is_empty())
                    .collect();
                (!lines.is_empty()).then(|| PenJob {
                    lines,
                    ..PenJob::new(pen.clone())
                })
            })
            .collect()
    }
}

/// Alles, was mit einem Stift gezeichnet wird, in Stiftkoordinaten.
#[derive(Debug, Clone, PartialEq)]
pub struct PenJob {
    pub pen: Pen,
    pub lines: Vec<Polyline>,
    /// Eigene Düsenhöhe je Linie, nur zum Einmessen. Leer heißt „Stift unten“ für alle.
    pub z: Vec<f64>,
    /// Wege, die mit angehobenem Stift langsam abgefahren werden
    pub hover: Vec<Polyline>,
}

impl PenJob {
    pub fn new(pen: Pen) -> Self {
        Self {
            pen,
            lines: Vec::new(),
            z: Vec::new(),
            hover: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn farbauszug() {
        let palette = vec![[255, 0, 0], [0, 0, 255], [0, 0, 0]];
        let tone = |own: usize, rgb| {
            Split {
                own,
                palette: palette.clone(),
            }
            .tone(rgb)
        };
        // Rosa gehört halb deckend dem roten Stift, Grau dem schwarzen
        assert!((tone(0, [255, 128, 128]) - 0.5).abs() < 0.01);
        assert_eq!(tone(1, [255, 128, 128]), 1.0);
        assert!((tone(2, [100, 100, 100]) - 0.39).abs() < 0.01);
        for own in 0..3 {
            assert_eq!(tone(own, [255; 3]), 1.0);
        }
    }

    #[test]
    fn stifte_ordnen_und_entfernen() {
        let mut p = Project::default();
        let yellow = p.add_pen("Gelb".into(), [250, 220, 40]);
        let blue = p.add_pen("Blau".into(), [30, 60, 200]);
        let ids: Vec<u32> = p.pens.iter().map(|p| p.id).collect();
        assert_eq!(ids, [yellow, blue, 1]);
        let line = vec![vec![pt(0.0, 0.0), pt(1.0, 1.0)]];
        p.layers.push(Layer::from_lines(1, "a".into(), blue, line));
        p.remove_pen(blue);
        assert_eq!(p.layers[0].pen, 1);
        p.remove_pen(yellow);
        p.remove_pen(1);
        assert_eq!(p.pens.len(), 1);
    }

    #[test]
    fn ausrichten_und_einrasten() {
        let line = vec![vec![pt(0.0, 0.0), pt(10.0, 20.0)]];
        let mut l = Layer::from_lines(1, "a".into(), 1, line);
        let sheet = Rect::new(12.0, 1.0, 222.0, 149.0);
        l.align(&sheet, false, 2);
        l.align(&sheet, true, 0);
        assert_eq!(l.placed_bounds().unwrap().max, sheet.max);
        l.placement.center = pt(18.0, 50.3);
        l.snap(Some(&sheet), 5.0, 2.0);
        let b = l.placed_bounds().unwrap();
        // X an der Blattkante, Y auf dem Raster
        assert!((b.min.x - 12.0).abs() < 1e-9 && (b.min.y - 40.0).abs() < 1e-9);
    }

    #[test]
    fn text_und_skizze() {
        let text = Text {
            text: "Hallo".into(),
            ..Text::default()
        };
        let mut l = Layer::from_text(1, 1, text, pt(50.0, 60.0));
        let before = l.placed_bounds().unwrap();
        assert!((before.min.y - 60.0).abs() < 0.5);
        if let Some(t) = &mut l.text {
            t.text = "Hallo Welt".into();
        }
        l.rebuild_text();
        let after = l.placed_bounds().unwrap();
        assert!((after.min.x - before.min.x).abs() < 1e-9 && after.width() > before.width());
        assert_eq!(l.name, "Hallo Welt");

        let mut s = Layer::from_lines(1, "s".into(), 1, vec![vec![pt(0.0, 0.0), pt(9.0, 0.0)]]);
        s.placement.rotation = 90.0;
        let first = s.placed();
        s.append(vec![vec![pt(50.0, 50.0), pt(60.0, 50.0)]]);
        assert!(s.placed()[0][1].dist(first[0][1]) < 1e-9);
        assert_eq!(s.placed()[1][0], pt(50.0, 50.0));
    }

    #[test]
    fn grobes_bild_ohne_treppen() {
        // Scheibe aus 50 Bildpunkten, 3 mm groß
        let rgb = (0..2500).map(|i| {
            let (x, y) = (f64::from(i % 50) - 24.5, f64::from(i / 50) - 24.5);
            [if x.hypot(y) < 15.0 { 0 } else { 255 }; 3]
        });
        let picture = Picture {
            width: 50,
            height: 50,
            rgb: rgb.collect(),
        };
        let sheet = Rect::new(0.0, 0.0, 150.0, 150.0);
        let mut l = Layer::from_image(1, String::new(), 1, picture, sheet);
        let image = l.image.as_mut().unwrap();
        image.method = Method::Contour(crate::method::contour::Params {
            levels: 1,
            ..Default::default()
        });
        // Wie weit die Linie um den wahren Kreis schwankt
        let ripple = |image: &ImageSource| {
            let lines = image.generate(&Control::default()).unwrap().lines;
            assert_eq!(lines.len(), 1);
            let r = lines[0].iter().map(|p| p.len());
            r.clone().fold(0.0, f64::max) - r.fold(f64::MAX, f64::min)
        };
        let smooth = ripple(image);
        image.smooth.on = false;
        let raw = ripple(image);
        assert!(smooth < 1.2 && raw > 1.5 * smooth, "{raw} {smooth}");
    }

    #[test]
    fn reparieren() {
        let mut p = Project::default();
        for _ in 0..2 {
            p.layers.push(Layer::from_lines(3, "a".into(), 99, vec![]));
        }
        p.pens.clear();
        p.repair();
        assert_eq!(p.pens.len(), 1);
        assert_ne!(p.layers[0].id, p.layers[1].id);
        assert!(p.layers.iter().all(|l| l.pen == p.pens[0].id));
    }
}
