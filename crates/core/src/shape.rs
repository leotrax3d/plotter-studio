//! Grundformen als Linienzüge.

use crate::geom::{Point, Polyline, pt};

pub fn rectangle(a: Point, b: Point) -> Polyline {
    vec![a, pt(b.x, a.y), b, pt(a.x, b.y), a]
}

/// Ellipse im Rechteck zwischen `a` und `b`, höchstens `tol` neben der wahren Kurve.
pub fn ellipse(a: Point, b: Point, tol: f64) -> Polyline {
    let (c, r) = ((a + b) * 0.5, (b - a) * 0.5);
    let big = r.x.abs().max(r.y.abs()).max(tol);
    let step = 2.0 * (1.0 - (tol / big).min(1.0)).acos();
    let n = ((std::f64::consts::TAU / step.max(1e-3)).ceil() as usize).max(12);
    let at = |k: usize| {
        let (s, co) = (std::f64::consts::TAU * (k % n) as f64 / n as f64).sin_cos();
        c + pt(r.x * co, r.y * s)
    };
    (0..=n).map(at).collect()
}

/// Zweiter Punkt mit gedrückter Umschalttaste: gleiche Seiten.
pub fn square(a: Point, b: Point) -> Point {
    let d = b - a;
    let k = d.x.abs().max(d.y.abs());
    a + pt(k.copysign(d.x), k.copysign(d.y))
}

/// Zweiter Punkt mit gedrückter Umschalttaste: Winkel in Schritten von 15 Grad.
pub fn straight(a: Point, b: Point) -> Point {
    let d = b - a;
    let step = std::f64::consts::PI / 12.0;
    let (s, c) = ((d.y.atan2(d.x) / step).round() * step).sin_cos();
    a + pt(c, s) * d.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formen() {
        let e = ellipse(pt(0.0, 0.0), pt(40.0, 20.0), 0.02);
        assert_eq!(e.first(), e.last());
        assert!(e.iter().all(|p| {
            (((p.x - 20.0) / 20.0).powi(2) + ((p.y - 10.0) / 10.0).powi(2) - 1.0).abs() < 1e-9
        }));
        assert!((30..200).contains(&e.len()));
        assert_eq!(square(pt(0.0, 0.0), pt(-3.0, 5.0)), pt(-5.0, 5.0));
        let s = straight(pt(0.0, 0.0), pt(10.0, 0.4));
        assert!(s.y.abs() < 1e-9 && s.x > 10.0);
        // Ohne Ausdehnung kein Absturz
        assert!(ellipse(pt(1.0, 1.0), pt(1.0, 1.0), 0.02).len() > 2);
    }
}
