//! The desktop UI.

use crate::kbview::{self, key_label, Cap};
use crate::layout::{self, KEYS};
use crate::model::*;
use crate::protocol::{self as p, Macro, MacroEvent};
use crate::ui_kit::*;
use crate::worker::{Rep, Req, Worker};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Id, Margin, Rect, RichText, Sense, Shadow, Stroke, StrokeKind};
use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};

const MACRO_SLOTS: u8 = 16;
const PICTURES: u8 = 5;
const MOUSE_BUTTONS: [(u8, &str); 5] = [(240, "Left"), (241, "Right"), (242, "Middle"), (243, "Back"), (244, "Forward")];

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Snap,
    Performance,
    Live,
    Remap,
    Lighting,
    Settings,
    Library,
    Macros,
}

const NAV: [(Tab, char, &str); 8] = [
    (Tab::Snap, icon::GAME, "Snap Keys"),
    (Tab::Performance, icon::BOLT, "Performance"),
    (Tab::Live, icon::VIEW, "Live view"),
    (Tab::Remap, icon::SWITCH, "Remap & Fn"),
    (Tab::Lighting, icon::COLOR, "Lighting"),
    (Tab::Settings, icon::SETTINGS, "Settings"),
    (Tab::Library, icon::LIBRARY, "Library"),
    (Tab::Macros, icon::RECORD, "Macros"),
];

#[derive(Clone, Copy)]
enum F16 {
    Travel,
    Lift,
    RtPress,
    RtRelease,
    Bottom,
}

fn v16(m: &mut LayerMagnet, f: F16) -> &mut Vec<u16> {
    match f {
        F16::Travel => &mut m.travel,
        F16::Lift => &mut m.lift,
        F16::RtPress => &mut m.rt_press,
        F16::RtRelease => &mut m.rt_release,
        F16::Bottom => &mut m.bottom_dz,
    }
}

struct Recorder {
    last: Instant,
    mods: egui::Modifiers,
    events: Vec<MacroEvent>,
}

struct Toast {
    err: bool,
    text: String,
    born: f64,
}

pub struct App {
    w: Worker,
    info: Option<DevInfo>,
    conn_msg: Option<String>,
    log: Vec<(bool, String)>,
    globals: Option<Globals>,
    g_draft: Option<Globals>,
    dev_layer: Option<LayerData>,
    draft: Option<LayerData>,
    tab: Tab,
    sel: BTreeSet<u8>,
    // animation clock (egui time, seconds)
    t: f64,
    page_born: f64,
    arcs_from: f64,
    toasts: Vec<Toast>,
    toasted: usize,
    last_connect: f64,
    // remap
    remap_fn: bool,
    remap_key: Option<u8>,
    key_filter: String,
    combo: [u8; 3],
    macro_bind: (u8, u8),
    fn_index: u8,
    fn_dev: Option<Vec<u8>>,
    fn_draft: Option<Vec<u8>>,
    // snap
    snap_pick: Option<u8>,
    snap_born: HashMap<(u8, u8), f64>,
    snap_hover: Option<(u8, u8)>,
    confirm_copy: bool,
    // macros
    macro_idx: u8,
    macros: Vec<Option<Macro>>,
    macro_pending: Vec<bool>,
    macro_failed: Vec<bool>,
    macro_draft: Option<Macro>,
    recorder: Option<Recorder>,
    // per-key colors
    pic_idx: u8,
    pic_dev: Vec<Option<Vec<u8>>>,
    pic_draft: Option<Vec<u8>>,
    brush: [u8; 3],
    pic_sel: BTreeSet<u8>,
    // live
    live_on: bool,
    live: Option<Vec<u16>>,
    peak: Vec<u16>,
    // library
    library: Vec<SavedConfig>,
    save_name: String,
    save_note: String,
    layer_names: [String; 4],
    // dialogs
    pending_layer: Option<u8>,
    confirm_reset: bool,
    cal_stage: u8,
}

fn names_path() -> std::path::PathBuf {
    library_dir().parent().map(|p| p.to_path_buf()).unwrap_or_default().join("layers.json")
}

pub fn load_names() -> [String; 4] {
    std::fs::read_to_string(names_path())
        .ok()
        .and_then(|s| serde_json::from_str::<[String; 4]>(&s).ok())
        .unwrap_or_else(|| Default::default())
}

fn key_row(slot: u8) -> u8 {
    layout::key_by_slot(slot).map(|k| k.row).unwrap_or(0)
}

fn unpair(m: &mut LayerMagnet, s: u8) {
    m.mode[s as usize] &= p::mode::RT_FLAG;
    m.snap[s as usize] = 0xFF; // firmware's "no partner"
}

fn fmt_mm(v: f32) -> String {
    let s = format!("{v:.3}");
    if s.ends_with('0') { s[..s.len() - 1].to_string() } else { s }
}

fn rgb_at(buf: &[u8], slot: u8) -> [u8; 3] {
    let i = slot as usize * 3;
    if i + 2 < buf.len() { [buf[i], buf[i + 1], buf[i + 2]] } else { [0; 3] }
}

fn hid_combo(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, code: &mut u8, width: f32) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(if *code == 0 { "(none)".to_string() } else { layout::hid_name(*code) })
        .show_ui(ui, |ui| {
            changed |= ui.selectable_value(code, 0, "(none)").changed();
            for (c, n) in layout::HID_KEYS {
                changed |= ui.selectable_value(code, *c, *n).changed();
            }
        });
    changed
}

fn select_click(sel: &mut BTreeSet<u8>, slot: u8, m: egui::Modifiers) {
    if m.ctrl || m.shift || m.command {
        if !sel.remove(&slot) {
            sel.insert(slot);
        }
    } else if sel.len() == 1 && sel.contains(&slot) {
        sel.clear();
    } else {
        sel.clear();
        sel.insert(slot);
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        install(&cc.egui_ctx);
        style(&cc.egui_ctx);
        let w = Worker::spawn(cc.egui_ctx.clone());
        w.send(Req::Connect);
        App {
            w,
            info: None,
            conn_msg: Some("Looking for your RAY68…".into()),
            log: Vec::new(),
            globals: None,
            g_draft: None,
            dev_layer: None,
            draft: None,
            tab: Tab::Snap,
            sel: BTreeSet::new(),
            t: 0.0,
            page_born: 0.0,
            arcs_from: 0.0,
            toasts: Vec::new(),
            toasted: 0,
            last_connect: 0.0,
            remap_fn: false,
            remap_key: None,
            key_filter: String::new(),
            combo: [0; 3],
            macro_bind: (0, 0),
            fn_index: 0,
            fn_dev: None,
            fn_draft: None,
            snap_pick: None,
            snap_born: HashMap::new(),
            snap_hover: None,
            confirm_copy: false,
            macro_idx: 0,
            macros: vec![None; MACRO_SLOTS as usize],
            macro_pending: vec![false; MACRO_SLOTS as usize],
            macro_failed: vec![false; MACRO_SLOTS as usize],
            macro_draft: None,
            recorder: None,
            pic_idx: 0,
            pic_dev: vec![None; PICTURES as usize],
            pic_draft: None,
            brush: [0x26, 0xC5, 0x95],
            pic_sel: BTreeSet::new(),
            live_on: false,
            live: None,
            peak: vec![0; p::SLOTS],
            library: library_list(),
            save_name: String::new(),
            save_note: String::new(),
            layer_names: load_names(),
            pending_layer: None,
            confirm_reset: false,
            cal_stage: 0,
        }
    }

    fn connected(&self) -> bool {
        self.info.is_some()
    }

    fn busy(&self) -> bool {
        self.w.busy.get()
    }

    fn dirty(&self) -> bool {
        self.draft.is_some() && self.draft != self.dev_layer
    }

    fn layer_name(&self, l: u8) -> String {
        let n = &self.layer_names[l as usize];
        if n.is_empty() { format!("Layer {}", l + 1) } else { n.clone() }
    }

    fn layer_title(&self, l: u8) -> String {
        let n = &self.layer_names[l as usize];
        if n.is_empty() { format!("Layer {}", l + 1) } else { format!("Layer {} · {}", l + 1, n) }
    }

    fn info(&mut self, s: impl Into<String>) {
        self.log.push((false, s.into()));
    }

    fn error(&mut self, s: impl Into<String>) {
        self.log.push((true, s.into()));
    }

    fn set_tab(&mut self, t: Tab) {
        if t == self.tab {
            return;
        }
        if self.live_on && !matches!(t, Tab::Live | Tab::Snap) {
            self.live_on = false;
            self.w.send(Req::Live(false));
        }
        self.tab = t;
        self.page_born = self.t;
        self.arcs_from = self.t + 0.12;
        self.snap_pick = None;
    }

    fn switch_layer(&mut self, l: u8) {
        if self.dirty() {
            self.pending_layer = Some(l);
        } else {
            self.w.send(Req::LoadLayer(l));
        }
    }

    fn apply(&mut self) {
        if let (Some(old), Some(new)) = (self.dev_layer.clone(), self.draft.clone()) {
            self.w.send(Req::WriteLayer { old: Box::new(old), new: Box::new(new) });
        }
    }

    fn toggle_live(&mut self) {
        self.live_on = !self.live_on;
        self.w.send(Req::Live(self.live_on));
        self.peak = vec![0; p::SLOTS];
    }

    fn poll(&mut self) {
        while let Ok(r) = self.w.rx.try_recv() {
            match r {
                Rep::Connected(i) => {
                    self.info(format!("Connected to {} · firmware {}", i.product, i.usb_version));
                    self.info = Some(i);
                    self.conn_msg = None;
                    self.page_born = self.t;
                }
                Rep::Disconnected(e) => {
                    let was = self.info.is_some();
                    self.info = None;
                    self.live_on = false;
                    self.conn_msg = Some(e.clone());
                    if was {
                        self.error(e);
                    }
                }
                Rep::Globals(g) => {
                    self.g_draft = Some(g.clone());
                    self.globals = Some(g);
                }
                Rep::Layer(l) => {
                    if let Some(g) = self.globals.as_mut() {
                        g.active_layer = l.layer;
                    }
                    if self.dev_layer.as_ref().map(|d| d.layer) != Some(l.layer) {
                        self.arcs_from = self.t;
                        self.snap_born.clear();
                    }
                    self.draft = Some((*l).clone());
                    self.dev_layer = Some(*l);
                    self.snap_pick = None;
                }
                Rep::Written(s) => {
                    let bad = s.contains("differs");
                    self.log.push((bad, s));
                }
                Rep::FnMap(i, m) => {
                    if i == self.fn_index {
                        self.fn_draft = Some(m.clone());
                        self.fn_dev = Some(m);
                    }
                }
                Rep::Macro(i, m) => {
                    self.macro_pending[i as usize] = false;
                    self.macro_failed[i as usize] = false;
                    if i == self.macro_idx {
                        self.macro_draft = Some(m.clone());
                    }
                    self.macros[i as usize] = Some(m);
                }
                Rep::Picture(i, rgb) => {
                    if i == self.pic_idx {
                        self.pic_draft = Some(rgb.clone());
                    }
                    self.pic_dev[i as usize] = Some(rgb);
                }
                Rep::Live(v) => {
                    for (pk, x) in self.peak.iter_mut().zip(&v) {
                        *pk = (*pk).max(*x);
                    }
                    self.live = Some(v);
                }
                Rep::Info(s) => self.info(s),
                Rep::Error(s) => self.error(s),
                Rep::Busy(b) => self.w.busy.set(b),
                Rep::LiveStopped => self.live_on = false,
                Rep::MacroFailed(i) => {
                    self.macro_pending[i as usize] = false;
                    self.macro_failed[i as usize] = true;
                }
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.t = ctx.input(|i| i.time);
        self.poll();

        // Plug-and-play: retry every 3 s while disconnected.
        if !self.connected() {
            if !self.busy() && self.t - self.last_connect > 3.0 {
                self.last_connect = self.t;
                self.w.send(Req::Connect);
            }
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        while self.toasted < self.log.len() {
            let (err, text) = self.log[self.toasted].clone();
            self.toasts.push(Toast { err, text, born: self.t });
            self.toasted += 1;
        }

        egui::Panel::left("side")
            .resizable(false)
            .exact_size(240.0)
            .frame(egui::Frame::NONE.fill(SIDEBAR).inner_margin(Margin::same(16)))
            .show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG).inner_margin(Margin { left: 36, right: 36, top: 28, bottom: 0 }))
            .show(ui, |ui| self.page(ui));
        self.save_bar(&ctx);
        self.toasts_ui(&ctx);
        self.dialogs(&ctx);
    }
}

// ---------------------------------------------------------------- chrome

impl App {
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        // Brand
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
            let pnt = ui.painter();
            pnt.rect_filled(r, 10.0, ACCENT);
            pnt.rect_filled(Rect::from_center_size(r.center() + vec2(0.0, 1.5), vec2(18.0, 14.0)), 4.0, lerp_color(ACCENT, Color32::BLACK, 0.45));
            pnt.rect_filled(Rect::from_center_size(r.center() - vec2(0.0, 1.0), vec2(18.0, 13.0)), 4.0, Color32::WHITE);
            ui.vertical(|ui| {
                ui.add_space(1.0);
                ui.label(RichText::new("RAY68 Studio").size(16.5).family(semibold()).color(TEXT));
                ui.add_space(-7.0);
                ui.label(RichText::new("for Akko RAY68").size(12.0).color(FAINT));
            });
        });
        ui.add_space(16.0);
        self.device_card(ui);
        ui.add_space(18.0);
        caption(ui, "Menu");
        ui.add_space(2.0);
        self.nav(ui);
        let layers_h = 4.0 * 40.0 + 30.0;
        let space = ui.available_height() - layers_h;
        if space > 0.0 {
            ui.add_space(space);
        }
        self.layers_list(ui);
    }

    fn device_card(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        egui::Frame::NONE
            .fill(CARD)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(12)
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(14.0, 18.0), Sense::hover());
                    let c = if !self.connected() { DANGER } else if busy { WARN } else { ACCENT };
                    status_dot(ui, r.center(), c);
                    ui.label(RichText::new(self.info.as_ref().map(|i| i.product.clone()).unwrap_or_else(|| "RAY68".into())).family(semibold()).color(TEXT));
                    if busy {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add(egui::Spinner::new().size(14.0).color(ACCENT));
                        });
                    }
                });
                ui.add_space(-4.0);
                let sub = match (&self.info, &self.globals) {
                    (Some(i), Some(g)) => format!("{} Hz · firmware {}", g.polling_hz.unwrap_or(0), i.usb_version),
                    (Some(i), None) => format!("firmware {}", i.usb_version),
                    _ => "Not connected".into(),
                };
                ui.label(RichText::new(sub).size(12.5).color(DIM));
                if busy {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
                    shimmer(ui, r);
                }
            });
    }

    fn nav(&mut self, ui: &mut egui::Ui) {
        let h = 38.0;
        let gap = 3.0;
        let w = ui.available_width();
        let (block, _) = ui.allocate_exact_size(vec2(w, NAV.len() as f32 * (h + gap)), Sense::hover());
        let idx = NAV.iter().position(|n| n.0 == self.tab).unwrap_or(0);
        let y = ui.ctx().animate_value_with_time(Id::unique("nav_pill"), block.top() + idx as f32 * (h + gap), 0.22);
        let painter = ui.painter().clone();
        let pill = Rect::from_min_size(pos2(block.left(), y), vec2(w, h));
        painter.rect_filled(pill, 10.0, CARD_HI);
        painter.rect_filled(Rect::from_min_size(pill.left_top() + vec2(0.0, 9.0), vec2(3.0, h - 18.0)), 2.0, ACCENT);
        let pairs = self.draft.as_ref().map(|d| d.magnet.snap_pairs().len()).unwrap_or(0);
        let enabled = self.connected();
        let mut go = None;
        for (i, (tab, ic, label)) in NAV.iter().enumerate() {
            let r = Rect::from_min_size(pos2(block.left(), block.top() + i as f32 * (h + gap)), vec2(w, h));
            let mut resp = ui.interact(r, Id::unique(("nav", i)), Sense::click());
            if enabled {
                resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            }
            let active = *tab == self.tab;
            let hv = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered() && !active, 0.12);
            if hv > 0.0 {
                painter.rect_filled(r, 10.0, CARD.gamma_multiply(hv));
            }
            let fg = if active { TEXT } else { lerp_color(DIM, TEXT, hv) };
            let fg = if enabled { fg } else { FAINT };
            painter.text(r.left_center() + vec2(22.0, 0.5), Align2::CENTER_CENTER, ic, FontId::new(16.0, icons()), if active && enabled { ACCENT } else { fg });
            painter.text(r.left_center() + vec2(44.0, 0.0), Align2::LEFT_CENTER, *label, FontId::new(14.0, if active { semibold() } else { egui::FontFamily::Proportional }), fg);
            if *tab == Tab::Snap && enabled {
                let (txt, c) = if pairs > 0 { ("ON", ACCENT) } else { ("OFF", FAINT) };
                let br = Rect::from_center_size(r.right_center() - vec2(26.0, 0.0), vec2(36.0, 20.0));
                painter.rect_filled(br, 10.0, c.gamma_multiply(0.16));
                painter.text(br.center(), Align2::CENTER_CENTER, txt, FontId::new(11.0, semibold()), c);
            }
            if *tab == Tab::Macros {
                painter.text(r.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, "view", FontId::new(11.5, egui::FontFamily::Proportional), FAINT);
            }
            if resp.clicked() && enabled {
                go = Some(*tab);
            }
        }
        if let Some(t) = go {
            self.set_tab(t);
        }
    }

    fn layers_list(&mut self, ui: &mut egui::Ui) {
        caption(ui, "Layers on keyboard");
        ui.add_space(2.0);
        let h = 36.0;
        let gap = 4.0;
        let w = ui.available_width();
        let (block, _) = ui.allocate_exact_size(vec2(w, p::LAYERS as f32 * (h + gap)), Sense::hover());
        let active = self.dev_layer.as_ref().map(|d| d.layer);
        let painter = ui.painter().clone();
        if let Some(a) = active {
            let y = ui.ctx().animate_value_with_time(Id::unique("layer_pill"), block.top() + a as f32 * (h + gap), 0.25);
            painter.rect(Rect::from_min_size(pos2(block.left(), y), vec2(w, h)), 10.0, CARD_HI, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        }
        let can = self.connected() && !self.busy();
        let mut go = None;
        for l in 0..p::LAYERS {
            let r = Rect::from_min_size(pos2(block.left(), block.top() + l as f32 * (h + gap)), vec2(w, h));
            let mut resp = ui.interact(r, Id::unique(("layer", l)), Sense::click());
            if can {
                resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            }
            let on = active == Some(l);
            let hv = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered() && !on && can, 0.12);
            if hv > 0.0 {
                painter.rect_filled(r, 10.0, CARD.gamma_multiply(hv));
            }
            let badge = Rect::from_center_size(r.left_center() + vec2(20.0, 0.0), vec2(22.0, 22.0));
            painter.rect_filled(badge, 6.0, if on { ACCENT } else { KEY });
            painter.text(badge.center(), Align2::CENTER_CENTER, format!("{}", l + 1), FontId::new(12.0, semibold()), if on { ON_ACCENT } else { DIM });
            let name = self.layer_name(l);
            let font = FontId::new(13.5, if on { semibold() } else { egui::FontFamily::Proportional });
            let txt = kbview::fit(&painter, &name, &font, w - 70.0);
            painter.text(r.left_center() + vec2(40.0, 0.0), Align2::LEFT_CENTER, txt, font, if on { TEXT } else { lerp_color(DIM, TEXT, hv) });
            if on && self.dirty() {
                painter.circle_filled(r.right_center() - vec2(14.0, 0.0), 4.0, WARN);
            }
            if resp.clicked() && can && !on {
                go = Some(l);
            }
        }
        if let Some(l) = go {
            self.switch_layer(l);
        }
    }

    fn page(&mut self, ui: &mut egui::Ui) {
        let k = ease_out(((self.t - self.page_born) / 0.32) as f32);
        if k < 1.0 {
            ui.ctx().request_repaint();
        }
        if !self.connected() {
            self.disconnected_view(ui);
            return;
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.multiply_opacity(k);
            ui.add_space((1.0 - k) * 18.0);
            if self.draft.is_none() || self.g_draft.is_none() {
                ui.add_space(60.0);
                ui.vertical_centered(|ui| {
                    ui.add(egui::Spinner::new().size(28.0).color(ACCENT));
                    hint(ui, "Reading the keyboard…");
                });
                return;
            }
            match self.tab {
                Tab::Snap => self.tab_snap(ui),
                Tab::Performance => self.tab_performance(ui),
                Tab::Live => self.tab_live(ui),
                Tab::Remap => self.tab_remap(ui),
                Tab::Lighting => self.tab_lighting(ui),
                Tab::Settings => self.tab_settings(ui),
                Tab::Library => self.tab_library(ui),
                Tab::Macros => self.tab_macros(ui),
            }
            ui.add_space(120.0);
        });
    }

    fn disconnected_view(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.22).max(40.0));
            let (r, _) = ui.allocate_exact_size(vec2(120.0, 120.0), Sense::hover());
            let t = self.t as f32;
            let pnt = ui.painter();
            for i in 0..3 {
                let k = ((t * 0.6 + i as f32 / 3.0) % 1.0).clamp(0.0, 1.0);
                pnt.circle_stroke(r.center(), 26.0 + 34.0 * k, Stroke::new(2.0, ACCENT.gamma_multiply(0.5 * (1.0 - k))));
            }
            pnt.circle_filled(r.center(), 30.0, CARD_HI);
            pnt.text(r.center(), Align2::CENTER_CENTER, icon::USB, FontId::new(26.0, icons()), ACCENT);
            ui.ctx().request_repaint_after(Duration::from_millis(33));
            ui.add_space(10.0);
            ui.label(RichText::new("Looking for your RAY68").size(24.0).family(semibold()).color(TEXT));
            ui.add_space(-2.0);
            hint(ui, "Plug it in with the USB cable. It connects on its own.");
            if let Some(m) = &self.conn_msg {
                ui.label(RichText::new(m).size(12.5).color(FAINT));
            }
            ui.add_space(4.0);
            hint(ui, "Close the Akko web driver if it is open in a browser.");
            ui.add_space(12.0);
            if button_en(ui, !self.busy(), Kind::Primary, Some(icon::REFRESH), "Connect now").clicked() {
                self.last_connect = self.t;
                self.w.send(Req::Connect);
            }
        });
    }

    fn change_summary(&self) -> String {
        let (Some(a), Some(b)) = (&self.dev_layer, &self.draft) else { return String::new() };
        let (ma, mb) = (&a.magnet, &b.magnet);
        let mut parts = Vec::new();
        if ma.snap_pairs() != mb.snap_pairs() {
            parts.push("Snap Keys".to_string());
        }
        let keys = KEYS
            .iter()
            .filter(|k| {
                let s = k.slot as usize;
                ma.travel[s] != mb.travel[s]
                    || ma.lift[s] != mb.lift[s]
                    || ma.rt_press[s] != mb.rt_press[s]
                    || ma.rt_release[s] != mb.rt_release[s]
                    || (ma.mode[s] & p::mode::RT_FLAG) != (mb.mode[s] & p::mode::RT_FLAG)
                    || ma.top_dz[s] != mb.top_dz[s]
                    || ma.bottom_dz[s] != mb.bottom_dz[s]
            })
            .count();
        if keys > 0 {
            parts.push(format!("{keys} key{} tuned", if keys == 1 { "" } else { "s" }));
        }
        let remaps = KEYS.iter().filter(|k| action_at(&a.keymap, k.slot) != action_at(&b.keymap, k.slot)).count();
        if remaps > 0 {
            parts.push(format!("{remaps} remap{}", if remaps == 1 { "" } else { "s" }));
        }
        parts.join(" · ")
    }

    fn save_bar(&mut self, ctx: &egui::Context) {
        let dirty = self.connected() && self.dirty();
        let t = ctx.animate_bool_with_time(Id::unique("savebar"), dirty, 0.30);
        if t <= 0.001 {
            return;
        }
        let e = ease_out(t);
        let layer = self.draft.as_ref().map(|d| d.layer).unwrap_or(0);
        let summary = self.change_summary();
        let busy = self.busy();
        let mut apply = false;
        let mut discard = false;
        egui::Area::new(Id::unique("savebar_area"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, vec2(120.0, -24.0 + (1.0 - e) * 110.0))
            .show(ctx, |ui| {
                ui.multiply_opacity(e);
                egui::Frame::NONE
                    .fill(CARD_HI)
                    .stroke(Stroke::new(1.0, BORDER_HI))
                    .corner_radius(16)
                    .inner_margin(Margin { left: 18, right: 10, top: 10, bottom: 10 })
                    .shadow(Shadow { offset: [0, 14], blur: 40, spread: 0, color: Color32::from_black_alpha(170) })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(12.0, 20.0), Sense::hover());
                            status_dot(ui, r.center(), WARN);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(format!("Unsaved changes on {}", self.layer_title(layer))).family(semibold()).color(TEXT));
                                if !summary.is_empty() {
                                    ui.add_space(-7.0);
                                    ui.label(RichText::new(&summary).size(12.5).color(DIM));
                                }
                            });
                            ui.add_space(22.0);
                            if button_en(ui, dirty && !busy, Kind::Ghost, Some(icon::UNDO), "Discard").clicked() {
                                discard = true;
                            }
                            if button_en(ui, dirty && !busy, Kind::Primary, Some(icon::CHECK), "Apply to keyboard").clicked() {
                                apply = true;
                            }
                        });
                    });
            });
        if discard {
            self.draft = self.dev_layer.clone();
            self.snap_pick = None;
        }
        if apply {
            self.apply();
        }
    }

    fn toasts_ui(&mut self, ctx: &egui::Context) {
        let now = self.t;
        let life = |t: &Toast| if t.err { 6.5 } else { 3.6 };
        self.toasts.retain(|t| now - t.born < life(t));
        while self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
        let mut y = 20.0;
        for t in &self.toasts {
            let age = (now - t.born) as f32;
            let a_in = ease_out(age / 0.28);
            let a_out = ((life(t) as f32 - age) / 0.4).clamp(0.0, 1.0);
            let a = a_in.min(a_out);
            let (ic, c) = if t.err { (icon::WARNING, DANGER) } else { (icon::CHECK, ACCENT) };
            let resp = egui::Area::new(Id::unique(("toast", t.born.to_bits())))
                .order(egui::Order::Tooltip)
                .anchor(Align2::RIGHT_TOP, vec2(-20.0 + (1.0 - a_in) * 48.0, y))
                .interactable(false)
                .show(ctx, |ui| {
                    ui.multiply_opacity(a);
                    egui::Frame::NONE
                        .fill(CARD_HI)
                        .stroke(Stroke::new(1.0, BORDER_HI))
                        .corner_radius(12)
                        .inner_margin(Margin { left: 12, right: 16, top: 10, bottom: 10 })
                        .shadow(Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(150) })
                        .show(ui, |ui| {
                            ui.set_max_width(380.0);
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                                ui.painter().circle_filled(r.center(), 13.0, c.gamma_multiply(0.16));
                                ui.painter().text(r.center(), Align2::CENTER_CENTER, ic, FontId::new(13.0, icons()), c);
                                ui.add(egui::Label::new(RichText::new(&t.text).color(TEXT)).wrap());
                            });
                        });
                });
            y += resp.response.rect.height() + 10.0;
        }
        if !self.toasts.is_empty() {
            ctx.request_repaint();
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(l) = self.pending_layer {
            let r = egui::Modal::new(Id::unique("discard")).show(ctx, |ui| {
                ui.set_max_width(420.0);
                card_title(ui, "Unsaved changes", "This layer has changes that are not on the keyboard yet.");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if button(ui, Kind::Primary, Some(icon::CHECK), "Apply, then switch").clicked() {
                        self.apply();
                        self.w.send(Req::LoadLayer(l));
                        self.pending_layer = None;
                    }
                    if button(ui, Kind::Secondary, None, "Discard and switch").clicked() {
                        self.w.send(Req::LoadLayer(l));
                        self.pending_layer = None;
                    }
                    if button(ui, Kind::Ghost, None, "Cancel").clicked() {
                        self.pending_layer = None;
                    }
                });
            });
            if r.should_close() {
                self.pending_layer = None;
            }
        }
        if self.confirm_copy {
            let from = self.dev_layer.as_ref().map(|d| d.layer).unwrap_or(0);
            let pairs = self.dev_layer.as_ref().map(|d| d.magnet.snap_pairs()).unwrap_or_default();
            let list = pairs.iter().map(|&(a, b)| format!("{} ↔ {}", key_label(a), key_label(b))).collect::<Vec<_>>().join(", ");
            let r = egui::Modal::new(Id::unique("copysnap")).show(ctx, |ui| {
                ui.set_max_width(460.0);
                card_title(ui, "Copy Snap pairs to all layers?", "");
                ui.label(format!("The other three layers get exactly these pairs: {list}."));
                hint(ui, "Their other Snap pairs are removed. Actuation, Rapid Trigger and remaps stay as they are. Keys that use DKS, mod-tap or toggle are left alone.");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if button(ui, Kind::Primary, Some(icon::COPY), "Copy to all layers").clicked() {
                        self.w.send(Req::CopySnap { from, pairs: pairs.clone() });
                        self.confirm_copy = false;
                    }
                    if button(ui, Kind::Ghost, None, "Cancel").clicked() {
                        self.confirm_copy = false;
                    }
                });
            });
            if r.should_close() {
                self.confirm_copy = false;
            }
        }
        if self.confirm_reset {
            let r = egui::Modal::new(Id::unique("reset")).show(ctx, |ui| {
                ui.set_max_width(420.0);
                card_title(ui, "Factory reset?", "");
                ui.label("This erases all four layers, macros, lighting and settings on the keyboard.");
                hint(ui, "Save your layers to the Library first if you want them back.");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if button(ui, Kind::Danger, Some(icon::DELETE), "Erase everything").clicked() {
                        self.w.send(Req::FactoryReset);
                        self.w.send(Req::Connect);
                        self.confirm_reset = false;
                    }
                    if button(ui, Kind::Ghost, None, "Cancel").clicked() {
                        self.confirm_reset = false;
                    }
                });
            });
            if r.should_close() {
                self.confirm_reset = false;
            }
        }
    }
}

// ---------------------------------------------------------------- snap keys

impl App {
    fn make_pair(&mut self, a: u8, b: u8) {
        let Some(d) = self.draft.as_mut() else { return };
        let m = &mut d.magnet;
        for k in [a, b] {
            if m.key_mode(k) == p::mode::SNAP {
                let other = m.snap[k as usize];
                if (other as usize) < p::SLOTS && m.snap[other as usize] == k {
                    unpair(m, other);
                }
            }
        }
        for (x, y) in [(a, b), (b, a)] {
            m.mode[x as usize] = (m.mode[x as usize] & p::mode::RT_FLAG) | p::mode::SNAP;
            m.snap[x as usize] = y;
        }
        self.snap_born.insert((a.min(b), a.max(b)), self.t);
    }

    fn remove_pair(&mut self, a: u8, b: u8) {
        if let Some(d) = self.draft.as_mut() {
            unpair(&mut d.magnet, a);
            unpair(&mut d.magnet, b);
        }
    }

    fn tab_snap(&mut self, ui: &mut egui::Ui) {
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.snap_pick = None;
        }
        let t = self.t;
        let Some(d) = self.draft.as_ref() else { return };
        let layer = d.layer;
        let pairs = d.magnet.snap_pairs();
        page_header(
            ui,
            "Snap Keys",
            "SOCD for counter-strafing. When both keys of a pair are held, the keyboard sends only one of them, so you change direction instantly instead of stopping.",
        );
        ui.horizontal(|ui| {
            if pairs.is_empty() {
                chip(ui, FAINT, "SOCD off");
            } else {
                chip(ui, ACCENT, "SOCD on");
            }
            chip(ui, DIM, &format!("{} pair{} on {}", pairs.len(), if pairs.len() == 1 { "" } else { "s" }, self.layer_title(layer)));
        });
        ui.add_space(14.0);

        let pick = self.snap_pick;
        let next_color = PAIR_COLORS[pairs.len() % PAIR_COLORS.len()];
        let hover_pair = self.snap_hover.take();
        let arcs_from = self.arcs_from;
        let born_map = &self.snap_born;
        let mut clicked = None;
        card(ui, |ui| {
            ui.horizontal(|ui| match pick {
                Some(a) => {
                    ui.label(RichText::new(format!("Now click the partner for {}", key_label(a))).family(semibold()).color(next_color));
                    hint(ui, "· Esc to cancel");
                }
                None => hint(ui, "Click two keys to pair them. Each pair gets its own color and link."),
            });
            ui.add_space(6.0);
            let m = &d.magnet;
            let color_of = |s: u8| pairs.iter().position(|&(a, b)| a == s || b == s).map(|i| PAIR_COLORS[i % PAIR_COLORS.len()]);
            let marked: BTreeSet<u8> = pick.into_iter().collect();
            let out = kbview::keyboard(
                ui,
                "snapkb",
                &marked,
                next_color,
                |s| {
                    if let Some(c) = color_of(s) {
                        Cap {
                            sub: format!("↔ {}", key_label(m.snap[s as usize])),
                            fill: Some(lerp_color(KEY, c, 0.30)),
                            sub_color: Some(lerp_color(c, Color32::WHITE, 0.35)),
                            ..Default::default()
                        }
                    } else if m.key_mode(s) == p::mode::SNAP {
                        Cap { sub: "no partner".into(), fill: Some(lerp_color(KEY, WARN, 0.18)), sub_color: Some(WARN), ..Default::default() }
                    } else {
                        Cap::default()
                    }
                },
                |s| match color_of(s) {
                    Some(_) => format!("{} is paired with {}", layout::slot_name(s), layout::slot_name(m.snap[s as usize])),
                    None => String::new(),
                },
            );
            let painter = ui.painter().clone();
            for (i, &(a, b)) in pairs.iter().enumerate() {
                let (Some(ra), Some(rb)) = (out.rects[a as usize], out.rects[b as usize]) else { continue };
                let born = born_map.get(&(a, b)).copied().unwrap_or(arcs_from + i as f64 * 0.09);
                let prog = ease_out(((t - born) / 0.55) as f32);
                if prog < 1.0 {
                    ui.ctx().request_repaint();
                }
                let hot = hover_pair == Some((a, b)) || out.hovered.is_some_and(|h| h == a || h == b);
                let down = key_row(a) == 0 && key_row(b) == 0;
                kbview::pair_arc(&painter, ra, rb, PAIR_COLORS[i % PAIR_COLORS.len()], prog, if hot { 3.5 } else { 2.5 }, down);
            }
            if let Some(a) = pick {
                if let Some(ra) = out.rects[a as usize] {
                    kbview::pulse_ring(ui, ra, next_color);
                    let target = out.hovered.filter(|&h| h != a).and_then(|h| out.rects[h as usize]).map(|r| r.center()).or(out.pointer);
                    if let Some(tg) = target {
                        kbview::rubber_band(&painter, ra.center(), tg, next_color);
                    }
                }
            }
            clicked = out.clicked.map(|c| c.0);
        });
        if let Some(s) = clicked {
            match self.snap_pick {
                None => self.snap_pick = Some(s),
                Some(a) if a == s => self.snap_pick = None,
                Some(a) => {
                    self.make_pair(a, s);
                    self.snap_pick = None;
                }
            }
        }

        ui.add_space(14.0);
        let lone: Vec<u8> = self
            .draft
            .as_ref()
            .map(|d| {
                let paired: BTreeSet<u8> = pairs.iter().flat_map(|&(a, b)| [a, b]).collect();
                KEYS.iter().map(|k| k.slot).filter(|&k| d.magnet.key_mode(k) == p::mode::SNAP && !paired.contains(&k)).collect()
            })
            .unwrap_or_default();
        let dirty = self.dirty();
        let busy = self.busy();
        ui.columns(2, |c| {
            card(&mut c[0], |ui| {
                card_title(ui, "Quick pairs", "Common SOCD pairs in one click.");
                ui.horizontal_wrapped(|ui| {
                    for (a, b, label, sub) in [(9u8, 21u8, "A ↔ D", "strafe"), (14, 15, "W ↔ S", "forward / back"), (77, 89, "← ↔ →", "arrows")] {
                        let exists = pairs.contains(&(a.min(b), a.max(b)));
                        let r = button_en(ui, !exists, Kind::Secondary, None, label).on_hover_text(sub);
                        if r.clicked() {
                            self.make_pair(a, b);
                        }
                    }
                });
                ui.add_space(4.0);
                if button_en(ui, !pairs.is_empty(), Kind::Ghost, Some(icon::DELETE), "Remove all pairs").clicked() {
                    for &(a, b) in &pairs {
                        self.remove_pair(a, b);
                    }
                }
            });
            card(&mut c[1], |ui| {
                card_title(ui, "Pairs on this layer", "");
                if pairs.is_empty() {
                    hint(ui, "No pairs yet. Click two keys above or use a quick pair.");
                }
                let mut remove = None;
                for (i, &(a, b)) in pairs.iter().enumerate() {
                    let col = PAIR_COLORS[i % PAIR_COLORS.len()];
                    let row = ui.horizontal(|ui| {
                        keycap(ui, &key_label(a), col);
                        ui.label(RichText::new("↔").size(17.0).color(col));
                        keycap(ui, &key_label(b), col);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if button(ui, Kind::Ghost, Some(icon::CLOSE), "").on_hover_text("Remove this pair").clicked() {
                                remove = Some((a, b));
                            }
                        });
                    });
                    if row.response.contains_pointer() {
                        self.snap_hover = Some((a, b));
                    }
                }
                for k in &lone {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{} is in Snap mode without a partner", layout::slot_name(*k))).color(WARN));
                        if button(ui, Kind::Ghost, None, "Clear").clicked() {
                            if let Some(d) = self.draft.as_mut() {
                                unpair(&mut d.magnet, *k);
                            }
                        }
                    });
                }
                if let Some((a, b)) = remove {
                    self.remove_pair(a, b);
                }
                ui.add_space(6.0);
                let r = button_en(ui, !pairs.is_empty() && !dirty && !busy, Kind::Secondary, Some(icon::COPY), "Copy pairs to all layers");
                if r.clicked() {
                    self.confirm_copy = true;
                }
                if dirty && !pairs.is_empty() {
                    hint(ui, "Apply your changes first, then copy.");
                }
            });
        });

        ui.add_space(14.0);
        let live_on = self.live_on;
        let mut toggle = false;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    card_title(ui, "Try it", "Hold both keys of a pair. The bars show raw key travel, as the sensors measure it.");
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    let (ic, txt, kind) = if live_on { (icon::STOP, "Stop", Kind::Secondary) } else { (icon::PLAY, "Start", Kind::Primary) };
                    if button(ui, kind, Some(ic), txt).clicked() {
                        toggle = true;
                    }
                });
            });
            let (Some(v), Some(d), true) = (self.live.as_ref(), self.draft.as_ref(), live_on) else {
                if !pairs.is_empty() {
                    hint(ui, "Click Start, then press the keys.");
                }
                return;
            };
            let m = &d.magnet;
            for (i, &(a, b)) in pairs.iter().enumerate() {
                let col = PAIR_COLORS[i % PAIR_COLORS.len()];
                for s in [a, b] {
                    let mm = v[s as usize] as f32 / m.step as f32;
                    travel_bar(ui, &key_label(s), mm, m.mm(m.travel[s as usize]), col);
                }
                ui.add_space(6.0);
            }
            ui.ctx().request_repaint();
        });
        if toggle {
            self.toggle_live();
        }
    }
}

fn travel_bar(ui: &mut egui::Ui, label: &str, mm: f32, act: f32, color: Color32) {
    ui.horizontal(|ui| {
        let down = mm >= act && mm > 0.0;
        keycap(ui, label, if down { color } else { BORDER_HI });
        let w = (ui.available_width() - 90.0).max(60.0);
        let (r, resp) = ui.allocate_exact_size(vec2(w, 12.0), Sense::hover());
        let a = ui.ctx().animate_value_with_time(resp.id, mm, 0.06);
        let pnt = ui.painter();
        pnt.rect_filled(r, 6.0, KEY);
        let f = (a / p::MAX_TRAVEL_MM).clamp(0.0, 1.0);
        if f > 0.0 {
            pnt.rect_filled(Rect::from_min_size(r.min, vec2(r.width() * f, r.height())), 6.0, if down { color } else { DIM });
        }
        let x = r.left() + r.width() * (act / p::MAX_TRAVEL_MM).clamp(0.0, 1.0);
        pnt.line_segment([pos2(x, r.top() - 3.0), pos2(x, r.bottom() + 3.0)], Stroke::new(2.0, TEXT));
        ui.label(RichText::new(format!("{a:.2} mm")).monospace().color(if down { color } else { DIM }));
    });
}

// ---------------------------------------------------------------- performance

const WASD: [u8; 4] = [14, 9, 15, 21];
const GAMING: [u8; 14] = [14, 9, 15, 21, 8, 20, 26, 27, 16, 22, 28, 4, 5, 41];

impl App {
    fn tab_performance(&mut self, ui: &mut egui::Ui) {
        page_header(ui, "Performance", "Actuation point and Rapid Trigger, per key.");
        ui.horizontal_wrapped(|ui| {
            caption(ui, "Select");
            let all: BTreeSet<u8> = KEYS.iter().map(|k| k.slot).collect();
            let gaming: BTreeSet<u8> = GAMING.into_iter().collect();
            let rest: BTreeSet<u8> = all.difference(&gaming).copied().collect();
            for (label, set) in [("All", all), ("WASD", WASD.into_iter().collect()), ("Gaming keys", gaming), ("Everything else", rest), ("None", BTreeSet::new())] {
                if button(ui, Kind::Secondary, None, label).clicked() {
                    self.sel = set;
                }
            }
            hint(ui, "Click a key to select it, Ctrl-click to add more.");
        });
        ui.add_space(10.0);
        let Some(d) = self.draft.as_ref() else { return };
        let m = &d.magnet;
        let mut clicked = None;
        card(ui, |ui| {
            let out = kbview::keyboard(
                ui,
                "perfkb",
                &self.sel,
                Color32::WHITE,
                |s| {
                    let i = s as usize;
                    let act = m.mm(m.travel[i]);
                    let rt = m.rt(s);
                    let t = 1.0 - (act / 2.0).min(1.0);
                    Cap {
                        sub: if rt { format!("{} RT", fmt_mm(act)) } else { fmt_mm(act) },
                        fill: Some(lerp_color(KEY, Color32::from_rgb(0x15, 0x6B, 0x55), t)),
                        sub_color: Some(if rt { ACCENT_HI } else { SOFT }),
                        ..Default::default()
                    }
                },
                |s| {
                    let i = s as usize;
                    let rt = if m.rt(s) { format!(" · RT {} / {} mm", fmt_mm(m.mm(m.rt_press[i])), fmt_mm(m.mm(m.rt_release[i]))) } else { String::new() };
                    format!("{}: actuates at {} mm{rt}", layout::slot_name(s), fmt_mm(m.mm(m.travel[i])))
                },
            );
            clicked = out.clicked;
        });
        if let Some((s, mods)) = clicked {
            select_click(&mut self.sel, s, mods);
        }
        ui.add_space(14.0);
        if self.sel.is_empty() {
            card(ui, |ui| {
                card_title(ui, "Nothing selected", "Select one or more keys above to tune them.");
            });
            return;
        }
        let top_dz = self.info.as_ref().is_some_and(|i| i.top_deadzone);
        let sel: Vec<u8> = self.sel.iter().copied().collect();
        ui.columns(2, |c| {
            card(&mut c[0], |ui| self.key_editor(ui, &sel, top_dz));
            card(&mut c[1], |ui| {
                card_title(ui, "Switch travel", &format!("{} · 0 to {} mm", layout::slot_name(sel[0]), p::MAX_TRAVEL_MM));
                if let Some(d) = self.draft.as_ref() {
                    travel_diagram(ui, &d.magnet, sel[0], top_dz);
                }
            });
        });
    }

    fn key_editor(&mut self, ui: &mut egui::Ui, sel: &[u8], top_dz: bool) {
        let Some(d) = self.draft.as_mut() else { return };
        let m = &mut d.magnet;
        let names: Vec<String> = sel.iter().take(10).map(|&s| layout::slot_name(s)).collect();
        card_title(
            ui,
            &format!("{} key{}", sel.len(), if sel.len() == 1 { "" } else { "s" }),
            &format!("{}{}", names.join(", "), if sel.len() > 10 { " …" } else { "" }),
        );

        let advanced: Vec<u8> = sel.iter().copied().filter(|&s| !matches!(m.key_mode(s), p::mode::NORMAL | p::mode::SNAP)).collect();
        if !advanced.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} use{} {} from the Akko driver.",
                        advanced.iter().map(|&s| layout::slot_name(s)).collect::<Vec<_>>().join(", "),
                        if advanced.len() == 1 { "s" } else { "" },
                        p::mode::name(m.mode[advanced[0] as usize])
                    ))
                    .color(WARN),
                );
                if button(ui, Kind::Ghost, None, "Make normal").clicked() {
                    for &s in &advanced {
                        m.mode[s as usize] &= p::mode::RT_FLAG;
                    }
                }
            });
        }

        let rt_vals: Vec<bool> = sel.iter().map(|&s| m.rt(s)).collect();
        let mut rt = rt_vals[0];
        let mixed = rt_vals.iter().any(|&v| v != rt_vals[0]);
        if toggle_row(ui, "Rapid Trigger", if mixed { "Mixed across the selected keys" } else { "Re-triggers as soon as the key changes direction" }, &mut rt) {
            for &s in sel {
                m.set_rt(s, rt);
            }
        }
        ui.add_space(4.0);
        let any_rt = sel.iter().any(|&s| m.rt(s));
        mm_field(ui, "Actuation point", m, sel, F16::Travel, 0.005, p::MAX_TRAVEL_MM, true);
        mm_field(ui, "Release point", m, sel, F16::Lift, 0.005, p::MAX_TRAVEL_MM, !any_rt);
        mm_field(ui, "RT press", m, sel, F16::RtPress, 0.005, p::MAX_RT_MM, any_rt);
        mm_field(ui, "RT release", m, sel, F16::RtRelease, 0.005, p::MAX_RT_MM, any_rt);
        if top_dz {
            let step = m.step as f32;
            let vals: Vec<u8> = sel.iter().map(|&s| m.top_dz[s as usize]).collect();
            let mut mm = vals[0] as f32 / step;
            ui.horizontal(|ui| {
                field_label(ui, "Top dead zone");
                let max = (255.0 / step).min(p::MAX_DEADZONE_MM);
                let r = ui.add(egui::Slider::new(&mut mm, 0.0..=max).step_by(1.0 / step as f64).fixed_decimals(3).suffix(" mm"));
                if vals.iter().any(|&v| v != vals[0]) {
                    chip(ui, WARN, "mixed");
                }
                if r.changed() {
                    let raw = (mm * step).round().clamp(0.0, 255.0) as u8;
                    for &s in sel {
                        m.top_dz[s as usize] = raw;
                    }
                }
            });
        }
        mm_field(ui, "Bottom dead zone", m, sel, F16::Bottom, 0.0, p::MAX_DEADZONE_MM, true);

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if button(ui, Kind::Secondary, None, "Release = actuation").on_hover_text("Set the release point equal to the actuation point").clicked() {
                for &s in sel {
                    m.lift[s as usize] = m.travel[s as usize];
                }
            }
            if sel.len() > 1 && button(ui, Kind::Secondary, Some(icon::COPY), "Copy first key to all").clicked() {
                let f = sel[0] as usize;
                for &s in &sel[1..] {
                    let s = s as usize;
                    m.travel[s] = m.travel[f];
                    m.lift[s] = m.lift[f];
                    m.rt_press[s] = m.rt_press[f];
                    m.rt_release[s] = m.rt_release[f];
                    m.top_dz[s] = m.top_dz[f];
                    m.bottom_dz[s] = m.bottom_dz[f];
                    m.mode[s] = (m.mode[s] & 0x7F) | (m.mode[f] & p::mode::RT_FLAG);
                }
            }
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn mm_field(ui: &mut egui::Ui, label: &str, m: &mut LayerMagnet, sel: &[u8], f: F16, min: f32, max: f32, enabled: bool) {
    let step = m.step as f32;
    let vals: Vec<u16> = sel.iter().map(|&s| v16(m, f)[s as usize]).collect();
    let mut mm = vals[0] as f32 / step;
    ui.add_enabled_ui(enabled, |ui| {
        ui.horizontal(|ui| {
            field_label(ui, label);
            let r = ui.add(egui::Slider::new(&mut mm, min..=max).step_by(1.0 / step as f64).fixed_decimals(3).suffix(" mm"));
            if vals.iter().any(|&v| v != vals[0]) {
                chip(ui, WARN, "mixed");
            }
            if r.changed() {
                let raw = (mm * step).round().max(0.0) as u16;
                for &s in sel {
                    v16(m, f)[s as usize] = raw;
                }
            }
        });
    });
}

fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.allocate_ui_with_layout(vec2(124.0, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(124.0);
        ui.label(RichText::new(text).color(SOFT));
    });
}

/// A vertical switch-travel picture with the actuation and release points.
fn travel_diagram(ui: &mut egui::Ui, m: &LayerMagnet, s: u8, top_dz: bool) {
    let i = s as usize;
    let max = p::MAX_TRAVEL_MM;
    let id = ui.scope_id().with("travel");
    let ctx = ui.ctx().clone();
    let anim = |name: &str, v: f32| ctx.animate_value_with_time(id.with(name), v, 0.28);
    let act = anim("act", m.mm(m.travel[i]));
    let rel = anim("rel", m.mm(m.lift[i]));
    let bot = anim("bot", m.mm(m.bottom_dz[i]));
    let top = anim("top", if top_dz { m.top_dz[i] as f32 / m.step as f32 } else { 0.0 });
    let rt = m.rt(s);
    let h = 250.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let col = Rect::from_min_size(rect.min + vec2(44.0, 8.0), vec2(46.0, h - 16.0));
    let y = |mm: f32| col.top() + (mm / max).clamp(0.0, 1.0) * col.height();
    let pnt = ui.painter();
    // scale
    for mm in 0..=3 {
        let yy = y(mm as f32);
        pnt.text(pos2(col.left() - 12.0, yy), Align2::RIGHT_CENTER, format!("{mm}"), FontId::proportional(11.0), FAINT);
        pnt.line_segment([pos2(col.left() - 6.0, yy), pos2(col.left() - 2.0, yy)], Stroke::new(1.0, FAINT));
    }
    pnt.rect_filled(col, 10.0, KEY);
    if top > 0.0 {
        pnt.rect_filled(Rect::from_min_max(col.min, pos2(col.right(), y(top))), 10.0, DANGER.gamma_multiply(0.16));
    }
    if bot > 0.0 {
        pnt.rect_filled(Rect::from_min_max(pos2(col.left(), y(max - bot)), col.max), 10.0, DANGER.gamma_multiply(0.16));
    }
    // pressed-down part up to actuation
    pnt.rect_filled(Rect::from_min_max(col.min, pos2(col.right(), y(act))), 10.0, ACCENT.gamma_multiply(0.22));
    let label_x = col.right() + 18.0;
    let ay = y(act);
    pnt.line_segment([pos2(col.left() - 4.0, ay), pos2(col.right() + 10.0, ay)], Stroke::new(2.5, ACCENT));
    pnt.circle_filled(pos2(col.right() + 10.0, ay), 4.0, ACCENT);
    pnt.text(pos2(label_x, ay - 9.0), Align2::LEFT_CENTER, format!("Actuation  {} mm", fmt_mm(act)), FontId::new(13.5, semibold()), ACCENT);
    if rt {
        let txt = format!("Rapid Trigger  ↓ {}  ↑ {} mm", fmt_mm(m.mm(m.rt_press[i])), fmt_mm(m.mm(m.rt_release[i])));
        pnt.text(pos2(label_x, ay + 10.0), Align2::LEFT_CENTER, txt, FontId::new(12.5, egui::FontFamily::Proportional), ACCENT_HI);
    } else {
        let ry = y(rel);
        pnt.extend(egui::Shape::dashed_line(&[pos2(col.left() - 4.0, ry), pos2(col.right() + 10.0, ry)], Stroke::new(1.5, SOFT), 5.0, 4.0));
        pnt.text(pos2(label_x, ry + 10.0), Align2::LEFT_CENTER, format!("Release  {} mm", fmt_mm(rel)), FontId::new(12.5, egui::FontFamily::Proportional), SOFT);
    }
    if top > 0.0 {
        pnt.text(pos2(label_x, y(top * 0.5).min(ay - 26.0)), Align2::LEFT_CENTER, format!("Top dead zone {} mm", fmt_mm(top)), FontId::proportional(11.5), DIM);
    }
    if bot > 0.0 {
        pnt.text(pos2(label_x, y(max - bot * 0.5)), Align2::LEFT_CENTER, format!("Bottom dead zone {} mm", fmt_mm(bot)), FontId::proportional(11.5), DIM);
    }
}

// ---------------------------------------------------------------- live view

impl App {
    fn tab_live(&mut self, ui: &mut egui::Ui) {
        page_header(ui, "Live view", "See how far each key travels and where it actuates, in real time.");
        let mut toggle = false;
        ui.horizontal(|ui| {
            let (ic, txt, kind) = if self.live_on { (icon::STOP, "Stop", Kind::Secondary) } else { (icon::PLAY, "Start", Kind::Primary) };
            if button(ui, kind, Some(ic), txt).clicked() {
                toggle = true;
            }
            if button(ui, Kind::Ghost, Some(icon::REFRESH), "Reset peaks").clicked() {
                self.peak = vec![0; p::SLOTS];
            }
            hint(ui, "Numbers show the deepest press. Keys light up once they pass their actuation point.");
        });
        if toggle {
            self.toggle_live();
        }
        ui.add_space(10.0);
        let Some(d) = self.draft.as_ref() else { return };
        let m = &d.magnet;
        let step = m.step as f32;
        let empty = vec![0u16; p::SLOTS];
        let v = if self.live_on { self.live.as_ref().unwrap_or(&empty) } else { &empty };
        let peak = &self.peak;
        let ctx = ui.ctx().clone();
        card(ui, |ui| {
            kbview::keyboard(
                ui,
                "livekb",
                &BTreeSet::new(),
                ACCENT,
                |s| {
                    let i = s as usize;
                    let now = ctx.animate_value_with_time(Id::unique(("lv", s)), v[i] as f32 / step, 0.06);
                    let act = m.mm(m.travel[i]);
                    let on = now >= act && now > 0.02;
                    Cap {
                        sub: if peak[i] > 0 { format!("{:.2}", peak[i] as f32 / step) } else { String::new() },
                        level: now / p::MAX_TRAVEL_MM,
                        level_color: Some(if on { ACCENT } else { Color32::from_rgb(0x5B, 0x66, 0x78) }),
                        text: if on { Some(Color32::WHITE) } else { None },
                        ..Default::default()
                    }
                },
                |s| {
                    let i = s as usize;
                    format!("{}: now {:.2} mm, deepest {:.2} mm, actuates at {} mm", layout::slot_name(s), v[i] as f32 / step, peak[i] as f32 / step, fmt_mm(m.mm(m.travel[i])))
                },
            );
        });
        if self.live_on {
            ui.ctx().request_repaint();
        }
    }
}

// ---------------------------------------------------------------- remap

impl App {
    fn tab_remap(&mut self, ui: &mut egui::Ui) {
        page_header(ui, "Remap & Fn", "Change what each key does on this layer, or on the Fn layer.");
        ui.horizontal(|ui| {
            let mut f = self.remap_fn;
            if segmented(ui, "remap_mode", &mut f, &[(false, "Main layer".into()), (true, "Fn layer".into())]) {
                self.remap_fn = f;
                if f && (self.fn_index != 0 || self.fn_dev.is_none()) {
                    self.fn_index = 0;
                    self.fn_dev = None;
                    self.w.send(Req::ReadFn(0));
                }
            }
            ui.add_space(10.0);
            if self.remap_fn {
                let dirty = self.fn_draft.is_some() && self.fn_draft != self.fn_dev;
                if button_en(ui, dirty && !self.busy(), Kind::Primary, Some(icon::SAVE), "Save Fn layer").clicked() {
                    self.w.send(Req::WriteFn { fn_layer: self.fn_index, old: self.fn_dev.clone().unwrap(), new: self.fn_draft.clone().unwrap() });
                }
                if button_en(ui, dirty, Kind::Ghost, Some(icon::UNDO), "Discard").clicked() {
                    self.fn_draft = self.fn_dev.clone();
                }
                if button_en(ui, self.fn_dev.is_some(), Kind::Ghost, None, "Factory Fn layer").on_hover_text("Load the factory Fn map (then Save)").clicked() {
                    self.fn_draft = Some(layout::default_fn_matrix());
                }
            } else if button(ui, Kind::Ghost, Some(icon::REFRESH), "Factory key map").on_hover_text("Load the factory key map for this layer (then Apply)").clicked() {
                if let Some(d) = self.draft.as_mut() {
                    d.keymap = layout::default_matrix();
                }
            }
        });
        ui.add_space(10.0);

        let map: Option<Vec<u8>> = if self.remap_fn { self.fn_draft.clone() } else { self.draft.as_ref().map(|d| d.keymap.clone()) };
        let Some(map) = map else {
            ui.add(egui::Spinner::new().color(ACCENT));
            return;
        };
        let defaults = if self.remap_fn { layout::default_fn_matrix() } else { layout::default_matrix() };
        let marked: BTreeSet<u8> = self.remap_key.into_iter().collect();
        let remap_fn = self.remap_fn;
        let violet = PAIR_COLORS[1];
        let mut clicked = None;
        card(ui, |ui| {
            hint(ui, if remap_fn { "What each key does while Fn is held (Windows mode). Purple keys differ from factory." } else { "Click a key to change it. Purple keys differ from the factory map." });
            ui.add_space(4.0);
            let out = kbview::keyboard(
                ui,
                "remapkb",
                &marked,
                ACCENT,
                |s| {
                    let a = action_at(&map, s);
                    let changed = a != action_at(&defaults, s);
                    Cap {
                        // Only label keys that do something other than their factory action.
                        sub: if changed { layout::action_short(a) } else { String::new() },
                        fill: if changed { Some(lerp_color(KEY, violet, 0.35)) } else { None },
                        ..Default::default()
                    }
                },
                |s| format!("{} → {}", layout::slot_name(s), layout::action_name(action_at(&map, s))),
            );
            clicked = out.clicked;
        });
        if let Some((s, _)) = clicked {
            self.remap_key = if self.remap_key == Some(s) { None } else { Some(s) };
        }
        ui.add_space(14.0);
        let Some(slot) = self.remap_key else { return };
        let current = action_at(&map, slot);
        let mut new_code: Option<[u8; 4]> = None;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                keycap(ui, &key_label(slot), ACCENT);
                ui.label(RichText::new("→").size(18.0).color(DIM));
                ui.label(RichText::new(layout::action_name(current)).size(16.0).family(semibold()).color(ACCENT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if button(ui, Kind::Ghost, None, "Disable").clicked() {
                        new_code = Some([0, 0, 0, 0]);
                    }
                    if button(ui, Kind::Ghost, Some(icon::UNDO), "Factory").clicked() {
                        new_code = Some(action_at(&defaults, slot));
                    }
                });
            });
            ui.add_space(8.0);
            ui.columns(3, |c| {
                caption(&mut c[0], "Key");
                c[0].add(egui::TextEdit::singleline(&mut self.key_filter).hint_text("Search…"));
                egui::ScrollArea::vertical().id_salt("keys").max_height(240.0).show(&mut c[0], |ui| {
                    let f = self.key_filter.to_lowercase();
                    for (code, name) in layout::HID_KEYS {
                        if (f.is_empty() || name.to_lowercase().contains(&f)) && ui.selectable_label(current == [0, 0, *code, 0], *name).clicked() {
                            new_code = Some([0, 0, *code, 0]);
                        }
                    }
                });

                caption(&mut c[1], "Function");
                egui::ScrollArea::vertical().id_salt("funcs").max_height(275.0).show(&mut c[1], |ui| {
                    for (name, code) in layout::FUNCTIONS {
                        if ui.selectable_label(current == *code, *name).clicked() {
                            new_code = Some(*code);
                        }
                    }
                });

                let ui = &mut c[2];
                caption(ui, "Combo (up to 3 keys)");
                for i in 0..3 {
                    hid_combo(ui, ("combo", i), &mut self.combo[i], 160.0);
                }
                if button_en(ui, self.combo.iter().any(|&k| k != 0), Kind::Secondary, None, "Set combo").clicked() {
                    let ks: Vec<u8> = self.combo.iter().copied().filter(|&k| k != 0).collect();
                    let mut code = [0u8; 4];
                    // Fill from the right: [0, k1, k2, k3]; a single key goes in byte 2.
                    match ks.len() {
                        1 => code[2] = ks[0],
                        2 => {
                            code[2] = ks[0];
                            code[3] = ks[1];
                        }
                        _ => {
                            code[1] = ks[0];
                            code[2] = ks[1];
                            code[3] = ks[2];
                        }
                    }
                    new_code = Some(code);
                }
                ui.add_space(10.0);
                caption(ui, "Macro");
                egui::ComboBox::from_id_salt("mslot").selected_text(format!("Macro {}", self.macro_bind.0 + 1)).show_ui(ui, |ui| {
                    for i in 0..MACRO_SLOTS {
                        ui.selectable_value(&mut self.macro_bind.0, i, format!("Macro {}", i + 1));
                    }
                });
                egui::ComboBox::from_id_salt("mmode")
                    .selected_text(["Run (repeat count)", "Toggle on/off", "Repeat while held"][self.macro_bind.1 as usize])
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.macro_bind.1, 0, "Run (repeat count)");
                        ui.selectable_value(&mut self.macro_bind.1, 1, "Toggle on/off");
                        ui.selectable_value(&mut self.macro_bind.1, 2, "Repeat while held");
                    });
                if button(ui, Kind::Secondary, None, "Bind macro").clicked() {
                    new_code = Some([9, self.macro_bind.1, self.macro_bind.0, 0]);
                }
            });
        });
        if let Some(code) = new_code {
            if self.remap_fn {
                if let Some(m) = self.fn_draft.as_mut() {
                    set_action(m, slot, code);
                }
            } else if let Some(d) = self.draft.as_mut() {
                if slot == 65 && code != [10, 1, 0, 0] {
                    self.log.push((true, "Note: with Fn remapped you lose the Fn layer unless another key is Fn.".into()));
                }
                set_action(&mut d.keymap, slot, code);
            }
        }
    }
}

// ---------------------------------------------------------------- lighting

impl App {
    fn tab_lighting(&mut self, ui: &mut egui::Ui) {
        page_header(ui, "Lighting", "Main effect, side light and per-key colors.");
        let busy = self.busy();
        let Some(g) = self.g_draft.as_mut() else { return };
        let dev = self.globals.clone().unwrap();
        let mut send: Vec<Req> = Vec::new();
        ui.columns(2, |c| {
            card(&mut c[0], |ui| {
                card_title(ui, "Main lighting", "");
                let l = &mut g.light;
                egui::Grid::new("light").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                    ui.label(RichText::new("Effect").color(SOFT));
                    egui::ComboBox::from_id_salt("effect")
                        .width(220.0)
                        .selected_text(p::LIGHT_EFFECTS.get(l.effect as usize).copied().unwrap_or("?"))
                        .show_ui(ui, |ui| {
                            for (id, _) in p::RAY68_EFFECTS {
                                if ui.selectable_value(&mut l.effect, *id, p::LIGHT_EFFECTS[*id as usize]).changed() {
                                    l.option = p::RAY68_EFFECTS.iter().find(|e| e.0 == *id).and_then(|e| e.1.iter().position(|o| !o.is_empty())).unwrap_or(0) as u8;
                                }
                            }
                        });
                    ui.end_row();
                    let opts = p::RAY68_EFFECTS.iter().find(|e| e.0 == l.effect).map(|e| e.1).unwrap_or(&[]);
                    if !opts.is_empty() {
                        ui.label(RichText::new("Option").color(SOFT));
                        ui.horizontal_wrapped(|ui| {
                            for (i, o) in opts.iter().enumerate() {
                                if !o.is_empty() {
                                    ui.selectable_value(&mut l.option, i as u8, *o);
                                }
                            }
                        });
                        ui.end_row();
                    }
                    ui.label(RichText::new("Brightness").color(SOFT));
                    ui.add(egui::Slider::new(&mut l.bright, 0..=p::LIGHT_MAX_BRIGHT));
                    ui.end_row();
                    ui.label(RichText::new("Speed").color(SOFT));
                    ui.add(egui::Slider::new(&mut l.speed, 0..=p::LIGHT_MAX_SPEED));
                    ui.end_row();
                    if !matches!(l.effect, 13 | 21) {
                        ui.label(RichText::new("Rainbow").color(SOFT));
                        toggle(ui, &mut l.dazzle);
                        ui.end_row();
                        if !l.dazzle {
                            ui.label(RichText::new("Color").color(SOFT));
                            ui.horizontal(|ui| {
                                ui.color_edit_button_srgb(&mut l.rgb);
                                ui.label(RichText::new(format!("#{:02X}{:02X}{:02X}", l.rgb[0], l.rgb[1], l.rgb[2])).monospace().color(DIM));
                            });
                            ui.end_row();
                        }
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let dirty = g.light != dev.light;
                    if button_en(ui, dirty && !busy, Kind::Primary, Some(icon::CHECK), "Apply").clicked() {
                        send.push(Req::SetLight(g.light));
                    }
                    if button_en(ui, dirty, Kind::Ghost, Some(icon::UNDO), "Discard").clicked() {
                        g.light = dev.light;
                    }
                });
                if g.light.effect == 13 {
                    hint(ui, "Shows the per-key colors below. Option = picture number.");
                }
            });
            card(&mut c[1], |ui| {
                card_title(ui, "Side light", "");
                let l = &mut g.side_light;
                egui::Grid::new("side").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                    ui.label(RichText::new("Effect").color(SOFT));
                    ui.horizontal_wrapped(|ui| {
                        for (i, n) in p::SIDE_EFFECTS.iter().enumerate() {
                            ui.selectable_value(&mut l.effect, i as u8, *n);
                        }
                    });
                    ui.end_row();
                    ui.label(RichText::new("Brightness").color(SOFT));
                    ui.add(egui::Slider::new(&mut l.bright, 0..=p::LIGHT_MAX_BRIGHT));
                    ui.end_row();
                    ui.label(RichText::new("Speed").color(SOFT));
                    ui.add(egui::Slider::new(&mut l.speed, 0..=p::LIGHT_MAX_SPEED));
                    ui.end_row();
                    ui.label(RichText::new("Rainbow").color(SOFT));
                    toggle(ui, &mut l.dazzle);
                    ui.end_row();
                    if !l.dazzle {
                        ui.label(RichText::new("Color").color(SOFT));
                        ui.color_edit_button_srgb(&mut l.rgb);
                        ui.end_row();
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let dirty = g.side_light != dev.side_light;
                    if button_en(ui, dirty && !busy, Kind::Primary, Some(icon::CHECK), "Apply").clicked() {
                        send.push(Req::SetSideLight(g.side_light));
                    }
                    if button_en(ui, dirty, Kind::Ghost, Some(icon::UNDO), "Discard").clicked() {
                        g.side_light = dev.side_light;
                    }
                });
            });
        });
        for r in send {
            self.w.send(r);
        }
        ui.add_space(14.0);
        self.per_key_colors(ui);
    }

    fn per_key_colors(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        card(ui, |ui| {
            card_title(ui, "Per-key colors", "Paint keys for the \"User picture\" effect. Click a key to paint it; Ctrl-click selects keys.");
            ui.horizontal(|ui| {
                caption(ui, "Picture");
                let mut pick = if self.pic_draft.is_some() { Some(self.pic_idx) } else { None };
                let opts: Vec<(Option<u8>, String)> = (0..PICTURES).map(|i| (Some(i), format!("{}", i + 1))).collect();
                if segmented(ui, "pics", &mut pick, &opts) {
                    if let Some(i) = pick {
                        self.pic_idx = i;
                        self.pic_draft = self.pic_dev[i as usize].clone();
                        if self.pic_draft.is_none() {
                            self.w.send(Req::ReadPicture(i));
                        }
                    }
                }
                ui.add_space(12.0);
                caption(ui, "Brush");
                ui.color_edit_button_srgb(&mut self.brush);
                if let Some(pic) = self.pic_draft.as_mut() {
                    if button(ui, Kind::Secondary, None, "Fill all").clicked() {
                        for k in KEYS.iter() {
                            let i = k.slot as usize * 3;
                            pic[i..i + 3].copy_from_slice(&self.brush);
                        }
                    }
                    if button_en(ui, !self.pic_sel.is_empty(), Kind::Secondary, None, "Paint selected").clicked() {
                        for &s in &self.pic_sel {
                            let i = s as usize * 3;
                            pic[i..i + 3].copy_from_slice(&self.brush);
                        }
                    }
                }
            });
            let Some(pic) = self.pic_draft.as_ref() else {
                hint(ui, "Pick a picture number to load it from the keyboard.");
                return;
            };
            let idx = self.pic_idx;
            let dirty = Some(pic) != self.pic_dev[idx as usize].as_ref();
            let mut save = false;
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if button_en(ui, dirty && !busy, Kind::Primary, Some(icon::SAVE), &format!("Save picture {}", idx + 1)).clicked() {
                    save = true;
                }
                if button_en(ui, dirty, Kind::Ghost, Some(icon::UNDO), "Discard").clicked() {
                    self.pic_draft = self.pic_dev[idx as usize].clone();
                }
                if button(ui, Kind::Ghost, Some(icon::VIEW), "Show on keyboard").on_hover_text("Switch the main lighting to User picture with this picture").clicked() {
                    if let Some(g) = self.g_draft.as_mut() {
                        g.light.effect = 13;
                        g.light.option = idx;
                        self.w.send(Req::SetLight(g.light));
                    }
                }
            });
            if save {
                self.w.send(Req::WritePicture(idx, self.pic_draft.clone().unwrap()));
            }
            let Some(pic) = self.pic_draft.as_ref() else { return };
            let out = kbview::keyboard(
                ui,
                "pickb",
                &self.pic_sel,
                Color32::WHITE,
                |s| {
                    let c = rgb_at(pic, s);
                    let lum = 0.3 * c[0] as f32 + 0.59 * c[1] as f32 + 0.11 * c[2] as f32;
                    Cap { fill: Some(Color32::from_rgb(c[0], c[1], c[2])), text: Some(if lum > 140.0 { Color32::BLACK } else { Color32::WHITE }), ..Default::default() }
                },
                |_| String::new(),
            );
            if let Some((s, mods)) = out.clicked {
                if mods.ctrl || mods.shift {
                    select_click(&mut self.pic_sel, s, mods);
                } else if let Some(pic) = self.pic_draft.as_mut() {
                    let i = s as usize * 3;
                    if pic.len() >= i + 3 {
                        pic[i..i + 3].copy_from_slice(&self.brush);
                    }
                }
            }
        });
    }
}

// ---------------------------------------------------------------- settings

impl App {
    fn tab_settings(&mut self, ui: &mut egui::Ui) {
        page_header(ui, "Settings", "Polling rate, keyboard options and calibration.");
        let busy = self.busy();
        let Some(g) = self.g_draft.as_mut() else { return };
        let dev = self.globals.clone().unwrap();
        let mut send: Vec<Req> = Vec::new();
        card(ui, |ui| {
            card_title(ui, "Polling rate", "How often the keyboard reports to the PC. Applies right away.");
            let mut rates: Vec<u32> = p::POLLING_RATES.to_vec();
            rates.sort();
            let mut hz = dev.polling_hz.unwrap_or(1000);
            let opts: Vec<(u32, String)> = rates.iter().map(|&r| (r, if r >= 1000 { format!("{}K", r / 1000) } else { r.to_string() })).collect();
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal(|ui| {
                    if segmented(ui, "polling", &mut hz, &opts) {
                        send.push(Req::SetPolling(hz));
                    }
                    ui.label(RichText::new(format!("{} Hz", dev.polling_hz.unwrap_or(0))).size(18.0).family(semibold()).color(TEXT));
                });
            });
            hint(ui, "Above 1000 Hz uses more CPU, and not every game benefits.");
        });
        ui.add_space(14.0);
        ui.columns(2, |c| {
            card(&mut c[0], |ui| {
                card_title(ui, "Keyboard options", "");
                let o = &mut g.kb_option;
                toggle_row(ui, "FalseTouch Guard", "Filters accidental light touches. Adds a little latency.", &mut o.false_touch);
                ui.add_space(4.0);
                toggle_row(ui, "Swap WASD and arrows", "", &mut o.wasd_swap);
                ui.add_space(4.0);
                ui.label(RichText::new("RT stability").color(TEXT));
                ui.add_space(-6.0);
                hint(ui, "Reduces Rapid Trigger chatter on noisy switches. Off is the most responsive.");
                let opts: Vec<(u8, String)> = [0u8, 25, 50, 75, 100, 125].iter().map(|&v| (v, if v == 0 { "Off".to_string() } else { v.to_string() })).collect();
                segmented(ui, "rtstab", &mut o.rt_stab, &opts);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let dirty = g.kb_option != dev.kb_option;
                    if button_en(ui, dirty && !busy, Kind::Primary, Some(icon::CHECK), "Apply").clicked() {
                        send.push(Req::SetKbOption(g.kb_option));
                    }
                    if button_en(ui, dirty, Kind::Ghost, Some(icon::UNDO), "Discard").clicked() {
                        g.kb_option = dev.kb_option;
                    }
                });
                ui.add_space(10.0);
                ui.label(RichText::new("Debounce").color(TEXT));
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut g.debounce, 0..=20).suffix(" ms"));
                    if button_en(ui, g.debounce != dev.debounce && !busy, Kind::Secondary, None, "Apply").clicked() {
                        send.push(Req::SetDebounce(g.debounce));
                    }
                });
            });
            card(&mut c[1], |ui| {
                card_title(ui, "Calibration", "Recalibrate if keys trigger too early, too late or not at all.");
                let steps = ["Start", "Hands off", "Press every key"];
                ui.horizontal(|ui| {
                    for (i, s) in steps.iter().enumerate() {
                        let on = self.cal_stage as usize >= i;
                        chip(ui, if on { ACCENT } else { FAINT }, &format!("{} {s}", i + 1));
                    }
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| match self.cal_stage {
                    0 => {
                        if button_en(ui, !busy, Kind::Secondary, None, "Start calibration").clicked() {
                            self.cal_stage = 1;
                        }
                    }
                    1 => {
                        ui.label(RichText::new("Take your hands off the keyboard, then record the rest position.").color(WARN));
                        if button(ui, Kind::Primary, None, "Record rest position").clicked() {
                            send.push(Req::CalibrateRest);
                            self.cal_stage = 2;
                        }
                        if button(ui, Kind::Ghost, None, "Cancel").clicked() {
                            self.cal_stage = 0;
                        }
                    }
                    _ => {
                        ui.label(RichText::new("Press every key slowly all the way down once, then click Finish.").color(WARN));
                        if button_en(ui, !busy, Kind::Primary, Some(icon::CHECK), "Finish").clicked() {
                            send.push(Req::CalibrateFinish);
                            self.cal_stage = 0;
                        }
                    }
                });
                ui.add_space(14.0);
                card_title(ui, "Device", "");
                if let Some(i) = &self.info {
                    hint(ui, format!("{} · USB PID 0x{:04X} · device id {} · firmware {} · {} units per mm", i.product, i.pid, i.device_id, i.usb_version, i.step));
                }
                ui.horizontal(|ui| {
                    if button_en(ui, !busy, Kind::Secondary, Some(icon::REFRESH), "Reload from keyboard").clicked() {
                        send.push(Req::Connect);
                    }
                    if button_en(ui, !busy, Kind::Danger, Some(icon::DELETE), "Factory reset…").clicked() {
                        self.confirm_reset = true;
                    }
                });
            });
        });
        for r in send {
            self.w.send(r);
        }
    }
}

// ---------------------------------------------------------------- library

impl App {
    fn tab_library(&mut self, ui: &mut egui::Ui) {
        page_header(ui, "Library", "Save layers as named configs, load them back, and share them as files.");
        let Some(d) = self.draft.clone() else { return };
        let l = d.layer as usize;
        let dirty = self.dirty();
        ui.columns(2, |c| {
            card(&mut c[0], |ui| {
                card_title(ui, &format!("Layer {} name", l + 1), "Only shown in this app.");
                if ui.add(egui::TextEdit::singleline(&mut self.layer_names[l]).desired_width(f32::INFINITY)).lost_focus() {
                    if let Some(dir) = names_path().parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let _ = std::fs::write(names_path(), serde_json::to_string_pretty(&self.layer_names).unwrap_or_default());
                }
            });
            card(&mut c[1], |ui| {
                card_title(ui, "Save this layer", if dirty { "Includes changes not yet applied to the keyboard." } else { "" });
                if self.save_name.is_empty() {
                    self.save_name = self.layer_names[l].clone();
                }
                ui.add(egui::TextEdit::singleline(&mut self.save_name).hint_text("Config name").desired_width(f32::INFINITY));
                ui.add(egui::TextEdit::singleline(&mut self.save_note).hint_text("Note (optional)").desired_width(f32::INFINITY));
                if button_en(ui, !self.save_name.trim().is_empty(), Kind::Primary, Some(icon::SAVE), "Save to library").clicked() {
                    let c = SavedConfig {
                        name: self.save_name.trim().to_string(),
                        saved_at: now_string(),
                        note: self.save_note.clone(),
                        magnet: d.magnet.clone(),
                        keymap: d.keymap.clone(),
                        polling_hz: self.globals.as_ref().and_then(|g| g.polling_hz),
                        kb_option: self.globals.as_ref().map(|g| g.kb_option),
                    };
                    match library_save(&c) {
                        Ok(_) => self.log.push((false, format!("Saved \"{}\" to the library", c.name))),
                        Err(e) => self.log.push((true, format!("Could not save: {e:#}"))),
                    }
                    self.library = library_list();
                }
            });
        });

        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Saved configs").size(18.0).family(semibold()).color(TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if button(ui, Kind::Ghost, Some(icon::FOLDER), "Open folder").clicked() {
                    let _ = std::fs::create_dir_all(library_dir());
                    let _ = std::process::Command::new("explorer").arg(library_dir()).spawn();
                }
                if button(ui, Kind::Secondary, Some(icon::DOWNLOAD), "Import file…").clicked() {
                    if let Some(path) = rfd::FileDialog::new().add_filter("RAY68 config", &["json"]).pick_file() {
                        match std::fs::read_to_string(&path)
                            .map_err(anyhow::Error::from)
                            .and_then(|s| Ok(serde_json::from_str::<SavedConfig>(&s)?))
                            .and_then(|c| c.validate().map(|_| c).map_err(|e| anyhow::anyhow!(e)))
                        {
                            Ok(c) => {
                                let _ = library_save(&c);
                                self.library = library_list();
                                self.log.push((false, format!("Imported \"{}\"", c.name)));
                            }
                            Err(e) => self.log.push((true, format!("Not a RAY68 Studio config: {e:#}"))),
                        }
                    }
                }
            });
        });
        ui.add_space(6.0);
        if self.library.is_empty() {
            hint(ui, "No saved configs yet.");
        }
        let mut delete = None;
        let mut load = None;
        for (i, c) in self.library.iter().enumerate() {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&c.name).size(15.5).family(semibold()).color(TEXT));
                        let m = &c.magnet;
                        let rt = KEYS.iter().filter(|k| m.rt(k.slot)).count();
                        ui.add_space(-6.0);
                        hint(ui, format!("{}{}", c.saved_at, if c.note.is_empty() { String::new() } else { format!(" · {}", c.note) }));
                        ui.horizontal(|ui| {
                            let pairs = m.snap_pairs();
                            chip(ui, if pairs.is_empty() { FAINT } else { ACCENT }, &format!("{} snap pair{}", pairs.len(), if pairs.len() == 1 { "" } else { "s" }));
                            chip(ui, DIM, &format!("W {} mm", fmt_mm(m.mm(m.travel[14]))));
                            chip(ui, DIM, &format!("RT on {rt} keys"));
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if button(ui, Kind::Ghost, Some(icon::DELETE), "").on_hover_text("Delete").clicked() {
                            delete = Some(c.name.clone());
                        }
                        if button(ui, Kind::Ghost, Some(icon::UPLOAD), "").on_hover_text("Export to a file").clicked() {
                            if let Some(path) = rfd::FileDialog::new().add_filter("RAY68 config", &["json"]).set_file_name(format!("{}.json", c.name)).save_file() {
                                let _ = std::fs::write(path, serde_json::to_string_pretty(c).unwrap_or_default());
                            }
                        }
                        if button(ui, Kind::Secondary, None, &format!("Load into Layer {}", l + 1)).on_hover_text("Puts this config into the editor. Click Apply to write it.").clicked() {
                            load = Some(i);
                        }
                    });
                });
            });
            ui.add_space(8.0);
        }
        if let Some(i) = load {
            let c = self.library[i].clone();
            if let Some(d) = self.draft.as_mut() {
                d.magnet = c.magnet.rescaled(d.magnet.step);
                d.keymap = c.keymap.clone();
            }
            self.log.push((false, format!("Loaded \"{}\". Click Apply to write it to Layer {}.", c.name, l + 1)));
        }
        if let Some(n) = delete {
            let _ = library_delete(&n);
            self.library = library_list();
        }
    }
}

// ---------------------------------------------------------------- macros

fn egui_to_hid(k: egui::Key) -> Option<u8> {
    use egui::Key::*;
    let letters = [A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z];
    if let Some(i) = letters.iter().position(|&x| x == k) {
        return Some(4 + i as u8);
    }
    let digits = [Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9, Num0];
    if let Some(i) = digits.iter().position(|&x| x == k) {
        return Some(30 + i as u8);
    }
    let fkeys = [F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12];
    if let Some(i) = fkeys.iter().position(|&x| x == k) {
        return Some(58 + i as u8);
    }
    Some(match k {
        Enter => 40,
        Escape => 41,
        Backspace => 42,
        Tab => 43,
        Space => 44,
        Minus => 45,
        Equals | Plus => 46,
        OpenBracket => 47,
        CloseBracket => 48,
        Backslash => 49,
        Semicolon => 51,
        Quote => 52,
        Backtick => 53,
        Comma => 54,
        Period => 55,
        Slash => 56,
        Insert => 73,
        Home => 74,
        PageUp => 75,
        Delete => 76,
        End => 77,
        PageDown => 78,
        ArrowRight => 79,
        ArrowLeft => 80,
        ArrowDown => 81,
        ArrowUp => 82,
        _ => return None,
    })
}

impl App {
    fn select_macro(&mut self, i: u8) {
        self.macro_idx = i;
        self.recorder = None;
        self.macro_draft = self.macros[i as usize].clone();
        self.macro_failed[i as usize] = false;
        if self.macro_draft.is_none() && !self.macro_pending[i as usize] {
            self.macro_pending[i as usize] = true;
            self.w.send(Req::ReadMacro(i));
        }
    }

    fn record(&mut self, ui: &egui::Ui) {
        let Some(rec) = self.recorder.as_mut() else { return };
        let (events, mods) = ui.input(|i| (i.events.clone(), i.modifiers));
        let push = |rec: &mut Recorder, ev: MacroEvent| {
            if !rec.events.is_empty() {
                let ms = rec.last.elapsed().as_millis().clamp(1, 65535) as u16;
                rec.events.push(MacroEvent::Delay(ms));
            }
            rec.events.push(ev);
            rec.last = Instant::now();
        };
        for (on_now, on_before, code) in [(mods.ctrl, rec.mods.ctrl, 224), (mods.shift, rec.mods.shift, 225), (mods.alt, rec.mods.alt, 226)] {
            if on_now != on_before {
                push(rec, MacroEvent::Key { code, down: on_now });
            }
        }
        rec.mods = mods;
        for e in events {
            if let egui::Event::Key { key, physical_key, pressed, repeat: false, .. } = e {
                if let Some(code) = egui_to_hid(physical_key.unwrap_or(key)) {
                    push(rec, MacroEvent::Key { code, down: pressed });
                }
            }
        }
    }

    fn tab_macros(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Macros",
            "View the macros stored on the keyboard and bind them to keys in Remap & Fn. Saving edited macros is off: this firmware ignored macro writes in testing.",
        );
        let i = self.macro_idx as usize;
        if self.macro_draft.is_none() && self.macros[i].is_none() && !self.macro_pending[i] && !self.macro_failed[i] {
            self.select_macro(self.macro_idx);
        }
        self.record(ui);
        card(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(150.0);
                    for i in 0..MACRO_SLOTS {
                        let n = self.macros[i as usize].as_ref().map(|m| m.events.iter().filter(|e| !matches!(e, MacroEvent::Delay(_))).count()).unwrap_or(0);
                        let txt = if n > 0 { format!("Macro {}  · {n}", i + 1) } else { format!("Macro {}", i + 1) };
                        if ui.add_sized([140.0, 26.0], egui::Button::selectable(self.macro_idx == i, txt)).clicked() {
                            self.select_macro(i);
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| self.macro_editor(ui));
            });
        });
    }

    fn macro_editor(&mut self, ui: &mut egui::Ui) {
        let idx = self.macro_idx;
        let Some(m) = self.macro_draft.as_mut() else {
            ui.add(egui::Spinner::new().color(ACCENT));
            return;
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Macro {}", idx + 1)).size(16.0).family(semibold()).color(TEXT));
            ui.label(RichText::new("Repeat").color(SOFT));
            ui.add(egui::DragValue::new(&mut m.repeat).range(1..=65535));
            if m.repeat == 0 {
                m.repeat = 1;
            }
        });
        ui.horizontal(|ui| {
            match self.recorder.take() {
                Some(rec) => {
                    if button(ui, Kind::Danger, Some(icon::STOP), "Stop recording").clicked() {
                        if !m.events.is_empty() && !rec.events.is_empty() {
                            m.events.push(MacroEvent::Delay(10));
                        }
                        let mut events = rec.events;
                        // Release anything still held, so the macro never leaves a key stuck down.
                        let mut held: Vec<u8> = Vec::new();
                        for e in &events {
                            if let MacroEvent::Key { code, down } = e {
                                held.retain(|c| c != code);
                                if *down {
                                    held.push(*code);
                                }
                            }
                        }
                        for code in held.into_iter().rev() {
                            events.push(MacroEvent::Delay(10));
                            events.push(MacroEvent::Key { code, down: false });
                        }
                        m.events.extend(events);
                    } else {
                        ui.label(RichText::new(format!("Recording… {} events. Type now.", rec.events.len())).color(DANGER));
                        self.recorder = Some(rec);
                    }
                }
                None => {
                    if button(ui, Kind::Secondary, Some(icon::RECORD), "Record").clicked() {
                        self.recorder = Some(Recorder { last: Instant::now(), mods: ui.input(|i| i.modifiers), events: Vec::new() });
                    }
                }
            }
            if button(ui, Kind::Ghost, None, "+ Key tap").clicked() {
                if !m.events.is_empty() {
                    m.events.push(MacroEvent::Delay(10));
                }
                m.events.extend([MacroEvent::Key { code: 4, down: true }, MacroEvent::Delay(10), MacroEvent::Key { code: 4, down: false }]);
            }
            if button(ui, Kind::Ghost, None, "+ Mouse click").clicked() {
                if !m.events.is_empty() {
                    m.events.push(MacroEvent::Delay(10));
                }
                m.events.extend([MacroEvent::Mouse { button: 240, down: true }, MacroEvent::Delay(10), MacroEvent::Mouse { button: 240, down: false }]);
            }
            if button(ui, Kind::Ghost, None, "Clear").clicked() {
                m.events.clear();
            }
        });
        ui.add_space(4.0);
        let mut remove = None;
        if m.events.is_empty() {
            hint(ui, "No steps in this macro.");
        }
        egui::ScrollArea::vertical().id_salt("mev").max_height(460.0).show(ui, |ui| {
            for (i, ev) in m.events.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{:>3}", i + 1)).monospace().color(FAINT));
                    match ev {
                        MacroEvent::Key { code, down } => {
                            ui.label("Key");
                            hid_combo(ui, ("mk", i), code, 120.0);
                            ui.selectable_value(down, true, "down");
                            ui.selectable_value(down, false, "up");
                        }
                        MacroEvent::Mouse { button, down } => {
                            ui.label("Mouse");
                            egui::ComboBox::from_id_salt(("mb", i))
                                .selected_text(MOUSE_BUTTONS.iter().find(|b| b.0 == *button).map(|b| b.1).unwrap_or("?"))
                                .show_ui(ui, |ui| {
                                    for (c, n) in MOUSE_BUTTONS {
                                        ui.selectable_value(button, c, n);
                                    }
                                });
                            ui.selectable_value(down, true, "down");
                            ui.selectable_value(down, false, "up");
                        }
                        MacroEvent::Move { dx, dy } => {
                            ui.label("Mouse move");
                            ui.add(egui::DragValue::new(dx).prefix("x "));
                            ui.add(egui::DragValue::new(dy).prefix("y "));
                        }
                        MacroEvent::Delay(ms) => {
                            ui.label(RichText::new("   wait").color(DIM));
                            ui.add(egui::DragValue::new(ms).range(1..=65535).suffix(" ms"));
                        }
                    }
                    if ui.small_button("✕").clicked() {
                        remove = Some(i);
                    }
                });
            }
        });
        if let Some(i) = remove {
            m.events.remove(i);
            // Keep the "event, delay" pairing valid.
            while matches!(m.events.first(), Some(MacroEvent::Delay(_))) {
                m.events.remove(0);
            }
            let mut j = 1;
            while j < m.events.len() {
                if matches!(m.events[j], MacroEvent::Delay(_)) && matches!(m.events[j - 1], MacroEvent::Delay(_)) {
                    m.events.remove(j);
                } else {
                    j += 1;
                }
            }
        }
        ui.add_space(6.0);
        let enc = p::encode_macro(m);
        let dirty = self.macros[idx as usize].as_ref() != Some(m);
        ui.horizontal(|ui| {
            match &enc {
                Ok(buf) => {
                    let used = buf.windows(4).position(|w| w == [0, 0, 0, 0]).unwrap_or(252);
                    hint(ui, format!("{used} / 252 bytes"));
                }
                Err(e) => {
                    ui.label(RichText::new(e).color(DANGER));
                }
            }
            // Tested on a RAY68 (fw 1283): the firmware ignores macro writes, even
            // with the exact frames the Akko driver sends. Reading and binding work.
            button_en(ui, false, Kind::Primary, Some(icon::SAVE), "Save to keyboard")
                .on_disabled_hover_text("This RAY68 firmware ignored macro writes in testing, so saving is off.");
            if button_en(ui, dirty, Kind::Ghost, Some(icon::UNDO), "Discard").clicked() {
                *m = self.macros[idx as usize].clone().unwrap_or_default();
            }
        });
    }
}

