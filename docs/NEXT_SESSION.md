# NEXT_SESSION.md — engineer handoff

**Read this first on resume**, then the newest `docs/SESSION_LOG.md` entry.
Engineer-owned; current state only, replaced each session. Older hand-off
paragraphs are in `docs/history/next-session-through-2026-12-21.md`.

## State

- **Released:** `v0.199.0`, tag on `7b27d87a`. OneDrive `pdfcer2` = 0.199.0, `pdfcer1` = 0.198.0, so the next release writes `pdfcer1`.
- **crates.io is NOT published** (decision 231).
- **HEAD of `x-filing`:** read it with `git log -1`; `origin/main` trails it until the next push.
- **Core production lines: 17,093 (CORRECTED count, after `Pass 940.0`; 17,626 after `939.0`; 17,778 after `938.0`; 20,770 after `937.0`; 21,034 after `936.0`; 21,958 after `935.0`; 22,907 after `934.0`; 23,041 after `933.0`; 23,412 after `932.0`; 24,263 after `929.0`; 24,999 after `928.0`; 25,646 after `927.0`; 25,947 after `926.0`; 28,170 after `925.0`; 30,730 after `924.0`, 32,523 after `923.0`, 35,195 after `922.0`, 36,243 after `921.0`, 36,874 after `920.0`).** Earlier figures in this file, ROADMAP and SESSION_LOG (48,312 at `v0.199.0` ... 38,260 after `919.0`) are on the OLD basis, which wrongly included test-only code: `edit/redact_tests/` (1,292 lines) and `test_pdf.rs` (28 lines); old basis after 920.0 = 38,194. Use only the corrected recipe below from now on; re-measure after every split and tell the operator the number.
- **Shipped after the release:** `Pass 905.0` (pagemarks refuse a header, footer or Bates line wider than its page; pdfcraft `X178`) and `Pass 906.0` (fonts keep the program when `/Differences` is malformed; pdfcraft `X180`).
- **Shipped:** `Pass 907.0`, `909.0`, `910.0`, `911.0`, `912.0`, `913.0`, `914.0` and `915.0` (text scan, icon and attachment annotations, Replace Text, deletion guards, annotation burn, free-text rebake, PDF/A attachment removal, PDF/A XFA and signature steps, page-model memo), core moves (core 38,911 production lines; `edit.rs` 4,817; `EditSession` inherent methods 373). `915.0` added the layering edge `pdfcer-preflight` -> `pdfcer-forms`.
- **Shipped:** `Pass 916.0` (pdfcraft `X188`, merge `2879ab2c`): layer property edits hold on chained, shared and malformed optional-content values; Print/Export states count only under a matching `/AS` application.
- **Shipped:** `Pass 917.0` (merge `582d9817`): field read, field copy and free-angle `turn_widget` -> `pdfcer-forms`; core now **38,672** production lines; no new layering edge. Follow-up `387d5905` documented the `Values` constructor (`916.0`).
- **Shipped:** `Pass 918.0` (merge `891c84d6`): paste preview and mixed `cut_selection` -> `pdfcer-vector`, page clipboard -> `pdfcer-pageops`; core now **38,536** production lines; no new edge. Gate fix `5c3af990`: `check-bypass-paths.sh` 21 min -> 6 s.
- **Shipped:** `Pass 919.0` (merge `ff36ea93`): `MarkupOptions` -> `pdfcer-vector`, find-and-mark redaction engine -> `pdfcer-text-edit`; core now **38,260** production lines; new edge `pdfcer-text-edit` -> `pdfcer-redact` (59 crates, 69 edges).
- **Shipped:** `Pass 920.0` (merge `d90ac3a2`): PDF/A and PDF/X conversions share one undo-transaction layer (`pdfcer-preflight` `verbs/conversion_txn.rs`; `EditSession` implements `UndoGroupHost`); core **36,874** corrected (38,194 old basis); no new edge (59 crates, 69 edges). Not moved: the PDF/A orchestrator (needs a new crate plus ~16 hooks for ~100 lines; `EmbedRequest` lives in `pdfcer-fontsub`, which depends on preflight).
- **Verb bodies in core are exhausted:** the `edit.rs` survey (`page_text_walk` 50, `find_or_create_dimension_group_with` 34, `text_walk_deps` 28, `new` 26, `free_xobject_name` 24, ...) found only session-bound functions and forwarders. **The remaining lever is relocating whole edit handle TYPES** over a host trait.
- **Handle TYPES still in core after 928.0:** the redaction search/state wrappers, the `Signing` read handle and `paste_objects` (session-bound). `text_handle`: nothing left to move; the bodies left in 922-927 and what remains is deprecated forwarders, `set_format` (kept in core by design) and `search_text`, which calls `EditSession::scan_text_matches`. `edit.rs` itself (~4,200 lines) is the next big target.
- **Next split candidates / blockers:** (`link_handle/named_dest.rs` moved in `Pass 922.0`; `annot_handle/` moved in `Pass 923.0`; the form-group bodies moved in `Pass 928.0`.) `find_or_create_dimension_group_with` (ce dimension groups, ~50 lines) borrows `EditSession` through `dimensions_mut()`.
- **Declined:** `Pass 904.0` (`X187`); reopenable only once deskew and text editing leave core.
- **Shipped:** `Pass 921.0` (merge `e4cdd581`): bookmark handles -> `pdfcer-annot` (`OutlineHost`), attachment handles -> `pdfcer-attach` (`AttachHost`); core keeps aliases, impls, accessors and forwarders; `AttachFileOptions::validate()` now returns `MarkupDateError`. Core **36,243** corrected; no new edge. Skipped: `link`, `sign`, `three_d`, `compare_marks` (bodies must move behind host hooks first).
- **Shipped:** `Pass 922.0` (merge `0ec97389`): link handles -> `pdfcer-forms`, `add_named_destination` -> `pdfcer-annot` (`OutlineHost::named_destination_object` replaces `DestinationResolver`), 3D handle and `add_3d_annotation` -> `pdfcer-threed`, `AnnotationShapes`/`Mut` -> `pdfcer-vector`; core keeps aliases and forwarders; core **35,195** corrected (-1,048); new edges `pdfcer-threed` -> `pdfcer-forms` / `pdfcer-vector` (59 crates, 71 edges).
- **Shipped:** `Pass 923.0` (merge `0cb58a26`): `Annotations`/`AnnotationsMut` -> `pdfcer-vector` (`verbs/annot_handle/`, `AnnotHost: MarkupAuthorHost`); core keeps wrapper structs (`Deref`/`DerefMut`, not aliases, because core's extension files add inherent methods); core **32,523** corrected (-2,672); new edge `pdfcer-vector` -> `pdfcer-attach` (59 crates, 72 edges).
- **Shipped:** `Pass 924.0` (merge `caf60bed`): `Forms`/`FormsMut` -> `pdfcer-forms` (`verbs/form_handle/`, `FormsHost`); core keeps wrapper structs, accessors, forwarders and extension files; `AdoptOutcome`/`FieldCut`/`RichFillOutcome` re-exported; core **30,730** corrected (-1,793); no new edge. `923.0` (`0cb58a26`) and `924.0` are pushed, CI green.
- **Shipped:** `Pass 925.0` (merge `46529f32`): ce dimension handle -> `pdfcer-dimension` (`DimensionHost`), redaction mark/apply verbs -> `pdfcer-redact` (`RedactHost`), path node handle -> `pdfcer-vector` (`NodeHost`); core keeps aliases, host impls, accessors, forwarders, the redaction wrappers and the search/state/metadata-remove/redact-outside files (search stays: `pdfcer-text-edit` depends on `pdfcer-redact`, a move would cycle); core **28,170** corrected (-2,560); no new edge.
- **Shipped:** `Pass 926.0` (merge `657e3bfd`): `page_handle` -> `pdfcer-pageops`, `object_handle` -> `pdfcer-vector` (`paste_objects` stays: session-bound), `SigningMut` -> `pdfcer-sign` (read handle `Signing` stays); core **25,947** corrected (-2,223); no new edge. `925.0` is pushed (`bb915147`), CI green.
- **Shipped:** `Pass 927.0` (merge `50bccce6`): PDF/X conversion -> `pdfcer-preflight` `verbs/pdfx_convert.rs` (shared `ConversionHost`), PDF/UA fixup run -> `verbs/pdfua_fix.rs` (`PdfuaFixHost`); core **25,646** corrected (-301); new edge `pdfcer-preflight` -> `pdfcer-pageops` (`PageBoxEdit`). `926.0` is pushed (`4e778dc4`), CI green.
- **Shipped:** `Pass 928.0` (merge `cb7fb01e`, lead's fix-up `1652a583`): content-mark bodies -> `pdfcer-text-edit` `verbs/content_mark.rs` (`ObjectEditError` gains `HandSignature`), form-group bodies -> `pdfcer_vector::verbs::form_group`; core **24,999** corrected (-647); no manifest change, no new edge. `927.0` is pushed (`5ef7afeb`), CI green.
- **Shipped:** `Pass 929.0` (merge `48969912`): replace-image body -> `pdfcer-deskew` `replace.rs`, hairline-fix body -> `pdfcer-preflight` (`pdfcer-vector` `guard` / `page_at` now `pub`), `format_texts` body -> `pdfcer-text-edit` over `TextHost`, history export/import codec -> `pdfcer-session` `history_transfer.rs`; core **24,263** corrected (-736); no new edge. `928.0` is pushed (`16da225d`), CI green.
- **Shipped:** `Pass 930.0` (merge `932cfa7a`): printer's-marks body -> `pdfcer-pageops` (`PageEditError::PrinterMarks`, mapped in `pdfcer-edit-error`), bake-appearances body -> `pdfcer-vector`, decoration-refresh body -> `pdfcer-text-edit` (core keeps `structure_notes` and a thin wrapper); core **23,753** corrected (-510); no new edge. `929.0` is pushed (`f55e8594`), CI green. `930.0` is pushed to `main` as `9414f965`, CI green.
- **Shipped:** `Pass 931.0` (merge `b4592198`): redact state verbs -> `pdfcer-redact`, search-and-redact -> `pdfcer-text-edit` (`mark_by_search` / `mark_by_pattern`), compare-mark wording and geometry -> `pdfcer-compare` `marks.rs`; core **23,500** corrected (-253); no new edge.
- **Shipped:** `Pass 932.0` (merge `4d26f566`): document-language verbs -> `pdfcer-preflight` (`TitleFault::LanguageTagMalformed`), read-only placed-image lookups -> `pdfcer-deskew` `placed.rs` (`PlacedFault` -> `EditError`); core **23,412** corrected (-88); no new edge.
- **Shipped:** `Pass 933.0` (merge `b675163e`): pasted ce dimension carry body -> `pdfcer-vector` `verbs/paste_dimension_carry.rs` (generic over `SessionHost`), `RegionExport` / `RegionReport` -> `pdfcer-vector` `verbs/region/report.rs` (core re-exports); core **23,041** corrected (-371); no new edge. `931.0` and `932.0` are pushed (`06566ea4`), CI green.
- **Shipped:** `Pass 934.0` (merge `e15dee11`): free-XObject-name lookup -> `pdfcer-session`, text-walk dependency scan -> `pdfcer-text-edit`, find-or-create ce dimension group -> `pdfcer-dimension`; core **22,907** corrected (-134); no manifest change, no new edge. `933.0`'s filing (`dccf60f9`) is pushed. Skipped: thin forwarders, encryption-gated embed refusals, `named_destination_reference` (`EditError`), `ObjectsLayerChange` vs `LayerMove` (needs `vector -> layers`).
- **Shipped:** `Pass 935.0` (merged tree `580fae2a`): 76 unused deprecated `forwarder: gui` `EditSession` forwarders deleted (100 kept); core **21,958** corrected (-949); core-api verb count 490 -> 414; `check-cited-verbs-exist.py` reads every crate. `934.0`'s filing (`82e82048`) is pushed.
- **Shipped:** `Pass 936.0` (head `c8918233`, merge `eb7c4c02`): `editable` -> `pdfcer-model`, §7.6.7 wrapper detector -> `pdfcer-attach` (core re-exports both); core **21,034** corrected (-924); no new edge, no `docs/core-api` change.
- **Shipped:** `Pass 937.0` (merge `e3be0a8f`, `30ad32b1`): PDF/A conversion -> new crate `pdfcer-pdfa-convert` (`PdfaHost` trait, tier 3, never depends on core; breaks the fontsub -> preflight cycle); core **20,770** corrected (-264); no public path change.
- **Shipped:** `Pass 938.0` (merge `bf850996`): all 253 remaining `forwarder: gui` forwarders deleted (`check-forwarders.py` 0); core **17,778** corrected (-2,992); core-api verb count 414 -> 161. The `X166` forwarder replies are fully processed; nothing is owed to or from the GUI on them.
- **Owed (small):** `RUSTDOCFLAGS=-Dwarnings cargo doc -p pdfcer-core` fails already (about 10 links to private items or redundant link targets in `edit.rs` and `text_handle/replace.rs`); CI denies only broken links, so it is not red. `docs/core-api` verb tables still describe about 300 rows by the old `EditSession` names.
- **Shipped:** `Pass 939.0` (merge `7a17d6e5`, `562c8632`): redaction full-rewrite helpers -> `pdfcer-redact`, font embed/unembed verbs -> `pdfcer-fontsub` (`FontSubHost`), memoised text walk -> `pdfcer-text-edit`, `changes_structure` -> `pdfcer-session`; core **17,626** corrected (-152); `edit.rs` 3,777; no new crate or edge.
- **Shipped:** `Pass 940.0` (merge `358b03e5`): PDF/A colour, annotation-bake, forbidden-annotation and appearance steps -> `pdfcer-pdfa-convert` (widened `PdfaHost`), `attach_pasted_anchors` -> `pdfcer-dimension` `verbs/paste_anchors.rs`, region export -> NEW crate `pdfcer-region` (`RegionHost`, tier 3; 61 crates; ce-dimension lookup stays in core on `xcut::classify_annot`); core **17,093** (-533); no public signature or `docs/core-api` change. Pasted-anchors move has no CLI route (tests only).
- **Owed:** in-core dedupe of a 4x repeated encryption/certification guard (cleanup, not a move).
- **Owed:** `step_downsample` in `apply_fixup_steps.rs` needs optimize types; moving it makes `pdfcer-preflight` depend on optimize (same tier), so it needs a layering exception.
- **Gotcha:** `tools/check-fmt-excluded.py` fails LOCALLY inside a worktree nested under `D:\Dev\pdfcer`: `cargo metadata` in `vendor/ocrcer-core` walks up past the worktree's manifest (which excludes it) to the main checkout's older root manifest. CI checks out un-nested and was green on `8f9fad85`. Not a defect.
- **Next candidate crating work (after `940.0`):** (1) a domain crate for `xcut::classify_annot`, which unblocks `pdfcer-region`'s ce-dimension lookup; (2) `batch.rs` / `optimize.rs` fold-state untangling; (3) the 4x repeated in-core encryption/certification guard. Not candidates: `text_handle` runs/preview/find and `redact_handle` search already delegate (mostly doc comments); `deskew.rs` already delegates.
- **In progress:** none.
- **Next free:** Pass `941.0`, decision `236`.
- **Machine gotcha:** two parallel full workspace builds give intermittent rustc `0xffffffff` crashes that look like compile failures; verify alone with `RUSTC_WRAPPER=` and `-j 2`.
- **Push rule:** push `$SHA:main` with the SHA captured at gate start, never `x-filing:main`. `e4cdd581` reached `origin/main` before its filing (branch name resolved late), leaving CI's commits-filed audit red until the 1968th filing landed.

## How the crate splits are done

- Each moved feature goes to a new crate from its first commit: workspace dependency, `#![forbid(unsafe_code)]`, clippy lint block, README, a robustness test, the five lists in `.github/workflows/ci.yml`, an entry in `crate-layering.toml`.
- Re-export at the old path so public paths do not change. Core internals the moved code needs are reached through a host trait implemented in core.
- Batch 3-5 moves per worker with `cargo check` between moves; one A/B comparison plus test sweep at the end of the batch.
- One `CARGO_TARGET_DIR` per worktree; never remove a worker's worktree until its final report arrives.
- Core line count (CORRECTED recipe, from `Pass 920.0`; adds `! -path '*_tests/*' ! -name test_pdf.rs`):
  `find crates/pdfcer-core/src -name '*.rs' ! -name tests.rs ! -name '*_tests.rs' ! -path '*_tests/*' ! -name test_pdf.rs ! -path '*/tests/*' -print0 | xargs -0 awk 'FNR==1{s=0} /^[ \t]*#\[cfg\(test\)\]/{s=1} !s{n++} END{print n}'`

## Inbound channels

Check every session: the OPEN rows of `D:\Dev\FeatureRequests\pdfce_FeatureRequests\INDEX.md`, the pdfcer-gui channel, and GitHub issues.

## Owed

- Refresh stale `ecdsa` 0.17.0 pins in `fuzz/` and `tools/*/Cargo.lock`.
- `Pass 852.0` tests: the 32-deep parent count fix and the cyclic displaced-chain case.
- `Pass 844.0` (Backlog): encrypted re-save nondeterminism seen in A/B runs.
- `merge-document` A/B: every case refused on both sides; cause not investigated.
- `--shared-measure new|reuse=N` (`Pass 880.0`): notice to pdfcer-gui.
- `Pass 883.0` reply gaps: two scaled pages sharing one annotation points at the last copy; a reply on another scaled page than the copy is not repointed; the three-page shared-annotation case and the CLI disclosure text are unverified.
- `Pass 896.0` A/B gaps: about 15 missing-file cases and the `--mode full` marker-colour case never ran.
- `Pass 895.0` A/B is weak (no OCR models ship; every case hits the no-models refusal).
- Fuzz crate still has 23 deprecation warnings and calls deprecated annotation and ce dimension forwarders; migrate before the forwarders are deleted.
- Skipped by `927.0`, still in core: PDF/A conversion (preflight -> fontsub -> preflight cycle: `PdfaConversion` / `PdfaEngines` embed fontsub's `EmbedRequest` / `EmbedPlan`); `compare_marks` (`ResultError::Pages` carries `EditError`, which `pdfcer-compare` cannot name, so a public error type would change); `image_replace`, `hairlines`, `format_batch` (moved by `Pass 929.0`).
- Skipped by `929.0`, still in core: `editable_placed_image`, `repoint_image_placement`, `placed_image` (core internals, shared with deskew and `optimize_fragments`); history wrapper state (`redacted`, `redaction_pending`, `page_memo`, text-walk cache). No CLI subcommand reaches `format_texts` or the history codec, so only core tests cover them.
- Skipped by `928.0`, still in core: `region` (`RegionError` embeds the aggregate `EditError` and `PageOp`; `extract_region` orchestrates layers, forms, annot, redact and pageops through `EditSession`; moving it changes a public error type and needs a host above all of those crates). `928.0` worker CLI A/B only exercised the in-form group paths on `hello.pdf`.
- Skipped by `930.0`, still in core: `batch.rs`, `batch_transform.rs` (no host-trait seam); `dimension_paste_carry.rs`, `dimension_anchor_paste.rs` (need `find_or_create_dimension_group_with`, `undo_top_serial`, `core.state`); `optimize.rs` remainder, `optimize_fragments.rs`, `optimize_budget.rs` (session orchestration). Printer marks has no CLI caller; only `pdfcer-pageops` tests cover it.
- Still in core, blocked on shared machinery: `print_ready`, `deskew`, `annot_handle/forwarders.rs`, `form_handle/mod.rs`, `dimension_handle/mod.rs`, `editable.rs`, `offpage.rs`, `region/mod.rs`.

## Distrust / gotchas

- If rustc dies with 0xffffffff, check `(Get-Process tail).Count` and `D:\Dev\PdfCraft\target\mem-guard.log`: an orphaned `tail -f /dev/null` leak trips PdfCraft's memory guard.
- `D:\Dev\pdfcer` itself is a stale checkout; work in `.claude\worktrees\x-filing`. Librarian dispatches must name the worktree path.
- Read CI colour from GitHub (`gh run list -b main`) after every push; local gates do not show it.
- A/B harness needs identical output file names per side and normalised backslash paths, else false mismatches.
- `check-register-entry-size.py` and `check-cited-commits-exist.py` are not run from the engineer side.
- This hand-off is engineer-reported; git and CI were not re-checked when it was written.

Older hand-off paragraphs: `docs/history/next-session-through-2026-12-21.md` — grep it, do not read it.
