//! Leisten rund um die Zeichenfläche.

use crate::app::{Pane, Stage, Studio, Tool};
use crate::canvas::ZOOM_STEP;
use crate::jobs::Wish;
use crate::session::Next;
use crate::widgets::{
    DEG, FINE, Icon, MM, MM_S, MM_S2, TIMES, check, icon, pair, row, section, segments, slider,
    swatch, toggle, tool, value, wide_button,
};
use crate::{calibrate, depth::depth, gallery::gallery, text, theme};
use eframe::egui::{self, Align, Color32, Frame, Layout, Panel, RichText, ScrollArea, Ui};
use plotter_core::doc::{ImageSource, Layer, Pen, PenKind};
use plotter_core::fill::Fill;
use plotter_core::gcode::emit::format_duration;
use plotter_core::gcode::trace::PenZ;
use plotter_core::method::effects::Effects;
use plotter_core::method::halftone::Shape;
use plotter_core::method::{Method, Preset, dots, halftone, mesh, sketch};
use plotter_core::profile::{HeightMode, Profile};
use plotter_core::raster::{Adjust, Brush, Threshold};

/// Überträgt nur die Felder, die sich gerade geändert haben.
macro_rules! copy_changed {
    ($to:expr, $now:expr, $before:expr; $($field:ident)*) => {
        $(if $now.$field != $before.$field {
            $to.$field = $now.$field;
        })*
    };
}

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
            file_menu(app, ui);
            edit_menu(app, ui);
            view_menu(app, ui);
            if ui.button(text::IMPORT).on_hover_text("Strg+I").clicked() {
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
                ui.separator();
                ui.spacing_mut().item_spacing.x = 1.0;
                ui.add_enabled_ui(!on, |ui| {
                    let split = app.panes.len();
                    if split > 1 {
                        let r = toggle(ui, Icon::Link, text::LINK_VIEWS, app.linked);
                        if r.on_hover_text(text::LINK_VIEWS).clicked() {
                            app.linked = !app.linked;
                        }
                    }
                    for (i, name) in text::VIEWS.into_iter().enumerate().rev() {
                        let r = toggle(ui, Icon::Panes(i + 1), name, split == i + 1);
                        if r.on_hover_text(name).clicked() && split != i + 1 {
                            app.set_pane_count(i + 1);
                        }
                    }
                });
            });
        });
        if app.panes.len() > 1 && app.stage != Stage::Calibrate {
            // Geteilt hat jedes Feld eigene Registerkarten.
            return;
        }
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

fn item(ui: &mut Ui, label: &str, keys: &str, enabled: bool) -> bool {
    let b = egui::Button::new(label).shortcut_text(keys);
    ui.add_enabled(enabled, b).clicked()
}

fn file_menu(app: &mut Studio, ui: &mut Ui) {
    ui.menu_button(text::FILE, |ui| {
        ui.set_min_width(230.0);
        let ctx = ui.ctx().clone();
        if item(ui, text::NEW, "Strg+N", true) {
            app.request(&ctx, Next::New);
        }
        if item(ui, text::OPEN, "Strg+O", true) {
            app.jobs.open_project(&ctx);
        }
        ui.separator();
        if item(ui, text::SAVE, "Strg+S", true) {
            app.save_project(&ctx, false);
        }
        if item(ui, text::SAVE_AS, "Strg+Umschalt+S", true) {
            app.save_project(&ctx, true);
        }
        ui.separator();
        if item(ui, text::IMPORT, "Strg+I", true) {
            app.jobs.open_dialog(&ctx, app.tolerance);
        }
        let ready = app.current_export().is_some();
        if item(ui, text::SAVE_GCODE, "Strg+E", ready) {
            app.save_gcode(&ctx);
        }
        ui.separator();
        if item(ui, text::QUIT, "", true) {
            app.request(&ctx, Next::Quit);
        }
    });
}

/// Enthält die Auswahl eine Gruppe?
fn grouped(app: &Studio) -> bool {
    let ids = app.selection();
    let mut all = app.project.layers.iter();
    all.any(|l| l.group.is_some() && ids.contains(&l.id))
}

fn edit_menu(app: &mut Studio, ui: &mut Ui) {
    ui.menu_button(text::EDIT, |ui| {
        ui.set_min_width(210.0);
        if item(ui, text::UNDO, "Strg+Z", app.session.can_undo()) {
            app.undo();
        }
        if item(ui, text::REDO, "Strg+Umschalt+Z", app.session.can_redo()) {
            app.redo();
        }
        ui.separator();
        let count = app.selection().len();
        if item(
            ui,
            text::SELECT_ALL,
            "Strg+A",
            !app.project.layers.is_empty(),
        ) {
            app.select_everything();
        }
        if item(ui, text::DUPLICATE, "Strg+D", count > 0) {
            app.duplicate();
        }
        if item(ui, text::DELETE, "Entf", !app.movable().is_empty()) {
            app.delete_selection();
        }
        ui.separator();
        if item(ui, text::GROUP, "Strg+G", count > 1) {
            app.group(true);
        }
        if item(ui, text::UNGROUP, "Strg+Umschalt+G", grouped(app)) {
            app.group(false);
        }
    });
}

fn view_menu(app: &mut Studio, ui: &mut Ui) {
    ui.menu_button(text::VIEW, |ui| {
        ui.set_min_width(210.0);
        if item(ui, text::ZOOM_IN, "+", true) {
            app.view.zoom_by(ZOOM_STEP);
        }
        if item(ui, text::ZOOM_OUT, "-", true) {
            app.view.zoom_by(1.0 / ZOOM_STEP);
        }
        if item(ui, text::ZOOM_FIT, "F", true) {
            app.view.fit();
        }
        ui.separator();
        for (i, (stage, name)) in text::STAGES.into_iter().enumerate() {
            let b = egui::Button::new(name)
                .shortcut_text(format!("Strg+{}", i + 1))
                .selected(app.stage == stage);
            if ui.add(b).clicked() {
                app.set_stage(stage);
            }
        }
        if app.stage == Stage::Calibrate {
            return;
        }
        ui.separator();
        for (i, name) in text::VIEWS.into_iter().enumerate() {
            let b = egui::Button::new(name).selected(app.panes.len() == i + 1);
            if ui.add(b).clicked() {
                app.set_pane_count(i + 1);
            }
        }
    });
}

pub fn bottom(app: &mut Studio, ui: &mut Ui) {
    let panel = Panel::bottom("bottom").exact_size(24.0).frame(bar(10));
    panel.show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            let (pos, zoom) = app.view.status();
            let other = |p: &Pane| p.view.status().0;
            let pos = pos.or_else(|| app.panes.iter().find_map(other));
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

/// Zeile einer Liste, füllt den Platz bis zu den Knöpfen rechts.
fn list_item(ui: &mut Ui, name: &str, on: bool, dim: bool) -> egui::Response {
    let color = match (on, dim) {
        (true, _) => Color32::WHITE,
        (_, true) => theme::MUTED,
        _ => theme::TEXT,
    };
    let size = egui::vec2(ui.available_width(), 21.0);
    let layout = Layout::top_down_justified(Align::LEFT);
    let b = egui::Button::selectable(on, RichText::new(name).color(color)).truncate();
    ui.allocate_ui_with_layout(size, layout, |ui| ui.add(b))
        .inner
}

fn layers(app: &mut Studio, ui: &mut Ui) {
    ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
    let mut select = None;
    let selection = app.selection();
    let mut changed = false;
    let height = (ui.available_height() - 34.0).max(60.0);
    ScrollArea::vertical().max_height(height).show(ui, |ui| {
        // Oben liegt, was zuletzt gezeichnet wird.
        for l in app.project.layers.iter_mut().rev() {
            ui.push_id(l.id, |ui| {
                ui.horizontal(|ui| {
                    if icon(ui, Icon::Eye(l.visible), text::SHOW).clicked() {
                        l.visible = !l.visible;
                        changed = true;
                    }
                    if icon(ui, Icon::Lock(l.locked), text::LOCK).clicked() {
                        l.locked = !l.locked;
                        changed = true;
                    }
                    if let Some(p) = app.project.pens.iter().find(|p| p.id == l.pen) {
                        swatch(ui, p.color);
                    }
                    if app.renaming == Some(l.id) {
                        let w = ui.available_width();
                        let edit = egui::TextEdit::singleline(&mut l.name).desired_width(w);
                        let r = ui.name_inputs(text::NAME, |ui| ui.add(edit));
                        changed |= r.changed();
                        if r.lost_focus() {
                            app.renaming = None;
                        } else {
                            r.request_focus();
                        }
                        return;
                    }
                    let r = list_item(ui, &l.name, selection.contains(&l.id), !l.visible);
                    if r.double_clicked() {
                        app.renaming = Some(l.id);
                    }
                    if r.clicked() {
                        select = Some(l.id);
                    }
                });
            });
        }
    });
    if let Some(id) = select {
        let m = ui.input(|i| i.modifiers);
        let at = |id: Option<u32>| app.project.layers.iter().position(|l| Some(l.id) == id);
        match (m.command, m.shift, at(app.selected).zip(at(Some(id)))) {
            (true, ..) => app.toggle_selected(id),
            (_, true, Some((a, b))) => {
                // Die bisherige Hauptauswahl bleibt der Anker.
                let range = &app.project.layers[a.min(b)..=a.max(b)];
                let mut ids: Vec<u32> = range.iter().map(|l| l.id).collect();
                ids.sort_by_key(|i| Some(*i) == app.selected);
                app.select_all(ids);
            }
            _ => app.selected = Some(id),
        }
        if !app.stages().any(Stage::edits) {
            app.set_stage(Stage::Image);
        }
    }
    if changed {
        app.touch();
    }
    if !app.project.layers.is_empty() {
        ui.add_space(4.0);
        layer_tools(app, ui);
    }
}

fn layer_tools(app: &mut Studio, ui: &mut Ui) {
    let at = app
        .selected
        .and_then(|id| app.project.layers.iter().position(|l| l.id == id));
    ui.add_enabled_ui(at.is_some(), |ui| {
        ui.horizontal(|ui| {
            let mut to = None;
            if icon(ui, Icon::Up, text::MOVE_UP).clicked() {
                to = at.map(|i| i + 1);
            }
            if icon(ui, Icon::Down, text::MOVE_DOWN).clicked() {
                to = at.and_then(|i| i.checked_sub(1));
            }
            if let (Some(i), Some(to)) = (at, to)
                && to < app.project.layers.len()
            {
                app.project.layers.swap(i, to);
                app.touch();
            }
            if icon(ui, Icon::Copy, text::DUPLICATE).clicked() {
                app.duplicate();
            }
            ui.add_enabled_ui(!app.movable().is_empty(), |ui| {
                if icon(ui, Icon::Trash, text::DELETE).clicked() {
                    app.delete_selection();
                }
            });
        });
    });
}

/// Schmale Werkzeugleiste links neben der Zeichenfläche
pub fn tools(app: &mut Studio, ui: &mut Ui) {
    let edits = app.stage.edits();
    // Geteilt bleibt die Leiste stehen, sonst springen die Felder beim Wechseln.
    if !edits && (app.panes.len() < 2 || app.stage == Stage::Calibrate) {
        return;
    }
    let frame = bar(3).inner_margin(egui::Margin::symmetric(3, 5));
    let panel = Panel::left("tools").exact_size(34.0).resizable(false);
    panel.frame(frame).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        if !edits {
            ui.disable();
        }
        for (kind, name, key) in text::TOOLS {
            if tool(ui, kind, name, key.name(), app.tool == kind).clicked() {
                app.set_tool(kind);
            }
        }
    });
}

fn text_settings(app: &mut Studio, ui: &mut Ui) {
    let focus = std::mem::take(&mut app.focus_text);
    let Some(l) = app.selected_layer() else {
        return;
    };
    let Some(t) = &mut l.text else {
        return;
    };
    let before = t.clone();
    section(ui, text::TEXT, |ui| {
        let edit = egui::TextEdit::multiline(&mut t.text)
            .desired_rows(3)
            .desired_width(f32::INFINITY);
        let r = ui.name_inputs(text::TEXT, |ui| ui.add(edit));
        if focus {
            r.request_focus();
        }
        row(ui, text::FONT, |ui| {
            let current = text::FONTS.iter().find(|f| f.0 == t.font);
            egui::ComboBox::from_id_salt("font")
                .width(ui.available_width())
                .selected_text(current.map_or("", |f| f.1))
                .show_ui(ui, |ui| {
                    for (font, name) in text::FONTS {
                        ui.selectable_value(&mut t.font, font, name);
                    }
                });
        });
        value(ui, text::CAP_HEIGHT, &mut t.size, 1.0..=200.0, &MM);
        value(ui, text::LINE_HEIGHT, &mut t.line_height, 0.5..=5.0, &TIMES);
        segments(ui, &mut t.align, &text::TEXT_ALIGN);
        let missing = t.lines().1;
        if !missing.is_empty() {
            ui.label(RichText::new(text::missing_glyphs(&missing)).color(theme::WARN));
        }
    });
    if *t != before {
        l.rebuild_text();
        app.touch();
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
                    let free = app.selected_layer().is_none_or(|l| !l.locked);
                    ui.add_enabled_ui(free, |ui| {
                        brush(app, ui);
                        if app.selection().len() > 1 {
                            transform_many(app, ui);
                        } else {
                            text_settings(app, ui);
                            transform(app, ui);
                            portrait(app, ui);
                            adjust(app, ui);
                        }
                    });
                    paper(app, ui);
                    snapping(app, ui);
                }
                Stage::Lines => {
                    brush(app, ui);
                    method(app, ui);
                    fill(app, ui);
                    layer_pen(app, ui);
                }
                Stage::Pens => {
                    pens(app, ui);
                    library(app, ui);
                    depth(app, ui);
                    pen(app, ui);
                }
                Stage::Preview => preview(app, ui),
                Stage::Export => report(app, ui),
                Stage::Calibrate => calibrate::show(app, ui),
            }
        });
    });
}

fn brush(app: &mut Studio, ui: &mut Ui) {
    if app.tool != Tool::Brush {
        return;
    }
    let mut clear = false;
    let image = app.selected_layer().and_then(|l| l.image.as_ref());
    let painted = image.is_some_and(|i| i.mask.is_some());
    let areas = image.is_some_and(|i| i.second.is_some());
    if !areas && matches!(app.brush, Brush::First | Brush::Second) {
        app.brush = Brush::default();
    }
    section(ui, text::BRUSH, |ui| {
        segments(ui, &mut app.brush, &text::BRUSHES);
        if areas {
            segments(ui, &mut app.brush, &text::BRUSH_AREAS);
        }
        slider(ui, text::SIZE, &mut app.brush_size, 1.0..=100.0, 1, " mm");
        clear = wide_button(ui, text::BRUSH_CLEAR, false, painted).clicked();
    });
    if clear && let Some(i) = app.selected_layer().and_then(|l| l.image.as_mut()) {
        i.mask = None;
        app.touch();
    }
}

/// Lage mehrerer Ebenen gemeinsam
fn transform_many(app: &mut Studio, ui: &mut Ui) {
    let ids = app.movable();
    let grouped = grouped(app);
    let bounds = app.bounds_of(&ids);
    section(ui, text::TRANSFORM, |ui| {
        if let Some(b) = bounds {
            let mut c = b.center();
            let v = [&mut c.x, &mut c.y];
            if pair(ui, text::POSITION, ["X", "Y"], v, -1000.0..=1000.0, &MM) {
                app.move_by(&ids, c - b.center());
            }
            let (w, h) = (b.width(), b.height());
            let (mut nw, mut nh) = (w, h);
            let v = [&mut nw, &mut nh];
            if pair(ui, text::SIZE, ["B", "H"], v, 0.1..=2000.0, &MM) {
                let k = if nw != w { nw / w } else { nh / h };
                app.scale_by(&ids, b.center(), k);
            }
            if ids.len() > 1 {
                row(ui, text::ALIGN_AT, |ui| {
                    segments(ui, &mut app.align_to_selection, &text::ALIGN_TO);
                });
            }
            row(ui, text::ALIGN, |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (i, name) in text::ALIGNMENTS.into_iter().enumerate() {
                    if icon(ui, Icon::Align(i > 2, i % 3), name).clicked() {
                        app.align_selection(i > 2, i % 3);
                    }
                }
            });
        }
        let label = if grouped { text::UNGROUP } else { text::GROUP };
        if wide_button(ui, label, false, true).clicked() {
            app.group(!grouped);
        }
    });
}

fn transform(app: &mut Studio, ui: &mut Ui) {
    let target = app.usable();
    let sheet = app.project.paper.rect();
    let mut changed = false;
    if let Some(l) = app.selected_layer() {
        section(ui, text::TRANSFORM, |ui| {
            let c = &mut l.placement.center;
            let r = -1000.0..=1000.0;
            changed |= pair(ui, text::POSITION, ["X", "Y"], [&mut c.x, &mut c.y], r, &MM);
            changed |= resize(l, ui);
            let a = &mut l.placement.rotation;
            changed |= value(ui, text::ROTATION, a, -360.0..=360.0, &DEG);
            row(ui, text::ALIGN, |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (i, name) in text::ALIGNMENTS.into_iter().enumerate() {
                    if icon(ui, Icon::Align(i > 2, i % 3), name).clicked() {
                        l.align(&sheet, i > 2, i % 3);
                        changed = true;
                    }
                }
            });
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

fn portrait(app: &mut Studio, ui: &mut Ui) {
    let Some(l) = app.selected_layer() else {
        return;
    };
    let id = l.id;
    let Some(image) = &mut l.image else {
        return;
    };
    let (mut hide, mut changed) = (false, false);
    section(ui, text::PORTRAIT, |ui| {
        hide = wide_button(ui, text::HIDE_BACKGROUND, false, true).clicked();
        changed = slider(ui, text::FOCUS, &mut image.focus, 0.0..=1.0, 2, "");
    });
    if hide {
        app.wish = Some((id, Wish::HideBackground));
    }
    if changed {
        app.touch();
    }
}

fn adjust(app: &mut Studio, ui: &mut Ui) {
    let threshold = app.selected.and_then(|id| app.used_threshold(id));
    let Some(image) = app.selected_layer().and_then(|l| l.image.as_mut()) else {
        return;
    };
    let (picture, mask) = (image.picture.clone(), image.mask.clone());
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
        if wide_button(ui, text::AUTO_TONES, false, true).clicked() {
            a.auto_tones(&picture, mask.as_deref());
        }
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
                    ui.label(threshold.map_or_else(String::new, |t| text::number(t.into(), 2)));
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

/// Regler für einen Abstand, gesperrt, solange er dem Stift folgt
fn spacing(ui: &mut Ui, fit: bool, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>) {
    ui.add_enabled_ui(!fit, |ui| slider(ui, label, v, range, 2, " mm"));
}

/// Mitgelieferte Vorlagen
fn built_in() -> Vec<Preset> {
    let base = sketch::Params::default();
    let kinds = [
        base,
        sketch::Params {
            detail: 0.25,
            sensitivity: 0.6,
            light: 0.92,
            max_length: 25.0,
            min_length: 1.5,
            ..base
        },
        sketch::Params {
            detail: 0.8,
            light: 0.5,
            cross: false,
            max_length: 80.0,
            min_length: 5.0,
            ..base
        },
        sketch::Params {
            shading: false,
            ..base
        },
        sketch::Params {
            across: true,
            max_length: 120.0,
            ..base
        },
    ];
    let others = [
        Method::Spiral(Default::default()),
        Method::Halftone(Default::default()),
        Method::Relief(Default::default()),
        Method::Loops(Default::default()),
        Method::Mesh(mesh::Params {
            light: 0.08,
            ..Default::default()
        }),
        Method::Mesh(mesh::Params {
            style: mesh::Style::Cells,
            ..Default::default()
        }),
        Method::Tiles(Default::default()),
        Method::Letters(Default::default()),
        Method::Dots(dots::Params {
            connect: true,
            light: 0.08,
            ..Default::default()
        }),
        Method::Halftone(halftone::Params {
            shape: Shape::Square,
            free: true,
            size: 1.1,
            light: 0.1,
            ..Default::default()
        }),
        Method::Curves(Default::default()),
    ];
    let all = kinds.map(Method::Sketch).into_iter().chain(others);
    let all = text::PRESET_NAMES.iter().zip(all);
    all.map(|(name, method)| Preset {
        name: (*name).into(),
        method,
        smooth: Default::default(),
        fit: true,
        effects: Effects::default(),
    })
    .collect()
}

/// Führt etwas so aus, als wären die Einstellungen des gewählten Bereichs die des Bilds.
fn in_area<R>(
    image: &mut ImageSource,
    second: bool,
    work: impl FnOnce(&mut ImageSource) -> R,
) -> R {
    if second {
        image.swap_methods();
    }
    let out = work(image);
    if second {
        image.swap_methods();
    }
    out
}

/// Zweites Verfahren für einen Teil des Bilds
fn areas(app: &mut Studio, ui: &mut Ui) {
    let lead = app.lead(|l| l.image.is_some());
    let mut second = app.second_area;
    let (mut changed, mut detect) = (false, false);
    let Some(id) = lead else {
        return;
    };
    let Some(image) = app.layer_mut(id).and_then(|l| l.image.as_mut()) else {
        return;
    };
    section(ui, text::AREAS_SECTION, |ui| {
        let mut on = image.second.is_some();
        if check(ui, &mut on, text::SECOND) {
            changed = true;
            if on {
                image.add_second();
                (second, detect) = (true, true);
            } else {
                image.second = None;
            }
        }
        if on {
            segments(ui, &mut second, &text::AREAS);
            detect |= wide_button(ui, text::AREA_FROM_BACKGROUND, false, true).clicked();
        } else {
            second = false;
        }
    });
    app.second_area = second;
    if detect {
        app.wish = Some((id, Wish::SecondArea));
    }
    if changed {
        app.touch();
    }
}

fn presets(app: &mut Studio, ui: &mut Ui) {
    let pens = app.project.pens.clone();
    let lead = app.lead(|l| l.image.is_some());
    let second = app.second_area;
    let Some((id, l)) = lead.and_then(|id| Some((id, app.layer_mut(id)?))) else {
        return;
    };
    let width = pens.iter().find(|p| p.id == l.pen).map_or(0.5, |p| p.width);
    let Some(image) = &mut l.image else {
        return;
    };
    let now = in_area(image, second, |i| Preset {
        name: String::new(),
        method: i.method,
        smooth: i.smooth,
        fit: i.fit,
        effects: i.effects,
    });
    let list = built_in();
    let own = list.len();
    let list: Vec<Preset> = list
        .into_iter()
        .chain(app.presets.iter().cloned())
        .collect();
    // Mit angepasstem Abstand zählt der nicht als Unterschied.
    let fitted = |p: &Preset| {
        let mut m = p.method;
        if p.fit {
            m.fit_pen(width);
        }
        m
    };
    let current = list.iter().position(|p| {
        (fitted(p), p.smooth, p.fit, p.effects) == (now.method, now.smooth, now.fit, now.effects)
    });
    let mut choose = None;
    let mut store = false;
    section(ui, text::PRESET, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if let Some(name) = &mut app.preset_name {
                let edit = egui::TextEdit::singleline(name).desired_width(ui.available_width());
                let r = ui.name_inputs(text::NAME, |ui| ui.add(edit));
                if r.lost_focus() {
                    let name = std::mem::take(name).trim().to_string();
                    app.preset_name = None;
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if enter && !name.is_empty() {
                        app.presets.retain(|p| p.name != name);
                        app.presets.push(Preset { name, ..now });
                        store = true;
                    }
                } else {
                    r.request_focus();
                }
                return;
            }
            ui.name_inputs(text::PRESET, |ui| {
                egui::ComboBox::from_id_salt("preset")
                    .width(ui.available_width() - 46.0)
                    .selected_text(current.map_or(text::PRESET_OWN, |i| &list[i].name))
                    .show_ui(ui, |ui| {
                        for (i, p) in list.iter().enumerate() {
                            if ui.selectable_label(current == Some(i), &p.name).clicked() {
                                choose = Some(i);
                            }
                        }
                    });
            });
            if icon(ui, Icon::Plus, text::PRESET_ADD).clicked() {
                app.preset_name = Some(String::new());
            }
            let mine = current.and_then(|i| i.checked_sub(own));
            ui.add_enabled_ui(mine.is_some(), |ui| {
                if icon(ui, Icon::Trash, text::DELETE).clicked()
                    && let Some(i) = mine
                {
                    app.presets.remove(i);
                    store = true;
                }
            });
        });
    });
    if store {
        app.store_presets();
    }
    if let Some(i) = choose {
        let p = &list[i];
        let set = |l: &mut Layer| {
            let Some(image) = &mut l.image else {
                return;
            };
            if second && image.second.is_none() {
                return;
            }
            in_area(image, second, |i| {
                i.method = fitted(p);
                (i.smooth, i.fit, i.effects) = (p.smooth, p.fit, p.effects);
            });
        };
        if let Some(l) = app.layer_mut(id) {
            set(l);
        }
        app.follow(id, set);
        app.touch();
    }
}

/// Schraffur gefüllter Flächen und verdeckte Linien aus Vektorgrafiken
fn fill(app: &mut Studio, ui: &mut Ui) {
    fn covered(l: &Layer) -> bool {
        l.source.as_ref().is_some_and(|s| s.visible.is_some())
    }
    if let Some(id) = app.lead(|l| l.fill.is_some())
        && let Some(f) = app.layer_mut(id).and_then(|l| l.fill.as_mut())
    {
        let before = f.clone();
        section(ui, text::FILL, |ui| {
            check(ui, &mut f.on, text::FILL_ON);
            if f.on {
                check(ui, &mut f.show_outline, text::OUTLINE);
                check(ui, &mut f.fit, text::FIT_PEN);
                if f.fit {
                    slider(ui, text::DENSITY, &mut f.density, 0.1..=1.0, 2, "");
                }
                spacing(ui, f.fit, text::SPACING, &mut f.spacing, 0.1..=10.0);
                slider(ui, text::ANGLE, &mut f.angle, -90.0..=90.0, 0, "°");
                check(ui, &mut f.cross, text::CROSS);
            }
        });
        let now = f.clone();
        if !now.same(&before) {
            let set = |to: &mut Fill| {
                copy_changed!(to, now, before; on show_outline fit density spacing angle cross);
            };
            app.follow(id, |l| l.fill.iter_mut().for_each(set));
            app.touch();
        }
    }
    if let Some(id) = app.lead(covered)
        && let Some(s) = app.layer_mut(id).and_then(|l| l.source.as_mut())
    {
        let mut changed = false;
        section(ui, text::OUTLINE, |ui| {
            changed = check(ui, &mut s.hide, text::COVERED);
        });
        let hide = s.hide;
        if changed {
            app.follow(id, |l| {
                if let Some(s) = l.source.as_mut().filter(|s| s.visible.is_some()) {
                    s.hide = hide;
                }
            });
            app.touch();
        }
    }
}

fn effects_of(l: &mut Layer) -> &mut Effects {
    match &mut l.image {
        Some(i) => &mut i.effects,
        None => &mut l.effects,
    }
}

/// `tones` zeigt, was nur mit einem Bild geht.
fn effects(ui: &mut Ui, e: &mut Effects, tones: bool) {
    section(ui, text::EFFECTS, |ui| {
        if tones {
            if slider(ui, text::DARK_FROM, &mut e.dark_from, 0.0..=1.0, 2, "") {
                e.dark_to = e.dark_to.max(e.dark_from);
            }
            if slider(ui, text::DARK_TO, &mut e.dark_to, 0.0..=1.0, 2, "") {
                e.dark_from = e.dark_from.min(e.dark_to);
            }
            check(ui, &mut e.contours, text::ADD_CONTOURS);
            if e.contours {
                slider(ui, text::LEVELS, &mut e.contour_levels, 1..=16, 0, "");
            }
        }
        row(ui, text::CROP_SHAPE, |ui| {
            segments(ui, &mut e.crop, &text::CROPS)
        });
        check(ui, &mut e.frame, text::FRAME);
        if e.frame && !tones {
            slider(ui, text::FRAME_MARGIN, &mut e.margin, 0.0..=30.0, 1, " mm");
        }
        slider(ui, text::WOBBLE, &mut e.wobble, 0.0..=3.0, 2, " mm");
        if e.wobble > 0.0 {
            slider(
                ui,
                text::WOBBLE_LENGTH,
                &mut e.wobble_length,
                1.0..=50.0,
                1,
                " mm",
            );
        }
        slider(ui, text::DASH, &mut e.dash, 0.0..=30.0, 1, " mm");
        if e.dash > 0.0 {
            slider(ui, text::GAP_LENGTH, &mut e.gap, 0.2..=30.0, 1, " mm");
        }
        let changed = *e != Effects::default();
        if wide_button(ui, text::EFFECTS_RESET, false, changed).clicked() {
            *e = Effects::default();
        }
    });
}

fn method(app: &mut Studio, ui: &mut Ui) {
    let ids = app.selection();
    let Some(lead) = app.lead(|_| true) else {
        return;
    };
    let mut underlay = app.show_image;
    areas(app, ui);
    presets(app, ui);
    let second = app.second_area;
    if let Some(id) = app.lead(|l| l.image.is_some())
        && let Some(image) = app.layer_mut(id).and_then(|l| l.image.as_mut())
    {
        if second {
            image.swap_methods();
        }
        let before = (image.method, image.smooth, image.fit);
        section(ui, text::METHOD, |ui| {
            if let Some(m) = gallery(ui, &image.method) {
                image.method = m;
            }
        });
        section(ui, text::SETTINGS, |ui| {
            if image.method.has_spacing() {
                check(ui, &mut image.fit, text::FIT_PEN);
                // Ohne Strichbreite gilt die eingestellte Anzahl.
                match &mut image.method {
                    Method::Dots(p) if !image.fit => p.line = 0.0,
                    Method::Mesh(p) if !image.fit => p.line = 0.0,
                    _ => {}
                }
            }
            let fit = image.fit;
            match &mut image.method {
                Method::Sketch(p) => {
                    check(ui, &mut p.outline, text::OUTLINE);
                    if p.outline {
                        slider(ui, text::SENSITIVITY, &mut p.sensitivity, 0.0..=1.0, 2, "");
                    }
                    slider(ui, text::FINENESS, &mut p.detail, 0.1..=4.0, 2, " mm");
                    check(ui, &mut p.shading, text::SHADING);
                    if p.shading {
                        spacing(ui, fit, text::SPACING, &mut p.spacing, 0.3..=5.0);
                        slider(ui, text::LIGHT, &mut p.light, 0.1..=1.0, 2, "");
                        value(ui, text::MAX_LENGTH, &mut p.max_length, 2.0..=500.0, &MM);
                        check(ui, &mut p.cross, text::CROSS_SHADOW);
                        check(ui, &mut p.across, text::ACROSS);
                    }
                    value(ui, text::MIN_LENGTH, &mut p.min_length, 0.0..=50.0, &MM);
                }
                Method::Contour(p) => {
                    slider(ui, text::LEVELS, &mut p.levels, 1..=16, 0, "");
                    value(ui, text::SIMPLIFY, &mut p.simplify, 0.01..=2.0, &FINE);
                    value(ui, text::MIN_LENGTH, &mut p.min_length, 0.0..=50.0, &MM);
                }
                Method::Hatch(p) => {
                    spacing(ui, fit, text::SPACING, &mut p.spacing, 0.3..=8.0);
                    slider(ui, text::ANGLE, &mut p.angle, -90.0..=90.0, 0, "°");
                    slider(ui, text::LAYERS_TONE, &mut p.levels, 1..=8, 0, "");
                    value(ui, text::MIN_LENGTH, &mut p.min_length, 0.0..=50.0, &MM);
                    check(ui, &mut p.cross, text::CROSS);
                }
                Method::Centerline(p) => {
                    slider(
                        ui,
                        text::THRESHOLD_VALUE,
                        &mut p.threshold,
                        0.0..=1.0,
                        2,
                        "",
                    );
                    value(ui, text::SIMPLIFY, &mut p.simplify, 0.01..=2.0, &FINE);
                    value(ui, text::MIN_LENGTH, &mut p.min_length, 0.0..=50.0, &MM);
                }
                Method::Waves(p) => {
                    spacing(ui, fit, text::SPACING, &mut p.spacing, 0.5..=10.0);
                    spacing(ui, fit, text::WAVELENGTH, &mut p.wavelength, 0.5..=10.0);
                    slider(ui, text::AMPLITUDE, &mut p.amplitude, 0.0..=2.0, 2, "");
                    slider(ui, text::ANGLE, &mut p.angle, -90.0..=90.0, 0, "°");
                    check(ui, &mut p.skip_white, text::SKIP_WHITE);
                }
                Method::Dots(p) => {
                    if p.connect && fit {
                        slider(ui, text::DENSITY, &mut p.density, 0.2..=1.5, 2, "");
                    } else {
                        slider(ui, text::DOT_COUNT, &mut p.count, 100..=100_000, 0, "");
                    }
                    slider(ui, text::WHITE_FILL, &mut p.light, 0.0..=0.5, 2, "");
                    slider(ui, text::ROUNDS, &mut p.rounds, 0..=100, 0, "");
                    if !p.connect {
                        value(ui, text::DOT_SIZE, &mut p.size, 0.0..=10.0, &FINE);
                    }
                    slider(ui, text::SEED, &mut p.seed, 1..=999, 0, "");
                    check(ui, &mut p.connect, text::CONNECT);
                }
                Method::Spiral(p) => {
                    segments(ui, &mut p.rings, &text::SPIRAL_KIND);
                    spacing(ui, fit, text::SPACING, &mut p.spacing, 0.5..=10.0);
                    spacing(ui, fit, text::WAVELENGTH, &mut p.wavelength, 0.5..=10.0);
                    slider(ui, text::AMPLITUDE, &mut p.amplitude, 0.0..=2.0, 2, "");
                    let v = [&mut p.x, &mut p.y];
                    pair(ui, text::CENTER, ["X", "Y"], v, -1.0..=1.0, &TIMES);
                    check(ui, &mut p.skip_white, text::SKIP_WHITE);
                }
                Method::Halftone(p) => {
                    segments(ui, &mut p.shape, &text::SHAPES);
                    segments(ui, &mut p.free, &text::LAYOUT);
                    slider(ui, text::SHAPE_SIZE, &mut p.size, 0.2..=1.5, 2, "");
                    if p.free {
                        spacing(ui, fit, text::WIDTH, &mut p.line, 0.1..=5.0);
                        slider(ui, text::DENSITY, &mut p.density, 0.2..=1.5, 2, "");
                        slider(ui, text::WHITE_FILL, &mut p.light, 0.0..=0.5, 2, "");
                        slider(ui, text::SEED, &mut p.seed, 1..=999, 0, "");
                    } else {
                        spacing(ui, fit, text::SPACING, &mut p.spacing, 0.5..=20.0);
                        slider(ui, text::ANGLE, &mut p.angle, -90.0..=90.0, 0, "°");
                    }
                    if p.shape != Shape::Cross {
                        check(ui, &mut p.fill, text::SHAPE_FILL);
                    }
                }
                Method::Relief(p) => {
                    spacing(ui, fit, text::SPACING, &mut p.spacing, 0.3..=10.0);
                    slider(ui, text::RELIEF_HEIGHT, &mut p.height, 0.0..=60.0, 1, " mm");
                    slider(ui, text::RELIEF_SMOOTH, &mut p.smooth, 0.0..=10.0, 1, " mm");
                    check(ui, &mut p.invert, text::RELIEF_INVERT);
                    check(ui, &mut p.skip_white, text::SKIP_WHITE);
                }
                Method::Loops(p) => {
                    spacing(ui, fit, text::SPACING, &mut p.spacing, 0.5..=15.0);
                    spacing(ui, fit, text::PITCH, &mut p.pitch, 0.2..=5.0);
                    slider(ui, text::SHAPE_SIZE, &mut p.size, 0.2..=3.0, 2, "");
                    slider(ui, text::ANGLE, &mut p.angle, -90.0..=90.0, 0, "°");
                    check(ui, &mut p.skip_white, text::SKIP_WHITE);
                }
                Method::Mesh(p) => {
                    segments(ui, &mut p.style, &text::MESH_STYLES);
                    if fit {
                        slider(ui, text::DENSITY, &mut p.density, 0.2..=1.5, 2, "");
                    } else {
                        slider(ui, text::DOT_COUNT, &mut p.count, 50..=100_000, 0, "");
                    }
                    slider(ui, text::WHITE_FILL, &mut p.light, 0.0..=0.5, 2, "");
                    slider(ui, text::ROUNDS, &mut p.rounds, 0..=100, 0, "");
                    slider(ui, text::SEED, &mut p.seed, 1..=999, 0, "");
                }
                Method::Tiles(p) => {
                    segments(ui, &mut p.style, &text::TILE_STYLES);
                    spacing(ui, fit, text::TILE_SIZE, &mut p.spacing, 0.3..=10.0);
                    slider(ui, text::LEVELS, &mut p.levels, 0..=6, 0, "");
                    check(ui, &mut p.skip_white, text::SKIP_WHITE);
                }
                Method::Curves(p) => {
                    spacing(ui, fit, text::WIDTH, &mut p.line, 0.1..=5.0);
                    slider(ui, text::DENSITY, &mut p.density, 0.2..=1.5, 2, "");
                    slider(ui, text::REACH, &mut p.reach, 1.0..=40.0, 1, " mm");
                    slider(ui, text::CLARITY, &mut p.clarity, 0.0..=1.0, 2, "");
                    slider(ui, text::LAYERING, &mut p.layers, 1.0..=6.0, 1, "");
                    value(ui, text::MAX_LENGTH, &mut p.max_length, 5.0..=5000.0, &MM);
                    slider(ui, text::SEED, &mut p.seed, 1..=999, 0, "");
                }
                Method::Letters(p) => {
                    value(ui, text::CAP_HEIGHT, &mut p.size, 1.0..=30.0, &FINE);
                    slider(ui, text::SPACING, &mut p.spacing, 0.6..=2.0, 2, "");
                }
                Method::Flow(p) => {
                    spacing(ui, fit, text::SPACING, &mut p.spacing, 0.3..=5.0);
                    slider(ui, text::VORTEX, &mut p.scale, 5.0..=200.0, 0, " mm");
                    slider(ui, text::TWIST, &mut p.twist, 0.0..=3.0, 2, "");
                    value(ui, text::MAX_LENGTH, &mut p.max_length, 2.0..=500.0, &MM);
                    value(ui, text::MIN_LENGTH, &mut p.min_length, 0.0..=50.0, &MM);
                    slider(ui, text::SEED, &mut p.seed, 1..=999, 0, "");
                }
            }
            if image.method.follows_edges() {
                let s = &mut image.smooth;
                check(ui, &mut s.on, text::SMOOTH);
                if s.on {
                    slider(ui, text::STRENGTH, &mut s.strength, 0.5..=8.0, 1, " px");
                }
            }
            check(ui, &mut underlay, text::SHOW_IMAGE);
        });
        let now = (image.method, image.smooth, image.fit);
        if second {
            image.swap_methods();
        }
        if now != before {
            app.follow(id, |l| {
                let image = l.image.as_mut();
                let Some(image) = image.filter(|i| !second || i.second.is_some()) else {
                    return;
                };
                in_area(image, second, |i| {
                    if now.0 != before.0 {
                        i.method = now.0;
                    }
                    if now.1 != before.1 {
                        i.smooth = now.1;
                    }
                    if now.2 != before.2 {
                        i.fit = now.2;
                    }
                });
            });
            app.touch();
        }
    }
    app.show_image = underlay;
    if let Some(l) = app.layer_mut(lead) {
        let tones = l.image.is_some();
        let e = effects_of(l);
        let before = *e;
        effects(ui, e, tones);
        let now = *e;
        if now != before {
            app.follow(lead, |l| {
                // Die Farben einer Zeichnung teilen sich einen Rahmen.
                let part = l.source.as_ref().is_some_and(|s| s.whole.is_some());
                let e = effects_of(l);
                if now.frame != before.frame && !(now.frame && part) {
                    e.frame = now.frame;
                }
                copy_changed!(e, now, before; dark_from dark_to contours contour_levels crop
                    margin wobble wobble_length dash gap);
            });
            app.touch();
        }
    }
    let chosen = app.project.layers.iter().filter(|l| ids.contains(&l.id));
    let count: usize = chosen.map(|l| l.lines.len()).sum();
    section(ui, text::RESULT, |ui| {
        row(ui, text::LINES, |ui| ui.label(count.to_string()));
    });
}

fn snapping(app: &mut Studio, ui: &mut Ui) {
    section(ui, text::SNAP_SECTION, |ui| {
        check(ui, &mut app.snap, text::SNAP);
        value(ui, text::GRID, &mut app.grid, 0.0..=100.0, &MM);
    });
}

/// Stift der gewählten Ebene
fn layer_pen(app: &mut Studio, ui: &mut Ui) {
    let options: Vec<(u32, String)> = app
        .project
        .pens
        .iter()
        .map(|p| (p.id, p.name.clone()))
        .collect();
    let mut split = false;
    let mut changed = false;
    let ids = app.selection();
    let mut chosen = app.project.layers.iter().filter(|l| ids.contains(&l.id));
    let first = chosen.next().map(|l| l.pen);
    let mixed = chosen.any(|l| Some(l.pen) != first);
    let mut pen = None;
    if let Some(l) = app.selected_layer() {
        let can_split = options.len() > 1 && l.image.as_ref().is_some_and(|i| i.split.is_none());
        section(ui, text::PEN, |ui| {
            row(ui, text::PEN, |ui| {
                let current = options.iter().find(|o| o.0 == l.pen);
                egui::ComboBox::from_id_salt("pen")
                    .width(ui.available_width())
                    .selected_text(match current {
                        _ if mixed => text::MIXED,
                        Some(o) => &o.1,
                        None => "",
                    })
                    .show_ui(ui, |ui| {
                        for (id, name) in &options {
                            let on = !mixed && l.pen == *id;
                            if ui.selectable_label(on, name).clicked() {
                                (l.pen, pen) = (*id, Some((l.id, *id)));
                            }
                        }
                    });
            });
            if can_split {
                split = wide_button(ui, text::SPLIT, false, true).clicked();
            }
        });
    }
    if let Some((lead, pen)) = pen {
        app.follow(lead, |l| l.pen = pen);
        changed = true;
    }
    if split
        && let Some(id) = app.selected
        && let Some(first) = app.project.split_by_pens(id)
    {
        app.selected = Some(first);
        changed = true;
    }
    if changed {
        app.touch();
    }
}

fn pens(app: &mut Studio, ui: &mut Ui) {
    if app
        .project
        .pens
        .iter()
        .all(|p| Some(p.id) != app.selected_pen)
    {
        app.selected_pen = app.project.pens.first().map(|p| p.id);
    }
    let mut changed = false;
    section(ui, text::PENS, |ui| {
        for p in &app.project.pens {
            ui.push_id(p.id, |ui| {
                ui.horizontal(|ui| {
                    swatch(ui, p.color);
                    let r = list_item(ui, &p.name, app.selected_pen == Some(p.id), false);
                    if r.clicked() {
                        app.selected_pen = Some(p.id);
                    }
                });
            });
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let pens = &app.project.pens;
            let at = pens.iter().position(|p| Some(p.id) == app.selected_pen);
            if icon(ui, Icon::Plus, text::ADD_PEN).clicked() {
                let used = |c: &[u8; 3]| pens.iter().any(|p| p.color == *c);
                let new = text::PEN_COLORS.iter().find(|c| !used(&c.1));
                let (name, color) = *new.unwrap_or(&text::PEN_COLORS[0]);
                app.selected_pen = Some(app.project.add_pen(name.into(), color));
                changed = true;
                return;
            }
            let mut to = None;
            if icon(ui, Icon::Up, text::MOVE_UP).clicked() {
                to = at.and_then(|i| i.checked_sub(1));
            }
            if icon(ui, Icon::Down, text::MOVE_DOWN).clicked() {
                to = at.map(|i| i + 1);
            }
            if let (Some(i), Some(to)) = (at, to)
                && to < app.project.pens.len()
            {
                app.project.pens.swap(i, to);
                // Von Hand geordnet gilt die eigene Reihenfolge.
                app.project.light_first = false;
                changed = true;
            }
            ui.add_enabled_ui(app.project.pens.len() > 1, |ui| {
                if icon(ui, Icon::Trash, text::DELETE).clicked()
                    && let Some(id) = app.selected_pen
                {
                    app.project.remove_pen(id);
                    changed = true;
                }
            });
        });
        let missing = |c: &[u8; 3]| !app.project.pens.iter().any(|p| p.color == *c);
        let new: Vec<_> = text::GRAYS.iter().filter(|g| missing(&g.1)).collect();
        if wide_button(ui, text::ADD_GRAYS, false, !new.is_empty()).clicked() {
            for (name, color) in new {
                app.project.add_pen((*name).into(), *color);
            }
            changed = true;
        }
        changed |= check(ui, &mut app.project.light_first, text::LIGHT_FIRST);
        ui.add_enabled_ui(app.project.pens.len() > 1, |ui| {
            changed |= check(ui, &mut app.project.marks, text::MARKS);
        });
    });
    if changed {
        app.touch();
    }
}

/// Stifte, die in jedem Projekt bereitstehen
fn library(app: &mut Studio, ui: &mut Ui) {
    let id = app.selected_pen;
    let Some(pen) = app.project.pens.iter_mut().find(|p| Some(p.id) == id) else {
        return;
    };
    let general = text::PEN_KINDS.map(|(name, width, speed)| PenKind {
        name: name.into(),
        width,
        speed,
        color: None,
        ..Pen::default().kind()
    });
    let own = app.library.len();
    let list: Vec<&PenKind> = app.library.iter().chain(&general).collect();
    let current = list.iter().position(|k| pen.with(k) == *pen);
    let mine = current.filter(|i| *i < own);
    let (mut choose, mut add, mut remove) = (None, false, false);
    section(ui, text::LIBRARY, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.name_inputs(text::LIBRARY, |ui| {
                egui::ComboBox::from_id_salt("library")
                    .width(ui.available_width() - 46.0)
                    .selected_text(current.map_or(text::PRESET_OWN, |i| &list[i].name))
                    .show_ui(ui, |ui| {
                        for (i, k) in list.iter().enumerate() {
                            if i == own && own > 0 {
                                ui.separator();
                            }
                            if ui.selectable_label(current == Some(i), &k.name).clicked() {
                                choose = Some(i);
                            }
                        }
                    });
            });
            ui.add_enabled_ui(mine.is_none(), |ui| {
                add = icon(ui, Icon::Plus, text::LIBRARY_ADD).clicked();
            });
            ui.add_enabled_ui(mine.is_some(), |ui| {
                remove = icon(ui, Icon::Trash, text::LIBRARY_REMOVE).clicked();
            });
        });
    });
    if let Some(i) = choose {
        *pen = pen.with(list[i]);
        app.touch();
    } else if add {
        // Gleicher Name heißt derselbe Stift mit neuen Werten.
        let kind = pen.kind();
        app.library.retain(|k| k.name != kind.name);
        app.library.push(kind);
        app.library.sort_by_key(|k| k.name.to_lowercase());
        app.store_library();
    } else if let Some(i) = mine.filter(|_| remove) {
        app.library.remove(i);
        app.store_library();
    }
}

fn pen(app: &mut Studio, ui: &mut Ui) {
    let mut changed = false;
    let id = app.selected_pen;
    if let Some(p) = app.project.pens.iter_mut().find(|p| Some(p.id) == id) {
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
            let z = PenZ::new(&app.project.profile, p);
            let mut press = z.press();
            let max = z.max_press(&app.project.profile).max(press);
            if value(ui, text::PRESS, &mut press, 0.0..=max, &FINE) {
                p.press = Some(press);
                changed = true;
            }
            let v = [&mut p.offset.x, &mut p.offset.y];
            changed |= pair(ui, text::XY_CORRECTION, ["X", "Y"], v, -5.0..=5.0, &FINE);
            // Beim Antasten misst sich jeder Stift selbst ein.
            if app.project.profile.height != HeightMode::Touch {
                changed |= value(ui, text::Z_CORRECTION, &mut p.z_offset, -5.0..=5.0, &FINE);
            }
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
    if let Some(e) = app.last_export() {
        section(ui, text::SEQUENCE, |ui| {
            let times = e.trace.pen_times(e.pens.len());
            for (i, (p, (_, time))) in e.pens.iter().zip(times).enumerate() {
                if i > 0 {
                    ui.label(RichText::new(text::CHANGE).small().color(theme::ACCENT));
                }
                ui.horizontal(|ui| {
                    swatch(ui, p.color);
                    ui.label(&p.name);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        muted(ui, format_duration(time));
                    });
                });
            }
        });
    }
    let mut rest = false;
    section(ui, text::RESUME, |ui| {
        let time = app.player.time;
        row(ui, text::RESUME_FROM, |ui| {
            ui.monospace(time.map_or_else(|| "–".into(), text::time));
        });
        let ready = time.is_some() && app.current_export().is_some();
        rest = wide_button(ui, text::SAVE_REST, false, ready).clicked();
    });
    if rest {
        let ctx = ui.ctx().clone();
        app.save_rest(&ctx);
    }
    let o = &mut app.project.optimize;
    let before = *o;
    section(ui, text::OPTIMIZE, |ui| {
        check(ui, &mut o.order, text::ORDER);
        check(ui, &mut o.dedup, text::DEDUP);
        value(ui, text::JOIN, &mut o.join, 0.0..=5.0, &FINE);
        value(ui, text::SIMPLIFY, &mut o.simplify, 0.0..=1.0, &FINE);
        value(ui, text::MIN_LENGTH, &mut o.min_length, 0.0..=20.0, &FINE);
    });
    if app.project.optimize != before {
        app.touch();
    }
    section(ui, text::STATS, |ui| {
        // Während einer Neuberechnung bleiben die alten Zahlen blass stehen.
        let current = app.current_export().is_some();
        let Some(e) = app.last_export() else {
            return;
        };
        let (a, b) = (e.before.unwrap_or_default(), e.trace.stats());
        let color = if current { theme::TEXT } else { theme::MUTED };
        let mut line = |label: &str, cells: [String; 2], strong: Color32| {
            row(ui, label, |ui| {
                let w = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
                for (cell, color) in cells.into_iter().zip([theme::MUTED, strong]) {
                    let layout = Layout::right_to_left(Align::Center);
                    ui.allocate_ui_with_layout(egui::vec2(w, 18.0), layout, |ui| {
                        ui.set_min_width(w);
                        ui.label(RichText::new(cell).color(color));
                    });
                }
            });
        };
        line("", text::BEFORE_AFTER.map(String::from), theme::MUTED);
        let metres = [a, b].map(|s| text::metres(s.draw));
        line(text::STAT_DRAW, metres, color);
        let metres = [a, b].map(|s| text::metres(s.travel));
        line(text::STAT_TRAVEL, metres, color);
        line(text::STAT_LIFTS, [a, b].map(|s| s.lifts.to_string()), color);
        line(
            text::STAT_TIME,
            [a, b].map(|s| format_duration(s.time)),
            color,
        );
    });
}

pub(crate) fn report(app: &mut Studio, ui: &mut Ui) {
    let mut save = false;
    let mut binary = app.project.profile.binary;
    if app.stage == Stage::Export {
        let before = app.project.probe;
        section(ui, text::DISPLAY_START, |ui| {
            check(ui, &mut app.project.probe, text::PROBE);
        });
        if app.project.probe != before {
            app.touch();
        }
    }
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
        row(ui, text::FORMAT, |ui| {
            segments(ui, &mut binary, &text::FILE_FORMATS);
        });
        save = wide_button(ui, text::SAVE_GCODE, true, ok)
            .on_hover_text("Strg+E")
            .clicked();
    });
    // Ändert den G-Code nicht, also keine Neuberechnung.
    app.project.profile.binary = binary;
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
    let mut from_file = false;
    if let Some(p) = &app.session.file_profile {
        section(ui, text::FROM_PROJECT, |ui| {
            ui.horizontal(|ui| {
                ui.label(&p.name);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    from_file = ui.button(text::PROFILE_LOAD).clicked();
                });
            });
        });
    }
    if from_file && let Some(p) = app.session.file_profile.take() {
        app.use_profile(p);
    }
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
        segments(ui, &mut p.height, &text::HEIGHT_MODES);
        value(ui, text::CONTACT, &mut p.contact_z, 0.0..=50.0, &FINE);
        value(ui, text::PRESS, &mut p.press, 0.0..=10.0, &FINE);
        match p.height {
            HeightMode::Fixed => value(ui, text::LIFT, &mut p.lift, 0.0..=50.0, &FINE),
            _ => value(ui, text::GAP, &mut p.gap, 0.5..=5.0, &FINE),
        };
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
