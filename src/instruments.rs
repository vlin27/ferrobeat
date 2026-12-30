//! The acoustic sounds: every family of real instruments, built on the measured ones in `measured`.

use crate::measured::{Body, Breath};
use crate::model::*;
use crate::presets::{Kit, Part, Preset};

fn hit(body: &str, f: impl Fn(&mut Struck)) -> Instrument {
    let mut s = Struck { body: Body::new(body).expect("a measured body"), ..Struck::default() };
    f(&mut s);
    Instrument::Struck(s)
}
fn drum(body: &str, f: impl Fn(&mut Struck)) -> Instrument {
    hit(body, |s| {
        (s.let_ring, s.velocity) = (true, 0.6);
        f(s);
    })
}
fn held(body: &str, f: impl Fn(&mut Held)) -> Instrument {
    let mut s = Held { body: Breath::new(body).expect("a measured body"), ..Held::default() };
    f(&mut s);
    Instrument::Held(s)
}
/// Drawbars, then the rest.
fn organ(bars: [f32; 9], f: impl Fn(&mut Organ)) -> Instrument {
    let [bar_16, bar_5, bar_8, bar_4, bar_2_23, bar_2, bar_1_35, bar_1_13, bar_1] = bars;
    let mut s = Organ { bar_16, bar_5, bar_8, bar_4, bar_2_23, bar_2, bar_1_35, bar_1_13, bar_1, ..Organ::default() };
    f(&mut s);
    Instrument::Organ(s)
}

/// Every sound, family by family.
pub fn all() -> Vec<Preset> {
    let mut v: Vec<Preset> = vec![];
    let plain = |_: &mut Struck| {};
    let mut family = |group: &str, list: Vec<(&str, &str, Option<f32>, Instrument)>| {
        for (name, about, glide, instrument) in list {
            v.push(Preset {
                name: name.into(),
                group: group.into(),
                about: about.into(),
                instrument,
                mono: glide.is_some(),
                glide: glide.unwrap_or(0.0),
            });
        }
    };
    family(
        "Pianos",
        vec![
            ("Grand piano", "A concert grand, for anything", None, hit("grand", |s| s.width = 0.7)),
            (
                "Bright grand",
                "A second grand with a clearer top, for pop and house",
                None,
                hit("grand2", |s| (s.tone, s.width) = (0.58, 0.7)),
            ),
            ("Upright piano", "The piano in the living room", None, hit("upright", plain)),
            (
                "Soft piano",
                "Felt on the strings: close, quiet and warm, for lo-fi and film",
                None,
                hit("upright", |s| {
                    (s.tone, s.damping, s.knock, s.release) = (0.36, 0.14, 1.7, 0.3);
                }),
            ),
            (
                "Dark piano",
                "Long and shadowy, for sad and cinematic songs",
                None,
                hit("grand", |s| {
                    (s.tone, s.ring, s.release, s.width) = (0.3, 1.3, 0.9, 0.8);
                }),
            ),
            (
                "Honky-tonk piano",
                "Out of tune, from a saloon",
                None,
                hit("upright", |s| (s.detune, s.tone) = (22.0, 0.58)),
            ),
            (
                "Electric grand",
                "Eighties stage piano with real strings and pickups",
                None,
                hit("cp80", |s| s.width = 0.6),
            ),
            (
                "Toy piano",
                "Little metal rods in a wooden box",
                None,
                hit("glock", |s| {
                    (s.tune, s.ring, s.knock, s.tone) = (-12.0, 0.3, 2.5, 0.45);
                }),
            ),
        ],
    );
    family(
        "Electric pianos and keys",
        vec![
            ("Electric piano", "Warm tines, for soul, R&B and lo-fi", None, hit("rhodes", |s| s.width = 0.4)),
            (
                "Suitcase piano",
                "Warm tines that swing from left to right",
                None,
                hit("rhodes", |s| {
                    (s.trem_depth, s.trem_rate, s.tone) = (0.6, 4.6, 0.54);
                }),
            ),
            (
                "Reed electric piano",
                "Woody and a little rough, for soul and rock",
                None,
                hit("wurli", |s| (s.drive, s.tone) = (0.12, 0.54)),
            ),
            (
                "Reed piano tremolo",
                "The same with its built-in tremolo",
                None,
                hit("wurli", |s| {
                    (s.drive, s.trem_depth, s.trem_rate) = (0.1, 0.45, 5.6);
                }),
            ),
            ("Pluck electric piano", "Short and soft, for sixties pop", None, hit("pianet", plain)),
            (
                "Clavinet",
                "Funky and percussive",
                None,
                hit("lute_stop", |s| {
                    (s.tone, s.amp, s.drive, s.ring, s.release, s.knock) = (0.62, 0.5, 0.15, 0.8, 0.05, 0.6);
                }),
            ),
            (
                "Wah clavinet",
                "Clavinet through a wah pedal",
                None,
                hit("lute_stop", |s| {
                    (s.tone, s.wah, s.drive, s.ring, s.release, s.knock) = (0.7, 0.85, 0.2, 0.8, 0.05, 0.5);
                }),
            ),
            ("Harpsichord", "Bright plucked strings, baroque", None, hit("harpsichord", |s| s.velocity = 0.2)),
            ("Lute harpsichord", "Harpsichord muted with leather", None, hit("lute_stop", |s| s.velocity = 0.2)),
            (
                "Celesta",
                "Soft little bells played from keys, for wonder and Christmas",
                None,
                hit("glock", |s| {
                    (s.tone, s.knock, s.ring, s.release) = (0.36, 0.5, 0.7, 0.4);
                }),
            ),
        ],
    );
    family(
        "Organs and accordions",
        vec![
            (
                "Organ",
                "Round jazz organ with a ping on each note",
                None,
                organ([8., 8., 8., 0., 0., 0., 0., 0., 0.], |s| {
                    (s.percussion, s.drive) = (0.6, 0.12);
                }),
            ),
            (
                "Gospel organ",
                "Everything out, the speaker spinning fast",
                None,
                organ([8., 8., 8., 8., 6., 6., 5., 5., 8.], |s| {
                    (s.fast, s.drive) = (true, 0.25);
                }),
            ),
            (
                "Rock organ",
                "Growling through an amplifier",
                None,
                organ([8., 8., 8., 6., 0., 0., 0., 0., 4.], |s| {
                    (s.drive, s.tone, s.fast) = (0.6, 0.8, true);
                }),
            ),
            (
                "Ballad organ",
                "Soft and slowly turning, behind a singer",
                None,
                organ([8., 0., 8., 4., 0., 2., 0., 0., 2.], |s| {
                    (s.vibrato, s.tone, s.attack) = (0.35, 0.55, 0.02);
                }),
            ),
            (
                "Reggae organ",
                "Short and hollow, for the bubble",
                None,
                organ([8., 0., 8., 8., 0., 0., 0., 0., 0.], |s| {
                    (s.click, s.tone, s.percussion) = (0.5, 0.6, 0.3);
                }),
            ),
            (
                "Church organ",
                "All the pipes, in a big building",
                None,
                held("organ_full", |s| {
                    (s.vibrato, s.players, s.spread, s.release, s.human) = (0.0, 3.0, 4.0, 0.5, 0.1);
                }),
            ),
            (
                "Soft church organ",
                "Quiet flute pipes",
                None,
                held("organ_soft", |s| {
                    (s.vibrato, s.players, s.spread, s.release, s.human) = (0.0, 2.0, 3.0, 0.4, 0.1);
                }),
            ),
            (
                "Chamber organ",
                "A small, bright pipe organ",
                None,
                held("organ_small", |s| {
                    (s.vibrato, s.release, s.human, s.chiff) = (0.0, 0.18, 0.1, 1.6);
                }),
            ),
            (
                "Accordion",
                "Two reeds slightly apart, for folk and tango",
                None,
                held("accordion", |s| {
                    (s.vibrato, s.players, s.spread, s.width, s.release) = (0.0, 2.0, 9.0, 0.3, 0.1);
                }),
            ),
            (
                "French accordion",
                "Three reeds far apart, for musette",
                None,
                held("accordion", |s| {
                    (s.vibrato, s.players, s.spread, s.width, s.release) = (0.0, 3.0, 20.0, 0.4, 0.1);
                }),
            ),
            (
                "Harmonium",
                "Reeds blown by a hand bellows, for Indian music and hymns",
                None,
                held("accordion", |s| {
                    (s.vibrato, s.octave, s.tone, s.attack, s.release) = (0.0, 0.5, 0.42, 2.0, 0.25);
                }),
            ),
            ("Harmonica", "Clean mouth organ", None, held("harmonica", |s| (s.vibrato, s.scoop) = (14.0, 0.3))),
            (
                "Blues harp",
                "Harmonica cupped to an amplifier",
                None,
                held("harmonica", |s| {
                    (s.vibrato, s.scoop, s.drive, s.tone, s.growl) = (26.0, 1.0, 0.45, 0.45, 0.12);
                }),
            ),
        ],
    );
    family(
        "Mallets and bells",
        vec![
            ("Marimba", "Warm wooden bars", None, hit("marimba", |s| s.release = 1.2)),
            (
                "Vibraphone",
                "Soft metal bars with slow fans",
                None,
                hit("vibes", |s| {
                    (s.trem_depth, s.trem_rate, s.release) = (0.35, 4.2, 0.5);
                }),
            ),
            ("Hard vibraphone", "The same with hard sticks, for solos", None, hit("vibes_hard", |s| s.release = 0.4)),
            (
                "Bowed vibraphone",
                "Glassy notes that fade in",
                None,
                hit("vibes", |s| {
                    (s.attack, s.ring, s.knock, s.release, s.detune) = (0.7, 2.5, 0.0, 1.5, 3.0);
                }),
            ),
            ("Xylophone", "Short, hard and bright", None, hit("xylophone", |s| s.release = 0.8)),
            ("Glockenspiel", "High steel bars", None, hit("glock", |s| s.release = 2.5)),
            (
                "Music box",
                "Small, bright and sweet",
                None,
                hit("mbira", |s| {
                    (s.tune, s.knock, s.ring, s.release, s.tone) = (12.0, 0.4, 1.6, 2.0, 0.55);
                }),
            ),
            ("Tubular bells", "Church bells for the stage", None, hit("bells", |s| s.release = 3.0)),
            ("Handbells", "Clear, round chimes", None, hit("chimes", |s| s.release = 1.5)),
            ("Kalimba", "Thumb piano from Kenya", None, hit("kalimba", |s| s.release = 1.5)),
            ("Mbira", "Buzzing thumb piano from Zimbabwe", None, hit("mbira", |s| s.release = 1.5)),
            ("Balafon", "West African wooden bars over gourds", None, hit("balafon", |s| s.release = 1.0)),
            ("Steel drum", "Caribbean pan", None, hit("pan", |s| s.release = 0.8)),
            ("Hang drum", "Soft steel tuned by hand, for calm songs", None, hit("hang", |s| s.release = 2.0)),
            (
                "Gamelan metallophone",
                "Indonesian bronze bars, tuned in shimmering pairs",
                None,
                hit("glock", |s| {
                    (s.tune, s.stretch, s.detune, s.ring, s.release) = (-12.0, 0.08, 16.0, 0.8, 1.5);
                }),
            ),
            (
                "Gamelan gong",
                "Deep bronze gong that beats slowly",
                None,
                hit("vibes_hard", |s| {
                    (s.tune, s.stretch, s.detune, s.ring, s.release, s.tone) = (-12.0, 0.13, 9.0, 1.8, 4.0, 0.42);
                }),
            ),
            (
                "Singing bowl",
                "Endless calm ringing",
                None,
                hit("chimes", |s| {
                    (s.tune, s.stretch, s.detune, s.ring, s.release, s.attack, s.knock) =
                        (-12.0, 0.1, 4.0, 4.0, 6.0, 0.05, 0.3);
                }),
            ),
            ("Timpani", "Tuned kettle drums of the orchestra", None, hit("timpani", |s| s.release = 1.8)),
            (
                "Timpani roll",
                "Hold a note for a roll",
                None,
                hit("timpani", |s| (s.roll, s.release, s.knock) = (15.0, 1.5, 0.7)),
            ),
        ],
    );
    family(
        "Guitars and harps",
        vec![
            ("Nylon guitar", "Soft classical guitar", None, hit("nylon", plain)),
            ("Steel guitar", "Bright acoustic guitar", None, hit("steel", plain)),
            (
                "12-string guitar",
                "Every string doubled, wide and shiny",
                None,
                hit("steel", |s| {
                    (s.octave, s.detune, s.width) = (0.55, 7.0, 0.8);
                }),
            ),
            ("Clean electric guitar", "Straight into a clean amplifier", None, hit("eguitar", |s| s.amp = 0.5)),
            ("Jazz guitar", "Round and dark", None, hit("jazz", |s| (s.amp, s.tone) = (0.4, 0.46))),
            (
                "Crunch guitar",
                "An amplifier just breaking up",
                None,
                hit("eguitar", |s| (s.drive, s.amp, s.ring) = (0.4, 1.0, 1.4)),
            ),
            (
                "Distorted guitar",
                "Wall of sound for rock and metal. Play fifths",
                None,
                hit("eguitar", |s| {
                    (s.drive, s.amp, s.ring, s.release, s.tone) = (0.9, 1.0, 2.2, 0.08, 0.56);
                }),
            ),
            (
                "Chugging guitar",
                "Distorted and muted with the palm",
                None,
                hit("eguitar", |s| {
                    (s.drive, s.amp, s.damping, s.release) = (0.85, 1.0, 0.42, 0.04);
                }),
            ),
            (
                "Lead guitar",
                "Singing distorted solo, one note at a time",
                Some(0.03),
                hit("eguitar", |s| {
                    (s.drive, s.amp, s.ring, s.vibrato, s.tone) = (0.75, 0.9, 3.0, 16.0, 0.52);
                }),
            ),
            (
                "Muted guitar",
                "Tight plucks for funk, trap and pop",
                None,
                hit("eguitar", |s| {
                    (s.damping, s.release, s.amp) = (0.5, 0.04, 0.4);
                }),
            ),
            ("Wah guitar", "Seventies funk", None, hit("eguitar", |s| (s.wah, s.drive, s.release) = (0.85, 0.2, 0.05))),
            (
                "Slide guitar",
                "Slides from note to note",
                Some(0.14),
                hit("steel", |s| (s.vibrato, s.ring, s.amp) = (22.0, 1.5, 0.3)),
            ),
            ("Banjo", "Bluegrass", None, hit("banjo", plain)),
            ("Ukulele", "Small and sunny", None, hit("ukulele", plain)),
            (
                "Mandolin",
                "Pairs of short steel strings",
                None,
                hit("steel", |s| {
                    (s.detune, s.ring, s.tone, s.position) = (8.0, 0.45, 0.58, 0.14);
                }),
            ),
            (
                "Mandolin tremolo",
                "Hold a note and it is picked quickly",
                None,
                hit("steel", |s| {
                    (s.detune, s.ring, s.tone, s.roll, s.position) = (8.0, 0.45, 0.58, 13.0, 0.14);
                }),
            ),
            ("Mountain dulcimer", "Appalachian drone strings", None, hit("strumstick", plain)),
            ("Harp", "Concert harp", None, hit("harp", |s| (s.release, s.width) = (1.6, 0.8))),
            ("Celtic harp", "Smaller and brighter, for folk", None, hit("folk_harp", |s| s.release = 1.2)),
        ],
    );
    family(
        "Bass guitars",
        vec![
            ("Finger bass", "Played electric bass guitar", None, hit("bass", |s| (s.width, s.release) = (0.0, 0.1))),
            (
                "Picked bass",
                "Harder and brighter, for rock",
                None,
                hit("pick_bass", |s| (s.width, s.release) = (0.0, 0.08)),
            ),
            (
                "Slap bass",
                "Snapping strings, for funk",
                None,
                hit("pick_bass", |s| {
                    (s.width, s.release, s.tone, s.knock, s.velocity) = (0.0, 0.06, 0.66, 2.2, 1.0);
                }),
            ),
            (
                "Fretless bass",
                "Singing and sliding",
                Some(0.07),
                hit("bass", |s| {
                    (s.width, s.vibrato, s.attack, s.tone, s.position) = (0.0, 14.0, 0.03, 0.44, 0.22);
                }),
            ),
            (
                "Muted bass",
                "Short and thumpy, for soul and Motown",
                None,
                hit("bass", |s| {
                    (s.width, s.damping, s.release) = (0.0, 0.5, 0.05);
                }),
            ),
            (
                "Distorted bass",
                "Rock bass through a hot amplifier",
                None,
                hit("pick_bass", |s| {
                    (s.width, s.drive, s.amp, s.ring) = (0.0, 0.65, 0.8, 1.4);
                }),
            ),
            (
                "Upright bass",
                "Plucked double bass, for jazz and boom bap",
                None,
                hit("upright_bass", |s| (s.width, s.release) = (0.0, 0.12)),
            ),
        ],
    );
    family(
        "Strings",
        vec![
            ("Strings", "The whole string section over the whole keyboard", None, held("strings", |s| s.players = 9.0)),
            (
                "Slow strings",
                "Fades in and out, for backgrounds",
                None,
                held("strings", |s| {
                    (s.players, s.attack, s.release, s.dynamics, s.tone) = (9.0, 3.5, 0.9, 0.38, 0.45);
                }),
            ),
            (
                "Tremolo strings",
                "Shaking bows, for tension",
                None,
                held("strings", |s| {
                    (s.players, s.tremolo, s.trem_rate, s.vibrato) = (10.0, 0.75, 12.0, 4.0);
                }),
            ),
            (
                "Marcato strings",
                "Strong, marked notes",
                None,
                held("strings", |s| {
                    (s.players, s.accent, s.attack, s.dynamics, s.release) = (9.0, 0.7, 0.35, 0.65, 0.15);
                }),
            ),
            (
                "String swell",
                "Every note grows for three seconds",
                None,
                held("strings", |s| {
                    (s.players, s.swell, s.dynamics, s.release) = (10.0, 3.0, 0.7, 0.6);
                }),
            ),
            (
                "Staccato strings",
                "Short bow strokes",
                None,
                hit("strings_short", |s| (s.let_ring, s.width) = (true, 0.8)),
            ),
            (
                "Pizzicato strings",
                "The section plucked with the finger",
                None,
                hit("strings_pizz", |s| (s.let_ring, s.width) = (true, 0.8)),
            ),
            (
                "String quartet",
                "Four players, close by",
                None,
                held("strings", |s| (s.players, s.spread, s.vibrato, s.width) = (2.0, 6.0, 18.0, 0.5)),
            ),
            ("Violins", "High section", None, held("violins", |s| s.players = 10.0)),
            ("Violas", "Middle section", None, held("violas", |s| s.players = 8.0)),
            ("Cellos", "Low, warm section", None, held("cellos", |s| s.players = 6.0)),
            ("Double basses", "The floor of the orchestra", None, held("basses", |s| s.players = 4.0)),
            ("Violin", "Soloist", Some(0.03), held("violin", |s| (s.vibrato, s.vib_rate) = (24.0, 5.8))),
            (
                "Fiddle",
                "Folk violin, with less vibrato and a slide into notes",
                Some(0.02),
                held("violin", |s| {
                    (s.vibrato, s.scoop, s.attack, s.accent, s.breath) = (6.0, 0.5, 0.5, 0.4, 1.5);
                }),
            ),
            ("Viola", "Soloist", Some(0.03), held("violas", |s| (s.vibrato, s.vib_rate) = (24.0, 5.4))),
            ("Cello", "Soloist", Some(0.04), held("cellos", |s| (s.vibrato, s.vib_rate) = (24.0, 5.2))),
        ],
    );
    family(
        "Brass",
        vec![
            (
                "Brass section",
                "Trumpets, trombones and tuba together",
                None,
                held("brass", |s| {
                    (s.players, s.vibrato, s.spread, s.width) = (6.0, 5.0, 7.0, 0.7);
                }),
            ),
            (
                "Pop horns",
                "Tight stabs for funk, soul and pop",
                None,
                held("brass", |s| {
                    (s.players, s.vibrato, s.attack, s.accent, s.tone, s.release, s.dynamics) =
                        (4.0, 3.0, 0.4, 0.7, 0.58, 0.07, 0.66);
                }),
            ),
            (
                "Soft brass",
                "Warm chorale",
                None,
                held("brass", |s| {
                    (s.players, s.vibrato, s.dynamics, s.attack, s.tone) = (6.0, 4.0, 0.2, 1.8, 0.4);
                }),
            ),
            (
                "Epic brass",
                "Low and huge, for film",
                None,
                held("brass", |s| {
                    (s.players, s.octave, s.dynamics, s.spread, s.accent, s.tone, s.release) =
                        (9.0, 0.7, 0.9, 11.0, 0.3, 0.56, 0.35);
                }),
            ),
            (
                "Brass swell",
                "Every note grows",
                None,
                held("brass", |s| {
                    (s.players, s.swell, s.dynamics, s.vibrato) = (6.0, 2.0, 0.85, 3.0);
                }),
            ),
            ("Trumpet", "Soloist", Some(0.015), held("trumpet", |s| (s.vibrato, s.vib_delay) = (12.0, 0.5))),
            (
                "Muted trumpet",
                "Straight mute: thin and pointed",
                Some(0.015),
                held("trumpet_mute", |s| s.vibrato = 10.0),
            ),
            (
                "Jazz mute trumpet",
                "Harmon mute, close to the microphone",
                Some(0.02),
                held("trumpet_harmon", |s| {
                    (s.vibrato, s.breath, s.scoop) = (14.0, 1.5, 0.2);
                }),
            ),
            (
                "Flugelhorn",
                "Round and mellow",
                Some(0.02),
                held("trumpet", |s| (s.tone, s.dynamics, s.vibrato, s.breath) = (0.3, 0.3, 12.0, 1.4)),
            ),
            ("Trombone", "Soloist that slides", Some(0.05), held("trombone", |s| s.vibrato = 9.0)),
            ("French horn", "Noble and distant", None, held("horn", |s| s.vibrato = 4.0)),
            (
                "French horns",
                "Four of them",
                None,
                held("horn", |s| (s.players, s.vibrato, s.dynamics) = (4.0, 4.0, 0.6)),
            ),
            ("Muted French horn", "Buzzing, far away", None, held("horn_mute", |s| s.vibrato = 4.0)),
            ("Tuba", "Low and round", None, held("tuba", |s| s.vibrato = 4.0)),
        ],
    );
    family(
        "Woodwind",
        vec![
            ("Flute", "Soloist", Some(0.015), held("flute", |s| (s.vibrato, s.breath) = (16.0, 1.3))),
            (
                "Breathy flute",
                "Close and airy, for lo-fi and drill",
                Some(0.03),
                held("flute", |s| {
                    (s.vibrato, s.breath, s.chiff, s.tone, s.scoop) = (14.0, 4.0, 2.5, 0.42, 0.3);
                }),
            ),
            ("Piccolo", "The highest flute", None, held("piccolo", |s| s.vibrato = 12.0)),
            ("Recorder", "Baroque alto recorder", None, held("recorder", |s| (s.vibrato, s.chiff) = (5.0, 1.8))),
            ("Ocarina", "Clay flute, round and simple", None, held("ocarina", |s| s.vibrato = 10.0)),
            ("Oboe", "Nasal and expressive", Some(0.015), held("oboe", |s| s.vibrato = 14.0)),
            (
                "English horn",
                "Darker oboe, for lonely tunes",
                Some(0.02),
                held("oboe", |s| (s.tone, s.vibrato, s.dynamics) = (0.36, 14.0, 0.4)),
            ),
            ("Clarinet", "Hollow and smooth", None, held("clarinet", |s| s.vibrato = 3.0)),
            (
                "Bass clarinet",
                "Clarinet in the cellar",
                None,
                held("clarinet", |s| (s.tune, s.tone, s.vibrato, s.breath) = (-12.0, 0.44, 3.0, 1.3)),
            ),
            ("Bassoon", "Low reed, wise or funny", None, held("bassoon", |s| s.vibrato = 8.0)),
            (
                "Woodwinds",
                "The whole section over the whole keyboard",
                None,
                held("woodwinds", |s| (s.players, s.vibrato, s.spread) = (4.0, 7.0, 6.0)),
            ),
            ("Soprano sax", "Smooth and high", Some(0.02), held("soprano_sax", |s| (s.vibrato, s.scoop) = (16.0, 0.3))),
            (
                "Alto sax",
                "Soloist for pop and jazz",
                Some(0.02),
                held("alto_sax", |s| (s.vibrato, s.scoop) = (18.0, 0.4)),
            ),
            (
                "Tenor sax",
                "Deep and breathy",
                Some(0.02),
                held("tenor_sax", |s| (s.vibrato, s.scoop, s.breath) = (18.0, 0.4, 1.8)),
            ),
            (
                "Baritone sax",
                "Low bark for funk",
                Some(0.01),
                held("bari_sax", |s| (s.vibrato, s.breath, s.attack) = (8.0, 0.6, 2.0)),
            ),
            (
                "Growling sax",
                "Rough rock and roll solo",
                Some(0.02),
                held("tenor_sax", |s| {
                    (s.vibrato, s.scoop, s.growl, s.dynamics, s.drive) = (20.0, 0.8, 0.45, 0.8, 0.2);
                }),
            ),
            (
                "Sax section",
                "Four saxophones in harmony",
                None,
                held("alto_sax", |s| (s.players, s.vibrato, s.scoop) = (4.0, 9.0, 0.2)),
            ),
        ],
    );
    family(
        "Choir and voices",
        vec![
            (
                "Choir ahs",
                "Everybody sings aah",
                None,
                held("choir", |s| {
                    (s.players, s.dynamics, s.vibrato, s.spread, s.release, s.width) =
                        (12.0, 0.75, 22.0, 13.0, 0.45, 0.9);
                }),
            ),
            (
                "Choir oohs",
                "Everybody sings ooh",
                None,
                held("choir", |s| {
                    (s.players, s.dynamics, s.vibrato, s.spread, s.release, s.width, s.level) =
                        (12.0, 0.08, 18.0, 12.0, 0.5, 0.9, 1.8);
                }),
            ),
            (
                "Choir swell",
                "Opens from ooh to aah",
                None,
                held("choir", |s| {
                    (s.players, s.swell, s.dynamics, s.vibrato, s.spread, s.release) =
                        (12.0, 2.5, 0.8, 20.0, 13.0, 0.7);
                }),
            ),
            (
                "Epic choir",
                "Big and marked, for film and trailers",
                None,
                held("choir", |s| {
                    (s.players, s.dynamics, s.octave, s.accent, s.tone, s.spread, s.release) =
                        (12.0, 1.0, 0.7, 0.5, 0.58, 16.0, 0.4);
                }),
            ),
            (
                "Men's choir",
                "Low voices",
                None,
                held("choir_low", |s| {
                    (s.players, s.dynamics, s.vibrato, s.spread, s.release) = (10.0, 0.6, 16.0, 11.0, 0.4);
                }),
            ),
            (
                "Women's choir",
                "High voices",
                None,
                held("choir_high", |s| {
                    (s.players, s.dynamics, s.vibrato, s.spread, s.release) = (10.0, 0.6, 22.0, 11.0, 0.4);
                }),
            ),
            (
                "Boys' choir",
                "Straight and pure",
                None,
                held("choir_high", |s| {
                    (s.players, s.dynamics, s.vibrato, s.spread, s.tone) = (8.0, 0.4, 3.0, 7.0, 0.54);
                }),
            ),
            (
                "Solo soprano",
                "One operatic voice, without words",
                Some(0.05),
                held("choir_high", |s| {
                    (s.dynamics, s.vibrato, s.vib_rate, s.breath) = (0.65, 48.0, 5.7, 1.5);
                }),
            ),
            (
                "Vocal chops",
                "Short sung notes for house and pop",
                None,
                held("choir_high", |s| {
                    (s.dynamics, s.vibrato, s.scoop, s.attack, s.release, s.players, s.accent) =
                        (0.7, 6.0, 1.0, 0.3, 0.08, 2.0, 0.5);
                }),
            ),
        ],
    );
    family(
        "World",
        vec![
            (
                "Sitar",
                "India. Notes bend into place",
                None,
                hit("sitar", |s| (s.bend, s.bend_time, s.release) = (-0.5, 0.09, 0.8)),
            ),
            (
                "Tanpura",
                "India. The endless drone behind a raga",
                None,
                hit("sitar", |s| {
                    (s.ring, s.knock, s.attack, s.release, s.detune, s.tone) = (3.0, 0.2, 0.08, 3.0, 5.0, 0.56);
                }),
            ),
            (
                "Bansuri",
                "India. Bamboo flute",
                Some(0.06),
                held("flute", |s| {
                    (s.breath, s.scoop, s.vibrato, s.vib_rate, s.tone) = (2.4, 0.7, 26.0, 4.8, 0.42);
                }),
            ),
            (
                "Shehnai",
                "India. Loud wedding oboe",
                Some(0.05),
                held("shehnai", |s| (s.vibrato, s.scoop) = (18.0, 0.6)),
            ),
            (
                "Koto",
                "Japan. Sharp, clear strings",
                None,
                hit("zither", |s| (s.tone, s.position, s.release) = (0.54, 0.1, 0.8)),
            ),
            (
                "Shamisen",
                "Japan. Snapping skin-covered lute",
                None,
                hit("banjo", |s| {
                    (s.knock, s.damping, s.tone, s.ring) = (2.2, 0.12, 0.46, 0.7);
                }),
            ),
            (
                "Shakuhachi",
                "Japan. Bamboo flute full of breath",
                Some(0.08),
                held("flute", |s| {
                    (s.breath, s.chiff, s.scoop, s.vibrato, s.vib_rate, s.vib_delay, s.tone) =
                        (5.0, 4.0, 1.0, 38.0, 4.4, 0.7, 0.44);
                }),
            ),
            (
                "Guzheng",
                "China. Zither with a gentle bend",
                None,
                hit("zither", |s| {
                    (s.release, s.bend, s.bend_time, s.vibrato, s.vib_rate) = (1.4, -0.3, 0.08, 10.0, 5.0);
                }),
            ),
            (
                "Pipa",
                "China. Lute picked very quickly while held",
                None,
                hit("zither", |s| {
                    (s.roll, s.ring, s.tone, s.knock) = (14.0, 0.5, 0.56, 1.5);
                }),
            ),
            (
                "Erhu",
                "China. Two-stringed fiddle that almost sings",
                Some(0.07),
                held("erhu", |s| {
                    (s.vibrato, s.vib_rate, s.vib_delay, s.scoop) = (30.0, 5.8, 0.2, 0.5);
                }),
            ),
            (
                "Oud",
                "Middle East. Dark lute without frets",
                None,
                hit("nylon", |s| {
                    (s.detune, s.tone, s.damping, s.position, s.knock) = (6.0, 0.42, 0.1, 0.12, 1.8);
                }),
            ),
            (
                "Qanun",
                "Middle East. Shimmering zither",
                None,
                hit("folk_harp", |s| (s.detune, s.tone, s.position) = (9.0, 0.6, 0.08)),
            ),
            (
                "Ney",
                "Middle East. Reed flute, half breath",
                Some(0.05),
                held("flute", |s| {
                    (s.breath, s.chiff, s.scoop, s.vibrato, s.tone) = (6.0, 2.0, 0.5, 18.0, 0.36);
                }),
            ),
            (
                "Duduk",
                "Armenia. Soft, sad reed",
                Some(0.06),
                held("clarinet", |s| {
                    (s.tone, s.vibrato, s.vib_rate, s.scoop, s.breath, s.growl) = (0.46, 26.0, 5.2, 0.5, 2.5, 0.05);
                }),
            ),
            (
                "Kora",
                "West Africa. Harp with 21 strings",
                None,
                hit("harp", |s| (s.tone, s.position, s.knock, s.ring, s.release) = (0.58, 0.12, 2.0, 0.6, 1.0)),
            ),
            (
                "Tin whistle",
                "Ireland. Bright and ornamented",
                Some(0.02),
                held("recorder", |s| {
                    (s.tone, s.scoop, s.vibrato, s.chiff) = (0.62, 0.8, 12.0, 2.5);
                }),
            ),
            (
                "Bagpipes",
                "Scotland. The chanter; hold a low note for a drone",
                None,
                held("bagpipe", |s| {
                    (s.vibrato, s.human, s.players, s.spread, s.width) = (0.0, 0.15, 2.0, 5.0, 0.3);
                }),
            ),
            (
                "Pan flute",
                "The Andes. Hollow pipes",
                None,
                held("ocarina", |s| {
                    (s.breath, s.chiff, s.vibrato, s.scoop) = (3.5, 5.0, 18.0, 0.3);
                }),
            ),
            (
                "Tres",
                "Cuba. Guitar with doubled strings",
                None,
                hit("steel", |s| {
                    (s.octave, s.detune, s.ring, s.tone, s.damping) = (0.5, 5.0, 0.6, 0.55, 0.08);
                }),
            ),
            (
                "Bouzouki",
                "Greece. Pairs of steel strings",
                None,
                hit("steel", |s| {
                    (s.detune, s.tone, s.position, s.ring) = (11.0, 0.6, 0.1, 0.7);
                }),
            ),
            (
                "Balalaika",
                "Russia. Quick picking while held",
                None,
                hit("nylon", |s| (s.roll, s.ring, s.tone, s.knock) = (12.0, 0.4, 0.66, 1.4)),
            ),
            (
                "Didgeridoo",
                "Australia. Growling drone",
                None,
                held("tuba", |s| {
                    (s.tune, s.growl, s.dynamics, s.breath, s.tremolo, s.trem_rate, s.vibrato) =
                        (-12.0, 0.4, 0.85, 1.5, 0.35, 3.5, 0.0);
                }),
            ),
        ],
    );
    family(
        "Real drums",
        vec![
            ("Studio kick", "Rock and pop kick drum", None, drum("rock_kick", |_| {})),
            ("Jazz kick", "Small, open kick drum", None, drum("jazz_kick", |_| {})),
            ("Studio snare", "Rock and pop snare", None, drum("rock_snare", |_| {})),
            ("Jazz snare", "Dry snare", None, drum("jazz_snare", |_| {})),
            ("Snare rimshot", "Stick on rim and skin at once", None, drum("rimshot", |_| {})),
            ("Side stick", "Stick laid on the rim, for ballads and bossa", None, drum("cross_stick", |_| {})),
            ("Marching snare", "Tight field drum", None, drum("field_snare", |_| {})),
            (
                "Snare roll",
                "Hold a note for a roll",
                None,
                hit("field_snare", |s| (s.roll, s.human, s.release) = (22.0, 0.8, 0.12)),
            ),
            ("High tom", "", None, drum("rock_tom_1", |_| {})),
            ("Mid tom", "", None, drum("rock_tom_2", |_| {})),
            ("Low tom", "", None, drum("rock_tom_3", |_| {})),
            ("Floor tom", "", None, drum("rock_tom_4", |_| {})),
            ("Jazz high tom", "", None, drum("jazz_tom_high", |_| {})),
            ("Jazz low tom", "", None, drum("jazz_tom_low", |_| {})),
            ("Studio hat", "Closed hi-hat", None, drum("rock_hat", |_| {})),
            ("Studio open hat", "Open hi-hat", None, drum("rock_hat_open", |_| {})),
            ("Jazz hat", "Closed hi-hat, light", None, drum("jazz_hat", |_| {})),
            ("Jazz open hat", "Open hi-hat, light", None, drum("jazz_hat_open", |_| {})),
            ("Pedal hat", "Hi-hat closed with the foot", None, drum("jazz_hat_pedal", |_| {})),
            ("Studio ride", "", None, drum("rock_ride", |_| {})),
            ("Jazz ride", "The pulse of swing", None, drum("jazz_ride", |_| {})),
            ("Ride bell", "", None, drum("ride_bell", |_| {})),
            ("Studio crash", "", None, drum("rock_crash", |_| {})),
            ("Jazz crash", "", None, drum("jazz_crash", |_| {})),
            ("China cymbal", "Trashy accent", None, drum("china", |_| {})),
        ],
    );
    family(
        "Percussion",
        vec![
            ("High bongo", "", None, drum("bongo_high", |_| {})),
            ("Low bongo", "", None, drum("bongo_low", |_| {})),
            ("Open conga", "", None, drum("conga", |_| {})),
            ("Muted conga", "", None, drum("conga_muted", |_| {})),
            ("Tumba", "The largest conga", None, drum("tumba", |_| {})),
            ("Cajon", "Box drum, struck low", None, drum("cajon", |_| {})),
            ("Cajon slap", "Box drum, struck at the edge", None, drum("cajon_slap", |_| {})),
            ("Hand claps", "A few people", None, drum("claps", |_| {})),
            ("Claves", "", None, drum("claves", |_| {})),
            ("Metal cowbell", "", None, drum("cowbell", |_| {})),
            ("High agogo", "", None, drum("agogo_high", |_| {})),
            ("Low agogo", "", None, drum("agogo_low", |_| {})),
            ("Woodblock", "", None, drum("woodblock", |_| {})),
            ("Slit drum", "Hollow log", None, drum("slit_drum", |_| {})),
            ("Tambourine", "", None, drum("tambourine", |_| {})),
            ("Triangle", "", None, drum("triangle", |_| {})),
            ("Maracas", "", None, drum("maracas", |_| {})),
            ("Egg shaker", "", None, drum("egg_shaker", |_| {})),
            ("Cabasa", "", None, drum("cabasa", |_| {})),
            (
                "Guiro",
                "Scraped gourd",
                None,
                hit("cabasa", |s| {
                    (s.roll, s.ring, s.human, s.release, s.tone) = (30.0, 0.35, 0.5, 0.03, 0.55);
                }),
            ),
            ("Castanets", "", None, drum("castanets", |_| {})),
            ("Vibraslap", "", None, drum("vibraslap", |_| {})),
            ("Sleigh bells", "", None, drum("sleigh_bells", |_| {})),
            ("Finger cymbals", "", None, drum("finger_cymbals", |_| {})),
            ("Bell tree", "", None, drum("bell_tree", |_| {})),
            ("Anvil", "Hammer on steel", None, drum("anvil", |_| {})),
            ("Darbuka doum", "Middle East. Low stroke in the middle", None, drum("darbuka_doum", |_| {})),
            ("Darbuka tek", "Middle East. High stroke at the edge", None, drum("darbuka_tek", |_| {})),
            ("Frame drum", "Large and soft", None, drum("frame_drum", |_| {})),
            (
                "Tabla low",
                "India. The left hand, bending upwards",
                None,
                drum("tumba", |s| {
                    (s.bend, s.bend_time, s.ring, s.tune, s.tone) = (-5.0, 0.18, 1.6, -5.0, 0.42);
                }),
            ),
            (
                "Tabla high",
                "India. The right hand, ringing",
                None,
                drum("bongo_high", |s| {
                    (s.ring, s.tune, s.position, s.damping) = (2.6, -2.0, 0.0, 0.05);
                }),
            ),
            (
                "Taiko",
                "Japan. Huge drum for war and film",
                None,
                drum("tom_mallet", |s| {
                    (s.tune, s.bend, s.bend_time, s.ring, s.knock) = (-7.0, 3.0, 0.08, 1.3, 1.6);
                }),
            ),
            ("Djembe low", "West Africa. Bass stroke", None, drum("darbuka_doum", |s| (s.tune, s.ring) = (-2.0, 1.3))),
            (
                "Djembe slap",
                "West Africa. Slap at the edge",
                None,
                drum("conga", |s| {
                    (s.tune, s.ring, s.knock, s.tone) = (5.0, 0.6, 1.8, 0.62);
                }),
            ),
            ("Orchestral bass drum", "Deep and soft", None, drum("bass_drum", |_| {})),
            ("Clash cymbals", "Two cymbals together", None, drum("clash", |_| {})),
            ("Suspended cymbal", "", None, drum("sus_cymbal", |_| {})),
            (
                "Cymbal swell",
                "Rises before a big moment. Hold it",
                None,
                hit("sus_cymbal", |s| {
                    (s.roll, s.attack, s.release, s.human) = (18.0, 1.0, 1.5, 0.6);
                }),
            ),
            ("Gong", "Large orchestral gong", None, drum("gong", |_| {})),
            ("Ocean drum", "Little balls rolling like waves", None, drum("ocean_drum", |_| {})),
        ],
    );
    family(
        "Cinematic",
        vec![
            (
                "Low string drone",
                "Dark floor for a scene. Hold it",
                None,
                held("strings", |s| {
                    (s.players, s.octave, s.swell, s.attack, s.release, s.tone, s.vibrato) =
                        (12.0, 0.9, 6.0, 4.0, 2.5, 0.36, 4.0);
                }),
            ),
            (
                "Bowed glass",
                "Rubbed wine glasses",
                None,
                held("ocarina", |s| {
                    (s.attack, s.release, s.breath, s.vibrato, s.players, s.spread, s.chiff) =
                        (9.0, 1.6, 0.15, 7.0, 2.0, 5.0, 0.0);
                }),
            ),
            (
                "Whispering choir",
                "More air than voice",
                None,
                held("choir", |s| {
                    (s.players, s.breath, s.dynamics, s.attack, s.release, s.level) = (12.0, 6.0, 0.15, 4.0, 1.5, 1.6);
                }),
            ),
            (
                "Piano from afar",
                "Only the ringing after the hammer",
                None,
                hit("grand", |s| {
                    (s.attack, s.ring, s.release, s.knock, s.detune, s.tone, s.width) =
                        (0.5, 2.5, 3.0, 0.0, 5.0, 0.42, 1.0);
                }),
            ),
            (
                "Big impact",
                "Drum and metal at once, for a hit",
                None,
                drum("bass_drum", |s| {
                    (s.tune, s.ring, s.knock, s.drive, s.bend, s.bend_time) = (-8.0, 2.4, 2.0, 0.4, 7.0, 0.1);
                }),
            ),
        ],
    );
    // What each has to be turned up or down so that all are about equally loud. measure/level.py works it out.
    let levels: std::collections::HashMap<_, f32> = include_str!("levels.txt")
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter_map(|(n, v)| Some((n, v.parse().ok()?)))
        .collect();
    for p in &mut v {
        let k = levels.get(p.name.as_str()).copied().unwrap_or(1.0);
        match &mut p.instrument {
            Instrument::Struck(s) => s.level *= k,
            Instrument::Held(s) => s.level *= k,
            Instrument::Organ(s) => s.level *= k,
            _ => {}
        }
    }
    v
}

/// Drum kits made of real drums.
pub fn kits() -> Vec<Kit> {
    let sounds = all();
    let p = |name: &'static str, preset: &str, volume: f32, pan: f32, cut: u8| {
        let s = sounds.iter().find(|s| s.name == preset).unwrap_or_else(|| panic!("no sound {preset}"));
        Part(name, s.instrument.clone(), volume, pan, cut)
    };
    let kit = |name, about, parts| Kit { name, about, parts };
    vec![
        kit(
            "Studio drums",
            "A real rock and pop kit in a studio",
            vec![
                p("Kick", "Studio kick", 0.9, 0.0, 0),
                p("Snare", "Studio snare", 0.8, 0.0, 0),
                p("Side stick", "Side stick", 0.6, 0.05, 0),
                p("Hat", "Studio hat", 0.6, 0.25, 1),
                p("Open hat", "Studio open hat", 0.55, 0.25, 1),
                p("High tom", "High tom", 0.75, 0.2, 0),
                p("Low tom", "Low tom", 0.75, -0.15, 0),
                p("Floor tom", "Floor tom", 0.78, -0.35, 0),
                p("Ride", "Studio ride", 0.55, -0.3, 0),
                p("Crash", "Studio crash", 0.6, 0.35, 0),
            ],
        ),
        kit(
            "Jazz drums",
            "A small, open kit for jazz, soul and lo-fi",
            vec![
                p("Kick", "Jazz kick", 0.8, 0.0, 0),
                p("Snare", "Jazz snare", 0.7, 0.0, 0),
                p("Side stick", "Side stick", 0.6, 0.05, 0),
                p("Hat", "Jazz hat", 0.55, 0.25, 1),
                p("Open hat", "Jazz open hat", 0.5, 0.25, 1),
                p("Pedal hat", "Pedal hat", 0.5, 0.25, 1),
                p("High tom", "Jazz high tom", 0.7, 0.2, 0),
                p("Low tom", "Jazz low tom", 0.72, -0.25, 0),
                p("Ride", "Jazz ride", 0.6, -0.3, 0),
                p("Crash", "Jazz crash", 0.55, 0.35, 0),
            ],
        ),
        kit(
            "Latin percussion",
            "Congas, bongos, bells and shakers",
            vec![
                p("Conga", "Open conga", 0.75, 0.2, 0),
                p("Muted conga", "Muted conga", 0.65, 0.2, 0),
                p("Tumba", "Tumba", 0.75, 0.3, 0),
                p("High bongo", "High bongo", 0.6, -0.25, 0),
                p("Low bongo", "Low bongo", 0.65, -0.3, 0),
                p("Claves", "Claves", 0.55, -0.1, 0),
                p("Cowbell", "Metal cowbell", 0.5, 0.1, 0),
                p("Guiro", "Guiro", 0.5, -0.4, 0),
                p("Maracas", "Maracas", 0.5, 0.4, 0),
                p("Cajon", "Cajon", 0.75, 0.0, 0),
            ],
        ),
        kit(
            "World percussion",
            "Hand drums from India, Africa, Japan and the Middle East",
            vec![
                p("Tabla low", "Tabla low", 0.75, -0.1, 0),
                p("Tabla high", "Tabla high", 0.65, 0.1, 0),
                p("Darbuka doum", "Darbuka doum", 0.75, 0.0, 0),
                p("Darbuka tek", "Darbuka tek", 0.6, 0.1, 0),
                p("Djembe low", "Djembe low", 0.75, -0.2, 0),
                p("Djembe slap", "Djembe slap", 0.6, -0.2, 0),
                p("Frame drum", "Frame drum", 0.75, 0.2, 0),
                p("Taiko", "Taiko", 0.85, 0.0, 0),
                p("Finger cymbals", "Finger cymbals", 0.4, 0.3, 0),
            ],
        ),
        kit(
            "Orchestral percussion",
            "The back row of an orchestra",
            vec![
                p("Bass drum", "Orchestral bass drum", 0.85, 0.0, 0),
                p("Snare", "Marching snare", 0.6, 0.1, 0),
                p("Snare roll", "Snare roll", 0.5, 0.1, 0),
                p("Clash cymbals", "Clash cymbals", 0.6, 0.0, 0),
                p("Cymbal swell", "Cymbal swell", 0.55, 0.0, 0),
                p("Triangle", "Triangle", 0.4, 0.3, 0),
                p("Tambourine", "Tambourine", 0.45, -0.3, 0),
                p("Gong", "Gong", 0.6, -0.2, 0),
            ],
        ),
    ]
}
