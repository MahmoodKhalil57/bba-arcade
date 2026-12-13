//! What must always be true in DAM, checked at the end of every frame in builds with debug assertions (local
//! builds, `cargo test`, the browser tests) and compiled out of the published game. A broken rule panics on the
//! frame it broke, naming the entity, instead of turning into a strange bug minutes later.
#[cfg(debug_assertions)]
use crate::{combat::Enemy, dam::Dam, player::Beaver, things::Thing};
use bevy::prelude::*;

pub struct InvariantsPlugin;
impl Plugin for InvariantsPlugin {
    fn build(&self, _app: &mut App) {
        #[cfg(debug_assertions)]
        _app.add_systems(Last, (holding.run_if(crate::net::authority), numbers));
    }
}

/// a beaver and what it holds point at each other, and nothing is held twice
#[cfg(debug_assertions)]
fn holding(beavers: Query<(Entity, &Beaver)>, things: Query<(Entity, &Thing)>) {
    let mut seen = bevy::platform::collections::HashSet::new();
    for (be, b) in &beavers {
        let Some(h) = b.held else { continue; };
        let Ok((_, t)) = things.get(h) else { panic!("beaver {} holds {h}, which is not a thing", b.id) };
        assert_eq!(t.held_by, Some(be), "beaver {} holds {} ({h}), but the {} says it is held by {:?}", b.id, t.key, t.key, t.held_by);
        assert!(seen.insert(h), "{} ({h}) is held by two beavers", t.key);
    }
    for (e, t) in &things {
        if let Some(by) = t.held_by {
            assert!(beavers.get(by).is_ok_and(|(_, b)| b.held == Some(e)), "{} ({e}) says {by} holds it, but that beaver doesn't", t.key);
        }
    }
}

/// no NaN or runaway values (a physics blow-up or a divide by zero shows up here first)
#[cfg(debug_assertions)]
fn numbers(dam: Res<Dam>, beavers: Query<&Beaver>, things: Query<(Entity, &Thing, &Transform)>, enemies: Query<(Entity, &Enemy)>) {
    for (i, c) in dam.cols.iter().enumerate() {
        assert!(c.twigs.is_finite() && c.mud.is_finite() && c.q.is_finite() && c.twigs >= 0.0 && c.mud >= 0.0, "dam column {i} is broken: {c:?}");
    }
    for b in &beavers {
        assert!(b.pos.is_finite() && b.vel.is_finite(), "beaver {} is at {} moving {}", b.id, b.pos, b.vel);
        assert!((0.0..=b.max_hp).contains(&b.hp) && (0.0..=100.0).contains(&b.food), "beaver {}: hp {} of {}, food {}", b.id, b.hp, b.max_hp, b.food);
    }
    for (e, t, tf) in &things { assert!(tf.translation.is_finite(), "{} ({e}) is at {}", t.key, tf.translation); }
    for (e, en) in &enemies { assert!(en.pos.is_finite() && en.hp.is_finite(), "{} ({e}) is at {} with {} hp", en.c.key, en.pos, en.hp); }
}
