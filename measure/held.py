"""Measures bowed, blown and sung notes: overtones, breath or bow noise, how the note starts, and how it wavers."""
import sys, pickle, numpy as np
from multiprocessing import Pool
import sources as S, struck as K

SR, BANDS = K.SR, K.BANDS
HARMONICS = 64
CACHE = "/tmp/held.pickle"


def psd(x, n):
    w = np.hanning(n); hop = n // 4
    fr = np.arange(0, max(1, len(x) - n + 1), hop)
    x = np.pad(x, (0, max(0, n - len(x))))
    P = np.mean([np.abs(np.fft.rfft(x[a:a + n] * w)) ** 2 for a in fr], 0)
    return P * 2 / (w ** 2).sum() / n                 # mean square per bin


def tune(P, hz, f0):
    best, at = -1e9, f0
    for c in np.arange(-70, 71, 2.0):
        f = f0 * 2 ** (c / 1200); s = 0
        for n in range(1, 9):
            a, b = int(n * f * 2 ** (-14 / 1200) / hz), int(np.ceil(n * f * 2 ** (14 / 1200) / hz)) + 1
            if b < len(P):
                s += np.sqrt(P[a:b + 1].mean())
        if s > best:
            best, at = s, f
    return at


def lines(x, f0):
    """Mean square of each overtone, and of the noise in each band."""
    n = 1 << int(np.clip(np.ceil(np.log2(SR / f0 * 14)), 12, 15)); n = min(n, 1 << int(np.log2(len(x))))
    P = psd(x, n); hz = SR / n
    h = np.zeros(HARMONICS); floor = np.zeros(len(P)); f = np.arange(len(P)) * hz
    for k in range(1, HARMONICS + 1):
        c = k * f0
        if c > 17500:
            break
        half = min(max(c * (2 ** (45 / 1200) - 1), 3 * hz), 0.36 * f0)
        i = (f > c - half) & (f < c + half); o = (np.abs(f - c) < 0.62 * f0) & (np.abs(f - c) > 0.4 * f0)
        if not o.any() or not i.any():
            break
        fl = np.median(P[o]) / np.log(2)
        h[k - 1] = max(P[i].sum() - fl * i.sum(), 0)
        floor[(f >= c - 0.5 * f0) & (f < c + 0.5 * f0)] = fl
    low = f < 0.5 * f0
    floor[low] = np.minimum(np.median(P[low]) if low.any() else 0, floor[~low].max())
    top = f > (k - 0.5) * f0
    if k * f0 > 17500: floor[top] = 0
    elif top.any(): floor[top] = P[top]
    lv = np.array([floor[(f >= B / 1.276) & (f < B * 1.276)].sum() for B in BANDS])
    return h, lv


def to_gain(lv):
    """From band power to the gain of each noise filter fed with white noise."""
    f = np.linspace(20, SR / 2, 6000); g = K.band_gain(f)
    M = np.array([[g[(f >= B / 1.276) & (f < B * 1.276), c].sum() / 6000 for c in range(12)] for B in BANDS])
    Y = lv / np.diag(M) * 0.7
    for _ in range(12):
        Y = Y * ((lv / np.maximum(Y @ M.T, 1e-16)) @ M) / M.sum(0)
    return np.sqrt(Y)


def waver(x, f0, h):
    """Vibrato rate and depth in cents, and how much pitch and level drift otherwise."""
    k = int(np.argmax(h[:6])) + 1
    c, t = K.envelope(x, k * f0, int(SR / (0.5 * f0) * 2), 240)
    if len(c) < 100:
        return 0, 0, 0, 0, 0
    a = np.abs(c); d = np.angle(c[1:] * np.conj(c[:-1])) * SR / 240 / 2 / np.pi
    ok = a[1:] > 0.2 * np.median(a)
    cents = np.where(ok, 1200 * np.log2(np.clip(1 + d / (k * f0), 0.9, 1.1)), 0)
    cents -= np.convolve(np.pad(cents, 60, "edge"), np.ones(121) / 121, "valid")
    w = np.hanning(len(cents)); F = np.abs(np.fft.rfft(cents * w, 8192)) * 2 / w.sum(); r = np.fft.rfftfreq(8192, 240 / SR)
    b = (r > 3.8) & (r < 8.5); i = np.argmax(F * b); depth = F[i]
    rest = cents - depth * np.cos(2 * np.pi * r[i] * np.arange(len(cents)) * 240 / SR + np.angle(np.fft.rfft(cents * w, 8192)[i]))
    la = 20 * np.log10(np.maximum(a, 1e-6)); la -= np.convolve(np.pad(la, 60, "edge"), np.ones(121) / 121, "valid")
    G = np.abs(np.fft.rfft(la * np.hanning(len(la)), 8192)) * 2 / w.sum()
    return r[i], depth, np.sqrt(np.median(rest ** 2)) * 1.48, np.sqrt(np.median(la ** 2)) * 1.48, G[i]


def starts(x, f0, h):
    """Seconds until low, middle and high overtones reach most of their level."""
    n = int(np.clip(SR / f0 * 3, 512, 4096)); hop = 120; w = np.hanning(n)
    y = np.pad(x[:int(1.2 * SR)], (n // 2, n)); idx = np.arange(0, min(len(x), int(1.2 * SR)), hop)[:, None] + np.arange(n)[None]
    P = np.abs(np.fft.rfft(y[idx] * w)) ** 2; f = np.fft.rfftfreq(n, 1 / SR); out = []
    for a, b in ((0.5, 2.5), (2.5, 7.5), (7.5, 24.5)):
        e = np.sqrt(P[:, (f >= a * f0) & (f < min(b * f0, 16000))].sum(1))
        if e.max() < 1e-9 or a * f0 > 14000:
            out.append(out[-1]); continue
        s = np.median(e[int(0.35 * SR / hop):int(0.9 * SR / hop)]) if len(e) > 0.5 * SR / hop else e.max()
        i5, i8 = np.argmax(e > 0.25 * s), np.argmax(e > 0.8 * s)
        out.append(max(0.003, (i8 - 0) * hop / SR))
    return out


def measure(loud, soft, f0):
    out = {}
    for name, path in (("loud", loud), ("soft", soft)):
        if not path:
            continue
        x = K.load(path, 5.0)
        a = int(min(0.45 * SR, len(x) * 0.25)); b = int(min(len(x) - 0.1 * SR, 4.0 * SR)); b = max(b, a + 6000)
        st = x[a:b]; r = np.sqrt((st ** 2).mean()); x = x / r; st = st / r
        n = 1 << int(np.log2(len(st))); n = min(n, 32768)
        f = tune(psd(st, n), SR / n, f0)
        h, lv = lines(st, f)
        o = {"f0": f, "h": h, "noise": to_gain(lv), "rms": r}
        on = x[:int(0.1 * SR)]
        if len(on) > 2048:
            _, l1 = lines(np.pad(on, (0, 0)), f); o["onset"] = to_gain(l1)
        o["waver"] = waver(st, f, h); o["starts"] = starts(x, f, h)
        out[name] = o
    return out


def one(j):
    n, k, l, s = j
    try:
        while True:
            m = measure(l, s, 440 * 2 ** ((k - 69) / 12)); h = m["loud"]["h"]
            if max(h[0], h[2], h[4]) > 0.002 * h.max():
                return n, k, m
            k += 12                                # only every second overtone: the file is named an octave low
    except Exception as e:
        return n, k, repr(e)


if __name__ == "__main__":
    js = [(n, k, l["file"], s and s["file"]) for n, e in S.HELD.items() if not sys.argv[1:] or n in sys.argv[1:] for k, l, s in S.pick(e, 5)]
    out = {}
    with Pool(int(2)) as p:
        for n, k, m in p.imap(one, js, 1):
            if isinstance(m, str):
                print("FAIL", n, k, m, flush=True); continue
            out.setdefault(n, {})[k] = m; o = m["loud"]
            db = 10 * np.log10(o["h"][:8] / o["h"].max() + 1e-9)
            print(f"{n:14}{k:4} {1200*np.log2(o['f0']/440)-100*(k-69):+4.0f}ct {'S' if 'soft' in m else '-'} h {' '.join('%3.0f'%v for v in db)} noise {10*np.log10((o['noise']**2).sum()*.08+1e-9):4.0f} vib {o['waver'][0]:.1f}Hz {o['waver'][1]:3.0f}ct {o['waver'][4]:.1f}dB jit {o['waver'][2]:.1f}ct {o['waver'][3]:.1f}dB start {' '.join('%3.0f'%(v*1000) for v in o['starts'])}", flush=True)
    pickle.dump(out, open(CACHE if not sys.argv[1:] else "/tmp/held_part.pickle", "wb"))
