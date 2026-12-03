# pdfcer-pagemarks

Page marks for pdfcer: Bates numbering, header and footer lines, printer's
marks (crop, bleed and registration marks, colour bars), page labels (the
`/PageLabels` number tree) and the print presets in `/ViewerPreferences`.
These are the pure types, geometry and tree codecs; stamping them onto pages
is `pdfcer-core`'s edit session, which re-exports every module at its old path.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
