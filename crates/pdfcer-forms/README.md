# pdfcer-forms

The AcroForm reader for pdfcer (ISO 32000-1 §12.7): the field tree with
inheritance, each field's type, flags, value and options, its widgets with
their `/MK` appearance characteristics, border and visibility, and the
XFA-layer census. Filling, creating and flattening fields are `pdfcer-core`
edit-session commands built on this model; `pdfcer-core` re-exports the
module at `forms`.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
