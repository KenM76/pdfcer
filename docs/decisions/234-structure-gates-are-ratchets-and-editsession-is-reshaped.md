# Decision 234 — structure gates are ratchets; EditSession is reshaped into feature handles

Date: 2026-12-04 (1847th filing). Commit `35cb1b37` (`Pass 803.0`) for item 1; item 3
is the plan for `Pass 805.0` and later. Engineer-reported; git and CI not checked by
the filing role. Extends decision 170 (code-structure gate) and decision 230
(feature crates over a session base, `X161`).

## Decides

1. **The structure gates are ratchets, and a god type has a limit.**
   `tools/check-code-structure.py` baselines carry sizes (`<kind> <id> | <size>`);
   a NEW entry, a GREW entry (a listed item larger than its recorded size) and a
   STALE entry each fail; `--write-baseline` only lowers or drops, never adds or
   raises. A `type` kind fails any type with more than **50 inherent methods** per
   crate (trait impls not counted). `tools/check-crate-size.py` `--write-baseline`
   likewise only lowers, and only for listed crates. Six god types are baselined:
   `pdfcer-core::EditSession` 1,177, `pdfcer-render::Interpreter` 90,
   `pdfcer-core::Walk` 76, `pdfcer-core::Painter` 76, `pdfcer-3d::Ctx` 64,
   `pdfcer-core::EditableTextModel` 51. **Why:** the old baselines let a listed
   item grow and let a regenerated baseline admit new debt, so core regrew to a
   380k-line crate.
2. **Operator authorization, 2026-12-04 (verbatim):** *"You can break up the shape
   of the edit session too. Just make a revision before any big change like that.
   This needs to be fixed and then it needs to be made sure that it doesn't happen
   again. Following best practices means just that"*. Also verbatim, same day:
   *"please don't stop work again over something like this that has an answer if
   you ask yourself what best practices would dictate."*
3. **The plan for `EditSession`:**
   - Methods move by feature into **borrowed feature-handle structs**, such as
     `session.dimensions().x()`, with the logic in that feature's crate where
     possible.
   - Each moved public method keeps a `#[deprecated]` forwarder on `EditSession`
     (see item 3a for when it is deleted).
   - **Order:** ce dimensions first, then forms, annotations, pages, text editing,
     redaction, signing, the rest.
   - **A "revision"** is a local git tag `pre-editsession-reshape-N` made before
     each big move, its hash recorded in the Pass filing. **Local only, not
     pushed:** a non-release tag push needs a go-ahead.
   - **`docs/core-api/`** is updated in the same commit as each move.
3a. **Forwarder removal, AMENDED 2026-12-04 (same day, 1847th filing).** Operator
   direction, verbatim: *"Can you make it so pdfcer-gui tells you when to delete the
   forwarder as it has been updated to no longer use it? This would just be for
   features that should have a GUI."* This **replaces** the original rule ("removed
   after `pdfcer-gui` confirms migration or after two releases, whichever comes
   first"), which is superseded and not in force.
   - Each `#[deprecated]` forwarder records the release it shipped in (`since`) and
     whether its feature has a GUI.
   - **Features that have a GUI:** the forwarder is deleted only when `pdfcer-gui`
     sends `D:\Dev\FeatureRequests\pdfce_FeatureRequests\open\reply_X166_migrated_<feature>.md`.
     That file names the old method names and the GUI commit that removed the last
     call. The forwarder is **never deleted on a timer**. If it is still unconfirmed
     two releases later, the engine pings the GUI channel and keeps the forwarder.
   - **Engine-only or CLI-only features:** the forwarder is deleted two releases after
     it ships, and a check enforces this.
   - The engine confirms which release dropped them.
   - Already written into the `X166` request (item 4). Engineer-reported; the
     enforcing check is not yet built (owed with `Pass 805.0`).
4. **`pdfcer-gui` was told** in
   `D:\Dev\FeatureRequests\pdfcer-gui\request_X166_editsession_reshape_prepare_and_migrate.md`:
   an inventory of the methods it calls, a per-feature seam on the GUI side,
   deprecations treated as tasks, and the same ratchet plus type gate in
   `pdfcer-gui`.

## Consequences

- `EditSession` at 1,177 inherent methods is 23.5x the limit of 50. It stays in the
  baseline until the reshape brings it down; each slice should lower its recorded
  size (`--write-baseline` records the drop), and the ratchet fails a change that
  adds methods.
- A `git mv`'d file keeps its baselined debt only by renaming its baseline line by
  hand; the gate does not follow renames.
- First slice is `Pass 805.0`, ce dimensions.
