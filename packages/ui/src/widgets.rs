//! Widgets: buttons, text fields, sliders, bars, scrolling panels. All hit-testing is done here (no picking backend
//! needed), menus can be driven by tests with the `press <id>`, `type <id> <text>` and `slide <id> <value>` commands
//! ([`UiTest`], parsed from [`bba_web::command`]s), and the `ui` command answers with an event
//! `ui` = `{ texts: [every visible text], buttons: [{ id, on }], fields: [{ id, value }], sliders: [{ id, value }] }`.
use crate::{Face, Theme};
use bba_web::{Shell, UiCmd};
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;
use bevy::ui::{CalculatedClip, UiGlobalTransform};
use bevy::window::PrimaryWindow;

/// what tests can ask of the UI, parsed once from the page's text commands
#[derive(Message, Clone, Debug, PartialEq)]
pub enum UiTest {
    /// `press <id>`: press a button (if it is enabled)
    Press(String),
    /// `slide <id> <value>`: move a slider
    Slide(String, f32),
    /// `type <id> <text>`: fill a text field
    Type(String, String),
    /// `ui`: answer with the `ui` event
    Dump,
    /// `pause 1|0`: open / close the pause menu
    Pause(bool),
    /// `paste <text>`: the page's clipboard paste (Ctrl+V, or [`bba_web::paste`]) goes into the focused text field
    Paste(String),
    /// `paste_denied`: the browser wouldn't hand over the clipboard
    PasteDenied,
}
impl UiTest {
    /// `None`: not a UI command; `Some(Err)`: a UI command with bad arguments
    pub fn parse(cmd: &str, arg: &str) -> Option<Result<UiTest, String>> {
        Some(match cmd {
            "press" => Ok(UiTest::Press(arg.trim().into())),
            "slide" => arg.split_once(' ').and_then(|(id, v)| Some(UiTest::Slide(id.into(), v.trim().parse().ok()?))).ok_or(format!("slide: expected `<id> <number>`, got {arg:?}")),
            "type" => { let (id, text) = arg.split_once(' ').unwrap_or((arg, "")); Ok(UiTest::Type(id.into(), text.into())) }
            "ui" => Ok(UiTest::Dump),
            "pause" => match arg.trim() { "1" => Ok(UiTest::Pause(true)), "0" => Ok(UiTest::Pause(false)), _ => Err(format!("pause: 1 or 0, got {arg:?}")) },
            "paste" => Ok(UiTest::Paste(arg.into())),
            "paste_denied" => Ok(UiTest::PasteDenied),
            _ => return None,
        })
    }
}

/// a button was pressed (by mouse, by Enter in its field's form, or by the `press` command)
#[derive(Message, Clone, Debug)]
pub struct Clicked(pub String);
/// Enter was pressed in a text field
#[derive(Message, Clone, Debug)]
pub struct Submitted(pub String);

/// a clickable node; `id` is what [`Clicked`] carries
#[derive(Component, Clone, Debug)]
#[require(Node, BackgroundColor)]
pub struct Btn { pub id: String, pub look: BtnLook }
/// a button that can't be pressed right now (drawn faded)
#[derive(Component)]
pub struct Disabled;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BtnLook { Solid, Ghost, Link }

/// a single-line text field
#[derive(Component, Clone, Debug)]
#[require(Node)]
pub struct TextField { pub id: String, pub value: String, pub placeholder: String, pub max: usize, pub upper: bool, pub focused: bool,
    /// how many characters fit in the box: a longer value shows its end, after "…"
    pub fits: usize }

/// a bar's fill fraction (0..1); its child with [`BarFill`] follows smoothly
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Bar(pub f32);
#[derive(Component)]
pub struct BarFill;

/// a circle outline of a given diameter (gnaw rings, target markers); change `Ring.0` to resize it around its centre
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Ring(pub f32);

#[derive(Component)]
struct FieldText;

/// a horizontal slider between `min` and `max` (snapped to `step`); dragging it sends [`Slid`]
#[derive(Component, Clone, Debug)]
#[require(Node)]
pub struct Slider { pub id: String, pub value: f32, pub min: f32, pub max: f32, pub step: f32 }
impl Slider {
    fn frac(&self) -> f32 { ((self.value - self.min) / (self.max - self.min)).clamp(0.0, 1.0) }
    fn snap(&self, v: f32) -> f32 { let v = v.clamp(self.min, self.max); if self.step > 0.0 { self.min + ((v - self.min) / self.step).round() * self.step } else { v } }
}
/// a slider moved: (id, value)
#[derive(Message, Clone, Debug)]
pub struct Slid(pub String, pub f32);
#[derive(Component)]
struct SliderFill;
#[derive(Component)]
struct SliderKnob;

/// while a visible `Modal` is up (a menu over a title screen), only the widgets inside it react
#[derive(Component)]
pub struct Modal;

/// the visible modals right now
/// the modals on screen right now (a `Display::None` modal keeps its visibility, so its laid-out size is what counts)
fn modals(q: &Query<(Entity, &ComputedNode, &InheritedVisibility), With<Modal>>) -> Vec<Entity> { q.iter().filter(|(_, n, v)| v.get() && n.size().x > 0.0).map(|(e, ..)| e).collect() }
/// is `e` usable: no modal is up, or it sits inside one
fn usable(e: Entity, modals: &[Entity], up: &Query<&ChildOf>) -> bool {
    if modals.is_empty() { return true; }
    let mut cur = Some(e);
    while let Some(c) = cur { if modals.contains(&c) { return true; } cur = up.get(c).ok().map(|p| p.parent()); }
    false
}

/// a panel that scrolls with the mouse wheel when the cursor is over it (give it `Overflow::scroll_y()` and a height)
#[derive(Component)]
pub struct Scroll;

pub struct WidgetsPlugin;
impl Plugin for WidgetsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Clicked>().add_message::<Submitted>().add_message::<Slid>().add_message::<UiTest>()
            .add_systems(PreUpdate, (parse, (pointer, sliders, commands).after(bba_input::RebindSet)).chain().after(bba_web::BusSet))
            .add_systems(Last, dump)
            .add_systems(Update, (typing, looks, bars, rings, field_text, slider_look, scroll));
    }
}

impl Theme {
    /// a button with a label; `look`: solid wood, ghost (outlined) or link (text only)
    pub fn button(&self, id: &str, label: &str, look: BtnLook) -> impl Bundle {
        let (bg, fg, border) = match look {
            BtnLook::Solid => (self.c.wood, self.c.ink, Color::NONE),
            BtnLook::Ghost => (Color::NONE, self.c.sub, self.c.line),
            BtnLook::Link => (Color::srgba(0.0, 0.0, 0.0, 0.35), Color::srgb_u8(0xf4, 0xea, 0xd6), Color::NONE),
        };
        let pad = if look == BtnLook::Link { UiRect::axes(Val::Px(12.0), Val::Px(6.0)) } else { UiRect::axes(Val::Px(18.0), Val::Px(8.0)) };
        (Node { padding: pad, border: UiRect::all(Val::Px(1.0)), border_radius: BorderRadius::all(Val::Px(if look == BtnLook::Link { 99.0 } else { 10.0 })), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
         BackgroundColor(bg), BorderColor::all(border), Btn { id: id.into(), look },
         children![(Text::new(label), self.font(if look == BtnLook::Link { Face::Bold } else { Face::Display }, if look == BtnLook::Link { 13.0 } else { 16.0 }), TextColor(fg))])
    }
    /// a text field
    pub fn field(&self, id: &str, placeholder: &str, max: usize, upper: bool, width: f32, size: f32) -> impl Bundle {
        (Node { width: Val::Px(width), padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)), border: UiRect::all(Val::Px(1.0)), border_radius: BorderRadius::all(Val::Px(10.0)), justify_content: JustifyContent::Center, ..default() },
         BackgroundColor(Color::srgb_u8(0x1a, 0x11, 0x0a)), BorderColor::all(self.c.line),
         TextField { id: id.into(), value: String::new(), placeholder: placeholder.into(), max, upper, focused: false, fits: ((width - 24.0) / (size * 0.62)).max(4.0) as usize },
         children![(Text::new(""), self.font(if upper { Face::Display } else { Face::Bold }, size), TextColor(self.c.text), TextLayout::default().with_justify(Justify::Center), FieldText)])
    }
    /// a slider `width` px wide
    pub fn slider(&self, id: &str, value: f32, min: f32, max: f32, step: f32, width: f32) -> impl Bundle {
        let s = Slider { id: id.into(), value, min, max, step };
        let f = s.frac() * 100.0;
        (Node { width: Val::Px(width), height: Val::Px(24.0), justify_content: JustifyContent::Center, flex_direction: FlexDirection::Column, ..default() }, s,
         children![
            (Node { height: Val::Px(6.0), border_radius: BorderRadius::all(Val::Px(3.0)), overflow: Overflow::clip(), ..default() }, BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.14)),
             children![(Node { width: Val::Percent(f), height: Val::Percent(100.0), ..default() }, BackgroundColor(self.c.wood), SliderFill)]),
            (Node { position_type: PositionType::Absolute, left: Val::Percent(f), top: Val::Px(4.0), width: Val::Px(16.0), height: Val::Px(16.0), margin: UiRect::left(Val::Px(-8.0)),
                border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(self.c.text), SliderKnob),
         ])
    }
    /// a bar `w` x `h` px filled with `color`
    pub fn bar(&self, w: Val, h: f32, color: Color) -> impl Bundle {
        (Node { width: w, height: Val::Px(h), border_radius: BorderRadius::all(Val::Px(6.0)), overflow: Overflow::clip(), ..default() },
         BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.12)), Bar(0.0),
         children![(Node { width: Val::Percent(0.0), height: Val::Percent(100.0), border_radius: BorderRadius::all(Val::Px(6.0)), ..default() }, BackgroundColor(color), BarFill)])
    }
    /// a circle outline (diameter `d`, stroke `w`) centred on its absolute position
    pub fn ring(&self, d: f32, w: f32, color: Color) -> impl Bundle {
        (Node { position_type: PositionType::Absolute, width: Val::Px(d), height: Val::Px(d), border: UiRect::all(Val::Px(w)), border_radius: BorderRadius::MAX, ..default() },
         BorderColor::all(color), Ring(d))
    }
}

/// what decides whether a node can be hit: shown at all, and the part a scrolling (clipping) parent leaves visible
type Shown = (&'static InheritedVisibility, Option<&'static CalculatedClip>);
/// the node under a physical-pixel cursor position, if shown (and not scrolled out of its panel)
fn hit(node: &ComputedNode, tf: &UiGlobalTransform, (vis, clip): &(&InheritedVisibility, Option<&CalculatedClip>), p: Vec2) -> bool {
    vis.get() && node.size().x > 0.0 && node.contains_point(*tf, p) && clip.is_none_or(|c| c.contains_point(p))
}

#[derive(Default)]
struct Down(Option<Entity>);

fn pointer(mouse: Res<ButtonInput<MouseButton>>, win: Query<&Window, With<PrimaryWindow>>, shell: Res<Shell>,
    btns: Query<(Entity, &Btn, &ComputedNode, &UiGlobalTransform, Shown, Has<Disabled>)>,
    mut fields: Query<(Entity, &mut TextField, &ComputedNode, &UiGlobalTransform, Shown)>,
    modal: Query<(Entity, &ComputedNode, &InheritedVisibility), With<Modal>>, up: Query<&ChildOf>,
    mut down: Local<Down>, mut out: MessageWriter<Clicked>) {
    if shell.locked { return; }
    let Some(p) = win.single().ok().and_then(|w| w.physical_cursor_position()) else { return; };
    if mouse.just_pressed(MouseButton::Left) {
        let m = modals(&modal);
        down.0 = btns.iter().find(|(e, _, n, t, v, dis)| !dis && hit(n, t, v, p) && usable(*e, &m, &up)).map(|x| x.0);
        for (e, mut f, n, t, v) in &mut fields { let h = hit(n, t, &v, p) && usable(e, &m, &up); if f.focused != h { f.focused = h; } }
    }
    if mouse.just_released(MouseButton::Left) && let Some(e) = down.0.take()
        && let Ok((_, b, n, t, v, dis)) = btns.get(e) && !dis && hit(n, t, &v, p) {
        out.write(Clicked(b.id.clone()));
    }
}

/// drag a slider (a click on its track jumps there)
fn sliders(mouse: Res<ButtonInput<MouseButton>>, win: Query<&Window, With<PrimaryWindow>>, shell: Res<Shell>,
    mut q: Query<(Entity, &mut Slider, &ComputedNode, &UiGlobalTransform, Shown)>,
    modal: Query<(Entity, &ComputedNode, &InheritedVisibility), With<Modal>>, up: Query<&ChildOf>, mut drag: Local<Option<Entity>>, mut out: MessageWriter<Slid>) {
    if shell.locked || !mouse.pressed(MouseButton::Left) { *drag = None; return; }
    let Some(p) = win.single().ok().and_then(|w| w.physical_cursor_position()) else { return; };
    if mouse.just_pressed(MouseButton::Left) { let m = modals(&modal); *drag = q.iter().find(|(e, _, n, t, v)| hit(n, t, v, p) && usable(*e, &m, &up)).map(|x| x.0); }
    let Some((_, mut s, n, t, _)) = drag.and_then(|e| q.get_mut(e).ok()) else { return; };
    let w = n.size().x.max(1.0);
    let k = ((p.x - (t.translation.x - w / 2.0)) / w).clamp(0.0, 1.0);
    let v = s.snap(s.min + k * (s.max - s.min));
    if (v - s.value).abs() > f32::EPSILON { s.value = v; out.write(Slid(s.id.clone(), v)); }
}

fn slider_look(q: Query<(&Slider, &Children), Changed<Slider>>, kids: Query<&Children>, mut fills: Query<&mut Node, (With<SliderFill>, Without<SliderKnob>)>, mut knobs: Query<&mut Node, With<SliderKnob>>) {
    for (s, ch) in &q {
        let f = s.frac() * 100.0;
        for c in ch.iter() {
            if let Ok(mut k) = knobs.get_mut(c) { k.left = Val::Percent(f); }
            for g in kids.get(c).into_iter().flat_map(|g| g.iter()) { if let Ok(mut n) = fills.get_mut(g) { n.width = Val::Percent(f); } }
        }
    }
}

/// the mouse wheel scrolls the [`Scroll`] panel under the cursor
fn scroll(mut wheel: MessageReader<MouseWheel>, win: Query<&Window, With<PrimaryWindow>>, mut q: Query<(&mut ScrollPosition, &ComputedNode, &UiGlobalTransform, Shown), With<Scroll>>) {
    let dy: f32 = wheel.read().map(|w| if w.unit == MouseScrollUnit::Line { w.y * 40.0 } else { w.y }).sum();
    if dy == 0.0 { return; }
    let Some(p) = win.single().ok().and_then(|w| w.physical_cursor_position()) else { return; };
    for (mut sp, n, t, v) in &mut q {
        if !hit(n, t, &v, p) { continue; }
        let max = ((n.content_size().y - n.size().y) * n.inverse_scale_factor()).max(0.0);
        sp.0.y = (sp.0.y - dy).clamp(0.0, max);
    }
}

fn parse(mut ev: MessageReader<UiCmd>, mut out: MessageWriter<UiTest>) {
    for c in ev.read() {
        match UiTest::parse(&c.cmd, &c.arg) {
            Some(Ok(t)) => { out.write(t); }
            Some(Err(e)) => { warn!("{e}"); bba_web::event("cmd_error", &serde_json::json!(e).to_string()); }
            None => {}
        }
    }
}

fn commands(mut ev: MessageReader<UiTest>, btns: Query<(&Btn, Has<Disabled>)>, mut fields: Query<&mut TextField>, mut sliders: Query<&mut Slider>,
    mut out: MessageWriter<Clicked>, mut slid: MessageWriter<Slid>) {
    for c in ev.read() {
        match c {
            UiTest::Press(id) => if btns.iter().any(|(b, dis)| b.id == *id && !dis) { out.write(Clicked(id.clone())); },
            UiTest::Slide(id, v) => for mut s in &mut sliders { if s.id == *id { let v = s.snap(*v); s.value = v; slid.write(Slid(s.id.clone(), v)); } },
            UiTest::Type(id, text) => for mut f in &mut fields { if f.id == *id { f.value = clean(text, &f); } },
            UiTest::Paste(text) => for mut f in &mut fields { if f.focused { add(&mut f, text); } },
            UiTest::Dump | UiTest::Pause(_) | UiTest::PasteDenied => {}
        }
    }
}

fn clean(s: &str, f: &TextField) -> String {
    let s: String = s.chars().filter(|c| !c.is_control()).take(f.max).collect();
    if f.upper { s.to_uppercase() } else { s }
}

/// append to a field, up to its length
fn add(f: &mut TextField, text: &str) {
    let room = f.max.saturating_sub(f.value.chars().count());
    let add: String = clean(text, f).chars().take(room).collect();
    f.value.push_str(&add);
}

fn typing(mut keys: MessageReader<KeyboardInput>, held: Res<ButtonInput<KeyCode>>, mut fields: Query<&mut TextField>, mut shell: ResMut<Shell>, mut sub: MessageWriter<Submitted>) {
    let any = fields.iter().any(|f| f.focused);
    if shell.typing != any { shell.typing = any; }
    if !any { keys.clear(); return; }
    // Ctrl+V and friends are the page's business (pasting arrives as a `paste` command), not letters to type
    let chord = held.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight]);
    for k in keys.read() {
        if !k.state.is_pressed() { continue; }
        for mut f in &mut fields {
            if !f.focused { continue; }
            match &k.logical_key {
                Key::Backspace => { f.value.pop(); }
                Key::Enter => { sub.write(Submitted(f.id.clone())); }
                Key::Escape => { f.focused = false; }
                _ => if let Some(t) = &k.text && !chord { add(&mut f, t); },
            }
        }
    }
}

fn field_text(time: Res<Time>, theme: Res<Theme>, fields: Query<(&TextField, &Children)>, mut texts: Query<(&mut Text, &mut TextColor), With<FieldText>>) {
    let blink = (time.elapsed_secs() * 2.0) as i32 % 2 == 0;
    for (f, kids) in &fields {
        for k in kids.iter() {
            let Ok((mut t, mut c)) = texts.get_mut(k) else { continue; };
            let (s, col) = if f.value.is_empty() && !f.focused { (f.placeholder.clone(), theme.c.sub.with_alpha(0.5)) }
                else {
                    let n = f.value.chars().count();
                    let shown = if n > f.fits { format!("…{}", f.value.chars().skip(n + 1 - f.fits).collect::<String>()) } else { f.value.clone() };
                    (format!("{shown}{}", if f.focused && blink { "|" } else { "" }), theme.c.text)
                };
            if t.0 != s { t.0 = s; }
            if c.0 != col { c.0 = col; }
        }
    }
}

fn looks(theme: Res<Theme>, win: Query<&Window, With<PrimaryWindow>>,
    mut q: Query<(&Btn, &ComputedNode, &UiGlobalTransform, Shown, Has<Disabled>, &mut BackgroundColor, &mut BorderColor, &Children)>,
    mut txt: Query<&mut TextColor>, mut fields: Query<(&TextField, &mut BorderColor), (Changed<TextField>, Without<Btn>)>) {
    let p = win.single().ok().and_then(|w| w.physical_cursor_position());
    for (b, n, t, v, dis, mut bg, mut border, kids) in &mut q {
        let hover = !dis && p.is_some_and(|p| hit(n, t, &v, p));
        let base = match b.look { BtnLook::Solid => theme.c.wood, BtnLook::Ghost => Color::NONE, BtnLook::Link => Color::srgba(0.0, 0.0, 0.0, 0.35) };
        let c = match (b.look, hover) {
            (BtnLook::Solid, true) => base.lighter(0.06),
            (BtnLook::Ghost, true) => Color::srgba(1.0, 1.0, 1.0, 0.07),
            (BtnLook::Link, true) => Color::srgba(0.0, 0.0, 0.0, 0.6),
            _ => base,
        };
        let c = if dis { c.with_alpha(c.alpha() * 0.45) } else { c };
        if bg.0 != c { bg.0 = c; }
        let edge = BorderColor::all(if b.look == BtnLook::Ghost { theme.c.line } else { Color::NONE });
        if *border != edge { *border = edge; }
        // the label follows the look too, so a button can switch looks (tabs, on/off toggles)
        let fg = match b.look { BtnLook::Solid => theme.c.ink, BtnLook::Ghost => theme.c.sub, BtnLook::Link => Color::srgb_u8(0xf4, 0xea, 0xd6) };
        let fg = fg.with_alpha(if dis { 0.5 } else { 1.0 });
        for k in kids.iter() { if let Ok(mut tc) = txt.get_mut(k) && tc.0 != fg { tc.0 = fg; } }
    }
    for (f, mut bc) in &mut fields { *bc = BorderColor::all(if f.focused { theme.c.gold.with_alpha(0.7) } else { theme.c.line }); }
}

fn bars(time: Res<Time>, q: Query<(&Bar, &Children)>, mut fills: Query<&mut Node, With<BarFill>>) {
    let k = (time.delta_secs() * 12.0).min(1.0);
    for (b, kids) in &q {
        for c in kids.iter() {
            let Ok(mut n) = fills.get_mut(c) else { continue; };
            let cur = if let Val::Percent(x) = n.width { x } else { 0.0 };
            let tg = b.0.clamp(0.0, 1.0) * 100.0;
            let v = if (tg - cur).abs() < 0.2 { tg } else { cur + (tg - cur) * k };
            if (v - cur).abs() > 0.001 { n.width = Val::Percent(v); }
        }
    }
}

fn rings(mut q: Query<(&Ring, &mut Node), Changed<Ring>>) {
    for (r, mut n) in &mut q { n.width = Val::Px(r.0); n.height = Val::Px(r.0); n.margin = UiRect { left: Val::Px(-r.0 / 2.0), top: Val::Px(-r.0 / 2.0), ..default() }; }
}

/// the `ui` command: what's on screen, as text (for tests)
fn dump(mut ev: MessageReader<UiTest>, rich: Query<(&Children, &ComputedNode, &InheritedVisibility), With<crate::Rich>>, spans: Query<&TextSpan>,
    texts: Query<(&Text, &ComputedNode, &InheritedVisibility), Without<crate::Rich>>,
    btns: Query<(&Btn, &ComputedNode, &UiGlobalTransform, Shown, Has<Disabled>)>, fields: Query<(&TextField, &ComputedNode, &UiGlobalTransform)>,
    sliders: Query<(&Slider, &ComputedNode, &InheritedVisibility)>, win: Query<&Window, With<PrimaryWindow>>) {
    if !ev.read().any(|c| *c == UiTest::Dump) { return; }
    let shown = |n: &ComputedNode, v: &InheritedVisibility| v.get() && n.size().x > 0.0;
    // rich text as drawn (key hints resolved), not as written
    let mut out: Vec<String> = rich.iter().filter(|(_, n, v)| shown(n, v)).map(|(k, _, _)| k.iter().filter_map(|s| spans.get(s).ok()).map(|s| s.0.as_str()).collect::<String>()).collect();
    out.extend(texts.iter().filter(|(t, n, v)| shown(n, v) && !t.0.is_empty()).map(|(t, _, _)| t.0.clone()));
    // where to click, in page (CSS) pixels: tests use these to click with the real mouse
    let scale = win.single().map_or(1.0, Window::scale_factor);
    let at = |t: &UiGlobalTransform| { let c = t.translation / scale; [c.x.round(), c.y.round()] };
    let b: Vec<_> = btns.iter().filter(|(_, n, _, v, _)| shown(n, v.0)).map(|(b, _, t, _, d)| serde_json::json!({ "id": b.id, "on": !d, "at": at(t) })).collect();
    let f: Vec<_> = fields.iter().map(|(f, _, t)| serde_json::json!({ "id": f.id, "value": f.value, "at": at(t) })).collect();
    let s: Vec<_> = sliders.iter().filter(|(_, n, v)| shown(n, v)).map(|(s, _, _)| serde_json::json!({ "id": s.id, "value": s.value })).collect();
    bba_web::event("ui", &serde_json::json!({ "texts": out, "buttons": b, "fields": f, "sliders": s }).to_string());
}
