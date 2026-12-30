//! Punkte, Linienzüge, Rechtecke und Platzierung.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(from = "[f64; 2]", into = "[f64; 2]")]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl From<[f64; 2]> for Point {
    fn from([x, y]: [f64; 2]) -> Self {
        Self { x, y }
    }
}

impl From<Point> for [f64; 2] {
    fn from(p: Point) -> Self {
        [p.x, p.y]
    }
}

pub const fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

impl std::ops::Add for Point {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        pt(self.x + o.x, self.y + o.y)
    }
}

impl std::ops::Sub for Point {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        pt(self.x - o.x, self.y - o.y)
    }
}

impl std::ops::Mul<f64> for Point {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        pt(self.x * k, self.y * k)
    }
}

impl Point {
    pub fn dist(self, o: Self) -> f64 {
        (self - o).len()
    }
    pub fn len(self) -> f64 {
        self.x.hypot(self.y)
    }
    pub fn dot(self, o: Self) -> f64 {
        self.x * o.x + self.y * o.y
    }
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// Ein Strich ohne Absetzen. Ein einzelner Punkt ist ein Tupfer.
pub type Polyline = Vec<Point>;

pub fn length(line: &[Point]) -> f64 {
    line.windows(2).map(|w| w[0].dist(w[1])).sum()
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub min: Point,
    pub max: Point,
}

impl Rect {
    pub const fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Self {
        Self {
            min: pt(x0, y0),
            max: pt(x1, y1),
        }
    }
    pub fn width(&self) -> f64 {
        self.max.x - self.min.x
    }
    pub fn height(&self) -> f64 {
        self.max.y - self.min.y
    }
    pub fn center(&self) -> Point {
        (self.min + self.max) * 0.5
    }
    pub fn contains(&self, p: Point, eps: f64) -> bool {
        p.x >= self.min.x - eps
            && p.x <= self.max.x + eps
            && p.y >= self.min.y - eps
            && p.y <= self.max.y + eps
    }
    pub fn contains_rect(&self, r: &Rect, eps: f64) -> bool {
        self.contains(r.min, eps) && self.contains(r.max, eps)
    }
    pub fn union(&self, o: &Rect) -> Rect {
        Rect::new(
            self.min.x.min(o.min.x),
            self.min.y.min(o.min.y),
            self.max.x.max(o.max.x),
            self.max.y.max(o.max.y),
        )
    }
    /// Umschließendes Rechteck aller Punkte, `None` ohne Punkte.
    pub fn around(points: impl IntoIterator<Item = Point>) -> Option<Rect> {
        points.into_iter().fold(None, |acc: Option<Rect>, p| {
            let r = Rect { min: p, max: p };
            Some(acc.map_or(r, |a| a.union(&r)))
        })
    }
}

pub fn bounds(lines: &[Polyline]) -> Option<Rect> {
    Rect::around(lines.iter().flatten().copied())
}

/// Lage eines Objekts: erst skalieren, dann drehen, dann an `center` setzen.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub center: Point,
    pub scale: Point,
    /// Grad, gegen den Uhrzeigersinn
    pub rotation: f64,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            center: pt(0.0, 0.0),
            scale: pt(1.0, 1.0),
            rotation: 0.0,
        }
    }
}

impl Placement {
    /// Umkehrung von [`Self::apply`]
    pub fn invert(&self, p: Point) -> Point {
        let (s, c) = self.rotation.to_radians().sin_cos();
        let q = p - self.center;
        let safe = |v: f64| if v.abs() < 1e-9 { 1e-9 } else { v };
        pt(
            (q.x * c + q.y * s) / safe(self.scale.x),
            (q.y * c - q.x * s) / safe(self.scale.y),
        )
    }
    pub fn apply(&self, p: Point) -> Point {
        let (s, c) = self.rotation.to_radians().sin_cos();
        let q = pt(p.x * self.scale.x, p.y * self.scale.y);
        pt(q.x * c - q.y * s, q.x * s + q.y * c) + self.center
    }
}
