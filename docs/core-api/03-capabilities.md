# pdfcer-core consumer API — Part 3: the feature capabilities

> **★ `crates/pdfce-gui/...` citations.** That crate was removed from this
> workspace in `Pass 247.0`. Every `pdfce@cce414e:crates/pdfce-gui/...`
> reference below is a *reference implementation* frozen at the last commit
> that carried it — read it with
> `git -C D:\Dev\pdfce show cce414e:crates/pdfce-gui/src/<file>` (the
> untouched backup repository) or on GitHub at `KenM76/pdfce` (archived). The shipping
> GUI is the separate `pdfcer-gui` project.

**Audience.** An engineer or agent building a new GUI shell at
`D:\dev\pdfcer-gui` against this workspace's crates, in a different session,
with no way to ask questions here. This is not rustdoc. It answers one
question per capability: *I want to build the panel for feature X — what do
I call, in what order, what must I SHOW the operator, and what will bite me?*

**Date:** 2026-08-13 · **Verified against commit:** `5c37c7c` (`main`).
Every symbol below was read out of the tree at that commit and is cited
`path:line`. Anything that could not be verified is marked
`UNVERIFIED — <what to check>`; treat those as questions, not facts.

**What this part covers**

| § | Capability | crate / module |
|---|---|---|
| 1 | **ce dimensions** — groups, scale/units, the `Pass 69.0` style cascade, `Pass 69.1` tolerance, authoring, the `/PieceInfo` sidecar | `pdfcer_dimension`, verbs on `EditSession` |
| 2 | **Forms (AcroForm)** — read, fill, flatten, author, data interchange, script census | `pdfcer_forms::{forms, forms_author, fdf, formcsv, form_script, richtext}`, `pdfcer_fonts::vartext` |
| 3 | **Annotations & markup** | `pdfcer_annot::annot`, `pdfcer_forms::annot_author` |
| 4 | **Redaction** | `pdfcer_redact` |
| 5 | **OCR substrate** (no engine wired) | `pdfcer_ocr` |
| 6 | **Print & imposition** | `pdfcer-print` |
| 7 | **Rasterising a page for display** | `pdfcer-render` |

**What this part does NOT cover — go to the sibling documents**

- Opening a file, the object model (`Object`, `Dict`, `ObjId`), the page
  tree, xref recovery, `DocumentView` → **`01-reading-and-model.md`**.
- `EditSession` mechanics, the command log, undo/redo, incremental vs.
  full-rewrite save, `SaveOptions` → **`02-editing-and-saving.md`**.

Those two are referenced by name throughout and are never re-explained here.
Every mutating call below goes through an `EditSession` and produces exactly
one undo entry unless stated otherwise.

**Terminology (project `CLAUDE.md` rule 15) — binding on any shell that
renders these words.**

- **ce dimension** — a dimension **pdfcer authors**: an annotation with a
  baked `/AP` (a `/Line` + `/IT /LineDimension` with `/Measure` for a
  length; a `/PolyLine`, `/Line` or `/Ink` tagged `/PCMeasureKind` for an
  angle, centre line or centre mark), its group and its `/PieceInfo` sidecar
  record. Authored, editable,
  deletable, re-measurable. Everything in §1.
- **pdf dimension** — a dimension already in the file, exported by CAD or
  another authoring tool. Ordinary page content. pdfcer reads it and measures
  against it and **must not silently alter it**.

Never write a bare "dimension" in the shell's own UI strings, error text,
logs or docs. The distinction is **provenance**, not representation.

**The rule that shapes this document — project rule 4, "fuzzy, never
sneaky".** Anything pdfcer **inferred** — a best-fit circle and its residual,
a snapped point, a near-parallel classification, an auto-detected form field,
an OCR word and its confidence, a substituted font, a reflow that overflows —
must be **disclosed** rather than applied silently. Each capability below
carries a mandatory **"★ What the UI must disclose"** section. A shell that
skips one ships a rule-4 violation and will not know it has.

> **What rule 4 does and does not demand (decision 059).** It is a rule about
> **disclosure**. It is not a rule about widgets, and it is emphatically not a
> licence to mark up the page.
>
> - **The commit point is SAVE.** Undo rejects, Save commits. Nothing in an
>   open `EditSession` is document state, so an inference already applied in
>   the session needs nothing in front of it. The session **is** the preview.
>   (`ARCHITECTURE.md` §11.1 is what makes this safe rather than merely
>   convenient: the dirty set is a save-time **diff against the base
>   revision**, so an undone inference cannot reach the saved bytes.)
> - **Applied content renders exactly as saved content will render.** Typing
>   reflows live and looks normal; OCR looks normal the moment the command
>   completes. **No badge, tint, red flag, dashed outline or "provisional"
>   layer drawn into the page view.** Operator, 2026-08-13: *"the nagging and
>   red flagging in the original GUI made for a lot of extra bugs in the
>   visibility when editing"* — provisional styling is a **second rendering
>   path for the same content**, and two paths drift.
> - **Disclosure lives off-canvas**: a status line, a results panel, a
>   post-command report, a properties field. Never blocking, never requiring
>   acknowledgement, never positioned relative to the document (that was the
>   earlier 2026-08-05 complaint, decision 024 §4.4).
> - **The distinction that keeps this workable:** a **pre-commit affordance**
>   is not content marking. A snap indicator, a hover highlight, a rubber-band,
>   a selection handle — these are the *cursor*, they describe what is about to
>   happen, and they are welcome. What is forbidden is styling content that has
>   **already been applied** as though it were pending.
> - **The half that survives, and it is the point of the rule:** inferences
>   the operator **cannot see** still owe an off-canvas report — invisible OCR
>   text at render mode 3, a plausible-looking font substitution, a best-fit
>   residual, an over-eager snap. **Render normally; report separately. Both.**
>
> One-line test: *would a screenshot of the editing canvas differ from a
> screenshot of the same document saved and reopened?* If yes, and the
> difference is pdfcer marking its own uncertainty, that is the defect.

**Reading the core/cli/gui state.** Taken from `docs/FEATURES.md` at this
commit. `gui [ ]` is **not** a missing feature — it is a capability whose
model and CLI are finished and whose *only* missing piece is the surface the
new shell exists to build. Those rows are flagged as **opportunities**.

---

## 1. ce dimensions

`core [x] · cli [x] · gui [x]` for authoring, groups, scale, radius/diameter
toggle, reposition, layer toggle, delete, and the two-line gesture.
`core [x] · cli [x] · gui [x]` for the **style cascade** and for
**tolerance** as well — each has its own `FEATURES.md` row (ce-dimension
style, and tolerance).

`docs/ui_specs/tool-options-dock-and-ce-dimension-properties.md`
**Amendment B (2026-08-13)** remains the written, current design for that
panel — now a description of what shipped rather than of a gap. Read it before
designing anything in this area; do not re-derive it.

**ui_specs to read**

| file | what it settles |
|---|---|
| `docs/ui_specs/pass-12.M2-dimension-tools.md` | the original tool interaction spec: scale entry, the snap surface, the fit-residual disclosure |
| `docs/ui_specs/tool-options-dock-and-ce-dimension-properties.md` | where the property surface lives; §C.11.1 the group-vs-per-ce-dimension panel; **Amendment B** = the shipped cascade and what the GUI still owes |
| `docs/ui_specs/pass-68.0-two-line-ce-dimension-gesture.md` | the two-line pick gesture, including the parallel override and the virtual apex |

### 1.1 What it can do today

- Author a ce dimension of three kinds: **linear** (with an axis
  constraint), **circular** (best-fit circle, displayed as radius *or*
  diameter — one geometry, a display flag), and **angular** (`Pass 68.0`).
  `crates/pdfcer-dimension/src/group.rs`.
- **Perimeter / path / area** over N vertices: `DimensionKind::Perimeter
  { closed, area, .. }`. `area: true` (needs `closed` and ≥3 vertices)
  measures the enclosed area (`vector::polygon_area`, shoelace, either
  winding) and labels it in the unit squared — `5184.00 pt²` uncalibrated,
  `12.96 m²` at 1 pt = 0.05 m. Written as `/Polygon` + `/IT
  /PolygonDimension` with `/Measure /A` (ISO 32000-1 §12.9 Table 262:
  `/A` converts `/X`'s units squared, so its factor is 1). The spec has no
  area intent, so the sidecar's `/Area true` is what makes it an area.
- Named **groups** carrying scale, number format (decimal / fraction /
  feet-inches), decimal marker, drafting standard (ANSI/ISO), an OCG layer,
  and a group-tier style. `group.rs`.
- A **tri-state scale**: never-set / explicit 1:1 / calibrated
  (`units.rs`). Never-set means measurements display raw page units *and
  say so*.
- The **style cascade** — factory → group → ce dimension, **per property**
  (`style.rs`), with provenance readable per property.
- **Tolerance** — symmetric, deviation, limit, basic (boxed), min, max — as
  the tenth and eleventh properties of that same cascade (`tolerance.rs`).
- **Dash and opacity** — the twelfth and thirteenth (`Pass 541.0`, G159).
  `dash: Option<LineTypeRef>` (a named line type or custom `DimDash` runs,
  `Pass 769.0`, below; the resolved `DimensionStyle::dash` stays a
  `DimDash`) (`dash.rs`): up to `MAX_DASH_RUNS` (8) dash/gap lengths in
  points, baked into the `/AP` as `[a b] 0 d` (ISO 32000-2
  §8.4.3.6) on the dimension, extension and leader lines; stroked
  terminators (open, slash) and the label stay solid, via a `q [] 0 d … S Q`
  placed **before** the terminator's path (§8.2 Figure 9 allows no graphics
  state operator inside a path object). `DimDash::SOLID` is a real value,
  not "unset": `Some(DimDash::SOLID)` keeps one member solid under a dashed
  group. `DimDash::new(&[f64])` returns `None` for a negative, non-finite,
  all-zero or over-long pattern. `opacity: Option<f64>` in `0..=1` is
  written as the annotation's `/CA` (§12.5.2 Table 166) **and** drawn into
  the `/AP` (the look as an isolated transparency group under an
  `ExtGState` `/CA`+`/ca`; ISO 32000-1 Table 170: a reader does not apply
  `/CA` over an appearance stream) — only below 1.0; `/CA` is an authored
  key, so an opaque restyle removes it and the group. A solid,
  opaque ce dimension's bytes are unchanged. ⚠️ **Breaking for struct
  literals:** `GroupStyle`, `StyleOverrides`, `StyleDefaults` and
  `DimensionStyle` gained two public fields; use `..Default::default()`.
- Author from **two picked lines**: parallel ⇒ linear, angled ⇒ angular,
  collinear ⇒ refused by name (`two_lines.rs`).
- **Centre geometry** (`centre.rs`, `centre_author.rs`; requests G322,
  G323). Two `DimensionKind` variants that measure nothing, stored, moved,
  rotated, deleted and undone exactly like any ce dimension (same sidecar
  list, same `add_dimension` / `move_dimension` / `rotate_dimension` /
  `delete_dimension`, one undo entry each):
  - `DimensionKind::CentreLine { a: Point, b: Point }` — a plain `/Line`
    with **no `/IT` and no `/Measure`** (ISO 32000-1 §12.5.6.7 Table 175
    allows only LineArrow/LineDimension for `/IT`), `/Contents` "Centre
    line", stroked with `DimensionStyle::centre_line_stroke()` (§8.4.3.6).
    **The ce dimension's own `dash` is never read**: a group that dashes its
    measurements does not turn its centre lines into hidden lines. The dash
    is `centre.line.dash` when a tier sets one, else the long-short-long
    centre-line pattern of the group's standard (`centre_line_dash()`: ANSI
    `[54 9 9 9]`, ISO `[24w 3w w 3w]`), either one stretched so both ends
    are long dashes; solid when the line is shorter than one cycle plus a
    long dash. Lists as `kind=centre-line`.
  - `DimensionKind::CentreMark { fit: FitCircle, mark: CentreMarkSpec }` —
    a standalone cross, an `/Ink` annotation (§12.5.6.13 Table 182) whose
    `/InkList` is the drawn strokes, `/Contents` "Centre mark". Lists as
    `kind=centre-mark`.
  - `DimensionKind::Circular` gained **`centre_mark: Option<CentreMarkSpec>`**:
    `Some` draws the cross inside the radius/diameter ce dimension's own
    `/AP`, so the measurement and its mark are **one object** — one place,
    one move, one rotate (the cross turns with the leader), one delete, one
    undo. A field rather than a linked second object because a link would
    need its own consistency rules (delete one, keep the other?) and two
    undo entries. With a mark and no stored `text_distance` the label
    defaults **outside** the rim (`max(radius, 40 pt)`), since inside it
    would sit on the cross. ⚠️ **Breaking for struct literals:** add
    `centre_mark: None`.
  - `CentreMarkSpec { extension_lines: bool, angle: f64 }`, `Default` =
    no extension lines, 0°; `turned(degrees)`. `#[non_exhaustive]` is NOT
    set, so a literal works.
  - **Mark size is a style field**, `centre_mark_size: Option<CentreMarkSize>`
    on `GroupStyle` / `StyleOverrides` / `StyleDefaults` (factory
    `TextHeight(0.5)`, the ANSI/ISO convention) and resolved on
    `DimensionStyle`; `DimensionStyle::centre_mark_arm() -> f64` is the arm
    length in points. `CentreMarkSize::{TextHeight(f64), Fixed(f64)}`, with
    `arm(text_height)`, `is_valid()`, `parse("text:F" | "fixed:PT")` and
    `token()` (the inverse). Extension lines, when on, start `2 × arm` from
    the centre and end `arm` past the rim. A new public field: struct
    literals of the four style types need it.
  - `author_centre_line(&PickedLine, &PickedLine, ParallelPolicy, overshoot: f64) -> Result<CentreLineAuthoring, CentreLineRefusal>`
    — parallel ⇒ the midline over the overlap of the two lines; angled ⇒
    the bisector of the wedge the picks select (the same rule as an angular
    ce dimension), over the overlap of both lines projected onto it. Each
    end runs `overshoot` past the overlap (`DEFAULT_CENTRE_LINE_OVERSHOOT`
    = 9 pt), except a bisector never runs back through its apex.
    `CentreLineAuthoring { kind, relation, measured_angle_degrees,
    forced_parallel, overlap }` carries what a shell must disclose (rule
    4), as for two-line ce dimensions. `CentreLineRefusal::{Collinear,
    Degenerate, NoOverlap, BadOvershoot}` (`thiserror`, each a sentence an
    operator can read). Nothing is written by this function; pass `kind` to
    `add_dimension`.
  - **Snap targets** (for the vector snap engine; the engine itself is not
    wired here): `DimensionRecord::centre_snap_points(&self, group: &Group)
    -> Vec<CentreSnapPoint>` resolves the record's style and returns
    `CentreSnapPoint { point, role: CentreSnapRole }`, role ∈ `LineEnd`,
    `LineMidpoint` (centre line), `MarkCentre`, `ArmEnd`, `ExtensionEnd`
    (mark, standalone or on a circular). `DimensionKind::centre_snap_points(style)`
    and `centre_snap_segments(style) -> Vec<(Point, Point)>` (the drawn
    strokes, for snap-along) are the style-explicit forms. Empty for every
    other kind. `DimensionKind::is_centre_geometry()` is true for
    `CentreLine` / `CentreMark`; `centre_mark_centre() -> Option<Point>` is
    the cross's centre on a mark or a marked circular.
  - **Refusals:** `add_dimension` refuses a centre line with non-finite or
    coincident ends, or a mark (standalone or on a circular) without a
    finite centre and a positive radius, as
    `EditError::CentreGeometryDegenerate { reason }`, before writing.
    `set_dimension_label` and `place_dimension` refuse centre geometry with
    `EditError::CentreGeometryHasNoLabel { id }`; the vertex verbs refuse
    it with `DimensionHasNoVertices`.
  - `AUTHORED_ANNOT_KEYS` gained `/InkList`, so a regenerated mark replaces
    its strokes. A document holding centre geometry or a mark size writes
    sidecar version 6.
  - CLI: `pdfcer centre-line IN --points "x,y x,y  x,y x,y" [--picks "x,y x,y"]
    [--overshoot PT] [--treat-as-parallel] [--group N] [--page N] -o OUT`;
    `pdfcer centre-mark IN (--circle cx,cy,r | --points "x,y x,y x,y ...")
    [--measure none|radius|diameter] [--extension-lines] [--angle DEG] -o OUT`;
    `group-style` / `dimension-style --centre-mark-size text:F|fixed:PT`.
- **The circle of a radius/diameter ce dimension** (`Pass 766.0`, G329).
  - `DimensionKind::Circular::show_circle: bool` — `false` bakes no circle
    (leader, label and any centre mark stay, and the circle leaves the
    `/BBox`). Sidecar `/ShowCircle false`, written only when hidden; absent
    reads `true`. Snap targets on a hidden circle carry `drawn: false`.
    ⚠️ **Breaking for struct literals:** add `show_circle: true`.
  - `EditSession::set_circular_circle_shown(id, shown: bool) -> Result<(),
    EditError>` — one undo entry, **commits even on a no-op** (like
    `set_dimension_display`); `NotACircularDimension { id }` for any other
    kind, `DimensionNotFound` for an unknown id, both before mutating.
  - **The circle's stroke is a style property**, `circle: PartStroke` on
    `StyleDefaults` (factory `PartStroke::FOLLOW`), `GroupStyle`,
    `StyleOverrides` and the resolved `DimensionStyle`. `PartStroke { dash:
    Option<LineTypeRef>, width: Option<f64>, color: Option<Color> }` cascades
    **per field** (ce dimension → group → factory, `PartStroke::or`), and a
    field unset everywhere follows the ce dimension's own `dash` /
    `line_width` / `color`. Read the drawn stroke from
    `DimensionStyle::circle_stroke() -> ResolvedStroke { dash, width, color }`
    (`line_stroke()` is the lines'). Both types are `#[non_exhaustive]`:
    build with `PartStroke::FOLLOW.with_dash(..).with_width(..).with_color(..)`
    and `ResolvedStroke::new(dash, width, color)`; `is_follow()`, `count()`,
    `resolve(main, standard: DimStandard, scale: f64)` (a named dash is
    derived at the part's own width). The type is per-part so later parts (extension lines,
    the leader) reuse it. `width` is not validated by core, as `line_width`
    is not; the CLI refuses a non-positive one.
  - **Opacity is not per part**: it is the annotation's `/CA` (ISO 32000-1
    §12.5.2 Table 166), one value for the whole ce dimension.
  - Bake: a circle whose resolved stroke equals the lines' is emitted
    byte-identical to before; otherwise it is stroked inside its own `q … Q`
    setting only the differing colour, `w` and `d`.
  - Sidecar `/Circle << /Dash /LineWidth /Color >>` on a group or ce
    dimension, written only when some field is set. A document with a hidden
    or restyled circle writes **sidecar version 7**; an older build refuses
    to edit it.
  - `StyleProvenance` gains `circle_dash`, `circle_width`, `circle_color`;
    `each()` now returns **17** entries (`"circle-dash"`, `"circle-width"`,
    `"circle-color"`). ⚠️ **Breaking** for a literal of any of the four
    style types (add `circle`) and for code sized to 14.
  - CLI: `pdfcer dimension-circle IN --dimension N --circle shown|hidden -o
    OUT`; `dimension-style` / `group-style --circle-dash 6,2 --circle-width
    0.35 --circle-color 0,0,1`, `--clear circle-dash,circle-width,circle-color`;
    `dimension-list` prints `circle=hidden`, and `--style` lists the three
    resolved values with their source.
- **A placed ce dimension's centre mark is editable** (`Pass 767.0`, G330).
  `EditSession::set_centre_mark(id, Option<CentreMarkSpec>) ->
  Result<CentreMarkOutcome, EditError>` sets or clears a `Circular`'s
  `centre_mark` and replaces a standalone `CentreMark`'s `mark`, keeping the
  id, group, fit, style and placement; clearing a standalone mark is refused
  (`CentreMarkRequired`), any other kind is `NotACentreMarkHost`. Preflight
  `centre_mark_host(id) -> Option<CentreMarkHost>`. `CentreMarkOutcome {
  label_moved }` reports a `Circular` label that moved outside or back inside
  the rim (only when no `text_distance` is stored). Detail and refusals: 02's
  verb row. CLI: `pdfcer dimension-centre-mark`.
- **A placed centre line's ends are draggable** (`Pass 768.0`, G335) through
  `move_dimension_vertex` at index 0 (`a`) or 1 (`b`), with empty labels;
  insert/remove refuse (`DimensionVertexCountFixed`) and coincident ends
  refuse (`CentreGeometryDegenerate`). CLI: `pdfcer dimension-vertex`.
- **A ce dimension's point can follow centre geometry** (`Pass 770.0`,
  G332). `DimensionRecord.anchors: Vec<(usize, Anchor)>` binds a measured
  point to a centre mark's or circle's centre, a centre line's end,
  midpoint or axis, or a circle's rim (`AnchorRole`, `ArcCondition`).
  Moving, rotating or reshaping the target re-solves every dependent in the
  same undo entry; deleting it detaches them (points stay). Verbs, refusals
  and the follow rules: 02's `set_dimension_anchor` row.
  - Other edits (`Pass 770.1`): `set_centre_mark` re-solves and lists the
    target's dependents (no point moves; a cleared mark keeps a
    `MarkCentre` anchor valid). `paste_objects` re-points an anchor at the
    pasted target when both were copied, and detaches (disclosed) when only
    the dependent was. Page rotate, crop, media resize and box edits change
    no user-space coordinate, so anchors are untouched; `scale_pages`
    refuses a page with ce dimensions; a page copy carries both together.
  - ★ **Disclose** `last_anchor_resolutions()` after every move, rotate,
    vertex, delete, centre-mark change or paste: each `Resolved` is a ce dimension whose value changed
    (or which stopped following) without being named. Show an
    `AnchorState::Unsolvable` reason on the dependent's properties.
  - Snap: `CeDimensionTarget.anchor: Option<Anchor>` (`with_anchor(role)`)
    is the anchor a snap onto centre geometry implies — a centre line's
    end/midpoint/axis, a circle target's centre (`MarkCentre`) or rim
    (`Rim(Min)`, the safe default; offer Max). Tangent and arm snaps carry
    none. Pass it to `add_dimension_anchored`.
  - Carry: insert, merge and assemble renumber anchor targets with their ce
    dimensions; an anchor whose target was not brought across is cleared and
    counted (`InsertOutcome` / `MergeOutcome` /
    `AssembleReport.ce_dimension_anchors_detached`) — disclose the count.
  - Sidecar **version 11** when any anchor is stored (`/Anchors`); without
    one the version is unchanged. ⚠️ **Breaking**: a `DimensionRecord`
    literal must add `anchors`.
- **Centre lines and centre marks have their own stroke** (`Pass 772.0`,
  G334). `centre: CentreStyle { line: PartStroke, mark: PartStroke }` on
  `StyleDefaults` (factory `CentreStyle::INHERIT`), `GroupStyle`,
  `StyleOverrides` and the resolved `DimensionStyle`; each field cascades
  ce dimension → group → factory (`CentreStyle::or`). `#[non_exhaustive]`:
  build with `CentreStyle::INHERIT.with_line(..).with_mark(..)`;
  `is_inherit()`, `count()`.
  - Unset fields: width and colour follow the lines'. An unset **line**
    dash is the standard's centre pattern; an unset **mark** dash is solid.
    Neither ever follows `dash`, so `None` here means "the factory centre
    pattern", not "follow the lines" as it does for `circle`.
  - Read the drawn strokes from `DimensionStyle::centre_line_stroke()` and
    `centre_mark_stroke() -> ResolvedStroke`. The mark stroke covers the
    cross and its extension lines, standalone or inside a `Circular`.
  - `/C` of a centre line or standalone mark is its own colour.
  - Bake: unset everywhere is byte-identical to before (including the
    `q [] 0 d … Q` a mark always got under a dashed group). A mark inside
    a `Circular` that differs from the lines strokes in its own `q … Q`.
  - **Dash fit disclosure**: `DimensionKind::centre_line_dash_fit(style) ->
    Option<DashFit>` (`None` for any other kind); `DashFit::{Nominal,
    Stretched, SolidTooShort}` (`#[non_exhaustive]`), `token()` gives
    `"nominal"`, `"stretched"`, `"solid-too-short"`. Any even-length pattern
    fits (odd ones are doubled, §8.4.3.6).
  - `DimensionKind::reads_style_field(name) -> bool` says whether a kind's
    bake reads a style field named as `StyleProvenance::each()` names it,
    so a properties panel can grey out the rows that cannot change it.
  - Sidecar `/Centre << /Line <<..>> /Mark <<..>> >>`, written only when a
    field is set; a document with one writes **sidecar version 8** (7 when
    only a circle is styled).
  - `StyleProvenance` gains `centre_line_dash`, `centre_line_width`,
    `centre_line_color`, `centre_mark_dash`, `centre_mark_width`,
    `centre_mark_color`; `each()` returns **23**. ⚠️ **Breaking** for a
    literal of any of the four style types (add `centre`) and code sized
    to 17.
  - CLI: `dimension-style` / `group-style --centre-line-dash 12,3
    --centre-line-width 0.25 --centre-line-color 0,0,1 --centre-mark-dash
    --centre-mark-width --centre-mark-color`, `--clear centre-line-dash,…`;
    `dimension-list` prints `dash_fit=` on a centre line and `--style` the
    six values; `centre-line` prints the fit before its save line.
- **A centre mark's extension lines have a gap, a reach and a line font**
  (`Pass 771.0`, G333). `CentreStyle` gains `mark_gap`,
  `mark_extension: Option<CentreMarkSize>` and `mark_line_font:
  Option<bool>` (builders `with_mark_gap`, `with_mark_extension`,
  `with_mark_line_font`), cascading like the strokes.
  - An extension line runs from `arm + gap` to `radius + extension` along
    each arm. Unset, both are the arm length, so existing marks bake
    byte-identical. Resolved values: `DimensionStyle::centre_mark_gap()`,
    `centre_mark_extension()` (points), `centre_mark_line_font()`.
  - Line font on: each extension line is stroked on its own in the
    centre-line dash (`centre_line_stroke().dash`) fitted to its length,
    in the mark's width and colour, inside the mark's `q … Q`; the cross
    keeps the mark's dash.
  - **★ Disclose** `DimensionKind::centre_mark_extension_lines_drawn(style)
    -> Option<bool>`: `Some(false)` when extension lines are asked for but
    the gap reaches past the rim plus the extension, so none are drawn;
    `None` when the kind has no mark or its mark asks for none. Snaps
    (`ExtensionEnd`) and `/InkList` follow the drawn geometry.
  - Sidecar `/MarkGap`, `/MarkGapKind`, `/MarkExtension`,
    `/MarkExtensionKind`, `/MarkLineFont` inside `/Centre`; a document with
    one writes **sidecar version 9** (8 for strokes only).
  - `StyleProvenance` gains `centre_mark_gap`, `centre_mark_extension`,
    `centre_mark_line_font`; `each()` returns **26**. ⚠️ **Breaking** for
    code sized to 23.
  - CLI: `--centre-mark-gap fixed:3|text:0.5`, `--centre-mark-extension`,
    `--centre-mark-line-font true|false` on `dimension-style` /
    `group-style`, `--clear` for each; `dimension-list` prints
    `extension_lines_drawn=` on every mark asking for extension lines, and
    `centre-mark` prints it when `false`.
- **Named drafting line types and a line-type scale** (`Pass 769.0`, G331,
  `line_type.rs`). `#[non_exhaustive] enum LineType { Continuous, Hidden,
  Phantom, Chain, Center, Stitch }`: `ALL`, `token()` (lower-case),
  `parse(&str)` (case-insensitive, `centre` accepted), `runs(standard,
  width, scale) -> DimDash`. `enum LineTypeRef { Named(LineType),
  Custom(DimDash) }` (`Default` = `Custom(SOLID)`, `From<LineType>`,
  `From<DimDash>`, `runs`, `line_type() -> Option<LineType>`, `is_named()`)
  is now the type of every `dash` field in `StyleDefaults`, `GroupStyle`,
  `StyleOverrides` and `PartStroke`; a name is stored, never its runs.
  - Runs: ANSI in points (hidden `9 4.5`, phantom `45 9 9 9 9 9`, chain
    `18 9 dot 9`, center `54 9 9 9`, stitch `4.5 4.5`); ISO 128-20 in
    multiples of the line width (hidden `12 3`, phantom `24 3 dot 3 dot 3`,
    chain and center both `24 3 dot 3`, stitch `3 3`). A dot is drawn one
    line width long. Each run is multiplied by the scale; dots are not.
    Custom runs are never scaled. Stitch's numbers are pdfcer's own (no
    standard gives one); Chain Thick is left out of `ALL`.
  - `line_type_scale: Option<f64>` on `GroupStyle` / `StyleOverrides`,
    `f64` on `StyleDefaults` (factory 1.0) and `DimensionStyle`, cascading
    like every property. `DimensionStyle::line_type: LineTypeRef` is the
    resolved choice and `dash` its runs at the lines' width.
    `circle_line_type()`, `centre_line_type()` (factory `Named(Center)`),
    `centre_mark_line_type()` report the parts' choices; a part following a
    named type is re-derived at its own width. The factory centre line is
    `LineType::Center.runs(..)` and bakes byte-identical at scale 1.
  - Refusal: `EditError::LineTypeScaleOutOfRange { value }` from
    `set_group_style` / `set_dimension_style` for a scale that is not finite
    and positive, before anything changes. `line_type_scale_in_range(f64)`
    is the same test for a shell.
  - Sidecar: `/Dash` is a Name for a line type, an array for runs;
    `/LineTypeScale` a Real. A document with either writes **sidecar
    version 10**; custom runs alone stay at 9 or below. An unknown name
    reads as unset.
  - `StyleProvenance` gains `line_type_scale`; `each()` returns **27**, the
    new entry last so positional indexes are unchanged. ⚠️ **Breaking:** the
    `dash` field types above, `PartStroke::resolve`'s signature, two new
    public `DimensionStyle` fields, `MAX_DASH_RUNS` 4 → 8, and code sized
    to 26.
  - Not done: a main-line dash is not fitted to the line's length (only
    centre lines are, as before).
  - CLI: `--dash hidden|phantom|chain|center|stitch|continuous|solid|3,1.5`
    and `--line-type-scale 2` on `dimension-style` / `group-style`, `--clear
    line-type-scale`; the part dash flags take names too. `dimension-list
    --style` prints `dash=`, `circle-dash=`, `centre-line-dash=`,
    `centre-mark-dash=` as a name when one is chosen (the factory centre
    line now lists `center`, not its runs) and `line-type-scale=`.
- Reposition (drag or numeric), toggle the group's layer, delete
  (annotation + `/AP` + sidecar record together).

### 1.2 What it cannot do today

- **No per-ce-dimension scale.** Deliberate, and a refusal rather than an
  omission — `style.rs`. Scale lives on the group.
- **The ISO 286 fit classes are not implemented** —
  `swTolFIT`/`swTolFITWITHTOL`/`swTolFITTOLONLY`, plus block and general
  tolerance. Reason stated at `tolerance.rs`: the reference RAG flags
  its own class list as `UNVERIFIED`, and a wrong `H7/g6` deviation is a
  manufacturing defect. `FEATURES.md`.
- **Re-measure a placed ce dimension** (change what it measures, keep id /
  group / placement) — planned, not built. `FEATURES.md`.
- **Drag a ce dimension's extension lines** — planned. `FEATURES.md`.
- **Select/delete a ce dimension from the canvas** — planned;
  `EditSession::dimension_rects` gives you the hit rectangles today but the
  selection model is not there. `FEATURES.md`.

### 1.3 Entry points and the types that flow

**The call shape: a feature handle (decision 234, `Pass 805.0`).** Every
ce dimension verb lives on a handle, not on `EditSession` itself:

- `session.dimensions()` returns `Dimensions<'_>` (`Copy`, borrows the
  session shared) for the 13 read verbs: `dimension_model`,
  `dimension_preview`, `new_dimension_preview`, `new_dimension_preview_on`,
  `dimension_rects`, `dimension_groups_on_page`, `vertex_edit_preview`,
  `dimension_for_annotation`, `dimension_anchors`, `anchor_dependents`,
  `last_anchor_resolutions` (returns a slice borrowed for the session's
  lifetime), `centre_mark_host`, `dimension_display`.
- `session.dimensions_mut()` returns `DimensionsMut<'_>` (borrows it
  exclusively) for the 30 mutating verbs; call one verb per handle, e.g.
  `session.dimensions_mut().add_dimension(..)?`.

Names, arguments, return types and errors are unchanged. The tables below
write `EditSession::<verb>` for brevity: read it as
`EditSession::dimensions().<verb>` (read) or `dimensions_mut().<verb>`
(mutate). The form-field verbs follow the same shape through `forms()` /
`forms_mut()`; see §2.

**Read (no mutation).**

| call | returns |
|---|---|
| `EditSession::dimension_model(&self) -> DimensionModel` | the whole model, cloned out of the `/PieceInfo` sidecar |
| `EditSession::dimension_rects(&self, page_index) -> Vec<(DimensionId, [f64;4])>` | hit rectangles for the canvas, filtered by the annotation's own `/P` |
| `EditSession::dimension_groups_on_page(&self, page_index) -> Vec<GroupId>` | which groups have members on this page |

`DimensionModel` (`dimension/group.rs`) is the authoritative model:
`groups()` / `dimensions()` / `group(id)` / `dimension(id)` /
`members(group)` / `member_count(group)` / `display(id)`
(`group.rs`). It is a **snapshot**; mutating it does not touch the
document. Every persistent change goes through an `EditSession` verb below.
Its own `add_group` / `add_group_with_format` / `add_dimension` (for a shell
building a scratch model, e.g. a preview) return `Result<_, ModelError>`
(`ids.rs`): an id is never given out twice in a document's life, so a
deleted id stays retired across save and reload (`/NextGroup`, `/NextDim`)
and an exhausted counter is `GroupIdsExhausted` / `DimensionIdsExhausted`,
never a wrap. `/Private` keys pdfcer does not own are written back as read
(X172).

**Mutate — every one of these is one undo entry.**

| call | returns |
|---|---|
| `add_dimension(page_index, group: GroupId, kind: DimensionKind)` | `Result<(ObjId, DimensionId), EditError>` |
| `add_dimension_group(name: &str, unit: Unit)` | `Result<GroupId, EditError>` |
| `add_dimension_group_with_format(name: &str, format: NumberFormat)` | `Result<GroupId, EditError>` — the group's unit and fraction style as given (`reduce: false` keeps one denominator) |
| `set_group_scale(group, scale: ScaleState, format: NumberFormat)` | `Result<usize, EditError>` — members **regenerated** |
| `set_group_unit(group, unit: Unit)` | `Result<usize, EditError>` — members **regenerated**; the calibration is converted (1000 mm reads 3.28 ft), the format becomes the unit's default with the decimal marker kept |
| `set_group_standard(group, …)` | `Result<usize, EditError>` |
| `set_group_style(group, style: GroupStyle)` | `Result<usize, EditError>` — members **regenerated** |
| `set_dimension_style(dimension, style: StyleOverrides)` | `Result<usize, EditError>` — always this one member |
| `set_dimension_display(dimension, show_diameter: bool)` | `Result<(), EditError>` — circular only |
| `set_circular_circle_shown(dimension, shown: bool)` | `Result<(), EditError>` — circular only; commits on a no-op |
| `set_centre_mark(dimension, mark: Option<CentreMarkSpec>)` | `Result<CentreMarkOutcome, EditError>` — circular or standalone mark; commits on a no-op |
| `centre_mark_host(dimension)` | `Option<CentreMarkHost>` — preflight for the above |
| `set_dimension_anchor(dimension, point, anchor: Option<Anchor>)` | `Result<AnchorOutcome, EditError>` — one point, set or cleared, solved at once |
| `add_dimension_anchored(page_index, group, kind, anchors: &[(usize, Anchor)])` | `Result<(ObjId, DimensionId), EditError>` — placed solved, one undo entry |
| `dimension_anchors(&self, dimension)` | `Vec<(usize, Anchor, AnchorState)>` — read-only |
| `anchor_dependents(&self, target)` | `Vec<DimensionId>` — read-only |
| `last_anchor_resolutions(&self)` | `&[Resolved]` — what the last command re-solved or detached |
| `set_dimension_area(dimension, area: bool)` | `Result<(), EditError>` — closed perimeter, ≥3 vertices |
| `place_dimension(dimension, offset: f64, text_along: f64)` | `Result<(), EditError>` |
| `set_dimension_extension_gap(dimension, end: DimensionEnd, gap: Option<f64>)` | `Result<(), EditError>` — linear only; `None` = the standard's gap |
| `dimension_preview(&self, id, moved: &DimensionKind)` | `Result<DimensionPreview, EditError>` — read-only |
| `new_dimension_preview_on(&self, page_index, group: GroupId, kind: &DimensionKind)` | `Result<DimensionPreview, EditError>` — read-only; the placing preview on a page, its `/UserUnit` applied |
| `dimension_display(&self, id: DimensionId)` | `Option<MeasurementDisplay>` — read-only; the value as the label states it, the page's `/UserUnit` applied |
| `new_dimension_preview(&self, group: GroupId, kind: &DimensionKind)` | `Result<DimensionPreview, EditError>` — read-only; the `/AP` `add_dimension` would write |
| `move_dimension(dimension, dx, dy)` | `Result<(), EditError>` |
| `toggle_dimension_layer(group, visible: bool)` | `Result<bool, EditError>` |
| `delete_dimension(dimension)` | `Result<(), EditError>` — annotation + `/AP` + sidecar together |

**Pure helpers a panel calls without an `EditSession`** (all in
`pdfcer_dimension`, re-exported at `dimension/mod.rs`):

- `resolve_style(&Group, &StyleOverrides) -> DimensionStyle` — `style.rs`
- `style_provenance(&Group, &StyleOverrides) -> StyleProvenance` — `style.rs`
- `DimDash::new(&[f64]) -> Option<DimDash>`, `DimDash::SOLID`, `pattern()`, `is_solid()`; `opacity_in_range(f64) -> bool` — `dash.rs`
- `LineType::runs(self, DimStandard, width, scale) -> DimDash`, `LineType::parse(&str) -> Option<LineType>`, `LineTypeRef::runs(..)`; `line_type_scale_in_range(f64) -> bool` — `line_type.rs`
- `preview_group_scale(ScaleEntry) -> Option<ScalePreview>` — `units.rs`
- `ScaleEntry::real_length_on(&Page, measured_user_units, real_length, Unit) -> ScaleEntry` — `units.rs`. Request G287. **The calibration rule:** a group's scale is real units per point (1/72 inch) of paper, and a label is `user-space length x /UserUnit x scale`, so one scale means the same real length per inch of paper on every page whatever its `/UserUnit`. `ScaleEntry::RealLength::drawn_pdf_length` is therefore in points: pass `DimensionKind::measured_points()` through this constructor with the page the reference line is on, never straight in. On a `/UserUnit` 1 page the two are equal. `ScaleEntry::Ratio` is paper to real and needs no page. CLI: `group-set-scale --drawn 100 --drawn-page 3`.
- `format_measurement(points, ScaleState, NumberFormat) -> MeasurementDisplay` — `units.rs`
- `format_measurement_on(&Page, measured_user_units, ScaleState, NumberFormat) -> MeasurementDisplay` — `units.rs`. A length measured on a page: user units times the page's `/UserUnit` (`Page::user_unit`, ISO 32000-1 §14.11.2 Table 30), then `format_measurement`. Use it for any length a tool measures on a page (G277); `format_measurement` alone under-reads a page whose `/UserUnit` is 2 by half.
- `user_units_from_measurement_on(&Page, typed: &str, ScaleState, NumberFormat) -> Result<f64, LengthParseError>` — `measurement_parse.rs`. The inverse of `format_measurement_on`: the page length in user units whose readout is `typed`, so a box showing a scaled length ("2.4 m") can be typed into and applied (G325). Reads everything `parse_length` does plus `km`/`yd`/`mi`/`pt`, the format's decimal marker, a leading `-` and zero. A bare number is in the group's top unit; another unit converts through the calibration; `OneToOne` reads the unit at true scale; `NeverSet` reads a bare number as points and a unit-bearing length as that length on the paper; `pt` is always printed points. Divides by `/UserUnit`. `LengthParseError::UnusableScale` for a scale or `/UserUnit` that is not positive and finite. CLI: `group-length`.
- `DimensionKind::display_on(user_unit: f64, ScaleState, NumberFormat) -> MeasurementDisplay` — `group.rs`. `display_with` for a page whose `/UserUnit` is `user_unit`: a length times it, an area times its square, an angle unchanged. `display_with` is this at 1.0.
- `DimensionStyle::user_unit: f64` (default 1.0) and `DimensionStyle::on_user_unit(f64) -> DimensionStyle` — `author.rs`. The page's `/UserUnit` the label and `/Measure` are baked with; `EditSession` sets it from the ce dimension's page, so a caller of `author_dimension` directly sets it itself. **A new public field: a `DimensionStyle { .. }` literal outside the crate needs it** (or start from `DimensionStyle::new()` / `resolve_style`). The `/Measure` `/X` conversion factor carries it, because §12.9 states that factor per default user space unit.
- `ScaleState::in_unit(from: Unit, to: Unit) -> ScaleState` — the same calibration for a different top unit. A `Calibrated { scale }` is real units **in the group's unit** per point, so it must be converted whenever the unit it is read in changes; `resolve_style` does this for a per-ce-dimension unit override and `set_group_unit` for the group. A front end that converts on its own should call this instead.
- `format_angle_degrees(degrees, NumberFormat) -> String` — `units.rs`
- `format_area_measurement(square_points, ScaleState, NumberFormat) -> MeasurementDisplay` — `area.rs`; `area_unit_label(NumberFormat)` (`"m²"`) and `area_places(NumberFormat)` (a fraction or feet-inches format falls back to 2 decimals)
- `parse_length(&str, default_unit: Unit) -> Result<ParsedLength, LengthParseError>` — `length_parse.rs`. A typed length calibrates a scale, so it refuses rather than guesses: a hyphen between feet and inches must have inches after it, and only one; with inches present neither part takes a sign; no part of a mixed number and no denominator takes a sign, and a mixed number's whole part is an integer; a comma only separates whole groups of three in the integer part (`1,5 m` is refused, not read as 15 m); `inf`/`nan` are not numbers. Any whitespace (U+00A0, U+2009) may separate a whole from its fraction. Over `MAX_LENGTH_VALUE` (1e9) of its unit is `LengthParseError::TooLarge`; text over `MAX_LENGTH_INPUT_CHARS` (64) is `TooLong`, refused before it is copied (X171).
- `fit_circle_taubin(&[Point]) -> Option<FitCircle>` / `fit_circle_taubin_refined` — `fit.rs`, `fit.rs`. `None` for a near-singular fit (relative test) or a circle whose centre ± radius leaves ±1e9 (Pass 807.0)
- `author_from_two_lines(&PickedLine, &PickedLine, ParallelPolicy, TwoLinePlacement) -> Result<TwoLineAuthoring, TwoLineRefusal>` — `two_lines.rs`
- `author_centre_line(&PickedLine, &PickedLine, ParallelPolicy, overshoot: f64) -> Result<CentreLineAuthoring, CentreLineRefusal>` — `centre.rs`; see §1.1 "Centre geometry"
- `DimensionRecord::centre_snap_points(&self, &Group) -> Vec<CentreSnapPoint>` — `centre.rs`; the snap targets of a centre line or mark
- `author_dimension(&DimensionKind, DimensionStyle) -> AuthoredDimension` — `author.rs`; the `/AP` baker. `AuthoredDimension::label` (`author.rs`) is **the exact string baked into the page** — see trap (b).

Geometry the canvas needs comes from `pdfcer_vector`:
`decompose_page(&DocumentView, &Page, Matrix) -> Result<PageObjects, ContentError>`
(`vector/decompose.rs`), then
`snap_candidates(Point, &SnapConfig, &PageObjects) -> Vec<SnapCandidate>`
(`vector/snap.rs`; `snap_candidates_with_markups` to include the page's
markups, or with `objects().page_snap_geometry` every page object,
`01-reading-and-model.md` §10.4) and
`linepick::pick_line_in_page(&PageObjects, Point, tolerance) -> Option<PickedLine>`
(`vector/linepick.rs`).

**★ The signature is unchanged but `PickedLine` IS NOT**, as of `Pass 138.0`:
its first field went from `object_index: usize` to `target: HitTarget`,
because the picker now searches form-XObject contents as well as the page's
own objects and a `usize` cannot name a leaf. Full account, including why the
migration helper returns an `Option` rather than a sentinel, in
`01-reading-and-model.md` §10.5. **This is the one breaking change in that
Pass; everything else is additive.**

### 1.4 Minimal worked sequences

**(a) Calibrate a group, then author a linear ce dimension.** This is the
shape the integration test uses —
`crates/pdfcer-core/tests/dimension_roundtrip.rs`.

```rust
use pdfcer_dimension::{
    DEFAULT_GROUP_ID, DimensionKind, NumberFormat, ScaleEntry, ScaleState, Unit,
    preview_group_scale,
};
use pdfcer_model::document::Document;
use pdfcer_core::edit::EditSession;
use pdfcer_vector::{AxisConstraint, Point};
use pdfcer_model::writer::SaveOptions;

fn calibrate_and_dimension(bytes: Vec<u8>) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut session = EditSession::new(Document::from_bytes(bytes)?);

    // 1. PREVIEW the scale. Pure arithmetic, no mutation — this is what the
    //    operator sees before he accepts (ui-spec §4.2/§4.5).
    let preview = preview_group_scale(ScaleEntry::RealLength {
        drawn_pdf_length: 42.3,
        real_length: 25.0,
        unit: Unit::DecimalFeet,
    })
    .ok_or("degenerate scale entry — show nothing to accept")?;
    // preview.scale, preview.unit, preview.ratio_label are the disclosure.

    // 2. Commit it. Every wired member's baked /AP is regenerated.
    let _regenerated = session.set_group_scale(
        DEFAULT_GROUP_ID,
        ScaleState::Calibrated { scale: preview.scale },
        NumberFormat::decimal(preview.unit, 2),
    )?;

    // 3. Author. Additive: /Line + /IT /LineDimension + baked /AP + /OC to the
    //    group's OCG + /Measure mirror + /PieceInfo sidecar, ONE undo entry.
    let (_annot_id, _dim_id) = session.add_dimension(
        0,
        DEFAULT_GROUP_ID,
        DimensionKind::Linear {
            a: Point::new(100.0, 200.0),
            b: Point::new(300.0, 200.0),
            constraint: AxisConstraint::Horizontal,
            offset: 0.0,
            text_along: 0.0,
            extension_gap: [None; 2],
        },
    )?;

    Ok(session.to_incremental_bytes(&SaveOptions::identity())?.0)
}
```

**(b) Author from two picked lines, with the disclosure the gesture owes.**
Mirrors `pdfce@cce414e:crates/pdfce-gui/src/measure_tool.rs:459-469`.

```rust
use pdfcer_dimension::{
    DEFAULT_GROUP_ID, TwoLinePlacement, TwoLineRefusal, author_from_two_lines,
};
use pdfcer_vector::linepick::{ParallelPolicy, PickedLine, measured_angle_degrees};

struct Disclosure {
    measured_angle_degrees: Option<f64>,
    forced_parallel: bool,
    apex_is_real: Option<bool>,
    is_linear: bool,
}

fn two_line_preview(
    a: &PickedLine,
    b: &PickedLine,
    epsilon_degrees: f64, // Settings::parallel_epsilon_degrees — NEVER a literal
    operator_ticked_treat_as_parallel: bool,
) -> Result<(pdfcer_dimension::DimensionKind, Disclosure), TwoLineRefusal> {
    let mut policy = ParallelPolicy::from_setting(epsilon_degrees);
    if operator_ticked_treat_as_parallel {
        policy = policy.forcing_parallel();
    }
    let authored = author_from_two_lines(a, b, policy, TwoLinePlacement::default())?;

    // Everything the shell must SHOW comes back with the result. Do not
    // re-measure in the shell: a shell-side re-measure is how a disclosure
    // comes to contradict the ce dimension it describes (two_lines.rs).
    let d = Disclosure {
        measured_angle_degrees: authored.measured_angle_degrees,
        forced_parallel: authored.forced_parallel,
        apex_is_real: authored.apex_is_real(),
        is_linear: authored.is_linear(),
    };
    let _ = measured_angle_degrees; // available separately, for the pre-pick hint
    Ok((authored.kind, d))
}
// …then, only after the operator commits:
//   session.add_dimension(page_index, DEFAULT_GROUP_ID, kind)?;
```

**(c) Render the inherited-vs-overridden state of one ce dimension's style
— the Properties panel.** (Shipped in `pdfcer-gui`; this is the recipe a *new*
shell needs to rebuild it, not a gap. See the G018 correction in §1.)

```rust
use pdfcer_dimension::{StyleOverrides, StyleSource, resolve_style, style_provenance};

fn style_rows(session: &pdfcer_core::edit::EditSession, dim: pdfcer_dimension::DimensionId) {
    let model = session.dimension_model();
    let record = model.dimension(dim).expect("live id");
    let group = model.group(record.group).expect("every record has a group");

    let resolved = resolve_style(group, &record.style);   // the VALUES the /AP is drawn with
    let prov = style_provenance(group, &record.style);    // WHICH TIER supplied each

    for (name, source) in prov.each() {                   // fixed-size [_; 26]
        let checkbox_ticked = source == StyleSource::Dimension;
        let will_move_on_a_group_edit = source.follows_group(); // TRUE for Factory too
        let _ = (name, checkbox_ticked, will_move_on_a_group_edit, &resolved);
    }
}

// Clearing an override restores INHERITANCE, not the frozen value:
fn clear_arrow_form_override(over: &mut StyleOverrides) { over.arrow_form = None; }
```

`set_group_style` / `set_dimension_style` are **read-modify-write**: take
the current struct, change one field, pass the whole thing back
(`edit.rs` explains why there is no per-property setter).

### 1.5 ★ What the UI must disclose

**Everything a ce dimension shows is derived** — from geometry pdfcer fitted,
a scale the operator calibrated, and a cascade pdfcer resolved. Six concrete
obligations:

1. **The best-fit circle's residual.** `FitCircle::residual`
   (`fit.rs`) is the RMS distance of the picked points to the fitted
   circle, in page units. `fit.rs` and decision 011 §2.3 require it be
   **surfaced always, never on request** — it is the number that says whether
   the fit is trustworthy. Show it with the centre and radius *before*
   `add_dimension` is called. A circular ce dimension placed without the
   residual on screen is a rule-4 violation.

2. **Raw page units, verbatim.** When the group's scale is
   `ScaleState::NeverSet`, `format_measurement` returns
   `MeasurementDisplay { raw_page_units: true, .. }` (`units.rs`) and the
   shell must render the constant `NO_SCALE_DISCLOSURE` —
   `"no scale set — showing raw page units"` (`units.rs`) — **verbatim,
   not paraphrased**. The string lives in core precisely so shells cannot
   invent their own wording.

3. **The scale preview before the commit.** `preview_group_scale` is the
   pure sibling of `set_group_scale` (`units.rs`). Show
   `ScalePreview::scale`, `unit` and `ratio_label` before mutating; a
   calibration accepted unseen silently rescales every existing member of the
   group.

4. **The two-line classification, including the angle it overrode.**
   `TwoLineAuthoring::measured_angle_degrees` is populated **even when
   `forced_parallel` is true** — `two_lines.rs` states this is
   deliberate: *"a checkbox that hides the number it is overriding is
   withholding the fact that makes the decision a decision."* So the panel
   must read, in words, something like *"0.8° apart — read as parallel
   because you asked"*. And `apex_is_real() == Some(false)` means the two
   lines only meet if extended — ordinary in CAD, **not refused**, but a fact
   the operator may not have noticed (`two_lines.rs`). Say it.

5. **A derived snap point is a guess; the rest are facts.**
   `SnapKind::is_derived()` (`vector/snap.rs`) is `true` for exactly one
   variant, `DerivedCenterline` — the inferred midline of a filled thin quad.
   Render it with a distinct glyph and gate it behind an extra confirm.
   Every other `SnapKind` is a deterministic fact about geometry already on
   the page and needs no confirm. `snap_candidates` returns the list sorted
   by (priority, distance) so index 0 is the default and the shell offers a
   cycle (Tab) through the rest — returning only a winner would make the
   override impossible (`snap.rs`).

6. **Which tier supplied each style value, and what a group edit will move.**
   See trap (a) below. This is the whole point of the style Properties
   panel — shipped in `pdfcer-gui`, and the thing any new shell owes.

**Refusals must be surfaced by name, never swallowed.**
`TwoLineRefusal::Collinear` and `::Degenerate` carry `thiserror` messages
written for an operator (`two_lines.rs`). `ToleranceError`'s
`Display` likewise (`tolerance.rs`) — e.g.
*"a symmetric tolerance's magnitude must not be negative (write ±0.1, not
±-0.1)"*. Nothing is clamped, swapped or absolutised;
`Tolerance::validate` (`tolerance.rs`) refuses and says why, because *"a
corrected value the operator never saw is exactly the sneaky case"*
(`tolerance.rs`).

### 1.6 Traps

**★ Trap (a) — the style cascade is per-property, and `follows_group()` is
`true` for `Factory`.**

The cascade is factory → group → ce dimension, **independently for each of
fourteen properties** (`style.rs`). An `Option<T>` per property *is* the
operator's override checkbox: `None` = clear = inherit, `Some(v)` = ticked.

`style_provenance()` (`style.rs`) exists so a panel can **render** the
inherited-vs-overridden state instead of recomputing it, and
`StyleSource::follows_group()` (`style.rs`) is the predicate the panel
actually wants — *"will a group edit move this?"*

```rust
pub const fn follows_group(self) -> bool {
    matches!(self, Self::Factory | Self::Group)
}
```

**`Factory` counts as following the group.** A property nobody has set yet
*will* move when the group sets one — the group simply has not spoken. A
panel that derives the predicate by hand and tests only for `Group` will grey
out rows that are about to change, and the test that pins this exists:
`style.rs` `factory_sourced_properties_still_follow_a_group_edit`.

Four further points a panel gets wrong if it guesses:

- **Four properties can never report `Factory`.** `unit`, `fraction`,
  `decimal_marker` and `standard` have a *concrete* field on `Group`, not an
  `Option`, so their provenance is `Group` or `Dimension` and nothing else
  (`style.rs`). Saying "factory" for them "would be a lie an operator
  could act on."
- **`StyleProvenance::each()` returns a fixed-size `[(&'static str,
  StyleSource); 27]`** (`style.rs`) so a loop gets a **compile error**,
  not a silently short list, when a twenty-eighth property lands.
  ⚠️ `docs/ui_specs/…-ce-dimension-properties.md` **Amendment B §B.2 says
  "nine"** — that text predates `Pass 69.1` adding `tolerance` and
  `tolerance_places`, and `Pass 541.0` adding `dash` and `opacity`, and `Pass 740.0` adding
  `centre_mark_size`, and `Pass 766.0` adding the three circle-stroke fields, and `Pass 772.0`
  adding the six centre-stroke fields, and `Pass 771.0` the three centre-mark reach fields,
  and `Pass 769.0` `line_type_scale`.
  The code at `style.rs` is authoritative: **twenty-seven**.
  Same for §B.4's "the same nine properties".
- **Clearing an override restores inheritance**, live and in both
  directions — deliberately unlike the reference tool, whose `DeleteStyle`
  leaves the attributes frozen into the annotation (`style.rs`).
- **`Some(Tolerance::None)` ≠ `None`.** The first overrides a group default
  *with* "no tolerance"; the second inherits the group's. A group that
  tolerances everything and one feature that must not be toleranced is a real
  drawing and cannot be expressed if the two collapse (`style.rs`).

**★ Trap (b) — a limit tolerance SUPPRESSES the nominal; it does not print
beside it.**

`Tolerance::suppresses_nominal()` (`tolerance.rs`) is `true` for exactly
`Tolerance::Limit { upper, lower }`. The `/AP` baker branches on it
(`author.rs`):

```rust
let label = if style.tolerance.suppresses_nominal() {
    style.tolerance.caption(format, tol_places)          // "50.20/49.90" — nominal GONE
} else {
    format!("{}{}{}", kind.caption_prefix(), display.text,
            style.tolerance.caption(format, tol_places)) // "⌀50.00 ±0.10"
};
```

A panel that previews *"nominal + tolerance"* by concatenation **will
disagree with the bytes in the page** for every limit tolerance. Two more
consequences of the same branch:

- `Tolerance::Basic.caption()` returns the **empty string** — a Basic
  tolerance prints no text at all; the **box** is the notation, drawn by the
  baker at `author.rs`. `is_boxed()` (`tolerance.rs`) is the named
  predicate; do not re-derive it with `matches!`.
- `Tolerance::caption` emits **no unit suffix** in any branch
  (`tolerance.rs`): a tolerance is read in the nominal's unit, and
  `"50.00 mm ±0.10 mm"` is not how a drawing is written.

**The safe way to preview a label is not to build one.** `author_dimension`
returns `AuthoredDimension::label` (`author.rs`) — the exact string it
baked. `Pass 68.0` shipped a defect whose entire cause was two independent
derivations of a display value: the properties pane read `77.5°` while the
`/AP` in the document read `77.47 pt` (`author.rs`,
`group.rs:~265`). One producer, always.

**Other traps**

- **An angle does not scale.** `DimensionKind::Angular`'s
  `measured_points()` returns **degrees**, and `display_with()`
  (`group.rs`) branches to `format_angle_degrees` and never applies the
  group scale. 30° at 1:50 is 30°, not 1500 of anything. Never feed an
  angular kind to `format_measurement` — it will produce a plausible, wrong
  number with `raw_page_units: false`, i.e. wrong *and* undisclosed.
  Always route through `display_with`.
- **`set_group_style`'s return value is NOT the count you should disclose.**
  It is the number of members **regenerated** — which is *every* wired
  member, including those that override the changed property, because
  regenerating an overrider is byte-identical and free in the diff
  (`edit.rs`). The number that will visibly **move** is the count
  of members whose `StyleProvenance` for the edited property reports
  `follows_group() == true`, and **it must be computed before the edit if it
  is to be disclosed before the edit**. Stated verbatim in ui-spec
  Amendment B §B.4.
- **`EditError::SidecarWrittenByNewerBuild`** (`edit.rs`) — every
  ce-dimension mutation first calls `check_dimension_sidecar()`
  (`edit.rs`) and refuses if the document's `/PieceInfo` sidecar
  version exceeds `SIDECAR_VERSION` (read the constant — `grep 'pub const
  SIDECAR_VERSION' crates/pdfcer-dimension/src/sidecar.rs`; it was `2` when
  this line was written, `3` when it was next read and `4` now, and the line
  number moved every time). Surface
  it as *"this file's ce dimensions were written by a newer pdfcer"*, not as a
  generic failure.
- **Kind-mismatch refusals.** `set_dimension_display` refuses a
  non-circular target with `EditError::NotACircularDimension`
  (`edit.rs`), and `set_dimension_extension_gap` refuses a non-linear one
  with `NoExtensionLines`. `set_dimension_area` refuses a kind with no
  vertices (`DimensionHasNoVertices`), an open path
  (`AreaNeedsClosedOutline`) and under three vertices
  (`AreaNeedsThreeVertices`). All of them refuse
  **before** mutating — "a refusal never leaves a half-written model behind"
  (`edit.rs`, `edit.rs`).
- **`DimensionModel` is a snapshot.** `dimension_model()` clones out of the
  sidecar. Mutating the returned model changes nothing in the document; a
  panel that edits it and expects a save is editing a copy.
- **`StyleDefaults::FACTORY` is a compatibility surface, not a preferences
  file** (`style.rs`, values at `style.rs`: text 10.0, line 0.75,
  arrow 7.0, filled, black, no tolerance). Changing a number there silently
  redraws every existing document on its next regeneration. A shell must not
  offer "change the factory defaults" — offer group defaults instead.
- **Scale is group-only, by refusal.** `StyleOverrides` has no scale field
  and this is asserted structurally (`style.rs`). Do not add a
  per-ce-dimension scale control to the panel.
- **The parallel epsilon is a setting, never a literal.**
  `ParallelPolicy::from_setting(Settings::parallel_epsilon_degrees)`
  (`linepick.rs`), default 0.5° (`linepick.rs`). A shell that
  hard-codes it re-creates the CLI/GUI disagreement that centralising it
  prevented (`two_lines.rs`).
- **`force_parallel` does not move the lines or fake the measurement**
  (`linepick.rs`). The reported distance is the real perpendicular
  distance *at the pick point*. For genuinely diverging lines that is the
  distance where the operator pointed — which is exactly why obligation 4
  above is not optional.

---

## 2. Forms (AcroForm)

**Structural fact to absorb before reading anything else.** The modules
named `forms`, `forms_author`, `fdf`, `formcsv`, `form_script`, `richtext`
and `vartext` are **read / parse / serialise only**. *Every* mutating verb —
fill, flatten, create, delete, rename, move, reset, import — is reached from
**`EditSession`** through the forms handle (decision 234, `Pass 805.0`):
`session.forms()` returns `Forms<'_>` (`Copy`, shared borrow) for the 6 read
verbs `button_action`, `copy_field`, `copy_fields`, `export_form_data`,
`field_defaults` and `widget_rects`; `session.forms_mut()` returns
`FormsMut<'_>` (exclusive borrow) for the 41 mutating ones, e.g.
`session.forms_mut().fill_text_field(..)?`. Names, arguments, returns and
errors are unchanged. Tables below that write `EditSession::<verb>`
mean the handle call. A shell that goes looking for `forms::fill(…)` will not
find it.

Nothing is re-exported at the crate root (`lib.rs` are plain
`pub mod`), so spell the full path: `pdfcer_forms::forms::parse_acroform`.

### 2.1 State, and where the opportunities are

| capability | core | cli | gui | note |
|---|:--:|:--:|:--:|---|
| Fill text / check box / radio / choice | x | x | x | rich text `/RV` is read + exported, drawn from `/RV` + `/DS` (`Pass 700.9`), fillable as rich text (`fill_rich_text_field`), or replaced by a **disclosed downgrade** to plain text |
| **Flatten to static page content** | x | x | **[ ]** | **opportunity** — `FEATURES.md` |
| Import/export FDF, XFDF, two-column CSV | x | x | x | |
| Create a field | x | x | ◐ | **the GUI cannot create a push button** — `FEATURES.md` |
| Delete field / widget / grouping subtree | x | x | x | |
| Rename a field | x | x | x | |
| **Move a widget** (carrying its artwork) | x | x | **[ ]** | **opportunity** — `FEATURES.md` |
| Reset to defaults | x | x | x | `/V` is *removed* where no `/DV` exists, never blanked |
| **Script census + native recompute** | x | x | **[ ]** | **opportunity**; `FEATURES.md` — **no script is ever executed** |
| Read `/I`/`/TI` and `/MK /CA` | x | x | — | other `/MK` keys are not read |
| Detect XFA + warn the half goes stale | x | x | x | the XFA half is **never** written |

**Cannot today:** wide/batch CSV (one row per document) `FEATURES.md`;
reading/filling the static-XFA half `FEATURES.md`; barcode fields (never);
executing embedded JavaScript (never — standing rule).

**ui_specs to read:** `docs/ui_specs/forms-panel.md` — **this supersedes**
`docs/ui_specs/pass-7-form-fill.md` for placement and interaction shape;
pass-7 remains correct for its §3 per-type behaviour, its §4 two mandatory
disclosures and its §6.2 certification-gate finding, and forms-panel reuses
those by reference.

### 2.2 Entry points and the types that flow

**Read the tree.**

```rust
pdfcer_forms::forms::parse_acroform<G: ObjectGraph + ?Sized>(graph: &G) -> Option<AcroForm>
```
`forms.rs`. Generic over `ObjectGraph`, so it runs over a `Document`
**and** over a live edit overlay (`&session.graph()`) — `forms.rs`.
`None` means no `/AcroForm`. It never panics; malformed shapes are tolerated
(`forms.rs`).

`AcroForm` (`forms.rs`) carries `fields`, `groups`, `need_appearances`,
`sig_flags`, `signatures_exist`, `append_only`, `calc_order`, `xfa`,
`inline_field_roots`, `cut_short`, `default_appearance`, `quadding`.
**`cut_short`** is `true` when `fields` may be incomplete: the walk stopped at
`MAX_FIELD_TREE_DEPTH` (64) or `MAX_FORM_FIELDS` (500,000), or at a `/Fields`,
field or `/Kids` object the file defines but could not load (or a reference
chain past the resolve limit). A reference to an undefined object does not set
it (§7.3.10: null). A disclosure of "no such field" must check it first. Each
`Field` also carries `raw_value: Option<Object>`, the inherited `/V` as
written (unresolved, undecoded; kept where `value` drops it). Navigation:
`fillable_fields()` `forms.rs`, `field_by_name(fqn)`,
`fields_named(fqn)`, `descendants_of(fqn)`.

**Which kind of XFA form** (`xfa/mod.rs`):
`pdfcer_xfa::form_kind<G: ObjectGraph + ?Sized>(graph: &G) -> XfaFormKind`
(`NotXfa` / `Static` / `Dynamic`, `#[non_exhaustive]`, `is_dynamic()`).
`AcroForm::xfa` says a layer exists; this says whether the file's pages are the
document (`Static`) or a placeholder for viewers without an XFA engine
(`Dynamic`: `/NeedsRendering true` in the catalog, ISO 32000-1 Table 28, or in the AcroForm dictionary, XFA 3.3). Never fails;
a non-boolean flag reads as `false`. CLI: `list-fields` prints `xfa_kind=` and,
for a dynamic form, a stderr sentence naming the placeholder.

**The template field an AcroForm name describes** (`xfa/som_name.rs`, G343):
`pdfcer_xfa::template_path_for_field(&Template, fqn: &str) -> Option<Vec<usize>>`.
On a static-XFA hybrid the AcroForm fully qualified name is a SOM expression
(`form1[0].#subform[0].Name[0]`); this returns the template path of the
`field` / `exclGroup` it names, for `fill_xfa_field`. `name[k]` is the k-th
same-named sibling (`name` = `[0]`); `#class[k]` an unnamed container, counted
over every earlier same-class sibling (SOM p.96) or only the unnamed ones (both
accepted, producers differ); an unnamed subform / subformSet / pageSet /
pageArea, and any `area`, may also be left out (pp.94-95). First match in
document order; `None` for no match, an empty part or a malformed index. The
AcroForm fill verbs already call it (see the XFA sync row in 02).

**The XFA packets** (`xfa/packets.rs`, decision 204):
`pdfcer_xfa::read_xdp(&DocumentView) -> Result<Option<XdpDocument>, XfaError>`.
`Ok(None)` means no `/XFA`. The one stream, or the array's streams joined in
order, is decoded and capped at `MAX_XDP_LEN` (64 MiB). The text is UTF-8, or
UTF-16 when a BOM says so. Nesting deeper than `MAX_XML_DEPTH` (512) is
refused before parsing, and so is a DTD. `XdpDocument::packets()` gives the
children of `xdp:xdp` as `XdpPacket { name, namespace, range }`. A packet is
known by its element's local name, not by the array's label. A root that is
not `xdp` counts as one packet. `packet_text(name)` returns that element's
text. `XfaError` is `#[non_exhaustive]`: `Malformed`, `Undecodable { index }`,
`TooLarge`, `NotText`, `TooDeep`, `Xml`. CLI: `xfa-layout`.

**The XFA template** (`xfa/template.rs`, decision 204):
`read_template(&XdpDocument) -> Result<Option<Template>, XfaError>`.
`Ok(None)` means there is no `template` packet. `Template::element()` is the
`template` element and `root_subform()` its first `subform`. Every element is
kept as an `XfaNode { tag, attributes, text, children }`, whether or not it is
modelled, in document order (which is Z-order). Accessors apply the XFA 3.3
Ch.17 defaults:
- `layout()` returns `LayoutStrategy`, default `Position`.
- `anchor_type()` returns `AnchorType`, default `TopLeft`.
- `presence()` returns `Presence`, default `Visible`.
- `col_span()` defaults to 1; `-1` gives `None`.
- `container_kind()` returns a `ContainerKind`.
- `occur()` gives subforms 1/min/min and page sets or page areas
  0/unbounded; any other element gets `None`.
- `measurement(name)` returns a `Measurement` (`Points`, `Em` or `Percent`).
  A number with no unit means inches. An absent attribute is `None`, never
  zero, and so is `maxW`/`maxH` of 0.

The enums are `#[non_exhaustive]`, and unknown tokens read as the default. CLI:
`xfa-layout`. `XdpDocument::parse(String)` reads standalone XDP text
(an `.xdp` file) the same way `read_xdp` reads a document's; it fails with
`TooLarge`, `TooDeep` or `Xml`.

**The XFA data merge** (`xfa/merge.rs`, decision 204, Passes 647.3a-647.3c):
`merge_data(&Template, &XdpDocument, &MergeOptions) -> Result<MergedForm, XfaError>`.
It merges the `datasets` packet's `xfa:data` into fields and exclusion groups
bound with `<bind match="dataRef" ref="…"/>` (XFA 3.3 p.183; SOM Ch.3) or
by name. Lay out and paint `MergedForm::template`; nothing is written to the
file.
- **Scope.** The root subform binds to the top data group (p.182). A
  subform bound by a `dataRef` or by name is the data scope (`$`) for
  everything under it; an unbound subform passes its parent's scope through.
- **By name** (default or `match="once"`/`"global"` binding, pp.181-191).
  A named subform takes a same-named data group, a named field or exclusion
  group a same-named data value: the first not yet bound (document order,
  one node each, p.200), among the scope's children, then a generation up at
  a time to the record (p.185), never inside another group (p.189). A root
  `mergeMode="matchTemplate"` allows the scope's children only. Transparent,
  so their contents match the enclosing data (pp.193-194): nameless
  containers, `scope="none"` subforms, `match="none"`, areas and subform
  sets. Exclusion-group members and page sets do not bind by name.
- **Instances from data** (pp.339-347, Pass 647.3e). With data, a named
  by-name subform that has an `occur` element gets one instance per data
  group it binds, greedily (scope matches included), at least `min` and at
  most `max`. Instances replace the subform in its parent: instance `k` is
  at the first one's child index + `k`, and later siblings shift by the
  extra count, so read every path from `MergedForm::template`. Each
  instance's `occur@initial` is set to 1; a subform with no instance stays
  with `initial` 0 and is not merged (layout lays nothing, a fill plans
  nothing under it). Groups left past `max` warn `ExcessData`, one each.
  Not yet: `dataRef`-bound and subform-set instances.
- **Global** (`match="global"`, pp.176, 245-247). Normal matching first;
  on a miss, every copy of the name shares one data value (`GlobalScope`
  below), even one already bound, so all copies show the same value. A
  `global` field in a page set takes only the shared value. A `global`
  subform binds as `once`. Sharing a value a non-global container also
  binds warns `MixedGlobal` (the value is still shared).
- **References.** `$`, `$data`, `$record`, `!data`, `xfa.datasets.data`,
  unqualified names, `\.` escapes, `[n]` and `[*]` (the first match not yet
  bound, p.108). `..`, `#class`, `*` names, predicates and `[+n]`/`[-n]` are
  reported, not resolved.
- **Output.** `MergedForm { template, bound: Vec<BoundValue { path, value, data }>,
  warnings: Vec<MergeWarning { path, kind, reference, by_name }>, has_data,
  unfilled, unbound_values }`, all
  `#[non_exhaustive]`; `value_at(path)` looks one up. `path` uses
  `LayoutItem::path`'s convention, and a field with no `value` element gains
  one as its last child, so layout paths do not move. `data` is the data
  node's path from `xfa:data` (attributes first when loaded); equal `data`
  means one shared value. An exclusion group's
  value is set on each member (the one whose on-value matches draws on).
  `unfilled` counts fields and exclusion groups that tried to bind and took
  nothing (`match="none"` excluded); `unbound_values` counts data values
  (not groups) nothing bound. Under `PageBackgroundData::PerPage` a value a
  page-background field takes on its page counts as bound, and a `pageArea`
  data group, an empty padding group included, is never counted (G349).
- **Never a failure.** A reference that binds nothing leaves the template
  value and adds a `MergeWarningKind` (`Unresolved`, `WrongType`,
  `Unsupported`, `TooLong` past 1,024 steps, `MixedGlobal`, `ExcessData`,
  `InstanceLimit` past 100,000 subform instances; `as_str()`
  gives the CLI name).
  By name, a same-named node of the wrong type is skipped as `WrongType`
  with `by_name` set and `reference` the name; no match at all is silent.
  Errors are only `Xml`, `TooDeep`, or `TooLarge` past a million data nodes.
- **Settings** (`MergeOptions`, spec gaps): `ScopeSearch` `Upward` (default,
  p.110) or `Children`; `BareRef` `Ignore` (default, p.623) or `DataRef` for
  a `ref` with no `match="dataRef"`; `DataAttributes` `Load` (default,
  pp.99-100) or `Ignore`; `GlobalScope` `Document` (default: the first
  same-named value anywhere, document order) or `Records` (only values
  outside every record, the strict reading); `GlobalExclGroup` `Honour`
  (default, p.348) or `AsOnce` (pp.176, 246); `DataCreation` `Create`
  (default) or `Refuse`, read by a fill only (an unbound field's data
  node is created, gaps G-B12/G-B16).
- **bindItems** (XFA 3.3 p.441, choiceList/checkButton fields only). The
  merge replaces the field's `items` with one list built from the data
  nodes `ref` names (`[*]` takes every match): labels (`labelRef`, else
  the value) in the first list and, when they differ, values (`valueRef`,
  else the node's own value) in a `save="1"` list. A checkButton keeps the
  first three values. A `connection` bind is `Unsupported` and keeps the
  template's items; a `ref` that names nothing empties the list with an
  `Unresolved` warning. `ref` resolves from the field's bound data node.
  Settings: `BindItemsRepeat` `Last` (default) or `First` of several
  (G-BI1); `BindItemsMissing` `Empty` (default) or `Skip` for an item with
  no value/label node (G-BI4); `BindItemsUnbound` `Scope` (default: the
  enclosing data scope) or `Ignore` for an unbound field (G-BI5);
  `bind_items_search: ScopeSearch` for an un-prefixed `ref` (G-BI6).
- **Subform sets** (XFA 3.3 pp.349-353). A `subformSet` binds nothing; its
  members match in its parent's data scope. `relation="ordered"` (default):
  members in template order, each by its own `occur`. `unordered`: members
  that bind data first, ordered by the first data node each binds, then the
  rest in template order at their `min`. `choice`: only the member whose
  first bound node comes first breadth-first, its `occur@min` ignored; none
  when no member binds; without data, the first member only. The set
  itself gets `occur@min` copies, then one more per copy that binds data,
  up to `occur@max`. Setting: `MergeOptions::with_choice_instances(
  ChoiceInstances::{Occur (default), One})` — how many copies the chosen
  member gets (G-SS5). An absent `occur@max` is `max(1, min)` (G-SS9).
- **Page-background data per page** (decision 229, gaps G-PB1..6). A
  named field or exclusion group in a named `pageArea`, neither `global`
  nor bound by a data reference, keeps one value per laid instance of that
  page area at `record/<pageAreaName>[n]/<named subforms>/<name>`, `n` the
  0-based instance across the whole layout. XFA 3.3 p.271 leaves such
  content unbound; that reading is `MergeOptions::with_page_background(
  PageBackgroundData::Unbound)`, the default is `PerPage`.
  `Template::page_values() -> &[PageValue]` after a merge;
  `PageValue { page_area, instance, path, value, data }`
  (`#[non_exhaustive]`). Layout hands each page its own:
  `LayoutPage::instance` and `LayoutPage::values`, and painting
  (`paint_page*`, render, materialize) shows them. Fillable materialize
  still keys its AcroForm fields by template path, so every instance shares
  one widget value there (follow-up). Acrobat's handling of such data is
  untested: disclose it. The `form` packet is not read.
  Spec slice: `D:\Dev\Rag-Specialized\PDF_Spec\adobe_ext\adobe_ext__xfa_subformset_merge.md`.
- **CLI.** `xfa-layout` merges before laying out: bound items end with
  `value="…"`, each warning prints as `warning kind=data-ref-<kind> path= ref="…"`
  (or `kind=data-name-<kind> path= name="…"`)
  and counts in the summary, a `data unfilled= unbound-values=` line
  precedes the summary when the form has data, and `--scope-search`, `--bare-ref`,
  `--data-attributes`, `--global-scope`, `--global-exclgroup`,
  `--bind-items-repeat`, `--bind-items-missing`, `--bind-items-unbound`,
  `--bind-items-search`, `--choice-instances` set the
  options. The stderr note says how many values
  were merged.
- **Views** (`relevant`, XFA 3.3 pp.69-70, p.607). `Views` is the set of
  active view names: `Views::new()` (none: everything included),
  `Views::from_config(&XdpDocument)` (the text of
  `config/<agent>/common/template/relevant`, `acrobat` agent first, then
  `present`, then any, gap G-RV8; `Xml`/`TooDeep` errors),
  `.with_view(name)`, `.with_matching(ViewMatch::{All (default), Any})`
  (several un-prefixed names on one element: all active or one, G-RV1),
  `.names()`, `.matching()`, `.includes(attr) -> bool`. A `-name` that is
  active excludes. `Template::exclude_irrelevant(&mut self, &Views) ->
  Vec<Vec<usize>>` replaces each excluded element (any element with
  `relevant`, `border`/`value` included, G-RV7) by an inert
  `XfaNode::EXCLUDED_TAG` (`"#excluded"`) node, so other paths stay put,
  and returns the excluded paths. Call it before `merge_data`: excluded
  elements neither bind, lay out nor draw. Nothing is removed from the
  file. `print` is never activated unasked (G-RV4); `LegacyPlusPrint` is
  not honoured (G-RV9). CLI `xfa-layout`: `--view NAME` (repeatable, added
  to the config's views), `--ignore-config-views`, `--view-match all|any`;
  prints `excluded path=` per element before the pages. `xfa-fill` does
  not apply views.
- **Fill.** `EditSession::fill_xfa_field` writes a value back into the
  bound data node (02, *Forms*); CLI `xfa-fill IN --set PATH=VALUE -o OUT`
  prints `xfa-set path= data= stream= shared_with= created=` per set
  (`--data-creation create|refuse`). Show `shared_with` and `created`
  off-canvas: other fields changed with the one edited, and data nodes
  the fill added.
- **Field entry** (`xfa/widget.rs`, G300). `field_widget(&Template, path)
  -> Option<FieldWidget>` says what entry the `field` at `path` takes (`None`
  for anything that is not a field). Pass `MergedForm::template`, so
  `bindItems` lists are filled. `Template::node_at(path) -> Option<&XfaNode>`
  follows a path. `FieldWidget` (`#[non_exhaustive]`), read from the `ui`
  widget, or from the value's content type when there is none or it is
  `defaultUi` (pp.478, 490-491):
  - `Text { multiline, max_chars }`: `textEdit`; `max_chars` is the value
    `text`'s positive `maxChars`.
  - `Numeric`, `Date`: `numericEdit`, `dateTimeEdit`.
  - `CheckButton { on, off, neutral, group }`: `items` entries 1-3 (a
    missing 2nd is the null string, p.759), else `"1"`/`"0"`. `neutral` is
    `None` when empty or in an exclusion group. `group` is the enclosing
    `exclGroup`'s path: select a radio button with
    `fill_xfa_field(group, on)` (p.715).
  - `ChoiceList { items: Vec<(display, save)>, open: ChoiceOpen, text_entry }`.
    `ChoiceOpen` = `UserControl` (default) | `OnEntry` | `Always` |
    `MultiSelect`; `is_drop_down()` for the first two.
    `FieldWidget::selections(value) -> Option<Vec<&str>>` reads a bound
    value back into a list's selections (`None` off a choice list): a
    `MultiSelect` value is one per line, or space-separated when it is one
    line and not itself a save value (pp.198, 485); any other list's value
    is its one selection. The same rule the painter and `--fillable` use.
  - `Other(tag)`: `passwordEdit`, `imageEdit`, `signature`, `button`,
    `barcode`.
  The values carried are what `fill_xfa_field` takes. CLI `xfa-layout`
  prints `widget path= kind=…` after each field's item line.
- **Materialize.** `EditSession::materialize_xfa(&Template, &[LayoutPage],
  &PaintOptions, &XfaFonts, XfaSignatures) -> Result<XfaMaterializeOutcome, EditError>` replaces a
  dynamic form's placeholder pages with the given layout pages, painted
  with images as image XObjects (ISO 32000-1 §8.9.7 caps inline images at
  4 KB) and `XfaImages::from_view` resolved. Each page carries its own
  `/MediaBox`, `/CropBox`, `/Rotate 0` and `/Resources`; the root `/Pages`
  gets the new `/Kids`. The catalog loses `/NeedsRendering` and `/Perms
  /UR3`; the AcroForm loses `/XFA` and `/NeedsRendering` and gets an empty
  `/Fields`. The pages are flat by default (`FieldOutput::Flat`): values
  are drawn, not fillable. `PaintOptions::with_fields(FieldOutput::Fillable)`
  with `materialize_merged_xfa(&MergedForm, …)` writes each field as an
  AcroForm field instead (`/Fields` filled, `/DR` from the page fonts,
  each page `/Annots` and `/Tabs /S`), its widget `/AP` the flat drawing;
  `fields_written` counts them and `field_notes: Vec<XfaFieldNote { path,
  kind: XfaFieldNoteKind::{Script, Picture, Flat(widget), Split, Neutral}
  }>` (`#[non_exhaustive]`) lists what a field could not carry. ONE
  undoable command (`CommandKind::MaterializeXfa { pages }`), committed at
  Save. `XfaMaterializeOutcome { pages_written, pages_replaced, notes:
  Vec<(page, PaintNote)>, images, fields_dropped, usage_rights_removed,
  signatures_removed, fonts: Vec<PaintedFont> }` (`#[non_exhaustive]`;
  `fonts` lists each supplied face written, once). `XfaSignatures::Refuse`
  (default) refuses a signed or certified form; `Remove` drops all of the
  catalog's `/Perms` and the AcroForm's `/SigFlags` with the fields, and
  counts the signatures in `signatures_removed` (certified government
  forms are the common case). Errors: `DocumentEncrypted` (assembly or
  modification forbidden), `CertificationForbidsChange` and `XfaSigned {
  signatures }` (any signature other than the usage-rights one) under
  `Refuse`, `XfaNotDynamic` (static forms are refused, decision 020),
  `NotADictionary`, `ObjectNumbersExhausted`. CLI `xfa-materialize IN -o
  OUT [--mode] [--verify-undo] [--remove-signatures] [--font-dir DIR]...
  [--font-embedding embed|reference]` lays out at the default settings and
  prints `paint-note`, `xfa-font base= embedded=0|1` and `warning` lines
  (layout and merge) and an `xfa-materialize` summary.
  **★ Disclose:** every page is pdfcer's layout, the form is gone, and any
  removed usage-rights signature or signature.
- **Fonts.** `XfaFonts` (`pdfcer_xfa`) is where text finds a face
  for a `font` element's `typeface`: `XfaFonts::new()` is the standard 14
  only (the bytes written before supplied fonts existed);
  `XfaFonts::with_source(impl XfaFaceSource)` asks the shell's source first.
  `XfaFaceSource::face(typeface, bold, italic) -> Option<XfaFace>`; an
  `XfaFace` carries `base_font`, WinAnsi `widths` (glyph space), metrics,
  style flags and an optional `XfaFontProgram { bytes, kind:
  FontProgramKind::{TrueType, OpenTypeCff}, fs_type }`. Core parses no font
  file: `pdfcer_render::font::xfa_fonts(&FontEnvironment)` builds the source
  over the renderer's named faces (family match ignoring case, spaces and
  hyphens; nearest weight/italic, normal width preferred), so a rendered
  page and a written one resolve the same face. Pass ONE `XfaFonts` to
  `layout_template_with`, `paint_page_with` and `materialize_xfa`, or text
  is measured in one face and drawn in another. Embedding
  (`PaintOptions::with_font_embedding(FontEmbedding::{Embed, Reference})`,
  default `Embed`) writes the whole program (`/FontFile2` + `/Length1`, or
  `/FontFile3 /Subtype /OpenType`, ISO 32000-1 §9.9) with correct `/Widths`
  either way; a face whose `fsType` is Restricted, ambiguous or bitmap-only
  is referenced by name and `PaintedFont::refusal` says why. A collection
  (TTC) or CID-keyed CFF face measures but has no program (referenced).
  **★ Disclose** `XfaFonts::fallbacks()` (each typeface drawn in a
  standard-14 face, and which) and every supplied face referenced rather
  than embedded, with its refusal; the CLI prints both on stderr.
- **★ What the UI must disclose:** the merged values are the file's own
  data, but the layout they sit in is inferred (rule 4); show each merge
  warning off-canvas with the layout warnings.

**The XFA layout** (`xfa/layout.rs`, decision 204, Passes 647.1-647.2):
`layout_template(&Template, &LayoutOptions) -> Result<XfaLayout, LayoutError>`,
or `layout_template_with_images(&Template, &LayoutOptions, &XfaImages)`
(the same `XfaImages` painting gets) so a growable field or draw holding a
linked (`href`) image is laid at that image's natural size; an inline image
is measured by both. `layout_template_with(&Template, &LayoutOptions,
&XfaImages, &XfaFonts)` also measures text in the supplied faces (*Fonts*
above); the other two use the standard 14. It is a pure function: it writes nothing to the document. Its result is
inferred content (rule 4), so a shell that renders it discloses that, along
with every `warnings` entry.
- **Output.** `XfaLayout { pages, warnings }`. Each `LayoutPage` carries:
  - `page_area`: a child-index path from `Template::element()`.
  - `name`, plus `width` and `height` in points, taken from `medium` (default
    letter; landscape swaps the edges).
  - `content_areas: Vec<LayoutRect>`.
  - `items: Vec<LayoutItem>`, background first and then in document order,
    parent before child.
  - `number` (1-based) and `count`: this page's place in the layout.
  - `instance`: how many earlier pages used the same `page_area` (0-based),
    and `values: Vec<PageValue>`, that instance's page-background values.
- **`LayoutItem`.** `kind`, `name`, `path`, and `rect` (points, page top-left
  origin, y down). `background` is true for direct `pageArea` content.
  `visible` is false for `presence="invisible"`. `content_area` indexes the
  page's content areas. `fragment: Option<Fragment>` is set on each piece of
  a split container: `Fragment { offset, height }` gives where the piece
  starts down the whole container and the whole container's height, so a
  painter sets the whole container's content and clips it to `rect`.
  `rotate: u16` is a draw's or field's turn, counter-clockwise: 0, 90, 180
  or 270; `rect` is then the turned extent, and the unturned box (`w`/`h`
  swapped at 90/270) shares its centre. A positioned item turns about its
  anchor point; a flowed parent reserves the turned extent (p.286). Only
  draws and fields turn (p.55); a negative value turns clockwise.
- **Scope.** Positioned and flowed placement. Anchor points and subform
  margins are applied; containers grow to their children's extent within min/max. A field
  or draw with no `w`/`h` grows to its plain-text value (Pass 647.2c, Ch.8
  pp.275-278): the text set as painting sets it (face, size, `lineHeight`),
  wrapped at `w` or a positive `maxW`, plus the container margins, a
  `caption` (positive `reserve`, else its unwrapped text plus its margins)
  and a field's widget margins, clamped to `min*`/`max*` (`max*` of 0 is
  omitted). A single-line field (no `textEdit multiLine="1"`) is one line,
  unwrapped. The border adds nothing (it insets independently, p.50).
  Measured at the paint defaults (gap G-T1 weight `normal`, a caption in its
  own `font`); other paint settings can draw text wider than it was sized.
  An empty or non-text value (an image, rich text) keeps `min*`. The merge is empty: each subform is instantiated `occur@initial` times,
  and the data merge is 647.3. `hidden` and `inactive` content is omitted.
  Flow (`tb`, `lr-tb`, `rl-tb`) ignores a child's `x`/`y`/`anchorType`:
  - `tb` stacks children from the margin corner.
  - `lr-tb`/`rl-tb` tile in rows that wrap at the container's `w` (else
    `maxW`) less its margins; with neither, a row never wraps. `rl-tb` tiles
    from the right edge.
  - A subform uses its own `layout`; an `area` or `exclGroup` takes its
    parent's (gap G-L2).
  - A flowed root flows through each content area in turn: an object that
    does not fit the rest of a non-empty area moves to the next one.
  - A `tb` root splits a `tb` subform whose `keep@intact` is `none` (the
    default for a `tb` subform, gap G-L18) at the highest line no field,
    draw or unsplittable subform crosses; a splittable subform crossing the
    line is cut too. Each part is a separate `LayoutItem` with the same
    `path`, so one container can appear on several pages.
  - A field or draw splits between its text lines (Ch.8 p.291) when it is
    growable in height (no `h`), `keep@intact="none"` (a field's default; a
    draw's default is `contentArea`), multi-line (`textEdit multiLine="1"`:
    the default in a draw, not in a field), unrotated, and any top/bottom
    caption has a positive `reserve`. The cut falls on the font's line pitch
    and leaves at least `para@orphans` lines above and `para@widows` below
    (at least one each). Any other field or draw moves whole.
  - Under a flowed root, adjacent top-level instances adhere when the first
    has `keep@next` or the second `keep@previous` (`contentArea`, or
    `pageArea` per `PageAreaKeep`; disagreeing sides take the stricter
    `contentArea`). A chain that cannot start in the
    rest of a non-empty area moves to the next one together; a splittable
    member is split and only its top fragment adheres. A chain too tall for
    an empty area stays together and runs past its bottom
    (`ContentOverflow`). An explicit `breakBefore`/`breakAfter` to another
    region wins over adhesion. Inside a split `tb` subform, adjacent
    siblings (instances of one subform included) adhere the same way: the
    split line never falls between them, so the earlier one is cut when
    splittable and moves with its partner when not. Adhesion never crosses
    a parent's boundary. If no line is left above the pair, the whole
    instance moves. An `lr-tb`/`rl-tb` root enforces it too: a pair a row
    wrap would part across areas moves to the next area together (a tiled
    root never splits). Inside a tiled subform adhesion has no effect,
    since no break can fall there.
  - **Overflow leaders and trailers** (`overflow@leader`/`@trailer`) of a
    top-level subform: each split lays the trailer right after the top part
    and the leader at the top of the next area. The trailer's height is
    reserved while filling, so it can force a split. A list is spent target
    by target to each one's `occur@max`; a target with no `occur` is
    unlimited (gap G-L17). A target may be a `#id` or a plain name; one
    naming no single subform is skipped with `InvalidOverflowTarget`. A
    subform that does not assert a kind inherits it from its nearest
    containing `subform`/`subformSet` that does, sharing that container's
    counts; `leader=""` blocks inheritance. An asserting subform's counts
    start at zero per instance, and once its targets are spent it falls
    back to the inherited ones (gaps G-L22, G-L23). A subform's own
    `overflow@target` (not inherited) names the `contentArea` or `pageArea`
    each split moves to: a later content area of the same page, else a
    fresh instance of the target's page area. One naming no single area
    warns with `InvalidOverflowTarget` and moves on normally.
  - **Nested overflow** (gap G-L21). When a split cuts a nested subform,
    the innermost cut subform lays the trailer inside itself, at the end of
    its top fragment (the cut containers grow to hold it), and the leader at
    the top of its rest (the content below moves down). It spends its own
    chain, then the levels out to the instance, then the instance's. The
    trailers it will lay are reserved, re-splitting until they fit. Use
    counts are per nested instance. `NestedOverflow::EachAsserting` also
    lets every enclosing cut subform that asserts a kind lay its own:
    trailers innermost first, leaders outermost first. The instance's own
    trailer still follows the instance in flow.
  - **Bookend leaders and trailers** (`bookend@leader`/`@trailer`) of a
    subform or subformSet: the leader is its first content and the trailer
    its last, once per instance. A split puts the leader in the first
    fragment and the trailer in the last; the root's open and close the
    whole document. A bookend is ordinary content: it sizes its subform,
    with no reservation, inheritance or occurrence limit (gap G-L25). A
    target naming no single subform, or naming one already being laid as a
    bookend (a cycle), is skipped with `InvalidBookendTarget`.
  Ordered-occurrence pagination is supported, with `breakBefore`/`breakAfter`:
  - `targetType` may be `contentArea`, `pageArea`, `pageEven` or `pageOdd`.
    The first page is odd.
  - `target` may be a `#id` or a plain name. SOM is not supported yet.
  - `startNew` is honoured.
  - A break with no target stays put when the current region is still empty.
  - A page area with no content area is emitted as a background-only page.
  - When content ends, the current page area and the rest of the pass are
    padded to `occur@min`.
- **Warnings.** `LayoutWarning` is `#[non_exhaustive]`:
  - `InappropriateLayout { path, strategy }`: a `row`/`rl-row` container
    outside a `table`, laid as positioned (XFA 3.3 p.282).
  - `QualifiedPagination`
  - `UnboundedBoilerplate { path }`
  - `InvalidBreakTarget { path, target }`
  - `InvalidOverflowTarget { path, target }`: the list item or overflow
    target was skipped.
  - `InvalidBookendTarget { path, target }`: the bookend was skipped.
  - `MinGreaterThanMax { path, attribute }`: the values were swapped.
  - `NegativeCoordinate { path }`
  - `UnresolvedMeasurement { path, attribute }`: a `%` unit was ignored.
  - `ContentOverflow { path }`: an object taller than an empty content area,
    and not splittable there, was placed past its bottom edge.
  - `ContentDiscarded { path }`: the page areas ran out. This one must be
    disclosed.
  - `PageAreaKeep { path }`: a `keep` asserts `pageArea`, which Adobe
    ignores; disclosed under either setting, since the two readings can
    lay the form differently.
  - `PageLimit` and `ItemLimit`: the ceilings are `MAX_LAYOUT_PAGES` (10 000)
    and `MAX_LAYOUT_ITEMS` (200 000).
- **Options.** `LayoutOptions::new()`:
  - `.with_negative_coordinates(NegativeCoordinates::{Keep (default), Clamp})`
  - `.with_nested_overflow(NestedOverflow::{Innermost (default), EachAsserting})`:
    which cut subforms lay overflow leaders and trailers at a split. XFA 3.3
    Ex 8.43 is ambiguous here; `#[non_exhaustive]`.
  - `.with_page_area_keep(PageAreaKeep::{Spec (default), Adobe})`: a
    `pageArea` keep holds a pair on one page (it may part between content
    areas of that page), or is ignored as Adobe does (gap G-L12);
    `#[non_exhaustive]`.
  - `.with_odd_rotate(OddRotate::{Ignore (default), Nearest})`: a `rotate`
    not a multiple of 90 is no turn, or the nearest multiple (gap G-L29);
    the painter notes it as `Rotate` either way. `#[non_exhaustive]`.
  - `.with_tiled_split(TiledSplit::{Split (default), TbOnly})`: whether an
    `lr-tb`/`rl-tb` subform that does not fit splits between its rows like
    a `tb` one, or moves whole to the next content area. XFA 3.3 says both
    (gap G-L35). An explicit `keep@intact` wins either way. A tiled
    root follows the same choice (gap G-L50): `Split` lets content under it
    continue on the next page, `TbOnly` moves it whole. `#[non_exhaustive]`.
  - `.with_table_cell_height(TableCellHeight::{Content (default), Declared})`:
    a flowed subform cell (`tb`, `lr-tb`, `rl-tb`, `table`) of a row is as
    tall as its content, ignoring its declared `h`, or keeps that `h`
    (decision 212; `maxH` caps it either way; a positioned cell always
    keeps `h`). `#[non_exhaustive]`.
  - `.with_image_dpi(u16)` (default 0, read as 72): the resolution assumed
    for an image value that records none, which sets the natural size a
    growable container holding it is laid at. Pass the same value as
    `PaintOptions::with_image_dpi` so the box and the drawn image agree.
- **Tables.** A `table` subform stacks its rows top to bottom and splits
  between them. Column widths come from `columnWidths` (`-1` or a column
  past the list: as wide as its widest one-column cell). Each cell
  stretches to its columns' width and the row's tallest cell; `colSpan`
  spans columns (`-1`: the rest of the row, later cells not shown);
  `rl-row` puts column 1 at the right. A row is not split. Non-row
  children of a table are stacked unaligned.
- **Errors.** `LayoutError` is `NoRootSubform` or `NoPageArea`; the latter is
  fatal per XFA.
- **CLI.** `pdfcer xfa-layout <file>` reads the template through
  `read_xdp` and `read_template`, lays it, and prints one `page`, `item` and
  `warning` line each, then an `xfa-layout pages= items= warnings=` summary.
  Its stderr note says the pages are computed, not stored. Its flags
  `--negative-coordinates`, `--nested-overflow`, `--page-area-keep`,
  `--odd-rotate` and `--tiled-split {split,tb-only}` map one-to-one onto
  the options above. It exits 1 when the file has no
  template or `LayoutError` applies. `--png-dir <DIR>` also draws each
  computed page through `render_xfa_page` to `DIR/page-NNN.png` (`--scale`
  pixels per point, default 1), printing a `rendered page= file= width=
  height=` line, one `paint-note page= kind= path=` line per `PaintNote`,
  and an `xfa-render pages= notes=` summary; `--edge-placement
  {grammar,inward}`, `--missing-fill {none,white}` and `--font-weight
  {normal,bold}`, `--caption-font {own,field}`, `--image-placement
  {top-left,para}`, `--image-overflow {crop,show}` and `--image-dpi N`
  (default 72) map onto `PaintOptions`; note kinds print as
  `content-not-drawn`, `font-substituted`, `text-approximated`,
  `image-not-drawn`, `image-transparency-flattened` and the like. Image
  `href`s resolve through the file's own `XfaImages`, built once per run.
  An image that cannot be written exits 1.
- **CLI `render-page`.** On a file `form_kind` calls `Dynamic`, `--page N`
  counts computed pages and draws page N at default merge, layout and paint
  options, printing `rendered-xfa <in> page N -> <out> WxH; pages= notes=`
  then `paint-note` lines, with a stderr note that the page is computed.
  `--dynamic-xfa shell` draws the stored placeholder page instead (the
  render-parity harness passes it); `--region` requires it.

**Drawing a laid-out XFA page** (`xfa/paint.rs`, decision 204, Pass 647.4
first cut): `pdfcer_xfa::paint_page(&Template, &LayoutPage,
&PaintOptions) -> PaintedPage`. Pure; writes nothing. `PaintedPage::content`
is an unfiltered content stream in the page's default user space (origin
bottom-left, points, DeviceRGB); `resources` is the `/Font` dictionary it
names (`/XF0`, … standard-14 Type 1, WinAnsi; empty when no text is shown);
`notes` lists what was approximated or left out, deduplicated per item and
kind.

- **Draws:** a field, draw, subform or exclGroup's own `border` (XFA 3.3
  p.629). It draws the solid `fill` (p.734, default white) and the solid
  edges (p.687, default 0.5pt black, one to four repeating, top/right/bottom/left).
  Both are drawn on the nominal extent inset by the border's own `margin`
  (p.50). Background items paint first; siblings paint in layout order; fill
  goes under the edges (p.70).
- **Draws** a field's or draw's plain `value/text` (p.863) in a standard-14
  face: `font` typeface (default Courier), size (default 10pt), weight,
  posture and `fill` colour; `para` `hAlign` left/center/right, `vAlign`
  top/middle/bottom and `lineHeight`. Lines break at newlines and wrap at
  spaces inside the content region (item minus container margin minus a
  text widget's margin), clipped to it. A typeface other than Courier,
  Helvetica or Times is matched to the nearest standard-14 family.
- **Draws** a `caption` placed `left`, `right`, `top` or `bottom` (p.643,
  p.51). Its region is carved from that side of the content region:
  `reserve` wide (left/right) or tall (top/bottom), or, with no positive
  `reserve` (omitted, `0`, `-1`), just enough for its unwrapped text plus
  its own `margin`. Its plain text is set there in its own `font`/`para`;
  the value is set in the rest. An `invisible` caption keeps its region but
  draws nothing; `hidden` and `inactive` ones take no space. A caption
  holding an `image` sizes to the image's natural size instead of text.
- **Draws** an `image` value (p.750-751) of a field (any text widget or
  `imageEdit`), draw or caption: the `href` target when the given
  `XfaImages` holds that exact string (it wins over inline content, p.257),
  else the base64 inline content. The format (JPEG, PNG, GIF, BMP, TIFF) is
  sniffed from the bytes; `contentType` is ignored. `aspect` `fit`
  (default), `none`, `actual`, `width`, `height` sizes it in the content
  region, clipped there by default; with no region area it is drawn at
  natural size. It is emitted as an inline image (`BI … ID … EI`, ASCII-hex)
  because the painted page owns no streams; transparency (an alpha channel
  or colour key) is composited onto white first. Layout does not yet size
  growable containers from an image's natural size.
- **Skips** an item whose own or any ancestor container's `presence` is not
  `visible` (p.68), and a non-visible border, fill or edge.
- **Settings:**
  - `EdgePlacement { Grammar (default), Inward }`: where a `hand="even"` edge
    sits. `Grammar` centres it on the border line (p.630); `Inward` grows it
    inside, as Ch.2 p.38 does (gap G-D1). An explicit `left`/`right` overrides
    either.
  - `MissingFill { None (default), White }`: what a border with no `fill`
    element paints (gap G-D2).
  - `FontWeight { Normal (default), Bold }` (`with_font_weight`): the weight
    of a `font` with no `weight` attribute; the grammar says normal, p.58
    prose says bold (gap G-T1).
  - `CaptionFont { Own (default), Field }` (`with_caption_font`): the font
    of a caption with no `font` of its own. `Own` uses the `font` defaults,
    as the grammar does; `Field` uses the field's or draw's `font` (gap
    G-D11).
  - `ImagePlacement { TopLeft (default), Para }` (`with_image_placement`):
    where an image smaller than its region sits. `Para` uses the holder's
    `para` `hAlign`/`vAlign`, which p.800/p.803 define for text only (gap
    G-D10).
  - `ImageOverflow { Crop (default), Show }` (`with_image_overflow`):
    whether an image larger than its region is clipped, as Acrobat does
    (p.492), or drawn whole (gap G-IM2).
  - `image_dpi: u16` (`with_image_dpi`, default 72; `0` reads as 72): the
    resolution assumed for an image that records none, which sets its
    natural size (p.51: application-dependent).
  - `ThreeDStroke { Bevel (default), Plain }` (`with_three_d_stroke`): how a
    `lowered`/`raised`/`etched`/`embossed` edge draws. `Bevel` paints fixed
    grey bands inside the border (PDFium's table, the edge colour ignored;
    the first edge's stroke sets a box's look, and a round check button
    draws every kind as lowered; a rounded border or an arc, which have no
    witness, strokes its outline in the inner band's two greys, split on
    the box's top-right to bottom-left diagonal); `Plain` strokes the edge's thickness and
    colour and notes `StrokeApproximated` (gap G-CB11; p.688-689 give the
    intent only).
  - `CheckCaption { Fit (default), Remainder }` (`with_check_caption`): a
    check button's caption region when `reserve` is zero, negative or
    absent. `Fit` sizes it to the caption content (p.644; a negative
    reserve reads as omitted, G-CB12/13); `Remainder` gives it everything
    but the box, which then sits against the far edge (PDFium, G-CB14).
  - `CheckEdge { Plain (default), Spec }` (`with_check_edge`): a square
    check button whose ui `border` has no `edge`. `Plain` strokes the
    default 0.5pt black edge around the box, as viewers do and as a round
    button already is; `Spec` only fills it (p.38, gap G-CB4).
  - `DashLengths { Scaled (default), Fixed }` (`with_dash_lengths`): a
    `dashed`/`dotted`/`dashDot`/`dashDotDot` edge's dash array. `Scaled`
    is multiples of the thickness t (`[4t 2t]`, `[t 2t]`, `[3t 2t t 2t]`,
    `[3t 2t t 2t t 2t]`); `Fixed` is Acrobat's 3pt arrays at every
    thickness (gap G-D5: p.688 names shapes, not lengths).
  - `DashCaps { Projecting (default), Round }` (`with_dash_caps`): square
    ends projecting t/2 (`2 J`), or round ends with each dash shortened
    and each gap widened by t so the period holds.
  - `ArcCircle { Diameter (default), Radius }` (`with_arc_circle`): a
    `circular="1"` arc is the circle inscribed in its region, or one whose
    radius is the region's smaller side (gap G-D9).
  - `ArcFill { Pie (default), Chord }` (`with_arc_fill`): a filled arc
    under 360 degrees closes through the centre or straight between its
    ends (gap G-D9).
  - `Medium { Screen (default), Paper }` (`with_medium`): the screen
    presentation draws a drop-down `choiceList`'s button and a `signature`
    widget's border; paper draws neither (pp.482-483).
  - `PictureRounding { HalfUp (default), HalfEven, Truncate }`
    (`with_picture_rounding`): how a `num{}` picture drops fraction digits
    it has no place for; half-up is half away from zero (gap G-W10).
  - `Stipple { Viewer (default), Spec }` (`with_stipple`): a `stipple`
    fill's `rate` of 25, 50 or 75 blends its colour over white and any
    other rate is solid, as viewers draw it; `Spec` blends `rate` percent
    over the fill colour (p.806; gap G-D6).
- **Fills.** A `fill` is solid, a `linear` (axial) or `radial` shading
  spanning the box it paints (radial as the inscribed ellipse; gap G-F1),
  `pattern` hatching 0.5pt lines 4pt apart (gap G-D5) or a uniform
  `stipple` blend (gap G-F2). A type child with no `color` is black
  (gap G-D4). The shadings are named `XS0`, `XS1`, ... under `/Shading`
  in `PaintedPage::resources`.
- **Field widgets.** A value element of any scalar type (`text`, `date`,
  `time`, `dateTime`, `integer`, `decimal`, `float`, `boolean`) is drawn,
  through the field's display picture (`format/picture`, Ch.26: `date{}`,
  `time{}`, `num{}`, `text{}`, `null{}`, `zero{}`, `|` alternates,
  predefined `date.short{}`-style pictures in `en_US`; rounding per
  `PictureRounding`). A
  value no alternate matches shows as saved. `passwordEdit` shows one
  `passwordChar` (default `*`) per character. A `choiceList` shows its
  selection's display text (positional `items`, `save="1"` holding values),
  or with `open="always"`/`multiSelect` every item with the selection
  highlighted. A `button` shows its caption over its whole content region.
  A `barcode` shows its value as text.
- **Shape values.** A draw's `rectangle`, `line` or `arc` value is drawn in
  its content region: a rectangle like a border (a corner `radius` rounds
  only with `join="round"`; `join` defaults to square, a cut corner,
  p.663), a line corner to corner per `slope` (`\` default, `/`) shifted
  by `hand`, an arc from `startAngle` through `sweepAngle` degrees
  counter-clockwise from 3 o'clock, filled per its `fill`. The shape's
  `edge` `cap` (square default, butt, round) is honoured.
- **★ What the UI must disclose:** every `PaintNote` (path + `PaintNoteKind`):
  - `Content`: a non-plain-text caption, an `inline` caption beside a
    non-text or rich value, a rich or non-text value, or a widget pdfcer
    does not draw, not drawn yet. A plain-text `inline` caption is set
    directly before the value text in the value's font and paragraph
    (p.643); one declaring its own `font` notes `Text`.
  - `Font`: the typeface was drawn in a substituted standard-14 face.
  - `Choice`: a `choiceList` value shown as saved (it matches no item and
    `textEntry` is off, or the items come from `bindItems`, which are not
    resolved; an open list with `bindItems` shows no items).
  - `Picture`: a display picture applied only in part: a symbol pdfcer does
    not format (the value shows as saved), or month, day or currency names
    shown in English under a non-English `locale`.
  - `Barcode`: a `barcode` value shown as text; barcodes are not encoded.
  - `Script`: a value shown from a recognised page-number script (a
    `$layout` `ready` event assigning `xfa.layout.page(this)`,
    `pageCount()`, `absPage`/`absPageCount`, `sheet`/`sheetCount` (one
    sheet per page) and their FormCalc `$` spellings to the field
    itself), matched by text and never run. Any other script is ignored.
    A plain value's `para` margins and spacing apply; a non-zero
    `textIndent` is not drawn and notes `Text`.
  - `Text`: text approximated: an unencodable character, a word wider than
    the region, overflow, justify/radix alignment drawn left, or a comb
    value with more characters than cells. A `comb` (in `textEdit`,
    `numericEdit`, `dateTimeEdit`) draws `numberOfCells` (else the value's
    `maxChars`, else 1) equal cells across the widget's border box, one
    character centred per cell (a combining mark shares its base's cell),
    tines in the border's bottom edge (gap G-W17).
  - `Stroke`: an edge `stroke` value XFA does not name, drawn solid.
  - `Shape`: a `line` `slope`, an `arc` angle or an edge `cap` XFA does not
    name or that is not a number; its default was used.
  - `Rotate`: a `rotate` not a multiple of 90 or not a number (handled per
    `OddRotate`), or one on a subform or exclusion group (ignored).
  - `StrokeApproximated`: a 3-D edge drawn without the witness's bands:
    plain (`Plain`, a line draw, or a later edge whose first edge is not
    3-D) or two-tone (a rounded border or an arc).
  - `FillType`: never produced; every fill type is drawn.
  - `Corner`: an inverted corner; its concave shape is inferred (G-D18).
  - `OpenBreak`: `break="open"`, drawn closed.
  - `Color`: an unreadable colour; the default was used.
  - `Image`: an image not drawn: its `href` is not in the `XfaImages`
    passed in (never fetched from disk or network), or its bytes are not
    a decodable image.
  - `ImageTransparency`: an image's transparency was flattened onto white.

- **Linked images:** `pdfcer_xfa::XfaImages` maps an exact `href`
  string to image bytes. `XfaImages::from_view(&DocumentView)` reads the
  catalog's `/Names /XFAImages` name tree (XFA 3.3 p.257; in no PDF-spec
  table): string keys to streams only, filters decoded, `/Kids` walked once
  per node under the shared depth/node caps, at most `MAX_XFA_IMAGE_BYTES`
  (256 MiB) in total; `is_complete()` is `false` when a cap cut it short.
  `new()` / `insert(href, bytes)` let a shell supply images itself.
  `paint_page_with_images(&Template, &LayoutPage, &PaintOptions,
  &XfaImages)` resolves through it; `paint_page` passes an empty set.
  `paint_page_with(…, &XfaImages, &XfaFonts)` also sets text in supplied
  faces and returns them in `PaintedPage::fonts: Vec<PaintedFont { name,
  base_font, supplied, program, refusal }>`; a supplied face's `/Font`
  entry carries an inline descriptor with no program, which a writer
  (`materialize_xfa`) fills from `program`.
- **Image streams.** `PaintOptions::with_image_streams(ImageStreams)`:
  `Inline` (default) draws `BI … ID … EI`; `XObject` draws `/XIn Do` and
  returns each image as `PaintedPage::images: Vec<PaintedImage { name,
  dict, data }>` (`dict` has no `/Length`) for the caller to write as an
  image XObject under `/Resources /XObject`.
- **Rasterizing it:** `pdfcer_render::xfa::render_xfa_page(&DocumentView,
  &Template, &LayoutPage, &PaintOptions, scale, &RenderOptions) ->
  Result<RenderedXfaPage { page: RenderedPage, notes }, RenderError>`
  builds `XfaImages::from_view` itself; `render_xfa_page_with_images(…,
  &XfaImages, scale, &RenderOptions)` takes a prebuilt set, for drawing
  many pages of one file. Both set text in
  `pdfcer_render::font::xfa_fonts(&options.fonts)`, so the faces in
  `RenderOptions::fonts` are the faces the page is laid and drawn in. The
  pixmap is `width` x `height` points at `scale`, white-backed unless
  `RenderOptions` asks for a transparent backdrop. It is a separate entry
  point, not a branch of `render_page`, because the layout's page count need
  not match the file's placeholder pages: the shell chooses which page set
  it shows. Errors: `BadRasterSize` (empty or over `MAX_PIXMAP_EDGE`),
  `RasterizerLimit`, `Cancelled`. Its CLI callers are `xfa-layout --png-dir` and `render-page` on a dynamic form.
- **Spec slice:** `D:\Dev\Rag-Specialized\PDF_Spec\adobe_ext\adobe_ext__xfa_appearance_drawing.md`
  (gaps G-D1 to G-D19).

`Field` (`forms.rs`) → `fully_qualified_name`, `partial_name`,
`alternate_name` (`/TU`), `mapping_name` (`/TM`), `rich_value` (`/RV`),
`default_style` (`/DS`), `value: FieldValue`, `selected_indices`,
`widgets: Vec<Widget>`, `has_additional_actions`, `shares_parent_name`,
`parent`. Predicates: `is_fillable()`, `is_rich_text()`,
`radios_in_unison()`, `has_appearance()`.

`Widget` (`forms.rs`) → `id`, `rect`, `appearance_state`, `on_states`,
`has_off_appearance`, `page`, `caption` (`/MK /CA`), **`background`** (`/MK /BG`,
`MkColor`), `rotation` (`/MK /R`), **`free_angle`** (`Option<f64>`, the free turn on top of `/MK /R` that `turn_widget` writes, read by its own rule; `None` = upright), **`free_size`** (`Option<(f64, f64)>`, the unturned box that angle turns, `/Rect` frame before the `/MK /R` swap; `Some` exactly when `free_angle` is), **`opacity`** (`/CA` as stated; `None` = absent, i.e. opaque), **`border`**, **`visibility`**,
**`annot_flags`**, `has_normal_appearance`, `merged`, **`icon`** (`/MK /I`,
`Option<ObjId>` — the push button's icon form), **`caption_position`**
(`/MK /TP`, `Option<annot_author::CaptionPosition>`; `None` = absent, which
Table 189 reads as caption only). Both written by `edit_widget`
(`02-editing-and-saving.md`, "Push-button icons").

**`background: Option<MkColor>` (`/MK /BG`).** For an on-page field editor that
tints its live text box the field's own colour. `None` = the key is ABSENT;
`Some(MkColor::None)` = an EMPTY array, Table 189's explicit "no colour" — the
two are distinct facts, both meaning "keep the theme's box" but for reasons the
file separates. `MkColor` is `None | Gray(f32) | Rgb(f32,f32,f32) |
Cmyk(f32,f32,f32,f32)`; DeviceCMYK is kept raw, **never** flattened to RGB, and
no default is ever substituted (same `None`-is-a-fact rule as `border`). A
nonconforming component count is declined (parses to `None`, i.e. absent). This
does NOT breach R43 — pdfcer still paints the baked `/AP`; the field feeds an
editor overlay. (A widget with NO `/AP` is a different case — see "Widgets with
no `/AP`" below.)

#### Widgets with no `/AP` — drawn at render time, never written (`Pass 646.8`, `G230`)

ISO 32000-1 §12.7.3.3: with `/NeedAppearances true` the reader "shall
construct an appearance stream dynamically at viewing time"; §12.5.2 lets a
handler ignore `/AP`. So `pdfcer-render` draws a `/Widget` lacking `/AP /N`
from its own field data — **on by default**, in memory, **zero bytes
written**: an untouched save stays byte-identical, `Widget::has_normal_appearance`
stays `false`, `widget_rects` / `parse_acroform` / hit-testing are unchanged.

| item | contract |
|---|---|
| `pdfcer_render::WidgetsWithoutAp` | `#[non_exhaustive]` enum, `Draw` (default) or `Blank` (the pre-646.8 behaviour). |
| `RenderOptions::with_widgets_without_ap(mode)` | `const fn`, carried into `RenderPolicy::widgets_without_ap`. |
| `Diagnostics::annotations_widget_synthesized: usize` | widgets drawn this way on the page; a diagnostic note names each one. CLI `render-page` metrics key `annots_widget_drawn=`. |
| `pdfcer_forms::widget_draw::WidgetAppearances::read(view) -> Option<Self>` | reads the AcroForm and `/DR` fonts once per page; `None` = no `/AcroForm`. |
| `WidgetAppearances::with_rich_style_precedence(self, precedence: richtext::RichStylePrecedence) -> Self` | `const fn`; which of `/DS` and `/DA` fills unset rich-text run style (RT-A6). Default `RichStyleFirst`; pass the session's `rich_style_precedence()` so view-time drawing matches regeneration. |
| `WidgetAppearances::appearance(&self, view, widget_id) -> Option<SynthesizedAppearance>` | the `/AP /N` form a regenerate would build, never inserted. `None` for a widget not in the form or with no `/Rect`. A signature field (§12.7.4.5, `Pass 700.10`) draws as its `/MK` border and background plus a grey vector "sign here" marker (no text) when unsigned, and as its signature dictionary's `/Name` and humanised `/M` only (§12.8.1 Table 252), in standard-14 Helvetica auto-sized 4–10 pt, when signed — never a validity claim, never `/Reason`/`/Location`; a document timestamp's (`/SubFilter /ETSI.RFC3161`) properties are ignored. An existing signature `/AP` is always painted as stored (`/NeedAppearances` never redraws a signature). |
| `SynthesizedAppearance { ap_dict, content, kind, notes }` | `#[non_exhaustive]`; `kind: SynthesizedKind` = `Text`, `Choice`, `CheckBox`, `RadioButton`, `PushButton`, `SignaturePlaceholder` (unsigned), `Signature` (signed). `notes: field_display::DisplayNotes`. |
| `pdfcer_forms::widget_draw::SignatureAppearanceBuilder` | `Pass 700.10`. `new(name, date)` (`date` a PDF date, humanised as `2026.11.11 12:00:00 Z`, else drawn as given), `.reason(..)`, `.location(..)`, `.image(SignatureImage::new(xobject, width, height))`, `.labels(SignatureLabels::Plain \| Described)` (`Described` = `Digitally signed by …` / `Date: …`), `.chrome(WidgetChrome)` (else a thin black frame); `build(w, h) -> Result<SignatureAppearance, SignatureAppearanceError>`. Image + text: image at the left of a wide rect, the top of a tall one, aspect kept, its region what the aspect needs at the full height (width), at most half; image only fills the rect. Text shrinks from `APPEARANCE_MAX_SIZE` (10) to `APPEARANCE_MIN_SIZE` (4); below that the optional lines drop (location, then reason); the name and date never drop — `Err(DoesNotFit { lines, width, height, min_size })`. Never overflows the rect. |
| `SignatureAppearance { ap_dict, content, lines, dropped, font_size, auto_sized, image_drawn }` | `#[non_exhaustive]`. `ap_dict` is a form dict without `/Length` (resources: inline `/Helv`, `/Im0` when the image is drawn); `dropped` = optional lines left out; `auto_sized` = set below 10 pt. Write it as `/AP /N` only at the caller's commit point; disclose `dropped`/`auto_sized` (rule 4). |
| `pdfcer_forms::field_display::DisplayNotes` | `#[non_exhaustive]`. `formatted: bool`, `unformatted: Option<String>` (the plain-words reason `/V` was drawn unformatted), `ignored_top_index: Option<i64>`, `ignored_selected: Vec<i64>`, `rich_text: bool` (drawn from `/RV`), `rich_ignored: Vec<String>` (unsupported tags as `<u>`, CSS as property names), `rich_fonts: Vec<String>` (`"from -> to"`), `rich_unreadable: Option<String>` (why a stored `/RV` was drawn plain: it would not parse, or its stream would not decode), `signature_text: Vec<String>` (a signed field's lines drawn from `/Name` and `/M`), `signature_omitted: Vec<String>` (what that drawing left out and why); `is_empty()`, `ignored_list_indices()`. Show a non-empty note off-canvas (rule 4). |

What is drawn: text value in the `/DA` font, size (`0 Tf` auto-fits) and
colour, `/Q`, comb, multiline, password mask, and a text or editable-combo
field's recognised `AF*_Format` output (red when its negative style says so;
`/V` unchanged); a combo's selected value; a list box's `/Opt` rows from `/TI`
(else the first window holding the first selection) with a band behind each
selected row (`/V`, else `/I`);
check/radio on or off from `/AS` (else `/V`), glyph from `/MK /CA`;
push-button caption; `/MK /BC` / `/BG` with `/BS` width and dash; `/MK /R`.
Same builders as `regenerate_appearances`, so a later regenerate draws the
same picture. Rule 4: the drawing carries no mark; the disclosure is the
counter and note. A shell that drew its own copy of these values can drop it.

Also in this Pass: a **single-line** (and comb) text field's value is now
vertically centred in its box (it sat at the top of a tall box), in both this
drawing and `regenerate_appearances`. Multiline layout is unchanged.

#### `/NeedAppearances`, the field highlight and field-text geometry (`X070`)

**`/NeedAppearances` is honoured at display time.** §12.7.2 Table 218: the
flag asks the reader to construct appearance streams for all fields. With it
set, `pdfcer-render` draws each **text and choice** widget from `/V` with the
same builder as the no-`/AP` case above, over the stored `/AP /N`; **buttons
and signatures keep their stored appearance** (their `/AP` *is* their state).
Nothing is written: a save stays byte-identical. A redrawn widget is counted
in its own counter, not `annotations_painted`.

| item | contract |
|---|---|
| `pdfcer_render::NeedAppearances` | `#[non_exhaustive]` enum: `Honour` (default) or `AsStored` (always paint the stored `/AP`). |
| `RenderOptions::with_need_appearances(mode)` | `const fn`, carried into `RenderPolicy::need_appearances`. |
| `Diagnostics::widgets_redrawn_for_need_appearances: usize` | widgets drawn from `/V` instead of their stored `/AP`. CLI `render-page` key `annots_need_appearances_redrawn=`, stderr note when non-zero; flag `--need-appearances honour\|as-stored` on `render-page` and `export-image`. |

**★ UI must disclose:** when the count is non-zero, say off-canvas that the
form's stored appearances may be stale and fields are shown from their values.

**The field highlight is editor chrome** (rule 4's R167 allowance: it marks
editability, not uncertainty), off by default and never drawn when
`print_intent` is set.

| item | contract |
|---|---|
| `pdfcer_render::FieldHighlight { fill: [u8; 4], required_border: [u8; 4] }` | `#[non_exhaustive]`, `Copy`; straight RGBA. `FieldHighlight::new(fill, required_border)` (`const fn`); `Default` = fill `[204, 215, 255, 160]`, border `[255, 0, 0, 255]`. |
| `RenderOptions::with_field_highlight(Option<FieldHighlight>)` | `const fn`; `None` (default) renders exactly as without it. |

The fill goes **behind** the widget's appearance on its `/Rect` (so glyphs
keep their colour) for every visible, non-read-only (Table 221 bit 1) text,
choice, check box, radio and signature widget in the AcroForm. Push buttons
and read-only fields get none. A required field (bit 2) also gets a 1 pt
border in `required_border`, drawn **after** the appearance so an opaque
`/BG` cannot hide it.

**Field-text geometry**, for an editor's caret: the text laid out exactly as
the appearance draws it — `/DA` font and size (auto size included), `/Q`,
Multiline wrap, Comb with `/MaxLen`, Password masking, `/MK /R`.

| item | contract |
|---|---|
| `WidgetAppearances::field(&self, widget_id) -> Option<&Field>` | the parsed field a widget belongs to. |
| `WidgetAppearances::text_geometry(&self, widget_id, text: &str) -> Option<FieldTextGeometry>` | `text` is any string (what the operator is typing), not necessarily `/V`. `None` for a button or signature field, an unknown widget, no `/Rect`, or a `/DA` the layout refuses. An unencodable character is measured as `?`, as drawn; never panics. |
| `FieldTextGeometry { font_size, lines: Vec<FieldTextLine>, chars: Vec<FieldTextChar> }` | `#[non_exhaustive]`; page space (`PagePoint = [f64; 2]`). |
| `FieldTextLine { corners: [PagePoint; 4], start, end }` | line box `ll, lr, ur, ul`; `start..end` byte offsets into `text`. |
| `FieldTextChar { offset, end, line, start: PagePoint, stop: PagePoint }` | one per `char`; byte offsets; `start`/`stop` on the baseline. Collapsed spaces, line breaks and characters past a comb's cells are zero width. |
| `FieldTextGeometry::carets(&self) -> Vec<FieldCaret>` | before each character and after each line's last; an offset at a soft wrap appears twice. An empty string gives one caret at the text start. |
| `FieldTextGeometry::caret_segment(&self, offset) -> Option<[PagePoint; 2]>` | bottom, top. An offset at a soft wrap resolves to the start of the next line. `None` past the end or inside a multi-byte character. |
| `FieldTextGeometry::caret_at_point(&self, x, y) -> usize` | nearest line band, then nearest caret. |
| `FieldCaret { offset, line, bottom: PagePoint, top: PagePoint }` | `#[non_exhaustive]`, `Copy`; rotated with `/MK /R`. |
| `pdfcer_fonts::vartext::{layout_variable_text, layout_comb_text}` | the form-space layout under it: `TextLayout { font_size, ascent, descent, lines: Vec<LineLayout>, unencodable_chars }`, `LineLayout { start, end, baseline, x0, x1, chars: Vec<CharSpan> }`, `CharSpan { offset, end, x0, x1 }` (`CharSpan::new`). |

#### Rollover and down appearances on request (`X071` part 1)

§12.5.5 Table 168: `/N` is required; `/R` (pointer over) and `/D` (pressed)
are optional, each a stream or an `/AS`-keyed subdictionary, and **default to
`/N`**. pdfcer draws one chosen state per render; it never animates. `/AS`
selects inside `/R` or `/D` exactly as inside `/N`. A state the annotation
lacks is drawn from `/N`, **counted and noted** (rule 4). A `/NeedAppearances`
redraw replaces `/N` only, never a stored `/R` or `/D`.

A **push button with no `/AP`** is built in the asked state: Down inverts the
bevel/inset bands (`/BS /S /B` or `/I`) and uses the `/MK /AC` caption, else
`/CA`; Rollover uses `/MK /RC`, else `/CA` (§12.5.6.19 Table 189). Other
widgets without `/AP` have no built-in pressed look and count as a fallback.

**Divergence from Table 188:** "a highlighting mode other than P shall
override any down appearance". pdfcer still draws `/D` when it is asked for,
because the caller asked to see it, and says so in a note when `/H` is not
`P` or `T` (absent `/H` is `I`).

| item | contract |
|---|---|
| `pdfcer_annot::annot::AppearanceKind` | `#[non_exhaustive]`, `Copy`, `Hash`: `Normal` (default), `Rollover`, `Down`. `ap_key(self) -> &'static [u8]` = `N`, `R`, `D`. |
| `annot::select_appearance(graph, annot: &Dict, kind, missing_as) -> SelectedAppearance` | the `/AP` entry for `kind`, through the same `/AS` rules as `/N`. |
| `SelectedAppearance { appearance, fell_back_to_normal, highlight_overrides_down }` | `#[non_exhaustive]`. `fell_back_to_normal`: the entry was absent or unusable, `appearance` is `/N`'s. `highlight_overrides_down`: `kind` is `Down` on a widget whose `/H` is not `P` or `T`. |
| `WidgetAppearances::appearance_in(&self, view, widget_id, kind) -> Option<SynthesizedAppearance>` | `appearance` in a chosen state; differs from `Normal` only for a push button. `appearance(..)` is `appearance_in(.., Normal)`. |
| `pdfcer_forms::forms::Widget::{alternate_caption, rollover_caption}: Option<Vec<u8>>` | `/MK /AC` and `/MK /RC`, raw bytes. |
| `annot_author::WidgetChrome::pressed: bool` / `with_pressed(bool)` | `const fn`; swaps the light and dark bevel/inset bands. |
| `RenderOptions::with_widget_state(kind)` | `const fn`; the state every widget is drawn in (default `Normal`). Non-widgets stay `/N`. Carried into `RenderPolicy::widget_state`. |
| `RenderOptions::with_appearance_states(impl IntoIterator<Item = (ObjId, AppearanceKind)>)` | per-annotation choice by object id, overriding `widget_state`; any annotation subtype. A GUI sets the hovered or pressed widget here. Carried into `RenderPolicy::appearance_states`. |
| `Diagnostics::annotations_state_fallback: usize` | annotations asked for `/R` or `/D` and drawn from `/N`; a note names each. CLI `render-page` key `annots_state_fallback=` (last key), stderr note when non-zero; flag `--widget-state normal\|rollover\|down` on `render-page` and `export-image`. |

**★ UI must disclose:** a non-zero fallback count, off-canvas, when the operator
asked to preview a state.

#### Markup annotations with no `/AP` — drawn from their own geometry (`Pass 646.20`–`646.22`, `G236`, decision 203)

§12.5.2 lets a reader provide its own appearance. `pdfcer-render` draws an
`/Ink`, `/Highlight`, `/Underline`, `/StrikeOut`, `/Squiggly`, `/Square`,
`/Circle`, `/Polygon`, `/PolyLine`, plain `/Line` or `/FreeText` lacking `/AP /N` from the
geometry and colours the file states, through the same baker as an authored
annotation (`spec_from_dict` → `build_appearance_opts`). **On by default, zero
bytes written.** Placed at `/Rect` and painted at the file's `/CA`.

| item | contract |
|---|---|
| `pdfcer_render::MarkupWithoutAp` | `#[non_exhaustive]` enum, `FromGeometry` (default) or `Blank`. |
| `RenderOptions::with_markup_without_ap(mode)` | `const fn`, carried into `RenderPolicy::markup_without_ap`. |
| `Diagnostics::annotations_geometry_drawn: BTreeMap<String, usize>` | drawn this way, per `/Subtype`. Still counted in `annotations_without_ap`, never in `annotations_painted`. One note per annotation. CLI `render-page` metrics key `annots_geometry_drawn=` (the sum); `render-page` and `export-image` flags `--markup-without-ap from-geometry` or `blank`, and `--widgets-without-ap draw` or `blank`. |
| `pdfcer_forms::annot_author::Quad::from_quad_points(&[f64; 8]) -> Quad` | one `/QuadPoints` group in **any** corner order (spec counterclockwise, Acrobat reading order, bottom-pair-first): the first edge is the text direction. `spec_from_dict` reads through it, so restyling a foreign text markup no longer bow-ties. |
| `annot_author::appearance_options_from_dict(graph, annot) -> AppearanceOptions` | the `/BS` dash the dictionary states. |
| `annot_author::rect_inside_differences(graph, annot) -> Option<Rect>` | `/Rect` inset by `/RD` (§12.5.6.8); used for `/Square` without `/BE` and `/Circle`. |

**Declined, left blank, named in the note:** no device `/C` (closed shapes:
neither `/C` nor `/IC`); a `/Line` with `/Cap true`, `/LL` or `/IT
/LineDimension` (a **pdf dimension** — pdfcer never draws a measurement it did
not author); malformed geometry or a 2.0 `/Path`-only shape.

**`/FreeText` (`Pass 646.22`)** is drawn from `/DA`, `/Contents`, `/Q`, `/Rect`
less `/RD`, wrapped to the inner box, through `text_spec_from_dict` →
`build_text_annotation`. Two things the file may not state are settings or
disclosures, each named in the annotation's note:

| item | contract |
|---|---|
| `pdfcer_render::FreeTextC` | re-export of `pdfcer_forms::annot_author::FreeTextC`; `#[non_exhaustive]` enum, `Fill` (default, Acrobat's reading: `/C` fills the box, no border) or `Border` (pdfcer's own convention: `/C` strokes the border). Consulted only when there is no `/IC`; with `/IC`, `/C` is always the border. ISO 32000 defines no FreeText fill key. Note: `/C read as the fill colour`, plus `border not drawn: no key states its colour` when `/BS` is present. |
| `RenderOptions::with_free_text_c(mode)` | `const fn`, carried into `RenderPolicy::free_text_c`. The persisted choice is `Settings::free_text_c` (key `free_text_c`). CLI `--free-text-c fill` or `border` on `render-page` and `export-image`; without the flag the CLI uses the setting. |
| font | the `/DA` font name resolved through the AcroForm `/DR /Font` (§12.7.3.3) to a standard-14 `/BaseFont`; anything else draws in Helvetica, noted `font /<name> … drawn in Helvetica`. |
| other notes | `/RC` present: rich-text styling not reproduced; `0 Tf`: the chosen size; characters outside WinAnsi drawn as `?`. |
| callout (`Pass 781.2.d`) | `/IT /FreeTextCallout` with a 4- or 6-number `/CL` is drawn by the restyle's own builder (`FreeTextFrame::callout`): the line and its `/LE` ending (any Table 179 style, never filled: FreeText has no ending interior) across `/Rect`, the box and text in the `/RD` inner rectangle. Notes: `callout line (/CL) drawn` (plus `; its /LE ending sized by pdfcer` when it has one, Table 179 sizes none); `callout line drawn in black: no key states its colour` under `Fill`; `/CL not drawn: no /IT /FreeTextCallout` for `/CL` without the intent; `callout line (/CL) not drawn: not four or six numbers` for a callout whose `/CL` is malformed (the box and text are drawn in the `/RD` inner rectangle, the line is not); `callout ending (/LE) not drawn: not a Table 179 style`; `border effect (/BE) drawn straight`. |

Declined: rich text with no plain `/Contents`; a missing or unreadable `/DA`.

**Annotation `/CA` over a stored `/AP` (`Pass 984.0`).** ISO 32000-1 Table
170, `CA`: *"The specified value shall not used if the annotation has an
appearance stream; in that case, the appearance stream shall specify any
transparency."* ISO 32000-2 §12.5.2 (as corrected): a reader "shall ignore the
values of the ... CA, ca ... keys" when rendering the appearance dictionary.
So an annotation WITH `/AP /N` is painted with the stream's own transparency
only, on every route (page, region, print, thumbnail, the display-list
recorder behind SVG/EMF/GPU export) and in `flatten_annotations`. An
annotation WITHOUT one, drawn from geometry or as a named icon, is painted
at its `/CA` exactly as before, under both modes.

| item | contract |
|---|---|
| `pdfcer_render::AnnotationOpacity` | re-export of `pdfcer_annot::options::AnnotationOpacity`; `#[non_exhaustive]` enum, `Copy + Eq + Hash + Default`. `AppearanceStreamOnly` (default, the standard's rule) or `OverAppearanceStream` (the annotation's `/CA` is also composited over its `/AP`, as one object; what pdfcer drew before this option existed). `over_appearance_stream(self, ca: Option<f64>) -> f64` = the alpha to composite an `/AP` at: 1.0 under the default, `ca` (absent = 1.0) under the option. |
| `RenderOptions::with_annotation_opacity(mode)` | `const fn`, `#[must_use]`, carried into `RenderPolicy::annotation_opacity` (pub fields of the same name on both). No settings-file key. CLI `--annotation-opacity appearance-stream-only` or `over-appearance-stream` on `render-page` and `export-image`. |
| not read | the annotation dictionary's `/ca` and `/BM` are not read by render under either mode. (32000-2 §12.5.5 as published says the appearance is composited using the annotation's `BM`, `ca` and `CA`, contradicting §12.5.2; the conflict is open upstream, and pdfcer follows §12.5.2 and 32000-1.) |
| consequence for a shell | a file whose annotation has `/CA` < 1 and an opaque `/AP` now renders OPAQUE by default, as other readers show it. Offer `OverAppearanceStream` where the previous look is wanted. Every pdfcer verb that authors or restyles an annotation at an opacity below 1 (`add_markup_with`, `add_text_annotation_with`, the icon and stamp authors, `set_markup_style`, `set_annot_opacity`, resize/reshape/respan/paste regeneration, ce dimension styles, `bake_missing_appearances`) draws the opacity into the `/AP` it writes (`pdfcer_annot::verbs::ap_opacity`: the look as an isolated transparency group under an `ExtGState` `/CA`+`/ca`, a Highlight's `/BM` hoisted onto it) and keeps `/CA`, so such an annotation keeps its opacity under the default, in other readers, and through `flatten_annotations`; under `OverAppearanceStream` it is faded twice. Files pdfcer saved before this had `/CA` beside an opaque `/AP`: `set_annot_opacity` or a restyle redraws them. |
| `Diagnostics::annotations_opacity_not_applied: usize` | painted annotations with `/CA` < 1 whose appearance stream was painted without it under the default (0 under `OverAppearanceStream`); an appearance pdfcer drew at that opacity is not counted. Off-canvas only: the pixels are the same whether or not it is read. CLI `render-page` / `export-image` print `note: N annotation(s) carry /CA that was not applied over their appearance stream` on stderr. |

**The derivation is core's (`Pass 646.23`)**, shared by render and the opt-in
bake verb (`annotations_mut().bake_missing_appearances`, 02), so the two cannot
drift:

| item | contract |
|---|---|
| `annot_author::DERIVED_SUBTYPES: [&str; 11]` | the subtypes drawn this way. |
| `annot_author::derive_appearance(graph, dict, free_text_c) -> Result<DerivedAppearance, NotDerived>` | the look for one `/AP`-less annotation dictionary. `DerivedAppearance { ap_dict, ap_content, rect, notes }`; `NotDerived { reason }` (`thiserror`, `#[non_exhaustive]`) carries the declined reason above. |
| `DerivedAppearance::place(own_rect: Option<Rect>) -> PlacedAppearance { ap_dict, rect, rect_changed }` | where the look goes: `rect` = the annotation's `/Rect` widened to hold the look (the `/BBox` widened with it), so §12.5.5 placement reproduces it; render paints through this and the bake writes it. The `/BBox` clips (§8.10.1) on both paths. |

#### ★★ `border` and `visibility` — read this before wiring a properties control (`Pass 146.0`)

**`border: Option<BorderSpec>`. `None` means THE FILE STATES NO BORDER. It is
not `BorderSpec::default()`, and substituting one is the defect this field was
added to prevent.**

`BorderSpec::default()` is *solid, one point* — Table 166's own defaults,
chosen so that **authoring** a widget without specifying a border reproduces
the bytes pdfcer has always written. That is correct for a writer and a lie
from a reader. A properties control seeded from it would display *Solid, 1 pt*
over a widget whose file says nothing, and **the operator's first press would
write that invention into their document**, silently replacing a border they
never looked at.

`pdfcer-gui` refused to ship the control rather than do that, and cited pdfcer's
own precedent: the text-colour swatch shows *a sentence* rather than a
nearest-RGB approximation for a run painted in DeviceCMYK, because a swatch
showing ink as RGB would write that RGB back on the next press. Same failure,
same refusal. ⇒ **`None` is a fact to display, not a value to substitute.**

Both spellings are read. `/BS` (Table 166) wins when present, per §12.5.4;
otherwise `/Border` (Table 164) yields the width, and the style is `Dashed`
when a **non-empty** dash array is present and `Solid` otherwise — a faithful
reading of an array that has no style key, not an inference. A `/BS` present
but missing `/W` takes Table 166's default of **1**: the file has committed to
having a border, so filling in the width the standard specifies is reading.
A width of **0** is a value ("no border", Table 166), never an absence.

**`visibility: Option<Visibility>` is exact-or-`None` over the visibility
bits, and `annot_flags` carries the raw `/F` beside it.** `Visibility` is the
four combinations pdfcer can *set*. A visibility-bit combination outside them
is refused rather than collapsed onto the nearest (the border defect in a
different hat); `annot_flags` lets a control show the real word instead.

**Only the visibility bits are compared.** `Visibility::FLAG_MASK` is
`Hidden | Print | NoView` (2|4|32, Table 165); every other bit (`ReadOnly`,
`Locked`, `NoZoom`, `LockedContents`, ...) is independent of visibility, so
`Print | NoZoom` reads as `VisibleAndPrints`. `edit_widget` writes
`Visibility::apply_to(old_F)`: it replaces those three bits and preserves the
rest. `None` therefore means the visibility bits are a combination outside
the four (e.g. `Hidden | Print`).

`/F` absent is `0` per Table 164, which **is** one of the four (`ScreenOnly`) —
so `None` always means *present and unmappable*, never *absent*.

**Why this is on the parsed model rather than a separate query.** `caption` is
already modelled here for the same reason, in its own words: modelling it is
what lets a caption be listed, copied and compared. A border is the same kind
of fact, and a second locator would be a second way to reach it.

CLI: `pdfcer list-fields --widgets` prints one line per widget with rect,
border, visibility, raw flags and appearance state. Per **widget**, not per
field, because a field may own several widgets with different ones — a single
field-level column would be a lie the moment a field has two.

Guards: `MAX_FORM_FIELDS = 500_000` `forms.rs`,
`MAX_FIELD_TREE_DEPTH = 64` `forms.rs`.

**Fill and value.** All on `EditSession`, all one undo entry.

| call | `edit.rs` |
|---|---|
| `fill_text_field(fqn, text) -> Result<FillOutcome, EditError>` | `12340` |
| `fill_text_field_downgrading_rich_text(fqn, text) -> Result<FillOutcome, EditError>` | `12384` |
| `fill_rich_text_field(fqn, rv, FlatText) -> Result<RichFillOutcome, EditError>` | — |
| `fill_rich_text_field_runs(fqn, &[Run], FlatText) -> Result<RichFillOutcome, EditError>` | `edit/rich_runs.rs` |
| `fill_text_field_storing_password(fqn, text) -> Result<FillOutcome, EditError>` | — |
| `set_button_state(fqn, on_state) -> Result<(), EditError>` | `12570` |
| `set_choice_value(fqn, &[&str]) -> Result<FillOutcome, EditError>` | `13138` |
| `regenerate_appearances() -> Result<RegenOutcome, EditError>` | `13600` |
| `fill_refusal(&self) -> Option<EditError>` — **pre-flight**, grey the control instead of failing late | `12200` |
| `rename_refusal(&self) -> Option<EditError>` — same | `12268` |

**Reset.** `reset_preview(&self, only: Option<&[String]>) -> Vec<ResetPreviewRow>`
`edit.rs` (**non-mutating**), then
`reset_form(&mut self, only) -> Result<ResetOutcome, EditError>` `edit.rs`.

**Interchange.** `export_form_data(&self) -> Option<fdf::FormData>`
`edit.rs` → `FormData::to_fdf(source)` `fdf.rs` /
`to_xfdf(href)` `fdf.rs` / `formcsv::to_csv(&data) -> CsvExport`
`formcsv.rs`. Inbound: `FormData::parse_fdf` `fdf.rs` /
`parse_xfdf` `fdf.rs` / `formcsv::parse_csv` `formcsv.rs`, then
`import_form_data(&data) -> Result<ImportOutcome, EditError>`
`edit.rs`.

**Flatten.** `flatten_fields(names: Option<&[&str]>) -> Result<FlattenOutcome, EditError>`
`edit.rs`. `None` = the whole form.

**Create.** `add_text_field` `edit.rs`, `add_check_box`,
`add_radio_button`, `add_push_button`, `add_choice_field`
 — each takes a `&New*` spec (`NewTextField` `edit.rs`,
`NewCheckBox`, `NewRadioButton`, `NewChoiceField`,
`NewPushButton`) and returns `FieldAuthorOutcome` (`edit.rs`)
carrying `FieldAuthorDisclosures` (`edit.rs`).
`field_defaults(&self, source) -> Result<FieldDefaults, EditError>`
`edit.rs` implements "copy settings from an existing field".

**Structure.** `delete_field`, `field_group_deletion_preview`
, `delete_field_group`, `delete_widget(fqn, index)`,
`rename_field(fqn, new_partial)`, `move_widget(fqn, index, dx, dy)`
.

**Scripts (census + native recompute).** These take a `DocumentView`, not an
`EditSession`:
`form_script::inventory::inventory(&DocumentView) -> ScriptInventory`
(`form_script/inventory.rs`) and
`form_script::recompute::plan(&DocumentView, CommaPolicy) -> RecomputePlan`
(`form_script/recompute.rs`).
Document-wide counters come from `forms::scan_javascript(graph) -> FormJavaScript`
(`forms.rs`).

### 2.3 Minimal worked sequences

**(a) Open → read the tree → fill → save.** Read idiom from
`crates/pdfcer-core/tests/form_field_authoring.rs`.

```rust
use pdfcer_core::{edit::EditSession};
use pdfcer_model::document::Document;
use pdfcer_forms::forms;
use pdfcer_model::writer::SaveOptions;

fn fill(bytes: Vec<u8>) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut session = EditSession::new(Document::from_bytes(bytes)?);

    // Read over the LIVE overlay, so the tree reflects edits already made.
    let form = forms::parse_acroform(&session.graph()).ok_or("no AcroForm")?;
    for f in form.fillable_fields() {
        let _ = (&f.fully_qualified_name, f.is_rich_text(), &f.widgets);
    }

    // Pre-flight: grey the control rather than failing after the click.
    if let Some(why) = session.fill_refusal() {
        return Err(Box::new(why));
    }

    let outcome = session.fill_text_field("Customer", "Ken Mantle")?;
    // MANDATORY disclosures — see §2.5:
    let _ = (
        outcome.xfa_may_disagree,
        outcome.applied_autosize,
        outcome.unencodable_chars,
        outcome.need_appearances_cleared,
    );

    Ok(session.to_incremental_bytes(&SaveOptions::identity())?.0)
}
```

**(b) Selective flatten — the `gui [ ]` opportunity.** From
`crates/pdfcer-core/tests/form_field_hierarchy.rs`.

```rust
// Appearances first: flatten burns the artwork, so there must be artwork.
session.regenerate_appearances()?;
let out = session.flatten_fields(Some(&["Personal.Address.Zip", "Personal.Address.City"]))?;
// out.fields_flattened / widgets_burned / pages_touched — all disclosable.
// Whole form: session.flatten_fields(None)?  — afterwards parse_acroform()
// returns a form with no fields; flatten REMOVES what it burned.
```

**(c) Script recompute — plan, show, then apply.** The borrow shape is
load-bearing; copied from `pdfce@cce414e:crates/pdfce-gui/src/main.rs:8014-8021` and
`cmd_recompute` in `crates/pdfcer-cli/src/fields.rs`.

```rust
use pdfcer_forms::form_script::{calc::CommaPolicy, recompute};

// `session.view()` borrows immutably — the plan MUST be produced in a scope
// that ends before any &mut fill.
let plan = {
    let view = session.view();
    recompute::plan(&view, CommaPolicy::default())
};

// Show the plan. Nothing has changed yet. Skipped rows FIRST (see §2.5).
for s in &plan.skipped { let _ = (&s.field, &s.reason); }
for c in &plan.changes { let _ = (&c.field, &c.previous, &c.proposed, &c.disclosure); }
let _order_is_a_guess = plan.order_source.is_pdfcer_choice();
let _zeros = plan.coerced_operands();

// Only after the operator accepts. There is NO EditSession::apply_recompute —
// applying a plan is a loop the shell writes itself.
for c in plan.changes {
    session.fill_text_field(&c.field, &c.proposed)?;
}
```

### 2.4 ★ What the UI must disclose

Forms are the densest disclosure surface in the crate. Every row below is a
value pdfcer **inferred, substituted or declined** and each has a field on an
outcome struct precisely so the shell can render it — they exist to be shown,
not to be logged.

**On every fill** (`FillOutcome`, `edit.rs`):

1. **`xfa_may_disagree`** (`edit.rs`). The document also carries an
   XFA packet; pdfcer filled the AcroForm half and **cannot write the XFA
   half**, so an XFA-aware viewer may show the old value. *"Nothing about the
   saved file looks wrong"* — which is exactly why the shell must say it. Note
   the deliberate asymmetry: **filling succeeds and discloses; field
   *creation* is refused outright** with `EditError::FieldAuthoringRefusedXfa`
   (`edit.rs`), because a one-sided add makes two viewers disagree
   about how many fields the document has.
2. **`applied_autosize`** (`edit.rs`, `vartext.rs`) — pdfcer
   *chose* the point size by its own heuristic; auto-size is not specified.
   That is an inference. Show the number it picked.
3. **`unencodable_chars`** (`edit.rs`, `vartext.rs`) — characters
   replaced with `?` because WinAnsi could not encode them. Silent character
   loss is the worst kind.
4. **`need_appearances_cleared`** (`edit.rs`) — pdfcer cleared the
   producer's "appearances are stale" flag on output.

**On rich text.** `fill_text_field` **refuses** a rich-text field outright
rather than writing half the `/DS` + `/RV` pair (`forms.rs`). The
ways through are `fill_rich_text_field` (writes `/RV` and its plain `/V`;
show its `notes`) and `fill_text_field_downgrading_rich_text`, which the shell
must present *as a downgrade*: it clears `/Ff` bit 26, **deletes** `/RV`
(not empties it — §12.7.3.4 gives an empty one no meaning), and regenerates a
plain appearance (`edit.rs`). Formatting is lost. Also:
`import_form_data` **skips and counts** rich-text targets rather than failing
the import (`edit.rs`), so `ImportOutcome::skipped` must be shown
— an import that reports "done" while silently dropping entries is the sneaky
case. And rendering rich text at all *"is policy, not conformance"*
(`richtext.rs`): pdfcer's choice, disclosed as pdfcer's choice.

**On the script census / recompute** — the whole feature is a disclosure
feature:

5. **pdfcer never runs the script.** Every branch of `Disclosure::message()`
   says so, repetitively and on purpose (`form_script/disclose.rs`) —
   it is *"the single fact most likely to be assumed away by a reader who has
   used Acrobat, and the one whose absence would turn a careful disclosure
   into a false claim of authority."* Do not deduplicate that sentence out of
   the UI.
6. **The calculation order may be pdfcer's guess.** `RecomputePlan::order_source`
   with `is_pdfcer_choice()` (`recompute.rs`) plus
   `unlisted_calculations`. The existing GUI renders it in the warning colour
   (`pdfce@cce414e:crates/pdfce-gui/src/main.rs:7952-7957`).
7. **Blank and non-numeric operands were counted as ZERO**, not skipped —
   `RecomputePlan::coerced_operands()` (`recompute.rs`). `calc.rs`
   calls this *"the single most important behaviour in this module, because the
   intuitive reimplementation ('skip what isn't a number') is wrong."*
8. **List the skipped fields BEFORE the proposed changes.** The existing GUI
   does (`pdfce@cce414e:crates/pdfce-gui/src/main.rs:7957-7968`) and it is the right order:
   what pdfcer declined to compute matters more than what it did.
9. **Never auto-run recompute on open** (`pdfce@cce414e:crates/pdfce-gui/src/main.rs:7930-7933`).
10. **`Field::has_additional_actions`** (`forms.rs`) — the value shown
    is *as stored*, possibly stale, because pdfcer does not recompute `/CO`
    automatically. Badge the field.

**On CSV export.** `CsvExport::neutralised`, `.neutralised_fields` and
`.message()` (`formcsv.rs`). Values a spreadsheet would
evaluate as formulae get a `'` prefix. The PDF is unchanged; the change is
**visible, not silent**; and it is **reversible on import** (`parse_csv`
strips it). `formcsv.rs` names the hazard, including
`=WEBSERVICE(…)` reaching the network — a capability pdfcer refuses itself.

**On authoring a field** (`FieldAuthorDisclosures`, `edit.rs`):

11. `tagged_document` — the new field is **untagged** in a Tagged PDF.
12. `structure_tab_order` — under `/Tabs /S` the new field has **no tab
    position at all**.
13. `tooltip_declined` — the accessibility name was declined. Note
    `TooltipChoice::Undecided` **refuses** creation
    (`EditError::TooltipDecisionRequired`, `edit.rs`): `Option<String>`
    cannot distinguish *"chose not to"* from *"nobody thought about it"*.
14. `FieldAuthorOutcome::merged` (`edit.rs`) — the create **merged**
    into an existing same-named field, so the new widget **shares a value**
    with one already on the form. That is not what "add a field" sounds like.
15. A choice field created with an empty `/Opt` is **unfillable**; a push
    button with an empty `/MK /CA` is **blank** (`edit.rs`).

**On structural edits:**

16. `WidgetMove::siblings_left_behind` (`edit.rs`) — *"moving one
    and silently leaving two behind is the kind of partial result that reads
    as a bug later."*
17. `FieldRename::descendants_renamed` (`edit.rs`) — descendants'
    FQNs changed **without any of their own objects being written**, so every
    FDF and JavaScript reference naming them now points at nothing
    (`edit.rs`). ⚠️ **Not "submit mapping" any more**: since
    `Pass 184.0` a rename REPAIRS the button actions naming the field, and
    reports how many in `FieldRename::action_targets_retargeted`. A deletion
    does not repair, and reports `action_targets_orphaned` instead.
18. `FieldDeletion::selection_cleared` (`edit.rs`) — *"silently
    leaving the dangling `/V` would be sneaky; silently clearing it would also
    be."*
19. `FieldGroupDeletion::node_names` (`edit.rs`) — the shell must
    invalidate its own per-FQN state (open rename drafts, selections) or a
    stale draft resurfaces pre-filled with an old value.

**On reset:** `ResetPreviewRow::would_remove` (`edit.rs`) —
*"an absent key and an empty string are different bytes, and a shell that
showed both as `""` would be describing the wrong edit."* Rows are returned
for **every** field in scope including ineligible ones and ones already at
their default (`edit.rs`), and the three ineligibility reasons
(`PushButton`, `Signature`, `ReadOnly` — `edit.rs`) stay distinct
because *"a shell that can only say '3 skipped' cannot tell the operator
which of those happened."*

**On flatten:** it is destructive but **revision-recoverable** under the
default incremental save — the pre-flatten values survive in the earlier
revision until a full rewrite (`edit.rs`). That is an R48
destructive-disclosure the caller must surface, and the honest wording is
*"recoverable from the previous revision until you do a full rewrite"*.

**On the document as a whole:** `AcroForm::need_appearances`
(`forms.rs`) — the producer's assertion that appearances are stale,
*"disclosed, never a silent on-load regenerate"*; and
`AcroForm::inline_field_roots` (`forms.rs`) — malformed direct dicts
in `/Fields` that were skipped, meaning `fields.len()` understates the true
count by exactly that many.

### 2.5 Traps

- **`/Ff` bit 26 is overloaded** — rich text on `/Tx`, radios-in-unison on
  `/Btn`. *"A caller holding only the flag word cannot decode it correctly
  even in principle"* (`forms.rs`). Use `Field::is_rich_text()`
 and `radios_in_unison()`; never test the raw bit.
- **Do not derive grouping nodes by splitting an FQN.**
  `Personal.Address.Zip` *looks* like it yields `Personal` and
  `Personal.Address` for free. *"It does not, and the failure is silent"*
  (`forms.rs`). Use `AcroForm::groups` — and note it is
  **deepest-first (post-order)** (`forms.rs`), so a breadcrumb built
  in iteration order renders backwards.
- **`resolve_field_path`** (`forms_author.rs`) is *"the ONLY entry point
  through which an authoring write may learn what a name currently denotes"*
  (R100, `forms_author.rs`). It retains grouping nodes that
  `parse_acroform` discards. Do not resolve names any other way.
- **Same-name create MERGES; same-name rename REFUSES.** Deliberate
  asymmetry (`forms_author.rs`): a create with an existing name
  attaches another widget to one field; a rename names an existing field
  *and* a new name, and silently fusing them *"would destroy an identity they
  never offered up."* Surface `FieldTypeCollision`, `NameIsGroupingNode`,
  `FieldPathCrossesTerminal`, `RenameCollision`, `DottedPartialName`,
  `EmptyNameSegment` (renamed from `PeriodInPartialName`, `Pass 299.0` — the
  old name stated `DottedPartialName`'s rule), `EmptyName`, `PathTooDeep` (`forms_author.rs`) as operator-actionable
  refusals — each names the field and what is in the way.
- ★★ **A dotted path may not nest under an existing TERMINAL field**, and this
  is the refusal to wire if you are wiring only one. `FieldPathCrossesTerminal
  { fqn, terminal }` (`Pass 174.8`) is the **mirror** of `NameIsGroupingNode`
  and the destructive half of the pair: that one is *"you asked for a terminal
  and the name is a group"*, this one is *"you asked for a child and the
  ancestor is a terminal"*. Creating `Text.2` while `Text` is a terminal gives
  `Text` field-kids, which makes it non-terminal (§12.7.3.1) — and Table 220
  gives a non-terminal no type of its own, so `Text`'s `/FT` and `/V` become
  *inheritable defaults for its kids* rather than its own. Until `Pass 174.8`
  that happened **silently**, reporting success.
  ★ **It is a demotion, not a deletion, and an orphaned-widget census will not
  find it.** Measured on a damaged file: object 6 is still the sole `/Fields`
  entry, still in `/Annots`, and still carries `/V (K. Mantle)` — while every
  reader correctly projects one field named `Text.2` and the operator's value
  is reachable by no form verb, no FDF export and no script.
  `fqn` is the name the operator typed (`Text.2`), not the unmatched tail.
  **There is no repair verb and none is planned** — not because there is
  nothing to put back (there is), but because the operator's document would
  already be wrong in a way they cannot see, and refusing the operation is a
  better answer than repairing it afterwards.
  A *deliberate* promotion (`Text` → a group, the original demoted to `Text.0`
  keeping its value) would be a different verb with its own confirmation,
  because it **renames an existing field**, and a field's name is its identity
  to every script, calculation order and FDF mapping that refers to it. It is
  not built.
- **A widget written with a `/T` is not a second view of a field — it is a
  second field underneath it**, silently composing `Ref.Ref`
  (`forms_author.rs`, `FIELD_ONLY_KEYS`).
- **`move_widget` translates only.** `/Rect`'s extent is unchanged, so
  §12.5.5's matrix degenerates to a pure translation and the existing artwork
  is carried at its original size by the algorithm every conforming reader
  already runs (`edit.rs`). **Resize is deliberately not this
  method** — the same algorithm applies a non-uniform stretch, normatively, so
  a resized check box gets a distorted tick (`edit.rs`). Move takes
  the **strict** certification gate (`edit.rs`); fill takes the
  `/P >= 2` gate (`edit.rs`).
- **`FormData` omits any field with no value** (`fdf.rs`), so an
  import **never clears a field the file did not name**. A shell offering
  "import" must not describe it as "replace the form's data".
- **Import is document-gated once, up front** (`edit.rs`) —
  *"discovering that on entry seventeen, after sixteen have already been
  committed, is both late and destructive."*
- **A CSV row missing a column is an error, not a best-effort skip**
  (`formcsv.rs`) — otherwise a spreadsheet that lost its value column
  imports as names with empty values and blanks the whole form. And a value
  that genuinely begins with `=`/`+`/`-`/`@` **cannot survive the round trip**
  (`formcsv.rs`); that trade is deliberate.
- **Format helpers are display-only.** *"Nothing here produces a value a
  caller could store"* (`form_script/format.rs`); storing formatted
  output destroys `/V`. A helper on the wrong trigger deliberately does not
  classify (`form_script/mod.rs`).
- **Percent multiplies by 100** — writing `8.5` into such a field makes it
  read `850%` (`format.rs`). **Ambiguous dates decline rather than
  guess** — `03/04/2026` (`format.rs`, `datetime.rs`).
  **`CommaPolicy::default()` refuses to guess** the decimal separator,
  because pdf.js's first-comma rewrite turns `1,234` into `1.234` — a
  thousand-fold error (`calc.rs`).
- **A script pdfcer could not read is always `Custom`** by construction, never
  optimistically a known built-in (`inventory.rs`); a `/JS` carried as
  a **stream** is still classified, because *"a form whose scripts all live in
  streams would otherwise be reported script-free"* (`inventory.rs`).
- **`Style` fields in `richtext.rs` are `Option`, and `None` means
  *unspecified*, not *default*** (`richtext.rs`). Unknown markup keeps
  its text: *"a missed style is a cosmetic difference the operator can see; a
  dropped run is text that vanishes"* (`richtext.rs`). CSS `justify` is
  **not** an accepted `Align` (`richtext.rs`). `/DA` vs `/DS`
  precedence is **undefined by the standard** (RT-A6), so it is a setting:
  `richtext::RichStylePrecedence` (`RichStyleFirst`, the default, or
  `DefaultAppearanceFirst`; settings key `rich_style_precedence`; CLI
  `--rich-style-precedence`). A run's own style always wins and a `/DA` size
  of 0 counts as unset. Parsing never reads `/DA` (`richtext.rs`). Run fonts
  are matched by family against the AcroForm `/DR` fonts, then the standard
  14, `/DS`, `/DA`; each substitution is reported. `/RV` may be a text stream
  (read via `ObjectGraph::stream_raw`).
  `richtext::{parse_noting, RichText, flat_text, FlatText, MAX_RICH_DEPTH,
  MAX_RICH_BYTES}` and `vartext::{RichSpan, build_rich_text}` are the
  building blocks; `parse_noting` returns the ignored markup with the runs.
  `richtext::to_xhtml(&[Run]) -> String` writes runs back as `/RV`, the
  inverse of `parse` (normal form: `02-editing-and-saving.md`,
  `fill_rich_text_field_runs`).
- **No font substitution in variable text.** `VarTextError::FontUnresolved`
  refuses rather than substituting, *"because a substituted font changes glyph
  advances, so the operator would see different metrics than every other
  reader"* (`vartext.rs`).
- **Creation refusals to surface by name:** comb combined with
  `/MaxLen`/multiline/password/file-select (`edit.rs`); a duplicate
  choice export, because the fill verb resolves to the first match
  (`edit.rs`); `Off` as an on-state (`edit.rs`); an
  editable list box (`ChoiceEditRequiresCombo`, `edit.rs`).
  Setting the `/Opt`-sort flag alone does nothing visible — readers display
  `/Opt` order regardless (`edit.rs`).

---

## 3. Annotations & markup

`core [x] · cli [x] · gui [x]` across the board (`FEATURES.md`), so
this is a *rebuild*, not a gap — but two named limits shape what the shell
can offer, and they are limits of the **model**, not of the old GUI.

**ui_spec to read:** `docs/ui_specs/pass-6.1-markup-tools.md` — the tool-mode
state machine, the gesture shapes, and the placement rules. Pass 8's
redaction spec explicitly reuses its Mark phase.

**The call shape: two feature handles (decision 234, `Pass 805.0`).**
Every annotation verb on `EditSession` lives on a handle:

- `session.annotations()` returns `Annotations<'_>` (`Copy`, shared borrow)
  for the 8 read verbs: `annotation_deletion_preview`,
  `annotation_deletion_refusal`, `annotation_flatten_refusals`,
  `copy_annotations`, `free_text_note_preview`, `marker_color`,
  `markup_snap_geometry`, `stamp_label_parameters`.
- `session.annotations_mut()` returns `AnnotationsMut<'_>` (exclusive
  borrow) for the 43 mutating verbs: authoring (`add_markup*`,
  `add_text_annotation*`, caret, file-attachment, sound, screen, image/SVG/EMF
  stamps), notes/replies/review state, style and opacity, flags/open/layer,
  move/resize/rotate (single, batch and their previews), reorder, group,
  respan, cut, delete and flatten.
- `session.annotations().shapes()` returns `AnnotationShapes<'_>` for the 2
  geometry previews (`reshape_annotation_preview`, `reshape_ink_preview`);
  `session.annotations_mut().shapes()` returns `AnnotationShapesMut<'_>` for
  the 11 vertex and ink-point/stroke verbs (`reshape_annotation`,
  `*_annotation_vertex`, `reshape_ink`, `*_ink_point`, `*_ink_stroke`).

Names, arguments, returns and errors are unchanged. Bind the handle once
when calling several verbs (`let mut annots = session.annotations_mut();`).
Tables below that write `EditSession::<verb>` mean the handle call.

### 3.1 What it can do, and the two limits

Author: **Ink, Square, Circle, Line, Polygon, PolyLine**, the four text
markups (**Highlight, Underline, StrikeOut, Squiggly**), and the text-bearing
**FreeText, Sticky (`/Text`) and Stamp**. Read note text (`/Contents`),
author (`/T`) and modification date (`/M`). Delete, with a preview. Honour
the annotation-flag set and annotation `/OC`.

**Limit 1 — RETIRED 2026-08-28. Geometric markup CAN carry note text, by
two routes.** `MarkupOptions::note` at author time (`Pass 150.0`) and
`EditSession::set_markup_note` / `clear_markup_note` afterwards
(`Pass 154.0`). Both are CLI-wired.

> ### ★★★ What this paragraph used to say, and why it is struck rather than deleted
>
> It read: *"geometric markup cannot carry note text … a Comments panel will
> therefore show 'no note text' on every shape pdfcer itself drew — **expected,
> not missing data**, and the shell must say so in those words."*
>
> ★ Those last words are the problem. This was not merely a stale statement of
> fact — **it was an instruction to a consuming project to tell its operator
> something untrue**, and it kept that instruction for the nine hours between
> `Pass 150.0` shipping and this correction. It also called note authoring
> *"unbuilt in every shell"* on a day it shipped twice.
>
> **And the commit that falsified it edited this very file**, at a hunk whose
> first context line is this paragraph's own closing sentence — correcting
> *Limit 2* while reading past *Limit 1* one paragraph up.
>
> ⇒ **A reported-survivor list is a worklist, not a scope.** Fixing the
> survivors somebody handed you is not the same as sweeping for the claim, and
> the two feel identical while you are doing them.

**Limit 2 — RETIRED 2026-08-28: a placed markup can be moved, resized AND rotated.**

★★ **THIS PARAGRAPH SAID THE OPPOSITE, AND ITS LAST SENTENCE TOLD A SHELL NOT
TO BUILD SOMETHING THAT NOW EXISTS.** It read, in full:

> ~~"There is no `move_annotation` / `resize_annotation` / `set_annot_rect`
> anywhere in `pdfcer-core` (verified absent). Geometry is fixed at gesture
> end; repositioning is *"Discard-and-replace"*. Only deletion is available
> afterwards. **Do not design a shell around dragging a placed markup; the
> verb does not exist.**"~~

Every clause was true when written and the last one is now actively harmful:
it is an instruction, in the document a consuming project builds against, not
to design the feature that shipped as `Pass 149.0`.

⇒ Worth noting *why no gate caught it*: `check-core-api-verbs.py` detects a
verb **missing** from these documents. **A claim of NON-coverage is invisible
to a coverage check** — nothing can tell "there is no such verb" from prose.
That class needs a reader, and it got one.

**What is true now.** `EditSession::move_annotation(annot_id, dx, dy)`
(`Pass 149.0`) translates `/Rect` **and every geometry key** — see
`02-editing-and-saving.md`. CLI: `pdfcer move-annotation`.

**Both are now built.** `resize_annotation` (`Pass 151.0`) and
`rotate_annotation` (`Pass 155.0`), for markup, redaction marks and links
alike, both CLI-wired.

★★ **`Pass 155.1` / `Pass 155.2` (2026-09-07) completed the rotation half**,
after the operator reported the defect himself. `rotate_annotation` is now
**composable** — it was not, and the artwork grew on every turn after the
first — and its outcome names which of three rectangle rules it used
(`RectDerivation`), because only two of the three compose. Alongside it:
`set_annotation_rotation` (absolute, idempotent, for a typed properties
field), `Annotation::appearance_matrix` +
`Annotation::appearance_rotation_degrees()` (the angle was previously
unreadable, so a shell could write a rotation it could not read back), and
`pdfcer_render::annot::appearance_placement` (where the artwork actually
lands, for a selection outline that follows the object instead of an upright
`/Rect` visibly larger than it). CLI: `rotate-annotation --absolute`, plus
`rect_derived=` on the report. `move_dimension` and `move_widget` remain the verbs
for ce dimensions and widgets respectively, and all three transform verbs
refuse both by name.

> ### ★★ This paragraph read *"still unbuilt, and these are real"* until 2026-08-28
>
> It named the reason resize was left out of `Pass 149.0` — §12.5.5 scales the
> existing artwork anisotropically, so a per-subtype decision was owed rather
> than guessed at. That reasoning was **correct and was acted on**:
> `ResizeOptions` is the decision, taken as an operator ruling.
>
> ★ Rotation turned out to be the *easy* one, which is the opposite of what
> this paragraph's ordering implies. §12.5.5 step (a) transforms the appearance
> `BBox` through its **own `/Matrix`**, so a rotation is composed into that
> matrix and **nothing is redrawn** — a foreign producer's artwork rotates
> correctly, and being an isometry it cannot distort a stroke. Resize needed
> an options type and a refusal; rotate needed neither.
>
> Worth keeping because the pairing was intuitive and wrong: *resize* sounds
> tamer than *rotate*, and the spec makes it the other way round.

### 3.2 Entry points

**Read.** `annot::page_annotations(graph, page_id) -> Vec<Annotation>`
(`annot.rs`) and `page_annotations_with(graph, page_id, missing_as)`
(`annot.rs`). Both generic over `ObjectGraph` — pass `&document` **or**
`&session.graph()` (`annot.rs`). `page_id` comes from
`page_tree::Page::id`. `/Annots` is **not inheritable**, so there is no
page-tree walk (`annot.rs`). Bounded by
`MAX_ANNOTS_PER_PAGE = 1_000_000` (`annot.rs`).

`Annotation` (`annot.rs`): `id`, `subtype`, `rect`, `flags: AnnotFlags`,
`appearance: Appearance`, `is_popup`, `contents`, `title`,
`mod_date` (**raw and unparsed**), `oc`, `popup`, `in_reply_to`,
`reply_type`, `border_dash` (the `/BS` dash, part 1), `rich_contents` (`/RC`; resolve with
`rich_text_in`), `default_style` (`/DS`). Methods: `is_widget()`, `is_group_subordinate()`,
`effective_reply_type()`, `subtype_label()`.

`AnnotFlags` (`annot.rs`) — `hidden()`, `no_view()`,
`print()`, `invisible()`, `no_zoom()`, `no_rotate()`
, `locked()`, `suppressed_on_screen()`.

`Appearance` (`annot.rs`) — `Normal { stream_id }` / `None` /
`StateUnresolved`.

Optional content: `optional_content_default_off(graph) -> BTreeSet<ObjId>`
(`annot.rs`), `oc_is_hidden(graph, oc, &off)` (`annot.rs`),
`oc_object_is_hidden(graph, &oc_value, &off)` and `Annotation::oc_hidden(graph, &off)`
(both cover an in-place `/OC`),
`apply_view_usage(graph, &mut off, magnification) -> UsageNotes`,
`apply_print_usage(graph, &mut off) -> UsageNotes` (interactive print only)
(`annot.rs`).

**Pure builders** (no document, no allocation — R47,
`annot_author.rs`):
`build_appearance(&MarkupSpec) -> AuthoredAppearance` `annot_author.rs`;
`build_redact_mark(&RedactSpec) -> AuthoredAppearance`;
`build_text_annotation(&TextAnnotSpec) -> Result<AuthoredTextAnnot, VarTextError>`.
Use these to draw a **live preview** on the canvas without touching the
document — that is what makes rule-4 disclosure cheap here.

**Session verbs** (`&mut EditSession`, one undo entry each):

| call | `edit.rs` |
|---|---|
| `add_markup(page_index, &MarkupSpec) -> Result<ObjId, EditError>` | `9986` |
| `add_text_annotation(page_index, &TextAnnotSpec) -> Result<ObjId, EditError>` | `12034` |
| `delete_annotation(annot_id) -> Result<AnnotationDeletion, EditError>` | `10847` |
| `annotation_deletion_preview(&self, annot_id) -> Result<AnnotationDeletion, EditError>` — **non-mutating** | `11316` |
| `annotation_deletion_refusal(&self) -> Option<EditError>` — pre-flight | `11492` |

`MarkupSpec` (`annot_author.rs`, `#[non_exhaustive]`) — `Square`,
`Circle`, `Line`, `Ink`, `Polygon`, `PolyLine`, `TextMarkup`. `TextAnnotSpec`
(`#[non_exhaustive]`) — `FreeText`, `Sticky`, `Stamp`. Supporting:
`Color`, `Quad` + `Quad::from_rect(rect)`,
`TextMarkupKind`, `LineEnding` (all ten ISO 32000-2 Table 179 styles since
`Pass 781.2.d`; `ALL`, `name`, `from_name`), `StickyIcon`,
`StampName` (14 names). For a page-level file attachment:
`FileAttachmentSpec` (`#[non_exhaustive]`; build with `new`) and
`AttachmentIcon` (`Pass 261.0`). For a caret: `CaretSpec` (`#[non_exhaustive]`;
build with `new`) and `CaretSymbol` (`None`, `Paragraph`; `name`/`from_name`)
(`Pass 261.1`). For a sound: `SoundSpec` (`#[non_exhaustive]`; build with
`new`) and `SoundIcon` (`Speaker`, `Mic`, `Other`), carrying a
`pdfcer_3d_annot::sound::SoundData` from `SoundData::from_wav` (`Pass 261.2`;
`MAX_SOUND_BYTES` = 512 MiB output ceiling; `WavError` names each refusal).
For a media clip: `ScreenSpec` (`#[non_exhaustive]`; build with `new`),
`ScreenTrigger` (`Click`, `PageOpen`) and `MediaTempAccess` (`Never`,
`Access`, `Always`; `as_bytes` gives the `/TF` string) (`Pass 261.3`).

★★ **A stamp's label size is a PROPERTY, and the box follows the text
(`Pass 287.0`).** `TextAnnotSpec::Stamp` gained `style: StampStyle`;
`StampStyle::{points, legacy_derived, with_fit, with_font_size}` construct it
(it is `#[non_exhaustive]`, so a struct literal is not available outside the
crate). `StampFit::{GrowToText, ShrinkToBox, ClipToBox}`;
`DEFAULT_STAMP_FONT_SIZE` = 12 pt. CLI: `--stamp-font-size`, `--stamp-fit
grow|shrink|clip`.

**The operator report:** *"I have to draw the size of the stamp before it gets
applied and if I don't make it long enough to hold all the text it just cuts
off and I have no way to fix it after because if I stretch the box out the text
stretches with it."* Two defects that compound into a trap — the label was
clipped to the `/BBox` (§12.7.3.3, right for a form field whose box is a
*field boundary*, wrong for a stamp whose box is a *drawing gesture*), and the
repair scaled the text because the size was `(rect_height * 0.42)`, derived
from the box and stored nowhere.

| policy | box | text |
|---|---|---|
| `GrowToText` (**default**) | **widened to fit**, never shrunk | kept |
| `ShrinkToBox` | kept | shrunk by the overflow ratio, floored at 4 pt |
| `ClipToBox` | kept | kept, label clipped — the reported behaviour, kept reachable by name |

★★ **What the fit DID is reported — `Pass 291.0`, and this is what makes two
of those three policies offerable.** `AuthoredTextAnnot::stamp_label_fit:
Option<StampLabelFit>` (`None` on every non-stamp), and the session route
`EditSession::add_text_annotation_reporting(page_index, spec, options) ->
Result<TextAnnotOutcome, EditError>` — identical work, guards and single undo
entry as `add_text_annotation_with`, returning the disclosures instead of only
an `ObjId`.

| `StampLabelFit` variant | carries | owes a disclosure? |
|---|---|---|
| `AsRequested { size }` | the size drawn | **no** — the label fit at the size asked for; saying so would report the operator's own instruction back at them |
| `BoxGrown { size, width }` | the width grown to | yes (though the canvas shows it too) |
| `LabelShrunk { size, requested }` | drawn **and** asked-for size | **yes** |
| `LabelClipped { size, hidden_chars, overflow }` | characters not fully on the page, and by how many points | **yes** |

Helpers: `is_inference()` (`false` for `AsRequested` only — gate the whole
sentence on it), `size()`, `token()`.

⚠ **`applied_autosize` is `None` on every stamp and always will be.** It is
the *variable-text* auto-size, which never engages here: a stamp's fitted size
is written to `/DA` as an **explicit** size, so the generator sees a stated
size and reports no auto-size of its own. The number was computed, used,
written to the file and then dropped on the way back to the caller — which is
why the consuming shell could offer only `GrowToText` (visible on the canvas
as itself) and had to decline the two policies that decide something.

The CLI prints all three inference cases on **stderr** (rule 11 — the
invocation is the commit, so the only moment to say it is on the way past) and
prints nothing for `AsRequested`.

★★ **A PLACED stamp's label size can now be read AND written — `Pass 292.0`.**
`Pass 287.0` gave the operator the size when placing a stamp and nothing
afterwards: a stamp already on the page had a size no caller could see and no
verb could change. Both halves ship together, because either alone is a surface
nobody can build (a read with no write is a number that cannot be acted on; a
write with no read is a control that opens on a guess).

| half | API |
|---|---|
| **read** | `annot::stamp_label_parameters_in(&graph, StreamSource, &Dict) -> Option<StampLabelParameters>` — read-only, no session needed; `EditSession::stamp_label_parameters(annot_id) -> Result<Option<_>, EditError>` delegates to it |
| **write** | `TextAnnotStyle::font_size: Option<f64>` (+ `stamp_fit: Option<StampFit>`) through `set_text_annot_style`; also a `/FreeText`'s `/DA` size (`Pass 538.0`) |
| **CLI** | `list-annotations` appends `stamp_label=`, `stamp_size=`, `stamp_size_from=`; `set-text-annot-style --font-size POINTS [--stamp-fit grow\|shrink\|clip]` |

`StampLabelParameters { label, size, size_source }`. **The provenance is the
part not to skip** — `StampSizeSource` has three values and an `Option<f64>`
cannot express the last two:

| `size_source` | meaning | what a panel owes |
|---|---|---|
| `DeclaredInDa` | the author stated it in `/DA` | nothing; it is their number |
| `RecoveredFromAppearance` | there is no `/DA`; the size was read off the baked `Tf` | nothing — every pre-`Pass 287.0` stamp and every other producer's is here |
| `DaUnreadable` | ⚠ a `/DA` IS present and yields no size; the number came from the picture | say so: the file contradicts itself, and writing a new size overwrites a string pdfcer could not parse |

`None` (rather than an error) means *not a stamp pdfcer can describe* —
Acrobat's custom stamps are artwork, not a laid-out label, and that is the
honest answer to "what size is this stamp's text".

**Where both values actually live.** The label is stored **nowhere** as a key —
`/Contents` is a comment ABOUT the stamp and must never drive its face — and
the size only reached `/DA` in `Pass 287.0`. Both are recovered from the
appearance stream, which is not only a picture but a record of the parameters
that drew it: the size as a `Tf` operand, the label as the string the one `Tj`
shows.

★★★ **A live defect fell out of this, and it is the reason to read this
paragraph.** `set_text_annot_style` re-bakes from a spec read back out of the
file, and `text_spec_from_dict` reports `label: None` for a stamp — which
rebuilds as *the stamp name's default label*. So changing the **colour** of a
stamp reading `APPROVED FOR CONSTRUCTION` produced one reading `DRAFT`.
Measured on a real file. `R245`'s exact shape: `resize_annotation` already
called the recovery, this verb re-bakes the same family and did not.

**A resize re-fits the box.** Writing `/DA` without touching `/Rect` would
re-open the clipped-stamp trap through a route `Pass 287.0` never covered, so
the re-bake runs the same fit policy the authoring path runs —
`TextAnnotStyle::stamp_fit`, defaulting to `GrowToText` — and
`TextAnnotStyleChange` reports `rect_after` and `stamp_label_fit`. The fit
policy is a **caller's choice, never a recovered one**: nothing in a PDF
records the author's fit intent, and guessing from current geometry would
invent a decision nobody made.

**`TextAnnotStyleChange` also grew `font_size_written`**, and its
`appearance_was_foreign` now covers a `/Stamp` whose label pdfcer could not
read back — the verb cannot decline (R43 makes the change invisible unless
`/AP` moves), so it proceeds and says it replaced artwork.

★★ **Storage: `/DA` on the `/Stamp`, and there was nothing to copy.**
§12.5.6.12's `/Stamp` table defines exactly **one** subtype key, `/Name` — no
`/DA`, no font entry (sourced: `Acrobat_Features/markup__stamp_text_size_and_
resize_behavior.md`). Acrobat has no answer either and, having no
regeneration-on-resize hook, very likely stretches its own stamp text on resize
exactly as pdfcer did. `/DA` is chosen because it is **the string the standard
already defines for this question** (§12.7.3.3) on `/FreeText` — the annotation
with the identical problem. `/PieceInfo` (§14.5) was considered and **rejected**:
a font size is not private data, and burying a legible answer in an
application-keyed sidecar makes every other tool unable to read what pdfcer
could simply write in the open.

★★★ **A stamp's custom LABEL is stored nowhere either, and that is why resize
called pdfcer's own stamps foreign.** `/Contents` is a comment *about* a stamp,
not its words, so `text_spec_from_dict` returns `label: None` and a rebuild
produces the stamp name's **default** label. The authorship byte-comparison
then compared `DRAFT` against `APPROVED FOR CONSTRUCTION` and concluded a
stranger had drawn it. **The test was correct; the spec it tested against was
lossy.** Both values are now recovered from the appearance itself
(`EditSession::recover_stamp_parameters` — size from `/DA` or the baked `Tf`,
label from the `Tj` operand) and fed back in before the comparison. This is the
same both-ways trick `Pass 276.0` used for `/FreeText`'s `multiline`: an
appearance stream is not only a picture, it is a record of the parameters that
drew it.

★ **`resize_annotation` gained a THIRD authorship arm.** It knew `/FreeText`
(via `text_spec_from_dict`) and markup (via `spec_from_dict`); a `/Stamp` is
text-bearing, so `spec_from_dict` could not describe it and the comparison
never ran — `R245`'s shape on a family of three routes. A pdfcer-drawn stamp
now re-bakes at its authored size in its new box.

⚠️ **Recovery covers stamps authored before this Pass**, which is the point: a
stored property alone would silently change the appearance of every stamp
already in a document the first time it was touched.

⚠️ **`fit` is deliberately NOT recovered.** Nothing in the file records an
intent, and inferring one from the current geometry would invent a decision the
author never made. A re-bake uses the caller's policy with the author's *size*.

`AnnotationDeletion` (`edit.rs`) reports `subtype`, `route`
(`AnnotationDeletionRoute::{General, RedactionMark, Dimension}`,
`edit.rs`), `popup_removed`, `parent_popup_cleared`,
`replies_orphaned`, `group_members_promoted`, `appearance_streams_removed`.

**Shared guards** on all three authoring verbs (`edit.rs`
): `DocumentEncrypted` → certification →
hidden-object refusal → `EmptyGeometry`; plus `PageOutOfRange`, `PageTree`,
`ObjectNumbersExhausted`, `AnnotsNotAnArray`, `NotADictionary`, and
`VariableText` for the text ones. The **certification gate** (`edit.rs`)
refuses at `/P` 1 and 2 and **permits at `/P` 3** (§12.8.2.2 Table 254); `/P`
**defaults to 2 when absent**, so an absent `/P` is a refusal.

### 3.3 Minimal worked sequence

From the round-trip tests at the end of `crates/pdfcer-core/src/edit.rs`.

```rust
use pdfcer_forms::annot_author::{Color, MarkupSpec, build_appearance};
use pdfcer_core::{edit::EditSession};
use pdfcer_annot::annot;
use pdfcer_model::object::Rect;

fn draw_a_square(session: &mut EditSession) -> Result<(), Box<dyn std::error::Error>> {
    let spec = MarkupSpec::Square {
        rect: Rect { llx: 20.0, lly: 20.0, urx: 120.0, ury: 70.0 },
        border: Some(Color::Rgb(1.0, 0.0, 0.0)),
        interior: None,
        border_width: 2.0,
    };

    // PREVIEW on the canvas, document untouched — pure, no allocation.
    let preview = build_appearance(&spec);
    let _ = (&preview.ap_content, preview.rect);

    // Pre-flight so the control is greyed rather than failing after the click.
    if let Some(why) = session.annotation_deletion_refusal() { /* related gate */ let _ = why; }

    // COMMIT. One undo entry; a full /AP is baked (R44); /P back-references the page.
    let _annot_id = session.add_markup(0, &spec)?;
    Ok(())
}

// Enumerate for a Comments panel — over the LIVE overlay, not the base revision.
fn comments(session: &EditSession, page_id: pdfcer_model::object::ObjId) {
    for a in annot::page_annotations(&session.graph(), page_id) {
        let _ = (a.subtype_label(), a.contents.as_deref(), a.title.as_deref(),
                 a.mod_date.as_deref(), a.flags.suppressed_on_screen());
    }
}
```

### 3.4 ★ What the UI must disclose

1. **"Delete is not redaction."** `delete_annotation` *"does not remove
   content from the file … **Deleting a comment is not redacting it**, and a
   caller whose operator might believe otherwise must say so"*
   (`edit.rs`). This is mandatory copy, not a nicety — the
   existing shell carries it at `ui_text.rs`,
. Undo labels must distinguish the two as well
   (`ui_text.rs`: *"remove a redaction mark"*, deliberately never
   *"undo redaction"*).
2. **Shapes pdfcer drew carry no note text — say it is expected.** See limit 1.
   A bare "No note text" column reads as data loss.
3. **The collateral of a deletion, before it happens.**
   `annotation_deletion_preview` (`edit.rs`) returns the same
   `AnnotationDeletion` struct the real call does: how many replies get
   **orphaned**, whether the popup goes, how many group members get
   **promoted**. Show it before the delete. ⚠️ But see the preview's own
   limits in §3.5 — it is not a perfect oracle.
4. **`Appearance::StateUnresolved`** (`annot.rs`) — pdfcer *"displays
   nothing and does not guess a first / `On` / `Off` key."* A blank annotation
   with no explanation looks like a rendering bug; say the appearance state
   could not be resolved. The governing setting is
   `MissingAppearanceState`, default `PaintNothing`, and it is explicitly
   **evidence tier (d), a reasoned guess** (`annot.rs`) — i.e. an
   inference, i.e. rule 4 applies.
5. **Suppressed annotations.** `AnnotFlags::suppressed_on_screen()`
   (`annot.rs`) — an annotation the file says not to show. A Comments
   panel that silently omits it is hiding document content; list it and mark
   it hidden.

### 3.5 Traps

- **★ `apply_view_usage` must never be reachable from a print or export
  path** (`annot.rs`) — §8.11.4.5 is a `shall not`.
  `optional_content_default_off` *"is the complete and correct answer for
  printing and for aggregation, and calling this on the way to a printed page
  would violate the standard"* (`annot.rs`). They are two functions
  *"so that the print path cannot acquire this one by accident."*
- **`/Contents` is dual-purpose** — *"a UI labelling this 'comment' is right
  for markup and wrong for a Link"* (`annot.rs`). And the §12.5.6.2
  group-attribute inheritance rule is **deliberately not applied**; `contents`
  is the raw dictionary value (`annot.rs`).
- **`title` is `/T` from Table 170, not 164.** `None` on a Link means *"this
  subtype has no such concept"*, not *"anonymous"* (`annot.rs`).
  `mod_date` is stored **raw** because §12.5.2 requires accepting a string in
  any format (`annot.rs`) — do not assume it parses.
- **`reply_type: None` is NOT `ReplyType::Reply`.** Use
  `effective_reply_type()` (`annot.rs`).
- **The deletion preview is not a perfect oracle** (`edit.rs`):
  `appearance_streams_removed` is reported as **0, not computed**; a
  *delegated* target comes back with zeroed counts; and **the preview does not
  run the destination verb's certification gate**, so *"a preview can say
  'this would work' where the real call refuses."* Handle the refusal at the
  real call anyway.
- **`delete_annotation` does not chase `/S /Hide` actions and does not
  update `/StructParent` / `/OBJR`** (`edit.rs`). Named gaps, not
  bugs.
- **Widget annotations are not canvas-selectable** and cannot become so until
  that work lands (`pdfce@cce414e:crates/pdfce-gui/src/main.rs:801`).

---

### 3.5.1 Live preview of a text box (request G282)

A `/FreeText` can be painted and measured before it is committed, through the
baker and the interpreter the commit uses, so the preview's pixels are the
saved page's.

```rust
use pdfcer_forms::annot_author::{free_text_preview, FreeTextPreview};
use pdfcer_render::edit_preview::paint_text_annotation_preview;

// A box not in the document yet.
let preview: FreeTextPreview = free_text_preview(&spec)?.expect("a FreeText spec");
// A placed box being retyped; None = the commit would not repaint it.
let preview = session.free_text_note_preview(annot_id, new_text)?;

let (w, h, page_to_device) = pdfcer_render::page_device_geometry(&page, scale);
let diag = paint_text_annotation_preview(
    &session.view(), &preview.authored, &options, page_to_device, &mut pixmap);
```

| Item | Contract |
|---|---|
| `FreeTextPreview::authored` | the `AuthoredTextAnnot` the commit writes (`rect`, `ap_dict`, `ap_content`, `unencodable_chars`) |
| `FreeTextPreview::layout` | `vartext::TextLayout`: `font_size`, `ascent`, `descent`, `lines` top to bottom |
| `LineLayout` | `start`, `end` (byte offsets into the text), `baseline` (y), `x0`, `x1` (drawn extent), `chars` |
| `CharSpan` | `offset`, `end` (bytes), `x0`, `x1`; a caret before the character sits at `x0`, after it at `x1` |
| `FreeTextPreview::layout_box` | where `layout` sits, in page space: `authored.rect`, or for a callout its `/RD` inner rectangle (the whole rectangle when the insets leave no area). Request G350 |
| Coordinates | `layout`'s own box: origin at the lower-left of `layout_box`, y up, points. Add `layout_box.llx`, `.lly` for page space, then `page_to_device` |
| Characters not drawn | a space swallowed at a wrap, `\n`, `\r`: present in `chars` with `x0 == x1`, so every byte of the text belongs to exactly one line |
| `needed_height()`, `needed_width()` | the `layout_box` size that shows every line / the widest line whole, padding included |
| `clips()` | whether `layout_box` hides any text |
| `rect_grown_downward()` | `authored.rect` with its bottom lowered until `layout_box` is `needed_height()` tall; top, width and a callout's insets kept |
| `paint_text_annotation_preview` | paints `authored` at its rectangle over whatever the pixmap holds; `page_to_device` is the page render's, so rotation and scale are carried. Returns the interpreter's `Diagnostics` |
| `paint_text_annotation_preview64` | the same with `page_to_device: Mat64`, for deep zoom: holds 0.1 px at 20,000 px per point where the `f32` form steps by half a pixel (`01-reading-and-model.md` §2.1a) |

**Overflow is clipped, never grown.** The baker clips to the box and does not
shrink the font. A shell that wants a growing box re-bakes with
`rect_grown_downward()` (or its own rectangle) and commits that rectangle.

**Retyping.** `free_text_note_preview` previews exactly what
`set_markup_note` writes. It returns `None` for a box whose appearance pdfcer
did not draw, because the commit then changes `/Contents` and leaves the page
as it is (`MarkupNoteChange::appearance_rebaked == false`). A box carrying
rich text (`/RC`, `/DS`) is not refused: the commit drops both keys and
reports them in `rich_text_dropped`, and the preview shows the plain result.
The old box is still on the page; hide it (render with the annotation
excluded) and paint the preview in its place.

**What the layout does not have.** Left to right and horizontal only, in one
standard-14 face: no vertical writing, no right-to-left runs, no shaping. A
character outside WinAnsi is drawn as `?`, keeps its byte range and advance,
and is counted in `authored.unencodable_chars`. A single-line box draws
`\n` as nothing rather than breaking.

**★ What the UI must disclose:** `unencodable_chars > 0` and `clips()` are
both things the saved page will show; say so off-canvas (rule 4).

## 3.6 Restyling existing text — **the capability-shaped answer**

**Added 2026-08-27 because it was missing, and its absence cost a consuming
project a filed request.** `EditSession::format_text` shipped 2026-08-20 and
is fully documented in
[`02-editing-and-saving.md`](02-editing-and-saving.md) — under *text editing
mechanics*. A shell asking **"how do I make this selection bold"** did not
find it there, concluded no such verb existed, and filed
`request_restyle_an_existing_text_run.md` with a table whose
"on EXISTING text" column read *"none available"* across the board.

Nothing was wrong in either document. `tools/check-core-api-verbs.py` was
green, because it catches a verb that is **absent** — and this one was
present, correct, and **unfindable by the question a reader actually has**.
That is a distinct failure and this section is the repair for it.

### What works on existing text, today

| the operator's button | field on `FormatRequest` | works? |
|---|---|---|
| **size** | `set_size: Option<f64>` | ✅ always. Changes only the `Tf` operand; the line is relaid out and `advance_delta` is reported |
| **colour** | `set_fill: Option<NewFill>` | ✅ always. **Stores the chosen device space** (`rgb:`→`rg`, `cmyk:`→`k`, `gray:`→`g`) — pdfcer does *not* force-convert to DeviceRGB the way Acrobat does. A run originally painted in a non-device space is disclosed as a narrowing conversion |
| **face** | `set_font: Option<FontSelector>` | ⚠️ **only to a font that is ALREADY a resource on the page** — see below |
| **bold** | `set_style` (`StyleSynthesis`) — automatic ladder, §3.6.0; `set_synthetic` = explicit synthetic override, §3.6.1 | ✅ **on any page**: a real face when one binds (page face or standard-14 sibling, nothing embedded), else a disclosed *synthetic* weight |
| **italic** | `set_style` / `set_synthetic` | ✅ same ladder; the synthetic rung is refused by name where a `Td`/`TD`/`T*` follows the run in the same text object, §3.6.1 |
| character spacing | `set_char_spacing` (`Tc`, §9.3.2) | ✅ |
| word spacing | `set_word_spacing` (`Tw`, §9.3.3) | ✅ simple fonts; **refused by name on a composite run** (`Tw` is spec-void for multi-byte codes, so emitting it would do nothing) |
| horizontal scale | `set_h_scale` (`Tz`, §9.3.4) | ✅ |
| super/subscript | `set_script` | ✅ |
| free-form baseline | `set_rise` (`Ts`, §9.3.7) | ✅ — an exceed over Acrobat, which dropped it |
| rendering mode (visible / invisible) | `set_render_mode: Option<u8>` (`Tr`, §9.3.6), builder `render_mode(m)` | ✅ `0..=7`; `3` keeps an OCR correction invisible over the scan. The ambient mode is restored after the run. Refused: a mode above 7 (`InvalidRenderMode`), or together with *synthetic* bold, which is itself mode 2 (`ConflictingRenderMode`). `FormatReport::render_mode_change` = `(ambient, emitted)` |
| fill opacity | `set_fill_alpha: Option<f64>` (ExtGState `/ca`, §8.4.5 Table 58), builder `fill_alpha(a)` | ✅ `0.0..=1.0`, on the page, session-page and form paths. Binds two new direct `/ExtGState` resources (`pdfcerTA1`, `pdfcerTA2`, …) into the run's own resources (a form's, or the page's own with inherited ones copied in, §7.7.3.4) and selects them with `gs` before and after the run, so the ambient alpha is put back. One undo removes both. Refused: outside `0..=1` or NaN (`BadOpacity`); an ambient alpha set by a `gs` pdfcer cannot read (`OpacityUnrestorable`) — nothing applied. An alpha equal to the ambient writes nothing. A shared `/Resources` dictionary is disclosed. `FormatReport::fill_alpha_change` = `(ambient, emitted)`. CLI: `format-text --set-opacity A` |
| **alignment, leading** | — | ❌ not a run-level property; those live on `reflow_block` |

Targeting is by `find` text or by `pinned_span` — the same
`GlyphProvenance::operator_span` pin `edit_text` takes. **Since `Pass 256.0`
`edit_text`'s `find` also matches ACROSS consecutive show operators** that share
font resource, size, spacing and baseline (a producer that writes one glyph per
`Tj`, or a `TJ` split): the run is edited as one, the followers on the line are
re-spaced, and `EditReport::operators_spanned` says how many operators it took.
`format_text` still targets one operator. **With a pin and no
find, the whole pinned show operator is the target**, spelled
`FormatRequest::whole_operator(page, span)` and
`EditRequest::whole_operator(page, span, replacement)` respectively. Same
`EditTarget` selector, so a shell that has decided which stream a caret is in
does not translate that decision between the two verbs. Form XObject content
is reachable (`Pass 119.2`).

CLI: `pdfcer format-text --set-size / --set-color / --set-font / …`.

**Fit a run to a width** (`G038`): `EditSession::set_text_run_width(page,
object, run, width_pts)` addresses the run by its vector-model indices and sets
`Tz` so the run's advance on the page equals `width_pts`, measured along the
run's own baseline (`Tm` × CTM, so a rotated or scaled run is converted). The
scale is **absolute** — computed from the advance at `Tz 100` — so an existing
`Tz` is replaced, never compounded, and a repeat call is a no-op. It runs as a
whole-operator `format_text` with `FollowerDisposition::Pin`, so a run that
inherits its origin from this one does not move, and the render mode rides the
ambient restore (an OCR word stays `3 Tr`). Returns the ordinary
`FormatReport`; `h_scale_change` carries the scale written. Refusals:
`FormatError::BadTargetWidth(w)` (not finite, or ≤ 0), `WidthFitKerned` (a `TJ`
with kerning), `NoAdvanceWidth { base_font }` (nothing to measure), and
`FormatError::TextRun(VectorEditError)` wrapping `ObjectOutOfRange`,
`TextRunOutOfRange` or the new `TextRunHasNoWidth { index }` (singular text or
page transform). The free preflight `vector::text_run_width_refusal(&TextObject,
run)` answers the structural refusals without a session. CLI: `pdfcer
text-run-width --object N --run N --width PTS`.

**Merge runs** (`G035`): `EditSession::merge_text_runs(page, object, runs,
&MergeOptions)` joins two or more consecutive show operators of one text object
into one. The first run's show is replaced by the joined strings (separator
encoded through the font's inverse encoding) and the others are emptied; the
positioning operators between them stay, so nothing outside the merged runs
moves. `MergeOptions` carries `separator` (`MergeSeparator::None` default,
`Space`, `Text(String)`) and `fit`: `MergeFit::Span` (default) sets `Tz` so the
merged run runs from the first run's origin to the last run's end, mapped into
the first run's text space, kerns included; `MergeFit::Natural` keeps the first
run's `Tz`. Differing `Tz` between runs is allowed (the OCR case); every other
text-state parameter must match. Returns `MergeReport { text, runs_merged,
h_scale_change, disclosures }`. Runs after the merge renumber down by
`runs.len() - 1`. Refusals, all before mutation: `FormatError::TextRun` wrapping
`MergeNeedsTwoRuns { count }`, `MergeRunsNotContiguous { after, next }`,
`MergeWouldMoveNextRun { index }` (a following run that inherits its position),
`ObjectOutOfRange` or `TextRunOutOfRange`; `MergeStateDiffers { run, parameter }`
(font, size, `Tc`, `Tw`, `Ts`, `Tr`, fill colour, stroke colour when stroked, or
marked-content sequence); `MergeLineShowOperator { run }` (`'`/`"`);
`MergeCrossesMarkedContent`; `MergeCompositeFont { base_font }`;
`MergeRunsOutOfOrder` and `MergePositionUnknown` (span fit only — use
`Natural`). The free preflight `vector::text_merge_refusal(&TextObject, runs)`
answers the structural refusals without a session. CLI: `pdfcer text-run-merge
--object N --run A,B[,C] [--separator none|space|TEXT] [--fit span|natural]`.

A decomposer fix rides with it: a `TJ` array is now one run whose box covers
every string in the array (it previously closed the run per string, so a
multi-string `TJ`'s bounds stopped at the first string, and a leading empty
string dropped the run).

**New text** takes a rendering mode too: `AddTextRequest::with_render_mode(m)`
(field `render_mode: u8`, default `0`). Every added run now also resets
`Tc`/`Tw`/`Tz`/`Ts` to their initial values and sets `Tr` explicitly, so a page
whose producer left `3 Tr` in force no longer swallows added text. Mode 3 or 7
adds an `INVISIBLE` disclosure. CLI: `--render-mode` on `format-text` and
`add-text`.

**New text** takes a fill opacity: `AddTextRequest::with_fill_alpha(a)` (field
`fill_alpha: Option<f64>`, default `None` = no graphics state written). It
writes `/pdfcerTAn gs` just inside the run's own `q`, so `Q` confines it, and
merges the `/ExtGState` into the page's own `/Resources`. Outside `0..=1` or
NaN: `AddTextError::InvalidOpacity` (`RefusalKind::Other`). CLI: `add-text
--opacity A`.

### ★ The one remaining limit: a NON-standard face the page does not carry

```
$ pdfcer format-text runs-two-explicit.pdf --find ALPHA --set-font Helvetica-Bold --output bold.pdf
format-text: ... set_font Helvetica-Bold (standard-14 resource /F3 added to the page)
$ pdfcer format-text runs-two-explicit.pdf --find ALPHA --set-font Calibri --output cal.pdf
pdfcer: format-text refused: the target font "Calibri" is not an existing
font resource on this page ...
```

**`set_font` selects an existing resource, or AUTHORS a standard-14 one
(`Pass 162.0`).** The target is located by resource key or by `/BaseFont`
(subset tag stripped per §9.6.4); a standard-14 name the page lacks is bound
as a new `/Font` object and disclosed (the `created_font` path). What is still
refused is a face that is neither on the page nor standard-14 — embedding a
donor program into `format_text` is the open half of `FF-C` (Backlog
`Pass 142.0`); `add_text --embed-font` already does it for new text. Since
`Pass 257.0` the face a swap creates is editable in the same session
(`edit_text`, `preview_*`, `reflow_block` all resolve it through the session
view); before, it resolved only after a save and reopen.

#### ★★★ 3.6.0 Bold and italic are AUTOMATIC — `set_style` (`Pass 179.0`, decision 106)

Ken, 2026-08-30: *"bold font should be automatically used if available, but
otherwise synthetic should be supported, and the user shouldn't have to
intervene."* `FormatRequest::set_style` / `.style(StyleSynthesis::Bold)` /
CLI `--bold`, `--italic` — the caller says WHAT, pdfcer chooses HOW, per axis:

| rung | source | what it costs the file |
|---|---|---|
| 1 | a real face already on the page that claims the style and passes the `set_font` coverage gate (same family first, then any) | a `Tf` swap |
| 2 | the standard-14 sibling of the run's OWN family (`Helvetica`→`Helvetica-Bold`, `Times-Roman`→`Times-BoldItalic`, `Courier`→`Courier-Oblique`; `fontdata::std14_styled`) | one new `/Font` dict, nothing embedded |
| 3 | *(a `--font-dir` donor — `Pass 142.0`, not built)* | — |
| 4 | synthesis (R90: `Tr 2` stroke / `Tm` shear) — `auto`/`warn` apply and disclose; `refuse` → `FormatError::SynthesisRefusedByPosture` naming `--bold-synthetic` as the override | a text-state change |

A full real face beats a half-synthesised one (rung 2 for both axes is
tried before rung 1 for one axis), and a real Bold may bind while Italic is
synthesised in the same operation — an exceed over Acrobat's single combined
toggle. Cross-family standard-14 substitution (`Arial` text → `Helvetica-Bold`)
is NOT taken: `Arial` maps to the Helvetica family only through
`basefont_to_std14`'s alias table, so an `Arial` run does reach rung 2, but a
`Verdana` run does not. `FormatReport::style_ladder` says which rung fired,
what was bound, what was synthesised and which page faces were passed over
(and why); the same sentence is in `disclosures` and on `pdfcer format-text`'s
stdout (`style_ladder: requested=… rung=… bound=… synthesised=…`).

#### 3.6.0a Taking bold or italic OFF (`G086`)

`.style(StyleTarget::new(Some(false), None))` / CLI `--no-bold`, `--no-italic`.
Each axis is on, off or kept.

- **The face is bold or italic by name**: rungs 1–3 look for a face of the
  run's **own** family without that axis. A page face comes first, then the
  standard-14 sibling (`Helvetica-BoldOblique` → `Helvetica-Oblique`), then a
  donor. Taking bold off never changes the typeface family.
- **The axis was synthesised** (a `Tr 2` stroke, or a `Tm` shear that
  `synth::detect` re-reads from the bytes): the stroke goes back to `0 Tr`,
  or the shear is removed from the matrix. The face is kept, and the rung is
  `SynthesisRemoved`.
- **No plain face of the family can show the run**: `NoFaceWithoutStyle`;
  nothing is applied.

**★ What the UI must disclose:** the `style: bold off …` sentence. It names
the face bound, or says the synthetic stroke or shear was removed.

#### ★★ 3.6.1 But bold and italic ARE reachable — `set_synthetic` (the explicit override since `Pass 179.0`)

**This paragraph replaces a wrong one. The first draft of §3.6 said bold and
italic were unavailable on existing text, and that claim was sent to a
consuming project before it was checked.** It is corrected here rather than
quietly deleted, because the *shape* of the error is worth more than the fact:
**I measured `set_font`'s refusal, found it real, and inferred a capability
gap from a single verb — without asking whether a second verb reached the
same operator goal.** An absence claim about pdfcer is a claim about *all*
routes, and it was checked against one.

`FormatRequest::set_synthetic` shipped in **`Pass 19.2`** (`ebe35d8`,
2026-08-03, decision 019 §3.6, `R90`). CLI: `--bold-synthetic`,
`--italic-synthetic`.

Measured on §3.6's own worked example — the *same* Helvetica-only page whose
`--set-font Helvetica-Bold` refusal is quoted above:

```
$ pdfcer format-text runs-two-explicit.pdf --find ALPHA       --bold-synthetic --output bold.pdf
    - synthetic bold: the run is painted in text rendering mode 2 (fill,
      THEN stroke — §9.3.6 Table 106) with a stroke width of 0.22 …
```

**★★ `gate_synthesis` ANSWERS whether a real face is available; what happens
next is the POSTURE's** (`Pass 179.2`, decision 106). *Available* still means
`set_font` would ACTUALLY ACCEPT it for this run, and the survey is unchanged.

| `style_policy` | a real face IS available | none is |
|---|---|---|
| `auto` *(default)* | synthesis is **applied**, and the face is named in `FormatReport::real_face_passed_over` | synthesis applies |
| `warn` | the same, and the shell should surface it prominently | synthesis applies |
| `refuse` | **refused**, quoting the exact selector to retry with — pdfcer's behaviour before this was a choice | synthesis applies |

This paragraph previously said, flatly, that synthesis *"is refused"*. That was
true of every build up to `0.16.0` and is now true only of `refuse`.

⚠️ **A shell must read the posture to know what pressing the button does.**
`StyleOutcome::RealFaceResolves` answers *"is a real face available"* — which
is stable — and NOT *"will this be refused"*, which is not.

> #### ★★ CORRECTION, 2026-08-27 — this paragraph carried a false universal
>
> It used to end: ~~"So between the two verbs, **every page is covered**: where
> a real Bold exists, `set_font` uses it and synthesis is refused; where none
> exists, synthesis applies and `set_font` refuses."~~ **That was not true**,
> and it was sent to `pdfcer-gui` in that form.
>
> `gate_synthesis` decided *"a real face is available"* from two string tests
> on `/BaseFont` — a family-stem comparison and a search for `bold`/`black`/
> `heavy`/`semib` — and asked nothing about whether that face could show the
> run's characters. On pdfcer's own fixture
> `fixtures/synthetic/textedit/format_family.pdf` it named `/F3`
> (`Times-Bold`), whose `/Encoding /Differences` reassigns the code for `o`;
> `--set-font Times-Bold` then refused for coverage, and `/F2` — a bold face on
> the same page that **does** cover the run — was named by neither refusal.
> **Both verbs refused. Bold was unreachable on that page** for anyone who did
> not already know to try a resource pdfcer never mentioned.
>
> Fixed in `Pass 144.0`: the gate now asks `set_font`'s own acceptance test
> (`R221` — ask the accepting code, never restate its conditions), and offers a
> usable face from another family when none of the run's own family can show
> the run, saying so in the message. **`R90` is not weakened**: synthesis is
> still a fallback for when no real face *resolves*; "resolves" simply now
> means what a caller assumed it meant.
>
> Note the shape rather than only the fix. *"Every page is covered"* is a
> claim quantified over all cases and verified on the cases that came to mind —
> the same failure as *"no such verb exists"*, wearing the opposite sign
> (`R220` clause (d)).
>
> **The guidance below — *"do not grey out a bold button"* — was and remains
> TRUE**, and was deliberately not touched by this correction.

~~`R90` is why it is never silent: synthesis is applied **only when asked for
explicitly**, never as a preference…~~ — **struck, and false twice over since
decision 106.** Under `auto` synthesis IS applied as a preference (a persisted
one, `style_policy`), and *"never silent"* is the exact claim `Pass 179.2`
deleted from the disclosure string itself because the ruling falsified it.

What survives, and it is the half that matters: **synthesis is still never an
alternative to a real face** — the ladder always prefers a genuine one, in
every posture, and the report still says in the operator's words *"a FALLBACK,
not an alternative to a real face […] the letterforms are the regular face's,
thickened."* `R90`'s guarantee is now **reachable rather than mandatory**: set
`style_policy = refuse` and you have `R90`'s original gate back, unchanged.

**Nothing is undisclosed.** Removing the gate did not remove the disclosure —
`auto` reports the passed-over face on stdout, `warn` on stderr.

**The one real refusal, and it is narrow.** Synthetic *italic* premultiplies
a shear into the run's text matrix, which is **not** text state and so is not
covered by the restore ladder. It brackets the run with two absolute `Tm`
operators — and a `Tm` sets the text **line** matrix too (§9.4.2 Table 108),
so a following `Td`/`TD`/`T*` would derive its line from pdfcer's matrix
instead of the producer's origin and land shifted by this run's advance.
Refused by name rather than mis-positioned. Bold has no equivalent limit: it
is `Tr` + `w` + a stroking colour, all restored by value.

⇒ **What FF-C actually blocks is a *real* bold or italic FACE — a
typographic-quality gap, not a capability gap.** For a UI: **do not grey out
a bold button.** Offer it, and surface the synthesis disclosure when it fires.

#### ★★ Deciding where the Bold button routes, and the one way to ask wrong (`Pass 148.0`)

Two queries answer *"real face or synthesis?"* before the click, and **both
refuse an empty `find` that carries no pin**:

- `EditSession::preview_style_resolution(page, find, pinned_span, want)` —
  what `set_synthetic` **would do**: `RealFaceResolves { real_font, resource,
  selector }` ⇒ route to `set_font(selector)`; `WouldSynthesize` ⇒ route to
  `set_synthetic`.
- `EditSession::preview_font_resources(page, find, pinned_span)` —
  `real_bold()` / `real_italic()`, the same decision from the font side.

★ **An empty `find` is not a wildcard.** With a `pinned_span` it means *the
whole pinned operator*; without one it is **refused**. That refusal is a
`Pass 148.0` behaviour change and it replaced something worse: the query used
to answer about the page's **first** show operator, and on
`fixtures/synthetic/textedit/format_family.pdf` it named `Times-Bold` — the
one face there that cannot show the run. A Bold button routed from that answer
called `set_font("Times-Bold")` and got a refusal, so there was **no bold by
either route**. That is the `§3.6` defect corrected above, reached through a
different door.

⇒ The guidance is unchanged and now has an instrument behind it: **offer the
button, ask one of these two which way it goes, and never pass an empty
`find` without a pin.**

#### The `set_font` limit, stated for what it is

For a UI this is worse than a run-level limit would be: the predicate is a
property of the **page**, not of the selection, so the same button on
identical-looking text behaves differently in two files. It is a **named
refusal** (`FormatError::TargetFontMissing`), never a silent no-op, so a
shell can drive its control from the error — but driving a control from an
error means offering it, having it pressed, and then apologising.

**`Pass 142.1` shipped the pre-flight that removes that.**
`EditSession::preview_font_resources(page_index, find, pinned_span)` answers,
for one located run, which of the page's `/Font` resources `set_font` would
accept — by calling the accepting code, not by describing it. Per entry it
gives the **selector that reaches that resource** (the resource key, not the
`/BaseFont`, when the page carries two subsets of one face — the common case),
the acceptance verdict with `set_font`'s own refusal message verbatim, and
whether a real Bold or Italic of that family **would be accepted**. See
`02-editing-and-saving.md` §1 for the full contract. `pdfcer font-preflight`
is the same answer from a shell.

### What is refused, and it is never a silent substitution

- **coverage failure** — a target face that cannot show every character in
  the run. Never `.notdef`;
- **an outlined/vector run** — there is no font to swap;
- **an embedded-subset target** not already carrying the resulting code
  (also FF-C).

### ★ What the UI must disclose

- a **narrowing colour conversion**, when the run was painted in a non-device
  space;
- the **relayout**: the line was shifted by `advance_delta` and *may* now
  overflow its original right margin. Reflow is the default; pinning the tail
  is the alternative;
- a formatting change inside a **tagged** run preserves its BDC/EMC+MCID
  wrapper and discloses that the structure tree went stale — pdfcer does not
  reproduce Acrobat's tag-corruption defect (`R72`);
- changing a run's width inside a **justified** line invalidates that line's
  slack; pdfcer discloses that and offers re-justification rather than leaving
  it wrong.

### Trap

`writer::content::set_font` is **not** this. Its name makes it look like the
answer and it is a low-level content-stream emitter, not a session verb. The
requesting shell found it, correctly concluded it was not the answer, and
then had nothing else to find.

---

## 4. Redaction

`core [x] · cli [x] · gui [x]` for mark and apply; **`gui [ ]`** for the
unencrypted-wrapper warning (`FEATURES.md`).

**ui_spec to read:** `docs/ui_specs/pass-8-redaction.md` — the
**Mark → Review → Apply** three-phase model. That phase split is the
feature's safety property, not a UI preference.

### 4.1 ★★ The absence proof — run it on the bytes before writing them

**`redact::verify_absence` is in `pdfcer-core` (`Pass 632.0`).** A shell that
calls `apply_redactions` and writes the bytes without it ships an unverified
redaction and cannot know it. Run the proof on the output bytes **before**
they reach the disk; a `Refuse` verdict means nothing is written by default.

| item |
|---|
| `pub fn verify_absence(output: &[u8], redacted: &[String]) -> AbsenceVerification` (`#[must_use]`) |
| `#[non_exhaustive] AbsenceVerification { strings_checked, strings_too_short, residuals: Vec<Residual>, streams_undecoded, output_unparsed, text_unextracted }` |
| `AbsenceVerification::verdict() -> AbsenceVerdict` · `is_clean()` · `drawn_survivors() -> impl Iterator<Item = &str>` |
| `AbsenceVerdict { Verified, Disclose, Refuse }` |
| `Residual { text, site: ResidualSite }` |
| `#[non_exhaustive] ResidualSite { DrawnContent, FontProgram, ImageSamples, ObjectContainer, Attachment, Metadata, OtherStream, ExtractedText, RawBytes }` · `as_str()` (`"drawn-content"`, …) |
| `MIN_VERIFIABLE_LEN: usize = 4` |

All re-exported from `pdfcer_redact`. Pass it
`RedactionReport::redacted_text`.

**What it searches.** Every stream is decoded and searched one at a time, then
the raw bytes. Each hit is attributed to the first-found **drawn** site if
any, else the first opaque one. Drawn content means page `/Contents`, Type 3
`/CharProcs`, `/Subtype /Form` XObjects and `/PatternType 1` tiling patterns —
text the document **paints**.

**Extracted text too (`Pass 635.2`).** Bytes alone miss a word drawn in kerned
pieces (`[(Con) -20 (fidential)] TJ`) or through non-ASCII codes
(`Identity-H`). Each page is also extracted and searched with all whitespace
removed from both sides; a hit there is `ResidualSite::ExtractedText`
(`"extracted-text"`), refused like drawn content and listed by
`drawn_survivors()`. Extraction that cannot walk the page tree or read a page
sets `text_unextracted`, which forfeits *verified* (Disclose).

| outcome | verdict | `pdfcer redact-apply` |
|---|---|---|
| a removed string in **drawn content** or a page's **extracted text** | **Refuse** | no file, exit 9, each survivor named; `--allow-drawn-survivors` writes it anyway |
| a hit anywhere else (font program, image samples, object stream, attachment, metadata, other stream, raw bytes), **or** a stream that would not decode, **or** output that would not reparse, **or** a page text extraction could not read | **Disclose** | file written, exit 10; `--acknowledge-unverified` exits 0 |
| nothing found, every stream decoded, output reparsed | **Verified** | the only case that may say *verified* |

Strings shorter than `MIN_VERIFIABLE_LEN` are **counted, never searched**:
`"3"` occurs on every engineering drawing. An image-codec stream (DCT, JPX,
JBIG2, CCITT) is skipped, not counted as undecoded — its samples are not text.

**Why a drawn survivor is overridable, not absolute.** The usual cause is the
same words drawn **outside** the marked area (a title repeated on every
sheet). An unconditional refusal makes such sets unredactable; the override
lists every survivor so the operator decides with the facts. Default is
refuse.

★★ **`redacted_text` is grouped PER MARK, not per show operator (`Pass 286.0`).**
One entry per `/Redact` annotation, carrying the concatenation of what that mark
removed — `["3.5 TYP"]`, never `["3", ".", "5", " ", "T", "Y", "P"]`. A
producer that draws one glyph per show operator otherwise makes the proof
search for the alphabet.

⚠️ **THREE consumers read this field** — the absence proof, `carrier_info`, and
`residual_sweep` (the latter two through `redaction_evidence`). Joining entries
only ever makes them longer, which is safe for all three. **A change that
SPLIT entries would not be safe**: check any granularity change against the
sweep as well as the proof, or the leak `Pass 284.0` closed reopens.

Hand the proof the bytes of a **full rewrite** of the **session** — never
`session.document()` (the base revision applies zero of this session's marks
and reports success).

### 4.2 Entry points

**Mark (non-destructive, `&mut EditSession`, one undo entry each).**

| call | `edit.rs` | notes |
|---|---|---|
| `add_redaction(page_index, &RedactSpec) -> Result<ObjId, EditError>` | `10480` | hand-drawn / named region |
| `mark_redactions_by_search(query, case_insensitive) -> Result<Vec<ObjId>, EditError>` | `11512` | **literal** — `#`/`?` are ordinary characters |
| `mark_redactions_by_search_with(query, &TextSearchOptions)` | `11556` | adds whole-word |
| `mark_redactions_by_pattern(pattern, case_insensitive)` | `11584` | `#` = ASCII digit, `?` = any char, rest literal — e.g. `###-##-####` |
| `delete_redaction_mark(annot_id) -> Result<(), EditError>` | `10617` | refuses a non-`/Redact` subtype by name |

Empty query or pattern returns `Ok(vec![])`, not an error.
`RedactSpec` is `annot_author.rs`: `quads: Vec<Quad>`,
`fill: Option<Color>`, `overlay_text: Option<String>`, `quadding: Quadding`.
A "whole page" mark is just `Quad::from_rect(page.crop_box)` — **CropBox, not
MediaBox**, deliberately (`pdfce@cce414e:crates/pdfce-gui/src/main.rs:9881-9892`).

**Census (read-only, generic over `ObjectGraph`).**
`redact::redaction_marks(graph) -> Vec<RedactionMark>` (`redact.rs`) and
`count_redaction_marks(graph) -> usize` (`redact.rs`).
`RedactionMark { page_index, annot_id, rect }` (`redact.rs`).
**Pass `&session.graph()`, never `&document`** — see §4.4.

**Apply (destructive).**
`redact::apply_redactions(doc: &Document, options: &SaveOptions) -> Result<(Vec<u8>, RedactionReport), RedactError>`
(`redact.rs`). Takes a **`&Document`, not an `EditSession`**, and returns
**new bytes**; it mutates nothing in place and **forces a full rewrite**
internally (`redact.rs`).

`RedactionReport` (`redact.rs`): `pages_redacted`, `marks_applied`,
`glyphs_removed`, `show_operators_edited`, `content_streams_rewritten`,
`annotations_removed`, `containers_decomposed`, `objects_promoted`,
`info_strings_scrubbed`, **`residual_sweep_entries_scrubbed`,
`residual_content_streams_blanked`,
`residual_sweep_objects_scrubbed`** (`Pass 284.0`), `estimated_width_fonts`, `overlay_text_burned`,
`overlay_ro_not_drawn`, `overlay_transparent`, **`overlay_fill_not_rgb`**
(a grey or CMYK `/IC` from another producer is painted in the space its length
names and disclosed, never left transparent; pdfcer's own marks always write a
three-number `/IC` — Gray exactly, CMYK as `cmyk_to_srgb`),
**`overlay_trimmed_to_page`, `overlay_off_page_skipped`** (`Pass 646.2`: by
default the `/IC` overlay box is cut back to the page `/CropBox`, and a region
wholly outside it draws no box — otherwise redacting off-page content paints
new off-page content that the next `offpage::scan_document` reports.
Content removal is unaffected. `RedactOptions::overlay_off_page` /
`with_overlay_off_page(true)` restores painting where the region lies;
`EditSession::apply_redactions` uses the default, so a shell needs no change),
**`images_cleared`,
`images_removed`, `images_cloned_shared`, `images_overcovered`,
`vector_paths_intersecting`, `marks_retained`** (all `Pass 245.0`),
**`vector_paths_cut`, `vector_paths_dropped`, `vector_clips_kept`**
(`Pass 246.0`), **`shadings_intersecting`** (`Pass 246.1`; since `Pass 415.0`
only the shadings NOT cut — types 1 and 4–7, a singular CTM, an unresolvable
name), **`shadings_cut`** (`Pass 415.0`: axial/radial `sh` wrapped in a
region-excluding `W*` clip; the `shadings` carrier reads `Scrubbed` when every
crossing shading was cut),
**`residual_matches_left`** (`Pass 310.0`), **`content_streams_decoupled`**,
**`unplaced_removed`** (glyphs, images and paths whose position overflowed
`f64` — a composed `cm` too large — are removed on a page with a mark: a
position that cannot be computed cannot be shown to lie outside),
**`soft_masks_redacted`** (`Pass 956.0`: `gs` operations whose soft-mask
group met a region and was cut in a copy, exactly like a form XObject, at the
group's `/Matrix` × the CTM at the `gs`; a group whose every use was copied is
emptied, a shared one keeps its original for the other users; the
`soft_masks` carrier reads `Scrubbed`),
**`soft_masks_unredacted`** (`gs` operations whose soft-mask group meets a
region but could not be read — nested past the depth ceiling, painted inside
itself, undecodable, or a direct `/G`; its content is NOT removed, so the
`soft_masks` carrier reads `DisclosedNotScrubbed` and
`has_disclosed_residuals()` is true),
**`unmeasured_text_removed`** (`Pass 956.0`: text shows whose `/Font`
resource is missing, removed whole on a page with a mark unless the origin is
finite and farther from every region than `L·(1 + (|Tc|+|Tw|)/Tfs) + 1` em,
`L` the string's bytes; not in `glyphs_removed`),
`carriers: Vec<CarrierStatus>`, `redacted_text`, `notes`; plus
`has_disclosed_residuals()` and **`has_unscrubbed_matches()`**.

⚠️ **Those two predicates answer different questions and a shell must not
collapse them.** `has_disclosed_residuals()` means pdfcer **could not** act —
it drives the CLI's non-zero exit and its `--acknowledge-residuals` override.
`has_unscrubbed_matches()` means pdfcer **was told not to** act, by the
residual scope below. Every ordinary redaction of a phrase that also appears
elsewhere would exit non-zero if the second were folded into the first.
`CarrierStatus { carrier, present, action }` (`redact.rs`) with
`CarrierAction::{Absent, Scrubbed, DroppedByRewrite, DisclosedNotScrubbed,
FoundNotScrubbed, CheckedClean}`
(`redact.rs`) and `as_str()` yielding
`"DISCLOSED_NOT_SCRUBBED"`. The fourteen carriers: `info`, `xmp`, **`images`**,
`xfa`, `struct_tree`, `attachments`, `ocg`, `thumbnails`, `object_streams`,
`prior_revisions`, `overlapping_annotations`, **`vector_paths`**,
**`shadings`** (`sh` paints whose clip box meets a region — a shading fills
its whole clip (§8.7.4.5.1) and is not cut this build, so each is a
`DisclosedNotScrubbed` residual; `Pass 246.1`).

**★★ The whole-file residual sweep (`Pass 284.0`) — the fourteenth carrier,
`residual_sweep`.** Every carrier above finds its target by **navigating the
document graph**; `writer::save_full` emits objects by **enumerating the
cross-reference table** (`doc.xref().iter()`). Those are different sets, and
every object in the difference was re-emitted **verbatim** into a redacted
file, never offered to a carrier — while the report said
`info action=scrubbed`. Measured on the operator's own drawing set
(`examples/unreachable_census.rs`, 57 files): **12 files carry objects the
graph never reaches; 7 of those objects could carry drawn text.**

The sweep runs **last** among the scrubbing carriers — deliberately, because
it reads each object's *effective* value (the dirty-set replacement where one
exists), so it must see what the `/Info` and XMP passes already removed.

| shape | action | sourced reason |
|---|---|---|
| any dictionary's string entry | **scrubbed** (entry removed) | §14.3.3: a key outside Table 317 *"shall be a text string"*, so a fixed key list is structurally incomplete |
| a stream declaring `/Type /Metadata` | **scrubbed** (blanked, re-emitted raw) | §14.3.2 NOTE 3: an XMP packet is designed to be found *"by simple scanning rather than requiring the document file to be parsed"* — reachability is irrelevant to its exposure **by design** |
| a **content stream** | under `ResidualScope::WholeDocument` only: **blanked** in the string operands of `Tj`/`TJ`/`'`/`"` (`Pass 285.0`), and matched on **whole redacted runs**, never on tokens. Under any narrower scope: **`FoundNotScrubbed`**, named by object id. | §9.4.3; parsing the buffer is also the discriminator — a font programme or an image does not parse as a content stream |
| anything else carrying evidence | **`DisclosedNotScrubbed`, naming the object** | pdfcer can see the word but cannot prove it is drawn text; blanking on that basis would corrupt content on a coincidence |

New counters: `residual_sweep_entries_scrubbed`, `residual_sweep_objects_scrubbed`,
`residual_content_streams_blanked` (`Pass 285.0`, counted apart because it is the
only member of the sweep that **edits drawing instructions** rather than removing
a metadata string)
— **counted apart from `info_strings_scrubbed` on purpose**, because a single
total would hide that the second number is the one nobody expected to be
non-zero.

★ **It also closes three carriers nobody had filed**, without knowing they
exist — which is the whole argument for sweeping rather than enumerating:
a **thread information dictionary** (a thread's `/I`, whose contents
*"shall conform to the syntax for the document information dictionary"*,
Table 160 — live, reachable, and never examined by `carrier_info`), an XMP
packet attached to a **component** rather than the catalog (§14.3.2 route B),
and one inside a **marked-content property list** (route C).

**★★ How far the sweep may act — `ResidualScope` (`Pass 310.0`).** The rows
above describe what the sweep *can* do; what it *is permitted* to do is a
session setting (`EditSession::set_residual_scope`, part 2 §1.15).

| scope | hidden carriers (`/Info`, XMP, dictionary strings) | drawable content streams |
|---|---|---|
| `MarkedOnly` | reported, unchanged | reported, unchanged |
| **`HiddenCarriers`** (default) | scrubbed | reported, unchanged |
| `WholeDocument` | scrubbed | blanked |

**The default changed at `Pass 310.0` and the reason is a defect report, not a
preference.** Every record of this sweep calls its target an *"abandoned"*
content stream, but the code has **no liveness test** — it cannot distinguish a
superseded stream from the page the operator is looking at, so it blanked live
page `/Contents`, annotation appearances, form XObjects, Type-3 CharProcs and
tiling patterns. The operator saw text vanish from pages he never marked.

The second half of the same defect was the needle: `redaction_evidence`
expands each redacted run into the run **plus every whitespace-delimited token
over four characters**, so redacting `INVOICE 4412` made `INVOICE` an
independent needle. Token matching earns its keep on an invisible carrier,
where an over-scrub costs a keyword nobody reads; on drawable content it is
destruction. The sweep therefore carries **two needle sets** — tokens for
hidden carriers, whole runs for anything drawable.

**Narrowing is not silence.** Every declined match increments
`residual_matches_left`, sets the carrier's action to `FoundNotScrubbed`, and
is named by object id in a report note along with the scope that declined it.
This is project rule 4's disclose-never-block, applied to an omission.

★ **This does not violate `R249`** (a destructive sweep obliged by an
outcome-shaped requirement is scoped by the evidence the requirement names,
never by a computed reachability or liveness walk). No reachability or
liveness is computed anywhere here. The gate is a **static classification of
the carrier's kind** — is this a metadata packet or drawable content? — plus an
**operator setting**, and every match the setting declines is reported. `R249`
forbids pdfcer *deciding on its own* that an object is safe to skip; it does
not forbid the operator saying which kinds to touch.

★★ **Why it sweeps by EVIDENCE and never computes reachability.** §12.5.6.23
is an outcome test on the saved artifact — *"they shall remove all traces of
the specified content"* — scoped by *"all content that can exist in a PDF
document"*. It never mentions the object graph. And reachability is a trap:
object streams are reached by a **type-2 xref entry** (§7.5.7), cross-reference
streams by **byte offset**, and the linearization dictionary is unreferenced by
a `shall` (Annex F.3.3) — while §7.3.10 makes a wrong drop **silent**, because
a reference to a missing object is *"not … an error"*. An over-broad sweep
would yield a valid file with an outline, a structure tree, or every compressed
object quietly gone. `examples/unreachable_census.rs` **made that exact error
twice within an hour of the clause being read**, so the remedy does not depend
on the computation that failed.

⚠️ **Two empty answers are distinguished, and collapsing them was a real
defect.** `redacted_text` empty means *no text was redacted at all* (an
image-only or vector-only redaction) → `CarrierAction::Absent`. Text redacted
but every piece shorter than `MIN_MATCH_LEN` → `DisclosedNotScrubbed`, because
pdfcer cannot sweep safely and says so. The first cut returned the second for
both and turned two passing image-redaction tests red — correctly, because an
image-only redaction leaves no text residual.

★★ **`Pass 285.0` closed the owed half, and the SPAN SCOPING is the whole safety property.** Only the spans of operands belonging to text-showing operators are touched, so a resource name such as `/CONFIDENTIALIm Do` is never rewritten into one that resolves to nothing — which would silently stop an image drawing, destroying content to fix a leak. The edit is length-preserving, so every other span into the buffer stays valid.

⚠️ **What still declines and discloses:** a stream that does not parse as a content stream, and text drawn through a subset font whose operand bytes are glyph codes rather than characters. That is the same floor the rest of the sweep has; closing it means the glyph machinery the *live* content path already uses.

**Images (`Pass 245.0`, `pdfcer-redact/src/image.rs`).** A raster image a region
touches — image XObject or inline, any codec pdfcer decodes (raw, DCT, CCITT,
JBIG2, JPX) — has the covered sample cells **destroyed** (overwritten, then
re-encoded losslessly as `FlateDecode`; its `/SMask` and stencil `/Mask` are
cleared over the same cells because a soft mask's alpha is a shape). A
placement one region contains entirely is **removed** from the page (the
`Do`/`BI…EI` is deleted). An image also painted elsewhere — another page, a
form, an appearance stream, an unmarked placement on the same page — is
**copied-on-write**: the marked placement is rebound to a fresh
`/XObject` name (`/pdfceRd<obj>_<n>`) holding the cleared clone, the
original survives for its other placements, and `images_cloned_shared` plus
a `SHARED` note say so. When every use of the original was marked, the
original object is **tombstoned** in place (a 1×1 paper-sample image under the
same object number, so no resource dictionary dangles). Every placement gets
one note naming its page, position, size and fate.

A **content stream** drawn by more than one page is never rewritten in place:
the redacted page gets a fresh stream (`content_streams_decoupled`, plus a
note), and a page with no mark keeps rendering the original. A shared stream
that every drawing page redacted is emptied, so no unredacted copy survives
the rewrite.

**A mark can be RETAINED.** When an image's samples cannot be decoded (a
codec feature pdfcer lacks, a corrupt codestream, a bit depth Flate cannot
carry), every mark touching that placement is **left in the output as an
unapplied `/Redact` annotation** — nothing removed under it, no box drawn
over it — and counted in `marks_retained`, with a note naming the placement
and the reason; the `images` carrier reads `DisclosedNotScrubbed`, so
`has_disclosed_residuals()` is `true`. **A shell must read `marks_retained`
before presenting the output as redacted**: a non-zero value means the
document still carries marks. Only when *no* mark at all can be applied does
apply refuse, with `ImageUndestroyable`.

**Vector paths are CUT (`Pass 246.0`, `pdfcer-redact/src/vector.rs`).** A painted
path object (`S`/`s`/`f`/`F`/`f*`/`B`/`B*`/`b`/`b*`; never `n`) whose
geometry — not merely its box — meets a region is rewritten in its own
coordinates so nothing it paints lies inside: strokes are cut against the
region expanded by one stroke width (lines by Liang–Barsky, cubics by
subdivision, kept as curves where whole), fills are clipped to the region's
complement as up to four strip objects (Sutherland–Hodgman, winding
preserved for nonzero and even-odd alike), and a path wholly inside is
deleted. `vector_paths_cut` / `vector_paths_dropped` count them. A
clip-marked object (`W`/`W*` before the paint) is emitted as the cut paint
followed by the ORIGINAL geometry as `W n` — §8.5.4 applies the clip after
painting and shrinking it would hide later, unmarked content — counted in
`vector_clips_kept` and noted, because the kept geometry is a shape in the
file even though it paints nothing. `vector_paths_intersecting` is now the
RESIDUAL: a malformed path object with a foreign operator inside it (§8.2
forbids that) cannot be replaced as a unit and is disclosed through the
`vector_paths` carrier as `DisclosedNotScrubbed`; on every well-formed page
it is zero and the carrier reads `Scrubbed`. Measured on the operator's
drawings: a whole-page mark drops 780 and 1,089 path objects respectively,
a corner mark cuts 25, and `pdfcer-render`'s
`redaction_leaves_no_ink.rs` proves by pixels that the region renders white.

`RedactError` (`redact.rs`): `PageTree`, `NothingToApply`,
**`ImageUndestroyable { page, reason }`** (replaces `ImageRegion { page }`,
which is gone as of `Pass 245.0`), `Content { page, source }`, `Encrypted`,
`Write`.

### 4.3 Minimal worked sequence

Mark-then-apply, from `crates/pdfcer-redact/src/lib.rs` and
.

```rust
use pdfcer_core::{edit::EditSession};
use pdfcer_model::document::Document;
use pdfcer_redact as redact;
use pdfcer_model::writer::SaveOptions;

// 1. MARK. Non-destructive. The marks live in the session.
let mut session = EditSession::new(Document::from_bytes(bytes)?);
let ids = session.mark_redactions_by_search("SECRET", false)?;

// 2. REVIEW. Census over the SESSION graph so unsaved marks are counted.
let marks = redact::redaction_marks(&session.graph());
let pending = redact::count_redaction_marks(&session.graph());
let _ = (ids, marks, pending); // ← the operator reviews and may delete_redaction_mark

// 3. APPLY. In the real shell this goes through the verified wrapper of §4.1.
//    The raw core call, for reference:
let (out, report) = redact::apply_redactions(&session.document(), &SaveOptions::identity())?;
//    ⚠ WRONG for a session with unsaved marks — see §4.1. Materialise first.

if report.has_disclosed_residuals() { /* the operator MUST acknowledge */ }
for c in &report.carriers { let _ = (c.carrier, c.present, c.action.as_str()); }
let _ = out;
```

The `pdfcer` consumer path is a clean non-GUI reference:
`cmd_redact_apply` in `crates/pdfcer-cli/src/security.rs` → `apply_redactions`
→ per-carrier report → the acknowledgement gate
 → exit code `exit::REDACTION_RESIDUALS`.

### 4.4 ★ What the UI must disclose

Redaction is the capability where a missed disclosure is not a usability
defect but a **security failure**. The cardinal rule, verbatim
(`redact.rs`):

> **pdfcer must NEVER claim content is redacted when it is not.**
> Under-redaction that is *disclosed* or *refused* is acceptable; silent
> under-redaction is a catastrophic failure.

1. **A mark is a RED OUTLINE, never a solid fill.**
   `annot_author.rs`: *"so a marked-but-unapplied region can never be
   mistaken for a completed redaction (the #1 real-world redaction failure is
   saving a marked doc believing it is done)."* Implemented at
   `annot_author.rs` — stroke RGB(1,0,0), width 1, `Paint::Stroke`.
   `RedactSpec::fill` is the **apply-time** `/IC`, **not** the preview colour
   (`annot_author.rs`). A shell that fills the mark black has built
   the exact trap the feature exists to prevent.
2. **A persistent, unmissable pending-marks warning.** Existing copy,
   `pdfce@cce414e:crates/pdfce-gui/src/ui_text.rs:109-113`:
   *"⚠ {count} UNAPPLIED redaction mark(s) — this document is NOT redacted;
   its marked content is still present until you apply the redactions"*; and
 *"{count} pending redaction mark(s) — the content underneath
   them is STILL IN THIS DOCUMENT."* Also the negative case, said plainly:
   *"No redaction marks in this document. Nothing is marked, and nothing has
   been removed."*
3. **Apply is irreversible and writes a NEW file.** First line of the modal,
   in the warning colour (`ui_text.rs`): *"Applying writes a NEW
   file with the marked content permanently removed. It is a full rewrite,
   not an edit: nothing in that file can bring the removed content back — not
   Undo, not a previous revision, not any recovery tool."*
4. **The three-rule wording contract** (`ui_text.rs`) — binding on
   any shell:
   1. never say *"removed"* unqualified when anything was left; the residual
      goes in the **same sentence**;
   2. never say *"verified"* unless a verification actually ran, and only
      from a clean `AbsenceVerification`;
   3. **never put the word "Undo" anywhere near a post-apply state.**
5. **The scanned-page caveat is mandatory, not decorative**
   (`ui_text.rs`): *"It can only find text pdfcer can
   extract — on a scanned page with no text layer it will find nothing, which
   is not the same as there being nothing sensitive there."* This is the
   single most consequential sentence in the whole redaction UI.
6. **Zero matches is never silent** (`ui_text.rs`), and the search
   result line must say nothing has been removed yet
   (`ui_text.rs`).
7. **Per-carrier residuals, by name.** Heading (`ui_text.rs`):
   *"⚠ pdfcer could NOT remove the following — read this before continuing:"*,
   then one line per `CarrierStatus` with `action.as_str()`. The verification
   limit line too (`ui_text.rs`): strings under
   `MIN_VERIFIABLE_LEN` (4 chars) *"were too short for a whole-file byte
   search to say anything useful, so those were checked against the decoded
   page content only."*
8. **The removal summary is a measurement, not a prediction**
   (`ui_text.rs`) — the apply already ran in memory before the modal
   opened. Word it in the past tense. And `annotations_removed` is a
   **total, not an overlap count** (`ui_text.rs`); an earlier draft
   mis-attributed it, and the correction is recorded as *"overstating
   collateral damage is a smaller sin than understating it, and still a lie."*
9. **Friction on the confirm, deliberately** (`pdfce@cce414e:crates/pdfce-gui/src/main.rs:10146-10180`):
   **no default-button binding (Enter cannot confirm), no keyboard shortcut to
   open or confirm**, the absence is stated on screen, and the confirm button
   is gated one frame behind the acknowledgement checkboxes.
10. **Removing a mark needs no confirmation**, and the asymmetry is the point
    (`edit.rs`): *"It changes nothing about the page's content. A
    mark that was never applied never removed anything … the reason this
    method is safe to offer with no confirmation while `apply_redactions` is
    not."*

### 4.5 Traps

- **Redaction is the one deliberate exception to round-trip / minimal-diff**
  (`redact.rs`, R35, `ARCHITECTURE.md` §5 corollary) — *"correctness IS
  security."* It **forces a full rewrite, never incremental**
  (`redact.rs`), because an incremental save *"structurally
  preserves superseded content … the 'removed' text would sit in the saved
  file one `startxref` hop away, trivially recoverable by any parser that
  walks `/Prev`"* (`pdfce@cce414e:crates/pdfce-gui/src/redact_apply.rs:22-28`).
- **An image intersecting a region is DESTROYED, never clipped — and a mark
  over an undecodable image is RETAINED, not applied.** (`Pass 245.0`;
  before it, `RedactError::ImageRegion` refused the whole apply, and a shell
  written against that variant will not compile.) Read `marks_retained`
  after every apply: an output with retained marks is **not redacted**, and
  `list-redactions` on it says so. `ImageUndestroyable` is raised only when
  nothing at all could be applied. A shared image's original survives for
  its unmarked placements by design — the `SHARED` note is the disclosure,
  not a defect.
- **A cut path is several path objects.** A dashed stroke restarts its dash
  phase at every cut, and a `B` becomes an `f` followed by an `S`. Cosmetic,
  disclosed in the notes, never a leak. A `W`-marked object keeps its
  original geometry as the clip (see §4.2) — say so if the clip's shape
  could itself be sensitive.
- **Destroyed image cells are PAPER, not black.** The colour space's no-ink
  sample (white for grey/RGB, zero ink for CMYK, unpainted for a mask,
  `/Decode`-aware), and a soft mask goes transparent over the same cells —
  so a mark with no `/IC` leaves the image region looking like the page
  behind it, consistent with Table 192. A shell that expected a black block
  will not see one unless the mark carries an `/IC`.
- **`RedactionMark::rect` is display information only.**
  *"This must never be used to decide what gets removed, only to describe a
  mark to a human"* (`redact.rs`) — apply uses `/QuadPoints`.
- **Never cache the mark list.** It is produced fresh on every call —
  *"never a cached list a UI keeps and patches incrementally"*
  (`redact.rs`).
- **Census must read the session graph, not the base document.** The
  `&Document`-only version of `count_redaction_marks` meant *"a `/Redact` mark
  the operator placed during this session was not counted"*
  (`redact.rs`). The same class of error, one layer up, is §4.1's
  base-revision trap.
- **Search-marking reads the session view, not `self.document()`** — the
  pre-fix behaviour placed marks *"on a different page than the one holding
  the matched text — silently, with correct-looking geometry"*
  (`edit.rs`).
- **Find and Redact must use the same options.** `mark_redactions_by_search_with`
  exists because a Find bar with whole-word on and a redact verb without it
  means *"the mark set is a superset of what you were shown"*, and that *"is
  not a cosmetic mismatch"* (`edit.rs`). There is deliberately no
  `_with` variant for the pattern form (`edit.rs`).
- **A redaction mark carries no `/F Print`** — it is *"transient review
  state, not page content — it must not print"* (`edit.rs`).
- **`delete_redaction_mark` is deliberately not a general
  `delete_annotation`** and refuses any non-`/Redact` subtype by name
  (`EditError::NotARedactionMark`, `edit.rs`).
- **Width estimation is cosmetic, never a security regression** — the
  security guarantee is independent of width accuracy
  (`redact.rs`); `estimated_width_fonts` is disclosed as a layout
  caveat, not a redaction caveat.
- **Unencrypted wrapper (§7.6.7) — `gui [ ]` opportunity.** Core and CLI
  detect a wrapper document and warn that *"the visible page is a cover, not
  the document"*; no GUI surfaces it (`FEATURES.md`). A new shell showing
  a wrapper's cover page without that warning is showing the wrong document
  and saying nothing.
  The entry point is `pdfcer_attach::wrapper::detect(graph) -> WrapperInfo`
  (`wrapper.rs`), generic over `ObjectGraph`. `WrapperInfo`
  (`wrapper.rs`) carries `is_wrapper`, `payload_name: Option<String>` and
  `payload_count: usize`. It is *"cheap: one catalog lookup and a walk of a
  normally-empty array. **Safe to call on every document open, which is the
  point — a detector an operator has to remember to run is a detector that
  does not fire on the day it matters**"* (`wrapper.rs`). Call it on
  open, unconditionally, and **name the payload** — *"'this document wraps an
  encrypted payload' is a weaker statement than naming it"* (`wrapper.rs`).
  `payload_count > 1` is reported rather than collapsed and should be shown.

---

## 5. OCR — substrate, writer, and engine

`core [x] · cli [x] · gui [x]` — **OCR works end to end**, and as of
`Pass 129.0` (`181d9bd`, 2026-08-25) that is a measured statement rather than
an architectural one.

**This section has now been rewritten three times and every prior version was
wrong in a different direction**, which is worth knowing if you are holding a
cached copy:

| version | said | why it was wrong |
|---|---|---|
| pre-2026-08-13 | no code writes a text layer; no engine exists | true when written; `Pass 71.0` slices 2 and 3 landed |
| 2026-08-13 → 2026-08-25 | *"the last piece — the model weights — is not in the repository yet"* | the weights landed the same day the operator answered the licence question `YES` |
| — | *(implicitly)* that shipping the weights meant OCR worked | **it did not.** See the banner below |

### ★★★ OCR PRODUCED GARBAGE ON EVERY PAGE UNTIL 2026-08-25

Read this before trusting any OCR number you find in any document, including
your own.

The bundled **detection** model — the network that finds *where* words are —
did not work with `ocrs` 0.12.2. On a clean 150 dpi render of a page of 12 pt
Helvetica it returned sixteen fragments (`"1"`, `"?"`, `"E"`) at the right page
margin plus one "word" whose bounding box was the entire page. Noise, not
degraded output. The **recognition** model was fine throughout; the fault was
isolated by swapping one file at a time, and the working detection build lives
on a different channel from the recognition one. See
`crates/pdfcer-core/assets/models/ocrs/PROVENANCE.md` for the four-row table and
the instruction not to "tidy" the two files back onto one channel.

★ **The consequence for any consumer: every accuracy figure measured before
`181d9bd` is a measurement of noise.** If you derived a DPI curve, a target
pixel count, or a pinned test from OCR output, re-measure. Check which
detection model you have first — 2,510,284 B / `f15cfb56…` works, 2,523,564 B
/ `614aafab…` does not — or you will measure the same thing twice.

**What it does now**, on a synthetic 200 dpi scan with blur, 0.35° skew, sensor
noise and grey paper: **47 of 47 words**, with the invisible layer landing a
median **0.90 pt** from the ink on the clean control (≈ 1/80 inch).
`tools/ocr-accuracy.py` is the scorer; it measures **content and position
separately**, because a mirrored or transposed text layer scores 100 % on
content and is useless.

### 5.1 The four layers, and exactly where the boundary sits today

OCR in `pdfcer-core` is four separable pieces, and knowing which one you are
missing is the difference between a two-hour job and a wrong architecture.

| # | piece | module | state |
|---|---|---|---|
| 1 | **Types + coordinates** — `RecognizedWord`, `OcrPage`, the `OcrEngine` trait, the single y-flip | `ocr` (always compiled) | **done** |
| 2 | **The sandwich writer** — words → an invisible, selectable text layer in a real PDF | `ocr::layer` (always compiled) | **done**, 21 tests |
| 3 | **A recogniser** — pixels → words | `ocr::engine_ocrs`, behind the `ocrs` Cargo feature | **done**, code only |
| 4 | **Model weights** — the ~12 MB of `.rten` files piece 3 loads | not in the repo | **THE GAP** |

**So: everything is wired except the weights.** `OcrsEngine::from_model_dir`
compiles, runs, and returns a named `ModelMissing` error today. Nothing is
stubbed, nothing is faked, and the failure is a clean refusal that tells the
operator which file to put where.

**What this means for you.** You can build the entire OCR panel now — the
command, the progress, the report, the error path — against the real API, and
it will work end to end the moment weights are present. You do **not** need to
design around a placeholder. The one thing you cannot do is ship a build that
recognises text, and that is a licensing/packaging step on the pdfcer side, not
an API gap.

### 5.2 Public surface

**Piece 1 — types and coordinates** (`crates/pdfcer-ocr/src/lib.rs`)

| item | `file:line` |
|---|---|
| `RecognizedWord { text, rect, confidence: Option<f32> }` | `pdfcer-ocr/src/lib.rs` |
| `OcrPage { words, lines, blocks, confidence_available: bool }` — build with `..OcrPage::default()`; `lines`/`blocks` are optional (`Pass 500.6`, G121) | `pdfcer-ocr/src/lib.rs` |
| `OcrLine { words: Vec<usize> }` / `OcrLine::new(words)` — indices into `OcrPage::words`, left to right | `pdfcer-ocr/src/structure.rs` |
| `OcrBlock { kind: OcrBlockKind, lines: Vec<usize>, region: Option<LayoutClass>, cell: Option<CellPosition> }` / `OcrBlock::new(kind, lines)`, `.with_region(class)`, `.with_cell(pos)` — indices into `OcrPage::lines`; **the `blocks` Vec order is the reading order**; `region` is set only by a layout reading (Piece 3f), `cell` only on a `TableCell` | `pdfcer-ocr/src/structure.rs` |
| `CellPosition { row, col, row_span, col_span }` / `CellPosition::new(..)` (spans clamped to ≥ 1), `#[non_exhaustive]` | `pdfcer-ocr/src/structure.rs` |
| `OcrBlockKind` (`Paragraph` default, `Heading`, `ListItem`, `TableCell`, `Caption`, `Other`) | `pdfcer-ocr/src/structure.rs` |
| `OcrStructureSource` (`Reported`, `BlocksInferred`, `Inferred` default) — on `OcrLayerReport::structure` | `pdfcer-ocr/src/structure.rs` |
| `OcrPage::mean_confidence() -> Option<f32>` | `pdfcer-ocr/src/lib.rs` |
| `OcrPage::words_needing_review(threshold) -> Vec<&RecognizedWord>` | `pdfcer-ocr/src/lib.rs` |
| `trait OcrEngine { recognize(w, h, pixels); reports_confidence() }` | `pdfcer-ocr/src/lib.rs` |
| `words_to_page_space(words, img_w, img_h, page_rect)` — the y-flip, **`/Rotate 0` ONLY** | `pdfcer-ocr/src/lib.rs` |
| ★ `words_to_page_space_on(words, img_w, img_h, PagePlacement)` — **use this one** | `pdfcer-ocr/src/lib.rs` |
| `PagePlacement::new(rect, rotate)` / `PagePlacement::upright(rect)` | `pdfcer-ocr/src/lib.rs` |

**Piece 2 — the writer** (`crates/pdfcer-ocr/src/layer.rs`)

| item | `file:line` |
|---|---|
| `add_ocr_layer(&doc, page_index, &OcrPage, &opts) -> Result<OcrLayerOutcome, OcrLayerError>` | `pdfcer-ocr/src/layer.rs` |
| `build_layer_content(&OcrPage, font_name, &opts) -> (Vec<u8>, OcrLayerReport)` — **pure**, no `Document`, no I/O. Writes `q 3 Tr`, then **one `BT … ET` per block**, blocks in reading order, then **one show operator per line** (G201: one `Tf`/`Tz`/`Tm` per line, words joined by the space glyph, `TJ` numbers landing each word's start and end on its box), so the text model reads each recognised line as one run and block layout groups lines into paragraphs; then `Q`. Structure: the engine's when `blocks` and `lines` are both non-empty; blocks inferred over the reported lines when only `lines` is; lines and blocks inferred from the word boxes (`block_layout`, so columns read column by column) when neither is. When inferring, the recogniser's ink-tight boxes are first re-sized to font boxes, one em per row (the page's median row ink height over 0.93, unless a row is outside 0.7-1.2x of it), so a paragraph on ordinary leading is one block, not one per line. Bad or repeated indices are ignored; words no line names are appended as a final `Other` block, so no word is lost | `pdfcer-ocr/src/layer_content.rs` |
| `build_layer_content_on(&OcrPage, font_name, &opts, rotate: u16)` (G197) — the same for a page with `/Rotate` (a multiple of 90, normalised): each word's `Tm` turns to the displayed reading direction (`/Rotate 90` writes `0 1 -1 0 x y`, `180` `-1 0 0 -1`, `270` `0 -1 1 0`), the size is fitted to the box's displayed height and `Tz` to its displayed width, and inferred lines and blocks read in displayed order. `add_ocr_layer` and `EditSession::add_ocr_layer` pass the page's own `/Rotate`; `build_layer_content` is this with `0`. A layer an earlier build wrote sideways is repaired by re-running with `ExistingLayers::Replace` | `pdfcer-ocr/src/layer_content.rs` |
| `OcrLayerOptions::new()` / `.with_font(Std14)` / `.with_engine(name)` / `.with_existing(ExistingLayers)` / `.on_layer(group: ObjId)` (`Pass 500.3`, G122: the text goes in an `/OC` section for a group registered in `/OCProperties /OCGs`, nested inside the OCR marker; the page's `/Properties` gains a binding when it has none; an unregistered object is refused with `NotALayerGroup { id }`; the pure `build_layer_content` ignores it) / `.on_region_layer(RegionGroup, group: ObjId)` (G167: each block whose `region` falls in that group gets its own `/OC` section for `group`, nested inside `on_layer`'s when both are set, so it shows only when both are on (§8.11.3.2); a second call for the same group replaces the first; untagged blocks are written as before) | `pdfcer-ocr/src/layer.rs` |
| `OcrLayerRemoval { optional_content: Option<ObjId>, group_emptied: bool, region_groups: Vec<RegionLayerRemoval> }` — what `EditSession::remove_ocr_layer` returns (not `Copy`). `optional_content` is the `on_layer` group only: its `/OC` section opens before the layer's `q`, region sections after it. `region_groups` (G173): each `on_region_layer` group the removed layer used, stream order, `RegionLayerRemoval { group: ObjId, emptied: bool }`, the whole layer's group excluded. Every "emptied" flag is `!layers::group_in_use(view, group)`: true only when nothing left in the document draws on the group (undecodable content counts as drawing on it) | `pdfcer-ocr/src/layer_removal.rs` |
| `AddTextRequest::into_ocr_layer()` / `.with_ocr_layer(engine)` (`Pass 500.4`, G123) — text added through `EditSession::add_text` joins the page's OCR layer (`/Engine (manual)` by default, invisible); listed, removed and replaced with it. Session-only: the free `add_text` refuses with `AddTextError::OcrLayerNeedsSession` | `text_edit/addtext.rs` |
| `ExistingLayers` (`Replace` default, `Refuse`, `Stack`) — what to do with a layer pdfcer already wrote on the page | `pdfcer-ocr/src/layer.rs` |
| `OcrLayerReport` — see §5.4, every field is a disclosure | `pdfcer-ocr/src/layer.rs` |
| `OcrLayerReport::disclosures() -> Vec<String>` — **ready-to-show lines** | `pdfcer-ocr/src/layer.rs` |
| `OcrLayerError` (`PageIndex`, `Encrypted`, `NothingToWrite`, `Unsupported`, `PageTree`, `ObjectNumbersExhausted`, `Write`, `LayerPresent { page_index, count }`, `LayerNotFound { page_index, content }`, `NotALayerGroup { id }`, …) | `pdfcer-ocr/src/layer.rs` |
| `OcrLayerReport::layers_replaced` — earlier pdfcer layers taken off this page | `pdfcer-ocr/src/layer.rs` |
| `OcrLayerOptions::with_output(OcrOutput)` (G234) — `OcrOutput::SearchableImage` (default: invisible text over the untouched scan) or `OcrOutput::EditableText(EditableTextOptions)`: Acrobat Pro's "Editable Text and Images" (Acrobat RAG `ocr__editable_text_and_images_mode.md`). Each converted word's glyph pixels are painted with the surrounding background (whole connected glyphs, so a clipped one goes too; a suspect's box is never painted) and the word is written visible (`0 Tr`) in Helvetica (substitution disclosed), coloured with the median ink in the image's own device components (`g`/`rg`/`k`, uncalibrated, disclosed), sized and placed from the measured ink (one baseline and size per line, rotate 0) rather than the engine's padded box. Suspects stay in the image under `3 Tr` text. Same `/pdfc_OCR` marker with `/Output /EditableText`. One undo entry; the image is rewritten in place, or copied when other pages also draw it. | `pdfcer-ocr/src/editable.rs` |
| `EditableTextOptions::new()` / `.with_min_confidence_percent(u8)` (default 50) / `.with_unscored_visible(bool)` (default `true`) / `.with_image_codec(EditableImageCodec)` (`MatchSource` default: JPEG stays JPEG, else Flate; or `Flate`) | `pdfcer-ocr/src/editable.rs` |
| `SuspectReason` (`LowConfidence`, `Unscored`, `NoGlyph`, `NotOverImage`, `OverlappingImages`, `ImageUnsupported`, `ImageDrawnTwice`, `NoInk`, `BusyBackground`) and `.describe()` — why a word stayed in the image | `pdfcer-ocr/src/editable.rs` |
| `OcrLayerReport` editable fields: `editable`, `words_visible`, `words_suspect`, `suspects: Vec<(SuspectReason, usize)>`, `words_unscored_visible`, `images_rewritten: Vec<ImageRewrite { image, source, cloned, filter_before, filter_after, bytes_before, bytes_after, words_erased }>`; all in `disclosures()` | `pdfcer-ocr/src/layer_report.rs` |
| `OcrLayerError::EditableLayerPresent { page_index }` — a re-run (any `ExistingLayers`) or `remove_ocr_layer` on a page with editable OCR text is refused, its words are no longer in the scan; `ImageEncodeFailed` — nothing written | `pdfcer-ocr/src/layer_error.rs` |
| `OcrLayerOutcome { bytes, report }` | `pdfcer-ocr/src/layer.rs` |
| `HELVETICA_ASCENT_FRAC` 0.718 · `HELVETICA_DESCENT_FRAC` 0.207 · `MIN_TZ` 1.0 · `MAX_TZ` 10 000.0 | `pdfcer-ocr/src/layer.rs` |

**Piece 2b — finding layers** (`crates/pdfcer-ocr/src/marker.rs`, `Pass 318.0`)

| item | `file:line` |
|---|---|
| `LAYER_TAG` `b"pdfc_OCR"` · `LAYER_PRODUCER` `b"pdfcer"` · `LAYER_VERSION` 1 | `pdfcer-ocr/src/marker.rs` |
| `find_ocr_layers(&DocumentView) -> Result<Vec<OcrLayerRef>, PageTreeError>` | `pdfcer-ocr/src/marker.rs` |
| `OcrLayerRef::editable` — the layer is editable-text output (G234) | `pdfcer-ocr/src/marker.rs` |
| `page_ocr_layers(&DocumentView, &Page, page_index) -> Vec<OcrLayerRef>` | `pdfcer-ocr/src/marker.rs` |
| `OcrLayerRef { page_index, content: ObjId, engine, version, font_names, optional_content: Option<ObjId> }` — `optional_content` is the group the layer's text is on (`Pass 500.3`) | `pdfcer-ocr/src/marker.rs` |

The tag uses the ISO 32000-1 Annex E second-class name form; the `pdfc`
prefix is not registered (open operator question `(ce)`). CLI: `pdfcer ocr
--existing replace|refuse|stack`.

**Piece 3 — the engine** (`crates/pdfcer-ocr/src/engine_ocrs.rs`, feature `ocrs`, **on by default**)

| item |
|---|
| `OcrsEngine::from_model_dir(&Path)` |
| `OcrsEngine::from_model_files(&Path, &Path)` |
| `MODEL_DIR` `"ocrs"` · `DETECTION_MODEL` · `RECOGNITION_MODEL` |
| `OcrsEngineError` (`ModelMissing`, `ModelLoad`, `ImageSize`, `Image`, `Recognition`) |

**Piece 3b — the second engine, OCRcer** (`crates/pdfcer-ocr/src/engine_ocrcer.rs`, feature `ocrcer`, **on by default**; the CLI's default engine is `paddle`, the only model the portable folder bundles)

Same `OcrEngine` trait, so pieces 1, 2 and 4 are shared. Differences a caller
sees: it **reports per-word confidence** (`reports_confidence() == true`), and
its model is one file handed in as bytes — the caller reads it, the engine does
no I/O. The file is OCRcer's own adapter, vendored from the newest local
OCRcer by `tools/sync-ocrcer.py`; do not edit it here.

| item |
|---|
| `OcrcerEngine::from_bytes(&[u8]) -> Result<Self, ocrcer_core::Error>` — a malformed or non-`.ocrw` file is an `Err` |
| `MODEL_DIR` `"ocrcer"` · `MODEL_FILE` `"ocrcer.ocrw"` — resolve the folder with piece 4, then read `MODEL_FILE` inside it |

**Piece 3d — PaddleOCR (PP-OCR)** (`crates/pdfcer-ocr/src/engine_paddle.rs`, feature `paddle`, **on by default**)

Runs PP-OCR ONNX exports through `rten` (the runtime `ocrs` uses;
wasm32-clean). The portable package ships PP-OCRv4 (Chinese and English,
Apache-2.0) as `models/paddle/{det.onnx, rec.onnx}`; the repository copy is
`crates/pdfcer-core/assets/models/paddle`. Resolve it with piece 4 and
`MODEL_DIR`. It **reports
per-word confidence**: the mean CTC probability of a word's characters; lines
scoring under 0.5 are dropped. Parameters are RapidOCR 1.4's defaults, with
one difference: boxes are **upright rectangles**, not rotated ones, so a
steeply skewed line picks up some of its neighbours. A crop 1.5× taller than
wide is turned 90° counter-clockwise and returned as **one word covering the
crop**. No angle classifier runs.

| item |
|---|
| `PaddleEngine::from_model_dir(&Path)` — loads `det.onnx`, `rec.onnx`, and the dictionary from `dict.txt` if present, else from the `PostProcess.character_dict` list of `inference.yml` (PaddlePaddle's own export layout, read exactly or refused as `Dictionary`; items are trimmed of trailing spaces and tabs only, so U+3000 is an entry), else the rec model's metadata; and `det.yml` if present (the detector's own `inference.yml`): its `PostProcess` `thresh`, `box_thresh`, `unclip_ratio`, `max_candidates` replace the defaults, an absent key keeps its default, and a file with no `PostProcess` block or an out-of-range value is `ModelLoad` naming it (G347) |
| `PaddleEngine::detection_params() -> DbParams` (`paddle_post::DbParams { thresh, box_thresh, unclip_ratio, max_candidates }`, `#[non_exhaustive]`, `Default` 0.3 / 0.5 / 1.6 / 1000) · `paddle_config::parse_db_params(&str) -> Result<DbParams, String>` (ranges: thresholds in [0,1], unclip in (0,10], candidates 1..=100000) · `paddle_post::db_boxes_with(prob, [map_w, map_h], [dest_w, dest_h], &DbParams)` |
| `PaddleEngine::from_model_files(det: &Path, rec: &Path, dictionary: Option<&Path>)` — `None` uses the rec model's embedded `character` metadata |
| `PaddleEngine::dictionary_source() -> &DictionarySource` (`File(PathBuf)`, `Config(PathBuf)` (an `inference.yml`), `Embedded`; `#[non_exhaustive]`) · `dictionary_len()` — **disclose these**: a dictionary that does not match the model reads as confident nonsense |
| `MODEL_DIR` `"paddle"` · `DETECTION_MODEL` `"det.onnx"` · `RECOGNITION_MODEL` `"rec.onnx"` · `DICTIONARY` `"dict.txt"` · `INFERENCE_CONFIG` `"inference.yml"` · `DETECTION_CONFIG` `"det.yml"` |
| `PaddleEngineError` (`ModelMissing`, `ModelLoad`, `Dictionary { path, reason }`, `ImageSize`, `Recognition`), `#[non_exhaustive]` |

A dictionary must have exactly `classes − 2` entries (blank and space
classes) or `classes − 1` (blank only). When the model's class count is
fixed, a mismatch is refused at load. `ocr::paddle_post` and `ocr::paddle_config`
are `#[doc(hidden)]`: workspace-internal, public only for the fuzz crate.

Models exported below ONNX opset 13 load: the operator forms that changed
(`BatchNormalization` `spatial`, attribute-form `Slice`, pre-13
`Softmax`/`LogSoftmax`/`Hardmax` axis semantics) are rewritten on load the
way `onnx.version_converter` rewrites them, weights untouched. PaddlePaddle's
own PP-OCRv5 recogniser exports (opset 7) therefore load as downloaded; the
official latin recogniser computes bit-identically to its opset-13
conversion. Any other operator an old export uses in a pre-13 form still
fails, and the `ModelLoad` reason then names the model's opset and says to
convert it to 13. The rewriter (`ocr::onnx_upgrade`) is `#[doc(hidden)]`,
public only for the fuzz crate.

**Piece 3e — PaddleOCR-VL** (`crates/pdfcer-ocr/src/engine_paddle_vl.rs`, feature `ocr-vl`, **on by default**; decision 183)

A vision-language model on `rten`; wasm32-clean, no threads, no new crates.
**Nothing ships.** The operator builds the add-on folder with
`tools/build-paddle-vl-addon.py` from a local copy of the Apache-2.0
`onnx-community/PaddleOCR-VL-1.5-ONNX` export. Find it with piece 4b
(manifest `engine = paddle-vl`).

The engine reads the page's ink box as **one region** and returns **one
`RecognizedWord` per line**. The model gives no coordinates, so the line boxes
are inferred from the ink, and **you must disclose that** (rule 4). Confidence
is the region's mean token probability, the same on every line.

| item |
|---|
| `PaddleVlEngine::from_model_dir(&Path)` — loads the five `REQUIRED_FILES` and checks every graph's interface |
| `read_region(w, h, &grey) -> Result<RegionReading, PaddleVlError>` — the call to use, because it returns what to disclose; `OcrEngine::recognize` returns `read_region(..).lines` |
| `RegionReading { text, lines, placement, stop, tokens, image_tokens, ink_box }` — disclose `placement` (`vl_pre::LinePlacement::{Bands, Even, None}`) and warn on `stop == Some(vl_decode::StopReason::TokenLimit)` (the text may be cut short) or `Some(StopReason::Repetition)` (the model repeated one line `vl_decode::MAX_REPEATED_LINES` = 12 times, a loop, and was stopped; since `Pass 597.0` (G196) a line differing only in its first `MAX_VARYING_PREFIX` = 4 tokens over a shared tail of `MIN_REPEATED_TAIL` = 4 or more counts as a repeat, so a looping numbered list stops too, and `text` keeps one copy of the repeated line, the other 11 dropped; since `Pass 636.0` a tail that is one cycle of at most `vl_decode::MAX_PERIOD` = 64 tokens repeated `MIN_PERIOD_REPEATS` = 16 times over at least `MIN_PERIODIC_SPAN` = 128 tokens stops too, with no newline needed — a looping OTSL row or phrase — keeping the first cycle; `vl_decode::greedy` stays unguarded) |
| `read_region_as(VlTask, w, h, &grey)` — the same, with the model asked a task: `VlTask::{Ocr (default), Table, Formula, Chart, Seal}`, `.prompt_text()` (`"Table Recognition:"`, …). `text` is in that task's language: OTSL for `Table` (parse with `ocr::otsl::parse`), LaTeX in `\[ \]` for `Formula` |
| `with_max_new_tokens(n)` / `max_new_tokens()` — default `vl_decode::DEFAULT_MAX_NEW_TOKENS` (2,048), clamped to `MAX_NEW_TOKENS_CAP` (8,192) |
| `MODEL_DIR` `"paddle-vl"` · `REQUIRED_FILES` (`vision_encoder.onnx`, `decoder.onnx`, `embedding.onnx`, `embedding.onnx.data`, `tokenizer.json`) |
| `PaddleVlError` (`ModelMissing`, `ModelLoad`, `Interface { model, reason }`, `Tokenizer { path, source }`, `Prepare(vl_pre::PrepError)`, `Recognition`), `#[non_exhaustive]` |

Expect about 2.5 s of vision encoding per region and 70–85 ms per generated
token on a desktop CPU. `vl_pre` and `vl_decode` are public and runtime-free:
preprocessing, prompt assembly, line placement, and greedy decoding over a
step closure. `ocr::vl_tokenizer` and `ocr::json_lite` are `#[doc(hidden)]`
and public only for the fuzz crate.

**Piece 3f — layout regions for PaddleOCR-VL** (`pdfcer-ocr/src/layout.rs`, `pdfcer-ocr/src/engine_layout.rs`, `pdfcer-ocr/src/otsl.rs`, `pdfcer-ocr/src/vl_page.rs`; feature `ocr-vl`; G167)

PP-DocLayoutV3 or PP-DocLayoutV4 (Apache-2.0) finds a page's regions; each is then read with
the task its class calls for, so tables, formulas and charts are not read as
prose and a page is not one region. The model is `layout.onnx` in the same
add-on folder (`tools/build-paddle-vl-addon.py --layout DIR`). It is
**optional**: an add-on without it still reads whole pages. Both versions
share inputs and the 25 classes; the engine tells them apart by V4's
reading-order output (`fetch_name_3`) and orders V4 regions by the model's
pairwise order, V3's by its order column. The builder retargets V4's float64
casts and constants to float32, which rten requires.

| item |
|---|
| `LayoutEngine::from_model_dir(&Path)` (loads `engine_layout::LAYOUT_MODEL` = `layout.onnx`), `.with_score_threshold(f32)` / `.score_threshold()` (default `layout::DEFAULT_SCORE_THRESHOLD` 0.3), `.detect(w, h, &grey) -> Result<Vec<LayoutRegion>, PaddleVlError>` — regions in reading order, boxes in the image's pixels (y down) |
| `LayoutRegion { class: LayoutClass, score, bbox: [x0, y0, x1, y1], order }` |
| `LayoutClass` — the model's 25 labels (`Text`, `DocTitle`, `ParagraphTitle`, `Table`, `Image`, `Chart`, `DisplayFormula`, `Seal`, `Header`, `Footer`, …); `.as_str()` / `from_label(&str)` / `from_index(usize)`; `.group() -> RegionGroup`; `.task() -> Option<VlTask>` (`None` = a picture, not read) |
| `RegionGroup::{Text, Title, Caption, Table, Figure, Formula, Chart, Seal, Header, Footer}` — the coarse groups a UI offers as layers; `.as_str()` (`"text"`, `"title"`, …) and `Display` |
| `vl_page::read_page_with_layout(&PaddleVlEngine, &LayoutEngine, w, h, &grey, dpi: Option<f32>) -> Result<LayoutReading, PaddleVlError>` — **the call to use**. `dpi` = the raster's resolution: above `vl_page::TABLE_DPI` (100) a table region is shown to the model downscaled to it (reading tables at the rendered resolution fails unpredictably by dpi); words still come back in the raster's pixels. `None` = every region as cropped. `OcrRunner` passes the page's dpi, else `RunOptions::dpi` |
| `LayoutReading { page: OcrPage, regions: Vec<RegionRead>, whole_page: bool }` — `page` words are image pixels (map as Piece 1); each block carries `region`; a table gives one `TableCell` block per non-empty cell with `cell` set; a formula is one word, delimiters stripped. `whole_page` = the model found no region, so the page was read as one untagged region |
| `RegionRead { region, task, reading: Option<RegionReading> (page pixels), table: Option<otsl::Table>, grid_placed: bool, column_edges: Option<TableEdges>, row_edges: Option<TableEdges> }` — `task == None` for a picture. A table's cell boxes are measured per axis from the image: its drawn ruling lines when there is exactly one line per cell edge, else the blank gutters between its cells when exactly that many stand out (each chosen gutter at least twice as wide as any left over). `column_edges` (`cols + 1` page-pixel x values) / `row_edges` (`rows + 1` y values), `None` for an axis left on an **even grid** over the region. `grid_placed` = at least one axis is on the even grid (inferred; disclose it). `edges_from_gutters() -> bool` = an axis was measured from whitespace (inferred; disclose it) |
| `TableEdges { edges: Vec<f64>, source: EdgeSource }`, `TableEdges::new(edges, source)`; `EdgeSource::{Rules, Gutters}` (`#[non_exhaustive]`) — `Rules` = drawn line centres, the crop side standing in for a missing outer border; `Gutters` = blank-gap centres, the crop sides outside |
| `otsl::parse(&str) -> Table { rows, cols, cells: Vec<TableCell { row, col, row_span, col_span, text }> }` — tolerant of malformed output; at most `otsl::MAX_CELLS` (10,000) |

Disclose (rule 4): the region count, pictures not read, even-grid tables,
tables placed on their ruling lines, tables placed on their whitespace
gutters, a whole-page fallback, and any region
stopped by `TokenLimit`/`Repetition`.
`pdfcer_ocr_host::paddle_vl_layout_disclosure(&LayoutReading)` writes that
text. Expect one vision encoding per region, so a dense page costs several
times a whole-page read.

**Piece 3c — Tesseract, parse only** (`crates/pdfcer-ocr/src/tesseract_tsv.rs`, always compiled)

Tesseract is a separate program, and core never spawns processes (wasm32), so
core only **parses its output**. The shell runs `tesseract <img> stdout -l
<langs> --dpi <n> -c tessedit_create_tsv=1 -c tessedit_create_txt=0` and hands
stdout to the parser. Use the `-c` switches, not the `tsv` config name: that
name needs a `tessdata/configs` file the bundle does not ship. Do not write
this spawn yourself: `pdfcer-ocr-host` (Piece 4c) does it, with the hash
checks decision 184 requires. The portable package ships
`models/tesseract/{tesseract.exe, tessdata/, pdfcer-ocr-model.txt}` as a
`kind = program` add-on.

| item |
|---|
| `parse_tsv(&str) -> Result<Vec<RecognizedWord>, TsvError>` — word rows (level 5) only; rects are **image pixels, y-down**, like every engine; conf −1 → `None`, else conf/100 |
| `parse_tsv_page(&str) -> Result<OcrPage, TsvError>` — the same words plus Tesseract's structure: one `OcrLine` per (page, block, par, line) and one `Paragraph` `OcrBlock` per (page, block, par), in Tesseract's order; a line or paragraph with no readable word is dropped; `confidence_available` true. Map with `words_to_page_space_on(&page.words, ..)` and rebuild `OcrPage { words, ..page }` — the mapping keeps word order, so the indices stay valid and the layer report says `Reported` |
| `TsvError` (`MissingHeader`, `BadRow { line, reason }`), `#[non_exhaustive]` |

Tesseract reports confidence, so pass `confidence_available: true`.

To offer an engine choice: pass `"ocrs"`, `"ocrcer"`, `"paddle"`, `"paddle-vl"` or `"tesseract"` to
`OcrLayerOptions::with_engine` so the text-layer marker names what recognised
it (the CLI does this). The CLI's `pdfcer ocr --ocr-engine ocrcer` is the
reference caller.

**Piece 4 — finding the weights on disk** (`crates/pdfcer-ocr/src/models.rs`)

| item | `file:line` |
|---|---|
| `resolve_model_dir(engine, explicit, exe_dir, user_data) -> Result<ModelSource, ModelsNotFound>` | `models.rs` |
| ★ `resolve_model_dir_with(…, required: &[&str])` — a dir only counts if it CONTAINS the files | `models.rs` |
| `ModelSource` (`OperatorSupplied` / `BesideExecutable` / `UserData`), `.path()` | `models.rs` |
| `ModelsNotFound { engine, searched }` — **carries every path tried** | `models.rs` |
| `FETCHABLE_MODELS`, `fetchable_model(name)` and `fetchable_models(engine)` (the first set for that engine) -> `Option<&'static FetchableModels>` (`Pass 500.2`, G120; `Pass 588.0`, G194) — the one pinned download list, plain data, no network. `FetchableModels { name, engine, folder, label, languages, version, files: &[PinnedModelFile { url, sha256, file_name }], licence, licence_url, creator, source, obligation }`, `#[non_exhaustive]`. Sets: `ocrs` (CC-BY-SA-4.0), `ppocrv5-latin` (engine `paddle`; PaddlePaddle's PP-OCRv5 det + Latin rec + `inference.yml`, as published; Apache-2.0), `ppocrv4-ch-en` (engine `paddle`; the set the portable folder bundles; Apache-2.0), `ppocrv6-tiny` / `ppocrv6-small` / `ppocrv6-medium` (engine `paddle`; PP-OCRv6 det + multilingual rec at that size, each with its `det.yml` and `inference.yml`; Apache-2.0; small det + medium rec measured best by pdfcer-gui, G347), `ocrcer` (MIT). The list lives in the dependency-free `pdfcer-ocr-pins` crate, re-exported here unchanged. Every set is a flat folder, so a relative-path file list suffices and no archive is pinned; Hugging Face URLs name a commit. Fetch: build a `pdfcer_fetch::PinnedArtifact::new(f.url, f.sha256, f.file_name)` per file into `<root>/<folder>`, then **after all verify** write `.manifest()` as `pdfcer-ocr-model.txt` there, so discovery finds it by name and `OcrModel::verify` re-checks it. `.attribution()` is the line to show after a fetch. Not listed: `paddle-vl` (built locally by `tools/build-paddle-vl-addon.py`, no public host), `tesseract` (a program add-on, installed from file; release asset `ocr-addon-tesseract.zip`). `pdfcer fetch-ocr-models --model NAME` is built on it | `pdfcer-ocr-pins` |

**Piece 4b — model add-on folders** (crate `pdfcer-ocr-addons`, re-exported unchanged as `pdfcer_ocr::addons` (not on wasm32) and `ocr::addon_manifest`; decision 182)

| I want to… | call this |
|---|---|
| list every installed model under my search roots | `addons::discover_ocr_models(&roots) -> OcrModelDiscovery { models, notes }` |
| pick one by `--ocr-model` name | `OcrModelDiscovery::by_name(name) -> Option<&OcrModel>` |
| pick the first usable one for an engine | `OcrModelDiscovery::for_engine(engine, &required_files) -> EngineMatch { chosen, incomplete }` |
| check a model's files against its manifest | `OcrModel::verify() -> Result<usize, VerifyError>` (files hashed, within `MAX_VERIFY_BYTES`); `.verify_within(&mut budget)` shares one byte budget across several models |
| hash the listed files and keep them open while they are used | `OcrModel::hold_verified(&mut budget, exclusive) -> Result<HeldFiles, VerifyError>`; `HeldFiles::read(rel)` gives a file's bytes through its handle, hashed again; `.recheck()` refuses a path that moved since (Unix), Windows sharing stops the move; `.len()`, `.into_files()`. `OcrModel::unlisted(&required)` names files the manifest has no SHA-256 for. `open_seen(path, &seen, exclusive)` opens a file looked at with `symlink_metadata` without following a link swapped in since (X174, X175) |
| reach one listed file safely | `OcrModel::plain_file(rel) -> Result<(PathBuf, Metadata), VerifyError>`: every component looked at without following a link; `Link` / `NotAFile` otherwise |
| show what it is | `OcrModel { name, engine, folder, root, manifest }`, `.label()`, `.languages()`, `.licence()`, `.has_files(&[..])` |
| is it data or a program? | `OcrModel::kind() -> AddonKind` (`Data` / `Program`), `.program() -> Option<&str>` (the bare file name), `OcrModelManifest::program_digest()` |
| hash one file against a digest | `addons::check_digest(path, reader, &[u8; 32]) -> Result<(), VerifyError>`; for a file you opened after `plain_file`, `addons::check_opened(path, &mut file, len, &sha)`: the handle must still be a plain file of `len` bytes and exactly `len` bytes are hashed (`Changed` otherwise) |
| parse a manifest myself | `addon_manifest::parse_manifest(&str)` / `parse_manifest_bytes(&[u8]) -> Result<OcrModelManifest, ManifestError>`; file name `MANIFEST_FILE` |

- **Roots are yours.** Core never reads settings. The CLI passes `models/`
  beside the executable, then the settings file's `ocr_folder` lines, then
  `--ocr-folder`. A GUI should pass the same roots in the same order, or the
  two shells will pick different models for the same engine.
- **First root wins** on a duplicate name; the loser is a
  `DiscoveryNote::Shadowed`. Bundled models come first, so an add-on never
  changes what a bare engine choice selects.
- **★ What the UI must disclose:** every `DiscoveryNote` (a skipped folder, a
  bad manifest, unknown keys, shadowing, a ceiling hit), the chosen model's
  name, label and licence, and `verify()`'s result. **Call `verify()` before
  loading**; every `VerifyError` must refuse, not warn: `Mismatch`, `Unreadable`,
  `Link` (a listed file or a folder on its way is a link), `NotAFile`,
  `TooLarge { len, limit }` (over `MAX_VERIFY_FILE_BYTES` = 1 GiB or the
  remaining budget) and `Changed` (it changed between the look and the
  read). A path swapped for another plain file of the same size in that
  window is not caught.
- **Links are not followed below a root.** A linked folder or manifest is
  skipped as `DiscoveryNote::Link(path)`; a root you pass may itself be a
  link.
- **Manifest paths are portable.** A Windows device name (`con`, `nul`,
  `com1`, `lpt3.bin`, any case or extension) or a component ending in `.` or a
  space is refused in a `sha256` path and in `program`, on every system.
- A folder directly under a root named `ocrs`/`ocrcer`/`paddle` with no
  manifest is a model named after its engine (`manifest: None`). A bare
  `tesseract` folder is **not** a model: a program needs a manifest with its
  hash (decision 184).
- Manifest keys `kind = data|program`, `program = <bare file name>` and
  `data = <relative folder>` (decision 184). Discovery lists a program
  add-on even without a program hash; Piece 4c refuses to run it.
- Bounded: depth 3 (`MAX_ADDON_DEPTH`), 2,000 folders, 256 models,
  10,000 entries per folder (`MAX_ENTRIES_PER_FOLDER`) and 100,000 in all
  (`MAX_ENTRIES_READ`), each reported as a `DiscoveryNote::Ceiling`, a
  canonical-path cycle guard, and a 16 KiB manifest limit.

**Piece 4c — running any model, data or program** (crate `pdfcer-ocr-host`; decision 184)

Core never spawns, and the CLI is a binary, so the runner lives in its own
library crate. Depend on it with the same `ocrs`/`ocrcer`/`paddle`/`ocr-vl`
features you give `pdfcer-core`. It is native-only (it starts processes).
With `ocr-vl`, a model whose manifest says `engine = paddle-vl` (the
PaddleOCR-VL add-on) loads and runs like any other (G102).

| I want to… | call this |
|---|---|
| grey out a drop-down entry, with the reason | `check_runnable(&model, policy) -> Result<(), RunnerError>`: loads and hashes nothing |
| grey out an option the model cannot honour, with the reason | `check_options(&model, &options) -> Result<(), RunnerError>`: loads and hashes nothing. Data models: user word lists (`DictionariesUnsupported`), and `Dictionaries::none()` on `paddle-vl`; programs: the requested languages' `.traineddata` and every user word file must be readable (`Program(ProgramError::Setup)`); `with_layout(true)`: `LayoutUnsupported` off `paddle-vl`, `MissingFile { needs: "layout.onnx" }` without the layout model. Says nothing about the model itself — pair it with `check_runnable`. `load` makes this check first, so Run returns the same sentence |
| run any listed model | `OcrRunner::load(&model, &RunOptions::new(langs, dpi)) -> Result<OcrRunner, RunnerError>`, then `.recognize(w, h, &grey) -> Result<Vec<RecognizedWord>, RunnerError>` ; `.recognize_at(w, h, &grey, dpi)` tells a program engine the page's own render dpi instead of the load-time `RunOptions` dpi (in-process engines ignore it; clamped to 1..=2400) |
| keep the engine's own lines and paragraphs | `OcrRunner::recognize_page(w, h, &grey, dpi: Option<f32>) -> Result<OcrPage, RunnerError>` (`None` = `recognize`, `Some` = `recognize_at`): a program engine (Tesseract) fills `lines`/`blocks` from its TSV; every other engine returns them empty, so the layer writer infers them. `ProgramEngine::recognize_page` is the same for a program alone. Words are image pixels — map them as above |
| say how many add-on files were hash-checked | `OcrRunner::files_verified() -> usize`: the data model's files `load` checked against its manifest (0 for a bare folder or a program; a program's count is `ProgramSource::Addon { hashed_files }`). `load` has already hashed them — do not call `model.verify()` again |
| set the confidence flag for the text layer | `OcrRunner::reports_confidence()` |
| show what the engine inferred or chose (rule 4) | `OcrRunner::disclosure() -> Option<String>`, after the page's `recognize`: PaddleOCR's dictionary source; for PaddleOCR-VL, that its line boxes are inferred from the ink (per region, never per word), how the last page's lines were placed, and a token-ceiling warning. `None` for the others. The same text is `paddle_disclosure(&engine)` / `paddle_vl_disclosure(Option<&RegionReading>)` |
| show which program will start | `OcrRunner::as_program() -> Option<&ProgramEngine>`; `.program()` (full path), `.source()` (`ProgramSource::Addon { name, hashed_files }` / `OperatorFolder(path)`), `.languages()` |
| why a program will not run | `program_status(&model, policy) -> Result<PathBuf, ProgramRefusal>` |
| honour the operator's setting | `ProgramPolicy::{Allow, Refuse}` (default `Allow`), `.as_str()`, `.and(other)` (the stricter wins); assign `options.policy` (`RunOptions` is `#[non_exhaustive]`: build it with `RunOptions::new`) |
| run a stock Tesseract folder the operator named | `ProgramEngine::from_operator_folder(dir, &opts)` then `OcrRunner::from_program`: unhashed, so disclose that |
| check a `-l` value | `tesseract::check_languages(&str)` |
| choose the word lists (G166) | `RunOptions::new(..).with_dictionaries(d)` with `Dictionaries::builtin()` (default), `Dictionaries::none()` (each word read from its letters alone: part numbers, grid labels, codes), `.with_user_words(path)` (a UTF-8 file, one word per line, repeatable; at most `MAX_USER_WORDS_BYTES` = 16 MiB in total). Only Tesseract takes word lists (`-c load_system_dawg=0 -c load_freq_dawg=0`; user words merged into one temporary `--user-words` file, deduplicated, deleted with the engine). The in-process engines use no word list, so they accept `none()` as is and refuse user words with `RunnerError::DictionariesUnsupported { name, engine, requested, why }`; PaddleOCR-VL also refuses `none()` (its language model cannot be turned off). The refusal comes before any check of the model's folder. An unreadable, non-UTF-8, empty or oversized word file is `ProgramError::Setup` at load |
| read PaddleOCR-VL by layout region (G167) | `RunOptions::new(..).with_layout(true)`: `load` also loads `layout.onnx` (before the VL model, so a missing one fails fast) and `recognize`/`recognize_page` run `read_page_with_layout`; `recognize_page` keeps the region-tagged blocks. Any other engine is refused with `RunnerError::LayoutUnsupported { name, engine }`. After a page, `OcrRunner::last_layout() -> Option<LayoutReading>` gives the regions (for a region list or per-region layers) and `disclosure()` gives the layout text |
| enlarge a poor scan before recognition (Pass 566.0) | `RunOptions::new(..).with_upscale(Some(Upscale::new(factor, UpscaleFilter::Bicubic)?))`, or `OcrRunner::set_upscale(Option<Upscale>) -> Result<(), RunnerError>` after `from_program`; read back with `OcrRunner::upscale()`. Every `recognize*` call then enlarges the raster with `pdfcer_ocr::upscale::upscale_grey`, runs the engine on it (a program is told `dpi` (or its load-time dpi) times the actual ratio) and divides the word boxes back, so words come out in the pixels of the raster you passed. `Upscale::new` takes 1.0..=`MAX_FACTOR` (4.0; 1.0 is a no-op) or returns `UpscaleError::Factor`; `upscale_grey` refuses a mis-sized buffer (`Buffer`) and a result over `MAX_OUTPUT_PIXELS` (2^27, `TooLarge`), surfaced as `RunnerError::Upscale`. `UpscaleFilter::{Bicubic (default), Lanczos}`, `FromStr`/`Display` as `bicubic`/`lanczos`; both PIL-exact (`resample(&Grey, w, h, filter)`). `paddle-vl` is refused with `RunnerError::UpscaleUnsupported { name, engine }` (it resizes each region itself). Off by default: it helps sharp small text (faxes, 50-75 dpi) and can cost words on an already-blurred scan; show the factor and the enlarged size (rule 4) |
| say which word lists a run used (rule 4) | `OcrRunner::dictionary_note() -> String` (also `ProgramEngine::dictionary_note()`), e.g. `no built-in word lists (load_system_dawg=0, load_freq_dawg=0) + 2 user word(s)`; `Dictionaries` is `Display` for a settings summary |

- **Settings key `ocr_program_addons = allow|refuse`** belongs to the shells.
  The CLI reads it and adds `--refuse-ocr-programs`; a GUI should read the
  same key and pass it as `RunOptions::policy`.
- **Every page re-checks every hashed file** before the program starts. On
  Windows the files stay open, share-locked against writers, until the
  program exits, so nothing can be swapped in between the check and the
  start. On other platforms that window is open (decision 184 §3).
- **★ What the UI must disclose:** each model's kind and program file name,
  why a model will not run (`check_runnable`'s message, verbatim), and, for a
  run, the program's path and which add-on it came from (or that it came
  from an operator-named folder and was not hashed).
- `RunnerError` and `ProgramError` are `#[non_exhaustive]`; a
  `ProgramError::Verify` names the changed file and both digests.

### 5.3 Worked sequence, end to end

```rust
use pdfcer_model::document::Document;
use pdfcer_ocr::{OcrEngine as _, OcrPage, PagePlacement, layer, models,
                      words_to_page_space_on};
use pdfcer_ocr::engine_ocrs::{MODEL_DIR, OcrsEngine};

// 1. Find the weights. An operator-named path that does not exist is REPORTED,
//    never silently replaced by a bundled copy (models.rs).
// `_with`, naming the engine's two files. An EMPTY `models/ocrs` otherwise
// resolves AND SHADOWS a good directory further down the search order, and
// the failure then arrives later wearing the engine's vocabulary instead of
// the resolver's.
let src = models::resolve_model_dir_with(
    MODEL_DIR, explicit, exe_dir, user_data,
    &[engine_ocrs::DETECTION_MODEL, engine_ocrs::RECOGNITION_MODEL],
)?;

// 2. Load the engine once, not per page. Both models load eagerly, so a bad
//    install fails here rather than on page 340 of a batch.
let engine = OcrsEngine::from_model_dir(src.path())?;

// 3. Rasterise the page yourself (pdfcer-render) and give it 8-bit greyscale.
//    Returned rects are IMAGE PIXELS, y-DOWN.
let words = engine.recognize(img_w, img_h, &grey)?;

// 4. Flip to page space. This is the ONLY place a flip may happen.
let page_rect = /* the page's crop box, or the region the image covers */;
let page = OcrPage {
    // ★★ THE ROTATION TRAP. `pdfcer-render` HONOURS `/Rotate` -
    // `page_device_geometry` swaps the raster's axes at 90 and 270 - and
    // `words_to_page_space` does not. A rotation-aware rasteriser feeding a
    // rotation-blind mapping yields an invisible layer TRANSPOSED relative to
    // the ink; the page still looks perfect and the only symptom is that
    // selecting a word gets a different one. Scanner drivers write `/Rotate`
    // rather than re-imaging, so this is the NORM in the population OCR
    // exists for.
    //
    // `page_rect` must be the CROP box, which is what the rasteriser drew.
    words: words_to_page_space_on(
        &words, img_w, img_h,
        PagePlacement::new(page.crop_box, i32::from(page.rotate)),
    ),
    confidence_available: engine.reports_confidence(),
    // lines/blocks: set them if the engine reports them; else inferred.
    ..OcrPage::default()
};

// 5. Write the layer. Additive: one content stream, one font dict, one page
//    dict. The scan is never decoded or re-encoded.
let out = layer::add_ocr_layer(&doc, page_index, &page, &layer::OcrLayerOptions::new())?;
std::fs::write(path, &out.bytes)?;

// 6. Disclose — off-canvas. See §5.4.
for line in out.report.disclosures() { /* status line / results panel */ }
```

**Step 4 is the one to get right.** `confidence_available` must come from
`engine.reports_confidence()`, not from "did any word have a score" — those
differ, and the difference is the whole point (§5.4).

### 5.4 ★ What the UI must disclose

OCR is **the single largest inference pdfcer makes** — every word is a guess.
Rule 4 as amended by **decision 059** says precisely what to do about that, and
for OCR the amendment does more work than anywhere else in this document:

**Render normally. The page must look untouched — because it is.**
The layer is written at text rendering mode 3 (ISO 32000-1 §9.3.6 Table 106,
*"neither fill nor stroke text (invisible)"*), and
`crates/pdfcer-render/tests/ocr_layer_is_invisible.rs` asserts **not one pixel
of 7,755,264 changes**. The operator asked for exactly this: *"I want OCRed
stuff to look normal when the command is executed too."*

**So: never draw a confidence tint, badge, dashed outline or highlight into the
page view.** That is not a style preference — provisional marking is a second
rendering path for the same content, and two paths drift. It is the bug class
decision 059 exists to delete.

**Disclose off-canvas**, from `OcrLayerReport`:

| field | what it must say, and the trap |
|---|---|
| `words_written` | how much text was added. |
| `confidence_available` | **`false` is a fact, and must be stated as one.** `disclosures()` says *"this engine reports NO per-word confidence, so no word here has been scored either way — that is not the same as a high score."* **`ocrs` — the only engine currently wired — reports no confidence at all**, so this is the live case, not a hypothetical. |
| `mean_confidence: Option<f32>` | `None` means *nothing was scored*. **Never render it as 0%** — that is a specific, alarming, false claim about text nobody scored. |
| `words_substituted` | characters with no WinAnsi code, written as `?`. A **high count means the page is in a script a Standard-14 face cannot represent** (CJK, Cyrillic, Greek, Arabic) — a real limit, surfaced here rather than discovered as a page of question marks. |
| `words_skipped` | empty text or a degenerate box. A large number means the engine and the page geometry disagree — a genuine diagnosis. |
| `words_scale_clamped` | `Tz` hit `MIN_TZ`/`MAX_TZ`; selection there will not track the ink. |
| `lines_written` / `blocks_written` / `structure` | the reading order written. When `structure` is not `Reported`, `disclosures()` says the lines and/or blocks were **inferred from word positions** — the order a copy or a screen reader gets is pdfcer's guess. |

`OcrLayerReport::disclosures()` builds all of these as finished strings and
**says nothing when there is nothing to say** — a report that always emits a
paragraph trains the reader to skip it. Use it rather than composing your own,
so the CLI and the GUI cannot disagree about what was disclosed.

**`OcrPage::words_needing_review(threshold)` counts unscored words as needing
review.** That is deliberate: excluding them would let an engine that reports
nothing produce an empty needs-review list and look *more* trustworthy than one
that reports honestly.

### 5.5 Traps

1. **The y-flip belongs to `words_to_page_space` and nowhere else.** Engines
   report y-DOWN image pixels; PDF is y-UP. `ocr::engine_ocrs` deliberately
   does **not** flip. A "helpful" flip in a second place produces a layer that
   is mirrored *twice* — i.e. correct — for one engine and mirrored once for
   the next, and that defect gets blamed on the wrong module for a long time.
   The symptom is silent: the page looks perfect until someone selects a line
   and gets a different one.
2. **`add_ocr_layer` refuses `NothingToWrite` rather than writing an empty
   layer.** Do not treat it as a failure to report loudly — on a blank or
   image-free page it is the correct answer, and writing a stream plus a font
   for zero words would grow the file and change its bytes to accomplish
   nothing.
3. **`OcrsEngine::recognize` validates the buffer length and refuses a
   mismatch.** `ocrs`'s own `ImageSource::from_bytes` infers a channel count
   from `len / (w × h)`, so a buffer twice the expected size is silently taken
   as a 2-channel image and "works", recognising noise. Pass exactly
   `width × height` bytes of 8-bit greyscale.
4. **Load the engine once.** Both models load eagerly in the constructor. Doing
   it per page re-reads ~12 MB and re-initialises the runtime every time.
5. **`ASCENT_FRAC` is ambiguous in this crate; the OCR ones carry the face.**
   `text_edit::addtext` and `text_edit::reflow` hold `ASCENT_FRAC`/`DESCENT_FRAC`
   = **0.75/0.25** (the block model's nominal figures, shared so a run's box and
   a reflowed line's box agree). `ocr::layer` holds
   `HELVETICA_ASCENT_FRAC`/`HELVETICA_DESCENT_FRAC` = **0.718/0.207** (the real
   AFM metrics). **Both are correct.** They differ by 0.043 em, which is small
   enough to look like a rounding artefact rather than a different quantity —
   so if you compare authored geometry against extracted geometry you will see a
   constant sub-point offset (0.558 pt at 13 pt) that is **not a bug**.
6. **A `Tz` error is invisible to an origin check.** If you write your own
   geometry assertions, assert on the **extent**, not just the position: `Tm`
   sets the left edge correctly no matter how wrong the horizontal scaling is.
   This cost pdfcer a test that named the defect in its own failure message and
   could not detect it.

### 5.6 What is still owed on the pdfcer side

- **The model weights** (~12 MB, two `.rten` files). The licence question is
  settled — the operator answered **yes** on 2026-08-13 to a CC-BY-SA-4.0 model
  file shipping inside pdfcer's MIT portable folder — but the files are not
  committed, and committing ~12 MB of binary into a public repository's history
  is permanent, so it is a deliberate step rather than a routine one.
- **A `pdfcer ocr` subcommand.** Not yet present; `grep -rn "ocr" crates/pdfcer-cli/src/`
  returns zero hits at this commit.
- **A second engine.** The operator's decision (2026-08-12) was *"just build
  for both"*. `ocrs` is the first; the feature is named after the crate rather
  than the capability precisely so the second can land without a rename.


## 6. Print & imposition (`pdfcer-print`)

`Print`: `core [x] · cli [x] · gui [x]` (`FEATURES.md`).
**`Imposition`: `core — · cli [x] · gui [ ]`** (`FEATURES.md`) — *"N-up,
booklet, poster; mutually exclusive, refused in combination."*

**Composing a job as a PDF** (`pdfcer_print::compose`, feature `compose`;
request G276). For a printer that reads PDF, the sheets are laid out as a
new PDF and sent at actual size; this is what `pdfcer print --pdf-direct`
sends when the job needs it, and a shell calls the same function.

- Cargo: `pdfcer-print = { features = ["compose"] }`; add `svg-import` for
  cut marks and n-up cell borders (without it a job asking for either is
  refused with `ComposeError::StrokesUnavailable`, never printed without
  them). `compose` is what makes `pdfcer-print` depend on `pdfcer-core`.
- `compose(source: &mut EditSession, sequence: &[usize], &Request) ->
  Result<Composed, ComposeError>`. `sequence` is 0-based source pages in
  print order (selection, odd/even subset and reversal already applied);
  an index past the last page is skipped.
- **`source` is consumed as a scratch session.** Its printable
  annotations are burned into their pages and poster tiles change its
  crop boxes. Open a session for the job and never save it.
- `Request { paper: Paper, shape: Shape, mode: ScaleMode, orientation:
  Orientation, label: &str }` — `mode` places a page on its sheet for
  `Shape::Pages` only; `label` is the file name on poster tile labels.
- `Paper { physical_pt, printable_pt, offset_pt }`, portrait, in points;
  `Paper::portrait(physical, printable, offset)` takes a driver's
  `PrinterCaps` fields and turns a landscape report to portrait.
- `Shape::{Pages, NUp(NUpSpec), Booklet(BookletSpec), Poster(PosterSpec)}`;
  `Shape::for_job(n_up: Option<(u32, bool)>, booklet: Option<(Binding,
  BookletSubset)>, poster: Option<PosterSpec>)` builds it with the planner
  settings the driver route uses; `Shape::with_booklet_bands(BookletBands)`
  sets a booklet's bands (any other shape is returned unchanged).
  `Shape::needs_composing(paper_chosen,
  mode)` says whether the job must be composed at all (anything but whole
  pages, a chosen paper, or `ScaleMode::Custom`); when false, send the
  document's own bytes.
- `Composed { pdf, pages, notes }` (`#[non_exhaustive]`): `pages` is sides
  of paper; set the IPP job's `print-scaling` to `none` and leave its
  orientation unset, because the sheets are already final.
- `ComposeError` (`#[non_exhaustive]`, `thiserror`, each a plain sentence):
  `MixedRotations(&'static str)` (n-up or a booklet over pages whose
  `/Rotate` differ), `Imposition(ImpositionError)`, `NoPages`,
  `StrokesUnavailable`, `Engine(Box<dyn Error + Send + Sync>)`.
- **Rendered sheets as a PDF** (request G352; feature `compose`):
  `raster_sheets(sheets: &[RasterSheet<'_>], options: &RasterOptions) ->
  Result<Vec<u8>, RasterSheetsError>` writes one page per sheet, the page
  exactly the sheet's physical size and the image filling it — the route
  for raster-only print options (print as image, plates, black only, an
  output profile) to a device that takes only a PDF. `RasterSheet::rgb(rgba,
  width_px, height_px, size_pt)` → `/DeviceRGB`; `RasterSheet::plate(..)` →
  `/DeviceGray`, grey = each pixel's darkest channel over white (plates are
  marked, never detected from R == G == B). `rgba` is premultiplied RGBA8 as
  `pdfcer_render` produces; alpha is composited onto white, no `/SMask`.
  `.placed(image_rect_pt: imposition::Rect)` (request G353) draws the image
  into that rectangle instead — points from the sheet's top-left, `y` down,
  e.g. the spooler's printable offset plus the page's placement — leaving the
  rest of the sheet white, so a page-sized bitmap needs no sheet-sized
  composite; `image_rect_pt()` returns it (the whole sheet when unplaced).
  `RasterOptions { compression, limits }` (`#[non_exhaustive]`, `Default`,
  `with_compression`, `with_limits`): `RasterCompression::Flate` (default,
  lossless) or `Jpeg { quality: 1..=100 }`; `limits: DecodeLimits` bounds the
  predicted peak of the whole job (`memory_budget`) and each sheet
  (`max_pixels`) before anything is encoded. `RasterSheetsError`
  (`#[non_exhaustive]`, each names the 0-based `sheet`): `NoSheets`,
  `EmptySheet`, `BufferLength` (not `w × h × 4`), `BadSize` (not positive
  and finite), `BadPlacement` (a placed rectangle not finite or with no
  area), `TooManyPixels`, `OverBudget`, `JpegQuality`, `JpegTooLarge`
  (a side over 65 535), `FileTooLarge`, `Encode`. Same sheets, same bytes.
- `pdfcer_print::pdf_direct::FallbackReason::{DriverOnlyOption,
  NoNetworkAddress, NoPdf, Unreachable, CannotCompose}`
  (`#[non_exhaustive]`, not feature-gated); `keyword()` and `Display` give
  the CLI's `fallback=` word (`driver-only-option`, `no-network-address`,
  `no-pdf`, `unreachable`, `cannot-compose`).

**★ What the UI must disclose.** Every string in `Composed::notes`: each
names something left off the sheets (form fields that do not all print,
an annotation that could not be drawn) or pages that lose their edges at
the chosen scale. And that the sheets are composed for `Paper`, so that
paper must be loaded. When the job falls back to the driver, say why,
with the `FallbackReason`.

**This is the largest greenfield opportunity in the document.**
`grep -rn "imposition::" crates/` finds hits **only** in
`crates/pdfcer-cli/src/print.rs`. The planners are built, tested and unused by
any GUI.

**Crate posture:** *"core rasterises, the shell spools"* (`lib.rs`).
`pdfcer-print` *"does device setup, placement and blitting, and knows nothing
about PDF — which is why it does not depend on `pdfcer-render`"*
(`lib.rs`). **The caller rasterises.**
Every spooler entry point returns `Err(PrintError::Unsupported)` on
non-Windows (`lib.rs`); plan against `service` there instead.

**A PDF handed to an OS print service** (`pdfcer_print::service`, G351;
not platform-gated, no `compose` feature needed). The device on Android:
the operator picks printer, paper and copies in the service's dialog.

- `service::PRINTER_NAME` (`"Print service"`): list it as the one device.
- `service::forms() -> Vec<PaperForm>`: Letter, Legal, Tabloid, ANSI C–E,
  ISO A0–A6 and B0–B6, ARCH A–E1, portrait, points. `id` is Windows'
  `DMPAPER_*` where Windows defines that sheet (Letter 1, Legal 5,
  Tabloid 3, ANSI C/D/E 24/25/26, A2 66, A3 8, A4 9, A5 11, A6 70, B4 42),
  otherwise `0x8000` and up; stable across releases. The same names are
  what `compose::parse_sheet_size` (`pdfcer impose --paper`) accepts.
- `service::caps(PaperSelection) -> Result<PrinterCaps, ServiceError>`:
  defaults are the **whole sheet printable** (the service fits the PDF to
  its printer; a margin here would be applied twice), **300 dpi** for a
  raster sheet, and **Letter** for `DeviceDefault`. A custom sheet keeps
  its size and orientation.
- `ServiceOptions { margin_pt, dpi, default_form }` (`Default` = the
  above), `.caps(PaperSelection)`: the same with other choices.
- `ServiceError` (`#[non_exhaustive]`, `thiserror`): `UnknownForm(u16)`,
  `EmptySheet`, `MarginTooLarge { margin_pt, width_pt, height_pt }`,
  `ZeroDpi`.
- Plan with `Paper::portrait(caps.physical_pt, caps.printable_pt,
  caps.offset_pt)` and `compose`, then hand `Composed::pdf` to the
  service. `PrinterCaps::printable_pt` equals `physical_pt` here, which a
  spooler's printer never reports.

### 6.1 Entry points

**Device.** `list_printers() -> Result<Vec<Printer>, PrintError>`
`listing.rs` (name, driver, port, default);
`list_printer_names() -> Result<Vec<PrinterName>, PrintError>` `listing.rs`
(`PrinterName { name, is_default }`, `EnumPrinters` level 4: answered from the
spooler's registry, **never contacts a device**, so it returns at once);
`printer_detail(printer) -> Result<Printer, PrintError>` `listing.rs` (one
printer's driver and port; `OpenDevice` for an unknown name); `printer_caps(name) -> Result<PrinterCaps, PrintError>`
`lib.rs`; `device_features(printer) -> Result<DeviceFeatures, PrintError>`
`lib.rs` (`supports_duplex`, `max_copies`).

**The document's own print presets** (`pdfcer-core` `print_presets.rs`):
`pdfcer_pagemarks::print_presets::print_presets<G: ObjectGraph + ?Sized>(graph: &G) -> PrintPresets`.
Reads the catalog's `/ViewerPreferences` print entries (ISO 32000-1 §12.2
Table 150; ISO 32000-2 Tables 147-148). `PrintPresets` (`#[non_exhaustive]`,
`Default`, `is_empty()`): `scaling: Option<PresetScaling>` (`None` = actual
size, `AppDefault` also for an unknown name), `scaling_enforced` (PDF 2.0
`/Enforce [/PrintScaling]`, only with `scaling == Some(None)`),
`duplex: Option<PresetDuplex>` (`Simplex`/`FlipShortEdge`/`FlipLongEdge`),
`pick_tray_by_pdf_size: Option<bool>`, `page_ranges: Vec<(u32, u32)>`
(1-based inclusive), `copies: Option<u32>` (below 1 ignored),
`print_area`/`print_clip: Option<PresetBoundary>`, and `ignored: Vec<String>`
naming each entry present but unusable. Never fails. A shell pre-fills its
print dialog from it, lets the operator's choice win, and says which values
came from the document. CLI `print` uses each one for an option not given,
prints one stderr line per preset used, lets an enforced actual size beat
`--scale`, and drops all of them with `--ignore-document-presets`.

**Merging them into a job** (`print_presets/merge.rs`, G238):
`merge_print_presets(req: PrintRequest, presets: &PrintPresets, page_count: usize, ignore: bool) -> EffectivePrint`.
`PrintRequest` (`#[non_exhaustive]`, `Default`; set fields on a default):
`scale: Option<PrintScale>` (`Fit` default / `Actual` / `Shrink`),
`scale_percent: Option<u32>` (counts as choosing a scale), `pages:
Option<String>` (`print --pages` form, 1-based), `copies: Option<u16>`,
`duplex: Option<PresetDuplex>`, `pick_tray: bool`. `None`/`false` = not
chosen, so a preset may fill it. `EffectivePrint` carries the same fields
resolved (`pages` `"all"` when neither side names one, `copies` at least 1,
`duplex` `Simplex` by default) plus `notes: Vec<PresetNote>`, in order.
Rules: a preset fills only an unset option; `/Enforce [/PrintScaling]` beats
an explicit scale and clears `scale_percent`; `/NumCopies` clamps to
`MAX_PRINT_COPIES` (999); `/PrintPageRange` pairs clip to the last page and
join with `,`; `ignore` uses no preset. `PresetNote` (`#[non_exhaustive]`;
a shell words each one itself): `AllIgnored`, `EnforcedOverridden` (both only
with `ignore`), `ActualSize { enforced }`, `Pages(spec)`, `RangePastEnd {
first, last, page_count }` (pair skipped), `CopiesClamped { asked }` (then
`Copies(n)`), `Copies(n)`, `Duplex(PresetDuplex)`, `PickTrayBySize`,
`PrintAreaNotHonoured(PresetBoundary)` / `PrintClipNotHonoured(..)` (a box
other than `CropBox`; pdfcer prints the page as displayed), `Unusable(String)`
(each `PrintPresets::ignored` entry, last). CLI `print` maps its flags in and
words each note on stderr; the printed copy's header, footer and marks go
through `EditSession::decorate_for_print` (02-editing-and-saving).

**Which calls can block.** For an installed printer that is unreachable (a
WSD-port printer on another network that Windows still reports as ready) the
spooler takes about 45–50 s to answer any per-device query. `list_printers`,
`printer_detail`, `printer_caps`, `device_features` and `printer_forms` can all
wait that long; only `list_printer_names` (and the default-printer read inside
it) cannot. An interactive shell lists with `list_printer_names` and runs the
selected printer's reads on a worker thread. CLI:
`pdfcer list-printers --names-only`.

**Background probe.** `PrinterProbe` `probe.rs` reads every printer in the
background, **one thread per printer**, so a printer that takes a minute holds
back only its own entry. `PrinterProbe::start() -> Result<Self, PrintError>`
lists with `list_printer_names` (returns at once) and starts the reads;
`poll(&mut self) -> bool` takes whatever has arrived without blocking and says
whether anything did (request a repaint); `printers() -> &[PrinterName]`;
`report(name) -> Option<&PrinterReport>` (`None` = still asking);
`is_complete()`; `refresh(name)` re-reads one printer, keeping the old report
until the new one lands. `PrinterReport { detail, features, forms }` holds the
three reads' own `Result`s, so one failing read does not hide the others;
`PrinterReport::read(name)` is the blocking read itself. Dropping the probe
abandons reads in flight (their answers are discarded). For a shell's tests,
`PrinterProbe::start_with(names, reader)` takes a `ReportReader`
(`Arc<dyn Fn(&str) -> PrinterReport + Send + Sync>`) — a fake spooler with a
slow printer is a reader that sleeps for that name. Intended use: start one when
the shell opens, so the details are ready before the Print dialog is.

**Network printers (IPP)** (`pdfcer_print::ipp`, G240; RFC 8010/8011,
`finishings` per PWG 5100.1). Every target, no platform code. What `pdfcer
print --printer ipp://… --send` does, as library calls:

- `query_printer(uri, user, &mut dyn IppTransport) -> Result<PrinterOffer,
  IppSendError>` sends Get-Printer-Attributes (request id 1).
- `PrinterOffer` (`#[non_exhaustive]`, `Default`; also
  `PrinterOffer::from_response(&IppResponse)`): `make_and_model`, `formats`,
  `finishings: Option<Vec<i32>>` (raw; `None` = not listed, the only list
  that tells "not listed" from "none"), `staples: Vec<Staple>`, `punches:
  Vec<Punch { edge, holes: Vec<Option<u8>> }>` (`None` = `punch-multiple-*`),
  `folds: Vec<Fold>`, `other_finishings` (registry keywords a `Finishing`
  cannot ask for), `output_bins`, `sides: Vec<Sides>`, `color_modes`.
  `accepts_pdf()` is true when PDF is listed or no format is listed.
- `check_finishing(&Finishing, Option<&PrinterOffer>) -> CheckedFinishing
  { values, output_bin, notes: Vec<OfferNote>, refused: Vec<String> }`.
  Listed and not offered goes to `refused`, by name; unlisted is asked for
  as given and noted (`OfferNote::FinishingNotListed`, `BinsNotListed {
  asked }`; `describe(who)` gives the CLI's sentence). A bin matches
  case-insensitively and is sent as the printer spells it. Do not send
  unless `refused` is empty.
- `plan_ipp_job(IppJob, &Finishing, &PrinterOffer) -> Result<IppPlan { job,
  notes }, IppSendError>` checks PDF and finishing and fills the job's
  `finishings`/`output_bin`. Nothing is sent: this is the dry run.
- `send_ipp_job(&IppJob, pdf, t) -> Result<IppReceipt { job_id: Option<i32>,
  ignored: Vec<String> }, IppSendError>` sends Print-Job (request id 2).
- `send_ipp(job, &Finishing, pdf, t) -> Result<IppSent { offer, plan,
  receipt }, IppSendError>` does all three.
- `IppSendError` (`thiserror`, `#[non_exhaustive]`; `Display` is the CLI's
  sentence): `NotAPrinterUri`, `Transport(TransportError)`, `Malformed`,
  `Refused { uri, status, message }`, `NotPdf { uri, formats }`,
  `NotOffered { uri, refused, notes }` (report `notes` first). CLI exit
  codes: unreachable (`TransportError::Unreachable`, or `Other {
  unreachable: true }`) = printer-unreachable; `NeedsTls`, `NotPdf`,
  `NotOffered` = refused; else runtime error.
- **Transport is injected** so `pdfcer-print` carries no TLS client.
  `IppTransport::post(&mut self, url, message)` gets the HTTP URL
  (`http_url`). `HttpTransport { timeout }` (`Default` 60 s) does `http://`
  and returns `TransportError::NeedsTls` for `https://`. A shell with TLS
  wraps it and maps its own failures to `TransportError::Other { url,
  message, unreachable }`. The CLI does this with `pdfcer_fetch::post_ipp`
  under its `download` feature, timeout ×5 for the upload.

**Planning.** `JobSpec` `lib.rs` (`pages`, `mode: ScaleMode`, `max_dpi`,
`subset: PageSubset`, `reverse`, `copies`, `collate`) →
`JobSpec::sequence()` `lib.rs`, `first_page_pt(&page_sizes)`.
`DeviceGeometry::from_caps(&caps, requested_orientation, first_page_pt)`
`lib.rs` — **the only route from `PrinterCaps` to `DeviceGeometry`**.
`job_resolution(&device, &spec) -> JobResolution` `lib.rs`;
`plan_job(&device, &page_sizes, &spec) -> Vec<PagePlan>` `lib.rs`.
`PagePlan { index, placement, render_scale }` `lib.rs`.
`place_page(page, printable, ScaleMode) -> Placement` `lib.rs`;
`ScaleMode { Fit, ActualSize, ShrinkOversized, Custom(f64) }` `lib.rs`.

**Spool.** `PageBitmap { width, height, rgba, placement, page_pt }`
`lib.rs` — **RGBA8, row-major, top row first, i.e. `pixmap.data().to_vec()`
handed over unchanged** (`lib.rs`).
`spool(printer, &[PageBitmap], DryRun, output, DeviceSettings, first_page_pt) -> Result<SpoolReport, PrintError>`
`lib.rs`. `SpoolReport { pages, printed, dpi, clipped_pages, job_id }`
`lib.rs`.

**Imposition** (`pdfcer_print::imposition`, `lib.rs`). The planners take
**only** `(f64, f64)` printable areas and page-size slices — never a driver
type (`imposition.rs`) — and return rectangles you composite into one
pixmap per **sheet**:

| planner | `imposition.rs` | returns |
|---|---|---|
| `plan_n_up(printable_pt, &page_sizes, &NUpSpec)` | `660` | `Result<NUpLayout, ImpositionError>` |
| `plan_booklet(printable_pt, &page_sizes, &BookletSpec)` | `imposition/booklet.rs` | `Result<BookletLayout, ImpositionError>` |
| `booklet_pairing(page_count, Binding)` | `imposition/booklet.rs` | `Result<Vec<BookletSheet>, ImpositionError>` |
| `leaf_pairing(page_count, Binding)` | `imposition/booklet/leaves.rs` | `Result<Vec<BookletSheet>, ImpositionError>` (front spread only) |
| `plan_poster(printable_pt, page_pt, &PosterSpec)` | `1109` | `Result<PosterLayout, ImpositionError>` |
| `poster_tile_label(row, column, rows, columns, document)` | `926` | `String` |
| `fit_into_cell(page, cell, auto_rotate)` | `275` | `CellFit { rect, scale, rotated }` |

Specs: `NUpSpec { grid: NUpGrid, order: PageOrder, border, auto_rotate }`
; `BookletSpec { binding, subset, sheets: Option<(usize,usize)>, auto_rotate, bands: BookletBands }`
; `PosterSpec { tile_scale, overlap_pt, cut_marks, labels, tile_only_large_pages, max_tiles }`
. Limits: `MAX_CELLS_PER_SHEET = 1024`,
`DEFAULT_MAX_TILES = 400`, `MAX_BOOKLET_SHEETS = 100_000`,
`MAX_BOOKLETS_PER_SHEET = 16`.

**Booklet bands** (`imposition/booklet_bands.rs`). `BookletBands {
per_sheet, order: BandOrder, sides: BandSides, instructions:
BookletInstructions, cut_marks }`, default `{ 1, CutAndStack, Double, None,
false }` — one booklet face per printed sheet, identical to a spec without
bands. With `per_sheet` N above 1 each printed sheet is a grid of N bands
(the grid that places the pages largest), each laid out as a whole booklet
sheet at that size; the operator cuts the stack along the band edges.

- `BandOrder::CutAndStack` (default): band k of printed sheet s carries
  booklet sheet k·P + s, P = ⌈S/N⌉; one cut leaves N piles of consecutive
  sheets, first band's pile outermost. Trailing bands are blank.
  `Sequential`: band k carries s·N + k. `Repeat`: every band the same sheet
  (N copies; P = S).
- `BookletSpec::sheets` still counts **booklet** sheets; the range is
  applied first and the selected sheets are shared over the bands, so every
  range and count combine.
- Back faces sit behind their fronts after the turn the pairing assumes:
  columns mirror for `Left`/`Right`, rows for the `*Tall` bindings.
- `BookletLayout` adds `printed_sheets`, `grid: (rows, columns)` and
  `cut_marks: Vec<MarkSegment>` (printable coordinates, **front faces
  only**). `BookletSlot::sheet` stays the booklet sheet; group faces by
  `printed_sheet` (1-based) and read `band` (0-based, front reading order).
- `BookletLayout::bands_note(&BookletBands) -> Option<String>` is the
  one-line disclosure (grid, blank bands, how to assemble); `compose`
  pushes it into `Composed::notes`. `BookletBands::{check, printed_sheets,
  booklet_sheet_at, blank_bands}` are the arithmetic.
- `BandSides::Double` (default) prints a booklet sheet's inner face
  behind its outer one; `BandSides::is_single()` is true for the other
  two. `BandSides::SinglePasted` prints everything on the front
  of the paper: the band stream is booklet **faces** (sheet 1 outer, sheet
  1 inner, sheet 2 outer, …) and the orders above apply over F = 2·S faces
  instead of S sheets (`Repeat`: one printed page per face). The operator
  pastes each outer face back to back with the inner face after it, or
  uses the pieces as fold-and-staple inserts. Four pages at 2 per sheet
  print one page: top band (4, 1), bottom band (2, 3). Cut marks and
  `sheets` (still booklet sheets) are unchanged; `bands_note` adds the
  pasting step and is `Some` even at one face per sheet.
- `BandSides::SingleFolded` prints **leaves** (`leaf_pairing`): leaf k
  carries pages 2k+1 and 2k+2 side by side on one face, padded to a
  multiple of 2, no nesting. Folded in half with the print outside, the
  first half is the leaf's front; the leaves stack in order and bind along
  the open edges. `Left`: `2k+1 | 2k+2`; `Right`: `2k+2 | 2k+1`;
  `LeftTall` (top binding): `2k+1` above `2k+2`; `RightTall` (bottom):
  `2k+2` above `2k+1`. Orders apply over leaves; `sheets` and
  `BookletSlot::sheet` count leaves; `padded_pages` is 2 per leaf.
- `BookletSlot::side` is the side of the **printed** sheet (always `Front`
  when single-sided); `BookletSlot::face` is the booklet sheet's face that
  slot holds, equal to `side` when double-sided.
- **Printed instructions** (`imposition/booklet_bands/instructions.rs`),
  off by default; the `bands_note` disclosure is unaffected.
  `BookletInstructions::None` adds nothing. `Page` appends one sheet:
  `BookletSpec::instruction_page(printable_pt) -> Vec<InstructionLine>`
  (title, then numbered `assembly_steps()`; empty unless `Page`).
  `Margin` reserves an `INSTRUCTION_STRIP_PT` (12 pt) strip below the bands
  on every face (mirrored on backs) and sets
  `BookletLayout::margin_instruction: Option<InstructionLine>` — one line
  (`BookletSpec::assembly_line()`), drawn on **fronts only**.
  `InstructionLine { rect, text }`: printable coordinates, font size =
  `rect.height`, baseline 0.22·height above the bottom, Helvetica.
  `compose` draws both; the CLI driver route rasterises them.
- A count of 0 or above 16 is `ImpositionError::BookletBandsOutOfRange`;
  either single mode with a `FrontOnly`/`BackOnly` subset is
  `ImpositionError::BookletSubsetWithSingleSided`.
- CLI: `--booklets-per-sheet N`, `--booklet-order
  cut-and-stack|sequential|repeat`, `--booklet-sides double|single-pasted|single-folded`,
  `--booklet-instructions none|page|margin`, `--booklet-cut-marks` on `print` and `impose`. Shape-only flags
  (`--booklet-*`, `--n-up-border`, `--poster-cut-marks`,
  `--poster-labels`) are refused with another shape.

**Poster marks and labels.** When `cut_marks` or `labels` is set,
`plan_poster` reserves a `POSTER_MARK_BAND_PT` (18 pt) band:

- along the top when either flag is set;
- along the left when `cut_marks` is set.

Every tile's `sheet_pt` and `trim_pt` already starts inside the band, so do
not shift them yourself. The band can cost extra sheets. A band that leaves
no printable area returns `EmptySheet`.

The engine gives geometry, and you draw it:

- `PosterLayout::mark_band_pt()` returns the band depths.
- `cut_mark_segments(&tile) -> Vec<MarkSegment>` gives one mark per leading
  cut line. Each mark lies in the band and stops `POSTER_MARK_GAP_PT` (3 pt)
  short of the drawing.
- `label_rect(&tile) -> Option<Rect>` gives the label box in the top band.
  Its height is the font size.

### 6.2 Minimal worked sequences

**(a) The canonical print pipeline.** Both existing shells follow it
(`pdfce@cce414e:crates/pdfce-gui/src/print_flow.rs:637-702`).

```rust
use pdfcer_print::{
    DeviceGeometry, DeviceSettings, DryRun, JobSpec, PageBitmap, ScaleMode,
    device_features, job_resolution, list_printers, plan_job, printer_caps, spool,
};

let printers = list_printers()?;                       // 1
let caps = printer_caps(&printers[0].name)?;           // 2
let features = device_features(&printers[0].name)?;    //   consult BEFORE offering duplex (R83)

let spec = JobSpec { mode: ScaleMode::Fit, ..job_spec_from_dialog() };   // 3
let settings = DeviceSettings::default();
let device = DeviceGeometry::from_caps(&caps, settings.orientation,      // 4
                                       spec.first_page_pt(&page_sizes));
let res = job_resolution(&device, &spec);              // 5  res.capped → disclose
let plans = plan_job(&device, &page_sizes, &spec);

let mut bitmaps = Vec::new();                          // 6  YOU rasterise
for plan in &plans {
    let rendered = pdfcer_render::render_page_with_view(
        &session.view(), &pages[plan.index], plan.render_scale as f32, &options)?;
    bitmaps.push(PageBitmap {
        width: rendered.pixmap.width(), height: rendered.pixmap.height(),
        rgba: rendered.pixmap.data().to_vec(),         // premultiplied, unchanged
        placement: plan.placement, page_pt: page_sizes[plan.index],
    });
}
let first_page_pt = bitmaps.first().map_or((612.0, 792.0), |b| b.page_pt); // ← NOT pages[0]
let report = spool(&printers[0].name, &bitmaps, DryRun::No, None, settings, first_page_pt)?;
let _ = (features, res, report.clipped_pages);
```

**(b) N-up imposition — the `gui [ ]` opportunity.** From
`cmd_print` in `crates/pdfcer-cli/src/print.rs`.

```rust
use pdfcer_print::imposition::{NUpGrid, NUpSpec, PageOrder, plan_n_up};

let nup = NUpSpec {
    grid: NUpGrid::Count(4),
    order: PageOrder::Horizontal,
    border: false,
    auto_rotate: true,
};
let sequence = spec.sequence();
let ordered_sizes: Vec<(f64, f64)> =
    sequence.iter().filter_map(|&i| page_sizes.get(i).copied()).collect();
let layout = plan_n_up(device.printable_pt, &ordered_sizes, &nup)?;

// One pixmap PER SHEET, at device DPI, filled white; then blit each slot.
for sheet_index in 0..layout.sheets {
    // let mut sheet = tiny_skia::Pixmap::new(w, h).unwrap(); sheet.fill(WHITE);
    for slot in layout.slots.iter().filter(|s| s.sheet == sheet_index) {
        let scale = (dpi / 72.0) * slot.fit.scale;
        let _rendered = pdfcer_render::render_page_with_view(
            &session.view(), &pages[sequence[slot.source]], scale as f32, &options)?;
        // blit into slot.fit.rect (y-DOWN, top-left origin — see §6.4)
        let _ = slot.border;
    }
    // push one PageBitmap per physical sheet, then spool once.
}
```

### 6.3 ★ What the UI must disclose

1. **★ Spooling is an irreversible outward-facing act** (`lib.rs`):
   *"Printing consumes paper, occupies a device other people may share, and
   cannot be undone. Nothing in this crate starts a job as a side effect of
   anything else: `spool` is the only function that reaches `StartDoc`, and it
   is reached only from a control an operator deliberately clicked."* A shell
   must never spool as a consequence of anything but a deliberate click.
2. **Clipping is REPORTED, not refused** — `Placement::clipped`
   (`lib.rs`) and `SpoolReport::clipped_pages` (`lib.rs`).
   *"Acrobat's documented behaviour here is to clip SILENTLY … pdfcer reports
   it instead"* (`lib.rs`). Show it **before** the job goes out; it is
   pdfcer's inference that the page will not fit.
3. **Resolution capping.** `JobResolution { dpi, device_dpi, capped }`
   (`lib.rs`) — when `capped`, pdfcer is printing at less than the device
   can do, by pdfcer's own memory judgement. Say so; `uncapped_page_mb()`
   (`lib.rs`) is the number that justifies it.
4. **Duplex is driver-gated, never simulated** (`lib.rs`): *"A
   printer that cannot do it will not be made to by reordering pages and
   asking the operator to reinsert the stack."* Consult
   `DeviceFeatures::supports_duplex` **before offering the control at all**
   (R83). A duplex setting the driver declines produces *"a job that silently
   comes out single-sided"* (`lib.rs`) — which is exactly why
   `DeviceSettings` is kept separate from `JobSpec`, so a shell can say it.
5. **`DryRun::Yes` is the development mode, not a test convenience**
   (`lib.rs`) — it runs every step except `StartDoc`/`StartPage`/
   `EndPage`/`EndDoc` and the blit. Offer it.
6. **Imposition: blanks and padding.** `BookletLayout::padded_pages` and
   `blank_positions` (`imposition.rs`) — pdfcer **added blank pages**
   to reach a multiple of four. That is an inference about intent; show the
   count. Likewise `PosterLayout::rows × columns` and `tiles` — how many
   sheets of paper the operator is about to consume.
7. **`CellFit::rotated`** (`imposition.rs`) — pdfcer **turned the page**
   to make it fit. Visible in the preview, and stated.

### 6.4 Traps

- **★ Imposition modes are mutually exclusive, and the guard is CLI-local.**
  `cmd_print` in `crates/pdfcer-cli/src/print.rs`: *"N-up, booklet and poster each
  REMAP the job rather than scale it, and no two of them compose. Before this
  guard existed the three branches ran in sequence and the last one to fire
  silently overwrote the others' work: `--poster --booklet` composed nine
  poster tiles, threw them away, and printed a booklet. The operator got a
  plausible job that was not the one they asked for, with no indication
  anything had been discarded."* And: *"Refusing is right rather than picking
  a precedence. There is no reading of `--poster --booklet` that is obviously
  intended, so any precedence pdfcer chose would be a guess presented as a
  result."*
  **`pdfcer-print` will not stop you. A new GUI shell must re-implement this
  guard.** Message shape: *"{modes} cannot be combined — each one changes the
  shape of the job, and no two of them compose. Pick one."*
- **★ Imposition `Rect` is y-DOWN, origin top-left — deliberately NOT PDF's
  convention** (`imposition.rs`): *"Introducing a second, y-up
  convention here would mean a flip on every hand-off, and a flip that is
  applied twice — or zero times — prints upside down, which is obvious on
  paper and invisible in every test that does not print."*
- **★ Booklet `sheets` counts PHYSICAL SHEETS, not document pages**
  (`imposition.rs`): *"'Sheets 1 to 1' of a 40-page booklet prints the
  outermost sheet, which carries document pages 40, 1, 2 and 39 … exactly what
  a document-page reading would get wrong while looking right."* An
  overrunning end is **clamped**; a range starting past the end is **refused**
.
- **★ Auto-rotate is always CLOCKWISE** (`imposition.rs`) — the
  direction is unsourced, and *"a sheet with one page turned clockwise and its
  neighbour turned counter-clockwise is unreadable at any head angle."* And
  `CellFit::rect` **already accounts for the rotation**: placing
  the page by its unrotated size *"would produce a sideways page hanging out
  of its cell."*
- **★ `tiles_page` is measured AFTER the tile scale** (`imposition.rs`)
  — *"a 200-point page at 800% is a 1600-point poster … measuring the unscaled
  page instead would pass it through untiled and print the top-left corner of
  a poster eight times too big, silently."*
- **★ Odd/even is by DOCUMENT page number** (`lib.rs`): *"an
  operator printing '2-9, odd' means document pages 3, 5, 7, 9 — the numbers
  printed on the paper."* Order of operations is **subset → reverse → copies**
  (`lib.rs`).
- **★ The orientation page is the first page SENT, not `pages[0]`**
  (`lib.rs`). Take `first_page_pt` from `bitmaps.first()`.
- **★ An asymmetric device renders at its SMALLER axis** (`lib.rs`,
).
- **`Fit` ≠ `ShrinkOversized`** (`lib.rs`) — *"treating them as one,
  which is the natural simplification, silently blows a business card up to
  A4."*
- **`plan_n_up` degrades on a malformed page; `plan_poster` refuses.**
  Asymmetric on purpose: *"refusing a whole 40-page job over one malformed
  MediaBox would lose 39 good pages to save one bad one"* (`imposition.rs`)
  versus `DegeneratePage`.
- **Every planner refuses rather than clamps** (`imposition.rs`):
  *"the output of this module becomes **paper**."* `ImpositionError`
 has twelve named variants — `NoPages`, `EmptySheet`,
  `DegeneratePage`, `ZeroCells`, `TooManyCells`, `SheetRangeEmpty`,
  `SheetRangeBeyondBooklet`, `BookletTooLarge`, `InvalidTileScale`,
  `NegativeOverlap`, `OverlapExceedsSheet`, `TooManyTiles` — surface each by
  name. It is deliberately **not `Eq`** (several variants carry `f64`).
- **Non-Windows `list_printers` returns `Err(Unsupported)`, not an empty
  `Vec`** (`lib.rs`) — *"reporting the same value for 'this platform
  cannot enumerate printers at all' would collapse two different facts into
  one and send a caller looking for hardware."*

---

## 7. Rasterising a page for display (`pdfcer-render`)

`core [x] · gui [x] · cli —` (`FEATURES.md`). A new shell rebuilds
the *worker*, not the rasteriser.

**Zero GUI/windowing dependency, verified by `cargo tree` in CI**
(`lib.rs`) — a CPU rasteriser is fine, a windowing toolkit is not. And
*"`pdfcer-render` itself never enumerates, opens, or reads a font (rule R19),
which is what makes the same document render to the same pixels on a CI
runner, a developer laptop, and the WASM fork"* (`lib.rs`).

### 7.1 The one call

```rust
pdfcer_render::render_page_with_view(
    view: &DocumentView<'_>, page: &Page, scale: f32, options: &RenderOptions
) -> Result<RenderedPage, RenderError>
```
`crates/pdfcer-render/src/lib.rs` — **the real implementation**;
`render_page`, `render_page_with` and `render_page_view`
 are wrappers.

- `scale` is **device pixels per user-space unit** = `dpi / 72.0`;
  `1.0 ≈ 72 DPI` (`lib.rs`).
- **`view` must be `session.view()`, not `session.document()`.** Decision 018,
  `lib.rs`: *"Until Pass 17.0 this crate only knew how to render a
  `&Document`, and the GUI could only give it `EditSession::document()` — the
  BASE revision. Every editing feature from Pass 3.1 to Pass 16.2 therefore
  authored correctly and displayed not at all."* This is the same base-revision
  trap as §4.1, in a different subsystem. `DocumentView` is re-exported at
  `lib.rs`.
- `page: &Page` from `pdfcer_model::page_tree::pages(&doc)`.
- Returns `RenderedPage { pixmap, diagnostics }` (`lib.rs`).

**Pixel format:** `tiny_skia::Pixmap` — white-filled (`lib.rs`), RGBA8,
**PREMULTIPLIED**, row-major, top row first. `tiny_skia` is re-exported at
`lib.rs` so a shell need not depend on it directly.

**Reusing the image memory:** `recycle_page_image(pixmap: Pixmap)`
(`page_pool.rs`). A viewer that has uploaded or copied a page's pixels hands
the `pixmap` back, and the next `render_page*` call **on the same thread**
paints into that memory instead of a new allocation. Optional and
output-neutral: the storage is zeroed before reuse, so pixels are identical
with or without it. It removes the cost of faulting in a fresh page-sized
buffer on every page turn (about a fifth of a plain text page's render). A
thread keeps one image, the largest handed back (up to 256 MiB), until the
thread ends; a render larger than the spare allocates as before.

**Geometry:** `page_device_geometry(page, scale) -> (u32, u32, Transform)`
`lib.rs`. Composition (`lib.rs`): translate the resolved **CropBox**
to the origin → flip y and scale → apply `/Rotate` **clockwise** (the
opposite sense to §8.3.3's CCW matrices), swapping width/height for 90°/270°.
`scale` is pixels per 1/72 inch (`dpi / 72`); every geometry function
multiplies it by `Page::user_unit` first (`effective_scale(page, scale)`,
`lib.rs`), so a `/UserUnit 2` page renders at twice the pixels of its box and
a 300-dpi render is 300 dpi of the physical page. A caller sizing a raster
itself multiplies the box by `user_unit` too, or asks `page_device_geometry`.
The GUI uses it for hit-testing (`pdfce@cce414e:crates/pdfce-gui/src/object_provider.rs:48`).

**Size guard:** `MAX_PIXMAP_EDGE = 16384` (`lib.rs`); zero or oversized
gives `RenderError::BadRasterSize { width, height }` (`lib.rs`).

### 7.2 `RenderOptions` — the knobs

`crates/pdfcer-render/src/font/mod.rs`, `#[non_exhaustive]` (so **use the
builders**): `fonts: FontEnvironment`, `annotations: bool`
, `annotation_scope: AnnotationScope`, `cancel: Option<RenderCancel>`
, `layers: Option<LayerVisibility>`, `view_magnification: Option<f32>`
, `cmyk_intent`, `mask_resample`, `image_minify`, `image_magnify`,
`cmyk_jpeg_polarity`, `decode_limits`, `missing_as`, `overprint_preview`. Builders:
`with_annotations`, `with_annotation_scope`, `with_print_intent`, `with_cmyk_intent`
, `with_cancel`, `with_mask_resample`, `with_image_minify`, `with_image_magnify`
, `with_cmyk_jpeg_polarity`, `with_decode_limits` and `with_image_texel_dpi` (**§7.3e**), `with_render_limits` (**§7.3g**), `with_layers`,
`with_view_magnification`, `with_missing_as`, `with_annotation_opacity`,
`with_max_cmyk_buffer_bytes` (`Pass 132.0` — see **§7.3a**, which is the one
knob whose value you should COMPUTE rather than pick), `with_ink_probe`
(`Pass 174.0` — see **§7.3b**; it is the only one of these that ANSWERS a
question rather than changing what is drawn), and **`with_backdrop`**
(`Pass 248.0` — `backdrop: PageBackdrop`, `White` by default; `Transparent`
keeps the page group's own alpha instead of compositing it onto paper. See
**§7.7**; a canvas should never set it, an *export* is what it is for).

**CJK faces for non-embedded composite fonts** (**`Pass 970.9`**, decision
240). A non-embedded CIDFont whose `/CIDSystemInfo` is Adobe-Japan1, -GB1,
-CNS1 or -Korea1 is drawn from a face the shell supplies; the engine never
looks for one. `pdfcer_render::CidCollection` (= `pdfcer_cmap_data::Collection`:
`Japan1`, `Gb1`, `Cns1`, `Korea1`, `#[non_exhaustive]`).
`CjkFace::new(label: impl Into<String>, data: FontData)` (fields `label`,
`data`; `#[non_exhaustive]`; a `.ttc` is read at face 0). On
`FontEnvironment`: `insert_cjk(&mut self, CidCollection, CjkFace)` (eager;
wins), `set_cjk_loader(&mut self, Arc<CjkLoader>)` where `CjkLoader = dyn
Fn(CidCollection) -> Option<CjkFace> + Send + Sync` (called at most once per
collection per environment and its clones, result kept, `None` included;
setting a loader clears what an earlier one returned), `cjk(&self,
CidCollection) -> Option<CjkFace>`. Character codes reach CIDs through the
font's CMap (embedded, or a predefined one from `pdfcer-cmap-data`, with
`usecmap`, §9.7.5.2) and CIDs reach Unicode through `/ToUnicode`, else the
collection's `Adobe-<Ordering>-UCS2` CMap (§9.10.2); the face's own cmap
gives the glyph. Without a face the bundled Latin floor draws what it can.
Disclosure, never on the page: `Diagnostics::supplied_fonts` gets
`"<BaseFont> -> <label>"`, `sample_ops` gets `Tf(CJK font drawn with
substitute <label>)`, `Diagnostics::glyphs_missing_from_substitute: usize`
counts codes a substitute face (this one, or a bundled one) had no glyph
for (also counted in `glyphs_notdef`);
`text::CompositeFont::substitute: Option<String>` is the label. Ordering
`Identity` with no usable `/ToUnicode` stays a skip
(`fonts_unsupported_by_reason`). CLI: `render-page`/`export-image` look in
`fonts/cjk/` beside the executable (file name carrying `jp`/`sc`/`tc`/`kr`),
then known Windows system CJK fonts; notes on stderr.

**Finding those faces: `pdfcer_host::cjk_fonts`** (**`Pass 990.0`**, request
G358). The CLI's search, in the shell-side `pdfcer-host` crate (it depends on
`pdfcer-render`; neither engine crate depends on it), so both shells draw a
non-embedded CJK font from the same file. No network, no global state: the
search is its `CjkSearch` value.

- `CjkSearch` (`Clone`, `PartialEq`, `#[non_exhaustive]`; fields `addon_dir:
  Option<PathBuf>`, `system_dirs: Vec<PathBuf>`, `max_face_bytes: u64`):
  `new()` (no folder, cap `MAX_FACE_BYTES`), `for_this_machine()` (what the
  CLI uses: `exe_addon_dir()` + `pdfcer_host::system_font_folders()`),
  `with_addon_dir(impl Into<PathBuf>)`, `with_system_dirs(impl
  IntoIterator<Item = PathBuf>)`, `with_max_face_bytes(u64)`.
- `ADDON_DIR = "fonts/cjk"`, `MAX_FACE_BYTES = 64 MiB` (a larger file is not
  read), `COLLECTIONS: [CidCollection; 4]`, `addon_dir_in(app_dir: &Path) ->
  PathBuf`, `exe_addon_dir() -> Option<PathBuf>`,
  `system_candidates(CidCollection) -> &'static [&'static str]` (Windows
  file names, most preferred first; empty elsewhere).
- `CjkFaces::new(CjkSearch)`: the cache. `Clone` shares it, `Send + Sync`.
  `attach(&self, &mut FontEnvironment)` installs it as the environment's
  loader (nothing read until a page needs a collection),
  `face(&self, CidCollection) -> Option<CjkFace>`, `resolve_all(&self) ->
  CjkAttachReport` (search all four now), `report(&self) -> CjkAttachReport`
  (collections asked for so far; reads nothing), `file_reads(&self) -> u64`,
  `search(&self) -> &CjkSearch`. Each font file is read at most once per
  cache; a collection's answer, a miss included, is decided once and not
  revisited when the folders change (build a new `CjkFaces` to rescan).
- `attach_cjk_faces(&mut FontEnvironment, &CjkSearch) -> CjkAttachReport`:
  the eager one-shot (`insert_cjk` for each face found). Reads up to four
  files before returning and caches nothing across environments.
- `CjkAttachReport { scripts: Vec<CjkScriptReport> }` (`script(CidCollection)`,
  `lines() -> Vec<String>`); `CjkScriptReport { collection, chosen:
  Option<CjkChosen>, skipped: Vec<CjkSkipped> }` (`lines()`); `CjkChosen {
  path, label, origin, bytes }`; `CjkSkipped { path, origin, reason }`;
  `CjkOrigin::{AddOn, System}` (`as_str()`: `add-on`, `system`);
  `CjkSkipReason::{Missing, Unreadable, TooSmall { bytes }, TooLarge { bytes,
  limit }}` (`Display`). All `#[non_exhaustive]`.
- `pdfcer_host::system_font_folders() -> Vec<PathBuf>` (the OS font folders,
  named not checked) and `pdfcer_host::home_dir() -> Option<PathBuf>`.

**A shell that builds a `FontEnvironment` per render** keeps ONE `CjkFaces`
for the process (`CjkFaces::new(CjkSearch::for_this_machine())`, or
`CjkSearch::new().with_addon_dir(..).with_system_dirs(..)` when its add-on
folder is not beside the executable) and calls `faces.attach(&mut env)` on
each new environment; the faces are then read once, on the first page that
needs them. The label is `<file name> (add-on|system)`, the same string the
CLI prints.

**★ What the UI must disclose.** The face that drew the text is already in
`Diagnostics::supplied_fonts`. `CjkFaces::report()` adds which file that
label is and which candidates were passed over and why (missing, unreadable,
too small, over the cap): show it off-canvas where the operator looks for
font substitutions. A path in the report is the operator's own machine's;
only the label ever reaches render notes.

`pdfcer-cmap-data` (engine tier 0, `no_std`, no dependencies): `lookup(name:
&[u8]) -> Option<&'static [u8]>` (the zlib-compressed predefined CMap of
that name; 116 for the four collections; `Identity-H`/`-V` are not stored,
they are algorithmic), `names() -> impl Iterator<Item = &'static [u8]>`,
`Collection::from_registry_ordering(&[u8], &[u8]) -> Option<Collection>`,
`Collection::ordering(self) -> &'static str`,
`Collection::ucs2(self) -> &'static [u8]` (zlib-compressed
`Adobe-<Ordering>-UCS2`), `UPSTREAM_COMMIT`, `UPSTREAM_UCS2_COMMIT`. Inflate
with `pdfcer_model::filters::flate::decode`; parse with the existing CMap
parsers.

`print_intent: bool` / **`with_print_intent(bool)`** paints annotations as a print does (ISO 32000-1 §12.5.3 Table 165, `Annotation::prints`): Print clear leaves one out, NoView does not; default `false`, the screen rule. A print route also calls `pdfcer_core::edit::check_print_permission(&doc)`. `omit_annotations: Vec<ObjId>` / **`with_omit_annotations(ids)`** (request
G052) leaves the named annotations out of this render; default empty. For a
drag preview that SHRINKS an annotation: re-render the region under it with
its id omitted, then composite the preview over that. An omitted annotation
is counted in `Diagnostics::annotations_out_of_scope` and still counted by
every other annotation counter; an id matching nothing on the page is
ignored. Ids come from `Annotation::id`, or `DimensionRecord::annot` for a
ce dimension. CLI: `render-page --omit-annotation INDEX` (the 0-based
`index=` from `list-annotations`, repeatable; an index past the end is
refused).

`invisible_text: Option<InvisibleTextPaint>` / **`with_invisible_text(paint)`**
(request G169) paints text in rendering modes 3 and 7 (ISO 32000-1 §9.3.6
Table 106; an OCR text layer is mode 3) filled in a colour you give, instead
of not at all. Default `None`: the spec's behaviour, byte-identical to before.
`InvisibleTextPaint::new([r, g, b])` (sRGB, 0–255) paints it alongside the
page; `.with_only(true)` paints **only** that text: no paths, images,
shadings, visible text or annotations, on a transparent backdrop
(`effective_backdrop()` reports `Transparent`, `effective_annotation_scope()`
`ContentOnly`), so you can lay it over your own render of the same page at
the same scale. The glyphs go through the ordinary glyph path (same fonts,
matrices, enclosing clips, hidden `/OC` stays hidden); mode 7 still clips.
A Type 3 glyph runs its procedure with the fill colour set: an uncoloured
(`d1`) glyph takes it, a coloured (`d0`) glyph keeps its own. A display aid
only; nothing in the document changes. CLI: `render-page --invisible-text
RRGGBB [--invisible-text-only]`.

`overprint_preview: OverprintPreview` / **`with_overprint_preview(preview)`**
(request `request_overprint_simulation_switch.md`) is the viewer's Overprint
Preview switch. `Simulate` (default) composites overprint as the file asks
(ISO 32000-1 §8.6.7, §11.7.4); `Off` draws every overprinting mark as a
knockout, pixel-identical to the same page with `/OP`/`/op` false. It acts
where the graphics state sets the flags, so it reaches every paint route
(paths, text, images, shadings, groups, spot planes). Under `Off`,
`Diagnostics::overprint_requested` still counts the enabling operators and
`overprint_effective` reads 0. `OverprintPreview::simulates()` is the bool
form. A display aid; the document is unchanged. CLI: `render-page` /
`export-image --no-overprint-preview` (prints a note saying so).

`separation_preview: Option<SeparationPreview>` /
**`with_separation_preview(preview)`** (request
`request_separation_preview_hidden_inks.md`) is separation preview with
plates left off (ISO 32000-2 §10.8.3). `None` (default) is byte-identical to
today. `Some(SeparationPreview::new().with_hidden(["Black", "PANTONE 185 C"]))`
composites the page in ink with every overprint and blend resolved, then
zeroes the hidden plates **just before** the sRGB conversion, so overprinted
ink under a hidden plate shows through as on press. `hides(name)` is the
membership test; `PROCESS_INKS` is `["Cyan", "Magenta", "Yellow", "Black"]`.
`PROCESS_INKS`, `compositor` and the colorant buffer are defined in the
PDF-free `pdfcer-raster` crate; `pdfcer_render` re-exports them at the same
paths, so callers are unaffected.
Names match exactly as the file spells them after `#xx` decoding; a
`/Separation /Cyan` paints the Cyan plate. `RenderOptions::ink_probe` is read
before any plate is hidden. Diagnostics, all zero/empty without a preview:

- `inks: Vec<String>` — the page's plates: the four process inks, then each
  spot in plane order. Build the ink list in the UI from this.
- `inks_hidden: usize` — plates actually zeroed.
- `inks_unmatched: Vec<String>` — hidden names that matched no plate.
- `inks_forced_subtractive: usize` — 1 when the page would have composited
  on screen (additive page group, or none under `device_native`) and was
  composited in ink as if `DeviceCMYK` for the preview.

★ **What the UI must disclose:** `inks_forced_subtractive` (blends and
transparency can then differ from the normal view), any `inks_unmatched`,
and `cmyk_spots_flattened` (a spot past the plane cap was folded into process
ink and cannot be hidden alone). Its reasons: `cmyk_spots_flattened_roster`
(past `compositor::MAX_SPOTS`), `cmyk_spots_flattened_ceiling` (no room
under `max_cmyk_buffer_bytes` even in a one-row band; a page too large for
one buffer is banded so every spot keeps its plane) and
`cmyk_spots_flattened_allocation`; the three sum to it.
`cmyk_spot_planes` counts the planes carried (the most in any one band).
All `u64`. `DeviceN` spaces read `/Process` (Table 72: components it maps
onto a CMYK process space are the process inks, not spots) and
`/Colorants` (Table 71: a spot's own appearance replaces the tint
transform's for that ink). A display aid; print and export leave it
`None`. CLI: `render-page` / `export-image --separation-preview` and
`--hide-ink NAME` (repeatable, implies the preview); notes go to stderr.

**Soft proof** (`pdfcer_render::SoftProof`, request X079) — the separation
preview shown as a chosen CMYK output profile prints it.
`SeparationPreview::with_soft_proof(Option<SoftProof>)`; `None` (default) is
the fixed process-ink model. `SoftProof::from_bytes(impl Into<Arc<[u8]>>) ->
Result<SoftProof, SoftProofError>` is also the validator a settings panel
calls: it refuses `TooLarge { bytes }` (past `MAX_SOFT_PROOF_PROFILE_BYTES`,
16 MiB), `Unreadable(String)`, `NotCmyk { found }`, `NotOutput { found }`
(class not `prtr`) and `NoTransform(String)`; every message is a sentence the
UI can show as it is. List candidate profiles with
`pdfcer_print::icc_profiles::installed_profiles()` / `is_proof_source`.
`SoftProof::from_output_intent(&view) -> Option<Result<SoftProof, SoftProofError>>`
is the document's own output intent (the one the renderer separates into,
ISO 32000-2 §14.11.5) as a proof choice; `None` with no usable intent, a
`NotCmyk` refusal for an RGB intent.
The profile replaces the output intent as the destination non-CMYK colour
separates into, and the composited process ink converts to sRGB through it.
Spot inks are not proofed (they fold in after, as unproofed). Switches,
`with_paper_colour(bool)` and `with_black_ink(bool)`:

| switches | intent (ICC.1:2022 §6.2) | black point compensation |
|---|---|---|
| neither | media-relative | on (ISO 18619) |
| black ink | media-relative | off |
| paper colour (implies black ink) | ICC-absolute | off |

`simulates_paper_colour()`, `simulates_black_ink()` (true when paper is on)
and `profile()` read them back. ★ **Disclose `compensates_black() == false`:**
the colour engine cannot estimate the source black of a LUT-based profile at
media-relative intent, so "neither" then renders exactly as "black ink".
Clones share the compiled transforms (17⁴ grid, compiled once per mode on
first use), so keep one value and change only the switches. Eq/Hash compare
profile bytes and switches. CLI: `render-page` / `export-image
--soft-proof ICC [--simulate-paper] [--simulate-black-ink]` (both switches
require `--soft-proof`; a refusal exits 9; the compensation note goes to
stderr).

**Coverage warnings** (`pdfcer_render::coverage_warning_mask` / `_masks`, request X081)
— Output Preview's *Total area coverage* and *Rich black* as a per-pixel
mask. `coverage_warning_mask(&view, &page, scale, region: Option<Rect>,
&RenderOptions, CoverageWarning) -> Result<CoverageMask, RenderError>`
renders in ink under `options`' separation preview (all inks shown when it
has none), so the mask lines up pixel for pixel with the preview raster at
the same scale and region. `CoverageWarning` (`#[non_exhaustive]`):
`TotalAreaCoverage { limit_percent: u16 }` flags a sum of every plate (C, M,
Y, K and each spot) **strictly above** the limit; `RichBlack {
black_start_percent: u16 }` flags K at or above the start with any C, M or
Y of 0.1% or more (a 0% start still needs some K) — spot inks never make
black rich. Ink is read as it lands
on the sheet (tint × page-group alpha after overprint, transparency and
spots); hidden plates count as no ink; every tint compares in tenths of a
percent, rounded. `flags(process, spots)` is the per-pixel rule for a caller
with its own ink values. `CoverageMask { width, height, mask: Vec<u8>
(1 = flagged, row-major), flagged: u64 }`, `is_flagged(x, y)`,
`CoverageMask::from_mask(width, height, mask)` (counts `flagged`). Both types
are defined in the PDF-free `pdfcer-ink` crate and re-exported here; its
`InkCanvas` composites caller-supplied paints into the same planes without a
document (see `crates/pdfcer-ink/README.md`). Edges are not
antialiased. Several rules: `coverage_warning_masks(.., &[CoverageWarning])
-> Result<Vec<CoverageMask>, RenderError>` returns one mask per rule in order,
equal to the single-rule call, from **one render per three rules** (an empty
slice renders nothing). CLI: `pdfcer coverage-warning FILE [--tac P]
[--rich-black P]` (at least one; both share a render) `[--page N] [--scale S]
[--region ...] [--hide-ink NAME]... [-o mask.png]` prints one
`coverage-warning page=N rule=tac:P flagged=.. of=.. percent=..` line per
rule, `--tac` first; `-o` takes one rule only (both → exit 9).

**Page overprint** (`pdfcer_render::page_overprint`, request X080) —
`page_overprint(&view, &page, &RenderOptions) -> Result<PageOverprint,
RenderError>`, or `PageOverprint::from_diagnostics(&Diagnostics)` from a
render the shell already made. `PageOverprint { set, takes_effect }`
(`#[non_exhaustive]`, Default): `set` is Acrobat's "Page has overprint" (a
graphics state with `/OP` or `/op` true was selected, ISO 32000-2 §8.6.7);
`takes_effect` means a paint under overprint left some colorant to the
backdrop that a knockout would erase (Table 149) — `DeviceCMYK` at `/OPM 0`
over process ink alone is set but has no effect. Read `takes_effect` from a
render that simulates overprint; an error means unknown, never "no". CLI:
`pdfcer inspect FILE --overprint`.

**Separation plates** (`pdfcer_render::plates`, request G242) — the page as
one grey plate per ink, what `pdfcer print --separations` prints.
`render_plates(&view, &page, scale, &RenderOptions) -> Result<Plates,
RenderError>`: one render per four inks (a process-only page costs one
render, about the page's own), each plate read off the ink composite with
the others left off. Plates are byte-identical to one render per ink with
the rest hidden, except under supersampled edges, where a plate pixel is the
mean of its fine pixels' greys. `Plates` (`#[non_exhaustive]`) is
`Separated(Vec<Plate>)` — `Plate { ink: String, pixmap: Pixmap }`, process
inks then spots in plane order — or `Composite(Pixmap)` when the colorant
buffer was refused for memory (the ordinary colour render, unlabelled;
disclose it). A plate is opaque grey: `to_plate_grey(&mut rgba)` composites
premultiplied RGBA over white and keeps the darkest channel, so 100% ink is
black (an approximation of density; say so). Each plate carries its ink
name in 6 pt Helvetica at its foot: right-aligned inside the trim's right
edge when the trim sits ≥ 10 pt above the crop box (clear of printer's
marks), else lower left.

**Before/after visual diff** (`pdfcer_render`). `visual_diff(before, after,
&VisualDiffOptions) -> Result<Vec<Result<PageDiff, VisualDiffError>>,
PageTreeError>` renders each page of both documents with the same scale and
`RenderOptions` and scores it. There is one entry per page of the longer
document. `VisualDiffOptions` defaults to `scale` 1.0, `threshold` 8 and
default render options; set them with `with_scale` and `with_threshold`.
`with_threads` (default 1) is §7.3f.
`PageDiff` holds:

- `ssim`: BT.601 luma SSIM, where 1.0 is identical. It is
  `pdfcer_core::optimize::structural_similarity`, the same measure as
  `image(ssim=)`.
- `max_delta`: the largest R/G/B change, 0–255.
- `changed_pixels`: pixels where any channel moved past `threshold`.
- `pixels`.
- `changed_region: Option<ChangedRegion { x, y, width, height }>`: in pixels,
  with a top-left origin.
- `changed()`.

`VisualDiffError` is one of `MissingPage { side }`,
`Render { side, source }` or `SizeChanged { before, after }`.
`diff_rendered(&RenderedPage, &RenderedPage, threshold)` compares two renders
you already hold. `diff_heatmap(..) -> Pixmap` draws the after render washed
to grey, with changed pixels in red, more opaque for larger changes. It
assumes opaque, white-backed renders, which is the default.

★ **What the UI must disclose:** the result is a measurement of on-screen
change at one resolution. Damage finer than a pixel at that scale is not
seen.

CLI: `optimize --visual-diff` (also with `--dry-run`),
`--visual-diff-dpi N` (default 72), `--visual-diff-threshold LEVELS` and
`--visual-diff-dir DIR`. `--visual-diff-dir` writes `page-NNNN.png` per
changed page and implies `--visual-diff`. The report gains a "visual diff"
section, and `--json` gains `visual_diff`.

**Remove white margins** (`pdfcer_render`, `Pass 698.0`).
`white_margin_crop(&DocumentView, &Page, margin_pt: f64) ->
Result<Option<WhiteMarginCrop>, WhiteMarginError>` renders one page's crop box
at `WHITE_MARGIN_SCALE` (2 px/pt, 144 dpi) with default `RenderOptions`, so
annotation appearances count as content. A pixel is paper when R, G and B are
all ≥ `WHITE_MARGIN_THRESHOLD` (250).

- **Return:** `WhiteMarginCrop { content, crop }`, both in default user space,
  already mapped back through `/Rotate`. `content` is the box around every
  non-paper pixel, one pixel wider on each side. `crop` is `content` grown by
  `margin_pt` and clipped to the page's current crop box: the rectangle to
  pass to `set_page_boxes` as `CropBoxEdit::Set`.
- **`Ok(None)`:** the page paints only paper. Leave that page's box alone and
  count it as blank.
- **Errors:** `WhiteMarginError::BadMargin(f64)` for a negative or non-finite
  margin, and `WhiteMarginError::Render(RenderError)`.
- **Per page:** call once per page in the Odd/Even/range scope, then make one
  `set_page_boxes` call with all the edits (one undo entry).
- It lives in `pdfcer_render`, not on `EditSession`, because `pdfcer-core`
  cannot render. Pass it `session.view()`.

★ **What the UI must disclose** (rule 4, the box is inferred): how many pages
were blank and left uncropped, and these limits:

- the box is accurate to one render pixel (half a point);
- a near-white background darker than 250 (a grey scan, a tinted page) counts
  as content, so such a page may not shrink;
- only the current crop box is searched, so the result never grows the
  visible region.

CLI: `set-crop-box --remove-white-margins [--margin PT]` calls this function.
It prints the found and the set rectangle per page, plus `detected=` and
`blank=`.

**Visual comparison with page matching (`Pass 645.2`)** (`pdfcer_render`).
`visual_compare(old, new, &VisualCompareOptions) -> Result<VisualCompareReport,
VisualCompareError>` compares two *different* documents by appearance; both
are only read. Unlike `visual_diff` it pairs pages first and reports tight
regions, not one bounding box.

- **Page matching:** each page is rendered to a 128 px thumbnail and reduced
  to a 32-cell-wide ink grid. Similarity (0-1) is the grids' correlation
  times the aspect-ratio ratio; a near-flat page (blank, a scan's paper) is
  compared by ink overlap instead. Pairs at or above `match_threshold` are
  aligned in order (a pair must score within 0.1 of both pages' best, so a
  weak in-order pair loses to an obvious move); leftovers clearing the
  threshold pair as moved. A `mapping` replaces all of this.
- **Regions:** each pair is rendered at `scale`; pixels whose R/G/B moved more
  than `threshold` are grouped when within `merge_gap` points, and groups
  under `min_pixels` dropped. Pages of different size are compared anchored
  top-left, white beyond the smaller page (decision 200).
- `VisualCompareOptions` (`#[non_exhaustive]`, `Default`): `with_scale`
  (1.5 = 108 dpi), `with_threshold` (48), `with_merge_gap` (6.0 pt),
  `with_min_pixels` (6), `with_match_threshold` (0.5), `with_pages(old, new)`
  (0-based `Option<Vec<usize>>` each), `with_mapping(Vec<(old, new)>)`
  (0-based; unlisted pages are inserted/deleted), `with_threads` (default 1,
  §7.3f).
- `VisualCompareReport`: `pairs: Vec<PagePair>` in new-page order (a
  deleted page placed where it fell out), the settings used, and
  `matched_automatically`; `region_count()`, `nothing_matched()` (no pair at
  all: the rows mean "no match found", not "every page changed").
- `PagePair { old, new: Option<usize>, how: PageMatch, similarity:
  Option<f64>, size_differs, regions: Vec<VisualRegion>, error:
  Option<String> }`. `PageMatch`: `InOrder`, `Moved`, `Mapped`, `Inserted`,
  `Deleted`. `VisualRegion { pixels: ChangedRegion, rect: Rect,
  changed_pixels }` — `rect` in the NEW page's default user space, clipped
  to its crop box, ready for `compare::mark_regions`. A pair that fails to
  render keeps going with `error` set.
- `VisualCompareError`: `Pages { side, source }`, `NoSuchPage { side, index,
  count }`, `Signature { side, index, source }`.
- **Words and marks, shared by every front end:**
  `VisualCompareReport::summary_note() -> String` is the paragraph for the
  marked result's summary page (pass it to `ResultOptions::with_summary_note`);
  `region_marks(&new) -> Vec<RegionMark>` is a cloud per changed region of a
  paired page and a frame on each inserted page's crop box (note
  `INSERTED_PAGE_NOTE`), for `compare::mark_regions` / `mark_comparison`; a
  deleted page gets none. `settings_text()` and `PagePair::match_text()`
  (`old p2 moved to new p3`, 1-based) are the clauses both are built from.

★ **What the UI must disclose:** the settings (dpi, tolerance, merge gap,
minimum region, match threshold or "paired by mapping"), every non-in-order
pairing with its similarity, size-differs pairs, and `nothing_matched()`.
`summary_note()` states all but the similarities and size differences.
No OCR: a scan pair is compared as pixels.

CLI: `compare OLD NEW --visual` (with `--dpi`, `--tolerance`, `--min-region`,
`--match-threshold`, `--map 1=1,2=3`); `--json` gains `visual`; `--output`
adds the region marks.

**Compatibility target** (`pdfcer_core::optimize`). `features_used(&Document)
-> Vec<FeatureUse>` lists every version-dependent feature a document uses, in
`VersionFeature` order: `Transparency` (1.4: `/SMask` not `/None`, `/CA` or
`/ca` below 1, a `/BM` other than `Normal`/`Compatible`, `/S /Transparency`,
`/SMaskInData` non-zero), `Jbig2` (1.4), `Jpx`, `OptionalContent` (the
catalog's `/OCProperties`), `ObjectStreams` (compressed objects),
`CrossReferenceStreams` (an xref-stream or hybrid file; all 1.5) and `Brotli`
(2.0). Each object's own dictionary is scanned through direct dictionaries
and arrays six levels down; references are not followed. `FeatureUse {
feature, objects, example: Option<ObjId> }` (`example` the lowest object, `None`
for document-level features), `above(target)`. `VersionFeature::introduced()`,
`label()`, `Display` `label (PDF x.y)`. Detection only: run it on the saved
result against `OptimizeSettings::compatibility` to say what stays above the
target.

★ **What the UI must disclose:** features above the target are kept, not
removed, and the declared version is not lowered; transparency is reported,
never flattened.

CLI: `optimize --compat 1.3|1.4|1.5|1.6|1.7|2.0|retain` (`retain` = the
input's effective version). The report gains `compatibility:` lines (target,
each feature with its object count and an example, which are above, and the
declared version), and `--json` gains `compatibility` (`null` without the
flag): `{target, declared, features: [{feature, introduced, objects,
example, above}], above, floor}`.

**Version floor** (`pdfcer_core::optimize`). `version_floor(&Document) ->
VersionFloor` (and `version_floor_with(&Document, FloorOptions)`) is the
lowest version the content needs, from a full scan: every key, name value,
flag and content-stream construct the version-introduced catalogue marks as
1.4 or later, each judged in the context it is reached in (the same key can
be 1.4 in one dictionary and 2.0 in another). `VersionFloor { floor,
requirements: Vec<Requirement>, structural, unprovable, icc_profiles }`:
`floor` is at least 1.3 and can exceed the declared version;
`requirements` are highest first, `Requirement { version, construct, objects,
example: Option<ObjId> }` with `Display` `PDF x.y: construct (n object(s),
e.g. N G R)`; `structural` lists object streams, cross-reference streams and
the catalog `/Version`, which a full rewrite can drop and which do not raise
`floor`; `unprovable` (`Unprovable::{UnreadableContent, UnreadableFont,
UnreadableProfile}(ObjId)`) non-empty means `floor` is a lower bound only
(`proven()`). `FloorOptions::default().with_icc(IccVersionGate)`:
`Permissive` (default) lists each embedded ICC profile's header version in
`icc_profiles` (`IccProfile { object, major, minor, strict:
Option<PdfVersion> }`) and raises nothing; `Strict` lets it raise `floor`
(2.0–2.1 → 1.3, 2.2–2.3 → 1.4, 2.4 and 4.0 → 1.5, 4.1 → 1.6, 4.2 → 1.7, 4.3 →
2.0, later → nothing). A structure type newer than the document is not a
requirement: an older reader treats it as nonstandard. Report-only; the
declared version is never changed by it (see *Lower the version*).

★ **What the UI must disclose:** whether `floor` is proven, and that the
report alone does not lower the document.

CLI: with `--compat`, the report adds `compatibility: the content needs PDF
x.y` (`at least (n stream(s) could not be read)` when unproven), up to eight
`needs` lines at that version, and one line per ICC profile version;
`--strict-icc` selects `Strict`. `--json`'s `compatibility.floor` is
`{version, proven, unreadable, needs: [{construct, version, objects,
example}], icc_profiles: [{object, version, strict}]}`.

**Lower the version** (`pdfcer_core::optimize`). `lower_version(bytes:
Vec<u8>, target: PdfVersion, &LowerOptions, &SaveOptions) ->
Result<LoweredVersion, LowerError>` makes the file declare `target`. Opt-in
(ISO 32000-2 Annex I.2: a writer should not move a document to an older
version unasked). Refusals, in order, nothing written: `Encrypted`;
`NotLower { target, declared }` (target not below the effective declared
version); `Signed { signatures }` unless `LowerOptions::with_allow_signed`
(the header is inside every byte range, so every signature breaks);
`Unproven { floor, unreadable }`; `BelowFloor { target, floor, needs }`
(`needs` is the highest requirement's construct). Also `Load`, `Write`, and
`Verify { target, reason }` when the result does not reload declaring
`target`. Route (`LowerRoute`, `Display`): `InPlace` patches the header's
`M.N` digits in place (same length, no offset moves) and removes a catalog
`/Version` (§7.7.2) by an incremental update; `Rebuilt(RebuildReport)` when
the target is below 1.5 and the file uses object or cross-reference streams
(or is hybrid), or the header token is not exactly `d.d` — a full rebuild
with a classic table that **renumbers objects**. `LoweredVersion { bytes,
from, to, catalog_version_removed, route, floor }`.
`writer::rebuild_declaring(doc, &RebuildOptions, &SaveOptions, version)` is
`rebuild` with a chosen header version.

★ **What the UI must disclose:** from → to, the route (a rebuild
renumbers objects), and a removed catalog `/Version`.

CLI: `--compat VERSION --lower-version` (requires `--compat`) lowers the
optimized result, or the input when no rewrite was kept; the file is written
even when not smaller. Report line `version: lowered to PDF x.y: <route>[,
catalog /Version removed]`, and the compatibility clause reads `the declared
version was lowered from A to B`. `--json` `compatibility.lowered` is
`{from, to, catalog_version_removed, route}` or `null`. A refusal prints
`pdfcer: optimize: --lower-version: <reason>` and exits 9; signed files
proceed with `--invalidate-signatures`.

`stroke_display: StrokeDisplay` sets line weights. It takes one of three
values:

- `Actual` is the default.
- `Hairline` caps every stroke at one device pixel. It is for a canvas.
- `Fixed { device_px }` sets every stroke to exactly `device_px` device
  pixels, thinner and thicker alike. It is for print; convert millimetres
  with `mm / 25.4 × dpi`.

A non-finite or non-positive `device_px` renders as `Actual`. Each changed
stroke is counted: `Hairline` counts into `Diagnostics::strokes_hairlined`,
and `Fixed` into `strokes_width_fixed`. The enum is `#[non_exhaustive]`.

`text_stroke_width: TextStrokeWidth` (`with_text_stroke_width`, `const fn`,
`#[must_use]`; carried as `RenderPolicy::text_stroke_width`) decides how a
stroked glyph outline (render modes 1, 2, 5, 6, §9.3.6) thinner than one
device pixel is drawn. `TrueWidth` (the default) draws it at its real
width with edge coverage as shape (§11.3.7.2 NOTE 1): under
`EdgeAntialiasing::On` the rasteriser resolves an edge to 1/4 px, so ink is
exact on that grid and unbiased over placement; the bilevel rasters keep one
of their own pixels (`Off`: one output pixel, the same as the floor;
`Supersampled`: one fine pixel, 1/4 output pixel). `OnePixelFloor` raises
every outline to one device pixel, the path-stroke floor; it is
byte-identical to the renderer before the option existed. Path strokes,
including those inside Type 3 glyph procedures, keep the floor under both;
`0 w` is one device pixel under both (§8.4.3.2). Composes with
`stroke_display`: `Hairline` caps, `Fixed` sets, after this choice. Every
paint route reads it (direct, overprint, non-separable blend, pattern
stroke, knockout and ink canvases, forms, annotation appearances, a
recorded display list and the GPU scene, which carry the resolved width).
The enum is `#[non_exhaustive]`, `Copy + Eq + Hash + Default`. Settings
key `text_stroke_width` (see the saved raster choices below). CLI:
`--text-stroke-width true-width|one-pixel-floor` on `render-page` and
`export-image`.

`image_edges: ImageEdges` (`with_image_edges`, `const fn`, `#[must_use]`;
carried as `RenderPolicy::image_edges`) decides where an axis-aligned
image's or stencil mask's edges land (§8.9.4: the image fills the unit
square mapped by the CTM). `Snapped` (the default, and what every surveyed
reader does) rounds each edge to the nearest device-pixel boundary and keeps
at least one pixel, so images that abut at sub-pixel positions tile solid
instead of washing out to half coverage at each seam. `Antialiased` keeps
the unit square's exact edges with partial coverage; it is byte-identical to
the renderer before the option existed. A rotated or skewed image is
antialiased under both. Under `EdgeAntialiasing::Off` and `Supersampled`
image edges are already sampled hard, so there `Snapped` changes only an
image covering no pixel centre: it keeps one pixel instead of vanishing.
Vector export (SVG/PDF recorders) never snaps. The enum is
`#[non_exhaustive]`, `Copy + Eq + Hash + Default`. Settings key
`image_edges`. CLI: `--image-edges snapped|antialiased` on `render-page`
and `export-image`.

`edge_antialiasing: EdgeAntialiasing` (`with_edge_antialiasing`) is `On`
(the default) or `Off`. `Off` draws shape, clip and image edges hard, so
shapes that touch leave no seam: smoothed edges give each half of a shared
pixel half coverage, and `½ over ½` lets 25 % of the backdrop show. Use
`Off` for print rasters and keep `On` for a screen; the CLI default
`auto` is `Supersampled` below 300 DPI and `Off` from 300 DPI. `Supersampled` is smooth AND seam-free: hard
edges at `SUPERSAMPLE_FACTOR` (4)× the resolution, box-filtered down, at 16×
the cost. The thinnest-stroke floor, sub-pixel culling and the ink probe
stay in output pixels. A sheet whose 4× raster would pass `MAX_PIXMAP_EDGE`
(A1 above ~123 DPI) is drawn in tiles that each fit and assembled: the same
pixels, one interpretation per tile, counted in `Diagnostics::supersample_tiles`
(0 = one pass). Only an output raster past `MAX_PIXMAP_EDGE` is refused. `pixel_factor()` returns 1 or 4. It is a raster setting
only; no export writes it. Detail: `docs/edge-antialiasing.md`.

`sub_pixel_fill: SubPixelFill` (`with_sub_pixel_fill`) is `Touched` (the
default) or `Coverage`. ISO 32000-1 §10.6.4 paints "any pixel whose square
region intersects the shape, no matter how small"; under `Touched` a fill
(not a stroke, glyph, image or export) whose device bounds are under one
output pixel both ways paints the whole pixels those bounds touch, so many
abutting tiny shapes tile solid and a lone dot stays visible. `Coverage`
paints its anti-aliased coverage like any larger fill (abutting dots then
leave about 63% ink). Clips and soft masks still apply to the pixel.
Settings key `sub_pixel_fill`. CLI: `--sub-pixel-fill touched|coverage` on
`render-page` and `export-image`.

`glyph_raster: GlyphRaster` (`with_glyph_raster`) is `Area` (the default),
`Fast` or `Exact`. `Fast` rasterises each glyph once per face, glyph id, device-space
linear transform, edge mode and quarter-pixel position, and stamps that
coverage mask for every repeat: a glyph can sit up to 1/8 px from where
`Exact` puts it and edge pixels can differ by a few levels; widths, layout
and colour do not change. `Exact` fills every outline where it falls and is
the byte-stable choice for golden images and pixel comparisons. `Fast` falls
back to `Exact` per glyph for stroke, clip and invisible render modes,
pattern paints, soft masks, non-Normal blend modes, overprint, knockout and
ink (CMYK) canvases, banded rasters and glyphs larger than 256 px. A
`record_page` display list replays glyphs in the mode it was recorded with:
under `Fast` each stamped glyph is recorded with its face, glyph id and
device transform (`Op::Fill::glyph`, a hidden `GlyphStamp`; writers ignore
it) and replay stamps it from the same cache, so a replayed region, row band
or poster tile is byte-identical to the same window of a direct `Fast`
render and repeated pans reuse the masks. The recording holds its faces, so
a mask key cannot be reused by another font while the list lives; an edit
that changes a font gives a new face and new keys. `DisplayList::gpu_scene`
draws glyph outlines, so it matches an `Exact` recording's replay: record
with `Exact` where the CPU fallback must equal the card. Stamped glyphs are
counted in `Diagnostics::glyphs_from_mask_cache` (0 under `Exact`). The mask
cache is per thread and capped at 16 MiB; a mask depends only on its key, so
a render never depends on what was rendered before it. The enum is
`#[non_exhaustive]`. `Area` is `Fast` with each antialiased mask rasterised
by the dependency-free `pdfcer-coverage` crate (`Accumulator`: `begin`,
`move_to` / `line_to` / `quad_to` / `cubic_to` / `close`, `finish`; a mask
byte is the rounded exact area of its pixel the outline covers, nonzero
winding, curves flattened to `DEFAULT_TOLERANCE`) instead of `tiny-skia`'s
fill: same key plus the rasteriser, same cache, fallbacks, replay and
`glyphs_from_mask_cache` count, edge pixels about 10 of 255 levels from
`Fast` on average; an outline the rasteriser refuses (a non-finite or
out-of-range coordinate) is filled exactly, and hard-edged masks
(`EdgeAntialiasing::Off` and `Supersampled`, so the CLI's default
`--edge-antialiasing auto`) are `Fast`'s, pixel for pixel.
CLI: `render-page` and `export-image` take `--glyph-raster fast|area|exact`
and `--exact-glyphs` (the same as `--glyph-raster exact`; the two conflict);
`render-page` prints `glyphs_from_mask_cache=`. Settings key `glyph_raster`.

`unregistered_group: UnregisteredGroup` (`with_unregistered_group`;
`#[non_exhaustive]`, `Copy + Eq + Hash + Default`) decides whether a
content-stream `/OC /name BDC … EMC` section whose group `/OCProperties
/OCGs` does not list is optional content. `Evaluate` (the default, ISO
32000-1 §8.11.3.2: no registration condition) hides it when the group is
OFF — in `/D /OFF` or in a `LayerVisibility` override. `Ignore` (ISO 32000-2
§8.11.3.2, which makes a listed group a condition) always shows it. Nothing
else reads the field: a membership dictionary, an `/OC` entry on an
annotation, image or form (§8.11.3.3), and the editing verbs' hidden-object
questions (`is_hidden_under`, layer delete and merge) evaluate under either
value. CLI: `render-page`, `export-image` take `--unregistered-group
evaluate|ignore`. Settings key `unregistered_group`.

`LayerVisibility` override groups are tested as `optional_content_default_off`
tests the document's own set: each named group also hides the object its
reference chain ends at (`group_id`), so an override naming `7 0 obj 5 0 R
endobj` hides content reaching group 5 directly or through any other alias.
`LayerVisibility::is_hidden` stays plain membership.

**Saved raster choices.** `pdfcer_settings::RasterChoiceSettings` (field
`Settings::raster_choices`; `#[non_exhaustive]`, `Copy + Eq + Hash + Default`) stores five renderer choices in the settings file, one `key = value`
line each:

| key (`RASTER_CHOICE_KEYS` order) | values | `RenderOptions` field |
|---|---|---|
| `image_edges` | `snapped`, `antialiased` | `image_edges` |
| `text_stroke_width` | `true_width`, `one_pixel_floor` | `text_stroke_width` |
| `sub_pixel_fill` | `touched`, `coverage` | `sub_pixel_fill` |
| `glyph_raster` | `fast`, `area`, `exact` | `glyph_raster` |
| `unregistered_group` | `evaluate`, `ignore` | `unregistered_group` |

Every key also takes `default`, which is what an absent key means: the
renderer's own default (`Default::default()` of the enum, never a copy kept
in the settings crate). Values are read case-insensitively with `-` for `_`.
`get(key) -> Option<&'static str>` (`None` = default), `set(key, value) ->
Result<(), RasterChoiceError>`, `iter()`, `is_default()`.
`parse_raster_choice(key, value) -> Result<Option<&'static str>,
RasterChoiceError>` and `raster_choice_values(key) -> Option<&'static
[&'static str]>` are the same reading by name. `RasterChoiceError`
(`#[non_exhaustive]`): `UnknownKey { key }` and `UnknownValue { key, value,
accepted }`, whose message names the key and every value it takes. Loading a
file never fails: a line with an unknown value is reported as
`SettingNote::BadValue` with its line number and the key keeps its default.

`RenderOptions::with_raster_choices(&RasterChoiceSettings) -> RenderOptions`
(`#[must_use]`) is the one place the saved tokens become the enums: a saved
value sets its field, a key at `default` leaves the field as it was. Call it
before applying a run's own overrides; `pdfcer` does, and a shell should
rather than matching the tokens itself.

Scope: renderer policy, so the keys reach every raster a shell draws from a
page through a `RenderOptions` it built with `with_raster_choices`, and no
vector export (the SVG, PDF and EMF recorders do not rasterise). In `pdfcer`:

- `render-page`, `export-image`: saved value, overridden by the run's
  `--image-edges`, `--text-stroke-width`, `--sub-pixel-fill`, `--glyph-raster`
  (or `--exact-glyphs`), `--unregistered-group`.
- `copy-page`, and `print` where it rasterises (Windows): saved value; these
  take no per-run flag for the five choices.
- Not reached, drawn with the renderer's defaults: the rasters `ocr`,
  `inspect-ink` and the edit verbs' internal page probes make to measure a
  page, `xfa-page` / XFA PNG pages, and a poster's tile labels.

When a saved value other than the default is in force for a run, `pdfcer`
prints one stderr line, `pdfcer: note: saved raster choices in force: KEY
VALUE, ...`; a value the run's flag overrides is not listed. `pdfcer
raster-choices` shows the five keys with their saved and effective values;
`pdfcer raster-choices set KEY VALUE` saves one (`default` clears it) and
refuses an unknown key or value with `RasterChoiceError`'s message.

Embedded fonts are kept across pages and documents on one thread (64 fonts,
64 MiB of program bytes), keyed on a digest of the font dictionary and every
object and raw stream it reaches, so a page turn reuses parsed programs and
outlines and an edited font is never served stale. It changes no pixel.

`preserve_calibrated_cmyk: bool` (`with_preserve_calibrated_cmyk`, default
`false`) keeps an `ICCBased` N = 4 colour's numbers as the ink when the page
composites in ink (a CMYK page group or output intent), instead of
converting them from their own profile to the output intent
(ISO 32000-2 §8.6.5.5). A print-shop "preserve CMYK numbers" policy: 100 %
magenta stays 100 % magenta. Fills, strokes and images alike; other spaces
and RGB compositing are unaffected. Without it, an `N = 4` colour on the
screen route (an additive page, the EMF export, the print metafile) is shown
as the output-intent CMYK its profile converts to, so screen and ink agree;
an embedded profile icccer cannot model falls back to `/Alternate` and is
counted in `Diagnostics::icc_profiles_unmodelled`, which is the sum of four
per-reason counts, one per `pdfcer_render::icc::IccUnmodelled` variant
(`#[non_exhaustive]`): `icc_profiles_unparsed` (`SourceUnparsed`: the
profile does not parse), `icc_output_intent_unparsed` (`DestinationUnparsed`:
the output intent's profile does not parse), `icc_profiles_without_chain`
(`NoChain`: it parses but no transform can be built) and
`icc_profiles_probe_refused` (`ProbeRefused`: `/N` disagrees with the
profile). Each distinct profile counts once, under the first reason it was
refused for. Persisted as
`Settings::preserve_calibrated_cmyk` (`settings.toml` key
`preserve_calibrated_cmyk`, default `false`); the CLI flag turns it on for one
run and never turns off a setting that asked for it.

`AnnotationScope` (`annot.rs`) is the comments-and-forms filter:

| Acrobat's name | variant | paints |
|---|---|---|
| Document | `Document` | page content + non-markup annotations |
| Document and Markups | `DocumentAndMarkups` (**`RenderOptions` default**) | page content + every annotation |
| Document and Stamps | `DocumentAndStamps` | page content + non-markup + `/Stamp` **only** |
| Form fields only | `FormFieldsOnly` | `/Widget` appearances, **no page content at all** |
| (pdfcer's own) | `ContentOnly` | page content, no annotations |

### 7.3a The CMYK compositing ceiling — READ it before you size a raster

**Added `Pass 132.0`, at the request of the shell that hit it.** This is the
one render input whose correct value is a function of *your* viewport and
*your* memory tolerance, and it is the reason a page can come back with
different colours at different zooms.

**The mechanism.** A page whose group declares a subtractive blending space
(§11.4.7 — `/Group /CS /DeviceCMYK`, `Separation`, `DeviceN`, or a
four-component `ICCBased`) is composited in a four-colorant buffer at
**`CMYK_BYTES_PER_PIXEL` = 20 bytes per pixel**. Above a ceiling the page
composites in sRGB instead and **says so** (`cmyk_buffer_refused`). Both
rasters are of the same page; only one of them ran §11.3.4's complement, and
the difference on transparency patches measured up to **16 levels of 255**.

**Past the ceiling the raster is BANDED, not degraded** (`Pass 700.0`): the
page is rendered in horizontal row bands that each fit the ceiling and
stitched, so it still composites in ink, at the cost of re-interpreting the
page once per band. `Diagnostics::cmyk_bands` is the band count (0 = one
pass). The sRGB fallback (`cmyk_buffer_refused`) now happens only when not
even one row fits. `will_composite_in_cmyk` still answers "fits in ONE
pass", so a tier switch built on it keeps its speed meaning.

**Four public items, and you want the third:**

| item | answers |
|---|---|
| `CMYK_BYTES_PER_PIXEL` | the cost per pixel (20) |
| `DEFAULT_MAX_CMYK_BUFFER_BYTES` | the built-in ceiling (256 MiB) |
| `max_cmyk_composite_pixels(max_bytes: Option<usize>) -> u64` | how many pixels fit |
| **`will_composite_in_cmyk(w: u32, h: u32, max_bytes: Option<usize>) -> bool`** | **"will this raster have exact colours?"** |

`max_bytes: None` means the default, so all four take
`Settings::max_cmyk_buffer_bytes` **verbatim** — there is nothing for a
caller to resolve.

**Whether the page asks for ink at all** is the other half, and needs no
pixels: `page_composites_in_ink(&view, &page, &options) -> PageInk { composites_in_ink, source: BlendSpaceFrom }`
(`source.token()` = `page_group` / `device_native` / `output_intent`). Pass
the same `RenderOptions` the render will use — `page_blend_space_source`
can change the answer. `output_intent` is an inference: disclose it. CLI:
`pdfcer inspect FILE --ink [--pages ..]`.

**Black point compensation**: `RenderOptions::with_black_point_compensation(on)`,
fed from `Settings::black_point_compensation` (default `true`). It applies to
ICC conversions where the file leaves it open (no `/UseBlackPtComp`, or
`/Default`; ISO 32000-2 §8.6.5.9); a file's `/ON` or `/OFF` wins, and absolute
colorimetric never compensates. Off reproduces the colorimetric conversion,
which lifts a dark RGB image above the CMYK vectors beside it.

**Do not hardcode 13,421,772.** The predicate exists so the 20-B/px
arithmetic stays on this side of the crate boundary; a copy of a measured
limit is a copy that rots the next time the buffer's element type changes.
`the_operator_s_ceiling_decides_the_path_and_the_predicate_agrees`
(`crates/pdfcer-render/tests/transparency_is_disclosed.rs`) is what pins the
predicate to the renderer.

**★ Your render tier should end at this ceiling, not at `MAX_PIXMAP_EDGE`.**
Those are two different bounds and the gap between them is very nearly a
factor of four on A4 (3.76×) — a whole-page raster is *permitted* up to
**1946 %** zoom (where
`MAX_PIXMAP_EDGE` bites on an 842 pt edge) and stops compositing in ink at
about **518 %**. Every raster in between comes back with approximate
colours.

**★ And moving the switch down is NOT sufficient on a large display.** With
50 % overscan a region raster needs ~110 MB at 1600×900, **~281 MB at
2560×1440** and **~633 MB at 3840×2160** — so on a 1440p monitor the region
path already exceeds the default ceiling. The ceiling has to grow with the
display *as well*.

**SETTING it.** `RenderOptions::with_max_cmyk_buffer_bytes(Option<usize>)`,
whose value should come from `pdfcer_settings::Settings::max_cmyk_buffer_bytes`
— it rides the existing preset machinery and the settings file, and
`parse_byte_size` / `format_byte_size` (both `pub` in
`pdfcer_settings`) are the **same** vocabulary the file uses, so a
settings window and `settings.txt` accept and show identical strings
(`default`, `256mib`, `1.5gb`, a bare byte count; `mb` and `mib` both mean
1,048,576 here).

**It is deliberately UNCAPPED**, on the operator's own ruling — the same one
that governs `max_zoom_percent`. `ARCHITECTURE.md` §10's no-unbounded-
allocation rule is about **untrusted input**, and a page's dimensions are
untrusted input while a number the operator typed is not. A ceiling the
machine cannot honour is **not a crash**: the allocation is attempted
fallibly and refuses down the same disclosed path. So a settings window
offers it with **no guard and no preflight** — state the cost, do not
prevent the choice.

**The cost, measured**, for whatever your settings UI says: 20 B/px, and
compositing in ink ran roughly **50 % slower** than compositing on screen at
the same pixel count (1.47 s / 1.39 s against 1.04 s / 0.85 s at the
boundary). Whole-page A4 (595 × 842 pt) wants **~641 MB at 800 %**, **~1.44 GB
at 1200 %** and **~3.8 GB** at the end of the `MAX_PIXMAP_EDGE` tier; a square
16,384² raster, **~5.4 GB**.

*(Your request's table gave 576 MB / 1.26 GB / 3.77 GB, the ceiling at 534 %
and the tier's end at 2071 %. Those are correct for the **596 × 791 pt** page
you bisected on, which was labelled A4 and is not — and ours repeated the
error for a day, which is how it propagated. The figures above are real A4.)*

**★ AND THE CEILING BOUNDS ONE BUFFER, NOT THE RENDER.** Every buffer on a
page is page-sized, and a page can hold several at once: the page buffer,
plus a transparency group's child, plus the retained spare a sibling group
reuses, plus — for a **knockout** group — a full copy of its initial
backdrop. So peak resident memory is a small multiple of the ceiling, up to
about **4×** on a page with a knockout group, and a ceiling that admits one
large page is not a ceiling that admits one large *allocation*. Size a
settings UI's advice accordingly: the honest sentence is *"up to about four
times this on a page with nested transparency"*, not *"this much."*

**Key on `cmyk_buffer_refused`, not `blends_in_wrong_space`.** The second is
zero on a page whose transparency happens to fall outside the rendered
region, so a status line keyed on it goes quiet exactly where the operator
scrolled away from the affected patch. The first says *the correct buffer was
not available*, which is a property of the raster.

### 7.3a2 Divergence counters — every way the raster differs from the file

`Diagnostics::divergences(&self) -> impl Iterator<Item = (&'static str, u64)>`
yields every DIVERGENCE counter, zero values included, keyed as `pdfcer
render`'s metrics line prints it (`overprint_refused`, `color.patterns_unpainted`,
`shading.refused`, …). `Diagnostics::DIVERGENCE_KEYS: [&str; 17]` is the same
list in the same order. A non-zero value means part of the page was painted
differently from what the document asks. Walk the iterator rather than naming
fields: a counter added later appears without a code change. A unit test in
`pdfcer-render` holds the list equal to the CLI metrics table's DIVERGENCE rows.

```rust
for (key, n) in rendered.diagnostics.divergences().filter(|(_, n)| *n > 0) {
    println!("{key}={n}");
}
```

**`content_truncated`** counts nested content streams left out because
the page's work budget was spent (`pdfcer_render::page_budget`):
`MAX_NESTED_WORK` (2^30 work units: one per decoded content byte plus
`NESTED_STREAM_WORK`, 4096, per stream, about 25 s) spent by streams at
XObject nesting depth 2 or deeper (an operator-set `max_nested_paints`
also counts those streams; it has no default),
and `MAX_PAGE_CONTENT` (512 MiB) of decoded content held at once by the
streams on the stack. Depths 0 and 1 are free. It also counts each
fill, stroke, glyph, `sh` or image skipped once the page has painted past
`REDUCED_COVERAGE_FACTOR` (4) times its coverage ceiling: the device area
each paint can reach, summed over the render, against `COVERAGE_PER_CANVAS`
(256) canvases or `MIN_COVERAGE` (2^33 pixels), whichever is larger.
Between the ceiling and that hard ceiling a fill, stroke, glyph, `sh` or
image is still drawn, without edge anti-aliasing, and counted in
**`content_approximated`** instead. A translucent or blended paint (a
constant alpha below 1, or a blend mode other than `Normal`) is charged
`BLENDED_PAINT_WEIGHT` (16) pixels per pixel, since compositing costs about
14 times an opaque overwrite. A mesh shading (types 4 to 7) is charged
per triangle as it rasterises: `MESH_TRIANGLE_COST` (16) plus the pixels
of the triangle's device bounds, each weighted `MESH_PIXEL_WEIGHT` (48),
and a patch its subdivision grid points before evaluation. Past the
ceiling itself (meshes have no cheaper drawing) the rest of that mesh is
left undrawn and the mesh counts once. A
stroke is charged no more than its length times its width; a clip-only
path (`n`) and hidden content are not charged. All of these are
constants, not `RenderOptions` settings. Each soft-mask build charges its
canvas-sized buffer to the same ceiling, and is refused past the ceiling
itself. A glyph whose charstring work passes 1 MiB (each CFF subroutine
body counted per call; every glyph of a Type 1 font whose subroutines
expand past that) is drawn as a hollow `.notdef` box, half an em wide, and
counted in `content_approximated`. A non-zero value on a hostile file is the bound
working; the raster is missing that content and should say so. The reason
is in `sample_ops`, which `pdfcer render` prints as its render notes.

A dash pattern whose device period is under half a pixel is painted solid at
its ink fraction (stroke alpha times on-length over period, a round or
square cap adding the line width per dash). It is not a divergence counter:
the averaged grey is what the unresolvable dashes render as. It is noted in
`sample_ops`.

### 7.3b The ink probe — what is in the colorant buffer, before it stops existing

**Added `Pass 174.0`.** `RenderOptions::with_ink_probe(x, y)` (device pixels,
origin **top-left**) fills `Diagnostics::ink_probe: Option<InkProbe>`. It
changes no pixel of the output and costs nothing when unset.

```rust
use pdfcer_render::{InkProbeSource, RenderOptions};

let options = RenderOptions::default().with_ink_probe(612, 440);
let page = pdfcer_render::render_page_with_view(&doc.view(), &page, 2.0, &options)?;
if let Some(p) = page.diagnostics.ink_probe {
    match p.source {
        InkProbeSource::CmykBuffer => println!("ink {:?} alpha {:?}", p.cmyk, p.alpha),
        InkProbeSource::ScreenSrgb => println!("no ink: composited on screen"),
        InkProbeSource::OutOfRange => println!("outside the raster"),
        _ => {}
    }
}
```

**What it answers that a PNG cannot.** A raster is sRGB — the *output* of the
colour pipeline — so every question about what happened *inside* the pipeline
is unanswerable from it, and two very different colorant states flatten to the
same triple. A page destined for ink is composited in a four-colorant buffer
and converted to sRGB at the very end; the probe reads that buffer
**immediately before the conversion**, which splits a colour error into the
half that happened while compositing and the half that happened while
converting.

**★ The property that makes it an oracle:** for a **single opaque paint over
an empty page** a correct colorant composite is the **identity on its
operand** — transparent backdrop, alpha 1, Normal blend, nothing to blend
with. So an operand that arrives unchanged and a colour that is still wrong
**convicts the conversion and acquits the compositor**. That is the whole
content of the probe, and `crates/pdfcer-render/tests/ink_probe.rs` pins it.

**When there are no colorant numbers.** `InkProbeSource::ScreenSrgb` — the
page's blending space was additive, or the buffer exceeded
`max_cmyk_buffer_bytes` (§7.3a). `cmyk` and `alpha` are `None`, deliberately:
running the sRGB result backwards through `rgb_to_cmyk` would fill the fields
convincingly with a **different quantity**, a max-GCR reconstruction of the
output rather than a reading of a composite that never happened. Every field
is present in the CLI's line with `-` where there is no value, so *"this page
was never composited in ink"* and *"this pixel has no ink on it"* cannot be
confused.

**Out of range is a report, not a refusal.** The raster's size depends on the
scale, the region and the page's own box, so a coordinate cannot be judged
when it is parsed — and a diagnostic must not destroy the output it was asked
about.

**In the CLI:** `pdfcer render-page --probe-ink X,Y`, which prints one
extra line beside the stable metrics line:

```text
ink-probe: x=200 y=200 source=cmyk-buffer c=0.750 m=0.000 y=1.000 k=0.000 alpha=1.000 srgb=47,181,73
```

It is a **second line, not more keys on the first one**: the metrics line is
`key=<integer>` pairs in a published fixed order, and this payload is four
floats plus a classification that is absent unless asked for.

**★ The same page composited ON SCREEN gives `srgb=47,180,73` for that
operand — one count of blue apart.** That is a property of the compositing
path, not of the conversion: one path converts an 8-bit paint colour, the
other converts `f32` colorants at the very end. **Every `DeviceCMYK` colour
carries that ±1 blue**, so do not read a one-count difference between two
probes, or between pdfcer and another engine, as a disagreement.

*(This block's example read `srgb=24,140,108` until `Pass 174.5`. That is the
**pre-`Pass 165.0` defect value** — so this document, which a consuming
project builds against, was restating the very claim `Pass 174.0` measured
away. Recorded rather than silently corrected: a worked example is a claim,
and a stale one is a wrong claim that reads as an illustration.)*

### 7.3c Banded replay — one page on several threads (`Pass 704.0`, decision 223)

`DisplayList` is `Send + Sync`. `list.replay_rows(list.key(), r0..r1)` replays
device rows `r0..r1` of the raster `replay_region(key, page.crop_box)` would
produce, at full width. The engine starts no threads; the host replays bands
on its own and stacks them top to bottom.

- **Band edges sit on `BAND_ROW_LATTICE` (64) rows**, except the final edge,
  which is the page height. Anything else returns
  `RenderError::BandNotAligned { start, end, lattice }`.
- **Byte-identical only when `list.band_exact()` is `Ok(())`.** Otherwise it
  returns a `BandBlocker` (`Image`, `Gradient`, `LayerMask`, `Shading`): such a page can
  differ from the whole replay by a level or two where a shader samples. In
  that case replay the whole page on one worker. Do not band it and accept
  the difference, because the stitched picture would not match the snapshot
  the CPU route saves.
- `BadRasterSize` is returned for an empty range, a range past the page
  height, or a page with no raster at this scale. `DisplayListStale` is
  returned as for `replay_region`.

Measured (`tools/render-profile --bands`): see `docs/render-region-measurements.md`.

### 7.3d Drawing a page on the graphics card (`Pass 724.4`, decision 223)

Behind the non-default `gpu` feature of `pdfcer-render` (no dependencies;
builds for `wasm32-unknown-unknown`). The engine does not touch a GPU: it
packs the page into one integer texture and hands over two GLSL ES 3.00
shaders; the shell (WebGL2, or any GL ES 3.0 / wgpu-GLSL host) draws them.

- `DisplayList::gpu_scene(&self, key: DisplayListKey, region: PageRect) ->
  Result<GpuScene, GpuRefusal>` — same `key` and `region` contract as
  `replay_region`. `GpuScene { width, height, data: IntTexture }`
  (`#[non_exhaustive]`).
- `DisplayList::gpu_scene_cancellable(&self, key, region, cancel: &RenderCancel)
  -> Result<GpuScene, GpuRefusal>` — the same scene, abandoned within one
  512-op block once `cancel` is cancelled, with `GpuRefusal::Cancelled`: not
  a judgement on the page, so never report it as one. Pass the token the
  recording used.
- `IntTexture { texels: Vec<i32>, width, height, layers }`: upload as an
  `RGBA32I` `TEXTURE_2D_ARRAY` (`texImage3D`, `NEAREST`, no mipmaps).
  `width` is `SCENE_TEXTURE_WIDTH` (2048); `height` is at most
  `SCENE_TEXTURE_ROWS` (2048), and exactly that whenever `layers > 1`;
  at most 16 layers.
- Draw: bind `u_scene` (unit of your choice), set `ivec2 u_origin`, leave
  `uint u_zero` at its default 0 (it keeps image sampling from fusing
  multiplies into adds), draw 3
  vertices with no attributes (`GLSL_ES_300_VERTEX`, `GLSL_ES_300_FRAGMENT`)
  into an `RGBA8` colour attachment, `readPixels(RGBA, UNSIGNED_BYTE)`.
  Rows come back top row first, exactly `replay_region`'s RGBA8 bytes.
- **Tiling.** Framebuffer pixel `(x, y)` is raster pixel `u_origin + (x, y)`.
  A raster larger than `MAX_RENDERBUFFER_SIZE` / `MAX_VIEWPORT_DIMS` is drawn
  as several framebuffers, `u_origin` set per tile; the bytes are identical
  however it is tiled. Splitting one draw into row strips (scissor) keeps
  each submission short on slow or software GPUs.
- **Byte-identical, measured:** scale 1, 300 DPI and 50 MP (8418 x 5953) of
  a CAD drawing, 0 rows different on an Intel Arc (D3D11) and on
  SwiftShader. At 300 DPI: pack ~300 ms on the CPU, upload ~100 ms,
  draw+read ~105-135 ms, against ~600-650 ms for the 8-band CPU replay.
- **Refusals** (`GpuRefusal`, `#[non_exhaustive]`; replay on the CPU and
  show the reason off-canvas): `Render(RenderError)` (anything
  `replay_region` refuses), `Image` (bicubic sampling, an inverse image
  transform that is not finite or has a coefficient below `1e-30`, or
  bilinear samples beyond 2^24 image pixels), `Shading` (only an export recording's gradient brush; snapshot shadings are drawn), `Transparency` (a soft
  mask, a non-separable or colour-dodge/burn/soft-light blend mode, an
  image under any blend mode but Normal, groups nested past 8), `Curves`, `TooMuchData { texels }`, and `Cancelled` (from `gpu_scene_cancellable` only).
  A refusal is for the whole page: never mix GPU and CPU paints on one
  raster.
- What is drawn today: solid fills and strokes (any opacity, anti-aliased
  or not), clips (nested, any depth up to 64), glyph outlines, and images
  (nearest or bilinear, any transform, clipped, under constant opacity),
  each distinct image's pixels packed into the texture once; the separable
  blend modes Multiply, Screen, Overlay, Darken, Lighten, HardLight,
  Difference and Exclusion on solid paint; and transparency groups (group
  opacity, any of those blend modes, nested up to 8 deep). An image page
  (several 64 x 48 images, rotated, clipped, translucent) measured 0 rows
  different on both GPUs at scale 1 and 300 DPI; a page of every blend mode
  on paint and on groups, at scale 1, 300 DPI and 50 MP.
- **Shadings** (`sh` and shading-pattern fills and strokes, every type 1-7,
  under any clip and constant opacity): the CPU painter runs at pack time
  and records each pixel's source terms, so the scene grows by one texel per
  pixel a shading covers; the card composites them over its own backdrop.
  A page of axial, radial, function-based and mesh shadings, translucent
  over translucent, at 8x: 0 rows different on the Arc (draw+read 12 ms
  against 257 ms CPU replay) and on SwiftShader.

### 7.3e Image decode limits — the memory budget and pixel cap (decision 227)

`RenderOptions::with_decode_limits(DecodeLimits)` (field `decode_limits`,
carried in `RenderPolicy::decode_limits`) sets the budget every image decode
on the page is checked against. **Default `DecodeLimits::default()`**, the
library fallback (4 GiB on 64-bit, 1 GiB on 32-bit); a shell should pass
`pdfcer_host::decode_limits(settings.max_image_memory,
settings.max_image_pixels).limits` (reading-and-model §11.2) so the budget
follows the machine and the operator. The renderer sets
`downstream_bytes_per_pixel` itself: 4 for the RGBA pixmap, plus 1 when the
image has an `/SMask` or stream `/Mask`.

An image over a limit is **left out and counted**, never a render error:
`Diagnostics::images_over_limit: usize`, and
`Diagnostics::largest_over_limit: Vec<image::LimitRefusal>` holding the
largest refusal per limit (at most one `MemoryBudget` and one
`OperatorPixelCap` entry). `LimitRefusal { limit: SizeLimit, needed, allowed }`
(`#[non_exhaustive]`, `Copy`, `Display`) is also the payload of
`image::ImageError::LimitExceeded`. **Disclose it** with both figures and
the way out; the CLI's wording is *"the largest needs N bytes against an
allowed M (image/limit/memory-budget); raise --max-image-memory or the
`max_image_memory` setting to draw it"*. A mask decode is checked against
the fallback budget only, not the caller's.

An image over the **memory budget** whose filter chain has a reduced decode
is instead **drawn whole from a smaller decode and counted**
(reading-and-model, `ImageNotes::reduced_decode`):
`Diagnostics::images_reduced: usize`, and
`Diagnostics::largest_reduction: Option<image::ReducedDecode>`
(`ReducedDecode { declared: (u32, u32), decoded: (u32, u32) }`, `Copy`,
`Display`). Such an image is in `images_rendered` and never in
`images_over_limit` or `images_unsupported`; one refused at every size is
the reverse. **Counted per draw**, as `images_over_limit` is: an image drawn
twice counts twice, whether the second draw decoded again or reused the
first's texels (`images_reused`); content rendered once and repeated (a
tiling cell, a soft-mask group) counts once per render. `largest_reduction`
is the one with the most declared pixels, then the fewest decoded pixels,
then the greater `(declared, decoded)`, so it is the same whatever order
nested content is merged in. Every route that returns a `Diagnostics`
carries both: page and region renders, `parallel::render_pages`,
`DisplayList::diagnostics`, `ExportRecording::diagnostics` and the SVG and
EMF outcomes built on it. Key on the fields, not on the `image_notes`
sentence, which is a sample. The CLI's wording is *"N image(s) drawn at
reduced size to fit the memory budget; largest WxH decoded at wxh"*, then
the `--max-image-memory` line.

**Holding images at a viewer's resolution.** `RenderOptions::with_image_texel_dpi(Option<f32>)`
(field `image_texel_dpi`, carried in `RenderPolicy::image_texel_dpi`) box-reduces
each image right after its decode to at most that many texels per inch of the
rendered page. **Default `None`** (full resolution). A GUI recording at a deep
zoom for its display-list cache sets the screen's dpi at its deepest zoom: a
600 dpi scan held for 150 dpi costs a sixteenth of the texels counted against
`display_list_budget`. At or above the render's device resolution the picture
matches a full-resolution render under the default `MinifyFilter::AreaAverage`
(byte-identical at exactly the device resolution); below it, finer detail is
averaged away. `record_page_for_export` ignores it, and a render without a page
(bare content stream, XFA layout, edit preview) draws at full resolution.

### 7.3f Several pages on several threads (`Pass 972.0`, decision 242)

Behind the non-default `parallel` feature of `pdfcer-render` (no
dependencies, `std::thread::scope`). Without the feature, and on `wasm32`
with or without it, the same functions exist and run on the calling thread.

- `parallel::render_pages(doc, pages, scale, options, threads) ->
  Vec<Result<RenderedPage, RenderError>>`: entry `i` is `pages[i]`'s, exactly
  as `render_page_with_view` returns it. Holds every result at once.
- `parallel::in_order(threads, jobs, work, consume) -> T`: runs `work(0)` to
  `work(jobs - 1)` on workers and gives `consume`, on the calling thread, an
  `InOrder` iterator whose `n`th item is job `n`'s result. Use it to write
  each page out and drop it. `work` must be a function of its index and must
  not write to a stream `consume` writes to.
- **`threads`**: `1` is fully serial (each job runs on the caller when its
  result is asked for); `0` is one worker per available core; never more
  workers than jobs. `parallel::worker_count(threads, jobs)` is the number
  used.
- **Identical output**: pixels, `Diagnostics`, errors and their order are the
  same at every `threads` value and with the feature on or off. Every page
  render owns its budgets; nothing is shared between jobs.
- **Bounded**: workers run at most `parallel::LOOK_AHEAD` (2) jobs per worker
  ahead of the result last taken. Each worker has
  `parallel::WORKER_STACK_BYTES` (64 MiB) of stack.
  Memory grows with the worker count: up to `workers` renders in progress
  and `workers` x `LOOK_AHEAD` finished results are alive at once.
- **Early stop**: when `consume` returns early, jobs not started are dropped.
- **Panics**: a job that panics on a worker is run again on the calling
  thread in its turn, so the panic surfaces where a serial run raises it. A
  shell whose panic hook prints should skip the print when
  `parallel::withhold_panic_on_worker()` is `true`; that job is then run
  again on the caller even if the engine caught the panic, so the message is
  printed once, in order. `parallel::on_worker_thread()` says whether the
  current thread is such a worker.
- `VisualDiffOptions::with_threads` and `VisualCompareOptions::with_threads`
  (field `threads`, default `1`) render page pairs through the same driver;
  the report is the same at every value.
- One page is not split across threads; see
  `docs/design/972-band-parallelism.md`.

### 7.3g Render limits — the work caps and their off switch (decision 246)

`RenderOptions::with_render_limits(RenderLimits)` (field `render_limits`,
carried in `RenderPolicy::limits`) sets the caps that can cut a page short.
`RenderLimits` is `#[non_exhaustive]`, `Copy`, `Eq`, `Hash`; every field is
`Option<u64>` and `None` is unlimited. Build it with `RenderLimits::default()`
(the regular build's values) or `RenderLimits::off()` (every cap lifted), then
`with_<field>(Option<u64>)`, or by name: `RenderLimits::NAMES` (equal to
`pdfcer_settings::RENDER_LIMIT_KEYS`), `get(name) -> Option<Option<u64>>`,
`set(name, Option<u64>) -> bool`. `is_default()`, `is_off()`.

`RenderLimits::resolve(saved: &pdfcer_settings::RenderLimitSettings, lift_all:
bool, overrides: &[Option<LimitSetting>; 9]) -> RenderLimits` is the one place
saved settings become limits; `pdfcer` calls it and a shell should too, rather
than folding the keys itself. Precedence, lowest first: the defaults, the saved
settings, `lift_all` (a run's lift-everything switch, `--no-limits`), then
`overrides` in `NAMES` order (a run's per-limit switches). With `saved.off`
every limit is lifted and only a saved number caps one: a saved `default` (what
the file holds for every key nobody set) leaves its limit lifted. An override of
`LimitSetting::Default` restores that one built-in cap over `saved.off` and
`lift_all`. Pass `false` and `&[None; 10]` to resolve the file alone.

| Field | Default | Counts | Note when it cuts |
|---|---|---|---|
| `max_ps_steps` | 1,000,000 | type 4 operators per evaluation (shading, `/TR`); tint transforms keep the default | type 1: `…-step execution cap` at load, `type 1 shading /Function stopped at the max_ps_steps limit` at paint; axial, radial and mesh ramps: `shading /Function stopped at the max_ps_steps limit of N` beside the `failed at one or more ramp samples` note; `/TR`: `gs /SMask /TR: stopped at the max_ps_steps limit of N` (the mask values it stopped on are used untransformed) |
| `max_function_work` | 2^29 | type 1 shading function evaluations per paint | `sampled coarser … within MAX_FUNCTION_WORK` |
| `max_mesh_records` | none | mesh vertices (type 5 lattice: decimated) or patches (6/7: truncated); a mesh always stores at most what fits in a quarter of `decode_limits.memory_budget`, lower of the two binding | `past the vertex or triangle ceiling` / `reached the max_mesh_records limit of N`; the memory share: `past the vertex or triangle ceiling` (not counted in `limits_reached`) / `reached its share of the memory budget at N records` |
| `max_mesh_triangles` | 4,000,000 | type 4 triangles read; triangles a type 5 lattice paints (thinned); triangles a 6/7 patch mesh is subdivided into | `reached the max_mesh_triangles limit of N` / `past the vertex or triangle ceiling` / `subdivided coarser to fit MAX_TRIANGLES` |
| `max_nested_paints` | none | content streams run inside patterns, groups and forms per page | `nested paints past max_nested_paints` |
| `max_page_content` | 512 MiB | decoded content bytes held at once per page | `decoded content held past MAX_PAGE_CONTENT` |
| `max_coverage` | 256 | page areas painted in total (floor 64 MP x the ratio) | `painted area past COVERAGE_PER_CANVAS` |
| `max_tile_cell_bytes` | 16 MiB | one tiling cell's raster (4 bytes a pixel); nested patterns hold theirs against `decode_limits.memory_budget` (`tiling patterns nested past the memory budget`) | `tiling pattern cell drawn below device resolution to fit max_tile_cell_bytes` (counted in `content_approximated`); none when the pattern is drawn as direct full-resolution copies instead |
| `max_tile_copies` | 4,096 | `/BBox` copies per tiling step | `copies per step exceed the ceiling` (pattern not drawn) |
| `max_nested_work` | 2^30 | work of content streams inside patterns, groups and forms per page: a unit per decoded byte, 4096 per stream | `nested work past max_nested_work` |

**Which limits shaped a page, as data.** Every cut or coarsening above also
marks its limit in a `LimitsReached` set, so a shell names the limit without
matching note wording (a note can be dropped when its list is full; the mark is
not). `Diagnostics::all_limits_reached() -> LimitsReached` is the page's whole
set: the union of the public fields `Diagnostics::limits_reached` (content,
coverage, nested paints, tiling, `/TR`, type 1 paint) and
`ShadingDiagnostics::limits_reached` (meshes, ramps, the type 1 load probe).
`LimitsReached` is `Copy`, `Eq`, `Hash`, `Default` (empty) and `|`-able:
`is_empty()`, `contains(name) -> bool`, `names() -> impl Iterator<Item =
&'static str>` in `RenderLimits::NAMES` order, `insert(name) -> bool` (`false`
for a name that is not a limit). The names are the `RenderLimits::NAMES`
entries, which are the settings keys. A type 1 shading's paint-time mark is
decided from the first sample that failed. Both structs gained a public field:
build them with `..Default::default()`.

The off switch does **not** lift the guards against native-stack exhaustion
and cycles (form/pattern nesting, bounded by the stack below, `q` depth, colour-space, function, type 4
`{ }`, `usecmap`, composite-glyph and clip depth, page tree, parser and
reference-resolution depth, visited-object checks), fixed format bounds (the
type 4 stack of ISO 32000-2 Annex C, the 65,535-pixel raster side) or the
image budget (`decode_limits`, §7.3e). With every cap off a hostile page can
run long or allocate until the allocator refuses; it cannot overflow the
stack. `PdfFunction::with_max_ps_steps(Option<usize>)` sets the type 4 cap on a
loaded function directly (`None` unlimited; recurses into type 3).

**Content nesting is bounded by the thread's stack, not a count.** Forms,
Type 3 glyph procedures, soft-mask groups and tiling patterns nest as deep as
the rendering thread's stack holds (ISO 32000-2 Annex C sets no limit), less a
512 KiB reserve for leaf work; a level past that, or one re-entering a stream
already running (a cycle), is refused and counted in `xobject_depth_overflows`
with the note `... nested past the thread's stack)`. A form whose `/BBox` clip
builds a mask holds one canvas-sized mask (a byte a pixel) while it runs, against
`decode_limits.memory_budget` for all levels together; past it the note reads
`Do(form /BBox clip nested past the memory budget)`.

| Item | Contract |
|---|---|
| `declare_thread_stack(bytes: usize)` | Tell the renderer the calling thread's stack size. Declaring more than the thread has can overflow on a deeply nested file; less only refuses sooner. The `pdfcer` CLI (64 MiB, 1 MiB on the main-thread fallback), the parallel page workers (`WORKER_STACK_BYTES`) and the arena adapter declare theirs. A GUI rendering on a 2 MiB `std::thread::spawn` thread needs nothing; one rendering on a bigger stack should declare it, or nesting stops at what 2 MiB holds (about 100 levels in release). |
| `thread_stack() -> usize` | What this thread declared, else `ASSUMED_THREAD_STACK`. |
| `ASSUMED_THREAD_STACK` | 2 MiB (Rust's spawned-thread default); 1 MiB on `wasm32`. A render on a smaller undeclared stack (the 1 MiB Windows main thread) must declare it. |

`interpret::MAX_XOBJECT_DEPTH` is removed. Measured cost of a level: about
15 KB of stack in release and 30 KB in debug; a 64 MiB thread holds about 4,600
nested forms.

### 7.3 Cancellation — the off-thread contract

`RenderCancel` (`crates/pdfcer-render/src/cancel.rs`) is a plain
`Arc<AtomicBool>` — *"no windowing, runtime or executor dependency, and works
identically under wasm"* (`cancel.rs`). `new()`, `cancel()`
(idempotent, any thread, returns immediately without waiting), `is_cancelled()`
. Wire via `RenderOptions::with_cancel`.

- **It stops the work, not just the result** (`cancel.rs`): *"Dropping a
  receiver would discard the result while the worker carried on painting for
  another 58 seconds — still occupying a core."*
- **Granularity is one operator** (`cancel.rs`) — worst-case latency
  *"a third of a millisecond, not the whole render."* **Inside an image
  `Do`** (G337) the token is polled cooperatively throughout
  (`image::decode_cancellable`): the filter chain every 64 KiB of output and
  every predictor row (`filters::decode_stream_cancellable`), the DCT
  decoder every ~1024 entropy-coded reads, after the remux and between 4 MiB
  chunks of its sample-buffer fill (`image_codec::decode_image_view_cancellable`),
  `/SMask` and `/Mask` planes per row, texels per row, and the minify per
  band. Measured on a 5100 x 8400 600 dpi DCT scan (release), a cancel at any
  point returns in a median 12.5 ms, worst 36 ms (was 76 ms / 403 ms), with
  no throughput change. Still run whole: a progressive JPEG's final pass,
  CCITT, JBIG2, JPX and JXL decodes, and the remux rewrite when a
  non-interleaved scan needs one. `image::ImageError::Cancelled` is internal to that
  route — the interpreter neither counts nor notes it, and the caller sees
  only `RenderError::Cancelled`. The public `image::decode` takes no token.
- **`RenderError::Cancelled` is NOT a failure** (`lib.rs`): *"It means
  the answer stopped being wanted … a caller should discard it silently rather
  than surfacing it."* It is an error variant only because a cancelled render
  has no pixmap, *"and inventing a half-painted one would be worse than saying
  so."*
- **The flag is checked AFTER the work** (`lib.rs`): *"a render
  cancelled on its last operator is still cancelled, and a partial raster is
  exactly what must not escape."*
- **Default is `None`, deliberately** (`font/mod.rs`) — existing
  callers cannot acquire a new failure mode; only a caller that opts in can be
  cancelled.

**Thread-safety:** `pdfcer-render` declares no `Send`/`Sync` bounds and
contains no threading. `RenderCancel` is asserted `Send + Sync`
(`cancel.rs`). **The threading model is entirely the shell's** —
`pdfce@cce414e:crates/pdfce-gui/src/render_worker.rs` is the reference implementation:
`RenderWorker`, `RenderRequest` (holds `Arc<EditSession>`),
`spawn()`, `poll()` (never blocks), `cancel_and_wait()`,
`Drop` cancels.

Why (`cancel.rs`): *"On a real CAD sheet that is ~10 s at 1× and ~58 s
at 2× (measured 2026-08-07) … The operator's report was 'it took minutes to
try and update the view and hung the entire gui.'"* The worker holds an
`Arc<EditSession>` while rendering, so `Arc::get_mut` fails and an edit
arriving mid-render cannot mutate the session; making the edit wait
re-creates the freeze; so **the edit path cancels the in-flight render and
proceeds**, which is only viable because cancellation is fast.

### 7.4 Minimal worked sequences

**(a) Synchronous** — `crates/pdfcer-render/tests/cmyk_intent.rs`.

```rust
use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_settings::CmykIntent;
use pdfcer_render::{RenderOptions, RenderedPage, render_page_with};

let doc = Document::from_bytes(bytes)?;
let page = page_tree::pages(&doc)?.remove(0);
let options = RenderOptions::default().with_cmyk_intent(CmykIntent::NeutralBlack);
// NeutralBlack, not Calibrated: `Calibrated` IS the shipped default as of
// Pass 153.0, so passing it would make this example a no-op that reads like
// a demonstration. An example that sets a value the default already returns
// cannot show a reader that the builder does anything.

let rendered: RenderedPage = render_page_with(&doc, &page, 1.0, &options)?;
```

**(b) Cancellable, off-thread** — the idiom from
`pdfce@cce414e:crates/pdfce-gui/src/render_worker.rs:425-467`.

```rust
use pdfcer_render::{RenderOptions, cancel::RenderCancel, render_page_with_view};

fn render_on_worker(session: &pdfcer_core::edit::EditSession,
                    page: &pdfcer_model::page_tree::Page,
                    scale: f32, cancel: &RenderCancel) {
    let mut options = RenderOptions::default().with_annotations(true);
    options.cancel = Some(cancel.clone());

    // session.view(), NOT session.document() — decision 018.
    let view = session.view();
    match render_page_with_view(&view, page, scale, &options) {
        Ok(rendered) => { let _ = (rendered.pixmap, rendered.diagnostics); }
        // ★ Check the TOKEN, do not match RenderError::Cancelled — this stays
        //   correct if the render gains other early-exit paths.
        Err(e) if cancel.is_cancelled() => { let _ = e; /* discard silently */ }
        Err(e) => { let _ = e.to_string(); }
    }
}
```

### 7.5 ★ What the UI must disclose

**Rendering is best-effort by design, and every shortfall is COUNTED**
(`lib.rs`): *"every shortfall is COUNTED in `Diagnostics` and returned
with the pixels — the caller can always tell a faithful raster from a partial
one ('fuzzy, never sneaky')."* And, explicitly: *"A shell that renders pages
is expected to surface these; **they are not decoration**."*

1. **`glyphs_substituted` + `substituted_fonts`** — *"are these the
   document's own letterforms?"* A substituted font is pdfcer's guess at what a
   missing face should look like. It is the canonical rule-4 case in rendering.
2. **`glyphs_notdef`** — *"is anything missing?"*
3. **`fonts_unsupported`** — *"was any text skipped outright?"*
4. **`contents_streams_unresolved`** (`lib.rs`) — copied from the page
   because the interpreter cannot observe it: *"without this the raster of a
   page with a dangling `/Contents` would be silently blank."* A blank page
   that is blank for a reason must say so.
5. **`page_content_suppressed`** — set under `AnnotationScope::FormFieldsOnly`
   (`annot.rs`). The page looks empty on purpose.
6. **`MissingAppearanceState`** — see §3.4 item 4; the default is a **reasoned
   guess**, i.e. an inference.
7. **A cancelled render is discarded silently** — never surface it as an
   error (§7.3).
8. **`cmyk_buffer_refused`** — *"are these the exact print colours, or the
   approximation?"* (§7.3a). Off-canvas, like everything else here: the
   inferred/approximate content still renders **normally** (`CLAUDE.md`
   rule 4, narrowed 2026-08-13), and what is disclosed is that pdfcer could
   not blend in ink at this size — plus, now, that the ceiling is the
   operator's to raise.

### 7.6 Traps

- **★ Premultiplied alpha.** `pdfce@cce414e:crates/pdfce-gui/src/raster.rs:1418-1424`:
  *"`tiny-skia` stores pixels PREMULTIPLIED, both egui constructors accept the
  bytes without complaint, and the wrong one silently darkens every antialiased
  glyph edge."* Use the premultiply-correct upload path, or demultiply
  (`crates/pdfcer-render/tests/cmyk_intent.rs`). For `pdfcer-print`, hand
  `pixmap.data().to_vec()` over **unchanged**.
- **★ Check the cancel token, don't match the error variant**
  (`render_worker.rs`).
- **★ `RenderOptions::layers` REPLACES the document's configuration; it does
  not merge** (`lib.rs`). Related pinned behaviours: *"a hidden section's
  CLIP still applies to what follows"* (`lib.rs`) and *"an image XObject
  inside a hidden section is not drawn"* (`lib.rs`).
- **★ "Document and Stamps" is not a synonym for "and Markups."**
  `annot.rs`: *"It admits `/Stamp` and no other markup type … a
  two-option implementation that collapsed the two would over-include every
  non-stamp markup, and would do it silently, since the result still looks
  like 'a page with annotations on it'."*
- **Scope and §12.5.3's flags compose as AND, never OR** (`annot.rs`)
  — neither mechanism can override the other, and both are counted.
  `annotations: bool` is a **master gate that can only subtract**
  (`font/mod.rs`); read the composition **only** through
  `effective_annotation_scope()` (`font/mod.rs`), never either field
  directly.
- **`FormFieldsOnly` never decodes content streams** (`lib.rs`), so
  that branch **cannot** return `RenderError::Content`, and
  `contents_streams_unresolved` stays 0 *"because pdfcer did not look.
  Reporting a page-level incompleteness it never measured would be an invented
  fact."*
- **★ Annotation flags come from Table 169, not §12.5.6.2's prose — the prose
  is wrong** (erratum T169-E1, `annot.rs`).
- **The default `AnnotationScope` differs between layers.**
  `RenderOptions::default()` is `DocumentAndMarkups` (`font/mod.rs`);
  the GUI's print dialog defaults to `Document` — Reader's default,
  deliberately narrower (`pdfce@cce414e:crates/pdfce-gui/src/print_flow.rs:570`,
  `annot.rs`). Pick deliberately; do not inherit by accident.
- **`RenderPolicy` is `PartialEq` but deliberately not `Eq`**
  (`font/mod.rs`) — `view_magnification` is an `f32`, and *"claiming
  `Eq` for a type that can hold a NaN would be a lie the compiler happens to
  allow via the other fields."*
- **Text clipping modes 4–7 are rendered** (`interpret.rs`, §9.3.6): glyphs
  shown in a clipping mode accumulate and intersect the clip at `ET`, after
  the object's paints, nonzero winding; a text object whose clip-mode glyphs
  have no outline (spaces) does not clip. Mode 3 paints and clips nothing;
  mode 7 paints nothing but still computes outlines. Type 3 glyphs never clip
  (only mode 3 affects them).

### 7.7 Exporting a page as a PNG or JPEG file (`Pass 248.0`)

`core [x] · cli [x] · gui [ ]`. The operator's request (2026-09-03): *"export
page(es) to png, jpg, svg … full support (including transparency where
supported!)"*. SVG is `Pass 248.1`; this section is the raster half.

**I want to… → call this**

| I want to… | call |
|---|---|
| a PNG that is see-through where nothing was painted | render with `RenderOptions::default().with_backdrop(PageBackdrop::Transparent)`, then `pdfcer_render::export::encode_png(&rendered.pixmap, Some(dpi))` |
| the ordinary white-backed PNG, but with a `pHYs` DPI so Word/PowerPoint place it at physical size | render with the default backdrop, `encode_png(&pixmap, Some(dpi))` |
| a JPEG XL | `encode_jxl(&pixmap, &JxlOptions::default())` (feature `jxl-write`, default on) — lossless unless `.with_distance(d)` (Butteraugli 0.1–25); `.with_background(None)` keeps alpha, the default flattens over white. Every file is decoded back: a lossless file that differs from the pixmap is `ExportError::Encoder`, never returned; `JxlEncoded { bytes, max_error, has_alpha }` reports the measured error (0 for lossless). One thread. CLI: `export-image --format jxl [--jxl-distance D]` |
| a JPEG | render (either backdrop — the encoder flattens), `encode_jpeg(&pixmap, &JpegOptions { quality, background, dpi })` — `JpegOptions` is `#[non_exhaustive]`: `let mut o = JpegOptions::default(); o.quality = 92;` |
| a 360° panorama JPEG photo viewers open as a photo sphere | render with `Projection::Fisheye { fov: 360.0, mapping: FisheyeMapping::Equirectangular }` (2:1), `encode_jpeg`, then `export::insert_jpeg_xmp(&jpeg, &export::photo_sphere_xmp(width, height))` — the GPano XMP packet in an APP1 segment after SOI/APP0 (and an Exif APP1); errs `ExportError::Metadata` on a truncated JPEG, one already carrying XMP, or a packet over `MAX_JPEG_XMP_PACKET` (65 502 bytes). No PNG equivalent is claimed. CLI: `3d-render --360 -o pano.jpg` |
| a partial panorama JPEG placed at its true angles (`G338`) | render with `Camera::panorama(..)` (`Projection::Panorama`, equirectangular), `encode_jpeg`, then `insert_jpeg_xmp(&jpeg, &export::partial_photo_sphere_xmp(width, height, horizontal, vertical, pitch)?)`: `FullPanoWidthPixels` = round(width·360/horizontal), `FullPanoHeightPixels` = round(height·180/vertical) (each at least the cropped size), `CroppedAreaImage*` = the picture, `CroppedAreaLeftPixels` = (full width − width)/2 (centred on the heading), `CroppedAreaTopPixels` = round((90 − top latitude)/180 · full height), clamped into the full picture. `None` for angles outside (0, 360] / (0, 180], a non-finite pitch or a zero size. 360 × 180 at pitch 0 is `photo_sphere_xmp`. GPano's only `ProjectionType` is equirectangular, so a cylindrical panorama is written untagged. CLI: `3d-render --panorama 120 --panorama-vertical 40 -o strip.jpg` |
| flatten a transparent raster onto a colour myself | `export::flatten_over(&pixmap, Rgb { r, g, b })` — returns `Cow::Borrowed` when every pixel was already opaque |
| parse an operator's `#rrggbb` | `export::Rgb::parse_hex` (six digits only — no `#abc` shorthand, deliberately) |

**Where the transparency comes from, so you do not build a second source of
it.** ISO 32000-1 §11.4.7 makes the page an *isolated* transparency group
composited onto "a backdrop colour appropriate for the medium … nominally
white". `pdfcer-render` has performed exactly that since 2026-08-17
(`lib.rs`, the comment block above `flatten_page_group_over_white`): the
buffer starts transparent and the white is added **once, at the end**.
`PageBackdrop::Transparent` declines that last step. On the subtractive
(`DeviceCMYK` page group) path the collapse is a *separate function*
(`CmykBuffer::to_srgb_transparent`, a sibling of `to_srgb_over_white` with the
`1 − a` term absent) — which is why the render test covers both paths: a
flag that worked on the additive path alone would silently flatten every
CMYK page.

**The two facts a file carries that a `Pixmap` cannot**, and why the
encoders exist when `Pixmap::encode_png` already does: (1) **physical
resolution** — a PNG without `pHYs` pastes into Word at 96 DPI, four times
too large for a 300 DPI export; (2) for JPEG, **the colour the transparency
was flattened onto**. Resolution is *metadata, never a resample*: render at
`scale = dpi / 72` and pass the same `dpi` to the encoder; they are two
claims, and the file can only carry the second.

**★ What the UI must disclose** (rule 4, both directions):

1. **A transparent export IS transparent** — say so beside the file, because
   a viewer drawing the alpha over a checkerboard and one drawing it over
   white show two different pictures of the same bytes. The CLI prints
   `transparent=1 background=none` on the stable line and a stderr note.
2. **JPEG cannot carry alpha — refuse `transparent` for it by name.** Never
   flatten silently: a white-backed JPEG looks exactly like the export
   succeeding. Offer the background colour instead.
3. **Every `Diagnostics` counter `render-page` discloses applies unchanged**
   (§7.5) — an export is a render with a different last step. The CLI prints
   the identical counter set after its own prefix (`render_counters_line`,
   one `format!` for both verbs).

**Traps**

- **Premultiplied in, straight out.** `tiny_skia` stores premultiplied RGBA;
  PNG wants straight. Both encoders demultiply through
  `PremultipliedColorU8::demultiply` — the library's own — and the test
  asserts a 50 %-alpha red decodes as `(255, 0, 0, 128)`, not
  `(128, 0, 0, 128)`. A hand-rolled division here ships dark fringes on every
  anti-aliased edge and no error.
- **`replay_region` (the display-list cache) still flattens over white.** The
  shell's cached panning route is untouched by `backdrop`; a transparent
  export must go through a direct render.
- **`replay_rows` bands are lattice-aligned and conditional** (§7.3c): check
  `band_exact()` first, and only then split a page across threads.
- **JPEG's 16-bit dimensions.** `encode_jpeg` refuses a side over 65 535 px
  (`ExportError::TooLargeForJpeg`); PNG has no such limit but
  `MAX_PIXMAP_EDGE` still bounds the render.
- **`--background` on a PNG is not the renderer's white.** A non-white
  background is composited by `flatten_over` on a *transparent* render; the
  renderer's own white path is used only when no colour was asked for, so an
  opaque default export is byte-identical to `render-page`'s.

### 7.8 Exporting a page as SVG (`Pass 248.1`)

`core [x] · cli [x] · gui [ ]`. The vector half of the operator's export
request, and the format that pastes into a drawing program, Word/PowerPoint/Excel
(M365) and browsers as **editable vectors** (`docs/clipboard-interop-survey.md`
§7: `"image/svg+xml"` is the clipboard format every one of them reads).

**I want to… → call this**

| I want to… | call |
|---|---|
| a page as SVG | `pdfcer_render::svg::export_svg(&doc, &page, &RenderOptions, &SvgOptions) -> Result<SvgExport, RenderError>`; `export_svg_view` for an edit session's live `DocumentView` |
| choose the resolution of anything that must be raster inside it | `SvgOptions::default().with_raster_dpi(300.0)` — also the scale every coordinate is written at (vectors are exact at any value) |
| an opaque background | `.with_background(Some(Rgb {..}))`; the default is transparent, natively |
| know what is raster or approximated inside the file | `SvgExport::outcome.tally: ExportTally` (`#[non_exhaustive]`) — `shadings_rasterised`, `shadings_as_gradients` (`Pass 248.3`: axial and focal-radial shadings go out as `<linearGradient>`/`<radialGradient>`, exact; only function-based, mesh, two-circle radial, `/Background` or `/BBox` shadings are still raster), `soft_masks_kept`, `overprint_approximated`, `nonseparable_approximated`, `non_isolated_groups_isolated`, `colorant_buffer_on_screen`; `tally.is_exact()` when the whole page went out as geometry (a native gradient counts as exact) |
| bake blend modes into pixels for a consumer that ignores `mix-blend-mode` (Word, the clipboard) | `.with_flatten_blends(true)` — each top-level blended op (a `/Multiply` highlight) is removed from the blend. Where the same mark drawn source-over **beneath** the page looks the same (within 2/255 per channel over its box: a highlight over black ink on white), it moves there and stays a vector shape (`outcome.blends_underlaid`). Otherwise it is composited against what lies under it and written as the resulting pixels. Both counted in `outcome.blends_flattened`; `.with_underlay_blends(false)` writes every one as pixels. Off by default: browsers and a drawing program blend natively |
| keep flattened highlights vector (default) or force pixels | `.with_underlay_blends(bool)`, default `true`; CLI `--raster-blends` turns it off |
| the rest of the disclosure | `outcome.ops`, `images_embedded`, `dashed_strokes_pre_applied`, `blend_modes_used`, `blends_flattened`, `blends_underlaid`, `width_pt`/`height_pt`/`scale`, and the render's own `diagnostics` |

**Where the geometry comes from, and why that is the whole design.** The SVG
is written from the renderer's **display-list recording** (`display_list.rs`,
`Pass 75.0`) — one interpreter, the same device space and scale as the
raster, no second reading of the content stream. The cache recorder refuses
by name every operator that reads the destination back (`PoisonReason`,
`R211`); the export recorder (`ExportState`, decision 132) is the same walk
with every refusal replaced by a **rasterise-into-a-scratch-and-harvest**
fallback (shadings), a kept mask (soft masks — as `<mask>` with a grey PNG,
`color-interpolation:sRGB`), or the counted approximation (overprint,
per-paint non-separable blends, non-isolated groups, a subtractive page
group). It never refuses, and every fallback is a number in the tally.

**The oracle.** `crates/pdfcer-render/tests/export_svg.rs` rasterises each
export with **resvg** and compares it pixel-by-pixel against
`render_page_with(.., PageBackdrop::Transparent)` at the same scale; and,
when a drawing program is installed, through a drawing program itself (the paste target).
Measured 2026-09-03 on the synthetic fixtures: a drawing program's render of the
export differs from pdfcer's own PNG by anti-aliasing only — exact on the
soft-mask and mesh-shading fixtures.

**★ What the UI must disclose** (rule 4):

1. **Text is glyph outlines**, not `<text>`. Editable as shapes in
   a drawing program, not as words. Say so once per export (the CLI does).
2. **Every non-zero tally field, by name** — "2 shadings are embedded as
   raster at 300 DPI", "1 soft mask carried as a mask image", "3 overprinted
   paints drawn Normal". The picture is right; what the format cannot hold is
   what changed.
3. **`mix-blend-mode` does not survive Word's importer** (shown `Normal`);
   a drawing program and browsers honour it. `outcome.blend_modes_used` says whether
   the file relies on it; `with_flatten_blends(true)` removes the reliance.
4. **A dashed stroke is pre-dashed geometry** — exact, but the pattern is no
   longer an editable attribute (`dashed_strokes_pre_applied`).

**Traps**

- **`clip-path` on an element that also carries `transform` is evaluated
  post-transform.** A device-space clip on a transformed `<image>` excludes
  everything; the writer puts every clip on a wrapping `<g>`. Found by
  rendering the first shading export in a drawing program: two rasters, both
  invisible.
- **Do not build the SVG from `vector::PageObjects`.** It carries no images,
  clips, transparency, blend modes or Type 3 glyphs, and a writer over it is
  a second interpreter.
- **The cache recorder now REFUSES an elementary object under `gs /SMask`**
  (`PoisonReason::SoftMask`). Before `Pass 248.1` it silently dropped the
  mask and a cached replay painted the object unmasked. A shell that caches
  display lists will see a few more `PageNotRecordable` fallbacks; they are
  correct.
- **A shading records** (`Pass 724.4`): `sh` and a shading-pattern fill no
  longer poison the cache recorder. The list keeps the shading and replay
  evaluates it, byte-identical to a direct render of the same region.
  `PoisonReason::Shading` is now only an export recorder's tally cause.
  One difference: a mesh is metered against a fresh page budget at replay,
  so a page whose direct render cut a mesh at the coverage ceiling replays
  it whole.
- **Recording scale = raster DPI.** An SVG recorded at 72 DPI has 72 DPI
  shadings inside it forever; the default is 300 for that reason, and the
  CLI's `--dpi` is the same knob.

### 7.9 Copying a page to the OS clipboard — what the engine provides, what the shell must do (`Pass 248.2`)

`core [x] · cli [x] · gui [ ]`. The operator's third ask: *"copy and paste
anything to other software — like copy and paste vector graphics into word
or a drawing program"*. **The engine never touches a clipboard** (§3's invariant);
it produces bytes, and a shell places them. The placement is the shell-side
`pdfcer_host::clipboard` module (`crates/pdfcer-host/src/clipboard.rs`,
over `clipboard-win`); a GUI shell calls its `place` / `place_entries`
directly instead of carrying a copy.

**The bytes, and the engine call for each**

| payload | call |
|---|---|
| SVG | `svg::export_svg(&doc, &page, &render, &SvgOptions::default().with_raster_dpi(dpi))` — a page; for a *selection*, `ObjectClip::to_pdf` → load → `export_svg` of its one page |
| PNG with alpha | render with `PageBackdrop::Transparent`, `export::encode_png(&pixmap, Some(dpi))` |
| the raster itself, for `CF_DIBV5` | the same `Pixmap` (premultiplied BGRA is what DIBV5 readers assume) |
| one-page PDF | `pageops::extract(&view, &[index])` for a page; `ObjectClip::to_pdf` for a selection |

**The formats to place, IN THIS ORDER, in ONE transaction** (sourced in
`docs/clipboard-interop-survey.md` §7 from application source at pinned
revisions; a reader takes the first format it recognises, so the order is
the design):

1. registered **`"image/svg+xml"`** — the SVG's UTF-8 bytes **plus one
   trailing NUL** (byte-for-byte what Chromium ≥ M127 writes and what
   Microsoft validated Office against). Reaches Word/PowerPoint/Excel
   (M365) as an editable SVG graphic, a drawing program (its 2nd preference, above
   EMF and PDF), LibreOffice ≥ 25.2, browsers.
2. registered **`"PNG"`** — the PNG file bytes. Office's preferred raster;
   Paint.NET, GIMP, a drawing program, LibreOffice, Firefox/Chromium.
3. **`CF_DIBV5`** — `BITMAPV5HEADER` + 32 bpp `BI_BITFIELDS` BGRA,
   premultiplied, top-down; `clipboard::dib_v5` builds it. Readers older
   than the PNG convention; Windows synthesises `CF_DIB`/`CF_BITMAP`.
4. registered **`"application/pdf"`** — optional; only a drawing program reads it.

Do **not** place `CF_UNICODETEXT` carrying the SVG source (text-first
readers would paste XML), nor `image/x-drawing-program-svg`. `CF_ENHMETAFILE` is
only needed by LibreOffice 24.x and is a follow-on writer, not assumed.

**Measured 2026-09-03**, `pdfcer copy-page fixtures/synthetic/hello.pdf
--dpi 96` then a paste into a throw-away Word document through combridge:
Word inserts one inline shape at **200.2 × 120.0 pt — the page's physical
size** — of type 17 (Office's "graphic" kind), and the same paste with
`--no-svg --no-pdf` inserts a plain picture (type 3). The stored OOXML of
the vector paste carries `svgBlip`. A drawing program's paste could not be driven
headless (its CLI has no `paste` action); its preference order is taken
from its own `clipboard.cpp`.

**★ What the UI must disclose:** which formats went on (a paste that
arrives as pixels where vectors were expected must be explicable), plus
everything §7.8 discloses for the SVG payload — text as outlines, the
tally, `mix-blend-mode` not surviving Word's importer.

**Traps**

- **Build every payload BEFORE opening the clipboard.** Windows serialises
  clipboard access across all processes; a render held inside the
  transaction stalls the operator's other applications for its duration.
- **`clipboard-win` has no `CF_ENHMETAFILE` setter** (its generic path
  passes an `HGLOBAL` where an `HENHMETAFILE` is required); the CLI places
  the metafile with `SetEnhMetaFileBits` + `SetClipboardData` from the
  `windows` crate inside clipboard-win's guard (`clipboard.rs`,
  `Pass 248.4`) — copy that block. Placement order is now `image/svg+xml`,
  `CF_ENHMETAFILE`, `PNG`, `CF_DIBV5`, `application/pdf`.

### 7.10 Exporting a page as an Enhanced Metafile — EMF (`Pass 248.4`)

`core [x] · cli [x] · gui [ ]`. The vector form **LibreOffice 24.x** reads
from the Windows clipboard (it cannot read a foreign `image/svg+xml` until
25.2), Office's *Paste Special → Picture (Enhanced Metafile)*, and every
legacy Win32 consumer. Same export recording as the SVG, same options
shape.

The writer is its own crate, **`pdfcer-emf`** (`pdfcer_emf::…`), so a
print-capable consumer takes it without the SVG writer or the rest of the
export surface. It reads pages through `pdfcer-render` and is released at
the same version: depend on both at one version. It reaches the renderer's
display list through `pdfcer_render::writer_seam`, a `#[doc(hidden)]`
module outside the semver surface; nothing else should use it.

| I want to… | call |
|---|---|
| a page as EMF bytes | `pdfcer_emf::export_emf(&doc, &page, &RenderOptions, &EmfOptions) -> Result<EmfExport, RenderError>`; `export_emf_view` for a live `DocumentView` |
| the raster resolution of anything EMF cannot hold as vectors | `EmfOptions::default().with_raster_dpi(300.0)` (also the grid coordinates are converted from) |
| validate a metafile before handing it to GDI | `pdfcer_emf::walk_records(&bytes)` — `None` on the three things LibreOffice's reader aborts on |
| keep text as text | `EmfOptions::default().with_text(EmfText::KeepText)` — each run that fits becomes one `EMR_EXTTEXTOUTW` in the **installed** face of the recorded name, `Dx` pinning every character to its PDF position; `EmfText::Outlines` is the default |
| know what text stayed outlines | `EmfOutcome::text: EmfTextOutcome` — `runs_as_text` (of which `runs_preview_print_only`: runs in a font whose `OS/2.fsType` is Preview & Print only, which a PDF/XPS printer driver may still outline), `fallback_paint`, `fallback_unmapped`, `fallback_geometry` (skew, mirror, `Tz` ≠ 100, off-baseline), `fallback_symbol_face`, `fallback_type3`, `fallback_restricted` (`OS/2.fsType` Restricted or Bitmap-only), `fallback_unloadable` (set by the caller when GDI refused a face), `fallback_not_installed`, `runs_as_outlines()`, and `reasons()` — `(label, count)` for each non-zero fallback, the CLI's wording |
| print text in the document's own fonts | `EmfOptions::default().with_text(EmfText::EmbeddedFonts).with_installed_faces(Arc<BTreeSet<String>>)` — a run in an embedded TrueType, OpenType, CFF or Type 1 font becomes one glyph-index `EMR_EXTTEXTOUTW` (`ETO_GLYPH_INDEX`) in a rebuilt copy of the program named `pdfcer-<hash>`, returned in `EmfExport::faces: Vec<EmfFace>` (`name`, `data`); the caller loads each privately (Windows: `AddFontMemResourceEx`; `pdfcer_print::private_fonts::PrivateFonts::load`, released on drop, and `installed_font_families()` for `installed_faces`) before playing the metafile and releases it after the job. A non-embedded font is Unicode text with `Dx` when its mapped family is in `installed_faces`, otherwise outlines; Type 3 is always outlines. `export emf` keeps `Outlines` |
| know what became a bitmap | `EmfExport::outcome: EmfOutcome` — `ops`, `rasters_embedded`, `ops_rasterised_for_alpha`, `blend_modes_dropped`, `blends_flattened` (top-level blended ops — a highlight — taken out of the blend; always on, since EMF has no blend modes), `blends_underlaid` (of those, how many moved beneath the page as a source-over vector because that looks the same; the rest are written as pixels; `EmfOptions::with_underlay_blends(false)` forces pixels), `gradients_rasterised`, `images_embedded`, `layers_rasterised`, `dashed_strokes_pre_applied`, `nonzero_fills_multi_subpath`, plus the recording's `tally` and `diagnostics` |
| decide vector-or-raster for printing | `pdfcer_emf::print_metafile(&view, &page, &RenderOptions, raster_dpi) -> Result<Vec<u8>, PrintMetafileError>` — the EMF when it is the whole page; `PrintMetafileError::Raster(RasterReason)` when the page must print as an image, `::Export(RenderError)` when export failed. The same rule `pdfcer print` applies |
| write approximated regions as true pixels | `EmfOptions::default().with_patch_approximations(true)` (field `patch_approximations`, default `false`; off is byte-identical). Each region the recording can only approximate — an overprint over earlier ink (over paper it stays vector), a non-isolated group, a blend inside a group, compositing in a CMYK page group — becomes one `EMR_ALPHABLEND` of the page raster's own pixels over its box (grown 1 px, merged until disjoint); the vector page is clipped out of each box with `EMR_EXCLUDECLIPRECT`. The patched tallies (`overprint_approximated`, `non_isolated_groups_isolated`, `nonseparable_approximated`, `colorant_buffer_on_screen`) and `blend_modes_dropped` read 0, and `print_fallback()` no longer names them. A top-level blended highlight is still handled by `blends_flattened`, not by this switch. CLI `export-image --format emf --patch-approximations` |
| know what was patched | `EmfOutcome::patches: EmfPatches` (`#[non_exhaustive]`, `Copy`) — `overprint`, `non_isolated_groups`, `blends`, `blending_space` (distinct regions per cause), `rasters` (bitmaps written after merging), `transparency` (boxes `with_vector_transparency` could not resolve), `cases()` (the sum of the five) |
| write flat transparency as vector shapes | `EmfOptions::default().with_vector_transparency(true)` (field `vector_transparency`, default `false`; off is byte-identical; implies `patch_approximations`). Each op with constant alpha, a blend mode, a transparency group (isolated, knockout or not), an overprint over earlier ink, or compositing in a CMYK page group, over flat colours only, is replaced with opaque `EvenOdd` fills: one per atomic region of it and the earlier paints it overlaps, each in the colour the page shows there over the paper (or `RenderOptions` background). A soft mask (`gs /SMask`, luminosity or alpha) whose group is flat colour is split into regions of one mask value each, `/BC` and `/TR` applied (ISO 32000-2 §11.6.5.2), and what it masks is written the same way; a mask whose group holds an image or gradient stays pixels, as does a luminosity mask whose subtractive (CMYK) group composites anything translucent, blended or overprinted (its colour would depend on the blending space, §11.3.4). Over an image, gradient or text, under such a mask, with a spot or unconverted CMYK ink, a per-paint non-separable blend or a nested `/CS` group, or over `pdfcer_flatten::Limits`, the op's box is written as pixels instead (`EmfPatches::transparency`); an op over such content is pixels over its whole box unless `tight_mask_patches` (next row). Regions are opaque even when the export is transparent. CLI `export-image --format emf --vector-transparency`, `print --vector-transparency` |
| patch a soft-masked layer only where its mask shows | `EmfOptions::default().with_tight_mask_patches(true)` (field `tight_mask_patches`, default `false`; off is byte-identical; acts with `patch_approximations` or `vector_transparency`). A soft-masked layer's patch box, and the box by which an op is dropped inside a patch, is its mask's nonzero pixels ∩ the op box (outside the mask group's `/BBox` the mask is the `/BC` value, ISO 32000-2 §11.6.5.2); with `vector_transparency`, an op stacked over content that is not flat (§11.7.4: such a layer, an image, a gradient) is written as opaque regions outside that layer's painted box and patched only over the intersection, counted in `EmfVectorised::split`. A cut covering the op's whole on-page box, or a cut scene the flattener refuses, patches the op whole. Trade-off: smaller bitmaps, but text that leaves a patch is drawn by the consumer, and GDI does not antialias it, so against the raster at equal DPI its parity mean rises. CLI `export-image --format emf --tight-mask-patches`; `print` does not take it |
| know what was vectorised | `EmfOutcome::vectorised: EmfVectorised` (`#[non_exhaustive]`, `Copy`) — `ops` (replaced), `regions` (fills written), causes `alpha`, `groups`, `overprint`, `blends`, pixel fallbacks `patched_not_flat`, `patched_too_complex`, `patched_unrecorded`, and `patched()` (their sum); `split`, with `tight_mask_patches`, of `patched_not_flat` the ops patched only over their overlap with an op beneath that is not flat (its painted box) and written as opaque regions elsewhere, their fills counted in `regions` (CLI `split=`); `not_flat: EmfNotFlat` (`#[non_exhaustive]`, `Copy`) breaks `patched_not_flat` down by the first content found that is not flat — `soft_mask_flat` (a mask with flat content declined: translucent subtractive luminosity group, too many pieces or a mask scene past `Limits`), `soft_mask_varying` (gradient, smooth shading or varying nested mask in a mask group — a vector gap), `soft_mask_image` (an image in a mask group: a drop shadow or feather, raster by design as in a print flattener), `soft_mask_unrecorded` (a mask the recording kept no source for), `image`, `shading`, `spot` (a spot or `/All` paint on a page blending additively), `spot_roster` (more spot colorants on the page than the flattener has planes), `spot_all_group` (an `/All` paint inside a non-isolated group), `cmyk`, `blend`, `knockout` (the flattener's refusal: overprint in a knockout group), `geometry` — and `beneath`, how many of those were in an earlier op under it rather than in the op itself. CLI: the `emf-vector-not-flat:` line |
| write smooth shadings as triangles | `EmfOptions::default().with_vector_shadings(true)` (field `vector_shadings`, default `false`; off is byte-identical; independent of `vector_transparency`). Each opaque axial, radial (cone and focal-outside included) or mesh (types 4–7) shading, painted by `sh` or as a shading pattern's fill, is written as Gouraud triangles in `EMR_GRADIENTFILL` records under the op's clip, the fill path and `/BBox`. Colour within 1/255 per channel of the raster's ramp (each strip's ends are the raster's own samples), geometry within 0.25 device px of its circles. A constant alpha below 1, a blend mode, a ramp with holes or more than 200 000 triangles stays a bitmap, as does a function-based (type 1) shading (the raster paints it from its 2-in function over `/Domain` through `/Matrix`⁻¹, nothing outside the domain). CLI `export-image --format emf --vector-shadings`, `print --vector-shadings` |
| know what became triangles | `EmfOutcome::shadings: EmfShadings` (`#[non_exhaustive]`, `Copy`) — `vector` (shadings written), `triangles`, bitmaps kept `declined_translucent`, `declined_too_many`, `declined_other`, and `declined()` (their sum); a shading written so leaves `gradients_rasterised` and `tally.shadings_rasterised`, so `print_fallback` no longer names it |
| print with chosen options | `pdfcer_emf::print_metafile_with(&view, &page, &RenderOptions, &EmfOptions)` — `print_metafile` with every `EmfOptions` field the caller's; with patches on, a page whose only problem was an approximation prints as a metafile |
| print, and keep the disclosure | `pdfcer_emf::print_export_with(&view, &page, &RenderOptions, &EmfOptions) -> Result<EmfExport, PrintMetafileError>` — `print_metafile_with` returning the whole `EmfExport`, so `outcome.diagnostics` (e.g. `icc_profiles_unmodelled`) reaches the print caller |
| why a page prints as an image | `EmfOutcome::print_fallback() -> Option<RasterReason>` — first of `SemiTransparentPaint`, `TransparencyGroup`, `BlendMode`, `Shading`, `Overprint`, `BlendingColourSpace`, `TilingPattern`, `ExtraRasters` (`#[non_exhaustive]`); `as_str()` / `Display` give the CLI's wording |

**What EMF cannot hold, and what the writer does** (each is a counter): no
per-primitive alpha → a translucent solid op is replayed into a bitmap and
written as `EMR_ALPHABLEND` (premultiplied BGRA, the GDI contract —
measured through `PlayEnhMetaFile`: a (0,0,128,128) pixel over white comes
back (255,127,127), the spec's answer); no blend modes → same, drawn
`Normal`; no general gradients → bitmap; images → bitmap; a transparency
group → one bitmap of the whole group with its mask and opacity applied;
dashes → pre-applied geometry (LibreOffice renders `PS_USERSTYLE` solid);
text → outlines unless `EmfText::KeepText` or `EmfText::EmbeddedFonts`. Coordinates are 0.01 mm logical units, `MM_TEXT`, no world
transform — the layout every consumer scales identically
(`D:\dev\rag\emf\`, the writer's reference).

**★ What the UI must disclose:** the counters above, by name; that drawing program's
EMF importer draws **nothing** for `EMR_ALPHABLEND` (a drawing program takes the SVG
from the same clipboard, so this only matters for a `.emf` file handed to
it); that LibreOffice 24.x ignores the fill rule (`nonzero_fills_multi_subpath`
may show holes there); and under `KeepText`, that an EMF **cannot carry a
font** — kept text is drawn in whatever installed face has the recorded name
(Standard-14 names map to Arial / Times New Roman / Courier New), so glyph
shapes are the consumer's, and a drawing program ignores `Dx` and re-lays the line out.
For the clipboard, outlines stay the right default.

**Separation plates as vector metafiles (`Pass 700.11`)**

| You want | Call |
|---|---|
| one EMF per ink | `pdfcer_emf::export_emf_plates(&doc, &page, &RenderOptions, &EmfOptions) -> Result<EmfPlates, RenderError>`; `export_emf_plates_view` for a live `DocumentView` |
| refuse a page whose plates would need pixels | `pdfcer_emf::export_emf_plates_strict(&view, &page, &RenderOptions, &EmfOptions) -> Result<EmfPlates, PlateMetafileError>` — `PlateMetafileError::Raster { ink, reason: PlateRaster }` names the first plate and why ("the Cyan plate needs pixels for image"); `::Export(RenderError)` when export failed |
| the result | `EmfPlates::Separated(Vec<EmfPlate>)` in `plates::render_plates` ink order (Cyan, Magenta, Yellow, Black, then spots in plane order), or `EmfPlates::Composite(Box<EmfExport>)` — the ordinary metafile — when the page has no inks, as `Plates::Composite` (`#[non_exhaustive]`) |
| one plate | `EmfPlate { ink: String, emf: Vec<u8>, outcome: EmfPlateOutcome }` |
| what each plate holds | `EmfPlateOutcome` — `width_pt`, `height_pt`, `ops` (vector paths written), `knockouts` (white paths), `knockouts_elided` (white paths dropped because nothing was painted beneath), `overprints_kept` (paints left off this plate so the ink beneath survives), `patches: PlatePatches` |
| what became pixels, per plate | `PlatePatches` (`#[non_exhaustive]`) — `images`, `shadings`, `soft_masks`, `transparency` (objects per cause that ink this plate), `rasters` (bitmaps written after merging), `cases()`; `PlateRaster::{Image, Shading, SoftMask, Transparency}` with `as_str()` / `Display` |

Each object is a path filled or stroked opaque grey at its tint on that plate
(`255 × (1 − tint)`; full tint is black). A knockout is paper white; an
overprinting paint (§11.7.4.3, `OPM` honoured, the same Table 149 rules the
pixel plates use) is left off the plates it does not paint. An object needing
pixels — image, shading, soft mask, transparency — becomes one
`EMR_ALPHABLEND` of the plate's own pixels over its box, counted only on plates
where the box holds ink; a box that is bare paper is clipped out with no
bitmap. `EmfOptions::raster_dpi` sets the scale and the patches' resolution;
the other options apply only to a `Composite` result. The metafiles carry no
ink label: the caller names them. CLI `export-image --format emf --emf-plates`
(`--emf-plates-strict` refuses), one `<name>_<ink>.emf` per plate.

**What the UI must disclose:** each plate's counters, by name; that the
greys in a patch are the plate render's (the ink's darkest channel) while a
vector path's grey is the exact tint; and that spots beyond the page's plane
ceiling are not plated (they show on the process plates, as on the pixel
plates).

**Traps**

- **Do not use `System.Drawing.Imaging.Metafile` as an oracle.** GDI+ has
  its own EMF player and it mis-plays `EMR_ALPHABLEND` (a premultiplied
  half-alpha pixel came back nearly opaque). Real GDI — `PlayEnhMetaFile`
  onto a DIB section, which is what the test suite drives through
  PowerShell P/Invoke — plays it correctly, and Office/Win32 targets are
  GDI.
- **Records/Bytes/Handles are back-patched and exact**; LibreOffice's loop
  bound is `Records`, its clamp is `Bytes`, a drawing program's object table is
  sized by `Handles`.
- **A metafile is a GDI handle on the clipboard, not bytes** — see §7.9.
- **A transparent PNG and an opaque one are different pastes.** Office
  composites the alpha over the slide; a `--background` makes every payload
  opaque, deliberately.

### 7.10a Flattening transparency over flat colours (`Pass 700.13`)

Crate **`pdfcer-flatten`** (`pdfcer_flatten::…`): platform-free, wasm32-clean,
no dependency on any other pdfcer crate. It turns a tree of flat-coloured
polygons with constant alpha, blend modes, overprint and isolated / knockout
groups into opaque atomic regions (ISO 32000-2 §11.4). `pdfcer-emf` uses it
behind `EmfOptions::with_vector_transparency`; any vector writer with no alpha
can.

| You want | Call |
|---|---|
| the regions and their colours | `pdfcer_flatten::flatten(&Group, Space, &dyn Inks, &Limits) -> Result<Vec<Region>, FlattenError>` |
| describe the scene | `Group { elements: Vec<Element>, isolated, knockout, alpha, blend }`; `Element::{Paint(Paint), Group(Group)}`; `Paint { shape: Shape, colour: Colour, alpha, blend: Blend, overprint: Option<Overprint> }`; `Shape { contours: Vec<Vec<Point>>, rule: FillRule }`, `Shape::intersection` for a clip |
| the blending space | `Space::{Rgb, Cmyk}` — `components()`, `is_subtractive()`, `paper()` |
| blend modes | `Blend` — the 16 of §11.3.5; `is_separable()` |
| overprint | `Overprint { tints: [Option<f32>; 4], model }` — per CMYK component the tint, or `None` to keep the backdrop's (Table 149 and `OPM` already applied); `model` picks the caller's `Inks` pair for an additive backdrop |
| RGB↔CMYK for additive overprint | `trait Inks { to_cmyk(model, rgb), to_rgb(model, cmyk) }`; `NaiveInks` is `k = 1 − max(r,g,b)` |
| bound the work | `Limits { max_paints: 64, max_regions: 1024, max_vertices: 200_000, max_depth: 32 }` (`Default`) |
| the result | `Region { contours (even-odd), colour, alpha, paints }` (`#[non_exhaustive]`) — `paints` are depth-first paint indices covering it; no region where nothing paints |
| why it refused | `FlattenError::TooComplex(Ceiling::{Paints, Regions, Vertices, Depth})` (fall back to pixels), `::Unsupported(&str)` (overprint inside a knockout group) |

The root group is the page group: its blend and isolation are ignored, its
alpha scales the result, and the caller composites each region over its
paper. Shape is 1 inside a polygon and 0 outside (no antialiasing, no soft
mask). A non-isolated group is evaluated over a clear backdrop and over its
backdrop, then §11.4.4's backdrop removal is applied; inside a knockout group
a nested group's shape is taken as its alpha. Overprint follows
`pdfcer-render`'s model (replace the named components, mix by alpha), which
§11.4.8 does not define for an additive group.

**What the UI must disclose:** that the colours are computed, not copied —
`EmfVectorised` and the CLI's `emf-vector:` line count them — and what was
left as pixels, by reason.

### 7.11 Exporting a page as DXF — versions and what each can carry (`Pass 376.0`, `Pass 377.0`)

`core [x] · cli [x] · gui [ ]`. `pdfcer_core::export::dxf::write_dxf(&PageObjects, &DxfOptions) -> (String, DxfOutcome)`;
CLI `pdfcer export-dxf … --dxf-version r12|r2000|r2004`.

| I want to… | set |
|---|---|
| the widest-read modern file (default) | `DxfOptions::version = DxfVersion::R2000` (`AC1015`) |
| AutoCAD 2004-era targets | `DxfVersion::R2004` (`AC1018`) — same entities and object graph as R2000 |
| old CAM / plotter / cutting software | `DxfVersion::R12` (`AC1009`) |
| the `$ACADVER` string of a choice | `DxfVersion::acadver()` |

`DxfVersion` is `Copy + Eq + Hash + Default`, `#[non_exhaustive]`.

**R2000/R2004 files carry the full object graph those versions require**:
`BLOCK_RECORD` (`*Model_Space`, `*Paper_Space`), `BLOCKS`, every entity
owned (`330`) by the model-space block record, and an `OBJECTS` section
with the root dictionary, `ACAD_LAYOUT` (Model + Layout1), `ACAD_GROUP`,
`ACAD_MLINESTYLE` and `ACAD_PLOTSTYLENAME`. `$HANDSEED` is above every
handle. Never `MATERIAL`, `MLEADERSTYLE` or group code 94 — AutoCAD LT 2004
refuses them. Verified with ODA File Converter (ACAD2000/2004/12) and an
`ezdxf` audit (zero errors, zero fixes).

**What R12 cannot carry, and the `DxfOutcome` field that says so:**

- **No SPLINE entity** → curves are flattened into the running
  `POLYLINE` within `arc_tolerance`; `splines_flattened` counts them
  (`splines` is then 0). Circles and arcs still fit to `CIRCLE`/`ARC`.
- **No units field** → `units_undeclared = true`. The coordinates are
  still in `DxfOptions::units`; the receiving program must be told.

**Text** is written pure ASCII in every version: non-ASCII becomes
AutoCAD's `\U+XXXX`, a character outside the BMP becomes `?`,
`$DWGCODEPAGE` is `ANSI_1252`.

**★ What the UI must disclose:** under R12, `splines_flattened` (curves are
no longer editable as curves) and `units_undeclared` (name the units the
operator must set on import). The CLI prints both to stderr.

---

### 7.12 Exporting tables as an Excel workbook (`Pass 380.0`)

`core [x] · cli [x] · gui [ ]`.
`pdfcer_core::export::xlsx::write_xlsx(&[Table], &XlsxOptions) -> Result<XlsxOutput, PackageError>`;
CLI `pdfcer export-xlsx in.pdf -o out.xlsx [--sheets table|page|single] [--numbers auto|us|european|off]`.
Input is `table_detect::detect_tables(..).tables` (01 §8.4.4). Output is
SpreadsheetML (ECMA-376 Part 1 §18) in an OPC zip (Part 2), deterministic
bytes, no new dependency.

| I want to… | set |
|---|---|
| one worksheet per table (default) | `XlsxOptions::sheets = SheetLayout::PerTable` — sheets `Table 1`, `Table 2`, … |
| one worksheet per page | `SheetLayout::PerPage` — `Page N`; its tables stacked, one blank row between |
| everything on one worksheet | `SheetLayout::Single` — `Tables` |
| numbers only when certain (default) | `XlsxOptions::numbers = NumberLocale::Auto` |
| read `1,234.56` / `1.234,56` | `NumberLocale::Us` / `NumberLocale::European` |
| every cell as text | `NumberLocale::Off` |

- A merged cell becomes a merged range with the text in its top-left cell.
- Header rows (`Table::header_rows`) are bold, and a cell with `\n` wraps.
- Column widths come from the column bands, at 5.25 pt per width unit,
  clamped to 3–80.
- With no tables, the workbook has one empty sheet (`sheets = 1, tables = 0`).
- `(12.50)` reads as −12.50.
- A leading zero (`007`), more than 15 significant digits, or any other
  character (`$5`, `12%`) stays text under every locale.

**★ What the UI must disclose.** Every table, merged cell and header row
is inferred (`DocumentTables::diagnostics.inferred()`). On top of that,
`XlsxReport` counts the following:

- `ambiguous_numbers` — `Auto` only. A cell with one separator followed
  by exactly three digits (`1,234`, `1.234`) means 1234 in one country and
  1.234 in another, so it stays text. Show the count, and offer the
  locale choice. The silent wrong value is Acrobat's worst documented Excel
  failure; this is the answer to it.
- `characters_dropped` — XML-illegal control characters.
- `cells_truncated` — cut at 32,767 characters.
- `cells_beyond_limits` — past row 1,048,576 or column 16,384.

**Traps.**
- `PackageError::TooLarge` means the package exceeds 4 GiB or 65,535 parts,
  because there is no ZIP64.
- Sheet names are fixed English strings, and the shell cannot rename them yet.

### 7.12a Exporting tables as an OpenDocument spreadsheet (`Pass 383.0`)

`core [x] · cli [x] · gui [ ]`.
`pdfcer_core::export::ods::write_ods(&[Table], &OdsOptions) -> Result<OdsOutput, PackageError>`;
CLI `pdfcer export-ods in.pdf -o out.ods [--sheets ..] [--numbers ..] [--pages ..]`.
It is §7.12 in another format. It takes the same `SheetLayout` and
`NumberLocale`, groups tables into the same sheets and applies the **same
number rule**, so a cell is a number in the `.ods` exactly when it is one in
the `.xlsx`. `OdsReport` has `XlsxReport`'s fields minus `cells_truncated`,
because an ODF cell has no length limit. Disclose the same counts as §7.12.

- Package (OASIS ODF v1.3 Part 2): `mimetype` first and stored (§3.3),
  `content.xml`, and `META-INF/manifest.xml` with `manifest:version="1.3"`
  on the root (§4.16.14.2). No `styles.xml`. The output validates against
  the official v1.3 RELAX NG schemas, and the bytes are deterministic.
- Cells:
  - Every cell carries `office:value-type`: `float` with `office:value`, or `string`.
  - A merge spans from its top-left cell, and every position it covers is a
    `table:covered-table-cell` (Part 3 §9.1.5).
  - Each line of a cell is its own `text:p`.
  - Runs of spaces, and a leading or trailing space, are written as `text:s`,
    because ODF would otherwise collapse or strip them (Part 3 §6.1.2). A tab
    is `text:tab`.
- Header rows are bold (Latin, Asian and complex scripts), and a multi-line
  cell wraps. Column widths are the column bands in points, clamped to
  15.75–420 pt (§7.12's 3–80 width units).
- `cells_beyond_limits` uses LibreOffice Calc's limits: 1,048,576 rows and
  16,384 columns. ODF itself has no limits.

### 7.13 Exporting text as a Word document (`Pass 381.0`)

`core [x] · cli [x] · gui [ ]`.
`pdfcer_core::export::docx::write_docx(&DocumentLayout, &[PageGeometry], &[Table], &DocxOptions) -> Result<DocxOutput, PackageError>`;
CLI `pdfcer export-docx in.pdf -o out.docx [--no-page-breaks] [--no-tables] [--structure auto|tree|layout]`.
Inputs: `block_layout::analyze_layout` (§7 block layout), `geometry[i]` for
`layout.pages[i]` (crop box + `/Rotate`, from `page_tree::pages_in`), and
`table_detect::detect_tables(..).tables` (pass `&[]` for none). For a
tagged file, the layout and tables from the structure tree (01 §8.4.5)
go in the same slots.
Output is WordprocessingML (ECMA-376 Part 1 §17) in the same private OPC
zip as §7.12: deterministic bytes, no new dependency.

The text flows (Acrobat's "flowing text" mode, not a positioned replica):

| Block | Word |
|---|---|
| `Heading { level }` | style `Heading n` (built-in, so the navigation pane and a TOC see it) |
| `Paragraph` | `Normal` + `w:jc` from `alignment` + first-line / hanging indent |
| `ListItem` | `List Paragraph`, marker kept as text, hanging indent |
| `Caption` | `Caption` |
| `RunningHeader` / `RunningFooter` | the page header / footer part, written once |
| `PageNumber` | a `PAGE` field (digits, or `\* roman` / `\* ROMAN`) in the header or footer, by which half of the displayed page it sat in |
| block whose centre is inside a table | replaced by the Word table |

- Page size is the first page's crop box as displayed (landscape when
  wider), margins 1 inch. A page break separates PDF pages unless
  `DocxOptions::page_breaks` is off.
- Tables: merged cells become `gridSpan` / `vMerge`, header rows repeat
  (`tblHeader`) and are bold, and column widths come from the column bands.
  A table is placed where its first replaced block was, or above the
  first block below it.
- Runs carry bold and size only where they differ from the body style
  (headings always carry their size).

**★ What the UI must disclose.** `DocxReport`:

- `inferred_blocks` — every block written, or folded into the header or
  footer, whose kind was inferred. The CLI adds the table inferences.
- `running_blocks` and `running_variants_dropped`. Only the first header,
  footer and page-number text is kept; alternating odd and even headers,
  or a chapter-title header, lose the other variants. This is the one
  place text is left out, so show it.
- `blocks_in_tables` and `tables_too_wide` (more than Word's 63 columns;
  left as text).
- `characters_dropped`.
- Also surface `DocumentLayout::diagnostics.runs_not_horizontal` and
  `runs_watermark_skipped`: text the layout never placed is missing from
  the file.

**Traps.**
- `PackageError::TooLarge` works as in §7.12.
- No images, no fonts, no colours. Block text joins lines with a space,
  and a hyphen at a line end is kept.

### 7.14 Exporting a page region with the viewer's state (`Pass 449.0`, G099)

`core [x] · cli [x] · gui [ ]`.
`pdfcer_region::extract_region::<EditSession>(view: &DocumentView, page: usize, rect: Rect, state: &RegionExport) -> Result<(Vec<u8>, RegionReport), RegionError>`;
CLI `pdfcer extract-region IN --page N --rect x0,y0,x1,y1 [--no-annotations] [--show-layer NAME]... [--hide-layer NAME]... -o OUT`.

Returns a one-page PDF (a full rewrite) with `/MediaBox` = `/CropBox` =
`rect` in default user space, before `/Rotate`. `/TrimBox`, `/BleedBox` and
`/ArtBox` are clamped to it, or removed if they lie outside it. Pass
`EditSession::view()` to include unsaved edits; the view is only read.
`export_svg_view` / `export_emf_view` / rendering on the result all draw the
same page, so this is the input for "export this region as SVG/EMF/PNG".

| I want to… | `RegionExport` |
|---|---|
| reproduce the viewer | `RegionExport::new().with_annotations(render.annotations).with_hidden_layers(ids)`; `ids` are the source view's OCG ids, the same set the shell renders with |
| obey the document's `/D` layer state | leave `hidden_layers` as `None` |
| no annotations | `.with_annotations(false)`: annotations, widgets and ce dimensions are removed |

**What the export does:**
- **Layers.** Every layer in the default configuration is resolved:
  hidden ones are deleted with their content, shown ones become plain
  content. The output has no optional content.
- **Annotations on.** Form fields, then annotations (ce dimensions
  included), are flattened into page content. An annotation that cannot be
  flattened is removed and named in `notes`.
- **Outside the rectangle.** Content is **removed**, not clipped, by applying
  redaction to the four bands around the rect (with no `/IC`, so nothing is
  painted). Form XObjects that cross the edge are inlined first, because
  redaction cannot cut inside a form. Forms wholly outside are dropped.

**At the edge (redaction semantics):**
- A glyph whose box crosses the edge is removed whole. Its advance is kept,
  so the surviving glyphs do not move.
- A stroked path is cut about one stroke width inside the edge.
- A fill is cut exactly at the edge.
- Image samples outside the rect are destroyed.

**Inside the rectangle:** content keeps its exact position. Streams are
re-serialized, and a clip path crossing the edge is kept whole.

**★ What the UI must disclose:** `RegionReport`, `#[non_exhaustive]`. The
fields are:

| Group | Fields |
|---|---|
| Layers | `layers_hidden`, `layers_kept`, `layer_content_removed` |
| Flattening and removal | `fields_flattened`, `widgets_flattened`, `annotations_flattened`, `ce_dimensions_flattened`, `annotations_removed` |
| Forms | `forms_inlined`, `forms_dropped`, `forms_kept_straddling` |
| Cutting | `glyphs_removed`, `paths_cut`, `paths_dropped`, `paths_uncut`, `clips_kept`, `images_cleared`, `images_removed`, `shadings_cut`, `shadings_uncut`, `unplaced_removed`, `unmeasured_text_removed`, `soft_masks_cut` |
| Kept whole | `soft_masks_kept`, `pattern_cells_kept`, `type3_procs_kept` |
| Boxes | `boxes_clamped` |
| Notes | `notes` |

`Ok` alone does not mean nothing outside the rect survives: **callers must
check `has_residuals()`** and show `notes` when it is true. It is true when
something outside the rect may survive: an uncut path or shading; a
crossing form that could not be inlined (one with `/Group`, with `/OC`, or
with an inline image that names a colour space); a soft-mask group
(`/ExtGState /SMask /G`) pdfcer could not read that shows text or images
outside the rect (`soft_masks_kept`); a tiling pattern whose cell shows text
or images (`pattern_cells_kept`); or a Type 3 font whose glyph procedures do
(`type3_procs_kept`). None of those three is cut. A readable soft-mask group
crossing the edge is cut in a copy (`soft_masks_cut`, not a residual).
Content whose position overflows `f64` (a composed `cm` too large) is
removed, counted in `unplaced_removed`; a text show whose `/Font` resource is
missing is removed unless its origin lies inside by more than one em per byte
of its string, counted in `unmeasured_text_removed`. Neither is a residual.

**Errors** (`RegionError`, `#[non_exhaustive]`):

| Variant | Cause |
|---|---|
| `InvalidRect` | not finite, or zero area |
| `PageOp` | bad page index |
| `Edit` | certified or encrypted document: flattening and layer removal refuse |
| `ImageNotCut { marks }` | image samples outside could not be destroyed, so the export is refused rather than keep them |
| `Content` / `Redact` / `Write` / `Reload` / `NoObjectNumber` | an intermediate revision failed |

## 13. Off-canvas content — find it, and cut it at the page edge (`Pass 294.0`)

`core [x] · cli [x] · gui [ ]`

`pdfcer_redact::offpage` — `scan_page`, `scan_model`, `scan_document`,
`offpage_bands`. Types: `PageScan { page_index, page_box, drawn, objects, inkless_overhang }`,
`OffPageObject { kind, bbox, how, text }`, `OffPage::{Fully, Partial}`,
`UnreadablePage = (usize, String)`. Constants: `DEFAULT_TOLERANCE_PT = 0.25`,
`BAND_MARGIN = 1.0`.

CLI: `pdfcer scan-offpage`, `pdfcer redact-offpage` — both take files, folders,
or both, one level deep unless `--recursive`.

### 13.1 ★★ The fact a shell needs first: moving something off the sheet is not deleting it

A page box (`/CropBox`, or `/MediaBox` when there is none — Table 30 makes the
crop box default to the media box) is what a reader **displays**. A content
stream may draw anywhere. Marks outside the box are **still in the file**: they
print on a larger sheet, they survive a page-box change, and **text among them
is still extractable and still searchable**.

Measured on the operator's own product library: **341 drawings, 176 affected,
471,840 fully-off objects and 1,152 crossing the edge.** This is not an exotic
case; it is what a CAD workflow leaves behind.

⇒ **`OffPageObject::text` is carried for exactly this reason.** *"There are 4
off-page objects"* invites a shrug; *"one of them reads `SUPERSEDED — DO NOT
BUILD`"* does not. A shell that shows the count and drops the text has thrown
away the half that changes a decision.

### 13.2 "No findings" and "I could not look" must not print the same way

`scan_page` returns `Result<PageScan, ContentError>` and `scan_document`
returns `(Vec<PageScan>, Vec<UnreadablePage>)` — the unreadable pages come back
**as a second list**, not silently dropped. `UnreadablePage` is a named type
rather than a bare tuple because the pair *is* the distinction: a page number an
operator can go and look at, and the reason pdfcer could not.

★ A shell that reports `scans.len()` clean pages without also reporting
`unreadable` tells an operator a document is clear when nobody looked at part of
it. This is the same `usize`-means-zero-means-none trap that `Pass 296.3` closed
on the redaction route.

### 13.3 `tolerance` — why it is not zero, and why raising it is not "finding less"

A hairline border stroked **exactly on** the page boundary overhangs by half its
line width. At `tolerance = 0` every such drawing reports its own border and
buries the real finding. `DEFAULT_TOLERANCE_PT` sits just above that overhang
and well below anything an operator would call off the page.

⚠ **The same tolerance must reach `offpage_bands`.** Passing the scan's
tolerance to the scan and zero to the bands gives **two answers to one
question** — pdfcer cuts content the scan just called clean. It was also the
feature's entire performance problem: a full-bleed scan reaching the page edge
*intersects* an exact band, so a multi-megapixel image is decoded and re-encoded
to clear a sliver. **Ten minutes became one** on the file that exposed it
(`Pass 294.1`).

### 13.4 The bands, and what `redact-offpage` actually does

`offpage_bands(&scan, tolerance) -> Vec<Rect>` returns four non-overlapping
rectangles covering everything outside the page box, bounded by the drawn
extent:

```text
       +---------------------------+   <- outer = drawn ∪ page box, padded
       |            TOP            |
       +------+-------------+------+
       | LEFT |  page box   | RIGHT|
       +------+-------------+------+
       |          BOTTOM           |
       +---------------------------+
```

Empty when nothing is drawn outside — four zero-area marks would be four
annotations that do nothing.

★★ **This is redaction machinery, not a clip.** An object crossing the edge is
**cut at the edge**: the off-page bytes leave the content stream and the on-page
part stays. A clipped path is a path whose data survives, which is the opposite
of the guarantee here (§12.5.6.23, and `ARCHITECTURE.md` §5's one deliberate
exception to minimal-diff).

### 13.5 ★ Traps

- **An empty text object is not content.** A redacted text run leaves a
  positioned but empty `BT … ET` husk whose bounding box still measures where
  the words were. Scanning a cleaned file used to report that husk as surviving
  off-page content — which reads as *"the removal did not work"* when it worked
  exactly. Objects that paint nothing are not counted, judged per run by glyph
  ink rather than by recovered text, so a font with no `/ToUnicode` still counts.
- **An image cleared past the edge is not counted again.** `redact-offpage`
  cannot move a placement, so a cleared image still *draws* across the page
  edge. `scan_page` decodes each image whose geometry crosses the edge and,
  when every sample outside the page box is paper (or fully transparent under
  its `/SMask`), counts it in `PageScan::inkless_overhang` instead of
  `objects`. The CLI prints the sum as `blank_overhang=`. A scanned sheet with
  a white margin a hair past the edge lands there too. `scan_model` has no
  samples and always reports 0. Measured on 17 re-cleaned drawings: 12
  residuals became 1 real glyph overhang plus 11 blank, at no scan-time cost.
- **A fully off-page image straddling two bands is removed**: coverage is
  tested against the union of the bands, not per band.
- **`scan-offpage`'s exit code is a verdict, not an early stop.** `0` when
  nothing was found, `1` when something was, delivered at the END of the run.
  Every file and every page is always scanned; a file that will not open is
  reported and the walk continues. (This wording was itself a defect once — the
  first release notes read as though the tool quit on its first finding.)
- **`redact-offpage` is destructive and the input is not recoverable from the
  output.** `--dry-run` reports and writes nothing; `--force` is required to
  overwrite, so a re-run after a partial batch **resumes** rather than redoing.
- **`--out-dir` preserves the input tree's shape**, so two drawings with the
  same file name in different product folders cannot overwrite each other.

## Appendix — capability → primary module → `FEATURES.md` state

| capability | primary path | core | cli | gui |
|---|---|:--:|:--:|:--:|
| ce dimensions (author, groups, scale, two-line) | `pdfcer_dimension` + `EditSession` | x | x | x |
| ce-dimension **style cascade** | `dimension::{resolve_style, style_provenance}` | x | x | x |
| ce-dimension **tolerance** | `dimension::tolerance` | x | x | x |
| Forms — fill / import / export / create / delete / rename / reset | `forms`, `forms_author`, `fdf`, `formcsv` + `EditSession` | x | x | x / ◐ |
| Forms — **flatten** | `EditSession::flatten_fields` | x | x | x |
| Forms — **move a widget** | `EditSession::move_widget` | x | x | x |
| Forms — **script census** | `form_script::{inventory, recompute}` | x | x | x |
| Annotations & markup | `annot`, `annot_author` + `EditSession` | x | x | x |
| Redaction — mark & apply | `redact` + `EditSession`; **proof in `pdfce-gui`** | x | x | x |
| Redaction — **unencrypted-wrapper warning** | `wrapper` | x | x | **[ ]** |
| **Region export** with the viewer's state (§7.14) | `pageops::extract_region` | x | x | **[ ]** |
| **OCR substrate** | `pdfcer_ocr` | **[ ]** | **[ ]** | **[ ]** |
| Print | `pdfcer-print` | x | x | x |
| **Imposition** (N-up / booklet / poster) | `pdfcer_print::imposition` | — | x | ⊘ |
| Rasterise a page | `pdfcer-render` | x | — | x |

### What the glyphs mean, and which document wins

| glyph | meaning |
|:--:|---|
| `x` | **reachable** from that shell — a real call site, not a plan |
| `[ ]` | not wired yet |
| `⊘` | **declined**, deliberately, by that shell — not a gap |
| `—` | the column does not apply |

★★ **`x` means REACHABLE, exactly as `docs/FEATURES.md` means it — not
"driven".** Those are different bars this project keeps apart on purpose, and
`FEATURES.md` records the stricter one in prose where it has it (*"confirmed
2026-08-19"*). A reader wanting "is it exercised by a harness that drives the
real binary?" must read `FEATURES.md`'s own row, not this column.

★ **`FEATURES.md` is authoritative here.** This appendix mirrors it, and a
mirror that disagrees with its source is worse than no mirror, because the
heading is what tells a reader not to go and check. If the two differ,
`FEATURES.md` is right and this table is stale — say so rather than reconciling
in the reader's head.

★★ **AND THE HALF THAT RULE IS MISSING, added 2026-09-12 after it bit within
six hours:** correcting a row *here* against a measurement is a **half-finished
correction** until the same correction lands in `FEATURES.md`. Six hours after
the paragraph above was written, this table's off-canvas row said `x` — measured
against the consuming shell's own call sites — while `FEATURES.md` still said
`[ ]`. By the rule above, the appendix was wrong; in fact `FEATURES.md` was the
stale one, and the rule was pointing the reader at the worse answer.

⇒ The consuming shell, which keeps three documents that quote each other's
counts and has been bitten by it seven times, put the general form better than
this project had:

> *A rule that names one file authoritative makes every correction to a mirror
> a half-finished correction. The mirror looks fixed, the rule points at the
> source, and the source is the thing nobody re-read. **The failure is
> invisible precisely because the rule is correct.***

> **Corrected 2026-09-11, and the correction is the reason the paragraphs above
> exist.** Six rows were stale. Two contradicted `FEATURES.md` outright
> (**flatten**, **move a widget** — both `[x]` there, both `[ ]` here). Four
> more claimed `[ ]` for capabilities the consuming shell measurably calls:
> the ce-dimension **style cascade** and **tolerance**, the forms **script
> census**, and **off-canvas content** — which has a whole dialog
> (`dialogs/offpage.rs`), a redaction route and an `UnreadablePage` disclosure.
>
> ★ **The off-canvas row was written on 2026-09-11 and was wrong the day it was
> written**, by the same hand, hours earlier. A `[ ]` in a table headed
> *"→ `FEATURES.md` state"* invites a future session to conclude nobody
> consumes a module and price a change accordingly.
>
> Reported by `pdfcer-gui`, which checked **every** `gui [ ]` row rather than
> only the failing ones and named the two that were correct — an audit that
> only reports hits is not an audit. Its verification was per **receiver**, not
> by bare name; re-checking it here by bare name found three of the four
> "absent", because the call sites import through a grouped `use`. That trap
> caught the reporter once on `page_objects` and caught the reader of the
> report immediately.
| **Off-canvas content** — scan & cut at the page edge | `pdfcer_redact::offpage` | x | x | x |

## 12. Stamp collection files — Acrobat-compatible custom stamps (`Pass 288.0`)

`pdfcer_core::stamp_file` — `read(&Document) -> StampCollection`,
`name_stamp_pages(&mut EditSession, &[(String, String)]) -> Result<CollectionWritten, EditError>`,
`stamp_name_string(internal, display)`. Types: `StampCollection { category:
Option<String>, stamps: Vec<StampEntry>, page_tree_error: Option<String> }` +
`is_stamp_file()`, `StampEntry { internal, display, dynamic, page_index }`,
`CollectionWritten { stamps_named, skipped }`.

★★ **`page_tree_error` decides what `page_index: None` MEANS** (`Pass
290.1`). `None` on an entry means *the collection names a page this document
does not have* — a broken collection. But when the page tree itself will not
walk, `read` can build no page list, so **every** entry comes back `None` for a
reason that has nothing to do with the stamps. `page_tree_error: Some(why)`
says that happened: **read nothing into any `page_index`**, and show `why`
instead of a per-stamp complaint. On the operator's own Acrobat-written
signature file, `stamp-list` printed `page=MISSING` on two stamps that were
perfectly fine; it now prints `page=UNKNOWN` and names the real cause on
stderr. Session verb: `EditSession::set_named_pages(Vec<Object>)`.
CLI: `pdfcer stamp-list <file>`, `pdfcer stamp-pack <file> --category NAME
--stamp "Internal=Display" ... -o <out>`.

**The format.** A stamp collection is an ordinary PDF — **one file per
category, one page per stamp**:

| what | where |
|---|---|
| category name | the file's `/Info` `/Title` |
| each stamp's names | catalog `/Names` → `/Pages` name tree (§7.7.4 Table 31), one string `internal=display` |
| dynamic marker | internal name begins `#` |
| dynamic machinery | AcroForm calculation scripts on the stamp's own page |

There is **no interchange format**: "export" is handing someone the PDF.

★★ **Every claim above is MEASURED in Adobe's own shipped files, not sourced
from the internet.** The feature-parity research reached this shape from
convergent community sources and **flagged two gaps by name** — where the
category name is stored (`/Title`? the filename? an Acrobat preference?) and
whether the `#` convention was real. Compatibility work built on secondary
sourcing is how a shipped feature silently fails to interoperate, so both were
closed by reading `…/Acrobat DC/Acrobat/plug_ins/Annotations/Stamps/ENU/`:

```text
StandardBusiness.pdf   /Info /Title (Standard Business)
                       catalog /Names << /Pages 239 0 R >>
                       239 0 obj << /Names [ (SBApproved=Approved) 244 0 R … ] >>
Dynamic.pdf            /Info /Title (Dynamic)
                       /Names [ (#DApproved=Approved) 29 0 R … ]
                       /AcroForm << /CO […] /Fields […] >>
```

★ **`/PieceInfo` is a red herring** — it appears in those files carrying
`/Illustrator` authoring data, nothing to do with stamps.

★★★ **PLACING one — `Pass 293.0`.** `Pass 288.0` delivered the container; a
custom stamp's point is its **artwork**, which is a page, and nothing could
draw one page onto another. So pdfcer could read the operator's own signature
stamps and could not stamp anything with them.

```rust
let placed = session.place_page_artwork(&collection.view(), stamp_page, page_index, rect)?;
```

CLI: `pdfcer place-stamp <in> --from <collection.pdf> (--stamp NAME | --stamp-page N)
--page N (--at X,Y | --rect x0,y0,x1,y1) -o <out>`. `--stamp` resolves through
the collection's own name tree, so an operator addresses a stamp the way
`stamp-list` prints it.

**The shape, and why:** the artwork becomes a **form XObject**, and the
placement is a `/Stamp` annotation whose `/AP` `/N` points at it — what
Acrobat writes, architecturally forced by §12.5.5 + §8.10
(`Acrobat_Features/markup__custom_stamp_placement_and_appearance_authoring.md`).
It stays **vector**, stays selectable/movable/deletable, and **never touches
the page's own content stream** (R47).

★ The rejected alternative is recorded because it is the obvious one: render
the stamp page and place a raster through `add_image`. Not Acrobat-compatible,
inflates a CAD drawing per stamp, does not survive zooming, and picks a
resolution nobody asked for.

| `PlacedArtwork` field | what it discloses |
|---|---|
| `scale_x` / `scale_y` / `distorted` | §12.5.5 maps `/BBox` onto `/Rect` with **independent** factors, so a rectangle of the wrong proportions stretches the artwork. **That is normative behaviour, not a pdfcer shortcut** — Acrobat's drag-placement lands in the same algorithm. pdfcer's addition is saying so |
| `objects_imported` | the artwork's resource closure copied in — a stamp page referencing a 4 MB font is what grew the file |
| `resources_renamed` | **always 0**, by construction: §8.10 forbids promoting a form XObject's resource names into the host page, so collisions are structurally impossible |
| `source_annotations_ignored` | annotations on the stamp page are not page content and do not travel |
| `source_widgets_ignored` | ⚠ **the dynamic-stamp number** — Adobe's `Dynamic.pdf` stamps put their date/author text in AcroForm fields recomputed by JavaScript, so a dynamic stamp places its **design-time** text: correct as a picture, wrong as a promise |
| `transparency_group_carried` | the page's `/Group` travelled (§8.10.2 Table 96 allows one on a form) |

`--at X,Y` places at the artwork's own size — Acrobat's click-to-place — and
reports `distorted=0` by construction. `--rect` fills a box.

**As page CONTENT instead — `Pass 450.0`.** The same form XObject, drawn by a
new content stream appended to `/Contents` (`q a 0 0 d e f cm /Fx Do Q`,
§7.8.2) rather than becoming an annotation's appearance:

```rust
let placed = session.place_page_content(&source.view(), source_page, page_index, rect)?;
```

CLI: `place-stamp … --as-content` (the output line says `content=N` where a
stamp says `obj=N`). Returns `PlacedPageContent`: the `PlacedArtwork`
disclosures above, with `content_id` (the appended stream) in place of
`annot_id`. The `cm` maps the source crop box onto `rect` exactly as §12.5.5
maps a stamp's `/BBox` onto its `/Rect`, so both render the same pixels.
Additive: existing content streams stay byte-verbatim (wrapped in `q`/`Q`
streams when unbalanced, as every content overlay is); the form's own
`/Resources` keep its `/F1` apart from the page's. Gates as `add_svg`
(ModifyContents, certification, hidden objects); a zero-area `rect` is
`ImageRectDegenerate`. One undo entry, `CommandKind::PlacePageContent`. Not
a comment afterwards: it cannot be selected, moved or flattened as one.

**No `/Name` is written**: §12.5.6.12's vocabulary is closed and imported
artwork matches none of it; Table 181 makes the entry optional precisely so an
annotation with its own appearance need not claim a name.
⚠ **Whether Acrobat writes something there for a custom stamp — i.e. whether a
placed stamp remembers which stamp it came from — is an open GAP**, named
rather than guessed (R250). One artifact settles it: a PDF with a custom stamp
placed and saved. Acrobat **Reader** can place an existing custom stamp, so it
is obtainable without Pro.

★★ **The name tree is written in LEXICOGRAPHIC order, not page order.**
§7.9.6 requires it and Adobe obeys it: `SBApproved` names page 0 while
`SBCompleted` names page 4, so page order is demonstrably *not* tree order. A
writer that emitted page order would produce a tree a conforming reader may
binary-search wrongly.

⚠️ **A `/Names` dictionary that already exists keeps its other trees.**
`Dynamic.pdf` carries `/JavaScript` beside `/Pages`; replacing the dictionary
wholesale would silently delete the document-level JavaScript its dynamic
stamps need.

⚠️ **A stamp naming a page the document does not have is SKIPPED and named in
`CollectionWritten::skipped`**, never written — a name tree pointing at nothing
is a stamp that appears in a picker and then draws no page.

⚠️ **Dynamic stamps are read and reported, never authored.** Their text comes
from AcroForm calculation JavaScript; placing one draws the design-time text.
`StampEntry::dynamic` says which is which so a caller is never surprised.

★ **`name_stamp_pages` does not draw the stamps.** A stamp's artwork *is a
page*, and pdfcer already has every verb for authoring pages; a function that
also drew artwork would be a second, worse page-authoring API existing only
here. The caller builds the pages — imported, drawn, or an existing
document's — and this names them.

## 14. Space audit — where a file's bytes go (`Pass 616.0`)

Read-only; no edit session. `pdfcer_optimize::space_audit` (CLI: `pdfcer audit-space`).

| Call | Returns |
|---|---|
| `space_audit::audit(&Document) -> SpaceAudit` | `file_bytes`; `categories` (every `SpaceCategory`, zero rows included); `objects` largest first; `notes` |
| `space_audit::diff(&SpaceAudit, &SpaceAudit) -> SpaceDiff` | per-category `before` / `after` and the two file totals |
| `SpaceAudit::bytes_in(SpaceCategory) -> u64` | one category's bytes |
| `ImageSpace::binding_ppi() -> Option<f64>` | effective ppi of the largest drawn placement (the lowest); downsampling to a target keeps that placement at it |
| `ImageSpace::binding_ppi_x() / binding_ppi_y() -> Option<f64>` | the per-axis minimum over placements; each axis resamples independently |
| `ImageSpace::binding_placement() -> Option<&ImagePlacement>` | the placement `binding_ppi` comes from (page, drawn size) |
| `ImageSpace::class() -> ImageClass` | `Indexed` (Indexed colour space), `Mono` (`/ImageMask` or 1 bpc), `Gray` (1 component), else `Color`; `ImageClass::from_name`/`as_str` use `color`, `gray`, `mono`, `indexed` |
| `ImageSpace.components: Option<u8>`, `ImageSpace.image_mask: bool` | colour components of `/ColorSpace` (ICCBased `/N`, DeviceN's name count; `None` when unresolvable) and `/ImageMask true` |

Contract:

- **The category bytes sum exactly to `file_bytes`.** Every byte belongs to
  one object or one gap. Gaps are `CrossReference` (xref tables, trailers,
  xref streams), `Superseded` (object bodies an incremental update replaced)
  or `FileOverhead` (header, EOLs, `%%EOF`).
- An object's `stored_bytes` is its `N G obj … endobj` span. A compressed
  object (`in_object_stream: Some(container)`) gets a share of its container,
  proportional to its decoded length, and the container is not listed itself.
- `category` is the role of the first root that reaches the object: page
  tree, then annotations and thumbnails, then the catalog, then the trailer.
  An object nothing reaches is `Unreferenced`.
- `ObjectSpace::pages` lists the pages (1-based) whose dictionary or
  inherited resources reach the object, never through `/Parent` or another
  page. The catalog, outlines and other document-level objects have none.
- `ImagePlacement::ppi_x/ppi_y` = pixels × 72 / drawn size in points, taken
  from the CTM at each `Do`, through nested forms. Soft masks and stencil
  masks inherit their parent's placements.

⚠️ **Placements come from page content only.** An image drawn only by an
annotation appearance has none, and `notes` says so. Show "not drawn by page
content", not "unused".

⚠️ `SpaceCategory`, and every struct here, is `#[non_exhaustive]`. Match
with a wildcard arm, and show `as_str()` for an unknown category.

## 15. Optimize — make a file smaller (`Pass 616.1`, decision 191)

`pdfcer_core::optimize` (CLI: `pdfcer optimize`). Three steps on an
`EditSession`; nothing changes until step 2, nothing is written until step 3.

| Call | Returns |
|---|---|
| `EditSession::plan_optimize(&OptimizeSettings) -> Result<OptimizePlan, OptimizeError>` | every encoding already performed in memory: `changes`, `skipped` (each with a `SkipReason`), `notes`, `cleanup: CleanupPlan`, `discard: Vec<MetadataItem>`, `discard_objects: Vec<ObjectDiscard>`, `unembed: Option<UnembedPlan>`, `resubset: Option<ResubsetPlan>`, `file_bytes`, `stream_saving()`, `font_saving()` (the unembed's `bytes_reclaimable()` plus the re-subset's `saving()`, each 0 when unplanned), `is_lossy()`, `removes_content()` (a clean-up, discard or font unembed is planned), `uses_brotli()` (a change writes `/BrotliDecode`, by a `brotli` stream action or an image's `encode=brotli`; `apply_optimize` then adds the PDF Association Brotli extension to the catalog's `/Extensions` `/PDFa`, keeping other entries, and a note says so), `version_raise() -> Option<PdfVersion>` (the highest `ImageChange::raises_version`, or 2.0 when `uses_brotli()`; `apply_optimize` writes it to the catalog's `/Version` in the same undoable command, and `view().version()` reports it after) |
| `EditSession::apply_optimize(&OptimizePlan) -> Result<usize, OptimizeError>` | commits the plan as **one** undo entry, `CommandKind::Optimize { count }`; returns the count |
| `EditSession::save_optimized(&OptimizePlan, &SaveOptions, &RebuildOptions) -> Result<(OptimizedFile, Option<RebuildReport>), WriteError>` | pass the plan given to `apply_optimize`. `Smaller(bytes)` (a full rewrite, then the structure rebuild unless `RebuildOptions::is_none()`); `NotSmaller { bytes, original }` when it is not strictly smaller but the plan `removes_content()`, so the requested removal is written anyway; or `KeptOriginal { original, rewritten }` when it is neither. A caller keeping to the size rule alone treats `NotSmaller` as `KeptOriginal`. The report is `Some` whenever a rebuild ran |
| `EditSession::optimize_to_budget(&OptimizeSettings, max_bytes: u64, &SaveOptions) -> Result<BudgetFit, BudgetError>` | the least lossy step that fits `max_bytes` (Pass 616.9; `optimize::budget`): step 0 is the settings as given, steps 1 to 11 JPEG quality 80..30 then 200..72 ppi for colour and grey images, bisected; the chosen step is left applied as one command and its saved `file` returned; `met` false when step 11 still misses. See the editing file's row |
| `RebuildOptions { remove_unreferenced, merge_duplicates, object_streams, level, linearize }` | `all()` (= `Default`, level 9, `linearize` off), `none()`, `is_none()`; also `pdfcer_model::writer::rebuild(&Document, &RebuildOptions, &SaveOptions)` directly. `linearize` writes a linearized file (ISO 32000-2 Annex F, Fast Web View): parameter dictionary first, page 1 and what it needs, a hint stream (page offset and shared object tables, plus an outline table when there are outlines) locating every later page; inheritable page attributes are copied onto every page, no object streams are packed, the header is raised to 1.2 when lower. Objects are placed in the parts qpdf 12 assigns (a page claims what it uses ahead of outlines, thumbnails and other document-level users), so `qpdf --check-linearization` agrees. `save_optimized` writes it even when larger (`NotSmaller`). `WriteError::NothingToLinearize` when the document has no catalog or no page |
| `RebuildReport { objects_in, objects_out, unreferenced, merged, structural_dropped, dangling, object_streams, version_raised, linearized }` | input object numbers throughout; `merged` is `(dropped, kept)` pairs; `linearized` whether the output is linearized (`object_streams` is then 0) |
| `Preset::{Lossless, Standard, Screen, Print, Archive}.settings()` | starting settings (not `const`); `Preset::from_name` (accepts `mobile` for `Screen`), `as_str`, `ALL`. Images: lossless/archive keep them; standard above 225 ppi to 150 at quality 60; screen above 144 to 96 written as JPEG at 80 (palette images get `encode=auto`); print above 450 to 300 at 80. 1-bit images get their own rule (above 450 to 300; print 900 to 600) with `encode=auto`. Rules use `Selector.image_classes`, so a caller's later rule overrides them field-wise |
| `OptimizeSettings { streams, images, content, rules, objects, allow_signed, structure, cleanup, discard, smooth_tolerance, unembed, resubset }` | default action; `images: ImagePatch` (every image; `ImagePatch::new()` = none; profile key `images`); `content: Option<ContentPatch>` (every content stream; `None` = none; profile key `content`, CLI `--content [SPEC]`); ordered `Rule { select: Selector, action }`; per-object `BTreeMap<ObjId, StreamAction>`; signed override; `structure: RebuildOptions` (`new()` = `none()`, every preset = `all()`; profile keys `remove-unreferenced`, `merge-duplicates`, `object-streams`, `linearize`, CLI `--linearize`, which conflicts with `--keep-structure`); `cleanup: CleanupOptions`; `discard: DiscardOptions`; `smooth_tolerance: f64` (page points a `SmoothLines` curve may stray; `DEFAULT_SMOOTH_TOLERANCE` = 0.1; not a positive finite number smooths nothing; profile key `smooth-tolerance`, CLI `--smooth-tolerance`); `unembed: Option<UnembedRequest>` (`None` = keep every font; profile keys `unembed-fonts` = `"all"` / names / `[]`, `unembed-font-ids`, `keep-subset-tag`, which must follow one of them); `resubset: Option<ResubsetFonts>` (`None` = cut no font program; `ResubsetFonts::new(&'static dyn FontResubsetter)`, the cutter a shell installs, merging copies of one face unless `.without_merge()`; profile keys `resubset-fonts` (bool) and `merge-font-subsets`, which must follow it; a parsed profile gives `ResubsetFonts::unbound()` (cutter `NO_RESUBSETTER`, refusing every program with token `no-cutter`, `is_bound()` false), so call `settings.install_resubsetter(cutter)` after `profile::parse`; it binds only an unbound request, and `.with_source(cutter)` swaps the cutter keeping `merge`); `compatibility: Option<PdfVersion>` (`None` = raise the version as changes need; `Some(t)` skips every change needing above `t` with `SkipReason::AboveCompatibility` / `ImageSkip::AboveCompatibility`, auto-JBIG2 never picked above it, and object streams left unpacked under 1.5 with a plan note; nothing the document already uses is removed and the declared version is never lowered; no profile key, CLI `--compat`) |
| `DiscardOptions` (Copy set of `MetadataKind` and `DiscardObject`) | `none()` (= `Default`, = `new()`'s), `all()` (every kind and class), `with(kind)`, `without(kind)`, `contains(kind)`, `with_object(o)`, `without_object(o)`, `contains_object(o)`, `is_none()`, `kinds()`, `objects()`; by name: `with_named(name)` / `without_named(name) -> Option<Self>` (a kind's or class's `as_str`, or `all`; `None` = unknown), `names()`, `known_names()` (for an error listing); presets: `Lossless`/`Archive` none, `Standard`/`Print` `Thumbnail`, `Screen` `Thumbnail` + `PieceInfo` + `ObjectXmp` + `AlternateImages`; profile key `discard = ["thumbnail", "bookmarks", …]` or `"all"`, replacing the parent's list |
| `DiscardObject` (`#[non_exhaustive]`, `ALL`, `as_str`, `from_name`, `Display`) | `Bookmarks` (`bookmarks`), `Tags` (`tags`), `PrintSettings` (`print-settings`), `AlternateImages` (`alternate-images`), `FormActions` (`form-actions`: SubmitForm, ResetForm, ImportData), `ExternalReferences` (`external-references`: GoToR, Launch, and GoToE or Thread with `/F`; URI stays). Actions are found under `/A` (not a Movie's), `/AA`, `/OpenAction`, `/NA`, `/PA` and inside `/Next` trees, and spliced out so the actions after one still run; `ObjectData` (`object-data`: `/O /UserProperties` attribute objects under a structure element's `/A`, inline elements in `/K` included, and the class map, with their revision integers, plus `MarkInfo /UserProperties`; skipped when `Tags` is also selected), `FormFields` (`form-fields`: widget annotations and `/AcroForm`, deleted not flattened), `Multimedia` (`multimedia`: Screen, Movie, Sound and RichMedia annotations, Rendition, Movie, Sound and RichMediaExecute actions, `/Names /Renditions`), `ThreeDModels` (`3d-models`: 3D annotations and GoTo3DView actions; one aimed at a RichMedia annotation counts as `Multimedia`). Annotations leave `/Annots` with their pop-ups, and structure `OBJR` references to them go unless `Tags` is also selected. `FlattenLayers` (`flatten-layers`: each layer visible in the default configuration is deleted keeping what it draws, via `delete_layer` with `KeepUnlayered`; hidden layers stay unless `MetadataKind::HiddenLayer` is also selected; a refusal such as `LayerInMembership` fails the run as `ObjectDiscardFailed`, nothing written). `SearchIndex` (`search-index`: the catalog's `/PieceInfo /SearchIndex`, the key PDF4QT and pikepdf remove; other `/PieceInfo` entries stay and an emptied `/PieceInfo` goes). `MergeImageFragments` (`merge-image-fragments`: consecutive `q a 0 0 d e f cm /Im Do Q` placements of same-width images matching in `BitsPerComponent`, `ColorSpace`, `Decode`, `ImageMask`, `Intent` and `Interpolate`, stacked edge to edge, become one Flate image drawn in their place; one item per page, located as `page 1: 20 strips into 1 image (16x40)`, `bytes` measured by merging; a run is refused for a soft mask, mask, `/OC`, `/Alternates`, `/OPI`, `/StructParent`, `/ID` or `/Metadata`, a DCT or other image-only filter, or a merge no smaller than the strips; a page is skipped when its `/Resources` is inherited or its `/XObject` dictionary is held by anything but pages; the strips' names are unbound and the strips deleted once nothing reaches them). `SmoothLines` (`smooth-lines`: in page content, runs of more than four `l` segments are refitted as `c` curves, or one `l` when straight, within `smooth_tolerance` measured both ways in page space; end points and corners sharper than 30 degrees stay, dashed paths are left, a run is rewritten only when shorter; one item per page, located as `page 1: 90 line segments into 6 curves (max deviation 0.086 pt)`; form XObjects are not smoothed). `ALL` has 14 |
| `ObjectDiscard { object, owner, location, bytes }` (`PartialEq`, not `Eq`) | one carrier: the class, the object holding it (the catalog, the image, or for actions any object holding one; one item per object, under the first class it removes), where in words (`object 5 0: SubmitForm, GoToR` for actions, `structure element 7 0` or `class map` for object data, `page 2: form-fields (3), multimedia (1)` for annotations, `layer 9 0: Notes` for a layer, whose `owner` is the group), and what leaves the file (the entries plus every object only they reached) |
| `CleanupOptions { invalid_links, invalid_bookmarks, unreferenced_destinations }` | `all()` (= `Default`), `none()`, `is_none()`; `new()` = `none()`; every preset turns on the first two, only `Screen` the third; profile keys `remove-invalid-links`, `remove-invalid-bookmarks`, `remove-unreferenced-destinations` |
| `CleanupPlan { links: Vec<BrokenLink>, bookmarks: Vec<BrokenBookmark>, destinations: Vec<Vec<u8>> }` | `is_empty()`; `BrokenLink { page_index, id, target }`; `BrokenBookmark { id, title, target: Option<BrokenTarget>, descendants }` (topmost deleted items only; each takes its subtree); `destinations` raw name bytes, sorted byte-wise |
| `BrokenTarget::{MissingPage(ObjId), UndefinedName(Vec<u8>)}` | `Display` is the reason line the CLI prints |
| `StreamAction::{Leave, Recompress { level }, Brotli { quality }, Image(ImagePatch), Content(ContentPatch)}` | `Brotli` is `Recompress` to one `/BrotliDecode` at quality 0–11 (`brotli` = 11); never chosen by a preset or `auto`, only readers supporting EXTN-BROTLI-1 open it (decision 194). `parse("recompress-6")` / `parse("brotli-5")` / `parse("image(ppi=150,method=average)")`, `to_profile_string()`, `is_lossy()` (an `Image` may be lossy when it sets `ppi` with a method other than `off`, `encode=jpeg`, or a `convert` other than `keep`; the plan's `ImageChange::is_lossy` says whether it was) |
| `ImagePatch { reset, method, ppi, above, encode, quality, chroma, progressive, min_saving_pct, convert, threshold, colors, predictor, keyed, version_raise, max_pixels, ssim }` (Copy, `#[non_exhaustive]`, every field `Option` but `reset`) | `new()`, `parse("image(...)")`, `validate()`, `Display` (the spelling `parse` takes, no spaces). Keys: `method` (`off`/`average`/`subsample`/`bicubic`/`lanczos`), `ppi` (target, ≥ 1), `above` (trigger, ≥ `ppi`), `encode` (`keep`/`auto`/`flate-N`/`jpeg`/`runlength`/`lzw`/`brotli-N` 0–11, `brotli` = 11/`ccitt`/`jbig2`), `quality` (1–100 or a `QUALITY_LEVELS` name: `minimum` 20, `low` 40, `medium` 60, `high` 80, `maximum` 95), `chroma` (`auto`/`444`/`420`), `progressive` (bare, `true`, `false`), `min-saving` (0–99 percent), `convert` (`keep`/`gray`/`bilevel`/`indexed`), `threshold` (`otsu`/`dither`/0–255, for `bilevel`), `colors` (`COLORS_RANGE` 2–256, for `indexed`), `predictor` (`off`/`png`/`auto`, for Flate, LZW and Brotli output), `keyed` (`subsample`/`skip`, default `subsample`: how a colour-key `/Mask` array image is downsampled), `version-raise` (`allow`/`refuse`, default `allow`: whether a named encoder newer than the document's version may raise it), `max-pixels` (≥ 1: an image drawn on no page is downsampled to at most this width × height, aspect kept), `ssim` (`SsimScore`, a decimal above 0 and at most 1, up to four places: JPEG output at the lowest quality reaching that SSIM; see below), `reset` (drop earlier image settings first). `validate()` refuses `bilevel` or `indexed` with `encode=jpeg`, and a zero `ppi`, `above` or `max-pixels` |
| `ContentPatch { reset, whitespace, numbers, redundant, round }` (Copy, `#[non_exhaustive]`, every field `Option` but `reset`) / `Whitespace::{Keep, Minimal}` / `Numbers::{Keep, Shortest}` | Pass 616.7. `new()`, `parse("content(...)")`, `Display`. Keys: `whitespace` (`minimal` default: only the separators two adjacent regular characters need, §7.2.2, no comments; the stream's leading and trailing white-space is kept as one `
`, since a `/Contents` array may split at any token boundary), `numbers` (`shortest` default: integers as integers, reals with no exponent, no trailing `.0`, no leading zero, used only when the result reads as the same `f32` and is shorter), `redundant` (`on` default: an empty bare `q Q` pair, an identity `cm`, and a setter of `w J j M d ri i Tc Tw Tz TL Ts Tr Tf`, the fill or the stroke colour that repeats what the graphics state already holds; `q`/`Q` save and restore the tracked state, text state persists across `BT`/`ET`, any other non-path, non-text operator forgets it), `reset`. Lossless: inside an array or dictionary operand (`TJ`, `d`, a `BDC` property list) numbers and separators follow `numbers` and `whitespace`, each nested number counted in `numbers_shortened`; strings, names, operators and inline images are copied byte for byte. Applies to page content (category `content-streams`), form XObjects and tiling patterns (`/PatternType 1`), never images or Type 3 glyph procedures. Encoded with the stream action the patches landed on when it is `recompress-N` or `brotli-N`, else `recompress-9`; generic filters only (`UnsupportedFilter`), never larger (`NotSmaller`), `Protected` and `BrotliUnderPdfa` as other actions. `round: Option<Rounding>` (`Rounding::{Off, Within(Tolerance)}`, `off` default, spelled `round=off` or `round=T`): **lossy**; rounds the operands of `m l c v y re`, a `Tm`'s `e f` and a `Td`'s offset to the fewest decimals (0 to 5, Annex C) that keep every point, every corner of a `re` and every text line start, within `T` user-space units, measured through the linear part of the CTM tracked across `q`/`Q`/`cm` (§8.4.4) and, for a `Td`, the text line matrix (§9.4.2). A `Td` is rounded toward the line's true start, carrying the error of the lines before it in the text object, so the drift never adds up; `TD` is left as written (it sets the leading), and a `q`, `Q` or `cm` inside a text object un-rounds that object; only a number whose rounded spelling is shorter and a different value is rewritten. Applies to page content: a page's `/Contents` streams run as if concatenated (§7.7.3.3, Table 30), so each later stream starts under the CTM the ones before it leave (the `q` stack included), and its tolerance is divided by that CTM's largest singular value (the most it stretches a move); a stream several pages draw takes the largest; `max_displacement` is reported in default user space. A form XObject starts at its `/Matrix` under the CTM at each `Do` (§8.10.1) and a tiling pattern at its `/Matrix` under the base of the stream whose resources name it, not that stream's CTM (§8.7.3.1), nested to any depth, taking the largest over every draw. A form or pattern that anything other than those resource dictionaries references (an annotation appearance, an `/SMask` group, a Type 3 font's resources), one drawn after an unknown matrix or with a `/Matrix` that is not six numbers, one named in a resource dictionary beside a stream that does not decode, and a page stream after one that does not decode or whose `cm`/`Q` effect is unknown, report `Unrounded::UnknownStart` (JSON `"unknown-start"`); within a stream, a `cm` without six numbers or an unmatched `Q` stops it (`Unrounded::UnknownMatrix`). `Tolerance::from_units(f64) -> Option<Tolerance>` (above 0, at most `Tolerance::MAX_UNITS` = 72, at least one millionth; held in millionths so the patch stays `Eq + Hash`), `as_units()`. `is_lossy()` is true exactly when `round` is `Within` |
| `PlannedChange.content: Option<ContentChange>` | `ContentChange { decoded_before, decoded_after, operators_removed, numbers_shortened, numbers_rounded, max_displacement: f64, unrounded: Option<Unrounded>, encoded_as: StreamAction }` (`#[non_exhaustive]`, `PartialEq` but not `Eq`): decoded bytes before/after, operators removed (their operands with them; a removed `q Q` pair counts 2), numbers written shorter, coordinates rounded and the farthest any point moved (user-space units, `0.0` when none; `PlannedChange.lossy` is true when `numbers_rounded > 0`), why rounding stopped or never started, and `Recompress { level }` or `Brotli { quality }`. The change's `action` is `Content` with every key set |
| `ResampleMethod::{Off, Average, Subsample, Bicubic, Lanczos}` / `ImageEncode::{Keep, Auto, Flate { level }, Jpeg, RunLength, Lzw, Ccitt, Jbig2}` / `Chroma::{Auto, Full, Half}` | `ALL`, `as_str`, `from_name`, `Display`; default `Bicubic`; `Keep` = when a resample forces re-encoding, Flate level 9 from a generic source and JPEG from a JPEG source; `Auto` = the smallest lossless candidate (below), JPEG kept as JPEG; `Chroma::Auto` = 4:4:4 at quality ≥ 90, else 4:2:0 (`Full` 4:4:4, `Half` 4:2:0; CMYK is always 4:4:4) |
| `ImageConvert::{Keep, Gray, Bilevel, Indexed}` / `Threshold::{Otsu, Fixed(u8), Dither}` / `COLORS_RANGE` | `ALL`, `as_str`, `from_name`, `Display`; defaults `Keep`, `Otsu`, 256 colours. `Gray` = 8-bit `/DeviceGray`; `Bilevel` = 1-bit `/DeviceGray` by Otsu's threshold, a fixed one (above it is white) or Floyd–Steinberg dither; `Indexed` = `/Indexed` over the source's colour space by median cut, 1/2/4/8 bits by entry count |
| `Predictor::{Off, Png, Auto}` | `ALL`, `as_str`, `from_name`, `Display`; default `Auto`. How Flate-written samples are compressed: plain, `/Predictor 15` (each row PNG-filtered by the minimum-sum-of-absolute-differences heuristic, the tag written per row), or both with the smaller kept (plain on a tie) |
| `KeyedResample::{Subsample, Skip}` | `ALL`, `as_str`, `from_name`, `Display`; default `Subsample`. A colour-key image (ISO 32000-2 §8.9.6.4 keys match raw samples) is downsampled by nearest pixel whatever `method` says, keeping its bpc, so every output sample is a source sample and the key masks what it masked; the change's `settings.method` reports `subsample`, sourced from `keyed`. `Skip` leaves it as `ColourKey(Resample)` |
| `VersionRaise::{Allow, Refuse}` | `ALL`, `as_str`, `from_name`, `Display`; default `Allow`. `Allow`: `encode=jbig2` in a document below PDF 1.4 (or `encode=brotli` below 2.0) is written and the plan records the raise. `Refuse`: the image is skipped with `VersionTooLow`. `auto` never raises, whatever this says |
| `ResolvedImage { method, ppi, above, encode, quality, chroma, progressive, min_saving_pct, convert, threshold, colors, predictor, keyed, version_raise, max_pixels, ssim }` | the folded settings, each a `Sourced<T> { value, source }` with `SettingSource::{BuiltIn, Streams, Images, Rule(n), Object}` (`Display` `default`, `streams`, `images`, `rule {n+1}`, `object override`); `ppi`, `above`, `max_pixels` and `ssim` are `Option<Sourced<_>>`; `resamples()` (a `ppi` or `max_pixels`, and `method` not `off`), `trigger()` (`above`, else 1.5 × `ppi`, never below `ppi`), `to_patch()` |
| `PlannedChange.image: Option<ImageChange>` | `ImageChange { settings: ResolvedImage, size_before, size_after, binding: Option<ImagePlacement>, binding_ppi_after, encoded_as: ImageEncode, bpc: (u8, u8), jpeg: Option<JpegQuality>, conversion: Option<Conversion>, color_space: (String, String), predicted: bool, candidates: Vec<(ImageEncode, u64)>, raises_version: Option<PdfVersion>, flate_bytes: Option<u64>, resampled_with: Option<ObjId>, copies: Vec<ObjId> }` and `is_lossy()`: pixel sizes `(w, h)` (equal when only the encoding changed), the placement that limited a downsample (`None` when not resized) and its ppi after, the encoding written (`Flate`, `Jpeg`, `RunLength`, `Lzw`, `Brotli { quality }`, `Ccitt` or `Jbig2`; never `Auto`, which never tries Brotli), bits per component before/after, `JpegQuality { asked, used, source_estimate, ssim: Option<SsimPick> }`, the colour space before/after by family name (`Indexed DeviceRGB` for a palette), and `Conversion { to, from, formula, not_colour_managed, threshold, colors, exact }` (`is_lossy()` = not `exact`): the source family, the grey formula used (`None` for a palette), whether a CIE-based source was converted by device formula, the threshold used (`None` when dithered), the palette entries written, and whether the palette holds every colour; `flate_bytes` is, for LZW or Brotli output only, the Flate level 9 size of the same samples with the same predictor choice; `candidates` is, under `encode=auto` only, every candidate tried and its byte size in tie-break order (empty otherwise); `raises_version` is the version the filter written needs when it is above the document's (`jbig2`, 1.4; `brotli`, 2.0, which also adds the Brotli extension through `uses_brotli`; never under `auto`); `predicted` is whether the Flate, LZW or Brotli output carries `/DecodeParms << /Predictor 15 /Colors /BitsPerComponent /Columns >>`; `resampled_with` is, for a `/Matte` soft mask, the parent image whose new size it took; `copies` names byte-identical images planned with this one (empty unless `merge_duplicates`). `is_lossy()`: resized, JPEG written, or a lossy conversion; with no conversion, a narrowed `bpc`. `PlannedChange.lossy` is this |
| `optimize::estimate_jpeg_quality(&[u8]) -> Option<u8>` | the IJG quality (1–100) whose scaled T.81 Table K.1 matches the table of the first frame component, before the first scan; `None` for non-IJG tables (mozjpeg, Photoshop) or malformed data. Never reads past the slice |
| `SkipReason::{Unplaced, BelowMinSaving { before, after, pct }, ImageUnsupported(ImageSkip), BrotliUnderPdfa, Content(ContentSkip), AboveCompatibility { what: &'static str, needs, target }}` | `AboveCompatibility`: a `brotli` stream action under a `compatibility` below 2.0 (`Display` `Brotli needs PDF 2.0, above the compatibility target 1.7, kept`).  `Content(ContentSkip::Mismatch)` (`Display` `not compacted: …`): a rewrite that did not re-read as the same operations (operators and inline images byte-equal, operands equal by value, same count); the stream is kept, and it is a defect to report. `BrotliUnderPdfa`: a `brotli` action on a file claiming PDF/A; an image drawn nowhere has no ppi to measure, under a `ppi` and no `max-pixels`; a rewrite saving under `min-saving`; an image the settings ask to rewrite that is not rewritten (`Display` `not rewritten: …`) |
| `ImageSkip` (`#[non_exhaustive]`; `Clone`, `Eq`, `Hash`, `Display`) | why `ImageUnsupported`, matchable so a shell can word and group it: `MatteMask`, `MatteParent`, `MatteMaskFailed { mask }`, `ColourKey(ImageStep)`, `SoftMaskConvert`, `MatteParentConvert`, `NotAudited`, `UnknownComponents`, `InvalidSize`, `SizeChanged`, `OneBitAsJpeg`, `PaletteAsJpeg`, `ReducedAsJpeg`, `JpegComponents`, `JpegMismatch`, `JpegEncode(String)`, `LzwUnderPdfa`, `LzwEncode(String)`, `BrotliUnderPdfa`, `BrotliEncode(String)`, `NotBilevel(ImageEncode)`, `NotBilevelOverride(ImageEncode)`, `VersionTooLow { encode, needs: PdfVersion, document: PdfVersion }`, `AboveCompatibility { encode, needs, target }` (the encoder needs above `OptimizeSettings::compatibility`; checked before `version-raise`), `AutoNotSmaller { stored, min_saving_pct, candidates }`, `NoDefinedGrey { space }`, `BadColourSpace(String)`, `AlreadyJpeg { source_estimate: Option<u8>, asked }`; `Display` is the sentence the CLI prints |
| `ImageStep::{Resample, Convert, Jpeg}` (`#[non_exhaustive]`, `Copy`) | the step a colour key blocks |
| `Selector { categories, pages, min_bytes, max_bytes, filters, color_spaces, image_classes, min_ppi, max_ppi, ids }` | every set field must match (AND); `filters` entry `"none"` = unfiltered; `image_classes` and `min_ppi`/`max_ppi` (tested against `binding_ppi`) match images only; `PageRanges::parse("1-3,7,10-")` |
| `optimize::profile::parse(name, text, &mut resolve)` / `to_profile(&settings)` | TOML profile ⇄ settings; `extends` names a preset or (via `resolve`) another profile; `ProfileError { profile, line, message }` |
| `optimize::profile::parse_rule(spec)` / `parse_object(spec)` | one-line `key=value …` rule / `ID=ACTION` override, the forms the CLI takes |

Contract:

- **Precedence**, highest first: `objects[id]`, the last matching rule, the
  `images`, the default `streams`. They fold in the order streams, images,
  rules, object: `leave`,
  `recompress-N` and `brotli-N` replace the whole state, an `image(...)` patch sets
  only the keys it names (so `image(method=off)` on one object keeps the
  rest). A patch over `recompress-N` encodes Flate level N; over `leave`,
  `keep`. The UI should show each image setting with its `source`.
  Image settings for every image go in `images`, not `streams`: an
  `image(...)` in `streams` replaces a preset's `recompress-N`, so every
  non-image stream is left as stored. The CLI's `--streams "image(...)"`
  sets `images`. `content(...)` folds the same way into its own state
  (`content`, then the rules and object in order; `leave`, `recompress-N`
  or `brotli-N` after it clears it), and `--streams "content(...)"` sets
  `content`.
- **Image downsampling** (Pass 616.4 slice A): an axis is resampled only
  when its **binding** ppi (the lowest over every placement, i.e. the use
  drawn largest; `binding_ppi_x/y`) is above `trigger()`; output length =
  `round(len × ppi / binding)`, clamped to 1..=len, so the largest use lands
  at the target. Generic filters, or `/DCTDecode` last after them (else
  `UnsupportedFilter`); undecodable data is `Undecodable`. Indexed images take the nearest sample, never a blend; so does a colour-key
  `/Mask` array image (`keyed=skip`: `ImageUnsupported`); a `/Matte` pair follows the next
  bullet; never larger, then `min-saving`. An image drawn on no page
  (slice D4) is scaled by one factor to at most `max-pixels` pixels, each
  axis floored and at least 1; an axis held at 1 gives the other the rest
  of the budget, so the product never exceeds the cap. Every downsample is
  lossy and itemised in `changes` (rule 4).
- **Identical images** (slice D5): with `structure.merge_duplicates` on,
  images with the same dictionary and stored data are measured over every
  copy's placements, so all resample to one size and the rebuild keeps
  one. Each `ImageChange.copies` names the others (★ the UI says which
  images were planned as one; the CLI prints `identical to N G R`).
- **JPEG output** (Pass 616.4 slice B, decision 192): `encode=jpeg`
  rewrites an image as `/DCTDecode` at its size or resampled; a JPEG source
  resampled under `keep` stays JPEG. A JPEG whose pixels do not change is
  re-encoded only under `encode=jpeg` at a `quality` below its estimate;
  otherwise it is left as it is, silently under `keep` and as
  `ImageSkip::AlreadyJpeg` under `encode=jpeg` (also when no estimate is
  possible). Re-encoding a JPEG writes
  `min(quality, source_estimate)`; `JpegQuality` says which.
- **SSIM quality target** (Pass 616.9): `ssim=T` writes JPEG at the
  lowest quality in `1..=ceiling` whose SSIM against the samples being
  encoded (after any resample or conversion; a JPEG source's decoded
  samples) is at least `T`, found by bisection, each trial decoded by
  pdfcer's own decoder. The ceiling is `quality` when set, else 100, capped
  at a JPEG source's estimate; `JpegQuality.asked` is the ceiling and
  `used` the pick. SSIM is Wang et al. 2004 (11 x 11 Gaussian, sigma 1.5,
  K1 0.01, K2 0.03, valid windows; one whole-image window for a side under
  11): grey directly, RGB as BT.601 luma, CMYK as the lowest per-ink score.
  `SsimPick { target, achieved, met, trials }`: `achieved` is the written
  image's score rounded down to a ten-thousandth; when `met` is false the
  ceiling missed the target and was written anyway (the closest). Under
  `ssim`, a JPEG whose pixels do not change is re-encoded too, still
  subject to never-larger and `min-saving`. `SsimScore` holds
  ten-thousandths: `parse`, `from_ten_thousandths`, `from_f64_floor`,
  `ten_thousandths`, `to_f64`, `Display` (`0.98`).
- Refused as
  `ImageUnsupported`: image masks and 1-bit images, Indexed, colour-key
  `/Mask`, component counts other than 1/3/4. `/Decode` and `/ColorSpace`
  are kept (an inverted CMYK `/Decode` keeps its meaning); `/DecodeParms`
  is removed; 16-bit samples become 8 (`bpc` says so). A `/Matte` pair may
  change encoding at its size; it is resized only together (below). Every JPEG write is lossy
  and itemised. Huffman tables are always optimised.
- **RunLength output** (Pass 616.5 slice E1, decision 193): `encode=runlength`
  writes the samples as stored (packed, any depth, after any conversion)
  through `filters::runlength::encode` (ISO 32000-2 §7.4.5). Lossless, no
  `/DecodeParms`; the never-larger guard keeps the original when RunLength
  does not win, which on photographs and noise it does not.
- **LZW output** (Pass 616.5 slice E4, decision 193): `encode=lzw` writes
  `/LZWDecode` with `/EarlyChange 1` (omitted, the default) through
  `filters::lzw::encode` (ISO 32000-2 §7.4.4), PNG-predicted under the same
  `predictor` rule as Flate. Never chosen by pdfcer: no preset, `auto` or
  fallback writes it. `ImageChange::flate_bytes` gives the Flate size for
  the same samples (§7.4.4.1 NOTE 1: Flate is more compact). A document
  whose XMP identifies it as PDF/A (`pdfaid:part`; an output intent alone
  does not count) skips every LZW image with `ImageSkip::LzwUnderPdfa`
  (ISO 19005-1 §6.1.10, -2 §6.1.7.2, -4 §6.1.6.2).
- **Brotli output** (Pass 616.5 slice F2, decision 194): `encode=brotli[-N]`
  writes `/BrotliDecode` (EXTN-BROTLI-1, RFC 7932) at quality N (0–11, default
  11), PNG-predicted under the same `predictor` rule as Flate, with
  `flate_bytes` beside it. Only when named: no preset, `auto` or fallback
  writes it. Below PDF 2.0 it raises the version (`raises_version`) or, under
  `version-raise=refuse`, skips with `VersionTooLow`; the plan's
  `uses_brotli()` adds the extension to the catalog. A PDF/A document skips
  it with `ImageSkip::BrotliUnderPdfa`.
- **CCITT output** (Pass 616.5 slice E2, decision 193): `encode=ccitt`
  writes `/CCITTFaxDecode` Group 4 (`/K -1 /Columns /Rows`) through
  `image_codec::ccitt::encode_g4`, lossless, for 1-bit, 1-component output
  only: the source, or a `convert=bilevel` result. Any other image is
  skipped, as `ImageSkip::NotBilevel` for a rule or the `images` patch and
  `ImageSkip::NotBilevelOverride` (naming `convert=bilevel`) for the
  per-object override. Both polarities are coded and the smaller kept,
  with `/BlackIs1 true` only when that one wins (ISO 32000-1 §7.4.6
  Table 11); the decoded samples are the same either way, so `/Decode`
  and `/ImageMask` are kept as they are. No predictor.
- **JBIG2 output** (Pass 616.5 slice E3, decision 193): `encode=jbig2`
  writes `/JBIG2Decode` through `image_codec::jbig2::encode_generic`: one
  lossless generic region (template 0, typical prediction), no
  `/JBIG2Globals` and no `/DecodeParms`, for 1-bit, 1-component output only,
  skipped exactly as `ccitt` is (`NotBilevel` / `NotBilevelOverride`).
  `/Decode` and `/ImageMask` are kept. The filter is PDF 1.4 (ISO 32000-1
  §7.4.7). In a document declaring an earlier version (decision 193, Pass
  616.5 slice E6) the image is written and committing the plan sets the
  catalog's `/Version` to `/1.4` (ISO 32000-2 §7.7.2; the header is left
  byte-identical, and the effective version is the greater of the two), in
  the same undoable command, so it holds for incremental and full saves.
  ★ The UI must disclose the raise (the CLI prints `version: raised to PDF
  1.4 ...` and `"version_raise"` in JSON). `version-raise=refuse` skips the
  image with `ImageSkip::VersionTooLow` instead. The optimizer rewrites image XObjects only,
  so the inline-image ban never arises.
- **Auto output** (Pass 616.5 slice E5, decision 193): `encode=auto` codes
  the samples with every eligible lossless filter and writes the strictly
  smallest. Candidates, in tie-break order: Flate level 9 (with the
  resolved predictor), CCITT Group 4 and RunLength, then JBIG2; CCITT and
  JBIG2 only for 1-bit, 1-component output, JBIG2 only when the document
  already declares PDF 1.4. Never LZW, JPEG, JPX or an extension filter,
  and never a version raise. A JPEG source stays JPEG. A source the
  pipeline does not decode (CCITT, JBIG2, JPX), with no resize or
  conversion, is left as stored without a skip. When no candidate passes
  the size guard the image is kept with `ImageSkip::AutoNotSmaller`, whose
  text lists every candidate's size.
- **Format conversion** (Pass 616.4 slice C, decision 192): after
  `/Decode` (applied, then removed with `/D`), palette lookup and resampling
  at 8 bits, `gray` uses ISO 32000-2 §10.4.2.2 (`0.3R + 0.59G + 0.11B`) or
  §10.4.2.3 (`1 − min(1, 0.3C + 0.59M + 0.11Y + K)`); a CIE-based source is
  marked `not_colour_managed`. Samples are packed high bits first, rows
  padded to a byte (§8.9.3). A conversion with nothing to do is skipped
  (an image mask; `gray` on a 1-component non-indexed device or CIE grey;
  `bilevel` on 1-bit grey; `indexed` when the source palette is already no
  larger than `colors`). Under `keep`, a JPEG source converted to `gray`
  stays JPEG and `bilevel`/`indexed` become Flate. Refused as
  `ImageUnsupported`: a soft mask target (`a soft mask is not
  colour-converted`), a parent whose soft mask has `/Matte`, a colour-key
  `/Mask`, `Separation`/`DeviceN` to grey (`has no defined grey`), `Lab`
  and other unconverted spaces, and a bilevel or palette result asked to be
  JPEG after the fold.
- **PNG prediction** (Pass 616.4 slice D): `predictor` (default `auto`)
  applies whenever an image's output is Flate: a resample, a conversion,
  or `encode=flate` at its size. With `auto` or `png`, `encode=flate` on a
  generic-filter, audited image goes through the sample pipeline (decoded
  and re-encoded, the source's own `/DecodeParms` dropped) rather than a
  plain re-deflate; `predictor=off`, a JPEG source or an image the
  pipeline cannot read keeps the plain `Recompress` path, `image: None`.
  Prediction is lossless (ISO 32000-2 §7.4.4.4); the never-larger guard still
  applies to the result.
- **`/Matte` soft masks** (Pass 616.4 slice D): ISO 32000-2 §11.6.5.3
  requires a `/Matte` mask to keep its parent's size. When the plan
  resamples a parent whose `/SMask` has `/Matte`, is the same size, and is
  named by no other image, the mask is resampled to the parent's new size
  with the parent's `method`, whatever its own `ppi` says; its other
  settings are its own, with `convert` forced to `keep` and `min-saving` to
  0. Its `ImageChange.resampled_with` names the parent. If the mask's
  rewrite fails, the parent's change is withdrawn and the parent is skipped
  as `ImageUnsupported` (`its /Matte soft mask N G R could not be
  resampled with it`); at apply, neither half is ever written without the
  other. A `/Matte` mask shared by several parents still blocks resampling
  of all of them; either half may change encoding at its size. A soft mask
  or stencil `/Mask` without `/Matte` is resampled on its own settings,
  measured at its parent's placements.
- **Never larger**, twice: a stream whose result is not strictly smaller is
  `SkipReason::NotSmaller` and kept; a whole file that is not strictly
  smaller is `KeptOriginal` and must not be written over the input, unless
  the plan removes content (clean-up or discard): that is `NotSmaller` and
  is written, because the operator asked for a removal, not a saving. The
  CLI exits 0 then and prints `not smaller: kept anyway, because it removes
  what was asked for`; JSON `smaller` is `false` and `written` names the
  file. Exit 14 means nothing was written.
- Unselected objects are re-emitted byte-identical by the full rewrite,
  unless a structure rebuild runs: then every object is renumbered densely
  and re-serialised, stream data is copied as stored, and decoded content is
  unchanged. The rebuild drops what `/Root` and `/Info` cannot reach, merges
  identical streams, fonts, font descriptors, encodings, graphics states,
  arrays and plain values (never pages, page content streams, annotations,
  fields, layers, structure elements or the catalog), packs non-stream
  objects 100 per Flate object stream with an xref stream (raising the header
  to 1.5 if lower, §7.5.7/§7.5.8), never carries an input linearization
  dictionary, and writes a reference to a missing object as `null`. CLI:
  `--keep-structure`, `--keep-unreferenced`, `--keep-duplicates`,
  `--no-object-streams`, `--compression entire|structure|leave` (Acrobat's
  modes; "remove compression" is `export-structure`); the report's
  `structure` line / JSON key.
- **Refusals** (`OptimizeError::Refused`, all listed at once): `Signed` unless
  `allow_signed` (then a `notes` line says how many signatures break);
  `Encrypted` always (decrypt, optimize, re-encrypt).
- XMP metadata, object streams, xref streams and external-file (`/F`)
  streams are never rewritten (`SkipReason::Protected`).
- `Recompress` decodes only the generic lossless filters (Flate, LZW,
  ASCIIHex, ASCII85, RunLength) and re-encodes as Flate; any other filter is
  `SkipReason::UnsupportedFilter`.
- An object created in this session has no audit row, so only `ids`, size
  and `filters` selectors can match it.
- `apply_optimize` returns `StalePlan { id }`, committing nothing, if an
  object the plan rewrites changed after planning. Re-plan.
- **Navigation clean-up** (Pass 616.2) runs inside `apply_optimize`, in
  the same undo entry; `count` includes every removed link, bookmark
  (subtree included) and named destination. A destination is **broken**
  when it names an object that is not a page in the tree, or a named
  destination neither `/Dests` nor `/Names /Dests` defines; remote, launch,
  URI and other non-navigation targets, and a destination whose first
  element is not a reference, are never broken, and nothing is judged when
  the page tree cannot be walked. A bookmark goes only when it is broken (or
  only groups) **and** every child goes too, so no working bookmark is lost.
  A named destination is unreferenced when no `/Dest` or `/D` anywhere names
  it, directly or through another named destination. That clean-up is
  skipped, with a note, when the file holds JavaScript or the name tree
  cannot be read whole; when it runs, the surviving `/Names /Dests` tree is
  rewritten as one flat sorted leaf and a note warns that a link from
  another file (`#nameddest=`) to a removed name stops resolving. A
  certification forbidding structural change skips the clean-up with a note.
  `CleanupFailed { id, reason }` means a deletion failed; everything the call
  did is rolled back. CLI: `--keep-invalid-links`, `--keep-invalid-bookmarks`,
  `--keep-unreferenced-destinations`, `--remove-unreferenced-destinations`;
  the report's `cleanup` lines / JSON key.
- **User-data discard** (Pass 616.3) also runs inside `apply_optimize`, in
  the same undo entry: every `metadata_inventory()` item of a selected kind
  is removed through `remove_metadata` (the same code as `metadata remove`),
  and `count` includes each. A certification forbidding structural change
  skips it with a note; discarding `FormData` notes that fields go back to
  their defaults, `DocumentId` that a fresh identifier is written.
  `DiscardFailed { item, reason }` means an item could not be removed;
  everything the call did is rolled back. CLI: `--discard KINDS` adds to the
  preset's set, `--keep-data KINDS` takes away (both comma-separated or
  repeated, `all` accepted); the report's `discard` lines / JSON key.
- **Document-object discard** (Pass 616.3) runs in the same undo entry,
  each carrier counted once. `Bookmarks`: catalog `/Outlines`, plus a
  `/PageMode` or viewer-preference `/NonFullScreenPageMode` of `/UseOutlines`
  (the clean-up's broken-bookmark list is emptied, as every bookmark goes).
  `Tags`: `/StructTreeRoot`, `/MarkInfo`, every `/StructParent(s)`, an
  outline item's `/SE`, a GoTo's or destination's `/SD` (a GoToR/GoToE `/SD`
  stays); content `MCID`s stay (legal without a tree). First, every
  structure destination (an explicit destination naming a structure element,
  ISO 32000-2 §12.3.2.3) in a `/Dest`, an array `/OpenAction`, a GoTo `/D`
  or a named destination is rewritten to name the element's page by that
  clause's walk, operands kept, the first page when none is found; a GoTo or
  named destination left with only an `/SD` gets a `/D` built from it. The
  item's `location` then reads `catalog: N link(s) to a tag now go to its
  page` (`, M of them to the first page (the tag had no page)`). `PrintSettings`:
  viewer-preference `PrintScaling`, `Duplex`, `PickTrayByPDFSize`,
  `PrintPageRange`, `NumCopies`, `PrintArea`, `PrintClip`, `Enforce`.
  `AlternateImages`: an image's `/Alternates`, except an image under
  optional content (its base may be the hidden one). Each class has a note
  in `plan.notes` (tags: no longer tagged, PDF/UA and PDF/A level A claims
  void). `ObjectDiscardFailed { object, owner, reason }` rolls the whole call
  back. An embedded search index is not offered: no published spec names its
  key. CLI: the same `--discard` / `--keep-data` names; the report's
  `discard objects` lines / JSON `discard_objects`.
- **Font unembed** (Pass 616.6) runs after the discards, in the same undo
  entry, through `unembed_fonts` (the same code and refusal rules as
  `unembed-font`); `count` includes each font unembedded. A program it frees
  is dropped from `changes`, so it is not also recompressed. A document
  identifying itself as PDF/A plans nothing and gets a note (the standalone
  verb's acknowledgement is the override). Notes disclose the appearance
  change, the subset-tag rename, a program kept because another font shares
  it, and each name that matched nothing. `apply_optimize` returns
  `StalePlan` if the fonts would now be planned differently, and
  `UnembedFailed { reason }`, rolling the whole call back, if the unembed
  fails. CLI: `--unembed-fonts all|none|NAMES`, `--keep-subset-tag`; the
  report's `fonts` lines (each kept font with why) / JSON `fonts`.
- **Font re-subset** (Pass 616.6, `optimize::resubset`) cuts each embedded
  `/FontFile2` or `/FontFile3` program to the glyphs the document draws, by the
  `FontResubsetter` in `OptimizeSettings::resubset` (core holds no
  font-program code; the trait's `resubset(&ResubsetRequest { view,
  program, users: [FontUse { font, codes }] }) -> Result<ResubsetProgram {
  program, glyphs_kept, glyphs_total }, ResubsetRefusal { token, reason }>`
  must be a pure function of the request). Glyph IDs are kept and unused
  glyph records emptied, so content, `/Widths`, `/W`, `/Encoding` and
  `/CIDToGIDMap` are untouched. Codes come from a walk of page content,
  annotation appearances (N/R/D and states), forms, tiling patterns,
  soft-mask groups and Type 3 glyph procedures. `ResubsetPlan { targets:
  [ResubsetTarget { program, fonts, name_before, name_after, glyphs_kept,
  glyphs_total, before_bytes, after_bytes }], refused: [ResubsetRefused {
  font, name, why }] }`, `saving()`. Refusal tokens: `unreadable-content`
  (any walk fault refuses every font), `acroform-dr`, `unreferenced-user`
  (anything the walk did not see refers to the font, its descendant, its
  descriptor or the program), `format-deferred` (a `/FontFile` Type 1 program),
  `non-identity-cmap`, `font-not-indirect`,
  `program-direct`, `every-glyph-used` (the cutter kept every glyph),
  `not-smaller` (Flate-9 output not under the stored size),
  `unembedded-this-run`, `pdfa1-list-owed` (the document claims PDF/A-1,
  or a part other than 2/3/4, an untagged CIDFont without `/CIDSet` or
  Type 1 font without `/CharSet` would become a subset owing the list
  ISO 19005-1 §6.3.5 requires, and pdfcer cannot write it: the cutter
  refuses `present_glyphs`, the program kind disagrees with the CIDFont
  type, or a glyph name cannot go in a `/CharSet`), plus the cutter's own. The shipped cutter is
  `pdfcer_render::font::resubset::GLYPH_ZERO_RESUBSETTER`: it keeps glyph
  0, every glyph any §9.6.6.4 rung could pick for a shown code, kept
  composites' components and kept CFF glyphs' `seac` parts; empties a
  TrueType record or makes a CFF charstring a bare `endchar`; drops
  `DSIG`; refuses `cff-layout` (a CFF it cannot relocate), `collection`,
  `fstype-restricted`, `fstype-no-subsetting`, `malformed-glyf`,
  `unusable-font`, `unmapped-code` (a simple-font code no rung resolves).
  A descriptor's `/CIDSet` and `/CharSet` (ISO 32000-1 §9.8.3 Table 124,
  §9.8.1 Table 122) stay byte-identical: an emptied glyph is still present
  in the program, so the list stays true (ISO 19005-2 §6.2.11.4.2 requires
  a present list to be exact). The one list written is the one a cut makes owed: under a
  PDF/A-1 claim an untagged font lacking one gains a list of every glyph
  the cut program holds by structure, from
  `FontResubsetter::present_glyphs(&self, program: &[u8]) ->
  Result<PresentGlyphs, ResubsetRefusal>` (default: refuses
  `list-unsupported`; the shipped cutter reads TrueType and CFF).
  `PresentGlyphs` (`#[non_exhaustive]`): `Count(u32)` (TrueType, GIDs
  `0..n`), `Cids(BTreeSet<u32>)` (CID-keyed CFF, CID 0 included),
  `Names(BTreeSet<Vec<u8>>)` (name-keyed CFF, without `.notdef`). A
  CIDFontType2 gets a `/CIDSet` stream of the CIDs whose GID exists
  (identity: `0..numGlyphs`; a map stream: each CID it maps below
  `numGlyphs`), MSB first; a CIDFontType0 the charset CIDs, or CID 0 for
  a name-keyed program; a Type 1 font a `/CharSet` of the names in the
  font's order. `ResubsetTarget::listed: Vec<ObjId>` names the
  descriptors that gain one (empty unless the document claims PDF/A-1);
  the stream and the reference are in the run's undo entry. A rebuild
  under a PDF/A-1 claim packs no object streams (ISO 19005-1 §6.1.4
  forbids them and cross-reference streams), whatever
  `RebuildOptions::object_streams` says, and `plan_optimize` notes it.
  `apply_optimize` returns `OptimizeError::ResubsetFailed { reason }`,
  with everything it had committed undone, if writing a cut program, its
  fonts or a list fails. CLI: report line `<id> given the /CIDSet or
  /CharSet PDF/A-1 requires`, JSON `cut[].listed`.
  The program is written Flate (with `/Length1` when it had one), and the fonts, descendant
  CIDFonts and descriptors get one fresh six-letter tag over their stem
  (ISO 32000-2 §9.6.4), in the run's one undo entry; a cut program is
  dropped from `changes`. Notes disclose the glyphs kept and that text
  typed later in these fonts needs the missing glyphs embedded again. A
  PDF/A document is cut like any other: the cut changes no structural
  glyph set, so its existing lists and veraPDF verdict stay as they were. `apply_optimize`
  returns `StalePlan` if any object it rewrites changed or a re-plan
  differs. CLI: `--resubset-fonts`; the report's `resubset` lines (each
  cut with glyphs kept, each refusal with why) / JSON `resubset`.
- **Merging copies of one face** (Pass 616.6, on by default;
  `ResubsetFonts::without_merge()` turns it off, `merge: bool`). Programs
  whose fonts name one face (the subset tag and a Type0 `-Identity-H`/`-V`
  suffix stripped) and that the cutter cut or refused only as
  `every-glyph-used`/`not-smaller` are offered to
  `FontResubsetter::merge(&[&[u8]]) -> Result<ResubsetProgram,
  ResubsetRefusal>` (default: refuses `merge-unsupported`). The shipped
  cutter merges only TrueType programs, with one glyph count and `loca` format
  whose tables all agree except `glyf`, `loca`, `DSIG` and `name` (`head`
  compared without its checksum and dates), keeping every glyph ID and
  refusing `different-face` when any table or a glyph record two copies
  both carry differs. The merged program replaces the first copy's
  (`ResubsetTarget::merged: Vec<ObjId>` lists the others); the other
  descriptors' `/FontFile2` are repointed at it, every font gets one
  fresh tag, and the merged-away programs are deleted, all in the same
  undo entry. A group that cannot merge is listed in
  `ResubsetPlan::unmerged: [ResubsetUnmerged { face, programs, why }]`,
  and its copies are then cut on their own. Notes count merges and
  unmerged faces. CLI: on with `--resubset-fonts`; `--no-merge-font-subsets`
  cuts each copy alone; report lines `<id> merged into <id>` and `copies of
  <face> not merged: <why>` / JSON `cut[].merged`, `unmerged`.

⚠️ **Disclose what `plan.skipped` and `plan.notes` say**, off-canvas, next
to the saving. A skip is not an error; a signature note is a destructive
consequence the operator chose.

⚠️ Every type here except `CleanupOptions` and `DiscardOptions` is `#[non_exhaustive]`; match
with a wildcard arm. Disclose `plan.cleanup` the same way as `skipped`: it
is content the operator did not name one by one.

## 16. Prepress — overprint use and the PDF/X claim (`Pass 631.0`)

Read-only; no edit session. `pdfcer_core::prepress` (CLI: `pdfcer inspect`).

| Call | Returns |
|---|---|
| `prepress::overprint_use(&DocumentView) -> OverprintUse` | `first: Option<ObjId>` (the page or stream whose `gs` first turns overprint on) and `unwalked: Vec<String>` (what the walk could not reach) |
| `OverprintUse::asks() -> bool` | `first.is_some()` |
| `OverprintUse::is_complete() -> bool` | a request was found, or every drawn stream was walked |
| `prepress::pdfx_claim(&DocumentView) -> Option<PdfxClaim>` | `None` when no carrier states a version |
| `PdfxClaim.level: String` | the claimed level, verbatim (XMP first, else Info; `PDF/X-1:2001` + Conformance `PDF/X-1a:2001` reads `PDF/X-1a:2001`) |
| `PdfxClaim.xmp_version / info_version / info_conformance: Option<String>` | each carrier as found |
| `PdfxClaim.output_intents: Vec<String>` | `/OutputConditionIdentifier` of each `/S /GTS_PDFX` output intent |
| `PdfxClaim::carriers_agree() / is_recognised() / has_output_intent() -> bool` | XMP and Info do not disagree; `level` is a registered value; a `/GTS_PDFX` intent exists |
| `prepress::pdfx_output_intents(&DocumentView) -> Vec<String>` | the same `/GTS_PDFX` intent list, with or without a claim; for a shell that counts an intent alone as PDF/X |
| `prepress::output_intent(&DocumentView) -> Option<DocumentOutputIntent>` (`Pass 757.0`) | the output intent pdfcer uses: the first `/OutputIntents` entry whose `/DestOutputProfile` is a stream with an integer `/N` that decodes (`/S` not consulted); `None` when there is none. The renderer's blending space, soft proofing and `ColourDestination::OutputIntent` read this same choice |
| `DocumentOutputIntent { profile: Arc<[u8]>, components: i64, subtype, condition_identifier, condition, registry_name, info: Option<String> }` | the decoded profile bytes, its `/N`, `/S`, `/OutputConditionIdentifier`, `/OutputCondition`, `/RegistryName` and `/Info` (ISO 32000-2 §14.11.5, Table 365); `#[non_exhaustive]` |

Contract:

- **Overprint** counts an `ExtGState` with `/OP` or `/op` true that a `gs`
  actually invokes (ISO 32000-2 §8.6.7, Table 57), or a shading pattern's
  own `/ExtGState` (§8.7.4.1, Table 75), anywhere drawn: page content,
  `/AP` N/R/D and their states, forms, tiling patterns, soft-mask groups,
  Type 3 glyph procedures. One merely listed in resources does not count.
  The walk stops at the first hit; a "no" parses every stream, so ask off
  the UI thread on a large file.
- **`asks() == false && !is_complete()` is "unknown", not "no".** Show it
  as such, with `unwalked`.
- **PDF/X** is a claim, never a conformance check. Carriers: Info
  `GTS_PDFXVersion` through X-3:2003; XMP `GTS_PDFXVersion` in namespace
  `http://www.npes.org/pdfx/ns/id/` from X-4 on (any prefix, element or
  attribute form). The Adobe `pdfx` namespace, the header and the Catalog
  `/Version` are ignored, and an output intent alone is not a claim.
  Source: spec RAG `pdfx/pdfx__ref__file_identification.md`.
- An unregistered value is passed through; show it with `is_recognised()`
  false rather than mapping it. A UTF-16 or undecodable XMP packet reads as
  stating nothing.

⚠️ Both structs are `#[non_exhaustive]`.

## 17. Preflight — profiles, findings, a report (`Pass 748.0`)

Read-only; no edit session. `pdfcer_core::preflight` (CLI: `pdfcer preflight`).
Fixups are separate verbs on the edit session; nothing here writes.

| Call | Returns |
|---|---|
| `preflight::run(&DocumentView, &Profile) -> PreflightReport` | every finding, with the default options |
| `preflight::run_with(&DocumentView, &Profile, &RunOptions) -> PreflightReport` | the same, with `max_findings` (default `RunOptions::DEFAULT_MAX_FINDINGS`, 25 000), a `cancel: Option<&AtomicBool>` checked before each page, and `progress: Option<&dyn Fn(done, total)>` called after each |
| `preflight::run_with_meter(&DocumentView, &Profile, &RunOptions, Option<&dyn CoverageMeter>) -> PreflightReport` | the same, with a rasteriser for `TotalAreaCoverage` rules (§27); `run_with` passes `None`, which makes every such rule `Incomplete` |
| `Profile::builtin(name) -> Option<Profile>` / `Profile::BUILTIN_NAMES` | built-ins by name: `digital-printing` (`Profile::digital_printing()`), `pdfua-1` and `pdfua-2` (`Profile::pdfua(part)`, §20), and the PDF/X levels `pdfx-1a-2001`, `pdfx-1a-2003`, `pdfx-3-2002`, `pdfx-3-2003`, `pdfx-4` (`Profile::pdfx(level)`, §21) | |
| `Profile::from_json(&[u8]) -> Result<Profile, ProfileError>` / `Profile::to_json() -> String` | the saved form of an edited profile; check names and parameters are tabled on `from_json` |
| `Profile { name, description, rules: Vec<ProfileRule> }`, `ProfileRule { id, check: Check, severity: Severity }` | rules run in order; ids are unique |
| `Check` | `ImageBelowPpi { min_ppi }`, `FontNotEmbedded`, `NoOutputIntent`, `NoTrimBox`, `ColourSpaceUsed { families: Vec<ColourFamily> }`, `SpotNotAllowed { allowed: Vec<String> }`, `OverprintUsed`, `StrokeBelow { min_width_pt }` (JSON `stroke-below`, Pass 748.2), `TransparencyUsed` (`Pass 748.1`, §19), `Encrypted`, `VersionAbove { max: PdfVersion }`, `PdfUa { part: PdfuaPart }` (JSON `"check": "pdfua", "part": 1`, §20), `PdfxRequirement { level: PdfxLevel, row: &'static str }` (JSON `pdfx-requirement` with `level` and `row`; §21), `TotalAreaCoverage { limit_percent, ppi }` (JSON `total-area-coverage`, `limit_percent` required, `ppi` 9–600 default 150; §27) |
| `PreflightReport { findings, dropped, pages_checked, page_count, cancelled }` | `fails()` = an `Error` finding or `dropped > 0`; `is_clean()`; `needs_person()` |
| `Finding { rule_id, severity, kind, page: Option<usize>, target, rect: Option<Rect>, message, measured: Option<Measure> }` | `page` 1-based, `None` for document-level; `Measure { value, limit, unit: MeasureUnit }` for measuring checks |
| `preflight::hairlines(&DocumentView, &Page, min_width_pt) -> Result<Vec<Hairline>, ContentError>` | every stroke printing below `min_width_pt` on its thinnest axis, or of width 0; `Hairline { target, line_width, axis_scale, width_pt, zero_width, rect }`, `width_for(min)` the user-space width that prints `min` |
| `FindingTarget` | `Document`, `Page`, `PageObject(i)` / `FormLeaf(i)` (indexes into `vector::decompose_page`'s `objects` / `leaves`, the same ones `hit_test` uses), `Annotation`, `Font`, `ColourSpace`, `Image`, `GraphicsState`, `StructElem` (each an `ObjId`) |

Contract:

- **`FindingKind::NeedsPerson` and `FindingKind::Incomplete` are never a
  pass.** Incomplete means the part the rule needed could not be read
  (unreadable content, a walk past its depth or event guard, an unreadable
  page tree); show it as "not checked", with `message`.
- **The cap drops, it does not stop.** `dropped` counts findings past
  `max_findings`; a run with drops `fails()`, so a capped list never reads
  as a smaller clean one.
- **Colour, spot and overprint rules walk what is drawn**: page content,
  forms, tiling and shading patterns, image `/ColorSpace` (not image masks),
  inline images, and each annotation's `/AP /N`. `Indexed` reports its base;
  `ICCBased` is classified by `/N`. Process names, `All` and `None` are not
  spots. Type 3 glyph procedures and soft-mask groups are not walked yet.
- **Image resolution** is measured from placement: pixels × 72 / the
  placed length of each axis; the worst axis is the measured value.
- **Fonts**: Type 3 always passes; an unreadable embedded program is a
  finding, naming why.
- **Hairlines** (`stroke-below`, `hairlines`): a stroke's printed width is
  its line width times the CTM's **smallest singular value** (the thin axis
  of the pen ellipse, ISO 32000-2 §8.4.3.2), in points of default user space
  (`/UserUnit` not applied). Width 0 is always a finding; `min_width_pt: 0`
  finds only those. Covers stroked paths on the page and inside forms; NOT
  Type 3 glyphs, tiling-pattern cells, annotation appearances or stroked text
  (`HAIRLINES_NOT_COVERED`, the sentence to show). `Measure` is `Points`.
  The fixup is `EditSession::fix_hairlines` (`02` §2).

⚠️ `Check`, `ColourFamily`, `FindingTarget`, `MeasureUnit`, `ProfileError`,
`Finding` and `PreflightReport` are `#[non_exhaustive]`.

## 18. Ink Manager — list, alias, spot to process (`Pass 748.3`)

`pdfcer_core::prepress` (CLI: `pdfcer inks`, `alias-ink`, `spot-to-process`).
The two edits are `EditSession` verbs (`02-editing-and-saving.md` §1.36).
Unlike Acrobat, which applies the Ink Manager only at output time and drops
aliases on spot to process, both are document edits with a report.

| Call | Returns |
|---|---|
| `prepress::inks(&DocumentView) -> InkList` | every colorant a `Separation`/`DeviceN` space names, process first (CMYK order), then spots by name |
| `InkList { inks: Vec<InkUse>, complete: bool }` | `complete` is false when a `DeviceN` space names more than 32 colorants (only the first 32 are read, ISO 32000-1 Annex C) or a space is nested past the walk; say so beside the list |
| `prepress::ink_name_bytes(&str) -> Option<Vec<u8>>` | the bytes an `InkUse::name` spelling stands for; `None` for a `#` without two hex digits |
| `InkUse { name, kind: InkKind, alternates: Vec<String>, pages: Vec<usize>, uses }` | `name` is UTF-8 with `#` and non-UTF-8 bytes as `#XX` (ISO 32000-1 §7.3.5), so distinct names stay distinct; `alternates` by family, sorted (more than one: the definitions disagree; an unreadable alternate is left out); `pages` 1-based, empty when defined but never drawn |
| `InkKind` | `Process` (`Cyan`/`Magenta`/`Yellow`/`Black`), `Spot` |
| `InkSelection` | `All`, `Only(Vec<String>)` (names spelled as `InkUse::name`, compared exactly after decoding); `selects(&[u8]) -> bool` |
| `InkEditReport { changed, spaces, paints, images, shadings, lookups, refused: Vec<InkRefusal>, overprint_lost: Vec<ObjId>, disclosures }` | `changed` is every object written; `is_empty()` when none |
| `InkRefusal { object: Option<ObjId>, ink, reason }` | one sentence per thing left as it was |

Contract:

- **Alias** renames the colorant in every space naming it (§8.6.6.4,
  §8.6.6.5), `DeviceN` `/Colorants`, `/MixingHints /Solidities`, `/DotGain`,
  `/PrintingOrder` (§8.6.6.5, Table 71) and `/SeparationInfo
  /DeviceColorant` (§14.11.4). Each space keeps its alternate and tint
  transform; a disclosure says when the two names were defined with
  different alternates. A `DeviceN` naming both inks is refused (two
  components of one ink), and protects every object it reaches through its
  names and attributes: a rename that would change one refuses the whole
  alias (`InkAliasRefused`), as does a search cut short. A reference
  naming the ink is replaced by the new name, so a shared name object is
  never rewritten. Content streams are never rewritten.
- **Spot to process** converts a space only when every spot it names is
  selected, its alternate is literally `DeviceCMYK` and its tint transform
  has n inputs and 4 outputs. Content colour operators become `k`/`K` (an
  initial colour from `cs` is every tint 1.0); image samples become 8-bit
  `DeviceCMYK` (Flate); `Indexed` lookups are converted in place; axial and
  radial shadings get a 64-segment stitching function (disclosed). The
  spaces' own arrays stay, so anything not reached still draws correctly.
- **Refused, in the report, never guessed past:** a non-`DeviceCMYK`
  alternate (colour conversion belongs to icccer, decision 064), a space
  naming an unselected spot, an unreadable tint transform, inline images,
  colour-keyed or undecodable (DCT, JPX) images, mesh and function-based
  shadings, uncoloured patterns, a form drawn under two colour states, a
  `DeviceN` space naming more than 32 colorants.
- **Overprint** survives only for a `DeviceCMYK` paint under `/OPM 1`
  (§8.6.7). Streams painting a converted ink under overprint with mode 0,
  or drawing a converted image or shading under overprint, are in
  `overprint_lost`.
- Walked: page content, forms, tiling patterns, annotation `/AP` N/R/D.
  Type 3 glyph procedures and soft masks are not entered.

⚠️ `InkList`, `InkUse`, `InkRefusal` and `InkEditReport` are `#[non_exhaustive]`.

## 19. Transparency — where it is used, and flattening it (`Pass 748.1`)

`pdfcer_preflight::transparency`. The scan is read-only; flattening is an edit
verb (`02-editing-and-saving.md`). ISO 32000-2 §11.

| Call | Returns |
|---|---|
| `has_transparency(&DocumentView, page: usize) -> Result<TransparencyUse, TransparencyScanError>` | every place page `page` (0-based) uses transparency; `PageOutOfRange { index, count }`, `PageTree` |
| `TransparencyUse { sites: Vec<TransparencySite>, too_deep: usize }` | `is_empty()`; `in_page_content()` (any site not under an annotation); `annotations()` (the annotations with a site, in order) |
| `TransparencySite { kind, holder, resource_name: Option<Vec<u8>> }` | `resource_name` is the `/ExtGState` or `/XObject` key it was reached by |
| `TransparencyKind` | `StrokeAlpha(f64)` (`/CA` < 1), `FillAlpha(f64)` (`/ca` < 1), `BlendMode(Vec<u8>)` (first `/BM` entry not `Normal`/`Compatible`), `SoftMask` (`/SMask` not `/None`), `Group` (a `/Group` with `/S /Transparency`), `ImageSoftMask`, `ImageSoftMaskInData` (non-zero) |
| `TransparencyHolder` | `Page` (its `/Group`), `GraphicsState(Option<ObjId>)` (`None` = direct), `Form(ObjId)`, `Image(ObjId)`, `Annotation(ObjId)` (the annotation's own `/CA`/`/ca`/`/BM`, and everything in its `/AP /N` streams) |
| `MAX_DEPTH` (32) | form / pattern nesting the scan follows; deeper is counted in `too_deep`, never guessed |

Contract:

- **Walks resources, not content.** `/ExtGState`, `/XObject`, `/Pattern`
  (a shading pattern's `/ExtGState`, a tiling pattern's resources) and Type 3
  fonts' resources, recursively, each object once. A transparent state that
  is declared but never set by `gs` is still reported: this answers "could
  this page composite", the question print preflight asks.
- **Annotations are attributed to themselves.** A site inside an
  annotation's appearance has `holder = Annotation(id)`, so a shell can tell
  page content from markup.
- **Preflight** `Check::TransparencyUsed` (JSON `transparency-used`): one
  finding per site, `FindingTarget::GraphicsState` / `Image` / `Annotation`
  / `Page`; `too_deep > 0` is an `Incomplete` finding. Not in the
  `digital-printing` built-in.

⚠️ `TransparencyKind`, `TransparencyHolder`, `TransparencySite`,
`TransparencyUse` and `TransparencyScanError` are `#[non_exhaustive]`.
## 20. PDF/UA validation — ISO 14289-1 and -2 (`Pass 748.7`)

Read-only; no edit session. `pdfcer_core::preflight` (CLI: `pdfcer
validate-pdfua IN [--part 1|2] [--json]`; also `pdfcer preflight --profile
pdfua-1|pdfua-2`). Fixups: §24.

| Call | Returns |
|---|---|
| `validate_pdfua(&DocumentView, PdfuaPart) -> PdfuaReport` | every finding for the part |
| `PdfuaPart` | `Ua1`, `Ua2`; `number()` (1, 2), `from_number(u8)`, `standard()` (`"ISO 14289-1"`) |
| `PdfuaReport { part, findings: Vec<Finding>, not_checked: Vec<&'static Requirement>, page_count, pages_checked }` | `fails()` = any `Error` finding; `violations()`, `needs_person()` iterators |
| `PdfuaReport::verdict() -> PdfuaVerdict` (`Pass 758.0`) | `Fails` when `fails()`; else `Unconfirmed` when any finding remains (needs-a-person or warning), `not_checked` is not empty, or `pages_checked < page_count`; else `Conforms`. Needs-a-person findings never fail and never conform. `as_str()` gives `fails` / `unconfirmed` / `conforms`, the PDF/X and PDF/A spellings; `PdfuaVerdict` is closed. CLI: `validate-pdfua` header `verdict=`, JSON `"verdict"` |
| `requirements(PdfuaPart) -> &'static [Requirement]` / `requirement(id) -> Option<&'static Requirement>` | the inventory: 143 UA-1 rows, 139 UA-2 rows |
| `Requirement { id, part, clause, matterhorn, verapdf, decided_by: DecidedBy, sourced }` | `id` is `PUI-<Matterhorn or V-veraPDF>` (UA-1) or `PUI2-<veraPDF>` (UA-2); `clause` e.g. `"ISO 14289-1 §7.18.3"`; `DecidedBy::{Machine, Person, NoTest}` |

Contract:

- **Every finding's `rule_id` is a `Requirement::id`**; look the clause and
  Matterhorn checkpoint up with `requirement(id)`. Targets: `Document`,
  `Page`, `StructElem(id)` (an element), `Annotation(id)`, `Font(id)`.
- **Three buckets, never a silent pass.** A machine row is checked
  (violation or incomplete, `Error`); a sourced person row is always a
  `NeedsPerson` finding (`Info`) asking the question; every other row (no
  test, unsourced UA-2 rows, machine rows not implemented yet) is in
  `not_checked`. Show `not_checked` as "not checked", not as passed.
- **`fails()` ignores needs-a-person findings.** A clean machine run is
  "no violations found", never "conforms".
- **Covered**: the `pdfuaid` claim (and UA-2 `rev 2024`), `/MarkInfo
  /Marked` and `/Suspects`, the structure tree and role mapping, every
  content item tagged or an artifact and the two not nested, `Figure` and
  `Formula` alternates, `dc:title` and `DisplayDocTitle`, `/Lang` on the
  catalog, elements and text, annotations in the tree and `/Tabs /S`
  (UA-2: `A`, `W` or `S`), per-subtype annotation rules, `<Form>` elements,
  optional-content configuration names, embedded-file `/F`+`/UF` (UA-1) or
  `/Desc` (UA-2), XFA, encryption permission bit 10, and the fonts that
  show text: embedded, `/ToUnicode` or a mapping encoding, `CIDToGIDMap`,
  TrueType encodings.
- **Annotation exemption.** UA-1 exempts an annotation that is hidden
  (`/F` bit 2) or outside the crop box, and `Popup`; UA-2 binds real-content
  annotations, those under a structure element other than `Artifact`.
- **Incomplete** where a check could not finish: glyph names under
  `/Differences` or a Type 1/Type 3 font without `/ToUnicode` (not compared
  with the Adobe Glyph List), an unreadable content stream or font
  program, a structure tree past its 200 000-element or 256-level guard.
- **Forms**: an `/MCID` inside a form XObject is taken as tagged.

⚠️ `PdfuaReport` and `Requirement` are `#[non_exhaustive]`.

## 21. PDF/X validation — X-1a, X-3, X-4 (`Pass 748.5`)

Read-only; no edit session. `pdfcer_core::preflight` (CLI: `pdfcer
validate-pdfx IN --level x-1a|x-3|x-4 [--json]`, and `pdfcer preflight
--profile pdfx-4` etc.). ISO 15930-1:2001, -3:2002, -4:2003, -7:2010.

| Call | Returns |
|---|---|
| `validate_pdfx(&DocumentView, PdfxLevel) -> PdfxReport` | every requirement of the level checked, as preflight findings |
| `validate_pdfx_with(&DocumentView, PdfxLevel, &RunOptions) -> PdfxReport` | the same with §17's options (cap, cancel, progress) |
| `PdfxLevel` | `X1a2001`, `X1a2003`, `X3_2002`, `X3_2003`, `X4`; `ALL`; `as_str()` (`x-1a:2003`); `from_name()` (case-insensitive; also `x-1a` = 2003, `x-3` = 2003); `claim()` (`PDF/X-1a:2003`); `based_on()` (1.3 / 1.4 / 1.3 / 1.4 / 1.6); `profile_name()` (`pdfx-1a-2003`) |
| `PdfxReport { level, claim: Option<PdfxClaim>, preflight: PreflightReport }` | `verdict()`; `clause_of(&Finding) -> Option<String>` (`ISO 15930-7:2010 §6.17`) |
| `PdfxVerdict` | `Fails` (`preflight.fails()`), `Unconfirmed` (no error, but findings remain), `Conforms` (no finding at all); `as_str()` |
| `Profile::pdfx(PdfxLevel) -> Profile` | the built-in profile `validate_pdfx` runs; one `Check::PdfxRequirement` rule per inventory row that applies to the level |

Contract:

- **Rule ids are inventory row ids** (`PXQ-OI-1`), from the PDF/X
  requirement inventory (`D:\Dev\Rag-Specialized\PDF_Spec\pdfx\pdfx__req__by_axis.md`).
  Every message ends with its clause in parentheses; `clause_of` gives the
  clause alone.
- **Severity follows the row**: a requirement is `Error`; a recommendation,
  a row graded as needing a person, or an X-4 row whose geometry is not
  sourced is `Warning`; a row whose clause is NOT SOURCED for the level, or
  that pdfcer does not check yet, is one `Info` `Incomplete` finding that
  says so. Nothing unchecked is silent and nothing undecidable passes:
  `NeedsPerson` findings (is this JPEG continuous-tone? is this JPEG 2000
  lossy? do these alternate images match?) are capped at `Warning`, so a
  file left only to a person is `Unconfirmed`, never `Conforms`.
- **Covered**: identification (Info `GTS_PDFXVersion`/`Conformance`, XMP
  `pdfxid:GTS_PDFXVersion` for X-4, Info/XMP agreement, Title and dates,
  private Info values); output intent (present, exactly one, has an
  `OutputConditionIdentifier`, embeds a `prtr` profile, CIE colour needs
  one); colour (RGB, Lab, ICC and Cal spaces outside X-1a walked as in §17,
  spot alternates, transfer functions, `/SeparationInfo`); transparency
  (§19's scan, X-1a:2003 and both PDF 1.3-based levels); fonts embedded
  (§17); compression (LZW, JBIG2, JPEG 2000, 16-bit); page boxes (TrimBox
  or ArtBox, not both on 2003 levels, inside bleed and crop box);
  encryption; annotations inside the printed area (target the annotation,
  `rect` set, the message says whether it prints), printer's marks inside
  the trim, media annotations; JavaScript and forms; external streams,
  OPI, reference and PostScript XObjects, embedded files, alternate
  images; features newer than the level's PDF version.
- **Not checked yet**, each an `Info` finding: registered output conditions
  against the ICC registry, unregistered conditions' profile tags, XMP
  property completeness, and several colour-space rows. Object and
  cross-reference streams are not visible to the version-ceiling check, and
  the `PS` content operator is not scanned; both are disclosed.

⚠️ `PdfxLevel` and `PdfxReport` are `#[non_exhaustive]`; `PdfxVerdict` is closed.

## 22. Convert colours — RGB, Lab, calibrated and grey to one profile (`Pass 748.4`)

`pdfcer_core::prepress` (CLI: `pdfcer convert-colours`). The edit is
`EditSession::convert_colours` (`02-editing-and-saving.md` §1.37). The
preflight fixup target for "RGB in a CMYK job" and "Lab present"; the
wiring is `Pass 748.9`.

| Call | Returns |
|---|---|
| `ColourConversion::new(ColourDestination)` | RGB families and Lab on, grey off, `IntentChoice::Fixed(RelativeColorimetric)`, `keep_pure_black` on, `black_point_compensation` on, `embed_output_intent: None`; every field is `pub` |
| `ColourDestination` | `Profile(Vec<u8>)` (ICC bytes), `OutputIntent` (the first `/OutputIntents` entry's `/DestOutputProfile`) |
| `IntentChoice` | `Fixed(RenderingIntent)`, `ObjectsOwn` (`ri`, an `ExtGState /RI`, an image's `/Intent`, §8.6.5.8; `Indexed` lookups and shadings carry none and use relative colorimetric, disclosed) |
| `ConvertScope` | `All`, `Pages(Vec<usize>)` (0-based) |
| `ColourConverter::transform(&self, &ColourSource, destination: &[u8], RenderingIntent, bpc) -> Result<Box<dyn ColourTransform>, ConvertFailure>` | the injected engine. `ColourSource`: `DeviceRgb`, `DeviceGray`, `IccBased { profile, components }`, `Lab { white, range }`, `CalRgb { white, gamma, matrix }`, `CalGray { white, gamma }` |
| `ColourTransform::convert(&self, &[f64]) -> Option<ConvertedColour { values, out_of_gamut }>`, `note() -> Option<String>` | input in the source's own ranges (Lab L 0..100); output clamped to 0..1 by core |
| `ConvertColoursReport { changed, by_source: Vec<SourceCount>, out_of_gamut, images: Vec<ImageConversion>, unconverted: Vec<Unconverted>, output_intent: OutputIntentChange, disclosures }` | `is_empty()` |
| `SourceCount { source: SourceFamily, paints, images, lookups, shadings, out_of_gamut }` | one per family converted. `SourceFamily`: `DeviceRgb`, `IccRgb`, `CalRgb`, `Lab`, `DeviceGray`, `IccGray`, `CalGray`; `name()` |
| `ImageConversion { object, source, bits_before, filter_before, bytes_before, bytes_after }` | each re-encoded image, so a size change is visible |
| `Unconverted { object: Option<ObjId>, reason }` | one sentence per thing left as it was |
| `OutputIntentChange` | `Unchanged`, `Added`, `Replaced { previous }` (the old `/OutputConditionIdentifier`) |

Contract:

- **Sources** (ISO 32000-2 §8.6.4–§8.6.5): `DeviceRGB`, `ICCBased`
  RGB, `Lab`, `CalRGB`, and when `grey` is set `DeviceGray`, `ICCBased` grey
  and `CalGray`. A `/DefaultRGB`/`/DefaultGray` (§8.6.5.6) replaces the
  device space it names.
  `IcccerConverter` reads `DeviceRGB` as sRGB and `DeviceGray` as neutral
  sRGB, and says so in a note.
- **Written:** colour operators become the destination's `g`/`rg`/`k` (and
  stroke twins; `cs`/`sc`/`scn` likewise, §8.6.8); image samples become
  8-bit Flate in the destination's device space (§8.9.5), each listed
  with its bytes before and after; `Indexed` lookups are converted in place
  (§8.6.6.3); axial and radial shadings get a 64-segment stitching
  function (§8.7.4.5.3, disclosed). Shared resources are converted once.
- **Keep pure black:** a colour whose components are all zero (`0 0 0`
  RGB, `0` grey, Lab `0 0 0`) becomes the destination's pure black — K only
  in CMYK — instead of a rich black.
- **BPC** is never applied under absolute colorimetric (§8.6.5.9).
- **Out of gamut** is the converter's call: `IcccerConverter` compares the
  source and the converted colour on screen (sRGB) by CIEDE2000, default
  threshold `DEFAULT_GAMUT_TOLERANCE` 2.0 (`with_gamut_tolerance`). A colour
  outside sRGB as well as the destination can be under-counted; its note
  says so.
- **Embed:** `embed_output_intent: Some(subtype)` writes the destination as
  an `/OutputIntent` of that `/S` (§14.11.5); one of the same subtype is
  replaced and the disclosure names it.
- **Left, in `unconverted`, never guessed past:** inline images, mesh and
  function-based shadings, uncoloured patterns, images with a `/Matte` soft
  mask, spot inks (`Separation`/`DeviceN`, whatever their alternate),
  undecodable images, a form drawn under two colour states (converted for
  the first). Soft masks, Type 3 glyph procedures and annotation `/DA`
  colours are not entered. A `Selection` scope is not offered.
- Walked: page content, forms, tiling patterns, annotation `/AP` N/R/D.

⚠️ `ColourSource`, `ColourConversion`, `ConvertedColour`, `ConvertFailure`,
`SourceCount`, `ImageConversion`, `Unconverted`, `OutputIntentChange` and
`ConvertColoursReport` are `#[non_exhaustive]`: construct with `new`.

## 23. Convert to PDF/X — X-1a, X-3, X-4 (`Pass 748.6`)

`pdfcer_core::prepress` (CLI: `pdfcer convert-pdfx`). The edit is
`EditSession::convert_to_pdfx` (`02-editing-and-saving.md` §1.38). It
composes parts 18, 19, 22 and 21 and adds the claim.

| Call | Returns |
|---|---|
| `PdfxOutputIntent::new(profile: Vec<u8>)`, `with_condition`, `with_registry_name`, `with_info` | the printing condition; `None` entries keep what the embedded intent says (the profile's description) |
| `PdfxOutputIntent::from_document(&DocumentView) -> Option<PdfxOutputIntent>` | the document's own intent (`prepress::output_intent`) as the destination: its profile, `/OutputConditionIdentifier`, `/RegistryName` and `/Info`; `None` when it has no usable intent |
| `PdfxConversion::new(PdfxOutputIntent)` | `title: None`, `at: None` (unix seconds; core never reads the clock), `trapped: None`, `spot_to_process: None`, `FlattenOptions::default()`, relative colorimetric, `infer_trim_boxes: true`, `require_conforms: false`, `keep_partial: false`; a `with_` setter per field |
| `PdfxConversionReport { level, before, after, claimed, kept_partial, flatten, spot_to_process, colours, trim_boxes, steps, disclosures, validation: PdfxReport }` | `before`/`after` are `PdfxVerdict`s; `validation` is the converted document with the claim written: on a refusal, what remains |

Steps, in order:

1. **Flatten** every page (X-1a and X-3; ISO 15930-1 §6.6, -6 §6.6). X-4
   keeps transparency. Annotations left transparent are disclosed.
2. **Spot to process**, only when asked; every level allows spot inks.
3. **Convert colours** to the intent's profile, embedded as the
   `/GTS_PDFX` output intent (ISO 32000-2 §14.11.5). X-1a converts
   calibrated grey too; X-3 and X-4 keep ICC-based and Lab colour.
4. **One `/GTS_PDFX` intent**: further ones are removed, the condition
   entries patched (ISO 15930-7 §6.2.3), each disclosed. When the profile
   already was an intent of another subtype, a `GTS_PDFX` entry sharing
   its profile is added.
5. **Trim boxes**: a page with neither `/TrimBox` nor `/ArtBox` gets
   `/TrimBox` = its crop box (ISO 15930-7 §6.5.2, ISO 32000-2 Table 30),
   disclosed; one whose written bleed box does not hold the crop box is
   left, disclosed.
6. **The claim**: Info `GTS_PDFXVersion` (`PDF/X-1:2001` plus
   `GTS_PDFXConformance PDF/X-1a:2001` for X-1a:2001, otherwise the level's
   name), `Trapped` (kept, or `/False` disclosed), `Title` when missing and
   given, `CreationDate` when missing and `ModDate` when `at` is given; the
   XMP packet mirrors them (`pdfxid:`, `pdfx:`, `pdf:Trapped`, `xmp:`,
   `dc:title`). X-4 creates a packet when there is none (-7 §6.11.3);
   other levels disclose its absence. A packet claiming PDF/A-1 to -3 does
   not get `pdfx:`/`pdf:` keys it does not predefine; X-4's `pdfxid:` is
   written there with a disclosure.
7. **Re-validate**. `Fails` → the claim is taken back and a disclosure says
   how many requirements fail; the steps are taken back too unless
   `keep_partial`. Otherwise the claim stays and every step and the claim
   are one undo entry. `Unconfirmed` (rows pdfcer cannot check yet) is
   claimed and disclosed unless `require_conforms`.

★ **What the UI must disclose:** every `steps` and `disclosures` line, and
on a refusal the error findings of `validation`. An inferred trim box, a
defaulted `Trapped` and an `Unconfirmed` claim are inferences (rule 4).

Not done: fonts are never embedded or outlined (an unembedded font
refuses the claim), images are not downsampled, OPI and PostScript
XObjects are not removed, and a non-conforming `/OutputIntents` of
another subtype is left.

⚠️ `PdfxOutputIntent`, `PdfxConversion` and `PdfxConversionReport` are
`#[non_exhaustive]`: construct with `new`.
## 24. PDF/UA fixups (`Pass 748.8`)

The edits that `validate-pdfua` (§20) findings call for and a machine can
make. Verbs: `02-editing-and-saving.md` §1.39. CLI: `pdfcer fix-pdfua IN
[--part 1|2] [--lang TAG] [--title TEXT] [--json] -o OUT`. Each verb can be
called on its own; a profile rule can name them as a `Fixup` (§26).

| Fixup | Answers | Writes |
|---|---|---|
| `Language` | PUI-11-006 (ISO 14289-1 §7.2); PUI2-8.4.4-1 (ISO 14289-2 §8.4.4) | catalog `/Lang` |
| `DisplayDocTitle` | PUI-06-003, PUI-07-001, PUI-07-002 (§7.1 ¶8, ¶10); PUI2-8.11.1-1, PUI2-8.11.2-1 | `/ViewerPreferences /DisplayDocTitle true`; XMP `dc:title` when missing |
| `TabOrder` | PUI-28-008, PUI-28-009 (§7.18.3); PUI2-8.9.3.3-1 | `/Tabs /S` on annotated pages whose value the part does not permit |
| `Artifacts` | PUI-01-005 (§7.1 ¶2); PUI2-8.2.2-1 | `/Artifact BMC … EMC` around untagged content on tagged pages |
| `Identification` | PUI-06-002 (§5); PUI2-5-1, PUI2-5-2, PUI2-5-5 | XMP `pdfuaid:part`, and `pdfuaid:rev 2024` for part 2 |

Contract:

- **Order** is the table's; the claim is last, so it sees the other four.
  `fix_pdfua` is one undo step; each verb alone is one too.
- **Never invented.** No `--lang` and no `/Lang` → `Skipped` (pdfcer does
  not guess a language). No title in XMP, Info or `--title` →
  `DocumentTitleMissing`, reported as `Refused`.
- **The claim is a gate, not a fix.** It is written only when the session
  then validates with no error outside the identification rows, and for
  part 2 only on a PDF 2.0 file (header or catalog `/Version`). Otherwise
  `PdfuaIdentificationWithheld { reasons }` lists each remaining failure;
  a shell shows them. A clean run still has needs-a-person findings: show
  them, and say "no machine-checkable failure", never "conforms".
- **★ Disclose, off-canvas:** every `FixPdfuaReport::disclosures` entry.
  Marking content as artifacts is an inference that every untagged item is
  decorative; assistive technology then skips it. Also disclosed: a title
  copied from Info into XMP, a metadata stream created, pages skipped (no
  tagged content at all, or unreadable content), `/MCID`s the structure
  tree does not claim (left), and forms mixing tagged and untagged content
  (left).
- **Not touched:** annotation appearance streams, untagged content inside
  a form that also holds tags, pages with no tagged content.
- **Minimal diff:** only the catalog, the metadata stream, the page
  dictionaries whose `/Tabs` changed and the content streams that gained a
  wrap are written. A second run changes nothing.

⚠️ `ArtifactMarkReport`, `DocTitleOutcome`, `FixPdfuaOptions`,
`FixPdfuaReport` and `PdfuaFixupResult` are `#[non_exhaustive]`;
`PdfuaFixup` and `PdfuaFixupOutcome` likewise.
## 25. PDF/A validation — 1b, 2b, 3b (`Pass 729.0`)

Read-only; no edit session. `pdfcer_core::preflight` (CLI: `pdfcer
validate-pdfa IN --level 1b|2b|3b [--json] [--max-findings N]`, and
`pdfcer preflight --profile pdfa-2b` etc.). ISO 19005-1:2005, -2:2011,
-3:2012.

| Call | Returns |
|---|---|
| `validate_pdfa(&DocumentView, PdfaLevel) -> PdfaReport` | every requirement of the level, as preflight findings |
| `validate_pdfa_with(&DocumentView, PdfaLevel, &RunOptions) -> PdfaReport` | the same with §17's options (cap, cancel, progress) |
| `PdfaLevel` | `A1b`, `A2b`, `A3b`; `ALL`; `as_str()` (`2b`); `from_name()` (case-insensitive, optional `a-`/`pdfa-` prefix); `claim()` (`PDF/A-2b`); `part()` (1/2/3); `based_on()` (1.4 / 1.7 / 1.7); `profile_name()` (`pdfa-2b`) |
| `PdfaReport { level, claim: PdfaClaim, preflight: PreflightReport }` | `verdict()`; `clause_of(&Finding) -> Option<String>` (`ISO 19005-2:2011 §6.1.7.2`). `PdfaClaim` is `font_unembed::PdfaClaim` (what the XMP says) |
| `PdfaVerdict` | `Fails` (`preflight.fails()`), `Unconfirmed` (no error, but findings remain), `Conforms` (no finding at all); `as_str()` |
| `Profile::pdfa(PdfaLevel) -> Profile` | the built-in profile `validate_pdfa` runs; one `Check::PdfaRequirement { level, row }` rule per inventory row that applies to the level |

Contract:

- **Rule ids are inventory row ids** (`PAI-FS-15`), from
  `D:\Dev\Rag-Specialized\PDF_Spec\pdfa\pdfa__req__inventory_index.md`.
  Every message ends with its clause in parentheses and names its object
  (`Object 12 0 R …`, `Font 7 0 R (ABCDEF+Arial) …`); the `target` is the
  image, font, annotation or page where there is one.
- **Severity follows the row**: a requirement is `Error`, an advisory row
  `Warning`, and a row that is NOT SOURCED for the level or not checked
  yet is one `Info` `Incomplete` finding saying so. A checked row with a
  known blind spot adds one `Info` note (TG-8: Annex A is not sourced;
  FS-44: `/UserUnit` is not applied; CS-4/5/6: Separation/DeviceN
  alternates, Type 3 glyphs and soft masks are not walked). **Because
  unchecked rows always exist, the verdict is `Fails` or `Unconfirmed` —
  never `Conforms`.**
- **Covered**: file structure (header, binary comment, `/ID`, encryption,
  trailing `%%EOF`, no cross-reference streams, `/Perms`, implementation
  limits, `/Filter` allowlist —
  `LZWDecode` and `JXLDecode` fail at every level — `Crypt`, external
  streams); XMP (present, unfiltered at 1b, xpacket header, `pdfaid`
  part/conformance/prefix, 1b Info/XMP agreement); output intents (PDF/A
  intent profile class and version, several intents agree); colour (ICC
  version, class and channel count, device colour against the intent or a
  2b/3b `Default*`, DeviceN colorant limits, Separation agreement, 1b
  annotation colour); transparency and graphics state (1b soft masks,
  `/CA`/`/ca`, blend modes, `/TR`, `/TR2`, `/HTP`, halftone type, page
  `/Group /CS` without an intent); images (`/Alternates`, `/OPI`,
  `/Interpolate`, bit depths, image masks, JPEG 2000 at 1b, reference and
  PostScript XObjects, rendering intents); fonts (dictionary keys,
  widths, `FontFile3` subtype, `CIDToGIDMap`, 1b subset `CharSet`/`CIDSet`,
  TrueType encodings, embedding via §17); annotations (subtype allowlist,
  `/CA`, flags, appearance streams, button `/N` state dictionaries, widget
  actions); actions (type allowlist, named actions, page `/AA`); optional
  content and catalog rows; embedded files (`/EmbeddedFiles` at 1b,
  embedded PDFs must claim PDF/A at 2b, `/Subtype`/`/AF` association at
  3b); page boundaries; presentation steps.
- **Not checked yet**, each an `Info` finding: lexical and xref-syntax
  rows (xref spacing, hex strings, stream `/Length` and keywords, object
  headers, UTF-8 names, linearized `/ID`), inline-image filters, `q`/`Q`
  depth, CID range; XMP well-formedness, predefined properties and
  extension schemas; OPM for overprinted ICC CMYK, halftone transfer
  functions, operators beyond the base version, content `/Resources`;
  CMap rows and glyph-level font rows (glyphs present, widths against the
  program, `cmap` subtables, `.notdef`); JPEG 2000 codestream rows;
  signature `/ByteRange` and PKCS#7 rows.

⚠️ `PdfaLevel` and `PdfaReport` are `#[non_exhaustive]`; `PdfaVerdict` is closed.

## 26. Preflight fixups and the text report (`Pass 748.9`)

A profile rule may name the edits that answer it; a shell runs them over a
finding, a rule or the document. Verbs: `02-editing-and-saving.md` §1.40.
CLI: `pdfcer preflight IN --profile P --fix OUT [--fix-suggested] [--icc
FILE] [--report FILE] [--mode] [--verify-undo]`.

| `Fixup` (JSON `fixup`) | Runs | Needs |
|---|---|---|
| `FlattenTransparency(FlattenOptions)` (`flatten-transparency`) | `flatten_transparency` on the reached pages | `tools.flattener` |
| `FixHairlines { min_width_pt }` (`fix-hairlines`) | `fix_hairlines` on the reached pages | — |
| `AliasInk { from, to }` (`alias-ink`) | `alias_ink` (document-wide) | — |
| `SpotToProcess { keep }` (`spot-to-process`) | `spot_to_process` of every spot ink not in `keep` (document-wide) | — |
| `ConvertColours(ColourConversion)` (`convert-colours`) | `convert_colours` on the reached pages | `tools.converter`; `tools.icc_profile` when the destination profile is empty |
| `ConvertToPdfx { level, conversion }` (`convert-to-pdfx`) | `convert_to_pdfx` (document-wide; §23's claim gate) | flattener, converter, and an ICC profile in the intent or `tools.icc_profile` |
| `FixPdfua { part, options, step }` (`fix-pdfua`) | `fix_pdfua`, or the one `PdfuaFixup` in `step` (document-wide; §24) | — |
| `DownsampleImages { above_ppi, to_ppi, method }` (`downsample-images`) | the optimize pipeline (§ optimize): resample images drawn above `above_ppi` to `to_ppi` | — |

| Call | Returns |
|---|---|
| `Fixup::NAMES`, `name()` | the JSON names above, in variant order |
| `Fixup::suggested(&Check) -> Option<Fixup>` | `ImageAbovePpi` → downsample to the ceiling, bicubic; `StrokeBelow` → hairlines; `TransparencyUsed` → flatten (defaults); `SpotNotAllowed` → spot-to-process keeping the allowed inks; `ColourSpaceUsed` → convert (output intent); `PdfUa` → `fix_pdfua`; `PdfxRequirement` → `convert_to_pdfx` with an empty intent; otherwise `None` |
| `FixupScope::{Finding, Rule { rule_id, findings }, All}`; `findings()` | the violations in scope (`None` for `All`) |
| `rule_matches(finding_rule, rule) -> bool` | `rule` itself or a `rule/…` sub-rule |
| `FixupTools::new().with_flattener(..).with_converter(..).with_icc_profile(..).with_time(..).with_title(..)` | the engines and data core does not carry; the CLI passes `pdfcer_emf::RecordingFlattener` and `pdfcer_render::convert_colours::IcccerConverter`. `with_time`/`with_title` fill a PDF/X conversion's missing dates and `/Title` (core never reads the clock) |
| `FixupReport { steps, undo_entries }` | `changed()`, `not_fixed()` (steps that wrote nothing, or with `not_done`), `to_text()` |
| `Check::ImageAbovePpi { max_ppi }` (JSON `image-above-ppi`) | a `Warning`-style rule: an image drawn above `max_ppi` in either direction, at its largest placement |
| `ProfileRule.fixups: Vec<Fixup>`, `with_fixup()` | a rule's fixups; JSON `"fixups": [{"fixup": "<name>", …}]`, round-tripped by `to_json`/`from_json` |
| `report_text(&PreflightReport, &Profile) -> String` | the report as text: name, description, pages checked, result (`FAILS`/`passes`/`needs review`), counts; per rule with findings its fixups (or the suggested one) and one line per finding; the rules with no finding |
| `report_json(&PreflightReport, &Profile) -> String` (`Pass 759.0`) | the same report as one JSON object, same verdict rule and finding facts: `profile`, `description`, `pages_checked`, `page_count`, `cancelled`, `dropped`, `verdict` (`fails`/`needs-review`/`passes`), `counts` (`error`, `warning`, `info`, `violation`, `needs_person`, `incomplete`), `rules` (every profile rule: `id`, `severity`, `findings` count, `fixups`, `suggested_fixup` or `null`), `findings` (`rule`, `severity`, `kind`, `page` or `null`, `target` `{kind, index}` or `{kind, num, generation}`, `rect` or `null`, `measured` `{value, limit, unit}` or `null`, `message`, `text` = the text report's line). Non-finite numbers are `null`. CLI: `preflight --report FILE --report-format json` |

Contract:

- **One undo step.** `apply_fixup` and `apply_profile_fixups` each push
  exactly one `CommandKind::ApplyFixup` entry when anything was written,
  and none when nothing was; a `ConvertToPdfx` inside an open undo group is
  `Unavailable` (its claim gate must be able to take itself back).
- **Nothing silent.** Every step lists what it changed (`changed`), what it
  could not do and why (`not_done`), and its inferences (`disclosures`,
  including each wrapped verb's own). A document-wide fixup under a
  narrowed scope discloses "This fixup acts on the whole document, not
  only the scope." A failing rule with no fixup is a named `none` step.
  Show `to_text()` or the fields, off-canvas.
- **Missing engine or profile** → `Unavailable`, nothing written.
- **Downsample never grows a file.** An image whose re-encoding is not
  smaller is kept and listed in `not_done` ("not smaller (…), kept"), so
  the rule still fails after the run.
- **No false claim.** A refused PDF/X claim is `Failed` (every step taken
  back) or, with `keep_partial`, `Applied` with "No PDF/X claim was
  written" in `not_done`; PDF/UA's claim keeps §24's gate.
- **ICC bytes are never written to JSON**: a profile destination reads
  back empty and is filled from `tools.icc_profile`. A PDF/X conversion's
  `at` is not serialized either.
- **CLI.** `--fix OUT` checks IN, runs `apply_profile_fixups`, prints
  `to_text()`, saves to OUT, then checks OUT; the exit code (18 = still
  fails) and `--report` describe OUT. Without `--fix`, `--report FILE`
  describes IN. The CLI supplies the clock and IN's file stem as the PDF/X
  time and title.
- **Not delivered:** a PDF/A fixup; forcing a not-smaller downsample.

⚠️ `Fixup`, `FixupScope`, `FixupOutcome`, `FixupStep`, `FixupReport` and
`FixupTools` are `#[non_exhaustive]`.
## 27. Total area coverage — the most ink on the sheet (`Pass 748.10`)

Read-only; no edit session. The measuring needs a rasteriser, so core
defines the trait and `pdfcer-render` implements it. CLI: `pdfcer tac IN
--limit P [--ppi N] [--pages S] [--max-regions N]`, and a profile rule
`"check": "total-area-coverage"` inside `pdfcer preflight` (which supplies
the meter). Exceeds Acrobat, whose preflight has no native TAC check.

| Call | Returns |
|---|---|
| `preflight::CoverageMeter` (trait) | `measure_tac(&DocumentView, &Page, &TacRequest) -> Result<TacMeasurement, TacFailure>` |
| `pdfcer_render::TacMeter::new()` / `with_options(RenderOptions)` | the shipped meter (fonts, annotation scope, output intent from the options; separation preview and antialiasing are overridden) |
| `preflight::run_with_meter(…, Some(&meter))` | §17's run with `TotalAreaCoverage` rules measured |
| `TacRequest::new(limit_percent, ppi)`, `with_max_regions(n)` | `DEFAULT_PPI` 150, `MIN_PPI` 9, `MAX_PPI` 600, `DEFAULT_MAX_REGIONS` 8 |
| `TacMeasurement { max_percent, pixels, over_pixels, ppi, regions, caveats, not_measured }` | one page; `over_area_sq_in()` = over pixels / ppi² |
| `TacRegion { rect, max_percent, over_pixels, merged }` | one 8-connected over-limit area (eighth-inch cells), `rect` in default user space of the unrotated page; `merged > 1` = the region bounding every area past `max_regions` |
| `pdfcer_render::total_area_coverage(&DocumentView, &Page, scale, &RenderOptions) -> Result<TacRaster, RenderError>` | the raw raster: `tenths: Vec<u16>` per pixel (4000 = four solid plates), `width`, `height`, `in_ink`, `diagnostics`, `max_tenths()` |

Contract:

- **Coverage is the sum of C, M, Y, K and every spot plane as the ink
  lands**, after overprint and transparency (ISO 32000-2 §10.8.3, §11.7.4),
  in tenths of a percent — the number `coverage-warning --tac` compares.
  A pixel is over when **strictly** above the limit; edges are not
  antialiased.
- **Findings** (rule severity): one `Violation` per region, target `Page`,
  `rect`, `Measure { value: region max, limit, unit: Percent }`, message
  naming pixels, square inches and ppi; a page-level `Violation` if pixels
  are over but no region was reported.
- **Never a silent pass**: no meter, a meter `Err` (colorant buffer refused
  for memory, ppi out of range) and content the renderer could not draw or
  spot inks past its plane limit are each `Incomplete`.
- **★ Disclose the estimate.** RGB, CalRGB, Lab and non-CMYK ICC paint and
  images reach ink through the renderer's estimate, not an ICC conversion
  (colour conversion is icccer's, decision 064). That is one `Info`
  `NeedsPerson` finding per page, recommending `convert-colours` (§22) to
  the output profile first. It does not fail the run.

⚠️ `TacRequest`, `TacRegion`, `TacMeasurement` and `TacRaster` are
`#[non_exhaustive]`: build them with their constructors.

## 28. Cross-cutting coverage — what each operation does to each kind (`pdfcer_core::xcut`, decision 228)

A shell asking *"will Copy keep this annotation's author? does Save keep
its opacity? is Cut allowed on a pop-up?"* asks `xcut::expect(op, kind)`
instead of guessing. The same function drives the engine's own test gate,
so an answer here is one the engine is tested against.

| I want to… | call |
|---|---|
| know what kind an annotation dict is | `classify_annot(graph, &dict) -> ObjectKind` |
| list every kind / every operation | `ObjectKind::ALL`, `Op::ALL`, `OpGroup::ALL`, `OpGroup::ops()` |
| a stable string for a kind or op (logs, settings) | `ObjectKind::id()` (`"annot.stamp"`), `Op::id()`; `ObjectKind::from_id` parses one back |
| know what an op does to a kind | `expect(op, kind) -> Expect` |
| grey a control | `Expect::Refused(cause)` → disabled, `cause` is the tooltip; `NotApplicable(reason)` → hide |

- **`Expect`**: `Preserve(&[Change])` (every property survives except the
  listed changes), `Remove(&[key])`, `Consume { .. }`, `Represent`,
  `Refused(cause)`, `NotApplicable(reason)`, `Pending(pass)` (not yet
  verified by the gate; treat as unknown, not as refused).
  `Expect::is_driven()` is false for the last two.
- **`Change`** (`#[non_exhaustive]`): `Translated(key)`, `Rebound(key)`,
  `Regenerated(key)`, `Dropped { key, disclosed_by, .. }`, `Rebaked { .. }`,
  `Renumbered`, `Unbound { .. }`. A `Dropped` key names the
  `Disclosure` (`PasteDroppedKeys` → `PasteOutcome::dropped_keys`,
  `PasteRepliesUnthreaded` → `PasteOutcome::replies_unthreaded`) that
  tells the operator.
- **`ObjectKind` and `Op` are NOT `#[non_exhaustive]`**: a new kind or op
  is meant to break every exhaustive `match`, the engine's policy table
  included. Do match them exhaustively.
- **The generated table is `docs/cross-cutting.md`**, one section per
  `OpGroup`, rows `ObjectKind::id()`, columns `Op::id()`.

**What the gate verifies today**: the clipboard group (`copy`, `cut`,
`paste`, `duplicate`, `reload`) for raw-carried annotation kinds, each
built with every common key plus a third-class sentinel (Annex E `XX`
prefix) and an indirect sentinel stream, so a key nobody listed is still
checked. `/Popup` and `/Redact` are `Refused` (see part 2's paste section).
Markup, ce dimensions, widgets, content and document-level kinds read
`Pending`.

Traps:

- `Pending` is not a promise of failure. The cell is unverified; the
  operation may work.
- `classify_annot` treats any `/IT /LineDimension` line, and any
  `/PCMeasureKind` angle, centre-line or centre-mark form, as a ce dimension,
  including one another producer wrote (ISO 32000-1 Table 175 defines the
  intent generically).
