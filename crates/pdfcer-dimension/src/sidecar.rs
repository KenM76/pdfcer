//! # The authoritative `/PieceInfo` sidecar (ISO 32000-1 §14.5, decision 011 §2.4)
//!
//! Serialise the [`DimensionModel`] to — and parse it back from — the PDF
//! object graph, for storage under the document catalog's
//! `/PieceInfo /pdfcer /Private` (§14.5 Table 319). This is pdfcer's
//! **authoritative** dimensioning model: groups, scale, units, number format,
//! per-dimension geometry, best-fit params + residual, and the annotation/`/AP`
//! wiring handles the scale-repropagation needs.
//!
//! ## Why `/PieceInfo` is authoritative but its cross-tool survival is not spec-guaranteed
//!
//! Per `iso32000__s__14.5.md` (NOTE 1): private `/PieceInfo` data **"may be
//! ignored by general-purpose conforming readers"** — there is **no** ISO
//! preservation guarantee. Survival across a pdfcer round-trip is guaranteed
//! only by **pdfcer's own R34 minimal-diff save** (untouched objects re-emitted
//! byte-identical), not by §14.5. That is exactly why the load-bearing scale is
//! **also** mirrored into a reader-visible `/Measure` dict
//! ([`super::measure_dict`]): if a foreign editor drops `/PieceInfo`, the
//! `/Measure`-encoded scale still survives. On load, native-vs-sidecar
//! disagreement ⇒ disclose + prefer the sidecar (decision 011 §2.4, Z8).
//!
//! ## Format
//!
//! A self-describing `Object::Dict` with `/Version`, a `/Groups` array, and a
//! `/Dimensions` array. Deserialisation is **total and lenient** — a malformed
//! or partial sidecar yields `None` (the caller then starts fresh rather than
//! panicking), and unknown keys are ignored (forward-compat, §14.5's
//! `PictureEdit`/`PictureEditExtended` pattern).
#![allow(clippy::arithmetic_side_effects)] // pre-lint debt moved from core (decision 230)

use pdfcer_fonts::textstring::decode_text_string;
use pdfcer_geom::geometry::Point;
use pdfcer_model::object::{Dict, Name, Object};
use pdfcer_vector::lines::AxisConstraint;

use super::centre::{CentreMarkSize, CentreMarkSpec};
use super::centre_style::CentreStyle;
use super::dash::DimDash;
use super::fit::FitCircle;
use super::format_bounds::{bounded_denominator, bounded_places};
use super::group::{
    DimStandard, DimensionId, DimensionKind, DimensionModel, DimensionRecord, Group, GroupId,
};
use super::line_type::{LineType, LineTypeRef, tier_uses_line_types};
use super::part_stroke::PartStroke;
use super::style::{ArrowForm, GroupStyle, StyleOverrides};
use super::tolerance::Tolerance;
use super::units::{DecimalMarker, FractionMode, NumberFormat, ScaleState, Unit};
use pdfcer_model::device_color::Color;

/// The sidecar schema version pdfcer writes (bumped only on a breaking layout
/// change; readers ignore unknown extra keys, §14.5 forward-compat).
///
/// # The version history, because each bump had to earn itself
///
/// - **1** — the original `Pass 12.M2` schema: linear + circular kinds.
/// - **2** — `Pass 68.0` added the `angular` kind. A new KIND is not a
///   defaultable key: a build that does not know the token drops the whole
///   record, so without a bump an older pdfcer would read the file, silently
///   lose every angular ce dimension, and be free to save it back that way.
/// - **3** — `Pass 107.0` added the `perimeter` kind, for exactly the same
///   reason. Note what did NOT bump it: `/Offset` and `/TextAlong`
///   (`Pass 27.0`/`27.1`) and the whole `Pass 69.0` style-override key set are
///   optional-with-default, so an older build reading them reconstructs a
///   correct — if plainer — ce dimension rather than losing one.
///
/// # What a bump actually buys, since it is not backward compatibility
///
/// An older build still READS a version-3 sidecar and shows what it
/// understands ([`deserialize_model`]'s gate is a range, not an equality). The
/// bump is what makes that older session REFUSE TO WRITE
/// (`EditError::SidecarWrittenByNewerBuild`, via [`sidecar_version`]) — the
/// destructive half, and the only half worth blocking. This matters more than
/// usual here because the operator deliberately runs two builds side by side
/// out of two folders and WILL open a perimeter-bearing file in the older one.
/// - **4** — `Pass 175.0` added `/LabelOverride`, the operator's ce-dimension
///   text override (decision 097). Bumped for the reason `/Offset` and the
///   `Pass 69.0` style keys were NOT: an older build reading a v3-shaped
///   record drops the key, shows the measured caption instead of the
///   operator's, and on its next regeneration re-bakes the `/AP` — so the
///   number printed on a drawing CHANGES, silently, with nothing on screen
///   saying it did. Losing a colour override is visible and re-settable;
///   losing a text override alters what the document asserts. That is the
///   `angular`/`perimeter` severity class arrived at through a defaultable
///   key rather than an unknown kind token.
///
/// # Version 4 is emitted PER DOCUMENT, not per build
///
/// [`serialize_model`] writes `4` only when some ce dimension actually
/// carries an override, and `3` otherwise — see `model_sidecar_version`.
/// This is the one place this constant is not the whole story, and it is
/// deliberate on two counts. It keeps R34 minimal-diff honest: a document
/// with no overrides re-serialises to the exact bytes it had before this
/// Pass, so opening and saving does not rewrite every dimensioned file in
/// existence for a feature it does not use. And it keeps the write-refusal
/// PRECISE: the older build is blocked from saving exactly those documents
/// that hold something it would destroy, instead of every document the newer
/// build has ever touched. The operator deliberately runs two builds side by
/// side, which is what makes that difference worth the extra function.
///
/// The earlier bumps are deliberately NOT retrofitted to this scheme. A
/// content-dependent `2`/`3` would be strictly more accurate, but changing
/// the version an existing file re-serialises to is a byte change to every
/// sidecar in the corpus for no capability — the retrofit would cost exactly
/// what this scheme was introduced to avoid.
/// - **5** — `/Area` on a `perimeter` record: the ce dimension reports its
///   enclosed area. Same severity class as 4: an older build drops the key and
///   re-bakes the label as a perimeter, changing the number the drawing
///   asserts. Emitted per document like 4, only when some ce dimension has it.
/// - **6** — the `centreline` and `centremark` kinds and a circular record's
///   `/CentreMark` (`Pass 739.0`, `Pass 740.0`). An older build drops an
///   unknown kind and loses a mark on re-bake. Emitted per document, only when
///   some ce dimension draws centre geometry.
/// - **7** — a circular record's `/ShowCircle false` and a `/Circle` part
///   stroke on a group or ce dimension (pdfcer-gui request G329). An older
///   build drops both and re-bakes the circle drawn, in the leader's stroke.
///   Emitted per document, only when some circle is hidden or restyled.
/// - **8** — a `/Centre` dict on a group or ce dimension: centre-line and
///   centre-mark strokes (pdfcer-gui request G334). An older build drops it
///   and re-bakes centre geometry in the factory strokes. Emitted per
///   document, only when some centre style is set.
/// - **9** — `/MarkGap`, `/MarkExtension` and `/MarkLineFont` in `/Centre`
///   (pdfcer-gui request G333). An older build drops them and re-bakes the
///   extension lines at the arm length, solid. Emitted per document, only
///   when one is set.
/// - **10** — a named line type (`/Dash /hidden`, a name in place of the
///   run array) and `/LineTypeScale` (pdfcer-gui request G331). An older
///   build reads the name as unset and drops the scale, so the line follows
///   its group. Emitted per document, only when one is used.
/// - **11** — `/Anchors` on a ce dimension (pdfcer-gui request G332). An
///   older build drops them and keeps the last solved points, so the ce
///   dimension stops following its target. Emitted only when one is set.
pub const SIDECAR_VERSION: i64 = 11;

/// The `/PieceInfo` keys a sidecar is read from, in priority order: pdfcer's
/// own, then `PCft_Measure` (a second-class name, ISO 32000-2 §14.5 and
/// Annex E), which another writer fills in the same `/Private` layout. Only
/// the first is written; the second is left as found.
#[doc(hidden)] // workspace-internal: pdfcer-core's edit session, not API
pub const PIECE_KEYS: [&[u8]; 2] = [b"pdfcer", b"PCft_Measure"];

/// The schema version a document needs when a named line type or line-type
/// scale is used but no anchor.
const SIDECAR_VERSION_PRE_ANCHORS: i64 = 10;

/// The schema version a document needs when a centre-mark gap, extension or
/// line font is set but no named line type or line-type scale.
const SIDECAR_VERSION_PRE_LINE_TYPES: i64 = 9;

/// The schema version a document needs when a centre stroke is set but no
/// centre-mark gap, extension or line font.
const SIDECAR_VERSION_PRE_MARK_REACH: i64 = 8;

/// The schema version a document needs when some circle is hidden or
/// restyled but no centre style is set.
const SIDECAR_VERSION_PRE_CENTRE_STYLE: i64 = 7;

/// The schema version a document needs when it draws centre geometry but no
/// circle is hidden or restyled.
const SIDECAR_VERSION_PRE_PART_STROKE: i64 = 6;

/// The schema version a document needs when it has an area ce dimension but
/// no centre geometry.
const SIDECAR_VERSION_PRE_CENTRE: i64 = 5;

/// The schema version a document needs when it uses a label override but no
/// area ce dimension.
const SIDECAR_VERSION_PRE_AREA: i64 = 4;

/// The schema version a document needs when no ce dimension uses a
/// `Pass 175.0` feature — i.e. everything up to and including the `perimeter`
/// kind.
const SIDECAR_VERSION_PRE_OVERRIDE: i64 = 3;

/// The version `model` must be written at: [`SIDECAR_VERSION`] when it uses a
/// feature only this build's schema has, otherwise the older version that
/// fully represents it.
///
/// # Why this is a function and not a constant
///
/// See [`SIDECAR_VERSION`]'s note. The short form: the version field exists
/// to answer "would an older build destroy something here on save?", and for
/// a document with no override the honest answer is no. Answering yes anyway
/// would lock the operator's other build out of files it can handle
/// perfectly, and would rewrite their bytes on the way.
///
/// Deterministic and total — same model, same answer, which is what keeps
/// [`serialize_model`]'s no-change-is-a-no-op guarantee (R34) true.
fn model_sidecar_version(model: &DimensionModel) -> i64 {
    let dims = model.dimensions();
    let part_strokes = model.groups().iter().any(|g| !g.style.circle.is_follow())
        || dims.iter().any(|d| {
            !d.style.circle.is_follow()
                || matches!(
                    d.kind,
                    DimensionKind::Circular {
                        show_circle: false,
                        ..
                    }
                )
        });
    let centre_styles = model.groups().iter().any(|g| !g.style.centre.is_inherit())
        || dims.iter().any(|d| !d.style.centre.is_inherit());
    let mark_reach = model
        .groups()
        .iter()
        .any(|g| g.style.centre.sets_mark_reach())
        || dims.iter().any(|d| d.style.centre.sets_mark_reach());
    let line_types = model.groups().iter().any(|g| {
        let s = &g.style;
        tier_uses_line_types(s.dash, s.line_type_scale, s.circle, s.centre)
    }) || dims.iter().any(|d| {
        let s = &d.style;
        tier_uses_line_types(s.dash, s.line_type_scale, s.circle, s.centre)
    });
    if dims.iter().any(|d| !d.anchors.is_empty()) {
        SIDECAR_VERSION
    } else if line_types {
        SIDECAR_VERSION_PRE_ANCHORS
    } else if mark_reach {
        SIDECAR_VERSION_PRE_LINE_TYPES
    } else if centre_styles {
        SIDECAR_VERSION_PRE_MARK_REACH
    } else if part_strokes {
        SIDECAR_VERSION_PRE_CENTRE_STYLE
    } else if dims
        .iter()
        .any(|d| d.kind.is_centre_geometry() || d.kind.centre_mark_centre().is_some())
    {
        SIDECAR_VERSION_PRE_PART_STROKE
    } else if dims.iter().any(|d| d.kind.is_area()) {
        SIDECAR_VERSION_PRE_CENTRE
    } else if dims.iter().any(|d| d.label_override.is_some()) {
        SIDECAR_VERSION_PRE_AREA
    } else {
        SIDECAR_VERSION_PRE_OVERRIDE
    }
}

/// Serialise the whole [`DimensionModel`] to the `Object` pdfcer stores as the
/// `/PieceInfo /pdfcer /Private` value (§14.5). Deterministic — the same model
/// always yields the same bytes, so a no-change save is a no-op (R34).
#[must_use]
pub fn serialize_model(model: &DimensionModel) -> Object {
    // Keys this build does not own are written back as read.
    let mut d = model.unknown_keys.clone();
    d.insert(
        Name::from(b"Version"),
        Object::Integer(model_sidecar_version(model)),
    );
    d.insert(
        Name::from(b"Groups"),
        Object::Array(model.groups().iter().map(serialize_group).collect()),
    );
    d.insert(
        Name::from(b"Dimensions"),
        Object::Array(model.dimensions().iter().map(serialize_dimension).collect()),
    );
    super::ids::write_marks(model, &mut d);
    Object::Dict(d)
}

/// The schema version a sidecar object declares, or `None` if it is not a
/// recognisable sidecar at all.
///
/// Exists so the write side can tell "this file has no pdfcer sidecar" (fine,
/// start one) from "this file's sidecar was written by a newer pdfcer than this
/// one" (refuse to overwrite it). Those two look identical to
/// [`deserialize_model`], and treating the second as the first is how an
/// operator's calibrated scales get silently destroyed by an older build.
#[must_use]
pub fn sidecar_version(obj: &Object) -> Option<i64> {
    obj.as_dict()?.get(b"Version").and_then(Object::as_int)
}

/// Parse a [`DimensionModel`] back from a stored sidecar `Object`. `None` if
/// the object is not a dict, is not the recognised schema, or is missing the
/// group/dimension arrays (the caller then starts a fresh model).
///
/// `/NextGroup` and `/NextDim`, and the `/Id` of any record that does not
/// parse, keep a new id above every id the document has given out; keys this
/// build does not own are kept for [`serialize_model`].
#[must_use]
pub fn deserialize_model(obj: &Object) -> Option<DimensionModel> {
    let d = obj.as_dict()?;
    // Version gate — a RANGE, not an equality.
    //
    // `None` here becomes a FRESH model, silently discarding every group,
    // calibrated scale and membership while the `/Line` annotations keep
    // rendering — so an equality gate would lose older and newer sidecars.
    //
    // Older is readable because every key this schema has ever gained is
    // OPTIONAL with a default (see `/Offset`, `/TextAlong`), so an old
    // document is simply one that used the defaults.
    //
    // NEWER is a different problem and is NOT solved here: this returns the
    // groups and dimensions it can understand, and [`sidecar_version`] lets
    // the session refuse to WRITE over a file it cannot fully represent
    // (`EditError::SidecarWrittenByNewerBuild`). Reading is safe; writing is
    // what would destroy the parts this build does not know about.
    let version = d.get(b"Version").and_then(Object::as_int)?;
    if version > SIDECAR_VERSION {
        // Still parsed, not refused — a reader should show what it can. The
        // write-side guard is the session's.
    }
    let mut model = DimensionModel::empty();
    let mut skipped = super::ids::Skipped::default();
    let array = |key: &[u8]| d.get(key).and_then(Object::as_array).unwrap_or_default();
    for g in array(b"Groups") {
        match deserialize_group(g) {
            Some(group) => model.insert_group(group),
            None => skipped.groups.extend(super::ids::raw_id(g)),
        }
    }
    for dim in array(b"Dimensions") {
        match deserialize_dimension(dim) {
            Some(record) => model.insert_dimension(record),
            None => skipped.dimensions.extend(super::ids::raw_id(dim)),
        }
    }
    super::ids::read_marks(&mut model, d, skipped);
    // A model with at least the default group is required to be coherent.
    model.group(super::group::DEFAULT_GROUP_ID)?;
    Some(model)
}

// ---- group (de)serialization ------------------------------------------------

fn serialize_group(g: &Group) -> Object {
    let mut d = Dict::new();
    d.insert(Name::from(b"Id"), Object::Integer(i64::from(g.id.0)));
    d.insert(
        Name::from(b"Name"),
        Object::String(pdfcer_fonts::textstring::encode_text_string(&g.name)),
    );
    match g.scale {
        ScaleState::NeverSet => {
            d.insert(Name::from(b"Scale"), Object::Name(Name::from(b"never")));
        }
        ScaleState::OneToOne => {
            d.insert(Name::from(b"Scale"), Object::Name(Name::from(b"one")));
        }
        ScaleState::Calibrated { scale } => {
            d.insert(
                Name::from(b"Scale"),
                Object::Name(Name::from(b"calibrated")),
            );
            d.insert(Name::from(b"ScaleValue"), Object::Real(scale));
        }
    }
    d.insert(
        Name::from(b"Unit"),
        Object::String(g.format.unit.token().as_bytes().to_vec()),
    );
    // Written only when NOT the default, so a document that never left ANSI
    // point-decimal keeps byte-identical sidecar output.
    if g.standard != DimStandard::Ansi {
        d.insert(Name::from(b"Standard"), Object::Name(Name::from(b"iso")));
    }
    if g.format.decimal_marker != DecimalMarker::Point {
        d.insert(
            Name::from(b"DecimalMarker"),
            Object::Name(Name::from(b"comma")),
        );
    }
    match g.format.fraction {
        FractionMode::Decimal { places } => {
            d.insert(Name::from(b"Frac"), Object::Name(Name::from(b"decimal")));
            d.insert(Name::from(b"Places"), Object::Integer(i64::from(places)));
        }
        FractionMode::Fraction {
            denominator,
            reduce,
        } => {
            d.insert(Name::from(b"Frac"), Object::Name(Name::from(b"fraction")));
            d.insert(
                Name::from(b"Denom"),
                Object::Integer(i64::from(denominator)),
            );
            d.insert(Name::from(b"Reduce"), Object::Boolean(reduce));
        }
    }
    d.insert(Name::from(b"Visible"), Object::Boolean(g.visible));
    if let Some(ocg) = g.ocg {
        d.insert(Name::from(b"Ocg"), Object::Reference(ocg));
    }
    // The Pass 69.0 group-tier style. Every key is written ONLY when the group
    // actually overrides that property, so a document whose groups have never
    // been styled produces byte-identical sidecar output to what it produced
    // before this Pass existed (R34 minimal diff — and the reason no
    // `SIDECAR_VERSION` bump is owed here; see the constant's own note).
    put_style_keys(&mut d, group_style_keys(&g.style));
    Object::Dict(d)
}

/// A group's style as the keys [`put_style_keys`] writes.
fn group_style_keys(s: &GroupStyle) -> StyleKeys {
    StyleKeys {
        text_height: s.text_height,
        line_width: s.line_width,
        arrow_length: s.arrow_length,
        arrow_form: s.arrow_form,
        color: s.color,
        tolerance: s.tolerance,
        tolerance_places: s.tolerance_places,
        dash: s.dash,
        line_type_scale: s.line_type_scale,
        opacity: s.opacity,
        centre_mark_size: s.centre_mark_size,
        circle: s.circle,
        centre: s.centre,
    }
}

fn deserialize_group(obj: &Object) -> Option<Group> {
    let d = obj.as_dict()?;
    let id = GroupId(u32::try_from(d.get(b"Id").and_then(Object::as_int)?).ok()?);
    let name = string_of(d.get(b"Name")?)?;
    let unit = Unit::parse(&string_of(d.get(b"Unit")?)?)?;
    let scale = match name_of(d.get(b"Scale"))?.as_slice() {
        b"never" => ScaleState::NeverSet,
        b"one" => ScaleState::OneToOne,
        b"calibrated" => ScaleState::Calibrated {
            scale: d.get(b"ScaleValue").and_then(Object::as_number)?,
        },
        _ => return None,
    };
    // Absent takes the default; present but not an integer, or out of
    // bounds, makes the record unreadable rather than silently reformatted.
    let int = |k: &[u8], default: i64| d.get(k).map_or(Some(default), Object::as_int);
    let fraction = match name_of(d.get(b"Frac"))?.as_slice() {
        b"decimal" => FractionMode::Decimal {
            places: bounded_places(int(b"Places", 2)?)?,
        },
        b"fraction" => FractionMode::Fraction {
            denominator: bounded_denominator(int(b"Denom", 16)?)?,
            reduce: bool_of(d.get(b"Reduce")).unwrap_or(false),
        },
        _ => return None,
    };
    let visible = bool_of(d.get(b"Visible")).unwrap_or(true);
    let ocg = d.get(b"Ocg").and_then(Object::as_reference);
    Some(Group {
        id,
        name,
        scale,
        format: NumberFormat {
            unit,
            fraction,
            // Both OPTIONAL keys at the existing schema version, absent
            // meaning the pre-27.2 behaviour — the same additive discipline
            // `/Offset` and `/TextAlong` use, and for the same reason: a
            // version bump would trip the write-side refusal on every existing
            // dimensioned file.
            decimal_marker: match name_of(d.get(b"DecimalMarker")).as_deref() {
                Some(b"comma") => DecimalMarker::Comma,
                _ => DecimalMarker::Point,
            },
        },
        ocg,
        visible,
        standard: match name_of(d.get(b"Standard")).as_deref() {
            Some(b"iso") => DimStandard::Iso,
            _ => DimStandard::Ansi,
        },
        style: {
            let k = read_style_keys(d);
            GroupStyle {
                text_height: k.text_height,
                line_width: k.line_width,
                arrow_length: k.arrow_length,
                arrow_form: k.arrow_form,
                color: k.color,
                tolerance: k.tolerance,
                tolerance_places: k.tolerance_places,
                dash: k.dash,
                line_type_scale: k.line_type_scale,
                opacity: k.opacity,
                centre_mark_size: k.centre_mark_size,
                circle: k.circle,
                centre: k.centre,
            }
        },
    })
}

// ---- dimension (de)serialization --------------------------------------------

/// A ce-dimension group's **display settings** — number format, scale and
/// drafting standard — as a COS object, for the clipboard (`Pass 173.1`).
///
/// # Why this goes through the whole-group codec
///
/// Same reason [`serialize_kind`] goes through the whole-record one: a second
/// encoder for the same fields is how the two drift, and here the drift would
/// be silent in the worst way — a ce dimension's LABEL is derived from its
/// group's scale and format, so a field added to the document codec and
/// forgotten here produces a pasted ce dimension showing **a different
/// number** with nothing erroring.
///
/// The `/Id`, `/Name`, `/Ocg` and `/Visible` this writes are placeholders and
/// are discarded on read: a group id means nothing in another document, the
/// name travels separately on the clip, and an optional-content group is a
/// document-level object the paste re-creates.
#[doc(hidden)] // workspace-internal: pdfcer-core's edit session, not API
pub fn serialize_group_settings(
    format: &NumberFormat,
    scale: ScaleState,
    standard: DimStandard,
    style: &GroupStyle,
) -> Object {
    let mut group = Group::new(GroupId(0), "", format.unit);
    group.format = *format;
    group.scale = scale;
    group.standard = standard;
    group.style = *style;
    serialize_group(&group)
}

/// Read back what [`serialize_group_settings`] wrote, discarding the
/// placeholders.
#[doc(hidden)] // workspace-internal: pdfcer-core's edit session, not API
pub fn deserialize_group_settings(
    obj: &Object,
) -> Option<(NumberFormat, ScaleState, DimStandard, GroupStyle)> {
    let g = deserialize_group(obj)?;
    Some((g.format, g.scale, g.standard, g.style))
}

/// One ce dimension's own style overrides as a COS object, for the clipboard
/// (`Pass 173.1`).
///
/// The bottom tier of the style cascade — the properties this ce dimension
/// alone carries, distinct from its group's defaults. Routed through the
/// whole-record codec for the same anti-drift reason as its two siblings
/// above.
#[doc(hidden)] // workspace-internal: pdfcer-core's edit session, not API
pub fn serialize_overrides(style: &StyleOverrides) -> Object {
    serialize_dimension(&DimensionRecord {
        id: DimensionId(0),
        group: GroupId(0),
        // Not a style property, and the caller reads only the style keys
        // back. The text override travels on its own clip field
        // (`ClipAnnotation::Dimension::label_override`) rather than smuggled
        // through this throwaway record, because a reader of THIS function
        // would have no reason to look for it here.
        label_override: None,
        anchors: Vec::new(),
        // Any kind will do; the caller reads only the style keys back, and
        // reusing the real encoder is the point.
        kind: DimensionKind::Linear {
            a: Point::new(0.0, 0.0),
            b: Point::new(1.0, 0.0),
            constraint: pdfcer_vector::lines::AxisConstraint::Aligned,
            offset: 0.0,
            text_along: 0.5,
            extension_gap: [None; 2],
        },
        annot: None,
        ap: None,
        style: *style,
    })
}

/// Read back what [`serialize_overrides`] wrote.
///
/// Returns [`StyleOverrides::default`] — every field `None`, meaning "inherit
/// everything from the group" — when the payload cannot be read. That is the
/// safe direction: a ce dimension with no overrides looks like its group,
/// which is what an operator who never set one expects.
#[doc(hidden)] // workspace-internal: pdfcer-core's edit session, not API
pub fn deserialize_overrides(obj: &Object) -> StyleOverrides {
    deserialize_dimension(obj)
        .map(|r| r.style)
        .unwrap_or_default()
}

/// A [`DimensionKind`] alone, as a COS object, for the clipboard
/// (`Pass 169.0`).
///
/// # Why this goes through the whole-record codec rather than beside it
///
/// The kind's encoding lives inside [`serialize_dimension`], keyed by
/// `/Kind`. Writing a second encoder for the same enum is how the two drift:
/// a new `DimensionKind` variant would be added to one and not the other, and
/// the failure would be a clipboard that pastes the wrong shape — a
/// *plausible* wrong shape, since every variant is a valid ce dimension.
///
/// So this builds a throwaway record around the kind and reuses the one
/// encoder. The `/Id` and `/Group` it writes are placeholders and are
/// **discarded** on read: a dimension id means nothing in another document,
/// and the group travels by NAME on the clip (see
/// `ClipAnnotation::Dimension`) precisely
/// because a `GroupId` does not survive the trip either.
#[doc(hidden)] // workspace-internal: pdfcer-core's edit session, not API
pub fn serialize_kind(kind: &DimensionKind) -> Object {
    serialize_dimension(&DimensionRecord {
        id: DimensionId(0),
        group: GroupId(0),
        kind: kind.clone(),
        annot: None,
        ap: None,
        // The GEOMETRY encoder. The text override is not geometry and rides
        // its own clip field — see `serialize_overrides` above.
        label_override: None,
        anchors: Vec::new(),
        style: crate::style::StyleOverrides::default(),
    })
}

/// Read back what [`serialize_kind`] wrote, discarding the placeholder ids.
#[doc(hidden)] // workspace-internal: pdfcer-core's edit session, not API
pub fn deserialize_kind(obj: &Object) -> Option<DimensionKind> {
    deserialize_dimension(obj).map(|record| record.kind)
}

fn serialize_dimension(dim: &DimensionRecord) -> Object {
    let mut d = Dict::new();
    d.insert(Name::from(b"Id"), Object::Integer(i64::from(dim.id.0)));
    d.insert(
        Name::from(b"Group"),
        Object::Integer(i64::from(dim.group.0)),
    );
    match dim.kind {
        DimensionKind::Linear {
            a,
            b,
            constraint,
            offset,
            text_along,
            extension_gap,
        } => {
            d.insert(Name::from(b"Kind"), Object::Name(Name::from(b"linear")));
            d.insert(Name::from(b"A"), point_array(a));
            d.insert(Name::from(b"B"), point_array(b));
            d.insert(
                Name::from(b"Constraint"),
                Object::Name(Name(constraint_token(constraint).to_vec())),
            );
            // OPTIONAL, NOT a version bump: the read gate is a range, and an
            // absent key reads back as the 0.0 default. Written only when
            // non-zero, so a file without a standoff keeps identical bytes.
            if offset != 0.0 {
                d.insert(Name::from(b"Offset"), Object::Real(offset));
            }
            // Same optional-key discipline as /Offset: absent means centred,
            // which is where every pre-27.1 label sits.
            if text_along != 0.0 {
                d.insert(Name::from(b"TextAlong"), Object::Real(text_along));
            }
            // Per-end extension gaps (`Pass 369.0`); absent ⇒ the standard's.
            for (key, gap) in [
                (&b"GapA"[..], extension_gap[0]),
                (b"GapB", extension_gap[1]),
            ] {
                if let Some(g) = gap {
                    d.insert(Name::from(key), Object::Real(g));
                }
            }
        }
        DimensionKind::Angular {
            apex,
            dir_a,
            dir_b,
            radius,
            text_along,
        } => {
            // THIS key is why SIDECAR_VERSION went to 2, unlike /Offset and
            // /TextAlong which were optional-with-default and needed no bump.
            //
            // A new KIND is not a defaultable key. A build that does not know
            // the token `angular` hits `_ => return None` below and drops the
            // record entirely — so without a version bump an older pdfcer would
            // read the file, silently lose every angular ce dimension, and be
            // free to save it back that way. Permanent loss, invisible until
            // afterwards.
            //
            // With the bump, an older build still reads what it understands
            // but `sidecar_version` makes the session REFUSE to write
            // (`EditError::SidecarWrittenByNewerBuild`). Reading stays safe;
            // the destructive half is the one that is blocked.
            d.insert(Name::from(b"Kind"), Object::Name(Name::from(b"angular")));
            d.insert(Name::from(b"Apex"), point_array(apex));
            d.insert(Name::from(b"DirA"), point_array(dir_a));
            d.insert(Name::from(b"DirB"), point_array(dir_b));
            d.insert(Name::from(b"ArcRadius"), Object::Real(radius));
            if text_along != 0.0 {
                d.insert(Name::from(b"TextAlong"), Object::Real(text_along));
            }
        }
        DimensionKind::Perimeter {
            ref points,
            closed,
            area,
            offset,
            text_along,
        } => {
            // THIS key is why SIDECAR_VERSION went to 3 — see the constant's
            // own history note. Same argument as `angular`: an unknown kind
            // token drops the record, and a dropped record is permanent loss
            // the moment the older build saves.
            d.insert(Name::from(b"Kind"), Object::Name(Name::from(b"perimeter")));
            // FLAT `[x1 y1 x2 y2 ...]`, not an array of `[x y]` pairs, even
            // though `point_array` exists and every other key here uses it.
            //
            // The reason is the ANNOTATION: `/Vertices` (ISO 32000-1
            // §12.5.6.9 Table 178) is flat, and the sidecar's copy of the same
            // geometry is the thing a reader diffs against it when the two
            // disagree (decision 011 §2.4: disagreement is disclosed, and the
            // sidecar wins). Two layouts for one geometry would make that
            // comparison a transposition, and a transposition is a place to
            // get an index wrong.
            let mut flat = Vec::with_capacity(points.len() * 2);
            for p in points {
                flat.push(Object::Real(p.x));
                flat.push(Object::Real(p.y));
            }
            d.insert(Name::from(b"Points"), Object::Array(flat));
            // Written ALWAYS, not optional-when-false, and that breaks this
            // file's own optional-key discipline on purpose: open and closed
            // are two shapes the operator picks deliberately between, so an
            // absent key would have to silently mean one of them. There is no
            // legacy to be compatible with — the kind is new at this version —
            // so nothing is bought by defaulting it and a real fact is lost.
            d.insert(Name::from(b"Closed"), Object::Boolean(closed));
            // Optional: absent means a perimeter, so a document with no area
            // ce dimension re-serialises byte-identically (R34).
            if area && closed {
                d.insert(Name::from(b"Area"), Object::Boolean(true));
            }
            // Same optional-key discipline as the linear arm: a label that
            // was never dragged adds no keys.
            if offset != 0.0 {
                d.insert(Name::from(b"Offset"), Object::Real(offset));
            }
            if text_along != 0.0 {
                d.insert(Name::from(b"TextAlong"), Object::Real(text_along));
            }
        }
        DimensionKind::Circular {
            fit,
            show_diameter,
            show_circle,
            leader_angle,
            text_distance,
            centre_mark,
        } => {
            d.insert(Name::from(b"Kind"), Object::Name(Name::from(b"circular")));
            // Absent reads as shown, so a drawn circle adds no key (R34).
            if !show_circle {
                d.insert(Name::from(b"ShowCircle"), Object::Boolean(false));
            }
            if let Some(mark) = centre_mark {
                d.insert(Name::from(b"CentreMark"), Object::Boolean(true));
                put_mark_keys(&mut d, mark);
            }
            d.insert(Name::from(b"Center"), point_array(fit.center));
            d.insert(Name::from(b"Radius"), Object::Real(fit.radius));
            d.insert(Name::from(b"Residual"), Object::Real(fit.residual));
            d.insert(Name::from(b"Diameter"), Object::Boolean(show_diameter));
            // Optional-key discipline: an unplaced circular ce dimension adds
            // no key, so its sidecar re-serialises byte-identically (R34).
            if leader_angle != 0.0 {
                d.insert(Name::from(b"LeaderAngle"), Object::Real(leader_angle));
            }
            if let Some(t) = text_distance {
                d.insert(Name::from(b"TextDistance"), Object::Real(t));
            }
        }
        DimensionKind::CentreLine { .. } | DimensionKind::CentreMark { .. } => {
            put_centre_kind(&mut d, &dim.kind);
        }
    }
    if let Some(annot) = dim.annot {
        d.insert(Name::from(b"Annot"), Object::Reference(annot));
    }
    if let Some(ap) = dim.ap {
        d.insert(Name::from(b"Ap"), Object::Reference(ap));
    }
    // The Pass 69.0 per-ce-dimension overrides. Same optional-key discipline
    // as `/Offset`: written only where the operator actually ticked the
    // override, so a ce dimension that inherits everything adds no keys and the
    // sidecar bytes are unchanged from before this Pass.
    //
    // The measurement-side overrides use DIFFERENT key names from the group's
    // (`/OvUnit` rather than `/Unit`) even though the values are identical in
    // shape. Reusing `/Unit` inside a dimension dict would be a key that means
    // "the value" in one dict and "the override, absence meaning inherit" in
    // another - the same word for two different contracts, one grep apart.
    // The `Pass 175.0` text override (decision 097). Optional-key discipline
    // as everywhere else in this dict — a ce dimension that prints its
    // measurement adds no key, so every sidecar written before this Pass
    // re-serialises byte-identically (R34).
    //
    // A PDF TEXT STRING (§7.9.2.2) via `encode_text_string`, not raw UTF-8
    // bytes: this value is operator-typed, so it is the first thing in this
    // dict that can contain a character outside ASCII, and a raw-UTF-8 write
    // would be read back by `decode_text_string` as PDFDocEncoding — one byte
    // per byte — turning an e-acute into two mojibake characters on the round
    // trip. The encoder picks PDFDocEncoding when the whole string fits and
    // UTF-16BE otherwise, and the decoder is driven by the BOM, so the pair
    // is self-describing.
    //
    // Note this is a WIDER repertoire than the caption can actually DRAW
    // (`WinAnsiEncoding`, enforced at `EditSession::dimensions_mut().set_dimension_label`).
    // That asymmetry is intentional: storage must be able to round-trip
    // whatever a future font capability lets the baker draw, and a storage
    // format that could hold less than the verb accepts would turn a
    // widening of the verb into a silent truncation of old files.
    if let Some(text) = dim.label_override.as_deref() {
        d.insert(
            Name::from(b"LabelOverride"),
            Object::String(pdfcer_fonts::textstring::encode_text_string(text)),
        );
    }
    put_override_keys(&mut d, &dim.style);
    super::anchor::put_anchor_keys(&mut d, &dim.anchors);
    put_style_keys(
        &mut d,
        StyleKeys {
            text_height: dim.style.text_height,
            line_width: dim.style.line_width,
            arrow_length: dim.style.arrow_length,
            arrow_form: dim.style.arrow_form,
            color: dim.style.color,
            tolerance: dim.style.tolerance,
            tolerance_places: dim.style.tolerance_places,
            dash: dim.style.dash,
            line_type_scale: dim.style.line_type_scale,
            opacity: dim.style.opacity,
            centre_mark_size: dim.style.centre_mark_size,
            circle: dim.style.circle,
            centre: dim.style.centre,
        },
    );
    Object::Dict(d)
}

fn deserialize_dimension(obj: &Object) -> Option<DimensionRecord> {
    let d = obj.as_dict()?;
    let id = DimensionId(u32::try_from(d.get(b"Id").and_then(Object::as_int)?).ok()?);
    let group = GroupId(u32::try_from(d.get(b"Group").and_then(Object::as_int)?).ok()?);
    let kind = match name_of(d.get(b"Kind"))?.as_slice() {
        b"linear" => DimensionKind::Linear {
            a: point_of(d.get(b"A")?)?,
            b: point_of(d.get(b"B")?)?,
            constraint: parse_constraint(&name_of(d.get(b"Constraint"))?)?,
            // Absent in every sidecar written before Pass 27.0. The 0.0
            // default is what makes that migration free rather than lossy.
            offset: placement_of(d.get(b"Offset")),
            text_along: placement_of(d.get(b"TextAlong")),
            extension_gap: [gap_of(d.get(b"GapA")), gap_of(d.get(b"GapB"))],
        },
        b"angular" => DimensionKind::Angular {
            apex: point_of(d.get(b"Apex")?)?,
            dir_a: point_of(d.get(b"DirA")?)?,
            dir_b: point_of(d.get(b"DirB")?)?,
            radius: d.get(b"ArcRadius").and_then(Object::as_number)?,
            text_along: placement_of(d.get(b"TextAlong")),
        },
        b"perimeter" => {
            // Absent means OPEN. That is the safe reading rather than the
            // symmetric one: the write side always emits this key, so an
            // absent one means a hand-edited or truncated sidecar, and
            // reconstructing an open path from a possibly-closed one under-
            // reports the length by one segment instead of inventing a
            // segment that may cross the drawing.
            let closed = bool_of(d.get(b"Closed")).unwrap_or(false);
            DimensionKind::Perimeter {
                points: flat_points(d.get(b"Points")?)?,
                closed,
                // An area needs a closed outline; an `/Area` on an open path
                // is ignored rather than honoured.
                area: closed && bool_of(d.get(b"Area")).unwrap_or(false),
                offset: placement_of(d.get(b"Offset")),
                text_along: placement_of(d.get(b"TextAlong")),
            }
        }
        b"circular" => DimensionKind::Circular {
            fit: FitCircle {
                center: point_of(d.get(b"Center")?)?,
                radius: d.get(b"Radius").and_then(Object::as_number)?,
                residual: d
                    .get(b"Residual")
                    .and_then(Object::as_number)
                    .unwrap_or(0.0),
            },
            show_diameter: bool_of(d.get(b"Diameter")).unwrap_or(false),
            show_circle: bool_of(d.get(b"ShowCircle")).unwrap_or(true),
            leader_angle: placement_of(d.get(b"LeaderAngle")),
            text_distance: d
                .get(b"TextDistance")
                .and_then(Object::as_number)
                .filter(|v| usable_page_value(*v)),
            centre_mark: bool_of(d.get(b"CentreMark"))
                .unwrap_or(false)
                .then(|| read_mark_keys(d)),
        },
        token => read_centre_kind(token, d)?,
    };
    let appearance = read_style_keys(d);
    Some(DimensionRecord {
        id,
        group,
        kind,
        anchors: super::anchor::read_anchor_keys(d),
        annot: d.get(b"Annot").and_then(Object::as_reference),
        ap: d.get(b"Ap").and_then(Object::as_reference),
        // Absent ⇒ this ce dimension prints its measurement, which is what
        // every sidecar written before `Pass 175.0` means and what a fresh
        // one means today. The decoder's replacement count is deliberately
        // ignored: a malformed stored string is still the closest thing to
        // what the operator typed that survives, and dropping the whole
        // override because one byte was undecodable would silently restore
        // the measured caption — the exact failure this key exists to
        // prevent, arrived at from the reader side.
        label_override: match d.get(b"LabelOverride") {
            Some(Object::String(bytes)) => Some(decode_text_string(bytes).text),
            _ => None,
        },
        style: StyleOverrides {
            unit: name_of(d.get(b"OvUnit"))
                .and_then(|n| String::from_utf8(n).ok())
                .and_then(|t| Unit::parse(&t)),
            fraction: read_override_fraction(d),
            decimal_marker: match name_of(d.get(b"OvDecimalMarker")).as_deref() {
                Some(b"comma") => Some(DecimalMarker::Comma),
                Some(b"point") => Some(DecimalMarker::Point),
                _ => None,
            },
            standard: match name_of(d.get(b"OvStandard")).as_deref() {
                Some(b"iso") => Some(DimStandard::Iso),
                Some(b"ansi") => Some(DimStandard::Ansi),
                _ => None,
            },
            text_height: appearance.text_height,
            line_width: appearance.line_width,
            arrow_length: appearance.arrow_length,
            arrow_form: appearance.arrow_form,
            color: appearance.color,
            tolerance: appearance.tolerance,
            tolerance_places: appearance.tolerance_places,
            dash: appearance.dash,
            line_type_scale: appearance.line_type_scale,
            opacity: appearance.opacity,
            centre_mark_size: appearance.centre_mark_size,
            circle: appearance.circle,
            centre: appearance.centre,
        },
    })
}

// ---- centre geometry (Pass 739.0, Pass 740.0) --------------------------------

/// The `centreline` / `centremark` record keys. `/Center` `/Radius`
/// `/Residual` mean what they mean on a `circular` record.
fn put_centre_kind(d: &mut Dict, kind: &DimensionKind) {
    match *kind {
        DimensionKind::CentreLine { a, b } => {
            d.insert(Name::from(b"Kind"), Object::Name(Name::from(b"centreline")));
            d.insert(Name::from(b"A"), point_array(a));
            d.insert(Name::from(b"B"), point_array(b));
        }
        DimensionKind::CentreMark { fit, mark } => {
            d.insert(Name::from(b"Kind"), Object::Name(Name::from(b"centremark")));
            d.insert(Name::from(b"Center"), point_array(fit.center));
            d.insert(Name::from(b"Radius"), Object::Real(fit.radius));
            d.insert(Name::from(b"Residual"), Object::Real(fit.residual));
            put_mark_keys(d, mark);
        }
        _ => {}
    }
}

/// The centre kind spelled `token`, or `None` for an unknown token or a
/// record missing its geometry.
fn read_centre_kind(token: &[u8], d: &Dict) -> Option<DimensionKind> {
    match token {
        b"centreline" => Some(DimensionKind::CentreLine {
            a: point_of(d.get(b"A")?)?,
            b: point_of(d.get(b"B")?)?,
        }),
        b"centremark" => Some(DimensionKind::CentreMark {
            fit: FitCircle {
                center: point_of(d.get(b"Center")?)?,
                radius: positive_of(d.get(b"Radius"))?,
                residual: d
                    .get(b"Residual")
                    .and_then(Object::as_number)
                    .unwrap_or(0.0),
            },
            mark: read_mark_keys(d),
        }),
        _ => None,
    }
}

/// A centre mark's optional keys: absent `/MarkExt` is no extension lines,
/// absent `/MarkAngle` is 0.
fn put_mark_keys(d: &mut Dict, mark: CentreMarkSpec) {
    if mark.extension_lines {
        d.insert(Name::from(b"MarkExt"), Object::Boolean(true));
    }
    if mark.angle != 0.0 {
        d.insert(Name::from(b"MarkAngle"), Object::Real(mark.angle));
    }
}

fn read_mark_keys(d: &Dict) -> CentreMarkSpec {
    CentreMarkSpec {
        extension_lines: bool_of(d.get(b"MarkExt")).unwrap_or(false),
        angle: placement_of(d.get(b"MarkAngle")),
    }
}

// ---- style (de)serialization (Pass 69.0) ------------------------------------

/// The five APPEARANCE properties, as `Option`s - the shape both tiers of the
/// cascade store, and therefore the shape both read and write.
///
/// A private carrier type rather than ten positional arguments: the group tier
/// ([`GroupStyle`]) and the ce-dimension tier ([`StyleOverrides`]) have
/// different field sets overall but identical appearance halves, and the whole
/// point of a shared writer is that the two can never encode the same property
/// differently.
struct StyleKeys {
    text_height: Option<f64>,
    line_width: Option<f64>,
    arrow_length: Option<f64>,
    arrow_form: Option<ArrowForm>,
    color: Option<Color>,
    tolerance: Option<Tolerance>,
    tolerance_places: Option<u32>,
    dash: Option<LineTypeRef>,
    line_type_scale: Option<f64>,
    opacity: Option<f64>,
    centre_mark_size: Option<CentreMarkSize>,
    circle: PartStroke,
    centre: CentreStyle,
}

/// Write the appearance keys that are actually set. Absent = inherit.
/// A circle stroke goes in its own `/Circle` dict under the same key names as
/// the ce dimension's lines, written only when some field is set.
fn put_style_keys(d: &mut Dict, k: StyleKeys) {
    if let Some(v) = k.text_height {
        d.insert(Name::from(b"TextHeight"), Object::Real(v));
    }
    if let Some(v) = k.line_width {
        d.insert(Name::from(b"LineWidth"), Object::Real(v));
    }
    if let Some(v) = k.arrow_length {
        d.insert(Name::from(b"ArrowLength"), Object::Real(v));
    }
    if let Some(v) = k.arrow_form {
        d.insert(
            Name::from(b"ArrowForm"),
            Object::Name(Name::from(v.token().as_bytes())),
        );
    }
    if let Some(c) = k.color {
        d.insert(Name::from(b"Color"), c.to_array());
    }
    // The tolerance (Pass 69.1): a type name plus, for the two numeric types,
    // a pair of values under names that say which is which. A positional
    // `[a b]` array would be one transposition away from turning a `+0.2/-0.1`
    // into a `-0.1/+0.2`, and nothing downstream could tell.
    if let Some(t) = k.tolerance {
        d.insert(
            Name::from(b"Tolerance"),
            Object::Name(Name::from(t.token().as_bytes())),
        );
        match t {
            Tolerance::Symmetric { magnitude } => {
                d.insert(Name::from(b"TolMagnitude"), Object::Real(magnitude));
            }
            Tolerance::Deviation { plus, minus } => {
                d.insert(Name::from(b"TolPlus"), Object::Real(plus));
                d.insert(Name::from(b"TolMinus"), Object::Real(minus));
            }
            Tolerance::Limit { upper, lower } => {
                d.insert(Name::from(b"TolUpper"), Object::Real(upper));
                d.insert(Name::from(b"TolLower"), Object::Real(lower));
            }
            Tolerance::None | Tolerance::Basic | Tolerance::Min | Tolerance::Max => {}
        }
    }
    if let Some(places) = k.tolerance_places {
        d.insert(Name::from(b"TolPlaces"), Object::Integer(i64::from(places)));
    }
    // `/Dash []` is an explicit solid override, distinct from absent.
    if let Some(dash) = k.dash {
        d.insert(Name::from(b"Dash"), dash_value(dash));
    }
    if let Some(v) = k.line_type_scale {
        d.insert(Name::from(b"LineTypeScale"), Object::Real(v));
    }
    if let Some(v) = k.opacity {
        d.insert(Name::from(b"Opacity"), Object::Real(v));
    }
    if let Some(size) = k.centre_mark_size {
        super::sidecar_centre::put_mark_size(d, b"MarkSize", size);
    }
    if !k.circle.is_follow() {
        d.insert(Name::from(b"Circle"), put_part_stroke(k.circle));
    }
    super::sidecar_centre::put_centre(d, k.centre);
}

/// A part stroke as a dict of its set fields: `/Dash`, `/LineWidth`,
/// `/Color`, encoded as on the ce dimension itself.
pub(super) fn put_part_stroke(p: PartStroke) -> Object {
    let mut d = Dict::new();
    if let Some(dash) = p.dash {
        d.insert(Name::from(b"Dash"), dash_value(dash));
    }
    if let Some(w) = p.width {
        d.insert(Name::from(b"LineWidth"), Object::Real(w));
    }
    if let Some(c) = p.color {
        d.insert(Name::from(b"Color"), c.to_array());
    }
    Object::Dict(d)
}

/// The part stroke under `key`; absent, malformed or out-of-range fields
/// follow the ce dimension.
pub(super) fn read_part_stroke(d: &Dict, key: &[u8]) -> PartStroke {
    let Some(p) = d.get(key).and_then(Object::as_dict) else {
        return PartStroke::FOLLOW;
    };
    PartStroke::FOLLOW
        .with_line_type(dash_of(p.get(b"Dash")))
        .with_width(positive_of(p.get(b"LineWidth")))
        .with_color(color_of(p.get(b"Color")))
}

/// A named line type as its token, custom runs as an array of points.
fn dash_value(dash: LineTypeRef) -> Object {
    match dash {
        LineTypeRef::Named(t) => Object::Name(Name::from(t.token().as_bytes())),
        LineTypeRef::Custom(d) => {
            Object::Array(d.pattern().iter().copied().map(Object::Real).collect())
        }
    }
}

/// `/Dash` back: an array is custom runs, a name a line type; an unknown
/// name (a later build's type) reads as unset.
fn dash_of(o: Option<&Object>) -> Option<LineTypeRef> {
    match o {
        Some(Object::Array(a)) => a
            .iter()
            .map(Object::as_number)
            .collect::<Option<Vec<f64>>>()
            .and_then(|p| DimDash::new(&p))
            .map(LineTypeRef::Custom),
        Some(Object::Name(n)) => std::str::from_utf8(n.as_bytes())
            .ok()
            .and_then(LineType::parse)
            .map(LineTypeRef::Named),
        _ => None,
    }
}

/// Read the appearance keys back. Anything absent, malformed, or outside a
/// usable range reads as `None` - i.e. **inherit** - never as a wrong value.
///
/// # Why an out-of-range number inherits rather than clamping
///
/// These come out of the FILE. A `/LineWidth` of `-3` or `1e12` is corruption
/// or another product's bug, and clamping it to something plausible would draw
/// a ce dimension the operator never asked for while reporting nothing.
/// Falling back to inheritance draws what the group says, which is an answer
/// the operator DID give.
fn read_style_keys(d: &Dict) -> StyleKeys {
    StyleKeys {
        text_height: positive_of(d.get(b"TextHeight")),
        line_width: positive_of(d.get(b"LineWidth")),
        arrow_length: positive_of(d.get(b"ArrowLength")),
        arrow_form: name_of(d.get(b"ArrowForm"))
            .and_then(|n| String::from_utf8(n).ok())
            .and_then(|t| ArrowForm::parse(&t)),
        color: color_of(d.get(b"Color")),
        tolerance: read_tolerance(d),
        tolerance_places: d
            .get(b"TolPlaces")
            .and_then(Object::as_int)
            .and_then(|v| u32::try_from(v).ok())
            .filter(|p| *p <= 12),
        dash: dash_of(d.get(b"Dash")),
        line_type_scale: d
            .get(b"LineTypeScale")
            .and_then(Object::as_number)
            .filter(|v| super::line_type::line_type_scale_in_range(*v)),
        opacity: d
            .get(b"Opacity")
            .and_then(Object::as_number)
            .filter(|v| super::dash::opacity_in_range(*v)),
        centre_mark_size: super::sidecar_centre::read_mark_size(d, b"MarkSize"),
        circle: read_part_stroke(d, b"Circle"),
        centre: super::sidecar_centre::read_centre(d),
    }
}

/// Read a tolerance back, or `None` for absent/malformed/invalid.
///
/// Runs the value through [`Tolerance::validate`] rather than trusting it,
/// which is the difference between a file describing a tolerance and a file
/// describing a tolerance that could be drawn. An inverted limit pair out of a
/// corrupted file would otherwise print a drawing stating the maximum is below
/// the minimum — a manufacturing defect delivered by a parser.
fn read_tolerance(d: &Dict) -> Option<Tolerance> {
    let num = |key: &[u8]| d.get(key).and_then(Object::as_number);
    let t = match name_of(d.get(b"Tolerance"))?.as_slice() {
        b"none" => Tolerance::None,
        b"basic" => Tolerance::Basic,
        b"min" => Tolerance::Min,
        b"max" => Tolerance::Max,
        b"symmetric" => Tolerance::Symmetric {
            magnitude: num(b"TolMagnitude")?,
        },
        b"deviation" => Tolerance::Deviation {
            plus: num(b"TolPlus")?,
            minus: num(b"TolMinus")?,
        },
        b"limit" => Tolerance::Limit {
            upper: num(b"TolUpper")?,
            lower: num(b"TolLower")?,
        },
        _ => return None,
    };
    t.validate().ok()
}

/// Write the four MEASUREMENT-side overrides (unit, fraction, marker,
/// standard), under `Ov`-prefixed keys. See the call site for why the prefix.
fn put_override_keys(d: &mut Dict, o: &StyleOverrides) {
    if let Some(u) = o.unit {
        d.insert(
            Name::from(b"OvUnit"),
            Object::Name(Name::from(u.token().as_bytes())),
        );
    }
    match o.fraction {
        Some(FractionMode::Decimal { places }) => {
            d.insert(Name::from(b"OvFrac"), Object::Name(Name::from(b"decimal")));
            d.insert(Name::from(b"OvPlaces"), Object::Integer(i64::from(places)));
        }
        Some(FractionMode::Fraction {
            denominator,
            reduce,
        }) => {
            d.insert(Name::from(b"OvFrac"), Object::Name(Name::from(b"fraction")));
            d.insert(
                Name::from(b"OvDenom"),
                Object::Integer(i64::from(denominator)),
            );
            d.insert(Name::from(b"OvReduce"), Object::Boolean(reduce));
        }
        None => {}
    }
    if let Some(m) = o.decimal_marker {
        d.insert(
            Name::from(b"OvDecimalMarker"),
            Object::Name(Name::from(match m {
                DecimalMarker::Comma => b"comma".as_slice(),
                DecimalMarker::Point => b"point".as_slice(),
            })),
        );
    }
    if let Some(std) = o.standard {
        d.insert(
            Name::from(b"OvStandard"),
            Object::Name(Name::from(match std {
                DimStandard::Iso => b"iso".as_slice(),
                DimStandard::Ansi => b"ansi".as_slice(),
            })),
        );
    }
}

/// The per-ce-dimension fraction/precision override, or `None` to inherit.
///
/// Unlike the group's reader, a missing `/OvPlaces` does NOT fall back to a
/// default of 2: an `/OvFrac /decimal` with no digit count is a malformed
/// override, and inventing a precision the file does not state is exactly the
/// silent substitution rule 4 forbids. It inherits instead.
fn read_override_fraction(d: &Dict) -> Option<FractionMode> {
    match name_of(d.get(b"OvFrac"))?.as_slice() {
        b"decimal" => Some(FractionMode::Decimal {
            places: bounded_places(d.get(b"OvPlaces").and_then(Object::as_int)?)?,
        }),
        b"fraction" => Some(FractionMode::Fraction {
            denominator: bounded_denominator(d.get(b"OvDenom").and_then(Object::as_int)?)?,
            reduce: bool_of(d.get(b"OvReduce")).unwrap_or(false),
        }),
        _ => None,
    }
}

/// A strictly-positive, finite, sanely-bounded number from the file, or `None`.
///
/// The bound is [`MAX_PAGE_VALUE`] for the same reason the geometry guard uses
/// it: a text height of 1e9 points is not a preference, and letting it reach
/// the writer produces a `/Rect` that breaks every reader downstream.
pub(super) fn positive_of(obj: Option<&Object>) -> Option<f64> {
    let v = obj.and_then(Object::as_number)?;
    (v.is_finite() && v > 0.0 && v <= MAX_PAGE_VALUE).then_some(v)
}

/// A `[g]`, `[r g b]` or `[c m y k]` colour array (the length names the
/// device space, as for `/C`) with every component in 0.0-1.0, or `None`.
///
/// Out-of-range components inherit rather than clamp - same argument as
/// [`read_style_keys`]: a clamped colour is a colour the operator never chose.
fn color_of(obj: Option<&Object>) -> Option<Color> {
    let a = obj.and_then(Object::as_array)?;
    let mut c = Vec::with_capacity(a.len());
    for o in a {
        let v = o.as_number()?;
        if !(v.is_finite() && (0.0..=1.0).contains(&v)) {
            return None;
        }
        c.push(v);
    }
    match *c.as_slice() {
        [v] => Some(Color::Gray(v)),
        [r, g, b] => Some(Color::Rgb(r, g, b)),
        [cy, m, y, k] => Some(Color::Cmyk(cy, m, y, k)),
        _ => None,
    }
}

// ---- small object helpers ---------------------------------------------------

fn point_array(p: Point) -> Object {
    Object::Array(vec![Object::Real(p.x), Object::Real(p.y)])
}

/// The largest page-space magnitude a sidecar value may claim (Pass 27.3).
///
/// PDF's own architectural limit for a page dimension is 14,400 units (200
/// inches, Annex C.1), so a coordinate or standoff three orders past that is
/// not geometry — it is corruption, a hand edit, or another product's bug.
/// The ceiling is deliberately generous rather than tight: the job here is to
/// stop absurdity reaching the writer, not to second-guess an unusual drawing.
pub const MAX_PAGE_VALUE: f64 = 1.0e7;

/// Whether a page-space number is usable.
///
/// **Public since `Pass 107.0`** and no longer only about file-supplied
/// values: `pdfcer_core::edit::EditSession`'s vertex verbs hold caller-supplied
/// coordinates to the identical test before they reach the writer. One
/// function rather than one rule written twice — two definitions of "a usable
/// page coordinate" would drift, and the drift would show up as a NaN that the
/// reader rejects but the writer accepted (R92).
///
/// # Why this guard exists
///
/// These values come out of the FILE, and everything downstream of them is
/// geometry that ends up in `/Rect` and `/L`. Measured on 2026-08-05, with no
/// guard:
///
/// - `/Offset 1e308` wrote a **300-digit decimal** into `/Rect`, far past
///   PDF's ~3.4e38 architectural limit for a real;
/// - `/Offset inf` made the dimension **silently vanish** — `/Rect [-2 -2 3
///   3]`, `/L [0 0 0 0]` — while `/Contents` still read "200.00 pt". A
///   measurement that disappears while still claiming a value is the worst of
///   the available outcomes, because nothing on screen says anything is wrong.
///
/// The bounds accumulator already drops non-finite points, which is what makes
/// the failure quiet rather than loud. This stops it upstream instead.
#[must_use]
pub fn usable_page_value(v: f64) -> bool {
    v.is_finite() && v.abs() <= MAX_PAGE_VALUE
}

/// A file-supplied placement scalar, or the 0.0 default if it is unusable.
///
/// Defaulting rather than dropping the record: a standoff is a presentation
/// detail with a meaningful zero, so a corrupt one costs the operator the
/// dimension's POSITION, not the dimension. The measured points are held to a
/// stricter standard below, because a dimension whose geometry is corrupt has
/// no meaning to preserve.
/// A per-end extension gap: a usable, non-negative number, else `None` (the
/// standard's gap). A hand-edited negative is dropped rather than drawn.
fn gap_of(obj: Option<&Object>) -> Option<f64> {
    obj.and_then(Object::as_number)
        .filter(|v| usable_page_value(*v) && *v >= 0.0)
}

fn placement_of(obj: Option<&Object>) -> f64 {
    obj.and_then(Object::as_number)
        .filter(|v| usable_page_value(*v))
        .unwrap_or(0.0)
}

/// A flat `[x1 y1 x2 y2 ...]` array read back as points (`Pass 107.0`).
///
/// `None` — which drops the whole ce-dimension record — for anything that is
/// not an even-length array of at least two coordinates, or that carries a
/// non-finite or out-of-page value. A perimeter reconstructed from half a
/// vertex list would draw a shape the operator never picked AND print a length
/// nobody measured, which is worse than the record being reported missing:
/// the first is a wrong measurement that looks right.
fn flat_points(obj: &Object) -> Option<Vec<Point>> {
    let arr = obj.as_array()?;
    if arr.len() < 2 || arr.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(arr.len() / 2);
    // A pairwise walk over the iterator rather than `chunks_exact(2)` plus
    // indexing: the even-length check above already guarantees the pairs, and
    // this form has no index to be out of bounds (`clippy::indexing_slicing`,
    // ARCHITECTURE.md §10).
    let mut it = arr.iter();
    while let (Some(xo), Some(yo)) = (it.next(), it.next()) {
        let x = xo.as_number()?;
        let y = yo.as_number()?;
        if !usable_page_value(x) || !usable_page_value(y) {
            return None;
        }
        out.push(Point::new(x, y));
    }
    Some(out)
}

fn point_of(obj: &Object) -> Option<Point> {
    let a = obj.as_array()?;
    let x = a.first()?.as_number()?;
    let y = a.get(1)?.as_number()?;
    // `None` drops the whole dimension record — the sidecar's existing
    // malformed-entry posture. A measured point that is infinite or absurd
    // does not describe anything, and keeping the record would mean drawing a
    // dimension between coordinates nobody chose.
    (usable_page_value(x) && usable_page_value(y)).then(|| Point::new(x, y))
}

const fn constraint_token(c: AxisConstraint) -> &'static [u8] {
    match c {
        AxisConstraint::Aligned => b"aligned",
        AxisConstraint::Horizontal => b"horizontal",
        AxisConstraint::Vertical => b"vertical",
    }
}

fn parse_constraint(bytes: &[u8]) -> Option<AxisConstraint> {
    match bytes {
        b"aligned" => Some(AxisConstraint::Aligned),
        b"horizontal" => Some(AxisConstraint::Horizontal),
        b"vertical" => Some(AxisConstraint::Vertical),
        _ => None,
    }
}

/// A PDF text string (ISO 32000-2 §7.9.2.2): UTF-16BE or UTF-8 behind a
/// byte-order mark, else PDFDocEncoding. Another writer shares this layout
/// (`/PieceInfo /PCft_Measure`), so a group name is a text string, not UTF-8.
fn string_of(obj: &Object) -> Option<String> {
    match obj {
        Object::String(bytes) => Some(decode_text_string(bytes).text),
        _ => None,
    }
}

fn name_of(obj: Option<&Object>) -> Option<Vec<u8>> {
    obj?.as_name().map(|n| n.as_bytes().to_vec())
}

fn bool_of(obj: Option<&Object>) -> Option<bool> {
    match obj? {
        Object::Boolean(b) => Some(*b),
        _ => None,
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::float_cmp
)]
mod tests {
    use super::*;
    use crate::group::DEFAULT_GROUP_ID;
    use pdfcer_model::object::ObjId;

    fn sample_model() -> DimensionModel {
        let mut m = DimensionModel::new();
        // Calibrate the default group and add a couple of groups + dims.
        m.set_group_scale(
            DEFAULT_GROUP_ID,
            ScaleState::Calibrated { scale: 0.05 },
            NumberFormat::decimal(Unit::Meter, 3),
        );
        let fp = m.add_group("Floor Plan", Unit::FeetInches).unwrap();
        m.set_group_scale(
            fp,
            ScaleState::OneToOne,
            NumberFormat::feet_inches(8, false),
        );
        m.set_group_visible(fp, false);
        let d1 = m
            .add_dimension(
                DEFAULT_GROUP_ID,
                DimensionKind::Linear {
                    a: Point::new(1.0, 2.0),
                    b: Point::new(3.0, 4.0),
                    constraint: AxisConstraint::Horizontal,
                    offset: 0.0,
                    text_along: 0.0,
                    extension_gap: [None; 2],
                },
            )
            .unwrap();
        // Wire fake object handles to prove they round-trip.
        m.dimension_mut(d1).unwrap().annot = Some(ObjId::new(20, 0));
        m.dimension_mut(d1).unwrap().ap = Some(ObjId::new(21, 0));
        m.add_dimension(
            fp,
            DimensionKind::Circular {
                fit: FitCircle {
                    center: Point::new(50.0, 60.0),
                    radius: 12.5,
                    residual: 0.3,
                },
                show_diameter: true,
                show_circle: true,
                leader_angle: 0.0,
                text_distance: None,
                centre_mark: None,
            },
        )
        .unwrap();
        m.group_mut(fp).unwrap().ocg = Some(ObjId::new(30, 0));
        m
    }

    #[test]
    fn model_round_trips_through_the_sidecar() {
        let m = sample_model();
        let obj = serialize_model(&m);
        let back = deserialize_model(&obj).expect("valid sidecar");
        assert_eq!(back, m, "sidecar round-trip must be lossless");
    }

    #[test]
    fn a_malformed_sidecar_yields_none_not_panic() {
        assert!(deserialize_model(&Object::Null).is_none());
        assert!(deserialize_model(&Object::Integer(3)).is_none());
        // Wrong version.
        let mut d = Dict::new();
        d.insert(Name::from(b"Version"), Object::Integer(999));
        assert!(deserialize_model(&Object::Dict(d)).is_none());
        // Right version but no default group → incoherent → None.
        let mut d2 = Dict::new();
        d2.insert(Name::from(b"Version"), Object::Integer(SIDECAR_VERSION));
        d2.insert(Name::from(b"Groups"), Object::Array(vec![]));
        assert!(deserialize_model(&Object::Dict(d2)).is_none());
    }

    #[test]
    fn wiring_handles_and_ocg_survive_the_round_trip() {
        let m = sample_model();
        let back = deserialize_model(&serialize_model(&m)).unwrap();
        let d1 = back.dimensions()[0].clone();
        assert_eq!(d1.annot, Some(ObjId::new(20, 0)));
        assert_eq!(d1.ap, Some(ObjId::new(21, 0)));
        let fp = back
            .groups()
            .iter()
            .find(|g| g.name == "Floor Plan")
            .unwrap();
        assert_eq!(fp.ocg, Some(ObjId::new(30, 0)));
        assert!(!fp.visible);
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod angular_sidecar_tests {
    use super::*;
    use crate::group::{DEFAULT_GROUP_ID, DimensionKind, DimensionModel};
    use pdfcer_geom::geometry::Point;

    fn wedge() -> DimensionKind {
        let r = 42.5f64.to_radians();
        DimensionKind::Angular {
            apex: Point::new(120.0, 90.0),
            dir_a: Point::new(1.0, 0.0),
            dir_b: Point::new(r.cos(), r.sin()),
            radius: 55.0,
            text_along: 7.5,
        }
    }

    /// An angular ce dimension survives serialise → deserialise unchanged.
    #[test]
    fn an_angular_dimension_round_trips() {
        let mut model = DimensionModel::new();
        let id = model.add_dimension(DEFAULT_GROUP_ID, wedge()).unwrap();
        let back = deserialize_model(&serialize_model(&model)).expect("must deserialise");
        let d = back.dimension(id).expect("the record must survive");
        assert_eq!(d.kind, wedge(), "the geometry must round-trip exactly");
    }

    /// The version bump is REAL, and this is why it had to happen.
    ///
    /// A new kind is not a defaultable key. An older build hits the
    /// `_ => return None` arm for the unknown token and drops the record —
    /// so without the bump it would read the file, silently lose every
    /// angular ce dimension, and be free to save it back that way.
    ///
    /// Asserting the number directly rather than the mechanism, because the
    /// mechanism (`sidecar_version` gating the write) already has its own
    /// test; what this pins is that somebody did not later "tidy" the version
    /// back down while the `angular` token stayed.
    #[test]
    fn writing_an_angular_dimension_declares_a_version_old_builds_will_refuse() {
        let mut model = DimensionModel::new();
        model.add_dimension(DEFAULT_GROUP_ID, wedge()).unwrap();
        let obj = serialize_model(&model);
        let v = sidecar_version(&obj).expect("a version must be written");
        assert!(
            v >= 2,
            "a sidecar containing an `angular` kind must declare version 2 or \
             later, or an older pdfcer will drop those dimensions and then be \
             allowed to overwrite the file without them; got {v}"
        );
    }

    /// A version-1 sidecar (no angular dimensions) still loads.
    ///
    /// The other half of the migration: bumping the version must not orphan
    /// every file written before it.
    #[test]
    fn a_version_one_sidecar_still_loads() {
        let mut model = DimensionModel::new();
        model
            .add_dimension(
                DEFAULT_GROUP_ID,
                DimensionKind::Circular {
                    fit: crate::fit::FitCircle {
                        center: Point::new(10.0, 10.0),
                        radius: 5.0,
                        residual: 0.0,
                    },
                    show_diameter: false,
                    show_circle: true,
                    leader_angle: 0.0,
                    text_distance: None,
                    centre_mark: None,
                },
            )
            .unwrap();
        let Object::Dict(mut d) = serialize_model(&model) else {
            panic!("the sidecar is a dictionary");
        };
        d.insert(Name::from(b"Version"), Object::Integer(1));
        let back = deserialize_model(&Object::Dict(d)).expect("a v1 sidecar must still load");
        assert_eq!(
            back.dimensions().len(),
            1,
            "and must keep its dimensions rather than coming back empty"
        );
    }
}

/// Pass 69.0 - the style cascade's sidecar half.
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod style_sidecar_tests {
    use super::*;
    use crate::group::DEFAULT_GROUP_ID;
    use pdfcer_geom::geometry::Point;

    /// A model with one calibrated group and one linear ce dimension, and NO
    /// style anywhere - the pre-Pass-69.0 shape, which is what the
    /// compatibility assertions below need.
    fn sample_model() -> DimensionModel {
        let mut m = DimensionModel::new();
        m.set_group_scale(
            DEFAULT_GROUP_ID,
            ScaleState::Calibrated { scale: 0.05 },
            NumberFormat::decimal(Unit::Meter, 3),
        );
        m.add_dimension(
            DEFAULT_GROUP_ID,
            DimensionKind::Linear {
                a: Point::new(1.0, 2.0),
                b: Point::new(3.0, 4.0),
                constraint: pdfcer_vector::lines::AxisConstraint::Horizontal,
                offset: 0.0,
                text_along: 0.0,
                extension_gap: [None; 2],
            },
        )
        .unwrap();
        m
    }

    /// The compatibility claim, asserted on BYTES rather than on behaviour.
    ///
    /// A model whose groups and ce dimensions carry no style must serialise to
    /// exactly what it serialised to before the style keys existed. Asserting
    /// "it round-trips" would pass even if every dict gained five default keys
    /// — and that is precisely the failure mode: a sidecar that grows keys on
    /// every save makes each save dirty an object R34 says is untouched.
    #[test]
    fn an_unstyled_model_writes_no_style_keys_at_all() {
        let model = sample_model();
        let Object::Dict(d) = serialize_model(&model) else {
            panic!("the sidecar is a dictionary");
        };
        let groups = d.get(b"Groups").and_then(Object::as_array).unwrap();
        let dims = d.get(b"Dimensions").and_then(Object::as_array).unwrap();
        for entry in groups.iter().chain(dims.iter()) {
            let e = entry.as_dict().unwrap();
            for key in [
                b"TextHeight".as_slice(),
                b"LineWidth",
                b"ArrowLength",
                b"ArrowForm",
                b"Color",
                b"OvUnit",
                b"OvFrac",
                b"OvStandard",
                b"OvDecimalMarker",
                b"Tolerance",
                b"TolPlaces",
            ] {
                assert!(
                    e.get(key).is_none(),
                    "an unstyled entry must not gain the key {}",
                    String::from_utf8_lossy(key)
                );
            }
        }
    }

    #[test]
    fn group_and_dimension_style_round_trip() {
        let mut model = sample_model();
        model.group_mut(DEFAULT_GROUP_ID).unwrap().style = GroupStyle {
            text_height: Some(14.0),
            line_width: Some(1.5),
            arrow_length: None,
            arrow_form: Some(ArrowForm::Slash),
            color: Some(Color::Cmyk(0.0, 1.0, 1.0, 0.0)),
            tolerance: Some(Tolerance::Symmetric { magnitude: 0.25 }),
            tolerance_places: Some(3),
            dash: DimDash::new(&[3.0, 1.5]).map(Into::into),
            line_type_scale: Some(2.0),
            opacity: Some(0.5),
            centre_mark_size: Some(CentreMarkSize::Fixed(4.0)),
            circle: PartStroke::FOLLOW
                .with_dash(DimDash::new(&[6.0, 2.0, 1.0, 2.0]))
                .with_width(Some(0.35)),
            centre: CentreStyle::INHERIT.with_mark(
                PartStroke::FOLLOW
                    .with_width(Some(0.2))
                    .with_line_type(Some(LineTypeRef::Named(LineType::Hidden))),
            ),
        };
        let first = model.dimensions()[0].id;
        model.dimension_mut(first).unwrap().style = StyleOverrides {
            unit: Some(Unit::Inch),
            fraction: Some(FractionMode::Fraction {
                denominator: 16,
                reduce: true,
            }),
            decimal_marker: Some(DecimalMarker::Comma),
            standard: Some(DimStandard::Iso),
            text_height: Some(9.0),
            line_width: None,
            arrow_length: Some(5.0),
            arrow_form: Some(ArrowForm::Dot),
            color: None,
            tolerance: Some(Tolerance::Deviation {
                plus: 0.2,
                minus: -0.1,
            }),
            tolerance_places: None,
            // An explicit solid line under a dashed group must survive as
            // itself, not read back as "inherit the dash".
            dash: Some(DimDash::SOLID.into()),
            line_type_scale: None,
            opacity: None,
            centre_mark_size: Some(CentreMarkSize::TextHeight(0.75)),
            // A solid circle under a dashed group circle, in its own colour.
            circle: PartStroke::FOLLOW
                .with_dash(Some(DimDash::SOLID))
                .with_color(Some(Color::Rgb(0.0, 0.0, 1.0))),
            centre: CentreStyle::INHERIT
                .with_line(PartStroke::FOLLOW.with_dash(Some(DimDash::SOLID))),
        };

        let back = deserialize_model(&serialize_model(&model)).expect("round trip");
        assert_eq!(
            back.group(DEFAULT_GROUP_ID).unwrap().style,
            model.group(DEFAULT_GROUP_ID).unwrap().style
        );
        assert_eq!(
            back.dimension(first).unwrap().style,
            model.dimension(first).unwrap().style
        );
        // The un-set halves must come back as `None` (inherit), not as some
        // materialised default — that distinction IS the feature.
        assert!(
            back.group(DEFAULT_GROUP_ID)
                .unwrap()
                .style
                .arrow_length
                .is_none()
        );
        assert!(back.dimension(first).unwrap().style.line_width.is_none());
        assert!(back.dimension(first).unwrap().style.circle.width.is_none());
        // Styles without an anchor need the version just below anchors.
        assert_eq!(
            sidecar_version(&serialize_model(&model)),
            Some(SIDECAR_VERSION_PRE_ANCHORS)
        );
    }

    /// A file-supplied style value that is absurd or malformed must read as
    /// **inherit**, never as a clamped substitute the operator never chose.
    #[test]
    fn corrupt_style_values_fall_back_to_inheritance() {
        let mut model = sample_model();
        let Object::Dict(mut d) = serialize_model(&model) else {
            panic!("dict");
        };
        let mut groups = d
            .get(b"Groups")
            .and_then(Object::as_array)
            .unwrap()
            .to_vec();
        let Object::Dict(ref mut g0) = groups[0] else {
            panic!("dict");
        };
        g0.insert(Name::from(b"TextHeight"), Object::Real(-4.0));
        g0.insert(Name::from(b"LineWidth"), Object::Real(1.0e12));
        g0.insert(
            Name::from(b"ArrowForm"),
            Object::Name(Name::from(b"lightning-bolt")),
        );
        g0.insert(
            Name::from(b"Color"),
            Object::Array(vec![
                Object::Real(2.0),
                Object::Real(0.0),
                Object::Real(0.0),
            ]),
        );
        d.insert(Name::from(b"Groups"), Object::Array(groups));

        let back = deserialize_model(&Object::Dict(d)).expect("still a valid sidecar");
        let style = back.group(DEFAULT_GROUP_ID).unwrap().style;
        assert!(style.text_height.is_none(), "a negative height inherits");
        assert!(style.line_width.is_none(), "an absurd width inherits");
        assert!(style.arrow_form.is_none(), "an unknown form inherits");
        assert!(style.color.is_none(), "an out-of-range colour inherits");
        // And the group is otherwise intact — one bad key must not cost the
        // scale the operator calibrated.
        model.set_group_visible(DEFAULT_GROUP_ID, true);
        assert_eq!(
            back.group(DEFAULT_GROUP_ID).unwrap().scale,
            model.group(DEFAULT_GROUP_ID).unwrap().scale
        );
    }

    /// An `/OvFrac /decimal` with no `/OvPlaces` is malformed. It must inherit
    /// rather than invent a precision — the group's reader defaults to 2
    /// places because a group MUST have a format; an override must not.
    #[test]
    fn a_malformed_precision_override_inherits_rather_than_inventing_one() {
        let mut d = Dict::new();
        d.insert(Name::from(b"OvFrac"), Object::Name(Name::from(b"decimal")));
        assert!(read_override_fraction(&d).is_none());
        d.insert(Name::from(b"OvPlaces"), Object::Integer(3));
        assert_eq!(
            read_override_fraction(&d),
            Some(FractionMode::Decimal { places: 3 })
        );
        // Absurd precision is corruption, not a preference.
        d.insert(Name::from(b"OvPlaces"), Object::Integer(9999));
        assert!(read_override_fraction(&d).is_none());
    }

    /// X170 (a)(b): absent `/Places` or `/Denom` takes the default; present
    /// but not an integer, or out of bounds, makes the group unreadable.
    #[test]
    fn a_wrong_typed_or_unbounded_precision_makes_the_group_unreadable() {
        let group = DimensionModel::new()
            .group(DEFAULT_GROUP_ID)
            .cloned()
            .expect("default group");
        let Object::Dict(base) = serialize_group(&group) else {
            panic!("a group record is a dict");
        };
        let with = |frac: &[u8], key: &[u8], v: Option<Object>| {
            let mut d = base.clone();
            d.insert(Name::from(b"Frac"), Object::Name(Name::from(frac)));
            d.remove(b"Places");
            d.remove(b"Denom");
            if let Some(v) = v {
                d.insert(Name::from(key), v);
            }
            deserialize_group(&Object::Dict(d)).map(|g| g.format.fraction)
        };
        assert_eq!(
            with(b"decimal", b"Places", None),
            Some(FractionMode::Decimal { places: 2 })
        );
        assert!(matches!(
            with(b"fraction", b"Denom", None),
            Some(FractionMode::Fraction {
                denominator: 16,
                ..
            })
        ));
        let name = Object::Name(Name::from(b"three"));
        assert_eq!(with(b"decimal", b"Places", Some(name)), None);
        let text = Object::String(b"8".to_vec());
        assert_eq!(with(b"fraction", b"Denom", Some(text)), None);
        for bad in [13, 4_000_000_000, -1] {
            assert_eq!(
                with(b"decimal", b"Places", Some(Object::Integer(bad))),
                None,
                "{bad}"
            );
        }
        for bad in [0, 4097, -16] {
            assert_eq!(
                with(b"fraction", b"Denom", Some(Object::Integer(bad))),
                None,
                "{bad}"
            );
        }
        assert_eq!(
            with(b"decimal", b"Places", Some(Object::Integer(12))),
            Some(FractionMode::Decimal { places: 12 })
        );
    }
}
