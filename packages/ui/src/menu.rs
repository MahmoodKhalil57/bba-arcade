//! The pause menu and the settings screens, the same in every arcade game.
//!
//! - **Esc** opens it during play. In the browser Esc first releases the mouse (pointer lock), so losing the mouse
//!   while playing opens it too (alt-tab, a click outside). Esc again resumes; inside the settings it goes back.
//! - **Resume**, **Settings**, and the game's own quit button if it sets one ([`PauseMenu::quit`]; pressing it sends
//!   [`Quit`]: the game saves and goes to its title).
//! - **Settings** edit [`bba_web::Settings`] and the bba-input [`Keymap`]:
//!   Display (fullscreen, field of view, shadows, bloom, FPS readout, camera motion), Audio (volume, sound on/off),
//!   Controls (mouse sensitivity, invert Y, and every control, two bindings each: click one, press the new key),
//!   Online (the player's own co-op relay, [`bba_net::turn`]: open Cloudflare, paste the codes, done).
//! - A button with id [`OPEN_SETTINGS`] anywhere opens the settings directly (put one on your title screen);
//!   [`OPEN_ONLINE`] opens them on the Online tab (for a "friends can't join?" link).
//! - Opening it over play moves [`Screen`] to `Paused`: a single-player world stops ([`Time<Virtual>`] pauses), and
//!   so it does while the game waits for the mouse; a co-op world ([`Shell::online`]) keeps running.
//! - Tests: `pause 1` / `pause 0`, then `press pm_…` / `slide pm_set_volume 0.5`.
use crate::widgets::{Btn, BtnLook, Clicked, Modal, Scroll, Slid, Slider, UiTest};
use crate::{Face, Rich, Theme};
use bba_net::rooms::Task;
use bba_net::turn::{self, TurnKey};
use bba_input::{Keymap, Rebinding, SLOTS, input_name};
use bba_web::{Level, Screen, Settings, Shell, Switch};
use bevy::prelude::*;

/// the game's part of the pause menu
#[derive(Resource, Default)]
pub struct PauseMenu {
    /// the label of a quit button ("Save & quit to title"); None = no such button
    pub quit: Option<String>,
}
/// the player pressed the game's quit button
#[derive(Message, Clone, Copy, Debug)]
pub struct Quit;

/// a button with this id opens the settings, wherever it is
pub const OPEN_SETTINGS: &str = "pm_settings";
/// a button with this id opens the settings on the Online tab (the co-op relay setup)
pub const OPEN_ONLINE: &str = "pm_online";
const RESUME: &str = "pm_resume";
const QUIT: &str = "pm_quit";
const BACK: &str = "pm_back";
const FULLSCREEN: &str = "pm_fullscreen";
const SOUND: &str = "pm_sound";
const RESET_KEYS: &str = "pm_reset_keys";
const RELAY_OPEN: &str = "pm_relay_open";
const RELAY_PASTE: &str = "pm_relay_paste";
const RELAY_NEXT: &str = "pm_relay_next";
const RELAY_BACK: &str = "pm_relay_back";
const RELAY_FORGET: &str = "pm_relay_forget";
fn switch_id(s: Switch) -> String { format!("pm_set_{}", s.name()) }
fn level_id(l: Level) -> String { format!("pm_set_{}", l.name()) }
fn key_id(control: &str, slot: usize) -> String { format!("pm_key_{control}_{slot}") }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Page { #[default] Closed, Pause, Settings { from_pause: bool } }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Tab { #[default] Display, Audio, Controls, Online }
const TABS: [(Tab, &str, &str); 4] = [(Tab::Display, "pm_tab_display", "Display"), (Tab::Audio, "pm_tab_audio", "Audio"), (Tab::Controls, "pm_tab_controls", "Controls"), (Tab::Online, "pm_tab_online", "Online")];

#[derive(Resource, Default)]
struct MenuSt { page: Page, tab: Tab, opened_at: f32, was_locked: bool }

/// the relay setup: the codes pasted so far, the check with Cloudflare, whether a key is saved
#[derive(Resource, Default)]
struct RelaySt { step: usize, codes: Vec<String>, checking: Option<Task<Result<TurnKey, String>>>, saved: bool }

#[derive(Component)]
struct Root;
#[derive(Component)]
struct PauseCard;
#[derive(Component)]
struct SettingsCard;
#[derive(Component)]
struct TabBody(Tab);
#[derive(Component)]
struct OnlineNote;
/// an on/off button
#[derive(Component, Clone, Copy)]
enum Toggle { Setting(Switch), Sound, Fullscreen }
/// the value shown next to a slider
#[derive(Component)]
struct SliderVal(Level);
/// a key binding button: (control, slot)
#[derive(Component)]
struct KeyBtn(&'static str, usize);
#[derive(Component)]
struct ControlsList;
/// "Relay: on / off"
#[derive(Component)]
struct RelayStatus;
/// the two setup steps (hidden while a relay is on)
#[derive(Component)]
struct RelaySetup;
/// one step of the setup walkthrough (an index into [`STEPS`])
#[derive(Component)]
struct RelayStep(usize);
/// "Step 2 of 4"
#[derive(Component)]
struct StepCount;
/// the walkthrough's Back / Next
#[derive(Component)]
struct StepNav(&'static str);
/// what the last check said
#[derive(Component)]
struct RelayMsg;
/// "Turn off", shown only while a relay is on
#[derive(Component)]
struct RelayForget;

pub struct MenuPlugin;
impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PauseMenu>().init_resource::<MenuSt>().init_resource::<RelaySt>().add_message::<Quit>()
            .add_systems(Startup, build_menu)
            .add_systems(Update, (open_close, clicks, relay_clicks, relay_check, slid, show, relay_show, sync).chain())
            .add_systems(PostUpdate, (freeze, key_rows, controls_list));
    }
}

fn row(p: &mut ChildSpawnerCommands, th: &Theme, label: &str, f: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn(Node { width: Val::Percent(100.0), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, column_gap: Val::Px(12.0), min_height: Val::Px(38.0), ..default() })
        .with_children(|p| { p.spawn(th.text(label, Face::Body, 15.0, th.c.text)); p.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(10.0), ..default() }).with_children(f); });
}
fn toggle(p: &mut ChildSpawnerCommands, th: &Theme, label: &str, id: &str, t: Toggle) {
    row(p, th, label, |p| { p.spawn((th.button(id, "On", BtnLook::Solid), t)).entry::<Node>().and_modify(|mut n| n.min_width = Val::Px(64.0)); });
}
fn slider(p: &mut ChildSpawnerCommands, th: &Theme, label: &str, l: Level, set: &Settings, shown: (f32, f32), step: f32) {
    row(p, th, label, |p| {
        p.spawn(th.slider(&level_id(l), set.level(l), shown.0, shown.1, step, 180.0));
        p.spawn((th.text("", Face::Bold, 14.0, th.c.sub), SliderVal(l), Node { min_width: Val::Px(48.0), ..default() }));
    });
}
fn card(th: &Theme) -> impl Bundle {
    (Node { width: Val::Percent(92.0), max_width: Val::Px(600.0), padding: UiRect::all(Val::Px(22.0)), border: UiRect::all(Val::Px(1.0)), border_radius: BorderRadius::all(Val::Px(18.0)),
        flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(10.0), ..default() },
     BackgroundColor(th.c.card.with_alpha(0.97)), BorderColor::all(th.c.line))
}

fn build_menu(mut cmd: Commands, th: Res<Theme>, cfg: Res<PauseMenu>, set: Res<Settings>) {
    let c = th.c;
    cmd.spawn((Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, display: Display::None, ..default() },
        BackgroundColor(Color::srgba(0.03, 0.02, 0.01, 0.62)), GlobalZIndex(90), Root, Modal, Name::new("pause menu")))
        .with_children(|p| {
            p.spawn((card(&th), PauseCard)).with_children(|p| {
                p.spawn((th.text("Paused", Face::Display, 54.0, c.gold), TextShadow { offset: Vec2::new(0.0, 4.0), color: c.wood_dark }));
                p.spawn((th.text("Co-op keeps running while you're in here.", Face::Body, 13.0, c.sub), OnlineNote));
                p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(10.0), margin: UiRect::top(Val::Px(6.0)), min_width: Val::Px(240.0), ..default() }).with_children(|p| {
                    p.spawn(th.button(RESUME, "Resume", BtnLook::Solid));
                    p.spawn(th.button(OPEN_SETTINGS, "Settings", BtnLook::Ghost));
                    if let Some(q) = &cfg.quit { p.spawn(th.button(QUIT, q, BtnLook::Ghost)); }
                });
                p.spawn((th.rich("<kbd>Esc</kbd>resume", Face::Body, 13.0, c.sub), Node { margin: UiRect::top(Val::Px(4.0)), ..default() }));
            });
            p.spawn((card(&th), SettingsCard)).with_children(|p| {
                p.spawn(th.text("Settings", Face::Display, 40.0, c.gold));
                p.spawn(Node { column_gap: Val::Px(8.0), ..default() }).with_children(|p| { for (_, id, label) in TABS { p.spawn(th.button(id, label, BtnLook::Ghost)); } });
                let body = |t: Tab| (Node { width: Val::Percent(100.0), max_height: Val::Vh(55.0), flex_direction: FlexDirection::Column, overflow: Overflow::scroll_y(),
                    padding: UiRect::axes(Val::Px(6.0), Val::Px(4.0)), ..default() }, ScrollPosition::default(), Scroll, TabBody(t));
                p.spawn(body(Tab::Display)).with_children(|p| {
                    toggle(p, &th, "Fullscreen", FULLSCREEN, Toggle::Fullscreen);
                    slider(p, &th, "Field of view", Level::Fov, &set, Level::Fov.range(), 1.0);
                    for (label, s) in [("Shadows", Switch::Shadows), ("Bloom (glow)", Switch::Bloom), ("Show FPS", Switch::ShowFps), ("Camera bob and shake", Switch::Motion)] {
                        toggle(p, &th, label, &switch_id(s), Toggle::Setting(s));
                    }
                });
                p.spawn(body(Tab::Audio)).with_children(|p| {
                    slider(p, &th, "Volume", Level::Volume, &set, Level::Volume.range(), 0.05);
                    toggle(p, &th, "Sound", SOUND, Toggle::Sound);
                });
                p.spawn(body(Tab::Controls)).with_children(|p| {
                    // the slider spans the useful part of the range
                    slider(p, &th, "Mouse sensitivity", Level::Sens, &set, (0.2, 3.0), 0.05);
                    toggle(p, &th, "Invert mouse Y", &switch_id(Switch::InvertY), Toggle::Setting(Switch::InvertY));
                    p.spawn((th.rich("Click a binding, then press the new key or mouse button. <kbd>Esc</kbd>cancels, <kbd>Backspace</kbd>clears. Esc always opens this menu.", Face::Body, 13.0, c.sub),
                        Node { margin: UiRect::vertical(Val::Px(8.0)), ..default() }));
                    // one row per control, filled in once every plugin has added its controls
                    p.spawn((Node { flex_direction: FlexDirection::Column, width: Val::Percent(100.0), ..default() }, ControlsList));
                    p.spawn((Node { justify_content: JustifyContent::Center, margin: UiRect::top(Val::Px(10.0)), ..default() }, children![th.button(RESET_KEYS, "Reset keys", BtnLook::Ghost)]));
                });
                p.spawn(body(Tab::Online)).with_children(|p| online(p, &th));
                p.spawn((Node { margin: UiRect::top(Val::Px(6.0)), ..default() }, children![th.button(BACK, "Back", BtnLook::Solid)]));
            });
        });
}

/// the relay walkthrough, one screen at a time, naming what Cloudflare shows: (title, what to do, its button)
const STEPS: [(&str, &str, &str, &str); 4] = [
    ("Sign in to Cloudflare", "This opens Cloudflare in a new tab. Sign in, or sign up for free.", RELAY_OPEN, "Open Cloudflare"),
    ("Turn on Realtime (first time only)",
     "If Cloudflare shows <b>Activate Cloudflare Realtime</b>, finish it: free up to 1,000 GB a month (it may ask for a card).<br>Then press the button to go to the relay page.",
     RELAY_OPEN, "Open the TURN page"),
    ("Create a key",
     "On the <b>TURN Server</b> page, click the blue <b>Create</b> button. Type any name (like <i>games</i>) and click <b>Create</b>.<br>\
      On a different page (like <b>Serverless SFU</b>)? Open Cloudflare's menu (top left) and pick <b>TURN Server</b>.",
     RELAY_NEXT, "Done, next"),
    ("Copy the two codes",
     "Cloudflare now shows <b>two long codes</b>. Copy the first one, come back here and press <b>Paste</b>. Then do the same with the second.",
     RELAY_PASTE, "Paste"),
];

/// the Online tab: friends join from any network through a relay on the player's own free Cloudflare account
fn online(p: &mut ChildSpawnerCommands, th: &Theme) {
    let c = th.c;
    p.spawn(th.text("Play with friends on any network", Face::Bold, 17.0, c.gold));
    p.spawn(th.rich("If a friend can't join your room, turn on a free relay. It takes about 2 minutes, once.", Face::Body, 13.0, c.sub));
    p.spawn(Node { width: Val::Percent(100.0), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, min_height: Val::Px(38.0), margin: UiRect::top(Val::Px(6.0)), ..default() }).with_children(|p| {
        p.spawn((th.rich("", Face::Body, 15.0, c.text), RelayStatus));
        p.spawn((th.button(RELAY_FORGET, "Turn off", BtnLook::Ghost), RelayForget));
    });
    p.spawn((Node { width: Val::Percent(100.0), flex_direction: FlexDirection::Column, row_gap: Val::Px(10.0), padding: UiRect::all(Val::Px(14.0)), border: UiRect::all(Val::Px(1.0)),
        border_radius: BorderRadius::all(Val::Px(12.0)), ..default() }, BorderColor::all(c.line), BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.18)), RelaySetup))
        .with_children(|p| {
            p.spawn((th.text("", Face::Bold, 12.0, c.sub), StepCount));
            for (i, (title, how, id, label)) in STEPS.into_iter().enumerate() {
                p.spawn((Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(10.0), align_items: AlignItems::FlexStart, display: Display::None, ..default() }, RelayStep(i)))
                    .with_children(|p| {
                        p.spawn(th.text(title, Face::Bold, 18.0, c.text));
                        p.spawn(th.rich(how, Face::Body, 14.0, c.sub));
                        p.spawn(th.button(id, label, BtnLook::Solid)).entry::<Node>().and_modify(|mut n| n.min_width = Val::Px(220.0));
                    });
            }
            p.spawn((th.rich("", Face::Body, 13.0, c.text), RelayMsg));
            p.spawn(Node { width: Val::Percent(100.0), justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|p| {
                p.spawn((th.button(RELAY_BACK, "‹ Previous step", BtnLook::Ghost), StepNav(RELAY_BACK)));
                p.spawn((th.button(RELAY_NEXT, "Skip ›", BtnLook::Ghost), StepNav(RELAY_NEXT)));
            });
        });
}

fn controls_list(mut cmd: Commands, th: Res<Theme>, keys: Option<Res<Keymap>>, list: Query<Entity, (With<ControlsList>, Without<Children>)>) {
    let (Some(keys), Ok(e)) = (keys, list.single()) else { return; };
    cmd.entity(e).with_children(|p| {
        for (c, _) in keys.controls() {
            row(p, &th, c.label, |p| {
                for s in 0..SLOTS {
                    p.spawn((th.button(&key_id(c.id, s), "", BtnLook::Ghost), KeyBtn(c.id, s))).entry::<Node>().and_modify(|mut n| n.min_width = Val::Px(92.0));
                }
            });
        }
    });
}

/// moving between pages; Closed <-> Pause also moves the game between Play and Paused
fn go(st: &mut MenuSt, page: Page, now: f32, next: &mut NextState<Screen>) {
    match (st.page, page) {
        (Page::Closed, Page::Pause) => { bba_web::capture(false); next.set(Screen::Paused); }
        (Page::Pause | Page::Settings { from_pause: true }, Page::Closed) => { bba_web::capture(true); next.set(Screen::Play); }
        _ => {}
    }
    st.page = page; st.opened_at = now;
}
fn back(st: &mut MenuSt, now: f32, next: &mut NextState<Screen>) {
    let to = match st.page { Page::Settings { from_pause: true } => Page::Pause, _ => Page::Closed };
    go(st, to, now, next);
}

fn open_close(keys: Res<ButtonInput<KeyCode>>, time: Res<Time<Real>>, shell: Res<Shell>, screen: Res<State<Screen>>, mut next: ResMut<NextState<Screen>>,
    mut st: ResMut<MenuSt>, mut cmds: MessageReader<UiTest>, rb: Option<Res<Rebinding>>) {
    let now = time.elapsed_secs();
    let lost = st.was_locked && !shell.locked;
    st.was_locked = shell.locked;
    let playing = *screen.get() == Screen::Play;
    if lost && playing && shell.want_capture && st.page == Page::Closed { go(&mut st, Page::Pause, now, &mut next); }
    let rebinding = rb.is_some_and(|r| r.0.is_some());
    // the Esc that released the mouse can arrive a frame later in some browsers: don't let it close the menu again
    if keys.just_pressed(KeyCode::Escape) && !shell.typing && !shell.locked && !rebinding && now - st.opened_at > 0.3 {
        if st.page == Page::Closed { if playing { go(&mut st, Page::Pause, now, &mut next); } } else { back(&mut st, now, &mut next); }
    }
    for c in cmds.read() {
        match *c {
            UiTest::Pause(true) if playing && st.page == Page::Closed => go(&mut st, Page::Pause, now, &mut next),
            UiTest::Pause(false) if st.page != Page::Closed => go(&mut st, Page::Closed, now, &mut next),
            _ => {}
        }
    }
}

fn clicks(mut ev: MessageReader<Clicked>, time: Res<Time<Real>>, mut st: ResMut<MenuSt>, mut next: ResMut<NextState<Screen>>, mut set: ResMut<Settings>,
    keys: Option<ResMut<Keymap>>, rb: Option<ResMut<Rebinding>>, btns: Query<&KeyBtn>, mut quit: MessageWriter<Quit>) {
    let (mut keys, mut rb, now) = (keys, rb, time.elapsed_secs());
    for c in ev.read() {
        let id = c.0.as_str();
        match id {
            RESUME => go(&mut st, Page::Closed, now, &mut next),
            OPEN_SETTINGS => { let from_pause = st.page == Page::Pause; go(&mut st, Page::Settings { from_pause }, now, &mut next); }
            QUIT => { quit.write(Quit); }
            BACK => back(&mut st, now, &mut next),
            FULLSCREEN => bba_web::fullscreen(!bba_web::is_fullscreen()),
            RESET_KEYS => if let Some(k) = keys.as_mut() { k.reset(); },
            SOUND => set.muted = !set.muted,
            OPEN_ONLINE => { let from_pause = st.page == Page::Pause; st.tab = Tab::Online; go(&mut st, Page::Settings { from_pause }, now, &mut next); }
            _ => {
                if let Some(t) = TABS.iter().find(|t| t.1 == id) { st.tab = t.0; }
                else if let Some(s) = Switch::ALL.into_iter().find(|s| switch_id(*s) == id) { let on = set.switch(s); set.set_switch(s, !on); }
                else if let Some(k) = btns.iter().find(|k| key_id(k.0, k.1) == id) && let Some(r) = rb.as_mut() { r.0 = Some((k.0, k.1)); }
            }
        }
    }
}

fn slid(mut ev: MessageReader<Slid>, mut set: ResMut<Settings>) {
    for s in ev.read() { if let Some(l) = Level::ALL.into_iter().find(|l| level_id(*l) == s.0) { set.set_level(l, s.1); } }
}

fn show(st: Res<MenuSt>, shell: Res<Shell>, mut root: Query<&mut Node, With<Root>>, mut pause: Query<&mut Node, (With<PauseCard>, Without<Root>)>,
    mut sets: Query<&mut Node, (With<SettingsCard>, Without<Root>, Without<PauseCard>)>,
    mut bodies: Query<(&TabBody, &mut Node), (Without<Root>, Without<PauseCard>, Without<SettingsCard>)>,
    mut note: Query<&mut Node, (With<OnlineNote>, Without<Root>, Without<PauseCard>, Without<SettingsCard>, Without<TabBody>)>, mut tabs: Query<&mut Btn>) {
    if !st.is_changed() && !shell.is_changed() { return; }
    let d = |on: bool| if on { Display::Flex } else { Display::None };
    let set_d = |n: &mut Node, on: bool| { if n.display != d(on) { n.display = d(on); } };
    if let Ok(mut n) = root.single_mut() { set_d(&mut n, st.page != Page::Closed); }
    if let Ok(mut n) = pause.single_mut() { set_d(&mut n, st.page == Page::Pause); }
    if let Ok(mut n) = sets.single_mut() { set_d(&mut n, matches!(st.page, Page::Settings { .. })); }
    if let Ok(mut n) = note.single_mut() { set_d(&mut n, shell.online); }
    for (b, mut n) in &mut bodies { set_d(&mut n, b.0 == st.tab); }
    for mut b in &mut tabs {
        if let Some(t) = TABS.iter().find(|t| t.1 == b.id) { let look = if t.0 == st.tab { BtnLook::Solid } else { BtnLook::Ghost }; if b.look != look { b.look = look; } }
    }
}

/// toggles, slider values and labels follow the settings (whoever changed them)
fn sync(set: Res<Settings>, st: Res<MenuSt>, mut toggles: Query<(&Toggle, &mut Btn, &Children)>, mut sliders: Query<&mut Slider>,
    mut vals: Query<(&SliderVal, &mut Text)>, mut texts: Query<&mut Text, Without<SliderVal>>, mut fs_t: Local<f32>, time: Res<Time<Real>>) {
    // the browser can leave fullscreen by itself: look again now and then while the menu is open
    let fs_check = st.page != Page::Closed && time.elapsed_secs() - *fs_t > 0.5;
    if fs_check { *fs_t = time.elapsed_secs(); }
    if !set.is_changed() && !fs_check { return; }
    for (t, mut b, kids) in &mut toggles {
        let on = match *t { Toggle::Setting(s) => set.switch(s), Toggle::Sound => !set.muted, Toggle::Fullscreen => bba_web::is_fullscreen() };
        let look = if on { BtnLook::Solid } else { BtnLook::Ghost };
        if b.look != look { b.look = look; }
        for k in kids.iter() { if let Ok(mut tx) = texts.get_mut(k) { let s = if on { "On" } else { "Off" }; if tx.0 != s { tx.0 = s.into(); } } }
    }
    if !set.is_changed() { return; }
    for mut s in &mut sliders {
        let Some(l) = Level::ALL.into_iter().find(|l| level_id(*l) == s.id) else { continue; };
        let v = set.level(l);
        if (s.value - v).abs() > 1e-4 { s.value = v; }
    }
    for (v, mut t) in &mut vals {
        let s = match v.0 { Level::Fov => format!("{:.0}°", set.fov), Level::Volume => format!("{:.0}%", set.volume * 100.0), Level::Sens => format!("{:.2}x", set.sens) };
        if t.0 != s { t.0 = s; }
    }
}

fn say(q: &mut Query<&mut Rich, With<RelayMsg>>, s: &str) { if let Ok(mut r) = q.single_mut() { r.set_if_neq(Rich(s.into())); } }

/// the Online tab's buttons, and pastes (the Paste button or Ctrl+V anywhere on the tab) while it's open
fn relay_clicks(mut ev: MessageReader<Clicked>, mut cmds: MessageReader<UiTest>, menu: Res<MenuSt>, mut st: ResMut<RelaySt>, mut msg: Query<&mut Rich, With<RelayMsg>>) {
    for c in ev.read() {
        match c.0.as_str() {
            // the walkthrough moves on as the player does each step
            RELAY_OPEN => { bba_web::open_tab(turn::DASHBOARD); st.step = (st.step + 1).min(STEPS.len() - 1); say(&mut msg, ""); }
            RELAY_NEXT => { st.step = (st.step + 1).min(STEPS.len() - 1); say(&mut msg, ""); }
            RELAY_BACK => { st.step = st.step.saturating_sub(1); say(&mut msg, ""); }
            RELAY_PASTE => bba_web::paste(),
            RELAY_FORGET => { turn::forget(); st.saved = false; st.codes.clear(); st.step = 0; say(&mut msg, ""); }
            _ => {}
        }
    }
    let open = matches!(menu.page, Page::Settings { .. }) && menu.tab == Tab::Online;
    for c in cmds.read() {
        match c {
            UiTest::PasteDenied if open => say(&mut msg, "Press <kbd>Ctrl</kbd>+<kbd>V</kbd> instead."),
            UiTest::Paste(text) if open && !st.saved && st.checking.is_none() => {
                let found = turn::codes(text);
                // a paste on any step: the player is at the codes
                st.step = STEPS.len() - 1;
                if found.is_empty() { say(&mut msg, "That isn't one of the codes. Copy a code from Cloudflare's page."); continue; }
                for f in found { st.codes.retain(|x| *x != f); st.codes.push(f); }
                // two codes in one paste come first-to-last; pasted one at a time, the last two count
                let extra = st.codes.len().saturating_sub(2); st.codes.drain(..extra);
                if let [a, b] = st.codes.as_slice() { let t = turn::check(a.clone(), b.clone()); st.checking = Some(t); say(&mut msg, "Checking..."); }
                else { say(&mut msg, "<b>Got the first code.</b> Now copy the second one and press <b>Paste</b> again."); }
            }
            _ => {}
        }
    }
}

/// Cloudflare answered: the relay is on, or say what to do
fn relay_check(mut st: ResMut<RelaySt>, mut msg: Query<&mut Rich, With<RelayMsg>>) {
    let Some(r) = st.checking.as_ref().and_then(Task::take) else { return; };
    st.checking = None;
    match r {
        Ok(k) => { turn::save(&k); st.saved = true; st.codes.clear(); say(&mut msg, ""); }
        Err(e) => { if e.starts_with(turn::REJECTED) { st.codes.clear(); } say(&mut msg, &e); }
    }
}

fn relay_show(mut st: ResMut<RelaySt>, mut started: Local<bool>, mut status: Query<&mut Rich, (With<RelayStatus>, Without<RelayMsg>)>,
    mut forget: Query<&mut Node, (With<RelayForget>, Without<RelaySetup>)>, mut setup: Query<&mut Node, (With<RelaySetup>, Without<RelayForget>)>,
    mut steps: Query<(&RelayStep, &mut Node), (Without<RelaySetup>, Without<RelayForget>)>,
    mut nav: Query<(&StepNav, &mut Node), (Without<RelayStep>, Without<RelaySetup>, Without<RelayForget>)>, mut count: Query<&mut Text, With<StepCount>>) {
    if !*started { *started = true; st.saved = turn::saved().is_some(); }
    if !st.is_changed() { return; }
    let s = if st.saved { "Relay <b>on</b>: friends can join you from any network." } else { "Relay <b>off</b>" };
    if let Ok(mut r) = status.single_mut() { r.set_if_neq(Rich(s.into())); }
    let d = |on: bool| if on { Display::Flex } else { Display::None };
    if let Ok(mut n) = forget.single_mut() { n.display = d(st.saved); }
    if let Ok(mut n) = setup.single_mut() { n.display = d(!st.saved); }
    for (s, mut n) in &mut steps { n.display = d(s.0 == st.step); }
    // Back from step 2 on; Skip (for someone who already did a step) until the last
    for (b, mut n) in &mut nav { n.display = d(if b.0 == RELAY_BACK { st.step > 0 } else { st.step + 1 < STEPS.len() && STEPS[st.step].2 != RELAY_NEXT }); }
    if let Ok(mut t) = count.single_mut() { t.0 = format!("STEP {} OF {}", st.step + 1, STEPS.len()); }
}

/// each binding button shows its key, or "press a key..." while it waits
fn key_rows(keys: Option<Res<Keymap>>, rb: Option<Res<Rebinding>>, mut q: Query<(&KeyBtn, &mut Btn, &Children)>, mut texts: Query<&mut Text>) {
    let (Some(keys), Some(rb)) = (keys, rb) else { return; };
    let fresh = q.iter().any(|(_, _, k)| k.iter().any(|c| texts.get(c).is_ok_and(|t| t.0.is_empty())));
    if !keys.is_changed() && !rb.is_changed() && !fresh { return; }
    for (k, mut b, kids) in &mut q {
        let waiting = rb.0 == Some((k.0, k.1));
        let s = if waiting { "press a key...".to_string() } else { keys.bound(k.0)[k.1].map(input_name).unwrap_or_else(|| "-".into()) };
        let look = if waiting { BtnLook::Solid } else { BtnLook::Ghost };
        if b.look != look { b.look = look; }
        for c in kids.iter() { if let Ok(mut t) = texts.get_mut(c) && t.0 != s { t.0 = s.clone(); } }
    }
}

/// a single-player world stops while paused or while the game waits for the mouse
fn freeze(shell: Res<Shell>, screen: Res<State<Screen>>, mut time: ResMut<Time<Virtual>>) {
    let stop = !shell.online && match screen.get() { Screen::Title => false, Screen::Paused => true, Screen::Play => shell.want_capture && !shell.locked };
    if time.is_paused() != stop { if stop { time.pause(); } else { time.unpause(); } }
}
