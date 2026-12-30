"""Packs the measurements into the two small files the app is built with: src/struck.bin and src/held.bin."""
import pickle, struct, sys, numpy as np
import sources as S, struck as K

u8 = lambda v: int(np.clip(np.round(v), 0, 255))
time = lambda t: u8(np.log(max(t, 0.001) / 0.001) / np.log(1.0385))          # 1 ms to 15 s in 255 steps
fall = lambda a: u8(-20 * np.log10(max(a, 1e-9)) * 2.5)                       # 0 to -102 dB
signed = lambda d: int(np.clip(np.round(d * 2.5), -127, 127))
name = lambda n: struct.pack("B", len(n)) + n.encode()


# Whole sections: each part of the keyboard gets the instrument that plays there.
MIXED = {"strings_short": [("spic_cellos", 0, 54), ("spic_violas", 55, 66), ("spic_violins", 67, 127)],
         "strings_pizz": [("pizz_cellos", 0, 54), ("pizz_violas", 55, 66), ("pizz_violins", 67, 127)],
         "strings": [("basses", 0, 37), ("cellos", 38, 54), ("violas", 55, 66), ("violins", 67, 127)],
         "brass": [("tuba", 0, 40), ("trombone", 41, 59), ("horn", 60, 63), ("trumpet", 64, 127)],
         "woodwinds": [("bassoon", 0, 54), ("clarinet", 55, 68), ("oboe", 69, 77), ("flute", 78, 127)]}


def join(data):
    for n, parts in MIXED.items():
        if all(p in data for p, _, _ in parts):
            data[n] = {k: m for p, a, b in parts for k, m in data[p].items() if a <= k <= b}
    return data


def struck():
    data = join(pickle.load(open("/tmp/struck.pickle", "rb"))); out = struct.pack("<H", len(data)); worst = []
    for n in [*S.STRUCK, *S.DRUM, *(m for m in MIXED if m in data)]:
        if n not in data:
            print("missing", n); out = struct.pack("<H", struct.unpack("<H", out[:2])[0]) + out[2:]; continue
        notes = data[n]; keys = sorted(notes)
        good = [k for k in keys if not (notes[k]["diff"] > 12 and len(keys) > 3)]
        out += name(n) + struct.pack("B", len(good)); worst.append((np.mean([notes[k]["diff"] for k in good]), n))
        for k in good:
            m = notes[k]; f0 = m["f0"]; gain = m["level"] ** -0.7 * 0.012 ** 0.7
            ps = sorted(m["ps"], key=lambda p: p[0]); order = {p[0]: i for i, p in enumerate(m["ps"])}
            loud = np.array([p[1] for p in ps]); f = np.array([p[0] for p in ps])
            if "soft_ps" in m and len(ps):
                soft = np.array([m["soft_ps"][order[p[0]]] for p in ps]); d = 20 * np.log10((soft + 1e-7) / (loud + 1e-7))
                mean = np.sum(d * loud) / loud.sum(); d = np.clip(d - mean, -36, 12)
                dn = 20 * np.log10(np.array(m["soft_noise"]) + 1e-6) - mean
            else:
                d = -7 * np.log2(1 + f / 1200); d = d - (np.sum(d * loud) / loud.sum() if len(ps) else 0)
                dn = -7 * np.log2(1 + K.BANDS / 1200)
            g, tau = m.get("glide", (0, 0.1))
            out += struct.pack("<BffBBB", k, gain, m["rise"], u8(g * 200), time(tau), len(ps))
            for p, s in zip(ps, d):
                r = p[0] / f0 if k else p[0]
                out += struct.pack("<fBBBBbb", r, fall(p[1]), time(p[2]), time(p[3]), u8(p[4] * 255), signed(s), int(np.clip(p[5] / np.pi * 127, -127, 127)))
            for (a, t1, t2, s, up), q in zip(m["noise"], dn):
                out += struct.pack("<BBBBBb", fall(a / 40), time(t1), time(t2), u8(s * 255), time(up) if up else 0, signed(np.clip(q, -36, 12)))
    open("../src/struck.bin", "wb").write(out); print("struck.bin", len(out)); print(" ".join(f"{n}:{d:.1f}" for d, n in sorted(worst)))


def held():
    data = join(pickle.load(open("/tmp/held.pickle", "rb"))); names = [n for n in [*S.HELD, *MIXED] if n in data]; out = struct.pack("<H", len(names))
    for n in names:
        notes = data[n]; keys = sorted(notes); out += name(n) + struct.pack("B", len(keys))
        for k in keys:
            layers = [notes[k]["loud"]] + ([notes[k]["soft"]] if "soft" in notes[k] else [])
            out += struct.pack("BB", k, len(layers)); st = notes[k]["loud"]["starts"]
            out += struct.pack("BBB", *[time(t) for t in st])
            for o in layers:
                h = np.sqrt(o["h"] * 2); top = h.max()          # heights of the sine waves
                out += bytes(fall(v / top) for v in h)
                out += bytes(fall(v / top / 40) for v in o["noise"]) + bytes(fall(v / top / 40) for v in o.get("onset", o["noise"]))
    open("../src/held.bin", "wb").write(out); print("held.bin", len(out), len(names))


held() if "held" in sys.argv else None
struck() if "struck" in sys.argv else None
