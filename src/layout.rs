//! RAY68 physical layout, matrix slots, key names and action codes.

/// One physical key.
pub struct Key {
    pub slot: u8,
    pub label: &'static str,
    /// HID usage of the factory mapping.
    pub hid: u8,
    pub row: u8,
    /// X position and width in key units (1u = one alpha key).
    pub x: f32,
    pub w: f32,
}

const fn k(slot: u8, label: &'static str, hid: u8, row: u8, x: f32, w: f32) -> Key {
    Key { slot, label, hid, row, x, w }
}

/// Slot numbers come from the RAY68 class (`u0.defaultMatrix`) in the Akko driver.
pub const KEYS: [Key; 68] = [
    // row 0
    k(1, "Esc", 41, 0, 0.0, 1.0),
    k(7, "1", 30, 0, 1.0, 1.0),
    k(13, "2", 31, 0, 2.0, 1.0),
    k(19, "3", 32, 0, 3.0, 1.0),
    k(25, "4", 33, 0, 4.0, 1.0),
    k(31, "5", 34, 0, 5.0, 1.0),
    k(37, "6", 35, 0, 6.0, 1.0),
    k(43, "7", 36, 0, 7.0, 1.0),
    k(49, "8", 37, 0, 8.0, 1.0),
    k(55, "9", 38, 0, 9.0, 1.0),
    k(61, "0", 39, 0, 10.0, 1.0),
    k(67, "-", 45, 0, 11.0, 1.0),
    k(73, "=", 46, 0, 12.0, 1.0),
    k(79, "Backspace", 42, 0, 13.0, 2.0),
    k(85, "Home", 74, 0, 15.0, 1.0),
    // row 1
    k(2, "Tab", 43, 1, 0.0, 1.5),
    k(8, "Q", 20, 1, 1.5, 1.0),
    k(14, "W", 26, 1, 2.5, 1.0),
    k(20, "E", 8, 1, 3.5, 1.0),
    k(26, "R", 21, 1, 4.5, 1.0),
    k(32, "T", 23, 1, 5.5, 1.0),
    k(38, "Y", 28, 1, 6.5, 1.0),
    k(44, "U", 24, 1, 7.5, 1.0),
    k(50, "I", 12, 1, 8.5, 1.0),
    k(56, "O", 18, 1, 9.5, 1.0),
    k(62, "P", 19, 1, 10.5, 1.0),
    k(68, "[", 47, 1, 11.5, 1.0),
    k(74, "]", 48, 1, 12.5, 1.0),
    k(80, "\\", 49, 1, 13.5, 1.5),
    k(86, "Del", 76, 1, 15.0, 1.0),
    // row 2
    k(3, "Caps", 57, 2, 0.0, 1.75),
    k(9, "A", 4, 2, 1.75, 1.0),
    k(15, "S", 22, 2, 2.75, 1.0),
    k(21, "D", 7, 2, 3.75, 1.0),
    k(27, "F", 9, 2, 4.75, 1.0),
    k(33, "G", 10, 2, 5.75, 1.0),
    k(39, "H", 11, 2, 6.75, 1.0),
    k(45, "J", 13, 2, 7.75, 1.0),
    k(51, "K", 14, 2, 8.75, 1.0),
    k(57, "L", 15, 2, 9.75, 1.0),
    k(63, ";", 51, 2, 10.75, 1.0),
    k(69, "'", 52, 2, 11.75, 1.0),
    k(81, "Enter", 40, 2, 12.75, 2.25),
    k(87, "PgUp", 75, 2, 15.0, 1.0),
    // row 3
    k(4, "Shift", 225, 3, 0.0, 2.25),
    k(16, "Z", 29, 3, 2.25, 1.0),
    k(22, "X", 27, 3, 3.25, 1.0),
    k(28, "C", 6, 3, 4.25, 1.0),
    k(34, "V", 25, 3, 5.25, 1.0),
    k(40, "B", 5, 3, 6.25, 1.0),
    k(46, "N", 17, 3, 7.25, 1.0),
    k(52, "M", 16, 3, 8.25, 1.0),
    k(58, ",", 54, 3, 9.25, 1.0),
    k(64, ".", 55, 3, 10.25, 1.0),
    k(70, "/", 56, 3, 11.25, 1.0),
    k(76, "Shift", 229, 3, 12.25, 1.75),
    k(82, "Up", 82, 3, 14.0, 1.0),
    k(88, "PgDn", 78, 3, 15.0, 1.0),
    // row 4
    k(5, "Ctrl", 224, 4, 0.0, 1.25),
    k(11, "Win", 227, 4, 1.25, 1.25),
    k(17, "Alt", 226, 4, 2.5, 1.25),
    k(41, "Space", 44, 4, 3.75, 6.25),
    k(59, "Alt", 230, 4, 10.0, 1.0),
    k(65, "Fn", 0, 4, 11.0, 1.0),
    k(71, "Ctrl", 228, 4, 12.0, 1.0),
    k(77, "Left", 80, 4, 13.0, 1.0),
    k(83, "Down", 81, 4, 14.0, 1.0),
    k(89, "Right", 79, 4, 15.0, 1.0),
];

pub const LAYOUT_WIDTH_U: f32 = 16.0;

pub fn key_by_slot(slot: u8) -> Option<&'static Key> {
    KEYS.iter().find(|k| k.slot == slot)
}

pub fn slot_name(slot: u8) -> String {
    match key_by_slot(slot) {
        Some(k) if k.slot == 4 => "L-Shift".into(),
        Some(k) if k.slot == 76 => "R-Shift".into(),
        Some(k) if k.slot == 5 => "L-Ctrl".into(),
        Some(k) if k.slot == 71 => "R-Ctrl".into(),
        Some(k) if k.slot == 17 => "L-Alt".into(),
        Some(k) if k.slot == 59 => "R-Alt".into(),
        Some(k) if k.slot == 11 => "L-Win".into(),
        Some(k) => k.label.into(),
        None => format!("slot {slot}"),
    }
}

/// Factory key matrix (4 bytes per slot, 128 slots).
pub fn default_matrix() -> Vec<u8> {
    let mut m = vec![0u8; 512];
    for k in KEYS.iter() {
        let i = k.slot as usize * 4;
        if k.slot == 65 {
            m[i..i + 4].copy_from_slice(&[10, 1, 0, 0]);
        } else {
            m[i + 2] = k.hid;
        }
    }
    m
}

/// Factory Fn layer (from `u0.defaultFnMatrix`).
pub fn default_fn_matrix() -> Vec<u8> {
    const FN: &[(u8, [u8; 4])] = &[
        (1, [0, 0, 53, 0]), (5, [13, 8, 0, 0]), (7, [0, 0, 58, 0]), (11, [10, 3, 0, 0]),
        (13, [0, 0, 59, 0]), (14, [10, 10, 0, 0]), (16, [13, 8, 1, 0]), (17, [13, 8, 3, 0]),
        (19, [0, 0, 60, 0]), (20, [14, 0, 0, 0]), (22, [13, 8, 2, 0]), (25, [0, 0, 61, 0]),
        (26, [14, 0, 1, 0]), (28, [3, 0, 146, 1]), (31, [0, 0, 62, 0]), (32, [14, 0, 2, 0]),
        (37, [0, 0, 63, 0]), (38, [14, 0, 5, 0]), (41, [10, 8, 0, 0]), (43, [0, 0, 64, 0]),
        (44, [14, 0, 6, 0]), (49, [0, 0, 65, 0]), (50, [0, 0, 73, 0]), (52, [3, 0, 226, 0]),
        (55, [0, 0, 66, 0]), (57, [10, 12, 0, 0]), (58, [3, 0, 234, 0]), (61, [0, 0, 67, 0]),
        (64, [3, 0, 233, 0]), (65, [10, 11, 0, 0]), (67, [0, 0, 68, 0]), (68, [13, 3, 1, 0]),
        (70, [13, 5, 0, 0]), (71, [10, 23, 0, 0]), (73, [0, 0, 69, 0]), (74, [13, 3, 2, 0]),
        (77, [13, 5, 0, 2]), (79, [10, 2, 0, 0]), (80, [13, 5, 1, 0]), (82, [13, 2, 1, 0]),
        (83, [13, 2, 2, 0]), (85, [13, 1, 0, 0]), (89, [13, 5, 0, 1]),
    ];
    let mut m = vec![0u8; 512];
    for (slot, code) in FN {
        let i = *slot as usize * 4;
        m[i..i + 4].copy_from_slice(code);
    }
    m
}

/// HID keyboard usages offered in the remap picker.
pub const HID_KEYS: &[(u8, &str)] = &[
    (4, "A"), (5, "B"), (6, "C"), (7, "D"), (8, "E"), (9, "F"), (10, "G"), (11, "H"), (12, "I"),
    (13, "J"), (14, "K"), (15, "L"), (16, "M"), (17, "N"), (18, "O"), (19, "P"), (20, "Q"),
    (21, "R"), (22, "S"), (23, "T"), (24, "U"), (25, "V"), (26, "W"), (27, "X"), (28, "Y"),
    (29, "Z"), (30, "1"), (31, "2"), (32, "3"), (33, "4"), (34, "5"), (35, "6"), (36, "7"),
    (37, "8"), (38, "9"), (39, "0"), (40, "Enter"), (41, "Esc"), (42, "Backspace"), (43, "Tab"),
    (44, "Space"), (45, "-"), (46, "="), (47, "["), (48, "]"), (49, "\\"), (51, ";"), (52, "'"),
    (53, "`"), (54, ","), (55, "."), (56, "/"), (57, "Caps Lock"), (58, "F1"), (59, "F2"),
    (60, "F3"), (61, "F4"), (62, "F5"), (63, "F6"), (64, "F7"), (65, "F8"), (66, "F9"),
    (67, "F10"), (68, "F11"), (69, "F12"), (70, "Print Screen"), (71, "Scroll Lock"),
    (72, "Pause"), (73, "Insert"), (74, "Home"), (75, "Page Up"), (76, "Delete"), (77, "End"),
    (78, "Page Down"), (79, "Right"), (80, "Left"), (81, "Down"), (82, "Up"), (83, "Num Lock"),
    (84, "Num /"), (85, "Num *"), (86, "Num -"), (87, "Num +"), (88, "Num Enter"), (89, "Num 1"),
    (90, "Num 2"), (91, "Num 3"), (92, "Num 4"), (93, "Num 5"), (94, "Num 6"), (95, "Num 7"),
    (96, "Num 8"), (97, "Num 9"), (98, "Num 0"), (99, "Num ."), (101, "Menu"), (104, "F13"),
    (105, "F14"), (106, "F15"), (107, "F16"), (108, "F17"), (109, "F18"), (110, "F19"),
    (111, "F20"), (112, "F21"), (113, "F22"), (114, "F23"), (115, "F24"), (224, "L-Ctrl"),
    (225, "L-Shift"), (226, "L-Alt"), (227, "L-Win"), (228, "R-Ctrl"), (229, "R-Shift"),
    (230, "R-Alt"), (231, "R-Win"),
];

pub fn hid_name(code: u8) -> String {
    HID_KEYS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, n)| n.to_string())
        .unwrap_or_else(|| format!("0x{code:02X}"))
}

/// Named actions offered in the remap picker (4-byte codes).
pub const FUNCTIONS: &[(&str, [u8; 4])] = &[
    ("Fn", [10, 1, 0, 0]),
    ("Mute", [3, 0, 226, 0]),
    ("Volume up", [3, 0, 233, 0]),
    ("Volume down", [3, 0, 234, 0]),
    ("Play / pause", [3, 0, 205, 0]),
    ("Next track", [3, 0, 181, 0]),
    ("Previous track", [3, 0, 182, 0]),
    ("Stop", [3, 0, 183, 0]),
    ("Media player", [3, 0, 131, 1]),
    ("Calculator", [3, 0, 146, 1]),
    ("Mail", [3, 0, 138, 1]),
    ("My computer", [3, 0, 148, 1]),
    ("Browser search", [3, 0, 33, 2]),
    ("Browser home", [3, 0, 35, 2]),
    ("Browser back", [3, 0, 36, 2]),
    ("Browser refresh", [3, 0, 39, 2]),
    ("Screen brightness down", [3, 0, 112, 0]),
    ("Screen brightness up", [3, 0, 111, 0]),
    ("System sleep", [2, 0, 130, 0]),
    ("System power", [2, 0, 129, 0]),
    ("Wake", [2, 0, 131, 0]),
    ("Lock PC (Win+L)", [0, 0, 227, 15]),
    ("Show desktop (Win+D)", [0, 0, 227, 7]),
    ("Explorer (Win+E)", [0, 0, 227, 8]),
    ("Task manager", [0, 224, 225, 41]),
    ("Copy (Ctrl+C)", [0, 0, 224, 6]),
    ("Paste (Ctrl+V)", [0, 0, 224, 25]),
    ("Next layer", [8, 0, 1, 0]),
    ("Previous layer", [8, 0, 2, 0]),
    ("Cycle layers", [8, 0, 3, 0]),
    ("Go to layer 1", [8, 0, 4, 0]),
    ("Go to layer 2", [8, 0, 4, 1]),
    ("Go to layer 3", [8, 0, 4, 2]),
    ("Go to layer 4", [8, 0, 4, 3]),
    ("Mouse left", [1, 0, 240, 0]),
    ("Mouse right", [1, 0, 241, 0]),
    ("Mouse middle", [1, 0, 242, 0]),
    ("Mouse back", [1, 0, 243, 0]),
    ("Mouse forward", [1, 0, 244, 0]),
    ("Wheel up", [1, 0, 245, 1]),
    ("Wheel down", [1, 0, 245, 255]),
    ("Light brightness up", [13, 2, 1, 0]),
    ("Light brightness down", [13, 2, 2, 0]),
    ("Disabled", [0, 0, 0, 0]),
];

/// Human-readable name for any 4-byte action code.
pub fn action_name(code: [u8; 4]) -> String {
    if let Some((n, _)) = FUNCTIONS.iter().find(|(_, c)| *c == code) {
        return n.to_string();
    }
    match code {
        [0, 0, 3, 0] => "Disabled".into(),
        // Key or combo: up to three HID usages, e.g. Ctrl+Shift+Esc = [0, 224, 225, 41].
        [0, a, b, c] => [a, b, c].iter().filter(|&&x| x != 0).map(|&x| hid_name(x)).collect::<Vec<_>>().join("+"),
        [9, mode, idx, _] => format!(
            "Macro {} ({})",
            idx + 1,
            match mode {
                1 => "toggle",
                2 => "while held",
                _ => "repeat",
            }
        ),
        [24, k1, k2, t] => format!("Mod-tap {} / {} ({} ms)", hid_name(k1), hid_name(k2), t as u16 * 10),
        [3, 0, lo, hi] => format!("Media 0x{:03X}", lo as u16 | (hi as u16) << 8),
        [10, 1, 1, 0] => "Right Fn".into(),
        [13, 2, 1, 0] => "Light brightness up".into(),
        [13, 2, 2, 0] => "Light brightness down".into(),
        [13, ..] => format!("Light function {}.{}.{}", code[1], code[2], code[3]),
        [14, ..] => format!("Board function {}.{}.{}", code[1], code[2], code[3]),
        [10, ..] => format!("Special {}.{}.{}", code[1], code[2], code[3]),
        _ => format!("{}.{}.{}.{}", code[0], code[1], code[2], code[3]),
    }
}

/// Short label to draw on a key cap.
pub fn action_short(code: [u8; 4]) -> String {
    match code {
        [0, 0, 0, 0] | [0, 0, 3, 0] => "✕".into(),
        [0, 0, key, 0] => hid_name(key),
        _ => {
            let n = action_name(code);
            if n.len() > 10 { format!("{}…", &n[..n.char_indices().nth(9).map(|(i, _)| i).unwrap_or(n.len())]) } else { n }
        }
    }
}
