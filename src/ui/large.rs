//! What the screens of all large plugins have in common: the head with the ready-made sounds, the window they stand
//! in, and the few knobs that the panel of effects shows.

use super::face::{self, Apart, Face, Form, Pick, set_apart};
use super::widgets::*;
use super::*;
use crate::effects::{Large, Ready};
use crate::moves::{From, MAX_LINKS, Moves, Tie};

/// The ready-made sounds of an effect, and the one it came from.
fn ready<T: Large>(ui: &Ui, x: &T, id: Id) -> (Vec<&'static Ready>, Option<usize>) {
    let all: Vec<&Ready> = crate::effects::of(T::KIND).collect();
    let id = id.with("ready");
    let known = ui.data(|d| d.get_temp::<usize>(id)).filter(|i| *i < all.len());
    let now = known.or_else(|| {
        let whole = x.whole();
        all.iter().position(|r| r.effect == whole)
    });
    (all, now)
}
fn load<T: Large + Clone>(ui: &Ui, x: &mut T, id: Id, r: &Ready, i: usize) {
    if let Some(e) = T::of(&r.effect) {
        let mut e = e.clone();
        e.keep(x);
        *x = e;
        ui.data_mut(|d| d.insert_temp(id.with("ready"), i));
    }
}

/// The head of a large effect. Gives what is said about the ready-made sound it came from.
pub fn header<T: Large + Clone + Default + Send + Sync>(ui: &mut Ui, owner: Owner, x: &mut T, id: Id, f: Face) -> &'static str {
    let (all, now) = ready(ui, x, id);
    let picks: Vec<Pick> = all.iter().map(|r| Pick { name: &r.name, group: &r.group, about: &r.about }).collect();
    let on = matches!(owner, Owner::Effect(..)).then(|| ui.data(|d| d.get_temp::<String>(Id::unique("on"))).unwrap_or_default());
    let to = face::head(ui, f, on.as_deref(), id, x, &picks, now, |ui, x| {
        if ui.button("Start again").on_hover_text("As it is when it is new").clicked() {
            *x = T::default();
            ui.data_mut(|d| d.remove_temp::<usize>(id.with("ready")));
            ui.close();
        }
    });
    if let Some(i) = to {
        load(ui, x, id, all[i], i);
    }
    now.map_or("", |i| &all[i].about)
}
/// The switch for the character of all parts, for the right end of the tabs.
pub fn character<T: Large>(ui: &mut Ui, x: &mut T, what: &str) {
    if let Some(c) = face::characters(ui, x.character(), what) {
        x.set_character(c);
    }
}

/// A large effect in the panel of effects: its ready-made sounds, the knobs that matter most, and the way to the rest.
pub fn docked(ui: &mut Ui, owner: Owner, e: &mut Effect) {
    match e {
        Effect::EqFilter(x) => dock(ui, owner, &mut **x, face::EQ, &[("input", "Volume in", dbs), ("level", "Volume out", dbs), ("mix", "Mix", pct)]),
        Effect::Distortion(x) => dock(ui, owner, &mut **x, face::DISTORTION, &[("drive1.drive", "Drive", dbs), ("level", "Volume out", dbs), ("mix", "Mix", pct)]),
        Effect::Movement(x) => dock(ui, owner, &mut **x, face::MOVEMENT, &[("level", "Volume out", dbs), ("mix", "Mix", pct)]),
        Effect::Stereo(x) => dock(ui, owner, &mut **x, face::STEREO, &[("pan", "Place", pan), ("wide.width", "Width", pct), ("level", "Volume", level_db)]),
        Effect::EchoRoom(x) => dock(ui, owner, &mut **x, face::ECHO, &[("dry", "Original", level_db), ("wet", "Echo, room", level_db), ("duck", "Steps back", dbs)]),
        Effect::Loudness(x) => dock(ui, owner, &mut **x, face::LOUDNESS, &[("limit.gain", "Louder", dbs), ("limit.ceiling", "Ceiling", dbs), ("level", "Volume out", dbs), ("mix", "Mix", pct)]),
        Effect::Voice(x) => dock(ui, owner, &mut **x, face::VOICE, &[("tune.amount", "In tune", pct), ("level", "Volume", level_db), ("mix", "Mix", pct)]),
        _ => {}
    }
}
fn dock<T: Large + Clone>(ui: &mut Ui, owner: Owner, x: &mut T, f: Face, knobs: &[(&str, &str, fn(f32) -> String)]) {
    let id = look_id(owner);
    take_link(ui, owner, x.motion());
    tint(ui, f.color);
    ui.vertical(|ui| {
        let (r, c) = ui.allocate_exact_size(vec2(ui.available_width().min(420.0), 44.0), Sense::click());
        let p = ui.painter();
        p.rect_filled(r, ROUND, if c.hovered() { f.color.lerp_to_gamma(TEXT, 0.15) } else { f.color });
        super::icons::icon(p, Rect::from_min_size(r.min + vec2(10.0, 0.0), vec2(24.0, 44.0)), f.mark, 24.0, 22.0, INK);
        p.text(r.left_center() + vec2(46.0, 0.0), Align2::LEFT_CENTER, format!("Open {}", f.name), bold(14.0), INK);
        c.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Open {}", f.name)));
        if c.on_hover_text("Everything it can do, in a window of its own").clicked()
            && let Owner::Effect(insert, slot) = owner
        {
            set_apart(ui.ctx(), Some(Apart::Effect(insert, slot)));
        }
        let (all, now) = ready(ui, x, id);
        ComboBox::from_id_salt("ready").width(170.0).height(400.0).selected_text(now.map_or("Your own sound", |i| &all[i].name)).show_ui(ui, |ui| {
            for (i, r) in all.iter().enumerate() {
                if ui.selectable_label(now == Some(i), &r.name).on_hover_text(&r.about).clicked() {
                    load(ui, x, id, r, i);
                }
            }
        }).response.on_hover_text("Ready-made sounds");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            for (k, label, fmt) in knobs {
                turn(ui, owner, x, k, label, *fmt, true);
            }
            moves::macros(ui, owner, x.motion(), false);
        });
    });
}
/// By its place in the song, so that every place that shows an effect remembers the same.
pub fn look_id(owner: Owner) -> Id {
    Id::unique("look").with(format!("{owner:?}"))
}

impl App {
    /// The large plugin that is open in a window of its own.
    pub fn plugin_window(&mut self, ctx: &Context) {
        // SHIM
        if let Ok(v) = std::env::var("FB_OPEN") && ctx.data(|d| d.get_temp::<bool>(Id::unique("shim"))).is_none() {
            ctx.data_mut(|d| d.insert_temp(Id::unique("shim"), true));
            let n: usize = v.parse().unwrap();
            if n < 10 { self.channel = n; set_apart(ctx, Some(Apart::Instrument)); } else { set_apart(ctx, Some(Apart::Effect(1, n as u32 - 9))); }
        }
        match face::apart(ctx) {
            Some(Apart::Effect(insert, slot)) => {
                let names: Vec<String> = self.project.inserts.iter().enumerate().map(|(i, x)| format!("{i}  {}", x.name)).collect();
                let ins = &mut self.project.inserts[insert];
                let Some(s) = ins.fx.iter_mut().find(|s| s.id == slot && s.effect.kind().large()) else {
                    return set_apart(ctx, None);
                };
                ctx.data_mut(|d| d.insert_temp(Id::unique("on"), ins.name.clone()));
                face::window(ctx, Id::unique("effect window"), |ui| {
                    if !s.on {
                        ui.set_opacity(0.6);
                    }
                    ui.push_id(slot, |ui| mixer::whole(ui, Owner::Effect(insert, slot), &mut s.effect, &names));
                });
            }
            Some(Apart::Instrument) => {
                if !self.project.channels.get(self.channel).is_some_and(|c| c.instrument.is_large()) {
                    return set_apart(ctx, None);
                }
                face::window(ctx, Id::unique("instrument window"), |ui| self.large(ui));
            }
            None => {}
        }
    }
    /// The ready-made sounds of this kind of instrument, for the head of its window.
    pub fn ready_sounds(&self) -> (Vec<&'static crate::presets::Preset>, Option<usize>) {
        let c = &self.project.channels[self.channel];
        let kind = std::mem::discriminant(&c.instrument);
        let all: Vec<_> = crate::presets::all().iter().filter(|p| std::mem::discriminant(&p.instrument) == kind).collect();
        let now = all.iter().position(|p| p.name == c.sound);
        (all, now)
    }
}
pub fn picks(all: &[&'static crate::presets::Preset]) -> Vec<Pick<'static>> {
    all.iter().map(|p| Pick { name: &p.name, group: &p.group, about: &p.about }).collect()
}

/// Adds the link that was asked for with the menu of a knob.
pub fn take_link(ui: &Ui, owner: Owner, m: &mut Moves) {
    if let Some((to, from)) = take_tie(ui.ctx(), owner)
        && m.links.len() < MAX_LINKS
    {
        m.links.push(Tie { from, by: From::Always, to, amount: 0.2 });
    }
}

/// A knob of a large effect by its name. Grey if it does nothing at the moment.
pub fn turn<T: Large>(ui: &mut Ui, owner: Owner, x: &mut T, name: &str, label: &str, fmt: fn(f32) -> String, used: bool) -> Response {
    let start = T::default().knob(name).map_or(0.0, |k| *k.0);
    let linked = x.motion().links.iter().any(|l| l.to == name);
    let Some((v, r)) = x.knob(name) else { return ui.label(name) };
    let k = Knob::new(v, r.lo..=r.hi, start, label).auto(owner, name).fmt(fmt).ties(linked);
    ui.add_enabled(used, if r.log { k.log() } else { k })
}
/// Controls of a large effect side by side: the name, the label and how the value is written. `head` stands before
/// each name.
pub fn turns<T: Large>(ui: &mut Ui, form: Form, owner: Owner, x: &mut T, head: &str, list: &[(&str, &str, fn(f32) -> String)]) {
    face::cells(ui, form, list.len(), |ui, i| {
        let (k, label, f) = list[i];
        turn(ui, owner, x, &format!("{head}{k}"), label, f, true);
    });
}

pub fn level_db(v: f32) -> String {
    if v <= -60.0 { "off".into() } else { dbs(v) }
}
pub fn signed_pct(v: f32) -> String {
    if v.abs() < 0.005 { "0%".into() } else { format!("{:+.0}%", v * 100.0) }
}
// SHIM
pub fn window_button(_: &mut Ui, _: Owner) {}
