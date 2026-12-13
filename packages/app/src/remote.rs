//! The Bevy Remote Protocol for desktop dev builds (`--features remote`, then `--remote`): JSON-RPC over HTTP on
//! 127.0.0.1:15702. Bevy's own methods read and change anything registered for reflection (`world.query`,
//! `world.get_resources`, `world.mutate_components`...). These are added for games:
//!
//! - `bba/frame`: `{ frame, paused, replay: { until, length } | null }`
//! - `bba/pause`, `bba/resume`: stop / restart the world's clock
//! - `bba/step` `{ frames }`: run that many more frames (of the replay, if one is loaded), then stop again
//! - `bba/cmd` `{ cmd, arg }`: a page command, as `BBATEST.cmd` sends it (`state`, `tp`, `spawn`...)
//! - `bba/events` `{ name? }`: the last payload of every game event (or one), e.g. after `bba/cmd state`
//!
//! `node tools/brp.mjs` is a small command-line client for all of it.
use crate::tape::{FrameNo, Replay};
use bba_web::GameEvent;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::remote::{BrpError, BrpResult, RemotePlugin, http::RemoteHttpPlugin};
use serde_json::{Value, json};

/// the last payload of each game event
#[derive(Resource, Default)]
struct LastEvents(HashMap<String, Value>);

/// frames left to run before stopping again (live play, no replay)
#[derive(Resource, Default)]
struct StepLeft(Option<u32>);

pub fn add(app: &mut App) {
    app.init_resource::<LastEvents>().init_resource::<StepLeft>().init_resource::<FrameNo>()
        .add_plugins((
            RemotePlugin::default()
                .with_method_main("bba/frame", frame)
                .with_method_main("bba/pause", pause)
                .with_method_main("bba/resume", resume)
                .with_method_main("bba/step", step)
                .with_method_main("bba/cmd", cmd)
                .with_method_main("bba/events", events),
            RemoteHttpPlugin::default(),
        ))
        .add_systems(Last, (keep_events, count_steps));
    if !app.world().contains_resource::<Replay>() { app.add_systems(First, count_live_frames); }
}

/// live play: frames count while the world's clock runs
fn count_live_frames(time: Res<Time<Virtual>>, mut n: ResMut<FrameNo>) { if !time.is_paused() { n.0 += 1; } }

fn keep_events(mut ev: MessageReader<GameEvent>, mut last: ResMut<LastEvents>) {
    for e in ev.read() { last.0.insert(e.name.clone(), e.data.clone()); }
}

fn count_steps(mut left: ResMut<StepLeft>, mut time: ResMut<Time<Virtual>>) {
    let Some(n) = left.0.as_mut() else { return; };
    if *n == 0 { time.pause(); left.0 = None; } else { *n -= 1; }
}

fn err(msg: &str) -> BrpError { BrpError { code: -32602, message: msg.into(), data: None } }

fn frame(In(_): In<Option<Value>>, n: Res<FrameNo>, time: Res<Time<Virtual>>, replay: Option<Res<Replay>>) -> BrpResult {
    Ok(json!({ "frame": n.0, "paused": time.is_paused() || replay.as_ref().is_some_and(|r| r.paused),
        "replay": replay.map(|r| json!({ "until": r.until, "length": r.tape.frames.len() })) }))
}
fn pause(In(_): In<Option<Value>>, mut time: ResMut<Time<Virtual>>) -> BrpResult { time.pause(); Ok(Value::Null) }
fn resume(In(_): In<Option<Value>>, mut time: ResMut<Time<Virtual>>) -> BrpResult { time.unpause(); Ok(Value::Null) }

fn step(In(p): In<Option<Value>>, n: Res<FrameNo>, replay: Option<ResMut<Replay>>, mut left: ResMut<StepLeft>, mut time: ResMut<Time<Virtual>>) -> BrpResult {
    let k = p.as_ref().and_then(|p| p.get("frames")).and_then(Value::as_u64).unwrap_or(1);
    if let Some(mut r) = replay {
        let end = r.tape.frames.len() as u64;
        if n.0 >= end { return Err(err("the replay is at its end")); }
        r.until = (n.0 + k).min(end);
        r.paused = false;
        return Ok(json!({ "until": r.until }));
    }
    left.0 = Some(u32::try_from(k).map_err(|_| err("too many frames"))?);
    time.unpause();
    Ok(json!({ "until": n.0 + k }))
}

fn cmd(In(p): In<Option<Value>>) -> BrpResult {
    let p = p.ok_or_else(|| err("expected { cmd, arg }"))?;
    let c = p.get("cmd").and_then(Value::as_str).ok_or_else(|| err("expected { cmd, arg }"))?;
    bba_web::command(c, p.get("arg").and_then(Value::as_str).unwrap_or(""));
    Ok(Value::Null)
}

fn events(In(p): In<Option<Value>>, last: Res<LastEvents>) -> BrpResult {
    match p.as_ref().and_then(|p| p.get("name")).and_then(Value::as_str) {
        Some(n) => last.0.get(n).cloned().ok_or_else(|| err("no such event yet")),
        None => Ok(json!(last.0)),
    }
}
