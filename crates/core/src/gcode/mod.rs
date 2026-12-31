//! G-Code: erzeugen, einlesen, prüfen.

pub mod bgcode;
pub mod check;
pub mod coords;
pub mod emit;
pub mod parse;
pub mod stops;
pub mod thumb;
pub mod trace;

use crate::doc::{Pen, PenJob, Plan};
use crate::geom::{Rect, bounds};
use crate::method::{Cancelled, Control};
use crate::optimize::optimize;
use crate::profile::Profile;
use check::{CheckContext, Report};
use rayon::prelude::*;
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
    let draft = emit::generate(profile, jobs, paper, date, None);
    let seconds = inspect(profile, jobs, paper, &draft).1.total_time();
    let gcode = emit::generate(profile, jobs, paper, date, Some(seconds));
    let (report, trace) = inspect(profile, jobs, paper, &gcode);
    Export {
        gcode,
        trace,
        report,
        pens: jobs.iter().map(|j| j.pen.clone()).collect(),
        before: None,
    }
}

/// Lässt den ersten Stift vorab um alles herumfahren, was gezeichnet wird.
fn set_probe(jobs: &mut [PenJob], on: bool) {
    let boxes = jobs.iter().filter_map(|j| bounds(&j.lines));
    let all = boxes.reduce(|a, b| a.union(&b));
    if let Some(first) = jobs.first_mut() {
        first.probe = all.filter(|_| on);
    }
}

/// Wie [`export`], vorher werden die Wege optimiert.
pub fn export_optimized(
    profile: &Profile,
    mut jobs: Vec<PenJob>,
    plan: &Plan,
    date: &str,
    ctl: &Control,
) -> Result<Export, Cancelled> {
    ctl.check()?;
    let add_marks = |jobs: &mut [PenJob]| {
        if jobs.len() > 1 {
            for j in jobs {
                j.lines.splice(0..0, plan.marks.iter().cloned());
            }
        }
    };
    let mut raw = jobs.clone();
    add_marks(&mut raw);
    set_probe(&mut raw, plan.probe);
    let text = emit::generate(profile, &raw, plan.paper, date, None);
    let before = inspect(profile, &raw, plan.paper, &text).1.stats();
    drop(raw);
    let home = coords::nozzle_to_pen(profile.change_pos, profile.offset);
    jobs.par_iter_mut().try_for_each(|job| {
        let lines = std::mem::take(&mut job.lines);
        job.lines = optimize(lines, &plan.optimize, home, ctl)?;
        Ok(())
    })?;
    jobs.retain(|j| !j.lines.is_empty());
    add_marks(&mut jobs);
    set_probe(&mut jobs, plan.probe);
    ctl.check()?;
    let mut e = export(profile, &jobs, plan.paper, date);
    e.before = Some(before);
    Ok(e)
}

/// Alles, was ab dem Zeitpunkt `time` noch zu zeichnen ist, als eigene vollständige Datei.
/// `None`, wenn nichts mehr übrig ist.
pub fn export_rest(
    profile: &Profile,
    e: &Export,
    time: f64,
    plan: &Plan,
    date: &str,
) -> Option<Export> {
    let mut jobs: Vec<PenJob> = e.pens.iter().cloned().map(PenJob::new).collect();
    for s in &e.trace.strokes {
        if let (Some(job), Some(line)) = (jobs.get_mut(s.pen), s.after(time)) {
            job.lines.push(line);
        }
    }
    jobs.retain(|j| !j.lines.is_empty());
    set_probe(&mut jobs, plan.probe);
    if let Some(first) = jobs.first_mut() {
        first.resume = true;
    }
    (!jobs.is_empty()).then(|| export(profile, &jobs, plan.paper, date))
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
    let trace = Trace::new(&commands, profile, &ctx.pen_z, &ctx.stops);
    let report = check::check(&ctx, &commands, &trace);
    (report, trace)
}
