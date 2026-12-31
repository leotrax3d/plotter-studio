//! Raster wie im Zeitungsdruck: Formen auf einem Gitter, dunkel heißt groß.

use super::dots::{Scatter, scatter};
use super::{Cancelled, Control, Field, Random};
use crate::geom::{Point, Polyline, Rect, pt};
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
    /// Frei verteilt und gedreht statt auf einem Gitter: dunkel heißt klein und dicht
    pub free: bool,
    pub density: f64,
    pub light: f64,
    pub seed: u32,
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
            free: false,
            density: 1.0,
            light: 0.0,
            seed: 1,
        }
    }
}

pub fn run(p: &Params, f: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    if p.free {
        return free(p, f, ctl);
    }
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

/// Jede Form so groß wie der Platz um ihren Punkt
fn free(p: &Params, f: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    // Umfang, wenn der nächste Nachbar 1 mm entfernt ist
    let around = match p.shape {
        Shape::Circle => TAU / 2.0,
        Shape::Square => 2.83,
        Shape::Triangle => 2.6,
        Shape::Cross => 2.0,
    };
    let mut s = Scatter {
        count: 0,
        rounds: 20,
        seed: p.seed,
        light: p.light,
        square: true,
    };
    // Enger als eine Strichbreite geht der Tonwert nicht mehr auf, dort wird es schwarz.
    s.fit(f, p.line, around * p.size.max(0.2), p.density);
    let points = scatter(&s, f, ctl, 0.9)?;
    let half = f.size() * 0.5;
    let near = neighbours(&points);
    let mut random = Random::new(p.seed);
    let mut lines = Vec::new();
    for (i, (&q, d)) in points.iter().zip(near).enumerate() {
        if i % 1024 == 0 {
            ctl.check()?;
        }
        let (s, c) = (random.next() * TAU).sin_cos();
        let border = (half.x - q.x.abs()).min(half.y - q.y.abs());
        let mut r = (d / 2.0 * p.size).min(border).min(10.0);
        while r > 0.05 {
            let turn = |v: Point| q + pt(v.x * c - v.y * s, v.x * s + v.y * c);
            shape(p.shape, r, turn, &mut lines);
            r -= p.line.max(0.1);
            if !p.fill || p.shape == Shape::Cross {
                break;
            }
        }
    }
    Ok(lines)
}

/// Mittlerer Abstand zu den nächsten Nachbarn
fn neighbours(points: &[Point]) -> Vec<f64> {
    let Some(b) = Rect::around(points.iter().copied()).filter(|_| points.len() > 4) else {
        return vec![2.0; points.len()];
    };
    let all = super::tour::neighbours(points, &b);
    let mean = |(i, n): (usize, &Vec<u32>)| {
        let near = n
            .iter()
            .take(4)
            .map(|&k| points[k as usize].dist(points[i]));
        near.sum::<f64>() / n.len().clamp(1, 4) as f64
    };
    all.iter().enumerate().map(mean).collect()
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
