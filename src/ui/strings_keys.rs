//! The Strings, guitar and keys instrument on the screen, one tab at a time. Every knob is in one list, which also
//! names them for links.

use super::face::{self, Form, cards, cells, check, mix, named, note, title, title_on};
use super::shared::{round, *};
use super::widgets::*;
use super::*;
use crate::bass::fits;
use crate::measured::{Body, Breath};
use crate::motion::{Link, MAX_LINKS, Source};
use crate::strings_keys::{self as keys, linkable, *};
use std::f32::consts::PI;

type Core = StringsKeys;
type Fmt = fn(f32) -> String;
type Dial = (&'static str, &'static str, Fmt);

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Main,
    Sound,
    Playing,
    Body,
    Movement,
    Patterns,
    Effects,
}
/// A menu or a box to tick, and how wide it is at least.
type Item = (f32, fn(&mut Ui, &mut Core));
/// One card of knobs: where it is, its title, the switch before it, what stands before its knobs, and the knobs.
struct Set {
    tab: Tab,
    title: &'static str,
    on: Option<fn(&mut Core) -> &mut bool>,
    first: &'static [Item],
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

fn plays(c: &Core, a: Art) -> bool {
    c.knobs.play.switches || c.knobs.play.articulation == a || c.knobs.play.hard_articulation == a
}

const SETS: &[Set] = &[
    // Struck
    Set { tab: Tab::Sound, title: "What is hit or plucked", on: None, first: &[
        (80.0, |ui, c| _ = named(ui, " ", |ui| check(ui, &mut c.knobs.struck.let_ring, "Rings on")).on_hover_text("Goes on after the note ends, as bells do")),
    ], dials: &[
        ("struck.tone", "Brightness", pct), ("struck.ring", "Ring", times), ("struck.damping", "Damping", pct), ("struck.knock", "Knock", times),
        ("struck.position", "Position", pct), ("struck.velocity", "Touch", pct), ("struck.attack", "Fade-in", secs), ("struck.release", "Release", secs),
    ] },
    Set { tab: Tab::Sound, title: "Its strings", on: None, first: &[], dials: &[
        ("struck.tune", "Tuning", semis), ("struck.detune", "Two strings", cents), ("struck.octave", "Octave string", pct), ("struck.stretch", "Overtones", signed_pct),
        ("struck.width", "Width", pct), ("struck.human", "Human", pct), ("struck.level", "Volume", times),
    ] },
    Set { tab: Tab::Sound, title: "Movement and distortion of each note", on: None, first: &[], dials: &[
        ("struck.vibrato", "Vibrato", cents), ("struck.vib_rate", "Speed", hz2), ("struck.trem_depth", "Side to side", pct), ("struck.trem_rate", "Speed", hz2),
        ("struck.bend", "Starts at", semis), ("struck.bend_time", "Slides for", secs), ("struck.roll", "Hits again", per_sec),
        ("struck.drive", "Drive", pct), ("struck.amp", "Small amp", pct), ("struck.wah", "Wah", pct),
    ] },
    // Held
    Set { tab: Tab::Sound, title: "What is bowed, blown or sung", on: None, first: &[], dials: &[
        ("held.dynamics", "Power", pct), ("held.tone", "Brightness", pct), ("held.attack", "Start", times), ("held.accent", "Accent", pct), ("held.swell", "Swell", secs),
        ("held.release", "Release", secs), ("held.breath", "Breath, bow", times), ("held.chiff", "Start noise", times),
    ] },
    Set { tab: Tab::Sound, title: "Who plays", on: None, first: &[], dials: &[
        ("held.players", "Players", copies), ("held.spread", "Out of tune", cents), ("held.width", "Width", pct), ("held.human", "Human", pct),
        ("held.octave", "Octave below", pct), ("held.tune", "Tuning", semis), ("held.level", "Volume", times),
    ] },
    Set { tab: Tab::Sound, title: "Movement of each note", on: None, first: &[], dials: &[
        ("held.vibrato", "Vibrato", cents), ("held.vib_rate", "Speed", hz2), ("held.vib_delay", "Comes in", secs), ("held.scoop", "Slides up", semis), ("held.scoop_time", "Slides for", secs),
        ("held.tremolo", "Tremolo", pct), ("held.trem_rate", "Speed", hz2), ("held.growl", "Growl", pct), ("held.drive", "Drive", pct),
    ] },
    // Organ
    Set { tab: Tab::Sound, title: "Drawbars: how loud each pipe is", on: None, first: &[], dials: &[
        ("organ.bar_16", "16'", bar), ("organ.bar_5", "5 1/3'", bar), ("organ.bar_8", "8'", bar), ("organ.bar_4", "4'", bar), ("organ.bar_2_23", "2 2/3'", bar),
        ("organ.bar_2", "2'", bar), ("organ.bar_1_35", "1 3/5'", bar), ("organ.bar_1_13", "1 1/3'", bar), ("organ.bar_1", "1'", bar),
    ] },
    Set { tab: Tab::Sound, title: "Start and end of a note", on: None, first: &[
        (66.0, |ui, c| _ = named(ui, " ", |ui| check(ui, &mut c.knobs.organ.third, "Third")).on_hover_text("The ping plays the third harmonic instead of the second")),
    ], dials: &[
        ("organ.percussion", "Ping", pct), ("organ.perc_decay", "Ping length", secs), ("organ.click", "Key click", pct), ("organ.attack", "Fade-in", secs), ("organ.release", "Release", secs),
    ] },
    Set { tab: Tab::Sound, title: "Its own speaker and tone", on: None, first: &[
        (60.0, |ui, c| _ = named(ui, " ", |ui| check(ui, &mut c.knobs.organ.fast, "Fast")).on_hover_text("The speaker turns fast instead of slowly")),
    ], dials: &[
        ("organ.rotor", "Turning", pct), ("organ.slow_rate", "Slow", hz2), ("organ.fast_rate", "Fast", hz2), ("organ.vibrato", "Vibrato", pct),
        ("organ.tone", "Brightness", pct), ("organ.drive", "Drive", pct), ("organ.level", "Volume", times),
    ] },
    // String
    Set { tab: Tab::Sound, title: "The string", on: None, first: &[
        (72.0, |ui, c| _ = named(ui, " ", |ui| check(ui, &mut c.knobs.string.odd, "Hollow")).on_hover_text("Only odd overtones, like a clarinet or a closed pipe")),
    ], dials: &[
        ("string.decay", "Ring", secs), ("string.high_decay", "Treble rings", secs), ("string.high_from", "Treble is", hz), ("string.steep", "Steepness", pct),
        ("string.stiff", "Stiffness", cents), ("string.tension", "Tension", cents), ("string.buzz", "Buzz", pct), ("string.release", "Release", secs), ("string.level", "Volume", dbs),
    ] },
    Set { tab: Tab::Sound, title: "The second string", on: None, first: &[
        (72.0, |ui, c| _ = named(ui, " ", |ui| check(ui, &mut c.knobs.string.odd_2, "Hollow")).on_hover_text("Only odd overtones, like a clarinet or a closed pipe")),
    ], dials: &[
        ("string.mix", "1 or 2", pct), ("string.couple", "Shake each other", pct), ("string.ratio_2", "Times pitch", times), ("string.detune_2", "Out of tune", cents),
        ("string.decay_2", "Ring", secs), ("string.high_decay_2", "Treble rings", secs), ("string.apart", "Apart", pct),
    ] },
    Set { tab: Tab::Sound, title: "What drives it: pluck, bow or breath", on: None, first: &[], dials: &[
        ("string.pluck", "Pluck", level_db), ("string.at", "Where", pct), ("string.noise", "Noise", level_db), ("string.noise_rate", "Grain", hz),
        ("string.push_attack", "Attack", secs), ("string.push_decay", "Decay", secs), ("string.push_sustain", "Sustain", pct), ("string.push_drive", "Drive", off_db),
    ] },
    Set { tab: Tab::Sound, title: "Softness of the pick: filters on what drives it", on: None, first: &[], dials: &[
        ("string.high_cut", "High cut", hz), ("string.high_cut_ring", "Emphasis", pct), ("string.high_cut_env", "Opens by", octaves), ("string.high_cut_attack", "Attack", secs),
        ("string.high_cut_decay", "Decay", secs), ("string.high_cut_sustain", "Sustain", pct), ("string.high_cut_velocity", "Touch", octaves),
        ("string.low_cut", "Low cut", cut_hz), ("string.low_cut_ring", "Emphasis", pct),
    ] },
    // For all
    Set { tab: Tab::Sound, title: "Pickup", on: None, first: &[
        (110.0, |ui, c| named(ui, "Coil", |ui| choose(ui, "coil", &mut c.knobs.pickup.coil, Coil::ALL, Coil::label))),
        (86.0, |ui, c| _ = named(ui, " ", |ui| check(ui, &mut c.knobs.pickup.fixed, "Stays put")).on_hover_text("As on a real guitar. Off, it moves with the finger and every key has the same colour")),
    ], dials: &[
        ("pickup.position", "Position", pct), ("pickup.mix", "Hollow", signed_pct), ("pickup.feedback", "Round again", signed_pct), ("pickup.tone", "Tone knob", pct),
    ] },
    Set { tab: Tab::Sound, title: "Volume of each note", on: None, first: &[
        (100.0, |ui, c| _ = ui.scope(|ui| named(ui, "Colour", |ui| character(ui, "tone character", &mut c.knobs.sound.tone_character))).response.on_hover_text("The character of each note. The one above sets all three")),
    ], dials: &[
        ("level", "Volume", dbs), ("tune", "Tuning", semis), ("attack", "Attack", secs), ("decay", "Decay", secs), ("sustain", "Sustain", pct), ("velocity", "Velocity", pct),
    ] },
    Set { tab: Tab::Sound, title: "Across the keyboard", on: None, first: &[], dials: &[
        ("key_spread", "Left to right", pct), ("key_stretch", "Stretch tuning", cents), ("key_mistune", "Out of tune", cents), ("key_even", "Even ring", pct), ("key_soften", "Soft highs", pct),
    ] },
    // Playing
    Set { tab: Tab::Playing, title: "Chords and strumming", on: None, first: &[
        (120.0, |ui, c| named(ui, "Notes together", |ui| choose(ui, "style", &mut c.knobs.play.style, keys::Style::ALL, keys::Style::label))),
        (120.0, |ui, c| named(ui, "One key plays", |ui| choose(ui, "chord", &mut c.knobs.play.chord, Chord::ALL, Chord::label))),
        (120.0, |ui, c| named(ui, "Strings", |ui| choose(ui, "tuning", &mut c.knobs.play.tuning, Tuning::ALL, Tuning::label))),
        (100.0, |ui, c| named(ui, "Hand goes", |ui| choose(ui, "stroke", &mut c.knobs.play.stroke, keys::Stroke::ALL, keys::Stroke::label))),
        (146.0, |ui, c| _ = named(ui, " ", |ui| check(ui, &mut c.knobs.play.one_per_string, "One note per string")).on_hover_text("A new note on a string stops the last")),
    ], dials: &[
        ("play.home", "Key of song", home), ("play.fret", "Lowest fret", whole), ("play.strum", "Strum", secs), ("play.strum_even", "Slows down", signed_pct), ("play.up_softer", "Up is softer", pct),
    ] },
    Set { tab: Tab::Playing, title: "How notes are played", on: None, first: &[
        (110.0, |ui, c| named(ui, "Usually", |ui| choose(ui, "art", &mut c.knobs.play.articulation, Art::ALL, Art::label))),
        (110.0, |ui, c| _ = ui.scope(|ui| named(ui, "Hard notes", |ui| choose(ui, "hard art", &mut c.knobs.play.hard_articulation, Art::ALL, Art::label))).response.on_hover_text("How notes at least as hard as Hard from are played")),
        (128.0, |ui, c| _ = named(ui, " ", |ui| check(ui, &mut c.knobs.play.switches, "Keys choose it")).on_hover_text("Twelve keys that make no sound switch between the ways to play")),
    ], dials: &[("play.hard_from", "Hard from", pct), ("play.switch_key", "First key", key)] },
    Set { tab: Tab::Playing, title: "Ways to play: their settings", on: None, first: &[], dials: &[
        ("play.mute", "Palm mute", pct), ("play.harmonic", "Which harmonic", whole), ("play.slide_from", "Slides from", semis),
        ("play.tremolo_rate", "Tremolo strokes", per_sec), ("play.swell_time", "Swell takes", secs), ("play.fall_by", "Falls by", semis),
    ] },
    Set { tab: Tab::Playing, title: "Keys", on: None, first: &[
        (110.0, |ui, c| named(ui, "Notes together", |ui| choose(ui, "voicing", &mut c.knobs.sound.voicing, Voicing::ALL, Voicing::label))),
        (110.0, |ui, c| _ = named(ui, " ", |ui| check(ui, &mut c.knobs.sound.glide_always, "Always slide")).on_hover_text("Also between notes that do not overlap")),
        (60.0, |ui, c| _ = named(ui, " ", |ui| check(ui, &mut c.knobs.play.latch, "Hold")).on_hover_text("Notes go on until the next ones begin")),
    ], dials: &[
        ("voices", "Voices", whole), ("length", "Length", pct), ("pedal", "Pedal", pct), ("glide", "Slide", secs), ("glide_by_distance", "By distance", pct), ("glide_touch", "Hard is faster", pct),
        ("vibrato", "Vibrato", cents), ("vibrato_rate", "Speed", hz2), ("vibrato_delay", "Comes in", secs), ("accent", "Accent", pct), ("sweep_pitch", "Sweep pitch", semis), ("sweep_round", "Way back", pct),
    ] },
    Set { tab: Tab::Playing, title: "Noises of the hands", on: None, first: &[], dials: &[
        ("play.pick_noise", "Pick", level_db), ("play.fret_noise", "Frets", level_db), ("play.slide_noise", "Squeak", level_db), ("play.release_noise", "Letting go", level_db),
    ] },
    Set { tab: Tab::Playing, title: "Small differences between notes", on: None, first: &[], dials: &[
        ("play.human_time", "Time", secs), ("play.human_pitch", "Pitch", cents), ("play.human_loud", "Strength", pct),
    ] },
    Set { tab: Tab::Playing, title: "A second player", on: None, first: &[], dials: &[
        ("play.double_level", "Volume", level_db), ("play.double_time", "Late by", secs), ("play.double_pitch", "Out of tune", cents), ("play.double_width", "Apart", pct),
    ] },
    Set { tab: Tab::Playing, title: "A second voice", on: None, first: &[], dials: &[("play.harmony_level", "Volume", level_db), ("play.harmony", "Interval", semis)] },
    // Body and amplifier
    Set { tab: Tab::Body, title: "Body", on: None, first: &[
        (130.0, |ui, c| named(ui, "Shape", |ui| choose(ui, "shape", &mut c.shared.body.shape, BodyShape::ALL, BodyShape::label))),
        (96.0, |ui, c| take_apart(ui, c)),
    ], dials: &[("body.mix", "Amount", pct), ("body.size", "Size", times), ("body.ring", "Ring", times)] },
    Set { tab: Tab::Body, title: "Strings that ring along", on: None, first: &[
        (130.0, |ui, c| named(ui, "Which", |ui| choose(ui, "sympathy", &mut c.shared.sympathy.strings, Sympathy::ALL, Sympathy::label))),
        (150.0, |ui, c| _ = named(ui, " ", |ui| check(ui, &mut c.shared.sympathy.with_pedal, "Only with the pedal"))),
    ], dials: &[("sympathy.level", "Volume", level_db), ("sympathy.decay", "Ring", secs), ("sympathy.bright", "Brightness", pct)] },
    Set { tab: Tab::Body, title: "Wah pedal", on: Some(|c| &mut c.shared.wah.on), first: &[
        (100.0, |ui, c| named(ui, "Character", |ui| character(ui, "filter character", &mut c.knobs.sound.filter_character))),
    ], dials: &[
        ("wah.position", "Foot", pct), ("wah.touch", "By loudness", signed_pct), ("wah.wave", "Wobble", pct), ("wah.rate", "Speed", hz2), ("wah.sharp", "Sharpness", pct), ("wah.mix", "Mix", pct),
    ] },
    Set { tab: Tab::Body, title: "Talk box and ring modulator", on: Some(|c| &mut c.shared.talk.on), first: &[], dials: &[("talk.mouth", "Mouth", pct), ("talk.vowel", "Vowel", pct), ("talk.ring", "Ring", pct), ("talk.ring_hz", "Its pitch", hz2)] },
    Set { tab: Tab::Body, title: "Amplifier", on: Some(|c| &mut c.shared.amp.on), first: &[
        (160.0, |ui, c| named(ui, "Kind", |ui| choose(ui, "amp", &mut c.shared.amp.kind, AmpKind::ALL, AmpKind::label))),
        (100.0, |ui, c| named(ui, "Character", |ui| character(ui, "drive character", &mut c.knobs.sound.drive_character))),
    ], dials: &[
        ("amp.gate", "Gate", gate_db), ("amp.drive", "Drive", dbs), ("amp.bass", "Bass", dbs), ("amp.middle", "Middle", dbs), ("amp.treble", "Treble", dbs), ("amp.presence", "Presence", dbs),
        ("amp.power", "Last stage", off_db), ("amp.sag", "Sag", pct), ("amp.fx_before", "Effects before", whole), ("amp.level", "Volume", dbs),
    ] },
    Set { tab: Tab::Body, title: "Loudspeaker", on: None, first: &[(170.0, |ui, c| named(ui, "Box", |ui| choose(ui, "cabinet", &mut c.shared.amp.cabinet, Cabinet::ALL, Cabinet::label)))], dials: &[("amp.microphone", "Microphone", pct)] },
    Set { tab: Tab::Body, title: "Feedback: held notes howl", on: None, first: &[], dials: &[("amp.howl", "Howl", pct), ("amp.howl_overtone", "Overtone", whole), ("amp.howl_rise", "Grows for", secs)] },
    Set { tab: Tab::Body, title: "Turning speaker", on: Some(|c| &mut c.shared.rotary.on), first: &[
        (60.0, |ui, c| _ = named(ui, " ", |ui| check(ui, &mut c.shared.rotary.fast, "Fast"))),
    ], dials: &[
        ("rotary.speed", "Slow or fast", pct), ("rotary.slow_rate", "Slow", hz2), ("rotary.fast_rate", "Fast", hz2), ("rotary.ramp", "Changes for", secs), ("rotary.depth", "Depth", pct),
        ("rotary.split", "Split", hz), ("rotary.width", "Width", pct), ("rotary.mix", "Mix", pct),
    ] },
];
/// How the cards stand, row by row, for what sounds now: the titles and how wide each is.
type Row = &'static [(&'static str, f32)];
fn rows(tab: Tab, c: &Core) -> Vec<Row> {
    let own: &[Row] = match (tab, c.knobs.sound.engine) {
        (Tab::Sound, Engine::Struck) => &[&[("What is hit or plucked", 1.2), ("Its strings", 1.0)], &[("Movement and distortion of each note", 1.0)]],
        (Tab::Sound, Engine::Held) => &[&[("What is bowed, blown or sung", 1.0), ("Who plays", 1.0)], &[("Movement of each note", 1.0)]],
        (Tab::Sound, Engine::Organ) => &[&[(DRAWBARS, 1.0)], &[("Start and end of a note", 1.0), ("Its own speaker and tone", 1.3)]],
        (Tab::Sound, Engine::String) => &[&[("The string", 1.15), ("The second string", 1.0)], &[("What drives it: pluck, bow or breath", 1.0), ("Softness of the pick: filters on what drives it", 1.15)]],
        (Tab::Playing, _) => &[
            &[("Chords and strumming", 1.5), ("How notes are played", 1.0)],
            &[("Keys", 1.5), ("Ways to play: their settings", 1.0)],
            &[("Noises of the hands", 1.2), ("Small differences between notes", 1.0), ("A second player", 1.2), ("A second voice", 0.7)],
        ],
        (Tab::Body, _) => &[
            &[("Body", 1.0), ("Strings that ring along", 1.15), ("Wah pedal", 1.15), ("Talk box and ring modulator", 0.9)],
            &[("Amplifier", 1.5), ("Turning speaker", 1.0)],
            &[("Loudspeaker", 1.0), ("Feedback: held notes howl", 1.0)],
        ],
        _ => &[],
    };
    let mut all = own.to_vec();
    if tab == Tab::Sound {
        all.push(&[("Pickup", 1.0), ("Volume of each note", 1.1), ("Across the keyboard", 1.0)]);
    }
    all
}
const DRAWBARS: &str = "Drawbars: how loud each pipe is";
/// Whether a knob does something as the others stand.
fn used(c: &Core, name: &str) -> bool {
    let (p, s) = (&c.knobs.play, &c.shared);
    match name {
        "play.mute" => plays(c, Art::Muted),
        "play.harmonic" => plays(c, Art::Harmonic),
        "play.slide_from" => plays(c, Art::SlideIn),
        "play.tremolo_rate" => plays(c, Art::Tremolo),
        "play.swell_time" => plays(c, Art::Swell),
        "play.fall_by" => plays(c, Art::Fall),
        "play.double_time" | "play.double_pitch" | "play.double_width" => p.double_level > -60.0,
        "play.harmony" => p.harmony_level > -60.0,
        "play.home" => p.chord == Chord::Scale,
        "play.fret" => p.style == keys::Style::Guitar,
        "play.switch_key" => p.switches,
        "sympathy.decay" | "sympathy.bright" => s.sympathy.level > -60.0,
        "wah.rate" => s.wah.wave > 0.0,
        "pickup.tone" => c.knobs.pickup.coil != Coil::None,
        _ => true,
    }
}
fn take_apart(ui: &mut Ui, c: &mut Core) {
    let was = c.shared.body.shape;
    let b = named(ui, " ", |ui| ui.add_enabled(was != BodyShape::Own, Button::new("Take it apart")));
    if b.on_hover_text("Makes its eight resonances your own, to change each of them").clicked() {
        c.shared.take_shape(was);
    }
}
fn card(ui: &mut Ui, at: Place, c: &mut Core, start: &mut Core, s: &Set) {
    match s.on {
        Some(on) => _ = title_on(ui, on(c), s.title),
        None => _ = title(ui, s.title),
    }
    if s.title == DRAWBARS {
        return cells(ui, Form::Fader(104.0), s.dials.len(), |ui, i| knob(ui, at, c, start, s.dials[i].0));
    }
    let n = s.first.len();
    let least: Vec<f32> = s.first.iter().map(|f| f.0).chain(s.dials.iter().map(|d| (d.1.len() as f32 * 7.0 + 4.0).max(64.0))).collect();
    mix(ui, &least, |ui, i| {
        if i < n {
            return (s.first[i].1)(ui, c);
        }
        let name = s.dials[i - n].0;
        ui.add_enabled_ui(used(c, name), |ui| knob(ui, at, c, start, name));
    });
}

/// The knobs that matter most for what sounds now. They come first, and are in their own groups too.
pub fn mains(c: &Core) -> &'static [Dial] {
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
    (Tab::Main, "Main", "How it sounds right now, and the knobs that matter most"),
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
            for (tab, name, _) in &TABS[1..4] {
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

impl App {
    pub fn strings_keys(&mut self, ui: &mut Ui) {
        let ch = self.channel;
        let inserts: Vec<String> = self.project.inserts.iter().map(|i| i.name.clone()).collect();
        if !matches!(self.project.channels.get(ch).map(|c| &c.instrument), Some(Instrument::StringsKeys(_))) {
            return;
        }
        let (all, now) = self.ready_sounds();
        let about = now.map_or("", |i| &*all[i].about);
        let track = self.project.channels[ch].name.clone();
        let Instrument::StringsKeys(c) = &mut self.project.channels[ch].instrument else { return };
        let id = Id::unique(("strings keys look", ch));
        let mut tab = ui.data(|d| d.get_temp::<Tab>(id)).unwrap_or_default();
        face::dress(ui, face::STRINGS);
        let to = face::head(ui, face::STRINGS, Some(&track), id, c, &large::picks(&all), now, |_, _| {});
        face::tabs(ui, &mut tab, TABS, |ui| {
            if let Some(x) = face::characters(ui, c.character(), "Character") {
                c.set_character(x);
            }
        });
        let at = Place { ch, head: "" };
        if let Some((to, from)) = take_link(ui.ctx())
            && c.motion.links.len() < MAX_LINKS
            && linkable(&to)
        {
            c.motion.links.push(Link { from, by: Source::Always, to, amount: 0.2 });
        }
        face::page(ui, ("strings keys", tab as u8), false, |ui| match tab {
            Tab::Main => {
                engines(ui, c);
                sounding(ui, c, about);
                let mut start = Core::default();
                cards(ui, &[1.0], |ui, _| {
                    ui.push_id("main", |ui| {
                        let list = mains(c);
                        cells(ui, Form::Dial(76.0), list.len(), |ui, i| dial_of(ui, at, c, &mut start, list[i].0, list[i].1, list[i].2));
                    });
                });
                cards(ui, &[1.0], |ui, _| {
                    title(ui, "Macros: one that turns several");
                    cells(ui, Form::Field, crate::motion::MACROS, |ui, i| macro_of(ui, at, &mut c.motion, i, false));
                });
            }
            Tab::Sound | Tab::Playing | Tab::Body => {
                let mut start = Core::default();
                match tab {
                    Tab::Sound => {
                        engines(ui, c);
                        overtones(ui, c);
                    }
                    Tab::Playing => strummed(ui, c),
                    _ => {
                        resonances(ui, c);
                        if c.shared.body.shape == BodyShape::Own {
                            own(ui, at, c, &mut start);
                        }
                    }
                }
                for row in rows(tab, c) {
                    let weights: Vec<f32> = row.iter().map(|r| r.1).collect();
                    cards(ui, &weights, |ui, i| {
                        if let Some(s) = SETS.iter().find(|s| s.title == row[i].0) {
                            ui.push_id(s.title, |ui| card(ui, at, c, &mut start, s));
                        }
                    });
                }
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
                movement(ui, at, &mut c.motion, "Or right-click a knob to link it", None, |ui, i, to| pick_knob(ui, i, to, &fx));
            }
            Tab::Patterns => {
                let ready = || crate::strings_keys_presets::riffs().iter().map(|r| (r.name.as_str(), r.about.as_str(), &r.what)).collect();
                pattern(ui, at, &mut c.line, &mut c.patterns, ready);
            }
            Tab::Effects => {
                let hint = "These effects belong to this instrument. Effects before, on the tab Body and amp, says how many come before the amplifier.";
                effects(ui, &mut c.fx, &mut self.slot, fits, hint, |s| Owner::Inner(ch, s), &inserts, |_| {});
            }
        });
        ui.data_mut(|d| d.insert_temp(id, tab));
        if let Some(i) = to {
            self.use_sound(all[i]);
        }
    }
}

/// What makes the sound, and which instrument of that kind.
fn engines(ui: &mut Ui, c: &mut Core) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Sound from").color(DIM));
        let s = &mut c.knobs.sound;
        if let Some(e) = face::segments(ui, Some(s.engine), Engine::ALL, Engine::label) {
            s.engine = e;
        }
        match s.engine {
            Engine::Struck => {
                let now = &mut c.knobs.struck.body;
                ComboBox::from_id_salt("body").width(170.0).height(420.0).selected_text(measured(now.name())).show_ui(ui, |ui| {
                    Body::all().for_each(|b| _ = ui.selectable_value(now, b, measured(b.name())));
                }).response.on_hover_text("What is hit or plucked");
            }
            Engine::Held => {
                let now = &mut c.knobs.held.body;
                ComboBox::from_id_salt("breath").width(170.0).height(420.0).selected_text(measured(now.name())).show_ui(ui, |ui| {
                    Breath::all().for_each(|b| _ = ui.selectable_value(now, b, measured(b.name())));
                }).response.on_hover_text("What is bowed, blown or sung");
            }
            _ => {}
        }
    });
}
/// The name of a measured instrument as people would write it.
fn measured(name: &str) -> String {
    let name = match name {
        "grand2" => "second grand piano",
        "grand" => "grand piano",
        "upright" => "upright piano",
        "eguitar" => "electric guitar",
        "steel" => "steel-string guitar",
        "nylon" => "nylon-string guitar",
        "jazz" => "jazz guitar",
        "bass" => "fingered bass",
        "pick_bass" => "picked bass",
        "upright_bass" => "double bass, plucked",
        "basses" => "double basses",
        "vibes" => "vibraphone",
        "glock" => "glockenspiel",
        n => n,
    };
    let name = name.replace('_', " ").replace("spic ", "short ").replace("pizz ", "plucked ").replace(" sax", " saxophone");
    let mut c = name.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}
const FRETS: [&str; 12] = ["steel", "nylon", "eguitar", "jazz", "ukulele", "banjo", "bass", "pick_bass", "upright_bass", "sitar", "strumstick", "zither"];
const BARS: [&str; 7] = ["marimba", "vibes", "xylophone", "glock", "bells", "kalimba", "mbira"];

/// A picture in a design of 1000 by 300, stretched over the place there is.
struct Stage {
    r: Rect,
    p: Painter,
}
impl Stage {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.r.min + vec2(x / 1000.0 * self.r.width(), y / 300.0 * self.r.height())
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32, c: Color32) {
        self.p.rect_filled(Rect::from_min_max(self.at(x, y), self.at(x + w, y + h)), 0.0, c);
    }
    fn line(&self, a: (f32, f32), b: (f32, f32), wide: f32, c: Color32) {
        self.p.line_segment([self.at(a.0, a.1), self.at(b.0, b.1)], eframe::egui::Stroke::new(wide, c));
    }
    /// Fills between two lines.
    fn ribbon(&self, a: &[Pos2], b: &[Pos2], c: Color32) {
        let mut m = Mesh::default();
        for (i, (p, q)) in a.iter().zip(b).enumerate() {
            m.colored_vertex(*p, c);
            m.colored_vertex(*q, c);
            if i > 0 {
                let k = i as u32 * 2;
                m.add_triangle(k - 2, k - 1, k);
                m.add_triangle(k - 1, k, k + 1);
            }
        }
        self.p.add(epaint::Shape::mesh(m));
    }
    fn words(&self, top: &str, left: &str, right: &str) {
        note(&self.p, self.r.left_top() + vec2(14.0, 8.0), Align2::LEFT_TOP, top);
        note(&self.p, self.r.left_bottom() + vec2(14.0, -8.0), Align2::LEFT_BOTTOM, left);
        note(&self.p, self.r.right_bottom() - vec2(14.0, 8.0), Align2::RIGHT_BOTTOM, right);
    }
    /// A string that swings between two points, pushed at `pluck` of its length. `wide` is how far it swings and `thick`
    /// how thick it is, both in points.
    fn string(&self, a: Pos2, b: Pos2, pluck: f32, tone: f32, wide: f32, thick: f32) {
        const N: usize = 60;
        let part = |n: usize| (n as f32 * PI * pluck).sin() / (n * n) as f32 * if n < 2 { 1.0 } else { 0.5 + tone };
        let sum = |u: f32, turn: Option<f32>| (1..=10).map(|n| {
            let y = part(n) * (n as f32 * PI * u).sin();
            turn.map_or(y.abs(), |t| y * (n as f32 * t).cos())
        }).sum::<f32>();
        let most = (0..=N).map(|i| sum(i as f32 / N as f32, None)).fold(1e-6, f32::max);
        let side = (b - a).normalized().rot90();
        let place = |u: f32, y: f32| a + (b - a) * u + side * y / most * wide;
        let all = |f: &dyn Fn(f32) -> f32| (0..=N).map(|i| i as f32 / N as f32).map(|u| place(u, f(u))).collect::<Vec<_>>();
        self.ribbon(&all(&|u| sum(u, None)), &all(&|u| -sum(u, None)), INK.gamma_multiply(0.26));
        // From the bridge, which is at the end.
        self.p.add(epaint::Shape::line(all(&|u| sum(u, Some(0.7))), eframe::egui::Stroke::new(thick, INK)));
    }
}
fn stage(ui: &mut Ui, least: f32) -> (Stage, Response) {
    let (wide, high, c) = (ui.available_width(), face::tall(ui, least), face::color(ui));
    let (r, resp, p) = face::stage(ui, wide, high, c);
    face::picture_ends(ui, r.bottom());
    (Stage { r, p }, resp)
}
/// Where it is hit or plucked, and how bright it is.
fn touch(c: &Core) -> (f32, f32) {
    let s = &c.knobs.string;
    if c.knobs.sound.engine == Engine::String {
        (s.at, (s.high_cut / 30.0).ln() / (20000.0f32 / 30.0).ln())
    } else {
        // Exactly 0 is where the real one is.
        let at = c.knobs.struck.position;
        (if at > 0.0 { at.max(0.03) } else { 0.16 }, c.knobs.struck.tone)
    }
}
/// The open strings that fit what is plucked.
fn strings_of(c: &Core) -> PlaySettings {
    let p = c.knobs.play;
    let guess = match c.knobs.struck.body.name() {
        _ if p.style == keys::Style::Guitar || p.tuning != Tuning::Guitar => p.tuning,
        "bass" | "pick_bass" | "upright_bass" => Tuning::Bass,
        "ukulele" => Tuning::Ukulele,
        "banjo" => Tuning::Banjo,
        "sitar" => Tuning::Sitar,
        _ => p.tuning,
    };
    PlaySettings { tuning: guess, ..p }
}

/// What sounds: each string, pipe or player, and where it is played.
fn sounding(ui: &mut Ui, c: &Core, about: &str) {
    let (s, resp) = stage(ui, 190.0);
    let (pluck, tone) = touch(c);
    let k = &c.knobs;
    let pale = INK.gamma_multiply(0.26);
    let body = k.struck.body.name();
    let px = s.r.height() / 300.0;
    let (x0, x1) = (70.0, 930.0);
    match k.sound.engine {
        Engine::Struck if FRETS.contains(&body) => {
            let play = strings_of(c);
            let held = crate::dsp::strings_keys::fingers(&play);
            let n = held.len();
            let fret = |f: f32| x0 + (x1 - x0) * (1.0 - (-f / 12.0).exp2());
            let gap = 196.0 / (n.max(2) - 1) as f32;
            for f in 1..=12 {
                s.line((fret(f as f32), 46.0), (fret(f as f32), 262.0), 2.0, INK.gamma_multiply(0.28));
            }
            for (i, h) in held.iter().enumerate() {
                let y = 250.0 - i as f32 * gap;
                let thick = (3.2 - i as f32 * 0.4).max(1.2);
                let Some(f) = *h else {
                    s.line((x0, y), (x1, y), 1.0, INK.gamma_multiply(0.45));
                    dot(&s, s.at(42.0, y), "\u{d7}");
                    continue;
                };
                let from = if f > 0 { fret(f as f32) } else { x0 };
                s.line((x0, y), (from, y), thick * 0.7, INK);
                s.string(s.at(from, y), s.at(x1, y), pluck, tone, gap * 0.4 * px, thick);
                if f > 0 {
                    dot(&s, s.at((fret(f as f32) + fret(f as f32 - 1.0)) / 2.0, y), &f.to_string());
                }
            }
            s.rect(x0 - 5.0, 46.0, 6.0, 216.0, INK);
            s.rect(x1 - 3.0, 46.0, 6.0, 216.0, INK);
            s.rect(x1 - (x1 - x0) * pluck - 3.0, 40.0, 6.0, 228.0, TEXT);
            let coil = k.pickup.coil != Coil::None;
            if coil {
                s.rect(x1 - (x1 - x0) * k.pickup.position - 8.0, 44.0, 16.0, 220.0, TEXT);
            }
            let what = if coil { "Ivory: where it is plucked, and the pickup" } else { "Ivory: where it is plucked" };
            s.words(about, &format!("Example: a chord on A, {} of {n} strings sound", held.iter().flatten().count()), what);
        }
        Engine::Struck => {
            let bars = BARS.contains(&body);
            s.rect(50.0, 250.0, 900.0, 7.0, INK);
            for i in 0..25 {
                let (x, top) = (70.0 + i as f32 * 36.0, 46.0 + i as f32 * 6.0);
                let on = [0, 3, 7, 12, 15, 19].contains(&i);
                let hit = top + (250.0 - top) * pluck;
                if bars {
                    s.rect(x - 13.0, top, 26.0, 200.0 - (top - 46.0) * 0.9, if on { INK } else { pale });
                } else if on {
                    s.string(s.at(x, top), s.at(x, 250.0), pluck, tone, 14.0 / 1000.0 * s.r.width(), 3.0);
                } else {
                    s.line((x, top), (x, 250.0), 1.5, INK.gamma_multiply(0.45));
                }
                if on {
                    s.rect(x - 9.0, hit - 5.0, 18.0, 10.0, TEXT);
                }
            }
            if !bars {
                s.p.line_segment([s.at(50.0, 40.0), s.at(950.0, 194.0)], eframe::egui::Stroke::new(7.0 * px, INK));
            }
            s.words(about, "Example: six notes held", "Ivory: where it is struck or plucked");
        }
        Engine::String => {
            let g = &k.string;
            let two = g.mix > 0.01;
            for (y, loud) in [(if two { 104.0 } else { 154.0 }, 1.0 - g.mix * 0.6), (214.0, 0.4 + g.mix * 0.6)].into_iter().take(1 + two as usize) {
                s.string(s.at(x0, y), s.at(x1, y), pluck, tone, (if two { 44.0 } else { 84.0 } * loud + 6.0) * px, 4.0);
            }
            s.rect(x0 - 5.0, 44.0, 6.0, 218.0, INK);
            s.rect(x1 - 3.0, 44.0, 6.0, 218.0, INK);
            s.rect(x1 - (x1 - x0) * pluck - 3.0, 36.0, 6.0, 234.0, TEXT);
            let what = if g.pluck <= -60.0 { "Ivory: where the bow or breath meets it" } else { "Ivory: where it is plucked" };
            s.words(about, if two { "The first string above, the second below" } else { "One string" }, what);
        }
        Engine::Organ => {
            const LONG: [f32; 9] = [1.0, 0.84, 0.78, 0.66, 0.58, 0.52, 0.46, 0.42, 0.38];
            for (i, v) in drawbars(c).iter().enumerate() {
                let (x, h) = (112.0 + i as f32 * 90.0, 212.0 * LONG[i]);
                s.rect(x, 260.0 - h, 54.0, h, pale);
                s.rect(x, 260.0 - h * v, 54.0, h * v, INK);
                s.rect(x + 12.0, 224.0, 30.0, 7.0, TEXT);
            }
            s.rect(90.0, 260.0, 820.0, 6.0, INK);
            s.words(about, "Nine pipes, each as loud as its drawbar", "The longest is the lowest");
        }
        Engine::Held => {
            let h = &k.held;
            let n = h.players.round().max(1.0) as usize;
            let shown = n.min(8);
            let rnd = |i: f32| ((i * 12.9898).sin() * 43758.547).fract().abs();
            let start = (0.04 * h.attack).clamp(0.002, 0.35);
            for i in 0..shown {
                let y = 152.0 + (i as f32 - (shown - 1) as f32 / 2.0) * (206.0 / (shown as f32).max(2.2));
                let high = 46f32.min(96.0 / (shown as f32 * 0.72).max(1.0));
                let env = |u: f32| (u / start).min(1.0) * (0.55 + 0.45 * h.dynamics) * ((1.0 - u) * 10.0).min(1.0);
                let blob = |f: &dyn Fn(f32) -> f32, c: Color32| {
                    let side = |by: f32| (0..=300).map(|j| j as f32 / 300.0).map(|u| s.at(40.0 + u * 920.0, y + by * f(u).abs() * high)).collect::<Vec<_>>();
                    s.ribbon(&side(-1.0), &side(1.0), c);
                };
                let seed = i as f32;
                blob(&|u| env(u) * (1.0 + 0.08 * (u * 40.0 + seed).sin()), pale);
                blob(&|u| env(u) * (u * (150.0 + seed * 3.0) + (u * 46.0).sin() * h.vibrato * 0.06).sin().abs() * (0.72 + 0.28 * rnd((u * 90.0).floor() + seed * 50.0)) * 0.86, INK);
            }
            let what = if n > 1 { format!("{n} players, {}", if n > 8 { "eight of them drawn" } else { "one line each" }) } else { "One player".into() };
            s.words(about, &what, "How a note begins, holds and ends");
        }
    }
    resp.on_hover_text("A drawing of what sounds, which follows the knobs. It does not show the effects");
}
fn dot(s: &Stage, at: Pos2, text: &str) {
    s.p.circle_filled(at, 11.0, TEXT);
    s.p.text(at, Align2::CENTER_CENTER, text, bold(12.0), INK);
}
fn drawbars(c: &Core) -> [f32; 9] {
    let o = &c.knobs.organ;
    [o.bar_16, o.bar_5, o.bar_8, o.bar_4, o.bar_2_23, o.bar_2, o.bar_1_35, o.bar_1_13, o.bar_1].map(|v| v / 8.0)
}

/// The overtones of one note, the lowest on the left.
fn overtones(ui: &mut Ui, c: &Core) {
    let (s, resp) = stage(ui, 130.0);
    let (pluck, tone) = touch(c);
    let k = &c.knobs;
    let organ = k.sound.engine == Engine::Organ;
    let all: Vec<(f32, f32)> = if organ {
        let mut v: Vec<(f32, f32)> = [0.5, 1.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0].into_iter().zip(drawbars(c)).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v
    } else {
        (1..=48).map(|n| n as f32).map(|n| {
            let odd = k.sound.engine == Engine::String && k.string.odd && n % 2.0 == 0.0;
            let v = match k.sound.engine {
                Engine::Held => n.powf(-1.5 + k.held.tone * 1.1) * (0.6 + 0.4 * ((n * 40.3).sin() * 43758.547).fract().abs()),
                _ if odd => 0.0,
                _ => (PI * n * pluck).sin().abs() / n.powf(1.35 - tone * 1.1),
            };
            (n, v)
        }).collect()
    };
    let most = all.iter().fold(1e-6f32, |m, v| m.max(v.1));
    let tall = |v: f32| ((20.0 * (v / most).max(1e-6).log10() + 42.0) / 42.0).clamp(0.0, 1.0) * 225.0;
    let u = &k.pickup;
    let heard = |n: f32| {
        let comb = (1.0 + u.mix * u.mix - 2.0 * u.mix * (2.0 * PI * n * u.position).cos()).sqrt() / (1.0 + u.mix.abs());
        comb * if u.coil == Coil::None { 1.0 } else { 1.0 / (1.0 + (n / (2.0 + u.tone * 40.0)).powi(2)).sqrt() }
    };
    let step = 960.0 / all.len() as f32;
    let x = |i: usize| 20.0 + i as f32 * step;
    for (i, (_, v)) in all.iter().enumerate() {
        s.rect(x(i), 300.0 - tall(*v), step * 0.56, tall(*v), INK);
    }
    let line = all.iter().enumerate().map(|(i, (n, v))| s.at(x(i) + step * 0.28, 296.0 - tall(v * heard(*n))));
    s.p.add(epaint::Shape::line(line.collect(), eframe::egui::Stroke::new(3.0, TEXT)));
    face::trim(&s.p, s.r);
    note(&s.p, s.r.left_top() + vec2(14.0, 8.0), Align2::LEFT_TOP, if organ { "The nine pipes of one note" } else { "The overtones of one note, the lowest on the left" });
    note(&s.p, s.r.right_top() + vec2(-14.0, 8.0), Align2::RIGHT_TOP, "Ivory: what the pickup hears");
    resp.on_hover_text("A drawing that follows where it is plucked, the brightness and the pickup. A measured instrument has its own overtones besides, which it does not show");
}

/// One chord, string by string: when each begins and how loud it is.
fn strummed(ui: &mut Ui, c: &Core) {
    let (s, resp) = stage(ui, 150.0);
    let play = strings_of(c);
    let p = &c.knobs.play;
    let held = crate::dsp::strings_keys::fingers(&play);
    let open = play.tuning.strings();
    let n = open.len();
    let up = p.stroke == keys::Stroke::Up;
    let mut order: Vec<usize> = (0..n).filter(|i| held[*i].is_some()).collect();
    if up {
        if order.len() >= 5 {
            order.drain(..2);
        }
        order.reverse();
    }
    let each = if p.style == keys::Style::AsPlayed { 0.0 } else { p.strum };
    let last = order.len().saturating_sub(1).max(1) as f32;
    let when = |i: usize| {
        let x = i as f32 / last;
        (if p.strum_even >= 0.0 { x.powf(1.0 + p.strum_even) } else { x.powf(1.0 / (1.0 - p.strum_even)) }) * last * each
    };
    let span = (when(order.len().saturating_sub(1)) * 1.3).max(0.35);
    let y = |i: usize| 262.0 - i as f32 * (210.0 / (n.max(2) - 1) as f32);
    let high = (90.0 / n as f32).min(17.0);
    let mut line = vec![];
    for (i, string) in order.iter().enumerate() {
        let (x, y) = (90.0 + when(i) / span * 880.0, y(*string));
        let loud = if up { 1.0 - p.up_softer * 0.6 } else { 1.0 };
        let side = |by: f32| (0..=300).map(|j| j as f32 / 300.0).map(|u| {
            let v = (-u * 3.4).exp() * loud * (u / 0.006).min(1.0) * (0.55 + 0.45 * (u * (190.0 + *string as f32 * 22.0) * (985.0 - x) / 900.0).sin().abs());
            s.at(x + u * (985.0 - x), y + by * v * high)
        }).collect::<Vec<_>>();
        s.ribbon(&side(-1.0), &side(1.0), INK);
        line.push(s.at(x, y));
    }
    s.p.add(epaint::Shape::line(line, eframe::egui::Stroke::new(3.0, TEXT)));
    for (i, o) in open.iter().enumerate() {
        let name = match held[i] {
            Some(f) if order.contains(&i) => key_name((*o as i32 + f) as u8),
            _ => "\u{d7}".into(),
        };
        s.p.text(s.at(14.0, y(i)), Align2::LEFT_CENTER, name, bold(12.0), INK);
    }
    let top = if p.style == keys::Style::AsPlayed { "Notes start as you play them".to_string() } else { format!("One strum takes {}", secs(when(order.len().saturating_sub(1)))) };
    note(&s.p, s.r.right_top() + vec2(-14.0, 8.0), Align2::RIGHT_TOP, top);
    let way = match p.stroke {
        keys::Stroke::Down => "The hand goes down",
        keys::Stroke::Up => "The hand goes up",
        keys::Stroke::Alternate => "Down, then up on the next chord",
    };
    note(&s.p, s.r.right_bottom() - vec2(14.0, 8.0), Align2::RIGHT_BOTTOM, way);
    resp.on_hover_text("An example: a chord on A, string by string. The ivory line is the hand");
}

/// The resonances of the body, and what the amplifier does to the sound.
fn resonances(ui: &mut Ui, c: &Core) {
    let high = face::tall(ui, 150.0);
    let room = ui.available_width();
    let at = face::places(ui, high, &[0.0, (room * 0.34).max(180.0)]);
    face::picture_ends(ui, at[0].bottom());
    let color = face::color(ui);
    let (resp, p) = face::plate(ui, at[0], "body", color);
    let s = Stage { r: at[0], p };
    let b = &c.shared.body;
    let all: Vec<Peak> = c.shared.peaks().into_iter().filter(|p| p.on).collect();
    let gain = |hz: f32| {
        let v: f32 = all.iter().map(|p| {
            let (f, q) = (p.hz / b.size, 3.0 + p.ring * b.ring * p.hz / b.size * 0.5);
            10f32.powf(p.level / 20.0) / (1.0 + (q * (hz / f - f / hz)).powi(2)).sqrt()
        }).sum();
        ((20.0 * v.max(1e-5).log10() + 34.0) / 44.0).clamp(0.0, 1.0) * 240.0
    };
    let n = s.r.width().max(2.0) as usize;
    let line: Vec<Pos2> = (0..=n).map(|i| i as f32 / n as f32).map(|u| s.at(u * 1000.0, 300.0 - gain(40.0 * 200f32.powf(u)))).collect();
    face::fill_to(&s.p, &line, |_| s.r.bottom(), INK);
    face::trim(&s.p, s.r);
    for p in &all {
        let hz = p.hz / b.size;
        s.rect((hz / 40.0).ln() / 200f32.ln() * 1000.0 - 2.0, 292.0 - gain(hz), 4.0, 16.0, TEXT);
    }
    let top = if b.mix > 0.0 { format!("Body: {} of it is heard", pct(b.mix)) } else { "Body: turned off. This is its shape".into() };
    note(&s.p, s.r.left_top() + vec2(14.0, 8.0), Align2::LEFT_TOP, top);
    s.p.text(s.r.left_bottom() + vec2(14.0, -8.0), Align2::LEFT_BOTTOM, "Ivory: its resonances, low on the left", bold(13.0), TEXT);
    resp.on_hover_text("Which notes the body makes louder");

    let on = c.shared.amp.on;
    let (resp, p) = face::plate(ui, at[1], "amp", if on { color } else { face::deep(ui) });
    let s = Stage { r: at[1], p };
    s.line((0.0, 150.0), (1000.0, 150.0), 1.0, INK.gamma_multiply(0.25));
    s.line((500.0, 0.0), (500.0, 300.0), 1.0, INK.gamma_multiply(0.25));
    let f = crate::dsp::strings_keys::curve(&c.shared.amp, c.knobs.sound.drive_character);
    let most = (0..=40).map(|i| f(i as f32 / 20.0 - 1.0).abs()).fold(1e-3, f32::max);
    let line = (0..=200).map(|i| i as f32 / 200.0).map(|u| s.at(u * 1000.0, 150.0 - f(u * 2.0 - 1.0) / most * 118.0));
    s.p.add(epaint::Shape::line(line.collect(), eframe::egui::Stroke::new(5.0, INK)));
    note(&s.p, s.r.left_top() + vec2(14.0, 8.0), Align2::LEFT_TOP, "Out");
    note(&s.p, s.r.right_bottom() - vec2(14.0, 8.0), Align2::RIGHT_BOTTOM, "In");
    note(&s.p, s.r.right_top() + vec2(-14.0, 8.0), Align2::RIGHT_TOP, if on { "Amplifier" } else { "Amplifier, off" });
    resp.on_hover_text("What the amplifier makes of quiet and loud sound, without its tone knobs. A straight line is clean, a flat end is distortion");
}
/// One of the eight resonances of a body of your own.
fn own(ui: &mut Ui, at: Place, c: &mut Core, start: &mut Core) {
    let id = Id::unique(("resonance", at.ch));
    let mut n = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0);
    cards(ui, &[1.0], |ui, _| {
        ui.horizontal(|ui| {
            title(ui, "Your own resonances");
            let on: Vec<bool> = c.shared.peaks().iter().map(|p| p.on).collect();
            moves::numbers(ui, &mut n, RESONATORS, |i| on[i]);
            ui.add_space(8.0);
            check(ui, &mut c.shared.own_mut()[n].on, "On");
        });
        ui.push_id(n, |ui| cells(ui, Form::Field, PEAK.len(), |ui, i| knob(ui, at, c, start, &format!("body{}.{}", n + 1, PEAK[i].0))));
    });
    ui.data_mut(|d| d.insert_temp(id, n));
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
        // Every card has a place, and every place a card.
        for s in SETS {
            let n = Engine::ALL.iter().filter(|e| {
                let mut c = Core::default();
                c.knobs.sound.engine = **e;
                rows(s.tab, &c).iter().flat_map(|r| r.iter()).filter(|r| r.0 == s.title).count() == 1
            });
            assert!(n.count() > 0, "{}", s.title);
        }
        for e in Engine::ALL {
            let mut c = Core::default();
            c.knobs.sound.engine = *e;
            for t in [Tab::Sound, Tab::Playing, Tab::Body] {
                assert!(rows(t, &c).iter().flat_map(|r| r.iter()).all(|r| SETS.iter().any(|s| s.tab == t && s.title == r.0)));
            }
        }
        for n in FRETS.iter().chain(&BARS) {
            assert!(Body::new(n).is_some(), "{n}");
        }
        assert!(STEPPED.iter().all(|k| about(k).is_some()));
    }
}
