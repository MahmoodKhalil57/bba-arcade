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

/// the on/off settings
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Switch { Muted, InvertY, Shadows, Bloom, ShowFps, Motion }
impl Switch {
    pub const ALL: [Switch; 6] = [Switch::Muted, Switch::InvertY, Switch::Shadows, Switch::Bloom, Switch::ShowFps, Switch::Motion];
    /// its name in the `setting` command and in saves
    pub fn name(self) -> &'static str {
        match self { Switch::Muted => "muted", Switch::InvertY => "invert_y", Switch::Shadows => "shadows", Switch::Bloom => "bloom", Switch::ShowFps => "show_fps", Switch::Motion => "motion" }
    }
}

/// the settings set with a slider
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Level { Volume, Sens, Fov }
impl Level {
    pub const ALL: [Level; 3] = [Level::Volume, Level::Sens, Level::Fov];
    pub fn name(self) -> &'static str { match self { Level::Volume => "volume", Level::Sens => "sens", Level::Fov => "fov" } }
    /// the values it can take
    pub fn range(self) -> (f32, f32) { match self { Level::Volume => (0.0, 1.0), Level::Sens => (0.1, 5.0), Level::Fov => (50.0, 110.0) } }
}

impl Settings {
    pub fn switch(&self, s: Switch) -> bool {
        match s { Switch::Muted => self.muted, Switch::InvertY => self.invert_y, Switch::Shadows => self.shadows, Switch::Bloom => self.bloom, Switch::ShowFps => self.show_fps, Switch::Motion => self.motion }
    }
    pub fn set_switch(&mut self, s: Switch, on: bool) {
        let v = match s { Switch::Muted => &mut self.muted, Switch::InvertY => &mut self.invert_y, Switch::Shadows => &mut self.shadows, Switch::Bloom => &mut self.bloom, Switch::ShowFps => &mut self.show_fps, Switch::Motion => &mut self.motion };
        *v = on;
    }
    pub fn level(&self, l: Level) -> f32 { match l { Level::Volume => self.volume, Level::Sens => self.sens, Level::Fov => self.fov } }
    /// clamped to the level's range
    pub fn set_level(&mut self, l: Level, x: f32) {
        let (lo, hi) = l.range();
        let v = match l { Level::Volume => &mut self.volume, Level::Sens => &mut self.sens, Level::Fov => &mut self.fov };
        *v = x.clamp(lo, hi);
    }
    /// set one value by name (the `setting` command); false if the name or value doesn't fit
    pub fn set(&mut self, name: &str, v: &str) -> bool {
        if let Some(l) = Level::ALL.into_iter().find(|l| l.name() == name) && let Ok(x) = v.parse::<f32>() { self.set_level(l, x); return true; }
        let on = match v { "1" | "true" | "on" => true, "0" | "false" | "off" => false, _ => return false };
        let Some(s) = Switch::ALL.into_iter().find(|s| s.name() == name) else { return false; };
        self.set_switch(s, on);
        true
    }
}

/// read at the first frame, not when the app is built: a replay or test has set up its saves by then
pub(crate) fn load(mut cmd: Commands) { cmd.insert_resource(crate::persist::read(KEY).and_then(|s| serde_json::from_str::<Settings>(&s).ok()).unwrap_or_default()); }

pub(crate) fn save(s: Res<Settings>) {
    if s.is_changed() && !s.is_added() && let Ok(j) = serde_json::to_string(&*s) { crate::persist::write(KEY, &j); }
}
