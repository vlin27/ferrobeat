//! Song sections, such as Verse and Chorus: named stretches of the playlist that lie end to end from
//! its start. Changing one takes the music in it along.

use crate::auto::{Curve, Point, Tempo};
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Section {
    pub name: String,
    pub bars: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
}
impl Section {
    pub fn new(name: impl Into<String>, bars: u32) -> Section {
        Section { name: name.into(), bars, icon: String::new(), color: None }
    }
    pub fn len(&self, meter: Meter) -> u32 {
        self.bars * meter.bar()
    }
}

/// Sections are this long until someone sets them.
pub const USUAL: u32 = 8;
/// Short of what fits in the longest song when its bars are longer than four beats.
const MAX_BARS: u32 = MAX_TICK / BAR;

#[derive(Clone, PartialEq, Debug)]
pub enum Change {
    /// An empty section before number `at`.
    Add {
        at: usize,
        name: String,
        bars: u32,
    },
    /// Made longer, its clips repeat and its curves stretch. Made shorter, they are cut and squeezed.
    Resize {
        at: usize,
        bars: u32,
    },
    /// `to` is its number afterwards.
    Move {
        at: usize,
        to: usize,
    },
    /// `to` is the number of the copy.
    Copy {
        at: usize,
        to: usize,
    },
    Remove {
        at: usize,
    },
}

/// A stretch of a clip, as it was before the change, and where it goes.
#[derive(Clone)]
struct Piece {
    of: usize,
    part: Range<u32>,
    start: u32,
    len: u32,
}
impl Piece {
    fn whole(of: usize, start: u32, len: u32) -> Piece {
        Piece { of, part: 0..len, start, len }
    }
    /// What lies within a window, counted from the window's start.
    fn within(&self, w: &Range<u32>) -> Option<Piece> {
        let (a, b) = (self.start.max(w.start), (self.start + self.len).min(w.end));
        let from = self.part.start + (a - self.start.min(a));
        (a < b).then(|| Piece { of: self.of, part: from..from + (b - a), start: a - w.start, len: b - a })
    }
    fn moved(mut self, by: u32) -> Piece {
        self.start += by;
        self
    }
    /// Whether another piece carries on where this one stops, so that they are one clip still.
    fn runs_into(&self, next: &Piece) -> bool {
        let plain = |p: &Piece| p.len == p.part.end - p.part.start;
        let meets = self.start + self.len == next.start && self.part.end == next.part.start;
        self.of == next.of && meets && plain(self) && plain(next)
    }
}

/// The music of one section, or of the whole song.
#[derive(Clone, Default)]
struct Music {
    clips: Vec<Piece>,
    audio: Vec<Piece>,
    curves: Vec<Piece>,
}
impl Music {
    fn all(p: &Project) -> Music {
        fn whole(all: impl Iterator<Item = (u32, u32)>) -> Vec<Piece> {
            all.enumerate().map(|(i, (start, len))| Piece::whole(i, start, len)).collect()
        }
        Music {
            clips: whole(p.clips.iter().map(|c| (c.start, c.len))),
            audio: whole(p.audio.iter().map(|c| (c.start, c.len))),
            curves: whole(p.curves.iter().map(|c| (c.start, c.len))),
        }
    }
    fn each(&self, f: impl Fn(&[Piece]) -> Vec<Piece>) -> Music {
        Music { clips: f(&self.clips), audio: f(&self.audio), curves: f(&self.curves) }
    }
    fn within(&self, w: Range<u32>) -> Music {
        self.each(|all| all.iter().filter_map(|p| p.within(&w)).collect())
    }
    fn resized(&self, old: u32, new: u32) -> Music {
        let mut m = self.each(|all| {
            let rounds = (0..new.div_ceil(old)).flat_map(|i| all.iter().map(move |p| p.clone().moved(i * old)));
            rounds.filter_map(|p| p.within(&(0..new))).collect()
        });
        m.curves = self.curves.clone();
        let place = |t: u32| (t as u64 * new as u64 / old as u64) as u32;
        for c in &mut m.curves {
            let end = place(c.start + c.len);
            c.start = place(c.start);
            c.len = end - c.start;
        }
        m
    }
    fn add(&mut self, m: Music, at: u32) {
        for (all, new) in [(&mut self.clips, m.clips), (&mut self.audio, m.audio), (&mut self.curves, m.curves)] {
            for p in new.into_iter().map(|p| p.moved(at)) {
                match all.iter_mut().find(|q| q.runs_into(&p)) {
                    Some(q) => {
                        q.part.end = p.part.end;
                        q.len += p.len;
                    }
                    None => all.push(p),
                }
            }
        }
    }
}

fn cut_clip(c: &Clip, p: &Piece, pattern: u32) -> Clip {
    Clip { start: p.start, len: p.len, offset: (c.offset + p.part.start) % pattern, ..*c }
}
fn cut_audio(c: &AudioClip, p: &Piece, tempo: &Tempo) -> AudioClip {
    let mut new = AudioClip { start: p.start, len: p.len, ..c.clone() };
    if p.part.start > 0 {
        new.offset = c.file_secs(p.part.start as f64, tempo) as f32;
        new.fade_in = 0.0;
    }
    if p.part.end < c.len {
        new.fade_out = 0.0;
    }
    new
}
fn cut_curve(c: &Curve, p: &Piece) -> Curve {
    let mut new = Curve { start: p.start, len: p.len, ..c.clone() };
    let Range { start: a, end: b } = p.part;
    if a > 0 || b < c.len {
        let edge = |tick: u32| {
            let before = c.points.iter().rev().find(|q| q.tick <= tick);
            Point { tick, value: c.at(tick as f64), hold: before.is_some_and(|q| q.hold) }
        };
        let inside = c.points.iter().filter(|q| a < q.tick && q.tick < b);
        new.points = [edge(a)].into_iter().chain(inside.copied()).chain([edge(b)]).collect();
        new.points.iter_mut().for_each(|q| q.tick -= a);
    }
    let old = (b - a) as u64;
    if p.len as u64 != old {
        new.points.iter_mut().for_each(|q| q.tick = (q.tick as u64 * p.len as u64 / old) as u32);
    }
    new
}

impl Project {
    /// The song's sections, with usual ones for any part of the song that has none.
    pub fn all_sections(&self) -> Vec<Section> {
        let mut all = self.sections.clone();
        let mut left = (self.song_len() / self.meter.bar()).saturating_sub(all.iter().map(|s| s.bars).sum());
        let empty = self.clips.is_empty() && self.audio.is_empty();
        if all.is_empty() && empty {
            left = USUAL;
        }
        if empty && !all.is_empty() {
            left = 0;
        }
        while left > 0 {
            let bars = left.min(USUAL);
            all.push(Section::new(format!("Section {}", all.len() + 1), bars));
            left -= bars;
        }
        all
    }

    /// Names the stretches of the song and leaves the music where it is.
    pub fn set_sections(&mut self, all: Vec<Section>) -> Result<(), String> {
        if all.iter().any(|s| s.bars == 0) || all.iter().map(|s| s.bars as u64).sum::<u64>() > MAX_BARS as u64 {
            return Err(format!("A section needs at least one bar, and a song can have {MAX_BARS}."));
        }
        self.sections = all;
        Ok(())
    }

    /// Changes the sections and the music in them. On an error nothing changes.
    pub fn change_sections(&mut self, change: Change) -> Result<(), String> {
        let old = self.all_sections();
        let song = Music::all(self);
        let mut at = 0;
        let mut parts: Vec<(Section, Music)> = vec![];
        for s in old {
            let len = s.len(self.meter);
            parts.push((s, song.within(at..at + len)));
            at += len;
        }
        // Curves can go on after the last section.
        let rest = song.within(at..u32::MAX);
        let count = parts.len();
        let real = |i: usize| {
            let last = count.saturating_sub(1);
            if i < count { Ok(()) } else { Err(format!("There is no section {i}. They run from 0 to {last}.")) }
        };
        let room = |i: usize| if i <= count { Ok(()) } else { Err(format!("A new section can go to 0 to {count}.")) };
        let fits = |n: u32| if n > 0 { Ok(()) } else { Err("A section needs at least one bar.".to_string()) };
        match change {
            Change::Add { at, name, bars } => {
                room(at).and(fits(bars))?;
                parts.insert(at, (Section::new(name, bars), Music::default()));
            }
            Change::Resize { at, bars } => {
                real(at).and(fits(bars))?;
                let (s, m) = &mut parts[at];
                if bars > MAX_BARS {
                    return Err(format!("A song can have {MAX_BARS} bars."));
                }
                if bars != s.bars {
                    *m = m.resized(s.len(self.meter), bars * self.meter.bar());
                    s.bars = bars;
                }
            }
            Change::Move { at, to } => {
                real(at).and(real(to))?;
                let s = parts.remove(at);
                parts.insert(to, s);
            }
            Change::Copy { at, to } => {
                real(at).and(room(to))?;
                parts.insert(to, parts[at].clone());
            }
            Change::Remove { at } => {
                real(at)?;
                parts.remove(at);
            }
        }
        if parts.iter().map(|(s, _)| s.bars as u64).sum::<u64>() > MAX_BARS as u64 {
            return Err(format!("A song can have {MAX_BARS} bars."));
        }

        let (mut new, mut at) = (Music::default(), 0);
        self.sections.clear();
        for (s, m) in parts {
            new.add(m, at);
            at += s.len(self.meter);
            self.sections.push(s);
        }
        new.add(rest, at);
        // A sliver is left over where a clip began or ended just off the edge of a section.
        for all in [&mut new.clips, &mut new.audio, &mut new.curves] {
            all.retain(|p| p.len >= STEP);
            // Clips keep their old order, and with it their numbers.
            all.sort_by_key(|p| (p.of, p.start));
        }
        let tempo = Tempo::new(self);
        let clip = |p: &Piece| {
            let c = &self.clips[p.of];
            cut_clip(c, p, self.patterns[c.pattern].len())
        };
        let clips = new.clips.iter().map(clip).collect();
        self.audio = new.audio.iter().map(|p| cut_audio(&self.audio[p.of], p, &tempo)).collect();
        self.curves = new.curves.iter().map(|p| cut_curve(&self.curves[p.of], p)).collect();
        self.clips = clips;
        Ok(())
    }

    /// Cuts what a track plays where a stretch of the song begins and ends.
    pub fn cut_part(&mut self, lane: usize, w: &Range<u32>) {
        let tempo = Tempo::new(self);
        for at in [w.start, w.end] {
            for i in 0..self.clips.len() {
                let c = self.clips[i];
                if c.lane == lane && c.start < at && at < c.start + c.len {
                    let (a, b) = (at - c.start, c.len);
                    let plen = self.patterns[c.pattern].len();
                    let piece = Piece { of: i, part: a..b, start: at, len: b - a };
                    self.clips.push(cut_clip(&c, &piece, plen));
                    self.clips[i].len = a;
                }
            }
            for i in 0..self.audio.len() {
                let c = self.audio[i].clone();
                if c.lane == lane && c.start < at && at < c.start + c.len {
                    let (a, b) = (at - c.start, c.len);
                    let piece = Piece { of: i, part: a..b, start: at, len: b - a };
                    self.audio.push(cut_audio(&c, &piece, &tempo));
                    (self.audio[i].len, self.audio[i].fade_out) = (a, 0.0);
                }
            }
        }
    }
    /// Silences a track for a stretch of the song.
    pub fn clear_part(&mut self, lane: usize, w: &Range<u32>) {
        self.cut_part(lane, w);
        self.clips.retain(|c| c.lane != lane || !w.contains(&c.start));
        self.audio.retain(|c| c.lane != lane || !w.contains(&c.start));
    }
    /// Lets a track play in a stretch where it is silent, the same as in the stretch before or, failing
    /// that, after it. False when the track plays nothing anywhere.
    pub fn fill_part(&mut self, lane: usize, w: &Range<u32>) -> bool {
        let len = w.end - w.start;
        let far = |start: u32| if start < w.start { (0, w.start - start) } else { (1, start - w.start) };
        if let Some(c) = self.clips.iter().filter(|c| c.lane == lane).min_by_key(|c| far(c.start)) {
            self.clips.push(Clip::new(c.pattern, lane, w.start, len));
        } else if let Some(c) = self.audio.iter().filter(|c| c.lane == lane).min_by_key(|c| far(c.start)) {
            let new = AudioClip { start: w.start, len: c.len.min(len), ..c.clone() };
            self.audio.push(new);
        } else {
            return false;
        }
        true
    }
    /// Puts what a track plays in one stretch into another, in place of what it plays there.
    pub fn copy_part(&mut self, lane: usize, from: &Range<u32>, to: &Range<u32>) {
        self.cut_part(lane, from);
        self.clear_part(lane, to);
        let len = to.end - to.start;
        let place = |start: u32, long: u32| {
            let at = start - from.start;
            (at < len).then(|| (to.start + at, long.min(len - at)))
        };
        let clips: Vec<Clip> =
            self.clips.iter().filter(|c| c.lane == lane && from.contains(&c.start)).cloned().collect();
        // One part that filled its stretch fills a longer one as well.
        let whole = clips.len() == 1 && clips[0].len == from.end - from.start;
        for c in clips {
            if let Some((start, short)) = place(c.start, c.len) {
                self.clips.push(Clip { start, len: if whole { len } else { short }, ..c });
            }
        }
        let audio: Vec<_> = self.audio.iter().filter(|c| c.lane == lane && from.contains(&c.start)).cloned().collect();
        for c in audio {
            if let Some((start, len)) = place(c.start, c.len) {
                self.audio.push(AudioClip { start, len, ..c });
            }
        }
    }
    /// Gives the parts of a track in one stretch a pattern of their own with these notes, when others
    /// play the same one. Returns the number of the pattern that they play afterwards.
    pub fn own_part(&mut self, lane: usize, w: &Range<u32>, pattern: usize, new: Pattern) -> usize {
        let inside = |c: &Clip| c.lane == lane && c.start >= w.start && c.start + c.len <= w.end;
        if self.clips.iter().all(|c| c.pattern != pattern || inside(c)) {
            self.patterns[pattern] = new;
            return pattern;
        }
        self.cut_part(lane, w);
        self.patterns.push(new);
        let own = self.patterns.len() - 1;
        for c in self.clips.iter_mut().filter(|c| c.pattern == pattern && inside(c)) {
            c.pattern = own;
        }
        own
    }

    pub(crate) fn tame_sections(&mut self) {
        let mut left = MAX_BARS;
        self.sections.retain_mut(|s| {
            s.bars = s.bars.clamp(1, MAX_BARS).min(left);
            left -= s.bars;
            s.bars > 0
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auto::{Owner, height};

    /// Intro 4, Verse 4, Chorus 4, over the demo song's 12 bars.
    fn song() -> Project {
        let mut p = Project::demo();
        p.sections = ["Intro", "Verse", "Chorus"].map(|n| Section::new(n, 4)).into();
        p
    }
    fn names(p: &Project) -> Vec<(&str, u32)> {
        p.sections.iter().map(|s| (s.name.as_str(), s.bars)).collect()
    }
    /// Every note of the song: when, which channel and key.
    fn heard(p: &Project) -> Vec<(u32, usize, u8)> {
        let mut out = vec![];
        for c in &p.clips {
            let pat = &p.patterns[c.pattern];
            for t in 0..c.len {
                let at = (t + c.offset) % pat.len();
                for (ch, notes) in pat.notes.iter().enumerate() {
                    out.extend(notes.iter().filter(|n| n.start == at).map(|n| (c.start + t, ch, n.key)));
                }
            }
        }
        out.sort();
        out
    }
    fn part(all: &[(u32, usize, u8)], bars: Range<u32>) -> Vec<(u32, usize, u8)> {
        let inside = all.iter().filter(|n| bars.contains(&(n.0 / BAR)));
        inside.map(|n| (n.0 - bars.start * BAR, n.1, n.2)).collect()
    }
    fn one_long_clip() -> Project {
        let mut p = song();
        p.clips = vec![Clip { offset: BAR, ..Clip::new(1, 0, 0, 12 * BAR) }];
        p
    }

    #[test]
    fn songs_without_sections_get_usual_ones() {
        let mut p = Project::demo();
        assert_eq!(p.all_sections(), [Section::new("Section 1", 8), Section::new("Section 2", 4)]);
        p.sections = vec![Section::new("Intro", 2)];
        assert_eq!(p.all_sections().iter().map(|s| s.bars).collect::<Vec<_>>(), [2, 8, 2]);
        assert_eq!(Project::empty().all_sections(), [Section::new("Section 1", 8)]);
        let text = serde_json::to_string(&Project::demo()).unwrap();
        assert!(!text.contains("sections"));
        assert!(serde_json::from_str::<Project>(&text).unwrap() == Project::demo());
    }

    #[test]
    fn there_and_back_changes_nothing() {
        for mut p in [song(), one_long_clip()] {
            p.add_curve(Owner::Channel(4).target("volume"), 0.5);
            p.curves[0].points[1].value = 1.0;
            p.audio.push(AudioClip { fade_in: 1.0, ..AudioClip::new("a".into(), "a".into(), 5, BAR, 9 * BAR) });
            let before = p.clone();
            for c in [Change::Resize { at: 1, bars: 4 }, Change::Move { at: 1, to: 1 }] {
                p.change_sections(c.clone()).unwrap();
                assert!(p == before, "{c:?}");
            }
            let was = heard(&p);
            p.change_sections(Change::Move { at: 0, to: 2 }).unwrap();
            p.change_sections(Change::Move { at: 2, to: 0 }).unwrap();
            assert_eq!(heard(&p), was);
        }
    }

    #[test]
    fn sections_take_their_notes_along() {
        for mut p in [song(), one_long_clip()] {
            let was = heard(&p);
            p.change_sections(Change::Move { at: 2, to: 0 }).unwrap();
            assert_eq!(names(&p), [("Chorus", 4), ("Intro", 4), ("Verse", 4)]);
            let now = heard(&p);
            assert_eq!(part(&now, 0..4), part(&was, 8..12));
            assert_eq!(part(&now, 4..12), part(&was, 0..8));

            p.change_sections(Change::Copy { at: 0, to: 3 }).unwrap();
            assert_eq!(part(&heard(&p), 12..16), part(&was, 8..12));
            p.change_sections(Change::Add { at: 1, name: "Break".into(), bars: 2 }).unwrap();
            assert!(part(&heard(&p), 4..6).is_empty());
            assert_eq!(part(&heard(&p), 6..14), part(&was, 0..8));
            p.change_sections(Change::Remove { at: 0 }).unwrap();
            p.change_sections(Change::Remove { at: 0 }).unwrap();
            assert_eq!(names(&p), [("Intro", 4), ("Verse", 4), ("Chorus", 4)]);
            assert_eq!(heard(&p), was);
        }
    }

    #[test]
    fn longer_repeats_and_shorter_cuts() {
        for mut p in [song(), one_long_clip()] {
            let was = heard(&p);
            p.change_sections(Change::Resize { at: 1, bars: 6 }).unwrap();
            let now = heard(&p);
            assert_eq!(part(&now, 4..8), part(&was, 4..8));
            assert_eq!(part(&now, 8..10), part(&was, 4..6));
            assert_eq!(part(&now, 10..14), part(&was, 8..12));
            p.change_sections(Change::Resize { at: 1, bars: 1 }).unwrap();
            let now = heard(&p);
            assert_eq!(part(&now, 4..5), part(&was, 4..5));
            assert_eq!(part(&now, 5..9), part(&was, 8..12));
            assert_eq!(now.len(), part(&was, 0..5).len() + part(&was, 8..12).len());
        }
    }

    #[test]
    fn curves_stretch_and_audio_keeps_its_place_in_the_file() {
        let mut p = song();
        p.bpm = 120.0; // 2 seconds a bar
        p.add_curve(Owner::Channel(4).target("volume"), 0.0);
        p.curves[0].points[1].value = 1.0;
        let clip = AudioClip::new("a".into(), "a".into(), 5, 2 * BAR, 10 * BAR);
        p.audio.push(AudioClip { offset: 3.0, fade_in: 1.0, fade_out: 1.0, ..clip });
        let h = |p: &Project, bar: f64| height(p.curves.iter(), bar * BAR as f64).unwrap();
        p.change_sections(Change::Resize { at: 1, bars: 8 }).unwrap();
        for (new, old) in [(2.0, 2.0), (8.0, 6.0), (11.9, 7.95), (14.0, 10.0)] {
            assert!((h(&p, new) - old as f32 / 12.0).abs() < 1e-3, "{new}");
        }
        p.change_sections(Change::Resize { at: 1, bars: 4 }).unwrap();
        p.change_sections(Change::Move { at: 2, to: 0 }).unwrap();
        let chorus = p.audio.iter().find(|c| c.start == 0).unwrap();
        assert_eq!((chorus.offset, chorus.len, chorus.fade_in, chorus.fade_out), (15.0, 4 * BAR, 0.0, 1.0));
        let intro = p.audio.iter().find(|c| c.start == 6 * BAR).unwrap();
        assert_eq!((intro.offset, intro.fade_in, intro.fade_out), (3.0, 1.0, 0.0));
    }

    #[test]
    fn one_part_changes_and_the_rest_stay() {
        let mut p = one_long_clip();
        let old = heard(&p);
        let (lane, pattern) = (p.clips[0].lane, p.clips[0].pattern);
        let whole = p.clips[0].start..p.clips[0].start + p.clips[0].len;
        let w = 4 * BAR..8 * BAR;
        assert!(whole.start <= w.start && w.end <= whole.end);
        let beside = |p: &Project| heard(p).into_iter().filter(|n| !w.contains(&n.0)).collect::<Vec<_>>();
        let rest = beside(&p);

        let mut q = p.clone();
        q.clear_part(lane, &w);
        assert_eq!(heard(&q), rest);
        assert!(q.fill_part(lane, &w));
        assert_eq!(heard(&q).len(), old.len());

        let mut new = p.patterns[pattern].clone();
        new.notes.iter_mut().for_each(Vec::clear);
        let own = p.own_part(lane, &w, pattern, new.clone());
        assert_ne!(own, pattern);
        assert_eq!(heard(&p), rest);
        // Now it has its own, so another change makes no more of them.
        assert_eq!(p.own_part(lane, &w, own, new), own);
        p.copy_part(lane, &(0..4 * BAR), &w);
        assert_eq!(heard(&p), old);
    }

    #[test]
    fn impossible_changes_are_refused() {
        let mut p = song();
        let before = p.clone();
        for c in [
            Change::Resize { at: 3, bars: 4 },
            Change::Resize { at: 0, bars: 0 },
            Change::Resize { at: 0, bars: u32::MAX },
            Change::Move { at: 0, to: 3 },
            Change::Copy { at: 0, to: 4 },
            Change::Add { at: 0, name: "x".into(), bars: 1999 },
            Change::Remove { at: 9 },
        ] {
            assert!(p.change_sections(c.clone()).is_err(), "{c:?}");
            assert!(p == before);
        }
        p.sections = vec![Section::new("a", 0), Section::new("b", u32::MAX), Section::new("c", 5)];
        p.sanitize();
        assert_eq!(names(&p), [("a", 1), ("b", 1999)]);
    }
}
