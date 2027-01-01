//! Three small effects: a delay for every band of the sound, a pitch shifter that can take whole chords, and an
//! octave below the bass. Nothing here allocates after construction.

use super::space::turns;
use super::*;
use crate::listen::fft;

/// Where one band of the multiband delay ends and the next begins, in Hz.
pub const EDGES: [f32; ECHO_BANDS - 1] = [150.0, 300.0, 600.0, 1200.0, 2400.0, 4800.0, 9600.0];
const K: f32 = std::f32::consts::SQRT_2;

/// Parts a sound into bands that add up to a flat sound again.
#[derive(Clone, Default)]
struct Split {
    /// Two filters for each way at every edge.
    edge: [[Svf; 3]; ECHO_BANDS - 1],
    /// Each band turns as much as those above it did at their edges.
    turn: [[Svf; ECHO_BANDS - 1]; ECHO_BANDS - 1],
}
impl Split {
    fn run(&mut self, x: f32, g: &[f32; ECHO_BANDS - 1]) -> [f32; ECHO_BANDS] {
        let mut out = [0.0; ECHO_BANDS];
        let mut rest = x;
        for i in 0..g.len() {
            let (low, _, high) = self.edge[i][0].run(rest, g[i], K);
            let mut y = self.edge[i][1].run(low, g[i], K).0;
            rest = self.edge[i][2].run(high, g[i], K).2;
            for j in i + 1..g.len() {
                y -= 2.0 * K * self.turn[i][j].run(y, g[j], K).1;
            }
            out[i] = y;
        }
        out[ECHO_BANDS - 1] = rest;
        out
    }
}

/// The longest time of a band, in seconds.
const LONGEST: f32 = 4.0;

/// Every band of the sound has echoes with a time of its own.
pub struct Many {
    split: [Split; 2],
    /// One after another for each moment: every band, left and right.
    past: Vec<[[f32; 2]; ECHO_BANDS]>,
    at: usize,
    /// The times now, in frames. They glide to where the knobs are.
    now: [f32; ECHO_BANDS],
}
impl Many {
    pub fn new(rate: f32) -> Many {
        Many {
            split: Default::default(),
            past: vec![[[0.0; 2]; ECHO_BANDS]; (rate * LONGEST) as usize + 4],
            at: 0,
            now: [0.0; ECHO_BANDS],
        }
    }
    pub fn clear(&mut self) {
        self.split = Default::default();
        self.past.fill([[0.0; 2]; ECHO_BANDS]);
        self.now = [0.0; ECHO_BANDS];
    }
    pub fn run(&mut self, buf: &mut [[f32; 2]], fx: &BandDelayFx, s: &Scene) -> bool {
        let g = EDGES.map(|hz| svf_g(hz, s.rate));
        let n = self.past.len();
        let step = 15.0 / s.bpm * s.rate;
        let bands: [EchoBand; ECHO_BANDS] = std::array::from_fn(|i| fx.band(i));
        let want = bands.map(|b| (b.steps * fx.banddelay_stretch * step).clamp(1.0, (n - 3) as f32));
        let back = bands.map(|b| b.feedback * fx.banddelay_feedback);
        // Panning that keeps the side a sound is on, and only turns the other one down.
        let gain = bands.map(|b| {
            let v = if b.level <= -60.0 { 0.0 } else { db(b.level) } * fx.banddelay_mix;
            [v * (1.0 - b.pan).min(1.0), v * (1.0 + b.pan).min(1.0)]
        });
        for (w, now) in want.iter().zip(&mut self.now) {
            if *now == 0.0 {
                *now = *w;
            }
        }
        for f in buf {
            let (l, r) = (self.split[0].run(f[0], &g), self.split[1].run(f[1], &g));
            let mut put = [[0.0; 2]; ECHO_BANDS];
            let mut y = f.map(|v| v * fx.banddelay_dry);
            for b in 0..ECHO_BANDS {
                self.now[b] += (want[b] - self.now[b]) * 0.0005;
                let (whole, t) = (self.now[b] as usize, self.now[b].fract());
                let (p, q) = (self.past[(self.at + n - whole) % n][b], self.past[(self.at + n - whole - 1) % n][b]);
                let old = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
                let over = if fx.banddelay_bounce { [old[1], old[0]] } else { old };
                put[b] = [l[b] + over[0] * back[b] + 1e-20, r[b] + over[1] * back[b] + 1e-20];
                y[0] += old[0] * gain[b][0];
                y[1] += old[1] * gain[b][1];
            }
            self.past[self.at] = put;
            self.at = (self.at + 1) % n;
            *f = y;
        }
        true
    }
}

/// How many frames later the sound comes out of the smooth and of the sharp way.
pub const SMOOTH_LATE: usize = (SPAN + WIDE) / 2 + 64;
pub const SHARP_LATE: usize = 1024;
/// The most frames that are looked at together, and the most that are laid down together.
const SPAN: usize = 4096;
const WIDE: usize = 6144;
const SIZE: usize = 8192;
const HOP: usize = 512;
const BINS: usize = SIZE / 2 + 1;
/// How much of the sound is remembered. A power of two.
const KEEP: usize = 1 << 15;
/// The curve that sound is read between frames with: this many waves to each side, so finely worked out.
const WAVES: usize = 8;
const FINE: usize = 512;

/// Moves the pitch of anything and keeps its length.
///
/// Smooth looks at the spectrum. Every piece is read faster or slower, which moves its pitch, and then each tone in
/// it is turned so that it goes on from where the last piece left it.
/// Sharp reads the last moments faster or slower and jumps back when it runs out, to where the wave goes on best.
pub struct Shifter {
    past: Vec<[f32; 2]>,
    mono: Vec<f32>,
    /// How many frames have come in.
    n: usize,
    /// The middle of the last piece.
    centre: i64,
    curve: Vec<f32>,
    turns: Vec<(f32, f32)>,
    re: Vec<f32>,
    im: Vec<f32>,
    /// The spectra of both sides, of this piece and the one before: real left, imaginary left, and the right.
    new: Vec<[f32; 4]>,
    old: Vec<[f32; 4]>,
    power: Vec<f32>,
    before: Vec<f32>,
    /// How far each tone is turned, as a part of a whole turn.
    turned: Vec<f32>,
    next: Vec<f32>,
    smooth: Vec<f32>,
    sum: Vec<f32>,
    out: Vec<[f32; 2]>,
    weight: Vec<f32>,
    /// How far behind the sharp way reads, where it comes from, and how much of that is left.
    behind: f64,
    from: f64,
    fade: f32,
    ready: bool,
}
impl Shifter {
    pub fn new() -> Shifter {
        let half = WAVES * FINE;
        Shifter {
            past: vec![[0.0; 2]; KEEP],
            mono: vec![0.0; KEEP],
            n: 0,
            centre: 0,
            curve: (0..half + 2)
                .map(|i| {
                    let x = i as f64 / FINE as f64 * std::f64::consts::PI;
                    let w = 0.5 + 0.5 * (x / WAVES as f64).min(std::f64::consts::PI).cos();
                    (w * if i == 0 { 1.0 } else { x.sin() / x }) as f32
                })
                .collect(),
            turns: turns(SIZE),
            re: vec![0.0; SIZE],
            im: vec![0.0; SIZE],
            new: vec![[0.0; 4]; BINS],
            old: vec![[0.0; 4]; BINS],
            power: vec![0.0; BINS],
            before: vec![0.0; BINS],
            turned: vec![0.0; BINS],
            next: vec![0.0; BINS],
            smooth: vec![0.0; BINS],
            sum: vec![0.0; BINS + 1],
            out: vec![[0.0; 2]; KEEP],
            weight: vec![0.0; KEEP],
            behind: SHARP_LATE as f64,
            from: SHARP_LATE as f64,
            fade: 0.0,
            ready: false,
        }
    }
    pub fn clear(&mut self) {
        self.past.fill([0.0; 2]);
        self.mono.fill(0.0);
        self.out.fill([0.0; 2]);
        self.weight.fill(0.0);
        for v in [&mut self.before, &mut self.turned] {
            v.fill(0.0);
        }
        self.old.fill([0.0; 4]);
        (self.n, self.behind, self.fade, self.ready) = (0, SHARP_LATE as f64, 0.0, false);
    }

    /// The sound at a place between frames, without what would end up too high to exist.
    fn read(&self, at: f64, by: f32) -> [f32; 2] {
        let wide = by.max(1.0);
        let reach = WAVES as f32 * wide;
        let first = (at - reach as f64).ceil();
        let count = (reach * 2.0) as usize;
        let step = FINE as f32 / wide;
        let mut x = (first - at) as f32 * step;
        let first = first as i64;
        let mut y = [0.0; 2];
        for i in 0..count as i64 {
            let w = self.curve[((x.abs() + 0.5) as usize).min(self.curve.len() - 1)];
            let p = self.past[(first + i) as usize & (KEEP - 1)];
            y[0] += p[0] * w;
            y[1] += p[1] * w;
            x += step;
        }
        y.map(|v| v / wide)
    }

    pub fn run(&mut self, buf: &mut [[f32; 2]], fx: &PitchFx, rate: f32) -> bool {
        let by = 2f32.powf((fx.shifter_semitones + fx.shifter_cents / 100.0) / 12.0);
        // With nothing to do it is exact, and only as late as always.
        let plain = by == 1.0 && (fx.shifter_formant == 0.0 || fx.shifter_way == ShiftWay::Sharp);
        let late = if fx.shifter_way == ShiftWay::Smooth { SMOOTH_LATE } else { SHARP_LATE };
        // Two different sounds together are as loud as one when their powers add up to it, not their heights.
        let (wet, dry) = if plain { (fx.shifter_mix, 1.0 - fx.shifter_mix) } else { (fx.shifter_mix * PI / 2.0).sin_cos() };
        let wet = wet * db(fx.shifter_level);
        for f in buf {
            let i = self.n & (KEEP - 1);
            self.past[i] = *f;
            self.mono[i] = f[0] + f[1];
            self.n += 1;
            let original = self.past[self.n.wrapping_sub(1 + late) & (KEEP - 1)];
            let y = match fx.shifter_way {
                ShiftWay::Smooth => {
                    // Long pieces overlap enough when there are half as many.
                    let hop = if by <= 1.0 { HOP * 2 } else { HOP };
                    if self.n.is_multiple_of(hop) {
                        self.piece(by, fx, rate);
                    }
                    let o = self.n.wrapping_sub(1 + late) & (KEEP - 1);
                    let (y, w) = (std::mem::take(&mut self.out[o]), std::mem::take(&mut self.weight[o]));
                    if w > 1e-3 { y.map(|v| v / w) } else { [0.0; 2] }
                }
                ShiftWay::Sharp => {
                    self.ready = false;
                    self.hop(by, rate)
                }
            };
            let y = if plain { original } else { y };
            *f = [original[0] * dry + y[0] * wet, original[1] * dry + y[1] * wet];
        }
        true
    }

    /// Works out the next piece of the smooth way.
    fn piece(&mut self, by: f32, fx: &PitchFx, rate: f32) {
        // The piece is centred here, so that everything it reads has come in.
        let centre = self.n as i64 - 1 - (SPAN / 2 + 64) as i64;
        let wide = ((SPAN as f32 / by) as usize).clamp(HOP * 2, WIDE) & !1;
        let half = (wide / 2) as i64;
        self.re.fill(0.0);
        self.im.fill(0.0);
        let window = |i: i64| 0.5 + 0.5 * (PI * i as f32 / half as f32).cos();
        // The middle of the piece goes to the start, so that the angle of a tone is its angle in the middle.
        let begins = centre - SPAN as i64 / 2;
        for i in -half..half {
            let y = if begins < 64 && centre as f64 + i as f64 * by as f64 <= 0.0 { [0.0; 2] } else { self.read((centre + KEEP as i64) as f64 + i as f64 * by as f64, by) };
            let (w, at) = (window(i), (i + SIZE as i64) as usize & (SIZE - 1));
            (self.re[at], self.im[at]) = (y[0] * w, y[1] * w);
        }
        fft(&mut self.re, &mut self.im, &self.turns);
        for k in 0..BINS {
            let m = (SIZE - k) & (SIZE - 1);
            let (a, b, c, d) = (self.re[k], self.im[k], self.re[m], self.im[m]);
            let v = [(a + c) * 0.5, (b - d) * 0.5, (b + d) * 0.5, (c - a) * 0.5];
            self.new[k] = v;
            self.power[k] = v.iter().map(|x| x * x).sum();
        }
        if !self.ready {
            self.out.fill([0.0; 2]);
            self.weight.fill(0.0);
            self.turned.fill(0.0);
            self.before.fill(f32::MAX);
            self.ready = true;
        } else {
            self.follow(by, (centre - self.centre) as f32);
            std::mem::swap(&mut self.turned, &mut self.next);
        }
        self.centre = centre;
        self.before.copy_from_slice(&self.power);
        std::mem::swap(&mut self.old, &mut self.new);
        self.colour(by, fx, rate);
        for k in 0..BINS {
            let (s, c) = (self.turned[k] * TAU).sin_cos();
            let g = self.smooth[k];
            let v = self.old[k];
            let (lr, li) = ((v[0] * c - v[1] * s) * g, (v[0] * s + v[1] * c) * g);
            let (rr, ri) = ((v[2] * c - v[3] * s) * g, (v[2] * s + v[3] * c) * g);
            // Back again, with both sides in one: turned around, the same sum goes the other way.
            let m = (SIZE - k) & (SIZE - 1);
            (self.re[m], self.im[m]) = (lr - ri, li + rr);
            if k != 0 && k != SIZE / 2 {
                (self.re[k], self.im[k]) = (lr + ri, rr - li);
            }
        }
        fft(&mut self.re, &mut self.im, &self.turns);
        for i in -half..half {
            let at = (i + SIZE as i64) as usize & (SIZE - 1);
            let o = (centre + i + KEEP as i64) as usize & (KEEP - 1);
            let w = window(i);
            self.out[o][0] += self.re[at] * w / SIZE as f32;
            self.out[o][1] += self.im[at] * w / SIZE as f32;
            self.weight[o] += w * w;
        }
    }

    /// How far each tone has to be turned to go on from the last piece, so many frames ago.
    fn follow(&mut self, by: f32, ago: f32) {
        let p = &self.power;
        let (mut start, mut k) = (0, 2);
        let mut last: Option<usize> = None;
        let least = p.iter().fold(0.0f32, |a, v| a.max(*v)) * 1e-12;
        loop {
            // The next peak.
            while k < BINS - 2 && !(p[k] > least && p[k] > p[k - 1] && p[k] >= p[k + 1] && p[k] > p[k - 2] && p[k] >= p[k + 2]) {
                k += 1;
            }
            let peak = (k < BINS - 2).then_some(k);
            // What lies between two peaks is parted at its quietest place.
            let end = match (last, peak) {
                (Some(a), Some(b)) => (a..b).min_by(|x, y| p[*x].total_cmp(&p[*y])).unwrap_or(b),
                (None, Some(_)) => 0,
                _ => BINS,
            };
            if let Some(a) = last {
                let turn = {
                    let (x, y) = (&self.new[a], &self.old[a]);
                    let re = x[0] * y[0] + x[1] * y[1] + x[2] * y[2] + x[3] * y[3];
                    let im = x[1] * y[0] - x[0] * y[1] + x[3] * y[2] - x[2] * y[3];
                    // The top of the peak says about which tone it is, and the angle since the last piece exactly.
                    let (l, m, h) = ((p[a - 1] + 1e-30).ln(), (p[a] + 1e-30).ln(), (p[a + 1] + 1e-30).ln());
                    let top = a as f32 + (0.5 * (l - h) / (l - 2.0 * m + h).min(-1e-6)).clamp(-0.5, 0.5);
                    let about = top / by * (ago / SIZE as f32);
                    let angle = im.atan2(re) / TAU;
                    let went = angle + (about - angle).round();
                    // Something new begins with its own angle, which keeps hits sharp.
                    if p[a] > self.before[a] * 8.0 { 0.0 } else { (self.turned[a] + (by - 1.0) * went).rem_euclid(1.0) }
                };
                self.next[start..end].fill(turn);
            }
            if peak.is_none() {
                if last.is_none() {
                    self.next.fill(0.0);
                }
                return;
            }
            (start, last) = (end, peak);
            k += 1;
        }
    }

    /// How loud each part of the spectrum has to be for the throat, or the body, to have the size that is wanted.
    fn colour(&mut self, by: f32, fx: &PitchFx, rate: f32) {
        let want = 2f32.powf(fx.shifter_formant / 12.0) * if fx.shifter_keep { 1.0 } else { by };
        let k = by / want;
        if (k - 1.0).abs() < 1e-4 {
            return self.smooth.fill(1.0);
        }
        // The power around each place. Wide enough to hide the single tones of a voice.
        let wide = (220.0 * by * SIZE as f32 / rate).max(2.0) as usize;
        let mut sum = 0.0f64;
        for (s, p) in self.sum[1..].iter_mut().zip(&self.power) {
            sum += *p as f64;
            *s = sum as f32;
        }
        let around = |i: usize| {
            let (a, b) = (i.saturating_sub(wide), (i + wide + 1).min(BINS));
            (self.sum[b] - self.sum[a]).max(0.0) / (b - a) as f32 + 1e-9
        };
        for i in 0..BINS {
            let from = i as f32 * k;
            self.smooth[i] = if from >= (BINS - 1) as f32 { 0.0 } else { (around(from as usize) / around(i)).sqrt().min(16.0) };
        }
        // It stays as loud as it was.
        let (mut old, mut new) = (1e-9f32, 1e-9f32);
        for (g, p) in self.smooth.iter().zip(&self.power) {
            old += p;
            new += p * g * g;
        }
        let even = (old / new).sqrt().min(4.0);
        self.smooth.iter_mut().for_each(|g| *g *= even);
    }

    /// One frame of the sharp way.
    fn hop(&mut self, by: f32, rate: f32) -> [f32; 2] {
        // Room for what the reading curve needs of the time to come.
        let (near, far) = ((WAVES as f32 * by.max(1.0) + 2.0) as f64, (SHARP_LATE * 2) as f64);
        let now = (self.n - 1 + KEEP) as f64;
        self.behind += 1.0 - by as f64;
        self.from += 1.0 - by as f64;
        self.fade = (self.fade - 1.0 / (0.006 * rate)).max(0.0);
        if self.fade == 0.0 && (self.behind < near + 400.0 && by > 1.0 || self.behind > far && by < 1.0) {
            self.from = self.behind;
            self.behind = self.best(by);
            self.fade = 1.0;
        }
        let y = self.read(now - self.behind.clamp(near, KEEP as f64 / 2.0), by);
        if self.fade == 0.0 {
            return y;
        }
        let x = self.read(now - self.from.clamp(near, KEEP as f64 / 2.0), by);
        let t = 0.5 - 0.5 * (self.fade * PI).cos();
        [y[0] + (x[0] - y[0]) * t, y[1] + (x[1] - y[1]) * t]
    }
    /// The place to jump to: where the sound is most like where it is now.
    fn best(&self, by: f32) -> f64 {
        const LOOK: usize = 384;
        let here = self.n + KEEP - 1 - self.behind as usize;
        // It compares what has been heard, and what comes next as far as it is known.
        let m = |i: usize| self.mono[i & (KEEP - 1)];
        let (lo, hi) = if by > 1.0 { (600, 1600) } else { (600, 1500) };
        let how = |d: usize, every: usize| {
            let to = if by > 1.0 { here - d } else { here + d };
            let (mut ab, mut bb) = (0.0f32, 1e-9f32);
            for i in (0..LOOK).step_by(every) {
                let (a, b) = (m(here + i - LOOK / 2), m(to + i - LOOK / 2));
                ab += a * b;
                bb += b * b;
            }
            ab / bb.sqrt()
        };
        let rough = (lo..hi).step_by(4).max_by(|a, b| how(*a, 4).total_cmp(&how(*b, 4))).unwrap_or(lo);
        let d = (rough - 4..=rough + 4).max_by(|a, b| how(*a, 1).total_cmp(&how(*b, 1))).unwrap_or(rough) as f64;
        if by > 1.0 { self.behind + d } else { self.behind - d }
    }
}

/// An octave below the lowest tone, made by turning every second wave around.
#[derive(Clone, Default)]
pub struct Below {
    band: [Svf; 4],
    last: f32,
    /// Since the last wave began, and how long waves are, in frames.
    since: f32,
    wave: f32,
    side: f32,
    clean: [Svf; 2],
    dry: Biquad,
}
impl Below {
    pub fn run(&mut self, buf: &mut [[f32; 2]], fx: &SubFx, rate: f32) -> bool {
        let (top, bottom) = (svf_g(fx.sub_from, rate), svf_g(30.0, rate));
        self.dry.set(Band::LowShelf, fx.sub_from * 1.3, fx.sub_keep, 0.8, rate);
        let (amount, drive) = (if fx.sub_amount <= -60.0 { 0.0 } else { db(fx.sub_amount) }, db(fx.sub_drive));
        if self.wave == 0.0 {
            (self.wave, self.side) = (rate / 60.0, 1.0);
        }
        for f in buf {
            let x = (f[0] + f[1]) * 0.5;
            let mut y = self.band[0].run(x, top, 1.848).0;
            y = self.band[1].run(y, top, 0.765).0;
            y = self.band[2].run(y, bottom, K).2;
            self.since += 1.0;
            // A wave begins where the sound goes up through the middle, but not sooner than the highest tone could.
            if self.last <= 0.0 && y > 0.0 && self.since > rate / (fx.sub_from * 1.6) {
                let long = self.since.min(rate / 30.0);
                self.wave += (long - self.wave) * 0.35;
                self.since = 0.0;
                self.side = -self.side;
            }
            self.last = y;
            // Only the octave below itself is left, not the tones that come with turning.
            let g = svf_g(0.62 * rate / self.wave, rate);
            let mut low = self.clean[0].run(y * self.side * 1.18, g, 1.848).0;
            low = self.clean[1].run(low, g, 0.765).0;
            if fx.sub_drive > 0.0 {
                low = (low * drive).tanh() / drive.sqrt();
            }
            for (c, v) in f.iter_mut().enumerate() {
                if fx.sub_keep != 0.0 {
                    *v = self.dry.run(*v, c);
                }
                *v += low * amount;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::check::*;
    use super::*;
    use serde_json::json;

    /// One effect whose settings are a flat list.
    fn with(kind: FxKind, settings: &[(&str, f32)]) -> Effect {
        let mut e = Effect::new(kind);
        for (n, v) in settings {
            *e.knob(n).unwrap_or_else(|| panic!("{n}")).0 = *v;
        }
        e
    }
    fn sharp(mut e: Effect) -> Effect {
        e.be_quick();
        e
    }
    fn strength(x: &[[f32; 2]], hz: f64) -> f64 {
        to_db(at_hz(x, hz)[0])
    }

    #[test]
    fn every_band_comes_back_at_its_own_time() {
        // All times alike: the bands add up to one echo that sounds as the sound did.
        let same: Vec<(String, f32)> = (1..=ECHO_BANDS)
            .flat_map(|i| [(format!("banddelay_steps{i}"), 4.0), (format!("banddelay_feedback{i}"), 0.0)])
            .chain([("banddelay_dry".into(), 0.0), ("banddelay_mix".into(), 1.0)])
            .collect();
        let same: Vec<(&str, f32)> = same.iter().map(|(n, v)| (n.as_str(), *v)).collect();
        let e = with(FxKind::BandDelay, &same);
        for hz in [50.0, 150.0, 220.0, 600.0, 1700.0, 4800.0, 12000.0] {
            near(gain(&e, hz)[0], 0.0, 0.1, &format!("{hz} Hz"));
        }
        // A click and where its parts come back.
        let mut click = vec![[0.0; 2]; STEPS * 20];
        click[10] = [1.0; 2];
        let e = with(FxKind::BandDelay, &[("banddelay_dry", 0.0), ("banddelay_steps1", 8.0), ("banddelay_steps8", 2.0), ("banddelay_level2", -60.0),
            ("banddelay_level3", -60.0), ("banddelay_level4", -60.0), ("banddelay_level5", -60.0), ("banddelay_level6", -60.0), ("banddelay_level7", -60.0),
            ("banddelay_pan8", 1.0), ("banddelay_feedback8", 0.5)]);
        let y = play(&e, &click, false);
        let sum = |step: usize, c: usize| y[step * STEPS..(step + 1) * STEPS].iter().map(|f| f[c].powi(2)).sum::<f32>();
        assert!(sum(2, 1) > 0.05 && sum(2, 0) < 1e-6, "{} {}", sum(2, 1), sum(2, 0));
        near((sum(4, 1) / sum(2, 1)) as f64, 0.25, 0.01, "the repeat is half as loud");
        assert!(sum(8, 0) > 1e-4 && sum(6, 0) < 1e-6 && sum(1, 1) < 1e-6);
    }

    #[test]
    fn chords_move_in_pitch_and_stay_clean() {
        let chord = |by: f64| -> Vec<[f32; 2]> {
            let parts = [220.0, 277.18, 329.63].map(|hz| tone(hz * by, 0.1, 2.0));
            (0..parts[0].len()).map(|i| [parts[0][i][0] + parts[1][i][0], parts[2][i][0]]).collect()
        };
        for st in [-12.0f32, -5.0, -1.0, 0.5, 3.0, 7.0, 12.0, 24.0] {
            let by = 2f64.powf(st as f64 / 12.0);
            let y = play(&with(FxKind::Pitch, &[("shifter_semitones", st)]), &chord(1.0), false);
            for (hz, c) in [(220.0, 0), (277.18, 0), (329.63, 1)] {
                near(to_db(at_hz(&y, hz * by)[c] / 0.1), 0.0, 0.7, &format!("{st} semitones, {hz} Hz"));
                assert!(to_db(at_hz(&y, hz * by)[1 - c] / 0.1) < -35.0, "{st}: it stays on its side");
            }
            // What is left when the three tones are taken away.
            let w = &y[y.len() - 24000..];
            let all: f64 = w.iter().flatten().map(|v| (*v as f64).powi(2)).sum::<f64>() / 24000.0;
            let want = 3.0 * 0.1f64.powi(2) / 2.0;
            near(to_db((all / want).sqrt()), 0.0, 0.7, &format!("{st} semitones, everything"));
        }
    }

    #[test]
    fn a_harmony_is_as_loud_as_the_sound() {
        let x = music(3.0);
        let y = play(&with(FxKind::Pitch, &[("shifter_semitones", 7.0), ("shifter_mix", 0.5)]), &x, false);
        near(loud(&y[48000..]), loud(&x[48000..]), 1.0, "both together");
    }

    #[test]
    fn single_notes_and_hits_move_in_the_sharp_way() {
        for st in [-12.0f32, -3.0, 4.0, 12.0] {
            let by = 2f64.powf(st as f64 / 12.0);
            let y = play(&sharp(with(FxKind::Pitch, &[("shifter_semitones", st)])), &tone(196.0, 0.2, 2.0), false);
            near(to_db(at_hz(&y, 196.0 * by)[0] / 0.2), 0.0, 1.5, &format!("{st} semitones"));
        }
        // A hit stays one hit, near where it was.
        let mut x = vec![[0.0; 2]; 48000];
        for i in 0..2000 {
            let v = (-(i as f32) / 300.0).exp() * (i as f32 * 0.3).sin();
            x[20000 + i] = [v; 2];
        }
        for e in [with(FxKind::Pitch, &[("shifter_semitones", 3.0)]), sharp(with(FxKind::Pitch, &[("shifter_semitones", 3.0)]))] {
            let y = play(&e, &x, false);
            let late = lateness(&e);
            let sum = |a: usize, b: usize| y[a..b].iter().map(|f| f[0].powi(2)).sum::<f32>();
            let all = sum(0, y.len());
            let part = sum(20000 + late - 700, 20000 + late + 2200) / all;
            assert!(part > 0.8, "{late}: {part}");
        }
    }

    #[test]
    fn a_pitch_shifter_that_does_nothing_is_exact() {
        let x = music(1.5);
        for e in [Effect::new(FxKind::Pitch), sharp(Effect::new(FxKind::Pitch)), with(FxKind::Pitch, &[("shifter_mix", 0.0), ("shifter_semitones", 5.0)])] {
            let (y, late) = (play(&e, &x, false), lateness(&e));
            assert!((late..x.len()).all(|i| (y[i][0] - x[i - late][0]).abs() < 1e-6));
        }
        // The long way round, through the spectrum and back, is right too.
        let e = with(FxKind::Pitch, &[("shifter_cents", 0.001)]);
        let (y, late) = (play(&e, &x, false), lateness(&e));
        let off = (30000..x.len()).map(|i| (y[i][0] - x[i - late][0]).powi(2)).sum::<f32>() / (30000..x.len()).map(|i| x[i][0].powi(2)).sum::<f32>();
        assert!(off < 1e-3, "{off}");
    }

    #[test]
    fn the_body_can_keep_its_size() {
        // A buzz at 110 Hz with a throat that is loud around 900 Hz.
        let buzz: Vec<[f32; 2]> = (0..96000)
            .map(|i| {
                let t = i as f64 / RATE as f64 * std::f64::consts::TAU;
                [(1..40).map(|n| { let hz = n as f64 * 110.0; (t * hz).sin() * 0.1 / (1.0 + ((hz - 900.0) / 200.0).powi(2)) }).sum::<f64>() as f32; 2]
            })
            .collect();
        let middle = |e: &Effect| {
            let y = play(e, &buzz, false);
            let (mut a, mut b) = (0.0, 0.0);
            for n in 1..25 {
                let hz = n as f64 * 164.81;
                let p = at_hz(&y, hz)[0].powi(2);
                (a, b) = (a + p * hz, b + p);
            }
            a / b
        };
        let moved = with(FxKind::Pitch, &[("shifter_semitones", 7.0)]);
        let mut kept = moved.clone();
        if let Effect::Pitch(x) = &mut kept {
            x.shifter_keep = true;
        }
        let (a, b) = (middle(&moved), middle(&kept));
        assert!(a > 1250.0 && b < 1080.0, "{a} {b}");
        near(to_db((loud_of(&play(&kept, &buzz, false)) / loud_of(&buzz)).sqrt()), 0.0, 3.0, "about as loud");
    }
    fn loud_of(x: &[[f32; 2]]) -> f64 {
        x[48000..].iter().map(|f| (f[0] as f64).powi(2)).sum::<f64>()
    }

    #[test]
    fn the_octave_below_is_an_octave_below() {
        for hz in [41.2, 55.0, 73.4, 98.0] {
            let y = play(&with(FxKind::Sub, &[("sub_amount", 0.0)]), &tone(hz, 0.2, 2.0), false);
            near(strength(&y, hz / 2.0) - to_db(0.2), 0.0, 3.0, &format!("under {hz} Hz"));
            assert!(strength(&y, hz * 1.5) < strength(&y, hz / 2.0) - 20.0, "{hz}: clean");
        }
        // What is above stays as it is, and a chord in the middle makes nothing.
        let y = play(&with(FxKind::Sub, &[("sub_amount", 0.0)]), &tone(1000.0, 0.2, 2.0), false);
        near(strength(&y, 1000.0), to_db(0.2), 0.01, "the middle");
        assert!(strength(&y, 500.0) < -80.0);
        let quiet = play(&with(FxKind::Sub, &[("sub_keep", -24.0), ("sub_amount", -60.0)]), &tone(50.0, 0.2, 2.0), false);
        assert!(strength(&quiet, 50.0) < to_db(0.2) - 15.0);
    }

    #[test]
    fn nothing_breaks() {
        // Everything is set to random values again and again while it plays.
        let (x, mut r) = (music(0.6), Rng(3));
        for kind in [FxKind::BandDelay, FxKind::Pitch, FxKind::Sub] {
            let names: Vec<String> = kind.describe().as_object().unwrap().keys().cloned().collect();
            for round in 0..8 {
                let (mut p, mut e) = (FxState::new(1, kind, RATE), Effect::new(kind));
                for (i, part) in x.chunks(997).enumerate() {
                    for n in &names {
                        let Some((k, range)) = e.knob(n) else { continue };
                        let u = (r.next() * 0.7 + 0.5).clamp(0.0, 1.0);
                        if r.next() > 0.0 {
                            *k = range.lo + (range.hi - range.lo) * u;
                        }
                    }
                    match &mut e {
                        Effect::Pitch(x) if i % 9 == 8 => (x.shifter_way, x.shifter_keep) = (if r.next() > 0.0 { ShiftWay::Smooth } else { ShiftWay::Sharp }, r.next() > 0.0),
                        Effect::BandDelay(x) => x.banddelay_bounce = r.next() > 0.0,
                        _ => {}
                    }
                    let mut b = part.to_vec();
                    p.run(&mut b, &e, &Scene { rate: [44100.0, 48000.0, 96000.0][round % 3], bpm: 20.0 + 60.0 * round as f32, pos: None, ticks: 0.0, key: &[] });
                    assert!(b.iter().flatten().all(|v| v.is_finite()) && peak(&b) < 30.0, "{} {:?}", peak(&b), e.changed());
                }
            }
        }
    }

    #[test]
    #[ignore = "measures speed"]
    fn speed() {
        let x = music(10.0);
        for e in [Effect::new(FxKind::BandDelay), with(FxKind::Pitch, &[("shifter_semitones", 12.0), ("shifter_formant", 2.0)]), with(FxKind::Pitch, &[("shifter_semitones", -5.0)]),
            sharp(with(FxKind::Pitch, &[("shifter_semitones", 5.0)])), Effect::new(FxKind::Sub)] {
            let t = std::time::Instant::now();
            play(&e, &x, true);
            println!("{} {}: {:.2}% of a core", e.kind().label(), json!(e.changed()), t.elapsed().as_secs_f32() * 10.0);
        }
    }
}
