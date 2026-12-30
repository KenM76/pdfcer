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
