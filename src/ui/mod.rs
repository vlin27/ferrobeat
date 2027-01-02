mod ai;
mod bass;
mod shared;
mod strings_keys;
mod super_sampler;
mod super_synth;
mod browser;
mod curve;
mod drums;
mod distortion;
mod echoroom;
mod eqfilter;
mod face;
mod loudness;
mod heads;
mod icons;
mod large;
mod links;
mod mixer;
mod movement;
mod open;
mod moves;
mod panels;
mod piano;
mod playlist;
mod plugins;
mod rack;
mod sampler;
mod shape;
mod song;
mod sound;
mod stereo;
mod voice;
mod widgets;

use crate::audio::{self, Audio};
use crate::auto::{self, Owner, Target};
use crate::dsp::Sample;
use crate::dsp::super_sampler::Rec;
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
    Steps,
    Piano,
    Curve,
    Audio,
    Sampler,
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
    /// Recordings for a Sampler, how to spread them, and whether those that are there go.
    Recordings(usize, Vec<PathBuf>, Option<crate::recordings::Spread>, bool),
    /// A recording or picture for a set of overtones: channel, layer and which set.
    Frames(usize, usize, usize, PathBuf, bool),
    /// Sound files for a pad of a Drums channel.
    PadSamples(usize, usize, Vec<PathBuf>),
    Export(PathBuf, bool, bool),
    /// An AI's call is over that only measured something.
    Measured(&'static str),
    /// The file, and the sounds that could not be read for it.
    Exported(Result<(PathBuf, Vec<String>), String>),
    Stretched(u64, String, Arc<Sample>),
    /// A sample of the song's own sound: its file and seconds.
    Grabbed(crate::sampling::Grab, Result<(PathBuf, f64), String>, Option<Sender<mcp::Reply>>),
    Scanned(Vec<crate::plugins::Found>, Vec<String>),
    /// A round of a balance, with what was heard in each stretch.
    Heard(Box<ai::Balance>, Vec<ai::Heard>),
    /// What an insert sounds like, for the curve that evens it out.
    Toned(Box<ai::Tone>, Result<[f32; crate::eqfilter::POINTS], String>),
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
    /// The same made ready for the large Sampler. None is a file that could not be read.
    recs: HashMap<String, Option<Arc<Rec>>>,
    /// The pad of a Drums channel that is picked, whether it waits for its key, and which one the pointer is on.
    pad: usize,
    learn: bool,
    over_pad: Option<usize>,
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
    /// The mixer controls at the end of each track.
    show_mixer: bool,
    show_sound: bool,
    show_fx: bool,
    /// The steps of every channel show, not only those of the track.
    all_steps: bool,
    /// The panel that last changed its size.
    sized: Option<(String, f32)>,
    show_audio: bool,
    show_help: bool,
    show_ai: bool,
    /// AI control. Always starts switched off.
    ai: Option<mcp::Server>,
    /// The mix is being measured or sampled, and other AI calls wait for it.
    balancing: bool,
    /// The AI has started another song over the one in the open file.
    new_song: NewSong,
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
    /// Which setting `By section` changes.
    over: usize,
    /// A copied part: its track and where in the song it was.
    part: Option<(usize, std::ops::Range<u32>)>,
    plug: plugins::State,
    links: links::State,
    /// The effect plugin whose settings list is showing.
    fx_panel: Option<u64>,
    /// Unsaved work left by a crash.
    recovered: Option<Project>,
    rack_paint: Option<bool>,
    preset_name: String,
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
        #[cfg(target_os = "macos")]
        {
            crate::mac::ask_before_quitting(&cc.egui_ctx);
            crate::mac::draw_here();
        }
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
            recs: HashMap::new(),
            pad: 0,
            learn: false,
            over_pad: None,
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
            editor: Editor::Steps,
            show_mixer: true,
            show_sound: true,
            show_fx: true,
            all_steps: false,
            sized: None,
            show_audio: false,
            show_help: false,
            show_ai: false,
            ai: None,
            balancing: false,
            new_song: NewSong::default(),
            ai_saved: false,
            song_mode: true,
            playing: false,
            recording: false,
            metronome: false,
            octave: 4,
            snap: STEP,
            piano: Default::default(),
            playlist: Default::default(),
            browser: browser::State::new(),
            sampler: Default::default(),
            curve: Default::default(),
            over: 0,
            part: None,
            plug: Default::default(),
            links: Default::default(),
            fx_panel: None,
            recovered: plugins::recovery_file().and_then(|p| files::load(&p).ok()),
            rack_paint: None,
            preset_name: String::new(),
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
        } else {
            a.pick_track(0);
        }
        a.connect();
        a
    }

    fn say(&mut self, s: impl Into<String>) {
        self.status = (s.into().replace("Ctrl+Z", &key_names("Ctrl+Z")), false);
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
        let ctx = self.ctx.clone();
        self.audio = audio::open(&self.settings.output, self.settings.buffer, song, self.shared.clone(), move || ctx.request_repaint());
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
    /// The recordings that all Samplers play, made ready to be read at any speed. Those not known yet are loaded side by side.
    fn recordings(&mut self) -> Vec<Vec<Option<Arc<Rec>>>> {
        let paths = |c: &Channel| match &c.instrument {
            Instrument::SuperSampler(s) => s.recs.iter().map(|r| r.set.path.clone()).collect(),
            _ => vec![],
        };
        let all: Vec<Vec<String>> = self.project.channels.iter().map(paths).collect();
        let used: std::collections::HashSet<&String> = all.iter().flatten().filter(|p| !p.is_empty()).collect();
        self.recs.retain(|p, _| used.contains(p));
        let new: Vec<&String> = used.into_iter().filter(|p| !self.recs.contains_key(*p)).collect();
        let many = std::thread::available_parallelism().map_or(2, |n| n.get());
        let made: Vec<_> = std::thread::scope(|t| {
            let samples = &self.samples;
            let one = move |p: &String| {
                // The file may have been read already, or have failed.
                let s = samples.get(p).cloned().unwrap_or_else(|| files::load_audio(Path::new(p)).map(Arc::new));
                (p.clone(), s.map(|s| Arc::new(Rec::new(s))))
            };
            let runs: Vec<_> = new.chunks(new.len().div_ceil(many).max(1)).map(|l| t.spawn(move || l.iter().map(|p| one(p)).collect::<Vec<_>>())).collect();
            runs.into_iter().flat_map(|r| r.join().unwrap_or_default()).collect()
        });
        for (p, r) in made {
            if let Err(e) = &r {
                self.fail(e.clone());
            }
            self.recs.insert(p, r.ok());
        }
        all.iter().map(|v| v.iter().map(|p| self.recs.get(p).cloned().flatten()).collect()).collect()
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
        let files: Vec<Vec<String>> =
            self.project.channels.iter().map(|c| c.instrument.pad_files().map(String::from).collect()).collect();
        let layers = files.iter().map(|l| l.iter().map(|f| self.sound(f)).collect()).collect();
        self.stretched.retain(|k, _| used.contains(k));
        let recs = self.recordings();
        Song::compile(&self.project, list, self.pattern).with_layers(layers).with_recs(recs).with_plugins(&self.nodes()).with_audio(audio)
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
        if !on && self.playing {
            // Keys that are still down when the recording stops were played too.
            self.take_recording();
            let to = self.shared.pos();
            for (at, (from, vel)) in std::mem::take(&mut self.rec_held) {
                self.keep_note(at, from, to, vel);
            }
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
                self.keep_note((r.channel, r.key), from, r.tick, vel);
            }
        }
    }
    fn keep_note(&mut self, (channel, key): (usize, u8), from: f64, to: f64, vel: f32) {
        let q = self.snap as f64;
        let pat = &mut self.project.patterns[self.pattern];
        let total = pat.len();
        let Some(notes) = pat.notes.get_mut(channel) else { return };
        let len = if to < from { to - from + total as f64 } else { to - from };
        let start = ((from / q).round() * q) as u32 % total;
        let len = ((len / q).round() * q).max(q) as u32;
        notes.retain(|n| !(n.start == start && n.key == key));
        notes.push(Note::new(start, len, key, vel));
    }

    // ---- document ----

    fn track_undo(&mut self, ctx: &Context) {
        // One mouse gesture is one undo step, and so is one turn of a MIDI knob.
        if !ctx.input(|i| i.pointer.any_down()) && !self.links.turning() {
            self.commit();
        }
    }
    /// Closes the current undo step, if anything changed.
    fn commit(&mut self) {
        if self.project != self.base {
            self.new_song.edited(self.undo.len());
            self.undo.push(std::mem::replace(&mut self.base, self.project.clone()));
            if self.undo.len() > 200 {
                self.undo.remove(0);
                self.new_song.forgot_a_step();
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
            && let Some(mut c) = self.ai.as_ref().and_then(|a| a.calls.try_recv().ok())
        {
            c.args = tools::without_nulls(&c.args);
            self.commit(); // the person's own work so far stays a separate undo step
            if let Err(e) = tools::check_names(&c.tool, &c.args) {
                let _ = c.reply.send(Err(e));
                continue;
            }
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
            if c.tool == "match_tone" {
                if let Err(e) = self.ai_match_tone(&c) {
                    let _ = c.reply.send(Err(e));
                }
                continue;
            }
            if c.tool == "write_down_melody" {
                if let Err(e) = self.ai_melody(&c) {
                    let _ = c.reply.send(Err(e));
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
                if r.is_ok() && self.path.is_some() && starts_a_song(&c.tool, &c.args) {
                    self.new_song.started(self.undo.len());
                }
                self.piano.selection.clear();
                self.playlist.let_go();
                self.clamp();
                let what = r.as_ref().ok().and_then(|v| v["done"].as_str()).unwrap_or(&c.tool).to_string();
                self.say(format!("AI: {what}. Ctrl+Z undoes it."));
            }
            // A new song still needs its levels set, which takes some listening.
            if let (Ok(v), "start_song") = (&r, c.tool.as_str()) {
                let args = serde_json::json!({"style": v["style"], "levels": v["levels"]});
                let goal = v["loudness"].as_f64().unwrap_or(-11.0);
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
                match tools::need::<String>(a, "action")?.as_str() {
                    "play" => {}
                    "stop" => {
                        self.set_playing(false);
                        return Ok(json!({"playing": false}));
                    }
                    "silence" => {
                        self.send(Cmd::Panic);
                        return Ok(json!({"done": "Cut off every note and echo that was still sounding"}));
                    }
                    x => return Err(format!("'{x}' is not an action. Use play, stop or silence.")),
                }
                let pattern = a.get("pattern").map(|_| tools::index(a, "pattern", self.project.patterns.len())).transpose()?;
                let bar = tools::number(a, "bar", 0.0, 1999.0)?;
                let end = self.project.song_len() as f64 / self.project.meter.bar() as f64;
                if pattern.is_some() && bar.is_some() {
                    return Err("'bar' is a place in the song, so it does not go with 'pattern'.".into());
                }
                if let Some(b) = bar.filter(|b| *b >= end) {
                    return Err(format!("There is nothing at bar {b}. The song ends at bar {end}."));
                }
                if let Some(i) = pattern {
                    self.pattern = i;
                    self.piano.selection.clear();
                }
                self.set_song_mode(pattern.is_none());
                self.send(Cmd::Seek(bar.unwrap_or(0.0) * self.project.meter.bar() as f64));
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
    /// The sound files of the song that cannot be read, which play as silence.
    fn missing(&mut self) -> Vec<String> {
        let mut all: Vec<String> = self.project.audio.iter().map(|c| c.path.clone()).collect();
        for c in &self.project.channels {
            all.extend(c.instrument.pad_files().map(String::from));
            match &c.instrument {
                Instrument::Sampler(s) => all.push(s.path.clone()),
                Instrument::SuperSampler(s) => all.extend(s.recs.iter().map(|r| r.set.path.clone())),
                _ => {}
            }
        }
        all.sort();
        all.dedup();
        self.recordings();
        // Recordings of the large Sampler are kept apart from the other sounds.
        all.retain(|p| {
            !p.is_empty()
                && match self.recs.get(p).map(|r| r.is_none()) {
                    Some(gone) => gone,
                    None => self.sound(p).is_none(),
                }
        });
        all
    }
    fn ai_listen(&mut self, c: &mcp::Call) -> Result<(), String> {
        let a = &c.args;
        let pattern = a.get("pattern").map(|_| tools::index(a, "pattern", self.project.patterns.len())).transpose()?;
        let only = a.get("channel").map(|_| tools::index(a, "channel", self.project.channels.len())).transpose()?;
        let ticks = self.project.meter.bar() as f64;
        let end = pattern.map_or(self.project.song_len(), |p| self.project.patterns[p].len()) as f64 / ticks;
        let (bar, bars) = (tools::number(a, "bar", 0.0, 1999.0)?, tools::number(a, "bars", 0.0, 2000.0)?);
        if pattern.is_some() && bar.is_some() {
            return Err("'bar' is a place in the song, so it does not go with 'pattern'.".into());
        }
        let from = bar.unwrap_or(0.0);
        if from >= end {
            return Err(format!("The song ends at bar {end}."));
        }
        let bars = bars.unwrap_or(end - from).clamp(0.25, 64.0);
        let to = if pattern.is_some() { from + bars } else { (from + bars).min(end) };
        let song = self.compile_as(pattern, |p| {
            if let Some(i) = only {
                p.channels.iter_mut().for_each(|c| c.solo = false);
                (p.channels[i].solo, p.channels[i].mute) = (true, false);
                p.audio.clear();
            }
        });
        let rate = self.export_rate();
        let missing = self.missing();
        let (p, reply, ctx, tx) = (self.project.clone(), c.reply.clone(), self.ctx.clone(), self.tx.clone());
        self.say("AI: listening...");
        std::thread::spawn(move || {
            let tempo = if pattern.is_some() { auto::Tempo::flat(p.bpm) } else { auto::Tempo::new(&p) };
            let start = tempo.secs(from * ticks);
            let marks: Vec<usize> = (0..=(to - from).ceil() as u32)
                .map(|b| (from + b as f64).min(to) * ticks)
                .map(|t| ((tempo.secs(t) - start) * rate as f64) as usize)
                .collect();
            let part = Some((from * ticks, to * ticks));
            let r = engine::render_part(song, pattern.is_none(), rate, part, true);
            let mut v = crate::listen::report(&p, &r, rate, &marks, from as u32);
            if let Some(w) = v["warnings"].as_array_mut() {
                w.extend(missing.iter().map(|m| format!("{m} cannot be read, so it is silent.").into()));
            }
            let _ = reply.send(Ok(v));
            let _ = tx.send(Job::Measured("AI: measured the sound. Nothing was changed."));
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
        if !path.is_absolute() || !["wav", "flac", "mp3", "mid", files::EXT].contains(&kind.as_str()) {
            return Err("Give a full path that ends in .wav, .flac, .mp3, .mid or .fbeat.".into());
        }
        if path.exists() {
            return Err("That file exists already. Choose a new name.".into());
        }
        // Said now, and not after the whole song was worked out.
        if let Some(d) = path.parent().filter(|d| !d.is_dir()) {
            return Err(format!("There is no folder {}.", d.display()));
        }
        let tracks = tools::arg::<bool>(&c.args, "tracks")?.unwrap_or(false);
        if tracks && !["wav", "flac"].contains(&kind.as_str()) {
            return Err("'tracks' works only with .wav and .flac.".into());
        }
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
        let missing = self.missing();
        self.exporting = true;
        self.say("Exporting...");
        let (p, tx, ctx) = (self.project.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let out = engine::render_part(song, song_mode, rate, None, tracks);
            let r = files::write_song(&path, &out, &p, rate, tracks);
            if let Some(reply) = reply {
                let secs = out.master.len() as f64 / rate as f64;
                let _ = reply.send(r.clone().map(|n| {
                    let mut v = serde_json::json!({"exported": path, "files": n, "seconds": (secs * 10.0).round() / 10.0});
                    if !missing.is_empty() {
                        v["silent_because_they_cannot_be_read"] = serde_json::json!(missing);
                    }
                    v
                }));
            }
            let _ = tx.send(Job::Exported(r.map(|_| (path, missing))));
            ctx.request_repaint();
        });
    }
    fn undo(&mut self, back: bool) {
        self.commit(); // a MIDI knob may still be turning
        let from = if back { &mut self.undo } else { &mut self.redo };
        if let Some(p) = from.pop() {
            let before = std::mem::replace(&mut self.project, p);
            self.restore_plugins(&before);
            let to = if back { &mut self.redo } else { &mut self.undo };
            to.push(before);
            self.base = self.project.clone();
            self.piano.selection.clear();
            self.playlist.let_go();
            self.clamp();
        }
    }
    fn clamp(&mut self) {
        self.channel = self.channel.min(self.project.channels.len().saturating_sub(1));
        self.pattern = self.pattern.min(self.project.patterns.len() - 1);
    }
    fn replace(&mut self, p: Project, path: Option<PathBuf>) {
        face::forget(&self.ctx);
        self.set_playing_quiet();
        self.retire_plugins();
        self.forget_backup();
        self.sent = None;
        self.project = p;
        self.base = self.project.clone();
        self.saved = self.project.clone();
        self.path = path;
        (self.new_song, self.ai_saved) = (NewSong::default(), false);
        self.undo.clear();
        self.redo.clear();
        self.samples.clear();
        self.recs.clear();
        self.piano = Default::default();
        self.playlist = Default::default();
        (self.over, self.part) = (0, None);
        (self.pattern, self.channel, self.insert) = (0, 0, 0);
        self.pick_track((0..LANES).find(|l| self.project.lane_used(*l)).unwrap_or(0));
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
        match files::load_checked(path) {
            Ok((p, strange)) => {
                self.replace(p, Some(path.into()));
                strange.iter().for_each(|s| eprintln!("Warning: {s}"));
                self.say(match strange.first() {
                    Some(s) => format!("Opened {}. Not all of it was understood. {s}", path.display()),
                    None => format!("Opened {}.", path.display()),
                });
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
        (self.new_song, self.ai_saved) = (NewSong::default(), false);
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
    /// The file this song belongs to. None while it is a new one over the song in the open file.
    fn own_file(&self) -> Option<PathBuf> {
        self.path.clone().filter(|_| !self.new_song.is_on(self.undo.len()))
    }
    fn save(&mut self, ctx: &Context) {
        match self.own_file() {
            Some(p) => self.save_to(p, ctx),
            None => {
                if let Some(old) = self.path.as_ref().and_then(|p| p.file_name()) {
                    self.say(format!("The AI started a new song, so choose a file for it. {} stays as it was.", old.to_string_lossy()));
                }
                self.save_dialog(ctx);
            }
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
        let pattern = (!song).then(|| self.project.patterns[self.pattern].name.as_str());
        let name = export_name(self.path.as_deref(), pattern, ext);
        self.dialog(ctx, move |d| {
            let p = d.add_filter(ext.to_uppercase(), &[ext]).set_file_name(name).save_file()?;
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
    fn add_samples(&mut self, mut paths: Vec<PathBuf>) {
        // Sets of recordings need the large Sampler.
        let sets: Vec<PathBuf> = paths.extract_if(.., |p| crate::banks::is_font(p) || crate::banks::is_sfz(p)).collect();
        for p in sets {
            let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let before = self.project.channels.len();
            self.new_track(&name, Instrument::SuperSampler(Box::default()));
            if self.project.channels.len() > before {
                face::set_apart(&self.ctx, Some(face::Apart::Instrument));
                self.take_recordings(self.channel, vec![p], None, false);
            }
        }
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
                    if !self.new_track(&name, Instrument::Sampler(s)) {
                        return;
                    }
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
                Job::Toned(t, curve) => self.toned(*t, curve),
                Job::Grabbed(g, made, reply) => self.grabbed(g, made, reply),
                Job::Frames(ch, layer, over, p, picture) => self.take_frames(ch, layer, over, &p, picture),
                Job::Recordings(ch, v, how, replace) => self.take_recordings(ch, v, how, replace),
                Job::PadSamples(ch, pad, v) => self.pad_samples(ch, pad, v),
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
                Job::Measured(what) => {
                    // Not over something that was said in the meantime.
                    if self.status.0.starts_with("AI: ") && self.status.0.ends_with("...") {
                        self.say(what);
                    }
                }
                Job::Exported(r) => {
                    self.exporting = false;
                    match r {
                        Ok((p, missing)) => match missing.first() {
                            None => self.say(format!("Exported {}.", p.display())),
                            Some(f) => {
                                let more = if missing.len() > 1 { format!(" and {} more", missing.len() - 1) } else { String::new() };
                                self.fail(format!("Exported {}, but without {f}{more}, which cannot be read.", p.display()));
                            }
                        },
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
        if (self.show_help || self.show_audio || self.show_ai || self.links.show) && !self.links.waiting() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            (self.show_help, self.show_audio, self.show_ai, self.links.show) = (false, false, false, false);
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
            self.editor = Editor::Steps;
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

    fn menus(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.menu_button("File", |ui| {
            if ui.button(key_names("New  (Ctrl+N)")).clicked() {
                self.leave(Leave::New, &ctx);
            }
            if ui.button(key_names("Open...  (Ctrl+O)")).clicked() {
                self.leave(Leave::OpenDialog, &ctx);
            }
            if ui.button("Open demo song").clicked() {
                self.leave(Leave::Demo, &ctx);
            }
            ui.separator();
            if ui.button(key_names("Save  (Ctrl+S)")).clicked() {
                self.save(&ctx);
            }
            if ui.button(key_names("Save as...  (Ctrl+Shift+S)")).clicked() {
                self.save_dialog(&ctx);
            }
            ui.separator();
            if ui.button("Import MIDI file...").clicked() {
                self.dialog(&ctx, |d| d.add_filter("MIDI file", &["mid", "midi", "MID"]).pick_file().map(Job::MidiIn));
            }
            ui.add_enabled_ui(!self.exporting, |ui| {
                if ui.button("Export song to WAV...").clicked() {
                    self.export_dialog(&ctx, "wav", true, false);
                }
                if ui.button("Export song to FLAC...").clicked() {
                    self.export_dialog(&ctx, "flac", true, false);
                }
                let r = ui.button("Export song to MP3...");
                if r.on_hover_text("A much smaller file, at 320 kbps, for phones and for sending").clicked() {
                    self.export_dialog(&ctx, "mp3", true, false);
                }
                let r = ui.button("Export song and every track to WAV...");
                if r.on_hover_text("One more file for each mixer insert, to finish the mix elsewhere").clicked() {
                    self.export_dialog(&ctx, "wav", true, true);
                }
                if ui.button("Export notes to MIDI...").clicked() {
                    let name = export_name(self.path.as_deref(), None, "mid");
                    self.dialog(&ctx, move |d| {
                        let p = d.add_filter("MIDI file", &["mid"]).set_file_name(name).save_file()?;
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
            if ui.add_enabled(!self.undo.is_empty(), Button::new(key_names("Undo  (Ctrl+Z)"))).clicked() {
                self.undo(true);
            }
            if ui.add_enabled(!self.redo.is_empty(), Button::new(key_names("Redo  (Ctrl+Y)"))).clicked() {
                self.undo(false);
            }
        });
        ui.menu_button("Options", |ui| {
            if ui.button("Audio settings...").clicked() {
                self.devices = audio::devices();
                self.inputs = record::devices();
                self.show_audio = true;
            }
            if ui.button("MIDI controller...").clicked() {
                self.links.show = true;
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
    }

    /// The song's name, playing, tempo and the master level.
    fn toolbar(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.add_space(8.0);
            let name =
                self.path.as_ref().and_then(|p| p.file_stem()).map_or("New song".into(), |s| s.to_string_lossy());
            let name: String = name.chars().take(24).collect();
            ui.label(RichText::new(name).font(bold(13.5)));
            ui.add_space(4.0);
            ui.scope(|ui| {
                ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                self.menus(ui);
            });
            let size = vec2(26.0, 24.0);
            let (back, again) = (!self.undo.is_empty(), !self.redo.is_empty());
            if ui.add_enabled_ui(back, |ui| icons::button(ui, icons::UNDO, false, size, &key_names("Undo (Ctrl+Z)"))).inner.clicked() {
                self.undo(true);
            }
            if ui.add_enabled_ui(again, |ui| icons::button(ui, icons::REDO, false, size, &key_names("Redo (Ctrl+Y)"))).inner.clicked() {
                self.undo(false);
            }
            // In the middle of the window, or as near as there is room for.
            let id = Id::unique("transport width");
            let wide = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(560.0);
            let left = ui.cursor().left();
            ui.add_space((full.center().x - wide / 2.0 - left).max(4.0));
            let from = ui.cursor().left();
            ui.spacing_mut().item_spacing.x = 8.0;
            self.transport(ui);
            let wide = ui.cursor().left() - from;
            ui.data_mut(|d| d.insert_temp(id, wide));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.gauges(ui));
        });
    }

    fn transport(&mut self, ui: &mut Ui) {
        let key = |ui: &mut Ui, wide: f32, fill: Color32, name: &str| {
            let (r, resp) = ui.allocate_exact_size(vec2(wide, 26.0), Sense::click());
            let fill = if resp.hovered() && fill == RAISED { HOVER } else { fill };
            ui.painter().rect_filled(r, 5.0, fill);
            resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
            (r.center(), resp)
        };
        set(ui, |ui| {
            let (c, resp) = key(ui, 32.0, RAISED, "Back to the start");
            icons::icon(ui.painter(), Rect::from_center_size(c, Vec2::splat(16.0)), icons::BACK, 16.0, 16.0, TEXT);
            if resp.on_hover_text("Back to the start").clicked() {
                self.send(Cmd::Seek(0.0));
            }
            let (c, resp) = key(ui, 40.0, if self.playing { ACCENT } else { RAISED }, "Play");
            if self.playing {
                ui.painter().rect_filled(Rect::from_center_size(c, vec2(10.0, 10.0)), 1.0, INK);
            } else {
                let tri = vec![c + vec2(-4.0, -6.0), c + vec2(6.5, 0.0), c + vec2(-4.0, 6.0)];
                ui.painter().add(Shape::convex_polygon(tri, TEXT, Stroke::NONE));
            }
            if resp.on_hover_text("Play or stop (Space)").clicked() {
                self.set_playing(!self.playing);
            }
            let (c, resp) = key(ui, 32.0, if self.recording { RED } else { RAISED }, "Record");
            ui.painter().circle_filled(c, 5.0, if self.recording { INK } else { RED });
            if resp.on_hover_text("Record notes you play into the pattern shown below").clicked() {
                self.arm(!self.recording);
            }
        });
        if self.recording && self.song_mode {
            self.recording = false;
            self.send(Cmd::Record(false));
        }
        let mut song = self.song_mode;
        set(ui, |ui| {
            for (on, name, tip) in
                [(false, "Pattern", "Loop only the pattern shown below"), (true, "Song", "Play the whole timeline")]
            {
                let lit = song == on;
                let t = RichText::new(name).color(if lit { INK } else { TEXT });
                let b = Button::new(t).fill(if lit { ACCENT } else { RAISED }).min_size(vec2(0.0, 26.0)).corner_radius(5.0);
                if ui.add(b).on_hover_text(tip).clicked() {
                    song = on;
                }
            }
        });
        self.set_song_mode(song);

        let well = |ui: &mut Ui, add: &mut dyn FnMut(&mut Ui)| {
            Frame::new().fill(EDGE).corner_radius(6.0).inner_margin(Margin::symmetric(8, 2)).show(ui, |ui| {
                ui.set_height(24.0);
                ui.spacing_mut().item_spacing.x = 8.0;
                add(ui);
            });
        };
        let pos = self.shared.pos();
        let tempo = auto::Tempo::new(&self.project);
        well(ui, &mut |ui| {
            let long = self.project.meter.bar() as f64;
            let bar = (pos / long) as u32 + 1;
            let step = (pos % long / STEP as f64) as u32 + 1;
            let field = |ui: &mut Ui, wide: f32, text: String, size: f32, c: Color32, tip: &str| {
                let (r, resp) = ui.allocate_exact_size(vec2(wide, 24.0), Sense::hover());
                ui.painter().text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(size), c);
                resp.on_hover_text(tip);
            };
            field(ui, 58.0, format!("{bar}:{step:02}"), 18.0, TEXT, "Bar and step");
            let secs = tempo.secs(pos);
            let time = format!("{}:{:04.1}", (secs / 60.0) as u32, secs % 60.0);
            field(ui, 48.0, time, 13.0, DIM, "Minutes and seconds");
        });
        let moving = self.project.curves.iter().any(|c| c.target == Target::Tempo);
        let held = moving && self.playing && self.song_mode;
        well(ui, &mut |ui| {
            ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            ui.spacing_mut().item_spacing.x = 0.0;
            if held {
                ui.add(Button::new(format!("{:.1} BPM", tempo.bpm(pos)))).on_hover_text("A curve controls the tempo");
            } else {
                let v = DragValue::new(&mut self.project.bpm);
                let r = ui.add(v.range(20.0..=400.0).speed(0.2).max_decimals(2).suffix(" BPM"));
                automate_menu(&r, || (Target::Tempo, None));
                r.on_hover_text("Speed in beats per minute. Right-click to change it during the song");
            }
            let mut swing = self.project.swing * 100.0;
            let v =
                DragValue::new(&mut swing).range(0.0..=100.0).speed(0.5).max_decimals(0).prefix("Swing ").suffix("%");
            if ui.add(v).on_hover_text("Plays every second step late, for a looser feel").changed() {
                self.project.swing = swing / 100.0;
            }
            let mut meter = self.project.meter;
            let list = Meter::USUAL.iter().filter_map(|m| Meter::new(m.0, m.1));
            let own = (!list.clone().any(|m| m == meter)).then_some(meter);
            let r = ComboBox::from_id_salt("meter").width(46.0).selected_text(meter.to_string()).show_ui(ui, |ui| {
                for m in list.chain(own) {
                    ui.selectable_value(&mut meter, m, m.to_string());
                }
            });
            r.response.on_hover_text(
                "Time signature: how many notes make a bar, and how long each is. 4/4 is four quarter notes, \
                 3/4 a waltz. Notes stay at their time; only the bar lines move",
            );
            self.project.set_meter(meter);
        });
        set(ui, |ui| {
            let key = |ui: &mut Ui, on: bool, d: &'static str, color: Color32, name: &str, tip: &str| {
                let (c, resp) = key(ui, 32.0, if on { color } else { RAISED }, name);
                let ink = if on { INK } else { TEXT };
                icons::icon(ui.painter(), Rect::from_center_size(c, Vec2::splat(16.0)), d, 16.0, 16.0, ink);
                resp.on_hover_text(tip).clicked()
            };
            let tip = "A tick on every beat to play along to";
            if key(ui, self.metronome, icons::TICK, ACCENT, "Metronome", tip) {
                self.metronome = !self.metronome;
                self.send(Cmd::Metronome(self.metronome));
            }
            let tip = "Record a microphone or instrument onto the timeline";
            if key(ui, self.take.is_some(), icons::MIC, RED, "Record a microphone", tip) {
                if self.take.is_none() { self.begin_take() } else { self.set_playing(false) }
            }
            let tip = "Hear the microphone through the chosen track's effects. Use headphones, or it will howl.";
            if key(ui, self.monitor.is_some(), icons::EAR, ACCENT, "Hear the microphone", tip) {
                if self.monitor.take().is_none() {
                    self.start_monitor();
                    let to = self.project.inserts[self.insert].name.clone();
                    if self.monitor.is_some() {
                        self.say(format!("The microphone plays through {to}. Choose another track to move it."));
                    }
                }
            }
        });
    }

    /// From right to left: the level of the song, how busy the computer is, and what can be opened.
    fn gauges(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        // In a small window these would cover the buttons.
        if ui.available_width() > 130.0 {
            let (r, resp) = ui.allocate_exact_size(vec2(120.0, 26.0), Sense::hover());
            let p = ui.painter();
            for s in 0..2 {
                let at = pos2(r.left(), r.top() + 2.0 + s as f32 * 5.0);
                level(p, Rect::from_min_size(at, vec2(120.0, 4.0)), self.levels[0][s]);
            }
            for db in [48, 24, 12, 6, 0] {
                let x = r.left() + (54.0 - db as f32) / 54.0 * r.width();
                let a = if db == 0 { Align2::RIGHT_CENTER } else { Align2::CENTER_CENTER };
                p.text(pos2(x, r.top() + 20.0), a, db, FontId::proportional(10.0), DIM);
            }
            resp.on_hover_text("How loud the song is, left and right, in dB below the loudest it can be");
        }
        let load = f32::from_bits(self.shared.load.load(Relaxed));
        if ui.available_width() > 75.0 {
            ui.label(RichText::new(format!("CPU {:.0}%", load * 100.0)).color(DIM))
                .on_hover_text(format!("{} voices sounding", self.shared.voices.load(Relaxed)));
        }
        if ui.available_width() > 60.0
            && ui
                .selectable_label(self.browser.open, "Browse")
                .on_hover_text("Sounds, files and plugins (F6)")
                .clicked()
        {
            self.browser.open = !self.browser.open;
        }
        if self.ai.is_some()
            && ui.button("AI on").on_hover_text("An AI assistant can edit this song. Click for settings").clicked()
        {
            self.show_ai = true;
        }
    }

    fn windows(&mut self, ctx: &Context) {
        self.plugin_picker(ctx);
        self.fx_window(ctx);
        self.midi_windows(ctx);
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
                        self.say("Brought your song back. Save it to keep it.");
                    }
                    let r = ui.button("Bring it back with plugins off");
                    if r.on_hover_text("Use this if a plugin caused the crash. You can load each one again later.")
                        .clicked()
                    {
                        self.recovered = None;
                        self.replace(held, None);
                        self.hold_plugins();
                        self.plug.touched = true;
                        self.say("Brought your song back with its plugins off. Save it to keep it.");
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
                ui.label(self.midi_found());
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
            ui.label(key_names("It turns off again when you close the app. Every edit it makes can be undone with Ctrl+Z. It can save the song and open others, but never while you have unsaved changes, and before it first saves over a file it keeps a copy of yours next to it. It cannot record you."));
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
                    ("F5 / F7 / F8 / F9", "Steps / notes / curve / mixer"),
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
                    ("Right click a knob", "Change it during the song"),
                    ("F6", "Sounds, files and plugins"),
                    ("Drop sound files", "On the timeline: as they are. Elsewhere: a track that plays them with notes"),
                ] {
                    ui.label(RichText::new(key_names(k)).strong());
                    ui.label(d);
                    ui.end_row();
                }
                if cfg!(target_os = "macos") {
                    ui.label(RichText::new("Fn").strong());
                    ui.label("Hold it too for the F keys, on most Mac keyboards");
                    ui.end_row();
                }
            });
        });
    }
}

/// Names the keys in a text as they are called on this computer.
fn key_names(text: &str) -> String {
    if !cfg!(target_os = "macos") {
        return text.into();
    }
    // Cmd+Q quits, so quantizing stays on the real Control key.
    let text = text.replace("Ctrl+Q", "Control+Q").replace("Ctrl + Q", "Control + Q");
    text.replace("Ctrl", "Cmd").replace("Alt ", "Option ")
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

/// The file name an export starts from: the project's own, or "song" before its first save.
/// One pattern adds its name, so that it doesn't land on the whole song's file.
fn export_name(project: Option<&Path>, pattern: Option<&str>, ext: &str) -> String {
    let stem = project.and_then(|p| p.file_stem()).map_or("song".into(), |s| s.to_string_lossy());
    let Some(pattern) = pattern else { return format!("{stem}.{ext}") };
    // Windows allows none of these in a file name.
    let name: String = pattern.chars().filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c)).take(80).collect();
    let name = if name.trim().is_empty() { "pattern" } else { name.trim() };
    format!("{stem} - {name}.{ext}")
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
        #[cfg(target_os = "macos")]
        if crate::mac::quit_asked(self.dirty()) && self.confirm.is_none() {
            self.leave(Leave::Exit, ctx);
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
        let playlist = self.playlist.area;
        match (playlist, ctx.input(|i| i.pointer.latest_pos())) {
            (Some(r), Some(p)) if r.contains(p) => wavs.iter().for_each(|w| self.add_audio(w, None, 0)),
            // Into the Sampler that is open.
            _ if !wavs.is_empty()
                && face::apart(&ctx) == Some(face::Apart::Instrument)
                && matches!(self.project.channels.get(self.channel).map(|c| &c.instrument), Some(Instrument::SuperSampler(_))) =>
            {
                self.take_recordings(self.channel, wavs, None, false);
            }
            _ if self.over_pad.is_some() => self.pad_samples(self.channel, self.over_pad.unwrap_or(0), wavs),
            _ => self.add_samples(wavs),
        }
        if let Some(p) = projects.into_iter().next() {
            self.leave(Leave::Open(p), ctx);
        }
        self.midi_knobs(ctx);
        self.ai_calls(ctx);
        self.plugin_upkeep(ctx);
        self.sync_engine();
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // For the effects that draw the sound they work on.
        ctx.data_mut(|d| d.insert_temp(Id::unique("shared"), self.shared.clone()));
        ctx.data_mut(|d| d.insert_temp(Id::unique("bpm"), self.project.bpm));
        ctx.data_mut(|d| d.insert_temp(Id::unique("rate"), self.audio.as_ref().map_or(48000.0, |a| a.rate as f32)));
        let names: Arc<Vec<String>> = Arc::new(self.project.channels.iter().map(|c| c.name.clone()).collect());
        ctx.data_mut(|d| d.insert_temp(Id::unique("channels"), names));
        self.shortcuts(&ctx);
        let base = || Frame::new().fill(BASE);
        Panel::top("bar").exact_size(46.0).show_separator_line(false).frame(base()).show(ui, |ui| self.toolbar(ui));
        Panel::bottom("status").show_separator_line(false).frame(base().inner_margin(Margin::symmetric(12, 3))).show(ui, |ui| {
            let c = if self.status.1 { RED } else { DIM };
            ui.label(RichText::new(&self.status.0).color(c));
        });
        self.main_view(ui);
        // Ends a test note even when no panel with sounds is open.
        self.test_sound(ui, false);
        self.windows(&ctx);
        self.plugin_window(&ctx);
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
        #[cfg(target_os = "macos")]
        crate::mac::draw_here();
    }
}

/// True for a tool call that puts another song in the place of the open one.
fn starts_a_song(tool: &str, a: &serde_json::Value) -> bool {
    let over = |t: Option<&str>| t == Some("clear_song") || t == Some("start_song");
    over(Some(tool)) || tool == "batch" && a["calls"].as_array().is_some_and(|c| c.iter().any(|c| over(c["tool"].as_str())))
}

/// Whether the song on screen is another one than the song in the open file. Holds how many undo steps
/// there were once it was started, so undoing the start brings the old song and its file together again.
#[derive(Default)]
struct NewSong(Option<i64>);
impl NewSong {
    fn started(&mut self, steps: usize) {
        if !self.is_on(steps) {
            self.0 = Some(steps as i64);
        }
    }
    fn is_on(&self, steps: usize) -> bool {
        self.0.is_some_and(|n| steps as i64 >= n)
    }
    /// An edit to the old song, after the new one was undone, means the new one can't come back.
    fn edited(&mut self, steps: usize) {
        if !self.is_on(steps) {
            self.0 = None;
        }
    }
    /// The oldest undo step was dropped.
    fn forgot_a_step(&mut self) {
        self.0 = self.0.map(|n| n - 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_song_never_takes_the_old_songs_file() {
        use serde_json::json;
        assert!(starts_a_song("start_song", &json!({"style": "dnb"})) && starts_a_song("clear_song", &json!({})));
        assert!(starts_a_song("batch", &json!({"calls": [{"tool": "set_song"}, {"tool": "clear_song"}]})));
        assert!(!starts_a_song("set_song", &json!({"bpm": 120})));
        let mut n = NewSong::default();
        assert!(!n.is_on(0) && !n.is_on(9));
        // Two edits, and the third step starts another song.
        n.started(3);
        assert!(n.is_on(3));
        n.edited(3);
        assert!(n.is_on(4), "more edits keep it new");
        n.started(5);
        assert!(!n.is_on(2), "undone: the old song is back");
        assert!(n.is_on(3), "and done again");
        // Undone, and then the old song was changed.
        n.edited(2);
        assert!(!n.is_on(3));
        // So old that its own undo step is gone.
        n.started(1);
        (0..3).for_each(|_| n.forgot_a_step());
        assert!(n.is_on(0));
    }

    #[test]
    fn exports_are_named_after_the_project() {
        let song = Some(Path::new("/songs/Dark liquid - 25b.fbeat"));
        assert_eq!(export_name(song, None, "wav"), "Dark liquid - 25b.wav");
        assert_eq!(export_name(Some(Path::new("mix v1.2.fbeat")), None, "mid"), "mix v1.2.mid");
        assert_eq!(export_name(None, None, "flac"), "song.flac");
        assert_eq!(export_name(song, Some("Bass pulses in"), "wav"), "Dark liquid - 25b - Bass pulses in.wav");
        assert_eq!(export_name(song, Some(" Drums: A/B? "), "wav"), "Dark liquid - 25b - Drums AB.wav");
        assert_eq!(export_name(song, Some("??"), "wav"), "Dark liquid - 25b - pattern.wav");
        assert_eq!(export_name(None, Some("Pattern 1"), "wav"), "song - Pattern 1.wav");
    }
}
