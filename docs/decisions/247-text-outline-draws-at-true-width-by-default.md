# Decision 247 — a thin text outline (fake bold) draws at the width the file declares, by default; the one-pixel floor stays as an option

Date: 2026-12-31 (2068th filing). Pass `995.0` (SHIPPED, `5d02ac5e531b3ef3b25fff4ffd9b6a3325531236`, `c46c167b92888c30546c5039fbb408c0b0109dbc`).
**Engineer's ruling** under the standing rule that two defensible answers ship as an option with a default; no operator question opened.

## Decides

1. **Default `TrueWidth`.** A thin text outline (fake bold) draws at the width the file declares, scaled to the device,
   not widened to a one-pixel floor.
2. **`OnePixelFloor` stays as an option.** `pdfcer_render::TextStrokeWidth { TrueWidth, OnePixelFloor }`,
   `RenderOptions::text_stroke_width`, CLI `--text-stroke-width`.
3. Motivating arena pages: 400 to 407, and text pages 83 and 168.

## Not decided

- Nothing beyond the above; the hairline display mode (`StrokeDisplay`) is unchanged.

## Amends

Nothing.
