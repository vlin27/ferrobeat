//! How real instruments behave, measured note by note: which overtones they have, how those fade, and the breath,
//! bow or stick noise around them. These are numbers, not recordings; `measure/` holds the scripts that made them.
//! `dsp::acoustic` turns them into sound.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::OnceLock;

/// Centres of the noise bands, in Hz.
pub const BANDS: [f32; 12] =
    [70.0, 114.03, 185.74, 302.57, 492.87, 802.86, 1307.8, 2130.4, 3470.3, 5652.9, 9208.4, 15000.0];
pub const HARMONICS: usize = 64;
/// Frames in one cycle of a stored wave.
pub const WAVE: usize = 2048;

/// One overtone of a struck or plucked note.
#[derive(Clone, Copy, Default)]
pub struct Partial {
    /// Times the pitch of the note; in Hz for drums.
    pub ratio: f32,
    pub level: f32,
    pub fast: f32,
    pub slow: f32,
    /// How much of it fades slowly.
    pub share: f32,
    /// Change in dB when hit softly.
    pub soft: f32,
    /// Where in its cycle it starts, in radians.
    pub phase: f32,
}

/// One band of noise.
#[derive(Clone, Copy, Default)]
pub struct Hiss {
    pub level: f32,
    pub fast: f32,
    pub slow: f32,
    pub share: f32,
    /// Seconds it takes to bloom, for cymbals.
    pub swell: f32,
    pub soft: f32,
}

pub struct Hit {
    /// 0 for drums, which have no pitch of their own.
    pub key: f32,
    pub rise: f32,
    /// How many semitones sharp a skin starts, and the seconds in which it settles.
    pub glide: (f32, f32),
    /// From low to high.
    pub partials: Vec<Partial>,
    pub noise: [Hiss; 12],
}

/// One loudness of a held note.
#[derive(Clone)]
pub struct Layer {
    pub harmonics: [f32; HARMONICS],
    pub noise: [f32; 12],
    pub onset: [f32; 12],
}

pub struct Tone {
    pub key: f32,
    /// Seconds until the low, middle and high overtones have come in.
    pub starts: [f32; 3],
    pub soft: Layer,
    pub loud: Layer,
}

/// The waves of a held instrument, ready to play.
pub struct Reed {
    pub key: f32,
    pub starts: [f32; 3],
    pub wave: [Vec<f32>; 2],
    pub noise: [[f32; 12]; 2],
    pub onset: [[f32; 12]; 2],
}

struct Bytes<'a>(&'a [u8]);
impl Bytes<'_> {
    // Kept apart, because the compiler's optimiser runs out of stack on hundreds of these in a row.
    #[inline(never)]
    fn u8(&mut self) -> u8 {
        let v = self.0[0];
        self.0 = &self.0[1..];
        v
    }
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes([self.u8(), self.u8()])
    }
    fn f32(&mut self) -> f32 {
        f32::from_le_bytes([self.u8(), self.u8(), self.u8(), self.u8()])
    }
    fn name(&mut self) -> String {
        let n = self.u8() as usize;
        let s = String::from_utf8_lossy(&self.0[..n]).into_owned();
        self.0 = &self.0[n..];
        s
    }
    fn time(&mut self) -> f32 {
        0.001 * 1.0385f32.powi(self.u8() as i32)
    }
    fn fall(&mut self) -> f32 {
        match self.u8() {
            255 => 0.0,
            v => 10f32.powf(v as f32 / -50.0),
        }
    }
    fn share(&mut self) -> f32 {
        self.u8() as f32 / 255.0
    }
    fn signed(&mut self) -> f32 {
        self.u8() as i8 as f32
    }
}

fn hits() -> &'static Vec<(String, Vec<Hit>)> {
    static ALL: OnceLock<Vec<(String, Vec<Hit>)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut b = Bytes(include_bytes!("struck.bin"));
        let n = b.u16();
        (0..n)
            .map(|_| {
                let name = b.name();
                let notes = (0..b.u8())
                    .map(|_| {
                        let (key, gain, rise) = (b.u8() as f32, b.f32(), b.f32());
                        let glide = (b.u8() as f32 / 200.0 * 12.0, b.time());
                        let n = b.u8();
                        let partials = (0..n)
                            .map(|_| Partial {
                                ratio: b.f32(),
                                level: b.fall() * gain,
                                fast: b.time(),
                                slow: b.time(),
                                share: b.share(),
                                soft: b.signed() / 2.5,
                                phase: b.signed() / 127.0 * std::f32::consts::PI,
                            })
                            .collect();
                        let noise = std::array::from_fn(|_| {
                            let mut h = Hiss {
                                level: b.fall() * 40.0 * gain,
                                fast: b.time(),
                                slow: b.time(),
                                share: b.share(),
                                ..Hiss::default()
                            };
                            h.swell = b.time();
                            if h.swell < 0.00101 {
                                h.swell = 0.0;
                            }
                            h.soft = b.signed() / 2.5;
                            h
                        });
                        Hit { key, rise, glide, partials, noise }
                    })
                    .collect();
                (name, notes)
            })
            .collect()
    })
}

/// About how loud the ear finds a frequency, against 1 kHz.
fn ear(f: f32) -> f32 {
    let q = f * f;
    let a =
        12194f32.powi(2) * q * q / ((q + 424.4) * ((q + 11599.3) * (q + 544_496.4)).sqrt() * (q + 12194f32.powi(2)));
    (a * 1.2589).powf(0.7)
}

fn hz(key: f32) -> f32 {
    440.0 * 2f32.powf((key - 69.0) / 12.0)
}

/// Brings notes of all kinds to about the same loudness.
fn even(mut l: Layer, f0: f32) -> Layer {
    let sum: f32 = l.harmonics.iter().enumerate().map(|(n, h)| (h * ear(f0 * (n + 1) as f32)).powi(2)).sum();
    let plain: f32 = l.harmonics.iter().map(|h| h * h).sum();
    let k = 0.2 / (sum.sqrt().powf(0.75) * plain.sqrt().powf(0.25)).max(1e-6);
    l.harmonics.iter_mut().chain(&mut l.noise).chain(&mut l.onset).for_each(|v| *v *= k);
    l
}

/// A voice: the buzz of the vocal cords through the resonances of mouth and throat, from textbook values.
fn sung(low: bool) -> Vec<Tone> {
    // Centre in Hz, width in Hz, level in dB of five resonances, for "oo" and "ah".
    type Mouth = [(f32, f32, f32); 5];
    let (oo, ah): (Mouth, Mouth) = if low {
        (
            [
                (350.0, 40.0, 0.0),
                (600.0, 60.0, -20.0),
                (2400.0, 100.0, -32.0),
                (2675.0, 120.0, -28.0),
                (2950.0, 120.0, -36.0),
            ],
            [
                (600.0, 60.0, 0.0),
                (1040.0, 70.0, -7.0),
                (2250.0, 110.0, -9.0),
                (2450.0, 120.0, -9.0),
                (2750.0, 130.0, -20.0),
            ],
        )
    } else {
        (
            [
                (325.0, 50.0, 0.0),
                (700.0, 60.0, -16.0),
                (2700.0, 170.0, -35.0),
                (3800.0, 180.0, -40.0),
                (4950.0, 200.0, -60.0),
            ],
            [
                (800.0, 80.0, 0.0),
                (1150.0, 90.0, -6.0),
                (2900.0, 120.0, -32.0),
                (3900.0, 130.0, -20.0),
                (4950.0, 140.0, -50.0),
            ],
        )
    };
    let layer = |key: f32, mouth: &Mouth, breath: f32| {
        let f0 = hz(key);
        let mut l = Layer { harmonics: [0.0; HARMONICS], noise: [0.0; 12], onset: [0.0; 12] };
        let through = |f: f32, open: f32| {
            mouth.iter().fold(0.004, |s, (c, w, db)| {
                // Singers move the first resonance up to the note they sing.
                let c = if *c < f0 * 1.05 && *c < 1000.0 { f0 * 1.05 } else { *c };
                let x = (f - c) / (w * open);
                s + 10f32.powf(db / 20.0) / (1.0 + x * x).sqrt()
            })
        };
        for (n, h) in l.harmonics.iter_mut().enumerate() {
            let f = f0 * (n + 1) as f32;
            *h = if f < 14000.0 { through(f, 1.6) * (n as f32 + 1.0).powf(-0.75) } else { 0.0 };
        }
        for (b, v) in BANDS.iter().zip(&mut l.noise) {
            *v = through(*b, 3.0) * breath * (b / 500.0).min(1.0);
        }
        l.onset = l.noise.map(|v| v * 2.0);
        l
    };
    let (from, to) = if low { (36, 67) } else { (52, 88) };
    (from..=to)
        .step_by(3)
        .map(|k| {
            let k = k as f32;
            Tone { key: k, starts: [0.09, 0.1, 0.13], soft: layer(k, &oo, 0.1), loud: layer(k, &ah, 0.07) }
        })
        .collect()
}

fn tones() -> &'static Vec<(String, Vec<Tone>)> {
    static ALL: OnceLock<Vec<(String, Vec<Tone>)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut b = Bytes(include_bytes!("held.bin"));
        let n = b.u16();
        let mut all: Vec<(String, Vec<Tone>)> = (0..n)
            .map(|_| {
                let name = b.name();
                let notes = (0..b.u8())
                    .map(|_| {
                        let (key, layers) = (b.u8() as f32, b.u8());
                        let starts = std::array::from_fn(|_| b.time());
                        let mut get = || Layer {
                            harmonics: std::array::from_fn(|_| b.fall()),
                            noise: std::array::from_fn(|_| b.fall() * 40.0),
                            onset: std::array::from_fn(|_| b.fall() * 40.0),
                        };
                        let loud = get();
                        let soft = if layers > 1 {
                            get()
                        } else {
                            // Played softly, everything loses its highest overtones first.
                            let mut l = loud.clone();
                            for (n, h) in l.harmonics.iter_mut().enumerate() {
                                *h *= (n as f32 + 1.0).powf(-0.8);
                            }
                            l
                        };
                        Tone { key, starts, soft: even(soft, hz(key)), loud: even(loud, hz(key)) }
                    })
                    .collect();
                (name, notes)
            })
            .collect();
        let mut mixed = sung(true);
        mixed.retain(|t| t.key < 58.0);
        mixed.extend(sung(false).into_iter().filter(|t| t.key > 60.0));
        for (name, mut t) in [("choir", mixed), ("choir_high", sung(false)), ("choir_low", sung(true))] {
            for t in &mut t {
                let f = hz(t.key);
                (t.soft, t.loud) = (even(t.soft.clone(), f), even(t.loud.clone(), f));
            }
            all.push((name.into(), t));
        }
        all
    })
}

/// Turns overtones into one cycle of a wave.
fn wave(h: &[f32; HARMONICS], key: f32) -> Vec<f32> {
    let mut out = vec![0.0; WAVE];
    // The note may be played a few keys higher than it was measured, and nothing may pass half the sample rate.
    let top = (20000.0 / hz(key + 4.0)) as usize;
    for (n, a) in h.iter().enumerate().take(top.max(1)) {
        if *a < 1e-6 {
            continue;
        }
        let step = (n + 1) as f64 * std::f64::consts::TAU / WAVE as f64;
        // The same starting points for every note, so that neighbours can be blended.
        let from = ((n * n * 7 + n * 3) % 17) as f64 / 17.0 * 1.4;
        for (i, o) in out.iter_mut().enumerate() {
            *o += a * (step * i as f64 + from).sin() as f32;
        }
    }
    out
}

macro_rules! model {
    ($(#[$m:meta])* $t:ident, $list:ident, $what:literal) => {
        $(#[$m])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub struct $t(u8);
        impl $t {
            pub fn new(name: &str) -> Option<Self> {
                $list().iter().position(|(n, _)| n == name).map(|i| Self(i as u8))
            }
            pub fn name(self) -> &'static str {
                &$list()[self.0 as usize].0
            }
            pub fn all() -> impl Iterator<Item = Self> {
                (0..$list().len()).map(|i| Self(i as u8))
            }
        }
        impl Serialize for $t {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(self.name())
            }
        }
        impl<'de> Deserialize<'de> for $t {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let n = String::deserialize(d)?;
                Self::new(&n).ok_or_else(|| {
                    let all: Vec<_> = Self::all().map(Self::name).collect();
                    serde::de::Error::custom(format!("No {} is called {n:?}. There are: {}", $what, all.join(", ")))
                })
            }
        }
    };
}
model!(
    /// Something that is struck or plucked.
    Body,
    hits,
    "struck or plucked sound"
);
model!(
    /// Something that is bowed, blown or sung.
    Breath,
    tones,
    "held sound"
);

impl Body {
    pub fn notes(self) -> &'static [Hit] {
        &hits()[self.0 as usize].1
    }
    /// Drums play at their own pitch on the middle key.
    pub fn pitched(self) -> bool {
        self.notes().first().is_some_and(|h| h.key > 0.0)
    }
}

/// The lowest and highest key that was measured. Outside of it a sound still plays, but no longer like the real thing.
impl Body {
    pub fn range(self) -> Option<(u8, u8)> {
        let n = self.notes();
        self.pitched().then(|| (n[0].key as u8, n[n.len() - 1].key as u8))
    }
}
impl Breath {
    pub fn range(self) -> (u8, u8) {
        let n = &tones()[self.0 as usize].1;
        (n[0].key as u8, n[n.len() - 1].key as u8)
    }
}

type Slot = OnceLock<Vec<Reed>>;
fn banks() -> &'static Vec<Slot> {
    static ALL: OnceLock<Vec<Slot>> = OnceLock::new();
    ALL.get_or_init(|| tones().iter().map(|_| Slot::new()).collect())
}
impl Breath {
    /// Makes the waves. Takes a few milliseconds, so never on the audio thread.
    pub fn prepare(self) {
        banks()[self.0 as usize].get_or_init(|| {
            let make = |t: &Tone| Reed {
                key: t.key,
                starts: t.starts,
                wave: [wave(&t.soft.harmonics, t.key), wave(&t.loud.harmonics, t.key)],
                noise: [t.soft.noise, t.loud.noise],
                onset: [t.soft.onset, t.loud.onset],
            };
            tones()[self.0 as usize].1.iter().map(make).collect()
        });
    }
    /// The waves, once they have been made.
    pub fn ready(self) -> Option<&'static [Reed]> {
        banks()[self.0 as usize].get().map(Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_measurement_is_sane() {
        assert!(Body::all().count() > 90 && Breath::all().count() > 30);
        for b in Body::all() {
            assert!(!b.notes().is_empty(), "{}", b.name());
            for h in b.notes() {
                assert!(h.partials.len() <= 112 && h.rise.is_finite() && h.rise < 0.2, "{} {}", b.name(), h.key);
                assert!(h.partials.iter().all(|p| p.ratio > 0.0 && p.level.is_finite()), "{}", b.name());
            }
            assert_eq!(serde_json::from_value::<Body>(serde_json::json!(b)).unwrap(), b);
        }
        for b in Breath::all() {
            b.prepare();
            for r in b.ready().unwrap() {
                let peak = r.wave.iter().flatten().fold(0.0f32, |m, v| m.max(v.abs()));
                assert!((0.05..3.0).contains(&peak), "{} {} peaks at {peak}", b.name(), r.key);
            }
        }
        assert!(serde_json::from_str::<Body>("\"kazoo\"").unwrap_err().to_string().contains("grand"));
    }
}
