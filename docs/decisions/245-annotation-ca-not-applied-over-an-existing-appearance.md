# Decision 245 — an annotation's `/CA` is not applied over an existing appearance stream, by default; today's behaviour stays as an option

Date: 2026-12-30 (2062nd filing). Pass `984.0` (SHIPPED, `981b5bbd7a58d90842ed7e43d33a5513e91c35a9`, 2063rd filing). **Operator ruling**,
answering operator question `(co)` (raised by the 2058th filing from `Pass 970.6`). Nothing was built at the 2062nd filing; the Pass shipped at the 2063rd. Residue: `Pass 989.0` (pdfcer-authored annotations write an opaque `/AP`). *(Amended 2026-12-30, 2065th filing: `Pass 989.0` SHIPPED, `b21da0895d49df098b6538ff28cc6161133dae0d` .. `9949ca02db524c37b7fa41bf645bffb243896934`; authored annotations now draw their opacity into the `/AP`. Widgets stay unchanged under this decision: ISO 32000-1 gives them no `/CA`.)*

## Ruling

Question `(co)`: should pdfcer follow ISO 32000-1 Table 170 (an annotation's `/CA` is not used when an appearance stream
exists), instead of applying `/CA` on top of an appearance that already carries the alpha? Operator, 2026-12-30: "Yes".

## Decides

1. **Default.** When an annotation has an appearance stream, its `/CA` is not applied over it; the appearance is drawn
   as the file authored it. Three arena highlights that drew too faint draw as intended.
2. **Today's behaviour stays as an option.** Applying `/CA` over an existing appearance remains reachable by an
   explicit setting (the form of the option, its name and its default surface are the Pass's to choose and report).
3. **pdfcer's own appearances bake their own alpha first.** Flatten, bake and burn rely on the current behaviour in five
   tests (`annotation_constant_alpha` x2, `bake_appearances`, `flatten_annotations_look_the_same` x2); those tests are
   changed or the verbs adapted so a pdfcer-authored appearance carries its alpha itself.

## Not decided

- The name and shape of the option (CLI flag, core setting, GUI setting); the Pass reports what it chose.
- Whether the five tests change their expectation or the verbs change what they write; the Pass decides and states it.

## Amends

Nothing. Answers the "Default until `(co)` is answered: unchanged" clause of `Pass 984.0`; that default no longer holds.
