//! Every command DAM understands, typed. The title screen sends them directly; the page sends them as text
//! (`BBATEST.cmd(name, arg)` in tests), parsed here once. A bad or unknown argument is reported as a `cmd_error`
//! event instead of being guessed at.
use crate::combat::RaidKind;
use crate::data::{ETYPES, SP};
use bba_web::{BusSet, UiCmd, event};
use bevy::prelude::*;

#[derive(Message, Clone, Debug, PartialEq)]
pub enum GameCmd {
    /// New game: start saving from now on
    Start,
    /// continue from a save (its JSON)
    Load(String),
    /// save now
    Save,
    /// open a co-op room / join one (the room's join argument)
    Host(String),
    Join(String),
    // ---- test hooks
    /// move the beaver; no `y` = stand on the ground
    Tp { x: f32, y: Option<f32>, z: f32 },
    Aim { yaw: f32, pitch: f32 },
    HurtMe(f32),
    Spawn { key: &'static str, at: Vec3, alive: Option<bool> },
    /// something already flying, counted as thrown
    Toss { key: &'static str, at: Vec3, vel: Vec3, drip: bool },
    /// fell the nearest tree toward this direction
    Fell(f32),
    Coins(f32),
    Upgrade { i: usize, level: u32 },
    Gull,
    DamCol { i: usize, twigs: f32, mud: f32, q: f32 },
    DamAll { twigs: f32, mud: f32 },
    Raid(RaidKind),
    Enemy { key: &'static str, x: f32, z: f32 },
    HurtAll(f32),
    RaidTime(f32),
    Freeze(f32),
    Loc { i: usize, cleared: bool },
    Cleared,
    Wave,
    Boom { at: Vec3, r: f32, dmg: f32, player: bool },
    /// state dumps, sent back as events of the same name
    State { trees: bool },
    State3,
    NetState,
}

pub const UPGRADES: [&str; 5] = ["cheeks", "teeth", "fur", "power", "clover"];

impl GameCmd {
    /// `None`: not a game command (the packages have their own); `Some(Err)`: a game command with bad arguments
    pub fn parse(cmd: &str, arg: &str) -> Option<Result<GameCmd, String>> {
        let a: Vec<&str> = arg.split_whitespace().collect();
        let num = |i: usize| -> Result<f32, String> { a.get(i).ok_or(format!("{cmd}: missing argument {}", i + 1))?.parse().map_err(|_| format!("{cmd}: argument {} is not a number", i + 1)) };
        let opt = |i: usize| -> Result<f32, String> { if a.len() > i { num(i) } else { Ok(0.0) } };
        let v3 = |i: usize| -> Result<Vec3, String> { Ok(Vec3::new(num(i)?, num(i + 1)?, num(i + 2)?)) };
        let thing = || -> Result<&'static str, String> { let k = a.first().copied().unwrap_or(""); SP.iter().find(|s| s.key == k).map(|s| s.key).ok_or(format!("{cmd}: no thing called {k:?}")) };
        let r = (|| Ok(match cmd {
            "start" => GameCmd::Start,
            "load" => GameCmd::Load(arg.into()),
            "save" => GameCmd::Save,
            "host" => GameCmd::Host(arg.into()),
            "join" => GameCmd::Join(arg.into()),
            "tp" => GameCmd::Tp { x: num(0)?, y: if a.get(1) == Some(&"g") { None } else { Some(num(1)?) }, z: num(2)? },
            "aim" => GameCmd::Aim { yaw: num(0)?, pitch: opt(1)? },
            "hurtme" => GameCmd::HurtMe(num(0)?),
            "spawn" => GameCmd::Spawn { key: thing()?, at: v3(1)?, alive: a.get(4).map(|s| *s == "1") },
            "toss" => GameCmd::Toss { key: thing()?, at: v3(1)?, vel: v3(4)?, drip: a.get(7) == Some(&"drip") },
            "fell" => GameCmd::Fell(opt(0)?),
            "coins" => GameCmd::Coins(num(0)?),
            "up" => GameCmd::Upgrade { i: UPGRADES.iter().position(|k| Some(k) == a.first()).ok_or(format!("up: one of {UPGRADES:?}"))?, level: num(1)? as u32 },
            "gull" => GameCmd::Gull,
            "damcol" => GameCmd::DamCol { i: (num(0)? as usize).min(crate::dam::NCOL - 1), twigs: num(1)?, mud: num(2)?, q: if a.len() > 3 { num(3)? } else { 1.0 } },
            "damall" => GameCmd::DamAll { twigs: num(0)?, mud: num(1)? },
            "raid" => GameCmd::Raid(match a.first() { Some(&"boss") => RaidKind::Boss, Some(&"quest") => RaidKind::Quest, _ => RaidKind::Mini }),
            "enemy" => { let k = a.first().copied().unwrap_or(""); GameCmd::Enemy { key: ETYPES.iter().find(|e| e.key == k).map(|e| e.key).ok_or(format!("enemy: no enemy called {k:?}"))?, x: num(1)?, z: num(2)? } }
            "hurtall" => GameCmd::HurtAll(num(0)?),
            "raidtime" => GameCmd::RaidTime(num(0)?),
            "freeze" => GameCmd::Freeze(num(0)?),
            "loc" => GameCmd::Loc { i: num(0)? as usize, cleared: a.get(1) == Some(&"cleared") },
            "cleared" => GameCmd::Cleared,
            "wave" => GameCmd::Wave,
            "boom" => GameCmd::Boom { at: v3(0)?, r: num(3)?.max(1.0), dmg: opt(4)?, player: a.get(5) != Some(&"e") },
            "state" => GameCmd::State { trees: a.first() == Some(&"trees") },
            "state3" => GameCmd::State3,
            "netstate" => GameCmd::NetState,
            _ => return Err(None),
        }))();
        match r { Ok(c) => Some(Ok(c)), Err(None) => None, Err(Some(e)) => Some(Err(e)) }
    }
}

pub struct CmdPlugin;
impl Plugin for CmdPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<GameCmd>().add_systems(PreUpdate, from_page.after(BusSet));
    }
}

fn from_page(mut ev: MessageReader<UiCmd>, mut out: MessageWriter<GameCmd>) {
    for c in ev.read() {
        match GameCmd::parse(&c.cmd, &c.arg) {
            Some(Ok(g)) => { out.write(g); }
            Some(Err(e)) => { warn!("{e}"); event("cmd_error", &serde_json::json!(e).to_string()); }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses() {
        assert_eq!(GameCmd::parse("tp", "1 g 2"), Some(Ok(GameCmd::Tp { x: 1.0, y: None, z: 2.0 })));
        assert_eq!(GameCmd::parse("damcol", "99 2 3"), Some(Ok(GameCmd::DamCol { i: crate::dam::NCOL - 1, twigs: 2.0, mud: 3.0, q: 1.0 })));
        assert!(matches!(GameCmd::parse("spawn", "boot 1 2 3"), Some(Ok(GameCmd::Spawn { key: "boot", .. }))));
        assert!(matches!(GameCmd::parse("spawn", "bot 1 2 3"), Some(Err(_))));
        assert!(matches!(GameCmd::parse("aim", "x"), Some(Err(_))));
        assert_eq!(GameCmd::parse("press", "play"), None);
    }
}
