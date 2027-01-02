//! The Strings, guitar and keys instrument. One player per channel. It lays chords over the strings, strums them,
//! gives each note its sound and sends all of them through one body, one amplifier and the effects. Nothing here
//! allocates after construction.

use super::bass::{Beat, Curve, Halve, Held as Down, Hit, Wave1, arp_place, bend, soft, swept};
use super::*;
use crate::bass::{Character, PATTERNS, PlayMode, SILENT};
use crate::motion::{ENVS, Env, LFOS, MAX_LINKS, SOURCES, Source};
use crate::strings_keys::*;
use board::{Amp, Board, Rotary};
use string::Strings;

mod board;
pub use board::curve;
mod string;

const HELD: usize = 24;
const QUEUE: usize = 64;
/// How many more notes there are than can sound at once, so that those that give way can fade out.
const SPARE: usize = 8;
const COMB: usize = 8192;
/// The most notes that one chord comes to.
const CHORD: usize = 24;
/// What a note is to the others that began with it.
const COPIES: u8 = 3;

/// A link with its knob already found.
#[derive(Clone, Copy)]
struct Pull {
    from: Source,
    by: Source,
    spot: Spot,
    amount: f32,
}
/// The links of a stretch of sound, sorted by what they turn.
struct Pulls {
    list: [Option<Pull>; MAX_LINKS],
    after: [Option<Pull>; MAX_LINKS],
    n: usize,
    shared: usize,
    moves: bool,
    effects: bool,
}
impl Pulls {
    fn new(core: &StringsKeys) -> Pulls {
        let mut p = Pulls { list: [None; MAX_LINKS], after: [None; MAX_LINKS], n: 0, shared: 0, moves: false, effects: false };
        for l in core.motion.links.iter().take(MAX_LINKS) {
            let pull = |spot| Some(Pull { from: l.from, by: l.by, spot, amount: l.amount });
            if let Some(spot) = Knobs::find(&l.to) {
                p.list[p.n] = pull(spot);
                p.n += 1;
            } else if let Some(spot) = Shared::find(&l.to) {
                p.after[p.shared] = pull(spot);
                p.shared += 1;
            } else if l.to.starts_with("lfo") || l.to.starts_with("env") {
                p.moves = true;
            } else {
                p.effects = true;
            }
        }
        p
    }
    fn turn(list: &[Option<Pull>], now: &[f32; SOURCES], mut at: impl FnMut(Spot, &dyn Fn(&mut f32, Range))) {
        for l in list.iter().flatten() {
            let by = now[l.from as usize] * now[l.by as usize] * l.amount;
            if by != 0.0 {
                at(l.spot, &|v, r| *v = r.real(r.height(*v) + by).clamp(r.lo, r.hi));
            }
        }
    }
    fn notes(&self, k: &mut Knobs, now: &[f32; SOURCES]) {
        Pulls::turn(&self.list[..self.n], now, |s, f| if let Some((v, r)) = k.at(s) { f(v, r) });
    }
    fn shared(&self, k: &mut Shared, now: &[f32; SOURCES]) {
        Pulls::turn(&self.after[..self.shared], now, |s, f| if let Some((v, r)) = k.at(s) { f(v, r) });
    }
}

/// A short noise of the hands.
#[derive(Clone, Copy, Default)]
struct Burst {
    amp: f32,
    keep: f32,
    hz: f32,
}

/// One sounding note.
struct Note {
    on: bool,
    /// Frames until it begins.
    wait: usize,
    key: u8,
    /// Which note of its chord it is, for steps that slide, and which string it is on.
    lane: u8,
    string: i8,
    /// 0 is the note itself, 1 the second player's, 2 the harmony.
    copy: u8,
    stepped: bool,
    live: bool,
    gate: bool,
    /// Ticks until it is let go. Endless for held keys.
    left: f64,
    /// Which chord it belongs to, for `latch`.
    batch: u64,
    age: u64,
    vel: f32,
    accent: bool,
    feel: Feel,
    art: Art,
    side: f32,
    /// Its own volume and tuning on top of everything, in dB and semitones.
    more: f32,
    fine: f32,
    pitch: f32,
    goal: f32,
    slide: f32,
    since: f32,
    off: f32,
    swept: f32,
    bent: f64,
    span: f64,
    random: f32,
    vibrato: f32,
    volume: Curve,
    env: [Curve; ENVS],
    lfo: [Wave1; LFOS],
    now: [f32; SOURCES],
    amp: [f32; 2],
    kill: f32,
    kill_by: f32,
    voice: Voice,
    made: Instrument,
    strings: Strings,
    burst: Burst,
    squeak: f32,
    hiss: [Svf; 2],
    comb: Vec<[f32; 2]>,
    comb_at: usize,
    comb_used: bool,
    comb_back: f32,
    coil: [Svf; 2],
    color: [Svf; 2],
    old: [[f32; 2]; 2],
    rng: Rng,
}

struct Around<'a> {
    core: &'a StringsKeys,
    pulls: &'a Pulls,
    play: &'a Beat,
    /// The wobbles that never start over, which all notes share.
    lfo: &'a [f32; LFOS],
}

/// A number from -1 to 1 that is always the same for a key.
fn quirk(key: u8) -> f32 {
    let mut r = Rng((key as u32 + 7).wrapping_mul(2_654_435_761) | 1);
    r.next();
    r.next()
}

/// How a way of playing changes the settings.
fn articulate(k: &mut Knobs, art: Art, off: bool) {
    let p = k.play;
    let (s, h, o, w) = (&mut k.struck, &mut k.held, &mut k.organ, &mut k.string);
    match art {
        Art::Plain | Art::SlideIn => {}
        Art::Muted => {
            let m = p.mute;
            s.damping = (s.damping + 0.28 + 0.5 * m).min(1.0);
            s.ring *= 0.6 - 0.45 * m;
            s.release = s.release.min(0.08);
            h.tone *= 1.0 - 0.5 * m;
            h.dynamics *= 1.0 - 0.3 * m;
            h.breath *= 1.0 + m;
            o.tone *= 1.0 - 0.6 * m;
            for d in [&mut w.decay, &mut w.decay_2] {
                *d *= 0.25 * 0.12f32.powf(m);
            }
            for d in [&mut w.high_decay, &mut w.high_decay_2] {
                *d *= 0.16 * 0.1f32.powf(m);
            }
            w.high_cut *= 1.0 - 0.4 * m;
        }
        Art::Dead => {
            (s.damping, s.ring, s.release) = (1.0, 0.05, 0.03);
            s.knock = (s.knock * 1.8).min(4.0);
            (h.breath, h.dynamics, h.release) = ((h.breath * 4.0).min(6.0), 0.05, 0.03);
            (o.click, o.tone) = (1.0, o.tone * 0.4);
            (w.decay, w.high_decay, w.decay_2, w.high_decay_2) = (0.05, 0.02, 0.05, 0.02);
        }
        Art::Harmonic => {
            s.ring = (s.ring * 1.3).min(6.0);
            s.knock *= 0.6;
            h.tone *= 0.7;
            h.breath *= 1.6;
        }
        Art::Slap => {
            s.position = 0.08;
            s.tone = (s.tone + 0.28).min(1.0);
            s.knock = (s.knock * 2.5 + 0.5).min(4.0);
            (h.accent, h.chiff) = (1.0, (h.chiff * 3.0 + 1.0).min(6.0));
            (o.percussion, o.click) = (1.0, 1.0);
            (w.at, w.buzz) = (0.05, (w.buzz + 0.35).min(1.0));
            w.high_cut = (w.high_cut * 2.5).min(20000.0);
        }
        Art::Tap => {
            s.knock *= 0.3;
            s.position = 0.3;
            s.tone *= 0.85;
            h.attack *= 0.4;
            h.dynamics *= 0.7;
            o.click *= 0.2;
            o.tone *= 0.8;
            (w.at, w.pluck) = (0.4, w.pluck - 3.0);
            w.high_cut *= 0.6;
        }
        Art::Short => {
            s.release = s.release.min(0.07);
            h.release = h.release.min(0.07);
            h.attack *= 0.6;
            o.release = o.release.min(0.03);
            w.release = w.release.min(0.07);
        }
        Art::Marked => {
            s.tone = (s.tone + 0.08).min(1.0);
            h.accent = 1.0;
            h.attack *= 0.7;
            o.percussion = o.percussion.max(0.6);
        }
        Art::Tremolo => {
            s.roll = p.tremolo_rate;
            (h.tremolo, h.trem_rate) = (h.tremolo.max(0.9), p.tremolo_rate);
        }
        Art::Swell => {
            k.sound.attack = p.swell_time;
            s.knock *= 0.2;
        }
        Art::Fall => {
            if off {
                for r in [&mut s.release, &mut h.release, &mut o.release, &mut w.release] {
                    *r = r.max(0.45);
                }
            }
        }
    }
}
/// After how many seconds a way of playing lets go by itself.
fn short(art: Art) -> f32 {
    match art {
        Art::Short => 0.11,
        Art::Dead => 0.06,
        _ => f32::INFINITY,
    }
}

/// What each character makes of a note before the pickup. The numbers make them about equally loud.
fn tint(c: Character, v: f32, old: &mut [f32; 2], leak: f32, dull: f32, edge: f32) -> f32 {
    const UP: f32 = 4.0;
    match c {
        Character::Clean => v,
        // Uneven, as valves are, which adds the octave.
        Character::Warm => {
            let x = v * UP;
            ((x + 0.45).tanh() - 0.421_899) / UP * 1.16
        }
        // It sags towards the middle, gives way early and loses its edge.
        Character::Vintage => {
            let x = v * UP;
            old[0] += (x - old[0]) * leak;
            old[1] += (soft((x - old[0]) * 1.5, 1.0) - old[1]) * dull;
            old[1] / UP
        }
        // The edge comes forward and loud parts are cut.
        Character::Aggressive => {
            let x = v * UP;
            old[0] += (x - old[0]) * edge;
            let y = x + (x - old[0]) * 1.3;
            (y - 0.148 * y.clamp(-1.5, 1.5).powi(3)).clamp(-1.0, 1.0) / UP
        }
    }
}

impl Note {
    fn new(i: u32) -> Note {
        Note {
            on: false,
            wait: 0,
            key: 0,
            lane: 0,
            string: -1,
            copy: 0,
            stepped: false,
            live: false,
            gate: false,
            left: 0.0,
            batch: 0,
            age: 0,
            vel: 0.0,
            accent: false,
            feel: Feel::default(),
            art: Art::Plain,
            side: 0.0,
            more: 0.0,
            fine: 0.0,
            pitch: 60.0,
            goal: 60.0,
            slide: 0.0,
            since: 0.0,
            off: 0.0,
            swept: 0.0,
            bent: 0.0,
            span: 1.0,
            random: 0.0,
            vibrato: 0.0,
            volume: Curve::default(),
            env: Default::default(),
            lfo: Default::default(),
            now: [0.0; SOURCES],
            amp: [0.0; 2],
            kill: 1.0,
            kill_by: 0.005,
            voice: Voice::ready(),
            made: Instrument::Struck(Struck::default()),
            strings: Strings::new(),
            burst: Burst::default(),
            squeak: 0.0,
            hiss: Default::default(),
            comb: vec![[0.0; 2]; COMB],
            comb_at: 0,
            comb_used: false,
            comb_back: 0.0,
            coil: Default::default(),
            color: Default::default(),
            old: [[0.0; 2]; 2],
            rng: Note::seed(i),
        }
    }
    fn seed(i: u32) -> Rng {
        Rng(0x57A1_265E ^ (i + 1).wrapping_mul(2_654_435_761) | 1)
    }
    /// Starts everything. From silence it starts the sound from nothing too.
    fn begin(&mut self, core: &StringsKeys) {
        (self.since, self.off) = (0.0, 0.0);
        self.random = self.rng.next() * 0.5 + 0.5;
        let anew = !self.on;
        if anew {
            (self.vibrato, self.amp) = (0.0, [0.0; 2]);
            (self.volume, self.env, self.now) = Default::default();
            self.now[Source::Sweep as usize] = if self.feel.sweep < 0.0 && core.knobs.sound.sweep_round == 0.0 { 1.0 } else { 0.0 };
            (self.hiss, self.coil, self.color, self.old, self.squeak, self.comb_back) = Default::default();
            if std::mem::take(&mut self.comb_used) {
                self.comb.fill([0.0; 2]);
            }
            for w in &mut self.lfo {
                *w = Wave1 { at: 0.0, rnd: [self.rng.next(), self.rng.next()] };
            }
        }
        self.volume.start();
        self.env.iter_mut().for_each(Curve::start);
        for (w, l) in self.lfo.iter_mut().zip(&core.motion.lfo) {
            if !l.free {
                w.at = 0.0;
            }
        }
        if core.knobs.sound.engine == Engine::String {
            self.strings.begin(anew);
            self.voice.active = false;
        } else {
            let seed = (self.rng.next().abs() * 1e6) as u64;
            self.voice.start(0, self.key, self.vel, f64::INFINITY, 0, seed);
            self.voice.feel = Feel { release: self.feel.release, ..Feel::default() };
            self.voice.harmonic = if self.art == Art::Harmonic { core.knobs.play.harmonic.round() } else { 0.0 };
        }
        let p = &core.knobs.play;
        self.burst = Burst::default();
        if p.pick_noise > SILENT || p.fret_noise > SILENT {
            // Whichever is louder says how it sounds.
            let pick = p.pick_noise >= p.fret_noise;
            self.burst = Burst { amp: db(p.pick_noise.max(p.fret_noise)) * self.vel, keep: if pick { 0.004 } else { 0.014 }, hz: if pick { 4200.0 } else { 1500.0 } };
        }
        (self.on, self.gate, self.kill) = (true, true, 1.0);
    }
    fn look(&mut self, core: &StringsKeys) {
        let m = &core.motion;
        self.now[Source::Always as usize] = 1.0;
        self.now[Source::Macro1 as usize..][..m.macros.len()].copy_from_slice(&m.macros);
        self.now[Source::PadX as usize] = m.pad[0];
        self.now[Source::PadY as usize] = m.pad[1];
        self.now[Source::Velocity as usize] = self.vel;
        self.now[Source::Key as usize] = ((self.pitch - 24.0) / 72.0).clamp(0.0, 1.0);
        self.now[Source::Accent as usize] = self.accent as u8 as f32;
        self.now[Source::Random as usize] = self.random;
    }
    fn fade_out(&mut self, secs: f32) {
        if self.kill >= 1.0 {
            (self.kill, self.kill_by) = (0.999, secs);
        }
    }

    /// Adds at most `SLICE` frames in which nothing starts or ends.
    fn stretch(&mut self, out: &mut [[f32; 2]], at: &Around) {
        let core = at.core;
        let (n, rate) = (out.len(), at.play.rate);
        let dt = n as f32 / rate;
        let ticks = at.play.ticks * n as f64;
        self.look(core);
        if self.since > short(self.art) {
            self.gate = false;
        }
        let off = !self.gate;
        let mut k = core.knobs;
        if at.pulls.n > 0 {
            at.pulls.notes(&mut k, &self.now);
        }
        articulate(&mut k, self.art, off);
        if off {
            if !self.volume.off {
                let p = &k.play;
                if p.release_noise > SILENT {
                    self.burst = Burst { amp: db(p.release_noise) * (0.4 + 0.6 * self.vel), keep: 0.022, hz: 1100.0 };
                }
                self.voice.gate = 0.0;
            }
            self.volume.stop();
            self.env.iter_mut().for_each(Curve::stop);
            self.off += dt;
        }
        // The instrument fades out by itself, so the volume stays where it was.
        let release = match k.sound.engine {
            Engine::Struck => k.struck.release,
            Engine::Held => k.held.release,
            Engine::Organ => k.organ.release,
            Engine::String => k.string.release,
        } * self.feel.release;
        let s = &k.sound;
        self.volume.step(&Env { attack: s.attack, decay: s.decay, sustain: s.sustain, release: release.clamp(0.005, 60.0), ..Env::default() }, dt);
        self.now[Source::Volume as usize] = self.volume.now;
        self.now[Source::Filter as usize] = self.volume.now;
        let (envs, lfos) = if at.pulls.moves { core.motion.bent(&self.now) } else { (core.motion.env, core.motion.lfo) };
        for (i, (c, e)) in self.env.iter_mut().zip(&envs).enumerate() {
            self.now[Source::Env1 as usize + i] = c.step(e, dt);
        }
        for (i, (w, l)) in self.lfo.iter_mut().zip(&lfos).enumerate() {
            self.now[Source::Lfo1 as usize + i] = if l.free {
                at.lfo[i] * if l.rise > 0.0 { (self.since / l.rise).min(1.0) } else { 1.0 }
            } else {
                w.step(l, dt, ticks, self.since, &mut self.rng)
            };
        }
        self.swept += ticks as f32 / STEP as f32;
        self.bent = (self.bent + ticks / self.span.max(1.0)).min(1.0);
        let goal = swept(self.feel.sweep, self.swept, s.sweep_round);
        let up = &mut self.now[Source::Sweep as usize];
        *up += (goal - *up).clamp(-dt / 0.005, dt / 0.005);
        let up = *up;

        // The pitch, in the middle of the stretch.
        let far = self.slide * n as f32;
        let from = self.pitch;
        self.pitch += (self.goal - self.pitch).clamp(-far, far);
        let moving = (self.pitch - from).abs() / dt;
        let on_key = (from + self.pitch) * 0.5;
        let mut key = on_key + at.play.pitch + s.tune + self.fine + s.sweep_pitch * up + self.feel.bend * self.bent as f32;
        key += s.key_stretch / 100.0 * ((on_key - 60.0) / 48.0).clamp(-1.25, 1.25) + s.key_mistune / 100.0 * quirk(self.key);
        if s.vibrato > 0.0 {
            let ready = if s.vibrato_delay > 0.0 { ((self.since - s.vibrato_delay) / 0.3).clamp(0.0, 1.0) } else { 1.0 };
            key += (self.vibrato * TAU).sin() * s.vibrato / 100.0 * ready;
            self.vibrato = (self.vibrato + s.vibrato_rate * dt).fract();
        }
        if self.art == Art::Fall && off {
            key -= k.play.fall_by * (self.off / 0.4).min(1.5);
        }
        if self.art == Art::Harmonic && matches!(s.engine, Engine::Held | Engine::Organ | Engine::String) {
            key += 12.0 * k.play.harmonic.round().log2();
        }
        // How long it rings, against the middle of the keyboard.
        let octaves = (on_key - 60.0) / 12.0;

        // The instrument itself.
        let mut buf = [[0.0f32; 2]; SLICE];
        let y = &mut buf[..n];
        let alive = if s.engine == Engine::String {
            let natural = 2f32.powf(-0.5 * octaves * (1.0 - s.key_even)).clamp(0.1, 6.0);
            let again = if self.art == Art::Tremolo { k.play.tremolo_rate } else { 0.0 };
            self.strings.run(y, &k.string, key_hz(key), self.vel, off.then_some(self.off), release, natural, again, rate, &mut self.rng)
        } else {
            k.struck.ring = (k.struck.ring * 2f32.powf(0.55 * octaves * s.key_even)).clamp(0.02, 40.0);
            match s.engine {
                Engine::Struck => self.made = Instrument::Struck(k.struck),
                Engine::Held => self.made = Instrument::Held(k.held),
                _ => self.made = Instrument::Organ(k.organ),
            }
            (self.voice.pitch, self.voice.goal, self.voice.slide) = (key, key, 0.0);
            self.voice.render(y, &Play { ins: &self.made, sample: None, rate, ticks: 1.0, pitch: 0.0 });
            if self.art == Art::Tremolo && s.engine == Engine::Organ {
                let g = 0.5 + 0.5 * (self.since * k.play.tremolo_rate * TAU).cos();
                y.iter_mut().for_each(|v| *v = v.map(|x| x * g));
            }
            self.voice.active
        };
        self.since += dt;

        // The hands.
        if k.play.slide_noise > SILENT {
            let to = db(k.play.slide_noise) * (moving / 40.0).min(1.0);
            self.squeak += (to - self.squeak) * (dt / 0.01).min(1.0);
        }
        let noisy = self.burst.amp > 1e-5 || self.squeak > 1e-5;
        if noisy {
            let (g, h) = (svf_g(self.burst.hz.max(200.0), rate), svf_g(2600.0 + moving * 20.0, rate));
            let keep = (-1.0 / (self.burst.keep.max(0.001) * rate)).exp();
            for v in y.iter_mut() {
                let x = self.rng.next();
                let z = self.hiss[0].run(x * self.burst.amp, g, 0.9).1 + self.hiss[1].run(x * self.squeak, h, 0.35).1 * 0.35;
                self.burst.amp *= keep;
                *v = [v[0] + z * 0.5, v[1] + z * 0.5];
            }
        }

        // The character, then the pickup.
        if s.tone_character != Character::Clean {
            let slow = |hz: f32| 1.0 - (-TAU * hz / rate).exp();
            let (leak, dull, edge) = (slow(70.0), slow(3800.0), slow(1500.0));
            for v in y.iter_mut() {
                for c in 0..2 {
                    v[c] = tint(s.tone_character, v[c], &mut self.old[c], leak, dull, edge);
                }
            }
        }
        self.pickup(y, &k, on_key, key, rate);

        // How loud and where.
        if self.kill < 1.0 {
            self.kill = (self.kill - dt / self.kill_by).max(0.0);
        }
        let held = if self.volume.off { self.volume.from } else { self.volume.now };
        let accent = if self.accent { s.accent } else { 0.0 };
        let natural = match s.engine {
            Engine::Held => 0.1 + 0.9 * self.vel.powf(1.3),
            Engine::Organ => self.vel.sqrt(),
            _ => self.vel,
        };
        // The modelled string does not get quieter by itself.
        let own = if s.engine == Engine::String { self.vel } else { 1.0 };
        let mut gain = held * self.kill.min(1.0) * own * natural.max(0.02).powf(s.velocity - 1.0) * (1.0 + accent);
        // The volume itself comes after the amplifier. Here is only what a link adds, which does drive it.
        gain *= db(s.level - core.knobs.sound.level + self.more - s.key_soften * 12.0 * ((on_key - 60.0) / 48.0).max(0.0));
        if self.art == Art::Marked {
            gain *= 1.25;
        }
        let spread = s.key_spread * ((on_key - 60.0) / 36.0).clamp(-1.0, 1.0);
        let pan = (self.feel.pan + self.side + spread).clamp(-1.0, 1.0);
        let to = [gain * (1.0 - pan.max(0.0)), gain * (1.0 + pan.min(0.0))];
        let from = std::mem::replace(&mut self.amp, to);
        // A pluck begins at once, so there is nothing to smooth when the note is new and has no fade-in.
        let from = if self.since <= dt * 1.01 && s.attack <= 0.001 { to } else { from };
        let per = 1.0 / n as f32;
        for (i, (o, v)) in out.iter_mut().zip(y.iter()).enumerate() {
            let t = (i + 1) as f32 * per;
            o[0] += v[0] * (from[0] + (to[0] - from[0]) * t);
            o[1] += v[1] * (from[1] + (to[1] - from[1]) * t);
        }
        if self.kill <= 0.0 || !alive && !noisy {
            self.on = false;
        }
    }

    fn pickup(&mut self, y: &mut [[f32; 2]], k: &Knobs, on_key: f32, key: f32, rate: f32) {
        let p = &k.pickup;
        if p.mix != 0.0 || p.feedback != 0.0 {
            self.comb_used = true;
            // A pickup stays put, so it sits at the same part of the open string.
            let open = if p.fixed { key - on_key + self.open(k.play.tuning) } else { key };
            let to = (2.0 * p.position * rate / key_hz(open)).clamp(2.0, (COMB - 4) as f32);
            let from = if self.comb_back == 0.0 { to } else { self.comb_back };
            self.comb_back = to;
            let even = ((1.0 - p.feedback * p.feedback) / (1.0 + p.mix * p.mix)).sqrt();
            let per = 1.0 / y.len() as f32;
            for (i, v) in y.iter_mut().enumerate() {
                let back = from + (to - from) * (i + 1) as f32 * per;
                let (whole, part) = (back as usize, back.fract());
                let (a, b) = (self.comb[(self.comb_at + COMB - whole) % COMB], self.comb[(self.comb_at + COMB - whole - 1) % COMB]);
                for c in 0..2 {
                    let z = a[c] + (b[c] - a[c]) * part;
                    let w = v[c] + z * p.feedback;
                    self.comb[self.comb_at][c] = w;
                    v[c] = (w - z * p.mix) * even;
                }
                self.comb_at = (self.comb_at + 1) % COMB;
            }
        }
        if p.coil != Coil::None {
            let (hz, k0, gain) = if p.coil == Coil::Single { (4300.0, 0.5, 1.0) } else { (2500.0, 0.75, 1.15) };
            let g = svf_g(hz * 0.09f32.powf(1.0 - p.tone), rate);
            let ring = k0 + (1.3 - k0) * (1.0 - p.tone);
            let shape = bend(k.sound.filter_character);
            let as_loud = 1.05 / shape(1.05);
            for v in y.iter_mut() {
                for c in 0..2 {
                    v[c] = self.coil[c].run(shape(v[c] * 6.0) * as_loud / 6.0, g, ring).0 * gain;
                }
            }
        }
        let f = self.feel.filter;
        if f != 0.0 {
            let (kind, hz) = if f < 0.0 { (Filter::Low, 18000.0 * 2f32.powf(f * 7.5)) } else { (Filter::High, 20.0 * 2f32.powf(f * 8.5)) };
            let g = svf_g(hz, rate);
            for v in y.iter_mut() {
                for c in 0..2 {
                    v[c] = self.color[c].pick(kind, v[c], g, 1.2);
                }
            }
        }
    }
    /// The key of the open string this note is on.
    fn open(&self, t: Tuning) -> f32 {
        let all = t.strings();
        let k = usize::try_from(self.string).ok().and_then(|i| all.get(i)).copied();
        // Without a string it is the thinnest one that is not above the note.
        k.or_else(|| all.iter().rev().find(|o| **o <= self.key).copied()).unwrap_or(all[0]).min(self.key) as f32
    }
}

/// Notes that nobody uses any more. They are large, and every edit of a song makes a new player, so they go
/// round. Only threads that may wait come here, never the one that makes the sound.
static UNUSED: std::sync::Mutex<Vec<Vec<Note>>> = std::sync::Mutex::new(vec![]);
fn notes(n: usize) -> Vec<Note> {
    let mut all = UNUSED.lock().unwrap_or_else(|e| e.into_inner());
    let old = all.iter().position(|v| v.len() == n).map(|i| all.swap_remove(i));
    drop(all);
    let mut v = old.unwrap_or_else(|| (0..n as u32).map(Note::new).collect());
    for (i, n) in v.iter_mut().enumerate() {
        (n.on, n.age, n.rng) = (false, 0, Note::seed(i as u32));
    }
    v
}
fn need(s: &StringsKeys) -> usize {
    (s.knobs.sound.voices.round() as usize).clamp(1, MAX_VOICES) + SPARE
}
impl Drop for Hands {
    fn drop(&mut self) {
        let mut all = UNUSED.lock().unwrap_or_else(|e| e.into_inner());
        if all.len() < 12 {
            all.push(std::mem::take(&mut self.notes));
        }
    }
}

/// One note of a chord that is about to sound.
#[derive(Clone, Copy)]
struct Tone {
    key: f32,
    string: i8,
    hit: Hit,
}
/// The notes of a chord, from low to high.
struct Laid {
    tone: [Tone; CHORD],
    n: usize,
}
impl Laid {
    fn add(&mut self, key: f32, string: i8, hit: Hit) {
        if self.n < CHORD && !self.tone[..self.n].iter().any(|t| t.key == key) {
            self.tone[self.n] = Tone { key, string, hit };
            self.n += 1;
        }
    }
}

/// Lays the keys that are held over the strings. `home` and the rest come from the settings.
fn lay(hits: &[Hit], p: &PlaySettings) -> Laid {
    let Some(first) = hits.first() else {
        let hit = Hit { key: 0, vel: 0.0, gate: 0.0, slide: false, feel: Feel::default() };
        return Laid { tone: [Tone { key: 0.0, string: -1, hit }; CHORD], n: 0 };
    };
    let mut l = Laid { tone: [Tone { key: 0.0, string: -1, hit: *first }; CHORD], n: 0 };
    for h in hits {
        for off in p.chord.notes(h.key as i32, p.home.round() as i32) {
            let key = h.key as i32 + off;
            if key <= 127 {
                l.add(key as f32, -1, *h);
            }
        }
    }
    l.tone[..l.n].sort_unstable_by(|a, b| a.key.total_cmp(&b.key));
    let open = p.tuning.strings();
    let whole = p.style == Style::Guitar && l.n >= 3 && !matches!(p.chord, Chord::Power | Chord::Octave);
    if whole {
        // Which notes the chord has, whatever the octave.
        let mut has = [None; 12];
        for t in &l.tone[..l.n] {
            has[t.key as usize % 12].get_or_insert(*t);
        }
        let root = l.tone[0].key as usize % 12;
        let low = p.fret.round() as i32;
        let mut used = [false; 12];
        let mut out = Laid { n: 0, ..l };
        let mut begun = false;
        for (s, o) in open.iter().enumerate() {
            let at = |f: i32| (*o as i32 + f) as usize % 12;
            // The hand reaches four frets. Open strings only at the end of the neck.
            let reach = low..low + 5;
            let pick = if !begun {
                reach.clone().take(4).find(|f| at(*f) == root)
            } else {
                let new = reach.clone().take(4).find(|f| has[at(*f)].is_some() && !used[at(*f)]);
                new.or_else(|| reach.clone().find(|f| has[at(*f)].is_some()))
            };
            // The root is somewhere on the first three strings, or the chord begins with whatever is there.
            let pick = pick.or_else(|| (!begun && s >= 2).then(|| reach.clone().find(|f| has[at(*f)].is_some())).flatten());
            if let Some(f) = pick {
                begun = true;
                used[at(f)] = true;
                if let Some(t) = has[at(f)] {
                    out.add(*o as f32 + f as f32, s as i8, t.hit);
                }
            }
        }
        if out.n > 0 {
            out.tone[..out.n].sort_unstable_by(|a, b| a.string.cmp(&b.string));
            return out;
        }
    } else {
        // Each takes the thinnest free string that reaches it.
        let mut free = [true; STRINGS];
        for t in l.tone[..l.n].iter_mut().rev() {
            if let Some(s) = (0..open.len()).rev().find(|s| free[*s] && open[*s] as f32 <= t.key) {
                free[s] = false;
                t.string = s as i8;
            }
        }
    }
    l
}

/// Which fret each string is held at when A minor is played on a guitar with these settings, for the picture on the
/// screen. Strings that are not played have none.
pub fn fingers(p: &PlaySettings) -> Vec<Option<i32>> {
    let keys: &[u8] = if p.chord == Chord::Keys { &[57, 60, 64] } else { &[57] };
    let hits: Vec<Hit> = keys.iter().map(|k| Hit { key: *k, vel: 1.0, gate: 0.0, slide: false, feel: Feel::default() }).collect();
    let l = lay(&hits, &PlaySettings { style: Style::Guitar, ..*p });
    let mut out = vec![None; p.tuning.strings().len()];
    for t in l.tone[..l.n].iter().filter(|t| t.string >= 0) {
        out[t.string as usize] = Some(t.key as i32 - p.tuning.strings()[t.string as usize] as i32);
    }
    out
}

/// Holds the keys, runs the patterns and hands out the notes.
struct Hands {
    notes: Vec<Note>,
    queue: [(usize, Hit); QUEUE],
    queued: usize,
    held: [Down; HELD],
    holding: usize,
    born: u64,
    batch: u64,
    strokes: u64,
    last: f32,
    /// The way of playing that a key has chosen.
    art: Option<Art>,
    // The step pattern, as in Bass.
    running: bool,
    step: usize,
    walk: usize,
    step_left: f64,
    tied: bool,
    lfo: [Wave1; LFOS],
    lfo_now: [f32; LFOS],
    /// Seconds in which the body and the strings that ring along can still be heard.
    tail: f32,
    rng: Rng,
}

pub struct StringsPlayer {
    hands: Hands,
    board: Board,
    amp: Amp,
    rotary: Rotary,
    dc: [f32; 2],
    fx: Vec<FxState>,
    /// The volume, on its way from one stretch to the next.
    level: f32,
    /// Seconds since the amplifier last had something to do.
    rest: f32,
}

impl Hands {
    fn new(core: &StringsKeys) -> Hands {
        let hit = Hit { key: 0, vel: 0.0, gate: 0.0, slide: false, feel: Feel::default() };
        Hands {
            notes: notes(need(core)),
            queue: [(0, hit); QUEUE],
            queued: 0,
            held: [Down { hit, left: 0.0 }; HELD],
            holding: 0,
            born: 0,
            batch: 0,
            strokes: 0,
            last: f32::NAN,
            art: None,
            running: false,
            step: 0,
            walk: 0,
            step_left: 0.0,
            tied: false,
            lfo: Default::default(),
            lfo_now: [0.0; LFOS],
            tail: 0.0,
            rng: Rng(0x5EED_CAFE),
        }
    }
    fn let_go(&mut self, key: u8) {
        for h in self.held[..self.holding].iter_mut().filter(|h| h.hit.key == key && h.left.is_infinite()) {
            h.left = 0.0;
        }
        for n in self.notes.iter_mut().filter(|n| n.on && n.live && n.key == key) {
            n.left = 0.0;
        }
        for (_, h) in &mut self.queue[..self.queued] {
            if h.key == key && h.gate.is_infinite() {
                h.gate = 0.0;
            }
        }
    }
    fn let_go_all(&mut self) {
        // Nothing is latched any more either.
        self.batch += 1;
        self.holding = 0;
        self.notes.iter_mut().for_each(|n| n.left = 0.0);
        self.queued = 0;
        self.running = false;
    }
    fn busy(&self) -> bool {
        self.holding > 0 || self.queued > 0 || self.notes.iter().any(|n| n.on)
    }

    /// Takes the notes that begin at one moment.
    fn take(&mut self, hits: &[Hit], core: &StringsKeys, rate: f32) {
        let p = &core.knobs.play;
        let sw = p.switch_key.round() as usize;
        let mut new = [hits[0]; HELD];
        let mut count = 0;
        for h in hits {
            if h.slide {
                // A chord moves as a whole, by what its lowest note moves.
                let to = h.key as f32 + h.feel.fine / 100.0;
                let by = if self.last.is_finite() { to - self.last } else { 0.0 };
                self.last = to;
                for n in self.notes.iter_mut().filter(|n| n.on && n.gate) {
                    n.goal += by;
                    // `gate` was turned into frames by the caller.
                    n.slide = (n.goal - n.pitch).abs() / (h.gate as f32).max(1.0);
                }
            } else if p.switches && (sw..sw + SWITCHES).contains(&(h.key as usize)) {
                self.art = Some(Art::ALL[h.key as usize - sw]);
            } else if count < HELD {
                new[count] = *h;
                count += 1;
            }
        }
        if !p.switches {
            self.art = None;
        }
        if count == 0 {
            return;
        }
        let was = self.held[..self.holding].iter().any(|h| h.left > 1.0);
        let mut n = 0;
        for i in 0..self.holding {
            let o = self.held[i];
            if o.left > 1.0 && !new[..count].iter().any(|h| h.key == o.hit.key) {
                self.held[n] = o;
                n += 1;
            }
        }
        let notes = core.line.mode == PlayMode::Notes;
        for hit in &new[..count] {
            if n == HELD {
                self.held.copy_within(1.., 0);
                n -= 1;
            }
            let left = hit.gate * if notes && hit.gate.is_finite() { core.knobs.sound.length as f64 } else { 1.0 };
            self.held[n] = Down { hit: *hit, left };
            n += 1;
        }
        self.holding = n;
        self.batch += 1;
        if notes {
            let up = p.stroke == Stroke::Up || p.stroke == Stroke::Alternate && self.strokes % 2 == 1;
            self.strokes += 1;
            let l = lay(&new[..count], p);
            self.chord(&l, 0.0, None, false, was, up, core, rate);
        } else if !was || !self.running {
            (self.running, self.step, self.walk, self.step_left, self.tied) = (true, 0, 0, 0.0, false);
        }
    }

    /// Plays a chord, one string after another if it is strummed. `flow` says that it overlaps the one before.
    /// `left` is how long it lasts, or each note's own length.
    #[allow(clippy::too_many_arguments)]
    fn chord(&mut self, l: &Laid, shift: f32, left: Option<f64>, accent: bool, flow: bool, up: bool, core: &StringsKeys, rate: f32) {
        let k = &core.knobs;
        let p = &k.play;
        let strum = p.style != Style::AsPlayed && l.n > 1;
        // The hand does not reach the thickest strings on its way back.
        let skip = if strum && up && p.up_softer > 0.0 && l.n >= 5 { 2 } else { 0 };
        let n = l.n - skip;
        if n == 0 {
            return;
        }
        let base = std::mem::replace(&mut self.last, l.tone[0].key + shift);
        for i in 0..n {
            let t = &l.tone[skip + i];
            let place = if up { n - 1 - i } else { i } as f32;
            let wait = if strum {
                let x = place / (n - 1).max(1) as f32;
                let x = if p.strum_even >= 0.0 { x.powf(1.0 + p.strum_even) } else { x.powf(1.0 / (1.0 - p.strum_even)) };
                x * (n - 1) as f32 * p.strum
            } else {
                0.0
            };
            let mut hit = t.hit;
            if strum && up {
                hit.vel *= 1.0 - p.up_softer;
            }
            let own = hit.gate * if hit.gate.is_finite() { k.sound.length as f64 } else { 1.0 };
            let late = self.rng.next() * 0.5 + 0.5;
            let wait = wait + late * p.human_time;
            let before = base + t.key + shift - self.last;
            let lane = (skip + i) as u8;
            let key = t.key + shift;
            let mut one = |copy: u8, key: f32, more: f32, fine: f32, side: f32, wait: f32| {
                self.sound(key, before + key - t.key - shift, hit, accent, flow, left, own, lane, t.string, copy, more, fine, side, (wait * rate) as usize, core, rate);
            };
            let double = p.double_level > SILENT;
            one(0, key, 0.0, 0.0, if double { -p.double_width } else { 0.0 }, wait);
            if double {
                one(1, key, p.double_level, p.double_pitch / 100.0, p.double_width, wait + p.double_time);
            }
            if p.harmony_level > SILENT && key + p.harmony <= 127.0 && key + p.harmony >= 0.0 {
                one(2, key + p.harmony, p.harmony_level, 0.0, 0.0, wait);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn sound(&mut self, key: f32, before: f32, hit: Hit, accent: bool, flow: bool, left: Option<f64>, own: f64, lane: u8, string: i8, copy: u8, more: f32, fine: f32, side: f32, wait: usize, core: &StringsKeys, rate: f32) {
        let (s, p) = (&core.knobs.sound, &core.knobs.play);
        let single = s.voicing != Voicing::Poly;
        let stepped = core.line.mode != PlayMode::Notes;
        let left = left.unwrap_or(own);
        let goal = key + hit.feel.fine / 100.0;
        let lane = lane.wrapping_mul(COPIES).wrapping_add(copy);
        // With one note at a time each place in the chord has one note, and slides in patterns work the same way.
        let old = (single || stepped && flow).then(|| {
            self.notes.iter().position(|n| n.on && n.kill >= 1.0 && n.lane == lane && (single || n.stepped && n.gate))
        });
        let old = old.flatten();
        let art = {
            let a = self.art.unwrap_or(p.articulation);
            if p.hard_from < 1.0 && hit.vel >= p.hard_from { p.hard_articulation } else { a }
        };
        let jitter = [self.rng.next(), self.rng.next()];
        let glide = |n: &mut Note, from: f32| {
            let far = (goal - from).abs();
            let secs = s.glide * (far / 12.0).powf(s.glide_by_distance) * (1.0 - 0.85 * s.glide_touch * hit.vel);
            (n.pitch, n.goal) = (from, goal);
            if s.glide > 0.0 && far > 0.0 && before.is_finite() && (flow || s.glide_always) {
                n.slide = far / (secs * rate).max(1.0);
            } else if stepped && flow && far > 0.0 {
                // A pattern's slide always takes a moment, or it would not be one.
                n.slide = far / (0.06 * rate);
            } else if art == Art::SlideIn {
                n.pitch = goal + p.slide_from;
                n.slide = p.slide_from.abs() / (0.13 * rate);
            } else {
                n.pitch = goal;
            }
        };
        self.born += 1;
        let (batch, born) = (self.batch, self.born);
        let common = |n: &mut Note| {
            if hit.feel.sweep != 0.0 || !flow {
                n.swept = 0.0;
            }
            (n.key, n.lane, n.copy, n.stepped, n.left, n.age) = (goal.clamp(0.0, 127.0) as u8, lane, copy, stepped, left, born);
            (n.live, n.batch, n.string) = (hit.gate.is_infinite() && !stepped, batch, string);
            (n.accent, n.feel, n.bent, n.more, n.side) = (accent, hit.feel, 0.0, more + jitter[0] * 3.0 * p.human_loud, side);
            n.fine = fine + jitter[1] * p.human_pitch / 100.0;
            n.span = if left.is_finite() { left } else { 4.0 * STEP as f64 };
            if hit.gate.is_infinite() && !stepped {
                // The key that lets it go is the one that was pressed.
                n.key = hit.key;
            }
        };
        if let Some(i) = old {
            let n = &mut self.notes[i];
            let from = n.pitch;
            glide(n, from);
            common(n);
            if !(flow && n.gate && (s.voicing != Voicing::Mono || stepped)) {
                (n.vel, n.art) = (hit.vel, art);
                n.begin(core);
            }
            return;
        }
        // What was on this string, and the same key struck again.
        let strings = string >= 0 && (p.one_per_string || p.style == Style::Guitar);
        for n in self.notes.iter_mut().filter(|n| n.on && n.copy == copy && n.batch != batch) {
            if strings && n.string == string {
                n.fade_out((wait as f32 / rate) + 0.012);
            } else if (n.goal - goal).abs() < 0.5 && n.batch != batch {
                n.fade_out((wait as f32 / rate) + 0.06);
            }
        }
        // The oldest gives way, first of all one that is already let go.
        let most = (s.voices.round() as usize).clamp(1, self.notes.len() - SPARE);
        while self.notes.iter().filter(|n| n.on && n.kill >= 1.0).count() >= most {
            let old = self.notes.iter_mut().filter(|n| n.on && n.kill >= 1.0).min_by_key(|n| (n.gate, n.age));
            old.map(|n| n.fade_out(0.005));
        }
        let i = self.notes.iter().position(|n| !n.on).or_else(|| (0..self.notes.len()).min_by_key(|i| self.notes[*i].age)).unwrap_or(0);
        let n = &mut self.notes[i];
        n.on = false;
        common(n);
        (n.vel, n.art, n.wait) = (hit.vel, art, wait);
        glide(n, if before.is_finite() { before } else { goal });
        n.begin(core);
    }

    /// Plays the next step of the pattern, or the next note of the arpeggio. Returns its length in ticks.
    fn next_step(&mut self, core: &StringsKeys, rate: f32) -> f64 {
        let l = &core.line;
        let p = &core.knobs.play;
        let top = self.held[self.holding - 1].hit;
        let arp = l.mode == PlayMode::Arp;
        let pick = l.pick && !arp;
        let slot = if pick { (top.key as usize).saturating_sub(36).min(PATTERNS - 1) } else { core.slot() };
        let riff = core.riff(slot.min(PATTERNS - 1));
        let st = riff.map_or(crate::bass::Step::default(), |r| r.steps[self.step % r.steps.len()]);
        let full = l.speed.ticks();
        let late = l.swing as f64 * full * 0.5;
        let long = if self.step % 2 == 0 { full + late } else { full - late };
        let up = p.stroke == Stroke::Up || p.stroke == Stroke::Alternate && self.step % 2 == 1;
        self.step += 1;
        if st.rest {
            self.tied = false;
            self.end_steps();
            return long;
        }
        let flow = std::mem::replace(&mut self.tied, st.slide);
        if !flow {
            self.end_steps();
        }
        self.batch += 1;
        let left = if st.slide { long + 1e-3 } else { full * (st.length * core.knobs.sound.length) as f64 };
        let play = |h: &Hit| Hit { vel: h.vel * st.loud, feel: Feel { sweep: st.sweep, bend: st.bend, ..h.feel }, ..*h };
        let mut hits = [top; HELD];
        let mut n = 0;
        for h in &self.held[..self.holding] {
            hits[n] = play(&h.hit);
            n += 1;
        }
        let shift = if pick { 0.0 } else { st.pitch as f32 };
        if pick {
            hits[0] = Hit { key: (60 + st.pitch as i32).clamp(0, 127) as u8, ..play(&top) };
            n = 1;
        } else if !arp || p.style == Style::Guitar || p.chord != Chord::Keys || l.order != crate::bass::ArpOrder::Played {
            hits[..n].sort_unstable_by_key(|h| h.key);
        }
        let laid = lay(&hits[..n], p);
        if !arp {
            self.chord(&laid, shift, Some(left), st.accent, flow, up, core, rate);
            return long;
        }
        let played = l.order == crate::bass::ArpOrder::Played && p.style != Style::Guitar && p.chord == Chord::Keys;
        let all = laid.n * (l.octaves.round() as usize).clamp(1, 4);
        let i = arp_place(l.order, self.walk, all, &mut self.rng);
        self.walk += 1;
        let mut one = Laid { n: 1, ..lay(&[], p) };
        let which = laid.tone[i % laid.n];
        one.tone[0] = if played {
            let h = hits[i % n];
            *laid.tone[..laid.n].iter().find(|t| t.key == h.key as f32).unwrap_or(&which)
        } else {
            which
        };
        self.chord(&one, shift + 12.0 * (i / laid.n) as f32, Some(left), st.accent, flow, up, core, rate);
        long
    }
    fn end_steps(&mut self) {
        self.notes.iter_mut().filter(|n| n.on && n.stepped).for_each(|n| n.left = 0.0);
    }
    /// Goes back to a note that is still held under the one that ended.
    fn back(&mut self, h: Down, core: &StringsKeys, rate: f32) {
        let hit = h.hit;
        let from = self.last;
        self.last = hit.key as f32;
        let s = &core.knobs.sound;
        for n in self.notes.iter_mut().filter(|n| n.on && n.gate && n.kill >= 1.0) {
            let goal = n.goal + self.last - from;
            let far = (goal - n.pitch).abs();
            (n.goal, n.key, n.left, n.live) = (goal, hit.key, h.left, hit.gate.is_infinite());
            if s.glide > 0.0 && far > 0.0 {
                n.slide = far / (s.glide * (far / 12.0).powf(s.glide_by_distance) * rate).max(1.0);
            } else {
                n.pitch = goal;
            }
        }
    }
    /// How far each source is for what works on all notes together: the newest note counts.
    fn newest(&self, core: &StringsKeys) -> [f32; SOURCES] {
        let mut now = self.notes.iter().filter(|n| n.on && n.wait == 0).max_by_key(|n| n.age).map_or([0.0; SOURCES], |n| n.now);
        let m = &core.motion;
        now[Source::Always as usize] = 1.0;
        now[Source::Macro1 as usize..][..m.macros.len()].copy_from_slice(&m.macros);
        now[Source::PadX as usize] = m.pad[0];
        now[Source::PadY as usize] = m.pad[1];
        for i in (0..LFOS).filter(|i| m.lfo[*i].free) {
            now[Source::Lfo1 as usize + i] = self.lfo_now[i];
        }
        now
    }

    /// Fills `out` with all the notes and what they ring in.
    fn render(&mut self, out: &mut [[f32; 2]], core: &StringsKeys, pulls: &Pulls, play: &Beat, board: &mut Board) {
        let total = out.len();
        let ticks = play.ticks.max(1e-9);
        let own = core.line.own_tempo >= 40.0;
        let step_ticks = if own { core.line.own_tempo as f64 * PPQ as f64 / 60.0 / play.rate as f64 } else { ticks };
        let single = core.knobs.sound.voicing != Voicing::Poly;
        let notes = core.line.mode == PlayMode::Notes;
        let (pedal, latch) = (core.knobs.sound.pedal >= 0.5, core.knobs.play.latch);
        let mut at = 0;
        while at < total {
            if !self.busy() && self.tail <= 0.0 {
                for (w, l) in self.lfo.iter_mut().zip(&core.motion.lfo).filter(|x| x.1.free) {
                    w.step(l, (total - at) as f32 / play.rate, ticks * (total - at) as f64, 0.0, &mut self.rng);
                }
                break;
            }
            let ready = self.queue[..self.queued].iter().take_while(|q| q.0 <= at).count();
            if ready > 0 {
                let mut hits = [self.queue[0].1; HELD];
                let n = ready.min(HELD);
                for (h, q) in hits.iter_mut().zip(&self.queue[..n]) {
                    *h = q.1;
                    if h.slide {
                        h.gate /= ticks;
                    }
                }
                self.queue.copy_within(n..self.queued, 0);
                self.queued -= n;
                self.take(&hits[..n], core, play.rate);
                continue;
            }
            // Keys that ended. With one note at a time the one before comes back if it is still held.
            let before = self.holding;
            let mut keep = 0;
            // While they are latched, the last ones go on until others come.
            let stay = latch && self.held[..before].iter().all(|h| h.left <= 1e-6);
            for i in 0..before {
                if self.held[i].left > 1e-6 || stay {
                    self.held[keep] = self.held[i];
                    keep += 1;
                }
            }
            if keep < before {
                let last = self.held[before - 1].hit.key;
                let top_ended = keep == 0 || self.held[keep - 1].hit.key != last;
                self.holding = keep;
                if keep == 0 && !notes {
                    self.running = false;
                    self.end_steps();
                }
                if notes && single && keep > 0 && top_ended {
                    let h = self.held[keep - 1];
                    self.back(h, core, play.rate);
                }
            }
            if notes {
                self.running = false;
            }
            let batch = self.batch;
            for n in self.notes.iter_mut().filter(|n| n.on && n.wait == 0) {
                if n.left <= 1e-6 && n.gate && !pedal && !(latch && !n.stepped && n.batch == batch) {
                    n.gate = false;
                }
            }
            if self.running && self.step_left <= 1e-6 {
                self.step_left += self.next_step(core, play.rate);
            }
            // Up to the next thing that happens, so that everything is on time to the frame.
            let mut seg = (SLICE - at % SLICE).min(total - at);
            if self.queued > 0 {
                seg = seg.min(self.queue[0].0 - at);
            }
            let frames = |left: f64, per: f64| (left / per).ceil().clamp(1.0, 1e6) as usize;
            for h in self.held[..self.holding].iter().filter(|h| h.left > 1e-6) {
                seg = seg.min(frames(h.left, ticks));
            }
            if self.running {
                seg = seg.min(frames(self.step_left, step_ticks));
            }
            for n in self.notes.iter().filter(|n| n.on) {
                if n.wait > 0 {
                    seg = seg.min(n.wait);
                } else if n.gate && n.left > 1e-6 {
                    seg = seg.min(frames(n.left, if n.stepped { step_ticks } else { ticks }));
                }
            }
            let far = seg as f64 * ticks;
            self.held[..self.holding].iter_mut().for_each(|h| h.left = (h.left - far).max(0.0));
            if self.running {
                self.step_left -= seg as f64 * step_ticks;
            }
            for (i, (w, l)) in self.lfo.iter_mut().zip(&core.motion.lfo).enumerate().filter(|x| x.1.1.free) {
                self.lfo_now[i] = w.step(l, seg as f32 / play.rate, far, f32::INFINITY, &mut self.rng);
            }
            let part = &mut out[at..at + seg];
            let around = Around { core, pulls, play, lfo: &self.lfo_now };
            let mut any = false;
            for n in self.notes.iter_mut().filter(|n| n.on) {
                any = true;
                if n.wait > 0 {
                    n.wait -= seg;
                    continue;
                }
                n.left = (n.left - seg as f64 * if n.stepped { step_ticks } else { ticks }).max(0.0);
                n.stretch(part, &around);
            }
            let mut shared = core.shared;
            if pulls.shared > 0 {
                pulls.shared(&mut shared, &self.newest(core));
            }
            self.tail = if any { Board::tail(&shared) } else { self.tail - seg as f32 / play.rate };
            board.run(part, &shared, core.knobs.play.tuning.strings(), pedal, core.knobs.sound.filter_character, play.rate);
            at += seg;
        }
        for q in &mut self.queue[..self.queued] {
            q.0 = q.0.saturating_sub(total);
        }
    }
}

impl StringsPlayer {
    pub fn new(s: &StringsKeys, rate: f32) -> StringsPlayer {
        s.prepare();
        StringsPlayer {
            hands: Hands::new(s),
            board: Board::new(),
            amp: Amp::new(),
            rotary: Rotary::new(rate),
            dc: [0.0; 2],
            fx: s.fx.iter().map(|s| FxState::new(s.id, s.effect.kind(), rate)).collect(),
            level: -1.0,
            rest: 9.0,
        }
    }
    /// Goes on where the player before it was, after an edit. Its own state goes to the old one.
    pub fn go_on(&mut self, old: &mut StringsPlayer) {
        if self.hands.notes.len() == old.hands.notes.len() {
            std::mem::swap(self, old);
            std::mem::swap(&mut self.fx, &mut old.fx);
        }
        for n in &mut self.fx {
            if let Some(o) = old.fx.iter_mut().find(|o| o.id == n.id && o.kind == n.kind) {
                std::mem::swap(n, o);
            }
        }
    }
    /// Plays or bends a note, `delay` frames into the next stretch.
    pub fn play(&mut self, hit: Hit, delay: usize) {
        let h = &mut self.hands;
        if h.queued < QUEUE {
            h.queue[h.queued] = (delay, hit);
            h.queued += 1;
        }
    }
    pub fn let_go(&mut self, key: u8) {
        self.hands.let_go(key);
    }
    pub fn let_go_all(&mut self) {
        self.hands.let_go_all();
    }
    /// Fades out at once.
    pub fn silence(&mut self) {
        self.hands.let_go_all();
        self.hands.notes.iter_mut().filter(|n| n.on).for_each(|n| n.fade_out(0.004));
        self.board.clear();
        self.fx.iter_mut().for_each(FxState::clear);
    }
    /// The number of notes that sound.
    pub fn sounding(&self) -> usize {
        self.hands.notes.iter().filter(|n| n.on).count()
    }
    pub fn busy(&self) -> bool {
        self.hands.busy() || self.hands.tail > 0.0 || self.rest < 0.15 || self.fx.iter().any(FxState::rings)
    }
    /// Fills `out`, which is silent, with the next stretch.
    pub fn render(&mut self, out: &mut [[f32; 2]], core: &StringsKeys, play: &Beat, scene: &Scene) {
        let pulls = Pulls::new(core);
        self.hands.render(out, core, &pulls, play, &mut self.board);
        let dt = out.len() as f32 / play.rate;
        self.rest = if self.hands.busy() || self.hands.tail > 0.0 { 0.0 } else { self.rest + dt };
        if !self.busy() {
            return;
        }
        let now = if pulls.shared > 0 || pulls.effects { self.hands.newest(core) } else { [0.0; SOURCES] };
        let mut shared = core.shared;
        if pulls.shared > 0 {
            pulls.shared(&mut shared, &now);
        }
        let before = if shared.amp.on { (shared.amp.fx_before.round() as usize).min(core.fx.len()) } else { 0 };
        self.effects(out, core, 0..before, pulls.effects.then_some(&now), scene);
        if self.rest < 0.15 {
            let newest = self.hands.notes.iter().filter(|n| n.on && n.wait == 0 && n.gate).max_by_key(|n| n.age);
            let note = newest.map(|n| (key_hz(n.pitch + play.pitch + core.knobs.sound.tune), n.since));
            self.amp.run(out, &shared.amp, core.knobs.sound.drive_character, note, play.rate);
            self.rotary.run(out, &shared.rotary, play.rate);
            let slow = 1.0 - (-TAU * 5.0 / play.rate).exp();
            for v in out.iter_mut() {
                for c in 0..2 {
                    self.dc[c] += (v[c] - self.dc[c]) * slow;
                    v[c] -= self.dc[c];
                }
            }
        }
        self.effects(out, core, before..core.fx.len(), pulls.effects.then_some(&now), scene);
        let to = db(core.knobs.sound.level);
        let from = if self.level < 0.0 { to } else { self.level };
        self.level = to;
        let per = (to - from) / out.len() as f32;
        for (i, v) in out.iter_mut().enumerate() {
            let g = from + per * (i + 1) as f32;
            *v = [v[0] * g, v[1] * g];
        }
    }
    fn effects(&mut self, out: &mut [[f32; 2]], core: &StringsKeys, which: std::ops::Range<usize>, now: Option<&[f32; SOURCES]>, scene: &Scene) {
        let states = self.fx.get_mut(which.clone()).unwrap_or(&mut []);
        for (slot, state) in core.fx[which].iter().zip(states) {
            if !slot.on || slot.id != state.id || slot.effect.kind() != state.kind {
                continue;
            }
            let mut turned = None;
            if let Some(now) = now {
                for l in &core.motion.links {
                    let by = now[l.from as usize] * now[l.by as usize] * l.amount;
                    if by != 0.0
                        && let Some((id, k)) = crate::auto::in_slot(&l.to)
                        && id == slot.id
                        && let Some((v, r)) = turned.get_or_insert_with(|| slot.effect.clone()).knob(k)
                    {
                        *v = r.real(r.height(*v) + by).clamp(r.lo, r.hi);
                    }
                }
            }
            state.run(out, turned.as_ref().unwrap_or(&slot.effect), scene);
        }
    }
}

#[cfg(test)]
#[path = "strings_keys/tests.rs"]
mod tests;
