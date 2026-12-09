# pdfcer-pageops

Page operations for pdfcer that build a new document: extract, merge, insert
and split, with page labels, outlines, named destinations, structure
destinations, form fields, ce dimensions and separation dictionaries carried
across; the cross-document page copier they share; page scaling plans; and
destination resolution and dangling-reference census.
`pdfcer-core` re-exports this crate as `pageops` and adds the edit-session
verbs that delete, reorder, rotate, insert and scale pages in an open document,
and the page-region export.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
