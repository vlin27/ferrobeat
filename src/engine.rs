//! The real-time engine. `process` runs on the audio thread, so it must never
//! allocate, free, lock or do I/O. The UI sends it whole immutable songs over a
//! lock-free ring, and the engine sends old ones back to be freed elsewhere.

use crate::auto::{self, Curve, Target, Tempo};
use crate::dsp::*;
use crate::model::*;
use crate::plugins::{Moment, Node, Nodes};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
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
}

/// A project flattened into sorted events for the audio thread.
pub struct Song {
    pub project: Project,
    pub samples: Vec<Option<Arc<Sample>>>,
    pub pattern: (Vec<Event>, f64),
    pub song: (Vec<Event>, f64),
    /// The loaded plugin of each channel, and of each insert's slots that are switched on.
    nodes: Vec<Option<Arc<Node>>>,
    fx_nodes: Vec<Vec<Arc<Node>>>,
    autos: Vec<Auto>,
    /// The sound of each audio clip.
    audio: Vec<Option<Arc<Sample>>>,
    graph: Graph,
    /// For playing a pattern, and for playing the song.
    tempo: [Tempo; 2],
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
    /// Takes how late each channel's instrument and each insert's effects are.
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
            if ins.fx.duck_on && !above(&before, ins.fx.duck_from, i) {
                before[i].push(ins.fx.duck_from);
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
        let fx = |i: usize| inserts.get(i).copied().unwrap_or(0);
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
            if let Instrument::Held(s) = &c.instrument {
                s.body.prepare();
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
        Song {
            samples,
            autos,
            audio: vec![None; project.audio.len()],
            tempo: [Tempo::flat(project.bpm), Tempo::new(project)],
            graph: Graph::new(project, &[], &[]),
            nodes: vec![None; project.channels.len()],
            fx_nodes: vec![vec![]; project.inserts.len()],
            pattern: (pe, plen as f64),
            song: (se, project.song_len() as f64),
            project: project.clone(),
        }
    }

    /// Gives each audio clip its sound, in the order of the project's list.
    pub fn with_audio(mut self, list: Vec<Option<Arc<Sample>>>) -> Song {
        self.audio = list;
        self.audio.resize(self.project.audio.len(), None);
        self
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
    /// When the first sound after the last Play reaches the speakers, on the clock of `record::clock`.
    pub started: AtomicU64,
    /// The sample rate of an input to play through the mixer, or zero, and the insert it goes to.
    pub mic_rate: AtomicU32,
    pub mic_insert: AtomicUsize,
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
            started: Default::default(),
            mic_rate: Default::default(),
            mic_insert: Default::default(),
        }
    }
}
impl Shared {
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
    fx: Vec<FxState>,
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
}

/// While this lives, the processor rounds vanishingly small numbers to zero. Working on them exactly
/// is up to a hundred times slower, and plugins expect the host to see to it.
struct FlushTiny(u32);
impl FlushTiny {
    fn on() -> Self {
        let mut old = 0u32;
        #[cfg(target_arch = "x86_64")]
        // SAFETY: only the rounding bits of this thread's MXCSR change, and drop puts them back.
        unsafe {
            std::arch::asm!("stmxcsr [{}]", in(reg) &mut old, options(nostack));
            std::arch::asm!("ldmxcsr [{}]", in(reg) &(old | 0x8040), options(nostack));
        }
        #[cfg(not(target_arch = "x86_64"))]
        let _ = &mut old;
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
    }
}

fn pan_gain(vol: f32, pan: f32) -> [f32; 2] {
    // Squared fader for a natural taper; balance law keeps the centre at full level.
    let v = vol * vol;
    [v * (1.0 - pan.max(0.0)), v * (1.0 + pan.min(0.0))]
}

impl Engine {
    /// Returns the engine, the UI remote and the ring the MIDI input thread writes to.
    pub fn new(rate: f32, song: Song, shared: Arc<Shared>) -> (Engine, Remote, Producer<Cmd>) {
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
            fx: (0..INSERTS).map(|_| FxState::new(rate)).collect(),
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
        let c = &self.song.project.channels[ev.channel];
        let frame = self.tick_frames;
        if ev.slide {
            for v in self.voices.iter_mut().filter(|v| v.channel == ev.channel && v.held()) {
                v.slide_to(ev.key as f32, (ev.len / frame) as f32);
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
        if let Some(p) = from.filter(|_| glide > 0.0) {
            self.voices[slot].from(p, glide);
        }
    }

    fn release_all(&mut self) {
        self.voices.iter_mut().for_each(Voice::release);
    }

    fn jump(&mut self) {
        if self.playing && self.song_mode {
            self.cut = Some(self.pos);
        }
        self.ease = true;
    }

    fn handle(&mut self, c: Cmd) {
        match c {
            Cmd::Song(s) => {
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
            Cmd::Preview(s) => {
                self.preview = s;
                self.preview_pos = 0.0;
            }
            Cmd::Record(on) => self.recording = on,
            Cmd::Metronome(on) => self.metronome = on,
            Cmd::Endless(on) => self.endless = on,
            Cmd::NoteOn { channel, key, vel } => {
                self.note_on(Event { tick: 0.0, len: f64::INFINITY, channel, key, vel, slide: false }, 0);
                self.record(true, channel, key, vel);
            }
            Cmd::NoteOff { channel, key } => {
                for v in &mut self.voices {
                    if v.active && v.live && v.channel == channel && v.key == key {
                        v.release();
                    }
                }
                self.record(false, channel, key, 0.0);
            }
            Cmd::Panic => {
                self.voices.iter_mut().for_each(Voice::kill);
                self.fx.iter_mut().for_each(FxState::clear);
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
        s.voices.store(self.voices.iter().filter(|v| v.active).count(), Relaxed);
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
                let beat = (scan / PPQ as f64).ceil();
                if beat * (PPQ as f64) < to {
                    self.click = (0.0, if beat as u32 % 4 == 0 { 1760.0 } else { 1175.0 });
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
        let bpm = self.song.project.bpm;
        let tempo = &self.song.tempo[self.song_mode as usize];
        let secs = tempo.secs(self.pos);
        let tps = (tempo.tick(secs + n as f64 / rate as f64) - self.pos) / n as f64;
        self.tick_frames = tps;
        let now = Moment { playing: self.playing, bpm: bpm as f64, ticks: self.pos, secs, rate: rate as f64 };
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
        // Most channels have few voices, so count first and stop looking once all are found.
        let mut sounding = [0usize; MAX_CHANNELS];
        for v in self.voices.iter().filter(|v| v.active) {
            sounding[v.channel] += 1;
        }
        let ch_solo = p.channels.iter().any(|c| c.solo);
        for (ci, c) in p.channels.iter().enumerate() {
            let audible = !c.mute && (!ch_solo || c.solo);
            let to = if audible { pan_gain(c.volume, c.pan) } else { [0.0; 2] };
            let from = std::mem::replace(&mut self.ch_gain[ci], to);
            let mut tmp = [[0.0f32; 2]; CHUNK];
            let mut any = false;
            if let Some(node) = song.nodes.get(ci).and_then(|n| n.as_ref()) {
                any = true;
                let mine = self.voices.iter_mut().filter(|v| v.active && v.channel == ci).take(sounding[ci]);
                node.play(wait, &mut tmp[..n], now, tps, mine, reset);
            } else {
                let sample = song.samples.get(ci).and_then(|s| s.as_ref());
                let play = Play { ins: &c.instrument, sample, rate, ticks: tps, pitch: c.pitch };
                for v in self.voices.iter_mut().filter(|v| v.active && v.channel == ci).take(sounding[ci]) {
                    any = true;
                    v.render(&mut tmp[..n], &play);
                }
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
            let scene = Scene { rate, bpm, pos, ticks: tps, key: &self.keys[ins.fx.duck_from][..n] };
            self.fx[i].run(bus, &ins.fx, &scene);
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
        // A stretched clip comes ready cut.
        let offset = if c.bpm > 0.0 { 0.0 } else { c.offset as f64 };
        let skip = offset * s.rate as f64;
        let step = (s.rate / rate) as f64;
        let bus = &mut buses[c.insert.min(INSERTS - 1)][done..done + n];
        for (i, o) in bus.iter_mut().enumerate() {
            // Frames since the clip began, and until it ends.
            let t = now + i as f64;
            if t + 1e-6 < start || t >= end {
                continue;
            }
            let mut since = (t - start).max(0.0);
            if s.rate == rate {
                // Land on whole samples, so a file at the device's own rate plays back untouched.
                since = (since + 0.3137).floor();
            }
            let mut g = gain * (ramp[0] + (ramp[1] - ramp[0]) * (i + 1) as f32 / n as f32);
            g *= ((end - t) / edge).min(1.0) as f32;
            if c.offset > 0.0 {
                g *= ((since + 1.0) / edge).min(1.0) as f32;
            }
            let y = s.at(since * step + skip.round());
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
        Song::compile(p, vec![None; p.channels.len()], 0)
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
        let clip = AudioClip {
            path: String::new(),
            name: String::new(),
            lane: 0,
            start: PPQ,
            len: BAR,
            offset: 0.0,
            volume: 1.0,
            insert: 1,
            bpm: 0.0,
        };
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
            i.fx = Fx {
                drive_on: true,
                eq_on: true,
                low: 18.0,
                high: 18.0,
                mid: 18.0,
                comp_on: true,
                makeup: 24.0,
                delay_on: true,
                feedback: 0.95,
                reverb_on: true,
                size: 1.0,
                ..Fx::default()
            };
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
            (i.volume, i.fx) = (1.0, Fx::default());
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
        p.audio.push(AudioClip { path, name, lane: 1, start, len, offset: 0.0, volume: 1.0, insert: 0, bpm: 0.0 });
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
            let fx = &mut p.inserts[1].fx;
            (fx.duck_on, fx.duck_from, fx.duck) = (on, 2, 1.0);
        };
        let b = synth(note(), |p| kick(p, true));
        let ducked = level(&b[24500..26000]) / level(&b[10000..20000]);
        assert!(ducked < 0.4, "{ducked}");
        assert!((level(&b[80000..90000]) / level(&b[10000..20000]) - 1.0).abs() < 0.1);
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
}
