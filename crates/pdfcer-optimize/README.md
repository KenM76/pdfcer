# pdfcer-optimize

File-size tooling for pdfcer: the space audit, which attributes every byte of
a PDF to a content category (images, fonts, content streams, structure,
metadata, unreferenced objects) and reports image resolution.
`pdfcer-core` re-exports `space_audit` at its old path.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
