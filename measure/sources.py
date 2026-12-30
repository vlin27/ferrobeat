"""Where each instrument is measured, and how to read those libraries.

Nothing here ships with the app: the recordings are only analysed, and the app gets the numbers.
Each entry: name -> (repository folder, SFZ file or folder pattern, options).
"""
import os, re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

LIB = os.environ.get("LIB", "/home/user/lib")
V, O, F = "sg_VCSL", "sg_VSCO-2-CE", "sfzinstruments_"
Z = "Chordophones/Zithers/"; C = "Chordophones/Composite Chordophones/"
I = "Idiophones/Struck Idiophones/"; M = "Membranophones/Struck Membranophones/"
A = "Aerophones/"; EB = A + "Edge-blown Aerophones/"
FP = "freepats_"

# Struck and plucked: every (n)th key is measured, loud and soft.
STRUCK = {
    "grand": (V, Z + "Grand Piano, Steinway B.sfz", {}),
    "grand2": (V, Z + "Grand Piano, Kawai.sfz", {}),
    "upright": (V, Z + "Upright Piano, Yamaha.sfz", {}),
    "cp80": (F + "GregSullivan.E-Pianos", "CP80/CP80.sfz", {}),
    "wurli": (F + "GregSullivan.E-Pianos", "Wurlitzer EP200/Wurlitzer EP200.sfz", {}),
    "pianet": (F + "GregSullivan.E-Pianos", "Pianet T/Pianet T.sfz", {}),
    "rhodes": (F + "jlearman.jRhodes3c", "jRhodes3c-looped-flac-sfz/_jRhodes-mono-looped.sfz", {}),
    "harpsichord": (V, Z + "Harpsichord, French.sfz", {}),
    "lute_stop": (V, Z + "Harpsichord, English - Lute.sfz", {}),
    "nylon": (FP + "spanish-classical-guitar", "*.sfz", {}),
    "steel": (F + "Discord-SFZ-GM-Bank", "Discord GM/Melodic/026-Acoustic Guitar (steel).sfz", {}),
    "eguitar": (FP + "electric-guitar-FSBS-clean", "*small*.sfz", {}),
    "jazz": (FP + "electric-guitar-FSBS-jazz", "*small*.sfz", {}),
    "ukulele": (FP + "ukulele1", "*.sfz", {}),
    "banjo": (F + "ganjo", "ganjo.sfz", {}),
    "bass": (FP + "electric-bass-YR", "Finger*.sfz", {}),
    "pick_bass": (FP + "electric-bass-YR", "Picked*.sfz", {}),
    "upright_bass": (O, "ContrabassPizz.sfz", {}),
    "harp": (V, C + "Concert Harp.sfz", {}),
    "folk_harp": (V, C + "Folk Harp.sfz", {}),
    "strumstick": (V, C + "Strumstick.sfz", {}),
    "zither": (V, Z + "Dan Tranh - Normal.sfz", {}),
    "sitar": (F + "Discord-SFZ-GM-Bank", "Discord GM/Melodic/105-Sitar/Sitar.sfz", {}),
    "kalimba": (V, "Idiophones/Plucked Idiophones/Kalimba, Kenya.sfz", {}),
    "mbira": (V, "Idiophones/Plucked Idiophones/Mbira dzaVadzimu*.sfz", {}),
    "marimba": (V, I + "Marimba.sfz", {}),
    "vibes": (V, I + "Vibraphone - Soft Mallets.sfz", {}),
    "vibes_hard": (V, I + "Vibraphone - Hard Mallets.sfz", {}),
    "xylophone": (V, I + "Xylophone - Medium Mallets.sfz", {}),
    "glock": (V, I + "Glockenspiel.sfz", {}),
    "bells": (V, I + "Tubular Bells 1.sfz", {}),
    "balafon": (V, I + "Balafon - Traditional Mallet.sfz", {}),
    "chimes": (V, I + "Hand Chimes.sfz", {}),
    "pan": (F + "jlearman.SteelDrum", "jSteelDrum-noxfade.sfz", {}),
    "hang": (FP + "hang-D-minor", "*.sfz", {}),
    "timpani": (V, M + "Timpani 1 - Hit.sfz", {}),
    "pizz_violins": (O, "ViolinEnsPizz.sfz", {}),
    "pizz_violas": (O, "ViolaEnsPizz.sfz", {}),
    "pizz_cellos": (O, "CelloEnsPizz.sfz", {}),
    "spic_violins": (O, "ViolinEnsSpic.sfz", {}),
    "spic_violas": (O, "ViolaEnsSpic.sfz", {}),
    "spic_cellos": (O, "CelloEnsSpic.sfz", {}),
}
# Single drums: a pattern for all recordings of one kind of hit. The loudest and a soft one are used.
VD, MK, WP = F + "virtuosity_drums", FP + "muldjordkit", FP + "world-percussion"
DRUM = {
    "jazz_kick": (VD, "Samples/mid/kick/mid_kick_snoff_.*"), "jazz_snare": (VD, "Samples/mid/snare/mid_snare_center_.*"),
    "rimshot": (VD, "Samples/mid/snare/mid_snare_rimshot_.*"), "cross_stick": (VD, "Samples/mid/snare/mid_snare_crossstick_.*"),
    "jazz_tom_low": (VD, "Samples/mid/ltom/mid_ltom_center_.*"), "jazz_tom_high": (VD, "Samples/mid/htom/mid_htom_center_.*"),
    "jazz_crash": (VD, "Samples/oh/crash/oh_crash_crash_.*"), "jazz_ride": (VD, "Samples/oh/ride/oh_ride_ride_.*"),
    "ride_bell": (VD, "Samples/oh/ride/oh_ride_bell_.*"), "jazz_hat": (VD, "Samples/oh/hh/oh_hh_closed_.*"),
    "jazz_hat_open": (VD, "Samples/oh/hh/oh_hh_open_.*"), "jazz_hat_pedal": (VD, "Samples/oh/hh/oh_hh_pedal_.*"),
    "rock_kick": (MK, "samples/KdrumL/.*"), "rock_snare": (MK, "samples/Snare1/.*"), "rock_hat": (MK, "samples/HihatClosed/.*"),
    "rock_hat_open": (MK, "samples/HihatOpen/.*"), "rock_crash": (MK, "samples/CrashL/.*"), "rock_ride": (MK, "samples/RideR/.*"),
    "china": (MK, "samples/China/.*"), "rock_tom_1": (MK, "samples/Tom1/.*"), "rock_tom_2": (MK, "samples/Tom2/.*"),
    "rock_tom_3": (MK, "samples/Tom3/.*"), "rock_tom_4": (MK, "samples/Tom4/.*"),
    "castanets": (WP, "samples/Castanets/.*"), "maracas": (WP, "samples/Maracas/.*"), "egg_shaker": (WP, "samples/EggShaker/fast.*"),
    "darbuka_doum": (WP, "samples/Darbuka/doom.*"), "darbuka_tek": (WP, "samples/Darbuka/tak.*"),
    "conga_muted": (WP, "samples/MutedConga/v.*"),
}
VP = {
    "bass_drum": M + "Bass Drum 1/BDrumNew_hit_", "field_snare": M + "Snare Drum, Modern 1/Snare2_HitSN_",
    "conga": M + "Conga/Conga_HitN_", "tumba": M + "Conga/Tumba_HitN_", "bongo_high": M + "Bongos/BongoH_Hit1_",
    "bongo_low": M + "Bongos/BongoL_Hit1_", "frame_drum": M + "Frame Drum/HDrumL_Hit_", "tom_mallet": M + "Tom 2/Mallet/TomL_HitM_",
    "cajon": I + "Cajon/Cajon_hit1_", "cajon_slap": I + "Cajon/Cajon_hit3_", "claps": I + "Claps/Clap_", "solo_clap": I + "Claps/SoloClap_",
    "claves": I + "Claves/Claves1_Hit_", "cowbell": I + "Cowbells/Cowbell1_Hit_", "agogo_high": I + "Agogo Bells/Agogo_High_",
    "agogo_low": I + "Agogo Bells/Agogo_Low_", "guiro": I + "Guiro/Guiro_Med", "shaker": I + "Shaker, Small/Mid_ShakerDouble_",
    "cabasa": I + "Cabasa/Cabasa1_Rub_", "woodblock": I + "Woodblock/wood_click_", "vibraslap": I + "Vibraslap/Legacy/",
    "sleigh_bells": I + "Sleigh Bells/Sleighbells_Hit", "gong": I + "Gong 1/gong_(f|mf|p)",
    "triangle": I + "Triangles/Triangle6_Hit_", "tambourine": I + "Tambourine 1/Tamb1_Hit_",
    "sus_cymbal": I + "Suspended Cymbal 1/susCymb1_hit_stick", "clash": I + "Clash Cymbals 1/cymbal_crash1_[mfp]",
    "finger_cymbals": I + "Finger Cymbals/", "bell_tree": I + "Bell Tree/Stroke/", "anvil": I + "Anvil/Anvil_Hit1_",
    "slit_drum": I + "Slit Drum/LogDrumLo_", "ocean_drum": "Membranophones/Other Membranophones/Ocean Drum/",
}
for k, v in VP.items():
    DRUM[k] = (V, "^" + v + r"[^/]*$")


def drum_files(name, most=7):
    d, pat = DRUM[name]
    fs = sorted(f for f in tree(d) if re.search(pat, f) and f.lower().endswith(("wav", "flac")))
    step = max(1, len(fs) / most)
    return [f"{LIB}/{d}/{fs[int(i * step)]}" for i in range(min(most, len(fs)))]


# Held notes.
HELD = {
    "violin": (O, "SViolinVib.sfz", {}), "violins": (O, "ViolinEnsSusVib.sfz", {}), "violas": (O, "ViolaEnsSusVib.sfz", {}),
    "cellos": (O, "CelloEnsSusVib.sfz", {}), "basses": (O, "ContrabassSusVB.sfz", {}),
    "erhu": (F + "aliexpress-erhu", "Programs/02-erhu_long.sfz", {}),
    "trumpet": (O, "TrumpetSus.sfz", {}), "trumpet_mute": (O, "TrumpetStraightMuteSus.sfz", {}),
    "trumpet_harmon": (O, "TrumpetHarmonMuteSus.sfz", {}), "trombone": (O, "TromboneSus.sfz", {}),
    "horn": (O, "FHornSus.sfz", {}), "horn_mute": (O, "FHornMute.sfz", {}), "tuba": (O, "TubaSus.sfz", {}),
    "flute": (O, "FluteSusNV.sfz", {}), "piccolo": (O, "PiccoloSus.sfz", {}), "oboe": (O, "OboeSusNV.sfz", {}),
    "clarinet": (O, "ClarinetSus.sfz", {}), "bassoon": (O, "BassoonSus.sfz", {}),
    "tenor_sax": (V, A + "Reed Aerophones/Tenor Saxophone - Non-Vibrato.sfz", {}),
    "soprano_sax": (V, A + "Reed Aerophones/Saxello - Non-Vibrato.sfz", {}),
    "alto_sax": (F + "karoryfer.weresax", "Programs/alto_map_forte_condenser.sfz", {}),
    "bari_sax": (F + "karoryfer.bear-sax", "Programs/2-solo-poly.sfz", {"names": r"Samples/([a-g]b?\d)_vl4_rr1\."}),
    "recorder": (V, EB + "Baroque Alto Recorder - Sustain.sfz", {}), "ocarina": (V, EB + "Ocarina, Typical - Sus.sfz", {}),
    "harmonica": (V, A + "Free Aerophones/Harmonica-Hohner-Super64 - Normal.sfz", {}),
    "accordion": (FP + "button-accordion-HN", "*.sfz", {}), "bagpipe": (FP + "bagpipe", "*small*.sfz", {}),
    "organ_full": (V, EB + "Pipe Organ - Loud.sfz", {}), "organ_soft": (V, EB + "Pipe Organ - Quiet.sfz", {}),
    "organ_small": (V, EB + "Renaissance Organ - Full.sfz", {}),
    "shehnai": (F + "Discord-SFZ-GM-Bank", "Discord GM/Melodic/112-Shanai/Shanai.sfz", {}),
}

NAMES = {"c": 0, "d": 2, "e": 4, "f": 5, "g": 7, "a": 9, "b": 11}


def key(v):
    v = str(v).strip().lower()
    if re.fullmatch(r"-?\d+(\.\d+)?", v):
        return int(float(v))
    m = re.fullmatch(r"([a-g])([#b]?)(-?\d)", v)
    return NAMES[m[1]] + {"#": 1, "b": -1, "": 0}[m[2]] + 12 * (int(m[3]) + 1)


def expand(root, path, defs):
    out = []
    for line in open(path, encoding="utf-8", errors="replace"):
        line = re.sub(r"//.*", "", line)
        line = re.sub(r"/\*.*?\*/", "", line)
        m = re.match(r"\s*#define\s+(\$\w+)\s+(\S*)", line)
        if m:
            defs[m[1]] = m[2]
            continue
        for k in sorted(defs, key=len, reverse=True):
            line = line.replace(k, defs[k])
        m = re.match(r'\s*#include\s+"([^"]+)"', line)
        if m:
            p = os.path.join(root, m[1].replace("\\", "/"))
            if os.path.exists(p):
                out += expand(root, p, defs)
            continue
        out.append(line)
    return out


def regions(sfz):
    root = os.path.dirname(sfz)
    text = "\n".join(expand(root, sfz, {}))
    level = {"global": {}, "master": {}, "group": {}, "control": {}}
    out = []
    for m in re.finditer(r"<(\w+)>([^<]*)", text):
        head, body = m[1], m[2]
        ops = dict((k.lower(), v.strip()) for k, v in re.findall(r"([A-Za-z_]\w*)=(.*?)(?=\s+[A-Za-z_]\w*=|\s*\n|\s*$)", body))
        if head == "region":
            r = {**level["global"], **level["master"], **level["group"], **ops}
            if "sample" not in r or r["sample"].startswith("*"):
                continue
            d = level["control"].get("default_path", "")
            r["file"] = os.path.normpath(os.path.join(root, (d + r["sample"]).replace("\\", "/")))
            if "key" in r:
                for k in ("lokey", "hikey", "pitch_keycenter"):
                    r.setdefault(k, r["key"])
            r["root"] = key(r.get("pitch_keycenter", 60)) 
            r["lo"], r["hi"] = int(r.get("lovel", 0)), int(r.get("hivel", 127))
            out.append(r)
        elif head in level:
            level[head] = ops if head != "control" else {**level["control"], **ops}
            for k in {"global": ["master", "group"], "master": ["group"]}.get(head, []):
                level[k] = {}
    return out


def pick(entry, gap=5):
    """Chooses keys about `gap` semitones apart, each with its loudest and a soft recording."""
    import glob
    d, pat, opts = entry
    if "names" in opts:                    # the file names say the note
        fs = {key(m[1]): m[0] for m in (re.search(".*" + opts["names"] + ".*", f) for f in tree(d)) if m}
        ks = sorted(fs); ks = [k for i, k in enumerate(ks) if i % gap == 0]
        return [(k, {"file": f"{LIB}/{d}/{fs[k]}"}, {"file": f"{LIB}/{d}/{fs[k].replace('_vl4_', '_vl3_')}"}) for k in ks]
    hits = sorted(glob.glob(glob.escape(os.path.join(LIB, d)) + "/" + pat))
    if not hits:
        raise SystemExit(f"no {pat}")
    rs = [r for r in regions(hits[0]) if r.get("trigger", "attack") in ("attack", "first") and int(r.get("seq_position", 1)) == 1
          and float(r.get("lorand", 0)) == 0]
    rs = [r for r in rs if not (r.get("sw_last") and r["sw_last"] != r.get("sw_default", r["sw_last"]))]
    keys = sorted({r["root"] for r in rs})
    use, last = [], -99
    for k in keys:
        if k - last >= gap or k == keys[-1]:
            use.append(k); last = k
    out = []
    for k in use:
        v = sorted((r for r in rs if r["root"] == k), key=lambda r: r["hi"])
        loud = v[-1]
        soft = [r for r in v if r["hi"] < 90 and r["file"] != loud["file"]]
        out.append((k, loud, soft[len(soft) // 2] if soft else None))
    return out


def tree(d):
    return subprocess.run(["git", "-C", f"{LIB}/{d}", "-c", "core.quotepath=off", "ls-tree", "-r", "--name-only", "HEAD"],
                          capture_output=True, text=True).stdout.splitlines()


def fetch(d, files):
    have = {f.lower(): f for f in tree(d)}
    want = []
    for f in files:
        r = os.path.relpath(f, f"{LIB}/{d}")
        g = have.get(r.lower())
        if g is None:
            print("missing", d, r)
        elif not os.path.exists(f"{LIB}/{d}/{g}"):
            want.append(g)
        if g and g != r and not os.path.exists(f):
            os.makedirs(os.path.dirname(f), exist_ok=True); os.symlink(f"{LIB}/{d}/{g}", f)
    for i in range(0, len(want), 60):
        subprocess.run(["git", "-C", f"{LIB}/{d}", "checkout", "HEAD", "--pathspec-from-file=-", "--pathspec-file-nul"],
                       input="\0".join(":(literal)" + w for w in want[i:i + 60]), text=True, capture_output=True, timeout=280)
    print(d, len(want), "fetched", flush=True)


if __name__ == "__main__":
    need = {}
    for n, e in {**STRUCK, **HELD}.items():
        try:
            p = pick(e)
        except Exception as x:
            print("FAIL", n, x); continue
        print(f"{n:15} keys {[k for k, _, _ in p]} soft {sum(s is not None for _, _, s in p)}")
        need.setdefault(e[0], []).extend(r["file"] for k in p for r in k[1:] if r)
    for n in DRUM:
        fs = drum_files(n)
        if not fs:
            print("FAIL", n)
        need.setdefault(DRUM[n][0], []).extend(fs)
    if "--get" in sys.argv:
        with ThreadPoolExecutor(5) as ex:
            list(ex.map(lambda x: fetch(*x), need.items()))
