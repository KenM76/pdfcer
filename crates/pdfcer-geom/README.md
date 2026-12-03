# pdfcer-geom

The 2-D affine geometry pdfcer's vector model is built on: a `Point`, a
PDF-convention affine `Matrix` (ISO 32000-1 §8.3.3), axis-aligned `Bounds`,
the device `Rgb` a paint resolves to, and the curve and rectangle helpers
content-stream operators expand into. `pdfcer-core` re-exports the module at
`vector::geometry`.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
