# Decision 237 — EditSession's 49 inherent methods: history becomes a handle; single-sided accessors become sub-handles

Date: 2026-12-27 (2022nd filing). Plan only; nothing shipped. Pass `961.0` (in flight, branch `p961` from `108975fd`).
Engineer ruling after an autonomous-builder consult; counts are the engineer's, filed as given
(git and CI not checked by the filing role). **Amends decision 236 item 1's list only.** The
49 cap, the verbs-onto-handles rule (item 2), the deprecated-forwarder policy (item 5) and the
no-new-crate-edge rule (item 4) stand.

## Operator authorization

Ken directed "go ahead and do the redesign" (decision 236) and speed mode for this work.

## Measured (engineer)

63 non-deprecated public inherent methods (the gate excludes `#[deprecated]`). The accessor
group is 45, not the 33 decision 236 listed; extras not in 236's list: `changes_structure`,
`coalesce_last_same`, `authored_source`, `import_editable`.

## Decides (63 -> 49, -14)

1. **History becomes a handle.** `history()` / `history_mut()` core handles absorb
   `is_modified`, `can_undo`, `can_redo`, `undo_depth`, `changes_structure` (read) and
   `undo`, `redo`, `coalesce_last`, `coalesce_last_same` (mutating): -7.
2. **Single-sided accessors become sub-handles of existing handles:**
   `annotation_shapes(_mut)` -> `annotations(_mut).shapes()` (-2); `pdfa_mut` ->
   `output_mut().pdfa()` (-1); `three_d_mut` -> `annotations_mut().three_d()` (-1);
   `nodes_mut` -> `objects_mut().nodes()` (-1); `optimize(_mut)` ->
   `output(_mut).optimize()` (-2).
3. **Old paths stay as `#[deprecated(since = "0.203.0")]` forwarders** until the GUI's
   `reply_X166_migrated_<handle>.md` (`947.x`), as decision 236 item 5.
4. **A core test `edit_session_method_budget` pins 49.**
5. **GUI migration note** (the worker writes it, before merge):
   `D:\Dev\FeatureRequests\pdfcer-gui\note_X166_pass961_history_and_subhandles.md`.

## Rejected

- `deskew_mut` -> `page_ops_mut`: `pdfcer-pageops` does not depend on `pdfcer-deskew`; the move
  is a new feature-to-feature edge, forbidden by decision 236 item 4.
- `import_editable` -> `import_mut`: `ImportMut` is foreign and the body writes edit state,
  which `tools/check-session-write-path.py` confines to `pdfcer-session`.

**Fallback** if any item above turns out to need an edge: `preflight(_mut)` ->
`output(_mut).preflight()`.

## Consequences

- No behaviour change; `xc: none "receiver change only, behaviour-neutral"`. No `FEATURES.md` row moves.
- Forwarders are excluded from the gate's count, so the type reaches 49 when the Pass lands.
