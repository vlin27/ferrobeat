//! The real-time engine. `process` runs on the audio thread, so it must never
//! allocate, free, lock or do I/O. The UI sends it whole immutable songs over a
//! lock-free ring, and the engine sends old ones back to be freed elsewhere.

use crate::auto::{self, Curve, Target, Tempo};
use crate::dsp::bass::{Beat, Hit, Player};
use crate::dsp::strings_keys::StringsPlayer;
use crate::dsp::super_sampler::{Rec, SamplerPlayer};
use crate::dsp::super_synth::SuperPlayer;
use crate::dsp::drums::{self, Out};
use crate::dsp::*;
use crate::model::*;
use crate::plugins::{Moment, Node, Nodes};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

const CHUNK: usize = crate::plugins::BLOCK;
const VOICES: usize = 512;
/// The most frames a sound can be held back, about a third of a second.
const LONGEST: usize = 16384;
/// How many connections between inserts can be held back at once.
const LINES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Event {
    pub tick: f64,
    pub len: f64,
    pub channel: usize,
    pub key: u8,
    pub vel: f32,
    /// Bends the notes already sounding instead of starting one.
    pub slide: bool,
    pub feel: Feel,
}

/// A project flattened into sorted events for the audio thread.
pub struct Song {
    pub project: Project,
    pub samples: Vec<Option<Arc<Sample>>>,
    /// The recordings of each channel that is a Sampler.
    recs: Vec<Vec<Option<Arc<Rec>>>>,
    /// The samples of each channel that plays Drums, pad by pad, `LAYERS` for each. Empty for all others.
    pub layers: Vec<Vec<Option<Arc<Sample>>>>,
    pub pattern: (Vec<Event>, f64),
    pub song: (Vec<Event>, f64),
    /// The loaded plugin of each channel, and of each insert's slots that are switched on.
    nodes: Vec<Option<Arc<Node>>>,
    fx_nodes: Vec<Vec<Arc<Node>>>,
    autos: Vec<Auto>,
    /// The sound of each audio clip.
    audio: Vec<Option<Arc<Sample>>>,
    graph: Graph,
    /// Room for each insert's effects to work in. The engine keeps what it has for the slots it knows.
    fx: Vec<Vec<FxState>>,
    /// The same for channels whose instrument has effects of its own or plays by itself.
    own: Vec<Own>,
    /// For playing a pattern, and for playing the song.
    tempo: [Tempo; 2],
}

/// What the larger instruments keep from one moment to the next. Empty for all others.
#[derive(Default)]
struct Own {
    player: Option<Box<Player>>,
    synth: Option<Box<SuperPlayer>>,
    strings: Option<Box<StringsPlayer>>,
    sampler: Option<Box<SamplerPlayer>>,
    kit: Option<Box<drums::Player>>,
    /// The inserts that single pads of a kit go to, each with a line that keeps it in time.
    outs: Vec<Out>,
    lines: Vec<Line>,
    fx: Vec<FxState>,
    /// Pushes the channel down when another one hits.
    dip: Option<Box<FxState>>,
}

/// All the curves of one setting.
struct Auto {
    target: Target,
    curves: Vec<Curve>,
    /// Where the knob stands when no curve holds it.
    knob: f32,
    node: Option<Arc<Node>>,
    last: f32,
}

/// Where an insert's sound goes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Edge {
    to: usize,
    /// Which send this is, or none for the insert's main output.
    send: Option<usize>,
    /// Frames to hold the sound back, and the line that does it.
    wait: usize,
    line: usize,
}

/// How sound flows through the mixer. Some plugins need a moment before their sound comes out, so
/// everything else is held back by as much, in frames, and all tracks stay in time.
struct Graph {
    /// Every insert after the ones that feed it or duck it. The master comes last.
    order: Vec<usize>,
    edges: Vec<Vec<Edge>>,
    /// Inserts that are heard, given which are soloed.
    heard: Vec<bool>,
    channels: Vec<usize>,
    clips: Vec<usize>,
    total: usize,
    /// The share of that which the master's own effects cause.
    master: usize,
}
impl Graph {
    /// Takes how late each channel's instrument and each insert's plugins are.
    fn new(p: &Project, channels: &[usize], inserts: &[usize]) -> Graph {
        let mut edges: Vec<Vec<Edge>> = vec![vec![]; INSERTS];
        for (i, ins) in p.inserts.iter().enumerate().skip(1) {
            edges[i].push(Edge { to: ins.output, send: None, wait: 0, line: 0 });
            let sends = ins.sends.iter().enumerate();
            edges[i].extend(sends.map(|(n, s)| Edge { to: s.to, send: Some(n), wait: 0, line: 0 }));
        }
        fn visit(i: usize, before: &[Vec<usize>], seen: &mut [bool], order: &mut Vec<usize>) {
            if !std::mem::replace(&mut seen[i], true) {
                before[i].iter().for_each(|b| visit(*b, before, seen, order));
                order.push(i);
            }
        }
        let mut before: Vec<Vec<usize>> = vec![vec![]; INSERTS];
        for (i, v) in edges.iter().enumerate() {
            v.iter().for_each(|e| before[e.to].push(i));
        }
        let feeds = before.clone();
        fn above(feeds: &[Vec<usize>], i: usize, of: usize) -> bool {
            i == of || feeds[i].iter().any(|f| above(feeds, *f, of))
        }
        // An insert that ducks another is best worked out first. If it cannot be, because it also
        // receives that sound, its previous few frames do instead.
        for (i, ins) in p.inserts.iter().enumerate() {
            for s in ins.fx.iter().filter(|s| s.on) {
                if let Some(from) = s.effect.key()
                    && !above(&before, from, i)
                {
                    before[i].push(from);
                }
            }
        }
        let mut order = vec![];
        let mut seen = vec![false; INSERTS];
        for i in (1..INSERTS).chain([0]) {
            visit(i, &before, &mut seen, &mut order);
        }
        if let Some(m) = order.iter().position(|i| *i == 0) {
            order.remove(m);
        }
        order.push(0);

        // When the sound reaches each insert: as late as the latest thing that feeds it.
        let start = channels.iter().copied().max().unwrap_or(0).min(LONGEST);
        let own =
            |i: usize| -> usize { p.inserts[i].fx.iter().filter(|s| s.on).map(|s| lateness(&s.effect)).sum() };
        let late: Vec<usize> = (0..INSERTS).map(|i| inserts.get(i).copied().unwrap_or(0) + own(i)).collect();
        let fx = |i: usize| late[i];
        let mut at = vec![start; INSERTS];
        let mut line = 0;
        for &i in &order {
            at[i] = feeds[i].iter().map(|f| at[*f] + fx(*f)).max().unwrap_or(0).max(start);
        }
        for &i in &order {
            for e in &mut edges[i] {
                e.wait = (at[e.to] - at[i] - fx(i)).min(LONGEST);
                e.line = line;
                line += (e.wait > 0) as usize;
                if line > LINES {
                    (e.wait, line) = (0, LINES);
                }
            }
        }
        let solo: Vec<_> = (1..INSERTS).filter(|i| p.inserts.get(*i).is_some_and(|x| x.solo)).collect();
        let heard = (0..INSERTS)
            .map(|i| i == 0 || solo.is_empty() || solo.iter().any(|s| above(&feeds, i, *s) || above(&feeds, *s, i)))
            .collect();
        Graph {
            order,
            heard,
            channels: (p.channels.iter().enumerate())
                .map(|(c, x)| at[x.insert.min(INSERTS - 1)] - channels.get(c).copied().unwrap_or(0).min(start))
                .map(|w| w.min(LONGEST))
                .collect(),
            clips: at.iter().map(|w| (*w).min(LONGEST)).collect(),
            total: at[0] + fx(0),
            master: fx(0),
            edges,
        }
    }
}

/// A note that is down, how many ticks it lasts from where it begins, and whether someone is playing it.
struct Pressed {
    at: crate::dsp::voice::Down,
    left: f64,
    live: bool,
}
struct Down(Vec<Pressed>);
impl Down {
    /// Tells an effect that follows a channel what that channel plays.
    fn tell(&self, to: &mut FxState, e: &Effect) {
        if let Effect::Voice(v) = e {
            to.hear(self.0.iter().filter(|d| Some(d.at.channel) == v.from).map(|d| d.at));
        }
    }
}
/// The most notes that effects can follow at once.
const PRESSED: usize = 256;

/// Holds sound back by a number of frames.
struct Line {
    buf: Vec<[f32; 2]>,
    at: usize,
    wait: usize,
}
impl Line {
    fn new() -> Line {
        Line { buf: vec![[0.0; 2]; LONGEST], at: 0, wait: 0 }
    }
    fn run(&mut self, b: &mut [[f32; 2]], wait: usize) {
        if wait != self.wait {
            self.wait = wait;
            self.at = 0;
            self.buf[..wait].fill([0.0; 2]);
        }
        if wait == 0 {
            return;
        }
        for f in b {
            std::mem::swap(f, &mut self.buf[self.at]);
            self.at = (self.at + 1) % wait;
        }
    }
}

/// Adds the notes of a pattern from tick `at` on, for `span` ticks, repeating it. It begins `skip` ticks in.
fn push_pattern(out: &mut Vec<Event>, p: &Project, pattern: usize, at: u32, span: u32, skip: u32) {
    let pat = &p.patterns[pattern];
    let mut base = 0;
    while base < span + skip {
        for (channel, notes) in pat.notes.iter().enumerate() {
            for n in notes.iter().filter(|n| n.start < pat.len()) {
                let Some(local) = (base + n.start).checked_sub(skip).filter(|l| *l < span) else { continue };
                let odd = (n.start / STEP) % 2 == 1;
                let shift =
                    if odd { p.swing as f64 * p.channels[channel].swing as f64 * STEP as f64 * 0.5 } else { 0.0 };
                out.push(Event {
                    tick: (at + local) as f64 + shift,
                    len: n.len.min(span - local) as f64,
                    channel,
                    key: n.key,
                    vel: n.vel,
                    slide: n.slide,
                    feel: n.feel,
                });
            }
        }
        base += pat.len();
    }
}

impl Song {
    pub fn compile(project: &Project, samples: Vec<Option<Arc<Sample>>>, pattern: usize) -> Song {
        // The waves of held instruments are made here, because the audio thread has no time for it.
        for c in &project.channels {
            match &c.instrument {
                Instrument::Held(s) => s.body.prepare(),
                Instrument::StringsKeys(s) => s.prepare(),
                _ => {}
            }
        }
        let pattern = pattern.min(project.patterns.len() - 1);
        let mut pe = vec![];
        let plen = project.patterns[pattern].len();
        push_pattern(&mut pe, project, pattern, 0, plen, 0);
        let mut se = vec![];
        for c in project.clips.iter().filter(|c| !project.lane_mute(c.lane)) {
            push_pattern(&mut se, project, c.pattern, c.start, c.len, c.offset);
        }
        pe.sort_by(|a, b| a.tick.total_cmp(&b.tick));
        se.sort_by(|a, b| a.tick.total_cmp(&b.tick));
        let mut autos: Vec<Auto> = vec![];
        let mut copy = project.clone();
        for c in project.curves.iter().filter(|c| !project.lane_mute(c.lane)) {
            match autos.iter_mut().find(|a| a.target == c.target) {
                Some(a) => a.curves.push(c.clone()),
                None => autos.push(Auto {
                    target: c.target.clone(),
                    curves: vec![c.clone()],
                    knob: auto::setting(&mut copy, &c.target).map_or(0.0, |s| *s.value),
                    node: None,
                    last: -1.0,
                }),
            }
        }
        let kick = project.kick();
        let mut project = project.clone();
        for c in &mut project.channels {
            if let Instrument::Bass(b) = &mut c.instrument
                && b.sound.dip > 0.0
            {
                b.dip_from = b.dip_from.or(kick);
            }
        }
        // A recording that follows the tempo is longer or shorter by now, and so are its slices.
        for c in &mut project.channels {
            if let Instrument::Sampler(s) = &mut c.instrument {
                let by = crate::stretch::longer(s, project.bpm) as f32;
                s.slices.iter_mut().for_each(|t| *t *= by);
            }
        }
        Song {
            layers: vec![vec![]; samples.len()],
            samples,
            recs: vec![],
            autos,
            audio: vec![None; project.audio.len()],
            tempo: [Tempo::flat(project.bpm), Tempo::new(&project)],
            graph: Graph::new(&project, &[], &[]),
            nodes: vec![None; project.channels.len()],
            fx_nodes: vec![vec![]; project.inserts.len()],
            fx: vec![],
            own: vec![],
            pattern: (pe, plen as f64),
            song: (se, project.song_len() as f64),
            project,
        }
    }

    /// Gives each audio clip its sound, in the order of the project's list.
    pub fn with_audio(mut self, list: Vec<Option<Arc<Sample>>>) -> Song {
        self.audio = list;
        self.audio.resize(self.project.audio.len(), None);
        self
    }

    /// Gives each Sampler its recordings, in the order it lists them.
    pub fn with_recs(mut self, list: Vec<Vec<Option<Arc<Rec>>>>) -> Song {
        self.recs = list;
        self
    }

    /// Gives each kit of drums the samples of its pads, in the order `pad_files` lists them.
    pub fn with_layers(mut self, list: Vec<Vec<Option<Arc<Sample>>>>) -> Song {
        self.layers = list;
        self.layers.resize(self.project.channels.len(), vec![]);
        self
    }

    /// Makes room for the effects to work in. Without it, those the engine does not know yet are skipped.
    pub fn prepare(&mut self, rate: f32) {
        self.project.inserts.iter_mut().flat_map(|i| &mut i.fx).for_each(|s| s.effect.ready(rate));
        for c in &mut self.project.channels {
            c.instrument.chains(|fx| fx.iter_mut().for_each(|s| s.effect.ready(rate)));
        }
        let slots = |i: &Insert| i.fx.iter().map(|s| FxState::new(s.id, s.effect.kind(), rate)).collect();
        self.fx = self.project.inserts.iter().map(slots).collect();
        let own = |c: &Channel| match &c.instrument {
            Instrument::Bass(b) => Own {
                player: Some(Box::new(Player::new())),
                fx: b.fx.iter().map(|s| FxState::new(s.id, s.effect.kind(), rate)).collect(),
                dip: Some(Box::new(FxState::new(0, FxKind::Duck, rate))),
                ..Own::default()
            },
            Instrument::SuperSynth(s) => Own { synth: Some(Box::new(SuperPlayer::new(s, rate))), ..Own::default() },
            Instrument::StringsKeys(s) => Own { strings: Some(Box::new(StringsPlayer::new(s, rate))), ..Own::default() },
            Instrument::SuperSampler(s) => Own { sampler: Some(Box::new(SamplerPlayer::new(s, rate))), ..Own::default() },
            Instrument::Drums(d) => {
                let mut to: Vec<usize> = d.pads.iter().flat_map(|p| [p.output, p.send_to]).flatten().collect();
                to.sort_unstable();
                to.dedup();
                Own {
                    kit: Some(Box::new(drums::Player::new())),
                    fx: d.fx.iter().map(|s| FxState::new(s.id, s.effect.kind(), rate)).collect(),
                    lines: to.iter().map(|_| Line::new()).collect(),
                    outs: to.into_iter().map(|insert| Out { insert, buf: [[0.0; 2]; CHUNK] }).collect(),
                    ..Own::default()
                }
            }
            _ => Own::default(),
        };
        self.own = self.project.channels.iter().map(own).collect();
    }

    /// Connects the plugins that are loaded. Any that are missing stay silent.
    pub fn with_plugins(mut self, nodes: &Nodes) -> Song {
        for (n, c) in self.nodes.iter_mut().zip(&self.project.channels) {
            if let Instrument::Plugin(p) = &c.instrument {
                *n = nodes.get(&p.id).cloned();
            }
        }
        for (v, i) in self.fx_nodes.iter_mut().zip(&self.project.inserts) {
            *v = i.plugins.iter().filter(|s| s.on).filter_map(|s| nodes.get(&s.plugin.id).cloned()).collect();
        }
        for a in &mut self.autos {
            if let Target::Plugin { id, .. } = &a.target {
                a.node = nodes.get(id).cloned();
            }
        }
        let late = |n: &Arc<Node>| n.late.load(Relaxed) as usize;
        let channels: Vec<_> = self.nodes.iter().map(|n| n.as_ref().map_or(0, late)).collect();
        let inserts: Vec<_> = self.fx_nodes.iter().map(|v| v.iter().map(late).sum()).collect();
        self.graph = Graph::new(&self.project, &channels, &inserts);
        self
    }
    /// How many frames after its place in the song a note is heard.
    pub fn late(&self) -> usize {
        self.graph.total
    }
    fn all_nodes(&self) -> impl Iterator<Item = &Arc<Node>> {
        self.nodes.iter().flatten().chain(self.fx_nodes.iter().flatten())
    }
}

pub enum Cmd {
    Song(Box<Song>),
    Play,
    Stop,
    Seek(f64),
    SongMode(bool),
    Record(bool),
    Metronome(bool),
    /// Keep going past the end of the song, for recording.
    Endless(bool),
    NoteOn {
        channel: usize,
        key: u8,
        vel: f32,
    },
    NoteOff {
        channel: usize,
        key: u8,
    },
    Panic,
    /// Bends all notes of a channel by this many semitones, until told otherwise.
    Bend { channel: usize, by: f32 },
    /// Plays a sound by itself. The sender keeps a copy, so it is never freed here.
    Preview(Option<Arc<Sample>>),
}

/// A note played live while recording.
#[derive(Clone, Copy, Debug)]
pub struct Recorded {
    pub on: bool,
    pub channel: usize,
    pub key: u8,
    pub vel: f32,
    pub tick: f64,
}

/// Values the audio thread publishes for the UI, plus the MIDI routing target.
pub struct Shared {
    pos: AtomicU64,
    pub playing: AtomicBool,
    pub peaks: [[AtomicU32; 2]; INSERTS],
    pub load: AtomicU32,
    pub voices: AtomicUsize,
    pub midi_channel: AtomicUsize,
    /// The last key pressed on a MIDI keyboard, or 255 once it is read.
    pub last_key: AtomicU8,
    /// Knobs of MIDI controllers that moved, for the UI to read. The audio thread never takes this lock.
    turned: Mutex<Vec<crate::controller::Moved>>,
    /// When the first sound after the last Play reaches the speakers, on the clock of `record::clock`.
    pub started: AtomicU64,
    /// The sample rate of an input to play through the mixer, or zero, and the insert it goes to.
    pub mic_rate: AtomicU32,
    pub mic_insert: AtomicUsize,
    pub scope: Scope,
}
/// The sound before and after one effect, for drawing it while it plays.
pub struct Scope {
    /// The insert and slot that is looked at, as `Scope::key` packs them, or zero.
    pub at: AtomicU64,
    /// Where the next frame goes.
    pub i: AtomicUsize,
    pub ring: Vec<[AtomicU32; 2]>,
    /// How far Loudness turns the sound down, in dB.
    pub meters: [AtomicU32; crate::dsp::loudness::METERS],
    /// The note that is sung now and the one that comes out, for the effect Voice. Not a number if there is none.
    pub notes: [AtomicU32; 2],
}
impl Scope {
    pub const LEN: usize = 8192;
    pub fn key(insert: usize, slot: u32) -> u64 {
        (insert as u64 + 1) << 32 | slot as u64
    }
    fn put(&self, before: &[f32], after: &[[f32; 2]], sides: bool) {
        let i = self.i.load(Relaxed);
        for (n, (b, a)) in before.iter().zip(after).enumerate() {
            let r = &self.ring[(i + n) % Self::LEN];
            let [x, y] = if sides { *a } else { [*b, a[0] + a[1]] };
            r[0].store(x.to_bits(), Relaxed);
            r[1].store(y.to_bits(), Relaxed);
        }
        self.i.store((i + before.len()) % Self::LEN, Relaxed);
    }
    /// The latest sound, oldest first: before on the left, after on the right. For the effect Stereo and
    /// volume, both sides of it afterwards.
    pub fn sound(&self) -> Vec<[f32; 2]> {
        let i = self.i.load(Relaxed);
        (0..Self::LEN).map(|n| [0, 1].map(|c| f32::from_bits(self.ring[(i + n) % Self::LEN][c].load(Relaxed)))).collect()
    }
}
impl Default for Shared {
    fn default() -> Self {
        Shared {
            pos: Default::default(),
            playing: Default::default(),
            peaks: std::array::from_fn(|_| Default::default()),
            load: Default::default(),
            voices: Default::default(),
            midi_channel: Default::default(),
            last_key: AtomicU8::new(u8::MAX),
            turned: Default::default(),
            started: Default::default(),
            mic_rate: Default::default(),
            mic_insert: Default::default(),
            scope: Scope {
                at: Default::default(),
                i: Default::default(),
                ring: (0..Scope::LEN).map(|_| Default::default()).collect(),
                meters: Default::default(),
                notes: [AtomicU32::new(f32::NAN.to_bits()), AtomicU32::new(f32::NAN.to_bits())],
            },
        }
    }
}
impl Shared {
    pub fn turned(&self, k: crate::controller::Moved) {
        if let Ok(mut t) = self.turned.lock() {
            // Nobody reads them while the window sleeps, and then the latest are the ones that count.
            if t.len() >= 4096 {
                t.drain(..2048);
            }
            t.push(k);
        }
    }
    pub fn take_turned(&self) -> Vec<crate::controller::Moved> {
        self.turned.lock().map(|mut t| std::mem::take(&mut *t)).unwrap_or_default()
    }
    pub fn pos(&self) -> f64 {
        f64::from_bits(self.pos.load(Relaxed))
    }
    /// Reads a level meter and resets it.
    pub fn take_peak(&self, insert: usize, side: usize) -> f32 {
        f32::from_bits(self.peaks[insert][side].swap(0, Relaxed))
    }
    fn put_peak(&self, insert: usize, side: usize, v: f32) {
        // For non-negative floats the bit patterns sort like the numbers.
        self.peaks[insert][side].fetch_max(v.to_bits(), Relaxed);
    }
}

/// The UI's ends of the rings.
pub struct Remote {
    pub cmds: Producer<Cmd>,
    pub trash: Consumer<Box<Song>>,
    pub recorded: Consumer<Recorded>,
    pub mic: Arc<Mutex<Producer<[f32; 2]>>>,
}

/// Sound from an input on its way to the mixer. The input runs on a clock of its own.
struct Mic {
    rx: Consumer<[f32; 2]>,
    on: bool,
    /// How far between the last two frames, and those frames.
    part: f64,
    two: [[f32; 2]; 2],
    /// How many frames are waiting, on average.
    fill: f32,
    /// How many to hold in hand. It grows when the input turns out to deliver in larger pieces.
    hold: usize,
}
impl Mic {
    /// Enough to bridge the time between two deliveries of a usual sound card.
    const LEAST: usize = 1024;
    const MOST: usize = 8192;

    fn add(&mut self, out: &mut [[f32; 2]], ratio: f64) {
        let mut have = self.rx.slots();
        if have > self.hold * 4 {
            // It got far behind, so skip to what is being played now.
            for _ in 0..have - self.hold {
                let _ = self.rx.pop();
            }
            have = self.hold;
            self.fill = have as f32;
        }
        if !self.on {
            self.on = have >= self.hold;
            self.fill = have as f32;
        }
        if !self.on {
            return;
        }
        self.fill += (have as f32 - self.fill) * 0.002;
        let drift = (self.fill as f64 / self.hold as f64 - 0.75).clamp(-1.0, 1.0) * 0.002;
        for o in out {
            self.part += ratio * (1.0 + drift);
            while self.part >= 1.0 {
                let Ok(v) = self.rx.pop() else {
                    self.on = false;
                    self.hold = (self.hold * 2).min(Self::MOST);
                    return;
                };
                self.two = [self.two[1], v];
                self.part -= 1.0;
            }
            for s in 0..2 {
                o[s] += self.two[0][s] + (self.two[1][s] - self.two[0][s]) * self.part as f32;
            }
        }
    }
}

/// Sound by channel, and by insert after its fader.
#[derive(Default)]
pub struct Taps {
    pub channels: Vec<Vec<[f32; 2]>>,
    pub inserts: Vec<Vec<[f32; 2]>>,
}

pub struct Engine {
    rate: f32,
    song: Box<Song>,
    cmds: Consumer<Cmd>,
    midi: Consumer<Cmd>,
    trash: Producer<Box<Song>>,
    recorded: Producer<Recorded>,
    mic: Mic,
    shared: Arc<Shared>,
    voices: Vec<Voice>,
    /// Ticks per frame, as of the last chunk.
    tick_frames: f64,
    born: u64,
    playing: bool,
    looping: bool,
    song_mode: bool,
    recording: bool,
    metronome: bool,
    endless: bool,
    /// Set when playback starts. The owner of the engine takes it to note the time.
    pub just_started: bool,
    click: (f32, f32), // seconds since the click, pitch
    pos: f64,
    /// Where the present chunk began.
    at: f64,
    tapped: usize,
    /// The last loop wrap overshot zero by a fraction of a sample; scan from zero next time.
    wrapped: bool,
    start: f64,
    ch_gain: Vec<[f32; 2]>,
    in_gain: [[f32; 2]; INSERTS],
    /// The notes that are down, for effects that follow them.
    down: Down,
    /// By insert, then by slot.
    fx: Vec<Vec<FxState>>,
    /// By channel.
    own: Vec<Own>,
    /// What each channel played last, for others to dip under.
    ch_keys: Vec<[[f32; 2]; CHUNK]>,
    buses: Vec<[[f32; 2]; CHUNK]>,
    /// The last sound of each insert before its fader, for others to duck to.
    keys: Vec<[[f32; 2]; CHUNK]>,
    send_gain: Vec<[f32; INSERTS]>,
    /// Keeps the sound of every channel and insert, when rendering to look at them one by one.
    pub taps: Option<Taps>,
    limiter: Limiter,
    ch_lines: Vec<Line>,
    clip_lines: Vec<Line>,
    lines: Vec<Line>,
    click_line: Line,
    /// Rendering to a file: wait for plugins rather than skip them.
    offline: bool,
    reset_plugins: bool,
    /// Where audio clips were cut off, to fade them out over the next chunk.
    cut: Option<f64>,
    /// Playback began in the middle of something, so fade audio clips in.
    ease: bool,
    preview: Option<Arc<Sample>>,
    preview_pos: f64,
    bend: Bend,
}

/// The pitch bend wheel.
#[derive(Default)]
struct Bend {
    channel: usize,
    /// Where the wheel is, and how far the sound has followed, in semitones.
    goal: f32,
    now: f32,
    /// For how many more chunks a plugin is told. One that is busy misses some.
    tell: u32,
}
impl Bend {
    fn set(&mut self, channel: usize, by: f32) {
        if self.channel != channel {
            *self = Bend { channel, ..Bend::default() };
        }
        (self.goal, self.tell) = (by, 50);
    }
    /// Follows the wheel within a few milliseconds, since it moves in steps.
    fn step(&mut self, secs: f32) {
        self.tell = self.tell.saturating_sub(1);
        self.now += (self.goal - self.now) * (1.0 - (-secs / 0.006).exp());
        if (self.goal - self.now).abs() < 0.002 {
            self.now = self.goal;
        }
    }
    fn of(&self, channel: usize) -> f32 {
        if channel == self.channel { self.now } else { 0.0 }
    }
}

/// While this lives, the processor rounds vanishingly small numbers to zero. Working on them exactly
/// is up to a hundred times slower, and plugins expect the host to see to it.
struct FlushTiny(u64);
impl FlushTiny {
    fn on() -> Self {
        let mut old = 0u64;
        #[cfg(target_arch = "x86_64")]
        // SAFETY: only the rounding bits of this thread's MXCSR change, and drop puts them back.
        unsafe {
            std::arch::asm!("stmxcsr [{}]", in(reg) &mut old, options(nostack));
            std::arch::asm!("ldmxcsr [{}]", in(reg) &(old as u32 | 0x8040), options(nostack));
        }
        #[cfg(target_arch = "aarch64")]
        // SAFETY: only the rounding bit of this thread's FPCR changes, and drop puts it back.
        unsafe {
            std::arch::asm!("mrs {}, fpcr", out(reg) old, options(nomem, nostack));
            std::arch::asm!("msr fpcr, {}", in(reg) old | 1 << 24, options(nostack));
        }
        FlushTiny(old)
    }
}
impl Drop for FlushTiny {
    fn drop(&mut self) {
        #[cfg(target_arch = "x86_64")]
        // SAFETY: writes back the value read in `on`.
        unsafe {
            std::arch::asm!("ldmxcsr [{}]", in(reg) &self.0, options(nostack));
        }
        #[cfg(target_arch = "aarch64")]
        // SAFETY: writes back the value read in `on`.
        unsafe {
            std::arch::asm!("msr fpcr, {}", in(reg) self.0, options(nostack));
        }
    }
}

fn pan_gain(vol: f32, pan: f32) -> [f32; 2] {
    // Squared fader for a natural taper; balance law keeps the centre at full level.
    let v = vol * vol;
    [v * (1.0 - pan.max(0.0)), v * (1.0 + pan.min(0.0))]
}

impl Engine {
    /// Returns the engine, the UI remote and the ring the MIDI input thread writes to.
    pub fn new(rate: f32, mut song: Song, shared: Arc<Shared>) -> (Engine, Remote, Producer<Cmd>) {
        song.prepare(rate);
        let (cmds, cmds_rx) = RingBuffer::new(256);
        let (midi, midi_rx) = RingBuffer::new(256);
        let (trash_tx, trash) = RingBuffer::new(256);
        let (rec_tx, recorded) = RingBuffer::new(1024);
        let (mic_tx, mic_rx) = RingBuffer::new(1 << 16);
        // Start with the faders where they are, so the first note is not faded in.
        let mut ch_gain = vec![[0.0; 2]; MAX_CHANNELS];
        let mut in_gain = [[0.0; 2]; INSERTS];
        let p = &song.project;
        if !p.channels.iter().any(|c| c.solo) {
            for (g, c) in ch_gain.iter_mut().zip(&p.channels).filter(|(_, c)| !c.mute) {
                *g = pan_gain(c.volume, c.pan);
            }
            for ((g, i), _) in
                in_gain.iter_mut().zip(&p.inserts).zip(&song.graph.heard).filter(|((_, i), h)| !i.mute && **h)
            {
                *g = pan_gain(i.volume, i.pan);
            }
        }
        let fx = std::mem::take(&mut song.fx);
        let own = std::mem::take(&mut song.own);
        let e = Engine {
            rate,
            song: Box::new(song),
            cmds: cmds_rx,
            midi: midi_rx,
            trash: trash_tx,
            recorded: rec_tx,
            mic: Mic { rx: mic_rx, on: false, part: 0.0, two: [[0.0; 2]; 2], fill: 0.0, hold: Mic::LEAST },
            shared,
            voices: (0..VOICES).map(|_| Voice::ready()).collect(),
            tick_frames: 0.004,
            born: 0,
            playing: false,
            looping: true,
            song_mode: false,
            recording: false,
            metronome: false,
            endless: false,
            just_started: false,
            click: (1.0, 0.0),
            pos: 0.0,
            at: 0.0,
            tapped: 0,
            wrapped: false,
            start: 0.0,
            ch_gain,
            in_gain,
            down: Down(Vec::with_capacity(PRESSED)),
            fx,
            own,
            ch_keys: vec![[[0.0; 2]; CHUNK]; MAX_CHANNELS],
            buses: vec![[[0.0; 2]; CHUNK]; INSERTS],
            keys: vec![[[0.0; 2]; CHUNK]; INSERTS],
            send_gain: vec![[0.0; INSERTS]; INSERTS],
            taps: None,
            limiter: Limiter::new(),
            ch_lines: (0..MAX_CHANNELS).map(|_| Line::new()).collect(),
            clip_lines: (0..INSERTS).map(|_| Line::new()).collect(),
            lines: (0..LINES).map(|_| Line::new()).collect(),
            click_line: Line::new(),
            offline: false,
            reset_plugins: false,
            cut: None,
            ease: false,
            preview: None,
            preview_pos: 0.0,
            bend: Bend::default(),
        };
        (e, Remote { cmds, trash, recorded, mic: Arc::new(Mutex::new(mic_tx)) }, midi)
    }

    pub fn late(&self) -> usize {
        self.song.late()
    }

    fn note_on(&mut self, ev: Event, delay: usize) {
        if ev.channel >= self.song.project.channels.len() {
            return;
        }
        if !ev.slide && self.down.0.len() < PRESSED {
            let at = crate::dsp::voice::Down { channel: ev.channel, key: ev.key, vel: ev.vel, on: delay, off: usize::MAX };
            self.down.0.push(Pressed { at, left: ev.len, live: ev.len.is_infinite() });
        }
        let c = &self.song.project.channels[ev.channel];
        let frame = self.tick_frames;
        if let Instrument::Bass(_) = c.instrument {
            if let Some(p) = self.own.get_mut(ev.channel).and_then(|o| o.player.as_mut()) {
                self.born += !ev.slide as u64;
                p.play(Hit { key: ev.key, vel: ev.vel, gate: ev.len, slide: ev.slide, feel: ev.feel }, delay);
            }
            return;
        }
        if let Instrument::SuperSynth(s) = &c.instrument {
            if let Some(p) = self.own.get_mut(ev.channel).and_then(|o| o.synth.as_mut()) {
                self.born += !ev.slide as u64;
                p.play(Hit { key: ev.key, vel: ev.vel, gate: ev.len, slide: ev.slide, feel: ev.feel }, delay, s);
            }
            return;
        }
        if let Instrument::StringsKeys(_) = &c.instrument {
            if let Some(p) = self.own.get_mut(ev.channel).and_then(|o| o.strings.as_mut()) {
                self.born += !ev.slide as u64;
                p.play(Hit { key: ev.key, vel: ev.vel, gate: ev.len, slide: ev.slide, feel: ev.feel }, delay);
            }
            return;
        }
        if let Instrument::SuperSampler(_) = &c.instrument {
            if let Some(p) = self.own.get_mut(ev.channel).and_then(|o| o.sampler.as_mut()) {
                self.born += !ev.slide as u64;
                p.play(Hit { key: ev.key, vel: ev.vel, gate: ev.len, slide: ev.slide, feel: ev.feel }, delay);
            }
            return;
        }
        if let Instrument::Drums(d) = &c.instrument {
            if let Some(p) = self.own.get_mut(ev.channel).and_then(|o| o.kit.as_mut()) {
                p.play(Hit { key: ev.key, vel: ev.vel, gate: ev.len, slide: ev.slide, feel: ev.feel }, delay, d, self.rate);
            }
            return;
        }
        if ev.slide {
            for v in self.voices.iter_mut().filter(|v| v.channel == ev.channel && v.held()) {
                v.slide_to(ev.key as f32 + ev.feel.fine / 100.0, (ev.len / frame) as f32);
            }
            return;
        }
        let mut from = None;
        if c.mono || c.cut > 0 {
            let chs = &self.song.project.channels;
            for v in self.voices.iter_mut().filter(|v| v.active) {
                let same = v.channel == ev.channel;
                // Notes that begin together are a chord, or two hats that belong together.
                if (same && c.mono || !same && c.cut > 0 && chs.get(v.channel).is_some_and(|o| o.cut == c.cut))
                    && !v.begins_at(delay)
                {
                    if same && v.held() {
                        from = Some(v.pitch());
                    }
                    v.cut_at(delay);
                }
            }
        }
        if matches!(c.instrument, Instrument::Struck(_)) {
            let old = |v: &&mut Voice| v.active && v.channel == ev.channel && v.key == ev.key && !v.begins_at(delay);
            self.voices.iter_mut().filter(old).for_each(Voice::hit_again);
        }
        let glide = c.glide * self.rate;
        self.born += 1;
        let slot = self
            .voices
            .iter()
            .position(|v| !v.active)
            // Never steal from a plugin: it would keep the note sounding for good.
            .or_else(|| {
                let own = |i: &usize| self.song.nodes.get(self.voices[*i].channel).is_none_or(|n| n.is_none());
                (0..VOICES).filter(own).min_by_key(|i| self.voices[*i].age)
            });
        let Some(slot) = slot else { return };
        self.voices[slot].start(ev.channel, ev.key, ev.vel, ev.len, delay, self.born);
        self.voices[slot].feel(ev.feel);
        if let Some(p) = from.filter(|_| glide > 0.0) {
            self.voices[slot].from(p, glide);
        }
    }

    fn release_all(&mut self) {
        self.down.0.clear();
        self.voices.iter_mut().for_each(Voice::release);
        self.players().for_each(Player::let_go_all);
        self.synths().for_each(SuperPlayer::let_go_all);
        self.samplers().for_each(SamplerPlayer::let_go_all);
        self.kits().for_each(drums::Player::let_go_all);
        self.strings().for_each(StringsPlayer::let_go_all);
    }
    fn strings(&mut self) -> impl Iterator<Item = &mut StringsPlayer> {
        self.own.iter_mut().filter_map(|o| o.strings.as_deref_mut())
    }
    fn samplers(&mut self) -> impl Iterator<Item = &mut SamplerPlayer> {
        self.own.iter_mut().filter_map(|o| o.sampler.as_deref_mut())
    }
    fn synths(&mut self) -> impl Iterator<Item = &mut SuperPlayer> {
        self.own.iter_mut().filter_map(|o| o.synth.as_deref_mut())
    }
    fn players(&mut self) -> impl Iterator<Item = &mut Player> {
        self.own.iter_mut().filter_map(|o| o.player.as_deref_mut())
    }

    fn kits(&mut self) -> impl Iterator<Item = &mut drums::Player> {
        self.own.iter_mut().filter_map(|o| o.kit.as_deref_mut())
    }

    fn jump(&mut self) {
        if self.playing && self.song_mode {
            self.cut = Some(self.pos);
        }
        self.ease = true;
    }

    fn handle(&mut self, c: Cmd) {
        match c {
            Cmd::Song(mut s) => {
                // Effects that were there before carry on, so an edit does not cut off their echoes.
                for (new, old) in s.fx.iter_mut().zip(&mut self.fx) {
                    for n in new {
                        if let Some(o) = old.iter_mut().find(|o| o.id == n.id && o.kind == n.kind) {
                            std::mem::swap(n, o);
                        }
                    }
                }
                let same = s.project.channels.len() == self.song.project.channels.len();
                for (n, o) in s.own.iter_mut().zip(&mut self.own).filter(|_| same) {
                    if n.player.is_some() && o.player.is_some() {
                        std::mem::swap(&mut n.player, &mut o.player);
                        std::mem::swap(&mut n.dip, &mut o.dip);
                    }
                    if let (Some(n), Some(o)) = (&mut n.synth, &mut o.synth) {
                        n.go_on(o);
                    }
                    if let (Some(n), Some(o)) = (&mut n.strings, &mut o.strings) {
                        n.go_on(o);
                    }
                    if let (Some(n), Some(o)) = (&mut n.sampler, &mut o.sampler) {
                        n.go_on(o);
                    }
                    if n.kit.is_some() && o.kit.is_some() {
                        std::mem::swap(&mut n.kit, &mut o.kit);
                        for (a, l) in n.outs.iter().zip(&mut n.lines) {
                            if let Some(i) = o.outs.iter().position(|b| b.insert == a.insert) {
                                std::mem::swap(l, &mut o.lines[i]);
                            }
                        }
                    }
                    for n in &mut n.fx {
                        if let Some(o) = o.fx.iter_mut().find(|o| o.id == n.id && o.kind == n.kind) {
                            std::mem::swap(n, o);
                        }
                    }
                }
                self.song.own = std::mem::replace(&mut self.own, std::mem::take(&mut s.own));
                // What is left over goes back with the old song, to be freed elsewhere.
                self.song.fx = std::mem::replace(&mut self.fx, std::mem::take(&mut s.fx));
                if s.project.channels.len() != self.song.project.channels.len() {
                    // Channel numbers moved, so sounding voices would switch instrument.
                    self.voices.iter_mut().for_each(Voice::kill);
                    // The same for plugins, which hold their own notes.
                    self.voices.iter_mut().filter(|v| v.note.is_some()).for_each(|v| v.active = false);
                    self.reset_plugins = true;
                }
                let old = std::mem::replace(&mut self.song, s);
                if let Err(rtrb::PushError::Full(b)) = self.trash.push(old) {
                    std::mem::forget(b); // leaking beats freeing on the audio thread
                }
            }
            Cmd::Play => {
                self.jump();
                self.just_started = true;
                self.playing = true;
                self.pos = self.start;
                self.wrapped = false;
            }
            Cmd::Stop => {
                self.jump();
                self.playing = false;
                self.pos = self.start;
                self.wrapped = false;
                self.release_all();
            }
            Cmd::Seek(t) => {
                self.jump();
                self.start = t.max(0.0);
                self.pos = self.start;
                self.wrapped = false;
                self.release_all();
            }
            Cmd::SongMode(on) => {
                if self.song_mode != on {
                    self.jump();
                    self.song_mode = on;
                    self.start = 0.0;
                    self.pos = 0.0;
                    self.wrapped = false;
                    self.release_all();
                }
            }
            Cmd::Bend { channel, by } => self.bend.set(channel, by),
            Cmd::Preview(s) => {
                self.preview = s;
                self.preview_pos = 0.0;
            }
            Cmd::Record(on) => self.recording = on,
            Cmd::Metronome(on) => self.metronome = on,
            Cmd::Endless(on) => self.endless = on,
            Cmd::NoteOn { channel, key, vel } => {
                self.note_on(
                    Event { tick: 0.0, len: f64::INFINITY, channel, key, vel, slide: false, feel: Feel::default() },
                    0,
                );
                self.record(true, channel, key, vel);
            }
            Cmd::NoteOff { channel, key } => {
                self.down.0.retain(|d| !(d.live && d.at.channel == channel && d.at.key == key));
                for v in &mut self.voices {
                    if v.active && v.live && v.channel == channel && v.key == key {
                        v.release();
                    }
                }
                if let Some(p) = self.own.get_mut(channel).and_then(|o| o.player.as_mut()) {
                    p.let_go(key);
                }
                if let Some(p) = self.own.get_mut(channel).and_then(|o| o.synth.as_mut()) {
                    p.let_go(key);
                }
                if let Some(p) = self.own.get_mut(channel).and_then(|o| o.strings.as_mut()) {
                    p.let_go(key);
                }
                if let Some(p) = self.own.get_mut(channel).and_then(|o| o.sampler.as_mut()) {
                    p.let_go(key);
                }
                if let Some(p) = self.own.get_mut(channel).and_then(|o| o.kit.as_mut()) {
                    p.let_go(key);
                }
                self.record(false, channel, key, 0.0);
            }
            Cmd::Panic => {
                self.down.0.clear();
                self.voices.iter_mut().for_each(Voice::kill);
                self.players().for_each(Player::silence);
                self.synths().for_each(SuperPlayer::silence);
                self.strings().for_each(StringsPlayer::silence);
                self.samplers().for_each(SamplerPlayer::silence);
                self.kits().for_each(drums::Player::silence);
                self.own.iter_mut().flat_map(|o| &mut o.fx).for_each(FxState::clear);
                self.fx.iter_mut().flatten().for_each(FxState::clear);
                self.reset_plugins = true;
            }
        }
    }

    fn record(&mut self, on: bool, channel: usize, key: u8, vel: f32) {
        if self.playing && self.recording {
            let _ = self.recorded.push(Recorded { on, channel, key, vel, tick: self.pos });
        }
    }

    pub fn process(&mut self, out: &mut [[f32; 2]]) {
        let t0 = std::time::Instant::now();
        let _fast = FlushTiny::on();
        while let Ok(c) = self.cmds.pop() {
            self.handle(c);
        }
        while let Ok(c) = self.midi.pop() {
            self.handle(c);
        }
        for chunk in out.chunks_mut(CHUNK) {
            self.chunk(chunk);
        }
        let s = &self.shared;
        s.pos.store(self.pos.to_bits(), Relaxed);
        s.playing.store(self.playing, Relaxed);
        let playing = self.own.iter().filter(|o| o.player.as_ref().is_some_and(|p| p.sounding)).count();
        let more: usize = self.own.iter().filter_map(|o| o.synth.as_ref()).map(|p| p.sounding()).sum();
        let more = more + self.own.iter().filter_map(|o| o.sampler.as_ref()).map(|p| p.sounding()).sum::<usize>();
        let hits: usize = self.own.iter().filter_map(|o| o.kit.as_ref()).map(|k| k.sounding()).sum();
        let more = more + self.own.iter().filter_map(|o| o.strings.as_ref()).map(|p| p.sounding()).sum::<usize>();
        s.voices.store(self.voices.iter().filter(|v| v.active).count() + playing + more + hits, Relaxed);
        let load = t0.elapsed().as_secs_f32() * self.rate / out.len().max(1) as f32;
        let old = f32::from_bits(s.load.load(Relaxed));
        s.load.store((old + (load - old) * 0.05).to_bits(), Relaxed);
    }

    /// Starts every event in the next `frames` frames and moves the transport.
    fn schedule(&mut self, frames: usize) {
        let mut done = 0usize;
        // At most a few loop wraps fit in one chunk; the bound rules out spinning.
        for _ in 0..8 {
            let (events, len) = if self.song_mode { &self.song.song } else { &self.song.pattern };
            let len = if self.endless { f64::INFINITY } else { *len };
            if self.pos >= len {
                if !self.looping {
                    self.playing = false;
                    return;
                }
                self.pos %= len;
            }
            let left = frames - done;
            let from = self.pos;
            let tempo = &self.song.tempo[self.song_mode as usize];
            let t = tempo.secs(from);
            let to_end = ((tempo.secs(len) - t) * self.rate as f64 - 1e-6).ceil().max(1.0) as usize;
            let n = left.min(to_end);
            let next = tempo.tick(t + n as f64 / self.rate as f64);
            // The tempo hardly moves within a chunk, so spread the ticks evenly.
            let tps = (next - from) / n as f64;
            if self.song_mode {
                let ease = if std::mem::take(&mut self.ease) { 0.0 } else { 1.0 };
                play_audio(&self.song, &mut self.buses, from, done, n, self.rate, [ease, 1.0]);
            }
            let to = next.min(len);
            let scan = if std::mem::take(&mut self.wrapped) { 0.0 } else { from };
            let mut i = events.partition_point(|e| e.tick < scan);
            loop {
                let (events, _) = if self.song_mode { &self.song.song } else { &self.song.pattern };
                let Some(ev) = events.get(i).copied().filter(|e| e.tick < to) else { break };
                self.note_on(ev, done + ((ev.tick - from).max(0.0) / tps) as usize);
                i += 1;
            }
            if self.metronome {
                let m = self.song.project.meter;
                let beat = (scan / m.count() as f64).ceil();
                if beat * (m.count() as f64) < to {
                    let tick = beat as u32 * m.count();
                    let first = tick.is_multiple_of(m.bar());
                    let group = m.beat() > m.count() && tick.is_multiple_of(m.beat());
                    self.click = (0.0, if first { 1760.0 } else if group { 1397.0 } else { 1175.0 });
                }
            }
            self.pos = next;
            if self.pos >= len && self.looping {
                self.pos = (self.pos - len) % len;
                self.wrapped = true;
            }
            done += n;
            if done >= frames {
                return;
            }
        }
    }

    /// Moves every automated setting to where its curve is now.
    fn automate(&mut self) {
        let on = self.playing && self.song_mode;
        if !on && self.offline {
            return; // the song has ended and only its echoes are left, so keep the final settings
        }
        let song = &mut *self.song;
        for a in &mut song.autos {
            let h = if on { auto::height(a.curves.iter(), self.pos) } else { None };
            match (&a.node, &a.target) {
                (Some(node), Target::Plugin { param, .. }) => {
                    if let Some(h) = h.filter(|h| *h != a.last)
                        && node.turn(*param, h as f64, self.offline)
                    {
                        a.last = h;
                    }
                }
                _ => {
                    if let Some(s) = auto::setting(&mut song.project, &a.target) {
                        *s.value = h.map_or(a.knob, |h| s.range.real(h));
                    }
                }
            }
        }
    }

    fn chunk(&mut self, out: &mut [[f32; 2]]) {
        let n = out.len();
        self.automate();
        let rate = self.rate;
        self.bend.step(n as f32 / rate);
        let bpm = self.song.project.bpm;
        let tempo = &self.song.tempo[self.song_mode as usize];
        let secs = tempo.secs(self.pos);
        let tps = (tempo.tick(secs + n as f64 / rate as f64) - self.pos) / n as f64;
        self.tick_frames = tps;
        let now = Moment { playing: self.playing, bpm: bpm as f64, meter: self.song.project.meter, ticks: self.pos, secs, rate: rate as f64 };
        let reset = std::mem::take(&mut self.reset_plugins);
        let wait = self.offline;
        for b in &mut self.buses {
            b[..n].fill([0.0; 2]);
        }
        if let Some(at) = self.cut.take() {
            play_audio(&self.song, &mut self.buses, at, 0, n, rate, [1.0, 0.0]);
        }
        self.at = self.pos;
        if self.playing {
            self.schedule(n);
        }

        let song = &*self.song;
        let p = &song.project;
        // So far the mixer inputs hold only audio clips.
        for ((b, l), w) in self.buses.iter_mut().zip(&mut self.clip_lines).zip(&song.graph.clips) {
            l.run(&mut b[..n], *w);
        }
        let mic = self.shared.mic_rate.load(Relaxed);
        if mic > 0 {
            let to = self.shared.mic_insert.load(Relaxed).min(INSERTS - 1);
            self.mic.add(&mut self.buses[to][..n], mic as f64 / rate as f64);
        } else {
            (self.mic.on, self.mic.hold) = (false, Mic::LEAST);
        }
        for d in &mut self.down.0 {
            let long = d.left / tps.max(1e-9);
            d.at.off = if long < n as f64 { d.at.on + long.max(1.0) as usize } else { usize::MAX };
        }
        // Most channels have few voices, so count first and stop looking once all are found.
        let mut sounding = [0usize; MAX_CHANNELS];
        for v in self.voices.iter().filter(|v| v.active) {
            sounding[v.channel] += 1;
        }
        let ch_solo = p.channels.iter().any(|c| c.solo);
        let bass = |c: &Channel| if let Instrument::Bass(b) = &c.instrument { b.dip_from } else { None };
        // Those that dip under another channel come after all others, to hear its hits in time.
        let order = |late: bool| p.channels.iter().enumerate().filter(move |(_, c)| bass(c).is_some() == late);
        let keyed = p.channels.iter().any(|c| bass(c).is_some());
        for (ci, c) in order(false).chain(order(true)) {
            let audible = !c.mute && (!ch_solo || c.solo);
            let to = if audible { pan_gain(c.volume, c.pan) } else { [0.0; 2] };
            let from = std::mem::replace(&mut self.ch_gain[ci], to);
            let mut tmp = [[0.0f32; 2]; CHUNK];
            let mut any = false;
            let pitch = c.pitch + self.bend.of(ci);
            if let Some(node) = song.nodes.get(ci).and_then(|n| n.as_ref()) {
                any = true;
                let mine = self.voices.iter_mut().filter(|v| v.active && v.channel == ci).take(sounding[ci]);
                let bend = (self.bend.channel == ci && self.bend.tell > 0).then_some(self.bend.now);
                node.play(wait, &mut tmp[..n], now, tps, mine, bend, reset);
            } else if let Instrument::Bass(b) = &c.instrument {
                let Some(own) = self.own.get_mut(ci) else { continue };
                let Some(player) = &mut own.player else { continue };
                // Echoes go on after the last note.
                any = player.busy() || own.fx.iter().any(FxState::rings);
                let mut low = [[0.0f32; 2]; CHUNK];
                player.render(&mut tmp[..n], &mut low[..n], b, &Beat { rate, ticks: tps, pitch });
                let add = |to: &mut [[f32; 2]]| {
                    to.iter_mut().zip(&low).for_each(|(t, l)| (t[0], t[1]) = (t[0] + l[0], t[1] + l[1]));
                };
                if b.sound.fx_sub {
                    add(&mut tmp[..n]);
                }
                let pos = self.playing.then_some(self.at);
                let mut scene = Scene { rate, bpm, pos, ticks: tps, key: &[] };
                for (slot, state) in b.fx.iter().zip(&mut own.fx) {
                    if any && slot.on && slot.id == state.id && slot.effect.kind() == state.kind {
                        self.down.tell(state, &slot.effect);
                        state.run(&mut tmp[..n], &slot.effect, &scene);
                    }
                }
                if !b.sound.fx_sub {
                    add(&mut tmp[..n]);
                }
                if let (Some(from), Some(dip), true) = (b.dip_from, &mut own.dip, b.sound.dip > 0.0)
                    && let Some(key) = self.ch_keys.get(from)
                {
                    scene.key = &key[..n];
                    dip.duck(&mut tmp[..n], &DuckFx { duck: b.sound.dip, duck_release: b.sound.dip_release, duck_from: 0 }, &scene);
                }
            } else if let Instrument::SuperSynth(s) = &c.instrument {
                let Some(player) = self.own.get_mut(ci).and_then(|o| o.synth.as_mut()) else { continue };
                any = player.busy();
                let pos = self.playing.then_some(self.at);
                let scene = Scene { rate, bpm, pos, ticks: tps, key: &[] };
                // Even in silence, so that what never starts over keeps running.
                player.render(&mut tmp[..n], s, &Beat { rate, ticks: tps, pitch }, &scene);
                any |= player.busy();
            } else if let Instrument::StringsKeys(s) = &c.instrument {
                let Some(player) = self.own.get_mut(ci).and_then(|o| o.strings.as_mut()) else { continue };
                any = player.busy();
                let pos = self.playing.then_some(self.at);
                let scene = Scene { rate, bpm, pos, ticks: tps, key: &[] };
                player.render(&mut tmp[..n], s, &Beat { rate, ticks: tps, pitch }, &scene);
                any |= player.busy();
            } else if let Instrument::SuperSampler(s) = &c.instrument {
                let Some(player) = self.own.get_mut(ci).and_then(|o| o.sampler.as_mut()) else { continue };
                any = player.busy();
                let pos = self.playing.then_some(self.at);
                let scene = Scene { rate, bpm, pos, ticks: tps, key: &[] };
                let recs = song.recs.get(ci).map_or(&[][..], |v| v);
                player.render(&mut tmp[..n], s, recs, &Beat { rate, ticks: tps, pitch }, &scene);
                any |= player.busy();
            } else if let Instrument::Drums(d) = &c.instrument {
                let Some(own) = self.own.get_mut(ci) else { continue };
                let Some(kit) = &mut own.kit else { continue };
                any = kit.busy() || own.fx.iter().any(FxState::rings);
                own.outs.iter_mut().for_each(|o| o.buf[..n].fill([0.0; 2]));
                let layers = song.layers.get(ci).map_or(&[][..], |l| l);
                let mut kicks = [[0.0f32; 2]; CHUNK];
                kit.render(&mut tmp[..n], &mut own.outs, &mut kicks[..n], d, layers, &Beat { rate, ticks: tps, pitch });
                let scene = Scene { rate, bpm, pos: self.playing.then_some(self.at), ticks: tps, key: &[] };
                for (slot, state) in d.fx.iter().zip(&mut own.fx) {
                    if any && slot.on && slot.id == state.id && slot.effect.kind() == state.kind {
                        self.down.tell(state, &slot.effect);
                        state.run(&mut tmp[..n], &slot.effect, &scene);
                    }
                }
                kit.finish(&mut tmp[..n], &mut own.outs, d, rate);
                for (o, l) in own.outs.iter_mut().zip(&mut own.lines) {
                    // These skip the channel's own line, since another insert may need another wait.
                    let to_insert = o.insert.min(INSERTS - 1);
                    l.run(&mut o.buf[..n], song.graph.clips[to_insert]);
                    mix(&mut self.buses[to_insert][..n], &o.buf[..n], from, to);
                }
                if keyed {
                    self.ch_keys[ci][..n].copy_from_slice(&kicks[..n]);
                }
            } else {
                let sample = song.samples.get(ci).and_then(|s| s.as_ref());
                let play = Play { ins: &c.instrument, sample, rate, ticks: tps, pitch };
                for v in self.voices.iter_mut().filter(|v| v.active && v.channel == ci).take(sounding[ci]) {
                    any = true;
                    v.render(&mut tmp[..n], &play);
                }
            }
            if keyed && !c.instrument.is_drums() {
                self.ch_keys[ci][..n].copy_from_slice(&tmp[..n]);
            }
            let wait = song.graph.channels.get(ci).copied().unwrap_or(0);
            self.ch_lines[ci].run(&mut tmp[..n], wait);
            if any || wait > 0 {
                mix(&mut self.buses[c.insert.min(INSERTS - 1)][..n], &tmp[..n], from, to);
                if let Some(t) = &mut self.taps {
                    let v = &mut t.channels[ci];
                    let at = v.len();
                    v.resize(at + n, [0.0; 2]);
                    mix(&mut v[at..], &tmp[..n], from, to);
                    // Pads with an insert of their own are still this channel's.
                    for o in self.own.get(ci).into_iter().flat_map(|o| &o.outs) {
                        mix(&mut v[at..], &o.buf[..n], from, to);
                    }
                }
            } else if let Some(t) = &mut self.taps {
                let v = &mut t.channels[ci];
                v.resize(v.len() + n, [0.0; 2]);
            }
        }

        let pos = self.playing.then_some(self.at);
        for &i in &song.graph.order {
            let ins = &p.inserts[i];
            let to = if !ins.mute && song.graph.heard[i] { pan_gain(ins.volume, ins.pan) } else { [0.0; 2] };
            let from = std::mem::replace(&mut self.in_gain[i], to);
            let mut bus = self.buses[i];
            let bus = &mut bus[..n];
            for (slot, state) in ins.fx.iter().zip(self.fx.get_mut(i).into_iter().flatten()) {
                if slot.on && slot.id == state.id && slot.effect.kind() == state.kind {
                    let from = slot.effect.key().unwrap_or(0);
                    let scene = Scene { rate, bpm, pos, ticks: tps, key: &self.keys[from][..n] };
                    let seen = slot.effect.kind().large() && self.shared.scope.at.load(Relaxed) == Scope::key(i, slot.id);
                    // A picture of the sides needs both of them afterwards, instead of before and after.
                    let sides = slot.effect.kind() == FxKind::Stereo;
                    let mut before = [0.0f32; CHUNK];
                    if seen && !sides {
                        before.iter_mut().zip(bus.iter()).for_each(|(b, f)| *b = f[0] + f[1]);
                    }
                    self.down.tell(state, &slot.effect);
                    state.run(bus, &slot.effect, &scene);
                    if seen {
                        self.shared.scope.put(&before[..n], bus, sides);
                        if let Some(m) = state.meters() {
                            self.shared.scope.meters.iter().zip(m).for_each(|(s, m)| s.store(m.to_bits(), Relaxed));
                        }
                        for (to, n) in self.shared.scope.notes.iter().zip(state.notes()) {
                            to.store(n.to_bits(), Relaxed);
                        }
                    }
                }
            }
            for node in song.fx_nodes.get(i).into_iter().flatten() {
                node.effect(wait, bus, now, reset);
            }
            self.keys[i][..n].copy_from_slice(bus);
            let mut post = [[0.0f32; 2]; CHUNK];
            mix(&mut post[..n], bus, from, to);
            for side in 0..2 {
                let pk = post[..n].iter().fold(0.0f32, |m, f| m.max(f[side].abs()));
                self.shared.put_peak(i, side, pk);
            }
            if i == 0 {
                self.buses[0][..n].copy_from_slice(&post[..n]);
                continue;
            }
            for e in &song.graph.edges[i] {
                let (from, to) = match e.send {
                    None => (1.0, 1.0),
                    Some(s) => {
                        let v = ins.sends[s].amount;
                        (std::mem::replace(&mut self.send_gain[i][e.to], v * v), v * v)
                    }
                };
                let mut out = [[0.0f32; 2]; CHUNK];
                mix(&mut out[..n], &post[..n], [from; 2], [to; 2]);
                if e.wait > 0 {
                    self.lines[e.line].run(&mut out[..n], e.wait);
                }
                if e.to == 0
                    && let Some(t) = &mut self.taps
                {
                    let v = &mut t.inserts[i];
                    v.resize(self.tapped + n, [0.0; 2]);
                    mix(&mut v[self.tapped..], &out[..n], [1.0; 2], [1.0; 2]);
                }
                mix(&mut self.buses[e.to][..n], &out[..n], [1.0; 2], [1.0; 2]);
            }
        }
        self.down.0.retain_mut(|d| {
            d.left -= tps * n.saturating_sub(d.at.on) as f64;
            d.at.on = 0;
            d.left > 0.0 && d.at.off > n
        });
        if self.taps.is_some() {
            self.tapped += n;
        }
        let master = &mut self.buses[0][..n];
        let mut click = [[0.0f32; 2]; CHUNK];
        if self.click.0 < 0.06 {
            for f in &mut click[..n] {
                let y =
                    (self.click.0 * self.click.1 * std::f32::consts::TAU).sin() * (-self.click.0 / 0.012).exp() * 0.3;
                self.click.0 += 1.0 / rate;
                f[0] += y;
                f[1] += y;
            }
        }
        self.click_line.run(&mut click[..n], song.graph.total.min(LONGEST));
        mix(master, &click[..n], [1.0; 2], [1.0; 2]);
        if let Some(s) = &self.preview {
            let step = (s.rate / rate) as f64;
            for f in master.iter_mut() {
                let y = s.at(self.preview_pos);
                self.preview_pos += step;
                f[0] += y[0] * 0.6;
                f[1] += y[1] * 0.6;
            }
        }
        self.limiter.run(master, rate);
        out.copy_from_slice(master);
    }
}

/// Adds the audio clips that sound from `tick` on to the mixer inputs, `n` frames from `done`.
fn play_audio(
    song: &Song,
    buses: &mut [[[f32; 2]; CHUNK]],
    tick: f64,
    done: usize,
    n: usize,
    rate: f32,
    ramp: [f32; 2],
) {
    let tempo = &song.tempo[1];
    let now = tempo.secs(tick) * rate as f64;
    let until = tempo.after(tick, n as f64 / rate as f64);
    for (c, s) in song.project.audio.iter().zip(&song.audio) {
        let Some(s) = s else { continue };
        let (start, end) = (c.start as f64, (c.start + c.len) as f64);
        if tick >= end || until <= start || song.project.lane_mute(c.lane) {
            continue;
        }
        // In frames of the output, from here on.
        let [start, end] = [start, end].map(|t| tempo.secs(t) * rate as f64);
        let gain = c.volume * c.volume;
        let edge = 0.002 * rate as f64;
        // A clip whose sound was made for it comes ready cut and turned.
        let made = c.is_made();
        let skip = if made { 0.0 } else { c.offset as f64 } * s.rate as f64;
        let step = (s.rate / rate) as f64 * if made { 1.0 } else { c.speed() };
        let turned = c.reverse && !made;
        let fade = [c.fade_in, c.fade_out].map(|f| f as f64 * rate as f64);
        let bus = &mut buses[c.insert.min(INSERTS - 1)][done..done + n];
        for (i, o) in bus.iter_mut().enumerate() {
            // Frames since the clip began, and until it ends.
            let t = now + i as f64;
            if t + 1e-6 < start || t >= end {
                continue;
            }
            let mut since = (t - start).max(0.0);
            if step == 1.0 {
                // Land on whole samples, so a file at the device's own rate plays back untouched.
                since = (since + 0.3137).floor();
            }
            let mut g = gain * (ramp[0] + (ramp[1] - ramp[0]) * (i + 1) as f32 / n as f32);
            g *= ((end - t) / edge).min(1.0) as f32;
            if c.offset > 0.0 || turned {
                g *= ((since + 1.0) / edge).min(1.0) as f32;
            }
            // Curved so that two clips fading into each other keep the same loudness.
            for (long, left) in [(fade[0], since), (fade[1], end - t)] {
                if left < long {
                    g *= (left / long * std::f64::consts::FRAC_PI_2).sin() as f32;
                }
            }
            let at = since * step + skip.round();
            let y = s.at(if turned { s.frames.len() as f64 - 1.0 - at } else { at });
            o[0] += y[0] * g;
            o[1] += y[1] * g;
        }
    }
}

/// Adds `src` to `dst`, sliding the gain from `from` to `to` so fader moves do not crackle.
fn mix(dst: &mut [[f32; 2]], src: &[[f32; 2]], from: [f32; 2], to: [f32; 2]) {
    let k = 1.0 / dst.len() as f32;
    for (i, (d, s)) in dst.iter_mut().zip(src).enumerate() {
        let t = (i + 1) as f32 * k;
        for c in 0..2 {
            d[c] += s[c] * (from[c] + (to[c] - from[c]) * t);
        }
    }
}

/// Plays the song through in blocks of `block` frames. Returns how long each took, in seconds, and
/// the most voices that sounded at once.
pub fn bench(song: Song, rate: u32, block: usize) -> (Vec<f32>, usize) {
    let frames = song.tempo[1].secs(song.song.1) * rate as f64;
    let shared = Arc::<Shared>::default();
    let (mut e, _remote, _midi) = Engine::new(rate as f32, song, shared.clone());
    e.song_mode = true;
    e.playing = true;
    let mut out = vec![[0.0; 2]; block];
    let mut most = 0;
    let mut one = |_| {
        let t = std::time::Instant::now();
        e.process(&mut out);
        most = most.max(shared.voices.load(Relaxed));
        t.elapsed().as_secs_f32()
    };
    let times = (0..frames as usize / block).map(&mut one).collect();
    (times, most)
}

/// A rendered song, or part of one.
pub struct Rendered {
    pub master: Vec<[f32; 2]>,
    /// Every channel and insert by itself, if asked for.
    pub taps: Taps,
    /// The least gain the safety limiter let through, 1 if it had nothing to do.
    pub squeeze: f32,
}

/// Renders a song faster than real time, using the same engine the speakers use.
pub fn render(song: Song, song_mode: bool, rate: u32) -> Vec<[f32; 2]> {
    render_part(song, song_mode, rate, None, false).master
}

/// Renders the ticks of `part`, or all of it with its echoes. `taps` also keeps each track apart.
pub fn render_part(song: Song, song_mode: bool, rate: u32, part: Option<(f64, f64)>, taps: bool) -> Rendered {
    let tempo = &song.tempo[song_mode as usize];
    let end = if song_mode { song.song.1 } else { song.pattern.1 };
    let (from, to) = part.unwrap_or((0.0, end));
    // Begin a little early, so notes and echoes from before the part are there.
    let begin = if song_mode { (from - 2.0 * BAR as f64).max(0.0) } else { 0.0 };
    let frames = |a: f64, b: f64| ((tempo.secs(b) - tempo.secs(a)) * rate as f64).round() as usize;
    let (lead, len) = (frames(begin, from), frames(from, to));
    let late = song.late();
    let tracks_late = late - song.graph.master;
    let nodes: Vec<_> = song.all_nodes().cloned().collect();
    nodes.iter().for_each(|n| n.exporting.store(true, Relaxed));
    let (mut e, _remote, _midi) = Engine::new(rate as f32, song, Arc::default());
    if taps {
        e.taps = Some(Taps { channels: vec![vec![]; e.song.project.channels.len()], inserts: vec![vec![]; INSERTS] });
    }
    e.offline = true;
    e.reset_plugins = true;
    // A pattern that is heard in part keeps looping, as it does in the app.
    e.looping = !song_mode && part.is_some();
    e.song_mode = song_mode;
    e.playing = true;
    e.start = begin;
    e.pos = begin;
    let mut out = vec![[0.0; 2]; lead];
    e.process(&mut out);
    e.limiter.least = 1.0;
    let mut out = vec![[0.0; 2]; len + late];
    e.process(&mut out);
    // Let echoes ring out: stop at half a second of near silence, or after ten seconds.
    let half = rate as usize / 2;
    for _ in 0..if part.is_some() { 0 } else { 20 } {
        let mut tail = vec![[0.0; 2]; half];
        e.process(&mut tail);
        let loud = tail.iter().flatten().any(|s| s.abs() > 0.0005);
        out.extend(tail);
        if !loud {
            break;
        }
    }
    nodes.iter().for_each(|n| n.exporting.store(false, Relaxed));
    out.drain(..late);
    let mut taps = e.taps.take().unwrap_or_default();
    for v in taps.channels.iter_mut().chain(&mut taps.inserts).filter(|v| !v.is_empty()) {
        v.resize(e.tapped, [0.0; 2]);
        v.drain(..(lead + tracks_late).min(v.len()));
        v.truncate(out.len());
    }
    Rendered { master: out, taps, squeeze: e.limiter.least }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(p: &Project) -> Song {
        Song::compile(p, vec![None; p.channels.len()], 0).with_recs(crate::dsp::super_sampler::load_all(p).unwrap())
    }
    fn one_kick(step: u32) -> Project {
        let mut p = Project::empty();
        p.patterns[0].notes[0].push(Note::new(step * STEP, STEP, STEP_KEY, 1.0));
        p
    }
    fn onset(b: &[[f32; 2]]) -> Option<usize> {
        b.iter().position(|f| f[0].abs() > 1e-4)
    }

    #[test]
    fn the_metronome_counts_in_the_time_signature() {
        // Which clicks begin a bar, a group of three, or neither, in two bars of an empty pattern.
        let clicks = |meter: &str| {
            let mut p = Project::empty();
            p.set_meter(Meter::try_from(meter.to_string()).unwrap());
            p.patterns[0].steps = p.meter.steps() * 2;
            let ticks = p.patterns[0].len();
            let (mut e, mut r, _m) = Engine::new(48000.0, song(&p), Arc::default());
            for c in [Cmd::Metronome(true), Cmd::Play] {
                r.cmds.push(c).ok().unwrap();
            }
            let mut heard = vec![];
            // At 120 BPM a tick is 250 frames. Small blocks, and the last ends just before it comes round.
            let mut b = [[0.0; 2]; 50];
            for i in 0..ticks * 5 {
                let old = e.click;
                e.process(&mut b);
                if e.click != old && e.click.0 < old.0 || i == 0 {
                    let kind = match e.click.1 as u32 { 1760 => 'B', 1397 => 'g', _ => '-' };
                    heard.push((i / 5, kind));
                }
            }
            let step = heard[1].0 - heard[0].0;
            assert!(heard.windows(2).all(|w| w[1].0 - w[0].0 == step), "{heard:?}");
            (step, heard.iter().map(|h| h.1).collect::<String>())
        };
        assert_eq!(clicks("4/4"), (96, "B---B---".into()));
        assert_eq!(clicks("3/4"), (96, "B--B--".into()));
        assert_eq!(clicks("6/8"), (48, "B--g--B--g--".into()));
        assert_eq!(clicks("7/8"), (48, "B------B------".into()));
    }

    #[test]
    fn notes_start_on_the_right_sample() {
        // 120 BPM: a step is 0.125 s, so step 4 is at 24000 samples.
        let out = render(song(&one_kick(4)), false, 48000);
        let at = onset(&out).unwrap();
        assert!((24000..24040).contains(&at), "{at}");
    }

    #[test]
    fn automation_turns_a_knob_in_the_song_only() {
        let mut p = Project::empty();
        let i = p.add_channel("S", Instrument::Synth(Synth { sustain: 1.0, ..Synth::default() }));
        p.patterns[0].notes[i].push(Note::new(0, BAR, 60, 1.0));
        p.clips.push(Clip::new(0, 0, 0, BAR));
        let c = p.add_curve(auto::Owner::Channel(i).target("volume"), 0.6);
        p.curves[c].points[0].value = 0.0;
        let level = |song_mode, from: usize| {
            let out = render(song(&p), song_mode, 48000);
            out[from..from + 4800].iter().fold(0.0f32, |m, f| m.max(f[0].abs()))
        };
        assert!(level(true, 0) < 0.01, "starts silent");
        assert!(level(true, 85000) > 0.03, "fades in");
        assert!(level(false, 0) > 0.03, "patterns ignore the playlist");
    }

    #[test]
    fn audio_clips_play_in_place_and_untouched() {
        let mut p = Project::empty();
        for i in &mut p.inserts {
            i.volume = 1.0;
        }
        let clip = AudioClip { insert: 1, ..AudioClip::new(String::new(), String::new(), 0, PPQ, BAR) };
        p.audio.push(clip);
        let frames: Vec<_> = (0..60000).map(|i| [(i as f32 * 0.05).sin() * 0.3; 2]).collect();
        let s = Arc::new(Sample { rate: 48000.0, frames });
        let out = render(song(&p).with_audio(vec![Some(s.clone())]), true, 48000);
        // The limiter may delay the sound by a fixed amount, so find it first.
        let at = out.iter().position(|f| f[0].abs() > 1e-3).unwrap();
        assert!((24000..24600).contains(&at), "{at}");
        let lag = (0..600).find(|l| (out[24000 + l + 1000][0] - s.frames[1000][0]).abs() < 1e-4).unwrap();
        for i in (0..50000).step_by(77) {
            assert!((out[24000 + lag + i][0] - s.frames[i][0]).abs() < 2e-3, "{i}");
        }
        assert!(render(song(&p).with_audio(vec![Some(s)]), false, 48000).iter().all(|f| f[0].abs() < 1e-4));
    }

    #[test]
    fn timing_does_not_depend_on_buffer_size() {
        let run = |size: usize| {
            let (mut e, mut r, _m) = Engine::new(48000.0, song(&one_kick(3)), Arc::default());
            r.cmds.push(Cmd::Play).ok().unwrap();
            let mut all = vec![];
            while all.len() < 48000 * 5 {
                let mut b = vec![[0.0; 2]; size];
                e.process(&mut b);
                all.extend(b);
            }
            // Onset of each two-second loop pass.
            [0, 1].map(|n| onset(&all[n * 96000 + 16000..]).unwrap())
        };
        let a = run(64);
        for size in [1, 37, 128, 1000, 4096] {
            let b = run(size);
            for i in 0..2 {
                assert!(a[i].abs_diff(b[i]) <= 2, "{size}: {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn loop_plays_first_note_each_time() {
        let p = one_kick(0);
        let (mut e, mut r, _m) = Engine::new(48000.0, song(&p), Arc::default());
        r.cmds.push(Cmd::Play).ok().unwrap();
        let mut b = vec![[0.0; 2]; 48000 * 20 - 100];
        e.process(&mut b);
        assert_eq!(e.born, 10);
    }

    #[test]
    fn every_effect_stays_finite_and_below_clipping() {
        let mut p = Project::demo();
        for i in &mut p.inserts {
            i.volume = 1.25;
            for k in FxKind::ALL {
                i.add_effect(*k);
            }
            for (name, v) in
                [("low", 18.0), ("high", 18.0), ("mid", 18.0), ("makeup", 24.0), ("feedback", 0.95), ("size", 1.0)]
            {
                *i.effect(effect_with(name).unwrap()).effect.knob(name).unwrap().0 = v;
            }
        }
        let out = render(song(&p), true, 44100);
        assert!(out.iter().flatten().all(|s| s.is_finite() && s.abs() <= 1.0));
        assert!(out.iter().flatten().any(|s| s.abs() > 0.5));
    }

    #[test]
    fn demo_has_no_clipping_and_is_audible() {
        let out = render(song(&Project::demo()), true, 48000);
        let pk = out.iter().flatten().fold(0.0f32, |m, s| m.max(s.abs()));
        let rms = (out.iter().flatten().map(|s| s * s).sum::<f32>() / (out.len() * 2) as f32).sqrt();
        eprintln!("peak {pk} rms {rms}");
        assert!(pk > 0.2 && pk < 0.99 && rms > 0.03);
    }

    #[test]
    fn clips_repeat_and_truncate_patterns() {
        let mut p = one_kick(0);
        p.clips.push(Clip::new(0, 0, BAR, BAR + BAR / 2));
        let s = song(&p);
        let t: Vec<f64> = s.song.0.iter().map(|e| e.tick).collect();
        assert_eq!(t, [BAR as f64, 2.0 * BAR as f64]);
        assert_eq!(s.song.1, 3.0 * BAR as f64);
    }

    #[test]
    fn mute_and_solo() {
        let quiet = |p: &Project| render(song(p), false, 44100).iter().flatten().all(|s| s.abs() < 1e-6);
        let mut p = one_kick(0);
        assert!(!quiet(&p));
        p.channels[0].mute = true;
        assert!(quiet(&p));
        p.channels[0].mute = false;
        p.channels[1].solo = true;
        assert!(quiet(&p));
        p.channels[1].solo = false;
        p.inserts[2].solo = true;
        assert!(quiet(&p));
    }

    #[test]
    fn the_song_follows_its_tempo_curve() {
        // A kick on every bar while the tempo climbs from 60 to 180 over eight bars.
        let mut p = one_kick(0);
        if let Instrument::Drum(d) = &mut p.channels[0].instrument {
            d.decay = 0.05; // silent again before the next one
        }
        for i in &mut p.inserts {
            (i.volume, i.fx) = (1.0, vec![]);
        }
        p.clips = (0..8).map(|b| Clip::new(0, 0, b * BAR, BAR)).collect();
        let c = p.add_curve(Target::Tempo, 0.0);
        let h = |bpm: f32| (bpm - 20.0) / 380.0;
        (p.curves[c].points[0].value, p.curves[c].points[1].value) = (h(60.0), h(180.0));
        let out = render(song(&p), true, 48000);
        let tempo = Tempo::new(&p);
        let total = 32.0 * 60.0 * 3f64.ln() / 120.0;
        assert!((tempo.secs((8 * BAR) as f64) - total).abs() < 0.01);
        for bar in 0..8 {
            let at = (tempo.secs((bar * BAR) as f64) * 48000.0) as usize;
            let on = onset(&out[at.saturating_sub(2000)..]).unwrap() + at.saturating_sub(2000);
            assert!((0..40).contains(&(on as i64 - at as i64)), "bar {bar}: {on} instead of {at}");
        }
        // A recording keeps its own speed throughout, sample for sample.
        p.clips.clear();
        let tone = |i: usize| (i as f32 * 0.05).sin() * 0.4;
        let s = Sample { frames: (0..400_000).map(|i| [tone(i); 2]).collect(), rate: 48000.0 };
        let (path, name) = (String::new(), String::new());
        let (start, len) = (BAR, BAR * 7);
        p.audio.push(AudioClip::new(path, name, 1, start, len));
        let out = render(song(&p).with_audio(vec![Some(Arc::new(s))]), true, 48000);
        let at = (tempo.secs(BAR as f64) * 48000.0).ceil() as usize;
        for i in (200..390_000).step_by(997) {
            let d = out[at + i][0] - tone(i);
            assert!(d.abs() < 0.03, "{i}: {d}");
        }
    }
    #[test]
    fn tracks_line_up_when_plugins_are_late() {
        let mut p = Project::demo();
        p.channels.truncate(3);
        p.inserts[2].output = 3;
        let g = Graph::new(&p, &[0, 300, 100], &[50, 0, 1000, 200]);
        let waits = |i: usize| g.edges[i].iter().map(|e| e.wait).collect::<Vec<_>>();
        assert_eq!((g.channels.clone(), g.total, g.clips[3]), (vec![300, 0, 1200], 1550, 1300));
        assert_eq!((waits(1), waits(2), waits(3)), (vec![1200], vec![0], vec![0]));
        // A real kick, held back at each stage by a different line. The export starts where it should.
        let p = one_kick(0);
        let plain = onset(&render(song(&p), false, 48000)).unwrap();
        for (late, want) in [((700, 0), 700), ((0, 3000), 3000), ((500, 129), 629)] {
            let mut s = song(&p);
            let mut fx = [0; INSERTS];
            fx[INSERTS - 1] = late.1;
            let mut ch = vec![0; p.channels.len() + 1];
            ch[p.channels.len()] = late.0;
            s.graph = Graph::new(&p, &ch, &fx);
            assert_eq!(s.late(), want);
            assert_eq!(onset(&render(s, false, 48000)), Some(plain));
        }
    }
    #[test]
    fn a_big_song_keeps_all_its_notes() {
        let mut p = Project::empty();
        p.patterns[0].notes = vec![vec![]];
        p.channels.truncate(1);
        for i in 1..30 {
            p.add_channel(&format!("Synth {i}"), Instrument::Synth(Synth::default()));
            p.patterns[0].notes[i] = (0..8).map(|k| Note::new(0, BAR, 40 + k, 0.5)).collect();
        }
        p.clips.push(Clip::new(0, 0, 0, BAR));
        p.sanitize();
        assert_eq!(bench(song(&p), 48000, 512).1, 29 * 8);
    }
    #[test]
    fn live_note_sounds_until_released() {
        let mut p = Project::demo();
        p.patterns[0].notes.iter_mut().for_each(Vec::clear);
        let (mut e, mut r, _m) = Engine::new(48000.0, song(&p), Arc::default());
        let shared = e.shared.clone();
        let mut b = vec![[0.0; 2]; 48000];
        r.cmds.push(Cmd::NoteOn { channel: 4, key: 50, vel: 1.0 }).ok().unwrap();
        e.process(&mut b);
        assert_eq!(shared.voices.load(Relaxed), 1);
        r.cmds.push(Cmd::NoteOff { channel: 4, key: 50 }).ok().unwrap();
        e.process(&mut b);
        assert_eq!(shared.voices.load(Relaxed), 0);
    }

    #[test]
    fn samples_loop_and_slices_play_their_own_way() {
        // Four seconds in which the loudness tells which second of the file is heard.
        let file = |n: usize| Sample { rate: 48000.0, frames: (0..n).map(|i| [i as f32 / 480_000.0; 2]).collect() };
        let play = |key: u8, bpm: f32, x: Sample, s: Sampler| {
            let mut p = Project::empty();
            p.bpm = bpm;
            p.inserts.iter_mut().for_each(|i| i.volume = 1.0);
            let ch = p.add_channel("s", Instrument::Sampler(s));
            p.channels[ch].volume = 1.0;
            p.patterns[0].notes[ch].push(Note::new(0, BAR, key, 1.0));
            let mut v = vec![None; p.channels.len()];
            v[ch] = Some(Arc::new(x));
            let y = render(Song::compile(&p, v, 0), false, 48000);
            move |secs: f32| y[(secs * 48000.0) as usize][0] * 10.0
        };
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.02, "{a} is not {b}");
        // From second 1 to 3, then again and again from 2 to 3.
        let s = Sampler { one_shot: false, looped: true, start: 0.25, end: 0.75, loop_from: 0.5, ..Sampler::default() };
        let y = play(60, 60.0, file(192_000), s.clone());
        [(0.5, 1.5), (1.5, 2.5), (2.5, 2.5), (3.75, 2.75)].iter().for_each(|(t, v)| near(y(*t), *v));
        // Halfway through the blend it is halfway between the end and what comes before the loop.
        let y = play(60, 60.0, file(192_000), Sampler { loop_fade: 0.4, ..s.clone() });
        near(y(1.8), (2.8 + 1.8) / 2.0);
        near(y(2.1), 2.1);
        // Backwards from second 3 to 1, then again from 2 to 1.
        let y = play(60, 60.0, file(192_000), Sampler { reverse: true, ..s });
        [(0.5, 2.5), (1.5, 1.5), (2.5, 1.5), (3.25, 1.75)].iter().for_each(|(t, v)| near(y(*t), *v));

        let cut = Sampler { slices: vec![0.0, 1.0, 2.0], end: 0.75, ..Sampler::default() };
        let mut s = cut.clone();
        *s.pad_mut(1) = Pad { reverse: true, level: 0.5, ..Pad::default() };
        *s.pad_mut(2) = Pad { tune: 12.0, pan: 1.0, ..Pad::default() };
        let y = play(61, 60.0, file(192_000), s.clone());
        near(y(0.25), 1.75 / 2.0);
        near(y(1.05), 0.0);
        let y = play(62, 60.0, file(192_000), s);
        near(y(0.25), 0.0); // it is on the right
        // The last slice ends where the sampler does.
        let y = play(62, 60.0, file(192_000), cut.clone());
        near(y(0.9), 2.9);
        near(y(1.05), 0.0);
        // Stretched to half the tempo, the file is twice as long, and a slice still begins at the same sound.
        let y = play(61, 60.0, file(384_000), Sampler { file_bpm: 120.0, ..cut });
        near(y(0.5), 2.5);
        near(y(2.1), 0.0);
    }

    #[test]
    fn sampler_pitch_and_missing_file() {
        let mut p = Project::empty();
        let c = p.add_channel("S", Instrument::Sampler(Sampler { path: "x".into(), ..Sampler::default() }));
        p.patterns[0].notes[c].push(Note::new(0, STEP, 72, 1.0));
        let smp = Arc::new(Sample { rate: 48000.0, frames: vec![[0.5; 2]; 24000] });
        let mut v = vec![None; c + 1];
        v[c] = Some(smp);
        let out = render(Song::compile(&p, v, 0), false, 48000);
        let last = out.iter().rposition(|f| f[0].abs() > 0.01).unwrap();
        assert!(last.abs_diff(12000) < 5, "an octave up plays twice as fast: {last}");
        let out = render(song(&p), false, 48000);
        assert!(out.iter().flatten().all(|s| *s == 0.0));
    }

    #[test]
    fn hostile_project_is_made_safe() {
        let mut p = Project::demo();
        p.bpm = f32::NAN;
        p.channels[0].insert = 999;
        p.clips.push(Clip::new(50, 0, 0, 1));
        p.clips.push(Clip::new(0, 0, 0, 0));
        p.patterns[0].notes.truncate(1);
        p.patterns[1].steps = 0;
        p.inserts.truncate(2);
        p.sanitize();
        render(song(&p), true, 22050);
    }

    #[test]
    fn the_microphone_plays_through_an_insert() {
        let mut p = Project::empty();
        p.inserts[3].volume = 1.0;
        let (mut e, r, _m) = Engine::new(48000.0, song(&p), Arc::default());
        e.shared.mic_rate.store(44100, Relaxed);
        e.shared.mic_insert.store(3, Relaxed);
        let (mut heard, mut fed) = (vec![], 0.0f64);
        let mut b = vec![[0.0; 2]; 512];
        // The microphone's clock runs a little fast, as another device's would.
        let step = std::f64::consts::TAU * 440.0 / 44100.0;
        for i in 0..2000 {
            let due = ((i + 1) as f64 * 512.0 * 44120.0 / 48000.0) as usize;
            let mut to = r.mic.lock().unwrap();
            while (fed as usize) < due {
                let v = (fed * step).sin() as f32 * 0.3;
                to.push([v; 2]).unwrap();
                fed += 1.0;
            }
            drop(to);
            b.fill([0.0; 2]);
            e.process(&mut b);
            heard.extend(b.iter().map(|f| f[0]));
        }
        let tail = &heard[48000..];
        let turns = tail.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32;
        let secs = tail.len() as f32 / 48000.0;
        assert!((turns / secs - 440.0).abs() < 1.5, "{}", turns / secs);
        let jump = tail.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(jump < 0.02, "a click: {jump}");
    }

    /// Notes for one synth channel, rendered.
    fn synth(notes: Vec<Note>, change: impl FnOnce(&mut Project)) -> Vec<[f32; 2]> {
        let mut p = Project::empty();
        p.channels.truncate(1);
        p.patterns[0].notes.truncate(1);
        let sine =
            Synth { wave_a: Wave::Sine, mix: 0.0, attack: 0.002, release: 0.01, sustain: 1.0, ..Synth::default() };
        p.channels[0].instrument = Instrument::Synth(Synth { cutoff: 18000.0, env_amount: 0.0, ..sine });
        p.patterns[0].notes[0] = notes;
        change(&mut p);
        p.sanitize();
        render(song(&p), false, 48000)
    }
    fn pitch(b: &[[f32; 2]]) -> f32 {
        let n = b.windows(2).filter(|w| w[0][0] <= 0.0 && w[1][0] > 0.0).count();
        n as f32 * 48000.0 / b.len() as f32
    }

    #[test]
    fn slides_bend_the_note_that_sounds() {
        let slide = Note { slide: true, ..Note::new(PPQ, PPQ, 69, 0.8) };
        let b = synth(vec![Note::new(0, PPQ * 4, 57, 0.8), slide], |_| {});
        let beat = 24000;
        assert!((pitch(&b[2000..beat - 500]) - 220.0).abs() < 5.0);
        let mid = pitch(&b[beat + beat / 3..beat + beat * 2 / 3]);
        assert!((260.0..380.0).contains(&mid), "{mid}");
        assert!((pitch(&b[beat * 2 + 500..beat * 4 - 1000]) - 440.0).abs() < 5.0);
        // A slide with nothing to bend is silent.
        let b = synth(vec![slide], |_| {});
        assert!(b.iter().all(|f| f[0].abs() < 1e-4));
    }

    #[test]
    fn the_wheel_bends_what_sounds_on_its_channel() {
        let sine = Synth { wave_a: Wave::Sine, mix: 0.0, sustain: 1.0, cutoff: 18000.0, env_amount: 0.0, ..Synth::default() };
        for ins in [Instrument::Synth(sine), Instrument::SuperSynth(Box::default())] {
            let name = format!("{ins:?}").chars().take(12).collect::<String>();
            let mut p = Project::empty();
            let c = p.add_channel("S", ins);
            let (mut e, _remote, mut midi) = Engine::new(48000.0, song(&p), Arc::default());
            let mut hear = |cmd: Option<Cmd>, n: usize| {
                cmd.into_iter().for_each(|c| drop(midi.push(c)));
                let mut out = vec![[0.0f32; 2]; n];
                e.process(&mut out);
                pitch(&out[n - 24000..]) as f32
            };
            let flat = hear(Some(Cmd::NoteOn { channel: c, key: 57, vel: 0.8 }), 30000);
            let up = hear(Some(Cmd::Bend { channel: c, by: 2.0 }), 26000);
            assert!((12.0 * (up / flat).log2() - 2.0).abs() < 0.1, "{name}: {flat} {up}");
            let back = hear(Some(Cmd::Bend { channel: c, by: 0.0 }), 26000);
            assert!((12.0 * (back / flat).log2()).abs() < 0.1, "{name}: {flat} {back}");
            let other = hear(Some(Cmd::Bend { channel: c + 1, by: 2.0 }), 26000);
            assert!((12.0 * (other / flat).log2()).abs() < 0.1, "{name}: {flat} {other}");
        }
    }

    #[test]
    fn mono_channels_and_cut_groups_silence_each_other() {
        let two = || vec![Note::new(0, PPQ * 4, 57, 0.8), Note::new(PPQ, PPQ, 69, 0.8)];
        let b = synth(two(), |p| p.channels[0].mono = true);
        assert!((pitch(&b[26000..46000]) - 440.0).abs() < 5.0, "{}", pitch(&b[26000..46000]));
        assert!(b[50000..].iter().all(|f| f[0].abs() < 1e-3), "the first note must not come back");
        let b = synth(vec![Note::new(0, PPQ * 4, 57, 0.8)], |p| {
            let i = p.add_channel("Hat", Instrument::Drum(Drum::new(DrumKind::Hat)));
            p.channels[0].cut = 1;
            p.channels[i].cut = 1;
            p.channels[i].volume = 0.0;
            p.patterns[0].notes[i] = vec![Note::new(PPQ, STEP, 60, 0.8)];
        });
        assert!(b[20000][0].abs() + b[20050][0].abs() > 0.01);
        assert!(b[25000..].iter().all(|f| f[0].abs() < 1e-3));
    }

    #[test]
    fn groups_sends_and_ducking() {
        let note = || vec![Note::new(0, PPQ * 4, 57, 0.8)];
        let level = |b: &[[f32; 2]]| (b.iter().map(|f| f[0] * f[0]).sum::<f32>() / b.len() as f32).sqrt();
        let at = |b: &[[f32; 2]]| level(&b[10000..40000]);
        let plain = at(&synth(note(), |_| {}));
        let grouped = at(&synth(note(), |p| {
            p.inserts[1].output = 5;
            p.inserts[5].volume = 0.4; // a quarter of the gain at 0.8
        }));
        let sent = at(&synth(note(), |p| {
            p.inserts[1].sends.push(Feed { to: 5, amount: 1.0 });
            p.inserts[5].volume = 1.0;
        }));
        assert!((grouped / plain - 0.16).abs() < 0.02, "{}", grouped / plain);
        assert!((sent / plain - 2.0).abs() < 0.1, "{}", sent / plain);
        let kick = |p: &mut Project, on: bool| {
            let i = p.add_channel("Kick", Instrument::Drum(Drum::new(DrumKind::Kick)));
            p.channels[i].insert = 2;
            p.inserts[2].volume = 0.0;
            p.patterns[0].notes[i] = vec![Note::new(PPQ, STEP, 60, 1.0)];
            let d = DuckFx { duck_from: 2, duck: 1.0, ..DuckFx::default() };
            p.inserts[1].fx = vec![Slot { id: 1, on, effect: Effect::Duck(d) }];
        };
        let b = synth(note(), |p| kick(p, true));
        let ducked = level(&b[24500..26000]) / level(&b[10000..20000]);
        assert!(ducked < 0.4, "{ducked}");
        assert!((level(&b[80000..90000]) / level(&b[10000..20000]) - 1.0).abs() < 0.1);
    }

    #[test]
    fn voice_follows_the_notes_of_a_muted_channel_and_speaks_with_a_muted_insert() {
        let tone = || Instrument::Synth(Synth { attack: 0.005, sustain: 1.0, ..Synth::default() });
        let mut p = Project::empty();
        p.channels.clear();
        p.patterns[0].notes.clear();
        for (i, (key, start)) in [(48, 0), (52, PPQ), (43, 0)].into_iter().enumerate() {
            p.add_channel(["Voice", "Notes", "Speaker"][i], tone());
            p.channels[i].insert = i + 1;
            p.patterns[0].notes[i] = vec![Note::new(start, PPQ * 4 - start, key, 1.0)];
        }
        (p.channels[1].mute, p.inserts[3].mute, p.inserts[1].volume, p.inserts[0].fx) = (true, true, 0.3, vec![]);
        let mut hear = |v: serde_json::Value, at: usize| {
            let mut e = Effect::new(FxKind::Voice);
            e.turn(v.as_object().unwrap()).unwrap();
            p.inserts[1].fx = vec![Slot { id: 1, on: true, effect: e }];
            let b = render(song(&p), false, 48000);
            let mut d = crate::dsp::voice::Dull::default();
            let low: Vec<f32> = b[..at].iter().map(|v| d.run(v[0], 48000.0)).collect();
            69.0 + 12.0 * (48000.0 / crate::dsp::voice::wave_length(&low[at - 1312..], 640, 48000.0).0 / 440.0).log2()
        };
        let beat = (60.0 / Project::empty().bpm * 48000.0) as usize;
        let notes = serde_json::json!({"tune.on": true, "tune.by": "Notes", "tune.speed": 0, "notes.from": 1});
        for (at, key) in [(beat - 1000, 48.0), (beat * 2, 52.0)] {
            let got = hear(notes.clone(), at);
            assert!((got - key).abs() < 0.05, "{got} instead of {key}");
        }
        let got = hear(serde_json::json!({"robot.on": true, "robot.carrier": "Track", "robot.track": 3}), beat * 2);
        // Its second wave is an octave up and slightly out of tune.
        assert!((got - 43.0).rem_euclid(12.0) < 0.1, "{got}");
        // The number goes along when a channel in front of it is removed.
        p.inserts[1].fx[0].effect.turn(notes.as_object().unwrap()).unwrap();
        p.remove_channel(0);
        assert!(matches!(&p.inserts[1].fx[0].effect, Effect::Voice(v) if v.from == Some(0)));
    }

    #[test]
    fn separate_tracks_add_up_to_the_song() {
        let mut p = Project::demo();
        p.inserts[0].volume = 0.3; // well below where the limiter starts
        let r = render_part(song(&p), false, 48000, None, true);
        assert!(r.master.iter().any(|f| f[0].abs() > 0.01));
        for i in (0..r.master.len()).step_by(97) {
            let sum: f32 = r.taps.inserts[1..].iter().map(|t| t[i][0]).sum();
            let whole = r.master[i][0];
            // The master fader comes after them.
            let gain = pan_gain(p.inserts[0].volume, 0.0)[0];
            assert!((sum * gain - whole).abs() < 1e-3, "{i}: {sum} {whole}");
        }
    }

    #[test]
    fn cut_clips_and_muted_tracks() {
        let mut p = Project::empty();
        p.patterns[0].notes[0] = (0..4).map(|b| Note::new(b * PPQ, STEP, 60 + b as u8, 1.0)).collect();
        let whole = Clip::new(0, 0, 0, BAR * 2);
        p.clips = vec![whole];
        let see = |p: &Project| song(p).song.0.iter().map(|e| (e.tick as u32, e.key)).collect::<Vec<_>>();
        let before = see(&p);
        assert_eq!(before.len(), 8);
        // The same thing in two pieces, cut in the middle of the first bar.
        let at = PPQ * 2;
        p.clips = vec![Clip { len: at, ..whole }, Clip { start: at, len: BAR * 2 - at, offset: at, ..whole }];
        assert_eq!(see(&p), before);
        p.lane_mut(0).mute = true;
        assert!(see(&p).is_empty());
    }

    /// A one-insert song that plays `s` from its first bar on, and what comes out.
    fn through(s: Vec<[f32; 2]>, change: impl FnOnce(&mut Project)) -> Vec<[f32; 2]> {
        let mut p = Project::empty();
        let len = (s.len() as u32 / 250 + BAR).max(BAR);
        p.inserts.iter_mut().for_each(|i| i.volume = 1.0);
        p.audio.push(AudioClip { insert: 1, ..AudioClip::new(String::new(), String::new(), 0, 0, len) });
        change(&mut p);
        p.sanitize();
        let made = Sample { rate: 48000.0, frames: s };
        let c = &p.audio[0];
        let made = if c.is_made() { crate::stretch::Plan::new(c, &Tempo::new(&p)).run(&made) } else { made };
        render(song(&p).with_audio(vec![Some(Arc::new(made))]), true, 48000)
    }
    fn tone(hz: f32, amp: f32, secs: f32) -> Vec<[f32; 2]> {
        let wave = |i: usize| (i as f32 * std::f32::consts::TAU * hz / 48000.0).sin() * amp;
        (0..(secs * 48000.0) as usize).map(|i| [wave(i); 2]).collect()
    }
    fn rms(b: &[[f32; 2]], c: usize) -> f32 {
        (b.iter().map(|f| f[c] * f[c]).sum::<f32>() / b.len().max(1) as f32).sqrt()
    }
    fn top(b: &[[f32; 2]]) -> f32 {
        b.iter().flatten().fold(0.0, |m, v| m.max(v.abs()))
    }
    fn set(p: &mut Project, name: &str, v: f32) {
        let s = p.inserts[1].effect(effect_with(name).unwrap());
        s.on = true;
        *s.effect.knob(name).unwrap().0 = v;
    }
    const MID: std::ops::Range<usize> = 24000..48000;

    #[test]
    fn the_limiter_holds_its_ceiling_and_keeps_the_rest_in_time() {
        // Loud single peaks in a quiet tone are what gets past a limiter that reacts late.
        let mut x = tone(200.0, 0.1, 1.5);
        for i in (5000..70000).step_by(7001) {
            x[i] = [0.9, -0.9];
        }
        let y = through(x.clone(), |p| {
            set(p, "limiter_gain", 6.0);
            set(p, "limiter_ceiling", -6.0);
        });
        assert!(top(&y) <= db(-6.0) + 1e-4 && top(&y) > db(-6.0) * 0.97, "{}", top(&y));
        // Between the peaks it only makes things louder, and rendering takes the delay out again.
        for i in [4000, 11500] {
            assert!((y[i][0] - x[i][0] * db(6.0)).abs() < 0.02, "{i}: {} {}", y[i][0], x[i][0]);
        }
        // Another insert waits for it, so the two cancel out.
        let y = through(tone(200.0, 0.2, 1.5), |p| {
            set(p, "limiter_ceiling", 0.0);
            p.inserts[1].sends.push(Feed { to: 2, amount: 1.0 });
            p.inserts[2].fx = vec![];
        });
        assert!((rms(&y[MID], 0) - 0.4 / 2f32.sqrt()).abs() < 0.002);
    }

    #[test]
    fn the_new_effects_do_what_they_say() {
        let x = |hz| tone(hz, 0.5, 1.5);
        let level = |hz, change: &dyn Fn(&mut Project)| 20.0 * (rms(&through(x(hz), change)[MID], 0) / 0.35355).log10();
        // Splitting into bands and adding them up again changes nothing.
        for hz in [60.0, 150.0, 700.0, 3000.0, 9000.0] {
            let v = level(hz, &|p| {
                for n in ["multi_low_ratio", "multi_mid_ratio", "multi_high_ratio"] {
                    set(p, n, 1.0);
                }
            });
            assert!(v.abs() < 0.1, "{hz} Hz: {v} dB");
        }
        // Bass over its threshold comes down, the middle stays.
        let squash = |p: &mut Project| {
            set(p, "multi_low_threshold", -30.0);
            set(p, "multi_low_ratio", 20.0);
            set(p, "multi_mid_ratio", 1.0);
        };
        assert!(level(50.0, &squash) < -18.0 && level(700.0, &squash).abs() < 0.3);
        // A band of the EQ, against the curve that is drawn.
        let bell = |p: &mut Project| {
            set(p, "band4_freq", 1000.0);
            set(p, "band4_gain", 9.0);
            set(p, "band4_q", 2.0);
        };
        let b = EqBand { kind: Band::Bell, freq: 1000.0, gain: 9.0, q: 2.0 };
        for hz in [300.0, 800.0, 1000.0, 4000.0] {
            // Quieter, so the safety limiter stays out of it.
            let v = level(hz, &|p| {
                bell(p);
                p.audio[0].volume = 0.5;
            }) + 12.04;
            assert!((v - band_db(&b, hz)).abs() < 0.2, "{hz}: {v} {}", band_db(&b, hz));
        }
        let cut = |p: &mut Project| {
            if let Effect::Bands(b) = &mut p.inserts[1].add_effect(FxKind::Bands).effect {
                (b.band1, b.band1_freq) = (Band::LowCut, 1000.0);
            }
        };
        assert!(level(100.0, &cut) < -35.0 && level(9000.0, &cut).abs() < 0.5);
        // The clipper leaves quiet sound alone and holds loud sound.
        let clip = |v| {
            move |p: &mut Project| {
                set(p, "clipper_ceiling", -6.0);
                set(p, "clipper_soft", 0.3);
                p.audio[0].volume = v;
            }
        };
        assert!(top(&through(x(200.0), clip(1.0))) <= db(-6.0) + 1e-5);
        assert!((top(&through(x(200.0), clip(0.5))) - 0.125).abs() < 1e-3);
        // The shaper works on the start of a hit and on its tail apart.
        let hits: Vec<_> = tone(300.0, 0.3, 1.5)
            .iter()
            .enumerate()
            .map(|(i, f)| f.map(|v| v * (-((i % 24000) as f32) / 4000.0).exp()))
            .collect();
        let part = |b: &[[f32; 2]], r: std::ops::Range<usize>| rms(&b[r.start + 24000..r.end + 24000], 0);
        let (start, tail) = (0..300, 8000..14000);
        for (name, v, a, z) in [
            ("shaper_attack", 1.0, 1.5..5.0, 0.8..1.25),
            ("shaper_attack", -1.0, 0.1..0.75, 0.8..1.25),
            ("shaper_sustain", 1.0, 0.8..1.4, 1.5..6.0),
            ("shaper_sustain", -1.0, 0.7..1.1, 0.1..0.7),
        ] {
            let y = through(hits.clone(), |p| set(p, name, v));
            let r = [start.clone(), tail.clone()].map(|r| part(&y, r.clone()) / part(&hits, r));
            assert!(a.contains(&r[0]) && z.contains(&r[1]), "{name} {v}: {r:?}");
        }
    }

    #[test]
    fn effects_run_in_order_as_often_as_wanted() {
        let two = |p: &mut Project, first: FxKind, second: FxKind| {
            for k in [first, second] {
                match &mut p.inserts[1].add_effect(k).effect {
                    Effect::Drive(d) => d.drive = 30.0,
                    Effect::Filter(f) => f.filter_freq = 300.0,
                    _ => {}
                }
            }
        };
        // A filter after the distortion takes its overtones away; one before it does not.
        let bright = |b: &[[f32; 2]]| b[MID].windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max) / top(b);
        let a = bright(&through(tone(200.0, 0.5, 1.5), |p| two(p, FxKind::Drive, FxKind::Filter)));
        let b = bright(&through(tone(200.0, 0.5, 1.5), |p| two(p, FxKind::Filter, FxKind::Drive)));
        assert!(b > a * 2.0, "{a} {b}");
        let one = through(tone(1000.0, 0.5, 1.5), |p| set(p, "filter_freq", 300.0));
        let both = through(tone(1000.0, 0.5, 1.5), |p| two(p, FxKind::Filter, FxKind::Filter));
        let (one, both) = (rms(&one[MID], 0) / 0.35355, rms(&both[MID], 0) / 0.35355);
        assert!((both / (one * one) - 1.0).abs() < 0.05, "{one} {both}");
    }

    #[test]
    fn an_edit_does_not_cut_off_echoes() {
        let mut p = one_kick(0);
        let mix = |p: &mut Project| p.inserts[1].effect(FxKind::Delay).id;
        p.inserts[1].add_effect(FxKind::Drive);
        p.inserts[1].add_effect(FxKind::Delay);
        let id = mix(&mut p);
        let (mut e, mut r, _m) = Engine::new(48000.0, song(&p), Arc::default());
        r.cmds.push(Cmd::Play).ok().unwrap();
        let mut b = vec![[0.0; 2]; 9000];
        e.process(&mut b);
        // The drive goes away and another effect comes in front.
        p.inserts[1].fx.remove(0);
        p.inserts[1].fx.insert(0, Slot { id: 9, on: true, effect: Effect::new(FxKind::Chorus) });
        assert_eq!(mix(&mut p), id);
        let mut s = song(&p);
        s.prepare(48000.0);
        r.cmds.push(Cmd::Song(Box::new(s))).ok().unwrap();
        // The echo of a kick from before the edit, three steps later.
        let mut b = vec![[0.0; 2]; 14000];
        e.process(&mut b);
        assert!(top(&b[9500..]) > 0.03, "{}", top(&b[9500..]));
        assert_eq!(r.trash.pop().unwrap().fx.iter().flatten().count(), 2);
    }

    #[test]
    fn older_songs_keep_their_effects() {
        let old = r#"{"name":"Lead","volume":0.8,"pan":0.0,"mute":false,"solo":false,"fx":{
            "order":["Reverb","Filter","Crush","Drive","Eq","Comp","Chorus","Phaser","Tremolo","Delay","Width","Duck"],
            "filter_on":true,"filter":"High","filter_freq":300.0,"reverb_on":true,"reverb_mix":0.4,"duck_from":3,"delay_mix":0.25}}"#;
        let mut p = Project::demo();
        p.inserts[5] = serde_json::from_str(old).unwrap();
        let fx = &p.inserts[5].fx;
        assert_eq!(
            fx.iter().map(|s| (s.effect.kind(), s.on)).collect::<Vec<_>>(),
            [(FxKind::Reverb, true), (FxKind::Filter, true), (FxKind::Duck, false)]
        );
        let Effect::Filter(f) = &fx[1].effect else { panic!() };
        assert_eq!((f.filter, f.filter_freq), (Filter::High, 300.0));
        // Curves on their settings follow, even on an effect that was never switched on.
        p.add_curve(auto::Owner::Insert(5).target("reverb_mix"), 0.5);
        p.add_curve(auto::Owner::Insert(5).target("chorus_mix"), 0.5);
        p.sanitize();
        assert_eq!(p.curves.len(), 2);
        assert_eq!(p.curves[0].target, auto::Owner::Effect(5, 1).target("reverb_mix"));
        p.inserts[5].fx.swap(0, 1);
        assert_eq!(p.target_name(&p.curves[0].target), "Lead (mixer): Reverb, reverb mix");
        // What is saved now opens the same.
        let again: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(again, p);
        p.inserts[5].fx.retain(|s| s.effect.kind() != FxKind::Reverb);
        p.sanitize();
        assert_eq!(p.curves.len(), 1);
    }

    #[test]
    fn notes_have_their_own_pan_tuning_filter_and_release() {
        let with = |feel: Feel| {
            let n = Note { feel, ..Note::new(0, PPQ * 2, 69, 0.8) };
            synth(vec![n], |p| {
                if let Instrument::Synth(s) = &mut p.channels[0].instrument {
                    (s.release, s.sustain, s.cutoff) = (0.3, 1.0, 6000.0);
                }
            })
        };
        let plain = with(Feel::default());
        let part = |b: &[[f32; 2]], c| rms(&b[12000..40000], c);
        let left = with(Feel { pan: -0.8, ..Feel::default() });
        assert!((part(&left, 1) / part(&left, 0) - 0.2).abs() < 0.01);
        let sharp = pitch(&with(Feel { fine: 50.0, ..Feel::default() })[12000..40000]);
        assert!((sharp / pitch(&plain[12000..40000]) - 2f32.powf(0.5 / 12.0)).abs() < 0.004, "{sharp}");
        let dark = with(Feel { filter: -0.8, ..Feel::default() });
        let thin = with(Feel { filter: 0.7, ..Feel::default() });
        let r = (part(&dark, 0) / part(&plain, 0), part(&thin, 0) / part(&plain, 0));
        assert!(r.0 < 0.6 && r.1 < 0.6, "{r:?}");
        let tail = |b: &[[f32; 2]]| rms(&b[50000..54000], 0);
        let (short, long) =
            (with(Feel { release: 0.2, ..Feel::default() }), with(Feel { release: 4.0, ..Feel::default() }));
        assert!(tail(&short) < tail(&plain) * 0.5 && tail(&long) > tail(&plain) * 1.3);
        // The note plays the same until it is let go.
        assert_eq!(short[30000], plain[30000]);
    }

    #[test]
    fn audio_clips_bend_turn_and_fade() {
        let hz = |b: &[[f32; 2]]| pitch(&b[MID]);
        for (semis, tape) in [(7.0, false), (-5.0, false), (7.0, true)] {
            let y = through(tone(440.0, 0.5, 3.0), |p| (p.audio[0].pitch, p.audio[0].tape) = (semis, tape));
            let want = 440.0 * 2f32.powf(semis / 12.0);
            assert!((hz(&y) / want - 1.0).abs() < 0.005, "{semis} {tape}: {} not {want}", hz(&y));
        }
        // Raised an octave it lasts as long as before; on tape only half as long.
        let ends = |tape| {
            let y = through(tone(440.0, 0.5, 1.0), |p| (p.audio[0].pitch, p.audio[0].tape) = (12.0, tape));
            y.iter().rposition(|f| f[0].abs() > 0.01).unwrap() as f32 / 48000.0
        };
        assert!((ends(false) - 1.0).abs() < 0.03 && (ends(true) - 0.5).abs() < 0.01, "{} {}", ends(false), ends(true));
        // A file that gets louder gets quieter when it plays backwards.
        let ramp: Vec<_> = (0..48000).map(|i| [i as f32 / 96000.0; 2]).collect();
        let y = through(ramp.clone(), |p| p.audio[0].reverse = true);
        assert!((y[1000][0] - ramp[47000][0]).abs() < 1e-3 && (y[40000][0] - ramp[8000][0]).abs() < 1e-3);
        // The same when its sound has to be made first.
        let louder: Vec<_> =
            tone(500.0, 0.5, 1.0).iter().enumerate().map(|(i, f)| f.map(|v| v * i as f32 / 48000.0)).collect();
        let y = through(louder, |p| (p.audio[0].reverse, p.audio[0].pitch) = (true, 3.0));
        assert!(rms(&y[2000..8000], 0) > rms(&y[38000..44000], 0) * 4.0);
        // Fades, and the part of the file that plays stays the same when a clip is turned.
        let y = through(vec![[0.5; 2]; 96000], |p| {
            let c = &mut p.audio[0];
            (c.len, c.fade_in, c.fade_out) = (BAR, 0.5, 1.0);
        });
        let half = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
        assert!(
            (y[12000][0] - half).abs() < 1e-3 && (y[30000][0] - 0.5).abs() < 1e-3 && (y[72000][0] - half).abs() < 1e-3
        );
        let mut c = AudioClip { offset: 1.0, ..AudioClip::new(String::new(), String::new(), 0, 0, BAR) };
        c.turn(10.0, &Tempo::flat(120.0));
        assert!(c.reverse && c.offset == 7.0);
    }

    #[test]
    fn samples_follow_their_envelopes_and_wobbles() {
        let play = |change: &dyn Fn(&mut Sampler)| {
            let mut s = Sampler { one_shot: false, ..Sampler::default() };
            change(&mut s);
            let mut p = Project::empty();
            p.inserts.iter_mut().for_each(|i| i.volume = 1.0);
            let ch = p.add_channel("s", Instrument::Sampler(s));
            p.channels[ch].volume = 1.0;
            p.patterns[0].notes[ch].push(Note::new(0, PPQ * 2, STEP_KEY, 1.0));
            let mut v = vec![None; p.channels.len()];
            v[ch] = Some(Arc::new(Sample { rate: 48000.0, frames: tone(1000.0, 0.5, 4.0) }));
            render(Song::compile(&p, v, 0), false, 48000)
        };
        let at = |b: &[[f32; 2]], secs: f32, c| {
            let i = (secs * 48000.0) as usize;
            rms(&b[i..i + 960], c) / 0.35355
        };
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.03, "{a} is not {b}");
        let y = play(&|s| (s.delay, s.attack, s.hold, s.decay, s.sustain, s.release) = (0.1, 0.2, 0.2, 0.2, 0.25, 0.3));
        for (t, v) in [(0.05, 0.0), (0.19, 0.5), (0.4, 1.0), (0.9, 0.25), (1.6, 0.0)] {
            near(at(&y, t, 0), v);
        }
        // Silence first, then the file from its start.
        assert!(top(&y[..4700]) == 0.0);
        let y = play(&|s| (s.pan_env, s.pan_decay) = (1.0, 0.2));
        assert!(at(&y, 0.0, 0) < 0.35 && at(&y, 0.6, 0) > 0.95 && at(&y, 0.01, 1) > 0.95);
        let y = play(&|s| (s.pitch_env, s.pitch_sustain) = (12.0, 1.0));
        near(pitch(&y[12000..36000]) / 2000.0, 1.0);
        let y = play(&|s| (s.filter_on, s.cutoff, s.cut_env, s.cut_decay) = (true, 200.0, 6.0, 0.2));
        assert!(at(&y, 0.0, 0) > 0.8 && at(&y, 0.8, 0) < 0.1);
        let y = play(&|s| (s.vol_lfo, s.vol_lfo_rate, s.vol_lfo_wave) = (1.0, 2.0, Wave::Square));
        near(at(&y, 0.1, 0), 1.0);
        near(at(&y, 0.35, 0), 0.0);
        // In steps: up for one step, down for the next.
        let y = play(&|s| (s.pan_lfo, s.pan_lfo_rate, s.pan_lfo_wave, s.lfo_sync) = (1.0, 2.0, Wave::Square, true));
        near(at(&y, 0.05, 0), 0.0);
        near(at(&y, 0.17, 0), 1.0);
        // Left as they are, they change nothing.
        let y = play(&|_| {});
        assert!((y[20000][0] - tone(1000.0, 0.5, 1.0)[20000][0]).abs() < 1e-4);
    }

    /// Every large instrument with every large effect inside it, and the same effects in the mixer, all in one song.
    #[test]
    fn all_large_plugins_play_together() {
        let mut p = Project::empty();
        p.channels.clear();
        p.patterns[0].notes.clear();
        let large: Vec<FxKind> = FxKind::ALL.iter().copied().filter(|k| k.large()).collect();
        let wet = |k: FxKind| {
            let mut e = Effect::new(k);
            match &mut e {
                Effect::EchoRoom(x) => x.sound.whole.dry = -60.0,
                Effect::Stereo(x) => *x.knob("level").unwrap().0 = -12.0,
                _ => {}
            }
            e
        };
        for (i, name) in ["Bass: held low", "Synth: leads", "Drum kits in one", "Played: guitars", "Sampler: pads and textures"].iter().enumerate() {
            let preset = crate::presets::all().iter().find(|q| q.group == *name).unwrap_or_else(|| panic!("{name}"));
            let mut c = Project::empty().channels[0].clone();
            (c.name, c.insert) = (name.to_string(), i + 1);
            preset.put_on(&mut c);
            c.instrument.chains(|fx| *fx = large.iter().enumerate().map(|(n, k)| Slot { id: n as u32 + 1, on: true, effect: wet(*k) }).collect());
            let mut chain = 0;
            c.instrument.chains(|fx| chain = chain.max(fx.len()));
            assert_eq!(chain, large.len(), "{name}");
            p.channels.push(c);
            let key = [36, 60, 36, 52, 60][i];
            p.patterns[0].notes.push((0..4).map(|n| Note::new(n * 4 * STEP, 3 * STEP, key, 0.9)).collect());
            p.inserts[i + 1].fx = large.iter().enumerate().map(|(n, k)| Slot { id: n as u32 + 1, on: true, effect: Effect::new(*k) }).collect();
        }
        p.sanitize();
        let back: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        for (a, b) in back.channels.iter().zip(&p.channels) {
            assert!(a.instrument == b.instrument, "{} is not saved whole", a.name);
        }
        let play = |p: &Project| render(song(p), false, 48000);
        let y = play(&back);
        assert!(y.iter().flatten().all(|v| v.is_finite()) && top(&y) <= 1.01, "{}", top(&y));
        // Each is heard on its own, also through a room inside it, which has to be made ready before it plays.
        for i in 0..5 {
            let mut q = back.clone();
            q.channels.iter_mut().enumerate().for_each(|(n, c)| c.mute = n != i);
            q.inserts[i + 1].fx.clear();
            let all = play(&q);
            assert!(rms(&all, 0) > 1e-3, "{i} is silent: {}", rms(&all, 0));
            q.channels[i].instrument.chains(|fx| fx.retain(|s| s.effect.kind() == FxKind::EchoRoom));
            assert!(rms(&play(&q), 0) > 1e-4, "{i} has no room");
        }
    }
}
