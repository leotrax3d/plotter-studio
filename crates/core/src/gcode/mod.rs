//! G-Code: erzeugen, einlesen, prüfen.

pub mod bgcode;
pub mod check;
pub mod coords;
pub mod emit;
pub mod parse;
pub mod trace;

use crate::doc::{Pen, PenJob};
use crate::geom::Rect;
use crate::method::{Cancelled, Control};
use crate::optimize::{self, optimize};
use crate::profile::Profile;
use check::{CheckContext, Report};
use rayon::prelude::*;
use std::time::Duration;
use trace::{Stats, Trace};

/// Fertige Datei samt dem, was beim Einlesen herauskam.
#[derive(Debug, Clone)]
pub struct Export {
    pub gcode: String,
    pub trace: Trace,
    pub report: Report,
    /// Stifte in Zeichenreihenfolge, passend zu [`trace::Stroke::pen`]
    pub pens: Vec<Pen>,
    /// Kennzahlen ohne Wegoptimierung
    pub before: Option<Stats>,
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
        before: None,
    }
}

/// Rechenzeit je Stift für die Feinarbeit an der Reihenfolge
const ORDER_LIMIT: Duration = Duration::from_secs(2);

/// Wie [`export`], vorher werden die Wege optimiert.
pub fn export_optimized(
    profile: &Profile,
    mut jobs: Vec<PenJob>,
    settings: &optimize::Settings,
    paper: Option<Rect>,
    date: &str,
    ctl: &Control,
) -> Result<Export, Cancelled> {
    ctl.check()?;
    let raw = emit::generate(profile, &jobs, date, None);
    let before = inspect(profile, &jobs, paper, &raw).1.stats();
    let home = coords::nozzle_to_pen(profile.change_pos, profile.offset);
    jobs.par_iter_mut().try_for_each(|job| {
        let lines = std::mem::take(&mut job.lines);
        job.lines = optimize(lines, settings, home, ORDER_LIMIT, ctl)?;
        Ok(())
    })?;
    jobs.retain(|j| !j.lines.is_empty());
    ctl.check()?;
    let mut e = export(profile, &jobs, paper, date);
    e.before = Some(before);
    Ok(e)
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
