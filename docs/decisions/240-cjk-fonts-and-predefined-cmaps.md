# Decision 240 — CJK: bundle the CMaps, use a system font, offer Noto CJK as an add-on; a separate benchmark-testing build bundles the fonts

Date: 2026-12-29 (2048th filing). Pass `970.9` (unblocked, still OPEN). **Operator ruling**, answering operator
question `(ck)`. No code commit yet; licences are *believed* below and **unverified**.

## Ruling

Engineer proposed: "Bundle the character maps (small). Use a CJK font already on the PC when there is one. Offer
Noto CJK as an optional download, like the OCR add-ons, for machines without one." Operator: "Your font plan
sounds good. I guess you'll have to include them in a build for benchmarking on pdf-arena separately. No sense
ballooning the size of our regular download. Maybe don't call the build specific to pdf-arena but something
generic like benchmark-testing."

## Decides

1. **Adobe predefined CMap resources are bundled in the regular build.** Believed BSD-3-Clause; **verify against
   `LEGAL.md` §6.1 before shipping** and log in `docs/PRIOR_ART.md`.
2. **A system CJK font is used when present.** The substitution is disclosed (rule 4, decision 239 route). A font
   with neither `/ToUnicode` nor a predefined CMap stays a hard skip.
3. **Noto CJK is an optional download add-on, never in the regular download.** Believed SIL OFL 1.1; **verify and
   classify before shipping**. The download is operator-initiated (decision 061); a font is data, not executed
   (`R13` not engaged).
4. **A separate build variant bundles the CJK fonts, for benchmark measurement.** Named generically
   ("benchmark-testing"), never after one benchmark. The regular download must not grow with CJK fonts.
5. **No engine network client** (shells fetch only); wasm is unaffected.

## Engineer note

Any pin request sent to a benchmark must say that the measured build bundles CJK fonts. Sending one still needs a
fresh operator go-ahead.

## Relation

Extends decision 239 (its predefined-CMap branch). `FEATURES.md` Planned CJK row points here; no boxes change.
