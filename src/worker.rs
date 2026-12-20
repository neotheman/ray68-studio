//! Background thread that owns the keyboard, so the UI never blocks on HID.

use crate::device::Ray68;
use crate::model::{DevInfo, Globals, LayerData};
use crate::protocol::{KbOption, Light, Macro, Sleep};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

pub enum Req {
    Connect,
    /// Switch the keyboard to this layer and read it.
    LoadLayer(u8),
    WriteLayer { old: Box<LayerData>, new: Box<LayerData> },
    /// Make the Snap Key pairs of every other layer match `pairs`, then go back to `from`.
    CopySnap { from: u8, pairs: Vec<(u8, u8)> },
    SetPolling(u32),
    SetKbOption(KbOption),
    SetDebounce(u8),
    SetLight(Light),
    SetSideLight(Light),
    #[allow(dead_code)] // kept for wireless models / firmware that accepts macro writes
    SetSleep(Sleep),
    ReadFn(u8),
    WriteFn { fn_layer: u8, old: Vec<u8>, new: Vec<u8> },
    ReadMacro(u8),
    #[allow(dead_code)] // kept for wireless models / firmware that accepts macro writes
    WriteMacro(u8, Macro),
    ReadPicture(u8),
    WritePicture(u8, Vec<u8>),
    Live(bool),
    CalibrateRest,
    CalibrateFinish,
    FactoryReset,
}

pub enum Rep {
    Connected(DevInfo),
    Disconnected(String),
    Globals(Globals),
    Layer(Box<LayerData>),
    /// A layer write finished; the fresh read-back follows as `Layer`.
    Written(String),
    FnMap(u8, Vec<u8>),
    Macro(u8, Macro),
    Picture(u8, Vec<u8>),
    Live(Vec<u16>),
    LiveStopped,
    /// A read failed; lets the UI retry later instead of asking every frame.
    MacroFailed(u8),
    Info(String),
    Error(String),
    Busy(bool),
}

pub struct Worker {
    pub tx: Sender<Req>,
    pub rx: Receiver<Rep>,
    /// Set as soon as a request is queued (so buttons grey out at once),
    /// cleared by the worker's `Busy(false)`.
    pub busy: std::cell::Cell<bool>,
}

impl Worker {
    pub fn spawn(ctx: eframe::egui::Context) -> Self {
        let (tx, req_rx) = channel::<Req>();
        let (rep_tx, rx) = channel::<Rep>();
        std::thread::spawn(move || run(req_rx, rep_tx, ctx));
        Worker { tx, rx, busy: std::cell::Cell::new(false) }
    }

    pub fn send(&self, r: Req) {
        if !matches!(r, Req::Live(_)) {
            self.busy.set(true);
        }
        let _ = self.tx.send(r);
    }
}

fn run(rx: Receiver<Req>, tx: Sender<Rep>, ctx: eframe::egui::Context) {
    let mut kb: Option<Ray68> = None;
    let mut live = false;
    let send = |r: Rep| {
        let _ = tx.send(r);
        ctx.request_repaint();
    };
    loop {
        let req = if live && kb.is_some() {
            match rx.recv_timeout(Duration::from_millis(8)) {
                Ok(r) => Some(r),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(r) => Some(r),
                Err(_) => return,
            }
        };

        let Some(req) = req else {
            if let Some(k) = kb.as_mut() {
                match k.read_live_travel() {
                    Ok(v) => send(Rep::Live(v)),
                    Err(e) => {
                        live = false;
                        send(Rep::LiveStopped);
                        send(Rep::Error(format!("Live view stopped: {e:#}")));
                    }
                }
            }
            continue;
        };

        if let Req::Connect = req {
            send(Rep::Busy(true));
            match Ray68::open() {
                Ok(mut k) => {
                    send(Rep::Connected(k.info.clone()));
                    match k.read_globals() {
                        Ok(g) => {
                            let layer = g.active_layer;
                            send(Rep::Globals(g));
                            match k.read_layer(layer) {
                                Ok(l) => send(Rep::Layer(Box::new(l))),
                                Err(e) => send(Rep::Error(format!("{e:#}"))),
                            }
                        }
                        Err(e) => send(Rep::Error(format!("{e:#}"))),
                    }
                    kb = Some(k);
                }
                Err(e) => {
                    kb = None;
                    live = false;
                    send(Rep::Disconnected(format!("{e:#}")));
                }
            }
            send(Rep::Busy(false));
            continue;
        }

        let Some(k) = kb.as_mut() else {
            send(Rep::Disconnected("Keyboard not connected".into()));
            continue;
        };

        if let Req::Live(on) = req {
            live = on;
            if let Err(e) = k.set_live_report(on) {
                send(Rep::Error(format!("{e:#}")));
            }
            continue;
        }

        send(Rep::Busy(true));
        let result: anyhow::Result<()> = (|| {
            match req {
                Req::Connect | Req::Live(_) => {}
                Req::LoadLayer(l) => {
                    let d = k.read_layer(l)?;
                    send(Rep::Layer(Box::new(d)));
                }
                Req::WriteLayer { old, new } => {
                    k.ensure_layer(new.layer)?;
                    let t = k.write_magnet(&old.magnet, &new.magnet)?;
                    let m = k.write_keymap(new.layer, &old.keymap, &new.keymap)?;
                    // Read back so the UI shows what the keyboard really stored.
                    let back = k.read_layer(new.layer)?;
                    let same_magnet = back.magnet == new.magnet.rescaled(back.magnet.step);
                    let same_keys = back.keymap == new.keymap;
                    send(Rep::Written(if same_magnet && same_keys {
                        format!("Saved to Layer {} ({t} tables, {m} keys) and verified", new.layer + 1)
                    } else {
                        format!(
                            "Written to Layer {}, but the read-back differs ({}{}) — check the values",
                            new.layer + 1,
                            if same_magnet { "" } else { "magnetism " },
                            if same_keys { "" } else { "keymap" }
                        )
                    }));
                    send(Rep::Layer(Box::new(back)));
                }
                Req::CopySnap { from, pairs } => {
                    let targets: Vec<u8> = (0..crate::protocol::LAYERS).filter(|&l| l != from).collect();
                    let r = k.copy_snap(&pairs, &targets)?;
                    k.ensure_layer(from)?;
                    send(Rep::Layer(Box::new(k.read_layer(from)?)));
                    let list = |v: &[u8]| v.iter().map(|l| (l + 1).to_string()).collect::<Vec<_>>().join(", ");
                    let mut msg = if r.written.is_empty() {
                        "Snap pairs already match on all layers".to_string()
                    } else {
                        format!("Snap pairs copied to Layer {} and verified", list(&r.written))
                    };
                    if r.skipped > 0 {
                        msg += &format!(". Skipped {} pair(s) that use DKS, mod-tap or toggle on another layer", r.skipped);
                    }
                    if r.bad.is_empty() {
                        send(Rep::Info(msg));
                    } else {
                        send(Rep::Error(format!("Snap pairs on Layer {} read back differently", list(&r.bad))));
                    }
                }
                Req::SetPolling(hz) => {
                    k.set_polling(hz)?;
                    send(Rep::Globals(k.read_globals()?));
                    send(Rep::Info(format!("Polling rate set to {hz} Hz")));
                }
                Req::SetKbOption(o) => {
                    k.set_kb_option(&o)?;
                    send(Rep::Globals(k.read_globals()?));
                    send(Rep::Info("Keyboard options saved".into()));
                }
                Req::SetDebounce(ms) => {
                    k.set_debounce(ms)?;
                    send(Rep::Globals(k.read_globals()?));
                    send(Rep::Info(format!("Debounce set to {ms} ms")));
                }
                Req::SetLight(l) => {
                    k.set_light(&l)?;
                    send(Rep::Globals(k.read_globals()?));
                }
                Req::SetSideLight(l) => {
                    k.set_side_light(&l)?;
                    send(Rep::Globals(k.read_globals()?));
                }
                Req::SetSleep(s) => {
                    k.set_sleep(&s)?;
                    send(Rep::Globals(k.read_globals()?));
                    send(Rep::Info("Sleep timers saved".into()));
                }
                Req::ReadFn(f) => send(Rep::FnMap(f, k.read_fn_map(f)?)),
                Req::WriteFn { fn_layer, old, new } => {
                    let n = k.write_fn_map(fn_layer, &old, &new)?;
                    let back = k.read_fn_map(fn_layer)?;
                    send(Rep::Info(if back == new {
                        format!("Fn layer saved ({n} keys) and verified")
                    } else {
                        "Fn layer written, but the read-back differs".to_string()
                    }));
                    send(Rep::FnMap(fn_layer, back));
                }
                Req::ReadMacro(i) => match k.read_macro(i) {
                    Ok(m) => send(Rep::Macro(i, m)),
                    Err(e) => {
                        send(Rep::MacroFailed(i));
                        return Err(e);
                    }
                },
                Req::WriteMacro(i, m) => {
                    k.write_macro(i, &m)?;
                    send(Rep::Macro(i, k.read_macro(i)?));
                    send(Rep::Info(format!("Macro {} saved", i + 1)));
                }
                Req::ReadPicture(i) => send(Rep::Picture(i, k.read_picture(i)?)),
                Req::WritePicture(i, rgb) => {
                    k.write_picture(i, &rgb)?;
                    send(Rep::Picture(i, k.read_picture(i)?));
                    send(Rep::Info(format!("Per-key colors saved to picture {}", i + 1)));
                }
                Req::CalibrateRest => {
                    k.calibrate_rest()?;
                    send(Rep::Info("Rest position recorded. Now press every key slowly to the bottom, then click Finish.".into()));
                }
                Req::CalibrateFinish => {
                    k.calibrate_finish()?;
                    send(Rep::Info("Calibration saved".into()));
                }
                Req::FactoryReset => {
                    k.factory_reset()?;
                    send(Rep::Info("Factory reset done. Reconnecting…".into()));
                }
            }
            Ok(())
        })();
        if let Err(e) = result {
            let msg = format!("{e:#}");
            if msg.contains("failed") {
                kb = None;
                live = false;
                send(Rep::Disconnected(msg));
            } else {
                send(Rep::Error(msg));
            }
        }
        send(Rep::Busy(false));
    }
}
