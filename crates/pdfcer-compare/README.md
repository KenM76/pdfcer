# pdfcer-compare

Document compare for pdfcer: the text of two PDFs (selected pages, in order,
as one word sequence) diffed with Myers' algorithm into inserted, deleted,
replaced and, optionally, reformatted changes, each carrying its words and
one rectangle per line on each side. Copy-restricted documents are refused.
`pdfcer-core` re-exports this crate as `pdfcer_core::compare` and adds the
verbs that mark a comparison onto an edit session as annotations.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
