//! DAM's title screen and co-op menu (bba-ui): Play / Continue, your beaver's name, host a room or join one by
//! code. The world runs behind it; when the player goes in, the HUD takes over and the mouse is captured.
//!
//! Tests and the desktop build can skip it: `?play=1` / `--play` (continues a save if there is one).
use bba_net::rooms::{self, Room, Task};
use bba_ui::widgets::{BtnLook, Clicked, Disabled, Submitted, TextField};
use bba_ui::{Face, FrameStats, Rich, Theme};
use crate::cmd::GameCmd;
use bba_web::{Hud, Screen, persist, toast_me};
use bevy::prelude::*;
use bevy::ui::{ColorStop, RadialGradient, RadialGradientShape, UiPosition};

const NAME_KEY: &str = "dam_name";
// widget ids: the spawns and the click handlers share these, so they can't drift apart
const BACK: &str = "back";
const PLAY: &str = "play";
const CONTINUE: &str = "continue";
const HOST: &str = "host";
const JOIN: &str = "join";
const NAME: &str = "name";
const CODE: &str = "code";

/// the co-op room we're in (title or play is [`Screen`])
#[derive(Resource, Default)]
pub struct Mode { pub room: Option<RoomInfo> }
#[derive(Default, Clone, Debug)]
pub struct RoomInfo { pub code: String, pub host: bool, pub peers: Vec<String>, pub ok: bool, pub connect_t: Option<f32> }

#[derive(Component)]
struct TitleRoot;
#[derive(Component)]
struct CoopMsg;
#[derive(Component)]
struct GpuNote;

#[derive(Resource, Default)]
struct TitleSt { ready: bool, saved: Option<String>, pending: Option<(bool, Task<Result<Room, String>>)>, loaded_at: Option<f32> }

pub struct TitlePlugin;
impl Plugin for TitlePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Mode>().init_resource::<TitleSt>()
            .add_systems(Startup, setup)
            .add_systems(Update, (ready, buttons, pending, connect_watch))
            .add_systems(OnEnter(Screen::Play), hide_title);
    }
}

fn saved() -> Option<String> { persist::read(crate::save::SLOT) }

fn setup(mut cmd: Commands, th: Res<Theme>, mut st: ResMut<TitleSt>) {
    let c = th.c;
    st.saved = saved();
    let room = bba_web::url_param("room").map(|r| r.to_uppercase()).unwrap_or_default();
    let name = persist::read(NAME_KEY).unwrap_or_default();
    let shade = BackgroundGradient(vec![RadialGradient::new(UiPosition::CENTER, RadialGradientShape::FarthestCorner,
        vec![ColorStop::percent(Color::srgba(0.04, 0.03, 0.016, 0.1), 0.0), ColorStop::percent(Color::srgba(0.04, 0.03, 0.016, 0.7), 100.0)]).into()]);
    let controls = [
        "<kbd>@forward@left@back@right</kbd>Move · <kbd>@sprint</kbd>sprint · <kbd>@jump</kbd>jump. You swim fast; hold <kbd>@dive</kbd>to dive.",
        "<kbd>@grab</kbd>Grab what you look at (again to drop)",
        "<kbd>@throw</kbd>Hold to wind up a throw, release to throw (tap to drop)",
        "<kbd>@act</kbd>Tail slap · gnaw a tree (on the beat) · hold to eat what you hold",
        "<kbd>@mute</kbd>Sound on / off · <kbd>Esc</kbd>pause and settings",
    ];
    cmd.spawn((Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, padding: UiRect::all(Val::Px(16.0)), ..default() },
        shade, GlobalZIndex(20), TitleRoot, Name::new("title")))
        .with_children(|p| {
            p.spawn((Node { position_type: PositionType::Absolute, left: Val::Px(16.0), top: Val::Px(14.0), ..default() }, children![th.button(BACK, "« BBA Arcade", BtnLook::Link)]));
                    // bba-ui's pause menu opens its settings for any button with this id
                    p.spawn((Node { position_type: PositionType::Absolute, right: Val::Px(16.0), top: Val::Px(14.0), ..default() }, children![th.button(bba_ui::menu::OPEN_SETTINGS, "Settings", BtnLook::Link)]));
            p.spawn((Node { width: Val::Percent(100.0), max_width: Val::Px(580.0), padding: UiRect::all(Val::Px(22.0)), border: UiRect::all(Val::Px(1.0)), border_radius: BorderRadius::all(Val::Px(18.0)),
                    flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(8.0), ..default() },
                BackgroundColor(Color::srgba(0.118, 0.078, 0.043, 0.86)), BorderColor::all(c.line)))
                .with_children(|p| {
                    p.spawn((th.text("DAM", Face::Display, 130.0, c.gold), TextShadow { offset: Vec2::new(0.0, 6.0), color: c.wood_dark }));
                    p.spawn((th.text("Build the dam absurdly high. Hold it against everything it attracts.", Face::Body, 17.0, c.sub), TextLayout::default().with_justify(Justify::Center)));
                    p.spawn((th.rich("", Face::Body, 12.0, c.sub), GpuNote));
                    p.spawn(Node { column_gap: Val::Px(10.0), margin: UiRect::vertical(Val::Px(8.0)), ..default() }).with_children(|p| {
                        p.spawn((th.button(CONTINUE, "Continue", BtnLook::Solid), Disabled)).entry::<Node>().and_modify(|mut n| n.display = Display::None);
                        p.spawn((th.button(PLAY, "Loading...", BtnLook::Solid), Disabled));
                    });
                    // co-op
                    p.spawn((Node { width: Val::Percent(100.0), max_width: Val::Px(420.0), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(8.0), padding: UiRect::top(Val::Px(12.0)), border: UiRect::top(Val::Px(1.0)), ..default() },
                        BorderColor::all(c.line))).with_children(|p| {
                        p.spawn(th.field(NAME, "your beaver's name", 16, false, 300.0, 16.0)).insert(Prefill(name));
                        p.spawn((th.button(HOST, "Host co-op", BtnLook::Ghost), Disabled));
                        p.spawn(Node { column_gap: Val::Px(8.0), ..default() }).with_children(|p| {
                            p.spawn(th.field(CODE, "CODE", 6, true, 150.0, 20.0)).insert(Prefill(room));
                            p.spawn((th.button(JOIN, "Join", BtnLook::Ghost), Disabled));
                        });
                        p.spawn((th.rich("Play together: one beaver hosts, friends join with the room code. Browser to browser, no install.", Face::Body, 13.0, c.sub), TextLayout::default().with_justify(Justify::Center), CoopMsg));
                    });
                    p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), margin: UiRect::top(Val::Px(12.0)), max_width: Val::Px(470.0), ..default() }).with_children(|p| {
                        for l in controls { p.spawn(th.rich(l, Face::Body, 14.0, c.text)); }
                    });
                });
        });
}

/// a text field's starting value
#[derive(Component)]
struct Prefill(String);

fn set_msg(q: &mut Query<&mut Rich, With<CoopMsg>>, s: &str) { if let Ok(mut r) = q.single_mut() { r.set_if_neq(Rich(s.into())); } }

/// the game is ready once the world is in and frames are smooth (WebGL2 compiles shaders on the first frames)
fn ready(mut cmd: Commands, frames: Res<FrameStats>, hud: Res<Hud>, time: Res<Time<Real>>, mut st: ResMut<TitleSt>, mut next: ResMut<NextState<Screen>>,
    btns: Query<(Entity, &bba_ui::widgets::Btn, &Children)>, mut texts: Query<&mut Text>, mut nodes: Query<&mut Node>,
    mut fields: Query<(Entity, &mut TextField, &Prefill)>, mut note: Query<&mut Rich, With<GpuNote>>, mut out: MessageWriter<GameCmd>) {
    for (e, mut f, p) in &mut fields { f.value = p.0.clone(); cmd.entity(e).remove::<Prefill>(); }
    if st.ready || hud.s("locName").is_empty() { return; }
    // a very slow machine (software rendering) never gets smooth frames: let it in after a while anyway
    let since = time.elapsed_secs() - *st.loaded_at.get_or_insert(time.elapsed_secs());
    if !frames.settled() && since < 25.0 { return; }
    st.ready = true;
    bba_web::event("ready", "{}");
    let b = bba_web::backend();
    if let Ok(mut n) = note.single_mut() {
        n.0 = match b.as_str() { "webgpu" => "Running on WebGPU.", "webgl2" => "WebGPU not available here; running on WebGL2.", _ => "" }.into();
    }
    for (e, btn, kids) in &btns {
        match btn.id.as_str() {
            PLAY => {
                cmd.entity(e).remove::<Disabled>();
                for k in kids.iter() { if let Ok(mut t) = texts.get_mut(k) { t.0 = if st.saved.is_some() { "New game".into() } else { "Play".into() }; } }
            }
            CONTINUE => if st.saved.is_some() { cmd.entity(e).remove::<Disabled>(); if let Ok(mut n) = nodes.get_mut(e) { n.display = Display::Flex; } },
            HOST | JOIN => { cmd.entity(e).remove::<Disabled>(); }
            _ => {}
        }
    }
    if bba_web::url_flag("play") { start(&mut next, &st, st.saved.is_some(), &mut out); }
}

fn enter(next: &mut NextState<Screen>) {
    next.set(Screen::Play);
    bba_web::capture(true);
    bba_web::event("mode", "\"play\"");
}

fn start(next: &mut NextState<Screen>, st: &TitleSt, cont: bool, out: &mut MessageWriter<GameCmd>) {
    match (&st.saved, cont) {
        (Some(s), true) => { out.write(GameCmd::Load(s.clone())); }
        _ => { persist::remove(crate::save::SLOT); out.write(GameCmd::Start); }
    }
    enter(next);
}

fn field(fields: &Query<&TextField>, id: &str) -> String { fields.iter().find(|f| f.id == id).map(|f| f.value.trim().to_string()).unwrap_or_default() }
fn player_name(fields: &Query<&TextField>) -> String { let n = bba_net::clean_name(&field(fields, NAME)); if n.is_empty() { "beaver".into() } else { n } }

fn buttons(mut clicked: MessageReader<Clicked>, mut submitted: MessageReader<Submitted>, screen: Res<State<Screen>>, mut next: ResMut<NextState<Screen>>, mut st: ResMut<TitleSt>,
    fields: Query<&TextField>, mut msg: Query<&mut Rich, With<CoopMsg>>, mut out: MessageWriter<GameCmd>) {
    let mut ids: Vec<String> = clicked.read().map(|c| c.0.clone()).collect();
    ids.extend(submitted.read().filter(|s| s.0 == CODE).map(|_| JOIN.to_string()));
    for id in ids {
        if *screen.get() != Screen::Title && id != BACK { continue; }
        match id.as_str() {
            BACK => bba_web::open_url(&bba_web::home_url()),
            PLAY if st.ready => start(&mut next, &st, false, &mut out),
            CONTINUE if st.ready => start(&mut next, &st, true, &mut out),
            HOST if st.ready && st.pending.is_none() => {
                set_msg(&mut msg, "opening a room...");
                persist::write(NAME_KEY, &player_name(&fields));
                st.pending = Some((true, rooms::host(player_name(&fields))));
            }
            JOIN if st.ready && st.pending.is_none() => {
                let code = field(&fields, CODE).to_uppercase();
                if !rooms::valid_code(&code) { set_msg(&mut msg, "type the room code your friend sees."); continue; }
                set_msg(&mut msg, "looking for the room...");
                persist::write(NAME_KEY, &player_name(&fields));
                st.pending = Some((false, rooms::join(code, player_name(&fields))));
            }
            _ => {}
        }
    }
}

/// finish hosting / joining once the relay or signal server answered
fn pending(mut mode: ResMut<Mode>, mut next: ResMut<NextState<Screen>>, mut st: ResMut<TitleSt>, mut msg: Query<&mut Rich, With<CoopMsg>>, time: Res<Time>, mut out: MessageWriter<GameCmd>) {
    let Some((host, task)) = &st.pending else { return; };
    let host = *host;
    let Some(r) = task.take() else { return; };
    st.pending = None;
    match r {
        Err(e) => set_msg(&mut msg, &e),
        Ok(room) => {
            mode.room = Some(RoomInfo { code: room.code.clone(), host, connect_t: (!host).then(|| time.elapsed_secs() + 15.0), ..default() });
            if host {
                out.write(GameCmd::Host(room.arg.clone()));
                let cont = st.saved.is_some();
                start(&mut next, &st, cont, &mut out);
                toast_me(&format!("hosting room <b>{}</b>. friends join with that code.", room.code), true, 6000);
            } else {
                out.write(GameCmd::Join(room.arg));
                enter(&mut next);
            }
        }
    }
}

/// WebRTC can fail on strict networks (no relay configured): say so instead of hanging
fn connect_watch(time: Res<Time>, mut mode: ResMut<Mode>) {
    let Some(r) = mode.room.as_mut() else { return; };
    if let Some(t) = r.connect_t && time.elapsed_secs() > t {
        r.connect_t = None;
        toast_me("still connecting... if this doesn't work, one of the networks may block direct connections.", true, 8000);
    }
}

fn hide_title(mut root: Query<&mut Node, With<TitleRoot>>) {
    if let Ok(mut n) = root.single_mut() { n.display = Display::None; }
}
