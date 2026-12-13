//! bba-input: named, rebindable controls. Gameplay asks for actions ("jump"), never for keys, so players can rebind
//! them (bba-ui's settings menu does) and every key hint in the UI follows (`<kbd>@jump</kbd>` in bba-ui markup).
//!
//! ```ignore
//! pub const JUMP: Control = Control::new("jump", "Jump", &[key(KeyCode::Space)]);
//! pub const THROW: Control = Control::new("throw", "Throw", &[mouse(MouseButton::Right), key(KeyCode::KeyQ)]);
//! const CONTROLS: &[Control] = &[JUMP, THROW];
//! // bba-app adds InputPlugin with the game's list; packages add their own with `app.add_controls(...)`
//! fn jump(c: Controls, ...) { if c.just_pressed(JUMP) { ... } }
//! ```
//!
//! - Controls are constants, so a misspelt control is a compile error. Markup names them by id (`<kbd>@jump</kbd>`);
//!   an id no control has fails a debug assertion.
//! - Each control has up to [`SLOTS`] bindings (keyboard keys or mouse buttons); its defaults are its first ones.
//! - [`Keymap`] holds the current bindings and saves them between visits (per game). [`Keymap::name`] gives the
//!   short names to show ("E", "RMB/Q").
//! - [`Rebinding`]: set it to `Some((control, slot))` and the next key or mouse button pressed becomes that binding
//!   (Esc cancels, Backspace / Delete clears the slot). A key taken from another control is removed there.
//! - [`Controls`] reads nothing while a text field has the keyboard or a rebind is waiting.
use bba_web::{Shell, persist};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

/// a keyboard key or a mouse button
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Input { Key(KeyCode), Mouse(MouseButton) }
pub const fn key(k: KeyCode) -> Input { Input::Key(k) }
pub const fn mouse(m: MouseButton) -> Input { Input::Mouse(m) }

/// how many bindings one control can have
pub const SLOTS: usize = 2;

/// a named action and its default bindings (`label` is what the settings menu shows)
#[derive(Clone, Copy, Debug)]
pub struct Control { pub id: &'static str, pub label: &'static str, pub keys: &'static [Input] }
impl Control {
    pub const fn new(id: &'static str, label: &'static str, keys: &'static [Input]) -> Self { Control { id, label, keys } }
    fn defaults(&self) -> [Option<Input>; SLOTS] { std::array::from_fn(|i| self.keys.get(i).copied()) }
}

struct Entry { c: Control, now: [Option<Input>; SLOTS] }

/// every control and its current bindings
#[derive(Resource, Default)]
pub struct Keymap { list: Vec<Entry>, save_key: Option<String> }
impl Keymap {
    fn add(&mut self, cs: &[Control]) {
        for c in cs {
            debug_assert!(!c.id.contains(char::is_whitespace) && !c.id.contains('@'), "bba-input: a control id can't have spaces or @: {:?}", c.id);
            match self.list.iter().find(|e| e.c.id == c.id) {
                Some(e) => debug_assert!(e.c.label == c.label, "bba-input: two different controls named {:?}", c.id),
                None => self.list.push(Entry { c: *c, now: c.defaults() }),
            }
        }
    }
    fn entry(&self, id: &str) -> Option<&Entry> {
        let e = self.list.iter().find(|e| e.c.id == id);
        debug_assert!(e.is_some() || self.list.is_empty(), "bba-input: no control named {id:?}");
        if e.is_none() { warn_once!("bba-input: no control named {id:?}"); }
        e
    }
    /// (control, current bindings), in the order they were added
    pub fn controls(&self) -> impl Iterator<Item = (&Control, [Option<Input>; SLOTS])> { self.list.iter().map(|e| (&e.c, e.now)) }
    /// the bindings of a control
    pub fn bound(&self, id: &str) -> [Option<Input>; SLOTS] { self.entry(id).map(|e| e.now).unwrap_or_default() }
    /// what to show for a control: its bindings' short names joined with "/" ("RMB/Q"), or "unbound"
    pub fn name(&self, id: &str) -> String {
        let v: Vec<String> = self.bound(id).into_iter().flatten().map(input_name).collect();
        if v.is_empty() { "unbound".into() } else { v.join("/") }
    }
    /// set (or clear) one binding; returns the control the input was taken from, if any
    pub fn bind(&mut self, id: &str, slot: usize, input: Option<Input>) -> Option<&'static str> {
        if slot >= SLOTS || !self.list.iter().any(|e| e.c.id == id) { return None; }
        let mut taken = None;
        if let Some(i) = input {
            for e in &mut self.list {
                for (s, b) in e.now.iter_mut().enumerate() {
                    if *b == Some(i) && !(e.c.id == id && s == slot) { *b = None; if e.c.id != id { taken = Some(e.c.id); } }
                }
            }
        }
        if let Some(e) = self.list.iter_mut().find(|e| e.c.id == id) { e.now[slot] = input; }
        taken
    }
    /// every control back to its defaults
    pub fn reset(&mut self) { for e in &mut self.list { e.now = e.c.defaults(); } }
    /// a control's label
    pub fn label(&self, id: &str) -> &'static str { self.entry(id).map(|e| e.c.label).unwrap_or("") }
}

/// a rebind waiting for the player's next press: (control, slot)
#[derive(Resource, Default)]
pub struct Rebinding(pub Option<(&'static str, usize)>);

/// read controls in a system: `c.pressed(FORWARD)`, `c.just_pressed(JUMP)`, `c.just_released(THROW)`
#[derive(SystemParam)]
pub struct Controls<'w> {
    pub map: Res<'w, Keymap>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    shell: Res<'w, Shell>,
    rebind: Res<'w, Rebinding>,
}
impl Controls<'_> {
    fn any(&self, c: Control, k: impl Fn(&ButtonInput<KeyCode>, KeyCode) -> bool, m: impl Fn(&ButtonInput<MouseButton>, MouseButton) -> bool) -> bool {
        if self.shell.typing || self.rebind.0.is_some() { return false; }
        self.map.bound(c.id).into_iter().flatten().any(|i| match i { Input::Key(c) => k(&self.keys, c), Input::Mouse(b) => m(&self.mouse, b) })
    }
    pub fn pressed(&self, c: Control) -> bool { self.any(c, |k, c| k.pressed(c), |m, b| m.pressed(b)) }
    pub fn just_pressed(&self, c: Control) -> bool { self.any(c, |k, c| k.just_pressed(c), |m, b| m.just_pressed(b)) }
    pub fn just_released(&self, c: Control) -> bool { self.any(c, |k, c| k.just_released(c), |m, b| m.just_released(b)) }
}

/// add controls from a package (bba-synth's "mute"); the game's own come through [`InputPlugin`]
pub trait AddControls { fn add_controls(&mut self, cs: &'static [Control]) -> &mut Self; }
impl AddControls for App {
    fn add_controls(&mut self, cs: &'static [Control]) -> &mut Self {
        self.world_mut().get_resource_or_insert_with(Keymap::default).add(cs);
        self
    }
}

/// the rebind capture runs here (in `PreUpdate`): UI that reacts to clicks should run after it
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct RebindSet;

/// the game's controls; `save_key` is where its bindings are kept (e.g. "dam_keys")
pub struct InputPlugin { pub controls: &'static [Control], pub save_key: String }
impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.add_controls(self.controls);
        app.world_mut().resource_mut::<Keymap>().save_key = Some(self.save_key.clone());
        app.init_resource::<Rebinding>()
            .add_systems(PreStartup, load)
            .add_systems(PreUpdate, capture.in_set(RebindSet).after(bba_web::BusSet))
            .add_systems(Last, save);
    }
}

fn load(mut map: ResMut<Keymap>) {
    let Some(k) = map.save_key.clone() else { return; };
    let Some(saved) = persist::read(&k).and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()) else { return; };
    for e in &mut map.list {
        let Some(list) = saved.get(e.c.id).and_then(|v| v.as_array()) else { continue; };
        e.now = std::array::from_fn(|i| list.get(i).and_then(|v| v.as_str()).and_then(parse_input));
    }
    map.set_changed();
}

fn save(map: Res<Keymap>, mut first: Local<bool>) {
    // the first change is the load itself
    if !map.is_changed() || !std::mem::replace(&mut *first, true) { return; }
    let Some(k) = &map.save_key else { return; };
    let o: serde_json::Map<String, serde_json::Value> = map.list.iter()
        .map(|e| (e.c.id.to_string(), e.now.iter().map(|b| b.map(input_code).into()).collect::<Vec<serde_json::Value>>().into())).collect();
    persist::write(k, &serde_json::Value::Object(o).to_string());
}

/// the player's next press becomes the waiting binding; it is consumed so the menu under the cursor doesn't see it
fn capture(mut rb: ResMut<Rebinding>, mut keys: ResMut<ButtonInput<KeyCode>>, mut mouse: ResMut<ButtonInput<MouseButton>>, mut map: ResMut<Keymap>) {
    let Some((id, slot)) = rb.0 else { return; };
    let k = keys.get_just_pressed().next().copied();
    let m = mouse.get_just_pressed().next().copied();
    let done = match (k, m) {
        (Some(KeyCode::Escape), _) => true,
        (Some(KeyCode::Backspace | KeyCode::Delete), _) => { map.bind(id, slot, None); true }
        (Some(c), _) => { let from = map.bind(id, slot, Some(Input::Key(c))); taken(&map, from); true }
        (None, Some(b)) => { let from = map.bind(id, slot, Some(Input::Mouse(b))); taken(&map, from); true }
        _ => false,
    };
    if let Some(c) = k { keys.clear_just_pressed(c); }
    if let Some(b) = m { mouse.clear_just_pressed(b); }
    if done { rb.0 = None; }
}
/// say so when a binding was taken from another control
fn taken(map: &Keymap, from: Option<&str>) {
    if let Some(f) = from { bba_web::toast_me(&format!("moved from <b>{}</b>", map.label(f)), false, 2500); }
}

macro_rules! key_table {
    ($($k:ident => $n:expr),* $(,)?) => { const KEYS: &[(KeyCode, &str, &str)] = &[$((KeyCode::$k, stringify!($k), $n)),*]; };
}
key_table! {
    KeyA => "A", KeyB => "B", KeyC => "C", KeyD => "D", KeyE => "E", KeyF => "F", KeyG => "G", KeyH => "H", KeyI => "I",
    KeyJ => "J", KeyK => "K", KeyL => "L", KeyM => "M", KeyN => "N", KeyO => "O", KeyP => "P", KeyQ => "Q", KeyR => "R",
    KeyS => "S", KeyT => "T", KeyU => "U", KeyV => "V", KeyW => "W", KeyX => "X", KeyY => "Y", KeyZ => "Z",
    Digit0 => "0", Digit1 => "1", Digit2 => "2", Digit3 => "3", Digit4 => "4", Digit5 => "5", Digit6 => "6", Digit7 => "7", Digit8 => "8", Digit9 => "9",
    F1 => "F1", F2 => "F2", F3 => "F3", F4 => "F4", F5 => "F5", F6 => "F6", F7 => "F7", F8 => "F8", F9 => "F9", F10 => "F10", F11 => "F11", F12 => "F12",
    Space => "Space", Enter => "Enter", Tab => "Tab", Backspace => "Backspace", Escape => "Esc", CapsLock => "Caps",
    ShiftLeft => "L-Shift", ShiftRight => "R-Shift", ControlLeft => "L-Ctrl", ControlRight => "R-Ctrl", AltLeft => "L-Alt", AltRight => "R-Alt",
    ArrowUp => "Up", ArrowDown => "Down", ArrowLeft => "Left", ArrowRight => "Right",
    Insert => "Ins", Delete => "Del", Home => "Home", End => "End", PageUp => "PgUp", PageDown => "PgDn",
    Minus => "-", Equal => "=", BracketLeft => "(", BracketRight => ")", Backslash => "\\", Semicolon => ";", Quote => "'",
    Comma => ",", Period => ".", Slash => "/", Backquote => "`",
    Numpad0 => "Num0", Numpad1 => "Num1", Numpad2 => "Num2", Numpad3 => "Num3", Numpad4 => "Num4", Numpad5 => "Num5",
    Numpad6 => "Num6", Numpad7 => "Num7", Numpad8 => "Num8", Numpad9 => "Num9", NumpadAdd => "Num+", NumpadSubtract => "Num-",
    NumpadMultiply => "Num*", NumpadDivide => "Num/", NumpadEnter => "NumEnter", NumpadDecimal => "Num.",
}
const BUTTONS: &[(MouseButton, &str, &str)] = &[
    (MouseButton::Left, "Mouse:Left", "LMB"), (MouseButton::Right, "Mouse:Right", "RMB"), (MouseButton::Middle, "Mouse:Middle", "MMB"),
    (MouseButton::Back, "Mouse:Back", "Mouse4"), (MouseButton::Forward, "Mouse:Forward", "Mouse5"),
];

/// a short name to show: "E", "Space", "L-Shift", "RMB"
pub fn input_name(i: Input) -> String {
    match i {
        Input::Key(k) => KEYS.iter().find(|x| x.0 == k).map(|x| x.2.to_string()).unwrap_or_else(|| format!("{k:?}")),
        Input::Mouse(m) => BUTTONS.iter().find(|x| x.0 == m).map(|x| x.2.to_string()).unwrap_or_else(|| format!("{m:?}")),
    }
}
/// a stable name to save ("KeyE", "Mouse:Right")
pub fn input_code(i: Input) -> String {
    match i {
        Input::Key(k) => KEYS.iter().find(|x| x.0 == k).map(|x| x.1.to_string()).unwrap_or_else(|| format!("{k:?}")),
        Input::Mouse(m) => BUTTONS.iter().find(|x| x.0 == m).map(|x| x.1.to_string()).unwrap_or_else(|| format!("{m:?}")),
    }
}
/// back from [`input_code`] (None for anything unknown)
pub fn parse_input(s: &str) -> Option<Input> {
    KEYS.iter().find(|x| x.1 == s).map(|x| Input::Key(x.0)).or_else(|| BUTTONS.iter().find(|x| x.1 == s).map(|x| Input::Mouse(x.0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    const C: &[Control] = &[Control::new("jump", "Jump", &[key(KeyCode::Space)]), Control::new("throw", "Throw", &[mouse(MouseButton::Right), key(KeyCode::KeyQ)])];

    #[test]
    fn names_codes_and_moves() {
        let mut m = Keymap::default();
        m.add(C);
        assert_eq!(m.name("throw"), "RMB/Q");
        assert_eq!(parse_input(&input_code(key(KeyCode::KeyQ))), Some(key(KeyCode::KeyQ)));
        assert_eq!(parse_input("Mouse:Right"), Some(mouse(MouseButton::Right)));
        // Q moves from throw to jump
        assert_eq!(m.bind("jump", 1, Some(key(KeyCode::KeyQ))), Some("throw"));
        assert_eq!(m.name("jump"), "Space/Q");
        assert_eq!(m.name("throw"), "RMB");
        m.bind("throw", 0, None);
        assert_eq!(m.name("throw"), "unbound");
        m.reset();
        assert_eq!(m.name("throw"), "RMB/Q");
    }
}
