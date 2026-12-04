//! A never-set group's ce dimensions measured with their own `/Measure`.
//!
//! A writer sharing the sidecar layout (`/PieceInfo /PCft_Measure`) leaves a
//! group at `/Scale /never` and gives each annotation its own rectilinear
//! `/Measure` (ISO 32000-2 §12.9, Tables 266/267). pdfcer's scale lives on the
//! group only (`style.rs`, divergence 3), so the annotations' scales are
//! adopted as group scales: one shared by every member calibrates the group in
//! place; several split the group into one calibrated group per scale, named
//! after it. A member without a readable `/Measure` stays in the never-set
//! group and shows raw points.

use pdfcer_fonts::textstring::decode_text_string;
use pdfcer_model::object::{Dict, ObjId, Object};

use super::DimensionModel;
use super::units::{NumberFormat, ScaleState, Unit};

/// A rectilinear scale read from a `/Measure`: the unit of its first `/X`
/// element and that element's `/C` (units per point).
#[derive(Debug, Clone, Copy, PartialEq)]
struct OwnScale {
    unit: Unit,
    per_point: f64,
}

/// The scale `annot`'s `/Measure` states, or `None` when it is missing, not
/// rectilinear, names a unit pdfcer has no [`Unit`] for, or has a `/C` that is
/// not a positive finite number. `resolve` reads an indirect dictionary.
fn own_scale(annot: &Dict, resolve: &impl Fn(ObjId) -> Option<Dict>) -> Option<OwnScale> {
    let dict = |o: &Object| match o {
        Object::Dict(d) => Some(d.clone()),
        Object::Reference(id) => resolve(*id),
        _ => None,
    };
    let measure = dict(annot.get(b"Measure")?)?;
    if let Some(sub) = measure.get(b"Subtype") {
        (sub.as_name()?.as_bytes() == b"RL").then_some(())?;
    }
    let x = match measure.get(b"X")? {
        Object::Reference(id) => Object::Dict(resolve(*id)?),
        o => o.clone(),
    };
    let elements = x.as_array()?;
    let first = dict(elements.first()?)?;
    let per_point = first.get(b"C")?.as_number()?;
    if !per_point.is_finite() || per_point <= 0.0 {
        return None;
    }
    let label = |d: &Dict| match d.get(b"U") {
        Some(Object::String(s)) => Some(decode_text_string(s).text),
        _ => None,
    };
    let unit = match label(&first)?.trim() {
        "mm" => Unit::Millimeter,
        "cm" => Unit::Centimeter,
        "m" => Unit::Meter,
        "km" => Unit::Kilometer,
        "in" => Unit::Inch,
        "ft" => {
            let inches = elements.get(1).and_then(dict).and_then(|d| label(&d));
            if inches.as_deref().map(str::trim) == Some("in") {
                Unit::FeetInches
            } else {
                Unit::DecimalFeet
            }
        }
        "yd" => Unit::Yard,
        "mi" => Unit::Mile,
        _ => return None,
    };
    Some(OwnScale { unit, per_point })
}

/// The format a group calibrated to `scale` shows: `current` when it is
/// already in that unit, else the unit's default.
fn format_for(scale: OwnScale, current: NumberFormat) -> NumberFormat {
    if current.unit == scale.unit {
        current
    } else {
        scale.unit.default_format()
    }
}

/// Give every never-set group in `model` the scales of its members'
/// annotations, as the module doc describes. `annot` resolves an object id to
/// a dictionary (the annotation, or an indirect `/Measure` or `/X`).
pub(crate) fn adopt_own_measures(
    model: &mut DimensionModel,
    annot: impl Fn(ObjId) -> Option<Dict>,
) {
    let never: Vec<_> = model
        .groups()
        .iter()
        .filter(|g| g.scale.is_never_set())
        .map(|g| g.id)
        .collect();
    for group in never {
        let members: Vec<_> = model
            .dimensions()
            .iter()
            .filter(|r| r.group == group)
            .map(|r| {
                let scale = r.annot.and_then(&annot).and_then(|a| own_scale(&a, &annot));
                (r.id, scale)
            })
            .collect();
        let mut scales: Vec<OwnScale> = Vec::new();
        for s in members.iter().filter_map(|(_, s)| *s) {
            if !scales.contains(&s) {
                scales.push(s);
            }
        }
        let Some(&only) = scales.first() else {
            continue;
        };
        if scales.len() == 1 && members.iter().all(|(_, s)| s.is_some()) {
            if let Some(g) = model.group_mut(group) {
                g.format = format_for(only, g.format);
                g.scale = ScaleState::Calibrated {
                    scale: only.per_point,
                };
            }
            continue;
        }
        let Some(source) = model.group(group).cloned() else {
            continue;
        };
        for scale in scales {
            let name = format!(
                "{} (1 pt = {} {})",
                source.name,
                scale.per_point,
                scale.unit.abbrev()
            );
            // Exhausted ids: the members stay in their never-set group.
            let Ok(id) = model.add_group(name.clone(), scale.unit) else {
                break;
            };
            if let Some(g) = model.group_mut(id) {
                *g = super::Group {
                    id,
                    name,
                    scale: ScaleState::Calibrated {
                        scale: scale.per_point,
                    },
                    format: format_for(scale, source.format),
                    ocg: None,
                    ..source.clone()
                };
            }
            for (member, _) in members.iter().filter(|(_, s)| *s == Some(scale)) {
                if let Some(r) = model.dimension_mut(*member) {
                    r.group = id;
                }
            }
        }
    }
}
