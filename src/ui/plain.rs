//! Simple titled groups of knobs, for the plugins whose own screens are still to be drawn. They stand in the same frame
//! as the others, with everything they can do.

use super::moves::{ready_patterns, sketch};
use super::widgets::*;
use super::*;
use crate::moves::Drawn;

pub fn roomy(ui: &Ui) -> bool {
    ui.max_rect().width() > 1000.0
}
/// Groups next to each other if there is room, or below each other.
pub fn flow(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let space = vec2(8.0, 8.0);
    if roomy(ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = space;
            add(ui);
        });
    } else {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = space;
            add(ui);
        });
    }
}
/// A titled group of knobs. Where there is little room its knobs go on to another row.
pub fn section(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    if roomy(ui) {
        {
        // Moves to the next row when it did not fit in this much room the last time.
        let id = ui.scope_id().with(title);
        let last = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or_else(|| {
            ui.ctx().request_discard("size of a section");
            350.0
        });
        if ui.available_size_before_wrap().x < last && ui.cursor().left() > ui.max_rect().left() + 1.0 {
            ui.end_row();
        }
        let r = Frame::new().fill(PANEL).corner_radius(ROUND).inner_margin(8.0).show(ui, |ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(title).font(bold(13.0)));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    add(ui);
                });
            });
        });
        ui.data_mut(|d| d.insert_temp(id, r.response.rect.width()));
        return;
    }
    }
    let wide = ui.available_width();
    Frame::new().fill(PANEL).corner_radius(ROUND).inner_margin(8.0).show(ui, |ui| {
        ui.vertical(|ui| {
            ui.set_width(wide - 16.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(RichText::new(title).font(bold(13.0)));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(1.0, 4.0);
                add(ui);
            });
        });
    });
}
/// A titled group of knobs, which go on to another row where there is little room.
pub fn group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    let wide = ui.available_width();
    Frame::new().fill(PANEL).corner_radius(ROUND).inner_margin(8.0).show(ui, |ui| {
        ui.vertical(|ui| {
            ui.set_width(wide - 16.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(RichText::new(title).font(bold(13.0)));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(1.0, 4.0);
                add(ui);
            });
        });
    });
}
/// A column in a row that wraps. It goes to the next line when it does not fit, which `ui.vertical` would not.
pub fn block<R>(ui: &mut Ui, wide: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(vec2(wide, 20.0), Layout::top_down(Align::Min), add).inner
}
/// A line to draw, with whatever `more` puts beside the button for ready-made ones.
pub fn ready_sketch(ui: &mut Ui, d: &mut Drawn, more: impl FnOnce(&mut Ui)) {
    let wide = ui.max_rect().width().clamp(180.0, 420.0);
    block(ui, wide, |ui| {
        sketch(ui, d, Drawn::default(), 84.0, wide);
        ui.horizontal(|ui| {
            ready_patterns(ui, |x| *d = x.clone());
            more(ui);
        });
    });
}
