//! Netz über verteilten Punkten: Dreiecke, Zellen oder ein Baum.

use super::{
    Cancelled, Control, Field, clip,
    dots::{Scatter, scatter},
};
use crate::geom::{Point, Polyline, pt};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Style {
    #[default]
    Triangles,
    Cells,
    Tree,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    pub style: Style,
    pub count: u32,
    pub rounds: u32,
    pub seed: u32,
    /// Strichbreite, aus der sich die Zahl der Punkte ergibt, 0 nimmt `count`
    pub line: f64,
    pub density: f64,
    pub light: f64,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            style: Style::default(),
            count: 2000,
            rounds: 15,
            seed: 1,
            line: 0.0,
            density: 1.0,
            light: 0.0,
        }
    }
}

const NONE: usize = usize::MAX;

/// Dreieck gegen den Uhrzeigersinn. Nachbar `i` liegt gegenüber der Ecke `i`.
#[derive(Clone, Copy)]
struct Triangle {
    v: [usize; 3],
    n: [usize; 3],
}

fn cross(a: Point, b: Point, c: Point) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

fn in_circle(a: Point, b: Point, c: Point, p: Point) -> bool {
    let [a, b, c] = [a - p, b - p, c - p];
    let det = a.dot(a) * (b.x * c.y - c.x * b.y) - b.dot(b) * (a.x * c.y - c.x * a.y)
        + c.dot(c) * (a.x * b.y - b.x * a.y);
    det > 0.0
}

fn circumcenter(a: Point, b: Point, c: Point) -> Point {
    let (b, c) = (b - a, c - a);
    let d = 2.0 * (b.x * c.y - b.y * c.x);
    let (bb, cc) = (b.dot(b), c.dot(c));
    a + pt(c.y * bb - b.y * cc, b.x * cc - c.x * bb) * (1.0 / d)
}

/// Delaunay-Zerlegung nach Bowyer und Watson. Die letzten drei Punkte des Ergebnisses
/// sind die Ecken eines riesigen Hilfsdreiecks.
fn delaunay(
    mut points: Vec<Point>,
    ctl: &Control,
) -> Result<(Vec<Point>, Vec<Triangle>), Cancelled> {
    let n = points.len();
    let far = points.iter().map(|p| p.len()).fold(1.0, f64::max) * 1000.0;
    points.extend([pt(-far, -far), pt(far, -far), pt(0.0, far)]);
    // Benachbarte Punkte nacheinander, dann ist der Weg zum nächsten Dreieck kurz.
    let cell = far / 1000.0 / (n as f64).sqrt().max(1.0) * 4.0;
    let mut order: Vec<usize> = (0..n).collect();
    let key = |i: usize| {
        let (x, y) = (points[i].x, (points[i].y / cell).floor());
        (y, if y as i64 % 2 == 0 { x } else { -x })
    };
    order.sort_by(|&a, &b| {
        let (a, b) = (key(a), key(b));
        a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
    });

    let mut all = vec![Triangle {
        v: [n, n + 1, n + 2],
        n: [NONE; 3],
    }];
    let mut dead = vec![false];
    let mut last = 0;
    for (done, &i) in order.iter().enumerate() {
        if done % 256 == 0 {
            ctl.check()?;
            ctl.set_progress(0.5 + 0.5 * done as f32 / n as f32);
        }
        let p = points[i];
        let mut at = last;
        for _ in 0..all.len() + 8 {
            let t = all[at];
            let leave = (0..3).find(|&k| {
                let (a, b) = (points[t.v[(k + 1) % 3]], points[t.v[(k + 2) % 3]]);
                t.n[k] != NONE && cross(a, b, p) < 0.0
            });
            match leave {
                Some(k) => at = t.n[k],
                None => break,
            }
        }
        if all[at].v.iter().any(|&k| points[k].dist(p) < 1e-6) {
            continue;
        }
        // Alle Dreiecke, deren Umkreis den Punkt enthält, werden ersetzt.
        let mut hole = vec![at];
        dead[at] = true;
        let mut edges = Vec::new();
        let mut next = 0;
        while let Some(&t) = hole.get(next) {
            next += 1;
            for k in 0..3 {
                let (a, b) = (all[t].v[(k + 1) % 3], all[t].v[(k + 2) % 3]);
                let o = all[t].n[k];
                if o != NONE && dead[o] {
                    continue;
                }
                if o != NONE {
                    let [x, y, z] = all[o].v.map(|v| points[v]);
                    // Auch wenn der Punkt genau auf der Kante liegt, muss sie weg.
                    if in_circle(x, y, z, p) || cross(points[a], points[b], p) <= 0.0 {
                        dead[o] = true;
                        hole.push(o);
                        continue;
                    }
                }
                edges.push((a, b, o));
            }
        }
        // Kanten, deren Nachbar erst später wegfiel, liegen innen.
        edges.retain(|e| e.2 == NONE || !dead[e.2]);
        let first = all.len();
        for &(a, b, o) in &edges {
            let me = all.len();
            if o != NONE
                && let Some(k) =
                    (0..3).find(|&k| !all[o].v[k..=k].iter().any(|v| *v == a || *v == b))
            {
                all[o].n[k] = me;
            }
            all.push(Triangle {
                v: [i, a, b],
                n: [o, NONE, NONE],
            });
            dead.push(false);
        }
        for t in first..all.len() {
            let [_, a, b] = all[t].v;
            for o in first..all.len() {
                if all[o].v[1] == b {
                    all[t].n[1] = o;
                }
                if all[o].v[2] == a {
                    all[t].n[2] = o;
                }
            }
        }
        last = all.len() - 1;
    }
    // Neue Nummern ohne die ersetzten Dreiecke
    let mut number = vec![NONE; all.len()];
    let mut live = Vec::new();
    for (i, t) in all.iter().enumerate().filter(|(i, _)| !dead[*i]) {
        number[i] = live.len();
        live.push(*t);
    }
    for t in &mut live {
        t.n = t.n.map(|k| if k == NONE { NONE } else { number[k] });
    }
    Ok((points, live))
}

/// Schneidet eine Strecke am Bildrand ab (Liang-Barsky).
fn clip_to(a: Point, b: Point, half: Point) -> Option<(Point, Point)> {
    let d = b - a;
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for (p, q) in [
        (-d.x, a.x + half.x),
        (d.x, half.x - a.x),
        (-d.y, a.y + half.y),
        (d.y, half.y - a.y),
    ] {
        if p.abs() < 1e-12 {
            if q < 0.0 {
                return None;
            }
        } else if p < 0.0 {
            from = from.max(q / p);
        } else {
            to = to.min(q / p);
        }
    }
    (from < to).then(|| (a + d * from, a + d * to))
}

pub fn run(p: &Params, f: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    let mut s = Scatter {
        count: p.count.clamp(3, 100_000) as usize,
        rounds: p.rounds,
        seed: p.seed,
        light: p.light,
        square: true,
    };
    if p.line > 0.0 {
        // Linienlänge je Punkt in einem gleichmäßigen Netz
        let ink = match p.style {
            Style::Triangles => 3.22,
            Style::Cells => 1.86,
            Style::Tree => 0.68,
        };
        s.fit(f, p.line, ink, p.density);
    }
    let points = scatter(&s, f, ctl, 0.5)?;
    if points.is_empty() {
        return Ok(Vec::new());
    }
    let half = f.size() * 0.5;
    let (points, triangles) = delaunay(points, ctl)?;
    let real = points.len() - 3;
    let mut edges = Vec::new();
    if p.style == Style::Cells {
        let center = |t: &Triangle| {
            let [a, b, c] = t.v.map(|v| points[v]);
            circumcenter(a, b, c)
        };
        for (i, t) in triangles.iter().enumerate() {
            let next = t.n.iter().filter(|&&o| o != NONE && o > i);
            edges.extend(next.map(|&o| (center(t), center(&triangles[o]))));
        }
    } else {
        // Hauchdünne Dreiecke am Rand ergäben nur einen dicken schwarzen Strich.
        let flat = |t: &&Triangle| {
            let [a, b, c] = t.v.map(|v| points[v]);
            let long = a.dist(b).max(b.dist(c)).max(c.dist(a));
            p.style == Style::Tree || cross(a, b, c) > 0.2 * long * long
        };
        let mut pairs: Vec<(usize, usize)> = triangles
            .iter()
            .filter(flat)
            .flat_map(|t| [(t.v[0], t.v[1]), (t.v[1], t.v[2]), (t.v[2], t.v[0])])
            .map(|(a, b)| (a.min(b), a.max(b)))
            .filter(|e| e.1 < real)
            .collect();
        pairs.sort_unstable();
        pairs.dedup();
        if p.style == Style::Tree {
            // Kürzeste Verbindung aller Punkte ohne Kreise (Kruskal)
            pairs.sort_by(|a, b| {
                let len = |e: &(usize, usize)| points[e.0].dist(points[e.1]);
                len(a).total_cmp(&len(b))
            });
            let mut root: Vec<usize> = (0..real).collect();
            fn find(root: &mut [usize], mut i: usize) -> usize {
                while root[i] != i {
                    root[i] = root[root[i]];
                    i = root[i];
                }
                i
            }
            pairs.retain(|&(a, b)| {
                let (a, b) = (find(&mut root, a), find(&mut root, b));
                root[a] = b;
                a != b
            });
        }
        edges.extend(pairs.iter().map(|&(a, b)| (points[a], points[b])));
    }
    let edges = edges.into_iter().filter_map(|(a, b)| {
        let (a, b) = clip_to(a, b, half).filter(|(a, b)| a.is_finite() && b.is_finite())?;
        Some(vec![a, b])
    });
    // Über weiße Flächen spannt sich nichts.
    if p.style == Style::Cells {
        let step = (f.mm_per_px * 0.5).clamp(0.05, 0.5);
        let p_light = p.light >= 0.02;
        return Ok(clip(edges.collect(), step, |p| {
            p_light || f.darkness(p) >= 0.03
        }));
    }
    let covered = |l: &Polyline| {
        let at = |k: i32| f.darkness(l[0] + (l[1] - l[0]) * (f64::from(k) / 4.0));
        (0..5).map(at).sum::<f64>() / 5.0 > 0.03 || p.light >= 0.02
    };
    Ok(edges.filter(covered).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::method::Random;

    #[test]
    fn delaunay_ist_gueltig() {
        let mut r = Random::new(3);
        let points: Vec<Point> = (0..400)
            .map(|_| pt(r.next() * 80.0 - 40.0, r.next() * 60.0 - 30.0))
            .collect();
        let (p, t) = delaunay(points, &Control::default()).unwrap();
        // Euler: 2n + 1 Dreiecke mit den drei Hilfspunkten außen herum
        assert_eq!(t.len(), 2 * 400 + 1);
        for (i, tri) in t.iter().enumerate() {
            let [a, b, c] = tri.v.map(|v| p[v]);
            assert!(cross(a, b, c) > 0.0);
            for (k, &o) in tri.n.iter().enumerate().filter(|(_, o)| **o != NONE) {
                assert!(t[o].n.contains(&i));
                let (a1, b1) = (tri.v[(k + 1) % 3], tri.v[(k + 2) % 3]);
                assert!(t[o].v.contains(&a1) && t[o].v.contains(&b1));
            }
            let inside = |v: usize| !tri.v.contains(&v) && in_circle(a, b, c, p[v]);
            assert!(!(0..400).any(inside));
        }
    }
}
