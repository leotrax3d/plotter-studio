//! Quadrate, die sich in dunklen Bereichen immer weiter teilen: als Mosaik oder als
//! durchgehende Hilbertkurve.

use super::{Cancelled, Control, Field};
use crate::geom::{Point, Polyline, pt};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Style {
    #[default]
    Curve,
    Squares,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    pub style: Style,
    /// Kleinstes Quadrat, mm
    pub spacing: f64,
    /// So oft darf es sich verdoppeln
    pub levels: u32,
    pub skip_white: bool,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            style: Style::default(),
            spacing: 1.0,
            levels: 4,
            skip_white: true,
        }
    }
}

struct Walk<'a> {
    p: &'a Params,
    f: &'a Field<'a>,
    ctl: &'a Control,
    half: Point,
    line: Polyline,
    lines: Vec<Polyline>,
}

pub fn run(p: &Params, f: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    let size = f.size();
    let mut side = p.spacing.max(0.2);
    while side < size.x.max(size.y) {
        side *= 2.0;
    }
    let mut w = Walk {
        p,
        f,
        ctl,
        half: size * 0.5,
        line: Vec::new(),
        lines: Vec::new(),
    };
    w.visit(pt(-side / 2.0, -side / 2.0), pt(side, 0.0), pt(0.0, side))?;
    w.lift();
    Ok(w.lines)
}

impl Walk<'_> {
    /// Hilbertkurve über das Quadrat an der Ecke `o` mit den Kanten `a` und `b`
    fn visit(&mut self, o: Point, a: Point, b: Point) -> Result<(), Cancelled> {
        let side = a.len();
        let mid = o + (a + b) * 0.5;
        let reach = pt(side / 2.0, side / 2.0);
        if mid.x.abs() - reach.x >= self.half.x || mid.y.abs() - reach.y >= self.half.y {
            self.lift();
            return Ok(());
        }
        let least = self.p.spacing.max(0.2);
        let coarse = least * 2f64.powi(self.p.levels.min(8) as i32);
        let dark = self.f.mean_darkness(mid, side);
        // Der Abstand soll umgekehrt zur Dunkelheit wachsen.
        let split = side > least * 1.01 && (side > coarse * 1.01 || side * dark > least);
        if split {
            self.ctl.check()?;
            let (a, b) = (a * 0.5, b * 0.5);
            self.visit(o, b, a)?;
            self.visit(o + a, a, b)?;
            self.visit(o + a + b, a, b)?;
            return self.visit(o + a + b * 2.0, b * -1.0, a * -1.0);
        }
        let inside = mid.x.abs() <= self.half.x && mid.y.abs() <= self.half.y;
        if (self.p.skip_white && dark < 0.03) || !inside {
            self.lift();
            return Ok(());
        }
        match self.p.style {
            Style::Curve => self.line.push(mid),
            Style::Squares => {
                // Etwas kleiner, damit keine Kante doppelt gezeichnet wird
                let r = (side - least * 0.3) / 2.0;
                let corner = |x: f64, y: f64| {
                    let q = mid + pt(x, y) * r;
                    let h = self.half;
                    pt(q.x.clamp(-h.x, h.x), q.y.clamp(-h.y, h.y))
                };
                let ring = [
                    (-1.0, -1.0),
                    (1.0, -1.0),
                    (1.0, 1.0),
                    (-1.0, 1.0),
                    (-1.0, -1.0),
                ];
                self.lines.push(ring.map(|(x, y)| corner(x, y)).to_vec());
            }
        }
        Ok(())
    }

    fn lift(&mut self) {
        let line = std::mem::take(&mut self.line);
        if line.len() > 1 {
            self.lines.push(line);
        }
    }
}
