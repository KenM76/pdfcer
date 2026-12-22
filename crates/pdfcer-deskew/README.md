# pdfcer-deskew

Measures and corrects the skew of a placed scan image, and enlarges a placed
image's samples, over an edit session. The new samples are re-encoded in the
image's codec family (or a chosen one), written as a new image XObject, and
the placement's `Do` is repointed at it, all as one undo entry; the old
image is dropped when nothing else draws it. Re-exported by `pdfcer-core`
as `EditSession::detect_image_skew` / `deskew_image` / `upscale_image`.

## Public surface

- `DeskewHost` — what the verbs need from the session: the editable placed
  image at `(page, object)`, the page's resources, the `Do` repoint and the
  orphan drop. `pdfcer-core` implements it for `EditSession`.
- `detect_image_skew(host, page, object) -> Option<SkewEstimate>` and
  `detect_skew_of(view, image, resources)` — the measurement only.
- `deskew_image_with(host, page, object, degrees, encoding) -> ImageDeskew`
  — rotate by `degrees` (refused below `MIN_DESKEW_DEGREES`, beyond
  `MAX_SKEW_DEGREES`, or non-finite).
- `upscale_image(host, page, object, Upscale) -> ImageUpscale` — enlarge
  by the OCR upscale factor and kernel, capped at `MAX_OUTPUT_PIXELS`.
- `DeskewEncoding` (`SameFamily` default, `Flate`), `largest_image`
  (the page's scan image), `DeskewFault` (the refusals, mapped by the host
  into its own error).

`#![forbid(unsafe_code)]`; the engine panic lints are denied.

## Dependencies

`pdfcer-model`, `pdfcer-session`, `pdfcer-samples` (detection, rotation,
resampling), `pdfcer-image-codec`, `pdfcer-redact` (image decode and
rewrite), `pdfcer-vector` (placed images), `pdfcer-optimize` (predictor,
G4, JPEG quality), `pdfcer-import` (JPEG encoder), `pdfcer-ocr` (the
`Upscale` type, no engine) and `thiserror`. No GUI, platform or network
crate.
