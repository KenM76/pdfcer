# pdfcer-dimension

ce dimensions for pdfcer: measurement annotations pdfcer authors (linear,
angular, radial, perimeter, area), their named groups with per-group scale and
units, the `/Measure` interop mirror and the authoritative `/PieceInfo`
sidecar. `pdfcer-core` re-exports it as `pdfcer_core::dimension`, and its edit
session wires the authored objects into a document.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
