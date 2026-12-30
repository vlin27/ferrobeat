"""Plays notes on the app and says how far they are from the real ones: average difference in dB over time and frequency.

    python3 compare.py ../target/release/ferrobeat [names]
"""
import subprocess, sys, tempfile, os, numpy as np, soundfile as sf
from multiprocessing import Pool
import sources as S, struck as K

APP = sys.argv[1]


def ours(name, key, vel, held, total):
    with tempfile.TemporaryDirectory() as d:
        subprocess.run([APP, "--sound", name, str(key), str(vel), f"{held:.3f}", f"{total:.3f}", d + "/a.wav"], check=True)
        return sf.read(d + "/a.wav")[0].mean(1)


def one(j):
    n, k, path = j
    held = n in S.HELD
    try:
        x = K.load(path, 3.0, 3.2 if k else 2.3)
    except Exception as e:
        return n, k, None, 0, 0
    y = ours(n, k or 60, 1.0, len(x) / 48000 + (1 if not held else 0), len(x) / 48000)
    if held:                       # the steady part only: players never start a note the same way twice
        a = int(min(0.4 * 48000, len(x) * 0.25)); b = max(a + 4096, len(x) - 9600)
        d = min(steady(x[a:b], z[a:b]) for z in [y] + [ours(n, k + up, 1.0, len(x) / 48000, len(x) / 48000) for up in (12, 24)])   # some files are named octaves low
    else:
        x, y = [v / (K.loudness(v) + 1e-9) for v in (x, y)]
        d = K.distance(x, y)
    return n, k, d, np.abs(y).max(), K.loudness(y)


def steady(a, b):
    f = np.fft.rfftfreq(4096, 1 / 48000); e = np.geomspace(60, 14000, 25); L = []
    for x in (a, b):
        W = np.hanning(4096); P = np.mean([np.abs(np.fft.rfft(x[i:i + 4096] * W)) ** 2 for i in range(0, len(x) - 4095, 2048)], 0)
        s = np.array([P[(f >= l) & (f < h)].sum() for l, h in zip(e[:-1], e[1:])]); L.append(10 * np.log10(s / s.sum() + 1e-6))
    use = np.maximum(*L) > -50
    return np.abs(L[0] - L[1])[use].mean()


if __name__ == "__main__":
    want = sys.argv[2:]; js = []
    for n, e in {**S.STRUCK, **S.HELD}.items():
        if not want or n in want:
            p = S.pick(e); js += [(n, k, l["file"]) for k, l, _ in p[::max(1, len(p) // 4)]]
    for n in S.DRUM:
        if not want or n in want:
            js.append((n, 0, max(S.drum_files(n), key=lambda f: np.abs(K.load(f, 1)).max())))
    got = {}
    with Pool(4) as p:
        for n, k, d, *_ in p.imap(one, js):
            if d is not None:
                got.setdefault(n, []).append((k, d))
    for n, v in sorted(got.items(), key=lambda t: np.mean([d for _, d in t[1]])):
        print(f"{n:15} {np.mean([d for _, d in v]):5.1f} dB   " + "  ".join(f"{k}:{d:.1f}" for k, d in v))
