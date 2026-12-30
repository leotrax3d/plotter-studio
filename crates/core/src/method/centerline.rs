//! Mittellinie: verdünnt dunkle Striche auf einen Bildpunkt und folgt ihnen.

use super::{Cancelled, Control, Field, simplify};
use crate::geom::{Polyline, length, pt};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    /// Dunkleres zählt als Strich
    pub threshold: f32,
    pub simplify: f64,
    /// Kürzere Äste und Flecken entfallen, mm
    pub min_length: f64,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            threshold: 0.5,
            simplify: 0.08,
            min_length: 1.0,
        }
    }
}

/// Bild mit einem leeren Rand, damit jeder Punkt acht Nachbarn hat.
pub(super) struct Mask {
    w: usize,
    on: Vec<bool>,
}

/// Nachbarn im Uhrzeigersinn ab oben
fn ring(w: usize) -> [isize; 8] {
    let w = w as isize;
    [-w, 1 - w, 1, w + 1, w, w - 1, -1, -w - 1]
}

impl Mask {
    pub fn new(width: usize, height: usize) -> Self {
        let w = width + 2;
        Self {
            w,
            on: vec![false; w * (height + 2)],
        }
    }

    pub fn set(&mut self, x: usize, y: usize) {
        self.on[(y + 1) * self.w + x + 1] = true;
    }

    /// Lässt nur stehen, was mit einem der Punkte zusammenhängt.
    pub fn keep_connected(&mut self, seeds: &[(usize, usize)]) {
        let mut keep = vec![false; self.on.len()];
        let mut stack: Vec<usize> = Vec::new();
        for &(x, y) in seeds {
            stack.push((y + 1) * self.w + x + 1);
        }
        while let Some(i) = stack.pop() {
            if self.on[i] && !keep[i] {
                keep[i] = true;
                stack.extend(ring(self.w).map(|d| i.wrapping_add_signed(d)));
            }
        }
        self.on = keep;
    }

    fn around(&self, i: usize) -> [bool; 8] {
        ring(self.w).map(|d| self.on[i.wrapping_add_signed(d)])
    }

    /// Verbundene Nachbarn. Diagonalen nur, wo es keinen Weg über eine Kante gibt.
    fn links(&self, i: usize) -> Vec<usize> {
        let a = self.around(i);
        let ok = |k: usize| a[k] && (k.is_multiple_of(2) || !(a[k - 1] || a[(k + 1) % 8]));
        let all = ring(self.w);
        (0..8)
            .filter(|&k| ok(k))
            .map(|k| i.wrapping_add_signed(all[k]))
            .collect()
    }

    /// Verdünnung nach Zhang und Suen
    pub fn thin(&mut self, ctl: &Control) -> Result<(), Cancelled> {
        let mut alive: Vec<usize> = (0..self.on.len()).filter(|&i| self.on[i]).collect();
        let total = alive.len().max(1) as f32;
        loop {
            let mut removed = false;
            for step in 0..2 {
                ctl.check()?;
                let gone: Vec<usize> = alive
                    .iter()
                    .copied()
                    .filter(|&i| {
                        let a = self.around(i);
                        let n = a.iter().filter(|&&v| v).count();
                        let turns = (0..8).filter(|&k| !a[k] && a[(k + 1) % 8]).count();
                        let [up, right, down, left] = [a[0], a[2], a[4], a[6]];
                        let edge = if step == 0 {
                            !(up && right && down) && !(right && down && left)
                        } else {
                            !(up && right && left) && !(up && down && left)
                        };
                        (2..=6).contains(&n) && turns == 1 && edge
                    })
                    .collect();
                for &i in &gone {
                    self.on[i] = false;
                }
                removed |= !gone.is_empty();
                alive.retain(|&i| self.on[i]);
            }
            ctl.set_progress(1.0 - alive.len() as f32 / total);
            if !removed {
                return Ok(());
            }
        }
    }
}

pub fn run(p: &Params, f: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    let mut mask = Mask::new(f.gray.width, f.gray.height);
    for y in 0..f.gray.height {
        for x in 0..f.gray.width {
            if f.gray.at(x, y) < p.threshold {
                mask.set(x, y);
            }
        }
    }
    mask.thin(ctl)?;
    trace(&mask, f, p.simplify, p.min_length, ctl)
}

/// Folgt den verdünnten Punkten und macht Linienzüge daraus.
pub(super) fn trace(
    mask: &Mask,
    f: &Field,
    tolerance: f64,
    min_length: f64,
    ctl: &Control,
) -> Result<Vec<Polyline>, Cancelled> {
    let w = mask.w;
    let links: Vec<(usize, Vec<usize>)> = (0..mask.on.len())
        .filter(|&i| mask.on[i])
        .map(|i| (i, mask.links(i)))
        .collect();
    let mut index = vec![usize::MAX; mask.on.len()];
    for (k, (i, _)) in links.iter().enumerate() {
        index[*i] = k;
    }
    let degree = |i: usize| links[index[i]].1.len();
    let mut used: Vec<Vec<bool>> = links.iter().map(|l| vec![false; l.1.len()]).collect();
    // Erst von Enden und Kreuzungen aus, was dann übrig ist, sind geschlossene Ringe.
    let order = links.iter().filter(|l| l.1.len() != 2);
    let order = order.chain(links.iter().filter(|l| l.1.len() == 2));
    let mut out = Vec::new();
    for (n, (start, next)) in order.enumerate() {
        if n % 1024 == 0 {
            ctl.check()?;
        }
        if next.is_empty() && min_length <= 0.0 {
            out.push(vec![center(f, w, *start)]);
        }
        for k in 0..next.len() {
            if used[index[*start]][k] {
                continue;
            }
            let mut path = vec![*start];
            let (mut at, mut via) = (*start, k);
            loop {
                let here = index[at];
                used[here][via] = true;
                let to = links[here].1[via];
                let there = index[to];
                if let Some(back) = links[there].1.iter().position(|&i| i == at) {
                    used[there][back] = true;
                }
                path.push(to);
                at = to;
                if links[there].1.len() != 2 {
                    break;
                }
                match used[there].iter().position(|u| !u) {
                    Some(free) => via = free,
                    None => break,
                }
            }
            let line: Polyline = path.iter().map(|&i| center(f, w, i)).collect();
            // Ein Stück zwischen zwei Kreuzungen bleibt immer, sonst reißt die Linie.
            let loose = degree(*start) == 1 || degree(at) == 1;
            // Winzige Ringe sind Flecken im Bild.
            let ring = *start == at && degree(at) == 2;
            let least = if ring { 2.0 * min_length } else { min_length };
            if !(loose || ring) || length(&line) >= least {
                out.push(simplify(&smooth(line), tolerance.max(0.001)));
            }
        }
    }
    Ok(out)
}

fn center(f: &Field, w: usize, i: usize) -> crate::geom::Point {
    f.to_mm((i % w) as f64 - 0.5, (i / w) as f64 - 0.5)
}

/// Glättet die Treppen der Bildpunkte. Enden bleiben, damit Kreuzungen zusammenhalten.
fn smooth(mut line: Polyline) -> Polyline {
    for _ in 0..3 {
        let old = line.clone();
        for (k, w) in old.windows(3).enumerate() {
            line[k + 1] = pt(
                (w[0].x + 2.0 * w[1].x + w[2].x) / 4.0,
                (w[0].y + 2.0 * w[1].y + w[2].y) / 4.0,
            );
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::Gray;

    fn lines(w: usize, h: usize, dark: impl Fn(usize, usize) -> bool) -> Vec<Polyline> {
        let gray = Gray::new(w, h, |x, y| if dark(x, y) { 0.0 } else { 1.0 });
        let f = Field {
            gray: &gray,
            mm_per_px: 0.1,
        };
        run(&Params::default(), &f, &Control::default()).unwrap()
    }

    #[test]
    fn dicker_strich_wird_eine_linie() {
        let l = lines(200, 60, |x, y| {
            (20..180).contains(&x) && (25..34).contains(&y)
        });
        assert_eq!(l.len(), 1);
        assert!((length(&l[0]) - 15.5).abs() < 0.8, "{}", length(&l[0]));
        assert!(l[0].iter().all(|p| p.y.abs() < 0.15));
    }

    #[test]
    fn ring_und_kreuz() {
        let r = |x: usize, y: usize| (x as f64 - 100.0).hypot(y as f64 - 100.0);
        let l = lines(200, 200, |x, y| (60.0..68.0).contains(&r(x, y)));
        let sum: f64 = l.iter().map(|l| length(l)).sum();
        assert!((sum - 6.4 * std::f64::consts::TAU).abs() < 1.0, "{sum}");

        let l = lines(200, 200, |x, y| {
            let bar = |a: usize, b: usize| (20..180).contains(&a) && (97..103).contains(&b);
            bar(x, y) || bar(y, x)
        });
        let sum: f64 = l.iter().map(|l| length(l)).sum();
        assert!((4..=6).contains(&l.len()), "{}", l.len());
        assert!((sum - 31.0).abs() < 1.5, "{sum}");
    }
}
