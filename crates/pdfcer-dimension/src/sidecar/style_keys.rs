//! Group and per-dimension style keys, part strokes, dashes and tolerances.

use super::*;

/// The five APPEARANCE properties, as `Option`s - the shape both tiers of the
/// cascade store, and therefore the shape both read and write.
///
/// A private carrier type rather than ten positional arguments: the group tier
/// ([`GroupStyle`]) and the ce-dimension tier ([`StyleOverrides`]) have
/// different field sets overall but identical appearance halves, and the whole
/// point of a shared writer is that the two can never encode the same property
/// differently.
pub(super) struct StyleKeys {
    pub(super) text_height: Option<f64>,
    pub(super) line_width: Option<f64>,
    pub(super) arrow_length: Option<f64>,
    pub(super) arrow_form: Option<ArrowForm>,
    pub(super) color: Option<Color>,
    pub(super) tolerance: Option<Tolerance>,
    pub(super) tolerance_places: Option<u32>,
    pub(super) dash: Option<LineTypeRef>,
    pub(super) line_type_scale: Option<f64>,
    pub(super) opacity: Option<f64>,
    pub(super) centre_mark_size: Option<CentreMarkSize>,
    pub(super) circle: PartStroke,
    pub(super) centre: CentreStyle,
}

/// Write the appearance keys that are actually set. Absent = inherit.
/// A circle stroke goes in its own `/Circle` dict under the same key names as
/// the ce dimension's lines, written only when some field is set.
pub(super) fn put_style_keys(d: &mut Dict, k: StyleKeys) {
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
        crate::sidecar_centre::put_mark_size(d, b"MarkSize", size);
    }
    if !k.circle.is_follow() {
        d.insert(Name::from(b"Circle"), put_part_stroke(k.circle));
    }
    crate::sidecar_centre::put_centre(d, k.centre);
}

/// A part stroke as a dict of its set fields: `/Dash`, `/LineWidth`,
/// `/Color`, encoded as on the ce dimension itself.
pub(crate) fn put_part_stroke(p: PartStroke) -> Object {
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
pub(crate) fn read_part_stroke(d: &Dict, key: &[u8]) -> PartStroke {
    let Some(p) = d.get(key).and_then(Object::as_dict) else {
        return PartStroke::FOLLOW;
    };
    PartStroke::FOLLOW
        .with_line_type(dash_of(p.get(b"Dash")))
        .with_width(positive_of(p.get(b"LineWidth")))
        .with_color(color_of(p.get(b"Color")))
}

/// A named line type as its token, custom runs as an array of points.
pub(super) fn dash_value(dash: LineTypeRef) -> Object {
    match dash {
        LineTypeRef::Named(t) => Object::Name(Name::from(t.token().as_bytes())),
        LineTypeRef::Custom(d) => {
            Object::Array(d.pattern().iter().copied().map(Object::Real).collect())
        }
    }
}

/// `/Dash` back: an array is custom runs, a name a line type; an unknown
/// name (a later build's type) reads as unset.
pub(super) fn dash_of(o: Option<&Object>) -> Option<LineTypeRef> {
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
pub(super) fn read_style_keys(d: &Dict) -> StyleKeys {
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
            .filter(|v| crate::line_type::line_type_scale_in_range(*v)),
        opacity: d
            .get(b"Opacity")
            .and_then(Object::as_number)
            .filter(|v| crate::dash::opacity_in_range(*v)),
        centre_mark_size: crate::sidecar_centre::read_mark_size(d, b"MarkSize"),
        circle: read_part_stroke(d, b"Circle"),
        centre: crate::sidecar_centre::read_centre(d),
    }
}

/// Read a tolerance back, or `None` for absent/malformed/invalid.
///
/// Runs the value through [`Tolerance::validate`] rather than trusting it,
/// which is the difference between a file describing a tolerance and a file
/// describing a tolerance that could be drawn. An inverted limit pair out of a
/// corrupted file would otherwise print a drawing stating the maximum is below
/// the minimum — a manufacturing defect delivered by a parser.
pub(super) fn read_tolerance(d: &Dict) -> Option<Tolerance> {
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
pub(super) fn put_override_keys(d: &mut Dict, o: &StyleOverrides) {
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
pub(super) fn read_override_fraction(d: &Dict) -> Option<FractionMode> {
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
