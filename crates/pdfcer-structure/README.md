# pdfcer-structure

Document-structure readers for pdfcer: the internal-structure inspector (the
COS object graph and the file's physical layout, rendered as text) and the
resolution of structure destinations to pages (ISO 32000-2 §12.3.2.3).
`pdfcer-core` re-exports `structure` at its old path.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
