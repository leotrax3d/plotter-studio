//! Leisten und Einstellungen rund um die Zeichenfläche.

use crate::app::{Stage, Studio};
use crate::{calibrate, text, theme};
use eframe::egui::{self, Align, DragValue, Layout, Panel, RichText, ScrollArea};
use plotter_core::gcode::emit::format_duration;
use plotter_core::geom::length;
use plotter_core::profile::Profile;
use std::ops::RangeInclusive;

pub(crate) fn heading(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(title).strong().size(14.0));
}

fn mm(ui: &mut egui::Ui, v: &mut f64, range: RangeInclusive<f64>) -> bool {
    number(ui, v, range, " mm", 0.5)
}

pub(crate) fn number(
    ui: &mut egui::Ui,
    v: &mut f64,
    range: RangeInclusive<f64>,
    unit: &str,
    speed: f64,
) -> bool {
    let w = DragValue::new(v)
        .range(range)
        .speed(speed)
        .max_decimals(2)
        .suffix(unit);
    ui.add_sized([82.0, 24.0], w).changed()
}

/// Beschriftung links, Eingabe rechts.
pub(crate) fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui) -> bool) -> bool {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(theme::MUTED));
        // Der Name macht die Eingaben für Bildschirmleser verständlich.
        ui.name_inputs(label, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), add)
                .inner
        })
    })
    .inner
}

pub fn top(app: &mut Studio, ui: &mut egui::Ui) {
    Panel::top("top").exact_size(46.0).show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.label(RichText::new(text::APP).strong().size(16.0));
            ui.add_space(18.0);
            for (stage, label) in [
                (Stage::Image, text::STAGE_IMAGE),
                (Stage::Preview, text::STAGE_PREVIEW),
                (Stage::Export, text::STAGE_EXPORT),
            ] {
                let label = RichText::new(label).size(14.0);
                if ui.selectable_label(app.stage == stage, label).clicked() {
                    app.set_stage(stage);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(text::PROFILE).clicked() {
                    app.profile_open = true;
                }
                let on = app.stage == Stage::Calibrate;
                if ui.selectable_label(on, text::CALIBRATE).clicked() {
                    app.set_stage(if on { Stage::Image } else { Stage::Calibrate });
                }
                if ui.button(text::FIT).on_hover_text("F").clicked() {
                    app.view.fit();
                }
            });
        });
    });
}

pub fn bottom(app: &mut Studio, ui: &mut egui::Ui) {
    Panel::bottom("bottom").exact_size(34.0).show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            if let Some(n) = &app.notice {
                let color = if n.error { theme::ERROR } else { theme::MUTED };
                ui.label(RichText::new(&n.text).color(color));
            } else {
                let a = app.project.profile.drawing_area();
                let t = text::drawing_area(a.width(), a.height());
                ui.label(RichText::new(t).color(theme::MUTED));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                match app.current_export() {
                    None => {
                        ui.label(text::STALE);
                    }
                    Some(_) if app.project.layers.is_empty() && app.stage != Stage::Calibrate => {}
                    Some(e) if e.report.blocked() => {
                        let t = text::blocked(e.report.errors().count());
                        ui.label(RichText::new(t).color(theme::ERROR));
                    }
                    Some(e) => {
                        let t = format_duration(e.trace.total_time());
                        ui.label(format!("{} {t}", text::STAT_TIME));
                    }
                }
            });
        });
    });
}

pub fn left(app: &mut Studio, ui: &mut egui::Ui) {
    Panel::left("left")
        .default_size(230.0)
        .size_range(190.0..=340.0)
        .show(ui, |ui| {
            ui.add_space(4.0);
            let import = egui::Button::new(text::IMPORT);
            let import = ui.add_sized([ui.available_width(), 32.0], import);
            if import.on_hover_text(text::IMPORT_HINT).clicked() {
                app.jobs.open_dialog(ui.ctx(), app.tolerance);
            }
            heading(ui, text::LAYERS);
            let mut delete = None;
            let mut changed = false;
            let mut open_image = false;
            ScrollArea::vertical().show(ui, |ui| {
                // Oben liegt, was zuletzt gezeichnet wird.
                for l in app.project.layers.iter_mut().rev() {
                    ui.horizontal(|ui| {
                        let eye = ui.name_inputs(text::SHOW, |ui| ui.checkbox(&mut l.visible, ""));
                        changed |= eye.on_hover_text(text::SHOW).changed();
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let x = ui.small_button("×").on_hover_text(text::DELETE);
                            if x.clicked() {
                                delete = Some(l.id);
                            }
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                let on = app.selected == Some(l.id);
                                let b = egui::Button::selectable(on, l.name.as_str()).truncate();
                                if ui.add(b).clicked() {
                                    app.selected = Some(l.id);
                                    open_image = true;
                                }
                            });
                        });
                    });
                }
            });
            if open_image {
                app.set_stage(Stage::Image);
            }
            if changed {
                app.touch();
            }
            if let Some(id) = delete {
                app.delete_layer(id);
            }
        });
}

pub fn right(app: &mut Studio, ui: &mut egui::Ui) {
    Panel::right("right")
        .default_size(300.0)
        .size_range(270.0..=420.0)
        .show(ui, |ui| {
            ScrollArea::vertical().show(ui, |ui| match app.stage {
                Stage::Image => {
                    selection(app, ui);
                    ui.separator();
                    paper(app, ui);
                    ui.separator();
                    pen(app, ui);
                }
                Stage::Preview => stats(app, ui),
                Stage::Export => report(app, ui),
                Stage::Calibrate => calibrate::show(app, ui),
            });
        });
}

fn selection(app: &mut Studio, ui: &mut egui::Ui) {
    heading(ui, text::SELECTION);
    let target = app.usable();
    let Some(l) = app.selected_layer() else {
        ui.label(RichText::new(text::NO_SELECTION).color(theme::MUTED));
        return;
    };
    ui.label(&l.name);
    let mut changed = false;
    // Eingaben stehen in umgekehrter Reihenfolge, weil die Zeile von rechts gefüllt wird.
    changed |= row(ui, text::POSITION, |ui| {
        let y = mm(ui, &mut l.placement.center.y, -1000.0..=1000.0);
        mm(ui, &mut l.placement.center.x, -1000.0..=1000.0) || y
    });
    let size = l.size();
    let mut new = size;
    row(ui, text::SIZE, |ui| {
        let h = mm(ui, &mut new.y, 0.1..=2000.0);
        mm(ui, &mut new.x, 0.1..=2000.0) || h
    });
    // Seitenverhältnis bleibt erhalten
    let k = if new.x != size.x && size.x > 0.0 {
        new.x / size.x
    } else if new.y != size.y && size.y > 0.0 {
        new.y / size.y
    } else {
        1.0
    };
    if (k - 1.0).abs() > 1e-9 {
        l.placement.scale = l.placement.scale * k;
        changed = true;
    }
    changed |= row(ui, text::ROTATION, |ui| {
        number(ui, &mut l.placement.rotation, -360.0..=360.0, "°", 1.0)
    });
    if ui.button(text::FIT_PAPER).clicked()
        && let Some(b) = l.placed_bounds()
    {
        let k = (target.width() / b.width().max(1e-6)).min(target.height() / b.height().max(1e-6));
        l.placement.scale = l.placement.scale * k;
        if let Some(b) = l.placed_bounds() {
            l.placement.center = l.placement.center + (target.center() - b.center());
        }
        changed = true;
    }
    if changed {
        app.touch();
    }
}

fn paper(app: &mut Studio, ui: &mut egui::Ui) {
    heading(ui, text::PAPER);
    let mut changed = false;
    let p = &mut app.project.paper;
    ui.horizontal(|ui| {
        for (name, long, short) in [
            ("A4", 297.0, 210.0),
            ("A5", 210.0, 148.0),
            ("A6", 148.0, 105.0),
        ] {
            let on = p.width.max(p.height) == long && p.width.min(p.height) == short;
            if ui.selectable_label(on, name).clicked() {
                let landscape = p.width >= p.height;
                (p.width, p.height) = if landscape {
                    (long, short)
                } else {
                    (short, long)
                };
                changed = true;
            }
        }
        let mut landscape = p.width >= p.height;
        if ui.checkbox(&mut landscape, text::LANDSCAPE).changed() {
            std::mem::swap(&mut p.width, &mut p.height);
            changed = true;
        }
    });
    changed |= row(ui, text::SIZE, |ui| {
        let h = mm(ui, &mut p.height, 10.0..=1000.0);
        mm(ui, &mut p.width, 10.0..=1000.0) || h
    });
    changed |= row(ui, text::PAPER_ORIGIN, |ui| {
        let y = mm(ui, &mut p.origin.y, -500.0..=500.0);
        mm(ui, &mut p.origin.x, -500.0..=500.0) || y
    });
    let (r, profile) = (p.rect(), &app.project.profile);
    let a = profile.drawing_area();
    if !profile.bed().contains_rect(&r, 0.001) {
        let t = text::paper_bigger_than_bed(profile.bed_w, profile.bed_h);
        ui.label(RichText::new(t).color(theme::ERROR));
    }
    if !a.contains_rect(&r, 0.001) {
        let t = text::paper_too_big(a.width(), a.height());
        ui.label(RichText::new(t).color(theme::WARN));
    }
    if changed {
        app.touch();
    }
}

fn pen(app: &mut Studio, ui: &mut egui::Ui) {
    heading(ui, text::PEN);
    let mut changed = false;
    if let Some(p) = app.project.pens.first_mut() {
        changed |= row(ui, text::NAME, |ui| {
            let e = egui::TextEdit::singleline(&mut p.name).desired_width(150.0);
            ui.add(e).changed()
        });
        changed |= row(ui, text::COLOR, |ui| {
            ui.color_edit_button_srgb(&mut p.color).changed()
        });
        changed |= row(ui, text::WIDTH, |ui| {
            number(ui, &mut p.width, 0.05..=20.0, " mm", 0.02)
        });
        changed |= row(ui, text::SPEED, |ui| {
            number(ui, &mut p.speed, 1.0..=350.0, " mm/s", 1.0)
        });
    }
    ui.separator();
    row(ui, text::TOLERANCE, |ui| {
        number(ui, &mut app.tolerance, 0.005..=2.0, " mm", 0.005)
    });
    ui.label(
        RichText::new(text::TOLERANCE_HINT)
            .small()
            .color(theme::MUTED),
    );
    if changed {
        app.touch();
    }
}

fn stats(app: &mut Studio, ui: &mut egui::Ui) {
    heading(ui, text::STAGE_PREVIEW);
    ui.label(RichText::new(text::PREVIEW_HINT).color(theme::MUTED));
    ui.checkbox(&mut app.show_travel, text::SHOW_TRAVEL);
    ui.separator();
    let Some(e) = app.current_export() else {
        ui.label(text::STALE);
        return;
    };
    let draw: f64 = e.trace.strokes.iter().map(|s| length(&s.points)).sum();
    let travel: f64 = e.trace.travels.iter().map(|(a, b)| a.dist(*b)).sum();
    for (label, value) in [
        (text::STAT_DRAW, format!("{:.2} m", draw / 1000.0)),
        (text::STAT_TRAVEL, format!("{:.2} m", travel / 1000.0)),
        (text::STAT_LIFTS, e.trace.strokes.len().to_string()),
        (text::STAT_TIME, format_duration(e.trace.total_time())),
    ] {
        row(ui, label, |ui| {
            ui.label(value);
            false
        });
    }
}

pub(crate) fn report(app: &mut Studio, ui: &mut egui::Ui) {
    heading(ui, text::REPORT);
    let Some(e) = app.current_export() else {
        ui.label(text::STALE);
        return;
    };
    let ok = !e.report.blocked();
    if ok {
        ui.label(RichText::new(text::ALL_GOOD).color(theme::OK));
    } else {
        ui.label(RichText::new(text::BLOCKED).color(theme::ERROR).strong());
    }
    let lines: Vec<&str> = e.gcode.lines().collect();
    let errors = e.report.errors().map(|i| (i, theme::ERROR));
    let warnings = e.report.warnings().map(|i| (i, theme::WARN));
    for (issue, color) in errors.chain(warnings) {
        ui.add_space(4.0);
        ui.label(RichText::new(text::issue(&issue.kind)).color(color));
        let mut detail = Vec::new();
        if let Some(n) = issue.line {
            detail.push(text::line(n));
            detail.extend(lines.get(n - 1).map(|l| (*l).to_string()));
        }
        if issue.more > 0 {
            detail.push(text::more(issue.more));
        }
        if !detail.is_empty() {
            ui.label(
                RichText::new(detail.join("  ·  "))
                    .small()
                    .color(theme::MUTED),
            );
        }
    }
    ui.add_space(8.0);
    let save = egui::Button::new(RichText::new(text::SAVE_GCODE).strong())
        .min_size(egui::vec2(ui.available_width(), 34.0));
    let clicked = ui.add_enabled(ok, save).on_hover_text("Strg+E").clicked();
    ui.separator();
    heading(ui, text::BEFORE_START);
    for (i, t) in text::BEFORE_START_LIST.iter().enumerate() {
        ui.label(format!("{}. {t}", i + 1));
    }
    if clicked {
        let ctx = ui.ctx().clone();
        app.save_gcode(&ctx);
    }
}

pub fn profile_window(app: &mut Studio, ctx: &egui::Context) {
    if !app.profile_open {
        return;
    }
    let mut changed = false;
    let mut close = false;
    let modal = egui::Modal::new(egui::Id::unique("profile")).show(ctx, |ui| {
        ui.set_width(520.0);
        ui.label(RichText::new(text::PROFILE_TITLE).strong().size(17.0));
        ui.horizontal(|ui| {
            ui.selectable_value(&mut app.profile_tab, 0, text::TAB_MACHINE);
            ui.selectable_value(&mut app.profile_tab, 1, text::TAB_TEMPLATES);
            ui.selectable_value(&mut app.profile_tab, 2, text::TAB_FILES);
        });
        ui.separator();
        let height = (ui.ctx().content_rect().height() - 220.0).max(200.0);
        ScrollArea::vertical().max_height(height).show(ui, |ui| {
            changed = match app.profile_tab {
                0 => machine(&mut app.project.profile, ui),
                1 => templates(&mut app.project.profile, ui),
                _ => {
                    profile_files(app, ui);
                    false
                }
            };
        });
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button(text::RESET).clicked() {
                app.project.profile = Profile::default();
                changed = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = ui.button(text::CLOSE).clicked();
            });
        });
    });
    if close || modal.should_close() {
        app.profile_open = false;
    }
    if changed {
        app.touch();
    }
}

fn profile_files(app: &mut Studio, ui: &mut egui::Ui) {
    ui.label(RichText::new(text::PROFILE_HINT).color(theme::MUTED));
    ui.horizontal(|ui| {
        if ui.button(text::PROFILE_STORE).clicked() {
            app.store_profile();
        }
        if ui.button(text::PROFILE_IMPORT).clicked() {
            app.jobs.import_profile(ui.ctx());
        }
        if ui.button(text::PROFILE_EXPORT).clicked() {
            app.jobs
                .export_profile(ui.ctx(), app.project.profile.clone());
        }
    });
    heading(ui, text::PROFILE_SAVED);
    if app.profiles.is_empty() {
        ui.label(RichText::new(text::PROFILE_NONE).color(theme::MUTED));
    }
    let mut load = None;
    for (path, name) in &app.profiles {
        ui.horizontal(|ui| {
            ui.label(name);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(text::PROFILE_LOAD).clicked() {
                    load = Some((path.clone(), name.clone()));
                }
            });
        });
    }
    if let Some((path, name)) = load {
        app.load_profile(&path, &name);
    }
}

fn machine(p: &mut Profile, ui: &mut egui::Ui) -> bool {
    let mut c = false;
    c |= row(ui, text::NAME, |ui| {
        ui.text_edit_singleline(&mut p.name).changed()
    });
    c |= row(ui, text::BED, |ui| {
        let h = mm(ui, &mut p.bed_h, 10.0..=1000.0);
        mm(ui, &mut p.bed_w, 10.0..=1000.0) || h
    });
    c |= row(ui, text::Z_MAX, |ui| mm(ui, &mut p.z_max, 10.0..=1000.0));
    c |= row(ui, text::OFFSET, |ui| {
        let y = mm(ui, &mut p.offset.y, -150.0..=150.0);
        mm(ui, &mut p.offset.x, -150.0..=150.0) || y
    });
    c |= row(ui, text::MIN_Y, |ui| {
        mm(ui, &mut p.min_nozzle_y, 0.0..=500.0)
    });
    let a = p.drawing_area();
    let t = text::drawing_area(a.width(), a.height());
    ui.label(RichText::new(t).color(theme::ACCENT));
    ui.separator();
    c |= row(ui, text::CONTACT, |ui| {
        number(ui, &mut p.contact_z, 0.0..=50.0, " mm", 0.05)
    });
    c |= row(ui, text::PRESS, |ui| {
        number(ui, &mut p.press, 0.0..=10.0, " mm", 0.05)
    });
    c |= row(ui, text::LIFT, |ui| {
        number(ui, &mut p.lift, 0.0..=50.0, " mm", 0.05)
    });
    c |= row(ui, text::SPRING, |ui| {
        number(ui, &mut p.spring_travel, 0.0..=20.0, " mm", 0.1)
    });
    ui.label(RichText::new(text::heights(p.z_down(), p.z_up())).color(theme::ACCENT));
    ui.separator();
    c |= row(ui, text::CHANGE_POS, |ui| {
        let y = mm(ui, &mut p.change_pos.y, 0.0..=1000.0);
        mm(ui, &mut p.change_pos.x, 0.0..=1000.0) || y
    });
    c |= row(ui, text::CHANGE_Z, |ui| {
        mm(ui, &mut p.change_z, 0.0..=1000.0)
    });
    ui.separator();
    c |= row(ui, text::TRAVEL_SPEED, |ui| {
        number(ui, &mut p.travel_speed, 1.0..=350.0, " mm/s", 1.0)
    });
    c |= row(ui, text::Z_SPEED, |ui| {
        number(ui, &mut p.z_speed, 1.0..=30.0, " mm/s", 0.5)
    });
    c |= row(ui, text::ACCEL, |ui| {
        number(ui, &mut p.accel, 50.0..=20000.0, " mm/s²", 50.0)
    });
    c
}

fn templates(p: &mut Profile, ui: &mut egui::Ui) -> bool {
    let mut c = false;
    ui.label(RichText::new(text::PLACEHOLDERS).color(theme::MUTED));
    for (label, code) in [
        (text::START_CODE, &mut p.start_code),
        (text::CHANGE_CODE, &mut p.change_code),
        (text::END_CODE, &mut p.end_code),
    ] {
        heading(ui, label);
        let edit = egui::TextEdit::multiline(code)
            .code_editor()
            .desired_rows(4)
            .desired_width(f32::INFINITY);
        c |= ui.name_inputs(label, |ui| ui.add(edit).changed());
    }
    c
}
