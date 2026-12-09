# pdfcer-settings

Persisted operator settings for pdfcer: where the settings file lives (a
`userdata` folder beside the executable, or a host-supplied directory), how
it is parsed and written, and the named presets for PDF/X, PDF/A and PDF/UA.
Each setting resolves a choice the PDF standard leaves open, with the usual
reading as its default. `pdfcer-core` re-exports this crate at
`pdfcer_core::settings`.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
