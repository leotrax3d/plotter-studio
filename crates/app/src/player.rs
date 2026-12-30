//! Simulation: spielt den eingelesenen G-Code ab.

use crate::app::{Stage, Studio};
use crate::widgets::{Icon, icon, segments};
use crate::{text, theme};
use eframe::egui::{self, Align, Frame, Layout, Panel, Slider, Ui};

#[derive(Debug, Clone, Copy)]
pub struct Player {
    /// Sekunden seit Beginn. `None` zeigt die fertige Zeichnung.
    pub time: Option<f64>,
    pub playing: bool,
    pub tempo: u32,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            time: None,
            playing: false,
            tempo: 20,
        }
    }
}

impl Player {
    pub fn stop(&mut self) {
        (self.time, self.playing) = (None, false);
    }

    pub(crate) fn toggle(&mut self) {
        self.playing = !self.playing;
        if self.playing && self.time.is_none() {
            self.time = Some(0.0);
        }
    }

    fn advance(&mut self, dt: f64, total: f64) {
        if self.playing
            && let Some(t) = &mut self.time
        {
            *t += dt * f64::from(self.tempo);
            if *t >= total {
                self.stop();
            }
        }
    }
}

pub(crate) fn show(app: &mut Studio, ui: &mut Ui) {
    if !app.stages().any(|s| s == Stage::Preview) {
        app.player.playing = false;
        return;
    }
    let total = app.last_export().map_or(0.0, |e| e.trace.total_time());
    // Zeitpunkt und Farbe jedes eingesetzten Stifts
    let marks: Vec<(f64, [u8; 3])> = app.last_export().map_or_else(Vec::new, |e| {
        let times = e.trace.pen_times(e.pens.len());
        times
            .iter()
            .zip(&e.pens)
            .map(|(t, p)| (t.0, p.color))
            .collect()
    });
    let p = &mut app.player;
    p.advance(ui.input(|i| f64::from(i.stable_dt.min(0.1))), total);
    if p.playing {
        ui.ctx().request_repaint();
    }
    let frame = Frame::new()
        .fill(theme::PANEL)
        .inner_margin(egui::Margin::symmetric(10, 0));
    let panel = Panel::bottom("player").exact_size(36.0).frame(frame);
    panel.show(ui, |ui| {
        ui.add_enabled_ui(total > 0.0, |ui| {
            ui.horizontal_centered(|ui| {
                let (kind, name) = if p.playing {
                    (Icon::Pause, text::PAUSE)
                } else {
                    (Icon::Play, text::PLAY)
                };
                if icon(ui, kind, name).clicked() {
                    p.toggle();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.allocate_ui(egui::vec2(190.0, 24.0), |ui| {
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            segments(ui, &mut p.tempo, &text::TEMPOS);
                        });
                    });
                    let mut t = p.time.unwrap_or(total);
                    ui.monospace(text::clock(t, total));
                    ui.spacing_mut().slider_width = ui.available_width();
                    let slider = Slider::new(&mut t, 0.0..=total.max(0.001)).show_value(false);
                    let r = ui.name_inputs(text::TIMELINE, |ui| ui.add(slider));
                    // Der Griff läuft nicht ganz bis zum Rand.
                    let rail = r.rect.shrink2(egui::vec2(r.rect.height() / 2.5, 0.0));
                    for (at, [red, g, b]) in &marks {
                        let x = rail.left() + rail.width() * (at / total.max(0.001)) as f32;
                        let top = egui::pos2(x, r.rect.top() - 1.0);
                        let mark = egui::Rect::from_center_size(top, egui::vec2(6.0, 6.0));
                        let color = egui::Color32::from_rgb(*red, *g, *b);
                        ui.painter().rect_filled(mark, 1.0, color);
                        let edge = egui::Stroke::new(1.0, theme::MUTED);
                        ui.painter()
                            .rect_stroke(mark, 1.0, edge, egui::StrokeKind::Outside);
                    }
                    if r.changed() {
                        p.time = (t < total).then_some(t);
                        p.playing &= p.time.is_some();
                    }
                });
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abspielen_bis_zum_ende() {
        let mut p = Player::default();
        p.toggle();
        p.advance(1.0, 30.0);
        assert_eq!(p.time, Some(20.0));
        p.toggle();
        p.advance(1.0, 30.0);
        assert_eq!(p.time, Some(20.0));
        p.toggle();
        p.advance(1.0, 30.0);
        assert!(p.time.is_none() && !p.playing);
    }
}
