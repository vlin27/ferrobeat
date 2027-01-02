//! What an AI assistant can reach outside the song itself: files, sample folders, saved sounds,
//! the app's own settings, and a mix balance that has to listen in between.

use super::*;
use crate::presets::Preset;
use crate::styles;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// A balance in progress. Works on its own copy, so the person can keep editing meanwhile.
pub struct Balance {
    song: Project,
    /// Bars to listen to. The first are the main ones, by which the master is set.
    at: Vec<(f64, f64)>,
    /// Which of those each insert is judged by.
    by: BTreeMap<usize, usize>,
    /// The last loudness heard of each insert.
    heard: BTreeMap<usize, f64>,
    /// Wanted loudness of each insert.
    targets: BTreeMap<usize, f64>,
    goal: f64,
    pass: u32,
    /// What start_song said, when this finishes one.
    started: Option<Value>,
    reply: Sender<mcp::Reply>,
}

/// A curve that is to be drawn once an insert was heard.
pub struct Tone {
    insert: usize,
    /// Its EqFilter, or none when one is to be added.
    slot: Option<u32>,
    bank: usize,
    reply: Sender<mcp::Reply>,
}

/// What was heard in one stretch: each insert, the whole, and how hard the limiter worked.
pub type Heard = (Vec<Option<f64>>, Option<f64>, f64);

/// Rounds of listening: two for the tracks, then the master, then a last look.
const PASSES: u32 = 4;

/// The gain after the first compressor that is on.
fn makeup(x: &mut Insert) -> Option<&mut f32> {
    x.fx.iter_mut().filter(|s| s.on).find_map(|s| match &mut s.effect {
        Effect::Comp(c) => Some(&mut c.makeup),
        _ => None,
    })
}

fn names(p: &Project) -> Vec<&str> {
    p.channels.iter().map(|c| c.name.as_str()).collect()
}

impl App {
    pub fn ai_balance(
        &mut self,
        a: &Value,
        started: Option<(f64, Value)>,
        reply: Sender<mcp::Reply>,
    ) -> Result<(), String> {
        tools::no_strangers(a, &["style", "loudness", "levels", "bar", "bars"])?;
        let style = match a.get("style") {
            None => None,
            Some(_) => {
                let name: String = tools::need(a, "style")?;
                Some(styles::find(&name).ok_or_else(|| format!("'{name}' is not a style. get_style lists them."))?)
            }
        };
        let end = self.project.song_len() as f64 / self.project.meter.bar() as f64;
        let (mut from, mut to) = styles::busiest(&self.project);
        if let Some(b) = tools::number(a, "bar", 0.0, 1999.0)? {
            (from, to) = (b, b + 16.0);
        }
        if let Some(n) = tools::number(a, "bars", 1.0, 64.0)? {
            to = from + n;
        }
        to = to.min(end);
        if from >= to {
            return Err(format!("There is nothing to measure there. The song ends at bar {end}."));
        }
        let own = tools::arg::<BTreeMap<String, f64>>(a, "levels")?.unwrap_or_default();
        let mut targets = BTreeMap::new();
        for (i, x) in self.project.inserts.iter().enumerate().skip(1) {
            // Channels sharing an insert are balanced together, by the insert's name.
            if let Some(t) = styles::target(&x.name, style) {
                targets.insert(i, t);
            }
        }
        for (k, v) in own {
            let i = k.parse().ok().filter(|i| (1..INSERTS).contains(i));
            let i = i.or_else(|| self.project.inserts.iter().position(|x| x.name.eq_ignore_ascii_case(&k)));
            let i = i.filter(|i| *i > 0).ok_or_else(|| format!("There is no insert '{k}' to balance."))?;
            if !(-60.0..=-5.0).contains(&v) {
                return Err("Levels must be from -60 to -5.".into());
            }
            targets.insert(i, v);
        }
        let usual = style.map_or(-11.0, styles::loudness);
        let goal = tools::number(a, "loudness", -24.0, -6.0)?;
        let goal = goal.or(started.as_ref().map(|s| s.0)).unwrap_or(usual);
        self.balancing = true;
        self.say("AI: balancing the mix...");
        let song = self.project.clone();
        let (at, by) = styles::stretches(&song, (from, to), &targets.keys().copied().collect::<Vec<_>>());
        self.listen_for(Balance {
            song,
            at,
            by,
            heard: BTreeMap::new(),
            targets,
            goal,
            pass: 0,
            started: started.map(|s| s.1),
            reply,
        });
        Ok(())
    }

    /// Listens to an insert, and has the curve worked out that evens it out or makes it like another.
    pub fn ai_match_tone(&mut self, c: &mcp::Call) -> Result<(), String> {
        let a = &c.args;
        tools::no_strangers(a, &["insert", "slot", "like", "bank", "most", "bar", "bars"])?;
        let insert = tools::index(a, "insert", INSERTS)?;
        let bank = tools::number(a, "bank", 1.0, 8.0)?.unwrap_or(1.0) as usize - 1;
        let most = tools::number(a, "most", 1.0, 24.0)?.unwrap_or(9.0) as f32;
        let like = a.get("like").cloned().unwrap_or("natural".into());
        let other = match like.as_str() {
            Some("natural" | "flat") => None,
            _ => Some(tools::index(a, "like", INSERTS).map_err(|_| "'like' is 'natural', 'flat' or the number of an insert.")?),
        };
        let flat = like == "flat";
        let end = self.project.song_len() as f64 / self.project.meter.bar() as f64;
        let (mut from, mut to) = styles::busiest(&self.project);
        if let Some(b) = tools::number(a, "bar", 0.0, 1999.0)? {
            (from, to) = (b, b + 8.0);
        }
        if let Some(n) = tools::number(a, "bars", 0.25, 64.0)? {
            to = from + n;
        }
        to = to.min(end);
        if from >= to {
            return Err(format!("There is nothing to measure there. The song ends at bar {end}."));
        }
        let want = tools::arg::<u32>(a, "slot")?;
        let found = |p: &Project| {
            let mut all = p.inserts[insert].fx.iter().filter(|s| matches!(s.effect, Effect::EqFilter(_)));
            all.find(|s| want.is_none_or(|id| s.id == id)).map(|s| s.id)
        };
        let slot = match found(&self.project) {
            Some(id) => Some(id),
            None if want.is_some() => return Err("There is no EqFilter in that slot.".into()),
            None if self.project.inserts[insert].fx.len() >= MAX_SLOTS => return Err(format!("An insert holds {MAX_SLOTS} effects at most.")),
            None => None, // added once there is a curve for it
        };
        // Without the drawn curve that is there now, or the second time would undo the first.
        let song = self.compile_as(None, |p| {
            for s in p.inserts[insert].fx.iter_mut().filter(|s| Some(s.id) == slot) {
                if let Effect::EqFilter(x) = &mut s.effect {
                    x.base = Default::default();
                    x.banks.clear();
                }
            }
        });
        self.balancing = true;
        self.say("AI: listening to the tone...");
        let rate = self.export_rate();
        let bar = self.project.meter.bar() as f64;
        let tone = Box::new(Tone { insert, slot, bank, reply: c.reply.clone() });
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let r = engine::render_part(song, true, rate, Some((from * bar, to * bar)), true);
            let of = |i: usize| crate::listen::thirds(if i == 0 { &r.master } else { &r.taps.inserts[i] }, rate as f32);
            let heard = of(insert);
            let curve = if heard.iter().flatten().count() == 0 {
                Err("That insert is silent there. Give a 'bar' where it plays.".to_string())
            } else {
                Ok(match other.map(of) {
                    Some(o) => crate::listen::toward(&heard, |i| o[i], most),
                    None => crate::listen::toward(&heard, |i| Some(if flat { 0.0 } else { crate::listen::natural(i) }), most),
                })
            };
            let _ = tx.send(Job::Toned(tone, curve));
            ctx.request_repaint();
        });
        Ok(())
    }
    /// Writes down the notes that are sung on an insert.
    pub fn ai_melody(&mut self, c: &mcp::Call) -> Result<(), String> {
        let a = &c.args;
        tools::no_strangers(a, &["insert", "bar", "bars", "lowest"])?;
        let insert = tools::index(a, "insert", INSERTS)?;
        let lowest = tools::arg(a, "lowest")?.unwrap_or(crate::voice::Lowest::Middle);
        let end = self.project.song_len() as f64 / self.project.meter.bar() as f64;
        let from = tools::number(a, "bar", 0.0, 1999.0)?.unwrap_or(0.0);
        let to = (from + tools::number(a, "bars", 0.25, 128.0)?.unwrap_or(16.0)).min(end);
        if from >= to {
            return Err(format!("There is nothing to hear there. The song ends at bar {end}."));
        }
        let song = self.compile_as(None, |p| p.inserts[insert].fx.retain(|s| !matches!(s.effect, Effect::Voice(_))));
        let tempo = crate::auto::Tempo::new(&self.project);
        self.say("AI: writing down a melody...");
        let bar = self.project.meter.bar() as f64;
        let (rate, reply, ctx, tx) = (self.export_rate(), c.reply.clone(), self.ctx.clone(), self.tx.clone());
        std::thread::spawn(move || {
            let r = engine::render_part(song, true, rate, Some((from * bar, to * bar)), true);
            let sound = if insert == 0 { &r.master } else { &r.taps.inserts[insert] };
            let start = tempo.secs(from * bar);
            let step = |secs: f64| (tempo.tick(start + secs) / STEP as f64 * 100.0).round() / 100.0;
            let notes: Vec<_> = crate::dsp::voice::melody(sound, rate as f32, lowest).iter().map(|n| {
                let at = step(n.at);
                let round = |v: f64| (v * 100.0).round() / 100.0;
                json!({"step": round((at - from * bar / STEP as f64).max(0.0)), "length": round(step(n.at + n.long) - at), "key": n.key, "velocity": round(n.vel as f64), "off_by": n.fine.round()})
            }).collect();
            let _ = reply.send(if notes.is_empty() {
                Err("No single notes were heard there. Give a 'bar' where one voice sings alone, or try another 'lowest'.".into())
            } else {
                Ok(json!({"notes": notes, "first_bar": from,
                    "about": "off_by is how far each note is out of tune, in hundredths of a half note. Leave it out for write_notes."}))
            });
            let _ = tx.send(Job::Measured("AI: listened for a melody. Nothing was changed."));
            ctx.request_repaint();
        });
        Ok(())
    }
    pub fn toned(&mut self, t: Tone, curve: Result<[f32; crate::eqfilter::POINTS], String>) {
        self.balancing = false;
        let insert = &mut self.project.inserts[t.insert];
        let id = match t.slot {
            None if curve.is_ok() && insert.fx.len() < MAX_SLOTS => {
                let new = insert.effect(FxKind::EqFilter);
                new.on = true;
                Some(new.id)
            }
            id => id,
        };
        let mut slot = insert.fx.iter_mut().find(|s| Some(s.id) == id);
        let r = match (curve, slot.as_mut().map(|s| &mut s.effect)) {
            (Err(e), _) => Err(e),
            (Ok(curve), Some(Effect::EqFilter(x))) => {
                x.bank_mut(t.bank).redraw(|i| curve[i]);
                x.sound.draw.bank = t.bank as f32 + 1.0;
                let list: serde_json::Map<_, _> = (curve.iter().enumerate())
                    .map(|(i, v)| (format!("{:.0}", crate::eqfilter::point_hz(i as f32)), json!((*v as f64 * 10.0).round() / 10.0)))
                    .collect();
                Ok(json!({"done": format!("Drew a curve for the tone of {}", self.project.inserts[t.insert].name),
                    "insert": t.insert, "slot": id, "bank": t.bank + 1, "curve_db_by_hz": list,
                    "next": "Listen to it. Set draw.mix below 1 for less of it."}))
            }
            _ => Err("The effect was removed meanwhile.".into()),
        };
        if r.is_ok() {
            self.commit();
        }
        self.say(r.as_ref().map_or_else(|e| format!("AI: {e}"), |v| format!("AI: {}. Ctrl+Z undoes it.", v["done"].as_str().unwrap_or(""))));
        let _ = t.reply.send(r);
    }

    fn listen_for(&mut self, b: Balance) {
        // The tracks are only corrected in the first two rounds.
        let at = if b.pass < 2 { b.at.clone() } else { b.at[..1].to_vec() };
        let songs: Vec<_> = at.iter().map(|w| (*w, self.compile_as(None, |p| *p = b.song.clone()))).collect();
        let rate = self.export_rate();
        // Loaded plugins cannot play two parts of the song at once.
        let bar = self.project.meter.bar() as f64;
        let alone = self.project.plugins().next().is_some();
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let loud = |x: &[[f32; 2]]| crate::listen::loudness(x, rate as f32);
            let hear = |((from, to), song): ((f64, f64), Song)| {
                let part = Some((from * bar, to * bar));
                let r = engine::render_part(song, true, rate, part, true);
                let tracks: Vec<_> = r.taps.inserts.iter().map(|x| loud(x)).collect();
                (tracks, loud(&r.master), -20.0 * (r.squeeze as f64).log10())
            };
            let all: Vec<_> = if alone {
                songs.into_iter().map(hear).collect()
            } else {
                std::thread::scope(|s| {
                    let jobs: Vec<_> = songs.into_iter().map(|x| s.spawn(|| hear(x))).collect();
                    jobs.into_iter().map(|j| j.join().expect("a render does not fail")).collect()
                })
            };
            let _ = tx.send(Job::Heard(Box::new(b), all));
            ctx.request_repaint();
        });
    }

    /// One round of listening is done: correct what it showed, and listen again or finish.
    pub fn heard(&mut self, mut b: Box<Balance>, all: Vec<Heard>) {
        b.pass += 1;
        for (i, n) in &b.by {
            if let Some(l) = all.get(*n).and_then(|h| h.0[*i]) {
                b.heard.insert(*i, l);
            }
        }
        let (_, whole, squeeze) = all[0];
        if b.pass <= 2 {
            for (i, want) in &b.targets {
                let Some(is) = b.heard.get(i) else { continue };
                let by = 10f64.powf((want - is).clamp(-40.0, 40.0) / 40.0) as f32;
                let v = b.song.inserts[*i].volume * by;
                b.song.inserts[*i].volume = v.clamp(0.02, 1.25);
                if v > 1.25 {
                    let mut rest = 1.0f32;
                    for c in b.song.channels.iter_mut().filter(|c| c.insert == *i) {
                        let louder = c.volume * v / 1.25;
                        c.volume = louder.min(1.25);
                        rest = rest.max(louder / 1.25);
                    }
                    // Both volumes are at the top, so the compressor's gain does what is left.
                    if let Some(m) = makeup(&mut b.song.inserts[*i]) {
                        *m = (*m + 40.0 * rest.log10()).min(24.0);
                    }
                }
            }
        }
        if let (Some(is), true) = (whole, (2..PASSES).contains(&b.pass)) {
            let master = &mut b.song.inserts[0];
            if makeup(master).is_none() {
                let comp = CompFx { threshold: -14.0, ratio: 2.0, comp_attack: 0.012, ..CompFx::default() };
                master.add_effect(FxKind::Comp).effect = Effect::Comp(comp);
            }
            // Loud, but not so loud that the limiter flattens the hits.
            let mut more = b.goal - is;
            if squeeze > 3.0 {
                more = more.min(3.0 - squeeze);
            }
            let gain = makeup(master).expect("the master has a compressor now");
            let need = *gain as f64 + more;
            *gain = need.clamp(0.0, 24.0) as f32;
            if need < 0.0 {
                b.song.inserts[0].volume *= 10f64.powf(need / 40.0) as f32;
            }
        }
        if b.pass < PASSES {
            return self.listen_for(*b);
        }
        self.balancing = false;
        let (still, step) = (names(&self.project) == names(&b.song), self.project == self.base);
        if still {
            self.commit();
            for (x, y) in self.project.inserts.iter_mut().zip(&b.song.inserts) {
                x.volume = y.volume;
                if let (Some(x), Some(y)) = (makeup(x), makeup(&mut y.clone())) {
                    *x = *y;
                }
            }
            for (x, y) in self.project.channels.iter_mut().zip(&b.song.channels) {
                x.volume = y.volume;
            }
            self.project.inserts[0].fx = b.song.inserts[0].fx.clone();
            if b.started.is_some() && step {
                self.base = self.project.clone(); // one undo step with the song it finishes
            } else {
                self.commit();
            }
        }
        let round = |v: f64| (v * 10.0).round() / 10.0;
        let rows: Vec<Value> = (b.targets.iter())
            .filter_map(|(i, want)| Some((i, want, b.heard.get(i).copied()?)))
            .map(|(i, want, is)| {
                let mut v = json!({"insert": i, "name": b.song.inserts[*i].name, "loudness": round(is), "volume": round(b.song.inserts[*i].volume as f64 * 100.0) / 100.0});
                if (want - is).abs() > 1.5 {
                    v["wanted"] = json!(want);
                }
                v
            })
            .collect();
        let quiet: Vec<&str> = (b.targets.keys())
            .filter(|i| b.song.channels.iter().any(|c| c.insert == **i) && !b.heard.contains_key(i))
            .map(|i| b.song.inserts[*i].name.as_str())
            .collect();
        let mut out = json!({"measured_bars": [b.at[0].0, b.at[0].1], "loudness_lufs": whole.map(round), "wanted_lufs": round(b.goal),
            "limiter_reduction_db": round(squeeze), "tracks": rows});
        if !quiet.is_empty() {
            out["never_play_so_unchanged"] = json!(quiet);
        }
        if !still {
            out["note"] = json!("The song changed while it was being measured, so its levels were left alone.");
        }
        let r = match b.started {
            Some(mut v) => {
                v["mix"] = out;
                v
            }
            None => {
                out["done"] = json!("Balanced the mix");
                out
            }
        };
        self.say(format!("AI: {}. Ctrl+Z undoes it.", r["done"].as_str().unwrap_or("balanced the mix")));
        let _ = b.reply.send(Ok(r));
    }

    /// The tools for everything around the song. `None` when it is not one of these.
    pub fn ai_app(&mut self, tool: &str, a: &Value) -> Option<mcp::Reply> {
        Some(match tool {
            "get_app" => Ok(self.ai_get_app()),
            "set_app" => self.ai_set_app(a),
            "find_samples" => self.ai_find_samples(a),
            "save_sound" => self.ai_save_sound(a),
            "save_song" => self.ai_save(a),
            "open_song" => self.ai_open(a),
            _ => return None,
        })
    }

    fn ai_get_app(&mut self) -> Value {
        self.devices = audio::devices();
        self.inputs = record::devices();
        let s = &self.settings;
        let or = |v: &str| if v.is_empty() { "system default".to_string() } else { v.to_string() };
        json!({
            "song_file": self.path, "unsaved_changes": self.dirty(), "metronome": self.metronome,
            "output": or(&s.output), "outputs": self.devices, "input": or(&s.input), "inputs": self.inputs, "buffer": s.buffer,
            "sound": match &self.audio { Ok(a) => format!("{} at {} Hz", a.device, a.rate), Err(e) => format!("none: {e}") },
            "midi_keyboards": self.audio.as_ref().map(|a| a.midi_ports.clone()).unwrap_or_default(),
            "midi_in_use_elsewhere": self.audio.as_ref().map(|a| a.midi_busy.clone()).unwrap_or_default(),
            "midi_knob_moved_last": self.links.last.map(|(c, n, v)| json!({"control": n, "midi_channel": c + 1, "value": v})),
            "sample_folders": s.sample_folders, "saved_sounds": s.presets.iter().map(|p| &p.name).collect::<Vec<_>>(),
            "recording": "Only the person can start recording from a microphone or keyboard."
        })
    }

    fn ai_set_app(&mut self, a: &Value) -> mcp::Reply {
        tools::no_strangers(
            a,
            &["metronome", "output", "input", "buffer", "add_sample_folder", "remove_sample_folder"],
        )?;
        let mut next = self.settings.clone();
        let device = |k: &str, known: Vec<String>| -> Result<Option<String>, String> {
            let Some(v) = tools::arg::<String>(a, k)? else { return Ok(None) };
            if v.is_empty() || v.eq_ignore_ascii_case("system default") {
                return Ok(Some(String::new()));
            }
            let found = known.iter().find(|n| **n == v).cloned();
            found.map(Some).ok_or_else(|| format!("There is no {k} '{v}'. Use: system default, {}", known.join(", ")))
        };
        if a.get("output").is_some() {
            next.output = device("output", audio::devices())?.unwrap_or(next.output);
        }
        if a.get("input").is_some() {
            next.input = device("input", record::devices())?.unwrap_or(next.input);
        }
        if let Some(b) = tools::number(a, "buffer", 0.0, 2048.0)? {
            next.buffer = match b as u32 {
                0 => None,
                b if [128, 256, 512, 1024, 2048].contains(&b) => Some(b),
                _ => return Err("'buffer' must be 128, 256, 512, 1024, 2048, or 0 for automatic.".into()),
            };
        }
        if let Some(f) = tools::arg::<PathBuf>(a, "add_sample_folder")? {
            if !f.is_absolute() || !f.is_dir() {
                return Err(format!("There is no folder {}.", f.display()));
            }
            if !next.sample_folders.contains(&f) {
                next.sample_folders.push(f);
            }
        }
        if let Some(f) = tools::arg::<PathBuf>(a, "remove_sample_folder")? {
            next.sample_folders.retain(|x| *x != f);
        }
        if let Some(on) = tools::arg::<bool>(a, "metronome")? {
            self.metronome = on;
            self.send(Cmd::Metronome(on));
        }
        let sound = (&next.output, next.buffer) != (&self.settings.output, self.settings.buffer);
        let listening = next.input != self.settings.input && self.monitor.take().is_some();
        self.settings = next;
        if sound {
            self.connect();
        }
        if listening {
            self.start_monitor();
        }
        self.say("AI: changed the app's settings.");
        let mut v = self.ai_get_app();
        v["done"] = json!("Changed the app's settings");
        Ok(v)
    }

    fn ai_find_samples(&self, a: &Value) -> mcp::Reply {
        tools::no_strangers(a, &["find"])?;
        if self.settings.sample_folders.is_empty() {
            return Err("The person has not added a sample folder yet. set_app can add one they name.".into());
        }
        let find = tools::arg::<String>(a, "find")?.unwrap_or_default().to_lowercase();
        let want: Vec<&str> = find.split_whitespace().collect();
        let mut dirs: Vec<(PathBuf, u32)> = self.settings.sample_folders.iter().map(|f| (f.clone(), 0)).collect();
        let (mut out, mut looked) = (vec![], 0);
        while let Some((d, deep)) = dirs.pop() {
            let mut here: Vec<PathBuf> =
                std::fs::read_dir(&d).into_iter().flatten().flatten().map(|e| e.path()).collect();
            here.sort();
            for p in here {
                looked += 1;
                let hidden = p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
                if hidden || looked > 100_000 {
                    continue;
                }
                if p.is_dir() {
                    // Not through links, which can lead round in a circle.
                    if deep < 12 && !p.is_symlink() {
                        dirs.push((p, deep + 1));
                    }
                } else if files::is_audio(&p) || crate::banks::is_font(&p) || crate::banks::is_sfz(&p) {
                    let text = p.to_string_lossy().to_lowercase();
                    if want.iter().all(|w| text.contains(w)) {
                        out.push(p);
                    }
                }
            }
        }
        out.sort();
        out.dedup();
        let of = out.len();
        out.truncate(200);
        Ok(
            json!({"found": of, "files": out, "use": "add_channel with kind sample, or add_audio_clip, takes these paths"}),
        )
    }

    fn ai_save_sound(&mut self, a: &Value) -> mcp::Reply {
        tools::no_strangers(a, &["channel", "name", "replace"])?;
        let i = tools::index(a, "channel", self.project.channels.len())?;
        let name = tools::need::<String>(a, "name")?.trim().to_string();
        let c = &self.project.channels[i];
        if name.is_empty() || matches!(c.instrument, Instrument::Plugin(_)) {
            return Err("Give a name, and a channel that is not a plugin.".into());
        }
        let taken = self.settings.presets.iter().any(|p| p.name == name);
        if taken && tools::arg::<bool>(a, "replace")? != Some(true) {
            return Err("There is a saved sound with that name. Choose another, or set 'replace'.".into());
        }
        let (instrument, mono, glide) = (c.instrument.clone(), c.mono, c.glide);
        self.settings.presets.retain(|p| p.name != name);
        let (group, about) = (String::new(), String::new());
        self.settings.presets.push(Preset { name: name.clone(), group, about, instrument, mono, glide });
        Ok(json!({"done": format!("Saved the sound {name}")}))
    }

    fn ai_save(&mut self, a: &Value) -> mcp::Reply {
        tools::no_strangers(a, &["path"])?;
        let path = match tools::arg::<PathBuf>(a, "path")? {
            Some(p) => {
                if !p.is_absolute() || !p.extension().is_some_and(|e| e == files::EXT) {
                    return Err("Give a full path that ends in .fbeat.".into());
                }
                if p.exists() && self.path.as_ref() != Some(&p) {
                    return Err("Another file has that name. Choose a new one.".into());
                }
                p
            }
            None if self.new_song.is_on(self.undo.len()) => {
                return Err("This is a different song from the one in the open file. Give a new 'path' for it.".into());
            }
            None => self.path.clone().ok_or("This song has no file yet. Give a 'path'.")?,
        };
        // The person's own last version stays next to it. Saves by the AI after that do not replace it.
        let mut kept = None;
        if path.exists() && !self.ai_saved {
            let name = |n: u32| path.with_extension(format!("before-ai-{n}.{}", files::EXT));
            let to = (1..).map(name).find(|p| !p.exists()).ok_or("There is no free name for a copy.")?;
            std::fs::copy(&path, &to).map_err(|e| format!("Could not keep a copy of the old version: {e}"))?;
            kept = Some(to);
        }
        self.write_song(&path)?;
        self.ai_saved = true;
        Ok(json!({"done": format!("Saved {}", path.display()), "path": path, "old_version": kept}))
    }

    fn ai_open(&mut self, a: &Value) -> mcp::Reply {
        tools::no_strangers(a, &["path"])?;
        let path: PathBuf = tools::need(a, "path")?;
        if self.dirty() {
            return Err("The open song has unsaved changes. Save it first with save_song, or ask the person.".into());
        }
        if self.take.is_some() {
            return Err("The person is recording.".into());
        }
        if !path.is_absolute() || !path.extension().is_some_and(|e| e == files::EXT) {
            return Err("Give the full path of a .fbeat file. import_midi reads MIDI files.".into());
        }
        let (p, strange) = files::load_checked(&path)?;
        self.replace(p, Some(path.clone()));
        self.say(format!("AI: opened {}.", path.display()));
        let mut r = json!({"done": format!("Opened {}", path.display())});
        let missing = self.missing();
        let silent = missing.iter().map(|m| format!("{m} cannot be read, so it is silent."));
        let warnings: Vec<String> = strange.into_iter().chain(silent).collect();
        if !warnings.is_empty() {
            r["warnings"] = json!(warnings);
        }
        Ok(r)
    }
}
