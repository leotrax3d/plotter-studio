//! Druckerprofil: Maße, Stiftversatz, Höhen, Tempo und G-Code-Vorlagen.

use crate::geom::{Point, Rect, pt};
use serde::{Deserialize, Serialize};

pub const DEFAULT_START: &str = r#"M862.3 P "COREONE"
M104 S0
M140 S0
G90
M84 S0
G28
G1 Z{z_wechsel} F{f_z}
G0 X{wechsel_x} Y{wechsel_y} F{f_leer}
M400
M117 Kassette {farbe} einsetzen
M0 Duese muss kalt sein! Kassette {farbe} einsetzen, dann weiter
"#;

pub const DEFAULT_CHANGE: &str = r#"G1 Z{z_wechsel} F{f_z}
G0 X{wechsel_x} Y{wechsel_y} F{f_leer}
M400
M117 Kassette {farbe} einsetzen
M0 Kassette {farbe} einsetzen, dann weiter
"#;

pub const DEFAULT_END: &str = r#"G1 Z{z_wechsel} F{f_z}
G0 X{wechsel_x} Y{wechsel_y} F{f_leer}
M400
M117 Kassette abnehmen
M0 Kassette abnehmen, dann weiter
M84 S120
M84
"#;

/// Tiefer als so unter dem Kontaktpunkt: Warnung.
pub const PRESS_WARN: f64 = 3.0;
/// Ab hier wird der Export blockiert.
pub const PRESS_BLOCK: f64 = 5.0;
/// Tiefer darf die Düse mit eingesetzter Kassette nie.
pub const MIN_Z: f64 = 1.0;

/// So steht der Z-Wert, wenn der Stift das Papier angetastet hat. Die Firmware fährt nach dem
/// Homing von selbst auf Z 2 (`Z_AFTER_PROBING`). Mit genau diesem Wert bewegt sie sich nicht.
pub const TOUCH_Z: f64 = 2.0;

/// Woher die Höhe der Stiftspitze kommt
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HeightMode {
    /// Einmal eingemessener Wert
    Fixed,
    /// Der Drucker fährt auf „Stift oben“, der Stift wird in der Kassette darauf eingestellt.
    Manual,
    /// Der Stift tastet das Papier über die Loadcell an.
    #[default]
    Touch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub bed_w: f64,
    pub bed_h: f64,
    pub z_max: f64,
    /// Stift relativ zur Düse
    pub offset: Point,
    pub min_nozzle_y: f64,
    /// Federweg der Kassette
    pub spring_travel: f64,
    /// Düsenhöhe, bei der die Spitze das Papier berührt
    pub contact_z: f64,
    /// „Stift unten“ liegt so weit unter dem Kontaktpunkt
    pub press: f64,
    /// „Stift oben“ liegt so weit über dem Kontaktpunkt
    pub lift: f64,
    /// Eigener Name in der Datei: Unter „height“ steht in älteren Profilen noch der frühere
    /// Standard ohne Antasten.
    #[serde(rename = "height_mode")]
    pub height: HeightMode,
    /// „Stift oben“ über dem Papier, wenn die Höhe bei jedem Einsetzen neu entsteht
    pub gap: f64,
    /// Wechselposition der Düse
    pub change_pos: Point,
    pub change_z: f64,
    /// mm/s
    pub draw_speed: f64,
    pub travel_speed: f64,
    pub z_speed: f64,
    /// mm/s², nur für die Zeitschätzung
    pub accel: f64,
    pub start_code: String,
    pub change_code: String,
    pub end_code: String,
    /// Bevorzugt als `.bgcode` speichern
    #[serde(default)]
    pub binary: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: "Prusa Core One".into(),
            bed_w: 250.0,
            bed_h: 220.0,
            z_max: 270.0,
            offset: pt(12.0, -39.0),
            min_nozzle_y: 40.0,
            spring_travel: 6.0,
            contact_z: 4.0,
            press: 1.0,
            lift: 3.0,
            height: HeightMode::default(),
            gap: 1.0,
            change_pos: pt(125.0, 60.0),
            change_z: 60.0,
            draw_speed: 40.0,
            travel_speed: 120.0,
            z_speed: 12.0,
            accel: 1500.0,
            start_code: DEFAULT_START.into(),
            change_code: DEFAULT_CHANGE.into(),
            end_code: DEFAULT_END.into(),
            binary: false,
        }
    }
}

impl Profile {
    pub fn z_down(&self) -> f64 {
        self.contact() - self.press
    }
    pub fn z_up(&self) -> f64 {
        self.contact() + self.lift()
    }
    /// Z-Wert im G-Code, bei dem die Spitze das Papier berührt
    pub fn contact(&self) -> f64 {
        match self.height {
            HeightMode::Touch => TOUCH_Z,
            _ => self.contact_z,
        }
    }
    pub fn lift(&self) -> f64 {
        match self.height {
            HeightMode::Fixed => self.lift,
            _ => self.gap,
        }
    }
    /// Kleinster erlaubter Z-Wert. Beim Antasten zählt Z ab dem Papier, die Düse ist dann
    /// um den Überstand des Stifts höher. Unter 0 fährt die Firmware nie.
    pub fn min_z(&self) -> f64 {
        (MIN_Z - (self.contact_z - self.contact())).max(0.0)
    }
    pub fn bed(&self) -> Rect {
        Rect::new(0.0, 0.0, self.bed_w, self.bed_h)
    }
    /// Erlaubter Bereich der Düse.
    pub fn nozzle_area(&self) -> Rect {
        Rect::new(0.0, self.min_nozzle_y.max(0.0), self.bed_w, self.bed_h)
    }
    /// Erlaubter Bereich des Stifts: auf dem Bett und für die Düse erreichbar.
    pub fn drawing_area(&self) -> Rect {
        self.area_for(self.offset)
    }
    /// Dasselbe für einen Stift, der etwas anders in seiner Kassette sitzt.
    pub fn area_for(&self, offset: Point) -> Rect {
        let n = self.nozzle_area();
        let bed = self.bed();
        Rect {
            min: pt(
                (n.min.x + offset.x).max(bed.min.x),
                (n.min.y + offset.y).max(bed.min.y),
            ),
            max: pt(
                (n.max.x + offset.x).min(bed.max.x),
                (n.max.y + offset.y).min(bed.max.y),
            ),
        }
    }
    /// Ab dieser Tiefe unter dem Kontaktpunkt ist Schluss, mit 1 mm Reserve im Federweg.
    pub fn press_limit(&self) -> f64 {
        PRESS_BLOCK.min(self.spring_travel - 1.0)
    }
}
