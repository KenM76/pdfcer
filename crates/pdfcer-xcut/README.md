# pdfcer-xcut

Cross-cutting coverage for pdfcer: `ObjectKind` (every kind of object a
document holds), `Op` (every operation), `expect` (what each operation must do
to each kind) and `classify_annot`. `pdfcer-core` re-exports these items as
`pdfcer_core::xcut` and runs the gate tests that check them against an edit
session.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
