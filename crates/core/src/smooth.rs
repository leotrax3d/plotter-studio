//! Linienglättung gegen Treppen aus grob aufgelösten Bildern.

use crate::geom::{Point, Polyline, length};
use crate::method::simplify;
use crate::raster::Gray;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub on: bool,
    /// Reichweite in Bildpunkten. So passt sie sich Auflösung und Größe an.
    pub strength: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            on: true,
            strength: 1.5,
        }
    }
}

/// Punkte je Reichweite beim Neuabtasten
const DENSITY: f64 = 3.0;

/// Rechnet ein grobes Bild feiner und verschleift die Kanten der Bildpunkte.
/// Liefert auch die neue Größe eines Bildpunkts.
pub fn refine(g: &Gray, mm_per_px: f64) -> Option<(Gray, f64)> {
    let most = 2400 / g.width.max(g.height).max(1);
    let n = ((mm_per_px / 0.25).ceil() as usize).min(most);
    if n < 2 {
        return None;
    }
    let mut fine = Gray::new(g.width * n, g.height * n, |x, y| g.at(x / n, y / n));
    fine.blur((n as f32 * 0.5 - 0.5).max(1.0) / 0.6);
    Some((fine, mm_per_px / n as f64))
}

/// Glättet eine Linie. `reach` in mm. Enden und deutliche Ecken bleiben, wo sie sind.
pub fn smooth(line: &[Point], reach: f64) -> Polyline {
    let total = length(line);
    let reach = reach.min(total / 12.0);
    if line.len() < 3 || reach < 1e-3 {
        return line.to_vec();
    }
    let closed = line.first() == line.last();
    let mut points = resample(line, reach / DENSITY);
    let mut pins = corners(&points, closed);
    if closed {
        // So liegt die Naht in einer Ecke, oder es gibt gar keine Ecke.
        points.pop();
        let Some(&first) = pins.first() else {
            return finish(ring(&points));
        };
        points.rotate_left(first);
        points.push(points[0]);
        for p in &mut pins {
            *p -= first;
        }
    }
    let last = points.len() - 1;
    pins.extend([0, last]);
    pins.sort_unstable();
    pins.dedup();
    let mut out = vec![points[0]];
    for w in pins.windows(2) {
        out.extend(relax(&points[w[0]..=w[1]]).into_iter().skip(1));
    }
    finish(out)
}

fn finish(line: Polyline) -> Polyline {
    simplify(&line, 0.02)
}

fn resample(line: &[Point], step: f64) -> Polyline {
    let total = length(line);
    let n = ((total / step).ceil() as usize).clamp(8, 200_000);
    let step = total / n as f64;
    let mut out = Vec::with_capacity(n + 1);
    out.push(line[0]);
    let mut walked = 0.0;
    for w in line.windows(2) {
        let d = w[0].dist(w[1]);
        while out.len() < n && out.len() as f64 * step <= walked + d {
            let t = (out.len() as f64 * step - walked) / d;
            out.push(w[0] + (w[1] - w[0]) * t);
        }
        walked += d;
    }
    out.push(line[line.len() - 1]);
    out
}

/// Stellen, an denen die Linie auch aus der Ferne betrachtet scharf abknickt.
fn corners(p: &[Point], closed: bool) -> Vec<usize> {
    const ARM: usize = (4.0 * DENSITY) as usize;
    // Bei geschlossenen Linien ist der letzte Punkt gleich dem ersten.
    let n = if closed { p.len() - 1 } else { p.len() };
    if n <= 2 * ARM {
        return Vec::new();
    }
    let turn = |i: usize| {
        if !closed && (i < ARM || i + ARM >= n) {
            return 1.0;
        }
        let (a, b) = (p[i] - p[(i + n - ARM) % n], p[(i + ARM) % n] - p[i]);
        a.dot(b) / (a.len() * b.len()).max(1e-12)
    };
    let cos: Vec<f64> = (0..n).map(turn).collect();
    (0..n)
        .filter(|&i| {
            // Mehr als etwa 65 Grad, und der schärfste Knick der Umgebung
            cos[i] < 0.42
                && (1..=ARM).all(|k| cos[i] < cos[(i + n - k) % n] && cos[i] <= cos[(i + k) % n])
        })
        .collect()
}

/// Wie oft gemittelt wird, damit die Streuung einer Reichweite entspricht
const PASSES: usize = (2.0 * DENSITY * DENSITY) as usize;

/// Glättet doppelt und rechnet das Schrumpfen heraus, das eine einfache Glättung hätte.
fn unshrunk(p: &[Point], blur: impl Fn(&mut Vec<Point>)) -> Polyline {
    let mut once = p.to_vec();
    blur(&mut once);
    let mut twice = once.clone();
    blur(&mut twice);
    let pairs = once.iter().zip(&twice);
    pairs.map(|(a, b)| *a * 2.0 - *b).collect()
}

fn relax(p: &[Point]) -> Polyline {
    if p.len() < 3 {
        return p.to_vec();
    }
    unshrunk(p, |p| {
        for _ in 0..PASSES {
            let mut before = p[0];
            for i in 1..p.len() - 1 {
                let here = p[i];
                p[i] = (before + here * 2.0 + p[i + 1]) * 0.25;
                before = here;
            }
        }
    })
}

fn ring(p: &[Point]) -> Polyline {
    let mut out = unshrunk(p, |p| {
        let n = p.len();
        for _ in 0..PASSES {
            let first = p[0];
            let mut before = p[n - 1];
            for i in 0..n {
                let here = p[i];
                let after = if i + 1 == n { first } else { p[i + 1] };
                p[i] = (before + here * 2.0 + after) * 0.25;
                before = here;
            }
        }
    });
    out.push(out[0]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::pt;

    /// Weg über die Kanten der Bildpunkte, so grob wie möglich
    fn stairs(f: impl Fn(f64) -> Point, n: usize) -> Polyline {
        let mut out: Polyline = Vec::new();
        for i in 0..=n {
            let q = f(i as f64 / n as f64);
            let q = pt(q.x.round(), q.y.round());
            let Some(&last) = out.last() else {
                out.push(q);
                continue;
            };
            if q != last {
                if q.x != last.x && q.y != last.y {
                    out.push(pt(q.x, last.y));
                }
                out.push(q);
            }
        }
        out
    }

    /// Schärfster Knick in Grad
    fn sharpest(l: &[Point]) -> f64 {
        l.windows(3)
            .map(|w| {
                let (a, b) = (w[1] - w[0], w[2] - w[1]);
                let c = a.dot(b) / (a.len() * b.len());
                c.clamp(-1.0, 1.0).acos().to_degrees()
            })
            .fold(0.0, f64::max)
    }

    #[test]
    fn treppe_wird_kreis() {
        let circle = |t: f64| {
            let (s, c) = (t * std::f64::consts::TAU).sin_cos();
            pt(20.0 * c, 20.0 * s)
        };
        let raw = stairs(circle, 4000);
        assert!(sharpest(&raw) > 89.0);
        let l = smooth(&raw, 1.5);
        assert_eq!(l.first(), l.last());
        assert!(sharpest(&l) < 25.0, "{}", sharpest(&l));
        assert!(l.iter().all(|p| (p.len() - 20.0).abs() < 0.8));
    }

    #[test]
    fn schraege_wird_gerade_und_enden_bleiben() {
        let raw = stairs(|t| pt(60.0 * t, 23.0 * t), 4000);
        let l = smooth(&raw, 1.5);
        assert_eq!((l[0], l[l.len() - 1]), (raw[0], raw[raw.len() - 1]));
        assert!(length(&raw) > 82.0 && length(&l) < 65.5, "{}", length(&l));
    }

    #[test]
    fn ecken_bleiben_scharf() {
        let square = [
            (0.0, 0.0),
            (30.0, 0.0),
            (30.0, 30.0),
            (0.0, 30.0),
            (0.0, 0.0),
        ];
        let square = square.map(|(x, y)| pt(x, y));
        let l = smooth(&square, 1.0);
        for c in square {
            assert!(l.iter().any(|p| p.dist(c) < 0.4), "{c:?} {l:?}");
        }
        // Kürzestes und Entartetes übersteht es auch.
        assert_eq!(smooth(&square[..2], 1.0).len(), 2);
        assert_eq!(smooth(&[pt(1.0, 1.0); 5], 1.0).len(), 5);
    }
}
