//! Look and feel: palette, fonts, and small animated widgets.

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId, Margin, Rect,
    Response, RichText, Sense, Shadow, Stroke, StrokeKind, TextStyle, Ui,
};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(0x0B, 0x0D, 0x10);
pub const SIDEBAR: Color32 = Color32::from_rgb(0x0F, 0x12, 0x16);
pub const CARD: Color32 = Color32::from_rgb(0x15, 0x19, 0x1F);
pub const CARD_HI: Color32 = Color32::from_rgb(0x1C, 0x21, 0x28);
pub const PLATE: Color32 = Color32::from_rgb(0x0E, 0x11, 0x15);
pub const KEY: Color32 = Color32::from_rgb(0x23, 0x28, 0x30);
pub const KEY_HI: Color32 = Color32::from_rgb(0x2E, 0x34, 0x3E);
pub const BORDER: Color32 = Color32::from_rgb(0x25, 0x2B, 0x34);
pub const BORDER_HI: Color32 = Color32::from_rgb(0x38, 0x40, 0x4C);
pub const TEXT: Color32 = Color32::from_rgb(0xE9, 0xED, 0xF2);
pub const SOFT: Color32 = Color32::from_rgb(0xC2, 0xC9, 0xD3);
pub const DIM: Color32 = Color32::from_rgb(0x8D, 0x97, 0xA5);
pub const FAINT: Color32 = Color32::from_rgb(0x5A, 0x63, 0x70);
pub const ACCENT: Color32 = Color32::from_rgb(0x26, 0xC5, 0x95);
pub const ACCENT_HI: Color32 = Color32::from_rgb(0x5A, 0xE4, 0xB8);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x03, 0x1C, 0x14);
pub const WARN: Color32 = Color32::from_rgb(0xFF, 0xB0, 0x20);
pub const DANGER: Color32 = Color32::from_rgb(0xFF, 0x5D, 0x6C);

/// One color per Snap Key pair.
pub const PAIR_COLORS: [Color32; 6] = [
    ACCENT,
    Color32::from_rgb(0x9B, 0x7B, 0xFF),
    Color32::from_rgb(0xFF, 0xA9, 0x3A),
    Color32::from_rgb(0xFF, 0x5F, 0xA2),
    Color32::from_rgb(0x4A, 0xB0, 0xFF),
    Color32::from_rgb(0xB5, 0xE3, 0x4A),
];

/// Segoe Fluent / MDL2 icon code points (Windows system icon font).
pub mod icon {
    pub const SETTINGS: char = '\u{E713}';
    pub const BOLT: char = '\u{E945}';
    pub const LIBRARY: char = '\u{E8F1}';
    pub const VIEW: char = '\u{E7B3}';
    pub const SWITCH: char = '\u{E8AB}';
    pub const GAME: char = '\u{E7FC}';
    pub const COLOR: char = '\u{E790}';
    pub const RECORD: char = '\u{E7C8}';
    pub const CHECK: char = '\u{E73E}';
    pub const CLOSE: char = '\u{E711}';
    pub const DELETE: char = '\u{E74D}';
    pub const REFRESH: char = '\u{E72C}';
    pub const SAVE: char = '\u{E74E}';
    pub const UPLOAD: char = '\u{E898}';
    pub const DOWNLOAD: char = '\u{E896}';
    pub const FOLDER: char = '\u{E838}';
    pub const WARNING: char = '\u{E7BA}';
    pub const PLAY: char = '\u{E768}';
    pub const STOP: char = '\u{E71A}';
    pub const USB: char = '\u{E88E}';
    pub const COPY: char = '\u{E8C8}';
    pub const UNDO: char = '\u{E7A7}';
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn icons() -> FontFamily {
    FontFamily::Name("icons".into())
}

/// Loads Segoe UI (+ semibold), Consolas and the Segoe icon font from Windows,
/// keeping egui's own fonts as fallbacks.
pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::env::var("WINDIR").map(|w| std::path::PathBuf::from(w).join("Fonts")).unwrap_or_else(|_| "C:\\Windows\\Fonts".into());
    let loaded = |fonts: &mut FontDefinitions, name: &str, files: &[&str]| -> bool {
        for f in files {
            if let Ok(b) = std::fs::read(dir.join(f)) {
                fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(b)));
                return true;
            }
        }
        false
    };
    let ui = loaded(&mut fonts, "ui", &["segoeui.ttf"]);
    let sb = loaded(&mut fonts, "ui-sb", &["seguisb.ttf", "segoeuib.ttf"]);
    let mono = loaded(&mut fonts, "mono", &["consola.ttf"]);
    let ic = loaded(&mut fonts, "icons", &["SegoeIcons.ttf", "segmdl2.ttf"]);

    let base = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let with = |first: Option<&str>| {
        let mut v: Vec<String> = first.map(|s| vec![s.to_string()]).unwrap_or_default();
        v.extend(base.iter().cloned());
        v
    };
    let prop = with(ui.then_some("ui"));
    fonts.families.insert(FontFamily::Proportional, prop);
    fonts.families.insert(semibold(), with(if sb { Some("ui-sb") } else if ui { Some("ui") } else { None }));
    fonts.families.insert(icons(), with(ic.then_some("icons")));
    if mono {
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "mono".into());
    }
    ctx.set_fonts(fonts);
}

pub fn style(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Heading, FontId::new(26.0, semibold())),
            (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
            (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
        ]
        .into();
        s.animation_time = 0.16;
        let sp = &mut s.spacing;
        sp.item_spacing = vec2(8.0, 8.0);
        sp.button_padding = vec2(12.0, 6.0);
        sp.interact_size.y = 30.0;
        sp.slider_width = 280.0;
        sp.slider_rail_height = 6.0;
        sp.window_margin = Margin::same(20);
        sp.menu_margin = Margin::same(8);
        sp.combo_width = 200.0;

        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.extreme_bg_color = PLATE;
        v.faint_bg_color = CARD_HI;
        v.window_stroke = Stroke::new(1.0, BORDER_HI);
        v.window_corner_radius = CornerRadius::same(16);
        v.menu_corner_radius = CornerRadius::same(10);
        v.window_shadow = Shadow { offset: [0, 16], blur: 48, spread: 0, color: Color32::from_black_alpha(170) };
        v.popup_shadow = Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(150) };
        v.selection.bg_fill = Color32::from_rgb(0x1D, 0xA7, 0x7E);
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.hyperlink_color = ACCENT;
        v.slider_trailing_fill = true;
        v.window_highlight_topmost = false;
        v.interact_cursor = Some(CursorIcon::PointingHand);
        v.warn_fg_color = WARN;
        v.error_fg_color = DANGER;

        let r = CornerRadius::same(8);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = CARD;
        w.noninteractive.weak_bg_fill = CARD;
        w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        w.noninteractive.fg_stroke = Stroke::new(1.0, SOFT);
        w.noninteractive.corner_radius = r;
        for (st, fill, stroke, fg) in [
            (&mut w.inactive, KEY, Stroke::new(1.0, BORDER), TEXT),
            (&mut w.hovered, KEY_HI, Stroke::new(1.0, BORDER_HI), TEXT),
            (&mut w.active, Color32::from_rgb(0x34, 0x3B, 0x46), Stroke::new(1.0, ACCENT), TEXT),
            (&mut w.open, KEY_HI, Stroke::new(1.0, BORDER_HI), TEXT),
        ] {
            st.bg_fill = fill;
            st.weak_bg_fill = fill;
            st.bg_stroke = stroke;
            st.fg_stroke = Stroke::new(1.5, fg);
            st.corner_radius = r;
            st.expansion = 0.0;
        }
    });
}

// ---------------------------------------------------------------- helpers

pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

pub fn now(ui: &Ui) -> f64 {
    ui.input(|i| i.time)
}

// ---------------------------------------------------------------- containers

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::NONE
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(28.0).family(semibold()).color(TEXT));
    if !subtitle.is_empty() {
        ui.add_space(-4.0);
        ui.label(RichText::new(subtitle).size(14.5).color(DIM));
    }
    ui.add_space(10.0);
}

pub fn card_title(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(16.5).family(semibold()).color(TEXT));
    if !subtitle.is_empty() {
        ui.add_space(-5.0);
        ui.label(RichText::new(subtitle).size(13.0).color(DIM));
    }
    ui.add_space(6.0);
}

pub fn caption(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).size(11.0).family(semibold()).color(FAINT));
}

pub fn hint(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text.into()).size(13.0).color(DIM));
}

// ---------------------------------------------------------------- widgets

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

/// A rounded button with an optional icon and a smooth hover.
pub fn button(ui: &mut Ui, kind: Kind, icon: Option<char>, text: &str) -> Response {
    let font = FontId::new(14.0, semibold());
    let tw = if text.is_empty() { 0.0 } else { ui.painter().layout_no_wrap(text.to_string(), font.clone(), TEXT).size().x };
    let iw = match (icon.is_some(), text.is_empty()) {
        (false, _) => 0.0,
        (true, true) => 16.0,
        (true, false) => 23.0,
    };
    let pad = if text.is_empty() { 9.0 } else { 15.0 };
    let (rect, mut resp) = ui.allocate_exact_size(vec2(tw + iw + pad * 2.0, 34.0), Sense::click());
    if ui.is_enabled() {
        resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    }
    if ui.is_rect_visible(rect) {
        let h = ui.ctx().animate_bool_with_time(resp.id.with("hov"), resp.hovered() && ui.is_enabled(), 0.12);
        let r = if resp.is_pointer_button_down_on() { rect.shrink(1.0) } else { rect };
        let (fill, stroke, fg) = match kind {
            Kind::Primary => (lerp_color(ACCENT, ACCENT_HI, h * 0.55), Stroke::NONE, ON_ACCENT),
            Kind::Secondary => (lerp_color(KEY, KEY_HI, h), Stroke::new(1.0, lerp_color(BORDER, BORDER_HI, h)), TEXT),
            Kind::Ghost => (lerp_color(Color32::TRANSPARENT, KEY, h), Stroke::NONE, lerp_color(DIM, TEXT, h)),
            Kind::Danger => (DANGER.gamma_multiply(0.08 + 0.10 * h), Stroke::new(1.0, DANGER.gamma_multiply(0.4 + 0.3 * h)), DANGER),
        };
        let p = ui.painter();
        if kind == Kind::Primary && h > 0.0 {
            p.rect_filled(r.expand(4.0 * h), 13.0, ACCENT.gamma_multiply(0.13 * h));
        }
        p.rect(r, 9.0, fill, stroke, StrokeKind::Inside);
        let mut x = r.left() + pad;
        if let Some(c) = icon {
            p.text(pos2(x + 8.0, r.center().y + 0.5), Align2::CENTER_CENTER, c, FontId::new(14.0, icons()), fg);
            x += iw;
        }
        if !text.is_empty() {
            p.text(pos2(x, r.center().y), Align2::LEFT_CENTER, text, font, fg);
        }
    }
    resp
}

pub fn button_en(ui: &mut Ui, enabled: bool, kind: Kind, icon: Option<char>, text: &str) -> Response {
    ui.add_enabled_ui(enabled, |ui| button(ui, kind, icon, text)).inner
}

/// iOS-style switch.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    if ui.is_enabled() {
        resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    }
    if ui.is_rect_visible(rect) {
        let t = ease_out(ui.ctx().animate_bool_with_time(resp.id, *on, 0.18));
        let h = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
        let p = ui.painter();
        p.rect(rect, 12.0, lerp_color(lerp_color(KEY, KEY_HI, h), ACCENT, t), Stroke::new(1.0, lerp_color(BORDER_HI, ACCENT, t)), StrokeKind::Inside);
        let x = egui::lerp((rect.left() + 12.0)..=(rect.right() - 12.0), t);
        p.circle_filled(pos2(x, rect.center().y + 1.0), 9.0, Color32::from_black_alpha(60));
        p.circle_filled(pos2(x, rect.center().y), 9.0, lerp_color(SOFT, Color32::WHITE, t));
    }
    resp
}

/// A label on the left and a switch on the right; returns true when flipped.
pub fn toggle_row(ui: &mut Ui, label: &str, sub: &str, on: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(label).color(TEXT));
            if !sub.is_empty() {
                ui.add_space(-6.0);
                ui.label(RichText::new(sub).size(12.5).color(DIM));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            changed = toggle(ui, on).changed();
        });
    });
    changed
}

/// Segmented control with a sliding highlight. Returns true on change.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, id_salt: &str, value: &mut T, options: &[(T, String)]) -> bool {
    let font = FontId::new(13.5, semibold());
    let pad = 14.0;
    let widths: Vec<f32> = options
        .iter()
        .map(|(_, l)| ui.painter().layout_no_wrap(l.clone(), font.clone(), TEXT).size().x + pad * 2.0)
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + 8.0;
    let (rect, _) = ui.allocate_exact_size(vec2(total, 36.0), Sense::hover());
    let id = ui.scope_id().with(id_salt);
    let mut xs = Vec::with_capacity(options.len());
    let mut x = rect.left() + 4.0;
    for w in &widths {
        xs.push(x);
        x += w;
    }
    let sel = options.iter().position(|(v, _)| v == value);
    let p = ui.painter().clone();
    p.rect(rect, 11.0, PLATE, Stroke::new(1.0, BORDER), StrokeKind::Inside);
    if let Some(i) = sel {
        let ax = ui.ctx().animate_value_with_time(id.with("x"), xs[i], 0.22);
        let aw = ui.ctx().animate_value_with_time(id.with("w"), widths[i], 0.22);
        let r = Rect::from_min_size(pos2(ax, rect.top() + 4.0), vec2(aw, rect.height() - 8.0));
        p.rect_filled(r.expand(2.0), 10.0, ACCENT.gamma_multiply(0.12));
        p.rect_filled(r, 8.0, ACCENT);
    }
    let mut changed = false;
    for (i, (v, label)) in options.iter().enumerate() {
        let r = Rect::from_min_size(pos2(xs[i], rect.top() + 4.0), vec2(widths[i], rect.height() - 8.0));
        let mut resp = ui.interact(r, id.with(i), Sense::click());
        if ui.is_enabled() {
            resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        }
        if resp.clicked() && Some(i) != sel {
            *value = *v;
            changed = true;
        }
        let on = Some(i) == sel;
        let h = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
        let c = if on { ON_ACCENT } else { lerp_color(DIM, TEXT, h) };
        p.text(r.center(), Align2::CENTER_CENTER, label, font.clone(), c);
    }
    changed
}

/// Small pill with a colored dot.
pub fn chip(ui: &mut Ui, color: Color32, text: &str) -> Response {
    let font = FontId::new(12.5, semibold());
    let g = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 28.0, 26.0), Sense::hover());
    let p = ui.painter();
    p.rect(rect, 13.0, color.gamma_multiply(0.11), Stroke::new(1.0, color.gamma_multiply(0.32)), StrokeKind::Inside);
    p.circle_filled(pos2(rect.left() + 12.0, rect.center().y), 3.5, color);
    p.galley(pos2(rect.left() + 20.0, rect.center().y - g.size().y / 2.0), g, color);
    resp
}

/// A keycap-like label, e.g. for showing a pair "A ↔ D".
pub fn keycap(ui: &mut Ui, text: &str, tint: Color32) {
    let font = FontId::new(13.5, semibold());
    let g = ui.painter().layout_no_wrap(text.to_string(), font, TEXT);
    let w = (g.size().x + 18.0).max(30.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect.translate(vec2(0.0, 2.0)), 7.0, Color32::from_black_alpha(90));
    p.rect(rect, 7.0, lerp_color(KEY, tint, 0.28), Stroke::new(1.0, tint.gamma_multiply(0.6)), StrokeKind::Inside);
    p.galley(rect.center() - g.size() / 2.0, g, TEXT);
}

/// Indeterminate progress line, used while the keyboard is busy.
pub fn shimmer(ui: &mut Ui, rect: Rect) {
    let t = (now(ui) * 0.9).fract() as f32;
    let p = ui.painter();
    p.rect_filled(rect, 2.0, KEY);
    let w = rect.width() * 0.35;
    let x0 = egui::lerp((rect.left() - w)..=rect.right(), t);
    let seg = Rect::from_min_max(pos2(x0.max(rect.left()), rect.top()), pos2((x0 + w).min(rect.right()), rect.bottom()));
    if seg.width() > 0.0 {
        p.rect_filled(seg, 2.0, ACCENT);
    }
    ui.ctx().request_repaint();
}

pub fn status_dot(ui: &Ui, center: egui::Pos2, color: Color32) {
    let p = ui.painter();
    p.circle_filled(center, 7.0, color.gamma_multiply(0.18));
    p.circle_filled(center, 4.0, color);
}
