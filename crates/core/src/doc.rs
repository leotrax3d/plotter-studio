//! Das Dokument: Papier, Stifte, Ebenen.

use crate::geom::{Placement, Point, Polyline, Rect, bounds, pt};
use crate::method::{Cancelled, Control, Field, Method, run};
use crate::profile::Profile;
use crate::raster::{Adjust, Gray, Picture, output_size, process};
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
    pub lines: Vec<Polyline>,
    /// Bild, aus dem die Linien entstehen
    #[serde(default)]
    pub image: Option<ImageSource>,
}

/// Ein Bild samt Bearbeitung und Verfahren. Daraus werden die Linien berechnet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageSource {
    #[serde(with = "shared")]
    pub picture: Arc<Picture>,
    pub adjust: Adjust,
    pub method: Method,
    /// Maßstab. Strichabstände bleiben beim Skalieren gleich, deshalb steckt die Größe hier.
    pub mm_per_px: f64,
}

mod shared {
    use super::{Arc, Picture};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(p: &Arc<Picture>, s: S) -> Result<S::Ok, S::Error> {
        p.as_ref().serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<Picture>, D::Error> {
        Picture::deserialize(d).map(Arc::new)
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
        let p = process(&self.picture, &self.adjust);
        let field = Field {
            gray: &p.gray,
            mm_per_px: self.mm_per_px,
        };
        let lines = run(&self.method, &field, ctl)?;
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
    }
}

impl Layer {
    /// Bildebene ohne Linien. Die werden im Hintergrund berechnet.
    pub fn from_image(id: u32, name: String, pen: u32, picture: Picture, target: Rect) -> Self {
        let (w, h) = (picture.width as f64, picture.height as f64);
        let mm_per_px = (target.width() / w).min(target.height() / h);
        let mut layer = Self::from_lines(id, name, pen, Vec::new());
        layer.placement.center = target.center();
        layer.image = Some(ImageSource {
            picture: Arc::new(picture),
            adjust: Adjust::default(),
            method: Method::default(),
            mm_per_px,
        });
        layer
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
        for p in self.lines.iter_mut().flatten() {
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
            lines,
            image: None,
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
}

impl Default for Project {
    fn default() -> Self {
        Self {
            profile: Profile::default(),
            paper: Paper::default(),
            pens: vec![Pen::default()],
            layers: Vec::new(),
        }
    }
}

impl Project {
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
