"""Makes every acoustic sound about equally loud: plays each and writes src/levels.txt, which the app reads at build time.

    python3 level.py ../target/release/ferrobeat
"""
import subprocess, sys, tempfile, numpy as np, soundfile as sf
from multiprocessing import Pool
import struck as K

APP = sys.argv[1]
DRUMS = ("Real drums", "Percussion")


def play(name, key, vel, held, total):
    with tempfile.TemporaryDirectory() as d:
        subprocess.run([APP, "--sound", name, str(key), str(vel), str(held), str(total), d + "/a.wav"], check=True)
        return sf.read(d + "/a.wav")[0]


def weigh(x):
    """The loudest 0.4 seconds, weighed as the ear does, and the peak."""
    m = np.concatenate([x.mean(1), np.zeros(19200)]); best = 0
    f = np.fft.rfftfreq(19200, 1 / 48000) + 1e-9; q = f * f
    a = 12194 ** 2 * q * q / ((q + 424.4) * np.sqrt((q + 11599.3) * (q + 544496.4)) * (q + 12194 ** 2)) * 1.2589
    for i in range(0, max(1, len(x) - 9600), 4800):
        best = max(best, ((np.abs(np.fft.rfft(m[i:i + 19200])) ** 2 * a ** 1.4).sum()))
    return np.sqrt(best * 2) / 19200, np.abs(x).max()


def one(p):
    name, group, lo, hi = p; lo, hi = int(lo), int(hi)
    keys = [60] if hi == 0 else [round(lo + (hi - lo) * t) for t in (0.25, 0.45, 0.65)]
    v = [weigh(play(name, k, 0.8, 1.5, 4 if "swell" in name.lower() or "drone" in name.lower() else 2)) for k in keys]
    return name, group, np.median([a for a, _ in v]), max(b for _, b in v)


if __name__ == "__main__":
    names = [l.split("\t") for l in subprocess.run([APP, "--sound"], capture_output=True, text=True).stdout.splitlines()]
    synth = [n for n in names if n[1].startswith(("Synth", "Drum mach", "Effects"))]
    old = dict(l.rsplit("\t", 1) for l in open("../src/levels.txt").read().splitlines() if "\t" in l)
    with Pool(4) as p:
        got = p.map(one, [n for n in names if n not in synth], 4)
    out = []
    for n, g, loud, peak in got:
        k = float(old.get(n, 1)) * (min(0.6 / peak, 0.1 / loud) if g in DRUMS else min(0.055 / loud, 0.6 / peak))
        out.append(f"{n}\t{np.clip(k, 0.02, 30):.2f}")
        print(f"{n:24} {g:26} loud {loud:.4f} peak {peak:.3f}")
    open("../src/levels.txt", "w").write("\n".join(out) + "\n")
