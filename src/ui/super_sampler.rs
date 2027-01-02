//! The Sampler on the screen: its recordings as waves to trim, loop and cut, where they lie on the keys, clouds of
//! grains, and the record under a hand.

use super::face::{self, Form, cards, cells, check, mix, named, note, title, trim};
use super::shared::{round, *};
use super::widgets::*;
use super::*;
use crate::banks;
use crate::bass::fits;
use crate::editing::Step;
use crate::motion::{Link, MAX_LINKS, Source};
use crate::recordings::{self, Order, Spread};
use crate::stretch::{self, Cuts};
use crate::super_sampler::*;
use crate::super_synth::{FilterKind, Voicing};

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Main,
    Sample,
    Slices,
    Keys,
    Grains,
    Scratch,
    Sound,
    Movement,
    Effects,
}
/// What a picture of the recording is for: its ends and its loop, its cuts, or where grains come from.
#[derive(Clone, Copy, PartialEq)]
enum See {
    Ends,
    Cuts,
    Grains,
}
/// What is being dragged.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    Start,
    End,
    LoopFrom,
    LoopTo,
    Cut(usize),
    Mark(usize),
    Place,
}
/// What the next edits of a recording do.
#[derive(Clone, Copy, PartialEq)]
struct Tools {
    fade: f32,
    db: f32,
    silence: f32,
    repeat: usize,
    noise: f32,
    width: f32,
    length: f32,
    pitch: f32,
    tape: f32,
    blend: f32,
}
impl Default for Tools {
    fn default() -> Self {
        Tools { fade: 0.1, db: 3.0, silence: 0.5, repeat: 2, noise: 18.0, width: 1.5, length: 1.0, pitch: 0.0, tape: -12.0, blend: 0.1 }
    }
}
/// What is on show: the tab, the recording and what is picked in it, and which part of the wave.
#[derive(Clone, Copy)]
struct Look {
    tab: Tab,
    rec: usize,
    /// How many recordings there were a moment ago.
    count: usize,
    slice: usize,
    path: usize,
    filter: usize,
    view: (f32, f32),
    held: Option<Held>,
    faint: f32,
    snap: bool,
    tools: Tools,
    /// The edge of a recording on the key map that is dragged: which side, and where the drag began.
    edge: Option<(Edge, f32, f32)>,
    /// The point of a path that is dragged.
    point: Option<usize>,
}
impl Default for Look {
    fn default() -> Self {
        Look {
            tab: Tab::Main, rec: 0, count: 0, slice: 0, path: 0, filter: 0, view: (0.0, 1.0), held: None, faint: 0.5, snap: true,
            tools: Tools::default(), edge: None, point: None,
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Edge {
    Low,
    High,
    Soft,
    Hard,
    All,
}

/// What a click asks for that needs the recording itself, or the rest of the song.
enum Ask {
    Files(Option<Spread>, bool),
    Made(&'static str),
    Record,
    Cut(Cuts),
    Notes(Order),
    Trim,
    Level,
    Key,
    Keys,
    Fit,
    Beats,
    Edit(Vec<Step>),
    Patch(PathBuf, u16, u16),
}

type Fmt = fn(f32) -> String;
type List = &'static [(&'static str, &'static str, Fmt)];
fn key(v: f32) -> String {
    key_name(v.round().clamp(0.0, 127.0) as u8)
}
fn off_db(v: f32) -> String {
    if v <= 0.0 { "off".into() } else { dbs(v) }
}
fn or_off(v: f32, f: Fmt) -> String {
    if v <= 0.0 { "off".into() } else { f(v) }
}
fn none(v: f32) -> String {
    or_off(v, whole)
}
fn off_secs(v: f32) -> String {
    or_off(v, secs)
}
fn tempo(v: f32) -> String {
    if v <= 0.0 { "not known".into() } else { format!("{v:.2} BPM") }
}
fn bits(v: f32) -> String {
    if v >= 24.0 { "off".into() } else { format!("{v:.1} bit") }
}
fn rate(v: f32) -> String {
    if v >= 48000.0 { "off".into() } else { hz(v) }
}

/// Every knob: its name, what people see, and how its value is written. The links use the same list.
const REC: List = &[
    ("root", "Own key", key),
    ("low", "Lowest key", key),
    ("high", "Highest key", key),
    ("soft", "Softest", pct),
    ("hard", "Hardest", pct),
    ("fade_keys", "Blend keys", whole),
    ("fade_touch", "Blend touch", pct),
    ("group", "Group", none),
    ("cut", "Stops group", none),
    ("track", "Follows keys", signed_pct),
    ("level", "Level", dbs),
    ("pan", "Pan", pan),
    ("semi", "Semitones", semis),
    ("fine", "Fine", cents),
    ("start", "Start", pct),
    ("end", "End", pct),
    ("loop_from", "Loop from", pct),
    ("loop_to", "Loop to", pct),
    ("loop_fade", "Blend", secs),
    ("fade_in", "Fade-in", secs),
    ("fade_out", "Fade-out", secs),
    ("bpm", "Own tempo", tempo),
    ("length", "Length", times),
    ("cutoff", "Brighter", octaves),
];
const SLICE: List = &[
    ("level", "Level", dbs),
    ("pan", "Pan", pan),
    ("tune", "Tune", semis),
    ("begin", "Starts later", pct),
    ("length", "Length", pct),
    ("attack", "Fade-in", secs),
    ("fade", "Dies away", off_secs),
    ("cutoff", "Brighter", octaves),
    ("resonance", "Resonance", pct),
    ("drive", "Drive", off_db),
    ("cut", "Stops group", none),
];
const GRAIN: List = &[
    ("place", "Place", pct),
    ("speed", "Movement", times),
    ("size", "Grain size", secs),
    ("dense", "At once", plain),
    ("steps", "Every", super::widgets::steps),
    ("soft", "Softness", pct),
    ("pitch", "Pitch", semis),
    ("spray", "Place varies", secs),
    ("spray_pitch", "Pitch varies", semis),
    ("spray_level", "Level varies", pct),
    ("backwards", "Backwards", pct),
    ("octaves", "Octave up", pct),
    ("sides", "Left, right", pct),
    ("spray_side", "Side varies", pct),
    ("sway", "Sway", pct),
    ("sway_rate", "Sway speed", hz2),
    ("hit_hold", "Keep hits for", secs),
];
const SCRATCH: List = &[
    ("speed", "Speed", times),
    ("hand", "Hand", secs),
    ("grip", "Grip", pct),
    ("smooth", "Weight", secs),
    ("spin_up", "Starts in", secs),
    ("spin_down", "Stops in", secs),
];
const PATH: List = &[("steps", "Length", super::widgets::steps), ("secs", "Length", secs)];
const FILTER: List = &[
    ("cutoff", "Cutoff", hz),
    ("resonance", "Resonance", pct),
    ("drive", "Drive", off_db),
    ("env", "Opens by", octaves),
    ("attack", "Attack", secs),
    ("decay", "Decay", secs),
    ("sustain", "Sustain", pct),
    ("release", "Release", secs),
    ("key", "Key follow", signed_pct),
    ("velocity", "Velocity", octaves),
    ("gap", "Gap", octaves),
    ("vowel", "Vowel", pct),
    ("mix", "Mix", pct),
    ("level", "Level", dbs),
    ("pan", "Pan", pan),
];
const WHOLE: List = &[
    ("level", "Level", dbs),
    ("tune", "Tuning", semis),
    ("pan", "Pan", pan),
    ("attack", "Attack", secs),
    ("hold", "Hold", secs),
    ("decay", "Decay", secs),
    ("sustain", "Sustain", pct),
    ("release", "Release", secs),
    ("velocity", "Velocity", pct),
    ("voices", "Voices", whole),
    ("glide", "Slide", secs),
    ("glide_by_distance", "By distance", pct),
    ("length", "Length", pct),
    ("later", "Start later", pct),
    ("piece", "Piece", secs),
    ("pitch_start", "Starts at", semis),
    ("pitch_time", "Slides for", secs),
    ("vibrato", "Vibrato", cents),
    ("vibrato_rate", "Speed", hz2),
    ("vibrato_delay", "Comes in", secs),
    ("drift", "Drift", pct),
    ("alternate", "Left, right", pct),
    ("rate", "Old rate", rate),
    ("bits", "Old bits", bits),
    ("ring", "Ring", pct),
    ("ring_hz", "Ring pitch", hz2),
    ("drive_before", "Drive before", off_db),
    ("serial", "1 into 2", pct),
    ("brightness", "Brightness", octaves),
    ("drive", "Drive after", off_db),
    ("sweep_filter", "Sweep filter", octaves),
    ("sweep_pitch", "Sweep pitch", semis),
    ("sweep_round", "Way back", pct),
];
/// These only take whole numbers.
const STEPPED: &[&str] = &["root", "low", "high", "fade_keys", "group", "cut", "voices"];

/// The list a name belongs to, what comes before the label, and the name within the list.
fn list_of(name: &str) -> (List, String, &str) {
    let Some((head, k)) = name.rsplit_once('.') else { return (WHOLE, "Whole".into(), name) };
    let head = head.rsplit('.').next().unwrap_or(head);
    let n = head.trim_start_matches(|c: char| !c.is_ascii_digit());
    match head.trim_end_matches(|c: char| c.is_ascii_digit()) {
        "rec" => (REC, format!("Recording {n}"), k),
        "slice" => (SLICE, format!("Slice {n}"), k),
        "path" => (PATH, format!("Path {n}"), k),
        "filter" => (FILTER, format!("Filter {n}"), k),
        "grain" => (GRAIN, "Grains".into(), k),
        "scratch" => (SCRATCH, "Scratching".into(), k),
        _ => (&[], String::new(), name),
    }
}
fn knob_name(name: &str) -> String {
    let (list, head, k) = list_of(name);
    if let Some(x) = list.iter().find(|x| x.0 == k) {
        return format!("{head}: {}", x.1.to_lowercase());
    }
    MOVES.iter().find(|x| x.0 == name).map_or_else(|| name.replace(['_', '.'], " "), |x| x.1.into())
}
fn first_value(name: &str) -> f32 {
    let (list, _, k) = list_of(name);
    let of = |x: Option<(&mut f32, crate::sounds::Range)>| x.map_or(0.0, |x| *x.0);
    if std::ptr::eq(list, REC) {
        of(RecSettings::default().knob(k))
    } else if std::ptr::eq(list, SLICE) {
        of(SliceSettings::default().knob(k))
    } else if std::ptr::eq(list, PATH) {
        of(PathSettings::default().knob(k))
    } else {
        of(Knobs::default().knob(name))
    }
}

/// One knob, by the name an assistant uses for it.
fn knob(ui: &mut Ui, ch: usize, s: &mut SuperSampler, name: &str) -> Response {
    let (list, _, k) = list_of(name);
    let Some((_, label, fmt)) = list.iter().find(|x| x.0 == k) else { return ui.label(name) };
    let links = linkable(name).then(|| s.motion.links.iter().any(|l| l.to == name));
    let first = first_value(name);
    let Some((v, r)) = s.knob(name) else { return ui.label(name) };
    let mut kn = Knob::new(&mut *v, r.lo..=r.hi, first, label).auto(Owner::Channel(ch), name).fmt(*fmt);
    if let Some(on) = links {
        kn = kn.links(on);
    }
    let done = ui.add(if r.log { kn.log() } else { kn });
    if STEPPED.contains(&k) {
        round(done.clone(), v);
    }
    done
}
/// Whether a knob does something as the others stand.
fn used(s: &SuperSampler, name: &str) -> bool {
    let (k, g) = (&s.knobs.sound, &s.knobs.grain);
    let at = |from: &str| name.strip_prefix(from).and_then(|n| n.split_once('.')).and_then(|(n, k)| Some((n.parse::<usize>().ok()?.checked_sub(1)?, k)));
    if let Some((r, k)) = at("rec").and_then(|(i, k)| Some((&s.recs.get(i)?.set, k))) {
        return match k {
            "loop_from" | "loop_to" | "loop_fade" => r.looped != Loops::Off,
            "bpm" => matches!(r.time, Fit::Tempo | Fit::Stretch),
            "length" => r.time == Fit::Free,
            _ => true,
        };
    }
    if let Some((f, k)) = at("filter").and_then(|(i, k)| Some((s.knobs.filter.get(i)?, k))) {
        return f.on && match k {
            "gap" => f.kind == FilterKind::Notches,
            "vowel" => f.kind == FilterKind::Vowel,
            _ => true,
        };
    }
    match name {
        "serial" => s.knobs.filter.iter().all(|f| f.on),
        "ring_hz" => k.ring > 0.0,
        "vibrato_rate" | "vibrato_delay" => k.vibrato > 0.0,
        "pitch_time" => k.pitch_start != 0.0,
        "piece" => s.recs.iter().any(|r| matches!(r.set.time, Fit::Free | Fit::Stretch)),
        "grain.hit_hold" => g.keep_hits,
        "grain.sway_rate" => g.sway > 0.0,
        "scratch.hand" | "scratch.grip" => s.knobs.scratch.by == Hand::Hand,
        _ => true,
    }
}
/// A menu or a box to tick, and how wide it is at least.
type Item<'a> = (f32, &'a dyn Fn(&mut Ui, &mut SuperSampler));
/// What stands first and then knobs, as fields that fill the width of a card.
fn fields(ui: &mut Ui, ch: usize, s: &mut SuperSampler, first: &[Item], head: &str, names: &[&str]) {
    let wide = |n: &str| {
        let (list, _, k) = list_of(n);
        list.iter().find(|x| x.0 == k).map_or(66.0, |x| (x.1.len() as f32 * 7.0 + 4.0).max(66.0))
    };
    let names: Vec<String> = names.iter().map(|n| format!("{head}{n}")).collect();
    let least: Vec<f32> = first.iter().map(|f| f.0).chain(names.iter().map(|n| wide(n))).collect();
    mix(ui, &least, |ui, i| match i.checked_sub(first.len()) {
        None => (first[i].1)(ui, s),
        Some(i) => _ = ui.add_enabled_ui(used(s, &names[i]), |ui| knob(ui, ch, s, &names[i])),
    });
}

/// The menu of everything a link can turn. An empty name becomes that of the first choice for a new link.
fn pick_knob(ui: &mut Ui, i: usize, to: &mut String, fx: &[(String, String)]) {
    if to.is_empty() {
        *to = "filter1.cutoff".into();
        return;
    }
    let name = fx.iter().find(|x| x.0 == *to).map_or_else(|| knob_name(to), |x| x.1.clone());
    ui.push_id(("to", i), |ui| {
        ui.menu_button(name, |ui| {
            let mut group = |ui: &mut Ui, title: &str, list: &[(String, String)]| {
                ui.menu_button(title, |ui| {
                    ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                        for (k, label) in list {
                            if ui.selectable_label(to == k, label).clicked() {
                                *to = k.clone();
                                ui.close();
                            }
                        }
                    });
                });
            };
            let named = |head: &str, l: List| l.iter().map(|x| (format!("{head}{}", x.0), x.1.to_string())).collect::<Vec<_>>();
            group(ui, "Whole sound", &named("", WHOLE));
            (1..=FILTERS).for_each(|n| group(ui, &format!("Filter {n}"), &named(&format!("filter{n}."), FILTER)));
            group(ui, "Grains", &named("grain.", GRAIN));
            group(ui, "Scratching", &named("scratch.", SCRATCH));
            group(ui, "Movement", &MOVES.iter().map(|x| (x.0.to_string(), x.1.to_string())).collect::<Vec<_>>());
            if !fx.is_empty() {
                group(ui, "Effects", fx);
            }
        });
    });
}

fn dim(ui: &mut Ui, t: &str) {
    ui.add(Label::new(RichText::new(t).color(DIM)).wrap());
}

impl App {
    pub fn super_sampler(&mut self, ui: &mut Ui) {
        let ch = self.channel;
        let inserts: Vec<String> = self.project.inserts.iter().map(|i| i.name.clone()).collect();
        if !matches!(self.project.channels.get(ch).map(|c| &c.instrument), Some(Instrument::SuperSampler(_))) {
            return;
        }
        let (all, now) = self.ready_sounds();
        // What the ready-made sound says of itself is only true as long as the keys play the same way.
        let (about, meant) = now.map_or(("", None), |i| (&*all[i].about, if let Instrument::SuperSampler(s) = &all[i].instrument { Some(s.knobs.sound.play) } else { None }));
        let track = self.project.channels[ch].name.clone();
        let Instrument::SuperSampler(s) = &mut self.project.channels[ch].instrument else { return };
        let id = Id::unique(("sampler look", ch));
        let mut look = ui.data(|d| d.get_temp::<Look>(id)).unwrap_or_default();
        // Show what was just loaded or recorded.
        if look.count > 0 && s.recs.len() > look.count {
            look.rec = look.count;
        }
        look.count = s.recs.len();
        look.rec = look.rec.min(look.count.saturating_sub(1));
        let sound = s.recs.get(look.rec).and_then(|r| self.recs.get(&r.set.path).cloned().flatten());
        let taking = self.sampler.take.is_some();
        let (mut ask, mut play) = (None, None);
        face::dress(ui, face::SAMPLER);
        let to = face::head(ui, face::SAMPLER, Some(&track), id, s, &large::picks(&all), now, |_, _| {});
        face::tabs(ui, &mut look.tab, &[
                (Tab::Main, "Main", "What the keys play, and the knobs that matter most"),
                (Tab::Sample, "Sample", "The recording: trim it, loop it, bring it into time, edit it"),
                (Tab::Slices, "Slices", "Cut it into pieces, one on each key"),
                (Tab::Keys, "Keys", "Many recordings: which keys and which touch play which"),
                (Tab::Grains, "Grains", "A cloud of tiny pieces: freeze it, slow it down, scatter it"),
                (Tab::Scratch, "Scratch", "Like a record under a hand"),
                (Tab::Sound, "Sound", "Filters, volume and pitch of each note, and the grit of old machines"),
                (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, envelopes, macro knobs and the pad"),
                (Tab::Effects, "Effects", "Echo, reverb and more, inside this instrument"),
        ], |ui| {
            if let Some(x) = face::characters(ui, s.character(), "Character") {
                s.set_character(x);
            }
        });
        if let Some((_, path, all)) = self.sampler.bank.as_ref().filter(|b| b.0 == ch) {
            let mut close = false;
            cards(ui, &[1.0], |ui, _| {
                title(ui, "This SoundFont holds several sounds. Pick one");
                ScrollArea::vertical().id_salt("patches").max_height(170.0).min_scrolled_height(170.0).show_rows(ui, 20.0, all.len(), |ui, rows| {
                    for (b, n, name) in &all[rows] {
                        if ui.selectable_label(false, format!("{b}:{n}  {name}")).clicked() {
                            ask = Some(Ask::Patch(path.clone(), *b, *n));
                        }
                    }
                });
                close = ui.button("Close").clicked();
            });
            if close {
                self.sampler.bank = None;
            }
        }
        if s.recs.is_empty() {
            dim(ui, "It has no recording yet. On the tab Main, load your own sound files, a SoundFont or an SFZ instrument (sets of recordings), or one that Ferrobeat makes. You can also drop files here.");
        } else if s.recs.iter().all(|r| r.set.stand_in) {
            let t = format!("{} only stands in, so that you hear what this sound does. Load a recording of your own and it takes its place.", s.recs[0].title());
            dim(ui, &t);
        }
        if let Some((to, from)) = take_link(ui.ctx())
            && s.motion.links.len() < MAX_LINKS
            && linkable(&to)
        {
            s.motion.links.push(Link { from, by: Source::Always, to, amount: 0.2 });
        }
        let x = sound.as_ref().map(|r| &*r.sound).filter(|x| !x.frames.is_empty());
        let tab = look.tab;
        let waves: Vec<_> = if tab == Tab::Keys { s.recs.iter().map(|r| self.recs.get(&r.set.path).cloned().flatten()).collect() } else { vec![] };
        face::page(ui, ("sampler", tab as u8), false, |ui| match tab {
            Tab::Main => {
                mode(ui, s, &mut look, taking, &mut ask);
                let about = if meant == Some(s.knobs.sound.play) { about } else { "" };
                main(ui, ch, s, x, &mut look, about, &mut play);
            }
            Tab::Sample => sample(ui, ch, s, x, &mut look, &mut ask, &mut play),
            Tab::Slices => slices(ui, ch, s, x, &mut look, &mut ask, &mut play),
            Tab::Keys => keys(ui, ch, s, &waves, &mut look, &mut ask, &mut play),
            Tab::Grains => grains(ui, ch, s, x, &mut look, &mut play),
            Tab::Scratch => scratch(ui, ch, s, x, &mut look, &mut play),
            Tab::Sound => tone(ui, ch, s, &mut look),
            Tab::Movement => {
                let mut fx: Vec<(String, String)> = vec![];
                for (i, x) in s.fx.iter().enumerate() {
                    for (k, v) in x.effect.kind().describe().as_object().into_iter().flatten() {
                        if v.get("from").is_some() {
                            fx.push((format!("fx{}.{k}", x.id), format!("{}: {}", crate::sounds::slot_name(&s.fx, i), k.replace('_', " "))));
                        }
                    }
                }
                movement(ui, Place { ch, head: "" }, &mut s.motion, "Or right-click a knob to link it", None, |ui, i, to| pick_knob(ui, i, to, &fx));
            }
            Tab::Effects => {
                let hint = "These effects belong to this Sampler. Links on the Movement tab can turn their knobs.";
                effects(ui, &mut s.fx, &mut self.slot, fits, hint, |x| Owner::Inner(ch, x), &inserts, |_| {});
            }
        });
        if !ui.input(|i| i.pointer.any_down()) {
            (look.held, look.edge, look.point) = (None, None, None);
        }
        let rec = look.rec;
        ui.data_mut(|d| d.insert_temp(id, look));
        if let Some(i) = to {
            self.use_sound(all[i]);
        }
        if let Some(k) = play {
            self.test_key(ui, k);
        }
        if let Some(a) = ask {
            self.super_sampler_ask(ui, rec, a);
        }
    }

    fn super_sampler_ask(&mut self, ui: &Ui, rec: usize, a: Ask) {
        let ch = self.channel;
        match a {
            Ask::Files(how, replace) => {
                return self.dialog(ui.ctx(), move |d| {
                    let mut all = files::AUDIO.to_vec();
                    all.extend(["sf2", "sfz"]);
                    let d = d.add_filter("Sounds, SoundFonts and SFZ", &all);
                    d.pick_files().map(|v| Job::Recordings(ch, v, how, replace))
                });
            }
            Ask::Made(name) => return self.take_recordings(ch, vec![format!("{}{name}", crate::made::HEAD).into()], None, false),
            Ask::Record => return self.sampler_record(),
            Ask::Patch(p, bank, n) => return self.take_bank(ch, banks::font(&p, bank, n)),
            _ => {}
        }
        let (song, pattern, faint) = (self.project.bpm, self.pattern, 0.5);
        let channels = &mut self.project.channels;
        let Some(Instrument::SuperSampler(s)) = channels.get_mut(ch).map(|c| &mut c.instrument) else { return };
        if let Ask::Keys = a {
            let mut n = 0;
            for r in &mut s.recs {
                if let Some(x) = self.recs.get(&r.set.path).cloned().flatten() {
                    n += recordings::find_key(r, &x.sound) as usize;
                }
            }
            recordings::share_keys(&mut s.recs);
            let all = s.recs.len();
            return self.say(format!("Found the note of {n} of {all} recordings and gave each the keys around it."));
        }
        let Some(r) = s.recs.get_mut(rec) else { return };
        let Some(x) = self.recs.get(&r.set.path).cloned().flatten() else { return self.fail("The recording could not be read.") };
        let x = &x.sound;
        let done: Result<String, String> = match a {
            Ask::Cut(c) => {
                let c = match c {
                    // From beats into seconds.
                    Cuts::Every(beats) => Cuts::Every(beats * 60.0 / if r.set.bpm > 0.0 { r.set.bpm } else { recordings::tempo(r, x, song) }),
                    c => c,
                };
                let snap = !matches!(c, Cuts::Hits(_));
                match recordings::slice(s, rec, x, c, snap) {
                    0 => Err("It found no place to cut. Move the slider to the right to find fainter hits.".into()),
                    n => Ok(format!("Cut into {n} slices, from {} up.", key_name(s.recs[rec].key_of(0)))),
                }
            }
            Ask::Notes(order) => {
                let r = recordings::write_slices(&mut self.project, ch, pattern, rec, x, None, order);
                if r.is_ok() {
                    self.editor = Editor::Piano;
                }
                r.map(|n| format!("Wrote {n} notes, one for each slice."))
            }
            Ask::Trim => {
                recordings::trim(r, x);
                Ok("Moved the start and end to where the sound is.".into())
            }
            Ask::Level => {
                recordings::full_level(r, x);
                Ok(format!("Set its level to {}.", dbs(r.set.level)))
            }
            Ask::Key => {
                if recordings::find_key(r, x) {
                    Ok(format!("It is a {}. Every key now plays its own note.", key(r.set.root)))
                } else {
                    Err("It has no single clear note. Set its own key by ear.".into())
                }
            }
            Ask::Fit => {
                recordings::fit_tempo(r, x, None, song);
                Ok(format!("Its own tempo looks like {}. Correct it if that is wrong.", tempo(r.set.bpm)))
            }
            Ask::Beats => {
                let known = (r.set.bpm > 0.0).then_some(r.set.bpm);
                recordings::find_beats(r, x, known, None, faint, song).map(|off| format!("Marked {} beats at {}. The furthest was {:.0} ms off an even count.", r.marks.len(), tempo(r.set.bpm), off * 1000.0))
            }
            Ask::Edit(steps) => recordings::edit(r, x, &steps).map(|(p, secs)| {
                format!("Edited. It is {secs:.2} s long now, in the new file {}.", p.file_name().unwrap_or_default().to_string_lossy())
            }),
            Ask::Files(..) | Ask::Made(_) | Ask::Record | Ask::Patch(..) | Ask::Keys => return,
        };
        match done {
            Ok(t) => self.say(t),
            Err(e) => self.fail(e),
        }
    }

    /// Puts sound files, a SoundFont or an SFZ instrument into a Sampler.
    pub fn take_recordings(&mut self, ch: usize, paths: Vec<PathBuf>, how: Option<Spread>, replace: bool) {
        if let [p] = &paths[..] {
            if banks::is_sfz(p) {
                return self.take_bank(ch, banks::sfz(p));
            }
            if banks::is_font(p) {
                match banks::patches(p) {
                    Ok(all) if all.len() == 1 => self.take_bank(ch, banks::font(p, all[0].0, all[0].1)),
                    Ok(all) => self.sampler.bank = Some((ch, p.clone(), all)),
                    Err(e) => self.fail(format!("Could not read {}: {e}", p.display())),
                }
                return;
            }
        } else if paths.iter().any(|p| banks::is_font(p) || banks::is_sfz(p)) {
            return self.fail("Load a SoundFont or an SFZ instrument by itself.");
        }
        let Some(Instrument::SuperSampler(s)) = self.project.channels.get_mut(ch).map(|c| &mut c.instrument) else { return };
        let mut new = (**s).clone();
        if replace {
            new.recs.clear();
        }
        match recordings::add(&mut new, &paths, how, STEP_KEY) {
            Ok(how) => {
                let r = &new.recs[new.recs.len() - paths.len()];
                let t = match (how, paths.len()) {
                    (_, 1) => format!("Loaded {}. {} plays it as it is.", r.title(), key(r.set.root)),
                    (Spread::Keys, n) => format!("Loaded {n} recordings, one on each key from {} up.", key(r.set.root)),
                    (Spread::Notes, n) => format!("Loaded {n} recordings, each around its own note."),
                    (Spread::Touch, n) => format!("Loaded {n} recordings, from soft to hard touch."),
                    (Spread::Turns, n) => format!("Loaded {n} recordings, which take turns."),
                    (Spread::Together, n) => format!("Loaded {n} recordings, which play together."),
                };
                **s = new;
                self.say(t);
            }
            Err(e) => self.fail(e),
        }
    }
    fn take_bank(&mut self, ch: usize, bank: Result<banks::Bank, String>) {
        self.sampler.bank = None;
        let Some(Instrument::SuperSampler(s)) = self.project.channels.get_mut(ch).map(|c| &mut c.instrument) else { return };
        match bank {
            Ok(b) => {
                let left = recordings::put_bank(s, b);
                let n = s.recs.len();
                let more = if left.is_empty() { String::new() } else { format!(" Left out: {}.", left.join(", ")) };
                self.say(format!("Loaded {n} recordings.{more}"));
            }
            Err(e) => self.fail(e),
        }
    }
}

/// Lets the keys play something else. Without a path nothing moves the record, so it gets a ready-made one.
fn start(s: &mut SuperSampler, to: Play) {
    s.knobs.sound.play = to;
    if to == Play::Scratch && s.paths.is_empty() {
        s.paths.extend(crate::super_samplers::paths().first().map(|r| r.path.clone()));
    }
}
/// What the keys play, which recording is on show, and where new ones come from.
fn mode(ui: &mut Ui, s: &mut SuperSampler, look: &mut Look, taking: bool, ask: &mut Option<Ask>) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Keys play").color(DIM));
        if let Some(p) = face::segments(ui, Some(s.knobs.sound.play), Play::ALL, Play::label) {
            start(s, p);
        }
        pick_rec(ui, s, look);
        ui.menu_button("Load", |ui| load_menu(ui, ask));
        let mut on = taking;
        let tip = "Record a microphone or instrument straight into this Sampler. The input is under Options, Audio settings";
        if toggle(ui, &mut on, if taking { "Stop" } else { "Record" }, RED, tip).clicked() {
            *ask = Some(Ask::Record);
        }
        ui.menu_button("Keep", |ui| {
            ui.label(RichText::new("Stays when the sound changes").size(12.0).color(DIM));
            for p in Part::ALL {
                let mut on = s.keep.contains(p);
                if check(ui, &mut on, p.label()).changed() {
                    if on { s.keep.push(*p) } else { s.keep.retain(|x| x != p) }
                }
            }
        });
    });
}
fn main(ui: &mut Ui, ch: usize, s: &mut SuperSampler, x: Option<&Sample>, look: &mut Look, about: &str, play: &mut Option<u8>) {
    let high = face::tall(ui, 180.0);
    match s.knobs.sound.play {
        Play::Whole => wave(ui, s, x, look, See::Ends, high, about, play),
        Play::Slices => wave(ui, s, x, look, See::Cuts, high, about, play),
        Play::Grains => wave(ui, s, x, look, See::Grains, high, about, play),
        Play::Scratch => hand(ui, s, x, look, high, about),
    }
    cards(ui, &[1.0], |ui, _| {
        let list = match s.knobs.sound.play {
            Play::Grains => ["grain.place", "grain.speed", "grain.size", "grain.spray", "grain.sides", "brightness", "attack", "release"],
            Play::Scratch => ["scratch.speed", "scratch.smooth", "tune", "brightness", "drive", "sustain", "release", "level"],
            _ => ["tune", "brightness", "attack", "release", "drive", "glide", "later", "level"],
        };
        cells(ui, Form::Dial(76.0), list.len(), |ui, i| _ = knob(ui, ch, s, list[i]));
    });
    cards(ui, &[1.0], |ui, _| {
        title(ui, "Macros: one that turns several");
        cells(ui, Form::Field, crate::motion::MACROS, |ui, i| macro_of(ui, Place { ch, head: "" }, &mut s.motion, i, false));
    });
}

fn load_menu(ui: &mut Ui, ask: &mut Option<Ask>) {
    if ui.button("Sound files...").on_hover_text("One or several: WAV, FLAC, MP3, OGG, or a set of recordings (SF2, SFZ).\nIf their names tell notes, such as C4, each goes to its own").clicked() {
        *ask = Some(Ask::Files(None, false));
    }
    if ui.button("Sound files in place of these...").clicked() {
        *ask = Some(Ask::Files(None, true));
    }
    ui.menu_button("Several files, spread", |ui| {
        for (how, name, tip) in SPREADS {
            if ui.button(name).on_hover_text(tip).clicked() {
                *ask = Some(Ask::Files(Some(how), false));
            }
        }
    });
    ui.menu_button("Made by Ferrobeat", |ui| {
        ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
            for m in crate::made::ALL {
                if ui.button(m.name).on_hover_text(m.about).clicked() {
                    *ask = Some(Ask::Made(m.name));
                    ui.close();
                }
            }
        });
    });
}
const SPREADS: [(Spread, &str, &str); 5] = [
    (Spread::Keys, "One on each key", "Each at its own pitch, for drums and effects"),
    (Spread::Notes, "Each at its own note", "The keys in between are shared, for one instrument recorded note by note"),
    (Spread::Touch, "From soft to hard", "How hard a note is played picks the recording"),
    (Spread::Turns, "In turn", "Another one each time, so that repeated notes don't sound like a machine"),
    (Spread::Together, "All at once", "Layers on top of each other"),
];

/// Which recording is on show, when there are several.
fn pick_rec(ui: &mut Ui, s: &SuperSampler, look: &mut Look) {
    if s.recs.len() < 2 {
        return;
    }
    let name = |i: usize| format!("{}: {}", i + 1, s.recs[i].title());
    let old = look.rec;
    ComboBox::from_id_salt("rec").width(190.0).height(420.0).selected_text(name(look.rec)).truncate().show_ui(ui, |ui| {
        for i in 0..s.recs.len() {
            ui.selectable_value(&mut look.rec, i, name(i));
        }
    }).response.on_hover_text("Which recording is on show");
    if look.rec != old {
        (look.view, look.slice, look.held) = ((0.0, 1.0), 0, None);
    }
}

/// Draws a recording and lets the pointer change it. What can be dragged depends on the tab.
#[allow(clippy::too_many_arguments)]
fn wave(ui: &mut Ui, s: &mut SuperSampler, x: Option<&Sample>, look: &mut Look, see: See, high: f32, about: &str, play: &mut Option<u8>) {
    let wide = ui.available_width().max(100.0);
    let color = face::color(ui);
    let (area, resp, p) = face::stage(ui, wide, high, color);
    face::picture_ends(ui, area.bottom());
    let (Some(x), Some(rec)) = (x, s.recs.get_mut(look.rec)) else {
        p.text(area.center(), Align2::CENTER_CENTER, "No recording", bold(13.0), INK);
        return;
    };
    let secs = x.frames.len() as f32 / x.rate;
    let (sliced, timed) = (see == See::Cuts, see == See::Ends);
    let looping = rec.set.looped != Loops::Off && timed;
    // The strip at the bottom holds the beats, or the keys of the slices.
    let strip = if timed { 20.0 } else if sliced { 28.0 } else { 0.0 };
    let r = Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - strip));
    if let Some(at) = resp.hover_pos() {
        let (zoom, d) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta()));
        let (a, b) = look.view;
        let wide = ((b - a) / zoom).clamp((0.004 / secs).min(1.0), 1.0);
        let t = (at.x - r.left()) / r.width();
        let from = (a + (b - a) * t - wide * t - d.x / r.width() * wide).clamp(0.0, 1.0 - wide);
        look.view = (from, from + wide);
    }
    let (a, b) = look.view;
    let to_x = |t: f32| r.left() + (t - a) / (b - a) * r.width();
    let from_x = |px: f32| (a + (px - r.left()) / r.width() * (b - a)).clamp(0.0, 1.0);
    let place = |s: &RecSettings, g: f32| s.start + g * (s.end - s.start);
    let near = |rec: &Recording, q: Pos2| {
        let mut all: Vec<(Held, f32)> = vec![];
        let set = &rec.set;
        match see {
            See::Cuts => all.extend(rec.cuts.iter().enumerate().map(|(i, t)| (Held::Cut(i), to_x(t / secs)))),
            See::Grains => all.push((Held::Place, to_x(place(set, s.knobs.grain.place)))),
            _ if q.y > r.bottom() => all.extend(rec.marks.iter().enumerate().map(|(i, m)| (Held::Mark(i), to_x(m[0] / secs)))),
            _ => {
                if looping {
                    all.extend([(Held::LoopFrom, to_x(set.loop_from)), (Held::LoopTo, to_x(set.loop_to))]);
                }
                all.extend([(Held::Start, to_x(set.start)), (Held::End, to_x(set.end))]);
            }
        }
        // The lower half takes the loop where both lie on top of each other.
        if q.y < r.center().y {
            all.reverse();
        }
        all.retain(|h| (h.1 - q.x).abs() < 6.0);
        all.into_iter().min_by(|a, b| (a.1 - q.x).abs().total_cmp(&(b.1 - q.x).abs())).map(|h| h.0)
    };
    let on = resp.hover_pos().and_then(|q| near(rec, q));
    if resp.drag_started() {
        look.held = ui.input(|i| i.pointer.press_origin()).and_then(|q| near(rec, q));
        if see == See::Grains {
            look.held = Some(Held::Place);
        }
    }
    const LEAST: f32 = 0.0005;
    if let (Some(h), Some(q)) = (look.held, resp.interact_pointer_pos().filter(|_| resp.dragged())) {
        let t = from_x(q.x);
        let set = &mut rec.set;
        match h {
            Held::Start => set.start = t.min(set.end - LEAST).max(0.0),
            Held::End => set.end = t.max(set.start + LEAST).min(1.0),
            Held::LoopFrom => set.loop_from = t.min(set.loop_to - LEAST).max(0.0),
            Held::LoopTo => set.loop_to = t.max(set.loop_from + LEAST).min(1.0),
            Held::Cut(i) if i < rec.cuts.len() => {
                rec.move_cut(i, (t * secs).min(secs - 0.005));
                look.slice = i;
            }
            Held::Mark(i) if i < rec.marks.len() => {
                let lo = if i > 0 { rec.marks[i - 1][0] + 0.002 } else { 0.0 };
                let hi = rec.marks.get(i + 1).map_or(secs, |m| m[0] - 0.002);
                rec.marks[i][0] = (t * secs).min(hi).max(lo);
            }
            Held::Place => {
                let g = &mut s.knobs.grain.place;
                *g = ((t - set.start) / (set.end - set.start).max(1e-6)).clamp(0.0, 1.0);
            }
            _ => {}
        }
    }
    if on.is_some() || look.held.is_some() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    if let Some(q) = resp.interact_pointer_pos() {
        let t = from_x(q.x) * secs;
        if sliced && resp.double_clicked() && on.is_none() {
            // Right on a hit, if there is one next to the pointer.
            let mono: Vec<f32> = x.frames.iter().map(|f| f[0] + f[1]).collect();
            let hits = stretch::starts(&mono, x.rate, 0.8).into_iter().map(|h| h as f32 / x.rate);
            let reach = 8.0 / r.width() * (b - a) * secs;
            let hit = hits.min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs())).filter(|h| (h - t).abs() < reach);
            if rec.cuts.is_empty() {
                rec.cut_at(vec![rec.set.start * secs]);
            }
            if let Some(i) = rec.cut(hit.unwrap_or_else(|| if look.snap { recordings::quiet_near(x, t) } else { t })) {
                look.slice = i;
            }
            s.knobs.sound.play = Play::Slices;
        } else if sliced && resp.clicked() {
            let n = if rec.cuts.is_empty() { EVEN_CUTS } else { rec.cuts.len() };
            let i = (0..n).rev().find(|i| rec.part(*i, secs).0 <= t).unwrap_or(0);
            look.slice = i;
            *play = (s.knobs.sound.play == Play::Slices).then(|| rec.key_of(i));
        } else if timed && q.y > r.bottom() && resp.double_clicked() && on.is_none() {
            // A mark belongs to the whole beat that is nearest to where it is now.
            let beat = rec.beat(t as f64).round() as f32;
            let i = rec.marks.partition_point(|m| m[0] < t);
            let fits = i.checked_sub(1).is_none_or(|i| rec.marks[i][1] < beat) && rec.marks.get(i).is_none_or(|m| m[1] > beat);
            if fits && beat >= 0.0 && rec.marks.len() < MAX_MARKS {
                rec.marks.insert(i, [t, beat]);
            }
        } else if timed && resp.clicked() && on.is_none() {
            *play = Some(rec.set.root as u8);
        } else if resp.secondary_clicked() {
            match on {
                Some(Held::Cut(i)) => rec.join(i),
                Some(Held::Mark(i)) => drop(rec.marks.remove(i)),
                _ => {}
            }
        }
    }
    if on.is_none() && look.held.is_none() {
        let tip = match see {
            See::Cuts => "Click a slice to hear it. Double-click to cut. Drag a cut to move it, right-click it to remove it",
            See::Grains => "Drag to say where the grains come from",
            _ => "Drag the edges to trim, and the ends of the loop. Click to hear it.\nThe strip below holds the beats: double-click to mark one, drag it, right-click to remove it",
        };
        resp.on_hover_text_at_pointer(key_names(&format!("{tip}.\nCtrl and the wheel zoom")));
    }

    // From here on it is only drawn.
    let set = &rec.set;
    let line = |t: f32, wide: f32, c: Color32| {
        if (a..=b).contains(&t) {
            p.vline(to_x(t).clamp(r.left() + wide / 2.0, r.right() - wide / 2.0), r.y_range(), Stroke::new(wide, c));
        }
    };
    let light = TEXT.gamma_multiply(0.38);
    let count = if rec.cuts.is_empty() { EVEN_CUTS } else { rec.cuts.len() };
    if sliced && look.slice < count {
        let (from, to) = rec.part(look.slice, secs);
        p.rect_filled(Rect::from_x_y_ranges(to_x(from / secs)..=to_x(to / secs), r.y_range()), 0.0, light);
    }
    if looping {
        let at = Rect::from_x_y_ranges(to_x(set.loop_from)..=to_x(set.loop_to), r.y_range());
        p.rect_filled(at, 0.0, light);
        p.rect_filled(Rect::from_min_max(pos2(at.left(), at.bottom() - 6.0), at.max), 0.0, TEXT);
    }
    let pale = INK.gamma_multiply(0.26);
    let mid = r.center().y + 6.0;
    let (w, n, gain) = (r.width() as usize, x.frames.len() as f64, 10f32.powf(set.level / 20.0));
    for px in 0..w {
        let at = |px: usize| ((a + (b - a) * px as f32 / w as f32) as f64 * n) as usize;
        let h = (x.peak(at(px), (at(px + 1) - at(px)).max(1)) * gain).min(1.0) * (r.height() / 2.0 - 24.0).max(8.0);
        let t = from_x(r.left() + px as f32);
        let c = if see != See::Grains && (set.start..=set.end).contains(&t) { INK } else { pale };
        p.vline(r.left() + px as f32, mid - h..=mid + h + 0.5, Stroke::new(1.0, c));
    }
    let say = |right: &str, left: &str| {
        note(&p, area.left_top() + vec2(14.0, 8.0), Align2::LEFT_TOP, about);
        note(&p, area.right_top() + vec2(-14.0, 8.0), Align2::RIGHT_TOP, right);
        note(&p, r.left_bottom() + vec2(14.0, -8.0), Align2::LEFT_BOTTOM, left);
    };
    match see {
        See::Cuts => {
            for i in 0..count {
                let (from, to) = rec.part(i, secs);
                line(from / secs, 1.5, INK.gamma_multiply(0.6));
                let (left, right) = (to_x(from / secs), to_x(to / secs));
                let tag = Rect::from_min_max(pos2(left.max(r.left()), r.bottom()), pos2((right - 1.0).min(r.right()), area.bottom()));
                if tag.width() < 2.0 {
                    continue;
                }
                let k = rec.key_of(i);
                let black = matches!(k % 12, 1 | 3 | 6 | 8 | 10);
                let (fill, ink) = if i == look.slice { (TEXT, INK) } else if black { (INK, TEXT) } else { (color.lerp_to_gamma(TEXT, 0.62), INK) };
                p.rect_filled(tag, 0.0, fill);
                if tag.width() > 26.0 {
                    p.text(tag.center(), Align2::CENTER_CENTER, key_name(k), bold(12.0), ink);
                }
            }
            say(&format!("{count} {}slices, one on each key", if rec.cuts.is_empty() { "even " } else { "" }), "");
        }
        See::Grains => {
            let g = &s.knobs.grain;
            let rnd = |i: f32| ((i * 12.9898).sin() * 43758.547).fract().abs();
            let from = place(set, g.place);
            let run = if g.speed.abs() < 0.01 { 0.0 } else { (0.25 * g.speed.abs() + 0.06).min(0.5) * g.speed.signum() };
            let n = (g.dense * 5.0).clamp(10.0, 64.0) as usize;
            for i in 0..n {
                let f = i as f32;
                let t = (from + run * f / n as f32 + (rnd(f * 3.3) * 2.0 - 1.0) * g.spray / secs).clamp(0.0, 1.0);
                let side = (if i % 2 == 1 { 1.0 } else { -1.0 }) * g.sides * 0.6 + (rnd(f * 7.1) * 2.0 - 1.0) * (g.spray_side * 0.9 + 0.08);
                let at = pos2(to_x(t), mid + side.clamp(-1.0, 1.0) * (r.height() / 2.0 - 40.0).max(8.0));
                let wide = (g.size / secs / (b - a) * r.width() * 0.5).clamp(5.0, 120.0);
                let tall = 5.0 + 6.0 * (1.0 - g.spray_level * rnd(f * 5.7));
                let shape = [at - vec2(wide, 0.0), at - vec2(wide * 0.3, tall), at + vec2(wide * 0.3, -tall), at + vec2(wide, 0.0), at + vec2(wide * 0.3, tall), at + vec2(-wide * 0.3, tall)];
                p.add(epaint::Shape::convex_polygon(shape.to_vec(), if rnd(f * 9.7) < 0.32 { TEXT } else { INK }, Stroke::new(1.0, color)));
            }
            line(from, 3.0, TEXT);
            let how = if g.speed == 0.0 { "Stands still at the ivory line".to_string() } else { format!("Starts at the ivory line, moves at {}", times(g.speed)) };
            say("Each shape is a grain. Up is left, down is right", &how);
        }
        See::Ends => {
            line(set.start, 4.0, TEXT);
            line(set.end, 4.0, TEXT);
            p.rect_filled(Rect::from_min_max(pos2(area.left(), r.bottom()), area.max), 0.0, INK.gamma_multiply(0.14));
            if rec.marks.is_empty() {
                p.text(pos2(area.left() + 14.0, r.bottom() + 10.0), Align2::LEFT_CENTER, "Beats: none marked", FontId::proportional(12.0), INK);
            }
            let mut last = f32::MIN;
            for m in &rec.marks {
                let px = to_x(m[0] / secs);
                if (a..=b).contains(&(m[0] / secs)) {
                    p.vline(px, r.bottom()..=area.bottom(), Stroke::new(2.0, INK));
                    if px - last > 24.0 {
                        p.text(pos2(px + 4.0, r.bottom() + 10.0), Align2::LEFT_CENTER, format!("{:.0}", m[1] + 1.0), FontId::proportional(12.0), INK);
                        last = px;
                    }
                }
            }
            let how = match set.looped {
                Loops::Off => "",
                Loops::Around => "The pale part repeats while a key is held",
                Loops::Bounce => "The pale part goes back and forth while a key is held",
            };
            say(&format!("{}, {}{}", rec.title(), super::widgets::secs(secs), if set.reverse { ", backwards" } else { "" }), how);
        }
    }
    trim(&p, area);
}

fn sample(ui: &mut Ui, ch: usize, s: &mut SuperSampler, x: Option<&Sample>, look: &mut Look, ask: &mut Option<Ask>, play: &mut Option<u8>) {
    if s.recs.is_empty() {
        let high = face::tall(ui, 150.0);
        return wave(ui, s, x, look, See::Ends, high, "", play);
    }
    let secs = x.map_or(0.0, |x| x.frames.len() as f32 / x.rate);
    ui.horizontal_wrapped(|ui| {
        ui.add_enabled_ui(x.is_some(), |ui| {
            for (a, name, tip) in [
                (Ask::Trim, "Trim silence", "Moves the start and end to where the sound is"),
                (Ask::Level, "Full level", "Turns it up until its loudest point is nearly full"),
                (Ask::Key, "Find its note", "So that every key plays its own note. It needs one clear note"),
                (Ask::Fit, "Fit the tempo", "Guesses its tempo and stretches it to the song's, at the same pitch"),
                (Ask::Beats, "Find its beats", "Marks every beat, so that playing that speeds up and slows down stays with the song"),
            ] {
                if ui.button(name).on_hover_text(tip).clicked() {
                    *ask = Some(a);
                }
            }
        });
        pick_rec(ui, s, look);
    });
    let high = face::tall(ui, 150.0);
    wave(ui, s, x, look, See::Ends, high, "", play);
    let i = look.rec;
    let head = format!("rec{}.", i + 1);
    cards(ui, &[1.15, 0.9, 1.0], |ui, n| match n {
        0 => {
            title(ui, "What plays");
            fields(ui, ch, s, &[], &head, &["start", "end", "fade_in", "fade_out"]);
            fields(ui, ch, s, &[
                (74.0, &|ui, s| _ = named(ui, " ", |ui| check(ui, &mut s.recs[i].set.reverse, "Reverse"))),
                (86.0, &|ui, s| _ = named(ui, " ", |ui| check(ui, &mut s.recs[i].set.whole, "To the end")).on_hover_text("Play it all, even if the note is shorter")),
            ], &head, &["level", "pan"]);
        }
        1 => {
            title(ui, "Pitch");
            fields(ui, ch, s, &[], &head, &["root", "semi", "fine"]);
            let tip = "How the wave is read between its points: Fine is exact, Smooth a little duller, Raw has the metallic edges of early samplers";
            fields(ui, ch, s, &[(110.0, &|ui, s| _ = ui.scope(|ui| named(ui, "Reads the wave", |ui| choose(ui, "read", &mut s.knobs.sound.read, Read::ALL, Read::label))).response.on_hover_text(tip))], &head, &["track"]);
        }
        _ => {
            title(ui, "Loop");
            mix(ui, &[130.0, 106.0], |ui, n| {
                let set = &mut s.recs[i].set;
                if n == 0 {
                    return named(ui, "While a key is held", |ui| choose(ui, "loop", &mut set.looped, Loops::ALL, Loops::label));
                }
                named(ui, " ", |ui| ui.add_enabled_ui(set.looped != Loops::Off, |ui| check(ui, &mut set.leaves, "Then the rest")).inner).on_hover_text("When the note ends, leave the loop and play what comes after it");
            });
            fields(ui, ch, s, &[], &head, &["loop_from", "loop_to", "loop_fade"]);
        }
    });
    cards(ui, &[0.62, 1.5], |ui, n| {
        if n == 0 {
            title(ui, "Time");
            mix(ui, &[150.0], |ui, _| named(ui, "How long it takes", |ui| choose(ui, "time", &mut s.recs[i].set.time, Fit::ALL, Fit::label)));
            fields(ui, ch, s, &[], &head, &["bpm", "length"]);
            fields(ui, ch, s, &[], "", &["piece", "later"]);
            check(ui, &mut s.knobs.sound.sharp_hits, "Sharp hits").on_hover_text("When it is stretched, keep drum hits sharp and exactly on time");
            let marks = &mut s.recs[i].marks;
            if !marks.is_empty() && ui.button(format!("Remove {} beats", marks.len())).clicked() {
                marks.clear();
            }
        } else {
            title(ui, "Change the recording itself").on_hover_text("As an audio editor does. The result is a new file, the old one stays");
            ui.add_enabled_ui(x.is_some(), |ui| edit(ui, &s.recs[i].set, secs, &mut look.tools, ask));
        }
    });
}

/// Buttons that change a recording for good.
fn edit(ui: &mut Ui, set: &RecSettings, secs: f32, t: &mut Tools, ask: &mut Option<Ask>) {
    let (from, to) = (set.start * secs, set.end * secs);
    let all = from <= 0.0 && to >= secs;
    let part = if all { (None, None) } else { (Some(from), Some(to)) };
    let mut go = |ui: &mut Ui, on: bool, name: &str, tip: &str, step: Step| {
        if ui.add_enabled(on, Button::new(name)).on_hover_text(tip).clicked() {
            *ask = Some(Ask::Edit(vec![step]));
        }
    };
    let value = |ui: &mut Ui, v: &mut f32, lo: f32, hi: f32, unit: &str| {
        ui.add(DragValue::new(v).range(lo..=hi).speed((hi - lo) / 600.0).max_decimals(2).suffix(unit));
    };
    let line = |ui: &mut Ui, name: &str, add: &mut dyn FnMut(&mut Ui)| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            ui.allocate_ui_with_layout(vec2(84.0, 26.0), Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_width(84.0);
                ui.label(RichText::new(name).color(DIM));
            });
            add(ui);
        });
    };
    {
        line(ui, "Chosen part", &mut |ui| {
            go(ui, !all, "Keep only it", "Takes away the rest", Step::Keep { from, to });
            go(ui, !all, "Take it out", "Joins what is before and after it", Step::Cut { from, to });
            go(ui, true, "Silence it", "", Step::Silence { from, to });
            go(ui, true, "Turn it round", "Plays backwards from now on", Step::Reverse { from: part.0, to: part.1 });
            go(ui, true, "Louder by", "Below 0 is quieter", Step::Gain { db: t.db, from: part.0, to: part.1 });
            value(ui, &mut t.db, -60.0, 60.0, " dB");
        });
        line(ui, "Length, pitch", &mut |ui| {
            go(ui, true, "Stretch", "New length and new pitch, each without the other", Step::Stretch { times: Some(t.length), semitones: Some(t.pitch) });
            value(ui, &mut t.length, 0.1, 10.0, " times");
            value(ui, &mut t.pitch, -36.0, 36.0, " st");
            go(ui, true, "Tape speed", "Slower and lower together, or faster and higher", Step::Tape { semitones: t.tape });
            value(ui, &mut t.tape, -36.0, 36.0, " st");
            go(ui, true, "Repeat", "Puts it behind itself", Step::Repeat { times: t.repeat });
            ui.add(DragValue::new(&mut t.repeat).range(2..=64).speed(0.05).suffix(" times"));
            go(ui, true, "Silence at start", "Adds silence where the start is", Step::InsertSilence { at: from, seconds: t.silence });
            value(ui, &mut t.silence, 0.01, 30.0, " s");
        });
        line(ui, "Clean", &mut |ui| {
            go(ui, true, "Trim", "Leaves out the silence at both ends", Step::Trim {});
            go(ui, true, "Full level", "Turns it up until its loudest point is just below full", Step::Normalize { peak_db: -0.3 });
            go(ui, true, "Less noise", "Takes steady noise away. If only a part is marked, that part tells what the noise is", Step::RemoveNoise { db: Some(t.noise), from: part.0, to: part.1 });
            value(ui, &mut t.noise, 1.0, 60.0, " dB");
            go(ui, true, "Mend clicks", "Mends single points that jump out", Step::RemoveClicks {});
            go(ui, true, "Centre the wave", "Takes away an offset, which costs loudness and can click (DC offset)", Step::RemoveDc {});
        });
        line(ui, "Fades, sides", &mut |ui| {
            go(ui, true, "Fade in", "", Step::FadeIn { seconds: t.fade });
            go(ui, true, "Fade out", "", Step::FadeOut { seconds: t.fade });
            value(ui, &mut t.fade, 0.001, 30.0, " s");
            go(ui, true, "Smooth loop", "Blends the end into the start, so that all of it goes round without a bump", Step::SmoothLoop { seconds: t.blend });
            value(ui, &mut t.blend, 0.001, 10.0, " s");
            go(ui, true, "Mono", "Both sides the same", Step::Mono {});
            go(ui, true, "Swap sides", "", Step::SwapSides {});
            go(ui, true, "Width", "0 is mono, 1 as it is, 2 wider", Step::Width { amount: t.width });
            value(ui, &mut t.width, 0.0, 2.0, "");
        });
    }
}

/// Says that the keys play something else, and changes it.
fn turn_to(ui: &mut Ui, s: &mut SuperSampler, to: Play, now: &str, button: &str) {
    if s.knobs.sound.play != to {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(now).color(DIM));
            if ui.button(button).clicked() {
                start(s, to);
            }
        });
    }
}

fn slices(ui: &mut Ui, ch: usize, s: &mut SuperSampler, x: Option<&Sample>, look: &mut Look, ask: &mut Option<Ask>, play: &mut Option<u8>) {
    if s.recs.is_empty() {
        let high = face::tall(ui, 150.0);
        return wave(ui, s, x, look, See::Cuts, high, "", play);
    }
    turn_to(ui, s, Play::Slices, "The keys do not play slices now.", "Play slices");
    let i = look.rec;
    ui.horizontal_wrapped(|ui| {
        ui.add_enabled_ui(x.is_some(), |ui| {
            if ui.button("Cut at every hit").clicked() {
                *ask = Some(Ask::Cut(Cuts::Hits(look.faint)));
            }
            ui.add(Slider::new(&mut look.faint, 0.0..=1.0).show_value(false)).on_hover_text("Further right also finds faint hits");
            ui.menu_button("Cut evenly", |ui| {
                for (n, name) in [(0.25, "Every sixteenth"), (0.5, "Every eighth"), (1.0, "Every beat"), (2.0, "Every half bar"), (4.0, "Every bar")] {
                    if ui.button(name).clicked() {
                        *ask = Some(Ask::Cut(Cuts::Every(n)));
                    }
                }
                for n in [4, 8, 16, 32, 64] {
                    if ui.button(format!("Into {n} equal parts")).clicked() {
                        *ask = Some(Ask::Cut(Cuts::Parts(n)));
                    }
                }
            });
            check(ui, &mut look.snap, "Cut where it is quiet").on_hover_text("New cuts move to the nearest crossing through zero, so that they do not click");
            if ui.add_enabled(!s.recs[i].cuts.is_empty(), Button::new("Remove the cuts")).clicked() {
                s.recs[i].cut_at(vec![]);
            }
            ui.menu_button("Write as notes", |ui| {
                for (o, name) in [(Order::Same, "In their order"), (Order::Reverse, "From last to first"), (Order::Shuffle, "Shuffled")] {
                    if ui.button(name).on_hover_text("One note for each slice, in this pattern. Its old notes on this channel go").clicked() {
                        *ask = Some(Ask::Notes(o));
                    }
                }
            });
        });
        pick_rec(ui, s, look);
    });
    let high = face::tall(ui, 170.0);
    wave(ui, s, x, look, See::Cuts, high, "", play);
    let i = look.rec;
    let n = look.slice;
    cards(ui, &[1.0], |ui, _| {
        if n >= s.recs[i].slices.len() {
            title(ui, "One slice");
            return dim(ui, "Without cuts it plays as sixteen even slices. Cut it to give a slice settings of its own.");
        }
        ui.horizontal_wrapped(|ui| {
            title(ui, &format!("Slice {} on {}", n + 1, key_name(s.recs[i].key_of(n))));
            let all = s.recs[i].slices.len();
            if ui.add_enabled(n > 0, Button::new("<")).on_hover_text("The slice before it").clicked() {
                look.slice = n - 1;
            }
            if ui.add_enabled(n + 1 < all, Button::new(">")).on_hover_text("The next slice").clicked() {
                look.slice = n + 1;
            }
            let d = &mut s.recs[i].slices[n];
            ui.add(TextEdit::singleline(&mut d.name).hint_text("Its name").desired_width(120.0).char_limit(40));
            check(ui, &mut d.on, "On");
            check(ui, &mut d.reverse, "Reverse");
            if ui.button("Same for all").on_hover_text("Gives every slice these settings").clicked() {
                let r = &mut s.recs[i];
                let from = r.slices[n].clone();
                r.slices.iter_mut().for_each(|x| *x = SliceSettings { name: std::mem::take(&mut x.name), ..from.clone() });
            }
            if ui.add_enabled(n > 0, Button::new("Join to the last")).on_hover_text("Takes away the cut before it").clicked() {
                s.recs[i].join(n);
            }
        });
        if n < s.recs[i].slices.len() {
            let head = format!("rec{}.slice{}.", i + 1, n + 1);
            fields(ui, ch, s, &[], &head, &["level", "pan", "tune", "begin", "length", "attack", "fade", "cutoff", "resonance", "drive", "cut"]);
        }
    });
    cards(ui, &[1.0], |ui, _| {
        title(ui, "All slices");
        fields(ui, ch, s, &[
            (150.0, &|ui, s| named(ui, "They lie on", |ui| choose(ui, "row", &mut s.recs[i].set.row, KeyRow::ALL, KeyRow::label))),
            (190.0, &|ui, s| _ = named(ui, " ", |ui| check(ui, &mut s.recs[i].set.run_on, "Play on past the next cut")).on_hover_text("For as long as the key is held")),
        ], &format!("rec{}.", i + 1), &["root", "cut"]);
    });
}

fn keys(ui: &mut Ui, ch: usize, s: &mut SuperSampler, waves: &[Option<Arc<Rec>>], look: &mut Look, ask: &mut Option<Ask>, play: &mut Option<u8>) {
    ui.horizontal_wrapped(|ui| {
        ui.menu_button("Add a recording", |ui| load_menu(ui, ask));
        ui.menu_button("Arrange them", |ui| {
            for (how, name, tip) in SPREADS {
                if ui.button(name).on_hover_text(tip).clicked() {
                    recordings::arrange(s, how, STEP_KEY);
                }
            }
        });
        if ui.add_enabled(!s.recs.is_empty(), Button::new("Find all notes")).on_hover_text("Listens for the note of each, or reads it from the name, and gives each the keys around it").clicked() {
            *ask = Some(Ask::Keys);
        }
        check(ui, &mut s.knobs.sound.evened, "Even out layers").on_hover_text("Turns layers down when several sound at once, so that all notes are equally loud");
        ui.label(RichText::new("In a group plays").color(DIM));
        choose(ui, "turns", &mut s.knobs.sound.turns, Turns::ALL, Turns::label);
    });
    map(ui, s, waves, look, play);
    let (mut gone, mut copy) = (None, None);
    let i = look.rec;
    let here = i < s.recs.len();
    let head = format!("rec{}.", i + 1);
    cards(ui, if here { &[0.8, 1.0, 1.0] } else { &[1.0] }, |ui, n| match n {
        0 => {
            title(ui, "Recordings");
            ScrollArea::vertical().id_salt("recordings").max_height(128.0).show_rows(ui, 26.0, s.recs.len(), |ui, rows| {
                for i in rows {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let r = &mut s.recs[i];
                        check(ui, &mut r.set.on, "").on_hover_text("Whether it plays");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Remove").clicked() {
                                gone = Some(i);
                            }
                            if ui.small_button("Copy").clicked() {
                                copy = Some(i);
                            }
                            ui.label(RichText::new(format!("{} to {}", key(r.set.low), key(r.set.high))).size(12.0).color(DIM));
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                let b = Button::selectable(look.rec == i, format!("{}: {}", i + 1, r.title())).truncate();
                                if ui.add(b).clicked() {
                                    look.rec = i;
                                }
                            });
                        });
                    });
                }
            });
        }
        1 => {
            let r = &mut s.recs[i];
            let shown = r.title();
            title(ui, &format!("Recording {}: where it lies", i + 1)).on_hover_text(&r.set.path);
            mix(ui, &[140.0, 90.0], |ui, n| {
                if n == 0 {
                    ui.add(TextEdit::singleline(&mut r.set.name).hint_text(&shown).desired_width(f32::INFINITY).char_limit(80)).on_hover_text("Its name");
                } else {
                    check(ui, &mut r.set.stand_in, "Stands in").on_hover_text("Your next recording takes its place");
                }
            });
            fields(ui, ch, s, &[], &head, &["root", "low", "high", "fade_keys", "soft", "hard", "fade_touch"]);
        }
        _ => {
            title(ui, "How it plays with others");
            fields(ui, ch, s, &[], &head, &["group", "cut", "level", "pan", "semi", "fine", "track", "cutoff"]);
        }
    });
    if let Some(i) = copy.filter(|_| s.recs.len() < MAX_RECS) {
        s.recs.insert(i + 1, s.recs[i].clone());
        (look.rec, look.count) = (i + 1, s.recs.len());
    }
    if let Some(i) = gone {
        s.recs.remove(i);
        look.rec = look.rec.min(s.recs.len().saturating_sub(1));
    }
}

/// The recordings as boxes: keys from left to right, touch from bottom to top.
fn map(ui: &mut Ui, s: &mut SuperSampler, waves: &[Option<Arc<Rec>>], look: &mut Look, play: &mut Option<u8>) {
    const KEYS: f32 = 38.0;
    let (room, high) = (ui.available_width().max(200.0), face::tall(ui, 180.0));
    let color = face::color(ui);
    let (all, resp, p) = face::stage(ui, room, high, color);
    face::picture_ends(ui, all.bottom());
    let r = Rect::from_min_max(all.min, pos2(all.right(), all.bottom() - KEYS));
    let wide = r.width() / 128.0;
    let key_at = |x: f32| ((x - r.left()) / wide).clamp(0.0, 127.0);
    let touch_at = |y: f32| ((r.bottom() - y) / r.height()).clamp(0.0, 1.0);
    let place = |x: &RecSettings| {
        Rect::from_min_max(pos2(r.left() + x.low * wide, r.bottom() - x.hard * r.height()), pos2(r.left() + (x.high + 1.0) * wide, r.bottom() - x.soft * r.height()))
    };
    let edge = |b: Rect, q: Pos2| {
        if (q.x - b.left()).abs() < 4.0 {
            Edge::Low
        } else if (q.x - b.right()).abs() < 4.0 {
            Edge::High
        } else if (q.y - b.top()).abs() < 4.0 {
            Edge::Hard
        } else if (q.y - b.bottom()).abs() < 4.0 {
            Edge::Soft
        } else {
            Edge::All
        }
    };
    if let Some(q) = resp.hover_pos()
        && let Some(x) = s.recs.get(look.rec)
        && place(&x.set).expand(4.0).contains(q)
        && r.contains(q)
    {
        ui.ctx().set_cursor_icon(match edge(place(&x.set), q) {
            Edge::Low | Edge::High => CursorIcon::ResizeHorizontal,
            Edge::Soft | Edge::Hard => CursorIcon::ResizeVertical,
            Edge::All => CursorIcon::Grab,
        });
    }
    if let Some(q) = resp.interact_pointer_pos() {
        let from = ui.input(|i| i.pointer.press_origin()).unwrap_or(q);
        if from.y > r.bottom() {
            if resp.clicked() {
                *play = Some(key_at(q.x) as u8);
            }
        } else {
            if resp.drag_started() || resp.clicked() {
                // The one that is picked first, then whichever lies there. A click goes on to the next below.
                let here = |i: usize| place(&s.recs[i].set).expand(3.0).contains(from);
                let n = s.recs.len();
                let begin = look.rec + resp.clicked() as usize;
                if let Some(i) = (0..n).map(|k| (begin + k) % n).find(|i| here(*i)) {
                    look.rec = i;
                    if resp.drag_started() {
                        look.edge = Some((edge(place(&s.recs[i].set), from), key_at(from.x), touch_at(from.y)));
                    }
                }
            }
            if resp.dragged()
                && let (Some((e, k0, _)), Some(x)) = (look.edge, s.recs.get_mut(look.rec))
            {
                let (k, t) = (key_at(q.x), (touch_at(q.y) * 100.0).round() / 100.0);
                let x = &mut x.set;
                match e {
                    Edge::Low => x.low = k.floor().min(x.high),
                    Edge::High => x.high = k.floor().max(x.low),
                    Edge::Soft => x.soft = t.min(x.hard),
                    Edge::Hard => x.hard = t.max(x.soft),
                    Edge::All => {
                        let by = (k - k0).round().clamp(-x.low, 127.0 - x.high);
                        if by != 0.0 {
                            (x.low, x.high, x.root) = (x.low + by, x.high + by, (x.root + by).clamp(0.0, 127.0));
                            look.edge = Some((e, k0 + by, 0.0));
                        }
                    }
                }
            }
        }
    }
    let one = |i: usize, x: &RecSettings| {
        let (b, on) = (place(x).shrink(1.0), look.rec == i);
        p.rect_filled(b, 5.0, if on { INK } else { INK.gamma_multiply(0.3) });
        if b.width() > 60.0
            && b.height() > 34.0
            && let Some(x) = waves.get(i).and_then(|w| w.as_ref()).map(|w| &*w.sound).filter(|x| !x.frames.is_empty())
        {
            let (n, w) = (x.frames.len() as f32, b.width() as usize);
            for px in (0..w).filter(|px| r.x_range().contains(b.left() + *px as f32)) {
                let at = |px: usize| (px as f32 / w as f32 * n) as usize;
                let h = x.peak(at(px), (at(px + 1) - at(px)).max(1)).min(1.0) * (b.height() / 2.0 - 8.0);
                p.vline(b.left() + px as f32, b.center().y - h..=b.center().y + h, Stroke::new(1.0, if on { color.gamma_multiply(0.5) } else { INK.gamma_multiply(0.4) }));
            }
        }
        // Names of boxes that begin at the same corner stand below each other.
        let above = s.recs[..i].iter().filter(|r| (r.set.low, r.set.hard) == (x.low, x.hard)).count() as f32;
        if b.width() > 40.0 {
            p.with_clip_rect(b.intersect(all)).text(b.left_top() + vec2(10.0, 8.0 + above * 15.0), Align2::LEFT_TOP, s.recs[i].title(), bold(13.0), if on { TEXT } else { INK });
        }
    };
    s.recs.iter().enumerate().filter(|x| x.0 != look.rec).for_each(|(i, x)| one(i, &x.set));
    if let Some(x) = s.recs.get(look.rec) {
        one(look.rec, &x.set);
    }
    // The keyboard, with the picked recording's own key in the color of the plugin.
    p.rect_filled(Rect::from_min_max(pos2(r.left(), r.bottom()), all.max), 0.0, TEXT);
    let own = s.recs.get(look.rec).map(|x| x.set.root.round() as u8);
    for k in 0..128u8 {
        let black = matches!(k % 12, 1 | 3 | 6 | 8 | 10);
        let b = Rect::from_min_size(pos2(r.left() + k as f32 * wide, r.bottom()), vec2(wide, if black { KEYS * 0.6 } else { KEYS }));
        if own == Some(k) {
            p.rect_filled(b, 0.0, color.lerp_to_gamma(INK, 0.25));
        } else if black {
            p.rect_filled(b.shrink2(vec2(0.5, 0.0)), 0.0, INK);
        }
        if matches!(k % 12, 0 | 5) {
            p.vline(b.left(), b.top()..=all.bottom(), Stroke::new(1.0, INK.gamma_multiply(0.35)));
        }
        if k % 12 == 0 && wide > 6.0 {
            p.text(pos2(b.left() + 3.0, all.bottom() - 2.0), Align2::LEFT_BOTTOM, key_name(k), FontId::proportional(10.0), INK);
        }
    }
    trim(&p, all);
    resp.on_hover_text_at_pointer("Each box is a recording: from its lowest to its highest key, and from soft (bottom) to hard (top).\nDrag a box or its edges. Click again for the one below it. The keys underneath play");
}

fn grains(ui: &mut Ui, ch: usize, s: &mut SuperSampler, x: Option<&Sample>, look: &mut Look, play: &mut Option<u8>) {
    turn_to(ui, s, Play::Grains, "The keys do not play grains now.", "Play grains");
    ui.horizontal_wrapped(|ui| {
        let g = &mut s.knobs.grain;
        check(ui, &mut g.loops, "Starts over at the end").on_hover_text("At the end of the recording. Off, the note ends there");
        check(ui, &mut g.sync, "In time with the song").on_hover_text("Start one every so many steps of the song, which stutters in time");
        check(ui, &mut g.keep_hits, "Keep hits whole").on_hover_text("So that drums stay sharp when they are slowed down");
        ui.label(RichText::new("Keys change").color(DIM));
        choose(ui, "key to", &mut g.key_to, KeyTo::ALL, KeyTo::label);
        if ui.button("Freeze").on_hover_text("Stands still where it is, or goes on").clicked() {
            g.speed = if g.speed == 0.0 { 1.0 } else { 0.0 };
        }
        pick_rec(ui, s, look);
    });
    let high = face::tall(ui, 180.0);
    wave(ui, s, x, look, See::Grains, high, "", play);
    cards(ui, &[0.7, 1.2, 0.4], |ui, i| match i {
        0 => {
            title(ui, "Where in the recording");
            fields(ui, ch, s, &[], "grain.", &["place", "speed"]);
        }
        1 => {
            title(ui, "One grain");
            fields(ui, ch, s, &[], "grain.", &["size", "soft", "pitch", "hit_hold"]);
        }
        _ => {
            title(ui, "How many");
            let one = if s.knobs.grain.sync { "steps" } else { "dense" };
            fields(ui, ch, s, &[], "grain.", &[one]);
        }
    });
    cards(ui, &[1.3, 0.6, 0.6], |ui, i| match i {
        0 => {
            title(ui, "By chance");
            fields(ui, ch, s, &[], "grain.", &["spray", "spray_pitch", "spray_level", "backwards", "octaves"]);
        }
        1 => {
            title(ui, "Left and right");
            fields(ui, ch, s, &[], "grain.", &["sides", "spray_side"]);
        }
        _ => {
            title(ui, "Sway of the distance");
            fields(ui, ch, s, &[], "grain.", &["sway", "sway_rate"]);
        }
    });
}

/// The record under a hand, or the path that the hand takes.
fn hand(ui: &mut Ui, s: &mut SuperSampler, x: Option<&Sample>, look: &mut Look, high: f32, about: &str) {
    let (wide, color) = (ui.available_width().max(100.0), face::color(ui));
    if s.knobs.scratch.by == Hand::Hand {
        let (r, resp, p) = face::stage(ui, wide, high, color);
        face::picture_ends(ui, r.bottom());
        platter(ui, &mut s.knobs.scratch, r, &p, resp);
        note(&p, r.left_top() + vec2(14.0, 8.0), Align2::LEFT_TOP, about);
        note(&p, r.left_bottom() + vec2(14.0, -8.0), Align2::LEFT_BOTTOM, "Hold a key and turn the record");
        return;
    }
    let part = s.recs.get(look.rec).map(|r| (r.set.start, r.set.end));
    look.path = look.path.min(s.paths.len().saturating_sub(1));
    let Some(path) = s.paths.get_mut(look.path) else {
        let (r, _, p) = face::stage(ui, wide, high, color);
        face::picture_ends(ui, r.bottom());
        p.text(r.center(), Align2::CENTER_CENTER, "There is no path yet. + on the tab Scratch adds one", bold(13.0), INK);
        return;
    };
    let mut point = look.point;
    let volume = path.volume.clone();
    let r = path_line(ui, &mut path.moves, (high - 62.0).max(110.0), x.zip(part).map(|(x, p)| (x, p, &volume[..])), 0, &mut point);
    note(&ui.painter_at(r), r.left_top() + vec2(14.0, 8.0), Align2::LEFT_TOP, about);
    let low = path_line(ui, &mut path.volume, 54.0, None, 1000, &mut point);
    face::picture_ends(ui, low.bottom());
    look.point = point;
}

fn scratch(ui: &mut Ui, ch: usize, s: &mut SuperSampler, x: Option<&Sample>, look: &mut Look, play: &mut Option<u8>) {
    turn_to(ui, s, Play::Scratch, "The keys do not scratch now.", "Scratch");
    let first = s.recs.get(look.rec).map_or(60.0, |r| r.set.root);
    let drawn = s.knobs.scratch.by == Hand::Paths;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Moved by").color(DIM));
        if let Some(h) = face::segments(ui, Some(s.knobs.scratch.by), Hand::ALL, Hand::label) {
            s.knobs.scratch.by = h;
        }
        if drawn {
            ui.label(RichText::new("Path on").color(DIM));
            ui.spacing_mut().item_spacing.x = 3.0;
            for i in 0..s.paths.len() {
                let name = &s.paths[i].set.name;
                let on = look.path == i;
                let b = Button::new(RichText::new(key(first + i as f32)).color(if on { INK } else { TEXT })).min_size(vec2(30.0, 26.0)).corner_radius(5.0);
                let r = ui.add(if on { b.fill(ACCENT) } else { b }).on_hover_text(if name.is_empty() { "A path of your own. Click to hear it" } else { name });
                if r.clicked() {
                    look.path = i;
                    *play = Some((first as usize + i).min(127) as u8);
                }
            }
            if ui.add_enabled(s.paths.len() < MAX_PATHS, Button::new("+")).on_hover_text("A new path on the next key").clicked() {
                look.path = s.paths.len();
                s.paths.push(crate::super_sampler::Path::default());
            }
            if ui.add_enabled(look.path < s.paths.len(), Button::new("-")).on_hover_text("Take this path away").clicked() {
                s.paths.remove(look.path);
                look.path = look.path.min(s.paths.len().saturating_sub(1));
            }
            ui.add_space(6.0);
            ui.menu_button("Ready-made", |ui| {
                for r in crate::super_samplers::paths() {
                    if ui.button(&r.name).on_hover_text(&r.about).clicked() {
                        if s.paths.is_empty() {
                            s.paths.push(r.path.clone());
                        } else {
                            let i = look.path.min(s.paths.len() - 1);
                            s.paths[i] = r.path.clone();
                        }
                        ui.close();
                    }
                }
            });
            ui.add_space(6.0);
        }
        pick_rec(ui, s, look);
    });
    let high = face::tall(ui, 190.0);
    hand(ui, s, x, look, high, "");
    let n = look.path;
    cards(ui, &[1.1, 1.5, 0.8], |ui, i| match i {
        0 => {
            title(ui, "This path");
            if !drawn || n >= s.paths.len() {
                return dim(ui, if drawn { "+ adds one." } else { "Pick Drawn paths to let the record move by itself." });
            }
            let name = if s.paths[n].set.sync { "steps" } else { "secs" };
            fields(ui, ch, s, &[
                (90.0, &|ui, s| _ = named(ui, "Name", |ui| ui.add(TextEdit::singleline(&mut s.paths[n].set.name).hint_text("Its name").desired_width(f32::INFINITY).char_limit(40)))),
                (72.0, &|ui, s| _ = named(ui, " ", |ui| check(ui, &mut s.paths[n].set.sync, "In time")).on_hover_text("Its length follows the tempo of the song")),
                (78.0, &|ui, s| _ = named(ui, " ", |ui| check(ui, &mut s.paths[n].set.again, "Repeats")).on_hover_text("Starts over for as long as the key is held")),
            ], &format!("path{}.", n + 1), &[name]);
        }
        1 => {
            title(ui, "The record");
            fields(ui, ch, s, &[], "scratch.", &["speed", "smooth", "spin_up", "spin_down"]);
        }
        _ => {
            title(ui, "The hand");
            fields(ui, ch, s, &[], "scratch.", &["hand", "grip"]);
        }
    });
}

/// The record itself. Turning it moves the hand, and holds the record while it is touched.
fn platter(ui: &Ui, s: &mut ScratchSettings, r: Rect, p: &Painter, c: Response) {
    /// Seconds for one turn, at 33 1/3 turns a minute.
    const TURN: f32 = 1.8;
    let mid = r.center();
    if c.dragged()
        && let Some(q) = c.interact_pointer_pos()
    {
        let angle = |q: Pos2| (q.y - mid.y).atan2(q.x - mid.x);
        let mut by = angle(q) - angle(q - c.drag_delta());
        by -= (by / std::f32::consts::TAU).round() * std::f32::consts::TAU;
        s.hand = (s.hand + by / std::f32::consts::TAU * TURN).clamp(-8.0, 8.0);
        s.grip = 1.0;
    }
    if c.drag_stopped() {
        s.grip = 0.0;
    }
    if c.double_clicked() {
        s.hand = 0.0;
    }
    let size = (r.height() / 2.0 - 14.0).max(20.0);
    p.circle_filled(mid, size, INK);
    for n in 1..=7 {
        p.circle_stroke(mid, size * (0.36 + 0.085 * n as f32), Stroke::new(1.0, LINE_BAR));
    }
    p.circle_filled(mid, size * 0.32, face::color(ui).lerp_to_gamma(TEXT, 0.35));
    let a = s.hand / TURN * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    let way = vec2(a.cos(), a.sin());
    p.line_segment([mid + way * size * 0.36, mid + way * size * 0.96], Stroke::new(4.0, TEXT));
    p.circle_filled(mid, size * 0.03, INK);
    c.on_hover_text("Hold a key and turn the record. Double-click to put it back.\nTo record the movement, draw a curve for the knob Hand");
}

/// The points of a path as a line. `base` tells the two lines of a path apart.
fn path_line(ui: &mut Ui, v: &mut Vec<Point>, high: f32, back: Option<(&Sample, (f32, f32), &[Point])>, base: usize, held: &mut Option<usize>) -> Rect {
    let (wide, color) = (ui.available_width().max(100.0), face::color(ui));
    let main = base == 0;
    let (r, c, p) = face::stage(ui, wide, high, color);
    for i in 1..16 {
        p.vline(r.left() + r.width() * i as f32 / 16.0, r.y_range(), Stroke::new(1.0, INK.gamma_multiply(if i % 4 == 0 { 0.3 } else { 0.12 })));
    }
    let inner = Rect::from_min_max(r.min + vec2(6.0, if main { 32.0 } else { 8.0 }), r.max - vec2(6.0, if main { 30.0 } else { 8.0 }));
    // What is heard: the recording where the hand is, and louder the faster it moves.
    if let Some((x, (a, b), volume)) = back {
        let n = inner.width() as usize;
        let fast = |t: f32| (height(v, (t + 0.002).min(1.0)) - height(v, (t - 0.002).max(0.0))).abs() / 0.004;
        let most = (0..=200).map(|i| fast(i as f32 / 200.0)).fold(0.2, f32::max);
        let frames = x.frames.len() as f32;
        for px in 0..n {
            let t = px as f32 / n as f32;
            let at = ((a + (b - a) * height(v, t)) * frames).max(0.0) as usize;
            let loud = x.peak(at, (frames / 400.0) as usize + 1).min(1.0) * (fast(t) / most * 1.6).min(1.0).sqrt() * height(volume, t);
            let h = loud * inner.height() / 2.0;
            p.vline(inner.left() + px as f32, inner.center().y - h..=inner.center().y + h, Stroke::new(1.0, INK));
        }
    }
    let at = |q: Pos2| (((q.x - inner.left()) / inner.width()).clamp(0.0, 1.0), ((inner.bottom() - q.y) / inner.height()).clamp(0.0, 1.0));
    let spot = |x: &Point| pos2(inner.left() + x.at * inner.width(), inner.bottom() - x.y * inner.height());
    let near = |v: &[Point], q: Pos2| {
        let far = |i: &usize| spot(&v[*i]).distance(q);
        (0..v.len()).filter(|i| far(i) < 9.0).min_by(|a, b| far(a).total_cmp(&far(b)))
    };
    if c.drag_started() {
        *held = ui.input(|i| i.pointer.press_origin()).and_then(|q| near(v, q)).map(|i| base + i);
    }
    if let Some(i) = held.and_then(|h| h.checked_sub(base)).filter(|i| *i < v.len() && c.dragged())
        && let Some(q) = c.interact_pointer_pos()
    {
        let (t, y) = at(q);
        let lo = if i > 0 { v[i - 1].at } else { 0.0 };
        let hi = v.get(i + 1).map_or(1.0, |x| x.at);
        (v[i].at, v[i].y) = (t.clamp(lo, hi), y);
    }
    if c.double_clicked()
        && v.len() < MAX_POINTS
        && let Some(q) = c.interact_pointer_pos()
        && near(v, q).is_none()
    {
        let (t, y) = at(q);
        let i = v.partition_point(|x| x.at <= t);
        let line = i.checked_sub(1).map_or(Line::Straight, |i| v[i].line);
        v.insert(i, Point { at: t, y, line });
    }
    let id = c.id.with("menu point");
    if c.secondary_clicked() {
        let i = c.interact_pointer_pos().and_then(|q| near(v, q));
        ui.data_mut(|d| d.insert_temp(id, i));
    }
    let n = (r.width() / 2.0) as usize;
    let line = (0..=n).map(|i| {
        let t = i as f32 / n as f32;
        spot(&Point { at: t, y: height(v, t), line: Line::Straight })
    });
    p.add(epaint::Shape::line(line.collect(), Stroke::new(if main { 3.5 } else { 2.5 }, TEXT)));
    for x in v.iter() {
        p.circle(spot(x), 5.0, TEXT, Stroke::new(1.5, INK));
    }
    let what = if main { "Ivory: the hand, forward is up. Dark: what is heard" } else { "How loud" };
    note(&p, r.right_top() + vec2(-14.0, if main { 8.0 } else { 6.0 }), Align2::RIGHT_TOP, what);
    c.clone().on_hover_text("Double-click for a new point, drag it, right-click it for more");
    if c.hover_pos().is_some_and(|q| near(v, q).is_some()) {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    c.context_menu(|ui| match ui.data(|d| d.get_temp::<Option<usize>>(id)).flatten().filter(|i| *i < v.len()) {
        Some(i) => {
            ui.label(RichText::new("The line to the next point").size(11.0).color(DIM));
            for l in Line::ALL {
                if ui.selectable_label(v[i].line == *l, l.label()).clicked() {
                    v[i].line = *l;
                }
            }
            if ui.add_enabled(v.len() > 1, Button::new("Remove the point")).clicked() {
                v.remove(i);
                ui.close();
            }
        }
        None => dim(ui, "Right-click a point"),
    });
    r
}

/// How loud a note is over time, and what the filters let through.
fn shapes(ui: &mut Ui, s: &SuperSampler, filter: usize) {
    let high = face::tall(ui, 150.0);
    let room = ui.available_width();
    let at = face::places(ui, high, &[(room * 0.43).max(160.0), 0.0]);
    face::picture_ends(ui, at[0].bottom());
    let color = face::color(ui);
    let pale = INK.gamma_multiply(0.2);
    let k = &s.knobs.sound;
    let (c, p) = face::plate(ui, at[0], "volume", color);
    let r = at[0];
    let off = (k.attack + k.hold + k.decay).max(0.25) * 1.25;
    let all = off + k.release * 1.4;
    let fall = |x: f32| (-5.0 * x).exp();
    let held = |t: f32| if t < k.attack { t / k.attack } else { k.sustain + (1.0 - k.sustain) * fall((t - k.attack - k.hold).max(0.0) / k.decay.max(1e-3)) };
    let n = r.width().max(2.0) as usize;
    let line: Vec<Pos2> = (0..=n).map(|i| {
        let t = i as f32 / n as f32 * all;
        let v = if t < off { held(t) } else { held(off) * fall((t - off) / k.release.max(1e-3)) };
        pos2(r.left() + i as f32, r.bottom() - 8.0 - v * (r.height() - 48.0))
    }).collect();
    face::fill_to(&p, &line, |_| r.bottom(), pale);
    p.add(epaint::Shape::line(line, Stroke::new(4.0, INK)));
    trim(&p, r);
    note(&p, r.left_top() + vec2(14.0, 8.0), Align2::LEFT_TOP, "Volume of one note");
    note(&p, r.right_top() + vec2(-14.0, 8.0), Align2::RIGHT_TOP, format!("Let go after {}", secs(off)));
    c.on_hover_text("How loud one note is from start to end");

    let (c, p) = face::plate(ui, at[1], "filters", color);
    let r = at[1];
    let f = &s.knobs.filter;
    let one = |i: usize, hz: f32| {
        let x = &f[i];
        if !x.on {
            return 1.0;
        }
        let g = crate::dsp::super_synth::passes(x, k.brightness, x.attack, hz);
        (1.0 - x.mix + x.mix * g) * 10f32.powf(x.level / 20.0)
    };
    let both = f.iter().all(|f| f.on);
    let whole = |hz: f32| {
        let (a, b) = (one(0, hz), one(1, hz));
        if both { k.serial * a * b + (1.0 - k.serial) * (a + b) / 2.0 } else { a * b }
    };
    let n = r.width().max(2.0) as usize;
    let curve = |g: &dyn Fn(f32) -> f32| (0..=n).map(|i| {
        let db = 20.0 * g(20.0 * 1000f32.powf(i as f32 / n as f32)).max(1e-5).log10();
        pos2(r.left() + i as f32, (r.top() + r.height() * (0.42 - db / 65.0)).clamp(r.top() + 6.0, r.bottom() + 6.0))
    }).collect::<Vec<_>>();
    for t in [1.0 / 3.0, 2.0 / 3.0] {
        p.vline(r.left() + r.width() * t, r.y_range(), Stroke::new(1.0, INK.gamma_multiply(0.25)));
    }
    let line = curve(&whole);
    face::fill_to(&p, &line, |_| r.bottom(), pale);
    p.add(epaint::Shape::line(line, Stroke::new(5.0, INK)));
    if f[filter].on {
        p.add(epaint::Shape::line(curve(&|hz| one(filter, hz)), Stroke::new(2.0, TEXT)));
        note(&p, r.right_bottom() - vec2(14.0, 8.0), Align2::RIGHT_BOTTOM, "Ivory: the filter you chose");
    }
    trim(&p, r);
    let any = f.iter().any(|f| f.on);
    note(&p, r.left_top() + vec2(14.0, 8.0), Align2::LEFT_TOP, if any { "What the filters let through" } else { "Both filters are off: everything gets through" });
    c.on_hover_text("Low sounds on the left, high ones on the right, when the filter is at its most open. The lines stand at 200 Hz and 2 kHz");
}

fn tone(ui: &mut Ui, ch: usize, s: &mut SuperSampler, look: &mut Look) {
    shapes(ui, s, look.filter);
    cards(ui, &[1.0, 0.85, 1.15], |ui, i| match i {
        0 => {
            title(ui, "Volume");
            fields(ui, ch, s, &[], "", &["attack", "hold", "decay", "sustain", "release", "velocity", "level", "pan"]);
        }
        1 => {
            title(ui, "Pitch");
            fields(ui, ch, s, &[], "", &["tune", "pitch_start", "pitch_time", "vibrato", "vibrato_rate", "vibrato_delay"]);
        }
        _ => {
            title(ui, "Notes");
            fields(ui, ch, s, &[
                (110.0, &|ui, s| named(ui, "Notes together", |ui| choose(ui, "voicing", &mut s.knobs.sound.voicing, Voicing::ALL, Voicing::label))),
                (100.0, &|ui, s| _ = named(ui, " ", |ui| check(ui, &mut s.knobs.sound.glide_always, "Always slide")).on_hover_text("Also between notes that do not overlap")),
            ], "", &["voices", "length", "drift", "glide", "glide_by_distance", "alternate"]);
        }
    });
    cards(ui, &[1.0], |ui, _| {
        let n = &mut look.filter;
        ui.horizontal_wrapped(|ui| {
            title(ui, "Filter");
            let on = [0, 1].map(|i| s.knobs.filter[i].on);
            ui.scope(|ui| moves::numbers(ui, n, FILTERS, |i| on[i]));
            let f = &mut s.knobs.filter[*n];
            check(ui, &mut f.on, "On");
            ui.push_id(*n, |ui| choose(ui, "kind", &mut f.kind, FilterKind::ALL, FilterKind::label));
            ui.label(RichText::new("Character of both").color(DIM));
            character(ui, "filter character", &mut s.knobs.sound.filter_character);
        });
        ui.push_id(*n, |ui| fields(ui, ch, s, &[], &format!("filter{}.", *n + 1), &["cutoff", "resonance", "drive", "gap", "vowel", "key", "velocity", "mix", "level", "pan"]));
        mix(ui, &[420.0, 180.0], |ui, i| {
            if i == 0 {
                ui.push_id(*n, |ui| fields(ui, ch, s, &[], &format!("filter{}.", *n + 1), &["env", "attack", "decay", "sustain", "release"]));
            } else {
                fields(ui, ch, s, &[], "", &["serial", "brightness"]);
            }
        });
    });
    cards(ui, &[1.35, 0.9, 0.85], |ui, i| match i {
        0 => {
            title(ui, "The old machine").on_hover_text("What the recording runs through first");
            fields(ui, ch, s, &[(104.0, &|ui, s| named(ui, "Character", |ui| character(ui, "sample character", &mut s.knobs.sound.sample_character)))], "", &["rate", "bits", "ring", "ring_hz"]);
        }
        1 => {
            title(ui, "Distortion");
            fields(ui, ch, s, &[(100.0, &|ui, s| named(ui, "Character", |ui| character(ui, "drive character", &mut s.knobs.sound.drive_character)))], "", &["drive_before", "drive"]);
        }
        _ => {
            title(ui, "A note's own sweep");
            fields(ui, ch, s, &[], "", &["sweep_filter", "sweep_round", "sweep_pitch"]);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sounds::Numbered;
    use crate::super_synth::FilterSettings;

    #[test]
    fn everything_is_on_the_screen_with_a_name() {
        let me = include_str!("super_sampler.rs");
        for (list, names, all) in [
            (REC, RecSettings::NAMES, RecSettings::describe()),
            (SLICE, SliceSettings::NAMES, SliceSettings::describe()),
            (GRAIN, GrainSettings::NAMES, GrainSettings::describe()),
            (SCRATCH, ScratchSettings::NAMES, ScratchSettings::describe()),
            (PATH, PathSettings::NAMES, PathSettings::describe()),
            (FILTER, FilterSettings::NAMES, FilterSettings::describe()),
            (WHOLE, SamplerSound::NAMES, SamplerSound::describe()),
        ] {
            let mut a: Vec<_> = list.iter().map(|x| x.0).collect();
            let mut b = names.to_vec();
            (a.sort_unstable(), b.sort_unstable());
            assert_eq!(a, b);
            for k in all.as_object().unwrap().keys() {
                // A knob stands in this file twice, in its list and on a tab. A switch or a choice is changed in place.
                let there = if names.contains(&k.as_str()) { me.matches(&format!("\"{k}\"")).count() >= 2 } else { me.contains(&format!(".{k}")) };
                assert!(there, "{k}");
            }
        }
    }
}
