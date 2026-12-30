//! Packs 24-bit stereo sound as FLAC without losing anything.

const BLOCK: usize = 4096;
const DEPTH: u32 = 24;

/// Bits, with the highest one first.
#[derive(Default)]
struct Bits {
    out: Vec<u8>,
    held: u64,
    n: u32,
}
impl Bits {
    /// Adds the lowest `n` bits of `v`, at most 32.
    fn put(&mut self, v: u64, n: u32) {
        self.held = self.held << n | v & ((1 << n) - 1);
        self.n += n;
        while self.n >= 8 {
            self.n -= 8;
            self.out.push((self.held >> self.n) as u8);
        }
    }
    fn zeros(&mut self, mut n: u32) {
        while n > 0 {
            let some = n.min(32);
            self.put(0, some);
            n -= some;
        }
    }
    fn fill_byte(&mut self) {
        self.put(0, (8 - self.n) % 8);
    }
}

fn crc(data: &[u8], poly: u32, bits: u32) -> u64 {
    let mut c = 0;
    for b in data {
        c ^= (*b as u32) << (bits - 8);
        for _ in 0..8 {
            c = c << 1 ^ if c >> (bits - 1) & 1 == 1 { poly } else { 0 };
        }
    }
    (c & ((1 << bits) - 1)) as u64
}

/// The best Rice parameter for values that add up to `sum`, and about how many bits they then take.
fn rice(sum: u64, n: usize) -> (u32, u64) {
    let cost = |k: u32| n as u64 * (k as u64 + 1) + (sum >> k);
    let k = (0..=30).min_by_key(|k| cost(*k)).unwrap_or(0);
    (k, cost(k))
}

/// What is left of a channel once each sample is guessed from the ones before it.
struct Plan {
    order: usize,
    /// The remainders, with the sign in the lowest bit.
    rest: Vec<u32>,
    /// The channel is split into two to the power of this many parts, each with its own parameter.
    split: u32,
    params: Vec<u32>,
    bits: u64,
}

fn plan(x: &[i32], depth: u32) -> Plan {
    let mut d: Vec<i64> = x.iter().map(|v| *v as i64).collect();
    let mut best: Option<Plan> = None;
    for order in 0..=4.min(x.len() - 1) {
        if order > 0 {
            for i in (order..d.len()).rev() {
                d[i] -= d[i - 1];
            }
        }
        let rest: Vec<u32> = d[order..].iter().map(|v| (v << 1 ^ v >> 63) as u32).collect();
        for split in 0..=6 {
            let part = x.len() >> split;
            if split > 0 && (part << split != x.len() || part <= 4) {
                break;
            }
            let mut bits = order as u64 * depth as u64;
            let mut params = Vec::with_capacity(1 << split);
            let mut from = 0;
            for i in 0..1 << split {
                let to = part * (i + 1) - order;
                let (k, cost) = rice(rest[from..to].iter().map(|v| *v as u64).sum(), to - from);
                params.push(k);
                bits += cost + 5;
                from = to;
            }
            if best.as_ref().is_none_or(|b| bits < b.bits) {
                let rest = if best.as_ref().is_some_and(|b| b.order == order) {
                    best.take().map(|b| b.rest).unwrap_or_default()
                } else {
                    rest.clone()
                };
                best = Some(Plan { order, rest, split, params, bits });
            }
        }
    }
    best.expect("order 0 always works")
}

fn channel(b: &mut Bits, x: &[i32], depth: u32, p: &Plan) {
    if x.iter().all(|v| *v == x[0]) {
        b.put(0, 8);
        return b.put(x[0] as u64, depth);
    }
    if p.bits >= x.len() as u64 * depth as u64 {
        b.put(1 << 1, 8);
        return x.iter().for_each(|v| b.put(*v as u64, depth));
    }
    b.put((8 | p.order as u64) << 1, 8);
    x[..p.order].iter().for_each(|v| b.put(*v as u64, depth));
    b.put(1, 2);
    b.put(p.split as u64, 4);
    let part = x.len() >> p.split;
    let mut from = 0;
    for (i, k) in p.params.iter().enumerate() {
        b.put(*k as u64, 5);
        let to = part * (i + 1) - p.order;
        for v in &p.rest[from..to] {
            b.zeros(v >> k);
            b.put(1, 1);
            b.put(*v as u64, *k);
        }
        from = to;
    }
}

/// Block numbers are written the way UTF-8 writes letters.
fn number(b: &mut Bits, n: u64) {
    if n < 0x80 {
        return b.put(n, 8);
    }
    let more = (1..6).find(|m| n < 1 << (6 * m + 6 - m)).unwrap_or(6);
    let lead = 0xff << (7 - more) & 0xff;
    b.put(lead | n >> (6 * more), 8);
    for i in (0..more).rev() {
        b.put(0x80 | n >> (6 * i) & 0x3f, 8);
    }
}

fn block(x: &[[i32; 2]], n: u64) -> Vec<u8> {
    let mut b = Bits::default();
    let l: Vec<i32> = x.iter().map(|f| f[0]).collect();
    let r: Vec<i32> = x.iter().map(|f| f[1]).collect();
    let mid: Vec<i32> = x.iter().map(|f| (f[0] + f[1]) >> 1).collect();
    let side: Vec<i32> = x.iter().map(|f| f[0] - f[1]).collect();
    let (pl, pr, pm, ps) = (plan(&l, DEPTH), plan(&r, DEPTH), plan(&mid, DEPTH), plan(&side, DEPTH + 1));
    let size = |p: &Plan, depth: u32| p.bits.min(x.len() as u64 * depth as u64);
    let joint = size(&pm, DEPTH) + size(&ps, DEPTH + 1) < size(&pl, DEPTH) + size(&pr, DEPTH);
    b.put(0xfff8, 16);
    b.put(0x70, 8);
    b.put(if joint { 0xa } else { 1 } << 4 | 0b1100, 8);
    number(&mut b, n);
    b.put(x.len() as u64 - 1, 16);
    b.put(crc(&b.out, 0x07, 8), 8);
    if joint {
        channel(&mut b, &mid, DEPTH, &pm);
        channel(&mut b, &side, DEPTH + 1, &ps);
    } else {
        channel(&mut b, &l, DEPTH, &pl);
        channel(&mut b, &r, DEPTH, &pr);
    }
    b.fill_byte();
    b.put(crc(&b.out, 0x8005, 16), 16);
    b.out
}

pub fn encode(x: &[[i32; 2]], rate: u32) -> Vec<u8> {
    let mut b = Bits::default();
    b.out.extend(b"fLaC");
    b.put(0x80, 8);
    b.put(34, 24);
    b.put(BLOCK as u64, 16);
    b.put(BLOCK as u64, 16);
    b.zeros(48); // the sizes of the smallest and largest block are not given
    b.put(rate as u64, 20);
    b.put(1, 3);
    b.put(DEPTH as u64 - 1, 5);
    b.put(x.len() as u64 >> 32, 4);
    b.put(x.len() as u64, 32);
    b.zeros(128); // and neither is a checksum of the whole
    let mut out = b.out;
    let blocks: Vec<&[[i32; 2]]> = x.chunks(BLOCK).collect();
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let share = blocks.len().div_ceil(cores).max(1);
    std::thread::scope(|s| {
        let work: Vec<_> = blocks
            .chunks(share)
            .enumerate()
            .map(|(i, some)| {
                let pack = move |(j, x): (usize, &&[[i32; 2]])| block(x, (i * share + j) as u64);
                s.spawn(move || some.iter().enumerate().flat_map(pack).collect::<Vec<u8>>())
            })
            .collect();
        for w in work {
            out.extend(w.join().expect("packing does not fail"));
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loud_noise_and_silence_stay_small_and_exact() {
        let mut seed = 1u32;
        let mut noise = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as i32 >> 8
        };
        let top = (1 << 23) - 1;
        let mut x: Vec<[i32; 2]> = (0..9000).map(|_| [noise(), noise()]).collect();
        x.extend([[0; 2]; 9000]);
        x.extend((0..9000).map(|i| if i % 2 == 0 { [top, -top - 1] } else { [-top - 1, top] }));
        x.extend((0..9001).map(|i| [((i as f32 * 0.05).sin() * 8e6) as i32; 2]));
        for n in [1, 2, 5, 4097, x.len()] {
            let y = encode(&x[..n], 44_100);
            assert!(y.len() < n * 6 + 100, "{n} frames took {} bytes", y.len());
            let p = std::env::temp_dir().join(format!("fb-pack-{}-{n}.flac", std::process::id()));
            std::fs::write(&p, y).unwrap();
            let back = crate::files::load_audio(&p);
            std::fs::remove_file(&p).unwrap();
            let back = back.unwrap();
            assert_eq!(back.frames.len(), n);
            for (a, b) in x.iter().zip(&back.frames) {
                for s in 0..2 {
                    assert!((a[s] as f32 / 8_388_608.0 - b[s]).abs() < 1e-6);
                }
            }
        }
    }
}
