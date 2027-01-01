//! Tracks: the lanes of the playlist as the person sees them, with a name, an icon and a color.
//! What someone chose wins. Anything else follows from what the lane plays.

use crate::model::*;

/// What a track looks like.
#[derive(Clone, PartialEq, Debug)]
pub struct Look {
    pub name: String,
    pub icon: &'static str,
    pub color: [u8; 3],
}

/// Every icon a track or section can have, with its drawing on a square of 24 by 24.
pub const ICONS: [(&str, &str); 21] = [
    ("drum", "M3.5 6.5h17v3.5h-17zM5 10v8.5h14V10M9 10l3 8.5 3-8.5"),
    ("wave", "M3 12c3-10 6-10 9 0s6 10 9 0"),
    ("lines", "M3 7h18M3 12h12M9 17h12"),
    ("steps", "M3 18.5h4M7.5 14h4M12 9.5h4M16.5 5h4"),
    ("keys", "M3.5 5h17v14h-17zM8 5v8h2.5V5M13.5 5v8H16V5M9.25 13v6M14.75 13v6"),
    ("horn", "M3 10.5v3h10c3.5 0 5 1.5 8 4v-11c-3 2.5-4.5 4-8 4zM6.5 13.5v4h5v-4M7.5 7v3.5M10.5 7v3.5"),
    ("tape", "M3 5.5h18v13H3zM8.5 10a2 2 0 1 0 0 4a2 2 0 0 0 0-4zM15.5 10a2 2 0 1 0 0 4a2 2 0 0 0 0-4zM8.5 14h7"),
    ("microphone", "M12 3a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0V6a3 3 0 0 1 3-3zM6 11a6 6 0 0 0 12 0M12 17v4M9 21h6"),
    ("notes", "M9 18V5l10-2v13M9 18a3 3 0 1 1-6 0a3 3 0 0 1 6 0zM19 16a3 3 0 1 1-6 0a3 3 0 0 1 6 0z"),
    ("headphones", "M4 15v-3a8 8 0 0 1 16 0v3M4 15h3v5H4zM17 15h3v5h-3z"),
    ("cymbal", "M2.5 9.5L21.5 7l-9.3 5zM12 12v8M8 20h8"),
    ("star", "M12 3l2.7 5.8 6.3.8-4.6 4.3 1.2 6.2L12 17l-5.6 3.1 1.2-6.2L3 9.6l6.3-.8z"),
    ("heart", "M12 20S4 15 4 9a4 4 0 0 1 8-1.5A4 4 0 0 1 20 9c0 6-8 11-8 11z"),
    ("bolt", "M13 2L5 14h6l-1 8 9-13h-6z"),
    ("moon", "M20 14A8.5 8.5 0 1 1 10 4a7 7 0 0 0 10 10z"),
    (
        "sun",
        "M12 8a4 4 0 1 0 0 8a4 4 0 0 0 0-8zM12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.5 1.5M17.5 17.5L19 19M19 5l-1.5 1.5M6.5 17.5L5 19",
    ),
    ("flame", "M12 22c4 0 7-3 7-7 0-5-5-7-5-13-4 2-5 6-4.5 9C8 10 7.5 9 7.5 8 6 10 5 12 5 15c0 4 3 7 7 7z"),
    ("drop", "M12 3s7 7 7 12a7 7 0 0 1-14 0C5 10 12 3 12 3z"),
    ("crown", "M4 18h16l1-11-5 4-4-7-4 7-5-4z"),
    ("diamond", "M6 4h12l4 6-10 11L2 10zM2 10h20"),
    ("cloud", "M7 19a5 5 0 0 1 0-10 6 6 0 0 1 11.5 1.5A4.3 4.3 0 0 1 18 19z"),
];
pub fn icon(name: &str) -> Option<&'static str> {
    ICONS.iter().find(|i| i.0 == name).map(|i| i.0)
}

/// The icon that suits a channel.
fn suits(c: &Channel) -> &'static str {
    let name = format!("{} {}", c.name, c.sound).to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if has(&["crash", "ride", "cymbal", "splash"]) {
        "cymbal"
    } else if has(&["bass", "808", "sub"]) && !has(&["drum", "kick"]) {
        "wave"
    } else if has(&["arp", "pluck", "sequence"]) {
        "steps"
    } else if has(&["pad", "string", "choir", "atmos", "drone"]) {
        "lines"
    } else if has(&["brass", "horn", "trumpet", "sax", "tuba", "trombone", "flute", "clarinet"]) {
        "horn"
    } else if has(&["vocal", "voice", "vox"]) {
        "microphone"
    } else {
        match &c.instrument {
            Instrument::Drum(_) | Instrument::Drums(_) => "drum",
            Instrument::Sampler(s) if s.slices.is_empty() && s.one_shot => "drum",
            Instrument::Sampler(_) | Instrument::SuperSampler(_) => "tape",
            _ => "keys",
        }
    }
}

impl Lane {
    fn plain(&self) -> bool {
        *self == Lane::default()
    }
}

impl Project {
    /// The channels that a track plays, the one with the most notes first.
    pub fn lane_channels(&self, lane: usize) -> Vec<usize> {
        let mut used = vec![false; self.patterns.len()];
        self.clips.iter().filter(|c| c.lane == lane).for_each(|c| used[c.pattern] = true);
        let mut count = vec![0; self.channels.len()];
        for p in self.patterns.iter().zip(&used).filter(|p| *p.1) {
            for (n, notes) in count.iter_mut().zip(&p.0.notes) {
                *n += notes.len();
            }
        }
        let mut all: Vec<usize> = (0..count.len()).filter(|i| count[*i] > 0).collect();
        all.sort_by_key(|i| std::cmp::Reverse(count[*i]));
        if all.is_empty() {
            all.extend(self.lanes.get(lane).and_then(|l| l.channel));
        }
        all
    }

    /// The mixer inserts that a track plays through, except the master.
    pub fn lane_inserts(&self, lane: usize) -> Vec<usize> {
        let mut all: Vec<usize> = vec![];
        let audio = self.audio.iter().filter(|c| c.lane == lane).map(|c| c.insert);
        for i in self.lane_channels(lane).into_iter().map(|c| self.channels[c].insert).chain(audio) {
            if i > 0 && !all.contains(&i) {
                all.push(i);
            }
        }
        all
    }

    /// Whether a track holds anything, or was named or given a look.
    pub fn lane_used(&self, lane: usize) -> bool {
        self.lanes.get(lane).is_some_and(|l| !l.plain())
            || self.clips.iter().any(|c| c.lane == lane)
            || self.audio.iter().any(|c| c.lane == lane)
            || self.curves.iter().any(|c| c.lane == lane)
    }
    pub fn lane_hidden(&self, lane: usize) -> bool {
        self.lanes.get(lane).is_some_and(|l| l.hidden)
    }
    /// Whether a track holds automation and nothing else.
    pub fn lane_curves(&self, lane: usize) -> bool {
        self.curves.iter().any(|c| c.lane == lane)
            && !self.clips.iter().any(|c| c.lane == lane)
            && !self.audio.iter().any(|c| c.lane == lane)
    }

    pub fn lane_look(&self, lane: usize) -> Look {
        let mine = self.lanes.get(lane);
        let channels = self.lane_channels(lane);
        let first = channels.first().map(|c| &self.channels[*c]);
        let audio = self.audio.iter().find(|c| c.lane == lane);
        let curve = self.curves.iter().find(|c| c.lane == lane);
        let pattern = self.clips.iter().find(|c| c.lane == lane).map(|c| &self.patterns[c.pattern].name);
        let name = || match (channels.len(), first, pattern, audio, curve) {
            (1, Some(c), ..) => c.name.clone(),
            (_, _, Some(p), ..) => p.clone(),
            (.., Some(a), _) => a.name.clone(),
            (.., Some(c)) => self.target_name(&c.target),
            _ => format!("Track {}", lane + 1),
        };
        // A track of curves takes after the track that they change.
        let of = curve.filter(|_| pattern.is_none() && audio.is_none()).and_then(|c| match &c.target {
            crate::auto::Target::Channel { channel, .. } => self.channels.get(*channel),
            crate::auto::Target::Insert { insert, .. } => self.channels.iter().find(|c| c.insert == *insert),
            _ => None,
        });
        let drums = channels.len() > 1 && channels.iter().all(|c| suits(&self.channels[*c]) != "keys");
        Look {
            name: mine.filter(|l| !l.name.is_empty()).map_or_else(name, |l| l.name.clone()),
            icon: (mine.and_then(|l| icon(&l.icon))).or(drums.then_some("drum")).or(first.map(suits)).unwrap_or("tape"),
            color: (mine.and_then(|l| l.color)).or(first.or(of).map(|c| c.color)).unwrap_or(PALETTE[10]),
        }
    }

    /// Puts a track in another place and moves the ones between along.
    pub fn move_lane(&mut self, from: usize, to: usize) {
        if from.max(to) >= LANES || from == to {
            return;
        }
        self.lane_mut(from.max(to));
        let l = self.lanes.remove(from);
        self.lanes.insert(to, l);
        let place = |l: &mut usize| {
            *l = match *l {
                x if x == from => to,
                x if from < x && x <= to => x - 1,
                x if to <= x && x < from => x + 1,
                x => x,
            }
        };
        self.clips.iter_mut().for_each(|c| place(&mut c.lane));
        self.audio.iter_mut().for_each(|c| place(&mut c.lane));
        self.curves.iter_mut().for_each(|c| place(&mut c.lane));
        while self.lanes.last().is_some_and(Lane::plain) {
            self.lanes.pop();
        }
    }

    /// Takes a track out with everything on it. The tracks below keep their places.
    pub fn clear_lane(&mut self, lane: usize) {
        self.clips.retain(|c| c.lane != lane);
        self.audio.retain(|c| c.lane != lane);
        self.curves.retain(|c| c.lane != lane);
        if let Some(l) = self.lanes.get_mut(lane) {
            *l = Lane::default();
        }
    }

    /// A second track like this one, right below it. Its parts have patterns of their own.
    pub fn copy_track(&mut self, lane: usize) -> Option<usize> {
        let free = (0..LANES).find(|l| !self.lane_used(*l))?;
        let mut same: Vec<(usize, usize)> = vec![];
        for mut c in self.clips.clone().into_iter().filter(|c| c.lane == lane) {
            c.pattern = match same.iter().find(|s| s.0 == c.pattern) {
                Some(s) => s.1,
                None => {
                    self.patterns.push(self.patterns[c.pattern].clone());
                    same.push((c.pattern, self.patterns.len() - 1));
                    self.patterns.len() - 1
                }
            };
            c.lane = free;
            self.clips.push(c);
        }
        let audio: Vec<_> = self.audio.iter().filter(|c| c.lane == lane).cloned().collect();
        self.audio.extend(audio.into_iter().map(|c| AudioClip { lane: free, ..c }));
        let look = self.lane_look(lane);
        *self.lane_mut(free) =
            Lane { name: format!("{} copy", look.name), ..self.lanes.get(lane).cloned().unwrap_or_default() };
        let to = if free > lane { lane + 1 } else { lane };
        self.move_lane(free, to);
        Some(to)
    }

    /// A new track with a sound of its own and an empty part of four bars, starting at bar `at`.
    /// Gives the track, its channel and its pattern.
    pub fn add_track(&mut self, name: &str, instrument: Instrument, at: u32) -> Option<(usize, usize, usize)> {
        if self.channels.len() >= MAX_CHANNELS {
            return None;
        }
        let lane = self.next_lane()?;
        let channel = self.add_channel(name, instrument);
        let pattern = self.place_channel(channel, lane, at);
        Some((lane, channel, pattern))
    }
    /// The same for a ready-made sound, with how it is to be played.
    pub fn add_sound_track(&mut self, sound: &crate::presets::Preset, at: u32) -> Option<(usize, usize, usize)> {
        let new = self.add_track(&sound.name, sound.instrument.clone(), at)?;
        sound.put_on(&mut self.channels[new.1]);
        Some(new)
    }
    /// The first free lane after every used one, or any other.
    pub fn next_lane(&self) -> Option<usize> {
        let lane = (0..LANES).rev().find(|l| self.lane_used(*l)).map_or(0, |l| l + 1);
        if lane < LANES { Some(lane) } else { (0..LANES).find(|l| !self.lane_used(*l)) }
    }
    /// Gives a channel a track, with one empty part.
    pub fn place_channel(&mut self, channel: usize, lane: usize, at: u32) -> usize {
        let name = self.channels[channel].name.clone();
        let pattern = self.add_pattern();
        let p = &mut self.patterns[pattern];
        (p.name, p.steps) = (name, 4 * self.meter.steps());
        let bar = self.meter.bar();
        self.clips.push(Clip::new(pattern, lane, at * bar, 4 * bar));
        self.lane_mut(lane).channel = Some(channel);
        pattern
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_song_takes_no_more_tracks_and_keeps_its_sounds() {
        let mut p = Project::demo();
        let sound = crate::presets::all().iter().find(|s| s.instrument.is_large()).unwrap();
        while let Some((_, channel, _)) = p.add_sound_track(sound, 0) {
            assert_eq!(p.channels[channel].sound, sound.name);
        }
        assert!((0..LANES).all(|l| p.lane_used(l)));
        let before = p.clone();
        assert!(p.add_sound_track(sound, 0).is_none());
        assert_eq!(p, before);
    }

    #[test]
    fn a_track_looks_like_what_it_plays_until_told_otherwise() {
        let mut p = Project::demo();
        assert_eq!(p.lane_look(0).name, "Beat");
        assert_eq!(p.lane_look(0).icon, "drum");
        assert_eq!((p.lane_look(2).name.as_str(), p.lane_look(2).icon), ("Pluck", "steps"));
        assert_eq!(p.lane_look(2).color, p.channels[6].color);
        let l = p.lane_mut(2);
        (l.name, l.icon, l.color) = ("Bass 2".into(), "bolt".into(), Some([1, 2, 3]));
        assert_eq!(p.lane_look(2), Look { name: "Bass 2".into(), icon: "bolt", color: [1, 2, 3] });
        p.lane_mut(2).icon = "no such icon".into();
        assert_eq!(p.lane_look(2).icon, "steps");
    }

    #[test]
    fn moving_a_track_takes_its_clips_along_and_back() {
        let old = Project::demo();
        for (from, to) in [(0, 2), (2, 0), (1, 5), (0, LANES - 1)] {
            let mut p = old.clone();
            p.move_lane(from, to);
            let (a, b) = (old.clips.iter().filter(|c| c.lane == from), p.clips.iter().filter(|c| c.lane == to));
            assert!(a.map(|c| (c.pattern, c.start)).eq(b.map(|c| (c.pattern, c.start))));
            p.move_lane(to, from);
            assert!(p == old, "{from} to {to}");
        }
    }

    #[test]
    fn a_new_track_is_ready_to_write_on() {
        let mut p = Project::demo();
        let (lane, channel, pattern) = p.add_track("Strings", Instrument::Synth(Synth::default()), 4).unwrap();
        assert_eq!((lane, p.channels[channel].name.as_str()), (3, "Strings"));
        let look = p.lane_look(lane);
        assert_eq!((look.name.as_str(), look.color), ("Strings", p.channels[channel].color));
        assert!(p.clips.iter().any(|c| c.pattern == pattern && c.start == 4 * BAR && c.lane == lane));
        p.clear_lane(lane);
        assert!(!p.lane_used(lane));
    }
}
