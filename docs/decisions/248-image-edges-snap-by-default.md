# Decision 248 — an image's edges snap to the pixel grid by default; antialiased edges stay as an option

Date: 2026-12-31 (2068th filing). Pass `1003.0` (SHIPPED, `6b5e4f8f4bfd91bb5f8376f914e7c918bdf565f7`, with `abe33e5c46e47f79bc0d0cccc9bf1a13ee6ebfe4` and `ea4069db1e65efb04798ba2acff9b4f04a8b6c08`).
**Engineer's ruling** under the standing rule that two defensible answers ship as an option with a default; no operator question opened.

## Decides

1. **Default `Snapped`.** An image's edges snap to the pixel grid instead of being antialiased.
2. **`Antialiased` stays as an option.** `pdfcer_render::ImageEdges { Snapped, Antialiased }`,
   `RenderOptions::image_edges`, `RenderPolicy::image_edges`, CLI `--image-edges`.
3. The arena adapter's edge mode is a separate setting and was measured, not changed (see `Pass 1004.0` in `ROADMAP.md`).

## Not decided

- Which setting `pdfcer-gui` uses; that belongs to `pdfcer-gui`.

## Amends

Nothing.
