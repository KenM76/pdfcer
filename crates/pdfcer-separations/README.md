# pdfcer-separations

Separation analysis over plain buffers, for pdfcer: nothing here renders a
page. `pdfcer-render` composites a page in ink, hands the resulting planes to
this crate, and re-exports every item at its old path.

Public surface:

- `TacPlane`, `measure_regions`, `request_scale`, `RenderApproximations`,
  `disclose`, `readout_bytes`, `readout_tenths`: a per-pixel total-area
  coverage plane (tenths of a percent) measured against a `TacRequest` into
  over-limit regions in page space, with the render's approximations
  disclosed as caveats.
- `SoftProof`, `ProofTransform`, `SoftProofError`: a CMYK output profile
  compiled to a CMYK-to-sRGB transform under the Output Preview switches
  (paper colour, black ink, black point compensation).
- `to_plate_grey`, `plate_channel_grey`, `write_plate_channel`: RGBA grey
  plate arithmetic.
- `CoverageWarning`, `CoverageMask`, `RuleSlots`, `rule_slots`,
  `rule_channels`, `mask_from_channel`: the Total area coverage and Rich
  black warning rules and their masks.
- `SeparationsError`: a buffer whose size disagrees with its dimensions.

Dependencies: `pdfcer-model` (page geometry), `pdfcer-ink` (coverage rules),
`pdfcer-preflight` (the `TacRequest` / `TacMeasurement` vocabulary),
`pdfcer-prepress` (the output intent) and the exactly pinned `icccer-profile`
and `icccer-cmm` (decision 064). Not `pdfcer-core`.

Input that disagrees with its stated size is an `Err`, never a panic, and
every allocation is bounded by the buffer supplied.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
