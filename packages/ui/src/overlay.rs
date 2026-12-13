//! What the game sends through `bba_web`, drawn over the 3D view:
//!
//! - toasts ([`bba_web::Toast`]): a column under the top edge, newest on top, at most 4, popping in and out
//! - floating text ([`bba_web::FloatText`]): rises a metre from its world point and fades in a second
//! - events `labels` / `addlabel` / `label`: world-space labels (styles `q`, `price`, `warn`, `name`)
//! - event `say`: speech bubbles over characters; event `tags`: name tags over other players
//!
//! Toasts and world-space things hide while a menu is up ([`bba_web::Shell::menu`]); world-space things also hide
//! beyond their distance.
use crate::{Face, Rich, Theme, css_color};
use bba_web::{FloatText, GameEvent, Shell, Toast};
use bevy::prelude::*;
use bevy::text::TextLayout;
use bevy::ui::{UiTransform, Val2};
use std::collections::HashMap;

/// the full-screen layer world-space overlays live in (below the HUD)
#[derive(Component)]
pub struct WorldLayer;
/// the toast column
#[derive(Component)]
pub struct ToastColumn;

#[derive(Component)]
struct ToastT { left: f32, age: f32 }
#[derive(Component)]
struct Floater { p: Vec3, t: f32, rot: f32 }
#[derive(Component)]
struct Anchored { p: Vec3, d: f32 }
#[derive(Component)]
struct BubbleT(f32);

#[derive(Resource, Default)]
struct Placed { labels: HashMap<u64, Entity>, bubbles: HashMap<u64, Entity>, tags: Vec<Entity> }

pub struct OverlayPlugin;
impl Plugin for OverlayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Placed>()
            .add_systems(Startup, setup)
            .add_systems(Update, (toasts, floats, events))
            .add_systems(PostUpdate, place.before(bevy::ui::UiSystems::Prepare));
    }
}

fn setup(mut cmd: Commands) {
    cmd.spawn((Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), overflow: Overflow::clip(), ..default() },
        GlobalZIndex(-10), WorldLayer, Name::new("world overlay")));
    cmd.spawn((Node { position_type: PositionType::Absolute, top: Val::Px(96.0), width: Val::Percent(100.0), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(6.0), ..default() },
        GlobalZIndex(60), ToastColumn, Name::new("toasts")));
}

fn pop(age: f32) -> f32 {
    // ease-out-back over 0.25 s from 0.35
    let k = (age / 0.25).min(1.0);
    let c = 1.70158; let x = k - 1.0;
    0.35 + 0.65 * (1.0 + (c + 1.0) * x * x * x + c * x * x)
}

#[allow(clippy::too_many_arguments)]
fn toasts(mut cmd: Commands, theme: Res<Theme>, time: Res<Time>, shell: Res<Shell>, mut ev: MessageReader<Toast>, mut col: Query<(Entity, &mut Node), With<ToastColumn>>,
    mut q: Query<(Entity, &mut ToastT, &mut UiTransform)>, kids: Query<&Children, With<ToastColumn>>) {
    let Ok((colm, mut cn)) = col.single_mut() else { ev.clear(); return; };
    // not over the title or the pause menu (they wait, and stay as long as they had left)
    let d = if shell.menu || shell.paused { Display::None } else { Display::Flex };
    if cn.display != d { cn.display = d; }
    for t in ev.read() {
        let (face, size, color, bg) = if t.big { (Face::Display, 26.0, theme.c.gold, Color::srgba(0.094, 0.063, 0.035, 0.88)) } else { (Face::Body, 15.0, theme.c.text, theme.c.panel) };
        let e = cmd.spawn((Node { padding: UiRect::axes(Val::Px(15.0), Val::Px(7.0)), border: UiRect::all(Val::Px(1.0)), border_radius: BorderRadius::all(Val::Px(12.0)), max_width: Val::Px(640.0), ..default() },
            BackgroundColor(bg), BorderColor::all(theme.c.line), ToastT { left: t.ms as f32 / 1000.0, age: 0.0 }, UiTransform::from_scale(Vec2::splat(0.35)),
            children![(theme.rich(t.html.clone(), face, size, color), TextLayout::default().with_justify(Justify::Center))])).id();
        cmd.entity(colm).insert_children(0, &[e]);
    }
    let dt = time.delta_secs();
    let order: Vec<Entity> = kids.single().map(|k| k.iter().collect()).unwrap_or_default();
    for (e, mut t, mut tf) in &mut q {
        t.age += dt; t.left -= dt;
        let too_many = order.iter().position(|x| *x == e).is_some_and(|i| i >= 4);
        let s = if t.left < 0.0 { 1.0 - (-t.left / 0.12).min(1.0) * 0.65 } else { pop(t.age) };
        tf.scale = Vec2::splat(s);
        if t.left < -0.12 || too_many { cmd.entity(e).despawn(); }
    }
}

fn floats(mut cmd: Commands, theme: Res<Theme>, mut ev: MessageReader<FloatText>, layer: Query<Entity, With<WorldLayer>>) {
    let Ok(l) = layer.single() else { ev.clear(); return; };
    for f in ev.read() {
        let numeric = f.text.chars().all(|c| c.is_ascii_digit()) && !f.text.is_empty();
        let rot = (bba_core::rnd() - 0.5) * if numeric { 50.0 } else { 12.0 };
        let color = css_color(&f.color).unwrap_or(Color::WHITE);
        cmd.spawn((Node { position_type: PositionType::Absolute, ..default() }, Visibility::Hidden,
            theme.text(f.text.clone(), Face::Display, f.size, color), TextShadow { offset: Vec2::new(0.0, 2.0), color: Color::BLACK },
            Floater { p: f.p, t: 0.0, rot }, UiTransform::default(), ChildOf(l)));
    }
}

fn label_style(theme: &Theme, cls: &str) -> (f32, Color, Color) {
    // (font size, text colour, border colour)
    match cls {
        "price" => (11.0, theme.c.gold, theme.c.line),
        "q" => (12.0, theme.c.gold, theme.c.gold),
        "warn" => (12.0, theme.c.bad, theme.c.bad),
        "name" => (13.0, theme.c.text, Color::srgba(1.0, 1.0, 1.0, 0.4)),
        _ => (12.0, theme.c.text, theme.c.line),
    }
}

fn spawn_label(cmd: &mut Commands, theme: &Theme, layer: Entity, html: &str, p: Vec3, cls: &str, d: f32) -> Entity {
    let (size, color, border) = label_style(theme, cls);
    cmd.spawn((Node { position_type: PositionType::Absolute, padding: UiRect::axes(Val::Px(9.0), Val::Px(2.0)), border: UiRect::all(Val::Px(1.0)), border_radius: BorderRadius::all(Val::Px(8.0)), ..default() },
        BackgroundColor(Color::srgba(0.078, 0.047, 0.024, 0.62)), BorderColor::all(border), Visibility::Hidden, Anchored { p, d }, ChildOf(layer),
        children![(theme.rich(html.to_string(), Face::Bold, size, color), TextLayout::default().with_justify(Justify::Center))])).id()
}

fn v3(v: &serde_json::Value) -> Vec3 {
    let f = |i: usize| v.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
    Vec3::new(f(0), f(1), f(2))
}

#[allow(clippy::too_many_arguments)]
fn events(mut cmd: Commands, theme: Res<Theme>, mut ev: MessageReader<GameEvent>, layer: Query<Entity, With<WorldLayer>>, mut placed: ResMut<Placed>,
    kids: Query<&Children>, mut rich: Query<&mut Rich>, mut anchors: Query<&mut Anchored>, mut bub: Query<&mut BubbleT>) {
    let Ok(l) = layer.single() else { ev.clear(); return; };
    let id = |o: &serde_json::Value| o.get("id").and_then(|x| x.as_u64()).unwrap_or(0);
    let s = |o: &serde_json::Value, k: &str| o.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let set_text = |e: Entity, html: &str, rich: &mut Query<&mut Rich>| {
        if let Ok(k) = kids.get(e) { for c in k.iter() { if let Ok(mut r) = rich.get_mut(c) { r.set_if_neq(Rich(html.to_string())); } } }
    };
    for e in ev.read() {
        let o = &e.data;
        match e.name.as_str() {
            "labels" => {
                for (_, x) in placed.labels.drain() { cmd.entity(x).despawn(); }
                for it in o.as_array().into_iter().flatten() {
                    let x = spawn_label(&mut cmd, &theme, l, &s(it, "html"), v3(&it["p"]), &s(it, "cls"), it.get("d").and_then(|d| d.as_f64()).unwrap_or(70.0) as f32);
                    placed.labels.insert(id(it), x);
                }
            }
            "addlabel" => {
                if let Some(x) = placed.labels.remove(&id(o)) { cmd.entity(x).despawn(); }
                let x = spawn_label(&mut cmd, &theme, l, &s(o, "html"), v3(&o["p"]), &s(o, "cls"), o.get("d").and_then(|d| d.as_f64()).unwrap_or(70.0) as f32);
                placed.labels.insert(id(o), x);
            }
            "label" => if let Some(&x) = placed.labels.get(&id(o)) { set_text(x, &s(o, "html"), &mut rich); },
            "say" => {
                let ms = o.get("ms").and_then(|x| x.as_f64()).unwrap_or(3000.0) as f32 / 1000.0;
                let p = v3(&o["p"]);
                match placed.bubbles.get(&id(o)).copied() {
                    Some(x) => {
                        set_text(x, &s(o, "html"), &mut rich);
                        if let Ok(mut a) = anchors.get_mut(x) { a.p = p; }
                        if let Ok(mut b) = bub.get_mut(x) { b.0 = ms; }
                        cmd.entity(x).insert(UiTransform::from_scale(Vec2::splat(0.35)));
                    }
                    None => {
                        let x = cmd.spawn((Node { position_type: PositionType::Absolute, max_width: Val::Px(280.0), padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)), border_radius: BorderRadius::all(Val::Px(14.0)), ..default() },
                            BackgroundColor(Color::srgb_u8(0xff, 0xf8, 0xec)), BoxShadow::new(Color::srgba(0.0, 0.0, 0.0, 0.4), Val::Px(0.0), Val::Px(4.0), Val::Px(0.0), Val::Px(12.0)),
                            Visibility::Hidden, Anchored { p, d: 30.0 }, BubbleT(ms), UiTransform::from_scale(Vec2::splat(0.35)), ChildOf(l),
                            children![(theme.rich(s(o, "html"), Face::Body, 14.0, Color::srgb_u8(0x2a, 0x1c, 0x10)), TextLayout::default().with_justify(Justify::Center))])).id();
                        placed.bubbles.insert(id(o), x);
                    }
                }
            }
            "tags" => {
                let list = o.as_array().cloned().unwrap_or_default();
                while placed.tags.len() > list.len() { if let Some(x) = placed.tags.pop() { cmd.entity(x).despawn(); } }
                for (i, t) in list.iter().enumerate() {
                    let (n, p) = (s(t, "n"), v3(&t["p"]));
                    match placed.tags.get(i).copied() {
                        Some(x) => { set_text(x, &n, &mut rich); if let Ok(mut a) = anchors.get_mut(x) { a.p = p; } }
                        None => { let x = spawn_label(&mut cmd, &theme, l, &n, p, "name", 80.0); placed.tags.push(x); }
                    }
                }
            }
            _ => {}
        }
    }
}

/// world point -> logical screen point and depth, through the active 3D camera
fn project(cam: &(&Camera, &GlobalTransform), p: Vec3) -> Option<(Vec2, f32)> {
    let (c, gt) = cam;
    let depth = (p - gt.translation()).dot(*gt.forward());
    if depth < 0.1 { return None; }
    c.world_to_viewport(gt, p).ok().map(|s| (s, depth))
}

#[allow(clippy::type_complexity)]
fn place(mut cmd: Commands, time: Res<Time>, shell: Res<Shell>, cams: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut anchored: Query<(Entity, &Anchored, &mut Node, &mut Visibility, &ComputedNode, Option<&mut BubbleT>, Option<&mut UiTransform>), Without<Floater>>,
    mut floats: Query<(Entity, &mut Floater, &mut Node, &mut Visibility, &ComputedNode, &mut UiTransform, &mut TextColor), Without<Anchored>>) {
    let cam = cams.iter().find(|(c, _)| c.is_active);
    let dt = time.delta_secs();
    let size = |n: &ComputedNode| n.size() * n.inverse_scale_factor();
    for (_, a, mut node, mut vis, cn, bubble, tf) in &mut anchored {
        let mut show = !shell.menu;
        if let Some(mut b) = bubble { b.0 -= dt; show &= b.0 > 0.0; }
        let at = cam.as_ref().filter(|_| show).and_then(|c| project(c, a.p)).filter(|(_, d)| *d <= a.d);
        match at {
            Some((s, _)) => {
                let sz = size(cn);
                node.left = Val::Px(s.x - sz.x / 2.0); node.top = Val::Px(s.y - sz.y);
                if *vis != Visibility::Inherited { *vis = Visibility::Inherited; }
                if let Some(mut tf) = tf && tf.scale.x < 1.0 { tf.scale = Vec2::splat((tf.scale.x + dt * 4.0).min(1.0)); }
            }
            None => if *vis != Visibility::Hidden { *vis = Visibility::Hidden; },
        }
    }
    for (e, mut f, mut node, mut vis, cn, mut tf, mut col) in &mut floats {
        f.t += dt;
        let k = f.t;
        if k >= 1.0 { cmd.entity(e).despawn(); continue; }
        match cam.as_ref().and_then(|c| project(c, f.p + Vec3::Y * k * 1.2)) {
            Some((s, _)) => {
                let sz = size(cn);
                node.left = Val::Px(s.x - sz.x / 2.0); node.top = Val::Px(s.y - sz.y / 2.0);
                *vis = Visibility::Inherited;
                let pop = if k < 0.15 { 1.0 + (1.0 - k / 0.15) * 0.6 } else { 1.0 };
                *tf = UiTransform { translation: Val2::ZERO, scale: Vec2::splat(pop), rotation: Rot2::degrees(f.rot * (1.0 - k)) };
                col.0.set_alpha(if k > 0.7 { (1.0 - k) / 0.3 } else { 1.0 });
            }
            None => *vis = Visibility::Hidden,
        }
    }
}
