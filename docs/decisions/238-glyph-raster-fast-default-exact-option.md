# Decision 238 — Glyph rasterisation is a render option, `GlyphRaster { Fast, Exact }`; Fast is the default

Date: 2026-12-28 (2041st filing). Passes `966.5` and `966.6`, shipped on p946 (merge `19c47f92`),
unreleased, not pushed. Figures are the engineer's, filed as given (git and CI not checked by the
filing role).

## Operator ruling

`966.5` Option A (a glyph coverage-mask cache, 2-4x on text pages, not byte-exact because sub-pixel
rounding feeds tiny-skia's fixed point) needed a ruling on pixel drift. Ken, 2026-12-28, asked
whether to take the cache with sub-pixel drift or stay byte-exact: **"Do both. It is great to have
options. We'll default to the fastest."**

## Decides

1. `pdfcer_render::GlyphRaster` (`#[non_exhaustive]`, `Default` = `Fast`), set through
   `RenderOptions::glyph_raster` / `with_glyph_raster`. `Exact` draws every glyph through the
   path as before; `Fast` reuses a mask cached per font, glyph, linear transform and quarter-pixel
   phase. Masks carry their edge mode (hard-edge masks and anti-aliased masks never share an entry).
2. CLI: `--exact-glyphs` on `render-page` and `export-image` selects `Exact`; `render-page` prints
   `glyphs_from_mask_cache=` in its metrics (core: `Diagnostics::glyphs_from_mask_cache`).
3. `966.6` (fonts cached per document, kept across page turns) is exact in both modes.
4. A recorded page that is replayed (`record_page`: GUI pan/zoom, poster tiling) always draws
   exact glyphs, so it gets no fast-mode benefit. Open as Pass `966.7`.

## Measured (engineer)

- Exact against the pre-Pass build: 503 pages, 0 differing pixels. `966.6` memo on against off: 0.
- Fast against exact: 208 of 503 pages differ, 1.27% of pixels overall; **max channel delta 112**
  (first reached on `fixtures/synthetic/textblocks/multi-column.pdf` at 400 px); worst page
  `rl_type1` page 1 at 992 px, 11.1% of its pixels. 112 is larger than "sub-pixel drift" suggested;
  the engineer is inspecting the worst page visually before release (owed).
- Render-parity against pdfium (2,915 files, 125 DPI): fast and exact land in identical buckets
  (benign 2180, disclosed 3 + 722, unexplained 2, band 0.1744); the 2 unexplained are the same
  DeviceCMYK files in both modes.
- Synthetic corpus, median ms, before -> exact -> fast: pasar per page 92.1 -> 92.0 -> 27.1;
  abrir in-process 94.1 -> 91.9 -> 42.6; ampliar per page 315.5 -> 305.5 -> 140.8.
- Negative: filling only the glyph's bounding box saves nothing (tiny-skia already bounds its scan);
  buffer reuse is noise-level (`0b43b413`); `966.6` helps only in fast mode (pasar 39.6 -> 27.1).

## Consequences

A caller wanting byte-stable output (golden tests, A/B against an older build) must set `Exact`;
two replay-comparison tests now pin it. The render-parity gate and the 966.4 A/B corpus are the
standing evidence that `Fast` stays inside its buckets. pdfcer-gui must be told: it renders
through `record_page` today, so it is on `Exact` until `966.7` (`docs/core-api/` updated in
`8279b61e`).
