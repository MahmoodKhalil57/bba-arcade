//! Phase 2: coins and the people of the river. The otter's trading post (throw things into its mouth to sell
//! them, buy from the stumps), the quest NPC, the campfire, Lily Luck (the wheel), berry bushes, crates,
//! message bottles, cheek pouches, and gulls that steal what you leave lying around.
use bba_web::*;
use crate::dam::Dam;
use crate::data::*;
use crate::models::*;
use crate::player::{Beaver, PlayerSet};
use crate::things::*;
use bba_core::*;
use crate::world::*;
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;
use serde_json::json;
use std::f32::consts::PI;

// ---------------------------------------------------------------- progress
pub const CHEEKS: usize = 0;
pub const TEETH: usize = 1;
pub const FUR: usize = 2;
pub const POWER: usize = 3;
pub const CLOVER: usize = 4;

#[derive(Resource, Default)]
pub struct Prog { pub coins: f32, pub up: [u32; 5], pub quest: Quest, pub cleared: bool, pub sold: u32,
    /// phase 3: stats for the victory screen
    pub kills: u32, pub bosses: u32, pub play_t: f32, pub victory: bool }
#[derive(Default, Clone)]
pub struct Quest { pub talked: bool, pub prog: u32, pub done: bool,
    /// the quest's mid-tier boss is beaten / the quest-giver has handed over the reward
    pub beat: bool, pub paid: bool }
impl Prog {
    pub fn pockets(&self) -> usize { 2 + self.up[CHEEKS] as usize }
    pub fn drip_chance(&self) -> f32 { 0.1 + 0.05 * self.up[CLOVER] as f32 }
    pub fn max_hp(&self) -> f32 { 100.0 + 30.0 * self.up[FUR] as f32 }
    pub fn gnaw_mul(&self) -> f32 { 1.0 + 0.35 * self.up[TEETH] as f32 }
    pub fn dmg_mul(&self) -> f32 { 1.0 + 0.2 * self.up[POWER] as f32 }
}

/// Best Dam total over all five rivers (this river counts its live rating)
pub fn total_score(dam: &Dam) -> f32 { (0..5).map(|i| if i == loc_idx() { dam.best[i].max(dam.rating()) } else { dam.best[i] }).sum() }

fn fmt(n: f32) -> String {
    let s = (n.round() as i64).to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 && c != '-' { out.push(','); } out.push(c); }
    out
}

/// the quest panel (HTML for the browser HUD)
pub fn quest_html(prog: &Prog, dam: &Dam) -> String {
    let l = lv(); let q = &l.npc;
    let mini = format!("farm the mini-boss: buy a <b>{}</b> from the otter, drop it on the {}.", sp(l.mini.lure).n, l.ritual);
    let damline = format!("<div class=\"sub\">build every column to <b>{:.1} m</b>: {:.0}% · finish it to call the boss</div>", l.goal, dam.progress() * 100.0);
    if prog.cleared { return format!("<h4>{} cleared</h4><div>take the <b>raft</b> by the pond downriver.</div>", l.name); }
    if prog.quest.paid { return format!("<h4>Finish the dam</h4>{damline}<div class=\"sub\">{mini}</div>"); }
    if prog.quest.beat { return format!("<h4>{}</h4><div>the <b>{}</b> is beaten. go see {} for your reward.</div>{damline}", q.name, l.qboss.name, q.name); }
    if prog.quest.done { return format!("<h4>{}</h4><div>defeat the <b>{}</b>!</div><div class=\"sub\">if it gets away, talk to {} to call it back.</div>{damline}", q.name, l.qboss.name, q.name); }
    let (prog_n, count, what) = match q.want {
        Want::Item(k, n) => (prog.quest.prog as f32, n, format!("{n} × {}", sp(k).n)),
        Want::Drip(n) => (prog.quest.prog as f32, n, format!("{n} drip fish")),
        Want::Total(n) => (total_score(dam), n, format!("Best Dam total {}", fmt(n as f32))),
    };
    let how = match q.want { Want::Total(_) => if prog_n >= count as f32 { " · go talk to them" } else { "" }, _ => " · throw them at their face" };
    format!("<h4>{}{}</h4><div>{}</div><div class=\"sub\">{}/{}{}</div>{damline}",
        q.name, if prog.quest.talked { "" } else { " wants to talk" },
        if prog.quest.talked { format!("wants: <b>{what}</b>") } else { "go say hi on the west bank.".into() },
        fmt(prog_n.min(count as f32)), fmt(count as f32), how)
}

// ---------------------------------------------------------------- shop
pub struct ShopItem { pub label: &'static str, pub key: &'static str, pub price: u32, pub loc: usize, pub up: Option<(usize, &'static [u32], &'static str)> }
const fn item(label: &'static str, key: &'static str, price: u32, loc: usize) -> ShopItem { ShopItem { label, key, price, loc, up: None } }
const fn upg(label: &'static str, up: usize, costs: &'static [u32], sub: &'static str) -> ShopItem { ShopItem { label, key: "", price: 0, loc: 0, up: Some((up, costs, sub)) } }
pub static SHOP: [ShopItem; 18] = [
    item("Berries", "berries", 8, 0),
    item("", "lure", 0, 0),
    item("Rocks ×5", "rock", 12, 0),
    item("Long Stick", "stick", 40, 0),
    item("Thorn Spear", "spear", 150, 0),
    item("Spiked Flail", "flail", 450, 1),
    item("Clay Bomb", "mud", 60, 1),
    item("Pinecone Slingshot", "sling", 900, 2),
    item("Old Pistol", "gun", 2500, 2),
    item("AK-47", "ak", 8000, 3),
    item("Bazooka", "bazooka", 20000, 3),
    item("Plasma Laser", "laser", 60000, 4),
    upg("Bigger Cheeks", CHEEKS, &[80, 250, 600], "+1 cheek pouch"),
    upg("Sharp Teeth", TEETH, &[50, 150, 400, 900], "gnaw 35% faster"),
    upg("Thick Fur", FUR, &[80, 250, 600, 1200], "+30 max health"),
    upg("Power Tail", POWER, &[100, 300, 700, 1400, 2400], "+20% damage"),
    upg("Four-Leaf Clover", CLOVER, &[150, 400, 900], "+5% drip chance"),
    item("Floodgate Cannon", "cannon", 30000, 9),
];
pub fn shop_key(i: usize) -> &'static str { if SHOP[i].key == "lure" { lv().mini.lure } else { SHOP[i].key } }
pub fn shop_label(i: usize) -> String { if SHOP[i].key == "lure" { sp(lv().mini.lure).n.to_string() } else { SHOP[i].label.to_string() } }
pub fn shop_price(i: usize, prog: &Prog) -> Option<u32> {
    match SHOP[i].up { Some((u, costs, _)) => costs.get(prog.up[u] as usize).copied(), None => Some(if SHOP[i].key == "lure" { lv().mini.cost as u32 } else { SHOP[i].price }) }
}
fn shop_sub(i: usize) -> String {
    match SHOP[i].up {
        Some((_, _, s)) => s.to_string(),
        None => match SHOP[i].key {
            "lure" => format!("place it on the {} to attract a mini-boss", lv().ritual),
            "rock" => "throw them one at a time · stack up to 20".into(),
            "stick" => "click: swing all around you".into(),
            "spear" => "click: stab forward".into(),
            "flail" => "click: big swing all around you".into(),
            "mud" => "throw it: explodes".into(),
            "sling" => "click: shoot".into(),
            "gun" => "click: shoot, hard".into(),
            "ak" => "hold click: full auto".into(),
            "bazooka" => "click: rocket, big boom".into(),
            "laser" => "hold click: a beam through everything".into(),
            _ => String::new(),
        },
    }
}

// ---------------------------------------------------------------- cheek pouches
/// a thing tucked into a cheek pouch (it leaves the world and comes back when you take it out)
#[derive(Clone, Debug)]
pub struct Stash { pub key: &'static str, pub size: f32, pub drip: bool, pub cook: f32, pub mult: f32, pub golden: bool, pub len_mul: f32, pub worth: f32, pub name_o: Option<String>, pub rating_o: f32, pub color_o: u32 }
impl Stash {
    pub fn of(t: &Thing) -> Stash { Stash { key: t.key, size: t.size, drip: t.drip, cook: t.cook, mult: t.mult, golden: t.golden, len_mul: if t.len > 0.0 { t.len / 2.4 } else { 0.0 }, worth: t.worth, name_o: t.name_o.clone(), rating_o: t.rating_o, color_o: t.color_o } }
    pub fn name(&self) -> String {
        if let Some(n) = &self.name_o { return n.clone(); }
        let cook = if self.cook > 1.5 { "Burnt " } else if self.cook > 0.7 { "Cooked " } else { "" };
        let n = format!("{}{}{}", if self.golden { "Golden " } else { "" }, cook, sp(self.key).n);
        if self.drip { format!("<span class=\"drip\">Drip {n}</span>") } else { n }
    }
    pub fn opts(&self, held_by: Option<Entity>) -> SpawnOpts {
        SpawnOpts { size: Some(self.size), alive: Some(false), golden: self.golden, len_mul: self.len_mul, drip: self.drip, cook: self.cook, mult: self.mult, worth: self.worth, held_by, name: self.name_o.clone(), rating: self.rating_o, color: self.color_o, ..default() }
    }
}
pub fn fits_pouch(t: &Thing) -> bool { !t.alive && t.d.k != Kind::Corpse && !(t.d.k == Kind::Wood && t.len > 3.0) }

// ---------------------------------------------------------------- components, messages
/// something you can press E on (NPCs, shop stumps, the wheel); find_look in player.rs considers these
#[derive(Component)]
pub struct Interact { pub kind: IKind, pub pos: Vec3, pub max_d: f32, pub extra: f32, pub prompt: String }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum IKind { Npc, Ped(usize), Wheel, Raft, Mud(usize) }

#[derive(Component)]
pub struct NpcC { pub otter: bool, pub name: &'static str, pub mouth: Vec3, pub head: Vec3, pub id: u32, pub line: usize, pub queue: Vec<(f32, String, u32)>, pub greeted: bool, pub model: Entity }
#[derive(Component)]
pub struct Pedestal { pub i: usize, pub label: u32, pub last: String, pub pos: Vec3 }
#[derive(Component)]
pub struct Bush { pub ready: bool, pub t: f32, pub berries: Entity, pub pos: Vec3 }
/// a wet bank you can dig mud clumps from; it runs dry and slowly fills back in
#[derive(Component)]
pub struct MudPatch { pub left: u32, pub t: f32, pub vis: Entity }
pub const MUD_MAX: u32 = 6;
/// most rocks you can carry in one stack
pub const ROCK_MAX: f32 = 20.0;
#[derive(Component)]
pub struct Spin(pub f32);
#[derive(Component)]
pub struct Flame(pub f32);
#[derive(Component)]
pub struct FireLight;
#[derive(Component)]
pub struct Gull { pub dive: bool, pub target: Option<Entity>, pub carry: Option<Entity>, pub leave: Vec3, pub wings: Vec<Entity>, pub pos: Vec3 }

#[derive(Resource, Default)]
pub struct WheelSt { pub pos: Vec3, pub disc: Option<Entity>, pub pads: Vec<(usize, Vec3)>, pub spinning: f32, pub bets: Vec<(Entity, usize)>, pub ang: f32, pub tick: f32 }
#[derive(Resource)]
pub struct GullT(pub f32);
/// test hook: a thing spawned already in flight counts as just thrown
#[derive(Component)]
pub struct Tossed;

/// E pressed on an Interact entity
#[derive(Message)]
pub struct Use { pub by: Entity, pub target: Entity }
/// a tail slap landed at `pos`
#[derive(Message)]
pub struct Slap { pub by: Entity, pub pos: Vec3, pub yaw: f32 }
/// number key `i` (0-based): stash / take / swap with that cheek pouch
#[derive(Message)]
pub struct PocketKey { pub by: Entity, pub i: usize }

pub struct EconPlugin;
impl Plugin for EconPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Prog>().init_resource::<WheelSt>().insert_resource(GullT(40.0))
            .add_message::<Use>().add_message::<Slap>().add_message::<PocketKey>()
            .add_systems(Update, build_level.after(LevelSet).before(PlayerSet))
            .add_systems(Update, ((use_things, pockets, slaps, feed_cook, wheel_update, bushes, gulls).chain().run_if(crate::net::authority), npc_update, pedestal_labels, idle_anim, mud_patches).chain().after(PlayerSet));
    }
}

const PAD_NAMES: [&str; 3] = ["red", "black", "green"];

fn at(spot: Vec3) -> Vec3 { Vec3::new(spot.x, terrain_h(spot.x, spot.z), spot.z) }

#[derive(Default)]
struct Labels { list: Vec<serde_json::Value>, id: u32 }
impl Labels {
    fn add(&mut self, html: &str, p: Vec3, cls: &str, d: f32) -> u32 {
        self.id += 1;
        self.list.push(json!({ "id": self.id, "p": [p.x, p.y, p.z], "html": html, "cls": cls, "d": d }));
        self.id
    }
}

// ---------------------------------------------------------------- models
fn otter_stall() -> Model {
    let mut m = Model::new();
    let (wood, dark) = (0x9a6a3a, 0x5a3b22);
    m.part(None, Shape::Box(3.2, 1.0, 1.1), wood, Vec3::new(0.0, 0.5, 0.0));
    for x in [-1.5f32, 1.5] { for z in [-0.5f32, 0.5] { m.part(None, Shape::Cyl(0.07, 0.07, 2.6, 5), dark, Vec3::new(x, 1.3, z - 0.6)); } }
    for i in 0..4 { let r = m.part(None, Shape::Box(0.82, 0.08, 2.0), if i % 2 == 1 { 0xf2e8d0 } else { 0xc0392b }, Vec3::new(-1.23 + i as f32 * 0.82, 2.65, -0.6)); m.rot(r, 0.15, 0.0, 0.0); }
    let g = m.group(None, Vec3::new(0.0, 0.4, -0.6), ""); m.scl(g, 1.1, 1.1, 1.1);
    m.embed(&beaver(0x5a3a1e, 0xc9a27a, 0x5a3a1e), g);
    m.part(None, Shape::Box(0.3, 0.08, 0.2), 0x3a1a10, Vec3::new(0.0, 1.12, 0.05));
    m.part(None, Shape::Cyl(0.42, 0.42, 0.04, 12), 0xe8c86a, Vec3::new(0.0, 1.78, -0.05));
    m.part(None, Shape::Cyl(0.22, 0.25, 0.2, 10), 0xe8c86a, Vec3::new(0.0, 1.88, -0.05));
    m
}

/// the river's quest NPC: model, mouth (local), collider, obstacle radius
fn npc_model(kind: &str) -> (Model, Vec3, Collider, f32) {
    let mut m = Model::new();
    match kind {
        "turtle" => {
            let s = m.part(None, Shape::Hemi(0.9, 10, 6), 0x4f7a3a, Vec3::new(0.0, 0.25, 0.0)); m.scl(s, 1.0, 0.75, 1.15);
            m.part(None, Shape::Sphere(0.3, 8, 6), 0x8fae6a, Vec3::new(0.0, 0.5, 1.15));
            for s in [-1.0f32, 1.0] { m.part(None, Shape::Sphere(0.05, 5, 4), 0x111111, Vec3::new(s * 0.14, 0.6, 1.38)); }
            for (x, z) in [(-0.7, 0.6), (0.7, 0.6), (-0.7, -0.6), (0.7, -0.6)] { m.part(None, Shape::Cyl(0.16, 0.18, 0.35, 6), 0x8fae6a, Vec3::new(x, 0.15, z)); }
            (m, Vec3::new(0.0, 0.5, 1.3), Collider::compound(vec![(Vec3::new(0.0, 0.4, 0.0), Quat::IDENTITY, Collider::ball(0.9))]), 1.1)
        }
        "heron" => {
            let b = m.part(None, Shape::Sphere(0.45, 8, 6), 0x9aa9b5, Vec3::new(0.0, 1.5, 0.0)); m.scl(b, 0.8, 0.75, 1.3);
            let n = m.part(None, Shape::Cyl(0.08, 0.1, 1.1, 6), 0xe8eef2, Vec3::new(0.0, 2.15, 0.35)); m.rot(n, 0.35, 0.0, 0.0);
            m.part(None, Shape::Sphere(0.17, 8, 6), 0xe8eef2, Vec3::new(0.0, 2.7, 0.55));
            let k = m.part(None, Shape::Cone(0.06, 0.55, 5), 0xe8b830, Vec3::new(0.0, 2.68, 0.9)); m.rot(k, PI / 2.0, 0.0, 0.0);
            for s in [-1.0f32, 1.0] { m.part(None, Shape::Cyl(0.035, 0.035, 1.2, 4), 0xe8b830, Vec3::new(s * 0.15, 0.6, 0.0)); }
            (m, Vec3::new(0.0, 2.6, 0.8), Collider::compound(vec![(Vec3::new(0.0, 1.5, 0.0), Quat::IDENTITY, Collider::ball(0.5))]), 1.1)
        }
        "hippo" => {
            let (c, p) = (0x8a7a8f, 0xc49aa8);
            let b = m.part(None, Shape::Sphere(1.0, 10, 8), c, Vec3::new(0.0, 1.1, 0.0)); m.scl(b, 1.2, 0.9, 1.7);
            m.part(None, Shape::Box(1.1, 0.8, 1.1), c, Vec3::new(0.0, 1.4, 1.8));
            m.part(None, Shape::Box(1.2, 0.6, 0.5), p, Vec3::new(0.0, 1.25, 2.4));
            for s in [-1.0f32, 1.0] { m.part(None, Shape::Sphere(0.09, 5, 4), 0x111111, Vec3::new(s * 0.3, 1.9, 2.1)); }
            for (x, z) in [(-0.7, 0.9), (0.7, 0.9), (-0.7, -0.9), (0.7, -0.9)] { m.part(None, Shape::Cyl(0.3, 0.3, 0.6, 7), c, Vec3::new(x, 0.3, z)); }
            (m, Vec3::new(0.0, 1.3, 2.6), Collider::compound(vec![(Vec3::new(0.0, 1.1, 0.4), Quat::IDENTITY, Collider::cuboid(1.2, 0.9, 1.9))]), 1.9)
        }
        "raccoon" => {
            let (c, d) = (0x8a8a8a, 0x4a4a4a);
            let b = m.part(None, Shape::Sphere(0.45, 8, 6), c, Vec3::new(0.0, 0.75, 0.0)); m.scl(b, 0.9, 0.8, 1.4);
            m.part(None, Shape::Sphere(0.3, 8, 6), c, Vec3::new(0.0, 1.0, 0.75));
            m.part(None, Shape::Box(0.42, 0.12, 0.42), 0x111111, Vec3::new(0.0, 1.08, 0.78));
            m.part(None, Shape::Sphere(0.06, 5, 4), 0x111111, Vec3::new(0.0, 0.95, 1.05));
            for s in [-1.0f32, 1.0] { m.part(None, Shape::Cone(0.1, 0.2, 4), d, Vec3::new(s * 0.18, 1.3, 0.7)); }
            for (x, z) in [(-0.25, 0.4), (0.25, 0.4), (-0.25, -0.4), (0.25, -0.4)] { m.part(None, Shape::Cyl(0.08, 0.1, 0.5, 5), d, Vec3::new(x, 0.25, z)); }
            for i in 0..4 { let r = m.part(None, Shape::Cyl(0.13, 0.13, 0.2, 6), if i % 2 == 0 { c } else { 0x222222 }, Vec3::new(0.0, 0.85 + i as f32 * 0.08, -0.75 - i as f32 * 0.17)); m.rot(r, -1.0, 0.0, 0.0); }
            (m, Vec3::new(0.0, 0.95, 1.1), Collider::compound(vec![(Vec3::new(0.0, 0.7, 0.0), Quat::IDENTITY, Collider::ball(0.6))]), 1.1)
        }
        _ => {
            let g = m.group(None, Vec3::ZERO, ""); m.scl(g, 1.25, 1.25, 1.25);
            m.embed(&beaver(0xcfc6b5, 0xe8e0d0, 0x8a8070), g);
            m.part(None, Shape::Cyl(0.04, 0.05, 1.9, 5), 0x5a3b22, Vec3::new(0.55, 0.95, 0.4));
            m.partf(None, Shape::Ico(0.16), 0x7cff6a, 0x7cff6a, 0, Vec3::new(0.55, 1.95, 0.4));
            (m, Vec3::new(0.0, 1.1, 1.0), Collider::compound(vec![(Vec3::new(0.0, 0.75, 0.0), Quat::IDENTITY, Collider::ball(0.75))]), 1.1)
        }
    }
}

fn gull_model() -> Model {
    let mut m = Model::new();
    let b = m.part(None, Shape::Sphere(0.3, 8, 6), 0xf4f4f4, Vec3::ZERO); m.scl(b, 0.8, 0.7, 1.4);
    m.part(None, Shape::Sphere(0.17, 7, 5), 0xf4f4f4, Vec3::new(0.0, 0.15, 0.4));
    let k = m.part(None, Shape::Cone(0.05, 0.2, 4), 0xf0c030, Vec3::new(0.0, 0.12, 0.6)); m.rot(k, PI / 2.0, 0.0, 0.0);
    for s in [-1.0f32, 1.0] { let w = m.group(None, Vec3::new(s * 0.2, 0.1, 0.0), "wing"); m.part(Some(w), Shape::Box(0.9, 0.04, 0.35), 0xa0a8b0, Vec3::new(s * 0.45, 0.0, 0.0)); }
    m
}

// ---------------------------------------------------------------- level build
#[allow(clippy::too_many_arguments)]
fn build_level(mut ev: MessageReader<LoadLevel>, mut cmd: Commands, mut kit: ResMut<Kit>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>,
    mut wheel: ResMut<WheelSt>, prog: Res<Prog>, net: Res<crate::net::Net>) {
    if ev.read().count() == 0 { return; }
    let l = lv(); let li = loc_idx();
    let mut lb = Labels::default();
    let (cmd, kit, meshes, mats) = (&mut cmd, &mut *kit, &mut *meshes, &mut *mats);
    let fixed = |c: Collider| (RigidBody::Fixed, c, CollisionGroups::new(G_GROUND, G_THING | G_HELD));
    // the otter's trading post and the quest NPC
    let npcs: [(bool, &'static str, Vec3, f32, Model, Vec3, Collider, f32); 2] = {
        let (m, mouth, col, r) = npc_model(l.npc.kind);
        [(true, "Otter", SPOTS.otter, -PI / 2.0, otter_stall(), Vec3::new(0.0, 1.3, 0.25), Collider::compound(vec![(Vec3::new(0.0, 0.5, 0.0), Quat::IDENTITY, Collider::cuboid(1.6, 0.5, 0.55))]), 1.9),
         (false, l.npc.name, SPOTS.npc, PI / 2.0 + 0.3, m, mouth, col, r)]
    };
    for (id, (otter, name, spot, rot, m, mouth_l, col, obst)) in npcs.into_iter().enumerate() {
        let g = at(spot); let q = Quat::from_rotation_y(rot);
        let mouth = g + q * mouth_l;
        let head = mouth + Vec3::Y * if l.npc.kind == "heron" && !otter { 0.9 } else { 1.3 };
        let e = cmd.spawn((Transform::from_translation(g).with_rotation(q), Visibility::default(), LevelEnt, fixed(col), Obstacle { r: obst })).id();
        let mdl = cmd.spawn((Transform::default(), Visibility::default(), ChildOf(e))).id();
        spawn_model(cmd, kit, meshes, mats, mdl, &m, false);
        lb.add(&format!("{}{}", name, if otter { " · trading post" } else { "" }), head + Vec3::Y * 0.5, if otter { "" } else { "q" }, 30.0);
        cmd.entity(e).insert((
            NpcC { otter, name, mouth, head, id: id as u32 + 1, line: 0, queue: vec![], greeted: false, model: mdl },
            Interact { kind: IKind::Npc, pos: mouth, max_d: 5.0, extra: 1.0, prompt: format!("<kbd>@grab</kbd>Talk to {name}<small>throw things at their mouth to give them</small>") },
        ));
    }
    // shop stumps in an arc in front of the stall
    let list: Vec<usize> = (0..SHOP.len()).filter(|&i| SHOP[i].loc <= li).collect();
    let n = list.len(); let half = n.div_ceil(2); let yaw = -PI / 2.0;
    let rad = if n > 11 { 8.5 } else { 6.0 }; let step = 0.3 * 6.0 / rad;
    for (j, &i) in list.iter().enumerate() {
        let (side, k) = if j < half { (-1.0, j as f32) } else { (1.0, (j - half) as f32) };
        let a = yaw + side * (0.75 + k * step);
        let p = at(SPOTS.otter + Vec3::new(a.sin() * rad, 0.0, a.cos() * rad));
        let e = cmd.spawn((Transform::from_translation(p), Visibility::default(), LevelEnt, fixed(Collider::compound(vec![(Vec3::Y * 0.4, Quat::IDENTITY, Collider::cylinder(0.4, 0.5))])), Obstacle { r: 0.55 })).id();
        let mut sm = Model::new(); sm.part(None, Shape::Cyl(0.45, 0.55, 0.8, 8), 0x7a5a3a, Vec3::new(0.0, 0.4, 0.0));
        spawn_model(cmd, kit, meshes, mats, e, &sm, false);
        let key = shop_key(i);
        let (dm, sc) = if SHOP[i].up.is_some() { (trophy(0x7fd36b), 0.6) } else { let d = sp(key); (if d.k == Kind::Fish { fish(d) } else { loot(key, d) }, 1.0) };
        let disp = cmd.spawn((Transform::from_xyz(0.0, 1.25, 0.0).with_scale(Vec3::splat(sc)), Visibility::default(), ChildOf(e), Spin(0.8))).id();
        spawn_model(cmd, kit, meshes, mats, disp, &dm, false);
        let price = shop_price(i, &prog).map(|p| format!("{p} coins")).unwrap_or_else(|| "MAXED".into());
        let id = lb.add(&price, p + Vec3::Y * 2.1, "price", 16.0);
        cmd.entity(e).insert((Pedestal { i, label: id, last: price, pos: p }, Interact { kind: IKind::Ped(i), pos: p + Vec3::Y * 1.2, max_d: 3.5, extra: 0.5, prompt: String::new() }));
    }
    // Lily Luck: a roulette wheel and three betting pads
    {
        let g = at(SPOTS.wheel);
        let e = cmd.spawn((Transform::from_translation(g).with_rotation(Quat::from_rotation_y(PI)), Visibility::default(), LevelEnt, Obstacle { r: 0.6 })).id();
        let mut bm = Model::new();
        bm.part(None, Shape::Cyl(0.2, 0.3, 1.4, 6), 0x5a3b22, Vec3::new(0.0, 0.7, 0.0));
        let ptr = bm.part(None, Shape::Cone(0.1, 0.3, 4), 0xffd25a, Vec3::new(0.0, 2.85, -0.53)); bm.rot(ptr, PI - 0.4, 0.0, 0.0);
        spawn_model(cmd, kit, meshes, mats, e, &bm, false);
        let disc = cmd.spawn((Transform::from_xyz(0.0, 1.6, 0.0).with_rotation(Quat::from_rotation_x(PI / 2.0 - 0.4)), Visibility::default(), ChildOf(e))).id();
        let mut dm = Model::new();
        dm.part(None, Shape::Cyl(1.04, 1.04, 0.08, 24), 0x5a3b22, Vec3::ZERO);
        // twelve slices: one green, then red / black, with gold studs on the rim
        for i in 0..12 {
            let a = i as f32 / 12.0 * 2.0 * PI;
            let w = dm.part(None, Shape::Wedge(1.0, 0.12, 2.0 * PI / 12.0), if i == 0 { 0x2a9a3a } else if i % 2 == 1 { 0xc0392b } else { 0x222222 }, Vec3::ZERO); dm.rot(w, 0.0, a, 0.0);
            dm.part(None, Shape::Sphere(0.05, 5, 4), 0xffd25a, Vec3::new((a + PI / 12.0).sin(), 0.07, (a + PI / 12.0).cos()));
        }
        dm.part(None, Shape::Cyl(0.15, 0.15, 0.16, 8), 0xffd25a, Vec3::ZERO);
        spawn_model(cmd, kit, meshes, mats, disc, &dm, false);
        let pos = g + Vec3::Y * 1.6;
        let mut pads = vec![];
        for (k, (c, x)) in [(0xc0392b, -2.2f32), (0x222222, 0.0), (0x2a9a3a, 2.2)].into_iter().enumerate() {
            let p = at(Vec3::new(SPOTS.wheel.x + x, 0.0, SPOTS.wheel.z - 2.6));
            let pe = cmd.spawn((Transform::from_translation(p + Vec3::Y * 0.05), Visibility::default(), LevelEnt)).id();
            let mut pm = Model::new(); pm.part(None, Shape::Cyl(0.9, 0.9, 0.08, 16), c, Vec3::ZERO);
            spawn_model(cmd, kit, meshes, mats, pe, &pm, false);
            lb.add(&format!("{}{}", PAD_NAMES[k].to_uppercase(), if k == 2 { " ×20" } else { " ×2" }), p + Vec3::Y * 0.8, "price", 18.0);
            pads.push((k, p));
        }
        lb.add("Lily Luck · <kbd>@grab</kbd> spin", pos + Vec3::Y * 1.4, "", 30.0);
        cmd.entity(e).insert(Interact { kind: IKind::Wheel, pos, max_d: 4.0, extra: 1.0, prompt: "<kbd>@grab</kbd>Spin Lily Luck<small>items on the red/black pads win ×2, green ×20. losers vanish.</small>".into() });
        *wheel = WheelSt { pos, disc: Some(disc), pads, ..default() };
    }
    // the campfire: hold food over it to cook it (cooked food is worth more and fills you up more)
    {
        let g = at(SPOTS.fire);
        let e = cmd.spawn((Transform::from_translation(g), Visibility::default(), LevelEnt)).id();
        let mut fm = Model::new();
        for i in 0..5 { let lg = fm.part(None, Shape::Cyl(0.1, 0.1, 1.2, 6), 0x5a3b22, Vec3::new(0.0, 0.1, 0.0)); fm.rot(lg, PI / 2.0, 0.0, i as f32 / 5.0 * PI); }
        let f1 = fm.partf(None, Shape::Cone(0.45, 1.1, 7), 0xff8a2a, 0, 3, Vec3::new(0.0, 0.6, 0.0)); fm.tag(f1, "flame");
        let f2 = fm.partf(None, Shape::Cone(0.25, 0.7, 6), 0xffe06a, 0, 1, Vec3::new(0.0, 0.5, 0.0)); fm.tag(f2, "flame");
        let rig = spawn_model(cmd, kit, meshes, mats, e, &fm, false);
        for (k, f) in rig.all("flame").into_iter().enumerate() { cmd.entity(f).insert((Flame(k as f32 * 1.7), bevy::light::NotShadowCaster)); }
        cmd.spawn((PointLight { color: hex(0xff8a2a), intensity: 90_000.0, range: 14.0, shadow_maps_enabled: false, ..default() }, Transform::from_xyz(0.0, 1.2, 0.0), ChildOf(e), FireLight));
        lb.add("Campfire · hold food over it", g + Vec3::Y * 2.2, "", 25.0);
    }
    // the ritual rock (lures and boss items go here; the raids arrive in phase 3)
    {
        let g = at(SPOTS.ritual);
        let e = cmd.spawn((Transform::from_translation(g), Visibility::default(), LevelEnt, fixed(Collider::compound(vec![(Vec3::Y * 0.6, Quat::IDENTITY, Collider::cuboid(1.5, 0.6, 1.5))])), Obstacle { r: 1.4 })).id();
        let mut rm = Model::new();
        let r = rm.part(None, Shape::Ico(1.4), l.rock, Vec3::new(0.0, 0.5, 0.0)); rm.scl(r, 1.2, 0.6, 1.2);
        rm.part(None, Shape::Cyl(0.8, 0.9, 0.15, 10), 0x8a8478, Vec3::new(0.0, 1.15, 0.0));
        spawn_model(cmd, kit, meshes, mats, e, &rm, false);
        lb.add(&format!("{} · drop a lure here", l.ritual), g + Vec3::Y * 2.4, "", 40.0);
    }
    // berry bushes: slap them for berries (they regrow)
    let mut placed: Vec<(Vec3, f32)> = vec![];
    // (seeded, so co-op guests get the same bushes)
    let mut br = Rng((l.seed * 977.0) as u32 + 3);
    for _ in 0..9 {
        for _ in 0..20 {
            let (x, z) = (br.range(-45.0, 45.0), br.range(-45.0, 45.0));
            if !valid_tree_spot(x, z, &placed) { continue; }
            let p = Vec3::new(x, terrain_h(x, z), z);
            let e = cmd.spawn((Transform::from_translation(p), Visibility::default(), LevelEnt)).id();
            let mut bm = Model::new(); bm.part(None, Shape::Ico(0.8), 0x3a7a3a, Vec3::new(0.0, 0.6, 0.0));
            spawn_model(cmd, kit, meshes, mats, e, &bm, false);
            let berries = cmd.spawn((Transform::default(), Visibility::default(), ChildOf(e))).id();
            let mut be = Model::new();
            for _ in 0..6 { be.partf(None, Shape::Sphere(0.1, 5, 4), 0xd02a3a, 0x400008, 0, Vec3::new(rand(-0.6, 0.6), rand(0.3, 1.1), rand(-0.6, 0.6))); }
            spawn_model(cmd, kit, meshes, mats, berries, &be, false);
            cmd.entity(e).insert(Bush { ready: true, t: 0.0, berries, pos: p });
            placed.push((p, 0.8));
            break;
        }
    }
    // rock piles to throw (seeded positions; the host spawns them)
    if !crate::net::is_guest(&net) {
        let mut rr = Rng((l.seed * 733.0) as u32 + 11);
        for _ in 0..10 {
            for _ in 0..20 {
                let (x, z) = (rr.range(-45.0, 45.0), rr.range(-45.0, 45.0));
                if !valid_tree_spot(x, z, &placed) || terrain_h(x, z) < -0.5 { continue; }
                crate::things::queue_spawn("rock", Vec3::new(x, terrain_h(x, z) + 0.4, z), SpawnOpts { worth: 3.0, ..default() });
                placed.push((Vec3::new(x, 0.0, z), 0.6));
                break;
            }
        }
    }
    // mud patches: wet banks along the river (seeded, like the bushes)
    let mut mr = Rng((l.seed * 1313.0) as u32 + 7);
    let mut made = 0;
    for k in 0..60 {
        if made >= 8 { break; }
        let z = if k % 2 == 0 { mr.range(-48.0, -6.0) } else { mr.range(6.0, 48.0) };
        let side = if mr.range(0.0, 1.0) < 0.5 { -1.0 } else { 1.0 };
        let x = river_x(z) + side * mr.range(9.3, 10.4);
        let h = terrain_h(x, z);
        if !(-0.9..0.5).contains(&h) || placed.iter().any(|(q, _)| q.xz().distance(Vec2::new(x, z)) < 4.0) { continue; }
        let p = Vec3::new(x, h, z);
        let e = cmd.spawn((Transform::from_translation(p), Visibility::default(), LevelEnt)).id();
        let vis = cmd.spawn((Transform::default(), Visibility::default(), ChildOf(e))).id();
        let mut mm = Model::new();
        let d = mm.part(None, Shape::Cyl(1.3, 1.45, 0.12, 12), 0x3a2a1a, Vec3::new(0.0, 0.02, 0.0)); mm.scl(d, 1.0, 1.0, 0.8);
        for j in 0..5 { let a = j as f32 * 1.3; let b = mm.part(None, Shape::Sphere(0.32, 6, 4), 0x4a3320, Vec3::new(a.cos() * 0.7, 0.08, a.sin() * 0.5)); mm.scl(b, 1.0, 0.45, 1.0); }
        mm.partf(None, Shape::Cyl(0.6, 0.6, 0.02, 10), 0x6a5a48, 0, 3, Vec3::new(0.2, 0.09, -0.1));
        spawn_model(cmd, kit, meshes, mats, vis, &mm, false);
        cmd.entity(e).insert((MudPatch { left: MUD_MAX, t: 0.0, vis }, Interact { kind: IKind::Mud(made), pos: p + Vec3::Y * 0.3, max_d: 3.2, extra: 1.0, prompt: String::new() }));
        placed.push((p, 1.5));
        made += 1;
    }
    labels(&serde_json::Value::Array(lb.list));
}

/// mud patches fill back in over time; the prompt and the heap follow what's left
fn mud_patches(time: Res<Time>, mut q: Query<(&mut MudPatch, &mut Interact)>, mut tf: Query<&mut Transform>) {
    for (mut m, mut it) in &mut q {
        if m.left < MUD_MAX { m.t += time.delta_secs(); if m.t > 15.0 { m.t = 0.0; m.left += 1; } }
        it.prompt = if m.left > 0 { format!("<kbd>@grab</kbd>Dig mud<small>{} clump{} left · empty paws</small>", m.left, if m.left == 1 { "" } else { "s" }) }
            else { "Dug out<small>it fills back in slowly</small>".into() };
        if let Ok(mut t) = tf.get_mut(m.vis) { let k = 0.35 + 0.65 * m.left as f32 / MUD_MAX as f32; t.scale = Vec3::new(1.0, k, 1.0); }
    }
}

// ---------------------------------------------------------------- NPC speech
fn say_n(n: &NpcC, html: &str, ms: u32) { say(n.id, n.name, n.head, html, ms); }

fn pick<'a>(v: &'a [&'a str]) -> &'a str { v[((rnd() * v.len() as f32) as usize).min(v.len() - 1)] }

fn talk(n: &mut NpcC, prog: &mut Prog, dam: &Dam, spn: &mut Spawner, now: f32, pp: Vec3) {
    if n.otter { say_n(n, OTTER.greet[n.line % OTTER.greet.len()], 4200); n.line += 1; return; }
    prog.quest.talked = true;
    let l = lv(); let q = &l.npc;
    if prog.cleared { say_n(n, q.after[n.line % q.after.len()], 5000); n.line += 1; return; }
    // the quest boss is beaten: hand over the reward
    if prog.quest.beat && !prog.quest.paid {
        prog.quest.paid = true;
        sfx("fanfare", 0.0);
        n.line = 0;
        if let Some(first) = q.gift.first() { say_n(n, first, 3500); }
        n.queue = q.gift.iter().skip(1).enumerate().map(|(k, s)| (if k == 0 { 3.5 } else { 7.7 }, s.to_string(), if k == 0 { 4200 } else { 4500 })).collect();
        let dir = Vec3::new(pp.x - n.mouth.x, 0.0, pp.z - n.mouth.z).normalize_or_zero();
        let out = n.mouth + dir * 1.4 + Vec3::Y * 0.3;
        spn.thing(now, l.gift.0, out, SpawnOpts { name: Some(l.gift.1.to_string()), golden: true, vel: Vec3::new((pp.x - out.x) * 0.5, 4.0, (pp.z - out.z) * 0.5), ..default() });
        toast(&format!("you got the <b>{}</b>!", l.gift.1), true, 4000);
        bba_web::persist::request();
        return;
    }
    if prog.quest.paid {
        say_n(n, pick(&["build the dam higher. all the way across.", "finish the dam. then we'll see what comes.", "keep going. it's looking tall."]), 3500);
        return;
    }
    // the quest boss got away: call it back
    if prog.quest.done {
        if crate::combat::request_raid(crate::combat::RaidKind::Quest) { say_n(n, &format!("here it comes again. the <b>{}</b>!", l.qboss.name), 3500); }
        else { say_n(n, "deal with what's out there first.", 2500); }
        return;
    }
    if let Want::Total(c) = q.want && total_score(dam) >= c as f32 { complete_quest(n, prog, spn, now, pp); return; }
    let pool: &[&str] = if n.line < q.intro.len() { q.intro } else { q.remind };
    let i = if std::ptr::eq(pool, q.intro) { n.line } else { n.line.saturating_sub(q.intro.len()) };
    say_n(n, pool[i % pool.len()], 5000);
    n.line += 1;
}

/// the quest is done: the NPC's thanks stir up the river's mid-tier boss
fn complete_quest(n: &mut NpcC, prog: &mut Prog, _spn: &mut Spawner, _now: f32, _pp: Vec3) {
    let l = lv();
    prog.quest.done = true; prog.quest.talked = true;
    sfx("fanfare", 0.0);
    n.line = 0;
    let lines = l.npc.done;
    if let Some(first) = lines.first() { say_n(n, first, 3500); }
    n.queue = lines.iter().skip(1).enumerate().map(|(k, s)| (if k == 0 { 3.5 } else { 7.7 }, s.to_string(), if k == 0 { 4200 } else { 4500 })).collect();
    crate::combat::request_raid(crate::combat::RaidKind::Quest);
    toast(&format!("quest complete! the <b>{}</b> is coming. beat it, then go back to {}.", l.qboss.name, l.npc.name), false, 6000);
    bba_web::persist::request();
}

// ---------------------------------------------------------------- E on NPCs, stumps, the wheel
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn use_things(mut ev: MessageReader<Use>, mut prog: ResMut<Prog>, dam: Res<Dam>, geo: Res<Geo>, mut sp: Spawner, mut npcs: Query<&mut NpcC>, inter: Query<&Interact>,
    mut wheel: ResMut<WheelSt>, mut bq: Query<&mut Beaver>, mut things: Query<(Entity, &mut Thing, &Transform, &mut Velocity, &mut CollisionGroups)>, mut muds: Query<&mut MudPatch>) {
    let now = geo.time;
    for u in ev.read() {
        let Ok(it) = inter.get(u.target) else { continue; };
        let Ok(mut b) = bq.get_mut(u.by) else { continue; };
        if !b.alive { continue; }
        match it.kind {
            IKind::Npc => if let Ok(mut n) = npcs.get_mut(u.target) { talk(&mut n, &mut prog, &dam, &mut sp, now, b.pos); },
            IKind::Ped(i) => {
                let Some(pr) = shop_price(i, &prog) else { continue; };
                let otter = npcs.iter().find(|n| n.otter);
                if prog.coins < pr as f32 {
                    if let Some(o) = otter { say_n(o, &format!("that's {pr} coins. you have {}. i can count.", fmt(prog.coins)), 2500); }
                    sfx_me("hurt", 0.0);
                    continue;
                }
                prog.coins -= pr as f32;
                sfx("coin", 0.0);
                if let Some((u_i, _, _)) = SHOP[i].up {
                    prog.up[u_i] += 1;
                    if u_i == FUR { b.hp += 30.0; }
                    if let Some(o) = otter { say_n(o, pick(&["pleasure doing business", "no refunds", "looking sharp"]), 2000); }
                    toast(&format!("{} Lv {}", shop_label(i), prog.up[u_i]), false, 1600);
                    continue;
                }
                // more rocks onto the rocks you're holding
                if shop_key(i) == "rock" && let Some(h) = b.held && let Ok((_, mut t, ..)) = things.get_mut(h) && t.key == "rock" {
                    t.worth = (t.worth.max(1.0) + 5.0).min(ROCK_MAX); continue;
                }
                // drop what you hold; the purchase goes straight into your paws
                if let Some(h) = b.held.take() && let Ok((_, mut t, _, mut v, mut cg)) = things.get_mut(h) { let_go(&mut t, &mut cg, &mut v, u.by, now, Some(Vec3::Y)); }
                b.charging = false; b.eat_p = 0.0;
                let e = sp.thing(now, shop_key(i), b.eye() + b.look_dir() * 0.9, SpawnOpts { held_by: Some(u.by), worth: if shop_key(i) == "rock" { 5.0 } else { 0.0 }, ..default() });
                b.held = Some(e);
                if let Some(o) = otter { say_n(o, pick(&["enjoy", "no refunds", "good choice", "pleasure doing business"]), 2000); }
            }
            IKind::Raft => {}
            IKind::Mud(_) => {
                let Ok(mut m) = muds.get_mut(u.target) else { continue; };
                if b.held.is_some() { toast_to(b.id, b.local, "your paws are full. drop what you're holding to dig.", false, 1800); continue; }
                if m.left == 0 { toast_to(b.id, b.local, "this patch is dug out. it fills back in slowly.", false, 1800); continue; }
                m.left -= 1; m.t = 0.0;
                b.charging = false; b.eat_p = 0.0;
                let e = sp.thing(now, "clump", b.eye() + b.look_dir() * 0.9, SpawnOpts { held_by: Some(u.by), ..default() });
                b.held = Some(e);
                bba_juice::burst(it.pos, 0x4a3320, 8, 3.0, 0.12);
                sfx_at("impact", it.pos, 0.4, "body");
            }
            IKind::Wheel => {
                if wheel.spinning > 0.0 { continue; }
                let mut bets = vec![];
                for (e, t, tf, ..) in &things {
                    if t.held_by.is_some() || t.alive { continue; }
                    let p = tf.translation;
                    for (k, pp) in &wheel.pads { if (p.x - pp.x).hypot(p.z - pp.z) < 0.95 && p.y < pp.y + 1.5 { bets.push((e, *k)); } }
                }
                if bets.is_empty() { toast("put something on a pad first. anything you own.", false, 2200); continue; }
                wheel.spinning = 3.0; wheel.bets = bets;
                sfx("squeak", 0.0);
                toast("the wheel spins...", false, 2500);
            }
        }
    }
}

// ---------------------------------------------------------------- cheek pouches (keys 1-5)
#[allow(clippy::type_complexity)]
fn pockets(mut ev: MessageReader<PocketKey>, prog: Res<Prog>, geo: Res<Geo>, mut sp: Spawner, mut bq: Query<&mut Beaver>, things: Query<&Thing>) {
    for k in ev.read() {
        let Ok(mut b) = bq.get_mut(k.by) else { continue; };
        if !b.alive { continue; }
        let n = prog.pockets();
        if k.i >= n { toast_to(b.id, b.local, &format!("you only have {n} cheek pouches. the otter sells bigger cheeks."), false, 1800); continue; }
        if b.pockets.len() < n { b.pockets.resize(n, None); }
        let cur = b.pockets[k.i].clone();
        let held = b.held.and_then(|h| things.get(h).ok().map(|t| (h, fits_pouch(t), t.alive, Stash::of(t))));
        let spawn_held = |sp: &mut Spawner, b: &Beaver, s: &Stash| sp.thing(geo.time, s.key, b.eye() + b.look_dir() * 0.9, s.opts(Some(k.by)));
        match (held, cur) {
            (Some((h, fits, alive, st)), cur) => {
                if !fits { toast_to(b.id, b.local, if alive { "it won't stay in your cheeks. bonk it first." } else { "too big for your cheeks." }, false, 1600); continue; }
                sp.cmd.entity(h).despawn();
                b.held = None; b.charging = false; b.eating = false; b.eat_p = 0.0;
                if let Some(c) = cur { let e = spawn_held(&mut sp, &b, &c); b.held = Some(e); }
                b.pockets[k.i] = Some(st);
                sfx_at("pick", b.pos, 0.0, "");
            }
            (None, Some(c)) => { let e = spawn_held(&mut sp, &b, &c); b.held = Some(e); b.pockets[k.i] = None; sfx_at("pick", b.pos, 0.0, ""); }
            (None, None) => {}
        }
    }
}

// ---------------------------------------------------------------- slaps: bushes drop berries, gulls get swatted
#[allow(clippy::type_complexity)]
fn slaps(mut ev: MessageReader<Slap>, geo: Res<Geo>, mut prog: ResMut<Prog>, mut sp: Spawner, mut bushes: Query<&mut Bush>, mut vis: Query<&mut Visibility>,
    mut gulls: Query<(Entity, &mut Gull)>, mut carried: Query<&mut Velocity, With<Thing>>) {
    for s in ev.read() {
        for mut b in &mut bushes {
            if !b.ready || d2(b.pos, s.pos) > 2.4 { continue; }
            b.ready = false; b.t = 30.0;
            if let Ok(mut v) = vis.get_mut(b.berries) { *v = Visibility::Hidden; }
            for i in 0..2 { sp.thing(geo.time, "berries", b.pos + Vec3::new(rand(-0.5, 0.5), 1.4 + i as f32 * 0.3, rand(-0.5, 0.5)), SpawnOpts { vel: Vec3::new(rand(-2.0, 2.0), 4.0, rand(-2.0, 2.0)), ..default() }); }
            sfx_at("impact", b.pos, 0.3, "wood");
        }
        for (e, mut g) in &mut gulls { if g.pos.distance(s.pos) < 3.0 { hit_gull(e, &mut g, &mut sp.cmd, &mut prog, &mut carried); } }
    }
}

fn hit_gull(e: Entity, g: &mut Gull, cmd: &mut Commands, prog: &mut Prog, carried: &mut Query<&mut Velocity, With<Thing>>) {
    if let Some(c) = g.carry.take() && let Ok(mut v) = carried.get_mut(c) { v.linear = Vec3::new(0.0, -2.0, 0.0); toast("got it back!", false, 1500); }
    g.target = None;
    sfx_at("squeak", g.pos, 0.0, "");
    float_text(g.pos, "GULL DOWN", "#ffd25a", 22.0);
    prog.coins += 15.0;
    cmd.entity(e).despawn();
}

// ---------------------------------------------------------------- per-thing: selling, quest items, cooking, drip shimmer, bottles, crates
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn feed_cook(time: Res<Time>, geo: Res<Geo>, mut prog: ResMut<Prog>, mut sp: Spawner, mut npcs: Query<&mut NpcC>,
    mut q: Query<(Entity, &mut Thing, &Transform, &mut Velocity)>, bq: Query<&Beaver>, tossed: Query<Entity, With<Tossed>>) {
    let dt = time.delta_secs(); let now = geo.time; let li = loc_idx();
    for e in &tossed { if let Ok((_, mut t, ..)) = q.get_mut(e) { t.released_t = now; t.thrown_t = now; } sp.cmd.entity(e).remove::<Tossed>(); }
    let fire = at(SPOTS.fire);
    for (e, mut t, tf, mut v) in &mut q {
        let p = tf.translation;
        // drip things shimmer through the rainbow
        if t.drip {
            let c: LinearRgba = Color::hsl(((now * 0.4 + t.nid as f32 * 0.37) % 1.0) * 360.0, 0.9, 0.5).into();
            for m in &t.rig.mats { if let Some(mut mm) = sp.mats.get_mut(m) { mm.emissive = c * 1.2; } }
        }
        // cooking over the campfire
        if t.d.food > 0.0 && (p.x - fire.x).hypot(p.z - fire.z) < 1.3 && p.y < fire.y + 2.6 {
            let before = t.cook; t.cook += dt * 0.14;
            if t.orig.is_empty() { let o: Vec<Color> = t.rig.mats.iter().filter_map(|m| sp.mats.get(m).map(|mm| mm.base_color)).collect(); t.orig = o; }
            let (k1, k2) = (clamp(t.cook / 0.7, 0.0, 1.0) * 0.45, clamp((t.cook - 1.5) / 0.5, 0.0, 1.0) * 0.8);
            for (m, o) in t.rig.mats.iter().zip(t.orig.iter()) {
                if let Some(mut mm) = sp.mats.get_mut(m) { mm.base_color = o.mix(&hex(0x7a4a22), k1).mix(&hex(0x1a1410), k2); }
            }
            if before < 0.7 && t.cook >= 0.7 { float_text(p + Vec3::Y * 0.6, "COOKED", "#ffd25a", 20.0); sfx("coin", 0.0); }
            if before < 1.5 && t.cook >= 1.5 { float_text(p + Vec3::Y * 0.6, "burnt...", "#aaaaaa", 18.0); }
        }
        // the first time you pick up a bottle you read the note
        if t.key == "bottle" && !t.noted && let Some(h) = t.held_by && bq.get(h).map(|b| b.local).unwrap_or(false) {
            t.noted = true; toast(BOTTLE_NOTES[((rnd() * 5.0) as usize).min(4)], false, 3500);
        }
        // smashed crates spill loot
        if t.broke {
            sfx_at("thud", p, 0.0, "");
            let n = 2 + usize::from(rnd() < 0.4);
            for i in 0..n {
                let key = pick(&["berries", "pouch", "bottle", "mud", "berries", "pouch"]);
                let key: &'static str = sp_key(key);
                sp.thing(now, key, p + Vec3::new(rand(-0.4, 0.4), 0.5 + i as f32 * 0.4, rand(-0.4, 0.4)),
                    SpawnOpts { vel: Vec3::new(rand(-2.0, 2.0), 3.0, rand(-2.0, 2.0)), worth: (rand(20.0, 60.0) * MULT[li]).round(), ..default() });
            }
            sp.cmd.entity(e).despawn();
            continue;
        }
        // thrown (or dropped) at a mouth: the otter buys it, the quest NPC takes what it asked for
        if t.held_by.is_some() || now - t.released_t > 4.0 { continue; }
        let Some(mut n) = npcs.iter_mut().find(|n| p.distance(n.mouth) < 1.5 + t.r) else { continue; };
        let tb = t.thrown_by.or(t.last_holder).and_then(|e| bq.get(e).ok()).map(|b| b.pos).unwrap_or(n.mouth + Vec3::new(0.0, 0.0, 3.0));
        let bounce = |v: &mut Velocity, t: &mut Thing| { v.linear = Vec3::new((tb.x - p.x) * 0.6, 6.0, (tb.z - p.z) * 0.6); t.released_t = -99.0; };
        if n.otter {
            if t.alive { say_n(&n, pick(OTTER.alive), 3000); bounce(&mut v, &mut t); continue; }
            if matches!(t.d.k, Kind::Lure | Kind::Ritual | Kind::Corpse) { say_n(&n, "i'm not eating that. that's important.", 3000); bounce(&mut v, &mut t); continue; }
            let w = thing_worth(&t);
            prog.coins += w; prog.sold += 1;
            say_n(&n, if w > 300.0 * MULT[li] { pick(OTTER.big) } else { pick(OTTER.yum) }, 2200);
            float_text(n.head, &format!("+{} coins", fmt(w)), "#ffd25a", 26.0);
            sfx("coin", 0.0); sfx("eat", 0.0);
            sp.cmd.entity(e).despawn();
            continue;
        }
        let want = &lv().npc.want;
        let ok = !prog.quest.done && match *want { Want::Item(k, _) => t.key == k && !t.alive, Want::Drip(_) => t.drip && !t.alive && matches!(t.d.k, Kind::Fish | Kind::Critter), Want::Total(_) => false };
        if t.alive { say_n(&n, "it's still alive. please bonk it first.", 3000); bounce(&mut v, &mut t); continue; }
        if !ok { say_n(&n, pick(&["that's not what i asked for.", "no thank you.", "why would you throw that at me."]), 3000); bounce(&mut v, &mut t); continue; }
        let count = match *want { Want::Item(_, c) | Want::Drip(c) | Want::Total(c) => c };
        prog.quest.prog += 1; prog.quest.talked = true;
        sfx("eat", 0.0);
        sp.cmd.entity(e).despawn();
        say_n(&n, &format!("{} <b>({}/{})</b>", pick(&["mmm, thanks", "yum yum yum", "good one", "that one was perfect"]), prog.quest.prog, count), 4200);
        if prog.quest.prog >= count { complete_quest(&mut n, &mut prog, &mut sp, now, tb); }
    }
}
/// the &'static species key for a key string (so spawned things can borrow it forever)
fn sp_key(k: &str) -> &'static str { sp(k).key }

// ---------------------------------------------------------------- NPCs: queued lines, idle bob, the otter says hi
fn npc_update(time: Res<Time>, geo: Res<Geo>, mut npcs: Query<&mut NpcC>, mut tfs: Query<&mut Transform>, bq: Query<&Beaver>) {
    let dt = time.delta_secs();
    for mut n in &mut npcs {
        let mut due = vec![];
        for q in n.queue.iter_mut() { q.0 -= dt; if q.0 <= 0.0 { due.push((q.1.clone(), q.2)); } }
        n.queue.retain(|q| q.0 > 0.0);
        for (html, ms) in due { say_n(&n, &html, ms); }
        if n.otter && !n.greeted && bq.iter().any(|b| b.local && b.alive && d2(b.pos, n.mouth) < 7.0) {
            n.greeted = true; say_n(&n, OTTER.greet[0], 4200); n.line = 1;
        }
        if let Ok(mut tf) = tfs.get_mut(n.model) { let k = (geo.time * 2.0 + n.id as f32).sin() * 0.025; tf.scale = Vec3::new(1.0 - k * 0.5, 1.0 + k, 1.0 - k * 0.5); }
    }
}

// ---------------------------------------------------------------- Lily Luck
fn wheel_update(time: Res<Time>, mut wheel: ResMut<WheelSt>, mut tfs: Query<&mut Transform, Without<Thing>>, mut q: Query<(&mut Thing, &Transform)>, mut cmd: Commands) {
    if wheel.spinning <= 0.0 { return; }
    let dt = time.delta_secs();
    wheel.spinning -= dt;
    let k = wheel.spinning / 3.0 + 0.1;
    wheel.ang += dt * 12.0 * k;
    if let Some(d) = wheel.disc && let Ok(mut tf) = tfs.get_mut(d) { tf.rotation = Quat::from_rotation_x(PI / 2.0 - 0.4) * Quat::from_rotation_y(wheel.ang); }
    wheel.tick -= dt * 12.0 * k;
    if wheel.tick <= 0.0 { wheel.tick = 0.5; sfx_at("tick", wheel.pos, 0.0, ""); }
    if wheel.spinning > 0.0 { return; }
    let r = rnd();
    let res = if r < 1.0 / 37.0 { 2 } else if r < 19.0 / 37.0 { 0 } else { 1 };
    toast(&format!("<b>{}</b>!", PAD_NAMES[res].to_uppercase()), true, 2200);
    let bets = std::mem::take(&mut wheel.bets);
    for (e, pad) in bets {
        let Ok((mut t, tf)) = q.get_mut(e) else { continue; };
        let p = tf.translation;
        if pad == res {
            let m = if res == 2 { 20.0 } else { 2.0 };
            t.mult *= m;
            float_text(p + Vec3::Y, &format!("×{m}"), "#ffd25a", 26.0);
            sfx("fanfare", 0.0);
        } else {
            float_text(p + Vec3::Y * 0.6, "gone", "#aaaaaa", 16.0);
            cmd.entity(e).despawn();
        }
    }
}

fn bushes(time: Res<Time>, mut q: Query<&mut Bush>, mut vis: Query<&mut Visibility>) {
    for mut b in &mut q {
        if b.ready { continue; }
        b.t -= time.delta_secs();
        if b.t <= 0.0 { b.ready = true; if let Ok(mut v) = vis.get_mut(b.berries) { *v = Visibility::Inherited; } }
    }
}

// ---------------------------------------------------------------- gulls
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn gulls(time: Res<Time>, geo: Res<Geo>, mut gt: ResMut<GullT>, mut prog: ResMut<Prog>, mut cmd: Commands, mut kit: ResMut<Kit>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>,
    mut gq: Query<(Entity, &mut Gull, &mut Transform), Without<Thing>>, mut things: Query<(Entity, &Thing, &mut Transform, &mut Velocity), Without<Gull>>,
    bq: Query<&Beaver>, mut wings: Query<&mut Transform, (Without<Gull>, Without<Thing>)>, mut load: MessageReader<LoadLevel>) {
    if load.read().count() > 0 { gt.0 = rand(35.0, 55.0); }
    let dt = time.delta_secs(); let now = geo.time;
    gt.0 -= dt;
    if gt.0 <= 0.0 {
        gt.0 = rand(35.0, 55.0);
        let taken: Vec<Entity> = gq.iter().filter_map(|(_, g, _)| g.target).collect();
        let targets: Vec<(Entity, Vec3)> = things.iter().filter(|(e, t, tf, _)| t.held_by.is_none() && !t.alive && matches!(t.d.k, Kind::Fish | Kind::Critter | Kind::Food)
            && t.in_water == Some(false) && !taken.contains(e) && bq.iter().any(|b| d2(tf.translation, b.pos) < 45.0)).map(|(e, _, tf, _)| (e, tf.translation)).collect();
        if !targets.is_empty() {
            let (te, tp) = targets[((rnd() * targets.len() as f32) as usize).min(targets.len() - 1)];
            let pos = Vec3::new(tp.x + rand(-30.0, 30.0), 25.0, tp.z + rand(-30.0, 30.0));
            let e = cmd.spawn((Transform::from_translation(pos), Visibility::default(), LevelEnt)).id();
            let rig = spawn_model(&mut cmd, &mut kit, &mut meshes, &mut mats, e, &gull_model(), false);
            cmd.entity(e).insert(Gull { dive: true, target: Some(te), carry: None, leave: Vec3::Z, wings: rig.all("wing"), pos });
            sfx_at("squeak", tp, 0.0, "");
            toast("a gull spotted your catch...", false, 2200);
        }
    }
    let mut carried_q: Vec<(Entity, Vec3)> = vec![];
    for (ge, mut g, mut gtf) in &mut gq {
        // anything thrown at a gull knocks it out of the sky
        let carry = g.carry;
        let hit = things.iter().any(|(te, t, tf, _)| Some(te) != carry && t.held_by.is_none() && now - t.thrown_t < 2.0 && tf.translation.distance(g.pos) < 1.0 + t.r);
        if hit {
            if let Some(c) = g.carry.take() && let Ok((_, _, _, mut v)) = things.get_mut(c) { v.linear = Vec3::new(0.0, -2.0, 0.0); toast("got it back!", false, 1500); }
            sfx_at("squeak", g.pos, 0.0, ""); float_text(g.pos, "GULL DOWN", "#ffd25a", 22.0); prog.coins += 15.0;
            cmd.entity(ge).despawn();
            continue;
        }
        let look;
        if g.dive {
            match g.target.and_then(|t| things.get(t).ok()).filter(|(_, t, _, _)| t.held_by.is_none()).map(|(e, t, tf, _)| (e, thing_name(t), tf.translation)) {
                None => { g.dive = false; g.leave = fwd(rand(0.0, 2.0 * PI)); look = g.pos + g.leave; }
                Some((te, name, tp)) => {
                    let tp = tp + Vec3::Y * 0.4; let to = tp - g.pos; let dd = to.length();
                    let step = (18.0 * dt).min(dd);
                    g.pos += to.normalize_or_zero() * step;
                    look = tp;
                    if dd < 0.6 { g.carry = Some(te); g.dive = false; g.leave = fwd(rand(0.0, 2.0 * PI)); toast(&format!("a gull stole your <b>{name}</b>! hit it!"), false, 2600); }
                }
            }
        } else {
            g.pos.y += 5.0 * dt; let l = g.leave; g.pos += l * 9.0 * dt;
            look = g.pos + g.leave;
            if let Some(c) = g.carry { if things.contains(c) { carried_q.push((c, g.pos - Vec3::Y * 0.5)); } else { g.carry = None; } }
            if g.pos.y > 40.0 { if let Some(c) = g.carry { cmd.entity(c).despawn(); } cmd.entity(ge).despawn(); continue; }
        }
        gtf.translation = g.pos;
        let d = look - g.pos;
        if d.xz().length() > 0.01 { gtf.rotation = Quat::from_rotation_y(d.x.atan2(d.z)); }
        for (k, w) in g.wings.iter().enumerate() { if let Ok(mut wt) = wings.get_mut(*w) { wt.rotation = Quat::from_rotation_z((now * 14.0).sin() * 0.6 * if k == 0 { 1.0 } else { -1.0 }); } }
    }
    for (c, p) in carried_q { if let Ok((_, _, mut tf, mut v)) = things.get_mut(c) { tf.translation = p; v.linear = Vec3::ZERO; v.angular = Vec3::ZERO; } }
}

// ---------------------------------------------------------------- stump prices and prompts
fn pedestal_labels(prog: Res<Prog>, mut q: Query<(&mut Pedestal, &mut Interact)>) {
    for (mut p, mut it) in &mut q {
        let pr = shop_price(p.i, &prog);
        let txt = pr.map(|x| format!("{x} coins")).unwrap_or_else(|| "MAXED".into());
        if txt != p.last { label(p.label, &txt); p.last = txt; }
        let lvl = SHOP[p.i].up.map(|(u, _, _)| format!(" (Lv {})", prog.up[u])).unwrap_or_default();
        it.prompt = match pr {
            None => format!("{} · maxed", shop_label(p.i)),
            Some(x) => format!("<kbd>@grab</kbd>Buy {} · {} coins{}<small>{}{}</small>", shop_label(p.i), x, lvl, shop_sub(p.i),
                if prog.coins < x as f32 { format!("{}you have {}", if shop_sub(p.i).is_empty() { "" } else { " · " }, fmt(prog.coins)) } else { String::new() }),
        };
    }
}

// ---------------------------------------------------------------- flames flicker, shop items turn
fn idle_anim(time: Res<Time>, geo: Res<Geo>, mut fl: Query<(&Flame, &mut Transform), Without<Spin>>, mut sp: Query<(&Spin, &mut Transform), Without<Flame>>, mut lights: Query<&mut PointLight, With<FireLight>>) {
    let t = geo.time;
    for (f, mut tf) in &mut fl { let k = (t * 9.0 + f.0).sin() * 0.08 + (t * 23.0 + f.0 * 2.0).sin() * 0.05; tf.scale = Vec3::new(1.0 - k * 0.5, 1.0 + k, 1.0 - k * 0.5); }
    for (s, mut tf) in &mut sp { tf.rotate_y(s.0 * time.delta_secs()); }
    for mut l in &mut lights { l.intensity = 90_000.0 * (0.85 + (t * 11.0).sin() * 0.08 + (t * 27.0).sin() * 0.06); }
}
