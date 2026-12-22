# pdfcer-edit-error

`EditError`, the one error type of every `pdfcer-core` `EditSession` verb, and
the `From` conversions from each feature crate's own verb error. `pdfcer-core`
re-exports it as `edit::EditError`; nothing here is reached by a different path.

- Tier: above the feature crates, below the renderer.
- Feature `signing` gates the LTV validation-material variant, mirroring core.
- No GUI, platform or network dependencies; builds for wasm32.
