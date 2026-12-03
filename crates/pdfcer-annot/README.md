# pdfcer-annot

Annotation and outline reading for pdfcer: the per-page annotation census
(`/Annots`, flags, appearance selection, optional-content visibility), the
document outline and destinations, and the small annotation value types
(device colour, border dash, text-markup quads) that every annotation-aware
module shares. Authoring annotations is `pdfcer-core`'s edit session, which
re-exports every module at its old path.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
