# pdfcer-ocr-addons

OCR add-on folders for pdfcer: each folder carries a `pdfcer-model.txt`
manifest naming its engine, languages, licence and the SHA-256 of its files.

- `addon_manifest` parses a manifest. Paths must be relative, portable and
  free of Windows device names.
- `addons` discovers add-on folders under operator-named roots. The walk is
  bounded, never follows a link below a root, and reports what it skipped.
  It also verifies the listed files: each must be a plain file reached
  without a link, the sizes are capped, and the bytes are hashed through the
  handle that was checked.

Re-exported by `pdfcer-core` as `ocr::addons` and `ocr::addon_manifest`.
MIT licensed.
