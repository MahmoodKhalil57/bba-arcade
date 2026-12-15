//! The pause menu and the settings screens, the same in every arcade game.
//!
//! - **Esc** opens it during play. In the browser Esc first releases the mouse (pointer lock), so losing the mouse
//!   while playing opens it too (alt-tab, a click outside). Esc again resumes; inside the settings it goes back.
//! - **Resume**, **Settings**, and the game's own quit button if it sets one ([`PauseMenu::quit`]; pressing it sends
//!   [`Quit`]: the game saves and goes to its title).
//! - **Settings** edit [`bba_web::Settings`] and the bba-input [`Keymap`]:
//!   Display (fullscreen, field of view, shadows, bloom, FPS readout, camera motion), Audio (volume, sound on/off),
//!   Controls (mouse sensitivity, invert Y, and every control, two bindings each: click one, press the new key),
//!   Online (the local Host Helper, [`bba_net::helper`]: tiny no-account helper for strict networks).
//! - A button with id [`OPEN_SETTINGS`] anywhere opens the settings directly (put one on your title screen);
//!   [`OPEN_ONLINE`] opens them on the Online tab (for a "friends can't join?" link).
//! - Opening it over play moves [`Screen`] to `Paused`: a single-player world stops ([`Time<Virtual>`] pauses), and
//!   so it does while the game waits for the mouse; a co-op world ([`Shell::online`]) keeps running.
//! - Tests: `pause 1` / `pause 0`, then `press pm_…` / `slide pm_set_volume 0.5`.
use crate::widgets::{Btn, BtnLook, Clicked, Modal, Scroll, Slid, Slider, UiTest};
use crate::{Face, Rich, Theme};
use bba_net::helper::{self, HelperConfig};
use bba_net::rooms::Task;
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
/// a button with this id opens the settings on the Online tab (Host Helper setup)
pub const OPEN_ONLINE: &str = "pm_online";
const RESUME: &str = "pm_resume";
const QUIT: &str = "pm_quit";
const BACK: &str = "pm_back";
const FULLSCREEN: &str = "pm_fullscreen";
const SOUND: &str = "pm_sound";
const RESET_KEYS: &str = "pm_reset_keys";
const HELPER_DOWNLOAD: &str = "pm_helper_download";
const HELPER_CHECK: &str = "pm_helper_check";
const HELPER_PASTE: &str = "pm_helper_paste";
const HELPER_FORGET: &str = "pm_helper_forget";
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

/// Host Helper status in the Online tab: whether it's connected right now, any pending check
#[derive(Resource, Default)]
struct HelperSt {
    connected: bool,
    checking_link: Option<Task<Result<HelperConfig, String>>>,
    checking_saved: Option<Task<Result<Option<HelperConfig>, String>>>,
}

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
/// "Host Helper on / off"
#[derive(Component)]
struct HelperStatus;
/// download / paste instructions (hidden while connected)
#[derive(Component)]
struct HelperSetup;
/// what the last check said
#[derive(Component)]
struct HelperMsg;
/// "Turn off", shown while connected
#[derive(Component)]
struct HelperForget;

pub struct MenuPlugin;
impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PauseMenu>().init_resource::<MenuSt>().init_resource::<HelperSt>().add_message::<Quit>()
            .add_systems(Startup, build_menu)
            .add_systems(Update, (open_close, clicks, helper_clicks, helper_check, slid, show, helper_show, sync).chain())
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

/// the Online tab: download and run the tiny Host Helper (no account) so friends join from any network
fn online(p: &mut ChildSpawnerCommands, th: &Theme) {
    let c = th.c;
    p.spawn(th.text("Play with friends on any network", Face::Bold, 17.0, c.gold));
    p.spawn(th.rich("Direct co-op works on most home Wi-Fi. If a friend can't join (hotspot, mobile data, strict router), run the tiny Host Helper once - no account needed, works for every game.", Face::Body, 13.0, c.sub));
    p.spawn(Node { width: Val::Percent(100.0), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, min_height: Val::Px(38.0), margin: UiRect::top(Val::Px(6.0)), ..default() }).with_children(|p| {
        p.spawn((th.rich("", Face::Body, 15.0, c.text), HelperStatus));
        p.spawn((th.button(HELPER_FORGET, "Turn off", BtnLook::Ghost), HelperForget));
    });
    p.spawn((Node { width: Val::Percent(100.0), flex_direction: FlexDirection::Column, row_gap: Val::Px(10.0), padding: UiRect::all(Val::Px(14.0)), border: UiRect::all(Val::Px(1.0)),
        border_radius: BorderRadius::all(Val::Px(12.0)), ..default() }, BorderColor::all(c.line), BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.18)), HelperSetup))
        .with_children(|p| {
            p.spawn(th.rich("<b>1.</b> Download the Host Helper from the BBA Arcade homepage.", Face::Body, 14.0, c.text));
            p.spawn(th.rich("<b>2.</b> Double-click <b>bba-host</b> - it opens the arcade in your browser and turns hosting on automatically. Friends still just type your 5-letter room code.", Face::Body, 14.0, c.sub));
            p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(8.0), row_gap: Val::Px(8.0), margin: UiRect::top(Val::Px(4.0)), ..default() }).with_children(|p| {
                p.spawn(th.button(HELPER_DOWNLOAD, "Download Host Helper", BtnLook::Solid));
                p.spawn(th.button(HELPER_CHECK, "Check again", BtnLook::Ghost));
                p.spawn(th.button(HELPER_PASTE, "Paste link", BtnLook::Ghost));
            });
            p.spawn((th.rich("", Face::Body, 13.0, c.text), HelperMsg));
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

fn say(q: &mut Query<&mut Rich, With<HelperMsg>>, s: &str) { if let Ok(mut r) = q.single_mut() { r.set_if_neq(Rich(s.into())); } }

/// the Online tab's buttons, automatic re-check on opening the tab, and Ctrl+V paste for a Host Helper link
fn helper_clicks(mut ev: MessageReader<Clicked>, mut cmds: MessageReader<UiTest>, menu: Res<MenuSt>, mut st: ResMut<HelperSt>,
    mut msg: Query<&mut Rich, With<HelperMsg>>, mut was_open: Local<bool>) {
    let open = matches!(menu.page, Page::Settings { .. }) && menu.tab == Tab::Online;
    if open && !*was_open && st.checking_saved.is_none() && st.checking_link.is_none() {
        if helper::saved().is_some() {
            st.checking_saved = Some(helper::check_saved());
            say(&mut msg, "Checking Host Helper...");
        } else {
            st.connected = false;
        }
    }
    *was_open = open;

    for c in ev.read() {
        match c.0.as_str() {
            HELPER_DOWNLOAD => { bba_web::open_tab(&helper::download_url()); say(&mut msg, ""); }
            HELPER_CHECK if st.checking_saved.is_none() && st.checking_link.is_none() => {
                if helper::saved().is_some() {
                    st.checking_saved = Some(helper::check_saved());
                    say(&mut msg, "Checking Host Helper...");
                } else {
                    st.connected = false;
                    say(&mut msg, "No Host Helper connected yet. Double-click bba-host or paste its link.");
                }
            }
            HELPER_PASTE => bba_web::paste(),
            HELPER_FORGET => {
                helper::forget();
                st.connected = false;
                st.checking_link = None;
                st.checking_saved = None;
                say(&mut msg, "");
            }
            _ => {}
        }
    }

    for c in cmds.read() {
        match c {
            UiTest::PasteDenied if open => say(&mut msg, "Press <kbd>Ctrl</kbd>+<kbd>V</kbd> instead."),
            UiTest::Paste(text) if open && st.checking_link.is_none() => {
                let Some(cfg) = helper::parse_link(text) else {
                    say(&mut msg, "That isn't a Host Helper link. Copy the link from bba-host's window.");
                    continue;
                };
                st.checking_link = Some(helper::check(cfg));
                st.checking_saved = None;
                say(&mut msg, "Checking Host Helper...");
            }
            _ => {}
        }
    }
}

/// Host Helper status check finished
fn helper_check(mut st: ResMut<HelperSt>, mut msg: Query<&mut Rich, With<HelperMsg>>) {
    if let Some(r) = st.checking_link.as_ref().and_then(Task::take) {
        st.checking_link = None;
        match r {
            Ok(cfg) => { helper::save(&cfg); st.connected = true; say(&mut msg, ""); }
            Err(e) => { st.connected = false; say(&mut msg, &e); }
        }
    }
    if let Some(r) = st.checking_saved.as_ref().and_then(Task::take) {
        st.checking_saved = None;
        match r {
            Ok(Some(_)) => { st.connected = true; say(&mut msg, ""); }
            Ok(None) => { st.connected = false; say(&mut msg, ""); }
            Err(e) => { st.connected = false; say(&mut msg, &e); }
        }
    }
}

fn helper_show(st: Res<HelperSt>, mut started: Local<bool>, mut status: Query<&mut Rich, (With<HelperStatus>, Without<HelperMsg>)>,
    mut forget: Query<&mut Node, (With<HelperForget>, Without<HelperSetup>)>, mut setup: Query<&mut Node, (With<HelperSetup>, Without<HelperForget>)>) {
    let first = !*started;
    if first { *started = true; }
    if !first && !st.is_changed() { return; }
    let checking = st.checking_link.is_some() || st.checking_saved.is_some();
    let s = if st.connected {
        "Host Helper <b>on</b>: friends can join you from any network."
    } else if checking {
        "Checking Host Helper..."
    } else {
        "Host Helper <b>off</b>"
    };
    if let Ok(mut r) = status.single_mut() { r.set_if_neq(Rich(s.into())); }
    let d = |on: bool| if on { Display::Flex } else { Display::None };
    if let Ok(mut n) = forget.single_mut() { n.display = d(st.connected); }
    if let Ok(mut n) = setup.single_mut() { n.display = d(!st.connected); }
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
