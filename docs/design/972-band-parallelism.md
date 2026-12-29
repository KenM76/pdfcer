# Bands of one page on several threads (Pass 972.0 (b))

Status: not shipped. A banded render is not yet byte-identical to the render
`render_page_with_view` returns, so decision 242's identical-output term
forbids it. This note records what was measured, what blocks it, and the
smallest change that unblocks it. Ties to Pass 966.3 (bands for memory).

## What exists

`record_page` interprets a page once into a `DisplayList`;
`DisplayList::replay_rows` rasterises device rows of it; the list is `Sync`
(core-api §7.3c, decision 223). `pdfcer_render::parallel::in_order` runs
independent jobs on several threads and hands results over in job order. A
band driver is those two put together: record, replay N row ranges as N jobs,
stack the results.

## Measured

Release build, 20 logical cores, other load present, best of 3. Probe: record
plus `replay_rows` in N bands through `parallel::in_order`, compared with
`render_page_with_view` on the same page and options.
`tools/render-profile --bands` reruns the timing half against a whole replay.

Fixture sweep (417 tracked fixture PDFs, first 3 pages each, 467 pages, scales
1 and 4.1667, 64-row bands on one thread):

| | pages |
|---|---:|
| recordable | 415 |
| `band_exact()` is `Ok` | 360 |
| blocked by `Image` / `Shading` | 38 / 17 |
| pixels differ from the direct render | 0 |
| diagnostics differ from the direct render | 360 |

Synthetic A1 sheet, 15,000 objects of one kind per file, scale 1 (4.0 MP),
`GlyphRaster::Exact`; time is record plus bands, speed-up is against the
direct render:

| content | direct ms | record ms | 1 band | 2 | 4 | 8 | 20 | bytes differing |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| straight strokes, 0.1 to 1.5 pt | 536 | 67 | 613 (0.87x) | 388 (1.38x) | 274 (1.96x) | 212 (2.52x) | 191 (2.81x) | 11 to 14, up to 12 levels |
| filled rectangles | 229 | 45 | 312 (0.73x) | 208 (1.10x) | 164 (1.39x) | 147 (1.55x) | 137 (1.67x) | 0 |
| stroked curves, 0.3 pt | 1147 | 78 | 1177 (0.97x) | 705 (1.63x) | 498 (2.30x) | 361 (3.18x) | 302 (3.80x) | 0 |
| text | 2888 | 476 | 3022 (0.96x) | 1818 (1.59x) | 1274 (2.27x) | 972 (2.97x) | 823 (3.51x) | 0 |

All four kinds on one page (60,000 objects), default options: direct 2306 ms,
8 bands 1262 ms (1.83x), 20 bands 1121 ms (2.06x); at 17.4 MP direct 5658 ms,
8 bands 2741 ms (2.06x), 20 bands 2617 ms (2.16x). 4 to 8 bytes differ.

## What blocks it

1. **Thin straight strokes are not band-exact.** A page of straight strokes
   0.1 to 1.5 pt wide differs from the whole page by up to 12 levels in about
   a dozen bytes once it is cut into two or more bands, although
   `band_exact()` answers `Ok`. One band (a whole replay) matches. The
   existing contract of `replay_rows` is therefore wrong for these pages too,
   independent of threads.
2. **A replay does not carry the direct render's diagnostics.** On every
   band-exact page two fields differ: `blend_space_from` is empty in a
   recording and `"device_native"` (or the page's space) in a direct render,
   and `glyphs_from_mask_cache` is 0 in a recording and the stamped-glyph
   count in a direct render. The CLI prints both.
3. **Coverage.** 107 of 467 fixture pages cannot be banded at all: 52 are not
   recordable or do not render, and 55 hold an image or a shading, which sample differently per
   band. Scanned pages, the largest rasters in practice, are all in that set.
4. **The serial part bounds the gain.** Recording is one thread and is 12 to
   29 % of the direct render on these pages; the stack of bands is a copy.
   Measured ceiling about 3.8x on 20 cores, about 2x on a mixed page.
5. **Memory.** Bands on N threads hold the display list (40 MB on the
   reference CAD sheet), N band pixmaps and the stitched page at once. That is
   more than the direct render, the opposite of what Pass 966.3 wants; 966.3
   needs bands one after another into a caller-owned sink, not a stitched
   pixmap.

## Smallest change that unblocks it

In this order; each step is testable on its own.

1. Find why a thin straight stroke differs across a band edge (the fill route
   cuts edges at 64-row lines in `device_clip`; the stroke route taken for
   sub-pixel and hairline widths evidently does not) and either cut it the
   same way or add a `BandBlocker` for it. Gate: the probe above over the
   fixtures and the four synthetic sheets reports 0 differing bytes at 2, 4, 8
   and 20 bands.
2. Make a replay's `Diagnostics` equal the direct render's: stamp
   `blend_space_from` when recording and count mask-stamped glyphs when
   replaying (summed over bands, which is order-independent). Gate: 0 of 360
   differ. This changes what `DisplayList` reports to the GUI and needs a
   core-api notice.
3. Add `parallel::render_page_banded(doc, page, scale, options, threads)`:
   record; when the list is band-exact and the page has at least
   `2 * BAND_ROW_LATTICE` rows, replay `min(threads, rows / 64)` bands through
   `in_order` and stack them; otherwise, and on `PageNotRecordable`, call
   `render_page_with_view`. `threads == 1` calls `render_page_with_view`
   directly. Budgets are spent while recording, on one thread, so a budget
   note cannot depend on the band count.
4. Test as the page driver is tested: every fixture page at 1, 2, 4, 8
   threads, pixels and diagnostics equal to `render_page_with_view`.

## Candidate approaches compared

| approach | identical today | cost |
|---|---|---|
| record once, replay bands (above) | no (items 1, 2) | record 12 to 29 % serial; list memory |
| interpret the page once per band, each clipped to its rows | no: budgets and diagnostics would be spent once per band and summed | N times the interpretation; no list memory |
| tile inside the rasteriser (per fill) | yes by construction | a thread hand-off per paint; most paints are far too small to pay |

The first is the only one with a path to an identical result.
