# pdfcer-xfa

XFA forms for pdfcer: the XDP packets, the template, the data merge, the
layout engine and the page painter behind dynamic XFA forms.
`pdfcer-core` re-exports it as `pdfcer_core::xfa`, and its edit session fills
and materialises XFA fields through it; `pdfcer-render` paints XFA pages with
it.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
