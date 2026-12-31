//! Punkte, dichter wo es dunkel ist (gewichtete Voronoi-Verteilung).

use super::{
    Cancelled, Control, Field, Random,
    tour::{hilbert, tour},
};
use crate::geom::{Point, Polyline, Rect, pt};
use crate::optimize::Ends;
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
    /// Strichbreite, aus der sich die Zahl der Punkte einer Linie ergibt, 0 nimmt `count`
    pub line: f64,
    pub density: f64,
    /// So dunkel gilt Weiß, damit auch dort Linien entstehen
    pub light: f64,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            count: 3000,
            rounds: 25,
            size: 0.0,
            connect: false,
            seed: 1,
            line: 0.0,
            density: 1.0,
            light: 0.0,
        }
    }
}

/// Wie Punkte verteilt werden
pub(crate) struct Scatter {
    pub count: usize,
    pub rounds: u32,
    pub seed: u32,
    /// Weiß gilt mindestens als so dunkel
    pub light: f64,
    /// Linien werden mit der Wurzel der Punktdichte dichter. Damit der Tonwert stimmt,
    /// muss die Punktdichte deshalb mit dem Quadrat der Dunkelheit wachsen.
    pub square: bool,
}

/// Höchstzahl der Punkte, wenn sie sich aus der Strichbreite ergibt
const MOST: f64 = 120_000.0;

impl Scatter {
    /// Heller als Weiß heißt ausgeblendet, dort hilft auch `light` nicht.
    fn weight(&self, dark: f64) -> f64 {
        if dark < 0.0 {
            return 0.0;
        }
        let d = dark.max(self.light);
        match self.square {
            _ if d < 0.02 => 0.0,
            true => d * d,
            false => d,
        }
    }

    /// Zahl der Punkte, mit der Linien der Breite `line` den Tonwert treffen. `ink` ist die
    /// Linienlänge je Punkt bei einem Punkt je mm².
    pub fn fit(&mut self, f: &Field, line: f64, ink: f64, density: f64) {
        let size = f.size();
        let step = (size.x * size.y / 40_000.0).sqrt();
        let (nx, ny) = ((size.x / step) as usize + 1, (size.y / step) as usize + 1);
        let sum: f64 = (0..nx * ny)
            .map(|i| {
                let x = ((i % nx) as f64 + 0.5) * step - size.x / 2.0;
                let y = ((i / nx) as f64 + 0.5) * step - size.y / 2.0;
                self.weight(f.darkness(pt(x, y)))
            })
            .sum();
        let count = sum * step * step * (density / (ink * line.max(0.05))).powi(2);
        self.count = count.clamp(3.0, MOST) as usize;
    }
}

/// Verteilt Punkte nach Helligkeit. `share` ist der Anteil am ganzen Fortschritt.
pub(crate) fn scatter(
    s: &Scatter,
    f: &Field,
    ctl: &Control,
    share: f32,
) -> Result<Vec<Point>, Cancelled> {
    let size = f.size();
    let count = s.count.max(1);
    // Rechenraster: fein genug für die Punktzahl, unabhängig von der Bildgröße
    let step = (size.x * size.y / (count as f64 * 24.0).max(120_000.0)).sqrt();
    let (nx, ny) = ((size.x / step) as usize + 1, (size.y / step) as usize + 1);
    let half = size * 0.5;
    let mut samples: Vec<(Point, f64)> = (0..nx * ny)
        .map(|i| {
            let x = ((i % nx) as f64 + 0.5) * step - half.x;
            let y = ((i / nx) as f64 + 0.5) * step - half.y;
            (pt(x, y), s.weight(f.darkness(pt(x, y))))
        })
        .filter(|(q, w)| *w > 0.0 && q.x <= half.x && q.y <= half.y)
        .collect();
    if samples.is_empty() {
        return Ok(Vec::new());
    }

    // Entlang einer flächenfüllenden Kurve in gleichen Portionen verteilt, sitzt überall schon
    // die richtige Menge. Rein zufällig blieben Flecken, die kein Durchlauf mehr ausgleicht.
    let area = Rect {
        min: half * -1.0,
        max: half,
    };
    samples.par_sort_by_cached_key(|s| hilbert(s.0, &area));

    let mut sum = 0.0;
    let cumulative: Vec<f64> = samples
        .iter()
        .map(|s| {
            sum += s.1;
            sum
        })
        .collect();
    let mut random = Random::new(s.seed);
    let mut points: Vec<Point> = (0..count)
        .map(|i| {
            let r = (i as f64 + random.next()) / count as f64 * sum;
            let i = cumulative.partition_point(|&c| c < r);
            let jitter = pt(random.next() - 0.5, random.next() - 0.5) * step;
            samples[i.min(samples.len() - 1)].0 + jitter
        })
        .collect();

    for round in 0..s.rounds {
        ctl.check()?;
        ctl.set_progress(share * round as f32 / s.rounds as f32);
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
    let mut s = Scatter {
        count: p.count.clamp(1, 100_000) as usize,
        rounds: p.rounds,
        seed: p.seed,
        light: p.light,
        square: p.connect,
    };
    if p.connect && p.line > 0.0 {
        s.fit(f, p.line, 1.0, p.density);
    }
    let share = if p.connect { 0.5 } else { 1.0 };
    let points = scatter(&s, f, ctl, share)?;
    if points.is_empty() {
        return Ok(Vec::new());
    }
    if p.connect {
        return Ok(vec![tour(points, ctl, share)?]);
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
