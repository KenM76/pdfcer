# Decision 246 — safety limits are operator settings: settable, saveable, and able to be turned off; on by default in the regular build; the benchmark-testing build raises them rather than removing them

Date: 2026-12-30 (2064th filing). Pass `993.0` (OPEN, after `Pass 992.0`). **Operator ruling**, with one deviation from his literal
words that the operator was told about and may overrule. Status: ruled, no code shipped.

## Ruling

Operator (Ken), 2026-12-30, verbatim: "Well we should have a way to turn off safety limits, set and save the limits, and set
limits off as the default in the benchmark version if that makes sense."

## Decides

1. **Settable.** Every render and load safety limit can be set on the command line and in the settings file; a saved
   choice persists.
2. **Able to be turned off.** One off switch. When the CLI runs with limits off it prints that it did (project rule 4:
   disclosed, never silent).
3. **Regular build: limits ON by default.**
4. **The benchmark-testing build RAISES the limits instead of removing them.** The limits are set to just under the
   benchmark's own time and memory budget. "Off" stays one flag away.
5. **A version-pin request to the benchmark states which limits that build uses** (the same rule as the bundled CJK
   fonts, decision 240).

## Why raised, not off (the deviation)

The operator wrote "set limits off as the default in the benchmark version if that makes sense." The benchmark includes
hundreds of deliberately hostile files and enforces its own time limit. With limits off, a clean refusal at a pdfcer
limit becomes a hang or an out-of-memory failure that the benchmark scores as a failure. Raising the limits to just
under the benchmark's own budget keeps the clean stop. **The operator was told this differs from his literal wording
and may overrule it;** he qualified the request with "if that makes sense".

## Not decided

- Which limits exist and their names, and the exact raised values (set after `Pass 992.0`'s profile shows which limits
  cost pages).
- The form of the setting (flag names, settings-file keys, GUI surface); `Pass 993.0` chooses and reports.

## Amends

Nothing.

## Amendment 2026-12-31 (2068th filing): SHIPPED as `Pass 993.0`

Commits `f2c4a6125617bf6835814f7a2335d3fa1e5dc588`, `c0189d18e997b7b069d1074b7d42b5f20c61a58f`,
`1e3909947ffadc3068a1d2418aec6d3c0e5f176f`, `1f6c41526f54f5a3b9955f9b6b9af78f7d736476`,
`00018d2b3f3fe1ee1affb7ea5c6df8fb197737de`. Nine render limits (`RenderLimits` on `RenderPolicy`), `--no-limits` and nine
`--max-*` flags, settings keys, a `render-limits` subcommand, a stderr note when any limit differs from the default. The
benchmark-testing adapter raises the limits. Measured before choosing: with limits off, 3 of 4 stress pages ran past 400 s.
**The raised-not-off deviation stands as the engineer's default; the operator was told twice and has not replied
(question `(cq)`).** Load-layer limits are not yet settings (`Pass 1013.0`).
