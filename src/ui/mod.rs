mod ai;
mod browser;
mod curve;
mod mixer;
mod piano;
mod playlist;
mod plugins;
mod rack;
mod sampler;
mod shape;
mod sound;
mod widgets;

use crate::audio::{self, Audio};
use crate::auto::{self, Owner, Target};
use crate::dsp::Sample;
use crate::engine::{self, Cmd, Shared, Song};
use crate::files;
use crate::mcp;
use crate::midi;
use crate::model::*;
use crate::record;
use crate::stretch::Plan;
use crate::tools;
use eframe::egui::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender, channel};
use widgets::*;

#[derive(PartialEq, Clone, Copy)]
enum Editor {
    Playlist,
    Piano,
    Curve,
}

/// Something that would discard unsaved work.
#[derive(Clone)]
enum Leave {
    New,
    Demo,
    OpenDialog,
    Open(PathBuf),
    Exit,
}

/// Results from dialog and export threads.
enum Job {
    Open(PathBuf),
    Save(PathBuf),
    SaveCancelled,
    Samples(Vec<PathBuf>),
    Audio(Vec<PathBuf>),
    Folder(PathBuf),
    MidiIn(PathBuf),
    MidiOut(PathBuf),
    Relink(usize, PathBuf),
    Export(PathBuf, bool, bool),
    Exported(Result<PathBuf, String>),
    Stretched(u64, String, Arc<Sample>),
    /// A sample of the song's own sound: its file and seconds.
    Grabbed(crate::sampling::Grab, Result<(PathBuf, f64), String>, Option<Sender<mcp::Reply>>),
    Scanned(Vec<crate::plugins::Found>, Vec<String>),
    /// A round of a balance, with what was heard in each stretch.
    Heard(Box<ai::Balance>, Vec<ai::Heard>),
}

pub struct App {
    project: Project,
    /// The state the next undo step returns to.
    base: Project,
    undo: Vec<Project>,
    redo: Vec<Project>,
    saved: Project,
    path: Option<PathBuf>,
    /// What the engine last received.
    sent: Option<(Project, usize)>,
    samples: HashMap<String, Result<Arc<Sample>, String>>,
    /// Recordings stretched to the tempo, by `Plan::key`.
    stretched: HashMap<u64, Arc<Sample>>,
    /// The newest stretched version of each file, to play while a better one is made.
    latest: HashMap<String, Arc<Sample>>,
    stretching: bool,

    audio: Result<Audio, String>,
    shared: Arc<Shared>,
    settings: files::Settings,
    settings_saved: files::Settings,
    /// A recording in progress, and the tick it starts at once playback runs.
    take: Option<(record::Take, Option<f64>)>,
    /// The microphone, when it plays through the mixer.
    monitor: Option<record::Monitor>,
    inputs: Vec<String>,
    devices: Vec<String>,

    channel: usize,
    pattern: usize,
    insert: usize,
    editor: Editor,
    show_mixer: bool,
    show_audio: bool,
    show_help: bool,
    show_ai: bool,
    /// AI control. Always starts switched off.
    ai: Option<mcp::Server>,
    /// The mix is being measured or sampled, and other AI calls wait for it.
    balancing: bool,
    /// The AI has started another song over the one in the open file.
    new_song: bool,
    /// The file on disk was last written for an AI.
    ai_saved: bool,
    song_mode: bool,
    playing: bool,
    recording: bool,
    metronome: bool,
    octave: i32,
    snap: u32,
    piano: piano::State,
    playlist: playlist::State,
    browser: browser::State,
    sampler: sampler::State,
    curve: curve::State,
    plug: plugins::State,
    /// The effect plugin whose settings list is showing.
    fx_panel: Option<u64>,
    /// Unsaved work left by a crash.
    recovered: Option<Project>,
    rack_paint: Option<bool>,
    preset_name: String,
    /// The channel whose sounds Easy mode lists, and the family it shows.
    browsing: (usize, String),
    /// The effect whose settings show in the mixer.
    slot: u32,
    held: HashMap<Key, (usize, u8)>,
    rec_held: HashMap<(usize, u8), (f64, f32)>,
    levels: [[f32; 2]; INSERTS],

    tx: Sender<Job>,
    ctx: Context,
    rx: Receiver<Job>,
    exporting: bool,
    confirm: Option<Leave>,
    after_save: Option<Leave>,
    exit_ok: bool,
    status: (String, bool),
    title: String,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, open: Option<PathBuf>) -> Self {
        theme(&cc.egui_ctx);
        let (tx, rx) = channel();
        let project = Project::demo();
        let mut a = App {
            ctx: cc.egui_ctx.clone(),
            base: project.clone(),
            saved: project.clone(),
            project,
            undo: vec![],
            redo: vec![],
            path: None,
            sent: None,
            samples: HashMap::new(),
            stretched: HashMap::new(),
            latest: HashMap::new(),
            stretching: false,
            audio: Err(String::new()),
            shared: Arc::default(),
            settings: files::Settings::load(),
            settings_saved: files::Settings::load(),
            take: None,
            monitor: None,
            inputs: vec![],
            devices: vec![],
            channel: 4,
            pattern: 0,
            insert: 0,
            editor: Editor::Playlist,
            show_mixer: true,
            show_audio: false,
            show_help: false,
            show_ai: false,
            ai: None,
            balancing: false,
            new_song: false,
            ai_saved: false,
            song_mode: true,
            playing: false,
            recording: false,
            metronome: false,
            octave: 4,
            snap: STEP,
            piano: Default::default(),
            playlist: Default::default(),
            browser: Default::default(),
            sampler: Default::default(),
            curve: Default::default(),
            plug: Default::default(),
            fx_panel: None,
            recovered: plugins::recovery_file().and_then(|p| files::load(&p).ok()),
            rack_paint: None,
            preset_name: String::new(),
            browsing: (0, String::new()),
            slot: 0,
            held: HashMap::new(),
            rec_held: HashMap::new(),
            levels: [[0.0; 2]; INSERTS],
            tx,
            rx,
            exporting: false,
            confirm: None,
            after_save: None,
            exit_ok: false,
            status: ("Press Space to play the demo song.".into(), false),
            title: String::new(),
        };
        if let Some(p) = open {
            a.open(&p);
        }
        a.connect();
        a
    }

    fn say(&mut self, s: impl Into<String>) {
        self.status = (s.into(), false);
    }
    fn fail(&mut self, s: impl Into<String>) {
        self.status = (s.into(), true);
    }

    // ---- engine ----

    fn connect(&mut self) {
        self.playing = false;
        let listening = self.monitor.take().is_some();
        self.audio = Err(String::new()); // closes the old device before opening the next
        let song = self.compile(false);
        self.audio = audio::open(&self.settings.output, self.settings.buffer, song, self.shared.clone());
        self.plugins_to_rate();
        self.sent = None;
        self.send(Cmd::SongMode(self.song_mode));
        self.send(Cmd::Metronome(self.metronome));
        if let Err(e) = &self.audio {
            self.status = (format!("No sound: {e}"), true);
        } else if listening {
            self.start_monitor();
        }
    }
    /// Plays the microphone through the mixer.
    fn start_monitor(&mut self) {
        let Ok(a) = &self.audio else { return };
        match record::Monitor::start(&self.settings.input, a.remote.mic.clone(), self.shared.clone()) {
            Ok(m) => self.monitor = Some(m),
            Err(e) => self.fail(e),
        }
    }

    fn send(&mut self, c: Cmd) -> bool {
        match &mut self.audio {
            Ok(a) => a.remote.cmds.push(c).is_ok(),
            Err(_) => false,
        }
    }

    /// Loads a sound file once and remembers it, or remembers why it failed.
    fn sound(&mut self, path: &str) -> Option<Arc<Sample>> {
        if path.is_empty() {
            return None;
        }
        if !self.samples.contains_key(path) {
            let r = files::load_audio(Path::new(path)).map(Arc::new);
            if let Err(e) = &r {
                self.fail(e.clone());
            }
            self.samples.insert(path.into(), r);
        }
        self.samples[path].as_ref().ok().cloned()
    }
    /// A sound made ahead from a file. `place` is where it is used: until it is ready, the last one made for there plays.
    fn made(
        &mut self,
        plan: Plan,
        path: &str,
        place: String,
        s: Arc<Sample>,
        whole: bool,
        used: &mut Vec<u64>,
    ) -> Option<Arc<Sample>> {
        let key = plan.key(path);
        used.push(key);
        if let Some(s) = self.stretched.get(&key) {
            return Some(s.clone());
        }
        if whole {
            let s = Arc::new(plan.run(&s));
            self.stretched.insert(key, s.clone());
            return Some(s);
        }
        let last = self.latest.get(&place).cloned();
        // One at a time. The next begins when this one is sent to the engine.
        if !std::mem::replace(&mut self.stretching, true) {
            let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(Job::Stretched(key, place, Arc::new(plan.run(&s))));
                ctx.request_repaint();
            });
        }
        last
    }
    /// Gets the song ready to play. `whole` waits for anything that still has to be worked out.
    fn compile(&mut self, whole: bool) -> Song {
        let sampler = |c: &Channel| match &c.instrument {
            Instrument::Sampler(s) => Some(s.clone()),
            _ => None,
        };
        let samplers: Vec<_> = self.project.channels.iter().map(sampler).collect();
        let clips = self.project.audio.clone();
        let tempo = auto::Tempo::new(&self.project);
        let mut used = vec![];
        let list = (samplers.into_iter().enumerate())
            .map(|(i, s)| {
                let s = s?;
                let x = self.sound(&s.path)?;
                match Plan::sampler(&s, &x, self.project.bpm) {
                    Some(plan) => self.made(plan, &s.path, format!("{i} {}", s.path), x, whole, &mut used),
                    None => Some(x),
                }
            })
            .collect();
        let audio = (clips.iter())
            .map(|c| {
                let s = self.sound(&c.path)?;
                if !c.is_made() {
                    return Some(s);
                }
                self.made(Plan::new(c, &tempo), &c.path, c.path.clone(), s, whole, &mut used)
            })
            .collect();
        self.stretched.retain(|k, _| used.contains(k));
        Song::compile(&self.project, list, self.pattern).with_plugins(&self.nodes()).with_audio(audio)
    }

    fn sync_engine(&mut self) {
        if let Ok(a) = &mut self.audio {
            while a.remote.trash.pop().is_ok() {}
            if a.failed.swap(false, Relaxed) {
                self.audio = Err("the audio device stopped responding.".into());
                self.playing = false;
                self.fail("The audio device was lost. Reconnect it under Options, Audio settings.");
            }
        }
        let stale = self.sent.as_ref().is_none_or(|(p, n)| *n != self.pattern || *p != self.project);
        if stale && self.audio.is_ok() {
            let mut song = self.compile(false);
            song.prepare(self.audio.as_ref().map_or(48000.0, |a| a.rate as f32));
            if self.send(Cmd::Song(Box::new(song))) {
                self.sent = Some((self.project.clone(), self.pattern));
            }
        }
        self.shared.midi_channel.store(self.channel, Relaxed);
        for (i, l) in self.levels.iter_mut().enumerate() {
            for (s, v) in l.iter_mut().enumerate() {
                *v = self.shared.take_peak(i, s).max(*v * 0.86);
            }
        }
    }

    fn set_playing(&mut self, on: bool) {
        if on && self.audio.is_err() {
            self.fail("There is no audio device to play through. Check Options, Audio settings.");
            return;
        }
        if !on {
            self.end_take();
        }
        self.playing = on;
        self.stop_preview();
        self.send(if on { Cmd::Play } else { Cmd::Stop });
        if !on {
            self.rec_held.clear();
        }
    }
    /// Starts recording the microphone. Playback begins once sound comes in.
    fn begin_take(&mut self) {
        if self.audio.is_err() {
            self.fail("There is no audio device to play through. Check Options, Audio settings.");
            return;
        }
        self.set_playing_quiet();
        self.set_song_mode(true);
        match record::Take::start(&self.settings.input, "") {
            Ok(t) => self.take = Some((t, None)),
            Err(e) => self.fail(e),
        }
    }
    fn watch_take(&mut self) {
        let Some((t, None)) = &self.take else { return };
        if t.first().is_some() {
            let from = self.shared.pos();
            self.send(Cmd::Endless(true));
            self.set_playing(true);
            if let Some((_, at)) = &mut self.take {
                *at = Some(from);
            }
            self.say("Recording. Press Space to stop.");
        } else if t.since.elapsed().as_secs() > 4 {
            let path = t.path.clone();
            self.take = None;
            let _ = std::fs::remove_file(path); // it holds nothing yet
            self.fail("No sound came from the input. Check the microphone and its permission.");
        }
    }
    /// Ends the recording and puts it on the playlist, lined up with what was playing.
    fn end_take(&mut self) {
        let Some((mut t, from)) = self.take.take() else { return };
        let to = self.shared.pos();
        self.send(Cmd::Endless(false));
        let whole = match t.finish() {
            Ok(w) => w,
            Err(e) => return self.fail(format!("The recording failed: {e}")),
        };
        let (Some(from), Some(first)) = (from, t.first()) else {
            let _ = std::fs::remove_file(&t.path); // stopped before it began
            return;
        };
        let heard = self.shared.started.load(Relaxed);
        self.add_audio(&t.path, None, from as u32);
        if let Some(c) = self.playlist.chosen.and_then(|i| self.project.audio.get_mut(i)) {
            // The file starts before playback did, so skip up to the moment the song was heard.
            c.offset = (heard.saturating_sub(first) as f64 / 1e9) as f32;
            c.len = ((to - from).ceil() as u32).clamp(STEP, MAX_TICK);
            let (start, len) = (c.start, c.len);
            c.lane = LANES; // out of its own way
            let lane = self.project.free_lane(start, len);
            if let Some(c) = self.project.audio.last_mut() {
                c.lane = lane;
            }
            if whole {
                self.say(format!("Recorded to {}.", t.path.display()));
            } else {
                self.fail("Recorded, but some sound was lost because the computer could not keep up.");
            }
        }
    }
    fn set_song_mode(&mut self, on: bool) {
        if self.song_mode != on {
            if self.take.is_some() {
                self.set_playing(false);
            }
            self.song_mode = on;
            self.send(Cmd::SongMode(on));
        }
    }
    fn note_on(&mut self, channel: usize, key: u8, vel: f32) {
        self.send(Cmd::NoteOn { channel, key, vel });
    }
    fn note_off(&mut self, channel: usize, key: u8) {
        self.send(Cmd::NoteOff { channel, key });
    }

    /// Turns notes captured by the engine into pattern notes.
    fn take_recording(&mut self) {
        let mut got = vec![];
        if let Ok(a) = &mut self.audio {
            while let Ok(r) = a.remote.recorded.pop() {
                got.push(r);
            }
        }
        for r in got {
            if r.on {
                self.rec_held.insert((r.channel, r.key), (r.tick, r.vel));
            } else if let Some((from, vel)) = self.rec_held.remove(&(r.channel, r.key)) {
                let pat = &mut self.project.patterns[self.pattern];
                let total = pat.len();
                let Some(notes) = pat.notes.get_mut(r.channel) else { continue };
                let mut len = r.tick - from;
                if len < 0.0 {
                    len += total as f64;
                }
                let q = self.snap as f64;
                let start = ((from / q).round() * q) as u32 % total;
                let len = ((len / q).round() * q).max(q) as u32;
                notes.retain(|n| !(n.start == start && n.key == r.key));
                notes.push(Note::new(start, len, r.key, vel));
            }
        }
    }

    // ---- document ----

    fn track_undo(&mut self, ctx: &Context) {
        // One mouse gesture is one undo step.
        if !ctx.input(|i| i.pointer.any_down()) {
            self.commit();
        }
    }
    /// Closes the current undo step, if anything changed.
    fn commit(&mut self) {
        if self.project != self.base {
            self.undo.push(std::mem::replace(&mut self.base, self.project.clone()));
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }
    /// Runs the calls an AI assistant has sent.
    fn ai_calls(&mut self, ctx: &Context) {
        // Wait for the mouse: an edit during a drag could remove the thing being dragged.
        if self.confirm.is_some() || ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        while !self.balancing
            && let Some(c) = self.ai.as_ref().and_then(|a| a.calls.try_recv().ok())
        {
            self.commit(); // the person's own work so far stays a separate undo step
            if c.tool == "export" || c.tool == "listen" {
                if let Err(e) = if c.tool == "export" { self.ai_export(&c) } else { self.ai_listen(&c) } {
                    let _ = c.reply.send(Err(e));
                }
                continue;
            }
            if c.tool == "resample" {
                match tools::grab(&self.project, &c.args) {
                    Ok(g) => {
                        self.balancing = true;
                        self.grab(g, Some(c.reply.clone()));
                    }
                    Err(e) => drop(c.reply.send(Err(e))),
                }
                continue;
            }
            if c.tool == "balance" {
                if let Err(e) = self.ai_balance(&c.args, None, c.reply.clone()) {
                    let _ = c.reply.send(Err(e));
                }
                continue;
            }
            let r = self.ai_call(&c.tool, &c.args);
            if self.project != self.base {
                self.commit();
                self.piano.selection.clear();
                self.clamp();
                let what = r.as_ref().ok().and_then(|v| v["done"].as_str()).unwrap_or(&c.tool).to_string();
                self.say(format!("AI: {what}. Ctrl+Z undoes it."));
            }
            // A new song still needs its levels set, which takes some listening.
            if let (Ok(v), "start_song") = (&r, c.tool.as_str()) {
                let args = serde_json::json!({"style": v["style"]});
                let energy = c.args["energy"].as_f64().unwrap_or(0.5);
                let goal =
                    crate::styles::find(v["style"].as_str().unwrap_or("")).map_or(-11.0, crate::styles::loudness);
                let goal = goal + (energy - 0.5) * 2.0;
                if self.ai_balance(&args, Some((goal, v.clone())), c.reply.clone()).is_ok() {
                    continue;
                }
            }
            let _ = c.reply.send(r);
        }
    }
    fn ai_call(&mut self, tool: &str, a: &serde_json::Value) -> mcp::Reply {
        use serde_json::json;
        match tool {
            "undo" | "redo" => {
                let back = tool == "undo";
                if if back { self.undo.is_empty() } else { self.redo.is_empty() } {
                    return Err(format!("There is nothing to {tool}."));
                }
                self.undo(back);
                self.say(format!("AI: {tool}."));
                Ok(json!({"done": tool}))
            }
            "transport" => {
                if tools::need::<String>(a, "action")? == "stop" {
                    self.set_playing(false);
                    return Ok(json!({"playing": false}));
                }
                if tools::need::<String>(a, "action")? == "silence" {
                    self.send(Cmd::Panic);
                    return Ok(json!({"done": "Cut off every note and echo that was still sounding"}));
                }
                let pattern = a.get("pattern").is_some();
                if pattern {
                    self.pattern = tools::index(a, "pattern", self.project.patterns.len())?;
                    self.piano.selection.clear();
                }
                self.set_song_mode(!pattern);
                let bar = a.get("bar").and_then(|b| b.as_f64()).filter(|_| !pattern).unwrap_or(0.0);
                self.send(Cmd::Seek((bar * BAR as f64).clamp(0.0, self.project.song_len() as f64 - 1.0)));
                self.set_playing(true);
                if self.playing {
                    Ok(json!({"playing": true}))
                } else {
                    Err("There is no audio device to play through.".into())
                }
            }
            "get_plugins" | "add_plugin" | "set_plugin" => self.ai_plugins(tool, a),
            _ => {
                if let Some(r) = self.ai_app(tool, a) {
                    return r;
                }
                if tool == "copy_channel" {
                    self.pull_states(); // so the copy of a plugin sounds like the first
                }
                let own = self.settings.presets.clone();
                let mut r = tools::edit(&mut self.project, tool, a, &own)
                    .unwrap_or_else(|| Err(format!("Unknown tool: {tool}")));
                let over = |t: Option<&str>| t == Some("clear_song") || t == Some("start_song");
                let inside = a["calls"].as_array().is_some_and(|c| c.iter().any(|c| over(c["tool"].as_str())));
                self.new_song |= r.is_ok() && self.path.is_some() && (over(Some(tool)) || inside);
                if let (Ok(v), "get_song") = (&mut r, tool) {
                    v["playing"] = json!(self.playing);
                    v["pattern_on_screen"] = json!(self.pattern);
                }
                r
            }
        }
    }
    /// The song as it should sound for a request, without touching what is on screen.
    fn compile_as(&mut self, pattern: Option<usize>, change: impl FnOnce(&mut Project)) -> Song {
        let old = (self.project.clone(), self.pattern);
        self.pattern = pattern.unwrap_or(self.pattern);
        change(&mut self.project);
        let song = self.compile(true);
        (self.project, self.pattern) = old;
        song
    }
    fn ai_listen(&mut self, c: &mcp::Call) -> Result<(), String> {
        let a = &c.args;
        let get = |k: &str, lo: f64| a.get(k).and_then(|v| v.as_f64()).unwrap_or(lo).max(0.0);
        let pattern = a.get("pattern").map(|_| tools::index(a, "pattern", self.project.patterns.len())).transpose()?;
        let only = a.get("channel").map(|_| tools::index(a, "channel", self.project.channels.len())).transpose()?;
        let end = pattern.map_or(self.project.song_len(), |p| self.project.patterns[p].len()) as f64 / BAR as f64;
        let from = if pattern.is_some() { 0.0 } else { get("bar", 0.0) };
        if from >= end {
            return Err(format!("The song ends at bar {end}."));
        }
        let bars = get("bars", if pattern.is_some() { end } else { end - from }).clamp(0.25, 64.0);
        let to = if pattern.is_some() { from + bars } else { (from + bars).min(end) };
        let song = self.compile_as(pattern, |p| {
            if let Some(i) = only {
                p.channels.iter_mut().for_each(|c| c.solo = false);
                (p.channels[i].solo, p.channels[i].mute) = (true, false);
                p.audio.clear();
            }
        });
        let rate = self.export_rate();
        let (p, reply, ctx) = (self.project.clone(), c.reply.clone(), self.ctx.clone());
        self.say("AI: listening...");
        std::thread::spawn(move || {
            let tempo = if pattern.is_some() { auto::Tempo::flat(p.bpm) } else { auto::Tempo::new(&p) };
            let start = tempo.secs(from * BAR as f64);
            let marks: Vec<usize> = (0..=(to - from).ceil() as u32)
                .map(|b| (from + b as f64).min(to) * BAR as f64)
                .map(|t| ((tempo.secs(t) - start) * rate as f64) as usize)
                .collect();
            let part = Some((from * BAR as f64, to * BAR as f64));
            let r = engine::render_part(song, pattern.is_none(), rate, part, true);
            let _ = reply.send(Ok(crate::listen::report(&p, &r, rate, &marks, from as u32)));
            ctx.request_repaint();
        });
        Ok(())
    }
    /// Loaded plugins run at the sound card's rate, so an export with plugins has to match it.
    fn export_rate(&self) -> u32 {
        let plugins = self.project.plugins().next().is_some();
        self.audio.as_ref().ok().filter(|_| plugins).map_or(48000, |a| a.rate)
    }
    fn ai_export(&mut self, c: &mcp::Call) -> Result<(), String> {
        let path = PathBuf::from(tools::need::<String>(&c.args, "path")?);
        let kind = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        if !path.is_absolute() || !["wav", "flac", "mid", files::EXT].contains(&kind.as_str()) {
            return Err("Give a full path that ends in .wav, .flac, .mid or .fbeat.".into());
        }
        if path.exists() {
            return Err("That file exists already. Choose a new name.".into());
        }
        let tracks = c.args.get("tracks").and_then(|v| v.as_bool()).unwrap_or(false);
        let done = serde_json::json!({"exported": path});
        if kind == "mid" {
            let b = midi::export(&self.project)?;
            std::fs::write(&path, b).map_err(|e| format!("Could not export: {e}"))?;
            let _ = c.reply.send(Ok(done));
            return Ok(());
        }
        if kind == files::EXT {
            self.pull_states();
            files::save(&self.project, &path)?;
            let _ = c.reply.send(Ok(done));
            return Ok(());
        }
        self.start_export(path, true, tracks, Some(c.reply.clone()));
        Ok(())
    }
    fn start_export(&mut self, path: PathBuf, song_mode: bool, tracks: bool, reply: Option<Sender<mcp::Reply>>) {
        let song = self.compile(true);
        let rate = self.export_rate();
        self.exporting = true;
        self.say("Exporting...");
        let (p, tx, ctx) = (self.project.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let out = engine::render_part(song, song_mode, rate, None, tracks);
            let r = files::write_song(&path, &out, &p, rate, tracks);
            if let Some(reply) = reply {
                let secs = out.master.len() as f64 / rate as f64;
                let _ = reply.send(r.clone().map(
                    |n| serde_json::json!({"exported": path, "files": n, "seconds": (secs * 10.0).round() / 10.0}),
                ));
            }
            let _ = tx.send(Job::Exported(r.map(|_| path)));
            ctx.request_repaint();
        });
    }
    fn undo(&mut self, back: bool) {
        let from = if back { &mut self.undo } else { &mut self.redo };
        if let Some(p) = from.pop() {
            let before = std::mem::replace(&mut self.project, p);
            self.restore_plugins(&before);
            let to = if back { &mut self.redo } else { &mut self.undo };
            to.push(before);
            self.base = self.project.clone();
            self.piano.selection.clear();
            self.clamp();
        }
    }
    fn clamp(&mut self) {
        self.channel = self.channel.min(self.project.channels.len().saturating_sub(1));
        self.pattern = self.pattern.min(self.project.patterns.len() - 1);
    }
    fn replace(&mut self, p: Project, path: Option<PathBuf>) {
        self.set_playing_quiet();
        self.retire_plugins();
        self.forget_backup();
        self.sent = None;
        self.project = p;
        self.base = self.project.clone();
        self.saved = self.project.clone();
        self.path = path;
        (self.new_song, self.ai_saved) = (false, false);
        self.undo.clear();
        self.redo.clear();
        self.samples.clear();
        self.piano = Default::default();
        self.playlist = Default::default();
        self.pattern = 0;
        self.channel = 0;
        self.send(Cmd::Seek(0.0));
        self.send(Cmd::Panic);
    }
    fn set_playing_quiet(&mut self) {
        if self.playing {
            self.set_playing(false);
        }
    }
    fn open(&mut self, path: &Path) {
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("mid")) {
            self.replace(Project::empty(), None);
            return self.import_midi(path);
        }
        match files::load(path) {
            Ok(p) => {
                self.replace(p, Some(path.into()));
                self.say(format!("Opened {}.", path.display()));
            }
            Err(e) => self.fail(e),
        }
    }
    fn write_song(&mut self, path: &Path) -> Result<(), String> {
        self.pull_states();
        files::save(&self.project, path)?;
        self.plug.touched = false;
        self.forget_backup();
        self.saved = self.project.clone();
        self.say(format!("Saved {}.", path.display()));
        self.path = Some(path.into());
        (self.new_song, self.ai_saved) = (false, false);
        Ok(())
    }
    fn save_to(&mut self, path: PathBuf, ctx: &Context) {
        match self.write_song(&path) {
            Ok(()) => {
                if let Some(l) = self.after_save.take() {
                    self.leave_now(l, ctx);
                }
            }
            Err(e) => {
                self.after_save = None;
                self.fail(e);
            }
        }
    }
    fn save(&mut self, ctx: &Context) {
        match self.path.clone() {
            Some(p) => self.save_to(p, ctx),
            None => self.save_dialog(ctx),
        }
    }
    fn save_dialog(&self, ctx: &Context) {
        self.dialog(ctx, |d| {
            let d = d.add_filter("Ferrobeat project", &[files::EXT]).set_file_name("song.fbeat");
            Some(d.save_file().map_or(Job::SaveCancelled, |p| Job::Save(with_ext(p, files::EXT))))
        });
    }

    fn leave(&mut self, l: Leave, ctx: &Context) {
        if !self.dirty() {
            self.leave_now(l, ctx);
        } else {
            self.confirm = Some(l);
        }
    }
    fn leave_now(&mut self, l: Leave, ctx: &Context) {
        match l {
            Leave::New => self.replace(Project::empty(), None),
            Leave::Demo => self.replace(Project::demo(), None),
            Leave::Open(p) => self.open(&p),
            Leave::OpenDialog => {
                self.dialog(ctx, |d| d.add_filter("Ferrobeat project", &[files::EXT]).pick_file().map(Job::Open))
            }
            Leave::Exit => {
                self.exit_ok = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    /// Runs a file dialog off the UI thread, so the app keeps drawing.
    fn dialog(&self, ctx: &Context, f: impl FnOnce(rfd::FileDialog) -> Option<Job> + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            if let Some(j) = f(rfd::FileDialog::new()) {
                let _ = tx.send(j);
                ctx.request_repaint();
            }
        });
    }
    fn export_dialog(&self, ctx: &Context, ext: &'static str, song: bool, tracks: bool) {
        self.dialog(ctx, move |d| {
            let p = d.add_filter(ext.to_uppercase(), &[ext]).set_file_name(format!("song.{ext}")).save_file()?;
            Some(Job::Export(with_ext(p, ext), song, tracks))
        });
    }
    fn import_midi(&mut self, p: &Path) {
        let r = std::fs::read(p).map_err(|e| format!("Could not open: {e}"));
        match r.and_then(|b| midi::import(&mut self.project, &b)) {
            Ok(n) => {
                self.project.sanitize();
                self.set_song_mode(true);
                self.say(format!("Added {n} channels from the MIDI file. Ctrl+Z takes them out again."));
            }
            Err(e) => self.fail(e),
        }
    }
    fn add_samples(&mut self, paths: Vec<PathBuf>) {
        for p in paths {
            if self.project.channels.len() >= MAX_CHANNELS {
                self.fail(format!("The limit is {MAX_CHANNELS} channels."));
                return;
            }
            match files::load_audio(&p) {
                Ok(s) => {
                    let path = p.to_string_lossy().into_owned();
                    self.samples.insert(path.clone(), Ok(Arc::new(s)));
                    let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    let s = Sampler { path, ..Sampler::default() };
                    self.channel = self.project.add_channel(&name, Instrument::Sampler(s));
                    self.say(format!("Added {name}."));
                }
                Err(e) => self.fail(e),
            }
        }
    }

    fn jobs(&mut self, ctx: &Context) {
        while let Ok(j) = self.rx.try_recv() {
            match j {
                Job::Open(p) => self.open(&p),
                Job::Save(p) => self.save_to(p, ctx),
                Job::SaveCancelled => {
                    self.after_save = None;
                    self.say("Not saved: no file was chosen.");
                }
                Job::Samples(v) => self.add_samples(v),
                Job::Audio(v) => v.iter().for_each(|p| self.add_audio(p, None, 0)),
                Job::MidiIn(p) => self.import_midi(&p),
                Job::MidiOut(p) => {
                    let r = midi::export(&self.project);
                    match r.and_then(|b| std::fs::write(&p, b).map_err(|e| format!("Could not export: {e}"))) {
                        Ok(()) => self.say(format!("Exported {}.", p.display())),
                        Err(e) => self.fail(e),
                    }
                }
                Job::Folder(p) => self.add_folder(p),
                Job::Heard(b, all) => self.heard(b, all),
                Job::Grabbed(g, made, reply) => self.grabbed(g, made, reply),
                Job::Relink(ch, p) => match files::load_audio(&p) {
                    Ok(s) => {
                        let path = p.to_string_lossy().into_owned();
                        self.samples.insert(path.clone(), Ok(Arc::new(s)));
                        if let Some(Channel { instrument: Instrument::Sampler(s), .. }) =
                            self.project.channels.get_mut(ch)
                        {
                            s.path = path;
                            // These were for the old recording.
                            (s.start, s.end, s.loop_from, s.file_bpm) = (0.0, 1.0, 0.0, 0.0);
                            s.slices.clear();
                            s.pads.clear();
                        }
                    }
                    Err(e) => self.fail(e),
                },
                Job::Export(p, song_mode, tracks) => self.start_export(p, song_mode, tracks, None),
                Job::Scanned(found, bad) => {
                    self.plug.scanning = false;
                    self.plug.found = found;
                    self.plug.problems = bad;
                }
                Job::Stretched(key, path, s) => {
                    self.stretching = false;
                    self.latest.insert(path, s.clone());
                    self.stretched.insert(key, s);
                    self.sent = None;
                }
                Job::Exported(r) => {
                    self.exporting = false;
                    match r {
                        Ok(p) => self.say(format!("Exported {}.", p.display())),
                        Err(e) => self.fail(e),
                    }
                }
            }
        }
    }

    // ---- input ----

    fn shortcuts(&mut self, ctx: &Context) {
        if self.confirm.is_some() {
            return;
        }
        let cmd = |k| KeyboardShortcut::new(Modifiers::COMMAND, k);
        let hit = |s: KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(&s));
        if hit(KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::S)) {
            self.save_dialog(ctx);
        }
        if hit(cmd(Key::S)) {
            self.save(ctx);
        }
        if hit(cmd(Key::O)) {
            self.leave(Leave::OpenDialog, ctx);
        }
        if hit(cmd(Key::N)) {
            self.leave(Leave::New, ctx);
        }
        if ctx.egui_wants_keyboard_input() {
            self.release_held();
            return;
        }
        // Undo in the middle of a drag would pull the dragged item out from under the mouse.
        if ctx.input(|i| i.pointer.any_down()) {
            ctx.input_mut(|i| {
                for k in [Key::Z, Key::Y] {
                    i.consume_key(Modifiers::COMMAND, k);
                }
                i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
            });
        }
        if hit(KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)) || hit(cmd(Key::Y)) {
            self.undo(false);
        }
        if hit(cmd(Key::Z)) {
            self.undo(true);
        }
        let key = |k| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if key(Key::Space) {
            self.set_playing(!self.playing);
        }
        if key(Key::F5) {
            self.editor = Editor::Playlist;
        }
        if key(Key::F6) {
            self.browser.open = !self.browser.open;
        }
        if key(Key::F7) {
            self.editor = Editor::Piano;
        }
        if key(Key::F8) {
            self.editor = Editor::Curve;
        }
        if key(Key::F9) {
            self.show_mixer = !self.show_mixer;
        }
        if key(Key::F1) {
            self.show_help = !self.show_help;
        }
        // Two rows of the computer keyboard act as a two-octave piano.
        use Key::*;
        const PIANO: [Key; 25] =
            [Z, S, X, D, C, V, G, B, H, N, J, M, Q, Num2, W, Num3, E, R, Num5, T, Num6, Y, Num7, U, I];
        if !ctx.input(|i| i.focused) {
            self.release_held();
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            let Event::Key { key, physical_key, pressed, repeat, modifiers } = e else { continue };
            let k = physical_key.unwrap_or(key);
            if pressed && !repeat && !modifiers.any() && !self.project.channels.is_empty() {
                if let Some(n) = PIANO.iter().position(|p| *p == k) {
                    let note = (self.octave * 12 + n as i32).clamp(0, 127) as u8;
                    self.held.insert(k, (self.channel, note));
                    self.note_on(self.channel, note, 0.8);
                }
            } else if !pressed && let Some((c, n)) = self.held.remove(&k) {
                self.note_off(c, n);
            }
        }
    }
    fn release_held(&mut self) {
        for (_, (c, n)) in std::mem::take(&mut self.held) {
            self.note_off(c, n);
        }
    }

    // ---- top level layout ----

    fn toolbar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New  (Ctrl+N)").clicked() {
                    self.leave(Leave::New, &ctx);
                }
                if ui.button("Open...  (Ctrl+O)").clicked() {
                    self.leave(Leave::OpenDialog, &ctx);
                }
                if ui.button("Open demo song").clicked() {
                    self.leave(Leave::Demo, &ctx);
                }
                ui.separator();
                if ui.button("Save  (Ctrl+S)").clicked() {
                    self.save(&ctx);
                }
                if ui.button("Save as...  (Ctrl+Shift+S)").clicked() {
                    self.save_dialog(&ctx);
                }
                ui.separator();
                if ui.button("Import MIDI file...").clicked() {
                    self.dialog(&ctx, |d| {
                        d.add_filter("MIDI file", &["mid", "midi", "MID"]).pick_file().map(Job::MidiIn)
                    });
                }
                ui.add_enabled_ui(!self.exporting, |ui| {
                    if ui.button("Export song to WAV...").clicked() {
                        self.export_dialog(&ctx, "wav", true, false);
                    }
                    if ui.button("Export song to FLAC...").clicked() {
                        self.export_dialog(&ctx, "flac", true, false);
                    }
                    let r = ui.button("Export song and every track to WAV...");
                    if r.on_hover_text("One more file for each mixer insert, to finish the mix elsewhere").clicked() {
                        self.export_dialog(&ctx, "wav", true, true);
                    }
                    if ui.button("Export notes to MIDI...").clicked() {
                        self.dialog(&ctx, |d| {
                            let p = d.add_filter("MIDI file", &["mid"]).set_file_name("song.mid").save_file()?;
                            Some(Job::MidiOut(with_ext(p, "mid")))
                        });
                    }
                    if ui.button("Export pattern to WAV...").clicked() {
                        self.export_dialog(&ctx, "wav", false, false);
                    }
                });
                ui.separator();
                if ui.button("Quit").clicked() {
                    self.leave(Leave::Exit, &ctx);
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui.add_enabled(!self.undo.is_empty(), Button::new("Undo  (Ctrl+Z)")).clicked() {
                    self.undo(true);
                }
                if ui.add_enabled(!self.redo.is_empty(), Button::new("Redo  (Ctrl+Y)")).clicked() {
                    self.undo(false);
                }
            });
            ui.menu_button("Options", |ui| {
                if ui.button("Audio settings...").clicked() {
                    self.devices = audio::devices();
                    self.inputs = record::devices();
                    self.show_audio = true;
                }
                if ui.button("AI control (MCP)...").clicked() {
                    self.show_ai = true;
                }
                if ui.button("Silence everything").clicked() {
                    self.send(Cmd::Panic);
                }
                if ui.button("Shortcuts  (F1)").clicked() {
                    self.show_help = true;
                }
            });
            let r = ui.selectable_label(self.browser.open, "Sounds").on_hover_text("Browse your sample folders (F6)");
            if r.clicked() {
                self.browser.open = !self.browser.open;
            }
            ui.separator();

            let mut song = self.song_mode;
            if ui.selectable_label(!song, "Pattern").on_hover_text("Loop the current pattern").clicked() {
                song = false;
            }
            if ui.selectable_label(song, "Song").on_hover_text("Play the playlist").clicked() {
                song = true;
            }
            self.set_song_mode(song);

            let (r, resp) = ui.allocate_exact_size(vec2(34.0, 26.0), Sense::click());
            let p = ui.painter();
            p.rect_filled(r, 4.0, if self.playing { ACCENT } else { RAISED });
            let c = r.center();
            if self.playing {
                p.rect_filled(Rect::from_center_size(c, vec2(10.0, 10.0)), 1.0, Color32::BLACK);
            } else {
                let tri = vec![c + vec2(-4.0, -6.0), c + vec2(7.0, 0.0), c + vec2(-4.0, 6.0)];
                p.add(Shape::convex_polygon(tri, GREEN, Stroke::NONE));
            }
            if resp.on_hover_text("Play or stop (Space)").clicked() {
                self.set_playing(!self.playing);
            }
            let (r, resp) = ui.allocate_exact_size(vec2(30.0, 26.0), Sense::click());
            ui.painter().rect_filled(r, 4.0, if self.recording { RED } else { RAISED });
            ui.painter().circle_filled(r.center(), 5.5, if self.recording { Color32::WHITE } else { RED });
            if resp.on_hover_text("Record notes you play into the current pattern").clicked() {
                self.recording = !self.recording;
                self.send(Cmd::Record(self.recording));
                if self.recording {
                    self.set_song_mode(false);
                    self.say("Recording is armed. Press Space, then play notes on your keyboard.");
                }
            }
            if self.recording && self.song_mode {
                self.recording = false;
                self.send(Cmd::Record(false));
            }
            let mut mic = self.take.is_some();
            if toggle(ui, &mut mic, "Mic", RED, "Record a microphone or instrument onto the playlist").clicked() {
                if mic { self.begin_take() } else { self.set_playing(false) }
            }
            let mut on = self.monitor.is_some();
            let tip = "Hear the microphone through the selected mixer insert and its effects. Use headphones, or it will howl.";
            if toggle(ui, &mut on, "Listen", ACCENT, tip).clicked() {
                self.monitor = None;
                if on {
                    self.start_monitor();
                    let to = self.project.inserts[self.insert].name.clone();
                    if self.monitor.is_some() {
                        self.say(format!("The microphone plays through {to}. Select another insert to move it."));
                    }
                }
            }
            if toggle(ui, &mut self.metronome, "Click", ACCENT, "Metronome").clicked() {
                self.send(Cmd::Metronome(self.metronome));
            }
            ui.separator();
            let moving = self.project.curves.iter().any(|c| c.target == Target::Tempo);
            if moving && self.playing && self.song_mode {
                let now = auto::Tempo::new(&self.project).bpm(self.shared.pos());
                ui.add(Button::new(RichText::new(format!("{now:.1} BPM")).color(GREEN)))
                    .on_hover_text("A curve controls the tempo");
            } else {
                let v = DragValue::new(&mut self.project.bpm);
                let r = ui.add(v.range(20.0..=400.0).speed(0.2).max_decimals(2).suffix(" BPM"));
                automate_menu(&r, || (Target::Tempo, None));
                r.on_hover_text("Tempo. Right-click to change it during the song");
            }
            ui.add(Knob::new(&mut self.project.swing, 0.0..=1.0, 0.0, "Swing").size(24.0).fmt(pct));
            ui.separator();

            let pos = self.shared.pos();
            let bar = (pos / BAR as f64) as u32 + 1;
            let step = (pos % BAR as f64 / STEP as f64) as u32 + 1;
            ui.label(RichText::new(format!("{bar:>3}:{step:02}")).monospace().size(18.0).color(ACCENT))
                .on_hover_text("Bar and step");
            ui.separator();

            ComboBox::from_id_salt("pattern")
                .width(150.0)
                .selected_text(self.project.patterns[self.pattern].name.clone())
                .show_ui(ui, |ui| {
                    for (i, p) in self.project.patterns.iter().enumerate() {
                        if ui.selectable_label(i == self.pattern, &p.name).clicked() {
                            self.pattern = i;
                            self.piano.selection.clear();
                        }
                    }
                });
            if ui.button("+").on_hover_text("New pattern").clicked() {
                self.pattern = self.project.add_pattern();
                self.piano.selection.clear();
            }
            ui.menu_button("Pattern...", |ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut self.project.patterns[self.pattern].name);
                if ui.button("Duplicate").clicked() {
                    let mut p = self.project.patterns[self.pattern].clone();
                    p.name += " copy";
                    self.project.patterns.push(p);
                    self.pattern = self.project.patterns.len() - 1;
                }
                if ui.add_enabled(self.project.patterns.len() > 1, Button::new("Delete, with its clips")).clicked() {
                    self.project.remove_pattern(self.pattern);
                    self.piano.selection.clear();
                    self.clamp();
                }
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(14.0, 26.0), Sense::hover());
                for s in 0..2 {
                    let x = r.left() + s as f32 * 7.0;
                    meter(ui.painter(), Rect::from_min_size(pos2(x, r.top()), vec2(6.0, 26.0)), self.levels[0][s]);
                }
                let load = f32::from_bits(self.shared.load.load(Relaxed));
                // In a small window it would cover the buttons.
                if ui.available_width() > 75.0 {
                    ui.label(RichText::new(format!("CPU {:.0}%", load * 100.0)).color(DIM))
                        .on_hover_text(format!("{} voices sounding", self.shared.voices.load(Relaxed)));
                }
                if self.ai.is_some()
                    && ui
                        .button(RichText::new("AI on").color(GREEN))
                        .on_hover_text("An AI assistant can edit this song. Click for settings")
                        .clicked()
                {
                    self.show_ai = true;
                }
            });
        });
    }

    fn windows(&mut self, ctx: &Context) {
        self.plugin_picker(ctx);
        self.fx_window(ctx);
        if let Some(p) = self.recovered.clone() {
            let held = p.clone();
            Modal::new(Id::unique("recover")).show(ctx, |ui| {
                ui.heading("Bring back your unsaved song?");
                ui.label("Ferrobeat closed unexpectedly last time and kept a copy of your work.");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Bring it back").clicked() {
                        self.recovered = None;
                        self.replace(p, None);
                        self.plug.touched = true;
                    }
                    let r = ui.button("Bring it back with plugins off");
                    if r.on_hover_text("Use this if a plugin caused the crash. You can load each one again later.")
                        .clicked()
                    {
                        self.recovered = None;
                        self.replace(held, None);
                        self.hold_plugins();
                        self.plug.touched = true;
                    }
                    if ui.button("Discard it").clicked() {
                        self.recovered = None;
                        self.forget_backup();
                    }
                });
            });
        }
        if let Some(l) = self.confirm.clone() {
            Modal::new(Id::unique("confirm")).show(ctx, |ui| {
                ui.heading("Save your changes first?");
                ui.label("This song has changes that are not saved.");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        self.confirm = None;
                        self.after_save = Some(l.clone());
                        self.save(ctx);
                    }
                    if ui.button("Discard changes").clicked() {
                        self.confirm = None;
                        self.leave_now(l.clone(), ctx);
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm = None;
                    }
                });
            });
        }
        let mut open = self.show_audio;
        Window::new("Audio settings").open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
            let mut change = false;
            Grid::new("audio").num_columns(2).show(ui, |ui| {
                ui.label("Output");
                let shown =
                    if self.settings.output.is_empty() { "System default" } else { &self.settings.output }.to_string();
                ComboBox::from_id_salt("dev").width(280.0).selected_text(shown).show_ui(ui, |ui| {
                    change |= ui.selectable_value(&mut self.settings.output, String::new(), "System default").changed();
                    for d in &self.devices {
                        change |= ui.selectable_value(&mut self.settings.output, d.clone(), d).changed();
                    }
                });
                ui.end_row();
                ui.label("Input");
                let name = |s: &str| if s.is_empty() { "System default".to_string() } else { s.to_string() };
                let old = self.settings.input.clone();
                ComboBox::from_id_salt("in").width(280.0).selected_text(name(&self.settings.input)).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.settings.input, String::new(), "System default");
                    for d in &self.inputs {
                        ui.selectable_value(&mut self.settings.input, d.clone(), d);
                    }
                });
                if self.settings.input != old && self.monitor.take().is_some() {
                    self.start_monitor();
                }
                ui.end_row();
                ui.label("Buffer");
                let name = |b: Option<u32>| b.map_or("Automatic".into(), |b| format!("{b} samples"));
                ComboBox::from_id_salt("buf").selected_text(name(self.settings.buffer)).show_ui(ui, |ui| {
                    for b in [None, Some(128), Some(256), Some(512), Some(1024), Some(2048)] {
                        change |= ui.selectable_value(&mut self.settings.buffer, b, name(b)).changed();
                    }
                });
                ui.end_row();
                ui.label("Status");
                match &self.audio {
                    Ok(a) => ui.label(format!("{} at {} Hz", a.device, a.rate)),
                    Err(e) => ui.colored_label(RED, e),
                };
                ui.end_row();
                ui.label("MIDI input");
                ui.label(match &self.audio {
                    Ok(a) if !a.midi_ports.is_empty() => a.midi_ports.join(", "),
                    _ => "No keyboard found".into(),
                });
                ui.end_row();
            });
            ui.label(
                RichText::new("Smaller buffers respond faster. Raise the buffer if the sound crackles.").color(DIM),
            );
            if ui.button("Reconnect audio and MIDI").clicked() || change {
                self.connect();
                if self.audio.is_ok() {
                    self.say("Audio connected.");
                }
            }
        });
        self.show_audio = open;
        let mut open = self.show_ai;
        Window::new("AI control").open(&mut open).resizable(false).collapsible(false).default_width(520.0).show(ctx, |ui| {
            let mut on = self.ai.is_some();
            if ui.checkbox(&mut on, "Let an AI assistant on this computer edit the open song").changed() {
                self.ai = None;
                if on {
                    let c = ctx.clone();
                    match mcp::Server::start(move || c.request_repaint()) {
                        Ok(s) => self.ai = Some(s),
                        Err(e) => self.fail(e),
                    }
                }
            }
            ui.label("It turns off again when you close the app. Every edit it makes can be undone with Ctrl+Z. It can save the song and open others, but never while you have unsaved changes, and before it first saves over a file it keeps a copy of yours next to it. It cannot record you.");
            ui.separator();
            let exe = std::env::current_exe().unwrap_or_default().to_string_lossy().into_owned();
            let mut row = |title: &str, text: String| {
                ui.horizontal(|ui| {
                    ui.label(title);
                    if ui.button("Copy").clicked() {
                        ctx.copy_text(text.clone());
                    }
                });
                ui.add(Label::new(RichText::new(text).monospace().size(12.0).color(DIM)).wrap());
            };
            row("Set up Claude Code, once:", format!("claude mcp add ferrobeat -- \"{exe}\" --mcp"));
            let config = serde_json::json!({"mcpServers": {"ferrobeat": {"command": exe, "args": ["--mcp"]}}});
            row("Or add this to the settings of another assistant:", serde_json::to_string_pretty(&config).unwrap_or_default());
        });
        self.show_ai = open;
        Window::new("Shortcuts").open(&mut self.show_help).resizable(false).collapsible(false).show(ctx, |ui| {
            Grid::new("help").num_columns(2).striped(true).show(ui, |ui| {
                for (k, d) in [
                    ("Space", "Play or stop"),
                    ("F5 / F7 / F8 / F9", "Playlist / piano roll / automation / mixer"),
                    ("Z to M, Q to I", "Play the selected channel"),
                    ("Left click", "Add a step, note or clip; drag to move it"),
                    ("Drag right edge", "Change length"),
                    ("Right click", "Delete"),
                    ("Ctrl + drag", "Select notes or clips"),
                    ("Ctrl + A / C / X / V, Delete", "Select all, copy, cut, paste, delete notes or clips"),
                    ("Ctrl + B", "Repeat the selected clips after themselves"),
                    ("Shift + click a clip", "Cut it in two"),
                    ("Shift or Ctrl + Up / Down", "Move notes by a semitone or an octave"),
                    ("Ctrl + Q, Ctrl + L", "Quantize notes, join each to the next"),
                    ("Alt while dragging", "Ignore the grid"),
                    ("Wheel, Shift + wheel", "Scroll"),
                    ("Ctrl + wheel", "Zoom"),
                    ("Right click a knob", "Automate it on the playlist"),
                    ("F6", "Browse your samples"),
                    ("Drop sound files", "On the playlist: audio clips. Elsewhere: sampler channels"),
                ] {
                    ui.label(RichText::new(k).strong());
                    ui.label(d);
                    ui.end_row();
                }
            });
        });
    }
}

fn with_ext(p: PathBuf, ext: &str) -> PathBuf {
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)) {
        return p;
    }
    let mut s = p.into_os_string();
    s.push(".");
    s.push(ext);
    s.into()
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.ai = None;
        self.take = None;
        self.sampler.take = None;
        // The engine goes first, then plugins are destroyed here on the main thread.
        self.audio = Err(String::new());
        self.plug.close_all();
        self.forget_backup();
    }

    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.jobs(ctx);
        self.take_recording();
        self.watch_take();
        self.shared.mic_insert.store(self.insert, Relaxed);
        if self.monitor.as_ref().is_some_and(|m| m.gone.load(Relaxed)) {
            self.monitor = None;
            self.fail("The microphone went away.");
        }
        if self.settings != self.settings_saved {
            self.settings_saved = self.settings.clone();
            if let Err(e) = self.settings.save() {
                self.fail(e);
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.exit_ok && self.dirty() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.confirm = Some(Leave::Exit);
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        let (projects, wavs): (Vec<_>, Vec<_>) =
            dropped.into_iter().partition(|p| p.extension().is_some_and(|e| e == files::EXT));
        let (midis, wavs): (Vec<_>, Vec<_>) =
            wavs.into_iter().partition(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mid")));
        midis.iter().for_each(|p| self.import_midi(p));
        // Where the pointer is decides what a dropped file becomes.
        let playlist = self.playlist.area.filter(|_| self.editor == Editor::Playlist);
        match (playlist, ctx.input(|i| i.pointer.latest_pos())) {
            (Some(r), Some(p)) if r.contains(p) => wavs.iter().for_each(|w| self.add_audio(w, None, 0)),
            _ => self.add_samples(wavs),
        }
        if let Some(p) = projects.into_iter().next() {
            self.leave(Leave::Open(p), ctx);
        }
        self.ai_calls(ctx);
        self.plugin_upkeep(ctx);
        self.sync_engine();
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.shortcuts(&ctx);
        Panel::top("bar").show(ui, |ui| {
            ui.add_space(3.0);
            self.toolbar(ui);
            ui.add_space(3.0);
        });
        Panel::bottom("status").show(ui, |ui| {
            let c = if self.status.1 { RED } else { DIM };
            ui.label(RichText::new(&self.status.0).color(c));
        });
        if self.show_mixer {
            Panel::bottom("mixer").exact_size(226.0).resizable(false).show(ui, |ui| self.mixer(ui));
        }
        if self.browser.open {
            Panel::left("sounds").default_size(210.0).size_range(150.0..=420.0).show(ui, |ui| self.browser(ui));
        }
        Panel::left("rack").default_size(600.0).size_range(420.0..=900.0).show(ui, |ui| self.rack(ui));
        CentralPanel::default().frame(Frame::new().fill(BG)).show(ui, |ui| {
            Frame::new().fill(PANEL).inner_margin(5.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                // Never wrap: a second row would shift the playlist under the mouse in mid-click.
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.editor, Editor::Playlist, "Playlist");
                    ui.selectable_value(&mut self.editor, Editor::Piano, "Piano roll");
                    ui.selectable_value(&mut self.editor, Editor::Curve, "Automation");
                    ui.separator();
                    ui.label(RichText::new("Grid").color(DIM));
                    let names = [
                        (BAR, "Bar"),
                        (PPQ, "Beat"),
                        (STEP * 2, "1/8"),
                        (STEP, "1/16"),
                        (STEP / 2, "1/32"),
                        (32, "1/8 triplet"),
                        (16, "1/16 triplet"),
                    ];
                    let cur = names.iter().find(|n| n.0 == self.snap).map_or("", |n| n.1);
                    ComboBox::from_id_salt("snap").width(90.0).selected_text(cur).show_ui(ui, |ui| {
                        for (v, n) in names {
                            ui.selectable_value(&mut self.snap, v, n);
                        }
                    });
                    ui.separator();
                    if self.editor == Editor::Curve {
                        self.curve_header(ui);
                        return;
                    }
                    if self.editor == Editor::Playlist && self.audio_header(ui) {
                        return;
                    }
                    let t = match self.editor {
                        Editor::Playlist => format!("Click to place: {}", self.project.patterns[self.pattern].name),
                        _ => self.project.channels.get(self.channel).map_or("No channel".into(), |c| {
                            format!("{} in {}", c.name, self.project.patterns[self.pattern].name)
                        }),
                    };
                    ui.label(RichText::new(t).color(DIM));
                });
            });
            match self.editor {
                Editor::Playlist => self.playlist(ui),
                Editor::Piano => self.piano(ui),
                Editor::Curve => self.curve(ui),
            }
        });
        self.windows(&ctx);
        self.knob_news(&ctx);
        self.track_undo(&ctx);

        let file = self.path.as_ref().and_then(|p| p.file_stem()).map_or("Untitled".into(), |s| s.to_string_lossy());
        let title = format!("{}{file} - Ferrobeat", if self.dirty() { "* " } else { "" });
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        // Meters and the playhead need steady redraws only while there is sound.
        let busy = self.playing
            || self.take.is_some()
            || self.sampler.take.is_some()
            || self.plugin_windows_open()
            || self.levels[0][0] > 0.0005
            || self.shared.voices.load(Relaxed) > 0;
        ctx.request_repaint_after_secs(if busy { 1.0 / 60.0 } else { 0.1 });
    }
}
