# supernote_ink

Draws with the pen of a Supernote Nomad without the note app: reads the pen from `/dev/input` and
writes straight into the ink layer of the e-ink display, `/dev/ebc`. A position is in the layer
about 0.3 ms after the pen reports it, and looks as immediate as the handwriting of the tablet
itself.

```rust
let mut ink = Ink::open()?;
let mut pen = Pen::open()?;
let mut samples = Vec::new();

loop {
    samples.clear();
    pen.read(Duration::from_millis(100), &mut samples)?;
    ink.draw(&samples);
}
```

Works from an adb shell and from plugins. Plugins have to block the ink of the tablet meanwhile,
with `HandWriteClient.sendWritable(false)` once per second, and allow it again afterwards.

**The driver does not check what it gets: a bad request restarts the tablet.** `Layer` only sends
what is known to work, so do not go around it. Never draw as soon as a plugin starts either, or a
crash repeats at every boot.

## Limits

- Ink is only shown, not saved. While a note is open, the note app empties the layer 3 seconds after
  the pen has moved away. Apps have to draw finished strokes themselves before that.
- Only black. The eraser end is reported but untested.
- Positions are those of the panel: turned by 180 degrees from the screen in the landscape
  orientation it was tested in.
- Made for the 1872x1404 panel of the Nomad with Chauvet `E103.2612031001`; others are refused.

## Try it

`scripts/draw.nu test` shows a line for a second, `scripts/draw.nu 30` follows the pen for 30
seconds.

## License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), whichever you prefer.
