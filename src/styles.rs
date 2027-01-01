//! What each style of music usually sounds like, and a generator that turns that into a first
//! version of a song. The knowledge is in styles.json, so it can grow without touching the code.
//! The generator only uses the AI's own tools, so whatever it makes can be changed the same way.

use crate::model::*;
use crate::notes;
use crate::presets::{self, Preset};
use crate::skills;
use crate::tools;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// Drum rows by sound name, one character per step, as in write_notes.
type Beat = BTreeMap<String, String>;
/// Semitones above the key, and the chord's name.
type Chords = Vec<(i32, String)>;
/// Name, bars, drums (none, light, full), parts, and parts that join halfway.
type Section = (String, u32, String, String, String);

#[derive(Serialize, Deserialize)]
struct Part {
    sounds: Vec<String>,
    rows: Vec<String>,
    /// Lowest root of a bass.
    #[serde(default = "low")]
    low: i32,
    /// Middle of a chord or melody part.
    #[serde(default = "center")]
    center: i32,
    #[serde(default)]
    mono: bool,
    #[serde(default)]
    glide: f64,
    #[serde(default)]
    strum: f64,
    /// Add a clean sub under the bass.
    #[serde(default)]
    sub: bool,
    /// Play root and fifth only.
    #[serde(default)]
    power: bool,
    /// Play this drum of the kit instead of a new channel.
    #[serde(default, rename = "use")]
    use_drum: Option<String>,
    #[serde(default)]
    fx: Map<String, Value>,
}
fn low() -> i32 {
    29
}
fn center() -> i32 {
    64
}

#[derive(Serialize, Deserialize)]
pub struct Style {
    pub name: String,
    /// The genre this is a subgenre of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
    /// Set when this is no genre but `of` played in a mood, with other drums, chords and sounds.
    /// It is the name of a word in genres.json.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mood: Option<String>,
    also: Vec<String>,
    about: String,
    /// Slowest, usual and fastest.
    bpm: [f64; 3],
    swing: [f64; 2],
    scales: Vec<String>,
    progressions: Vec<String>,
    bars_per_chord: u32,
    kit: String,
    /// Sounds to add to the kit: name to preset.
    #[serde(default)]
    add: BTreeMap<String, String>,
    /// Parts and effects this style does not have.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    without: Vec<String>,
    /// The bass is meant to growl.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    grit: bool,
    beats: Vec<Beat>,
    #[serde(default)]
    fills: Vec<Beat>,
    light: Vec<String>,
    forms: Vec<String>,
    /// Finished loudness in LUFS.
    loudness: f64,
    #[serde(default)]
    levels: BTreeMap<String, f64>,
    #[serde(default)]
    send: BTreeMap<String, f64>,
    #[serde(default = "duck")]
    duck: Vec<String>,
    parts: BTreeMap<String, Part>,
    tips: String,
}
fn duck() -> Vec<String> {
    vec!["bass".into()]
}

#[derive(Deserialize)]
struct Book {
    progressions: BTreeMap<String, Vec<Chords>>,
    forms: BTreeMap<String, Vec<Section>>,
    levels: BTreeMap<String, f64>,
    fx: BTreeMap<String, Map<String, Value>>,
    sends: BTreeMap<String, f64>,
    /// Settings that take the buzz out of a synthetic bass, by its sound.
    clean: BTreeMap<String, Map<String, Value>>,
    styles: Vec<Style>,
}
static BOOK: LazyLock<Book> =
    LazyLock::new(|| serde_json::from_str(include_str!("styles.json")).expect("the built-in styles are valid"));

/// Settings that take the buzz out of a synthetic bass, if this sound has any.
pub fn clean(sound: &str) -> Option<&'static Map<String, Value>> {
    BOOK.clean.get(sound)
}

/// The parts a song can have, in the order they are added.
const PARTS: [&str; 6] = ["bass", "chords", "pad", "strings", "pluck", "lead"];

/// Lower case words with single spaces around each, so whole words can be searched for.
pub fn words(s: &str) -> String {
    let plain: String =
        s.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '&' { c } else { ' ' }).collect();
    format!(" {} ", plain.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The style whose longest name appears in the text, so "dark liquid dnb" is liquid and not plain dnb.
pub fn find(text: &str) -> Option<&'static Style> {
    let text = words(text);
    let score = |s: &Style| {
        let names = s.also.iter().chain([&s.name]).map(|n| words(n));
        let own = names.filter(|n| text.contains(n.as_str())).map(|n| n.len()).max().unwrap_or(0);
        own.max(skills::score(&s.name, &text))
    };
    let best = BOOK.styles.iter().rev().max_by_key(|s| score(s))?;
    let found = (score(best) > 0).then_some(best)?;
    // "Dark and slow liquid" means the mood too, unless a song type of the genre itself is named.
    let own_kind = skills::score(&found.name, &text) > 0;
    let mood = moods(found).find(|s| s.mood.as_deref().is_some_and(|m| !own_kind && skills::says(m, &text)));
    Some(mood.unwrap_or(found))
}
/// The genre as it is played in a mood.
pub fn moods(s: &Style) -> impl Iterator<Item = &'static Style> {
    BOOK.styles.iter().filter(move |x| x.mood.is_some() && x.of.as_ref() == Some(&s.name))
}
pub fn subgenres(s: &Style) -> impl Iterator<Item = &'static Style> {
    BOOK.styles.iter().filter(move |x| x.mood.is_none() && x.of.as_ref() == Some(&s.name))
}
/// The genres and subgenres, without their moods.
fn genres() -> impl Iterator<Item = &'static Style> {
    BOOK.styles.iter().filter(|s| s.mood.is_none())
}
/// The names of every genre, subgenre and mood.
#[cfg(test)]
pub fn names() -> Vec<&'static str> {
    BOOK.styles.iter().map(|s| s.name.as_str()).collect()
}
impl Style {
    /// Whether the text is this style's name.
    pub fn called(&self, text: &str) -> bool {
        let text = words(text);
        self.also.iter().chain([&self.name]).any(|n| words(n) == text)
    }
    /// The subgenre or mood that `kind` and `words` point to, or this style itself.
    fn narrowed(&'static self, a: &Value) -> Result<&'static Style, String> {
        let kind = tools::arg::<String>(a, "kind")?;
        let mut s = self;
        if let Some(k) = kind.as_deref().filter(|k| skills::score(&s.name, k) == 0) {
            let inside: Vec<_> = subgenres(s).chain(moods(s)).chain(subgenres(s).flat_map(moods)).collect();
            let fits = |x: &&&Style| {
                x.called(k)
                    || skills::score(&x.name, k) > 0
                    || x.mood.as_ref().is_some_and(|m| m.eq_ignore_ascii_case(k))
            };
            s = inside.iter().find(fits).copied().unwrap_or(s);
        }
        let words = tools::arg::<Vec<String>>(a, "words")?.unwrap_or_default();
        let own_kind = kind.is_some_and(|k| skills::score(&s.name, &k) > 0)
            || skills::score(&s.name, &tools::need::<String>(a, "style")?) > 0;
        let said = |x: &&Style| x.mood.as_deref().is_some_and(|m| words.iter().any(|w| skills::says(m, w)));
        Ok(moods(s).find(|x| !own_kind && said(x)).unwrap_or(s))
    }
}
pub fn named(name: &str) -> Option<&'static Style> {
    BOOK.styles.iter().find(|s| s.name == name)
}
#[cfg(test)]
pub fn all() -> &'static [Style] {
    &BOOK.styles
}
impl Style {
    pub fn about(&self) -> &str {
        &self.about
    }
    pub fn loudness(&self) -> f64 {
        self.loudness
    }
    #[cfg(test)]
    pub fn fits(&self, bpm: f64) -> bool {
        (self.bpm[0]..=self.bpm[2]).contains(&bpm)
    }
    /// Tempo, chords, drums and instruments in words, for the genre's skill.
    pub fn facts(&self) -> String {
        let [slow, usual, fast] = self.bpm;
        let mut s =
            format!("- Tempo: {usual} BPM, from {slow} to {fast}. Swing: {} to {}\n", self.swing[0], self.swing[1]);
        s += &format!("- Scales: {}. Bars per chord: {}\n", self.scales.join(", "), self.bars_per_chord);
        let rows: Vec<_> = self.beats[0].iter().map(|(n, r)| format!("{n} `{r}`")).collect();
        s += &format!("- Drum kit: {}. A typical bar, 16 steps: {}\n", self.kit, rows.join(", "));
        for part in PARTS {
            if let Some(p) = self.parts.get(part) {
                s += &format!("- {part}: {}\n", installed(&p.sounds, &[]).join(", "));
            }
        }
        s += &format!("- Arrangements: {}\n- {}\n", self.forms.join(", "), self.tips);
        s
    }
    pub fn questions_text(&self) -> String {
        let q = questions(self, &[]);
        let all = q["questions"].as_array().into_iter().flatten();
        all.map(|x| {
            let [ask, sets] = ["ask", "sets"].map(|k| x[k].as_str().unwrap_or(""));
            format!("- {ask} Sets {sets}.\n")
        })
        .collect()
    }
}
fn need_style(a: &Value) -> Result<&'static Style, String> {
    let name: String = tools::need(a, "style")?;
    find(&name).ok_or_else(|| {
        let known: Vec<_> = genres().map(|s| s.name.as_str()).collect();
        format!(
            "'{name}' is not a style here. Pick the nearest of these and change what differs, or build it by hand: {}",
            known.join(", ")
        )
    })
}

pub fn guide(a: &Value, own: &[Preset]) -> Result<Value, String> {
    tools::no_strangers(a, &["style"])?;
    if a.get("style").is_none() {
        let all = genres().map(|s| {
            let mut v = json!({"name": s.name, "also": s.also, "about": s.about, "bpm": s.bpm});
            if let Some(of) = &s.of {
                v["subgenre_of"] = json!(of);
            }
            let moods: Vec<_> = moods(s).map(|m| json!({"mood": m.mood, "style": m.name, "about": m.about})).collect();
            if !moods.is_empty() {
                v["moods"] = json!(moods);
            }
            v
        });
        return Ok(json!({"styles": all.collect::<Vec<_>>()}));
    }
    let s = need_style(a)?;
    let mut v = serde_json::to_value(s).map_err(|e| e.to_string())?;
    let chords: BTreeMap<_, _> = s.progressions.iter().filter_map(|n| Some((n, BOOK.progressions.get(n)?))).collect();
    let forms: BTreeMap<_, _> = s.forms.iter().filter_map(|n| Some((n, BOOK.forms.get(n)?))).collect();
    v["progressions"] = json!(chords);
    v["forms"] = json!(forms);
    v["levels"] = json!(levels(Some(s)));
    for (n, part) in &s.parts {
        v["parts"][n]["sounds"] = json!(installed(&part.sounds, own));
    }
    v["ask_first"] = questions(s, own);
    v["more_sounds"] = json!(crate::genre_sounds::names(&s.name));
    v["how_to_read"] = json!({
        "bpm": "slowest, usual, fastest",
        "beats": "one row per drum, as 'hits' in write_notes",
        "parts": "the instruments. 'sounds' lists fitting presets, best first",
        "bass rows": "1 root, 3 third, 5 fifth, 7 seventh, 8 octave, n next chord's root, a half a step below it, s slide to the next root, S slide up an octave, = hold, - rest",
        "more_sounds": "presets made for this genre, by what they are for. get_sounds with 'genre' describes them. Use them for variety, or when the usual ones do not fit",
        "chord, pad, strings and lead rows": "x or X starts a chord or note, = holds it, - rest",
        "pluck rows": "numbers count the chord's notes from the lowest up",
        "progressions": "semitones above the key, and the chord there",
        "forms": "section, bars, drums, parts, parts that join halfway",
        "levels": "loudness of each insert in LUFS while it plays, for balance",
    });
    Ok(v)
}

/// What to ask someone who wants a song in this style, with answers that lead somewhere.
fn questions(s: &Style, own: &[Preset]) -> Value {
    let main: Vec<String> = ["lead", "chords", "pluck"]
        .iter()
        .filter_map(|p| s.parts.get(*p))
        .flat_map(|p| installed(&p.sounds, own).into_iter().take(2))
        .collect();
    let [slow, usual, fast] = s.bpm;
    json!({
        "how": "If there is little detail, suggest once that the person describes more. Give the two or three of these that matter most as examples, in one short message in their language, and leave out what they already said. If they are happy with little, build from what there is.",
        "questions": [
            {"ask": "What mood?", "examples": ["dark and cold", "warm and hopeful", "sad", "aggressive"], "sets": "brightness, scale, chords, sounds"},
            {"ask": "Is there a song or artist it should feel like?", "examples": ["a title", "no"], "sets": "everything. You cannot hear it, so go by what you know and what they say about it"},
            {"ask": "How much energy?", "examples": ["calm, for the background", "steady groove", "full force for a club"], "sets": "energy, drums, form"},
            {"ask": "Which sound should lead?", "examples": main, "sets": "sounds"},
            {"ask": "How long?", "examples": ["a short loop of 30 seconds", "about 2 minutes", "a full track"], "sets": "minutes, form"},
            {"ask": "Should there be space for a voice?", "examples": ["yes, I will add vocals", "no, instrumental"], "sets": "with a voice, leave out lead or keep it to the hooks, and thin out the chords"},
        ],
        "only_if_it_matters_to_them": format!("tempo (usually {usual}, from {slow} to {fast}), key, own chords, anything to leave out"),
    })
}

/// Loudness each kind of track should have.
fn levels(s: Option<&Style>) -> BTreeMap<String, f64> {
    let mut l = BOOK.levels.clone();
    if let Some(s) = s {
        l.extend(s.levels.clone());
    }
    l
}
/// How loud a track of this name should be, or `None` when the name says nothing.
pub fn target(name: &str, style: Option<&Style>) -> Option<f64> {
    let own = style.and_then(|s| s.levels.get(name)); // such as Timpani, which only some styles have
    own.copied().or_else(|| levels(style).get(role(name)?).copied())
}
/// Which kind of track a name stands for, such as Kick, bass or lead.
pub fn role(name: &str) -> Option<&'static str> {
    let l = &BOOK.levels;
    if let Some((k, _)) = l.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)) {
        return Some(k);
    }
    const ALIKE: &[(&str, &str)] = &[
        ("ghost", "Ghost snare"),
        ("open", "Open hat"),
        ("hat", "Hat"),
        ("kick", "Kick"),
        ("snare", "Snare"),
        ("clap", "Clap"),
        ("ride", "Ride"),
        ("rim", "Rim"),
        ("shaker", "Shaker"),
        ("conga", "Conga"),
        ("perc", "Perc"),
        ("snap", "Snap"),
        ("tom", "Tom"),
        ("cowbell", "Cowbell"),
        ("vinyl", "Vinyl"),
        ("side stick", "Rim"),
        ("claves", "Rim"),
        ("maracas", "Shaker"),
        ("guiro", "Shaker"),
        ("bongo", "Conga"),
        ("tumba", "Conga"),
        ("djembe", "Conga"),
        ("tabla", "Conga"),
        ("taiko", "Tom"),
        ("timpani", "Tom"),
        ("sub", "bass"),
        ("808", "bass"),
        ("log drum", "bass"),
        ("bass drum", "Kick"),
        ("bass", "bass"),
        ("rumble", "bass"),
        ("reese", "bass"),
        ("pad", "pad"),
        ("choir", "pad"),
        ("string", "strings"),
        ("violin", "strings"),
        ("brass", "strings"),
        ("horn", "strings"),
        ("lead", "lead"),
        ("melody", "lead"),
        ("flute", "lead"),
        ("sax", "lead"),
        ("vocal", "lead"),
        ("arp", "pluck"),
        ("pluck", "pluck"),
        ("chord", "chords"),
        ("piano", "chords"),
        ("keys", "chords"),
        ("guitar", "chords"),
    ];
    let name = name.to_lowercase();
    ALIKE.iter().find(|(part, _)| name.contains(part)).map(|(_, k)| *k)
}
/// Whether a track of this name is a drum, which may peak far above its loudness.
pub fn is_drum(name: &str) -> bool {
    role(name).is_some_and(|r| !PARTS.contains(&r))
}
pub fn loudness(s: &Style) -> f64 {
    s.loudness
}

/// Random numbers that repeat for the same seed. SplitMix64.
struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.below(v.len())]
    }
    /// Two different entries when there are two.
    fn two<'a, T>(&mut self, v: &'a [T]) -> (&'a T, &'a T) {
        let i = self.below(v.len());
        let j = if v.len() > 1 { (i + 1 + self.below(v.len() - 1)) % v.len() } else { i };
        (&v[i], &v[j])
    }
    fn between(&mut self, lo: f64, hi: f64) -> f64 {
        lo + self.unit() * (hi - lo)
    }
}

const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

/// A chord written the usual way, such as Am7, F#maj9 or "Bb min9", as root and chord name.
fn parse_chord(s: &str) -> Result<(i32, String), String> {
    let bad = || format!("'{s}' is not a chord. Write it like Am7, F#maj9 or Bb min9.");
    let s2 = s.trim();
    let cut = 1 + s2.chars().nth(1).is_some_and(|c| c == '#' || c == 'b') as usize;
    let root = tools::parse_root(Some(&json!(s2.get(..cut).ok_or_else(bad)?))).map_err(|_| bad())?;
    let rest = s2[cut..].trim();
    let name = match rest {
        "" | "M" => "maj".to_string(),
        "m" | "-" => "min".into(),
        "M7" => "maj7".into(),
        r if notes::chord(r).is_some() => r.to_lowercase(),
        r if r.starts_with('m') => format!("min{}", &r[1..]),
        _ => return Err(bad()),
    };
    notes::chord(&name).ok_or_else(bad)?;
    Ok((root as i32 % 12, name))
}

/// A chord of the song, ready to be played.
struct Harmony {
    root: i32,
    /// Pitches as semitones above the root, sorted.
    tones: Vec<i32>,
    name: String,
}
impl Harmony {
    fn has(&self, key: i32) -> bool {
        self.tones.iter().any(|t| (self.root + t - key).rem_euclid(12) == 0)
    }
    /// The third, fifth or seventh above the root. A missing seventh is the octave.
    fn degree(&self, d: u32) -> i32 {
        let near = |lo, hi| self.tones.iter().map(|t| t % 12).find(|t| (lo..=hi).contains(t));
        match d {
            3 => near(3, 5).unwrap_or(7),
            5 => near(6, 8).unwrap_or(7),
            7 => near(9, 11).unwrap_or(12),
            8 => 12,
            _ => 0,
        }
    }
    /// Its notes near `center`, moving as little as possible from the notes before.
    fn voice(&self, center: i32, before: &[i32], most: usize) -> Vec<i32> {
        let mut t: Vec<i32> = self.tones.clone();
        if t.len() > most.max(3) {
            t.remove(0); // the bass has the root
        }
        t.truncate(most);
        let place = |from: i32| {
            let mut v: Vec<i32> = t.iter().map(|t| from + (self.root + t - from).rem_euclid(12)).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        let cost = |v: &Vec<i32>| {
            let far = |k: &i32| before.iter().map(|b| (b - k).abs()).min().unwrap_or(0);
            let mid = v.iter().sum::<i32>() / v.len() as i32;
            // Neighbouring semitones at the bottom sound muddy.
            let muddy = (v.len() > 1 && v[1] - v[0] < 3) as i32 * 4;
            v.iter().map(far).sum::<i32>() + (mid - center).abs() + muddy
        };
        (center - 9..center - 1).map(place).min_by_key(cost).unwrap_or_default()
    }
}

struct Written {
    step: f64,
    len: f64,
    key: i32,
    vel: f64,
    slide: bool,
}
fn to_json(v: &[Written]) -> Value {
    let round = |x: f64| (x * 1000.0).round() / 1000.0;
    v.iter()
        .map(|n| {
            json!({"step": round(n.step), "length": round(n.len), "key": n.key.clamp(12, 120),
                "velocity": round(n.vel.clamp(0.05, 1.0)), "slide": n.slide})
        })
        .collect()
}

/// Four bars from a drum row, with the small changes a drummer makes in the second and fourth.
fn vary(d: &mut Dice, name: &str, row: &str) -> String {
    if row.contains('=') {
        return row.into();
    }
    let mut v: Vec<char> = row.chars().cycle().take(64).collect();
    let free = |v: &[char], s: usize| v[s] == '-';
    match name {
        // Four on the floor stays as it is, others get a pickup into the next round.
        "Kick" if (0..64).step_by(4).all(|s| v[s] != '-') => {}
        "Kick" => {
            for (s, odds) in [(26, 0.3), (58, 0.5), (62, 0.45)] {
                if d.unit() < odds && free(&v, s) && free(&v, s + 1) {
                    v[s] = 'x';
                }
            }
        }
        "Hat" => {
            for s in [30, 46, 60, 62] {
                if d.unit() < 0.45 && v[s] == 'x' {
                    v[s] = *d.pick(&['2', '2', '3', '-']);
                }
            }
        }
        "Ghost snare" => {
            for s in [22, 41, 55, 57, 63] {
                if d.unit() < 0.4 && free(&v, s) {
                    v[s] = 'o';
                }
            }
        }
        "Rim" | "Perc" | "Conga" | "Shaker" | "Cowbell" | "Tom" | "Timbale" => {
            for s in [27, 45, 59, 61] {
                if d.unit() < 0.35 {
                    v[s] = if free(&v, s) { 'o' } else { '-' };
                }
            }
        }
        _ => {}
    }
    v.into_iter().collect()
}

/// Splits a row into starts and lengths over `steps`, repeating it, and cutting held notes where the
/// chord changes. Returns step, length, the character and whether the chord change started it.
fn spans(row: &str, steps: usize, chord: usize) -> Vec<(usize, usize, char)> {
    let row: Vec<char> = row.chars().collect();
    // A row that is one long note is held for the whole chord, not struck again every bar.
    let drone = row[1..].iter().all(|c| *c == '=');
    let mut out: Vec<(usize, usize, char)> = vec![];
    let mut last = '-';
    for s in 0..steps {
        let c = row[s % row.len()];
        let new = s % chord == 0;
        match c {
            '-' => last = '-',
            '=' if last == '-' => {}
            '=' if new => out.push((s, 1, last)),
            '=' => out.last_mut().into_iter().for_each(|n| n.1 += 1),
            c if drone && !new => {
                last = c;
                out.last_mut().into_iter().for_each(|n| n.1 += 1);
            }
            c => {
                last = c;
                out.push((s, 1, c));
            }
        }
    }
    out
}
fn loud(c: char) -> f64 {
    match c {
        'X' => 0.92,
        'o' => 0.5,
        _ => 0.76,
    }
}

struct Maker<'a> {
    p: &'a mut Project,
    own: &'a [Preset],
    dice: Dice,
    song: Vec<Harmony>,
    /// Steps each chord lasts.
    chord: usize,
    key: i32,
    scale: &'static [u8],
}
impl Maker<'_> {
    fn call(&mut self, tool: &str, args: Value) -> Result<Value, String> {
        let r = tools::run(self.p, tool, &args, self.own)
            .and_then(|r| r.ok_or_else(|| "it is not an edit".into()))
            .map_err(|e| format!("Building the song failed at {tool}: {e}"))?;
        self.p.sanitize();
        Ok(r)
    }
    fn len(&self) -> usize {
        self.song.len() * self.chord
    }
    fn at(&self, step: usize) -> &Harmony {
        &self.song[(step / self.chord) % self.song.len()]
    }

    fn bass(&mut self, row: &str, lowest: i32) -> Vec<Written> {
        let place = |k: i32| lowest + (k - lowest).rem_euclid(12);
        let mut out: Vec<Written> = vec![];
        for (s, n, c) in spans(row, self.len(), self.chord) {
            let (now, next) = (self.at(s), self.at(s + self.chord));
            let (root, after) = (place(now.root), place(next.root));
            let slide = c == 's' || c == 'S';
            let key = match c {
                'n' | 's' => after,
                'a' => after - 1, // leads into the next root by a half step
                'S' => root + 12,
                c => root + now.degree(c.to_digit(10).unwrap_or(1)),
            };
            if slide && let Some(held) = out.iter_mut().rev().find(|n| !n.slide) {
                held.len = (s + n) as f64 - held.step; // it keeps sounding while it bends
            }
            let vel = if s % 16 == 0 { 0.92 } else { self.dice.between(0.74, 0.86) };
            // Now and then a short note jumps an octave at the end of a bar.
            let jump = n <= 2 && s % 16 >= 12 && !slide && key < root + 7 && self.dice.unit() < 0.3;
            let key = key + 12 * jump as i32;
            out.push(Written { step: s as f64, len: n as f64 * 0.98, key, vel, slide });
        }
        out
    }
    fn chords(&mut self, row: &str, part: &Part, most: usize, soft: f64) -> Vec<Written> {
        let mut voices: Vec<Vec<i32>> = vec![];
        for h in &self.song {
            let before = voices.last().cloned().unwrap_or_default();
            voices.push(if part.power {
                let r = part.center - 12 + (h.root - part.center).rem_euclid(12);
                vec![r, r + 7, r + 12]
            } else {
                h.voice(part.center, &before, most)
            });
        }
        let mut out = vec![];
        for (s, n, c) in spans(row, self.len(), self.chord) {
            let vel = loud(c) * soft * self.dice.between(0.93, 1.05);
            // Played by hand, not all on the grid. The first of each chord stays in time.
            let drift = if part.strum > 0.0 && s % self.chord != 0 { self.dice.between(0.0, 0.12) } else { 0.0 };
            for (i, key) in voices[(s / self.chord) % self.song.len()].iter().enumerate() {
                let late = drift + (part.strum * i as f64).min(n as f64 * 0.5);
                let vel = vel * self.dice.between(0.94, 1.04);
                out.push(Written { step: s as f64 + late, len: n as f64 * 0.97 - late, key: *key, vel, slide: false });
            }
        }
        out
    }
    fn arp(&mut self, row: &str, center: i32) -> Vec<Written> {
        let row: Vec<char> = row.chars().collect();
        let hits: Vec<(usize, usize)> =
            (0..self.len()).filter_map(|s| Some((s, row[s % row.len()].to_digit(10)?.max(1) as usize - 1))).collect();
        let mut out = vec![];
        for (i, (s, d)) in hits.iter().enumerate() {
            let next = hits.get(i + 1).map_or(self.len(), |n| n.0);
            let tones = self.at(*s).voice(center, &[], 4);
            let key = tones[d % tones.len()] + 12 * (d / tones.len()) as i32;
            let vel = if s % 4 == 0 { 0.78 } else { 0.6 } * self.dice.between(0.92, 1.08);
            out.push(Written { step: *s as f64, len: (next - s).min(4) as f64 * 0.95, key, vel, slide: false });
        }
        out
    }
    fn in_scale(&self, key: i32) -> bool {
        self.scale.contains(&((key - self.key).rem_euclid(12) as u8))
    }
    /// The nearest key that fits, preferring the direction the melody moves in.
    fn fit(&self, key: i32, step: usize, chord_only: bool, up: bool) -> i32 {
        let ok = |k: i32| if chord_only { self.at(step).has(k) } else { self.in_scale(k) || self.at(step).has(k) };
        let sign = if up { 1 } else { -1 };
        (0..7).flat_map(|d| [key + d * sign, key - d * sign]).find(|k| ok(*k)).unwrap_or(key)
    }
    /// Eight bars from one idea: played, repeated over the next chords, answered, and brought home.
    fn lead(&mut self, rows: (&str, &str), center: i32) -> Vec<Written> {
        const MOVES: [i32; 12] = [-4, -3, -2, -2, -1, 0, 1, 2, 2, 3, 4, 5];
        let shape = |d: &mut Dice| (0..32).map(|_| *d.pick(&MOVES)).collect::<Vec<i32>>();
        let (idea, answer) = (shape(&mut self.dice), shape(&mut self.dice));
        let begin = center + self.dice.below(7) as i32 - 3;
        let mut out = vec![];
        for part in 0..4 {
            let (row, moves, from) = if part == 2 { (rows.1, &answer, begin + 5) } else { (rows.0, &idea, begin) };
            let mut key = self.fit(from, part * 32, true, true);
            let notes = spans(row, 32, 1000);
            for (i, (s, n, c)) in notes.iter().enumerate() {
                let step = part * 32 + s;
                if i > 0 {
                    // Turn back at the edges, so the tune stays in one range.
                    let mut m = moves[i];
                    if key + m > center + 11 || key + m < center - 9 {
                        m = -m;
                    }
                    let strong = s % 8 == 0 || *n >= 4;
                    key = self.fit(key + m, step, strong, m > 0);
                }
                if part == 3 && i + 1 == notes.len() {
                    key = self.fit(
                        self.at(step).root + 12 * ((key - self.at(step).root + 6).div_euclid(12)),
                        step,
                        true,
                        false,
                    );
                }
                let vel = loud(*c) * self.dice.between(0.92, 1.06) + if s % 16 == 0 { 0.06 } else { 0.0 };
                out.push(Written { step: step as f64, len: *n as f64 * 0.95, key, vel, slide: false });
            }
        }
        out
    }
}

/// A sound for a drum the kit does not have.
fn spare(drum: &str, kit: &str) -> String {
    match (drum, kit.to_lowercase().as_str()) {
        ("Rim" | "Perc", _) => "Rimshot",
        ("Snap", _) => "Finger snap",
        // Real kits get real cymbals, and soft hits on their own snare.
        ("Crash", "studio drums") => "Studio crash",
        ("Crash", "jazz drums") => "Jazz crash",
        ("Crash", _) => "Crash cymbal",
        ("Ghost snare", "studio drums") => "Studio snare",
        ("Ghost snare", "jazz drums") => "Jazz snare",
        ("Vinyl", _) => "Vinyl noise",
        ("Clap", _) => "Wide clap",
        (n, _) => n,
    }
    .into()
}

/// Sounds that are installed, in the style's order.
fn installed(names: &[String], own: &[Preset]) -> Vec<String> {
    names.iter().filter(|n| presets::find(n, own).is_some()).cloned().collect()
}

pub const START_ARGS: [&str; 17] = [
    "style",
    "kind",
    "words",
    "brief",
    "key",
    "scale",
    "chords",
    "bpm",
    "swing",
    "energy",
    "brightness",
    "minutes",
    "form",
    "sounds",
    "kit",
    "without",
    "seed",
];

/// Builds a whole song in a style over the one in `p`. Everything not asked for is chosen by dice.
pub fn start(p: &mut Project, a: &Value, own: &[Preset]) -> Result<Value, String> {
    tools::no_strangers(a, &START_ARGS)?;
    let style = need_style(a)?.narrowed(a)?;
    let recipes = skills::asked(style, a)?;
    // A bass sound that the caller names is taken as it is.
    let own_bass = a["sounds"]["bass"].is_string();
    let own_bpm = a.get("bpm").is_some_and(|v| !v.is_null());
    let a = &skills::fill(a, &recipes);
    if tools::arg::<String>(a, "brief")?.is_none_or(|b| b.trim().is_empty()) {
        return Err(
            "Say in 'brief' what the person wants. If they have not said, ask them first: get_skill with the genre lists \
                    the questions. If they told you to just make it, write that."
                .into(),
        );
    }
    let text = tools::arg::<String>;
    let seed =
        tools::number(a, "seed", 0.0, 4294967295.0)?.map_or_else(|| getrandom::u64().unwrap_or(1) >> 32, |s| s as u64);
    // The style's name counts too, or the same seed would give every style the same key.
    let mut dice = Dice(style.name.bytes().fold(seed, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3)));
    let energy = tools::number(a, "energy", 0.0, 1.0)?.unwrap_or(0.5);
    let bright = tools::number(a, "brightness", 0.0, 1.0)?.unwrap_or(0.5);
    let mut without = tools::arg::<Vec<String>>(a, "without")?.unwrap_or_default();
    without.extend(style.without.clone());
    let without: BTreeSet<String> = without.iter().map(|s| s.trim().to_lowercase()).collect();
    let wanted = tools::arg::<BTreeMap<String, String>>(a, "sounds")?.unwrap_or_default();
    if let Some(k) = wanted.keys().find(|k| !PARTS.contains(&k.as_str())) {
        return Err(format!(
            "'{k}' is not a part. 'sounds' takes: {}. Change drums afterwards with set_channel.",
            PARTS.join(", ")
        ));
    }

    // Tempo: what was asked for, or the usual one unless the energy says otherwise.
    let t = if a.get("energy").is_some() { (energy + dice.between(-0.1, 0.1)).clamp(0.0, 1.0) } else { 0.5 };
    let [slow, usual, fast] = style.bpm;
    let lean = if t < 0.5 { slow + (usual - slow) * t * 2.0 } else { usual + (fast - usual) * (t * 2.0 - 1.0) };
    let bpm = tools::number(a, "bpm", 20.0, 400.0)?.unwrap_or(lean.round());
    // A mood is a little faster or slower, but stays a tempo of the genre or of its song type.
    let pull: f64 = recipes.iter().map(|r| r.tempo).sum();
    let bpm = if own_bpm || pull == 0.0 {
        bpm
    } else {
        (bpm * (1.0 + pull / 100.0)).round().clamp(slow.min(bpm), fast.max(bpm))
    };
    let throw = dice.between(style.swing[0], style.swing[1]);
    let swing = tools::number(a, "swing", 0.0, 1.0)?.unwrap_or((throw * 100.0).round() / 100.0);

    // Key and chords.
    let mut asked_scale = text(a, "scale")?;
    let throw = dice.below(12) as i32;
    let key = match text(a, "key")? {
        None => throw,
        Some(k) => {
            let mut k = k.trim().to_string();
            for (end, scale) in
                [("minor", "minor"), ("major", "major"), ("min", "minor"), ("maj", "major"), ("m", "minor")]
            {
                if k.len() > end.len() && k.ends_with(end) {
                    k.truncate(k.len() - end.len());
                    asked_scale.get_or_insert(scale.into());
                    break;
                }
            }
            tools::parse_root(Some(&json!(k.trim())))? as i32 % 12
        }
    };
    let family = |scale: &[u8]| if scale.contains(&4) && !scale.contains(&3) { "major" } else { "minor" };
    let known = |n: &str| {
        notes::scale(n).ok_or_else(|| {
            let all: Vec<_> = notes::SCALES.iter().map(|s| s.0).collect();
            format!("There is no scale '{n}'. Use: {}", all.join(", "))
        })
    };
    let mut books: Vec<&String> = style.progressions.iter().collect();
    if let Some(s) = &asked_scale {
        let f = family(known(s)?);
        books.retain(|b| b.starts_with(f));
        if books.is_empty() {
            books =
                BOOK.progressions.keys().filter(|k| **k == format!("{f}_pop") || **k == format!("{f}_soul")).collect();
        }
    }
    let book = *dice.pick(&books);
    let side = if book.starts_with("major") { "major" } else { "minor" };
    let fitting: Vec<&String> =
        style.scales.iter().filter(|s| notes::scale(s).is_some_and(|v| family(v) == side)).collect();
    let throw = if fitting.is_empty() { side.to_string() } else { dice.pick(&fitting).to_string() };
    let scale_name = asked_scale.unwrap_or(throw);
    let scale = known(&scale_name)?;
    let thrown = dice.pick(&BOOK.progressions[book]).clone();
    let chords: Chords = match tools::arg::<Vec<String>>(a, "chords")? {
        None => thrown,
        Some(v) if v.is_empty() || v.len() > 8 => return Err("Give 1 to 8 chords.".into()),
        Some(v) => v.iter().map(|c| parse_chord(c).map(|(r, n)| (r - key, n))).collect::<Result<_, _>>()?,
    };
    let own_chords = a.get("chords").is_some();
    let plain = scale_name.eq_ignore_ascii_case("minor") || scale_name.eq_ignore_ascii_case("major") || own_chords;
    let song: Vec<Harmony> = chords
        .iter()
        .map(|(up, name)| {
            let mut tones = notes::chord(name).unwrap_or(&[0, 7]).to_vec();
            if !plain {
                // Bend the chords into an unusual scale, such as phrygian.
                let fits = |t: i32| scale.contains(&((up + t).rem_euclid(12) as u8));
                tones
                    .iter_mut()
                    .skip(1)
                    .for_each(|t| *t = [0, -1, 1].iter().map(|d| *t + d).find(|t| fits(*t)).unwrap_or(*t));
            }
            Harmony { root: key + up, tones, name: name.clone() }
        })
        .collect();
    // Odd counts are fine: the pattern is as long as its chords.
    let bars = song.len() as u32 * style.bars_per_chord;
    let cycle = if bars > 16 { 1 } else { style.bars_per_chord };
    let mut m = Maker { p, own, dice, song, chord: cycle as usize * 16, key, scale };
    let cycle = m.len() as u32 / 16;

    m.call("clear_song", json!({}))?;
    m.call("set_song", json!({"bpm": bpm, "swing": swing}))?;
    let kit = text(a, "kit")?.unwrap_or_else(|| style.kit.clone());

    // Channels. Only drums the beats use are kept.
    let mut drums: BTreeMap<String, usize> = BTreeMap::new();
    let no_drums = without.contains("drums");
    let count = m.dice.below(style.beats.len());
    let beats = {
        let j = if style.beats.len() > 1 {
            (count + 1 + m.dice.below(style.beats.len() - 1)) % style.beats.len()
        } else {
            count
        };
        // The busier of the two comes second.
        let busy = |i: usize| style.beats[i].values().flat_map(|r| r.chars()).filter(|c| *c != '-').count();
        let (x, y) = if busy(count) <= busy(j) { (count, j) } else { (j, count) };
        [x, y].map(|i| {
            let mut b = style.beats[i].clone();
            for (n, row) in recipes.iter().flat_map(|r| &r.drums) {
                if row.is_empty() {
                    b.remove(n)
                } else {
                    b.insert(n.clone(), row.clone())
                };
            }
            b
        })
    };
    let beats = [&beats[0], &beats[1]];
    // A drum the song type leaves out stays out of the fills too.
    let gone = |n: &str| recipes.iter().any(|r| r.drums.get(n).is_some_and(String::is_empty));
    let from_kit: Vec<&str> = style.parts.values().filter_map(|p| p.use_drum.as_deref()).collect();
    if !no_drums {
        let made = m.call("add_kit", json!({"kit": kit}))?;
        for c in made["channels"].as_array().into_iter().flatten() {
            if let (Some(n), Some(i)) = (c["name"].as_str(), c["channel"].as_u64()) {
                drums.insert(n.to_string(), i as usize);
            }
        }
        // Kits of real drums use other names for the same jobs.
        for (ours, theirs) in [("Rim", "Side stick"), ("Tom", "Low tom")] {
            if let (false, Some(i)) = (drums.contains_key(ours), drums.get(theirs).copied()) {
                drums.remove(theirs);
                drums.insert(ours.into(), i);
            }
        }
    }
    // A small one every eight bars, and another into the next section.
    let fills: Vec<Beat> = if style.fills.is_empty() {
        vec![]
    } else {
        let (x, y) = m.dice.two(&style.fills);
        let keep = |b: &Beat| b.iter().filter(|(n, _)| !gone(n)).map(|(n, r)| (n.clone(), r.clone())).collect();
        vec![keep(x), keep(y)]
    };
    let used: BTreeSet<String> = (beats.into_iter().chain(&fills))
        .flat_map(|b| b.keys().cloned())
        .filter(|n| !without.contains(&n.to_lowercase()))
        .collect();
    let mut wanted_drums = used.clone();
    wanted_drums.extend(from_kit.iter().filter(|n| drums.contains_key(**n)).map(|n| n.to_string()));
    if !no_drums {
        // From the last down, so the numbers of those before stay right.
        let mut all: Vec<(usize, String)> = drums.iter().map(|(n, i)| (*i, n.clone())).collect();
        all.sort();
        for (i, n) in all.iter().rev().filter(|(_, n)| !wanted_drums.contains(n)) {
            m.call("remove_channel", json!({"channel": i}))?;
            drums.remove(n);
            drums.values_mut().filter(|v| **v > *i).for_each(|v| *v -= 1);
        }
        for n in used.iter().filter(|n| !drums.contains_key(*n)).cloned().collect::<Vec<_>>() {
            let preset = style.add.get(&n).cloned().unwrap_or_else(|| spare(&n, &kit));
            if presets::find(&preset, own).is_none() {
                continue;
            }
            let r = m.call("add_channel", json!({"name": n, "preset": preset, "volume": 0.6}))?;
            drums.insert(n, r["channel"].as_u64().unwrap_or(0) as usize);
        }
    }
    let mut parts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut chosen: BTreeMap<&str, String> = BTreeMap::new();
    let mut sub = None;
    for part in PARTS {
        // Thrown even for a part left out, so leaving one out keeps the rest the same.
        let pick = m.dice.unit();
        let Some(s) = style.parts.get(part).filter(|_| !without.contains(part)) else { continue };
        let mut have = installed(&s.sounds, own);
        let fresh: Vec<String> = have.iter().filter(|n| !chosen.values().any(|c| c == *n)).cloned().collect();
        if !fresh.is_empty() {
            have = fresh; // two parts with one sound blur into each other
        }
        let sound = match wanted.get(part) {
            Some(n) if presets::find(n, own).is_none() => {
                return Err(format!("There is no preset '{n}'. get_sounds lists them."));
            }
            Some(n) => n.clone(),
            // Usually the first few, which fit best.
            None => match have.get(((pick * pick * have.len() as f64) as usize).min(have.len().saturating_sub(1))) {
                Some(n) => n.clone(),
                None => continue,
            },
        };
        let title = format!("{}{}", part[..1].to_uppercase(), &part[1..]);
        let ch = match s.use_drum.as_ref().and_then(|n| drums.remove(n)) {
            Some(i) => {
                m.call("set_channel", json!({"channel": i, "name": title, "preset": sound}))?;
                let insert = m.p.channels[i].insert;
                m.call("set_mixer", json!({"insert": insert, "name": title}))?;
                i
            }
            None => {
                let r = m.call("add_channel", json!({"name": title, "preset": sound, "volume": 0.6}))?;
                r["channel"].as_u64().unwrap_or(0) as usize
            }
        };
        if s.mono {
            m.call("set_channel", json!({"channel": ch, "mono": true, "glide": s.glide}))?;
        }
        // Buzz is easy to add and tiring to hear, so only a sound that asks for it keeps it.
        let gritty = style.grit || recipes.iter().any(|r| r.grit) || own_bass;
        if let Some(settings) = clean(&sound).filter(|_| *part == *"bass" && !gritty) {
            m.call("set_channel", json!({"channel": ch, "settings": settings}))?;
        }
        if s.sub && presets::find("Sub bass", own).is_some() {
            let r = m.call(
                "add_channel",
                json!({"name": "Sub", "preset": "Sub bass", "volume": 0.6, "mono": true, "glide": s.glide}),
            )?;
            sub = r["channel"].as_u64().map(|i| i as usize);
        }
        parts.insert(part, ch);
        chosen.insert(part, sound);
    }
    if parts.is_empty() && drums.is_empty() {
        return Err("With all of that left out there is nothing to play.".into());
    }
    let mut extra: BTreeMap<&str, usize> = BTreeMap::new();
    for (n, vol) in [("Crash", 0.45), ("Riser", 0.65), ("Impact", 0.5)] {
        if !no_drums && !without.contains(&n.to_lowercase()) && !without.contains("effects") {
            let i = match drums.get(n) {
                Some(i) => *i,
                None => m.call("add_channel", json!({"name": n, "preset": spare(n, &kit), "volume": vol}))?["channel"]
                    .as_u64()
                    .unwrap_or(0) as usize,
            };
            extra.insert(n, i);
        }
    }

    // Mixer.
    let insert = |m: &Maker, ch: usize| m.p.channels[ch].insert;
    let kick = drums.get("Kick").map(|c| insert(&m, *c));
    let verb = 1 + m.p.channels.iter().map(|c| c.insert).max().unwrap_or(0);
    if verb >= INSERTS {
        return Err("There is no free mixer insert left for the reverb.".into());
    }
    let calm = style.send.get("pad").is_some_and(|v| *v > 0.6);
    m.call("set_mixer", json!({"insert": verb, "name": "Reverb", "fx": {"reverb_on": true, "reverb_mix": 1, "size": if calm { 0.92 } else { 0.7 },
        "damp": ((0.65 - bright * 0.4) * 100.0).round() / 100.0, "predelay": 0.025, "reverb_low_cut": 280}}))?;
    let tilt = (bright - 0.5) * 6.0;
    // A little saturation rounds off peaks, which leaves room to be loud.
    let grit = 2.0 + energy * if style.loudness > -10.5 { 2.0 } else { 0.5 };
    m.call(
        "set_mixer",
        json!({"insert": 0, "fx": {"comp_on": true, "threshold": -14, "ratio": 2, "comp_attack": 0.012, "makeup": 3,
        "eq_on": true, "high": tilt, "low": -tilt * 0.3, "drive_on": true, "drive": grit}}),
    )?;
    for (part, ch) in &parts {
        let s = &style.parts[*part];
        let mut fx = BOOK.fx.get(*part).cloned().unwrap_or_default();
        fx.extend(s.fx.clone());
        if sub.is_some() && *part == "bass" {
            fx.extend(
                json!({"filter_on": true, "filter": "High", "filter_freq": 95, "filter_res": 0})
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
            );
        }
        let ducks = kick.filter(|_| style.duck.iter().any(|d| d == part));
        if let Some(k) = ducks {
            fx.extend(json!({"duck_on": true, "duck_from": k, "duck": 0.35 + energy * 0.4, "duck_release": (7.5 / bpm * 100.0).round() / 100.0 + 0.04}).as_object().cloned().unwrap_or_default());
        }
        let send = style.send.get(*part).or(BOOK.sends.get(*part));
        let sends: Vec<Value> = send.map(|v| json!({"to": verb, "amount": v})).into_iter().collect();
        let i = insert(&m, *ch);
        m.call("set_mixer", json!({"insert": i, "fx": fx, "sends": sends}))?;
    }
    if let (Some(s), Some(k)) = (sub, kick) {
        let i = insert(&m, s);
        m.call("set_mixer", json!({"insert": i, "fx": {"duck_on": true, "duck_from": k, "duck": 0.35 + energy * 0.4, "duck_release": 0.09}}))?;
    }
    for (n, ch) in drums.clone().iter().map(|(n, c)| (n.as_str(), *c)).chain(extra.clone()) {
        if let Some(v) = style.send.get(n).or(BOOK.sends.get(n)) {
            let i = insert(&m, ch);
            m.call("set_mixer", json!({"insert": i, "sends": [{"to": verb, "amount": v}]}))?;
        }
    }

    // Real drums peak far above their body, so the peaks are rounded off the way a mix engineer would.
    if ["studio drums", "jazz drums"].contains(&kit.to_lowercase().as_str()) {
        for (n, gain, ceiling) in [("Kick", 8.0, -9.0), ("Snare", 7.0, -9.0), ("Ghost snare", 4.0, -14.0)] {
            if let Some(ch) = drums.get(n) {
                let i = insert(&m, *ch);
                let fx = json!({"clipper_on": true, "clipper_gain": gain, "clipper_ceiling": ceiling});
                m.call("set_mixer", json!({"insert": i, "fx": fx}))?;
            }
        }
    }

    // Patterns. The empty song has one, which becomes the first.
    let mut first = true;
    let mut pattern = |m: &mut Maker, name: &str, steps: u32| -> Result<usize, String> {
        if std::mem::take(&mut first) {
            m.call("set_pattern", json!({"pattern": 0, "name": name, "steps": steps}))?;
            return Ok(0);
        }
        Ok(m.call("add_pattern", json!({"name": name, "steps": steps}))?["pattern"].as_u64().unwrap_or(0) as usize)
    };
    let mut beat = |m: &mut Maker, name: &str, rows: &Beat, steps: u32| -> Result<Option<usize>, String> {
        let rows: Vec<(usize, &String, &String)> =
            rows.iter().filter_map(|(n, r)| Some((*drums.get(n)?, n, r))).collect();
        if rows.is_empty() {
            return Ok(None);
        }
        let i = pattern(m, name, steps)?;
        for (ch, n, row) in rows {
            if row.contains('=') {
                let held = spans(row, steps as usize, steps as usize);
                let held = held.iter().map(|(s, n, c)| json!({"step": s, "length": n, "velocity": loud(*c)}));
                m.call("write_notes", json!({"pattern": i, "channel": ch, "notes": held.collect::<Vec<_>>()}))?;
            } else {
                m.call("write_notes", json!({"pattern": i, "channel": ch, "hits": row}))?;
            }
            if !["Kick", "Snare", "Clap", "Vinyl"].contains(&n.as_str()) {
                m.call(
                    "change_notes",
                    json!({"pattern": i, "channel": ch, "change": "humanize", "amount": 0.12, "steps": 0.05}),
                )?;
            }
        }
        Ok(Some(i))
    };
    let mut drum_patterns = [None; 5];
    let light: Beat =
        beats[0].iter().filter(|(n, _)| style.light.contains(n)).map(|(n, r)| (n.clone(), r.clone())).collect();
    if !no_drums {
        let four =
            |m: &mut Maker, b: &Beat| -> Beat { b.iter().map(|(n, r)| (n.clone(), vary(&mut m.dice, n, r))).collect() };
        let (a, b, light) = (four(&mut m, beats[0]), four(&mut m, beats[1]), four(&mut m, &light));
        // A fill keeps the hats and shakers of the beat it interrupts.
        let mut filled = [beats[0].clone(), beats[1].clone()];
        for (i, f) in filled.iter_mut().enumerate() {
            f.extend(fills.get(i).into_iter().flat_map(|f| f.iter()).map(|(n, r)| (n.clone(), r.clone())));
            f.values_mut().for_each(|r| *r = r.chars().cycle().take(16).collect());
        }
        // The big one stops for the last beat, so the next section lands harder.
        for (n, r) in filled[1].iter_mut().filter(|(n, _)| *n != "Vinyl") {
            let keep = if n == "Snare" || n == "Clap" { 14 } else { 12 };
            *r = format!("{}{}", &r[..keep], "-".repeat(16 - keep));
        }
        drum_patterns = [
            beat(&mut m, "Beat A", &a, 64)?,
            beat(&mut m, "Beat B", &b, 64)?,
            beat(&mut m, "Beat light", &light, 64)?,
            beat(&mut m, "Fill", &filled[0], 16)?,
            beat(&mut m, "Fill and stop", &filled[1], 16)?,
        ];
    }
    let mut melodic: BTreeMap<&str, (usize, usize, u32)> = BTreeMap::new();
    for part in PARTS {
        let Some(ch) = parts.get(part).copied() else { continue };
        let s = &style.parts[part];
        let (ra, rb) = m.dice.two(recipes.iter().rev().find_map(|r| r.rows.get(part)).unwrap_or(&s.rows));
        let title = format!("{}{}", part[..1].to_uppercase(), &part[1..]);
        let make = |m: &mut Maker, row: &str| match part {
            "bass" => m.bass(row, s.low),
            "chords" => m.chords(row, s, 5, 1.0),
            "pad" => m.chords(row, s, 4, 0.85),
            "strings" => m.chords(row, s, 3, 0.85),
            "pluck" => m.arp(row, s.center),
            _ => vec![],
        };
        let mut made = vec![];
        for (letter, rows) in [("A", (ra, rb)), ("B", (rb, ra))] {
            if letter == "B" && ra == rb && part != "lead" {
                break;
            }
            let (notes, steps) = if part == "lead" {
                (m.lead((rows.0.as_str(), rows.1.as_str()), s.center), 128)
            } else {
                (make(&mut m, rows.0), m.len() as u32)
            };
            let i = pattern(&mut m, &format!("{title} {letter}"), steps)?;
            m.call("write_notes", json!({"pattern": i, "channel": ch, "notes": to_json(&notes)}))?;
            if let (Some(sub), "bass") = (sub, part) {
                m.call("write_notes", json!({"pattern": i, "channel": sub, "notes": to_json(&notes)}))?;
            }
            made.push((i, steps / 16));
        }
        let b = made.get(1).unwrap_or(&made[0]).0;
        melodic.insert(part, (made[0].0, b, made[0].1));
    }
    let crash = extra.get("Crash").copied();
    let hit = match crash {
        Some(c) => {
            let i = pattern(&mut m, "Crash", 16)?;
            m.call(
                "write_notes",
                json!({"pattern": i, "channel": c, "notes": [{"step": 0, "length": 8, "velocity": 0.75}]}),
            )?;
            Some(i)
        }
        None => None,
    };
    let rise = match extra.get("Riser") {
        Some(c) => {
            let i = pattern(&mut m, "Riser", 64)?;
            m.call(
                "write_notes",
                json!({"pattern": i, "channel": c, "notes": [{"step": 0, "length": 64, "velocity": 0.7}]}),
            )?;
            Some(i)
        }
        None => None,
    };

    let boom = match extra.get("Impact") {
        Some(c) => {
            let i = pattern(&mut m, "Impact", 32)?;
            let note = json!([{"step": 0, "length": 32, "key": 48, "velocity": 0.75}]);
            m.call("write_notes", json!({"pattern": i, "channel": c, "notes": note}))?;
            Some(i)
        }
        None => None,
    };

    // Arrangement, stretched to the length asked for in steps of 4 bars.
    let form_name = match text(a, "form")? {
        Some(f) if !BOOK.forms.contains_key(&f) => {
            return Err(format!(
                "There is no form '{f}'. Use: {}",
                BOOK.forms.keys().cloned().collect::<Vec<_>>().join(", ")
            ));
        }
        Some(f) => f,
        None => m.dice.pick(&style.forms).clone(),
    };
    let form = &BOOK.forms[&form_name];
    let natural: u32 = form.iter().map(|s| s.1).sum();
    let minutes = tools::number(a, "minutes", 0.25, 15.0)?;
    let factor = minutes.map_or(1.0, |v| v * bpm / 4.0 / natural as f64);
    // A section ends where a round of chords does, such as the six bars of a blues.
    let unit = if cycle % 6 == 0 { cycle } else { 4 };
    let mut clips: Vec<Value> = vec![];
    let mut put = |pattern: usize, lane: usize, bar: u32, bars: u32, skip: u32| {
        if bars > 0 {
            clips.push(json!({"pattern": pattern, "lane": lane, "bar": bar, "bars": bars, "skip": skip * 16}));
        }
    };
    let mut sections = vec![];
    let mut sweep: Vec<Value> = vec![];
    // The chords open up on the way to a drop, and the tune echoes on at the end of a phrase.
    let base = parts.get("chords").and_then(|c| {
        let i = m.p.channels[*c].insert;
        m.p.inserts[i].fx.iter().find_map(|s| match &s.effect {
            Effect::Filter(f) if f.filter == Filter::Low => Some(f.filter_freq as f64),
            _ => None,
        })
    });
    let mut open: Vec<Value> = vec![];
    let mut echo: Vec<Value> = vec![];
    let mut at = 0u32;
    let mut busiest = (0u32, 0u32, 0usize);
    let mut mains = 0;
    let here = |v: &str| v.split(' ').filter(|p| melodic.contains_key(p)).collect::<Vec<_>>().join(" ");
    let empty = String::new();
    for (n, (name, bars, drum, on, late)) in form.iter().enumerate() {
        let bars = ((*bars as f64 * factor / unit as f64).round() as u32 * unit).max(unit);
        let full = drum == "full";
        let next = form.get(n + 1).map_or(&empty, |s| &s.2);
        match drum.as_str() {
            "full" => {
                let order = if mains % 2 == 0 { [0, 1] } else { [1, 0] };
                for b in (0..bars).step_by(8) {
                    let long = (bars - b).min(8);
                    let ends = drum_patterns[3].is_some() && (long == 8 || b + 8 >= bars);
                    if let Some(i) = drum_patterns[order[(b / 8 % 2) as usize]].or(drum_patterns[0]) {
                        put(i, 0, at + b, long - ends as u32, 0);
                    }
                    let f = drum_patterns[if b + 8 >= bars { 4 } else { 3 }];
                    if let (true, Some(f)) = (ends, f) {
                        put(f, 0, at + b + long - 1, 1, 0);
                    }
                }
                mains += 1;
            }
            "light" => {
                let ends = next == "full" && drum_patterns[3].is_some();
                if let Some(i) = drum_patterns[2] {
                    put(i, 0, at, bars - ends as u32, 0);
                }
                if let (true, Some(f)) = (ends, drum_patterns[4]) {
                    put(f, 0, at + bars - 1, 1, 0);
                }
            }
            _ => {
                if let (true, Some(f)) = (next == "full", drum_patterns[4]) {
                    put(f, 0, at + bars - 1, 1, 0);
                }
            }
        }
        for (lane, part) in PARTS.iter().enumerate() {
            let Some((x, y, long)) = melodic.get(part).copied() else { continue };
            let from = match (on.split(' ').any(|p| p == *part), late.split(' ').any(|p| p == *part)) {
                (true, _) => 0,
                (_, true) => bars.div_ceil(8) * 4,
                _ => continue,
            };
            // Bass, chords and tune change their rhythm every other round, long notes stay.
            let mut b = from;
            let mut round = n % 2;
            while b < bars {
                let take = long.min(bars - b);
                put(if round % 2 == 0 { x } else { y }, lane + 1, at + b, take, 0);
                b += take;
                round += 1;
            }
        }
        let playing = on.split_whitespace().count() * 2 + late.split_whitespace().count() + full as usize * 3;
        if playing > busiest.2 {
            busiest = (at, bars, playing);
        }
        if let (true, Some(h)) = (full, hit) {
            put(h, 7, at, 1, 0);
        }
        if let (true, false, Some(r)) = (next == "full", full || bars < 4, rise) {
            put(r, 8, at + bars - 4, 4, 0);
        }
        // Thin the pad out before a drop, and let it back in full on the first beat.
        if next == "full" && !full {
            let end = at + bars;
            sweep.push(json!({"bar": end - 4, "value": 220}));
            sweep.push(json!({"bar": end as f64 - 0.05, "value": 900}));
            sweep.push(json!({"bar": end, "value": 220}));
        }
        if let Some(base) = base {
            let end = (at + bars) as f64;
            if next == "full" && !full {
                open.push(json!({"bar": at, "value": (base * 0.12).max(350.0)}));
                open.push(json!({"bar": end - 0.05, "value": base}));
            } else {
                open.push(json!({"bar": at, "value": base, "hold": true}));
            }
        }
        if full {
            for b in (8..=bars).step_by(8) {
                let end = (at + b) as f64;
                echo.push(json!({"bar": end - 0.75, "value": 0.5, "hold": true}));
                echo.push(json!({"bar": end, "value": 0.22, "hold": true}));
            }
        }
        if let (true, Some(b)) = (at > 0 && !full, boom) {
            put(b, 8, at, 2, 0);
        }
        sections
            .push(json!({"name": name, "bar": at, "bars": bars, "drums": drum, "parts": here(on), "joins_halfway": here(late)}));
        at += bars;
    }
    m.call("write_clips", json!({"clips": clips, "replace": true}))?;
    let names: Vec<_> = sections.iter().map(|s| json!({"name": s["name"], "bars": s["bars"]})).collect();
    m.call("set_sections", json!({"sections": names}))?;
    for (i, n) in ["Drums", "Bass", "Chords", "Pad", "Strings", "Pluck", "Lead", "Crash", "Riser"].iter().enumerate() {
        // A style without this part leaves its track empty, and an unnamed empty track does not show.
        if m.p.clips.iter().any(|c| c.lane == i) {
            m.call("set_track", json!({"lane": i, "name": n}))?;
        }
    }
    m.call("set_track", json!({"lane": 0, "icon": "drum"}))?;
    if let (Some(ch), false) = (parts.get("pad"), sweep.is_empty()) {
        let i = insert(&m, *ch);
        m.call("write_automation", json!({"insert": i, "setting": "filter_freq", "points": sweep, "lane": 9}))?;
    }

    for (part, setting, points, lane) in [("chords", "filter_freq", open, 10), ("lead", "delay_mix", echo, 11)] {
        if let (Some(ch), false) = (parts.get(part), points.len() < 2) {
            let i = insert(&m, *ch);
            m.call("write_automation", json!({"insert": i, "setting": setting, "points": points, "lane": lane}))?;
        }
    }

    // The knobs of the song type and the words come last, so they have the last word.
    let (mut turned, mut not_turned) = (vec![], vec![]);
    for r in &recipes {
        let (done, skipped) = skills::turn(m.p, r, None, own);
        turned.extend(done);
        not_turned.extend(skipped);
    }
    let levels = skills::levels(m.p, &recipes, style);
    let (kind, moods) = match recipes.split_first() {
        Some((k, w)) if a.get("kind").is_some() || skills::is_kind(style, k) => (Some(k.name.as_str()), w),
        _ => (None, &recipes[..]),
    };
    let moods: Vec<&str> = moods.iter().map(|r| r.name.as_str()).collect();

    let written: Vec<String> =
        m.song.iter().map(|h| format!("{} {}", NAMES[h.root.rem_euclid(12) as usize], h.name)).collect();
    let key_name = format!("{} {}", NAMES[key as usize], scale_name.to_lowercase());
    let channels: Vec<Value> =
        m.p.channels
            .iter()
            .enumerate()
            .map(|(i, c)| json!({"channel": i, "name": c.name, "insert": c.insert}))
            .collect();
    Ok(json!({
        "done": format!("Started a song: {}, {key_name}, {bpm} BPM", style.name),
        // Full force is a little louder than calm, unless the song type names its own loudness.
        "loudness": recipes.iter().find_map(|r| r.loudness).unwrap_or(style.loudness + (energy - 0.5) * 2.0),
        "style": style.name, "seed": seed, "bpm": bpm, "swing": swing, "key": key_name,
        "chords": written, "bars_per_chord": m.chord / 16, "round_of_chords_bars": cycle,
        "sounds": chosen, "channels": channels, "form": form_name, "sections": sections, "bars": at,
        "minutes": (at as f64 * 4.0 / bpm * 100.0).round() / 100.0,
        "kind": kind, "words": moods, "turned": turned, "not_turned": not_turned, "levels": levels,
        "by_hand": skills::by_hand(&recipes), "tips": style.tips,
        "next": "This is a first version, typical and not yet special. Do what by_hand says, rewrite the main melody or riff so it has one idea of its own, \
                 change whatever does not fit the brief, then follow the skill mix-and-check.",
    }))
}

/// The bars to measure for a balance: the 8 where the most is going on.
pub fn busiest(p: &Project) -> (f64, f64) {
    let bar = p.meter.bar();
    let end = p.song_len().div_ceil(bar);
    let long = end.min(8);
    let playing = |from: u32| {
        let (a, b) = (from * bar, (from + long) * bar);
        let shared = |start: u32, len: u32| (start + len).min(b).saturating_sub(start.max(a)) as u64;
        let mut sum = 0;
        for c in &p.clips {
            sum += shared(c.start, c.len) * p.patterns[c.pattern].notes.iter().filter(|n| !n.is_empty()).count() as u64;
        }
        sum + p.audio.iter().map(|c| shared(c.start, c.len)).sum::<u64>()
    };
    let best = (0..=end - long).step_by(4).max_by_key(|b| (playing(*b), std::cmp::Reverse(*b))).unwrap_or(0);
    (best as f64, (best + long) as f64)
}

/// The beats in which each insert plays something, over the whole song.
fn beats_played(p: &Project) -> Vec<BTreeSet<u32>> {
    let mut on = vec![BTreeSet::new(); INSERTS];
    for c in &p.clips {
        let pat = &p.patterns[c.pattern];
        let end = c.start + c.len;
        for (ch, notes) in pat.notes.iter().enumerate().filter(|(_, n)| !n.is_empty()) {
            let drum = matches!(p.channels[ch].instrument, Instrument::Drum(_));
            for n in notes {
                // Every time the pattern comes round within the clip.
                let mut at = (c.start + n.start) as i64 - c.offset as i64;
                while at < end as i64 {
                    if at >= c.start as i64 {
                        let from = at as u32 / PPQ;
                        let to = if drum { from } else { ((at as u32 + n.len).min(end) - 1) / PPQ };
                        on[p.channels[ch].insert].extend(from..=to.max(from));
                    }
                    at += pat.len() as i64;
                }
            }
        }
    }
    for c in &p.audio {
        on[c.insert].extend(c.start / PPQ..(c.start + c.len).div_ceil(PPQ));
    }
    on
}

/// Where to listen for a balance: the main stretch first, then others for tracks that hardly play
/// in it, and which stretch each insert is judged by. A cymbal that only fades out in the main
/// stretch would otherwise seem far too quiet.
pub fn stretches(p: &Project, main: (f64, f64), inserts: &[usize]) -> (Vec<(f64, f64)>, BTreeMap<usize, usize>) {
    let on = beats_played(p);
    let beats = p.meter.bar() as f64 / PPQ as f64;
    let count = |i: usize, (a, b): (f64, f64)| on[i].range((a * beats) as u32..(b * beats).ceil() as u32).count();
    let end = p.song_len().div_ceil(p.meter.bar());
    let all: Vec<(f64, f64)> = (0..end).step_by(4).map(|b| (b as f64, (b + 8).min(end) as f64)).collect();
    let best: BTreeMap<usize, usize> =
        inserts.iter().map(|i| (*i, all.iter().map(|w| count(*i, *w)).max().unwrap_or(0))).collect();
    let enough = |i: usize, w| count(i, w) * 10 >= best[&i] * 7;
    let mut out = vec![main];
    let mut left: Vec<usize> = inserts.iter().copied().filter(|i| best[i] > 0 && !enough(*i, main)).collect();
    while !left.is_empty() && out.len() < 4 {
        let helps = |w: &&(f64, f64)| left.iter().filter(|i| enough(**i, **w)).count();
        let Some(w) = all.iter().max_by_key(helps).copied() else { break };
        out.push(w);
        left.retain(|i| !enough(*i, w));
    }
    let judge = |i: &usize| {
        let first = out.iter().position(|w| enough(*i, *w));
        Some((*i, first.or_else(|| (0..out.len()).max_by_key(|n| count(*i, out[*n])))?))
    };
    let mut by: BTreeMap<usize, usize> = inserts.iter().filter(|i| best[i] > 0).filter_map(judge).collect();
    // A shared reverb or a group has no notes of its own, and is judged by the main stretch.
    let owned = |i: usize| p.channels.iter().any(|c| c.insert == i) || p.audio.iter().any(|c| c.insert == i);
    by.extend(inserts.iter().filter(|i| !owned(**i)).map(|i| (*i, 0)));
    (out, by)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(mut args: Value) -> (Project, Value) {
        args["brief"] = json!("just make it");
        let mut p = Project::demo();
        let r = tools::edit(&mut p, "start_song", &args, &[])
            .expect("a song tool")
            .unwrap_or_else(|e| panic!("{args}: {e}"));
        (p, r)
    }

    #[test]
    fn every_style_is_complete() {
        for s in &BOOK.styles {
            for n in &s.progressions {
                assert!(BOOK.progressions.contains_key(n), "{}: {n}", s.name);
            }
            for n in &s.forms {
                assert!(BOOK.forms.contains_key(n), "{}: {n}", s.name);
            }
            for n in &s.scales {
                assert!(notes::scale(n).is_some(), "{}: {n}", s.name);
            }
            let kits = presets::kits();
            let kit = kits.iter().find(|k| k.name == s.kit).unwrap_or_else(|| panic!("{}: {}", s.name, s.kit));
            for b in s.beats.iter().chain(&s.fills) {
                for (n, row) in b {
                    assert!([16, 32].contains(&row.len()), "{} {n}: {row}", s.name);
                    let extra = s.add.get(n).cloned().unwrap_or_else(|| spare(n, &s.kit));
                    let same = |x: &str| x == n || (n == "Tom" && x == "Low tom");
                    let known = kit.parts.iter().any(|p| same(p.0)) || presets::find(&extra, &[]).is_some();
                    assert!(known, "{} has no {n}", s.name);
                }
            }
            for (part, x) in &s.parts {
                assert!(PARTS.contains(&part.as_str()), "{part}");
                assert!(!installed(&x.sounds, &[]).is_empty(), "{} {part}", s.name);
                assert!(x.rows.iter().all(|r| [16, 32].contains(&r.len())), "{} {part}", s.name);
                assert!(x.use_drum.iter().all(|n| kit.parts.iter().any(|p| p.0 == n)), "{} {part}", s.name);
            }
        }
        for (n, v) in &BOOK.progressions {
            assert!(v.iter().flatten().all(|c| notes::chord(&c.1).is_some()), "{n}");
        }
    }

    #[test]
    fn a_guide_only_names_sounds_that_exist() {
        for s in &BOOK.styles {
            let g = guide(&json!({"style": s.name}), &[]).unwrap();
            for (n, part) in g["parts"].as_object().unwrap() {
                let sounds = part["sounds"].as_array().unwrap();
                assert!(!sounds.is_empty(), "{} {n}", s.name);
                assert!(sounds.iter().all(|x| presets::find(x.as_str().unwrap(), &[]).is_some()), "{} {n}", s.name);
            }
            assert_eq!(g["ask_first"]["questions"].as_array().unwrap().len(), 6);
        }
    }

    #[test]
    fn loose_words_find_the_right_style() {
        for (text, name) in [
            ("a dnb song", "Drum and bass"),
            ("dark liquid dnb", "Liquid drum and bass, dark"),
            ("Dark liquid", "Liquid drum and bass, dark"),
            ("liquid drum and bass, dark", "Liquid drum and bass, dark"),
            ("something liquid, but gloomy", "Liquid drum and bass, dark"),
            ("dark jazzy liquid", "Liquid drum and bass"),
            ("dark dnb", "Drum and bass"),
            ("warm liquid dnb", "Liquid drum and bass"),
            ("something like UK drill please", "Drill"),
            ("Lo-Fi beat to study to", "Lo-fi"),
            ("90s hip-hop", "Boom bap"),
            ("deep house", "House"),
            ("future bass", "Future bass"),
            ("80s synthwave", "Synthwave"),
        ] {
            assert_eq!(find(text).map(|s| s.name.as_str()), Some(name), "{text}");
        }
        assert!(find("polka").is_none());
    }

    #[test]
    fn a_mood_is_no_genre_but_still_leads_to_its_sound() {
        let made = |v: Value| make(v).1["style"].as_str().unwrap().to_string();
        let dark = "Liquid drum and bass, dark";
        assert_eq!(made(json!({"style": "Dark liquid"})), dark);
        assert_eq!(made(json!({"style": "liquid dnb", "words": ["Dark"]})), dark);
        assert_eq!(made(json!({"style": "liquid dnb", "kind": "Deep and minimal"})), dark);
        assert_eq!(made(json!({"style": "Drum and bass", "kind": "dark liquid"})), dark);
        assert_eq!(made(json!({"style": "Drum and bass", "kind": "Liquid drum and bass"})), "Liquid drum and bass");
        assert_eq!(
            made(json!({"style": "liquid dnb", "kind": "Jazzy liquid", "words": ["Dark"]})),
            "Liquid drum and bass"
        );
        assert_eq!(made(json!({"style": "liquid dnb", "words": ["Warm"]})), "Liquid drum and bass");
        let list = guide(&json!({}), &[]).unwrap()["styles"].as_array().unwrap().clone();
        assert!(list.iter().all(|s| s["name"] != dark));
        let liquid = list.iter().find(|s| s["name"] == "Liquid drum and bass").unwrap();
        assert_eq!((&liquid["subgenre_of"], &liquid["moods"][0]["mood"]), (&json!("Drum and bass"), &json!("Dark")));
        for s in &BOOK.styles {
            assert!(s.of.as_deref().is_none_or(|o| named(o).is_some_and(|o| o.mood.is_none())), "{}", s.name);
            assert!(s.mood.is_none() || s.of.is_some(), "{} is a mood of nothing", s.name);
        }
    }

    #[test]
    fn songs_differ_by_seed_and_repeat_with_it() {
        for s in &BOOK.styles {
            let (a, r) = make(json!({"style": s.name, "seed": 1}));
            let (b, _) = make(json!({"style": s.name, "seed": 1}));
            let (c, _) = make(json!({"style": s.name, "seed": 2}));
            assert!(a == b, "{} does not repeat", s.name);
            assert!(a.patterns != c.patterns, "{} is always the same", s.name);
            assert!(a.clips.len() > 10 && a.bpm as f64 >= s.bpm[0] && a.bpm as f64 <= s.bpm[2], "{}", s.name);
            let part = |n: &str| a.channels.iter().position(|c| c.name == n);
            let bass = part("Bass").expect("a bass");
            for pat in &a.patterns {
                assert!(pat.notes[bass].iter().all(|n| (24..=72).contains(&n.key)), "{}", s.name);
                assert!(pat.notes.iter().flatten().all(|n| n.start < pat.len()), "{} {}", s.name, pat.name);
            }
            assert!(r["bars"].as_u64().is_some_and(|b| b >= 40), "{}", s.name);
        }
    }

    #[test]
    fn what_is_asked_for_is_kept() {
        let (p, r) = make(
            json!({"style": "liquid dnb", "bpm": 170, "key": "F# minor", "chords": ["F#m9", "Dmaj7", "Bm7", "C#m7"],
            "minutes": 2, "sounds": {"lead": "Flute"}, "without": ["strings", "ride"], "swing": 0}),
        );
        assert_eq!((p.bpm, p.swing), (170.0, 0.0));
        assert_eq!(r["key"], "F# minor");
        assert_eq!(r["chords"][1], "D maj7");
        assert_eq!(r["sounds"]["lead"], "Flute");
        assert!(!p.channels.iter().any(|c| c.name == "Strings" || c.name == "Ride"));
        assert!((r["minutes"].as_f64().unwrap() - 2.0).abs() < 0.3, "{}", r["minutes"]);
        // The bass plays the roots that were asked for.
        let bass = p.channels.iter().position(|c| c.name == "Bass").unwrap();
        let pat = p.patterns.iter().find(|x| x.name == "Bass A").unwrap();
        let roots: Vec<u8> =
            (0..4).map(|i| pat.notes[bass].iter().find(|n| n.start == i * 2 * BAR).unwrap().key % 12).collect();
        assert_eq!(roots, [6, 2, 11, 1]);
        let mut q = p.clone();
        for bad in [
            json!({"style": "polka"}),
            json!({"style": "dnb", "chords": ["H7"]}),
            json!({"style": "dnb", "sounds": {"kick": "x"}}),
        ] {
            assert!(
                tools::edit(
                    &mut q,
                    "start_song",
                    &{
                        let mut b = bad.clone();
                        b["brief"] = json!("x");
                        b
                    },
                    &[]
                )
                .unwrap()
                .is_err(),
                "{bad}"
            );
        }
        let r = tools::edit(&mut q, "start_song", &json!({"style": "dnb"}), &[]).unwrap();
        assert!(r.unwrap_err().contains("ask them first"));
        assert!(p == q, "a failed start changes nothing");
    }

    #[test]
    fn a_blues_section_holds_whole_rounds_of_chords() {
        for minutes in [1.5, 2.0, 3.0, 4.0] {
            for kind in ["Slow blues", "Chicago shuffle"] {
                let (_, r) = make(json!({"style": "Blues", "kind": kind, "minutes": minutes, "seed": 5}));
                assert_eq!(r["round_of_chords_bars"], json!(6));
                for s in r["sections"].as_array().unwrap() {
                    assert_eq!(s["bars"].as_u64().unwrap() % 6, 0, "{kind}, {minutes}: {s}");
                }
            }
        }
    }

    #[test]
    fn jazz_and_blues_keep_to_a_speed_a_band_can_play() {
        // Both count at half speed, where 150 would be 300 beats a minute. Kinds with a plain beat may be faster.
        for (style, kinds) in [
            ("Jazz", &["Bebop", "Swing trio", "Jazz ballad", "Big band swing"][..]),
            ("Blues", &["Slow blues", "Rock and roll beat"]),
        ] {
            for kind in kinds {
                let (p, _) = make(json!({"style": style, "kind": kind, "seed": 2}));
                assert!((20.0..=150.0).contains(&p.bpm), "{kind}: {}", p.bpm);
            }
        }
    }

    #[test]
    fn names_say_how_loud_a_track_should_be() {
        assert_eq!(target("Kick", None), Some(-16.5));
        assert_eq!(target("My 808", None), target("bass", None));
        assert_eq!(target("Upright piano", None), target("chords", None));
        assert_eq!(target("Thing", None), None);
    }

    #[test]
    fn tracks_are_judged_where_they_play() {
        let mut p = Project::demo();
        // A ride that plays only from bar 12, and one hit at the end of the stretch before.
        let ride = p.add_channel("Ride", Instrument::Drum(Drum::new(DrumKind::Ride)));
        let i = p.channels[ride].insert;
        let pat = p.add_pattern();
        p.patterns[pat].notes[ride] = (0..8).map(|s| Note::new(s * 2 * STEP, STEP, 60, 0.8)).collect();
        p.clips.push(Clip::new(pat, 5, 7 * BAR, BAR));
        p.clips.push(Clip::new(pat, 5, 12 * BAR, 8 * BAR));
        let (at, by) = stretches(&p, (0.0, 8.0), &[1, i, 30]);
        assert_eq!((at[0], by[&1]), ((0.0, 8.0), 0));
        assert_eq!(at[by[&i]], (12.0, 20.0));
        assert_eq!(by[&30], 0, "a bus without channels goes by the main stretch");
        let idle = p.add_channel("Idle", Instrument::Synth(Synth::default()));
        let idle = p.channels[idle].insert;
        assert!(!stretches(&p, (0.0, 8.0), &[idle]).1.contains_key(&idle), "a track that never plays is left alone");
    }
}
