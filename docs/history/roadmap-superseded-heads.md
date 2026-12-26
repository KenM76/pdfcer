# ROADMAP superseded heads and parked notes

Moved verbatim out of `docs/ROADMAP.md` `## Next up`, where they sat after the newest item. History: search, do not read.

> **Superseded head (2014th filing; NEWEST): `v0.202.0` RELEASE IN PROGRESS.** Bump `f68ebede` on `6d33d1fa`; ships `Pass 955.0` and `Pass 956.0`; OneDrive `pdfcer1` gets 0.202.0, `pdfcer2` keeps 0.201.0; gates green except three worktree-only artefacts. Published in the 2015th filing; entry at the top of *Shipped*.

> **Superseded head (2012th filing): `Pass 955.0` SHIPPED (`X191`, `03cb01ac`, merged `5547409f`); `Pass 956.0` FILED and IN FLIGHT (opened on discovery during 955.0).** Shipped in the 2013th filing.

> **Superseded head (2011th filing): `Pass 955.0` FILED and IN FLIGHT (`X191`).** Shipped in the 2012th filing; entry at the top of *Shipped*.

> **Superseded head (2000th filing): `v0.201.0` RELEASE IN PROGRESS; the release now tags on top of the 2000th filing (addendum to `Pass 949.0`: `26f8fe8a` documents `ScaleWork::new`, which `b732508e` widened to `pub(super)` undocumented, failing `check-public-fns-documented` in `run-gates.sh`; the worker's pre-merge gate set omitted that gate).** Previous head (1999th), version bump `d7d30b87`: Engineer-reported: "chore: bump version to 0.201.0" changes `Cargo.toml`, `Cargo.lock` and `fuzz/Cargo.lock`; parent `60fa4b6d` (the 1998th filing). The fuzz lockfile also drops the four core edges `pdfcer-3d-annot`, `pdfcer-color`, `pdfcer-function`, `pdfcer-pkix`, which `Pass 950.0` moved to core dev-dependencies. Ships `Pass 945.4`, `949.0` (`G355`) and `950.0` (`G356`). OneDrive: `pdfcer2` gets 0.201.0, `pdfcer1` keeps 0.200.0. Package, smoke, OneDrive, GitHub not yet done; a later filing records publication. `FEATURES.md`: no change. Next free Pass `951.0`; decision `237`. Git, CI, GitHub and OneDrive not checked from here (no shell).
>
> **Superseded head (1994th filing): `v0.200.0` PUBLISHED; no release in flight.** Tag on `59d5bf3c` (1993rd filing; bump `067a1e85`), CI green at `59d5bf3c`; GitHub release 8 assets; OneDrive `pdfcer1` = 0.200.0, `pdfcer2` = 0.199.0 (**the next release writes `pdfcer2`**); crates.io not published (decision 231). Entry at the top of *Shipped*. Minted `Pass 948.0` (build-info describe `--match 'v*'`); **SHIPPED `b9030076`, 1995th filing, top of *Shipped*.** `FEATURES.md`: no change. Next free Pass `949.0`; decision `237`. Engineer-reported; git, CI, GitHub and OneDrive not checked from here (no shell).
>
> **Superseded head (1993rd filing): `v0.200.0` RELEASE IN PROGRESS, version bump `067a1e85`.** Engineer-reported: "chore: bump version to 0.200.0" changes `Cargo.toml`, `Cargo.lock` and `fuzz/Cargo.lock`, version lines only; no third-party dependency drift was verified. Parent `d5ffa2f5` (main), CI green on it. OneDrive: `pdfcer1` gets 0.200.0, `pdfcer2` keeps 0.199.0. OCR code and models unchanged since `v0.199.0`, so the three OCR add-on assets are re-published unchanged. Tag to be placed on this filing commit. Package, smoke, OneDrive, GitHub not yet done; a later filing records publication. `FEATURES.md`: no change. Next free Pass `948.0`; decision `237`. Git, CI, GitHub and OneDrive not checked from here (no shell).
>
> **Superseded head (1990th filing): `Pass 945.0`-`947.x` FILED (decision 236, EditSession facade redesign), nothing shipped.** Operator, 2026-12-24: "Go ahead and do the redesign." Plan: thin `EditSession` to at most 49 inherent methods by moving verbs onto feature handles; decision `docs/decisions/236-editsession-facade-thinned-onto-feature-handles.md`. In flight (engineer-reported): `945.0` and `945.1` + `945.2`. Next free Pass `948.0`; decision `237`. Pass IDs `945.0`-`947.x` grep-checked unused across `docs/` before filing. **Every entry below: ObjectKind x Op cells none (relocation, no behaviour change); `FEATURES.md` rows unaffected; `xc: none "facade restructure, no behaviour change"`.** Git and CI not checked from here (no shell).

> **Superseded head (1981st filing): no queued item; nothing in flight.** `Pass 935.0` shipped (see *Shipped*). **Owed (cross-project):** `pdfcer-gui` migrates its 100 remaining old-name forwarder calls to the handle form (`D:\Dev\FeatureRequests\pdfcer-gui\note_X166_forwarders_still_called.md`; reply `reply_X166_migrated_<batch>.md`), then those 100 forwarders are deleted. Next free Pass `936.0`; decision `236`. `FEATURES.md`: no change. Engineer-reported; git and CI not checked from here (no shell).
>
> **Superseded head (1948th filing): `Pass 905.0` (`X178`) and `Pass 906.0` (`X180`) FILED, both defect fixes, nothing started.** Items sit below, after the `Pass 899.0`-`903.0` pointer, ahead of `Pass 801.1-801.16`. `FEATURES.md`: no change (no capability box moves; any touched row gets `xc: none "defect fix, no new kind/op"` when the fix ships). Next free Pass `907.0`; decision `236`. Pass IDs `905.0`-`907.0` grep-checked unused across `docs/` before filing. Git, CI, GitHub and OneDrive not checked from here (no shell).
>
> **Superseded head (1947th filing): `v0.199.0` PUBLISHED; no release in flight; Next up has no head item.** Tag on `7b27d87a`, CI run `50929753239` green; GitHub release 8 assets; OneDrive `pdfcer2` = 0.199.0, `pdfcer1` = 0.198.0 (**the next release writes `pdfcer1`**); crates.io not published (decision 231). Entry at the top of *Shipped*. `FEATURES.md`: no change. Next free Pass `905.0`; decision `236`. Engineer-reported; git, CI, GitHub and OneDrive not checked from here.
>
> **Superseded head (1946th filing): `v0.199.0` RELEASE IN PROGRESS, version bump `1dfc0eab`.** Engineer-reported: workspace version and all 53 internal path-dependency pins in `Cargo.toml` moved 0.198.0 -> 0.199.0; `Cargo.lock` and `fuzz/Cargo.lock` refreshed (`cargo update -w`). Carries `Pass 899.0`-`903.0` (five new crates). Package, smoke, OneDrive (`pdfcer2`), GitHub and crates.io not yet done; a later filing records publication. Prior head (1945th): `899.0`-`903.0` SHIPPED, `904.0` DECLINED; the crate-split requests `X181`-`X187` are closed (`X183` never had a request file). Next free Pass `905.0`; decision `236`. Git, CI, GitHub and OneDrive not checked from here.

> **Superseded head (1943rd filing): `v0.198.0` PUBLISHED; no release in flight; Next up has no head item.** Tag on `98619b71`, CI run `49728193318` green; GitHub release 8 assets; OneDrive `pdfcer1` = 0.198.0, `pdfcer2` = 0.197.0 (**the next release writes `pdfcer2`**); no channel notice (no GUI-facing change). The 20 Shipped headings `879.0`-`898.0` are re-marked "released in `v0.198.0`". Work paused by Ken until Monday 2026-12-21 11:00; resume candidates are listed in the 1940th / 1941st `NEXT_SESSION.md` paragraphs. `FEATURES.md`: no change. Next free Pass `899.0`; decision `236`. Engineer-reported; git, CI, GitHub and OneDrive not checked from here.
>
> **Superseded head (1942nd filing): `v0.198.0` RELEASE IN PROGRESS (Ken, 2026-12-15).** Version bump `fb8d462c` ("chore: bump version to 0.198.0") sits on `ee8b7278` (1941st filing). It carries everything since `v0.197.0` (tag on `8ed4e33f`): every Shipped heading below marked "unreleased" (`Pass 879.0`-`898.0`) will read "released in `v0.198.0`" at the publish filing; they were not re-marked individually now. Pre-release verify green on `6223a89d` (40 steps) plus register gates green on `ee8b7278`. **Not yet done:** tag, package, fresh-folder smoke, GitHub release, OneDrive slot `pdfcer1` (`pdfcer2` holds `0.197.0`), channel notice. Work is paused by Ken until Monday 2026-12-21 11:00 after the release. `FEATURES.md`: no change. Next free Pass `899.0`; decision `236`. Engineer-reported; git, CI, GitHub and OneDrive not checked from here.
>
> **Superseded head (1937th filing, amended): `Pass 885.0`, `886.0`, `887.0`, `888.0`, `889.0` and `890.0` SHIPPED, unreleased (see *Shipped*); no release in flight; Next up has no head item.** All `X161` crate moves. Core production lines 59,610 -> **54,715** (-4,895 = 59,610 - 54,715). Backlog `Pass 891.0` (vector / text moves via `ObjectHost` / `TextHost`) and `892.0` (new `OptimizeHost`, `edit/optimize*.rs` -> `pdfcer-optimize`) in flight. Next free Pass `893.0`; decision `236`. Engineer-reported; git, CI, GitHub and OneDrive not checked from here.
>
> **Superseded head (1936th filing): `Pass 879.0`, `880.0`, `881.0`, `882.0`, `883.0` and `884.0` SHIPPED, unreleased (see *Shipped*); no release in flight; Next up has no head item.** The six land on `x-filing` (`91e84d9c`..`a7123b6e`) and push to `main` as a fast-forward with this filing. `v0.197.0` is still the latest release; the next release writes OneDrive `pdfcer1`. Core production lines 60,568 -> **59,610**. Backlog `Pass 886.0` filed (page-import pipeline into `pdfcer-pageops`). Next free Pass `887.0`; decision `236`. Engineer-reported; git, CI, GitHub and OneDrive not checked from here.
>
> **Superseded head (1935th filing): `v0.197.0` PUBLISHED; `Pass 879.0`, `880.0`, `881.0` FILED.** All three shipped in the 1936th filing. Tag on `8ed4e33f`, CI run `49561319431` green; OneDrive `pdfcer2` = 0.197.0, `pdfcer1` = 0.196.0.
>
> **Superseded head (1934th filing): `v0.197.0` RELEASE IN PROGRESS (Ken, 2026-12-15).** Version bump `5f886802` ("chore: bump version to 0.197.0") sits on `1970f1a1` (1933rd filing). It carries everything since `v0.196.0` (tag on `26c43906`): every Shipped heading below marked "unreleased" (`Pass 842.0`-`878.0`, the `X161` core splits) will read "released in `v0.197.0`" at the publish filing; they were not re-marked individually now. Pre-release verify green on `ddb3aff9` (1933rd entry). **Not yet done:** tag, package, fresh-folder smoke, GitHub release, OneDrive slot `pdfcer2` (`pdfcer1` holds `0.196.0`), channel notice. `FEATURES.md`: no change. Next free Pass `879.0`; decision `236`. Engineer-reported; git, CI not checked from here.
>
> **Superseded head (1930th filing): `Pass 867.0` (10 commits, `94c3617a`..`c10e2c2d`), `Pass 869.0` (`e14fa145`, `79254b0f`, `24334dcc`, `f470c0d8`, `cecde497`) and `Pass 870.0` (`c6dd03a3`..`da210024`, 8 commits; `X161`) SHIPPED, unreleased (see *Shipped*):** form-field authoring into `pdfcer-forms`; layer planners into `pdfcer-attach` and `MarkupNote` into `pdfcer-annot`; annotation grouping into `pdfcer-annot`, markup appearance readers into `pdfcer-forms`, resize into `pdfcer-vector`. Core production lines 75,482 -> **69,697** (867 + 869) -> **68,355** (870); `edit.rs` alone **18,512**. A/B 149 / 44 / 752 cases, no real differences (encrypted noise only on 867). **In flight: `Pass 871.0`** (unblocking style, geometry, flatten, media, create and the forwarders). Next free Pass `872.0`; decision `236`. Engineer-reported; git, CI not checked from here.
>
> **Superseded head (1929th filing): `Pass 868.0` (`e9065c81`, `2b856744`, `56d27199`, `b1d6a0b0`, `7011b6ec`, `d0d9f100`, `79840c91`, `e6ede070`, `aceea9fe`, `bbb6116b`; `X161`) SHIPPED, unreleased (see *Shipped*):** the first breakup of `crates/pdfcer-core/src/edit.rs`: option and outcome TYPES (no verb bodies) moved to `pdfcer-text-edit`, `pdfcer-import`, `pdfcer-pageops`, `pdfcer-vector` and `pdfcer-attach`; re-exported from `pdfcer_core::edit`; no new edge. `edit.rs` 33,149 -> **30,272**; core production lines 78,361 -> **75,482** (merged with `866.0`). A/B 68 cases, 65 identical (3 encrypted noise). **In flight: `Pass 867.0`** (form authoring into `pdfcer-forms`). Next free Pass `869.0`; decision `236`. Engineer-reported; git, CI not checked from here.
>
> **Superseded head (1928th filing): `Pass 866.0` (`559caf00`, `75541e96`, `36b0b2eb`, `68683528`, `39d2ff48`; `X161`) SHIPPED, unreleased (see *Shipped*):** link annotation verbs into `pdfcer-forms`; insert-outline source reader and pruning into `pdfcer-pageops`; preflight fix-up reach and profile planning into `pdfcer-preflight`; no new edge. Core production lines 79,200 -> **78,361** (-839 on the worker's base). A/B 225 cases, 0 real differences. Stayed in core: outline carry, fix-up step execution, `page_import.rs`, `*_guarded` helpers (session-coupled). **In flight: `Pass 867.0`** (form authoring: `author_text` / `author_button`, `insert_fields`, `field_paste`, `xfa_materialize` -> `pdfcer-forms`). Next free Pass `868.0`; decision `236`. Engineer-reported; git, CI not checked from here.
>
> **Superseded head (1927th filing): `Pass 865.0` (`49a9de8f`, `a0723432`, `deebbbba`, `d56bd5c9`, `76a0b2b1`; `X161`) SHIPPED, unreleased (see *Shipped*):** button-appearance chain (checkbox / radio / push-button /AP, icon fitting), widget rotate and move, and the property-edit redraw into `pdfcer-forms`; no new edge or dependency. Core production lines 80,456 -> **79,200** (-1,256). A/B 90 steps, 0 differences (three edit-field steps compared on error output only). Stayed in core: `field_edit`, `edit_widget` half of `widget_edit` (core-only input types). **In flight: `Pass 866.0`** (`link.rs`, `insert_outline.rs`, `apply_fixup`, `page_import` out of core). Next free Pass `867.0`; decision `236`. Engineer-reported; git, CI not checked from here.
>
> **Superseded head (1926th filing): `Pass 864.0` (`5c1a795e`..`eb0046e5`, 6 commits; `X161`) SHIPPED, unreleased (see *Shipped*):** /Info and XMP editing into the NEW crate `pdfcer-metadata`; PDF/A and PDF/X claim writers, PDF/A annotation settling and transparency neutralising / report rows into `pdfcer-preflight`; new edge preflight -> metadata. Core production lines 83,201 -> **80,456** (-2,745). A/B 216 runs, 0 diffs (some fixtures excluded as non-deterministic). Stayed in core: `print_ready.rs`, PDF/A conversion types. **In flight: `Pass 865.0`** (button-appearance chain + form `field_edit` / `widget_edit` / `widgets` -> `pdfcer-forms`). Next free Pass `866.0`; decision `236`. Engineer-reported; git, CI not checked from here.
>
> **Superseded head (1925th filing): `Pass 863.0` (`6ddff864`..`68de03e1` on `x-filing`, 5 commits, pushed with this filing; `X161`) SHIPPED, unreleased (see *Shipped*):** optimize family (catalog version, Brotli ext, image copies, matte masks, stream planning, live-object walks, font re-subset, clean-up readers) into `pdfcer-optimize`; new edge `pdfcer-optimize` -> `pdfcer-annot`. Core production lines 84,528 -> **83,201** (-1,327). A/B 336 runs, 0 diffs (`lower-version` tests only). First batched worker: one verify for 5 commits. **In flight: `Pass 864.0`** (batch worker: PDF/A + PDF/X claims -> preflight, `print_ready` + `flatten_transparency` -> prepress, `xmp_rewrite` + `info_entries` -> metadata). Next free Pass `865.0`; decision `236`. Engineer-reported; git, CI not checked from here.
>
> **Superseded head (1924th filing): `Pass 860.0` (`db64b437`) and `Pass 862.0` (`07ec1918`) SHIPPED on main, unreleased, pushed with this filing (`X161`; see *Shipped*), plus follow-ups `82e3e9a1` (clippy) and `83fd03e4` (ecdsa RUSTSEC-2026-0675).** `860.0`: form appearance engine and fill / choice / reset / button-state / import verbs into `pdfcer-forms` via a `FormHost` trait; `862.0`: optimize planning helpers into `pdfcer-optimize::verbs` (`optimize.rs` 620 -> 397). Core production lines 86,497 -> **84,528** (-1,969 = 86,497 - 84,528, both Passes). A/B 122 and 336 cases, 0 diffs. **In flight: `Pass 863.0`** (optimize siblings first, the first batched worker). **Operator direction: batch 3-5 move groups per verify cycle** (cargo check between, one full A/B + test sweep at the end, one commit per group). **Distrust: read CI colour from GitHub (`gh run list -b main`) after every push; four red runs went unnoticed.** **Owed:** refresh the stale `ecdsa` pins in `fuzz/` and `tools/*/Cargo.lock`; the next forms target is the ~2,000-line button-appearance chain in `edit.rs`; the 852.0 tests; `Pass 844.0`; `merge-document` A/B refusals. Next free Pass `864.0`; decision `236`. Engineer-reported; git, CI and gates not checked from here beyond the two gate scripts named in the 1924th `SESSION_LOG.md` entry.
>
> **Superseded head (1923rd filing): `Pass 861.0` (`5051ec51` on `x-filing`, cherry-pick of worker `f61eff13` plus one integration change, pushed with this filing; `X161`, decisions 230, 234, 235) SHIPPED, unreleased (see *Shipped*):** the annotation-deletion cascade moved from core `edit/annot_handle` into `pdfcer_annot::verbs` (`delete.rs`); `AnnotationDeletion` / `AnnotationDeletionRoute` moved to `pdfcer_annot::annot_change` and are re-exported; core keeps a thin `delete_annotation`. `#[non_exhaustive]` removed from `AnnotationDeletionRoute` so core's route `match` stays exhaustive (compile error over runtime refusal). Core production lines 87,114 -> **86,497** (-617); `delete_annotation` baseline entry removed (491 entries); no new layering edge. **Finding: per-move yield is falling (annot ~13% movable, ~330 of ~2,600 real lines) because what remains is tied to core-only machinery; the next phase is untangling shared helpers (e.g. ~2,000 lines of button-appearance code in `edit.rs` blocking the rest of `form_handle`), not moving handles.** **In flight: `Pass 860.0`** (form-field appearance verbs into `pdfcer-forms`, A/B running). **Owed:** the 852.0 tests; `Pass 844.0`; `merge-document` A/B refusals; `check-fmt-excluded` fails (pre-existing). **Not run:** cargo-fuzz, packaging smoke, full wasm32 list. Next free Pass `862.0`; decision `236`. Engineer-reported; git, CI and gates not checked from here.
>
> **Superseded head (1922nd filing): `Pass 859.0` (`cb90c5e2` on `x-filing`, cherry-pick of worker `89f27577`, pushed with this filing; `X161`, decisions 230, 234, 235) SHIPPED, unreleased (see *Shipped*):** form-field delete / rename verbs (`delete_field`, `delete_field_group` + preview, `delete_widget`, `rename_field`) moved from core `edit/form_handle` into `pdfcer_forms::verbs`; core production lines 88,492 -> **87,114** (-1,378); `edit.rs` 29,160 -> 28,190; methods unchanged; five baseline entries re-keyed, none grown. **Caveat: the A/B ran before the worker's helper split.** **Stayed in core:** appearance-regenerating verbs (need `regen_field_appearance`), authoring (preflight + placement helpers), structure (`flatten`, `adopt`, `paste`). **In flight: `Pass 860.0`** (form-field appearance-regenerating verbs: `fill`, `reset`, `choice`, `field_edit`, `widget_edit`, `widgets` into `pdfcer-forms`, via a `FormHost` trait or by moving `regen_field_appearance` down; worker on `target-b`, based on worker commit `89f27577`). **Owed:** the 852.0 tests; `Pass 844.0`; `merge-document` A/B refusals; `check-fmt-excluded` fails (pre-existing). Next free Pass `861.0`; decision `236`. Engineer-reported; git, CI and gates not checked from here.
>
> **Superseded head (1921st filing): `Pass 858.0` (`6b539838` on `x-filing`, cherry-pick of worker `370a302b`, pushed with this filing; `X161`, decisions 230, 234, 235) SHIPPED, unreleased (see *Shipped*):** four 3D edit verbs (`set_3d_views`, `set_3d_view_measurements`, `set_3d_opening_view`, `set_3d_poster`) moved from core `edit/three_d_handle` into `pdfcer_threed::verbs` via a new `ThreeDHost` trait; core production lines 88,907 -> **88,492** (-415); methods 490 unchanged; new layering edge `pdfcer-threed` -> `pdfcer-annot`; baseline untouched. **Stayed in core:** `add_3d_annotation` (layer marks, `MarkupOptions`, `AuthoredTextAnnot`, shared image staging). **In flight: `Pass 859.0`** (form-field delete / rename verbs to `pdfcer-forms`, worker on `target-b`; first half only: the appearance-regenerating, authoring and structure verbs stay pending because they depend on private `EditSession` helpers in `edit.rs`). **Remaining in core `edit/` by measured non-comment, non-test lines:** `form_handle` 3,438, `annot_handle` 2,619, `object_handle` 907, `dimension_handle` 842 (mostly delegators / docs; see the 1921st `SESSION_LOG.md` entry), `region` 774, `text_handle` 768, `page_handle` 633, `node_handle` 628, `redact_handle` 592. **Owed:** the 852.0 tests; `Pass 844.0`; `merge-document` A/B refusals; `check-fmt-excluded` fails (pre-existing). Next free Pass `860.0`; decision `236`. Engineer-reported; git, CI and gates not checked from here.
>
> **Superseded head (1920th filing): `Pass 857.0` (`7d5fce2b` on `x-filing`, cherry-pick of worker `4868deee`, pushed with this filing; `X161`, decisions 230, 234, 235) SHIPPED, unreleased (see *Shipped*):** signature edit verbs (sign, certify, document-timestamp, LTV, field reuse, appearance staging) moved from core `edit/sign_handle` into `pdfcer-sign::verbs` via a new `SignHost` trait; core production lines 90,036 -> **88,907** (-1,129); `edit.rs` baseline 29,160; `EditSession` type entry 773; methods 490 unchanged; four baseline entries deleted; new layering edge `pdfcer-sign` -> `pdfcer-annot`. **Not run:** live timestamp round-trip (no reachable TSA). **In flight: `Pass 858.0`** (`three_d_handle` to `pdfcer-threed`, shared target dir). **Remaining in core `edit/` besides it:** `form_handle`, `annot_handle`, `dimension_handle`, `page_handle`, `redact_handle`, `node_handle`, `link_handle`, `region`, and the text remainder. **Owed:** the 852.0 tests; `Pass 844.0`; `merge-document` A/B refusals; `check-fmt-excluded` fails (pre-existing). Next free Pass `859.0`; decision `236`. Engineer-reported; git, CI and gates not checked from here.
>
> **Superseded head (1919th filing): `Pass 855.0` (`f59fdf9f` on `x-filing`, cherry-pick of worker `4f56cca0`, pushed with this filing; `X161`, decisions 230, 234, 235) SHIPPED, unreleased (see *Shipped*):** object (vector page-content) edit verbs moved from core `edit/object_handle` into `pdfcer-vector::verbs` via a new `ObjectHost` trait; core production lines 90,825 -> **90,036** (-789) with `856.0` also on main; `edit.rs` baseline 29,899; `EditSession` type entry 798 -> 781; methods 490 unchanged. **Stayed in core:** delegators, handle types, `clip.rs`, page-model memo / cache, `leaf_as_path` / `leaf_as_text`. **In flight: `Pass 857.0`** (`sign_handle` to `pdfcer-sign`). **Remaining in core `edit/` besides it:** `form_handle`, `annot_handle`, `dimension_handle`, `page_handle`, `redact_handle`, `node_handle`, `three_d_handle`, `link_handle`, `region`, and the text remainder. **Owed:** the 852.0 tests; `Pass 844.0`; `merge-document` A/B refusals; `check-fmt-excluded` fails (pre-existing); Next free Pass `858.0`; decision `236`. Engineer-reported; git, CI and gates not checked from here.
>
> **Superseded head (1918th filing): `Pass 856.0` (`3ff6075a` on `x-filing`, not yet pushed; `X161`) SHIPPED, unreleased (see *Shipped*):** attachment edit verbs moved into `pdfcer-attach::verbs`; core production lines 91,206 -> 90,825; `edit.rs` 30,597 -> 30,543. Parallel-run rule (operator, 2026-12-14): splits run in parallel when the PC is not loaded; disk (D: ~33 GB, C: ~3 GB) caps it at two, the second on a separate target dir `target-b` deleted after each Pass.
>
> **Superseded head (1917th filing): the operator RESUMED the crate splits 2026-12-14 ("Continue the crating out of the main crate please"); the pause below is over. `Pass 854.0` (`01c69519` on `x-filing`, not yet pushed; `X161`, decisions 230, 234, 235) SHIPPED, unreleased (see *Shipped*):** text edit verbs moved from core `edit/text_handle` into `pdfcer-text-edit` via a `TextHost` trait; core production lines (worker's counter) 92,439 -> 91,202; `edit.rs` 31,281 -> 30,597; two baseline entries deleted. **In flight: `Pass 855.0`** (`object_handle` verbs to `pdfcer-vector`; a worker is on it). **Stayed in core from text:** `add_text`, `place_text`, `runs`, `in_form`, `find`. **Remaining in core `edit/`:** `form_handle`, `annot_handle`, `dimension_handle`, `page_handle`, `redact_handle`, `node_handle`, `three_d_handle`, `sign_handle`, `attach_handle`, `link_handle`, `region`, and the text remainder. **Owed:** the 852.0 tests (32-deep parent count, cyclic displaced chain); `Pass 844.0`; `merge-document` A/B refusals; `check-fmt-excluded` fails (pre-existing). Standing: report core line count after each move. Next free Pass `856.0`; decision `236`. Engineer-reported; git, CI and gates not checked from here.
>
> **Superseded head (1916th/1914th filings): `Pass 853.0` (G354, `7a7ec0ab`) shipped and pushed; WORK PAUSED by the operator 2026-12-09 after `Pass 852.0` by the operator 2026-12-09 after `Pass 852.0` (`6ed6df5e`, worker original `e740de3b`; `X161`, decisions 230, 234, 235), SHIPPED, unreleased (see *Shipped*). Nothing in flight; resume the crate splits only when he says so.** The outline edit VERBS (eight, plus the merge / insert-pages append) moved from core `edit/outline_handle` into `pdfcer-annot`; core production lines (worker's counter) 93,908 -> 92,439; `EditSession` methods 807 -> 798; four baseline entries deleted. **Stayed in core:** `merge_outline`, `carry_inserted_outline` (cycle via pageops), `named_destination_reference` (closure). **Remaining in core `edit/` (engineer-reported):** `text_handle`, `object_handle`, `redact_handle`, `node_handle`, `three_d_handle`, `sign_handle`, `attach_handle`, `link_handle`, region, form / annot / page remainders (`outline_handle` and `dimension` dropped from the list; next candidate `object_handle` or `text_handle`). **Owed:** a dedicated test for the 32-level-deep parent count fix and for the cyclic displaced-sibling-chain case; `Pass 844.0` (*Backlog*); why every `merge-document` A/B case was refused on both sides. Standing: report core line count after each move. Next free Pass `853.0`; decision `236`. Engineer-reported; git, CI and gates not checked from here.
>
> **Superseded head (1913th filing): `Pass 851.0` (`b075575d`, `9a4570bc`; `X161`, decisions 230, 234, 235) SHIPPED, unreleased (see *Shipped*).** The ce dimension edit VERBS moved from core `edit/` into `pdfcer-dimension` (`#[doc(hidden)] verbs`, generic over `SessionHost`); core production lines (worker's counter) 96,514 -> 93,908; `EditSession` methods 828 -> 807; six structure-baseline entries removed; new layering edge `pdfcer-dimension` -> `pdfcer-annot`. **Stayed in core:** `dimension_merge`, `dimension_anchor_paste`, `dimension_paste_carry` (cycle with vector / pageops), `flatten_dimensions`, batch deletes, `is_ce_dimension` routing. **Remaining in core `edit/` (production lines, engineer-reported):** `text_handle` ~2,800, `object_handle` ~1,700, `outline_handle` ~1,280, `redact_handle` ~1,100, `node_handle` ~1,020, `three_d_handle` ~970, `sign_handle` ~700, `attach_handle` ~520, `link_handle` ~300, region, and the form / annot / page remainders. **Next in progress: `outline_handle` (`Pass 852.0`).** **Owed:** `Pass 844.0` (*Backlog*); investigate why every `merge-document` A/B case was refused on both sides. Next free Pass `852.0`; decision `236`. Engineer-reported; git, CI and gates not checked from here.
>
> **Superseded head (1912th filing): `Pass 850.0` (`140620f8`, `14b86f40`; `X161`, decisions 230, 234, 235) SHIPPED, unreleased (see *Shipped*).** The page edit VERBS (rotate, size, five boxes, delete, reorder, content scaling, labels, named pages, `/Tabs`) moved from core `edit/page_handle` into `pdfcer-pageops` (`#[doc(hidden)] verbs`, generic over `SessionHost`); core production lines (worker's counter) 99,587 -> 96,514; `EditSession` methods 849 -> 828; structure gate 515 -> 509 entries. **Remaining page work in core (follow-up under `X161`; no Pass number minted yet):** `merge_document(_guarded)`, `insert_pages*`, copy / cut / paste pages: they need form / outline / optional-content / named-destination merges, the ce-dimension carry and `coalesce_last`, all `EditSession`-only. Plus the annotation and form-handle remainders (1910th, 1911th heads), the EditSession, `xcut`, small files; scope `702.3`-`702.6`. **Owed:** `Pass 844.0` (*Backlog*); investigate why every `merge-document` A/B case was refused on both sides. Next free Pass `851.0`; decision `236`. Engineer-reported; git, CI and gates not checked from here.
>
> **Superseded head (1911th filing): `Pass 849.0` (`16bfa5fb`; `X161`, decisions 230, 234, 235) SHIPPED, unreleased (see *Shipped*).** The annotation edit VERBS (flags, open, layer, reorder, move, rotate, set rotation) moved from core `edit/annot_handle` into `pdfcer-annot` (`#[doc(hidden)] verbs`, generic over `SessionHost`); core production lines (worker's counter) 101,074 -> 99,608. A dedup follow-up (commit titled "refactor: one certification gate and one page-dict write in the session base (Pass 849.0, X161)" (`eec7b703`)) collapsed six copies of the structural certification gate into `pdfcer-session`. **Remaining annotation work in core (follow-up under `X161`; no Pass number minted yet):** create / geometry / media / resize / style need `annot_author` (in `pdfcer-forms`; forms depends on annot: cycle); delete / flatten / notes / read / forwarders / copy-cut depend on dimension, redact, vector or forms, all above annot. **Remaining form-handle work** (from `848.0`) and the EditSession, `xcut`, small files; scope `702.3`-`702.6`. **Owed:** `Pass 844.0` (*Backlog*). Next free Pass `850.0`; decision `236`. Engineer-reported; git, CI and gates not checked from here.
>
> **Superseded head (1910th filing): `Pass 848.0` (`4a250375`; `X161`, decisions 230, 234, 235) SHIPPED, unreleased (see *Shipped*).** The form ACTION verbs (format / validation / calculation / script, button action and read-back, `acroform_write(_parts)`) moved from core `edit/form_handle` into `pdfcer-forms` (`#[doc(hidden)] verbs`, generic over `SessionHost`); core production lines (worker's counter) 103,263 -> 101,074. **Remaining form-handle work in core (follow-up under `X161`; no Pass number minted yet):** XFA verbs (`pdfcer-xfa` depends on forms: cycle); widget / structure verbs (`pdfcer-vector` depends on forms: cycle); `widget_edit` (would need a forms -> `pdfcer-import` edge); `authoring`, `choice`, `field_edit`, `delete` (~740-line helper closures), `fill`, `reset` (~426) not attempted. **Remaining in core otherwise:** the EditSession, `xcut`, small files; scope `702.3`-`702.6`. **Owed:** `Pass 844.0` (*Backlog*). Next free Pass `849.0`; decision `236`. Engineer-reported; git, CI and gates not checked from here.
>
> **Superseded head (1909th filing): `Pass 847.0` (`689ade2f`, `04229c39`; `X161`, decision 235) SHIPPED, unreleased (see *Shipped*).** Document compare is now the new crate `pdfcer-compare` (0.196.0, tier 2; session-marking half moved to core `edit/compare_marks/`); core production lines ~104,447 -> ~103,491 (`846.0` counter). First split crate under the full lint block incl. `arithmetic_side_effects` (48 sites fixed). **Crate-split state:** `optimize`, `pageops`, `vector`, `text_edit`, `compare` done. **Remaining in core:** `edit` (~62k under `edit/` plus `edit.rs`: the EditSession), `xcut` (~1.2k), small top-level files. **Next work:** decide what of `edit` is a feature versus the session itself; scope `702.3`-`702.6`. **Owed:** `Pass 844.0` (*Backlog*). Next free Pass `848.0`; decision `236`. Engineer-reported; git, CI and gates not checked from here.
>
> **Superseded head (1908th filing): `Pass 846.0` (`4d3afb37`, `fc037748`; `X161`, decision 235) SHIPPED, unreleased (see *Shipped*).** Core's `text_edit` module is now the new crate `pdfcer-text-edit`; core production lines (`843.0` counter) 143,302 -> 104,447. **Crate-split state:** `optimize`, `pageops`, `vector`, `text_edit` done. **Remaining in core:** `edit` (~62k under `edit/` plus `edit.rs` ~37k production: the EditSession itself), `compare` (~1.5k), `xcut` (~1.2k), small top-level files. **Next work:** measure whether `compare` moves; scope `702.3`-`702.6`. **Owed:** `Pass 844.0` (*Backlog*): encrypted re-save nondeterminism (now two verb families). Next free Pass `847.0`; decision `236`. Engineer-reported; git, CI and gates not checked from here.
>
> **Superseded head (1907th filing): `Pass 845.0` (`a9713224`, `27732438`, `8bd00832`; `X161`, decision 235) SHIPPED, unreleased (see *Shipped*).** The rest of core's `vector` module is now in the existing `pdfcer-vector`; core production lines (`843.0` counter) 158,308 -> 139,281. **Crate-split state:** `optimize`, `pageops`, `vector` done. **Next work:** measure the remaining core modules (`offpage.rs`, `wrapper.rs`), then `702.3`-`702.6`. **Owed:** `Pass 844.0` (*Backlog*): encrypted re-save nondeterminism. Next free Pass `846.0`; decision `236`. Engineer-reported; git, CI and gates not checked from here.
>
> **Superseded head (1906th filing): `Pass 843.0` (`ea90a120`, `3bee1eb5`; `X161`) SHIPPED, unreleased (see *Shipped*), and the `842.0` CI-red correction `02918b48` (red on `b5e7aa8c`; see the amendment in `842.0`'s entry).** Core's `pageops` is now `pdfcer-pageops`. **Next work:** the vector remnant (tangled with `edit/text_edit`), then `702.3`-`702.6`. **Owed:** `Pass 844.0` (*Backlog*): investigate the encrypted re-save nondeterminism. Next free Pass `845.0`; decision `236`. Engineer-reported; git, CI and gates not checked from here.
>
> **Superseded head (1905th filing): `Pass 842.0` (`ad042fc0`, `4aa4d4f1`, `5ecbe21b`; `X161`) SHIPPED, unreleased (see *Shipped*).** Core's `optimize` is now `pdfcer-optimize`; core production lines 173,050 -> 159,529. **Next work:** the follow-up fixing the two pre-existing doc defects (unclosed `<version>` at `arg_types.rs:768`; intra-doc links to private items in core's `annot` / `form` / `page` handles); then `pageops` and the vector remnant (tangled with each other and with `edit/text_edit`), then `702.3`-`702.6`. Next free Pass `843.0`; decision `236`. Engineer-reported; git, CI and gates not checked from here.
>
> **Superseded head (1904th filing): `v0.196.0` PUBLISHED (see *Shipped*); no release in flight.** Annotated tag on `26c43906` (the 1903rd filing; bump `757ea0fe`); CI green on `26c43906` and on `56e69d0f`. GitHub release 8 assets; OneDrive `pdfcer1` = 0.196.0, `pdfcer2` = 0.195.0 (next release writes `pdfcer2`); channel notice written. **Next work:** continue `X161` splits (`optimize` planning pass per the 1901st head below; then `pageops`, the vector remnant), then `702.3`-`702.6`. Next free Pass `842.0`; decision `236`. Engineer-reported; git, CI, GitHub and OneDrive not checked from here.
>
> **Superseded head (1903rd filing): `v0.196.0` release IN PROGRESS; version bump `757ea0fe` (see *Shipped*).** The bump moves the workspace version and internal crate pins in `Cargo.toml`, `Cargo.lock` and `fuzz/Cargo.lock`, 0.195.0 -> 0.196.0 (engineer-reported); `fuzz/Cargo.lock` also picked up `pdfcer-samples` and the dependency edges of `838.0`-`840.0` (it had been stale). Carries everything since `v0.195.0` (tag on `36fb9379`): `837.0`, `838.0`, `839.0`, `840.0`, `841.0` (`G353`) and the CI fmt fix `989d6bf1`; those five Shipped headings now read "releasing in `v0.196.0`". The `G353` round is complete (`G352` and `G353` both answered). **Remaining:** push, read CI from GitHub, tag `v0.196.0` on the commit filing this bump once CI is green, package, fresh-folder smoke, publish; OneDrive slot `pdfcer1` (`pdfcer2` holds `0.195.0`). Next free Pass `842.0` (carried from the 1902nd head; not re-grepped from here); decision `236`. Engineer-reported; git, CI and the python gates not checked from here.
>
> **Superseded head (1902nd filing): `Pass 841.0` (`4c32c257`, `4149c883`; `G353`, `RasterSheet::placed`) SHIPPED (see *Shipped*).** Release owed when the `G353` round completes; otherwise as the 1901st head below. Next free Pass `842.0`; decision `236`.
>
> **Superseded head (1901st filing): `Pass 839.0` (`5fc0072b`, new tier-0 `pdfcer-samples`) and `Pass 840.0` (`0471d1f1`, `6312fbc0`; `hand_sig` to `pdfcer-vector`, Bezier helpers to `pdfcer-geom`) SHIPPED (see *Shipped*).** Crate-split state: done = samples, hand_sig plus every earlier crate (ocr, raster, forms, attach, prepress, preflight, threed, xfa, sign, fontsub, settings, redact, dxf + paper, render off core). **Remaining in `optimize` (read-only planning pass, engineer-reported):** (1) `lower_version.rs:17` is the only production `EditSession` use; moving `lower_version()` into `edit/optimize_version.rs` cuts it. (2) The fontsub cycle: `pdfcer-fontsub` -> `pdfcer-preflight` -> `pdfcer-optimize`, while optimize uses `font_unembed`. (3) About six new edges are needed: attach, structure, redact, import, prepress, fontsub. (4) 25 test files build an `EditSession`. (5) Core's `prepress/mod.rs:85` calls `optimize::glyph_usage::find_overprint`. `pageops` and the vector remnant still need a design step. Then `702.3`-`702.6`. No release in flight; `v0.195.0` is the latest. Next free Pass `841.0` (by `Grep`, no `841.0` in `ROADMAP.md`, `NEXT_SESSION.md` or `FEATURES.md`); decision `236`. Engineer-reported; git, CI and the python gates not checked from here.
>
> **Superseded head (1899th filing): `Pass 838.0` SHIPPED `34826817` (see *Shipped*): DXF export -> `pdfcer-structure`, paper presets -> `pdfcer-model`; new edge structure -> dimension.** **In flight:** `Pass 837.0` (ocr -> new `pdfcer-ocr` crate; worker running). Crate-split state: done = raster, forms, attach, prepress, preflight, threed, xfa, sign, fontsub, settings, redact, dxf + paper, plus render off core. Then `optimize` / `pageops` / `vector` (design step), then `702.3`-`702.6`. No release in flight; `v0.195.0` is the latest. Next free Pass `839.0` (`837.0` reserved, derived from the engineer's list); decision 236. Engineer-reported; git, CI and the python gates not checked from here.
>
> **Superseded head (1898th filing): `v0.195.0` PUBLISHED (see *Shipped*); no release in flight.** Tag on `36fb9379` (the 1897th filing); CI run `48223206812` green; GitHub release 8 assets; OneDrive `pdfcer2` = 0.195.0, `pdfcer1` = 0.194.0 (next release writes `pdfcer1`); channel notice written. **Next work:** continue `X161` splits. Remaining two-way tangles (`ocr`, `optimize`, `pageops`, `vector` with `edit` / `text_edit`) need a design step first; then `702.3`-`702.6`. Next free Pass `837.0`; decision 236. Engineer-reported; git, CI, GitHub and OneDrive not checked from here.
>
> **Superseded head (1897th filing): `v0.195.0` release IN PROGRESS; the `bypass-paths` gate fix `dc8b02bf` (see *Shipped*).** The tag now goes on the commit that files THIS fix, once CI is green, not on `0cef452d`. Binary unaffected (`tools/` only); package rebuilt at the tag. Slot `pdfcer2`. Next free Pass `837.0`; decision 236. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1896th filing): `v0.195.0` release IN PROGRESS; version bump `d1d40859` (see *Shipped*).** Carries everything since `v0.194.0` (`a9c6a833`): `825.1`, `826.0`, `827.0`-`836.0`, `702.2`, the `X161` splits and render without core, `G351`, `G352`, the doc-link fix `b7c69df9`; 15 Shipped headings now read "releasing in `v0.195.0`". (Its "tag on the filing commit" is superseded by the 1897th head above.) Slot `pdfcer2`.
>
> **Superseded head (1895th filing): `Pass 836.0` SHIPPED `286af87f` (X161: redaction moves into the new tier-2 `pdfcer-redact`), plus the CI fix `b7c69df9` (follow-up to `834.0`), both on `x-filing`, not pushed (see *Shipped*).** `836.0` was not filed earlier; minted as shipped here. Core re-exports the crate as `pdfcer_core::redact`; the session-state half (`edit/redact_handle/*`, `edit/redact_outside.rs`) stays in core. Core production lines 200,016 -> 192,661 (-7,355; `check-code-structure` counter, excluding `*_tests.rs`); `pdfcer-redact` holds 8,678; baseline entries 520 -> 517. **CI:** the 1894th filing's push (`cf449526`) failed run `48208781164` in exactly one job, "cargo doc, broken intra-doc links denied"; `b7c69df9` fixes it (verified locally, not yet re-run on GitHub). **A release follows this filing** (not started here). **Crate-split state:** done = raster, forms, attach, prepress, preflight, threed, xfa, sign, fontsub, settings, redact; remaining X161 families `ocr` / `optimize` / `pageops` / `vector` are two-way with `edit` / `text_edit` and need a design step. Arc: `702.3`-`702.6` still next. New *Backlog* item: move `pdfcer-redact`'s image helpers down to `pdfcer-image-codec`. Owed: the crypto-arithmetic lint audit (*Backlog*). Next free Pass `837.0`; decision 236. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1894th filing): `Pass 833.0`, `834.0` and `835.0` SHIPPED, on `x-filing`, not pushed (see *Shipped*); `834.0` and `835.0` left Next up, `833.0` was in flight and is minted as shipped here.** `833.0` `a2826633`: the settings store now lives in the new tier-2 `pdfcer-settings` crate (core re-exports it as `settings`; `ParallelPolicy`, `RichStylePrecedence`, `FreeTextC` pushed down; the redact family is now unblocked for a split). `834.0` `cde4af87` (`G351`): `pdfcer_print::service`, a print-service device model that is not `cfg(windows)`. `835.0` `0d919458` (`G352`): `compose::raster_sheets`, rendered RGBA sheets as an image PDF. **The G351/G352 round is complete, so a release follows this filing** (not started here); the `G351`/`G352` replies are written after this filing. **Push state (engineer-reported):** the 1893rd filing (`2f4dda12`) is pushed; CI run `48203665507` in progress, **colour not known** at filing. **Crate-split state:** done = raster, forms, attach, prepress, preflight, threed, xfa, sign, fontsub, settings; next = redact, then `ocr` / `optimize` / `pageops` / `vector` (two-way with `edit` / `text_edit`; need a design step). Arc: `702.3` still next. Owed: the crypto-arithmetic lint audit (*Backlog*). Next free Pass `836.0`; decision 236. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1893rd filing): `Pass 832.0` SHIPPED `8e9222e0`, on `x-filing`, not pushed (see *Shipped*); it was reserved earlier and minted as shipped here.** Core's `font_embed_missing` and `font_unembed` now live in the new tier-2 `pdfcer-fontsub` crate (new same-tier edge to `pdfcer-preflight`); core production lines 223,462 -> 220,425. **Push state (engineer-reported):** the 1892nd filing (`15f8574c`) plus `830.0`, `702.2`, the render fix and `831.0` are pushed to main; CI run `48199335683` was in progress, **colour not known** at filing. **Crate-split state:** done = raster, forms, attach, prepress, preflight, threed, xfa, sign, fontsub. **In flight, not shipped:** `Pass 833.0` (the `settings` crate: pushes `SeparationPolicy`, `RichStylePrecedence`, `ParallelPolicy` down, then frees redact); `Pass 834.0` and `Pass 835.0` (below, filed Next up). Then `ocr` / `optimize` / `pageops` / `vector` (two-way with `edit` / `text_edit`). Arc: `702.3` still next. Owed: the crypto-arithmetic lint audit (*Backlog*). Next free Pass `836.0`; decision 236. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1892nd filing): `Pass 831.0` SHIPPED `fe13236a`, on `x-filing`, not pushed (see *Shipped*).** Core's `sign` module now lives in `pdfcer-sign` (`signing` feature, default on); core production lines 222,383 -> 217,773. **In flight, not shipped:** `Pass 832.0` (font substitution). Crate-split order after it: the `settings` push-down (`SeparationPolicy`, `RichStylePrecedence`, `ParallelPolicy`; frees redact), then `ocr` / `optimize` / `pageops` / `vector`. Arc: `702.3` still next. Owed: the crypto-arithmetic lint audit (*Backlog*). Next free Pass `833.0` (derived from `832.0` being in flight; not grep-confirmed as filed); decision 236. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1891st filing): `Pass 702.2` (X066) COMPLETE, remainder SHIPPED `180f9eb3`, on `x-filing`, not pushed (see *Shipped*).** `pdfcer-render` no longer depends on `pdfcer-core`; XFA is the new tier-2 `pdfcer-xfa` crate (the `xfa` candidate below is DONE). Next in the arc: `702.3` (interpreter crate on the trait; carries the `DocumentView` foreign-graph gap and the interpreter fuzz target). **In flight, not shipped:** `Pass 831.0` (move `sign` out) and `Pass 832.0` (font substitution). Remaining `X161` candidates after those: the `settings` push-down (frees redact), then `ocr` / `optimize` / `pageops` / `vector`. Next free Pass `833.0` (derived from the engineer's statement that `831.0` and `832.0` are in flight; not grep-confirmed as filed); decision 236. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1890th filing): `Pass 830.0` SHIPPED `b3d5a4a6`, on `x-filing`, not pushed (see *Shipped*); it was minted in this filing.** Core's read-only 3D model now lives in the new tier-2 `pdfcer-threed` crate (not `pdfcer-3d-annot`; edge to `pdfcer-import` recorded); core production lines -3,293 (222,383 -> 219,090). The 1889th filing's `829.0` (`9910e658`) is pushed to main and CI run `48173499203` is success (engineer-reported). **In flight, not shipped: `Pass 831.0` (reserved; move core's `sign` module out).** Next free Pass `832.0`; decision 236.
>
> **Remaining ranked `X161` candidates (engineer's survey, 1890th filing; NOT Passes yet, mint at ship):** (1) `xfa` (~14,206 lines; one-way after repointing one `name_tree_string_entries` import at `pdfcer_model`), waits for the in-flight `702.2` remainder (render's `xfa` uses); (2) `font_embed_missing` + `font_unembed` together (~4,500); (3) `settings`, which needs three small policy types pushed down (`SeparationPolicy`, `RichStylePrecedence`, `ParallelPolicy`) and then frees the redact family; (4) `ocr`, `optimize`, `pageops`, `vector`: two-way with `edit` / `text_edit`, need a design step. Also open: `702.2` remainder, `702.3`-`702.6`, the fuzz crate's 23 deprecation warnings. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1889th filing): `Pass 829.0` SHIPPED `9910e658`, on `x-filing`, not pushed (see *Shipped*); it was minted in this filing (named "preflight split unblocked next" in the 1888th head).** Preflight now lives in the new `pdfcer-preflight` crate; core production lines -10,982. Post-release queue: `X161` next candidates (survey the remaining core capabilities for one-way splits) and the `702.2` remainder (render's last ~35 core uses; the preflight and prepress ones may now point at the new crates), then `702.3`-`702.6` and the fuzz crate's 23 deprecation warnings. Next free Pass `830.0`; decision 236. The 1888th filing's predecessors (`826.0`, `702.2` slice, `828.0` filings) are pushed to main, CI run `48162721319` in progress at filing time. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1888th filing): `Pass 828.0` SHIPPED `efd4bfc1`, on `x-filing`, not pushed (see *Shipped*); it was minted in this filing.** It moved prepress (not preflight, as the 1887th head said) into the new `pdfcer-prepress` crate; core production lines -5,297. Post-release queue: `X161` continuation (preflight split now unblocked) plus the fuzz crate's 23 deprecation warnings, `702.2` remainder and `702.3`-`702.6`. Next free Pass `829.0`; decision 236. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1887th filing): `Pass 702.2` first slice SHIPPED (PARTIAL) `f3988497` + `5a37e11a`, on `x-filing`, not pushed (see *Shipped*).** Render's `pdfcer_core::` uses in `src` 290 -> 35; the render->core edge stays until the remainder lands. The 1886th filing's `826.0` (`3d4baafe`) is now pushed and CI is green on it (run `48136283161`, engineer-reported). Post-release queue: `X161` continuation plus the fuzz crate's 23 deprecation warnings, `702.2` remainder and `702.3`-`702.6`. In flight, not shipped: `Pass 828.0` (X161 preflight crate split, a worker). Next free Pass `829.0`; decision 236. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1886th filing): `Pass 826.0` SHIPPED `5b3a6085`, on `x-filing`, not pushed; it left Next up (see *Shipped*).** `801.10` is COMPLETE and the `pdfcer-forms` / `pdfcer-attach` arc of `X161` is core-free. Post-release queue is the 1883rd head's minus `826.0`: `X161` continuation plus the fuzz crate's 23 deprecation warnings, `702.2`-`702.6`. Next free Pass `828.0`; decision 236. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1883rd filing): `Pass 825.1` SHIPPED (re-scoped) `6eba4253`, on `x-filing`, not pushed; it left Next up (see *Shipped*).** Cause: Microsoft Print to PDF outlines Preview & Print-only fonts (`fsType` `0x4`); `pdfcer print` now says so. Post-release queue is the 1881st head's minus `825.1`. Next free Pass `828.0`; decision 236. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1881st filing): `Pass 827.0` shipped (crate tangling gate, four tangles removed, crate size now advisory; decision 235), on `x-filing`, not pushed.** `v0.194.0` stays the latest release; CI green on `111a3c1f` and `f0bc3931` (engineer-reported). Post-release queue: **`Pass 825.1` re-scoped (below)**, `X161` continuation plus the fuzz crate's 23 deprecation warnings, `Pass 826.0` (`formclip`), `702.2`-`702.6` (the one known tangle, `X066`). The "crate-size gate counting code lines only" item is superseded by decision 235. Next free Pass `828.0`; decision 236. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1879th filing): `v0.194.0` PUBLISHED (tag on `a9c6a833`, see *Shipped*); no release in flight.** Backlog stays paused only if the operator's 2026-12-02 pause is still in force (not re-stated this session). Post-release queue: `Pass 825.1`, `Pass 826.0` (below), crate-size gate counting code lines only, `X161` continuation plus the fuzz crate's 23 deprecation warnings, `702.1` remainder and `702.2`-`702.6`, and the open tooling item that `package-portable.py` ignores `CARGO_TARGET_DIR`. Next free Pass `827.0`; decision 235. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1876th filing): forms / attach split SHIPPED, merged on `x-filing`, not pushed (`Pass 801.10` part 3, `Pass 801.11` remainder; see *Shipped*).** Next: push, then the release the operator asked for. Post-release queue: `Pass 825.1`, crate-size gate counting code lines only (not comments), `X161` continuation plus the fuzz crate's 23 deprecation warnings, `Pass 826.0`, `702.1` remainder. Next free Pass `827.0`; decision 235 (none minted). Engineer-reported; git and CI not checked from here.
>
> *(`Pass 826.0`, `formclip` into `pdfcer-forms`, SHIPPED `5b3a6085` in the 1886th filing; it left Next up, see *Shipped*.)*
>
> **Superseded head (1875th filing): `Pass 702.0` (`9d6c976e`) and the first slice of `Pass 702.1` (`124a6e46`, new crate `pdfcer-raster`) merged on `x-filing`, not pushed.** `702.1` is PARTIAL: its remainder and `702.2`-`702.6` still open (detail under the arc entry in *Backlog*). Forms / attach split (`p801-forms`) still in flight; then the release. Next free Pass `826.0`; decision 235. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1873rd filing): `Pass 824.0` (booklets per sheet, `24dc637b`..`b647a0c5`) and `Pass 825.0` (printer fonts on the Windows route, `81f4267c`) shipped; next `Pass 825.1`.** `805.0` remains the head of the `X161` reshape (forms / attach crate split `801.10` part 3 / `801.11` remainder on worker branch `p801-forms`; renderer arc `702.0` / `702.1` on `p702-render`, `702.0` = `1c18d0c2` there, unmerged). Then a release the operator asked for ("Let's get these done for pdfcraft and then do a release"). Owed: tighten `check-crate-size` to count code only. Next free Pass `826.0`; decision 235. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1871st filing): `Pass 805.0` step l (`7f4b3611`, 57 vector object verbs on `objects()` / `objects_mut()` / `nodes_mut()`) shipped.** `805.0` remains the head of the `X161` reshape; 132 verbs (engineer's list) remain on `EditSession`, next layers, undo, save, the rest. Open: fuzz crate's 23 deprecation warnings. `Pass 824.0` IN PROGRESS (below). Next free Pass `825.0`; decision 235. Release HELD until `805.0` / `X161` completes. Engineer-reported; git and CI not checked from here.
>

> **Superseded head (1869th filing): `Pass 805.0` step j (`e0196dad`, the 5 3D verbs on `three_d_mut()`) shipped; `Pass 805.0` remains the head of the `X161` reshape.** Next handles: links, attachments, the rest (deferred: font embed / unembed, Bates and running text, `add_replace_text`, `unshare_form`; fuzz crate's old forwarder calls). Steps i + j to be pushed together; awaiting `reply_X166_migrated_3d.md` (and `_signing`, `_redaction`, `_text`) from `pdfcer-gui`. Next free Pass `824.0`; decision 235. Release HELD until `805.0` / `X161` completes. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1866th filing): `Pass 805.0` step g (`370de9ab`, the 40 text-editing verbs on `text()` / `text_mut()`) shipped; `Pass 805.0` remains the head of the `X161` reshape.** Next handles: redaction, signing, 3D, links, attachments, the rest (deferred from text: font embed / unembed, Bates and running text, `add_replace_text`, `unshare_form`). Awaiting `reply_X166_migrated_text.md` from `pdfcer-gui`. Next free Pass `824.0`; decision 235. Release HELD until `805.0` / `X161` completes. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1864th filing): `Pass 822.1` shipped (`51eab3f5`); `Pass 805.0` step f (`b3b3b741`) shipped; `Pass 805.0` remains the head of the `X161` reshape.** Next: push `b3b3b741` + `c7d7be32` + `51eab3f5` + filings, confirm CI green on GitHub, then the next `X161` handle (text editing). Next free Pass `824.0`; decision 235. Release HELD until `805.0` / `X161` completes. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1861st filing): `Pass 820.0`, `821.0` and `822.0` SHIPPED (see *Shipped*); the three entries below are superseded history.** `820.0` `5382c34f`; `821.0` + `822.0` together in `126a6271`. Not pushed. `Pass 805.0` is again the head of the `X161` reshape; release HELD until `805.0` / `X161` completes. Next free Pass `823.0`; decision 235. Open from this round: `--pdf-direct auto` fallback still rasterises imposed sheets; dry-run report names the temp composed file. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1860th filing): `Pass 821.0` and `Pass 822.0` filed (operator request, 2026-12-07: imposed sheets print as vectors; a verb that writes them without printing).** `Pass 805.0` stays the head of the `X161` reshape and `820.0` stays queued. Next free Pass `823.0` (`821.0` and `822.0` grep-checked unused across `docs/` before filing); decision ceiling 234, next free 235 (none minted). Not started; premises are engineer-measured (`compose`, `why_all_raster` line 129 of `crates/pdfcer-cli/src/print_vector.rs` re-read from here); git and CI not checked from here.
>
> - **`Pass 821.0` imposed sheets print as vectors, not images.** Operator, verbatim: "when I go to print I get the message N-up and booklet sheets are sent as images. can we keep these sent as vectors?" Today the driver print path rasterises every imposed sheet: `why_all_raster` adds " (imposed sheets)". `pdfcer_print::compose::compose(&mut EditSession, &[usize], &Request) -> Composed { pdf, pages, notes }` already builds N-up, booklet and poster sheets as a new vector PDF (`Shape::{Pages, NUp, Booklet}`) but only `pdfcer print --pdf-direct` reaches it (`Pass 700.16`).
>   - **Plan.** The driver path composes the sheets with `compose` and sends each composed sheet through the existing vector print path instead of rasterising. Raster stays only for the other reasons `why_all_raster` lists (`--print-as-image`, separations, grayscale / black-only, ICC profiles).
>   - **Acceptance.** (a) `pdfcer print --n-up 2` and `--booklet` on a vector fixture emit vector sheets, verified through the vector print path's diagnostics, and "(imposed sheets)" no longer appears as a raster reason. (b) Every option combination that rasterised for another reason still rasterises and says why. (c) The notes from `compose` are printed (fuzzy-never-sneaky).
>   - **Cross-cutting cells (R-xcut).** `ObjectKind` x `Op`: none; print pipeline, no object kind is created or carried (`xc: none`). **Delivers** `pdfcer-print` + `pdfcer-cli`. **gui:** the GUI print path (`pdfcer-gui`, `pdfcer-gui-base/src/imposition.rs`, which shows the "sent as images" message) is notified through the FeatureRequests channel; its wiring is that project's.
> - **`Pass 822.0` `pdfcer impose`: write an N-up, booklet or poster PDF without printing.** Operator, verbatim: "I'd also like these options in tools to make the pdf this way without having to go to print." No standalone CLI verb writes an imposed PDF today. Independent of `821.0` (both call `compose`); either may ship first.
>   - **Plan.** New verb `pdfcer impose in.pdf -o out.pdf` with `--n-up` / `--booklet` / `--poster` spelled as `print` spells them, `--paper`, and page ranges. It writes `Composed.pdf`, prints the notes, and refuses conflicting shapes with exit 2. Core API named for the GUI: `pdfcer_print::compose::compose` returning `Composed { pdf, pages, notes }`; the GUI Tools entry is `pdfcer-gui`'s to wire.
>   - **Acceptance.** (a) The output page count matches the plan. (b) Sheets are vector: no image XObject is introduced for a vector source. (c) Round-trip: the source file is untouched (R3).
>   - **Cross-cutting cells (R-xcut).** `xc: none`, as `821.0`. **Delivers** cli (and the existing `pdfcer-print` core API); **gui** is the GUI project's. *FEATURES:* both capabilities are in *Planned*; the imposition and pdf-direct rows are tagged and point here; no box ticked.
>
> **Superseded head (1859th filing): `Pass 820.0` filed (`X176`, operator, crates consumer); `Pass 805.0` stays the head of the `X161` reshape.** Next free Pass `821.0` (`820.0` grep-checked unused across `docs/` before filing); decision 235. Not started; engineer-reported plan, git and CI not checked from here.
>
> - **`Pass 820.0` two-line ce dimension picks are projected onto their own lines.** Source: `D:\Dev\FeatureRequests\pdfce_FeatureRequests\open\request_X176_two_line_picks_projected_onto_their_lines.md`. A two-line ce dimension uses each pick as clicked (or as passed through the CLI), not where it lies on its line, so a pick a few units off line A starts the dimension off the line and a pick off line B changes the measured distance.
>   - **Plan.** `pdfcer-vector` `lines.rs`: new `PickedLine::pick_on_line() -> Option<Point>` (foot of the perpendicular on the line's infinite line; `None` for a zero-length line); `classify_two_lines` parallel branch measures from the projected picks; `PickedLine::side_from` uses the projected pick. `pdfcer-dimension` `two_lines.rs` `author_from_two_lines`: the Parallel arm anchors at A's projected pick, signed toward B's projected pick; the Angled arm's directions use projected picks.
>   - **Found on the way (in scope, fix on discovery).** (1) The Angled VALUE is computed from the raw pick direction, so an off-line pick skews the measured angle and the drawn arm; the request called this "harmless", it is not. (2) `pdfcer-dimension/src/centre.rs` `author_centre_line` parallel arm places the centre line from B's raw pick, so an off-line B pick shifts it.
>   - **Acceptance.** (a) Each pick moves to the foot of the perpendicular on its own infinite line before use. (b) A parallel ce dimension starts on line A and spans exactly the line-to-line distance there, whatever the pick offsets. (c) Tests, each shown failing with the fix reverted: a pick 15 units off A gives a first point on A and a length equal to the gap; a pick off B does not change the measured distance between exactly parallel lines. Engineer-added: the angle is unchanged by an off-line pick; the centre line is unchanged by an off-line B pick.
>   - **Cross-cutting cells (R-xcut, scoped at filing).** `ObjectKind` x `Op`: none new; pure geometry inside existing ce dimension authoring (`xc: none`). **Delivers core** (`pdfcer-vector`, `pdfcer-dimension`); **cli** surface unchanged (picks pass through); **gui** consumes via the crates. *FEATURES:* no change; the existing rows are not re-ticked and carry no new box.
>
> **Superseded head (1856th filing): `Pass 805.0` stays the head of *Next up*; step d (the forms handle) shipped.** `66b9841a` moved the 47 form-field verbs onto `Forms` / `FormsMut` (see *Shipped*, `Pass 805.0 (part 4, step d)`). **Owed:** the next feature handles: annotations, pages, text editing, redaction, signing, the rest, same recipe. Release HELD until `805.0` / `X161` completes. Next free Pass `820.0`; decision 235. Open inbound: `reply_X166_migrated_dimensions.md` and (once sent) `reply_X166_migrated_forms.md` from `pdfcer-gui`. Engineer-reported; not pushed; git and CI not checked from here.
>
> **Superseded head (1855th filing): nothing changed in *Next up*; `Pass 805.0` is still the head.** `817.0` (`G350`, `d99d923f` + `dd7a4e0a`), `818.0` (`X174`, `fb44c06c`) and `819.0` (`X175`, `a601fdca`) shipped on `x-filing`, not pushed (engineer-reported). Next owed step of `805.0`: the forms handle. Release HELD until `805.0` / `X161` completes. Next free Pass `820.0`; decision ceiling 234, next free 235. Git and CI not checked from here.
>
> **Superseded head (1854th filing): `Pass 805.0` stays the head of *Next up*; step c shipped.** `53f65131` moved the 43 ce dimension verbs onto `Dimensions` / `DimensionsMut` handles (see *Shipped*, `Pass 805.0 (part 3, step c)`); the forwarder gate `tools/check-forwarders.py` now exists (the "check not yet built" wording below is superseded). **Owed:** the next feature handle, forms, same recipe, then annotations, pages, text editing, redaction, signing, the rest. Release HELD until `805.0` / `X161` completes. Next free Pass `817.0`; decision 235. Open inbound: `reply_X166_migrated_dimensions.md` from `pdfcer-gui`. Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1853rd filing): nothing changed in *Next up*.** `815.0` (`83599143`) and `815.1` (`b949bb6e`) (`G349`) and `816.0` (`a765ca77`, `G348` partial) shipped on `x-filing`, not pushed (engineer-reported); `G348`'s remainder is Backlog `816.1`. Next free Pass `817.0`; decision ceiling 234, next free 235. Owed: `805.0` steps c-f. Release held until `805.0` / `X161` completes. Git and CI not checked from here.
>
> **Superseded head (1852nd filing): nothing changed in *Next up*.** `814.0` (`b4427c6b`, `X172`) shipped on `x-filing`, not pushed (engineer-reported). Next free Pass `815.0`; decision ceiling 234, next free 235. Owed: `G349`, `G348` follow-ups, then `805.0` steps c-f. Release held until `805.0` / `X161` completes. Git and CI not checked from here.
>
> **Superseded head (1851st filing):** `813.0` (`223d913e`, `X173`) shipped; nothing changed in *Next up*.
>
> **Superseded head (1849th filing): Pass 805.0 steps c-f are still the head of *Next up*; nothing else changed here.** Shipped since the 1848th filing, engineer-reported, on `x-filing` and being pushed to `main`: `809.0` (`4ab63c16`, `X168`, centre line and centre mark read from the annotation's own tag) and `810.0` (`6d18c104`, `X169`, OCR add-on folders never follow links and are bounded; new crate `pdfcer-ocr-addons`). **No release until `805.0` / `X161` is complete** (operator's standing rule). Next free Pass `813.0` (`811.0`, `812.0` shipped, 1850th filing); decision ceiling 234, next free 235 (none minted). Owed: the hash of local tag `pre-editsession-reshape-1`; `G348` (PaddleOCR-VL 1.8 builder, and a PP-DocLayoutV4 on `rten` assessment) received, still unfiled and pending. `X168` is no longer unfiled (see `809.0`). `X166` still names two requests (see the 1848th note). Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1848th filing): Pass 805.0, EditSession reshape (`X161`, decisions 230 + 234), PART 1 SHIPPED (steps a, b); steps c-f remain.** Shipped, local on `x-filing`, engineer-reported (see *Shipped*, `Pass 805.0 PART 1`): a `cdcdca94` (cargo fmt of the linepick re-export), b `b4275cc5` (ce dimensions extracted into the new crate `pdfcer-dimension`, re-exported as `pdfcer_core::dimension`). **Owed, NOT shipped:** c the `Dimensions<'_>` handle (`session.dimensions().x()`) with `#[deprecated]` forwarders on `EditSession`; d the forwarder check (an engine-only or CLI-only feature's forwarder deleted two releases after it ships, enforced by a check; a GUI feature's only on `pdfcer-gui`'s migrated reply); e `docs/core-api/` updated for the handle; f gates, push, and the message to `pdfcer-gui`. Later slices unchanged (forms, annotations, ...). **No release until `805.0` completes.** Shipped in the same window and unrelated to the reshape: `806.0` (`X166` inbound), `807.0` (`X167`), `808.0` (`G346` + `G347`). Next free Pass `809.0`; decision ceiling 234, next free 235. **Owed:** the hash of the local tag `pre-editsession-reshape-1` (not supplied to this filing). **Number collision:** `X166` is both this reshape request to `pdfcer-gui` and the inbound polyline-angle request; the migrated reply this banner asks for is `reply_X166_migrated_<feature>.md`, distinct from `reply_X166_SHIPPED.md`. Received, unfiled: `X168` (read centre geometry tagged on the annotation), `G348` (PaddleOCR-VL 1.8). Engineer-reported; git and CI not checked from here.
>
> **Superseded head (1847th filing): Pass 805.0, "EditSession reshape, slice 1: ce dimensions handle" (`X161`, decision 234). Not started.** Move the ce dimension methods of `EditSession` into a borrowed feature handle, `session.dimensions().x()`, with the logic in that feature's crate where possible. Each moved public method keeps a `#[deprecated]` forwarder on `EditSession` recording `since` (release) and whether its feature has a GUI (decision 234 item 3a, amended 2026-12-04). **GUI features:** deleted only when `pdfcer-gui` sends `D:\Dev\FeatureRequests\pdfce_FeatureRequests\open\reply_X166_migrated_<feature>.md` (old method names plus the GUI commit that removed the last call); never on a timer; if still unconfirmed two releases later, ping the GUI channel and keep it. **Engine-only or CLI-only features:** deleted two releases after shipping, enforced by a check (to be built with this Pass). The engine confirms which release dropped them. `docs/core-api/` is updated in the same commit. **Before the move, make the revision:** a local git tag `pre-editsession-reshape-1`, its hash recorded in the Pass filing; local only, not pushed (a non-release tag push needs a go-ahead). Later slices, in order: forms, annotations, pages, text editing, redaction, signing, the rest. `pdfcer-gui` was asked to prepare in `D:\Dev\FeatureRequests\pdfcer-gui\request_X166_editsession_reshape_prepare_and_migrate.md`. Operator hold of 2026-11-28 (X requests only) covers this: it is part of `X161`. Decision ceiling now 234; next free 235; next free Pass `806.0`. Engineer-reported; git and CI not checked from here.
>
> *(1846th head note below, still accurate for the X161 split state; core is 271,128 production lines (excl. tests) per the engineer, 1847th filing; `803.0` and `804.0` are SHIPPED, local on `x-filing`, and are not part of the module-move list.)*

> **Superseded head (1846th filing): X161 / decision 230 core split in progress; core is 271,128 production lines (excl. tests).** Since the 1845th head: `801.18` (`mesh_shading` into `pdfcer-function`, `0a71961f`, deviates from the phase table; core 274,757 -> 273,010) and `801.12` PART 3 (docx/xlsx/ods export + `ooxml_zip` into `pdfcer-structure`, `044bb094`; `export::dxf` is the only part of `801.12` owed; core 273,010 -> 271,128). Everything through `55302d6f` is pushed and CI is green on `62d7ab42` (engineer-reported); `0a71961f` and `044bb094` are local on `x-filing`. The list below is the 1845th note, still accurate except where this sentence updates it. Phases SHIPPED COMPLETE: `801.1`, `801.2`, `801.3`. PARTIAL (first part shipped, rest owed): `801.5` (signature reader; signer owed), `801.8` (`space_audit` `461e7500`; optimize cycle owed), `801.10` (parts 1-2; `annot_author`, `richtext`, `widget_draw`, `formclip`, `forms_author` owed), `801.11` (`attachments`; remainder owed), `801.12` (`structure` + `struct_page` `4a4668ed`, `table_detect` `632ed8c7`; `export` owed), `801.14` (`sound` `90e638d8`; `threed` owed), `801.16` PART 1 (`pdfcer-vector`: the decomposer, `09066eb3`; deviates from the plan's single `pdfcer-content-edit`; edit side `vector` editing/`text_edit`/`editable`/`xcut` owed). Foundation `801.17` SHIPPED; `pdfcer-vector` joins the foundation list (decision 230 amendment 1845th). The 1844th filing's commits are on origin/main (`62d7ab42`, engineer-reported); `09066eb3` and `632ed8c7` are local on `x-filing`, not pushed. Unreleased until X161 completes. Engineer-reported; git and CI not checked from here.
>
> *(1844th head note, superseded: core 281,028; `801.12` owed `table_detect`, `export`; all local.)*
>
> *(1845th head note, superseded by the 1846th above: core 274,757; the 1845th cuts were then local; `801.12` owed `export`.)*
>
> **Survey (1846th filing, engineer; NOT a Pass; the next step is a design step, not a file move).** After these cuts `tools/crate-coupling.py` shows every remaining core module coupled to the `edit` hub. `edit.rs` holds about 60k production lines: three `impl EditSession` blocks of 23.9k, 10.2k and 6.8k lines. `EditError` alone is 3.3k lines and wraps about 20 core error types (bates, content, fdf, forms_author, hand_sig, pageops, printer_marks, richtext, running_text, sign::ltv, threed, vartext, vector Clip/Group/VectorEdit, xfa). `EditSession` is defined in core; `SessionCore` is in `pdfcer-session`. Further shrinking needs: (a) feature logic moved onto `&mut SessionCore` in lower crates behind thin `EditSession` wrappers, and (b) `EditError`'s payload types lifted. Owed regardless: `export::dxf` (moves with `801.15`).

> **Superseded head note (1836th filing, stale since 801.2 completed):** Head: Pass 801.2 (X161, `pdfcer-import`) IN PROGRESS, cut 1 of 4 landed: `jpeg_write` `45f9b28c` (1836th filing); remaining in order `image_import`, `emf_import`, `svg_import`.** Not shipped. `c3acc72c` fixes the CI audit `check-public-fns-documented.py` (two undocumented `EditSession` delegators). Earlier: `Pass 801.1` (`pdfcer-session`) is SHIPPED, COMPLETE: cuts `39e969e6`, `f73825df`, `c04b5329`, `adc9b4e8`, `0c141095`, `78cd9d52`, `cb603b71`, survivors sweep `f0b73740`. The arc is the `### Pass 801.1-801.16` entry below the banners. Next free: `Pass 802.2`, decision `234`. Engineer-reported; git and CI not checked from here.

> **Superseded head note (1832nd filing):** Head: Pass 801.1, cuts through the sixth `78cd9d52`. Remaining: checkpoint/rollback and the session-level save entry points.

> **Superseded head note (1831st filing):** Head: Pass 801.1, cuts `39e969e6`, `f73825df`, `c04b5329`, `adc9b4e8`, `0c141095`. Remaining: read/write primitives (decision 230 item 7).

> **Superseded head note (1830th filing):** Head: Pass 801.1, cuts `39e969e6`, `f73825df`, `c04b5329`, `adc9b4e8`. Fourth cut filed in `57095127` (pushed). Remaining: read/write primitives and the signature status query.

> **Superseded head note (1829th filing):** Head: Pass 801.1, cuts `39e969e6`, `f73825df`, `c04b5329`. Third cut filed in `a25472ab` (pushed).

> **Superseded head note (1828th filing):** Head: Pass 801.1, cuts `39e969e6` and `f73825df`. Also filed 1828th: `Pass 802.0` (`X162`, `78c182d0`) SHIPPED, and decision 231 (stop crates.io publishing, `0876c2c2`).

> **Superseded head note (1827th filing):** Head: Pass 801.1, first cut `39e969e6` only.

> **Superseded head note (1822nd filing):** Next up had no head: `Pass 797.0` (X127, `691bebd2`), `Pass 798.0` (X128, `d2246bbd`, follow-up `ba84ae61`) and `Pass 799.0` (X129, `0738db62`) are SHIPPED (1820th-1822nd filings); full entries at the top of *Shipped*.** (1822nd filing)

> **OPERATOR HOLD LIFTED for the engine session (1753rd filing, 2026-11-29).** Ken, in chat, 2026-11-29: *"Continue working on the backlog, but monitor resource usage. Pdfcraft is also being worked on as well and if you two end up freezing the PC I might not be able to restart it remotely."* The hold of 2026-11-28 (Ken's note `D:\Dev\FeatureRequests\pdfce_FeatureRequests\open\note_2026-11-28_operator_hold_all_but_X_requests.md`) therefore no longer binds this session; the note file stays where it is because it also governs the `pdfcer-gui` session, and only Ken lifts it there. The older "held by operator 2026-11-28" markers below are governed by this banner and are not rewritten, except where an item is now workable.
>
> - **Standing resource constraint (Ken, 2026-11-29): `pdfcraft` shares the machine.** Run ONE heavy build or test at a time, cap cargo at `CARGO_BUILD_JOBS=6`, and watch free RAM and CPU before and during a build. A frozen PC may not be restartable remotely.
> - **`Pass 780.3` SHIPPED (1763rd filing, `07f03b42`); see *Shipped*. The note below is superseded; `G342` is also done.** *(Earlier text:)* `Pass 780.3` (budget live) was IN PROGRESS and was stopped by the operator mid-Pass. Its uncommitted work is in the MAIN working tree, not committed: a new `crates/pdfcer-host`, `crates/pdfcer-image-codec/src/limits.rs`, `crates/pdfcer-core/src/settings/image_limits.rs`, CLI `render_export/`, tests, and the `Cargo.toml` changes. Now workable; resume from that tree (it overlaps `G342`'s fast-forward problem).
> - **GUI requests `G339` and `G340`** were implemented before the hold and are now filed and committed: `G340` as `Pass 789.0` (`5b50cfad`), `G339` as `Pass 790.0` (`6e775e90`), both unreleased, see *Shipped*.
> - Shipped under the hold as open `X###` requests: `X122` (`Pass 786.0`), `X123` (`Pass 785.0`), `X124` (`Pass 787.0`) and `X125` (`Pass 788.0`), see *Shipped*.

> **`Pass 729.1.o` (`to-pdfa --materialize-xfa`) SHIPPED (1805th filing, `cb253330`, released in `v0.191.0`); see *Shipped*. No head of Next up from it.**

> *(Amended 1789th filing: `v0.188.0` is PUBLISHED, tag on `a99d032b`; it carries `729.1.b`, `729.1.a` parts 1-3 and `729.1.f` parts 1-2; the head is unchanged.)* *(Amended 1783rd filing: `Pass 729.1.a` part 1 shipped, `b2a8ef17`, unreleased; `729.1.a` stays OPEN with part 2 as residue (IA-1/IA-2, IA-3, IA-7/IA-12); the head is unchanged.)* *(Amended 1782nd filing: `Pass 729.1.b` shipped, `ae67e2b9`, unreleased; the head is unchanged and the `729.1` residue is `729.1.a`, `729.1.c`-`729.1.g`.)* *(Amended 1781st filing: `v0.187.0` is PUBLISHED, tag on `aff5060c`; the head is unchanged.)* *(Amended 1780th filing: the `v0.187.0` version bump `cc8c19f2` is filed and the release is IN PROGRESS, carrying `729.1`, `729.2` and `59865db8`; the head is unchanged.)* *(Amended 1777th filing: `Pass 729.1` shipped, `bd729d8b`; **the head is now `Pass 729.2`, CLI `validate-pdfa` (done under `729.0`) and `to-pdfa`, whose open half is `to-pdfa`**. Residue is Backlog `729.1.a`-`729.1.h`.)* *(Amended 1775th filing: the `v0.186.0` version bump `7fa486d0` is filed and the release is IN PROGRESS, carrying the whole `780.4`-`780.8` arc; the head is unchanged.)* *(Amended 1774th filing: `Pass 780.8` shipped, `13bdc0bc`; **the `780.1`-`780.8` arc is complete and no longer heads Next up**. The head is now `Pass 729.1` (`convert_to_pdfa`, with the `to-pdfa` CLI half of `729.2`), the first item below not marked shipped; read from the 1693rd-filing banner, not re-verified.)* *(Amended 1772nd filing: `Pass 780.7` shipped, `052a268a`; the head was then `Pass 780.8`.)* *(Amended 1771st filing: `Pass 780.6` shipped, `0284a440`; the head was then `Pass 780.7`.)* *(Amended 1770th filing: `Pass 780.5` shipped, `f4548aa6`; the head was then `Pass 780.6`.)* *(Amended 1769th filing: `Pass 780.4` shipped, `9d01cf7c`; the head was then `Pass 780.5`.)* *(Amended 1763rd filing: `Pass 780.3` shipped, `07f03b42`; the head was then `Pass 780.4`.)* **`Pass 780.3` HEAD OF NEXT UP (1746th filing): `Pass 780.2` shipped (`c2212de2`, see *Shipped*); the rest of the `780.3`-`780.8` arc below follows in order.** *(Earlier text, 1745th filing: `Pass 780.2` was the head, `780.1` shipped `e4ac6574`.)* *(Earlier text, 1741st filing: `Pass 780.1` was the head of the `780.1`-`780.8` image-size arc below.)* `Pass 781.3` shipped (`5779b513`, see *Shipped*), with `781.7.g`; `781.3.a` is in progress (Backlog). Order used: `781.4` is not in Next up and no recorded order ranks it before `780.1`, so `780.1` is the head and `781.4` stays in Backlog behind it. *(Earlier text, 1735th filing: `Pass 781.3` was the head, `FIELD_CARRIED_KEYS` inverted to a denylist for `FieldClip` and `FieldClipSet`; then `780.1`.)* `Pass 781.2` shipped (`9afbd477`, see *Shipped*); its follow-ups `781.2.a` (1736th, `6c8b0f90`) and `781.2.b` (1738th, `7790d694`) and `781.2.c` (1739th, `ab5f40d8`) and `781.2.d` (1740th, `be177b42`) shipped; **the `781.2.x` follow-up chain is done** (1740th), so `781.3` is the head, then `780.1`. *(Earlier text, 1729th filing: `Pass 781.2` head, markup paste becomes Raw plus patches.)* `Pass 781.0` (`xcut` foundation) and `781.1` (process gate, `3d63a798`) shipped. **Rule in force, now gated by `tools/check-cross-cutting.py` in CI:** every new Pass scopes its cross-cutting cells (kinds x operations) at filing; a changed object-bearing `FEATURES.md` row must carry an `xc:` tag. The rest of the arc is in *Backlog* (`781.2`-`781.7.x`, `782.0`-`782.6`); **order chosen at this filing: `781.2` head, then `780.1`** (the 1728th banner put `780.1` after `781.1`; with `781.1` gone `780.1` follows the head, the same relative order, not a re-ranking).

> *(Amended 1729th filing: `Pass 781.1` shipped; `781.2` is the head, then `780.1`. Amended 1728th: `Pass 781.0` shipped and left this section.)* **`Pass 780.1` (was head of Next up): the `780.1`-`780.8` ARC, no fixed image-size ceiling (filed 1722nd; split and decision 227 filed 1723rd).** Follows `Pass 780.0` (the interim raise, `1bd09a91`). Operator ruling 2026-11-26: "I'm not a fan of an arbitrary limit on image size being imposed on an end user." Design and acceptance in `docs/decisions/227-image-decode-bounds.md` ("Pass split"); limits come only from memory, data evidence and an off-by-default operator cap. **The old constants stay until `780.5`**, so protection never weakens mid-arc. Work in this order; `780.1` at the head. IDs `780.1`-`780.8` grep-checked unused before filing the 1722nd.
>
> - **`780.1`** SHIPPED (1745th, `e4ac6574`); see *Shipped*. Unmet residue (progressive CMYK/YCCK, multi-tile JPX, remux length estimate) was `780.1.a`, now SHIPPED (1816th, `270a4c6c`).
> - **`780.2`** SHIPPED (1746th, `c2212de2`); see *Shipped*. Unmet residue (real-world corpus run, DCT DNL, arithmetic DCT, JBIG2/JXL bounds) is Backlog `780.2.a`. Original criteria: a crafted 65535^2 header backed by about 600 bytes is refused before any allocation over 1 MiB; zero new corpus refusals; the 310-byte JPX declaring 65,536 tiles is refused; boundary tests (`bits - 1` refused, `bits` admitted).
> - **`780.3`** SHIPPED (1763rd, `07f03b42`); see *Shipped*. It used `windows`/`libc` rather than `sysinfo`, so no new third-party crate and no rule-13 filing. Original criteria: shell-side crate `pdfcer-host`, settings, `--max-image-memory`/`--max-image-pixels`, `RenderPolicy` field; `cargo tree` for core and render shows no host crate; refusals name the override; tests pin the budget and never query the machine.
> - **`780.4`** SHIPPED (1769th, `9d01cf7c` + fix `5e1aad33`); see *Shipped*. Nightly config not run; tripwire silent where `predict_peak` is `None`. Original criteria: harness uses `DecodeLimits::new(rss_limit - 1 GiB)` (fast config adds `with_max_pixels(Some(1 << 24))`, nightly uses budget alone); allocator asserts peak <= predicted + 16 MiB; one clean hour per target; a deliberately undercounting predictor is caught.
> - **`780.5`** SHIPPED (1770th, `f4548aa6`); see *Shipped*. Residue: `780.5.a` SHIPPED (1811th, `2f6cbf3b`); `780.5.b` SHIPPED (1812th, `3033d49b`). Original criteria: amend §10.1, core-api and decision 226; synthetic 5100x8400 baseline JPEG and D-size 600 dpi bilevel decode under the default budget; a flat valid 65535^2 JPEG under a 1 GiB budget is refused `MemoryBudget` before any allocation.
> - **`780.6`** SHIPPED (1771st, `0284a440`); see *Shipped*. Residue `780.6.a` SHIPPED (1814th, `9ee3b62c`). Original criteria: a 1 KB Flate stream declaring 2 Gpx is refused by evidence; a legitimate 90 Mpx RGB Flate image decodes; data past the expected length is not decoded.
> - **`780.7`** SHIPPED (1772nd, `052a268a`); see *Shipped*. Residue `780.7.a` SHIPPED (1813th, `a3e2e92b`; zero refusals, quarter share stands). Original criteria: `DisplayList::memory_bytes` counts each distinct `Arc<Pixmap>` once; the display-list budget derives from the shell's budget.
> - **`780.8`** SHIPPED (1774th, `13bdc0bc`); see *Shipped*. Arc complete. Also lives on `RenderOptions` (divergence recorded in decision 227). Original criteria: display-resolution texels behind `RenderPolicy::image_texel_dpi`. A screenshot at a given zoom matches the full-resolution render at that device resolution; CLI and export output byte-identical to today's.
>
> **core + cli** (GUI settings are `pdfcer-gui`'s; the `decode_image_view_with` and `TooLarge` API break must be recorded in `docs/core-api/` for it). *FEATURES (1774th):* the arc's row moved to Implemented, core and cli ticked, gui `[ ]`.

> **`Pass 765.0`-`768.0` SHIPPED (1706th) and `Pass 769.0`-`772.0` SHIPPED (1709th filing, `35c6b75e`, `4213f457`, `a50d4220`, `06dfa82a`); see *Shipped*. No head of Next up beyond the item below.** The `G328`-`G335` ce-dimension requests (operator request `O461`) are all shipped.
>
> - **`Pass 770.1` SHIPPED (1711th filing, `47eb7f4b`), with `Pass 770.2` (`61f77977`); see *Shipped*.** The `G332` residue is closed; nothing remains of it. Its Planned row in `FEATURES.md` is removed.

> **`Pass 756.0`-`762.0` SHIPPED (1703rd filing, `53c8bdbe`, `6f69f6be`, `8fd70ad6`, `b06d39b9`, `ec4b8240`, `cb4989b5`, `8d180e9c`); see *Shipped*. Released as `v0.174.0` (1705th filing).** Their bullets below are kept as filed. Filed 2026-11-25 (1702nd filing) as seven consumer requests (no shell here). IDs `756.0`-`762.0` grep-checked unused across `docs/` before filing. Requests live in `D:\Dev\FeatureRequests\pdfce_FeatureRequests\` (root or `open/`) and are cited by filename; read the request for its full acceptance text.
>
> - **`Pass 756.0` `EditSession::snapshot()`, a general read-only fork for a worker thread.** Source: `open/request_O458_snapshot_session_for_a_worker.md` (`pdfcer-gui`, O458). Same contract as `fork_for_print` today (shares the parsed base, copies the overlay, empty history, `self` untouched), under a name that does not say print; `fork_for_print` becomes a caller of it. Doc and `docs/core-api/` say it is the supported route for any second reader (preflight, comparison, export). Acceptance: edits made on the original while a snapshot is held on another thread are neither refused nor visible in the snapshot; `fork_for_print` output unchanged. **core only.**
> - **`Pass 757.0` the document's output intent, readable.** Source: root `request_output_intent_profile_bytes.md`. Make public the chosen intent's decoded `/DestOutputProfile` bytes plus its `/OutputConditionIdentifier` (today `pdfcer_render::interpret::output_intent_profile` is `pub(crate)`; only `SoftProof::from_output_intent` is public and it consumes the bytes). Either shape serves, the engineer's call: a public reader, or `PdfxOutputIntent::from_document()` / a `PdfxConversion` variant "keep the existing intent" that keeps the bytes engine-side. Goal: `convert_to_pdfx` can default to the document's own intent. Rule 2 applies: check which crate may own the reader (`cargo tree`). **core, cli if natural** (e.g. `convert-pdfx` defaulting to the existing intent, disclosed in its report). No shell-side re-parse of `/OutputIntents`.
> - **`Pass 758.0` `PdfuaReport::verdict()`, three values.** Source: root `request_pdfua_verdict.md`. Same conforms / fails / cannot tell as the PDF/X and PDF/A reports. The engine owns the rule the request names as open: a report with no Error finding but a non-empty `not_checked` (every run today) is "cannot tell", not a pass; decide and document whether needs-a-person findings also make it "cannot tell". Never report "conforms" while rows are unchecked. **core**, and any CLI line that reports a PDF/UA result should print the same word (engineer to name the subcommand; not checked from here).
> - **`Pass 759.0` `preflight::report_json`, a structured report beside `report_text`.** Source: root `request_preflight_report_structured.md` (pin `e4dd17e8`). `report_json(&PreflightReport, &Profile) -> String` with profile name, pages checked of page count, verdict, `cancelled`, `dropped`, and per finding rule id, severity, kind, page, target, measured value with its limit. The verdict rule and finding sentence stay in one place (the engine), so no shell writes a second report. CLI `pdfcer preflight --report-format json` (or similar; today `--report FILE` writes text). One structured form is the ask; XML is a nicety, not required. Denominators (pages checked of N) are in the output so a total and its per-item form can disagree visibly. **core + cli.**
> - **`Pass 760.0` version-floor follow-ups (`X112`).** Source: `open/request_X112_version_floor_joined_content_follow_ups.md` (pin `05316f40`, after `Pass 752.0`; `crates/pdfcer-core/src/optimize/version_floor/content.rs`, `scan_page`). Three items: (1) join a page's content pieces with a space, not an end of line, so an open `%` comment does not hide a tag behind it; (2) keep the stand-alone scan for any stream reached as content some other way than as an array member (a form XObject, another page's only `/Contents`); (3) one decode allowance for the whole scan, each array member decoded once and freed after last use, the per-page cap kept, and a stream past either limit counted unprovable once (a shared 1 MiB header across 300 pages decodes once; the second decode on tokenize failure goes). Acceptance: stream A ends `% note`, stream B starts `/OC /MC0 BDC EMC`: no 1.5 finding, and 1.5 when B's tag is on its second line; a stream in page 1's array also drawn by `Do`, holding a 1.5 construct, is counted under the form as well; 1 MiB shared by 300 pages decodes once and nothing is listed unprovable. The request's patch `request_X111_…patch` may be taken in part. **core.**
> - **`Pass 761.0` ink list and alias correctness (`X113` + `X114` + `X115`).** Sources: `open/request_X113_ink_list_names_stay_distinct.md`, `open/request_X114_ink_walks_bounded_and_honest.md`, `open/request_X115_ink_alias_indirect_names.md` (pin `ea693daa`; `prepress/inks.rs`, `prepress/ink_alias.rs`, `edit/ink_manager.rs`). Do `X113` first, `X114` item 4 depends on it. Naming stays as filed; whether "Ink Manager" is an Adobe-only name is open under decision 225 and is not decided here.
>   - **Names (`X113`):** an ink name is text that keeps distinct names distinct (UTF-8 as is; `#` and non-UTF-8 bytes as `#XX`, ISO 32000-1 7.3.5), so `/Spot#80`, `/Spot#81`, `/Spot#2380` list as three; the list's alternate-family reader returns `Option` and leaves out an unreadable family (no `an unreadable space` string among alternates; `[/Separation /Gold 5 0 R f]` with an integer object lists Gold with no alternates); `uses` count saturates. ASCII and UTF-8 names unchanged.
>   - **Bounded and honest (`X114`):** at most 32 colorants read from one `DeviceN` space (Annex C), the list says it is incomplete past that (two spaces sharing an indirect 33-name array list 32 and say so; `spot_process` reads through the same `ink_space`); the alias walk takes one allowance for the whole alias (2^22 values) and a depth limit, and reports `complete: false` or refuses, never success, when cut short (`Separation` for `Gold` nested 30 deep: reported incomplete or refused); `alias_refusal` refuses a name over 127 bytes (127 accepted, 128 refused); `alias_ink` decodes the `#XX` spelling the list uses (`Spot#80` renames the ink holding byte 0x80, `No#232` renames the ink literally named `No#2`, `Gold#2` refused; the 127-byte check applies to decoded bytes); a `/DeviceColorant` rename is counted (a page whose only mention of `Plate` is `/SeparationInfo /DeviceColorant /Plate` reports one change).
>   - **Indirect names and refused spaces (`X115`):** a reference naming `from`, in a `Separation` name slot or a `DeviceN` names array, is replaced by the new name itself, so no shared indirect name object is rewritten (object 9 `/Gold` still reads `/Gold`); a refused `DeviceN` protects every object it reaches through its names and attributes, and after the whole walk the alias is refused if any is in the write set (`/A 5 0 R` plus a `DeviceN [/Gold /Silver]` whose `/Colorants` holds `/Gold 5 0 R`: refused, file unchanged); a walk cut short refuses rather than commits a partial result. The three requests carry MIT-licensed code from the requester, free to take.
>   - **Rule 4:** the incomplete-list and incomplete-alias notes are disclosed off-canvas in the report and CLI line, never silent. **core + cli** (`inks`, `alias-ink`, `spot-to-process`); gui has no ink window yet (O458 backlog).
> - **`Pass 762.0` hex glyph names (`/Gxx`) read as text only at the code they spell.** Source: `open/note_hex_glyph_name_checked.md` (pin `c3402441`; optional suggestion, taken; nothing was owed by the engine). pdfcer's rung accepts `/Gxx` at any code, so `/Differences [1 /G41]` reads code 1 as `A`; a name that spells a different code than its slot is a guess and gives no text. Acceptance: `text("G41", 0x01, BaseEncoding::WinAnsi) == None`, plus the existing cases called with their own slot (the driver's fonts always put `/Gxx` at code xx, so nothing is lost on them). The requester's snippet is operator-authored, MIT, and **not compiled against pdfcer**. Same text-extraction family as `Pass 750.0` (`F128`). **core.**
> - *FEATURES:* new Planned rows for `757.0`, `758.0` and `759.0` (a new capability each, all `[ ]`); `756.0`, `760.0`, `761.0` and `762.0` correct or generalise existing capabilities and add no row (the "Preflight text report" and "Ink Manager: list inks" rows stay as they are until these ship).

> **`Pass 748.9` and `748.10` SHIPPED (1693rd filing, `12333799`, `9e20681a`); see *Shipped*.** The O458 preflight round is complete in code; release `v0.172.0` is pending. Their bullets below are kept as filed. Still open: `729.1` (`convert_to_pdfa`) and the `to-pdfa` CLI half of `729.2`.
>
> **`Pass 729.0`, `748.6` and `748.8` SHIPPED (1692nd filing, `c4cd74cc`, `63d0219b`, `debd0d63`); see *Shipped*.** Preflight round still open: `748.9` and `748.10`, both in flight. Their bullets below are kept as filed. `729.1` (`convert_to_pdfa`) and the `to-pdfa` CLI half of `729.2` remain open; `validate-pdfa` is done. Owed (no ID): `convert-pdfx` font embedding, image downsampling, OPI removal.
>
> **`Pass 748.4` and `748.5` SHIPPED (1691st filing, `29888e43`, `a8e4da20`); see *Shipped*.** Preflight round still open: `748.6`, `748.8`, `729.0` (in flight), `748.9` (after `748.8`), `748.10` (queued). Their bullets below are kept as filed. Owed (no ID): convert-colours gaps (Selection scope, spot colours, inline images, mesh and function shadings, Type 3 glyphs, `/DA`).
>
> **`Pass 748.7` SHIPPED (1690th filing, `a4d41557`); see *Shipped*.** Its bullet below is kept as filed. Owed: checks for 76 machine-decidable PDF/UA rows (no ID).
>
> **`Pass 748.1`, `748.2` and `748.3` SHIPPED (1689th filing, `83317911`, `bc0273af`, `b76734ff`); see *Shipped*.** Preflight arc still open: `748.4`-`748.9`, `748.10`, `729.0`. The per-Pass bullets for `748.1`-`748.3` in the 1687th-filing text below are kept as filed; the `748.2` open question (Type 3 and pattern hairlines) is answered: not covered, disclosed.

> **`Pass 746.0` (`X108`) and `Pass 747.0` (`X107`) SHIPPED (1688th filing, `8aa20670`, `d9ad2e6c`); see *Shipped*.** Their owed items: `copy_pages` split disclosure at copy time; a §14.11.4 spec-RAG file; the extract shared-dict edge test; `pdfcer-ink` publish order before `pdfcer-render` in `docs/NEXT_SESSION.md`; a fuzz target for ink; `CmykBuffer` pixel storage; `pdfcer-flatten`'s separate `Blend`.

> **`Pass 748.0` SHIPPED (1688th filing, `95969afc`); the preflight arc is OPEN with `748.0` done, `748.1`-`748.9` not started, and `748.10` newly filed.** The 1687th-filing text below is kept as filed; its `748.0` bullet is delivered except the total-area-coverage check, which moved to `748.10`.
>
> - **`Pass 748.10` (new, 1688th filing): total area coverage as a preflight check.** Needs rasterising, which `pdfcer-core` cannot do, so it lives in `pdfcer-render` or is built on the new `pdfcer-ink` crate, reusing the `748.0` `Finding` type (rule, page, rect, measured TAC against a limit). **Divergence, exceeds Acrobat** (no native TAC check; it lives in Output Preview). IDs `748.10`, `748.11` grep-checked unused in `docs/` before filing. Position in the order not yet decided (the engineer's to set).
> - **Owed under `748.0` (no ID):** the colour walk does not yet descend into Type 3 glyph procedures or soft-mask groups.
> - **Inputs now named (spec librarian, written this round):** `748.5` (PDF/X) is built from `D:\Dev\Rag-Specialized\PDF_Spec\pdfx\pdfx__req__inventory_index.md` (74 rows; 23 unsourced at some level; X-4 is the weakest). `748.7` (PDF/UA) is built from `D:\Dev\Rag-Specialized\PDF_Spec\pdfua\pdfua__req__inventory_index.md` (UA-1: 143 rows, 0 unsourced; UA-2: 139 rows, 6 unsourced). **A row not sourced for a level is reported as "not checked", never "passed".**

> **`Pass 748.0`-`748.9` FILED 2026-11-23 (1687th filing): the PREFLIGHT ENGINE (ARC OPEN, none started; source `O458` from `pdfcer-gui`; no shell here, engineer assigns final IDs and runs the gates).** Requests in `D:\Dev\FeatureRequests\pdfce_FeatureRequests\open\`: `request_preflight_engine.md`, `request_flatten_transparency.md`, `request_hairline_fix.md`, `request_ink_manager.md`, `request_convert_colours.md`, `request_pdfx_validate_convert.md`, `request_pdfua_validate.md`, `note_pdfa_waiting.md`. Design input (Acrobat RAG, capability only): `Acrobat_Features\prepress__preflight_{profile_library_and_import_export,checks_properties_and_severity,fixups_catalog}.md`, `prepress__ink_manager.md`, `prepress__fix_hairlines.md`, `prepress__convert_colors_options_and_embed_modes.md`.
>
> **Ordering:** `748.0` first; then `748.2`, `748.3`, `748.1` in parallel; then `748.4`, `748.5`, `748.7`, `748.6`, `748.8`, `748.9`, `729.0`. **Release rule (operator's standing rule): the round is released when ALL of it is done.**
>
> - **`748.0` the `pdfcer-core::preflight` framework.** Types: `Severity` (Error/Warning/Info), `Check` enum with parameters, `ProfileRule`, serialisable `Profile`, `Finding`, `PreflightReport`. A `Finding` carries rule, severity, 1-based page, target, page-space rect, a sentence, and measured value against the limit; target is document, page, page object (`vector::page_objects` index), form leaf, annotation `ObjId`, font, colour space or image. `preflight::run(&DocumentView, &Profile, progress/cancel)` is read-only, safe on a worker. First-cut checks, built on existing functions: image below N effective ppi (`space_audit`); font not embedded; no output intent; no TrimBox/ArtBox; RGB in a CMYK job / Lab present; spot ink not in an allowed list; overprint use; encryption; PDF version above a ceiling. Built-in profiles start with a digital-printing default. A **"needs a person"** finding kind is never reported as passed. A **result cap is disclosed when hit**, never silently truncated (Acrobat caps at 25,000 per document and the disclosure behaviour is unmeasured). CLI `pdfcer preflight <file> --profile NAME|FILE`, one line per finding, nonzero exit on an Error finding. **Divergence, exceeds Acrobat:** total area coverage as a check (Acrobat has no native TAC check; it lives in Output Preview).
> - **`748.1` transparency.** `has_transparency(&DocumentView, page) -> TransparencyUse` (fast resource scan) and `EditSession::flatten_transparency(pages, FlattenOptions)`: vector regions via `pdfcer-flatten`, only what it cannot compute rasterised at the caller's ppi; options keep-text and keep-strokes; one undo step; report of vector regions, rasterised regions with reasons, text converted to outlines, spot inks touched. Fixup for "transparency present". CLI `flatten-transparency`.
> - **`748.2` hairlines.** `hairlines(&DocumentView, page, min_width_pt)` measures effective width in device space after the CTM and flags width 0; `EditSession::fix_hairlines(scope, min_width_pt)` raises each stroke in its own user space so the rendered width equals the minimum. The report counts changed objects, because pdf dimensions' lineweights move. Acrobat's Fix Hairlines also offers Type 3 glyph and pattern hairlines (flagged by Adobe as giving unexpected results); decide and disclose whether `748.2` covers them. Check plus fixup. CLI.
> - **`748.3` Ink Manager.** `inks(&DocumentView) -> Vec<InkUse>`; `EditSession::alias_ink(from, to)` across every Separation/DeviceN; `EditSession::spot_to_process(inks|All)`, keeping overprint and reporting where it cannot. **Divergence:** Acrobat applies the Ink Manager at output time only and silently drops aliases on spot-to-process; these are document edits with disclosed reports. Fixup for "spot ink not in allowed list". CLI.
> - **`748.4` convert colours.** `EditSession::convert_colours(scope, ColourConversion)`: source spaces, an ICC destination or the output intent, rendering intent, keep-pure-K, BPC; images converted in their pixels; report per source space with out-of-gamut counts and anything unconverted with its reason; optional output-intent embedding, disclosed when it replaces an existing intent. Goes through icccer (decision 064). Fixup for "RGB in CMYK job" / "Lab present". CLI.
> - **`748.5` `validate_pdfx(&DocumentView, PdfxLevel)`** for X-1a, X-3, X-4, built from the requirement inventory the spec librarian is writing under `PDF_Spec\pdfx\` (items not yet sourced are labelled NOT SOURCED, never asserted); findings in the `748.0` `Finding` type; built-in PDF/X profiles.
> - **`748.6` `convert_to_pdfx(..., PdfxLevel, OutputIntent) -> (bytes, report)`** using `748.1`, `748.3`, `748.4`; sets `GTS_PDFXVersion`, XMP and the output intent; never writes the claim when the file does not conform.
> - **`748.7` `validate_pdfua(&DocumentView, PdfuaPart)`.** Clause-level findings from the spec librarian's PDF/UA inventory (Matterhorn-sourced); machine-undecidable checks reported as needs-a-person; a PDF/UA profile. **Exceeds Acrobat**, which has no PDF/UA validator.
> - **`748.8` PDF/UA fixups:** set `/Lang`, `DisplayDocTitle`, mark untagged decorative content as an artifact, `/Tabs /S`; write the `pdfuaid` XMP only once the rest passes.
> - **`748.9` `Fixup` type and `EditSession::apply_fixup(&Fixup, scope)`**, scopes this finding / this rule / all, one undo step; returns what changed and what it could not. Wires the `748.1`-`748.4` and `748.8` fixups; adds a downsample-images-above-a-ceiling fixup on `space_audit`; profile import/export; the report written as text.
> - **Rule 4 throughout:** every inferred or changed thing is disclosed in the report, never silent; a fixup that cannot complete says what it left.
> - *FEATURES:* one new Planned row per capability (preflight engine, flatten, hairlines, ink manager, convert colours, PDF/X validate and convert, PDF/UA validate and fixups), all `[ ]`; the existing "Transparency flattening" row (`Pass 627.0`) is cross-referenced to `748.1`.

> **Against `Pass 729.0` (1687th filing):** `validate_pdfa`'s findings use the `748.0` `Finding` type, so PDF/A is one more preflight profile (`note_pdfa_waiting.md`); `729.0` is ordered after `748.0` and last in the round. The rest of the arc below is unchanged.

> **`Pass 729.0`-`729.2` FILED 2026-11-20 (1665th filing): PDF/A validation and conversion (ARC OPEN, none started; no shell here, engineer assigns final IDs and runs the gates).** Source: `pdfcer-gui` `request_pdfa_conversion.md`, the only GUI-blocking item; answered "not in v0.167.0, next arc" in `reply_pdfa_conversion_NOT_THIS_CYCLE.md`, so `v0.167.0` goes out naming it as the one gap. IDs `729.0`-`729.2` grep-checked unused across `docs/` before filing.
>
> - **`Pass 729.0` `validate_pdfa(bytes, PdfaLevel) -> PdfaReport`** for levels 1b, 2b, 3b. Built from the spec inventory hub `D:\Dev\Rag-Specialized\PDF_Spec\pdfa\pdfa__req__inventory_index.md` (its F rows are the failable requirements). Every finding names its clause and the object. The report states which rules it checks, so partial coverage never reads as conformance. Oracle: veraPDF, out-of-tree, against `fixtures/external/veraPDF-corpus`. Must report `/JXLDecode` as non-conforming (no ISO 32000 clause, any version).
> - **`Pass 729.1` SHIPPED (1777th filing, `bd729d8b`); see *Shipped*. Shipped as the session verb `EditSession::convert_to_pdfa(level, &PdfaConversion)`, not the signature below. The bullet is kept as filed.** `convert_to_pdfa(bytes, PdfaLevel) -> (Vec<u8>, PdfaReport)`. Embeds fonts; writes XMP `pdfaid`; adds an output intent (sRGB only, as a named, disclosed choice); strips the forbidden actions, listed. Attachments are removed only as an explicit option, naming 3b. Output is always re-validated. No silent rasterise fallback. A signed input is refused by default. Rule 4 applies: every change is disclosed, never silent.
> - **`Pass 729.2` CLI `validate-pdfa` and `to-pdfa`** (both `unimplemented_stub` today). **`to-pdfa` SHIPPED (1778th filing, `143a0e58`); see *Shipped*. `validate-pdfa` was already done. The bullet is kept as filed.**
> - **Design input:** Acrobat brief `D:\Dev\Rag-Specialized\Acrobat_Features\pdfa_conform__conversion_fix_categories_and_refusals.md`.
> - *FEATURES:* rows "Validate an existing document against a named conformance standard" and "PDF/A conformance and validation" already exist in *Planned*, all engine boxes `[ ]`; they stay unticked until `729.2`.

> **`Pass 724.0`-`724.4` FILED 2026-11-19: "Everything that can go on the GPU" (ARC IN PROGRESS: `724.0` SHIPPED `6284ec33` 2026-11-19, `724.1` SHIPPED `66d61890`, `724.5` SHIPPED `2f9a3ab3` and `724.2` SHIPPED `2c9d3a2a`+`10141128` and `724.3` SHIPPED `b37560b3` 2026-11-20, `724.4` parts 1-4 SHIPPED 2026-11-20 (fills/strokes/clips `0d9b9761`, aliased fills, images, blend modes and groups `ed5884aa`), Shadings `704.3` open; filed by the librarian, no shell; engineer assigns the final IDs and runs the gates).** Operator ask (Ken, 2026-11-19, verbatim): *"You should put everything on the GPU that you can and put all of it in the next release."* It followed his question whether bounce light runs on the GPU: drawing does, but the probe-volume ray trace is CPU-only. `724` was grep-checked unused across `docs/` before filing (the highest shipped is `723.10`; the one `724.` hit, in `docs/ocr-engine-survey.md`, is unrelated text).
>
> **Ruling and shape (all members).** Decision 223 governs: a GPU result matches the CPU "pixel for pixel if possible", otherwise a measured, disclosed tolerance band; per-part switches; exports, CLI and Print stay CPU. The engine emits GLSL ES 3.00 text plus plain buffers and has no GL dependency (rule 2, `cargo tree` checked on any manifest change); `pdfcer-gui` runs the passes. WebGL 2 has no compute stage, so every pass is a fragment pass into RGBA32F targets. Validation is headless Edge + SwiftShader (compile, link and agreement only; real-GPU timing is the GUI's). The CPU path stays the oracle for every member.
>
> - **`Pass 724.0` GPU bounce probe build: SHIPPED `6284ec33` (2026-11-19, unreleased; entry in *Shipped*).** Text of the original acceptance is in that entry's deviations list. The release still waits for the whole arc.
> - **`Pass 724.1` GPU light-meter map: SHIPPED `66d61890` (2026-11-20, unreleased; entry in *Shipped*).**
> - **`Pass 724.5` GPU bounce build under an exposure: SHIPPED `2f9a3ab3` (2026-11-20, unreleased; entry in *Shipped*).** Added to the arc 2026-11-20 for `G311`; not a prerequisite of `724.4`.
> - **`Pass 724.2` GPU light-meter volume and disc reads: SHIPPED `2c9d3a2a` + `10141128` (2026-11-20, unreleased; entry in *Shipped*).**
> - **`Pass 724.3` = `Pass 669.1` GPU per-tile lamp lists: SHIPPED `b37560b3` (2026-11-20, unreleased; entry in *Shipped*).** Shipped under both IDs; the `669.1` Backlog entry is removed.
> - **`Pass 724.4` COMPLETE 2026-11-20: part 5d SHIPPED `f293cd05` (mesh and function-based shadings evaluated on the GPU; 1660th filing, entry in *Shipped*). The text that follows is the history up to 5c. Next: release `v0.166.0`.** Was: `Pass 724.4` = `Pass 704.1`-`704.5`, pulled in (IDs not renumbered). IN PROGRESS: `704.1` module and feature + `704.4` Fills & strokes SHIPPED `0d9b9761`, aliased fills SHIPPED `99b742b5`, `704.2` Images SHIPPED `7ba1c19c`, `704.5` Transparency SHIPPED `ed5884aa` (all 2026-11-20; entries in *Shipped*); `704.3` Shadings first half SHIPPED `f27666d0` (cache recorder records shadings, 1657th filing; entry in *Shipped*); `704.3` part 5b SHIPPED `74500d34` (shadings drawn on the GPU from CPU-recorded terms, 1658th filing; entry in *Shipped*); STILL OPEN: GPU-side evaluation of axial and radial shadings, because decision 223 §6's end-to-end speed gate at 300 DPI is NOT met for shading pages (about 87 ms GPU vs 66 ms CPU).** The `pdfcer-render` `gpu` feature: module and feature (`704.1`), Images (`704.2`), Shadings (`704.3`), Fills & strokes (`704.4`), Transparency (`704.5`). Full text stays in *Backlog* under `Pass 704.1`+ (pointer added there); decision 223's gate and risks apply unchanged.
> - **Explicitly NOT moved (serial or trivial):** BVH build (serial, data-dependent splits); `is_closed` welding (serial hash-weld); file parsing; `draw_data` edge welding (serial); `surface_measure` (trivial); camera fit (trivial); lamp culling (trivial; its per-pixel loop is `724.3`); exposure scaling (trivial).
> - **RELEASE RULE AMENDED (operator, 2026-11-20):** Ken asked for the release now with shadings on the CPU; v0.165.0 ships `724.0`-`724.3`, `724.5` and `724.4` parts 1-4. `Pass 724.4` stays open for `704.3`. Original rule, superseded: the next release waits until this arc (`724.0`-`724.4`, including `669.1` and `704.1`-`704.5`) is in. Supersedes any earlier "release when X" banner for the next version. *Note for the engineer:* `704.3`-`704.5` are large; if the arc cannot finish, the release needs a fresh operator decision, not a silent drop.
> - *FEATURES:* one new Planned row (all `[ ]`) for `724.0`-`724.2`; the existing GPU-snapshot Planned row (`704.x`) and the "3D lamp culling" row are cross-referenced, not duplicated.

> **`Pass 721.0` SHIPPED 2026-11-17 (1587th filing), `ce8fa9d2`; see its *Shipped* entry, removed from this list.** Rider still owed, not reported shipped: the `paste-clipboard` bitmap-paste note names a temp file path and compression mode the user never asked for (see *Still open* in that entry).

> **`Pass 721.1` SHIPPED 2026-11-17 (1588th filing), `0598d562`; see its *Shipped* entry, removed from this list.** Window and further verbs: `Pass 721.2` (Backlog).

> **1588th filing: operator direction (Ken, chat, 2026-11-17), RELEASE `v0.156.0` HELD until the open-request round is complete:** *"don't just release the light meter. There's a bunch of other features that need to come with it. check the feature requests folder, and when all is complete, then release the next version."* This supersedes the earlier "`721.0` alone, first" order. A triage of `D:\Dev\FeatureRequests\pdfce_FeatureRequests\open\` and the operator's wish list `D:\Dev\FeatureRequests\pdfcer-gui\KensFeatureRequestFile.MD` found the remaining engine work to be the three Passes below (all OPEN, none started; the "not yet taken up" requests the gate lists are otherwise shipped or GUI-side, per the engineer). IDs `720.2`, `722.0`, `647.3g`, `722.1` had zero hits as Passes across `docs/*.md` by grep (no shell; not run through `tools/check-ledger-numbers.py`). Next free IDs: `Pass 717.4`, `Pass 720.3`, `Pass 721.3`, `Pass 722.2`, `Pass 647.3h`.

> **`Pass 720.2` SHIPPED 2026-11-17 (1589th filing), `9e9a570b`; see its *Shipped* entry, removed from this list.**

> **`Pass 722.0` SHIPPED 2026-11-17 (1589th filing), `37d649a4`; see its *Shipped* entry, removed from this list.** Residue: `Pass 722.2` (Backlog).

> **`Pass 721.3` SHIPPED 2026-11-17 (1590th filing), `b5eb72e6`; see its *Shipped* entry, removed from this list.** The `v0.156.0` round is complete except publication: bump `a40088c4` is filed (1590th), tag and publish are a separate filing.

> **`Pass 721.4` SHIPPED 2026-11-17 (1591st filing), `9b288250`; see its *Shipped* entry (opened and shipped in one filing, `G290`).** Next free IDs: `Pass 717.4`, `Pass 720.3`, `Pass 721.5`, `Pass 722.3`, `Pass 647.3h`.

> **`Pass 721.5` SHIPPED 2026-11-17 (1593rd filing), `66ce4fd7`; see its *Shipped* entry (opened and shipped in one filing, `G291`; unreleased, `v0.157.0`).** Next free IDs: `Pass 717.4`, `Pass 720.3`, `Pass 721.6`, `Pass 722.3`, `Pass 647.3h`. `Pass 721.2` (rest of the assembly measure tool) stays next.

> **`Pass 722.4` SHIPPED 2026-11-17 (1597th filing), `36fae116`; see its *Shipped* entry (opened and shipped in one filing, `X086`; unreleased).** Next free IDs: `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.6`, `Pass 722.5`, `Pass 647.3h`.
>
> **`Pass 722.5` and `Pass 722.6` SHIPPED 2026-11-17 (1598th filing), `1a75c23c`; see their *Shipped* entries (opened and shipped in one filing, `X087` and `X088`; unreleased).** Next free IDs: `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.6`, `Pass 722.7`, `Pass 647.3h`.
>
> **`Pass 721.6` SHIPPED 2026-11-17 (1599th filing), `339c9295`; see its *Shipped* entry (opened and shipped in one filing; first slice of `Pass 721.2`; unreleased, `v0.158.0`).** Next free IDs: `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.7`, `Pass 722.7`, `Pass 647.3h`; decision `225`, rule `R264`. `Pass 721.2` (rest of the assembly measure tool) stays next.

> **`Pass 721.7` SHIPPED 2026-11-17 (1600th filing), `9e54fb55`; see its *Shipped* entry (opened and shipped in one filing; second slice of `Pass 721.2`; unreleased, `v0.158.0`).** Next free IDs: `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.8`, `Pass 722.7`, `Pass 647.3h`; decision `225`, rule `R264`. `Pass 721.2` (rest of the assembly measure tool) stays next.

> **`Pass 721.8` SHIPPED 2026-11-17 (1601st filing), `fb9db0cc`; see its *Shipped* entry (opened and shipped in one filing; third slice of `Pass 721.2`; unreleased, `v0.158.0`).** Next free IDs: `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.9`, `Pass 722.7`, `Pass 647.3h`; decision `225`, rule `R264`. `Pass 721.2` (rest of the assembly measure tool) stays next.

> **`Pass 722.7` SHIPPED 2026-11-18 (1604th filing), `172f9990`; see its *Shipped* entry (opened and shipped in one filing, `X089`; unreleased).** Next free IDs: `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.10`, `Pass 722.8`, `Pass 647.3h`; decision `225`, rule `R264`.

> **`Pass 722.8` SHIPPED 2026-11-18 (1605th filing), `3f89304e`; see its *Shipped* entry (opened and shipped in one filing, `X089` addendum; unreleased, `v0.158.0`).** Next free IDs: `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.10`, `Pass 722.9`, `Pass 647.3h`; decision `225`, rule `R264`.

> **`Pass 722.9` SHIPPED 2026-11-18 (1606th filing), `77344e5b`; see its *Shipped* entry (opened and shipped in one filing, `X089` follow-up; unreleased, `v0.158.0`).** Next free IDs: `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.10`, `Pass 722.10`, `Pass 647.3h`; decision `225`, rule `R264`.

> **`Pass 647.10` (`871dd4cd`, `5aa275b2`, `G299`) and `Pass 647.11` (`e5cd14ec`, `G300`) SHIPPED 2026-11-18 (1612th filing); see their *Shipped* entries (opened and shipped in one filing; unreleased). The `v0.159.0` round is OPEN with these two.** `Pass 647.12` is RESERVED for `G301`, OPEN and in progress (not yet shipped). Next free IDs: `Pass 647.13`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.13`, `Pass 722.10`, `Pass 647.3h`; decision `225`, rule `R264`. `647.10` and `647.11` had zero hits in `ROADMAP.md` and `docs/history` by the engineer's grep before filing.

> **`Pass 647.12` (`e7dcdb8c`, `G301`) and `Pass 723.0` (`c52d1fbe`, `X090`) SHIPPED 2026-11-18 (1613th filing); see their *Shipped* entries (unreleased; the `v0.159.0` round now carries `647.10`, `647.11`, `647.12`, `723.0`).** This supersedes the "`647.12` RESERVED" sentence in the banner above. Next free IDs: `Pass 647.13`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.13`, `Pass 722.10`, `Pass 723.1`, `Pass 647.3h`; decision `225`, rule `R264`. `647.12` and `723.0` had zero hits in `ROADMAP.md` and `docs/history` before filing (grep of `docs/` by this role; `tools/check-ledger-numbers.py` not run, no shell).

> **`Pass 721.13` (`fe99f7da`, `E068`) SHIPPED 2026-11-18 (1615th filing); see its *Shipped* entry (opened and shipped in one filing; unreleased, joins the `v0.159.0` round).** Next free IDs: `Pass 647.13`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.14`, `Pass 722.10`, `Pass 723.1`, `Pass 647.3h`; decision `225`, rule `R264`. `721.13` was the next free ID per the 1613th banner (not re-grepped beyond that; no shell).

> **`Pass 723.1` (`e5c436cb`, `X091`) SHIPPED 2026-11-18 (1616th filing); see its *Shipped* entry (opened and shipped in one filing; unreleased, joins the `v0.159.0` round).** Next free IDs: `Pass 647.13`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.14`, `Pass 722.10`, `Pass 723.2`, `Pass 647.3h`; decision `225`, rule `R264`. `723.1` was the next free ID per the 1615th banner (not re-grepped beyond that; no shell).

> **`Pass 723.2` (`421da52f`, `X092`) SHIPPED 2026-11-18 (1618th filing); see its *Shipped* entry (opened and shipped in one filing; unreleased, joins the `v0.159.0` round).** Next free IDs: `Pass 647.13`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.14`, `Pass 722.10`, `Pass 723.3`, `Pass 647.3h`; decision `225`, rule `R264`. `723.2` was the next free ID per the 1616th banner (not re-grepped beyond that; no shell).

> **`Pass 723.3` (`67b568c2`, `X093`) SHIPPED 2026-11-18 (1619th filing), and chore `3f76bf88` (build-cache pruning) FILED; see their *Shipped* entries (`723.3` opened and shipped in one filing; unreleased, joins the `v0.159.0` round).** Next free IDs: `Pass 647.13`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.14`, `Pass 722.10`, `Pass 723.4`, `Pass 647.3h`; decision `225`, rule `R264`. `723.3` was the next free ID per the 1618th banner (not re-grepped beyond that; no shell).

> **`Pass 723.4` (`d0d2fbe4`, `X093` addendum) SHIPPED 2026-11-18 (1621st filing); see its *Shipped* entry (opened and shipped in one filing; unreleased, joins the `v0.160.0` round).** Next free IDs: `Pass 647.13`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.14`, `Pass 722.10`, `Pass 723.5`, `Pass 647.3h`; decision `225`, rule `R264`. `723.4` was the next free ID per the 1620th filing (not re-grepped beyond that; no shell).

> **`Pass 647.13` (`11d2c93a`, `G303`) SHIPPED 2026-11-18 (1622nd filing); see its *Shipped* entry (opened and shipped in one filing; unreleased, joins the `v0.160.0` round).** Next free IDs: `Pass 647.14`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.14`, `Pass 722.10`, `Pass 723.5`, `Pass 647.3h`; decision `225`, rule `R264`. `647.13` was the next free ID per the 1621st filing (grep of this file found no other `Pass 647.13`; no shell).

> **`Pass 721.14` (`c039fe16`, `G302`) SHIPPED 2026-11-18 (1623rd filing); see its *Shipped* entry (opened and shipped in one filing; unreleased, joins the `v0.160.0` round).** Next free IDs: `Pass 647.14`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.15`, `Pass 722.10`, `Pass 723.5`, `Pass 647.3h`; decision `225`, rule `R264`. `721.14` was the next free ID per the 1622nd banner (grep of `docs/` found it only as a free-ID mention; no shell).

> **`Pass 723.5` (`f9d4ce3f`, `X094`) SHIPPED 2026-11-18 (1625th filing), and `dcc684dd` (follow-up to `Pass 721.14`, no new ID) FILED; see their *Shipped* entries (unreleased, join the `v0.160.0` round).** Next free IDs: `Pass 647.14`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.15`, `Pass 722.10`, `Pass 723.6`, `Pass 647.3h`; decision `225`, rule `R264`. `723.5` was the next free ID per the 1623rd banner (not re-grepped beyond that; no shell).

> **`Pass 723.6` (`ba072d65`, `X095`) and `Pass 723.7` (`934851fc`, `X096`) SHIPPED 2026-11-18 (1626th filing); see their *Shipped* entries (opened and shipped in one filing; unreleased, they join `v0.161.0`, NOT `v0.160.0`).** Next free IDs: `Pass 647.14`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.15`, `Pass 722.10`, `Pass 723.8`, `Pass 647.3h`; decision `225`, rule `R264`. `723.6` was the next free ID per the 1625th banner and `723.7` followed it (engineer states `723.8` next; no shell).

> **`Pass 647.14` (`08946512`, `G304`) SHIPPED 2026-11-19 (1628th filing); see its *Shipped* entry (opened and shipped in one filing; unreleased, joins `v0.161.0`).** Next free IDs: `Pass 647.15`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.15`, `Pass 722.10`, `Pass 723.8`, `Pass 647.3h`; decision `225`, rule `R264` (the others unchanged from the 1626th filing, not re-measured; no shell).

> **`Pass 723.8` (`c2c0efeb`, `X097`) and `Pass 723.9` (`519d0f81`, `X098`) SHIPPED 2026-11-19 (1629th filing); see their *Shipped* entries (opened and shipped in one filing; unreleased, join `v0.161.0`).** Next free IDs: `Pass 647.15`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.15`, `Pass 722.10`, `Pass 723.10`, `Pass 647.3h`; decision `225`, rule `R264` (engineer-supplied; not re-measured; no shell).

> **`v0.161.0` PUBLISHED 2026-11-19 (1631st filing; tag on `45d6b341`, 8 GitHub assets, 16 crates on crates.io, OneDrive `pdfcer2`); see its *Shipped* entry** (carries `723.6`, `723.7`, `647.14`, `723.8`, `723.9`). Next release writes `pdfcer1`. Next free IDs unchanged from the 1629th banner.

> **`Pass 723.10` (`4aae502e`, `X099`) SHIPPED 2026-11-19 (1632nd filing); see its *Shipped* entry (on `main` locally, unreleased; the next release, `v0.162.0`, carries it).** Next free IDs: `Pass 647.15`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.15`, `Pass 722.10`, `Pass 723.11`, `Pass 647.3h`; decision `225`, rule `R264` (engineer-supplied; not re-measured; no shell).

> **`v0.162.0` release bump `0499d787` filed 2026-11-19 (1633rd filing); see its *Shipped* entry. NOT yet tagged, packaged, deployed or published** (carries `Pass 723.10`). Next release slot: `pdfcer1`. Next free IDs unchanged from the 1632nd banner.

> **`v0.162.0` PUBLISHED 2026-11-19 (1634th filing; tag on `052f7c9a`, 8 GitHub assets, 16 crates on crates.io, OneDrive `pdfcer1`); see its *Shipped* entry** (carries `723.10`). Next release writes `pdfcer2`. Next free IDs unchanged from the 1632nd banner.

> **`Pass 721.15` (`G305`), `Pass 721.16` (`G306`) and `Pass 721.17` (`G307`), all `9abc37c3`, SHIPPED 2026-11-19 (1635th filing); see their *Shipped* entry (opened and shipped in one commit; unreleased, the next release is `v0.163.0`).** Next free IDs: `Pass 647.15`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.18`, `Pass 722.10`, `Pass 723.11`, `Pass 647.3h`; decision `225`, rule `R264` (the others unchanged from the 1634th filing, not re-measured; no shell).

> **`v0.163.0` release bump `ac43cfd0` filed 2026-11-19 (1637th filing); see its *Shipped* entry. NOT yet tagged, packaged, deployed or published** (carries `Pass 721.15`, `721.16`, `721.17`). Next release slot: `pdfcer2`. Next free IDs unchanged from the 1635th banner.

> **`v0.163.0` PUBLISHED 2026-11-19 (1638th filing; tag on `b7bef2de`, 8 GitHub assets, 16 crates on crates.io, OneDrive `pdfcer2`); see its *Shipped* entry** (carries `721.15`, `721.16`, `721.17`). Next release writes `pdfcer1`. Next free IDs unchanged from the 1635th banner.

> **`Pass 721.18` (`2d00ad39`, `G308`) SHIPPED 2026-11-19 (1639th filing); see its *Shipped* entry (opened and shipped in one commit; unreleased, the next release is `v0.164.0`).** Next free IDs before the banner below: `Pass 647.15`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.19`, `Pass 722.10`, `Pass 723.11`, `Pass 647.3h`; decision `225`, rule `R264` (the others unchanged from the 1635th banner, not re-measured; no shell).

> **`Pass 721.19`, `721.20`, `721.21` (`16d480c6`, `G309`) SHIPPED 2026-11-19 (1640th filing); see their *Shipped* entry (unreleased; the next release is `v0.164.0`).** Next free IDs: `Pass 647.15`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.22`, `Pass 722.10`, `Pass 723.11`, `Pass 647.3h`; decision `225`, rule `R264`.

> **`Pass 721.22` (`e7ffcea4`, `X100`) SHIPPED 2026-11-19 (1642nd filing); see its *Shipped* entry (unreleased; inside `v0.164.0`).** Next free IDs: `Pass 647.15`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.23`, `Pass 722.10`, `Pass 723.11`, `Pass 647.3h`; decision `225`, rule `R264`.

> **`v0.164.0` release bump `f837cac1` filed 2026-11-19 (1641st filing); see its *Shipped* entry. NOT yet tagged, packaged or published** (carries `Pass 721.18`, `721.19`, `721.20`, `721.21`). Next release slot: `pdfcer1`. Next free IDs unchanged from the 1640th banner.

> **`Pass 721.23` (`a23ea1a1`, `G310`) SHIPPED 2026-11-19 (1643rd filing); see its *Shipped* entry (unreleased; inside `v0.164.0`).** Next free IDs: `Pass 647.15`, `Pass 717.4`, `Pass 718.5`, `Pass 720.3`, `Pass 721.24`, `Pass 722.10`, `Pass 723.11`, `Pass 647.3h`; decision `225`, rule `R264`.

> **`v0.164.0` PUBLISHED 2026-11-19 (1644th filing; tag on `ac3e5690`, 8 GitHub assets, 16 crates on crates.io, OneDrive `pdfcer1`); see its *Shipped* entry** (carries `721.18`-`721.23`). Next release writes `pdfcer2`. Next free IDs unchanged from the 1643rd banner.

> **`d278cc2a` (follow-up fix to `Pass 647.12`, no new ID) FILED 2026-11-18 (1617th filing); see its *Shipped* entry (unreleased, joins the `v0.159.0` round).** Next free IDs unchanged from the 1616th banner.

> **`Pass 647.3g` (OPEN, NOT STARTED; NOT gating `v0.156.0` unless the operator says so): XFA page-background fields bind per page (request `X016` item 1, the only unshipped part of `X016`).** Part of the `Pass 647.x` arc (decision 204, paced slowly). The criteria sit under the `Pass 647.3` heading further down this file (heading status corrected this filing: `647.3a` to `647.3f` shipped); the fresh slice is the per-page instance index (`Area[0]`, `Area[1]`, ...), a per-page value surviving save and reopen, and `match="global"` or an explicit `<bind ref>` staying one shared value, synthetic templates only. Reply to `X016` owed when it ships.

> **1578th filing: operator request (Ken, chat, 2026-11-17), five Passes, all OPEN, none started. `720.0`, `720.1`, `717.2` had zero hits across `docs/*.md` and `docs/history/` by grep (no shell; not run through `tools/check-ledger-numbers.py`). Next free IDs: `Pass 717.3`, `Pass 720.2`, `Pass 721.0`.** Ken's words: *"One thing deferred: carrying ce dimension groups through merge and insert so that count becomes zero. It's in the backlog; the GUI project has been told. Can you please complete this and grouping within groups. Also not sure if it was addressed but if I use the copy as vector commands (I assume if I use cut instead it has the same issue and if there isn't a cut yet to do this there should be) and paste into pdfcer instead of a drawing program the paste is done as a bitmap instead of a vector - this was with an older version and haven't tried in the newest. Also please upgrade to the latest egui and refactor as nessecary."*
>
> **`Pass 718.2` SHIPPED 2026-11-17 (1579th filing), `ac29b6d0`; see its *Shipped* entry, removed from this list.** Also closes `Pass 713.1` (same gap).
>
> **`Pass 717.1` SHIPPED 2026-11-17 (1580th filing), `b46412cc`; see its *Shipped* entry, removed from this list.** `Pass 717.3` (new, Backlog) is the residue; next free ID `Pass 717.4`.
>
> **`Pass 717.2` SHIPPED 2026-11-17 (1581st filing), `3e65dc61`; see its *Shipped* entry, removed from this list.** Next free IDs: `Pass 717.4`, `Pass 720.2`, `Pass 721.0`.
>
> **`Pass 720.0` SHIPPED 2026-11-17 (1582nd filing), `928f40cc`; see its *Shipped* entry, removed from this list.** Next free IDs: `Pass 717.4`, `Pass 720.2`, `Pass 721.0`. (Scout finding kept: the bitmap paste the operator saw is two `pdfcer-gui` defects, handed over in `D:\Dev\FeatureRequests\pdfce_FeatureRequests\open\notice_2026-11-17_operator_asks_vector_paste_and_cut_as_vector.md`.)
>
> **`Pass 720.1` SHIPPED 2026-11-17 (1583rd filing), `ed006b9e`; see its *Shipped* entry, removed from this list.** Nothing of the four-part egui/groups/paste request is open on the engine side; `717.3` stays Backlog. Next up has no head. Next free IDs: `Pass 717.4`, `Pass 720.2`, `Pass 721.0`.

> **1573rd filing: `G283`, `G284`, `G285`, `G287` SHIPPED as `Pass 718.0` (`011b78b0`); `G286` ask 2 as `Pass 718.1` (`7d8a7bf3`); see *Shipped*. `G286` ask 1 was OPEN as `Pass 718.2` (Backlog, overlaps `Pass 713.1`); SHIPPED 1579th filing (`ac29b6d0`). `Pass 718.3` is the next free ID.**

> **1572nd filing: `G280` SHIPPED as `Pass 717.0` (`7ec18b00`); `G281` as `Pass 715.0` (`99235b6f`), `G282` as `Pass 716.0` (`cdfbc01f`); see *Shipped*. No open `pdfcer-gui` request of this round is known from here. `Pass 717.1` (Backlog) is the owed `_in_form` twin; `Pass 717.2` is the next free ID.**

> **1512th filing: `X071` (operator, crates consumer; `D:\Dev\FeatureRequests\pdfce_FeatureRequests\open\request_X071_down_rollover_rich_text_and_signature_appearances.md`) filed as three Passes, all OPEN, none started. The request asked to start only after the release carrying `X069`/`X070`; `v0.145.0` was tagged at `9077e43aafd40cd07effef67dd0031f9bd36ab52` on 2026-11-11 (operator-reported; not checked from here, no shell), so `X071` is active. `700.8`, `700.9`, `700.10` had zero hits across `docs/*.md` by grep (no shell; not run through `tools/check-ledger-numbers.py`). Engine read named in the request: v0.144.0 (`5eb04866`). The three Parts are independent; each acceptance test must fail with its change reverted.**
>
> **`Pass 700.8` SHIPPED in the 1514th filing (`d3db449a`; see *Shipped*), removed from this list.**
>
> **`Pass 700.9` SHIPPED in the 1517th filing (`abf5be35`; see *Shipped*), removed from this list.** Its follow-up (embedded `/DR` family match, `/RV` text stream, `/DA`-vs-`/DS` setting, `TooLarge` test) SHIPPED in the 1519th filing (`dff079c5`; see *Shipped*). **Owed to `700.10` (engineer-stated, 1519th filing):** a stream `/RV` that fails to decode is drawn plain with no note; give it the `rich_unreadable` note as the string form has. Also open: a field's own `/DR` is not read; `pdfcer-render` view-time drawing uses the default precedence.
>
> **`Pass 700.10` SHIPPED in the 1523rd filing (`380cdc00`; see *Shipped*), removed from this list; `X071` is complete.** The `rich_unreadable` item owed to it above is closed; still open: a field's own `/DR` is not read, and view-time drawing uses the default precedence.

> **`Pass 700.11` (`X072`): SHIPPED 2026-11-11 (1528th filing), `f512b50a`; see its *Shipped* entry.**

> **`Pass 700.12` (`X073`): SHIPPED 2026-11-11 as `cc74f730` (1522nd filing); see *Shipped*.**

> **1518th filing: `Pass 700.13` - `700.18`: vector print parity with professional RIPs (operator request in chat, Ken, 2026-11-11; six Passes, all OPEN, none started).** `700.13`-`700.18` had zero hits across `docs/*.md` by grep (no shell; not run through `tools/check-ledger-numbers.py`). Ken, on the licensed print test file (local only, never committed): *"we need to make it so everything that should print as vector and not bitmap in [the file] prints as vector. I want parity with what professional printers would use."* Then, on the PDF-direct route and crate layout: *"Yes add the send straight to printers that read pdf. Also if any of these things should be in smaller crates then make them that way as well. We've been making a local experimental craft library in the d:/dev/pdfcraft project for rendering and printing and it will be porting your stuff there so that all craft apps will have the same print capabilities."*
> - **Measured baseline (engineer, `pdfcer` v0.145.0 release binary, 2026-11-11):** `pdfcer print` dry run to the default printer: 6 of 6 pages go "raster (transparency group)". EMF export per page, rasters / layers_rasterised / gradients_rasterised / images: p1 33/1/6/26, p2 9/9/0/0, p3 74/1/0/86, p4 17/1/4/12, p5 11/4/0/7, p6 13/3/0/10. Overprint: 243-388 paints per page affected, all refused (not composited) on the vector route.
> - **Parity target:** Adobe's print-production flattener at its High Resolution preset (raster/vector balance at full vector). Overlapping transparent or overprinted artwork is split into opaque non-overlapping atomic regions with computed colours; those regions stay vector, and only regions that involve images (or other genuinely raster content) become raster, at line-art/gradient ppi. A parallel `pdfcer-acrobat-librarian` task is extending the Acrobat RAG (`prepress__transparency.md` / `optimize__transparency_flattening.md`); the acceptance criteria below will be refined from it.
> - **Order:** `700.12` first (same EMF files); `700.17` (crate split) after `700.12` and before or with `700.13`, so the flattener lands in the final layout; then `700.13`, `700.14`, `700.15`; `700.16` is independent of the EMF work; `700.18` is run after each of `700.13`-`700.16`.

> **`Pass 700.13`: SHIPPED 2026-11-11 (1531st filing), `f37875fc`; see its *Shipped* entry.** Acceptance (b) only partly met (0/6 pages fully vector); the remaining patches fall to `700.14` / `700.15` and the parity report `700.18`.

> **`Pass 700.14`: SHIPPED 2026-11-12 (1535th filing), `8393f2eb`; see its *Shipped* entry.** Residue (translucent shadings, shadings inside not-flat regions, gradient-ppi patch) is a *Planned* FEATURES row with no Pass ID yet.

> **`Pass 700.15`: SHIPPED 2026-11-12 (1537th filing), `7ee06213`; see its *Shipped* entry.** Residue (image and shading masks, per-pixel route) is a *Planned* FEATURES row with no Pass ID yet.

> **`Pass 700.16`: SHIPPED 2026-11-11 (1521st filing), `587ed549`; see its *Shipped* entry.**

> **`Pass 700.17`: SHIPPED 2026-11-11 (1529th filing), `1978c956`; see its *Shipped* entry.** Owed from it: the `pdfcraft` channel note (`D:\Dev\FeatureRequests\pdfce_FeatureRequests\open\`) naming `pdfcer-emf`, and the GUI path switch.

> **`Pass 700.18`: the parity check on the licensed print test file.** A local-only script/report, never committed with the file, gives per page: vector/raster route, every raster region with its cause, and playback-vs-raster difference. Run after each of `700.13`-`700.16`. Closes when every page prints vector apart from regions whose cause is genuinely raster content. FEATURES: one *Planned* row (unticked).

> **`Pass 700.19` (`X074`): SHIPPED 2026-11-11 (1526th filing), `b4b09e32`; see its *Shipped* entry.**

> **`Pass 700.20` (`X075`): SHIPPED 2026-11-11 (1525th filing), `9dbb9f7a`; see its *Shipped* entry.**

> **`Pass 700.21`: SHIPPED 2026-11-12 (1538th filing), `21c92452`; see its *Shipped* entry.**

> **`Pass 700.18` PARTIAL (1539th filing), `03781353`; see its *Shipped* entry.** The tool and two fixes shipped; the Pass stays OPEN until every page prints vector apart from genuinely raster content, tracked by `700.22` and `700.23`.

> **`Pass 700.22` PARTIAL (1541st filing), `fd4f4010`; see its *Shipped* entry. REMAINDER OPEN: gradient-band decomposition of shading-driven soft masks** (a luminosity or alpha mask driven by a shading or gradient becomes a bitmap patch today).
> - **Approach to evaluate:** decompose a smooth-shading-driven mask into constant-alpha pieces or gradient triangles.
> - **Acceptance:** `soft_mask_varying` falls on a file that has such a mask; synthetic fixtures show GDI playback matching the raster. No test file currently has one, so a synthetic fixture comes first.
> - FEATURES: *Planned* row "Gradient-driven soft masks as vector in EMF", unticked.

> **`Pass 700.18` CLOSED and `Pass 700.23` mesh remainder CLOSED (1564th filing), `21aaf142`; see its *Shipped* entry.** Print parity met on all 6 pages of the licensed print test file. Remaining `700.23` items below, minus mesh banding, stay open.

> **`Pass 700.23`: PARTIAL (1550th filing), `69e26bed` (spot/DeviceN shadings band on ink pages) on top of `01692479`, `e7d6d124`, `0ea71339`, `670b2130` and `cc97eed5`. REMAINDER OPEN: mesh banding for type 4-7 shadings (p1's 2 patches are type 7), type 1 shadings and its ink/overprint route, steep two-circle radial GDI error, wiring `tight_mask_patches` into the print route (gradient-band soft masks stay `700.22`).**
> - **1550th, SHIPPED `69e26bed` (spot/DeviceN shadings band as flat spot fills on ink pages).** Shadings the EMF vector route refused (cause Spot) now band through the flattener's existing spot path; no second spot path. Per-plate rules match the raster under separation simulation; a shading the raster does not plate is still refused. New render-internal types `SpotRamp`, `SpotTints` and fields `GradientSpec::spots`, `ShadingSource::spots`, `FlatBand::authored`, used by `pdfcer-emf`; not on the GUI-facing surface, so `docs/core-api` is unchanged. No dependency change.
> - **Measured (licensed print test file, EMF 150 dpi):** p4 shading patches 4 to 0, bitmap area 11.539% to 9.815%, verdict not met to met; mean error 8.222 to 8.429 and pixels over 8 6.656% to 6.861% (rise is GDI non-antialiased edge rows plus check-mark outlines that were an exact bitmap; flat interiors within 2 levels, mean 0.43). p1 mean 8.585, still not met: its 2 remaining shading patches are type 7 tensor meshes, refused as "incomplete ramp"; a mesh has no ramp, so this needs mesh banding. p2/p3/p5/p6 unchanged 5.338/7.696/7.055/7.031. `pdfcer print --vector-transparency --vector-shadings` dry run reports vector on all 6 pages.
> - Tests: axial and two-circle radial, each with and without overprint, GDI playback checked against the raster; sabotage (dropping spot planes; ignoring overprint rules) each failed. pdfcer-emf 17 / 105 (1 ignored) / 7 pass; render library 579 pass; shading-bands file 9 of 9.
> - **Open (new):** (1) mesh banding for type 4-7 shadings (new Pass). (2) steep two-circle radials band 5-7 levels off over about 280-370 px in GDI playback; a plain process-cyan control shows the same error, so the cause is unknown and predates this change. (3) the mesh refusal reason reads "incomplete ramp" where "unpaintable" is accurate; never shown to the user.
> - FEATURES: the 1547th row widened to spot shadings (core+cli, gui unticked); the *Planned* "EMF vector-gap remainders" row rewritten to the remainders above.
> - **1548th, SHIPPED `01692479` (overprinted shadings band as vector on ink pages).** `pdfcer-render` records with each gradient/shading the per-channel overprint rules its raster uses (ISO 32000-2 Table 149; new pub field `overprint: Option<[ComponentRule; 4]>` on `GradientSpec` and `ShadingSource`, present only for an overprinted Separation/DeviceN shading naming a process colour); the raster's ramp narrowing moved to one shared helper `overprint::narrow_to_reach` so raster and export cannot drift. `pdfcer-emf`: on an ink page each band is an overprinted flat fill through the existing flattener (no second overprint path); named channels take the band tint, others keep what is beneath incl. spot planes. Overprinted DeviceCMYK shading paints normally (names all four channels), as the raster does; on an RGB page the rules are ignored, as in the raster. **API note:** the new pub field breaks struct-literal construction of those structs; the next 0.x minor carries it.
> - **Measured (licensed print test file, EMF 150 dpi):** p1 patched ops 42 to 40, shading patches 4 to 2 (of the original 12, now 2); p4 shading patches 4 to 0 (3 reclassified as spot patches, 1 now vector). Parity means p1..p6 8.581/5.338/7.696/8.222/7.055/7.031 to 8.585/5.338/7.696/8.223/7.055/7.031 (edge-aliasing size, not colour error); new baseline. `pdfcer print --vector-transparency --vector-shadings` reports vector on every page.
> - Tests in `crates/pdfcer-emf/tests/export_emf_shading_bands.rs` (old "overprinted stays a patch" test replaced): overprinted /Cyan ramp and DeviceCMYK radial over a yellow band with no bitmap; the /Cyan case plays back in GDI like the raster (sabotage: forcing knockout failed with 32,000 bad px, worst 215); overprinted shading over an image stays a patch, cause "what lies beneath" (guards behaviour, cannot falsify this change: the flattener refuses a non-flat backdrop anyway); spot shading on an ink page stays a patch. pdfcer-emf 103 pass (1 ignored); pdfcer-render 579+657+36 pass. Gates green: fmt, clippy `-D warnings --tests`, cli `--no-default-features` check, structure, public-fns, suite-name.
> - **Open (new):** an overprinted DeviceCMYK shading knocks out spot ink beneath it where the spec would keep it; the raster's two routes disagree on this too. Matters only where spot ink lies under the shading. **Still open:** spot/DeviceN shadings (3 on p4), p1's 2 unidentified shading patches, meshes, type 1, the older native gradient route dropping overprint/spot/blend.
> - FEATURES: the 1547th row now also covers overprint on ink pages (core+cli, gui unticked); the *Planned* "EMF vector-gap remainders" row narrowed (overprinted shadings done).
> - **1547th, SHIPPED `e7d6d124`.** With `--vector-transparency --vector-shadings`, type 2/3 shadings (`sh` or pattern) the transparency route handed to a raster patch now export as flat EMF vector bands (colour step capped at one level per band; band at least 1 device px at the widest rings). `pdfcer-render`: `GradientSpec` carries spot/overprint/blend, `ShadingSource` overprint/blend; `gradient_geometry` split from `gradient_spec`; gouraud radial ring tessellation split from raster knot thinning (new `gouraud/bands.rs`), which fixes near-touching radials coming out as 3 coarse steps. `pdfcer-emf`: new `vector/bands.rs`; overprinted shadings stay patches (cause Shading); a spot shading on an ink page stays a patch (cause Spot); `MAX_QUADS` 4096 to 16384 (bigger EMFs for big shadings). Print route: banded shadings no longer count as rasterised, so `pdfcer print` sends p1 as vector (was "raster (shading)").
> - **Measured (licensed print test file):** p1 patched ops 50 to 42 (8 of 12 type-2/3 shading patches banded; the 4 left are overprinted). p4 unchanged (all 4 shading patches overprinted). p1 parity mean 8.492 to 8.581, **accepted**: bands are within about 5 levels inside; the rise is GDI aliased edges of the former patch discs and text (vector edges elsewhere on the page already average 80). Pages 2-6 identical to baseline. **New baseline p1..p6: 8.581/5.338/7.696/8.222/7.055/7.031.**
> - Tests: new `crates/pdfcer-emf/tests/export_emf_shading_bands.rs` (banded with no bitmap and print route vector; playback matches raster incl. a crowded radial; CMYK banded in ink; overprint and spot stay patch; mesh stays patch), each sabotage-checked. Render 579 + 657 pass (2 ignored), EMF 101 pass (1 ignored). Gates green: clippy, fmt, cli `--no-default-features` check, structure, public-fns, suite-name. No core-api change.
> - **Still open:** overprinted shadings; spot/DeviceN shadings; type 1 and mesh shadings; the older native gradient route still drops overprint/spot/blend; the playback test tolerance is loose (1 px slack, 2 levels, a small exception count for crowded rings).
> - FEATURES: new Implemented row "EMF vector export of axial and radial shadings under transparency" (core+cli, gui unticked); the *Planned* `700.23` row narrowed.
> - **1545th, SHIPPED `0ea71339` (`pdfcer-flatten` only).** The 6 groups still patched "too complex" on the licensed print test file (p2 x3, p5 x1, p6 x2) all hit the paint ceiling (64): 165-677 glyph-outline paints in nested blend groups; just lifting ceilings cost up to 8.5 s per group. Fix: near-linear reduction (disjoint shapes skip the polygon boolean; a glyph wholly inside a background is punched out without one, new `src/punch.rs`; redundant covered-area bookkeeping removed). `Limits::max_paints` 64 to 1024; `max_vertices` 200k to 100k (old figure double-counted; same bound); new pub field `Limits::max_work` (10M boolean work units); region and vertex ceilings checked mid-step. **API note:** `Limits` is not `#[non_exhaustive]`, so the new field breaks struct-literal construction without `..Default`; nothing in the workspace does that; the next 0.x minor carries it.
> - **Equivalence and cost:** all 6 scenes give the same regions and colours old vs new (colour difference 0, area difference at most 2.3e-5). Per group 0.28-0.34 s / 21 ms / 11 ms against 0.5-8.5 s. Worst cases, old code at 64 paints vs new at 1024: stars 6.5 to 6.2 s (refused), bars over blobs 0.78 to 2.1 s (refused), offset squares 16 ms to 1.2 s (refused), disjoint dots 0.24 s to 15-66 ms.
> - **Measured (licensed print test file):** too-complex patches per page 0/3/0/0/1/2 to all 0, those groups now export as vector; other patch counts unchanged; full export 106.5 s to 98.5 s. Parity means 8.492/1.424/7.696/8.222/5.628/5.743 to 8.492/5.338/7.696/8.222/7.055/7.031; every verdict unchanged. The rise is edge aliasing from hard-edged vector text replacing a smoothed bitmap (p2: 4.6% of pixels differ by more than 32, only 0.04% after a 5x5 erosion, same as p1 which was already vector). **Engineer decision: accepted** (goal is vector wherever a professional RIP prints vector); **the new means are the baseline.** Remaining patches on that file are images and soft-mask images, which a professional flattener also rasterises.
> - Tests (each fails when the fix is undone), `crates/pdfcer-flatten/tests/flatten.rs`: `a_page_of_glyphs_over_a_background_flattens_and_keeps_every_hole`, `the_work_ceiling_refuses_overlapping_paints`. Gates green: fmt, clippy (flatten, emf), flatten 18+9+2, emf 17+96+7, `pdfcer-cli --no-default-features` check, rustdoc (broken links denied), structure. No manifest change. FEATURES: row reworded, no box change.
> - **1546th, doc-only follow-up `eabab3c8`.** `0ea71339` made `overlay::signed_area` a `pub(crate)` helper shared with `punch.rs` but left it undocumented; `tools/check-public-fns-documented.py` caught it before the push. One-sentence doc comment added (shoelace area, positive when counter-clockwise, so its sign is the winding). No behaviour change; gate now clean.
> - **1544th, (a) SHIPPED `670b2130`.** The EMF record canvas treated itself as RGB on a `/Group /CS /DeviceCMYK` page: a CMYK group was refused as a blending-space change and patched `Why::Unrecorded`, and the mirror case (RGB group on a CMYK page) slipped through modelled in CMYK. New private `composites_in_ink` in `crates/pdfcer-render/src/canvas/group_space.rs` reads `export.sites.subtractive_page`: CMYK-on-CMYK now recordable, RGB-on-CMYK refused honestly; `SiteCause::BlendingSpace` doc covers both directions. No signature change, no core-api edit. Tests: `crates/pdfcer-emf/tests/export_emf_group_space.rs` (3; the first two fail on revert, the GDI playback-parity one stays green either way). Gates green: render, emf, cli (structure, clippy, tests, `--no-default-features`, rustdoc).
> - **Measured (licensed print file):** `patched_unrecorded` per page 0/8/0/0/3/2 to 0/0/0/0/0/0; the 13 groups now carry honest causes (p2: 4 soft-masked image, 1 image, 3 too complex; p5: 2 image, 1 too complex; p6: 2 too complex). No group became vector. Beneath counts unchanged 19/17/51/19/17/21; parity means identical to baseline 8.492/1.424/7.696/8.222/5.628/5.743. Honesty/correctness fix, pixel output unchanged.
> - **Remainders:** (1) the 6 too-complex groups (p2 3, p5 1, p6 2) are the real vector gap; they exceed a `pdfcer-flatten` `Limits` ceiling (regions, vertices, paints or depth), which one is not yet measured. (2) type 1 ink/overprint route (below). (3) inside a soft mask's own recording the page still reads as RGB; harmless today as those refusals are discarded.
> - FEATURES: no box change; `700.23` Planned row rewritten to the remainders above.
> - **(b) SHIPPED.** The suspected drop was real and wider: `pdfcer-render` did not paint type 1 (function-based) shadings at all (ISO 32000-1 §8.7.4.5.2), and the CLI told the operator on export the file was malformed. New `crates/pdfcer-render/src/shading/function_based.rs`: the colour function sampled once on a 128x128 grid over `/Domain`, interpolated per pixel, mapped through the inverse of `/Matrix`; nothing outside the domain; `/Background` unused under `sh`; both `/Function` forms (one 2-in function, or an array of 1-out functions). `--vector-shadings` still declines type 1, so it exports as the painted bitmap. A stale "resolves but does not paint" note in `render_export.rs` and the same claim in `docs/core-api/03-capabilities.md` were corrected.
> - Tests: `crates/pdfcer-render/tests/function_based_shading.rs` (4, in `all.rs`) plus the emf test `a_function_based_shading_is_painted_and_kept_as_a_bitmap` (GDI playback); all five fail under three sabotages (no paint, domain transposed, forward instead of inverse matrix). 1,384 render+emf tests passed; fmt, clippy (render/emf/cli), cli `--no-default-features`, rustdoc (broken links denied), structure, core-api and suite-name gates green; one structure-baseline entry removed.
> - **(a) MEASURED, not yet fixed.** All 13 `patched_unrecorded` patches (p2 8, p5 3, p6 2) are isolated transparency groups with `/CS /DeviceCMYK`, one level below a page that is itself `/Group /CS /DeviceCMYK`. Cause: `group_in_space` in `crates/pdfcer-render/src/canvas/group_space.rs` sets `on_ink = matches!(self, Self::Cmyk(_))`, false for the record canvas even on a subtractive page; the group is refused as `ColorantBuffer`, reaches `SiteCause::BlendingSpace`, becomes `Why::Unrecorded`. A false approximation, not a non-separable blend as guessed. The fix is the next rung.
> - **Still open (1543rd):** the ink/overprint route does not handle type 1 (falls back to sRGB); `/Background` not painted for type 1 pattern fills (consistent with types 2-3).
> - **(c) `--tight-mask-patches` measured at 300 and 600 dpi** (`700.24`'s open item): bitmap area falls about 0.4 points on most pages (p3 12.58 to 9.99 at 300, 12.31 to 9.79 at 600); share of pixels off by more than 8 rises slightly (up to 0.2 points, p3); vector-gap patches unchanged (12/8/0/4/3/2). **Decision: the flag stays opt-in**; the parity loss is not a 150 dpi artefact.
> - FEATURES: type 1 row ticked core+cli (gui unproven); the *Planned* `700.23` row narrowed to the unrecorded-patch remainder.
> - **Newest parity measurement (1560th filing, 2026-11-13; `700.18` and `700.23`).** `tools/print-parity-report.py`, default flags, 0.148.0 build, the licensed print test file: all 6 pages take the vector route, 0 unrecorded patches; pages 2-6 meet the close condition; page 1 NOT MET on 2 `shading` vector-gap patches (the type-7 mesh). So the only `700.23` remainder with a measured instance is mesh banding for type 4-7 shadings; `700.18` closes when page 1 does.

> **`Pass 700.24`: SHIPPED as an opt-in option (1542nd filing), `a0205bb0`; see its *Shipped* entry.** Open items (the `print` route not wired; parity worse at 150 dpi, possibly a measurement artefact) are recorded there.

> **Remaining order (1542nd filing; `700.24` shipped opt-in):** `700.23` next, then the `700.22` gradient-mask remainder (waits for a fixture). Next release deploys to OneDrive `pdfcer2`.

> **`Pass 706.0` (`X076`): SHIPPED 2026-11-11 (1533rd filing), `06516ff6`; see its *Shipped* entry.**

> **1427th filing: `v0.129.0` PUBLISHED (see *Shipped*); the next release writes OneDrive `pdfcer2`. Four `pdfcer-gui` 3D requests filed (operator asks `O392`/`O393`, 2026-11-05, engine pin `56ee4f85`): `Pass 667.0` and `668.0` IN FLIGHT, `669.0` and `670.0` queued behind them (same GPU files). Numbers by grep of the repo (`Pass 667`-`670`: zero hits), not `tools/check-ledger-numbers.py` (no shell); last used was `666.0`.**

> **1428th filing: `Pass 667.0` (`G269`, `c023645c`) and `Pass 668.0` (`G270`, `c60a6613`) are SHIPPED (see *Shipped*); `Pass 669.0` (`G271`) and `670.0` (`G272`) are now IN FLIGHT; `Pass 671.0` (`X043`) filed IN FLIGHT below. `671` had zero hits across `ROADMAP.md`/`FEATURES.md`/`SESSION_LOG.md` by grep (no shell; not run through `tools/check-ledger-numbers.py`).**

> **1429th filing: `Pass 671.0` (`X043`, `c478faef`) and `Pass 672.0` (`G268` GPU follow-up, `5513fe01`) are SHIPPED (see *Shipped*); their FEATURES rows moved to *Implemented*. Still in flight: `Pass 669.0` (`G271`), `670.0` (`G272`). `672` had zero hits across the three docs by grep (no shell; not run through `tools/check-ledger-numbers.py`).**

> **1430th filing: `Pass 669.0` (`G271`, `11b64a94`) and `Pass 670.0` (`G272`, `1221e5a1`) are SHIPPED (see *Shipped*), unreleased; they ship in `v0.130.0` with `667.0`, `668.0`, `671.0`, `672.0`. Their FEATURES rows are in *Implemented*. Residue `Pass 669.1` (tiled per-tile light lists) is in *Backlog*. No open Pass at the head. `669.1` had zero hits across `docs/` by grep (no shell; not run through `tools/check-ledger-numbers.py`).**

> **1431st filing: `v0.130.0` is PUBLISHED (see *Shipped*), carrying `Pass 667.0`-`672.0`; OneDrive `pdfcer2`, so the next release writes `pdfcer1`. CI was red at the tag on `check-public-fns-documented.py` only; fixed forward by `30d93f57`, tag not moved. Open follow-ups: `Pass 669.1` (tiled per-tile light lists; GPU pixel agreement for the cull unmeasured) and real-hardware checks of the GPU lens and lamps. No open request addressed to pdfcer.**

> **1432nd filing: three operator requests from the PdfCraft workspace (crates consumer, decision 215) filed from `FeatureRequests/pdfce_FeatureRequests/open/`. `673`, `674`, `675` had zero hits across `docs/` by grep (no shell; not run through `tools/check-ledger-numbers.py`); last used `672.0`, `669.1`. Order: `673.0` and `675.0` are IN FLIGHT with workers; `674.0` is queued after both because it moves the files they touch.**
>
> **1435th filing: `Pass 675.0` (`X047`, `6de701d9` + `b745aaed`) is SHIPPED (see *Shipped*), unreleased; `publish = false` on `pdfcer-3d-nav` stays until `Pass 675.1`.**
>
> **1436th filing: `Pass 674.0` (`X046`, `dfda998c` + `e8bb651d`) is SHIPPED (see *Shipped*), unreleased. Its Next up block is removed.** `Pass 675.1` publish PREP landed in `bafb8667` (see *Shipped*); the `cargo publish` itself is still open and is done at `v0.131.0`.
>
> **Not ours, recorded for traceability:** `X045` (viewer orbit fit and resource containment) and `X048` (viewer onto the shared crate; `model3d.rs` split; `options.rs` clamp panic) are addressed to `pdfcer-gui`. `X048` depends on `675.0`.
>
> **1437th filing: `v0.131.0` is PUBLISHED (see *Shipped*), carrying `Pass 673.0`, `674.0`, `675.0` and the `675.1` publish; OneDrive `pdfcer1`, so the next release writes `pdfcer2`. `Pass 675.1` is COMPLETE (seven crates on crates.io at 0.131.0). `X049` is addressed to `pdfcer-gui` (not ours). `Pass 676.0` (`X050`) opened below, IN PROGRESS.**
>
> **1438th filing: `Pass 676.0` (`X050`, `9b668449`) is SHIPPED (see *Shipped*), unreleased; it rides `v0.132.0`, which writes OneDrive `pdfcer2` and is a separate filing. Its Next up block is removed. No open Pass at the head. `X049` is addressed to `pdfcer-gui` (not ours).**
>
> **1440th filing: two new Passes, both targeting `v0.133.0` (the release after `v0.132.0`, which is tagged on `02c33826` and still being published; its PUBLISHED filing is separate). `677`, `678` had zero hits across `docs/` by grep (no shell; not run through `tools/check-ledger-numbers.py`); last used `676.0`.**
>
> **1441st filing: `Pass 677.0` (`X051`-`X053`, `3db3e31c`) is SHIPPED (see *Shipped*), unreleased; it ships in `v0.133.0` with `Pass 678.0`. Its Next up block is removed.**
>
> **1442nd filing: `Pass 678.0` (360-degree photo-sphere render, `209b61e5`) is SHIPPED (see *Shipped*), unreleased; it ships in `v0.133.0` with `677.0`. Its Next up block is removed. No open Pass at the head.**
>
> **1443rd filing: `v0.132.0` is PUBLISHED (see *Shipped*; OneDrive `pdfcer2`; CI red at the tag from a `check-commits-filed` process slip, code unaffected). 1444th filing: `v0.133.0` release commit `50d0135f` is tagged and pushed, IN PROGRESS (CI on the tag, packaging, GitHub release, OneDrive, crates.io pending); its PUBLISHED filing is next. No open Pass at the head. 1445th filing: `v0.133.0` is PUBLISHED (see *Shipped*; OneDrive `pdfcer1`, CI green at the tag, all crates at 0.133.0). No open Pass at the head.**
>
> **1446th filing: `Pass 679.0`-`683.0` (`X055`-`X059`) are SHIPPED (see *Shipped*), unreleased, filed directly as Shipped; they ride `v0.134.0` (not yet released). No open Pass at the head.**
>
> **1448th filing: `v0.134.0` release commit `fc3f7e1d` is IN PROGRESS (CI, packaging, GitHub release, OneDrive, crates.io pending); its PUBLISHED filing is next. No open Pass at the head.**
>
> **1449th filing: `v0.134.0` was never published (tag pushed at `fc3f7e1d` before CI finished; superseded). `v0.134.1` release commit `c2dca228` is IN PROGRESS, to be tagged only after CI is green; not pushed as of filing. No open Pass at the head.**

> **1450th filing: `v0.134.1` PUBLISHED (tag `c2dca228`; CI green on all 12 jobs at `6c848ffc`; GitHub release, crates.io, OneDrive `pdfcer2`). Next release writes `pdfcer1`. No open Pass at the head.**

> **1451st filing: `Pass 684.0` (`G273`, `6b5c87a6`), `685.0` (`149581d8`, `0980c3b2`), `686.0` (`G274`, `8ccfeb04`) and `687.0` (`G275`, `4b2b1e54`) are SHIPPED (see *Shipped*), on local `main`, unreleased; the next release carries them. Filed directly as Shipped, never opened here. `684`-`687` had zero hits across `docs/*.md` by grep (no shell; not run through `tools/check-ledger-numbers.py`). Open follow-up: a layer's `/Print` usage on the print route is being looked at next and is NOT done. No open Pass at the head.**

> **1453rd filing: `v0.135.0` release commit `aedc7507` is IN PROGRESS (tag, assets and publication follow in the PUBLISHED filing). Carries `Pass 684.0`-`688.0`. OneDrive slot `pdfcer1`. No open Pass at the head; next Pass 689.0.**

> **1454th filing: `v0.135.0` was still IN PROGRESS (now closed, see 1455th); CI audit failure (`check-bypass-paths.sh` on `print_ready.rs`) fixed by a comment-only `bypass-exempt:` marker; tag not pushed, version unchanged. No behaviour change; FEATURES unchanged.**

> **1455th filing: `v0.135.0` PUBLISHED (tag on `2ee0a6bd`; CI run 42319929898 green; GitHub release 8 assets, crates.io, OneDrive `pdfcer1`). Next release writes `pdfcer2`. No open Pass at the head; next Pass 689.0.**

> **1456th filing: `Pass 689.0` (`X060`, `a14f3032`) and `689.1` (`692fbc93`) are SHIPPED (see *Shipped*), unpushed, riding `v0.136.0`. `Pass 690.0` (`X061` part 1) is IN PROGRESS; `690.1` (`X061` part 2) is BLOCKED. Next Pass 691.0. `Pass 69x.` had hits only in this filing's own text by grep of the three docs (no shell; not run through `tools/check-ledger-numbers.py`).**
>
> **1457th filing: `Pass 690.0` (`X061` part 1, `fa2ffccf`) is SHIPPED (see *Shipped*), unpushed, riding `v0.136.0`. `Pass 690.1` stays BLOCKED, re-verified on crates.io 2026-11-07. Next Pass 691.0.** Requests filed: icccer `D:\Dev\FeatureRequests\icccer_FeatureRequests\open\request_publish_icccer_0_4_for_pdfcer_crates.md`; OCRcer `D:\Dev\FeatureRequests\OCRcer_FeatureRequests\request_publish_ocrcer_core_for_pdfcer_crates.md`. `zune-jpeg` waits for stable 0.5.16.
>
> **`Pass 690.1` is SHIPPED (1463rd filing; see *Shipped*). It is no longer open; the sub-items below are the dated working notes of the 1460th to 1462nd filings, left in place and superseded by the Shipped entry (the "NOT shipped; stays in Next up" status in the 1462nd bullet is history). Delete this block at the next Next up trim.**
> 1. **DONE (`30aacc52`):** `pdfcer-render` now takes `icccer-color`, `icccer-profile`, `icccer-cmm` as `"=0.4.2"` from crates.io (was git rev `7002353e`, icccer v0.4.1; 0.4.2 is `45efa424`, tag v0.4.2, published 2026-11-07, src matches `7002353e`; exact pin keeps colour output reproducible).
> 2. **DONE (`719d2127`, 1461st; was the last blocker):** `pdfcer-image-codec`, `pdfcer-3d` and `pdfcer-render` (dev) take stable `zune-jpeg 0.5.15` from crates.io. 0.5.15 mis-decodes a subsampled baseline JPEG written one scan per component (what `jpeg-encoder` writes with optimized Huffman tables on); the workaround is the new workspace crate `pdfcer-jpeg-remux` 0.136.0 (MIT, only runtime dep `thiserror`, `publish = true`): `pub fn interleave(data: &[u8], max_blocks: usize) -> Result<Option<Vec<u8>>, RemuxError>`, `RemuxError { Malformed(&'static str), TooLarge { needed, ceiling } }`. It decodes each non-interleaved sequential scan to quantized coefficients and re-encodes ONE interleaved scan (T.81 A.2.3, Annex K.3 to K.6 tables, checked against spec RAG `filters/filter__dct_huffman_scans.md` §9); lossless, coefficients and DQT untouched; `Ok(None)` when no rewrite is needed (already interleaved, one component, uniform sampling, progressive or other SOF, sum of H x V above 10). Callers: `pdfcer-image-codec` `dct.rs` and `pdfcer-3d` `texture.rs`, remux before zune-jpeg, original bytes on `None` or error. `zune-core 0.5.3` left the graph. Decisions 197, 198 and 217 amended (superseded, originals kept). `dct.rs` marker pre-sniff moved to `dct/sniff.rs` (file limit; baseline entry renamed, not new debt). Gate fix: `tools/check-ci-crate-lists.py` now takes the transitive closure of `pdfcer-core`'s path dependencies (a crate reached only through another, remux via image-codec, was previously not required in the CI lists; verified by sabotage: removing remux from one `ci.yml` list fails it); `ci.yml` (6 lists and the `cargo package` step) and `check-ci-parity.py` name the new crate. New fuzz target `fuzz/fuzz_targets/jpeg_remux.rs` (never panics; output idempotent): 1,485,751 runs in 61 s = about 41 µs each, 0 crashes. Fuzz and 12 `tools/*` lockfiles refreshed.
> - **Remaining:** the release that publishes the rest, in order `pdfcer-jpeg-remux`, then `pdfcer-image-codec`, `pdfcer-render` and the others. `Pass 690.1` is NOT complete; stays in Next up.
> - **Gates on `719d2127` (engineer-reported, nothing checked from here):** `pdfcer-jpeg-remux` 11 tests (lossless round-trip 4:2:0 at 64x48, 37x23, 17x9, 1x1; 4:2:2 at 45x30; hand-built restart-interval stream; no-rewrite streams; block ceiling; damaged input); image-codec 110; `pdfcer-3d --features textures` 478+5+31; core `pipeline_jpeg` 11; render `export_image` 7. clippy `-D warnings`, fmt, code-structure, ci-crate-lists, ci-parity, `check-lean-render-graph` clean; `cargo tree -p pdfcer-core` / `-p pdfcer-render` no GUI or network crates; `cargo package -p pdfcer-jpeg-remux` verifies; `THIRD_PARTY_LICENSES.md` regenerated; no new third-party dependency, `PRIOR_ART.md` unchanged. Lesson updated: `C:\personal_rag\pdf\lesson_20261022_zune_jpeg_0515_misdecodes_subsampled_one_scan_per_component_jpeg_that_jpeg_encoder_optimize_writes.md` ("Superseded: remux").
> 3. **DONE (`30aacc52`):** `ocrcer-core` re-vendored at OCRcer `b3ac67c4` (0.2.0, published 2026-11-07, tag v0.2.0); `pdfcer-core`'s path dependency carries `version = "=0.2.0"`, so a packaged `pdfcer-core` resolves it from crates.io.
> - ~~Also part of 690.1: a lean `THIRD_PARTY_LICENSES` generated from the `--no-default-features` graph, at publish time.~~ **WILL NOT BE BUILT (1462nd filing):** the lean graph is a subset of the full one and the full `THIRD_PARTY_LICENSES.md` already covers it (reasoning given in the `X061` reply in the FeatureRequests channel).
> - **1462nd filing, status now: VERSIONED, RELEASED as `v0.137.0` (tag to follow the push), `cargo publish` of the 14 crates in dependency order to follow the tag. `Pass 690.1` is NOT shipped; stays in Next up.** (Engineer-reported; no shell here, nothing checked from here.)
>   - `beb08e2b`: no code change. `pdfcer-image-codec`, `-fonts`, `-function`, `-text`, `-pkix`, `-color` move from relative path to versioned workspace entries in the root `Cargo.toml`; `-core` and `-render` entries gain a version; image-codec, fonts, function, text, core, render switch `publish.workspace` to `publish = true`. Reason: `cargo package` refuses a path dependency with no version.
>   - `d3c44948`: CI audits were red on the push of `719d2127` and `96f1d446`: `check-engine-lint-policy.py` (`pdfcer-jpeg-remux` lacked the engine `#![deny(unwrap_used, expect_used, panic, indexing_slicing, unreachable, todo, unimplemented)]` block) and `check-public-fns-documented.py` (five undocumented helpers). Fix: the deny block, every production index or slice made checked access, slice patterns or zips, helpers documented. Behaviour unchanged: remux 11 tests, image-codec 110, `jpeg_remux` fuzz 746,080 runs in 61 s (about 82 µs each), 0 crashes.
>   - `47aa7403` `v0.137.0`: workspace and every `pdfcer-*` workspace dependency 0.136.0 to 0.137.0; `crypto-bigint` 0.7.5 (yanked on crates.io; via rsa, crypto-primes) to 0.7.10; `ctutils` to 0.4.8; `THIRD_PARTY_LICENSES.md` regenerated. Why 0.137.0: `pdfcer-3d` 0.136.0 on crates.io pins `zune-jpeg >=0.5.16-rc3`, which conflicts with 0.5.15, so the rest cannot publish at 0.136.0.
>   - Verification (engineer-reported): `cargo package --allow-dirty` across all 14 crates (model, color, pkix, vec3, json, jpeg-remux, 3d, 3d-nav, image-codec, fonts, function, text, core, render) packaged and VERIFIED at 0.137.0; core 17.2 MiB raw, 4.7 MiB compressed. Every audit from `check-ci-parity.py --list` passes; clippy (all-features, and cli no-default-features), fmt, rustdoc link-deny, wasm32 check, fuzz check clean. Scoped tests `--all-features --no-fail-fast` pass for jpeg-remux, image-codec, 3d, fonts, function, text, core, render. `cargo tree` for core and render: no GUI or network crates.
> - Gates on `30aacc52` (engineer-reported): `pdfcer-render` 31+540+613 passed; `pdfcer-core --features ocrcer` ocr-filtered 159+69 passed; clippy `-D warnings` and fmt clean; `check-ocrcer-vendored` OK; `check-lean-render-graph` OK (67 crates); `cargo tree -p pdfcer-core` / `-p pdfcer-render` clean (no GUI or network crates). `THIRD_PARTY_LICENSES.md` regenerated, licence terms unchanged (all MIT).
>
> **1458th filing: `v0.136.0` release IN PROGRESS, NOT tagged.** Release commit `c745c2e0` (0.135.0 to 0.136.0) carries `Pass 689.0`, `689.1`, `690.0`. CI run 42436774652 on it failed the Linux clippy job (dead_code); fixed forward by `30feb478` (see *Shipped*). Remaining: push, CI green, tag, fresh-folder smoke, GitHub release, OneDrive `pdfcer2`, `verify-release.py`, notice to `pdfcer-gui`. Its PUBLISHED filing is next. Next Pass 691.0.
>
> **1459th filing: `v0.136.0` PUBLISHED** (supersedes the 1458th IN PROGRESS banner above and the "not yet tagged" wording in the `689.0`, `689.1`, `690.0` and `30feb478` Shipped entries). Engineer-reported; no shell here, git and remote state not checked from here. Annotated tag `v0.136.0` on `0ac810f812881d8e46659580237c1c337568ad69` (the 1458th filing commit, which files `c745c2e0` and `30feb478`); CI run 42439486976 green on the tagged commit (the earlier red run 42436774652 was fixed by `30feb478` before tagging; no dead tag). GitHub release: 8 assets (`pdfcer-v0.136.0-windows-x64.zip` 28,849,801 bytes, `ocr-addon-ocrcer.zip`, `ocr-addon-ocrs.zip`, `ocr-addon-tesseract.zip`, each with `.sha256`). OneDrive: written to `pdfcer2`; `pdfcer1` keeps 0.135.0; the next release writes `pdfcer1`. crates.io: `pdfcer-color`, `-model`, `-pkix`, `-vec3`, `-json`, `-3d`, `-3d-nav` at 0.136.0 (publish in progress as filed; recorded as published per the engineer). Carries `Pass 689.0`, `689.1`, `690.0`. `Pass 690.1` stays BLOCKED (icccer 0.4 publish, `zune-jpeg` stable 0.5.16, `ocrcer-core` publish; requests filed in the icccer and OCRcer channels). `pdfcer-gui` notified: `open/notice_2026-11-07_v0.136.0_released.md` plus INDEX row. Lesson: `C:\personal_rag\pdf\lesson_20261107_a_cms_rsassa_pss_salt_length_is_attacker_controlled_bound_it_with_checked_add.md` (pdf and master indexes). FEATURES: unchanged. No open Pass at the head; next Pass 691.0.

> **1433rd filing: `Pass 675.1` (QUEUED after `675.0`) - publish `pdfcer-json`, `pdfcer-3d`, `pdfcer-3d-nav` to crates.io at the next release** (decision 217; Ken, 2026-11-06: "Yes publish them"). `675.1` had zero hits across `docs/` by grep (no shell; not run through `tools/check-ledger-numbers.py`).
> - the three join `pdfcer-color`, `-model`, `-pkix` (`Pass 637.0`); `pdfcer-json` is included because `pdfcer-3d` depends on it;
> - `publish = false` removed from `pdfcer-3d-nav` (`675.0` has landed, 1435th filing);
> - **blocker, resolved in the same release:** `pdfcer-3d`'s `zune-jpeg` is a git dependency (rev `c1c7f497`, the 0.5.16-rc3 cut) and cannot be packaged. Give it a registry requirement `>=0.5.16-rc3, <0.6` beside the git source: the workspace build keeps the git rev; the published crate resolves crates.io's 0.5.16-rc3, or stable 0.5.16 once it ships;
> - **cost, disclosed:** a consumer that also pulls `image`/`tiff` (`zune-jpeg ^0.5` resolving to 0.5.15) cannot resolve both while 0.5.16 is unreleased. `^0.5` was rejected because it would ship 0.5.15's one-scan-per-component JPEG decode bug to published consumers;
> - verify with `cargo package` / `cargo publish --dry-run` per crate, and `cargo tree -p pdfcer-3d-nav` for GUI-core separation.
> - **1437th filing: COMPLETE. The publish happened at `v0.131.0` (see *Shipped*, `ec81929c`); nothing remains.** *(1436th filing, history: prep done in `bafb8667`; REMAINING was the real `cargo publish` at `v0.131.0`, in order `pdfcer-vec3`, `pdfcer-json`, `pdfcer-3d`, `pdfcer-3d-nav`.)* The list is four crates, not three: `pdfcer-vec3` joined (decision 217 amendment). `publish = false` is already removed.

> **Head (1421st filing): no open Pass at the head. `Pass 660.0` (`G266`, `d77620b6`), `661.0` (`X039`), `662.0` (`f8da53ad`) and `663.0` (`X040`, `7760a3bf`) are SHIPPED (see *Shipped*). `v0.128.0` is BEING CUT (bump `7d02540a`), carrying `X039`, `662.0`, `G266` and `X040`; not yet tagged or published as far as this filing knows; the release filing comes later. Release slot: OneDrive `pdfcer2` per the earlier banner (not re-verified here).** The older banners that follow are history.

> **Next up head (rewritten 1355th filing; `Pass 647.3e` `53f4e938` and `Pass 647.2c` `ead2642a` SHIPPED and released in `v0.111.0`, published): `Pass 648.6` (`G245` part 2, /MA measurements, spec-RAG check first).** `Pass 647.3f` (dataRef-bound and subform-set instances, residue of `647.3e`) and `Pass 647.4` stay in the Backlog, not yet ordered. Release slot: next release writes `pdfcer1` (`pdfcer2` holds 0.111.0, `pdfcer1` holds 0.110.0 as previous). Dynamic XFA arc (decision 204) is operator-paced. Next-free Pass, decision and R numbers: not re-derived here (no shell); run `tools/check-ledger-numbers.py` before minting. The dated parenthetical notes below this banner are history, newest first, and were not rewritten.

> **Head amended 1357th filing: `Pass 647.4b` (`X027`) SHIPPED `96af5ff3`, see *Shipped*; the head is `Pass 648.6` again, after the release `v0.112.0` (slot `pdfcer1`), which is a separate filing.** *(Amended 1359th filing: `v0.112.0` PUBLISHED, see *Shipped*; the head is `Pass 648.6`, next release writes `pdfcer2`.)* `647.3f` and `647.4` (image natural sizing) stay in the Backlog. *(The 1356th-filing note that put `647.4b` ahead of `648.6` is history.)* **Amended 1360th filing: `Pass 648.6` SHIPPED `01c5f515` (unreleased), see *Shipped*; `G245` is now complete. Next up has no head: `647.3f`, `647.4` and `Pass 648.7` (residue) are Backlog, unordered.** **Amended 1361st-1365th filings: `Pass 653.0`-`653.4` (`G244`, `G243`, `G249`, `G250`, `G251`) SHIPPED, unreleased, see *Shipped*. Still no head; the next step is a release (version after `0.112.0`, slot `pdfcer2`), asked for by `pdfcer-gui` once `G249`-`G251` shipped.** **Amended 1367th filing: `v0.113.0` PUBLISHED. Amended 1368th filing: `Pass 654.0`, `654.1` (`78f16dc2`, `G252`, `G253` CPU half) and `Pass 655.0` (`2a10522f`, `G254`) SHIPPED, unreleased, see *Shipped*. The head is now `Pass 654.2` (below), behind the GUI-request rule. Next release writes OneDrive `pdfcer1` (`pdfcer2` holds 0.113.0).**

> **(1394th filing, amended 1395th: `Pass 658.4`-`658.6` (the three parallel workers from the 3D shading and shadow gap audit) are all SHIPPED, local `main`, unpushed, unreleased, see *Shipped*; their entries are deleted below. `v0.119.0` PUBLISHED; `658.2`-`658.6` ride `v0.120.0`, which writes OneDrive `pdfcer1` and is a separate filing.) Amended 1396th: `v0.120.0` is PREPARED (bump `f0599138`), NOT tagged or published, see *Shipped*. Amended 1398th: `v0.120.0` is PUBLISHED (tag `a4d9b0cf`); `Pass 658.7` (`ef0f64e8`) is NOT in it and rides the next release (OneDrive `pdfcer2`).**

> (1380th filing: `Pass 647.4` rich-text cut `7450b595` and `Pass 657.2` + `657.3` `a64bf4e0` SHIPPED, local `main`, unpushed, unreleased, see *Shipped*; `647.4` stays below, not complete; the `657.2` Backlog entry was deleted. Still no head. Next free `Pass 647.9`, `657.4` by grep of `docs/`, not `tools/check-ledger-numbers.py`.)

> (1379th filing: `v0.117.0` PUBLISHED, see *Shipped*; the next release writes OneDrive `pdfcer1`. Still no head. CI fix-forward `7d0ef09d` is on `main`, unreleased.)

> (1378th filing: `v0.117.0` release PREP (bump `5d95f12d`), see *Shipped*; not yet tagged. Still no head. This release writes OneDrive `pdfcer2` (`pdfcer1` keeps 0.116.0). Next free numbers unchanged from the 1377th note.)

> (1377th filing: `Pass 657.0` + `657.1` (`G257`, `G258`) SHIPPED `97db158e` and `Pass 647.8` (XFA tiled-subform split) SHIPPED `0486e1ba`, both unreleased, see *Shipped*; their Next-up entries were deleted. Still no head. `Pass 657.2` stays in the Backlog. Next release is `v0.117.0` (separate filing). Next free `Pass 647.9`, `657.3`: from grep of `docs/`, not `tools/check-ledger-numbers.py`.)

> (1375th filing: `Pass 654.3` (`G256`, log depth in the GPU reference shader) SHIPPED `b3c1bb4e` and `v0.116.0` release PREP (bump `cb80886d`), see *Shipped*; `v0.116.0` not yet tagged. Still no head. This release writes OneDrive `pdfcer1`. Next free `Pass 656.1` / `657.0` (not run through `tools/check-ledger-numbers.py`).)

> (1374th filing: `v0.115.0` PUBLISHED (tag `89f3ee58`), see *Shipped*; CI was red at the tag on the `--no-default-features` step, fixed forward by `986a7d2f` (unreleased). Still no head. Next release writes OneDrive `pdfcer1` (`pdfcer2` holds 0.115.0, `pdfcer1` holds 0.114.0). crates.io publish and GUI notification pending at filing time.)

> (1373rd filing: `v0.115.0` release PREP (bump `a38114a3`), see *Shipped*; carries `656.0`, `654.2` and `9a929245`. Still no head. Release in progress; this release writes OneDrive `pdfcer2`, so the one after writes `pdfcer1` (`pdfcer1` holds 0.114.0).)

> (1372nd filing: `Pass 654.2` (`G253` GPU half) SHIPPED, unreleased since `v0.114.0`, see *Shipped*; it was the head, so Next up has no head again. The `G253` round is complete in the engine; the GUI half is owed to `pdfcer-gui`. Next free `Pass 656.1` / `657.0` by grep of `docs/` (not run through `tools/check-ledger-numbers.py`). Next release writes OneDrive `pdfcer2`.)

> (1371st filing: `Pass 656.0` (`G255`, owned `PreparedModel`) SHIPPED `62c4946a` and the `check-tests-harnessed.py` fix `9a929245`, both unreleased since `v0.114.0`, see *Shipped*. The 1370th note's CI-red account is extended: the tag carried a second red audit, masked by the first. The head is still `Pass 654.2`. Next free `Pass 656.1` / `657.0` (not re-derived here; run `tools/check-ledger-numbers.py`). Next release writes OneDrive `pdfcer2`.)

> (1370th filing: `v0.114.0` PUBLISHED, see *Shipped*; the head is `Pass 654.2` (now placed lower in this section, after these notes, so the register-size audit does not measure these notes as part of it). Next release writes OneDrive `pdfcer2` (`pdfcer1` holds 0.114.0, `pdfcer2` holds 0.113.0).)

(1271st filing: `Pass 646.25` (`G237`, `XfaFormKind`) SHIPPED on `5f401310`; decision 204 reopens dynamic XFA; arc `647.0`-`647.7` filed below. All Passes below are NOT STARTED. Spec source (extracted by `pdfcer-spec-librarian`): `D:\Dev\Rag-Specialized\PDF_Spec\adobe_ext\adobe_ext__xfa_{xdp_packaging,static_vs_dynamic_rendering,template_layout_dom,layout_algorithm,data_binding_normal}.md`; its gap IDs G-X/S/T/L/B are the arc's default-decisions list. Spec slice still owed: SOM expressions, then table/row layout. Arc-wide acceptance: (1) opening never rewrites structure (§5); (2) layout inferred at render time is rule-4 disclosed; (3) content a dynamic form drops on overflow is disclosed, which the spec only warns about; (4) no external XFA code is relied on.)

(1270th filing: `Pass 646.24` (FreeText `/C` persisted as `Settings::free_text_c`) SHIPPED on `0403197c`, see *Shipped*. Nothing minted; next free `Pass 646.25`, decision `204`, `R263`; next filing 1271st. Unreleased since `v0.102.0`: `646.24`.)

(1269th filing: `v0.102.0` PUBLISHED, tag on `47140cdb`, crates 0.102.0, see *Shipped*. Nothing minted; next free `Pass 646.24`, decision `204`, `R263`; next filing 1270th. Next release slot `pdfcer2`.)

(1268th filing: `v0.102.0` release prep, bump `7d027d7d`, NOT yet published, see *Shipped*. Nothing minted; next free `Pass 646.24`, decision `204`, `R263`; next filing 1269th. Release slot `pdfcer1`.)

(1266th filing: `Pass 646.23` (`G236` part E, bake appearances) SHIPPED on `757a9385`, see *Shipped*. Nothing minted. Unreleased since `v0.101.0`: `646.19`, `646.20`, `646.21`, `646.22`, `646.23`. Out of scope for the whole family: Caret, Popup, Link, Widget.)

(1265th filing: `Pass 646.22` (`G236` part C, FreeText) SHIPPED on `1fcc480d`, see *Shipped*. Nothing minted. Unreleased since `v0.101.0`: `646.19`, `646.20`, `646.21`, `646.22`. Earlier: `646.20`/`646.21` shipped together on `762c4d85`, 1264th.)

(1263rd filing: `Pass 646.19` (`G235`) SHIPPED on `9f28d8cd`, `v0.101.0` PUBLISHED, `Pass 646.20`-`646.23` (`G236`) scoped, decision `203` minted; see *Shipped* and ARCHITECTURE section 12. Next free `Pass 646.24`, decision `204`, `R263`; next filing 1264th. Unreleased since `v0.101.0`: `646.19`. Release slot `pdfcer1`.)

(1262nd filing: `v0.101.0` release prep, bump `977036f5`, NOT yet published, see *Shipped*. Nothing minted; next free `Pass 646.19`, decision `203`, `R263`; next filing 1263rd. Release slot `pdfcer2`.)

(1261st filing: `Pass 646.18` (`G234`, editable-text OCR output) SHIPPED on `1efce31b`, see *Shipped*. Nothing minted; next free `Pass 646.19`, decision `203`, `R263`; next filing 1262nd. Unreleased since `v0.100.0`.)

(1260th filing: `v0.100.0` PUBLISHED, see *Shipped*. Nothing minted; next free `Pass 646.18`, decision `203`, `R263`; next filing 1261st. Next release slot `pdfcer2`.)

(1252nd filing: `Pass 646.10` (`X005`) SHIPPED, see *Shipped*. Nothing minted. Unreleased since `v0.99.0`; the new `pdfcer-color` pub items reach crates.io with the next release's publish.)

(1251st filing: `Pass 637.0` (`X001`) SHIPPED, `pdfcer-color`/`-model`/`-pkix` 0.99.0 live on crates.io, settings commit `19df5115`, see *Shipped*. `Pass 646.10` (`X005`, RGB into a CMYK blending space) scoped; decision `202` minted. Next free `Pass 646.11`, decision `203`, `R263`; next filing 1252nd. Unreleased since `v0.99.0`; crates.io lags the tag by nothing (published at 0.99.0).)

(1250th filing: `Pass 646.9` (`X004`) SHIPPED on `da4331cd`, see *Shipped*; its Next up item is removed. Nothing minted; next free `Pass 646.10`, decision `202`, `R263`; next filing 1251st. Unreleased since `v0.99.0`.)

(1249th filing: `Pass 646.9` (`X004`, `q`/`Q` inside a text object restore Tm/Tlm; withdraws `X002` item 1) scoped. Decision `201` minted; next free `Pass 646.10`, decision `202`, `R263`; next filing 1250th.)

(1248th filing: `v0.99.0` PUBLISHED on `14cc5ee6`, see *Shipped*. Nothing minted; next free `Pass 646.9`, decision `201`, `R263`; next filing 1249th. Next release writes OneDrive slot `pdfcer1`. Nothing unreleased. crates.io publish of pdfcer-color/-model/-pkix PENDING on the operator.)

(1247th filing: `v0.99.0` release prep, bump `573ae886`, NOT yet published, see *Shipped*. Nothing minted; next free `Pass 646.9`, decision `201`, `R263`; next filing 1248th. Next release slot `pdfcer2`.)

(1245th filing: follow-up fix `2d1329d5` to `Pass 646.6` filed on its *Shipped* row; `Pass 646.8` (`G230`, render AP-less form widgets) scoped, IN PROGRESS, below. Nothing minted; next free `Pass 646.9`, decision `201`, `R263`; next filing 1246th.)

(1241st filing: `Pass 646.3` (form stray `Q` isolation; search-redact neighbour over-redaction fix; requests X003, X002) scoped and SHIPPED on `5bdc277d`, see *Shipped*. Nothing minted; next free `Pass 646.4`, decision `201`, `R263`; next filing 1242nd. Unreleased since `v0.98.0`.)

(1240th filing: `Pass 646.2` (redaction overlay trimmed to the page) scoped and SHIPPED on `a4bff89a`, see *Shipped*. Nothing minted; next free `Pass 646.3`, decision `201`, `R263`; next filing 1241st. Unreleased since `v0.98.0`.)

(1239th filing: `v0.98.0` PUBLISHED on `2f4badbb`, see *Shipped*. Nothing minted; next free `Pass 646.2`, decision `201`, `R263`; next filing 1240th. Next release writes OneDrive slot `pdfcer2`. Nothing unreleased. Work paused at the operator's request.)

(1238th filing: `v0.98.0` release prep, bump `0a971091`, NOT yet published, see *Shipped*. Nothing minted; next free `Pass 646.2`, decision `201`, `R263`; next filing 1239th.)

(1237th filing: `Pass 646.1` (`G228`, edit across a size change) SHIPPED on `c50d7775`, see *Shipped*; its Next up item is removed. Nothing minted; next free `Pass 646.2`, decision `201`, `R263`; next filing 1238th.)

(1236th filing: `Pass 646.0` (batch restyle, `G227`) SHIPPED on `fec8ae66`, see *Shipped*; `Pass 646.1` (`G228`) stays below, not started. Nothing minted; next free `Pass 646.2`, decision `201`, `R263`; next filing 1237th.)

(1235th filing: follow-up fix `d5e318d3` (CI red after the `645.x` compare passes) filed in *Shipped*; `Pass 646.0` (`G227`) and `Pass 646.1` (`G228`) filed in Next up below, nothing shipped. No decision or R minted; next free `Pass 646.2`, decision `201`, `R263`; next filing 1236th.)

(1234th filing: `Pass 645.2` (visual comparison and page matching) SHIPPED on `6ee68bab`, see *Shipped*; the `645.x` document-comparison family is now fully shipped. Decision `200` minted; next free `Pass 646.0`, decision `201`, `R263`; next filing 1235th.)

(1233rd filing: `Pass 645.1` (annotated comparison result) SHIPPED on `fcf02195`, see *Shipped*. Decision `199` minted; next free `Pass 646.0`, decision `200`, `R263`; next filing 1234th.)

(1232nd filing: `Pass 645.0` (text compare, core + CLI) SHIPPED on `cdff47b8`, see *Shipped*; `645.1` and `645.2` stay below. Nothing minted; next free `Pass 646.0`, decision `199`, `R263`; next filing 1233rd.)

(1231st filing: `Pass 645.0`, `645.1`, `645.2` (document comparison, Acrobat "Compare Files") filed in Next up below; nothing shipped. No decision or R minted; next free `Pass 646.0`, decision `199`, `R263`; next filing 1232nd.)

(1230th filing: `v0.97.0` PUBLISHED on `6157f1f1`, see *Shipped*. Nothing minted; next free `Pass 645.0`, decision `199`, `R263`; next filing 1231st. Next release writes OneDrive slot `pdfcer1`.)

(1229th filing: `v0.97.0` release prep, bump `ac13e585`, NOT yet published, see *Shipped*. Nothing minted; next free `Pass 645.0`, decision `199`, `R263`; next filing 1230th.)

(1228th filing: `Pass 644.0` (`G226`) scoped and COMPLETE in one filing (`736eafe2`), see *Shipped*. Nothing minted; next free `Pass 645.0`, decision `199`, `R263`; next filing 1229th. Unreleased since `v0.96.0`; next release writes slot `pdfcer2`.)

(1227th filing: `v0.96.0` PUBLISHED on `3a60a0b6`, see *Shipped*. Nothing minted; next free `Pass 644.0`, decision `199`, `R263`; next filing 1228th. Next release writes OneDrive slot `pdfcer2`.)

(1226th filing: `v0.96.0` release prep, bump `1a5f552e`, NOT yet published, see *Shipped*. Nothing minted; next free `Pass 644.0`, decision `199`, `R263`; next filing 1227th.)

(1225th filing: `Pass 643.0` scoped and COMPLETE in one filing (`b0a88c41`, unpushed at filing), see *Shipped*. Nothing minted; next free `Pass 644.0`, decision `199`, `R263`; next filing 1226th.)

(1224th filing: `Pass 642.0` scoped and COMPLETE in one filing (`fcbe9606`, unreleased), see *Shipped*. Nothing minted; next free `Pass 643.0`, decision `199`, `R263`; next filing 1225th.)

(1223rd filing: `Pass 641.0` scoped and COMPLETE in one filing (`ef72139d`, unpushed at filing), see *Shipped*. Nothing minted; next free `Pass 642.0`, decision `199`, `R263`; next filing 1224th.)

(1222nd filing: `v0.95.0` PUBLISHED on `5ca5eeeb` and the `Pass 640.0` follow-up `e2bb5d67` (CI `--no-default-features` clippy fix), see *Shipped*. Nothing minted; next free `Pass 641.0`, decision `199`, `R263`; next filing 1223rd. Next release writes OneDrive slot `pdfcer1`.)

(1221st filing: v0.95.0 release prep, bump `2e26b99e`, see *Shipped*; Backlog t14 item updated with its measured cause. Nothing minted; next free `Pass 641.0`, decision `199`, `R263`; next filing 1222nd.)

(1220th filing: `Pass 640.0` COMPLETE (`32589a48`), see *Shipped*; its Next up item removed. Nothing minted; next free `Pass 641.0`, decision `199`, `R263`; next filing 1221st.)

(1219th filing: `Pass 640.0` (PaddleOCR-VL table reading stable across render resolution) filed, scoping only; nothing shipped. Nothing else minted; next free `Pass 641.0`, decision `199`, `R263`; next filing 1220th. ★ AMENDED 1220th filing: its recorded counts were wrong; correct is 6 failures in 28 runs raw at 150-300 dpi, and normalising to 150 dpi failed 4 of 15 runs, not 7 of 28. Source: the engineer's correction in the 1220th dispatch.)

(1218th filing, docs-only addendum: records `fc1d16fc` (test-helper doc comments, `Pass 639.0`) in `639.0`'s Shipped entry. Nothing minted; next free `Pass 640.0`, decision `199`, `R263`; next filing 1219th.)

(1217th filing: `Pass 639.0` COMPLETE (`736371ca`), see *Shipped*; on `main`, with `638.0` bound for `v0.95.0`. Nothing minted; next free `Pass 640.0`, decision `199`, `R263`; next filing 1218th.)

(1216th filing: `Pass 638.0` COMPLETE (`44d2fcb7`), see *Shipped*; on `main`, not in `v0.94.0`. Nothing minted; next free `Pass 639.0`, decision `199`, `R263`; next filing 1217th.)

(1215th filing: `v0.94.0` PUBLISHED, tag at `95df46a2`; see *Shipped*. Nothing minted; next free `Pass 638.0`, decision `199`, `R263`; next filing 1216th.)

(1213th filing: v0.94.0 release-prep `779b72d6` + `d6e362af`, see *Shipped*. Nothing minted; next free `Pass 637.0`, decision `199`, `R263`; next filing 1214th.)

(1212th filing: `Pass 636.0` COMPLETE `444a2c6e`, see *Shipped*; filed and completed in one filing, no Next up item. Nothing minted; next free `Pass 637.0`, decision `199`, `R263`; next filing 1213th.)

(1211th filing: `Pass 635.2` COMPLETE `202e7b13`, see *Shipped*; its Next up item removed. Nothing minted; next free `Pass 636.0`, decision `199`, `R263`; next filing 1212th.)

(1210th filing: `Pass 635.1` COMPLETE `c50a3790` + `576dadb7`, see *Shipped*; its Next up item removed. `635.2` still open. Nothing minted; next free `Pass 636.0`, decision `199`, `R263`; next filing 1211th.)

(1209th filing: `Pass 635.0` COMPLETE `f51b10bb`, see *Shipped*; `635.1`, `635.2` filed in the stub above. Nothing minted; next free `Pass 636.0`, decision `199`, `R263`; next filing 1210th.)

(1208th filing: `Pass 634.0` COMPLETE `defa0662`, see *Shipped*. Nothing minted; decision `199`, `R263` still free; next filing 1209th.)

(1206th filing: `Pass 633.0` COMPLETE `d94693ca`, see *Shipped*. Nothing minted; next free `Pass 634.0`, decision `199`, `R263`; next filing 1207th.)

(1204th filing: `Pass 102.1` COMPLETE `3f180dd3`, see *Shipped*. Nothing minted; next free `Pass 633.0`, decision `199`, `R263`; next filing 1205th.)

(1203rd filing: `v0.93.0` PUBLISHED, tag at `a68f3742`; see *Shipped*. Preceded by 1202nd: `Pass 632.0` COMPLETE `56676539`, closes `Pass 72.0`. Next free `Pass 633.0`, decision `199`, `R263`; next filing 1204th.)

(1200th filing: `Pass 626.0` slice 2 SHIPPED `d0f7c993`, Pass COMPLETE, see *Shipped*. No Pass, decision or R minted; next free `Pass 631.0`, decision `199`, `R263`; next filing 1201st.)

(1199th filing: `Pass 626.0` slice 1 SHIPPED `bdc7d088`, see its Next up entry; `Pass 628.0` measurement attached in Backlog; stale zune-jpeg Backlog note corrected. No Pass, decision or R minted; next free `Pass 631.0`, decision `199`, `R263`; next filing 1200th.)

(1197th filing: `Pass 616.5` COMPLETE `8f626c2f`, see *Shipped*; its Next up entry is replaced by the pointer below. Reader checks: RunLength, LZW, CCITT, JBIG2 pass; Brotli draws the page blank. Next free `Pass 631.0`, decision `199`, `R263`; next filing 1198th.)

(1192nd filing: `Pass 630.0` SHIPPED `32e2bff1`, see *Shipped*; decision `198` filed. Three pdfcer-gui requests that reached the channel root the same day (undo listing, doc-timestamp note wording, `--mode full` size) are ALREADY shipped as `423.0` / `422.0` / `424.0`; no new Pass minted. Next free `Pass 631.0`, decision `199`, `R263`; next filing 1193rd.)

(1184th filing: `Pass 616.9` slice 2 (byte budget) SHIPPED `2024e6a4`, see *Shipped*; `616.9` stays open for the visual-diff report, then `616.10`, then `616.7` forms/patterns. 1185th filing: `Pass 622.0` SHIPPED `7fcee5b9`, see *Shipped*. 1186th filing: `Pass 624.0` SHIPPED `0893bd7e`, see *Shipped*; `Pass 625.0` (separation preview, hidden inks) filed below. 1187th filing: `Pass 625.0` SHIPPED `4c35da77`, see *Shipped*. Next free `Pass 626.0`, decision `198`, `R263` (as the ledger reads); next filing 1188th.)

(1177th filing: `Pass 618.0` SHIPPED `d21e1ad5`, see *Shipped*; `618.1` remains, NOT done. Next free `Pass 619.0`, decision `196`, `R263`; next filing 1178th.)

(1164th filing: `Pass 617.9` (`G225`) SHIPPED `966177ce`, see *Shipped*. Next free `Pass 618.0`, decision `195`, `R263`; next filing 1165th.)

(1157th filing: `Pass 617.8` (`G224`) SHIPPED `0f277026`, see *Shipped*. Next free `Pass 617.9`, decision `195`, `R263`; next filing 1158th.)

(1154th filing: `Pass 616.5` F2 (image `encode=brotli`) SHIPPED `faa4a36c` and `Pass 617.7` (`G223`) SHIPPED `dc168e27`, see *Shipped*. `616.5` still open only for the Acrobat Reader render checks (Brotli unverified). Next free `Pass 617.8`, decision `195`, `R263`; next filing 1155th.)

(1153rd filing, superseded for F2 by the line above: `Pass 616.5` Brotli slice F1 (general streams) SHIPPED `5d312c12`, see *Shipped*. Still open: F2 image `encode=brotli`, and the Acrobat Reader render check per encoder incl. Brotli (unverified; Reader likely cannot open Brotli). `616.5` stays here. Next filing 1154th.)

(1146th filing: `Pass 616.5` slice E6 (version raise) SHIPPED `61a3f18f`, see *Shipped*; E1-E6 all done. Only the Acrobat Reader render check per encoder (LZW, CCITT, JBIG2) remains, so `616.5` stays here; the Brotli write side is unstarted. Next filing 1147th.)

(1145th filing: `Pass 616.5` slice E5 (`encode=auto`) SHIPPED `961c0809`, see *Shipped*; E1-E5 done. Only E6 version-raise=refuse and the Acrobat Reader render check per encoder remain. `616.5` stays here. Next filing 1146th.)

(1144th filing: `Pass 616.5` slice E3 (JBIG2 generic) SHIPPED `488129f9`, see *Shipped*; E1-E4 done. E5 auto and E6 version-raise=refuse remain. `616.5` stays here. Next filing 1145th.)

(1143rd filing: `Pass 616.5` slice E2 (CCITT G4) SHIPPED `4d742e96`, see *Shipped*; E1, E2, E4 done. E3 (JBIG2 generic, MQ coder), E5 auto and E6 version-raise=refuse remain. `616.5` stays here. Next filing 1144th.)

(1142nd filing: `Pass 616.5` slice E4 (LZW) SHIPPED `b1a85853`, see *Shipped*; E1 and E4 done; E2 (CCITT G4) and E3 (JBIG2 generic) are now UNBLOCKED (spec-librarian filed the encoder material); E5 auto and E6 version-raise=refuse remain. `616.5` stays here. Next filing 1143rd.)

(1141st filing: `Pass 616.5` slice E1 (RunLength) SHIPPED `44ce3e0e`, see *Shipped*; E2-E6 remain, E2/E3 blocked on spec-librarian encoder material (in progress). `616.5` stays here. Next filing 1142nd.)

(1140th filing: **decision 193 filed** (image encoders II, R28 narrowed; `docs/decisions/193-image-encoders-ii.md`); `Pass 616.5`'s image half restated as slices E1-E6 below. No code shipped. Next free decision 194; next filing 1141st.)

(1139th filing: `Pass 616.4` COMPLETE (slice D6 table `2579f651`, see *Shipped*); `Pass 616.5` (Images II: encoders, and Brotli for any stream) is NEXT UP. Next filing 1140th.)

(1138th filing: `Pass 616.4` slice D5 SHIPPED (`ab84c08b`, see *Shipped*); D6's per-image table and `616.5` remain. Next filing 1139th.)

(1137th filing: `Pass 616.4` slice D4 SHIPPED (`db4cca93`, see *Shipped*); D5, D6's per-image table and `616.5` remain. Next filing 1138th.)

(1136th filing: `Pass 616.4` slice D3 SHIPPED (`e5edee43`, see *Shipped*); D4, D5, D6's per-image table and `616.5` remain. Next filing 1137th.)

(1132nd filing: `Pass 616.4` slice D2 SHIPPED (`ffbf97d4`, see *Shipped*); D3-D6 and `616.5` remain. Next filing 1133rd.)

(1131st filing: `Pass 616.4` slice D1 SHIPPED (`0fc01d0c`, see *Shipped*); D2-D6 and `616.5` remain. Next filing 1132nd.)

(1130th filing: `Pass 616.4` slice C SHIPPED (`cba8193d`, see *Shipped*); slice D (plus the open Flate PNG-predictor option) and `616.5` remain. Next filing 1131st.)

(1129th filing: `Pass 616.4` slice B SHIPPED (`e9387ebf`, see *Shipped*); slices C and D and `616.5` remain. Next filing 1130th.)

(1128th filing: `Pass 616.4` slice A SHIPPED (`2bfea30c`, see *Shipped*); slices B-D and `616.5` remain, now widened to the full format matrix by an operator request of 2026-10-21. Next filing 1129th.)

(1126th filing: `Pass 616.3` COMPLETE (slices A-I), see *Shipped*; next in the `616.x` arc `Pass 616.4`, next filing 1127th.)

(1115th filing: `Pass 616.2` COMPLETE, see *Shipped*; next free `Pass 617.2`. The 1113th filing's `617.0`/`617.1` also in *Shipped*.)

(`Pass 606.0` shipped at the 1097th filing, `04e769fc`; see *Shipped*. The residue m64, m95, m107 is not a Pass yet. Release to OneDrive `pdfcer1` is the next step, not done.)

> **Filed 2026-10-20 (1109th filing): `Pass 615.0` (`G210`, from `pdfcer-gui`) and the size-reduction arc `Pass 616.0`-`616.10` (operator-direct, Ken 2026-10-20).** `615.0` SHIPPED at the 1110th (`c1b6d08c`, see *Shipped*); `616.0`-`616.10` not built. Ledgers: **decision 191** (see `ARCHITECTURE.md` §12); next free `Pass 617.0`; next filing 1111th.

> **Taken up from `pdfcer-gui`, 2026-10-20 (1103rd filing): 5 requests `G207`, `G208`, `G209`, `G205`, `G206` as `Pass 608.0`-`612.0`.** All five shipped at the 1104th filing (`adee0326`, `199a2989`, `b09c77c9`, `9b3e878d`); see *Shipped*. Ledgers: no decision; next free `Pass 613.0`; next filing 1105th. (Superseded at the 1106th: `Pass 613.0` shipped, next free `Pass 614.0`.)

> **Taken up from `pdfcer-gui`, 2026-10-13 (1054th filing): 13 requests `G174`-`G186` as `Pass 567.0`-`579.0`, defects first.** Request files in `pdfce_FeatureRequests/open/`. Each Pass ships core + CLI where a CLI surface applies; the GUI column is `pdfcer-gui`'s. `Pass 580.0` was self-found at the 1053rd filing, not a GUI request. Ledgers: no decision; next free `Pass 581.0`; next filing 1068th (updated at the 1067th; superseded at the 1068th by the stub below: next free `Pass 587.0`, next filing 1069th; superseded again at the 1069th: next free `Pass 588.0`, next filing 1070th).
> - `567.0` (`G185`) and `568.0` (`G186`) shipped at the 1055th filing (`26cc218c`); see *Shipped*.
> - `569.0` (`G176`) shipped at the 1056th filing (`73d68728`, `13ffa912`); see *Shipped*.
> - `570.0` (`G177`) shipped at the 1057th filing (`3dde42ee`, `7eca1c45`); see *Shipped*.
> - `571.0` (`G178`) shipped at the 1058th filing (`46fdaa50`, `2e4a23fc`); see *Shipped*.
> - `572.0` (`G179`) shipped at the 1059th filing (`410d9c89`, `b54b7458`); see *Shipped*.
> - `573.0` (`G175`) shipped at the 1060th filing (`ca9e32a3`, `f4182212`); see *Shipped*.
> - `574.0` (`G182`) shipped at the 1062nd filing (`0be139dc`, `5fc688de`); see *Shipped*.
> - `575.0` (`G183`) shipped at the 1061st filing (`8653c865`, `1663a34a`; before `574.0`); see *Shipped*.
> - `576.0` (`G174`) shipped at the 1063rd filing (`cef7646f`, `c63bc05b`); see *Shipped*.
> - `577.0` (`G180`) shipped at the 1064th filing (`10c73fcf`, `6790b2e4`); see *Shipped*.
> - `578.0` (`G181`) shipped at the 1065th filing (`6d8e8a79`, `0d6a29c4`); see *Shipped*.
> - `579.0` (`G184`) shipped at the 1066th filing (`1601adb6`, `a8558001`); see *Shipped*. The batch `567.0`-`579.0` is complete.
> - `580.0` (self-found) shipped at the 1067th filing (`f191b9c0`, `ef27637c`); see *Shipped*.

> **Taken up from `pdfcer-gui`, 2026-10-14 (1068th filing): 6 requests `G187`-`G192` as `Pass 581.0`-`586.0`; ALL SHIPPED at the 1069th filing (`116f48d3`, `79870b56`, `c5b7afc0`), see *Shipped*.** The batch is complete.
> - `581.0` (`G187`) shipped (`116f48d3`); `582.0` (`G188`) shipped (`79870b56`); `583.0`-`586.0` (`G189`-`G192`) shipped together (`c5b7afc0`).

> **Taken up from `pdfcer-gui`, 2026-10-14 (1069th filing): 1 request `G193` as `Pass 587.0`.** Request file `pdfce_FeatureRequests/open/request_G193_*.md`. Ledgers: no decision; next free `Pass 588.0`; next filing 1070th.
> - `587.0` (`G193`) SHIPPED at the 1070th filing (`27c7deaa`, `be42b28b`); see *Shipped*. The batch is complete. Next free `Pass 588.0`; next filing 1071st.

> **Taken up from `pdfcer-gui`, 2026-10-16 (1086th filing): 1 request `G204` as `Pass 601.0`; SHIPPED at the 1087th filing (`06c13df7`), see *Shipped*.** The batch is complete. Next free `Pass 602.0` (superseded at the 1088th: `602.0` shipped, operator-direct; next free `Pass 603.0`; next filing 1089th).

> **Taken up from `pdfcer-gui`, 2026-10-14 (1073rd filing): 1 request `G194` as `Pass 588.0`; SHIPPED at the same filing (`475c6f4a`), see *Shipped*.** The batch is complete. `Pass 589.0` is a Backlog investigation, not a Next up item. Next free `Pass 590.0`; next filing 1074th.

> **Taken up from `pdfcer-gui`, 2026-10-14 (1076th filing): 1 request `G195` as `Pass 590.0`; SHIPPED at the same filing (`49fc6082`), see *Shipped*.** The batch is complete. Next free `Pass 591.0`; next filing 1077th.

> **Taken up from `pdfcer-gui`, 2026-10-15 (1077th filing): 2 requests `G197`, `G198` as `Pass 591.0`, `592.0`; plus self-found `Pass 593.0`; all SHIPPED at the same filing (`b479e72f`), see *Shipped*.** The batch is complete. Next free `Pass 594.0`; next filing 1078th.

> **Taken up from `pdfcer-gui`, 2026-10-15 (1078th filing): 1 request `G201` as `Pass 594.0`; SHIPPED at the same filing (`191396da`), see *Shipped*.** The batch is complete. Next free `Pass 595.0`; next filing 1079th.

> **Taken up from `pdfcer-gui`, 2026-10-15 (1079th filing): 1 request `G200` as `Pass 595.0`; SHIPPED at the same filing (`20e56dcf`), see *Shipped*.** The batch is complete. (`Pass 596.0`, `G199`, SHIPPED `aa208f45` at the 1080th filing; `Pass 597.0`, `G196`, SHIPPED `dacb5262` at the 1081st filing; see *Shipped*.) Next free `Pass 598.0`; next filing 1082nd.

> **Before the 1068th filing: no open item remained in *Next up*.** `Pass 580.0` (the last, self-found at the 1053rd filing) had shipped; see *Shipped*.

> **Taken up from `pdfcer-gui`, 2026-10-08 (1034th filing): 7 requests `G162`-`G168` as `Pass 552.0`-`558.0`; `552.0`-`559.0` all shipped; the batch is complete.** ACK replies are in `pdfce_FeatureRequests/open/`. The GUI column is `pdfcer-gui`'s. (Superseded by the stubs above: next free `Pass 581.0`; next filing 1055th.)
> - `552.0` (`G162`) SHIPPED (`9be9d44a`, `ea7e80af`, 1035th filing), see *Shipped*.
> - `553.0` (`G168`) SHIPPED (`8d014437`, `d1800f2a`, 1036th filing), see *Shipped*.
> - `554.0` (`G163`) SHIPPED (`6fa4bc19`, `ed2bdd4b`, 1037th filing), see *Shipped*.
> - `559.0` (`G163` follow-up) SHIPPED (`765ad7ce`, `de133315`, 1042nd filing), see *Shipped*.
> - `555.0` (`G164`) SHIPPED (`50324705`, `d1326e19`, 1038th filing), see *Shipped*.
> - `556.0` (`G166`) SHIPPED (`224b6357`, `1d178887`, 1039th filing), see *Shipped*.
> - `557.0` (`G165`) SHIPPED (`cd82fcac`, `6026af3f`, 1040th filing), see *Shipped*.
> - `558.0` (`G167`) SHIPPED (`b967c09e`, `d2b21073`, `3dccbdbc`, `77fed3ee`, `fbbd1ae2`, 1041st filing), see *Shipped*.

> **`Pass 560.0` (`G169`, render invisible text visibly) SHIPPED (`1d66768b`, `2ef4fae3`, 1044th filing), see *Shipped*.**

> **`Pass 562.0` (`G170`, OCR run options checkable before load) SHIPPED (`da43a415`, `457ada02`, 1047th filing), see *Shipped*.**

> **`Pass 563.0` (`G171`, skew measured off the edit session; `coalesce_last_same`) SHIPPED (`8eafad79`, `f26e8083`, 1050th filing), see *Shipped*.**

> **`Pass 564.0` (`G172`, full-rewrite note as a structured flag) SHIPPED (`77fffcf8`, `25db8de1`, 1049th filing), see *Shipped*.**

> **`Pass 565.0` (`G173`, OCR layer removal names the region layers it emptied) SHIPPED (`14062f02`, `b1913746`, 1052nd filing), see *Shipped*.**

> **Taken up from `pdfcer-gui`, 2026-10-07 (1019th filing): 14 requests `G148`-`G161` as `Pass 538.0`-`551.0`, in the engineer's order, defect first.** `538.0` SHIPPED (1020th filing), `539.0` SHIPPED (1021st filing), `540.0` SHIPPED (1022nd filing), `541.0` SHIPPED (1023rd filing), `542.0` SHIPPED (1024th filing), `543.0` SHIPPED (1025th filing), `544.0` SHIPPED (1026th filing), `545.0` SHIPPED (1027th filing), `546.0` SHIPPED (1028th filing), `547.0` SHIPPED (1029th filing), `548.0` SHIPPED (1030th filing), `549.0` SHIPPED (1031st filing), `550.0` SHIPPED (1032nd filing), `551.0` SHIPPED (1033rd filing), see *Shipped*; the batch is complete. Request files in `pdfce_FeatureRequests/open/`. Each Pass shipped core + CLI; the GUI column is `pdfcer-gui`'s. (Superseded by the stub above: next free `Pass 559.0`; next filing 1035th.)

> **Taken up from `pdfcer-gui`, 2026-10-07 (1007th filing, updated 1009th):** the other two of the three performance requests filed with `G139`.
> - `G141` SHIPPED as `Pass 529.0` (`86fea180`, 1008th filing), see *Shipped*.
> - `G140` SHIPPED as `Pass 530.0` (`cb5b43ec`, 1009th filing), see *Shipped*.
> `G139` asks 2 and 3 remain offered. Next free `Pass 531.0`.

> **`pdfcer-gui` scoping stub `G142`-`G147` (`Pass 532.0`-`537.0`) — CLOSED 2026-10-07 (1017th filing): all six shipped, see *Shipped*** (`532.0` `3dbb63b5`; `533.0` `f412113e`; `534.0` `c1b2d4cb`; `535.0` `f48855ab`; `536.0` `e42e523e`; `537.0` `25d51d68`). Next free `Pass 538.0`; next filing 1018th.

> `Pass 478.0` SHIPPED, 2026-10-04 (945th filing), `27a6ebd6` — see
> *Shipped*, above. CLI `list-fields`'s 313-line `cmd_list_fields`
> split into a new module `fields_list.rs` (8 responsibility-sized
> helpers); structure debt only, no behavior change — output is
> byte-identical across 75 fixtures. Self-scoped (no operator/GUI
> request). No decision; next decision stays `191`. Next free
> `Pass 479.0`; rule/question ledgers unchanged (`R263` / `(ck)`).

> `Pass 477.0` SHIPPED, 2026-10-04 (944th filing), `8218563c` — see
> *Shipped*, above. `list-fields` now prints `action=` as the last
> token of every `field` line, closing the cli-read gap `FEATURES.md`
> row 358 named since `Pass 212.0`. Self-scoped (no operator/GUI
> request). No decision; next decision stays `191`. Next free
> `Pass 478.0`; rule/question ledgers unchanged (`R263` / `(ck)`).

> `Pass 476.0` SHIPPED, 2026-10-04 (943rd filing), `09a030af` — see
> *Shipped*, above. `list-annotations` now prints `in_reply_to=`,
> `state=` and `state_model=` after `default_style=`, closing the
> cli-read gap `FEATURES.md` row 327 named since `Pass 253.1`.
> Self-scoped (no operator/GUI request). No decision; next decision
> stays `191`. Next free `Pass 477.0`; rule/question ledgers unchanged
> (`R263` / `(ck)`).

> `Pass 475.0` SHIPPED, 2026-10-04 (941st filing), `10389992` — see
> *Shipped*, above. A material alpha of exactly 0, under a style that
> states no transparency, now reads as unset and draws opaque by
> default (`pdfcer_3d::StyleAlpha::ZeroUnset`); `--style-alpha
> zero-unset|style|multiply` on `3d-render`/`3d-embed`. Closes the
> `Pass 474.0` open finding — both hinge samples now render
> correctly; School and the door assembly sample unaffected.
> Self-scoped (no operator/GUI request). No numbered decision
> existed for `Pass 452.0`'s default to contradict or extend, so
> decision `191` stays free. Next free `Pass 476.0`; rule/question
> ledgers unchanged (`R263` / `(ck)`).

> `Pass 474.0` SHIPPED, 2026-10-04 (940th filing), `b4c6b12e` — see
> *Shipped*, above. A compressed PRC mesh folded at its last sliver
> now gets a second retry, recovering 1/5 of a strap-hinge sample and
> 5/156 of a door assembly; School and a piano-hinge sample unchanged.
> Self-scoped (no operator/GUI request). Open finding, not a Pass:
> both hinge samples still render blank through `3d-render` — see
> `SESSION_LOG.md`. Next free `Pass 475.0`; decision/rule/question
> ledgers unchanged (191 / `R263` / `(ck)`).

> `Pass 472.0` and `Pass 473.0` SHIPPED, 2026-10-04 (939th filing),
> `dbbd889e` — see *Shipped*, above. `G112`: exports now carry a
> `%PdfcerExportBase sha256:...` comment of their source fingerprint;
> `import-structure` reports `base=matches|differs|unrecorded` and
> refuses a stale compile unless `--allow-stale-base`. `G113`:
> `Document` and `EditSession` both implement `EditableSource`, so a
> session exports with its unsaved edits; `EditSession::
> import_editable` compiles an edited export back as one undo entry.
> `gui [ ]`: neither wired; `import_editable` has no CLI caller
> either. Next free `Pass 474.0`; decision/rule/question ledgers
> unchanged by this filing.

> ★★★★★★★★★★★★★★★★ **TWO NEW PASSES FILED 2026-10-04 (938th filing)
> — `Pass 472.0` (`G112`), `Pass 473.0` (`G113`), from `pdfcer-gui`
> feature requests.** `Pass 472.0`
> (`D:\Dev\FeatureRequests\pdfce_FeatureRequests\open\request_G112_editable_export_carries_no_source_fingerprint.md`):
> `editable::export` carries no fingerprint of the document it came
> from, so `import` cannot tell a stale export from a current one —
> compiling an old export after a further edit silently undoes that
> edit, undetectably. Ask: record the base in the export (an `/ID`-
> pair/digest in the trailer or `/Info`) and have `import` report the
> mismatch (`ImportReport::base_mismatch` or an error variant), so the
> GUI's own process-wide memo (`app::actions::structure`, path→hash)
> can be deleted. `Pass 473.0`
> (`D:\Dev\FeatureRequests\pdfce_FeatureRequests\open\request_G113_editable_needs_a_document_a_session_cannot_lend.md`):
> `editable` and `signature::census` need a `Document`, and
> `EditSession` cannot lend one — the only route today is a full
> `to_incremental_bytes`/`from_bytes` round trip per export and per
> compile (`app::actions::purge_passwords` makes the same round trip
> for the same reason). Ask: `EditSession::document(&self) ->
> &Document`, or `editable::export`/`import` generic over
> `ObjectGraph` as `signature::census` already is, with the session
> implementing it (the GUI's stated preference). Next free `Pass
> 474.0`; next free decision `191`. No rule or question ledger move:
> `R263` stays next free rule, `(ck)` stays next free question.

> ★★★★★★★★★★★★★★★★ **`Pass 471.0` SHIPPED, 2026-10-04 (938th filing),
> `2f1dc888`** — see *Shipped*, above. Decision 190 narrows **W14**
> ("pdfcer never writes RC4") to "pdfcer never *chooses* RC4 for new
> encryption; keeping an existing RC4 handler on append is opt-in,
> default Refuse." **This closes the open W14 operator question** —
> every earlier W14 mention below (the `Pass 429.0` Shipped entry, and
> this section's `G077`-family historical traces) is superseded by
> this ruling; those entries stay as written, per append-only
> discipline. `gui [ ]`: not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 470.0` SHIPPED, 2026-10-04 (937th filing),
> `c9d9fc9c`** — see *Shipped*, above. `G111`: `pdfcer_render::font::FaceCatalog`
> describes every offered font once (names, class, `fsType`, coverage)
> and drops its bytes, instead of `InstalledFaces` holding all of them
> for the process's life (409 MB for a full Windows fonts folder); only
> the one picked face is read back, on demand, through a caller-supplied
> loader. `gui [ ]`: not yet consumed — the GUI hasn't switched off
> `InstalledFaces`.

> ★★★★★★★★★★★★★★★★ **`Pass 469.0` SHIPPED, 2026-10-04 (936th filing),
> `5921dd82`** — see *Shipped*, above. `G110`: a non-embedded standard-14
> run's replacement face now prefers its metric equivalent (Helvetica→
> Arial, Times→Times New Roman, Courier→Courier New) ahead of coverage,
> closing the file-order tie the `Pass 436.2` ladder left open. `gui —`:
> consumed automatically.

> ★★★★★★★★★★★★★★★★ **`Pass 466.0` SHIPPED, 2026-10-04 (932nd filing),
> `f8e68aa6`** — see *Shipped*, above. Fix-on-discovery while running
> `tools/run-gates.sh`: the `R241` pre-push-hook check only accepted
> the literal string `"tools/hooks"` for `core.hooksPath`, so an
> absolute spelling of the same folder failed the sweep even though
> git ran the hook. Now compares resolved directories. No
> `FEATURES.md` change — gate tooling only.

> ★★★★★★★★★★★★★★★★ **`Pass 465.0` SHIPPED, 2026-10-04 (931st filing),
> `58992c0e`** — see *Shipped*, above. Answers `pdfcer-gui` request
> `G108`: a foreign push button's icon/caption-position edit now
> replaces its whole `/AP` by default
> (`ForeignAppearance::ReplaceOnIconEdit`, decision 189), not only
> under an explicit opt-in; every other `/MK` edit still keeps foreign
> artwork. `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 464.0` SHIPPED, 2026-10-03 (930th filing),
> `56ed6c81`** — see *Shipped*, above. Fix-on-discovery while shipping
> `Pass 463.0` below: the lite CLI build (`--no-default-features`) was
> failing clippy on dead code behind the `3d` feature and a
> paddle-only test module; both are now `cfg`-gated, and CI gains a
> dedicated no-default-features clippy step for `pdfcer-cli`. No
> `FEATURES.md` change — build hygiene only.

> ★★★★★★★★★★★★★★★★ **`Pass 463.0` SHIPPED, 2026-10-03 (930th filing),
> `aaaedfa1`** — see *Shipped*, above. Answers `pdfcer-gui` request
> `G107`: `EditSession::add_svg_stamp`/`add_emf_stamp` now take
> `&MarkupOptions`, matching `add_image_stamp` — opacity, note/author
> and layer in the same undo entry as the stamp. CLI `add-svg`/
> `add-emf` gain `--opacity`/`--note`/`--note-author`/`--layer`/
> `--layer-id`. `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 455.1` SHIPPED, 2026-10-03 (929th filing),
> `a90417d6`** — see *Shipped*, above. The Tagged-PDF `TextDecorationType`
> structure attribute (ISO 32000-1 §14.8.5.4.4), narrowed to the
> full-coverage case by decision 188, writes on the covered structure
> element itself. **The `G085`/`455`-family is now fully discharged out
> of *Next up*** — the partial-coverage split case lives in *Backlog* as
> `Pass 455.2`, gated on FF-I, not scoped here. Several other items
> further down this list (e.g. `436.3`, `442.4`, `442.5`'s end-to-end
> verification) remain open; this entry closes out `455` only.

> ★★★★★★★★★★★★★★★★ **`Pass 455.0` SHIPPED, 2026-10-03 (915th filing),
> `b602ab9b`** — see *Shipped*, above. `G085`: underline/strikethrough
> now travel with the run via a `/pdfc_Deco` marked-content pair plus a
> `refresh_decorations(page)` recompute inside every text-editing verb's
> undo entry, instead of staying behind as orphaned page content.
> `format-text --underline`/`--strikethrough`/`--no-decoration`.
> `gui [ ]` not wired. Spec note (PDF has no native decoration operator):
> `D:\Dev\Rag-Specialized\PDF_Spec\iso32000\iso32000__ref__text_decoration.md`.

> ★★★★★★★★★★★★★★★★ **`Pass 454.0` SHIPPED, 2026-10-03 (914th filing),
> `87e73b6f`** — see *Shipped*, above. `G084`: `FormatRequest::occurrence(n)`
> addresses the n-th match of `find` inside an operator by COUNT rather
> than byte position, so a restyle can target a specific repeated run;
> `format-text --occurrence N`. `gui [ ]` not wired. `G085` (underline/
> strikethrough tied to the run) is next up.

> ★★★★★★★★★★★★★★★★ **`Pass 442.6` SHIPPED, 2026-10-03 (908th filing),
> `4ac9142f`** — see *Shipped*, above. Closes `Pass 442.5`'s own owed
> item: `pdfcer-cli`'s private `LoadedOcrEngine` loader is deleted;
> `pdfcer ocr` now loads every in-process engine (paddle, paddle-vl,
> ocrs, ocrcer) through `pdfcer_ocr_host::OcrRunner::load`, the same
> route `pdfcer-gui` uses. New `OcrRunner::files_verified() -> usize`.
> `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 450.0` SHIPPED, 2026-10-03 (907th filing),
> `8e454f47`** — see *Shipped*, above. `G100`: `EditSession::place_page_content`
> draws the same Form XObject `place_page_artwork` builds into an appended
> content stream instead of under a `/Stamp`; CLI `place-stamp --as-content`
> ships in the same commit. `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 442.5` SHIPPED, 2026-10-03 (906th filing),
> `567858cb`** — see *Shipped*, above. `G102`: PaddleOCR-VL add-ons now
> run through `pdfcer-ocr-host`'s `OcrRunner` instead of a separate
> route. **CLI not yet retired onto it** — `pdfcer-cli` still loads
> paddle-vl through its own `LoadedOcrEngine::PaddleVl` arm; only its
> disclosure now calls the shared host function. `gui [ ]` not wired.
> End-to-end recognition through `OcrRunner` is an open verification —
> no built add-on on the engine machine this filing.

> ★★★★★★★★★★★★★★★★ **`Pass 433.1` SHIPPED, 2026-10-03 (905th filing),
> `c4c37fda`+`07fe3a54`** — see *Shipped*, above. `G101`: `BlockEditReport::looks`/
> `BlockHit::looks` count a block's distinct looks before an edit flattens
> them, same rule as the existing N-looks disclosure; CLI `edit-block-text`
> prints `looks: N`. `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 449.0` SHIPPED, 2026-10-03 (895th filing),
> `b29e7689`/`2e085bec`** — see *Shipped*, above (cherry-picked from
> worktree `fd09dd5d`; push not verified this filing, no shell). `G099`:
> region export with the viewer's state — `pageops::extract_region`,
> CLI `extract-region`. `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 446.0` SHIPPED, 2026-10-02 (887th filing),
> `ea8ea9cd`** — see *Shipped*, above (cherry-picked from worktree
> `4fb2dbc2`; not yet pushed). `G094`: EMF import as vector content —
> `emf_import::import` → a Form XObject of real paths/text/images;
> `EditSession::add_emf`/`add_emf_stamp`, CLI `add-emf`. Skipped records,
> approximations, font substitutions and ignored EMF+ disclosed by name;
> EMF+-only files refused. Defect fixed same commit: `export-emf`'s
> header was off by up to ~1.4%, shrinking every reader's picture; the
> export test now asserts the exact ratio. **`Pass 446.0` is now SHIPPED
> — the `O279` family (`443.0`/`444.0`/`445.0`/`446.0`) is now
> COMPLETE.** `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 442.1` SHIPPED, 2026-10-02 (886th filing),
> `be16b008`** — see *Shipped*, above. OCR packaging split: only `paddle`
> ships bundled in the portable folder and is now the CLI default;
> `ocrs`/`ocrcer`/`tesseract` ship as separate add-on zips
> (`tools/package-portable.py`'s `split_ocr_addons()`), install by
> dropping the folder under `models/`, uninstall by deleting it. Does
> **not** resolve open question `(bl)` (CC-BY-SA-4.0 `ocrs` weights) —
> the portable folder now ships none of that licence, but `(bl)` itself
> stays Ken's to rule on. **`Pass 442.1` is now SHIPPED** — the
> `Pass 442.x` OCR-add-on family is complete except `Pass 442.4`
> (`pdfcer-gui`'s model drop-down, queued). `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 448.0` SHIPPED, 2026-10-02 (885th filing),
> `4de50b47`** — see *Shipped*, above. Paints `PatternType 1` tiling
> patterns (ISO 32000-1 §8.7.3 Table 75): fills/strokes/text, PaintType 1
> and 2, TilingType 1–3, negative/oversized/undersized steps, `/Matrix`
> anchored to the parent stream's default space; the cell renders once
> and is repeated with a Repeat shader. Ceilings: 4 Mpx/raster (reduced),
> 4096 `/BBox` copies + nesting 6 (refused); new counters
> `patterns_unpainted`/`tiling_patterns_painted`. **Closes the known gap
> `Pass 445.0` filed** (`G093`'s SVG `<pattern>` import rendering blank
> in pdfcer's own canvas) — the GUI channel reply for `G093` was updated
> to say so. Gates green on `4de50b47` (all 45 `tools/run-gates.sh`
> commands); CI green on `ceef5e92`. `gui [ ]` not wired. **`Pass 448.0`
> is now SHIPPED** — only `Pass 446.0` (EMF import, queued) remains open
> in the `O279` family.

> ★★★★★★★★★★★★★★★★ **OCR WORDING FIX, 2026-10-02 (885th filing),
> `c094550a`.** Closes the 884th filing's known wording defect on
> `Pass 442.2` (PaddleOCR-VL, first rung): the shared OCR layer
> disclosure said "N word(s) written" for an engine that writes one
> `RecognizedWord` per *line*, not per word. It now says "N text
> box(es) written (a word or a line each, as the engine reports
> them)". No API change; the test asserts the new wording and the
> absence of the old; sabotage restoring the old wording was caught.
> See the `★ FIXED` footer on `Pass 442.2`'s own *Shipped* entry.

> ★★★★★★★★★★★★★★★★ **GUI CHANNEL, 2026-10-02 (884th filing).** Confirmed
> on disk in `D:\Dev\FeatureRequests\pdfce_FeatureRequests\`: reply files
> exist and `INDEX.md` carries a `FIXED` row for `G093`, `G095`, `G097`
> (shipped `Pass 445.0`/`443.0`, 883rd filing — not recorded here at the
> time) and `G098` (`Pass 447.0`, this filing). **Correction:** `G098` is
> request family `O280`, not `O279` — `O279` is still exactly
> `443.0`–`446.0`. Unreleased — no tag covers `4e514b29`/`d2ff7403`/
> `51f299ed`/`142fdda5` yet.

> ★★★★★★★★★★★★★★★★ **`Pass 447.0` SHIPPED, 2026-10-02 (884th filing),
> `142fdda5`** — see *Shipped*, above. `G098`: Area ce dimension —
> `DimensionKind::Perimeter` gains an `area: bool` flag (not a new kind);
> `EditSession::set_dimension_area`; CLI `dimension-add --kind area` /
> `dimension-area --show perimeter|area`. Defect fixed on discovery:
> ce-dimension `/Contents` now a PDF text string, fixing a garbled `°` in
> angular labels. **`Pass 447.0` is now SHIPPED.** `Pass 448.0` (tiling-
> pattern render gap, filed 883rd filing) moves from QUEUED to **IN
> PROGRESS** — a worker is now assigned. `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 442.2` SHIPPED (first rung), 2026-10-02 (884th
> filing), `b53200e8`** — see *Shipped*, above. PaddleOCR-VL engine behind
> `ocr-vl`: one ink-bbox region per page (no layout stage yet), one
> `RecognizedWord` per line; in-house BPE tokenizer, zero new crates.
> Decision 183, §12 — fills the reservation held since the 877th filing;
> ceiling stays `186` (183 was below it), next free decision stays `187`.
> **`Pass 442.2`'s first rung is now SHIPPED** — the layout-model rung
> (PP-DocLayoutV2) is not filed. Known wording defect (shared OCR report
> says "word(s) written" for this line-level engine) flagged, not fixed
> this filing. `gui [ ]` not wired. *(Amended 1041st filing: the layout stage
> shipped as `Pass 558.0` using PP-DocLayoutV3.)*

> ★★★★★★★★★★★★★★★★★★★★★★★★★★★ **NEW PASS FILED 2026-10-02 (883rd
> filing) — `Pass 447.0`, `G098`, the Area ce dimension.** A `/Polygon` +
> `/IT /PolygonDimension` ce dimension reporting the enclosed area
> through the same `/Measure` scale/group/style cascade as every other
> kind — the complement the existing Perimeter ce dimension (`Pass
> 107.0`, *Implemented → ce dimensions*) explicitly excludes ("not an
> area tool"). **`Pass 447.0` IN PROGRESS.** No decision reserved yet;
> ceiling stays `186`, next free decision `187`.

> ★★★★★★★★★★★★★★★★ **`Pass 445.0` SHIPPED, 2026-10-02 (883rd filing),
> `4e514b29`** — see *Shipped*, above. `G093`: SVG import as vector
> content via `usvg` (paths, fills, strokes, gradients as shadings,
> clips, opacity, embedded rasters; filters/text/external images
> skipped and named); `EditSession::add_svg`/`add_svg_stamp`, CLI
> `add-svg`. Decision 186, §12; new dependency `usvg`, licence-
> classified, `THIRD_PARTY_LICENSES.md` regenerated. **`Pass 445.0` is
> now SHIPPED** — only `Pass 446.0` (EMF import, queued) remains open in
> the `O279` family. **New `Pass 448.0` filed, queued, not started** —
> `pdfcer-render` does not paint `PatternType 1` tiling patterns (ISO
> 32000-1 §8.7.3), found when this Pass's SVG `<pattern>` support
> rendered blank in pdfcer's own canvas though the written file is
> correct (pdfium/`resvg` confirm); core-render-only. `gui [ ]` not
> wired.

> ★★★★★★★★★★★★★★★★ **`Pass 443.0` SHIPPED, 2026-10-02 (883rd filing),
> `d2ff7403`/`51f299ed`** — see *Shipped*, above. `G095`+`G097`: image
> stamp annotation (`EditSession::add_image_stamp`, a `/Stamp` whose
> `/AP /N` draws an `ImportedImage` with an SMask) and push-button
> icon/caption position (`WidgetEdit::with_button_icon`/
> `with_caption_position`, writing `/MK /I`/`/TP`, rebuilding `/AP /N`
> via the `/IF` fit); new `EditError::NotAPushButton`. Also fixed on
> discovery: `/IF`'s indirect values now resolved; `/SW` bigger/smaller
> now judges the whole icon in both scaling modes. Decision 185, §12.
> **`Pass 443.0` is now SHIPPED** — only `Pass 446.0` (EMF import,
> queued) remains open in the `O279` family. `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 444.0` SHIPPED, 2026-10-02 (882nd filing),
> `bb65e630`** — see *Shipped*, above (cherry-picked from worktree commit
> `b21ce5d3`). Decodes GIF 87a/89a in `image_import` (first frame, LZW via
> `weezl`, transparency → `/SMask`, animation frames counted not decoded);
> fixed a silent rule-4 breach where TIFF's own five import notes never
> reached `ImageAuthorDisclosures` or the CLI. **`Pass 444.0` is now
> SHIPPED** — the other three `O279` Passes (`443.0`/`445.0`/`446.0`)
> remain open, see the bundled banner below. `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 442.3` SHIPPED, 2026-10-02 (881st filing),
> `47c875f8`** — see *Shipped*, above (cherry-picked from worktree commit
> `ff06558c`). Program-type OCR add-ons: manifest `kind = program`,
> mandatory per-file `sha256` re-verified before EACH page, run-only-the-
> named-executable, no shell; `ocr_program_addons = allow\|refuse`
> settings key plus `--refuse-ocr-programs`. Tesseract converted to the
> first program add-on; the runner moved into new crate
> `pdfcer-ocr-host` (`pdfcer-core` + `thiserror` only). Implements
> decision 184/`R262` (879th/880th filings) — no new decision this
> filing. **`Pass 442.3` is now SHIPPED** — `Pass 442.1`'s Tesseract zip
> is unblocked (all three add-on zips now clear); `Pass 442.4` (GUI
> drop-down) remains, notice sent to `pdfcer-gui`
> (`open/notice_2026-10-02_program_ocr_addons_and_ocr_host_crate.md`).
> `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★★★★★★★★★★★★ **FOUR NEW PASSES FILED 2026-10-02 (881st
> filing) — `Pass 443.0`–`Pass 446.0`, from `pdfcer-gui` feature requests
> (operator-reported, `O279`).** Decisions `185`/`186` reserved — one
> each for `443.0`/`445.0`, only if a non-obvious choice turns out to be
> needed — ceiling stays `184` (`183` stays reserved for `Pass 442.2`,
> unaffected); next free decision `187`. No rule or question ledger
> move: `R263` stays next free rule, `(ck)` stays next free question.
>
> - **`Pass 443.0`** (IN PROGRESS) — `G095`+`G097`:
>   `EditSession::add_image_stamp`, a `/Stamp` whose `/AP /N` draws an
>   `ImportedImage` with an SMask; `WidgetEdit::with_button_icon` /
>   caption position (`/TP`) / clear icon, writing `/MK /I` and
>   rebuilding `/AP /N` via the `/IF` fit. CLI verbs for both. Decision
>   `185` reserved if needed.
> - **`Pass 444.0`** (IN PROGRESS) — `G096`: decode GIF (87a/89a) in
>   `image_import` — first frame, transparency index → SMask, dropped
>   animation frames disclosed; in-house LSB-first LZW with an output
>   ceiling, fuzz target.
> - **`Pass 445.0`** (IN PROGRESS) — `G093`: SVG import as vector
>   content — `svg_import::import` → a Form XObject (paths, fills,
>   strokes, gradients as shadings, clips, opacity, embedded rasters),
>   unsupported features counted by name; `EditSession::add_svg`, CLI
>   `add-svg`. Expected dependency `usvg` (Apache-2.0 OR MIT), to be
>   licence-classified per dependency. Decision `186` reserved if needed.
> - **`Pass 446.0`** (QUEUED, not started) — `G094`: EMF import as
>   vector content — EMF records → Form XObject (paths, pens, brushes,
>   world transform, clips, `STRETCHDIBITS`, text as outlines or a
>   substituted face), skipped records counted by name; EMF+ may be
>   refused by name in a first cut.

> ★★★★★★★★★★★★★★★★★★★★★★★★★★★ **OPERATOR RULING, 2026-10-02 (880th
> filing) — QUESTION `(cj)` ANSWERED: TESSERACT WILL BE PDFCER'S OWN
> BUILD.** Ken, verbatim: *"tesseract will be our own build."* The stock
> Windows Tesseract builds carry LGPL DLLs only because of `libcurl`,
> `libarchive`, ScrollView and the training tools — none used by pdfcer,
> which feeds Tesseract the page on stdin. pdfcer's own build
> (`tools/tesseract/build-tesseract.py`: tesseract 5.5.2, Leptonica
> 1.87.0, curl/archive/graphics disabled, static, imports only
> `KERNEL32.dll`, every linked library permissive) carries the same
> engine and tessdata, so the LGPL question does not arise. See *Open
> operator questions*, below, for the full ruling.
>
> - **`Pass 442.1`** (packaging split) — no longer waiting on `(cj)`;
>   the Tesseract add-on zip now waits only on `Pass 442.3` shipping
>   (IN PROGRESS). `ocrs`/`ocrcer` were already unblocked (879th filing).

> ★★★★★★★★★★★★★★★★★★★★★★★★★★★ **OPERATOR RULING, 2026-10-02 (879th
> filing) — PROGRAM-TYPE OCR ADD-ONS RULED IN; `Pass 442.1` PARTLY
> UNBLOCKED; TWO NEW PASSES FILED.** Ken, verbatim: *"why does tesseract
> end up needing to be installed by hand? Can we make it work by it being
> in a single folder like the others? ... It should still be able to be
> set up where if an ocr model exists in the ocr folder then it shows in
> our drop down options of models we can run in pdfcer-gui. ocrs can also
> ship as a separate add-on zip."* Answers open questions `(ch)` (program
> add-ons ruled in, scoped to OCR engines — decision 184, `R262`) and
> `(ci)` (a separate add-on zip for CC-BY-SA-4.0 weights is acceptable;
> does not resolve the separate `(bl)`) — see *Open operator questions*
> for both rulings in full. New question `(cj)`: which Tesseract build,
> and are its LGPL DLLs acceptable in a published zip.
>
> - **`Pass 442.1`** (packaging split) — **UNBLOCKED for `ocrs`/`ocrcer`**;
>   Tesseract's zip still waits on `Pass 442.3` shipping (the program-kind
>   mechanism) and on `(cj)` (which build).
> - **`Pass 442.3`** (NEW, IN PROGRESS) — program-type OCR add-ons: manifest
>   `kind = program`, one named executable, mandatory `sha256` over the
>   executable and every manifest-listed file, pdfcer runs only the
>   named executable; settings key `ocr_program_addons = refuse` for a
>   stricter mode that refuses all program add-ons; converts Tesseract
>   (`models/tesseract`, already one folder) from special-cased to
>   discovered; moves the subprocess runner out of `pdfcer-cli` into a
>   library `pdfcer-gui` can call (core itself still can't spawn
>   processes — wasm). Decision 184, `R262`.
> - **`Pass 442.4`** (NEW, queued after `442.3`) — `pdfcer-gui`'s model
>   drop-down lists every discovered OCR add-on (data and program kinds)
>   via `OcrModelDiscovery` (decision 182) plus `442.3`'s runner library.
>   GUI-side work; engine side is a channel notice to `pdfcer-gui`
>   describing the contract once `442.3` lands.
>
> `Pass 442.2` (PaddleOCR-VL) is unaffected, still the feasibility-spike
> engine Pass, decision 183 still reserved for it.

> ★★★★★★★★★★★★★★★★ **`Pass 440.0` SHIPPED, 2026-10-02 (878th filing),
> `716e616f`** — see *Shipped*, above. `G091`: the default 3D annotation
> poster is now rendered from the PRC model (`pdfcer-3d`'s `iso` view)
> when it meshes, else the named-reason placeholder. `G092`:
> `EditSession::set_3d_poster` replaces an existing 3D annotation's
> poster in one undo entry, `/AP /N` only. `pdfcer-core` now depends on
> `pdfcer-3d` behind its own default-on `3d` feature (decision 180,
> ceiling `178` → `180`; `179` stays released, unused). **`Pass 440.0` is
> now SHIPPED** — one item remains in the `G086`–`G092` family: `441.0`,
> below. `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 442.0` SHIPPED, 2026-10-02 (878th filing),
> `c31e502c`** — see *Shipped*, above. OCR models install as drop-in
> add-on folders: manifest `pdfcer-ocr-model.txt`, discovery over
> `models/` beside the exe then `ocr_folder =` settings lines then
> `--ocr-folder`, `--ocr-model NAME` selection, per-file `sha256`
> verification, `pdfcer ocr-models [--verify]`. Data only — targets an
> engine already compiled in (R13). Decision 182, ceiling `180` → `182`
> (see `Pass 441.0`, below, for the ledger's final position this
> session). **`Pass 442.0` is now SHIPPED** — `Pass 442.1` (packaging
> split, blocked on `(ch)`/`(ci)`) and `Pass 442.2` (PaddleOCR-VL engine,
> feasibility spike passed 877th filing, engine Pass not started) remain.
> `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 441.0` SHIPPED, 2026-10-02 (878th filing),
> `adcf9ff5`** — see *Shipped*, above. `G086`: `FormatRequest::style`
> gains a per-axis `StyleTarget` that takes bold/italic OFF within the
> run's own font family. `G087`: `GlyphProvenance` carries line width and
> render mode so `text_edit::synth::detect_at` tells synthetic bold from
> a genuinely outlined face by measurement, not by font-name pattern;
> also fixed a hairline-misread-as-bold threshold and a rotated-text
> slant divide-by-zero. Decision 181 (axis removal stays in-family;
> provenance-driven detection) recorded in `ARCHITECTURE.md` §12 only, no
> separate decision doc; fills `181` beneath the already-advanced ceiling
> `182` without moving it further — next free decision `183`. **`Pass
> 441.0` is now SHIPPED — the `G086`–`G092` family (876th filing) is now
> fully shipped.** `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 439.0` SHIPPED, 2026-10-02 (877th filing),
> `4d8ea504`** — see *Shipped*, above (cherry-pick of agent commit
> `07d88be2`). `G089`: an unsigned `/Sig` widget's appearance redraws on a
> border/colour edit like any other widget's; a signed field stays
> untouched. `G090`: opt-in `WidgetEdit::with_replace_foreign_appearance`
> rebuilds a foreign check box/radio's artwork, disclosed; default
> unchanged. Decision `179` reserved for this family was NOT used —
> reservation released, see `Pass 436.2` below for the ledger's final
> position. **`Pass 439.0` is now SHIPPED** — two items remain in the
> `G086`–`G092` family (876th filing): `440.0`, `441.0`. `gui [ ]` not
> wired.

> ★★★★★★★★★★★★★★★★ **`Pass 436.2` SHIPPED, 2026-10-02 (877th filing),
> `e37a02a7`+`422caf73`** — see *Shipped*, above. Replacement-face
> matching ladder (exact name → family/class → coverage → class-matched
> Standard-14 floor), shared by `430.1`/`431.0`/`436.0`; `436.0`'s retype
> floor is now class-matched rather than always Helvetica (amends
> decision 175). CLI `edit-text --fallback-font auto`; decision 178,
> ceiling `177` → `178`. Decision `179` (reserved for `Pass 439.0`,
> above) is released unused the same filing — next free stays `183`,
> since `180`–`182` remain reserved for `440.0`/`441.0`/`442.0`. **`Pass
> 436.2` is now SHIPPED** — one item remains in the `Pass 436.0`–`436.3`
> family (844th filing): `436.3` (gui settings screen, not filed yet).
> `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 442.2` FEASIBILITY SPIKE — PASS, 2026-10-02
> (877th filing)** — supersedes the "FEASIBILITY SPIKE IN PROGRESS …
> unproven" wording in the 876th-filing note below; `Pass 442.2` itself
> stays *Next up*, not shipped. `rten` 0.24 read the q8
> `onnx-community/PaddleOCR-VL-1.5-ONNX` graphs exactly against
> onnxruntime after three offline vision-graph rewrites (`docs/paddleocr-vl-feasibility.md`).
> ~2.5 s vision-encode per line, 70–85 ms/token; add-on folder ≈1.24 GB;
> weights/tokenizer/export all Apache-2.0, no licence blocker. Next step
> is an engine Pass, not another spike.

> ★★★★★★★★★★★★★★★★★★★★★★★★★★★ **SIX ITEMS ADDED 2026-10-02 (876th
> filing) — `Pass 439.0`–`Pass 442.2`. Three from `pdfcer-gui` feature
> requests `G086`–`G092` (`D:\Dev\FeatureRequests\pdfce_FeatureRequests\open\`);
> three from an operator direct request, verbatim: *"Can we also make it
> so that new OCR models are simple to install by just dropping a new
> folder with the configured model files under our existing OCR folder?
> ... we could just do this with all of the OCR models except the
> ordinary paddlepdf model which is the one we will include ... I want to
> try out the paddlepdf vision model."* Nothing has shipped for any of
> the six. Decisions `179`–`182` reserved, one per family below (decision
> ceiling unchanged at `177`; `178` was already next-free per the 875th
> filing's pointer and is not reassigned here); next free decision `183`.
> Two new open operator questions, `(ch)`/`(ci)`, added below (see *Open
> operator questions*); next free `(cj)`.**
>
> - **`Pass 439.0`** — `G089`: an unsigned `/Sig` widget's `/AP` `/N` is
>   rebuilt after a border/colour edit, like any other widget's; a signed
>   field stays untouched (signing freezes the appearance). `G090`: an
>   opt-in `WidgetEdit::with_replace_foreign_appearance` rebuilds another
>   producer's check-box/radio artwork, disclosed; default unchanged.
>   Decision `179` reserved if needed.
> - **`Pass 440.0`** — `G091`: the default 3D annotation poster is
>   rendered from the model when it meshes (PRC), else the placeholder;
>   the outcome names which. `G092`: `EditSession::set_3d_poster` replaces
>   an existing 3D annotation's poster, one undo entry. Decision `180`
>   reserved if needed.
> - **`Pass 441.0`** — `G086`: the style ladder gains a per-axis target
>   that takes bold/italic OFF, not only on. `G087`: `GlyphProvenance`
>   carries line width and render mode, so synthetic bold is
>   distinguishable from a genuinely outlined face. Decision `181`
>   reserved if needed.
> - **`Pass 442.0`** (IN PROGRESS) — OCR model add-on folders: a
>   per-folder manifest (name, engine, label, languages, version, licence,
>   optional per-file sha256); discovery over `models/*/` beside the exe,
>   plus repeatable `ocr_folder = PATH` settings lines, plus a repeatable
>   `--ocr-folder`; `--ocr-model <name>` and a new `ocr-models` listing
>   subcommand; a core discovery API for the GUI. Uninstall = delete the
>   folder. A folder supplies DATA only, targeting an engine already
>   compiled into pdfcer. Decision `182` reserved if needed.
> - **`Pass 442.1`** (QUEUED, after `442.0`) — packaging: the portable
>   folder ships ONLY the ordinary PaddleOCR (PP-OCR) model; `ocrcer`,
>   `ocrs` and `tesseract` each become a separate add-on zip release
>   asset (one folder per zip, manifest + `PROVENANCE.md` + `LICENSE`),
>   built by tooling and attached by `gh-release`. Two new open questions
>   below: `(ch)` (Tesseract executes a user-installed binary — touches
>   R13/decision 061) and `(ci)` (ocrs weights are CC-BY-SA-4.0 — does a
>   separate add-on zip resolve open question `(bl)`?). Model files
>   themselves are data and not R13-gated (line ~26620 below).
> - **`Pass 442.2`** (FEASIBILITY SPIKE IN PROGRESS) — PaddleOCR-VL
>   engine: compiled into pdfcer, weights as an add-on folder, never in
>   the portable package. Weights licence must be verified before any
>   work beyond the spike. Feasibility on `rten` is unproven: a VLM with
>   an autoregressive decoder at 0.9B scale. Supersedes the earlier note
>   that nothing would be filed until Ken said so — he has now said so.

> ★★★★★★★★★★★★★★★★ **`Pass 430.1` FULLY SHIPPED, 2026-10-02 (874th
> filing), `cb1c7263`** — see *Shipped*, above. Composite `/Type0`/
> `CIDFontType2` subset augmentation, same route as the already-shipped
> simple-TrueType case (decision 177, amends decision 173 §6). **`Pass
> 430.1` is now FULLY SHIPPED — one item remains in the `G073`–`G081`
> family: `430.3` (route B, symbolic fonts), now the head of that
> family.** Incidental: a `post`-table name-index crash fixed
> (`6d903feb`), pre-existing on rendering, not only editing. `gui [ ]`
> not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 436.0` SHIPPED, 2026-10-02 (873rd filing),
> `a032534b`+`f346a2ff`** — see *Shipped*, above. Opt-in disclosed
> workaround (`WorkaroundPolicy::Apply`) for a refused text edit — join,
> quote rewrite, else retype in the run's own font or a fallback face;
> CLI `edit-text --workaround`, also wired to `436.1`'s `workarounds =
> always` settings key; decision 175. **`Pass 436.0` is now SHIPPED** —
> two items remain in the `Pass 436.0`–`436.3` family (844th filing):
> `436.2` (matching ladder), `436.3` (gui settings screen, not filed
> yet). `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 436.1` SHIPPED, 2026-10-02 (872nd filing),
> `132f4523`** — see *Shipped*, above (cherry-pick of agent commit
> `7c925f44`). Portable settings file (`pdfcer-settings.txt`) + opt-in OS
> font-folder discovery, CLI only; decision 176. **`Pass 436.1` is now
> SHIPPED** — three items remain in the `Pass 436.0`–`436.3` family (844th
> filing): `436.0` (retype workaround, reported in progress in parallel —
> not independently verified, no shell this filing), `436.2` (matching
> ladder), `436.3` (gui settings screen, not filed yet). `gui [ ]` not
> wired.

> ★★★★★★★★★★★★★★★★ **`Pass 433.0` SHIPPED, 2026-10-02 (868th filing),
> `50c34f42`+`ff0f93a9`** — see *Shipped*, above (cherry-pick of agent
> commits `a03adc2e`+`6a93d2d6`). `edit_block_text`/`edit_block_text_preview`
> (`G076`): replace a block's whole text and re-wrap it as one all-or-nothing
> edit, one undo entry; new `block_at_point(page, x, y)` locates a block by
> point. Report gives lines before/after, overflow, objects emptied, glyphs
> added, font substitution, `marked_content_removed`; every unencodable
> character named. CLI `edit-block-text [--at X,Y]`. **`Pass 433.0` is now
> SHIPPED** — two items remain in the `G073`–`G081` family: `430.1`
> (composite subset augmentation, decision 173), `430.3` (route B).
> `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 431.0` SHIPPED, 2026-10-02 (867th filing),
> `a74f6147`** — see *Shipped*, above (cherry-pick of agent commit
> `adf332bc`). Fallback face for unencodable characters (`G078`): a
> character the run's font can't encode is set in a fallback face via a
> split `Tf` switch at the run's own size/baseline, font restored after;
> preview agrees glyph-for-glyph, one undo entry; a form-XObject run gets
> the fallback in the form's own `/Resources`. CLI
> `edit-text --fallback-font`/`--fallback-font-file`,
> `run-repertoire --fallback-font`. **`Pass 431.0` is now SHIPPED** —
> three items remain in the `G073`–`G081` family: `430.1` (composite
> subset augmentation, decision 173), `430.3` (route B), `433.0` (now
> unblocked). `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 432.0` SHIPPED, 2026-10-02 (865th filing),
> `91e6b04a`+`87eb5bb5`+`223884c4`** — see *Shipped*, above. Reflow fidelity
> (`G079`): Chrome-style composite (Identity-H) and multi-font/multi-resource
> blocks reflow instead of refusing, each glyph keeping its own font
> resource, size, text-state and colour, intra-word kerning kept as source
> `TJ`; a `Tw`/`Tc`-justified paragraph re-justifies, last line ragged; a
> hanging-indent list item (`BlockKind::ListItem`) re-wraps with its marker
> alone on the first line. Anything not preserved refuses by name. **`Pass
> 432.0` is now SHIPPED, out of order** — four items remain in the
> `G073`–`G081` family: `430.1` (composite subset augmentation, decision
> 173), `430.3` (route B), `431.0`, `433.0` (now unblocked — its `428`/
> `430`/`432` dependencies are all shipped). `gui [ ]` not wired.

> ★★★★★★★★★★★★★★★★ **`Pass 434.0` SHIPPED, 2026-10-02 (863rd filing),
> `c8abb4e4`** — see *Shipped*, above (cherry-pick of agent commit
> `91915cd1`). Cell-aware block model: `BlockKind::TableCell`, `CellRegion`,
> `detect_cell_regions`, `recognize_with_cells`; reflow/navigation respect
> cells; CLI `inspect --text-blocks`/`--reflow-preview`/`reflow`. **`Pass
> 434.0` is now SHIPPED, out of order — five items remain in the
> `G073`–`G081` family: `430.1` (composite subset augmentation, decision
> 173), `430.3` (route B), `431.0`, `432.0` (reported in progress by the
> dispatching engineer, not independently verified — no shell this
> filing), `433.0`.** `gui [ ]` not wired.
>
> ★★★★★★★★★★★★★★★★ **`Pass 430.1` TEST FOLLOW-ON, 2026-10-02 (863rd
> filing), `20892f99`** — see *Shipped*, above (appended to the sibling-
> slice entry). Test-only: pins that the caret's pinned repertoire query
> (empty `find`, pinned span) also sees a sibling font under
> `with_sibling_fonts`. **`Pass 430.1` STAYS OPEN** — composite subset
> augmentation unchanged.
>
> ★★★★★★★★★★★★★★★★ **`Pass 435.0` SHIPPED, 2026-10-02 (862nd filing),
> `eceff33b`** — see *Shipped*, above (cherry-pick of agent commit
> `6e8605c0`). Hand-signature content tag: `/pdfc_HandSig` marked content,
> `hand_signatures(page)` reader, `--hand-signature` on `annotate`/
> `add-text`/`add-image` plus `list-hand-signatures`. **`Pass 435.0` is now
> COMPLETE, shipped out of order.** `gui [ ]` not wired.
>
> ★★★★★★★★★★★★★★★★ **`Pass 430.1` SIBLING SLICE SHIPPED, 2026-10-02
> (862nd filing), `6f07ed6e`** — see *Shipped*, above. Decision 174: a
> replacement the run's font refuses may now be set in a same-face sibling
> `/Font` resource already on the page (content-stream only, no font
> object written), disclosed, opt-in `EditOptions::sibling_fonts`. CLI
> `edit-text --sibling-fonts`. **`Pass 430.1` STAYS OPEN** — composite
> (`Type0`/`CIDFontType2`) subset augmentation (decision 173) is still
> owed. `430.3` unchanged.

> ★★★★★★★★★★★★★★★★ **`Pass 437.0` SHIPPED, 2026-10-01 (860th filing),
> `3affd3db`** — see *Shipped*, above. `TextEditPreview` now carries
> `rewritten: Option<(Range<usize>, String)>`, the byte range of `find`
> a narrowed multi-operator match actually rewrote, pinned against
> `narrow_span` by test. `core [x]` / `cli n/a` / `gui [ ]` — not yet
> consumed; reply written to the FeatureRequests channel. **`Pass 437.0`
> is now COMPLETE.**
>
> **Note, unchanged, no Pass ID** — `pdfcer-gui`'s
> `note_G075_rental_form_commits_32_of_32_at_dd5747d1.md` confirms
> `Pass 430.2` closed the composite-subset refusal on the operator's
> Word-form test (32 of 32 edits now commit). `G075(b)` (`Pass 430.1`)
> is still wanted.

> ★★★★★★★★★★★★★★★★ **`Pass 430.1` SLICE 2B PARTIALLY SHIPPED, 2026-10-01
> (860th filing), `f54c8957`** — see *Shipped*, above. Core and the CLI
> now wire the slice-1 program surgery: `EditOptions::with_subset_augment`,
> `SubsetAugmenter`, descriptor/stream rewrite, disclosure, and
> `pdfcer edit-text --augment-subset`. **`Pass 430.1` STAYS OPEN** —
> `edit_text_preview`/`run_repertoire_with` awareness of augmentation and
> composite fonts are still owed. `430.3` unchanged.

> ★★★★★★★★★★★★★★★★ **`Pass 430.1` SLICE 1 PARTIALLY SHIPPED, 2026-10-01
> (857th filing), `dd5747d1`+`9990e435`** — see *Shipped*, above.
> `pdfcer-render` gained `font::augment::append_glyphs`: program surgery
> that appends an installed face's glyphs into a new TrueType program, a
> byte-superset of the subset's own, re-verified by `R260` before
> return. **`Pass 430.1` STAYS OPEN** — identity checks I1–I7, core
> `EditOptions`/`SubsetAugmenter` wiring, descriptor/stream rewrite,
> disclosure, CLI and `docs/core-api` are still owed; this slice has no
> core/CLI/GUI caller yet. `430.3` unchanged.

> ★★★★★★★★★★★★★★★★ **`Pass 430.2` SLICE 3 SHIPPED, 2026-10-01 (856th
> filing), `6024dd31`** — see *Shipped*, above. Decision 172 route A now
> also reaches a glyph by the program's `post`-table name when its cmap
> doesn't, disclosed as an inference. **`Pass 430.2` is now FULLY
> SHIPPED** (slice 1 `ca3c24ba` + slice 2 `576ac26b` + slice 3
> `6024dd31`); symbolic fonts stay uncovered (`Pass 430.3`, route B).
> **`Pass 430.1` is now the head of *Next up*** (decision 173, unblocked
> at the 853rd filing, implementation-ready); `430.3` follows it.

> ★★★★★★★★★★★★★★★★ **`Pass 430.2` SLICE 2 PARTIALLY SHIPPED, 2026-10-01
> (855th filing), `576ac26b`** — see *Shipped*, above. Decision 172 route
> A now also types an unshown glyph into a `/Type0`/Identity-H
> `CIDFontType2` subset (via `/ToUnicode` or the program's own cmap),
> widening `/W` and extending `/ToUnicode` as needed, refusing by name on
> conflict or any shared structure. **`Pass 430.2` STAYS OPEN** —
> post-name glyph lookup labelled as inference is still owed.
> `430.1`/`430.3` unchanged.

> ★★★★★★★★★★★★★★★★ **`Pass 430.2` SLICE 1 PARTIALLY SHIPPED, 2026-10-01
> (854th filing), `ca3c24ba`** — see *Shipped*, above. Decision 172 route
> A now also allocates an unused code via a `/Differences` entry for a
> character the resolved encoding can't address, naming it after the
> character; `/Widths`/`/ToUnicode` extended the same way `430.0` does.
> **`Pass 430.2` STAYS OPEN** — composite Identity-H and post-name glyph
> lookup labelled as inference are still owed. `430.1`/`430.3` unchanged.

> ★★★★★★★★★★★★★★★★ **`Pass 430.0` SLICE 3 SHIPPED, 2026-10-01 (852nd
> filing), `e3726990`** — see top of *Shipped*. Decision 172 route A now
> extends a subset's `/ToUnicode` CMap too (a `bfchar` entry per added
> code), refusing by name on a conflicting or possibly-shared map.
> **`Pass 430.0` is now FULLY SHIPPED — route A's first slice is
> COMPLETE.** `430.1`–`430.3` remain in the `G073`–`G081` family; the
> family item count is unchanged (430 stays open, now carried entirely
> by its three remaining sub-IDs).

> ★★★★★★★★★★★★★★★★ **`Pass 430.0` SLICE 2 PARTIALLY SHIPPED, 2026-10-01
> (851st filing), `fc94ab61`** — see top of *Shipped*. The `R-INV-1`
> subset-floor refusal now names EVERY character route A could not add,
> each with its own reason, in typed order ("Also refused: U+XXXX 'c'
> (code N): reason"); a font-wide reason is reported once. **`Pass 430.0`
> STAYS OPEN and remains the head of *Next up*** — only the `/ToUnicode`
> extension is left owed; `430.1`–`430.3` below unchanged.

> ★★★★★★★★★★★★★★★★ **`Pass 430.0` SLICE 1 PARTIALLY SHIPPED, 2026-10-01
> (850th filing), `f63293c6`** — see top of *Shipped*. Simple nonsymbolic
> `/TrueType`, named WinAnsi/MacRoman encoding, no `/ToUnicode`: a
> character the font program outlines but the resolved encoding never
> routed to a shown code is added via `/Widths` extension from `hmtx`,
> gated on a document-wide unused-code scan that must prove the code
> unused everywhere the dict is reached; refuses by name otherwise. New
> `EditOptions::with_embedded_glyphs` supplies the `pdfcer-render` reader
> PER EDIT, not a session-wide setter as this Pass's own bullet below
> originally described (corrected in place there). New verb
> `run_repertoire_with`. **`Pass 430.0` STAYS OPEN and remains the head of
> *Next up*** — `/ToUnicode` extension and the remaining per-character
> refusal-reason surface (`G075` c) are still owed; `430.1`–`430.3` below
> unchanged.

> ★★★★★★★★★★★★★★★★ **`Pass 429.0` FULLY SHIPPED, 2026-10-01 (848th
> filing), `49cb9dd4`** — see top of *Shipped*. Closes the core half:
> permission-gated edit guards per ISO 32000-2 Table 22, signing an
> AES-encrypted document, `docs/core-api`, the `--open-password` CLI
> exposure, the `G077` reply. The model half shipped PARTIAL at the
> 847th filing (`42b0a25b`). **`Pass 430.0` is now the head of *Next
> up* — six items remain in the `G073`–`G081` family.** Open, not
> owed: whether W14 forbids an RC4 *append* (undecided); the RC4
> refusal message's stale "open with the owner password" clause; a
> spec-RAG correction to the signature-`/Contents` exemption, in
> progress by `pdfcer-spec-librarian`.

> ★★★★★★★★★★★★★★★★ **`Pass 429.0` PARTIALLY SHIPPED (model half),
> 2026-10-01 (847th filing), `42b0a25b`** — see top of *Shipped*
> (`Pass 429.0`, PARTIAL). **`Pass 429.0` stays OPEN and remains the
> head of *Next up*** — the core half (permission-gated edit guards,
> the sign-on-an-encrypted-document interaction, `docs/core-api`,
> CLI/GUI exposure, the `G077` reply) is still owed. The family item
> count below is unchanged.

> ★★★★★★★★★★★★★★★★ **`Pass 428.0` SHIPPED, 2026-10-01 (845th filing),
> `f23dc873`** — see top of *Shipped*. **`Pass 429.0` is now the head of
> *Next up* — seven items remain in the `G073`–`G081` family.**

> ★★★★★★★★★★★★★★★★★★★★★★★★★★★ **FOUR ITEMS ADDED 2026-10-01 (844th
> filing) — `Pass 436.0`–`Pass 436.3`, operator direct request (verbatim:
> *"are we able to make it so there are ways to edit text in all cases even
> if it involves work arounds the user accepts?"* and *"a default user
> setting to always enable workarounds and access the OSes default fonts
> folders and add folders to also search for appropriate replacement
> fonts."*). Builds on `430.x`/`431.0` below — those already cover
> character-level fallback (`G075`/`G078`); these add the structural
> workaround, the opt-in policy + font folders, and the matching ladder.**
>
> - **`Pass 436.0` (core)** — opt-in workaround for a refused text edit.
>   `EditOptions` gains a workaround policy (default: refuse, naming the
>   workaround on offer per `UnsupportedCause`, per `Pass 427.0`). Exact fix
>   where one exists (cross-text-object join = `428.0`; rewrite `'`/`"` as
>   `T*`+`Tj`); otherwise "retype": redaction-grade removal of the run's
>   show operators, replacement reset at the run's origin/size/colour/
>   spacing, in the run's own font if it can encode the text, else a
>   fallback face (`431.0`). One undo entry, disclosed (rule 4). No
>   workaround for `ReferenceXObject`/`OpiProxy`/`ObjectNumbersExhausted`/
>   `CommitFailed`/`StateNotRestorable` — nothing an edit would reach.
> - **`Pass 436.1` (cli)** — a portable settings file + OS font-folder
>   discovery, opt-in. Settings file beside the executable, `--settings
>   PATH`/`--no-settings`; keys `workarounds always|offer`, `system_fonts
>   on|off`, extra font folders. One stderr line names an active settings
>   file and what it enabled (batch determinism — a forgotten file must not
>   silently change output). Per-OS default folders (Windows/macOS/Linux),
>   recursive, depth-guarded; the CLI reads the bytes and hands them to
>   core — core stays filesystem-free, the existing boundary (same shape as
>   decision 135's shell/core fetch split), not a new one. Amends the
>   documented "no system fonts are discovered" default by opt-in only; the
>   no-settings-file default is unchanged.
> - **`Pass 436.2` (core)** — replacement-font matching ladder, shared by
>   `430.1`/`431.0`/`436.0`. Exact PostScript name (subset tag stripped) →
>   same family + `FontDescriptor` class (serif/fixed/italic,
>   weight/stem/stretch) → coverage of the characters actually needed →
>   bundled Standard-14 substitute. Pick and source file disclosed. A face
>   whose `OS/2 fsType` forbids embedding is skipped and the skip
>   disclosed; no override offered (a licensing call, recorded as such —
>   not an open question).
> - **`Pass 436.3` (gui)** — settings screen for the same three settings
>   plus a "use workaround" action on a refusal. Request to `pdfcer-gui`'s
>   FeatureRequests channel once `436.0`/`436.1` land — not filed yet.

> ★★★★★★★★★★★★★★★★ **`Pass 427.0` SHIPPED, 2026-10-01 (844th filing),
> `515e7d48`** — see top of *Shipped*. `UnsupportedCause` replaces the
> `String` payload on `EditError`/`ReflowApplyError`/`AddTextError`; adds
> the `/WMode 1`/Identity-V vertical-writing guard, `EditError::NoMatch`
> reasons and `edit_capability`. **`Pass 428.0` is now the head of *Next
> up* — eight items remain in the `G073`–`G081` family.**

> ★★★★★★★★★★★★★★★★★★★★★★★★★★ **NINE ITEMS ADDED 2026-10-01 (843rd
> filing) — `Pass 427.0`–`Pass 435.0`, from `pdfcer-gui` feature requests
> `G073`–`G081` (`D:\Dev\FeatureRequests\pdfce_FeatureRequests\open\`).
> Nothing has shipped for any of the nine. `Pass 427.0` is now the head of
> *Next up*; order below is ship order (`427` is the foundation the other
> eight build on).**
>
> - **`Pass 427.0`** — text-edit refusals as data (`G081`). Replaces
>   `Unsupported(String)` on `EditError`/`ReflowApplyError`/`AddTextError`
>   with a `#[non_exhaustive]` cause enum (`NoSuchText`/`SpansTextObjects`/
>   `StalePin`/`InsideAnnotationAppearance`/`InsideFormXObject`, `Display`
>   kept for the CLI); refuses `/WMode 1`/Identity-V vertical runs by name in
>   `edit_text`, its preview, `run_repertoire` and `reflow_block` (today
>   nothing in `text_edit` reads `/WMode` — silently wrong output); adds
>   `edit_capability(page, pinned_span)`. Foundation for `428`–`434`.
> - **`Pass 428.0`** — a pinned `edit_text` match continues across text-
>   object boundaries on the same baseline/font/size (`G074`), only `q`/`Q`/
>   `BDC`/`BMC`/`EMC` and appearance-neutral `gs` ops allowed between `ET`
>   and the next `BT`; replacement lands in the first run, the rest emptied,
>   every `BT`/`ET`/`q`/`Q`/`BDC`/`EMC` kept balanced, emptied objects
>   disclosed; optional font-seam crossing (Type0 Identity-H beside a simple
>   TrueType sharing a `/BaseFont` stem); one undo entry. Today `ET` ends the
>   join — measured 22/22 real Word lines refused.
> - **`Pass 429.0`** — edit an encrypted document the supplied password
>   permits (`G077`). Keeps the file key after open (today dropped at the
>   end of `decrypt_in_place`); an incremental encrypting writer for the
>   existing handler (RC4/AES-128 per-object keys, AES-256 R5/R6 file key)
>   leaving `/Encrypt` and `/ID[0]` unchanged; permission-gated edit guards
>   refusing by named `/P` bit (owner, or user with bit 4), plus a
>   permissions query. ~99 guard sites today test only "is this encrypted at
>   all". Large — may split.
>   **★ PARTIALLY SHIPPED 2026-10-01 (847th filing), `42b0a25b`** — the
>   incremental-encrypting-writer half, for AES-128/256 only (RC4 append
>   refused by name, `WriteError::Rc4AppendRefused`); see *Shipped*,
>   above. **Still owed, keeping this Pass open:** the permission-gated
>   edit guards + permissions query, the sign-on-an-encrypted-document
>   interaction, `docs/core-api`, CLI/GUI exposure, the `G077` reply.
>   **Open question for the operator:** standing rule W14 reads as
>   forbidding an RC4 *append* too, same as it forbids RC4 authoring on
>   a fresh encrypt — not yet confirmed either way. A possible resolution
>   is a `SaveOptions` knob that preserves RC4 on append, defaulting to
>   `Refuse`.
>   **★ FULLY SHIPPED 2026-10-01 (848th filing), `49cb9dd4`** — the core
>   half: every `EditSession` edit verb gated via
>   `encryption_gate::forbids`/`DocumentEncryption::grants(bit)` (owner
>   always; user per Table 22 bit), signing an AES-encrypted document
>   works, `docs/core-api` updated, reached via the existing
>   `--open-password` flag. Nothing remains owed in this item — the W14
>   question above stays open as a separate operator decision, not a
>   gap in this Pass.
> - **`Pass 430.0`** — SPLIT 2026-10-01 (849th filing, decision 172) into
>   `430.0`/`430.2`/`430.3` below, `430.0` kept as the head. Decision 172
>   ("an existing embedded-subset font dictionary may be extended by
>   addition only," amending decision 021/`R107`, new standing rule `R259`)
>   resolves the `R107` conflict the original wording flagged as needing
>   reconciliation. Route A, first slice (decision 172): a simple
>   nonsymbolic TrueType font whose resolved encoding already has a code
>   for the character and whose program `(3,1)` cmap maps it to a glyph
>   with an outline; the code must be unused everywhere the font dict is
>   reached (document-wide scan over every surface that reaches it;
>   unprovable → refuse with reason, for now); copy-on-write `/Widths`
>   extension (`/FirstChar`/`/LastChar` gap filled with `/MissingWidth`)
>   and `/ToUnicode` extension when present; per-character accept/refuse
>   reasons in `run_repertoire` and `edit_text` (`G075` c); `EditReport` +
>   CLI disclosure per added character. Program reading done in
>   `pdfcer-render` (skrifa) behind a core trait the shell installs on the
>   session (`R21`).
>   **★ SLICE 1 SHIPPED 2026-10-01 (850th filing), `f63293c6`** — the
>   route-A first slice above: `EditOptions::with_embedded_glyphs`
>   supplies the reader PER EDIT, not a session-wide setter as the
>   paragraph above describes (that wording stands as history of the
>   original plan, corrected here). `/ToUnicode` extension and the
>   per-character refusal-reason surface are **not** in this slice — both
>   still owed, keeping `Pass 430.0` open and the head of *Next up*. See
>   *Shipped*, above, for the full accounting.
>   **★ SLICE 2 SHIPPED 2026-10-01 (851st filing), `fc94ab61`** — the
>   per-character refusal-reason surface (`G075` c): every character route
>   A could not add is named with its own reason, typed order, font-wide
>   reasons reported once. **Only `/ToUnicode` extension is left owed,**
>   keeping `Pass 430.0` open and the head of *Next up*. See *Shipped*,
>   above, for the full accounting.
>   **★ SLICE 3 SHIPPED 2026-10-01 (852nd filing), `e3726990`** — extends
>   decision 172 route A to a subset carrying a single-byte `/ToUnicode`
>   CMap: a `bfchar` entry per added code, refused by name on conflict or
>   a possibly-shared map. **`Pass 430.0` is now FULLY SHIPPED; nothing
>   remains owed under this sub-ID.** `430.1`–`430.3` stay unstarted. See
>   *Shipped*, above, for the full accounting.
> - **`Pass 430.1`** — augment the subset from a same-PostScript-name face
>   the shell supplies as bytes (`G075` b) — core never discovers system
>   fonts itself (`font_embed_missing.rs` policy); disclosed, opt-in
>   `EditOptions` flag; refuses on metric mismatch. **Unlike `430.0`/
>   `430.2`/`430.3`, this one changes font PROGRAM bytes — needs its own
>   decision record before code (decision 172 §7).**
>   **★ UNBLOCKED 2026-10-01 (853rd filing, decision 173, `03d68447`).**
>   Acceptance criteria, from the record: opt-in
>   `EditOptions::with_subset_augment(SubsetAugment)` (default `None`);
>   all seven identity checks pass (I1–I7 — name/tag match, `glyf`
>   flavour, `R109` on both carriers, `unitsPerEm` equal, flattened
>   outline+`hmtx` equal per shared glyph, at least one non-empty outline
>   compared, face maps the character) before a new `FontFile2` +
>   `FontDescriptor` + tag is written and the old stream/descriptor left
>   untouched; any failed check refuses by name (not a weaker match) and
>   falls through to `431.0`; one `EditReport`/CLI disclosure entry per
>   augmented font naming the source face, glyph count and hinting
>   disposition; the augmented program is re-parsed and verified a strict
>   superset (`R260`) before commit, never skipped. Two open items for
>   Ken, default-answered until then — see *Open operator questions*
>   `(cg)` (new) and the existing `(r)`.
>   **★ SLICE 1 SHIPPED 2026-10-01 (857th filing, `dd5747d1`+`9990e435`).**
>   `pdfcer-render`'s `font::augment::append_glyphs` (`pub(crate)`) does
>   the program surgery — appends an installed face's glyphs (fresh GIDs
>   for composite components) into a new TrueType program that is a
>   strict superset of the subset's own, re-verified by `R260` before
>   return. No core caller yet: identity checks I1–I7,
>   `EditOptions`/`SubsetAugmenter` wiring, descriptor/stream rewrite +
>   subset tag, disclosure, CLI and `docs/core-api` all remain, keeping
>   `Pass 430.1` open. See *Shipped*, above, for the full accounting.
> - **`Pass 430.2`** (new, split from `430.0`) — route A, rest (decision
>   172): code allocation via `/Differences` (keeping `/BaseEncoding`),
>   composite Identity-H (`/W`, `/ToUnicode`), post-name glyph lookup
>   labelled as inference.
>   **★ SLICE 1 SHIPPED 2026-10-01 (854th filing), `ca3c24ba`** — the
>   `/Differences` code-allocation piece above: an unused WinAnsi/MacRoman
>   code (control codes last, never `0`/`9`/`10`/`13`/`32`) is named after
>   the character and written into an inline `/Encoding` dict;
>   `/Widths`/`/ToUnicode` extended as in `430.0`. Composite Identity-H and
>   post-name glyph lookup are **not** in this slice — both still owed,
>   keeping `Pass 430.2` open. See *Shipped*, above, for the full
>   accounting.
>   **★ SLICE 2 SHIPPED 2026-10-01 (855th filing), `576ac26b`** — the
>   composite Identity-H/`CIDFontType2` piece above: typed via
>   `/ToUnicode` or the program's own cmap, `/W`/`/ToUnicode` extended,
>   refused by name on conflict or any shared structure. Post-name glyph
>   lookup is **not** in this slice — still owed, keeping `Pass 430.2`
>   open. See *Shipped*, above, for the full accounting.
>   **★ SLICE 3 SHIPPED 2026-10-01 (856th filing), `6024dd31`** — the
>   post-name glyph-lookup piece above: when the program's cmap doesn't
>   reach a typed character, its glyph is looked up by `post`-table name
>   (ISO 32000-2 §9.6.6.4 last resort), disclosed as an inference.
>   **`Pass 430.2` is now FULLY SHIPPED; nothing remains owed under this
>   sub-ID.** Symbolic fonts stay uncovered — `Pass 430.3`, below. See
>   *Shipped*, above, for the full accounting.
> - **`Pass 430.3`** (new, split from `430.0`) — route B fallback
>   (decision 172): sibling `/Type0` + `/CIDFontType2` dictionary reusing
>   the same `FontFile2` by GID via `/CIDToGIDMap`, for every guard
>   decision 172 §4 lists, plus an `EditOptions` override (force B /
>   refuse); Acrobat Reader render check; PDF/A-1 `/CIDSet`.
>   **★ SHIPPED 2026-10-02 (892nd filing), `ae6860f8`** (decision 187) —
>   ships as scoped, plus the `cmap`-under-a-CIDFont rule decision 187
>   adds. **`Pass 430.3` is now SHIPPED — the `G075(a/c)` family
>   (`430.0`/`430.2`/`430.3`) is now COMPLETE.** See *Shipped*, above,
>   for the full accounting.
> - **`Pass 431.0`** — `EditOptions::fallback` (`G078`): a character the run
>   cannot encode is set in a fallback face (split show op, `Tf` switch at
>   the run's size/baseline), preview agrees glyph-for-glyph, report names
>   each fallback character, one undo entry.
>   **★ SHIPPED 2026-10-02 (867th filing), `a74f6147`** (cherry-pick of
>   agent commit `adf332bc`) — ships as scoped above. **`Pass 431.0` is now
>   SHIPPED.** See *Shipped*, above, for the full accounting.
> - **`Pass 432.0`** — reflow fidelity (`G079`): multi-resource and
>   composite (Chrome Identity-H) blocks, per-word state carried, `TJ`
>   kerning kept, list items (`BlockKind::ListItem` with hanging indent),
>   justified (`Tw`/`Tc`) blocks re-justify; anything not preserved refuses
>   by name rather than reflowing wrong.
>   **★ SHIPPED 2026-10-02 (865th filing), `91e6b04a`+`87eb5bb5`+
>   `223884c4`** — all three pieces ship as scoped. Still open: no new pair
>   kerning, mixed text-matrix scales refused rather than preserved, a
>   nested deeper list item recognised as a separate item, the space glyph
>   after a marker not re-shown. **`Pass 432.0` is now SHIPPED**, out of
>   order ahead of `431.0`/`433.0`. See *Shipped*, above, for the full
>   accounting.
> - **`Pass 433.0`** — `edit_block_text` + `edit_block_text_preview`
>   (`G076`): replace a block's text and re-wrap it as one all-or-nothing
>   edit, one undo entry, reports lines before/after and overflow. Depends
>   on `428`/`430`/`432`.
>   **★ SHIPPED 2026-10-02 (868th filing), `50c34f42`+`ff0f93a9`** (cherry-
>   pick of agent commits `a03adc2e`+`6a93d2d6`) — ships as scoped above,
>   plus a new `block_at_point(page, x, y)` locator not originally named.
>   **`Pass 433.0` is now SHIPPED.** See *Shipped*, above, for the full
>   accounting.
> - **`Pass 434.0`** — cell-aware block model (`G080`): `BlockKind::TableCell`
>   from `table_detect`'s own cells; lines never join across cells;
>   `caret_up`/`caret_down` and reflow respect cells; confirm the column-
>   gutter rule against it.
>   **★ SHIPPED 2026-10-02 (863rd filing), `c8abb4e4`** (cherry-pick of
>   agent commit `91915cd1`) — `CellRegion`/`detect_cell_regions`/
>   `recognize_with_cells` ship as scoped; CLI via `inspect --text-blocks`/
>   `--reflow-preview`/`reflow`. **`Pass 434.0` is now SHIPPED**, out of
>   order ahead of `431.0`–`433.0`. See *Shipped*, above, for the full
>   accounting.
> - **`Pass 435.0`** — hand-signature content tag (`G073`): an option on
>   `add_markup_as_content`/`add_text`/`add_image` wraps output in private
>   marked content (`` /pdfcerHandSig <</Field (name)>> BDC … EMC ``,
>   §14.6), plus a reader `hand_signatures(page)` reporting only marks still
>   present in `/Contents`. Never touches `/Sig`, `/V` or a signature
>   dictionary. Generalises the existing `on_layer_if`/OCR-marker mechanism.
>   **★ SHIPPED 2026-10-02 (862nd filing), `eceff33b`** (cherry-pick of
>   agent commit `6e8605c0`) — the shipped tag is `` /pdfc_HandSig ``, not
>   `` /pdfcerHandSig `` as planned above; CLI exposure via
>   `--hand-signature FIELD` on `annotate --as-content`/`add-text`/
>   `add-image`, plus `list-hand-signatures`. **`Pass 435.0` is now
>   COMPLETE**, shipped out of order ahead of `431.0`–`434.0`. See
>   *Shipped*, above, for the full accounting.

> ★★★★★★★★★★★★★★★ **`Pass 421.16` SHIPPED, 2026-10-01 (842nd filing),
> `7d1a129f`** — see top of *Shipped*. Off-cycle (3D camera family, scoped
> in *Backlog*, not through this queue). **`Next up` still has no named
> head** (now superseded by the nine-item banner above).

> ★★★★★★★★★★★★★★★★★★★★★★★★ **`Pass 423.0` SHIPPED, 2026-09-30 (816th
> filing), `2804e522`** — see top of *Shipped*. `EditSession` gains
> `undo_kinds()`/`redo_kinds()` (newest-first `CommandKind` iterators) and
> `redo_depth()`, so a caller can read the whole undo/redo stack instead of
> only its top (`pdfcer-gui` request). Core-only; no CLI or GUI caller yet.
> **`Next up` still has no named head.**

> ★★★★★★★★★★★★★★★★★★★★★★★ **`Pass 422.0` SHIPPED, 2026-09-30 (816th
> filing), `c9dfd4e6`** — see top of *Shipped*. `DocTimestampReport`'s
> no-`/DSS` note and `paste_objects`'s widget-refusal message no longer
> name `pdfcer`'s own CLI verb (`pdfcer-gui` request); `pdfcer timestamp`
> now prints its own `pdfcer add-ltv` line instead. New standing rule
> `R258`. **`Next up` still has no named head.**

> ★★★★★★★★★★★★★★★★★★★★★★ **`Pass 421.2` SHIPPED, 2026-09-30 (815th
> filing), `21bd10be`/`c0815bd7`/`5c5be0d9`/`86cadd4d`** — see top of
> *Shipped*. Each PRC part now draws in its own model-tree colour
> (`Placement::colour`, resolved from the GraphicsContent chain) instead
> of `421.0`'s uniform grey; an opaque pass then a depth-tested
> translucent pass for glass. `21bd10be`'s own commit message says
> "Pass 421.1" by mistake — the ID is `421.2` (`421.1` is the separate
> GUI orbit rung). Also refutes the 814th filing's "stairs upside down"
> hypothesis (it's stepped "Glazed" panels rendering as glass) and
> confirms the roof tear persists. **Correction from
> `pdfcer-spec-librarian`: the School sample has no materials — its
> alpha 0.10 is the style-transparency path only; the material path
> (`materials[i-1]`, textured → base, diffuse + alpha) is implemented
> and unit-tested but unverified on a real file.** Off-cycle (scoped in
> *Backlog*, not through this queue). **`Next up` still has no named
> head.**

> ★★★★★★★★★★★★★★★★★★★★★ **`Pass 421.0` SHIPPED, 2026-09-30 (814th
> filing), `ac28b15b`** — see top of *Shipped*. Headless CPU render of a
> decoded/placed PRC model from a chosen camera to an RGBA/PNG image
> (Rung A, engine); CLI `3d-render`. No interactive orbit/pan/zoom yet —
> that's Rung B, `Pass 421.1`, in the separate `pdfcer-gui` project.
> Off-cycle (scoped in *Backlog*, not through this queue). **`Next up`
> still has no named head.**

> ★★★★★★★★★★★★★★★★★★★★ **`Pass 10.19` SHIPPED, 2026-09-30 (805th
> filing), `5abc210b`** — see top of *Shipped*. PAdES B-LTA: an archive
> `/DocTimeStamp` over the whole file on top of `Pass 10.18`'s `/DSS`;
> the verifier now checks an `ETSI.RFC3161` token in full instead of
> reporting it `Unverifiable`. Filed as the named candidate at the 791st
> filing's note, then shipped this filing. **`Next up` has no named
> head — the only remaining item in the `Pass 10.x` signing family is
> `Pass 10.6`'s `/Trust`-bitfield pin remainder.**

> ★★★★★★★★★★★★★★★★★★★ **`Pass 419.1` SHIPPED, 2026-09-30 (795th filing),
> `3b67fac1`** — see top of *Shipped*. Embed a supplied U3D/PRC model as a
> `/3D` annotation with a poster; second rung of the `Pass 419.x` Backlog
> bucket. Also fixed resizing a pdfcer-embedded 3D annotation, previously
> refused by default. Off-cycle (scoped in *Backlog*, not through this
> queue). **`Next up` still has no named head.**

> ★★★★★★★★★★★★★★★★★★ **`Pass 419.0` SHIPPED, 2026-09-30 (794th filing),
> `cc71aad0`** — see top of *Shipped*. List/extract embedded 3D models
> (U3D/PRC), first rung of the `Pass 419.x` Backlog bucket. Off-cycle
> (scoped in *Backlog*, not through this queue). **`Next up` still has no
> named head.**

> ★★★★★★★★★★★★★★★★★ **`Pass 10.18` SHIPPED, 2026-09-30 (791st filing),
> `3a488056`** — see top of *Shipped*. PAdES B-LT: embed supplied
> validation material (certs/CRLs/OCSP) into `/DSS` as an incremental
> update — the writer counterpart to `Pass 10.16`/`Pass 10.17`'s
> validators. Filed as head (790th filing), then shipped same day.
> **`Next up` has no named head — the next candidates are the B-LTA
> document time-stamp (needs `Pass 10.18` plus an archive
> `/DocTimeStamp`) and `Pass 10.6`'s remainder (the `/Trust`-bitfield
> pin; the DSS VRI hash setting is moot, §6.3 req v)).**

> ★★★★★★★★★★★★★★★★ **`Pass 10.17` SHIPPED, 2026-09-30 (787th filing),
> `3e0bc4a5`** — see top of *Shipped*. OCSP half of `Pass 10.6`'s routes
> 1–2 (embedded DSS/LTV + shell-supplied); CRL half shipped separately as
> `Pass 10.16`. Filed as head (786th filing), then shipped same day.
> **`Next up` has no named head.**

> ★★★★★★★★★★★★★★★ **`Pass 10.16` SHIPPED, 2026-09-30 (782nd filing),
> `5f31a523`/`6aabaec4`** — see top of *Shipped*. CRL half of `Pass 10.6`'s
> routes 1–2 (embedded DSS/LTV + shell-supplied); route 3 shipped
> separately as `Pass 10.15`, below. Scoped through this queue (filed as
> head, 781st filing), then shipped same day. **`Next up` has no named
> head.**

> ★★★★★★★★★★★★★★ **`Pass 10.15` SHIPPED, 2026-09-30 (777th filing),
> `3872e651`** — see top of *Shipped*. Off-cycle carve-out of route 3 from
> `Pass 10.6` (Backlog), not scoped through this queue. **`Next up` still
> has no named head.**

> ★★★★★★★★★★★★★ **`Pass 397.0` SHIPPED, 2026-09-29 (738th filing),
> `ed93dd50`** — see top of *Shipped*. Off-cycle (every CLI output write is
> now a temp-file-then-rename), not scoped through this queue. **`Next up`
> still has no named head.**

> ★★★★★★★★★★★★ **`Pass 388.1` SHIPPED, 2026-09-28 (723rd filing),
> `0355fb7e`** — see top of *Shipped*. Off-cycle follow-on to `Pass 388.0`
> (remove/replace pdfcer's own Bates labels). **`Next up` still has no
> named head.**

> ★★★★★★★★★★★ **`Pass 388.0` SHIPPED, 2026-09-28 (722nd filing),
> `5a06602a`** — see top of *Shipped*. Off-cycle (Bates numbering across a
> batch), not scoped through this queue. **`Next up` still has no named
> head.**

> ★★★★★★★★★★ **UPDATED 2026-09-28 (721st filing) — `Pass 387.1` SHIPPED
> (`09dd494d`, `ROADMAP.md` *Shipped*). The `387` family (find + purge
> stored password values) is now CLOSED. `Next up` has no named head.**
> (Previously: `Pass 387.0` shipped 720th filing, `93fd97ca`; both items
> added 719th filing, promoted from *Backlog*, the incremental-save
> stored-password-value gap `Pass 345.0` named as its own remainder —
> 630th filing, "An incremental save can still carry an earlier revision's
> plaintext password.")

> ★★★★★★★★ **`Pass 386.0` SHIPPED, 2026-09-28 (716th filing), `3ffaef8e`** —
> see top of *Shipped*. Off-cycle defect fix answering `pdfcer-gui` request
> `G065`, not scoped through this queue. **`Next up` still has no named
> head.**

> ★★★★★★★ **`Pass 385.0` SHIPPED, 2026-09-28 (715th filing), `c658ab2f`** —
> see top of *Shipped*. Closes `G064` from the 711th filing's four-item
> scoping banner below. With `384.0` also shipped this session, the
> `G061`–`G064` batch is complete end to end. **`Next up` has no named
> head.**

> ★★★★★★★ **`Pass 384.0` SHIPPED, 2026-09-28 (714th filing), `28de8fcb`** —
> see top of *Shipped*. Closes `G063` from the 711th filing's four-item
> scoping banner below. **`Pass 385.0` (angular ce-dimension text
> placement, `G064`) is now the head of *Next up*.**

> ★★★★★★ **`Pass 383.0` SHIPPED, 2026-09-28 (713th filing), `d8962485`** —
> see top of *Shipped*. Closes `G062` from the 711th filing's four-item
> scoping banner below. **`Pass 384.0` (ce-dimension preview, `G063`) is now
> the head of *Next up*; `385.0` remains unshipped.**

> ★★★★★★ **`Pass 382.0` SHIPPED, 2026-09-28 (712th filing), `b6bcca64`** —
> see top of *Shipped*. Closes `G061` from the 711th filing's four-item
> scoping banner below. **`Pass 383.0` (.ods export, `G062`) is now the
> head of *Next up*; `384.0`/`385.0` remain unshipped.**

> ★★★★★★ **FOUR ITEMS ADDED 2026-09-28 (711th filing) — `Pass 382.0`–
> `Pass 385.0`, from `pdfcer-gui` feature requests `G061`–`G064`
> (`D:\Dev\FeatureRequests\pdfce_FeatureRequests\open\`, all dated
> 2026-09-28). Nothing has shipped for any of the four. `Pass 382.0` is
> now the head of *Next up*; order below is ship order.**
>
> - **`Pass 382.0`** — table detection limited to chosen pages (`G061`).
>   `table_detect::detect_tables_in_pages(view, pages: &[usize], extract,
>   options)`: only the listed pages are extracted and decomposed, and
>   `TableDiagnostics` counts only the pages examined. Today's
>   `detect_tables` extracts and decomposes the whole document and the
>   shell filters `DocumentTables::tables` afterwards, paying full-
>   document cost for a one-page export and losing per-page attribution
>   on the skipped-page counters (`pages_over_limit`/`pages_unreadable`).
>   CLI: `extract-tables`/`export-xlsx`/`export-docx` gain `--pages
>   RANGE`. Delivers core + cli. Acceptance: a 3-page fixture with
>   `--pages 2` reports `pages=1` and only page-2 tables; an out-of-range
>   page is refused by name.
> - **`Pass 383.0`** — detected tables as an OpenDocument spreadsheet,
>   `.ods` (`G062`). `export::ods::write_ods(&DocumentTables, &OdsOptions)
>   -> Result<OdsOutput, PackageError>` beside `write_xlsx`: the same
>   `SheetLayout`, the same `NumberLocale` rule (one engine rule for which
>   cell is a number, not a second narrower one duplicated in the shell),
>   an `OdsReport` carrying the same counts as `XlsxReport`. Package is
>   ODF 1.2+ (OASIS/ISO-IEC 26300): `mimetype` is the first zip entry and
>   stored, not deflated — the private zip writer (`export/ooxml_zip.rs`,
>   `Pass 380.0`) gains stored entries alongside its existing deflated
>   ones. CLI `pdfcer export-ods <in> -o <out>`. Delivers core + cli.
>   Acceptance: opens clean in LibreOffice, merged cells span; a Rust test
>   re-reads the zip.
> - **`Pass 384.0`** — preview a ce dimension before it exists (`G063`,
>   `O261`). `EditSession::new_dimension_preview(group: GroupId, kind:
>   &DimensionKind) -> Result<DimensionPreview, EditError>` bakes through
>   the same style cascade `add_dimension` uses, so the placing preview
>   under the pointer is exactly what the commit click writes — nothing is
>   staged. Today's `dimension_preview` needs an existing `DimensionId`
>   (it reads that record's style/label overrides), so a not-yet-existing
>   ce dimension has no verb; the shell's workaround
>   (`pdfcer_gui_base::measure::pick::dimension_preview_segments` plus its
>   own label layout) is a second, close-but-not-identical drawing path
>   for the same ce dimension (no arrowheads, text height, ANSI line
>   break or standard extension overshoot). Delivers core only — a
>   preview for an object with no id yet is a GUI concept, no CLI caller.
>   Acceptance: the baked preview and a committed `add_dimension` call
>   with the same inputs render pixel-identical.
> - **`Pass 385.0`** — an angular ce dimension's text can be placed
>   (`G064`, `O261`). `DimensionKind::placement_from_point` resolves
>   `Angular` into `(radius, text_along)` — distance from the apex, signed
>   degrees from the arc's midpoint — instead of returning `None`; the
>   baker draws the value at `text_along` degrees along the arc, as the
>   field's own doc comment already claims (a defect: documented behavior
>   the code does not perform). `label_anchor` answers `Angular` too, so
>   `author_dimension` stops anchoring at the chord midpoint regardless of
>   `text_along`. Delivers core; add a CLI flag only if `add-dimension`
>   already exposes `Angular`'s `text_along`, otherwise deferred.
>   Acceptance: an Angular ce dimension authored with a non-zero
>   `text_along` places its value off the chord midpoint, at the stated
>   arc position.

> ★★★★★ **`Pass 381.0` SHIPPED, 2026-09-28 (710th filing), `4dc85998`** —
> see top of *Shipped*. Closes the DOCX half of the pair scoped the 708th
> filing; the whole "Export to Word/Excel" Backlog bucket
> (`373.0`/`374.0`/`380.0`/`381.0`) is now shipped end to end. **`Next up`
> has no named head.**

> ★★★★ **`Pass 380.0` SHIPPED, 2026-09-28 (709th filing), `310489bd`** — see
> top of *Shipped*. Closes the XLSX half of the pair scoped the 708th
> filing (Backlog bucket below). **`Pass 381.0` (DOCX export) is now the
> sole head of *Next up*.**

> ★★★★★ **TWO ITEMS ADDED 2026-09-28 (708th filing) — `Pass 380.0`/
> `Pass 381.0`, DOCX/XLSX WRITERS, scoped from the "Export to Word/Excel"
> Backlog bucket (filed 701st filing, line ~18750).** Both consume
> `Pass 373.0`'s block layout and `Pass 374.0`'s table grid, now that both
> have shipped and their output shapes are settled — see that bucket's own
> entry, updated this filing to point here. **`Pass 380.0` is now the head
> of *Next up*; `380.0` ships before `381.0`.**
>
> - **`Pass 380.0`** — export detected tables to Excel (XLSX). Delivers
>   core + cli (`gui` unchanged, `[ ]`). `pdfcer_core::export::xlsx` writes
>   a Workbook (ECMA-376/ISO 29500-1 SpreadsheetML) via hand-written OOXML
>   over a private zip container built on the existing `flate2` dependency
>   (its `Crc` + `DeflateEncoder`) — **no new dependency**; deterministic
>   bytes (fixed 1980-01-01 zip timestamps). Worksheet layout is an operator
>   option per the Acrobat RAG (`office_export__excel_table_extraction.md`):
>   `SheetLayout::{PerTable (default)/PerPage/Single}`, stacked tables
>   separated by a blank row. Merged cells → `<mergeCells>`, content in the
>   top-left cell only (no Acrobat-style asymmetric split). Header-row guess
>   (`374.0`) → bold style; multi-line cell text → wrap; column widths from
>   the column bands. `NumberLocale::{Auto (default)/Us/European/Off}` —
>   Auto parses a cell as a number only when the reading is locale-
>   independent; a single-separator-then-three-digits cell (`1,234`/
>   `1.234`) stays text and is COUNTED, a deliberate response to the RAG's
>   highest-severity sourced Acrobat failure (silent wrong numbers from a
>   locale mismatch) — an exceed-Acrobat divergence. Rule 4 disclosure:
>   sheets/tables/cells/merged cells/header rows/numbers parsed/ambiguous
>   numbers kept as text/anything dropped (illegal control chars, over-long
>   cells, beyond Excel's row/column limits). CLI: `pdfcer export-xlsx <in>
>   -o <out> [--sheets table|page|single] [--numbers
>   auto|us|european|off]`, printing detection + export counts on its
>   result line. Acceptance: output opens in openpyxl (external smoke) and
>   a Rust test re-reads the zip; sabotage-checked tests; fmt/clippy/
>   run-gates green; core-api updated.
> - **`Pass 381.0`** — export to Word (DOCX). Delivers core + cli. Consumes
>   `Pass 373.0`'s `block_layout::DocumentLayout` (and `374.0`'s tables
>   where they fall); reuses `380.0`'s zip container. Baseline is Acrobat's
>   "Retain Flowing Text" mode, not "Retain Page Layout"
>   (`office_export__word_structure_recognition.md`). Headings → Word
>   `Heading 1..6` styles; paragraphs → Normal with the block's alignment
>   (`w:jc`) and first-line/hanging indent (`w:ind`); list items → list
>   paragraphs with the marker kept; captions → Caption style. Running
>   header/footer/page-number blocks → a genuine Word header/footer part
>   (emitted once, from the repetition detector), NOT inlined body text —
>   the RAG found no clean Acrobat baseline here (contested), so this is
>   the structurally correct choice, recorded as a divergence. Rule 4: the
>   report counts every inferred block kind carried into the file. CLI:
>   `pdfcer export-docx <in> -o <out>`. Acceptance: opens in python-docx
>   (external smoke), Rust test re-reads the zip, gates green, core-api
>   updated.
>
> `docs/FEATURES.md`: two new *Planned* rows added at the top (predicted-
> order head, ahead of the `358` family), core/cli/gui unticked, Acrobat
> `[x]` (Acrobat has both writers).

> ★★★★ **`Pass 379.0` SHIPPED, 2026-09-28 (704th filing), `c3fdc733`** — see
> top of *Shipped*. `G060`; not previously filed under *Next up*/*Backlog* —
> requested and shipped in the same session, same shape as `376.0`/`377.0`
> below. **Ledger correction:** the commit message itself says `Pass 375.0`;
> that ID was already shipped (699th filing, `set_crop_boxes` +
> `resize_pages`). Filed here as `379.0`, the actual next-free ID — see the
> Shipped entry for the full correction. No named head occupies *Next up*.

> ★★★★★ **`Pass 374.0` SHIPPED, 2026-09-28 (703rd filing), `40aea1d5` +
> `784ab6c0`** — see top of *Shipped*. `G055`; closes the table-cell-grid
> half of the `G054`/`G055` family (`373.0` shipped the 702nd filing). **The
> `G054`/`G055` family is now fully shipped. No named head currently
> occupies *Next up*** — a Backlog note for "table detection over OCR
> words" (a `G055` follow-on left explicitly out of scope) is added below;
> it has no Pass ID yet.

> ★★★★ **`Pass 373.0` SHIPPED, 2026-09-28 (702nd filing), `4f6254c8` +
> `9035cfc4`** — see top of *Shipped*. `G054`; closes the block-layout half
> of the `G054`/`G055` family filed the 701st filing. **`Pass 374.0`
> (`G055`, table-cell-grid extraction) is now the sole head of *Next up*.**

> ★★★★★ **TWO ITEMS REMAIN 2026-09-28 (701st filing) — `G054`–`G055`, from
> `pdfcer-gui`'s DOCX/XLSX-export ask (`O257`).** `Pass 372.0` (`G053`,
> structure-tree read, 700th filing, `c87f4e3d`) **and `Pass 372.1`** (the
> pagination-artifact `/Subtype` gap it left, 701st filing, `dfc2121e`) are
> **both now SHIPPED** — see top of *Shipped*; `G053` is fully answered.
> **`373.0`/`374.0` are now the head of *Next up*, and their acceptance
> criteria are refined this filing** with Acrobat-parity findings sourced
> from `pdfcer-acrobat-librarian`'s two new Office-export files (see the
> new Backlog bucket, below) plus the engineer's own design notes for
> `373.0`'s block-layout module.
>
> **Parity findings behind the refinement (both Passes).** Across four
> Acrobat features (autotag, Word export, Excel export, table extraction),
> Acrobat discloses NO confidence or inference report — pdfcer's
> per-decision inference counts (`LayoutDiagnostics` below) exceed it, not
> merely match it. Acrobat's multi-column reading order misorders commonly.
> Acrobat routes any page-top heading into the header role regardless of
> repetition; pdfcer must not copy that — see `373.0`'s own bullet. Excel
> number format is an Acrobat operator setting that fails silently when
> wrong; `374.0` deliberately leaves number parsing to the calling shell
> rather than inherit that failure mode. Header-row guessing in a
> borderless/ruled table has no Acrobat mechanism to reference at all —
> this is new ground for both projects, not a parity target.
>
> - **`Pass 373.0`** (`G054`) — block-level layout for an untagged page:
>   reading-order blocks over the existing line pass, a kind per block
>   (`Heading{level}`, `Paragraph`, `ListItem{marker}`, `Caption`,
>   `RunningHeader`, `RunningFooter`, `PageNumber`), column reading order
>   via x-gutter detection, per-block alignment and first-line indent, a
>   `LayoutDiagnostics` inference count per decision. **Running
>   header/footer is gated on repetition of the same text at the same
>   position across MOST pages (digits normalised), never on position
>   alone** — the parity finding above is the reason: Acrobat's
>   page-top-is-header heuristic is what pdfcer must not inherit. A
>   tagged `/Artifact /Subtype` (`Pass 372.1`) wins over the heuristic
>   when present. **Design notes for the build:** a new module over
>   `ExtractedText` — lines, then blocks in reading order; prerequisite
>   `ExtractedGlyph` gains a font weight, sourced from `FontDescriptor
>   /FontWeight` (Table 122, 400 normal / 700 bold) when present, else
>   derived from the `BaseFont` name as §14.8.2.5.x Table 332 allows ("of
>   the conforming reader's choosing") — `ForceBold` is NOT used, since
>   Table 332 says a reader should not rely on it. CLI: `pdfcer
>   extract-layout`.
> - **`Pass 374.0`** (`G055`) — extract a page's tables as a cell grid: box +
>   row/column grid per table, cells with span + text (glyph indices into
>   extraction), boundary provenance (**ruled** from strokes/thin filled
>   rects, or **aligned** from a whitespace gutter) with an inference
>   count, a header-row guess. **Merged cells must report `row_span`/
>   `col_span` explicitly** — the parity finding above (Acrobat itself
>   splits a merged cell asymmetrically on its own export) means pdfcer
>   cannot treat span as a rare case. Borderless/aligned-boundary detection
>   must count every ambiguous call (wrapped line vs. new row is genuinely
>   undecidable from geometry alone). Number parsing stays a shell concern
>   by design, per the parity finding above.
>
> `docs/FEATURES.md`: **CORRECTED 2026-09-28 (698th filing)** — the 697th
> filing's own claim of "five new *Planned* rows" was false; only the DXF
> export row had changed (verified by `Grep` against the live file). Four
> new *Planned* rows (`372.0`–`375.0`) added this filing, all boxes
> unticked; `378.0`'s row shipped straight to *Implemented*, never passing
> through *Planned*. `375.0`'s row also moved to *Implemented* (699th
> filing, core `[x]`/cli `[x]`/gui `[ ]`) — see that Shipped entry. `372.0`'s
> row moved to *Implemented* too (700th filing, core `[x]`/cli `[x]`/gui
> `[ ]`, Acrobat `[x]`), and its old *Planned* row was replaced by a new one
> for the `372.1` gap, unticked. **`372.1` shipped this filing (701st) and
> was merged into the `372.0` row rather than kept separate** — see that
> Shipped entry; the `372.1` *Planned* row is deleted. `373.0`/`374.0`'s
> *Planned* rows gained a clause each for the parity refinements above.

> ★★★★ **`Pass 375.0` SHIPPED, 2026-09-28 (699th filing), `20b2f1f6`** — see
> top of *Shipped*. `G056`; closes the `/CropBox`-authoring half of the
> family filed under *Next up* the 697th filing.

> ★★★★ **`Pass 378.0` SHIPPED, 2026-09-28 (698th filing), `079bd6f1`** — see
> top of *Shipped*. `G059`; closes the page-resize defect `O250` half of the
> family filed under *Next up* the 697th filing.

> ★★★★ **`Pass 376.0` + `Pass 377.0` SHIPPED, 2026-09-28 (697th filing),
> `44228d5d`** — see top of *Shipped*. `G057`/`G058`; not previously filed
> under *Next up*/*Backlog* — requested and shipped in the same session.

> ★★★★ **`Pass 327.3` SHIPPED, 2026-09-28 (685th filing), `ecbf5ee1`** — see
> top of *Shipped*. Fourth engine in the `Pass 327.x` OCR-engine family
> (`327.0`/`327.1` OCRcer shipped; `327.2` stays BLOCKED in *Backlog*).
> Operator request: "Add paddleocr support then release." **No named head
> currently occupies *Next up***. Chore commit `0d87169f` ("chore: v0.60.0")
> also filed this session; a v0.60.0 release is reported in progress by the
> engineer — not yet confirmed from here, full release filing pending.

> ★★★★ **`Pass 261.3` SHIPPED, 2026-09-28 (684th filing), `1c7fb0dc`** — see
> top of *Shipped*. Filed under *Backlog* (line ~18400) at the 468th filing
> (scoping); this banner is left as the pointer, the live entry has moved.
> **The four-item family scoped 468th filing is now COMPLETE** — `261.0`–
> `261.3` all shipped, `261.4`/`261.5` stay refused by name, `261.6` stays
> authoring-refused/read-half-unscoped, all three unchanged in *Backlog*.
> **No named head currently occupies *Next up*** — the operator has asked
> (on the channel, not yet parsed into a Pass entry) for PaddleOCR support
> followed by a release; those Pass IDs are pending a separate filing.

> ★★★★ **`Pass 261.2` SHIPPED, 2026-09-28 (683rd filing), `5db53428`** — see
> top of *Shipped*. Filed under *Backlog* (line ~18370) at the 468th filing
> (scoping); this banner is left as the pointer, the live entry has moved.
> `Pass 261.3` (author a `/Screen` annotation) is now the head of *Next up* —
> build order 4 of 4, the last of the family.

> ★★★★ **`Pass 261.1` SHIPPED, 2026-09-28 (682nd filing), `f082ccca`** — see
> top of *Shipped*. Filed under *Backlog* (line ~18330) at the 468th filing
> (scoping); this banner is left as the pointer, the live entry has moved.
> `Pass 261.2` (author a `/Sound` annotation) is now the head of *Next up* —
> build order 3 of 4 of the family.

> ★★★★ **`Pass 261.0` SHIPPED, 2026-09-28 (681st filing), `4cd2ed35`** — see
> top of *Shipped*. Filed under *Backlog* (line ~18289) at the 468th filing
> (scoping); this banner is left as the pointer, the live entry has moved.
> `Pass 261.1` (author a `/Caret` annotation) is now the head of *Next up* —
> build order 2 of 4 of the family.

> ★★★★ **`Pass 370.0` SHIPPED, 2026-09-28 (680th filing), `ab68af1e`** — see
> top of *Shipped*. Filed *Next up* by the 677th filing (scoping); this
> banner is left as the pointer, the live entry has moved. The `G049`–`G051`
> family is now fully shipped; `Pass 261.0` (author a page-level
> `/FileAttachment` marker annotation) is the new head of *Next up*.

> ★★★★ **`Pass 369.0` SHIPPED, 2026-09-27 (679th filing), `52810dcf`** — see
> top of *Shipped*. Filed *Next up* by the 677th filing (scoping); this
> banner is left as the pointer, the live entry has moved.

> ★★★★ **`Pass 368.0` SHIPPED, 2026-09-27 (678th filing), `870fdd64`** — see
> top of *Shipped*. Filed *Next up* by the 677th filing (scoping); this
> banner is left as the pointer, the live entry has moved.

> ★★★★ **ONE ITEM REMAINS 2026-09-27 (677th filing; 368.0 promoted out
> 678th, 369.0 promoted out 679th) — `Pass 370.0`, CIRCULAR PLACEMENT, from
> `pdfcer-gui` request `G051` (operator ask `O249` via the GUI; priority
> high).** A **ce dimension** (pdfcer-authored) — never a pdf dimension.
> `Pass 370.0` is now the head of this family and of *Next up*.
>
> - **`Pass 370.0`** (`G051`) — Circular ce-dimension placement: a leader
>   **angle** plus a text **distance** beyond the rim (inside allowed);
>   `placement_from_point`/`label_anchor`/`place_dimension` extended to
>   accept `Circular`; a diameter leader crosses the centre. Sidecar
>   back-compat not required (pre-release format — re-key fixtures). CLI:
>   the existing place subcommand accepts circular dimensions.
>
> `docs/FEATURES.md`: the `Pass 369.0` *Planned* row is now *Implemented*
> (see that Shipped entry); the remaining *Planned* row under *ce
> dimensions* (`Pass 370.0`) is unchanged, box still unticked.

> ★★★★ **`Pass 366.0` SHIPPED, 2026-09-27 (669th filing), `2fe0e96e`** — see
> top of *Shipped*. Filed *Next up* by the 668th filing (scoping); this
> banner is left as the pointer, the live entry has moved.

> ★★★★ **`Pass 330.0` SHIPPED, 2026-09-26 (609th filing), `3127b18c`** — see
> top of *Shipped*. Filed *Next up* by the 608th filing, found by rotation
> from the redaction shared-content-stream fix (`e92cf7dd`); this banner is
> left as the pointer, the live entry has moved.

> ★★★★ **ONE ITEM ADDED 2026-09-05 (439th filing) — `Pass 256.0`, EDIT TEXT
> ACROSS SHOW OPERATORS, from the `pdfcer-gui` correction of the same
> evening (its ask (a)).** Filed *Next up* rather than *Backlog* because the
> operator hit it on the FIRST real document he tried to correct a typo in —
> a request outranks the backlog (the engineer's reply, on the channel). The
> live entry is at the END of this section's shipped-notes, immediately above
> the collapsed `10.7`–`10.9` record. Its sibling `Pass 256.1` (`/ToUnicode`
> partial inversion, the correction's ask (3)) is *Backlog*. The correction's
> ask (b) — a request shape naming WHICH operator — needed NO Pass: it is the
> whole-operator pin (`Pass 145.0`), verified on the operator's own file (see
> the 439th head in *Shipped*). `docs/FEATURES.md`: two new *Planned* rows,
> all pdfcer boxes unticked; no box moves.

> ★★★ **ONE ITEM ADDED 2026-09-06 (443rd filing) — `Pass 142.2`, THE FONT
> PRE-FLIGHT TESTS THE TEXT ABOUT TO BE TYPED AND SURVEYS THE STANDARD 14,
> from the `pdfcer-gui` request of 2026-09-05 18:06 (read at session end).**
> Queued directly AFTER `Pass 256.0`; the live entry follows `256.0`'s. Filed
> under family **142** (`Pass 142.1` minted `preview_font_resources`), NOT
> as `256.2` — the 443rd head in *Shipped* states the choice. Both halves
> of the request (a candidate string; the fourteen in the survey) are ONE
> Pass because they are one query and one CLI flag. `docs/FEATURES.md`: one
> new *Planned* row under `256.0`'s, `[ ] [ ] [ ] ?`.

> ★★★★ **`Pass 256.0` SHIPPED 2026-09-05, `1343f0e` (444th filing, dated
> 2026-09-06 by the clock) — see top of *Shipped*.** Its entry below is KEPT
> in place rather than removed, because two of its acceptance criteria were
> AMENDED by the engineer at ship time (5: `Td`-positioned followers on the
> edited line now re-space for single-operator edits too; 7: the fixture
> spells its word with the composite donor's `A`/`B`/`C`, the repro ran on
> the operator's real document) — struck through there, legible, the
> amendment beside each. `Pass 142.2` is now the HEAD of this section.
> `docs/FEATURES.md`: the `256.0` *Planned* row REPLACED by an *Implemented*
> row under *Text*, `[x] [x] [ ] [x]` (`gui` unticked — `pdfcer-gui` has not
> consumed it).

> ★★★★ **`Pass 142.2` SHIPPED 2026-09-05, `5f9beb3` (445th filing, dated
> 2026-09-06 by the clock) — see top of *Shipped*.** Its entry below is KEPT
> in place, struck and annotated, because three of its acceptance criteria
> were AMENDED at ship time (1: the old verb's VERDICTS are identical but its
> `FontPreflight` gained two fields, so its JSON is a superset, not
> byte-identical; 2: an EMPTY candidate is the old query, not a refusal; 6:
> `Symbol` ACCEPTS `€` — its built-in encoding carries `Euro` — where the
> draft assumed a refusal). The rule-11 sweep criterion 9 named is
> DISCHARGED (`cfb5b5c`, bold AND italic hints; the `FEATURES.md` row in the
> 445th filing). **This section's only live Pass entry is now `Pass 179.0`**
> (the automatic bold ladder, NOT STARTED since the 340th filing). And the
> inbound queue is NOT empty: a `pdfcer-gui` request of 20:43 (`edit_text`
> resolves `/Font` names against `self.base`, so a face `set_font` authored
> this session is "unresolvable" until a save) is UNSCOPED — the 445th head
> in *Shipped* summarises it; the parse is the engineer's act.

> ★★★★ **ONE ITEM ADDED 2026-09-06 (446th filing) — `Pass 257.0`, SESSION
> VERBS PLAN AGAINST THE SESSION GRAPH, NOT THE BASE REVISION, from the
> `pdfcer-gui` request of 2026-09-05 20:43 (the 445th's UNSCOPED item; ACK
> posted 2026-09-06; IN BUILD).** A NEW family head — the defect is a class
> over every session verb that reaches a planner through `&self.base` (seven
> call sites measured), not a text-editing feature, so neither `256.x` nor
> `142.x`. Filed *Next up* because it is the LAST STEP of the `€` route
> `Pass 142.2` serves and `pdfcer-gui` ships a save-and-reopen sentence
> around it today. The live entry follows `Pass 142.2`'s, immediately above
> the collapsed `10.7`–`10.9` record; **it is now the HEAD of this section**,
> ahead of `Pass 179.0`. `Pass 256.1` shipped the same filing (`56dde4d`)
> straight from *Backlog* — its entry there is struck and annotated, not
> moved. `docs/FEATURES.md`: one new *Planned* row at the top, `[ ] [ ] [ ] —`.

> ★★★★ **`Pass 257.0` SHIPPED 2026-09-05, `5e95805` (447th filing, dated
> 2026-09-06 by the clock) — see top of *Shipped*.** Its entry below is KEPT
> in place, struck and annotated, because two of its acceptance criteria were
> AMENDED at ship time (6: no grep-assertable source-scan test — handing a
> planner `&self.base` is a COMPILE ERROR, the stronger instrument; 7: the
> free function is `set_format`, not `format_text`) and criterion 5's caution
> resolved toward REMOVAL (both `reflow_block` save-and-reopen refusals gone;
> the `Pass 251.0` appended-stream refusal stays). **This section's only live
> Pass entry is again `Pass 179.0`** (the automatic bold ladder, NOT STARTED
> since the 340th filing). `docs/FEATURES.md`: the `257.0` *Planned* row
> REPLACED by an *Implemented* row under *Text*, `[x] — [ ] —` (`cli` not
> applicable — the one-shot CLI never had a session to be stale against;
> `gui` unticked — `pdfcer-gui` has not consumed it); the *Reflow within a
> block* row's save-and-reopen clause struck.

> ★★★★ **`Pass 179.0` SHIPPED 2026-09-06, `72b7296` (451st filing) — see top
> of *Shipped*.** Its entry below is KEPT in place, struck and annotated,
> because two criteria changed at ship time: **7** AMENDED (`--bold-synthetic`
> with a real face available proceeds-and-names under `auto`/`warn` but STILL
> REFUSES under `refuse` — ruling 2 of decision `106` kept that stance
> reachable, and the engineer let the later ruling win) and **5** gained an
> ORDERING decision (a full standard-14 sibling for both axes is tried before
> a one-axis page face). The 340th filing's measurement table stays verbatim.
> **This section now has NO live Pass entry** — the first time since the 340th
> filing — only left-the-section notes, struck records and the owed boxes.
> `docs/FEATURES.md`: the *Planned* ladder row REPLACED by an *Implemented*
> row under *Text*, `[x] [x] [ ] ◐` (`gui` unticked — `pdfcer-gui` notified,
> not yet consumed); rows `:196` and `:353` re-sentenced. **`R90` AMENDED**
> (*Standing rules*).

> ★★★ **`Pass 254.0` SHIPPED and has left this section, 2026-09-05 (433rd
> filing, code `8f9fb3e`).** Filed here *Next up* by the 432nd filing the same
> day; shipped the next filing. Its full entry — the
> `RenderOptions::stroke_display: StrokeDisplay { Actual (default), Hairline }`
> field (an **enum**, not a `bool`, leaving room for "enhance thin lines" as a
> third variant), plumbed through `RenderPolicy` into the interpreter exactly
> like `subpixel_culling`; the one-device-pixel stroke ceiling in
> `stroke_params` (`width = min(floored, min_user_width)`, combined with the
> pre-existing §8.4.3.2 floor so every stroke lands at ~1 device pixel); FILLS
> untouched (only `S`/`s`/`B`/`B*` reach `stroke_params`); and the deliberate
> **DISPLAY-only / no-CLI-flag** boundary — is at the **top of *Shipped***.
> `docs/FEATURES.md`'s "line weights off" row moved from *Planned* to
> *Implemented*: `core [x]` · `cli —` (deliberately NOT a flag — every export
> path renders REAL widths) · `gui [ ]` (the separate `pdfcer-gui` project sets
> it for its canvas and owns the off-canvas "screen != paper" disclosure) ·
> `Acrobat [x]` (View ▸ Line Weights toggle). No remnant of the entry stays
> here.

> ★★★ **`Pass 248.1` SHIPPED and has left this section, 2026-09-03 (404th
> filing, `80f1c3e`).** Filed here by the 403rd filing the same day, shipped
> the next filing. Its full entry — the `ExportState`/`ExportTally` recorder
> mode, the pre-existing cache soft-mask defect it fixed in passing
> (`the_cache_recorder_now_refuses_an_elementary_soft_mask_by_name`), the
> `pdfcer_render::svg` module and CLI surface, the drawing program 1.4 measurement
> and the `clip-path`-on-a-transformed-element trap it found — is at the
> **top of *Shipped***. `docs/FEATURES.md`'s SVG-export row moved from
> *Planned* to *Implemented*, `[x]` core / `[x]` cli / `[ ]` gui. No remnant
> of the entry stays here.

> ★★★★★ **`Pass 248.2` SHIPPED and has left this section, 2026-09-03 (405th
> filing, `a8fe04b`).** Filed here by the 403rd filing, IN PROGRESS as of
> the 404th, shipped the filing after. Its full entry — the
> `crates/pdfcer-cli/src/clipboard.rs` module, `dib_v5`/`svg_payload`, the
> four-format one-transaction placement order, the combridge-measured
> Word paste (`svgBlip`, 200.2 × 120.0 pt), and what was deliberately left
> undone (`CF_ENHMETAFILE`, a `copy-selection` verb) — is at the **top of
> *Shipped***. `docs/FEATURES.md`'s copy-out row moved from *Planned* to
> *Implemented*, `[x]` core / `[x]` cli / `[ ]` gui. No remnant of the
> entry stays here. **This closes the operator's 2026-09-03 three-part
> request (PNG/JPEG + SVG export + copy-out) in full — the `Pass 248`
> family is complete.**

> ★★★★★★ **`Pass 248.3` SHIPPED, 2026-09-03 (407th filing, `4605a86`) —
> never filed in this section.** Operator-prompted (the "yes" to two
> offered follow-ons after the `v0.29.1` brief): native SVG gradients for
> axial and focal-radial shadings. Full entry is at the **top of
> *Shipped***. `docs/FEATURES.md`'s SVG-export row TEXT amended in place
> (same `[x]`/`[x]`/`[ ]` boxes). The second offered follow-on is filed
> immediately below as `Pass 248.4`.

> ★★★★★★★ **`Pass 248.4` SHIPPED and has left this section, 2026-09-03
> (408th filing, `b8fd06d`).** Filed here **in progress** by the 407th
> filing the same day; shipped the filing after. Its full entry — the
> hand-rolled `pdfcer_render::emf` [MS-EMF] writer, `EMR_ALPHABLEND` for
> everything EMF has no vector form for, the GDI-vs-GDI+ oracle finding,
> `CF_ENHMETAFILE` on the clipboard, `--no-emf`, and the Word
> `PasteSpecial` hang recorded as not-measured rather than as a defect —
> is at the **top of *Shipped***. `docs/FEATURES.md` gained a new EMF
> export row (`[x]`/`[x]`/`[ ]`) and the copy-out row's text was amended
> in place. **This closes the operator's two "yes"-approved follow-ons in
> full.** `Pass 5.4` (below) is next.

> ★★★ **`Pass 5.4` SHIPPED and has left this section, 2026-09-03 (412th
> filing, `743830d`).** Filed here *Next up* by the 396th filing the same
> day; shipped the last filing of the day. Its full entry — the eleven
> acceptance criteria as met, the retirement of
> `EncryptionUnsupported::UnsourcedRevision` (closing the hard-rule-11
> `unsourced`/`aes256_r6` survivors this entry recorded as owed), A13 as
> a setting with `DocError::PasswordRequiredR6`, the signed-document
> refusal (`EncryptError::SignedDocument`), the both-directions pypdf
> 6.7.0 cross-check, the getrandom-target-gated wasm32 crossability, and
> the criterion-7 branch choice (incremental-save-on-encrypted refused by
> name) — is at the **top of *Shipped***. `docs/FEATURES.md`'s *Planned*
> Encrypt row moved core `[x]` / cli `[x]` (gui `[ ]`), and the
> *Implemented* Encryption read-side row corrected to READS-and-WRITES.
> `core [x]` · `cli [x]` · `gui [ ]` — the GUI verbs are the separate
> `pdfcer-gui` project's O108, wired when it consumes them. No remnant of
> the entry stays here.

> ★★★ **THE DIGITAL-SIGNING ARC — filed here 2026-09-05 (436th filing).**
> Three Passes below (`10.7` → `10.8` → `10.9`, build order = dependency
> order); two more (`10.10`, `10.11`) sit in *Backlog* under the *Digital
> signatures* bullet next to `Pass 10.6`. The arc's shape is decision **136**
> (`ARCHITECTURE.md` §12; body section §5.13). **ID decision, stated so the
> next reader does not re-litigate it:** these are sub-IDs of family **10**
> (the *Digital signatures* bucket, family 10 since decision 008), not a new
> family head. `10.1`–`10.6` are the bucket's VERIFY half; `10.7`+ are its
> SIGN half — the same split the 396th filing made in the bucket's own text.
> A new family would sever the one dependency the ledger expresses by family
> (`10.11`'s B-LT/B-LTA note → `10.6` revocation). Two-digit minors are
> precedented (`Pass 174.10`). **The operator approved building `10.7`–`10.9`
> now, in the current batch, before the `0.40.0` release** (NEXT_SESSION.md at
> `26f0257`: *"operator approved the shape"*; his batch words verbatim:
> *"build all before the next portable release unless I say otherwise"*).

> ★★★ **`Pass 10.7`, `Pass 10.8` and `Pass 10.9` SHIPPED — all three in ONE
> commit — and have left this section, 2026-09-05 (438th filing, code
> `7734261`).** Filed here by the 436th filing the same day; the crate-stack
> gate (decision 137) cleared at the 437th; shipped the filing after. Their
> full entries — every acceptance criterion walked met / deviated, the
> `Signer`-takes-the-MESSAGE deviation and its `rsa` reason, BER refused by
> name, the unwritten sabotage tests, the encrypted-document OUTRIGHT
> refusal, and **certifying signatures NOT built (approval only)** — are at
> the **top of *Shipped***. `docs/FEATURES.md`'s three rows moved *Planned*
> → *Implemented*, `[x]` core / `[x]` cli / `[ ]` gui. **The original entries
> are kept below, collapsed, for the record** — the acceptance criteria they
> carry are what the *Shipped* entries were walked against; a reader amending
> a criterion amends it there by strike-through, never by rewrite.


> **19 items removed 2026-09-10** because the Pass they describe had already shipped — see [`history/roadmap-nextup-already-shipped.md`](history/roadmap-nextup-already-shipped.md).
> A queue that keeps finished work reads as longer than it is.

> ★★★★ **`Pass 364.0` SHIPPED and has left this section, 2026-09-27
> (666th filing, code `e234bef7`).** Filed here by the 664th filing the
> same day; moved once within this section at the 665th filing
> (register-entry-size fix, no content change). Its full entry — all
> eight acceptance criteria walked and met, the exceeds-Acrobat
> annotation/destination scaling, the new ce-dimensions refusal — is at
> the top of *Shipped*. `docs/FEATURES.md`'s row moved *Planned* →
> *Implemented*, `[x]` core / `[x]` cli / `[ ]` gui.

> `Pass 647.1` SHIPPED and has left this section (1276th filing, `74023a53`); full entry at the top of *Shipped*.

> `X018` SHIPPED and has left this section (1326th filing, `65dd718c`), released in `v0.107.0` (1328th filing); full entries in *Shipped*. Only the optional tessellation fallback remains, as a FEATURES *Planned* row (no Pass ID).

> `Pass 654.2` (`G253` GPU half) SHIPPED and has left this section (1372nd filing, `98c2560e`..`37c27e60`); full entry at the top of *Shipped*.

> `Pass 658.4`, `658.5` and `658.6` SHIPPED and have left this section (1395th filing, `536a3bf2`; `647a9b55`..`7946e10c`; `b43a3e1b`, `ba21b6aa`); full entries at the top of *Shipped*.

> `Pass 658.18` (`G265`) SHIPPED and has left this section (1412th filing, `21800243`); full entry at the top of *Shipped*.

> `Pass 658.20` (`X035`) and `Pass 658.21` (`X036`) SHIPPED and have left this section (1415th filing, `de68b8c7`, `91665b7f`); full entries at the top of *Shipped*.

> `Pass 659.0` (`X037`) SHIPPED and has left this section (1416th filing, `c102b748`); full entry at the top of *Shipped*. Request `X038` (same defect in `pdfcer-gui`'s `gui-base`) is addressed to `pdfcer-gui`, not a pdfcer Pass.

> `Pass 798.0` (`X128`) SHIPPED and has left this section (1821st filing, `d2246bbd`); full entry at the top of *Shipped*.

> `Pass 899.0`-`903.0` (`X181`, `X182`, `X184`, `X185`, `X186`) SHIPPED and have left this section (1945th filing); full entries at the top of *Shipped*. `Pass 904.0` (`X187`) DECLINED, nothing moved (see the entry at the top of *Shipped*); reopenable if deskew / `text_edit` leave core first.

> `Pass 905.0` (`X178`) and `Pass 906.0` (`X180`) SHIPPED and have left this section (1949th filing, `7c2421cc`, `15b18e75`); full entries at the top of *Shipped*. Next free Pass `907.0`, decision `236`.

> `Pass 945.1` and `Pass 945.2` SHIPPED and have left this section (1991st filing, merge `eb5939b0`; commits `5c3f5331`, `1d0ac731`, `4b579563`); full entry at the top of *Shipped*. `Pass 945.0` SHIPPED too (1992nd filing, merge `19fd09e6`); `945.1`, `945.2` and `945.0` are all out of this section. `Pass 945.3` SHIPPED and has left this batch (1996th filing, merge `b9214b70`; full entry at the top of *Shipped*). `945.4` SHIPPED too (1998th filing, merge `b87eee11`). **Next: `945.5`** (redaction), then `946.0` (GUI note `X166_editsession_facade_handles.md` first), then `947.x`.

> `Pass 949.0` (`G355`), `Pass 950.0` (`G356`) and `Pass 945.4` SHIPPED and have left this section (1998th filing, merges `d6d6879c`, `af546278`, `b87eee11`); full entries at the top of *Shipped*. Next free Pass `951.0`. Release `0.201.0` DONE (2001st filing): published, tag `db6c96a7`, OneDrive `pdfcer2`; no release in flight.

> `Pass 945.5` SHIPPED and has left this batch (2002nd filing, commits `0685d6df`, `1d83e3e3`; full entry at the top of *Shipped*). **Open notes (known blockers, not Passes):** `FormsMut` stays a newtype until the XFA layering is resolved (forms -> xfa edge; `pdfcer-xfa` depends on `pdfcer-forms`); `Redactions` / `RedactionsMut` stay newtypes (text-edit <-> redact cycle, `redact_handle/search.rs`; a redact -> attach edge for metadata verbs). **Next: `946.0`** (GUI note `X166_editsession_facade_handles.md` filed BEFORE it merges), then `947.x`.
