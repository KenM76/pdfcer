# pdfcer-prepress

Print production for pdfcer: the inks a document names, the PDF/X level and
output intent it claims, the colour-use content walk, and the plans behind the
colour rewrites (spot to process, ink aliasing, convert colours).
`pdfcer-core` re-exports it as `pdfcer_core::prepress`, and its edit session
applies the plans.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
