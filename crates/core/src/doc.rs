//! Das Dokument: Papier, Stifte, Ebenen.

use crate::fill::{self, Fill};
use crate::font::Text;
use crate::geom::{Placement, Point, Polyline, Rect, bounds, pt};
use crate::method::effects::Effects;
use crate::method::{Cancelled, Control, Field, Method, clip, dots, hatch, run, simplify};
use crate::optimize;
use crate::profile::Profile;
use crate::raster::{Adjust, Brush, Face, Gray, Mask, Picture, output_size, process, to_source};
use crate::smooth;
use crate::svg::ColorGroup;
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
    /// So weit neben dem Stiftversatz des Druckers sitzt die Spitze in dieser Kassette
    #[serde(default)]
    pub offset: Point,
    /// So weit fährt der Stift unter den Kontaktpunkt, `None` wie im Druckerprofil
    #[serde(default)]
    pub press: Option<f64>,
}

impl Pen {
    /// Wahrgenommene Helligkeit, 0 bis 255
    pub fn lightness(&self) -> f64 {
        let [r, g, b] = self.color.map(f64::from);
        0.299 * r + 0.587 * g + 0.114 * b
    }
}

/// Ein Stift in der Bibliothek, unabhängig vom Projekt
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PenKind {
    pub name: String,
    /// `None` bei allgemeinen Sorten. Dann bleiben Name, Farbe und Versatz des Stifts.
    pub color: Option<[u8; 3]>,
    pub width: f64,
    pub speed: f64,
    #[serde(default)]
    pub press: Option<f64>,
    #[serde(default)]
    pub offset: Point,
    #[serde(default)]
    pub z_offset: f64,
}

impl Pen {
    pub fn kind(&self) -> PenKind {
        PenKind {
            name: self.name.clone(),
            color: Some(self.color),
            width: self.width,
            speed: self.speed,
            press: self.press,
            offset: self.offset,
            z_offset: self.z_offset,
        }
    }

    pub fn with(&self, k: &PenKind) -> Self {
        let mut pen = Self {
            width: k.width,
            speed: k.speed,
            press: k.press,
            ..self.clone()
        };
        if let Some(color) = k.color {
            (pen.name, pen.color) = (k.name.clone(), color);
            (pen.offset, pen.z_offset) = (k.offset, k.z_offset);
        }
        pen
    }
}

impl Default for Pen {
    fn default() -> Self {
        Self {
            id: 1,
            name: "Black".into(),
            color: [25, 25, 28],
            width: 0.5,
            speed: 40.0,
            z_offset: 0.0,
            offset: pt(0.0, 0.0),
            press: None,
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
    /// Flächen, die schraffiert werden können
    #[serde(default)]
    pub fill: Option<Fill>,
    /// Ebenen mit derselben Nummer gehören zusammen.
    #[serde(default)]
    pub group: Option<u32>,
    /// Linien, aus denen `lines` durch Schraffur und Effekte entsteht. `None`, solange beide
    /// gleich sind. Bei Bildern unbenutzt.
    #[serde(default)]
    pub source: Option<Source>,
    /// Effekte für Text, Formen und Vektorgrafik. Bilder haben eigene.
    #[serde(default)]
    pub effects: Effects,
    /// Stand, zu dem `lines` gehört
    #[serde(skip)]
    built: Option<Built>,
}

/// Unveränderte Linien einer Ebene ohne Bild
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub all: Arc<Vec<Polyline>>,
    /// Ohne das, was spätere Flächen verdecken. `None`, wenn nichts verdeckt ist.
    pub visible: Option<Arc<Vec<Polyline>>>,
    pub hide: bool,
    /// Umriss der ganzen Zeichnung, wenn diese Ebene nur eine ihrer Farben ist. Danach
    /// richten sich Rahmen und Zuschnitt.
    #[serde(default)]
    pub whole: Option<Rect>,
}

/// Alles, wovon die Linien einer Ebene ohne Bild abhängen, samt Maßstab
type Built = (Option<fill::Key>, Effects, bool, f64);

/// Ein zweites Verfahren für einen Teil des Bilds
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Second {
    pub method: Method,
    pub smooth: smooth::Settings,
    pub fit: bool,
    /// Über 127 gilt dieses Verfahren.
    pub mask: Arc<Mask>,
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
    /// Abstände an die Strichbreite anpassen
    #[serde(default)]
    pub fit: bool,
    #[serde(default)]
    pub effects: Effects,
    /// Mit dem Pinsel ausgeblendet oder verdichtet
    #[serde(default)]
    pub mask: Option<Arc<Mask>>,
    #[serde(default)]
    pub second: Option<Second>,
    /// Wie stark Augen und Mund herausgearbeitet werden, 0 bis 1
    #[serde(default)]
    pub focus: f32,
    /// Gefundene Gesichter. `None`, solange niemand gesucht hat.
    #[serde(default)]
    pub faces: Option<Arc<Vec<Face>>>,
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
        let mut best = (f32::MAX, usize::MAX, 0.0);
        for (i, pen) in self.palette.iter().enumerate() {
            let p = ink(*pen);
            let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let t = (dot(want, p) / dot(p, p).max(1.0)).clamp(0.0, 1.0);
            let rest = [0, 1, 2].map(|k| want[k] - p[k] * t);
            let d = dot(rest, rest);
            // Mehrere Grautöne mischen dasselbe Grau. Dann nimmt es der hellste, der reicht.
            let same = (d - best.0).abs() < 60.0;
            if (d < best.0 && !same) || (same && t > best.2) {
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

    /// Malt auf die Maske. Der Weg liegt in mm um die Bildmitte, vor der Platzierung.
    pub fn paint(&mut self, path: &[Point], radius: f64, brush: Brush) {
        let half = self.size() * 0.5;
        let k = 1.0 / self.mm_per_px;
        let path = path.iter().map(|p| {
            let (x, y) = ((p.x + half.x) * k, (half.y - p.y) * k);
            to_source(&self.picture, &self.adjust, x, y)
        });
        let path: Vec<_> = path.collect();
        if matches!(brush, Brush::First | Brush::Second) {
            if let Some(s) = &mut self.second {
                let scale = s.mask.width as f64 / self.picture.width as f64;
                Arc::make_mut(&mut s.mask).paint(&path, radius * k * scale, brush);
            }
            return;
        }
        let mut mask = self.mask.take();
        let m = mask.get_or_insert_with(|| Arc::new(Mask::new(&self.picture)));
        let scale = m.width as f64 / self.picture.width as f64;
        Arc::make_mut(m).paint(&path, radius * k * scale, brush);
        self.mask = mask.filter(|m| !m.is_neutral());
    }

    pub fn hide_background(&mut self, subject: &Mask) {
        let mut mask = self.mask.take();
        let m = mask.get_or_insert_with(|| Arc::new(Mask::new(&self.picture)));
        Arc::make_mut(m).hide_outside(subject);
        self.mask = mask.filter(|m| !m.is_neutral());
    }

    fn fits(&self) -> (bool, Option<bool>) {
        (self.fit, self.second.as_ref().map(|s| s.fit))
    }

    /// Schaltet das zweite Verfahren ein. Bis jemand malt, gehört ihm nichts.
    pub fn add_second(&mut self) {
        self.second = Some(Second {
            method: Method::Hatch(hatch::Params::default()),
            smooth: smooth::Settings::default(),
            fit: true,
            mask: Arc::new(Mask::filled(&self.picture, 0)),
        });
    }

    /// Vertauscht die Einstellungen beider Verfahren. Zweimal aufgerufen ist alles wie vorher.
    pub fn swap_methods(&mut self) {
        if let Some(s) = &mut self.second {
            std::mem::swap(&mut self.method, &mut s.method);
            std::mem::swap(&mut self.smooth, &mut s.smooth);
            std::mem::swap(&mut self.fit, &mut s.fit);
        }
    }

    pub fn generate(&self, ctl: &Control) -> Result<Generated, Cancelled> {
        ctl.check()?;
        let (split, mask) = (self.split.as_ref(), self.mask.as_deref());
        let faces = self.faces.as_ref().filter(|_| self.focus > 0.0);
        let focus = faces.map(|f| (f.as_slice(), self.focus));
        let p = process(&self.picture, &self.adjust, split, mask, focus);
        let gray = p.full.as_ref().unwrap_or(&p.gray);
        let second = self.second.as_ref();
        let zone = second.map(|s| s.mask.project(&self.picture, &self.adjust));
        let edges = |m: &Method, s: &smooth::Settings| s.on && m.follows_edges();
        let any = edges(&self.method, &self.smooth)
            || second.is_some_and(|s| edges(&s.method, &s.smooth));
        let fine = any.then(|| smooth::refine(gray, self.mm_per_px)).flatten();
        let raw = Field {
            gray,
            mm_per_px: self.mm_per_px,
        };
        let field = fine.as_ref().map_or(raw, |(gray, mm_per_px)| Field {
            gray,
            mm_per_px: *mm_per_px,
        });

        let keep = p.keep.as_ref();
        let first = Area {
            keep,
            zone: zone.as_ref().map(|z| (z, false)),
        };
        let mut lines = self.draw(&self.method, &self.smooth, gray, &field, &first, ctl)?;
        if let Some(s) = second {
            let part = Area {
                keep,
                zone: zone.as_ref().map(|z| (z, true)),
            };
            lines.extend(self.draw(&s.method, &s.smooth, gray, &field, &part, ctl)?);
        }
        let all = Area { keep, zone: None };
        let open = |q: Point| all.open(q, self.mm_per_px, gray);
        lines = self.effects.apply(lines, &field, open, ctl)?;
        Ok(Generated {
            lines,
            gray: p.gray,
            threshold: p.threshold,
        })
    }

    /// Ein Verfahren in seinem Teil des Bilds
    fn draw(
        &self,
        method: &Method,
        settings: &smooth::Settings,
        gray: &Gray,
        fine: &Field,
        area: &Area,
        ctl: &Control,
    ) -> Result<Vec<Polyline>, Cancelled> {
        let open = |q: Point| area.open(q, self.mm_per_px, gray);
        // Was frei verteilt wird, meidet den Rest von selbst. Sonst fransen die Ränder aus.
        let shy = match method {
            Method::Dots(_) | Method::Mesh(_) => Some(2.0),
            Method::Halftone(h) if h.free => Some(2.0),
            Method::Curves(_) => Some(1.0),
            _ => None,
        };
        let masked = shy.filter(|_| area.limits()).map(|white| {
            let value = |i: usize| if area.has(i) { gray.data[i] } else { white };
            Gray::new(gray.width, gray.height, |x, y| value(y * gray.width + x))
        });
        let raw = Field {
            gray: masked.as_ref().unwrap_or(gray),
            mm_per_px: self.mm_per_px,
        };
        if let Method::Dots(d) = method {
            // Punkte und eine Linie ohne Absetzen lassen sich nicht aufschneiden.
            let mut lines = dots::run(d, &raw, ctl)?;
            if masked.is_some() && !d.connect {
                lines.retain(|l| l.iter().all(|&q| open(q)));
            }
            return Ok(lines);
        }
        let smoothing = settings.on && method.follows_edges();
        let mut method = *method;
        if let (Method::Sketch(s), true) = (&mut method, smoothing) {
            // Unterhalb eines Bildpunkts gibt es keine Einzelheiten, nur Treppen.
            s.detail = s.detail.max(self.mm_per_px);
        }
        let mut lines = run(&method, if smoothing { fine } else { &raw }, ctl)?;
        if smoothing {
            let reach = settings.strength * self.mm_per_px.max(0.15);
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
        if area.limits() {
            let step = (self.mm_per_px * 0.5).clamp(0.05, 0.5);
            lines = clip(lines, step, open);
        }
        Ok(lines)
    }

    /// Hängt das Ergebnis von etwas anderem ab als bei `other`?
    pub fn differs(&self, other: &Self) -> bool {
        let found = |i: &Self| i.focus > 0.0 && i.faces.as_ref().is_some_and(|f| !f.is_empty());
        self.edited(other) || found(self) != found(other)
    }

    /// Hat jemand etwas eingestellt? Gefundene Gesichter zählen nicht.
    fn edited(&self, other: &Self) -> bool {
        let second = |i: &Self| {
            let s = i.second.as_ref();
            s.map(|s| (s.method, s.smooth, Arc::as_ptr(&s.mask)))
        };
        !Arc::ptr_eq(&self.picture, &other.picture)
            || (self.adjust, self.method, self.mm_per_px)
                != (other.adjust, other.method, other.mm_per_px)
            || self.split != other.split
            || self.smooth != other.smooth
            || self.effects != other.effects
            || self.focus != other.focus
            || second(self) != second(other)
            || self.mask.as_ref().map(Arc::as_ptr) != other.mask.as_ref().map(Arc::as_ptr)
    }
}

/// Teil eines Bilds, in dem ein Verfahren zeichnet
struct Area<'a> {
    keep: Option<&'a Gray>,
    /// Maske des zweiten Verfahrens und ob es dieses ist
    zone: Option<(&'a Gray, bool)>,
}

impl Area<'_> {
    fn limits(&self) -> bool {
        self.keep.is_some() || self.zone.is_some()
    }

    fn has(&self, i: usize) -> bool {
        self.keep.is_none_or(|k| k.data[i] > 0.5)
            && self.zone.is_none_or(|(z, on)| (z.data[i] > 127.0) == on)
    }

    fn open(&self, q: Point, mm_per_px: f64, like: &Gray) -> bool {
        let (w, h) = (like.width, like.height);
        let x = q.x / mm_per_px + w as f64 / 2.0;
        let y = h as f64 / 2.0 - q.y / mm_per_px;
        let at = |v: f64, n: usize| (v.max(0.0) as usize).min(n - 1);
        self.has(at(y, h) * w + at(x, w))
    }
}

impl Layer {
    /// Bildebene ohne Linien. Die werden im Hintergrund berechnet.
    pub fn from_image(id: u32, name: String, pen: u32, picture: Picture, target: Rect) -> Self {
        let (w, h) = (picture.width as f64, picture.height as f64);
        let mm_per_px = (target.width() / w).min(target.height() / h);
        let mut adjust = Adjust::default();
        adjust.auto_tones(&picture, None);
        let mut layer = Self::from_lines(id, name, pen, Vec::new());
        layer.placement.center = target.center();
        layer.image = Some(ImageSource {
            picture: Arc::new(picture),
            adjust,
            method: Method::default(),
            mm_per_px,
            split: None,
            smooth: smooth::Settings::default(),
            fit: true,
            effects: Effects::default(),
            mask: None,
            second: None,
            focus: 0.0,
            faces: None,
        });
        layer
    }

    /// Linien und Flächen einer Farbe aus einer Vektorgrafik. `whole` umschließt alle Farben.
    pub fn from_vector(
        id: u32,
        name: String,
        pen: &Pen,
        g: ColorGroup,
        whole: Option<Rect>,
    ) -> Self {
        let own = g.areas.iter().filter(|a| a.own);
        let extent = own.flat_map(|a| a.rings.iter()).flatten();
        let extent = Rect::around(extent.chain(g.lines.iter().flatten()).copied());
        let c = extent.map_or(pt(0.0, 0.0), |e| e.center());
        let shift = |lines: &[Polyline]| -> Vec<Polyline> {
            let line = |l: &Polyline| l.iter().map(|&p| p - c).collect();
            lines.iter().map(line).collect()
        };
        let mut layer = Self::from_lines(id, name, pen.id, Vec::new());
        layer.placement.center = c;
        layer.source = Some(Source {
            all: Arc::new(shift(&g.lines)),
            visible: g.visible.as_deref().map(|v| Arc::new(shift(v))),
            hide: true,
            whole: whole.map(|w| Rect {
                min: w.min - c,
                max: w.max - c,
            }),
        });
        if g.areas.iter().any(|a| a.own) {
            let areas = g.areas.iter().map(|a| fill::Area {
                rings: Arc::new(shift(&a.rings)),
                ..a.clone()
            });
            // Hellere Flächen als die Tinte bekommen einen größeren Abstand.
            let ink = (255.0 - pen.lightness()).max(1.0);
            let light = Pen {
                color: g.color,
                ..Pen::default()
            };
            let density = (255.0 - light.lightness()) / ink;
            layer.fill = Some(Fill::new(areas.collect(), density));
        }
        layer.fit_pen(pen.width);
        layer
    }

    /// Passt Abstände an den Stift an und erneuert die Linien, wenn sie überholt sind.
    /// Liefert, ob sich etwas änderte.
    pub fn fit_pen(&mut self, width: f64) -> bool {
        if let Some(i) = &mut self.image {
            let before = (i.method, i.second.as_ref().map(|s| s.method));
            if i.fit {
                i.method.fit_pen(width);
            }
            if let Some(s) = i.second.as_mut().filter(|s| s.fit) {
                s.method.fit_pen(width);
            }
            return before != (i.method, i.second.as_ref().map(|s| s.method));
        }
        if let Some(f) = self.fill.as_mut().filter(|f| f.fit) {
            f.spacing = (width * 120.0 / f.density.max(0.05)).round() / 100.0;
        }
        self.rebuild()
    }

    /// Linien vor Schraffur und Effekten
    fn origin(&self) -> &Arc<Vec<Polyline>> {
        self.source.as_ref().map_or(&self.lines, |s| &s.all)
    }

    /// Berechnet Schraffur und Effekte, wenn sich etwas geändert hat.
    fn rebuild(&mut self) -> bool {
        /// Gröber wird vereinfacht, was man auf dem Papier nicht sieht, in mm.
        const UNSEEN: f64 = 0.01;
        if self.source.is_none() && self.fill.is_none() && !self.effects.shapes() {
            return false;
        }
        let source = self.source.get_or_insert_with(|| Source {
            all: self.lines.clone(),
            visible: None,
            hide: false,
            whole: None,
        });
        let scale = self.placement.scale.x.abs().max(1e-6);
        let fill = self.fill.as_ref();
        let key = (fill.map(Fill::key), self.effects, source.hide, scale);
        if self.built == Some(key) {
            return false;
        }
        self.built = Some(key);
        let base = source.visible.as_ref().filter(|_| source.hide);
        let base = base.unwrap_or(&source.all);
        let mut lines = Vec::new();
        if fill.is_none_or(|f| f.show_outline || !f.on) {
            let thin = base.par_iter().map(|l| simplify(l, UNSEEN / scale));
            lines = thin.collect();
        }
        if let Some(f) = fill {
            lines.extend(f.lines(scale));
        }
        if self.effects.shapes()
            && let Some(b) = self.framed(true)
        {
            // Zittern, Strichlängen und Rahmen gelten in mm auf dem Papier.
            let (c, k) = (b.center(), 1.0 / scale);
            for p in lines.iter_mut().flatten() {
                *p = (*p - c) * scale;
            }
            let half = pt(b.width(), b.height()) * (0.5 * scale);
            lines = self.effects.shape(lines, half);
            for p in lines.iter_mut().flatten() {
                *p = *p * k + c;
            }
        }
        self.lines = Arc::new(lines);
        true
    }

    /// Umriss ohne Bild, bei einem Rahmen samt dessen Abstand. `whole` nimmt die übrigen
    /// Farben derselben Zeichnung dazu.
    fn framed(&self, whole: bool) -> Option<Rect> {
        let area = self.fill.iter().flat_map(Fill::points);
        let b = Rect::around(self.origin().iter().flatten().chain(area).copied())?;
        let all = self.source.as_ref().and_then(|s| s.whole);
        let all = all.filter(|_| whole || self.effects.frame);
        let b = all.map_or(b, |w| w.union(&b));
        if !self.effects.frame {
            return Some(b);
        }
        let m = self.effects.margin.max(0.0) / self.placement.scale.x.abs().max(1e-6);
        Some(Rect {
            min: b.min - pt(m, m),
            max: b.max + pt(m, m),
        })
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
        let align = text.align;
        let side = |b: Rect| match align {
            0 => pt(b.min.x, b.max.y),
            1 => pt(b.center().x, b.max.y),
            _ => b.max,
        };
        let before = self.placed_bounds().map(side);
        self.replace_lines(fresh.lines);
        if let (Some(a), Some(b)) = (before, self.placed_bounds().map(side)) {
            self.placement.center = self.placement.center + (a - b);
        }
        self.name_by_text();
    }

    /// Neue Grundlinien. Effekte folgen beim nächsten Anpassen an den Stift.
    fn replace_lines(&mut self, lines: Arc<Vec<Polyline>>) {
        self.lines = lines;
        (self.source, self.built) = (None, None);
    }

    /// Nimmt weitere Striche in Bettkoordinaten auf.
    pub fn append(&mut self, lines: Vec<Polyline>) {
        let mut all = self.place(self.origin());
        all.extend(lines);
        let fresh = Self::from_lines(self.id, String::new(), self.pen, all);
        self.replace_lines(fresh.lines);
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

    /// Umriss um den eigenen Mittelpunkt, vor der Platzierung.
    fn local_bounds(&self) -> Option<Rect> {
        match &self.image {
            Some(i) => {
                let h = i.size() * 0.5;
                Some(Rect::new(-h.x, -h.y, h.x, h.y))
            }
            None => self.framed(false),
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
            fill: None,
            group: None,
            source: None,
            effects: Effects::default(),
            built: None,
        }
    }

    pub fn placed(&self) -> Vec<Polyline> {
        self.place(&self.lines)
    }

    fn place(&self, lines: &[Polyline]) -> Vec<Polyline> {
        lines
            .iter()
            .map(|l| l.iter().map(|&p| self.placement.apply(p)).collect())
            .collect()
    }

    pub fn placed_bounds(&self) -> Option<Rect> {
        if self.image.is_some() || self.effects.shapes() {
            let b = self.local_bounds()?;
            let corners = [b.min, b.max, pt(b.min.x, b.max.y), pt(b.max.x, b.min.y)];
            return Rect::around(corners.map(|p| self.placement.apply(p)));
        }
        let area = self.fill.iter().flat_map(Fill::points);
        let all = self.origin().iter().flatten().chain(area);
        Rect::around(all.map(|&p| self.placement.apply(p)))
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
    /// Vor dem ersten Strich den Umriss angehoben abfahren und warten
    pub probe: bool,
    /// Kreuze am Blattrand, die jeder Stift zeichnet
    pub marks: bool,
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
            probe: false,
            marks: false,
        }
    }
}

impl Layer {
    /// Gleicher Inhalt? Berechnete Linien zählen nicht, sie folgen aus dem Bild.
    fn same(&self, o: &Self) -> bool {
        let content = match (&self.image, &o.image) {
            (Some(a), Some(b)) => !a.edited(b),
            (None, None) => {
                let hide = |l: &Self| l.source.as_ref().is_some_and(|s| s.hide);
                Arc::ptr_eq(self.origin(), o.origin())
                    && hide(self) == hide(o)
                    && match (&self.fill, &o.fill) {
                        (Some(a), Some(b)) => a.same(b),
                        (None, None) => true,
                        _ => false,
                    }
            }
            _ => false,
        };
        content
            && self.placement == o.placement
            && self.name == o.name
            && self.text == o.text
            && self.effects == o.effects
            && (self.sketch, self.group) == (o.sketch, o.group)
            && self.image.as_ref().map(ImageSource::fits) == o.image.as_ref().map(ImageSource::fits)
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
            && (self.probe, self.marks) == (o.probe, o.marks)
            && self.layers.len() == o.layers.len()
            && self.layers.iter().zip(&o.layers).all(|(a, b)| a.same(b))
    }

    pub fn same(&self, o: &Self) -> bool {
        self.profile == o.profile && self.same_drawing(o)
    }

    /// Macht Daten aus einer fremden Datei benutzbar.
    pub fn repair(&mut self) {
        self.profile.upgrade();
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
            // Bis Version 1 standen die Umrisse bei der Schraffur.
            if let Some(f) = l.fill.as_mut().filter(|_| l.source.is_none()) {
                l.source = Some(Source {
                    all: std::mem::take(&mut f.outline),
                    visible: None,
                    hide: false,
                    whole: None,
                });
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

    /// Kopiert Ebenen über ihre Vorlagen. Gruppen bleiben als neue Gruppen erhalten.
    pub fn duplicate(&mut self, ids: &[u32]) -> Vec<u32> {
        let mut groups: Vec<(u32, u32)> = Vec::new();
        let mut new = Vec::new();
        let copies = self.layers.iter().filter(|l| ids.contains(&l.id));
        for mut copy in copies.cloned().collect::<Vec<_>>() {
            copy.id = self.next_layer_id();
            copy.locked = false;
            copy.placement.center = copy.placement.center + pt(5.0, -5.0);
            copy.group = copy.group.map(|g| {
                if let Some(known) = groups.iter().find(|k| k.0 == g) {
                    return known.1;
                }
                let fresh = self.next_group();
                groups.push((g, fresh));
                fresh
            });
            new.push(copy.id);
            self.layers.push(copy);
        }
        new
    }

    fn next_group(&self) -> u32 {
        self.layers
            .iter()
            .filter_map(|l| l.group)
            .max()
            .unwrap_or(0)
            + 1
    }

    /// Fasst Ebenen zusammen oder löst ihre Gruppen auf.
    pub fn set_group(&mut self, ids: &[u32], on: bool) {
        let group = on.then(|| self.next_group());
        for l in self.layers.iter_mut().filter(|l| ids.contains(&l.id)) {
            l.group = group;
        }
    }

    /// Hält Abstände und Schraffuren passend zu den Stiften. Liefert, ob sich etwas änderte.
    pub fn fit_pens(&mut self) -> bool {
        let pens: Vec<(u32, f64)> = self.pens.iter().map(|p| (p.id, p.width)).collect();
        let mut changed = false;
        for l in &mut self.layers {
            let width = pens.iter().find(|p| p.0 == l.pen).map_or(0.5, |p| p.1);
            changed |= l.fit_pen(width);
        }
        changed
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

    /// Bereich auf dem Blatt, den der Stift erreicht. Liegt es ganz daneben, die Zeichenfläche.
    pub fn usable(&self) -> Rect {
        let (a, p) = (self.profile.drawing_area(), self.paper.rect());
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

    /// Was außer den Linien in die Datei gehört
    pub fn plan(&self) -> Plan {
        Plan {
            optimize: self.optimize,
            paper: Some(self.paper.rect()),
            probe: self.probe,
            marks: if self.marks {
                register_marks(&self.usable())
            } else {
                Vec::new()
            },
        }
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

/// Verschiebung, die `b` an Kanten oder Mitte von `edges` rückt, sonst aufs Raster.
/// `reach` ist der Fangabstand.
pub fn snap(b: &Rect, edges: Option<&Rect>, grid: f64, reach: f64) -> Point {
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
    pt(axis(x(b), edges.map(x)), axis(y(b), edges.map(y)))
}

/// Einstellungen für eine Datei
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub optimize: optimize::Settings,
    pub paper: Option<Rect>,
    pub probe: bool,
    /// Passermarken. Sie gelten nur bei mehreren Stiften.
    pub marks: Vec<Polyline>,
}

/// Vier Kreuze in den Ecken. Decken sie sich in allen Farben, passt der Versatz.
fn register_marks(r: &Rect) -> Vec<Polyline> {
    const ARM: f64 = 2.5;
    const INSET: f64 = 5.0;
    if r.width().min(r.height()) < 4.0 * INSET {
        return Vec::new();
    }
    let (a, b) = (r.min + pt(INSET, INSET), r.max - pt(INSET, INSET));
    let corners = [a, pt(b.x, a.y), b, pt(a.x, b.y)];
    let cross = |c: Point| [pt(ARM, 0.0), pt(0.0, ARM)].map(|d| vec![c - d, c + d]);
    corners.into_iter().flat_map(cross).collect()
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
    /// Testlauf vor dem ersten Strich um dieses Rechteck, danach wird gewartet.
    /// Gilt nur beim ersten Stift.
    pub probe: Option<Rect>,
    /// Setzt eine angefangene Zeichnung fort, das Blatt liegt schon. Gilt nur beim ersten Stift.
    pub resume: bool,
}

impl PenJob {
    pub fn new(pen: Pen) -> Self {
        Self {
            pen,
            lines: Vec::new(),
            z: Vec::new(),
            hover: Vec::new(),
            probe: None,
            resume: false,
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
        // Graustifte teilen sich die Töne auf, der hellste ausreichende gewinnt.
        let gray = |own, v| {
            let palette = vec![
                [25, 25, 28],
                [99, 100, 104],
                [148, 149, 152],
                [200, 200, 202],
            ];
            Split { own, palette }.tone([v; 3])
        };
        assert!(gray(3, 225) < 0.6 && gray(0, 225) == 1.0);
        assert!(gray(2, 170) < 0.4 && gray(1, 120) < 0.3 && gray(0, 40) < 0.2);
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
        let b = l.placed_bounds().unwrap();
        l.placement.center = l.placement.center + snap(&b, Some(&sheet), 5.0, 2.0);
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
    fn pinsel_trifft_die_gezeigte_stelle() {
        // Überall gleich dunkel, damit nur die Maske Kanten machen kann.
        let picture = Picture {
            width: 80,
            height: 60,
            rgb: vec![[90; 3]; 80 * 60],
        };
        let sheet = Rect::new(0.0, 0.0, 160.0, 120.0);
        for (turns, flip_h, flip_v) in [
            (0, false, false),
            (1, false, false),
            (2, true, false),
            (3, false, true),
            (1, true, true),
        ] {
            let mut l = Layer::from_image(1, String::new(), 1, picture.clone(), sheet);
            let image = l.image.as_mut().unwrap();
            image.adjust = Adjust {
                turns,
                flip_h,
                flip_v,
                crop: [0.1, 0.0, 0.0, 0.2],
                ..Adjust::default()
            };
            let spot = pt(20.0, -15.0);
            image.paint(&[spot, spot + pt(8.0, 0.0)], 10.0, Brush::Hide);
            let g = image.generate(&Control::default()).unwrap();
            let near = |p: &Point| p.dist(spot).min(p.dist(spot + pt(8.0, 0.0)));
            assert!(g.lines.iter().flatten().all(|p| near(p) > 7.5));
            // Rund um die Stelle wird weiter gezeichnet, aber ohne Umriss der Maske.
            assert!(g.lines.iter().flatten().any(|p| near(p) < 13.0));
            image.paint(&[spot, spot + pt(8.0, 0.0)], 12.0, Brush::Restore);
            assert!(image.mask.is_none());
        }
    }

    #[test]
    fn abstand_folgt_dem_stift_nur_wenn_gewuenscht() {
        let picture = Picture {
            width: 4,
            height: 4,
            rgb: vec![[0; 3]; 16],
        };
        let sheet = Rect::new(0.0, 0.0, 100.0, 100.0);
        let mut p = Project::default();
        let l = Layer::from_image(1, String::new(), 1, picture, sheet);
        p.layers.push(l);
        assert!(!p.fit_pens());
        let spacing = |p: &Project| match p.layers[0].image.as_ref().unwrap().method {
            Method::Sketch(s) => s.spacing,
            _ => 0.0,
        };
        p.pens[0].width = 1.0;
        assert!(p.fit_pens());
        assert_eq!(spacing(&p), 1.2);
        p.layers[0].image.as_mut().unwrap().fit = false;
        p.pens[0].width = 0.3;
        assert!(!p.fit_pens());
        assert_eq!(spacing(&p), 1.2);
    }

    #[test]
    fn effekte_auf_text() {
        let text = Text {
            text: "Hallo".into(),
            ..Text::default()
        };
        let mut l = Layer::from_text(1, 1, text, pt(50.0, 60.0));
        let (plain, before) = (l.lines.clone(), l.placed_bounds().unwrap());
        l.effects.frame = true;
        l.effects.dash = 2.0;
        l.placement.scale = pt(2.0, 2.0);
        assert!(l.fit_pen(0.5) && !l.fit_pen(0.5));
        assert!(l.lines.len() > 2 * plain.len());
        // Der Rahmen steht 3 mm um den doppelt so großen Text, egal wie groß der ist.
        let b = l.placed_bounds().unwrap();
        assert!((b.width() - 2.0 * before.width() - 6.0).abs() < 1e-6);
        let drawn = bounds(&l.placed()).unwrap();
        assert!((drawn.width() - b.width()).abs() < 1e-6);
        // Anderer Text, dieselben Effekte
        if let Some(t) = &mut l.text {
            t.text = "Hallo Welt".into();
        }
        l.rebuild_text();
        assert!(l.fit_pen(0.5));
        assert!(l.placed_bounds().unwrap().width() > b.width());
        l.effects = Effects::default();
        assert!(l.fit_pen(0.5));
        assert_eq!(bounds(&l.lines), bounds(l.origin()));
    }

    #[test]
    fn zwei_verfahren_teilen_sich_das_bild() {
        let picture = Picture {
            width: 80,
            height: 60,
            rgb: vec![[90; 3]; 80 * 60],
        };
        let sheet = Rect::new(0.0, 0.0, 160.0, 120.0);
        let one = Method::Dots(dots::Params {
            connect: true,
            light: 0.1,
            line: 0.5,
            ..Default::default()
        });
        let points = Method::Dots(dots::Params::default());
        let hatch = Method::Hatch(hatch::Params::default());
        for (a, b) in [(hatch, one), (one, hatch), (points, hatch), (hatch, hatch)] {
            let mut l = Layer::from_image(1, String::new(), 1, picture.clone(), sheet);
            let image = l.image.as_mut().unwrap();
            image.adjust = Adjust::default();
            image.method = a;
            image.add_second();
            let alone = image.generate(&Control::default()).unwrap().lines.len();
            assert!(alone > 0);
            // Rechts der Mitte gilt das zweite Verfahren.
            let across: Vec<Point> = (-6..=6).map(|k| pt(45.0, f64::from(k) * 10.0)).collect();
            image.paint(&across, 45.0, Brush::Second);
            let s = image.second.as_mut().unwrap();
            s.method = b;
            let count = |image: &ImageSource, right: bool| {
                let lines = image.generate(&Control::default()).unwrap().lines;
                let dots = lines.iter().flat_map(|l| {
                    let steps = l.windows(2).flat_map(|w| {
                        let n = w[0].dist(w[1]).ceil().max(1.0);
                        (0..n as usize).map(move |k| w[0] + (w[1] - w[0]) * (k as f64 / n))
                    });
                    steps.chain(l.last().copied())
                });
                let all = dots.collect::<Vec<_>>().into_iter();
                let inside = all.filter(|p| p.y.abs() < 40.0 && p.x.abs() > 8.0);
                inside.filter(|p| (p.x > 0.0) == right).count()
            };
            assert!(count(image, false) > 20 && count(image, true) > 20);
            // Nur noch der linke Teil, wenn rechts ausgeblendet ist
            image.paint(&across, 45.0, Brush::Hide);
            assert!(count(image, false) > 20);
            assert_eq!(count(image, true), 0);
            image.swap_methods();
            assert_eq!(image.method, b);
        }
    }

    #[test]
    fn stift_aus_der_bibliothek() {
        let mine = Pen {
            id: 7,
            name: "Feder".into(),
            color: [1, 2, 3],
            width: 0.2,
            press: Some(0.4),
            offset: pt(0.1, 0.2),
            ..Pen::default()
        };
        let pen = Pen::default().with(&mine.kind());
        assert_eq!(pen, Pen { id: 1, ..mine });
        let plain = PenKind {
            color: None,
            width: 0.3,
            ..pen.kind()
        };
        let other = Pen::default().with(&plain);
        assert_eq!((other.name.as_str(), other.width), ("Black", 0.3));
    }

    #[test]
    fn gruppen_kopieren() {
        let mut p = Project::default();
        for id in 1..=3 {
            let line = vec![vec![pt(0.0, 0.0), pt(1.0, 1.0)]];
            p.layers.push(Layer::from_lines(id, "a".into(), 1, line));
        }
        p.set_group(&[1, 2], true);
        assert_eq!(p.duplicate(&[1, 2, 3]), [4, 5, 6]);
        let g: Vec<_> = p.layers.iter().map(|l| l.group).collect();
        assert_eq!(g, [Some(1), Some(1), None, Some(2), Some(2), None]);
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
