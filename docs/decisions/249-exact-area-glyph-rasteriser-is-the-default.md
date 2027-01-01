# Decision 249 — the exact-area glyph rasteriser is the default; the fast fill and the exact path stay as options

Date: 2026-12-31 (2074th filing). Pass `1036.0` (SHIPPED, `fe19cc3eb145e73e83d25dcf9ee41252a0f5aa31`, `0c8feab72c73650a44ff82efed0c7fb2d29e3833`, `3a0cda06f90a3ec894024dd914113c94d8bd695e`).
**Operator ruling**, standing: "Do both. It is great to have options. We'll default to the fastest." Go-ahead to try replacing the third-party drawing library: "Yeah might as well try. It's fun!"

## Decides

1. **Default `GlyphRaster::Area`.** `pdfcer_render::GlyphRaster` gains `Area` (pdfcer's own exact-area coverage rasteriser, crate `pdfcer-coverage`) and it is `#[default]`.
2. **`Fast` and `Exact` stay selectable.** `Fast` is the third-party fill; `Exact` is unchanged. CLI `--glyph-raster fast|area|exact` on `render-page` and `export-image` (conflicts with `--exact-glyphs`); default `area`.

## Consequence

- Under `EdgeAntialiasing::On`, text edge pixels change for any consumer on the default (about 10 of 255 levels against `Fast`; Area text 0.1 to 1.1 percent heavier, worker-measured). Under the CLI default (`--edge-antialiasing auto`, hard-edged masks) pixels are unchanged from `Fast`.
- The arena adapter uses library defaults, so it is affected.

## Not measured

- How many arena-corpus pages change.
- Area against any other viewer.

## Not decided

- Which setting `pdfcer-gui` uses (it was told by note `X203`); later stages (filled shapes, lines, clipping) are not built and not decided.

## Amends

Decision 238 (`238-glyph-raster-fast-default-exact-option.md`), which made `Fast` the default: that default is superseded by `Area`; the same operator ruling ("default to the fastest") is applied again. Decision 238 stays as the record.
