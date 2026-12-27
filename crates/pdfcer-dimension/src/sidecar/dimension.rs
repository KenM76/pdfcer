//! Per-dimension records: the kind, its centre-mark keys and every placement field.

use super::*;

/// One dimension record as its sidecar dictionary.
pub(super) fn serialize_dimension(dim: &DimensionRecord) -> Object {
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
    crate::anchor::put_anchor_keys(&mut d, &dim.anchors);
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

/// Read one dimension record back; `None` when the entry is malformed.
pub(super) fn deserialize_dimension(obj: &Object) -> Option<DimensionRecord> {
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
        anchors: crate::anchor::read_anchor_keys(d),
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
pub(super) fn put_centre_kind(d: &mut Dict, kind: &DimensionKind) {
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
pub(super) fn read_centre_kind(token: &[u8], d: &Dict) -> Option<DimensionKind> {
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
pub(super) fn put_mark_keys(d: &mut Dict, mark: CentreMarkSpec) {
    if mark.extension_lines {
        d.insert(Name::from(b"MarkExt"), Object::Boolean(true));
    }
    if mark.angle != 0.0 {
        d.insert(Name::from(b"MarkAngle"), Object::Real(mark.angle));
    }
}

/// The centre-mark spec stored on a centre-kind entry.
pub(super) fn read_mark_keys(d: &Dict) -> CentreMarkSpec {
    CentreMarkSpec {
        extension_lines: bool_of(d.get(b"MarkExt")).unwrap_or(false),
        angle: placement_of(d.get(b"MarkAngle")),
    }
}

// ---- style (de)serialization (Pass 69.0) ------------------------------------
