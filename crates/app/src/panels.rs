//! Leisten rund um die Zeichenfläche.

use crate::app::{Stage, Studio};
use crate::widgets::{
    DEG, FINE, Icon, MM, MM_S, MM_S2, check, icon, pair, row, section, segments, slider, value,
    wide_button,
};
use crate::{calibrate, text, theme};
use eframe::egui::{self, Align, Color32, Frame, Layout, Panel, RichText, ScrollArea, Ui};
use plotter_core::doc::Layer;
use plotter_core::gcode::emit::format_duration;
use plotter_core::geom::length;
use plotter_core::method::{Method, contour, hatch};
use plotter_core::profile::Profile;
use plotter_core::raster::{Adjust, Threshold};

fn bar(margin: i8) -> Frame {
    Frame::new()
        .fill(theme::PANEL)
        .inner_margin(egui::Margin::symmetric(margin, 0))
}

fn muted(ui: &mut Ui, s: impl Into<String>) {
    ui.label(RichText::new(s).color(theme::MUTED));
}

pub fn top(app: &mut Studio, ui: &mut Ui) {
    let panel = Panel::top("top").exact_size(38.0).frame(bar(8));
    panel.show(ui, |ui| {
        let full = ui.max_rect();
        ui.horizontal_centered(|ui| {
            if ui.button(text::IMPORT).on_hover_text("Strg+O").clicked() {
                app.jobs.open_dialog(ui.ctx(), app.tolerance);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(text::PROFILE).clicked() {
                    app.profile_open = true;
                }
                let on = app.stage == Stage::Calibrate;
                let b = egui::Button::new(text::CALIBRATE).selected(on);
                if ui.add(b).clicked() {
                    app.set_stage(if on { Stage::Image } else { Stage::Calibrate });
                }
            });
        });
        // Arbeitsschritte mittig, unabhängig von der Breite der Knöpfe daneben
        let mut stage = app.stage;
        let size = egui::vec2(text::STAGES.len() as f32 * 92.0, 24.0);
        let rect = egui::Rect::from_center_size(full.center(), size);
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            if segments(ui, &mut stage, &text::STAGES) {
                app.set_stage(stage);
            }
        });
    });
}

pub fn bottom(app: &mut Studio, ui: &mut Ui) {
    let panel = Panel::bottom("bottom").exact_size(24.0).frame(bar(10));
    panel.show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            let (pos, zoom) = app.view.status();
            let pos = pos.map_or_else(String::new, |p| text::cursor(p.x, p.y));
            ui.add_sized(
                [130.0, 18.0],
                egui::Label::new(RichText::new(pos).color(theme::MUTED)),
            );
            muted(ui, text::zoom(zoom));
            ui.separator();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let empty = app.project.layers.is_empty() && app.stage != Stage::Calibrate;
                match app.current_export() {
                    _ if empty => {}
                    None => progress(app, ui),
                    Some(e) if e.report.blocked() => {
                        let t = text::blocked(e.report.errors().count());
                        ui.label(RichText::new(t).color(theme::ERROR));
                    }
                    Some(e) => {
                        ui.label(format_duration(e.trace.total_time()));
                    }
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if let Some(n) = &app.notice {
                        let color = if n.error { theme::ERROR } else { theme::MUTED };
                        let t = RichText::new(&n.text).color(color);
                        ui.add(egui::Label::new(t).truncate())
                            .on_hover_text(&n.text);
                    }
                });
            });
        });
    });
}

fn progress(app: &Studio, ui: &mut Ui) {
    let bar = egui::ProgressBar::new(app.progress().unwrap_or(1.0)).desired_height(6.0);
    ui.name_inputs(text::BUSY, |ui| ui.add_sized([120.0, 8.0], bar));
    // Der Fortschritt läuft in einem anderen Thread.
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(60));
}

pub fn left(app: &mut Studio, ui: &mut Ui) {
    let panel = Panel::left("left")
        .default_size(210.0)
        .size_range(160.0..=340.0)
        .frame(bar(0));
    panel.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        section(ui, text::LAYERS, |ui| layers(app, ui));
    });
}

fn layers(app: &mut Studio, ui: &mut Ui) {
    ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
    let mut delete = None;
    let mut select = None;
    let mut changed = false;
    ScrollArea::vertical().show(ui, |ui| {
        // Oben liegt, was zuletzt gezeichnet wird.
        for l in app.project.layers.iter_mut().rev() {
            ui.horizontal(|ui| {
                if icon(ui, Icon::Eye(l.visible), text::SHOW).clicked() {
                    l.visible = !l.visible;
                    changed = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon(ui, Icon::Trash, text::DELETE).clicked() {
                        delete = Some(l.id);
                    }
                    let on = app.selected == Some(l.id);
                    let color = if l.visible { theme::TEXT } else { theme::MUTED };
                    let name =
                        RichText::new(&l.name).color(if on { Color32::WHITE } else { color });
                    let size = egui::vec2(ui.available_width(), 21.0);
                    ui.allocate_ui_with_layout(
                        size,
                        Layout::top_down_justified(Align::LEFT),
                        |ui| {
                            let b = egui::Button::selectable(on, name).truncate();
                            if ui.add(b).clicked() {
                                select = Some(l.id);
                            }
                        },
                    );
                });
            });
        }
    });
    if select.is_some() {
        app.selected = select;
        if !matches!(app.stage, Stage::Image | Stage::Lines) {
            app.set_stage(Stage::Image);
        }
    }
    if changed {
        app.touch();
    }
    if let Some(id) = delete {
        app.delete_layer(id);
    }
}

pub fn right(app: &mut Studio, ui: &mut Ui) {
    let panel = Panel::right("right")
        .default_size(290.0)
        .size_range(260.0..=420.0)
        .frame(bar(0));
    panel.show(ui, |ui| {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            match app.stage {
                Stage::Image => {
                    transform(app, ui);
                    adjust(app, ui);
                    paper(app, ui);
                }
                Stage::Lines => {
                    method(app, ui);
                    pen(app, ui);
                }
                Stage::Preview => preview(app, ui),
                Stage::Export => report(app, ui),
                Stage::Calibrate => calibrate::show(app, ui),
            }
        });
    });
}

fn transform(app: &mut Studio, ui: &mut Ui) {
    let target = app.usable();
    let mut changed = false;
    if let Some(l) = app.selected_layer() {
        section(ui, text::TRANSFORM, |ui| {
            let c = &mut l.placement.center;
            let r = -1000.0..=1000.0;
            changed |= pair(ui, text::POSITION, ["X", "Y"], [&mut c.x, &mut c.y], r, &MM);
            changed |= resize(l, ui);
            let a = &mut l.placement.rotation;
            changed |= value(ui, text::ROTATION, a, -360.0..=360.0, &DEG);
            if wide_button(ui, text::FIT_PAPER, false, true).clicked() {
                l.fit_into(target);
                changed = true;
            }
        });
    }
    if changed {
        app.touch();
    }
}

/// Breite und Höhe, das Seitenverhältnis bleibt.
fn resize(l: &mut Layer, ui: &mut Ui) -> bool {
    let size = l.size();
    let mut new = size;
    let v = [&mut new.x, &mut new.y];
    if !pair(ui, text::SIZE, ["B", "H"], v, 0.1..=2000.0, &MM) {
        return false;
    }
    let k = if new.x != size.x {
        new.x / size.x
    } else {
        new.y / size.y
    };
    if !(k.is_finite() && k > 0.0) {
        return false;
    }
    l.placement.scale = l.placement.scale * k;
    true
}

fn adjust(app: &mut Studio, ui: &mut Ui) {
    let threshold = app.selected.and_then(|id| app.used_threshold(id));
    let Some(image) = app.selected_layer().and_then(|l| l.image.as_mut()) else {
        return;
    };
    let a = &mut image.adjust;
    let before = *a;
    section(ui, text::GEOMETRY, |ui| {
        for (label, v) in text::CROP.iter().zip(&mut a.crop) {
            let mut p = *v * 100.0;
            if slider(ui, label, &mut p, 0.0..=90.0, 0, " %") {
                *v = p / 100.0;
            }
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let w = (ui.available_width() - 12.0) / 4.0;
            let mut button = |label: &str, on: bool| {
                let b = egui::Button::new(label).selected(on);
                ui.add_sized([w, 23.0], b).clicked()
            };
            if button(text::TURN_LEFT, false) {
                a.turns = (a.turns + 3) % 4;
            }
            if button(text::TURN_RIGHT, false) {
                a.turns = (a.turns + 1) % 4;
            }
            a.flip_h ^= button(text::FLIP_H, a.flip_h);
            a.flip_v ^= button(text::FLIP_V, a.flip_v);
        });
    });
    section(ui, text::TONES, |ui| {
        slider(ui, text::BRIGHTNESS, &mut a.brightness, -1.0..=1.0, 2, "");
        slider(ui, text::CONTRAST, &mut a.contrast, -1.0..=1.0, 2, "");
        slider(ui, text::GAMMA, &mut a.gamma, 0.2..=4.0, 2, "");
        slider(ui, text::BLACK, &mut a.black, 0.0..=0.99, 2, "");
        slider(ui, text::WHITE, &mut a.white, 0.01..=1.0, 2, "");
        slider(ui, text::BACKGROUND, &mut a.background, 0.5..=1.0, 2, "");
        check(ui, &mut a.invert, text::INVERT);
    });
    section(ui, text::DETAIL, |ui| {
        slider(ui, text::BLUR, &mut a.blur, 0.0..=30.0, 1, " px");
        slider(ui, text::SHARPEN, &mut a.sharpen, 0.0..=3.0, 2, "");
    });
    section(ui, text::THRESHOLD, |ui| {
        let mut mode = match a.threshold {
            Threshold::Off => 0,
            Threshold::Otsu => 1,
            Threshold::Fixed(_) => 2,
        };
        if segments(ui, &mut mode, &text::THRESHOLD_MODES) {
            a.threshold = match mode {
                0 => Threshold::Off,
                1 => Threshold::Otsu,
                _ => Threshold::Fixed(threshold.unwrap_or(0.5)),
            };
        }
        match &mut a.threshold {
            Threshold::Off => {}
            Threshold::Otsu => {
                row(ui, text::THRESHOLD_VALUE, |ui| {
                    ui.label(threshold.map_or_else(String::new, |t| format!("{t:.2}")));
                });
            }
            Threshold::Fixed(t) => {
                slider(ui, text::THRESHOLD_VALUE, t, 0.0..=1.0, 2, "");
            }
        }
    });
    egui::Frame::new().inner_margin(10).show(ui, |ui| {
        let edited = *a != Adjust::default();
        if wide_button(ui, text::RESET_IMAGE, false, edited).clicked() {
            *a = Adjust::default();
        }
    });
    if *a != before {
        app.touch();
    }
}

fn paper(app: &mut Studio, ui: &mut Ui) {
    let profile = app.project.profile.clone();
    let p = &mut app.project.paper;
    let before = *p;
    section(ui, text::PAPER, |ui| {
        let (long, short) = (p.width.max(p.height), p.width.min(p.height));
        let formats = [(297.0, 210.0), (210.0, 148.0), (148.0, 105.0)];
        let mut format = formats
            .iter()
            .position(|f| *f == (long, short))
            .unwrap_or(3);
        if segments(ui, &mut format, &text::FORMATS)
            && let Some(&(l, s)) = formats.get(format)
        {
            (p.width, p.height) = if p.width >= p.height { (l, s) } else { (s, l) };
        }
        let mut wide = p.width >= p.height;
        if segments(ui, &mut wide, &text::ORIENTATION) {
            std::mem::swap(&mut p.width, &mut p.height);
        }
        let v = [&mut p.width, &mut p.height];
        pair(ui, text::SIZE, ["B", "H"], v, 10.0..=1000.0, &MM);
        let v = [&mut p.origin.x, &mut p.origin.y];
        pair(ui, text::POSITION, ["X", "Y"], v, -500.0..=500.0, &MM);
        let (r, a) = (p.rect(), profile.drawing_area());
        if !profile.bed().contains_rect(&r, 0.001) {
            let t = text::bigger_than_bed(profile.bed_w, profile.bed_h, a.width(), a.height());
            ui.label(RichText::new(t).color(theme::ERROR));
        } else if !a.contains_rect(&r, 0.001) {
            let t = text::bigger_than_area(a.width(), a.height());
            ui.label(RichText::new(t).color(theme::WARN));
        }
    });
    if app.project.paper != before {
        app.touch();
    }
}

fn method(app: &mut Studio, ui: &mut Ui) {
    let count = app.selected_layer().map(|l| l.lines.len());
    let Some(count) = count else {
        return;
    };
    let mut changed = false;
    let mut underlay = app.show_image;
    if let Some(image) = app.selected_layer().and_then(|l| l.image.as_mut()) {
        let before = image.method;
        section(ui, text::METHOD, |ui| {
            let mut kind = match image.method {
                Method::Contour(_) => 0,
                Method::Hatch(_) => 1,
            };
            if segments(ui, &mut kind, &text::METHODS) {
                image.method = match kind {
                    0 => Method::Contour(contour::Params::default()),
                    _ => Method::Hatch(hatch::Params::default()),
                };
            }
            match &mut image.method {
                Method::Contour(p) => {
                    slider(ui, text::LEVELS, &mut p.levels, 1..=16, 0, "");
                    value(ui, text::SIMPLIFY, &mut p.simplify, 0.01..=2.0, &FINE);
                    value(ui, text::MIN_LENGTH, &mut p.min_length, 0.0..=50.0, &MM);
                }
                Method::Hatch(p) => {
                    slider(ui, text::SPACING, &mut p.spacing, 0.3..=8.0, 2, " mm");
                    slider(ui, text::ANGLE, &mut p.angle, -90.0..=90.0, 0, "°");
                    slider(ui, text::LAYERS_TONE, &mut p.levels, 1..=8, 0, "");
                    value(ui, text::MIN_LENGTH, &mut p.min_length, 0.0..=50.0, &MM);
                    check(ui, &mut p.cross, text::CROSS);
                }
            }
            check(ui, &mut underlay, text::SHOW_IMAGE);
        });
        changed = image.method != before;
    }
    app.show_image = underlay;
    if changed {
        app.touch();
    }
    section(ui, text::RESULT, |ui| {
        row(ui, text::LINES, |ui| ui.label(count.to_string()));
    });
}

fn pen(app: &mut Studio, ui: &mut Ui) {
    let mut changed = false;
    if let Some(p) = app.project.pens.first_mut() {
        section(ui, text::PEN, |ui| {
            changed |= row(ui, text::NAME, |ui| {
                let w = ui.available_width();
                ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(w))
                    .changed()
            });
            changed |= row(ui, text::COLOR, |ui| {
                ui.color_edit_button_srgb(&mut p.color).changed()
            });
            changed |= value(ui, text::WIDTH, &mut p.width, 0.05..=20.0, &FINE);
            changed |= value(ui, text::SPEED, &mut p.speed, 1.0..=350.0, &MM_S);
        });
    }
    if changed {
        app.touch();
    }
}

fn preview(app: &mut Studio, ui: &mut Ui) {
    section(ui, text::DISPLAY, |ui| {
        check(ui, &mut app.show_travel, text::SHOW_TRAVEL);
    });
    section(ui, text::STATS, |ui| {
        let Some(e) = app.current_export() else {
            progress(app, ui);
            return;
        };
        let draw: f64 = e.trace.strokes.iter().map(|s| length(&s.points)).sum();
        let travel: f64 = e.trace.travels.iter().map(|(a, b)| a.dist(*b)).sum();
        for (label, value) in [
            (text::STAT_DRAW, text::metres(draw)),
            (text::STAT_TRAVEL, text::metres(travel)),
            (text::STAT_LIFTS, e.trace.strokes.len().to_string()),
            (text::STAT_TIME, format_duration(e.trace.total_time())),
        ] {
            row(ui, label, |ui| ui.label(value));
        }
    });
}

pub(crate) fn report(app: &mut Studio, ui: &mut Ui) {
    let mut save = false;
    section(ui, text::REPORT, |ui| {
        let Some(e) = app.current_export() else {
            progress(app, ui);
            return;
        };
        let ok = !e.report.blocked();
        if ok {
            ui.label(RichText::new(text::ALL_GOOD).color(theme::OK));
        }
        let lines: Vec<&str> = e.gcode.lines().collect();
        let errors = e.report.errors().map(|i| (i, theme::ERROR));
        let warnings = e.report.warnings().map(|i| (i, theme::WARN));
        for (issue, color) in errors.chain(warnings) {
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
                let t = RichText::new(detail.join("  ·  ")).small();
                ui.label(t.color(theme::MUTED));
            }
        }
        ui.add_space(4.0);
        save = wide_button(ui, text::SAVE_GCODE, true, ok)
            .on_hover_text("Strg+E")
            .clicked();
    });
    section(ui, text::BEFORE_START, |ui| {
        for t in text::BEFORE_START_LIST {
            ui.label(t);
        }
    });
    if save {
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
    let frame = Frame::window(&ctx.global_style()).inner_margin(0);
    let modal = egui::Modal::new(egui::Id::unique("profile")).frame(frame);
    let modal = modal.show(ctx, |ui| {
        ui.set_width(460.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        Frame::new().inner_margin(10).show(ui, |ui| {
            segments(ui, &mut app.profile_tab, &text::PROFILE_TABS);
        });
        let height = (ui.ctx().content_rect().height() - 180.0).clamp(200.0, 520.0);
        let scroll = ScrollArea::vertical()
            .max_height(height)
            .min_scrolled_height(height);
        scroll.show(ui, |ui| {
            changed = match app.profile_tab {
                0 => machine(&mut app.project.profile, ui),
                1 => templates(&mut app.project.profile, ui),
                _ => {
                    profile_files(app, ui);
                    false
                }
            };
        });
        Frame::new().inner_margin(10).show(ui, |ui| {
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
    });
    if close || modal.should_close() {
        app.profile_open = false;
    }
    if changed {
        app.touch();
    }
}

fn profile_files(app: &mut Studio, ui: &mut Ui) {
    section(ui, text::PROFILE_CURRENT, |ui| {
        ui.label(&app.project.profile.name);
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
    });
    let mut load = None;
    section(ui, text::PROFILE_SAVED, |ui| {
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
    });
    if let Some((path, name)) = load {
        app.load_profile(&path, &name);
    }
}

fn machine(p: &mut Profile, ui: &mut Ui) -> bool {
    let before = p.clone();
    section(ui, text::MACHINE, |ui| {
        row(ui, text::NAME, |ui| {
            let w = ui.available_width();
            ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(w));
        });
        let v = [&mut p.bed_w, &mut p.bed_h];
        pair(ui, text::BED, ["X", "Y"], v, 10.0..=1000.0, &MM);
        value(ui, text::Z_MAX, &mut p.z_max, 10.0..=1000.0, &MM);
        let v = [&mut p.offset.x, &mut p.offset.y];
        pair(ui, text::OFFSET, ["X", "Y"], v, -150.0..=150.0, &FINE);
        value(ui, text::MIN_Y, &mut p.min_nozzle_y, 0.0..=500.0, &MM);
        let a = p.drawing_area();
        row(ui, text::AREA, |ui| {
            ui.label(text::dimensions(a.width(), a.height()))
        });
    });
    section(ui, text::HEIGHTS, |ui| {
        value(ui, text::CONTACT, &mut p.contact_z, 0.0..=50.0, &FINE);
        value(ui, text::PRESS, &mut p.press, 0.0..=10.0, &FINE);
        value(ui, text::LIFT, &mut p.lift, 0.0..=50.0, &FINE);
        value(ui, text::SPRING, &mut p.spring_travel, 0.0..=20.0, &FINE);
        row(ui, text::RESULT, |ui| {
            ui.label(text::heights(p.z_down(), p.z_up()))
        });
    });
    section(ui, text::CHANGE, |ui| {
        let v = [&mut p.change_pos.x, &mut p.change_pos.y];
        pair(ui, text::NOZZLE, ["X", "Y"], v, 0.0..=1000.0, &MM);
        value(ui, text::BED_Z, &mut p.change_z, 0.0..=1000.0, &MM);
    });
    section(ui, text::SPEEDS, |ui| {
        value(
            ui,
            text::TRAVEL_SPEED,
            &mut p.travel_speed,
            1.0..=350.0,
            &MM_S,
        );
        value(ui, text::Z_SPEED, &mut p.z_speed, 1.0..=30.0, &MM_S);
        value(ui, text::ACCEL, &mut p.accel, 50.0..=20000.0, &MM_S2);
    });
    *p != before
}

fn templates(p: &mut Profile, ui: &mut Ui) -> bool {
    let mut c = false;
    for (label, code) in [
        (text::START_CODE, &mut p.start_code),
        (text::CHANGE_CODE, &mut p.change_code),
        (text::END_CODE, &mut p.end_code),
    ] {
        section(ui, label, |ui| {
            let edit = egui::TextEdit::multiline(code)
                .code_editor()
                .desired_rows(4)
                .desired_width(f32::INFINITY);
            c |= ui
                .name_inputs(label, |ui| ui.add(edit))
                .on_hover_text(text::PLACEHOLDERS)
                .changed();
        });
    }
    c
}
