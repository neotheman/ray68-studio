# RAY68 Studio

A fast, native Windows app for the Akko RAY68 magnetic (Hall effect) keyboard, as an alternative to the Akko web driver. The focus is **Snap Keys (SOCD)** for counter-strafing, plus Rapid Trigger, remapping and lighting. It's written in Rust (egui + hidapi) and talks to the keyboard directly over USB HID. No browser, account or internet connection is needed.

![RAY68 Studio, Snap Keys page](screenshot.jpg)

> Unofficial. This project is not affiliated with or endorsed by Akko. It was tested on one RAY68 with firmware 1283. Use it at your own risk, and save your layers to the Library before making big changes.

## Install
1. Download `RAY68 Studio.exe` from the Releases page, or build it yourself (see Development).
2. Run it. To also get a desktop shortcut and an install in `%LOCALAPPDATA%\Programs`, put the exe next to `install.ps1` and run:
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\install.ps1
   ```

Close the Akko web driver first, because only one program should talk to the keyboard at a time.

## What it does
- **Snap Keys (SOCD)**, the first page: click two keys to pair them. Each pair gets its own color and an animated link on the keyboard. There are one-click pairs (A↔D, W↔S, ←↔→), a "Copy pairs to all layers" button, and a live "Try it" panel that shows both keys' travel while you hold them.
- **Performance**: per-key actuation and release points, Rapid Trigger with its press and release sensitivity, and top and bottom deadzones. You can select several keys at once and edit them together.
- **Remap & Fn**: assign keys, combos of up to 3 keys, media and system functions, layer switching, mouse buttons and macro bindings. Works on the main layer and the Fn layer.
- **Lighting**: main effects, side light and per-key color pictures 1–5.
- **Settings**: polling rate (125–8000 Hz), FalseTouch Guard, RT stability, WASD/arrow swap, debounce and calibration. Factory reset is here too.
- **Library**: save a layer under a name, load it into any layer, and import or export JSON files. Files are stored in `%APPDATA%\RAY68 Studio\data\configs`.
- **Live view**: shows how far each key is pressed, in real time, plus the deepest press.

Changes are drafts until you click **Apply** on the bar that slides up at the bottom. After writing, the app reads everything back from the keyboard and tells you whether it matches.

## Design and speed
- Dark theme with Segoe UI and Windows' own icon font, rounded cards, animated sidebar and layer highlights, page fade-ins, key hover and click ripples, toast messages and a sliding save bar.
- It plugs and plays: while no keyboard is found, it retries every 3 seconds.
- Keyboard reads are about 3× faster than the Akko driver's timing: a full layer read takes 0.9 s instead of 2.7 s, with identical data in testing. Writes keep the driver's timing.
- It uses no CPU when idle, because animations only run while something is moving. The release exe is 11.6 MB.

## Command line
- `--dump`: read-only. Prints device info, the global settings and the active layer.
- `--backup`: saves all four layers to the Library, then returns the keyboard to the layer it started on.
- `--selftest`: hardware write test. It only touches spare Layer 4: it writes test values, verifies them, copies Layer 1's Snap pairs onto Layer 4, restores the original bytes and checks that Layer 1 is unchanged.
- `--macros`: read-only. Prints the raw start of each macro slot.

## Known limits
- **Saving macros is off.** This firmware (1283) ignored macro writes in testing, even with the exact frames the Akko driver sends and with a key bound to the macro. Reading macros and binding them to keys both work.
- **Advanced key modes** (DKS, mod-tap, toggle) are shown and kept as they are, but can't be edited here. "Make normal" turns them off.
- The Fn layer is edited for Windows mode (fn system 0, Fn layer 0).

## Development
Needs Rust 1.85 or newer (edition 2024) on Windows with the MSVC toolchain.

```powershell
cargo build --release
cargo test
```

`cargo test` runs 48 unit tests (frames, checksums, macros, layout, model) and needs no keyboard. The USB protocol notes are in [PROTOCOL.md](PROTOCOL.md). If the MSVC linker fails because the path is too long, set a short `CARGO_TARGET_DIR`.

## License
MIT. See [LICENSE](LICENSE).
