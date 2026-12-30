//! What a set of overtones is made of: frames, each of which says how loud every overtone is. They come
//! ready-made, from numbers, from a recording of a note or from a picture.

use crate::super_synth::{MAX_FRAMES, MAX_PARTIALS};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

/// The note at which the ready-made frames have their formants, C3.
pub const HOME: f32 = 130.812_78;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Frame {
    text: String,
    /// How loud each overtone is, the note itself first.
    pub amps: Vec<f32>,
    /// The sum of their squares.
    pub power: f32,
}
impl From<Frame> for String {
    fn from(f: Frame) -> String {
        f.text
    }
}
impl TryFrom<String> for Frame {
    type Error = String;
    fn try_from(t: String) -> Result<Frame, String> {
        Frame::read(&t)
    }
}

/// The ready-made frames, all worked out from formulas.
pub const NAMED: &[(&str, &str)] = &[
    ("sine", "The note alone"),
    ("saw", "All overtones, each softer than the last: bright and full"),
    ("square", "Only the odd ones: hollow"),
    ("triangle", "Only the odd ones, soft: like a flute"),
    ("bright", "All overtones, hardly getting softer: buzzing"),
    ("thin", "A narrow pulse: nasal"),
    ("hollow", "Four odd overtones of about the same loudness: like a bottle"),
    ("pipes", "Octaves and fifths, as an organ stacks them"),
    ("fifths", "Every overtone three times the last: open and strange"),
    ("octaves", "Every overtone twice the last: clean and glassy"),
    ("squares", "Overtones 1, 4, 9, 16 and so on: glass"),
    ("primes", "Only the prime overtones: metal"),
    ("reed", "Strongest around the seventh overtone: like a reed"),
    ("brass", "Strongest around the fourth, then falling fast: like brass"),
    ("bell", "A few far apart, for use with stretch or scatter"),
    ("air", "Only high overtones, without the note itself"),
    ("comb", "Every fourth overtone missing, the rest strong"),
    ("waves", "Loud and quiet overtones in turns, eight at a time"),
    ("low_heavy", "The first three overtones, for basses"),
    ("choir_a", "A voice on A, as in father"),
    ("choir_e", "A voice on E, as in bed"),
    ("choir_i", "A voice on I, as in see"),
    ("choir_o", "A voice on O, as in more"),
    ("choir_u", "A voice on U, as in moon"),
];

fn voice(k: f32, tops: [f32; 3]) -> f32 {
    let hz = k * HOME;
    let sum: f32 = tops.iter().zip([(1.0, 70.0), (0.55, 100.0), (0.25, 140.0)]).map(|(t, (g, b))| g / (1.0 + ((hz - t) / b).powi(2))).sum();
    (sum + 0.012) * k.powf(-0.35) + if k == 1.0 { 0.25 } else { 0.0 }
}
fn ready(name: &str, k: usize) -> f32 {
    let x = k as f32;
    let odd = k % 2 == 1;
    let power_of = |b: usize| {
        let mut n = k;
        while n % b == 0 {
            n /= b;
        }
        n == 1
    };
    let only = |on: bool, v: f32| if on { v } else { 0.0 };
    match name {
        "sine" => only(k == 1, 1.0),
        "saw" => 1.0 / x,
        "square" => only(odd, 1.0 / x),
        "triangle" => only(odd, 1.0 / (x * x)),
        "bright" => x.powf(-0.4),
        "thin" => (std::f32::consts::PI * x * 0.08).sin().abs() / x.sqrt(),
        "hollow" => only(odd && k < 8, 1.0 - x * 0.09),
        "pipes" => match k {
            1 | 2 => 1.0,
            3 | 4 => 0.7,
            6 | 8 => 0.5,
            12 | 16 => 0.3,
            _ => 0.0,
        },
        "fifths" => only(power_of(3), x.powf(-0.35)),
        "octaves" => only(power_of(2), x.powf(-0.4)),
        "squares" => {
            let r = x.sqrt().round();
            only(r * r == x, 1.0 / r)
        }
        "primes" => only(k == 1 || k > 1 && (2..k).take_while(|d| d * d <= k).all(|d| k % d != 0), x.powf(-0.6)),
        "reed" => (-((x - 7.0) / 3.5).powi(2)).exp() * if odd { 1.0 } else { 0.35 } + 0.4 / x,
        "brass" => (x / 4.0).powf(1.2) * (1.2 * (1.0 - x / 4.0)).exp(),
        "bell" => match k {
            1 => 0.8,
            2 => 1.0,
            3 => 0.35,
            5 => 0.6,
            8 => 0.4,
            13 => 0.25,
            21 => 0.12,
            _ => 0.0,
        },
        "air" => only(k > 7, x.powf(-0.5)),
        "comb" => only(k % 4 != 0, x.powf(-0.7)),
        "waves" => (0.5 + 0.5 * (std::f32::consts::TAU * (x - 1.0) / 8.0).cos()).powi(2) * x.powf(-0.5),
        "low_heavy" => [1.0, 0.8, 0.3].get(k - 1).copied().unwrap_or(0.0),
        "choir_a" => voice(x, [730.0, 1090.0, 2440.0]),
        "choir_e" => voice(x, [530.0, 1840.0, 2480.0]),
        "choir_i" => voice(x, [280.0, 2250.0, 3000.0]),
        "choir_o" => voice(x, [520.0, 850.0, 2410.0]),
        "choir_u" => voice(x, [310.0, 870.0, 2240.0]),
        _ => 0.0,
    }
}

impl Frame {
    fn new(text: String, mut amps: Vec<f32>) -> Frame {
        while amps.len() > 1 && amps.last().is_some_and(|a| *a < 1e-5) {
            amps.pop();
        }
        let power = amps.iter().map(|a| a * a).sum();
        Frame { text, amps, power }
    }
    /// One of the ready-made ones.
    pub fn named(name: &str) -> Frame {
        Frame::new(name.into(), (1..=MAX_PARTIALS).map(|k| ready(name, k)).collect())
    }
    /// From how loud each overtone is. Written in two digits each: 00 is silent, 01 is -84 dB and ff 0 dB.
    pub fn drawn(amps: &[f32]) -> Frame {
        let code = |a: &f32| if *a <= 0.0 { 0 } else { (255.0 + 20.0 * a.log10() * 3.0).round().clamp(0.0, 255.0) as u8 };
        let mut codes: Vec<u8> = amps.iter().take(MAX_PARTIALS).map(code).collect();
        while codes.len() > 1 && codes.last() == Some(&0) {
            codes.pop();
        }
        let text = codes.iter().fold(String::from("#"), |t, c| t + &format!("{c:02x}"));
        Frame::read(&text).expect("just written")
    }
    pub fn read(text: &str) -> Result<Frame, String> {
        let t = text.trim();
        if NAMED.iter().any(|n| n.0 == t) {
            return Ok(Frame::named(t));
        }
        let bad = || format!("'{}' is not a frame. Give a ready-made name, or how loud each overtone is, such as '1 0.5 0.33'.", t.chars().take(40).collect::<String>());
        let amps: Vec<f32> = if let Some(h) = t.strip_prefix('#') {
            let two = |i: usize| h.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).ok_or_else(bad);
            let codes = (0..h.len()).step_by(2).map(two).collect::<Result<Vec<_>, _>>()?;
            codes.iter().map(|c| if *c == 0 { 0.0 } else { 10f32.powf((*c as f32 - 255.0) / 60.0) }).collect()
        } else {
            let one = |w: &str| w.parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v)).ok_or_else(bad);
            t.split_whitespace().map(one).collect::<Result<_, _>>()?
        };
        if amps.is_empty() || amps.len() > MAX_PARTIALS {
            return Err(bad());
        }
        Ok(Frame::new(t.into(), amps))
    }
}

pub fn read_frames(v: &Value) -> Result<Vec<Frame>, String> {
    let l: Vec<String> = serde_json::from_value(v.clone()).map_err(|_| "Frames are a list of texts, such as [\"saw\", \"1 0 0.5\"].")?;
    if l.is_empty() || l.len() > MAX_FRAMES {
        return Err(format!("There can be 1 to {MAX_FRAMES} frames."));
    }
    l.iter().map(|t| Frame::read(t)).collect()
}

/// Measures the overtones of a recording of one note, 32 times along the way.
pub fn from_sound(s: &crate::dsp::Sample) -> Result<Vec<Frame>, String> {
    const FRAMES: usize = 32;
    let secs = (s.frames.len() as f32 / s.rate).min(20.0);
    let key = crate::sampling::pitch(s, 0.0, secs).ok_or("No clear note was found in this recording. Use one single note without other sounds.")?;
    let hz = crate::dsp::key_hz(key);
    let n = (secs * s.rate) as usize;
    let x: Vec<f32> = s.frames[..n].iter().map(|f| (f[0] + f[1]) * 0.5).collect();
    let (start, end) = {
        let top = x.iter().fold(0f32, |m, v| m.max(v.abs()));
        let loud = |v: &f32| v.abs() > top * 0.01;
        (x.iter().position(loud).unwrap_or(0), x.iter().rposition(loud).unwrap_or(n - 1) + 1)
    };
    let size = ((s.rate / hz * 6.0) as usize).max((s.rate * 0.04) as usize).min(end - start);
    let count = ((s.rate * 0.48 / hz) as usize).clamp(1, MAX_PARTIALS);
    let mut all: Vec<Vec<f32>> = (0..FRAMES)
        .map(|i| {
            let at = start + (end - start - size) * i / (FRAMES - 1);
            let w = &x[at..at + size];
            (1..=count)
                .map(|k| {
                    let turn = std::f64::consts::TAU * (hz * k as f32 / s.rate) as f64;
                    let (sin, cos) = turn.sin_cos();
                    let (mut re, mut im, mut a, mut b) = (0.0, 0.0, 1.0f64, 0.0f64);
                    for (j, v) in w.iter().enumerate() {
                        let win = 0.5 - 0.5 * (std::f64::consts::TAU * j as f64 / size as f64).cos();
                        re += *v as f64 * win * a;
                        im += *v as f64 * win * b;
                        (a, b) = (a * cos - b * sin, a * sin + b * cos);
                    }
                    (re * re + im * im).sqrt() as f32
                })
                .collect()
        })
        .collect();
    let top = all.iter().flatten().fold(0f32, |m, v| m.max(*v)).max(1e-9);
    all.iter_mut().flatten().for_each(|v| *v = if *v < top * 1e-4 { 0.0 } else { *v / top });
    Ok(all.iter().map(|a| Frame::drawn(a)).collect())
}
pub fn from_file(path: &Path) -> Result<Vec<Frame>, String> {
    from_sound(&crate::files::load_audio(path)?)
}

/// Reads a picture: from left to right in time, from the bottom up one overtone after another, bright is loud.
pub fn from_picture(path: &Path) -> Result<Vec<Frame>, String> {
    let bad = |e: &dyn std::fmt::Display| format!("{} is not a PNG picture that can be read: {e}", path.display());
    let mut r = image::ImageReader::open(path).map_err(|e| bad(&e))?;
    r.set_format(image::ImageFormat::Png);
    let mut most = image::Limits::default();
    (most.max_image_width, most.max_image_height) = (Some(8192), Some(8192));
    r.limits(most);
    let p = r.decode().map_err(|e| bad(&e))?.to_luma8();
    let (w, h) = p.dimensions();
    let (frames, count) = ((w as usize).clamp(1, MAX_FRAMES), (h as usize).clamp(1, 128));
    // The average of the part of the picture that a frame and an overtone cover.
    let part = |i: usize, n: usize, all: u32| {
        let a = (i * all as usize / n) as u32;
        a..(((i + 1) * all as usize).div_ceil(n) as u32).clamp(a + 1, all)
    };
    let light = |f: usize, k: usize| {
        let (mut sum, mut n) = (0u64, 0u64);
        for x in part(f, frames, w) {
            for y in part(k, count, h) {
                sum += p.get_pixel(x, h - 1 - y).0[0] as u64;
                n += 1;
            }
        }
        sum as f32 / n as f32 / 255.0
    };
    // Light is seen as the ear hears: half as bright is not half as loud, but much softer.
    let one = |f: usize| (0..count).map(|k| Some(light(f, k)).filter(|l| *l > 0.02).map_or(0.0, |l| 10f32.powf((l - 1.0) * 2.5)) / (k as f32 + 1.0).sqrt()).collect::<Vec<_>>();
    let all: Vec<Frame> = (0..frames).map(|f| Frame::drawn(&one(f))).collect();
    if all.iter().all(|f| f.power == 0.0) {
        return Err("The picture is all black, so there is nothing to hear.".into());
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_read_and_written() {
        for (n, about) in NAMED {
            let f = Frame::named(n);
            assert!(f.power > 0.0 && !about.is_empty() && f.amps.iter().all(|a| (0.0..=1.6).contains(a)), "{n}");
            assert_eq!(serde_json::from_str::<Frame>(&serde_json::to_string(&f).unwrap()).unwrap(), f);
        }
        let f = Frame::drawn(&[1.0, 0.0, 0.25, 0.0]);
        assert_eq!(f.amps.len(), 3);
        assert!((f.amps[2] - 0.25).abs() < 0.005);
        assert_eq!(Frame::read("1 0 0.5").unwrap().amps, [1.0, 0.0, 0.5]);
        assert!(["", "loud", "2", "#f", "#zz", "#ä"].iter().all(|t| Frame::read(t).is_err()));
    }

    #[test]
    fn a_recording_gives_its_overtones() {
        let rate = 44100.0;
        let hz = crate::dsp::key_hz(57.3);
        let tone = |i: usize| {
            let t = i as f32 / rate;
            let w = std::f32::consts::TAU * hz * t;
            // The third overtone dies away.
            let y = 0.5 * w.sin() + 0.25 * (2.0 * w).sin() + 0.4 * (3.0 * w).sin() * (-t * 6.0).exp();
            [y, y]
        };
        let s = crate::dsp::Sample { rate, frames: (0..66150).map(tone).collect() };
        let f = from_sound(&s).unwrap();
        assert_eq!(f.len(), 32);
        for x in [&f[3], &f[20]] {
            assert!((x.amps[1] / x.amps[0] - 0.5).abs() < 0.03, "{:?}", &x.amps[..4]);
        }
        assert!(f[0].amps[2] > 0.6 * f[0].amps[0] && f[31].amps.get(2).is_none_or(|a| *a < 0.02));
        let mut x = 1u32;
        let mut hiss = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            [x as f32 / 2147483648.0 - 1.0; 2]
        };
        let noise = crate::dsp::Sample { rate, frames: (0..44100).map(|_| hiss()).collect() };
        assert!(from_sound(&noise).is_err());
    }

    #[test]
    fn a_picture_gives_its_overtones() {
        let dir = std::env::temp_dir().join(format!("ferrobeat-picture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("line.png");
        // A line from the bottom left to the top right.
        image::GrayImage::from_fn(16, 16, |x, y| image::Luma([if x == 15 - y { 255 } else { 0 }])).save(&path).unwrap();
        let f = from_picture(&path).unwrap();
        assert_eq!(f.len(), 16);
        for (i, f) in f.iter().enumerate() {
            assert_eq!(f.amps.iter().position(|a| *a > 0.0), Some(i));
        }
        std::fs::write(&path, "no picture").unwrap();
        assert!(from_picture(&path).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
