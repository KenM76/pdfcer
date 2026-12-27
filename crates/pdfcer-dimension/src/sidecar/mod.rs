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
use pdfcer_geom::lines::AxisConstraint;
use pdfcer_model::object::{Dict, Name, Object};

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

mod dimension;
mod style_keys;
mod values;
use dimension::*;
use style_keys::*;
pub(crate) use style_keys::{put_part_stroke, read_part_stroke};
pub(crate) use values::positive_of;
use values::*;
pub use values::{MAX_PAGE_VALUE, usable_page_value};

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
            constraint: pdfcer_geom::lines::AxisConstraint::Aligned,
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
                constraint: pdfcer_geom::lines::AxisConstraint::Horizontal,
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
