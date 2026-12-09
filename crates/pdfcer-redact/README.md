# pdfcer-redact

Redaction for pdfcer: applying `/Redact` marks truly removes the covered
content (ISO 32000-1 §12.5.6.23) rather than hiding it. Text, images, vector
paths and form XObjects under a mark are cut; object streams holding an edited
object are decomposed so no earlier value survives; strings elsewhere in the
file are swept; and the output is searched again for the redacted text. Every
carrier that cannot be scrubbed is reported, never left silently.
`pdfcer-core` re-exports the crate as `pdfcer_core::redact`, and its edit
session marks, previews and applies redactions through it.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
