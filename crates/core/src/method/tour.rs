//! Kurzer Weg durch viele Punkte in einem Zug: erst eine flächenfüllende Kurve, dann 2-opt
//! und Verschieben kurzer Stücke, jeweils nur zu nahen Nachbarn.

use super::{Cancelled, Control};
use crate::geom::{Point, Rect};
use rayon::prelude::*;

const NEAR: usize = 8;

/// Stelle auf der Hilbertkurve
pub(super) fn hilbert(p: Point, b: &Rect) -> u64 {
    const N: u32 = 1 << 16;
    let side = b.width().max(b.height()).max(1e-9);
    let q = (p - b.min) * (f64::from(N - 1) / side);
    let (mut x, mut y) = ((q.x as u32).min(N - 1), (q.y as u32).min(N - 1));
    let (mut d, mut s) = (0u64, N / 2);
    while s > 0 {
        let (rx, ry) = (u32::from(x & s > 0), u32::from(y & s > 0));
        d += u64::from(s) * u64::from(s) * u64::from((3 * rx) ^ ry);
        if ry == 0 {
            if rx == 1 {
                x = (N - 1) - x;
                y = (N - 1) - y;
            }
            std::mem::swap(&mut x, &mut y);
        }
        s /= 2;
    }
    d
}

/// Die `NEAR` nächsten Punkte zu jedem Punkt, über ein Raster
pub(super) fn neighbours(p: &[Point], b: &Rect) -> Vec<Vec<u32>> {
    let size = (b.width().max(0.1) * b.height().max(0.1) * 3.0 / p.len() as f64).sqrt();
    let size = size.max(b.width().max(b.height()) / 2000.0);
    let nx = (b.width() / size) as i64 + 1;
    let ny = (b.height() / size) as i64 + 1;
    let cell = |q: Point| {
        let d = (q - b.min) * (1.0 / size);
        ((d.x as i64).min(nx - 1), (d.y as i64).min(ny - 1))
    };
    let mut cells = vec![Vec::new(); (nx * ny) as usize];
    for (i, &q) in p.iter().enumerate() {
        let (x, y) = cell(q);
        cells[(y * nx + x) as usize].push(i as u32);
    }
    let want = NEAR.min(p.len() - 1);
    (0..p.len())
        .into_par_iter()
        .map(|i| {
            let (cx, cy) = cell(p[i]);
            let mut found: Vec<(f64, u32)> = Vec::new();
            for r in 0..nx.max(ny) {
                for y in (cy - r).max(0)..=(cy + r).min(ny - 1) {
                    let edge = (y - cy).abs() == r;
                    let step = if edge || r == 0 { 1 } else { 2 * r };
                    let mut x = cx - r;
                    while x <= cx + r {
                        if (0..nx).contains(&x) {
                            let all = &cells[(y * nx + x) as usize];
                            let all = all.iter().filter(|&&k| k as usize != i);
                            found.extend(all.map(|&k| (p[k as usize].dist(p[i]), k)));
                        }
                        x += step;
                    }
                }
                // Alles im Umkreis von r Zellen ist sicher gefunden.
                let sure = r as f64 * size;
                if found.iter().filter(|f| f.0 <= sure).count() >= want {
                    break;
                }
            }
            found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            found.truncate(NEAR);
            found.into_iter().map(|f| f.1).collect()
        })
        .collect()
}

pub(crate) fn tour(mut p: Vec<Point>, ctl: &Control, from: f32) -> Result<Vec<Point>, Cancelled> {
    let Some(b) = Rect::around(p.iter().copied()).filter(|_| p.len() > 3) else {
        return Ok(p);
    };
    p.sort_by_cached_key(|&q| hilbert(q, &b));
    let n = p.len();
    let near = neighbours(&p, &b);
    ctl.check()?;
    // Reihenfolge und Platz jedes Punkts darin
    let mut order: Vec<u32> = (0..n as u32).collect();
    let mut place: Vec<u32> = order.clone();
    let d = |a: u32, b: u32| p[a as usize].dist(p[b as usize]);
    // Pensum statt Uhr, damit gleiche Bilder gleiche Linien ergeben
    let mut work = 0usize;
    let limit = 40_000 * n.min(200_000);
    const ROUNDS: usize = 40;
    for round in 0..ROUNDS {
        let mut better = false;
        for a in 0..n as u32 {
            if a % 1024 == 0 {
                ctl.check()?;
                let share = (round as f32 + a as f32 / n as f32) / ROUNDS as f32;
                ctl.set_progress(from + (1.0 - from) * share.sqrt());
            }
            for forward in [true, false] {
                let i = place[a as usize] as usize;
                let next = if forward { i + 1 } else { i.wrapping_sub(1) };
                let Some(&a2) = order.get(next) else { continue };
                let old = d(a, a2);
                for &c in &near[a as usize] {
                    let gain = old - d(a, c);
                    if gain <= 1e-9 {
                        break;
                    }
                    let j = place[c as usize] as usize;
                    let after = if forward { j + 1 } else { j.wrapping_sub(1) };
                    let Some(&c2) = order.get(after) else {
                        continue;
                    };
                    if gain + d(c, c2) - d(a2, c2) <= 1e-9 {
                        continue;
                    }
                    // a–a2 und c–c2 werden zu a–c und a2–c2: das Stück dazwischen umdrehen.
                    let (lo, hi) = match (forward, i < j) {
                        (true, true) => (i + 1, j),
                        (true, false) => (j + 1, i),
                        (false, true) => (i, j - 1),
                        (false, false) => (j, i - 1),
                    };
                    order[lo..=hi].reverse();
                    for k in lo..=hi {
                        place[order[k] as usize] = k as u32;
                    }
                    work += hi - lo;
                    better = true;
                    break;
                }
            }
            better |= shift(a, &mut order, &mut place, &near, &d, &mut work);
        }
        if !better || work > limit {
            break;
        }
    }
    Ok(order.into_iter().map(|i| p[i as usize]).collect())
}

/// Setzt ein Stück aus bis zu drei Punkten ab `a` an eine bessere Stelle.
fn shift(
    a: u32,
    order: &mut [u32],
    place: &mut [u32],
    near: &[Vec<u32>],
    d: &impl Fn(u32, u32) -> f64,
    work: &mut usize,
) -> bool {
    let n = order.len();
    let i = place[a as usize] as usize;
    for len in 1..=3 {
        let e = i + len - 1;
        if i == 0 || e + 1 >= n {
            return false;
        }
        let (before, last, after) = (order[i - 1], order[e], order[e + 1]);
        let saved = d(before, a) + d(last, after) - d(before, after);
        for &c in &near[a as usize] {
            let j = place[c as usize] as usize;
            if d(a, c) >= saved {
                break;
            }
            if (i..=e).contains(&j) || j + 1 >= n || j == 0 {
                continue;
            }
            // Zwischen c und seinem Nachfolger oder Vorgänger, `a` stets neben c
            for behind in [true, false] {
                let other = if behind { order[j + 1] } else { order[j - 1] };
                let k = place[other as usize] as usize;
                if (i..=e).contains(&k) {
                    continue;
                }
                let cost = d(c, a) + d(last, other) - d(c, other);
                if cost + 1e-9 >= saved {
                    continue;
                }
                let gap = j.min(k);
                let (lo, hi) = if gap > e { (i, gap) } else { (gap + 1, e) };
                if gap > e {
                    order[lo..=hi].rotate_left(len);
                } else {
                    order[lo..=hi].rotate_right(len);
                }
                // Lage des Stücks nach dem Verschieben, a gehört neben c.
                let s = if gap > e { hi + 1 - len } else { lo };
                if behind != (order[s] == a) {
                    order[s..s + len].reverse();
                }
                if len > 1 && behind != (order[s] == a) {
                    order[s..s + len].reverse();
                }
                for k in lo..=hi {
                    place[order[k] as usize] = k as u32;
                }
                *work += hi - lo;
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{length, pt};
    use crate::method::Random;

    #[test]
    fn kurz_und_vollstaendig() {
        let mut r = Random::new(5);
        let p: Vec<Point> = (0..5000)
            .map(|_| pt(r.next() * 100.0, r.next() * 100.0))
            .collect();
        let t = tour(p.clone(), &Control::default(), 0.0).unwrap();
        // Der beste Weg durch zufällige Punkte ist etwa 0,7124 * Wurzel(n * Fläche) lang.
        let best = 0.7124 * (5000.0f64 * 10_000.0).sqrt();
        assert!(length(&t) < 1.1 * best, "{}", length(&t) / best);
        let sorted = |mut v: Vec<Point>| {
            v.sort_by(|a, b| a.x.total_cmp(&b.x));
            v
        };
        assert_eq!(sorted(t), sorted(p));
        for n in 0..6 {
            let few = vec![pt(1.0, 1.0); n];
            assert_eq!(tour(few, &Control::default(), 0.0).unwrap().len(), n);
        }
    }
}
