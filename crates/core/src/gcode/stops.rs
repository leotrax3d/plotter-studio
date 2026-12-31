//! Bedienhinweise in fester Reihenfolge und das Einstellen der Stifthöhe.
//!
//! Belege (Prusa-Firmware-Buddy 9.2.0): `G28 Z` fährt zum festen Punkt aus
//! `Configuration_COREONE.h`, verschoben um `M851` (`G28.cpp`, `home_z_safely`), und setzt Z
//! danach auf minus `M851 Z` (`motion.cpp`, `set_axis_is_at_home`). Jeder Druckstart setzt
//! `M851 Z` auf 0 zurück (`marlin_server.cpp`).

use super::coords::pen_to_nozzle;
use super::emit::num;
use crate::doc::PenJob;
use crate::geom::{Point, Rect, pt};
use crate::profile::{HeightMode, Profile, TOUCH_Z};

/// Dort tastet die Firmware mit der Düse an (`Z_SAFE_HOMING_X/Y_POINT`)
pub const HOME_POINT: Point = Point { x: 240.0, y: 10.0 };
/// `P` ist Pflicht: Ohne sucht die Firmware danach mit der Düse bei X245 Y0 nach dem
/// Stahlblech, und das mit eingesetztem Stift.
pub const TOUCH_COMMAND: &str = "G28 Z P";
pub const TOUCH_RESET: &str = "M851 X0 Y0 Z0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// Vor dem Homing: Kassette heraus, Düse kalt
    Ready,
    /// Blatt auflegen
    Paper,
    /// Kassette einsetzen
    Change,
    /// Höhe des Stifts einstellen oder nach dem Antasten prüfen
    Height,
    /// Ende des Testlaufs
    Probe,
    /// Kassette abnehmen
    End,
}

impl Stop {
    pub fn changes_pen(self) -> bool {
        matches!(self, Self::Change | Self::End)
    }
}

pub fn stops(profile: &Profile, jobs: &[&PenJob]) -> Vec<Stop> {
    let mut out = vec![Stop::Ready, Stop::Paper];
    for (i, job) in jobs.iter().enumerate() {
        out.push(Stop::Change);
        if profile.height != HeightMode::Fixed {
            out.push(Stop::Height);
        }
        if i == 0 && job.probe.is_some() {
            out.push(Stop::Probe);
        }
    }
    out.push(Stop::End);
    out
}

/// Düsenposition, an der ein Stift eingestellt wird: vorne rechts auf dem Blatt, dort
/// kommt man gut hin und ein Punkt stört am wenigsten.
pub fn height_point(profile: &Profile, paper: Option<Rect>, pen: &PenJob) -> Point {
    const INSET: f64 = 4.0;
    let offset = profile.offset + pen.pen.offset;
    let area = profile.area_for(offset);
    let sheet = paper.and_then(|p| {
        let r = Rect {
            min: pt(p.min.x.max(area.min.x), p.min.y.max(area.min.y)),
            max: pt(p.max.x.min(area.max.x), p.max.y.min(area.max.y)),
        };
        (r.width() > 2.0 * INSET && r.height() > 2.0 * INSET).then_some(r)
    });
    let pen = match sheet {
        Some(r) => pt(r.max.x - INSET, r.min.y + INSET),
        // Testdateien kennen kein Blatt. Vor der Mitte liegt es am ehesten.
        None => pt(area.center().x, (area.min.y + area.center().y) / 2.0),
    };
    pen_to_nozzle(pen, offset)
}

/// Verschiebt den Tastpunkt so, dass die Düse über `nozzle` steht.
pub fn touch_setup(nozzle: Point) -> String {
    let d = HOME_POINT - nozzle;
    format!("M851 X{} Y{} Z{}", num(d.x), num(d.y), num(-TOUCH_Z))
}
