//! Saving: progress, the dam of the current river, and your cheek pouches. Autosaves every 10 s and right after big
//! moments (raids, travel), to localStorage (browser) or `dam_save.json` (desktop) through bba_web::persist. The title
//! screen's Continue sends the save back with the `load` command; New game / Play sends `start`.
use bba_web::*;
use crate::dam::{Col, Dam, NCOL, RIVER_Q};
use crate::data::*;
use crate::econ::*;
use crate::player::Beaver;
use crate::world::*;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use bba_web::persist::{self, Autosave};

pub const SLOT: &str = "dam_save";

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct SavedStash { pub key: String, pub size: f32, pub drip: bool, pub cook: f32, pub mult: f32, pub golden: bool, pub len_mul: f32, pub worth: f32,
    #[serde(default)] pub name: Option<String>, #[serde(default)] pub rating: f32, #[serde(default)] pub color: u32 }
#[derive(Serialize, Deserialize, Default)]
pub struct SaveData {
    pub v: u32, pub loc: usize, #[serde(alias = "twigs")] pub coins: f32, pub up: [u32; 5], pub talked: bool, pub qprog: u32, pub done: bool, #[serde(default)] pub qbeat: bool, #[serde(default)] pub qpaid: bool, pub cleared: bool, pub sold: u32,
    pub kills: u32, pub bosses: u32, pub play_t: f32, pub victory: bool, pub best: [f32; 5], pub wedged: u32,
    /// v1 saves: the old log dam (converted on load)
    #[serde(default)] pub dam: Vec<(String, bool, f32)>,
    /// v2: the dam's columns, bank to bank
    #[serde(default)] pub cols: Vec<Col>,
    pub decor: Vec<(String, f32, u32)>, pub pockets: Vec<Option<SavedStash>>,
}

pub fn ser(s: &Stash) -> SavedStash { SavedStash { key: s.key.into(), size: s.size, drip: s.drip, cook: s.cook, mult: s.mult, golden: s.golden, len_mul: s.len_mul, worth: s.worth, name: s.name_o.clone(), rating: s.rating_o, color: s.color_o } }
pub fn de(s: &SavedStash) -> Option<Stash> {
    let d = SP.iter().find(|d| d.key == s.key)?;
    Some(Stash { key: d.key, size: s.size, drip: s.drip, cook: s.cook, mult: s.mult, golden: s.golden, len_mul: s.len_mul, worth: s.worth, name_o: s.name.clone(), rating_o: s.rating, color_o: s.color })
}

#[derive(Resource)]
pub struct SaveSt { pub started: bool, auto: Autosave, restore_pockets: Option<(u8, Vec<Option<Stash>>)> }

pub struct SavePlugin;
impl Plugin for SavePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(SaveSt { started: false, auto: Autosave::new(10.0), restore_pockets: None })
            .insert_resource(bba_ui::menu::PauseMenu { quit: Some("Save & quit to title".into()) })
            .add_systems(Update, (commands, restore_pockets, autosave, quit).chain().after(crate::player::PlayerSet));
    }
}

fn snapshot(prog: &Prog, dam: &Dam, b: Option<&Beaver>) -> SaveData {
    SaveData {
        v: 2, loc: loc_idx(), coins: prog.coins, up: prog.up, talked: prog.quest.talked, qprog: prog.quest.prog, done: prog.quest.done, qbeat: prog.quest.beat, qpaid: prog.quest.paid, cleared: prog.cleared, sold: prog.sold,
        kills: prog.kills, bosses: prog.bosses, play_t: prog.play_t, victory: prog.victory, best: dam.best, wedged: dam.wedged,
        dam: vec![], cols: dam.cols.to_vec(),
        decor: dam.decor.iter().map(|d| (d.name.clone(), d.rating, d.color)).collect(),
        pockets: b.map(|b| b.pockets.iter().map(|p| p.as_ref().map(ser)).collect()).unwrap_or_default(),
    }
}

/// apply a save: progress now, the dam on the next level load, pouches a few frames later (after the beaver is placed)
fn apply(s: SaveData, prog: &mut Prog, dam: &mut Dam, st: &mut SaveSt, load: &mut MessageWriter<LoadLevel>) {
    set_loc(s.loc);
    *prog = Prog { coins: s.coins, up: s.up, quest: Quest { talked: s.talked, prog: s.qprog, done: s.done, beat: s.qbeat, paid: s.qpaid }, cleared: s.cleared, sold: s.sold,
        kills: s.kills, bosses: s.bosses, play_t: s.play_t, victory: s.victory };
    dam.best = s.best; dam.wedged = s.wedged;
    let cols = if s.cols.len() == NCOL { s.cols.clone() } else {
        // an old log dam: spread its logs across the columns as twigs packed with mud
        let n = s.dam.len() as f32 / NCOL as f32;
        let q = if s.dam.is_empty() { RIVER_Q } else { (s.dam.iter().map(|(_, _, r)| r).sum::<f32>() / s.dam.len() as f32 / 30.0).clamp(RIVER_Q, 3.0) };
        let t = 1.5 + n * 1.2;
        vec![Col { twigs: t, mud: t, q: t * q }; NCOL]
    };
    dam.pending = Some((cols, s.decor.clone()));
    st.restore_pockets = Some((4, s.pockets.iter().map(|p| p.as_ref().and_then(de)).collect()));
    load.write(LoadLevel);
}

fn commands(mut ev: MessageReader<crate::cmd::GameCmd>, mut prog: ResMut<Prog>, mut dam: ResMut<Dam>, mut st: ResMut<SaveSt>, mut load: MessageWriter<LoadLevel>) {
    for c in ev.read() {
        match c {
            // the title screen says the player pressed New game / Play: start saving from now on
            crate::cmd::GameCmd::Start => st.started = true,
            crate::cmd::GameCmd::Load(json) => match serde_json::from_str::<SaveData>(json) {
                Ok(s) => { apply(s, &mut prog, &mut dam, &mut st, &mut load); st.started = true; }
                Err(e) => warn!("bad save: {e}"),
            },
            crate::cmd::GameCmd::Save => persist::request(),
            _ => {}
        }
    }
}

fn restore_pockets(mut st: ResMut<SaveSt>, mut bq: Query<&mut Beaver>) {
    let Some((n, list)) = st.restore_pockets.as_mut() else { return; };
    if *n > 0 { *n -= 1; return; }
    let list = std::mem::take(list);
    st.restore_pockets = None;
    for mut b in &mut bq { if b.local { b.pockets = list.clone(); } }
}

fn can_save(st: &SaveSt, net: &crate::net::Net, travel: &crate::combat::TravelSt, dam: &Dam) -> bool {
    st.started && !crate::net::is_guest(net) && st.restore_pockets.is_none() && !travel.busy && dam.pending.is_none()
}
fn write(prog: &Prog, dam: &Dam, bq: &Query<&Beaver>) {
    let s = snapshot(prog, dam, bq.iter().find(|b| b.local));
    if let Ok(txt) = serde_json::to_string(&s) { persist::write(SLOT, &txt); }
}

fn autosave(net: Res<crate::net::Net>, time: Res<Time>, mut st: ResMut<SaveSt>, prog: Res<Prog>, dam: Res<Dam>, bq: Query<&Beaver>, travel: Res<crate::combat::TravelSt>) {
    let blocked = !can_save(&st, &net, &travel, &dam);
    if !st.auto.tick(time.delta_secs(), blocked) { return; }
    write(&prog, &dam, &bq);
}

/// the pause menu's "Save & quit to title": save now (mid-travel the last autosave stands), then start over on the
/// title screen (which also leaves a co-op room)
fn quit(mut ev: MessageReader<bba_ui::menu::Quit>, net: Res<crate::net::Net>, st: Res<SaveSt>, prog: Res<Prog>, dam: Res<Dam>, bq: Query<&Beaver>, travel: Res<crate::combat::TravelSt>) {
    if ev.read().count() == 0 { return; }
    if can_save(&st, &net, &travel, &dam) { write(&prog, &dam, &bq); }
    reload();
}
