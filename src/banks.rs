//! Reads what others made for samplers: SoundFonts (.sf2), SFZ instruments, and the notes that a WAV file keeps
//! about its key and its loop. What a Sampler cannot do is left out, and said.

use crate::dsp::Sample;
use crate::super_sampler::{Loops, MAX_RECS, Recording, SuperSampler, Turns};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

pub fn is_font(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sf2"))
}
pub fn is_sfz(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sfz"))
}

fn io(e: std::io::Error) -> String {
    e.to_string()
}
fn u16_at(b: &[u8], i: usize) -> u16 {
    b.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}
fn u32_at(b: &[u8], i: usize) -> u32 {
    b.get(i..i + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}
fn text_at(b: &[u8], i: usize, n: usize) -> String {
    let b = b.get(i..i + n).unwrap_or(&[]);
    let end = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    b[..end].iter().map(|c| *c as char).collect::<String>().trim().to_string()
}
/// The parts of a RIFF file or list: their names, and where their contents begin and how long they are.
fn chunks(f: &mut File, mut at: u64, end: u64) -> Result<Vec<([u8; 4], u64, u64)>, String> {
    let mut v = vec![];
    while at + 8 <= end {
        let mut h = [0; 8];
        f.seek(SeekFrom::Start(at)).map_err(io)?;
        f.read_exact(&mut h).map_err(io)?;
        let long = (u32_at(&h, 4) as u64).min(end - at - 8);
        v.push(([h[0], h[1], h[2], h[3]], at + 8, long));
        at += 8 + long + long % 2;
    }
    Ok(v)
}
fn take(f: &mut File, at: u64, n: u64) -> Result<Vec<u8>, String> {
    let mut b = vec![0; n as usize];
    f.seek(SeekFrom::Start(at)).map_err(io)?;
    f.read_exact(&mut b).map_err(io)?;
    Ok(b)
}

/// The key and the loop, in frames, that a WAV file says it has.
pub fn wav_notes(path: &Path) -> (Option<u8>, Option<[u32; 2]>) {
    let read = || -> Result<(Option<u8>, Option<[u32; 2]>), String> {
        let mut f = File::open(path).map_err(io)?;
        let end = f.metadata().map_err(io)?.len();
        if take(&mut f, 0, 4)? != b"RIFF" {
            return Err(String::new());
        }
        let all = chunks(&mut f, 12, end)?;
        let (_, at, n) = all.iter().find(|c| &c.0 == b"smpl").ok_or("")?;
        let b = take(&mut f, *at, (*n).min(60))?;
        // Many programs write key 0 or 60 without meaning it, so 0 counts as unknown.
        let key = u8::try_from(u32_at(&b, 12)).ok().filter(|k| (1..128).contains(k));
        let looped = (u32_at(&b, 28) > 0 && b.len() >= 52).then(|| [u32_at(&b, 44), u32_at(&b, 48) + 1]).filter(|l| l[1] > l[0] + 1);
        Ok((key, looped))
    };
    read().unwrap_or_default()
}

/// What a file holds for a Sampler.
pub struct Bank {
    pub sampler: SuperSampler,
    /// What could not be taken over, in plain words.
    pub left_out: Vec<String>,
}

// ---- SoundFonts ----

/// The tables of a SoundFont, without its sounds.
struct Font {
    file: File,
    /// Where the sounds begin, as 16-bit numbers, and where the finer digits of 24-bit ones are.
    wave: u64,
    fine: Option<u64>,
    frames: u64,
    tables: HashMap<[u8; 4], Vec<u8>>,
}
type Zone = HashMap<u16, i16>;

impl Font {
    fn open(path: &Path) -> Result<Font, String> {
        let bad = || "it is not a SoundFont".to_string();
        let mut file = File::open(path).map_err(io)?;
        let end = file.metadata().map_err(io)?.len();
        let head = take(&mut file, 0, end.min(12))?;
        if head.len() < 12 || &head[..4] != b"RIFF" || &head[8..] != b"sfbk" {
            return Err(bad());
        }
        let (mut wave, mut fine, mut tables) = (None, None, HashMap::new());
        for (id, at, n) in chunks(&mut file, 12, end)? {
            if &id != b"LIST" || n < 4 {
                continue;
            }
            let kind = take(&mut file, at, 4)?;
            for (id, at, n) in chunks(&mut file, at + 4, at + n)? {
                match (&kind[..], &id) {
                    (b"sdta", b"smpl") => wave = Some((at, n / 2)),
                    (b"sdta", b"sm24") => fine = Some((at, n)),
                    (b"pdta", _) if n < 64 << 20 => drop(tables.insert(id, take(&mut file, at, n)?)),
                    _ => {}
                }
            }
        }
        let (wave, frames) = wave.ok_or_else(bad)?;
        if ![b"phdr", b"pbag", b"pgen", b"inst", b"ibag", b"igen", b"shdr"].iter().all(|k| tables.contains_key(*k)) {
            return Err(bad());
        }
        Ok(Font { file, wave, fine: fine.filter(|f| f.1 >= frames).map(|f| f.0), frames, tables })
    }
    fn table(&self, id: &[u8; 4], size: usize) -> Vec<&[u8]> {
        self.tables[id].chunks_exact(size).collect()
    }
    /// The settings of each zone of a preset or an instrument. Those of the first hold for all if it names nothing.
    fn zones(&self, from: u16, to: u16, bags: &[u8; 4], gens: &[u8; 4], names: u16) -> Vec<Zone> {
        let (bags, gens) = (self.table(bags, 4), self.table(gens, 4));
        let at = |i: u16| bags.get(i as usize).map_or(0, |b| u16_at(b, 0) as usize);
        let mut all: Vec<Zone> = (from..to)
            .map(|i| gens.get(at(i)..at(i + 1).max(at(i))).unwrap_or(&[]).iter().map(|g| (u16_at(g, 0), u16_at(g, 2) as i16)).collect())
            .collect();
        let general = if all.first().is_some_and(|z| !z.contains_key(&names)) { all.remove(0) } else { Zone::new() };
        all.retain(|z| z.contains_key(&names));
        for z in &mut all {
            for (k, v) in &general {
                z.entry(*k).or_insert(*v);
            }
        }
        all
    }
}

/// The instruments in a SoundFont: bank, number and name.
pub fn patches(path: &Path) -> Result<Vec<(u16, u16, String)>, String> {
    let f = Font::open(path)?;
    let all = f.table(b"phdr", 38);
    let mut v: Vec<_> = all.iter().take(all.len().saturating_sub(1)).map(|p| (u16_at(p, 22), u16_at(p, 20), text_at(p, 0, 20))).collect();
    v.sort();
    Ok(v)
}

fn secs(cents: i32) -> f32 {
    if cents <= -11950 { 0.0 } else { 2f32.powf(cents as f32 / 1200.0) }
}

/// An instrument of a SoundFont. Its sounds stay in the file, and are named `file.sf2#number`.
pub fn font(path: &Path, bank: u16, number: u16) -> Result<Bank, String> {
    let f = Font::open(path)?;
    let presets = f.table(b"phdr", 38);
    let at = presets[..presets.len().saturating_sub(1)].iter().position(|p| u16_at(p, 22) == bank && u16_at(p, 20) == number);
    let at = at.ok_or_else(|| format!("it has no patch {number} in bank {bank}"))?;
    let (insts, heads) = (f.table(b"inst", 22), f.table(b"shdr", 46));
    let mut s = SuperSampler::default();
    let mut left = vec![];
    // The envelope and filter are for the whole sound here, so those that most recordings have are taken.
    let mut shapes: Vec<[i32; 7]> = vec![];
    let mut wide = vec![];
    'all: for p in f.zones(u16_at(presets[at], 24), u16_at(presets[at + 1], 24), b"pbag", b"pgen", 41) {
        let i = p[&41] as u16 as usize;
        if i + 1 >= insts.len() {
            continue;
        }
        for z in f.zones(u16_at(insts[i], 20), u16_at(insts[i + 1], 20), b"ibag", b"igen", 53) {
            let Some(h) = heads.get(z[&53] as u16 as usize) else { continue };
            let range = |k: u16| {
                let one = |z: &Zone| z.get(&k).map_or((0, 127), |v| (*v as u16 & 255, *v as u16 >> 8));
                let (a, b) = (one(&p), one(&z));
                (a.0.max(b.0), a.1.min(b.1))
            };
            let (keys, touch) = (range(43), range(44));
            if keys.0 > keys.1 || touch.0 > touch.1 {
                continue;
            }
            // What a preset says is added to what the instrument says.
            let of = |k: u16, base: i32| z.get(&k).map_or(base, |v| *v as i32) + p.get(&k).map_or(0, |v| *v as i32);
            let own = |k: u16| z.get(&k).map_or(0, |v| *v as i64);
            let (start, end) = (u32_at(h, 20) as i64, u32_at(h, 24) as i64);
            let (loop_a, loop_b, rate) = (u32_at(h, 28) as i64, u32_at(h, 32) as i64, u32_at(h, 36).max(1));
            let kind = u16_at(h, 44);
            if end <= start || end as u64 > f.frames || kind & 0x8000 != 0 {
                left.push(format!("The sound {} is not in the file", text_at(h, 0, 20)));
                continue;
            }
            let long = (end - start) as f32;
            let index = z[&53] as u16;
            let mut r = Recording::new(&format!("{}#{index}", path.to_string_lossy()));
            let x = &mut r.set;
            x.name = text_at(h, 0, 20);
            (x.low, x.high) = (keys.0 as f32, keys.1 as f32);
            (x.soft, x.hard) = (touch.0 as f32 / 127.0, if touch.1 >= 127 { 1.0 } else { (touch.1 as f32 + 0.99) / 127.0 });
            let root = own(58);
            let root = if z.contains_key(&58) && (0..128).contains(&root) { root } else { h[40].min(127) as i64 };
            x.root = root as f32;
            let cents = of(51, 0) as f32 * 100.0 + of(52, 0) as f32 + h[41] as i8 as f32;
            x.semi = (cents / 100.0).round().clamp(-36.0, 36.0);
            x.fine = (cents - x.semi * 100.0).clamp(-100.0, 100.0);
            x.track = (of(56, 100) as f32 / 100.0).clamp(-1.0, 1.0);
            // Players agree on taking less than half of the attenuation that is written.
            x.level = (-of(48, 0) as f32 * 0.04).clamp(-60.0, 24.0);
            x.pan = (of(17, 0) as f32 / 500.0).clamp(-1.0, 1.0);
            x.cut = (of(57, 0).max(0) % 17) as f32;
            let place = |v: i64| ((v - start) as f32 / long).clamp(0.0, 1.0);
            x.start = place(start + own(0) + own(4) * 32768);
            x.end = place(end + own(1) + own(12) * 32768);
            let mode = own(54) & 3;
            if mode == 1 || mode == 3 {
                (x.looped, x.leaves) = (Loops::Around, mode == 3);
                (x.loop_from, x.loop_to) = (place(loop_a + own(2) + own(45) * 32768), place(loop_b + own(3) + own(50) * 32768));
                x.loop_fade = 0.0;
            }
            shapes.push([of(34, -12000), of(35, -12000), of(36, -12000), of(37, 0), of(38, -12000), of(8, 13500), of(9, 0)]);
            wide.push((index, kind, u16_at(h, 42), rate));
            s.recs.push(r);
            if s.recs.len() >= MAX_RECS {
                left.push(format!("It has more than {MAX_RECS} recordings, so the rest is left out"));
                break 'all;
            }
        }
    }
    if s.recs.is_empty() {
        return Err("that patch has no sounds".into());
    }
    pair(&mut s.recs, &wide, path);
    let most = |n: usize| {
        let mut v: Vec<i32> = shapes.iter().map(|s| s[n]).collect();
        v.sort_unstable();
        v[v.len() / 2]
    };
    let d = &mut s.knobs.sound;
    d.attack = secs(most(0)).clamp(0.001, 12.0);
    d.hold = secs(most(1)).min(12.0);
    // It falls evenly in dB there, over 100 dB; here it is a curve that is most of the way down much sooner.
    d.decay = (secs(most(2)) * 0.6).clamp(0.005, 12.0);
    d.sustain = 10f32.powf(-most(3).clamp(0, 1440) as f32 / 200.0);
    d.release = (secs(most(4)) * 0.6).clamp(0.02, 12.0);
    let cut = 8.1758 * 2f32.powf(most(5) as f32 / 1200.0);
    if cut < 17000.0 {
        let x = &mut s.knobs.filter[0];
        (x.on, x.cutoff, x.resonance) = (true, cut.clamp(20.0, 20000.0), (most(6) as f32 / 400.0).clamp(0.0, 0.9));
        (x.env, x.key, x.velocity) = (0.0, 0.0, 0.0);
    }
    if shapes.iter().any(|x| x[..5] != shapes[0][..5]) {
        left.push("Its recordings fade differently from each other; here they all fade like most of them do".into());
    }
    Ok(Bank { sampler: s, left_out: left })
}

/// Two recordings that are the left and the right of one become one.
fn pair(recs: &mut Vec<Recording>, wide: &[(u16, u16, u16, u32)], path: &Path) {
    let mut gone = vec![false; recs.len()];
    for i in 0..recs.len() {
        let (index, kind, other, rate) = wide[i];
        // 4 is left, 2 is right.
        if gone[i] || kind & 6 == 0 {
            continue;
        }
        let same = |j: &usize| {
            let (a, b) = (&recs[i].set, &recs[*j].set);
            !gone[*j] && *j != i && wide[*j].0 == other && wide[*j].3 == rate && (a.low, a.high, a.soft, a.hard) == (b.low, b.high, b.soft, b.hard)
        };
        let Some(j) = (0..recs.len()).find(same) else { continue };
        let (l, r) = if kind & 4 != 0 { (index, other) } else { (other, index) };
        recs[i].set.path = format!("{}#{l}+{r}", path.to_string_lossy());
        recs[i].set.pan = (recs[i].set.pan + recs[j].set.pan) / 2.0;
        gone[j] = true;
    }
    let mut n = gone.iter();
    recs.retain(|_| !n.next().unwrap_or(&false));
}

/// The path of a SoundFont and the numbers of its sounds, from `file.sf2#3` or `file.sf2#3+4`.
pub fn in_font(path: &str) -> Option<(&Path, u16, Option<u16>)> {
    let (file, n) = path.rsplit_once('#')?;
    if !is_font(Path::new(file)) {
        return None;
    }
    let (a, b) = n.split_once('+').map_or((n, None), |(a, b)| (a, Some(b)));
    Some((Path::new(file), a.parse().ok()?, b.map(str::parse).transpose().ok()?))
}
pub fn font_sound(path: &Path, left: u16, right: Option<u16>) -> Result<Sample, String> {
    let mut f = Font::open(path)?;
    let mut read = |i: u16| -> Result<(u32, Vec<f32>), String> {
        let heads = f.table(b"shdr", 46);
        let h = heads.get(i as usize).ok_or_else(|| format!("it has no sound {i}"))?;
        let (a, b, rate) = (u32_at(h, 20) as u64, u32_at(h, 24) as u64, u32_at(h, 36));
        if b <= a || b > f.frames || rate == 0 {
            return Err(format!("its sound {i} is damaged"));
        }
        let rough = take(&mut f.file, f.wave + a * 2, (b - a) * 2)?;
        let fine = f.fine.map(|at| take(&mut f.file, at + a, b - a)).transpose()?;
        let one = |(n, b): (usize, &[u8])| {
            let low = fine.as_ref().map_or(0, |f| f[n] as i32);
            (((i16::from_le_bytes([b[0], b[1]]) as i32) << 8) | low) as f32 / 8_388_608.0
        };
        Ok((rate, rough.chunks_exact(2).enumerate().map(one).collect()))
    };
    let (rate, l) = read(left)?;
    let r = right.map(&mut read).transpose()?.map(|r| r.1);
    let frames = (0..l.len()).map(|i| [l[i], r.as_ref().map_or(l[i], |r| r.get(i).copied().unwrap_or(0.0))]).collect();
    Ok(Sample { rate: rate as f32, frames })
}

// ---- SFZ ----

type Words = Vec<(String, String)>;
/// Splits an SFZ text into its headers, each with what stands under it.
fn sfz_parts(text: &str, dir: &Path, defines: &mut Vec<(String, String)>, deep: u32) -> Vec<(String, Words)> {
    let mut v: Vec<(String, Words)> = vec![];
    let mut in_note = false;
    for line in text.lines() {
        let mut line = line.to_string();
        // Notes between /* and */.
        while let Some(i) = if in_note { Some(0) } else { line.find("/*") } {
            let end = line[i..].find("*/");
            in_note = end.is_none();
            line.replace_range(i..end.map_or(line.len(), |e| i + e + 2), "");
            if in_note {
                break;
            }
        }
        let line = line.split("//").next().unwrap_or("").trim();
        if let Some(rest) = line.strip_prefix("#define") {
            let mut w = rest.split_whitespace();
            if let (Some(k), Some(x)) = (w.next(), w.next()) {
                defines.push((k.into(), x.into()));
                defines.sort_by_key(|d| std::cmp::Reverse(d.0.len()));
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("#include") {
            let name = rest.trim().trim_matches('"').replace('\\', "/");
            if deep < 8
                && let Ok(b) = std::fs::read(dir.join(name))
            {
                v.extend(sfz_parts(&String::from_utf8_lossy(&b), dir, defines, deep + 1));
            }
            continue;
        }
        let line = defines.iter().fold(line.to_string(), |l, (k, x)| l.replace(k.as_str(), x));
        let mut rest = line.as_str();
        while !rest.is_empty() {
            if let Some(r) = rest.strip_prefix('<') {
                let (name, r) = r.split_once('>').unwrap_or((r, ""));
                v.push((name.trim().to_lowercase(), vec![]));
                rest = r.trim_start();
                continue;
            }
            let Some((k, r)) = rest.split_once('=') else { break };
            // A value goes up to the next word that has a = of its own, so that names of files may have spaces.
            let next = r.match_indices('=').next().and_then(|(i, _)| r[..i].rfind(char::is_whitespace));
            let end = [next, r.find('<')].into_iter().flatten().min().unwrap_or(r.len());
            let word = (k.trim().to_lowercase(), r[..end].trim().to_string());
            match v.last_mut() {
                Some(p) => p.1.push(word),
                None => v.push(("global".into(), vec![word])),
            }
            rest = r[end..].trim_start();
        }
    }
    v
}

/// A key as SFZ writes it: a number, or a name in which c4 is 60.
fn sfz_key(t: &str) -> Option<f32> {
    if let Ok(n) = t.parse::<i32>() {
        return (-1..128).contains(&n).then_some(n as f32);
    }
    let t = t.to_lowercase();
    let mut c = t.chars();
    let base = [('c', 0), ('d', 2), ('e', 4), ('f', 5), ('g', 7), ('a', 9), ('b', 11)];
    let base = base.iter().find(|b| Some(b.0) == t.chars().next())?.1;
    c.next();
    let rest = c.as_str();
    let (shift, octave) = match rest.chars().next()? {
        '#' => (1, &rest[1..]),
        'b' => (-1, &rest[1..]),
        _ => (0, rest),
    };
    let key = (octave.parse::<i32>().ok()? + 1) * 12 + base + shift;
    (0..128).contains(&key).then_some(key as f32)
}

/// A file as it is written, or one that differs only in capitals.
fn near(p: PathBuf) -> Option<PathBuf> {
    if p.exists() {
        return Some(p);
    }
    let mut at = PathBuf::new();
    for part in p.components() {
        let next = at.join(part);
        at = if next.exists() {
            next
        } else {
            let name = part.as_os_str().to_string_lossy().to_lowercase();
            let mut all = std::fs::read_dir(&at).ok()?.flatten();
            all.find(|e| e.file_name().to_string_lossy().to_lowercase() == name)?.path()
        };
    }
    Some(at)
}

pub fn sfz(path: &Path) -> Result<Bank, String> {
    let b = std::fs::read(path).map_err(io)?;
    let dir = path.parent().unwrap_or(Path::new("."));
    let parts = sfz_parts(&String::from_utf8_lossy(&b), dir, &mut vec![], 0);
    let mut s = SuperSampler::default();
    let mut left: Vec<String> = vec![];
    let mut say = |t: String| {
        if !left.contains(&t) {
            left.push(t);
        }
    };
    let (mut home, mut up): (String, [Words; 3]) = Default::default();
    let mut shapes: Vec<[f32; 5]> = vec![];
    let mut cuts: Vec<String> = vec![];
    let mut asked: Vec<String> = vec![];
    let mut taken: HashMap<String, usize> = HashMap::new();
    let mut lengths: HashMap<PathBuf, Option<f32>> = HashMap::new();
    let (mut random, mut moved, mut octaves, mut switch) = (false, 0.0, 0.0, None);
    for (head, words) in &parts {
        let level = match head.as_str() {
            "control" => {
                for (k, v) in words {
                    match k.as_str() {
                        "default_path" => home = v.replace('\\', "/"),
                        "note_offset" => moved = v.parse().unwrap_or(0.0),
                        "octave_offset" => octaves = v.parse().unwrap_or(0.0),
                        _ => {}
                    }
                }
                continue;
            }
            "global" => 0,
            "master" => 1,
            "group" => 2,
            "region" => 3,
            _ => continue,
        };
        if level < 3 {
            up[level] = words.clone();
            up[level + 1..].iter_mut().for_each(Vec::clear);
            continue;
        }
        let all: HashMap<&str, &str> = up.iter().flatten().chain(words).map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let num = |k: &str| all.get(k).and_then(|v| v.parse::<f32>().ok());
        let key = |k: &str| all.get(k).and_then(|v| sfz_key(v));
        if switch.is_none() {
            switch = key("sw_default");
        }
        if key("sw_last").is_some_and(|k| Some(k) != switch.or(key("sw_lokey"))) {
            say("Other ways of playing that a key switches to are left out; only the first is there".into());
            continue;
        }
        if all.get("trigger").is_some_and(|t| t.starts_with("release")) {
            say("Sounds that start when a key is let go are left out".into());
            continue;
        }
        let Some(name) = all.get("sample") else { continue };
        if name.starts_with('*') {
            say("Tones that the player would have to make itself are left out".into());
            continue;
        }
        let Some(file) = near(dir.join(format!("{home}{}", name.replace('\\', "/")))) else {
            say(format!("{name} is not there"));
            continue;
        };
        if s.recs.len() >= MAX_RECS {
            say(format!("It has more than {MAX_RECS} recordings, so the rest is left out"));
            break;
        }
        let shift = moved + 12.0 * octaves;
        let mut r = Recording::new(&file.to_string_lossy());
        let (wav_key, wav_loop) = wav_notes(&file);
        let x = &mut r.set;
        let one = key("key");
        let place = |k: Option<f32>, other: f32| k.or(one).map_or(other, |k| (k + shift).clamp(0.0, 127.0));
        if key("lokey") == Some(-1.0) || key("hikey") == Some(-1.0) {
            continue;
        }
        (x.low, x.high) = (place(key("lokey"), 0.0), place(key("hikey"), 127.0));
        let center = if all.get("pitch_keycenter") == Some(&"sample") { wav_key.map(|k| k as f32) } else { key("pitch_keycenter").map(|k| k + shift) };
        x.root = center.or(one.map(|k| k + shift)).unwrap_or(60.0).clamp(0.0, 127.0);
        (x.soft, x.hard) = (num("lovel").unwrap_or(0.0) / 127.0, num("hivel").filter(|v| *v < 127.0).map_or(1.0, |v| (v + 0.99) / 127.0));
        let cents = num("transpose").unwrap_or(0.0) * 100.0 + num("tune").or(num("pitch")).unwrap_or(0.0);
        x.semi = (cents / 100.0).round().clamp(-36.0, 36.0);
        x.fine = (cents - x.semi * 100.0).clamp(-100.0, 100.0);
        x.track = (num("pitch_keytrack").unwrap_or(100.0) / 100.0).clamp(-1.0, 1.0);
        x.level = (num("volume").unwrap_or(0.0) + num("group_volume").unwrap_or(0.0) + num("amplitude").map_or(0.0, |a| 20.0 * (a / 100.0).max(1e-3).log10())).clamp(-60.0, 24.0);
        x.pan = (num("pan").unwrap_or(0.0) / 100.0).clamp(-1.0, 1.0);
        x.reverse = all.get("direction") == Some(&"reverse");
        let mode = all.get("loop_mode").or(all.get("loopmode")).copied();
        x.whole = mode == Some("one_shot");
        let points = num("loop_start").or(num("loopstart")).zip(num("loop_end").or(num("loopend"))).map(|(a, b)| [a, b + 1.0]);
        let points = points.or(wav_loop.map(|l| l.map(|v| v as f32)));
        let loops = matches!(mode, Some("loop_continuous" | "loop_sustain")) || mode.is_none() && wav_loop.is_some();
        if loops || num("offset").is_some() || num("end").is_some() {
            let long = lengths.entry(file.clone()).or_insert_with(|| frames(&file));
            let Some(long) = *long else {
                say(format!("{name} could not be read"));
                continue;
            };
            x.start = (num("offset").unwrap_or(0.0) / long).clamp(0.0, 1.0);
            x.end = num("end").filter(|e| *e > 0.0).map_or(1.0, |e| ((e + 1.0) / long).clamp(0.0, 1.0));
            if loops {
                (x.looped, x.leaves) = (Loops::Around, mode == Some("loop_sustain"));
                let p = points.unwrap_or([0.0, long]);
                (x.loop_from, x.loop_to) = ((p[0] / long).clamp(0.0, 1.0), (p[1] / long).clamp(0.0, 1.0));
                x.loop_fade = num("loop_crossfade").unwrap_or(0.0).clamp(0.0, 2.0);
            }
        }
        // Recordings that take turns, by order or by chance.
        let turn = num("seq_length").filter(|n| *n > 1.0).map(|_| format!("s{}", num("seq_position").unwrap_or(1.0)));
        let luck = num("lorand").or(num("hirand")).map(|_| format!("r{}", num("lorand").unwrap_or(0.0)));
        random |= luck.is_some() && turn.is_none();
        if let Some(t) = turn.or(luck) {
            // The second of two that would play together, such as a far microphone, takes turns among its own kind.
            let n = taken.entry(format!("{t} {} {} {} {}", x.low, x.high, x.soft, x.hard)).or_default();
            *n += 1;
            x.group = (*n).min(99) as f32;
        }
        // Closed hats stop open ones.
        cuts.push(all.get("off_by").or(all.get("group")).map_or(String::new(), |v| v.to_string()));
        if let Some(v) = all.get("off_by") {
            asked.push(v.to_string());
        }
        let env = |k: &str| num(&format!("ampeg_{k}")).or(num(&format!("amp_eg_{k}")));
        shapes.push([env("attack").unwrap_or(0.0), env("hold").unwrap_or(0.0), env("decay").unwrap_or(0.0), env("sustain").unwrap_or(100.0), env("release").unwrap_or(0.03)]);
        if num("cutoff").is_some() {
            say("Filters of its own are left out; filter1 and filter2 are for the whole sound".into());
        }
        s.recs.push(r);
    }
    if s.recs.is_empty() {
        let why = left.first().map_or("it names no recordings".to_string(), |l| format!("nothing in it can be played. {l}"));
        return Err(why);
    }
    asked.sort();
    asked.dedup();
    for (r, c) in s.recs.iter_mut().zip(&cuts) {
        r.set.cut = asked.iter().position(|a| a == c).map_or(0.0, |i| (i % 16 + 1) as f32);
    }
    let most = |n: usize| {
        let mut v: Vec<f32> = shapes.iter().map(|s| s[n]).collect();
        v.sort_by(f32::total_cmp);
        v[v.len() / 2]
    };
    let d = &mut s.knobs.sound;
    (d.attack, d.hold) = (most(0).clamp(0.001, 12.0), most(1).clamp(0.0, 12.0));
    (d.decay, d.sustain) = (most(2).clamp(0.005, 12.0), (most(3) / 100.0).clamp(0.0, 1.0));
    d.release = most(4).clamp(0.005, 12.0);
    if random {
        d.turns = Turns::Fresh;
    }
    if shapes.iter().any(|x| *x != shapes[0]) {
        say("Its recordings fade differently from each other; here they all fade like most of them do".into());
    }
    Ok(Bank { sampler: s, left_out: left })
}
fn frames(p: &Path) -> Option<f32> {
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")) {
        return hound::WavReader::open(p).ok().map(|r| r.duration() as f32);
    }
    crate::files::load_audio(p).ok().map(|s| s.frames.len() as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = id.to_vec();
        v.extend((body.len() as u32).to_le_bytes());
        v.extend(body);
        if body.len() % 2 == 1 {
            v.push(0);
        }
        v
    }
    fn list(id: &[u8; 4], parts: &[Vec<u8>]) -> Vec<u8> {
        chunk(b"LIST", &[id.to_vec(), parts.concat()].concat())
    }
    fn named(name: &str, n: usize) -> Vec<u8> {
        let mut v = name.as_bytes().to_vec();
        v.resize(n, 0);
        v
    }
    fn words(v: &[u16]) -> Vec<u8> {
        v.iter().flat_map(|x| x.to_le_bytes()).collect()
    }

    #[test]
    fn soundfonts_open() {
        // Two sounds that are the left and right of one, for the lower keys, and one for the upper.
        let wave: Vec<u8> = (0..3000i32).flat_map(|i| (((i % 100) * 300 * if i < 1000 { 1 } else { -1 }) as i16).to_le_bytes()).collect();
        let head = |name: &str, at: u32, link: u16, kind: u16| {
            let mut v = named(name, 20);
            for x in [at, at + 1000, at + 200, at + 800, 44100] {
                v.extend(x.to_le_bytes());
            }
            v.extend([60u8, (-5i8) as u8]);
            v.extend(words(&[link, kind]));
            v
        };
        let preset = |name: &str, number: u16, bag: u16| [named(name, 20), words(&[number, 0, bag]), vec![0; 12]].concat();
        let inst = |name: &str, bag: u16| [named(name, 20), words(&[bag])].concat();
        let g = |k: u16, v: i16| words(&[k, v as u16]);
        let range = |a: u16, b: u16| (a | b << 8) as i16;
        let igen = [
            g(38, 0), g(48, 100), // for all: a release of a second, and 4 dB down
            g(43, range(0, 59)), g(17, -500), g(54, 1), g(53, 0),
            g(43, range(0, 59)), g(17, 500), g(54, 1), g(53, 1),
            g(43, range(60, 127)), g(44, range(64, 127)), g(58, 72), g(51, 2), g(53, 2),
        ].concat();
        let pdta = [
            chunk(b"phdr", &[preset("Second", 5, 0), preset("First", 0, 1), preset("EOP", 0, 2)].concat()),
            chunk(b"pbag", &words(&[0, 0, 2, 0, 3, 0])),
            chunk(b"pmod", &[0; 10]),
            chunk(b"pgen", &[g(52, 10), g(41, 0), g(41, 0), g(0, 0)].concat()),
            chunk(b"inst", &[inst("In", 0), inst("EOI", 4)].concat()),
            chunk(b"ibag", &words(&[0, 0, 2, 0, 6, 0, 10, 0, 15, 0])),
            chunk(b"imod", &[0; 10]),
            chunk(b"igen", &[igen, g(0, 0)].concat()),
            chunk(b"shdr", &[head("Left", 0, 1, 4), head("Right", 1000, 0, 2), head("High", 2000, 0, 1), head("EOS", 0, 0, 0)].concat()),
        ];
        let body = [b"sfbk".to_vec(), list(b"INFO", &[chunk(b"ifil", &[2, 0, 1, 0])]), list(b"sdta", &[chunk(b"smpl", &wave)]), list(b"pdta", &pdta)].concat();
        let path = std::env::temp_dir().join(format!("fb-{}.sf2", std::process::id()));
        std::fs::write(&path, chunk(b"RIFF", &body)).unwrap();
        assert_eq!(patches(&path).unwrap(), [(0, 0, "First".to_string()), (0, 5, "Second".to_string())]);
        assert!(font(&path, 1, 0).is_err());
        let b = font(&path, 0, 5).unwrap();
        let r = &b.sampler.recs;
        assert_eq!(r.len(), 2, "left and right became one");
        assert!(r[0].set.path.ends_with("#0+1") && r[0].set.pan == 0.0 && r[0].set.looped == Loops::Around);
        assert!((r[0].set.loop_from - 0.2).abs() < 1e-6 && (r[0].set.loop_to - 0.8).abs() < 1e-6);
        assert_eq!((r[0].set.low, r[0].set.high, r[0].set.root, r[0].set.fine), (0.0, 59.0, 60.0, 5.0));
        assert_eq!((r[1].set.root, r[1].set.semi, r[1].set.level), (72.0, 2.0, -4.0));
        assert!((r[1].set.soft - 64.0 / 127.0).abs() < 1e-6);
        assert!((b.sampler.knobs.sound.release - 0.6).abs() < 1e-3);
        let x = crate::files::load_audio(Path::new(&r[0].set.path)).unwrap();
        assert_eq!((x.rate, x.frames.len()), (44100.0, 1000));
        assert!((x.frames[50][0] - 15000.0 / 32768.0).abs() < 1e-5 && (x.frames[50][1] + 15000.0 / 32768.0).abs() < 1e-5);
        assert!(crate::files::load_audio(Path::new(&format!("{}#9", path.display()))).is_err());
        std::fs::write(&path, &chunk(b"RIFF", &body)[..300]).unwrap();
        assert!(font(&path, 0, 0).is_err(), "half a file is no reason to stop");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn sfz_instruments_open() {
        let dir = std::env::temp_dir().join(format!("fb-sfz-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Low Notes")).unwrap();
        for n in ["Low Notes/C 3 a.wav", "Low Notes/C 3 b.wav", "hat.wav"] {
            crate::files::write_wav(&dir.join(n), &[[0.5; 2]; 1000], 48000).unwrap();
        }
        let text = "// a test\n<control> default_path=low notes\\ \n#define $REL 0.4\n<global> ampeg_release=$REL\n<group> lokey=c3 hikey=b4 pitch_keycenter=c4 seq_length=2\n\
            <region> sample=C 3 a.wav seq_position=1 volume=-6 /* not\n this pan=100 */ loop_mode=loop_continuous loop_start=100 loop_end=899\n<region> seq_position=2 sample=C 3 b.wav tune=150\n\
            <region> sample=gone.wav\n<control> default_path=\n<group> key=42 group=1 off_by=1\n<region> sample=hat.wav trigger=attack\n<region> sample=hat.wav trigger=release\n";
        std::fs::write(dir.join("x.sfz"), text).unwrap();
        let b = sfz(&dir.join("x.sfz")).unwrap();
        let r = &b.sampler.recs;
        assert_eq!(r.len(), 3, "{:?}", b.left_out);
        assert_eq!((r[0].set.low, r[0].set.high, r[0].set.root, r[0].set.level), (48.0, 71.0, 60.0, -6.0));
        assert_eq!((r[0].set.pan, r[0].set.group, r[1].set.group, r[0].set.looped), (0.0, 1.0, 1.0, Loops::Around));
        assert!((r[0].set.loop_from - 0.1).abs() < 1e-6 && (r[0].set.loop_to - 0.9).abs() < 1e-6);
        assert!((r[1].set.semi * 100.0 + r[1].set.fine - 150.0).abs() < 1e-3);
        assert_eq!((r[2].set.root, r[2].set.low, r[2].set.cut, r[0].set.cut), (42.0, 42.0, 1.0, 0.0));
        assert_eq!((b.sampler.knobs.sound.release, b.left_out.len()), (0.4, 2));
        assert!(crate::files::load_audio(Path::new(&r[0].set.path)).is_ok());
        assert_eq!([sfz_key("c4"), sfz_key("F#3"), sfz_key("bb2"), sfz_key("61"), sfz_key("x")], [Some(60.0), Some(54.0), Some(46.0), Some(61.0), None]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
