//! What all notes go through together: the body, strings that ring along, wah, talk box, amplifier, loudspeaker and
//! turning speaker.

use super::*;
use crate::bass::Character;

const RINGS: usize = 12;
const RING: usize = 4096;
type Frame = [f32; 2];

fn both(x: Frame, mut f: impl FnMut(usize, f32) -> f32) -> Frame {
    [f(0, x[0]), f(1, x[1])]
}
/// A gentle slope: how much of a step a one-pole filter goes each frame.
fn pole(hz: f32, rate: f32) -> f32 {
    1.0 - (-TAU * hz / rate).exp()
}

/// Body, sympathetic strings, wah and talk box. Works in short stretches, so that links move it smoothly.
pub(super) struct Board {
    peaks: [[Svf; 2]; RESONATORS],
    body: f32,
    rings: Vec<f32>,
    ring_at: usize,
    ring_low: [f32; RINGS],
    ring_in: f32,
    wah: [Svf; 2],
    wah_g: f32,
    wave: f32,
    loud: f32,
    mouth: [[Svf; 2]; 3],
    tone: f32,
}
impl Board {
    pub(super) fn new() -> Board {
        Board::with(vec![0.0; RINGS * RING])
    }
    fn with(rings: Vec<f32>) -> Board {
        Board {
            peaks: Default::default(),
            body: 0.0,
            rings,
            ring_at: 0,
            ring_low: [0.0; RINGS],
            ring_in: 0.0,
            wah: Default::default(),
            wah_g: 0.0,
            wave: 0.0,
            loud: 0.0,
            mouth: Default::default(),
            tone: 0.0,
        }
    }
    pub(super) fn clear(&mut self) {
        // The memory stays the same, because this runs while sound is made.
        *self = Board::with(std::mem::take(&mut self.rings));
        self.rings.fill(0.0);
    }
    /// How long it can ring after the last note.
    pub(super) fn tail(s: &Shared) -> f32 {
        let body = if s.body.mix > 0.0 { s.peaks().iter().map(|p| p.ring).fold(0.0, f32::max) * s.body.ring } else { 0.0 };
        let rings = if s.sympathy.level > SILENT { s.sympathy.decay } else { 0.0 };
        body.max(rings) + 0.1
    }
    pub(super) fn run(&mut self, x: &mut [Frame], s: &Shared, open: &[u8], pedal: bool, c: Character, rate: f32) {
        let n = x.len();
        let per = 1.0 / n as f32;
        // The body.
        let mix = s.body.mix;
        if mix > 0.0 || self.body > 0.0 {
            let from = std::mem::replace(&mut self.body, mix);
            let mut wet = [[0.0f32; 2]; SLICE];
            for (p, f) in s.peaks().iter().zip(&mut self.peaks).filter(|p| p.0.on) {
                let hz = (p.hz / s.body.size).clamp(20.0, rate * 0.45);
                let q = (PI * hz * p.ring * s.body.ring / 6.907_755).max(0.5);
                let (g, k, gain) = (svf_g(hz, rate), 1.0 / q, db(p.level + 5.0) / q);
                for (w, v) in wet.iter_mut().zip(x.iter()) {
                    for c in 0..2 {
                        w[c] += f[c].run(v[c], g, k).1 * gain;
                    }
                }
            }
            for (i, (v, w)) in x.iter_mut().zip(&wet).enumerate() {
                let m = from + (mix - from) * (i + 1) as f32 * per;
                *v = both(*v, |c, d| d * (1.0 - m) + w[c] * m);
            }
        }
        // Strings that ring along.
        let y = &s.sympathy;
        if y.level > SILENT {
            let goal = if y.with_pedal && !pedal { 0.0 } else { 1.0 };
            let secs = if goal == 0.0 { 0.15 } else { y.decay };
            let level = db(y.level);
            let many = if y.strings == Sympathy::Notes { RINGS } else { open.len().min(RINGS) };
            let dull = pole(500.0 * 2f32.powf(4.6 * y.bright), rate);
            let from = std::mem::replace(&mut self.ring_in, goal);
            let mut wet = [[0.0f32; 2]; SLICE];
            for i in 0..many {
                let key = if y.strings == Sympathy::Notes { 48.0 + i as f32 } else { open[i] as f32 };
                let hz = key_hz(key);
                let round = rate / hz;
                // The gentle filter is a bit late.
                let back = (round - (1.0 - dull) / dull).clamp(2.0, (RING - 4) as f32);
                let keep = (-6.907_755 / (hz * secs)).exp();
                let line = &mut self.rings[i * RING..][..RING];
                let (whole, part) = (back as usize, back.fract());
                let side = [1.0 - 0.6 * (i % 2) as f32, 0.4 + 0.6 * (i % 2) as f32];
                for (j, v) in x.iter().enumerate() {
                    let at = self.ring_at + j;
                    let get = |b: usize| line[(at + RING - b) % RING];
                    let r = get(whole) + (get(whole + 1) - get(whole)) * part;
                    self.ring_low[i] += (r - self.ring_low[i]) * dull;
                    let r = self.ring_low[i] * keep;
                    let feed = from + (goal - from) * (j + 1) as f32 * per;
                    line[at % RING] = r + (v[0] + v[1]) * 0.5 * feed * (1.0 - keep) * 3.0;
                    wet[j][0] += r * side[0] * level;
                    wet[j][1] += r * side[1] * level;
                }
            }
            self.ring_at = (self.ring_at + n) % RING;
            for (v, w) in x.iter_mut().zip(&wet) {
                *v = [v[0] + w[0], v[1] + w[1]];
            }
        }
        // The wah.
        let w = &s.wah;
        if w.on {
            let peak = x.iter().fold(0f32, |m, v| m.max(v[0].abs()).max(v[1].abs()));
            let pace = if peak > self.loud { 0.004 } else { 0.18 };
            self.loud += (peak - self.loud) * (1.0 - (-(n as f32) / rate / pace).exp());
            let swing = 0.5 - 0.5 * (self.wave * TAU).cos();
            self.wave = (self.wave + w.rate * n as f32 / rate).fract();
            let place = (w.position + w.touch * (self.loud * 3.0).min(1.0) + w.wave * swing).clamp(0.0, 1.0);
            let to = svf_g(350.0 * (2500.0f32 / 350.0).powf(place), rate);
            let from = if self.wah_g == 0.0 { to } else { self.wah_g };
            self.wah_g = to;
            let k = 0.9 * 0.12f32.powf(w.sharp);
            let shape = bend(c);
            let as_loud = 0.85 / shape(0.85);
            for (i, v) in x.iter_mut().enumerate() {
                let g = from + (to - from) * (i + 1) as f32 * per;
                *v = both(*v, |c, d| {
                    let (low, band, _) = self.wah[c].run(shape(d * 3.0) * as_loud / 3.0, g, k);
                    let y = band * (0.5 + 0.9 * k) * 1.9 + low * 0.3;
                    d + (y - d) * w.mix
                });
            }
        }
        // The mouth and the ring.
        let t = &s.talk;
        if t.on && t.mouth > 0.0 {
            const TOPS: [[f32; 3]; 5] = [[730.0, 1090.0, 2440.0], [530.0, 1840.0, 2480.0], [280.0, 2250.0, 3000.0], [520.0, 850.0, 2410.0], [310.0, 870.0, 2240.0]];
            let at = t.vowel * 4.0;
            let i = (at as usize).min(3);
            let g: [f32; 3] = std::array::from_fn(|n| svf_g(TOPS[i][n] * (TOPS[i + 1][n] / TOPS[i][n]).powf(at - i as f32), rate));
            for v in x.iter_mut() {
                *v = both(*v, |c, d| {
                    let mut y = d * 0.05;
                    for (n, gain) in [2.6, 1.9, 1.3].into_iter().enumerate() {
                        y += self.mouth[n][c].run(d, g[n], 0.11).1 * 0.11 * gain;
                    }
                    d + (y - d) * t.mouth
                });
            }
        }
        if t.on && t.ring > 0.0 {
            for v in x.iter_mut() {
                let r = (self.tone * TAU).sin() * 1.41;
                self.tone = (self.tone + t.ring_hz / rate).fract();
                *v = both(*v, |_, d| d + (d * r - d) * t.ring);
            }
        }
    }
}

/// Doubles the rate, by the same filter that `Halve` uses.
#[derive(Clone, Copy, Default)]
struct Double {
    x: [f32; 16],
}
impl Double {
    fn run(&mut self, v: f32) -> Frame {
        const H: [f32; 8] =
            [0.31433344, -0.09460322, 0.04605905, -0.02374255, 0.01162484, -0.00503746, 0.00176030, -0.00039440];
        self.x.copy_within(0..15, 1);
        self.x[0] = v;
        let mut y = 0.0;
        for (n, h) in H.iter().enumerate() {
            y += 2.0 * h * (self.x[7 - n] + self.x[8 + n]);
        }
        [self.x[8], y]
    }
}

/// What makes the amplifiers different.
struct Make {
    /// Takes the lows out before the distortion, in Hz, which keeps it tight.
    tight: f32,
    /// A peak before the distortion: Hz and dB.
    nose: [f32; 2],
    /// How far each stage is driven beyond the knob, in dB. The second is off at -99.
    push: [f32; 2],
    /// Between the stages: lows and highs that go, in Hz.
    gap: [f32; 2],
    /// How uneven the distortion is.
    lean: f32,
    /// Lows, middle and highs afterwards, in dB.
    tone: [f32; 3],
    hard: bool,
}
fn make(k: AmpKind) -> Make {
    let m = |tight, nose, push, gap, lean, tone, hard| Make { tight, nose, push, gap, lean, tone, hard };
    match k {
        AmpKind::Glass => m(45.0, [700.0, 0.0], [-9.0, -99.0], [30.0, 9000.0], 0.1, [2.0, -4.5, 3.0], false),
        AmpKind::Tweed => m(60.0, [600.0, 2.0], [0.0, -4.0], [60.0, 6000.0], 0.3, [0.5, 2.0, -1.5], false),
        AmpKind::Stack => m(100.0, [850.0, 4.0], [4.0, 4.0], [90.0, 7000.0], 0.2, [0.0, 2.5, 1.5], false),
        AmpKind::Lead => m(140.0, [780.0, 6.0], [10.0, 9.0], [150.0, 5200.0], 0.15, [0.0, 3.0, 0.0], false),
        AmpKind::Modern => m(190.0, [1300.0, 5.0], [12.0, 14.0], [170.0, 7000.0], 0.08, [4.0, -4.0, 3.0], true),
        AmpKind::Bass => m(24.0, [500.0, 0.0], [-3.0, -99.0], [20.0, 5000.0], 0.25, [2.5, -1.0, -2.0], false),
        AmpKind::Solid => m(60.0, [900.0, 1.0], [2.0, -99.0], [30.0, 12000.0], 0.0, [0.0, 0.0, 2.0], true),
        AmpKind::Fuzz => m(50.0, [500.0, 2.0], [22.0, 12.0], [60.0, 4200.0], 0.45, [2.0, -3.0, 0.0], true),
        AmpKind::Radio => m(420.0, [1400.0, 6.0], [6.0, -99.0], [400.0, 3200.0], 0.3, [-12.0, 5.0, -6.0], true),
    }
}
/// The curve of one stage. All give 1 for a lot, and what goes in for a little.
#[inline(always)]
fn stage(c: Character, x: f32, lean: f32, hard: bool) -> f32 {
    let x = x + lean;
    let y = match c {
        Character::Clean => soft(x, 1.0),
        Character::Warm => {
            let x = if x < 0.0 { x * 0.6 } else { x };
            x.clamp(-4.0, 4.0).tanh()
        }
        Character::Vintage => x / (1.0 + x.abs() * 0.8) * 0.95,
        Character::Aggressive => {
            let y = x.clamp(-1.5, 1.5);
            y - y * y * y * 0.148
        }
    };
    if hard { y * 0.4 + (y * 1.6).clamp(-1.0, 1.0) * 0.6 } else { y }
}

/// What the distortion of the amplifier makes of each level, without its filters, for the picture on the screen.
pub fn curve(s: &AmpSettings, c: Character) -> impl Fn(f32) -> f32 {
    let m = make(s.kind);
    let g = [db(s.drive + m.push[0]) * 0.5, db(m.push[1] + s.drive * 0.25), db(s.power)];
    let power = s.power > 0.0;
    move |x| {
        let mut w = stage(c, x * 4.0 * g[0], m.lean, m.hard) - stage(c, 0.0, m.lean, m.hard);
        if m.push[1] > -90.0 {
            w = stage(c, w * g[1], -m.lean * 0.6, m.hard) - stage(c, 0.0, -m.lean * 0.6, m.hard);
        }
        if power { soft(w * g[2] + 0.08, 0.9) - 0.08 } else { w }
    }
}

/// Peaks and slopes of a loudspeaker: what each filter does, Hz, dB and how narrow.
type Slopes = [(Band, f32, f32, f32); 7];
fn slopes(c: Cabinet, mic: f32) -> Slopes {
    use Band::*;
    let off = (Off, 1000.0, 0.0, 1.0);
    // Away from the middle of the cone the top goes and the edge softens.
    let far = 1.12 * 0.62f32.powf(mic);
    let edge = 2.5 - mic * 6.0;
    let mut s: Slopes = match c {
        Cabinet::Off => [off; 7],
        Cabinet::Tiny => [(LowCut, 170.0, 0.0, 0.9), (Bell, 420.0, 3.0, 1.0), (Bell, 1500.0, 2.0, 1.2), (Bell, 3100.0, 5.0, 1.6), (HighCut, 5200.0, 0.0, 0.9), (HighCut, 7000.0, 0.0, 0.6), off],
        Cabinet::Open1 => [(LowCut, 85.0, 0.0, 0.8), (Bell, 125.0, 3.0, 1.2), (Bell, 450.0, -3.0, 0.9), (Bell, 2300.0, 4.0, 1.0), (Bell, 3700.0, 3.0, 2.0), (HighCut, 5200.0, 0.0, 0.9), (HighCut, 6200.0, 0.0, 0.6)],
        Cabinet::Open2 => [(LowCut, 75.0, 0.0, 0.8), (Bell, 110.0, 2.5, 1.2), (Bell, 600.0, -2.0, 0.8), (Bell, 2700.0, 5.0, 1.2), (Bell, 4600.0, 3.0, 2.5), (HighCut, 5900.0, 0.0, 1.0), (HighCut, 7200.0, 0.0, 0.6)],
        Cabinet::Closed4 => [(LowCut, 72.0, 0.0, 1.1), (Bell, 115.0, 4.5, 1.3), (Bell, 420.0, -4.5, 0.8), (Bell, 1700.0, 2.0, 1.4), (Bell, 2900.0, 5.0, 1.6), (HighCut, 4700.0, 0.0, 1.0), (HighCut, 5400.0, 0.0, 0.6)],
        Cabinet::Bass8 => [(LowCut, 48.0, 0.0, 0.8), (Bell, 85.0, 2.0, 1.0), (Bell, 500.0, 1.0, 0.8), (Bell, 1500.0, 3.0, 1.2), (Bell, 2600.0, 3.0, 1.8), (HighCut, 4300.0, 0.0, 0.8), (HighCut, 6000.0, 0.0, 0.6)],
        Cabinet::Bass15 => [(LowCut, 36.0, 0.0, 0.9), (Bell, 68.0, 3.5, 1.0), (Bell, 350.0, -2.0, 0.8), (Bell, 1100.0, 1.0, 1.0), off, (HighCut, 2700.0, 0.0, 0.8), (HighCut, 3600.0, 0.0, 0.6)],
        Cabinet::Horn => [(LowCut, 60.0, 0.0, 0.8), (Bell, 160.0, 2.0, 1.0), (Bell, 800.0, -2.0, 1.2), (Bell, 1900.0, 4.0, 1.0), (HighShelf, 4000.0, -3.0, 0.7), (HighCut, 7000.0, 0.0, 0.8), off],
    };
    for (k, hz, gain, _) in &mut s {
        match k {
            HighCut => *hz *= far,
            Bell if *hz > 2000.0 => *gain += edge,
            _ => {}
        }
    }
    s
}

pub(super) struct Amp {
    /// What the filters were last worked out for.
    seen: Option<(AmpSettings, f32)>,
    tight: Biquad,
    nose: Biquad,
    tone: [Biquad; 4],
    box_: [Biquad; 7],
    up: [[Double; 2]; 2],
    down: [[Halve; 2]; 2],
    gap: [[f32; 2]; 2],
    /// The power stage works at twice the rate.
    up2: [Double; 2],
    down2: [Halve; 2],
    sag: [f32; 2],
    level: f32,
    open: f32,
    gains: [f32; 3],
    even: f32,
    howl: [f32; 2],
    pub(super) used: bool,
}
impl Amp {
    pub(super) fn new() -> Amp {
        Amp {
            seen: None,
            tight: Biquad::default(),
            nose: Biquad::default(),
            tone: Default::default(),
            box_: Default::default(),
            up: Default::default(),
            down: Default::default(),
            gap: Default::default(),
            up2: Default::default(),
            down2: Default::default(),
            sag: [0.0; 2],
            level: 0.0,
            open: 1.0,
            gains: [0.0; 3],
            even: 1.0,
            howl: [0.0; 2],
            used: false,
        }
    }
    /// `note` is the pitch of the newest note in Hz and how long it has been held, if it still is.
    pub(super) fn run(&mut self, x: &mut [Frame], s: &AmpSettings, c: Character, note: Option<(f32, f32)>, rate: f32) {
        if !s.on {
            return;
        }
        let m = make(s.kind);
        if self.seen != Some((*s, rate)) {
            self.seen = Some((*s, rate));
            self.tight.set(Band::LowCut, m.tight, 0.0, 0.7, rate);
            self.nose.set(Band::Bell, m.nose[0], m.nose[1], 0.7, rate);
            let [lo, mid, hi] = m.tone;
            self.tone[0].set(Band::LowShelf, 200.0, lo + s.bass, 0.7, rate);
            self.tone[1].set(Band::Bell, 1000.0, mid + s.middle, 0.7, rate);
            self.tone[2].set(Band::HighShelf, 2500.0, hi + s.treble, 0.7, rate);
            self.tone[3].set(Band::Bell, 4000.0, s.presence, 0.9, rate);
            for (b, (k, hz, gain, q)) in self.box_.iter_mut().zip(slopes(s.cabinet, s.microphone)) {
                b.set(k, hz, gain, q, rate);
            }
        }
        // What a note of the usual strength comes to, so that the drive does not change the volume much.
        const USUAL: f32 = 0.35;
        let two = m.push[1] > -90.0;
        let g = [db(s.drive + m.push[0]) * 0.5, db(m.push[1] + s.drive * 0.25), db(s.power)];
        let mut y = stage(c, g[0] * USUAL, 0.0, m.hard).max(1e-3);
        if two {
            y = stage(c, g[1] * y, 0.0, m.hard);
        }
        // A clean amplifier leaves the peaks alone, so it needs less.
        let straight = (y / (USUAL * g[0] * if two { g[1] } else { 1.0 })).clamp(0.0, 1.0);
        let even = USUAL / y * db(s.level) * (0.42 - 0.17 * straight.powi(3));
        if !self.used {
            (self.gains, self.even) = (g, even);
        }
        self.used = true;
        let per = 1.0 / x.len() as f32;
        let from = std::mem::replace(&mut self.gains, g);
        let from_even = std::mem::replace(&mut self.even, even);
        let fast = rate * 4.0;
        let (hp, lp) = (pole(m.gap[0], fast), pole(m.gap[1], fast));
        let zero = [stage(c, 0.0, m.lean, m.hard), stage(c, 0.0, -m.lean * 0.6, m.hard)];
        let shut = db(s.gate);
        let (quick, slow) = (1.0 - (-1.0 / (0.0008 * rate)).exp(), 1.0 - (-1.0 / (0.05 * rate)).exp());
        let (sag_in, sag_out) = (1.0 - (-1.0 / (0.006 * rate)).exp(), 1.0 - (-1.0 / (0.18 * rate)).exp());
        // Loud notes on both sides alike need the work only once.
        let same = x.iter().all(|v| v[0] == v[1]) && self.box_[0].z[0] == self.box_[0].z[1] && self.up[0][0].x == self.up[1][0].x;
        let sides = if same { 1 } else { 2 };
        let goal = match note {
            Some((_, held)) if s.howl > 0.0 => s.howl * 0.5 * (held / s.howl_rise).clamp(0.0, 1.0).powi(2),
            _ => 0.0,
        };
        let howl_hz = note.map_or(0.0, |n| (n.0 * s.howl_overtone.round()).min(rate * 0.2));
        for (i, v) in x.iter_mut().enumerate() {
            let t = (i + 1) as f32 * per;
            let g: [f32; 3] = std::array::from_fn(|k| from[k] + (g[k] - from[k]) * t);
            let even = from_even + (even - from_even) * t;
            // The gate listens to both sides.
            let peak = v[0].abs().max(v[1].abs());
            self.level += (peak - self.level) * if peak > self.level { 0.5 } else { slow * 0.6 };
            if s.gate > -80.0 {
                let to = if self.level > shut { 1.0 } else if self.level < shut * 0.7 { 0.0 } else { self.open.round() };
                self.open += (to - self.open) * if to > self.open { quick } else { slow * 1.5 };
            } else {
                self.open = 1.0;
            }
            let mut howl = 0.0;
            if goal > 0.0 || self.howl[1] > 1e-5 {
                self.howl[1] += (goal - self.howl[1]) * slow * 0.4;
                howl = (self.howl[0] * TAU).sin() * self.howl[1];
                self.howl[0] = (self.howl[0] + howl_hz / rate).fract();
            }
            for ch in 0..sides {
                let mut d = v[ch] * 4.0 * self.open;
                d = self.nose.run(self.tight.run(d, ch), ch) + howl;
                // The supply gives way.
                if s.sag > 0.0 {
                    let z = &mut self.sag[ch];
                    let a = d.abs().min(1.5);
                    *z += (a - *z) * if a > *z { sag_in } else { sag_out };
                    d *= (1.0 + s.sag * 0.6) / (1.0 + s.sag * 3.0 * *z);
                }
                let [up, up2] = &mut self.up[ch];
                let [a, b] = up.run(d);
                let [mut p, mut q] = [up2.run(a), up2.run(b)];
                for y in p.iter_mut().chain(&mut q) {
                    let mut w = stage(c, *y * g[0], m.lean, m.hard) - zero[0];
                    let z = &mut self.gap[ch];
                    z[0] += (w - z[0]) * hp;
                    w -= z[0];
                    if two {
                        w = stage(c, w * g[1], -m.lean * 0.6, m.hard) - zero[1];
                    }
                    z[1] += (w - z[1]) * lp;
                    *y = z[1];
                }
                let [dn, dn2] = &mut self.down[ch];
                let a = dn2.run(p[0], p[1]);
                let b = dn2.run(q[0], q[1]);
                let mut w = dn.run(a, b);
                for f in &mut self.tone {
                    w = f.run(w, ch);
                }
                if s.power > 0.0 {
                    let [a, b] = self.up2[ch].run(w);
                    let f = |x: f32| soft(x * g[2] + 0.08, 0.9) - 0.08;
                    w = self.down2[ch].run(f(a), f(b));
                }
                w *= even;
                for f in &mut self.box_ {
                    w = f.run(w, ch);
                }
                v[ch] = w;
            }
            if same {
                v[1] = v[0];
            }
        }
        if same {
            // The other side has heard the same.
            for f in self.tone.iter_mut().chain(&mut self.box_).chain([&mut self.tight, &mut self.nose]) {
                f.z[1] = f.z[0];
            }
            (self.up[1], self.down[1], self.gap[1], self.sag[1]) = (self.up[0], self.down[0], self.gap[0], self.sag[0]);
            (self.up2[1], self.down2[1]) = (self.up2[0], self.down2[0]);
        }
    }
}
/// A horn and a drum that turn at their own speeds in front of two microphones.
pub(super) struct Rotary {
    tape: Tape,
    split: Svf,
    at: [f32; 2],
    speed: [f32; 2],
    dull: [f32; 2],
    pub(super) used: bool,
}
impl Rotary {
    pub(super) fn new(rate: f32) -> Rotary {
        Rotary { tape: Tape::new((rate * 0.004) as usize + 8), split: Svf::default(), at: [0.1, 0.6], speed: [-1.0; 2], dull: [0.0; 2], used: false }
    }
    pub(super) fn run(&mut self, x: &mut [Frame], s: &RotarySettings, rate: f32) {
        if !s.on {
            return;
        }
        self.used = true;
        let goal = if s.fast || s.speed > 0.5 { s.fast_rate } else { s.slow_rate };
        // The low half is a bit slower, as in the real thing.
        let goals = [goal, goal * 0.87];
        for i in 0..2 {
            if self.speed[i] < 0.0 {
                self.speed[i] = goals[i];
            }
        }
        let g = svf_g(s.split, rate);
        let pace = [1.0 - (-2.3 / (s.ramp * rate)).exp(), 1.0 - (-2.3 / (s.ramp * 3.0 * rate)).exp()];
        let shade = pole(3000.0, rate);
        // From the middle to a quarter turn to each side.
        let off = 0.25 * s.width;
        for v in x {
            let mid = (v[0] + v[1]) * 0.5;
            let (low, band, high) = self.split.run(mid, g, 1.414);
            self.tape.push([high + band * 0.707, low + band * 0.707]);
            let mut y = [0.0; 2];
            for i in 0..2 {
                self.speed[i] += (goals[i] - self.speed[i]) * pace[i];
                self.at[i] = (self.at[i] + self.speed[i] / rate).fract();
            }
            for (c, y) in y.iter_mut().enumerate() {
                let side = if c == 0 { -off } else { off };
                let near = ((self.at[0] + side) * TAU).cos();
                // The mouth of the horn comes 19 cm nearer and goes away again.
                let back = rate * 0.00055 * (1.0 - near * s.depth) + 2.0;
                let horn = self.tape.back(back)[0];
                self.dull[c] += (horn - self.dull[c]) * shade;
                let away = s.depth * (0.5 - 0.5 * near);
                let horn = (horn + (self.dull[c] - horn) * away * 0.7) * (1.0 - 0.55 * away);
                let drum = self.tape.back(2.0)[1] * (1.0 - s.depth * 0.35 * (0.5 - 0.5 * ((self.at[1] + side) * TAU).cos()));
                *y = (horn + drum) * (1.0 + 0.25 * s.depth);
            }
            *v = both(*v, |c, d| d + (y[c] - d) * s.mix);
        }
    }
}
