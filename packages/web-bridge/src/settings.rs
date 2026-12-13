//! The player's settings, shared by every arcade game and kept between visits (key `bba_settings`).
//!
//! Packages apply what they own: bba-synth the volume, bba-app shadows and bloom, bba-ui the menu that edits them.
//! Games read the rest (field of view, mouse sensitivity, camera motion, the FPS readout). Change it like any
//! resource; it saves itself after a change. Tests and menus can also send `setting <name> <value>`.
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

const KEY: &str = "bba_settings";

#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// master volume, 0..1
    pub volume: f32,
    pub muted: bool,
    /// mouse look speed, a multiplier on [`SENS_BASE`]
    pub sens: f32,
    pub invert_y: bool,
    /// base field of view in degrees (games add their own kicks on top)
    pub fov: f32,
    pub shadows: bool,
    pub bloom: bool,
    pub show_fps: bool,
    /// head bob, landing dips, camera shake
    pub motion: bool,
}
impl Default for Settings {
    fn default() -> Self { Settings { volume: 0.8, muted: false, sens: 1.0, invert_y: false, fov: 65.0, shadows: true, bloom: true, show_fps: true, motion: true } }
}

/// radians of turn per pixel of mouse motion at sensitivity 1
pub const SENS_BASE: f32 = 0.0022;

impl Settings {
    /// set one value by name (the `setting` command); false if the name or value doesn't fit
    pub fn set(&mut self, name: &str, v: &str) -> bool {
        let f = v.parse::<f32>().ok();
        let b = match v { "1" | "true" | "on" => Some(true), "0" | "false" | "off" => Some(false), _ => None };
        match (name, f, b) {
            ("volume", Some(x), _) => self.volume = x.clamp(0.0, 1.0),
            ("sens", Some(x), _) => self.sens = x.clamp(0.1, 5.0),
            ("fov", Some(x), _) => self.fov = x.clamp(50.0, 110.0),
            ("muted", _, Some(x)) => self.muted = x,
            ("invert_y", _, Some(x)) => self.invert_y = x,
            ("shadows", _, Some(x)) => self.shadows = x,
            ("bloom", _, Some(x)) => self.bloom = x,
            ("show_fps", _, Some(x)) => self.show_fps = x,
            ("motion", _, Some(x)) => self.motion = x,
            _ => return false,
        }
        true
    }
}

pub(crate) fn load() -> Settings { crate::persist::read(KEY).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() }

pub(crate) fn save(s: Res<Settings>) {
    if s.is_changed() && !s.is_added() && let Ok(j) = serde_json::to_string(&*s) { crate::persist::write(KEY, &j); }
}
