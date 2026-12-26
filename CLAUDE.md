# supernote_ink

Low-latency pen ink for a Supernote Nomad. Follow `STYLE.md`. Everything here was worked out from
`com.ratta.drawpath` (`librecgnition.so`), the app that draws the handwriting; nothing is
documented.

## Layout

- `layer.rs`: `/dev/ebc`, the only file that talks to its driver. `rect.rs`: areas that are always
  valid.
- `pen.rs`: the input device. `brush.rs`: which pixels a line covers.
- `refresher.rs`: asks for refreshes on a thread. `ink.rs`: puts it all together.
- `picture.rs`: something opaque in the ink, such as a popover, until an app shows the same.

## The driver

- The buffer has three layers of 1872x1404 bytes: the page (4 bits per pixel), the ink (`0x90`
  empty, `0` black, 8 bits otherwise) and what the panel shows, which follows a refresh within
  100-200 ms. Screenshots do not have the ink, so that third layer is the way to check things
  without somebody looking. It lacks parts of the page that were drawn in other modes, so only look
  at it where the page is white.
- Emptying the ink and repainting the page may come so close together that nothing can be redrawn
  between. Panel pixels that go black, white and black that quickly stay gray, though the memory
  says black. Hence `Layer::cover`, which has the line on the page too. The note app overwrites that
  when it draws the page.
- Emptying the ink from the outside also cancels updates that are still running (`force
  CLERA_PW_RECT` in the kernel log), in both directions: new lines stay gray or white, erased ones
  stay on the screen. Refreshes do nothing, as the driver only repaints what differs from the third
  layer, and that has them as done. It can be written too: `Layer::redo` puts the opposite there,
  and the next refresh repaints those pixels.
- Refreshing the page (offset 0) copies it to the ink layer.
- Pixels that are merely emptied are not repainted: `DISPLAY_AREA` returns 17 and old ink stays
  visible until something else refreshes that area. Hence `Layer::erase`: the gray of the page as
  ink, a refresh, then empty.
- `DISPLAY_AREA` takes left, top, right, bottom, the offset of the layer (`i32` each), mode and
  flags (a byte each). **It writes into the request** (left became `i32::MIN`) and does not check
  it. Sending one twice crashed the kernel in `htfy_ebc_get_du_auto_lcd_data0_locked`: always build
  a new one.
- Another call, `0x48545801` with `0x12345601, 0x88, 0x90`, seems to empty the ink layer. Not used
  here.
- The note app empties the whole layer 3 s after the pen has left the range in which it is detected;
  coming back earlier stops that (`updateDelayed` in `NotePresenter`). It also does after undo, page
  turns, two-finger swipes and the like. It asks `drawpath` for that
  (`sendSyncBackgroundBuffMayBeLostTrail`, message 6), which overwrites the memory: the driver logs
  nothing, but logcat has "laohuang buffer sync". By then the note app has drawn the strokes on the
  page itself.
- Do not use other refresh modes without asking: `FA2` (6) left ghosts that took many full refreshes
  to go.

## The pen

`BTN_TOUCH` can get stuck: seen set for minutes with the pen away and `ABS_PRESSURE` 0, so that
hovering drew. `pen.rs` only goes by the pressure. `adb shell getevent -lp` marks buttons that are
set with a `*`.

## Experiments

From the adb shell first, then in a plugin on a button press, **never when a plugin starts**: a
crash then repeats at every boot. The way out of that is `adb shell am force-stop
com.ratta.supernote.pluginhost`, over and over while it boots, then installing a good plugin. `adb
shell dumpsys dropbox --print` has the kernel log of the crash (`SYSTEM_LAST_KMSG`).

Plugins run as `system_app`, which may use both devices. The plugin host has checks of its own on
top (`PluginSec: DENY` in logcat): it refused to list `/dev/input`, but not to open the devices in
it. So a test from the shell is not enough. `~/code/rust/supernote_snap` shows how to build one.

## Checks

`cargo fmt --check`, `cargo clippy --all-targets`, `cargo test`, then `scripts/draw.nu test`.
