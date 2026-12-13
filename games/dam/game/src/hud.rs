//! DAM's HUD, drawn with bba-ui from the HUD state the game publishes every few frames (`player::push_hud`) and
//! its events (boss, montage, fade, net, victory).
use crate::player::MainCam;
use crate::title::{Mode, RoomInfo};
use bba_ui::arc::{Arc, ArcProgress};
use bba_ui::fx::ScreenFx;
use bba_ui::widgets::{Bar, BtnLook, Clicked, Ring};
use bba_ui::{Face, FrameStats, Rich, Theme, hex};
use bba_web::{GameEvent, Hud, Screen, Settings, Shell, View, command, persist, sfx_me, toast_me};
use bevy::prelude::*;
use bevy::render::view::ColorGrading;
use bevy::ui::UiTransform;
use serde_json::Value;

pub struct HudPlugin;
impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Montage>().init_resource::<HudMemo>()
            .add_systems(Startup, setup)
            .add_systems(Update, (show, stats, dam_strip, pockets, rings, events, montage, coins, screen_fx, victory_buttons));
    }
}

/// a text in the HUD, by what it shows
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum Slot { Loc, Rating, Goal, Info, Total, Coins, Rend, Quest, BossName, BossTimer, Held, Prompt, DeadSub, Room }
/// a part of the HUD that comes and goes
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum Part { Quest, Boss, Prompt, Gnaw, Charge, Dead, Hint, Room, Victory }
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum BarK { Hp, Food, Boss }
#[derive(Component)]
struct HudRoot;
#[derive(Component)]
struct Strip;
#[derive(Component)]
struct StripPond;
#[derive(Component)]
struct StripBase;
#[derive(Component)]
struct Col(usize);
#[derive(Component)]
struct PocketRow;
#[derive(Component)]
struct GnawRing;
#[derive(Component)]
struct GnawArc;
#[derive(Component)]
struct ChargeArc;
#[derive(Component)]
struct MontageBox;
#[derive(Component)]
struct Bump(f32);

#[derive(Resource, Default)]
struct HudMemo { pk: Option<Vec<String>>, last_hp: f32, sat: f32, coins: f32, boss: bool, victory: bool, lost: Option<f32>, fps_t: f32 }

#[derive(Resource, Default)]
struct Montage { lines: Vec<(String, f32)>, total: f32, t: f32, on: bool, typed: Vec<usize>, popped: Vec<bool>, total_shown: bool }

fn abs() -> Node { Node { position_type: PositionType::Absolute, ..default() } }
fn panel(th: &Theme, n: Node) -> impl Bundle {
    (Node { padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)), border: UiRect::all(Val::Px(1.0)), border_radius: BorderRadius::all(Val::Px(14.0)), flex_direction: FlexDirection::Column, ..n },
     BackgroundColor(th.c.panel), BorderColor::all(th.c.line))
}
fn centered_row(top: Val, margin_top: f32) -> Node {
    Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), top, margin: UiRect::top(Val::Px(margin_top)), justify_content: JustifyContent::Center, ..default() }
}

fn setup(mut cmd: Commands, th: Res<Theme>, mut arcs: ResMut<Assets<Arc>>) {
    let c = th.c;
    let gnaw_arc = arcs.add(Arc { p: Vec4::new(0.0, 5.0, 22.0, 0.0), ..Arc::new(c.good, 5.0) });
    let charge_bg = arcs.add(Arc { p: Vec4::new(1.0, 5.0, 24.0, 0.0), ..Arc::new(Color::srgba(0.0, 0.0, 0.0, 0.35), 5.0) });
    let charge_arc = arcs.add(Arc { p: Vec4::new(0.0, 5.0, 24.0, 0.0), ..Arc::new(hex(0xffb347), 5.0) });
    let sh = TextShadow { offset: Vec2::new(0.0, 2.0), color: Color::srgba(0.0, 0.0, 0.0, 0.8) };
    cmd.spawn((Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), display: Display::None, ..default() }, HudRoot, Name::new("hud")))
        .with_children(|p| {
            // top left: where, how good the dam is, and its shape
            p.spawn(panel(&th, Node { left: Val::Px(16.0), top: Val::Px(16.0), width: Val::Px(250.0), ..abs() })).with_children(|p| {
                p.spawn((th.rich("", Face::Display, 14.0, c.sub), Slot::Loc));
                p.spawn(Node { align_items: AlignItems::Baseline, column_gap: Val::Px(8.0), margin: UiRect::vertical(Val::Px(2.0)), ..default() }).with_children(|p| {
                    p.spawn((th.rich("0", Face::Display, 38.0, c.gold), Slot::Rating));
                    p.spawn(th.text("DAM RATING", Face::Bold, 11.0, c.sub));
                });
                p.spawn((Node { height: Val::Px(56.0), column_gap: Val::Px(2.0), align_items: AlignItems::FlexEnd, margin: UiRect::vertical(Val::Px(5.0)), padding: UiRect::horizontal(Val::Px(4.0)), border_radius: BorderRadius::all(Val::Px(7.0)), overflow: Overflow::clip(), ..default() },
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.28)), Strip)).with_children(|p| {
                    p.spawn((Node { left: Val::Px(0.0), right: Val::Px(0.0), bottom: Val::Px(0.0), height: Val::Percent(0.0), border: UiRect::top(Val::Px(2.0)), ..abs() }, BackgroundColor(Color::srgba(0.35, 0.6, 0.9, 0.5)), BorderColor::all(hex(0x9ed4ff)), StripPond));
                    p.spawn((Node { left: Val::Px(0.0), right: Val::Px(0.0), bottom: Val::Percent(0.0), height: Val::Px(1.0), ..abs() }, BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.35)), StripBase));
                    p.spawn((Node { left: Val::Px(0.0), right: Val::Px(0.0), bottom: Val::Percent(92.6), height: Val::Px(2.0), ..abs() }, BackgroundColor(c.gold.with_alpha(0.8))));
                });
                p.spawn((th.rich("", Face::Body, 12.0, c.sub), Slot::Goal));
                p.spawn((th.rich("", Face::Body, 12.0, c.sub), Slot::Info));
                p.spawn((th.rich("", Face::Body, 12.0, c.sub), Slot::Total));
            });
            // top right: coins and renderer
            p.spawn(panel(&th, Node { right: Val::Px(16.0), top: Val::Px(16.0), align_items: AlignItems::FlexEnd, ..abs() })).with_children(|p| {
                p.spawn(th.text("COINS", Face::Bold, 11.0, c.sub));
                p.spawn((th.rich("0", Face::Display, 24.0, c.text), Slot::Coins, UiTransform::default()));
                p.spawn((th.rich("", Face::Body, 10.0, c.sub), Slot::Rend));
            });
            p.spawn((panel(&th, Node { right: Val::Px(16.0), top: Val::Px(96.0), width: Val::Px(290.0), ..abs() }), Part::Quest))
                .with_children(|p| { p.spawn((th.rich("", Face::Body, 13.0, c.text), Slot::Quest)); });
            // boss bar
            p.spawn((centered_row(Val::Px(16.0), 0.0), Part::Boss)).with_children(|p| {
                p.spawn(panel(&th, Node { width: Val::Vw(46.0), max_width: Val::Px(520.0), align_items: AlignItems::Center, row_gap: Val::Px(4.0), ..default() })).with_children(|p| {
                    p.spawn((th.rich("", Face::Display, 22.0, c.text), Slot::BossName, sh));
                    p.spawn((th.bar(Val::Percent(100.0), 14.0, hex(0xe0503a)), BarK::Boss));
                    p.spawn((th.rich("", Face::Body, 13.0, c.sub), Slot::BossTimer));
                });
            });
            // kill montage
            p.spawn((Node { right: Val::Percent(8.0), top: Val::Percent(38.0), flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, ..abs() }, MontageBox));
            // crosshair
            p.spawn(Node { left: Val::Percent(50.0), top: Val::Percent(50.0), ..abs() }).with_children(|p| {
                p.spawn((Node { left: Val::Px(-1.0), top: Val::Px(-9.0), width: Val::Px(2.0), height: Val::Px(18.0), ..abs() }, BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.9))));
                p.spawn((Node { left: Val::Px(-9.0), top: Val::Px(-1.0), width: Val::Px(18.0), height: Val::Px(2.0), ..abs() }, BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.9))));
                // gnaw: a ring closing in on the beat marker, and the cut's progress
                p.spawn((Node::default(), Part::Gnaw)).with_children(|p| {
                    p.spawn(th.ring(36.0, 4.0, c.gold.with_alpha(0.9)));
                    p.spawn((th.ring(80.0, 3.0, Color::WHITE), GnawRing));
                    p.spawn((Node { left: Val::Px(-25.0), top: Val::Px(-25.0), width: Val::Px(50.0), height: Val::Px(50.0), ..abs() }, MaterialNode(gnaw_arc), ArcProgress { k: 0.0, color: c.good }, GnawArc));
                });
                p.spawn((Node::default(), Part::Charge)).with_children(|p| {
                    p.spawn((Node { left: Val::Px(-32.0), top: Val::Px(-32.0), width: Val::Px(64.0), height: Val::Px(64.0), ..abs() }, MaterialNode(charge_bg)));
                    p.spawn((Node { left: Val::Px(-32.0), top: Val::Px(-32.0), width: Val::Px(64.0), height: Val::Px(64.0), ..abs() }, MaterialNode(charge_arc), ArcProgress { k: 0.0, color: hex(0xffb347) }, ChargeArc));
                });
            });
            p.spawn((centered_row(Val::Percent(50.0), -80.0), Part::Hint)).with_children(|p| { p.spawn((th.text("Click to capture the mouse", Face::Display, 18.0, c.text), sh)); });
            p.spawn((centered_row(Val::Percent(50.0), 46.0), Part::Prompt)).with_children(|p| {
                p.spawn(panel(&th, Node { padding: UiRect::axes(Val::Px(13.0), Val::Px(7.0)), border_radius: BorderRadius::all(Val::Px(10.0)), align_items: AlignItems::Center, ..default() }))
                    .with_children(|p| { p.spawn((th.rich("", Face::Body, 14.0, c.text), TextLayout::default().with_justify(Justify::Center), Slot::Prompt)); });
            });
            p.spawn((Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, ..centered_row(Val::Percent(40.0), -60.0) }, Part::Dead)).with_children(|p| {
                p.spawn((th.text("BONKED", Face::Display, 72.0, c.bad), TextShadow { offset: Vec2::new(0.0, 4.0), color: Color::BLACK }));
                p.spawn((th.rich("", Face::Display, 20.0, c.text), Slot::DeadSub, sh));
            });
            // bottom: what you hold, health and belly, pockets
            p.spawn(Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), bottom: Val::Px(14.0), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(6.0), ..default() }).with_children(|p| {
                p.spawn((th.rich("", Face::Display, 17.0, c.text), Slot::Held, sh, Node { min_height: Val::Px(22.0), ..default() }));
                p.spawn(Node { column_gap: Val::Px(10.0), ..default() }).with_children(|p| {
                    for (label, k, col) in [("HEALTH", BarK::Hp, hex(0x5fb855)), ("BELLY", BarK::Food, hex(0xd89540))] {
                        p.spawn(Node { flex_direction: FlexDirection::Column, width: Val::Px(200.0), ..default() }).with_children(|p| {
                            p.spawn((th.text(label, Face::Bold, 10.0, c.sub), sh));
                            p.spawn((th.bar(Val::Percent(100.0), 10.0, col), k));
                        });
                    }
                });
                p.spawn((Node { column_gap: Val::Px(6.0), ..default() }, PocketRow));
            });
            p.spawn((panel(&th, Node { right: Val::Px(14.0), bottom: Val::Px(14.0), align_items: AlignItems::FlexEnd, ..abs() }), Part::Room))
                .with_children(|p| { p.spawn((th.rich("", Face::Body, 13.0, c.text), TextLayout::default().with_justify(Justify::Right), Slot::Room)); });
            // the ending
            p.spawn((Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
                BackgroundColor(Color::srgba(0.04, 0.03, 0.016, 0.55)), GlobalZIndex(30), Part::Victory)).with_children(|p| {
                p.spawn((Node { max_width: Val::Px(620.0), padding: UiRect::all(Val::Px(22.0)), border: UiRect::all(Val::Px(1.0)), border_radius: BorderRadius::all(Val::Px(18.0)), flex_direction: FlexDirection::Column, row_gap: Val::Px(10.0), align_items: AlignItems::Center, ..default() },
                    BackgroundColor(hex(0x24180e)), BorderColor::all(c.line))).with_children(|p| {
                    p.spawn(th.text("The Best Dam in the Universe", Face::Display, 30.0, c.gold));
                    p.spawn((th.rich("", Face::Body, 15.0, c.sub), TextLayout::default().with_justify(Justify::Center), VictoryText));
                    p.spawn(Node { column_gap: Val::Px(10.0), margin: UiRect::top(Val::Px(8.0)), ..default() }).with_children(|p| {
                        p.spawn(th.button("v_keep", "Keep building", BtnLook::Solid));
                        p.spawn(th.button("v_new", "New game", BtnLook::Ghost));
                    });
                });
            });
        });
}
#[derive(Component)]
struct VictoryText;

fn display(on: bool) -> Display { if on { Display::Flex } else { Display::None } }

fn show(mode: Res<Mode>, screen: Res<State<Screen>>, shell: Res<Shell>, hud: Res<Hud>, memo: Res<HudMemo>, mut root: Query<&mut Node, (With<HudRoot>, Without<Part>)>, mut parts: Query<(&Part, &mut Node), Without<HudRoot>>) {
    if let Ok(mut n) = root.single_mut() { let d = display(*screen.get() != Screen::Title); if n.display != d { n.display = d; } }
    let h = &hud.data;
    let room_on = h.get("_room").is_some() || mode.room.is_some();
    for (p, mut n) in &mut parts {
        let on = match p {
            Part::Quest => !hud.s("quest").is_empty(),
            Part::Boss => memo.boss,
            Part::Prompt => !hud.s("prompt").is_empty(),
            Part::Gnaw => hud.f("gnaw") >= 0.0 && h.get("gnaw").is_some(),
            Part::Charge => hud.f("charge") > 0.0,
            Part::Dead => hud.b("alive") == Some(false),
            Part::Hint => !shell.locked && *screen.get() == Screen::Play && !memo.victory,
            Part::Room => room_on,
            Part::Victory => memo.victory,
        };
        let d = display(on);
        if n.display != d { n.display = d; }
    }
}

fn fmt(n: f32) -> String {
    let s = format!("{}", n.round() as i64);
    let (neg, digits) = s.strip_prefix('-').map(|d| (true, d)).unwrap_or((false, &s));
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() { if i > 0 && (digits.len() - i).is_multiple_of(3) { out.push(','); } out.push(ch); }
    if neg { format!("-{out}") } else { out }
}

fn stats(hud: Res<Hud>, set: Res<Settings>, frames: Res<FrameStats>, mut memo: ResMut<HudMemo>, mut slots: Query<(&Slot, &mut Rich)>, mut bars: Query<(&BarK, &mut Bar)>, time: Res<Time>, mode: Res<Mode>) {
    memo.fps_t -= time.delta_secs();
    let fps_tick = memo.fps_t <= 0.0;
    if fps_tick { memo.fps_t = 1.0; }
    if !hud.fresh && !fps_tick && !set.is_changed() { return; }
    let h = &hud.data;
    let wave = &h["wave"];
    let d = &h["dam"];
    for (s, mut r) in &mut slots {
        let txt = match s {
            Slot::Loc => format!("{}/5 Â· {}", hud.f("loc") as i32 + 1, hud.s("locName").to_uppercase()),
            Slot::Rating => fmt(hud.f("rating")),
            Slot::Total => format!("Best Dam total: <b>{}</b>", fmt(hud.f("total"))),
            Slot::Goal => goal_line(d, wave),
            Slot::Info => info_line(d, h),
            Slot::Rend if !set.show_fps => String::new(),
            Slot::Rend => format!("{} Â· {:.0} fps", if bba_web::backend() == "webgpu" { "WebGPU" } else if bba_web::backend() == "webgl2" { "WebGL2" } else { "native" }, frames.fps),
            Slot::Quest => hud.s("quest").into(),
            Slot::Held => hud.s("held").into(),
            Slot::Prompt => hud.s("prompt").into(),
            Slot::DeadSub => format!("respawning in {}...", hud.f("deadT").ceil().max(0.0)),
            Slot::Room => room_text(&mode),
            _ => continue,
        };
        r.set_if_neq(Rich(txt));
    }
    for (k, mut b) in &mut bars {
        let v = match k { BarK::Hp => hud.f("hp") / hud.f("maxHp").max(1.0), BarK::Food => hud.f("food") / 100.0, BarK::Boss => continue };
        b.set_if_neq(Bar(v.clamp(0.0, 1.0)));
    }
}

fn room_text(mode: &Mode) -> String {
    let Some(r) = &mode.room else { return String::new(); };
    let code = format!("<span style=\"color:var(--gold)\"><b>{}</b></span>", r.code);
    if r.host {
        let who = if r.peers.is_empty() { "<small>waiting for friends...</small>".to_string() } else { format!("<small>{}</small>", r.peers.join(" Â· ")) };
        format!("room {code}{who}")
    } else { format!("in room {code}<small>{}</small>", if r.ok { "connected" } else { "connecting..." }) }
}

fn goal_line(d: &Value, wave: &Value) -> String {
    let f = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
    if d.get("goal").is_none() { return String::new(); }
    let wt = if f(wave, "boss") >= 0.0 && wave.get("boss").is_some_and(|b| !b.is_null()) { "<b style=\"color:var(--bad)\">BOSS INCOMING</b>".to_string() }
        else if f(wave, "t") >= 0.0 { let t = f(wave, "t"); format!("next wave in {}:{:02}", (t / 60.0).floor(), (t % 60.0).floor()) } else { String::new() };
    format!("goal <b>{:.1} m</b> Â· <b style=\"color:var(--gold)\">{}%</b>{}{}", f(d, "goal"), (f(d, "prog") * 100.0).floor(),
        if d.get("done").and_then(|x| x.as_bool()).unwrap_or(false) { " Â· finished!" } else { "" }, if wt.is_empty() { String::new() } else { format!(" Â· {wt}") })
}

fn info_line(d: &Value, h: &Value) -> String {
    let f = |k: &str| d.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
    let cols = d.get("cols").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    if cols.is_empty() { return String::new(); }
    let rise = ((f("pond") - f("base")) * f("goal")).max(0.0);
    let leakiest = cols.iter().map(|c| c.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32).sum::<f32>() / cols.len() as f32;
    let mut s = if rise < 0.05 { "<span style=\"color:var(--bad)\">the river runs straight over. build every column up</span>".to_string() }
        else if f("pond") >= f("max") - 0.002 { format!("pond full Â· +{rise:.2} m") }
        else { format!("pond +{rise:.2} m Â· <span style=\"color:#9ed4ff\">spilling at column {}</span>", f("low") as i32 + 1) };
    if leakiest > 0.45 { s += " Â· <span style=\"color:#e8c890\">leaky: add mud</span>"; }
    if h.get("catching").and_then(|x| x.as_bool()).unwrap_or(false) { s += &format!(" Â· {} pond fish", h.get("pond").and_then(|x| x.as_u64()).unwrap_or(0)); }
    s
}

/// the dam, bank to bank: tan = loose twigs (leaky), brown = packed mud (sealed); blue = the pond
fn dam_strip(mut cmd: Commands, hud: Res<Hud>, time: Res<Time>, strip: Query<(Entity, Option<&Children>), With<Strip>>, cols: Query<(Entity, &Col)>,
    mut nodes: Query<&mut Node, Without<Col>>, pond: Query<Entity, With<StripPond>>, base: Query<Entity, With<StripBase>>, mut bgs: Query<&mut BackgroundColor>, kids: Query<&Children>) {
    let d = &hud.data["dam"];
    let Some(list) = d.get("cols").and_then(|c| c.as_array()) else { return; };
    let Ok((s, _)) = strip.single() else { return; };
    const K: f32 = 100.0 / 1.08; // full strip = the river's goal height
    let f = |k: &str| d.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
    let have = cols.iter().count();
    if have != list.len() {
        for (e, _) in &cols { cmd.entity(e).despawn(); }
        for i in 0..list.len() {
            cmd.spawn((Node { flex_grow: 1.0, height: Val::Percent(100.0), ..default() }, Col(i), ChildOf(s))).with_children(|p| {
                p.spawn((Node { position_type: PositionType::Absolute, left: Val::Px(0.0), right: Val::Px(0.0), bottom: Val::Px(0.0), height: Val::Percent(0.0), border_radius: BorderRadius::top(Val::Px(2.0)), ..default() }, BackgroundColor(hex(0xb08550))));
                p.spawn((Node { position_type: PositionType::Absolute, left: Val::Px(0.0), right: Val::Px(0.0), bottom: Val::Px(0.0), height: Val::Percent(0.0), ..default() }, BackgroundColor(hex(0x5a4030))));
            });
        }
        return;
    }
    if !hud.fresh { return; }
    let spill = f("pond") > f("base") + 0.002 && f("pond") < f("max") - 0.002;
    let low = f("low") as usize;
    let flick = (time.elapsed_secs() * 4.0) as i32 % 2 == 0;
    for (e, col) in &cols {
        let Some(c) = list.get(col.0) else { continue; };
        let g = |i: usize| c.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
        let Ok(k) = kids.get(e) else { continue; };
        let (h, hold) = (g(0), g(1));
        let full = h >= 0.999;
        for (j, ch) in k.iter().enumerate() {
            if let Ok(mut n) = nodes.get_mut(ch) { n.height = Val::Percent((if j == 0 { h } else { hold } * K).min(100.0)); }
            if let Ok(mut bg) = bgs.get_mut(ch) {
                let c = if j == 0 { if spill && col.0 == low && flick { hex(0x9ed4ff) } else { hex(0xb08550) } } else if full { hex(0x8a6a3a) } else { hex(0x5a4030) };
                if bg.0 != c { bg.0 = c; }
            }
        }
    }
    if let Ok(e) = pond.single() && let Ok(mut n) = nodes.get_mut(e) { n.height = Val::Percent((f("pond") * K).min(100.0)); }
    if let Ok(e) = base.single() && let Ok(mut n) = nodes.get_mut(e) { n.bottom = Val::Percent((f("base") * K).min(100.0)); }
}

fn pockets(mut cmd: Commands, th: Res<Theme>, hud: Res<Hud>, time: Res<Time>, mut memo: ResMut<HudMemo>, row: Query<Entity, With<PocketRow>>, mut bumps: Query<(Entity, &mut Bump, &mut UiTransform)>) {
    for (e, mut b, mut tf) in &mut bumps {
        b.0 += time.delta_secs();
        let k = (b.0 / 0.25).min(1.0);
        tf.scale = Vec2::splat(1.25 - 0.25 * (1.0 - (1.0 - k) * (1.0 - k)));
        if k >= 1.0 { tf.scale = Vec2::ONE; cmd.entity(e).remove::<Bump>(); }
    }
    if !hud.fresh { return; }
    let pk: Vec<String> = hud.data.get("pk").and_then(|v| v.as_array()).map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
    if memo.pk.as_ref() == Some(&pk) { return; }
    let Ok(r) = row.single() else { return; };
    let old = memo.pk.clone();
    cmd.entity(r).despawn_related::<Children>();
    for (i, t) in pk.iter().enumerate() {
        let full = !t.is_empty();
        let changed = old.as_ref().is_some_and(|o| o.get(i).map(|s| s.as_str()).unwrap_or("") != t);
        let mut e = cmd.spawn((Node { width: Val::Px(96.0), height: Val::Px(44.0), border: UiRect::all(Val::Px(2.0)), border_radius: BorderRadius::all(Val::Px(10.0)), flex_direction: FlexDirection::Column, justify_content: JustifyContent::Center, align_items: AlignItems::Center, overflow: Overflow::clip(), ..default() },
            BackgroundColor(th.c.panel), BorderColor::all(if full { th.c.gold.with_alpha(0.5) } else { th.c.line }), UiTransform::default(), ChildOf(r),
            children![(th.rich(format!("<b>{}</b><br>{}", i + 1, if full { t.as_str() } else { "empty" }), Face::Body, 11.0, th.c.text), TextLayout::default().with_justify(Justify::Center))]));
        if changed { e.insert(Bump(0.0)); }
    }
    memo.pk = Some(pk);
}

fn rings(hud: Res<Hud>, th: Res<Theme>, mut ring: Query<(&mut Ring, &mut BorderColor), With<GnawRing>>, mut gnaw: Query<&mut ArcProgress, (With<GnawArc>, Without<ChargeArc>)>, mut charge: Query<&mut ArcProgress, (With<ChargeArc>, Without<GnawArc>)>) {
    if !hud.fresh { return; }
    let ph = hud.f("gnaw");
    if ph >= 0.0 && let Ok((mut r, mut bc)) = ring.single_mut() {
        r.set_if_neq(Ring(2.0 * (16.0 + (1.0 - ph) * 26.0)));
        *bc = BorderColor::all(if !(0.06..=0.78).contains(&ph) { th.c.gold } else { Color::WHITE });
        if let Ok(mut a) = gnaw.single_mut() { a.set_if_neq(ArcProgress { k: hud.f("gprog"), color: th.c.good }); }
    }
    let k = hud.f("charge");
    if k > 0.0 && let Ok(mut a) = charge.single_mut() { a.set_if_neq(ArcProgress { k, color: if k >= 1.0 { th.c.gold } else { hex(0xffb347) } }); }
}

fn events(mut ev: MessageReader<GameEvent>, mut memo: ResMut<HudMemo>, mut mont: ResMut<Montage>, mut fx: ResMut<ScreenFx>, mut mode: ResMut<Mode>, time: Res<Time>,
    mut slots: Query<(&Slot, &mut Rich), Without<VictoryText>>, mut bars: Query<(&BarK, &mut Bar)>, mut vt: Query<&mut Rich, With<VictoryText>>) {
    for e in ev.read() {
        let o = &e.data;
        match e.name.as_str() {
            "boss" => {
                memo.boss = !o.is_null();
                if o.is_null() { continue; }
                for (s, mut r) in &mut slots {
                    match s { Slot::BossName => r.set_if_neq(Rich(o["name"].as_str().unwrap_or("").into())), Slot::BossTimer => r.set_if_neq(Rich(o["timer"].as_str().unwrap_or("").into())), _ => false };
                }
                for (k, mut b) in &mut bars { if *k == BarK::Boss { b.0 = o["hp"].as_f64().unwrap_or(0.0) as f32; } }
            }
            "montage" => {
                *mont = Montage::default();
                mont.lines = o["list"].as_array().into_iter().flatten().map(|x| (x[0].as_str().map(String::from).unwrap_or_else(|| x[0].to_string()), x[1].as_f64().unwrap_or(1.0) as f32)).collect();
                mont.total = o["m"].as_f64().unwrap_or(1.0) as f32;
                mont.typed = vec![0; mont.lines.len()]; mont.popped = vec![false; mont.lines.len()];
                mont.on = true;
            }
            "fade" => fx.fade = o.as_f64().unwrap_or(0.0) > 0.5 || o.as_str() == Some("1"),
            "net" => {
                if o.get("lost").and_then(|x| x.as_bool()).unwrap_or(false) {
                    toast_me("lost the connection to the host. back to the title...", true, 4000);
                    memo.lost = Some(time.elapsed_secs() + 3.5);
                    continue;
                }
                let r = mode.room.get_or_insert_with(RoomInfo::default);
                r.host = o["role"].as_str() == Some("Host");
                r.peers = o["peers"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(bba_net::clean_name)).collect();
                r.ok = o["ok"].as_bool().unwrap_or(false);
                if r.ok { r.connect_t = None; }
                for (s, mut t) in &mut slots { if *s == Slot::Room { t.set_if_neq(Rich(room_text(&mode))); } }
            }
            "victory" => {
                memo.victory = true;
                bba_web::capture(false);
                let s = |k: &str| o.get(k).map(|v| v.as_str().map(String::from).unwrap_or_else(|| fmt(v.as_f64().unwrap_or(0.0) as f32))).unwrap_or_default();
                if let Ok(mut r) = vt.single_mut() {
                    r.0 = format!("the mothership is scrap. every wolf, bear, lion, army and alien now knows: nobody builds dams like you.<br><br><small>Best Dam total: <b>{}</b> Â· twig bundles placed: {} Â· things bonked: {} Â· sold: {} Â· bosses: {} Â· time: {}</small>",
                        s("total"), s("logs"), s("kills"), s("sold"), s("bosses"), s("time"));
                }
            }
            _ => {}
        }
    }
    if let Some(t) = memo.lost && time.elapsed_secs() > t { memo.lost = None; bba_web::reload(); }
}

fn victory_buttons(mut ev: MessageReader<Clicked>, mut memo: ResMut<HudMemo>) {
    for c in ev.read() {
        match c.0.as_str() {
            "v_keep" => { memo.victory = false; bba_web::capture(true); }
            "v_new" => { persist::remove(crate::save::SLOT); bba_web::reload(); }
            _ => {}
        }
    }
}

/// the kill montage: each bonus types itself out, then its multiplier pops in, then the total
fn montage(mut cmd: Commands, th: Res<Theme>, time: Res<Time>, mut m: ResMut<Montage>, boxq: Query<(Entity, Option<&Children>), With<MontageBox>>, mut texts: Query<(&mut Rich, &mut TextColor)>) {
    const ROW: f32 = 0.26; const CH: f32 = 0.014;
    let Ok((bx, kids)) = boxq.single() else { return; };
    if !m.on { return; }
    if m.t == 0.0 {
        cmd.entity(bx).despawn_related::<Children>();
        let sh = TextShadow { offset: Vec2::new(0.0, 3.0), color: Color::BLACK };
        for _ in 0..m.lines.len() { cmd.spawn((th.rich("", Face::Display, 22.0, Color::WHITE), sh, ChildOf(bx))); }
        cmd.spawn((th.rich("", Face::Display, 34.0, th.c.gold), sh, ChildOf(bx)));
        m.t = 1e-4;
        return;
    }
    m.t += time.delta_secs();
    let t = m.t;
    let n = m.lines.len();
    let Some(kids) = kids else { return; };
    let kids: Vec<Entity> = kids.iter().collect();
    let end = 2.6 + n as f32 * ROW;
    for i in 0..n {
        let start = i as f32 * ROW;
        if t < start { continue; }
        let (s, mult) = m.lines[i].clone();
        let len = s.chars().count();
        let typed = (((t - start) / CH) as usize).min(len);
        if typed > m.typed[i] { if typed % 2 == 1 { sfx_me("type", typed as f32); } m.typed[i] = typed; }
        let popped = t - start >= len as f32 * CH + 0.04;
        if popped && !m.popped[i] { m.popped[i] = true; sfx_me("mpop", i as f32); }
        let txt: String = s.chars().take(typed).collect();
        let mult = format!("{}", (mult * 100.0).round() / 100.0);
        let line = if popped { format!("{txt} <span style=\"color:var(--gold)\">Ã—{mult}</span>") } else { txt };
        if let Some(&e) = kids.get(i) && let Ok((mut r, _)) = texts.get_mut(e) { r.set_if_neq(Rich(line)); }
    }
    if t >= n as f32 * ROW + 0.12 && !m.total_shown {
        m.total_shown = true;
        if let Some(&e) = kids.get(n) && let Ok((mut r, _)) = texts.get_mut(e) { r.0 = format!("Ã—{:.2} value", m.total); }
        sfx_me("coin", 0.0);
    }
    if t > end {
        let a = 1.0 - ((t - end) / 0.5).min(1.0);
        for &e in &kids { if let Ok((_, mut c)) = texts.get_mut(e) { c.0.set_alpha(a); } }
        if a <= 0.0 { cmd.entity(bx).despawn_related::<Children>(); *m = Montage::default(); }
    }
}

/// the coin counter rolls up to its target
fn coins(hud: Res<Hud>, time: Res<Time>, mut memo: ResMut<HudMemo>, mut q: Query<(&Slot, &mut Rich)>) {
    let tg = hud.f("coins");
    if (memo.coins - tg).abs() < 1e-3 { return; }
    let d = tg - memo.coins;
    memo.coins = if d.abs() < 1.0 { tg } else { memo.coins + d * (time.delta_secs() * 8.0).min(1.0) };
    for (s, mut r) in &mut q { if *s == Slot::Coins { r.set_if_neq(Rich(fmt(memo.coins))); } }
}

/// damage flash, under-water tint, and the world losing its colour as health drops
fn screen_fx(hud: Res<Hud>, view: Res<View>, screen: Res<State<Screen>>, mut fx: ResMut<ScreenFx>, mut memo: ResMut<HudMemo>, mut cam: Query<&mut ColorGrading, With<MainCam>>) {
    fx.tint = view.under && *screen.get() != Screen::Title;
    if !hud.fresh { return; }
    let hp = hud.f("hp");
    if hp < memo.last_hp - 0.5 { fx.flash(Color::srgba(1.0, 0.16, 0.08, 0.6)); }
    memo.last_hp = hp;
    let max = hud.f("maxHp");
    let k = if max > 0.0 { (hp / max).clamp(0.0, 1.0) } else { 1.0 };
    let sat = if hud.b("alive") == Some(false) { 0.35 } else if k < 0.6 { 0.4 + 0.6 * k / 0.6 } else { 1.0 };
    if (sat - memo.sat).abs() > 0.02 && let Ok(mut cg) = cam.single_mut() { memo.sat = sat; cg.global.post_saturation = sat; }
    let _ = command;
}
