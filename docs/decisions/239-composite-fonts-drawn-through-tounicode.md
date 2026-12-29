# Decision 239 — Non-embedded composite fonts are drawn through ToUnicode and the substitute face

Date: 2026-12-29 (2047th filing). Pass `970.1`, merged to p946 as `fe0107e407fc31a85f63d3519cd163c136d6395b`,
unreleased. Figures are the engineer's, filed as given (git and CI not checked by the filing role).
**Engineer-decided under an operator ruling; reviewable by the operator.**

## Basis

Operator ruling 2026-12-29: **"Try to fix everything before you make a new release."** Applied to the
PDF Arena real-PDF failures (`Pass 970.x`), where text in non-embedded Type0/CID fonts was dropped
entirely.

## Decides

1. A non-embedded composite (Type0/CID) font draws through the existing decision-012 substitute path:
   CID -> `/ToUnicode` -> character -> glyph in the substitute face. Glyph ids are never guessed.
2. A font with **no `/ToUnicode`** stays a hard skip (`CompositeNotEmbedded`).
3. Disclosure (rule 4, fuzzy never sneaky): render note "Tf(composite font drawn via ToUnicode)", the
   font named in the substituted-fonts list, glyph count reported. Nothing marks the page.
4. A character the substitute face lacks is counted and reported as a missing glyph.

## Relation to earlier records

- **Executes decision 012's deferred fast-follow FF2** (composite substitution, "if ever added, strictly
  via the Unicode route"). Lifts decision 012's first-cut "named non-goal" for composites.
- **`R65` is unchanged and still in force** (its text, `history/standing-rules-full.md`: Unicode route
  only, skip when no mapping exists, `Identity-H` without `/ToUnicode` a permanent hard skip). The
  engineer's dispatch described this as reversing `R65`; the live `R65` text provides for exactly this
  route, so it is recorded as FF2 executed. Older entries that say "R65 untouched" or "permanent hard
  skip" (ROADMAP Pass 21.0 / `R109`/`R110` text; decision 021) remain true for the no-`/ToUnicode` case
  and are not edited.
- `R65`'s other branch, the **predefined CMap** fallback for fonts with no `/ToUnicode`, is NOT built:
  that is `Pass 970.9` (CJK), blocked on operator question `(ck)`.

## Effects

`pdfcer-render` draws what it used to skip; `pdfcer` prints the disclosure. GUI: nothing (the render
note is carried by the existing notes channel; no new API). Three fixture pages change in the render A/B
(467 pages), all previously missing text now drawn.
