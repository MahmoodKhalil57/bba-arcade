//! bba-web: the platform layer every arcade game talks through: one bus on the browser and on the desktop.
//!
//! Game code calls plain functions from anywhere (systems, helpers, co-op replay); this crate queues them and
//! [`BridgePlugin`] hands them out as Bevy messages and resources in `PreUpdate`, so the presentation packages
//! (`bba-ui` draws, `bba-synth` plays) and the game's own UI read them like any other Bevy data.
//!
//! - Out: [`toast`], [`float_text`], [`sfx`]/[`sfx_at`]/[`sfx_me`], [`event`]/[`event_all`], [`say`], [`labels`],
//!   [`hud`], [`view`]. The browser page around the canvas also gets a copy of `hud`, `event` and `view`
//!   (`window.BBA`), for automated tests and dev tools; it never draws them.
//! - In: [`ui_command`] (exported to JS, and callable from Rust) becomes a [`UiCmd`] message. The page's pointer
//!   lock (`lock 1/0`) is kept in the [`Shell`] resource; `setting <name> <value>` edits the [`Settings`].
//! - [`Screen`]: where the player is (title, playing, paused), a Bevy state every package and game follows.
//! - The page: [`capture`] the mouse, [`fullscreen`], [`backend`] name, [`open_url`] / [`home_url`], URL switches with [`url_flag`].
//! - [`settings`]: the player's settings (volume, sensitivity, field of view, shadows...), kept between visits.
//! - [`echo`]: while hosting a co-op game, every sound, toast and effect is also queued for the guests.
//! - [`persist`]: key-value saves (browser localStorage, desktop JSON files).
pub mod echo;
pub mod persist;
pub mod settings;

pub use settings::{Level, SENS_BASE, Settings, Switch};

use bevy::prelude::*;
use echo::{Echo, fwd};
use std::sync::Mutex;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

// the page's mirror (window.BBA, installed by the arcade host page before the wasm starts)
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = BBA, js_name = hud)]
    fn js_hud(json: &str);
    #[wasm_bindgen(js_namespace = BBA, js_name = event)]
    fn js_event(name: &str, json: &str);
    #[wasm_bindgen(js_namespace = BBA, js_name = view)]
    fn js_view(px: f32, py: f32, pz: f32, yaw: f32, pitch: f32, fov: f32, under: f32);
    #[wasm_bindgen(js_namespace = BBA, js_name = capture)]
    fn js_capture(on: bool);
    #[wasm_bindgen(js_namespace = BBA, js_name = backend)]
    fn js_backend() -> String;
    #[wasm_bindgen(js_namespace = BBA, js_name = paste)]
    fn js_paste();
}

// ---------------------------------------------------------------- messages and resources

/// a message in the toast column (`html` is bba-ui markup: `<b>`, `<kbd>`, `<small>`, colours...)
#[derive(Message, Clone, Debug)]
pub struct Toast { pub html: String, pub big: bool, pub ms: u32 }
/// a word or number floating up from a world point
#[derive(Message, Clone, Debug)]
pub struct FloatText { pub p: Vec3, pub text: String, pub color: String, pub size: f32 }
/// a sound: `p` None = 2D (yours), else positional; `a` and `s` are free arguments for the sound's recipe
#[derive(Message, Clone, Debug)]
pub struct Sfx { pub name: String, pub p: Option<Vec3>, pub a: f32, pub s: String }
/// a named event with a JSON payload (`data` is `Null` for "off")
#[derive(Message, Clone, Debug)]
pub struct GameEvent { pub name: String, pub data: serde_json::Value }
/// one command from the page, a test, or the game's own menus
#[derive(Message, Clone, Debug)]
pub struct UiCmd { pub cmd: String, pub arg: String }

/// the game's HUD state, as last sent with [`hud`] (its own UI reads it; `fresh` = changed this frame)
#[derive(Resource, Default)]
pub struct Hud { pub data: serde_json::Value, pub fresh: bool }
impl Hud {
    pub fn f(&self, k: &str) -> f32 { self.data.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32 }
    pub fn s(&self, k: &str) -> &str { self.data.get(k).and_then(|v| v.as_str()).unwrap_or("") }
    pub fn b(&self, k: &str) -> Option<bool> { self.data.get(k).and_then(|v| v.as_bool()) }
}

/// where the player looks from, as last sent with [`view`] (sound panning, world labels, the underwater filter)
#[derive(Resource, Clone, Copy, Debug)]
pub struct View { pub p: Vec3, pub yaw: f32, pub pitch: f32, pub fov: f32, pub under: bool }
impl Default for View { fn default() -> Self { View { p: Vec3::ZERO, yaw: 0.0, pitch: 0.0, fov: 70.0, under: false } } }
impl View {
    /// the camera's right vector on the ground plane (yaw 0 looks down +z)
    pub fn right(&self) -> Vec3 { Vec3::new(-self.yaw.cos(), 0.0, self.yaw.sin()) }
}

/// where the player is. The game moves Title -> Play; bba-ui's pause menu moves Play <-> Paused.
/// On the title screen world sounds and world labels stay quiet; play input only counts in `Play`.
#[derive(States, Default, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Screen { #[default] Title, Play, Paused }

/// what the page and the input devices are doing (facts, not a mode: any mix is possible)
#[derive(Resource, Default)]
pub struct Shell {
    /// the mouse is captured (pointer lock)
    pub locked: bool,
    /// the game wants the mouse captured on the next click (set with [`capture`])
    pub want_capture: bool,
    /// a text field has the keyboard: games should ignore key presses
    pub typing: bool,
    /// a co-op session is on: the world can't stop for a menu (set by the game)
    pub online: bool,
}

// ---------------------------------------------------------------- the queue

#[derive(Default)]
struct Bus { toasts: Vec<Toast>, floats: Vec<FloatText>, sfx: Vec<Sfx>, events: Vec<(String, String)>, hud: Option<String>, view: Option<View>, cmds: Vec<(String, String)>, capture: Option<bool> }
static BUS: Mutex<Bus> = Mutex::new(Bus { toasts: Vec::new(), floats: Vec::new(), sfx: Vec::new(), events: Vec::new(), hud: None, view: None, cmds: Vec::new(), capture: None });
fn bus() -> std::sync::MutexGuard<'static, Bus> { BUS.lock().unwrap_or_else(|e| e.into_inner()) }

fn put_sfx(name: &str, p: Option<Vec3>, a: f32, s: &str) { bus().sfx.push(Sfx { name: name.into(), p, a, s: s.into() }); }
fn put_toast(html: &str, big: bool, ms: u32) { bus().toasts.push(Toast { html: html.into(), big, ms }); }
fn put_float(p: Vec3, text: &str, color: &str, size: f32) { bus().floats.push(FloatText { p, text: text.into(), color: color.into(), size }); }
fn put_event(name: &str, json: &str) {
    #[cfg(target_arch = "wasm32")]
    js_event(name, json);
    bus().events.push((name.into(), json.into()));
}

// ---------------------------------------------------------------- the game's calls

/// a switch from the page URL (`?noshadow=1`); on the desktop build, from the command line (`--noshadow`)
pub fn url_flag(name: &str) -> bool { url_param(name).is_some_and(|v| v == "1") }
/// a value from the page URL (`?room=AB12C`); desktop: `--room=AB12C` (`--room` alone = "1")
pub fn url_param(name: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let s = web_sys::window()?.location().search().ok()?;
        s.trim_start_matches('?').split('&').find_map(|kv| {
            let (k, v) = kv.split_once('=').unwrap_or((kv, "1"));
            (k == name).then(|| v.to_string())
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::args().find_map(|a| {
            let a = a.strip_prefix("--")?;
            let (k, v) = a.split_once('=').unwrap_or((a, "1"));
            (k == name).then(|| v.to_string())
        })
    }
}

/// a positional sound, heard by everyone near it (`s`: a free-form variant string for the recipe)
pub fn sfx_at(name: &str, p: Vec3, a: f32, s: &str) { put_sfx(name, Some(p), a, s); fwd(Echo::Sfx(name.into(), p.into(), a, s.into())); }
/// a sound with no position; co-op guests hear it too
pub fn sfx(name: &str, a: f32) { put_sfx(name, None, a, ""); fwd(Echo::Head(name.into(), a)); }
/// a sound only this player hears (their own hurt sound, menu ticks)
pub fn sfx_me(name: &str, a: f32) { put_sfx(name, None, a, ""); }
/// a message at the top of the screen, for everyone
pub fn toast(html: &str, big: bool, ms: u32) { put_toast(html, big, ms); fwd(Echo::Toast(html.into(), big, ms)); }
/// a toast for one player: this keyboard's (`local`), or (when hosting) the guest with id `id`
pub fn toast_to(id: u8, local: bool, html: &str, big: bool, ms: u32) {
    if local { put_toast(html, big, ms); } else { echo::personal(id, Echo::Toast(html.into(), big, ms)); }
}
/// a toast only on this screen (menus, connection trouble)
pub fn toast_me(html: &str, big: bool, ms: u32) { put_toast(html, big, ms); }
/// a number or word that floats up from a point in the world
pub fn float_text(p: Vec3, text: &str, color: &str, size: f32) { put_float(p, text, color, size); fwd(Echo::Float(p.into(), text.into(), color.into(), size)); }
/// the HUD state as JSON (whatever the game's UI expects), never echoed
pub fn hud(json: &str) {
    #[cfg(target_arch = "wasm32")]
    js_hud(json);
    bus().hud = Some(json.to_string());
}
/// where the camera is, so sounds pan and world labels follow; `under` = 1 under water
pub fn view(p: Vec3, yaw: f32, pitch: f32, fov: f32, under: f32) {
    #[cfg(target_arch = "wasm32")]
    js_view(p.x, p.y, p.z, yaw, pitch, fov, under);
    bus().view = Some(View { p, yaw, pitch, fov, under: under > 0.5 });
}
/// a named event with a JSON payload for this player only
pub fn event(name: &str, json: &str) { put_event(name, json); }
/// a named event for this player and every co-op guest (boss bars, fades, cutscenes)
pub fn event_all(name: &str, json: &str) { put_event(name, json); fwd(Echo::Ev(name.into(), json.into())); }
/// a speech bubble over a character's head (`id` = which character, so a new line replaces the old one)
pub fn say(id: u32, who: &str, p: Vec3, html: &str, ms: u32) {
    let j = serde_json::json!({ "id": id, "who": who, "p": [p.x, p.y, p.z], "html": html, "ms": ms }).to_string();
    event_all("say", &j);
}
/// world-space labels (prices, signs): `labels` replaces the whole set, `add_label` adds or replaces one, `label` edits one.
/// Each is `{ id, html, p: [x, y, z], cls, d }` (`cls`: a style such as "q", "price", "warn"; `d`: hide beyond d metres)
pub fn labels(list: &serde_json::Value) { put_event("labels", &list.to_string()); }
pub fn add_label(id: u32, html: &str, p: Vec3, cls: &str, d: f32) { put_event("addlabel", &serde_json::json!({ "id": id, "p": [p.x, p.y, p.z], "html": html, "cls": cls, "d": d }).to_string()); }
pub fn label(id: u32, html: &str) { put_event("label", &serde_json::json!({ "id": id, "html": html }).to_string()); }
/// name tags over other players: `[(name, head position)]`
pub fn tags(list: &[(String, Vec3)]) {
    put_event("tags", &serde_json::Value::Array(list.iter().map(|(n, p)| serde_json::json!({ "n": n, "p": [p.x, p.y, p.z] })).collect()).to_string());
}

/// ask for the mouse: the next click on the game captures it (browser pointer lock / desktop cursor grab); false releases it
pub fn capture(on: bool) { bus().capture = Some(on); }
/// fill the screen (browser: the page goes fullscreen, so call it from a click; desktop: borderless fullscreen)
pub fn fullscreen(on: bool) {
    #[cfg(target_arch = "wasm32")]
    {
        let Some(d) = web_sys::window().and_then(|w| w.document()) else { return; };
        if on { if let Some(el) = d.document_element() { let _ = el.request_fullscreen(); } } else if d.fullscreen_element().is_some() { d.exit_fullscreen(); }
    }
    #[cfg(not(target_arch = "wasm32"))]
    FULL_REQ.store(if on { 2 } else { 1 }, std::sync::atomic::Ordering::Relaxed);
}
/// is the game filling the screen right now? (the player can also leave fullscreen with the browser's own keys)
pub fn is_fullscreen() -> bool {
    #[cfg(target_arch = "wasm32")]
    { web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.fullscreen_element().is_some()) }
    #[cfg(not(target_arch = "wasm32"))]
    { FULLSCREEN.load(std::sync::atomic::Ordering::Relaxed) }
}
#[cfg(not(target_arch = "wasm32"))]
static FULLSCREEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// desktop: a pending [`fullscreen`] request (0 none, 1 off, 2 on)
#[cfg(not(target_arch = "wasm32"))]
static FULL_REQ: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// which renderer runs the game: "webgpu", "webgl2" or "native"
pub fn backend() -> String {
    #[cfg(target_arch = "wasm32")]
    { js_backend() }
    #[cfg(not(target_arch = "wasm32"))]
    { "native".into() }
}
/// go to another page (the arcade, a link); desktop builds quit instead
pub fn open_url(url: &str) {
    #[cfg(target_arch = "wasm32")]
    { if let Some(w) = web_sys::window() { let _ = w.location().assign(url); } }
    #[cfg(not(target_arch = "wasm32"))]
    { let _ = url; std::process::exit(0); }
}
/// open a page in a new tab, the game stays open (desktop: nothing)
pub fn open_tab(url: &str) {
    #[cfg(target_arch = "wasm32")]
    { if let Some(w) = web_sys::window() { let _ = w.open_with_url_and_target(url, "_blank"); } }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = url;
}
/// ask the page for the clipboard's text (the browser may ask the player first); it arrives as a `paste` command
pub fn paste() {
    #[cfg(target_arch = "wasm32")]
    js_paste();
}
/// the arcade's homepage: relative inside the arcade, its full address on a game's own site (the host page sets it)
pub fn home_url() -> String {
    #[cfg(target_arch = "wasm32")]
    if let Some(w) = web_sys::window() && let Ok(v) = js_sys::Reflect::get(&w, &"BBA_HOME".into()) && let Some(s) = v.as_string() { return s; }
    "../../".into()
}
/// reload the page (desktop: quit)
pub fn reload() {
    #[cfg(target_arch = "wasm32")]
    { if let Some(w) = web_sys::window() { let _ = w.location().reload(); } }
    #[cfg(not(target_arch = "wasm32"))]
    std::process::exit(0);
}

/// a command for the game: from the page (`BBATEST.cmd`), a test, or the game's own menus.
/// Understood here: "lock" 1/0 (pointer lock), "setting" <name> <value> (see [`Settings::set`])
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn ui_command(cmd: String, arg: String) { bus().cmds.push((cmd, arg)); }
/// the same, from Rust
pub fn command(cmd: &str, arg: &str) { ui_command(cmd.into(), arg.into()); }
/// drop everything queued (a new app in the same process, e.g. the next headless test, starts clean)
pub fn clear_bus() { *bus() = Bus::default(); }

// ---------------------------------------------------------------- plugin

/// the system set that hands out this frame's bus (in `PreUpdate`): order readers that run in `PreUpdate` after it
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct BusSet;

pub struct BridgePlugin;
impl Plugin for BridgePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<UiCmd>().add_message::<Toast>().add_message::<FloatText>().add_message::<Sfx>().add_message::<GameEvent>()
            .init_state::<Screen>().init_resource::<Shell>().init_resource::<Hud>().init_resource::<View>().init_resource::<Settings>()
            .add_systems(PreStartup, settings::load)
            .add_systems(PreUpdate, drain.in_set(BusSet).after(bevy::input::InputSystems))
            .add_systems(Last, settings::save);
        #[cfg(not(target_arch = "wasm32"))]
        app.init_resource::<GrabNow>().add_systems(PostUpdate, (grab_mouse, fill_screen));
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct Out<'w> {
    cmds: MessageWriter<'w, UiCmd>,
    toasts: MessageWriter<'w, Toast>,
    floats: MessageWriter<'w, FloatText>,
    sfx: MessageWriter<'w, Sfx>,
    events: MessageWriter<'w, GameEvent>,
}

/// desktop: capture the mouse right away (no click needed, unlike the browser)
#[cfg(not(target_arch = "wasm32"))]
#[derive(Resource, Default)]
struct GrabNow(bool);
#[cfg(not(target_arch = "wasm32"))]
fn fill_screen(mut win: Query<&mut Window, With<bevy::window::PrimaryWindow>>) {
    use bevy::window::{MonitorSelection, WindowMode};
    let Ok(mut w) = win.single_mut() else { return; };
    match FULL_REQ.swap(0, std::sync::atomic::Ordering::Relaxed) {
        2 => w.mode = WindowMode::BorderlessFullscreen(MonitorSelection::Current),
        1 => w.mode = WindowMode::Windowed,
        _ => {}
    }
    FULLSCREEN.store(w.mode != WindowMode::Windowed, std::sync::atomic::Ordering::Relaxed);
}

fn drain(mut out: Out, mut shell: ResMut<Shell>, mut hud: ResMut<Hud>, mut view: ResMut<View>, mut set: ResMut<Settings>,
    #[cfg(not(target_arch = "wasm32"))] mut grab_now: ResMut<GrabNow>) {
    let b = std::mem::take(&mut *bus());
    hud.fresh = false;
    if let Some(h) = b.hud && let Ok(v) = serde_json::from_str(&h) { hud.data = v; hud.fresh = true; }
    if let Some(v) = b.view { *view = v; }
    if let Some(on) = b.capture {
        shell.want_capture = on;
        #[cfg(target_arch = "wasm32")]
        js_capture(on);
        #[cfg(not(target_arch = "wasm32"))]
        { grab_now.0 = on; }
    }
    for (cmd, arg) in b.cmds {
        match cmd.as_str() {
            "lock" => shell.locked = arg == "1",
            "setting" => if let Some((k, v)) = arg.split_once(' ') && !set.set(k, v.trim()) { warn!("setting: can't set {k} to {v}"); },
            _ => {}
        }
        out.cmds.write(UiCmd { cmd, arg });
    }
    out.toasts.write_batch(b.toasts);
    out.floats.write_batch(b.floats);
    out.sfx.write_batch(b.sfx);
    for (name, json) in b.events {
        out.events.write(GameEvent { name, data: serde_json::from_str(&json).unwrap_or(serde_json::Value::Null) });
    }
}

/// desktop: a click captures the mouse when the game wants it (like the browser's pointer lock), Esc releases it
#[cfg(not(target_arch = "wasm32"))]
fn grab_mouse(mouse: Res<ButtonInput<MouseButton>>, keys: Res<ButtonInput<KeyCode>>, mut shell: ResMut<Shell>, mut now: ResMut<GrabNow>,
    mut cur: Query<&mut bevy::window::CursorOptions, With<bevy::window::PrimaryWindow>>) {
    use bevy::window::CursorGrabMode;
    let Ok(mut c) = cur.single_mut() else { return; };
    let grab = shell.want_capture && !shell.locked && (mouse.just_pressed(MouseButton::Left) || std::mem::take(&mut now.0));
    let release = shell.locked && (keys.just_pressed(KeyCode::Escape) || !shell.want_capture);
    if grab {
        // Windows can't lock the cursor in place, only confine it; raw mouse motion still arrives either way
        c.grab_mode = if cfg!(target_os = "windows") { CursorGrabMode::Confined } else { CursorGrabMode::Locked };
        c.visible = false; shell.locked = true;
    } else if release { c.grab_mode = CursorGrabMode::None; c.visible = true; shell.locked = false; }
}

/// replay an echo locally (a co-op guest calls this for everything the host sends)
pub fn play_echo(e: Echo) {
    match e {
        Echo::Sfx(n, p, a, s) => put_sfx(&n, Some(Vec3::from(p)), a, &s),
        Echo::Head(n, a) => put_sfx(&n, None, a, ""),
        Echo::Toast(h, b, ms) => put_toast(&h, b, ms),
        Echo::Float(p, t, c, sz) => put_float(Vec3::from(p), &t, &c, sz),
        Echo::Ev(n, j) => put_event(&n, &j),
        Echo::Custom(k, d) => echo::replay_custom(&k, &d),
    }
}
