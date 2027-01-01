//! Tools that change a group of notes at once, and the chords and scales they use.

use crate::model::*;
use serde::{Deserialize, Serialize};

pub const CHORDS: &[(&str, &[i32])] = &[
    ("maj", &[0, 4, 7]),
    ("min", &[0, 3, 7]),
    ("7", &[0, 4, 7, 10]),
    ("maj7", &[0, 4, 7, 11]),
    ("min7", &[0, 3, 7, 10]),
    ("maj9", &[0, 4, 7, 11, 14]),
    ("min9", &[0, 3, 7, 10, 14]),
    ("9", &[0, 4, 7, 10, 14]),
    ("min11", &[0, 3, 7, 10, 14, 17]),
    ("add9", &[0, 4, 7, 14]),
    ("minadd9", &[0, 3, 7, 14]),
    ("6", &[0, 4, 7, 9]),
    ("min6", &[0, 3, 7, 9]),
    ("sus2", &[0, 2, 7]),
    ("sus4", &[0, 5, 7]),
    ("dim", &[0, 3, 6]),
    ("dim7", &[0, 3, 6, 9]),
    ("min7b5", &[0, 3, 6, 10]),
    ("aug", &[0, 4, 8]),
    ("7#9", &[0, 4, 7, 10, 15]),
    ("5", &[0, 7, 12]),
    ("octave", &[0, 12]),
];
pub const SCALES: &[(&str, &[u8])] = &[
    ("major", &[0, 2, 4, 5, 7, 9, 11]),
    ("minor", &[0, 2, 3, 5, 7, 8, 10]),
    ("harmonic minor", &[0, 2, 3, 5, 7, 8, 11]),
    ("melodic minor", &[0, 2, 3, 5, 7, 9, 11]),
    ("dorian", &[0, 2, 3, 5, 7, 9, 10]),
    ("phrygian", &[0, 1, 3, 5, 7, 8, 10]),
    ("phrygian dominant", &[0, 1, 4, 5, 7, 8, 10]),
    ("lydian", &[0, 2, 4, 6, 7, 9, 11]),
    ("mixolydian", &[0, 2, 4, 5, 7, 9, 10]),
    ("locrian", &[0, 1, 3, 5, 6, 8, 10]),
    ("major pentatonic", &[0, 2, 4, 7, 9]),
    ("minor pentatonic", &[0, 3, 5, 7, 10]),
    ("blues", &[0, 3, 5, 6, 7, 10]),
    ("hirajoshi", &[0, 2, 3, 7, 8]),
];
pub fn chord(name: &str) -> Option<&'static [i32]> {
    CHORDS.iter().find(|c| c.0.eq_ignore_ascii_case(name)).map(|c| c.1)
}
pub fn scale(name: &str) -> Option<&'static [u8]> {
    SCALES.iter().find(|c| c.0.eq_ignore_ascii_case(name)).map(|c| c.1)
}
pub fn in_scale(key: u8, root: u8, scale: &[u8]) -> bool {
    scale.contains(&((key + 12 - root % 12) % 12))
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arp {
    Up,
    Down,
    UpDown,
    Random,
}

/// Times are in ticks.
#[derive(Clone, PartialEq, Debug)]
pub enum Tool {
    /// Pulls starts towards the grid: 1 is all the way.
    Quantize {
        grid: u32,
        strength: f32,
    },
    Transpose(i32),
    /// Moves notes outside a scale to the nearest key inside it.
    Fit {
        root: u8,
        scale: &'static [u8],
    },
    /// Each note lasts until the next one starts.
    Legato,
    /// Spreads the notes of each chord, from the lowest up.
    Strum(u32),
    /// Small random differences in time and loudness.
    Humanize {
        time: u32,
        velocity: f32,
        seed: u32,
    },
    /// Plays chords one note at a time.
    Arpeggiate {
        how: Arp,
        step: u32,
        octaves: u32,
        gate: f32,
    },
    /// Cuts long notes into pieces.
    Chop(u32),
    Reverse,
    /// Stretches time: 2 is half as fast.
    Stretch(f32),
    /// Loudness from the first note to the last.
    Ramp {
        from: f32,
        to: f32,
    },
    /// Turns each note into the bottom of a chord.
    Chord(&'static [i32]),
}

/// A steady stream of numbers from -1 to 1 that is the same for the same seed.
fn noise(seed: u32) -> impl FnMut() -> f32 {
    let mut x = seed.wrapping_mul(2_654_435_761) | 1;
    move || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}
fn key(k: i32) -> u8 {
    k.clamp(0, 127) as u8
}

impl Tool {
    /// Changes the given notes, and may add or remove some.
    pub fn run(&self, notes: &[Note]) -> Vec<Note> {
        let mut v = notes.to_vec();
        v.sort_by_key(|n| (n.start, n.key));
        let (first, end) = v.iter().fold((u32::MAX, 0), |a, n| (a.0.min(n.start), a.1.max(n.start + n.len)));
        // Notes that start together, lowest first.
        let groups: Vec<Vec<Note>> = v.chunk_by(|a, b| a.start == b.start).map(<[Note]>::to_vec).collect();
        match *self {
            Tool::Quantize { grid, strength } => {
                let g = grid.max(1) as f32;
                for n in &mut v {
                    let t = n.start as f32;
                    n.start = (t + ((t / g).round() * g - t) * strength).round().max(0.0) as u32;
                }
            }
            Tool::Transpose(by) => v.iter_mut().for_each(|n| n.key = key(n.key as i32 + by)),
            Tool::Fit { root, scale } => {
                for n in &mut v {
                    let near = (0..12).flat_map(|d| [-d, d]).map(|d| n.key as i32 + d);
                    let near = near.filter(|k| (0..128).contains(k)).map(key).find(|k| in_scale(*k, root, scale));
                    n.key = near.unwrap_or(n.key);
                }
            }
            Tool::Legato => {
                for n in &mut v {
                    let next = groups.iter().map(|g| g[0].start).find(|s| *s > n.start);
                    n.len = next.unwrap_or((n.start + n.len).max(end)) - n.start;
                }
            }
            Tool::Strum(by) => {
                v.clear();
                for g in groups {
                    for (i, mut n) in g.into_iter().enumerate() {
                        let late = (by * i as u32).min(n.len.saturating_sub(1));
                        n.start += late;
                        n.len -= late;
                        v.push(n);
                    }
                }
            }
            Tool::Humanize { time, velocity, seed } => {
                let mut r = noise(seed);
                for n in &mut v {
                    n.start = (n.start as f32 + r() * time as f32).round().max(0.0) as u32;
                    n.vel = (n.vel + r() * velocity).clamp(0.05, 1.0);
                }
            }
            Tool::Arpeggiate { how, step, octaves, gate } => {
                let (step, mut r) = (step.max(1), noise(7));
                v.clear();
                for g in groups {
                    let len = g.iter().map(|n| n.len).max().unwrap_or(step);
                    let mut keys: Vec<i32> = (0..octaves.clamp(1, 4) as i32)
                        .flat_map(|o| g.iter().map(move |n| n.key as i32 + o * 12))
                        .collect();
                    match how {
                        Arp::Down => keys.reverse(),
                        Arp::UpDown if keys.len() > 2 => keys.extend(keys.clone()[1..keys.len() - 1].iter().rev()),
                        _ => {}
                    }
                    for i in 0..len.div_ceil(step) {
                        let at = if how == Arp::Random {
                            ((r() * 0.5 + 0.5) * keys.len() as f32) as usize
                        } else {
                            i as usize
                        };
                        let len = ((step as f32 * gate) as u32).clamp(1, len - i * step);
                        v.push(Note::new(g[0].start + i * step, len, key(keys[at % keys.len()]), g[0].vel));
                    }
                }
            }
            Tool::Chop(step) => {
                let step = step.max(1);
                v = v
                    .iter()
                    .flat_map(|n| {
                        (0..n.len.div_ceil(step)).map(move |i| Note {
                            start: n.start + i * step,
                            len: step.min(n.len - i * step),
                            ..*n
                        })
                    })
                    .collect();
            }
            Tool::Reverse => v.iter_mut().for_each(|n| n.start = first + end - n.start - n.len),
            Tool::Stretch(by) => {
                for n in &mut v {
                    n.start = first + ((n.start - first) as f32 * by).round() as u32;
                    n.len = ((n.len as f32 * by).round() as u32).max(1);
                }
            }
            Tool::Ramp { from, to } => {
                let last = v.last().map_or(first, |n| n.start);
                for n in &mut v {
                    n.vel = from + (to - from) * (n.start - first) as f32 / (last - first).max(1) as f32;
                }
            }
            Tool::Chord(up) => {
                v = v.iter().flat_map(|n| up.iter().map(|k| Note { key: key(n.key as i32 + k), ..*n })).collect();
            }
        }
        v
    }

    /// Changes only the chosen notes of a list. Returns where they are afterwards.
    pub fn apply(&self, notes: &mut Vec<Note>, chosen: impl Fn(usize) -> bool) -> std::ops::Range<usize> {
        let mut i = 0;
        let picked: Vec<Note> = notes
            .extract_if(.., |_| {
                i += 1;
                chosen(i - 1)
            })
            .collect();
        let from = notes.len();
        notes.extend(self.run(&picked));
        from..notes.len()
    }
}

pub fn note_name(k: u8) -> &'static str {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    N[k as usize % 12]
}
/// The name of a key, such as C5 for 60.
pub fn key_name(k: u8) -> String {
    format!("{}{}", note_name(k), k / 12)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_tools() {
        let n = |start, len, key| Note::new(start, len, key, 0.8);
        let see = |v: Vec<Note>| v.iter().map(|n| (n.start, n.len, n.key)).collect::<Vec<_>>();
        let chord = [n(0, 96, 60), n(0, 96, 64), n(0, 96, 67)];
        let run = |t: Tool| see(t.run(&chord));
        assert_eq!(run(Tool::Strum(5)), [(0, 96, 60), (5, 91, 64), (10, 86, 67)]);
        let arp = Tool::Arpeggiate { how: Arp::UpDown, step: 24, octaves: 1, gate: 0.5 };
        assert_eq!(run(arp), [(0, 12, 60), (24, 12, 64), (48, 12, 67), (72, 12, 64)]);
        assert_eq!(
            run(Tool::Fit { root: 57, scale: scale("minor").unwrap() }),
            [(0, 96, 60), (0, 96, 64), (0, 96, 67)]
        );
        assert_eq!(run(Tool::Fit { root: 60, scale: scale("minor").unwrap() })[1].2, 63);
        assert_eq!(see(Tool::Quantize { grid: 24, strength: 1.0 }.run(&[n(20, 5, 60), n(30, 5, 60)]))[1].0, 24);
        assert_eq!(see(Tool::Legato.run(&[n(0, 5, 60), n(48, 9, 60)])), [(0, 48, 60), (48, 9, 60)]);
        assert_eq!(see(Tool::Chop(24).run(&[n(0, 60, 60)])), [(0, 24, 60), (24, 24, 60), (48, 12, 60)]);
        assert_eq!(see(Tool::Reverse.run(&[n(0, 24, 60), n(24, 72, 62)])), [(72, 24, 60), (0, 72, 62)]);
        assert_eq!(see(Tool::Chord(super::chord("min7").unwrap()).run(&[n(0, 9, 57)])).len(), 4);
        let mut all = vec![n(0, 9, 10), n(5, 9, 20), n(9, 9, 30)];
        assert_eq!(Tool::Transpose(1).apply(&mut all, |i| i == 1), 2..3);
        assert_eq!(see(all), [(0, 9, 10), (9, 9, 30), (5, 9, 21)]);
    }
}
