//! bba-synth: sound effects with no audio files. Every sound is a short recipe of tones and filtered noise, played
//! through WebAudio from Rust (desktop builds stay silent for now).
//!
//! ```ignore
//! const SOUNDS: &[Sound] = &[
//!     Sound::new("coin", |v| { v.tone(880.0, 0.08, Wave::Triangle, 0.1); v.later(60.0, |v| v.tone(1320.0, 0.14, Wave::Triangle, 0.1)); }),
//!     Sound::new("splash", |v| v.noise_sweep(0.3, 0.12, 900.0, 2600.0, Filter::Band, 0.6)).range(5.0, 45.0).cooldown(0.05),
//! ];
//! app.add_plugins(SynthPlugin { sounds: SOUNDS });
//! bba_web::sfx_at("splash", pos, 1.0, "");   // from anywhere in the game
//! ```
//!
//! - [`Voice`]: what a recipe draws with: [`Voice::tone`], [`Voice::noise`], their `_sweep` versions, and
//!   [`Voice::later`] (schedules on the audio clock, keeping the pitch and position). `v.a` and `v.s` are the
//!   arguments the game passed to `sfx`.
//! - Every sound gets a round-robin pool of slightly different pitches and a retrigger cooldown, so repeats never
//!   sound like a machine gun.
//! - Positional sounds fade between `near` and `far` metres from the camera ([`bba_web::View`]), pan left/right and
//!   get more reverb with distance. Under water ([`bba_web::View::under`]) everything is muffled.
//! - Sounds are skipped on the title screen ([`bba_web::Screen::Title`]). Volume and mute are the player's
//!   [`bba_web::Settings`]; the "mute" control (`M` by default, rebindable through bba-input) toggles it.
use bba_input::{AddControls, Control, Controls, key};
use bba_web::{Screen, Settings, Sfx, View};
use bevy::prelude::*;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wave { Sine, Square, Saw, Triangle }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter { Low, High, Band }

/// one entry of the game's sound table
#[derive(Clone, Copy)]
pub struct Sound { pub name: &'static str, pub play: fn(&mut Voice), pub near: f32, pub far: f32, pub cooldown: f32 }
impl Sound {
    pub const fn new(name: &'static str, play: fn(&mut Voice)) -> Self { Sound { name, play, near: 4.0, far: 40.0, cooldown: 0.1 } }
    /// full volume within `near` metres, silent beyond `far`
    pub const fn range(self, near: f32, far: f32) -> Self { Sound { near, far, ..self } }
    /// minimum seconds between two plays
    pub const fn cooldown(self, s: f32) -> Self { Sound { cooldown: s, ..self } }
}

#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
struct Route { g: f32, pan: f32, wet: f32 }

/// what a sound recipe plays with. `a` and `s` are the arguments of the `sfx` call.
pub struct Voice<'a> {
    pub a: f32,
    pub s: &'a str,
    at: f64,
    pitch: f32,
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    route: Option<Route>,
    #[cfg(target_arch = "wasm32")]
    eng: &'a web::Engine,
    #[cfg(not(target_arch = "wasm32"))]
    _p: std::marker::PhantomData<&'a ()>,
}

impl Voice<'_> {
    /// an oscillator: frequency `f` Hz for `d` seconds at volume `v`
    pub fn tone(&mut self, f: f32, d: f32, w: Wave, v: f32) { self.osc(f, None, d, w, v); }
    /// an oscillator gliding from `f` to `f2` Hz
    pub fn sweep(&mut self, f: f32, f2: f32, d: f32, w: Wave, v: f32) { self.osc(f, Some(f2), d, w, v); }
    /// white noise through a filter at `fq` Hz (resonance `q`) for `d` seconds at volume `v`
    pub fn noise(&mut self, d: f32, v: f32, fq: f32, kind: Filter, q: f32) { self.hiss(d, v, fq, None, kind, q); }
    /// noise whose filter glides from `fq` to `fq2`
    pub fn noise_sweep(&mut self, d: f32, v: f32, fq: f32, fq2: f32, kind: Filter, q: f32) { self.hiss(d, v, fq, Some(fq2), kind, q); }
    /// play more of the sound `ms` milliseconds later (same pitch, same place)
    pub fn later(&mut self, ms: f32, f: impl FnOnce(&mut Self)) { self.at += ms as f64 / 1000.0; f(self); self.at -= ms as f64 / 1000.0; }

    fn osc(&self, f: f32, f2: Option<f32>, d: f32, w: Wave, v: f32) {
        let dz = self.pitch * (1.0 + (bba_core::rnd() - 0.5) * 0.012);
        #[cfg(target_arch = "wasm32")]
        self.eng.tone(self.at, f * dz, f2.map(|x| x * dz), d, w, v, self.route);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (f, f2, d, w, v, dz);
    }
    fn hiss(&self, d: f32, v: f32, fq: f32, fq2: Option<f32>, kind: Filter, q: f32) {
        #[cfg(target_arch = "wasm32")]
        self.eng.noise(self.at, d, v, fq, fq2, kind, q, self.pitch, self.route);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (d, v, fq, fq2, kind, q);
    }
}

pub struct SynthPlugin { pub sounds: &'static [Sound] }

#[derive(Resource)]
struct Table { sounds: HashMap<&'static str, Sound>, last: HashMap<&'static str, f64>, rr: HashMap<&'static str, usize> }

/// sound on / off
pub const MUTE: Control = Control::new("mute", "Sound on / off", &[key(KeyCode::KeyM)]);
const CONTROLS: &[Control] = &[MUTE];

impl Plugin for SynthPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Table { sounds: self.sounds.iter().map(|s| (s.name, *s)).collect(), last: default(), rr: default() })
            .add_controls(CONTROLS)
            .add_systems(PostUpdate, (unlock, mute, play, under));
        #[cfg(target_arch = "wasm32")]
        app.add_systems(PostUpdate, volume);
    }
}

// pitch pool: 0.95 .. 1.175 in steps of 0.025, walked 7 steps at a time
const POOL: usize = 10;
fn pool_pitch(i: usize) -> f32 { 0.95 + 0.025 * i as f32 }

/// the browser only lets sound start after the player touches the page: start (or resume) on any press
fn unlock(mouse: Res<ButtonInput<MouseButton>>, keys: Res<ButtonInput<KeyCode>>) {
    if mouse.get_just_pressed().next().is_some() || keys.get_just_pressed().next().is_some() {
        #[cfg(target_arch = "wasm32")]
        web::wake();
    }
}

fn mute(c: Controls, mut set: ResMut<Settings>) {
    if c.just_pressed(MUTE) {
        set.muted = !set.muted;
        bba_web::toast_me(if set.muted { "sound off" } else { "sound on" }, false, 1200);
    }
}

#[cfg(target_arch = "wasm32")]
fn volume(set: Res<Settings>) {
    if set.is_changed() { web::set_volume(set.volume); }
}

fn play(mut ev: MessageReader<Sfx>, screen: Res<State<Screen>>, set: Res<Settings>, view: Res<View>, time: Res<Time<Real>>, mut t: ResMut<Table>) {
    if *screen.get() == Screen::Title || set.muted { ev.clear(); return; }
    let now = time.elapsed_secs_f64();
    for e in ev.read() {
        let Some(snd) = t.sounds.get(e.name.as_str()).copied() else { continue; };
        if now - t.last.get(snd.name).copied().unwrap_or(-1e9) < snd.cooldown as f64 { continue; }
        // where it is: close sounds are "yours" (2D); far ones quieter, panned and wetter
        let route = match e.p {
            None => None,
            Some(p) => {
                let d = p.distance(view.p);
                let g = 1.0 - ((d - snd.near) / (snd.far - snd.near)).clamp(0.0, 1.0);
                if g <= 0.01 { continue; }
                if d < 1.6 { None } else {
                    let pan = (p - view.p).dot(view.right()) / d.max(1e-3);
                    Some(Route { g: g * g, pan: pan.clamp(-1.0, 1.0) * 0.8, wet: 0.12 + 0.55 * (1.0 - g) })
                }
            }
        };
        t.last.insert(snd.name, now);
        let start = t.rr.get(snd.name).copied().unwrap_or((bba_core::rnd() * POOL as f32) as usize);
        let i = (start + 7) % POOL;
        t.rr.insert(snd.name, i);
        #[cfg(target_arch = "wasm32")]
        web::with(|eng| (snd.play)(&mut Voice { a: e.a, s: &e.s, at: 0.0, pitch: pool_pitch(i), route, eng }));
        #[cfg(not(target_arch = "wasm32"))]
        (snd.play)(&mut Voice { a: e.a, s: &e.s, at: 0.0, pitch: pool_pitch(i), route, _p: default() });
    }
}

fn under(view: Res<View>, mut was: Local<bool>) {
    if view.under == *was { return; }
    *was = view.under;
    #[cfg(target_arch = "wasm32")]
    web::with(|eng| eng.muffle(view.under));
}

#[cfg(target_arch = "wasm32")]
mod web {
    use super::{Filter, Route, Wave};
    use std::cell::RefCell;
    use web_sys::*;

    pub struct Engine { ctx: AudioContext, master: GainNode, wet: GainNode, lp: BiquadFilterNode, noise: AudioBuffer, vol: GainNode }

    thread_local! {
        static ENG: RefCell<Option<Engine>> = const { RefCell::new(None) };
        static VOL: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
    }

    /// the player's volume (0..1), now or once sound starts
    pub fn set_volume(v: f32) {
        VOL.with(|x| x.set(v));
        with(|e| { let _ = e.vol.gain().set_target_at_time(v, e.ctx.current_time(), 0.03); });
    }

    /// create the audio graph on first use; resume it if the browser suspended it
    pub fn wake() {
        ENG.with(|e| {
            let mut e = e.borrow_mut();
            if e.is_none() { *e = build().ok(); }
            if let Some(eng) = e.as_ref() && eng.ctx.state() == AudioContextState::Suspended { let _ = eng.ctx.resume(); }
        });
    }
    /// run `f` with the engine, if sound has started
    pub fn with(f: impl FnOnce(&Engine)) { ENG.with(|e| if let Some(eng) = e.borrow().as_ref() { f(eng) }); }

    fn build() -> Result<Engine, wasm_bindgen::JsValue> {
        let ctx = AudioContext::new()?;
        let rate = ctx.sample_rate();
        // master bus: gain -> lowpass (under water) -> compressor -> volume -> speakers, plus a send into a generated room reverb
        let vol = ctx.create_gain()?; vol.gain().set_value(VOL.with(|x| x.get()));
        vol.connect_with_audio_node(&ctx.destination())?;
        let comp = ctx.create_dynamics_compressor()?;
        comp.threshold().set_value(-14.0); comp.ratio().set_value(5.0);
        comp.connect_with_audio_node(&vol)?;
        let master = ctx.create_gain()?; master.gain().set_value(0.9);
        let lp = ctx.create_biquad_filter()?; lp.set_type(BiquadFilterType::Lowpass); lp.frequency().set_value(20000.0);
        master.connect_with_audio_node(&lp)?; lp.connect_with_audio_node(&comp)?;
        let len = (rate * 1.4) as u32;
        let ir = ctx.create_buffer(2, len, rate)?;
        for c in 0..2 {
            let ch: Vec<f32> = (0..len).map(|i| (bba_core::rnd() * 2.0 - 1.0) * (1.0 - i as f32 / len as f32).powf(3.2)).collect();
            ir.copy_to_channel(&ch, c)?;
        }
        let conv = ctx.create_convolver()?; conv.set_buffer(Some(&ir));
        let wet = ctx.create_gain()?; wet.gain().set_value(0.35);
        wet.connect_with_audio_node(&conv)?; conv.connect_with_audio_node(&comp)?;
        let noise = ctx.create_buffer(1, rate as u32, rate)?;
        let ch: Vec<f32> = (0..rate as u32).map(|_| bba_core::rnd() * 2.0 - 1.0).collect();
        noise.copy_to_channel(&ch, 0)?;
        Ok(Engine { ctx, master, wet, lp, noise, vol })
    }

    fn wave(w: Wave) -> OscillatorType {
        match w { Wave::Sine => OscillatorType::Sine, Wave::Square => OscillatorType::Square, Wave::Saw => OscillatorType::Sawtooth, Wave::Triangle => OscillatorType::Triangle }
    }
    fn filter(f: Filter) -> BiquadFilterType {
        match f { Filter::Low => BiquadFilterType::Lowpass, Filter::High => BiquadFilterType::Highpass, Filter::Band => BiquadFilterType::Bandpass }
    }

    impl Engine {
        pub fn muffle(&self, on: bool) { let _ = self.lp.frequency().set_target_at_time(if on { 700.0 } else { 20000.0 }, self.ctx.current_time(), 0.05); }

        // where a voice goes: 2D straight to the master (a little reverb), 3D through distance gain + pan + more reverb
        fn out(&self, r: Option<Route>) -> Result<GainNode, wasm_bindgen::JsValue> {
            let g = self.ctx.create_gain()?;
            let send = self.ctx.create_gain()?;
            match r {
                None => { g.connect_with_audio_node(&self.master)?; send.gain().set_value(0.08); }
                Some(r) => {
                    g.gain().set_value(r.g);
                    let p = self.ctx.create_stereo_panner()?; p.pan().set_value(r.pan);
                    g.connect_with_audio_node(&p)?; p.connect_with_audio_node(&self.master)?;
                    send.gain().set_value(r.wet);
                }
            }
            g.connect_with_audio_node(&send)?; send.connect_with_audio_node(&self.wet)?;
            Ok(g)
        }

        fn env(&self, g: &GainNode, t: f64, d: f64, v: f32, attack: f64) -> Result<(), wasm_bindgen::JsValue> {
            g.gain().set_value_at_time(0.0001, t)?;
            g.gain().exponential_ramp_to_value_at_time(v.max(0.0002), t + attack)?;
            g.gain().exponential_ramp_to_value_at_time(0.001, t + d)?;
            Ok(())
        }

        pub fn tone(&self, at: f64, f: f32, f2: Option<f32>, d: f32, w: Wave, v: f32, r: Option<Route>) {
            let _ = (|| -> Result<(), wasm_bindgen::JsValue> {
                let t = self.ctx.current_time() + at; let d = d as f64;
                let o = self.ctx.create_oscillator()?; o.set_type(wave(w));
                o.frequency().set_value_at_time(f, t)?;
                if let Some(f2) = f2 { o.frequency().exponential_ramp_to_value_at_time(f2.max(1.0), t + d)?; }
                let g = self.ctx.create_gain()?; self.env(&g, t, d, v, 0.004)?;
                let out = self.out(r)?;
                o.connect_with_audio_node(&g)?; g.connect_with_audio_node(&out)?;
                o.start_with_when(t)?; o.stop_with_when(t + d + 0.03)?;
                Ok(())
            })();
        }

        pub fn noise(&self, at: f64, d: f32, v: f32, fq: f32, fq2: Option<f32>, kind: Filter, q: f32, pitch: f32, r: Option<Route>) {
            let _ = (|| -> Result<(), wasm_bindgen::JsValue> {
                let t = self.ctx.current_time() + at; let d = d as f64;
                let s = self.ctx.create_buffer_source()?; s.set_buffer(Some(&self.noise)); s.set_loop(true); s.playback_rate().set_value(pitch);
                let f = self.ctx.create_biquad_filter()?; f.set_type(filter(kind)); f.q().set_value(q);
                f.frequency().set_value_at_time(fq * pitch, t)?;
                if let Some(fq2) = fq2 { f.frequency().exponential_ramp_to_value_at_time((fq2 * pitch).max(1.0), t + d)?; }
                let g = self.ctx.create_gain()?; self.env(&g, t, d, v, 0.005)?;
                let out = self.out(r)?;
                s.connect_with_audio_node(&f)?; f.connect_with_audio_node(&g)?; g.connect_with_audio_node(&out)?;
                s.start_with_when_and_grain_offset(t, bba_core::rnd() as f64 * 0.5)?;
                AsRef::<AudioScheduledSourceNode>::as_ref(&s).stop_with_when(t + d + 0.03)?;
                Ok(())
            })();
        }
    }
}
