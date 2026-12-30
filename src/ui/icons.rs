//! Line drawings for buttons and tracks, written like the paths of an SVG file.

use super::widgets::*;
use eframe::egui::*;
use std::collections::HashMap;
use std::sync::Arc;

// Drawn on a square of 16 by 16.
pub const DRAW: &str = "M3 13l1-3.5L11 2.5 13.5 5l-7 7zM9.5 4l2.5 2.5";
pub const PICK: &str = "M4 2v11l3-3 2 4 1.5-.7-2-4H12.5z";
pub const CUT: &str =
    "M4.5 9.5a2 2 0 1 0 0 4a2 2 0 0 0 0-4zM11.5 9.5a2 2 0 1 0 0 4a2 2 0 0 0 0-4zM5.7 10L11 2M10.3 10L5 2";
pub const ERASE: &str = "M6 13l-3.5-3.5 6-6.500 5 5L9 13zM6 13h7.5M5.500 6.700l5 5";
pub const BACK: &str = "M4 3v10M12.5 3.5v9L6 8z";
pub const UNDO: &str = "M6 3L3 6l3 3M3 6h6.5a3.5 3.5 0 0 1 0 7H6";
pub const REDO: &str = "M10 3l3 3-3 3M13 6H6.5a3.5 3.5 0 0 0 0 7H10";
pub const TICK: &str = "M5.5 2.5h5l2.5 11H3zM8 10.5l4.5-7";
pub const MIC: &str = "M8 2a2 2 0 0 0-2 2v4a2 2 0 0 0 4 0v-4a2 2 0 0 0-2-2zM3.5 8a4.5 4.500 0 0 0 9 0M8 12.500v2";
pub const EAR: &str = "M2.500 9v-1a5.500 5.500 0 0 1 11 0v1M2.500 9h2v4h-2zM11.500 9h2v4h-2z";
pub const PLUS: &str = "M8 3.5v9M3.5 8h9";
pub const CURVE_LANE: &str = "M2.5 1v10.5H9M9 9.5h4v4H9z";

/// Turns a path into lines that can be drawn at any size.
fn lines(d: &str) -> Vec<Vec<Pos2>> {
    let (mut out, mut line): (Vec<Vec<Pos2>>, Vec<Pos2>) = (vec![], vec![]);
    let b = d.as_bytes();
    let mut i = 0;
    let number = |i: &mut usize| {
        while b.get(*i).is_some_and(|c| b" ,".contains(c)) {
            *i += 1;
        }
        let from = *i;
        let mut dot = false;
        while let Some(c) = b.get(*i) {
            match c {
                b'-' if *i == from => {}
                b'.' if !dot => dot = true,
                b'0'..=b'9' => {}
                _ => break,
            }
            *i += 1;
        }
        d[from..*i].parse::<f32>().ok()
    };
    let (mut at, mut start, mut bend) = (Pos2::ZERO, Pos2::ZERO, Pos2::ZERO);
    let mut c = b'M';
    while i < b.len() {
        if b[i] == b' ' {
            i += 1;
            continue;
        }
        if b[i].is_ascii_alphabetic() {
            c = b[i];
            i += 1;
            if c == b'z' {
                line.push(start);
                out.push(std::mem::take(&mut line));
                at = start;
                continue;
            }
        }
        let base = if c.is_ascii_lowercase() { at.to_vec2() } else { Vec2::ZERO };
        let mut n = || number(&mut i).unwrap_or(0.0);
        let before = at;
        match c.to_ascii_lowercase() {
            b'm' => {
                if line.len() > 1 {
                    out.push(std::mem::take(&mut line));
                }
                at = pos2(n(), n()) + base;
                (start, line) = (at, vec![at]);
                c = if c == b'm' { b'l' } else { b'L' };
                bend = at;
                continue;
            }
            b'h' => at.x = n() + base.x,
            b'v' => at.y = n() + base.y,
            b'c' | b's' => {
                let first = if c.eq_ignore_ascii_case(&b'c') { pos2(n(), n()) + base } else { at + (at - bend) };
                bend = pos2(n(), n()) + base;
                at = pos2(n(), n()) + base;
                if line.is_empty() {
                    line.push(before);
                }
                for k in 1..10 {
                    let (t, u) = (k as f32 / 10.0, 1.0 - k as f32 / 10.0);
                    let v = before.to_vec2() * (u * u * u)
                        + first.to_vec2() * (3.0 * u * u * t)
                        + bend.to_vec2() * (3.0 * u * t * t)
                        + at.to_vec2() * (t * t * t);
                    line.push(v.to_pos2());
                }
                line.push(at);
                continue;
            }
            b'a' => {
                let (mut r, _, _, large, sweep) = (n(), n(), n(), n() > 0.0, n() > 0.0);
                at = pos2(n(), n()) + base;
                if line.is_empty() {
                    line.push(before);
                }
                let half = (at - before) / 2.0;
                r = r.max(half.length());
                let side = if large == sweep { -1.0 } else { 1.0 };
                let up = half.rot90() * side * ((r * r / half.length_sq().max(1e-6) - 1.0).max(0.0)).sqrt();
                let mid = before + half - up;
                let (a, z) = ((before - mid).angle(), (at - mid).angle());
                let whole = std::f32::consts::TAU;
                let turn = if sweep { (z - a).rem_euclid(whole) } else { (z - a).rem_euclid(whole) - whole };
                line.extend((1..12).map(|k| mid + Vec2::angled(a + turn * k as f32 / 12.0) * r));
                line.push(at);
                bend = at;
                continue;
            }
            _ => at = pos2(n(), n()) + base,
        }
        if line.is_empty() {
            line.push(before);
        }
        line.push(at);
        bend = at;
    }
    if line.len() > 1 {
        out.push(line);
    }
    out
}

type Known = Arc<HashMap<&'static str, Vec<Vec<Pos2>>>>;

/// Draws an icon made for a square of `grid` points in the middle of `r`.
pub fn icon(p: &Painter, r: Rect, d: &'static str, grid: f32, size: f32, color: Color32) {
    let id = Id::unique("icons");
    let mut all = p.ctx().data(|m| m.get_temp::<Known>(id)).unwrap_or_default();
    if !all.contains_key(d) {
        let mut more = (*all).clone();
        more.insert(d, lines(d));
        all = Arc::new(more);
        p.ctx().data_mut(|m| m.insert_temp(id, all.clone()));
    }
    let k = size / grid;
    let from = (r.center() - Vec2::splat(size / 2.0)).round();
    for l in &all[d] {
        p.add(Shape::line(l.iter().map(|q| from + q.to_vec2() * k).collect(), Stroke::new(1.3, color)));
    }
}

/// A square button with an icon for a face.
pub fn button(ui: &mut Ui, d: &'static str, on: bool, size: Vec2, tip: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if on {
        ACCENT
    } else if resp.hovered() {
        HOVER
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(r, 4.0, fill);
    icon(ui.painter(), r, d, 16.0, 16.0, if on { INK } else { TEXT });
    let name = tip.split(['.', '\n']).next().unwrap_or(tip).to_string();
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, on, &name));
    resp.on_hover_text(tip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_stays_inside_its_square() {
        let small = [DRAW, PICK, CUT, ERASE, BACK, PLUS, CURVE_LANE].map(|d| (d, 16.0));
        for (d, grid) in crate::tracks::ICONS.map(|i| (i.1, 24.0)).into_iter().chain(small) {
            let all = lines(d);
            assert!(all.iter().map(Vec::len).sum::<usize>() > 3, "{d}");
            for q in all.iter().flatten() {
                assert!((0.0..=grid).contains(&q.x) && (0.0..=grid).contains(&q.y), "{d}: {q:?}");
            }
        }
    }
}
