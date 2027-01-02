//! What an AI assistant can do to a song. Pure edits on a `Project`, with no UI or audio, so every
//! one can be checked and undone. Files, settings and measuring are in ui/ai.rs.

use crate::auto::{self, Curve, Owner, Point, Target};
use crate::controller::{self, CONTROLS, Link, PEDAL, control_name};
use crate::measured::{Body, Breath};
use crate::model::*;
use crate::notes::{self, Tool, key_name};
use crate::recordings;
use crate::presets::{self, Preset};
use crate::sampling::{Grab, Part};
use crate::sections::{self, Change, Section};
use crate::stretch::Cuts;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};

/// The first thing an AI reads. Some clients cut this off after about 2000 characters and some never
/// show it, so it only points to the skills, which any client can read with get_skill.
pub const INSTRUCTIONS: &str = "Ferrobeat is a music studio. These tools make and change the song that is open in it, in any genre. \
Its knowledge is in skills: call get_skill first. For new music, name make-a-song and then the genre in the person's words, such as '90s hard house'. For the open song, name change-a-song. \
People ask in four ways, and may switch with every message. Tell from their words, never ask their level: \
1. A song, with few or many details. What they gave is fixed. If there is little, suggest once that they describe it in more detail, with two or three examples. If they are happy with little, or say to just make it, build from what you have and tell them what you chose. \
2. A change by feel or by imitation, such as 'darker' or 'ts, not tsu'. Turn it into settings. Ask one question only if it can mean two things. \
3. An exact setting, such as 'cut the bass at 80 Hz'. Do only that, without questions, and say what it was and is. \
4. A question. Answer it from the song and change nothing. \
Speak as they do: plain words for plain words, technical for technical. \
You cannot hear: measure with listen, and say so. \
The song on screen may be the person's own work: replace it only when they want a new song. Every edit is one undo step (Ctrl+Z, or Cmd+Z on a Mac). Save, open, export and change the app's settings only when asked. Recording is left to them. \
Usual path: get_skill, questions, start_song with style, kind, words and brief, then write_notes and set_mixer by hand, then listen. \
apply_recipe turns the right knobs for a word such as darker or punchy. get_sounds lists every sound and setting. batch makes many edits one undo step. \
Channels, patterns, inserts and clips count from 0. A step is a sixteenth note: 16 are one bar in 4/4, 12 in 3/4.";

fn tool(name: &str, about: &str, props: Value, required: &[&str]) -> Value {
    let read = name.starts_with("get_") || name == "listen" || name == "find_samples";
    json!({
        "name": name,
        "description": about,
        "inputSchema": {"type": "object", "properties": props, "required": required, "additionalProperties": false},
        "annotations": {"readOnlyHint": read, "destructiveHint": false, "openWorldHint": false}
    })
}

const KINDS: [&str; 21] = ["synth", "super_synth", "super_sampler", "bass", "drums", "strings_keys", "fm", "pluck", "drum", "struck", "held", "organ", "sample", "effects", "EqFilter", "EchoRoom", "Distortion", "Movement", "Stereo", "Loudness", "Voice"];

pub fn list() -> Value {
    let int = json!({"type": "integer", "minimum": 0});
    let num = json!({"type": "number"});
    let text = json!({"type": "string"});
    let flag = json!({"type": "boolean"});
    let icons: Vec<_> = crate::tracks::ICONS.iter().map(|i| i.0).chain([""]).collect();
    let icon = json!({"type": "string", "enum": icons});
    let color = json!({"type": "string", "description": "As #rrggbb"});
    let object = json!({"type": "object"});
    let lane = json!({"type": "integer", "minimum": 0, "maximum": LANES - 1});
    let note = json!({"type": "object", "properties": {
        "step": {"type": "number", "minimum": 0, "description": "Start, in steps from the start of the pattern"},
        "length": {"type": "number", "description": "In steps. Default 1"},
        "key": {"type": ["integer", "string"], "description": "MIDI key 0-127 or a name such as C5 or F#4. C5 is 60. Default 60, the plain drum hit"},
        "velocity": {"type": "number", "minimum": 0, "maximum": 1, "description": "Default 0.8"},
        "chord": {"type": "string", "description": "Build this chord on the key, such as min7. get_sounds lists them"},
        "slide": {"type": "boolean", "description": "Makes no sound itself, but bends the note that is sounding to this key over its length. For 808 glides"},
        "pan": {"type": "number", "minimum": -1, "maximum": 1, "description": "This note further left or right. Default 0. Notes of plugins cannot have this or the ones below"},
        "fine": {"type": "number", "minimum": -100, "maximum": 100, "description": "Cents above or below the key"},
        "filter": {"type": "number", "minimum": -1, "maximum": 1, "description": "Below 0 is darker, above 0 thinner. For ghost notes, or a melody that opens up"},
        "release": {"type": "number", "minimum": 0.1, "maximum": 10, "description": "Multiplies the fade-out after this note. Default 1. Drums have none"},
        "sweep": {"type": "number", "minimum": -16, "maximum": 16, "description": "Bass, Synth and StringsKeys only: this note sweeps up over so many steps, or below 0 starts high and sweeps down. How far is its settings sweep_filter, in octaves, and sweep_pitch, in semitones"},
        "bend": {"type": "number", "minimum": -12, "maximum": 12, "description": "Bass, Synth and StringsKeys only: semitones it bends away from its key by the end of the note"}
    }, "required": ["step"], "additionalProperties": false});
    let clip = json!({"type": "object", "properties": {
        "pattern": int, "lane": lane,
        "bar": {"type": ["number", "array"], "items": {"type": "number"}, "description": "Start, counted in bars from 0. A list places a copy at each"},
        "bars": {"type": "number", "description": "Length. Longer than the pattern repeats it. Default: the pattern's length"},
        "skip": {"type": "number", "description": "Start this many steps into the pattern. Default 0"}
    }, "required": ["pattern", "lane", "bar"], "additionalProperties": false});
    let audio = json!({
        "bar": {"type": "number", "minimum": 0, "description": "Start, counted in bars from 0"},
        "bars": {"type": "number", "description": "Length. Default: the whole file"},
        "lane": lane, "insert": int, "volume": num,
        "skip_seconds": {"type": "number", "minimum": 0, "description": "How much of the file's start to leave out, or of its end when it plays backwards"},
        "file_bpm": {"type": "number", "minimum": 0, "maximum": 400, "description": "The file's own tempo. Give it to stretch the file to the song's tempo, at the same pitch. 0 stops that"},
        "pitch": {"type": "number", "minimum": -24, "maximum": 24, "description": "Semitones up or down, at the same speed unless 'tape' is on"},
        "tape": {"type": "boolean", "description": "Let the pitch change the speed too, as on a record player. Not together with file_bpm"},
        "reverse": {"type": "boolean", "description": "Play the file backwards"},
        "fade_in": {"type": "number", "minimum": 0, "description": "Seconds"},
        "fade_out": {"type": "number", "minimum": 0, "description": "Seconds. Overlap two clips and fade both for a crossfade"}
    });
    let with_audio = |extra: Value| {
        let mut v = audio.clone();
        if let (Some(v), Some(e)) = (v.as_object_mut(), extra.as_object()) {
            v.extend(e.clone());
        }
        v
    };
    let effect = json!({"type": "object", "properties": {
        "slot": {"type": "integer", "description": "Keeps the effect with this number from get_song, with its settings"},
        "kind": {"type": "string", "enum": FxKind::ALL, "description": "Or adds a new one"},
        "on": flag,
        "settings": {"type": "object", "description": "Settings to change"}
    }, "additionalProperties": false});
    let channel = json!({
        "name": text, "volume": num, "pan": num, "mute": flag, "solo": flag, "insert": int,
        "pitch": {"type": "number", "description": "Semitones added to every note, -24 to 24"},
        "mono": {"type": "boolean", "description": "One note at a time. Right for 808s, basses and leads"},
        "glide": {"type": "number", "description": "Seconds to slide from the last note, when mono, 0 to 2"},
        "cut": {"type": "integer", "minimum": 0, "maximum": 255, "description": "Channels with the same number silence each other, such as closed and open hats. 0 is none"},
        "swing": {"type": "number", "description": "How much of the song's swing this channel follows, 0 to 1"},
        "preset": {"type": "string", "description": "A sound from get_sounds"},
        "settings": {"type": "object", "description": "Sound settings to change, as listed by get_sounds"}
    });
    let with = |extra: Value| {
        let mut v = channel.clone();
        if let (Some(v), Some(e)) = (v.as_object_mut(), extra.as_object()) {
            v.extend(e.clone());
        }
        v
    };
    let tools: Vec<&str> = CHANGES.iter().map(|c| c.0).collect();
    json!([
        tool(
            "get_skill",
            "Read this first. How to make and change music here: step-by-step skills for making a song, changing one, mixing, sampling, and one for every genre with its song types, knob settings, what to avoid, what to ask the person and how to check. \
             Without 'name', lists them all.",
            json!({"name": {"type": "string", "description": "A skill such as make-a-song, or a genre or song type in the person's words, such as 'dark liquid dnb' or 'neurofunk'"}}),
            &[]
        ),
        tool(
            "get_song",
            "Tempo, channels, patterns, playlist clips, automation, mixer and playback state. Sound and effect settings are listed only where they differ from the defaults, and inserts only when used.",
            json!({}),
            &[]
        ),
        tool(
            "get_sounds",
            "Presets, drum kits, chords and scales. With 'settings', every setting of one instrument kind or of the mixer effects instead: default, range and meaning.",
            json!({"settings": {"type": "string", "enum": KINDS}}),
            &[]
        ),
        tool(
            "get_style",
            "The raw material of a genre for writing by hand. For how to use it, read the genre's skill with get_skill. Has tempo, swing, chords, drum rows, bass and melody rhythms, fitting sounds, arrangement, levels and tips. Without 'style', lists the styles. Knowledge to start from and bend, not rules.",
            json!({"style": {"type": "string", "description": "A name or loose words, such as 'dark liquid dnb'"}}),
            &[]
        ),
        tool(
            "start_song",
            "Replaces the open song with a complete first version in a style: drums, bass, chords, melody, effects, arrangement and balanced levels. \
             Read the genre's skill first with get_skill: it lists the song types and what to ask. If the person said little, suggest once that they describe more, unless they told you to just make it. \
             What is not given stays typical for the style, and the notes come out different every time. \
             'kind' and 'words' turn many knobs at once, and the answer lists each one. Arguments you give yourself win over them. 'No drums' goes in without. \
             Then change what does not fit with the other tools. Undo brings the old song back.",
            json!({"style": {"type": "string", "description": "A genre, or loose words such as 'liquid dnb'"},
                "kind": {"type": "string", "description": "A song type from the genre's skill, such as Neurofunk"},
                "words": {"type": "array", "items": text, "description": "Words for the feeling, such as [\"dark\", \"sparse\"]. Three at most. The skills mood-words, sound-words, groove-words, era-and-space-words and structure-words list them"},
                "brief": {"type": "string", "description": "What the person asked for and answered, in a sentence or two. If they told you to just make it, say so"},
                "key": {"type": "string", "description": "Such as A, F# minor or Bb major"}, "scale": text,
                "chords": {"type": "array", "items": text, "description": "Your own round of 1 to 8 chords, such as [\"Am9\", \"Fmaj7\", \"Dm7\", \"Em7\"]"},
                "bpm": {"type": "number", "minimum": 20, "maximum": 400}, "swing": {"type": "number", "minimum": 0, "maximum": 1},
                "energy": {"type": "number", "minimum": 0, "maximum": 1, "description": "Calm to intense: tempo within the style, pumping, grit and loudness. Default 0.5"},
                "brightness": {"type": "number", "minimum": 0, "maximum": 1, "description": "Dark and dull to bright and airy. Default 0.5"},
                "minutes": {"type": "number", "minimum": 0.25, "maximum": 15, "description": "Length. Default: usual for the style"},
                "form": {"type": "string", "description": "An arrangement from get_style"},
                "kit": {"type": "string", "description": "Another drum kit from get_sounds"},
                "sounds": {"type": "object", "description": "Presets for bass, chords, pad, strings, pluck or lead, such as {\"lead\": \"Flute\"}"},
                "without": {"type": "array", "items": text, "description": "Parts to leave out: those six, drums, effects, or one drum such as Hat"},
                "seed": {"type": "integer", "minimum": 0, "description": "The seed of an earlier start gives the same choices again"}}),
            &["style", "brief"]
        ),
        tool(
            "apply_recipe",
            "Turns the right knobs of the open song for a word such as darker, warmer, punchy, wide, too muddy or too cheap, or pulls it towards a song type such as Neurofunk. \
             Notes stay as they are. Reports every knob before and after. The skills whose names end in -words say what each word does.",
            json!({"recipe": {"type": "string", "description": "The word or song type"},
                "tracks": {"type": "array", "items": text, "description": "Only these: names from get_song, or drums, music, reverb, master"}}),
            &["recipe"]
        ),
        tool("get_pattern", "All notes of one pattern, by channel.", json!({"pattern": int}), &["pattern"]),
        tool(
            "listen",
            "Renders part of the song and measures it, since you cannot hear it: peak, loudness, energy per frequency band, stereo width, the level of every channel and insert, loudness bar by bar, the strongest notes apart from drums, and warnings. Does not play aloud.",
            json!({"bar": {"type": "number", "minimum": 0, "description": "Start. Default 0"},
                "bars": {"type": "number", "description": "How many bars. Default the rest of the song, 64 at most"},
                "pattern": {"type": "integer", "minimum": 0, "description": "Measure this pattern alone instead of the song"},
                "channel": {"type": "integer", "minimum": 0, "description": "Only this channel, through its effects"}}),
            &[]
        ),
        tool(
            "clear_song",
            "Start over with an empty song: no channels, one empty pattern, a clean mixer. Undo brings the old song back.",
            json!({}),
            &[]
        ),
        tool(
            "set_song",
            "Change tempo, swing or time signature.",
            json!({"bpm": {"type": "number", "minimum": 20, "maximum": 400}, "swing": {"type": "number", "minimum": 0, "maximum": 1, "description": "Delays every second step. 0.2 is light, 0.5 heavy, 0.67 full triplets"},
                "time_signature": {"type": "string", "description": "Such as 3/4, 6/8 or 7/8. Set it before writing anything: bars are counted in it everywhere, notes that exist keep their place in time, and a bar has its steps_per_bar steps. One for the whole song. start_song, grooves and ready-made beats are in 4/4, so for another one write the music by hand"}}),
            &[]
        ),
        tool(
            "add_channel",
            "Add an instrument: a preset, a plain one of some kind, or a sound file. Each goes to its own mixer insert unless 'insert' is given.",
            with(
                json!({"kind": {"type": "string", "enum": ["super_synth", "super_sampler", "synth", "bass", "drums", "strings_keys", "fm", "pluck", "struck", "held", "organ", "kick", "snare", "clap", "hat", "sample"]},
                "path": {"type": "string", "description": "The sound file of a sample or super_sampler: WAV, FLAC, MP3 or OGG. For several files, SoundFonts and SFZ use load_recording"},
                "clip": {"type": "integer", "minimum": 0, "description": "Or the part of the file that this audio clip plays"}})
            ),
            &["name"]
        ),
        tool(
            "add_kit",
            "Add a whole drum kit, one channel per drum. Returns the channel numbers.",
            json!({"kit": text}),
            &["kit"]
        ),
        tool("set_channel", "Change a channel or its sound.", with(json!({"channel": int})), &["channel"]),
        tool(
            "remove_channel",
            "Delete a channel and its notes. Later channels move down by one.",
            json!({"channel": int}),
            &["channel"]
        ),
        tool(
            "copy_channel",
            "Add a second channel with the same sound and settings, on the same mixer insert. With 'notes', its notes too.",
            json!({"channel": int, "name": text, "notes": flag}),
            &["channel"]
        ),
        tool(
            "import_midi",
            "Add the tracks of a MIDI file to the song, as new channels, a pattern and clips.",
            json!({"path": {"type": "string", "description": "Full path of the .mid file"}}),
            &["path"]
        ),
        tool(
            "resample",
            "Turn Ferrobeat's own sound into a new sample, on a new sample channel: a note or chord of one channel ('channel' with 'keys'), a pattern, or bars of the song, of everything or of one channel or insert. \
             For chord stabs, chops, reversed swells, textures and flips of the song itself. Then slice, reverse, pitch or loop it. The file goes to Music/Ferrobeat/Samples. \
             A pattern or bars become a loop that follows the tempo and plays at its own pitch on C5; notes play as they were on their lowest key. Takes some seconds.",
            json!({"name": text, "channel": int, "insert": {"type": "integer", "minimum": 0, "description": "Everything that goes through this insert"},
                "keys": {"type": "array", "items": {"type": ["integer", "string"]}, "description": "Notes of the channel to play together, such as [\"C4\", \"Eb4\", \"G4\"]"},
                "chord": {"type": "string", "description": "Build this chord on the first of 'keys', such as min9"},
                "length": {"type": "number", "description": "How long 'keys' are held, in steps. Default 8. They ring out after that"},
                "pattern": {"type": "integer", "minimum": 0, "description": "This pattern once"},
                "bar": {"type": "number", "minimum": 0, "description": "From this bar of the song"}, "bars": {"type": "number", "description": "How many, 64 at most"},
                "effects": {"type": "boolean", "description": "With the mixer's effects. Default true. False, for a channel, is the bare instrument"},
                "tail": {"type": "boolean", "description": "Let a pattern ring out at its end. Then it is no exact loop any more"}}),
            &["name"]
        ),
        tool(
            "load_recording",
            "Load recordings into a Sampler (kind super_sampler), and spread them over the keys: one or several sound files, a SoundFont (.sf2), an SFZ instrument (.sfz), or a sound that Ferrobeat makes itself (made_recordings in get_sounds). \
             Without 'channel' it adds a new one. Afterwards get_sample tells what is in each, and set_channel turns settings such as rec1.root.",
            json!({"channel": int, "name": {"type": "string", "description": "For a new channel"},
                "paths": {"type": "array", "items": text, "minItems": 1, "description": "Full paths, or ferrobeat:Name. A SoundFont or SFZ file stands alone and takes the place of the recordings that are there"},
                "spread": {"type": "string", "enum": ["Keys", "Notes", "Touch", "Turns", "Together"], "description": "Keys: each on its own key, for drums and phrases. Notes: each at the note it was played, stretched to its neighbours, for instruments; the notes come from the names, the files and by listening. Touch: from soft to hard playing. Turns: takes of the same sound that alternate. Together: all at once. Default: Notes if their names tell different notes, else Keys"},
                "from": {"type": ["integer", "string"], "description": "Keys: the first key. Default C5"},
                "replace": {"type": "boolean", "description": "Take out the recordings that are there. Default false"},
                "patch": {"type": "integer", "minimum": 0, "description": "Which instrument of a SoundFont. Without it, a file with several answers with their list"}, "bank": {"type": "integer", "minimum": 0, "description": "Default 0. 128 holds drums"}}),
            &["paths"]
        ),
        tool(
            "time_recording",
            "Find the beats of a recording in a Sampler whose tempo sways, such as a live drummer or an old record, and bring each onto the beat of the song at the same pitch. Sets its marks, bpm and time. \
             For a loop with a steady tempo, tidy_sample with fit_tempo is enough.",
            json!({"channel": int, "rec": {"type": "integer", "minimum": 1, "description": "Which recording of a super_sampler, from 1. Default 1"}, "bpm": {"type": "number", "minimum": 20, "maximum": 400, "description": "Its tempo as far as you know. Default: a guess"},
                "first_beat": {"type": "number", "minimum": 0, "description": "Second of the file with its first beat. Default: the first hit"},
                "sensitivity": {"type": "number", "minimum": 0, "maximum": 1, "description": "How faint a hit may be. Default 0.5"}}),
            &["channel"]
        ),
        tool(
            "edit_recording",
            &format!("Change a recording of a Sampler for good, as an audio editor does. The result goes to a new file in Music/Ferrobeat/Samples and the old file stays as it is. Cuts, marks, loop, start and end move along. \
             Steps, done in order, each {{\"do\": name, ...}}, with times in seconds: {}.", crate::editing::ABOUT),
            json!({"channel": int, "rec": {"type": "integer", "minimum": 1, "description": "Which recording of a super_sampler, from 1. Default 1"}, "steps": {"type": "array", "minItems": 1, "items": {"type": "object", "properties": {"do": text}, "required": ["do"]}}}),
            &["channel", "steps"]
        ),
        tool(
            "upgrade_sampler",
            "Turn a channel of kind sample into the large Sampler (super_sampler), with the same recording, cuts and settings as near as the two can be. For more layers, grains, scratching, live time-stretching, two filters, links and effects of its own.",
            json!({"channel": int}),
            &["channel"]
        ),
        tool(
            "get_sample",
            "What is in a sound file, since you cannot hear it: length, where the sound begins and ends, loudness over time, each hit, a guess at its tempo, and its note if it has a clear one. Give a sample channel, an audio clip or a path.",
            json!({"channel": int, "clip": {"type": "integer", "minimum": 0, "description": "An audio clip"}, "path": text, "rec": {"type": "integer", "minimum": 1, "description": "Which recording of a super_sampler, from 1. Default 1"},
                "sensitivity": {"type": "number", "minimum": 0, "maximum": 1, "description": "How faint a hit may be. Default 0.5"}}),
            &[]
        ),
        tool(
            "tidy_sample",
            "Get a sample channel ready to play, with any of: 'trim' the silence around it, 'full_level' to make its loudest point nearly full, \
             'find_key' so that every key plays its own note (needs one clear note), 'fit_tempo' to stretch it to the song's tempo at the same pitch.",
            json!({"channel": int, "rec": {"type": "integer", "minimum": 1, "description": "Which recording of a super_sampler, from 1. Default 1"}, "trim": flag, "full_level": flag, "find_key": flag, "fit_tempo": flag,
                "file_bpm": {"type": "number", "minimum": 20, "maximum": 400, "description": "The recording's own tempo, for fit_tempo. Default: a guess from its name and length"}}),
            &["channel"]
        ),
        tool(
            "set_slice",
            "Change one slice of a sample channel (kind sample; for a super_sampler turn rec1.slice1.tune and so on with set_channel, and use only split_at and remove here): its loudness, panning, pitch and direction, or where it begins. The first is slice 0 on key C5, unless 'root' was changed. \
             With 'split_at', cut at a moment of the file as well; with 'remove', join the slice to the one before, or leave out the first. Later slices then move by a key.",
            json!({"channel": int, "slice": int, "rec": {"type": "integer", "minimum": 1, "description": "Which recording of a super_sampler, from 1. Default 1"},
                "level": {"type": "number", "minimum": 0, "maximum": 4, "description": "Default 1"}, "pan": {"type": "number", "minimum": -1, "maximum": 1},
                "tune": {"type": "number", "minimum": -24, "maximum": 24, "description": "Semitones, which also change its speed"}, "reverse": flag,
                "begin": {"type": "number", "minimum": 0, "description": "Where it begins, in seconds of the file"},
                "split_at": {"type": "number", "minimum": 0, "description": "Seconds of the file"}, "remove": flag}),
            &["channel"]
        ),
        tool(
            "slice_sample",
            "Cut a sample channel into slices, one per key from C5 upwards, to replay a drum loop or chop a recording. Cuts at each hit it finds, or into equal 'parts', or 'every' so many steps, or 'at' given moments. \
             Only the part between start and end is cut. For chops that silence each other, make the channel mono. set_slice changes one slice.",
            json!({"channel": int, "rec": {"type": "integer", "minimum": 1, "description": "Which recording of a super_sampler, from 1. Default 1"},
                "snap": {"type": "boolean", "description": "super_sampler: move each cut to the nearest silent point of the wave, against clicks. Default true"},
                "order": {"type": "string", "enum": ["Same", "Reverse", "Shuffle"], "description": "super_sampler, with into_pattern: the order of the slices. Default Same"},
                "parts": {"type": "integer", "minimum": 1, "maximum": 64},
                "every": {"type": "number", "minimum": 0.25, "maximum": 256, "description": "Steps of the recording's own tempo. 4 is a beat, 16 a bar of 4/4"},
                "at": {"type": "array", "items": {"type": "number", "minimum": 0}, "description": "Seconds of the file where slices begin"},
                "sensitivity": {"type": "number", "minimum": 0, "maximum": 1, "description": "For hits: how faint they may be. Default 0.5"},
                "into_pattern": {"type": "integer", "minimum": 0, "description": "Also write notes there that play the slices in their old order"},
                "file_bpm": {"type": "number", "minimum": 20, "maximum": 400, "description": "The recording's own tempo, for into_pattern and every. Default: a guess from its name and length"}}),
            &["channel"]
        ),
        tool(
            "add_pattern",
            "Add an empty pattern, or a copy of another.",
            json!({"name": text, "steps": {"type": "integer", "minimum": 1, "maximum": 256}, "copy_of": int}),
            &["name"]
        ),
        tool(
            "set_pattern",
            "Rename or resize a pattern.",
            json!({"pattern": int, "name": text, "steps": {"type": "integer", "minimum": 1, "maximum": 256}}),
            &["pattern"]
        ),
        tool(
            "remove_pattern",
            "Delete a pattern and its clips. Later patterns move down by one.",
            json!({"pattern": int}),
            &["pattern"]
        ),
        tool(
            "write_notes",
            "Write notes for one channel of a pattern, as a list, as a row of hits for drums, or both. Replaces that channel's notes there unless 'replace' is false. An empty list clears them.",
            json!({"pattern": int, "channel": int, "notes": {"type": "array", "items": note}, "replace": flag,
                "hits": {"type": "string", "description": "One character per step: x hit, X accent, o soft, - rest, 2 to 8 that many quick repeats within the step. Spaces and | are ignored. A row shorter than the pattern repeats. Example: x---x---x---x-3-"},
                "key": {"type": ["integer", "string"], "description": "The key of the hits. Default C5"},
                "rows": {"type": ["object", "string"], "description": "Drums only: a row of hits for each pad, by its name or number, such as {\"Kick\": \"x---\", \"Hat\": \"x-o-\"}, or the name of a ready-made beat. [63] is a hit at 63 of 100, [63*3] three quick ones"}}),
            &["pattern", "channel"]
        ),
        tool(
            "change_notes",
            "Change the notes of a channel in a pattern all at once. 'change' says how, and 'amount' how much. \
             quantize: grid in steps. transpose: semitones. fit_scale: needs root and scale. legato. strum: steps between the notes of a chord, such as 0.15. \
             humanize: loudness variation 0 to 1, and time variation 'steps', such as 0.1. arp_up, arp_down, arp_updown, arp_random: steps per note, and 'octaves'. \
             chop: steps per piece. reverse. stretch: 2 is half as fast. ramp: loudness 'from' to 'to'. chord: needs 'chord'.",
            json!({"pattern": int, "channel": int, "change": {"type": "string", "enum": tools}, "amount": num, "root": {"type": ["integer", "string"]}, "scale": text, "chord": text,
                "octaves": {"type": "integer", "minimum": 1, "maximum": 4}, "steps": num, "from": num, "to": num,
                "from_step": {"type": "number", "description": "Only notes from here on"}, "to_step": {"type": "number", "description": "Only notes before here"}}),
            &["pattern", "channel", "change"]
        ),
        tool(
            "write_clips",
            "Place patterns on the playlist. Adds to the clips there, or replaces them all when 'replace' is true.",
            json!({"clips": {"type": "array", "items": clip}, "replace": flag}),
            &["clips"]
        ),
        tool(
            "change_clip",
            "Move, resize, repoint or remove one pattern clip, by its number in get_song. Only what is given changes.",
            json!({"clip": int, "pattern": int, "lane": lane, "bar": {"type": "number", "minimum": 0}, "bars": num,
                "skip": {"type": "number", "description": "Start this many steps into the pattern"}, "remove": flag}),
            &["clip"]
        ),
        tool(
            "set_track",
            "Change how a track (lane) of the timeline looks, or mute, hide or move it. Without a name, icon or color it takes after the instrument it plays; an empty name or icon goes back to that. A muted track plays none of its clips and automation. A hidden one still plays. 'to' moves it to another lane, and the ones between make room.",
            json!({"lane": lane, "name": text, "mute": flag, "icon": icon, "color": color, "hidden": flag, "to": lane}),
            &["lane"]
        ),
        tool(
            "set_sections",
            "Name the parts of the song, such as Intro, Verse and Chorus, in order from bar 0. Replaces the names there; the music stays where it is. Do this for every song you arrange: the person sees and rearranges the song by its sections.",
            json!({"sections": {"type": "array", "items": {"type": "object", "properties": {"name": text, "bars": {"type": "integer", "minimum": 1}, "icon": icon, "color": color},
                "required": ["name", "bars"], "additionalProperties": false}}}),
            &["sections"]
        ),
        tool(
            "change_section",
            "Rearrange the song by its sections, numbered in get_song. The clips, sound files and automation inside go along, and everything later moves to make room. \
             add: an empty one at number 'to'. rename: its name, icon or color. resize: longer repeats its clips, shorter cuts them, and automation stretches to fit. move: to number 'to'. copy: the copy gets number 'to', by default right after. remove: with its music.",
            json!({"action": {"type": "string", "enum": ["add", "rename", "resize", "move", "copy", "remove"]}, "section": int, "name": text, "icon": icon, "color": color, "bars": {"type": "integer", "minimum": 1}, "to": int}),
            &["action"]
        ),
        tool(
            "set_mixer",
            "Change a mixer insert; 0 is the master. 'effects' is its whole chain of effects, in the order they run, any kind any number of times; what is left out is removed. \
             'fx' is the quick way for the first effect of each kind: any settings listed by get_sounds with settings 'effects', in one object, and the effect's switch such as reverb_on. An effect that is not there yet is added where it usually belongs. \
             The large effects EqFilter (all shaping of tone) and EchoRoom (all echoes, rooms and spaces) take their settings together: 'fx': {\"EqFilter\": {\"preset\": \"...\", \"curve3.gain\": -4}}, listed by get_sounds with settings 'EqFilter' or 'EchoRoom'. \
             So does Distortion, for warmth, grit, digital damage, pedals and amplifiers: {\"Distortion\": {\"drive1.kind\": \"Tape\", \"drive1.drive\": 12}}. \
             So does Movement, for chorus, flanger, phaser, chopped volume, half speed, tape stops and stutters: {\"Movement\": {\"chop.on\": true, \"chop.slot\": 7}}. \
             So does Stereo, for place, width and volume: {\"Stereo\": {\"wide.width\": 1.4, \"wide.centre_below\": 120}}. \
             So does Loudness, for compressors, gate, punch, clipper, limiter and a loudness to reach: {\"Loudness\": {\"comp.threshold\": -24, \"comp.ratio\": 4}}. \
             So does Voice, for singing: tuning, harmony, robot voices: {\"Voice\": {\"tune.on\": true, \"tune.key\": \"A\", \"tune.scale\": \"Minor\"}}. \
             Small ones worth knowing, each with its switch: shifter_on and shifter_semitones move the pitch of anything, chords too; banddelay_on and banddelay_steps1 to 8 give each band from bass to treble echoes of its own; sub_on and sub_amount add an octave below a bass or kick. \
             For sidechain ducking, set duck_on and duck_from to the kick's insert, or key_from and comp.key in Loudness. For a loud finished song, put Loudness last on the master with a preset for finished songs and the volume of insert 0 at 1, or a Limiter.",
            json!({"insert": int, "name": text, "volume": {"type": "number", "minimum": 0, "maximum": 1.25, "description": "Fader. 1 leaves it as it is. A change in dB is 40*log10(new/old): multiply by 0.89 for 2 dB quieter, 0.84 for 3, 0.71 for 6"}, "pan": num, "mute": flag, "solo": flag, "fx": object, "effects": {"type": "array", "items": effect},
                "output": {"type": "integer", "minimum": 0, "description": "Where it goes: 0 for the master, or another insert to group them"},
                "sends": {"type": "array", "description": "Copies for other inserts, such as a shared reverb. Replaces its sends", "items": {"type": "object",
                    "properties": {"to": int, "amount": {"type": "number", "minimum": 0, "maximum": 1.25}}, "required": ["to", "amount"], "additionalProperties": false}}}),
            &["insert"]
        ),
        tool(
            "match_tone",
            "Listens to an insert and draws a curve in its EqFilter that evens its tone out, or makes it like another insert's. Measures without the drawn curve that is there, so it can be repeated. Takes a few seconds. Lower draw.mix afterwards for less of it.",
            json!({"insert": int, "slot": {"type": "integer", "description": "Which EqFilter, if there are several. One is added if there is none"},
                "like": {"description": "'natural' (default: as most finished music falls off towards the treble), 'flat' (every third of an octave equally strong), or the number of the insert to be like"},
                "bank": {"type": "integer", "minimum": 1, "maximum": 8, "description": "Which drawn curve to change, 1 unless given"},
                "most": {"type": "number", "minimum": 1, "maximum": 24, "description": "The most it may raise or lower, in dB. 9 unless given"},
                "bar": num, "bars": num}),
            &["insert"]
        ),
        tool(
            "write_down_melody",
            "Listens to one voice or instrument that sings or plays single notes on an insert, such as a recording in an audio clip, and returns its notes in steps, ready for write_notes. A Voice effect on the insert is left out, so it is what was really sung. Changes nothing. To correct singing by hand, write the notes to a muted channel, change them, and let Voice follow that channel with tune.by Notes. Takes a few seconds.",
            json!({"insert": int, "bar": num, "bars": num, "lowest": {"type": "string", "enum": ["High", "Middle", "Low"], "description": "The lowest note to expect: about 150, 75 (default) or 40 Hz"}}),
            &["insert"]
        ),
        tool(
            "balance",
            "Listens to the busiest part of the song several times and sets the volumes, so that each track sits where its kind belongs and the whole reaches a target loudness. \
             Goes by the names of the inserts, such as Kick or Bass. Takes some seconds. Only volumes and the gain after compressors change.",
            json!({"style": {"type": "string", "description": "Use this style's levels"},
                "loudness": {"type": "number", "minimum": -24, "maximum": -6, "description": "Of the whole, in LUFS. Default: the style's, or -11"},
                "levels": {"type": "object", "description": "Your own targets: insert number or name to its loudness in LUFS while it plays, such as {\"Lead\": -20}. The kick is usually near -16"},
                "bar": {"type": "number", "minimum": 0, "description": "Measure from here instead"}, "bars": num}),
            &[]
        ),
        tool(
            "add_audio_clip",
            "Place a sound file (WAV, FLAC, MP3 or OGG) on the playlist, at its own speed unless 'file_bpm' is given.",
            with_audio(json!({"path": text})),
            &["path", "bar"]
        ),
        tool(
            "set_audio_clip",
            "Move or change an audio clip. Only what is given changes; a new speed does not change its length unless 'bars' is given.",
            with_audio(json!({"clip": int})),
            &["clip"]
        ),
        tool(
            "remove_audio_clip",
            "Take an audio clip off the playlist. Later clips move down by one. The file stays.",
            json!({"clip": int}),
            &["clip"]
        ),
        tool(
            "write_automation",
            "Make one setting move over time while the song plays. Replaces the curves that setting has; an empty list removes them. \
             Give 'channel' or 'insert', and a setting with a number that get_sounds lists there, or volume, pan, or for channels pitch. \
             An effect has to be on the insert first. If there are several of its kind, 'slot' says which one, by its number from get_song. \
             'send_3' is the amount an insert sends to insert 3. For the song's tempo in BPM, give only the setting 'tempo'. \
             Before the first point the setting keeps its own value. After the last point it stays at that point's value to the end of the song, \
             so add a last point that brings it back.",
            json!({"channel": int, "insert": int, "slot": int, "setting": text, "lane": lane, "points": {"type": "array", "items": {"type": "object", "properties": {
                "bar": {"type": "number", "minimum": 0, "description": "Counted in bars from 0"},
                "value": {"type": "number", "description": "In the setting's own units"},
                "hold": {"type": "boolean", "description": "Jump at the next point instead of sliding to it"}
            }, "required": ["bar", "value"], "additionalProperties": false}}}),
            &["setting", "points"]
        ),
        tool(
            "link_midi_knob",
            "Let a knob or slider of the person's MIDI controller turn a setting. Name the setting as in write_automation. \
             get_app tells which knob moved last, so ask the person to turn one and look there. Each knob turns one setting, and a new link replaces the old one. \
             get_song lists the links as midi_knobs. Settings of VST3 plugins are linked by the person, with a right-click.",
            json!({"control": {"type": "integer", "minimum": 0, "maximum": 119, "description": "The knob's number, which MIDI calls CC"},
                "midi_channel": {"type": "integer", "minimum": 1, "maximum": 16, "description": "What the knob sends on, 1 unless given"},
                "channel": int, "insert": int, "slot": int, "setting": text,
                "turn": {"enum": controller::Turn::ALL, "description": "Whole for a knob with end stops, the default. The others are for endless knobs: Endless sends 1 and 127, EndlessMiddle 65 and 63, EndlessSign 1 and 65, EndlessSixteen 17 and 15"},
                "remove": {"type": "boolean", "description": "Unlink this knob. Needs no setting"}}),
            &["control"]
        ),
        tool(
            "get_plugins",
            "VST3 plugins installed on this computer, and the settings of one that is in the song when 'id' is given.",
            json!({"id": {"type": "string", "description": "A plugin's id from get_song"}, "find": {"type": "string", "description": "Only settings whose name contains this"}}),
            &[]
        ),
        tool(
            "add_plugin",
            "Load an installed VST3 plugin: an instrument as a new channel, or an effect onto a mixer insert.",
            json!({"plugin": {"type": "string", "description": "Its name from get_plugins"}, "insert": {"type": "integer", "minimum": 0, "description": "For an effect: the insert to put it on"}}),
            &["plugin"]
        ),
        tool(
            "set_plugin",
            "Turn a plugin's settings. Values run from 0 to 1.",
            json!({"id": text, "settings": {"type": "object", "description": "Setting name to value"}, "on": flag, "position": {"type": "integer", "minimum": 0, "description": "For an effect: its place among the plugins of its insert, from 0"}, "remove": {"type": "boolean", "description": "Take an effect plugin off its insert"}}),
            &["id"]
        ),
        tool(
            "transport",
            "Start or stop playback, of the whole song or of one looping pattern.",
            json!({"action": {"type": "string", "enum": ["play", "stop", "silence"], "description": "silence cuts off notes and echoes that hang"}, "pattern": {"type": "integer", "minimum": 0, "description": "Loop this pattern instead of playing the song"}, "bar": {"type": "number", "minimum": 0, "description": "Where to start in the song"}}),
            &["action"]
        ),
        tool(
            "batch",
            "Run several editing tools in order as one undo step. If one fails, none of them count. Not for listen, balance, match_tone, write_down_melody, resample, transport, undo, plugins, files or export. A start_song in here is not balanced.",
            json!({"calls": {"type": "array", "items": {"type": "object", "properties": {"tool": text, "args": object}, "required": ["tool", "args"], "additionalProperties": false}}}),
            &["calls"]
        ),
        tool(
            "get_app",
            "The song's file and whether it has unsaved changes, sound devices, buffer, metronome, sample folders and saved sounds.",
            json!({}),
            &[]
        ),
        tool(
            "set_app",
            "Change the app's own settings. These are not undo steps. Only when the person asks for it.",
            json!({"metronome": flag, "output": {"type": "string", "description": "A device from get_app, or 'system default'"}, "input": text,
                "buffer": {"type": "integer", "description": "128 to 2048 samples, or 0 for automatic. Smaller responds faster, larger crackles less"},
                "add_sample_folder": text, "remove_sample_folder": {"type": "string", "description": "Only takes it off the list"}}),
            &[]
        ),
        tool(
            "find_samples",
            "Search the person's sample folders for sound files. Every word has to be in the path. At most 200 are listed.",
            json!({"find": {"type": "string", "description": "Such as 'snare vinyl'"}}),
            &[]
        ),
        tool(
            "save_sound",
            "Keep a channel's sound as a preset for any song.",
            json!({"channel": int, "name": text, "replace": flag}),
            &["channel", "name"]
        ),
        tool(
            "save_song",
            "Save the song to its own file, or to a new one when 'path' is given. Never over another file. Before the first save over the person's version, a copy of it is kept next to it. Only when the person asks to save.",
            json!({"path": {"type": "string", "description": "A full path ending in .fbeat"}}),
            &[]
        ),
        tool(
            "open_song",
            "Open another .fbeat song. Refused while the open one has unsaved changes. Clears the undo steps.",
            json!({"path": text}),
            &["path"]
        ),
        tool("undo", "Undo the last change, whoever made it.", json!({}), &[]),
        tool("redo", "Redo what was undone.", json!({}), &[]),
        tool(
            "export",
            "Write the song to a new file: .wav, .flac, .mp3 (320 kbps, small enough to send), .mid for the notes, or .fbeat for a copy of the project. Never overwrites a file.",
            json!({"path": {"type": "string", "description": "A full path. Its ending decides the format"},
                "tracks": {"type": "boolean", "description": "Write each mixer insert to its own file as well, named after the path. Only .wav, .flac and .mp3"}}),
            &["path"]
        ),
    ])
}

/// Names of the note tools, with the amount each takes when none is given.
const CHANGES: [(&str, f64); 15] = [
    ("quantize", 1.0),
    ("transpose", 0.0),
    ("fit_scale", 0.0),
    ("legato", 0.0),
    ("strum", 0.15),
    ("humanize", 0.1),
    ("arp_up", 1.0),
    ("arp_down", 1.0),
    ("arp_updown", 1.0),
    ("arp_random", 1.0),
    ("chop", 1.0),
    ("reverse", 0.0),
    ("stretch", 2.0),
    ("ramp", 0.0),
    ("chord", 0.0),
];

pub fn arg<T: DeserializeOwned>(a: &Value, k: &str) -> Result<Option<T>, String> {
    match a.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone()).map(Some).map_err(|e| format!("'{k}' is not valid: {e}")),
    }
}
pub fn need<T: DeserializeOwned>(a: &Value, k: &str) -> Result<T, String> {
    arg(a, k)?.ok_or_else(|| format!("'{k}' is required"))
}
pub fn index(a: &Value, k: &str, len: usize) -> Result<usize, String> {
    let i: usize = need(a, k)?;
    match len {
        0 => Err(format!("There is no {k} {i}: the song has none yet.")),
        _ if i < len => Ok(i),
        _ => Err(format!("There is no {k} {i}. They run from 0 to {}.", len - 1)),
    }
}
pub fn number(a: &Value, k: &str, lo: f64, hi: f64) -> Result<Option<f64>, String> {
    match arg::<f64>(a, k)? {
        // The limits come from 32-bit numbers, so 0.05 may sit a hair outside of them.
        Some(v) if v >= lo - 1e-6 * lo.abs() && v <= hi + 1e-6 * hi.abs() => Ok(Some(v.clamp(lo, hi))),
        Some(_) => Err(format!("'{k}' must be from {} to {}", lo as f32, hi as f32)),
        None => Ok(None),
    }
}
pub fn no_strangers(a: &Value, known: &[&str]) -> Result<(), String> {
    for k in a.as_object().into_iter().flat_map(Map::keys) {
        if !known.contains(&k.as_str()) {
            return Err(format!("'{k}' is not known here. Use: {}", known.join(", ")));
        }
    }
    Ok(())
}

/// Takes out what was given as null. Some assistants name every argument and leave those they don't use empty.
pub fn without_nulls(a: &Value) -> Value {
    let mut a = a.clone();
    if let Some(m) = a.as_object_mut() {
        m.retain(|_, v| !v.is_null());
    }
    a
}
/// Refuses names that a tool does not have. Without this a misspelled one would be ignored and the call still say that it worked.
pub fn check_names(tool: &str, a: &Value) -> Result<(), String> {
    let known = known_names(tool).ok_or_else(|| format!("There is no tool '{tool}'."))?;
    let given = match a {
        Value::Null => return Ok(()),
        Value::Object(m) => m,
        _ => return Err("The arguments must be an object, such as {\"channel\": 0}.".into()),
    };
    match given.keys().find(|k| !known.contains(k)) {
        Some(k) if known.is_empty() => Err(format!("'{k}' is not known here. {tool} takes nothing.")),
        Some(k) => Err(format!("'{k}' is not known here. Use: {}", known.join(", "))),
        None => Ok(()),
    }
}
/// What a tool can be given.
fn known_names(tool: &str) -> Option<&'static Vec<String>> {
    static KNOWN: std::sync::LazyLock<std::collections::HashMap<String, Vec<String>>> = std::sync::LazyLock::new(|| {
        let all = list();
        let names = |t: &Value| t["inputSchema"]["properties"].as_object().map_or(vec![], |p| p.keys().cloned().collect());
        all.as_array().into_iter().flatten().map(|t| (t["name"].as_str().unwrap_or("").to_string(), names(t))).collect()
    });
    KNOWN.get(tool)
}

/// Changes only the named fields, and refuses names that do not exist.
fn merge<T: Serialize + DeserializeOwned>(target: &mut T, patch: &Value) -> Result<(), String> {
    let mut v = serde_json::to_value(&*target).map_err(|e| e.to_string())?;
    let m = v.as_object_mut().ok_or("nothing to set")?;
    for (k, x) in patch.as_object().ok_or("Settings must be an object")? {
        if !m.contains_key(k) {
            let known: Vec<_> = m.keys().cloned().collect();
            return Err(format!("There is no setting '{k}'. Use: {}", known.join(", ")));
        }
        m.insert(k.clone(), x.clone());
    }
    *target = serde_json::from_value(v).map_err(|e| format!("A setting is not valid: {e}"))?;
    Ok(())
}
/// The same, and says so when a number is out of range instead of quietly moving it.
fn turn<T: Settings + DeserializeOwned>(target: &mut T, patch: &Value) -> Result<(), String> {
    for (k, x) in patch.as_object().ok_or("Settings must be an object")? {
        if let (Some((_, r)), Some(x)) = (target.knob(k), x.as_f64())
            && !(r.lo as f64 - 1e-6..=r.hi as f64 + 1e-6).contains(&x)
        {
            return Err(format!("'{k}' must be from {} to {}", round(r.lo), round(r.hi)));
        }
    }
    merge(target, patch)
}
/// Turns the settings of an effect, whichever it is.
struct Turn<'a>(&'a Value);
impl Edit<String> for Turn<'_> {
    fn edit<T: Settings + DeserializeOwned>(self, settings: &mut T) -> Result<(), String> {
        let all = self.0.as_object().ok_or("Settings must be an object")?;
        settings.turn(all).unwrap_or_else(|| turn(settings, self.0))
    }
}
fn turn_effect(e: &mut Effect, patch: &Value) -> Result<(), String> {
    if patch.get("duck_from").is_some() {
        index(patch, "duck_from", INSERTS)?;
    }
    e.edit(Turn(patch))
}
/// Changes the first effect of each kind that the settings belong to.
fn quick_effects(ins: &mut Insert, fx: &Value) -> Result<(), String> {
    for (k, v) in fx.as_object().ok_or("'fx' must be an object")? {
        // A large effect takes its settings all together, under its own name.
        let whole = FxKind::ALL.iter().copied().find(|f| f.large() && format!("{f:?}") == *k);
        let kind = whole.or_else(|| effect_with(k)).ok_or_else(|| {
            format!("There is no effect setting '{k}'. get_sounds lists them with settings 'effects'.")
        })?;
        if !ins.fx.iter().any(|s| s.effect.kind() == kind) && ins.fx.len() >= MAX_SLOTS {
            return Err(format!("An insert holds {MAX_SLOTS} effects at most."));
        }
        let s = ins.effect(kind);
        if whole.is_some() {
            turn_effect(&mut s.effect, v)?;
        } else if k == kind.switch() {
            s.on = v.as_bool().ok_or_else(|| format!("'{k}' must be true or false"))?;
        } else {
            turn_effect(&mut s.effect, &json!({k: v}))?;
        }
    }
    Ok(())
}
/// Turns the settings of a Bass, whose names reach into its parts, such as `lfo1.rate` and `fx2.reverb_mix`.
pub fn turn_bass(b: &mut Bass, patch: &Value, channels: usize) -> Result<(), String> {
    turn_large(b, patch, "bass", &["character"], |b, _| Some(&mut b.fx), Bass::put)?;
    crate::bass::tame_chain(&mut b.fx);
    match b.dip_from {
        Some(c) if c >= channels => Err(format!("There is no channel {c} to dip under.")),
        _ => Ok(()),
    }
}
/// The same for a Synth, whose names can start with the layer they belong to, such as `stack2.osc1.level`.
pub fn turn_synth(s: &mut SuperSynth, patch: &Value) -> Result<(), String> {
    turn_large(s, patch, "super_synth", &["stack", "keep", "roll", "character"], |s, k| s.layer_mut(k).map(|x| &mut x.0.fx), SuperSynth::put)?;
    s.chains(crate::bass::tame_chain);
    Ok(())
}
/// The same for Strings, guitar and keys, such as `amp.drive`.
pub fn turn_strings(s: &mut StringsKeys, patch: &Value) -> Result<(), String> {
    turn_large(s, patch, "strings_keys", &["character", "copy"], |s, _| Some(&mut s.fx), StringsKeys::put)?;
    crate::bass::tame_chain(&mut s.fx);
    Ok(())
}
/// The same for a Sampler, whose names can start with the recording they belong to, such as `rec2.slice3.tune`.
pub fn turn_sampler(s: &mut SuperSampler, patch: &Value) -> Result<(), String> {
    let first = ["recs", "paths", "cuts", "ready", "keep", "character"];
    turn_large(s, patch, "super_sampler", &first, |s, k| (k == "effects").then_some(&mut s.fx), SuperSampler::put)?;
    crate::bass::tame_chain(&mut s.fx);
    Ok(())
}
/// Turns the settings of an instrument that has effects of its own and settings that are not numbers. Those in
/// `first` come before the rest, because they change what the others then turn.
fn turn_large<T: Settings>(
    t: &mut T,
    patch: &Value,
    kind: &str,
    first: &[&str],
    fx: impl for<'a> Fn(&'a mut T, &str) -> Option<&'a mut Vec<Slot>>,
    put: impl Fn(&mut T, &str, &Value) -> Option<Result<(), String>>,
) -> Result<(), String> {
    let all = patch.as_object().ok_or("Settings must be an object")?;
    let strange = |k: &str| format!("There is no setting '{k}'. get_sounds lists them with settings '{kind}'.");
    let last = |k: &str| k.rsplit('.').next().unwrap_or(k).to_string();
    let is_fx = |k: &str| last(k) == "effects";
    // How many synths there are comes first, then the effects, so that the settings of both can follow in the same call.
    let rank = |k: &str| {
        if is_fx(k) { first.len().saturating_sub(1) * 2 + 1 } else { first.iter().position(|f| *f == last(k)).map_or(usize::MAX, |i| i * 2) }
    };
    let mut keys: Vec<_> = all.keys().collect();
    keys.sort_by_key(|k| rank(k));
    for k in keys {
        let v = &all[k];
        if is_fx(k) {
            let list: Vec<Value> = serde_json::from_value(v.clone()).map_err(|_| format!("'{k}' must be a list"))?;
            let to = fx(t, k).ok_or_else(|| strange(k))?;
            chain(to, &list)?;
            if let Some(s) = to.iter().find(|s| !crate::bass::fits(s.effect.kind())) {
                return Err(format!("{:?} works in the mixer only. Use set_mixer.", s.effect.kind()));
            }
        } else if let Some((x, r)) = t.knob(k) {
            let new = v.as_f64().ok_or_else(|| format!("'{k}' must be a number"))?;
            if !(r.lo as f64 - 1e-6..=r.hi as f64 + 1e-6).contains(&new) {
                return Err(format!("'{k}' must be from {} to {}", round(r.lo), round(r.hi)));
            }
            *x = new as f32;
        } else {
            put(t, k, v).unwrap_or_else(|| Err(strange(k)))?;
        }
    }
    Ok(())
}
/// Turns the settings of Drums, whose names reach into its pads, such as `pad3.tune`.
pub fn turn_drums(d: &mut Drums, patch: &Value) -> Result<(), String> {
    let all = patch.as_object().ok_or("Settings must be an object")?;
    // A kit replaces everything, patterns find their pads by name, and an effect has to be there to be turned.
    let order = |k: &str| match k {
        "kit" => 0,
        "effects" => 1,
        "character" => 2,
        k if k.starts_with("pattern.") => 4,
        _ => 3,
    };
    let mut keys: Vec<_> = all.keys().collect();
    keys.sort_by_key(|k| order(k));
    for k in keys {
        let v = &all[k];
        if k == "effects" {
            let list: Vec<Value> = serde_json::from_value(v.clone()).map_err(|_| "'effects' must be a list")?;
            chain(&mut d.fx, &list)?;
            if let Some(s) = d.fx.iter().find(|s| !crate::drums::fits(s.effect.kind())) {
                return Err(format!("{:?} works in the mixer only. Use set_mixer. The kit has 'limit' of its own.", s.effect.kind()));
            }
        } else if let Some((x, r)) = d.knob(k) {
            let new = v.as_f64().ok_or_else(|| format!("'{k}' must be a number"))?;
            if !(r.lo as f64 - 1e-6..=r.hi as f64 + 1e-6).contains(&new) {
                return Err(format!("'{k}' must be from {} to {}", round(r.lo), round(r.hi)));
            }
            *x = new as f32;
        } else {
            d.put(k, v).unwrap_or_else(|| {
                Err(format!("There is no setting '{k}'. get_sounds lists them with settings 'drums'."))
            })?;
        }
    }
    crate::bass::tame_chain(&mut d.fx);
    Ok(())
}
/// Puts together the whole chain again, from effects that are there and new ones.
fn chain(fx: &mut Vec<Slot>, list: &[Value]) -> Result<(), String> {
    if list.len() > MAX_SLOTS {
        return Err(format!("There can be {MAX_SLOTS} effects at most in a chain."));
    }
    let old = std::mem::take(fx);
    let mut next = old.iter().map(|s| s.id).max().unwrap_or(0);
    for e in list {
        no_strangers(e, &["slot", "kind", "on", "settings"])?;
        let kind = arg::<FxKind>(e, "kind")?;
        let mut s = match arg::<u32>(e, "slot")? {
            Some(id) => {
                let s = old.iter().find(|s| s.id == id).ok_or_else(|| format!("There is no slot {id} there."))?;
                if fx.iter().any(|s| s.id == id) {
                    return Err(format!("Slot {id} is listed twice. Leave out 'slot' and give 'kind' for another."));
                }
                if kind.is_some_and(|k| k != s.effect.kind()) {
                    return Err(format!("Slot {id} is a {:?}.", s.effect.kind()));
                }
                s.clone()
            }
            None => {
                next += 1;
                let kind = kind.ok_or("Every effect needs a 'kind', or the 'slot' of one that is there")?;
                Slot { id: next, on: true, effect: Effect::new(kind) }
            }
        };
        s.on = arg(e, "on")?.unwrap_or(s.on);
        if let Some(v) = e.get("settings") {
            turn_effect(&mut s.effect, v)?;
        }
        fx.push(s);
    }
    Ok(())
}
/// Moves or changes an audio clip. `clip` may be a new one.
fn change_audio(p: &Project, c: &mut AudioClip, a: &Value) -> Result<(), String> {
    let num = |k, lo, hi| number(a, k, lo, hi).map(|v| v.map(|v| v as f32));
    c.offset = num("skip_seconds", 0.0, 36000.0)?.unwrap_or(c.offset);
    c.bpm = num("file_bpm", 0.0, 400.0)?.unwrap_or(c.bpm);
    if c.bpm > 0.0 && c.bpm < 20.0 {
        return Err("'file_bpm' must be 0, or from 20 to 400".into());
    }
    c.volume = num("volume", 0.0, 1.25)?.unwrap_or(c.volume);
    c.pitch = num("pitch", -24.0, 24.0)?.unwrap_or(c.pitch);
    c.fade_in = num("fade_in", 0.0, 600.0)?.unwrap_or(c.fade_in);
    c.fade_out = num("fade_out", 0.0, 600.0)?.unwrap_or(c.fade_out);
    c.tape = arg(a, "tape")?.unwrap_or(c.tape);
    c.reverse = arg(a, "reverse")?.unwrap_or(c.reverse);
    if c.tape && c.bpm > 0.0 {
        return Err("'tape' and 'file_bpm' both decide the speed, so use one of them.".into());
    }
    if let Some(b) = number(a, "bar", 0.0, 1999.0)? {
        c.start = (b * p.meter.bar() as f64).round() as u32;
    }
    if let Some(b) = number(a, "bars", 0.0625, 2000.0)? {
        c.len = ((b * p.meter.bar() as f64).ceil() as u32).clamp(STEP, MAX_TICK);
    }
    if a.get("lane").is_some() {
        c.lane = index(a, "lane", LANES)?;
    }
    if a.get("insert").is_some() {
        c.insert = index(a, "insert", p.inserts.len())?;
    }
    Ok(())
}
fn round(v: f32) -> f64 {
    (v as f64 * 1e4).round() / 1e4
}

/// A key, or for Drums the name or number of a pad.
fn key_in(c: &Channel, v: Option<&Value>) -> Result<u8, String> {
    let pad = |d: &Drums| v.and_then(Value::as_str).and_then(|n| d.find(n)).map(|i| d.pads[i].key);
    match (&c.instrument, parse_key(v)) {
        (Instrument::Drums(d), Err(e)) => pad(d).ok_or(e),
        (_, k) => k,
    }
}
pub fn parse_key(v: Option<&Value>) -> Result<u8, String> {
    let bad = || format!("'{}' is not a key. Use 0-127 or a name such as F#4.", v.unwrap_or(&Value::Null));
    let k = match v {
        None => STEP_KEY as i64,
        Some(Value::String(s)) => {
            let split = s.find(|c: char| c == '-' || c.is_ascii_digit()).ok_or_else(bad)?;
            let (name, octave) = s.split_at(split);
            let mut it = name.chars();
            let base = match it.next().map(|c| c.to_ascii_uppercase()) {
                Some('C') => 0,
                Some('D') => 2,
                Some('E') => 4,
                Some('F') => 5,
                Some('G') => 7,
                Some('A') => 9,
                Some('B') => 11,
                _ => return Err(bad()),
            };
            let shift = match it.as_str() {
                "" => 0,
                "#" => 1,
                "b" => -1,
                _ => return Err(bad()),
            };
            octave.parse::<i64>().ok().filter(|o| (0..=10).contains(o)).ok_or_else(bad)? * 12 + base + shift
        }
        Some(v) => v.as_i64().ok_or_else(bad)?,
    };
    u8::try_from(k).ok().filter(|k| *k < 128).ok_or_else(bad)
}

/// Lists what a measured instrument can be.
fn with_bodies(mut v: Value, names: Vec<&str>) -> Value {
    v["body"]["one_of"] = json!(names);
    v
}
/// Always says what a measured instrument is, even when that is the default.
fn with(mut v: Value, key: &str, text: &str) -> Value {
    v[key] = text.into();
    v
}
fn sound_of(i: &Instrument) -> (&'static str, Value) {
    match i {
        Instrument::Synth(s) => ("synth", changed(s, &Synth::default())),
        Instrument::Bass(s) => ("bass", s.changed()),
        Instrument::SuperSynth(s) => ("super_synth", s.changed()),
        Instrument::StringsKeys(s) => ("strings_keys", s.changed()),
        Instrument::SuperSampler(s) => {
            // An instrument of many recordings would fill pages.
            const SHOWN: usize = 12;
            let mut v = s.changed();
            if let Some(m) = v.as_object_mut().filter(|_| s.recs.len() > SHOWN) {
                m.retain(|k, _| crate::super_synth::split(k).is_none_or(|(what, i, _)| what != "rec" || i < SHOWN));
                m.insert("note".into(), format!("Only the first {SHOWN} recordings are listed. get_sample with 'rec' tells about the others").into());
            }
            ("super_sampler", v)
        }
        Instrument::Drums(s) => ("drums", s.changed()),
        Instrument::Fm(s) => ("fm", changed(s, &Fm::default())),
        Instrument::Pluck(s) => ("pluck", changed(s, &Pluck::default())),
        Instrument::Drum(d) => ("drum", changed(d, &Drum::default())),
        Instrument::Struck(s) => ("struck", with(changed(s, &Struck::default()), "body", s.body.name())),
        Instrument::Held(s) => ("held", with(changed(s, &Held::default()), "body", s.body.name())),
        Instrument::Organ(s) => ("organ", changed(s, &Organ::default())),
        Instrument::Sampler(s) => ("sample", changed(s, &Sampler::default())),
        Instrument::Plugin(p) => ("plugin", json!({"name": p.name, "id": p.id.to_string()})),
    }
}

/// Leaves out whatever is as it always is.
fn differs(v: Value, base: Value) -> Value {
    let mut v = v;
    if let (Some(m), Some(b)) = (v.as_object_mut(), base.as_object()) {
        m.retain(|k, x| b.get(k) != Some(x));
    }
    v
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}
/// The icon and color asked for, of a track or a section.
fn look(a: &Value) -> Result<(Option<String>, Option<[u8; 3]>), String> {
    let icon = arg::<String>(a, "icon")?;
    if let Some(i) = icon.as_deref().filter(|i| !i.is_empty() && crate::tracks::icon(i).is_none()) {
        let all: Vec<_> = crate::tracks::ICONS.iter().map(|i| i.0).collect();
        return Err(format!("There is no icon '{i}'. Use one of: {}.", all.join(", ")));
    }
    let color = arg::<String>(a, "color")?.map(|c| {
        let n = c.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok());
        n.map(|n| [(n >> 16) as u8, (n >> 8) as u8, n as u8]).ok_or(format!("'{c}' is not a color such as #4f9da6"))
    });
    Ok((icon, color.transpose()?))
}
fn sections(p: &Project) -> Value {
    let mut bar = 0;
    let all = p.all_sections().into_iter().enumerate().map(|(i, s)| {
        bar += s.bars;
        let mut v = json!({"section": i, "name": s.name, "bar": bar - s.bars, "bars": s.bars});
        if !s.icon.is_empty() {
            v["icon"] = json!(s.icon);
        }
        if let Some(c) = s.color {
            v["color"] = json!(hex(c));
        }
        v
    });
    all.collect()
}

pub fn describe(p: &Project) -> Value {
    let channels: Vec<_> = p.channels.iter().enumerate().map(|(i, c)| {
        let (kind, settings) = sound_of(&c.instrument);
        let v = json!({"channel": i, "name": c.name, "preset": c.sound, "kind": kind, "settings": settings, "volume": c.volume, "pan": c.pan, "mute": c.mute, "solo": c.solo,
            "insert": c.insert, "pitch": c.pitch, "mono": c.mono, "glide": c.glide, "cut": c.cut, "swing": c.swing});
        differs(v, json!({"pan": 0.0, "mute": false, "solo": false, "pitch": 0.0, "mono": false, "glide": 0.0, "cut": 0, "swing": 1.0}))
    }).collect();
    let patterns: Vec<_> = p
        .patterns
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let used: Map<_, _> = x
                .notes
                .iter()
                .enumerate()
                .filter(|n| !n.1.is_empty())
                .map(|(c, n)| (c.to_string(), json!(n.len())))
                .collect();
            json!({"pattern": i, "name": x.name, "steps": x.steps, "notes_by_channel": used})
        })
        .collect();
    let bar = |t: u32| t as f64 / p.meter.bar() as f64;
    let clips: Vec<_> = p
        .clips
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let skip = c.offset as f64 / STEP as f64;
            let v =
                json!({"clip": i, "pattern": c.pattern, "lane": c.lane, "bar": bar(c.start), "bars": bar(c.len), "skip": skip});
            differs(v, json!({"skip": 0.0}))
        })
        .collect();
    let base = Project::empty().inserts;
    let mut used = [false; INSERTS];
    used[0] = true;
    p.channels.iter().for_each(|c| used[c.insert] = true);
    p.audio.iter().for_each(|c| used[c.insert] = true);
    for i in &p.inserts {
        used[i.output] = true;
        i.sends.iter().for_each(|s| used[s.to] = true);
    }
    let mixer: Vec<_> = (p.inserts.iter().zip(&base).enumerate())
        .filter(|(i, (x, b))| used[*i] || x != b)
        .map(|(i, (x, _))| {
            let plugins: Vec<_> = x.plugins.iter().map(|s| json!({"name": s.plugin.name, "id": s.plugin.id.to_string(), "on": s.on})).collect();
            let effects: Vec<_> = (x.fx.iter())
                .map(|s| json!({"slot": s.id, "kind": s.effect.kind(), "on": s.on, "settings": s.effect.changed()}))
                .collect();
            let v = json!({"insert": i, "name": x.name, "volume": x.volume, "pan": x.pan, "mute": x.mute, "solo": x.solo,
                "effects": effects, "plugins": plugins, "output": x.output, "sends": x.sends});
            differs(v, json!({"pan": 0.0, "mute": false, "solo": false, "effects": [], "plugins": [], "output": 0, "sends": []}))
        })
        .collect();
    let mut copy = p.clone();
    let automation: Vec<_> = p
        .curves
        .iter()
        .map(|c| {
            let mut real = |v: f32| auto::setting(&mut copy, &c.target).map_or(v, |s| s.range.real(v));
            let points: Vec<_> = c
                .points
                .iter()
                .map(|q| json!({"bar": bar(c.start + q.tick), "value": real(q.value), "hold": q.hold}))
                .collect();
            json!({"controls": p.target_name(&c.target), "target": c.target, "lane": c.lane, "bar": bar(c.start), "bars": bar(c.len), "points": points})
        })
        .collect();
    let audio: Vec<_> = p.audio.iter().enumerate().map(|(i, c)| {
        let v = json!({"clip": i, "path": c.path, "lane": c.lane, "bar": bar(c.start), "bars": bar(c.len), "skip_seconds": c.offset, "volume": c.volume, "insert": c.insert, "file_bpm": c.bpm,
            "pitch": c.pitch, "tape": c.tape, "reverse": c.reverse, "fade_in": c.fade_in, "fade_out": c.fade_out});
        differs(v, json!({"skip_seconds": 0.0, "file_bpm": 0.0, "pitch": 0.0, "tape": false, "reverse": false, "fade_in": 0.0, "fade_out": 0.0}))
    }).collect();
    let tracks: Vec<_> = (0..LANES)
        .filter(|i| p.lane_used(*i))
        .map(|i| {
            let l = p.lane_look(i);
            let v = json!({"lane": i, "name": l.name, "icon": l.icon, "color": hex(l.color), "mute": p.lane_mute(i), "hidden": p.lane_hidden(i)});
            differs(v, json!({"mute": false, "hidden": false}))
        })
        .collect();
    let mut all = json!({"sections": sections(p), "tracks": tracks, "audio_clips": audio, "automation": automation, "bpm": p.bpm, "swing": p.swing, "time_signature": p.meter, "steps_per_bar": p.meter.steps(), "song_bars": bar(p.song_len()), "channels": channels, "patterns": patterns, "clips": clips, "mixer": mixer});
    if !p.midi_links.is_empty() {
        let knob = |l: &Link| json!({"control": l.control, "midi_channel": l.channel + 1, "turn": l.turn, "turns": p.target_name(&l.target), "target": l.target});
        all["midi_knobs"] = p.midi_links.iter().map(knob).collect();
    }
    all
}

fn pattern_notes(p: &Project, i: usize) -> Value {
    let x = &p.patterns[i];
    let step = |t: u32| t as f64 / STEP as f64;
    let channels: Vec<_> = x
        .notes
        .iter()
        .enumerate()
        .filter(|(_, n)| !n.is_empty())
        .map(|(ch, notes)| {
            let notes: Vec<_> = notes
                .iter()
                .map(|n| {
                    let mut v = json!({"step": step(n.start), "length": step(n.len), "key": n.key, "velocity": n.vel});
                    if n.slide {
                        v["slide"] = json!(true);
                    }
                    for (k, x, plain) in [
                        ("pan", n.feel.pan, 0.0),
                        ("fine", n.feel.fine, 0.0),
                        ("filter", n.feel.filter, 0.0),
                        ("release", n.feel.release, 1.0),
                        ("sweep", n.feel.sweep, 0.0),
                        ("bend", n.feel.bend, 0.0),
                    ] {
                        if x != plain {
                            v[k] = json!(x);
                        }
                    }
                    v
                })
                .collect();
            json!({"channel": ch, "name": p.channels[ch].name, "notes": notes})
        })
        .collect();
    json!({"pattern": i, "name": x.name, "steps": x.steps, "channels": channels})
}

/// 32-bit floats print with a long tail as JSON; four decimals are plenty to read.
fn tidy(mut v: Value) -> Value {
    match &mut v {
        Value::Number(n) if n.is_f64() => return json!((n.as_f64().unwrap_or(0.0) * 1e4).round() / 1e4),
        Value::Array(a) => a.iter_mut().for_each(|x| *x = tidy(x.take())),
        Value::Object(o) => o.values_mut().for_each(|x| *x = tidy(x.take())),
        _ => {}
    }
    v
}

/// The setting that a call names with 'channel' or 'insert', 'slot' and 'setting', and its name.
fn target_of(p: &mut Project, a: &Value) -> Result<(Target, String), String> {
    let owner = match (a.get("channel"), a.get("insert")) {
        (Some(_), None) => Some(Owner::Channel(index(a, "channel", p.channels.len())?)),
        (None, Some(_)) => Some(Owner::Insert(index(a, "insert", INSERTS)?)),
        (None, None) => None,
        _ => return Err("Give either 'channel' or 'insert'.".into()),
    };
    let name: String = need(a, "setting")?;
    // The large effects share names such as lfo1.rate, so there the slot decides, or else the first
    // effect that has it.
    let slot = arg::<u32>(a, "slot")?;
    let shared = match owner {
        Some(Owner::Insert(i)) if effect_with(&name).is_none() && !matches!(name.as_str(), "volume" | "pan") => {
            let mut large = p.inserts[i].fx.iter_mut().filter(|s| s.effect.kind().large() && slot.is_none_or(|id| s.id == id));
            large.find_map(|s| s.effect.knob(&name).is_some().then_some(Owner::Effect(i, s.id)))
        }
        _ => None,
    };
    let owner = match (shared.or(owner), effect_with(&name)) {
        (Some(Owner::Insert(i)), Some(k)) => {
            let mut fits = p.inserts[i].fx.iter().filter(|s| s.effect.kind() == k);
            let s = fits.find(|s| slot.is_none_or(|id| s.id == id));
            let s = s.ok_or_else(|| {
                format!(
                    "'{name}' belongs to {k:?}, which is not there on insert {i}. Add it with set_mixer first."
                )
            })?;
            Some(Owner::Effect(i, s.id))
        }
        (o, _) => o,
    };
    let target = match owner {
        Some(o) => o.target(&name),
        None if name == "tempo" => Target::Tempo,
        None => return Err("Give either 'channel' or 'insert'. Only 'tempo' needs neither.".into()),
    };
    Ok((target, name))
}

/// Runs a tool that only needs the song. `None` means the tool is not one of these.
/// On an error the song is left exactly as it was.
pub fn edit(song: &mut Project, name: &str, a: &Value, own: &[Preset]) -> Option<Result<Value, String>> {
    known_names(name)?;
    let (a, mut p) = (&without_nulls(a), song.clone());
    let mut r = check_names(name, a).and_then(|_| run(&mut p, name, a, own)).transpose()?;
    if let Ok(v) = &mut r {
        p.sanitize();
        // What a setting was and is, so that the person can be told.
        let at = |k: &str| a[k].as_u64().map(|i| i as usize);
        let changed = match name {
            "set_mixer" => at("insert").map(|i| changes(&insert_flat(&song.inserts[i]), &insert_flat(&p.inserts[i]))),
            "set_channel" => {
                at("channel").map(|i| changes(&channel_flat(&song.channels[i]), &channel_flat(&p.channels[i])))
            }
            _ => None,
        };
        // A whole new sound changes everything, which says nothing.
        if let Some(c) = changed.filter(|c| (1..=16).contains(&c.len())) {
            v["changed"] = json!(c);
        }
        if name == "set_mixer" && a.get("effects").is_some() {
            v["effects_in_order"] = json!(
                p.inserts[at("insert").unwrap_or(0)].fx.iter().map(|s| json!(s.effect.kind())).collect::<Vec<_>>()
            );
        }
        *song = p;
    }
    Some(r.map(tidy))
}

/// The settings of a thing under plain names, to compare before and after.
type Flat = std::collections::BTreeMap<String, Value>;
fn flatten(v: Value, name: &str, out: &mut Flat) {
    match v {
        Value::Object(o) => o.into_iter().for_each(|(k, v)| flatten(v, &k, out)),
        v => _ = out.insert(name.into(), v),
    }
}
fn insert_flat(x: &Insert) -> Flat {
    let mut out = Flat::new();
    for (k, v) in [
        ("volume", json!(x.volume)),
        ("pan", json!(x.pan)),
        ("mute", json!(x.mute)),
        ("solo", json!(x.solo)),
        ("name", json!(x.name)),
    ] {
        out.insert(k.into(), v);
    }
    out.insert("output".into(), json!(x.output));
    out.insert("sends".into(), json!(x.sends));
    for s in &x.fx {
        let switch = s.effect.kind().switch();
        // Only the first of a kind has these short names, as in 'fx'.
        if !out.contains_key(switch) {
            out.insert(switch.into(), json!(s.on));
            flatten(json!(s.effect), "", &mut out);
        }
    }
    out
}
fn channel_flat(c: &Channel) -> Flat {
    let mut out = Flat::new();
    flatten(json!(c), "", &mut out);
    out.remove("color");
    out
}
fn changes(was: &Flat, is: &Flat) -> Vec<Value> {
    let new = |(k, v): (&String, &Value)| {
        let old = was.get(k).cloned().unwrap_or(json!("off"));
        (old != *v).then(|| json!({"setting": k, "was": old, "is": v}))
    };
    is.iter().filter_map(new).collect()
}

pub fn run(p: &mut Project, name: &str, a: &Value, own: &[Preset]) -> Result<Option<Value>, String> {
    let ok = |s: String| Ok(Some(json!({"done": s})));
    match name {
        "get_song" => Ok(Some(describe(p))),
        "get_pattern" => Ok(Some(pattern_notes(p, index(a, "pattern", p.patterns.len())?))),
        "set_song" => {
            no_strangers(a, &["bpm", "swing", "time_signature"])?;
            let meter = arg::<String>(a, "time_signature")?.map(Meter::try_from).transpose()?;
            if let Some(v) = number(a, "bpm", 20.0, 400.0)? {
                p.bpm = v as f32;
            }
            if let Some(v) = number(a, "swing", 0.0, 1.0)? {
                p.swing = v as f32;
            }
            p.set_meter(meter.unwrap_or(p.meter));
            ok(format!("{} BPM, swing {}, {} with {} steps in a bar", p.bpm, p.swing, p.meter, p.meter.steps()))
        }
        "get_sounds" => Ok(Some(sounds(a, own)?)),
        "get_style" => Ok(Some(crate::styles::guide(a, own)?)),
        "get_skill" => Ok(Some(crate::skills::get(a)?)),
        "start_song" => Ok(Some(crate::styles::start(p, a, own)?)),
        "apply_recipe" => Ok(Some(crate::skills::apply(p, a, own)?)),
        "clear_song" => {
            *p = Project::empty();
            while !p.channels.is_empty() {
                p.remove_channel(0);
            }
            ok("Cleared the song".into())
        }
        "batch" => {
            let mut out = vec![];
            for (i, c) in need::<Vec<Value>>(a, "calls")?.iter().enumerate() {
                no_strangers(c, &["tool", "args"])?;
                let t: String = need(c, "tool")?;
                let fail = |e: String| format!("Call {i} ({t}) failed, so nothing was changed: {e}");
                if t == "batch" {
                    return Err(fail("A batch cannot hold another".into()));
                }
                let args = c.get("args").map_or(json!({}), without_nulls);
                check_names(&t, &args).map_err(fail)?;
                let r = run(p, &t, &args, own).map_err(fail)?;
                p.sanitize();
                out.push(r.ok_or_else(|| fail("It cannot run in a batch".into()))?);
            }
            Ok(Some(json!({"done": format!("{} edits", out.len()), "results": out})))
        }
        "add_kit" => {
            let name: String = need(a, "kit")?;
            let known = || presets::kits().iter().map(|k| k.name).collect::<Vec<_>>().join(", ");
            let kit = presets::kits().into_iter().find(|k| k.name.eq_ignore_ascii_case(&name));
            let kit = kit.ok_or_else(|| format!("There is no kit '{name}'. Use: {}", known()))?;
            if p.channels.len() + kit.parts.len() > MAX_CHANNELS {
                return Err(format!("The kit has {} channels, and the limit is {MAX_CHANNELS} in a song.", kit.parts.len()));
            }
            let made: Vec<_> = (p.add_kit(kit))
                .map(|i| json!({"channel": i, "name": p.channels[i].name, "insert": p.channels[i].insert}))
                .collect();
            Ok(Some(json!({"done": format!("Added the {name} kit"), "channels": made})))
        }
        "add_channel" => {
            if p.channels.len() >= MAX_CHANNELS {
                return Err(format!("The limit is {MAX_CHANNELS} channels."));
            }
            let kind: Option<String> = arg(a, "kind")?;
            let plain = match kind.as_deref() {
                None if a.get("preset").is_none() => return Err("Give a 'preset' or a 'kind'.".into()),
                None | Some("synth") => Instrument::Synth(Synth::default()),
                Some("bass") => Instrument::Bass(Box::default()),
                Some("super_synth") => Instrument::SuperSynth(Box::default()),
                Some("strings_keys") => Instrument::StringsKeys(Box::default()),
                Some("super_sampler") => {
                    let mut s = SuperSampler::default();
                    if let Some(path) = arg::<String>(a, "path")? {
                        recordings::add(&mut s, &[path.into()], None, STEP_KEY)?;
                    }
                    Instrument::SuperSampler(Box::new(s))
                }
                Some("drums") => Instrument::Drums(Box::default()),
                Some("fm") => Instrument::Fm(Fm::default()),
                Some("pluck") => Instrument::Pluck(Pluck::default()),
                Some("struck") => Instrument::Struck(Struck::default()),
                Some("held") => Instrument::Held(Held::default()),
                Some("organ") => Instrument::Organ(Organ::default()),
                Some("kick") => Instrument::Drum(Drum::new(DrumKind::Kick)),
                Some("snare") => Instrument::Drum(Drum::new(DrumKind::Snare)),
                Some("clap") => Instrument::Drum(Drum::new(DrumKind::Clap)),
                Some("hat") => Instrument::Drum(Drum::new(DrumKind::Hat)),
                Some("sample") => {
                    if a.get("clip").is_some() {
                        let c = p.audio[index(a, "clip", p.audio.len())?].clone();
                        let x = crate::files::load_audio(std::path::Path::new(&c.path))?;
                        Instrument::Sampler(crate::sampling::of_clip(&c, &x, &auto::Tempo::new(p)))
                    } else {
                        let path: String = need(a, "path")?;
                        crate::files::load_audio(std::path::Path::new(&path))?;
                        Instrument::Sampler(Sampler { path, ..Sampler::default() })
                    }
                }
                Some(k) => return Err(format!("There is no kind '{k}'.")),
            };
            let name = need::<String>(a, "name")?;
            let names = a.get("insert").map(|_| p.inserts.clone());
            let i = p.add_channel(&name, plain);
            if let Some(old) = names {
                p.inserts = old; // it goes to a chosen insert, so none gets its name
            }
            let mut patch = a.as_object().cloned().unwrap_or_default();
            ["kind", "path", "clip"].iter().for_each(|k| drop(patch.remove(*k)));
            set_channel(p, i, patch, own)?;
            Ok(Some(json!({"done": format!("Added {}", p.channels[i].name), "channel": i, "insert": p.channels[i].insert})))
        }
        "set_channel" => {
            let i = index(a, "channel", p.channels.len())?;
            let mut patch = a.as_object().cloned().unwrap_or_default();
            patch.remove("channel");
            set_channel(p, i, patch, own)?;
            ok(format!("Changed {}", p.channels[i].name))
        }
        "slice_sample" => {
            no_strangers(a, &["channel", "parts", "every", "at", "sensitivity", "into_pattern", "file_bpm", "rec", "snap", "order"])?;
            let bpm = number(a, "file_bpm", 20.0, 400.0)?.map(|b| b as f32);
            let i = index(a, "channel", p.channels.len())?;
            let into = a.get("into_pattern").map(|_| index(a, "into_pattern", p.patterns.len())).transpose()?;
            if ["parts", "every", "at"].iter().filter(|k| a.get(**k).is_some()).count() > 1 {
                return Err("Give only one of 'parts', 'every' and 'at'.".into());
            }
            let song = p.bpm;
            let big = matches!(p.channels[i].instrument, Instrument::SuperSampler(_));
            let mut s = if big {
                let r = one_rec(a, large(p, i)?)?.1;
                let mut s = Sampler { path: r.set.path.clone(), ..Sampler::default() };
                (s.start, s.end, s.file_bpm) = (r.set.start, r.set.end, r.set.bpm);
                s
            } else {
                sampler(p, i)?.clone()
            };
            let s = &mut s;
            let sound = crate::files::load_audio(std::path::Path::new(&s.path))?;
            let cuts = if let Some(n) = number(a, "parts", 1.0, 64.0)? {
                Cuts::Parts(n as usize)
            } else if let Some(n) = number(a, "every", 0.25, 256.0)? {
                let own = bpm.or(s.follows()).unwrap_or_else(|| own_tempo(s, &sound, song));
                Cuts::Every(n as f32 * 15.0 / own)
            } else if let Some(v) = arg::<Vec<f32>>(a, "at")? {
                Cuts::At(v)
            } else {
                Cuts::Hits(number(a, "sensitivity", 0.0, 1.0)?.unwrap_or(0.5) as f32)
            };
            if big {
                let rec = one_rec(a, large(p, i)?)?.0;
                let n = recordings::slice(large(p, i)?, rec, &sound, cuts, arg(a, "snap")?.unwrap_or(true));
                if n == 0 {
                    return Err("None of those moments is inside the file.".into());
                }
                if let Some(t) = into {
                    recordings::write_slices(p, i, t, rec, &sound, bpm, arg(a, "order")?.unwrap_or(recordings::Order::Same))?;
                }
                let r = &large(p, i)?.recs[rec];
                return Ok(Some(json!({"done": format!("Cut into {n} slices"), "slices": n, "first_key": r.key_of(0), "begins_seconds": r.cuts})));
            }
            let n = p.slice(i, &sound, cuts);
            if n == 0 {
                return Err("None of those moments is inside the file.".into());
            }
            if let Some(t) = into {
                p.play_slices(i, t, &sound, bpm);
            }
            let begins = &sampler(p, i)?.slices;
            Ok(Some(
                json!({"done": format!("Cut into {n} slices"), "slices": n, "first_key": STEP_KEY, "begins_seconds": begins}),
            ))
        }
        "set_slice" => {
            no_strangers(a, &["channel", "slice", "level", "pan", "tune", "reverse", "begin", "split_at", "remove", "rec"])?;
            let i = index(a, "channel", p.channels.len())?;
            if matches!(p.channels[i].instrument, Instrument::SuperSampler(_)) {
                let (n, r) = one_rec(a, large(p, i)?)?;
                if ["level", "pan", "tune", "reverse"].iter().any(|k| a.get(*k).is_some()) {
                    return Err(format!("Turn these with set_channel, as settings such as rec{}.slice1.tune.", n + 1));
                }
                if a.get("slice").is_some() {
                    let k = index(a, "slice", r.cuts.len())?;
                    if arg(a, "remove")?.unwrap_or(false) {
                        r.join(k);
                    } else if let Some(t) = number(a, "begin", 0.0, 36000.0)? {
                        r.move_cut(k, t as f32);
                    }
                }
                if let Some(t) = number(a, "split_at", 0.0, 36000.0)? {
                    r.cut(t as f32).ok_or("There is a cut there already, or no room for another.")?;
                }
                return Ok(Some(json!({"done": "Changed the slices", "begins_seconds": r.cuts})));
            }
            let s = sampler(p, i)?;
            let split = number(a, "split_at", 0.0, 36000.0)?;
            if a.get("slice").is_none() && split.is_none() {
                return Err("Give 'slice' or 'split_at'.".into());
            }
            if a.get("slice").is_some() {
                if s.slices.is_empty() {
                    return Err("That sample has no slices yet. slice_sample makes them.".into());
                }
                let n = index(a, "slice", s.slices.len())?;
                if arg(a, "remove")?.unwrap_or(false) {
                    s.join(n);
                } else {
                    let of = |k, r: Range| number(a, k, r.lo as f64, r.hi as f64).map(|v| v.map(|v| v as f32));
                    let (level, pan, tune) = (of("level", Pad::LEVEL)?, of("pan", Pad::PAN)?, of("tune", Pad::TUNE)?);
                    let reverse = arg(a, "reverse")?;
                    let d = s.pad_mut(n);
                    d.level = level.unwrap_or(d.level);
                    d.pan = pan.unwrap_or(d.pan);
                    d.tune = tune.unwrap_or(d.tune);
                    d.reverse = reverse.unwrap_or(d.reverse);
                    if let Some(t) = number(a, "begin", 0.0, 36000.0)? {
                        s.move_cut(n, t as f32);
                    }
                }
            }
            if let Some(t) = split {
                let x = crate::files::load_audio(std::path::Path::new(&s.path))?;
                if t as f32 >= x.frames.len() as f32 / x.rate {
                    return Err("The file ends before 'split_at'.".into());
                }
                s.cut_first(&x);
                s.cut(t as f32).ok_or("There is a cut there already, or no key left for another slice.")?;
            }
            let all: Vec<_> = (s.slices.iter().enumerate())
                .map(|(n, t)| {
                    let d = s.pad(n);
                    let v = json!({"slice": n, "key": key_name((s.root as usize + n).min(127) as u8), "begin": t, "level": d.level, "pan": d.pan, "tune": d.tune, "reverse": d.reverse});
                    differs(v, json!({"level": 1.0, "pan": 0.0, "tune": 0.0, "reverse": false}))
                })
                .collect();
            Ok(Some(json!({"done": "Changed the slices", "slices": all})))
        }
        "load_recording" => load_recording(p, a),
        "time_recording" => {
            no_strangers(a, &["channel", "rec", "bpm", "first_beat", "sensitivity"])?;
            let (i, song) = (index(a, "channel", p.channels.len())?, p.bpm);
            let (bpm, first) = (number(a, "bpm", 20.0, 400.0)?, number(a, "first_beat", 0.0, 36000.0)?);
            let faint = number(a, "sensitivity", 0.0, 1.0)?.unwrap_or(0.5) as f32;
            let r = one_rec(a, large(p, i)?)?.1;
            let x = crate::files::load_audio(std::path::Path::new(&r.set.path))?;
            let off = recordings::find_beats(r, &x, bpm.map(|v| v as f32), first.map(|v| v as f32), faint, song)?;
            Ok(Some(json!({"done": "Found its beats", "beats_marked": r.marks.len(), "bpm": round(r.set.bpm), "first_beat_seconds": round(r.marks[0][0]),
                "largest_sway_ms": (off * 1000.0).round(), "note": "Play it with one long note that starts on a beat."})))
        }
        "edit_recording" => {
            no_strangers(a, &["channel", "rec", "steps"])?;
            let i = index(a, "channel", p.channels.len())?;
            let steps: Vec<crate::editing::Step> = need(a, "steps")?;
            let r = one_rec(a, large(p, i)?)?.1;
            let x = crate::files::load_audio(std::path::Path::new(&r.set.path))?;
            let (path, secs) = recordings::edit(r, &x, &steps)?;
            Ok(Some(json!({"done": format!("Edited {}", r.title()), "path": path, "seconds": round(secs)})))
        }
        "upgrade_sampler" => {
            no_strangers(a, &["channel"])?;
            let i = index(a, "channel", p.channels.len())?;
            let new = SuperSampler::from_old(sampler(p, i)?);
            p.channels[i].instrument = Instrument::SuperSampler(Box::new(new));
            ok(format!("{} is a large Sampler now", p.channels[i].name))
        }
        "get_sample" => {
            no_strangers(a, &["channel", "clip", "path", "sensitivity", "rec"])?;
            let mut more = None;
            let path = match (a.get("channel"), a.get("clip"), arg::<String>(a, "path")?) {
                (Some(_), None, None) => {
                    let i = index(a, "channel", p.channels.len())?;
                    if matches!(p.channels[i].instrument, Instrument::SuperSampler(_)) {
                        let r = one_rec(a, large(p, i)?)?.1;
                        more = Some(json!({"settings": changed(&r.set, &Default::default()), "cuts": r.cuts, "marks": r.marks.len()}));
                        r.set.path.clone()
                    } else {
                        sampler(p, i)?.path.clone()
                    }
                }
                (None, Some(_), None) => p.audio[index(a, "clip", p.audio.len())?].path.clone(),
                (None, None, Some(p)) => p,
                _ => return Err("Give one of 'channel', 'clip' and 'path'.".into()),
            };
            let sensitivity = number(a, "sensitivity", 0.0, 1.0)?.unwrap_or(0.5) as f32;
            let file = std::path::Path::new(&path);
            let x = crate::files::load_audio(file)?;
            let name = file.file_stem().unwrap_or_default().to_string_lossy();
            let mut v = crate::sampling::describe(&x, &name, p.bpm, sensitivity);
            v["path"] = json!(path);
            if let Some(m) = more {
                v["recording"] = m;
            }
            Ok(Some(v))
        }
        "tidy_sample" => {
            no_strangers(a, &["channel", "trim", "full_level", "find_key", "fit_tempo", "file_bpm", "rec"])?;
            let i = index(a, "channel", p.channels.len())?;
            let song = p.bpm;
            let own = number(a, "file_bpm", 20.0, 400.0)?;
            let on = |k| arg::<bool>(a, k).map(|v| v.unwrap_or(false));
            let (trim, level, key, fit) = (on("trim")?, on("full_level")?, on("find_key")?, on("fit_tempo")?);
            if !(trim || level || key || fit) {
                return Err("Ask for at least one of 'trim', 'full_level', 'find_key' and 'fit_tempo'.".into());
            }
            if matches!(p.channels[i].instrument, Instrument::SuperSampler(_)) {
                let r = one_rec(a, large(p, i)?)?.1;
                let x = crate::files::load_audio(std::path::Path::new(&r.set.path))?;
                if trim {
                    recordings::trim(r, &x);
                }
                if level {
                    recordings::full_level(r, &x);
                }
                if fit {
                    recordings::fit_tempo(r, &x, own.map(|b| b as f32), song);
                }
                if key && !recordings::find_key(r, &x) {
                    return Err("It has no single clear note. If you know its note, set rec1.root to that key with set_channel.".into());
                }
                return Ok(Some(json!({"done": "Tidied the recording", "recording": changed(&r.set, &Default::default())})));
            }
            let s = sampler(p, i)?;
            let x = crate::files::load_audio(std::path::Path::new(&s.path))?;
            if trim {
                crate::sampling::trim(s, &x);
            }
            if level {
                s.level = crate::sampling::full_level(s, &x);
            }
            if fit {
                s.file_bpm = own.map_or_else(|| own_tempo(s, &x, song), |b| b as f32);
            }
            if key {
                if !s.slices.is_empty() {
                    return Err("It is cut into slices, which each play at their own pitch. Remove them first by setting 'slices' to [].".into());
                }
                if !crate::sampling::find_key(s, &x) {
                    return Err(
                        "It has no single clear note. If you know its note, set 'root' to that key with set_channel."
                            .into(),
                    );
                }
            }
            Ok(Some(
                json!({"done": "Tidied the sample", "start": s.start, "end": s.end, "level": s.level, "file_bpm": s.file_bpm,
                "original_key": key_name(s.root), "tune": s.tune}),
            ))
        }
        "remove_channel" => {
            let i = index(a, "channel", p.channels.len())?;
            let n = p.channels[i].name.clone();
            p.remove_channel(i);
            ok(format!("Removed {n}"))
        }
        "add_pattern" => {
            no_strangers(a, &["name", "steps", "copy_of"])?;
            let from = a.get("copy_of").map(|_| index(a, "copy_of", p.patterns.len())).transpose()?;
            let i = p.add_pattern();
            if let Some(f) = from {
                p.patterns[i] = p.patterns[f].clone();
            }
            p.patterns[i].name = need(a, "name")?;
            if let Some(s) = number(a, "steps", 1.0, 256.0)? {
                p.patterns[i].steps = s as u32;
            }
            Ok(Some(json!({"done": format!("Added the pattern {}", p.patterns[i].name), "pattern": i})))
        }
        "set_pattern" => {
            let i = index(a, "pattern", p.patterns.len())?;
            if let Some(n) = arg(a, "name")? {
                p.patterns[i].name = n;
            }
            if let Some(s) = number(a, "steps", 1.0, 256.0)? {
                p.patterns[i].steps = s as u32;
            }
            ok(format!("{}, {} steps", p.patterns[i].name, p.patterns[i].steps))
        }
        "remove_pattern" => {
            let i = index(a, "pattern", p.patterns.len())?;
            if p.patterns.len() == 1 {
                return Err("A song needs at least one pattern.".into());
            }
            p.remove_pattern(i);
            ok("Removed the pattern".into())
        }
        "write_notes" => {
            no_strangers(a, &["pattern", "channel", "notes", "replace", "hits", "key", "rows"])?;
            let i = index(a, "pattern", p.patterns.len())?;
            let ch = index(a, "channel", p.channels.len())?;
            if a.get("notes").is_none() && a.get("hits").is_none() && a.get("rows").is_none() {
                return Err("Give 'notes', 'hits' or 'rows'.".into());
            }
            let mut new = vec![];
            for n in arg::<Vec<Value>>(a, "notes")?.unwrap_or_default() {
                no_strangers(
                    &n,
                    &["step", "length", "key", "velocity", "chord", "slide", "pan", "fine", "filter", "release", "sweep", "bend"],
                )?;
                let own = |k, r: Range, plain: f32| {
                    number(&n, k, r.lo as f64, r.hi as f64).map(|v| v.map_or(plain, |v| v as f32))
                };
                let release = Range { lo: 0.0999, ..Feel::RELEASE };
                let feel = Feel {
                    pan: own("pan", Feel::PAN, 0.0)?,
                    fine: own("fine", Feel::FINE, 0.0)?,
                    filter: own("filter", Feel::FILTER, 0.0)?,
                    release: own("release", release, 1.0)?,
                    sweep: own("sweep", Feel::SWEEP, 0.0)?,
                    bend: own("bend", Feel::BEND, 0.0)?,
                };
                let step = number(&n, "step", 0.0, 255.99)?.ok_or("Every note needs a 'step'")?;
                let len = number(&n, "length", 0.01, 256.0)?.unwrap_or(1.0);
                let note = Note {
                    start: (step * STEP as f64).round() as u32,
                    len: ((len * STEP as f64).round() as u32).max(1),
                    key: key_in(&p.channels[ch], n.get("key"))?,
                    vel: number(&n, "velocity", 0.0, 1.0)?.unwrap_or(0.8) as f32,
                    slide: arg(&n, "slide")?.unwrap_or(false),
                    feel,
                };
                match arg::<String>(&n, "chord")? {
                    Some(c) => new.extend(Tool::Chord(chord(&c)?).run(&[note])),
                    None => new.push(note),
                }
            }
            let pat = &mut p.patterns[i];
            if let Some(h) = arg::<String>(a, "hits")? {
                new.extend(hits(&h, pat.steps, key_in(&p.channels[ch], a.get("key"))?)?);
            }
            if let Some(r) = a.get("rows") {
                let Instrument::Drums(d) = &p.channels[ch].instrument else {
                    return Err("'rows' is for the pads of a Drums channel. Use 'hits' here.".into());
                };
                new.extend(d.read_beat(r)?.notes(&d.pads, pat.steps));
            }
            if arg(a, "replace")?.unwrap_or(true) {
                pat.notes[ch].clear();
            }
            let count = new.len();
            pat.notes[ch].extend(new);
            grow(pat, ch, p.meter);
            ok(format!("Wrote {count} notes for {} in {} ({} steps)", p.channels[ch].name, pat.name, pat.steps))
        }
        "change_notes" => {
            let i = index(a, "pattern", p.patterns.len())?;
            let ch = index(a, "channel", p.channels.len())?;
            no_strangers(
                a,
                &[
                    "pattern",
                    "channel",
                    "change",
                    "amount",
                    "root",
                    "scale",
                    "chord",
                    "octaves",
                    "steps",
                    "from",
                    "to",
                    "from_step",
                    "to_step",
                ],
            )?;
            let name: String = need(a, "change")?;
            let (_, usual) =
                CHANGES.iter().find(|c| c.0 == name).ok_or_else(|| format!("There is no change '{name}'."))?;
            let amount = number(a, "amount", -256.0, 256.0)?.unwrap_or(*usual);
            let ticks = |v: f64| (v.max(0.0) * STEP as f64).round() as u32;
            let arp = |how| -> Result<Tool, String> {
                let octaves = number(a, "octaves", 1.0, 4.0)?.unwrap_or(1.0) as u32;
                Ok(Tool::Arpeggiate { how, step: ticks(amount).max(6), octaves, gate: 0.9 })
            };
            let t = match name.as_str() {
                "quantize" => Tool::Quantize { grid: ticks(amount).max(1), strength: 1.0 },
                "transpose" => Tool::Transpose(amount as i32),
                "fit_scale" => {
                    let s: String = need(a, "scale")?;
                    let scale = notes::scale(&s).ok_or_else(|| {
                        let known: Vec<_> = notes::SCALES.iter().map(|s| s.0).collect();
                        format!("There is no scale '{s}'. Use: {}", known.join(", "))
                    })?;
                    Tool::Fit { root: parse_root(a.get("root"))?, scale }
                }
                "legato" => Tool::Legato,
                "strum" => Tool::Strum(ticks(amount).max(1)),
                "humanize" => {
                    let time = ticks(number(a, "steps", 0.0, 1.0)?.unwrap_or(0.0));
                    Tool::Humanize { time, velocity: amount.abs() as f32, seed: (i * 131 + ch) as u32 + 1 }
                }
                "arp_up" => arp(notes::Arp::Up)?,
                "arp_down" => arp(notes::Arp::Down)?,
                "arp_updown" => arp(notes::Arp::UpDown)?,
                "arp_random" => arp(notes::Arp::Random)?,
                "chop" => Tool::Chop(ticks(amount).max(3)),
                "reverse" => Tool::Reverse,
                "stretch" => Tool::Stretch(amount.clamp(0.1, 16.0) as f32),
                "ramp" => {
                    let v = |k, d: f64| number(a, k, 0.0, 1.0).map(|v| v.unwrap_or(d) as f32);
                    Tool::Ramp { from: v("from", 0.3)?, to: v("to", 1.0)? }
                }
                _ => Tool::Chord(chord(&need::<String>(a, "chord")?)?),
            };
            let from = ticks(number(a, "from_step", 0.0, 256.0)?.unwrap_or(0.0));
            let to = ticks(number(a, "to_step", 0.0, 256.0)?.unwrap_or(256.0));
            let pat = &mut p.patterns[i];
            let picked: Vec<bool> = pat.notes[ch].iter().map(|n| n.start >= from && n.start < to).collect();
            let r = t.apply(&mut pat.notes[ch], |n| picked[n]);
            grow(pat, ch, p.meter);
            ok(format!("{name}: {} notes of {}", r.len(), p.channels[ch].name))
        }
        "write_clips" => {
            let mut new = vec![];
            for c in need::<Vec<Value>>(a, "clips")? {
                no_strangers(&c, &["pattern", "lane", "bar", "bars", "skip"])?;
                let skip = (number(&c, "skip", 0.0, 256.0)?.unwrap_or(0.0) * STEP as f64).round() as u32;
                let pattern = index(&c, "pattern", p.patterns.len())?;
                let bars = number(&c, "bars", 0.0625, 2000.0)?;
                let lane = index(&c, "lane", LANES)?;
                let len = bars.map_or(p.patterns[pattern].len(), |b| (b * p.meter.bar() as f64).round() as u32);
                let places: Vec<f64> = match c.get("bar") {
                    Some(Value::Array(_)) => need(&c, "bar")?,
                    Some(_) => vec![need(&c, "bar")?],
                    None => return Err("Every clip needs a 'bar'".into()),
                };
                for b in places {
                    if !(0.0..2000.0).contains(&b) {
                        return Err("'bar' must be from 0 to 1999".into());
                    }
                    let start = (b * p.meter.bar() as f64).round() as u32;
                    new.push(Clip { offset: skip % p.patterns[pattern].len(), ..Clip::new(pattern, lane, start, len) });
                }
            }
            if arg(a, "replace")?.unwrap_or(false) {
                p.clips.clear();
            }
            let count = new.len();
            p.clips.extend(new);
            ok(format!("Placed {count} clips; the playlist has {}", p.clips.len()))
        }
        "set_sections" => {
            no_strangers(a, &["sections"])?;
            let mut all = vec![];
            for s in need::<Vec<Value>>(a, "sections")? {
                no_strangers(&s, &["name", "bars", "icon", "color"])?;
                let mut new = Section::new(need::<String>(&s, "name")?, need(&s, "bars")?);
                let (icon, color) = look(&s)?;
                (new.icon, new.color) = (icon.unwrap_or_default(), color);
                all.push(new);
            }
            p.set_sections(all)?;
            Ok(Some(json!({"done": "Named the sections", "sections": sections(p)})))
        }
        "change_section" => {
            no_strangers(a, &["action", "section", "name", "icon", "color", "bars", "to"])?;
            let (icon, color) = look(a)?;
            let all = p.all_sections();
            let name = arg::<String>(a, "name")?;
            let at = || index(a, "section", all.len());
            let change = match need::<String>(a, "action")?.as_str() {
                "add" => Change::Add {
                    at: arg(a, "to")?.unwrap_or(all.len()),
                    name: name.clone().unwrap_or("New section".into()),
                    bars: arg(a, "bars")?.unwrap_or(sections::USUAL),
                },
                "rename" => {
                    let (at, mut all) = (at()?, all.clone());
                    if name.is_none() && icon.is_none() && color.is_none() {
                        return Err("Give a 'name', 'icon' or 'color'".into());
                    }
                    let s = &mut all[at];
                    s.name = name.unwrap_or(std::mem::take(&mut s.name));
                    s.icon = icon.unwrap_or(std::mem::take(&mut s.icon));
                    s.color = color.or(s.color);
                    p.set_sections(all)?;
                    return Ok(Some(json!({"done": "Changed the section", "sections": sections(p)})));
                }
                "resize" => Change::Resize { at: at()?, bars: need(a, "bars")? },
                "move" => Change::Move { at: at()?, to: need(a, "to")? },
                "copy" => Change::Copy { at: at()?, to: arg(a, "to")?.unwrap_or(at()? + 1) },
                "remove" => Change::Remove { at: at()? },
                x => return Err(format!("'{x}' is not an action. Use add, rename, resize, move, copy or remove.")),
            };
            // A copy may be given its own name. Anywhere else a name would be lost without a word.
            let copy = if let Change::Copy { to, .. } = change { Some(to) } else { None };
            if icon.is_some() || color.is_some() {
                return Err("'icon' and 'color' go with rename".into());
            }
            if name.is_some() && copy.is_none() && !matches!(change, Change::Add { .. }) {
                return Err("'name' goes with add, rename and copy".into());
            }
            p.change_sections(change)?;
            if let (Some(to), Some(name)) = (copy, name) {
                p.sections[to].name = name;
            }
            Ok(Some(json!({"done": "Changed the sections", "sections": sections(p)})))
        }
        "change_clip" => {
            no_strangers(a, &["clip", "pattern", "lane", "bar", "bars", "skip", "remove"])?;
            let i = index(a, "clip", p.clips.len())?;
            if arg(a, "remove")?.unwrap_or(false) {
                p.clips.remove(i);
                return ok("Removed the clip. Later clips move down by one".into());
            }
            let bar = p.meter.bar();
            let ticks = |v: f64| (v * bar as f64).round() as u32;
            let mut c = p.clips[i].clone();
            if a.get("pattern").is_some() {
                c.pattern = index(a, "pattern", p.patterns.len())?;
            }
            if a.get("lane").is_some() {
                c.lane = index(a, "lane", LANES)?;
            }
            c.start = number(a, "bar", 0.0, 1999.0)?.map_or(c.start, ticks);
            c.len = number(a, "bars", 0.0625, 2000.0)?.map_or(c.len, ticks);
            if let Some(s) = number(a, "skip", 0.0, 256.0)? {
                c.offset = (s * STEP as f64).round() as u32;
            }
            c.offset %= p.patterns[c.pattern].len();
            p.clips[i] = c;
            ok(format!("Changed clip {i}"))
        }
        "copy_channel" => {
            no_strangers(a, &["channel", "name", "notes"])?;
            let i = index(a, "channel", p.channels.len())?;
            if p.channels.len() >= MAX_CHANNELS {
                return Err(format!("The limit is {MAX_CHANNELS} channels."));
            }
            let mut c = p.channels[i].clone();
            if let Instrument::Plugin(x) = &mut c.instrument {
                x.id = new_id();
            }
            c.name = arg(a, "name")?.unwrap_or(c.name);
            let inserts = p.inserts.clone();
            let n = p.add_channel(&c.name, c.instrument.clone());
            p.channels[n] = c;
            p.inserts = inserts; // it shares the insert of the first
            if arg(a, "notes")?.unwrap_or(false) {
                p.patterns.iter_mut().for_each(|x| x.notes[n] = x.notes[i].clone());
            }
            Ok(Some(
                json!({"done": format!("Copied {}", p.channels[n].name), "channel": n, "insert": p.channels[n].insert}),
            ))
        }
        "import_midi" => {
            no_strangers(a, &["path"])?;
            let path: std::path::PathBuf = need(a, "path")?;
            let b = std::fs::read(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?;
            let first = p.channels.len();
            let n = crate::midi::import(p, &b)?;
            Ok(Some(
                json!({"done": format!("Added {n} channels from the MIDI file"), "channels": (first..p.channels.len()).collect::<Vec<_>>()}),
            ))
        }
        "set_track" => {
            no_strangers(a, &["lane", "name", "mute", "icon", "color", "hidden", "to"])?;
            let i = index(a, "lane", LANES)?;
            let (name, mute, hidden) = (arg::<String>(a, "name")?, arg::<bool>(a, "mute")?, arg::<bool>(a, "hidden")?);
            let (icon, color) = look(a)?;
            let to = if a.get("to").is_some() { index(a, "to", LANES)? } else { i };
            let l = p.lane_mut(i);
            l.name = name.unwrap_or(std::mem::take(&mut l.name));
            l.icon = icon.unwrap_or(std::mem::take(&mut l.icon));
            l.color = color.or(l.color);
            l.mute = mute.unwrap_or(l.mute);
            l.hidden = hidden.unwrap_or(l.hidden);
            p.move_lane(i, to);
            ok(if to == i { format!("Changed track {i}") } else { format!("Track {i} is now track {to}") })
        }
        "add_audio_clip" => {
            no_strangers(a, &[&["path"], AUDIO_CLIP].concat())?;
            let path: String = need(a, "path")?;
            let s = crate::files::load_audio(std::path::Path::new(&path))?;
            need::<f64>(a, "bar")?;
            let name = std::path::Path::new(&path).file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let mut c = AudioClip::new(path, name, 0, 0, STEP);
            change_audio(p, &mut c, a)?;
            if a.get("bars").is_none() {
                let secs = (s.frames.len() as f64 / s.rate as f64 - c.offset as f64).max(0.0);
                let start = c.start as f64;
                let ticks = match c.bpm > 0.0 {
                    true => secs * c.bpm as f64 / 60.0 * PPQ as f64,
                    false => auto::Tempo::new(p).after(start, secs / c.speed()) - start,
                };
                c.len = (ticks.ceil() as u32).clamp(STEP, MAX_TICK);
            }
            if a.get("lane").is_none() {
                c.lane = p.free_lane(c.start, c.len);
            }
            let (lane, bars) = (c.lane, c.len as f64 / p.meter.bar() as f64);
            p.audio.push(c);
            Ok(Some(json!({"done": format!("Placed {} on the playlist", p.audio[p.audio.len() - 1].name), "clip": p.audio.len() - 1, "lane": lane, "bars": bars})))
        }
        "set_audio_clip" => {
            no_strangers(a, &[&["clip"], AUDIO_CLIP].concat())?;
            let i = index(a, "clip", p.audio.len())?;
            let mut c = p.audio[i].clone();
            change_audio(p, &mut c, a)?;
            p.audio[i] = c;
            ok(format!("Changed {}", p.audio[i].name))
        }
        "remove_audio_clip" => {
            let c = p.audio.remove(index(a, "clip", p.audio.len())?);
            ok(format!("Removed {} from the playlist", c.name))
        }
        "write_automation" => {
            no_strangers(a, &["channel", "insert", "slot", "setting", "lane", "points"])?;
            let (target, name) = target_of(p, a)?;
            let long = p.meter.bar();
            let s = auto::setting(p, &target).ok_or_else(|| format!("'{name}' cannot be automated there."))?;
            let mut points = vec![];
            for q in need::<Vec<Value>>(a, "points")? {
                no_strangers(&q, &["bar", "value", "hold"])?;
                let v =
                    number(&q, "value", s.range.lo as f64, s.range.hi as f64)?.ok_or("Every point needs a 'value'")?;
                let bar = number(&q, "bar", 0.0, 1999.0)?.ok_or("Every point needs a 'bar'")?;
                let tick = (bar * long as f64).round() as u32;
                points.push(Point { tick, value: s.range.height(v as f32), hold: arg(&q, "hold")?.unwrap_or(false) });
            }
            points.sort_by_key(|q| q.tick);
            let lane = a.get("lane").map(|_| index(a, "lane", LANES)).transpose()?;
            p.curves.retain(|c| c.target != target);
            let label = p.target_name(&target);
            let (Some(first), Some(last)) = (points.first().map(|q| q.tick), points.last().map(|q| q.tick)) else {
                return ok(format!("Removed the automation of {label}"));
            };
            points.iter_mut().for_each(|q| q.tick -= first);
            let i = p.add_curve(target, 0.0);
            let c = &mut p.curves[i];
            *c = Curve {
                start: first,
                len: (last - first).max(STEP),
                points,
                lane: lane.unwrap_or(c.lane),
                ..c.clone()
            };
            ok(format!("Automated {label}"))
        }
        "link_midi_knob" => {
            no_strangers(a, &["control", "midi_channel", "channel", "insert", "slot", "setting", "turn", "remove"])?;
            let control = index(a, "control", CONTROLS as usize)? as u8;
            let on = number(a, "midi_channel", 1.0, 16.0)?.unwrap_or(1.0) as u8 - 1;
            if control == PEDAL {
                return Err("Control 64 is the sustain pedal, which holds notes and cannot be linked.".into());
            }
            if arg(a, "remove")?.unwrap_or(false) {
                let n = p.midi_links.len();
                p.midi_links.retain(|l| (l.channel, l.control) != (on, control));
                if p.midi_links.len() == n {
                    return Err(format!("MIDI {} turns nothing.", control_name(on, control)));
                }
                return ok(format!("Unlinked MIDI {}", control_name(on, control)));
            }
            let (target, name) = target_of(p, a)?;
            auto::setting(p, &target).ok_or_else(|| format!("'{name}' cannot be linked there."))?;
            let what = p.target_name(&target);
            p.link_knob(Link { control, channel: on, turn: arg(a, "turn")?.unwrap_or_default(), target });
            ok(format!("MIDI {} now turns {what}", control_name(on, control)))
        }
        "set_mixer" => {
            no_strangers(a, &["insert", "name", "volume", "pan", "mute", "solo", "fx", "effects", "output", "sends"])?;
            let i = index(a, "insert", INSERTS)?;
            let mut patch = a.as_object().cloned().unwrap_or_default();
            patch.remove("insert");
            let fx = patch.remove("fx");
            patch.remove("effects");
            number(a, "volume", 0.0, 1.25)?;
            number(a, "pan", -1.0, 1.0)?;
            merge(&mut p.inserts[i], &Value::Object(patch))?;
            if let Some(list) = arg::<Vec<Value>>(a, "effects")? {
                chain(&mut p.inserts[i].fx, &list)?;
            }
            if let Some(f) = fx {
                quick_effects(&mut p.inserts[i], &f)?;
            }
            let (out, sends) = (p.inserts[i].output, p.inserts[i].sends.len());
            p.sanitize();
            if p.inserts[i].output != out || p.inserts[i].sends.len() != sends {
                return Err("Those connections would send sound round in a circle, or to the same place twice. \
                            The master cannot send anywhere."
                    .into());
            }
            ok(format!("Changed {}", p.inserts[i].name))
        }
        _ => Ok(None),
    }
}

const AUDIO_CLIP: &[&str] = &[
    "bar",
    "bars",
    "lane",
    "insert",
    "volume",
    "skip_seconds",
    "file_bpm",
    "pitch",
    "tape",
    "reverse",
    "fade_in",
    "fade_out",
];

fn set_channel(p: &mut Project, i: usize, mut patch: Map<String, Value>, own: &[Preset]) -> Result<(), String> {
    let all = Value::Object(patch.clone());
    no_strangers(
        &all,
        &[
            "name", "volume", "pan", "mute", "solo", "insert", "pitch", "mono", "glide", "cut", "swing", "preset",
            "settings",
        ],
    )?;
    if patch.contains_key("insert") {
        index(&all, "insert", INSERTS)?;
    }
    for (k, lo, hi) in
        [("volume", 0.0, 1.25), ("pan", -1.0, 1.0), ("pitch", -24.0, 24.0), ("glide", 0.0, 2.0), ("swing", 0.0, 1.0)]
    {
        number(&all, k, lo, hi)?;
    }
    let settings = patch.remove("settings");
    let channels = p.channels.len();
    let c = &mut p.channels[i];
    if patch.remove("preset").is_some() {
        let name: String = need(&all, "preset")?;
        let s =
            presets::find(&name, own).ok_or_else(|| format!("There is no preset '{name}'. get_sounds lists them."))?;
        s.put_on(c);
    }
    merge(c, &Value::Object(patch))?;
    if let Some(s) = settings {
        match &mut c.instrument {
            Instrument::Synth(x) => turn(x, &s)?,
            Instrument::Bass(x) => turn_bass(x, &s, channels)?,
            Instrument::SuperSynth(x) => turn_synth(x, &s)?,
            Instrument::StringsKeys(x) => turn_strings(x, &s)?,
            Instrument::SuperSampler(x) => turn_sampler(x, &s)?,
            Instrument::Drums(x) => turn_drums(x, &s)?,
            Instrument::Fm(x) => turn(x, &s)?,
            Instrument::Pluck(x) => turn(x, &s)?,
            Instrument::Drum(x) => turn(x, &s)?,
            Instrument::Struck(x) => turn(x, &s)?,
            Instrument::Held(x) => turn(x, &s)?,
            Instrument::Organ(x) => turn(x, &s)?,
            Instrument::Sampler(x) => turn(x, &s)?,
            Instrument::Plugin(_) => return Err("Use set_plugin to turn a plugin's settings.".into()),
        }
    }
    Ok(())
}

fn large(p: &mut Project, channel: usize) -> Result<&mut SuperSampler, String> {
    match &mut p.channels[channel].instrument {
        Instrument::SuperSampler(s) => Ok(s),
        Instrument::Sampler(_) => Err("That channel is the simple kind, sample. upgrade_sampler turns it into a super_sampler, which can do this.".into()),
        _ => Err("That channel is no Sampler.".into()),
    }
}
/// The recording that a call means, and where it is.
fn one_rec<'a>(a: &Value, s: &'a mut SuperSampler) -> Result<(usize, &'a mut crate::super_sampler::Recording), String> {
    let n = arg::<usize>(a, "rec")?.unwrap_or(1);
    let all = s.recs.len();
    let r = n.checked_sub(1).and_then(|i| s.recs.get_mut(i));
    let r = r.ok_or_else(|| if all == 0 { "It has no recording yet. load_recording adds one.".to_string() } else { format!("There is no recording {n}. They run from 1 to {all}.") })?;
    Ok((n - 1, r))
}
fn load_recording(p: &mut Project, a: &Value) -> Result<Option<Value>, String> {
    use crate::banks;
    no_strangers(a, &["channel", "name", "paths", "spread", "from", "replace", "patch", "bank"])?;
    let paths: Vec<std::path::PathBuf> = need(a, "paths")?;
    let first = paths.first().ok_or("Give at least one path.")?;
    let (spread, replace) = (arg(a, "spread")?, arg(a, "replace")?.unwrap_or(false));
    let from = a.get("from").map_or(Ok(STEP_KEY), |v| parse_key(Some(v)))?;
    let at = a.get("channel").map(|_| index(a, "channel", p.channels.len())).transpose()?;
    if at.is_none() && p.channels.len() >= MAX_CHANNELS {
        return Err(format!("The limit is {MAX_CHANNELS} channels."));
    }
    let title = |p: &std::path::Path| p.to_string_lossy().strip_prefix(crate::made::HEAD).map(String::from).unwrap_or(p.file_stem().unwrap_or_default().to_string_lossy().into_owned());
    let mut name = title(first);
    let mut s = match at {
        Some(i) => large(p, i)?.clone(),
        None => SuperSampler::default(),
    };
    let mut out = json!({});
    if paths.iter().any(|p| banks::is_font(p) || banks::is_sfz(p)) {
        if paths.len() > 1 {
            return Err("Load a SoundFont or an SFZ instrument by itself.".into());
        }
        let say = |e: String| format!("Could not read {}: {e}", first.display());
        let bank = if banks::is_font(first) {
            let all = banks::patches(first).map_err(say)?;
            let (b, n) = match arg::<u16>(a, "patch")? {
                Some(n) => (arg(a, "bank")?.unwrap_or(0), n),
                None if all.len() == 1 => (all[0].0, all[0].1),
                None => {
                    let list: Vec<_> = all.iter().map(|(b, n, t)| json!({"bank": b, "patch": n, "name": t})).collect();
                    return Ok(Some(json!({"loaded": false, "note": "Call it again with one of these as 'patch' and 'bank'.", "patches": list})));
                }
            };
            name = all.iter().find(|x| (x.0, x.1) == (b, n)).map_or(name, |x| x.2.clone());
            banks::font(first, b, n)
        } else {
            banks::sfz(first)
        };
        let left = recordings::put_bank(&mut s, bank.map_err(say)?);
        if !left.is_empty() {
            out["left_out"] = json!(left);
        }
    } else {
        if replace {
            s.recs.clear();
        }
        let how = recordings::add(&mut s, &paths, spread, from)?;
        out["spread"] = json!(format!("{how:?}"));
    }
    let keys: Vec<_> = (s.recs.iter().take(24)).map(|r| format!("{}: {} to {}, original key {}", r.title(), key_name(r.set.low as u8), key_name(r.set.high as u8), key_name(r.set.root as u8))).collect();
    (out["recordings"], out["keys"]) = (s.recs.len().into(), json!(keys));
    let i = match at {
        Some(i) => {
            p.channels[i].instrument = Instrument::SuperSampler(Box::new(s));
            i
        }
        None => p.add_channel(&arg::<String>(a, "name")?.unwrap_or(name), Instrument::SuperSampler(Box::new(s))),
    };
    out["done"] = format!("Loaded into {}", p.channels[i].name).into();
    (out["channel"], out["insert"]) = (i.into(), p.channels[i].insert.into());
    Ok(Some(out))
}
fn sampler(p: &mut Project, channel: usize) -> Result<&mut Sampler, String> {
    match &mut p.channels[channel].instrument {
        Instrument::Sampler(s) => Ok(s),
        _ => Err("That channel does not play a sample.".into()),
    }
}
/// A guess at the tempo of the part of a recording that a sampler plays.
pub fn own_tempo(s: &Sampler, x: &crate::dsp::Sample, song: f32) -> f32 {
    let name = std::path::Path::new(&s.path).file_stem().unwrap_or_default().to_string_lossy();
    crate::stretch::guess(&name, (s.end - s.start) as f64 * x.frames.len() as f64 / x.rate as f64, song)
}

/// What resample was asked to make a sample of.
pub fn grab(p: &Project, a: &Value) -> Result<Grab, String> {
    no_strangers(
        a,
        &["name", "channel", "insert", "keys", "chord", "length", "pattern", "bar", "bars", "effects", "tail"],
    )?;
    let name = need::<String>(a, "name")?;
    if p.channels.len() >= MAX_CHANNELS {
        return Err(format!("The limit is {MAX_CHANNELS} channels."));
    }
    let channel = a.get("channel").map(|_| index(a, "channel", p.channels.len())).transpose()?;
    let insert = a.get("insert").map(|_| index(a, "insert", INSERTS)).transpose()?;
    if channel.is_some() && insert.is_some() {
        return Err("Give either 'channel' or 'insert'.".into());
    }
    let bar = number(a, "bar", 0.0, 1999.0)?;
    let from = match (arg::<Vec<Value>>(a, "keys")?, a.get("pattern"), bar) {
        (Some(keys), None, None) => {
            if channel.is_none() {
                return Err("'keys' needs a 'channel' to play them.".into());
            }
            let mut keys = keys.iter().map(|k| parse_key(Some(k))).collect::<Result<Vec<_>, _>>()?;
            let first = *keys.first().ok_or("'keys' is empty.")?;
            if let Some(c) = arg::<String>(a, "chord")? {
                keys.extend(Tool::Chord(chord(&c)?).run(&[Note::new(0, STEP, first, 0.8)]).iter().map(|n| n.key));
            }
            keys.sort();
            keys.dedup();
            let steps = number(a, "length", 0.25, 128.0)?.unwrap_or(8.0);
            Part::Keys(keys, (steps * STEP as f64).round() as u32)
        }
        (None, Some(_), None) => Part::Pattern(index(a, "pattern", p.patterns.len())?),
        (None, None, Some(b)) => {
            let end = p.song_len() as f64 / p.meter.bar() as f64;
            if b >= end {
                return Err(format!("The song ends at bar {end}."));
            }
            Part::Song(b, number(a, "bars", 0.0625, 64.0)?.unwrap_or(1.0).min(end - b))
        }
        _ => return Err("Give one of 'keys', 'pattern' and 'bar'.".into()),
    };
    let effects = arg(a, "effects")?.unwrap_or(true);
    if !effects && channel.is_none() {
        return Err("Only a single channel can be sampled without effects.".into());
    }
    Ok(Grab { from, channel, insert, effects, tail: arg(a, "tail")?.unwrap_or(false), name })
}

fn chord(name: &str) -> Result<&'static [i32], String> {
    notes::chord(name).ok_or_else(|| {
        let known: Vec<_> = notes::CHORDS.iter().map(|c| c.0).collect();
        format!("There is no chord '{name}'. Use: {}", known.join(", "))
    })
}
/// A key with or without its octave.
pub fn parse_root(v: Option<&Value>) -> Result<u8, String> {
    match v {
        None => Err("'root' is required, such as A or F#".into()),
        Some(Value::String(s)) if !s.ends_with(|c: char| c.is_ascii_digit()) => {
            parse_key(Some(&json!(format!("{s}5"))))
        }
        v => parse_key(v),
    }
}

/// Grows a pattern to whole bars rather than silently dropping notes past its end.
fn grow(pat: &mut Pattern, ch: usize, meter: Meter) {
    let last = pat.notes[ch].iter().map(|n| n.start + 1).max().unwrap_or(0);
    if last > pat.len() {
        pat.steps = meter.whole(last);
    }
}

fn hits(row: &str, steps: u32, key: u8) -> Result<Vec<Note>, String> {
    let row: Vec<char> = row.chars().filter(|c| !c.is_whitespace() && *c != '|').collect();
    if row.is_empty() {
        return Ok(vec![]);
    }
    let mut out = vec![];
    for s in 0..steps.max(row.len() as u32) {
        let (n, vel) = match row[s as usize % row.len()] {
            '-' | '.' | '_' => continue,
            'x' => (1, 0.8),
            'X' => (1, 1.0),
            'o' | 'O' => (1, 0.45),
            c @ '2'..='8' => (c as u32 - '0' as u32, 0.7),
            c => return Err(format!("'{c}' is not a hit. Use x, X, o, - or 2 to 8.")),
        };
        out.extend((0..n).map(|i| Note::new(s * STEP + i * STEP / n, STEP / n, key, vel)));
    }
    Ok(out)
}

fn sounds(a: &Value, own: &[Preset]) -> Result<Value, String> {
    no_strangers(a, &["settings"])?;
    if let Some(k) = arg::<String>(a, "settings")? {
        return Ok(match k.as_str() {
            "synth" => Synth::describe(),
            "bass" => Bass::describe(),
            "super_synth" => SuperSynth::describe(),
            "strings_keys" => {
                let mut v = StringsKeys::describe();
                v["struck"]["settings"] = with_bodies(v["struck"]["settings"].take(), Body::all().map(Body::name).collect());
                v["held"]["settings"] = with_bodies(v["held"]["settings"].take(), Breath::all().map(Breath::name).collect());
                v
            }
            "super_sampler" => SuperSampler::describe(),
            "drums" => Drums::describe(),
            "fm" => Fm::describe(),
            "pluck" => Pluck::describe(),
            "drum" => Drum::describe(),
            "struck" => with_bodies(Struck::describe(), Body::all().map(Body::name).collect()),
            "held" => with_bodies(Held::describe(), Breath::all().map(Breath::name).collect()),
            "organ" => Organ::describe(),
            "sample" => Sampler::describe(),
            "effects" => Value::Object(
                (FxKind::ALL.iter())
                    .map(|k| {
                        let v = if k.large() {
                            json!({"about": k.about(), "switch": k.switch(), "settings": format!("Many, and ready-made ones. Ask for them with settings '{k:?}'")})
                        } else {
                            json!({"about": k.about(), "switch": k.switch(), "settings": k.describe()})
                        };
                        (format!("{k:?}"), v)
                    })
                    .collect(),
            ),
            k => match FxKind::ALL.iter().find(|f| f.large() && format!("{f:?}") == k) {
                Some(f) => f.describe(),
                None => return Err(format!("Use one of: {}", KINDS.join(", "))),
            },
        });
    }
    let mut groups = Map::new();
    let mine = own.iter().map(|p| Preset { group: "The person's own".into(), ..p.clone() });
    for s in presets::all().iter().cloned().chain(mine) {
        let kind = sound_of(&s.instrument).0;
        let g = groups.entry(s.group).or_insert_with(|| json!({}));
        let keys = s
            .instrument
            .range()
            .map_or(String::new(), |(lo, hi)| format!(" Real from {} to {}.", key_name(lo), key_name(hi)));
        let about = if s.about.is_empty() { String::new() } else { format!(" {}.", s.about) };
        g[s.name] = json!(format!("{kind}.{about}{keys}"));
    }
    let kits: Map<_, _> = (presets::kits().iter())
        .map(|k| {
            let parts: Vec<_> = k.parts.iter().map(|p| p.0).collect();
            (k.name.to_string(), json!(format!("{}: {}", k.about, parts.join(", "))))
        })
        .collect();
    let chords: Vec<_> = notes::CHORDS.iter().map(|c| c.0).collect();
    let scales: Vec<_> = notes::SCALES.iter().map(|c| c.0).collect();
    let riffs: Map<_, _> = (crate::basses::riffs().iter())
        .map(|r| (r.name.clone(), json!(format!("{}. {}", r.about, r.riff.text()))))
        .collect();
    let synth_riffs: Map<_, _> = (crate::super_synths::riffs().iter())
        .map(|r| (r.name.clone(), json!(format!("{}. {}", r.about, r.what.text()))))
        .collect();
    let strums: Map<_, _> = (crate::strings_keys_presets::riffs().iter())
        .map(|r| (r.name.clone(), json!(format!("{}. {}", r.about, r.what.text()))))
        .collect();
    let gates: Map<_, _> = (crate::super_synths::gates().iter())
        .map(|r| (r.name.clone(), json!(format!("{}. {}", r.about, crate::super_synth::gate_text(&r.what)))))
        .collect();
    let paths: Map<_, _> = (crate::super_samplers::paths().iter())
        .map(|r| (r.name.clone(), json!(format!("{}. {}", r.about, crate::super_sampler::points_text(&r.path.moves)))))
        .collect();
    let mut drums = Map::new();
    for d in crate::drumkits::drums() {
        drums.entry(d.group.clone()).or_insert_with(|| json!({}))[&d.name] = json!(d.about);
    }
    let beats: Map<_, _> = crate::drumkits::beats().iter().map(|b| (b.name.clone(), json!(b.about))).collect();
    Ok(json!({"presets": groups, "kits": kits, "drums": drums, "beats": beats, "bass_patterns": riffs, "synth_patterns": synth_riffs, "synth_gates": gates, "strings_keys_patterns": strums, "made_recordings": crate::made::list(), "sampler_paths": paths, "chords": chords, "scales": scales}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(p: &mut Project, name: &str, a: Value) -> Result<Value, String> {
        edit(p, name, &a, &[]).expect("known tool")
    }

    #[test]
    fn bars_are_counted_in_the_time_signature() {
        let mut p = Project::empty();
        let r = call(&mut p, "set_song", json!({"time_signature": "7/8", "bpm": 130})).unwrap();
        assert!(r["done"].as_str().unwrap().contains("7/8 with 14 steps"), "{r}");
        let bar = 14 * STEP;
        assert_eq!(p.patterns[0].steps, 14);
        assert_eq!(call(&mut p, "add_pattern", json!({"name": "Beat"})).unwrap()["pattern"], 1);
        assert_eq!(p.patterns[1].steps, 14);
        // A note past the end makes the pattern longer by a whole bar.
        call(&mut p, "write_notes", json!({"pattern": 1, "channel": 0, "notes": [{"step": 0}, {"step": 14}]})).unwrap();
        assert_eq!(p.patterns[1].steps, 28);
        call(&mut p, "write_clips", json!({"clips": [{"pattern": 1, "lane": 0, "bar": [0, 2]}, {"pattern": 0, "lane": 1, "bar": 3, "bars": 2}]})).unwrap();
        assert_eq!(p.clips, [Clip::new(1, 0, 0, 2 * bar), Clip::new(1, 0, 2 * bar, 2 * bar), Clip::new(0, 1, 3 * bar, 2 * bar)]);
        call(&mut p, "set_sections", json!({"sections": [{"name": "A", "bars": 2}, {"name": "B", "bars": 3}]})).unwrap();
        call(&mut p, "change_section", json!({"action": "move", "section": 1, "to": 0})).unwrap();
        assert!(p.clips.iter().all(|c| c.start % bar == 0));
        let v = describe(&p);
        assert_eq!((&v["time_signature"], &v["steps_per_bar"], &v["song_bars"]), (&json!("7/8"), &json!(14), &json!(5.0)));
        let before = p.clone();
        for bad in ["7/9", "seven", "0/8"] {
            assert!(call(&mut p, "set_song", json!({"bpm": 99, "time_signature": bad})).is_err());
        }
        assert_eq!(p, before);
        // Another setting leaves it alone, and a new song starts over.
        call(&mut p, "set_song", json!({"swing": 0.1})).unwrap();
        assert_eq!(p.meter.to_string(), "7/8");
        call(&mut p, "clear_song", json!({})).unwrap();
        assert_eq!(p.meter, Meter::default());
    }

    #[test]
    fn a_bass_can_be_built_from_nothing() {
        let mut p = Project::demo();
        let n = p.channels.len();
        let tools = list();
        let add = tools.as_array().unwrap().iter().find(|t| t["name"] == "add_channel").unwrap();
        for k in add["inputSchema"]["properties"]["kind"]["enum"].as_array().unwrap() {
            let done = edit(&mut p.clone(), "add_channel", &json!({"name": "New", "kind": k}), &[]).unwrap();
            assert!(done.is_ok() || k == "sample", "{k}: {done:?}");
        }
        assert!(add["inputSchema"]["properties"]["kind"]["enum"].as_array().unwrap().contains(&json!("bass")));
        call(&mut p, "add_channel", json!({"name": "Low", "kind": "bass"})).unwrap();
        let set = |p: &mut Project, s: Value| call(p, "set_channel", json!({"channel": n, "settings": s}));
        set(&mut p, json!({
            "character": "Warm", "drive_character": "Aggressive", "cutoff": 412.5, "lfo2.sync": false, "lfo2.rate": 0.4,
            "macro1.name": "Dirt", "macro1": 0.25, "pattern.2": "squelch one", "line.mode": "Pattern", "line.slot": 2,
            "links": [{"from": "Macro1", "to": "drive", "amount": 0.5}, {"from": "Env1", "to": "lfo2.rate", "amount": 0.3}],
            "effects": [{"kind": "Delay", "settings": {"delay_mix": 0.1}}], "fx1.feedback": 0.2,
        })).unwrap();
        let d = describe(&p)["channels"][n].clone();
        let s = &d["settings"];
        assert_eq!((&s["cutoff"], &s["body_character"], &s["drive_character"]), (&json!(412.5), &json!("Warm"), &json!("Aggressive")), "{d}");
        assert_eq!((&s["lfo2.rate"], &s["macro1.name"], &s["line.slot"]), (&json!(0.4), &json!("Dirt"), &json!(2.0)), "{d}");
        assert_eq!(s["effects"][0]["settings"], json!({"delay_mix": 0.1, "feedback": 0.2}), "{d}");
        assert!(s["patterns"][1].as_str().unwrap().starts_with("0! 0 12~"), "{d}");
        // A ready-made sound keeps the patterns.
        call(&mut p, "set_channel", json!({"channel": n, "preset": "Lemon peel"})).unwrap();
        let s = describe(&p)["channels"][n]["settings"].clone();
        assert!(s["body"] == "Acid" && s["line.mode"] == "Pattern" && s["patterns"][1].is_string(), "{s}");
        // Nothing wrong gets in, and the message says what is.
        for (bad, says) in [
            (json!({"cutoff": 5}), "from 30 to 18000"),
            (json!({"cutof": 500}), "no setting 'cutof'"),
            (json!({"pattern.1": "0 zz"}), "'zz' is not a step"),
            (json!({"links": [{"from": "Lfo1", "to": "dip", "amount": 0.1}]}), "cannot be linked"),
            (json!({"effects": [{"kind": "Duck"}]}), "mixer only"),
            (json!({"dip_from": 99}), "no channel 99"),
        ] {
            let e = set(&mut p, bad).unwrap_err();
            assert!(e.contains(says), "{e}");
        }
    }

    #[test]
    fn a_synth_can_be_built_from_nothing() {
        let mut p = Project::demo();
        let n = p.channels.len();
        call(&mut p, "add_channel", json!({"name": "Glow", "kind": "super_synth"})).unwrap();
        let set = |p: &mut Project, s: Value| call(p, "set_channel", json!({"channel": n, "settings": s}));
        set(&mut p, json!({
            "character": "Vintage", "tone_character": "Clean", "osc1.wave": "Over1", "osc2.on": true, "osc2.fm1": 1.5, "osc2.fine": -3.25,
            "over1.frames": ["choir_a", "1 0 0.5"], "over1.run": "Sway", "filter1.cutoff": 412.5, "filter2.on": true, "filter2.kind": "Vowel",
            "gate.on": true, "gate.steps": "gallop", "chord": [0, 3, 7], "line.mode": "Arp", "pattern.2": "three over four",
            "macro1": 0.25, "macro1.name": "Open", "links": [{"from": "Macro1", "to": "over1.place", "amount": 0.5}, {"from": "Lfo1", "to": "fx1.feedback", "amount": 0.1}],
            "effects": [{"kind": "Delay", "settings": {"delay_mix": 0.1}}], "fx1.feedback": 0.2,
            "stack": 2, "stack2.osc1.wave": "Square", "stack2.shift_": 12, "stack2.effects": [{"kind": "Reverb"}], "stack2.fx1.reverb_mix": 0.3,
        })).unwrap();
        let s = describe(&p)["channels"][n]["settings"].clone();
        for (k, v) in [
            ("tone_character", json!(null)), ("filter_character", json!("Vintage")), ("osc2.fine", json!(-3.25)), ("over1.run", json!("Sway")),
            ("filter1.cutoff", json!(412.5)), ("gate.steps", json!("1 0 1 1")), ("chord", json!([0, 3, 7])), ("line.mode", json!("Arp")),
            ("stack2.osc1.wave", json!("Square")), ("stack2.shift_", json!(12.0)), ("macro1.name", json!("Open")),
        ] {
            assert!(s.get(k).unwrap_or(&Value::Null) == &v, "{k}: {s}");
        }
        assert_eq!(s["over1.frames"][1], "1 0 0.5", "{s}");
        assert_eq!(s["effects"][0]["settings"], json!({"delay_mix": 0.1, "feedback": 0.2}), "{s}");
        // What is read out can be sent back, and the song keeps it.
        let was = p.channels[n].instrument.clone();
        let back = serde_json::from_str::<Project>(&serde_json::to_string(&p).unwrap()).unwrap();
        assert!(back.channels[n].instrument == was);
        // A roll changes everything but what is kept, and the same number gives the same sound.
        let roll = |p: &Project| {
            let mut q = p.clone();
            set(&mut q, json!({"keep": ["Filters"], "roll": 77})).unwrap();
            describe(&q)["channels"][n]["settings"].clone()
        };
        let r = roll(&p);
        assert!(r == roll(&p) && r != s && r["filter1.cutoff"] == 412.5 && r["filter2.kind"] == "Vowel", "{r}");
        // A ready-made sound takes its place.
        call(&mut p, "set_channel", json!({"channel": n, "preset": "First snow"})).unwrap();
        assert_eq!(describe(&p)["channels"][n]["settings"]["over1.frames"], json!(["choir_u", "choir_o", "choir_a"]));
        for (bad, says) in [
            (json!({"filter1.cutoff": 5}), "from 20 to 20000"),
            (json!({"osc7.level": 0}), "no setting 'osc7.level'"),
            (json!({"osc1.wave": "Saww"}), "'osc1.wave' is not valid"),
            (json!({"over1.frames": ["loud"]}), "'loud' is not a frame"),
            (json!({"over1.from_sound": "/nowhere.wav"}), "nowhere.wav"),
            (json!({"gate.steps": "x y"}), "'y' is not a step"),
            (json!({"chord": [0, 99]}), "-36 to 36"),
            (json!({"links": [{"from": "Lfo1", "to": "line.slot", "amount": 0.1}]}), "cannot be linked"),
            (json!({"effects": [{"kind": "Duck"}]}), "mixer only"),
            (json!({"stack3.level": 0}), "stack"),
        ] {
            let e = set(&mut p, bad.clone()).unwrap_err();
            assert!(e.contains(says), "{bad}: {e}");
        }
    }

    #[test]
    fn a_drum_kit_can_be_built_and_played_from_nothing() {
        let mut p = Project::demo();
        let n = p.channels.len();
        let before = p.clone();
        call(&mut p, "add_channel", json!({"name": "Drums", "kind": "drums"})).unwrap();
        let set = |p: &mut Project, s: Value| call(p, "set_channel", json!({"channel": n, "settings": s}));
        set(&mut p, json!({
            "kit": "Slow tide", "hats": -4.5, "character": "Warm", "limit": true,
            "pad1.pitch_end": 47.25, "pad1.drive_character": "Aggressive",
            "pad17": {"name": "Zap", "sound": "Laser drop", "level": -9, "key": "C5", "cut_group": 2},
            "pad3.links": [{"from": "Velocity", "to": "noise_decay", "amount": 0.2}],
            "links": [{"from": "Macro1", "to": "cutoff", "amount": -0.5}], "macro1.name": "Dark",
            "pattern.1": {"Kick": "X---", "Zap": "---- --[63*3]-", "steps": 32}, "pattern.2": "Broken stairs",
            "line.swing": 0.3, "effects": [{"kind": "Reverb"}], "fx1.reverb_mix": 0.12,
        })).unwrap();
        let read = |p: &Project| describe(p)["channels"][n]["settings"].clone();
        let s = read(&p);
        assert_eq!((&s["hats"], &s["pad1"]["pitch_end"], &s["pad1"]["sound_character"]), (&json!(-4.5), &json!(47.25), &json!("Warm")), "{s}");
        assert_eq!((&s["pad17"]["name"], &s["pad17"]["cuts"], &s["pad17"]["key"]), (&json!("Zap"), &json!(2), &json!(60)), "{s}");
        // What is read can be written: the same kit comes out, for another assistant to go on from.
        call(&mut p, "add_channel", json!({"name": "Copy", "kind": "drums"})).unwrap();
        let blank: Map<String, Value> = (1..=16).map(|i| (format!("pad{i}"), Value::Null)).collect();
        call(&mut p, "set_channel", json!({"channel": n + 1, "settings": blank})).unwrap();
        let mut again = s.clone();
        again["effects"][0].as_object_mut().unwrap().remove("slot"); // it is a new effect there
        call(&mut p, "set_channel", json!({"channel": n + 1, "settings": again})).unwrap();
        assert_eq!(describe(&p)["channels"][n + 1]["settings"], s);
        // Notes by the names of the pads, as a grid, a list and a row.
        let pat = call(&mut p, "add_pattern", json!({"name": "Beat", "steps": 16})).unwrap()["pattern"].as_u64().unwrap() as usize;
        let mut write = |a: Value| {
            let mut a = a;
            (a["pattern"], a["channel"]) = (json!(pat), json!(n));
            call(&mut p, "write_notes", a).map(|_| p.patterns[pat].notes[n].iter().map(|n| (n.start / STEP, n.key)).collect::<Vec<_>>())
        };
        assert_eq!(write(json!({"rows": {"Kick": "x-------", "Snare": "----x---"}})).unwrap(), [(0, 36), (8, 36), (4, 38), (12, 38)]);
        assert_eq!(write(json!({"notes": [{"step": 3, "key": "Hat"}, {"step": 5, "key": "F#3"}]})).unwrap(), [(3, 42), (5, 42)]);
        assert_eq!(write(json!({"hits": "x---x---", "key": "Zap", "replace": false})).unwrap().len(), 6);
        assert!(write(json!({"rows": "Concrete"})).unwrap().len() > 10);
        assert!(write(json!({"rows": {"Cowbell": "x"}})).unwrap_err().contains("no pad 'Cowbell'"));
        for (bad, says) in [
            (json!({"pad1.pitch_end": 5}), "from 10 to 12000"),
            (json!({"pad1.pich_end": 50}), "pich_end"),
            (json!({"pad40.tune": 1}), "There are 32 pads"),
            (json!({"pad1.sound": "Nope"}), "no ready-made drum 'Nope'"),
            (json!({"kit": "Nope"}), "no kit 'Nope'"),
            (json!({"pattern.1": {"Kick": "x?"}}), "'?' is not a hit"),
            (json!({"pad2.links": [{"from": "Lfo1", "to": "repeats", "amount": 0.1}]}), "can be linked"),
            (json!({"pad2.output": 9999}), "no insert 9999"),
            (json!({"effects": [{"kind": "Duck"}]}), "mixer only"),
        ] {
            let e = call(&mut p, "set_channel", json!({"channel": n, "settings": bad})).unwrap_err();
            assert!(e.contains(says), "{bad}: {e}");
        }
        // 'rows' means nothing to other channels, and a kit is one sound to choose.
        assert!(call(&mut p, "write_notes", json!({"pattern": 0, "channel": 0, "rows": {"Kick": "x"}})).is_err());
        call(&mut p, "set_channel", json!({"channel": n, "preset": "Night shift"})).unwrap();
        assert!(read(&p)["pattern.2"].is_object(), "the patterns stay: {}", read(&p));
        // Saving and opening keeps every bit of it.
        let back: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert!(back == p && before.channels.len() == n);
    }

    #[test]
    fn tracks_and_sections_can_be_dressed_up() {
        let mut p = Project::demo();
        let a = json!({"lane": 1, "name": "Bass 2", "icon": "bolt", "color": "#ff8000", "hidden": true, "to": 0});
        call(&mut p, "set_track", a).unwrap();
        let t = describe(&p)["tracks"][0].clone();
        assert_eq!(t, json!({"lane": 0, "name": "Bass 2", "icon": "bolt", "color": "#ff8000", "hidden": true}));
        assert_eq!(describe(&p)["tracks"][1]["name"], "Beat");
        let a = json!({"action": "rename", "section": 0, "icon": "star", "color": "#102030"});
        let v = call(&mut p, "change_section", a).unwrap();
        assert_eq!((&v["sections"][0]["icon"], &v["sections"][0]["color"]), (&json!("star"), &json!("#102030")));
        for bad in [json!({"lane": 0, "icon": "dog"}), json!({"lane": 0, "color": "red"}), json!({"lane": 0, "to": 99})]
        {
            assert!(call(&mut p, "set_track", bad).is_err());
        }
    }

    #[test]
    fn a_misspelled_name_is_never_ignored() {
        let mut p = Project::demo();
        let before = p.clone();
        for (tool, a) in [
            ("set_pattern", json!({"pattern": 0, "length": 32})),
            ("remove_channel", json!({"channel": 0, "name": "Snare"})),
            ("write_clips", json!({"clips": [], "replace_all": true})),
            ("batch", json!({"calls": [{"tool": "set_pattern", "args": {"pattern": 0, "length": 32}}]})),
        ] {
            let e = call(&mut p, tool, a).unwrap_err();
            assert!(e.contains("is not known here"), "{tool}: {e}");
        }
        assert!(call(&mut p, "clear_song", json!("now")).unwrap_err().contains("must be an object"));
        assert!(call(&mut p, "batch", json!({"calls": [{"tool": "nope"}]})).unwrap_err().contains("There is no tool 'nope'"));
        assert_eq!(p, before);
        assert!(call(&mut Project::empty(), "set_mixer", json!({"insert": 99})).is_err());
        let mut none = p.clone();
        none.channels.clear();
        assert!(call(&mut none, "remove_channel", json!({"channel": 0})).unwrap_err().contains("none yet"));
        // Left empty is the same as left out.
        call(&mut p, "add_pattern", json!({"name": "New", "steps": 32, "copy_of": null})).unwrap();
        assert_eq!(p.patterns.last().unwrap().steps, 32);
    }

    #[test]
    fn writes_a_beat() {
        let mut p = Project::empty();
        call(
            &mut p,
            "write_notes",
            json!({"pattern": 0, "channel": 0, "notes": [{"step": 0}, {"step": 20.5, "key": "F#4", "length": 2}]}),
        )
        .unwrap();
        let n = &p.patterns[0].notes[0];
        assert_eq!((n[0].key, n[1].key, n[1].start, n[1].len), (60, 54, 492, 48));
        assert_eq!(p.patterns[0].steps, 32);
        call(&mut p, "write_clips", json!({"clips": [{"pattern": 0, "lane": 1, "bar": 2, "bars": 4}]})).unwrap();
        assert_eq!(p.clips, [Clip::new(0, 1, 2 * BAR, 4 * BAR)]);
    }

    /// The skill change-a-song says so.
    #[test]
    fn every_super_synth_number_takes_a_curve() {
        let mut p = Project::demo();
        let mut s = SuperSynth::default();
        turn_synth(&mut s, &json!({"stack": 2, "effects": [{"kind": "Reverb"}]})).unwrap();
        let fx = s.core.fx[0].id;
        p.channels[0].instrument = Instrument::SuperSynth(Box::new(s));
        let mut names: Vec<String> = ["osc6.level", "over2.tilt", "filter2.cutoff", "lfo6.rate", "env6.attack", "macro8", "stack2.osc1.level"].map(String::from).into();
        names.push(format!("fx{fx}.reverb_mix"));
        for (k, v) in SuperSynth::describe().as_object().unwrap() {
            if v.get("from").is_some() {
                names.push(k.clone());
            }
            for (n, x) in v["settings"].as_object().into_iter().flatten().filter(|x| x.1.get("from").is_some()) {
                names.push(if k == "stack2.volume_" { format!("stack2.{n}_") } else { format!("{k}.{n}") });
                assert!(x.get("to").is_some());
            }
        }
        assert!(names.len() > 100);
        let none = |n: &&String| auto::setting(&mut p, &Owner::Channel(0).target(n)).is_none();
        let refused: Vec<_> = names.iter().filter(none).collect();
        assert!(refused.is_empty(), "{refused:?}");
        for n in ["osc1.wave", "filter1.on", "gate.steps", "chord", "links"] {
            assert!(auto::setting(&mut p, &Owner::Channel(0).target(n)).is_none(), "{n}");
        }
    }

    #[test]
    fn writes_automation_in_real_units() {
        let mut p = Project::demo();
        let sweep =
            json!({"channel": 4, "setting": "cutoff", "points": [{"bar": 2, "value": 200}, {"bar": 4, "value": 8000}]});
        call(&mut p, "write_automation", sweep).unwrap();
        assert_eq!((p.curves[0].start, p.curves[0].len), (2 * BAR, 2 * BAR));
        let v = call(&mut p, "get_song", json!({})).unwrap();
        assert!((v["automation"][0]["points"][1]["value"].as_f64().unwrap() - 8000.0).abs() < 1.0);
        let bad = json!({"channel": 0, "setting": "cutoff", "points": [{"bar": 0, "value": 200}]});
        assert!(call(&mut p, "write_automation", bad).is_err());
        call(&mut p, "write_automation", json!({"channel": 4, "setting": "cutoff", "points": []})).unwrap();
        assert!(p.curves.is_empty());
    }

    #[test]
    fn links_midi_knobs() {
        let mut p = Project::demo();
        let knob = |p: &mut Project, a| call(p, "link_midi_knob", a);
        knob(&mut p, json!({"control": 21, "channel": 4, "setting": "cutoff"})).unwrap();
        knob(&mut p, json!({"control": 7, "midi_channel": 2, "insert": 0, "setting": "volume", "turn": "EndlessSign"})).unwrap();
        knob(&mut p, json!({"control": 22, "setting": "tempo"})).unwrap();
        let v = call(&mut p, "get_song", json!({})).unwrap();
        assert_eq!((&v["midi_knobs"][1]["midi_channel"], &v["midi_knobs"][1]["turn"]), (&json!(2), &json!("EndlessSign")));
        for bad in [
            json!({"control": 120, "setting": "tempo"}), json!({"control": 64, "setting": "tempo"}), json!({"control": 1}),
            json!({"control": 1, "channel": 0, "setting": "cutoff"}), json!({"control": 7, "remove": true}),
        ] {
            assert!(knob(&mut p, bad.clone()).is_err(), "{bad}");
        }
        assert_eq!(p.midi_links.len(), 3);
        knob(&mut p, json!({"control": 7, "midi_channel": 2, "remove": true})).unwrap();
        assert_eq!(p.midi_links.len(), 2);
    }

    #[test]
    fn places_and_removes_audio() {
        let path = std::env::temp_dir().join(format!("fb-tool-{}.wav", std::process::id()));
        crate::files::write_wav(&path, &vec![[0.1; 2]; 48000], 48000).unwrap();
        let mut p = Project::empty();
        let r = call(&mut p, "add_audio_clip", json!({"path": path, "bar": 1.5})).unwrap();
        assert_eq!(r["bars"], 0.5); // one second at 120 BPM
        assert_eq!((p.audio[0].start, p.song_len()), (BAR + BAR / 2, 2 * BAR));
        assert!(call(&mut p, "remove_audio_clip", json!({"clip": 1})).is_err());
        call(&mut p, "remove_audio_clip", json!({"clip": 0})).unwrap();
        assert!(p.audio.is_empty());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn chops_a_sample() {
        let path = std::env::temp_dir().join(format!("fb-chop-{}.wav", std::process::id()));
        // Silence, then a hit every half second, falling in loudness.
        let hit = |i: usize| {
            let (n, t) = (i / 24000, (i % 24000) as f32);
            if n == 0 { 0.0 } else { (t * 0.3).sin() * (-t / 3000.0).exp() * 0.5 / n as f32 }
        };
        crate::files::write_wav(&path, &(0..120_000).map(|i| [hit(i); 2]).collect::<Vec<_>>(), 48000).unwrap();
        let mut p = Project::empty();
        let c =
            call(&mut p, "add_channel", json!({"name": "Loop", "kind": "sample", "path": path})).unwrap()["channel"]
                .clone();
        let v = call(&mut p, "get_sample", json!({"channel": c})).unwrap();
        assert_eq!(v["hits_found"], 4, "{v}");
        assert!((v["sound_from"].as_f64().unwrap() - 0.498).abs() < 0.003);
        let v = call(&mut p, "tidy_sample", json!({"channel": c, "trim": true, "full_level": true, "fit_tempo": true}));
        assert!((v.unwrap()["level"].as_f64().unwrap() - 1.8).abs() < 0.1);
        assert!(call(&mut p, "tidy_sample", json!({"channel": c})).is_err());
        assert_eq!(call(&mut p, "slice_sample", json!({"channel": c})).unwrap()["slices"], 4);
        assert_eq!(call(&mut p, "slice_sample", json!({"channel": c, "at": [0.5, 1.5]})).unwrap()["slices"], 2);
        let v = call(&mut p, "set_slice", json!({"channel": c, "slice": 0, "tune": -5, "split_at": 1.0})).unwrap();
        assert_eq!((v["slices"].as_array().unwrap().len(), &v["slices"][1]["tune"]), (3, &json!(-5.0)));
        let v = call(&mut p, "set_slice", json!({"channel": c, "slice": 1, "remove": true})).unwrap();
        assert_eq!((v["slices"].as_array().unwrap().len(), &v["slices"][1]["begin"]), (2, &json!(1.5)));
        for bad in [
            json!({"channel": c, "slice": 2}),
            json!({"channel": c, "slice": 0, "tune": 40}),
            json!({"channel": c, "split_at": 9}),
            json!({"channel": 0, "slice": 0}),
        ] {
            assert!(call(&mut p, "set_slice", bad).is_err());
        }
        for bad in [json!({"channel": c, "at": [70]}), json!({"channel": c, "parts": 4, "every": 4})] {
            assert!(call(&mut p, "slice_sample", bad).is_err());
        }
        let sweep = |k| json!({"channel": c, "setting": k, "points": [{"bar": 0, "value": 0}, {"bar": 1, "value": 1}]});
        assert!(call(&mut p, "write_automation", sweep("shift")).is_err());
        assert!(call(&mut p, "write_automation", sweep("loop_from")).is_ok());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_failed_call_changes_nothing() {
        let mut p = Project::demo();
        let before = p.clone();
        for (t, a) in [
            ("write_notes", json!({"pattern": 0, "channel": 0, "notes": [{"step": 1}, {"step": 2, "key": "H9"}]})),
            ("write_notes", json!({"pattern": 9, "channel": 0, "notes": []})),
            ("write_notes", json!({"pattern": -1, "channel": 0, "notes": []})),
            (
                "write_clips",
                json!({"clips": [{"pattern": 0, "lane": 0, "bar": 1}, {"pattern": 0, "lane": 99, "bar": 1}], "replace": true}),
            ),
            ("set_channel", json!({"channel": 4, "volume": 0.1, "settings": {"cutof": 100}})),
            ("set_channel", json!({"channel": 4, "volume": 0.1, "settings": {"cutoff": "loud"}})),
            ("set_mixer", json!({"insert": 1, "fx": {"nope": 1}})),
            ("set_song", json!({"bpm": 9000})),
            ("add_channel", json!({"name": "x", "kind": "sample", "path": "/nope.wav"})),
        ] {
            assert!(call(&mut p, t, a.clone()).is_err(), "{t} {a}");
            assert_eq!(p, before);
        }
        assert!(edit(&mut p, "format_disk", &json!({}), &[]).is_none());
    }

    #[test]
    fn edits_tell_what_a_setting_was_and_is() {
        let mut p = Project::demo();
        let was = p.inserts[1].volume;
        let r = call(&mut p, "set_mixer", json!({"insert": 1, "volume": 0.5, "fx": {"drive": 7}})).unwrap();
        let find = |k: &str| r["changed"].as_array().unwrap().iter().find(|c| c["setting"] == k).cloned();
        let v = find("volume").unwrap();
        assert!((v["was"].as_f64().unwrap() - was as f64).abs() < 1e-3 && v["is"] == 0.5, "{v}");
        assert_eq!(find("drive").unwrap()["is"], 7.0);
        assert!(find("pan").is_none());
    }

    #[test]
    fn settings_merge_and_keep_to_their_range() {
        let mut p = Project::demo();
        call(
            &mut p,
            "set_channel",
            json!({"channel": 4, "pan": -0.5, "settings": {"cutoff": 18000, "wave_a": "Sine"}}),
        )
        .unwrap();
        assert!(call(&mut p, "set_channel", json!({"channel": 4, "settings": {"cutoff": 999999}})).is_err());
        let Instrument::Synth(s) = &p.channels[4].instrument else { panic!() };
        assert_eq!((s.cutoff, s.wave_a, p.channels[4].pan), (18000.0, Wave::Sine, -0.5));
        call(&mut p, "set_mixer", json!({"insert": 0, "fx": {"reverb_on": true}})).unwrap();
        assert!(p.inserts[0].fx.len() == 1 && p.inserts[0].fx[0].on);
    }

    #[test]
    fn names_and_rearranges_sections() {
        let mut p = Project::demo();
        let named = json!({"sections": [{"name": "Intro", "bars": 4}, {"name": "Drop", "bars": 8}]});
        call(&mut p, "set_sections", named).unwrap();
        assert_eq!(p.clips, Project::demo().clips);
        call(&mut p, "change_section", json!({"action": "copy", "section": 1, "to": 0, "name": "Hook"})).unwrap();
        call(&mut p, "change_section", json!({"action": "resize", "section": 1, "bars": 2})).unwrap();
        let v = call(&mut p, "change_section", json!({"action": "rename", "section": 2, "name": "End"})).unwrap();
        assert_eq!(v["sections"][2], json!({"section": 2, "name": "End", "bar": 10, "bars": 8}));
        assert_eq!(call(&mut p, "get_song", json!({})).unwrap()["song_bars"], 18.0);
        for bad in [
            json!({"action": "explode"}),
            json!({"action": "remove", "section": 3}),
            json!({"action": "move", "section": 0, "to": 9}),
            json!({"action": "resize", "section": 0, "bars": 0}),
            json!({"action": "resize", "section": 0, "bars": 4, "name": "x"}),
        ] {
            let before = p.clone();
            assert!(call(&mut p, "change_section", bad.clone()).is_err(), "{bad}");
            assert!(p == before);
        }
    }

    #[test]
    fn listed_editing_tools_all_exist() {
        let outside = [
            "transport",
            "undo",
            "redo",
            "export",
            "listen",
            "resample",
            "get_plugins",
            "add_plugin",
            "set_plugin",
            "balance",
            "match_tone",
            "write_down_melody",
            "get_app",
            "set_app",
            "find_samples",
            "save_sound",
            "save_song",
            "open_song",
        ];
        for t in list().as_array().unwrap() {
            let n = t["name"].as_str().unwrap();
            assert!(outside.contains(&n) || edit(&mut Project::demo(), n, &json!({}), &[]).is_some(), "{n}");
        }
    }
    #[test]
    fn single_clips_and_channels_can_be_changed() {
        let mut p = Project::demo();
        let old = p.clone();
        call(&mut p, "change_clip", json!({"clip": 2, "bar": 40, "bars": 2, "lane": 5})).unwrap();
        let c = p.clips.iter().find(|c| c.lane == 5).unwrap();
        assert_eq!((c.start, c.len, c.pattern), (40 * BAR, 2 * BAR, 0));
        assert_eq!(p.clips.len(), old.clips.len());
        call(&mut p, "change_clip", json!({"clip": 0, "remove": true})).unwrap();
        assert_eq!(p.clips.len(), old.clips.len() - 1);
        assert!(call(&mut p, "change_clip", json!({"clip": 99, "bar": 1})).is_err());
        let r = call(&mut p, "copy_channel", json!({"channel": 0, "name": "Kick 2", "notes": true})).unwrap();
        let n = r["channel"].as_u64().unwrap() as usize;
        assert_eq!((p.channels[n].insert, &*p.channels[n].name), (p.channels[0].insert, "Kick 2"));
        assert_eq!(p.patterns[0].notes[n], p.patterns[0].notes[0]);
        assert_eq!(p.inserts, old.inserts);
    }
    #[test]
    fn makes_a_whole_beat_in_one_call() {
        let mut p = Project::demo();
        call(&mut p, "clear_song", json!({})).unwrap();
        assert!(p.channels.is_empty() && p.clips.is_empty());
        let calls = json!({"calls": [
            {"tool": "set_song", "args": {"bpm": 140}},
            {"tool": "add_kit", "args": {"kit": "Trap"}},
            {"tool": "add_channel", "args": {"name": "808", "preset": "808 long"}},
            {"tool": "write_notes", "args": {"pattern": 0, "channel": 0, "hits": "X--x --3- o--- -|---"}},
            {"tool": "write_clips", "args": {"clips": [{"pattern": 0, "lane": 0, "bar": [0, 4, 8], "bars": 2}]}},
        ]});
        let known: Vec<_> = presets::all().iter().filter(|s| s.name.contains("808")).map(|s| s.name.clone()).collect();
        let calls: Value = serde_json::from_str(&calls.to_string().replace("808 long", &known[0])).unwrap();
        call(&mut p, "batch", calls).unwrap();
        let n = &p.patterns[0].notes[0];
        assert_eq!(n.iter().map(|n| n.start / 8).collect::<Vec<_>>(), [0, 9, 18, 19, 20, 24]);
        assert_eq!((n[0].vel, n[5].vel, p.clips.len(), p.bpm), (1.0, 0.45, 3, 140.0));
        // One bad call undoes the good ones before it.
        let before = p.clone();
        let bad =
            json!({"calls": [{"tool": "set_song", "args": {"bpm": 90}}, {"tool": "add_kit", "args": {"kit": "Nope"}}]});
        assert!(call(&mut p, "batch", bad).is_err());
        assert_eq!(p, before);
    }

    #[test]
    fn mixer_loops_are_refused() {
        let mut p = Project::demo();
        call(&mut p, "set_mixer", json!({"insert": 1, "output": 2})).unwrap();
        let before = p.clone();
        for a in [
            json!({"insert": 2, "output": 1}),
            json!({"insert": 2, "sends": [{"to": 1, "amount": 0.5}]}),
            json!({"insert": 3, "sends": [{"to": 3, "amount": 0.5}]}),
        ] {
            assert!(call(&mut p, "set_mixer", a).is_err());
            assert_eq!(p, before);
        }
    }

    #[test]
    fn every_change_and_every_setting_list_works() {
        for (name, _) in CHANGES {
            let mut p = Project::demo();
            let ch = 4;
            let a = json!({"pattern": 0, "channel": ch, "change": name, "root": "A", "scale": notes::SCALES[1].0, "chord": "min7"});
            call(&mut p, "change_notes", a).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        for k in KINDS {
            let v = call(&mut Project::demo(), "get_sounds", json!({"settings": k})).unwrap();
            assert!(v.as_object().unwrap().len() > 3, "{k}");
        }
        call(&mut Project::demo(), "get_sounds", json!({})).unwrap();
    }

    #[test]
    fn measured_instruments_can_be_built_and_automated() {
        for (kind, body) in [("struck", Some("steel")), ("held", Some("oboe")), ("organ", None)] {
            let mut p = Project::empty();
            let settings = body.map_or(json!({}), |b| json!({"body": b}));
            call(&mut p, "add_channel", json!({"name": "x", "kind": kind, "settings": settings})).unwrap();
            let ch = p.channels.len() - 1;
            assert_eq!(sound_of(&p.channels[ch].instrument).1.get("body").and_then(Value::as_str), body);
            let list = call(&mut p, "get_sounds", json!({"settings": kind})).unwrap();
            let mut moved = 0;
            for (name, about) in list.as_object().unwrap() {
                let (Some(lo), Some(hi)) = (about.get("from"), about.get("to")) else { continue };
                let points = json!([{"bar": 0, "value": lo}, {"bar": 2, "value": hi}]);
                call(&mut p, "write_automation", json!({"channel": ch, "setting": name, "points": points}))
                    .unwrap_or_else(|e| panic!("{kind} {name}: {e}"));
                moved += 1;
            }
            assert!(moved > 12, "{kind}: {moved}");
            let bad = json!({"channel": ch, "settings": {"body": "kazoo"}});
            assert!(call(&mut p, "set_channel", bad).is_err());
        }
    }

    #[test]
    fn builds_a_chain_of_effects() {
        let mut p = Project::demo();
        let chain = json!({"insert": 0, "effects": [
            {"kind": "Bands", "settings": {"band1": "LowCut", "band1_freq": 40}},
            {"kind": "Limiter", "settings": {"limiter_gain": 4}},
            {"kind": "Bands", "on": false}
        ]});
        call(&mut p, "set_mixer", chain).unwrap();
        // Turned around, one changed, one gone, one new.
        call(
            &mut p,
            "set_mixer",
            json!({"insert": 0, "effects": [{"slot": 2, "settings": {"limiter_release": 0.3}}, {"slot": 1}, {"kind": "Clipper"}]}),
        )
        .unwrap();
        let v = call(&mut p, "get_song", json!({})).unwrap();
        assert_eq!(
            v["mixer"][0]["effects"][0],
            json!({"slot": 2, "kind": "Limiter", "on": true, "settings": {"limiter_gain": 4.0, "limiter_release": 0.3}})
        );
        assert_eq!(v["mixer"][0]["effects"][1]["settings"]["band1"], "LowCut");
        let before = p.clone();
        for bad in [
            json!([{"slot": 3}]),
            json!([{"slot": 1}, {"slot": 1}]),
            json!([{"kind": "Nope"}]),
            json!([{"settings": {}}]),
            json!([{"kind": "Clipper", "settings": {"clipper_gain": 99}}]),
            json!([{"kind": "Clipper", "settings": {"size": 0.5}}]),
        ] {
            assert!(call(&mut p, "set_mixer", json!({"insert": 0, "effects": bad})).is_err(), "{bad}");
            assert_eq!(p, before);
        }
        // The short form changes the first of a kind, or adds it in its usual place.
        call(
            &mut p,
            "set_mixer",
            json!({"insert": 0, "fx": {"reverb_on": true, "reverb_mix": 0.1, "clipper_gain": 2}}),
        )
        .unwrap();
        let kinds: Vec<_> = p.inserts[0].fx.iter().map(|s| s.effect.kind()).collect();
        assert!(kinds.contains(&FxKind::Reverb) && kinds.len() == 4);
        // Automation reaches a certain slot, and asks for the effect if it is not there.
        call(&mut p, "set_mixer", json!({"insert": 1, "effects": [{"kind": "Filter"}, {"kind": "Filter"}]})).unwrap();
        let sweep = |slot: u32, name: &str| json!({"insert": 1, "slot": slot, "setting": name, "points": [{"bar": 0, "value": 0.5}]});
        call(&mut p, "write_automation", sweep(2, "filter_res")).unwrap();
        assert_eq!(p.curves[0].target, Owner::Effect(1, 2).target("filter_res"));
        assert!(call(&mut p, "write_automation", sweep(1, "size")).unwrap_err().contains("set_mixer"));
    }

    #[test]
    fn a_large_effect_is_played_by_name() {
        let mut p = Project::demo();
        let set = json!({"insert": 2, "effects": [{"kind": "EqFilter", "settings": {
            "preset": "Slow tide", "filter1.cutoff": 900, "curve3.gain": -3.27, "base": {"1000": 2},
            "links": [{"from": "Macro1", "to": "filter1.cutoff", "amount": 0.3}]
        }}]});
        call(&mut p, "set_mixer", set).unwrap();
        let v = call(&mut p, "get_song", json!({})).unwrap();
        let s = &v["mixer"][2]["effects"][0]["settings"];
        assert!((s["curve3.gain"].as_f64().unwrap() + 3.27).abs() < 1e-3, "{s}");
        assert_eq!((&s["filter1.cutoff"], s["links"].as_array().unwrap().len()), (&json!(900.0), 1), "{s}");
        // What get_song tells can be sent again and gives the same.
        let mut q = Project::demo();
        call(&mut q, "set_mixer", json!({"insert": 2, "effects": [{"kind": "EqFilter", "settings": s}]})).unwrap();
        assert_eq!(q.inserts[2].fx, p.inserts[2].fx);
        // The short form, automation, and what must be refused.
        call(&mut p, "set_mixer", json!({"insert": 2, "fx": {"EqFilter": {"filter1.resonance": 0.4}}})).unwrap();
        let sweep = json!({"insert": 2, "setting": "filter1.cutoff", "points": [{"bar": 0, "value": 200}, {"bar": 4, "value": 8000}]});
        call(&mut p, "write_automation", sweep).unwrap();
        assert_eq!(p.curves[0].target, Owner::Effect(2, 1).target("filter1.cutoff"));
        let before = p.clone();
        for bad in [
            json!({"filter1.cutoff": 50000}), json!({"filter9.cutoff": 500}), json!({"filter1.kind": "Nope"}),
            json!({"preset": "Nope"}), json!({"links": [{"from": "Lfo1", "to": "nothing", "amount": 1}]}), json!({"curve1.on": 3}),
        ] {
            assert!(call(&mut p, "set_mixer", json!({"insert": 2, "fx": {"EqFilter": bad}})).is_err(), "{bad}");
            assert_eq!(p, before);
        }
    }

    #[test]
    fn loudness_is_played_by_name() {
        let mut p = Project::demo();
        let set = json!({"preset": "Three rooms", "key_from": 1, "low.key": true, "comp.on": true, "comp.rule": "Drawn", "comp.curve": "0:0 0.7:0.7 1:0.8", "aim.on": true, "aim.loud": -11.5,
            "limit.on": true, "links": [{"from": "Macro1", "to": "low.threshold", "amount": -0.3}]});
        call(&mut p, "set_mixer", json!({"insert": 2, "effects": [{"kind": "Loudness", "settings": set}]})).unwrap();
        let v = call(&mut p, "get_song", json!({})).unwrap();
        let s = &v["mixer"][2]["effects"][0]["settings"];
        assert_eq!((&s["key_from"], &s["aim.loud"], &s["split.on"]), (&json!(1), &json!(-11.5), &json!(true)), "{s}");
        assert_eq!(p.inserts[2].fx[0].effect.key(), Some(1));
        let mut q = Project::demo();
        call(&mut q, "set_mixer", json!({"insert": 2, "effects": [{"kind": "Loudness", "settings": s}]})).unwrap();
        assert_eq!(q.inserts[2].fx, p.inserts[2].fx);
        call(&mut p, "write_automation", json!({"insert": 2, "setting": "comp.threshold", "points": [{"bar": 0, "value": -30}, {"bar": 4, "value": -5}]})).unwrap();
        let before = p.clone();
        for bad in [
            json!({"comp.ratio": 100}), json!({"treble.on": true}), json!({"key_from": 1000}), json!({"key_from": -1}), json!({"comp.curve": "0:3"}), json!({"look": "Far"}),
            json!({"links": [{"from": "Lfo1", "to": "key_from", "amount": 1}]}),
        ] {
            assert!(call(&mut p, "set_mixer", json!({"insert": 2, "fx": {"Loudness": bad}})).is_err(), "{bad}");
            assert_eq!(p, before);
        }
    }

    #[test]
    fn echo_and_room_is_played_by_name() {
        let mut p = Project::demo();
        let set = json!({"preset": "Slow dawn", "echo2.on": true, "echo2.steps": 2.6667, "echo2.way": "PingPong", "room.decay": 3.3, "space.on": true, "space.source": "Tube",
            "space.length": 0.7, "space.volume": "0:1 1:0", "space.tone": {"1000": 3}, "links": [{"from": "Macro1", "to": "room.decay", "amount": 0.3}]});
        call(&mut p, "set_mixer", json!({"insert": 2, "effects": [{"kind": "EchoRoom", "settings": set}]})).unwrap();
        let v = call(&mut p, "get_song", json!({})).unwrap();
        let s = &v["mixer"][2]["effects"][0]["settings"];
        assert_eq!((&s["room.kind"], &s["echo2.steps"], &s["space.length"]), (&json!("Bloom"), &json!(2.6667), &json!(0.7)), "{s}");
        let mut q = Project::demo();
        call(&mut q, "set_mixer", json!({"insert": 2, "effects": [{"kind": "EchoRoom", "settings": s}]})).unwrap();
        assert_eq!(q.inserts[2].fx, p.inserts[2].fx);
        call(&mut p, "write_automation", json!({"insert": 2, "setting": "echo2.feedback", "points": [{"bar": 0, "value": 0.2}, {"bar": 4, "value": 1.1}]})).unwrap();
        // A file is read at once. What shapes the space before it plays cannot be automated.
        let file = std::env::temp_dir().join("ferrobeat-space.wav");
        crate::files::write_wav(&file, &[[0.5, 0.25], [0.0, 0.1], [0.1, 0.0]], 48000).unwrap();
        call(&mut p, "set_mixer", json!({"insert": 2, "fx": {"EchoRoom": {"space.file": file.to_str()}}})).unwrap();
        let Effect::EchoRoom(x) = &p.inserts[2].fx[0].effect else { panic!() };
        assert_eq!(x.make.source, crate::echoroom::Source::File);
        let before = p.clone();
        for bad in [
            json!({"echo1.feedback": 2}), json!({"echo9.on": true}), json!({"space.file": "/nowhere.wav"}), json!({"space.length": 100}), json!({"room.kind": "Cave"}),
            json!({"links": [{"from": "Lfo1", "to": "space.length", "amount": 1}]}), json!({"space.volume": "0:2"}),
        ] {
            assert!(call(&mut p, "set_mixer", json!({"insert": 2, "fx": {"EchoRoom": bad}})).is_err(), "{bad}");
            assert_eq!(p, before);
        }
        assert!(call(&mut p, "write_automation", json!({"insert": 2, "setting": "space.length", "points": [{"bar": 0, "value": 1}]})).is_err());
    }

    #[test]
    fn notes_and_clips_take_the_finer_settings() {
        let mut p = Project::empty();
        let note = json!({"step": 0, "pan": -0.5, "fine": 20, "filter": -0.3, "release": 2, "sweep": -1.5, "bend": 7});
        call(&mut p, "write_notes", json!({"pattern": 0, "channel": 0, "notes": [note, {"step": 1}]})).unwrap();
        assert_eq!(p.patterns[0].notes[0][0].feel, Feel { pan: -0.5, fine: 20.0, filter: -0.3, release: 2.0, sweep: -1.5, bend: 7.0 });
        let v = call(&mut p, "get_pattern", json!({"pattern": 0})).unwrap();
        assert_eq!(
            (v["channels"][0]["notes"][0]["fine"].clone(), v["channels"][0]["notes"][1].get("pan")),
            (json!(20.0), None)
        );
        let path = std::env::temp_dir().join(format!("fb-clip-{}.wav", std::process::id()));
        crate::files::write_wav(&path, &vec![[0.1; 2]; 96000], 48000).unwrap();
        let r = call(&mut p, "add_audio_clip", json!({"path": path, "bar": 0, "pitch": 12, "tape": true})).unwrap();
        assert_eq!(r["bars"], 0.5); // two seconds, twice as fast, at 120 BPM
        call(&mut p, "set_audio_clip", json!({"clip": 0, "reverse": true, "fade_out": 0.5, "bar": 2})).unwrap();
        let c = &p.audio[0];
        assert_eq!((c.reverse, c.fade_out, c.start, c.pitch), (true, 0.5, 2 * BAR, 12.0));
        assert!(call(&mut p, "set_audio_clip", json!({"clip": 0, "file_bpm": 120})).is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn the_large_sampler_is_worked_by_tools() {
        let mut p = Project::empty();
        let c = &call(&mut p, "load_recording", json!({"paths": ["ferrobeat:Cellar break"]})).unwrap()["channel"];
        let set = |s: Value| json!({"channel": c, "settings": s});
        assert_eq!(call(&mut p, "slice_sample", json!({"channel": c, "parts": 8, "into_pattern": 0, "order": "Reverse"})).unwrap()["slices"], 8);
        assert_eq!(p.patterns[0].notes[c.as_u64().unwrap() as usize][0].key, 67);
        call(&mut p, "set_channel", set(json!({"rec1.slice2.tune": 7, "rec1.slice3.reverse": true, "character": "Vintage", "effects": [{"kind": "Reverb"}], "fx1.reverb_mix": 0.2}))).unwrap();
        for bad in [json!({"rec2.root": 60}), json!({"rec1.slice9.tune": 1}), json!({"grain.size": 9}), json!({"nothing": 1})] {
            assert!(call(&mut p, "set_channel", set(bad)).is_err());
        }
        call(&mut p, "set_channel", set(json!({"play": "Scratch", "path1.ready": "push and pull", "path1.steps": 2, "path2.move": "0:0 1:1"}))).unwrap();
        assert!(call(&mut p, "set_slice", json!({"channel": c, "slice": 1, "tune": 3})).is_err());
        assert_eq!(call(&mut p, "set_slice", json!({"channel": c, "slice": 1, "remove": true})).unwrap()["begins_seconds"].as_array().unwrap().len(), 7);
        let v = call(&mut p, "time_recording", json!({"channel": c, "bpm": 92})).unwrap();
        assert!((v["bpm"].as_f64().unwrap() - 92.0).abs() < 0.5, "{v}");
        call(&mut p, "tidy_sample", json!({"channel": c, "trim": true, "full_level": true, "fit_tempo": true})).unwrap();
        let v = call(&mut p, "get_sample", json!({"channel": c})).unwrap();
        assert!(v["recording"]["settings"]["bpm"].as_f64().is_some(), "{v}");
        call(&mut p, "load_recording", json!({"channel": c, "paths": ["ferrobeat:Tine", "ferrobeat:Dust"], "spread": "Together"})).unwrap();
        assert_eq!(call(&mut p, "get_sample", json!({"channel": c, "rec": 3})).unwrap()["path"], "ferrobeat:Dust");
        for (tool, bad) in [
            ("get_sample", json!({"channel": c, "rec": 4})), ("get_sample", json!({"channel": c, "rec": 0})), ("load_recording", json!({"paths": ["/no.wav"]})),
            ("load_recording", json!({"paths": []})), ("load_recording", json!({"channel": 0, "paths": ["ferrobeat:Dust"]})), ("edit_recording", json!({"channel": c, "steps": [{"do": "nothing"}]})),
            ("upgrade_sampler", json!({"channel": c})), ("time_recording", json!({"channel": c, "rec": 3, "sensitivity": 0, "bpm": 5})),
        ] {
            assert!(call(&mut p, tool, bad.clone()).is_err(), "{tool} {bad}");
        }
        let old = call(&mut p, "add_channel", json!({"name": "Old", "kind": "sample", "path": "ferrobeat:Bow", "settings": {"root": 48, "level": 0.5, "one_shot": false, "looped": true, "loop_from": 0.4, "filter_on": true, "cutoff": 900}})).unwrap()["channel"].clone();
        call(&mut p, "upgrade_sampler", json!({"channel": old})).unwrap();
        let v = call(&mut p, "get_song", json!({})).unwrap().to_string();
        assert!(v.contains("rec1.loop_from") && v.contains("filter1.cutoff"), "{v}");
        assert!(call(&mut p, "get_sounds", json!({})).unwrap()["made_recordings"].as_array().unwrap().len() == crate::made::ALL.len());
    }
}
