//! The sound of Echo and room: the echoes, the room, and what goes on around them. Nothing here allocates after
//! construction.

use super::bass::{bend, distort, soft};
use super::eqfilter::{CHAIN, Cell, cells, form, toward, unit_q, warp};
use super::moves::Mover;
use super::space::Space as Hall;
use super::*;
use crate::bass::Character;
use crate::echoroom::*;
use crate::eqfilter::{CurveKind, Side, Slope};
use crate::moves::nudge;

type Block = [[f64; 2]; SLICE];
const QUIET: Block = [[0.0; 2]; SLICE];

/// The last seconds of a sound, going round. Its length is a power of two.
struct Loop {
    buf: Vec<[f32; 2]>,
    at: usize,
    /// How much has been written since it was empty, so that clearing touches no more.
    used: usize,
}
impl Loop {
    fn new(secs: f32, rate: f32) -> Loop {
        Loop { buf: vec![[0.0; 2]; ((secs * rate) as usize + 64).next_power_of_two()], at: 0, used: 0 }
    }
    fn clear(&mut self) {
        // It was written backwards from here.
        let n = self.buf.len();
        let first = (self.at + n - self.used.min(n)) % n;
        let end = first + self.used.min(n);
        self.buf[first..end.min(n)].fill([0.0; 2]);
        self.buf[..end.saturating_sub(n)].fill([0.0; 2]);
        (self.at, self.used) = (0, 0);
    }
    /// Writes a slice. Everything that is read afterwards counts from its start.
    fn put(&mut self, x: &[[f64; 2]]) {
        let mask = self.buf.len() - 1;
        for f in x {
            self.buf[self.at] = f.map(|v| v as f32);
            self.at = (self.at + 1) & mask;
        }
        self.used = self.used.saturating_add(x.len());
    }
    /// One side, `by` frames before the place that is `i` after the next one to be written.
    fn back(&self, c: usize, i: usize, by: f64) -> f64 {
        let mask = self.buf.len() - 1;
        let whole = by as usize;
        let t = by - whole as f64;
        let get = |k: usize| self.buf[(self.at + i).wrapping_sub(k) & mask][c] as f64;
        if t == 0.0 {
            return get(whole);
        }
        let [a, b, c, d] = [get(whole - 1), get(whole), get(whole + 1), get(whole + 2)];
        cubic(a, b, c, d, t)
    }
}
/// A smooth line through four values, between the two in the middle.
fn cubic(a: f64, b: f64, c: f64, d: f64, t: f64) -> f64 {
    b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
}

/// A filter whose frequency may move.
#[derive(Clone, Copy, Default)]
struct Pass {
    is: Option<(CurveKind, Slope)>,
    at: [f64; 3],
    cells: [Cell; CHAIN],
    n: usize,
    z: [[[f64; 2]; 2]; CHAIN],
}
impl Pass {
    fn run(&mut self, x: &mut [[f64; 2]], kind: Option<CurveKind>, slope: Slope, hz: f32, q: f64, gain: f32, rate: f32) {
        let Some(kind) = kind else {
            self.is = None;
            return;
        };
        let want = [(hz.min(rate * 0.49) as f64).ln(), q, gain as f64];
        if self.is.is_none() {
            (self.z, self.at) = (Default::default(), want);
        }
        let fresh = self.is != Some((kind, slope));
        self.is = Some((kind, slope));
        if fresh || self.at != want {
            for (a, w) in self.at.iter_mut().zip(want) {
                *a += (w - *a) * 0.2;
                if (*a - w).abs() < 1e-4 {
                    *a = w;
                }
            }
            let f = form(kind, slope, self.at[2], self.at[1]);
            self.cells = cells(&f, warp(self.at[0].exp(), rate as f64));
            self.n = f.n;
        }
        for f in x {
            for (c, z) in self.cells[..self.n].iter().zip(&mut self.z) {
                *f = c.run(z, *f);
            }
        }
    }
    /// A plain cut, which is off at the end of its knob.
    fn low_cut(&mut self, x: &mut [[f64; 2]], hz: f32, rate: f32) {
        self.run(x, (hz > 20.0).then_some(CurveKind::LowCut), Slope::S12, hz, std::f64::consts::FRAC_1_SQRT_2, 0.0, rate);
    }
    fn high_cut(&mut self, x: &mut [[f64; 2]], hz: f32, rate: f32) {
        self.run(x, (hz < 20000.0).then_some(CurveKind::HighCut), Slope::S12, hz, std::f64::consts::FRAC_1_SQRT_2, 0.0, rate);
    }
}
fn curve_of(c: Cut) -> Option<CurveKind> {
    Some(match c {
        Cut::Off => return None,
        Cut::Low => CurveKind::HighCut,
        Cut::High => CurveKind::LowCut,
        Cut::Band => CurveKind::Band,
        Cut::Notch => CurveKind::Notch,
        Cut::LowShelf => CurveKind::LowShelf,
        Cut::Bell => CurveKind::Bell,
        Cut::HighShelf => CurveKind::HighShelf,
    })
}

/// A volume that glides, so that it does not click.
#[derive(Clone, Copy, Default)]
struct Fade(Option<f64>);
impl Fade {
    /// Gives where it begins and how much it grows with every frame.
    fn step(&mut self, to: f64, n: usize, rate: f32) -> (f64, f64) {
        let from = self.0.unwrap_or(to);
        let end = toward(from, to, n as f64 / rate as f64);
        self.0 = Some(end);
        (from, (end - from) / n as f64)
    }
}
fn level(v: f32) -> f64 {
    if v <= -60.0 { 0.0 } else { db(v) as f64 }
}
fn widen(f: &mut [f64; 2], width: f64) {
    let (m, s) = ((f[0] + f[1]) * 0.5, (f[0] - f[1]) * 0.5 * width);
    *f = [m + s, m - s];
}

/// What each repeat goes through, by character. All of them leave quiet sound around 1000 Hz as loud as it was,
/// so that the feedback knob stays right.
#[derive(Clone, Copy, Default)]
struct Color {
    lo: [f64; 2],
    hi: [[f64; 2]; 2],
}
impl Color {
    fn run(&mut self, x: &mut [[f64; 2]], c: Character, rate: f32) {
        let (cut, dull, twice) = match c {
            Character::Clean => return,
            Character::Warm => (35.0, 9000.0, false),
            Character::Vintage => (70.0, 4500.0, true),
            Character::Aggressive => (220.0, 5500.0, true),
        };
        let one = |hz: f64| 1.0 - (-std::f64::consts::TAU * hz / rate as f64).exp();
        let (a, b) = (one(cut), one(dull));
        let lost = |hz: f64| (1.0 + (1000.0 / hz).powi(2)).sqrt();
        let up = lost(dull) * if twice { lost(dull) } else { 1.0 } * (1.0 + (cut / 1000.0).powi(2)).sqrt();
        for f in x {
            for i in 0..2 {
                self.lo[i] += (f[i] - self.lo[i]) * a;
                let mut y = f[i] - self.lo[i];
                y = match c {
                    // Tape gives way a little sooner on one side.
                    Character::Warm => soft((y + 0.02 * y * y.abs()) as f32, 1.6) as f64,
                    Character::Vintage => y / (1.0 + 0.25 * y.abs()),
                    _ => bend(Character::Aggressive)((y * 1.5) as f32) as f64 / 1.5,
                };
                self.hi[0][i] += (y - self.hi[0][i]) * b;
                y = self.hi[0][i];
                if twice {
                    self.hi[1][i] += (y - self.hi[1][i]) * b;
                    y = self.hi[1][i];
                }
                f[i] = y * up;
            }
        }
    }
}

/// Allpass filters in a row, which blur a sound in time and leave its tone.
struct Smear {
    buf: Vec<[f32; 2]>,
    at: usize,
    used: bool,
}
impl Smear {
    fn new(secs: f32, rate: f32, n: usize) -> Smear {
        Smear { buf: vec![[0.0; 2]; ((secs * rate) as usize + 8).next_power_of_two() * n], at: 0, used: false }
    }
    fn clear(&mut self) {
        if std::mem::take(&mut self.used) {
            self.buf.fill([0.0; 2]);
        }
    }
    fn run(&mut self, x: &mut [[f64; 2]], lens: &[[usize; 2]], g: f64) {
        self.used = true;
        let size = self.buf.len() / lens.len();
        for f in x {
            for (l, buf) in lens.iter().zip(self.buf.chunks_exact_mut(size)) {
                for c in 0..2 {
                    let old = buf[self.at.wrapping_sub(l[c]) & (size - 1)][c] as f64;
                    let v = f[c] - g * old;
                    buf[self.at][c] = v as f32;
                    f[c] = old + g * v;
                }
            }
            self.at = (self.at + 1) & (size - 1);
        }
    }
}

/// The loudest a repeat may get, 6 dB over full scale.
const CEILING: f64 = 2.0;
/// One of the eight echoes.
struct Unit {
    tape: Loop,
    /// The time in frames that is heard, and the one it is changing to.
    now: Option<f64>,
    next: f64,
    /// How far it is on the way there, 0 to 1.
    fade: f64,
    wow_at: f64,
    inside: Pass,
    again: Pass,
    color: Color,
    smear: Smear,
    /// Holds samples for the lower rate.
    hold: ([f64; 2], f64),
    piece: f64,
    peak: f64,
    fades: [Fade; 6],
    on: bool,
}
impl Unit {
    fn new(rate: f32) -> Unit {
        Unit {
            tape: Loop::new(LONGEST + 0.1, rate),
            now: None,
            next: 0.0,
            fade: 0.0,
            wow_at: 0.0,
            inside: Pass::default(),
            again: Pass::default(),
            color: Color::default(),
            smear: Smear::new(0.112, rate, 4),
            hold: ([0.0; 2], 1.0),
            piece: 0.0,
            peak: 0.0,
            fades: [Fade::default(); 6],
            on: false,
        }
    }
    fn clear(&mut self) {
        self.tape.clear();
        self.smear.clear();
        self.next = 0.0;
        (self.now, self.fade, self.wow_at, self.piece, self.peak) = (None, 0.0, 0.0, 0.0, 0.0);
        (self.inside, self.again, self.color, self.hold) = (Pass::default(), Pass::default(), Color::default(), ([0.0; 2], 1.0));
        (self.fades, self.on) = ([Fade::default(); 6], false);
    }

    /// Adds its echoes to `out` and what it sends on to `fed`, which held what the one before sent.
    fn run(&mut self, x: &[[f64; 2]], fed: &mut [[f64; 2]], out: &mut [[f64; 2]], e: &Echo, t: &Moment) {
        if !e.on {
            if self.on {
                self.clear();
            }
            fed.fill([0.0; 2]);
            return;
        }
        self.on = true;
        let (n, rate) = (x.len(), t.rate);
        // What goes in.
        let mut inn = QUIET;
        let inn = &mut inn[..n];
        let (l, r) = ((1.0 - e.in_pan.max(0.0)) as f64, (1.0 + e.in_pan.min(0.0)) as f64);
        let (mut g, more) = self.fades[0].step(level(e.input), n, rate);
        for ((i, x), f) in inn.iter_mut().zip(x).zip(fed.iter()) {
            g += more;
            *i = [(x[0] * g + f[0]) * l, (x[1] * g + f[1]) * r];
        }
        self.inside.run(inn, curve_of(e.in_kind), e.in_slope, e.in_cutoff, unit_q(e.in_resonance), e.in_gain, rate);

        // How long ago. Whole frames, so that a repeat loses no treble.
        let secs = if e.sync { e.steps * 15.0 / t.bpm } else { e.secs };
        let most = (LONGEST * rate) as f64 / (1.0 + e.offset.abs() as f64);
        let want = (secs as f64 * rate as f64).min(most).round().max((SLICE + 4) as f64);
        let now = *self.now.get_or_insert(want);
        let mut heads = [(now, now), (now, now)];
        let mut mixing = (0.0, 0.0);
        if e.change == Change::Slide {
            self.fade = 0.0;
            // Two steps, so that it gathers speed and does not start with a jerk.
            let by = 1.0 - (-(n as f64) / (e.slide * 0.17 * rate) as f64).exp();
            if self.next == 0.0 {
                self.next = now;
            }
            self.next += (want - self.next) * by;
            let to = now + (self.next - now) * by;
            let to = if (to - want).abs() < 0.02 { want } else { to };
            heads[0] = (now, to);
            self.now = Some(to);
        } else {
            if self.fade == 0.0 && want != now {
                self.next = want;
                self.fade = f64::MIN_POSITIVE;
            }
            if self.fade > 0.0 {
                heads[1] = (self.next, self.next);
                let end = self.fade + n as f64 / (0.04 * rate as f64);
                mixing = (self.fade, end);
                self.fade = end;
                if end >= 1.0 {
                    (self.now, self.fade) = (Some(self.next), 0.0);
                }
            }
        }
        let sides = [1.0 - e.offset.min(0.0) as f64, 1.0 + e.offset.max(0.0) as f64];
        let deep = (e.wow * 0.001 * rate) as f64;
        let faster = (e.wow_rate / rate) as f64;
        let turn = |at: f64, c: usize| (std::f64::consts::TAU * (at + c as f64 * 0.17)).sin();
        let waving = deep > 0.0;
        let mut y = QUIET;
        let y = &mut y[..n];
        for c in 0..2 {
            let read = |tape: &Loop, (a, b): (f64, f64), wow: (f64, f64)| -> [f64; SLICE] {
                let (a, b) = ((a * sides[c]).round_if(a == b), (b * sides[c]).round_if(a == b));
                std::array::from_fn(|i| {
                    if i >= n {
                        return 0.0;
                    }
                    let k = i as f64 / n as f64;
                    let by = a + (b - a) * k + if waving { wow.0 + (wow.1 - wow.0) * k } else { 0.0 };
                    tape.back(c, i, by.clamp((SLICE + 2) as f64, (tape.buf.len() - 8) as f64))
                })
            };
            let wow = (deep * turn(self.wow_at, c), deep * turn(self.wow_at + faster * n as f64, c));
            let a = read(&self.tape, heads[0], wow);
            if mixing.1 > 0.0 {
                let b = read(&self.tape, heads[1], wow);
                for i in 0..n {
                    let k = (mixing.0 + (mixing.1 - mixing.0) * i as f64 / n as f64).min(1.0);
                    let k = k * k * (3.0 - 2.0 * k);
                    y[i][c] = a[i] + (b[i] - a[i]) * k;
                }
            } else {
                y.iter_mut().zip(a).for_each(|(y, a)| y[c] = a);
            }
        }
        let swing = turn(self.wow_at, 0);
        self.wow_at = (self.wow_at + faster * n as f64).fract();

        // What happens to each repeat.
        let mut z = QUIET;
        let z = &mut z[..n];
        z.copy_from_slice(y);
        let hz = (e.cutoff * 2f32.powf(e.wow_filter * swing as f32)).clamp(20.0, 20000.0);
        self.again.run(z, curve_of(e.kind), e.slope, hz, unit_q(e.resonance), e.gain, rate);
        self.color.run(z, e.character, rate);
        if e.drive > 0.0 {
            z.iter_mut().flatten().for_each(|v| *v = distort(e.character, *v as f32, e.drive) as f64);
        }
        if e.rate < 48000.0 && e.rate < rate {
            let step = (e.rate / rate) as f64;
            for f in z.iter_mut() {
                self.hold.1 += step;
                if self.hold.1 >= 1.0 {
                    self.hold.1 -= 1.0;
                    self.hold.0 = *f;
                }
                *f = self.hold.0;
            }
        }
        if e.bits < 24.0 {
            let k = 2f64.powf(e.bits as f64 - 1.0);
            z.iter_mut().flatten().for_each(|v| *v = (*v * k).round() / k);
        }
        if e.smear > 0.0 {
            let size = (e.smear_size * 0.001 * rate) as f64;
            let len = |k: f64| [((size * k) as usize).max(1), ((size * k * 1.063) as usize).max(1)];
            self.smear.run(z, &[len(0.233), len(0.377), len(0.619), len(1.0)], e.smear as f64 * 0.72);
        }

        // Back in again.
        let still = t.freeze;
        let fb = e.feedback as f64;
        let turned = if e.flip { -1.0 } else { 1.0 };
        let (mut fb, more_fb) = self.fades[1].step((fb * turned) * (1.0 - still) + still, n, rate);
        let (mut open, more_open) = self.fades[2].step(1.0 - still, n, rate);
        let mut back = QUIET;
        let back = &mut back[..n];
        let mut top = 0.0f64;
        for i in 0..n {
            fb += more_fb;
            open += more_open;
            let x = inn[i].map(|v| v * open);
            // Held still, a repeat is not changed any more.
            let r: [f64; 2] = std::array::from_fn(|c| (z[i][c] + (y[i][c] - z[i][c]) * still) * fb);
            back[i] = match e.way {
                Way::Straight => [x[0] + r[0], x[1] + r[1]],
                Way::Swap => [x[0] + r[1], x[1] + r[0]],
                Way::PingPong => [(x[0] + x[1]) * 0.707 + r[1], r[0]],
                Way::Mono => [(x[0] + x[1] + r[0] + r[1]) * 0.5; 2],
            };
            top = top.max(back[i][0].abs()).max(back[i][1].abs());
        }
        // Falls slowly, so that it holds the level and not the wave.
        self.peak = top.max(self.peak * (-(n as f64) / (0.2 * rate as f64)).exp());
        if self.peak > CEILING {
            let g = CEILING / self.peak;
            back.iter_mut().flatten().for_each(|v| *v = (*v * g).clamp(-CEILING, CEILING));
        }
        self.tape.put(back);

        // And out.
        let from = if e.first { &*z } else { &*y };
        let (mut g, more) = self.fades[3].step(level(e.level) * if e.flip_out { -1.0 } else { 1.0 }, n, rate);
        let (mut on, more_on) = self.fades[4].step(e.next as f64, n, rate);
        let (mut pan, more_pan) = self.fades[5].step(e.pan as f64, n, rate);
        let count = e.pieces.round() as f64;
        let piece = (count > 0.0).then(|| (want / count).max(32.0));
        for i in 0..n {
            (g, on, pan) = (g + more, on + more_on, pan + more_pan);
            let mut f = from[i];
            if let Some(long) = piece {
                let at = match t.pos {
                    Some(p) => (p + i as f64) / long,
                    None => self.piece + 1.0 / long,
                }
                .fract();
                self.piece = at;
                f = f.map(|v| v * chop(at, e.piece_shape as f64));
            }
            if e.width != 1.0 {
                widen(&mut f, e.width as f64);
            }
            fed[i] = f.map(|v| v * on);
            out[i][0] += f[0] * g * (1.0 - pan.max(0.0));
            out[i][1] += f[1] * g * (1.0 + pan.min(0.0));
        }
    }
}
/// How loud a piece is on its way from 0 to 1.
fn chop(at: f64, hard: f64) -> f64 {
    // The edges get shorter and the middle longer. On average it stays about as loud.
    let edge = 0.5 - 0.47 * hard;
    let on = 1.0 - 0.45 * hard;
    if at >= on {
        return 0.0;
    }
    let near = (at.min(on - at) / (edge * on)).min(1.0);
    near * near * (3.0 - 2.0 * near) * (1.5 - 0.15 * hard)
}
trait RoundIf {
    fn round_if(self, yes: bool) -> Self;
}
impl RoundIf for f64 {
    fn round_if(self, yes: bool) -> f64 {
        if yes { self.round() } else { self }
    }
}

/// What the parts need to know about the moment.
struct Moment {
    rate: f32,
    bpm: f32,
    freeze: f64,
    /// The place in the song in frames, if it plays.
    pos: Option<f64>,
}

const LINES: usize = 16;
/// Which lines each side hears upside down. They are not rows of the matrix below, so no line stands out.
const SIGNS: [u32; 2] = [0x6a3d, 0x6a3d ^ 0xcb52];
type Row = [f32; LINES];
/// A slice of every line, each with its samples side by side, which the processor handles in groups.
type Rows = [[f32; SLICE]; LINES];
/// Mixes all lines with each other and loses nothing, the fast way for a Hadamard matrix.
fn scatter(v: &mut Rows) {
    let mut half = LINES / 2;
    while half > 0 {
        for i in (0..LINES).step_by(half * 2) {
            let (a, b) = v[i..i + half * 2].split_at_mut(half);
            for (a, b) in a.iter_mut().zip(b) {
                for (a, b) in a.iter_mut().zip(b) {
                    (*a, *b) = (*a + *b, *a - *b);
                }
            }
        }
        half /= 2;
    }
    v.iter_mut().flatten().for_each(|x| *x *= 0.25);
}
/// What makes the kinds of rooms different.
struct Plan {
    /// The shortest and the longest line, as parts of the time sound takes through the room and back.
    lines: [f32; 2],
    /// The blur before the lines, in seconds.
    blur: [f32; 4],
    /// Whether the blur grows with the room.
    grows: bool,
    /// How much of the diffusion knob counts.
    most: f64,
    walls: bool,
    /// Lines come in groups of about equal length, which makes repeats that can be heard.
    groups: usize,
}
fn plan(k: RoomKind) -> Plan {
    match k {
        RoomKind::Room => Plan { lines: [0.16, 0.62], blur: [0.0021, 0.0034, 0.0056, 0.0089], grows: true, most: 0.72, walls: true, groups: 0 },
        RoomKind::Hall => Plan { lines: [0.34, 0.98], blur: [0.0047, 0.0071, 0.0113, 0.0179], grows: true, most: 0.75, walls: true, groups: 0 },
        RoomKind::Plate => Plan { lines: [0.1, 0.42], blur: [0.0013, 0.0029, 0.0053, 0.0107], grows: false, most: 0.8, walls: false, groups: 0 },
        RoomKind::Spring => Plan { lines: [0.27, 0.36], blur: [0.0007, 0.0011, 0.0017, 0.0023], grows: false, most: 0.5, walls: false, groups: 3 },
        RoomKind::Bloom => Plan { lines: [0.4, 1.0], blur: [0.0503, 0.0797, 0.1163, 0.163], grows: true, most: 0.82, walls: false, groups: 0 },
    }
}
/// The speed of sound, in metres per second.
const SOUND: f32 = 343.0;
const WALLS: usize = 20;
/// The tail grains of a spring: how many small sections turn a click into a chirp.
const COIL: usize = 36;

struct Chamber {
    pre: Loop,
    blur: Smear,
    /// All lines, one after another, each of a length that is a power of two.
    lines: Vec<f32>,
    at: usize,
    used: bool,
    /// Length of every line in frames, as it glides, and what it is on its way to.
    len: Row,
    to: Row,
    /// What the lengths, the gains and the walls were worked out for.
    made: Option<(RoomKind, [f32; 6])>,
    walls: [[(usize, f64); 2]; WALLS],
    gain: Row,
    bass: Row,
    damp: Row,
    lo: Row,
    hi: Row,
    even: f64,
    wow_at: f64,
    cuts: [Pass; 2],
    shift: Loop,
    shift_at: f64,
    shift_cuts: [Pass; 2],
    coil: Vec<[f64; 2]>,
    coil_at: usize,
    since: f32,
    gate: Fade,
    fades: [Fade; 4],
    crush: ([f64; 2], f64),
    on: bool,
}
impl Chamber {
    fn new(rate: f32) -> Chamber {
        Chamber {
            pre: Loop::new(2.6, rate),
            blur: Smear::new(0.36, rate, 4),
            lines: vec![0.0; ((0.37 * rate) as usize + 64).next_power_of_two() * LINES],
            at: 0,
            used: false,
            len: [0.0; LINES],
            to: [0.0; LINES],
            made: None,
            walls: [[(0, 0.0); 2]; WALLS],
            gain: [0.0; LINES],
            bass: [0.0; LINES],
            damp: [1.0; LINES],
            lo: [0.0; LINES],
            hi: [0.0; LINES],
            even: 0.0,
            wow_at: 0.0,
            cuts: Default::default(),
            shift: Loop::new(0.16, rate),
            shift_at: 0.0,
            shift_cuts: Default::default(),
            coil: vec![[0.0; 2]; COIL * 32],
            coil_at: 0,
            since: 10.0,
            gate: Fade::default(),
            fades: [Fade::default(); 4],
            crush: ([0.0; 2], 1.0),
            on: false,
        }
    }
    fn clear(&mut self) {
        self.pre.clear();
        self.blur.clear();
        self.shift.clear();
        if std::mem::take(&mut self.used) {
            self.lines.fill(0.0);
            self.coil.fill([0.0; 2]);
        }
        (self.lo, self.hi, self.cuts, self.made) = ([0.0; LINES], [0.0; LINES], Default::default(), None);
        (self.since, self.gate, self.fades, self.on) = (10.0, Fade::default(), [Fade::default(); 4], false);
        self.crush = ([0.0; 2], 1.0);
    }

    /// Lengths, walls and how fast each line fades.
    fn measure(&mut self, r: &Room, rate: f32, freeze: bool) {
        let key = (r.kind, [r.size, r.decay, r.bass, r.crossover, r.damp, freeze as u8 as f32]);
        let moving = self.len != self.to;
        if self.made == Some(key) && !moving {
            return;
        }
        let p = plan(r.kind);
        let through = 2.0 * r.size / SOUND * rate;
        if self.made.is_none_or(|m| m.0 != key.0 || m.1[0] != key.1[0]) {
            for i in 0..LINES {
                // Spread evenly by ear, with a little unevenness so that no two add up.
                let even = i as f32 / (LINES - 1) as f32;
                let odd = ((i * 7 + 3) % LINES) as f32 / LINES as f32 - 0.5;
                let k = if p.groups > 0 { ((i % p.groups) as f32 + odd * 0.12) / p.groups as f32 } else { (even + odd * 0.045).clamp(0.0, 1.0) };
                let long = through * p.lines[0] * (p.lines[1] / p.lines[0]).powf(k);
                self.to[i] = (long.round() as usize | 1).clamp(SLICE * 2 + 9, self.lines.len() / LINES - 600) as f32;
            }
            if self.made.is_none_or(|m| m.0 != key.0) {
                self.len = self.to;
            }
            self.set_walls(r.size, rate, &p);
        }
        self.made = Some(key);
        let c = (TAU * r.damp.min(rate * 0.49) / rate).cos() as f64;
        let mut sum = 0.0;
        for i in 0..LINES {
            let g = 10f64.powf(-3.0 * self.len[i] as f64 / (r.decay * rate) as f64);
            sum += g * g / LINES as f64;
            if freeze {
                (self.gain[i], self.bass[i], self.damp[i]) = (1.0, 0.0, 1.0);
                continue;
            }
            self.gain[i] = g as f32;
            self.bass[i] = (g.powf(1.0 / r.bass as f64) - g) as f32;
            // The one-pole filter that lets through as much again at the damping frequency.
            self.damp[i] = if r.damp >= 20000.0 {
                1.0
            } else {
                let (a, b) = (1.0 - g * g * c, 1.0 - g * g);
                (1.0 - (a - (a * a - b * b).max(0.0).sqrt()) / b) as f32
            };
        }
        // Long rooms gather more sound, so less goes in.
        self.even = ((1.0 - sum) / sum.max(0.05)).max(1e-5).sqrt();
    }

    /// The first reflections, by mirroring the room at its walls.
    fn set_walls(&mut self, size: f32, rate: f32, p: &Plan) {
        self.walls = [[(0, 0.0); 2]; WALLS];
        let (w, l, h) = (size * 0.71, size, size * 0.43);
        let from = [w * 0.42, l * 0.3, h * 0.35];
        let to = [w * 0.53, l * 0.66, h * 0.4];
        let direct = from.iter().zip(to).map(|(a, b)| (a - b) * (a - b)).sum::<f32>().sqrt();
        let mut all = [(0.0f32, [0.0f32; 2]); 64];
        let mut n = 0;
        for x in -2i32..=2 {
            for y in -2i32..=2 {
                for z in -1i32..=1 {
                    let order = x.abs() + y.abs() + z.abs();
                    if order == 0 || order > 3 || n == all.len() {
                        continue;
                    }
                    let mirror = |i: i32, a: f32, wide: f32| if i % 2 == 0 { i as f32 * wide + a } else { (i as f32 + 1.0) * wide - a };
                    let d = [mirror(x, from[0], w) - to[0], mirror(y, from[1], l) - to[1], mirror(z, from[2], h) - to[2]];
                    let far = d.iter().map(|v| v * v).sum::<f32>().sqrt();
                    let side = 0.5 + 0.5 * (d[0] / far).clamp(-1.0, 1.0);
                    let g = direct / far * 0.8f32.powi(order);
                    all[n] = (far - direct, [g * (1.0 - side * 0.85), g * (0.15 + side * 0.85)]);
                    n += 1;
                }
            }
        }
        let all = &mut all[..n];
        all.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let k = if p.walls { 1.0 } else { 0.35 };
        for (to, from) in self.walls.iter_mut().zip(all.iter()) {
            let at = from.0 * k / SOUND * rate;
            // A little apart between the ears.
            *to = [((at * 1.003) as usize + 7, from.1[0] as f64), (at as usize + 11, from.1[1] as f64)];
        }
        for c in 0..2 {
            let sum: f64 = self.walls.iter().map(|w| w[c].1 * w[c].1).sum();
            self.walls.iter_mut().for_each(|w| w[c].1 /= sum.sqrt().max(1e-9));
        }
    }

    fn run(&mut self, x: &[[f64; 2]], out: &mut [[f64; 2]], r: &Room, t: &Moment) {
        if !r.on {
            if self.on {
                self.clear();
            }
            return;
        }
        (self.on, self.used) = (true, true);
        let (n, rate) = (x.len(), t.rate);
        self.measure(r, rate, t.freeze >= 1.0);
        let p = plan(r.kind);
        let mut inn = QUIET;
        let inn = &mut inn[..n];
        inn.copy_from_slice(x);
        self.cuts[0].low_cut(inn, r.low_cut, rate);
        self.cuts[1].high_cut(inn, r.high_cut, rate);
        let top = inn.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
        self.since = if top > 0.05 { 0.0 } else { self.since + n as f32 / rate };
        if r.character == Character::Vintage {
            // As the first digital rooms: few samples a second, and few steps.
            let step = (26000.0 / rate as f64).min(1.0);
            for f in inn.iter_mut() {
                self.crush.1 += step;
                if self.crush.1 >= 1.0 {
                    self.crush.1 -= 1.0;
                    self.crush.0 = f.map(|v| (v * 2048.0).round() / 2048.0);
                }
                *f = self.crush.0;
            }
        }
        self.pre.put(inn);
        let gap = if r.sync { r.pre_steps * 15.0 / t.bpm } else { r.predelay };
        // The slice is already written, so everything lies that much further back.
        let gap = (gap.min(2.0) * rate).round() as usize + n;
        let get = |tape: &Loop, c: usize, i: usize, by: usize| tape.buf[(tape.at + i).wrapping_sub(by) & (tape.buf.len() - 1)][c] as f64;

        let mut near = QUIET;
        let (mut early, more_early) = self.fades[0].step(level(r.early), n, rate);
        if early > 0.0 || more_early != 0.0 {
            for w in self.walls.iter() {
                for c in 0..2 {
                    let (by, g) = w[c];
                    for i in 0..n {
                        near[i][c] += get(&self.pre, c, i, gap + by) * g;
                    }
                }
            }
        }
        let mut wet = QUIET;
        let wet = &mut wet[..n];
        for (i, w) in wet.iter_mut().enumerate() {
            *w = [get(&self.pre, 0, i, gap), get(&self.pre, 1, i, gap)];
        }
        if r.kind == RoomKind::Spring {
            self.springs(wet, rate);
        }
        if r.diffusion > 0.0 {
            let k = if p.grows { (r.size / 22.0).powf(0.6).clamp(0.3, 2.0) } else { 1.0 } * rate;
            let lens: [[usize; 2]; 4] = std::array::from_fn(|i| [(p.blur[i] * k) as usize | 1, (p.blur[i] * k * 1.037) as usize | 1]);
            // It must be over before the room itself is.
            let last = 10f64.powf(-3.0 * lens[3][1] as f64 / (r.decay * r.bass.min(1.0) * 0.7 * rate) as f64);
            self.blur.run(wet, &lens, (r.diffusion as f64 * p.most).min(last));
        }
        self.shimmer(wet, r, rate, n);
        let mut tail = QUIET;
        self.rings(wet, &mut tail[..n], r, t);
        if r.shimmer > 0.0 {
            // Without the highest and lowest tones, which would fold over and pile up, and never very loud.
            let mut again = tail;
            self.shift_cuts[0].low_cut(&mut again[..n], 90.0, rate);
            self.shift_cuts[1].high_cut(&mut again[..n], 9000.0, rate);
            again.iter_mut().flatten().for_each(|v| *v = soft(*v as f32 * 0.68, 1.2) as f64);
            self.shift.put(&again[..n]);
        }

        let (mut late, more_late) = self.fades[1].step(level(r.late), n, rate);
        let (mut g, more) = self.fades[2].step(level(r.level), n, rate);
        let shut = r.gate > 0.0 && self.since > r.gate;
        // Closes within about 20 milliseconds, and opens at once.
        let from = self.gate.0.unwrap_or(1.0);
        let to = if shut { from * (-(n as f64) / (0.006 * rate as f64)).exp() } else { 1.0 };
        self.gate.0 = Some(to);
        for i in 0..n {
            (early, late, g) = (early + more_early, late + more_late, g + more);
            let k = g * (from + (to - from) * i as f64 / n as f64);
            let mut f: [f64; 2] = std::array::from_fn(|c| (near[i][c] * early + tail[i][c] * late) * k);
            if r.width != 1.0 {
                widen(&mut f, r.width as f64);
            }
            out[i][0] += f[0];
            out[i][1] += f[1];
        }
    }

    /// High tones run slower through a spring than low ones up to its limit, which makes the twang.
    fn springs(&mut self, x: &mut [[f64; 2]], rate: f32) {
        let far = ((rate / 9400.0) as usize).clamp(1, 31);
        for f in x {
            for s in self.coil.chunks_exact_mut(32) {
                let at = self.coil_at;
                let old = s[(at + 32 - far) & 31];
                for c in 0..2 {
                    let v = f[c] - 0.62 * old[c];
                    s[at][c] = v;
                    f[c] = old[c] + 0.62 * v;
                }
            }
            self.coil_at = (self.coil_at + 1) & 31;
        }
    }

    /// Adds the tail at another pitch to what goes in.
    fn shimmer(&mut self, x: &mut [[f64; 2]], r: &Room, rate: f32, n: usize) {
        let (mut g, more) = self.fades[3].step(r.shimmer as f64, n, rate);
        if g == 0.0 && more == 0.0 {
            return;
        }
        let long = 0.07 * rate as f64;
        let step = (1.0 - 2f64.powf(r.shimmer_pitch as f64 / 12.0)) / long;
        for (i, f) in x.iter_mut().enumerate() {
            g += more;
            let mut y = [0.0; 2];
            for head in [0.0, 0.5] {
                let at = (self.shift_at + head).rem_euclid(1.0);
                let loud = (at * std::f64::consts::PI).sin();
                for c in 0..2 {
                    y[c] += self.shift.back(c, i, at * long + (SLICE + 3) as f64) * loud;
                }
            }
            self.shift_at = (self.shift_at + step).rem_euclid(1.0);
            f[0] += y[0] * g;
            f[1] += y[1] * g;
        }
    }

    /// Sixteen lines that feed each other.
    fn rings(&mut self, x: &[[f64; 2]], out: &mut [[f64; 2]], r: &Room, t: &Moment) {
        let (n, rate) = (x.len(), t.rate);
        let size = self.lines.len() / LINES;
        let mask = size - 1;
        let mut from = [[0.0f32; 2]; LINES];
        let wow = r.wow * 0.001 * rate;
        for i in 0..LINES {
            let before = self.len[i];
            // Another size glides there, a part of a frame at a time, which bends the pitch only slightly.
            let most = 0.012 * n as f32;
            self.len[i] = if (self.to[i] - before).abs() <= most { self.to[i] } else { before + (self.to[i] - before).clamp(-most, most) };
            let at = |t: f64| wow * ((t * (0.71 + 0.041 * i as f64) + i as f64 * 0.381).fract() as f32 * TAU).sin();
            let next = self.wow_at + (r.wow_rate / rate) as f64 * n as f64;
            from[i] = if wow > 0.0 { [before + wow + at(self.wow_at), self.len[i] + wow + at(next)] } else { [before, self.len[i]] };
        }
        self.wow_at += (r.wow_rate / rate) as f64 * n as f64;
        let low = 1.0 - (-TAU * r.crossover / rate).exp();
        let open = (1.0 - t.freeze) * self.even;
        // Every line by itself first, whose samples lie side by side.
        let mut rows: Rows = [[0.0; SLICE]; LINES];
        for ((line, row), f) in self.lines.chunks_exact(size).zip(&mut rows).zip(&from) {
            let hold = |by: f32| by.clamp(SLICE as f32 + 3.0, mask as f32 - 4.0);
            let (a, b) = (hold(f[0]), hold(f[1]));
            // Three more on either side, for the curve between the samples.
            let first = a.max(b) as usize + 2;
            let mut near = [0.0f32; SLICE * 3];
            let count = (n + first - a.min(b) as usize + 2).min(near.len());
            for (i, v) in near[..count].iter_mut().enumerate() {
                *v = line[(self.at + i).wrapping_sub(first) & mask];
            }
            if a == b && a.fract() == 0.0 {
                row[..n].copy_from_slice(&near[2..2 + n]);
                continue;
            }
            let grow = (b - a) / n as f32;
            for (i, r) in row[..n].iter_mut().enumerate() {
                let by = a + grow * i as f32;
                let whole = by as usize;
                let t = by - whole as f32;
                let k = (i + first - whole).min(near.len() - 2);
                let [a, b, c, d] = [near[k + 1], near[k], near[k - 1], near[k - 2]];
                *r = b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)));
            }
        }
        // The filters have to go one sample at a time, but all lines at once.
        for i in 0..n {
            let mut v: Row = std::array::from_fn(|l| rows[l][i]);
            for l in 0..LINES {
                self.hi[l] += (v[l] - self.hi[l]) * self.damp[l];
                self.lo[l] += (self.hi[l] - self.lo[l]) * low;
                v[l] = self.hi[l] * self.gain[l] + self.lo[l] * self.bass[l];
            }
            rows.iter_mut().zip(v).for_each(|(r, v)| r[i] = v);
        }
        // Two different mixtures, so that the sides have nothing in common.
        let mut heard = [[0.0f32; SLICE]; 2];
        for (h, signs) in heard.iter_mut().zip(SIGNS) {
            for (l, row) in rows.iter().enumerate() {
                let g = if signs >> l & 1 == 0 { 0.25 } else { -0.25 };
                h.iter_mut().zip(row).for_each(|(h, v)| *h += v * g);
            }
        }
        out.iter_mut().enumerate().for_each(|(i, o)| *o = [heard[0][i] as f64, heard[1][i] as f64]);
        match r.character {
            Character::Clean | Character::Vintage => {}
            Character::Warm => rows.iter_mut().flatten().for_each(|x| *x = soft(*x, 1.1)),
            Character::Aggressive => rows.iter_mut().flatten().for_each(|x| *x = soft(*x, 0.32)),
        }
        scatter(&mut rows);
        let mut put = [[0.0f32; SLICE]; 2];
        for (i, f) in x.iter().enumerate() {
            (put[0][i], put[1][i]) = ((f[0] * open) as f32, (f[1] * open) as f32);
        }
        for (l, (line, row)) in self.lines.chunks_exact_mut(size).zip(&mut rows).enumerate() {
            let g = if l & 4 == 0 { 1.0 } else { -1.0 };
            row.iter_mut().zip(&put[l & 1]).for_each(|(r, p)| *r += p * g);
            for (i, v) in row[..n].iter().enumerate() {
                line[(self.at + i) & mask] = *v;
            }
        }
        self.at = (self.at + n) & mask;
        if r.character == Character::Aggressive {
            // Quiet parts of the tail come up, loud ones are held.
            out.iter_mut().flatten().for_each(|v| *v = soft(*v as f32 * 2.2, 0.8) as f64 * 0.58);
        }
    }
}
pub struct Player {
    rate: f32,
    mover: Mover,
    units: Vec<Unit>,
    room: Chamber,
    space: Hall,
    space_pre: Loop,
    cuts: [Pass; 4],
    tilt: [f64; 2],
    loud: f32,
    fades: [Fade; 9],
}
impl Player {
    pub fn new(rate: f32) -> Player {
        Player {
            rate,
            mover: Mover::new(),
            units: (0..ECHOES).map(|_| Unit::new(rate)).collect(),
            room: Chamber::new(rate),
            space: Hall::new(rate),
            space_pre: Loop::new(2.1, rate),
            cuts: Default::default(),
            tilt: [0.0; 2],
            loud: 0.0,
            fades: [Fade::default(); 9],
        }
    }
    pub fn clear(&mut self) {
        self.mover = Mover::new();
        self.units.iter_mut().filter(|u| u.on).for_each(Unit::clear);
        self.room.clear();
        self.space.clear();
        self.space_pre.clear();
        (self.cuts, self.tilt, self.loud, self.fades) = (Default::default(), [0.0; 2], 0.0, [Fade::default(); 9]);
    }

    pub fn run(&mut self, buf: &mut [[f32; 2]], fx: &EchoRoom, s: &Scene) -> bool {
        let mut pos = s.pos;
        for part in buf.chunks_mut(SLICE) {
            self.mover.step(&fx.motion, part, self.rate, pos, s.ticks);
            let mut sound = fx.sound;
            fx.motion.bend(&self.mover.now, |to, by| {
                if let Some(k) = sound.knob(to) {
                    nudge(k, by);
                }
            });
            let t = Moment { rate: self.rate, bpm: s.bpm, freeze: sound.whole.freeze as f64, pos: pos.map(|p| p / s.ticks.max(1e-9)) };
            self.slice(part, fx, &sound, &t);
            pos = pos.map(|p| p + s.ticks * part.len() as f64);
        }
        true
    }

    fn slice(&mut self, buf: &mut [[f32; 2]], fx: &EchoRoom, s: &EchoSound, t: &Moment) {
        let (n, rate, w) = (buf.len(), self.rate, &s.whole);
        let mut inn = QUIET;
        let inn = &mut inn[..n];
        let (mut g, more) = self.fades[0].step(level(w.input), n, rate);
        let mut top = 0.0f32;
        for (i, f) in inn.iter_mut().zip(buf.iter()) {
            g += more;
            let x = f.map(|v| v as f64 * g);
            top = top.max(f[0].abs()).max(f[1].abs());
            let (m, d) = ((x[0] + x[1]) * 0.5, (x[0] - x[1]) * 0.5);
            *i = match w.side {
                Side::Both => x,
                Side::Left => [x[0], 0.0],
                Side::Right => [0.0, x[1]],
                Side::Mid => [m, m],
                Side::Sides => [d, -d],
            };
        }
        let mut wet = QUIET;
        let wet = &mut wet[..n];
        let mut fed = QUIET;
        for (u, e) in self.units.iter_mut().zip(&s.echo) {
            u.run(inn, &mut fed[..n], wet, e, t);
        }
        let mut into = QUIET;
        let more_of = |into: &mut Block, from: &[[f64; 2]], (mut g, more): (f64, f64)| {
            for (i, f) in into.iter_mut().zip(from) {
                g += more;
                (i[0], i[1]) = (i[0] + f[0] * g, i[1] + f[1] * g);
            }
        };
        into[..n].copy_from_slice(inn);
        more_of(&mut into, wet, self.fades[1].step(s.room.echoes as f64, n, rate));
        let mut room = QUIET;
        self.room.run(&into[..n], &mut room[..n], &s.room, t);
        if s.space.on && fx.made.0.is_some() {
            let p = &s.space;
            into[..n].copy_from_slice(inn);
            more_of(&mut into, wet, self.fades[2].step(p.echoes as f64, n, rate));
            more_of(&mut into, &room[..n], self.fades[3].step(p.room as f64, n, rate));
            let gap = if p.sync { p.pre_steps * 15.0 / t.bpm } else { p.predelay };
            let gap = (gap.min(2.0) * rate).round() as usize;
            self.space_pre.put(&into[..n]);
            for (i, f) in into[..n].iter_mut().enumerate() {
                *f = std::array::from_fn(|c| self.space_pre.back(c, i, (gap + n) as f64));
                widen(f, p.in_width as f64);
                *f = f.map(|v| v * (1.0 - t.freeze));
            }
            self.space.run(&mut into[..n], fx.made.0.as_deref());
            self.cuts[2].low_cut(&mut into[..n], p.low_cut, rate);
            self.cuts[3].high_cut(&mut into[..n], p.high_cut, rate);
            into[..n].iter_mut().for_each(|f| widen(f, p.width as f64));
            more_of(&mut room, &into[..n], self.fades[4].step(level(p.level), n, rate));
        }
        wet.iter_mut().zip(&room).for_each(|(w, r)| (w[0], w[1]) = (w[0] + r[0], w[1] + r[1]));
        self.cuts[0].low_cut(wet, w.low_cut, rate);
        self.cuts[1].high_cut(wet, w.high_cut, rate);

        // Louder than -50 dB begins to push the echoes down, -20 dB does so fully.
        let slow = (-(n as f32) / (w.duck_release * 0.4 * rate)).exp();
        self.loud = if top > self.loud { top + (self.loud - top) * (-(n as f32) / (0.004 * rate)).exp() } else { top + (self.loud - top) * slow };
        let push = ((20.0 * self.loud.max(1e-6).log10() + 50.0) / 30.0).clamp(0.0, 1.0);
        let (mut wg, more_wet) = self.fades[5].step(level(w.wet) * db(-w.duck * push) as f64, n, rate);
        let (mut dg, more_dry) = self.fades[6].step(level(w.dry), n, rate);
        let (mut all, more_all) = self.fades[7].step(db(w.level) as f64, n, rate);
        let (mut wide, more_wide) = self.fades[8].step(w.width as f64, n, rate);
        let split = 1.0 - (-std::f64::consts::TAU * 1000.0 / rate as f64).exp();
        let (under, over) = (db(-w.tone * 0.5) as f64, db(w.tone * 0.5) as f64);
        for (f, w) in buf.iter_mut().zip(wet.iter_mut()) {
            (wg, dg, all, wide) = (wg + more_wet, dg + more_dry, all + more_all, wide + more_wide);
            for c in 0..2 {
                self.tilt[c] += (w[c] - self.tilt[c]) * split;
                w[c] = self.tilt[c] * under + (w[c] - self.tilt[c]) * over;
            }
            widen(w, wide);
            for c in 0..2 {
                f[c] = ((f[c] as f64 * dg + w[c] * wg) * all) as f32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::Large;
    use crate::sounds::Settings;

    const RATE: f32 = 48000.0;
    fn play(fx: &EchoRoom, x: &[[f32; 2]]) -> Vec<[f32; 2]> {
        let mut fx = fx.clone();
        fx.ready(RATE);
        let mut p = Player::new(RATE);
        let mut out = x.to_vec();
        for part in out.chunks_mut(256) {
            p.run(part, &fx, &Scene { rate: RATE, bpm: 120.0, pos: None, ticks: 120.0 * 96.0 / 60.0 / RATE as f64, key: &[] });
        }
        out
    }
    /// Only what is added: nothing on, and no original.
    fn bare(f: impl FnOnce(&mut EchoRoom)) -> EchoRoom {
        let mut e = EchoRoom::default();
        e.sound.whole.dry = -60.0;
        e.sound.room.on = false;
        e.sound.room.level = 0.0;
        e.sound.echo[0].level = 0.0;
        e.sound.echo[0].on = false;
        f(&mut e);
        e
    }
    fn click(n: usize) -> Vec<[f32; 2]> {
        let mut x = vec![[0.0; 2]; n];
        x[0] = [0.5; 2];
        x
    }
    fn noise(n: usize) -> Vec<[f32; 2]> {
        let mut r = [Rng(77), Rng(1234567)];
        (0..n).map(|_| [r[0].next() * 0.2, r[1].next() * 0.2]).collect()
    }
    fn tone(hz: f32, loud: f32, n: usize) -> Vec<[f32; 2]> {
        (0..n).map(|i| [(TAU * hz * i as f32 / RATE).sin() * loud; 2]).collect()
    }
    fn power(x: &[[f32; 2]]) -> f64 {
        10.0 * (x.iter().flatten().map(|v| (*v as f64).powi(2)).sum::<f64>() / (2 * x.len()) as f64).max(1e-20).log10()
    }
    fn to_db(v: f32) -> f32 {
        20.0 * v.abs().max(1e-9).log10()
    }
    fn near(a: f32, b: f32, by: f32, what: &str) {
        assert!((a - b).abs() <= by, "{what}: {a} and not {b}");
    }

    #[test]
    fn echoes_come_exactly_when_and_as_loud_as_the_knobs_say() {
        for (secs, fb) in [(0.1, 0.5), (0.25, 0.9), (0.00313, 0.3), (0.35, 0.05)] {
            let fx = bare(|e| {
                let u = &mut e.sound.echo[0];
                (u.on, u.sync, u.secs, u.feedback, u.level) = (true, false, secs, fb, -6.0);
            });
            let y = play(&fx, &click(96000));
            let t = (secs * RATE).round() as usize;
            for k in 1..=3 {
                near(to_db(y[t * k][0]), to_db(0.5) - 6.0 + to_db(fb) * (k - 1) as f32, 0.01, "repeat");
            }
            assert!(y.iter().enumerate().all(|(i, f)| i % t == 0 || f[0].abs() < 1e-6), "only at its times");
        }
        // Three steps at 120 BPM are 0.375 seconds. The right side comes a tenth of that later.
        let y = play(&bare(|e| (e.sound.echo[0].on, e.sound.echo[0].offset) = (true, 0.1)), &click(48000));
        assert!(y[18000][0] == 0.5 && y[19800][1] == 0.5 && y[18000][1] == 0.0);
        // From left to right and back.
        let y = play(&bare(|e| (e.sound.echo[0].on, e.sound.echo[0].way) = (true, Way::PingPong)), &click(60000));
        assert!(y[18000][0] > 0.5 && y[18000][1] == 0.0 && y[36000][1] > 0.2 && y[36000][0] == 0.0);
        // One feeds the next: 0.375 and then 0.5 seconds.
        let y = play(&bare(|e| {
            (e.sound.echo[0].on, e.sound.echo[1].on, e.sound.echo[0].next, e.sound.echo[0].feedback) = (true, true, 0.5, 0.0);
            (e.sound.echo[1].input, e.sound.echo[1].level, e.sound.echo[1].feedback) = (-60.0, 0.0, 0.0);
        }), &click(60000));
        near(y[42000][0], 0.25, 1e-4, "fed");
    }

    #[test]
    fn characters_keep_the_feedback_and_differ() {
        let mut seen: Vec<Vec<[f32; 2]>> = vec![];
        for c in Character::ALL {
            let fx = bare(|e| {
                (e.sound.echo[0].on, e.sound.echo[0].feedback) = (true, 0.8);
                e.set_character(*c);
            });
            let mut x = tone(1000.0, 0.02, 9600);
            x.resize(80000, [0.0; 2]);
            let y = play(&fx, &x);
            let at = |k: usize| power(&y[18000 * k + 2000..18000 * k + 8000]) as f32;
            println!("CHAR {c:?} first {:.2} ratio {:.2} {:.2}", at(1) - power(&x[2000..8000]) as f32, at(2) - at(1), at(3) - at(2));
            near(at(1), power(&x[2000..8000]) as f32, 0.3, "first");
            near(at(3) - at(2), to_db(0.8), 0.3, "ratio");
            let y = play(&fx, &noise(60000));
            for s in &seen {
                let d: Vec<_> = y.iter().zip(s).map(|(a, b)| [a[0] - b[0], a[1] - b[1]]).collect();
                assert!(power(&d) > power(&y) - 20.0);
            }
            seen.push(y);
        }
    }

    /// Seconds to fall by 60 dB around a frequency, from how fast it falls between -5 and -35 dB.
    fn decay(y: &[[f32; 2]], hz: f32) -> f32 {
        let mut z = vec![[0.0f64; 2]; y.len()];
        z.iter_mut().zip(y).for_each(|(z, y)| *z = y.map(|v| v as f64));
        let mut p = Pass::default();
        z.chunks_mut(SLICE).for_each(|c| p.run(c, Some(CurveKind::Band), Slope::S24, hz, 6.0, 0.0, RATE));
        // What is still to come, from every moment on.
        let mut left: Vec<f64> = z.iter().map(|f| f[0] * f[0] + f[1] * f[1]).collect();
        for i in (0..left.len() - 1).rev() {
            left[i] += left[i + 1];
        }
        let find = |d: f64| left.iter().position(|v| 10.0 * (v / left[0]).log10() < d).unwrap() as f32;
        (find(-35.0) - find(-5.0)) / RATE * 2.0
    }
    #[test]
    fn a_room_fades_as_fast_as_the_knobs_say() {
        for kind in RoomKind::ALL {
            for (size, long, bass, damp) in [(12.0, 0.8, 1.0, 20000.0), (25.0, 2.0, 2.0, 5000.0), (45.0, 6.0, 0.5, 8000.0)] {
                let fx = bare(|e| {
                    let r = &mut e.sound.room;
                    (r.on, r.kind, r.size, r.decay, r.bass, r.damp, r.crossover, r.early) = (true, *kind, size, long, bass, damp, 180.0, -60.0);
                });
                let y = play(&fx, &click((long * 1.6 * RATE) as usize + 24000));
                let (mid, low, high) = (decay(&y, 1100.0), decay(&y, 50.0), decay(&y, damp.min(8000.0)));
                println!("DECAY {kind:?} {size} m {long} s: mid {mid:.2} bass {low:.2} (x{bass}) at {damp}: {high:.2}");
                near(mid / long, 1.0, 0.09, "middle");
                near(low / long / bass, 1.0, 0.2, "bass");
                // The slow blur of Bloom rings a little longer than its treble.
                if damp < 20000.0 && *kind != RoomKind::Bloom {
                    near(high / long, 0.5, 0.07, "damping");
                }
            }
        }
    }

    #[test]
    fn a_room_is_as_loud_as_the_sound_for_every_kind_and_character() {
        for kind in RoomKind::ALL {
            for c in Character::ALL {
                for long in [0.6, 3.0] {
                    let fx = bare(|e| {
                        let r = &mut e.sound.room;
                        (r.on, r.kind, r.decay, r.early, r.damp, r.character) = (true, *kind, long, -60.0, 20000.0, *c);
                        r.wow = 0.0;
                    });
                    let x = noise(48000 * 6);
                    let y = play(&fx, &x);
                    let d = power(&y[48000 * 4..]) - power(&x);
                    println!("ROOM {kind:?} {c:?} {long}: {d:.2} left {:.2} right {:.2}", power(&y[48000 * 4..].iter().map(|f| [f[0]; 2]).collect::<Vec<_>>()), power(&y[48000 * 4..].iter().map(|f| [f[1]; 2]).collect::<Vec<_>>()));
                    assert!(d.abs() < 1.7, "{kind:?} {c:?} {d}");
                }
            }
        }
        // The gap before it is exact.
        let of = |gap: f32| {
            let y = play(&bare(|e| (e.sound.room.on, e.sound.room.predelay, e.sound.room.early, e.sound.room.wow) = (true, gap, -60.0, 0.0)), &click(48000));
            y.iter().position(|f| f[0].abs() > 1e-6).unwrap()
        };
        let (a, b) = (of(0.0), of(0.25));
        assert_eq!(b - a, 12000, "{a} {b}");
    }

    #[test]
    fn a_space_is_the_same_as_working_it_out_one_by_one() {
        let fx = bare(|e| {
            (e.sound.space.on, e.sound.space.level) = (true, 0.0);
            (e.make.source, e.make.length) = (Source::Burst, 0.42);
        });
        let mut x = noise(30000);
        x[20000..].fill([0.0; 2]);
        x.resize(52000, [0.0; 2]);
        // A click gives the space itself.
        let space: Vec<_> = play(&fx, &click(24000)).iter().map(|f| f.map(|v| v * 2.0)).collect();
        near(space.iter().map(|f| f[0] * f[0]).sum::<f32>(), 1.0, 0.1, "all of it");
        assert!(space[1][0] != 0.0 && space[20200][0].abs() < 1e-6 && space[20150][0].abs() + space[20100][0].abs() > 0.0);
        let y = play(&fx, &x);
        for i in (0..52000).step_by(577) {
            for c in 0..2 {
                let want: f64 = (0..=i.min(20200)).map(|k| space[k][c] as f64 * x[i - k][c] as f64).sum();
                near(y[i][c], want as f32, 2e-5, "sample");
            }
        }
        // Its tone is as it was drawn, and nothing comes before the click.
        let of = |v: Value| {
            let mut fx = fx.clone();
            Settings::turn(&mut fx, v.as_object().unwrap()).unwrap().unwrap();
            play(&fx, &click(65536))
        };
        use serde_json::{Value, json};
        let (plain, drawn) = (of(json!({"space.source": "Box", "space.even": true})), of(json!({"space.source": "Box", "space.tone": {"200": 0, "1000": 12, "5000": 0}})));
        let at = |y: &[[f32; 2]], hz: f64| {
            let sum = y.iter().enumerate().fold((0.0, 0.0), |(a, b), (i, f)| {
                let (s, c) = (std::f64::consts::TAU * hz * i as f64 / RATE as f64).sin_cos();
                (a + f[0] as f64 * c, b + f[0] as f64 * s)
            });
            20.0 * sum.0.hypot(sum.1).log10()
        };
        let rise = (at(&drawn, 1000.0) - at(&plain, 1000.0)) - (at(&drawn, 100.0) - at(&plain, 100.0));
        near(rise as f32, 12.0, 0.4, "drawn tone");
    }

    #[test]
    fn it_holds_ducks_and_never_runs_away() {
        // Frozen, it is as loud ten seconds later.
        let mut fx = bare(|e| {
            (e.sound.room.on, e.sound.echo[0].on, e.sound.echo[0].feedback) = (true, true, 0.7);
            e.sound.room.wow = 0.0;
        });
        fx.ready(RATE);
        let mut p = Player::new(RATE);
        let mut x = noise(48000 * 12);
        for (i, part) in x.chunks_mut(256).enumerate() {
            fx.sound.whole.freeze = (i > 187) as u8 as f32;
            p.run(part, &fx, &Scene { rate: RATE, bpm: 120.0, pos: None, ticks: 0.004, key: &[] });
        }
        let (a, b) = (power(&x[72000..120000]), power(&x[48000 * 10..48000 * 11]));
        println!("FREEZE {a:.2} {b:.2}");
        assert!((a - b).abs() < 1.0);
        // Everything turned to its end, for every kind, with noise and with steps.
        for (i, kind) in RoomKind::ALL.iter().enumerate() {
            let mut fx = EchoRoom::default();
            for k in ["echo1.feedback", "echo1.drive", "echo1.smear", "echo1.wow", "echo1.resonance", "echo1.next", "room.shimmer", "room.decay", "room.wow", "room.bass"] {
                let (v, r) = fx.knob(k).unwrap();
                *v = r.hi;
            }
            fx.sound.echo[1] = fx.sound.echo[0];
            fx.sound.echo[1].secs = 0.001;
            fx.sound.echo[1].sync = false;
            fx.sound.echo[0].kind = Cut::Low;
            fx.sound.room.kind = *kind;
            fx.sound.room.size = [2.0, 60.0][i % 2];
            fx.set_character(Character::ALL[i % 4]);
            let y = play(&fx, &noise(48000 * 8));
            let top = y.iter().flatten().fold(0f32, |m, v| m.max(v.abs()));
            println!("WILD {kind:?} {top:.2}");
            if std::env::var("WILD").is_ok() {
                for k in ["echo1.feedback", "echo1.drive", "echo1.smear", "echo1.wow", "echo1.resonance", "echo1.next", "room.shimmer", "room.decay", "room.wow", "room.bass", "room.diffusion", "room.echoes"] {
                    let mut g = fx.clone();
                    let base = *EchoRoom::default().knob(k).unwrap().0;
                    *g.knob(k).unwrap().0 = if k == "room.diffusion" || k == "room.echoes" { 0.0 } else { base };
                    let top = play(&g, &noise(48000 * 8)).iter().flatten().fold(0f32, |m, v| m.max(v.abs()));
                    println!("  without {k} {top:.2}");
                }
            }
            assert!(top.is_finite() && top < 12.0);
        }
        // It steps back while the sound plays.
        let quiet = |duck: f32| {
            let fx = bare(|e| (e.sound.echo[0].on, e.sound.whole.duck) = (true, duck));
            power(&play(&fx, &noise(96000))[48000..])
        };
        near((quiet(0.0) - quiet(12.0)) as f32, 12.0, 0.2, "ducking");
    }

    /// `cargo test --release speed -- --ignored --nocapture` tells what the parts cost.
    #[test]
    #[ignore]
    fn speed() {
        let x = noise(48000 * 10);
        type Set = fn(&mut EchoRoom);
        let all: [(&str, Set); 11] = [
            ("nothing", |_| {}),
            ("echo", |e| e.sound.echo[0].on = true),
            ("echo with a filter", |e| (e.sound.echo[0].on, e.sound.echo[0].kind) = (true, Cut::Low)),
            ("echo, all", |e| {
                let u = &mut e.sound.echo[0];
                (u.on, u.kind, u.drive, u.smear, u.wow, u.character) = (true, Cut::Low, 6.0, 0.5, 1.0, Character::Vintage);
            }),
            ("room", |e| e.sound.room.on = true),
            ("room, still", |e| (e.sound.room.on, e.sound.room.wow) = (true, 0.0)),
            ("room, no walls", |e| (e.sound.room.on, e.sound.room.early) = (true, -60.0)),
            ("room, no blur", |e| (e.sound.room.on, e.sound.room.diffusion) = (true, 0.0)),
            ("room, shimmer", |e| (e.sound.room.on, e.sound.room.shimmer) = (true, 0.5)),
            ("springs", |e| (e.sound.room.on, e.sound.room.kind) = (true, RoomKind::Spring)),
            ("space", |e| (e.sound.space.on, e.make.source, e.make.length) = (true, Source::Burst, 3.0)),
        ];
        for (name, f) in all {
            let fx = bare(f);
            play(&fx, &x[..4800]);
            let t = std::time::Instant::now();
            play(&fx, &x);
            println!("{name}: {:.2}% of a core", t.elapsed().as_secs_f32() * 10.0);
        }
    }

    #[test]
    fn another_time_keeps_the_pitch_or_slides() {
        for (change, bends) in [(Change::Keep, false), (Change::Slide, true)] {
            let mut fx = bare(|e| {
                let u = &mut e.sound.echo[0];
                (u.on, u.sync, u.secs, u.feedback, u.change, u.slide) = (true, false, 0.3, 0.0, change, 0.3);
            });
            fx.ready(RATE);
            let mut p = Player::new(RATE);
            let mut x = tone(500.0, 0.3, 96000);
            for (i, part) in x.chunks_mut(256).enumerate() {
                fx.sound.echo[0].secs = if i > 187 { 0.2 } else { 0.3 };
                p.run(part, &fx, &Scene { rate: RATE, bpm: 120.0, pos: None, ticks: 0.004, key: &[] });
            }
            // A pure tone bends by a certain amount from one sample to the next. A click bends more.
            let bend = x[40000..].windows(3).map(|w| (w[0][0] - 2.0 * w[1][0] + w[2][0]).abs()).fold(0f32, f32::max);
            let crossings = x[48200..55000].windows(2).filter(|w| w[0][0] <= 0.0 && w[1][0] > 0.0).count();
            println!("TIME {change:?} bend {bend:.5} crossings {crossings}");
            assert!(bend < 0.3 * (TAU * 500.0 / RATE).powi(2) * 3.5, "it clicks");
            assert_eq!(crossings > 75, bends);
        }
    }
}
