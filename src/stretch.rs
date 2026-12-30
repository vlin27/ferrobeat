//! Makes a recording longer or shorter without changing its pitch, to fit an audio clip to the tempo.
//! The file is cut into short overlapping pieces, each taken from where its wave best continues the last.

use crate::auto::Tempo;
use crate::dsp::Sample;
use crate::model::*;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Seconds of output between the places where the plan is worked out.
const GRID: f64 = 0.05;

/// Which second of the file sounds at each step of `GRID`, and how long the clip lasts in seconds.
/// To raise the pitch, the sound is first made that much too long and then played that much faster.
pub struct Plan {
    at: Vec<f64>,
    secs: f64,
    faster: f64,
    reverse: bool,
}
impl Plan {
    /// For the whole file of a sampler that follows the tempo or has its pitch moved. None if it plays as it is.
    pub fn sampler(s: &Sampler, sound: &Sample, bpm: f32) -> Option<Plan> {
        let faster = 2f64.powf(s.shift as f64 / 12.0);
        let slower = longer(s, bpm);
        if faster == 1.0 && slower == 1.0 || sound.frames.is_empty() {
            return None;
        }
        let secs = sound.frames.len() as f64 / sound.rate as f64 * slower * faster;
        let at = (0..(secs / GRID) as usize + 2).map(|i| i as f64 * GRID / (slower * faster)).collect();
        Some(Plan { at, secs, faster, reverse: false })
    }
    /// The whole of a sound, so many times as long and so many semitones higher. None if that changes nothing.
    pub fn even(sound: &Sample, times: f64, semitones: f32) -> Option<Plan> {
        let faster = 2f64.powf(semitones as f64 / 12.0);
        if faster == 1.0 && times == 1.0 || sound.frames.is_empty() {
            return None;
        }
        let secs = sound.frames.len() as f64 / sound.rate as f64 * times * faster;
        let at = (0..(secs / GRID) as usize + 2).map(|i| i as f64 * GRID / (times * faster)).collect();
        Some(Plan { at, secs, faster, reverse: false })
    }
    pub fn new(c: &AudioClip, tempo: &Tempo) -> Plan {
        let begin = tempo.secs(c.start as f64);
        let faster = 2f64.powf(c.pitch as f64 / 12.0);
        let secs = (tempo.secs((c.start + c.len) as f64) - begin) * faster;
        let at = (0..(secs / GRID) as usize + 2)
            .map(|i| c.file_secs(tempo.tick(begin + i as f64 * GRID / faster) - c.start as f64, tempo))
            .collect();
        Plan { at, secs, faster, reverse: c.reverse }
    }
    fn source(&self, secs: f64) -> f64 {
        let i = ((secs / GRID) as usize).min(self.at.len() - 2);
        self.at[i] + (self.at[i + 1] - self.at[i]) * (secs / GRID - i as f64)
    }
    /// When a second of the file sounds, counted from the clip's start.
    fn place(&self, file: f64) -> f64 {
        let i = self.at.partition_point(|t| *t <= file).clamp(1, self.at.len() - 1) - 1;
        (i as f64 + (file - self.at[i]) / (self.at[i + 1] - self.at[i])) * GRID
    }
    /// The same for every clip that comes out the same, wherever it is on the playlist.
    pub fn key(&self, path: &str) -> u64 {
        let mut h = DefaultHasher::new();
        path.hash(&mut h);
        ((self.faster * 1e6).round() as i64, self.reverse).hash(&mut h);
        ((self.secs * 1e4).round() as i64).hash(&mut h);
        self.at.iter().for_each(|t| ((t * 1e4).round() as i64).hash(&mut h));
        h.finish()
    }

    /// The clip's sound, from the clip's start to its end.
    pub fn run(&self, s: &Sample) -> Sample {
        let turned;
        let s = if self.reverse {
            turned = Sample { rate: s.rate, frames: s.frames.iter().rev().copied().collect() };
            &turned
        } else {
            s
        };
        let long = self.stretch(s);
        if self.faster == 1.0 { long } else { faster(&long, self.faster) }
    }
    fn stretch(&self, s: &Sample) -> Sample {
        let rate = s.rate as f64;
        let hop = (rate * 0.02) as usize;
        let reach = (rate * 0.012) as i64;
        let total = (self.secs * rate).ceil() as usize;
        let mono: Vec<f32> = s.frames.iter().map(|f| f[0] + f[1]).collect();
        let get = |i: i64| usize::try_from(i).ok().and_then(|i| s.frames.get(i)).copied().unwrap_or([0.0; 2]);
        let mut out = Vec::with_capacity(total + hop);
        let first = (self.source(0.0) * rate).round() as i64;
        out.extend((0..hop as i64).map(|i| get(first + i)));
        let mut natural = first + hop as i64;
        // Every hit in the file, and where in the output it belongs.
        let mut hits = (hits(&mono, s.rate).into_iter())
            .map(|h| (h as i64, (self.place(h as f64 / rate) * rate).round() as i64))
            .filter(|h| h.1 > 2 * hop as i64)
            .peekable();
        let near = (rate * 0.002) as i64;
        while out.len() < total {
            let o = out.len() as i64;
            let want = (self.source(o as f64 / rate) * rate).round() as i64;
            let from = best(&mono, natural, want, reach, hop);
            while hits.next_if(|h| h.0 <= natural || h.1 <= o).is_some() {}
            // Pieces are placed a little early or late, which would blur a hit. So lead each one in
            // on its own, exactly on time, and never let the piece before it run into it.
            let (from, fade, end) = match hits.peek() {
                Some(&(h, t)) if natural.max(from) + hop as i64 >= h - near || o + hop as i64 >= t - near => {
                    let fade = (h - near - natural).min(t - near - o).clamp(near / 2, hop as i64);
                    hits.next();
                    (h - (t - o), fade as usize, t - o + hop as i64)
                }
                _ => (from, hop, hop as i64),
            };
            for i in 0..end {
                let b = get(from + i);
                let f = 0.5 - 0.5 * (((i as f32 + 0.5) / fade as f32).min(1.0) * std::f32::consts::PI).cos();
                let a = if i < fade as i64 { get(natural + i) } else { b };
                out.push([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
            }
            natural = from + end;
        }
        out.truncate(total);
        Sample { rate: s.rate, frames: out }
    }
}

/// Plays a sound faster or slower, which moves its pitch as well. Leaves out what would end up too high to exist.
fn faster(s: &Sample, by: f64) -> Sample {
    const HALF: f64 = 24.0;
    // The finest detail that survives, as a part of what the file can hold.
    let keep = (1.0 / by).min(1.0) * 0.96;
    let reach = HALF / keep;
    // Working out sines for every sample would take long, so read them from a list.
    const FINE: f64 = 256.0;
    let list: Vec<f32> = (0..=(HALF * FINE) as usize + 1)
        .map(|i| {
            let x = i as f64 / FINE;
            let window = (0.5 + 0.5 * (std::f64::consts::PI * (x / HALF).min(1.0)).cos()) * keep;
            let y = x * std::f64::consts::PI;
            (if i == 0 { window } else { window * y.sin() / y }) as f32
        })
        .collect();
    let n = (s.frames.len() as f64 / by) as usize;
    let frames = (0..n).map(|i| {
        let at = i as f64 * by;
        let from = (at - reach).ceil().max(0.0) as usize;
        let to = ((at + reach) as usize + 1).min(s.frames.len());
        let mut y = [0.0f32; 2];
        for (j, f) in s.frames[from..to].iter().enumerate() {
            let x = ((from + j) as f64 - at).abs() * keep * FINE;
            let k = x as usize;
            let Some([a, b]) = list.get(k..k + 2) else { continue };
            let w = a + (b - a) * (x - k as f64) as f32;
            y[0] += f[0] * w;
            y[1] += f[1] * w;
        }
        y
    });
    Sample { rate: s.rate, frames: frames.collect() }
}

/// How many times longer a sampler's recording gets to follow the song.
pub fn longer(s: &Sampler, bpm: f32) -> f64 {
    s.follows().map_or(1.0, |own| own as f64 / bpm as f64)
}

/// Finds where drums and other sudden sounds begin.
fn hits(x: &[f32], rate: f32) -> Vec<usize> {
    sharp(x, rate, 1.0)
}
/// Everywhere a recording can be cut, from 0, only at the hardest hits, to 1, at the faintest too.
/// Finds deep sounds as well: a kick has no sharp edge, and hides under a hat.
pub fn starts(x: &[f32], rate: f32, sensitivity: f32) -> Vec<usize> {
    let strict = 2.5f32.powf(1.0 - 2.0 * sensitivity.clamp(0.0, 1.0));
    let mut out = sharp(x, rate, strict);
    let (size, gap) = ((rate * 0.01) as usize, (rate * 0.05) as usize);
    if size == 0 {
        return out;
    }
    let k = 1.0 - (-std::f32::consts::TAU * 150.0 / rate).exp();
    let (mut a, mut b) = (0.0, 0.0);
    let deep: Vec<f32> = (x.iter())
        .map(|v| {
            a += (v - a) * k;
            b += (a - b) * k;
            b
        })
        .collect();
    let power: Vec<f32> = deep.chunks_exact(size).map(|c| c.iter().map(|v| v * v).sum()).collect();
    let floor = power.iter().sum::<f32>() / power.len().max(1) as f32 * 0.4 * strict + 1e-7;
    // A deep sound takes a while to swell, so look at what comes next as a whole.
    const NEXT: usize = 5;
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
    let mut free = 1;
    for i in 1..power.len() {
        let before = mean(&power[i.saturating_sub(6)..i]);
        let mut next = i..(i + NEXT).min(power.len());
        if i < free || mean(&power[next.clone()]) < floor + before * (1.0 + 1.2 * strict) {
            continue;
        }
        // It begins with the first sign of growth. Cutting a moment early is fine, late is not.
        let i = next.find(|k| power[*k] > before * 1.3 + floor * 0.1).unwrap_or(i);
        free = i + 8;
        let part = (i - 1) * size..(i + 1) * size;
        let top = deep[part.clone()].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let at = part.into_iter().find(|n| deep[*n].abs() > top * 0.1).unwrap_or(i * size);
        if out.iter().all(|h| h.abs_diff(at) > gap) {
            out.push(at);
        }
    }
    out.sort();
    out
}
fn sharp(x: &[f32], rate: f32, strict: f32) -> Vec<usize> {
    let size = (rate * 0.005) as usize;
    // Differences between neighbours bring out the sharp start of a hit over a steady bass.
    let step = |i: usize| (x[i] - x[i - 1]).abs();
    let power: Vec<f32> =
        (0..x.len() / size).map(|k| (k * size + 1..(k + 1) * size).map(|i| step(i) * step(i)).sum()).collect();
    let floor = power.iter().sum::<f32>() / power.len().max(1) as f32 * 0.1 * strict + 1e-7;
    let mut out: Vec<usize> = vec![];
    for k in 8..power.len() {
        let before = power[k - 8..k].iter().sum::<f32>() / 8.0;
        if power[k] < floor + before * 5.0 * strict || out.last().is_some_and(|l| k * size < l + size * 12) {
            continue;
        }
        let part = (k - 1) * size + 1..(k + 1) * size;
        let top = part.clone().map(step).fold(0.0, f32::max);
        out.extend(part.into_iter().find(|i| step(*i) > top * 0.3));
    }
    out
}

/// The place within `reach` of `want` where the wave looks most like it does at `natural`.
fn best(x: &[f32], natural: i64, want: i64, reach: i64, hop: usize) -> i64 {
    let part = |i: i64| usize::try_from(i).ok().and_then(|i| x.get(i..i + hop));
    let Some(a) = part(natural) else { return want };
    let like = |at: i64| {
        let Some(b) = part(at) else { return f32::MIN };
        let (mut ab, mut bb) = (0.0, 1e-9);
        for (p, q) in a.iter().zip(b).step_by(4) {
            ab += p * q;
            bb += q * q;
        }
        ab / f32::sqrt(bb)
    };
    // Going straight on is flawless, so it wins whenever it is close enough.
    let (mut top, mut at) = if (natural - want).abs() <= reach { (like(natural), natural) } else { (f32::MIN, want) };
    let mut look = |list: &mut dyn Iterator<Item = i64>, at: &mut i64| {
        for i in list {
            let v = like(i);
            if v > top * 1.0001 + 1e-9 {
                (top, *at) = (v, i);
            }
        }
    };
    look(&mut (want - reach..=want + reach).step_by(4), &mut at);
    let mid = at;
    if mid != natural {
        look(&mut (mid - 3..=mid + 3), &mut at);
    }
    at
}

/// A guess at a recording's own tempo: from its name, or so that it lasts a whole number of beats.
pub fn guess(name: &str, secs: f64, bpm: f32) -> f32 {
    let low = name.to_lowercase();
    let named = low.match_indices("bpm").find_map(|(i, _)| {
        let left = low[..i].trim_end_matches([' ', '_', '-']);
        let digits = left.len() - left.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        left[left.len() - digits..].parse().ok().filter(|b| (40.0..=300.0).contains(b))
    });
    // Many loops are called something like "drums_140_Am". Believe it when it makes whole beats.
    let plain = || {
        low.split(|c: char| !c.is_ascii_alphanumeric()).filter_map(|w| w.parse::<f32>().ok()).find(|b| {
            let beats = secs * *b as f64 / 60.0;
            (60.0..=200.0).contains(b) && beats > 3.0 && (beats - beats.round()).abs() < 0.03
        })
    };
    named.or_else(plain).unwrap_or_else(|| {
        let beats = secs * bpm as f64 / 60.0;
        // Loops are nearly always whole bars.
        let beats = if beats > 3.0 { (beats / 4.0).round().max(1.0) * 4.0 } else { beats.round().max(1.0) };
        ((beats * 60.0 / secs.max(0.01)) as f32).clamp(20.0, 400.0)
    })
}

/// Where to cut a recording.
pub enum Cuts {
    /// At every hit, with how faint they may be.
    Hits(f32),
    Parts(usize),
    /// Every so many seconds.
    Every(f32),
    At(Vec<f32>),
}

impl Cuts {
    /// The moments, in seconds, between two others.
    pub fn find(self, sound: &Sample, from: f32, to: f32) -> Vec<f32> {
        let secs = sound.frames.len() as f32 / sound.rate;
        let mut v = match self {
            Cuts::Parts(n) => (0..n).map(|i| from + (to - from) * i as f32 / n as f32).collect(),
            Cuts::Every(gap) => {
                let gap = gap.max(SHORTEST);
                // A sliver at the end is only what a loop is too long by.
                let n = ((to - from) / gap - 0.05).ceil().max(1.0) as usize;
                (0..n.min(MAX_SLICES)).map(|i| from + gap * i as f32).collect()
            }
            Cuts::At(mut v) => {
                v.retain(|t| (0.0..secs).contains(t));
                v.sort_by(f32::total_cmp);
                v.dedup_by(|b, a| *b - *a < SHORTEST);
                v
            }
            Cuts::Hits(sensitivity) => {
                let mono: Vec<f32> = sound.frames.iter().map(|f| f[0] + f[1]).collect();
                let mut v = vec![from];
                for t in starts(&mono, sound.rate, sensitivity).into_iter().map(|h| h as f32 / sound.rate) {
                    if t > v[v.len() - 1] + 0.04 && t < to {
                        v.push(t);
                    }
                }
                v
            }
        };
        v.truncate(MAX_SLICES);
        v
    }
}

impl Project {
    /// Cuts the part of a channel's sample between its start and end. Returns how many slices it has.
    pub fn slice(&mut self, channel: usize, sound: &Sample, cuts: Cuts) -> usize {
        let Some(Instrument::Sampler(s)) = self.channels.get_mut(channel).map(|c| &mut c.instrument) else { return 0 };
        let secs = sound.frames.len() as f32 / sound.rate;
        let (from, to) = (s.start * secs, s.end * secs);
        s.slices = cuts.find(sound, from, to);
        s.pads.clear();
        (s.root, s.one_shot, s.looped) = (STEP_KEY, true, false);
        s.slices.len()
    }

    /// Writes notes that play the slices in their old order, stretched to whole bars.
    pub fn play_slices(&mut self, channel: usize, pattern: usize, sound: &Sample, bpm: Option<f32>) {
        let Some(Instrument::Sampler(s)) = self.channels.get(channel).map(|c| &c.instrument) else { return };
        let Some(first) = s.slices.first() else { return };
        let whole = sound.frames.len() as f32 / sound.rate;
        let end = Some(s.end * whole).filter(|e| *e > s.slices[s.slices.len() - 1]).unwrap_or(whole);
        let secs = (end - first).max(0.01);
        let file = std::path::Path::new(&s.path).file_stem().unwrap_or_default().to_string_lossy();
        let bpm = bpm.or(s.follows()).unwrap_or_else(|| guess(&file, secs as f64, self.bpm));
        let tick = |t: f32| ((t - first) * bpm / 60.0 * PPQ as f32).round() as u32;
        let marks: Vec<u32> = s.slices.iter().map(|t| tick(*t)).chain([tick(first + secs)]).collect();
        let pat = &mut self.patterns[pattern];
        pat.notes[channel] = (marks.windows(2).enumerate())
            .map(|(i, w)| Note::new(w[0], (w[1] - w[0]).max(1), STEP_KEY + i as u8, 0.8))
            .collect();
        pat.steps = pat.steps.max((marks[marks.len() - 1].saturating_sub(STEP).div_ceil(BAR) * 16).clamp(16, 256));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(bpm: f32, len: u32) -> AudioClip {
        let (path, name) = (String::new(), String::new());
        AudioClip { bpm, ..AudioClip::new(path, name, 0, BAR, len) }
    }
    fn tone(secs: usize) -> Sample {
        let wave = |i: usize| (i as f32 * std::f32::consts::TAU * 440.0 / 48000.0).sin() * 0.5;
        Sample { rate: 48000.0, frames: (0..secs * 48000).map(|i| [wave(i); 2]).collect() }
    }
    fn hz(s: &Sample) -> f32 {
        let part = &s.frames[2000..s.frames.len() - 4000];
        part.windows(2).filter(|w| w[0][0] < 0.0 && w[1][0] >= 0.0).count() as f32 / (part.len() as f32 / s.rate)
    }

    #[test]
    fn length_changes_and_pitch_does_not() {
        let s = tone(8);
        for (song, secs) in [(120.0, 8.0), (90.0, 32.0 / 3.0), (170.0, 16.0 * 60.0 / 170.0)] {
            let out = Plan::new(&clip(120.0, BAR * 4), &Tempo::flat(song)).run(&s);
            assert!((out.frames.len() as f64 / 48000.0 - secs).abs() < 0.001);
            assert!((hz(&out) - 440.0).abs() < 2.0, "{song}: {}", hz(&out));
            let low = out.frames[2000..out.frames.len() - 4000]
                .chunks(480)
                .map(|c| c.iter().fold(0f32, |m, f| m.max(f[0])))
                .fold(1.0, f32::min);
            assert!(song > 100.0 || low > 0.45, "{song} dips to {low}");
        }
    }

    #[test]
    fn hits_stay_on_the_beat() {
        // A click on every beat of a 120 BPM file must fall on every beat at another tempo.
        let mut s = tone(8);
        for (i, f) in s.frames.iter_mut().enumerate() {
            let t = (i % 24000) as f32 / 48000.0;
            *f = [(t * 9000.0).sin() * (-t / 0.004).exp(); 2];
        }
        for song in [100.0, 140.0] {
            let out = Plan::new(&clip(120.0, BAR * 4), &Tempo::flat(song)).run(&s);
            for beat in 1..15 {
                let at = (beat as f32 * 60.0 / song * 48000.0) as usize;
                let on = (at - 2000..at + 4000).find(|i| out.frames[*i][0].abs() > 0.2).unwrap() as i64;
                assert!((on - at as i64).abs() < 60, "{song}: beat {beat} at {on}, not {at}");
            }
        }
    }

    #[test]
    fn at_its_own_tempo_nothing_changes() {
        let mut x = 1u32;
        let mut noise = || {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            x as f32 / u32::MAX as f32 - 0.5
        };
        let s = Sample { rate: 44100.0, frames: (0..90000).map(|_| [noise(), noise()]).collect() };
        let out = Plan::new(&clip(120.0, BAR), &Tempo::flat(120.0)).run(&s);
        assert!(out.frames[..] == s.frames[..out.frames.len()]);
    }

    #[test]
    fn tempo_guesses() {
        assert_eq!(guess("Amen_170bpm", 5.0, 120.0), 170.0);
        assert_eq!(guess("Loop 95 BPM funky", 5.0, 120.0), 95.0);
        assert!((guess("break", 7.5, 120.0) - 128.0).abs() < 0.01);
        assert_eq!(guess("drums_140_am", 8.0 * 60.0 / 140.0, 90.0), 140.0);
        assert!(guess("Recording 64", 7.5, 120.0) != 140.0);
    }

    #[test]
    fn a_sliced_loop_plays_in_time() {
        // Eight hits a quarter of a second apart, which is half beats at 120.
        let mut frames = vec![[0.0f32; 2]; 96_000];
        for h in 0..8 {
            for i in 0..3000 {
                frames[h * 12_000 + i] = [(i as f32 * 0.4).sin() * (-(i as f32) / 600.0).exp(); 2];
            }
        }
        let x = Sample { frames, rate: 48000.0 };
        let mut p = Project::empty();
        p.channels[0].instrument = Instrument::Sampler(Sampler { path: "loop.wav".into(), ..Sampler::default() });
        assert_eq!(p.slice(0, &x, Cuts::Hits(0.5)), 8);
        p.play_slices(0, 0, &x, Some(120.0));
        let n = &p.patterns[0].notes[0];
        assert!(
            n.iter().enumerate().all(|(i, n)| n.start.abs_diff(i as u32 * PPQ / 2) <= 1 && n.key as usize == 60 + i)
        );
        assert_eq!(p.slice(0, &x, Cuts::Parts(16)), 16);
        assert_eq!(p.slice(0, &x, Cuts::Every(0.5)), 4);
        assert_eq!(p.slice(0, &x, Cuts::At(vec![1.0, 0.25, 1.001, 9.0])), 2);
    }

    #[test]
    fn finds_kicks_under_hats() {
        // A hat every quarter second, and a soft, deep kick with every third.
        let mut x = vec![0.0f32; 96_000];
        let mut seed = 5u32;
        for h in 0..8 {
            for i in 0..9000 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let (t, noise) = (i as f32 / 48000.0, seed as f32 / u32::MAX as f32 - 0.5);
                let kick = if h % 3 == 1 { (t * 340.0).sin() * (t / 0.004).min(1.0) * (-t * 14.0).exp() } else { 0.0 };
                x[h * 12_000 + i] = noise * (-t * 90.0).exp() * 0.02 + kick * 0.8;
            }
        }
        let found = starts(&x, 48000.0, 0.3);
        assert!([1, 4, 7].iter().all(|h| found.iter().any(|f| f.abs_diff(h * 12_000) < 240)), "{found:?}");
        // A steady deep note begins once.
        let bass: Vec<f32> =
            (0..96_000).map(|i| if i < 9600 { 0.0 } else { (i as f32 * 0.0065).sin() * 0.5 }).collect();
        assert_eq!(starts(&bass, 48000.0, 0.5).len(), 1);
    }

    #[test]
    fn a_sampler_follows_the_tempo_and_moves_its_pitch() {
        let x = tone(4);
        let s = Sampler { file_bpm: 120.0, shift: 12.0, ..Sampler::default() };
        let out = Plan::sampler(&s, &x, 90.0).unwrap().run(&x);
        assert!((out.frames.len() as f64 / 48000.0 - 4.0 * 120.0 / 90.0).abs() < 0.001);
        assert!((hz(&out) - 880.0).abs() < 4.0, "{}", hz(&out));
        assert!(Plan::sampler(&Sampler { shift: 0.0, ..s }, &x, 120.0).is_none());
    }
}
