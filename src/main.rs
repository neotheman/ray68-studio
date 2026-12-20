#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod kbview;
mod ui_kit;
mod device;
mod layout;
mod model;
mod protocol;
#[cfg(test)] mod tests;
mod selftest;
mod worker;

use anyhow::Result;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--dump") => dump(),
        Some("--backup") => backup(),
        Some("--selftest") => selftest::run(),
        Some("--macros") => {
            let mut kb = device::Ray68::open()?;
            for i in 0..16 {
                let raw = kb.read_macro_raw(i)?;
                let hex: Vec<String> = raw.iter().take(16).map(|b| format!("{b:02x}")).collect();
                println!("Macro {:>2}: {}", i + 1, hex.join(" "));
            }
            Ok(())
        }
        _ => gui(),
    }
}

fn gui() -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("RAY68 Studio")
            .with_inner_size([1340.0, 860.0])
            .with_min_inner_size([1100.0, 720.0])
            .with_icon(std::sync::Arc::new(app_icon())),
        ..Default::default()
    };
    eframe::run_native("RAY68 Studio", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
        .map_err(|e| anyhow::anyhow!("{e}"))
}

/// Reads all four layers into the library (named after the layer names), then
/// switches the keyboard back to the layer it was on.
fn backup() -> Result<()> {
    let mut kb = device::Ray68::open()?;
    let g = kb.read_globals()?;
    let names = app::load_names();
    for l in 0..protocol::LAYERS {
        let d = kb.read_layer(l)?;
        let name = if names[l as usize].is_empty() { format!("Layer {} backup", l + 1) } else { names[l as usize].clone() };
        let c = model::SavedConfig {
            name: name.clone(),
            saved_at: model::now_string(),
            note: format!("Backup of Layer {}", l + 1),
            magnet: d.magnet,
            keymap: d.keymap,
            polling_hz: g.polling_hz,
            kb_option: Some(g.kb_option),
        };
        let p = model::library_save(&c)?;
        println!("Layer {} -> {}", l + 1, p.display());
    }
    kb.set_active_layer(g.active_layer)?;
    println!("Back on Layer {}", g.active_layer + 1);
    Ok(())
}

/// Read-only: prints device info, globals and the ACTIVE layer (does not switch layers).
fn dump() -> Result<()> {
    let mut kb = device::Ray68::open()?;
    println!("{:?}", kb.info);
    let g = kb.read_globals()?;
    println!("{g:#?}");
    let m = kb.read_magnet()?;
    let keymap = kb.read_keymap(g.active_layer)?;
    println!("Active layer: {}", g.active_layer + 1);
    println!(
        "{:<10} {:>6} {:>6} {:>3} {:>6} {:>6} {:>5} {:>5} {:<10} {}",
        "key", "act", "rel", "RT", "rtP", "rtR", "topDZ", "botDZ", "mode", "action"
    );
    for k in layout::KEYS.iter() {
        let s = k.slot as usize;
        let mode = protocol::mode::name(m.mode[s]);
        let snap = if m.key_mode(k.slot) == protocol::mode::SNAP {
            format!(" ↔ {}", layout::slot_name(m.snap[s]))
        } else {
            String::new()
        };
        println!(
            "{:<10} {:>6.3} {:>6.3} {:>3} {:>6.3} {:>6.3} {:>5.3} {:>5.3} {:<10} {}",
            layout::slot_name(k.slot),
            m.mm(m.travel[s]),
            m.mm(m.lift[s]),
            if m.rt(k.slot) { "on" } else { "-" },
            m.mm(m.rt_press[s]),
            m.mm(m.rt_release[s]),
            m.mm(m.top_dz[s] as u16),
            m.mm(m.bottom_dz[s]),
            format!("{mode}{snap}"),
            layout::action_name(model::action_at(&keymap, k.slot)),
        );
    }
    Ok(())
}

/// A small keycap-on-teal icon, drawn in code so no image file is needed.
fn app_icon() -> eframe::egui::IconData {
    let n = 64usize;
    let mut rgba = vec![0u8; n * n * 4];
    let rounded = |x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32| -> bool {
        let cx = x.clamp(x0 + r, x1 - r);
        let cy = y.clamp(y0 + r, y1 - r);
        (x - cx).powi(2) + (y - cy).powi(2) <= r * r
    };
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let px = &mut rgba[(y * n + x) * 4..(y * n + x) * 4 + 4];
            if rounded(fx, fy, 2.0, 2.0, 62.0, 62.0, 16.0) {
                px.copy_from_slice(&[0x26, 0xC5, 0x95, 255]);
            }
            if rounded(fx, fy, 15.0, 21.0, 49.0, 48.0, 7.0) {
                px.copy_from_slice(&[0x12, 0x5E, 0x48, 255]);
            }
            if rounded(fx, fy, 15.0, 16.0, 49.0, 43.0, 7.0) {
                px.copy_from_slice(&[255, 255, 255, 255]);
            }
        }
    }
    eframe::egui::IconData { rgba, width: n as u32, height: n as u32 }
}
