//! Finds out what is in a recording: where it starts, how loud it is, its note, its tempo and its hits.
//! And what Ferrobeat can make a new recording of.

use crate::dsp::Sample;
use crate::model::*;
use crate::notes::key_name;
use crate::stretch;
use serde_json::{Value, json};

/// Something of the song to turn into a sound file.
#[derive(Clone, Debug)]
pub struct Grab {
    pub from: Part,
    /// Only this channel, or only this insert. Neither is everything, as it leaves the master.
    pub channel: Option<usize>,
    pub insert: Option<usize>,
    /// With the mixer's effects. Without them, only for a channel.
    pub effects: bool,
    /// Let the last notes and echoes ring out. A part of the song always ends on time.
    pub tail: bool,
    pub name: String,
}
#[derive(Clone, Debug)]
pub enum Part {
    /// Where in the song and how much of it, in bars.
    Song(f64, f64),
    Pattern(usize),
    /// Notes together, for so many ticks.
    Keys(Vec<u8>, u32),
}

impl Grab {
    /// Changes a copy of the song so that only the wanted part of it sounds.
    /// Returns the pattern to play, or None for the playlist.
    pub fn prepare(&self, p: &mut Project) -> Option<usize> {
        let pattern = match &self.from {
            Part::Song(..) => None,
            Part::Pattern(i) => Some(*i),
            Part::Keys(keys, len) => {
                let i = p.add_pattern();
                p.patterns[i].steps = len.div_ceil(STEP).clamp(1, 256);
                if let Some(ch) = self.channel {
                    p.patterns[i].notes[ch] = keys.iter().map(|k| Note::new(0, *len, *k, 0.9)).collect();
                }
                Some(i)
            }
        };
        if let Some(i) = self.channel {
            p.audio.clear();
            for (n, c) in p.channels.iter_mut().enumerate() {
                (c.solo, c.mute) = (n == i, n != i);
            }
            if !self.effects {
                (p.channels[i].volume, p.channels[i].pan) = (1.0, 0.0);
            }
            // Ducking and automation of others do not matter, but a solo elsewhere would silence this.
            p.inserts.iter_mut().for_each(|x| (x.solo, x.mute) = (false, false));
        }
        if let Some(i) = self.insert {
            for (n, x) in p.inserts.iter_mut().enumerate() {
                x.solo = n == i;
            }
            p.inserts[i].mute = false;
        }
        if self.channel.is_some() || self.insert.is_some_and(|i| i > 0) {
            // What the master does is for the whole song, and would be done twice.
            p.inserts[0] = Insert { volume: 1.0, ..Insert::new(0) };
        }
        pattern
    }
    /// The ticks to render, or None to go on until it is silent.
    pub fn part(&self, p: &Project) -> Option<(f64, f64)> {
        match &self.from {
            Part::Song(from, bars) => Some((from * p.meter.bar() as f64, (from + bars) * p.meter.bar() as f64)),
            Part::Pattern(_) if self.tail => None,
            Part::Pattern(i) => Some((0.0, p.patterns[*i].len() as f64)),
            Part::Keys(..) => None,
        }
    }
    /// The channel that plays it. A part in time follows the tempo from then on.
    pub fn sampler(&self, path: String, p: &Project) -> Sampler {
        let mut s = Sampler { path, ..Sampler::default() };
        let steady = !p.curves.iter().any(|c| c.target == crate::auto::Target::Tempo);
        match &self.from {
            Part::Keys(k, _) => s.root = k.iter().copied().min().unwrap_or(STEP_KEY),
            _ if steady && !self.tail => s.file_bpm = p.bpm,
            _ => {}
        }
        s
    }
    /// Makes the loudest point nearly as loud as a file can hold, and leaves out the silence after it rang out.
    pub fn finish(&self, frames: &mut Vec<[f32; 2]>, rate: f32) -> Result<(), String> {
        let peak = frames.iter().flatten().fold(0.0f32, |m, v| m.max(v.abs()));
        if peak < 1e-4 {
            return Err("There is only silence there, so no sample was made.".into());
        }
        frames.iter_mut().flatten().for_each(|v| *v *= 0.9 / peak);
        if self.part_rings_out() {
            let last = frames.iter().rposition(|f| f[0].abs().max(f[1].abs()) > 0.0005).unwrap_or(0);
            let end = (last + (rate * 0.05) as usize).min(frames.len());
            frames.truncate(end);
            let fade = ((rate * 0.02) as usize).min(end);
            for (i, f) in frames[end - fade..].iter_mut().enumerate() {
                *f = f.map(|v| v * (1.0 - i as f32 / fade as f32));
            }
        }
        Ok(())
    }
    fn part_rings_out(&self) -> bool {
        matches!(self.from, Part::Keys(..)) || self.tail && matches!(self.from, Part::Pattern(_))
    }
}

fn mono(s: &Sample) -> Vec<f32> {
    s.frames.iter().map(|f| (f[0] + f[1]) * 0.5).collect()
}
fn peak(x: &[[f32; 2]]) -> f32 {
    x.iter().flatten().fold(0.0, |m, v| m.max(v.abs()))
}

/// Seconds where the sound begins and ends, without the silence around it.
pub fn bounds(s: &Sample) -> (f32, f32) {
    let top = peak(&s.frames);
    let secs = s.frames.len() as f32 / s.rate;
    let over = |f: &[f32; 2], share: f32| f[0].abs().max(f[1].abs()) > (top * share).max(1e-5);
    let Some(a) = s.frames.iter().position(|f| over(f, 0.01)) else { return (0.0, secs) };
    let b = s.frames.iter().rposition(|f| over(f, 0.002)).unwrap_or(s.frames.len());
    // A moment to spare on both sides, so that nothing is cut off hard.
    ((a as f32 / s.rate - 0.002).max(0.0), (b as f32 / s.rate + 0.01).min(secs))
}

/// Leaves out the silence around what a sampler plays.
pub fn trim(s: &mut Sampler, x: &Sample) {
    let secs = (x.frames.len() as f32 / x.rate).max(1e-3);
    let (a, b) = bounds(x);
    (s.start, s.end) = (s.start.max(a / secs), s.end.min(b / secs));
    if s.end <= s.start {
        (s.start, s.end) = (a / secs, b / secs);
    }
}

/// A sampler for the part of a file that an audio clip plays, sounding as it does there.
pub fn of_clip(c: &AudioClip, x: &Sample, tempo: &crate::auto::Tempo) -> Sampler {
    let secs = (x.frames.len() as f64 / x.rate as f64).max(1e-3);
    let at = |t: f64| (t / secs).clamp(0.0, 1.0) as f32;
    let (mut a, mut b) = (at(c.offset as f64), at(c.file_secs(c.len as f64, tempo)));
    if c.reverse {
        (a, b) = (1.0 - b, 1.0 - a);
    }
    let tape = c.tape && c.bpm <= 0.0;
    Sampler {
        path: c.path.clone(),
        start: a,
        end: b,
        reverse: c.reverse,
        file_bpm: c.bpm,
        shift: if tape { 0.0 } else { c.pitch },
        tune: if tape { c.pitch } else { 0.0 },
        ..Sampler::default()
    }
}

/// The level that brings the loudest point of a sampler's part to just under full scale.
pub fn full_level(s: &Sampler, x: &Sample) -> f32 {
    let n = x.frames.len() as f32;
    let (a, b) = ((s.start * n) as usize, (s.end * n) as usize);
    let p = peak(x.frames.get(a..b.max(a)).unwrap_or(&[]));
    if p > 1e-5 { (0.9 / p).min(10.0) } else { 1.0 }
}

/// The note a recording has, as a key with a fraction, if it has a clear one. A chord or a drum loop has none.
pub fn pitch(s: &Sample, from: f32, to: f32) -> Option<f32> {
    const SPOTS: usize = 14;
    let rate = s.rate;
    let all = mono(s);
    let cut = |t: f32| ((t * rate) as usize).min(all.len());
    let x = &all[cut(from)..cut(to).max(cut(from))];
    let (least, most) = ((rate / 2000.0) as usize, (rate / 30.0) as usize);
    let size = (rate * 0.05) as usize;
    let room = x.len().checked_sub(size + most + 2)?;
    // A key and how loud it is there, at some places along the recording.
    let mut found: Vec<(Option<f32>, f32)> = vec![];
    for i in 0..SPOTS {
        let w = &x[room * i / (SPOTS - 1)..];
        let power = w[..size].iter().map(|v| v * v).sum::<f32>();
        // How different the wave is from itself a bit later, against the average so far.
        let mut sum = 0.0;
        let odd: Vec<f32> = (1..=most + 1)
            .map(|lag| {
                let d: f32 = w[..size].iter().zip(&w[lag..]).map(|(a, b)| (a - b) * (a - b)).sum();
                sum += d;
                if sum > 0.0 { d * lag as f32 / sum } else { 1.0 }
            })
            .collect();
        let at = |lag: usize| odd[lag - 1];
        let key = (least.max(2)..=most).find(|l| at(*l) < 0.15 && at(*l) <= at(*l + 1)).map(|l| {
            let (a, b, c) = (at(l - 1), at(l), at(l + 1));
            let bend = a - 2.0 * b + c;
            let lag = l as f32 + if bend.abs() > 1e-9 { 0.5 * (a - c) / bend } else { 0.0 };
            69.0 + 12.0 * (rate / lag / 440.0).log2()
        });
        found.push((key, power));
    }
    let loud = found.iter().fold(0.0f32, |m, f| m.max(f.1));
    found.retain(|f| f.1 > loud * 0.003 && f.1 > 0.0);
    let mut keys: Vec<f32> = found.iter().filter_map(|f| f.0).collect();
    keys.sort_by(f32::total_cmp);
    let mid = *keys.get(keys.len() / 2)?;
    let same: Vec<f32> = keys.into_iter().filter(|k| (k - mid).abs() < 0.6).collect();
    (same.len() * 3 >= found.len() * 2).then(|| same.iter().sum::<f32>() / same.len() as f32)
}

/// Sets the original key and tuning, so that every key plays its own note. False if no note is clear.
pub fn find_key(s: &mut Sampler, x: &Sample) -> bool {
    let secs = x.frames.len() as f32 / x.rate;
    let Some(k) = pitch(x, s.start * secs, s.end * secs) else { return false };
    let k = k + s.shift;
    s.root = k.round().clamp(0.0, 127.0) as u8;
    s.tune = s.root as f32 - k;
    true
}

/// Everything an assistant that cannot hear would want to know before it cuts and plays a recording.
pub fn describe(x: &Sample, name: &str, bpm: f32, sensitivity: f32) -> Value {
    let round = |v: f32| (v as f64 * 1000.0).round() / 1000.0;
    let db = |v: f32| ((20.0 * v.max(1e-6).log10()) as f64 * 10.0).round() / 10.0;
    let secs = x.frames.len() as f32 / x.rate;
    let (from, to) = bounds(x);
    let hits: Vec<_> =
        stretch::starts(&mono(x), x.rate, sensitivity).into_iter().map(|h| round(h as f32 / x.rate)).collect();
    let n = x.frames.len();
    let outline: Vec<_> = (0..32).map(|i| db(peak(&x.frames[n * i / 32..n * (i + 1) / 32]))).collect();
    let tempo = stretch::guess(name, (to - from) as f64, bpm);
    let mut v = json!({
        "seconds": round(secs), "sound_from": round(from), "sound_to": round(to), "peak_db": db(peak(&x.frames)),
        "loudness_lufs": crate::listen::loudness(&x.frames, x.rate).map(|l| (l * 10.0).round() / 10.0),
        "level_db_in_32_parts": outline, "hits_found": hits.len(), "hits": hits.iter().take(MAX_SLICES).collect::<Vec<_>>(),
        "tempo_guess": round(tempo), "beats_at_that_tempo": round((to - from) * tempo / 60.0),
    });
    v["note"] = match pitch(x, from, to) {
        Some(k) => {
            let key = k.round().clamp(0.0, 127.0);
            json!({"name": key_name(key as u8), "key": key as u8, "cents_off": ((k - key) * 100.0).round()})
        }
        None => json!("none that is clear, so it is a chord, drums or a melody"),
    };
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tone with overtones that fades, after some silence.
    fn note(key: f32, quiet: f32) -> Sample {
        let hz = crate::dsp::key_hz(key);
        let frames = (0..72_000)
            .map(|i| {
                let t = i as f32 / 48000.0 - quiet;
                let w = |n: f32| (t * hz * n * std::f32::consts::TAU).sin() / n;
                [if t < 0.0 { 0.0 } else { (w(1.0) + w(2.0) + w(3.0)) * 0.3 * (-t * 2.0).exp() }; 2]
            })
            .collect();
        Sample { rate: 48000.0, frames }
    }

    #[test]
    fn finds_the_note_and_plays_it_in_tune() {
        for key in [33.0, 45.3, 60.0, 71.8, 84.0] {
            let x = note(key, 0.2);
            let k = pitch(&x, 0.2, 1.5).unwrap();
            assert!((k - key).abs() < 0.08, "{key} came out as {k}");
            let mut s = Sampler { start: 0.14, ..Sampler::default() };
            assert!(find_key(&mut s, &x));
            assert!((s.root as f32 - s.tune - key).abs() < 0.08);
        }
        let mut seed = 7u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed as f32 / u32::MAX as f32 - 0.5
        };
        let x = Sample { rate: 48000.0, frames: (0..48000).map(|_| [noise(); 2]).collect() };
        assert_eq!(pitch(&x, 0.0, 1.0), None);
        assert_eq!(pitch(&Sample { rate: 48000.0, frames: vec![] }, 0.0, 1.0), None);
    }

    #[test]
    fn leaves_the_silence_out() {
        let (a, b) = bounds(&note(60.0, 0.2));
        assert!((0.19..0.201).contains(&a) && b > 1.0, "{a} {b}");
        assert_eq!(bounds(&Sample { rate: 100.0, frames: vec![[0.0; 2]; 200] }), (0.0, 2.0));
    }

    #[test]
    fn samples_a_chord_of_one_channel() {
        let mut p = Project::demo();
        let g = Grab {
            from: Part::Keys(vec![60, 64, 67], PPQ),
            channel: Some(4),
            insert: None,
            effects: true,
            tail: true,
            name: "Chord".into(),
        };
        let i = g.prepare(&mut p).unwrap();
        let song = crate::engine::Song::compile(&p, vec![None; p.channels.len()], i);
        let r = crate::engine::render_part(song, false, 48000, g.part(&p), true);
        let mut x = r.master;
        g.finish(&mut x, 48000.0).unwrap();
        assert!((peak(&x) - 0.9).abs() < 0.01 && x.len() > 20_000);
        // Nothing else of the song is in it.
        let others = r.taps.channels.iter().enumerate().filter(|c| c.0 != 4);
        assert!(others.flat_map(|c| c.1).flatten().all(|v| *v == 0.0));
        assert_eq!(g.sampler("x".into(), &p).root, 60);
        assert!(g.finish(&mut vec![[0.0; 2]; 100], 48000.0).is_err());
    }
}
