//! Schneidet Linien weg, die unter später gemalten Flächen liegen.

use crate::geom::{Point, Polyline, Rect, length, pt};

/// Eine Fläche, vorbereitet für schnelle Abfragen
pub(crate) struct Cover {
    edges: Vec<(Point, Point)>,
    /// Kanten je waagrechtem Streifen
    rows: Vec<Vec<u32>>,
    row: f64,
    even_odd: bool,
    pub bounds: Rect,
}

impl Cover {
    pub fn new(rings: &[Polyline], even_odd: bool, bounds: Rect) -> Self {
        let closed = rings.iter().filter(|r| r.len() > 2).flat_map(|r| {
            let next = r.iter().cycle().skip(1);
            r.iter().copied().zip(next.copied())
        });
        let edges: Vec<_> = closed.filter(|(a, b)| a != b).collect();
        let count = ((edges.len() as f64).sqrt() * 2.0).clamp(1.0, 512.0) as usize;
        let row = (bounds.height() / count as f64).max(1e-9);
        let mut cover = Self {
            edges,
            rows: vec![Vec::new(); count],
            row,
            even_odd,
            bounds,
        };
        for (i, (a, b)) in cover.edges.iter().enumerate() {
            for r in cover.span(a.y, b.y) {
                cover.rows[r].push(i as u32);
            }
        }
        cover
    }

    fn span(&self, a: f64, b: f64) -> std::ops::RangeInclusive<usize> {
        let at = |y: f64| {
            let i = ((y - self.bounds.min.y) / self.row).max(0.0) as usize;
            i.min(self.rows.len() - 1)
        };
        at(a.min(b))..=at(a.max(b))
    }

    fn near(&self, a: f64, b: f64) -> impl Iterator<Item = &(Point, Point)> {
        let rows = self.rows[self.span(a, b)].iter().flatten();
        rows.map(|&i| &self.edges[i as usize])
    }

    /// Stellen auf der Strecke, an denen sie den Rand kreuzt, als Anteil
    fn cuts(&self, a: Point, b: Point, out: &mut Vec<f64>) {
        let d = b - a;
        let cross = |u: Point, v: Point| u.x * v.y - u.y * v.x;
        for &(p, q) in self.near(a.y, b.y) {
            let e = q - p;
            let n = cross(d, e);
            if n.abs() < 1e-15 {
                continue;
            }
            let (t, s) = (cross(p - a, e) / n, cross(p - a, d) / n);
            if (0.0..=1.0).contains(&s) && t > 0.0 && t < 1.0 {
                out.push(t);
            }
        }
    }

    /// Liegt der Punkt deutlich in der Fläche? Auf dem Rand gilt er als sichtbar, sonst
    /// verschwänden gemeinsame Kanten zufällig.
    fn hides(&self, p: Point, edge: f64) -> bool {
        if !self.bounds.contains(p, 0.0) {
            return false;
        }
        let mut wind = 0;
        for &(a, b) in self.near(p.y, p.y) {
            let way = match (a.y <= p.y, b.y <= p.y) {
                (true, false) => 1,
                (false, true) => -1,
                _ => continue,
            };
            if a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) > p.x {
                wind += if self.even_odd { 1 } else { way };
            }
        }
        let inside = if self.even_odd {
            wind % 2 != 0
        } else {
            wind != 0
        };
        inside
            && self.near(p.y - edge, p.y + edge).all(|&(a, b)| {
                let d = b - a;
                let t = ((p - a).dot(d) / d.dot(d)).clamp(0.0, 1.0);
                (a + d * t).dist(p) > edge
            })
    }
}

/// Die Teile der Linie, die keine der Flächen verdeckt
pub(crate) fn visible(line: &[Point], covers: &[&Cover], edge: f64) -> Vec<Polyline> {
    let Some(&first) = line.first() else {
        return Vec::new();
    };
    let mut out: Vec<Polyline> = Vec::new();
    let mut part = Vec::new();
    let mut hidden_at_start = false;
    let mut cuts = Vec::new();
    for (i, w) in line.windows(2).enumerate() {
        cuts.clear();
        cuts.push(0.0);
        let touching = covers.iter().filter(|c| {
            let (lo, hi) = (
                pt(w[0].x.min(w[1].x), w[0].y.min(w[1].y)),
                pt(w[0].x.max(w[1].x), w[0].y.max(w[1].y)),
            );
            let b = &c.bounds;
            lo.x <= b.max.x && hi.x >= b.min.x && lo.y <= b.max.y && hi.y >= b.min.y
        });
        let touching: Vec<_> = touching.collect();
        touching.iter().for_each(|c| c.cuts(w[0], w[1], &mut cuts));
        cuts.push(1.0);
        cuts.sort_by(f64::total_cmp);
        let at = |t: f64| match t {
            0.0 => w[0],
            1.0 => w[1],
            _ => w[0] + (w[1] - w[0]) * t,
        };
        for (k, c) in cuts.windows(2).enumerate() {
            if c[1] - c[0] < 1e-12 {
                continue;
            }
            let middle = at((c[0] + c[1]) / 2.0);
            if touching.iter().any(|c| c.hides(middle, edge)) {
                hidden_at_start |= (i, k) == (0, 0);
                if !part.is_empty() {
                    out.push(std::mem::take(&mut part));
                }
            } else {
                if part.is_empty() {
                    part.push(at(c[0]));
                }
                part.push(at(c[1]));
            }
        }
    }
    if !part.is_empty() {
        out.push(part);
    }
    // Ein geschlossener Umriss beginnt irgendwo. Dort soll er nicht zerfallen.
    let closed = line.len() > 2 && line.last() == Some(&first);
    if closed && !hidden_at_start && out.len() > 1 && out[out.len() - 1].last() == Some(&first) {
        let start = out.remove(0);
        if let Some(l) = out.last_mut() {
            l.extend_from_slice(&start[1..]);
        }
    }
    out.retain(|l| length(l) > 2.0 * edge);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, y: f64, w: f64) -> Polyline {
        let c = [(0.0, 0.0), (w, 0.0), (w, w), (0.0, w), (0.0, 0.0)];
        c.map(|(a, b)| pt(x + a, y + b)).to_vec()
    }
    fn cover(rings: &[Polyline], even_odd: bool) -> Cover {
        Cover::new(rings, even_odd, crate::geom::bounds(rings).unwrap())
    }
    fn total(l: &[Polyline]) -> f64 {
        l.iter().map(|l| length(l)).sum()
    }

    #[test]
    fn verdeckte_ecke_faellt_weg() {
        let top = cover(&[square(5.0, 5.0, 10.0)], false);
        let left = visible(&square(0.0, 0.0, 10.0), &[&top], 0.01);
        // Ein Stück, obwohl der Umriss in der sichtbaren Ecke beginnt
        assert_eq!(left.len(), 1);
        assert!((total(&left) - 30.0).abs() < 1e-9);
        // Ganz darunter bleibt nichts, daneben und auf der gemeinsamen Kante alles.
        assert!(visible(&square(6.0, 6.0, 3.0), &[&top], 0.01).is_empty());
        for x in [-10.0, -5.0] {
            let l = square(x, 5.0, 10.0);
            let seen = visible(&l, &[&top], 0.01);
            assert!((total(&seen) - 40.0).abs() < 1e-6 || x == -5.0 && total(&seen) >= 30.0);
        }
    }

    #[test]
    fn durch_ein_loch_sieht_man_hindurch() {
        let rings = [square(0.0, 0.0, 20.0), square(5.0, 5.0, 10.0)];
        let across = [pt(-5.0, 10.0), pt(25.0, 10.0)];
        let seen = visible(&across, &[&cover(&rings, true)], 0.01);
        assert_eq!(seen.len(), 3);
        assert!((total(&seen) - 20.0).abs() < 1e-9);
        let seen = visible(&across, &[&cover(&rings, false)], 0.01);
        assert_eq!(seen.len(), 2);
    }
}
