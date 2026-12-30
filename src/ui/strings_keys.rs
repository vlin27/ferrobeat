//! The Strings, guitar and keys instrument on the screen, one tab at a time. Every knob is in one list, which also
//! names them for links.

use super::mixer;
use super::shared::{round, section, *};
use super::widgets::*;
use super::*;
use crate::bass::{Character, fits};
use crate::measured::{Body, Breath};
use crate::motion::{Link, MAX_LINKS, Source};
use crate::strings_keys::{self as keys, linkable, *};

type Core = StringsKeys;
type Fmt = fn(f32) -> String;
type Dial = (&'static str, &'static str, Fmt);

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Sound,
    Playing,
    Body,
    Movement,
    Patterns,
    Effects,
}
/// One group of knobs: where it is, its title, when it is there, what stands before its knobs, and the knobs.
struct Set {
    tab: Tab,
    title: &'static str,
    show: fn(&Core) -> bool,
    first: fn(&mut Ui, &mut Core),
    dials: &'static [Dial],
}

fn key(v: f32) -> String {
    key_name(v.round().clamp(0.0, 127.0) as u8)
}
fn off_db(v: f32) -> String {
    if v <= 0.0 { "off".into() } else { dbs(v) }
}
fn gate_db(v: f32) -> String {
    if v <= -80.0 { "off".into() } else { dbs(v) }
}
fn per_sec(v: f32) -> String {
    if v <= 0.0 { "off".into() } else { format!("{v:.1} /s") }
}
fn bar(v: f32) -> String {
    format!("{v:.1}")
}
fn home(v: f32) -> String {
    ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"][v.round().clamp(0.0, 11.0) as usize].into()
}
/// These only take whole numbers.
const STEPPED: &[&str] = &["voices", "play.home", "play.fret", "play.switch_key", "play.harmonic", "amp.howl_overtone", "amp.fx_before"];

fn yes(_: &Core) -> bool {
    true
}
fn none(_: &mut Ui, _: &mut Core) {}
fn is_struck(c: &Core) -> bool {
    c.knobs.sound.engine == Engine::Struck
}
fn is_held(c: &Core) -> bool {
    c.knobs.sound.engine == Engine::Held
}
fn is_organ(c: &Core) -> bool {
    c.knobs.sound.engine == Engine::Organ
}
fn is_string(c: &Core) -> bool {
    c.knobs.sound.engine == Engine::String
}
fn plays(c: &Core, a: Art) -> bool {
    c.knobs.play.switches || c.knobs.play.articulation == a || c.knobs.play.hard_articulation == a
}

const SETS: &[Set] = &[
    // Struck
    Set { tab: Tab::Sound, title: "What is hit or plucked", show: is_struck, first: |ui, c| {
        let s = &mut c.knobs.struck;
        ui.vertical(|ui| {
            ComboBox::from_id_salt("body").width(112.0).selected_text(s.body.name().replace('_', " ")).show_ui(ui, |ui| {
                for b in Body::all() {
                    ui.selectable_value(&mut s.body, b, b.name().replace('_', " "));
                }
            });
            ui.checkbox(&mut s.let_ring, "Rings on").on_hover_text("Goes on after the note ends, as bells do");
        });
    }, dials: &[
        ("struck.tone", "Brightness", pct), ("struck.ring", "Ring", times), ("struck.damping", "Damping", pct), ("struck.knock", "Knock", times),
        ("struck.position", "Position", pct), ("struck.velocity", "Touch", pct), ("struck.attack", "Fade-in", secs), ("struck.release", "Release", secs),
    ] },
    Set { tab: Tab::Sound, title: "Its strings", show: is_struck, first: none, dials: &[
        ("struck.tune", "Tuning", semis), ("struck.detune", "Two strings", cents), ("struck.octave", "Octave string", pct), ("struck.stretch", "Overtones", signed_pct),
        ("struck.width", "Width", pct), ("struck.human", "Human", pct), ("struck.level", "Volume", times),
    ] },
    Set { tab: Tab::Sound, title: "Movement and distortion of each note", show: is_struck, first: none, dials: &[
        ("struck.vibrato", "Vibrato", cents), ("struck.vib_rate", "Speed", hz2), ("struck.trem_depth", "Side to side", pct), ("struck.trem_rate", "Speed", hz2),
        ("struck.bend", "Starts at", semis), ("struck.bend_time", "Slides for", secs), ("struck.roll", "Hits again", per_sec),
        ("struck.drive", "Drive", pct), ("struck.amp", "Small amp", pct), ("struck.wah", "Wah", pct),
    ] },
    // Held
    Set { tab: Tab::Sound, title: "What is bowed, blown or sung", show: is_held, first: |ui, c| {
        let s = &mut c.knobs.held;
        ComboBox::from_id_salt("breath").width(112.0).selected_text(s.body.name().replace('_', " ")).show_ui(ui, |ui| {
            for b in Breath::all() {
                ui.selectable_value(&mut s.body, b, b.name().replace('_', " "));
            }
        });
    }, dials: &[
        ("held.dynamics", "Power", pct), ("held.tone", "Brightness", pct), ("held.attack", "Start", times), ("held.accent", "Accent", pct), ("held.swell", "Swell", secs),
        ("held.release", "Release", secs), ("held.breath", "Breath, bow", times), ("held.chiff", "Start noise", times),
    ] },
    Set { tab: Tab::Sound, title: "Who plays", show: is_held, first: none, dials: &[
        ("held.players", "Players", copies), ("held.spread", "Out of tune", cents), ("held.width", "Width", pct), ("held.human", "Human", pct),
        ("held.octave", "Octave below", pct), ("held.tune", "Tuning", semis), ("held.level", "Volume", times),
    ] },
    Set { tab: Tab::Sound, title: "Movement of each note", show: is_held, first: none, dials: &[
        ("held.vibrato", "Vibrato", cents), ("held.vib_rate", "Speed", hz2), ("held.vib_delay", "Comes in", secs), ("held.scoop", "Slides up", semis), ("held.scoop_time", "Slides for", secs),
        ("held.tremolo", "Tremolo", pct), ("held.trem_rate", "Speed", hz2), ("held.growl", "Growl", pct), ("held.drive", "Drive", pct),
    ] },
    // Organ
    Set { tab: Tab::Sound, title: "Drawbars: how loud each pipe is", show: is_organ, first: none, dials: &[
        ("organ.bar_16", "16'", bar), ("organ.bar_5", "5 1/3'", bar), ("organ.bar_8", "8'", bar), ("organ.bar_4", "4'", bar), ("organ.bar_2_23", "2 2/3'", bar),
        ("organ.bar_2", "2'", bar), ("organ.bar_1_35", "1 3/5'", bar), ("organ.bar_1_13", "1 1/3'", bar), ("organ.bar_1", "1'", bar),
    ] },
    Set { tab: Tab::Sound, title: "Start and end of a note", show: is_organ, first: |ui, c| {
        ui.checkbox(&mut c.knobs.organ.third, "Third").on_hover_text("The ping plays the third harmonic instead of the second");
    }, dials: &[
        ("organ.percussion", "Ping", pct), ("organ.perc_decay", "Ping length", secs), ("organ.click", "Key click", pct), ("organ.attack", "Fade-in", secs), ("organ.release", "Release", secs),
    ] },
    Set { tab: Tab::Sound, title: "Its own speaker and tone", show: is_organ, first: |ui, c| {
        ui.checkbox(&mut c.knobs.organ.fast, "Fast").on_hover_text("The speaker turns fast instead of slowly");
    }, dials: &[
        ("organ.rotor", "Turning", pct), ("organ.slow_rate", "Slow", hz2), ("organ.fast_rate", "Fast", hz2), ("organ.vibrato", "Vibrato", pct),
        ("organ.tone", "Brightness", pct), ("organ.drive", "Drive", pct), ("organ.level", "Volume", times),
    ] },
    // String
    Set { tab: Tab::Sound, title: "The string", show: is_string, first: |ui, c| {
        ui.checkbox(&mut c.knobs.string.odd, "Hollow").on_hover_text("Only odd overtones, like a clarinet or a closed pipe");
    }, dials: &[
        ("string.decay", "Ring", secs), ("string.high_decay", "Treble rings", secs), ("string.high_from", "Treble is", hz), ("string.steep", "Steepness", pct),
        ("string.stiff", "Stiffness", cents), ("string.tension", "Tension", cents), ("string.buzz", "Buzz", pct), ("string.release", "Release", secs), ("string.level", "Volume", dbs),
    ] },
    Set { tab: Tab::Sound, title: "The second string", show: is_string, first: |ui, c| {
        ui.checkbox(&mut c.knobs.string.odd_2, "Hollow").on_hover_text("Only odd overtones, like a clarinet or a closed pipe");
    }, dials: &[
        ("string.mix", "1 or 2", pct), ("string.couple", "Shake each other", pct), ("string.ratio_2", "Times pitch", times), ("string.detune_2", "Out of tune", cents),
        ("string.decay_2", "Ring", secs), ("string.high_decay_2", "Treble rings", secs), ("string.apart", "Apart", pct),
    ] },
    Set { tab: Tab::Sound, title: "What drives it: pluck, bow or breath", show: is_string, first: none, dials: &[
        ("string.pluck", "Pluck", level_db), ("string.at", "Where", pct), ("string.noise", "Noise", level_db), ("string.noise_rate", "Grain", hz),
        ("string.push_attack", "Attack", secs), ("string.push_decay", "Decay", secs), ("string.push_sustain", "Sustain", pct), ("string.push_drive", "Drive", off_db),
    ] },
    Set { tab: Tab::Sound, title: "Softness of the pick: filters on what drives it", show: is_string, first: none, dials: &[
        ("string.high_cut", "High cut", hz), ("string.high_cut_ring", "Emphasis", pct), ("string.high_cut_env", "Opens by", octaves), ("string.high_cut_attack", "Attack", secs),
        ("string.high_cut_decay", "Decay", secs), ("string.high_cut_sustain", "Sustain", pct), ("string.high_cut_velocity", "Touch", octaves),
        ("string.low_cut", "Low cut", cut_hz), ("string.low_cut_ring", "Emphasis", pct),
    ] },
    // For all
    Set { tab: Tab::Sound, title: "Pickup", show: yes, first: |ui, c| {
        ui.vertical(|ui| {
            choose(ui, "coil", &mut c.knobs.pickup.coil, Coil::ALL, Coil::label);
            ui.checkbox(&mut c.knobs.pickup.fixed, "Stays put").on_hover_text("As on a real guitar. Off, it moves with the finger and every key has the same colour");
        });
    }, dials: &[
        ("pickup.position", "Position", pct), ("pickup.mix", "Hollow", signed_pct), ("pickup.feedback", "Round again", signed_pct), ("pickup.tone", "Tone knob", pct),
    ] },
    Set { tab: Tab::Sound, title: "Volume of each note", show: yes, first: |ui, c| {
        ui.label(RichText::new("Colour").color(DIM)).on_hover_text("The character of each note. The one above sets all three");
        character(ui, "tone character", &mut c.knobs.sound.tone_character);
    }, dials: &[
        ("level", "Volume", dbs), ("tune", "Tuning", semis), ("attack", "Attack", secs), ("decay", "Decay", secs), ("sustain", "Sustain", pct), ("velocity", "Velocity", pct),
    ] },
    Set { tab: Tab::Sound, title: "Across the keyboard", show: yes, first: none, dials: &[
        ("key_spread", "Left to right", pct), ("key_stretch", "Stretch tuning", cents), ("key_mistune", "Out of tune", cents), ("key_even", "Even ring", pct), ("key_soften", "Soft highs", pct),
    ] },
    // Playing
    Set { tab: Tab::Playing, title: "Chords and strumming", show: yes, first: |ui, c| {
        let p = &mut c.knobs.play;
        ui.vertical(|ui| {
            choose(ui, "style", &mut p.style, keys::Style::ALL, keys::Style::label);
            choose(ui, "chord", &mut p.chord, Chord::ALL, Chord::label);
        });
        ui.vertical(|ui| {
            choose(ui, "tuning", &mut p.tuning, Tuning::ALL, Tuning::label);
            choose(ui, "stroke", &mut p.stroke, keys::Stroke::ALL, keys::Stroke::label);
        });
        ui.checkbox(&mut p.one_per_string, "One note per string").on_hover_text("A new note on a string stops the last");
    }, dials: &[
        ("play.home", "Key of song", home), ("play.fret", "Lowest fret", whole), ("play.strum", "Strum", secs), ("play.strum_even", "Slows down", signed_pct), ("play.up_softer", "Up is softer", pct),
    ] },
    Set { tab: Tab::Playing, title: "How notes are played", show: yes, first: |ui, c| {
        let p = &mut c.knobs.play;
        ui.vertical(|ui| {
            choose(ui, "art", &mut p.articulation, Art::ALL, Art::label);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Hard:").color(DIM)).on_hover_text("How notes at least as hard as Hard from are played");
                choose(ui, "hard art", &mut p.hard_articulation, Art::ALL, Art::label);
            });
            ui.checkbox(&mut p.switches, "Keys choose it").on_hover_text("Twelve keys that make no sound switch between the ways to play");
        });
    }, dials: &[("play.hard_from", "Hard from", pct), ("play.switch_key", "First key", key)] },
    Set { tab: Tab::Playing, title: "Muted", show: |c| plays(c, Art::Muted), first: none, dials: &[("play.mute", "Palm", pct)] },
    Set { tab: Tab::Playing, title: "Harmonic", show: |c| plays(c, Art::Harmonic), first: none, dials: &[("play.harmonic", "Which", whole)] },
    Set { tab: Tab::Playing, title: "Slide into it", show: |c| plays(c, Art::SlideIn), first: none, dials: &[("play.slide_from", "From", semis)] },
    Set { tab: Tab::Playing, title: "Tremolo", show: |c| plays(c, Art::Tremolo), first: none, dials: &[("play.tremolo_rate", "Strokes", per_sec)] },
    Set { tab: Tab::Playing, title: "Swell", show: |c| plays(c, Art::Swell), first: none, dials: &[("play.swell_time", "Time", secs)] },
    Set { tab: Tab::Playing, title: "Fall", show: |c| plays(c, Art::Fall), first: none, dials: &[("play.fall_by", "By", semis)] },
    Set { tab: Tab::Playing, title: "Keys", show: yes, first: |ui, c| {
        ui.vertical(|ui| {
            choose(ui, "voicing", &mut c.knobs.sound.voicing, Voicing::ALL, Voicing::label);
            ui.checkbox(&mut c.knobs.sound.glide_always, "Always slide").on_hover_text("Also between notes that do not overlap");
            ui.checkbox(&mut c.knobs.play.latch, "Hold").on_hover_text("Notes go on until the next ones begin");
        });
    }, dials: &[
        ("voices", "Voices", whole), ("length", "Length", pct), ("pedal", "Pedal", pct), ("glide", "Slide", secs), ("glide_by_distance", "By distance", pct), ("glide_touch", "Hard is faster", pct),
        ("vibrato", "Vibrato", cents), ("vibrato_rate", "Speed", hz2), ("vibrato_delay", "Comes in", secs), ("accent", "Accent", pct), ("sweep_pitch", "Sweep pitch", semis), ("sweep_round", "Way back", pct),
    ] },
    Set { tab: Tab::Playing, title: "Noises of the hands", show: yes, first: none, dials: &[
        ("play.pick_noise", "Pick", level_db), ("play.fret_noise", "Frets", level_db), ("play.slide_noise", "Squeak", level_db), ("play.release_noise", "Letting go", level_db),
    ] },
    Set { tab: Tab::Playing, title: "Small differences between notes", show: yes, first: none, dials: &[
        ("play.human_time", "Time", secs), ("play.human_pitch", "Pitch", cents), ("play.human_loud", "Strength", pct),
    ] },
    Set { tab: Tab::Playing, title: "A second player", show: yes, first: none, dials: &[
        ("play.double_level", "Volume", level_db), ("play.double_time", "Late by", secs), ("play.double_pitch", "Out of tune", cents), ("play.double_width", "Apart", pct),
    ] },
    Set { tab: Tab::Playing, title: "A second voice", show: yes, first: none, dials: &[("play.harmony_level", "Volume", level_db), ("play.harmony", "Interval", semis)] },
    // Body and amplifier
    Set { tab: Tab::Body, title: "Body", show: yes, first: |ui, c| {
        ui.vertical(|ui| {
            let was = c.shared.body.shape;
            choose(ui, "shape", &mut c.shared.body.shape, BodyShape::ALL, BodyShape::label);
            if was != BodyShape::Own && ui.button("Take it apart").on_hover_text("Makes its eight resonances your own, to change each of them").clicked() {
                c.shared.take_shape(was);
            }
        });
    }, dials: &[("body.mix", "Amount", pct), ("body.size", "Size", times), ("body.ring", "Ring", times)] },
    Set { tab: Tab::Body, title: "Strings that ring along", show: yes, first: |ui, c| {
        ui.vertical(|ui| {
            choose(ui, "sympathy", &mut c.shared.sympathy.strings, Sympathy::ALL, Sympathy::label);
            ui.checkbox(&mut c.shared.sympathy.with_pedal, "Only with the pedal");
        });
    }, dials: &[("sympathy.level", "Volume", level_db), ("sympathy.decay", "Ring", secs), ("sympathy.bright", "Brightness", pct)] },
    Set { tab: Tab::Body, title: "Wah pedal", show: yes, first: |ui, c| {
        ui.vertical(|ui| {
            ui.checkbox(&mut c.shared.wah.on, "On");
            character(ui, "filter character", &mut c.knobs.sound.filter_character);
        });
    }, dials: &[
        ("wah.position", "Foot", pct), ("wah.touch", "By loudness", signed_pct), ("wah.wave", "Wobble", pct), ("wah.rate", "Speed", hz2), ("wah.sharp", "Sharpness", pct), ("wah.mix", "Mix", pct),
    ] },
    Set { tab: Tab::Body, title: "Talk box and ring modulator", show: yes, first: |ui, c| {
        ui.checkbox(&mut c.shared.talk.on, "On");
    }, dials: &[("talk.mouth", "Mouth", pct), ("talk.vowel", "Vowel", pct), ("talk.ring", "Ring", pct), ("talk.ring_hz", "Its pitch", hz2)] },
    Set { tab: Tab::Body, title: "Amplifier", show: yes, first: |ui, c| {
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut c.shared.amp.on, "On");
                character(ui, "drive character", &mut c.knobs.sound.drive_character);
            });
            choose(ui, "amp", &mut c.shared.amp.kind, AmpKind::ALL, AmpKind::label);
        });
    }, dials: &[
        ("amp.gate", "Gate", gate_db), ("amp.drive", "Drive", dbs), ("amp.bass", "Bass", dbs), ("amp.middle", "Middle", dbs), ("amp.treble", "Treble", dbs), ("amp.presence", "Presence", dbs),
        ("amp.power", "Last stage", off_db), ("amp.sag", "Sag", pct), ("amp.fx_before", "Effects before", whole), ("amp.level", "Volume", dbs),
    ] },
    Set { tab: Tab::Body, title: "Loudspeaker", show: yes, first: |ui, c| choose(ui, "cabinet", &mut c.shared.amp.cabinet, Cabinet::ALL, Cabinet::label), dials: &[("amp.microphone", "Microphone", pct)] },
    Set { tab: Tab::Body, title: "Feedback: held notes howl", show: yes, first: none, dials: &[("amp.howl", "Howl", pct), ("amp.howl_overtone", "Overtone", whole), ("amp.howl_rise", "Grows for", secs)] },
    Set { tab: Tab::Body, title: "Turning speaker", show: yes, first: |ui, c| {
        ui.vertical(|ui| {
            ui.checkbox(&mut c.shared.rotary.on, "On");
            ui.checkbox(&mut c.shared.rotary.fast, "Fast");
        });
    }, dials: &[
        ("rotary.speed", "Slow or fast", pct), ("rotary.slow_rate", "Slow", hz2), ("rotary.fast_rate", "Fast", hz2), ("rotary.ramp", "Changes for", secs), ("rotary.depth", "Depth", pct),
        ("rotary.split", "Split", hz), ("rotary.width", "Width", pct), ("rotary.mix", "Mix", pct),
    ] },
];
/// The knobs that matter most for what sounds now. They come first, and are in their own groups too.
fn mains(c: &Core) -> &'static [Dial] {
    match c.knobs.sound.engine {
        // What matters most depends on what makes the sound. An amplified one lives by its amplifier.
        _ if c.shared.amp.on => &[
            ("amp.drive", "Distortion", dbs),
            ("amp.treble", "Treble", dbs),
            ("amp.bass", "Low end", dbs),
            ("amp.gate", "Gate", dbs),
            ("play.strum", "Strum", secs),
            ("amp.middle", "Middle", dbs),
            ("amp.howl", "Howl", pct),
            ("glide", "Slide", secs),
        ],
        Engine::Struck => &[
            ("struck.tone", "Brightness", pct),
            ("struck.ring", "Ring", times),
            ("struck.damping", "Mute", pct),
            ("struck.knock", "Pluck noise", times),
            ("struck.release", "Fade-out", secs),
            ("body.mix", "Body", pct),
            ("play.strum", "Strum", secs),
            ("key_spread", "Width", pct),
        ],
        Engine::Held => &[
            ("held.dynamics", "Power", pct),
            ("held.tone", "Brightness", pct),
            ("held.attack", "Slow start", times),
            ("held.vibrato", "Vibrato", cents),
            ("held.players", "Players", whole),
            ("held.breath", "Bow, breath", times),
            ("held.release", "Fade-out", secs),
            ("glide", "Slide", secs),
        ],
        Engine::Organ => &[
            ("organ.tone", "Brightness", pct),
            ("organ.drive", "Growl", pct),
            ("organ.percussion", "Ping", pct),
            ("organ.click", "Click", pct),
            ("rotary.speed", "Speaker speed", pct),
            ("rotary.depth", "Speaker", pct),
            ("organ.vibrato", "Vibrato", pct),
            ("organ.release", "Fade-out", secs),
        ],
        Engine::String => &[
            ("string.high_cut", "Brightness", hz),
            ("string.decay", "Ring", secs),
            ("string.at", "Pluck place", pct),
            ("string.push_sustain", "Bow", pct),
            ("string.mix", "Second string", pct),
            ("string.stiff", "Metal", cents),
            ("body.mix", "Body", pct),
            ("string.release", "Fade-out", secs),
        ],
    }
}
/// The resonances of a body of your own. All eight have these.
const PEAK: &[(&str, &str, Fmt)] = &[("hz", "Frequency", hz), ("ring", "Ring", secs), ("level", "Volume", dbs)];
const TABS: &[(Tab, &str, &str)] = &[
    (Tab::Sound, "Instrument", "What sounds: measured instruments, an organ, or a string worked out from scratch"),
    (Tab::Playing, "Playing", "Chords, strumming, ways to play a note, slides and the noises of the hands"),
    (Tab::Body, "Body and amp", "The wooden body, strings that ring along, wah, amplifier and loudspeakers"),
    (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, envelopes, macro knobs and the pad"),
    (Tab::Patterns, "Patterns", "Rhythms to strum and pick in, and the arpeggiator"),
    (Tab::Effects, "Effects", "Echo, reverb and more, inside this instrument"),
];

/// The group, the label and the way to write a knob's value.
fn about(name: &str) -> Option<(String, &'static str, Fmt)> {
    for s in SETS {
        if let Some(d) = s.dials.iter().find(|d| d.0 == name) {
            return Some((s.title.split(':').next().unwrap_or(s.title).into(), d.1, d.2));
        }
    }
    let (n, k) = name.strip_prefix("body")?.split_once('.')?;
    PEAK.iter().find(|d| d.0 == k).map(|d| (format!("Resonance {n}"), d.1, d.2))
}
fn knob_name(name: &str) -> String {
    match about(name) {
        Some((head, label, _)) => format!("{head}: {}", label.to_lowercase()),
        None => MOVES.iter().find(|x| x.0 == name).map_or_else(|| name.replace(['_', '.'], " "), |x| x.1.into()),
    }
}

/// One knob, by the name an assistant uses for it.
fn knob(ui: &mut Ui, at: Place, c: &mut Core, first: &mut Core, name: &str) {
    if let Some((_, label, fmt)) = about(name) {
        dial_of(ui, at, c, first, name, label, fmt);
    }
}
fn dial_of(ui: &mut Ui, at: Place, c: &mut Core, first: &mut Core, name: &str, label: &str, fmt: Fmt) {
    let linked = c.motion.links.iter().any(|l| l.to == name);
    let start = first.knob(name).map_or(0.0, |x| *x.0);
    let Some((v, r)) = c.knob(name) else { return };
    let kn = Knob::new(&mut *v, r.lo..=r.hi, start, label).auto(Owner::Channel(at.ch), name).links(linked).fmt(fmt);
    let done = ui.add(if r.log { kn.log() } else { kn });
    if STEPPED.contains(&name) {
        round(done, v);
    }
}

/// The menu of everything a link can turn. An empty name becomes that of the first choice for a new link.
fn pick_knob(ui: &mut Ui, i: usize, to: &mut String, fx: &[(String, String)]) {
    if to.is_empty() {
        *to = "level".into();
        return;
    }
    let name = fx.iter().find(|x| x.0 == *to).map_or_else(|| knob_name(to), |x| x.1.clone());
    ui.push_id(("to", i), |ui| {
        ui.menu_button(name, |ui| {
            let mut one = |ui: &mut Ui, k: &str, label: &str| {
                if ui.selectable_label(to == k, label).clicked() {
                    *to = k.into();
                    ui.close();
                }
            };
            for (tab, name, _) in &TABS[..3] {
                ui.menu_button(*name, |ui| {
                    for s in SETS.iter().filter(|s| s.tab == *tab) {
                        ui.menu_button(s.title, |ui| s.dials.iter().for_each(|d| one(ui, d.0, d.1)));
                    }
                    if *tab == Tab::Body {
                        for n in 1..=RESONATORS {
                            ui.menu_button(format!("Resonance {n}"), |ui| PEAK.iter().for_each(|d| one(ui, &format!("body{n}.{}", d.0), d.1)));
                        }
                    }
                });
            }
            ui.menu_button("Movement", |ui| MOVES.iter().for_each(|(k, label)| one(ui, k, label)));
            if !fx.is_empty() {
                ui.menu_button("Effects", |ui| {
                    ScrollArea::vertical().max_height(420.0).show(ui, |ui| fx.iter().for_each(|(k, label)| one(ui, k, label)));
                });
            }
        });
    });
}

/// One character for the whole sound.
pub fn all_character(ui: &mut Ui, c: &mut Core) {
    let now = c.character();
    ComboBox::from_id_salt("character").width(92.0).selected_text(now.map_or("Mixed", Character::label)).show_ui(ui, |ui| {
        for x in Character::ALL {
            if ui.selectable_label(now == Some(*x), x.label()).clicked() {
                c.set_character(*x);
            }
        }
    }).response.on_hover_text("Character: the kind of maths behind the sound. The knobs stay where they are.\nClean is exact, Warm is round like a valve amplifier, Vintage sags like old gear, Aggressive is hard and bright.\nIt colours each note, the pickup, the wah and the amplifier");
}

impl App {
    pub fn strings_keys(&mut self, ui: &mut Ui) {
        let ch = self.channel;
        let inserts: Vec<String> = self.project.inserts.iter().map(|i| i.name.clone()).collect();
        let Some(Instrument::StringsKeys(c)) = self.project.channels.get_mut(ch).map(|c| &mut c.instrument) else { return };
        let id = Id::unique(("strings keys look", ch));
        let mut tab = ui.data(|d| d.get_temp::<Tab>(id)).unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            for (t, name, tip) in TABS {
                ui.selectable_value(&mut tab, *t, *name).on_hover_text(*tip);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Sound from").color(DIM));
            for e in Engine::ALL {
                ui.selectable_value(&mut c.knobs.sound.engine, *e, e.label());
            }
            ui.add_space(6.0);
            ui.label(RichText::new("Character").color(DIM));
            all_character(ui, c);
        });
        let at = Place { ch, head: "" };
        if let Some((to, from)) = take_link(ui.ctx())
            && c.motion.links.len() < MAX_LINKS
            && linkable(&to)
        {
            c.motion.links.push(Link { from, by: Source::Always, to, amount: 0.2 });
        }
        ui.push_id(("strings keys", tab as u8), |ui| match tab {
            Tab::Sound | Tab::Playing | Tab::Body => {
                let mut first = Core::default();
                flow(ui, |ui| {
                    if tab == Tab::Sound {
                        section(ui, "Main controls", |ui| {
                            ui.push_id("main", |ui| {
                                mains(c).iter().for_each(|d| dial_of(ui, at, c, &mut first, d.0, d.1, d.2));
                            });
                        });
                    }
                    for s in SETS.iter().filter(|s| s.tab == tab) {
                        if (s.show)(c) {
                            section(ui, s.title, |ui| {
                                (s.first)(ui, c);
                                s.dials.iter().for_each(|d| knob(ui, at, c, &mut first, d.0));
                            });
                        }
                        if s.title == "Body" && c.shared.body.shape == BodyShape::Own {
                            for n in 1..=RESONATORS {
                                section(ui, &format!("Resonance {n}"), |ui| {
                                    ui.push_id(n, |ui| ui.checkbox(&mut c.shared.own_mut()[n - 1].on, ""));
                                    PEAK.iter().for_each(|d| knob(ui, at, c, &mut first, &format!("body{n}.{}", d.0)));
                                });
                            }
                        }
                    }
                });
            }
            Tab::Movement => {
                let mut fx: Vec<(String, String)> = vec![];
                for (i, s) in c.fx.iter().enumerate() {
                    for (k, v) in s.effect.kind().describe().as_object().into_iter().flatten() {
                        if v.get("from").is_some() {
                            fx.push((format!("fx{}.{k}", s.id), format!("{}: {}", crate::sounds::slot_name(&c.fx, i), k.replace('_', " "))));
                        }
                    }
                }
                movement(ui, at, &mut c.motion, "Or right-click a knob to link it", |_| {}, |ui, i, to| pick_knob(ui, i, to, &fx));
            }
            Tab::Patterns => {
                let ready = || crate::strings_keys_presets::riffs().iter().map(|r| (r.name.as_str(), r.about.as_str(), &r.what)).collect();
                pattern(ui, at, &mut c.line, &mut c.patterns, ready);
            }
            Tab::Effects => {
                mixer::chain(ui, &mut c.fx, &mut self.slot, fits);
                ui.separator();
                ui.horizontal_wrapped(|ui| match c.fx.iter_mut().find(|s| s.id == self.slot) {
                    Some(s) => {
                        if !s.on {
                            ui.set_opacity(0.5);
                        }
                        ui.push_id(s.id, |ui| mixer::effect(ui, Owner::Inner(ch, s.id), &mut s.effect, &inserts));
                    }
                    None => {
                        ui.label(RichText::new("These effects belong to this instrument. Effects before, on the tab Body and amp, says how many come before the amplifier.").color(DIM));
                    }
                });
            }
        });
        ui.data_mut(|d| d.insert_temp(id, tab));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_knob_is_on_the_screen_once() {
        let mut all = Knobs::names();
        all.extend(keys::Shared::names());
        for k in &all {
            let n = SETS.iter().flat_map(|s| s.dials).filter(|d| d.0 == k).count();
            let peak = k.strip_prefix("body").is_some_and(|k| k.starts_with(|c: char| c.is_ascii_digit()));
            assert_eq!(n, !peak as usize, "{k}");
            assert!(about(k).is_some(), "{k}");
        }
        assert!(SETS.iter().flat_map(|s| s.dials).chain(&[]).all(|d| all.iter().any(|k| k == d.0)), "a knob that is none");
        for (e, amp) in [(Engine::Struck, false), (Engine::Struck, true), (Engine::Held, false), (Engine::Organ, false), (Engine::String, false)] {
            let mut c = Core::default();
            (c.knobs.sound.engine, c.shared.amp.on) = (e, amp);
            assert!(mains(&c).iter().all(|d| all.iter().any(|k| k == d.0)));
        }
        assert!(STEPPED.iter().all(|k| about(k).is_some()));
    }
}
