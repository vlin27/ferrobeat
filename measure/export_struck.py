"""Measures every struck and plucked sound and writes the numbers the app needs: src/struck.bin.

Per note: which overtones there are, how loud each starts, how fast it fades, and the noise around them.
"""
import struct, sys, pickle, numpy as np
from multiprocessing import Pool
import sources as S, struck as K

CACHE = "/tmp/struck.pickle"


def jobs():
    for n, e in S.STRUCK.items():
        for k, l, s in S.pick(e):
            if 21 <= k <= 108:
                yield n, k, l["file"], s and s["file"]
    for n in S.DRUM:
        fs = S.drum_files(n)
        yield n, 0, fs[-1], fs[len(fs) // 3] if len(fs) > 2 else None


def one(j):
    n, k, loud, soft = j
    try:
        f0 = 440 * 2 ** ((k - 69) / 12) if k else None
        if n in LOUDEST:
            fs = S.drum_files(n); fs.sort(key=lambda f: np.abs(K.load(f, 1)).max()); loud, soft = fs[-1], fs[len(fs) // 3]
        m = K.measure(loud, soft, f0, 8.0)
        m["diff"] = K.distance(m["x"], K.render(m, len(m["x"])))
        m["secs"] = len(m["x"]) / K.SR
        del m["x"]
        return n, k, m
    except Exception as x:
        return n, k, repr(x)


LOUDEST = set(S.DRUM)

if __name__ == "__main__":
    out = {}
    js = list(jobs()); part = [a for a in sys.argv[1:] if a in S.STRUCK or a in S.DRUM]
    if part:
        out = pickle.load(open(CACHE, "rb")); js = [j for j in js if j[0] in part]
        for p in part:
            out.pop(p, None)
    with Pool(4) as p:
        for n, k, m in p.imap(one, js, 1):
            if isinstance(m, str):
                print("FAIL", n, k, m, flush=True); continue
            out.setdefault(n, {})[k] = m
            print(f"{n:14} {k:3} {m['diff']:5.1f} dB  {1200 * np.log2(m['f0'] / (440 * 2 ** ((k - 69) / 12))) if k else 0:+4.0f} ct  soft {'yes' if 'soft_ps' in m else 'no'} {m['secs']:.1f}s", flush=True)
            pickle.dump(out, open(CACHE, "wb")) if len(out) % 5 == 0 else None
    pickle.dump(out, open(CACHE, "wb"))
