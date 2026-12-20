//! Unit tests for layout, protocol frame builders (checked against PROTOCOL.md),
//! macro encoding and the data model. No HID device is opened here.

use crate::layout;
use crate::model::{self, LayerMagnet, SavedConfig};
use crate::protocol::{self as p, Checksum, Frame, KbOption, Light, Macro, MacroEvent, Sleep};

// ---------- helpers ----------

fn bit7(f: &Frame) -> u8 {
    let s: u32 = f[0..7].iter().map(|&b| b as u32).sum();
    0xFF - (s & 0xFF) as u8
}

fn bit8(f: &Frame) -> u8 {
    let s: u32 = f[0..8].iter().map(|&b| b as u32).sum();
    0xFF - (s & 0xFF) as u8
}

fn assert_bit7(f: &Frame, what: &str) {
    assert_eq!(f[7], bit7(f), "{what}: bad Bit7 checksum in {:02x?}", &f[..8]);
}

fn assert_bit8(f: &Frame, what: &str) {
    assert_eq!(f[8], bit8(f), "{what}: bad Bit8 checksum in {:02x?}", &f[..9]);
}

fn ramp(n: usize, seed: u8) -> Vec<u8> {
    (0..n).map(|i| (i as u8).wrapping_mul(7).wrapping_add(seed) | 1).collect()
}

// =====================================================================
// 1. layout
// =====================================================================

#[test]
fn layout_has_68_unique_slots_below_128() {
    assert_eq!(layout::KEYS.len(), 68);
    let mut seen = [false; 128];
    for k in layout::KEYS.iter() {
        assert!((k.slot as usize) < p::SLOTS, "slot {} out of range", k.slot);
        assert!(!seen[k.slot as usize], "slot {} used twice", k.slot);
        seen[k.slot as usize] = true;
    }
    assert_eq!(seen.iter().filter(|&&b| b).count(), 68);
}

#[test]
fn layout_rows_are_contiguous_and_16u_wide() {
    let rows: Vec<u8> = (0..5).collect();
    for r in rows {
        let mut keys: Vec<&layout::Key> = layout::KEYS.iter().filter(|k| k.row == r).collect();
        assert!(!keys.is_empty(), "row {r} empty");
        keys.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
        let sum: f32 = keys.iter().map(|k| k.w).sum();
        assert!((sum - layout::LAYOUT_WIDTH_U).abs() < 1e-4, "row {r}: widths sum to {sum}, want 16");
        assert!(keys[0].x.abs() < 1e-4, "row {r}: first key starts at {}", keys[0].x);
        for pair in keys.windows(2) {
            let end = pair[0].x + pair[0].w;
            assert!(
                (end - pair[1].x).abs() < 1e-4,
                "row {r}: gap/overlap between {} (ends {end}) and {} (starts {})",
                pair[0].label,
                pair[1].label,
                pair[1].x
            );
        }
        let last = keys.last().unwrap();
        assert!((last.x + last.w - 16.0).abs() < 1e-4, "row {r}: last key {} ends at {}", last.label, last.x + last.w);
    }
    // Rows 3 and 4 explicitly, per the review request.
    for r in [3u8, 4] {
        let end = layout::KEYS.iter().filter(|k| k.row == r).map(|k| k.x + k.w).fold(0.0f32, f32::max);
        assert!((end - 16.0).abs() < 1e-4, "row {r} ends at {end}");
    }
    // Every key is in rows 0..=4.
    assert!(layout::KEYS.iter().all(|k| k.row <= 4));
}

#[test]
fn default_matrix_places_hid_at_slot_times_4_plus_2() {
    let m = layout::default_matrix();
    assert_eq!(m.len(), 512);
    for k in layout::KEYS.iter() {
        let code = model::action_at(&m, k.slot);
        if k.slot == 65 {
            assert_eq!(code, [10, 1, 0, 0], "Fn slot");
        } else {
            assert_eq!(m[k.slot as usize * 4 + 2], k.hid, "slot {}", k.slot);
            assert_eq!(code, [0, 0, k.hid, 0], "slot {} ({})", k.slot, k.label);
        }
    }
    // Slots without a key stay zero.
    for s in 0..128u8 {
        if layout::key_by_slot(s).is_none() {
            assert_eq!(model::action_at(&m, s), [0; 4], "empty slot {s}");
        }
    }
}

#[test]
fn default_fn_matrix_spot_checks() {
    let m = layout::default_fn_matrix();
    assert_eq!(m.len(), 512);
    assert_eq!(model::action_at(&m, 1), [0, 0, 53, 0], "Fn+Esc = grave");
    assert_eq!(model::action_at(&m, 7), [0, 0, 58, 0], "Fn+1 = F1");
    assert_eq!(model::action_at(&m, 73), [0, 0, 69, 0], "Fn+= = F12");
    assert_eq!(layout::hid_name(53), "`");
    assert_eq!(layout::hid_name(58), "F1");
}

#[test]
fn action_names() {
    assert_eq!(layout::action_name([0, 0, 227, 15]), "Lock PC (Win+L)");
    assert_eq!(layout::action_name([0, 224, 225, 41]), "Task manager");
    assert_eq!(layout::action_name([10, 1, 0, 0]), "Fn");
    assert_eq!(layout::action_name([0, 0, 3, 0]), "Disabled");
    assert_eq!(layout::action_name([0, 0, 0, 0]), "Disabled");
    assert_eq!(layout::action_name([0, 224, 0, 6]), "L-Ctrl+C");
    assert_eq!(layout::action_name([9, 2, 0, 0]), "Macro 1 (while held)");
    assert_eq!(layout::action_name([24, 4, 225, 20]), "Mod-tap A / L-Shift (200 ms)");
}

#[test]
fn action_short_labels() {
    assert_eq!(layout::action_short([0, 0, 4, 0]), "A");
    assert_eq!(layout::action_short([0, 0, 41, 0]), "Esc");
    assert_eq!(layout::action_short([0, 0, 0, 0]), "✕");
    // Long names are cut to 9 chars + ellipsis.
    assert_eq!(layout::action_short([13, 2, 1, 0]), "Light bri…");
    assert_eq!(layout::action_short([10, 1, 0, 0]), "Fn");
}

#[test]
fn action_short_disabled_code_3() {
    assert_eq!(layout::action_name([0, 0, 3, 0]), "Disabled");
    assert_eq!(layout::action_short([0, 0, 3, 0]), "✕");
}

// =====================================================================
// 2. protocol frames vs PROTOCOL.md
// =====================================================================

#[test]
fn mag_bulk_frames_pages_and_commit_flag() {
    // u16 table: 128 × 2 = 256 bytes → 5 pages. Byte table: 128 → 3 pages.
    let u16_data = ramp(256, 3);
    let byte_data = ramp(128, 5);
    for (data, pages) in [(&u16_data, 5usize), (&byte_data, 3usize)] {
        for commit in [true, false] {
            let f = p::mag_bulk_frames(p::op::TRAVEL, data, commit);
            assert_eq!(f.len(), pages);
            for (i, fr) in f.iter().enumerate() {
                assert_eq!(&fr[..4], &[0x65, p::op::TRAVEL, 1, i as u8], "header page {i}");
                let want_last = commit && i == pages - 1;
                assert_eq!(fr[4], want_last as u8, "isLast page {i} commit={commit}");
                assert_eq!(&fr[5..7], &[0, 0]);
                let start = i * 56;
                let end = (start + 56).min(data.len());
                assert_eq!(&fr[8..8 + (end - start)], &data[start..end], "data page {i}");
                assert!(fr[8 + (end - start)..].iter().all(|&b| b == 0), "padding page {i}");
            }
            let lasts = f.iter().filter(|fr| fr[4] == 1).count();
            assert_eq!(lasts, commit as usize);
        }
    }
}

#[test]
fn mag_single_layout() {
    let f = p::mag_single(p::op::RT_PRESS, 21, true, &300u16.to_le_bytes());
    assert_eq!(&f[..7], &[0x65, p::op::RT_PRESS, 0, 21, 1, 0, 0]);
    assert_eq!(&f[8..10], &[0x2C, 0x01]);
    assert!(f[10..].iter().all(|&b| b == 0));
    let f = p::mag_single(p::op::MODE, 9, false, &[0x87]);
    assert_eq!(&f[..7], &[0x65, p::op::MODE, 0, 9, 0, 0, 0]);
    assert_eq!(f[8], 0x87);
    let f = p::mag_single(p::op::DKS_MODES_SINGLE, 4, true, &[1, 2, 3, 4]);
    assert_eq!(&f[8..13], &[1, 2, 3, 4, 0]);
}

#[test]
fn mag_get_layout() {
    let f = p::mag_get(p::op::LIFT, 3);
    assert_eq!(&f[..7], &[0xE5, 1, 1, 3, 0, 0, 0]);
    assert_eq!(p::op::read_pages(p::op::TRAVEL), 4);
    assert_eq!(p::op::read_pages(p::op::MODE), 2);
    assert_eq!(p::op::read_pages(p::op::DKS_MODES), 8);
}

#[test]
fn keymatrix_bulk_frames_lengths_and_last() {
    let m = ramp(512, 9);
    let f = p::keymatrix_bulk_frames(2, &m);
    assert_eq!(f.len(), 10);
    for (i, fr) in f.iter().enumerate() {
        let len = if i == 9 { 8 } else { 56 };
        assert_eq!(&fr[..7], &[0x0A, 2, 0xFF, i as u8, len, (i == 9) as u8, 0], "page {i}");
        assert_eq!(&fr[8..8 + len as usize], &m[i * 56..i * 56 + len as usize]);
        assert!(fr[8 + len as usize..].iter().all(|&b| b == 0));
    }
}

#[test]
fn keymatrix_and_fn_single_layout() {
    let f = p::keymatrix_single(1, 41, [0, 0, 44, 0]);
    assert_eq!(&f[..7], &[0x0A, 1, 41, 0, 0, 1, 0]);
    assert_eq!(&f[8..12], &[0, 0, 44, 0]);
    let f = p::fn_single(0, 1, 7, [0, 0, 58, 0]);
    assert_eq!(&f[..7], &[0x10, 0, 1, 7, 0, 0, 0]);
    assert_eq!(&f[8..12], &[0, 0, 58, 0]);
    assert_eq!(&p::keymatrix_get(3, 5)[..5], &[0x8A, 3, 0xFF, 5, 0]);
    assert_eq!(&p::fn_get(0, 2, 4)[..5], &[0x90, 0, 2, 0xFF, 4]);
}

#[test]
fn fn_bulk_frames_per_spec() {
    // Spec: [10, fnSys, layer, 0xFF, page, len(56, 0 on page 9), isLast(page 9)] + 56 bytes.
    let m = ramp(512, 1);
    let f = p::fn_bulk_frames(0, 1, &m);
    assert_eq!(f.len(), 10);
    for (i, fr) in f.iter().enumerate() {
        let len = if i == 9 { 0 } else { 56 };
        assert_eq!(&fr[..7], &[0x10, 0, 1, 0xFF, i as u8, len, (i == 9) as u8], "page {i}");
        let start = i * 56;
        let end = (start + 56).min(512);
        assert_eq!(&fr[8..8 + end - start], &m[start..end], "data page {i}");
    }
    assert_eq!(f.iter().filter(|fr| fr[6] == 1).count(), 1);
}

#[test]
fn picture_frames_pages_and_last() {
    let rgb = ramp(128 * 3, 2);
    let f = p::picture_frames(3, &rgb);
    assert_eq!(f.len(), 7);
    for (i, fr) in f.iter().enumerate() {
        let len = if i == 6 { 42 } else { 56 };
        assert_eq!(&fr[..6], &[0x0C, 3, 0xFF, i as u8, len, (i == 6) as u8], "page {i}");
        assert_eq!(&fr[8..8 + len as usize], &rgb[i * 56..i * 56 + len as usize]);
        assert!(fr[8 + len as usize..].iter().all(|&b| b == 0), "page {i} padding");
    }
    assert_eq!(6 * 56 + 42, 378);
    assert_eq!(&p::picture_get(2, 4)[..4], &[0x8C, 2, 0xFF, 4]);
}

#[test]
fn macro_frames_pages_cover_terminator() {
    // pages = ceil((len + 4) / 56): the terminator is always sent.
    for (len, pages) in [(0usize, 1usize), (2, 1), (52, 1), (53, 2), (100, 2), (108, 2), (109, 3), (220, 4), (221, 5), (252, 5)] {
        let mut buf = [0u8; 256];
        for x in buf[..len].iter_mut() {
            *x = 0x11;
        }
        let f = p::macro_frames(4, &buf, len);
        assert_eq!(f.len(), pages, "len {len}");
        for (i, fr) in f.iter().enumerate() {
            assert_eq!(&fr[..5], &[0x0B, 4, i as u8, 56, (i == pages - 1) as u8]);
            let end = ((i + 1) * 56).min(256);
            assert_eq!(&fr[8..8 + (end - i * 56)], &buf[i * 56..end]);
        }
    }
    // Full buffer → last page carries 32 data bytes, then zero padding.
    let full = [0x11u8; 256];
    let f = p::macro_frames(1, &full, 252);
    assert!(f[4][8..40].iter().all(|&b| b == 0x11));
    assert!(f[4][40..].iter().all(|&b| b == 0));
    assert_eq!(&p::macro_get(2, 3)[..3], &[0x8B, 2, 3]);
}

#[test]
fn encode_macro_bytes_matches_padded() {
    let m = Macro { repeat: 2, events: vec![MacroEvent::Key { code: 4, down: true }, MacroEvent::Delay(0), MacroEvent::Key { code: 4, down: false }] };
    let v = p::encode_macro_bytes(&m).unwrap();
    let b = p::encode_macro(&m).unwrap();
    assert_eq!(&b[..v.len()], &v[..]);
    assert!(b[v.len()..].iter().all(|&x| x == 0));
}

#[test]
fn set_light_bit8_and_white_fix() {
    let l = Light { effect: 1, option: 0, bright: 4, speed: 3, rgb: [0xFF, 0xFF, 0xFF], dazzle: false };
    let f = p::set_light(&l);
    assert_eq!(&f[..8], &[0x07, 1, 0, 4, 0x08, 0xFA, 0xFF, 0xFA]);
    assert_eq!(f[8], 0xF8); // 0xFF - (775 & 0xFF)
    assert_bit8(&f, "set_light white");
    assert!(f[9..].iter().all(|&b| b == 0));

    // Dazzle, speed inverted, option nibble, checksum wraps past 256.
    let l = Light { effect: 15, option: 1, bright: 2, speed: 1, rgb: [0x80, 0x90, 0xA0], dazzle: true };
    let f = p::set_light(&l);
    assert_eq!(&f[..8], &[0x07, 15, 2, 2, 0x17, 0x80, 0x90, 0xA0]);
    assert_bit8(&f, "set_light dazzle");

    // Out-of-range speed/brightness are clamped.
    let l = Light { effect: 2, option: 0, bright: 9, speed: 9, rgb: [1, 2, 3], dazzle: false };
    let f = p::set_light(&l);
    assert_eq!(f[2], 0);
    assert_eq!(f[3], p::LIGHT_MAX_BRIGHT);
    assert_bit8(&f, "set_light clamp");
}

#[test]
fn set_light_user_picture_sends_0_200_200() {
    let l = Light { effect: 13, option: 2, bright: 3, speed: 0, rgb: [1, 2, 3], dazzle: true };
    let f = p::set_light(&l);
    assert_eq!(f[1], 13);
    assert_eq!(f[4], 0x20, "user picture opt = option << 4 only");
    assert_eq!(&f[5..8], &[0, 200, 200]);
    assert_bit8(&f, "user picture");
}

#[test]
fn set_light_music_and_screen_color_opt() {
    let m = |dazzle| Light { effect: 22, option: 1, bright: 1, speed: 1, rgb: [9, 9, 9], dazzle };
    assert_eq!(p::set_light(&m(true))[4], 0x10);
    assert_eq!(p::set_light(&m(false))[4], 0x14);
    let s = Light { effect: 21, option: 3, bright: 1, speed: 1, rgb: [9, 9, 9], dazzle: true };
    assert_eq!(p::set_light(&s)[4], 0);
}

#[test]
fn set_side_light_bit8_and_white_fix() {
    let l = Light { effect: 1, option: 0, bright: 4, speed: 3, rgb: [0xFF, 0xFF, 0xFF], dazzle: false };
    let f = p::set_side_light(&l);
    assert_eq!(&f[..8], &[0x08, 1, 0, 4, 0x08, 0xFA, 0xFF, 0xFA]);
    assert_eq!(f[8], 0xF7);
    assert_bit8(&f, "side white");
    for effect in 0..7u8 {
        for dazzle in [false, true] {
            let l = Light { effect, option: 1, bright: 2, speed: 2, rgb: [0xC0, 0x40, 0xF0], dazzle };
            assert_bit8(&p::set_side_light(&l), "side effect");
        }
    }
}

#[test]
fn white_roundtrips_through_parse_light() {
    let l = Light { effect: 1, option: 0, bright: 2, speed: 2, rgb: [0xFF, 0xFF, 0xFF], dazzle: false };
    let mut r = p::set_light(&l);
    r[0] = 0x87;
    let back = p::parse_light(&r);
    assert_eq!(back.rgb, [0xFF, 0xFF, 0xFF]);
    assert_eq!(back, l);
}

#[test]
fn set_report_rate_all_rates() {
    let rates = [(8000, 0u8), (4000, 1), (2000, 2), (1000, 3), (500, 4), (250, 5), (125, 6)];
    for (hz, idx) in rates {
        let f = p::set_report_rate(hz).unwrap_or_else(|| panic!("{hz} Hz unsupported"));
        assert_eq!(&f[..7], &[0x03, 0, idx, 0, 0, 0, 0], "{hz} Hz");
        assert_bit7(&f, "report rate");
        let mut reply = [0u8; 64];
        reply[0] = 0x83;
        reply[2] = idx;
        assert_eq!(p::parse_report_rate(&reply), Some(hz));
    }
    assert!(p::set_report_rate(1500).is_none());
    assert!(p::set_report_rate(0).is_none());
    assert!(p::set_report_rate(16000).is_none());
    let mut bad = [0u8; 64];
    bad[2] = 7;
    assert_eq!(p::parse_report_rate(&bad), None);
}

#[test]
fn set_sleep_byte_positions() {
    let s = Sleep { bt: 120, wireless: 0x1234, deep_bt: 780, deep_wireless: 0xABCD };
    let f = p::set_sleep(&s);
    assert_eq!(f[0], 0x11);
    assert!(f[1..7].iter().all(|&b| b == 0));
    assert_eq!(&f[8..16], &[120, 0, 0x34, 0x12, 0x0C, 0x03, 0xCD, 0xAB]);
    assert!(f[16..].iter().all(|&b| b == 0));
    assert_bit7(&f, "sleep");
    assert_eq!(p::parse_sleep(&f), s);
}

#[test]
fn kb_option_rt_stab_roundtrip() {
    for rt in [0u8, 25, 50, 75, 100, 125] {
        for (ft, wasd) in [(false, false), (true, true), (true, false)] {
            let o = KbOption { system: 0, fn_index: 1, false_touch: ft, rt_stab: rt, wasd_swap: wasd };
            let f = p::set_kb_option(&o);
            assert_eq!(&f[..6], &[0x09, 0, 1, ft as u8, rt / 25, wasd as u8]);
            assert_bit7(&f, "kb option");
            assert_eq!(p::parse_kb_option(&f), o, "rt_stab {rt}");
        }
    }
    // Out-of-range reply value is treated as 0.
    let mut r = [0u8; 64];
    r[4] = 6;
    assert_eq!(p::parse_kb_option(&r).rt_stab, 0);
}

#[test]
fn simple_setters_layout() {
    assert_eq!(&p::set_debounce(5)[..2], &[0x06, 5]);
    assert_eq!(&p::simple(p::cmd::SET_MAG_REPORT, 1)[..2], &[0x1B, 1]);
    let mut r = [0u8; 64];
    r[7] = 0x03;
    r[8] = 0x05;
    r[1..5].copy_from_slice(&2924u32.to_le_bytes());
    assert_eq!(p::parse_usb_version(&r), 0x0503);
    assert_eq!(p::parse_device_id(&r), 2924);
}

// =====================================================================
// 3. Bit7 checksum on every Bit7 frame
// =====================================================================

#[test]
fn every_bit7_frame_has_valid_checksum() {
    let mut frames: Vec<(String, Frame)> = Vec::new();
    let mut add = |name: &str, f: Frame| frames.push((name.to_string(), f));

    for c in [
        p::cmd::GET_REPORT, p::cmd::GET_PROFILE, p::cmd::GET_DEBOUNCE, p::cmd::GET_LED, p::cmd::GET_SLED,
        p::cmd::GET_KBOPTION, p::cmd::GET_USB_VERSION, p::cmd::GET_SLEEP, p::cmd::RESET,
    ] {
        add("get", p::get(c));
    }
    for l in 0..p::LAYERS {
        add("set_profile", p::set_profile(l));
    }
    for hz in p::POLLING_RATES {
        add("set_report_rate", p::set_report_rate(hz).unwrap());
    }
    add(
        "set_kb_option",
        p::set_kb_option(&KbOption { system: 0, fn_index: 3, false_touch: true, rt_stab: 125, wasd_swap: true }),
    );
    add("set_debounce", p::set_debounce(250));
    add("set_sleep", p::set_sleep(&Sleep { bt: 0xFFFF, wireless: 0xFF00, deep_bt: 1, deep_wireless: 65000 }));
    add("simple", p::simple(p::cmd::SET_CAL_MAX, 1));
    add("simple", p::simple(0xFF, 0xFF));
    for op in [0u8, 1, 7, 10, 251, 252, 254, 255] {
        for page in 0..8 {
            add("mag_get", p::mag_get(op, page));
        }
    }
    for f in p::mag_bulk_frames(p::op::TRAVEL, &[0xFF; 256], true) {
        add("mag_bulk", f);
    }
    for f in p::mag_bulk_frames(p::op::TOP_DZ, &ramp(128, 200), false) {
        add("mag_bulk", f);
    }
    add("mag_single", p::mag_single(p::op::SWITCH_TYPE, 127, true, &[0xFF, 0xFF]));
    for l in 0..4 {
        for page in 0..10 {
            add("keymatrix_get", p::keymatrix_get(l, page));
            add("fn_get", p::fn_get(0, l, page));
        }
    }
    for f in p::keymatrix_bulk_frames(3, &layout::default_matrix()) {
        add("keymatrix_bulk", f);
    }
    add("keymatrix_single", p::keymatrix_single(3, 127, [0xFF; 4]));
    for f in p::fn_bulk_frames(1, 3, &layout::default_fn_matrix()) {
        add("fn_bulk", f);
    }
    add("fn_single", p::fn_single(1, 3, 127, [0xFF; 4]));
    for i in 0..16 {
        for page in 0..4 {
            add("macro_get", p::macro_get(i, page));
        }
    }
    for f in p::macro_frames(15, &[0xEE; 256], 252) {
        add("macro_frames", f);
    }
    for i in 0..5 {
        for page in 0..7 {
            add("picture_get", p::picture_get(i, page));
        }
    }
    for f in p::picture_frames(4, &[0xFF; 384]) {
        add("picture_frames", f);
    }
    // frame() helper with Bit7 and a long prefix.
    add("frame", p::frame(&[0xFF; 7], Checksum::Bit7));

    assert!(frames.len() > 200);
    for (name, f) in &frames {
        assert_bit7(f, name);
    }
}

// =====================================================================
// 4. Macros
// =====================================================================

fn key(code: u8, down: bool) -> MacroEvent {
    MacroEvent::Key { code, down }
}

#[test]
fn macro_key_delay_encodings_roundtrip() {
    // (delay, expected bytes for a key-down of 'A' followed by that delay)
    let cases: [(u16, &[u8]); 5] = [
        (0, &[4, 0x80, 0, 0]),
        (1, &[4, 0x81]),
        (127, &[4, 0xFF]),
        (128, &[4, 0x80, 128, 0]),
        (5000, &[4, 0x80, 0x88, 0x13]),
    ];
    for (delay, bytes) in cases {
        let mut events = vec![key(4, true)];
        if delay > 0 {
            events.push(MacroEvent::Delay(delay));
        }
        events.push(key(4, false));
        let m = Macro { repeat: 1, events };
        let buf = p::encode_macro(&m).unwrap();
        assert_eq!(&buf[..2], &[1, 0]);
        assert_eq!(&buf[2..2 + bytes.len()], bytes, "delay {delay}");
        // Key up with no delay → long form with 0.
        let up_at = 2 + bytes.len();
        assert_eq!(&buf[up_at..up_at + 4], &[4, 0, 0, 0], "delay {delay}");
        assert!(buf[up_at + 4..].iter().all(|&b| b == 0));
        assert_eq!(p::decode_macro(&buf), m, "round trip delay {delay}");
    }
}

#[test]
fn macro_key_up_short_delay() {
    let m = Macro { repeat: 2, events: vec![key(5, false), MacroEvent::Delay(127), key(6, true), MacroEvent::Delay(1)] };
    let buf = p::encode_macro(&m).unwrap();
    assert_eq!(&buf[2..6], &[5, 0x7F, 6, 0x81]);
    assert_eq!(p::decode_macro(&buf), m);
}

#[test]
fn macro_explicit_zero_delay_is_dropped_on_decode() {
    let m = Macro { repeat: 1, events: vec![key(4, true), MacroEvent::Delay(0), key(4, false)] };
    let buf = p::encode_macro(&m).unwrap();
    let want = Macro { repeat: 1, events: vec![key(4, true), key(4, false)] };
    assert_eq!(p::decode_macro(&buf), want);
}

#[test]
fn macro_mouse_buttons_roundtrip() {
    let mut events = Vec::new();
    for (i, b) in (240u8..=244).enumerate() {
        events.push(MacroEvent::Mouse { button: b, down: true });
        events.push(MacroEvent::Delay(10 + i as u16));
        events.push(MacroEvent::Mouse { button: b, down: false });
        events.push(MacroEvent::Delay(200 + i as u16));
    }
    let m = Macro { repeat: 3, events };
    let buf = p::encode_macro(&m).unwrap();
    assert_eq!(&buf[2..4], &[240, 0x80 | 10]);
    assert_eq!(&buf[4..8], &[240, 0, 200, 0]);
    assert_eq!(p::decode_macro(&buf), m);
}

#[test]
fn macro_repeat_count_roundtrip() {
    for repeat in [0u16, 1, 255, 256, 0x1234, u16::MAX] {
        let m = Macro { repeat, events: vec![key(4, true), MacroEvent::Delay(30), key(4, false)] };
        let buf = p::encode_macro(&m).unwrap();
        assert_eq!(&buf[..2], &repeat.to_le_bytes());
        assert_eq!(p::decode_macro(&buf), m, "repeat {repeat}");
    }
}

#[test]
fn macro_too_long_is_err() {
    // 2 header bytes + 62 × 4 = 250, + one 2-byte event = 252 → the maximum.
    let mut events: Vec<MacroEvent> = (0..62).map(|i| key(4 + (i % 20), i % 2 == 0)).collect();
    events.push(key(30, true));
    events.push(MacroEvent::Delay(5));
    let ok = Macro { repeat: 1, events };
    let buf = p::encode_macro(&ok).expect("252 bytes must fit");
    assert_eq!(&buf[252..], &[0, 0, 0, 0]);
    assert_eq!(p::decode_macro(&buf), ok);

    // 63 × 4 + 2 = 254 bytes → too long.
    let long = Macro { repeat: 1, events: (0..63).map(|i| key(4 + (i % 20), true)).collect() };
    let e = p::encode_macro(&long).unwrap_err();
    assert!(e.contains("too long"), "{e}");
}

#[test]
fn macro_leading_or_double_delay_is_err() {
    let m = Macro { repeat: 1, events: vec![MacroEvent::Delay(10), key(4, true)] };
    assert!(p::encode_macro(&m).is_err());
    let m = Macro { repeat: 1, events: vec![key(4, true), MacroEvent::Delay(10), MacroEvent::Delay(10)] };
    assert!(p::encode_macro(&m).is_err());
}

#[test]
fn macro_decode_short_input_is_empty() {
    assert_eq!(p::decode_macro(&[1, 0, 4]), Macro::default());
    assert_eq!(p::decode_macro(&[0u8; 256]), Macro { repeat: 0, events: vec![] });
}

#[test]
fn macro_move_long_delay_roundtrip() {
    // Delay > 127 uses the u16 tail; this path round-trips.
    let m = Macro { repeat: 1, events: vec![MacroEvent::Move { dx: 10, dy: -5 }, MacroEvent::Delay(300), key(4, true)] };
    let buf = p::encode_macro(&m).unwrap();
    assert_eq!(&buf[2..8], &[249, 0, 10, 0xFB, 44, 1]);
    assert_eq!(p::decode_macro(&buf), m);
}

#[test]
fn macro_move_short_delay_roundtrip() {
    let m = Macro {
        repeat: 1,
        events: vec![MacroEvent::Move { dx: -3, dy: 7 }, MacroEvent::Delay(20), key(4, true), MacroEvent::Delay(5), key(4, false)],
    };
    let buf = p::encode_macro(&m).unwrap();
    assert_eq!(&buf[2..6], &[249, 20, 0xFD, 7]);
    assert_eq!(p::decode_macro(&buf), m);
}

#[test]
fn macro_move_zero_delay_roundtrip() {
    let m = Macro {
        repeat: 1,
        events: vec![MacroEvent::Move { dx: 1, dy: 2 }, key(4, true), MacroEvent::Delay(10), key(4, false)],
    };
    let buf = p::encode_macro(&m).unwrap();
    assert_eq!(&buf[2..6], &[249, 0, 1, 2]);
    assert_eq!(p::decode_macro(&buf), m);
}

// =====================================================================
// 5. model
// =====================================================================

fn filled_magnet(step: u16) -> LayerMagnet {
    let mut m = LayerMagnet::empty(step);
    for i in 0..p::SLOTS {
        let v = (i as u16 * 5 + 1) % 661; // up to 3.3 mm at step 200
        m.travel[i] = v;
        m.lift[i] = v / 2 + 1;
        m.rt_press[i] = (i as u16 * 3) % 400 + 1;
        m.rt_release[i] = (i as u16 * 7) % 400;
        m.dks_travel[i] = 330 + i as u16;
        m.bottom_dz[i] = (i as u16) % 200;
        m.top_dz[i] = (i as u8).wrapping_mul(3) % 201;
        m.mode[i] = (i as u8) % 8;
        m.mt_time[i] = 20;
        m.snap[i] = i as u8;
        m.switch_type[i] = 0;
    }
    m
}

#[test]
fn rescaled_200_100_200_within_rounding() {
    let orig = filled_magnet(200);
    let half = orig.rescaled(100);
    assert_eq!(half.step, 100);
    let back = half.rescaled(200);
    assert_eq!(back.step, 200);
    let close = |a: &[u16], b: &[u16], name: &str| {
        for (i, (x, y)) in a.iter().zip(b).enumerate() {
            assert!((*x as i32 - *y as i32).abs() <= 1, "{name}[{i}]: {x} -> {y}");
        }
    };
    close(&orig.travel, &back.travel, "travel");
    close(&orig.lift, &back.lift, "lift");
    close(&orig.rt_press, &back.rt_press, "rt_press");
    close(&orig.rt_release, &back.rt_release, "rt_release");
    close(&orig.dks_travel, &back.dks_travel, "dks_travel");
    close(&orig.bottom_dz, &back.bottom_dz, "bottom_dz");
    for (i, (x, y)) in orig.top_dz.iter().zip(&back.top_dz).enumerate() {
        assert!((*x as i32 - *y as i32).abs() <= 1, "top_dz[{i}]: {x} -> {y}");
    }
    // Physical mm stays the same within half a step of the coarser unit.
    for i in 0..p::SLOTS {
        assert!((orig.mm(orig.travel[i]) - half.mm(half.travel[i])).abs() <= 0.005 + 1e-6);
    }
    // Non-travel tables are untouched.
    assert_eq!(back.mode, orig.mode);
    assert_eq!(back.mt_time, orig.mt_time);
    assert_eq!(back.snap, orig.snap);
    assert_eq!(back.switch_type, orig.switch_type);
    assert_eq!(back.dks_modes, orig.dks_modes);
    // Exact values: 330 (1.65 mm) → 165; 3 → 2 (rounds half up); even values return exactly.
    let mut m = LayerMagnet::empty(200);
    m.travel[0] = 330;
    m.travel[1] = 3;
    let h = m.rescaled(100);
    assert_eq!(&h.travel[..2], &[165, 2]);
    assert_eq!(h.rescaled(200).travel[0], 330);
    // Same step is an identity.
    assert_eq!(orig.rescaled(200), orig);
}

#[test]
fn rescaled_10_to_200() {
    let mut m = LayerMagnet::empty(10);
    m.travel[5] = 20; // 2.0 mm
    m.top_dz[5] = 2; // 0.2 mm
    let r = m.rescaled(200);
    assert_eq!(r.travel[5], 400);
    assert_eq!(r.top_dz[5], 40);
    assert!((r.mm(r.travel[5]) - 2.0).abs() < 1e-6);
}

#[test]
fn rt_flag_and_key_mode() {
    let mut m = LayerMagnet::empty(200);
    assert!(!m.rt(9));
    assert_eq!(m.key_mode(9), p::mode::NORMAL);
    m.mode[9] = p::mode::SNAP;
    m.set_rt(9, true);
    assert_eq!(m.mode[9], 0x87);
    assert!(m.rt(9));
    assert_eq!(m.key_mode(9), p::mode::SNAP);
    m.set_rt(9, true);
    assert_eq!(m.mode[9], 0x87, "set_rt is idempotent");
    m.set_rt(9, false);
    assert_eq!(m.mode[9], 0x07);
    assert!(!m.rt(9));
    assert_eq!(m.key_mode(9), p::mode::SNAP);
    m.set_rt(9, false);
    assert_eq!(m.mode[9], 0x07);
    // Other slots untouched.
    assert!(m.mode.iter().enumerate().all(|(i, &v)| i == 9 || v == 0));
    assert_eq!(p::mode::name(0x87), "Snap Key");
    assert_eq!(p::mode::name(0x82), "DKS");
}

#[test]
fn snap_pairs_hand_built() {
    let mut m = LayerMagnet::empty(200);
    // A (9) ↔ D (21), with RT on A.
    m.mode[9] = p::mode::SNAP | p::mode::RT_FLAG;
    m.snap[9] = 21;
    m.mode[21] = p::mode::SNAP;
    m.snap[21] = 9;
    // W (14) ↔ S (15), listed from the higher slot too.
    m.mode[15] = p::mode::SNAP;
    m.snap[15] = 14;
    m.mode[14] = p::mode::SNAP | p::mode::RT_FLAG;
    m.snap[14] = 15;
    // Snap key whose partner is not in Snap mode → not a pair.
    m.mode[20] = p::mode::SNAP;
    m.snap[20] = 85;
    // Partner set but mode not Snap → ignored.
    m.mode[30] = p::mode::NORMAL | p::mode::RT_FLAG;
    m.snap[30] = 31;
    m.mode[31] = p::mode::SNAP;
    m.snap[31] = 30;
    assert_eq!(m.snap_pairs(), vec![(9, 21), (14, 15)]);
    assert!(LayerMagnet::empty(200).snap_pairs().is_empty());
}

struct RemoveOnDrop(std::path::PathBuf);
impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        // Only ever removes the single file this test created.
        if self.0.is_file() {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

#[test]
fn library_save_list_delete() {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
    let name = format!("zz-test-{}-{}", std::process::id(), nanos);
    let dir = model::library_dir();
    let expected_path = dir.join(format!("{name}.json"));
    assert!(!expected_path.exists(), "temp name collided with an existing file");

    let mut keymap = layout::default_matrix();
    model::set_action(&mut keymap, 9, [0, 0, 227, 15]);
    let cfg = SavedConfig {
        name: name.clone(),
        saved_at: model::now_string(),
        note: "unit test".into(),
        magnet: filled_magnet(200),
        keymap: keymap.clone(),
        polling_hz: Some(1000),
        kb_option: Some(KbOption { system: 0, fn_index: 0, false_touch: true, rt_stab: 50, wasd_swap: false }),
    };
    let path = model::library_save(&cfg).expect("save");
    let _guard = RemoveOnDrop(path.clone());
    assert_eq!(path, expected_path);
    assert!(path.is_file());

    let listed = model::library_list();
    let got = listed.iter().find(|c| c.name == name).expect("saved config listed");
    assert_eq!(got.note, "unit test");
    assert_eq!(got.saved_at, cfg.saved_at);
    assert_eq!(got.magnet, cfg.magnet);
    assert_eq!(got.keymap, keymap);
    assert_eq!(model::action_at(&got.keymap, 9), [0, 0, 227, 15]);
    assert_eq!(got.polling_hz, Some(1000));
    assert_eq!(got.kb_option, cfg.kb_option);

    model::library_delete(&name).expect("delete");
    assert!(!path.exists());
    assert!(!model::library_list().iter().any(|c| c.name == name));
    // Deleting again is a no-op.
    model::library_delete(&name).expect("delete twice");
}

#[test]
fn now_string_format() {
    let s = model::now_string();
    // "YYYY-MM-DD HH:MM UTC"
    assert_eq!(s.len(), 20, "{s}");
    assert!(s.ends_with(" UTC"));
    assert_eq!(&s[4..5], "-");
    assert_eq!(&s[7..8], "-");
    let year: u32 = s[..4].parse().unwrap();
    assert!(year >= 2026);
}
