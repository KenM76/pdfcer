# `pdfcer-core` — consumer API map

**For a shell being built against this crate from outside this repository**
(the new GUI project at `D:\dev\pdfcer-gui`, a future WASM shell, any other
consumer). Written 2026-08-13; **the figures in the table below were last
re-derived at `e194b46`, 2026-08-18** — see the note under it.

This is **not** rustdoc. Rustdoc already exists and is good at *"what does
this function do."* These files answer the question rustdoc cannot:
***"I want to do X — what do I call, in what order, and what will bite
me?"*** Every section leads with a grep-able *"I want to…" → "call this"*
index and ends with **Traps**.

| file | covers | size |
|---|---|---|
| [`01-reading-and-model.md`](01-reading-and-model.md) | loading, the COS object model, pages, content streams, text extraction, fonts, vector picking/snapping, filters, colour, navigation, metadata | 6,184 lines · 297 clauses cited |
| [`02-editing-and-saving.md`](02-editing-and-saving.md) | `EditSession` end to end — **all 49 public verbs**, the command/undo contract, the dirty set, the save path, the guard/refusal model, `EditError`'s 226 variants | 7,448 lines · 392 clauses cited |
| [`03-capabilities.md`](03-capabilities.md) | ce dimensions, forms, markup, redaction, **off-canvas content**, OCR, print/imposition, rasterising, raster export, space audit, optimize, prepress (overprint use, PDF/X claim), preflight (profiles and findings), PDF/UA, PDF/X and PDF/A validation, the Ink Manager, colour conversion, PDF/X conversion, preflight fixups and the text report, total area coverage, the cross-cutting coverage matrix (`xcut`) — each with **★ what the UI must disclose** | 7,956 lines · 271 clauses cited |
| [`04-3d-navigation.md`](04-3d-navigation.md) | `pdfcer-3d-nav`: a 3D viewer's orbit, walk, lens, up axis, saved view and fit, plus the `pdfcer-3d` camera and vector helpers it uses — every `pub` item | 99 lines · 0 clauses cited |

> ### ★ Every figure above was stale, and the verb count caused an incident
>
> Corrected 2026-08-18. The verb count read **108** when the real number was
> **116**, and the three line counts were each short.
>
> The verb count is the one that cost something. `pdfcer-gui` wired
> `insert_pages` — one of the eight verbs missing from part 2 — and shipped a
> **wrong operator disclosure** about it, because with the verb absent from
> the document a chat reply was the only description of it in existence.
>
> **What makes this worth a paragraph rather than a silent edit** is that the
> figure was *sourced*: it said "verified against the source at `6c5124c`".
> A published number with its provenance attached reads as **maintained**,
> and that is exactly what deters the check that would catch it. A vague
> "many verbs" would have invited someone to count. `R197` was minted from
> this.
>
> **`tools/check-core-api-verbs.py` re-derives the verb count and the verb
> list on every run** and fails if either drifts. It reads this file too —
> which it did not when it was first written, and this line is why: the gate
> was built while correcting part 2 and its input was part 2, so it went
> green while the front door of the same directory still said 108.

## Depend on `pdfcer-core` and the feature crates you name; grep the crate that holds the source

`pdfcer-core` re-exports its lower layers (the table below) at their
`pdfcer_core::<module>` paths. A `file:line` in these documents may point
into another crate.

Three modules are **not** `pdfcer_core` paths; name the owning crate in the
manifest and import from it:

| in these documents | import from |
|---|---|
| `vector::…` | `pdfcer_vector::…` (`crates/pdfcer-vector/src/`) |
| `pageops::…` | `pdfcer_pageops::…` (`crates/pdfcer-pageops/src/`) |
| `formclip::…` | `pdfcer_forms::formclip::…`; `FieldCut` is `pdfcer_forms::verbs::form_handle::FieldCut` |
| region export (`extract_region`, `RegionExport`, `RegionReport`, `RegionError`) | `pdfcer_region::…`; call `extract_region::<EditSession>(…)` |

`pdfcer_core::edit` holds what core owns (`EditSession`, the handles,
`History`, `Checkpoint`, the outcomes core defines) plus another crate's
type only where it stands in the signature of an `EditSession`, `Revision`
or handle method: `CommandKind`, `ContainerDecomposition`, `EditError`,
`EncryptError`, `EncryptionSettings`, `InfoField`, `InfoText`,
`MarkupOptions`, `ObjectsLayerChange`. Every other option, change or outcome
type a verb takes or returns is imported from the crate that defines it
(`pdfcer_forms`, `pdfcer_annot`, `pdfcer_pageops`, `pdfcer_vector`,
`pdfcer_text_edit`, `pdfcer_metadata`, `pdfcer_session`, `pdfcer_layers`, …);
rustdoc on the verb links the type.

| `pdfcer_core::` modules | source lives in |
|---|---|
| `content`, `crypto`, `document`, `filters`, `graph`, `lexer`, `linearization`, `object`, `objstm`, `page_tree`, `parser`, `recover`, `span`, `view`, `writer`, `xref`, `probe_*` | `crates/pdfcer-model/src/` |
| `image_codec` | `crates/pdfcer-image-codec/src/` |
| `font_embed`, `fontdata`, `fontinfo`, `linebreak`, `textstring`, `vartext` | `crates/pdfcer-fonts/src/` |
| `trust_chain`, `trust_store` | `crates/pdfcer-pkix/src/` |
| `color` | `crates/pdfcer-color/src/` |
| `text_extract`, `text_state` | `crates/pdfcer-text/src/` |
| `function` | `crates/pdfcer-function/src/` |
| `edit`'s session machinery: `CommandKind` and its label enums, `Checkpoint`/`Rollback`/`CheckpointError`, the history codec (`MAX_UNDO_DEPTH` is `pdfcer_session::apply::MAX_UNDO_DEPTH`), the save-time diff; `signature`'s census and change impact (`SignatureCensus`, `SignatureImpact`, …). Types are unchanged; `EditSession` itself stays in core and delegates. | `crates/pdfcer-session/src/` |
| everything else (`edit`, `forms`, `annot`, `redact`, `ocr`, …) | `crates/pdfcer-core/src/` |

`#[doc(hidden)]` items commented "workspace-internal" are `pub` only so
sibling crates can call them. They are not API; do not call them.
`crates/pdfcer-core/tests/facade_paths.rs` fails the build if a path in this
table stops resolving.

**Closed sets.** Thirteen types that moved into a sibling crate are
deliberately *not* `#[non_exhaustive]`, because `pdfcer-core` matches or
builds them exhaustively across the new crate boundary and wants a new
variant or field to be a compile error there: enums `Object`, `SectionShape`,
`XrefEntryEol`, `TrailingEol`, `EditedStreamCompression` (model), `CmykJpegPolarity` (image codec),
`CmykIntent` (colour), `ContentStreamRef`, `TextOrigin`, `UnmappableCode`,
`ActualTextPrecedence` (text), and structs `ExtractedGlyph` and `TextRun`
(text). Match them exhaustively; a `_` arm is unreachable. Adding a variant
to one is a breaking change and is announced on the request channel.

## Read these four things before writing any code against this crate

1. **Coordinate spaces.** PDF user space is **y-UP**; image and screen
   space are **y-DOWN**. Every geometry function states which it takes.
   Getting it wrong is silent — the page looks perfect until someone
   selects a line and gets a different one.
2. **Hit-test and snap tolerances are PAGE-space radii, and nothing checks
   them.** Pass raw screen pixels and it compiles, runs, and merely drifts
   with zoom.
3. **Rule 4, "fuzzy never sneaky."** Anything pdfcer *inferred* — an OCR
   result, a best-fit circle and its residual, a snapped point, a
   substituted font, a near-parallel classification — must be visible
   **before** it becomes document state, and rejectable without undoing
   anything else. Part 3 names, per capability, exactly which values are
   inferences. A shell that does not know which ones they are ships a
   rule-4 violation and will not find out.
4. **A returned count is not always the count you want to show.** The
   worked example is `set_group_style`, which returns members
   *regenerated* (all of them), not members that will visibly *move*.

## How these were built, and what that means for trusting them

Every symbol was enumerated from source. **Citations name the file and the
symbol, never a line number** — grep the symbol. Line numbers decay with every
edit and nothing re-derives them; `tools/check-core-api-no-line-citations.py`
fails the build on one (commit-pinned `repo@hash:path:N` citations excepted,
since they cannot drift). Anything that could not be verified is written as
`UNVERIFIED — <what to check>` rather than guessed: **an honest gap is
useful; a confident wrong answer costs a day.** 18 such markers survive in
part 2 alone, and they are content, not omissions.

**Source is authoritative when these disagree with it.** They are a dated
snapshot of a moving crate; re-verify anything load-bearing before relying
on it, and prefer a file-and-symbol citation over prose.
