//! Piano roll: keys on the left, notes in the middle, and bars below for what each note has for itself.

use super::widgets::*;
use super::*;
use crate::notes::{self, Arp, Tool};
use std::collections::BTreeSet;

const KEYS: f32 = 56.0;
const RULER: f32 = 20.0;
const ROW: f32 = 15.0;
const VEL: f32 = 74.0;

enum Drag {
    Move { orig: Vec<(usize, Note)>, tick: f32, key: i32, sound: u8 },
    Resize { orig: Vec<(usize, Note)>, tick: f32 },
    Select(Pos2),
    Erase,
    Bars,
    Key(u8),
    Seek,
}

/// What the bars under the notes show.
#[derive(Clone, Copy, PartialEq)]
enum Bars {
    Velocity,
    Pan,
    Fine,
    Filter,
    Release,
    Sweep,
    Bend,
}
impl Bars {
    const ALL: [(Bars, &str, &str); 7] = [
        (Bars::Velocity, "Velocity", "How hard each note is struck"),
        (Bars::Pan, "Pan", "Each note further left (down) or right (up)"),
        (Bars::Fine, "Fine tune", "Each note a little higher or lower than its key"),
        (Bars::Filter, "Filter", "Each note darker (down) or thinner (up)"),
        (Bars::Release, "Release", "A shorter or longer fade-out for each note"),
        (Bars::Sweep, "Sweep", "Bass, Synth and Strings, guitar and keys only: each note sweeps up or down. Further from the middle takes longer"),
        (Bars::Bend, "Bend", "Bass, Synth and Strings, guitar and keys only: each note bends up or down by its end"),
    ];
    fn of(self, n: &mut Note) -> (&mut f32, Range) {
        match self {
            Bars::Velocity => (&mut n.vel, Range { lo: 0.0, hi: 1.0, log: false }),
            Bars::Pan => (&mut n.feel.pan, Feel::PAN),
            Bars::Fine => (&mut n.feel.fine, Feel::FINE),
            Bars::Filter => (&mut n.feel.filter, Feel::FILTER),
            Bars::Release => (&mut n.feel.release, Feel::RELEASE),
            Bars::Sweep => (&mut n.feel.sweep, Feel::SWEEP),
            Bars::Bend => (&mut n.feel.bend, Feel::BEND),
        }
    }
    fn height(self, mut n: Note) -> f32 {
        let (v, r) = self.of(&mut n);
        r.height(*v)
    }
    fn plain(self) -> f32 {
        *self.of(&mut Note::new(0, 1, 0, 0.8)).0
    }
    fn text(self, mut n: Note) -> String {
        let v = *self.of(&mut n).0;
        match self {
            Bars::Velocity => pct(v),
            Bars::Pan => pan(v),
            Bars::Fine => format!("{v:+.0} ct"),
            Bars::Filter if v.abs() < 0.005 => "As it is".into(),
            Bars::Filter => format!("{:.0}% {}", v.abs() * 100.0, if v < 0.0 { "darker" } else { "thinner" }),
            Bars::Release => times(v),
            Bars::Bend => format!("{v:+.1} st"),
            Bars::Sweep if v == 0.0 => "No sweep".into(),
            Bars::Sweep => format!("{} over {:.1} steps", if v < 0.0 { "Down" } else { "Up" }, v.abs()),
        }
    }
}

pub struct State {
    view: View,
    bars: Bars,
    drag: Option<Drag>,
    pub selection: BTreeSet<usize>,
    clipboard: Vec<Note>,
    /// The channel and pattern the copied notes were last in.
    copied_from: (usize, usize),
    last_len: u32,
    /// Channel and pattern last shown, to scroll to the notes when they change.
    pub shown: Option<(usize, usize)>,
    pub pending_off: Option<(usize, u8, f64)>,
    /// What one click draws: a chord from the list, or a single note.
    chord: Option<usize>,
    slide: bool,
    root: u8,
    scale: Option<usize>,
    stay: bool,
    ghosts: bool,
    seed: u32,
}
impl Default for State {
    fn default() -> Self {
        State {
            view: View { x: 0.0, y: (127.0 - 76.0) * ROW, zx: 1.0 },
            bars: Bars::Velocity,
            drag: None,
            selection: BTreeSet::new(),
            clipboard: vec![],
            copied_from: (0, 0),
            last_len: STEP,
            shown: None,
            pending_off: None,
            chord: None,
            slide: false,
            root: 0,
            scale: None,
            stay: true,
            ghosts: true,
            seed: 1,
        }
    }
}

impl App {
    /// The row of tools above the notes. Returns a change to make to them.
    fn note_tools(&mut self, ui: &mut Ui) -> Option<Tool> {
        let mut tool = None;
        let snap = self.snap;
        ui.horizontal_wrapped(|ui| {
            let s = &mut self.piano;
            let what = if s.selection.is_empty() { "all notes" } else { "the selected notes" };
            ui.menu_button("Tools", |ui| {
                ui.label(RichText::new(format!("Change {what}")).color(DIM));
                let mut b = |ui: &mut Ui, name: &str, key: &str, t: Tool| {
                    if ui.add(Button::new(name).shortcut_text(key_names(key))).clicked() {
                        tool = Some(t);
                    }
                };
                b(ui, "Quantize to the grid", "Ctrl+Q", Tool::Quantize { grid: snap, strength: 1.0 });
                b(ui, "Quantize halfway", "", Tool::Quantize { grid: snap, strength: 0.5 });
                b(ui, "Join each note to the next", "Ctrl+L", Tool::Legato);
                b(ui, "Reverse", "", Tool::Reverse);
                ui.menu_button("Transpose", |ui| {
                    b(ui, "Up a semitone", "Shift+Up", Tool::Transpose(1));
                    b(ui, "Down a semitone", "Shift+Down", Tool::Transpose(-1));
                    b(ui, "Up an octave", "Ctrl+Up", Tool::Transpose(12));
                    b(ui, "Down an octave", "Ctrl+Down", Tool::Transpose(-12));
                    if let Some(i) = s.scale {
                        b(ui, "Into the scale", "", Tool::Fit { root: s.root, scale: notes::SCALES[i].1 });
                    }
                });
                ui.menu_button("Strum chords", |ui| {
                    for (name, by) in [("Tight", 2), ("Loose", 5), ("Slow", 12)] {
                        b(ui, name, "", Tool::Strum(by));
                    }
                });
                ui.menu_button("Humanize", |ui| {
                    s.seed = s.seed.wrapping_add(1);
                    for (name, time, velocity) in [("Loudness", 0, 0.12), ("A little", 1, 0.08), ("A lot", 4, 0.2)] {
                        b(ui, name, "", Tool::Humanize { time, velocity, seed: s.seed });
                    }
                });
                ui.menu_button("Arpeggiate chords", |ui| {
                    for (name, how) in
                        [("Up", Arp::Up), ("Down", Arp::Down), ("Up and down", Arp::UpDown), ("Random", Arp::Random)]
                    {
                        ui.menu_button(name, |ui| {
                            for (name, octaves) in [("One octave", 1), ("Two octaves", 2), ("Three octaves", 3)] {
                                b(ui, name, "", Tool::Arpeggiate { how, step: snap, octaves, gate: 0.9 });
                            }
                        });
                    }
                });
                b(ui, "Chop at the grid", "", Tool::Chop(snap));
                ui.menu_button("Speed", |ui| {
                    b(ui, "Half as fast", "", Tool::Stretch(2.0));
                    b(ui, "Twice as fast", "", Tool::Stretch(0.5));
                });
                ui.menu_button("Loudness", |ui| {
                    b(ui, "Fade in", "", Tool::Ramp { from: 0.2, to: 1.0 });
                    b(ui, "Fade out", "", Tool::Ramp { from: 1.0, to: 0.2 });
                    b(ui, "All the same", "", Tool::Ramp { from: 0.8, to: 0.8 });
                });
                ui.menu_button("Make each note a chord", |ui| {
                    for (name, c) in notes::CHORDS {
                        b(ui, name, "", Tool::Chord(c));
                    }
                });
            });
            ui.separator();
            let pick = |ui: &mut Ui, id: &str, none: &str, v: &mut Option<usize>, names: Vec<&str>| {
                let now = v.map_or(none, |i| names[i]).to_string();
                ComboBox::from_id_salt(id).width(110.0).height(340.0).selected_text(now).show_ui(ui, |ui| {
                    ui.selectable_value(v, None, none);
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(v, Some(i), *n);
                    }
                });
            };
            ui.label("Draw");
            pick(ui, "chord", "single notes", &mut s.chord, notes::CHORDS.iter().map(|c| c.0).collect());
            toggle(ui, &mut s.slide, "Slide", ACCENT, "Draw slides: they bend the note that is sounding to a new key");
            ui.separator();
            ui.label("Scale");
            if s.scale.is_some() {
                ComboBox::from_id_salt("root").width(44.0).selected_text(note_name(s.root)).show_ui(ui, |ui| {
                    for k in 0..12 {
                        ui.selectable_value(&mut s.root, k, note_name(k));
                    }
                });
            }
            pick(ui, "scale", "none", &mut s.scale, notes::SCALES.iter().map(|c| c.0).collect());
            if s.scale.is_some() {
                toggle(ui, &mut s.stay, "Stay in scale", ACCENT, "Notes you draw or move land on keys of the scale");
            }
            ui.separator();
            toggle(ui, &mut s.ghosts, "Ghosts", ACCENT, "Show the notes of the other channels in grey");
        });
        if !ui.ctx().egui_wants_keyboard_input() {
            let (cmd, shift) = (Modifiers::COMMAND, Modifiers::SHIFT);
            for (m, k, t) in [
                // Cmd+Q quits on a Mac.
                (Modifiers::CTRL, Key::Q, Tool::Quantize { grid: snap, strength: 1.0 }),
                (cmd, Key::L, Tool::Legato),
                (cmd, Key::ArrowUp, Tool::Transpose(12)),
                (cmd, Key::ArrowDown, Tool::Transpose(-12)),
                (shift, Key::ArrowUp, Tool::Transpose(1)),
                (shift, Key::ArrowDown, Tool::Transpose(-1)),
            ] {
                if ui.input_mut(|i| i.consume_key(m, k)) {
                    tool = Some(t);
                }
            }
        }
        tool
    }

    pub fn piano(&mut self, ui: &mut Ui) {
        let tool = self.note_tools(ui);
        let (full, r) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let ch = self.channel;
        if ch >= self.project.channels.len() {
            ui.painter().text(
                full.center(),
                Align2::CENTER_CENTER,
                "Add a channel first",
                FontId::proportional(16.0),
                DIM,
            );
            return;
        }
        let color = col(self.project.channels[ch].color);
        // Only some instruments play the last two kinds of bars.
        let kinds = Bars::ALL.len() - if matches!(self.project.channels[ch].instrument, Instrument::Bass(_) | Instrument::SuperSynth(_) | Instrument::StringsKeys(_)) { 0 } else { 2 };
        if !Bars::ALL[..kinds].iter().any(|b| b.0 == self.piano.bars) {
            self.piano.bars = Bars::Velocity;
        }
        let strip = VEL + 14.0 * (kinds as f32 - 5.0);
        let grid = Rect::from_min_max(full.min + vec2(KEYS, RULER), full.max - vec2(0.0, strip));
        let vel = Rect::from_min_max(pos2(grid.left(), grid.bottom() + 4.0), full.max);
        let plen = self.project.patterns[self.pattern].len();
        let max_x = (plen + self.project.meter.bar()) as f32 - grid.width() / self.piano.view.zx * 0.5;
        if self.piano.shown.replace((ch, self.pattern)) != Some((ch, self.pattern)) {
            let keys = self.project.patterns[self.pattern].notes[ch].iter().map(|n| n.key as f32);
            let (lo, hi) = keys.fold((f32::MAX, f32::MIN), |a, k| (a.0.min(k), a.1.max(k)));
            if lo <= hi {
                self.piano.view.y = (127.5 - (lo + hi) / 2.0) * ROW - grid.height() / 2.0;
            }
        }
        self.piano.view.scroll(ui, &r, grid.left(), max_x, 128.0 * ROW - grid.height(), (0.15, 6.0));
        let (vx, vy, zx) = (self.piano.view.x, self.piano.view.y, self.piano.view.zx);
        let x_of = |t: f32| grid.left() + (t - vx) * zx;
        let y_of = |k: i32| grid.top() + (127 - k) as f32 * ROW - vy;
        let tick_at = |x: f32| vx + (x - grid.left()) / zx;
        let key_at = |y: f32| (127 - ((y - grid.top() + vy) / ROW).floor() as i32).clamp(0, 127);

        // ---- editing ----
        let (pressed, right, down, pos, mods, delete) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.secondary_pressed(),
                i.pointer.any_down(),
                i.pointer.interact_pos(),
                i.modifiers,
                i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
            )
        });
        let snap = if mods.alt { 1 } else { self.snap };
        let q = |t: f32| (t / snap as f32).round() * snap as f32;
        let mut sound: Vec<(bool, u8)> = vec![];
        let sel = &mut self.piano.selection;
        let mut notes = std::mem::take(&mut self.project.patterns[self.pattern].notes[ch]);
        sel.retain(|i| *i < notes.len());
        if let Some(t) = tool
            && !notes.is_empty()
        {
            let some = std::mem::take(sel);
            let now = t.apply(&mut notes, |i| some.is_empty() || some.contains(&i));
            if !some.is_empty() {
                *sel = now.collect();
            }
        }
        let scale = self.piano.scale.map(|i| (self.piano.root, notes::SCALES[i].1));
        let stay = |notes: &mut [Note]| {
            if let Some((root, scale)) = scale.filter(|_| self.piano.stay) {
                notes.copy_from_slice(&Tool::Fit { root, scale }.run(notes));
            }
        };
        let hit = |notes: &[Note], p: Pos2| {
            notes.iter().rposition(|n| {
                let x0 = x_of(n.start as f32);
                let x1 = x_of((n.start + n.len) as f32).max(x0 + 5.0);
                n.key as i32 == key_at(p.y) && (x0..x1).contains(&p.x)
            })
        };
        let mut drag = self.piano.drag.take();
        if let Some(p) = pos.filter(|_| (pressed || right) && r.contains_pointer()) {
            if grid.contains(p) {
                if right {
                    drag = Some(Drag::Erase);
                } else if mods.command {
                    drag = Some(Drag::Select(p));
                } else {
                    let i = hit(&notes, p).unwrap_or_else(|| {
                        let start = ((tick_at(p.x) / snap as f32).floor() * snap as f32).max(0.0) as u32;
                        let mut n = [Note::new(start, self.piano.last_len, key_at(p.y) as u8, 0.8)];
                        n[0].slide = self.piano.slide;
                        stay(&mut n);
                        let base = notes.len();
                        sel.clear();
                        match self.piano.chord {
                            Some(c) => {
                                let mut c = Tool::Chord(notes::CHORDS[c].1).run(&n);
                                stay(&mut c);
                                notes.extend(c);
                                sel.extend(base..notes.len());
                            }
                            None => notes.extend(n),
                        }
                        base
                    });
                    if !sel.contains(&i) {
                        sel.clear();
                    }
                    let orig: Vec<_> = if sel.is_empty() { vec![i] } else { sel.iter().copied().collect() }
                        .into_iter()
                        .map(|i| (i, notes[i]))
                        .collect();
                    let n = notes[i];
                    self.piano.last_len = n.len;
                    let edge = x_of((n.start + n.len) as f32);
                    let narrow = (n.len as f32 * zx * 0.35).min(8.0);
                    if p.x > edge - narrow {
                        drag = Some(Drag::Resize { orig, tick: tick_at(p.x) });
                    } else {
                        sound.push((true, n.key));
                        drag = Some(Drag::Move { orig, tick: tick_at(p.x), key: key_at(p.y), sound: n.key });
                    }
                }
            } else if vel.contains(p) {
                drag = Some(Drag::Bars);
            } else if p.x < grid.left() && p.y > grid.top() && p.y < grid.bottom() {
                let k = key_at(p.y) as u8;
                sound.push((true, k));
                drag = Some(Drag::Key(k));
            } else if p.y < grid.top() && p.x > grid.left() {
                drag = Some(Drag::Seek);
            }
        }
        let mut seek = None;
        if let (Some(d), Some(p)) = (&mut drag, pos) {
            match d {
                Drag::Move { orig, tick, key, sound: s } => {
                    let min_t = orig.iter().map(|o| o.1.start).min().unwrap_or(0) as f32;
                    let max_t = orig.iter().map(|o| o.1.start).max().unwrap_or(0) as f32;
                    // The notes keep their distances, so the last one stops them all at the end.
                    let dt = q(tick_at(p.x) - *tick).min((MAX - 1) as f32 - max_t).max(-min_t) as i64;
                    let (lo, hi) =
                        orig.iter().fold((127, 0), |a, o| (a.0.min(o.1.key as i32), a.1.max(o.1.key as i32)));
                    let dk = (key_at(p.y) - *key).clamp(-lo, 127 - hi);
                    for (i, o) in orig.iter() {
                        notes[*i].start = (o.start as i64 + dt) as u32;
                        notes[*i].key = (o.key as i32 + dk) as u8;
                        if dk != 0 {
                            stay(&mut notes[*i..=*i]);
                        }
                    }
                    let k = notes[orig[0].0].key;
                    let k = if orig.len() == 1 { k } else { *s };
                    if k != *s {
                        sound.extend([(false, *s), (true, k)]);
                        *s = k;
                    }
                }
                Drag::Resize { orig, tick } => {
                    let dt = tick_at(p.x) - *tick;
                    for (i, o) in orig.iter() {
                        let end = q(o.start as f32 + o.len as f32 + dt);
                        notes[*i].len = (end - o.start as f32).max(snap.min(o.len) as f32) as u32;
                        self.piano.last_len = notes[*i].len;
                    }
                }
                Drag::Select(from) => {
                    let b = Rect::from_two_pos(*from, p);
                    *sel = (0..notes.len())
                        .filter(|i| {
                            let n = notes[*i];
                            let y = y_of(n.key as i32);
                            b.intersects(Rect::from_min_max(
                                pos2(x_of(n.start as f32), y),
                                pos2(x_of((n.start + n.len) as f32), y + ROW),
                            ))
                        })
                        .collect();
                }
                Drag::Erase => {
                    if let Some(i) = hit(&notes, p) {
                        notes.remove(i);
                        sel.clear();
                    }
                }
                Drag::Bars => {
                    let bars = self.piano.bars;
                    let low = if bars == Bars::Velocity { 0.02 } else { 0.0 };
                    let mut h = ((vel.bottom() - p.y) / (vel.height() - 6.0)).clamp(low, 1.0);
                    if bars != Bars::Velocity && (h - 0.5).abs() < 0.03 {
                        h = 0.5; // easy to put back in the middle
                    }
                    let reset = ui.input(|i| i.pointer.secondary_down());
                    let t = tick_at(p.x);
                    // Notes at the nearest start within reach; a selection narrows a chord.
                    let near = notes
                        .iter()
                        .map(|n| n.start)
                        .min_by(|a, b| (*a as f32 - t).abs().total_cmp(&(*b as f32 - t).abs()));
                    if let Some(s) = near.filter(|s| (*s as f32 - t).abs() * zx < 14.0) {
                        for (i, n) in notes.iter_mut().enumerate() {
                            if n.start == s && (sel.is_empty() || sel.contains(&i)) {
                                let (v, r) = bars.of(n);
                                *v = if reset { bars.plain() } else { r.real(h) };
                            }
                        }
                    }
                }
                Drag::Key(k) => {
                    let n = key_at(p.y) as u8;
                    if n != *k {
                        sound.extend([(false, *k), (true, n)]);
                        *k = n;
                    }
                }
                Drag::Seek => seek = Some(q(tick_at(p.x)).clamp(0.0, plen as f32 - 1.0)),
            }
        }
        if !down {
            match drag.take() {
                Some(Drag::Move { sound: k, .. } | Drag::Key(k)) => sound.push((false, k)),
                _ => {}
            }
        }
        if drag.is_none() && !ui.ctx().egui_wants_keyboard_input() {
            if delete && !sel.is_empty() {
                let mut i = 0;
                notes.retain(|_| {
                    i += 1;
                    !sel.contains(&(i - 1))
                });
                sel.clear();
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A)) {
                *sel = (0..notes.len()).collect();
            }
            let mut full_up = false;
            // The windowing layer turns Ctrl+C, X and V into these events.
            for e in ui.input(|i| i.events.clone()) {
                match e {
                    Event::Copy | Event::Cut if !sel.is_empty() => {
                        self.piano.clipboard = sel.iter().map(|i| notes[*i]).collect();
                        self.piano.copied_from = (ch, self.pattern);
                        // The clipboard needs some text, or the system sends no paste event later.
                        ui.ctx().copy_text(format!("{} notes", sel.len()));
                        if matches!(e, Event::Cut) {
                            let mut i = 0;
                            notes.retain(|_| {
                                i += 1;
                                !sel.contains(&(i - 1))
                            });
                            sel.clear();
                        }
                    }
                    Event::Paste(_) if !self.piano.clipboard.is_empty() => {
                        // Straight after the copied block, on a bar line. At the same place in another track or pattern.
                        let same = std::mem::replace(&mut self.piano.copied_from, (ch, self.pattern)) == (ch, self.pattern);
                        let bar = self.project.meter.bar();
                        let base = notes.len();
                        match paste(&self.piano.clipboard, same, bar) {
                            Some(new) => {
                                notes.extend(&new);
                                self.piano.clipboard = new;
                            }
                            None => full_up = true,
                        }
                        *sel = (base..notes.len()).collect();
                    }
                    _ => {}
                }
            }
            if full_up {
                self.status = ("There is no room for these notes: a pattern holds 16 bars at most.".into(), true);
            }
        }
        // Notes past the end grow the pattern to the next whole bar once the mouse is up.
        for n in &mut notes {
            n.start = n.start.min(MAX - 1);
        }
        if !down {
            let last = notes.iter().map(|n| n.start + 1).max().unwrap_or(0);
            if last > plen {
                self.project.patterns[self.pattern].steps = self.project.meter.whole(last);
            }
        }

        // ---- drawing ----
        let p = ui.painter_at(full);
        p.rect_filled(full, 0.0, BG);
        let g = ui.painter_at(grid);
        let black = |k: i32| matches!(k % 12, 1 | 3 | 6 | 8 | 10);
        let keys = key_at(grid.bottom())..=key_at(grid.top());
        for k in keys.clone() {
            let row = Rect::from_min_size(pos2(grid.left(), y_of(k)), vec2(grid.width(), ROW));
            let dark = scale.map_or(black(k), |(root, s)| !notes::in_scale(k as u8, root, s));
            let mut c = if dark { Color32::from_rgb(33, 29, 34) } else { Color32::from_rgb(40, 36, 42) };
            if scale.is_some_and(|s| s.0 as i32 == k % 12) {
                c = c.lerp_to_gamma(ACCENT, 0.16);
            }
            g.rect_filled(row, 0.0, c);
            if k % 12 == 0 {
                g.hline(grid.x_range(), row.bottom(), Stroke::new(1.0, LINE_BAR));
            }
        }
        let meter = self.project.meter;
        grid_lines(&g, grid, vx, zx, self.snap, meter);
        let ruler = ui.painter_at(Rect::from_min_max(pos2(grid.left(), full.top()), pos2(full.right(), grid.top())));
        ruler_labels(&ruler, full.top(), vx, zx, grid, meter);
        let end = x_of(self.project.patterns[self.pattern].len() as f32);
        g.rect_filled(Rect::from_min_max(pos2(end, grid.top()), grid.max), 0.0, Color32::from_black_alpha(110));
        let vp = ui.painter_at(vel);
        vp.rect_filled(vel, 0.0, BG);
        if self.piano.bars != Bars::Velocity {
            vp.hline(vel.x_range(), vel.bottom() - (vel.height() - 6.0) / 2.0, Stroke::new(1.0, LINE_BAR));
        }
        if self.piano.ghosts {
            // Drums all sit on one key and say nothing about harmony, so they stay out.
            let others = self.project.patterns[self.pattern].notes.iter().zip(&self.project.channels).enumerate();
            for (_, (v, _)) in others.filter(|(i, (_, c))| *i != ch && !matches!(c.instrument, Instrument::Drum(_))) {
                for n in v {
                    let x = x_of(n.start as f32)..=x_of((n.start + n.len) as f32).max(x_of(n.start as f32) + 3.0);
                    let b = Rect::from_x_y_ranges(x, y_of(n.key as i32) + 3.0..=y_of(n.key as i32) + ROW - 3.0);
                    g.rect_filled(b, 2.0, Color32::from_white_alpha(28));
                }
            }
        }
        // The keys of a drum kit are its pads.
        let pads: HashMap<u8, String> = match self.project.channels.get(ch).map(|c| &c.instrument) {
            Some(Instrument::Drums(d)) => {
                d.pads.iter().enumerate().filter(|(_, p)| p.sounds()).map(|(i, p)| (p.key, p.title(i))).collect()
            }
            _ => HashMap::new(),
        };
        for (i, n) in notes.iter().enumerate() {
            let y = y_of(n.key as i32);
            let x0 = x_of(n.start as f32);
            let b = Rect::from_min_max(
                pos2(x0, y + 1.0),
                pos2(x_of((n.start + n.len) as f32).max(x0 + 4.0) - 1.0, y + ROW - 1.0),
            );
            let chosen = self.piano.selection.contains(&i);
            let fill = if chosen {
                Color32::WHITE.lerp_to_gamma(color, 0.3)
            } else {
                BG.lerp_to_gamma(color, 0.4 + 0.6 * n.vel)
            };
            if n.slide {
                // A wedge, since it bends another note instead of sounding.
                let at = [b.left_bottom(), b.right_top(), b.right_bottom()];
                g.add(Shape::convex_polygon(at.to_vec(), fill, Stroke::new(1.0, Color32::WHITE)));
            } else {
                g.rect_filled(b, 2.0, fill);
            }
            if b.width() > 26.0 && !n.slide {
                g.with_clip_rect(b).text(
                    b.left_center() + vec2(3.0, 0.0),
                    Align2::LEFT_CENTER,
                    pads.get(&n.key).cloned().unwrap_or_else(|| key_name(n.key)),
                    FontId::proportional(10.0),
                    Color32::BLACK,
                );
            }
            let bars = self.piano.bars;
            let level = |h: f32| vel.bottom() - h * (vel.height() - 6.0);
            let top = level(bars.height(*n));
            let from = if bars == Bars::Velocity { vel.bottom() } else { level(0.5) };
            let s = Stroke::new(2.0, if chosen { Color32::WHITE } else { color });
            vp.vline(x0 + 1.0, top.min(from)..=top.max(from), s);
            vp.circle_filled(pos2(x0 + 1.0, top), 3.0, s.color);
        }
        if let Some(q) = pos.filter(|q| vel.contains(*q))
            && let Some(n) = notes.iter().rev().find(|n| (x_of(n.start as f32) - q.x).abs() < 7.0)
        {
            let at = pos2((q.x + 12.0).min(vel.right() - 80.0), vel.top() + 2.0);
            vp.text(at, Align2::LEFT_TOP, self.piano.bars.text(*n), FontId::proportional(11.0), TEXT);
        }
        for (i, (b, name, tip)) in Bars::ALL.into_iter().take(kinds).enumerate() {
            let at = pos2(full.left() + 1.0, vel.top() + i as f32 * 14.0);
            let row = Rect::from_min_size(at, vec2(KEYS - 3.0, 13.0));
            let t = ui.interact(row, r.id.with(("bars", i)), Sense::click()).on_hover_text(tip);
            let on = self.piano.bars == b;
            if t.clicked() {
                self.piano.bars = b;
            }
            p.rect_filled(row, 2.0, if on { ACCENT } else { PANEL });
            let c = if on {
                Color32::BLACK
            } else if t.hovered() {
                TEXT
            } else {
                DIM
            };
            p.text(row.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, name, FontId::proportional(10.5), c);
        }
        if let (Some(Drag::Select(from)), Some(at)) = (&drag, pos) {
            g.rect_stroke(Rect::from_two_pos(*from, at), 0.0, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
        }
        let kp = ui.painter_at(Rect::from_min_max(pos2(full.left(), grid.top()), grid.left_bottom()));
        for k in keys {
            let b = Rect::from_min_size(pos2(full.left(), y_of(k)), vec2(KEYS - 2.0, ROW - 1.0));
            let lit = self.held.values().any(|h| h.1 as i32 == k)
                || matches!(&drag, Some(Drag::Key(d) | Drag::Move { sound: d, .. }) if *d as i32 == k);
            kp.rect_filled(
                b,
                1.0,
                if lit {
                    ACCENT
                } else if black(k) {
                    EDGE
                } else {
                    Color32::from_rgb(212, 208, 202)
                },
            );
            if let Some(name) = pads.get(&(k as u8)) {
                let c = if black(k) && !lit { TEXT } else { Color32::BLACK };
                kp.with_clip_rect(b).text(b.left_center() + vec2(3.0, 0.0), Align2::LEFT_CENTER, name, FontId::proportional(10.0), c);
            } else if k % 12 == 0 {
                kp.text(
                    b.right_center() - vec2(3.0, 0.0),
                    Align2::RIGHT_CENTER,
                    key_name(k as u8),
                    FontId::proportional(10.0),
                    Color32::BLACK,
                );
            }
        }
        if self.playing && !self.song_mode {
            g.vline(x_of(self.shared.pos() as f32), grid.y_range(), Stroke::new(1.5, Color32::WHITE));
        }
        if let Some(h) = pos.filter(|h| grid.contains(*h) && drag.is_none() && r.contains_pointer()) {
            if let Some(i) = hit(&notes, h) {
                let n = notes[i];
                let near = h.x > x_of((n.start + n.len) as f32) - (n.len as f32 * zx * 0.35).min(8.0);
                ui.ctx().set_cursor_icon(if near { CursorIcon::ResizeHorizontal } else { CursorIcon::Grab });
            }
        }

        self.piano.drag = drag;
        self.project.patterns[self.pattern].notes[ch] = notes;
        for (on, k) in sound {
            if on { self.note_on(ch, k, 0.8) } else { self.note_off(ch, k) }
        }
        if let Some(t) = seek
            && !self.song_mode
        {
            self.send(Cmd::Seek(t as f64));
        }
    }
}

/// The longest a pattern can be.
const MAX: u32 = PATTERN_STEPS * STEP;

/// Copied notes at the place where they are pasted: right after themselves, or where they were in another part.
/// None when they don't fit.
fn paste(copied: &[Note], after: bool, bar: u32) -> Option<Vec<Note>> {
    let from = copied.iter().map(|n| n.start).min().unwrap_or(0);
    let end = copied.iter().map(|n| n.start + n.len).max().unwrap_or(0);
    let shift = if after { (end - from / bar * bar).div_ceil(bar) * bar } else { 0 };
    let new: Vec<Note> = copied.iter().map(|n| Note { start: n.start + shift, ..*n }).collect();
    new.iter().all(|n| n.start < MAX).then_some(new)
}

pub fn grid_lines(p: &Painter, r: Rect, vx: f32, zx: f32, snap: u32, meter: Meter) {
    let (beat, bar) = (meter.beat(), meter.bar());
    // Drop to a coarser grid when lines would be closer than a few pixels.
    let unit = [snap, STEP, beat, bar, bar * 4]
        .into_iter()
        .filter(|u| *u >= snap)
        .find(|u| *u as f32 * zx > 5.0)
        .unwrap_or(bar * 8);
    for (u, c) in [(unit, LINE), (beat, LINE_BEAT), (bar, LINE_BAR)] {
        if u < unit {
            continue;
        }
        let mut t = (vx / u as f32).ceil() as u32 * u;
        while r.left() + (t as f32 - vx) * zx < r.right() {
            p.vline(r.left() + (t as f32 - vx) * zx, r.y_range(), Stroke::new(1.0, c));
            t += u;
        }
    }
}

pub fn ruler_labels(p: &Painter, top: f32, vx: f32, zx: f32, r: Rect, meter: Meter) {
    let bar = meter.bar();
    p.rect_filled(p.clip_rect(), 0.0, PANEL);
    let mut every = 1;
    while (bar * every) as f32 * zx < 34.0 {
        every *= 2;
    }
    let mut b = (vx / bar as f32) as u32 / every * every;
    while r.left() + ((b * bar) as f32 - vx) * zx < r.right() {
        let x = r.left() + ((b * bar) as f32 - vx) * zx;
        p.text(pos2(x + 4.0, top + 3.0), Align2::LEFT_TOP, b + 1, FontId::proportional(12.0), DIM);
        p.vline(x, top..=r.top(), Stroke::new(1.0, LINE_BAR));
        b += every;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_notes_keep_their_places() {
        let starts = |v: Option<Vec<Note>>| v.map(|v| v.iter().map(|n| n.start / STEP).collect::<Vec<_>>());
        let notes = [Note::new(2 * STEP, STEP, 60, 0.8), Note::new(9 * STEP, STEP, 64, 0.8)];
        assert_eq!(starts(paste(&notes, true, BAR)), Some(vec![18, 25]));
        assert_eq!(starts(paste(&notes, false, BAR)), Some(vec![2, 9]));
        // In 3/4 a bar is twelve steps long.
        assert_eq!(starts(paste(&notes, true, 12 * STEP)), Some(vec![14, 21]));
        // Notes that don't fit used to end up on top of each other at the end.
        let late = notes.map(|n| Note { start: n.start + 15 * BAR, ..n });
        assert_eq!(starts(paste(&late, true, BAR)), None);
    }
}
