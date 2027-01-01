//! What the screens of all large effects have in common: the ready-made sounds, the character, two versions to
//! compare, and a window of their own.

use super::widgets::*;
use super::*;
use crate::bass::Character;
use crate::effects::Large;
use crate::moves::{From, MAX_LINKS, Moves, Tie};

/// A plugin that has a window of its own.
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Apart {
    /// By insert and slot.
    Effect(usize, u32),
    /// The instrument of the chosen channel.
    #[default]
    Instrument,
}
pub fn apart(ctx: &Context) -> Option<Apart> {
    ctx.data(|d| d.get_temp(Id::unique("apart")))
}
pub fn set_apart(ctx: &Context, to: Option<Apart>) {
    ctx.data_mut(|d| match to {
        Some(v) => _ = d.insert_temp(Id::unique("apart"), v),
        None => _ = d.remove_temp::<Apart>(Id::unique("apart")),
    });
}
/// Another version of an effect, and whether it is the first that waits here.
type Other = (bool, Effect);
/// Forgets the versions to compare, which belong to the song that was open.
pub fn forget(ctx: &Context) {
    set_apart(ctx, None);
    ctx.data_mut(|d| d.remove_by_type::<Other>());
}
/// Opens the effect in a larger window.
pub fn window_button(ui: &mut Ui, owner: Owner) {
    if let Owner::Effect(insert, slot) = owner
        && apart(ui.ctx()) != Some(Apart::Effect(insert, slot))
        && ui.button("Window").on_hover_text("Opens it in a larger window of its own").clicked()
    {
        set_apart(ui.ctx(), Some(Apart::Effect(insert, slot)));
    }
}

/// The ready-made sounds, the character and the two versions to compare. `id` belongs to this one effect.
pub fn header<T: Large>(ui: &mut Ui, x: &mut T, id: Id) {
    ui.horizontal_wrapped(|ui| {
        ui.menu_button("Ready-made", |ui| {
            ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                let mut last = "";
                for r in crate::effects::of(T::KIND) {
                    if r.group != last {
                        last = &r.group;
                        ui.label(RichText::new(last).size(11.0).color(DIM));
                    }
                    if ui.button(&r.name).on_hover_text(&r.about).clicked() {
                        if let Some(e) = T::of(&r.effect) {
                            let mut e = e.clone();
                            e.keep(x);
                            *x = e;
                        }
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button("Start again").on_hover_text("As it is when it is new").clicked() {
                    *x = T::default();
                    ui.close();
                }
            });
        });
        let now = x.character();
        ComboBox::from_id_salt("character").width(84.0).selected_text(now.map_or("Mixed", Character::label)).show_ui(ui, |ui| {
            for c in Character::ALL {
                if ui.selectable_label(now == Some(*c), c.label()).clicked() {
                    x.set_character(*c);
                }
            }
        }).response.on_hover_text("Character: the kind of maths behind the sound. The knobs stay where they are and it stays as loud.\nClean is exact, Warm is round like a valve amplifier, Vintage holds loud parts back like old machines, Aggressive is hard and bright");
        // Two versions to switch between, to hear which is better.
        let (mut second, mut other) = ui.data(|d| d.get_temp::<Other>(id.with("ab"))).unwrap_or_else(|| (false, x.whole()));
        let before = second;
        ui.spacing_mut().item_spacing.x = 2.0;
        for (is, name) in [(false, "A"), (true, "B")] {
            ui.selectable_value(&mut second, is, name).on_hover_text("Two versions to compare. Change one of them and switch between A and B");
        }
        if second != before
            && let Some(o) = T::of(&other).cloned()
        {
            other = std::mem::replace(x, o).whole();
        }
        if ui.button("Copy").on_hover_text("Makes the other version the same as this one").clicked() {
            other = x.whole();
        }
        ui.data_mut(|d| d.insert_temp(id.with("ab"), (second, other)));
    });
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

pub fn level_db(v: f32) -> String {
    if v <= -60.0 { "off".into() } else { dbs(v) }
}
pub fn signed_pct(v: f32) -> String {
    format!("{:+.0}%", v * 100.0)
}
