# pdfcer-threed

Embedded 3D artwork for pdfcer: find the models a PDF carries in `/3D` and
`/RichMedia` annotations, extract their U3D / PRC / STEP bytes unchanged, read
saved views, lighting, render modes and measurements, build the dictionaries
the editing verbs write, and draw the default poster from a PRC model (the
`3d` feature, on by default). `pdfcer-core` re-exports it as
`pdfcer_core::threed`, and its edit session holds the verbs that write.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
