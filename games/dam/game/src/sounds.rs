//! DAM's sounds: every effect is a recipe for bba-synth (no audio files). `v.a` / `v.s` are the arguments of the
//! game's `sfx` calls: splash strength, impact force + material, big steps, chomping a prize.
use bba_synth::{Filter::*, Sound, Voice, Wave::*};

fn chomp(v: &mut Voice) {
    let p = v.a > 0.0;
    v.noise(0.045, 0.2, if p { 5200.0 } else { 3000.0 }, Band, 1.4);
    v.later(38.0, |v| v.noise(0.05, 0.14, if p { 3800.0 } else { 2200.0 }, Band, 1.2));
    v.sweep(150.0, 90.0, 0.05, Square, 0.035);
    if p { v.sweep(1100.0, 1650.0, 0.1, Triangle, 0.08); }
}
fn splash(v: &mut Voice) {
    let k = v.a.clamp(0.2, 2.0);
    v.noise_sweep(0.2 + 0.25 * k, 0.1 + 0.08 * k, 900.0, 2600.0, Band, 0.6);
    v.later(50.0, |v| v.noise(0.18 + 0.2 * k, 0.05 + 0.05 * k, 3500.0, High, 1.0));
    if k > 1.0 { v.sweep(110.0, 60.0, 0.25, Sine, 0.1 * k); }
}
// things landing: knock for wood, wet slap for fish, thump for bodies, tick for loot; louder and lower the harder
fn impact(v: &mut Voice) {
    let k = v.a; let vol = 0.03 + 0.3 * k;
    match v.s {
        "wood" => { v.sweep(150.0 + 90.0 * (1.0 - k), 95.0, 0.12 + 0.1 * k, Triangle, vol * 0.8); v.noise(0.06 + 0.06 * k, vol * 0.5, 900.0, Band, 1.4); }
        "fish" => { v.noise(0.07, vol * 0.9, 1700.0, Band, 0.9); v.sweep(130.0, 80.0, 0.06, Sine, vol * 0.5); }
        "body" => { v.sweep(95.0, 50.0, 0.18, Sine, vol); v.noise(0.12, vol * 0.6, 500.0, Low, 1.0); }
        _ => { v.sweep(560.0 + 300.0 * (1.0 - k), 300.0, 0.05, Square, vol * 0.25); v.noise(0.04, vol * 0.4, 3200.0, Band, 1.2); }
    }
    if k > 0.7 { v.sweep(70.0, 40.0, 0.25, Sine, vol * 0.7); }
}
fn step(v: &mut Voice) {
    if v.a > 0.0 { v.sweep(62.0, 34.0, 0.22, Sine, 0.3); v.noise(0.16, 0.14, 300.0, Low, 1.0); }
    else { v.noise(0.05, 0.07, 380.0, Low, 1.0); v.sweep(110.0, 70.0, 0.05, Sine, 0.05); }
}
fn arpeggio(v: &mut Voice, notes: &[f32], gap: f32, d: f32, w: bba_synth::Wave, vol: f32) {
    for (i, f) in notes.iter().enumerate() { v.later(i as f32 * gap, |v| v.tone(*f, d, w, vol)); }
}

pub const SOUNDS: &[Sound] = &[
    Sound::new("chomp", chomp).range(3.0, 20.0),
    Sound::new("thud", |v| { v.sweep(82.0, 36.0, 0.5, Sine, 0.42); v.noise(0.32, 0.26, 380.0, Low, 1.0); v.later(30.0, |v| v.noise(0.18, 0.08, 1400.0, Band, 0.8)); }).range(5.0, 60.0),
    Sound::new("slap", |v| { v.noise(0.09, 0.32, 2400.0, Band, 0.7); v.sweep(210.0, 85.0, 0.08, Sine, 0.22); v.later(20.0, |v| v.noise(0.05, 0.1, 5200.0, High, 1.0)); }).range(3.0, 25.0),
    Sound::new("hit", |v| { v.sweep(170.0, 55.0, 0.1, Sine, 0.26); v.noise(0.045, 0.2, 3800.0, High, 1.0); }).range(3.0, 30.0),
    Sound::new("splash", splash).range(5.0, 45.0).cooldown(0.05),
    Sound::new("shoot", |v| { v.noise(0.06, 0.16, 1800.0, Band, 1.5); v.sweep(420.0, 200.0, 0.07, Triangle, 0.07); }).range(5.0, 45.0),
    Sound::new("zap", |v| { v.sweep(900.0, 260.0, 0.14, Saw, 0.03); v.noise(0.08, 0.05, 6000.0, High, 1.0); }).range(5.0, 50.0),
    Sound::new("coin", |v| { v.tone(880.0, 0.08, Triangle, 0.1); v.later(60.0, |v| v.tone(1320.0, 0.14, Triangle, 0.1)); }),
    Sound::new("hurt", |v| { v.sweep(170.0, 80.0, 0.22, Saw, 0.09); v.noise(0.1, 0.12, 900.0, Band, 1.0); }).range(3.0, 20.0),
    Sound::new("boom", |v| { v.noise_sweep(1.0, 0.5, 420.0, 120.0, Low, 0.7); v.sweep(58.0, 26.0, 0.8, Sine, 0.5); v.later(70.0, |v| v.noise_sweep(0.7, 0.16, 1600.0, 400.0, Band, 0.5)); }).range(25.0, 150.0),
    Sound::new("horn", |v| { v.sweep(110.0, 98.0, 1.4, Saw, 0.1); v.sweep(165.0, 147.0, 1.4, Saw, 0.07); }),
    Sound::new("build", |v| { v.sweep(300.0, 520.0, 0.1, Triangle, 0.12); v.later(70.0, |v| v.sweep(420.0, 640.0, 0.1, Triangle, 0.1)); v.noise(0.08, 0.1, 700.0, Low, 1.0); }),
    Sound::new("pick", |v| { v.sweep(420.0, 650.0, 0.06, Triangle, 0.09); v.noise(0.03, 0.06, 2600.0, Band, 1.0); }).range(2.0, 12.0),
    Sound::new("throw", |v| v.noise_sweep(0.22, 0.14, 500.0, 2200.0, Band, 1.2)).range(3.0, 20.0),
    Sound::new("eat", |v| { v.noise(0.06, 0.13, 2600.0, Band, 1.6); v.later(110.0, |v| v.noise(0.07, 0.11, 2000.0, Band, 1.6)); }).range(2.0, 12.0),
    Sound::new("squeak", |v| v.sweep(1400.0, 1900.0, 0.15, Sine, 0.08)).range(5.0, 40.0),
    Sound::new("tick", |v| v.tone(800.0, 0.03, Square, 0.03)),
    Sound::new("fanfare", |v| arpeggio(v, &[523.0, 659.0, 784.0, 1046.0], 130.0, 0.3, Triangle, 0.12)),
    Sound::new("roar", |v| { v.noise_sweep(0.9, 0.34, 260.0, 520.0, Low, 0.8); v.sweep(78.0, 46.0, 0.8, Saw, 0.13); v.sweep(117.0, 70.0, 0.7, Saw, 0.06); }).range(15.0, 110.0),
    Sound::new("shine", |v| arpeggio(v, &[1046.0, 1318.0, 1568.0, 2093.0], 70.0, 0.18, Sine, 0.07)),
    Sound::new("impact", impact).range(3.0, 30.0).cooldown(0.02),
    Sound::new("step", step).range(3.0, 25.0).cooldown(0.06),
    // the kill montage: a key click per letter, a pop per multiplier (a = which letter / line)
    Sound::new("type", |v| v.tone(1800.0 + v.a * 40.0, 0.012, Square, 0.018)).cooldown(0.0),
    Sound::new("mpop", |v| v.sweep(700.0 + v.a * 90.0, 1100.0 + v.a * 90.0, 0.06, Triangle, 0.07)).cooldown(0.0),
];
