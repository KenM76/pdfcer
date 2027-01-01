# Decision 250 — a fill smaller than a pixel paints the pixels it touches; windowed content has no decode-ratio budget by default

Date: 2027-01-01 (2075th filing). Pass `1037.0` (SHIPPED; commits `47a2f8d007bfe7912e275626ea79bb007c9c6d1d` through `250da803d9781f9acf83e826d4d320b36a734745`, full list in `ROADMAP.md` Shipped).
**Engineer's ruling** under the standing rules "two defensible answers: ship both, pick the default" and "no arbitrary limits on the operator". The operator was not asked and may reverse either default.

## Decides

1. **A fill smaller than a pixel paints every pixel it touches by default.** `pdfcer_render::SubPixelFill { Touched (default), Coverage }`; `RenderOptions::sub_pixel_fill` with builder `with_sub_pixel_fill`; `RenderPolicy::sub_pixel_fill`. Basis: ISO 32000-1 §10.6.4 (scan conversion) says a shape paints every pixel it touches. `Coverage` keeps the area-coverage result (`tinta_diminuta`: 160,000 abutting 0.025 pt squares anti-aliased one by one leave about 63 percent ink). **Fills thin in one direction only are not covered by `Touched`.**
2. **The content decode-ratio budget (max(256 MiB, 64 times encoded)) is off by default for content read a window at a time.** The window already bounds memory; the budget cut a comment-only stream that compresses about 1000 times (`comentarios_600`). `pdfcer_model::ContentChunks::with_decode_floor(floor)` opts back in. Memory stays bounded by the window and `RenderLimits::max_page_content`; time by the render work limits and cancel.

## Behaviours shipped with NO option (the operator may want any reversed)

- Comment runs are dropped from content windows.
- Native-space mesh interpolation (CIE, Separation, DeviceN) has no switch; it covers mesh types 4 and 5 only, patch meshes (6, 7) still blend converted corners.
- The rectangle-clip bypass applies to fills only; a stroke keeps the clip.
- Type 3 glyphs do not inherit the caller's colour.
- Soft masks ignore `/Default*`.
- A `/Default*` space with the wrong component count is ignored.

## Consequence

- Eight of 427 fixture pages (436 PDFs, 300 px, worker) changed pixels: `links/no-links`, `type3/resources_fallback`, four ce dimension fixtures (plus or minus 1 level on 2 to 16 px at box edges), `type3/self_recursive`, `fontinfo/type3-charprocs` (1 to 2 px, the `Touched` default). Causes for the ce dimension fixtures and `resources_fallback` are inferred, not isolated by ablation.
- No CLI flag for `SubPixelFill` was added (not verified that none exists); the fixes reach the CLI through the render path.

## Not measured

- The arena's own published figure for this code; the worker's local run passed all 346 generated tests.
- Any other viewer's behaviour on sub-pixel fills.

## Not decided

- Patch meshes (types 6, 7) in native space; `grupos_pegados` speed (12.4 s); the `mosaico_multiply_cmyk` remainder (8.0).

## Amends

Nothing superseded. Related: decision 227 (`227-image-decode-bounds.md`) concerns image decode bounds and is untouched.

*Amendment, 2027-01-01 (2079th filing): the "No CLI flag for `SubPixelFill`" consequence above is closed by `Pass 1042.0` (`af4375550adcd263624d7f9749e47bd7d01386db`): `--sub-pixel-fill touched|coverage` and the saved key `sub_pixel_fill` now exist.*
