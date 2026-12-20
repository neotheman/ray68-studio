# Akko RAY68 HID protocol

Worked out from the Akko Cloud Driver (web.akkogear.com, 2026-12-21). The protocol class is `8b4d8711.js` (base class `ot`), the RAY68 subclass `u0` is in `4127feb6.js`, and the framing is in `db09bebc.js` (class `ew`). Each part was checked against real traffic from the user's keyboard, logged by hooking WebHID.

## Device
- USB VID `0x3151`, PID `0x5029` (wired). The driver's table also lists PID `0x5030` for device id 2924.
- Device id 2924, internal name `ry5088_k0026_8k_dm`, firmware V503. 4 layers ("onboard profiles" 0–3).
- Config interface: usage page `0xFFFF`, usage `0x0002`, feature report ID 0, 64 bytes.
- Other interfaces: keyboard and consumer (usage page `0x0C`, input report 3), and vendor `0xFFFF`/`0x0001` (input report 5, notifications).

## Framing
- Every command is a 64-byte feature report with ID 0. Pad it with zeros.
- **Checksum "Bit7"** (almost all commands): `buf[7] = 0xFF - (sum(buf[0..7]) & 0xFF)`.
- **Checksum "Bit8"** (only LED param commands 0x07 and 0x08): `buf[8] = 0xFF - (sum(buf[0..8]) & 0xFF)`.
- **Read** = send the command, wait about 10 ms, then get the feature report (ID 0, 64 bytes).
  - Simple getters (0x83, 0x84, 0x87, 0x88, 0x89, 0x91, …) reply by echoing the 8-byte header, with values in bytes 1–7 or 8+.
  - Table reads (0xE5, 0x8A, 0x90, 0x8B, 0x8C) reply with 64 bytes of pure data.
- After a write, the driver waits about 100 ms ("vendorSleep").
- Bit 7 of the command byte means "get": `0x03` set report rate ↔ `0x83` get, `0x65` set magnetism ↔ `0xE5` get.

## Units
Travel unit = mm × `step`. `step` comes from the USB version, read with `0x8F` (`ver = reply[8]<<8 | reply[7]`):

| USB version | step | Resolution |
|---|---|---|
| ≥ 1280 | 200 | 0.005 mm (RAY68 V503) |
| 768–1279 | 100 | 0.01 mm |
| otherwise | 10 | 0.1 mm |

Top deadzone is supported when the USB version is ≥ 1024.

## Simple commands
| Set | Get | Bytes (set) | Notes |
|---|---|---|---|
| 0x01 | — | `[01]` | Factory reset. Wait 2 s. |
| 0x03 | 0x83 | `[03, 0, idx]` | Polling: 0=8000, 1=4000, 2=2000, 3=1000, 4=500, 5=250, 6=125 Hz. Get: `reply[2]`. |
| 0x04 | 0x84 | `[04, layer]` | Active layer 0–3. Get: `reply[1]`. |
| 0x06 | 0x86 | `[06, ms]` | Debounce. Get: `reply[1]`. |
| 0x07 | 0x87 | see Lighting | Main lighting. Bit8 checksum on set. |
| 0x08 | 0x88 | see Lighting | Side light. Bit8 checksum on set. |
| 0x09 | 0x89 | `[09, 0, fnIndex, falseTouch, rtStab/25, wasdSwap]` | Get: `[_, system(0 win,1 mac,2 ios,3 android), fnIndex, falseTouch, rtStab/25, wasdSwap]`. |
| 0x11 | 0x91 | u16 LE at 8,10,12,14 | Sleep: BT, 2.4G, deep BT, deep 2.4G, in seconds. |
| 0x17 | 0x97 | `[17, on]` | "Auto OS" setting. |
| 0x1B | — | `[1B, on]` | Live magnetism report stream on/off. |
| 0x1C | — | `[1C, on]` | Calibration: minimum (rest) position. |
| 0x1E | — | `[1E, on]` | Calibration: maximum (bottom) position. |
| — | 0x85 | | LED on/off (power save). `reply[1]`. |
| — | 0x8F | | USB version (`[8]<<8|[7]`). Also the device id (u32 LE at 1..5). |

## Per-key magnetism tables (0x65 set / 0xE5 get)
Get: `[E5, op, 1, page]`. The reply is 64 data bytes. u16 tables use 4 pages (128 keys × u16 LE); byte tables use 2 pages (128 × u8).

| op | Size | Meaning |
|---|---|---|
| 0 | u16 | Actuation travel ("触发行程") |
| 1 | u16 | Release (lift) travel, used when RT is off |
| 2 | u16 | RT press sensitivity |
| 3 | u16 | RT release sensitivity |
| 4 | u16 | DKS dynamic travel start |
| 5 | u8 | MT (mod-tap) hold time / 10 ms |
| 6 | u16 | Bottom deadzone |
| 7 | u8 | Key mode: low 7 bits 0=normal, 2=DKS, 3=MT, 4=TGL hold, 5=TGL dots, 7=Snap (SOCD). Bit 7 = Rapid Trigger (continuous). |
| 8 | 4 bytes | DKS trigger modes (single-key write only) |
| 9 | u8 | Snap partner: matrix index of the paired key |
| 10 | 4×128 | DKS trigger table (read 8 pages) |
| 251 (0xFB) | u8 | Top deadzone |
| 252 (0xFC) | u8 | Switch type (0 = 高特, shown as "星耀" for RAY68) |
| 254 (0xFE) | u16 | Live key travel (for calibration / live view) |
| 255 (0xFF) | u16 | Live press "dynamic" value |

- **Bulk set:** `[65, op, 1, page, isLast, 0, 0, chk] + 56 data bytes`. u16 tables take 5 pages (256 bytes) and byte tables 3 pages. Set `isLast = 1` only on the last page of the last table in a batch; that is when the firmware commits.
- **Single-key set:** `[65, op, 0, keyIdx, isLast, 0, 0, chk] + value bytes` (u16 LE, or 1 byte, or 4 bytes for op 8).
- **Snap pair (A↔D):** set mode 7 (|0x80 if RT) on both keys, then op 9 on A = idx(D) and op 9 on D = idx(A). isLast goes on the final message.

## Key matrix (remaps): 0x0A set / 0x8A get
- 128 slots × 4 bytes. RAY68 slot → key is in `src/layout.rs`.
- Get: `[8A, layer, 0xFF, page(0..7), sub]`. The reply is 64 data bytes.
- Bulk set: `[0A, layer, 0xFF, page, len, isLast, sub, chk] + 56 bytes`. 10 pages; `len` = 56, and 8 on the last page.
- Single set: `[0A, layer, slot, 0, 0, 1, sub, chk, a, b, c, d]`.

Fn layer:
- Get: `[90, fnSys(0 win), layer, 0xFF, page]`.
- Bulk set: `[10, fnSys, layer, 0xFF, page, len(56, 0 on page 9), isLast(page 9)] + 56 bytes`.
- Single set: `[10, fnSys, layer, slot, 0,0,0, chk, a,b,c,d]`.

Action codes (4 bytes):
- `[0, k1, k2, k3]`: key or combo of up to three HID usages (single key = `[0,0,key,0]`; Win+L = `[0,0,227,15]`; Ctrl+Shift+Esc = `[0,224,225,41]`).
- `[0,0,0,0]` or `[0,0,3,0]`: disabled.
- `[1,0,240..248,x]`: mouse (240 L, 241 R, 242 M, 243 back, 244 fwd, 245/246/247/248 wheel/axes).
- `[2,0,129/130/131,0]`: system power, sleep, wake.
- `[3, 0, lo, hi]`: consumer usage. Examples: 0xE2 mute, 0xE9 vol+, 0xEA vol−, 0xCD play/pause, 0xB5 next, 0xB6 prev, 0x192 calculator.
- `[8,0,n,x]`: profile/layer actions (1 next, 2 previous, 3 loop, 4 go to layer x).
- `[9, mode, macroIdx, 0]`: macro (mode 0 repeat N times, 1 toggle on/off, 2 repeat while held).
- `[10,1,0,0]`: Fn. `[10,1,1,0]`: right Fn.
- `[13, …]`: lighting functions. `[14, …]`: board functions.
- `[24, key1, key2, time/10]`: mod-tap.

## Macros: 0x0B set / 0x8B get
- Buffer of 256 bytes: `u16 LE repeatCount`, then events, terminated by 4 zero bytes.
- Key/mouse-button event: `[code, (delay ≤ 127 ? delay | (down ? 0x80 : 0) : (down ? 0x80 : 0)), (delay > 127 ? lo, hi)]`. Mouse buttons use codes 240–244.
- Mouse move: `[249, delay ≤ 127 ? delay : 0, dx, dy, (delay > 127 ? lo, hi)]`.
- Set: `[0B, idx, page, 56, isLast, 0, 0, chk] + 56 bytes`, only for pages that contain data.
- Get: `[8B, idx, page]` for pages 0–3. Stop at the first page that contains 4 consecutive zero bytes.

## Lighting
Set main: `[07, effect, MAXSPEED - speed, bright, opt, r, g, b, chk8]`. RAY68 `MAXSPEED = 3`, brightness 0–4.
- `opt = option << 4 | (rainbow ? 7 : 8)` (RAY68 class `k`: DAZZLE=7, NORMAL=8; the base class has them the other way round). Low nibble 0–6 = preset colors red, green, blue, orange #FF5500, purple #7700FF, yellow, white.
- User picture: `opt = option << 4`.
- Music modes: `opt = option << 4 | (dazzle ? 0 : 4)`.
- Screen color: `opt = 0`.
- White `0xFFFFFF` is sent as `0xFAFFFA`.
- Get `0x87` returns the same layout.

Effect ids: 0 Off, 1 AlwaysOn, 2 Breath, 3 Neon, 4 Wave, 5 Ripple, 6 Raindrop, 7 Snake, 8 PressAction, 9 Converge, 10 SineWave, 11 Kaleidoscope, 12 LineWave, 13 UserPicture, 14 Laser, 15 CircleWave, 16 Dazzling, 17 RainDown, 18 Meteor, 19 PressActionOff, 20 MusicFollow3, 21 ScreenColor, 22 MusicFollow2, 23 Train, 24 Fireworks, 25 UserColor.

RAY68 supports: AlwaysOn, Breath, Meteor, Ripple, Train, RainDown, Converge, Snake (Z/loop), Neon, Wave (down/up = option 2/3), Raindrop, PressAction, SineWave, Kaleidoscope (out/in), LineWave, Laser, CircleWave (ccw/cw), Dazzling, PressActionOff, Fireworks (right/left), UserPicture (1–5), MusicFollow2 (3 options), ScreenColor.

Side light: `[08, mode, MAXSPEED - speed, bright, opt, r, g, b, chk8]`. Modes: 0 Off, 1 AlwaysOn, 2 Breath, 3 Neon, 4 Wave, 5 Snake, 6 Music.

Per-key colors (user picture):
- Set: `[0C, pic, 0xFF, page(0..6), len(56; 42 on page 6), isLast(page 6)] + 56 bytes`. Data is RGB × matrix slot.
- Get: `[8C, pic, 0xFF, page(0..5)]`.

## Example: one keyboard's settings, read on 2026-12-21
- Polling `03` (1000 Hz).
- KB option all 0: FalseTouch off, RT Stab 0, WASD swap off.
- Sleep: 120 s / 120 s / 780 s / 120 s.
- Light: `87 01 02 01 08 26 c5 95` = AlwaysOn, speed 1, brightness 1, dazzle flag, color #26C595.
- Side light: `88 00 03 00 05 fa ff fa`.
