//! Measures sound, so that an assistant that cannot hear can still judge a mix.

use crate::engine::Rendered;
use crate::model::*;
use serde_json::{Value, json};
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub const BANDS: [(&str, f32, f32); 7] = [
    ("sub 20-60 Hz", 20.0, 60.0),
    ("bass 60-150 Hz", 60.0, 150.0),
    ("low mid 150-500 Hz", 150.0, 500.0),
    ("mid 0.5-2 kHz", 500.0, 2000.0),
    ("presence 2-5 kHz", 2000.0, 5000.0),
    ("treble 5-10 kHz", 5000.0, 10000.0),
    ("air 10-20 kHz", 10000.0, 20000.0),
];

fn db(power: f64) -> f64 {
    ((10.0 * power.max(1e-12).log10()) * 10.0).round() / 10.0
}

/// In place, for a length that is a power of two. `turns` holds a turn of the circle in half as many steps.
pub fn fft(re: &mut [f32], im: &mut [f32], turns: &[(f32, f32)]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let half = len / 2;
        for at in (0..n).step_by(len) {
            for (k, (s, c)) in turns.iter().step_by(n / len).enumerate() {
                let (a, b) = (at + k, at + k + half);
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                (re[a], im[a]) = (re[a] + x, im[a] + y);
            }
        }
        len *= 2;
    }
}

const WINDOW: usize = 8192;
/// Long parts are looked at in this many places, which is plenty for an average.
const LOOKS: usize = 600;
/// Average power at each frequency step.
fn spectrum(x: &[[f32; 2]]) -> Vec<f64> {
    let mut sum = vec![0.0f64; WINDOW / 2];
    let shape: Vec<f32> = (0..WINDOW).map(|i| 0.5 - 0.5 * (TAU * i as f32 / WINDOW as f32).cos()).collect();
    let turns: Vec<_> = (0..WINDOW / 2).map(|k| (-TAU * k as f32 / WINDOW as f32).sin_cos()).collect();
    let (mut re, mut im) = (vec![0.0f32; WINDOW], vec![0.0f32; WINDOW]);
    for at in (0..x.len()).step_by((WINDOW / 2).max(x.len() / LOOKS)) {
        let part = &x[at..x.len().min(at + WINDOW)];
        if part.iter().all(|f| f[0].abs() + f[1].abs() < 1e-5) {
            continue;
        }
        // Two real signals fit in one transform, left in one half and right in the other.
        re.fill(0.0);
        im.fill(0.0);
        for (i, f) in part.iter().enumerate() {
            (re[i], im[i]) = (f[0] * shape[i], f[1] * shape[i]);
        }
        fft(&mut re, &mut im, &turns);
        for (k, s) in sum.iter_mut().enumerate().skip(1) {
            let (a, b) = (k, WINDOW - k);
            *s += (re[a] * re[a] + im[a] * im[a] + re[b] * re[b] + im[b] * im[b]) as f64;
        }
    }
    sum
}

/// How strong each third of an octave is, in dB, at the points of a drawn curve. `None` where nothing is.
pub fn thirds(x: &[[f32; 2]], rate: f32) -> [Option<f32>; crate::eqfilter::POINTS] {
    let s = spectrum(x);
    let step = rate as f64 / WINDOW as f64;
    let top = std::array::from_fn(|i| {
        let edge = |by: f32| crate::eqfilter::point_hz(i as f32 + by) as f64 / step;
        let (a, b) = (edge(-0.5), edge(0.5).min(s.len() as f64 - 1.0));
        // The lowest are narrower than a step, so parts of steps count too.
        let part = |k: usize| ((k as f64 + 0.5).min(b) - (k as f64 - 0.5).max(a)).max(0.0);
        (a.round() as usize..=b.round() as usize).filter(|k| *k < s.len()).map(|k| s[k] * part(k)).sum::<f64>()
    });
    let most = f64::max(top.iter().copied().fold(0.0, f64::max), 1e-9);
    top.map(|v: f64| (v > most * 1e-7).then(|| (10.0 * v.log10()) as f32))
}
/// The curve that turns what was heard into what is wanted, on average without a change of volume.
pub fn toward(heard: &[Option<f32>; crate::eqfilter::POINTS], want: impl Fn(usize) -> Option<f32>, most: f32) -> [f32; crate::eqfilter::POINTS] {
    use crate::eqfilter::{POINTS, point_hz};
    // Below 40 Hz and above 16 kHz a recording has too little to judge by.
    let known: Vec<(usize, f32)> = (0..POINTS)
        .filter(|i| (39.0..16500.0).contains(&point_hz(*i as f32)))
        .filter_map(|i| Some((i, want(i)? - heard[i]?)))
        .collect();
    let loud = known.iter().filter_map(|(i, _)| heard[*i]).fold(-999.0, f32::max);
    // What is far below the rest is not part of the sound, and raising it would only bring up noise.
    let known: Vec<_> = known.into_iter().filter(|(i, _)| heard[*i].is_some_and(|h| h > loud - 30.0)).collect();
    // Averaged over about an octave, or it would flatten the notes that happen to be played.
    let round = |at: usize| {
        let near = known.iter().map(|(i, v)| (0.5f32.powf((*i as f32 - at as f32).powi(2) / 4.0), v));
        let (w, v) = near.fold((0.0, 0.0), |(w, s), (n, v)| (w + n, s + n * v));
        v / w
    };
    let round: Vec<_> = known.iter().map(|k| (k.0, round(k.0))).collect();
    let mid = round.iter().map(|k| k.1).sum::<f32>() / round.len().max(1) as f32;
    let mut out = [0.0; POINTS];
    for (i, out) in out.iter_mut().enumerate() {
        // Beyond what is known the curve runs out softly, or its edge would be heard.
        if let Some((far, v)) = round.iter().map(|(j, v)| (j.abs_diff(i), v)).min_by_key(|n| n.0) {
            *out = (v - mid).clamp(-most, most) * 0.6f32.powi(far as i32);
        }
    }
    out
}
/// How strong each third of an octave is in most finished music, more or less: level up to 100 Hz, then
/// falling by 1.5 dB an octave.
pub fn natural(i: usize) -> f32 {
    -0.5 * (i as f32 - 7.0).max(0.0)
}

/// How the ear weighs a sound: the two filters of ITU-R BS.1770, in the form that fits any sample rate.
pub fn weights(rate: f64) -> [[f64; 5]; 2] {
    let tan = |hz: f64| (std::f64::consts::PI * hz / rate).tan();
    let shelf = {
        let (k, q, top) = (tan(1681.974), 0.707_175, 10f64.powf(3.999_844 / 20.0));
        let (mid, a0) = (top.powf(0.499_667) * k / q, 1.0 + k / q + k * k);
        [
            (top + mid + k * k) / a0,
            2.0 * (k * k - top) / a0,
            (top - mid + k * k) / a0,
            2.0 * (k * k - 1.0) / a0,
            (1.0 - k / q + k * k) / a0,
        ]
    };
    let high = {
        let (k, q) = (tan(38.135), 0.500_327);
        let a0 = 1.0 + k / q + k * k;
        [1.0, -2.0, 1.0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0]
    };
    [shelf, high]
}

/// Weighted for the ear and gated, by ITU-R BS.1770. `None` if it is silent.
pub fn loudness(x: &[[f32; 2]], rate: f32) -> Option<f64> {
    let filters = weights(rate as f64);
    let quarter = (rate * 0.1) as usize;
    let mut parts = vec![0.0f64; x.len() / quarter];
    for c in 0..2 {
        let mut z = [[0.0f64; 2]; 2];
        for (i, f) in x.iter().enumerate().take(parts.len() * quarter) {
            let mut v = f[c] as f64;
            for (q, z) in filters.iter().zip(&mut z) {
                let y = q[0] * v + z[0];
                *z = [q[1] * v - q[3] * y + z[1], q[2] * v - q[4] * y];
                v = y;
            }
            parts[i / quarter] += v * v / quarter as f64;
        }
    }
    // Blocks of 0.4 seconds that overlap by three quarters.
    let blocks: Vec<f64> = match parts.len() {
        0 => return None,
        1..4 => vec![parts.iter().sum::<f64>() / parts.len() as f64],
        _ => parts.windows(4).map(|w| w.iter().sum::<f64>() / 4.0).collect(),
    };
    let lufs = |p: f64| -0.691 + 10.0 * p.max(1e-15).log10();
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    let loud: Vec<f64> = blocks.into_iter().filter(|b| lufs(*b) > -70.0).collect();
    let gate = lufs(mean(&loud)) - 10.0;
    let kept: Vec<f64> = loud.into_iter().filter(|b| lufs(*b) > gate).collect();
    (!kept.is_empty()).then(|| (lufs(mean(&kept)) * 10.0).round() / 10.0)
}

fn peak(x: &[[f32; 2]]) -> f64 {
    let p = x.iter().flatten().fold(0.0f32, |m, s| m.max(s.abs())) as f64;
    db(p * p)
}
fn power(x: &[[f32; 2]]) -> f64 {
    x.iter().map(|f| (f[0] * f[0] + f[1] * f[1]) as f64).sum::<f64>() / (x.len() * 2).max(1) as f64
}

/// The share of the sound in each band, in dB below the whole.
fn bands(spec: &[f64], rate: f32) -> [f64; 7] {
    let hz = |k: usize| k as f32 * rate / WINDOW as f32;
    let all: f64 = spec.iter().sum::<f64>().max(1e-12);
    BANDS.map(|(_, lo, hi)| {
        let s: f64 = spec.iter().enumerate().filter(|(k, _)| (lo..hi).contains(&hz(*k))).map(|x| x.1).sum();
        db(s / all).max(-90.0)
    })
}

/// How much of a bass is buzz: its sound from 400 Hz to 6 kHz, in dB below the whole of it.
#[cfg(test)]
pub fn buzz(x: &[[f32; 2]], rate: f32) -> f64 {
    let spec = spectrum(x);
    let hz = |k: usize| k as f32 * rate / WINDOW as f32;
    let part: f64 = spec.iter().enumerate().filter(|(k, _)| (400.0..6000.0).contains(&hz(*k))).map(|x| x.1).sum();
    db(part / spec.iter().sum::<f64>().max(1e-12))
}

/// How strong each of the twelve notes is, strongest first.
fn notes(spec: &[f64], rate: f32) -> Vec<(usize, f64)> {
    let mut sum = [0.0f64; 12];
    for (k, p) in spec.iter().enumerate().skip(2).take(spec.len() - 4) {
        let hz = k as f32 * rate / WINDOW as f32;
        // Only tops count, so that broad noise does not.
        if !(100.0..1600.0).contains(&hz)
            || *p < spec[k - 1]
            || *p < spec[k + 1]
            || *p < 4.0 * (spec[k - 2] + spec[k + 2])
        {
            continue;
        }
        let key = 69.0 + 12.0 * (hz / 440.0).log2();
        sum[key.round() as usize % 12] += p.sqrt();
    }
    let top = sum.iter().copied().fold(1e-12, f64::max);
    let mut v: Vec<_> = sum.iter().map(|s| (s / top * 100.0).round() / 100.0).enumerate().collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    v
}

/// Everything worth knowing about a stretch of song. `bars` holds the frame where each bar begins.
pub fn report(p: &Project, r: &Rendered, rate: u32, bars: &[usize], from: u32) -> Value {
    let hz = rate as f32;
    let x = &r.master;
    let spec = spectrum(x);
    let split = bands(&spec, hz);
    let whole = loudness(x, hz);
    let side = x.iter().map(|f| ((f[0] - f[1]) * 0.5).powi(2) as f64).sum::<f64>();
    let mid = x.iter().map(|f| ((f[0] + f[1]) * 0.5).powi(2) as f64).sum::<f64>();
    let mut warn: Vec<String> = vec![];
    let mut say = |s: String| warn.push(s);
    let squeeze = -db((r.squeeze as f64).powi(2));

    let measure = |v: &[[f32; 2]]| -> Value {
        let b = bands(&spectrum(v), hz);
        let top = (0..7).max_by(|a, c| b[*a].total_cmp(&b[*c])).unwrap_or(0);
        json!({"loudness": loudness(v, hz), "peak_db": peak(v), "mostly": BANDS[top].0})
    };
    // Every track by itself, a few at a time.
    let all = |tracks: &[Vec<[f32; 2]>], kind: &str, name: &(dyn Fn(usize) -> String + Sync)| -> Vec<Value> {
        let next = AtomicUsize::new(0);
        let work = || {
            let mut done = vec![];
            while let Some((i, v)) = Some(next.fetch_add(1, Relaxed)).and_then(|i| Some((i, tracks.get(i)?))) {
                if power(v) >= 1e-10 {
                    let mut m = measure(v);
                    (m[kind], m["name"]) = (json!(i), json!(name(i)));
                    done.push((i, m));
                }
            }
            done
        };
        let hands = std::thread::available_parallelism().map_or(2, |n| n.get()).min(8);
        let mut v: Vec<(usize, Value)> = std::thread::scope(|s| {
            let jobs: Vec<_> = (0..hands).map(|_| s.spawn(work)).collect();
            jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
        });
        v.sort_by_key(|x| x.0);
        v.into_iter().map(|x| x.1).collect()
    };
    let channels = all(&r.taps.channels, "channel", &|i| p.channels[i].name.clone());
    let inserts = all(&r.taps.inserts, "insert", &|i| p.inserts[i].name.clone());
    match whole {
        None => say("This part is silent.".into()),
        Some(l) if l > -7.0 => say(format!("Very loud at {l} LUFS. Most beats sit between -14 and -8.")),
        Some(l) if l < -20.0 => say(format!(
            "Quiet at {l} LUFS. Most beats sit between -14 and -8. Jazz, film music and ambient belong near this, as their skill says. Otherwise raise the master."
        )),
        _ => {}
    }
    for v in &inserts {
        let (l, top) = (v["loudness"].as_f64().unwrap_or(-99.0), v["peak_db"].as_f64().unwrap_or(-99.0));
        if top > -6.0 && top - l > 14.5 {
            let n = v["name"].as_str().unwrap_or("");
            if crate::styles::is_drum(n) {
                continue;
            }
            say(format!(
                "{n} has short peaks far above its loudness, which use up room. Give it a compressor with comp_attack 0.0005 and ratio 6 or more. Drive would do it too, but makes a bass buzz."
            ));
        }
    }
    if squeeze > 4.0 {
        say(format!(
            "The master is so loud that the safety limiter turns it down by up to {squeeze} dB, which squashes hits. Lower the loudest channels or the master."
        ));
    }
    let low = split[0].max(split[1]);
    if whole.is_some() && low < -14.0 {
        say("There is little bass.".into());
    }
    if whole.is_some() && split[4].max(split[5]) < -34.0 {
        say("There is little treble, so it may sound muffled.".into());
    }
    if split[2] > -2.5 {
        say("Most of the energy is between 150 and 500 Hz, which can sound muddy.".into());
    }
    // Bass that differs between the sides disappears on mono speakers.
    if split[0].max(split[1]) > -12.0 {
        let k = 1.0 - (-TAU * 120.0 / hz).exp();
        let (mut a, mut b, mut s, mut m) = (0.0f32, 0.0f32, 0.0f64, 0.0f64);
        for f in x {
            a += (f[0] - f[1] - a) * k;
            b += (f[0] + f[1] - b) * k;
            s += (a * a) as f64;
            m += (b * b) as f64;
        }
        if s > m * 0.15 {
            say(
                "The bass is wide. Keep it in the middle: use less unison width, or the width effect at 0 on the bass."
                    .into(),
            );
        }
    }
    let by_bar: Vec<_> = bars
        .windows(2)
        .enumerate()
        .map(|(i, w)| {
            let part = x.get(w[0]..w[1].min(x.len())).unwrap_or(&[]);
            json!([from as usize + i, db(power(part))])
        })
        .collect();
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    // Drums ring at pitches that say nothing about the key.
    let mut tuned = vec![[0.0f32; 2]; x.len()];
    for (v, _) in
        (r.taps.channels.iter().zip(&p.channels)).filter(|(_, c)| !matches!(c.instrument, Instrument::Drum(_)))
    {
        for (o, f) in tuned.iter_mut().zip(v) {
            (o[0], o[1]) = (o[0] + f[0], o[1] + f[1]);
        }
    }
    let strong: Vec<_> = notes(&spectrum(&tuned), hz)
        .into_iter()
        .filter(|n| n.1 > 0.12)
        .take(8)
        .map(|(k, s)| json!([N[k], s]))
        .collect();
    json!({
        "seconds": (x.len() as f64 / rate as f64 * 100.0).round() / 100.0,
        "loudness_lufs": whole,
        "peak_db": peak(x),
        "limiter_reduction_db": squeeze,
        "stereo_width": ((side / (mid + side).max(1e-12)) * 100.0).round() / 100.0,
        "bands_db_below_whole": BANDS.iter().zip(split).map(|(b, v)| (b.0.to_string(), json!(v))).collect::<serde_json::Map<_, _>>(),
        "level_by_bar_db": by_bar,
        "strongest_notes": strong,
        "channels_before_effects": channels,
        "inserts_after_effects": inserts,
        "warnings": warn,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_a_known_tone() {
        // A full-scale 997 Hz sine in one channel measures -3.01 LUFS by the standard's own definition.
        let x: Vec<_> = (0..48000 * 3).map(|i| [(i as f32 * TAU * 997.0 / 48000.0).sin(), 0.0]).collect();
        assert!((loudness(&x, 48000.0).unwrap() + 3.0).abs() < 0.11);
        assert!(peak(&x).abs() < 0.1);
        let s = spectrum(&x);
        assert!(bands(&s, 48000.0)[3] > -0.1);
        assert_eq!(notes(&s, 48000.0)[0].0, 11, "997 Hz is a B");
        assert_eq!(loudness(&[[0.0; 2]; 48000], 48000.0), None);
    }
}
