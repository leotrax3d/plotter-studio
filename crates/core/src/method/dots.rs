//! Punkte, dichter wo es dunkel ist (gewichtete Voronoi-Verteilung).

use super::{Cancelled, Control, Field, Random};
use crate::geom::{Point, Polyline, pt};
use crate::optimize::{Ends, WORK, order};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    pub count: u32,
    /// Durchläufe, die die Punkte gleichmäßiger verteilen
    pub rounds: u32,
    /// Durchmesser gezeichneter Kreise, 0 tupft nur
    pub size: f64,
    /// Alle Punkte zu einer Linie verbinden
    pub connect: bool,
    pub seed: u32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            count: 3000,
            rounds: 25,
            size: 0.0,
            connect: false,
            seed: 1,
        }
    }
}

/// Verteilt Punkte nach Helligkeit. `share` ist der Anteil am ganzen Fortschritt.
pub(crate) fn scatter(
    count: usize,
    rounds: u32,
    seed: u32,
    f: &Field,
    ctl: &Control,
    share: f32,
) -> Result<Vec<Point>, Cancelled> {
    let size = f.size();
    // Rechenraster: fein genug für die Punktzahl, unabhängig von der Bildgröße
    let step = (size.x * size.y / (count as f64 * 24.0).max(120_000.0)).sqrt();
    let (nx, ny) = ((size.x / step) as usize + 1, (size.y / step) as usize + 1);
    let half = size * 0.5;
    let samples: Vec<(Point, f64)> = (0..nx * ny)
        .map(|i| {
            let x = ((i % nx) as f64 + 0.5) * step - half.x;
            let y = ((i / nx) as f64 + 0.5) * step - half.y;
            (pt(x, y), 1.0 - f64::from(f.brightness(pt(x, y))))
        })
        .filter(|s| s.1 > 0.01)
        .collect();
    if samples.is_empty() {
        return Ok(Vec::new());
    }

    let mut sum = 0.0;
    let cumulative: Vec<f64> = samples
        .iter()
        .map(|s| {
            sum += s.1;
            sum
        })
        .collect();
    let mut random = Random::new(seed);
    let mut points: Vec<Point> = (0..count)
        .map(|_| {
            let r = random.next() * sum;
            let i = cumulative.partition_point(|&c| c < r);
            let jitter = pt(random.next() - 0.5, random.next() - 0.5) * step;
            samples[i.min(samples.len() - 1)].0 + jitter
        })
        .collect();

    for round in 0..rounds {
        ctl.check()?;
        ctl.set_progress(share * round as f32 / rounds as f32);
        let grid = Ends::from_points(points.clone());
        let nearest: Vec<usize> = samples
            .par_iter()
            .map(|s| grid.nearest(s.0, f64::INFINITY).unwrap_or(0))
            .collect();
        let mut mass = vec![(pt(0.0, 0.0), 0.0); points.len()];
        for (&i, (q, w)) in nearest.iter().zip(&samples) {
            mass[i].0 = mass[i].0 + *q * *w;
            mass[i].1 += w;
        }
        for (point, (q, w)) in points.iter_mut().zip(mass) {
            if w > 0.0 {
                *point = q * (1.0 / w);
            }
        }
    }
    for q in &mut points {
        *q = pt(q.x.clamp(-half.x, half.x), q.y.clamp(-half.y, half.y));
    }
    Ok(points)
}

pub fn run(p: &Params, f: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    let count = p.count.clamp(1, 100_000) as usize;
    let share = if p.connect { 0.5 } else { 1.0 };
    let points = scatter(count, p.rounds, p.seed, f, ctl, share)?;
    if points.is_empty() {
        return Ok(Vec::new());
    }
    let half = f.size() * 0.5;
    if p.connect {
        let dots = points.into_iter().map(|q| vec![q]).collect();
        // Großzügige Grenze: Meist ist die Suche vorher fertig und das Ergebnis wiederholbar.
        let line = order(dots, pt(-half.x, -half.y), 4 * WORK, ctl)?;
        return Ok(vec![line.concat()]);
    }
    if p.size <= 0.0 {
        return Ok(points.into_iter().map(|q| vec![q]).collect());
    }
    let r = p.size / 2.0;
    let corners = (8.0 + p.size * 6.0).min(48.0) as usize;
    let circle = |q: Point| {
        let at = |k: usize| {
            let a = std::f64::consts::TAU * (k % corners) as f64 / corners as f64;
            q + pt(a.cos(), a.sin()) * r
        };
        (0..=corners).map(at).collect()
    };
    Ok(points.into_iter().map(circle).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::Gray;

    #[test]
    fn dichte_folgt_der_helligkeit() {
        let gray = Gray::new(100, 100, |x, _| match x {
            0..40 => 0.0,
            40..60 => 1.0,
            _ => 0.75,
        });
        let f = Field {
            gray: &gray,
            mm_per_px: 1.0,
        };
        let p = Params {
            count: 1000,
            ..Params::default()
        };
        let dots = run(&p, &f, &Control::default()).unwrap();
        assert_eq!(dots.len(), 1000);
        let left = dots.iter().filter(|d| d[0].x < -10.0).count();
        assert!((760..840).contains(&left), "{left}");
        assert!(!dots.iter().any(|d| d[0].x.abs() < 8.0));
        assert_eq!(dots, run(&p, &f, &Control::default()).unwrap());

        let one = Params { connect: true, ..p };
        let line = run(&one, &f, &Control::default()).unwrap();
        assert_eq!((line.len(), line[0].len()), (1, 1000));
    }
}
