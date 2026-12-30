//! Kalibrier-Assistent: Testdatei erzeugen, Ergebnis eintragen.

use crate::app::Studio;
use crate::panels::{heading, number, report, row};
use crate::{text, theme};
use eframe::egui::{self, RichText};
use plotter_core::calib::{self, HeightTest, SQUARE, Step};
use plotter_core::doc::{Pen, PenJob, Project};
use plotter_core::geom::{Point, pt};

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
    heading(ui, text::CALIBRATE);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (step, label) in text::CAL_STEPS {
            if ui
                .selectable_label(app.calibration.step == step, label)
                .clicked()
            {
                app.calibration.step = step;
                app.touch();
            }
        }
    });
    ui.label(text::cal_intro(app.calibration.step));
    if app.calibration.step == Step::Height {
        height_settings(app, ui);
    }
    ui.separator();
    heading(ui, text::CAL_EVALUATE);
    match app.calibration.step {
        Step::Height => height(app, ui),
        Step::Offset => offset(app, ui),
        Step::Border => {
            ui.label(text::CAL_BORDER_DONE);
        }
        Step::Scale => scale(app, ui),
    }
    ui.separator();
    report(app, ui);
}

fn height_settings(app: &mut Studio, ui: &mut egui::Ui) {
    let t = &mut app.calibration.test;
    let mut c = row(ui, text::CAL_FROM, |ui| {
        number(ui, &mut t.above, 0.5..=10.0, " mm", 0.1)
    });
    c |= row(ui, text::CAL_TO, |ui| {
        number(ui, &mut t.below, 0.0..=4.0, " mm", 0.1)
    });
    c |= row(ui, text::CAL_STEP, |ui| {
        number(ui, &mut t.step, 0.05..=1.0, " mm", 0.05)
    });
    let z = t.heights(&app.project.profile);
    if let (Some(first), Some(last)) = (z.first(), z.last()) {
        let t = text::cal_heights(z.len(), *first, *last);
        ui.label(RichText::new(t).color(theme::MUTED));
    }
    if c {
        app.touch();
    }
}

fn height(app: &mut Studio, ui: &mut egui::Ui) {
    let cal = &mut app.calibration;
    let total = cal.test.heights(&app.project.profile).len();
    cal.visible = cal.visible.min(total);
    row(ui, text::CAL_VISIBLE, |ui| {
        ui.add(egui::DragValue::new(&mut cal.visible).range(0..=total))
            .changed()
    });
    match cal.test.contact(&app.project.profile, cal.visible) {
        Some(z) => {
            ui.label(RichText::new(text::cal_contact(z)).color(theme::ACCENT));
            if ui.button(text::CAL_APPLY).clicked() {
                app.project.profile.contact_z = z;
                // Der nächste Test liegt um den neuen Wert, die alte Zählung gilt nicht mehr.
                app.calibration.visible = 0;
                app.info(text::cal_contact(z));
                app.touch();
            }
        }
        None if cal.visible == 0 => {
            ui.label(RichText::new(text::CAL_NONE_VISIBLE).color(theme::MUTED));
        }
        None => {
            ui.label(RichText::new(text::CAL_ALL_VISIBLE).color(theme::WARN));
        }
    }
}

fn offset(app: &mut Studio, ui: &mut egui::Ui) {
    let target = calib::cross_center(&app.project.profile);
    ui.label(text::cal_target(target.x, target.y));
    let mut m = app.calibration.cross.unwrap_or(target);
    let changed = row(ui, text::CAL_MEASURED, |ui| {
        let y = number(ui, &mut m.y, 0.0..=1000.0, " mm", 0.1);
        number(ui, &mut m.x, 0.0..=1000.0, " mm", 0.1) || y
    });
    if changed {
        app.calibration.cross = Some(m);
    }
    let new = calib::corrected_offset(&app.project.profile, target, m);
    ui.label(RichText::new(text::cal_offset(new.x, new.y)).color(theme::ACCENT));
    let apply = egui::Button::new(text::CAL_APPLY);
    if ui.add_enabled(m != target, apply).clicked() {
        app.project.profile.offset = new;
        // Nicht zweimal anwenden
        app.calibration.cross = None;
        app.info(text::cal_offset(new.x, new.y));
        app.touch();
    }
}

fn scale(app: &mut Studio, ui: &mut egui::Ui) {
    let s = &mut app.calibration.square;
    row(ui, text::CAL_SIDES, |ui| {
        let y = number(ui, &mut s.y, 10.0..=200.0, " mm", 0.1);
        number(ui, &mut s.x, 10.0..=200.0, " mm", 0.1) || y
    });
    let (x, y) = (s.x / SQUARE * 100.0 - 100.0, s.y / SQUARE * 100.0 - 100.0);
    // Genauer als 0,3 mm auf 100 mm lässt sich mit dem Lineal kaum messen.
    if x.abs() <= 0.3 && y.abs() <= 0.3 {
        ui.label(RichText::new(text::CAL_SCALE_OK).color(theme::OK));
    } else {
        ui.label(RichText::new(text::cal_scale_off(x, y)).color(theme::WARN));
    }
}
