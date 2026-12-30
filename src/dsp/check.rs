//! What the tests of the large effects share: plays a sound through an effect and measures what comes out.

use super::*;
use serde_json::{Value, json};

pub const RATE: f32 = 48000.0;
/// A step of the song is this many frames at 125 beats a minute.
pub const STEPS: usize = 5760;

pub fn set(kind: FxKind, v: Value) -> Effect {
    let mut e = Effect::new(kind);
    e.turn(v.as_object().unwrap()).unwrap_or_else(|m| panic!("{m}"));
    e
}
/// Plays it from the start of the song, or with the song standing still.
pub fn play(e: &Effect, x: &[[f32; 2]], song: bool) -> Vec<[f32; 2]> {
    let mut p = FxState::new(1, e.kind(), RATE);
    let ticks = STEP as f64 / STEPS as f64;
    let mut out = x.to_vec();
    for (i, b) in out.chunks_mut(61).enumerate() {
        let pos = song.then_some((i * 61) as f64 * ticks);
        p.run(b, e, &Scene { rate: RATE, bpm: 125.0, pos, ticks, key: &[] });
    }
    out
}
pub fn tone(hz: f64, loud: f32, secs: f32) -> Vec<[f32; 2]> {
    (0..(secs * RATE) as usize).map(|i| [(i as f64 * hz / RATE as f64 * std::f64::consts::TAU).sin() as f32 * loud; 2]).collect()
}
/// How strong a frequency is in the last half second, for each side.
pub fn at_hz(x: &[[f32; 2]], hz: f64) -> [f64; 2] {
    let w = &x[x.len() - 24000..];
    std::array::from_fn(|c| {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, f) in w.iter().enumerate() {
            let (s, co) = (i as f64 * hz / RATE as f64 * std::f64::consts::TAU).sin_cos();
            let v = f[c] as f64 * (1.0 - (i as f64 / 24000.0 * std::f64::consts::TAU).cos());
            (re, im) = (re + v * co, im + v * s);
        }
        2.0 * re.hypot(im) / w.len() as f64
    })
}
pub fn to_db(v: f64) -> f64 {
    20.0 * v.max(1e-9).log10()
}
/// How many dB an effect changes a frequency by.
pub fn gain(e: &Effect, hz: f64) -> [f64; 2] {
    at_hz(&play(e, &tone(hz, 0.05, 1.5), false), hz).map(|v| to_db(v / 0.05))
}
pub fn near(a: f64, b: f64, by: f64, what: &str) {
    assert!((a - b).abs() <= by, "{what}: {a:.4} instead of {b:.4}");
}
pub fn noise(n: usize) -> Vec<[f32; 2]> {
    let mut r = Rng(77);
    (0..n).map(|_| [r.next() * 0.3, r.next() * 0.3]).collect()
}
/// Something like music: a low note, a chord and a hit on every beat.
pub fn music(secs: f32) -> Vec<[f32; 2]> {
    let mut r = Rng(5);
    (0..(secs * RATE) as usize).map(|i| {
        let t = i as f64 / RATE as f64;
        let saw = |hz: f64| (1..12).map(|n| (t * hz * n as f64 * std::f64::consts::TAU).sin() / n as f64).sum::<f64>();
        let hit = (-((i % (STEPS * 4)) as f64) / 1500.0).exp();
        let mid = 0.22 * (t * 55.0 * std::f64::consts::TAU).sin() + 0.3 * hit * r.next() as f64;
        [(mid + 0.06 * (saw(220.0) + saw(277.0))) as f32, (mid + 0.06 * (saw(220.6) + saw(330.0))) as f32]
    }).collect()
}
pub fn loud(x: &[[f32; 2]]) -> f64 {
    crate::listen::loudness(x, RATE).unwrap_or(-99.0) as f64
}
pub fn peak(x: &[[f32; 2]]) -> f32 {
    x.iter().flatten().fold(0.0, |a, v| a.max(v.abs()))
}
/// Every word that some choice knows.
const WORDS: &str = "Average Drawn Knobs Long Medium Mute Off On Peak S12 S24 Sharp Short Solo Accent Acid After Aggressive All Always Apart Arp Balance Band Bar Bass Beat Before Both Changed Chorus Clean Closed Compressor Crunch D8 Diode Dirt Distort Double Down Drift Echo Eight Env1 Env2 Env3 Env4 Env5 Env6 Equal Even Fall Filter Fine First Flanger Fm Fold Four Free Fuzz Gate Gentle Grain Guitar Half Hard High Highs Horn Key Last Lead Left Lfo1 Lfo2 Lfo3 Lfo4 Lfo5 Lfo6 LoFi Lows Macro1 Macro2 Macro3 Macro4 Macro5 Macro6 Macro7 Macro8 Middle Mixed Next None Notch Notes Now Open Overdrive PadX PadY Pan Pattern Phaser Plain Played Quarter Radio Random Rectify Repeat Right Ring Rise Room Row S1 S16 S2 S32 S4 S8 Side Sides Sine Small Soft Square Stay Steep Steps Stereo Sweep T16 T8 Tape Tone Tones Trance Triangle Tube Turn Twice Two Up UpDown Valve Velocity Vintage Volume Vowel Warm Width Wobble A ASharp B Blues C CSharp Carrier D DSharp Dorian E Every Exact F FSharp Fixed G GSharp Halves Harmony HarmonicMinor Locrian Low Lydian Major MajorPentatonic MelodicMinor Minor MinorPentatonic Mixolydian Own Phrygian PhrygianDominant Robot Scale Straight Synth Track Voice";
/// Sets every setting to random values, many times, and checks that the sound stays sound.
pub fn torture(kind: FxKind, rounds: usize, most: f32) {
    let names: Vec<(String, Value)> = {
        let d = kind.describe();
        let mut out = vec![];
        for (k, v) in d.as_object().unwrap() {
            if k.starts_with(['l', 'p']) && ["lfo1", "lane1", "links", "preset", "pattern.1", "pad.x", "pad.y"].contains(&k.as_str()) || k.starts_with("macro") || k == "follow" {
                continue;
            }
            match v.get("settings").and_then(Value::as_object) {
                Some(s) => {
                    let (head, many) = match k.as_str() { "drive1" => ("drive", 3), "pedal1" => ("pedal", 5), "voice1" => ("voice", 4), k => (k, 0) };
                    for (n, d) in s {
                        if many == 0 {
                            out.push((format!("{head}.{n}"), d.clone()));
                        }
                        (1..=many).for_each(|i| out.push((format!("{head}{i}.{n}"), d.clone())));
                    }
                }
                None => out.push((k.clone(), v.clone())),
            }
        }
        out
    };
    let x = music(0.6);
    let mut r = Rng(9);
    for round in 0..rounds {
        let mut p = FxState::new(1, kind, RATE);
        let mut e = Effect::new(kind);
        let mut top = 0.0f32;
        for (i, part) in x.chunks(4096).enumerate() {
            let mut m = serde_json::Map::new();
            for (k, d) in &names {
                let u = (r.next() * 0.5 + 0.5) as f64;
                if r.next() < -0.4 {
                    continue;
                }
                if let (Some(a), Some(b)) = (d.get("from").and_then(Value::as_f64), d.get("to").and_then(Value::as_f64)) {
                    let u = if u < 0.1 { 0.0 } else if u > 0.9 { 1.0 } else { u };
                    // Volumes at their loudest would only prove that volumes work.
                    let b = if k.ends_with("level") || k == "input" || k.ends_with("gain") { b.min(0.0).max(a) } else { b };
                    m.insert(k.clone(), json!(a + (b - a) * u));
                } else if d.get("default").is_some_and(Value::is_boolean) {
                    m.insert(k.clone(), json!(u < 0.5));
                }
            }
            e.turn(&m).unwrap();
            // The names of a choice are not listed for a program, so it tries words until one fits.
            for (k, d) in names.iter().filter(|(_, d)| d.get("default").is_some_and(Value::is_string)) {
                let fits: Vec<_> = WORDS.split(' ').filter(|w| e.clone().turn(json!({k.clone(): w}).as_object().unwrap()).is_ok()).collect();
                assert!(fits.len() > 1, "{k} {d}");
                let w = fits[((r.next() * 0.5 + 0.5).min(0.999) * fits.len() as f32) as usize];
                e.turn(json!({k.clone(): w}).as_object().unwrap()).unwrap();
            }
            e.tame();
            let mut buf = part.to_vec();
            let ticks = STEP as f64 / STEPS as f64;
            p.run(&mut buf, &e, &Scene { rate: RATE, bpm: 125.0, pos: (round % 2 == 0).then_some(i as f64 * 4096.0 * ticks), ticks, key: &[] });
            assert!(buf.iter().flatten().all(|v| v.is_finite()), "{:?}", e.changed());
            top = top.max(peak(&buf));
            assert!(top < most, "{top}: {:?}", e.changed());
        }
    }
}
