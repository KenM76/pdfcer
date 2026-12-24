# 230 — Feature crates over a session base (X161)

Consultant: autonomous-builder. Trigger: consumer request X161 (2026-12-03) and
the operator's note the same day: `pdfcer-core` had regrown to about 380,000
lines. Request and reply: `D:\Dev\FeatureRequests\pdfce_FeatureRequests\open\`
(`request_X161_...` and `reply_X161_..._ACCEPTED.md`). Delivered by the arc
`Pass 801.0`-`801.16`.

## Decision

1. **Layering.**

   ```
   pdfcer-model + leaf crates
     -> pdfcer-session   (overlay, command log, undo/redo/checkpoint/rollback,
                          CommandKind, incremental + full save, read/write primitives)
       -> feature crates (one capability each, verbs over pdfcer_session::Session)
         -> pdfcer-core  (facade: EditSession wrapper + re-exports)
           -> shells     (pdfcer CLI, pdfcer-gui)
   ```

   `pdfcer-session` depends on `pdfcer-model` and the leaf crates only. A
   feature crate depends on the session base, the model and the leaf crates,
   and on no GUI or windowing crate (`ARCHITECTURE.md` rule 2).

2. **`pdfcer-core` keeps `EditSession` as a wrapper type.** It holds a
   `pdfcer_session::Session`. Every existing verb stays an inherent method on
   the wrapper that delegates to the feature crate. Callers, the CLI and
   `pdfcer-gui` add no `use` lines. Feature verbs live in feature crates as
   functions over `&mut Session`. State owned by one feature (redaction
   options, the anchor report) stays on the wrapper and is passed in.
   - **Why a wrapper, not extension traits.** Rust allows inherent methods only
     in the crate that defines the type, and `Session` is defined in the base.
     Extension traits would force every caller to import each feature's trait,
     which breaks X161 acceptance item 4 (a facade existing callers do not
     notice).
3. **Feature-to-feature edges** are allowed only when listed in this decision
   with a reason. **None are listed yet.** An edge is added by a dated
   amendment here, in the Pass that needs it, before the `Cargo.toml` line.
   `cargo tree -p <crate> -e normal` shows the base, the leaves and listed
   edges only.
4. **No app-settings type crosses into a feature crate.** Each feature takes
   its own options type; `pdfcer-core` keeps `settings` and converts at the
   facade. A whole-file entry point (`bytes + options -> bytes + report`)
   exists per feature crate where the operation allows one and has a test that
   calls it on a synthetic file without the facade.
5. **Size and lint are enforced, not hoped for** (Pass 801.0, `8c76a7db`).
   - `tools/check-crate-size.py`: no crate above 40,000 production lines.
     `tools/crate-size-baseline.txt` holds shrink-only ceilings
     (`pdfcer-core` 316,060, `pdfcer-cli` 86,912, `pdfcer-render` 61,047):
     over the ceiling fails; more than 2,000 under it fails until the ceiling
     is lowered. Each split lowers the ceiling.
   - Every crate created from now on denies `clippy::arithmetic_side_effects`
     in its lint block (`tools/check-engine-lint-policy.py`); the 20 existing
     engine crates are waived as debt. A file-level `arithmetic_side_effects`
     allow on moved code is baselined, shrink-only debt
     (`tools/check-panic-allows.py`).
   - `tools/crate-coupling.py` prints core module sizes and their edges; the
     arc's order is read from it.
6. **Cycles ship as one crate.** Where the survey found a cycle, the cycle is
   one crate unless it breaks cleanly:
   - `optimize` / `prepress` / `preflight` (plus `space_audit`,
     `font_unembed`, `font_embed_missing`, `transparency`): `pdfcer-optimize`.
   - The forms and annotations cluster (`forms`, `annot`, `annot_author`,
     `richtext`, `widget_draw`, `field_display`, `form_script`, `formclip`,
     `fdf`, `formcsv`, `forms_author`): `pdfcer-forms`.
   - `vector` + `text_edit` (60k lines) are content-editing infrastructure that
     `dimension`, `redact`, `pageops` and `annot_author` build on, not a
     capability: one crate, `pdfcer-content-edit`, last. Until it lands,
     features that need it keep it through the facade or wait; no feature
     crate depends on core.
7. **Signature status** is read by `optimize`, `preflight`, `ocr`, `pageops`
   and `text_edit` to refuse an edit that would break a signature. The status
   query goes into the base; signing itself is `pdfcer-sign`.

## Why

- Survey at `36204273` (`tools/crate-coupling.py`): `pdfcer-model` (35k lines,
  `Pass 325.0`) already is most of the document base. Core regrew on top of it
  because the missing piece is the edit session: `edit` is 98k lines
  (`edit.rs` 63k production lines), every seam calls into it and it calls into
  every seam. Its undo log is generic (object writes, removals, the trailer, a
  label enum), so it can move.
- About 700 direct field accesses across 50 files must become accessor calls
  before `Session` can move (the first half of `Pass 801.1`).
- A crate boundary that cuts through shared state is worse than none; hence
  rule 6.

## Pass split

| Pass | Crate | Contents |
|---|---|---|
| 801.0 | tools | Size cap, lint block, coupling report. Shipped `8c76a7db`. |
| 801.1 | `pdfcer-session` | The session engine; `EditSession` becomes a wrapper. |
| 801.2 | `pdfcer-import` | `image_import`, `jpeg_write`, `emf_import`, `svg_import` |
| 801.3 | `pdfcer-pagemarks` | `bates`, `running_text`, `printer_marks`, `print_presets`, `page_labels` |
| 801.4 | `pdfcer-redact` | The `redact*` family |
| 801.5 | `pdfcer-sign` | `sign`, `signature_verify`, `tst_info` |
| 801.6 | `pdfcer-ocr` | `ocr`, `deskew`, `image_resample`, `hand_sig` |
| 801.7 | `pdfcer-pageops` | `pageops`, `outline`, `offpage` |
| 801.8 | `pdfcer-optimize` | optimize / prepress / preflight cycle and its satellites |
| 801.9 | `pdfcer-xfa` | `xfa` |
| 801.10 | `pdfcer-forms` | Forms and annotations cluster |
| 801.11 | `pdfcer-attach` | `attachments`, `layers`, `doc_metadata`, `password_history` |
| 801.12 | `pdfcer-structure` | `structure`, `struct_page`, `table_detect`, `export` |
| 801.13 | `pdfcer-compare` | `compare` |
| 801.14 | `pdfcer-3d-annot` | `threed`, `sound` |
| 801.15 | `pdfcer-dimension` | `dimension` |
| 801.16 | `pdfcer-content-edit` | `vector`, `text_edit`, `editable`, `xcut` |

Each phase is behaviour-neutral (full suite, render parity, CLI output
unchanged) and stands on its own if the arc pauses. If a later survey shows a
seam is wrong, the phase's reply says so and this decision is amended.

## Rejected

- **Extension traits per feature.** Callers must import each trait (item 2).
- **A feature crate depending on `pdfcer-core`.** Re-creates the cycle the
  split exists to remove.
- **Moving `settings` into a feature crate.** App-settings state would reach
  every consumer of the feature (item 4).
- **Splitting a cycle by duplicating the shared code.** The structure gate
  forbids a pasted helper in a second file.

## Known limits

- `pdfcer-content-edit` last means features that need `vector` or `text_edit`
  (`dimension`, `redact`, `pageops`, `annot_author`) either keep that code in
  core until 801.16 or name an edge here; the phase's reply states which.
- The 40,000-line cap applies to production lines as `check-crate-size.py`
  counts them. `vector` + `text_edit` are about 60k lines, so
  `pdfcer-content-edit` exceeds it as one crate. **Open, decided at the start
  of 801.16:** split it further, or enter a baselined shrink-only ceiling for
  it (never an exemption).

## §12 note, 2026-12-03 (1827th filing, `Pass 801.1` first cut `39e969e6`)

Ken: *"These crates don't need to be published to crates.io . They are going
to be gifted as needed to the pdfcraft and craft libs projects. The other
session is handling that part."* Every 801.x crate, `pdfcer-session` first,
carries `publish = false`; the request's "published at the next release"
criterion is withdrawn. **Open, awaiting Ken:** `pdfcer-core` now depends on
the unpublished `pdfcer-session`, so the release recipe's 17-crate publish
cannot include core or its dependents. Options: (1) stop crates.io publishing
entirely (engineer's recommendation); (2) publish only crates not depending
on core. Not decided here.

**RESOLVED 2026-12-03 (1828th filing, `0876c2c2`; text above left as
written):** Ken chose option (1). No crate is published; see
`docs/decisions/231-stop-publishing-to-crates-io.md`.

## Amendment 2026-12-03 (1843rd filing): item 3, the first listed edge, and the foundation crates

Item 3 said an edge is listed here before its `Cargo.toml` line. These edges
were added without that; the amendment is filed late. Item 3's own words
("None are listed yet") are left as written.

**Foundation crates (item 1's "leaf crates", not feature crates).** An edge
into one is a leaf edge and needs no listing. `pdfcer-geom` (`Pass 801.10`
part 1, `f154702c`; depends only on `pdfcer-color`) and `pdfcer-annot`
(`Pass 801.17`, the *Foundation lift*; depends on `pdfcer-model`,
`pdfcer-fonts`, `pdfcer-color`, `pdfcer-geom`, never `pdfcer-session`) hold
the small shared types and readers that sit below the edit session.
`pdfcer-pkix` is a pre-existing leaf (depends on `pdfcer-model` only).
`pdfcer-vector` (`Pass 801.16` part 1, `09066eb3`; 1845th filing) joins them:
it holds the read-only content decomposer (`vector::decompose`,
`text_inherited`) and the `Dash`/stroke-scale helpers, depends on
`pdfcer-model`, `pdfcer-geom`, `pdfcer-text` and `pdfcer-annot` (never
`pdfcer-session`), and feature crates depend on it as shared vocabulary
(`pdfcer-structure` now; `dimension`, `redact`, `compare` will). The 801.16
phase row planned one `pdfcer-content-edit` crate; the edit side (`vector`
editing, `text_edit`, `editable`, `xcut`) is still in core.
Classification test: a crate that does not depend on `pdfcer-session` and is
depended on by feature crates as shared vocabulary is foundation.

Leaf edges, recorded here for the next reader, not as feature edges:
`pdfcer-forms` -> `pdfcer-annot` (widget flags, border/caption types, free-turn
reader; `801.10` part 1), `pdfcer-forms` -> `pdfcer-geom` (`Matrix` for
`/MK /R`; `801.10` part 1), `pdfcer-annot` -> `pdfcer-geom` (`Matrix`, `Point`,
`Rect`; `801.17`), `pdfcer-sign` -> `pdfcer-pkix` (DER/CMS/chain/trust/
revocation; `801.5` part 1), `pdfcer-structure` -> `pdfcer-vector`,
`pdfcer-structure` -> `pdfcer-geom`, `pdfcer-structure` -> `pdfcer-text`
(`table_detect`; `801.12` part 2, `632ed8c7`), `pdfcer-vector` ->
`pdfcer-model` / `pdfcer-geom` / `pdfcer-text` / `pdfcer-annot` (`801.16`
part 1).

**Listed feature-to-feature edges** (item 3):

| Edge | Reason | Pass |
|---|---|---|
| `pdfcer-sign` -> `pdfcer-forms` | The signature reader walks the AcroForm field tree (`parse_acroform`, `FieldType::Signature`) to find signature fields. | `801.5` part 1, `4597bf2a` |

Edges are checked by `cargo tree -p <crate> -e normal`; any further
feature-to-feature edge is added here first.

## Amendment 2026-12-08 (1881st filing): see decision 235

Operator ruling: crate sizes are guides, not walls; tangling is what is gated.
`docs/decisions/235-crate-size-is-a-guide-tangling-is-gated.md` **amends item 5**
(the shrink-only crate-size ceiling is retired; `tools/crate-size-baseline.txt`
deleted; the 40,000-line figure is reported, never failing) and **realises item 3**
(feature-to-feature edges are now listed in `tools/crate-layering.toml` with
reasons and machine-checked by `tools/check-crate-layering.py`; the listing table
above is superseded by that file). Items 5's lint and panic-allow bullets are
unchanged. The text above is left as written.

## Amendment 2026-12-24 (1990th filing): see decision 236

`docs/decisions/236-editsession-facade-thinned-onto-feature-handles.md` **amends item 2**
to read: verbs are inherent on the wrapper **or on its feature handle; never an
extension trait.** The text above is left as written.
