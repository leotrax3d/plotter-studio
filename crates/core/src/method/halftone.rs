//! Raster wie im Zeitungsdruck: Formen auf einem Gitter, dunkel heißt groß.

use super::{Cancelled, Control, Field};
use crate::geom::{Point, Polyline, pt};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Shape {
    #[default]
    Circle,
    Square,
    Triangle,
    Cross,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    pub spacing: f64,
    pub angle: f64,
    pub shape: Shape,
    /// Größe bei Schwarz als Anteil des Rasters
    pub size: f64,
    pub fill: bool,
    /// Strichabstand beim Füllen
    pub line: f64,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            spacing: 2.5,
            angle: 45.0,
            shape: Shape::default(),
            size: 0.95,
            fill: false,
            line: 0.5,
        }
    }
}

pub fn run(p: &Params, f: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    let spacing = p.spacing.max(0.3);
    let half = f.size() * 0.5;
    let n = (half.len() / spacing).ceil() as i32;
    let (s, c) = p.angle.to_radians().sin_cos();
    let turn = |q: Point| pt(q.x * c - q.y * s, q.x * s + q.y * c);
    let rows: Result<Vec<Vec<Polyline>>, Cancelled> = (-n..=n)
        .into_par_iter()
        .map(|j| {
            ctl.check()?;
            let mut lines = Vec::new();
            for i in -n..=n {
                // Jede zweite Zeile rückwärts, das spart Leerwege.
                let i = if j % 2 == 0 { i } else { -i };
                let at = turn(pt(f64::from(i), f64::from(j)) * spacing);
                let border = (half.x - at.x.abs()).min(half.y - at.y.abs());
                if border <= 0.0 {
                    continue;
                }
                let dark = f.mean_darkness(at, spacing);
                let r = (spacing / 2.0 * p.size * dark.sqrt()).min(border);
                if dark < 0.03 || r < 0.05 {
                    continue;
                }
                let mut r = r;
                loop {
                    shape(p.shape, r, |q| at + turn(q), &mut lines);
                    r -= p.line.max(0.1);
                    if !p.fill || p.shape == Shape::Cross || r < 0.05 {
                        break;
                    }
                }
            }
            Ok(lines)
        })
        .collect();
    Ok(rows?.concat())
}

fn shape(kind: Shape, r: f64, at: impl Fn(Point) -> Point, out: &mut Vec<Polyline>) {
    let ring = |corners: usize, start: f64, r: f64| -> Polyline {
        let corner = |k: usize| {
            let a = start + TAU * (k % corners) as f64 / corners as f64;
            at(pt(a.cos(), a.sin()) * r)
        };
        (0..=corners).map(corner).collect()
    };
    match kind {
        Shape::Circle => out.push(ring((8.0 + r * 12.0).min(48.0) as usize, 0.0, r)),
        Shape::Square => out.push(ring(4, TAU / 8.0, r)),
        Shape::Triangle => out.push(ring(3, TAU / 4.0, r)),
        Shape::Cross => {
            out.push(vec![at(pt(-r, 0.0)), at(pt(r, 0.0))]);
            out.push(vec![at(pt(0.0, -r)), at(pt(0.0, r))]);
        }
    }
}
