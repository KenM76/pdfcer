# pdfcer-raster

The rasterizer core of [pdfcer](https://github.com/KenM76/pdfcer): the
transparency compositor's pixel algebra and the CMYK + spot colorant buffer.

- Input: a device region's width and height (the caller decides whether it
  is a whole page or one band of it), a CMYK intent, an optional byte
  ceiling, and paints as 8-bit premultiplied `tiny_skia` pixmaps and masks
  with blend mode, overprint rules and group (isolated / knockout) state.
- Output: four process planes plus up to `MAX_SPOTS` spot planes in
  `[0, 1]` tint, read back as sRGB over white, or a refusal when the region
  is over the byte ceiling or the spot roster is full.

The crate is pure Rust, has no PDF parsing, network or GUI dependency, and
builds for `wasm32-unknown-unknown`. `pdfcer-render` re-exports it at its
old paths (`pdfcer_render::compositor`, `pdfcer_render::overprint`'s ink
pair).

Licence: MIT.
