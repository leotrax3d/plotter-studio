//! Kürzere Wege: Doppeltes entfernen, Enden verbinden, Reihenfolge und Richtung wählen.

use crate::geom::{Point, Polyline, Rect, length};
use crate::method::{Cancelled, Control, simplify};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Reihenfolge und Richtung ändern
    pub order: bool,
    /// Doppelte Strecken nur einmal zeichnen
    pub dedup: bool,
    /// Enden bis zu diesem Abstand verbinden, mm. 0 schaltet es aus.
    pub join: f64,
    /// Erlaubte Abweichung beim Vereinfachen, mm
    pub simplify: f64,
    /// Kürzere Striche entfallen, mm
    pub min_length: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            order: true,
            dedup: true,
            join: 0.2,
            simplify: 0.02,
            min_length: 0.0,
        }
    }
}

/// `home` ist der Ort des Stifts vor dem ersten und nach dem letzten Strich.
pub fn optimize(
    mut lines: Vec<Polyline>,
    s: &Settings,
    home: Point,
    ctl: &Control,
) -> Result<Vec<Polyline>, Cancelled> {
    // Unbrauchbare Koordinaten soll die Prüfung melden, nicht diese Stelle verschlucken.
    if lines.iter().flatten().any(|p| !p.is_finite()) {
        return Ok(lines);
    }
    if s.dedup {
        lines = dedup(lines);
    }
    ctl.check()?;
    if s.join > 0.0 {
        lines = join(lines, s.join, ctl)?;
    }
    if s.simplify > 0.0 {
        for l in &mut lines {
            *l = simplify(l, s.simplify);
        }
    }
    if s.min_length > 0.0 {
        lines.retain(|l| length(l) >= s.min_length);
    }
    if s.order {
        lines = order(lines, home, WORK, ctl)?;
        rotate_loops(&mut lines, home);
    }
    Ok(lines)
}

/// Verglichene Paare je Stift, etwa eine bis zwei Sekunden
pub(crate) const WORK: usize = 200_000_000;

/// Reihenfolge und Richtung für kurze Leerwege
pub(crate) fn order(
    lines: Vec<Polyline>,
    home: Point,
    limit: usize,
    ctl: &Control,
) -> Result<Vec<Polyline>, Cancelled> {
    let mut lines = nearest_neighbour(lines, home, ctl)?;
    two_opt(&mut lines, home, limit, ctl)?;
    Ok(lines)
}

/// Lässt Strecken weg, die schon einmal gezeichnet wurden, egal in welcher Richtung.
fn dedup(lines: Vec<Polyline>) -> Vec<Polyline> {
    const TOL: f64 = 0.03;
    /// mm
    const WORTH_A_LIFT: f64 = 10.0;
    let mut seen: HashMap<(i64, i64), Vec<(Point, Point)>> = HashMap::new();
    let mut dots: Vec<Point> = Vec::new();
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        if line.len() < 2 {
            let new = line
                .first()
                .is_some_and(|p| dots.iter().all(|d| d.dist(*p) > TOL));
            if new {
                dots.push(line[0]);
                out.push(line);
            }
            continue;
        }
        let mut known: Vec<bool> = line
            .windows(2)
            .map(|w| {
                let (a, b) = (w[0], w[1]);
                // Sehr kurze Stücke dürfen nicht mit ihren Nachbarn verwechselt werden.
                let tol = TOL.min(a.dist(b) * 0.2);
                let mid = (a + b) * (0.5 / TOL);
                let (cx, cy) = (mid.x.floor() as i64, mid.y.floor() as i64);
                let cells = (-1..=1).flat_map(|i| (-1..=1).map(move |j| (cx + i, cy + j)));
                let mut near = cells.filter_map(|c| seen.get(&c)).flatten();
                let found = a != b
                    && near.any(|&(c, d)| {
                        (a.dist(c) <= tol && b.dist(d) <= tol)
                            || (a.dist(d) <= tol && b.dist(c) <= tol)
                    });
                if !found {
                    seen.entry((cx, cy)).or_default().push((a, b));
                }
                found
            })
            .collect();
        // Mitten im Strich kostet jede Lücke einen Stifthub. Kurze Stücke werden deshalb
        // lieber noch einmal gezeichnet.
        let mut i = 0;
        while i < known.len() {
            let end = (i..known.len()).find(|&k| known[k] != known[i]);
            let end = end.unwrap_or(known.len());
            let inside = i > 0 && end < known.len();
            if known[i] && inside && length(&line[i..=end]) < WORTH_A_LIFT {
                known[i..end].fill(false);
            }
            i = end;
        }
        let mut current: Polyline = vec![line[0]];
        for (k, &p) in line.iter().enumerate().skip(1) {
            if known[k - 1] {
                let part = std::mem::replace(&mut current, vec![p]);
                if part.len() > 1 {
                    out.push(part);
                }
            } else {
                current.push(p);
            }
        }
        if current.len() > 1 {
            out.push(current);
        }
    }
    out
}

/// Linienenden im Raster. Ende `2i` ist der Anfang von Linie `i`, `2i + 1` ihr Schluss.
pub(crate) struct Ends {
    points: Vec<Point>,
    cells: Vec<Vec<u32>>,
    min: Point,
    size: f64,
    nx: i64,
    ny: i64,
}

impl Ends {
    fn new(lines: &[Polyline]) -> Self {
        let ends = lines.iter().flat_map(|l| {
            let a = l.first().copied().unwrap_or_default();
            [a, l.last().copied().unwrap_or(a)]
        });
        Self::from_points(ends.collect())
    }

    pub fn from_points(points: Vec<Point>) -> Self {
        let b = Rect::around(points.iter().copied()).unwrap_or(Rect::new(0.0, 0.0, 1.0, 1.0));
        let (w, h) = (b.width().max(0.1), b.height().max(0.1));
        // Im Mittel etwa zwei Enden je Zelle, höchstens so viele Zellen wie Enden
        let size = (w * h * 2.0 / points.len().max(1) as f64)
            .sqrt()
            .max(w.max(h) / 2000.0);
        let (nx, ny) = ((w / size) as i64 + 1, (h / size) as i64 + 1);
        let mut s = Self {
            points,
            cells: vec![Vec::new(); (nx * ny) as usize],
            min: b.min,
            size,
            nx,
            ny,
        };
        for i in 0..s.points.len() {
            let (x, y) = s.cell(s.points[i]);
            s.cells[(y * s.nx + x) as usize].push(i as u32);
        }
        s
    }

    fn cell(&self, p: Point) -> (i64, i64) {
        let d = (p - self.min) * (1.0 / self.size);
        (
            (d.x as i64).clamp(0, self.nx - 1),
            (d.y as i64).clamp(0, self.ny - 1),
        )
    }

    fn remove_line(&mut self, line: usize) {
        for end in [2 * line, 2 * line + 1] {
            let (x, y) = self.cell(self.points[end]);
            self.cells[(y * self.nx + x) as usize].retain(|&e| e as usize != end);
        }
    }

    pub fn nearest(&self, p: Point, reach: f64) -> Option<usize> {
        let (cx, cy) = self.cell(p);
        // Liegt `p` außerhalb des Rasters, sind alle Zellen um mindestens so viel weiter weg.
        let mut best: Option<(f64, usize)> = None;
        for r in 0..self.nx.max(self.ny) {
            let sure = (r - 1) as f64 * self.size;
            if sure > best.map_or(reach, |b| b.0.min(reach)) {
                break;
            }
            let mut visit = |x: i64, y: i64| {
                if x < 0 || y < 0 || x >= self.nx || y >= self.ny {
                    return;
                }
                for &e in &self.cells[(y * self.nx + x) as usize] {
                    let d = self.points[e as usize].dist(p);
                    if d <= reach && best.is_none_or(|b| d < b.0) {
                        best = Some((d, e as usize));
                    }
                }
            };
            for x in cx - r..=cx + r {
                visit(x, cy - r);
                if r > 0 {
                    visit(x, cy + r);
                }
            }
            for y in cy - r + 1..cy + r {
                visit(cx - r, y);
                visit(cx + r, y);
            }
        }
        best.map(|b| b.1)
    }
}

fn join(mut lines: Vec<Polyline>, gap: f64, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    let mut ends = Ends::new(&lines);
    // Tupfer bleiben Tupfer.
    for (i, l) in lines.iter().enumerate() {
        if l.len() < 2 {
            ends.remove_line(i);
        }
    }
    let mut out = Vec::with_capacity(lines.len());
    for i in 0..lines.len() {
        if i % 256 == 0 {
            ctl.check()?;
        }
        let mut line = std::mem::take(&mut lines[i]);
        if line.len() < 2 {
            if !line.is_empty() {
                out.push(line);
            }
            continue;
        }
        ends.remove_line(i);
        for _ in 0..2 {
            while let Some(&tail) = line.last()
                && let Some(end) = ends.nearest(tail, gap)
            {
                ends.remove_line(end / 2);
                let mut next = std::mem::take(&mut lines[end / 2]);
                if end % 2 == 1 {
                    next.reverse();
                }
                let skip = usize::from(next[0].dist(tail) < 1e-6);
                line.extend(next.into_iter().skip(skip));
            }
            // Beim zweiten Mal am anderen Ende, danach stimmt die Richtung wieder.
            line.reverse();
        }
        out.push(line);
    }
    Ok(out)
}

fn nearest_neighbour(
    mut lines: Vec<Polyline>,
    home: Point,
    ctl: &Control,
) -> Result<Vec<Polyline>, Cancelled> {
    lines.retain(|l| !l.is_empty());
    let mut ends = Ends::new(&lines);
    let mut out = Vec::with_capacity(lines.len());
    let mut at = home;
    while let Some(end) = ends.nearest(at, f64::INFINITY) {
        if out.len() % 256 == 0 {
            ctl.check()?;
            ctl.set_progress(0.5 * out.len() as f32 / lines.len() as f32);
        }
        ends.remove_line(end / 2);
        let mut line = std::mem::take(&mut lines[end / 2]);
        if end % 2 == 1 {
            line.reverse();
        }
        at = line.last().copied().unwrap_or(at);
        out.push(line);
    }
    Ok(out)
}

/// Dreht Abschnitte der Reihenfolge um, solange es Leerweg spart oder bis das Pensum
/// erledigt ist. Eine Uhr gibt es bewusst nicht: Gleiche Linien müssen immer dieselbe
/// Reihenfolge ergeben, sonst passt ein später erzeugter Rest nicht zur ersten Datei.
fn two_opt(
    lines: &mut [Polyline],
    home: Point,
    limit: usize,
    ctl: &Control,
) -> Result<(), Cancelled> {
    /// Weiter auseinander liegende Paare bringen nach der ersten Sortierung selten etwas.
    const WINDOW: usize = 1000;
    let n = lines.len();
    let mut work = 0;
    // (Anfang, Schluss, Linie, umgedreht)
    let mut seq: Vec<(Point, Point, usize, bool)> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let a = l.first().copied().unwrap_or(home);
            (a, l.last().copied().unwrap_or(a), i, false)
        })
        .collect();
    'passes: loop {
        let mut better = false;
        for i in 0..n {
            if i % 16 == 0 {
                ctl.check()?;
                ctl.set_progress(0.5 + 0.5 * (work as f32 / limit as f32).min(1.0));
                if work >= limit {
                    break 'passes;
                }
            }
            let before = if i == 0 { home } else { seq[i - 1].1 };
            work += n.min(i + WINDOW) - i;
            for j in i..n.min(i + WINDOW) {
                let after = if j + 1 == n { home } else { seq[j + 1].0 };
                let old = before.dist(seq[i].0) + seq[j].1.dist(after);
                let new = before.dist(seq[j].1) + seq[i].0.dist(after);
                if new + 1e-6 < old {
                    work += j - i;
                    seq[i..=j].reverse();
                    for s in &mut seq[i..=j] {
                        *s = (s.1, s.0, s.2, !s.3);
                    }
                    better = true;
                }
            }
        }
        if !better {
            break;
        }
    }
    let mut old: Vec<Polyline> = lines.iter_mut().map(std::mem::take).collect();
    for (slot, (_, _, i, turned)) in lines.iter_mut().zip(seq) {
        *slot = std::mem::take(&mut old[i]);
        if turned {
            slot.reverse();
        }
    }
    Ok(())
}

/// Geschlossene Linien dürfen überall beginnen.
fn rotate_loops(lines: &mut [Polyline], home: Point) {
    let mut at = home;
    for i in 0..lines.len() {
        let next = lines
            .get(i + 1)
            .and_then(|l| l.first())
            .copied()
            .unwrap_or(home);
        let l = &mut lines[i];
        if l.len() > 3 && l.first() == l.last() {
            let cost = |p: &Point| at.dist(*p) + p.dist(next);
            let best = (0..l.len() - 1).min_by(|&a, &b| cost(&l[a]).total_cmp(&cost(&l[b])));
            if let Some(k) = best.filter(|&k| k > 0) {
                l.pop();
                l.rotate_left(k);
                l.push(l[0]);
            }
        }
        at = l.last().copied().unwrap_or(at);
    }
}

/// Leerweg einschließlich An- und Rückfahrt
pub fn travel(lines: &[Polyline], home: Point) -> f64 {
    let mut at = home;
    let mut sum = 0.0;
    for l in lines {
        if let (Some(a), Some(b)) = (l.first(), l.last()) {
            sum += at.dist(*a);
            at = *b;
        }
    }
    sum + at.dist(home)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::pt;

    fn run(lines: Vec<Polyline>, s: &Settings) -> Vec<Polyline> {
        optimize(lines, s, pt(0.0, 0.0), &Control::default()).unwrap()
    }

    /// Wiederholbarer Zufall zwischen 0 und 1
    fn random(seed: &mut u64) -> f64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        (*seed >> 11) as f64 / (1u64 << 53) as f64
    }

    fn sticks(n: usize) -> Vec<Polyline> {
        let mut s = 42;
        (0..n)
            .map(|_| {
                let a = pt(random(&mut s) * 200.0, random(&mut s) * 150.0);
                vec![a, a + pt(random(&mut s) * 5.0, random(&mut s) * 5.0)]
            })
            .collect()
    }

    /// Strecken ohne Reihenfolge und Richtung
    fn segments(lines: &[Polyline]) -> Vec<[i64; 4]> {
        let key = |p: Point| [(p.x * 1e6).round() as i64, (p.y * 1e6).round() as i64];
        let mut all: Vec<[i64; 4]> = lines
            .iter()
            .flat_map(|l| l.windows(2))
            .map(|w| {
                let (a, b) = (key(w[0]), key(w[1]));
                let (a, b) = if a < b { (a, b) } else { (b, a) };
                [a[0], a[1], b[0], b[1]]
            })
            .collect();
        all.sort_unstable();
        all
    }

    #[test]
    fn ordnen_spart_weg_und_verliert_nichts() {
        let lines = sticks(3000);
        let home = pt(0.0, 0.0);
        let s = Settings {
            join: 0.0,
            ..Settings::default()
        };
        let nn = nearest_neighbour(lines.clone(), home, &Control::default()).unwrap();
        let out = run(lines.clone(), &s);
        assert_eq!(segments(&out), segments(&lines));
        assert!(travel(&nn, home) < travel(&lines, home) * 0.1);
        assert!(travel(&out, home) < travel(&nn, home));
    }

    #[test]
    fn doppelte_und_verbundene_linien() {
        let square = |k: f64| {
            let p = [(0.0, 0.0), (k, 0.0), (k, k), (0.0, k), (0.0, 0.0)];
            p.map(|(x, y)| pt(x + 10.0, y + 10.0)).to_vec()
        };
        // Dasselbe Quadrat rückwärts und die Seiten einzeln
        let mut lines = vec![square(20.0), square(20.0).into_iter().rev().collect()];
        lines.extend(square(20.0).windows(2).map(<[Point]>::to_vec));
        let out = run(lines, &Settings::default());
        assert_eq!(out.len(), 1);
        assert!((length(&out[0]) - 80.0).abs() < 1e-9);

        // Eine kurze gemeinsame Strecke mitten im Strich zerlegt ihn nicht.
        let way = |y: f64| vec![pt(0.0, y), pt(20.0, 0.0), pt(22.0, 0.0), pt(40.0, y)];
        assert_eq!(
            run(vec![way(20.0), way(-20.0)], &Settings::default()).len(),
            2
        );

        // Lose Seiten mit kleiner Lücke werden ein Strich
        let outline = square(20.0);
        let sides = outline
            .windows(2)
            .map(|w| vec![w[1], w[0] + (w[1] - w[0]) * 0.005]);
        assert_eq!(run(sides.collect(), &Settings::default()).len(), 1);
    }

    #[test]
    fn feine_punkte_und_tupfer_bleiben() {
        let circle: Polyline = (0..=2000)
            .map(|i| {
                let (s, c) = (f64::from(i % 2000) * std::f64::consts::TAU / 2000.0).sin_cos();
                pt(50.0 + 3.0 * c, 50.0 + 3.0 * s)
            })
            .collect();
        let want = length(&circle);
        let out = run(vec![circle, vec![pt(50.0, 50.0)]], &Settings::default());
        assert_eq!(out.len(), 2);
        assert!(out.iter().any(|l| l.len() == 1));
        let sum: f64 = out.iter().map(|l| length(l)).sum();
        assert!((sum / want - 1.0).abs() < 0.01, "{sum} {want}");
    }

    #[test]
    fn abbruch_und_grosse_mengen() {
        let ctl = Control::default();
        ctl.cancel();
        let s = Settings::default();
        let r = optimize(sticks(10), &s, pt(0.0, 0.0), &ctl);
        assert_eq!(r, Err(Cancelled));
        // Fängt quadratischen Aufwand ab. Großzügig, weil Buildrechner viel langsamer sind.
        let start = std::time::Instant::now();
        assert!(run(sticks(30_000), &s).len() > 20_000);
        assert!(
            start.elapsed() < std::time::Duration::from_secs(30),
            "{:?}",
            start.elapsed()
        );
    }
}
