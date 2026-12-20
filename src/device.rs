//! Talks to the keyboard over HID feature reports.

use crate::model::{DevInfo, Globals, LayerData, LayerMagnet};
use crate::protocol::{self as p, cmd, op, Frame, Macro, SLOTS};
use anyhow::{anyhow, bail, Context, Result};
use hidapi::{HidApi, HidDevice};
use std::thread::sleep;
use std::time::Duration;

const SEND_DELAY: Duration = Duration::from_millis(10);
const COMMIT_DELAY: Duration = Duration::from_millis(120);

/// Delays around a read query (send, wait, get). The Akko driver waits 10 ms + 10 ms;
/// on a RAY68 (fw 1283) 0 ms + 0 ms read back identical data, so 2 + 3 ms keeps a margin
/// and makes a full read about 3x faster. Writes keep the driver's 10 ms.
/// Override with RAY68_QDELAY="send_ms,read_ms".
fn query_delays() -> (Duration, Duration) {
    static D: std::sync::OnceLock<(Duration, Duration)> = std::sync::OnceLock::new();
    *D.get_or_init(|| {
        std::env::var("RAY68_QDELAY")
            .ok()
            .and_then(|v| {
                let (a, b) = v.split_once(',')?;
                Some((Duration::from_millis(a.parse().ok()?), Duration::from_millis(b.parse().ok()?)))
            })
            .unwrap_or((Duration::from_millis(2), Duration::from_millis(3)))
    })
}

#[derive(Default, Debug)]
pub struct SnapCopy {
    pub written: Vec<u8>,
    pub same: Vec<u8>,
    pub bad: Vec<u8>,
    pub skipped: usize,
}

pub struct Ray68 {
    dev: HidDevice,
    pub info: DevInfo,
}

impl Ray68 {
    pub fn open() -> Result<Self> {
        let api = HidApi::new().context("Could not start HID")?;
        let found = api
            .device_list()
            .find(|d| {
                d.vendor_id() == p::VID
                    && p::PIDS.contains(&d.product_id())
                    && d.usage_page() == p::USAGE_PAGE
                    && d.usage() == p::USAGE
            })
            .ok_or_else(|| anyhow!("RAY68 not found. Is it plugged in by USB?"))?;
        let product = found.product_string().unwrap_or("Akko Keyboard").to_string();
        let pid = found.product_id();
        let dev = found.open_device(&api).context("Could not open the RAY68 config interface")?;
        let mut kb = Ray68 {
            dev,
            info: DevInfo { product, pid, device_id: 0, usb_version: 0, step: 200, top_deadzone: true },
        };
        let r = kb.getter(cmd::GET_USB_VERSION)?;
        kb.info.device_id = p::parse_device_id(&r);
        kb.info.usb_version = p::parse_usb_version(&r);
        kb.info.step = p::travel_step(kb.info.usb_version);
        kb.info.top_deadzone = p::supports_top_deadzone(kb.info.usb_version);
        Ok(kb)
    }

    // ---------- transport ----------

    fn send(&self, f: &Frame) -> Result<()> {
        sleep(SEND_DELAY);
        let mut buf = [0u8; 65];
        buf[1..].copy_from_slice(f);
        self.dev.send_feature_report(&buf).context("Write to keyboard failed")?;
        Ok(())
    }

    /// Simple getter whose reply must echo the command byte. Retries once.
    fn getter(&mut self, command: u8) -> Result<Frame> {
        for _ in 0..2 {
            let r = self.query(&p::get(command))?;
            if r[0] == command {
                return Ok(r);
            }
            sleep(Duration::from_millis(30));
        }
        bail!("The keyboard answered 0x{command:02X} with a different reply. Is another program using it?")
    }

    fn query(&mut self, f: &Frame) -> Result<Frame> {
        let (sd, rd) = query_delays();
        sleep(sd);
        let mut buf = [0u8; 65];
        buf[1..].copy_from_slice(f);
        self.dev.send_feature_report(&buf).context("Write to keyboard failed")?;
        sleep(rd);
        let mut buf = [0u8; 65];
        let n = self.dev.get_feature_report(&mut buf).context("Read from keyboard failed")?;
        if n != 65 {
            bail!("Short reply from the keyboard ({n} bytes). Is another program (the Akko driver) using it?");
        }
        let mut out = [0u8; 64];
        out.copy_from_slice(&buf[1..65]);
        Ok(out)
    }

    fn send_all(&self, frames: &[Frame]) -> Result<()> {
        for f in frames {
            self.send(f)?;
        }
        Ok(())
    }

    fn commit_wait(&self) {
        sleep(COMMIT_DELAY);
    }

    // ---------- globals ----------

    pub fn active_layer(&mut self) -> Result<u8> {
        let l = self.getter(cmd::GET_PROFILE)?[1];
        if l >= p::LAYERS {
            bail!("The keyboard reported layer {l}, which does not exist");
        }
        Ok(l)
    }

    /// Switch to `layer` and confirm the keyboard is really on it. Magnetism
    /// commands carry no layer byte, so every magnet read/write goes through this.
    pub fn ensure_layer(&mut self, layer: u8) -> Result<()> {
        if self.active_layer()? != layer {
            self.set_active_layer(layer)?;
        }
        let now = self.active_layer()?;
        if now != layer {
            bail!("Could not switch the keyboard to Layer {} (it is on Layer {})", layer + 1, now + 1);
        }
        Ok(())
    }

    pub fn set_active_layer(&mut self, layer: u8) -> Result<()> {
        if layer >= p::LAYERS {
            bail!("Layer {layer} does not exist");
        }
        self.send(&p::set_profile(layer))?;
        self.commit_wait();
        Ok(())
    }

    pub fn read_globals(&mut self) -> Result<Globals> {
        let active_layer = self.active_layer()?;
        let polling_hz = p::parse_report_rate(&self.getter(cmd::GET_REPORT)?);
        let kb_option = p::parse_kb_option(&self.getter(cmd::GET_KBOPTION)?);
        let debounce = self.getter(cmd::GET_DEBOUNCE)?[1];
        let light = p::parse_light(&self.getter(cmd::GET_LED)?);
        let side_light = p::parse_side_light(&self.getter(cmd::GET_SLED)?);
        let sleep = p::parse_sleep(&self.getter(cmd::GET_SLEEP)?);
        Ok(Globals { active_layer, polling_hz, kb_option, debounce, light, side_light, sleep })
    }

    pub fn set_polling(&self, hz: u32) -> Result<()> {
        let f = p::set_report_rate(hz).ok_or_else(|| anyhow!("Unsupported polling rate {hz}"))?;
        self.send(&f)?;
        self.commit_wait();
        Ok(())
    }

    pub fn set_kb_option(&self, o: &p::KbOption) -> Result<()> {
        self.send(&p::set_kb_option(o))?;
        self.commit_wait();
        Ok(())
    }

    pub fn set_debounce(&self, ms: u8) -> Result<()> {
        self.send(&p::set_debounce(ms))?;
        self.commit_wait();
        Ok(())
    }

    pub fn set_light(&self, l: &p::Light) -> Result<()> {
        self.send(&p::set_light(l))?;
        self.commit_wait();
        Ok(())
    }

    pub fn set_side_light(&self, l: &p::Light) -> Result<()> {
        self.send(&p::set_side_light(l))?;
        self.commit_wait();
        Ok(())
    }

    pub fn set_sleep(&self, s: &p::Sleep) -> Result<()> {
        self.send(&p::set_sleep(s))?;
        self.commit_wait();
        Ok(())
    }

    // ---------- magnetism ----------

    fn read_table(&mut self, table: u8) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        for page in 0..op::read_pages(table) {
            out.extend_from_slice(&self.query(&p::mag_get(table, page))?);
        }
        Ok(out)
    }

    /// Reads the tables of the layer that is currently active on the keyboard.
    pub fn read_magnet(&mut self) -> Result<LayerMagnet> {
        let step = self.info.step;
        let u16s = |b: Vec<u8>| p::bytes_to_u16(&b)[..SLOTS].to_vec();
        let bytes = |b: Vec<u8>| b[..SLOTS].to_vec();
        let mut m = LayerMagnet::empty(step);
        m.mode = bytes(self.read_table(op::MODE)?);
        m.travel = u16s(self.read_table(op::TRAVEL)?);
        m.lift = u16s(self.read_table(op::LIFT)?);
        m.rt_press = u16s(self.read_table(op::RT_PRESS)?);
        m.rt_release = u16s(self.read_table(op::RT_RELEASE)?);
        m.bottom_dz = u16s(self.read_table(op::BOTTOM_DZ)?);
        m.dks_travel = u16s(self.read_table(op::DKS_TRAVEL)?);
        m.mt_time = bytes(self.read_table(op::MT_TIME)?);
        m.snap = bytes(self.read_table(op::SNAP)?);
        if self.info.top_deadzone {
            m.top_dz = bytes(self.read_table(op::TOP_DZ)?);
        }
        m.switch_type = bytes(self.read_table(op::SWITCH_TYPE)?);
        m.dks_modes = self.read_table(op::DKS_MODES)?[..SLOTS * 4].to_vec();
        Ok(m)
    }

    /// Writes only the tables that differ from `old`, to the active layer.
    /// Returns the number of tables written.
    pub fn write_magnet(&self, old: &LayerMagnet, new: &LayerMagnet) -> Result<usize> {
        let new = new.rescaled(self.info.step);
        let mut jobs: Vec<(u8, Vec<u8>)> = Vec::new();
        if new.mode != old.mode {
            jobs.push((op::MODE, new.mode.clone()));
        }
        for (o, a, b) in [
            (op::TRAVEL, &old.travel, &new.travel),
            (op::LIFT, &old.lift, &new.lift),
            (op::RT_PRESS, &old.rt_press, &new.rt_press),
            (op::RT_RELEASE, &old.rt_release, &new.rt_release),
            (op::BOTTOM_DZ, &old.bottom_dz, &new.bottom_dz),
            (op::DKS_TRAVEL, &old.dks_travel, &new.dks_travel),
        ] {
            if a != b {
                jobs.push((o, p::u16_table_bytes(b)));
            }
        }
        if new.mt_time != old.mt_time {
            jobs.push((op::MT_TIME, new.mt_time.clone()));
        }
        if self.info.top_deadzone && new.top_dz != old.top_dz {
            jobs.push((op::TOP_DZ, new.top_dz.clone()));
        }
        if new.switch_type != old.switch_type {
            jobs.push((op::SWITCH_TYPE, new.switch_type.clone()));
        }

        // Per-key follow-ups (same as the Akko driver): DKS trigger modes and Snap partners.
        let mut singles: Vec<(u8, u8, Vec<u8>)> = Vec::new();
        if new.dks_modes != old.dks_modes {
            for s in 0..SLOTS as u8 {
                if new.key_mode(s) == p::mode::DKS {
                    let v: Vec<u8> = (0..4).map(|g| new.dks_modes[g * SLOTS + s as usize]).collect();
                    singles.push((op::DKS_MODES_SINGLE, s, v));
                }
            }
        }
        // The firmware ignores bulk writes to the Snap partner table (tested on a
        // RAY68): write every changed partner one key at a time. 255 = no partner.
        for s in 0..SLOTS {
            if new.snap[s] != old.snap[s] {
                singles.push((op::SNAP, s as u8, vec![new.snap[s]]));
            }
        }

        let n = jobs.len();
        for (i, (table, data)) in jobs.iter().enumerate() {
            let commit = i == n - 1 && singles.is_empty();
            self.send_all(&p::mag_bulk_frames(*table, data, commit))?;
        }
        for (i, (o, slot, v)) in singles.iter().enumerate() {
            self.send(&p::mag_single(*o, *slot, i == singles.len() - 1, v))?;
        }
        if n + singles.len() > 0 {
            self.commit_wait();
            self.commit_wait();
        }
        Ok(n + singles.len())
    }

    // ---------- key maps ----------

    pub fn read_keymap(&mut self, layer: u8) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        for page in 0..8 {
            out.extend_from_slice(&self.query(&p::keymatrix_get(layer, page))?);
        }
        Ok(out)
    }

    pub fn write_keymap(&self, layer: u8, old: &[u8], new: &[u8]) -> Result<usize> {
        let changed: Vec<u8> = (0..SLOTS as u8)
            .filter(|&s| {
                let i = s as usize * 4;
                old[i..i + 4] != new[i..i + 4]
            })
            .collect();
        if changed.is_empty() {
            return Ok(0);
        }
        if changed.len() <= 8 {
            for s in &changed {
                let i = *s as usize * 4;
                self.send(&p::keymatrix_single(layer, *s, [new[i], new[i + 1], new[i + 2], new[i + 3]]))?;
                self.commit_wait();
            }
        } else {
            self.send_all(&p::keymatrix_bulk_frames(layer, new))?;
            self.commit_wait();
        }
        Ok(changed.len())
    }

    pub fn read_fn_map(&mut self, fn_layer: u8) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        for page in 0..8 {
            out.extend_from_slice(&self.query(&p::fn_get(0, fn_layer, page))?);
        }
        Ok(out)
    }

    pub fn write_fn_map(&self, fn_layer: u8, old: &[u8], new: &[u8]) -> Result<usize> {
        let changed: Vec<u8> = (0..SLOTS as u8)
            .filter(|&s| {
                let i = s as usize * 4;
                old[i..i + 4] != new[i..i + 4]
            })
            .collect();
        if changed.is_empty() {
            return Ok(0);
        }
        if changed.len() <= 8 {
            for s in &changed {
                let i = *s as usize * 4;
                self.send(&p::fn_single(0, fn_layer, *s, [new[i], new[i + 1], new[i + 2], new[i + 3]]))?;
                self.commit_wait();
            }
        } else {
            self.send_all(&p::fn_bulk_frames(0, fn_layer, new))?;
            self.commit_wait();
        }
        Ok(changed.len())
    }

    /// Switch to `layer` and read everything that belongs to it.
/// Makes the Snap pairs of each target layer exactly `pairs`. Other Snap
    /// pairs there are removed; keys in DKS / mod-tap / toggle mode are skipped.
    /// Leaves the keyboard on the last target layer.
    pub fn copy_snap(&mut self, pairs: &[(u8, u8)], targets: &[u8]) -> Result<SnapCopy> {
        use crate::protocol::mode;
        let keys: std::collections::BTreeSet<u8> = pairs.iter().flat_map(|&(a, b)| [a, b]).collect();
        let mut r = SnapCopy::default();
        for &l in targets {
            let old = self.read_layer(l)?;
            let mut new = old.magnet.clone();
            for s in 0..SLOTS as u8 {
                if new.key_mode(s) == mode::SNAP && !keys.contains(&s) {
                    new.mode[s as usize] &= mode::RT_FLAG;
                    new.snap[s as usize] = 0xFF;
                }
            }
            for &(a, b) in pairs {
                if [a, b].iter().any(|&s| !matches!(new.key_mode(s), mode::NORMAL | mode::SNAP)) {
                    r.skipped += 1;
                    continue;
                }
                for (x, y) in [(a, b), (b, a)] {
                    new.mode[x as usize] = (new.mode[x as usize] & mode::RT_FLAG) | mode::SNAP;
                    new.snap[x as usize] = y;
                }
            }
            if new == old.magnet {
                r.same.push(l);
                continue;
            }
            self.write_magnet(&old.magnet, &new)?;
            let back = self.read_layer(l)?;
            if back.magnet == new.rescaled(back.magnet.step) {
                r.written.push(l);
            } else {
                r.bad.push(l);
            }
        }
        Ok(r)
    }

    pub fn read_layer(&mut self, layer: u8) -> Result<LayerData> {
        self.ensure_layer(layer)?;
        let magnet = self.read_magnet()?;
        let keymap = self.read_keymap(layer)?;
        Ok(LayerData { layer, magnet, keymap })
    }

    // ---------- macros ----------

    pub fn read_macro(&mut self, idx: u8) -> Result<Macro> {
        Ok(p::decode_macro(&self.read_macro_raw(idx)?))
    }

    pub fn read_macro_raw(&mut self, idx: u8) -> Result<Vec<u8>> {
        let mut buf = Vec::new();
        for page in 0..4 {
            let r = self.query(&p::macro_get(idx, page))?;
            buf.extend_from_slice(&r);
            if r.windows(4).any(|w| w == [0, 0, 0, 0]) {
                break;
            }
        }
        Ok(buf)
    }

    pub fn write_macro(&self, idx: u8, m: &Macro) -> Result<()> {
        let bytes = p::encode_macro_bytes(m).map_err(|e| anyhow!(e))?;
        let mut buf = [0u8; 256];
        buf[..bytes.len()].copy_from_slice(&bytes);
        self.send_all(&p::macro_frames(idx, &buf, bytes.len()))?;
        self.commit_wait();
        Ok(())
    }

    // ---------- per-key colors ----------

    pub fn read_picture(&mut self, idx: u8) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        for page in 0..6 {
            out.extend_from_slice(&self.query(&p::picture_get(idx, page))?);
        }
        Ok(out)
    }

    pub fn write_picture(&self, idx: u8, rgb: &[u8]) -> Result<()> {
        self.send_all(&p::picture_frames(idx, rgb))?;
        self.commit_wait();
        Ok(())
    }

    // ---------- live view, calibration, reset ----------

    pub fn read_live_travel(&mut self) -> Result<Vec<u16>> {
        let mut out = Vec::new();
        for page in 0..4 {
            out.extend_from_slice(&self.query(&p::mag_get(op::LIVE_TRAVEL, page))?);
        }
        Ok(p::bytes_to_u16(&out)[..SLOTS].to_vec())
    }

    pub fn set_live_report(&self, on: bool) -> Result<()> {
        self.send(&p::simple(cmd::SET_MAG_REPORT, on as u8))?;
        self.commit_wait();
        Ok(())
    }

    /// Step 1 of calibration: record the rest position (keys untouched).
    pub fn calibrate_rest(&self) -> Result<()> {
        self.send(&p::simple(cmd::SET_CAL_MIN, 1))?;
        sleep(Duration::from_millis(2000));
        self.send(&p::simple(cmd::SET_CAL_MIN, 0))?;
        self.commit_wait();
        self.send(&p::simple(cmd::SET_CAL_MAX, 1))?;
        self.commit_wait();
        Ok(())
    }

    /// Step 2: after every key was pressed to the bottom, save.
    pub fn calibrate_finish(&self) -> Result<()> {
        self.send(&p::simple(cmd::SET_CAL_MAX, 0))?;
        self.commit_wait();
        Ok(())
    }

    pub fn factory_reset(&self) -> Result<()> {
        self.send(&p::frame(&[cmd::RESET], p::Checksum::Bit7))?;
        sleep(Duration::from_millis(2000));
        Ok(())
    }
}
