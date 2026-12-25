# pdfcer-preflight

Preflight for pdfcer: profiles of checks run over a document in one read-only
pass (PDF/A, PDF/UA and PDF/X requirement rows, image resolution, inks,
hairlines, total area coverage, transparency, fonts), the findings and their
text and JSON reports, plus the transparency scan, the PDF/A claim reader and
the value types describing fixups. `pdfcer-core` re-exports it as
`pdfcer_core::preflight` and `pdfcer_preflight::transparency`, and its edit session
applies the fixups.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
