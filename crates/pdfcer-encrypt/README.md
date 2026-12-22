# pdfcer-encrypt

`EncryptionSettings`, `EncryptError`, and the bodies of the three encryption
save transforms (`set_encryption`, `set_permissions`, `remove_encryption`).
`pdfcer-core` re-exports the types as `edit::EncryptionSettings` and
`edit::EncryptError` and keeps the `EditSession` verbs as thin delegators
through the `EncryptHost` trait.

- Tier: feature crate; depends on `pdfcer-model` and `pdfcer-session` only.
- AES-256 `/R` 6 only; permission bits are a request, not a lock.
- No GUI, platform or network dependencies; builds for wasm32.
