# pdfcer-visual-diff

Visual comparison over plain pixel buffers: the logic behind page-by-page
"what changed" reports, with no page renderer in its dependency tree.
`pdfcer-render` renders pages, wraps the pixels in a `PixelView` and
re-exports everything here at its original path.

## Public surface

| Item | What it does |
|---|---|
| `PixelView`, `PixelFormat`, `PixelError` | Borrowed, validated width x height x stride x format view (RGBA8 or RGB8). |
| `diff_pixels` -> `PageDiff`, `ChangedRegion`, `SizeChanged` | SSIM, max channel delta, changed-pixel count and bounding box for two same-size views. |
| `diff_heatmap_rgba` | Opaque RGBA8 picture of where two views differ. |
| `changed_groups` -> `Group` | Changed pixels within a gap merged into tight boxes, largest first. |
| `Signature`, `similarity`, `align`, `Pairing`, `SIGNATURE_THUMB` | Coarse per-page ink signature and an order-preserving page alignment (inserted, deleted, moved pages). |
| `margin_crop` -> `WhiteMarginCrop`, `WHITE_MARGIN_SCALE`, `WHITE_MARGIN_THRESHOLD` | The user-space box around everything a render paints. |
| `ssim::structural_similarity` | Wang et al. SSIM of two 8-bit images (re-exported by `pdfcer-optimize`). |

Everything else is private.

## Dependencies

`pdfcer-model` (the `Rect` page box) and `thiserror`. No GUI, windowing,
platform or network crate; builds for `wasm32-unknown-unknown`. It does not
depend on `pdfcer-core`, the renderer or an edit session.

## Robustness

A view too short for its shape, a zero-sized view, mismatched sizes and a
non-finite margin all return an error or an empty result; none panics.
