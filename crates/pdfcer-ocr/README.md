# pdfcer-ocr

OCR for pdfcer: recognised words become an invisible, selectable text layer
over an untouched scan (ISO 32000-1 §9.3.6, render mode 3). The crate holds
the engine-agnostic word model and its page-space mapping, the layer writer,
its markers, removal and refold, the conversion of a scan into editable
content, and four recognisers behind Cargo features (`ocrs`, `ocrcer`,
`paddle`, `ocr-vl`), all on by default. Model files are operator-supplied or
shipped beside the binary; nothing is downloaded. `pdfcer-core` re-exports the
crate as `pdfcer_core::ocr`, and its edit session adds and removes layers
through it.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT. The `ocrs` model weights are CC-BY-SA-4.0 and are not part of
this crate.
