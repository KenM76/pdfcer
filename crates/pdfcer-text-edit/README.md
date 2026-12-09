# pdfcer-text-edit

Text editing for pdfcer: the editable text model (runs, lines, blocks,
recognised paragraphs and table cells), find-and-replace inside a page's own
content, adding new text and placing a text file as pages, restyling (size,
colour, font family, spacing, render mode, script position), within-block
reflow, and the font work those edits need — subset extension, sibling and
fallback fonts, synthesised styles. Every edit is a pure planner over a
document view plus a one-shot incremental save.
`pdfcer-core` re-exports this crate as `text_edit` and adds the edit-session
verbs (undo-able text commands, layers, hand signatures) and the decorated
`set_format`.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
