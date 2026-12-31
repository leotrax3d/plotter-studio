//! Testdateien zum Einmessen und ihre Auswertung.

use crate::doc::{Pen, PenJob};
use crate::geom::{Point, Polyline, pt};
use crate::profile::{HeightMode, MIN_Z, Profile};

/// Kantenlänge des Quadrats für den Maßstab
pub const SQUARE: f64 = 100.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Step {
    #[default]
    Height,
    Offset,
    Border,
    Scale,
}

/// Abgestufte Höhen für den Kontakttest, von hoch nach tief.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeightTest {
    /// Erster Strich so weit über dem bisher eingestellten Kontaktpunkt
    pub above: f64,
    /// Letzter Strich höchstens so weit darunter
    pub below: f64,
    pub step: f64,
}

impl Default for HeightTest {
    fn default() -> Self {
        Self {
            above: 2.0,
            below: 1.0,
            step: 0.25,
        }
    }
}

impl HeightTest {
    /// Z-Höhen der Düse. Nie unter 1 mm und nie so hoch wie „Stift oben“.
    pub fn heights(&self, p: &Profile) -> Vec<f64> {
        let step = self.step.max(0.05);
        let start = p.contact_z + self.above.min(p.lift - 0.1);
        let end = (p.contact_z - self.below).max(MIN_Z);
        let n = ((start - end) / step + 1e-6).floor().clamp(0.0, 59.0) as usize;
        (0..=n).map(|i| start - i as f64 * step).collect()
    }

    /// Kontakthöhe, wenn die letzten `visible` Striche auf dem Papier zu sehen sind.
    /// `None`, wenn das Ergebnis außerhalb der getesteten Höhen liegt.
    pub fn contact(&self, p: &Profile, visible: usize) -> Option<f64> {
        let z = self.heights(p);
        (visible > 0 && visible < z.len()).then(|| z[z.len() - visible])
    }
}

/// Mitte des Kreuzes für den Versatz, auf ganze 5 mm gerundet.
pub fn cross_center(p: &Profile) -> Point {
    let c = p.drawing_area().center();
    pt((c.x / 5.0).round() * 5.0, (c.y / 5.0).round() * 5.0)
}

/// Neuer Stiftversatz, wenn das Kreuz bei `measured` statt bei `target` liegt.
pub fn corrected_offset(p: &Profile, target: Point, measured: Point) -> Point {
    p.offset + (measured - target)
}

pub fn jobs(step: Step, test: &HeightTest, profile: &Profile, pen: &Pen) -> Vec<PenJob> {
    let mut job = PenJob::new(Pen {
        // Eingemessen wird ohne Korrektur einzelner Stifte.
        z_offset: 0.0,
        offset: pt(0.0, 0.0),
        ..pen.clone()
    });
    let area = profile.drawing_area();
    match step {
        // Die Höhe entsteht beim Einsetzen, drei Striche zeigen, ob sie stimmt.
        Step::Height if profile.height != HeightMode::Fixed => {
            let c = area.center();
            let line = |i| {
                vec![
                    c + pt(-20.0, f64::from(i) * 5.0),
                    c + pt(20.0, f64::from(i) * 5.0),
                ]
            };
            job.lines = (-1..=1).map(line).collect();
        }
        Step::Height => {
            job.z = test.heights(profile);
            let gap = 6.0;
            let left = area.center().x - gap * (job.z.len() - 1) as f64 / 2.0;
            let y = area.center().y;
            job.lines = (0..job.z.len())
                .map(|i| {
                    let x = left + gap * i as f64;
                    vec![pt(x, y - 10.0), pt(x, y + 10.0)]
                })
                .collect();
            job.pen.speed = job.pen.speed.min(20.0);
        }
        Step::Offset => {
            let c = cross_center(profile);
            job.lines = vec![
                vec![c - pt(10.0, 0.0), c + pt(10.0, 0.0)],
                vec![c - pt(0.0, 10.0), c + pt(0.0, 10.0)],
            ];
        }
        Step::Border => {
            let (a, b) = (area.min, area.max);
            job.hover = vec![rectangle(a, b)];
            job.pen.speed = 30.0;
        }
        Step::Scale => {
            let half = pt(SQUARE / 2.0, SQUARE / 2.0);
            job.lines = vec![rectangle(area.center() - half, area.center() + half)];
        }
    }
    vec![job]
}

fn rectangle(a: Point, b: Point) -> Polyline {
    vec![a, pt(b.x, a.y), b, pt(a.x, b.y), a]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gcode::{self, check::IssueKind, coords};

    fn run(step: Step, p: &Profile) -> gcode::Export {
        let jobs = jobs(step, &HeightTest::default(), p, &Pen::default());
        gcode::export(p, &jobs, None, "")
    }

    #[test]
    fn alle_testdateien_sind_sicher() {
        for step in [Step::Height, Step::Offset, Step::Border, Step::Scale] {
            for height in [HeightMode::Fixed, HeightMode::Manual, HeightMode::Touch] {
                let p = Profile {
                    height,
                    ..Profile::default()
                };
                let e = run(step, &p);
                assert_eq!(e.report.issues, vec![], "{step:?}\n{}", e.gcode);
            }
        }
    }

    fn fixed() -> Profile {
        Profile {
            height: HeightMode::Fixed,
            ..Profile::default()
        }
    }

    #[test]
    fn hoehe_beginnt_oben_und_geht_tiefer() {
        let p = fixed();
        let e = run(Step::Height, &p);
        let z: Vec<f64> = e.trace.strokes.iter().map(|s| s.z).collect();
        assert_eq!(z.first(), Some(&6.0));
        assert_eq!(z.last(), Some(&3.0));
        assert!(z.windows(2).all(|w| w[1] < w[0]));
        let t = HeightTest::default();
        // 13 Striche; sind 5 zu sehen, war der erste sichtbare bei Z 4
        assert_eq!(z.len(), 13);
        assert_eq!(t.contact(&p, 5), Some(4.0));
        assert_eq!(t.contact(&p, 0), None);
        assert_eq!(t.contact(&p, 13), None);
    }

    #[test]
    fn hoehen_bleiben_ueber_einem_millimeter() {
        let p = Profile {
            contact_z: 1.5,
            ..Profile::default()
        };
        let t = HeightTest {
            below: 4.0,
            ..HeightTest::default()
        };
        assert!(t.heights(&p).iter().all(|&z| z >= MIN_Z));
    }

    #[test]
    fn rand_nur_mit_angehobenem_stift() {
        let p = Profile::default();
        let e = run(Step::Border, &p);
        assert!(e.trace.strokes.is_empty());
        let xy = e.trace.moves.iter().filter(|m| m.moves_xy());
        assert!(xy.clone().all(|m| m.to.z >= p.z_up()));
        assert!(xy.filter(|m| (m.feed - 30.0).abs() < 0.01).count() >= 4);
    }

    #[test]
    fn versatz_wird_richtig_herum_korrigiert() {
        // In Wahrheit sitzt der Stift woanders als eingestellt.
        let truth = pt(12.8, -38.1);
        let mut p = Profile::default();
        let target = cross_center(&p);
        let nozzle = coords::pen_to_nozzle(target, p.offset);
        let measured = coords::nozzle_to_pen(nozzle, truth);
        p.offset = corrected_offset(&p, target, measured);
        assert!(p.offset.dist(truth) < 1e-9);
    }

    #[test]
    fn falsche_hoehe_faellt_auf() {
        let p = fixed();
        let jobs = jobs(Step::Height, &HeightTest::default(), &p, &Pen::default());
        let good = gcode::export(&p, &jobs, None, "").gcode;
        let bad = good.replacen("G1 Z5 ", "G1 Z3.1 ", 1);
        assert_ne!(good, bad);
        let (r, _) = gcode::inspect(&p, &jobs, None, &bad);
        assert!(r.errors().any(|i| i.kind == IssueKind::TravelPenDown));
    }
}
