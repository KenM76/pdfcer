//! # Dimension groups + the authoritative model (decision 011 §2.4)
//!
//! The named-group model that carries per-group **scale + units + number
//! format + OCG layer + membership** — pdfcer's *authoritative* dimensioning
//! state (the `/PieceInfo` sidecar; the portable `/Measure` dict is a
//! projection of it, decision 011 §2.4). It is pure data over the value model
//! ([`super::units`]) and the fit ([`super::fit`]); the storage layer
//! ([`super::sidecar`], [`super::measure_dict`]) serialises it and
//! `pdfcer_core::edit` wires the resulting objects into a document.
//!
//! ## Non-geometric grouping — a genuine exceed-Acrobat (ui-spec §0.2)
//!
//! A [`Group`] is a *named* entity any dimension can join **regardless of its
//! page position**. Acrobat's own `/Viewport` scoping is a hard geometric
//! partition of the page; pdfcer's authoritative group model is not, and this
//! is why the portable `/Measure` mirror can only ever be a best-effort
//! projection for overlapping different-scale groups on one page (decision
//! 011 §2.4 "native_scale") — the sidecar is the authority.
//!
//! ## A default group always exists (ui-spec §5.3)
//!
//! [`DimensionModel::new`] seeds exactly one group, [`DEFAULT_GROUP_ID`],
//! named "Default", scale never-set — so a dimension always has a home and the
//! group panel is never empty. The default group is un-hideable (hiding the
//! only fallback group is a foot-gun with no benefit — ui-spec §5.3).
#![allow(clippy::arithmetic_side_effects)] // pre-lint debt moved from core (decision 230)

use pdfcer_geom::geometry::Point;
use pdfcer_geom::lines::{AxisConstraint, measured_length, polygon_area, polyline_length};
use pdfcer_model::object::ObjId;

use super::area::format_area_measurement;
use super::fit::FitCircle;
use super::units::{
    MeasurementDisplay, NumberFormat, ScaleState, Unit, format_angle_degrees, format_measurement,
};

/// A stable dimension-group identifier (index-independent, so the sidecar can
/// reference a group across a save/reload without depending on Vec order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupId(pub u32);

/// A stable per-dimension identifier within the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DimensionId(pub u32);

/// The always-present default/active group (ui-spec §5.3).
pub const DEFAULT_GROUP_ID: GroupId = GroupId(0);

/// A named dimension group: scale + units + number format + its optional-
/// content layer + default visibility (decision 011 §2.4).
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// Stable identifier.
    pub id: GroupId,
    /// Operator-facing name (e.g. "Floor Plan").
    pub name: String,
    /// The tri-state scale (never-set / explicit-1:1 / calibrated) — ui-spec
    /// §4.3, so a legit 1:1 is distinct from uncalibrated.
    pub scale: ScaleState,
    /// The number format (carries the group's display [`Unit`]).
    pub format: NumberFormat,
    /// The group's Optional Content Group object, once authored into a
    /// document (`None` before the first dimension is saved).
    pub ocg: Option<ObjId>,
    /// The layer's **default visibility** (the `/D` config state): `true` ⇒
    /// the OCG is ON by default; `false` ⇒ registered in `/D /OFF` (hidden).
    pub visible: bool,
    /// The drafting standard this group's ce dimensions are DRAWN to
    /// (Pass 27.2): terminator form, whether the dimension line is broken for
    /// the text, text orientation, and whether the extension-line gap and
    /// overshoot are absolute or line-width-relative.
    ///
    /// # Why per group
    ///
    /// The group already owns every other display-governing property — scale,
    /// unit, number format, layer — and the standard is the same class of
    /// thing. Per ce dimension would be a foot-gun with no use case (nobody
    /// wants dimension #3 ISO and #4 ANSI); per document would mean inventing
    /// a document tier, and merge semantics for it, for one field. The unit
    /// interaction settles it: the standards' decimal conventions are
    /// unit-dependent, and the unit is per group.
    ///
    /// Changing it regenerates every member, exactly like a scale change — a
    /// group exists so its members agree.
    pub standard: DimStandard,
    /// **The group's appearance defaults** (`Pass 69.0`) — the middle tier of
    /// the style cascade ([`super::style`]).
    ///
    /// Every field is an `Option`: `None` means the group has not spoken and
    /// the factory default applies. A member that overrides nothing follows
    /// this; a member that overrides ONE property still follows this for the
    /// rest, which is the whole point of per-property inheritance.
    ///
    /// The unit, number format, decimal marker, drafting standard and scale
    /// are NOT duplicated here — they are the concrete fields above, and this
    /// group's tier for them. Two homes for one property is how they drift.
    pub style: super::style::GroupStyle,
}

/// The drafting standard governing how ce dimensions are DRAWN (Pass 27.2).
///
/// Does not govern the numeric string, with one researched exception: ISO
/// 129-1:2018 cl. 4.1.1 mandates a comma decimal marker, which lives on
/// [`NumberFormat`] and is SET from this as a disclosed side effect rather
/// than implied by it.
///
/// **pdfcer draws "ISO-style", never "ISO 129-1 conformant".** ISO 129-1's
/// normative Annex A (symbol proportions against lettering height, ISO 3098
/// class B) is paywalled and was not obtained, so conformance cannot honestly
/// be claimed — only the practice that was verifiable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DimStandard {
    /// ANSI/ASME practice — the factory default (operator, 2026-08-04: "My
    /// default is ANSI, but ISO should be an option too").
    ///
    /// Line/arrowhead and lettering conventions are **ASME Y14.2**, not
    /// Y14.5: Y14.5 is the GD&T/tolerancing standard and is routinely
    /// miscited for this. No clause number is given here because the document
    /// is paywalled and was not obtained.
    #[default]
    Ansi,
    /// ISO 129-1 practice.
    Iso,
}

impl Group {
    /// A fresh group with `unit`'s default number format, never-set scale, and
    /// default (visible) layer state.
    #[must_use]
    pub fn new(id: GroupId, name: impl Into<String>, unit: Unit) -> Self {
        Self {
            id,
            name: name.into(),
            scale: ScaleState::NeverSet,
            format: unit.default_format(),
            ocg: None,
            visible: true,
            standard: DimStandard::default(),
            style: super::style::GroupStyle::default(),
        }
    }

    /// The group's display unit (from its [`NumberFormat`]).
    #[must_use]
    pub const fn unit(&self) -> Unit {
        self.format.unit
    }
}

pub use pdfcer_session::kind::DimensionEnd;

mod kind;
mod measure;
mod model;
mod placement;
mod transform;
pub use kind::DimensionKind;
pub use model::{DimensionModel, DimensionRecord};
pub use transform::transform_kind;
pub(crate) use transform::{angular_arc, point_on_ray};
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
    use crate::units::ScaleState;

    fn angle(text_along: f64) -> DimensionKind {
        // Arms along +x and +y: a 90 degree wedge whose arc midpoint is 45.
        DimensionKind::Angular {
            apex: Point::new(100.0, 100.0),
            dir_a: Point::new(1.0, 0.0),
            dir_b: Point::new(0.0, 1.0),
            radius: 50.0,
            text_along,
        }
    }

    #[test]
    fn an_angular_label_sits_on_the_arc_at_text_along() {
        let mid = angle(0.0).label_anchor().unwrap();
        let (s, c) = 45f64.to_radians().sin_cos();
        assert!((mid.x - (100.0 + 50.0 * c)).abs() < 1e-9);
        assert!((mid.y - (100.0 + 50.0 * s)).abs() < 1e-9);
        // +30 is anticlockwise: towards the +y arm.
        let slid = angle(30.0).label_anchor().unwrap();
        let (s, c) = 75f64.to_radians().sin_cos();
        assert!((slid.x - (100.0 + 50.0 * c)).abs() < 1e-9);
        assert!((slid.y - (100.0 + 50.0 * s)).abs() < 1e-9);
    }

    #[test]
    fn an_angular_placement_is_the_inverse_of_its_anchor() {
        for along in [-40.0, 0.0, 20.0, 170.0] {
            let p = angle(along).label_anchor().unwrap();
            let (r, t) = angle(0.0).placement_from_point(p).unwrap();
            assert!((r - 50.0).abs() < 1e-9, "{r}");
            assert!((t - along).abs() < 1e-9, "{along} -> {t}");
        }
        // On the apex the bearing is undefined: text_along is kept.
        let (r, t) = angle(12.0)
            .placement_from_point(Point::new(100.0, 100.0))
            .unwrap();
        assert!(r == 0.0 && t == 12.0);
    }

    fn linear(a: (f64, f64), b: (f64, f64), c: AxisConstraint) -> DimensionKind {
        DimensionKind::Linear {
            a: Point::new(a.0, a.1),
            b: Point::new(b.0, b.1),
            constraint: c,
            offset: 0.0,
            text_along: 0.0,
            extension_gap: [None; 2],
        }
    }

    #[test]
    fn a_fresh_model_has_exactly_the_default_group() {
        let m = DimensionModel::new();
        assert_eq!(m.groups().len(), 1);
        assert_eq!(m.groups()[0].id, DEFAULT_GROUP_ID);
        assert_eq!(m.groups()[0].name, "Default");
        assert!(m.groups()[0].scale.is_never_set());
    }

    #[test]
    fn measured_points_linear_and_circular() {
        let horiz = linear((10.0, 20.0), (50.0, 80.0), AxisConstraint::Horizontal);
        assert_eq!(horiz.measured_points(), 40.0);
        let aligned = linear((0.0, 0.0), (3.0, 4.0), AxisConstraint::Aligned);
        assert_eq!(aligned.measured_points(), 5.0);
        let circ = DimensionKind::Circular {
            fit: FitCircle {
                center: Point::new(0.0, 0.0),
                radius: 10.0,
                residual: 0.0,
            },
            show_diameter: false,
            show_circle: true,
            leader_angle: 0.0,
            text_distance: None,
            centre_mark: None,
        };
        assert_eq!(circ.measured_points(), 10.0);
        let dia = DimensionKind::Circular {
            fit: FitCircle {
                center: Point::new(0.0, 0.0),
                radius: 10.0,
                residual: 0.0,
            },
            show_diameter: true,
            show_circle: true,
            leader_angle: 0.0,
            text_distance: None,
            centre_mark: None,
        };
        assert_eq!(dia.measured_points(), 20.0);
        assert_eq!(dia.caption_prefix(), "Ø ");
    }

    #[test]
    fn scale_change_re_propagates_to_every_member() {
        // The decision-011 headline: change the group scale → all members
        // update. Two dimensions in one group; change the scale once; both
        // displayed values change.
        let mut m = DimensionModel::new();
        let g = m.add_group("Floor Plan", Unit::Meter).unwrap();
        let d1 = m
            .add_dimension(
                g,
                linear((0.0, 0.0), (100.0, 0.0), AxisConstraint::Horizontal),
            )
            .unwrap();
        let d2 = m
            .add_dimension(
                g,
                linear((0.0, 0.0), (200.0, 0.0), AxisConstraint::Horizontal),
            )
            .unwrap();

        // Never-set → raw page units.
        assert!(m.display(d1).unwrap().raw_page_units);

        // Calibrate: 1 pt = 0.01 m.
        m.set_group_scale(
            g,
            ScaleState::Calibrated { scale: 0.01 },
            NumberFormat::decimal(Unit::Meter, 2),
        );
        assert_eq!(m.display(d1).unwrap().text, "1.00 m");
        assert_eq!(m.display(d2).unwrap().text, "2.00 m");

        // Re-scale once → BOTH members update.
        m.set_group_scale(
            g,
            ScaleState::Calibrated { scale: 0.05 },
            NumberFormat::decimal(Unit::Meter, 2),
        );
        assert_eq!(m.display(d1).unwrap().text, "5.00 m");
        assert_eq!(m.display(d2).unwrap().text, "10.00 m");
    }

    #[test]
    fn deleting_a_group_reassigns_members_never_orphans() {
        let mut m = DimensionModel::new();
        let g = m.add_group("Temp", Unit::Millimeter).unwrap();
        let d = m
            .add_dimension(g, linear((0.0, 0.0), (10.0, 0.0), AxisConstraint::Aligned))
            .unwrap();
        assert_eq!(m.member_count(g), 1);
        let moved = m.delete_group(g);
        assert_eq!(moved, 1);
        assert!(m.group(g).is_none());
        // The dimension survived, now in the default group.
        assert_eq!(m.dimension(d).unwrap().group, DEFAULT_GROUP_ID);
        assert_eq!(m.member_count(DEFAULT_GROUP_ID), 1);
    }

    #[test]
    fn default_group_is_un_hideable_and_undeletable() {
        let mut m = DimensionModel::new();
        assert!(m.set_group_visible(DEFAULT_GROUP_ID, false));
        assert!(m.group(DEFAULT_GROUP_ID).unwrap().visible);
        assert_eq!(m.delete_group(DEFAULT_GROUP_ID), 0);
        assert!(m.group(DEFAULT_GROUP_ID).is_some());
    }

    #[test]
    fn adding_to_an_unknown_group_falls_back_to_default() {
        let mut m = DimensionModel::new();
        let d = m
            .add_dimension(
                GroupId(999),
                linear((0.0, 0.0), (1.0, 0.0), AxisConstraint::Aligned),
            )
            .unwrap();
        assert_eq!(m.dimension(d).unwrap().group, DEFAULT_GROUP_ID);
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod angular_tests {
    use super::*;
    use crate::units::ScaleState;

    fn wedge(degrees: f64) -> DimensionKind {
        let r = degrees.to_radians();
        DimensionKind::Angular {
            apex: Point::new(100.0, 100.0),
            dir_a: Point::new(1.0, 0.0),
            dir_b: Point::new(r.cos(), r.sin()),
            radius: 40.0,
            text_along: 0.0,
        }
    }

    #[test]
    fn the_measured_value_is_the_angle_between_the_arms() {
        for expected in [15.0, 30.0, 45.0, 90.0, 135.0] {
            let got = wedge(expected).measured_points();
            assert!(
                (got - expected).abs() < 1e-9,
                "expected {expected} degrees, got {got}"
            );
        }
    }

    /// An angle must NOT be multiplied by the group's scale.
    ///
    /// This is the one place the ce-dimension value model genuinely differs
    /// from every other kind, and getting it wrong is not a visible crash: a
    /// 30-degree angle in a 1:50 group would render as 1500 with no unit and
    /// no disclosure that anything was odd. It would simply be a wrong number
    /// that looked like a measurement.
    #[test]
    fn an_angle_is_not_scaled_by_the_group() {
        let mut model = DimensionModel::new();
        let g = model.add_group("Plan", Unit::Millimeter).unwrap();
        model.set_group_scale(
            g,
            ScaleState::Calibrated { scale: 50.0 },
            Unit::Millimeter.default_format(),
        );
        let id = model.add_dimension(g, wedge(30.0)).unwrap();

        let shown = model.display(id).expect("a display value");
        assert!(
            shown.text.starts_with("30"),
            "a 30-degree angle in a 1:50 group must still read 30, got {:?}",
            shown.text
        );
        assert!(
            shown.text.contains('\u{b0}'),
            "and must carry a degree sign, got {:?}",
            shown.text
        );
        assert!(
            !shown.text.contains("mm"),
            "an angle is not in millimetres, got {:?}",
            shown.text
        );
    }

    /// The same wedge under a NEVER-SET scale still reads as an angle.
    ///
    /// The raw-page-units disclosure exists because an unscaled LENGTH is
    /// meaningless to an operator. An angle is meaningful without a scale, so
    /// claiming raw page units would be a false warning.
    #[test]
    fn an_angle_needs_no_scale_disclosure() {
        let mut model = DimensionModel::new();
        let id = model.add_dimension(DEFAULT_GROUP_ID, wedge(45.0)).unwrap();
        let shown = model.display(id).expect("a display value");
        assert!(
            !shown.raw_page_units,
            "an angle is not raw page units; it is the same 45 degrees at any scale"
        );
        assert!(shown.text.starts_with("45"), "got {:?}", shown.text);
    }

    /// Moving an angular ce dimension moves its apex and nothing else.
    ///
    /// The arm directions are UNIT VECTORS. Translating them would rotate the
    /// dimension — silently changing the angle it measures, which is the one
    /// thing a move must never do.
    #[test]
    fn moving_an_angle_does_not_change_it() {
        let before = wedge(37.5);
        let after = before.clone().translated(250.0, -80.0);
        assert!(
            (after.measured_points() - before.measured_points()).abs() < 1e-12,
            "a translation must preserve the measured angle"
        );
        match after {
            DimensionKind::Angular { apex, .. } => {
                assert!((apex.x - 350.0).abs() < 1e-9 && (apex.y - 20.0).abs() < 1e-9);
            }
            other => panic!("expected Angular, got {other:?}"),
        }
    }
}
