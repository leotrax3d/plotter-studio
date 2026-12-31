//! Kalibrier-Assistent: Testdatei erzeugen, Ergebnis eintragen.

use crate::app::Studio;
use crate::panels::report;
use crate::widgets::{FINE, pair, row, section, segments, slider, value, wide_button};
use crate::{text, theme};
use eframe::egui::{self, RichText};
use plotter_core::calib::{self, HeightTest, SQUARE, Step};
use plotter_core::doc::{Pen, PenJob, Project};
use plotter_core::geom::{Point, pt};
use plotter_core::profile::HeightMode;

#[derive(Debug, Clone, Copy)]
pub struct Calibration {
    pub step: Step,
    pub test: HeightTest,
    pub visible: usize,
    /// Gemessene Mitte des Kreuzes, `None` bis zur ersten Eingabe
    pub cross: Option<Point>,
    pub square: Point,
}

impl Default for Calibration {
    fn default() -> Self {
        Self {
            step: Step::Height,
            test: HeightTest::default(),
            visible: 0,
            cross: None,
            square: pt(SQUARE, SQUARE),
        }
    }
}

impl Calibration {
    pub fn jobs(&self, project: &Project) -> Vec<PenJob> {
        let pen = project.pens.first().cloned().unwrap_or_else(Pen::default);
        calib::jobs(self.step, &self.test, &project.profile, &pen)
    }
}

pub fn show(app: &mut Studio, ui: &mut egui::Ui) {
    section(ui, text::CAL_TEST, |ui| {
        if segments(ui, &mut app.calibration.step, &text::CAL_STEPS) {
            app.touch();
        }
        if app.calibration.step == Step::Height {
            height_settings(app, ui);
        }
    });
    // Beim Einstellen und Antasten gibt es nichts auszuwerten.
    let fixed = app.project.profile.height == HeightMode::Fixed;
    if fixed || app.calibration.step != Step::Height {
        section(ui, text::CAL_EVALUATE, |ui| {
            ui.label(text::cal_task(app.calibration.step));
            match app.calibration.step {
                Step::Height => height(app, ui),
                Step::Offset => offset(app, ui),
                Step::Border => {}
                Step::Scale => scale(app, ui),
            }
        });
    }
    report(app, ui);
}

fn height_settings(app: &mut Studio, ui: &mut egui::Ui) {
    let p = &mut app.project.profile;
    let mut c = segments(ui, &mut p.height, &text::HEIGHT_MODES);
    if p.height != HeightMode::Fixed {
        c |= value(ui, text::GAP, &mut p.gap, 0.5..=5.0, &FINE);
        c |= value(ui, text::PRESS, &mut p.press, 0.0..=5.0, &FINE);
        if c {
            app.touch();
        }
        return;
    }
    let t = &mut app.calibration.test;
    c |= value(ui, text::CAL_FROM, &mut t.above, 0.5..=10.0, &FINE);
    c |= value(ui, text::CAL_TO, &mut t.below, 0.0..=4.0, &FINE);
    c |= value(ui, text::CAL_STEP, &mut t.step, 0.05..=1.0, &FINE);
    let z = t.heights(&app.project.profile);
    if let (Some(first), Some(last)) = (z.first(), z.last()) {
        row(ui, text::RESULT, |ui| {
            ui.label(text::cal_heights(z.len(), *first, *last))
        });
    }
    if c {
        app.touch();
    }
}

fn height(app: &mut Studio, ui: &mut egui::Ui) {
    let cal = &mut app.calibration;
    let total = cal.test.heights(&app.project.profile).len();
    cal.visible = cal.visible.min(total);
    slider(ui, text::CAL_VISIBLE, &mut cal.visible, 0..=total, 0, "");
    let contact = cal.test.contact(&app.project.profile, cal.visible);
    if let Some(z) = contact {
        row(ui, text::CAL_CONTACT, |ui| ui.label(text::z(z)));
    } else if cal.visible > 0 {
        ui.label(RichText::new(text::CAL_ALL_VISIBLE).color(theme::WARN));
    }
    if wide_button(ui, text::CAL_APPLY, false, contact.is_some()).clicked()
        && let Some(z) = contact
    {
        app.project.profile.contact_z = z;
        // Der nächste Test liegt um den neuen Wert, die alte Zählung gilt nicht mehr.
        app.calibration.visible = 0;
        app.touch();
    }
}

fn offset(app: &mut Studio, ui: &mut egui::Ui) {
    let target = calib::cross_center(&app.project.profile);
    let mut m = app.calibration.cross.unwrap_or(target);
    row(ui, text::CAL_TARGET, |ui| {
        ui.label(text::xy(target.x, target.y))
    });
    let v = [&mut m.x, &mut m.y];
    if pair(ui, text::CAL_MEASURED, ["X", "Y"], v, 0.0..=1000.0, &FINE) {
        app.calibration.cross = Some(m);
    }
    let new = calib::corrected_offset(&app.project.profile, target, m);
    row(ui, text::CAL_OFFSET, |ui| ui.label(text::xy(new.x, new.y)));
    if wide_button(ui, text::CAL_APPLY, false, m != target).clicked() {
        app.project.profile.offset = new;
        // Nicht zweimal anwenden
        app.calibration.cross = None;
        app.touch();
    }
}

fn scale(app: &mut Studio, ui: &mut egui::Ui) {
    let s = &mut app.calibration.square;
    let v = [&mut s.x, &mut s.y];
    pair(ui, text::CAL_MEASURED, ["X", "Y"], v, 10.0..=200.0, &FINE);
    let (x, y) = (s.x / SQUARE * 100.0 - 100.0, s.y / SQUARE * 100.0 - 100.0);
    // Genauer als 0,3 mm auf 100 mm lässt sich mit dem Lineal kaum messen.
    let good = x.abs() <= 0.3 && y.abs() <= 0.3;
    let color = if good { theme::OK } else { theme::WARN };
    row(ui, text::CAL_DEVIATION, |ui| {
        ui.label(RichText::new(text::percent(x, y)).color(color))
    });
}
