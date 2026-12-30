//! Changes a recording for good, as an audio editor does: cutting parts out, fades, cleaning, new lengths.
//! The result is a new sound; the file it came from is never touched. Places in it, such as cuts, move along.

use crate::dsp::Sample;
use crate::stretch;
use serde::Deserialize;
use std::f32::consts::PI;

/// One step of an edit. Times are in seconds of the recording as it is at that step.
#[derive(Deserialize, Clone, Debug)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// Keeps only this part.
    Keep { from: f32, to: f32 },
    /// Takes this part out.
    Cut { from: f32, to: f32 },
    /// Leaves out the silence at both ends.
    Trim {},
    Silence { from: f32, to: f32 },
    InsertSilence { at: f32, seconds: f32 },
    Repeat { times: usize },
    /// `db` louder, in a part or everywhere.
    Gain { db: f32, #[serde(default)] from: Option<f32>, #[serde(default)] to: Option<f32> },
    /// Brings the loudest point to this many dB below full.
    Normalize { #[serde(default)] peak_db: f32 },
    FadeIn { seconds: f32 },
    FadeOut { seconds: f32 },
    Reverse { #[serde(default)] from: Option<f32>, #[serde(default)] to: Option<f32> },
    /// Moves the wave back to the middle.
    RemoveDc {},
    /// Mends single points that jump out.
    RemoveClicks {},
    /// Takes steady noise away, learnt from a part with only noise, or from the quietest moments.
    RemoveNoise { #[serde(default)] db: Option<f32>, #[serde(default)] from: Option<f32>, #[serde(default)] to: Option<f32> },
    Mono {},
    SwapSides {},
    /// 0 is mono, 1 as it is, 2 wider.
    Width { amount: f32 },
    /// New length and pitch, each without the other.
    Stretch { #[serde(default)] times: Option<f32>, #[serde(default)] semitones: Option<f32> },
    /// Faster and higher together, like tape.
    Tape { semitones: f32 },
    /// Blends its end into its start, so that all of it can go round and round.
    SmoothLoop { seconds: f32 },
}

pub const ABOUT: &str = "keep, cut and silence {from, to}; trim (silence at both ends); insert_silence {at, seconds}; repeat {times}; gain {db, from?, to?}; normalize {peak_db, default 0}; \
fade_in and fade_out {seconds}; reverse {from?, to?}; remove_dc; remove_clicks; remove_noise {db, default 18, from?, to?: a part with only the noise}; mono; swap_sides; width {amount: 0 mono, 1 as it is, 2 wider}; \
stretch {times, semitones} (length and pitch apart); tape {semitones} (both together); smooth_loop {seconds} (blends the end into the start, so that all of it loops)";

/// Longer than this no edit may make a recording, in seconds.
const LONGEST: f32 = 1800.0;

/// Does all steps. `places` are moments of the recording that move along; those that are cut away become NaN.
pub fn run(x: &mut Sample, steps: &[Step], places: &mut [f32]) -> Result<(), String> {
    for (i, s) in steps.iter().enumerate() {
        step(x, s, places).map_err(|e| format!("Step {}: {e}", i + 1))?;
        if x.frames.is_empty() {
            return Err(format!("Step {} leaves nothing of the recording.", i + 1));
        }
        if x.frames.len() as f32 / x.rate > LONGEST {
            return Err(format!("Step {} makes it longer than half an hour.", i + 1));
        }
    }
    x.frames.iter_mut().flatten().for_each(|v| *v = if v.is_finite() { *v } else { 0.0 });
    Ok(())
}

fn step(x: &mut Sample, s: &Step, places: &mut [f32]) -> Result<(), String> {
    let (rate, n) = (x.rate, x.frames.len());
    let secs = n as f32 / rate;
    let part = |a: f32, b: f32| {
        if !(a >= 0.0 && b > a && a < secs) {
            return Err(format!("the part from {a} to {b} s is not in it. It is {secs:.3} s long"));
        }
        let at = |t: f32| ((t * rate).round() as usize).min(n);
        Ok((at(a), at(b)))
    };
    let some = |a: &Option<f32>, b: &Option<f32>| part(a.unwrap_or(0.0), b.unwrap_or(secs));
    let positive = |v: f32| if v > 0.0 && v.is_finite() { Ok(v) } else { Err("a time must be above 0".to_string()) };
    let mut remap = |f: &dyn Fn(f32) -> f32| places.iter_mut().filter(|p| p.is_finite()).for_each(|p| *p = f(*p));
    match s {
        Step::Keep { from, to } => {
            let (a, b) = part(*from, *to)?;
            x.frames.truncate(b);
            x.frames.drain(..a);
            let (a, b) = (a as f32 / rate, b as f32 / rate);
            remap(&|p| if p < a || p > b { f32::NAN } else { p - a });
        }
        Step::Trim {} => {
            let (from, to) = crate::sampling::bounds(x);
            if to > from {
                return step(x, &Step::Keep { from, to }, places);
            }
        }
        Step::Cut { from, to } => {
            let (a, b) = part(*from, *to)?;
            x.frames.drain(a..b);
            // Two milliseconds of both sides fade, so that the seam does not click.
            let near = ((rate * 0.002) as usize).min(a).min(x.frames.len() - a);
            for i in 0..near {
                let g = (i as f32 + 0.5) / near as f32;
                x.frames[a + i] = x.frames[a + i].map(|v| v * (g * PI * 0.5).sin());
                x.frames[a - 1 - i] = x.frames[a - 1 - i].map(|v| v * (g * PI * 0.5).sin());
            }
            let (a, b) = (a as f32 / rate, b as f32 / rate);
            remap(&|p| if p < a { p } else if p < b { f32::NAN } else { p - (b - a) });
        }
        Step::Silence { from, to } => {
            let (a, b) = part(*from, *to)?;
            x.frames[a..b].fill([0.0; 2]);
        }
        Step::InsertSilence { at, seconds } => {
            let long = (positive(*seconds)?.min(LONGEST) * rate) as usize;
            let i = ((at.max(0.0) * rate) as usize).min(n);
            x.frames.splice(i..i, std::iter::repeat_n([0.0; 2], long));
            remap(&|p| if p < *at { p } else { p + seconds });
        }
        Step::Repeat { times } => {
            if !(2..=64).contains(times) || secs * *times as f32 > LONGEST {
                return Err("'times' must be 2 to 64, and the whole at most half an hour".into());
            }
            x.frames = x.frames.repeat(*times);
        }
        Step::Gain { db, from, to } => {
            if !(-100.0..=60.0).contains(db) {
                return Err("'db' must be from -100 to 60".into());
            }
            let (a, b) = some(from, to)?;
            let g = 10f32.powf(db / 20.0);
            x.frames[a..b].iter_mut().flatten().for_each(|v| *v *= g);
        }
        Step::Normalize { peak_db } => {
            let top = x.frames.iter().flatten().fold(0f32, |m, v| m.max(v.abs()));
            if top < 1e-6 {
                return Err("it is silent".into());
            }
            let g = 10f32.powf(peak_db.clamp(-60.0, 0.0) / 20.0) / top;
            x.frames.iter_mut().flatten().for_each(|v| *v *= g);
        }
        Step::FadeIn { seconds } => {
            let long = ((positive(*seconds)? * rate) as usize).clamp(1, n);
            for (i, f) in x.frames[..long].iter_mut().enumerate() {
                *f = f.map(|v| v * i as f32 / long as f32);
            }
        }
        Step::FadeOut { seconds } => {
            let long = ((positive(*seconds)? * rate) as usize).clamp(1, n);
            for (i, f) in x.frames.iter_mut().rev().take(long).enumerate() {
                *f = f.map(|v| v * i as f32 / long as f32);
            }
        }
        Step::Reverse { from, to } => {
            let (a, b) = some(from, to)?;
            x.frames[a..b].reverse();
            let (a, b) = (a as f32 / rate, b as f32 / rate);
            remap(&|p| if (a..=b).contains(&p) { a + b - p } else { p });
        }
        Step::RemoveDc {} => {
            for c in 0..2 {
                let mid = (x.frames.iter().map(|f| f[c] as f64).sum::<f64>() / n as f64) as f32;
                x.frames.iter_mut().for_each(|f| f[c] -= mid);
            }
        }
        Step::RemoveClicks {} => (0..2).for_each(|c| clicks(&mut x.frames, c)),
        Step::RemoveNoise { db, from, to } => {
            let known = if from.is_some() || to.is_some() { Some(some(from, to)?) } else { None };
            noise(x, db.unwrap_or(18.0).clamp(1.0, 60.0), known);
        }
        Step::Mono {} => x.frames.iter_mut().for_each(|f| *f = [(f[0] + f[1]) * 0.5; 2]),
        Step::SwapSides {} => x.frames.iter_mut().for_each(|f| f.swap(0, 1)),
        Step::Width { amount } => {
            let a = amount.clamp(0.0, 4.0) * 0.5;
            x.frames.iter_mut().for_each(|f| {
                let (m, s) = ((f[0] + f[1]) * 0.5, (f[0] - f[1]) * a);
                *f = [m + s, m - s];
            });
        }
        Step::Stretch { times, semitones } => {
            let (t, s) = (times.unwrap_or(1.0), semitones.unwrap_or(0.0));
            if !(0.2..=5.0).contains(&t) || !(-24.0..=24.0).contains(&s) {
                return Err("'times' must be from 0.2 to 5, and 'semitones' from -24 to 24".into());
            }
            if let Some(p) = stretch::Plan::even(x, t as f64, s) {
                *x = p.run(x);
            }
            remap(&|p| p * t);
        }
        Step::Tape { semitones } => {
            if !(-36.0..=36.0).contains(semitones) {
                return Err("'semitones' must be from -36 to 36".into());
            }
            let speed = 2f32.powf(semitones / 12.0);
            // The sampler reads any rate exactly, so only the label has to change. A file needs a whole number.
            *x = crate::dsp::super_sampler::at_speed(x, speed as f64);
            remap(&|p| p / speed);
        }
        Step::SmoothLoop { seconds } => {
            let long = (positive(*seconds)? * rate) as usize;
            if long * 2 > n {
                return Err("the blend can be half of the recording at most".into());
            }
            // What is blended away at the end sounds under the beginning.
            let end = x.frames.split_off(n - long);
            for (i, (f, e)) in x.frames.iter_mut().zip(&end).enumerate() {
                let t = (i as f32 / long as f32 * PI * 0.5).sin_cos();
                *f = [f[0] * t.0 + e[0] * t.1, f[1] * t.0 + e[1] * t.1];
            }
            let last = (n - long) as f32 / rate;
            remap(&|p| if p > last { f32::NAN } else { p });
        }
    }
    Ok(())
}

/// A click is a point, or a few, that its neighbours do not lead to.
fn clicks(x: &mut [[f32; 2]], c: usize) {
    const NEAR: usize = 64;
    const WIDE: usize = 8;
    if x.len() < NEAR * 2 {
        return;
    }
    let bend: Vec<f32> = (0..x.len()).map(|i| if i < 1 || i + 1 >= x.len() { 0.0 } else { (x[i - 1][c] - 2.0 * x[i][c] + x[i + 1][c]).abs() }).collect();
    let mut i = NEAR;
    while i + NEAR < x.len() {
        // Against what is usual around it, itself left out.
        let near = |a: usize, b: usize| bend[a..b].iter().sum::<f32>() / (b - a) as f32;
        if bend[i] > 0.02 && bend[i] > 12.0 * near(i - NEAR, i - 3) && bend[i] > 12.0 * near(i + WIDE + 3, (i + NEAR).max(i + WIDE + 4)) {
            let (a, b) = (i - 2, i + WIDE);
            let (from, to) = (x[a][c], x[b][c]);
            for k in a + 1..b {
                x[k][c] = from + (to - from) * (k - a) as f32 / (b - a) as f32;
            }
            i = b;
        }
        i += 1;
    }
}

/// The tones of a sound, or with `back` the sound of its tones. As long as a power of two.
fn fft(re: &mut [f32], im: &mut [f32], back: bool) {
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
    let mut size = 2;
    while size <= n {
        let half = size / 2;
        let turn = if back { 2.0 } else { -2.0 } * PI / size as f32;
        for k in 0..half {
            let (s, c) = (turn * k as f32).sin_cos();
            for a in (k..n).step_by(size) {
                let b = a + half;
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                (re[a], im[a]) = (re[a] + x, im[a] + y);
            }
        }
        size *= 2;
    }
    if back {
        re.iter_mut().chain(im).for_each(|v| *v /= n as f32);
    }
}

const SIZE: usize = 2048;
/// Splits the sound into its tones, piece by piece, and turns down those no stronger than the noise.
fn noise(x: &mut Sample, by_db: f32, known: Option<(usize, usize)>) {
    let hop = SIZE / 4;
    let win: Vec<f32> = (0..SIZE).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / SIZE as f32).cos()).collect();
    let n = x.frames.len();
    let least = 10f32.powf(-by_db / 20.0);
    let get = |f: &[[f32; 2]], at: i64| -> (Vec<f32>, Vec<f32>) {
        let one = |c: usize| (0..SIZE).map(|i| usize::try_from(at + i as i64).ok().and_then(|k| f.get(k)).map_or(0.0, |f| f[c]) * win[i]).collect::<Vec<f32>>();
        (one(0), one(1))
    };
    let half = SIZE / 2 + 1;
    let starts: Vec<i64> = (-(SIZE as i64 - hop as i64)..n as i64).step_by(hop).collect();
    // Left and right go through together, as the two halves of a complex number.
    let bands = |re: &[f32], im: &[f32], k: usize| {
        let m = (SIZE - k) % SIZE;
        let (a, b, c, d) = (re[k], im[k], re[m], im[m]);
        (((a + c).powi(2) + (b - d).powi(2) + (b + d).powi(2) + (c - a).powi(2)) * 0.25).sqrt()
    };
    let old = x.frames.clone();
    let all: Vec<(Vec<f32>, Vec<f32>)> = starts.iter().map(|at| {
        let (mut re, mut im) = get(&old, *at);
        fft(&mut re, &mut im, false);
        (re, im)
    }).collect();
    let floor: Vec<f32> = (0..half).map(|k| {
        let inside = |at: i64| known.is_none_or(|(a, b)| at >= a as i64 && at + SIZE as i64 <= b as i64);
        let full = |at: i64| at >= 0 && at + SIZE as i64 <= n as i64;
        let mut v: Vec<f32> = starts.iter().zip(&all).filter(|(at, _)| inside(**at) && full(**at)).map(|(_, (re, im))| bands(re, im, k)).collect();
        if v.is_empty() {
            return 0.0;
        }
        v.sort_by(f32::total_cmp);
        if known.is_some() { v[v.len() * 9 / 10] * 1.5 } else { v[v.len() / 10] * 3.0 }
    }).collect();
    let mut out = vec![[0.0f32; 2]; n];
    let mut last = vec![1.0f32; half];
    for (at, (mut re, mut im)) in starts.into_iter().zip(all) {
        let mut gain: Vec<f32> = (0..half).map(|k| ((bands(&re, &im, k) / (floor[k] + 1e-9) - 0.7) / 0.6).clamp(least, 1.0)).collect();
        let raw = gain.clone();
        for k in 0..half {
            // Neighbours agree, and it closes slowly, or single tones would blink.
            let near = &raw[k.saturating_sub(2)..(k + 3).min(half)];
            gain[k] = (near.iter().sum::<f32>() / near.len() as f32).max(last[k] * 0.6).max(least);
        }
        last.clone_from(&gain);
        for k in 0..SIZE {
            let g = gain[k.min(SIZE - k)];
            (re[k], im[k]) = (re[k] * g, im[k] * g);
        }
        fft(&mut re, &mut im, true);
        for i in 0..SIZE {
            if let Some(f) = usize::try_from(at + i as i64).ok().and_then(|k| out.get_mut(k)) {
                // Four overlapping windows, each used twice, add up to one and a half.
                let w = win[i] / 1.5;
                (f[0], f[1]) = (f[0] + re[i] * w, f[1] + im[i] * w);
            }
        }
    }
    x.frames = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(secs: f32) -> Sample {
        Sample { rate: 48000.0, frames: (0..(secs * 48000.0) as usize).map(|i| [(i as f32 * 0.05).sin() * 0.5, (i as f32 * 0.05).sin() * 0.25]).collect() }
    }
    fn steps(t: &str) -> Vec<Step> {
        serde_json::from_str(t).unwrap()
    }
    fn power(x: &[[f32; 2]]) -> f32 {
        x.iter().map(|f| f[0] * f[0]).sum::<f32>() / x.len() as f32
    }

    #[test]
    fn edits_do_what_they_say_and_places_follow() {
        let mut x = tone(2.0);
        let mut p = [0.1, 0.6, 1.0, 1.9];
        run(&mut x, &steps(r#"[{"do": "cut", "from": 0.5, "to": 0.75}, {"do": "insert_silence", "at": 0, "seconds": 0.5}, {"do": "keep", "from": 0.25, "to": 2.0}, {"do": "reverse"}]"#), &mut p).unwrap();
        assert_eq!(x.frames.len(), 84000);
        assert!((p[0] - 1.4).abs() < 1e-4 && p[1].is_nan() && (p[2] - 0.75).abs() < 1e-4 && p[3].is_nan(), "{p:?}");
        assert!(x.frames[72001..].iter().all(|f| f[0] == 0.0), "the silence is at the end now");
        let mut x = tone(1.0);
        run(&mut x, &steps(r#"[{"do": "swap_sides"}, {"do": "normalize", "peak_db": -6}, {"do": "fade_in", "seconds": 0.1}, {"do": "fade_out", "seconds": 0.1}, {"do": "repeat", "times": 3}]"#), &mut []).unwrap();
        let top = x.frames.iter().flatten().fold(0f32, |m, v| m.max(v.abs()));
        assert!((top - 0.5012).abs() < 1e-3 && x.frames.len() == 144000 && x.frames[0][1] == 0.0 && x.frames[24000][1].abs() >= x.frames[24000][0].abs());
        let mut x = tone(1.0);
        run(&mut x, &steps(r#"[{"do": "stretch", "times": 1.5, "semitones": 12}, {"do": "tape", "semitones": -12}]"#), &mut []).unwrap();
        assert!((x.frames.len() as f32 / x.rate - 3.0).abs() < 0.01, "{}", x.frames.len());
        let ups = x.frames[9600..105600].windows(2).filter(|w| w[0][0] < 0.0 && w[1][0] >= 0.0).count();
        assert!((ups as i32 - 764).abs() < 4, "an octave up and down again: {ups}");
        for bad in [r#"[{"do": "cut", "from": 3, "to": 4}]"#, r#"[{"do": "cut", "from": 0, "to": 9}]"#, r#"[{"do": "fade_in", "seconds": -1}]"#, r#"[{"do": "repeat", "times": 1000}]"#] {
            assert!(run(&mut tone(1.0), &steps(bad), &mut []).is_err(), "{bad}");
        }
        assert!(serde_json::from_str::<Vec<Step>>(r#"[{"do": "explode"}]"#).is_err() && serde_json::from_str::<Vec<Step>>(r#"[{"do": "mono", "x": 1}]"#).is_err());
    }

    #[test]
    fn cleaning_takes_only_the_dirt() {
        let clean = tone(2.0);
        let mut x = tone(2.0);
        for i in [9000, 30000, 70000] {
            x.frames[i][0] += 0.6;
            x.frames[i + 1][0] -= 0.4;
        }
        run(&mut x, &[Step::RemoveClicks {}], &mut []).unwrap();
        let far = x.frames.iter().zip(&clean.frames).map(|(a, b)| (a[0] - b[0]).abs()).fold(0f32, f32::max);
        assert!(far < 0.05, "{far}");
        let mut seed = 1u32;
        let mut hiss = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / (1 << 24) as f32 - 0.5
        };
        let mut x = tone(2.0);
        for (i, f) in x.frames.iter_mut().enumerate() {
            let on = if i < 48000 { 0.0 } else { 1.0 };
            *f = [f[0] * on + hiss() * 0.04, f[1] * on + hiss() * 0.04];
        }
        for known in [r#"[{"do": "remove_noise", "from": 0, "to": 0.9}]"#, r#"[{"do": "remove_noise"}]"#] {
            let mut y = Sample { rate: x.rate, frames: x.frames.clone() };
            run(&mut y, &steps(known), &mut []).unwrap();
            let less = 10.0 * (power(&y.frames[5000..40000]) / power(&x.frames[5000..40000])).log10();
            assert!(less < -10.0, "the hiss is {less} dB quieter");
            let kept = 10.0 * (power(&y.frames[55000..90000]) / power(&clean.frames[55000..90000])).log10();
            assert!(kept.abs() < 0.3, "the tone is {kept} dB off");
        }
    }

    #[test]
    fn a_smoothed_loop_has_no_seam() {
        let mut x = Sample { rate: 48000.0, frames: (0..48000).map(|i| [(i as f32 * 0.0317).sin() * 0.5; 2]).collect() };
        run(&mut x, &[Step::SmoothLoop { seconds: 0.25 }], &mut []).unwrap();
        assert_eq!(x.frames.len(), 36000);
        assert!((x.frames[35999][0] - x.frames[0][0]).abs() < 0.03);
    }
}
