//! What can be done with the recordings of a Sampler: load them and spread them over the keys, tidy them, cut
//! them and find their beats. For the screen and for assistants alike.

use crate::banks;
use crate::dsp::Sample;
use crate::files;
use crate::model::*;
use crate::sampling;
use crate::stretch::{self, Cuts};
use crate::super_sampler::{Fit, MAX_RECS, Play, Recording, SuperSampler, Turns};
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// How several recordings share the keyboard.
#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
pub enum Spread {
    /// Each on a key of its own, at its own pitch.
    Keys,
    /// Each at the note it is, and at its neighbours up to half way to the next.
    Notes,
    /// From soft to hard touch.
    Touch,
    /// In turn, so that no two hits are the same.
    Turns,
    /// All at once.
    Together,
}

/// A small sampler with the same part of the same file, for the work that both kinds share.
fn small(r: &Recording) -> Sampler {
    let mut s = Sampler { path: r.set.path.clone(), ..Sampler::default() };
    (s.start, s.end) = (r.set.start, r.set.end);
    s
}

/// The key that the name of a file says, such as `Cello_F#3_soft.wav`. In names, C4 mostly means the middle C.
pub fn named_key(name: &str) -> Option<u8> {
    let b: Vec<char> = name.chars().collect();
    let mut found = None;
    let mut i = 0;
    while i < b.len() {
        let free = i == 0 || !b[i - 1].is_ascii_alphanumeric();
        let base = [('C', 0), ('D', 2), ('E', 4), ('F', 5), ('G', 7), ('A', 9), ('B', 11)].iter().find(|x| x.0 == b[i].to_ascii_uppercase());
        if let Some((_, base)) = base.filter(|_| free) {
            let mut k = i + 1;
            let shift = match b.get(k) {
                Some('#' | 's') => 1,
                Some('b') => -1,
                _ => 0,
            };
            k += (shift != 0) as usize;
            let minus = b.get(k) == Some(&'-') && b.get(k + 1).is_some_and(char::is_ascii_digit);
            k += minus as usize;
            if let Some(n) = b.get(k).and_then(|c| c.to_digit(10))
                && b.get(k + 1).is_none_or(|c| !c.is_ascii_alphanumeric())
            {
                let octave = if minus { -(n as i32) } else { n as i32 };
                found = u8::try_from((octave + 1) * 12 + base + shift).ok().filter(|k| *k < 128).or(found);
            }
        }
        i += 1;
    }
    found
}

/// Sets the key and tuning of a recording from what it sounds like, or else from its file or its name.
/// Returns whether anything was found.
pub fn find_key(r: &mut Recording, x: &Sample) -> bool {
    let path = r.set.path.clone();
    let (file, name) = (Path::new(&path), r.title());
    let said = crate::made::of(&path).and_then(|m| m.key).or(banks::wav_notes(file).0).or_else(|| named_key(&name));
    let secs = x.frames.len() as f32 / x.rate;
    let heard = sampling::pitch(x, r.set.start * secs, r.set.end * secs);
    let (key, fine) = match (heard, said) {
        // Hearing is exact but can be an octave off. What is written tells the octave, if both mean the same note.
        (Some(h), Some(s)) if ((h - s as f32 + 6.0).rem_euclid(12.0) - 6.0).abs() < 0.7 => (s as f32, (h - s as f32 + 6.0).rem_euclid(12.0) - 6.0),
        (_, Some(s)) => (s as f32, 0.0),
        (Some(h), None) => (h.round(), h - h.round()),
        (None, None) => return false,
    };
    (r.set.root, r.set.semi, r.set.fine) = (key.clamp(0.0, 127.0), 0.0, -fine * 100.0);
    true
}

/// Loads sound files side by side, in their order.
fn read_all(paths: &[PathBuf]) -> Result<Vec<Sample>, String> {
    std::thread::scope(|t| {
        let many = std::thread::available_parallelism().map_or(2, |n| n.get());
        let part = paths.len().div_ceil(many).max(1);
        let runs: Vec<_> = paths.chunks(part).map(|l| t.spawn(|| l.iter().map(|p| files::load_audio(p)).collect::<Vec<_>>())).collect();
        runs.into_iter().flat_map(|r| r.join().unwrap_or_else(|_| vec![Err("A file could not be read.".into())])).collect()
    })
}

/// Adds sound files to a Sampler. `from` is the first key for `Keys`. Returns what was made of them.
pub fn add(s: &mut SuperSampler, paths: &[PathBuf], how: Option<Spread>, from: u8) -> Result<Spread, String> {
    if s.recs.len() + paths.len() > MAX_RECS {
        return Err(format!("A Sampler holds {MAX_RECS} recordings at most."));
    }
    let sounds = read_all(paths)?;
    let mut new: Vec<Recording> = paths.iter().map(|p| Recording::new(&p.to_string_lossy())).collect();
    // What only stood in for them goes, but they are played as it was.
    let way = s.recs.iter().find(|r| r.set.stand_in).map(|r| r.set.clone());
    s.recs.retain(|r| !r.set.stand_in);
    let how = how.unwrap_or_else(|| {
        let keys: Vec<_> = new.iter().map(|r| named_key(&r.title())).collect();
        let mut all: Vec<_> = keys.iter().flatten().collect();
        all.sort();
        all.dedup();
        if new.len() == 1 || all.len() == new.len() { Spread::Notes } else { Spread::Keys }
    });
    let n = new.len();
    let group = 1.0 + s.recs.iter().map(|r| r.set.group).fold(0.0, f32::max);
    for (i, (r, x)) in new.iter_mut().zip(&sounds).enumerate() {
        // A single one plays at its own pitch in the middle, unless its note is known. Loops keep theirs.
        match how {
            Spread::Keys => {
                let k = (from as usize + i).min(127) as f32;
                (r.set.root, r.set.low, r.set.high, r.set.whole) = (k, k, k, true);
            }
            Spread::Notes => {
                let secs = x.frames.len() as f32 / x.rate;
                let known = crate::made::of(&r.set.path);
                if let Some(b) = known.and_then(|m| m.bpm) {
                    r.set.bpm = b;
                } else if n > 1 || known.is_some() || secs < 8.0 {
                    find_key(r, x);
                }
            }
            Spread::Touch => {
                (r.set.soft, r.set.hard) = (i as f32 / n as f32, (i + 1) as f32 / n as f32 - if i + 1 < n { 0.001 } else { 0.0 });
            }
            Spread::Turns => r.set.group = group.min(99.0),
            Spread::Together => {}
        }
        if let (_, Some([a, b])) = banks::wav_notes(Path::new(&r.set.path))
            && how == Spread::Notes
            && b as usize <= x.frames.len()
        {
            let all = x.frames.len() as f32;
            (r.set.looped, r.set.loop_from, r.set.loop_to, r.set.loop_fade) = (crate::super_sampler::Loops::Around, a as f32 / all, b as f32 / all, 0.0);
        }
    }
    if how == Spread::Notes && n > 1 {
        share_keys(&mut new);
    }
    if matches!(how, Spread::Touch | Spread::Turns) {
        // The first tells the note for all, since they are takes of the same.
        if find_key(&mut new[0], &sounds[0]) {
            let set = new[0].set.clone();
            new.iter_mut().for_each(|r| (r.set.root, r.set.fine) = (set.root, set.fine));
        }
    }
    if how == Spread::Turns && s.recs.is_empty() {
        s.knobs.sound.turns = Turns::Fresh;
    }
    if let Some(w) = way {
        let song = 120.0;
        for (r, x) in new.iter_mut().zip(&sounds) {
            SuperSampler::play_like(r, &w);
            if matches!(r.set.time, Fit::Tempo | Fit::Stretch) && r.set.bpm == 0.0 {
                r.set.bpm = tempo(r, x, song);
            }
        }
    }
    s.recs.append(&mut new);
    Ok(how)
}

/// Spreads the recordings that are there in another way. Their own keys stay, except with `Keys`.
pub fn arrange(s: &mut SuperSampler, how: Spread, from: u8) {
    let n = s.recs.len();
    for (i, r) in s.recs.iter_mut().enumerate() {
        let x = &mut r.set;
        (x.low, x.high, x.soft, x.hard, x.group) = (0.0, 127.0, 0.0, 1.0, 0.0);
        match how {
            Spread::Keys => {
                let k = (from as usize + i).min(127) as f32;
                (x.root, x.low, x.high) = (k, k, k);
            }
            Spread::Touch => (x.soft, x.hard) = (i as f32 / n as f32, (i + 1) as f32 / n as f32 - if i + 1 < n { 0.001 } else { 0.0 }),
            Spread::Turns => x.group = 1.0,
            Spread::Notes | Spread::Together => {}
        }
    }
    if how == Spread::Notes {
        share_keys(&mut s.recs);
    }
}

/// Gives each recording the keys around its own note, up to half way to the next.
pub fn share_keys(v: &mut [Recording]) {
    let mut roots: Vec<i32> = v.iter().map(|r| r.set.root.round() as i32).collect();
    roots.sort_unstable();
    roots.dedup();
    for r in v {
        let k = r.set.root.round() as i32;
        let below = roots.iter().rev().find(|x| **x < k);
        let above = roots.iter().find(|x| **x > k);
        r.set.low = below.map_or(0, |b| (b + k) / 2 + 1) as f32;
        r.set.high = above.map_or(127, |a| (a + k) / 2) as f32;
    }
}

/// A SoundFont patch or an SFZ instrument, in place of the recordings that are there. The person's own filters,
/// movement and effects stay. Returns what could not be taken over.
pub fn put_bank(s: &mut SuperSampler, b: banks::Bank) -> Vec<String> {
    s.recs = b.sampler.recs;
    let (to, from) = (&mut s.knobs, &b.sampler.knobs);
    let x = &from.sound;
    (to.sound.attack, to.sound.hold, to.sound.decay, to.sound.sustain, to.sound.release) = (x.attack, x.hold, x.decay, x.sustain, x.release);
    (to.sound.play, to.sound.turns) = (Play::Whole, x.turns);
    if from.filter[0].on {
        to.filter[0] = from.filter[0];
    }
    b.left_out
}

/// Cuts a recording and puts the slices on the keys. Returns how many there are.
pub fn slice(s: &mut SuperSampler, rec: usize, x: &Sample, cuts: Cuts, snap: bool) -> usize {
    let r = &mut s.recs[rec];
    let secs = x.frames.len() as f32 / x.rate;
    let mut v = cuts.find(x, r.set.start * secs, r.set.end * secs);
    if v.is_empty() {
        return 0;
    }
    if snap {
        v.iter_mut().for_each(|t| *t = quiet_near(x, *t));
    }
    r.cut_at(v);
    // From the middle key up, unless there are too many for that.
    r.set.root = r.set.root.min(128.0 - r.cuts.len() as f32).max(0.0);
    s.knobs.sound.play = Play::Slices;
    r.cuts.len()
}
/// The nearest moment, within 3 ms before or after, at which the wave crosses zero.
pub fn quiet_near(x: &Sample, t: f32) -> f32 {
    let i = (t * x.rate) as i64;
    let far = (x.rate * 0.003) as i64;
    let v = |i: i64| usize::try_from(i).ok().and_then(|i| x.frames.get(i)).map(|f| f[0] + f[1]);
    let zero = |i: &i64| matches!((v(*i - 1), v(*i)), (Some(a), Some(b)) if a <= 0.0 && b > 0.0 || a >= 0.0 && b < 0.0);
    let near = (0..far).flat_map(|d| [i - d, i + d]).find(zero);
    near.map_or(t, |i| i as f32 / x.rate)
}

/// The order in which slices are written into a pattern.
#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
pub enum Order {
    Same,
    Reverse,
    Shuffle,
}
/// Notes that play the slices of a recording one after the other, as long as each is.
pub fn write_slices(p: &mut Project, channel: usize, pattern: usize, rec: usize, x: &Sample, bpm: Option<f32>, order: Order) -> Result<usize, String> {
    let song = p.bpm;
    let Instrument::SuperSampler(s) = &p.channels[channel].instrument else { return Err("That channel is no Sampler.".into()) };
    let r = s.recs.get(rec).ok_or("There is no such recording.")?;
    let secs = x.frames.len() as f32 / x.rate;
    let n = if r.cuts.is_empty() { crate::super_sampler::EVEN_CUTS } else { r.cuts.len() };
    let parts: Vec<(f32, f32)> = (0..n).map(|i| r.part(i, secs)).collect();
    let whole = (parts[n - 1].1 - parts[0].0).max(0.01);
    let own = bpm.or((r.set.bpm > 0.0).then_some(r.set.bpm)).unwrap_or_else(|| tempo(r, x, song));
    let mut turn: Vec<usize> = (0..n).collect();
    match order {
        Order::Same => {}
        Order::Reverse => turn.reverse(),
        Order::Shuffle => {
            // The same every time for the same number of slices, until it is asked again with others.
            let mut seed = 0x2545_F491u32.wrapping_mul(n as u32 + 7) | 1;
            for i in (1..n).rev() {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                turn.swap(i, seed as usize % (i + 1));
            }
        }
    }
    let tick = |t: f32| (t * own / 60.0 * PPQ as f32).round() as u32;
    let mut at = 0.0;
    let mut notes = vec![];
    for i in turn {
        let long = parts[i].1 - parts[i].0;
        let (a, b) = (tick(at), tick(at + long));
        notes.push(Note::new(a, (b - a).max(1), r.key_of(i), 0.8));
        at += long;
    }
    let pat = &mut p.patterns[pattern];
    pat.steps = pat.steps.max((tick(whole).saturating_sub(STEP).div_ceil(BAR) * 16).clamp(16, 256));
    notes.retain(|n| n.start < pat.len());
    pat.notes[channel] = notes;
    Ok(n)
}

pub fn tempo(r: &Recording, x: &Sample, song: f32) -> f32 {
    let secs = (r.set.end - r.set.start) as f64 * x.frames.len() as f64 / x.rate as f64;
    crate::made::of(&r.set.path).and_then(|m| m.bpm).unwrap_or_else(|| stretch::guess(&r.title(), secs, song))
}

pub fn trim(r: &mut Recording, x: &Sample) {
    let mut s = small(r);
    sampling::trim(&mut s, x);
    (r.set.start, r.set.end) = (s.start, s.end);
}
pub fn full_level(r: &mut Recording, x: &Sample) {
    r.set.level = (20.0 * sampling::full_level(&small(r), x).log10()).clamp(-60.0, 24.0);
}
pub fn fit_tempo(r: &mut Recording, x: &Sample, bpm: Option<f32>, song: f32) {
    r.set.bpm = bpm.unwrap_or_else(|| tempo(r, x, song));
    if !matches!(r.set.time, Fit::Tempo | Fit::Stretch) {
        r.set.time = Fit::Stretch;
    }
}

/// Finds the beats of a recording whose tempo sways, and marks where in the song each belongs. `first` is the
/// second of its first beat. Returns the largest distance of a beat from an even count, in seconds.
pub fn find_beats(r: &mut Recording, x: &Sample, bpm: Option<f32>, first: Option<f32>, sensitivity: f32, song: f32) -> Result<f32, String> {
    let secs = x.frames.len() as f32 / x.rate;
    let mono: Vec<f32> = x.frames.iter().map(|f| f[0] + f[1]).collect();
    let (from, to) = (r.set.start * secs, r.set.end * secs);
    let hits: Vec<(f32, f32)> = (stretch::starts(&mono, x.rate, sensitivity).into_iter())
        .map(|h| {
            let w = &mono[h..(h + (x.rate * 0.04) as usize).min(mono.len())];
            (h as f32 / x.rate, w.iter().map(|v| v * v).sum::<f32>())
        })
        .filter(|h| h.0 >= from - 0.01 && h.0 < to)
        .collect();
    let start = first.or(hits.first().map(|h| h.0)).ok_or("It has no clear hits to find beats by. Set rec1.bpm, or give rec1.marks by hand.")?;
    let guess = bpm.unwrap_or_else(|| tempo(r, x, song));
    let mut beat = 60.0 / guess;
    let mut marks = vec![[start, 0.0]];
    let (mut at, mut k) = (start, 0);
    while at + beat < to + beat * 0.1 && k < 4000 {
        k += 1;
        let want = at + beat;
        // The strongest near where the beat should be. The nearer the better.
        let near = hits.iter().filter(|h| (h.0 - want).abs() < beat * 0.2);
        let score = |h: &(f32, f32)| h.1 * (1.0 - (h.0 - want).abs() / (beat * 0.25));
        match near.max_by(|a, b| score(a).total_cmp(&score(b))) {
            Some(h) => {
                beat += (h.0 - at - beat) * 0.3;
                beat = beat.clamp(48.0 / guess, 75.0 / guess);
                at = h.0;
                marks.push([h.0, k as f32]);
            }
            None => at = want,
        }
    }
    if marks.len() < 2 {
        return Err("Only one beat was found. Give 'bpm' if you know it, or a higher 'sensitivity'.".into());
    }
    let last = marks[marks.len() - 1];
    let per = (last[0] - start) / last[1];
    let off = marks.iter().map(|m| (m[0] - start - m[1] * per).abs()).fold(0.0, f32::max);
    // More marks than there is room for: every second beat, or fourth.
    while marks.len() > crate::super_sampler::MAX_MARKS {
        let mut n = 0;
        marks.retain(|_| {
            n += 1;
            n % 2 == 1
        });
    }
    (r.set.bpm, r.set.time, r.marks) = ((60.0 / per).clamp(20.0, 400.0), Fit::Stretch, marks);
    Ok(off)
}

/// Changes a recording and writes the result to a new file. Its cuts, marks, loop, start and end move along.
pub fn edit(r: &mut Recording, x: &Sample, steps: &[crate::editing::Step]) -> Result<(PathBuf, f32), String> {
    let secs = x.frames.len() as f32 / x.rate;
    let s = &r.set;
    let mut places = vec![s.start * secs, s.end * secs, s.loop_from * secs, s.loop_to * secs];
    places.extend(&r.cuts);
    places.extend(r.marks.iter().map(|m| m[0]));
    let mut new = Sample { rate: x.rate, frames: x.frames.clone() };
    crate::editing::run(&mut new, steps, &mut places)?;
    let path = crate::record::new_file("Samples", &format!("{} edited", r.title())).map_err(|e| format!("Could not make a file: {e}"))?;
    files::write_wav(&path, &new.frames, new.rate.round() as u32)?;
    let long = new.frames.len() as f32 / new.rate;
    let part = |t: f32, other: f32| if t.is_finite() { (t / long).clamp(0.0, 1.0) } else { other };
    let order = |a: f32, b: f32| if b > a { (a, b) } else if a > b { (b, a) } else { (0.0, 1.0) };
    (r.set.start, r.set.end) = order(part(places[0], 0.0), part(places[1], 1.0));
    (r.set.loop_from, r.set.loop_to) = order(part(places[2], 0.0), part(places[3], 1.0));
    let (cuts, marks) = places[4..].split_at(r.cuts.len());
    let mut kept: Vec<_> = (cuts.iter().copied().zip(std::mem::take(&mut r.slices))).filter(|c| c.0.is_finite()).collect();
    kept.sort_by(|a, b| a.0.total_cmp(&b.0));
    (r.cuts, r.slices) = kept.into_iter().unzip();
    let beats: Vec<f32> = r.marks.iter().map(|m| m[1]).collect();
    let mut kept: Vec<[f32; 2]> = marks.iter().copied().zip(beats).filter(|m| m.0.is_finite()).map(|(t, b)| [t, b]).collect();
    if kept.windows(2).any(|w| w[1][0] <= w[0][0]) {
        kept.clear(); // it runs backwards now
    }
    r.marks = kept;
    if r.set.name.is_empty() {
        r.set.name = r.title();
    }
    r.set.path = path.to_string_lossy().into_owned();
    Ok((path, long))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, f: impl Fn(f32) -> f32, secs: f32) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fb-recs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        let x: Vec<_> = (0..(secs * 48000.0) as usize).map(|i| [f(i as f32 / 48000.0); 2]).collect();
        files::write_wav(&p, &x, 48000).unwrap();
        p
    }
    fn tone(hz: f32) -> impl Fn(f32) -> f32 {
        move |t| ((t * hz * std::f32::consts::TAU).sin() + (t * hz * 2.0 * std::f32::consts::TAU).sin() * 0.4) * 0.4
    }

    #[test]
    fn names_tell_keys() {
        for (n, k) in [("Cello_F#3_soft", Some(54)), ("piano C4", Some(60)), ("Bb2", Some(46)), ("A-1 deep", Some(9)), ("Bass 01", None), ("drums_140_Am", None), ("Ds5-v2", Some(75)), ("D16 kick", None)] {
            assert_eq!(named_key(n), k, "{n}");
        }
    }

    #[test]
    fn files_find_their_keys() {
        // The name says the octave, the sound says that it is 20 cents flat.
        let v: Vec<_> = [(220.0, "x A3.wav"), (327.7 * 2f32.powf(-0.2 / 12.0) * 1.00589, "x E4.wav"), (440.0, "x A4.wav")].map(|(h, n)| file(n, tone(h), 0.6)).into();
        let mut s = SuperSampler::default();
        assert_eq!(add(&mut s, &v, None, 60).unwrap(), Spread::Notes);
        let set: Vec<_> = s.recs.iter().map(|r| (r.set.root, r.set.low, r.set.high)).collect();
        assert_eq!(set, [(57.0, 0.0, 60.0), (64.0, 61.0, 66.0), (69.0, 67.0, 127.0)]);
        assert!(s.recs[0].set.fine.abs() < 3.0 && (s.recs[1].set.fine - 20.0).abs() < 4.0, "{}", s.recs[1].set.fine);
        let mut s = SuperSampler::default();
        add(&mut s, &v, Some(Spread::Touch), 60).unwrap();
        assert!(s.recs[0].set.soft == 0.0 && s.recs[2].set.hard == 1.0 && s.recs[1].set.root == 57.0);
        add(&mut s, &v, Some(Spread::Keys), 40).unwrap();
        assert_eq!((s.recs.len(), s.recs[5].set.low, s.recs[5].set.high), (6, 42.0, 42.0));
        assert!(add(&mut s, &["/no/such.wav".into()], None, 60).is_err() && s.recs.len() == 6);
        let mut s = SuperSampler::default();
        add(&mut s, &["ferrobeat:Cellar break".into()], None, 60).unwrap();
        assert_eq!((s.recs[0].set.bpm, s.recs[0].set.root), (92.0, 60.0));
    }

    #[test]
    fn swaying_beats_are_found() {
        // Beats that slow down from 110 to about 96 a minute.
        let mut at = vec![0.3f32];
        for i in 0..15 {
            at.push(at[i] + 60.0 / (110.0 - i as f32));
        }
        let when = at.clone();
        let click = move |t: f32| {
            let near = when.iter().map(|w| t - w).filter(|d| *d >= 0.0).fold(9.0, f32::min);
            (near * 9000.0).sin() * 0.7 * (-near * 60.0).exp()
        };
        let x = files::load_audio(&file("beats.wav", click, 10.0)).unwrap();
        let mut r = Recording::new("beats");
        let off = find_beats(&mut r, &x, Some(108.0), None, 0.5, 120.0).unwrap();
        assert!(r.marks.len() >= 15 && off > 0.02, "{} {off}", r.marks.len());
        for m in &r.marks {
            assert!((m[0] - at[m[1] as usize]).abs() < 0.004, "beat {} at {} instead of {}", m[1], m[0], at[m[1] as usize]);
        }
        assert!(find_beats(&mut Recording::new("x"), &Sample { rate: 48000.0, frames: vec![[0.0; 2]; 48000] }, None, None, 0.5, 120.0).is_err());
    }

    #[test]
    fn slices_can_be_written_in_any_order() {
        let mut p = Project::empty();
        let c = p.add_channel("x", Instrument::SuperSampler(Box::new(SuperSampler::of("ferrobeat:Runaway break"))));
        let x = files::load_audio(Path::new("ferrobeat:Runaway break")).unwrap();
        let Instrument::SuperSampler(s) = &mut p.channels[c].instrument else { panic!() };
        assert_eq!(slice(s, 0, &x, Cuts::Parts(8), true), 8);
        for (o, first) in [(Order::Same, 60), (Order::Reverse, 67)] {
            write_slices(&mut p, c, 0, 0, &x, None, o).unwrap();
            let n = &p.patterns[0].notes[c];
            assert!(n.len() == 8 && n[0].key == first && n[1].start.abs_diff(PPQ) < 3, "{:?}", n[1]);
        }
        write_slices(&mut p, c, 0, 0, &x, None, Order::Shuffle).unwrap();
        let mut keys: Vec<_> = p.patterns[0].notes[c].iter().map(|n| n.key).collect();
        assert!(keys.windows(2).any(|w| w[1] < w[0]));
        keys.sort();
        assert_eq!(keys, (60..68).collect::<Vec<_>>());
    }
}
