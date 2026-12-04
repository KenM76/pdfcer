# pdfcer-vector

Content decomposition for pdfcer: a page's or form XObject's content stream
read as path, image and text objects, each with its paint state, clip, dash
and transparency. The read side every vector edit, hit test, table detector
and exporter builds on. `pdfcer-core` re-exports `decompose` as
`pdfcer_core::vector::decompose`.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
