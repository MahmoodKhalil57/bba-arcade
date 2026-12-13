//! Game data: species, weapons, rivers, enemies. Same numbers as the JS build.
use bevy::prelude::Vec3;
use std::f32::consts::PI;

pub const BED: f32 = -1.8;
pub const BASE_WATER: f32 = -1.0;
pub const DAM_HALF: f32 = 10.4;
pub const TSIZE: f32 = 210.0;
pub const TSEG: usize = 120;
pub const MULT: [f32; 5] = [1.0, 2.0, 3.5, 6.0, 10.0];

pub struct Spots { pub otter: Vec3, pub npc: Vec3, pub ritual: Vec3, pub spawn: Vec3, pub lodge: Vec3, pub fire: Vec3, pub wheel: Vec3, pub raft: Vec3 }
pub const SPOTS: Spots = Spots {
    otter: Vec3::new(17.0, 0.0, 7.0), npc: Vec3::new(-17.0, 0.0, 9.0), ritual: Vec3::new(18.0, 0.0, -10.0), spawn: Vec3::new(-15.0, 0.0, -2.0),
    lodge: Vec3::new(-5.0, 0.0, -16.0), fire: Vec3::new(-13.0, 0.0, 4.0), wheel: Vec3::new(27.0, 0.0, 21.0), raft: Vec3::new(-9.5, 0.0, -9.0),
};
pub const FLAT: [Vec3; 6] = [SPOTS.otter, SPOTS.npc, SPOTS.ritual, SPOTS.spawn, SPOTS.fire, SPOTS.wheel];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Wood, Fish, Critter, Loot, Food, Lure, Ritual, Weapon, Bomb, Trophy, Corpse, Build }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Beh { None, Crab, Hop, Run, Bite }

#[derive(Clone, Copy)]
pub struct Sp {
    pub key: &'static str, pub n: &'static str, pub k: Kind,
    pub w: f32, pub rating: f32, pub c: u32, pub ring: u32, pub hard: f32, pub glow: u32,
    pub hp: f32, pub food: f32, pub heal: f32, pub belly: u32, pub len: f32,
    pub bite: f32, pub zap: f32, pub thin: bool, pub slip: f32, pub stripes: bool, pub whisk: bool, pub hunt: bool,
    pub beh: Beh, pub dmg: f32, pub r: f32, pub big: bool, pub bx: [f32; 3], pub crate_: bool,
}
const D: Sp = Sp { key: "", n: "", k: Kind::Loot, w: 0.0, rating: 0.0, c: 0xffffff, ring: 0, hard: 1.0, glow: 0, hp: 0.0, food: 0.0, heal: 0.0, belly: 0, len: 0.0,
    bite: 0.0, zap: 0.0, thin: false, slip: 1.0, stripes: false, whisk: false, hunt: false, beh: Beh::None, dmg: 0.0, r: 0.0, big: false, bx: [0.0; 3], crate_: false };
const fn wood(key: &'static str, n: &'static str, w: f32, rating: f32, c: u32, ring: u32, hard: f32, glow: u32) -> Sp { Sp { key, n, k: Kind::Wood, w, rating, c, ring, hard, glow, ..D } }
#[allow(clippy::too_many_arguments)]
const fn fish(key: &'static str, n: &'static str, w: f32, hp: f32, food: f32, heal: f32, c: u32, belly: u32, len: f32) -> Sp { Sp { key, n, k: Kind::Fish, w, hp, food, heal, c, belly, len, ..D } }
#[allow(clippy::too_many_arguments)]
const fn critter(key: &'static str, n: &'static str, beh: Beh, w: f32, hp: f32, dmg: f32, food: f32, heal: f32, c: u32, r: f32) -> Sp { Sp { key, n, k: Kind::Critter, beh, w, hp, dmg, food, heal, c, r, ..D } }
const fn item(key: &'static str, n: &'static str, k: Kind, w: f32, r: f32, c: u32) -> Sp { Sp { key, n, k, w, r, c, ..D } }
const fn boxed(key: &'static str, n: &'static str, k: Kind, w: f32, bx: [f32; 3], c: u32) -> Sp { Sp { key, n, k, w, bx, c, ..D } }

pub static SP: &[Sp] = &[
    wood("pine", "Pine Log", 4.0, 12.0, 0x8a5a33, 0xe0b77a, 1.4, 0),
    wood("birch", "Birch Log", 3.0, 10.0, 0xe9e4d6, 0xf1dfb6, 1.1, 0),
    wood("oak", "Oak Log", 8.0, 25.0, 0x5c3b1f, 0xc89a62, 2.3, 0),
    wood("fir", "Fir Log", 6.0, 22.0, 0x6e4728, 0xd8ae74, 1.6, 0),
    wood("cedar", "Cedar Log", 10.0, 38.0, 0x9c4f2c, 0xe5a36e, 2.3, 0),
    wood("acacia", "Acacia Log", 11.0, 40.0, 0x8e6b45, 0xe0c08a, 1.9, 0),
    wood("baobab", "Baobab Log", 25.0, 95.0, 0xa8957c, 0xe8d8b8, 3.6, 0),
    wood("maple", "Maple Log", 16.0, 60.0, 0x6a3b22, 0xe6b07a, 2.3, 0),
    wood("ironwood", "Ironwood Log", 30.0, 120.0, 0x45464c, 0x9a9aa4, 3.8, 0),
    wood("crystal", "Crystal Wood", 28.0, 110.0, 0x4b3a7a, 0xb59cff, 2.7, 0x7a55ff),
    wood("void", "Voidwood", 55.0, 220.0, 0x1f1638, 0x5ff5dc, 4.2, 0x2fe0c0),
    fish("trout", "Trout", 12.0, 16.0, 25.0, 5.0, 0x8fa66a, 0xf0dcc0, 0.6),
    Sp { stripes: true, ..fish("perch", "Perch", 8.0, 12.0, 20.0, 4.0, 0xa8a040, 0xf0e0a0, 0.5) },
    Sp { bite: 8.0, thin: true, ..fish("pike", "Pike", 22.0, 28.0, 30.0, 6.0, 0x5f7a3a, 0xdfe8c0, 0.95) },
    fish("salmon", "Salmon", 24.0, 24.0, 35.0, 8.0, 0xd8806a, 0xf6e0d0, 0.8),
    Sp { zap: 6.0, thin: true, slip: 2.0, ..fish("eel", "Eel", 28.0, 22.0, 30.0, 5.0, 0x3a3a26, 0x8a8a5a, 1.1) },
    Sp { whisk: true, ..fish("catfish", "Catfish", 32.0, 40.0, 45.0, 10.0, 0x6a5a4a, 0xc0b0a0, 0.95) },
    Sp { bite: 10.0, hunt: true, ..fish("piranha", "Piranha", 30.0, 20.0, 25.0, 5.0, 0x8a8a9a, 0xd04030, 0.55) },
    Sp { bite: 12.0, stripes: true, hunt: true, ..fish("tigerfish", "Tigerfish", 48.0, 35.0, 40.0, 8.0, 0xd8c060, 0xf0f0e0, 0.85) },
    fish("bass", "Bass", 35.0, 30.0, 40.0, 8.0, 0x4a6a3a, 0xe0e0b0, 0.8),
    Sp { glow: 0x2ab0e0, ..fish("glowfish", "Glowfish", 70.0, 30.0, 40.0, 10.0, 0x55e0ff, 0xc0f8ff, 0.7) },
    fish("blobfish", "Blobfish", 90.0, 40.0, 50.0, 10.0, 0xe8a0b0, 0xf8d0d8, 0.7),
    Sp { glow: 0x9a5aff, bite: 12.0, hunt: true, ..fish("voidfish", "Voidfish", 120.0, 50.0, 50.0, 12.0, 0x2a1a4a, 0x6a4aaa, 1.0) },
    critter("crayfish", "Crayfish", Beh::Crab, 16.0, 18.0, 5.0, 20.0, 4.0, 0xc0392b, 0.32),
    critter("frog", "Frog", Beh::Hop, 10.0, 10.0, 0.0, 12.0, 3.0, 0x4caf50, 0.28),
    critter("muskrat", "Muskrat", Beh::Run, 26.0, 25.0, 0.0, 30.0, 6.0, 0x6b4a2a, 0.35),
    critter("snapper", "Snapping Turtle", Beh::Bite, 45.0, 70.0, 14.0, 40.0, 10.0, 0x4a5a2a, 0.55),
    Sp { big: true, ..critter("croc", "Crocodile", Beh::Bite, 150.0, 180.0, 22.0, 80.0, 30.0, 0x3f6a3a, 0.6) },
    Sp { glow: 0x7a3aff, ..critter("slug", "Space Slug", Beh::Bite, 160.0, 120.0, 18.0, 30.0, 10.0, 0x9a5aff, 0.5) },
    item("boot", "Soggy Boot", Kind::Loot, 2.0, 0.28, 0x5a3a22),
    item("bottle", "Message in a Bottle", Kind::Loot, 45.0, 0.25, 0x5aa06a),
    Sp { crate_: true, ..boxed("crate", "Floating Crate", Kind::Loot, 5.0, [0.45, 0.45, 0.45], 0xa07a4a) },
    // dam material: twigs (from chewed logs, or the river) and mud (dug from the banks)
    boxed("twigs", "Twig Bundle", Kind::Build, 1.0, [0.5, 0.16, 0.16], 0x8a5a33),
    item("clump", "Mud Clump", Kind::Build, 0.0, 0.26, 0x4a3320),
    item("pouch", "Coin Pouch", Kind::Loot, 30.0, 0.25, 0xb08a5a),
    item("duck", "Rubber Duck", Kind::Loot, 5.0, 0.3, 0xffd23a),
    boxed("chainsaw", "Chainsaw", Kind::Loot, 35.0, [0.25, 0.25, 0.6], 0xff7a1a),
    item("probe", "Probe Part", Kind::Loot, 80.0, 0.3, 0x9aa3ad),
    boxed("pelt", "Wolf Pelt", Kind::Loot, 25.0, [0.5, 0.08, 0.4], 0x80838b),
    boxed("cpelt", "Coyote Pelt", Kind::Loot, 40.0, [0.5, 0.08, 0.4], 0xb68e5c),
    item("claw", "Wolverine Claw", Kind::Loot, 120.0, 0.25, 0xeeeeee),
    item("grin", "Hyena Grin", Kind::Loot, 60.0, 0.25, 0xf8f8f0),
    boxed("beard", "Lumberjack Beard", Kind::Loot, 90.0, [0.3, 0.2, 0.1], 0x6b3a1a),
    item("tags", "Dog Tags", Kind::Loot, 70.0, 0.2, 0xc0c4c8),
    Sp { food: 25.0, heal: 10.0, ..item("berries", "Berries", Kind::Food, 4.0, 0.25, 0xd02a3a) },
    Sp { food: 60.0, heal: 40.0, ..item("meat", "Boss Meat", Kind::Food, 20.0, 0.35, 0xd87a7a) },
    item("bone", "Squeaky Bone", Kind::Lure, 0.0, 0.25, 0xf0ead8),
    item("sock", "Stinky Sock", Kind::Lure, 0.0, 0.25, 0x9ab04a),
    boxed("joke", "Joke Book", Kind::Lure, 0.0, [0.25, 0.06, 0.32], 0xd04a3a),
    item("coffee", "Free Coffee", Kind::Lure, 0.0, 0.22, 0xffffff),
    item("antenna", "Radio Antenna", Kind::Lure, 0.0, 0.22, 0x9aa3ad),
    boxed("harmonica", "Harmonica", Kind::Ritual, 0.0, [0.3, 0.08, 0.1], 0xc0c4c8),
    item("honey", "Honey Jar", Kind::Ritual, 0.0, 0.28, 0xffb627),
    boxed("brush", "Hairbrush", Kind::Ritual, 0.0, [0.1, 0.06, 0.4], 0xd04a8a),
    item("flag", "Tiny Flag", Kind::Ritual, 0.0, 0.25, 0xff4040),
    item("tinfoil", "Tinfoil Hat", Kind::Ritual, 0.0, 0.3, 0xd8dce0),
    // weapons, weakest to most absurd
    item("rock", "Rocks", Kind::Weapon, 1.0, 0.2, 0x8a8478),
    boxed("stick", "Long Stick", Kind::Weapon, 0.0, [0.05, 0.05, 1.2], 0x7a5230),
    item("flail", "Spiked Flail", Kind::Weapon, 0.0, 0.3, 0x6a6a72),
    item("sling", "Pinecone Slingshot", Kind::Weapon, 0.0, 0.25, 0x7a5230),
    boxed("gun", "Old Pistol", Kind::Weapon, 0.0, [0.07, 0.14, 0.3], 0x3a3a40),
    boxed("ak", "AK-47", Kind::Weapon, 0.0, [0.07, 0.14, 0.55], 0x4a3a2a),
    boxed("bazooka", "Bazooka", Kind::Weapon, 0.0, [0.15, 0.15, 0.75], 0x4a6a3a),
    boxed("laser", "Plasma Laser", Kind::Weapon, 0.0, [0.1, 0.12, 0.5], 0xd8dce0),
    boxed("spear", "Thorn Spear", Kind::Weapon, 0.0, [0.06, 0.06, 1.3], 0x8a6a3a),
    item("cannon", "Floodgate Cannon", Kind::Weapon, 0.0, 0.35, 0x3a6ea5),
    item("mud", "Clay Bomb", Kind::Bomb, 0.0, 0.28, 0x5a3b1e),
    item("trophy", "Trophy", Kind::Trophy, 0.0, 0.4, 0xffd25a),
    item("corpse", "Your Body", Kind::Corpse, 0.0, 0.45, 0x8b5a2b),
];
pub fn sp(key: &str) -> &'static Sp { SP.iter().find(|s| s.key == key).unwrap_or_else(|| panic!("unknown species {key}")) }
pub fn sp_idx(key: &str) -> u16 { SP.iter().position(|s| s.key == key).unwrap_or_else(|| panic!("unknown species {key}")) as u16 }

/// melee weapons hit everything within `range` inside `arc` of where you face (arc PI = all around you);
/// the rest fire projectiles (`aoe` > 0 explodes on impact) or, with `beam`, an instant laser that goes through everything
pub struct Weap { pub dmg: f32, pub cd: f32, pub speed: f32, pub grav: f32, pub size: f32, pub color: u32, pub auto: bool, pub range: f32, pub arc: f32, pub melee: bool, pub push: f32,
    pub aoe: f32, pub beam: bool }
const W: Weap = Weap { dmg: 0.0, cd: 0.5, speed: 0.0, grav: 0.0, size: 0.12, color: 0xffffff, auto: false, range: 0.0, arc: 0.0, melee: false, push: 1.0, aoe: 0.0, beam: false };
pub fn weap(key: &str) -> Option<Weap> {
    match key {
        // rocks are thrown one at a time (they're real rocks: pick them back up)
        "rock" => Some(Weap { dmg: 0.0, cd: 0.4, speed: 19.0, ..W }),
        "stick" => Some(Weap { dmg: 24.0, cd: 0.5, range: 2.8, arc: PI, melee: true, ..W }),
        "spear" => Some(Weap { dmg: 65.0, cd: 0.6, range: 3.8, arc: 0.6, melee: true, ..W }),
        "flail" => Some(Weap { dmg: 80.0, cd: 0.9, range: 4.3, arc: PI, melee: true, push: 2.0, ..W }),
        "sling" => Some(Weap { dmg: 40.0, cd: 0.35, speed: 48.0, grav: 5.0, size: 0.12, color: 0x6b4a2a, push: 1.5, ..W }),
        "gun" => Some(Weap { dmg: 75.0, cd: 0.4, speed: 90.0, size: 0.07, color: 0xffe066, push: 2.0, ..W }),
        "ak" => Some(Weap { dmg: 24.0, cd: 0.1, speed: 90.0, size: 0.06, color: 0xffe066, auto: true, push: 1.0, ..W }),
        "bazooka" => Some(Weap { dmg: 320.0, cd: 1.5, speed: 34.0, grav: 3.0, size: 0.22, color: 0x4a6a3a, aoe: 5.0, push: 4.0, ..W }),
        "laser" => Some(Weap { dmg: 17.0, cd: 0.05, range: 80.0, color: 0xff3df0, auto: true, beam: true, ..W }),
        "cannon" => Some(Weap { dmg: 26.0, cd: 0.1, speed: 60.0, size: 0.16, color: 0x7fd4ff, auto: true, push: 4.0, ..W }),
        _ => None,
    }
}

pub const BOTTLE_NOTES: [&str; 5] = ["the note says: 'help, i'm stuck in a bottle factory'", "the note says: 'if found, please do not return'", "the note says: 'the otter owes me 40 coins'", "the note says: 'day 400. still a fish.'", "the note says: 'beavers are overrated' (rude)"];

pub enum Want { Item(&'static str, u32), Drip(u32), Total(u32) }
pub struct Npc { pub kind: &'static str, pub name: &'static str, pub want: Want, pub intro: &'static [&'static str], pub remind: &'static [&'static str], pub done: &'static [&'static str], pub gift: &'static [&'static str], pub after: &'static [&'static str] }
pub struct Raid { pub lure: &'static str, pub cost: f32, pub group: &'static [&'static str], pub raid: f32 }
pub struct Boss { pub group: &'static [&'static str], pub raid: f32, pub trophy: &'static str, pub color: u32 }
pub struct Loc {
    pub name: &'static str, pub seed: f32, pub amp: f32, pub sky: u32, pub fog: u32, pub grass: u32, pub grass2: u32, pub sand: u32, pub rock: u32, pub bed: u32, pub water: u32, pub sun: u32, pub sun_i: f32, pub hemi: u32, pub night: bool,
    pub trees: &'static [(&'static str, f32)], pub pond: &'static [(&'static str, f32)], pub drift: [&'static [(&'static str, f32)]; 2],
    pub ritual: &'static str, pub mini: Raid, pub boss: Boss, pub npc: Npc,
    /// how tall (m above the river bed) every column must be to finish the dam; finishing it calls the boss
    pub goal: f32,
    /// who comes for a growing dam
    pub waves: &'static [(&'static str, f32)],
    /// the mid-tier boss the quest stirs up
    pub qboss: QBoss,
    /// the quest-giver's reward once that boss is down: (weapon, its special name)
    pub gift: (&'static str, &'static str),
}
pub struct QBoss { pub name: &'static str, pub group: &'static [&'static str], pub hp_mul: f32 }

pub static LOCS: [Loc; 5] = [
    Loc { name: "Pine Creek", seed: 3.0, amp: 2.4, sky: 0x6fb6e8, fog: 0xc4e4f2, grass: 0x5f9e3e, grass2: 0x83b552, sand: 0xd2bf8c, rock: 0x80827a, bed: 0x6d6a52, water: 0x2f86b5, sun: 0xfff0d0, sun_i: 2.6, hemi: 0xdfefff, night: false,
        trees: &[("pine", 5.0), ("birch", 4.0), ("oak", 1.6)],
        pond: &[("trout", 5.0), ("perch", 4.0), ("pike", 1.5)],
        drift: [&[("birch", 4.0), ("pine", 3.0), ("crayfish", 3.0), ("frog", 2.0), ("boot", 1.0), ("bottle", 0.4)], &[("oak", 2.0), ("muskrat", 2.0), ("snapper", 1.2), ("crate", 1.2), ("pouch", 0.6)]],
        ritual: "Howling Rock", mini: Raid { lure: "bone", cost: 30.0, group: &["coyote"], raid: 150.0 }, boss: Boss { group: &["alpha", "wolf", "wolf", "wolf"], raid: 240.0, trophy: "Wolf Pelt Banner", color: 0x9fb3ff },
        npc: Npc { kind: "turtle", name: "Old Turtle", want: Want::Item("pike", 3),
            intro: &["hrmm. a beaver.", "a pike bit my toe in 1987. i have not forgotten.", "bring me <b>3 pike</b>. throw them at my face. i'll take it from there.", "pike live in your pond. a bigger dam makes a bigger pond."],
            remind: &["still waiting on those <b>pike</b>.", "my toe remembers."],
            done: &["revenge. finally.", "...oh no. all that pike smell woke up the <b>Coyote Chief</b>.", "it's coming for your dam. bonk it. i'll watch from inside my shell."],
            gift: &["the chief is down. you're tougher than you look.", "take my old <b>Shell Flail</b>. swing it and everything around you regrets it.", "now build that dam up. way up. something big lives past Howling Rock."],
            after: &["you beat the wolves. good. my toe feels better.", "take my <b>raft</b> by the pond if you want to go downriver. i'm too slow to use it anyway."] },
        goal: 3.5, waves: &[("wolf", 3.0), ("coyote", 1.0)], qboss: QBoss { name: "Coyote Chief", group: &["coyote", "wolf", "wolf"], hp_mul: 3.0 }, gift: ("flail", "Shell Flail"), },
    Loc { name: "Mountain Rapids", seed: 11.0, amp: 4.6, sky: 0x7aa8cc, fog: 0xbfd2de, grass: 0x557f4a, grass2: 0x6e8f5a, sand: 0xb8ad8e, rock: 0x8a8d90, bed: 0x5a5e5a, water: 0x2c7fa8, sun: 0xfff6e8, sun_i: 2.4, hemi: 0xe6f0ff, night: false,
        trees: &[("fir", 5.0), ("pine", 3.0), ("cedar", 1.6)],
        pond: &[("salmon", 5.0), ("trout", 3.0), ("eel", 1.5), ("catfish", 1.2)],
        drift: [&[("fir", 4.0), ("cedar", 1.5), ("crayfish", 3.0), ("muskrat", 2.0), ("boot", 1.0), ("bottle", 0.5)], &[("snapper", 2.0), ("crate", 1.5), ("pouch", 0.8), ("cedar", 1.5)]],
        ritual: "Honey Stump", mini: Raid { lure: "sock", cost: 80.0, group: &["wolverine"], raid: 150.0 }, boss: Boss { group: &["bear"], raid: 240.0, trophy: "Grizzly Crown", color: 0xffb627 },
        npc: Npc { kind: "heron", name: "Heron", want: Want::Drip(2),
            intro: &["oh. hello. i'm painting the most beautiful fish in the river.", "the shiny ones. the <b>drip</b> ones. bring me <b>2 drip fish</b>.", "about one in ten fish is drip. don't tell the other fish."],
            remind: &["still 2 drip fish, darling.", "the rainbow ones. you'll know."],
            done: &["exquisite. i'll paint them later. after lunch.", "oh dear. the shine attracted the <b>Wolverine Matriarch</b>.", "she's heading for your dam. do something brave. i'll paint it."],
            gift: &["you won! i painted the whole thing. it's mostly red.", "here, my <b>Flintlock</b>. it's an antique. it still goes bang.", "finish the dam and the mountain's real king comes down to see it."],
            after: &["the bear is gone. i painted it. it looks like a potato.", "my <b>raft</b> is by the pond if you want to go downriver."] },
        goal: 4.5, waves: &[("wolf", 3.0), ("wolverine", 1.0)], qboss: QBoss { name: "Wolverine Matriarch", group: &["wolverine", "wolf", "wolf"], hp_mul: 2.5 }, gift: ("gun", "Heron's Flintlock"), },
    Loc { name: "Savanna Delta", seed: 21.0, amp: 1.5, sky: 0xf0c27a, fog: 0xf0d8a8, grass: 0xc8a94f, grass2: 0xa8933f, sand: 0xe2c98f, rock: 0xa07850, bed: 0x7a6a48, water: 0x3b8f99, sun: 0xffe2b0, sun_i: 2.9, hemi: 0xfff0d8, night: false,
        trees: &[("acacia", 5.0), ("baobab", 1.3)],
        pond: &[("piranha", 4.0), ("catfish", 3.0), ("tigerfish", 2.0)],
        drift: [&[("acacia", 4.0), ("frog", 2.0), ("crayfish", 2.0), ("bottle", 0.6), ("boot", 1.0)], &[("croc", 1.4), ("baobab", 1.0), ("crate", 1.5), ("pouch", 1.0)]],
        ritual: "Pride Rock", mini: Raid { lure: "joke", cost: 160.0, group: &["hyena", "hyena", "hyena"], raid: 160.0 }, boss: Boss { group: &["lion", "hyena", "hyena"], raid: 240.0, trophy: "Golden Mane", color: 0xffd25a },
        npc: Npc { kind: "hippo", name: "Hippo", want: Want::Item("duck", 1),
            intro: &["i lost my <b>rubber duck</b> upstream.", "it'll float down eventually. everything does.", "if your dam catches it, throw it back to me. gently. it's been through a lot."],
            remind: &["any sign of the duck?", "it's yellow. it squeaks. it's my best friend."],
            done: &["DUCK. my duck.", "uh oh. the squeaking called the <b>Hyena Queen</b> and her whole family.", "they think your dam is a snack. it is not a snack."],
            gift: &["the queen is gone. duck and i are very grateful.", "take this <b>Duck Rifle</b>. it goes rat-a-tat. please don't point it at ducks.", "a finished dam brings the lion. he hates beavers. and good hair."],
            after: &["the lion's hair looked great at the end. you did that.", "my <b>raft</b> is by the pond. duck and i are staying."] },
        goal: 5.5, waves: &[("hyena", 1.0)], qboss: QBoss { name: "Hyena Queen", group: &["hyena", "hyena", "hyena", "hyena"], hp_mul: 4.0 }, gift: ("ak", "Duck Rifle"), },
    Loc { name: "Logging Valley", seed: 33.0, amp: 2.8, sky: 0x9aaab2, fog: 0xc5cbc8, grass: 0x6b8a48, grass2: 0x8a8a52, sand: 0xb0a080, rock: 0x777777, bed: 0x5b564a, water: 0x3a7590, sun: 0xfff2dc, sun_i: 2.2, hemi: 0xe8ece8, night: false,
        trees: &[("maple", 4.0), ("pine", 2.5), ("ironwood", 1.2)],
        pond: &[("bass", 4.0), ("pike", 3.0), ("catfish", 2.0)],
        drift: [&[("maple", 3.0), ("pine", 3.0), ("chainsaw", 1.2), ("boot", 1.5), ("snapper", 1.0)], &[("ironwood", 1.0), ("crate", 2.0), ("pouch", 1.0), ("chainsaw", 1.0)]],
        ritual: "Flag Hill", mini: Raid { lure: "coffee", cost: 280.0, group: &["lumberjack", "lumberjack", "lumberjack"], raid: 170.0 }, boss: Boss { group: &["tank", "soldier", "soldier", "soldier", "soldier"], raid: 260.0, trophy: "General's Medal", color: 0xff4040 },
        npc: Npc { kind: "raccoon", name: "Raccoon", want: Want::Item("chainsaw", 3),
            intro: &["psst.", "the humans keep dropping <b>chainsaws</b> in the river.", "bring me <b>3</b>. don't ask what they're for.", "seriously. don't ask."],
            remind: &["chainsaws. three. shh."],
            done: &["perfect. nobody saw anything.", "except the <b>Foreman</b>. he saw everything. and he's bringing friends.", "he wants your dam for firewood. don't let him."],
            gift: &["the foreman went home. nobody saw anything. again.", "here's a <b>Trash Bazooka</b>. i built it out of a chainsaw. don't ask.", "finish the dam and the army rolls in. they REALLY hate dams."],
            after: &["the army left. so did my chainsaws. weird.", "<b>raft</b>'s by the pond. last stop is the lake. it gets... weird."] },
        goal: 6.5, waves: &[("lumberjack", 2.0), ("soldier", 2.0)], qboss: QBoss { name: "The Foreman", group: &["lumberjack", "soldier", "soldier"], hp_mul: 4.0 }, gift: ("bazooka", "Trash Bazooka"), },
    Loc { name: "Crater Lake", seed: 47.0, amp: 3.0, sky: 0x150f33, fog: 0x2c2456, grass: 0x46666e, grass2: 0x5a5888, sand: 0x7f7a9a, rock: 0x6a6480, bed: 0x2b2840, water: 0x3a3f8a, sun: 0xc8c0ff, sun_i: 1.9, hemi: 0x8a80ff, night: true,
        trees: &[("crystal", 4.0), ("void", 1.1)],
        pond: &[("glowfish", 4.0), ("blobfish", 2.0), ("voidfish", 1.5)],
        drift: [&[("crystal", 3.0), ("probe", 1.5), ("bottle", 0.8), ("frog", 1.0)], &[("slug", 1.5), ("void", 1.0), ("crate", 1.5), ("probe", 1.0)]],
        ritual: "Signal Spire", mini: Raid { lure: "antenna", cost: 450.0, group: &["drone", "drone", "drone", "drone"], raid: 170.0 }, boss: Boss { group: &["mothership", "drone", "drone"], raid: 300.0, trophy: "Mothership Reactor", color: 0x7cff6a },
        npc: Npc { kind: "elder", name: "Ancient Beaver", want: Want::Total(6000),
            intro: &["i built the first dam. long ago.", "something up there has watched every dam since.", "prove yours are the finest on this world. a <b>Best Dam total of 6,000</b>.", "then come back and i'll give you what you need."],
            remind: &["not yet. build bigger.", "they are watching. make it worth watching."],
            done: &["yes. this is the dam.", "but they noticed. a <b>Probe Overseer</b> is coming to measure it.", "do not let it measure your dam."],
            gift: &["the overseer is scrap. good.", "take the <b>Elder Laser</b>. i found it in a crater in 1803.", "now finish the greatest dam this world has seen. the mothership will come."],
            after: &["they're gone. the sky is quiet.", "go home, little one. you built the best dam in the universe."] },
        goal: 8.0, waves: &[("drone", 1.0)], qboss: QBoss { name: "Probe Overseer", group: &["drone", "drone", "drone", "drone"], hp_mul: 8.0 }, gift: ("laser", "Elder Laser"), },
];

pub struct Otter { pub greet: &'static [&'static str], pub yum: &'static [&'static str], pub alive: &'static [&'static str], pub big: &'static [&'static str] }
pub const OTTER: Otter = Otter {
    greet: &["welcome to the trading post.", "throw stuff in my mouth. i pay in coins.", "the stuff on the stumps is for sale. look at it, press <b>E</b>."],
    yum: &["yum", "mmm", "om nom", "crunchy", "i'll allow it", "good soup", "still warm. nice", "bluuurgh. worth it"],
    alive: &["it's still moving. bonk it first.", "i don't eat things that look back at me."],
    big: &["WOW. okay. here's a lot of coins.", "i'm gonna need a minute after that one."],
};

// ---------------------------------------------------------------- enemies (raid groups and bosses)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum P2 { None, Howl, Slam, Roar, Airstrike, Beam }
#[derive(Clone, Copy)]
pub struct QuadO { pub color: u32, pub dark: u32, pub len: f32, pub h: f32, pub w: f32, pub scale: f32, pub eye: u32, pub round: bool, pub tail: f32, pub mane: u32, pub spots: u32 }
const Q: QuadO = QuadO { color: 0, dark: 0, len: 1.3, h: 0.7, w: 0.45, scale: 1.0, eye: 0xffaa00, round: false, tail: -1.0, mane: 0, spots: 0 };
#[derive(Clone, Copy)]
pub struct HumanO { pub shirt: u32, pub pants: u32, pub skin: u32, pub beard: u32, pub hat: u32, pub helmet: u32, pub gun: bool }
#[derive(Clone, Copy)]
pub enum EBody { Quad(QuadO), Human(HumanO), Tank, Saucer(f32, u32, bool) }
#[derive(Clone, Copy)]
pub struct Ranged { pub dmg: f32, pub speed: f32, pub cd: f32, pub range: f32, pub aoe: f32, pub grav: f32, pub color: u32, pub size: f32 }
const RG: Ranged = Ranged { dmg: 0.0, speed: 30.0, cd: 1.0, range: 20.0, aoe: 0.0, grav: 0.0, color: 0xffe066, size: 0.12 };
pub struct EType {
    pub key: &'static str, pub name: &'static str, pub body: EBody, pub hp: f32, pub speed: f32, pub dmg: f32, pub range: f32, pub cd: f32, pub dam: f32,
    pub r: f32, pub hc: f32, pub aggro: f32, pub drop: &'static str, pub charge: bool, pub heavy: bool, pub p2: P2, pub ranged: Option<Ranged>, pub keep: f32, pub fly: f32, pub spawn: f32,
}
const E: EType = EType { key: "", name: "", body: EBody::Tank, hp: 100.0, speed: 5.0, dmg: 0.0, range: 2.0, cd: 1.0, dam: 5.0, r: 0.8, hc: 0.9, aggro: 18.0, drop: "",
    charge: false, heavy: false, p2: P2::None, ranged: None, keep: 0.0, fly: 0.0, spawn: 0.0 };
pub static ETYPES: &[EType] = &[
    EType { key: "coyote", name: "Coyote", body: EBody::Quad(QuadO { color: 0xb68e5c, dark: 0x7a5a38, scale: 1.2, ..Q }), hp: 260.0, speed: 6.5, dmg: 9.0, range: 1.9, cd: 0.9, dam: 5.0, r: 0.85, hc: 0.9, aggro: 16.0, drop: "cpelt", ..E },
    EType { key: "wolf", name: "Wolf", body: EBody::Quad(QuadO { color: 0x80838b, dark: 0x55585f, len: 1.4, h: 0.75, w: 0.48, scale: 1.1, eye: 0xffcc33, ..Q }), hp: 130.0, speed: 7.5, dmg: 7.0, range: 1.9, cd: 0.8, dam: 4.0, r: 0.8, hc: 0.9, aggro: 18.0, drop: "pelt", ..E },
    EType { key: "alpha", name: "Alpha Wolf", body: EBody::Quad(QuadO { color: 0x3a3c42, dark: 0x202228, len: 1.5, h: 0.8, w: 0.55, scale: 1.75, eye: 0xff3322, ..Q }), hp: 700.0, speed: 7.0, dmg: 16.0, range: 2.7, cd: 1.0, dam: 10.0, r: 1.3, hc: 1.5, aggro: 22.0, p2: P2::Howl, ..E },
    EType { key: "wolverine", name: "Wolverine", body: EBody::Quad(QuadO { color: 0x3b2a1e, dark: 0xc9a46a, len: 1.1, h: 0.5, w: 0.6, scale: 1.4, ..Q }), hp: 650.0, speed: 7.5, dmg: 14.0, range: 2.0, cd: 0.7, dam: 8.0, r: 1.0, hc: 0.9, aggro: 18.0, drop: "claw", ..E },
    EType { key: "bear", name: "Grizzly Bear", body: EBody::Quad(QuadO { color: 0x5e3d22, dark: 0x3e2816, len: 1.6, h: 0.9, w: 0.9, scale: 2.2, round: true, tail: 0.25, eye: 0xff5500, ..Q }), hp: 1800.0, speed: 5.6, dmg: 28.0, range: 3.8, cd: 1.4, dam: 22.0, r: 2.0, hc: 2.2, aggro: 24.0, charge: true, heavy: true, p2: P2::Slam, ..E },
    EType { key: "hyena", name: "Hyena", body: EBody::Quad(QuadO { color: 0xa58c5c, dark: 0x5a4a30, h: 0.8, w: 0.5, spots: 0x4a3a22, scale: 1.15, eye: 0xffee00, ..Q }), hp: 280.0, speed: 8.0, dmg: 10.0, range: 2.0, cd: 0.8, dam: 6.0, r: 0.85, hc: 1.0, aggro: 18.0, drop: "grin", ..E },
    EType { key: "lion", name: "Lion", body: EBody::Quad(QuadO { color: 0xd4a453, dark: 0xb5853a, len: 1.7, h: 0.85, w: 0.65, mane: 0x7a3f16, scale: 2.05, tail: 1.1, eye: 0xffdd00, ..Q }), hp: 2600.0, speed: 7.6, dmg: 26.0, range: 3.4, cd: 1.1, dam: 18.0, r: 1.7, hc: 1.9, aggro: 26.0, charge: true, heavy: true, p2: P2::Roar, ..E },
    EType { key: "lumberjack", name: "Lumberjack", body: EBody::Human(HumanO { shirt: 0xb3302a, pants: 0x2c3e6b, skin: 0xf0c090, beard: 0x6b3a1a, hat: 0xb3302a, helmet: 0, gun: false }), hp: 450.0, speed: 4.8, dmg: 18.0, range: 2.3, cd: 1.1, dam: 20.0, r: 0.7, hc: 1.3, aggro: 16.0, drop: "beard", ..E },
    EType { key: "soldier", name: "Soldier", body: EBody::Human(HumanO { shirt: 0x556b2f, pants: 0x4a5a2a, skin: 0xe0b080, beard: 0, hat: 0, helmet: 0x3d4a22, gun: true }), hp: 280.0, speed: 4.6, range: 2.0, dam: 6.0, r: 0.7, hc: 1.3, aggro: 28.0,
        ranged: Some(Ranged { dmg: 7.0, speed: 30.0, cd: 1.3, range: 24.0, ..RG }), keep: 14.0, drop: "tags", ..E },
    EType { key: "tank", name: "Army Tank", body: EBody::Tank, hp: 4500.0, speed: 2.8, range: 3.0, dam: 30.0, r: 2.7, hc: 1.2, aggro: 40.0,
        ranged: Some(Ranged { dmg: 24.0, speed: 24.0, cd: 2.8, range: 42.0, aoe: 3.6, grav: 9.0, color: 0x333333, size: 0.3 }), keep: 16.0, heavy: true, p2: P2::Airstrike, ..E },
    EType { key: "drone", name: "Probe Drone", body: EBody::Saucer(0.9, 0x5ff5dc, false), hp: 240.0, speed: 8.0, range: 2.0, dam: 6.0, r: 1.1, hc: 0.0, aggro: 26.0, fly: 3.0,
        ranged: Some(Ranged { dmg: 8.0, speed: 32.0, cd: 1.2, range: 22.0, color: 0x5ff5dc, size: 0.14, ..RG }), keep: 9.0, drop: "probe", ..E },
    EType { key: "mothership", name: "Alien Mothership", body: EBody::Saucer(8.0, 0x7cff6a, true), hp: 9000.0, speed: 2.6, range: 3.0, dam: 35.0, r: 7.5, hc: 0.0, aggro: 60.0, fly: 14.0,
        ranged: Some(Ranged { dmg: 24.0, speed: 22.0, cd: 1.5, range: 60.0, aoe: 4.5, color: 0x7cff6a, size: 0.6, ..RG }), keep: 6.0, spawn: 12.0, heavy: true, p2: P2::Beam, ..E },
];
pub fn etype(key: &str) -> &'static EType { ETYPES.iter().find(|e| e.key == key).unwrap_or_else(|| panic!("unknown enemy {key}")) }
