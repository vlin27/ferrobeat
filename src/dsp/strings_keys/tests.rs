use super::*;
use crate::bass::{ArpOrder, Riff};
use crate::measured::{Body, Breath};
use crate::motion::{Link, Shape};
use crate::sounds::{FxKind, Settings, put_slot};

const RATE: f32 = 48000.0;
const TICKS: f64 = 0.004;
const STEPS: f64 = STEP as f64 / TICKS;

fn hit(key: u8, secs: f64) -> Hit {
    Hit { key, vel: 1.0, gate: secs * RATE as f64 * TICKS, slide: false, feel: Feel::default() }
}
fn both(s: &StringsKeys, notes: &[(f64, Hit)], secs: f64) -> Vec<[f32; 2]> {
    let n = (secs * RATE as f64) as usize;
    let mut out = vec![[0.0; 2]; n];
    let mut p = StringsPlayer::new(s, RATE);
    let scene = Scene { rate: RATE, bpm: 120.0, pos: None, ticks: TICKS, key: &[] };
    for at in (0..n).step_by(64) {
        let end = (at + 64).min(n);
        for (t, h) in notes {
            let f = (t * RATE as f64).round() as usize;
            if (at..end).contains(&f) {
                p.play(*h, f - at);
            }
        }
        p.render(&mut out[at..end], s, &Beat { rate: RATE, ticks: TICKS, pitch: 0.0 }, &scene);
    }
    out
}
fn mono(s: &StringsKeys, notes: &[(f64, Hit)], secs: f64) -> Vec<f32> {
    both(s, notes, secs).iter().map(|f| f[0]).collect()
}
fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}
fn to_db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}
fn at_hz(x: &[f32], hz: f64) -> f32 {
    let n = x.len() as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
        let a = std::f64::consts::TAU * hz * i as f64 / RATE as f64;
        re += *v as f64 * w * a.cos();
        im += *v as f64 * w * a.sin();
    }
    ((re * re + im * im).sqrt() * 4.0 / n) as f32
}
fn pitch(x: &[f32], guess: f64) -> f64 {
    let (mut best, mut wide) = (guess, 60.0);
    while wide > 0.02 {
        let c = (-10..=10).map(|i| best * 2f64.powf(i as f64 * wide / 10.0 / 1200.0));
        best = c.max_by(|a, b| at_hz(x, *a).total_cmp(&at_hz(x, *b))).unwrap();
        wide /= 4.0;
    }
    best
}
fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}
fn hz(key: f32) -> f64 {
    key_hz(key) as f64
}
fn made(e: Engine, f: impl Fn(&mut StringsKeys)) -> StringsKeys {
    let mut s = StringsKeys::default();
    s.knobs.sound.engine = e;
    s.knobs.struck.human = 0.0;
    f(&mut s);
    s
}
fn string(f: impl Fn(&mut StringsKeys)) -> StringsKeys {
    made(Engine::String, |s| {
        s.knobs.sound.key_even = 1.0;
        f(s);
    })
}

#[test]
fn the_string_is_in_tune_and_fades_as_its_knobs_say() {
    let set: [(&str, fn(&mut StringsKeys)); 7] = [
        ("plain", |_| {}),
        ("dull", |s| s.knobs.string.high_decay = 0.15),
        ("steep", |s| s.knobs.string.steep = 1.0),
        ("stiff", |s| s.knobs.string.stiff = 40.0),
        ("odd", |s| s.knobs.string.odd = true),
        ("second", |s| (s.knobs.string.mix, s.knobs.string.ratio_2, s.knobs.string.detune_2) = (1.0, 1.0, 0.0)),
        ("coupled", |s| (s.knobs.string.couple, s.knobs.string.detune_2) = (0.0, 0.0)),
    ];
    for (name, f) in set {
        for key in [28u8, 45, 60, 76, 91, 100] {
            let s = string(f);
            let x = mono(&s, &[(0.0, hit(key, 9.0))], 2.4);
            let want = hz(key as f32);
            let off = cents(pitch(&x[9600..57600], want), want);
            // How fast the lowest overtone falls, over one second, against the 60 dB in 4 seconds that the knob says.
            let part = |at: usize| to_db(at_hz(&x[at..at + 24000], want));
            let fell = part(24000) - part(72000);
            println!("{name} {key}: {off:.2} cents, fell {fell:.2} dB");
            assert!(off.abs() < 1.0, "{name} {key}: {off} cents");
            assert!((fell - 15.0).abs() < 1.0 || key > 90 && fell < 40.0, "{name} {key}: {fell} dB");
        }
    }
    // The tenth overtone of a stiff string is as sharp as the knob says, and at 4000 Hz it fades as asked.
    let x = mono(&string(|s| s.knobs.string.stiff = 40.0), &[(0.0, hit(48, 9.0))], 1.4);
    let f = hz(48.0);
    let (one, ten) = (pitch(&x[4800..38400], f), pitch(&x[4800..38400], f * 10.0 * 2f64.powf(40.0 / 1200.0)));
    println!("stiff: {}", cents(ten, one * 10.0));
    assert!((cents(ten, one * 10.0) - 40.0).abs() < 4.0);
    let s = string(|s| (s.knobs.string.high_from, s.knobs.string.at) = (hz(48.0) as f32 * 16.0, 0.09));
    let x = mono(&s, &[(0.0, hit(48, 9.0))], 1.0);
    let part = |at: usize| to_db(at_hz(&x[at..at + 9600], f * 16.0));
    let fell = part(2400) - part(12000);
    println!("high: {fell}");
    assert!((fell - 60.0 / 0.7 * 0.2).abs() < 2.0, "{fell}");
}

#[test]
fn the_measured_instruments_are_the_same_as_on_their_own() {
    let s = made(Engine::Struck, |s| s.knobs.struck.body = Body::new("nylon").unwrap());
    let x = both(&s, &[(0.0, hit(52, 0.5))], 1.0);
    let ins = Instrument::Struck(s.knobs.struck);
    let mut v = Voice::ready();
    v.start(0, 52, 1.0, 0.5 * RATE as f64, 0, 1);
    let mut y = vec![[0.0; 2]; 48000];
    for p in y.chunks_mut(64).take_while(|_| true) {
        if v.active {
            v.render(p, &Play { ins: &ins, sample: None, rate: RATE, ticks: 1.0, pitch: 0.0 });
        }
    }
    let f = hz(52.0);
    for k in 1..12 {
        let side = |x: &[[f32; 2]]| to_db(at_hz(&x[2400..14400].iter().map(|v| v[0] + v[1]).collect::<Vec<_>>(), f * k as f64));
        if side(&y) < -75.0 {
            continue;
        }
        assert!((side(&x) - side(&y)).abs() < 0.5, "{k}: {} {}", side(&x), side(&y));
    }
}

fn keys(hits: &[u8], f: impl Fn(&mut PlaySettings)) -> Vec<(i32, i8)> {
    let mut p = PlaySettings { style: Style::Guitar, ..PlaySettings::default() };
    f(&mut p);
    let h: Vec<Hit> = hits.iter().map(|k| hit(*k, 1.0)).collect();
    let l = lay(&h, &p);
    l.tone[..l.n].iter().map(|t| (t.key as i32, t.string)).collect()
}

#[test]
fn chords_are_held_as_a_guitarist_holds_them() {
    let only = |v: Vec<(i32, i8)>| v.iter().map(|x| x.0).collect::<Vec<_>>();
    // The first chords everybody learns.
    assert_eq!(only(keys(&[60, 64, 67], |_| {})), [48, 52, 55, 60, 64], "C");
    assert_eq!(only(keys(&[55, 59, 62], |_| {})), [43, 47, 50, 55, 59, 67], "G");
    assert_eq!(only(keys(&[52, 56, 59], |_| {})), [40, 47, 52, 56, 59, 64], "E");
    assert_eq!(only(keys(&[57, 60, 64], |_| {})), [45, 52, 57, 60, 64], "A minor");
    assert_eq!(only(keys(&[50, 54, 57], |_| {})), [50, 57, 62, 66], "D");
    assert_eq!(only(keys(&[52, 55, 59], |_| {})), [40, 47, 52, 55, 59, 64], "E minor");
    // One key is enough with a chord, and further up the neck there are no open strings.
    assert_eq!(only(keys(&[60], |p| p.chord = Chord::Major)), [48, 52, 55, 60, 64]);
    assert!(keys(&[57], |p| (p.chord, p.fret) = (Chord::Major, 5.0)).iter().all(|(k, s)| k - Tuning::Guitar.strings()[*s as usize] as i32 >= 5));
    assert_eq!(keys(&[40], |p| p.chord = Chord::Power), [(40, 0), (47, 1), (52, 2)]);
    assert_eq!(keys(&[62], |p| p.chord = Chord::Scale)[0].0 % 12, 2);
    assert!(keys(&[62], |p| p.chord = Chord::Scale).iter().all(|k| [2, 5, 9].contains(&(k.0 % 12))), "D minor in C");
    assert_eq!(only(keys(&[60, 64, 67], |p| p.tuning = Tuning::Ukulele)), [60, 64, 67, 72]);
    assert_eq!(only(keys(&[60, 64, 67], |p| p.style = Style::AsPlayed)), [60, 64, 67]);
    for t in [Tuning::Guitar, Tuning::Bass, Tuning::Banjo, Tuning::Sitar, Tuning::Violin] {
        for root in 40..72 {
            assert!(!keys(&[root, root + 4, root + 7], |p| p.tuning = t).is_empty());
        }
    }
}

/// When something new begins, in thousandths of a second.
fn starts(x: &[f32]) -> Vec<f64> {
    let mut v = vec![];
    let (mut before, mut last) = (0.0f32, -1000.0);
    for (i, w) in x.chunks(48).enumerate() {
        let now = w.iter().fold(0f32, |m, v| m.max(v.abs()));
        if now > before * 1.5 + 0.003 && i as f64 - last > 12.0 {
            v.push(i as f64);
            last = i as f64;
        }
        before = before.max(now) * 0.93;
    }
    v
}

#[test]
fn strums_patterns_and_picking_keep_time() {
    let chord = [(0.0, hit(60, 3.0)), (0.0, hit(64, 3.0)), (0.0, hit(67, 3.0))];
    let dry = |f: fn(&mut StringsKeys)| {
        made(Engine::String, |s| {
            s.knobs.play.articulation = Art::Dead;
            (s.knobs.play.style, s.knobs.play.strum) = (Style::Guitar, 0.05);
            f(s);
        })
    };
    let x = mono(&dry(|_| {}), &chord, 0.5);
    let t = starts(&x);
    assert_eq!(t.len(), 5, "{t:?}");
    assert!(t.iter().enumerate().all(|(i, x)| (x - t[0] - i as f64 * 50.0).abs() <= 5.0) && t[0] < 8.0, "{t:?}");
    // Up strokes begin with the thin strings and leave out the thick ones.
    let x = mono(&dry(|s| s.knobs.play.stroke = Stroke::Up), &chord, 0.5);
    let t = starts(&x);
    assert_eq!(t.len(), 3, "{t:?}");
    assert!(at_hz(&x[..2400], hz(64.0)) > at_hz(&x[..2400], hz(55.0)) * 3.0);
    // A rhythm, with every string of the chord picked in turn.
    let mut s = dry(|s| {
        s.line.mode = PlayMode::Arp;
        s.line.order = ArpOrder::Up;
        s.patterns = vec![Riff::read("0").unwrap()];
    });
    let x = mono(&s, &chord, 1.4);
    let step = STEPS / 48.0;
    let t = starts(&x);
    assert!(t.len() >= 6 && t.iter().enumerate().all(|(i, x)| (x - t[0] - i as f64 * step).abs() <= 5.0), "{step} {t:?}");
    for (i, k) in [48, 52, 55, 60, 64, 48].into_iter().enumerate() {
        let a = (i as f64 * STEPS) as usize;
        let w = &x[a..a + 5000];
        // The lowest that is clearly there, because the others can be its overtones.
        let most = [48, 52, 55, 60, 64].map(|k| at_hz(w, hz(k as f32))).into_iter().fold(0.0, f32::max);
        let best = [48, 52, 55, 60, 64].into_iter().find(|k| at_hz(w, hz(*k as f32)) > most * 0.4);
        assert_eq!(best, Some(k), "string {i}");
    }
    s.line.mode = PlayMode::Pattern;
    s.knobs.play.strum = 0.0;
    s.patterns = vec![Riff::read("0 - 0 0").unwrap()];
    let t = starts(&mono(&s, &chord, 1.3));
    let want: Vec<f64> = [0.0, 2.0, 3.0, 4.0, 6.0, 7.0, 8.0, 10.0].iter().map(|v| v * step).take_while(|t| *t < 1300.0).collect();
    assert!(t.iter().zip(&want).all(|(a, b)| (a - t[0] - b).abs() <= 5.0) && t.len() == want.len(), "{t:?} {want:?}");
}

#[test]
fn keys_hold_as_they_should() {
    let loud = |s: &StringsKeys, n: &[(f64, Hit)], at: f64| {
        let x = mono(s, n, at + 0.1);
        to_db(rms(&x[(at * 48000.0) as usize..]))
    };
    let organ = |f: fn(&mut StringsKeys)| made(Engine::Organ, f);
    let one = [(0.0, hit(60, 0.2))];
    assert!(loud(&organ(|_| {}), &one, 0.5) < -100.0);
    assert!(loud(&organ(|s| s.knobs.sound.pedal = 1.0), &one, 0.5) > -40.0, "the pedal holds");
    let latch = organ(|s| s.knobs.play.latch = true);
    assert!(loud(&latch, &one, 0.5) > -40.0, "latched");
    let x = mono(&latch, &[(0.0, hit(60, 0.2)), (0.6, hit(67, 0.2))], 1.2);
    assert!(at_hz(&x[48000..], hz(60.0)) < at_hz(&x[48000..], hz(67.0)) * 0.05, "until the next one");
    // A switch makes no sound but changes what follows.
    let sw = made(Engine::Struck, |s| (s.knobs.play.switches, s.knobs.struck.body) = (true, Body::new("steel").unwrap()));
    assert!(rms(&mono(&sw, &[(0.0, hit(2, 0.3))], 0.5)) == 0.0);
    let plain = loud(&sw, &[(0.1, hit(52, 1.0))], 0.6);
    let dead = loud(&sw, &[(0.0, hit(2, 0.1)), (0.1, hit(52, 1.0))], 0.6);
    let back = loud(&sw, &[(0.0, hit(2, 0.02)), (0.05, hit(0, 0.02)), (0.1, hit(52, 1.0))], 0.6);
    assert!(dead < plain - 40.0 && (back - plain).abs() < 1.0, "{plain} {dead} {back}");
    // One string, one note.
    let g = |on: bool| {
        let mut s = made(Engine::Struck, |s| s.knobs.struck.body = Body::new("steel").unwrap());
        s.knobs.play.one_per_string = on;
        let x = mono(&s, &[(0.0, hit(40, 2.0)), (0.3, hit(43, 2.0))], 0.9);
        at_hz(&x[24000..], hz(40.0))
    };
    assert!(g(true) < g(false) * 0.01);
    // One note at a time slides from one to the next and goes back.
    let mut s = organ(|s| (s.knobs.sound.voicing, s.knobs.sound.glide) = (Voicing::Legato, 0.1));
    s.knobs.organ.bar_16 = 0.0;
    let n = [(0.0, hit(60, 2.0)), (0.5, hit(72, 0.5))];
    let x = mono(&s, &n, 1.6);
    assert!(at_hz(&x[31200..45000], hz(72.0)) > 0.02 && at_hz(&x[31200..45000], hz(60.0)) < at_hz(&x[31200..45000], hz(72.0)) * 0.3);
    assert!(at_hz(&x[60000..72000], hz(60.0)) > at_hz(&x[60000..72000], hz(72.0)));
    s.knobs.sound.voicing = Voicing::Poly;
    // Bends reach every note of a chord.
    let slide = Hit { slide: true, ..hit(62, 0.05) };
    let mut b = organ(|s| (s.knobs.organ.rotor, s.knobs.organ.bar_16, s.knobs.organ.bar_5) = (0.0, 0.0, 0.0));
    b.knobs.sound.velocity = 0.5;
    let x = mono(&b, &[(0.0, hit(60, 2.0)), (0.0, hit(64, 2.0)), (0.3, slide)], 1.0);
    assert!(at_hz(&x[24000..], hz(62.0)) > 0.02 && at_hz(&x[24000..], hz(66.0)) > 0.02 && at_hz(&x[24000..], hz(64.0)) < 0.005);
}

#[test]
fn doubles_harmonies_and_tuning_are_exact() {
    let base = |f: fn(&mut StringsKeys)| string(move |s| {
        s.knobs.string.pluck = -10.0;
        f(s);
    });
    let n = [(0.0, hit(60, 3.0))];
    let s = base(|s| (s.knobs.play.double_level, s.knobs.play.double_pitch, s.knobs.play.double_time) = (0.0, 10.0, 0.0));
    let x = both(&s, &n, 1.3);
    let (l, r): (Vec<f32>, Vec<f32>) = x[4800..60000].iter().map(|v| (v[0], v[1])).unzip();
    assert!(cents(pitch(&l, hz(60.0)), hz(60.0)).abs() < 0.6 && (cents(pitch(&r, hz(60.0)), hz(60.0)) - 10.0).abs() < 0.6);
    let s = base(|s| (s.knobs.play.harmony_level, s.knobs.play.harmony) = (0.0, 7.0));
    let x = mono(&s, &n, 1.0);
    assert!((to_db(at_hz(&x[4800..], hz(67.0))) - to_db(at_hz(&x[4800..], hz(60.0)))).abs() < 3.0);
    let far = |f: fn(&mut StringsKeys), key: u8| {
        let x = mono(&base(f), &[(0.0, hit(key, 3.0))], 1.3);
        cents(pitch(&x[4800..], hz(key as f32)), hz(key as f32))
    };
    assert!((far(|s| s.knobs.sound.tune = 0.25, 60) - 25.0).abs() < 0.6);
    assert!((far(|s| s.knobs.sound.key_stretch = 20.0, 84) - 10.0).abs() < 0.8 && (far(|s| s.knobs.sound.key_stretch = 20.0, 36) + 10.0).abs() < 0.8);
    let m = far(|s| s.knobs.sound.key_mistune = 20.0, 61);
    assert!(m.abs() < 20.5 && (m - far(|s| s.knobs.sound.key_mistune = 20.0, 61)).abs() < 0.1 && (m - far(|s| s.knobs.sound.key_mistune = 20.0, 62)).abs() > 0.5);
    // Harmonics leave only every second or third overtone.
    for e in [Engine::Struck, Engine::String] {
        let s = made(e, |s| {
            s.knobs.struck.body = Body::new("nylon").unwrap();
            (s.knobs.play.articulation, s.knobs.play.harmonic) = (Art::Harmonic, 3.0);
        });
        let x = mono(&s, &[(0.0, hit(45, 3.0))], 0.8);
        let f = hz(45.0);
        println!("{e:?} {:?}", [1.0, 2.0, 3.0, 4.0, 6.0].map(|k| to_db(at_hz(&x[4800..], f * k))));
        assert!(at_hz(&x[4800..], f * 3.0) > at_hz(&x[4800..], f) * 5.0 && at_hz(&x[4800..], f * 3.0) > at_hz(&x[4800..], f * 2.0) * 5.0, "{e:?}");
    }
}

/// A sound that reaches as many parts as one sound can.
fn rich(e: Engine) -> StringsKeys {
    let mut s = made(e, |s| {
        let b = &mut s.shared;
        (b.amp.on, b.rotary.on, b.wah.on, b.talk.on) = (true, true, true, true);
        (b.talk.mouth, b.talk.ring, b.body.mix, b.body.shape) = (0.3, 0.2, 0.3, BodyShape::Own);
        (b.sympathy.level, b.amp.howl, b.amp.gate, b.amp.power, b.amp.sag) = (-12.0, 0.3, -50.0, 6.0, 0.3);
        (b.wah.wave, b.wah.touch, b.amp.howl_rise) = (0.3, 0.3, 0.3);
        let k = &mut s.knobs;
        (k.sound.glide, k.sound.sustain, k.sound.vibrato, k.sound.glide_always) = (0.05, 0.7, 10.0, true);
        (k.sound.sweep_pitch, k.sound.glide_by_distance, k.sound.vibrato_delay, k.sound.decay) = (2.0, 0.3, 0.05, 0.3);
        (k.play.style, k.play.up_softer, k.play.stroke) = (Style::Strum, 0.2, Stroke::Alternate);
        (k.play.pick_noise, k.play.release_noise, k.play.slide_noise, k.play.double_level, k.play.harmony_level) = (-30.0, -25.0, -15.0, -6.0, -6.0);
        (k.play.human_loud, k.play.human_pitch, k.play.human_time) = (0.2, 3.0, 0.002);
        (k.pickup.coil, k.pickup.mix, k.pickup.feedback, k.pickup.tone) = (Coil::Single, 0.5, 0.2, 0.7);
        let t = &mut k.string;
        (t.mix, t.couple, t.noise, t.push_sustain, t.push_drive, t.high_cut_env, t.high_cut_sustain, t.low_cut) = (0.5, 0.3, -15.0, 0.4, 6.0, 1.0, 0.3, 60.0);
        (t.tension, t.buzz, t.stiff, t.steep, t.noise_rate) = (15.0, 0.2, 8.0, 0.3, 8000.0);
        let t = &mut k.struck;
        (t.damping, t.detune, t.octave, t.vibrato, t.trem_depth, t.bend, t.roll, t.wah, t.drive, t.amp, t.position) = (0.1, 6.0, 0.3, 8.0, 0.3, 1.0, 7.0, 0.3, 0.2, 0.3, 0.2);
        let t = &mut k.held;
        (t.players, t.swell, t.scoop, t.tremolo, t.growl, t.octave, t.drive, t.accent, t.vib_delay) = (3.0, 0.3, 1.0, 0.3, 0.3, 0.3, 0.2, 0.4, 0.05);
        let t = &mut k.organ;
        (t.percussion, t.bar_4, t.bar_2, t.bar_1, t.bar_2_23, t.bar_1_35, t.bar_1_13, t.vibrato) = (0.4, 4.0, 4.0, 4.0, 4.0, 4.0, 4.0, 0.3);
    });
    put_slot(&mut s.fx, 0, FxKind::Drive);
    s.patterns = vec![Riff::read("0! 0~ 3^1 0").unwrap()];
    s
}

fn differ(a: &[[f32; 2]], b: &[[f32; 2]]) -> f32 {
    let d: f32 = a.iter().zip(b).map(|(a, b)| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sum();
    let all: f32 = a.iter().flatten().map(|v| v * v).sum();
    (d / all.max(1e-12)).sqrt()
}

fn phrase() -> Vec<(f64, Hit)> {
    let soft = |k, s, v| Hit { vel: v, ..hit(k, s) };
    let mut v = vec![(0.0, soft(45, 0.35, 0.8)), (0.0, soft(52, 0.35, 0.8)), (0.2, soft(76, 0.3, 0.5))];
    v.push((0.3, Hit { slide: true, ..hit(78, 0.05) }));
    v
}

#[test]
fn every_knob_does_something() {
    let engines = [Engine::Struck, Engine::Held, Engine::Organ, Engine::String];
    let first: Vec<_> = engines.iter().map(|e| (rich(*e), both(&rich(*e), &phrase(), 0.9))).collect();
    let mut all = Knobs::names();
    all.extend(Shared::names());
    let run = |name: &String| -> Option<String> {
        let which = match name.split_once('.').map_or("", |x| x.0) {
            "held" => 1,
            "organ" => 2,
            "string" => 3,
            _ => 0,
        };
        let (base, plain) = &first[which];
        let mut s = base.clone();
        let mut plain = plain.clone();
        // Some need the right company.
        let mut again = true;
        match name.as_str() {
            "organ.fast_rate" => s.knobs.organ.fast = true,
            "rotary.fast_rate" | "rotary.ramp" => {
                s.shared.rotary.speed = 0.5;
                s.motion.lfo[0].rate = 4.0;
                s.motion.links = vec![Link { from: Source::Lfo1, by: Source::Always, to: "rotary.speed".into(), amount: 1.0 }];
            }
            "play.strum_even" | "play.up_softer" => (s.knobs.play.style, s.knobs.play.chord) = (Style::Strum, Chord::Major),
            "string.steep" => (s.knobs.string.high_cut, s.knobs.pickup.coil, s.shared.amp.on, s.shared.wah.on) = (20000.0, Coil::None, false, false),
            "accent" => s.line.mode = PlayMode::Pattern,
            "sweep_round" | "sweep_pitch" => s.line.mode = PlayMode::Pattern,
            "voices" | "play.fret" | "play.home" => (s.knobs.play.style, s.knobs.play.chord) = (Style::Guitar, Chord::Scale),
            "play.hard_from" => s.knobs.play.hard_articulation = Art::Dead,
            "play.switch_key" => (s.knobs.play.switches, s.knobs.play.switch_key) = (true, 40.0),
            "play.mute" => s.knobs.play.articulation = Art::Muted,
            "play.harmonic" => s.knobs.play.articulation = Art::Harmonic,
            "play.slide_from" => (s.knobs.play.articulation, s.knobs.sound.glide) = (Art::SlideIn, 0.0),
            "play.tremolo_rate" => s.knobs.play.articulation = Art::Tremolo,
            "play.swell_time" => s.knobs.play.articulation = Art::Swell,
            "play.fall_by" => s.knobs.play.articulation = Art::Fall,
            "play.fret_noise" => s.knobs.play.pick_noise = -60.0,
            "key_even" | "string.level" => {}
            n if n.starts_with("play.strum") => s.knobs.play.style = Style::Guitar,
            _ => again = false,
        }
        if again {
            plain = both(&s, &phrase(), 0.9);
        }
        let (now, r) = s.knob(name).map(|(v, r)| (*v, r)).unwrap();
        let t = r.height(now);
        let to = if t > 0.5 { r.lo } else { r.hi };
        *s.knob(name).unwrap().0 = to;
        let x = both(&s, &phrase(), 0.9);
        if !x.iter().flatten().all(|v| v.is_finite() && v.abs() < 20.0) {
            return Some(format!("{name} breaks the sound"));
        }
        let d = differ(&plain, &x);
        (d < 0.002).then(|| format!("{name} does nothing: {d}"))
    };
    let bad: Vec<String> = std::thread::scope(|t| {
        let r: Vec<_> = all.chunks(all.len().div_ceil(4)).map(|l| t.spawn(move || l.iter().filter_map(run).collect::<Vec<_>>())).collect();
        r.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn nothing_clicks_or_blows_up() {
    for e in [Engine::Struck, Engine::Held, Engine::Organ, Engine::String] {
        for art in Art::ALL {
            let mut s = made(e, |s| s.knobs.held.body = Breath::new("cellos").unwrap());
            s.knobs.play.articulation = *art;
            for key in [0u8, 24, 60, 100, 127] {
                let x = both(&s, &[(0.0, hit(key, 0.3)), (0.35, hit(key, 0.1))], 2.0);
                let top = x.iter().flatten().fold(0f32, |m, v| m.max(v.abs()));
                assert!(top.is_finite() && top < 1.6, "{e:?} {art:?} {key}: {top}");
            }
            let loud = rms(&mono(&s, &[(0.0, hit(48, 0.5))], 0.5));
            assert!(loud > 1e-4, "{e:?} {art:?} is silent");
        }
        // It ends, and then costs nothing.
        let s = made(e, |_| {});
        let mut p = StringsPlayer::new(&s, RATE);
        let scene = Scene { rate: RATE, bpm: 120.0, pos: None, ticks: TICKS, key: &[] };
        p.play(hit(60, 0.2), 0);
        let mut n = 0;
        while p.busy() && n < 48000 * 6 {
            let mut o = [[0.0; 2]; 64];
            p.render(&mut o, &s, &Beat { rate: RATE, ticks: TICKS, pitch: 0.0 }, &scene);
            n += 64;
        }
        assert!(n < 48000 * 5, "{e:?} never ends");
        // Panic and stop work in the middle of a chord.
        p.play(Hit { gate: f64::INFINITY, ..hit(60, 0.0) }, 0);
        let mut o = [[0.0; 2]; 64];
        (0..99).for_each(|_| p.render(&mut o, &s, &Beat { rate: RATE, ticks: TICKS, pitch: 0.0 }, &scene));
        p.silence();
        (0..299).for_each(|_| {
            o = [[0.0; 2]; 64];
            p.render(&mut o, &s, &Beat { rate: RATE, ticks: TICKS, pitch: 0.0 }, &scene)
        });
        assert!(!p.busy() && o.iter().flatten().all(|v| v.abs() < 1e-3), "{e:?}");
    }
    for rate in [22050.0, 96000.0, 192000.0] {
        for e in [Engine::Struck, Engine::Held, Engine::Organ, Engine::String] {
            let s = rich(e);
            let mut p = StringsPlayer::new(&s, rate);
            let scene = Scene { rate, bpm: 120.0, pos: None, ticks: TICKS, key: &[] };
            [12, 60, 110].iter().for_each(|k| p.play(hit(*k, 1.0), 5));
            for _ in 0..500 {
                let mut o = [[0.0; 2]; 128];
                p.render(&mut o, &s, &Beat { rate, ticks: TICKS, pitch: 0.0 }, &scene);
                assert!(o.iter().flatten().all(|v| v.is_finite() && v.abs() < 20.0), "{e:?} at {rate}");
            }
        }
    }
}

#[test]
fn the_characters_and_amplifiers_are_about_as_loud_and_not_the_same() {
    let chord = [(0.0, hit(45, 1.4)), (0.0, hit(52, 1.4)), (0.0, hit(57, 1.4))];
    let steel = |f: &dyn Fn(&mut StringsKeys)| {
        let mut s = made(Engine::Struck, |s| s.knobs.struck.body = Body::new("eguitar").unwrap());
        f(&mut s);
        both(&s, &chord, 1.0)
    };
    let loud = |x: &[[f32; 2]]| to_db(rms(&x.iter().map(|v| v[0]).collect::<Vec<_>>()));
    let sets: [(&str, fn(&mut StringsKeys, Character)); 3] = [
        ("tone", |s, c| s.knobs.sound.tone_character = c),
        ("filter", |s, c| (s.knobs.sound.filter_character, s.knobs.pickup.coil, s.shared.wah.on) = (c, Coil::Double, true)),
        ("drive", |s, c| (s.knobs.sound.drive_character, s.shared.amp.on, s.shared.amp.kind, s.shared.amp.drive) = (c, true, AmpKind::Stack, 24.0)),
    ];
    let mut bad = vec![];
    for (name, set) in sets {
        let all: Vec<_> = Character::ALL.iter().map(|c| steel(&|s| set(s, *c))).collect();
        for (c, x) in Character::ALL.iter().zip(&all).skip(1) {
            let (off, d) = (loud(x) - loud(&all[0]), differ(&all[0], x));
            println!("{name} {c:?}: {off:.2} dB, differs {d:.3}");
            if off.abs() > 1.0 || d < 0.03 {
                bad.push(format!("{name} {c:?}: {off} dB, {d}"));
            }
        }
    }
    let clean = loud(&steel(&|_| {}));
    for k in AmpKind::ALL {
        let at = |d: f32| loud(&steel(&|s| (s.shared.amp.on, s.shared.amp.kind, s.shared.amp.drive) = (true, *k, d)));
        let v = [at(0.0), at(12.0), at(30.0), at(50.0)];
        println!("{k:?}: {:?} against {clean:.1}", v.map(|x| (x * 10.0).round() / 10.0));
        if v.iter().any(|x| (x - clean).abs() > 6.0) {
            bad.push(format!("{k:?}: {v:?}"));
        }
    }
    for c in Cabinet::ALL {
        println!("{c:?}: {:.1}", loud(&steel(&|s| (s.shared.amp.on, s.shared.amp.kind, s.shared.amp.drive, s.shared.amp.cabinet) = (true, AmpKind::Lead, 24.0, *c))));
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn links_reach_every_part() {
    let n = [(0.0, hit(52, 0.8))];
    for e in [Engine::Struck, Engine::String] {
        let mut base = rich(e);
        base.motion.lfo[0].shape = Shape::Square;
        base.motion.lfo[0].steps = 1.0;
        let plain = both(&base, &n, 0.6);
        for to in ["struck.tone", "string.high_cut", "level", "play.slide_noise", "pickup.position", "body1.hz", "wah.position", "amp.drive", "rotary.depth", "sympathy.level", "fx1.drive", "lfo1.steps"] {
            if e == Engine::Struck && to.starts_with("string") || e == Engine::String && to.starts_with("struck") || to == "play.slide_noise" {
                continue;
            }
            let mut s = base.clone();
            s.motion.links = vec![Link { from: Source::Lfo1, by: Source::Always, to: to.into(), amount: 0.5 }];
            if to == "lfo1.steps" {
                s.motion.links.push(Link { from: Source::Lfo1, by: Source::Always, to: "level".into(), amount: 0.5 });
            }
            assert!(crate::strings_keys::linkable(to) || to.starts_with("lfo"));
            assert!(differ(&plain, &both(&s, &n, 0.6)) > 0.01, "{e:?} {to}");
        }
    }
}

#[test]
fn speed() {
    let secs = 4.0;
    let chord: Vec<_> = [40u8, 47, 52, 56, 59, 64].iter().map(|k| (0.0, hit(*k, 9.0))).collect();
    let mut plain: Vec<(&str, StringsKeys)> = [Engine::Struck, Engine::Held, Engine::Organ, Engine::String].map(|e| ("plain", made(e, |_| {}))).into();
    plain.push(("amp", made(Engine::Struck, |s| (s.shared.amp.on, s.shared.amp.kind, s.knobs.struck.body) = (true, AmpKind::Modern, Body::new("eguitar").unwrap()))));
    plain.push(("rich", rich(Engine::Struck)));
    for (name, s) in &plain {
        let t = std::time::Instant::now();
        both(s, &chord, secs);
        println!("{name} {:?}: {:.1}% of a core for six notes", s.knobs.sound.engine, t.elapsed().as_secs_f64() / secs * 100.0);
    }
}

#[test]
fn levels() {
    for (e, body) in [(Engine::Struck, "grand"), (Engine::Struck, "steel"), (Engine::Struck, "nylon"), (Engine::Struck, "eguitar"), (Engine::Organ, ""), (Engine::String, "")] {
        for key in [12u8, 24, 36, 48, 60, 72, 84, 96] {
            let s = made(e, |s| {
                if let Some(b) = Body::new(body) {
                    s.knobs.struck.body = b;
                }
            });
            let x = mono(&s, &[(0.0, hit(key, 1.0))], 1.0);
            print!("{body} {key}: {:.1} peak {:.2} | ", to_db(rms(&x)), x.iter().fold(0f32, |m, v| m.max(v.abs())));
        }
        println!("{e:?}");
    }
}
