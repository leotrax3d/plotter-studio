//! Das Dokument: Papier, Stifte, Ebenen.

use crate::geom::{Placement, Point, Polyline, Rect, bounds, pt};
use crate::profile::Profile;
use serde::{Deserialize, Serialize};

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
}

impl Layer {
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
        }
    }

    pub fn placed(&self) -> Vec<Polyline> {
        self.lines
            .iter()
            .map(|l| l.iter().map(|&p| self.placement.apply(p)).collect())
            .collect()
    }

    pub fn placed_bounds(&self) -> Option<Rect> {
        Rect::around(
            self.lines
                .iter()
                .flatten()
                .map(|&p| self.placement.apply(p)),
        )
    }

    /// Größe ohne Drehung.
    pub fn size(&self) -> Point {
        bounds(&self.lines).map_or(pt(0.0, 0.0), |b| {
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
