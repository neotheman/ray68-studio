//! The animated RAY68 keyboard drawing.

use crate::layout::{self, KEYS};
use crate::ui_kit::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};
use std::collections::BTreeSet;

#[derive(Default)]
pub struct Cap {
    /// Small text at the bottom of the key.
    pub sub: String,
    /// Key face color (opaque).
    pub fill: Option<Color32>,
    pub text: Option<Color32>,
    pub sub_color: Option<Color32>,
    /// 0..1: fills the key from the bottom (live travel).
    pub level: f32,
    pub level_color: Option<Color32>,
}

pub struct KbOut {
    pub clicked: Option<(u8, egui::Modifiers)>,
    pub hovered: Option<u8>,
    /// Face rect per slot (index = slot).
    pub rects: Vec<Option<Rect>>,
    pub pointer: Option<Pos2>,
}

pub fn display_label(label: &str) -> &str {
    match label {
        "Left" => "←",
        "Right" => "→",
        "Up" => "↑",
        "Down" => "↓",
        l => l,
    }
}

pub fn key_label(slot: u8) -> String {
    layout::key_by_slot(slot).map(|k| display_label(k.label).to_string()).unwrap_or_else(|| layout::slot_name(slot))
}

/// Cuts `text` with "…" until it fits `max_w` pixels.
pub fn fit(painter: &Painter, text: &str, font: &FontId, max_w: f32) -> String {
    let width = |t: &str| painter.layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE).size().x;
    if width(text) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    for n in (1..chars.len()).rev() {
        let t: String = chars[..n].iter().collect::<String>() + "…";
        if width(&t) <= max_w {
            return t;
        }
    }
    String::new()
}

pub fn keyboard(
    ui: &mut Ui,
    id_salt: &str,
    marked: &BTreeSet<u8>,
    mark: Color32,
    cap: impl Fn(u8) -> Cap,
    tip: impl Fn(u8) -> String,
) -> KbOut {
    let pad = 14.0;
    let unit = ((ui.available_width() - pad * 2.0) / layout::LAYOUT_WIDTH_U).clamp(34.0, 74.0);
    let size = vec2(unit * layout::LAYOUT_WIDTH_U + pad * 2.0, unit * 5.0 + pad * 2.0);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), size.y), Sense::hover());
    let plate = Rect::from_center_size(row.center(), size);
    let resp = ui.interact(plate, ui.scope_id().with(id_salt), Sense::click());
    let painter = ui.painter().clone();
    let ctx = ui.ctx().clone();
    let id = ui.scope_id().with(id_salt);
    let t_now = now(ui);

    // Case
    painter.rect_filled(plate.translate(vec2(0.0, 6.0)), 18.0, Color32::from_black_alpha(70));
    painter.rect(plate, 18.0, PLATE, Stroke::new(1.0, BORDER), StrokeKind::Inside);

    let o = plate.min + vec2(pad, pad);
    let gap = (unit * 0.09).max(3.0);
    let hover = resp.hover_pos();
    let mut out = KbOut { clicked: None, hovered: None, rects: vec![None; 128], pointer: hover };
    let label_font = FontId::proportional(unit * 0.22);
    let sub_font = FontId::new(unit * 0.2, semibold());

    for k in KEYS.iter() {
        let r = Rect::from_min_size(pos2(o.x + k.x * unit + gap / 2.0, o.y + k.row as f32 * unit + gap / 2.0), vec2(k.w * unit - gap, unit - gap));
        let c = cap(k.slot);
        let hovered = hover.is_some_and(|h| r.contains(h));
        if hovered {
            out.hovered = Some(k.slot);
        }
        let kid = id.with(k.slot);
        let h = ctx.animate_bool_with_time(kid.with("h"), hovered, 0.10);
        let s = ease_out(ctx.animate_bool_with_time(kid.with("s"), marked.contains(&k.slot), 0.16));
        let base = c.fill.unwrap_or(KEY);
        let face = r.translate(vec2(0.0, -1.5 * h));
        out.rects[k.slot as usize] = Some(face);

        // skirt, glow, face
        painter.rect_filled(r.translate(vec2(0.0, 2.5)), 8.0, lerp_color(base, Color32::BLACK, 0.55));
        if s > 0.01 {
            painter.rect_filled(face.expand(4.0 * s), 11.0, mark.gamma_multiply(0.16 * s));
        }
        painter.rect_filled(face, 8.0, lerp_color(base, Color32::WHITE, 0.07 * h));
        if c.level > 0.0 {
            let lv = c.level.clamp(0.0, 1.0);
            let fr = Rect::from_min_max(pos2(face.left(), face.bottom() - face.height() * lv), face.max);
            painter.rect_filled(fr, 8.0, c.level_color.unwrap_or(ACCENT).gamma_multiply(0.85));
        }
        // top highlight
        painter.line_segment(
            [face.left_top() + vec2(6.0, 1.0), face.right_top() + vec2(-6.0, 1.0)],
            Stroke::new(1.0, Color32::from_white_alpha(14)),
        );
        let stroke = if s > 0.01 { Stroke::new(1.0 + 1.5 * s, lerp_color(BORDER_HI, mark, s)) } else { Stroke::new(1.0, Color32::from_white_alpha(10)) };
        painter.rect_stroke(face, 8.0, stroke, StrokeKind::Inside);

        let tc = c.text.unwrap_or(lerp_color(SOFT, TEXT, h));
        let label = fit(&painter, display_label(k.label), &label_font, face.width() - 10.0);
        painter.text(face.left_top() + vec2(6.0, 4.0), Align2::LEFT_TOP, label, label_font.clone(), tc);
        if !c.sub.is_empty() {
            let sub = fit(&painter, &c.sub, &sub_font, face.width() - 8.0);
            painter.text(face.center_bottom() + vec2(0.0, -4.0), Align2::CENTER_BOTTOM, sub, sub_font.clone(), c.sub_color.unwrap_or(tc));
        }

        if resp.clicked() && resp.interact_pointer_pos().is_some_and(|p| r.contains(p)) {
            out.clicked = Some((k.slot, ui.input(|i| i.modifiers)));
            ctx.data_mut(|d| d.insert_temp(id.with("ripple"), (k.slot, t_now)));
        }
    }

    // click ripple
    if let Some((slot, t0)) = ctx.data(|d| d.get_temp::<(u8, f64)>(id.with("ripple"))) {
        let age = (t_now - t0) as f32 / 0.42;
        if age < 1.0 {
            if let Some(r) = out.rects[slot as usize] {
                let e = ease_out(age);
                painter.rect_stroke(r.expand(2.0 + 9.0 * e), 10.0, Stroke::new(2.0 * (1.0 - e), mark.gamma_multiply(1.0 - e)), StrokeKind::Outside);
            }
            ctx.request_repaint();
        }
    }

    if out.hovered.is_some() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if let Some(t) = out.hovered.map(&tip).filter(|t| !t.is_empty()) {
        resp.on_hover_text_at_pointer(t);
    }
    out
}

fn bezier(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, n: usize) -> Vec<Pos2> {
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let v = p0.to_vec2() * (u * u * u) + p1.to_vec2() * (3.0 * u * u * t) + p2.to_vec2() * (3.0 * u * t * t) + p3.to_vec2() * (t * t * t);
            v.to_pos2()
        })
        .collect()
}

/// Draws the link between two paired keys. `progress` 0..1 grows the line in.
pub fn pair_arc(p: &Painter, a: Rect, b: Rect, color: Color32, progress: f32, width: f32, down: bool) {
    let d = b.center() - a.center();
    let horizontal = d.x.abs() >= d.y.abs();
    let (sa, sb, n) = if horizontal {
        if down { (a.center_bottom(), b.center_bottom(), Vec2::new(0.0, 1.0)) } else { (a.center_top(), b.center_top(), Vec2::new(0.0, -1.0)) }
    } else {
        (a.left_center(), b.left_center(), Vec2::new(-1.0, 0.0))
    };
    let len = (sb - sa).length();
    let bulge = (len * 0.30).clamp(18.0, 64.0);
    let c1 = sa + (sb - sa) * 0.08 + n * bulge;
    let c2 = sa + (sb - sa) * 0.92 + n * bulge;
    let pts = bezier(sa, c1, c2, sb, 40);
    let k = ((progress.clamp(0.0, 1.0) * 40.0).ceil() as usize + 1).min(pts.len());
    let pts: Vec<Pos2> = pts[..k].to_vec();
    if pts.len() >= 2 {
        p.add(Shape::line(pts.clone(), Stroke::new(width + 6.0, color.gamma_multiply(0.14))));
        p.add(Shape::line(pts.clone(), Stroke::new(width, color)));
    }
    for (pt, show) in [(sa, true), (sb, progress >= 1.0)] {
        if show {
            p.circle_filled(pt, 5.0, PLATE);
            p.circle_filled(pt, 3.5, color);
        }
    }
    if let Some(&tip) = pts.last() {
        if progress < 1.0 {
            p.circle_filled(tip, 4.0, color);
        }
    }
}

/// Dashed "rubber band" from a picked key to the pointer.
pub fn rubber_band(p: &Painter, from: Pos2, to: Pos2, color: Color32) {
    p.extend(Shape::dashed_line(&[from, to], Stroke::new(2.0, color.gamma_multiply(0.8)), 7.0, 5.0));
    p.circle_filled(to, 4.0, color);
}

pub fn pulse_ring(ui: &Ui, r: Rect, color: Color32) {
    let t = now(ui) as f32;
    let k = (t * 4.0).sin() * 0.5 + 0.5;
    ui.painter().rect_stroke(r.expand(3.0 + 3.0 * k), 11.0, Stroke::new(2.0, color.gamma_multiply(0.45 + 0.55 * k)), StrokeKind::Outside);
    ui.ctx().request_repaint();
}
