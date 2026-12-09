# pdfcer-optimize

File-size tooling for pdfcer: optimize settings, presets and profiles; the
per-stream plan (image resampling and re-encoding, content compaction, font
re-subsetting, metadata discards, link and bookmark clean-up); the version
floor a document's content needs; and the space audit, which attributes every
byte of a PDF to a content category and reports image resolution.
`pdfcer-core` re-exports this crate as `optimize` and adds the edit-session
verbs that plan, apply and save an optimization.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
