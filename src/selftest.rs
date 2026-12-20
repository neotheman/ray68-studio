//! `--selftest`: hardware write test on spare Layer 4 and empty Macro 16.
//! Writes test values, verifies the read-back, restores the original bytes,
//! verifies again, checks Layer 1 is untouched and returns to the original layer.

use crate::device::Ray68;
use crate::model::{LayerData, LayerMagnet};
use crate::protocol as p;
use anyhow::{bail, Result};

const TEST_LAYER: u8 = 3;

fn diff_magnet(a: &LayerMagnet, b: &LayerMagnet) -> Vec<String> {
    let mut out = Vec::new();
    let mut cmp16 = |name: &str, x: &Vec<u16>, y: &Vec<u16>| {
        for i in 0..x.len() {
            if x[i] != y[i] {
                out.push(format!("{name}[{i}]: {} vs {}", x[i], y[i]));
            }
        }
    };
    cmp16("travel", &a.travel, &b.travel);
    cmp16("lift", &a.lift, &b.lift);
    cmp16("rt_press", &a.rt_press, &b.rt_press);
    cmp16("rt_release", &a.rt_release, &b.rt_release);
    cmp16("bottom_dz", &a.bottom_dz, &b.bottom_dz);
    cmp16("dks_travel", &a.dks_travel, &b.dks_travel);
    let mut cmp8 = |name: &str, x: &Vec<u8>, y: &Vec<u8>| {
        for i in 0..x.len() {
            if x[i] != y[i] {
                out.push(format!("{name}[{i}]: {} vs {}", x[i], y[i]));
            }
        }
    };
    cmp8("mode", &a.mode, &b.mode);
    cmp8("snap", &a.snap, &b.snap);
    cmp8("top_dz", &a.top_dz, &b.top_dz);
    cmp8("mt_time", &a.mt_time, &b.mt_time);
    cmp8("switch_type", &a.switch_type, &b.switch_type);
    cmp8("dks_modes", &a.dks_modes, &b.dks_modes);
    out
}

fn diff_layer(a: &LayerData, b: &LayerData) -> Vec<String> {
    let mut d = diff_magnet(&a.magnet, &b.magnet);
    for s in 0..p::SLOTS {
        let i = s * 4;
        if a.keymap[i..i + 4] != b.keymap[i..i + 4] {
            d.push(format!("keymap[{s}]: {:?} vs {:?}", &a.keymap[i..i + 4], &b.keymap[i..i + 4]));
        }
    }
    d
}

fn check(label: &str, diffs: &[String]) -> bool {
    if diffs.is_empty() {
        println!("PASS  {label}");
        true
    } else {
        println!("FAIL  {label}: {} differences", diffs.len());
        for d in diffs.iter().take(20) {
            println!("        {d}");
        }
        false
    }
}

pub fn run() -> Result<()> {
    let mut kb = Ray68::open()?;
    let g = kb.read_globals()?;
    println!("Start: active layer {}", g.active_layer + 1);
    let mut ok = true;

    let layer1_before = kb.read_layer(0)?;
    let mut orig = kb.read_layer(TEST_LAYER)?;

    // Clear stale Snap partners (key not in Snap mode but partner != 255) left by an earlier run.
    let mut clean = orig.clone();
    for s in 0..p::SLOTS {
        if clean.magnet.key_mode(s as u8) != p::mode::SNAP && clean.magnet.snap[s] != 0xFF {
            clean.magnet.snap[s] = 0xFF;
        }
    }
    if clean != orig {
        let n = (0..p::SLOTS).filter(|&s| clean.magnet.snap[s] != orig.magnet.snap[s]).count();
        kb.write_magnet(&orig.magnet, &clean.magnet)?;
        orig = kb.read_layer(TEST_LAYER)?;
        ok &= check(&format!("Layer 4 stale Snap partners cleared ({n})"), &diff_layer(&clean, &orig));
    }

    // ---- test values ----
    let mut test = orig.clone();
    {
        let m = &mut test.magnet;
        let (w, s, z, c) = (14usize, 15usize, 16u8, 28u8);
        m.travel[w] = 50; // 0.25 mm
        m.lift[w] = 50;
        m.rt_press[w] = 20; // 0.1 mm
        m.rt_release[w] = 30; // 0.15 mm
        m.bottom_dz[w] = 40; // 0.2 mm
        m.top_dz[w] = 4; // 0.02 mm
        m.set_rt(14, true);
        m.set_rt(15, true);
        m.travel[s] = 61; // 0.305 mm
        // Snap pair Z <-> C
        for k in [z, c] {
            m.mode[k as usize] = (m.mode[k as usize] & p::mode::RT_FLAG) | p::mode::SNAP;
        }
        m.snap[z as usize] = c;
        m.snap[c as usize] = z;
    }
    // Caps Lock -> L-Ctrl, Home -> Mute
    test.keymap[3 * 4..3 * 4 + 4].copy_from_slice(&[0, 0, 224, 0]);
    test.keymap[85 * 4..85 * 4 + 4].copy_from_slice(&[3, 0, 226, 0]);

    println!("Writing test values to Layer 4…");
    let t = kb.write_magnet(&orig.magnet, &test.magnet)?;
    let k = kb.write_keymap(TEST_LAYER, &orig.keymap, &test.keymap)?;
    println!("  {t} table/single writes, {k} key changes");
    let back = kb.read_layer(TEST_LAYER)?;
    ok &= check("Layer 4 test values read back", &diff_layer(&test, &back));

    // ---- bulk keymap path (more than 8 keys) ----
    let mut bulk = back.clone();
    for slot in [7u8, 13, 19, 25, 31, 37, 43, 49, 55, 61] {
        let i = slot as usize * 4;
        bulk.keymap[i..i + 4].copy_from_slice(&[0, 0, 58 + (slot - 7) / 6, 0]); // number row -> F1..F10
    }
    kb.write_keymap(TEST_LAYER, &back.keymap, &bulk.keymap)?;
    let back2 = kb.read_layer(TEST_LAYER)?;
    ok &= check("Layer 4 bulk keymap write (10 keys)", &diff_layer(&bulk, &back2));

    // ---- restore ----
    println!("Restoring Layer 4…");
    kb.write_magnet(&back2.magnet, &orig.magnet)?;
    kb.write_keymap(TEST_LAYER, &back2.keymap, &orig.keymap)?;
    let restored = kb.read_layer(TEST_LAYER)?;
    ok &= check("Layer 4 restored to original bytes", &diff_layer(&orig, &restored));

    // ---- "Copy Snap pairs to all layers", aimed only at Layer 4 ----
    let pairs = layer1_before.magnet.snap_pairs();
    if !pairs.is_empty() {
        let r = kb.copy_snap(&pairs, &[TEST_LAYER])?;
        let got = kb.read_layer(TEST_LAYER)?;
        let mut expect = orig.clone();
        for &(a, b) in &pairs {
            for (x, y) in [(a, b), (b, a)] {
                expect.magnet.mode[x as usize] = (expect.magnet.mode[x as usize] & p::mode::RT_FLAG) | p::mode::SNAP;
                expect.magnet.snap[x as usize] = y;
            }
        }
        println!("  copy_snap report: {r:?}");
        ok &= check(&format!("Copy Layer 1 Snap pairs {pairs:?} to Layer 4"), &diff_layer(&expect, &got));
        kb.write_magnet(&got.magnet, &orig.magnet)?;
        let again = kb.read_layer(TEST_LAYER)?;
        ok &= check("Layer 4 restored after Snap copy", &diff_layer(&orig, &again));
    }

    // ---- macros: read-only (the firmware ignores macro writes) ----
    let m1 = kb.read_macro(0)?;
    println!("INFO  Macro 1 reads {} events, repeat {}", m1.events.len(), m1.repeat);

    // ---- other layers untouched, back to start ----
    let layer1_after = kb.read_layer(0)?;
    ok &= check("Layer 1 untouched", &diff_layer(&layer1_before, &layer1_after));
    kb.set_active_layer(g.active_layer)?;
    let now = kb.active_layer()?;
    println!("{}  Back on Layer {}", if now == g.active_layer { "PASS" } else { "FAIL" }, now + 1);
    ok &= now == g.active_layer;

    if !ok {
        bail!("Self-test failed");
    }
    println!("All hardware tests passed.");
    Ok(())
}
