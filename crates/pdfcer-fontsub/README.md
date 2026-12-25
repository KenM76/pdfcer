# pdfcer-fontsub

Font embedding and unembedding plans for pdfcer: find the fonts a PDF
references but does not carry and plan embedding a supplied program for each
(`font_embed_missing`), or plan removing embedded programs a reader can
substitute (`font_unembed`). Every plan names each font it refuses and why,
and nothing here changes a document; `pdfcer-core`'s edit session executes a
plan through its command log. `pdfcer-core` re-exports both modules at
`pdfcer_fontsub::font_embed_missing` and `pdfcer_fontsub::font_unembed`.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
