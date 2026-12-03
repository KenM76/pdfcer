# pdfcer-import

Content import for pdfcer: the `/DCTDecode` (JPEG) encoder, and — as the split
of `pdfcer-core` into feature crates proceeds (decision 230) — the raster
image, EMF and SVG importers. `pdfcer-core` re-exports everything from its
historical paths.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
