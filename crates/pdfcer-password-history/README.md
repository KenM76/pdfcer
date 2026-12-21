# pdfcer-password-history

Finds password-field values (`/Ff` bit 14, ISO 32000-1 §12.7.4.3 Table 228)
that an earlier revision of an incrementally saved file still stores
(§7.5.6: an update appends and never removes). It reports the field name and
revision index, never the value.

## Public surface

- `scan_stored_password_values(bytes, open) -> PasswordValueScan` — the entry
  point. `open` turns a revision prefix into a `Document` (the caller supplies
  its own opener, so the crate stays free of decryption policy).
- `PasswordValueScan` (`revisions`, `unreadable_revisions`, `stored`,
  `in_latest()`, `in_superseded()`) and `StoredPasswordValue`.
- `revision_ends(bytes) -> Vec<usize>` — the `%%EOF` revision boundaries;
  `pdfcer-attach` uses it for the earlier-revisions metadata item.
- `MAX_REVISIONS` (1024) — revisions beyond it are counted in
  `unreadable_revisions`, so a flood of `%%EOF` markers costs bounded work.

Everything else is private. `#![forbid(unsafe_code)]`; the engine panic lints
(including `arithmetic_side_effects`) are denied.

## Dependencies

`pdfcer-model` (Document) and `pdfcer-forms` (the AcroForm reader). Nothing
else; no GUI, platform or network crate.
