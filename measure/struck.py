"""Measures struck and plucked sounds: how loud each overtone starts, how it fades, and the noise around it."""
import numpy as np, soundfile as sf
from scipy.signal import resample_poly

SR = 48000
BANDS = np.geomspace(70, 15000, 12)       # centres of the noise bands
Q = 1 / 0.9                               # their sharpness: two in a row with k = 0.9 in the engine
TAUS = np.geomspace(0.004, 14.0, 34)


def room(f0):
    """How many overtones to keep. Low strings have many more that can be heard, and cymbals are all overtones."""
    return 96 if not f0 else 112 if f0 < 100 else 80 if f0 < 200 else 48


def load(path, secs=8.0, edge=3.2):
    x, sr = sf.read(path, always_2d=True, dtype="float64")
    x = x[: int((secs + 2) * sr)]
    m = x.mean(1)
    if x.shape[1] > 1:                    # spaced microphones cancel when summed, so keep the louder side's level
        side = x[:, np.argmax((x ** 2).sum(0))]
        if (m ** 2).sum() < 0.6 * (side ** 2).sum():
            m = side
    if sr != SR:
        g = np.gcd(sr, SR); m = resample_poly(m, SR // g, sr // g)
    m = m - m.mean()
    e = np.convolve(m ** 2, np.ones(96) / 96, "same")
    on = int(np.argmax(e > e.max() * 10 ** -edge))
    m = m[max(0, on - 48):]
    m = m[: int(secs * SR)]
    n = min(480, len(m) // 4)
    m[-n:] *= np.linspace(1, 0, n)
    return m


def spectrum(x, a, n, pad=4):
    s = x[a:a + n]
    if len(s) < n:
        s = np.pad(s, (0, n - len(s)))
    w = np.hanning(n)
    return np.abs(np.fft.rfft(s * w, n * pad)) * 2 / w.sum()


def peaks(x, n, a, floor_db, lo, count):
    """Overtones that stand out of their surroundings: list of (frequency, height)."""
    m = spectrum(x, a, n); hz = SR / (n * 4)
    d = 20 * np.log10(m + 1e-12)
    w = max(9, int(160 / hz) | 1)
    # Height above the local median, on a coarse grid for speed.
    grid = np.arange(0, len(d), max(1, w // 4))
    med = np.interp(np.arange(len(d)), grid, [np.median(d[max(0, g - w):g + w + 1]) for g in grid])
    i = np.where((d[1:-1] > d[:-2]) & (d[1:-1] >= d[2:]))[0] + 1
    i = i[(d[i] - med[i] > floor_db) & (i * hz > lo) & (i * hz < 16000) & (d[i] > d.max() - 78)]
    out = []
    for k in i:
        a0, b0, c0 = d[k - 1], d[k], d[k + 1]
        p = 0.5 * (a0 - c0) / (a0 - 2 * b0 + c0) if a0 - 2 * b0 + c0 else 0
        out.append(((k + p) * hz, 10 ** (b0 / 20)))
    return sorted(out, key=lambda t: -t[1])[:count]


def envelope(x, f, width, hop=240):
    """Level and phase of one overtone over time. `width` is how many frames it averages."""
    t = np.arange(len(x))
    y = x * np.exp(-2j * np.pi * f / SR * t)
    w = np.hanning(width + 2)[1:-1]; w = w / w.sum()
    # A one-sided start: the first window only sees sound after the onset.
    n = 1 << int(np.ceil(np.log2(len(y) + width)))
    c = np.fft.ifft(np.fft.fft(y, n) * np.fft.fft(w, n))[:len(y) + width]
    at = np.arange(width - 1, len(x), hop)
    return 2 * c[at], (at - (width - 1) / 2) / SR


def fade(a, t, floor=0.0):
    """Fits a fast and a slow fade. Returns start level, fast time, slow time, share of the slow one."""
    ok = a > max(floor * 1.5, a.max() * 1e-4)
    stop = max(4, len(ok) - int(np.argmax(ok[::-1])) + 1)
    a, t = a[:stop], t[:stop]
    w = (np.maximum(a / a.max(), 1e-3)) ** 0.3 / (a + a.max() * 0.004)
    # A fade much faster than the first moment seen would be a wild guess about what came before.
    first = int(np.searchsorted(TAUS, t[0] * 0.9))
    D = np.exp(-t[:, None] / TAUS[None]) * w[:, None]; b = a * w
    G, r = D.T @ D, D.T @ b
    best = (1e30, 0, 0, 0, 0)
    for i in range(first, len(TAUS)):
        s = max(r[i] / G[i, i], 0); e = -2 * s * r[i] + s * s * G[i, i]
        if e < best[0]:
            best = (e, i, i, s, 0)
        for j in range(i + 3, len(TAUS)):
            det = G[i, i] * G[j, j] - G[i, j] ** 2 + 1e-15
            p = (r[i] * G[j, j] - r[j] * G[i, j]) / det; q = (r[j] * G[i, i] - r[i] * G[i, j]) / det
            if p <= 0 or q <= 0:
                continue
            e = -(p * r[i] + q * r[j])
            if e < best[0] * 1.0 - 1e-3 * (b @ b):
                best = (e, i, j, p, q)
    _, i, j, p, q = best
    return p + q, TAUS[i], TAUS[j], q / (p + q) if p + q > 0 else 0


def settle(p, t):
    """Averages a restless noise level over windows that grow with time."""
    edges = [0, 1, 2, 3, 4]
    while edges[-1] < len(p):
        edges.append(max(edges[-1] + 1, int(edges[-1] * 1.25)))
    edges[-1] = len(p)
    cut = [(a, b) for a, b in zip(edges[:-1], edges[1:]) if b > a]
    return np.sqrt([p[a:b].mean() for a, b in cut]), np.array([t[a:b].mean() for a, b in cut])


def band_gain(f):
    """How much power each noise filter passes at frequency f."""
    r = f[:, None] / BANDS[None]
    return 1 / (1 + (Q * (r - 1 / np.maximum(r, 1e-6))) ** 2) ** 2


def band_levels(x, m, hop=144, tonal=True):
    """Noise left over once the overtones `m` are taken out: level of each noise filter over time."""
    out = []
    for n, bs in ((2048, range(0, 3)), (768, range(3, 6)), (256, range(6, 12))):
        w = np.hanning(n)
        frames = max(1, (len(x) - 1) // hop)
        pad = np.pad(x, (n // 2, n)); pm = np.pad(m, (n // 2, n))
        idx = np.arange(frames)[:, None] * hop + np.arange(n)[None]
        px = np.abs(np.fft.rfft(pad[idx] * w)) ** 2; pm = np.abs(np.fft.rfft(pm[idx] * w)) ** 2
        f = np.fft.rfftfreq(n, 1 / SR)
        for b in bs:
            lo, hi = BANDS[b] / 1.276, BANDS[b] * 1.276
            s = (f >= lo) & (f < hi)
            k = 2 / (w ** 2).sum() / n          # power inside the band, as mean square
            ex, em = px[:, s].sum(1) * k, pm[:, s].sum(1) * k
            # Between overtones the floor shows as the middle value, which peaks hardly move.
            mid = np.median(px[:, s], 1) / np.log(2) * s.sum() * k
            out.append(np.maximum(np.minimum(ex - 1.2 * em, mid), 0) if tonal else np.maximum(ex - em, 0))
    P = np.array(out).T
    if tonal:                              # a long window sees between overtones that a short one smears together
        n = 4096; w = np.hanning(n); pad = np.pad(x, (n // 2, n)); f = np.fft.rfftfreq(n, 1 / SR)
        idx = np.arange(len(P))[:, None] * hop + np.arange(n)[None]
        px = np.abs(np.fft.rfft((pad[idx] * w).astype(np.float32))) ** 2
        for b in range(12):
            s = (f >= BANDS[b] / 1.276) & (f < BANDS[b] * 1.276)
            P[:, b] = np.minimum(P[:, b], np.median(px[:, s], 1) / np.log(2) * s.sum() * 2 / (w ** 2).sum() / n * 1.5)
    # White noise of unit power spreads evenly up to 24 kHz.
    f = np.linspace(20, SR / 2, 6000); g = band_gain(f)
    M = np.array([[g[(f >= B / 1.276) & (f < B * 1.276), c].sum() / 6000 for c in range(12)] for B in BANDS])
    Y = P / np.diag(M) * 0.7               # a few steps towards filters that add up to the measured bands
    for _ in range(12):
        Y = Y * ((P / np.maximum(Y @ M.T, 1e-14)) @ M) / M.sum(0)
    return np.sqrt(Y), np.arange(len(P)) * hop / SR


def slide(glide, t):
    """How far a sliding tone has come, in seconds of the steady one. Skins start sharp: the blow stretches them."""
    g, tau = glide
    return t if not g else np.cumsum(2 ** (g * np.exp(-t / tau))) / SR


def find_glide(x):
    """How sharp a drum starts, in octaves, and how fast it settles, followed on its strongest tone."""
    a = spectrum(x, int(0.05 * SR), 12000); hz = np.arange(len(a)) * SR / 48000; ok = (hz > 35) & (hz < 350)
    if (a[ok] ** 2).sum() < 0.3 * (a ** 2).sum():
        return 0, 0.1                     # not a skin
    f = hz[ok][a[ok].argmax()]
    c, t = envelope(x[:int(0.6 * SR)], f, 1920, 240)
    if len(c) < 20:
        return 0, 0.1
    r = 1 + np.angle(c[1:] * np.conj(c[:-1])) * SR / 240 / 2 / np.pi / f; w = np.minimum(np.abs(c[1:]), np.abs(c[:-1])) ** 2; t = t[1:]
    good = (r > 0.6) & (r < 1.7) & (w > w.max() * 1e-3); y = np.log2(np.where(good, r, 1)); w = w ** 0.5 * good; best = (1e9, 0, 0.1)
    for tau in np.geomspace(0.02, 0.4, 16):
        A = np.stack([np.ones(len(t)), np.exp(-t / tau)], 1); k = w.copy()
        for _ in range(6):                 # the odd wild reading counts for less
            v = np.linalg.lstsq(A * np.sqrt(k)[:, None], y * np.sqrt(k), rcond=None)[0]; k = w / (1 + (np.abs(A @ v - y) / 0.03) ** 2)
        e = (w * np.minimum(np.abs(A @ v - y), 0.1)).sum()
        if e < best[0]:
            best = (e, v[1], tau)
    return (float(best[1]), float(best[2])) if 0.02 < best[1] < 1.2 else (0, 0.1)


def synth(ps, n, root=None, glide=(0, 0.1)):
    t = np.arange(n) / SR; y = np.zeros(n); u = slide(glide, t)
    for f, a, t1, t2, s, *o in ps:
        y += a * ((1 - s) * np.exp(-t / t1) + s * np.exp(-t / t2)) * np.cos(2 * np.pi * f * u + o[-1])
    return y


def loudness(x):
    """Roughly how loud the first third of a second is to the ear."""
    n = 16384; p = np.abs(np.fft.rfft(x[:n], n)) ** 2; f = np.fft.rfftfreq(n, 1 / SR) + 1e-9
    a = 12194 ** 2 * f ** 4 / ((f ** 2 + 20.6 ** 2) * np.sqrt((f ** 2 + 107.7 ** 2) * (f ** 2 + 737.9 ** 2)) * (f ** 2 + 12194 ** 2))
    return np.sqrt((p * (a * 1.2589) ** 1.4).sum()) / n


def measure(path, soft=None, f0=None, secs=8.0):
    x = load(path, secs, 3.2 if f0 else 2.3)
    m = fit(path, soft, f0, secs)
    if not f0:
        glide = find_glide(x)
        if glide[0]:
            other = fit(path, soft, f0, secs, glide)
            if distance(other["x"], render(other, len(x))) < distance(m["x"], render(m, len(x))) + 0.1:
                m = other
    return m


def fit(path, soft, f0, secs, glide=(0, 0.1)):
    x = load(path, secs, 3.2 if f0 else 2.3)
    peak = np.abs(x).max(); x = x / peak; real = x
    if glide[0]:                          # played back at a changing speed so that its tones stand still
        t = np.arange(len(x)) / SR; x = np.interp(t, slide(glide, t), x)
    base = f0 or 60.0
    found = []; most = room(f0)
    # Long windows tell close overtones apart; short ones catch those that fade at once.
    sizes = [(min(int(SR * (0.7 if base < 130 else 0.35)), len(x) // 2), 0.02, 11), (int(SR * 0.09), 0.002, 9), (int(SR * 0.035), 0.0, 8)]
    for n, a, fl in sizes:
        if len(x) < n + a * SR or n < 512:
            continue
        if not f0:
            fl += 3
        gap = (0.35 * f0 if f0 else 2.2 * SR / n)
        for f, h in peaks(x, n, int(a * SR), fl, base * 0.45 if f0 else 28, most * 2):
            if all(abs(f - g) > max(gap if n < SR * 0.3 else 1.6 * SR / n * 1.5, f * 0.008) for g, _ in found):
                found.append((f, h))
    if f0:
        near = [f for f, _ in found if abs(1200 * np.log2(f / f0)) < 70]
        if near:
            f0 = near[0]
    fs = np.array(sorted(f for f, _ in found))
    ps = []
    for f, h in sorted(found, key=lambda t: -t[1])[:most * 2]:
        d = np.abs(fs - f); d = d[d > 1e-6]
        space = d.min() if len(d) else 400
        width = int(np.clip(3.2 * SR / space, SR * 0.006, SR * 0.12))
        c, t = envelope(x, f, width)
        if len(c) < 4:
            continue
        a = np.abs(c)
        # Correct the frequency from how the phase turns while it is loud.
        k = max(3, min(len(c) - 1, int(0.25 * SR / 240)))
        turn = np.angle(np.sum(c[1:k] * np.conj(c[:k - 1])))
        fl = np.median(a[-max(4, len(a) // 10):]) if len(a) > 200 else 0
        top = int(np.argmax(a[: max(1, int(0.04 * SR / 240))]))     # the attack itself is modelled apart
        A, t1, t2, s = fade(a[top:], t[top:], fl)
        if A > 1.6 * a.max():
            A = 1.6 * a.max()
        g = f + turn * SR / 240 / 2 / np.pi
        # Where in its cycle it starts, judged from the first moments.
        j = min(len(c), 4); start = np.angle(np.sum(c[:j] * np.exp(-2j * np.pi * (g - f) * t[:j])))
        ps.append([g, A, t1, t2, s, a, t, width, start])
    ps.sort(key=lambda p: -p[1])
    kept = []
    for p in ps:                          # the same overtone, found twice
        if all(abs(p[0] - q[0]) > max(1.5, 0.004 * q[0]) for q in kept):
            kept.append(p)
    ps = kept
    score = lambda p: p[1] * np.sqrt(((1 - p[4]) * p[2] + p[4] * p[3]) + 0.004) * (1 + p[0] / 3000)
    ps = sorted(ps, key=score, reverse=True)[:most]
    ps = [p for p in ps if p[1] > 1e-5 and p[0] > 25]
    x = real
    m = synth(ps, len(x), None, glide)
    N, tn = band_levels(x[:int(3.5 * SR)], m[:int(3.5 * SR)], tonal=f0 is not None)
    noise = []
    for b in range(12):
        a, t = settle(N[:, b] ** 2, tn)
        k = int(np.argmax(a[:6] if f0 else a)); swell = 0.0
        if t[k] > 0.012 and a[k] > 1.3 * a[:3].max():       # cymbals and shakers bloom after the hit
            swell = t[k] / 2.5
        else:
            k = int(np.argmax(a[:4]))
        A, t1, t2, sl = fade(a[k:] + 1e-9, t[k:] - (0 if swell else t[k]) + 1e-4, np.median(a[-6:]) if len(x) > 2 * SR else 0)
        if swell:
            A = min(A, a[k] * 3)
        noise.append((A, t1, t2, sl, swell))
    # How fast it rises.
    e = np.sqrt(np.convolve(x ** 2, np.ones(48) / 48, "same")); top = e[:int(0.12 * SR)]
    rise = max(0.0005, (np.argmax(top > 0.85 * top.max()) - np.argmax(top > 0.1 * top.max())) / SR)
    out = {"f0": f0 or 60.0, "ps": [p[:5] + [p[8]] for p in ps], "noise": noise, "rise": rise, "level": loudness(x), "x": x, "peak": peak, "glide": glide}
    if not f0:
        # Short hits blur in the windows above, so play the result and put right what comes out too quiet or loud.
        short = x[:SR // 4]; none = np.zeros(len(short))
        want = (band_levels(short, none, tonal=False)[0][:8] ** 2).sum(0)
        best = (distance(x, render(out, len(x))), out["noise"])
        for turn in range(3):
            got = (band_levels(render(out, len(short), turn), none, tonal=False)[0][:8] ** 2).sum(0)
            k = np.clip(np.sqrt(want / np.maximum(got, 1e-12)), 0.4, 3)
            # Only the start changes; the slow fade was measured well.
            fast = [max(a * (k[b] - z), 0) for b, (a, _, _, z, _) in enumerate(out["noise"])]
            out["noise"] = [(q + a * z, t1, t2, a * z / (q + a * z + 1e-12), up) for q, (a, t1, t2, z, up) in zip(fast, out["noise"])]
            best = min(best, (distance(x, render(out, len(x))), out["noise"]), key=lambda b: b[0])
        out["noise"] = best[1]
    out = refine(out, x)
    if soft:
        y = load(soft, min(secs, 2.5)); gain = 1 / peak
        y = y * gain
        out["soft_ps"] = []
        for p in ps:
            c, t = envelope(y, p[0], min(p[7], len(y) // 3)); w = np.exp(-t[:60] / p[2]) * (1 - p[4]) + np.exp(-t[:60] / p[3]) * p[4]
            a = np.abs(c)[:60]; w = w[:len(a)]
            out["soft_ps"].append((a @ w) / (w @ w))
        N2, _ = band_levels(y[:SR // 3], np.zeros(min(len(y), SR // 3)))
        N1, _ = band_levels(x[:SR // 3], np.zeros(min(len(x), SR // 3)))
        out["soft_noise"] = [float(np.clip(N2[:12, b].max() / (N1[:12, b].max() + 1e-9), 0.001, 1)) for b in range(12)]
    return out


def refine(m, x, turns=60):
    """Puts the levels right all at once. Each overtone and noise band is a fast and a slow part, and all of them have to
    add up to what is really there in every band at every moment (non-negative matrix factorization with known shapes)."""
    n = 1024; W = np.hanning(n); x = x[:int(2.6 * SR)]
    if len(x) < 2 * n:
        return m
    cuts = np.unique(np.round(np.concatenate([[0, 1, 2, 3, 4], np.geomspace(5, (len(x) - n) // 256 + 1, 14)])).astype(int))
    f = np.fft.rfftfreq(n, 1 / SR); e = np.concatenate([[0], np.geomspace(75, 16000, 30)])
    bands = [(f >= a) & (f < b) for a, b in zip(e[:-1], e[1:])]; bands = [b for b in bands if b.any()]
    starts = np.arange(cuts[-1]) * 256
    p = np.abs(np.fft.rfft(x[np.minimum(starts, len(x) - n)[:, None] + np.arange(n)[None]] * W)) ** 2
    gather = lambda v: np.array([v[a:b].mean(0) for a, b in zip(cuts[:-1], cuts[1:])])
    V = gather(np.array([p[:, b].sum(1) for b in bands]).T)                 # time, band
    ts = (starts[:, None] + np.arange(0, n, 32)[None]) / SR; w2 = W[::32] ** 2 / (W[::32] ** 2).sum()
    rise = 1 - np.exp(-ts / max(0.0004, m["rise"] / 3))
    over = lambda tau, up=0: gather(((np.exp(-ts / tau) * rise * (1 - np.exp(-ts / up) if up else 1)) ** 2 * w2).sum(1))
    E, G, a = [], [], []
    g, tau = m.get("glide", (0, 0.1)); bend = 2 ** (g * np.exp(-gather(ts.mean(1)) / tau)) if g else np.ones(1)
    pad = 8; lobe = np.abs(np.fft.fft(W, n * pad)) ** 2 / 4                # how a steady tone shows up around itself
    for q in m["ps"]:
        k = np.round((f[None] - q[0] * bend[:, None]) * n * pad / SR).astype(int) % (n * pad)
        g = np.array([lobe[k][:, b].sum(1) for b in bands]).T
        for tau, s in ((q[2], 1 - q[4]), (q[3], q[4])):
            E.append(over(tau)); G.append(g); a.append((q[1] * s) ** 2)
    N = band_gain(np.maximum(f, 20)) * (W ** 2).sum()
    for c, q in enumerate(m["noise"]):
        g = np.array([[N[b, c].sum() for b in bands]])
        for tau, s in ((q[1], 1 - q[3]), (q[2], q[3])):
            E.append(over(tau, q[4])); G.append(g); a.append((q[0] * s) ** 2)
    a = np.array(a); H = np.array([(e[:, None] * g).ravel() for e, g in zip(E, G)]); V = V.ravel()
    first = a.copy(); floor = V.max() * 1e-7
    # Quiet moments count too, so weigh by relative rather than absolute error.
    for _ in range(turns):
        Y = a @ H + floor
        up = H @ ((V + floor) / Y ** 1.5); down = H @ Y ** -0.5
        a = np.clip(a * np.sqrt(up / np.maximum(down, 1e-30)), first * 0.02, first * 30)
    a = np.sqrt(a); out = dict(m); k = len(m["ps"])
    pair = lambda i: (a[2 * i] + a[2 * i + 1], a[2 * i + 1] / max(a[2 * i] + a[2 * i + 1], 1e-12))
    out["ps"] = [[q[0], pair(i)[0], q[2], q[3], pair(i)[1]] + q[5:] for i, q in enumerate(m["ps"])]
    out["noise"] = [(pair(k + i)[0], q[1], q[2], pair(k + i)[1], q[4]) for i, q in enumerate(m["noise"])]
    before, after = (distance(x, render(v, len(x))) for v in (m, out))
    out["refined"] = (before, after)
    return out if after < before else m


def distance(a, b):
    """Average difference in dB between two sounds over time and frequency, as the ear groups them."""
    n = min(len(a), len(b), int(2.0 * SR)); tot = []
    for w in (512, 2048):
        W = np.hanning(w); idx = np.arange(0, max(1, n - w), w // 2)[:, None] + np.arange(w)[None]
        f = np.fft.rfftfreq(w, 1 / SR); e = np.geomspace(60, 14000, 25)
        S = []
        for x in (a, b):
            P = np.abs(np.fft.rfft(x[idx] * W)) ** 2 / (W ** 2).sum()
            S.append(np.array([P[:, (f >= l) & (f < h)].sum(1) for l, h in zip(e[:-1], e[1:]) if ((f >= l) & (f < h)).any()]))
        top = max(S[0].max(), S[1].max())
        L = [10 * np.log10(s / top + 1e-6) for s in S]
        loud = np.maximum(L[0], L[1]) > -50
        tot.append(np.abs(L[0] - L[1])[loud].mean())
    return float(np.mean(tot))


def render(m, n, seed=1):
    """What the engine will play, for comparison."""
    r = np.random.default_rng(seed)
    y = synth(m["ps"], n, None, m.get("glide", (0, 0.1))); t = np.arange(n) / SR
    from scipy.signal import lfilter
    for b, (A, t1, t2, s, up) in enumerate(m["noise"]):
        w0 = 2 * np.pi * BANDS[b] / SR; al = np.sin(w0) / (2 * Q)
        z = r.standard_normal(n)
        for _ in range(2):
            z = lfilter([al, 0, -al], [1 + al, -2 * np.cos(w0), 1 - al], z)
        y += z * A * ((1 - s) * np.exp(-t / t1) + s * np.exp(-t / t2)) * (1 - np.exp(-t / up) if up else 1)
    return y * (1 - np.exp(-t / max(0.0004, m["rise"] / 3)))
