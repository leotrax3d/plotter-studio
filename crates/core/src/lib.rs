//! Kern von Plotter-Studio: Geometrie, Import, G-Code-Erzeugung und Prüfung.
//!
//! Alle Maße sind Millimeter in Stiftkoordinaten, X nach rechts, Y nach hinten.
//! Düsenkoordinaten gibt es nur im G-Code, umgerechnet in [`gcode::coords`].

pub mod calib;
mod cover;
pub mod doc;
pub mod fill;
pub mod font;
pub mod gcode;
pub mod geom;
pub mod method;
pub mod optimize;
pub mod portrait;
pub mod profile;
pub mod raster;
pub mod shape;
pub mod smooth;
pub mod store;
pub mod svg;
