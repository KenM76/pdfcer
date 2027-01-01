# pdfcer-coverage

The exact-area coverage rasteriser of
[pdfcer](https://github.com/KenM76/pdfcer): an outline becomes an 8-bit
anti-aliased coverage mask.

- Input: a mask width and height, a curve-flattening tolerance in device
  pixels, and an outline fed as move / line / quadratic / cubic / close
  segments in mask pixel coordinates (x right, y down, pixel `(i, j)`
  covering `[i, i+1) x [j, j+1)`).
- Output: one byte per pixel, `round(255 * covered area)`, filled by the
  nonzero winding rule. Where contours of differing winding share one edge
  pixel the area is the clamped sum, not the union (see the crate docs).
- Refusals: a zero-sized or overflowing mask, a non-positive tolerance, a
  non-finite or out-of-range coordinate, an output slice of the wrong length.

The crate has no dependencies, no `unsafe`, no threads, and builds for
`wasm32-unknown-unknown`. The accumulation buffer is reusable across masks.

Licence: MIT.
