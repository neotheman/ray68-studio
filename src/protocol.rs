//! Raw RAY68 HID protocol: frame builders, checksums and reply parsers.
//! See PROTOCOL.md for where each piece comes from.

pub const VID: u16 = 0x3151;
pub const PIDS: &[u16] = &[0x5029, 0x5030];
pub const USAGE_PAGE: u16 = 0xFFFF;
pub const USAGE: u16 = 0x0002;

/// Matrix slots per layer (the firmware tables are always 128 entries).
pub const SLOTS: usize = 128;
pub const LAYERS: u8 = 4;
/// Physical travel limit used by the Akko driver for this switch (mm).
pub const MAX_TRAVEL_MM: f32 = 3.3;
pub const MAX_RT_MM: f32 = 2.0;
pub const MAX_DEADZONE_MM: f32 = 1.0;
/// The RAY68 class overrides MAXSPEED to 3 (speed is sent inverted).
pub const LIGHT_MAX_SPEED: u8 = 3;
pub const LIGHT_MAX_BRIGHT: u8 = 4;

pub mod cmd {
    pub const RESET: u8 = 0x01;
    pub const SET_REPORT: u8 = 0x03;
    pub const SET_PROFILE: u8 = 0x04;
    pub const SET_DEBOUNCE: u8 = 0x06;
    pub const SET_LED: u8 = 0x07;
    pub const SET_SLED: u8 = 0x08;
    pub const SET_KBOPTION: u8 = 0x09;
    pub const SET_KEYMATRIX: u8 = 0x0A;
    pub const SET_MACRO: u8 = 0x0B;
    pub const SET_USERPIC: u8 = 0x0C;
    pub const SET_FN: u8 = 0x10;
    pub const SET_SLEEP: u8 = 0x11;
    pub const SET_MAG_REPORT: u8 = 0x1B;
    pub const SET_CAL_MIN: u8 = 0x1C;
    pub const SET_CAL_MAX: u8 = 0x1E;
    pub const SET_MULTI_MAG: u8 = 0x65;

    pub const GET_REPORT: u8 = 0x83;
    pub const GET_PROFILE: u8 = 0x84;
    pub const GET_DEBOUNCE: u8 = 0x86;
    pub const GET_LED: u8 = 0x87;
    pub const GET_SLED: u8 = 0x88;
    pub const GET_KBOPTION: u8 = 0x89;
    pub const GET_KEYMATRIX: u8 = 0x8A;
    pub const GET_MACRO: u8 = 0x8B;
    pub const GET_USERPIC: u8 = 0x8C;
    pub const GET_USB_VERSION: u8 = 0x8F;
    pub const GET_FN: u8 = 0x90;
    pub const GET_SLEEP: u8 = 0x91;
    pub const GET_MULTI_MAG: u8 = 0xE5;
}

/// Per-key magnetism tables (second byte of 0x65 / 0xE5).
pub mod op {
    pub const TRAVEL: u8 = 0;
    pub const LIFT: u8 = 1;
    pub const RT_PRESS: u8 = 2;
    pub const RT_RELEASE: u8 = 3;
    pub const DKS_TRAVEL: u8 = 4;
    pub const MT_TIME: u8 = 5;
    pub const BOTTOM_DZ: u8 = 6;
    pub const MODE: u8 = 7;
    pub const DKS_MODES_SINGLE: u8 = 8;
    pub const SNAP: u8 = 9;
    pub const DKS_MODES: u8 = 10;
    pub const TOP_DZ: u8 = 251;
    pub const SWITCH_TYPE: u8 = 252;
    pub const LIVE_TRAVEL: u8 = 254;
    pub const LIVE_DYNAMIC: u8 = 255;

    /// Number of 64-byte pages to read for a table.
    pub fn read_pages(op: u8) -> u8 {
        match op {
            TRAVEL | LIFT | RT_PRESS | RT_RELEASE | DKS_TRAVEL | BOTTOM_DZ | LIVE_TRAVEL | LIVE_DYNAMIC => 4,
            DKS_MODES => 8,
            _ => 2,
        }
    }
}

/// Key mode values (op 7, low 7 bits). Bit 7 = Rapid Trigger.
pub mod mode {
    pub const NORMAL: u8 = 0;
    pub const DKS: u8 = 2;
    pub const MOD_TAP: u8 = 3;
    pub const TGL_HOLD: u8 = 4;
    pub const TGL_DOTS: u8 = 5;
    pub const SNAP: u8 = 7;
    pub const RT_FLAG: u8 = 0x80;

    pub fn name(m: u8) -> &'static str {
        match m & 0x7F {
            NORMAL => "Normal",
            DKS => "DKS",
            MOD_TAP => "Mod-tap",
            TGL_HOLD => "Toggle (hold)",
            TGL_DOTS => "Toggle (tap)",
            SNAP => "Snap Key",
            _ => "Unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checksum {
    /// buf[7] = 0xFF - sum(buf[0..7])
    Bit7,
    /// buf[8] = 0xFF - sum(buf[0..8])  (LED parameters only)
    Bit8,
}

pub type Frame = [u8; 64];

/// Build a 64-byte frame from a prefix and apply the checksum.
pub fn frame(prefix: &[u8], ck: Checksum) -> Frame {
    let mut f = [0u8; 64];
    let n = prefix.len().min(64);
    f[..n].copy_from_slice(&prefix[..n]);
    apply_checksum(&mut f, ck);
    f
}

pub fn apply_checksum(f: &mut Frame, ck: Checksum) {
    match ck {
        Checksum::Bit7 => {
            let s: u32 = f[0..7].iter().map(|&b| b as u32).sum();
            f[7] = 0xFF - (s & 0xFF) as u8;
        }
        Checksum::Bit8 => {
            let s: u32 = f[0..8].iter().map(|&b| b as u32).sum();
            f[8] = 0xFF - (s & 0xFF) as u8;
        }
    }
}

/// Header (8 bytes, checksum in byte 7) + up to 56 data bytes.
pub fn frame_with_data(header: &[u8], data: &[u8]) -> Frame {
    let mut f = [0u8; 64];
    f[..header.len().min(7)].copy_from_slice(&header[..header.len().min(7)]);
    let n = data.len().min(56);
    f[8..8 + n].copy_from_slice(&data[..n]);
    apply_checksum(&mut f, Checksum::Bit7);
    f
}

pub fn get(command: u8) -> Frame {
    frame(&[command], Checksum::Bit7)
}

// ---------- simple setters ----------

pub fn set_profile(layer: u8) -> Frame {
    frame(&[cmd::SET_PROFILE, layer], Checksum::Bit7)
}

pub const POLLING_RATES: [u32; 7] = [8000, 4000, 2000, 1000, 500, 250, 125];

pub fn polling_index(hz: u32) -> Option<u8> {
    POLLING_RATES.iter().position(|&r| r == hz).map(|i| i as u8)
}

pub fn set_report_rate(hz: u32) -> Option<Frame> {
    polling_index(hz).map(|i| frame(&[cmd::SET_REPORT, 0, i], Checksum::Bit7))
}

pub fn parse_report_rate(reply: &Frame) -> Option<u32> {
    POLLING_RATES.get(reply[2] as usize).copied()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct KbOption {
    pub system: u8,
    pub fn_index: u8,
    pub false_touch: bool,
    /// 0, 25, 50, 75, 100, 125
    pub rt_stab: u8,
    pub wasd_swap: bool,
}

pub fn set_kb_option(o: &KbOption) -> Frame {
    frame(
        &[
            cmd::SET_KBOPTION,
            0,
            o.fn_index,
            o.false_touch as u8,
            o.rt_stab / 25,
            o.wasd_swap as u8,
        ],
        Checksum::Bit7,
    )
}

pub fn parse_kb_option(r: &Frame) -> KbOption {
    KbOption {
        system: r[1],
        fn_index: r[2],
        false_touch: r[3] != 0,
        rt_stab: if r[4] > 5 { 0 } else { r[4] * 25 },
        wasd_swap: r[5] == 1,
    }
}

pub fn set_debounce(ms: u8) -> Frame {
    frame(&[cmd::SET_DEBOUNCE, ms], Checksum::Bit7)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Sleep {
    pub bt: u16,
    pub wireless: u16,
    pub deep_bt: u16,
    pub deep_wireless: u16,
}

pub fn set_sleep(s: &Sleep) -> Frame {
    let mut f = [0u8; 64];
    f[0] = cmd::SET_SLEEP;
    for (i, v) in [s.bt, s.wireless, s.deep_bt, s.deep_wireless].iter().enumerate() {
        f[8 + i * 2] = (*v & 0xFF) as u8;
        f[9 + i * 2] = (*v >> 8) as u8;
    }
    apply_checksum(&mut f, Checksum::Bit7);
    f
}

pub fn parse_sleep(r: &Frame) -> Sleep {
    let u = |i: usize| r[i] as u16 | (r[i + 1] as u16) << 8;
    Sleep { bt: u(8), wireless: u(10), deep_bt: u(12), deep_wireless: u(14) }
}

pub fn parse_usb_version(r: &Frame) -> u16 {
    (r[8] as u16) << 8 | r[7] as u16
}

pub fn parse_device_id(r: &Frame) -> u32 {
    u32::from_le_bytes([r[1], r[2], r[3], r[4]])
}

/// Travel units per mm, from the USB firmware version.
pub fn travel_step(usb_version: u16) -> u16 {
    if usb_version >= 1280 {
        200
    } else if usb_version >= 768 {
        100
    } else {
        10
    }
}

pub fn supports_top_deadzone(usb_version: u16) -> bool {
    usb_version >= 1024
}

// ---------- lighting ----------

pub const LIGHT_EFFECTS: [&str; 26] = [
    "Off", "Always on", "Breath", "Neon", "Wave", "Ripple", "Raindrop", "Snake", "Press action",
    "Converge", "Sine wave", "Kaleidoscope", "Line wave", "User picture", "Laser", "Circle wave",
    "Dazzling", "Rain down", "Meteor", "Press action (off)", "Music follow 3", "Screen color",
    "Music follow", "Train", "Fireworks", "User color",
];

/// Effects the RAY68 lists, with option labels (empty = no options).
pub const RAY68_EFFECTS: &[(u8, &[&str])] = &[
    (1, &[]),
    (2, &[]),
    (18, &[]),
    (5, &[]),
    (23, &[]),
    (17, &[]),
    (9, &[]),
    (7, &["Zig-zag", "Loop"]),
    (3, &[]),
    (4, &["", "", "Down", "Up"]),
    (6, &[]),
    (8, &[]),
    (10, &[]),
    (11, &["Outward", "Inward"]),
    (12, &[]),
    (14, &[]),
    (15, &["Counter-clockwise", "Clockwise"]),
    (16, &[]),
    (19, &[]),
    (24, &["Right", "Left"]),
    (13, &["Picture 1", "Picture 2", "Picture 3", "Picture 4", "Picture 5"]),
    (22, &["Upright", "Separate", "Intersect"]),
    (21, &[]),
];

pub const SIDE_EFFECTS: [&str; 7] = ["Off", "Always on", "Breath", "Neon", "Wave", "Snake", "Music"];

// The RAY68 class (u0) extends class `k`, which overrides the base protocol's
// DAZZLE=8 / NORMAL=7 with DAZZLE=7 / NORMAL=8 and has its own preset colors.
// Confirmed on the user's keyboard: low nibble 8 = solid custom color #26C595.
const DAZZLE: u8 = 7;
const NORMAL: u8 = 8;
const COMMON_COLORS: [u32; 7] = [0xFF0000, 0x00FF00, 0x0000FF, 0xFF5500, 0x7700FF, 0xFFFF00, 0xFFFFFF];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Light {
    pub effect: u8,
    pub option: u8,
    /// 0..=LIGHT_MAX_BRIGHT
    pub bright: u8,
    /// 0..=LIGHT_MAX_SPEED
    pub speed: u8,
    pub rgb: [u8; 3],
    /// Rainbow / multi-color instead of the single color.
    pub dazzle: bool,
}

fn fix_white(rgb: [u8; 3]) -> [u8; 3] {
    if rgb == [0xFF, 0xFF, 0xFF] { [0xFA, 0xFF, 0xFA] } else { rgb }
}

fn unfix_white(rgb: [u8; 3]) -> [u8; 3] {
    if rgb == [0xFA, 0xFF, 0xFA] { [0xFF, 0xFF, 0xFF] } else { rgb }
}

pub fn set_light(l: &Light) -> Frame {
    let mut opt = l.option << 4 | if l.dazzle { DAZZLE } else { NORMAL };
    match l.effect {
        13 => opt = l.option << 4,
        20 | 22 => opt = l.option << 4 | if l.dazzle { 0 } else { 4 },
        21 => opt = 0,
        _ => {}
    }
    let mut rgb = fix_white(l.rgb);
    if l.effect == 13 {
        rgb = [0, 200, 200];
    }
    frame(
        &[
            cmd::SET_LED,
            l.effect,
            LIGHT_MAX_SPEED.saturating_sub(l.speed.min(LIGHT_MAX_SPEED)),
            l.bright.min(LIGHT_MAX_BRIGHT),
            opt,
            rgb[0],
            rgb[1],
            rgb[2],
        ],
        Checksum::Bit8,
    )
}

pub fn parse_light(r: &Frame) -> Light {
    let effect = r[1];
    let opt = r[4];
    let low = opt & 0x0F;
    let mut rgb = unfix_white([r[5], r[6], r[7]]);
    let music = effect == 20 || effect == 22;
    if !music && low != DAZZLE && low != NORMAL {
        if let Some(c) = COMMON_COLORS.get(low as usize) {
            rgb = [(c >> 16) as u8, (c >> 8) as u8, *c as u8];
        }
    }
    Light {
        effect,
        option: opt >> 4,
        bright: r[3],
        speed: LIGHT_MAX_SPEED.saturating_sub(r[2]),
        rgb,
        dazzle: if music { low == 0 } else { low == DAZZLE },
    }
}

pub fn set_side_light(l: &Light) -> Frame {
    let mut opt = l.option << 4 | if l.dazzle { DAZZLE } else { NORMAL };
    if l.effect == 3 {
        opt = 8;
    }
    if l.effect == 6 {
        opt = l.option << 4 | if l.dazzle { 0 } else { 4 };
    }
    let rgb = fix_white(l.rgb);
    frame(
        &[
            cmd::SET_SLED,
            l.effect,
            LIGHT_MAX_SPEED.saturating_sub(l.speed.min(LIGHT_MAX_SPEED)),
            l.bright.min(LIGHT_MAX_BRIGHT),
            opt,
            rgb[0],
            rgb[1],
            rgb[2],
        ],
        Checksum::Bit8,
    )
}

pub fn parse_side_light(r: &Frame) -> Light {
    let opt = r[4];
    let low = opt & 0x0F;
    let mut rgb = unfix_white([r[5], r[6], r[7]]);
    if r[1] != 6 && low != DAZZLE && low != NORMAL {
        if let Some(c) = COMMON_COLORS.get(low as usize) {
            rgb = [(c >> 16) as u8, (c >> 8) as u8, *c as u8];
        }
    }
    Light {
        effect: r[1],
        option: opt >> 4,
        bright: r[3],
        speed: LIGHT_MAX_SPEED.saturating_sub(r[2]),
        rgb,
        dazzle: if r[1] == 6 { low == 0 } else { low == DAZZLE },
    }
}

// ---------- magnetism tables ----------

pub fn mag_get(op: u8, page: u8) -> Frame {
    frame(&[cmd::GET_MULTI_MAG, op, 1, page], Checksum::Bit7)
}

/// Split a table into 56-byte bulk-write frames. `commit` marks the last frame.
pub fn mag_bulk_frames(op: u8, data: &[u8], commit: bool) -> Vec<Frame> {
    let pages = data.len().div_ceil(56);
    (0..pages)
        .map(|p| {
            let chunk = &data[p * 56..((p + 1) * 56).min(data.len())];
            let last = commit && p == pages - 1;
            frame_with_data(&[cmd::SET_MULTI_MAG, op, 1, p as u8, last as u8], chunk)
        })
        .collect()
}

pub fn mag_single(op: u8, slot: u8, commit: bool, value: &[u8]) -> Frame {
    frame_with_data(&[cmd::SET_MULTI_MAG, op, 0, slot, commit as u8], value)
}

pub fn u16_table_bytes(v: &[u16]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

pub fn bytes_to_u16(b: &[u8]) -> Vec<u16> {
    b.chunks(2).map(|c| c[0] as u16 | (*c.get(1).unwrap_or(&0) as u16) << 8).collect()
}

// ---------- key matrix (remap) ----------

pub fn keymatrix_get(layer: u8, page: u8) -> Frame {
    frame(&[cmd::GET_KEYMATRIX, layer, 0xFF, page, 0], Checksum::Bit7)
}

pub fn keymatrix_bulk_frames(layer: u8, matrix: &[u8]) -> Vec<Frame> {
    let pages = matrix.len().div_ceil(56);
    (0..pages)
        .map(|p| {
            let chunk = &matrix[p * 56..((p + 1) * 56).min(matrix.len())];
            frame_with_data(
                &[cmd::SET_KEYMATRIX, layer, 0xFF, p as u8, chunk.len() as u8, (p == pages - 1) as u8, 0],
                chunk,
            )
        })
        .collect()
}

pub fn keymatrix_single(layer: u8, slot: u8, code: [u8; 4]) -> Frame {
    frame_with_data(&[cmd::SET_KEYMATRIX, layer, slot, 0, 0, 1, 0], &code)
}

pub fn fn_get(sys: u8, fn_layer: u8, page: u8) -> Frame {
    frame(&[cmd::GET_FN, sys, fn_layer, 0xFF, page], Checksum::Bit7)
}

pub fn fn_bulk_frames(sys: u8, fn_layer: u8, matrix: &[u8]) -> Vec<Frame> {
    (0..10u8)
        .map(|p| {
            let start = (p as usize * 56).min(matrix.len());
            let end = ((p as usize + 1) * 56).min(matrix.len());
            let len = if p == 9 { 0 } else { 56 };
            frame_with_data(&[cmd::SET_FN, sys, fn_layer, 0xFF, p, len, (p == 9) as u8], &matrix[start..end])
        })
        .collect()
}

pub fn fn_single(sys: u8, fn_layer: u8, slot: u8, code: [u8; 4]) -> Frame {
    frame_with_data(&[cmd::SET_FN, sys, fn_layer, slot], &code)
}

// ---------- macros ----------

pub fn macro_get(idx: u8, page: u8) -> Frame {
    frame(&[cmd::GET_MACRO, idx, page], Checksum::Bit7)
}

/// `len` = encoded length (`encode_macro_bytes`). Sends every page up to and
/// including the one that holds the 4-byte zero terminator, like the Akko driver
/// does for pages with data, but never stops short of the terminator.
pub fn macro_frames(idx: u8, buf: &[u8; 256], len: usize) -> Vec<Frame> {
    let used = (len.min(252) + 4).div_ceil(56).clamp(1, 5);
    (0..used)
        .map(|s| {
            let end = ((s + 1) * 56).min(256);
            frame_with_data(&[cmd::SET_MACRO, idx, s as u8, 56, (s == used - 1) as u8], &buf[s * 56..end])
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum MacroEvent {
    Key { code: u8, down: bool },
    Mouse { button: u8, down: bool },
    Move { dx: i8, dy: i8 },
    Delay(u16),
}

#[derive(Clone, Debug, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Macro {
    pub repeat: u16,
    pub events: Vec<MacroEvent>,
}

/// Encode a macro. Each key/mouse/move event is followed by its delay (missing delay = 0).
pub fn encode_macro(m: &Macro) -> Result<[u8; 256], String> {
    let out = encode_macro_bytes(m)?;
    let mut buf = [0u8; 256];
    buf[..out.len()].copy_from_slice(&out);
    Ok(buf)
}

/// The encoded macro without padding (its length decides how many pages to send).
pub fn encode_macro_bytes(m: &Macro) -> Result<Vec<u8>, String> {
    let mut out = vec![(m.repeat & 0xFF) as u8, (m.repeat >> 8) as u8];
    let mut i = 0;
    while i < m.events.len() {
        let ev = &m.events[i];
        let delay = match m.events.get(i + 1) {
            Some(MacroEvent::Delay(d)) => {
                i += 1;
                *d
            }
            _ => 0,
        };
        match ev {
            MacroEvent::Key { code, down } | MacroEvent::Mouse { button: code, down } => {
                out.push(*code);
                // Short form only works for 1..=127 ms: a zero low-7 means "u16 delay follows".
                if (1..=127).contains(&delay) {
                    out.push(if *down { delay as u8 | 0x80 } else { delay as u8 });
                } else {
                    out.push(if *down { 0x80 } else { 0 });
                    out.extend_from_slice(&delay.to_le_bytes());
                }
            }
            MacroEvent::Move { dx, dy } => {
                out.push(249);
                // Same rule as keys: 1..=127 ms inline, otherwise 0 + u16 delay.
                let short = (1..=127).contains(&delay);
                out.push(if short { delay as u8 } else { 0 });
                out.push(*dx as u8);
                out.push(*dy as u8);
                if !short {
                    out.extend_from_slice(&delay.to_le_bytes());
                }
            }
            MacroEvent::Delay(_) => return Err("A delay must follow a key, mouse or move event".into()),
        }
        i += 1;
    }
    if out.len() > 252 {
        return Err(format!("Macro too long: {} bytes (max 252)", out.len()));
    }
    Ok(out)
}

pub fn decode_macro(t: &[u8]) -> Macro {
    let mut events = Vec::new();
    // Too short, or erased flash (never-written slots read back as 0xFF).
    if t.len() < 6 || t[..4] == [0xFF; 4] {
        return Macro::default();
    }
    let repeat = t[0] as u16 | (t[1] as u16) << 8;
    let mut i = 2;
    while i + 4 <= t.len() {
        let s = &t[i..i + 4];
        if s == [0, 0, 0, 0] {
            break;
        }
        if s[0] == 249 {
            events.push(MacroEvent::Move { dx: s[2] as i8, dy: s[3] as i8 });
            let d;
            if s[1] != 0 {
                d = s[1] as u16;
                i += 4;
            } else {
                if i + 6 > t.len() {
                    break;
                }
                d = t[i + 4] as u16 | (t[i + 5] as u16) << 8;
                i += 6;
            }
            if d > 0 {
                events.push(MacroEvent::Delay(d));
            }
            continue;
        }
        let down = s[1] > 127;
        if (4..=239).contains(&s[0]) {
            events.push(MacroEvent::Key { code: s[0], down });
        } else if (240..=244).contains(&s[0]) {
            events.push(MacroEvent::Mouse { button: s[0], down });
        }
        let d;
        if s[1] & 0x7F != 0 {
            d = (s[1] & 0x7F) as u16;
            i += 2;
        } else {
            d = s[2] as u16 | (s[3] as u16) << 8;
            i += 4;
        }
        if d > 0 {
            events.push(MacroEvent::Delay(d));
        }
    }
    Macro { repeat, events }
}

// ---------- per-key colors (user picture) ----------

pub fn picture_get(idx: u8, page: u8) -> Frame {
    frame(&[cmd::GET_USERPIC, idx, 0xFF, page], Checksum::Bit7)
}

/// `rgb` is 3 bytes per matrix slot (at least 378 bytes are sent).
pub fn picture_frames(idx: u8, rgb: &[u8]) -> Vec<Frame> {
    (0..7u8)
        .map(|i| {
            let len = if i == 6 { 378 - 56 * 6 } else { 56 };
            let start = (i as usize * 56).min(rgb.len());
            let end = (start + len).min(rgb.len());
            frame_with_data(&[cmd::SET_USERPIC, idx, 0xFF, i, len as u8, (i == 6) as u8], &rgb[start..end])
        })
        .collect()
}

pub fn simple(command: u8, value: u8) -> Frame {
    frame(&[command, value], Checksum::Bit7)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(f: &Frame, n: usize) -> String {
        f[..n].iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
    }

    // Frames captured from the Akko driver talking to the real keyboard.
    #[test]
    fn checksums_match_capture() {
        assert_eq!(hex(&set_profile(1), 8), "04 01 00 00 00 00 00 fa");
        assert_eq!(hex(&set_profile(0), 8), "04 00 00 00 00 00 00 fb");
        assert_eq!(hex(&set_profile(2), 8), "04 02 00 00 00 00 00 f9");
        assert_eq!(hex(&get(cmd::GET_REPORT), 8), "83 00 00 00 00 00 00 7c");
        assert_eq!(hex(&get(cmd::GET_LED), 8), "87 00 00 00 00 00 00 78");
        assert_eq!(hex(&fn_get(0, 0, 0), 8), "90 00 00 ff 00 00 00 70");
        assert_eq!(hex(&set_kb_option(&KbOption::default()), 8), "09 00 00 00 00 00 00 f6");
    }

    #[test]
    fn light_roundtrip_capture() {
        let mut r = [0u8; 64];
        r[..8].copy_from_slice(&[0x87, 0x01, 0x02, 0x01, 0x08, 0x26, 0xc5, 0x95]);
        let l = parse_light(&r);
        assert_eq!(l.effect, 1);
        assert_eq!(l.bright, 1);
        assert_eq!(l.speed, 1);
        assert!(!l.dazzle, "low nibble 8 = solid custom color on the RAY68");
        assert_eq!(l.rgb, [0x26, 0xc5, 0x95]);
        let f = set_light(&l);
        assert_eq!(&f[..8], &[0x07, 0x01, 0x02, 0x01, 0x08, 0x26, 0xc5, 0x95]);
    }

    #[test]
    fn bulk_paging() {
        let t = vec![0u8; 256];
        let f = mag_bulk_frames(op::TRAVEL, &t, true);
        assert_eq!(f.len(), 5);
        assert_eq!(f[4][4], 1);
        assert_eq!(f[3][4], 0);
        let b = vec![0u8; 128];
        assert_eq!(mag_bulk_frames(op::MODE, &b, false).len(), 3);
        assert_eq!(keymatrix_bulk_frames(0, &[0u8; 512]).len(), 10);
        assert_eq!(keymatrix_bulk_frames(0, &[0u8; 512])[9][4], 8);
    }

    #[test]
    fn macro_roundtrip() {
        let m = Macro {
            repeat: 1,
            events: vec![
                MacroEvent::Key { code: 4, down: true },
                MacroEvent::Delay(20),
                MacroEvent::Key { code: 4, down: false },
                MacroEvent::Delay(300),
                MacroEvent::Mouse { button: 240, down: true },
                MacroEvent::Delay(5),
                MacroEvent::Mouse { button: 240, down: false },
                MacroEvent::Delay(1),
            ],
        };
        let buf = encode_macro(&m).unwrap();
        assert_eq!(decode_macro(&buf), m);
    }

    #[test]
    fn step_from_version() {
        assert_eq!(travel_step(0x0503), 200);
        assert_eq!(travel_step(800), 100);
        assert_eq!(travel_step(0), 10);
        assert!(supports_top_deadzone(0x0503));
    }
}
