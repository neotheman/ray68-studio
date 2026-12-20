//! Data model: one layer's per-key magnetism, key maps, globals, saved configs.

use crate::protocol::{KbOption, Light, Sleep, SLOTS};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// All per-key magnetism tables of one layer, raw firmware units.
/// Travel values are in 1/step mm (step = 200 on the RAY68 → 0.005 mm).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayerMagnet {
    pub step: u16,
    pub mode: Vec<u8>,
    pub travel: Vec<u16>,
    pub lift: Vec<u16>,
    pub rt_press: Vec<u16>,
    pub rt_release: Vec<u16>,
    pub dks_travel: Vec<u16>,
    pub mt_time: Vec<u8>,
    pub bottom_dz: Vec<u16>,
    pub snap: Vec<u8>,
    pub top_dz: Vec<u8>,
    pub switch_type: Vec<u8>,
    /// 4 × 128 DKS trigger mode bytes (table g, slot) → [g * 128 + slot].
    pub dks_modes: Vec<u8>,
}

impl LayerMagnet {
    pub fn empty(step: u16) -> Self {
        Self {
            step,
            mode: vec![0; SLOTS],
            travel: vec![0; SLOTS],
            lift: vec![0; SLOTS],
            rt_press: vec![0; SLOTS],
            rt_release: vec![0; SLOTS],
            dks_travel: vec![0; SLOTS],
            mt_time: vec![0; SLOTS],
            bottom_dz: vec![0; SLOTS],
            snap: vec![0; SLOTS],
            top_dz: vec![0; SLOTS],
            switch_type: vec![0; SLOTS],
            dks_modes: vec![0; SLOTS * 4],
        }
    }

    pub fn mm(&self, raw: u16) -> f32 {
        raw as f32 / self.step as f32
    }

    pub fn rt(&self, slot: u8) -> bool {
        self.mode[slot as usize] & crate::protocol::mode::RT_FLAG != 0
    }

    pub fn key_mode(&self, slot: u8) -> u8 {
        self.mode[slot as usize] & 0x7F
    }

    pub fn set_rt(&mut self, slot: u8, on: bool) {
        let m = &mut self.mode[slot as usize];
        if on { *m |= 0x80 } else { *m &= 0x7F }
    }

    /// Convert to another step (e.g. a config saved from firmware with different units).
    pub fn rescaled(&self, step: u16) -> Self {
        if step == self.step {
            return self.clone();
        }
        let f = |v: &Vec<u16>| v.iter().map(|&x| ((x as u32 * step as u32 + self.step as u32 / 2) / self.step as u32) as u16).collect();
        let g = |v: &Vec<u8>| v.iter().map(|&x| ((x as u32 * step as u32 + self.step as u32 / 2) / self.step as u32).min(255) as u8).collect();
        Self {
            step,
            travel: f(&self.travel),
            lift: f(&self.lift),
            rt_press: f(&self.rt_press),
            rt_release: f(&self.rt_release),
            dks_travel: f(&self.dks_travel),
            bottom_dz: f(&self.bottom_dz),
            top_dz: g(&self.top_dz),
            ..self.clone()
        }
    }

    /// Snap Key pairs (each pair listed once, lower slot first).
    pub fn snap_pairs(&self) -> Vec<(u8, u8)> {
        let mut v = Vec::new();
        for s in 0..SLOTS as u8 {
            if self.key_mode(s) == crate::protocol::mode::SNAP {
                let p = self.snap[s as usize];
                if (p as usize) < SLOTS && s < p && self.key_mode(p) == crate::protocol::mode::SNAP && self.snap[p as usize] == s {
                    v.push((s, p));
                }
            }
        }
        v
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayerData {
    pub layer: u8,
    pub magnet: LayerMagnet,
    /// 128 × 4-byte action codes.
    pub keymap: Vec<u8>,
}

pub fn action_at(m: &[u8], slot: u8) -> [u8; 4] {
    let i = slot as usize * 4;
    [m[i], m[i + 1], m[i + 2], m[i + 3]]
}

pub fn set_action(m: &mut [u8], slot: u8, code: [u8; 4]) {
    let i = slot as usize * 4;
    m[i..i + 4].copy_from_slice(&code);
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Globals {
    pub active_layer: u8,
    pub polling_hz: Option<u32>,
    pub kb_option: KbOption,
    pub debounce: u8,
    pub light: Light,
    pub side_light: Light,
    pub sleep: Sleep,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DevInfo {
    pub product: String,
    pub pid: u16,
    pub device_id: u32,
    pub usb_version: u16,
    pub step: u16,
    pub top_deadzone: bool,
}

/// A named config in the library: one layer's full setup plus optional globals.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedConfig {
    pub name: String,
    pub saved_at: String,
    #[serde(default)]
    pub note: String,
    pub magnet: LayerMagnet,
    pub keymap: Vec<u8>,
    #[serde(default)]
    pub polling_hz: Option<u32>,
    #[serde(default)]
    pub kb_option: Option<KbOption>,
}

impl SavedConfig {
    /// Rejects files that would write partial tables or crash the worker.
    pub fn validate(&self) -> Result<(), String> {
        let m = &self.magnet;
        if m.step == 0 {
            return Err("step is 0".into());
        }
        let n = SLOTS;
        for (name, len) in [
            ("mode", m.mode.len()),
            ("travel", m.travel.len()),
            ("lift", m.lift.len()),
            ("rt_press", m.rt_press.len()),
            ("rt_release", m.rt_release.len()),
            ("dks_travel", m.dks_travel.len()),
            ("mt_time", m.mt_time.len()),
            ("bottom_dz", m.bottom_dz.len()),
            ("snap", m.snap.len()),
            ("top_dz", m.top_dz.len()),
            ("switch_type", m.switch_type.len()),
        ] {
            if len != n {
                return Err(format!("{name} has {len} entries, expected {n}"));
            }
        }
        if m.dks_modes.len() != n * 4 {
            return Err(format!("dks_modes has {} bytes, expected {}", m.dks_modes.len(), n * 4));
        }
        if self.keymap.len() != n * 4 {
            return Err(format!("keymap has {} bytes, expected {}", self.keymap.len(), n * 4));
        }
        Ok(())
    }
}

pub fn library_dir() -> PathBuf {
    let base = directories::ProjectDirs::from("", "", "RAY68 Studio")
        .map(|p| p.data_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("configs")
}

fn file_name_for(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || " ()-_,.".contains(c) { c } else { '_' })
        .collect();
    format!("{}.json", clean.trim())
}

pub fn library_list() -> Vec<SavedConfig> {
    let mut v: Vec<SavedConfig> = std::fs::read_dir(library_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|s| serde_json::from_str::<SavedConfig>(&s).ok())
        .filter(|c| c.validate().is_ok())
        .collect();
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    v
}

pub fn library_save(c: &SavedConfig) -> anyhow::Result<PathBuf> {
    let dir = library_dir();
    std::fs::create_dir_all(&dir)?;
    let p = dir.join(file_name_for(&c.name));
    std::fs::write(&p, serde_json::to_string_pretty(c)?)?;
    Ok(p)
}

pub fn library_delete(name: &str) -> anyhow::Result<()> {
    let p = library_dir().join(file_name_for(name));
    if p.exists() {
        std::fs::remove_file(p)?;
    }
    Ok(())
}

pub fn now_string() -> String {
    // Seconds since epoch is enough to order saves; keep dependencies small.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = secs / 86400;
    let (y, m, d) = civil_from_days(days as i64);
    let rem = secs % 86400;
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02} UTC", rem / 3600, (rem % 3600) / 60)
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}
