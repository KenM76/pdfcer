# pdfcer-region

Region export for pdfcer: `extract_region` cuts a rectangle of one page into a
one-page PDF that looks as the viewer showed it, with everything outside
destroyed. `pdfcer-core`'s edit session implements `RegionHost` and re-exports
these items at their old paths (`pdfcer_core::pageops::region`).

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
