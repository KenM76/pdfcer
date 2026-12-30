# Decision 242 — Multi-core is an OPTION: threads only behind an off-by-default Cargo feature

Date: 2026-12-29 (2050th filing). Pass `972.0` (OPEN, queued). **Operator ruling.** Nothing is built at filing time.

## Ruling

Operator asked whether pdfcer could use multiple cores. Engineer answered that the engine is thread-free by standing
design and proposed making multi-core an option the desktop builds switch on and the browser build leaves off, used
first for strips of huge pages and for rendering several pages at once. Operator, verbatim: "Yes please add
multi-core support."

## What it narrows

**Narrows decision 080** (2026-08-21; the `Pass 122.0` Backlog design) and the engine's standing no-threads rule
(`ARCHITECTURE.md` §3, restated in decisions 183 and 223, `PRIOR_ART.md` rows for `jxl-oxide`, `tokenizers`). It
does not delete them. **Decision 080 already planned threading** ("put multithread in the plan for later"): a runtime
max-cores setting plus a compile-time target gate on the threading dependency, output byte-identical at any core
count. 242 adds the missing piece, a Cargo feature, and keeps 080's obligations unless `Pass 972.0` amends them in a
new dated entry. `Pass 122.0` stays in the Backlog as the origin; `972.0` is its activated form.

## Decides

1. **Threads exist in the engine crates only behind an off-by-default Cargo feature** (name chosen in the Pass;
   suggestion `parallel`). The CLI enables it; the GUI may.
2. **Feature off: the engine compiles and behaves exactly as today** and still builds for
   `wasm32-unknown-unknown`. The wasm32 check stays a gate. No threads in `pdfcer-core` beyond what the feature
   gates.
3. **Output is identical with the feature on and off** (same pixels, same diagnostics, deterministic order). This
   safeguard is the **engineer's**, not the operator's, and is decision 080 (d) restated: it protects every A/B the
   project runs.
4. **Any threading dependency is licence-checked in the Pass** (`LEGAL.md` §6.1, `PRIOR_ART.md`; rayon is
   believed MIT OR Apache-2.0, unverified here) and, per decision 080 (b), is declared under the non-wasm target
   table so the web build cannot name it.
5. **First uses:** several pages at once in the CLI; strips (bands) of one huge page, tied to open `Pass 966.3`
   (memory banding); large image decode only if measured to pay.

## Not decided

Whether the runtime max-cores setting of decision 080 (a) is kept alongside the feature. Whether the release waits
for `972.0`: the operator has not said.

## Amendment 2026-12-29 (2053rd filing)

`Pass 972.0` is IN FLIGHT (started after `970.4` and `970.9` merged). **Engineer's choice, recorded: the runtime
max-cores setting of decision 080 (a) IS kept alongside the Cargo feature** (the project's "two defensible answers:
ship both" rule). So the first "Not decided" question above is settled; the second (does the release wait for
`972.0`) is still unanswered by the operator. Not an operator ruling; operator-reviewable.

## Amendment 2026-12-29 (2055th filing): shipped in part, pages yes, bands no

`Pass 972.0` merged as `8c0e4776b231545ce92970ff78b539b84f3679e9`. Delivered: feature `parallel` on `pdfcer-render`
(off by default; `std::thread::scope`, a mutex and two condvars; no new dependency, rayon considered and not adopted);
the CLI enables it; global `--threads N`; several pages at once for `export-image` (png, jpeg, jxl, svg, emf),
`compare --visual`, `optimize --visual-diff` and `set-crop-box --remove-white-margins`. Decide 1 to 4 hold: output is
identical at any thread count, wasm32 builds with the feature off and on.
**NOT shipped: bands of one page** (point 5, second use) and parallel large-image decode. Bands are the new OPEN
`Pass 977.0` (blocked on a thin-stroke band-edge defect and a diagnostics difference;
`docs/design/972-band-parallelism.md`). **The release question is answered:** operator, 2026-12-29, verbatim: "Let's do
a release when you have everything ready for pdf-arena and rebenchmark, then add those two features."
