# pdfcer-attach

Embedded files for pdfcer: lists a PDF's document-level attachments (the
`/EmbeddedFiles` name tree) and its file-attachment annotations, reads and
extracts their bytes, and turns an untrusted embedded name into a safe file
name. Adding and removing attachments is `pdfcer-core`'s edit session, which
re-exports this crate as `pdfcer_core::attachments`.

It also holds `doc_metadata` (the inventory of removable metadata carriers),
which pdfcer-core re-exports at the same name. `password_history` re-exports
`pdfcer-password-history`; `layers`, `layer_edit` and the `verbs::layer_*`
paths re-export `pdfcer-layers`.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
