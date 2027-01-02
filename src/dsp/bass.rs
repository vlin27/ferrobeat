//! The Bass instrument. One player per channel, which plays one note at a time and keeps going from note to
//! note, so that slides do not start anything over. Nothing here allocates after construction.

use super::*;
use crate::bass::*;
use crate::motion::{ENVS, Env, LFOS, Lfo, SOURCES, Shape, Source};

const HELD: usize = 16;
const QUEUE: usize = 64;

/// A note on its way.
#[derive(Clone, Copy)]
pub struct Hit {
    pub key: u8,
    pub vel: f32,
    /// How long it is held, in ticks. Endless for live notes.
    pub gate: f64,
    /// Bends what sounds instead of starting a note.
    pub slide: bool,
    pub feel: Feel,
}
#[derive(Clone, Copy)]
pub(super) struct Held {
    pub(super) hit: Hit,
    pub(super) left: f64,
}

/// Falls from 1 to exactly 0 between 0 and 1, fast at first.
pub(super) fn fall(x: f32) -> f32 {
    const END: f32 = 0.006_737_947; // e^-5
    if x >= 1.0 { 0.0 } else { ((-5.0 * x).exp() - END) / (1.0 - END) }
}

/// How far open a sweep is after so many steps: up over `sweep` of them, or down if that is below 0. `round` is
/// how long the way back takes, as a part of it.
pub(super) fn swept(sweep: f32, at: f32, round: f32) -> f32 {
    // A round sweep stays open for longer than a straight one, as a foot on a wah does.
    let soft = |x: f32| if round > 0.0 { 1.0 - (1.0 - x) * (1.0 - x) } else { x };
    let long = sweep.abs().max(0.001);
    let back = long * round;
    let (up, down) = if sweep > 0.0 { (long, back) } else { (back, long) };
    if sweep == 0.0 {
        0.0
    } else if at < up {
        soft(at / up)
    } else if down > 0.0 {
        soft((1.0 - (at - up) / down).max(0.0))
    } else {
        1.0
    }
}

/// Where an envelope is.
#[derive(Clone, Copy, Default)]
pub(super) struct Curve {
    /// Seconds since it began, or since it was let go.
    pub(super) t: f32,
    pub(super) from: f32,
    pub(super) now: f32,
    pub(super) off: bool,
    pub(super) done: bool,
}
impl Curve {
    pub(super) fn start(&mut self) {
        *self = Curve { from: self.now, now: self.now, ..Curve::default() };
    }
    pub(super) fn stop(&mut self) {
        if !self.off {
            *self = Curve { from: self.now, now: self.now, off: true, ..Curve::default() };
        }
    }
    pub(super) fn step(&mut self, e: &Env, dt: f32) -> f32 {
        self.t += dt;
        if self.off {
            self.now = self.from * fall(self.t / e.release);
            self.done = self.t >= e.release;
            return self.now;
        }
        let up = e.delay + e.attack;
        if e.again && self.t >= up + e.hold + e.decay {
            (self.t, self.from) = (0.0, self.now);
        }
        let t = self.t - e.delay;
        self.now = if t < 0.0 {
            self.from
        } else if t < e.attack {
            self.from + (1.0 - self.from) * t / e.attack
        } else {
            e.sustain + (1.0 - e.sustain) * fall((t - e.attack - e.hold).max(0.0) / e.decay)
        };
        self.now
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Wave1 {
    pub(super) at: f64,
    /// The last two random values, for the shapes that need them.
    pub(super) rnd: [f32; 2],
}
impl Wave1 {
    pub(super) fn step(&mut self, l: &Lfo, dt: f32, ticks: f64, since: f32, rng: &mut Rng) -> f32 {
        let far = if l.sync { ticks / (l.steps as f64 * STEP as f64) } else { (l.rate * dt) as f64 };
        let t = (self.at + l.phase as f64).fract() as f32;
        let y = match l.shape {
            Shape::Sine => (t * TAU).sin(),
            Shape::Triangle => 1.0 - 4.0 * ((t + 0.25).fract() - 0.5).abs(),
            Shape::Rise => 2.0 * t - 1.0,
            Shape::Fall => 1.0 - 2.0 * t,
            Shape::Square => if t < 0.5 { 1.0 } else { -1.0 },
            Shape::Steps => self.rnd[1],
            Shape::Drift => self.rnd[0] + (self.rnd[1] - self.rnd[0]) * (0.5 - 0.5 * (t * PI).cos()),
        };
        let next = self.at + far;
        if (next + l.phase as f64).floor() > (self.at + l.phase as f64).floor() {
            self.rnd = [self.rnd[1], rng.next()];
        }
        self.at = if next > 1e6 { next.fract() } else { next };
        let y = if l.up { y * 0.5 + 0.5 } else { y };
        y * if l.rise > 0.0 { (since / l.rise).min(1.0) } else { 1.0 }
    }
}

/// Four one-pole filters in a row with feedback around them, as in acid machines.
#[derive(Clone, Copy, Default)]
pub(super) struct Ladder(pub(super) [f32; 4]);
impl Ladder {
    pub(super) fn run(&mut self, x: f32, g: f32, k: f32, shape: fn(f32) -> f32) -> f32 {
        let a = g / (1.0 + g);
        // What comes out this instant is found first, so the feedback has no delay and the pitch is right.
        let b = 1.0 / (1.0 + g);
        let mut s = 0.0;
        for z in &self.0 {
            s = s * a + z * b;
        }
        let y = (a * a * a * a * x + s) / (1.0 + k * a * a * a * a);
        let mut v = shape(x - k * y);
        for z in &mut self.0 {
            let d = (v - *z) * a;
            v = d + *z;
            *z = v + d;
        }
        v
    }
}

// How each character bends a wave inside the filter. All of them leave quiet sound alone, so that the
// cutoff stays where the knob says.
pub(super) fn soft(x: f32, top: f32) -> f32 {
    x / (1.0 + (x / top) * (x / top)).sqrt()
}
pub(super) fn bend(c: Character) -> fn(f32) -> f32 {
    match c {
        Character::Clean => |x| x.clamp(-8.0, 8.0),
        Character::Warm => |x| soft(x, 2.6),
        Character::Vintage => |x| if x > 0.0 { soft(x, 1.3) } else { soft(x, 1.8) },
        Character::Aggressive => |x| (x - 0.12 * x * x * x.abs().min(1.2)).clamp(-1.1, 1.1),
    }
}

/// What each character makes of the waves before the filter. `leak` is how fast the sag follows.
pub(super) fn colour(c: Character, v: f32, sag: &mut f32, leak: f32) -> f32 {
    match c {
        Character::Clean => v,
        Character::Warm => soft(v, 2.2) * 1.06 + 0.07 * (v * v - 0.33),
        Character::Vintage => {
            // The wave sags towards the middle, as through an old capacitor.
            *sag += (v - *sag) * leak;
            soft((v - *sag) * 1.2, 1.6)
        }
        Character::Aggressive => (1.45 * v - 0.4 * v * v * v).clamp(-1.4, 1.4) * 0.74,
    }
}

/// Distortion. Every one of these gives about 1 for 1 and more.
fn shape(c: Character, x: f32) -> f32 {
    match c {
        Character::Clean => soft(x, 1.0),
        // Uneven, as a valve is: the lower half gives way sooner.
        Character::Warm => (x + 0.18).tanh() - 0.178,
        // Two diodes: soft at first, then flat.
        Character::Vintage => {
            let y = x / (1.0 + x.abs());
            1.25 * y + 0.1 * y * y
        }
        // Folds back a little before it hits the ceiling.
        Character::Aggressive => {
            let y = x.clamp(-1.0, 1.0);
            let over = (x.abs() - 1.0).clamp(0.0, 12.0);
            y * (1.0 - 0.22 * (0.5 - 0.5 * (over * 1.6).cos()))
        }
    }
}
pub(super) fn distort(c: Character, x: f32, drive_db: f32) -> f32 {
    if drive_db <= 0.0 {
        return x;
    }
    let g = db(drive_db);
    let ready = (drive_db / 3.0).min(1.0);
    // Measured, so that the characters are equally loud.
    let even = [0.7, 0.575, 0.75, 0.65][c as usize];
    // Folding back goes up and down with the level, so its middle counts there.
    let full = match c {
        Character::Aggressive => (0.7 * g).min(1.0) * (1.0 - 0.11 * (0.7 * g - 1.0).clamp(0.0, 1.0)),
        _ => shape(c, 0.7 * g),
    };
    let y = shape(c, x * g) / full * even;
    x + (y - x) * ready
}

/// Halves the rate again after the parts that are worked out twice as fast, so that distortion does not
/// fold back as noise.
#[derive(Clone, Copy, Default)]
pub(super) struct Halve {
    buf: [f32; 32],
    i: usize,
}
/// How many frames later the sound comes out of it.
pub(super) const WAIT: usize = 7;
impl Halve {
    /// The first eight of the odd steps from the middle of a 31-point filter. All even ones are zero.
    pub(super) fn run(&mut self, a: f32, b: f32) -> f32 {
        const H: [f32; 8] =
            [0.31433344, -0.09460322, 0.04605905, -0.02374255, 0.01162484, -0.00503746, 0.00176030, -0.00039440];
        self.buf[self.i] = a;
        self.buf[self.i + 1] = b;
        self.i = (self.i + 2) % 32;
        // The newest is one before `i`. The middle is 15 further back.
        let at = |back: usize| self.buf[(self.i + 63 - back) % 32];
        let mut y = at(15) * 0.5;
        for (n, h) in H.iter().enumerate() {
            y += h * (at(15 - (2 * n + 1)) + at(15 + (2 * n + 1)));
        }
        y
    }
}

/// Which of `all` notes an arpeggio plays as its `w`th.
pub(super) fn arp_place(order: ArpOrder, w: usize, all: usize, rng: &mut Rng) -> usize {
    let there_and_back = || {
        let round = (2 * all).saturating_sub(2).max(1);
        let at = w % round;
        if at < all { at } else { round - at }
    };
    match order {
        ArpOrder::Up | ArpOrder::Played => w % all,
        ArpOrder::Down => all - 1 - w % all,
        ArpOrder::UpDown => there_and_back(),
        ArpOrder::DownUp => all - 1 - there_and_back(),
        ArpOrder::Twice => {
            let at = w % (2 * all);
            if at < all { at } else { 2 * all - 1 - at }
        }
        ArpOrder::Random => ((rng.next() * 0.5 + 0.5) * all as f32) as usize % all,
    }
}

/// What the player needs to know about the moment.
pub struct Beat {
    pub rate: f32,
    /// Ticks of the song per frame.
    pub ticks: f64,
    /// Semitones added to every note of the channel.
    pub pitch: f32,
}

pub struct Player {
    queue: [(usize, Hit); QUEUE],
    queued: usize,
    held: [Held; HELD],
    holding: usize,
    // The note that sounds.
    pub sounding: bool,
    gate: bool,
    gate_left: f64,
    vel: f32,
    accent: bool,
    feel: Feel,
    pitch: f32,
    goal: f32,
    slide: f32, // semitones per frame
    since: f32,
    /// The sweep of this note in steps, and how many of them are over.
    sweep: f32,
    swept: f32,
    /// Its bend in semitones, how far it is, and how many ticks it takes. `span` is the length of the next note.
    bend: f32,
    bent: f64,
    bend_over: f64,
    span: f64,
    random: f32,
    volume: Curve,
    filter_env: Curve,
    env: [Curve; ENVS],
    lfo: [Wave1; LFOS],
    amp: f32,
    /// The step pattern: ticks until the next step, and which that is.
    running: bool,
    step: usize,
    walk: usize,
    step_left: f64,
    tied: bool,
    // The sound itself.
    rng: Rng,
    drift: f32,
    drift_to: f32,
    sub_at: f32,
    sub_gain: f32,
    ph: [f32; 16],
    fm: [f32; 3],
    sag: [f32; 2],
    guitar: Voice,
    guitar_last: f32,
    guitar_made: Instrument,
    g: f32,
    svf: [[Svf; 2]; 2],
    ladder: [Ladder; 2],
    halve: [Halve; 2],
    dc: [f32; 2],
    split: [[Svf; 2]; 2],
    tone: [Biquad; 4],
    tone_for: [f32; 5],
    wait: [f32; WAIT],
    wait_at: usize,
    now: [f32; SOURCES],
    kill: f32,
}

impl Player {
    pub fn new() -> Player {
        let hit = Hit { key: 0, vel: 0.0, gate: 0.0, slide: false, feel: Feel::default() };
        Player {
            queue: [(0, hit); QUEUE],
            queued: 0,
            held: [Held { hit, left: 0.0 }; HELD],
            holding: 0,
            sounding: false,
            gate: false,
            gate_left: 0.0,
            vel: 0.0,
            accent: false,
            feel: Feel::default(),
            pitch: 36.0,
            goal: 36.0,
            slide: 0.0,
            sweep: 0.0,
            swept: 0.0,
            bend: 0.0,
            bent: 0.0,
            bend_over: 0.0,
            span: 0.0,
            since: 0.0,
            random: 0.0,
            volume: Curve::default(),
            filter_env: Curve::default(),
            env: Default::default(),
            lfo: Default::default(),
            amp: 0.0,
            running: false,
            step: 0,
            walk: 0,
            step_left: 0.0,
            tied: false,
            rng: Rng(0x5EED_BA55),
            drift: 0.0,
            drift_to: 0.0,
            sub_at: 0.0,
            sub_gain: 0.0,
            ph: [0.0; 16],
            fm: [0.0; 3],
            sag: [0.0; 2],
            guitar: Voice::ready(),
            guitar_last: 0.0,
            guitar_made: Instrument::Struck(Struck { width: 0.0, ..Struck::default() }),
            g: 0.0,
            svf: Default::default(),
            ladder: Default::default(),
            halve: Default::default(),
            dc: [0.0; 2],
            split: Default::default(),
            tone: Default::default(),
            tone_for: [f32::NAN; 5],
            wait: [0.0; WAIT],
            wait_at: 0,
            now: [0.0; SOURCES],
            kill: 1.0,
        }
    }

    /// Plays or bends a note, `delay` frames into the next stretch.
    pub fn play(&mut self, hit: Hit, delay: usize) {
        if self.queued < QUEUE {
            self.queue[self.queued] = (delay, hit);
            self.queued += 1;
        }
    }
    /// Lets go of a live key.
    pub fn let_go(&mut self, key: u8) {
        for h in &mut self.held[..self.holding] {
            if h.hit.key == key && h.left.is_infinite() {
                h.left = 0.0;
            }
        }
        // One that was struck and let go between two stretches still gets to sound for a moment.
        for (_, h) in &mut self.queue[..self.queued] {
            if h.key == key && h.gate.is_infinite() {
                h.gate = 0.0;
            }
        }
    }
    pub fn let_go_all(&mut self) {
        self.held[..self.holding].iter_mut().for_each(|h| h.left = 0.0);
        self.queued = 0;
    }
    /// Fades out at once.
    pub fn silence(&mut self) {
        self.let_go_all();
        if self.sounding {
            self.kill = 0.999;
        }
    }
    pub fn busy(&self) -> bool {
        self.sounding || self.holding > 0 || self.queued > 0
    }

    fn take(&mut self, hit: Hit, b: &Bass, rate: f32) {
        if hit.slide {
            self.goal = hit.key as f32 + hit.feel.fine / 100.0;
            // `gate` was turned into frames by the caller.
            self.slide = (self.goal - self.pitch).abs() / (hit.gate as f32).max(1.0);
            return;
        }
        // Whatever is about to end anyway does not count as held.
        let was = self.held[..self.holding].iter().any(|h| h.left > 1.0);
        let mut n = 0;
        for i in 0..self.holding {
            if self.held[i].hit.key != hit.key && self.held[i].left > 1.0 {
                self.held[n] = self.held[i];
                n += 1;
            }
        }
        if n == HELD {
            self.held.copy_within(1.., 0);
            n -= 1;
        }
        let part = if b.line.mode == PlayMode::Notes && hit.gate.is_finite() { self.turned(b).length as f64 } else { 1.0 };
        self.held[n] = Held { hit, left: hit.gate * part };
        self.span = if hit.gate.is_finite() { hit.gate * part } else { 4.0 * STEP as f64 };
        self.holding = n + 1;
        if b.line.mode == PlayMode::Notes {
            self.sound(hit.key as f32, hit.vel, hit.vel > 0.9, hit.feel, was && self.gate, b, rate);
            self.gate_left = f64::INFINITY;
        } else if !was || !self.running {
            (self.running, self.step, self.walk, self.step_left, self.tied) = (true, 0, 0, 0.0, false);
        }
    }

    /// Starts a note, or flows into it from the one that sounds.
    #[allow(clippy::too_many_arguments)]
    fn sound(&mut self, key: f32, vel: f32, accent: bool, feel: Feel, flow: bool, b: &Bass, rate: f32) {
        self.look(b);
        let s = self.turned(b);
        self.goal = key + feel.fine / 100.0;
        let fresh = !self.sounding;
        if s.glide > 0.0 && (flow || s.glide_always && !fresh) {
            self.slide = (self.goal - self.pitch).abs() / (s.glide * rate);
        } else {
            self.pitch = self.goal;
        }
        (self.accent, self.feel) = (accent, feel);
        if feel.sweep != 0.0 || !flow {
            (self.swept, self.sweep) = (0.0, feel.sweep);
        }
        if feel.bend != 0.0 || !flow {
            (self.bend, self.bent, self.bend_over) = (feel.bend, 0.0, self.span.max(1.0));
        }
        if fresh {
            self.now[Source::Sweep as usize] = if feel.sweep < 0.0 && b.sound.sweep_round == 0.0 { 1.0 } else { 0.0 };
        }
        self.gate = true;
        self.kill = 1.0;
        if flow && !s.restart {
            self.guitar.slide_to(self.goal, (s.glide * rate).max(1.0));
            return;
        }
        self.vel = vel;
        self.since = 0.0;
        self.random = self.rng.next() * 0.5 + 0.5;
        if fresh {
            self.begin(s.copies.round() > 1.0);
        }
        self.volume.start();
        self.filter_env.start();
        self.env.iter_mut().for_each(Curve::start);
        for (w, l) in self.lfo.iter_mut().zip(&b.motion.lfo) {
            if !l.free {
                w.at = 0.0;
            }
            if fresh && w.rnd == [0.0; 2] {
                w.rnd = [self.rng.next(), self.rng.next()];
            }
        }
        if s.body == BassBody::Guitar {
            self.guitar.start(0, key.clamp(0.0, 127.0) as u8, vel, f64::INFINITY, 0, (self.rng.next().abs() * 1e6) as u64);
            self.guitar.feel(Feel { pan: 0.0, filter: 0.0, ..feel });
            if self.pitch != self.goal {
                self.guitar.from(self.pitch, s.glide * rate);
            }
        }
    }

    /// From silence: every note starts at the same place, so that low notes all have the same punch.
    fn begin(&mut self, many: bool) {
        self.sounding = true;
        self.ph = [0.0; 16];
        if many {
            for p in &mut self.ph {
                *p = self.rng.next() * 0.5 + 0.5;
            }
        }
        (self.sub_at, self.fm, self.sag, self.guitar_last, self.g, self.amp) = (0.0, [0.0; 3], [0.0; 2], 0.0, 0.0, 0.0);
        (self.svf, self.ladder, self.halve) = Default::default();
        (self.split, self.dc, self.wait) = (Default::default(), [0.0; 2], [0.0; WAIT]);
        self.tone.iter_mut().for_each(|t| t.z = [[0.0; 2]; 2]);
        self.volume = Curve::default();
        self.filter_env = Curve::default();
        self.env = Default::default();
    }

    /// Plays the next step of the pattern, or the next note of the arpeggio. Returns its length in ticks.
    fn next_step(&mut self, b: &Bass, rate: f32) -> f64 {
        const PLAIN: crate::bass::Step =
            crate::bass::Step { pitch: 0, length: 0.5, rest: false, slide: false, accent: false, sweep: 0.0, bend: 0.0, loud: 1.0 };
        let top = self.held[self.holding - 1].hit;
        let arp = b.line.mode == PlayMode::Arp;
        let pick = b.line.pick && !arp;
        let slot = if pick { (top.key as usize).saturating_sub(36).min(PATTERNS - 1) } else { b.slot() };
        let riff = b.riff(slot.min(PATTERNS - 1));
        let len = riff.map_or(16, |r| r.steps.len());
        let i = self.step % len;
        let st = riff.map_or(PLAIN, |r| r.steps[i]);
        // Swing goes by the place in time, so patterns with an odd number of steps keep it too.
        let full = b.line.speed.ticks();
        let late = b.line.swing as f64 * full * 0.5;
        let long = if self.step % 2 == 0 { full + late } else { full - late };
        self.step += 1;
        if st.rest {
            self.gate = false;
            self.tied = false;
            return long;
        }
        let key = if arp {
            self.arp_key(b) as f32
        } else if pick {
            36.0 + st.pitch as f32
        } else {
            top.key as f32 + st.pitch as f32
        };
        let flow = std::mem::replace(&mut self.tied, st.slide) && self.gate;
        self.span = if st.slide { full } else { full * (st.length * self.turned(b).length) as f64 };
        self.sound(key, top.vel * st.loud, st.accent, Feel { sweep: st.sweep, bend: st.bend, ..top.feel }, flow, b, rate);
        self.gate_left = if st.slide { f64::INFINITY } else { full * (st.length * self.turned(b).length) as f64 };
        long
    }
    fn arp_key(&mut self, b: &Bass) -> i32 {
        let mut keys = [0u8; HELD];
        let n = self.holding;
        for (k, h) in keys.iter_mut().zip(&self.held[..n]) {
            *k = h.hit.key;
        }
        if b.line.order != ArpOrder::Played {
            keys[..n].sort_unstable();
        }
        let all = n * (b.line.octaves.round() as usize).clamp(1, 4);
        let w = self.walk;
        self.walk += 1;
        let i = arp_place(b.line.order, w, all, &mut self.rng);
        keys[i % n] as i32 + 12 * (i / n) as i32
    }

    /// Fills `body` and `low` with the next stretch. The two are kept apart for the effects.
    pub fn render(&mut self, body: &mut [[f32; 2]], low: &mut [[f32; 2]], b: &Bass, play: &Beat) {
        let n = body.len();
        let mut at = 0;
        let own = b.line.own_tempo >= 40.0;
        let ticks = play.ticks.max(1e-9);
        let step_ticks = if own { b.line.own_tempo as f64 * PPQ as f64 / 60.0 / play.rate as f64 } else { ticks };
        while at < n && self.busy() {
            while self.queued > 0 && self.queue[0].0 <= at {
                let mut h = self.queue[0].1;
                self.queue.copy_within(1..self.queued, 0);
                self.queued -= 1;
                if h.slide {
                    h.gate /= ticks;
                }
                self.take(h, b, play.rate);
            }
            // Keys that ended. In a line of notes the one before comes back if it is still held.
            let before = self.holding;
            let mut keep = 0;
            for i in 0..self.holding {
                if self.held[i].left > 1e-6 {
                    self.held[keep] = self.held[i];
                    keep += 1;
                }
            }
            if keep < before {
                let last = self.held[before - 1].hit.key;
                let top_ended = keep == 0 || self.held[keep - 1].hit.key != last;
                self.holding = keep;
                if b.line.mode == PlayMode::Notes {
                    if keep == 0 {
                        self.gate = false;
                    } else if top_ended {
                        let h = self.held[keep - 1].hit;
                        self.sound(h.key as f32, self.vel, self.accent, h.feel, true, b, play.rate);
                    }
                } else if keep == 0 {
                    (self.running, self.gate) = (false, false);
                }
            }
            if b.line.mode == PlayMode::Notes {
                self.running = false;
            }
            if self.running && self.step_left <= 1e-6 {
                self.step_left += self.next_step(b, play.rate);
            }
            if self.gate_left <= 1e-6 && self.running {
                self.gate = false;
            }
            // Up to the next thing that happens, so that everything is on time to the frame.
            let mut seg = SLICE.min(n - at);
            if self.queued > 0 {
                seg = seg.min(self.queue[0].0 - at);
            }
            let frames = |left: f64, per: f64| (left / per).ceil().clamp(1.0, 1e6) as usize;
            for h in &self.held[..self.holding] {
                seg = seg.min(frames(h.left, ticks));
            }
            if self.running {
                seg = seg.min(frames(self.step_left, step_ticks));
                if self.gate {
                    seg = seg.min(frames(self.gate_left, step_ticks));
                }
            }
            let far = seg as f64 * ticks;
            self.held[..self.holding].iter_mut().for_each(|h| h.left -= far);
            if self.running {
                self.step_left -= seg as f64 * step_ticks;
                self.gate_left -= seg as f64 * step_ticks;
            }
            if self.sounding {
                self.stretch(&mut body[at..at + seg], &mut low[at..at + seg], b, play);
            }
            at += seg;
        }
        // Anything still queued belongs to the next stretch.
        for q in &mut self.queue[..self.queued] {
            q.0 = q.0.saturating_sub(n);
        }
    }

    /// Moves everything that moves, and returns the sound with its knobs turned.
    fn movement(&mut self, b: &Bass, dt: f32, ticks: f64) -> BassSound {
        let m = &b.motion;
        self.look(b);
        // What moves is a moment old here, at most a third of a millisecond.
        let s = self.turned(b);
        let vol = Env { attack: s.attack, decay: s.decay, sustain: s.sustain, release: s.release, ..Env::default() };
        if !self.gate {
            self.volume.stop();
            self.filter_env.stop();
            self.env.iter_mut().for_each(Curve::stop);
        }
        self.volume.step(&vol, dt);
        let quick = self.accent && s.accent > 0.0;
        let decay = if quick { s.open_decay + (s.accent_decay.min(s.open_decay) - s.open_decay) * s.accent } else { s.open_decay };
        // The filter keeps closing after the note, instead of jumping.
        let fe = &mut self.filter_env;
        if fe.off {
            fe.t += dt;
            fe.now = fe.from * fall(fe.t / decay);
        } else {
            fe.step(&Env { attack: 0.001, decay, ..Env::default() }, dt);
        }
        self.now[Source::Volume as usize] = self.volume.now;
        self.now[Source::Filter as usize] = self.filter_env.now;
        let (envs, lfos) = if m.links.is_empty() { (m.env, m.lfo) } else { m.bent(&self.now) };
        for (i, (c, e)) in self.env.iter_mut().zip(&envs).enumerate() {
            self.now[Source::Env1 as usize + i] = c.step(e, dt);
        }
        for (i, (w, l)) in self.lfo.iter_mut().zip(&lfos).enumerate() {
            self.now[Source::Lfo1 as usize + i] = w.step(l, dt, ticks, self.since, &mut self.rng);
        }
        // Up from the knob or down to it. From one note to the next it takes 5 ms at least, so nothing clicks.
        self.swept += ticks as f32 / STEP as f32;
        self.bent = (self.bent + ticks / self.bend_over.max(1.0)).min(1.0);
        let goal = swept(self.sweep, self.swept, b.sound.sweep_round);
        let at = &mut self.now[Source::Sweep as usize];
        *at += (goal - *at).clamp(-dt / 0.005, dt / 0.005);
        self.since += dt;
        self.turned(b)
    }
    /// Notes where everything stands that a note does not move by itself.
    fn look(&mut self, b: &Bass) {
        let m = &b.motion;
        self.now[Source::Always as usize] = 1.0;
        self.now[Source::Macro1 as usize..][..m.macros.len()].copy_from_slice(&m.macros);
        self.now[Source::PadX as usize] = m.pad[0];
        self.now[Source::PadY as usize] = m.pad[1];
        self.now[Source::Velocity as usize] = self.vel;
        self.now[Source::Key as usize] = ((self.pitch - 24.0) / 48.0).clamp(0.0, 1.0);
        self.now[Source::Accent as usize] = self.accent as u8 as f32;
        self.now[Source::Random as usize] = self.random;
    }
    /// The sound with its knobs turned by the links.
    fn turned(&self, b: &Bass) -> BassSound {
        let mut s = b.sound;
        if !b.motion.links.is_empty() {
            b.motion.bend(&mut s, &self.now);
        }
        let up = self.now[Source::Sweep as usize];
        if up > 0.0 {
            s.cutoff = (s.cutoff * 2f32.powf(s.sweep_filter * up)).min(18000.0);
            s.tune += s.sweep_pitch * up;
        }
        s.tune += self.bend * self.bent as f32;
        s
    }

    /// At most `SLICE` frames in which nothing starts or ends.
    fn stretch(&mut self, body: &mut [[f32; 2]], low: &mut [[f32; 2]], b: &Bass, play: &Beat) {
        let n = body.len();
        let dt = 1.0 / play.rate;
        let s = self.movement(b, dt * n as f32, play.ticks * n as f64);
        let far = self.slide * n as f32;
        let from = self.pitch;
        self.pitch += (self.goal - self.pitch).clamp(-far, far);
        // The middle of the way there.
        let key = (from + self.pitch) * 0.5 + play.pitch + s.tune;

        // Fading out for good.
        let kill = self.kill;
        if kill < 1.0 {
            self.kill = (kill - n as f32 * dt / 0.004).max(0.0);
        }
        let amp_from = std::mem::replace(&mut self.amp, self.volume.now * self.kill.min(1.0));
        let amp_to = self.amp;
        let per = 1.0 / n as f32;
        let accent = if self.accent { s.accent } else { 0.0 };
        let loud = self.vel * db(s.level) * 0.5 * (1.0 + accent);
        let side = [1.0 - self.feel.pan.max(0.0), 1.0 + self.feel.pan.min(0.0)];

        // The low layer.
        let sub_to = if s.sub && s.sub_level > SILENT { db(s.sub_level) } else { 0.0 };
        let sub_from = if self.since <= dt * n as f32 * 1.5 && amp_from == 0.0 { sub_to } else { self.sub_gain };
        self.sub_gain = sub_to;
        if sub_to > 0.0 || sub_from > 0.0 || self.wait != [0.0; WAIT] {
            let key = if s.sweep_low { key } else { key - s.sweep_pitch * self.now[Source::Sweep as usize] - self.bend * self.bent as f32 };
            let step = (key_hz(key + 12.0 * s.sub_octave.round()) * dt).min(0.45);
            let warm = 1.0 + 4.0 * s.warmth;
            let even = 1.0 / warm.tanh();
            for (i, o) in low.iter_mut().enumerate() {
                let t = (i + 1) as f32 * per;
                let mut y = osc(if s.sub_wave == SubWave::Sine { Wave::Sine } else { Wave::Triangle }, self.sub_at, step, 0.5);
                if s.sub_wave == SubWave::Triangle {
                    // From its middle, as the sine does, so that it starts without a click.
                    y = 1.0 - 4.0 * ((self.sub_at + 0.25).fract() - 0.5).abs();
                }
                if s.warmth > 0.0 {
                    y += ((y * warm).tanh() * even - y) * (s.warmth * 3.0).min(1.0);
                }
                self.sub_at = (self.sub_at + step).fract();
                y *= (sub_from + (sub_to - sub_from) * t) * (amp_from + (amp_to - amp_from) * t) * loud;
                // The body is that much later, and the two belong together.
                std::mem::swap(&mut y, &mut self.wait[self.wait_at]);
                self.wait_at = (self.wait_at + 1) % WAIT;
                o[0] += y * side[0];
                o[1] += y * side[1];
            }
        }
        if s.body_level > SILENT {
            let gain = db(s.body_level);
            self.body(body, &s, key, play, [amp_from, amp_to], gain * loud, sub_to > 0.0, side);
        }
        let quiet = self.volume.off && self.volume.done || self.kill <= 0.0;
        // The body is a little behind, but by then it has faded all the way out.
        if quiet && amp_from == 0.0 {
            self.sounding = false;
            self.guitar.active = false;
            self.kill = 1.0;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn body(&mut self, out: &mut [[f32; 2]], s: &BassSound, key: f32, play: &Beat, amp: [f32; 2], gain: f32, low: bool, side: [f32; 2]) {
        let n = out.len();
        // Twice the rate from here to the distortion.
        let rate = play.rate * 2.0;
        let dt = 1.0 / rate;
        let copies = (s.copies.round() as usize).clamp(1, 8);
        let wide = copies > 1 && s.width > 0.0;
        let sides = if wide { 2 } else { 1 };

        // Old machines are never quite in tune.
        if self.since * play.rate % 2400.0 < n as f32 {
            self.drift_to = self.rng.next();
        }
        self.drift += (self.drift_to - self.drift) * 0.002;
        let sway = match s.body_character {
            Character::Clean | Character::Aggressive => 0.0,
            Character::Warm => 0.012,
            Character::Vintage => 0.03,
        } * self.drift;

        // The waves.
        let mut x = [[0.0f32; 2]; SLICE * 2];
        let x = &mut x[..n * 2];
        let a = key_hz(key + sway) * dt;
        match s.body {
            BassBody::Tones | BassBody::Acid => {
                let mix = if s.body == BassBody::Tones { s.mix } else { 0.0 };
                let half = if mix > 0.0 && mix < 1.0 { s.detune / 200.0 } else { 0.0 };
                // One tone alone is exactly in tune; two are equally far to either side.
                let a = key_hz(key + sway - half) * dt;
                let b = key_hz(key - sway + s.semi_b + half) * dt;
                let level = 1.0 / (copies as f32).sqrt();
                let pulse = s.pulse;
                let wave = |t: f32, d: f32| {
                    let mut y = 0.0;
                    if s.blend < 1.0 {
                        y += osc(Wave::Saw, t, d, 0.5) * (1.0 - s.blend);
                    }
                    if s.blend > 0.0 {
                        y += s.blend * if s.old_square {
                            // Made by overdriving the saw, as the old circuit does.
                            (osc(Wave::Saw, t, d, 0.5) * 5.0 + 1.2 + (pulse - 0.5) * 6.0).tanh() * 0.95
                        } else {
                            // Without what a thin pulse has at 0 Hz.
                            osc(Wave::Square, t, d, pulse) - (2.0 * pulse - 1.0)
                        };
                    }
                    y
                };
                for i in 0..copies {
                    let t = if copies > 1 { i as f32 / (copies - 1) as f32 * 2.0 - 1.0 } else { 0.0 };
                    let tune = if copies > 1 { 2f32.powf(t * s.spread / 1200.0) } else { 1.0 };
                    let pan = if i % 2 == 0 { t } else { -t } * s.width;
                    let gain = [1.0 - pan.max(0.0), 1.0 + pan.min(0.0)].map(|g| g * level);
                    let (a, b) = ((a * tune).min(0.45), (b * tune).min(0.45));
                    for f in x.iter_mut() {
                        let mut y = 0.0;
                        if mix < 1.0 {
                            y += wave(self.ph[i], a) * (1.0 - mix);
                        }
                        if mix > 0.0 {
                            y += wave(self.ph[i + 8], b) * mix;
                        }
                        self.ph[i] = (self.ph[i] + a).fract();
                        self.ph[i + 8] = (self.ph[i + 8] + b).fract();
                        f[0] += y * gain[0];
                        f[1] += y * gain[1];
                    }
                }
            }
            BassBody::Fm => {
                let fade = s.fm_sustain + (1.0 - s.fm_sustain) * fall(self.since / s.fm_decay);
                let level = 1.0 / (copies as f32).sqrt();
                for i in 0..copies {
                    let t = if copies > 1 { i as f32 / (copies - 1) as f32 * 2.0 - 1.0 } else { 0.0 };
                    let step = (a * 2f32.powf(t * s.spread / 1200.0)).min(0.45);
                    let pan = if i % 2 == 0 { t } else { -t } * s.width;
                    let gain = [1.0 - pan.max(0.0), 1.0 + pan.min(0.0)].map(|g| g * level);
                    let room = (0.45 / (step * s.fm_ratio) - 1.0).max(0.0);
                    let much = s.fm_amount.min(room) * fade;
                    for f in x.iter_mut() {
                        let m = (self.ph[i + 8] * TAU + self.fm[0] * s.fm_feedback * 1.5).sin();
                        self.fm[0] = m;
                        let y = (self.ph[i] * TAU + m * much).sin();
                        self.ph[i] = (self.ph[i] + step).fract();
                        self.ph[i + 8] = (self.ph[i + 8] + step * s.fm_ratio).fract();
                        f[0] += y * gain[0];
                        f[1] += y * gain[1];
                    }
                }
            }
            BassBody::Guitar => {
                if let Instrument::Struck(g) = &mut self.guitar_made {
                    (g.body, g.tone, g.damping, g.knock, g.release) = (s.guitar, s.guitar_tone, s.guitar_mute, s.guitar_pick, 4.0);
                }
                let mut y = [[0.0f32; 2]; SLICE];
                if self.guitar.active {
                    let p = Play { ins: &self.guitar_made, sample: None, rate: play.rate, ticks: play.ticks, pitch: play.pitch + s.tune + sway };
                    self.guitar.render(&mut y[..n], &p);
                }
                for (f, y) in x.chunks_exact_mut(2).zip(&y) {
                    let y = (y[0] + y[1]) * GUITAR;
                    f[0] = [(self.guitar_last + y) * 0.5; 2];
                    f[1] = [y; 2];
                    self.guitar_last = y;
                }
            }
        }
        let hiss = if s.noise > SILENT { db(s.noise) } else { 0.0 };
        let leak = 1.0 - (-TAU * 25.0 * dt).exp();

        // The filter.
        let accent = if self.accent { s.accent } else { 0.0 };
        let open = (s.open + accent * 1.5) * self.filter_env.now + s.key_follow * (key - 36.0) / 12.0
            - s.vel_open * (1.0 - self.vel)
            + s.wobble * self.now[Source::Lfo1 as usize]
            + self.feel.filter * 4.0;
        let hz = (s.cutoff * 2f32.powf(open)).clamp(20.0, play.rate * 0.45);
        // Ladders go down early when they do not ring: this puts the knob back where the sound is 3 dB down.
        let ladder = s.filter == BassFilter::Acid;
        let hz = if ladder { (hz * (1.0 + 1.299 * (1.0 - s.resonance).powi(2))).min(rate * 0.45) } else { hz };
        let to = (PI * hz / rate).tan();
        let from = if self.g > 0.0 { self.g } else { to };
        self.g = to;
        let grow = (to - from) / (n * 2) as f32;
        const BUTTER: [f32; 2] = [1.847_759, 0.765_367];
        let ring = 0.045f32.powf(s.resonance);
        let (k1, k2) = match s.filter {
            BassFilter::Steep => (BUTTER[0], BUTTER[1] * ring),
            _ => (std::f32::consts::SQRT_2 * ring, 0.0),
        };
        // How much stronger the ringing is, and how soon it holds itself back.
        let (bite, held) = match s.filter_character {
            Character::Clean => (1.0, 0.0),
            Character::Warm => (1.0, 0.12),
            Character::Vintage => (0.9, 0.35),
            Character::Aggressive => (0.6, 0.06),
        };
        let feed = s.resonance * if s.filter_character == Character::Aggressive { 4.5 } else { 3.92 };
        let shape = bend(s.filter_character);
        let clean = s.filter_character == Character::Clean;
        // Constants that keep the characters about equally loud.
        let even = match s.filter_character {
            Character::Clean => 1.0,
            Character::Warm => 1.04,
            Character::Vintage => 1.18,
            Character::Aggressive => 1.12,
        };
        let sides_from = amp[0];
        let climb = (amp[1] - amp[0]) / (n * 2) as f32;
        let mut y2 = [[0.0f32; SLICE * 2]; 2];
        for c in 0..sides {
            let mut g = from;
            let mut amp = sides_from;
            let (svf, lad) = (&mut self.svf[c], &mut self.ladder[c]);
            for (i, f) in x.iter().enumerate() {
                let mut v = f[c];
                v = colour(s.body_character, v, &mut self.sag[c], leak);
                if hiss > 0.0 {
                    v += self.rng.next() * hiss;
                }
                v = distort(s.drive_character, v, s.drive_before);
                g += grow;
                v = if ladder {
                    lad.run(v * (1.0 + feed * 0.35), g, feed, shape)
                } else {
                    let kind = match s.filter {
                        BassFilter::Band => Filter::Band,
                        BassFilter::High => Filter::High,
                        BassFilter::Notch => Filter::Notch,
                        _ => Filter::Low,
                    };
                    // Loud ringing damps itself, more or less depending on the character. Without resonance
                    // there is nothing to damp, so the cutoff stays put.
                    let damp = |k: f32, k0: f32, a: f32| if clean { k } else { k * bite + (k0 - k * bite).max(0.0) * (a * a * held).min(1.0) };
                    let v = shape(v);
                    if s.filter == BassFilter::Steep {
                        let y = svf[0].pick(kind, v, g, k1);
                        let k = if s.resonance > 0.0 { damp(k2, BUTTER[1], svf[1].a) } else { k2 };
                        svf[1].pick(kind, y, g, k)
                    } else {
                        let k = if s.resonance > 0.0 { damp(k1, std::f32::consts::SQRT_2, svf[0].a) } else { k1 };
                        svf[0].pick(kind, v, g, k)
                    }
                } * even;
                amp += climb;
                y2[c][i] = distort(s.drive_character, v * amp, s.drive);
            }
        }

        // Back to the usual rate, then tone.
        let tones = [s.bass, s.middle, s.treble, s.low_cut, play.rate];
        if tones != self.tone_for {
            self.tone_for = tones;
            self.tone[0].set(Band::LowShelf, 150.0, s.bass, 0.707, play.rate);
            self.tone[1].set(Band::Bell, 700.0, s.middle, 0.7, play.rate);
            self.tone[2].set(Band::HighShelf, 3000.0, s.treble, 0.707, play.rate);
            self.tone[3].set(Band::LowCut, s.low_cut, 0.0, 0.707, play.rate);
        }
        let on = [s.bass != 0.0, s.middle != 0.0, s.treble != 0.0, s.low_cut > 20.0];
        let slow = 1.0 - (-TAU * 5.0 / play.rate).exp();
        let cut = (PI * s.split / play.rate).tan();
        for c in 0..sides {
            for (i, o) in out.iter_mut().enumerate() {
                let mut v = self.halve[c].run(y2[c][i * 2], y2[c][i * 2 + 1]);
                self.dc[c] += (v - self.dc[c]) * slow;
                v -= self.dc[c];
                for (t, on) in self.tone.iter_mut().zip(on) {
                    if on {
                        v = t.run(v, c);
                    }
                }
                if low {
                    v = self.split[c][0].run(v, cut, BUTTER[0]).2;
                    v = self.split[c][1].run(v, cut, BUTTER[1]).2;
                }
                v *= gain;
                if wide {
                    o[c] += v * side[c];
                } else {
                    o[0] += v * side[0];
                    o[1] += v * side[1];
                }
            }
        }
    }
}
/// Makes a played string about as loud as the other bodies.
const GUITAR: f32 = 1.0;

/// One low note for a beat, to draw: the body and the low layer, at half the usual rate.
pub fn sketch(b: &Bass, bpm: f32) -> (Vec<f32>, Vec<f32>) {
    const RATE: f32 = 24000.0;
    let mut b = b.clone();
    b.line.mode = crate::bass::PlayMode::Notes;
    let ticks = bpm as f64 * PPQ as f64 / 60.0 / RATE as f64;
    let n = (RATE * 60.0 / bpm.max(20.0)) as usize;
    let (mut body, mut low) = (vec![[0.0; 2]; n], vec![[0.0; 2]; n]);
    let mut p = Player::new();
    // F1, held to just before the end.
    p.play(Hit { key: 29, vel: 0.8, gate: n as f64 * ticks * 0.96, slide: false, feel: Feel::default() }, 0);
    for (x, y) in body.chunks_mut(64).zip(low.chunks_mut(64)) {
        p.render(x, y, &b, &Beat { rate: RATE, ticks, pitch: 0.0 });
    }
    let mono = |x: Vec<[f32; 2]>| x.iter().map(|f| (f[0] + f[1]) * 0.5).collect();
    (mono(body), mono(low))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sounds::Settings;

    const RATE: f32 = 48000.0;
    const TICKS: f64 = 0.004;
    fn beat() -> Beat {
        Beat { rate: RATE, ticks: TICKS, pitch: 0.0 }
    }
    fn hit(key: u8, secs: f64) -> Hit {
        Hit { key, vel: 1.0, gate: secs * RATE as f64 * TICKS, slide: false, feel: Feel::default() }
    }
    /// Plays notes given by their time in seconds. Returns the body and the low layer.
    fn both(b: &Bass, notes: &[(f64, Hit)], secs: f64) -> [Vec<[f32; 2]>; 2] {
        let n = (secs * RATE as f64) as usize;
        let (mut body, mut low) = (vec![[0.0; 2]; n], vec![[0.0; 2]; n]);
        let mut p = Player::new();
        for at in (0..n).step_by(64) {
            let end = (at + 64).min(n);
            for (t, h) in notes {
                let f = (t * RATE as f64).round() as usize;
                if (at..end).contains(&f) {
                    p.play(*h, f - at);
                }
            }
            p.render(&mut body[at..end], &mut low[at..end], b, &beat());
        }
        [body, low]
    }
    fn mono(b: &Bass, notes: &[(f64, Hit)], secs: f64) -> Vec<f32> {
        let [x, y] = both(b, notes, secs);
        x.iter().zip(&y).map(|(a, b)| a[0] + b[0]).collect()
    }
    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }
    fn to_db(x: f32) -> f32 {
        20.0 * x.max(1e-9).log10()
    }
    /// How strong one frequency is, by correlation with a windowed sine.
    fn at_hz(x: &[f32], hz: f64) -> f32 {
        let n = x.len() as f64;
        let (mut re, mut im) = (0.0, 0.0);
        for (i, v) in x.iter().enumerate() {
            let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
            let a = std::f64::consts::TAU * hz * i as f64 / RATE as f64;
            re += *v as f64 * w * a.cos();
            im += *v as f64 * w * a.sin();
        }
        ((re * re + im * im).sqrt() * 4.0 / n) as f32
    }
    /// Finds the loudest frequency near a guess, to a hundredth of a cent.
    fn pitch(x: &[f32], guess: f64) -> f64 {
        let (mut best, mut wide) = (guess, 40.0);
        while wide > 0.02 {
            let c = (-10..=10).map(|i| best * 2f64.powf(i as f64 * wide / 10.0 / 1200.0));
            best = c.max_by(|a, b| at_hz(x, *a).total_cmp(&at_hz(x, *b))).unwrap();
            wide /= 4.0;
        }
        best
    }
    fn cents(a: f64, b: f64) -> f64 {
        1200.0 * (a / b).log2()
    }
    fn only_body(f: impl Fn(&mut BassSound)) -> Bass {
        let mut b = Bass::default();
        (b.sound.sub, b.sound.cutoff, b.sound.mix) = (false, 18000.0, 0.0);
        f(&mut b.sound);
        b
    }

    #[test]
    fn it_is_in_tune() {
        for key in [24u8, 36, 48, 60] {
            let real = key_hz(key as f32) as f64;
            let sub = {
                let mut b = Bass::default();
                b.sound.body_level = SILENT;
                b
            };
            for (name, b) in [
                ("sub", sub),
                ("tones", only_body(|_| {})),
                ("square", only_body(|s| s.blend = 1.0)),
                ("acid", only_body(|s| (s.body, s.blend, s.old_square) = (BassBody::Acid, 1.0, true))),
                ("fm", only_body(|s| (s.body, s.fm_amount) = (BassBody::Fm, 1.0))),
                ("guitar", only_body(|s| s.body = BassBody::Guitar)),
            ] {
                let x = mono(&b, &[(0.0, hit(key, 3.0))], 2.5);
                let off = cents(pitch(&x[24000..], real), real);
                let most = if name == "guitar" { 12.0 } else { 1.0 }; // a real string starts sharp
                assert!(off.abs() < most, "{name} {key}: {off} cents");
            }
        }
    }

    /// The gain of the filter at a frequency, measured with a quiet saw's own overtones as probes.
    fn gain_at(b: &Bass, open: &Bass, key: u8, hz: f64) -> f32 {
        let run = |b: &Bass| {
            let x = mono(b, &[(0.0, Hit { vel: 0.02, ..hit(key, 9.0) })], 2.0);
            at_hz(&x[48000..], hz)
        };
        to_db(run(b)) - to_db(run(open))
    }

    #[test]
    fn the_cutoff_is_where_the_knob_says() {
        for c in Character::ALL {
            for f in [BassFilter::Gentle, BassFilter::Steep, BassFilter::Acid] {
                for key in [36u8, 60] {
                    // An overtone of the note, so there is something to measure at exactly the cutoff.
                    let hz = key_hz(key as f32) as f64 * 6.0;
                    let set = |cut: f32, body: f32| {
                        only_body(|s| {
                            (s.filter, s.filter_character, s.cutoff, s.resonance) = (f, *c, cut, 0.0);
                            // Quiet ahead of the filter, where the characters bend loud waves.
                            s.body_level = body;
                            (s.copies, s.blend) = (1.0, 0.0);
                        })
                    };
                    let slope = |cut: f64| gain_at(&set(cut as f32, 0.0), &set(18000.0, 0.0), key, hz);
                    // The knob is right if the sound is 3 dB down there, within 2% to either side.
                    let (lo, hi) = (slope(hz * 0.98), slope(hz * 1.02));
                    let mid = slope(hz);
                    eprintln!("{c:?} {f:?} {key}: {lo:.2} {mid:.2} {hi:.2}");
                    assert!(lo < -3.01 && hi > -3.01, "{c:?} {f:?} {key}: {lo} {mid} {hi}");
                }
            }
        }
    }

    #[test]
    fn the_split_and_the_tone_knobs_are_exact() {
        let key = 36u8;
        let hz = key_hz(key as f32) as f64;
        for n in [1.0, 2.0, 4.0] {
            let mut b = only_body(|s| (s.sub, s.sub_level, s.split) = (true, -59.9, (hz * n) as f32));
            let open = only_body(|_| {});
            let slope = |b: &Bass| gain_at(b, &open, key, hz * n);
            b.sound.split = (hz * n * 0.98) as f32;
            let hi = slope(&b);
            b.sound.split = (hz * n * 1.02) as f32;
            let lo = slope(&b);
            if (40.0..294.0).contains(&(hz * n)) {
                assert!(lo < -3.01 && hi > -3.01, "{n}: {lo} {hi}");
            }
        }
        for db in [-18.0f32, -6.0, 6.0, 18.0] {
            for (set, hz) in [(0, 40.0), (1, 700.0), (2, 12000.0)] {
                let over = (hz / key_hz(24.0) as f64).round() * key_hz(24.0) as f64;
                let mut b = only_body(|_| {});
                [&mut b.sound.bass, &mut b.sound.middle, &mut b.sound.treble][set].clone_from(&db);
                let g = gain_at(&b, &only_body(|_| {}), 24, if set == 0 { over } else { over });
                assert!((g - db).abs() < 0.6, "{set} {db}: {g}");
            }
        }
        for db in [-20.0f32, -6.0, 6.0] {
            for which in 0..3 {
                let mut b = Bass::default();
                [&mut b.sound.sub_level, &mut b.sound.body_level, &mut b.sound.level][which].clone_from(&db);
                let run = |b: &Bass| {
                    let [x, y] = both(b, &[(0.0, hit(36, 3.0))], 1.0);
                    let x: Vec<f32> = if which == 0 { y } else { x }.iter().map(|f| f[0]).collect();
                    to_db(rms(&x[24000..]))
                };
                assert!((run(&b) - run(&Bass::default()) - db).abs() < 0.1, "{which} {db}");
            }
        }
    }

    #[test]
    fn the_low_layer_stays_clean() {
        let mut b = Bass::default();
        let run = |b: &Bass| {
            let [_, y] = both(b, &[(0.0, hit(36, 3.0))], 1.0);
            y.iter().map(|f| f[0]).collect::<Vec<_>>()
        };
        let low = |b: &Bass| {
            let x = mono(b, &[(0.0, hit(36, 3.0))], 1.5);
            to_db(at_hz(&x[24000..], key_hz(36.0) as f64))
        };
        let (plain, sum) = (run(&b), low(&b));
        for c in Character::ALL {
            b.set_character(*c);
            (b.sound.drive, b.sound.drive_before, b.sound.resonance) = (48.0, 48.0, 0.8);
            assert_eq!(run(&b), plain, "nothing in the body reaches the low layer");
            assert!((low(&b) - sum).abs() < 1.0, "{c:?}: {} against {sum}", low(&b));
        }
    }

    #[test]
    fn the_characters_are_about_as_loud_and_not_the_same() {
        let mut seen = vec![];
        for (cutoff, resonance, drive) in [(18000.0, 0.0, 0.0), (18000.0, 0.0, 12.0), (18000.0, 0.0, 30.0), (900.0, 0.1, 0.0), (500.0, 0.6, 12.0), (3000.0, 0.3, 24.0)] {
            let mut all: Vec<Vec<f32>> = vec![];
            let mut loud = vec![];
            for c in Character::ALL {
                let mut b = only_body(|s| (s.cutoff, s.resonance, s.drive, s.mix) = (cutoff, resonance, drive, 0.5));
                b.sound.detune = 0.0;
                b.set_character(*c);
                let x = mono(&b, &[(0.0, hit(36, 3.0))], 1.0);
                loud.push(to_db(rms(&x[24000..])));
                all.push(x);
            }
            seen.push((loud.clone(), all));
            eprintln!("{cutoff} {resonance} {drive}: {loud:.1?}");
        }
        for (loud, all) in seen {
            for i in 1..4 {
                assert!((loud[i] - loud[0]).abs() < 1.0, "{loud:?}");
                let gain = db(loud[0] - loud[i]);
                let apart: Vec<f32> = all[i].iter().zip(&all[0]).map(|(a, b)| a * gain - b).collect();
                assert!(to_db(rms(&apart[24000..])) - loud[0] > -30.0, "{i} sounds like clean");
            }
        }
    }

    #[test]
    fn envelopes_last_as_long_as_they_say() {
        for secs in [0.02f32, 0.2, 1.0] {
            let mut b = Bass::default();
            b.sound.body_level = SILENT;
            // A constant to look at: a very high sub would do, but its size over time is what counts.
            let level = |x: &[f32], t: f32| {
                let i = (t * RATE) as usize + WAIT;
                x[i.saturating_sub(24)..(i + 24).min(x.len())].iter().fold(0.0f32, |m, v| m.max(v.abs()))
            };
            let (key, full) = (108, 0.5);
            b.sound.attack = secs;
            let x = mono(&b, &[(0.0, hit(key, 3.0))], 2.0);
            let to = x.iter().position(|v| v.abs() > full * 0.99).unwrap() as f32 / RATE;
            assert!((to - secs * 0.99).abs() < (secs * 0.02).max(0.001), "attack {secs}: {to}");
            (b.sound.attack, b.sound.decay, b.sound.sustain) = (0.001, secs, 0.0);
            let x = mono(&b, &[(0.0, hit(key, 3.0))], 2.0);
            let end = x.iter().rposition(|v| v.abs() > full * 0.001).unwrap() as f32 / RATE;
            assert!((end - secs).abs() < (secs * 0.03).max(0.0015), "decay {secs}: {end}");
            assert!((level(&x, 0.001 + secs * 0.2) - full * fall(0.2)).abs() < 0.02, "its curve");
            (b.sound.sustain, b.sound.release) = (1.0, secs);
            let x = mono(&b, &[(0.0, hit(key, 0.5))], 2.0);
            let end = x.iter().rposition(|v| v.abs() > full * 0.001).unwrap() as f32 / RATE - 0.5;
            assert!((end - secs).abs() < (secs * 0.03).max(0.0015), "release {secs}: {end}");
        }
    }

    #[test]
    fn overlapping_notes_slide_and_others_start_afresh() {
        let mut b = Bass::default();
        (b.sound.body_level, b.sound.decay, b.sound.sustain, b.sound.glide) = (SILENT, 0.6, 0.0, 0.1);
        let x = mono(&b, &[(0.0, hit(60, 0.5)), (0.4, hit(72, 0.5))], 1.0);
        assert!(rms(&x[36000..40000]) < 0.01, "the envelope went on");
        b.sound.sustain = 1.0;
        let x = mono(&b, &[(0.0, hit(60, 0.5)), (0.4, hit(72, 2.0))], 2.0);
        let hz = pitch(&x[30000..], key_hz(72.0) as f64);
        assert!(cents(hz, key_hz(72.0) as f64).abs() < 1.0);
        let mid = pitch(&x[(0.44 * RATE) as usize..(0.46 * RATE) as usize], key_hz(66.0) as f64);
        assert!(cents(mid, key_hz(66.0) as f64).abs() < 60.0, "half way after half the time: {mid}");
        // Back to the first when the second is let go.
        let x = mono(&b, &[(0.0, hit(60, 3.0)), (0.4, hit(72, 0.3))], 2.0);
        assert!(cents(pitch(&x[48000..], key_hz(60.0) as f64), key_hz(60.0) as f64).abs() < 1.0);
        // One right after the other does not overlap.
        (b.sound.decay, b.sound.sustain) = (0.2, 0.0);
        let x = mono(&b, &[(0.0, hit(60, 0.5)), (0.5, hit(60, 0.5))], 1.0);
        assert!(rms(&x[24100..26000]) > 0.2);
    }

    #[test]
    fn nothing_clicks_or_blows_up() {
        for body in BassBody::ALL {
            for filter in BassFilter::ALL {
                for c in Character::ALL {
                    let mut b = Bass::default();
                    b.set_character(*c);
                    let s = &mut b.sound;
                    (s.body, s.filter, s.resonance, s.drive, s.drive_before, s.copies) = (*body, *filter, 1.0, 48.0, 30.0, 8.0);
                    (s.noise, s.open, s.accent, s.wobble, s.bass, s.treble) = (0.0, 6.0, 1.0, 6.0, 18.0, 18.0);
                    b.motion.lfo[0].sync = false;
                    b.motion.lfo[0].rate = 50.0;
                    let x = mono(&b, &[(0.0, hit(24, 0.1)), (0.08, hit(96, 0.1)), (0.2, hit(36, 0.1))], 0.5);
                    assert!(x.iter().all(|v| v.is_finite() && v.abs() < 60.0), "{body:?} {filter:?} {c:?}");
                    assert!(x[22000..].iter().all(|v| v.abs() < 1e-3), "{body:?} {filter:?} {c:?} ends");
                }
            }
        }
        // The low layer never jumps, however the notes fall.
        let mut b = Bass::default();
        b.sound.body_level = SILENT;
        for cut in 0..40 {
            let t = 0.1 + cut as f64 * 0.0007;
            let x = mono(&b, &[(0.0, hit(36, t)), (t, hit(43, 0.1)), (t + 0.05, hit(31, 0.02))], 0.4);
            let jump = x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(jump < 0.012, "{cut}: {jump}");
        }
    }

    #[test]
    fn wobbles_and_links_turn_knobs() {
        let mut b = Bass::default();
        b.sound.body_level = SILENT;
        b.motion.lfo[1].shape = Shape::Square;
        b.motion.links.push(crate::motion::Link { from: Source::Lfo2, by: Source::Always, to: "level".into(), amount: 1.0 });
        // A beat is 24 ticks a step times 4, so 96 / 0.004 frames.
        let x = mono(&b, &[(0.0, hit(60, 3.0))], 1.0);
        assert!(rms(&x[2000..11000]) > 10.0 * rms(&x[13000..23000]), "loud, then quiet");
        let (at, _) = (11900..12100).map(|i| (i, x[i].abs().max(x[i + 1].abs()))).find(|v| rms(&x[v.0..v.0 + 100]) < 0.1).unwrap();
        assert!((at as i32 - 12000).abs() < 48, "within a thousandth of a second: {at}");
        // A macro at nothing scales it away.
        b.motion.links[0].by = Source::Macro1;
        let y = mono(&b, &[(0.0, hit(60, 3.0))], 1.0);
        assert!((rms(&y[2000..11000]) - rms(&y[13000..23000])).abs() < 0.01);
    }

    #[test]
    fn patterns_keep_time_and_follow_the_key() {
        let mut b = Bass::default();
        (b.sound.body_level, b.sound.release) = (SILENT, 0.005);
        b.line.mode = PlayMode::Pattern;
        *b.riff_mut(0) = Riff::read("0 - 12~ 0!").unwrap();
        let step = 24.0 / TICKS as f32;
        let x = mono(&b, &[(0.0, hit(48, 3.0))], 1.0);
        let loud = |from: f32, to: f32| rms(&x[(from * step) as usize..(to * step) as usize]);
        assert!(loud(0.1, 0.45) > 0.2 && loud(0.6, 0.95) < 0.01, "half a step");
        assert!(loud(1.1, 1.9) < 0.01, "a rest");
        assert!(loud(2.1, 2.9) > 0.2 && loud(3.1, 3.4) > 0.2, "a slide fills its step");
        let hz = pitch(&x[(2.1 * step) as usize..(3.0 * step) as usize], key_hz(60.0) as f64);
        assert!(cents(hz, key_hz(60.0) as f64).abs() < 5.0);
        let starts = |x: &[f32]| (1..x.len()).filter(|i| x[*i] != 0.0 && x[i.saturating_sub(60)..*i].iter().all(|v| *v == 0.0)).collect::<Vec<_>>();
        let s = starts(&x);
        let want = [2.0, 4.0, 6.0].map(|n| (n * step) as i32 + WAIT as i32);
        for w in want {
            assert!(s.iter().any(|a| (*a as i32 - w).abs() <= 3), "{w}: {s:?}");
        }
        // Up through a chord and round again.
        b.line.mode = PlayMode::Arp;
        b.patterns.clear();
        b.line.octaves = 2.0;
        let x = mono(&b, &[(0.0, hit(55, 3.0)), (0.0, hit(48, 3.0))], 1.0);
        for (i, key) in [48.0, 55.0, 60.0, 67.0, 48.0].into_iter().enumerate() {
            let at = i as f32 * step;
            let hz = pitch(&x[(at + 0.02 * step) as usize..(at + 0.48 * step) as usize], key_hz(key) as f64);
            assert!(cents(hz, key_hz(key) as f64).abs() < 10.0, "{i}: {hz}");
        }
    }

    #[test]
    fn each_note_sweeps_its_own_way() {
        // At the tempo of these tests a step is STEP ticks; how long that is in frames:
        let mut b = only_body(|s| (s.cutoff, s.sweep_filter, s.sweep_pitch) = (300.0, 3.0, 12.0));
        b.sound.mix = 0.0;
        let step = STEP as f64 / beat().ticks;
        let feel = |sweep| Feel { sweep, ..Feel::default() };
        let long = 4.0 * step / 48000.0;
        let play = |b: &Bass, sweep| mono(b, &[(0.0, Hit { feel: feel(sweep), ..hit(36, long) })], long);
        // The pitch halfway, counted from the crossings, as the filter hardly shows in them.
        let hz = |x: &[f32]| x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f64 * 48000.0 / x.len() as f64;
        let part = |x: &[f32], a: f64, z: f64| hz(&x[(a * step) as usize..(z * step) as usize]);
        b.sound.sweep_filter = 0.0;
        let base = key_hz(36.0) as f64;
        for (sweep, early, late) in [(2.0, 1.0, 2.0), (-2.0, 2.0, 1.0), (0.0, 1.0, 1.0)] {
            let x = play(&b, sweep);
            let (e, l) = (part(&x, 0.0, 0.7) / base, part(&x, 2.5, 3.8) / base);
            assert!((e - early).abs() < 0.35 && (l - late).abs() < 0.12, "{sweep}: {e} {l}");
        }
        // A bend arrives at the end of the note.
        let bend = |by| mono(&b, &[(0.0, Hit { feel: Feel { bend: by, ..Feel::default() }, ..hit(36, 4.0 * long) })], 4.0 * long);
        for by in [7.0f32, -1.0, -0.5] {
            let x = bend(by);
            let n = x.len();
            // The middle of the last eighth of the note, where 15/16 of the bend is over.
            let want = key_hz(36.0 + by * 15.0 / 16.0) as f64;
            let got = pitch(&x[n * 7 / 8..n], want);
            assert!(cents(got, want).abs() < 12.0, "{by}: {got} for {want}");
        }
        // The filter: brighter where it is up.
        (b.sound.sweep_filter, b.sound.sweep_pitch) = (3.0, 0.0);
        let bright = |x: &[f32]| rms(&x.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>()) / rms(x);
        let ends = |x: Vec<f32>| {
            let n = (0.6 * step) as usize;
            (bright(&x[..n]), bright(&x[x.len() - 3 * n..x.len() - n]))
        };
        let ((a, z), (c, d)) = (ends(play(&b, 3.5)), ends(play(&b, -3.5)));
        assert!(z > a * 1.5 && c > d * 1.5, "{a} {z} {c} {d}");
        // A round sweep opens and closes again, both ways, and the low layer can stay on its note.
        b.sound.sweep_round = 1.0;
        let len = 2.0 * long;
        for sweep in [1.0, -1.0] {
            let x = mono(&b, &[(0.0, Hit { feel: feel(sweep), ..hit(36, len) })], len);
            let n = (0.3 * step) as usize;
            let tops: Vec<f32> = [0.05, 0.85, 1.9].map(|at| bright(&x[(at * step) as usize..][..n])).to_vec();
            assert!(tops[1] > 1.3 * tops[0] && tops[1] > 1.3 * tops[2], "{sweep}: {tops:?}");
        }
        b.sound.sweep_round = 0.0;
        // A step pattern does the same without any sweep of the note itself.
        b.line.mode = PlayMode::Pattern;
        b.patterns = vec![crate::bass::Riff::read("0^1:1 0v0.5:1 0v0.5:1 -").unwrap()];
        let with = play(&b, 0.0);
        b.sound.sweep_filter = 0.0;
        assert!(with != play(&b, 0.0));
    }

    #[test]
    fn every_knob_does_something() {
        let mut base = Bass::default();
        base.set_character(Character::Clean);
        let s = &mut base.sound;
        (s.accent, s.open, s.dip, s.noise, s.copies, s.detune, s.sustain) = (0.5, 1.0, 0.0, -30.0, 3.0, 10.0, 0.5);
        let bent = Feel { sweep: 1.0, ..Feel::default() };
        let run = |b: &Bass| mono(b, &[(0.0, Hit { vel: 0.95, feel: bent, ..hit(43, 0.2) }), (0.1, Hit { vel: 0.6, ..hit(36, 0.2) })], 0.45);
        let names: Vec<String> = BassSound::describe().as_object().unwrap().iter().filter(|x| x.1.get("from").is_some()).map(|x| x.0.clone()).collect();
        for n in names {
            let mut b = base.clone();
            if n.starts_with("fm") {
                b.sound.body = BassBody::Fm;
            }
            if n.starts_with("guitar") {
                b.sound.body = BassBody::Guitar;
            }
            if n == "pulse" {
                b.sound.blend = 1.0;
            }
            if n.starts_with("dip") {
                continue; // happens in the engine
            }
            let old = run(&b);
            let (v, r) = b.knob(&n).unwrap();
            *v = if *v < (r.lo + r.hi) / 2.0 { r.hi } else { r.lo };
            assert!(run(&b) != old, "{n}");
        }
    }
}
