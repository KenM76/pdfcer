# pdfcer-pdfa-convert

PDF/A conversion for pdfcer: the options (`PdfaConversion`), engines
(`PdfaEngines`) and report (`PdfaConversionReport`) of converting a document
to a PDF/A level, and `convert_to_pdfa_using`, which runs the conversion steps
of a `PdfaHost` and settles the claim. `pdfcer-core`'s edit session implements
`PdfaHost` and re-exports these items at their old paths
(`pdfcer_core::preflight::PdfaConversion` and the `EditSession::convert_to_pdfa`
verbs).

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
