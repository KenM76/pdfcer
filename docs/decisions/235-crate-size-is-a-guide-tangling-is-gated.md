# Decision 235 — crate size is an advisory guide; tangling is gated

Date: 2026-12-08 (1881st filing). Commits `2196e984`, `2decb9c7`, `fcd4e2be`
(the tangles removed) and `af93fad7` (the gate), `Pass 827.0`. Engineer-reported;
git and CI not checked by the filing role. Amends decision 230 item 5 (and the
crate-size sentence of decision 234 item 1); realises decision 230 item 3.

## Operator ruling (Ken, 2026-12-08, verbatim)

*"As far as crate sizes go they should be guides, not so firm that a crate gets
split up due to some arbitrary limitation. But we can't have things get tangled
together that shouldn't be together. And if it happens once spotted it should get
rectified immediately. New features should be put in the right existing crate or
a new one made if it makes sense."*

## Decides

1. **Crate size is an advisory guide.** 40,000 production lines per crate is
   reported by `tools/check-crate-size.py` and never fails. The shrink-only
   ceilings (`tools/crate-size-baseline.txt`, deleted) are retired. A crate is
   split because its parts are different capabilities, not because a counter
   passed a number.
2. **Tangling is gated.** `tools/check-crate-layering.py` reads
   `tools/crate-layering.toml`. Tiers, low to high:
   `foundation < session < feature < render < core < adapters < cli`.
   - A dependency points down a tier or sideways inside foundation; an upward
     edge fails.
   - A feature -> feature edge is allowed only when listed with a reason; a
     listed edge whose dependency is gone fails (so the list cannot rot).
   - One upward edge is known debt, marked as such: `pdfcer-render` ->
     `pdfcer-core` (`X066`, `Passes 702.2`-`702.6` remove it).
3. **Listed feature-to-feature edges (six):** `pdfcer-forms` -> `pdfcer-annot`
   (widgets share border and caption style); `pdfcer-sign` -> `pdfcer-forms`
   (signature fields are AcroForm fields); `pdfcer-attach` -> `pdfcer-forms`
   (the metadata scan and password history read field values);
   `pdfcer-dimension` -> `pdfcer-vector` (ce dimensions snap to vector geometry);
   `pdfcer-structure` -> `pdfcer-vector` (tagging works on decomposed path
   objects); plus `pdfcer-render` -> `pdfcer-core` as debt.
4. **A tangle found is fixed in the same session.** The fix is to move the shared
   item down a tier (core re-exports or the old crate re-exports at the old path,
   so no caller changes), not to list the edge. An edge is listed only for a
   genuine capability relationship. Four were removed by `Pass 827.0`: option
   evaluation and the bounded `/Annots` walk went to `pdfcer_model`; the device
   colour value type `Color` went to `pdfcer_model::device_color`; the ce
   dimension measure keys went to `pdfcer_model::private_keys`; `pdfcer-3d-annot`
   (sound objects only, depends on model only) was re-tiered as foundation.
5. **New code goes in the crate whose capability it is, or a new crate if that is
   the honest answer.** Project `CLAUDE.md` rule 17 states this.

## Why

Decision 230 item 5 made size a hard wall, which pushed splits that followed the
counter. The real hazard was a feature crate reaching into a sibling it should not
know about (`vector` -> `annot`, `dimension` -> `annot`, `forms` -> `dimension`),
which a size ceiling does not see. The layering gate sees exactly that.

## Consequences

- `pdfcer-model` gains `color` and `geom` gains `model` as foundation
  dependencies (no cycle). `From<Rgb>` moved to `pdfcer-geom`; `From<Color> for
  TextColor` lives in `pdfcer-fonts/src/device_color.rs`; no colour conversion was
  added (the ICC boundary is unchanged).
- CI gains two steps: "report crates over the size guide" and "check crates are
  not tangled together".
- Gate output at filing (engineer-reported): clean, 38 crates, 6 listed edges, one
  known tangle.
