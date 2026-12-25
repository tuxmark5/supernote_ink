# supernote_ink

Low-latency pen ink for a Supernote Nomad. Follow `STYLE.md`. Everything here was worked out from
`com.ratta.drawpath` (`librecgnition.so`), the app that draws the handwriting; nothing is documented.

## Layout

- `layer.rs`: `/dev/ebc`, the only file that talks to its driver. `rect.rs`: areas that are always valid.
- `pen.rs`: the input device. `brush.rs`: which pixels a line covers.
- `refresher.rs`: asks for refreshes on a thread. `ink.rs`: puts it all together.

## The driver

- The buffer has three layers of 1872x1404 bytes: the page, the ink (`0x90` empty, `0` black) and one that
  looked the same as the page. Screenshots do not show the ink.
- `DISPLAY_AREA` takes left, top, right, bottom, the offset of the layer (`i32` each), mode and flags (a
  byte each). **It writes into the request** (left became `i32::MIN`) and does not check it. Sending one twice
  crashed the kernel in `htfy_ebc_get_du_auto_lcd_data0_locked`: always build a new one.
- Another call, `0x48545801` with `0x12345601, 0x88, 0x90`, seems to empty the ink layer. Not used here.
- The note app empties the whole layer 3 s after the pen has left the range in which it is detected; coming
  back earlier stops that (`updateDelayed` in `NotePresenter`). It also does after undo, page turns, two-finger
  swipes and the like. It asks `drawpath` for that (`sendSyncBackgroundBuffMayBeLostTrail`, message 6), which
  overwrites the memory: the driver logs nothing, but logcat has "laohuang buffer sync". By then the note app
  has drawn the strokes on the page itself.
- Do not use other refresh modes without asking: `FA2` (6) left ghosts that took many full refreshes to go.

## Experiments

From the adb shell first, then in a plugin on a button press, **never when a plugin starts**: a crash then
repeats at every boot. The way out of that is `adb shell am force-stop com.ratta.supernote.pluginhost`, over and
over while it boots, then installing a good plugin. `adb shell dumpsys dropbox --print` has the kernel log of
the crash (`SYSTEM_LAST_KMSG`).

Plugins run as `system_app`, which may use both devices. `~/code/rust/supernote_snap` shows how to build one.

## Checks

`cargo fmt --check`, `cargo clippy --all-targets`, `cargo test`, then `scripts/draw.nu test`.
