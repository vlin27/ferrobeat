//! What an AI assistant can do to a song. Pure edits on a `Project`, with no UI or audio, so every
//! one can be checked and undone. Nothing here saves or opens project files.

use crate::auto::{self, Curve, Owner, Point, Target};
use crate::model::*;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};

pub const INSTRUCTIONS: &str = "Edits the song that is open in Ferrobeat, a pattern-based music studio. \
Call get_song first. Channels, patterns, inserts and clips are numbered from 0. Time inside a pattern is in steps: \
16 steps is one bar, a beat is 4 steps, and fractions such as 0.5 are fine. Middle C is key 60, written C5. \
A song is patterns of notes placed as clips on the playlist. Volumes run from 0 to 1.25, where 1 is unity gain. \
Every edit is one undo step, and the person can undo it with Ctrl+Z. Saving is left to the person. \
For singing, the separate Ferrovox server makes vocals to place with add_audio_clip.";

fn tool(name: &str, about: &str, props: Value, required: &[&str]) -> Value {
    let read = name.starts_with("get_");
    json!({
        "name": name,
        "description": about,
        "inputSchema": {"type": "object", "properties": props, "required": required, "additionalProperties": false},
        "annotations": {"readOnlyHint": read, "destructiveHint": false, "openWorldHint": false}
    })
}

pub fn list() -> Value {
    let int = json!({"type": "integer", "minimum": 0});
    let num = json!({"type": "number"});
    let text = json!({"type": "string"});
    let flag = json!({"type": "boolean"});
    let object = json!({"type": "object"});
    let note = json!({"type": "object", "properties": {
        "step": {"type": "number", "minimum": 0, "description": "Start, in steps from the start of the pattern"},
        "length": {"type": "number", "description": "In steps. Default 1"},
        "key": {"type": ["integer", "string"], "description": "MIDI key 0-127 or a name such as C5 or F#4. C5 is 60. Default 60, the plain drum hit"},
        "velocity": {"type": "number", "minimum": 0, "maximum": 1, "description": "Default 0.8"}
    }, "required": ["step"], "additionalProperties": false});
    let clip = json!({"type": "object", "properties": {
        "pattern": int, "lane": {"type": "integer", "minimum": 0, "maximum": LANES - 1},
        "bar": {"type": "number", "minimum": 0, "description": "Start, counted in bars from 0"},
        "bars": {"type": "number", "description": "Length. Longer than the pattern repeats it. Default: the pattern's length"}
    }, "required": ["pattern", "lane", "bar"], "additionalProperties": false});
    json!([
        tool(
            "get_song",
            "Tempo, channels with their sound settings, patterns, playlist clips, mixer and playback state.",
            json!({}),
            &[]
        ),
        tool("get_pattern", "All notes of one pattern, by channel.", json!({"pattern": int}), &["pattern"]),
        tool(
            "set_song",
            "Change tempo or swing.",
            json!({"bpm": {"type": "number", "minimum": 20, "maximum": 400}, "swing": {"type": "number", "minimum": 0, "maximum": 1}}),
            &[]
        ),
        tool(
            "add_channel",
            "Add an instrument. A sample needs the path of a WAV file.",
            json!({"name": text, "kind": {"type": "string", "enum": ["synth", "kick", "snare", "clap", "hat", "sample"]}, "path": text}),
            &["name", "kind"]
        ),
        tool(
            "set_channel",
            "Change a channel. 'settings' takes any of the sound settings that get_song shows for it.",
            json!({"channel": int, "name": text, "volume": num, "pan": num, "mute": flag, "solo": flag, "insert": int, "settings": object}),
            &["channel"]
        ),
        tool(
            "remove_channel",
            "Delete a channel and its notes. Later channels move down by one.",
            json!({"channel": int}),
            &["channel"]
        ),
        tool(
            "add_pattern",
            "Add an empty pattern.",
            json!({"name": text, "steps": {"type": "integer", "minimum": 1, "maximum": 256}}),
            &["name"]
        ),
        tool(
            "set_pattern",
            "Rename or resize a pattern.",
            json!({"pattern": int, "name": text, "steps": {"type": "integer", "minimum": 1, "maximum": 256}}),
            &["pattern"]
        ),
        tool(
            "remove_pattern",
            "Delete a pattern and its clips. Later patterns move down by one.",
            json!({"pattern": int}),
            &["pattern"]
        ),
        tool(
            "write_notes",
            "Write notes for one channel of a pattern. Replaces that channel's notes there unless 'replace' is false. An empty list clears them.",
            json!({"pattern": int, "channel": int, "notes": {"type": "array", "items": note}, "replace": flag}),
            &["pattern", "channel", "notes"]
        ),
        tool(
            "write_clips",
            "Place patterns on the playlist. Adds to the clips there, or replaces them all when 'replace' is true.",
            json!({"clips": {"type": "array", "items": clip}, "replace": flag}),
            &["clips"]
        ),
        tool(
            "set_mixer",
            "Change a mixer insert; 0 is the master. 'fx' takes any of the effect settings that get_song shows.",
            json!({"insert": int, "name": text, "volume": num, "pan": num, "mute": flag, "solo": flag, "fx": object}),
            &["insert"]
        ),
        tool(
            "add_audio_clip",
            "Place a sound file (WAV, FLAC, MP3 or OGG) on the playlist, at its own speed unless 'file_bpm' is given.",
            json!({"path": text, "bar": {"type": "number", "minimum": 0, "description": "Start, counted in bars from 0"},
                "bars": {"type": "number", "description": "Length. Default: the whole file"},
                "lane": {"type": "integer", "minimum": 0, "maximum": LANES - 1}, "insert": int, "volume": num, "skip_seconds": num,
                "file_bpm": {"type": "number", "minimum": 20, "maximum": 400, "description": "The file's own tempo. Give it to stretch the file to the song's tempo, at the same pitch"}}),
            &["path", "bar"]
        ),
        tool(
            "remove_audio_clip",
            "Take an audio clip off the playlist. Later clips move down by one. The file stays.",
            json!({"clip": int}),
            &["clip"]
        ),
        tool(
            "write_automation",
            "Make one setting move over time while the song plays. Replaces the curves that setting has; an empty list removes them. \
             Give 'channel' or 'insert', and a setting that get_song shows as a number there, such as volume, pan, cutoff or reverb_mix. For the song's tempo in BPM, give only the setting 'tempo'.",
            json!({"channel": int, "insert": int, "setting": text, "lane": {"type": "integer", "minimum": 0, "maximum": LANES - 1}, "points": {"type": "array", "items": {"type": "object", "properties": {
                "bar": {"type": "number", "minimum": 0, "description": "Counted in bars from 0"},
                "value": {"type": "number", "description": "In the setting's own units"},
                "hold": {"type": "boolean", "description": "Jump at the next point instead of sliding to it"}
            }, "required": ["bar", "value"], "additionalProperties": false}}}),
            &["setting", "points"]
        ),
        tool(
            "transport",
            "Start or stop playback, of the whole song or of one looping pattern.",
            json!({"action": {"type": "string", "enum": ["play", "stop"]}, "pattern": {"type": "integer", "minimum": 0, "description": "Loop this pattern instead of playing the song"}, "bar": {"type": "number", "minimum": 0, "description": "Where to start in the song"}}),
            &["action"]
        ),
        tool("undo", "Undo the last change, whoever made it.", json!({}), &[]),
        tool("redo", "Redo what was undone.", json!({}), &[]),
        tool(
            "export_wav",
            "Render the song to a new WAV file. Refuses to overwrite a file.",
            json!({"path": text}),
            &["path"]
        ),
    ])
}

fn arg<T: DeserializeOwned>(a: &Value, k: &str) -> Result<Option<T>, String> {
    match a.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone()).map(Some).map_err(|e| format!("'{k}' is not valid: {e}")),
    }
}
pub fn need<T: DeserializeOwned>(a: &Value, k: &str) -> Result<T, String> {
    arg(a, k)?.ok_or_else(|| format!("'{k}' is required"))
}
pub fn index(a: &Value, k: &str, len: usize) -> Result<usize, String> {
    let i: usize = need(a, k)?;
    if i < len { Ok(i) } else { Err(format!("There is no {k} {i}. They run from 0 to {}.", len.saturating_sub(1))) }
}
fn number(a: &Value, k: &str, lo: f64, hi: f64) -> Result<Option<f64>, String> {
    match arg::<f64>(a, k)? {
        Some(v) if !(lo..=hi).contains(&v) => Err(format!("'{k}' must be from {lo} to {hi}")),
        v => Ok(v),
    }
}
fn no_strangers(a: &Value, known: &[&str]) -> Result<(), String> {
    for k in a.as_object().into_iter().flat_map(Map::keys) {
        if !known.contains(&k.as_str()) {
            return Err(format!("'{k}' is not known here. Use: {}", known.join(", ")));
        }
    }
    Ok(())
}

/// Changes only the named fields, and refuses names that do not exist.
fn merge<T: Serialize + DeserializeOwned>(target: &mut T, patch: &Value) -> Result<(), String> {
    let mut v = serde_json::to_value(&*target).map_err(|e| e.to_string())?;
    let m = v.as_object_mut().ok_or("nothing to set")?;
    for (k, x) in patch.as_object().ok_or("Settings must be an object")? {
        if !m.contains_key(k) {
            let known: Vec<_> = m.keys().cloned().collect();
            return Err(format!("There is no setting '{k}'. Use: {}", known.join(", ")));
        }
        m.insert(k.clone(), x.clone());
    }
    *target = serde_json::from_value(v).map_err(|e| format!("A setting is not valid: {e}"))?;
    Ok(())
}

fn parse_key(v: Option<&Value>) -> Result<u8, String> {
    let bad = || format!("'{}' is not a key. Use 0-127 or a name such as F#4.", v.unwrap_or(&Value::Null));
    let k = match v {
        None => STEP_KEY as i64,
        Some(Value::String(s)) => {
            let split = s.find(|c: char| c == '-' || c.is_ascii_digit()).ok_or_else(bad)?;
            let (name, octave) = s.split_at(split);
            let mut it = name.chars();
            let base = match it.next().map(|c| c.to_ascii_uppercase()) {
                Some('C') => 0,
                Some('D') => 2,
                Some('E') => 4,
                Some('F') => 5,
                Some('G') => 7,
                Some('A') => 9,
                Some('B') => 11,
                _ => return Err(bad()),
            };
            let shift = match it.as_str() {
                "" => 0,
                "#" => 1,
                "b" => -1,
                _ => return Err(bad()),
            };
            octave.parse::<i64>().ok().filter(|o| (0..=10).contains(o)).ok_or_else(bad)? * 12 + base + shift
        }
        Some(v) => v.as_i64().ok_or_else(bad)?,
    };
    u8::try_from(k).ok().filter(|k| *k < 128).ok_or_else(bad)
}

pub fn describe(p: &Project) -> Value {
    let channels: Vec<_> = p.channels.iter().enumerate().map(|(i, c)| {
        let (kind, settings) = match &c.instrument {
            Instrument::Synth(s) => ("synth", json!(s)),
            Instrument::Drum(d) => ("drum", json!(d)),
            Instrument::Sampler(s) => ("sample", json!(s)),
            Instrument::Plugin(p) => ("plugin", json!({"name": p.name})),
        };
        json!({"channel": i, "name": c.name, "kind": kind, "settings": settings, "volume": c.volume, "pan": c.pan, "mute": c.mute, "solo": c.solo, "insert": c.insert})
    }).collect();
    let patterns: Vec<_> = p.patterns.iter().enumerate().map(|(i, x)| {
        json!({"pattern": i, "name": x.name, "steps": x.steps, "notes_per_channel": x.notes.iter().map(Vec::len).collect::<Vec<_>>()})
    }).collect();
    let bar = |t: u32| t as f64 / BAR as f64;
    let clips: Vec<_> = p
        .clips
        .iter()
        .map(|c| json!({"pattern": c.pattern, "lane": c.lane, "bar": bar(c.start), "bars": bar(c.len)}))
        .collect();
    let mixer: Vec<_> = p.inserts.iter().enumerate().map(|(i, x)| {
        json!({"insert": i, "name": x.name, "volume": x.volume, "pan": x.pan, "mute": x.mute, "solo": x.solo, "fx": x.fx, "plugins": x.plugins.iter().map(|s| &s.plugin.name).collect::<Vec<_>>()})
    }).collect();
    let mut copy = p.clone();
    let automation: Vec<_> = p
        .curves
        .iter()
        .map(|c| {
            let mut real = |v: f32| auto::setting(&mut copy, &c.target).map_or(v, |s| s.real(v));
            let points: Vec<_> = c
                .points
                .iter()
                .map(|q| json!({"bar": bar(c.start + q.tick), "value": real(q.value), "hold": q.hold}))
                .collect();
            json!({"controls": p.target_name(&c.target), "target": c.target, "lane": c.lane, "bar": bar(c.start), "bars": bar(c.len), "points": points})
        })
        .collect();
    let audio: Vec<_> = p.audio.iter().enumerate().map(|(i, c)| {
        json!({"clip": i, "path": c.path, "lane": c.lane, "bar": bar(c.start), "bars": bar(c.len), "skip_seconds": c.offset, "volume": c.volume, "insert": c.insert, "file_bpm": Some(c.bpm).filter(|b| *b > 0.0)})
    }).collect();
    json!({"audio_clips": audio, "automation": automation, "bpm": p.bpm, "swing": p.swing, "song_bars": bar(p.song_len()), "channels": channels, "patterns": patterns, "clips": clips, "mixer": mixer})
}

fn pattern_notes(p: &Project, i: usize) -> Value {
    let x = &p.patterns[i];
    let step = |t: u32| t as f64 / STEP as f64;
    let channels: Vec<_> = x
        .notes
        .iter()
        .enumerate()
        .filter(|(_, n)| !n.is_empty())
        .map(|(ch, notes)| {
            let notes: Vec<_> = notes
                .iter()
                .map(|n| json!({"step": step(n.start), "length": step(n.len), "key": n.key, "velocity": n.vel}))
                .collect();
            json!({"channel": ch, "name": p.channels[ch].name, "notes": notes})
        })
        .collect();
    json!({"pattern": i, "name": x.name, "steps": x.steps, "channels": channels})
}

/// 32-bit floats print with a long tail as JSON; four decimals are plenty to read.
fn tidy(mut v: Value) -> Value {
    match &mut v {
        Value::Number(n) if n.is_f64() => return json!((n.as_f64().unwrap_or(0.0) * 1e4).round() / 1e4),
        Value::Array(a) => a.iter_mut().for_each(|x| *x = tidy(x.take())),
        Value::Object(o) => o.values_mut().for_each(|x| *x = tidy(x.take())),
        _ => {}
    }
    v
}

/// Runs a tool that only needs the song. `None` means the tool is not one of these.
/// On an error the song is left exactly as it was.
pub fn edit(song: &mut Project, name: &str, a: &Value) -> Option<Result<Value, String>> {
    let mut p = song.clone();
    let r = run(&mut p, name, a).transpose()?;
    if r.is_ok() {
        p.sanitize();
        *song = p;
    }
    Some(r.map(tidy))
}

fn run(p: &mut Project, name: &str, a: &Value) -> Result<Option<Value>, String> {
    let ok = |s: String| Ok(Some(json!({"done": s})));
    match name {
        "get_song" => Ok(Some(describe(p))),
        "get_pattern" => Ok(Some(pattern_notes(p, index(a, "pattern", p.patterns.len())?))),
        "set_song" => {
            no_strangers(a, &["bpm", "swing"])?;
            if let Some(v) = number(a, "bpm", 20.0, 400.0)? {
                p.bpm = v as f32;
            }
            if let Some(v) = number(a, "swing", 0.0, 1.0)? {
                p.swing = v as f32;
            }
            ok(format!("{} BPM, swing {}", p.bpm, p.swing))
        }
        "add_channel" => {
            if p.channels.len() >= MAX_CHANNELS {
                return Err(format!("The limit is {MAX_CHANNELS} channels."));
            }
            let kind: String = need(a, "kind")?;
            let ins = match kind.as_str() {
                "synth" => Instrument::Synth(Synth::default()),
                "kick" => Instrument::Drum(Drum::new(DrumKind::Kick)),
                "snare" => Instrument::Drum(Drum::new(DrumKind::Snare)),
                "clap" => Instrument::Drum(Drum::new(DrumKind::Clap)),
                "hat" => Instrument::Drum(Drum::new(DrumKind::Hat)),
                "sample" => {
                    let path: String = need(a, "path")?;
                    crate::files::load_audio(std::path::Path::new(&path))?;
                    Instrument::Sampler(Sampler { path, root: 60, one_shot: true, attack: 0.0, release: 0.05 })
                }
                k => return Err(format!("There is no kind '{k}'.")),
            };
            let i = p.add_channel(&need::<String>(a, "name")?, ins);
            Ok(Some(json!({"channel": i})))
        }
        "set_channel" => {
            no_strangers(a, &["channel", "name", "volume", "pan", "mute", "solo", "insert", "settings"])?;
            let i = index(a, "channel", p.channels.len())?;
            let mut patch = a.as_object().cloned().unwrap_or_default();
            patch.remove("channel");
            let settings = patch.remove("settings");
            if patch.contains_key("insert") {
                index(a, "insert", INSERTS)?;
            }
            let c = &mut p.channels[i];
            merge(c, &Value::Object(patch))?;
            if let Some(s) = settings {
                match &mut c.instrument {
                    Instrument::Synth(x) => merge(x, &s)?,
                    Instrument::Drum(x) => merge(x, &s)?,
                    Instrument::Sampler(x) => merge(x, &s)?,
                    Instrument::Plugin(_) => {
                        return Err("Plugin sounds can only be changed in the plugin's own window.".into());
                    }
                }
            }
            ok(format!("Changed {}", c.name))
        }
        "remove_channel" => {
            let i = index(a, "channel", p.channels.len())?;
            let n = p.channels[i].name.clone();
            p.remove_channel(i);
            ok(format!("Removed {n}"))
        }
        "add_pattern" => {
            let i = p.add_pattern();
            p.patterns[i].name = need(a, "name")?;
            if let Some(s) = number(a, "steps", 1.0, 256.0)? {
                p.patterns[i].steps = s as u32;
            }
            Ok(Some(json!({"pattern": i})))
        }
        "set_pattern" => {
            let i = index(a, "pattern", p.patterns.len())?;
            if let Some(n) = arg(a, "name")? {
                p.patterns[i].name = n;
            }
            if let Some(s) = number(a, "steps", 1.0, 256.0)? {
                p.patterns[i].steps = s as u32;
            }
            ok(format!("{}, {} steps", p.patterns[i].name, p.patterns[i].steps))
        }
        "remove_pattern" => {
            let i = index(a, "pattern", p.patterns.len())?;
            if p.patterns.len() == 1 {
                return Err("A song needs at least one pattern.".into());
            }
            p.remove_pattern(i);
            ok("Removed the pattern".into())
        }
        "write_notes" => {
            let i = index(a, "pattern", p.patterns.len())?;
            let ch = index(a, "channel", p.channels.len())?;
            let mut new = vec![];
            for n in need::<Vec<Value>>(a, "notes")? {
                no_strangers(&n, &["step", "length", "key", "velocity"])?;
                let step = number(&n, "step", 0.0, 255.99)?.ok_or("Every note needs a 'step'")?;
                let len = number(&n, "length", 0.01, 256.0)?.unwrap_or(1.0);
                new.push(Note {
                    start: (step * STEP as f64).round() as u32,
                    len: ((len * STEP as f64).round() as u32).max(1),
                    key: parse_key(n.get("key"))?,
                    vel: number(&n, "velocity", 0.0, 1.0)?.unwrap_or(0.8) as f32,
                });
            }
            let pat = &mut p.patterns[i];
            if arg(a, "replace")?.unwrap_or(true) {
                pat.notes[ch].clear();
            }
            let count = new.len();
            pat.notes[ch].extend(new);
            // Grow to whole bars rather than silently dropping notes past the end.
            let last = pat.notes[ch].iter().map(|n| n.start + 1).max().unwrap_or(0);
            if last > pat.len() {
                pat.steps = (last.div_ceil(BAR) * 16).min(256);
            }
            ok(format!("Wrote {count} notes for {} in {} ({} steps)", p.channels[ch].name, pat.name, pat.steps))
        }
        "write_clips" => {
            let mut new = vec![];
            for c in need::<Vec<Value>>(a, "clips")? {
                no_strangers(&c, &["pattern", "lane", "bar", "bars"])?;
                let pattern = index(&c, "pattern", p.patterns.len())?;
                let bars = number(&c, "bars", 0.0625, 2000.0)?;
                new.push(Clip {
                    pattern,
                    lane: index(&c, "lane", LANES)?,
                    start: (number(&c, "bar", 0.0, 1999.0)?.ok_or("Every clip needs a 'bar'")? * BAR as f64).round()
                        as u32,
                    len: bars.map_or(p.patterns[pattern].len(), |b| (b * BAR as f64).round() as u32),
                });
            }
            if arg(a, "replace")?.unwrap_or(false) {
                p.clips.clear();
            }
            let count = new.len();
            p.clips.extend(new);
            ok(format!("Placed {count} clips; the playlist has {}", p.clips.len()))
        }
        "add_audio_clip" => {
            no_strangers(a, &["path", "bar", "bars", "lane", "insert", "volume", "skip_seconds", "file_bpm"])?;
            let path: String = need(a, "path")?;
            let s = crate::files::load_audio(std::path::Path::new(&path))?;
            let offset = number(a, "skip_seconds", 0.0, 36000.0)?.unwrap_or(0.0);
            let secs = (s.frames.len() as f64 / s.rate as f64 - offset).max(0.0);
            let bpm = number(a, "file_bpm", 20.0, 400.0)?.unwrap_or(0.0) as f32;
            let bars = number(a, "bars", 0.0625, 2000.0)?;
            let start = (number(a, "bar", 0.0, 1999.0)?.ok_or("'bar' is required")? * BAR as f64).round() as u32;
            let bars = bars.unwrap_or_else(|| {
                if bpm > 0.0 {
                    secs * bpm as f64 / 240.0
                } else {
                    (auto::Tempo::new(p).after(start as f64, secs) - start as f64) / BAR as f64
                }
            });
            let len = ((bars * BAR as f64).ceil() as u32).clamp(STEP, MAX_TICK);
            let lane = a.get("lane").map(|_| index(a, "lane", LANES)).transpose()?;
            let insert = a.get("insert").map(|_| index(a, "insert", INSERTS)).transpose()?.unwrap_or(0);
            let name = std::path::Path::new(&path).file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let volume = number(a, "volume", 0.0, 1.25)?.unwrap_or(1.0) as f32;
            let lane = lane.unwrap_or_else(|| p.free_lane(start, len));
            p.audio.push(AudioClip { path, name, lane, start, len, offset: offset as f32, volume, insert, bpm });
            Ok(Some(json!({"clip": p.audio.len() - 1, "lane": lane, "bars": len as f64 / BAR as f64})))
        }
        "remove_audio_clip" => {
            let c = p.audio.remove(index(a, "clip", p.audio.len())?);
            ok(format!("Removed {} from the playlist", c.name))
        }
        "write_automation" => {
            no_strangers(a, &["channel", "insert", "setting", "lane", "points"])?;
            let owner = match (a.get("channel"), a.get("insert")) {
                (Some(_), None) => Some(Owner::Channel(index(a, "channel", p.channels.len())?)),
                (None, Some(_)) => Some(Owner::Insert(index(a, "insert", INSERTS)?)),
                (None, None) => None,
                _ => return Err("Give either 'channel' or 'insert'.".into()),
            };
            let name: String = need(a, "setting")?;
            let target = match owner {
                Some(o) => o.target(&name),
                None if name == "tempo" => Target::Tempo,
                None => return Err("Give either 'channel' or 'insert'. Only 'tempo' needs neither.".into()),
            };
            let s = auto::setting(p, &target).ok_or_else(|| format!("'{name}' cannot be automated there."))?;
            let mut points = vec![];
            for q in need::<Vec<Value>>(a, "points")? {
                no_strangers(&q, &["bar", "value", "hold"])?;
                let v = number(&q, "value", s.lo as f64, s.hi as f64)?.ok_or("Every point needs a 'value'")?;
                let bar = number(&q, "bar", 0.0, 1999.0)?.ok_or("Every point needs a 'bar'")?;
                let tick = (bar * BAR as f64).round() as u32;
                points.push(Point { tick, value: s.height(v as f32), hold: arg(&q, "hold")?.unwrap_or(false) });
            }
            points.sort_by_key(|q| q.tick);
            let lane = a.get("lane").map(|_| index(a, "lane", LANES)).transpose()?;
            p.curves.retain(|c| c.target != target);
            let label = p.target_name(&target);
            let (Some(first), Some(last)) = (points.first().map(|q| q.tick), points.last().map(|q| q.tick)) else {
                return ok(format!("Removed the automation of {label}"));
            };
            points.iter_mut().for_each(|q| q.tick -= first);
            let i = p.add_curve(target, 0.0);
            let c = &mut p.curves[i];
            *c = Curve {
                start: first,
                len: (last - first).max(STEP),
                points,
                lane: lane.unwrap_or(c.lane),
                ..c.clone()
            };
            ok(format!("Automated {label}"))
        }
        "set_mixer" => {
            no_strangers(a, &["insert", "name", "volume", "pan", "mute", "solo", "fx"])?;
            let i = index(a, "insert", INSERTS)?;
            let mut patch = a.as_object().cloned().unwrap_or_default();
            patch.remove("insert");
            let fx = patch.remove("fx");
            merge(&mut p.inserts[i], &Value::Object(patch))?;
            if let Some(f) = fx {
                merge(&mut p.inserts[i].fx, &f)?;
            }
            ok(format!("Changed {}", p.inserts[i].name))
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(p: &mut Project, name: &str, a: Value) -> Result<Value, String> {
        edit(p, name, &a).expect("known tool")
    }

    #[test]
    fn writes_a_beat() {
        let mut p = Project::empty();
        call(
            &mut p,
            "write_notes",
            json!({"pattern": 0, "channel": 0, "notes": [{"step": 0}, {"step": 20.5, "key": "F#4", "length": 2}]}),
        )
        .unwrap();
        let n = &p.patterns[0].notes[0];
        assert_eq!((n[0].key, n[1].key, n[1].start, n[1].len), (60, 54, 492, 48));
        assert_eq!(p.patterns[0].steps, 32);
        call(&mut p, "write_clips", json!({"clips": [{"pattern": 0, "lane": 1, "bar": 2, "bars": 4}]})).unwrap();
        assert_eq!(p.clips, [Clip { pattern: 0, lane: 1, start: 2 * BAR, len: 4 * BAR }]);
    }

    #[test]
    fn writes_automation_in_real_units() {
        let mut p = Project::demo();
        let sweep =
            json!({"channel": 4, "setting": "cutoff", "points": [{"bar": 2, "value": 200}, {"bar": 4, "value": 8000}]});
        call(&mut p, "write_automation", sweep).unwrap();
        assert_eq!((p.curves[0].start, p.curves[0].len), (2 * BAR, 2 * BAR));
        let v = call(&mut p, "get_song", json!({})).unwrap();
        assert!((v["automation"][0]["points"][1]["value"].as_f64().unwrap() - 8000.0).abs() < 1.0);
        let bad = json!({"channel": 0, "setting": "cutoff", "points": [{"bar": 0, "value": 200}]});
        assert!(call(&mut p, "write_automation", bad).is_err());
        call(&mut p, "write_automation", json!({"channel": 4, "setting": "cutoff", "points": []})).unwrap();
        assert!(p.curves.is_empty());
    }

    #[test]
    fn places_and_removes_audio() {
        let path = std::env::temp_dir().join(format!("fb-tool-{}.wav", std::process::id()));
        crate::files::write_wav(&path, &vec![[0.1; 2]; 48000], 48000).unwrap();
        let mut p = Project::empty();
        let r = call(&mut p, "add_audio_clip", json!({"path": path, "bar": 1.5})).unwrap();
        assert_eq!(r["bars"], 0.5); // one second at 120 BPM
        assert_eq!((p.audio[0].start, p.song_len()), (BAR + BAR / 2, 2 * BAR));
        assert!(call(&mut p, "remove_audio_clip", json!({"clip": 1})).is_err());
        call(&mut p, "remove_audio_clip", json!({"clip": 0})).unwrap();
        assert!(p.audio.is_empty());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_failed_call_changes_nothing() {
        let mut p = Project::demo();
        let before = p.clone();
        for (t, a) in [
            ("write_notes", json!({"pattern": 0, "channel": 0, "notes": [{"step": 1}, {"step": 2, "key": "H9"}]})),
            ("write_notes", json!({"pattern": 9, "channel": 0, "notes": []})),
            ("write_notes", json!({"pattern": -1, "channel": 0, "notes": []})),
            (
                "write_clips",
                json!({"clips": [{"pattern": 0, "lane": 0, "bar": 1}, {"pattern": 0, "lane": 99, "bar": 1}], "replace": true}),
            ),
            ("set_channel", json!({"channel": 4, "volume": 0.1, "settings": {"cutof": 100}})),
            ("set_channel", json!({"channel": 4, "volume": 0.1, "settings": {"cutoff": "loud"}})),
            ("set_mixer", json!({"insert": 1, "fx": {"nope": 1}})),
            ("set_song", json!({"bpm": 9000})),
            ("add_channel", json!({"name": "x", "kind": "sample", "path": "/nope.wav"})),
        ] {
            assert!(call(&mut p, t, a.clone()).is_err(), "{t} {a}");
            assert_eq!(p, before);
        }
        assert!(edit(&mut p, "format_disk", &json!({})).is_none());
    }

    #[test]
    fn settings_merge_and_clamp() {
        let mut p = Project::demo();
        call(
            &mut p,
            "set_channel",
            json!({"channel": 4, "pan": -0.5, "settings": {"cutoff": 999999, "wave_a": "Sine"}}),
        )
        .unwrap();
        let Instrument::Synth(s) = &p.channels[4].instrument else { panic!() };
        assert_eq!((s.cutoff, s.wave_a, p.channels[4].pan), (18000.0, Wave::Sine, -0.5));
        call(&mut p, "set_mixer", json!({"insert": 0, "fx": {"reverb_on": true}})).unwrap();
        assert!(p.inserts[0].fx.reverb_on);
    }

    #[test]
    fn listed_editing_tools_all_exist() {
        let outside = ["transport", "undo", "redo", "export_wav"];
        for t in list().as_array().unwrap() {
            let n = t["name"].as_str().unwrap();
            assert!(outside.contains(&n) || edit(&mut Project::demo(), n, &json!({})).is_some(), "{n}");
        }
    }
}
