# Decision 236 — the EditSession facade is thinned to 49 inherent methods by moving verbs onto handles

Date: 2026-12-24 (1990th filing). Plan only; nothing shipped. Passes `945.0`-`947.x`.
Engineer-reported; git and CI not checked by the filing role. Amends decision 230
item 2; completes the reshape decision 234 started. Premises (survey, three designs,
two judges, synthesis) are the engineer's, filed as given.

## Operator authorization (Ken, 2026-12-24, verbatim)

*"Go ahead and do the redesign."* It refers to the `EditSession` facade in
`pdfcer-core`, after relocation crating reached its floor (14,620 production lines,
6,616 code-only, after `Pass 944.0`). It counts as approval for this decision and
for the amendment to decision 230 item 2.

## Decides

1. **`EditSession` ends with at most 49 inherent methods** (limit 50, decision 234).
   It keeps the struct (all 15+1 fields), the `SessionHost` impl and its 10 hooks in
   their current order, the 44 domain `*Host` impls (where cross-feature calls live),
   `snapshot.rs` and `history_transfer.rs` (struct-literal, exhaustive), the
   `redaction_pending` refusals, handle aliases, re-exports, `xcut`, `build`,
   `prepress`. The 49: read 7 (`new`, `document`, `into_document`, `value`, `graph`,
   `view`, `pages`), history 7 (`is_modified`, `can_undo`, `can_redo`, `undo`,
   `redo`, `undo_depth`, `coalesce_last`), save 2 (`to_incremental_bytes`,
   `to_full_bytes`, inherent and unrenamed, hot GUI paths), accessors 33 (the 26
   existing plus the 7 below). A core test `edit_session_method_budget` pins 49.
2. **Verbs move onto handles; method names are kept, only the receiver changes.**
   Handles are the existing feature-crate generic handles (`pdfcer_forms::FormsMut<'a,
   H>` and the like) plus seven new accessors: `revision()` / `revision_mut()`,
   `settings()` / `settings_mut()`, `layers()` / `layers_mut()` (generic over a
   `LayersHost` in `pdfcer-layers`), and `output_mut()` (PDF/A, PDF/UA, PDF/X
   setters, `set_encryption`, `set_permissions`, `remove_encryption`; encryption does
   not go under `signing_mut`). Also moved: `text_mut()` (font embed/unembed x6, OCR
   layer x3, `add_replace_text`), `page_ops_mut()` (Bates x2), `forms_mut()`
   (`unshare_form`, fill/flatten refusals), `objects_mut()` (`add_image`).
3. **Core's handle newtype + `Deref` pairs become `pub type` aliases** of the feature
   crates' generic handles (`pub type FormsMut<'a> = pdfcer_forms::FormsMut<'a,
   EditSession>;`). The 55 inherent blocks on those newtypes move onto the generic
   handles as `impl<H: FormsHost> FormsMut<'_, H>`. Paths, method names and `EditError`
   variants are unchanged; rustdoc and error text show `FormsMut<'_, EditSession>`.
4. **No new crate and no new `[[edge]]` in `tools/crate-layering.toml`.** A verb
   whose move would need a new feature-to-feature edge stays a core-defined inherent
   method on the alias's newtype. It is never routed around with a trait. Core helpers
   a moved body needs become narrow required methods on that feature's Host trait,
   implemented in core and documented as contracts (`grouped`, `check_certification`,
   `adopt_plan`, `dr_font_objects`, `quad_point_order`). Variants only `EditError` has
   become domain errors mapped through a flat `From` arm (pattern:
   `pdfcer-edit-error/src/from/form.rs`).
5. **Old methods stay as `#[deprecated]` one-line forwarders** (`note = "use
   session.X().Y()"`) until `pdfcer-gui` replies per feature with
   `reply_X166_migrated_<handle>.md` (decision 234 item 3a); never on a timer. The
   final removal Passes (`947.x`) lower the type's baseline entry each time and delete
   it at or under 50.
6. **Amends decision 230 item 2** to read: verbs are inherent on the wrapper **or on
   its feature handle; never an extension trait.** The wrapper-not-extension-traits
   reasoning stands.
7. **Safety gates added first (`Pass 945.0`):** a CLI A/B harness
   (`tools/ab-harness.py`, fixture corpus through every subcommand at `b43f30d7` and
   at HEAD, sha256 of outputs, incremental and full saves, undo/redo traces); a
   hook-order test (`session_hook_order.rs`: anchor clear -> `page_memo` ->
   decorations -> `fold_into_group` -> postcondition); a redaction-refusal test (all
   three save paths refuse while `redaction_pending`); a write-path gate
   (`tools/check-session-write-path.py`: nothing outside `pdfcer-session/src/apply*`
   writes `core_mut().state`, `.deleted`, `.undo`, `.redo`); a public-API snapshot
   (`tools/public-api-snapshot.sh`, rustdoc-JSON of core and every feature crate).
8. **GUI coordination, read-only.** From `945.1` on, each Pass runs `cargo check
   --manifest-path D:/Dev/pdfcer-gui/Cargo.toml` with a `--config` patch of
   `pdfcer-core` to the worktree and a scratch `CARGO_TARGET_DIR`; the GUI tree is
   never written. Notes to `D:/Dev/FeatureRequests/pdfcer-gui/`: with `945.3`
   `X166_facade_aliases_notice.md` (informational); before `946.0` merges
   `X166_editsession_facade_handles.md` (full before/after table, about 60 of the
   GUI's 93 directly called methods affected, no new imports, no deadline); per batch
   `946.1`-`946.3` an appendix before the batch merges.

## Rejected alternatives

- **(A) A kernel `Session<P: Profile>` with extension traits.** Loses state that
  `snapshot.rs` and `history_transfer.rs` touch, would force a prelude import across
  about 298 `pdfcer-gui` files, and reverses decision 230. Dropped.
- **(B) A pure split of `edit.rs` alone.** Leaves the type at 254 inherent methods,
  over the 50 limit. Kept only as the first move (`Pass 945.1`) inside the chosen plan.

Chosen: the staged hybrid (design C as base, B's split grafted first, A's safety gates
kept). The judges scored it 7/10 against 6 and 4 (engineer-reported).

## Expected core size (engineer's estimate, not a measurement)

| After | Prod lines | Code lines | `edit.rs` prod | `EditSession` methods |
|---|---|---|---|---|
| now | 14,620 | 6,616 | 3,726 | 254 |
| `945.1` | ~14,700 | ~6,670 | ~400 | 254 |
| `945.2` | ~12,600 | ~6,670 | ~350 | 254 |
| `945.5` | ~10,000 | ~5,400 | ~350 | 254 |
| `946.3` | ~6,500 | ~3,900 | ~350 | ~261 (forwarders) |
| `947.x` done | ~5,500 | ~3,300 | ~350 | 49 |

Code lines are the headline; most of the `945.2` drop is comment removal.

## Consequences

- No behaviour change anywhere; every Pass is `xc: none "facade restructure, no
  behaviour change"` and no `FEATURES.md` row moves.
- `tools/code-structure-baseline.txt` is re-baselined at `945.0` to measured values
  (`edit.rs` 4,817 -> 3,726, type 373 -> 254), then lowered by `947.x`.
- Forwarders are counted as inherent methods, so the type is above 50 until `947.x`.
- `docs/core-api/02-editing-and-saving.md` absorbs the module essays (`945.2`).
