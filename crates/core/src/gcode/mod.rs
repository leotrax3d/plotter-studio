//! G-Code: erzeugen, einlesen, prüfen.

pub mod check;
pub mod coords;
pub mod emit;
pub mod parse;
pub mod trace;

use crate::doc::{Pen, PenJob};
use crate::geom::Rect;
use crate::profile::Profile;
use check::{CheckContext, Report};
use trace::Trace;

/// Fertige Datei samt dem, was beim Einlesen herauskam.
#[derive(Debug, Clone)]
pub struct Export {
    pub gcode: String,
    pub trace: Trace,
    pub report: Report,
    /// Stifte in Zeichenreihenfolge, passend zu [`trace::Stroke::pen`]
    pub pens: Vec<Pen>,
}

/// Erzeugt die Datei, liest sie wieder ein und prüft sie.
pub fn export(profile: &Profile, jobs: &[PenJob], paper: Option<Rect>, date: &str) -> Export {
    // Erster Durchlauf nur, um die Dauer für den Kopf zu kennen.
    let draft = emit::generate(profile, jobs, date, None);
    let seconds = inspect(profile, jobs, paper, &draft).1.total_time();
    let gcode = emit::generate(profile, jobs, date, Some(seconds));
    let (report, trace) = inspect(profile, jobs, paper, &gcode);
    Export {
        gcode,
        trace,
        report,
        pens: jobs.iter().map(|j| j.pen.clone()).collect(),
    }
}

/// Liest beliebigen G-Code ein und prüft ihn gegen Profil und geplante Linien.
pub fn inspect(
    profile: &Profile,
    jobs: &[PenJob],
    paper: Option<Rect>,
    gcode: &str,
) -> (Report, Trace) {
    let ctx = CheckContext::for_jobs(profile, jobs, paper);
    let commands = parse::parse(gcode);
    let trace = Trace::new(&commands, profile, &ctx.pen_z);
    let report = check::check(&ctx, &commands, &trace);
    (report, trace)
}
