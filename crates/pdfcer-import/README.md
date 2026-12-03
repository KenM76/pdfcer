# pdfcer-import

Content import for pdfcer: the `/DCTDecode` (JPEG) encoder and the raster
image (PNG, JPEG, GIF, BMP, TIFF, optionally JPEG XL), EMF and SVG (`svg`
feature) importers. Each turns file bytes into PDF objects; placing them on a
page is `pdfcer-core`'s job, and it re-exports every module at its old path.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
