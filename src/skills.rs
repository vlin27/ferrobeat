//! What an AI needs to know to make music here, for one that has never connected before. Some skills
//! are written by hand (src/skills/*.md); one for each genre and one for words such as "dark" are put
//! together from genres.json and styles.json. A genre's song types and the words are recipes: they
//! say which knobs to turn, and `apply_recipe` and `start_song` can turn them.

use crate::model::*;
use crate::presets::Preset;
use crate::sounds::effect_with;
use crate::styles::{self, Style};
use crate::tools;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// Knobs to turn on one track, or on a group of them.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Turn {
    /// A track or part such as Kick or bass, or one of the groups drums, music, reverb and master.
    track: String,
    #[serde(default)]
    sound: Map<String, Value>,
    /// Effect settings, as in set_mixer. "duck_from" is the name of a track.
    #[serde(default)]
    fx: Map<String, Value>,
    why: String,
}

/// A song type or a word for a feeling.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub name: String,
    also: Vec<String>,
    means: String,
    /// For a word: the skill it is told in, one of GROUPS.
    #[serde(default)]
    group: String,
    /// Percent faster or slower than the genre's usual tempo, in a new song without a tempo of its own.
    #[serde(default)]
    pub tempo: f64,
    /// Arguments for start_song that are used unless the caller gives their own.
    #[serde(default)]
    start: Map<String, Value>,
    /// Drum rows that replace the style's in a new song. An empty row leaves the drum out.
    #[serde(default)]
    pub drums: BTreeMap<String, String>,
    /// The same for the rhythm of bass, chords and so on.
    #[serde(default)]
    pub rows: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    turn: Vec<Turn>,
    /// Decibels above or below the usual level.
    #[serde(default)]
    levels: BTreeMap<String, f64>,
    /// Finished loudness in LUFS, where it is not the genre's usual one.
    #[serde(default)]
    pub loudness: Option<f64>,
    /// What is left to do by hand.
    #[serde(default)]
    then: String,
    /// The bass is meant to growl. Without this, a synthetic bass starts clean.
    #[serde(default)]
    pub grit: bool,
    /// Takes the buzz out of the sound itself, as far as its own settings allow.
    #[serde(default)]
    clean: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Genre {
    style: String,
    defines: Vec<String>,
    /// Details a person could add to a short request, in plain words.
    details: Vec<String>,
    kinds: Vec<Recipe>,
    avoid: Vec<String>,
    check: Vec<String>,
}
#[derive(Deserialize)]
struct Book {
    words: Vec<Recipe>,
    genres: Vec<Genre>,
}
static BOOK: LazyLock<Book> =
    LazyLock::new(|| serde_json::from_str(include_str!("genres.json")).expect("the built-in genres are valid"));

/// The recipe whose longest name appears in the text, and how long that name is.
fn best<'a>(all: impl Iterator<Item = &'a Recipe>, text: &str) -> Option<(&'a Recipe, usize)> {
    let text = styles::words(text);
    let long = |r: &Recipe| {
        let names = r.also.iter().chain([&r.name]).map(|n| styles::words(n));
        names.filter(|n| text.contains(n.as_str())).map(|n| n.len()).max()
    };
    all.filter_map(|r| Some((r, long(r)?))).max_by_key(|x| x.1)
}
/// How much of the text names a song type of this style.
pub fn score(style: &str, text: &str) -> usize {
    BOOK.genres.iter().find(|g| g.style == style).and_then(|g| best(g.kinds.iter(), text)).map_or(0, |x| x.1)
}
fn kinds(style: &Style) -> &'static [Recipe] {
    BOOK.genres.iter().find(|g| g.style == style.name).map_or(&[], |g| &g.kinds)
}
fn names(r: &[Recipe]) -> String {
    r.iter().map(|r| r.name.as_str()).collect::<Vec<_>>().join(", ")
}
/// Whether the text says this word or another name for it.
pub fn says(word: &str, text: &str) -> bool {
    BOOK.words.iter().find(|w| w.name == word).is_some_and(|w| best([w].into_iter(), text).is_some())
}
fn word(text: &str) -> Result<&'static Recipe, String> {
    best(BOOK.words.iter(), text)
        .map(|x| x.0)
        .ok_or_else(|| format!("'{text}' is not a word with settings here. Use: {}", names(&BOOK.words)))
}

/// The recipes that a call of start_song asks for: its song type first, then the words.
pub fn asked(style: &Style, a: &Value) -> Result<Vec<&'static Recipe>, String> {
    let all = kinds(style);
    // A subgenre or mood given as the song type has already become the style.
    let own_name =
        |k: &String| style.called(k) || style.mood.as_ref().is_some_and(|m| m.eq_ignore_ascii_case(k.trim()));
    let kind = match tools::arg::<String>(a, "kind")? {
        Some(k) => match best(all.iter(), &k) {
            None if !own_name(&k) => {
                return Err(format!(
                    "'{k}' is not a song type of {}. Use: {}, or leave it out",
                    style.name,
                    names(all)
                ));
            }
            found => found,
        },
        None => best(all.iter(), &tools::need::<String>(a, "style")?),
    };
    let words = tools::arg::<Vec<String>>(a, "words")?.unwrap_or_default();
    kind.map(|k| Ok(k.0)).into_iter().chain(words.iter().map(|w| word(w))).collect()
}

pub fn is_kind(style: &Style, r: &Recipe) -> bool {
    kinds(style).iter().any(|k| std::ptr::eq(k, r))
}

/// The arguments of start_song with what the recipes add. The caller's own always win.
pub fn fill(a: &Value, recipes: &[&Recipe]) -> Value {
    let given = a.as_object().cloned().unwrap_or_default();
    let mut out = Map::new();
    let mut without: BTreeSet<String> = BTreeSet::new();
    let list = |v: Option<&Value>| -> Vec<String> {
        let all = v.and_then(Value::as_array).into_iter().flatten();
        all.filter_map(|x| Some(x.as_str()?.trim().to_lowercase())).collect()
    };
    for from in recipes.iter().map(|r| &r.start).chain([&given]) {
        for (k, v) in from {
            match (k.as_str(), v.as_object()) {
                ("without", _) => without.extend(list(Some(v))),
                ("sounds", Some(new)) => {
                    // Asking for a part's sound means wanting the part.
                    new.keys().for_each(|p| _ = without.remove(&p.to_lowercase()));
                    let all = out.entry(k.clone()).or_insert_with(|| json!({}));
                    all.as_object_mut().into_iter().for_each(|m| m.extend(new.clone()));
                }
                _ => drop(out.insert(k.clone(), v.clone())),
            }
        }
    }
    without.extend(list(given.get("without")));
    if !without.is_empty() || given.contains_key("without") {
        // Something that is not a list is left for start_song to refuse.
        let odd = given.get("without").filter(|v| !v.is_array());
        out.insert("without".into(), odd.cloned().unwrap_or_else(|| json!(without)));
    }
    // Own chords, or a key such as "A minor", already say which scale it is.
    let key = given.get("key").and_then(Value::as_str).unwrap_or("").trim().to_lowercase();
    let says = key.ends_with('m') || key.ends_with("min") || key.ends_with("maj") || key.ends_with("or");
    if !given.contains_key("scale") && (says || given.contains_key("chords")) {
        out.remove("scale");
    }
    Value::Object(out)
}

/// The tracks a recipe means, as channel and insert. The reverb and the master have no channel.
fn tracks(p: &Project, track: &str) -> Vec<(Option<usize>, usize)> {
    let insert = |name: &str| p.inserts.iter().skip(1).position(|x| x.name.eq_ignore_ascii_case(name)).map(|i| i + 1);
    let t = track.to_lowercase();
    if t == "master" {
        return vec![(None, 0)];
    }
    if t == "reverb" {
        return insert("Reverb").map(|i| (None, i)).into_iter().collect();
    }
    let all = || p.channels.iter().enumerate().map(|(i, c)| (i, c.insert, c.name.as_str()));
    let these = |f: &dyn Fn(&str) -> bool| -> Vec<_> {
        all().filter(|c| c.1 > 0 && f(c.2)).map(|c| (Some(c.0), c.1)).collect()
    };
    let exact = these(&|n| n.eq_ignore_ascii_case(track));
    if !exact.is_empty() {
        return exact;
    }
    let role = |n: &str| styles::role(n).unwrap_or("").to_lowercase();
    const MUSIC: [&str; 5] = ["chords", "pad", "strings", "pluck", "lead"];
    const NOT_DRUMS: [&str; 7] = ["", "bass", "riser", "impact", "reverb", "vinyl", "crash"];
    match t.as_str() {
        "music" => these(&|n| MUSIC.contains(&role(n).as_str())),
        "drums" => these(&|n| !MUSIC.contains(&role(n).as_str()) && !NOT_DRUMS.contains(&role(n).as_str())),
        _ => {
            let alike = these(&|n| role(n) == t);
            // The clean sub under a bass stays clean.
            let sub =
                |c: &(Option<usize>, usize)| c.0.is_some_and(|i| p.channels[i].name.to_lowercase().starts_with("sub"));
            let rest: Vec<_> = alike.iter().copied().filter(|c| !sub(c)).collect();
            if rest.is_empty() { alike } else { rest }
        }
    }
}

fn fx_now(p: &Project, insert: usize, setting: &str) -> Value {
    let Some(kind) = effect_with(setting) else { return Value::Null };
    if setting == kind.switch() {
        return json!(p.inserts[insert].fx.iter().any(|s| s.effect.kind() == kind && s.on));
    }
    let Some(s) = p.inserts[insert].fx.iter().find(|s| s.effect.kind() == kind && s.on) else { return json!("off") };
    let v = json!(s.effect);
    let set = v.as_object().and_then(|o| o.values().next()).and_then(|v| v.get(setting));
    tidy(set.cloned().unwrap_or(Value::Null))
}
fn sound_now(p: &Project, channel: usize, setting: &str) -> Value {
    let v = json!(p.channels[channel].instrument);
    let set = v.as_object().and_then(|o| o.values().next()).and_then(|v| v.get(setting));
    tidy(set.cloned().unwrap_or(Value::Null))
}
fn tidy(v: Value) -> Value {
    v.as_f64().map_or(v, |x| json!((x * 1e4).round() / 1e4))
}

/// Turns the knobs of a recipe. Returns what changed, and what could not be turned.
pub fn turn(p: &mut Project, r: &Recipe, only: Option<&[String]>, own: &[Preset]) -> (Vec<Value>, Vec<String>) {
    let (mut done, mut skipped, mut failed) = (vec![], vec![], vec![]);
    let wanted = |i: usize, c: Option<usize>, p: &Project| {
        let name = c.map_or(p.inserts[i].name.as_str(), |c| p.channels[c].name.as_str());
        let is = |o: &String| {
            o.eq_ignore_ascii_case(name)
                || (i == 0 && o.eq_ignore_ascii_case("master"))
                || tracks(p, o).iter().any(|t| t.1 == i)
        };
        only.is_none_or(|o| o.iter().any(is))
    };
    let word = BOOK.words.iter().any(|w| std::ptr::eq(w, r));
    for t in &r.turn {
        let found = tracks(p, &t.track);
        if found.is_empty() {
            skipped.push(format!("There is no {} track", t.track));
        }
        let mut seen = BTreeSet::new();
        for (channel, insert) in found {
            if !wanted(insert, channel, p) {
                continue;
            }
            let name = channel.map_or(p.inserts[insert].name.clone(), |c| p.channels[c].name.clone());
            let mut set = |p: &mut Project, k: &str, tool: &str, args: Value, now: &dyn Fn(&Project) -> Value| {
                let before = now(p);
                match tools::edit(p, tool, &args, own) {
                    Some(Ok(_)) => {
                        let after = now(p);
                        if before != after {
                            done.push(json!({"track": name, "knob": k, "was": before, "is": after, "why": t.why}));
                        }
                    }
                    Some(Err(e)) => failed.push(format!("{name}, {k}: {e}")),
                    None => {}
                }
            };
            // The buzz starts in the sound itself, so it is taken out there first.
            let clean = channel.filter(|_| r.clean).and_then(|c| styles::clean(&p.channels[c].sound));
            for (k, v) in clean.into_iter().flatten() {
                let Some(c) = channel else { continue };
                if sound_now(p, c, k).as_f64().is_some_and(|is| v.as_f64().is_some_and(|new| new < is)) {
                    let args = json!({"channel": c, "settings": {k: v}});
                    set(p, k, "set_channel", args, &|p| sound_now(p, c, k));
                }
            }
            for (k, v) in &t.sound {
                let Some(c) = channel else { continue };
                let args = json!({"channel": c, "settings": {k: v}});
                set(p, k, "set_channel", args, &|p| sound_now(p, c, k));
            }
            if !seen.insert(insert) {
                continue; // several drums can share an insert
            }
            let mut fx = t.fx.clone();
            if let Some(from) = fx.get("duck_from").and_then(Value::as_str) {
                match tracks(p, from).first().filter(|x| x.1 != insert) {
                    Some(x) => drop(fx.insert("duck_from".into(), json!(x.1))),
                    None => {
                        skipped.push(format!("{name}: there is no {from} to duck it with"));
                        fx.retain(|k, _| !k.starts_with("duck"));
                    }
                }
            }
            for (k, v) in &fx {
                let moved = p.curves.iter().any(|c| matches!(&c.target, crate::auto::Target::Insert { insert: i, setting } if *i == insert && setting.rsplit(['.', ':', '/']).next() == Some(k)));
                if moved {
                    skipped.push(format!("{name}, {k}: automation moves this knob, so change its curve instead"));
                    continue;
                }
                // Two recipes in a row, such as a dull song type and then "dark": the stronger cut stays.
                let now = fx_now(p, insert, k);
                let weaker =
                    match (k.strip_suffix("_freq").map(|band| fx_now(p, insert, band)), now.as_f64(), v.as_f64()) {
                        (Some(cut), Some(is), Some(new)) => {
                            (cut == "HighCut" && new > is) || (cut == "LowCut" && new < is)
                        }
                        (None, Some(is), Some(new)) => {
                            // A song type may soften its genre's pump, but a word must not undo a song type.
                            let deep = word && ["duck", "shaper_attack", "shaper_sustain"].contains(&k.as_str());
                            (k == "width" && new > 1.0 && new < is) || (deep && new * is > 0.0 && new.abs() < is.abs())
                        }
                        _ => false,
                    };
                if weaker {
                    continue;
                }
                let mut args = json!({"insert": insert, "fx": {k: v}});
                // A knob does nothing while its effect is off.
                if let Some(kind) = effect_with(k).filter(|x| x.switch() != k) {
                    args["fx"][kind.switch()] = json!(true);
                }
                set(p, k, "set_mixer", args, &|p| fx_now(p, insert, k));
            }
        }
    }
    skipped.extend(failed);
    (done, skipped)
}

/// Decibels to add to the usual level of each insert, by its name.
pub fn levels(p: &Project, recipes: &[&Recipe], style: &Style) -> BTreeMap<String, f64> {
    let mut out: BTreeMap<String, f64> = BTreeMap::new();
    for (track, db) in recipes.iter().flat_map(|r| &r.levels) {
        for i in moved(p, track, *db) {
            let name = &p.inserts[i].name;
            if let Some(usual) = styles::target(name, Some(style)) {
                *out.entry(name.clone()).or_insert(usual) += db;
            }
        }
    }
    out
}
fn inserts(p: &Project, track: &str) -> BTreeSet<usize> {
    let mut all: BTreeSet<usize> = tracks(p, track).into_iter().map(|t| t.1).collect();
    if track.eq_ignore_ascii_case("bass") {
        all.extend(tracks(p, "sub").into_iter().map(|t| t.1)); // the two move together
    }
    all
}

/// The inserts a change of level is for. A louder bass is one that is heard better, so the sub stays:
/// more of it only eats the room the rest needs. A quieter bass takes the sub along.
fn moved(p: &Project, track: &str, db: f64) -> BTreeSet<usize> {
    let mut all = inserts(p, track);
    if db > 0.0 && track.eq_ignore_ascii_case("bass") {
        let loud: BTreeSet<usize> = tracks(p, track).into_iter().map(|t| t.1).collect();
        all.retain(|i| loud.contains(i));
    }
    all
}

/// What start_song tells about the recipes it used.
pub fn by_hand(recipes: &[&Recipe]) -> Vec<String> {
    recipes.iter().filter(|r| !r.then.is_empty()).map(|r| r.then.clone()).collect()
}

/// The tool apply_recipe: turns the knobs of a song type or a word on the open song.
pub fn apply(p: &mut Project, a: &Value, own: &[Preset]) -> Result<Value, String> {
    tools::no_strangers(a, &["recipe", "tracks"])?;
    let name: String = tools::need(a, "recipe")?;
    let only: Option<Vec<String>> = tools::arg(a, "tracks")?;
    if let Some(t) = only.iter().flatten().find(|t| inserts(p, t).is_empty()) {
        return Err(format!("There is no track '{t}'. Use names from get_song, or drums, music, reverb or master."));
    }
    let (w, k) = (best(BOOK.words.iter(), &name), best(BOOK.genres.iter().flat_map(|g| &g.kinds), &name));
    let r = match (w, k) {
        (Some(w), Some(k)) => (if k.1 > w.1 { k } else { w }).0,
        (Some(x), None) | (None, Some(x)) => x.0,
        _ => {
            return Err(format!(
                "There is no recipe '{name}'. Words: {}. Song types are listed in each genre's skill, from get_skill.",
                names(&BOOK.words)
            ));
        }
    };
    let (mut done, skipped) = turn(p, r, only.as_deref(), own);
    if let (None, Some(s)) = (&only, r.start.get("swing").and_then(Value::as_f64)) {
        let was = p.swing;
        p.swing = s as f32;
        if p.swing != was {
            done.push(json!({"track": "song", "knob": "swing", "was": tidy(json!(was)), "is": s, "why": r.means}));
        }
    }
    for (track, db) in &r.levels {
        for i in moved(p, track, *db) {
            let named = |o: &String| inserts(p, o).contains(&i);
            if only.as_ref().is_some_and(|o| !o.iter().any(named)) {
                continue;
            }
            let x = &mut p.inserts[i];
            let was = x.volume;
            x.volume = (was * 10f32.powf(*db as f32 / 40.0)).clamp(0.0, 1.25);
            if x.volume != was {
                done.push(
                    json!({"track": x.name, "knob": "volume", "was": tidy(json!(was)), "is": tidy(json!(x.volume)),
                    "why": format!("{db:+} dB")}),
                );
            }
        }
    }
    // Some words are about form, speed or notes, which no knob can turn.
    if done.is_empty() && !(r.turn.is_empty() && r.levels.is_empty() && !r.then.is_empty()) {
        return Err(format!("{} changed nothing here. {}", r.name, skipped.join(". ")));
    }
    let mut out =
        json!({"done": format!("Applied {}", r.name), "means": r.means, "turned": done, "not_turned": skipped});
    if !r.then.is_empty() {
        out["by_hand"] = json!(r.then);
    }
    let mut rest: Map<_, _> = r
        .start
        .iter()
        .filter(|(k, _)| !["energy", "brightness", "swing"].contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if r.tempo != 0.0 {
        rest.insert("tempo".into(), json!(format!("{:+}%", r.tempo)));
    }
    if !rest.is_empty() {
        out["also_typical"] = json!(rest);
    }
    Ok(out)
}

// ---- the skills as text ----

pub struct Skill {
    pub name: String,
    pub description: String,
    /// The whole SKILL.md, with its front matter.
    pub text: String,
}
impl Skill {
    pub fn uri(&self) -> String {
        format!("skill://ferrobeat/{}/SKILL.md", self.name)
    }
    /// How the skills extension of MCP describes a skill.
    pub fn entry(&self) -> Value {
        let digest: String = Sha256::digest(self.text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        json!({"uri": self.uri(), "frontmatter": {"name": self.name, "description": self.description},
            "resources": [{"uri": self.uri(), "digest": format!("sha256:{digest}"), "size": self.text.len()}]})
    }
    fn body(&self) -> &str {
        self.text.splitn(3, "---\n").nth(2).unwrap_or(&self.text).trim_start()
    }
}

const WRITTEN: [&str; 5] = [
    include_str!("skills/make-a-song.md"),
    include_str!("skills/change-a-song.md"),
    include_str!("skills/mix-and-check.md"),
    include_str!("skills/write-by-hand.md"),
    include_str!("skills/use-samples.md"),
];

pub static SKILLS: LazyLock<Vec<Skill>> = LazyLock::new(|| {
    let field = |t: &str, k: &str| {
        t.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(": ")).unwrap_or_default().trim().to_string()
    };
    // Git may check files out with Windows line ends, and the size and digest must not depend on that.
    let written = WRITTEN.iter().map(|t| t.replace("\r\n", "\n"));
    let mut all: Vec<Skill> = written
        .map(|text| Skill { name: field(&text, "name"), description: field(&text, "description"), text })
        .collect();
    all.extend(GROUPS.map(words_skill));
    all.extend(BOOK.genres.iter().filter_map(|g| {
        let s = styles::named(&g.style)?;
        s.mood.is_none().then(|| genre_skill(g, s))
    }));
    all
});

fn skill(name: String, description: String, body: String) -> Skill {
    let text = format!("---\nname: {name}\ndescription: {}\n---\n{body}", json!(description));
    Skill { name, description, text }
}
fn slug(name: &str) -> String {
    let plain: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    plain.split('-').filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-")
}
/// The skill of a style. A mood is told in the skill of its genre.
fn genre_name(s: &Style) -> String {
    let name = s.mood.as_ref().and(s.of.as_ref()).unwrap_or(&s.name);
    format!("genre-{}", slug(name))
}

fn plain(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(plain).collect::<Vec<_>>().join(", "),
        Value::Object(o) => o.iter().map(|(k, v)| format!("{k} = {}", plain(v))).collect::<Vec<_>>().join(", "),
        v => v.to_string(),
    }
}
fn settings(m: &Map<String, Value>) -> String {
    m.iter().map(|(k, v)| format!("`{k}` {}", plain(v))).collect::<Vec<_>>().join(", ")
}
/// A recipe as a list of what it sets and why.
fn recipe(r: &Recipe) -> String {
    let mut s = format!("{}.", r.means.trim_end_matches('.'));
    if !r.also.is_empty() {
        s += &format!(" Also called: {}.", r.also.join(", "));
    }
    s += "\n";
    if !r.start.is_empty() {
        s += &format!("- new song starts with: {}\n", settings(&r.start));
    }
    if r.tempo != 0.0 {
        s += &format!("- tempo: {:+}%\n", r.tempo);
    }
    for (n, row) in &r.drums {
        s += &if row.is_empty() { format!("- no {n}\n") } else { format!("- {n} row: `{row}`\n") };
    }
    for (n, rows) in &r.rows {
        s += &format!("- {n} rhythm: `{}`\n", rows.join("` or `"));
    }
    for t in &r.turn {
        for (what, m) in [("sound", &t.sound), ("effects", &t.fx)] {
            if !m.is_empty() {
                s += &format!("- {}, {what}: {}. {}\n", t.track, settings(m), t.why);
            }
        }
    }
    if !r.levels.is_empty() {
        let all: Vec<_> = r.levels.iter().map(|(k, v)| format!("{k} {v:+} dB")).collect();
        s += &format!("- levels: {}\n", all.join(", "));
    }
    if let Some(l) = r.loudness {
        s += &format!("- finished loudness: {l} LUFS\n");
    }
    if !r.then.is_empty() {
        s += &format!("- by hand: {}\n", r.then);
    }
    s
}

/// The skills that tell the words: name, title and what they are about.
const GROUPS: [(&str, &str, &str); 5] = [
    (
        "sound-words",
        "Words for a sound",
        "What words such as warm, punchy, metallic, lo-fi, muddy or cheap mean as settings, and which knobs they turn.",
    ),
    (
        "mood-words",
        "Words for a mood",
        "What moods such as dark, sad, dreamy, romantic, eerie or rainy change in a song: tempo, scale, chords, notes and knobs.",
    ),
    (
        "groove-words",
        "Words for energy and groove",
        "What words such as driving, rolling, laid-back, hypnotic, busy or tight change in the drums and the bass.",
    ),
    (
        "era-and-space-words",
        "Words for an era or a room",
        "What makes a song sound like the 60s to the 2020s, or as if it is in a small room, a hall or far away.",
    ),
    (
        "structure-words",
        "Words for the form of a song",
        "How to make a song shorter, longer, loopable or less repetitive, with a bigger drop, another intro or another ending.",
    ),
];
fn group(r: &Recipe) -> &str {
    if r.group.is_empty() { GROUPS[0].0 } else { &r.group }
}

fn words_skill((name, title, about): (&str, &str, &str)) -> Skill {
    let mut b = format!(
        "# {title}\n\nEach word is a recipe: `apply_recipe` turns these knobs on the open song, and `words` in `start_song` \
         uses them for a new one. Combine two or three at most. If two words pull apart, such as dark and bright, ask which matters more. \
         \"music\" means chords, pad, strings, pluck and lead together. A word changes a song of any genre and is never a genre itself. \
         More words: {}.\n\n",
        GROUPS.iter().filter(|g| g.0 != name).map(|g| format!("`{}`", g.0)).collect::<Vec<_>>().join(", ")
    );
    for w in BOOK.words.iter().filter(|w| group(w) == name) {
        b += &format!("## {}\n{}\n", w.name, recipe(w));
    }
    skill(name.into(), about.into(), b)
}

fn genre_skill(g: &Genre, s: &Style) -> Skill {
    let list = |v: &[String]| v.iter().map(|x| format!("- {x}\n")).collect::<String>();
    let mut b = format!("# {}\n\n{}.\n\n## What makes it this genre\n{}\n", g.style, s.about(), list(&g.defines));
    if let Some(of) = &s.of {
        b += &format!("This is a subgenre of {of}, with its own drums, chords and sounds.\n\n");
    }
    for sub in styles::subgenres(s) {
        b += &format!("Its subgenre {} has its own skill, `{}`: {}.\n\n", sub.name, genre_name(sub), sub.about());
    }
    b += &format!("## Starting point\n{}\n", s.facts());
    b += "## Song types\nGive one as `kind` in `start_song`, or as `recipe` in `apply_recipe` for a song that is open. \
          All the settings below are then made for you. They are starting points, not rules: move them when the person's words ask for it.\n\n";
    for k in &g.kinds {
        b += &format!("### {}\n{}\n", k.name, recipe(k));
    }
    for m in styles::moods(s) {
        let Some(d) = BOOK.genres.iter().find(|x| x.style == m.name) else { continue };
        let mood = m.mood.as_deref().unwrap_or("");
        b += &format!(
            "## The mood {mood}\n{}. This is a mood of {}, not a genre of its own. It changes the drums, bass, chords and sounds, \
             so give `start_song` the `style` \"{}\", or this genre with \"{mood}\" in `words`. For a song that is open, use the word {mood}.\n\n{}\n{}\n",
            m.about(),
            g.style,
            m.name,
            list(&d.defines),
            m.facts()
        );
        for k in &d.kinds {
            b += &format!("### {}\n{}\n", k.name, recipe(k));
        }
        b += &format!("Avoid in this mood:\n{}\nCheck in this mood:\n{}", list(&d.avoid), list(&d.check));
        b += &format!("- Usual loudness: about {} LUFS.\n\nDetails to suggest:\n{}\n", m.loudness(), list(&d.details));
    }
    b += &format!("## Avoid\n{}\n## Check at the end\n{}", list(&g.avoid), list(&g.check));
    b += &format!("- Usual loudness: about {} LUFS.\n\n", s.loudness());
    b += "## Details worth asking for\nIf the request says little, suggest once that the person describes more, and show three or four of these as \
          examples they can copy or change, in their language. Leave out what they already said. If they are happy with little, build from what there is and tell them what you chose.\n\n";
    b += &list(&g.details);
    b += &format!(
        "\nWhat the answers decide:\n- kind, one of {}. Describe them, since few people know the names.\n{}",
        names(&g.kinds),
        s.questions_text()
    );
    b += &format!(
        "\n## Then\n`start_song` with `style` \"{}\", the `kind`, `words` for the mood and the `brief`. Do what `by_hand` in its answer says, \
         then follow the skills `make-a-song` and `mix-and-check`. `get_style` has this genre's chords, drum rows and rhythms for writing by hand.\n",
        g.style
    );
    let kinds = names(&g.kinds);
    let what = format!(
        "How to make {} in Ferrobeat: {}. Song types: {kinds}. Knob settings, what to avoid, what to ask and check.",
        g.style,
        s.about()
    );
    skill(genre_name(s), what, b)
}

/// The tool get_skill.
pub fn get(a: &Value) -> Result<Value, String> {
    tools::no_strangers(a, &["name"])?;
    let index = || SKILLS.iter().map(|s| json!({"name": s.name, "about": s.description})).collect::<Vec<_>>();
    let Some(asked) = tools::arg::<String>(a, "name")? else {
        return Ok(
            json!({"start_with": "make-a-song for new music, change-a-song for the open song", "skills": index()}),
        );
    };
    if let Some(s) = SKILLS.iter().find(|s| s.name == slug(&asked)) {
        return Ok(json!({"name": s.name, "skill": s.body()}));
    }
    if let Some(s) = styles::find(&asked) {
        let name = genre_name(s);
        let found = SKILLS.iter().find(|x| x.name == name).ok_or("That genre has no skill yet. Use get_style.")?;
        let mut v = json!({"name": name, "skill": found.body()});
        let mut note = vec![];
        if let Some((k, _)) = best(kinds(s).iter(), &asked) {
            note.push(format!("'{asked}' is the song type {}. Use it as 'kind'.", k.name));
        }
        if let Some(m) = &s.mood {
            note.push(format!("Use the part 'The mood {m}' and give start_song the style '{}'.", s.name));
        }
        // What is left of the request once the genre is known, such as 90s or dark.
        let text = styles::words(&asked);
        let has = |r: &&Recipe| {
            s.mood.as_ref() != Some(&r.name) && r.also.iter().chain([&r.name]).any(|n| text.contains(&styles::words(n)))
        };
        let more: Vec<_> = BOOK.words.iter().filter(has).map(|r| format!("\"{}\"", r.name)).collect();
        if !more.is_empty() {
            note.push(format!(
                "Give start_song 'words': [{}] too. The skills {} say what they do.",
                more.join(", "),
                GROUPS.map(|g| g.0).join(", ")
            ));
        }
        if !note.is_empty() {
            v["song_type"] = json!(note.join(" "));
        }
        return Ok(v);
    }
    if let Ok(w) = word(&asked) {
        let mut v = get(&json!({"name": group(w)}))?;
        if !w.name.eq_ignore_ascii_case(asked.trim()) {
            let genre = |g: &&Genre| styles::named(&g.style).is_some_and(|s| s.mood.is_none());
            let all: Vec<_> = BOOK.genres.iter().filter(genre).map(|g| g.style.as_str()).collect();
            v["song_type"] = json!(format!(
                "No genre was recognised in '{asked}', only a word for the feeling, so here is what the words do. For a new song, call this again with the nearest genre: {}.",
                all.join(", ")
            ));
        }
        return Ok(v);
    }
    let all: Vec<_> = SKILLS.iter().map(|s| s.name.as_str()).collect();
    Err(format!(
        "There is no skill for '{asked}'. For a genre that is missing, take the nearest. There are: {}",
        all.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(args: Value) -> (Project, Value) {
        let mut p = Project::demo();
        let mut a = args.clone();
        a["brief"] = json!("just make it");
        a["seed"] = json!(3);
        let r = tools::edit(&mut p, "start_song", &a, &[]).unwrap().unwrap_or_else(|e| panic!("{args}: {e}"));
        (p, r)
    }

    #[test]
    fn every_genre_has_a_skill() {
        assert_eq!(
            SKILLS.len(),
            WRITTEN.len() + GROUPS.len() + styles::all().iter().filter(|s| s.mood.is_none()).count(),
            "a style without a skill, or the reverse"
        );
        for w in &BOOK.words {
            assert!(GROUPS.iter().any(|g| g.0 == group(w)), "{}: no skill {}", w.name, w.group);
        }
        for g in &BOOK.genres {
            assert!(g.details.len() >= 5, "{} has too few examples to show", g.style);
        }
        let mut seen = BTreeSet::new();
        for s in SKILLS.iter() {
            assert!(seen.insert(&s.name), "{} twice", s.name);
            assert!(!s.name.is_empty() && s.name.len() <= 64 && s.name == slug(&s.name), "{}", s.name);
            assert!((20..=1024).contains(&s.description.len()), "{}", s.name);
            assert!(s.text.starts_with("---\nname: ") && s.body().starts_with("# "), "{}", s.name);
            assert!(s.text.len() < 17_000, "{} is too long to read in one go: {}", s.name, s.text.len());
        }
    }

    /// All that is wrong at once, since a new genre can bring many mistakes.
    fn none(wrong: Vec<String>) {
        assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }

    #[test]
    fn names_lead_to_one_recipe() {
        let (mut seen, mut wrong) = (BTreeSet::new(), vec![]);
        for g in &BOOK.genres {
            for k in &g.kinds {
                for n in k.also.iter().chain([&k.name]) {
                    let s = styles::find(n).unwrap_or_else(|| panic!("{n} leads nowhere"));
                    let found = best(kinds(s).iter(), n).map(|b| &b.0.name);
                    if s.name != g.style || found != Some(&k.name) {
                        wrong.push(format!("'{n}' of {}, {} leads to {}, {found:?}", g.style, k.name, s.name));
                    }
                    if !seen.insert(n.to_lowercase()) {
                        wrong.push(format!("'{n}' of {}, {} is used twice", g.style, k.name));
                    }
                }
            }
        }
        for w in &BOOK.words {
            for n in w.also.iter().chain([&w.name]) {
                if word(n).map_or(true, |x| x.name != w.name) || !seen.insert(n.to_lowercase()) {
                    wrong.push(format!("'{n}' of the word {} means something else too", w.name));
                }
            }
        }
        none(wrong);
    }

    /// Every knob of every song type exists, is in range and does something on the song it is for.
    #[test]
    fn every_song_type_turns_its_knobs() {
        let mut wrong = vec![];
        for (g, k) in BOOK.genres.iter().flat_map(|g| g.kinds.iter().map(move |k| (g, k))) {
            let mut say = |s: String| wrong.push(format!("{}, {}: {s}", g.style, k.name));
            for seed in [3, 4] {
                let mut p = Project::demo();
                let args = json!({"style": g.style, "kind": k.name, "brief": "just make it", "seed": seed});
                let r = match tools::edit(&mut p, "start_song", &args, &[]).unwrap() {
                    Ok(r) => r,
                    Err(e) => {
                        say(e);
                        break;
                    }
                };
                if r["kind"] != json!(k.name) {
                    say(format!("made {}", r["kind"]));
                }
                r["not_turned"].as_array().unwrap().iter().for_each(|n| say(n.to_string()));
                if !k.turn.is_empty() && r["turned"] == json!([]) {
                    say("turned nothing".into());
                }
                k.levels.keys().filter(|t| inserts(&p, t).is_empty()).for_each(|t| say(format!("has no {t}")));
                if k.tempo != 0.0 || !k.group.is_empty() {
                    say("tempo and group are for words".into());
                }
                k.start.keys().filter(|n| !styles::START_ARGS.contains(&n.as_str())).for_each(|n| say(n.clone()));
                for (n, row) in &k.drums {
                    if ![0, 16, 32].contains(&row.len()) || row.is_empty() == p.channels.iter().any(|c| c.name == *n) {
                        say(format!("the row of {n}"));
                    }
                }
                if !k.rows.values().flatten().all(|r| [16, 32].contains(&r.len())) {
                    say("rows have 16 or 32 steps".into());
                }
            }
        }
        none(wrong);
    }

    #[test]
    fn every_word_works_on_any_song() {
        let mut wrong = vec![];
        for style in ["Dark liquid", "House", "Lo-fi", "Trap", "Ambient", "Jazz", "Orchestral"] {
            let (song, _) = start(json!({"style": style}));
            for w in &BOOK.words {
                let mut p = song.clone();
                match tools::edit(&mut p, "apply_recipe", &json!({"recipe": w.name}), &[]).unwrap() {
                    Ok(r) => {
                        for s in r["not_turned"].as_array().unwrap().iter().filter_map(Value::as_str) {
                            if !s.starts_with("There is no") && !s.contains("there is no") {
                                wrong.push(format!("{style}, {}: {s}", w.name));
                            }
                        }
                    }
                    // Nothing to do for a drum the song does not have.
                    Err(e) if e.contains("There is no Hat track") => {}
                    Err(e) => wrong.push(format!("{style}: {e}")),
                }
                start(json!({"style": style, "words": [w.name]}));
            }
        }
        none(wrong);
    }

    #[test]
    fn own_wishes_win_over_a_recipe() {
        let (p, r) =
            start(json!({"style": "neurofunk", "bpm": 170, "words": ["dark"], "sounds": {"strings": "Cello"}}));
        assert_eq!((r["kind"].as_str(), p.bpm), (Some("Neurofunk"), 170.0));
        assert_eq!(r["style"], "Drum and bass");
        let (_, r) = start(json!({"style": "House", "kind": "Piano house beat", "key": "A minor"}));
        assert_eq!(r["key"], "A minor");
        let (p, _) =
            start(json!({"style": "Drum and bass", "kind": "Roller", "sounds": {"pluck": "Harp"}, "without": ["pad"]}));
        let has = |n: &str| p.channels.iter().any(|c| c.name == n);
        assert!(has("Pluck") && !has("Pad") && !has("Strings"));
        let mut p = Project::demo();
        let bad = json!({"style": "House", "kind": "Neurofunk", "brief": "x"});
        assert!(tools::edit(&mut p, "start_song", &bad, &[]).unwrap().unwrap_err().contains("Tech house"));
    }

    #[test]
    fn a_mood_moves_the_tempo_inside_the_genre() {
        let bpm = |a: Value| start(a).0.bpm;
        let usual = bpm(json!({"style": "House"}));
        assert!(bpm(json!({"style": "House", "words": ["Playful"]})) > usual);
        assert!(bpm(json!({"style": "House", "words": ["Calm"]})) < usual);
        assert_eq!(bpm(json!({"style": "House", "words": ["Calm"], "bpm": 126})), 126.0);
        for s in styles::all() {
            let p = start(json!({"style": s.name, "words": ["Calm", "Lonely"]})).0;
            assert!(s.fits(p.bpm as f64), "{}: {}", s.name, p.bpm);
        }
        // A word about form has no knob, but still says what to do and leaves the tempo to the person.
        let (mut p, _) = start(json!({"style": "House"}));
        let was = p.clone();
        let r = tools::edit(&mut p, "apply_recipe", &json!({"recipe": "loopable"}), &[]).unwrap().unwrap();
        assert!(r["by_hand"].is_string() && p == was, "{r}");
    }

    #[test]
    fn a_recipe_can_be_kept_to_some_tracks() {
        let (mut p, _) = start(json!({"style": "House"}));
        let r = tools::edit(&mut p, "apply_recipe", &json!({"recipe": "darker", "tracks": ["chords"]}), &[]);
        let r = r.unwrap().unwrap();
        assert!(r["turned"].as_array().unwrap().iter().all(|t| t["track"] == "Chords"), "{r}");
        for bad in [json!({"recipe": "purple"}), json!({"recipe": "dark", "tracks": ["Tuba"]})] {
            assert!(tools::edit(&mut p, "apply_recipe", &bad, &[]).unwrap().is_err(), "{bad}");
        }
    }

    #[test]
    fn skills_are_found_by_loose_words() {
        for (asked, name) in [
            ("make-a-song", "make-a-song"),
            ("Make a song", "make-a-song"),
            ("some dark liquid dnb please", "genre-liquid-drum-and-bass"),
            ("genre-dark-liquid", "genre-liquid-drum-and-bass"),
            ("neurofunk", "genre-drum-and-bass"),
            ("R&B", "genre-r-b"),
            ("punchy", "sound-words"),
            ("sad late night jazzy with a sax", "genre-jazz"),
            ("a sad song for my son", "mood-words"),
            ("loopable", "structure-words"),
            ("laid-back", "groove-words"),
        ] {
            assert_eq!(get(&json!({"name": asked})).unwrap()["name"], name, "{asked}");
        }
        let dark = get(&json!({"name": "dark liquid"})).unwrap();
        assert!(dark["song_type"].as_str().unwrap().contains("The mood Dark"));
        assert!(dark["skill"].as_str().unwrap().contains("## The mood Dark"));
        assert!(get(&json!({"name": "neurofunk"})).unwrap()["song_type"].as_str().unwrap().contains("Neurofunk"));
        let lost = get(&json!({"name": "a sad song for my son"})).unwrap();
        assert!(lost["song_type"].as_str().unwrap().contains("No genre"));
        assert!(get(&json!({"name": "gargling"})).unwrap_err().contains("genre-house"));
        // Tools and skills that the texts point to exist.
        let tools: Vec<String> =
            tools::list().as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
        for s in SKILLS.iter() {
            for t in s.text.split('`').skip(1).step_by(2).filter(|t| t.contains('_') && !t.contains(' ')) {
                let known = tools.iter().any(|n| n == t) || effect_with(t).is_some() || t.ends_with("_db");
                let elsewhere = ["by_hand", "swing", "file_bpm", "stereo_width"].contains(&t)
                    || s.text.contains(&format!("sound: `{t}`"));
                let knob = BOOK
                    .words
                    .iter()
                    .chain(BOOK.genres.iter().flat_map(|g| &g.kinds))
                    .flat_map(|r| &r.turn)
                    .any(|x| x.sound.contains_key(t));
                assert!(known || elsewhere || knob, "{}: {t}", s.name);
            }
        }
    }

    #[test]
    fn listed_presets_exist() {
        for r in BOOK.words.iter().chain(BOOK.genres.iter().flat_map(|g| &g.kinds)) {
            for n in r.start.get("sounds").and_then(Value::as_object).into_iter().flat_map(|m| m.values()) {
                assert!(crate::presets::find(n.as_str().unwrap(), &[]).is_some(), "{}: {n}", r.name);
            }
        }
    }

    /// The bass of a new song by itself: how much of it is buzz, in dB below the whole.
    fn bass_buzz(style: &str, kind: Option<&str>, words: &[&str]) -> Option<(String, f64)> {
        let mut p = Project::demo();
        let mut args = json!({"style": style, "brief": "just make it", "seed": 3, "words": words});
        if let Some(k) = kind {
            args["kind"] = json!(k);
        }
        tools::edit(&mut p, "start_song", &args, &[])?.ok()?;
        let of: Vec<usize> = tracks(&p, "bass").iter().chain(&tracks(&p, "sub")).filter_map(|t| t.0).collect();
        let name = p.channels[*of.first()?].sound.clone();
        let count = |i: &usize| of.iter().map(|c| p.patterns[*i].notes[*c].len()).sum::<usize>();
        let busiest = (0..p.patterns.len()).max_by_key(count)?;
        for pattern in &mut p.patterns {
            pattern.notes.iter_mut().enumerate().filter(|(c, _)| !of.contains(c)).for_each(|x| x.1.clear());
        }
        let rate = 24_000;
        let song = crate::engine::Song::compile(&p, vec![None; p.channels.len()], busiest);
        let part = Some((0.0, 4.0 * crate::model::BAR as f64));
        let r = crate::engine::render_part(song, false, rate, part, true);
        let mut inserts: Vec<_> = of.iter().map(|c| p.channels[*c].insert).collect();
        inserts.dedup();
        let mut sum = vec![[0.0; 2]; r.master.len()];
        for x in inserts.iter().flat_map(|i| r.taps.inserts[*i].iter().enumerate()) {
            sum[x.0][0] += x.1[0];
            sum[x.0][1] += x.1[1];
        }
        Some((name, crate::listen::buzz(&sum, rate as f32)))
    }

    #[test]
    fn a_bass_only_buzzes_where_it_should() {
        let buzz = |s, k, w: &[&str]| bass_buzz(s, k, w).unwrap().1;
        let clean =
            [("House", Some("Deep house beat")), ("House", None), ("Drum and bass", Some("Roller")), ("Pop", None)];
        for (s, k) in clean {
            let b = buzz(s, k, &[]);
            assert!(b < -19.0, "{s}, {k:?}: {b:.1} dB");
        }
        assert!(buzz("Drum and bass", Some("Neurofunk"), &[]) > -17.0, "neurofunk growls");
        let (plain, gritty) = (buzz("House", None, &[]), buzz("House", None, &["Gritty"]));
        assert!(gritty > plain + 3.0, "{plain:.1} and {gritty:.1}");
        for (s, k) in [("House", "Bass house"), ("House", "Hard house"), ("Drum and bass", "Neurofunk")] {
            let (growl, fixed) = (buzz(s, Some(k), &[]), buzz(s, Some(k), &["Too buzzy"]));
            assert!(fixed < growl - 4.0, "{k}: {growl:.1} and {fixed:.1}");
        }
    }

    #[test]
    #[ignore = "prints how buzzy every bass is"]
    fn print_bass_buzz() {
        let all: Vec<_> = BOOK
            .genres
            .iter()
            .flat_map(|g| {
                std::iter::once((g.style.as_str(), None)).chain(g.kinds.iter().map(|k| (&*g.style, Some(&*k.name))))
            })
            .collect();
        std::thread::scope(|s| {
            for part in all.chunks(all.len().div_ceil(4)) {
                s.spawn(move || {
                    for (g, k) in part {
                        if let Some((n, b)) = bass_buzz(g, *k, &[]) {
                            println!("BUZZ {b:6.1} | {g} | {} | {n}", k.unwrap_or("-"));
                        }
                    }
                });
            }
        });
    }
}
