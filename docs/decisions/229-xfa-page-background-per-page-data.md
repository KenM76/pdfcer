# 229 — XFA page-background fields keep one value per page instance

Consultant: autonomous-builder. Trigger: pdfcer-gui request X016 — the
"Page __ of __" boxes on a DD 214-style form are page-background fields,
and typing 1 2 3 4 into them must reopen as 1 2 3 4, not as one value
repeated.

## Decision

- **Setting** `MergeOptions::with_page_background(PageBackgroundData)`:
  `PerPage` (default) or `Unbound`. CLI `--page-background per-page|unbound`
  on every merging command.
- **Which fields.** A named `field` or `exclGroup` in a named `pageArea`
  that binds by name: no `bind`, `match="once"`, or a bare `ref` read as
  `once`. `global` and data-reference fields are untouched and stay one
  shared value.
- **Where its data lives.** `record/<pageAreaName>[n]/<named subforms>/<name>`,
  `n` the 0-based instance of that `pageArea` across the whole layout.
  Unnamed or `scope="none"` subforms are transparent, as are `area` and
  `subformSet`.
- **Creation.** A fill creates missing groups, appended last in the record,
  padding earlier instances with empty `<pageAreaName/>` elements. An empty
  element so named counts as an (empty) group although XFA 3.3 p.98 reads
  it as a value. Created names are disclosed (`XfaFillOutcome::created`).
- **Refusals.** No instance named for a per-page field
  (`PageInstanceRequired`); an instance named for a field outside every
  `pageArea` (`NotPageBackground`); a container outside the page set that
  binds by the page area's name (`PageDataCollision`); the `Unbound`
  setting or an unnamed `pageArea` (`Unbound`).
- **`Unbound`** is the literal reading of XFA 3.3 p.271: page-background
  content binds only through `global` or a data reference, so nothing else
  binds and a fill is refused.

## Why

- XFA 3.3 does not say where per-page background data lives (gaps G-PB1..6,
  RAG `adobe_ext__xfa_page_background_binding_and_form_state.md`). Designer
  stores such entries in the `form` packet, which pdfcer does not read; a
  data-DOM home keeps the value in the one packet pdfcer already rewrites
  minimally.
- Grouping by page-area name keeps instances of different page areas apart
  and survives a layout that adds or drops pages of another area.

## Rejected

The consultant's full text was not archived; the alternatives are its, the
one-line reasons are the engineer's restatement.

- Repeated siblings `record/<name>[n]`: collides with body fields of the
  same name and with `global` data.
- `Unbound` as the default: X016 is exactly the case it refuses.
- Writing the `form` packet: a second state store pdfcer does not read.
- Grouping under the `pageSet`'s name: page sets are often unnamed, and
  nested page sets share instance numbering ambiguously.

## Risks

- Acrobat's handling of this data is unknown: it may ignore it and show
  empty boxes. Disclosed in `docs/core-api/`.
- The `form` packet is neither read nor written and stays byte-identical.
- A file nobody fills is unchanged: no group is created until a per-page
  fill.

## Divergence recorded at implementation

- The consultant named "a SOM form or `--page-instance n`" for the CLI.
  Shipped instead: a `PATH@n=VALUE` suffix on `xfa-fill --set`, because one
  global flag cannot address several `--set`s on different pages.
- Fillable materialize (`fillable::plan`) still keys AcroForm fields by
  template path, so all instances share one widget value there. Flat
  painting (render, CLI, flat materialize) shows each page's own value.
  Follow-up Pass owed.
