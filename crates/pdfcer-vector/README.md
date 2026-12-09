# pdfcer-vector

Vector objects for pdfcer: a page's or form XObject's content stream read as
path, image and text objects, each with its paint state, clip, dash and
transparency; point and marquee hit testing; snapping and line picks; thin-bar
centrelines; the object clipboard format; and pure planners for node, path,
text-run, transform, paint, layer, group and restack edits, each returning the
new content bytes. The read side every vector edit, hit test, table detector
and exporter builds on.
`pdfcer-core` re-exports this crate as `pdfcer_core::vector` and applies the
plans inside its edit session, so undo, save and the dirty set stay there.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
