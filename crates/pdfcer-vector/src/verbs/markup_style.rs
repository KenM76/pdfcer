//! Restyling a markup or text-bearing annotation in place (ISO 32000-1
//! §12.5.2, §12.5.6): the property refusals, the regenerated appearance and
//! the key-set rule that keeps every key the verb did not set.
//!
//! What the body cannot own is passed in: the session's quad-point corner
//! order is a parameter, and a ce dimension is recognised by
//! [`is_ce_dimension`] over the session core.

use pdfcer_annot::annot::Annotation;
use pdfcer_annot::markup_note::MarkupStyleSupport;
use pdfcer_annot::options::QuadPointOrder;
use pdfcer_annot::verbs::{AnnotEditError, check_certification_for_annotation, locate_annotation};
use pdfcer_fonts::vartext::VarTextError;
use pdfcer_forms::annot_author::restyle::{
    MarkupStyle, StyleEdit, TextAnnotStyle, apply_markup_style, apply_text_annot_style,
};
use pdfcer_forms::annot_author::{self, SpecReadError};
use pdfcer_forms::verbs::markup_ap::{self, apply_stamp_parameters};
use pdfcer_forms::verbs::markup_rebake_keys::{AddedKey, Rewrites, keep_markup_source_keys};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::{SessionCore, encryption_forbids};

use super::markup_regen::{commit_regenerated_markup, regenerate_markup_appearance};
use crate::annot_outcome::{DroppedProperty, MarkupStyleChange};
use crate::annot_review::TextAnnotStyleChange;

/// A refusal from a restyle verb; core maps each variant onto the
/// `EditError` variant of the same name.
#[derive(Debug, Clone)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum MarkupStyleError {
    Annot(AnnotEditError),
    MarkupSpec(SpecReadError),
    VariableText(VarTextError),
    StylePropertyNotApplicable {
        id: ObjId,
        subtype: String,
        property: &'static str,
    },
    StampLabelEmpty {
        id: ObjId,
    },
    FreeTextIsRichText {
        id: ObjId,
    },
    FreeTextAppearanceForeign {
        id: ObjId,
    },
    MarkupOpacityOutOfRange {
        value: f64,
    },
    BorderEffectIntensityOutOfRange {
        given: f64,
    },
    AnnotationIsCeDimension {
        id: ObjId,
    },
    AnnotationLocked {
        id: ObjId,
        subtype: String,
    },
    NotADictionary {
        id: ObjId,
        key: &'static str,
    },
}

impl From<AnnotEditError> for MarkupStyleError {
    fn from(e: AnnotEditError) -> Self {
        Self::Annot(e)
    }
}

impl From<SpecReadError> for MarkupStyleError {
    fn from(e: SpecReadError) -> Self {
        Self::MarkupSpec(e)
    }
}

impl From<VarTextError> for MarkupStyleError {
    fn from(e: VarTextError) -> Self {
        Self::VariableText(e)
    }
}

/// Write `/CA` (or remove it) from a style edit. A reader does not apply it
/// over the stored appearance (ISO 32000-1 Table 170), so the commit draws
/// the regenerated appearance at this value.
fn write_opacity(updated: &mut Dict, opacity: Option<&StyleEdit<f64>>, clamp: bool) {
    match opacity {
        Some(StyleEdit::Set(alpha)) => {
            let alpha = if clamp { alpha.clamp(0.0, 1.0) } else { *alpha };
            updated.insert(Name::from(b"CA"), Object::Real(alpha));
        }
        Some(StyleEdit::Clear) => {
            updated.remove(b"CA");
        }
        None => {}
    }
}

/// The guards every restyle shares, in the order `add_markup` applies its
/// equivalents: the ones about the DOCUMENT before the ones about this
/// annotation, so an operator working on an encrypted file is told about
/// the encryption rather than about a subtype.
fn restyle_target<H: SessionHost + ?Sized>(
    host: &H,
    annot_id: ObjId,
) -> Result<(Annotation, Dict), MarkupStyleError> {
    if encryption_forbids(&host.core().base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted.into());
    }
    // §12.8.2.2 Table 254 `P = 3`: "annotation creation, deletion, and
    // **modification**". Modification is named there explicitly, so
    // this takes the annotation-aware gate, not the strict one.
    check_certification_for_annotation(host.core())?;

    let (target, _all) = locate_annotation(host.core(), annot_id)?;
    // §12.5.3 Table 165 bit 8 — the same clause `delete_annotation`
    // honours: a Locked annotation's properties may not be changed by the
    // user interface.
    if target.flags.locked() {
        return Err(MarkupStyleError::AnnotationLocked {
            id: annot_id,
            subtype: target.subtype_label(),
        });
    }
    let Some(Object::Dict(current)) = host.core().value(annot_id) else {
        return Err(MarkupStyleError::NotADictionary {
            id: annot_id,
            key: "Subtype",
        });
    };
    Ok((target, current.clone()))
}

/// What a text-bearing annotation's restyle read back from the file.
struct TextSpecRead {
    original: annot_author::TextAnnotSpec,
    is_free_text: bool,
    rich_text: bool,
    foreign_appearance: bool,
    stamp_appearance_was_foreign: bool,
    multiline: Option<bool>,
}

fn read_text_spec(
    core: &SessionCore,
    annot_id: ObjId,
    target: &Annotation,
    current: &Dict,
    style: &TextAnnotStyle,
) -> Result<TextSpecRead, MarkupStyleError> {
    let mut original = annot_author::text_spec_from_dict(core, current)?;

    // A stamp's face words come from its appearance, not `/Contents`
    // (the spec reads `label: None`, which rebuilds the name's default
    // label). `None` here is artwork pdfcer cannot describe, reported as
    // foreign because the re-bake replaces it.
    let stamp_recovered = if target.subtype == b"Stamp" {
        markup_ap::recover_stamp_parameters(core, current)
    } else {
        None
    };
    if let Some((label, size)) = &stamp_recovered {
        apply_stamp_parameters(&mut original, label, *size);
    }
    let stamp_appearance_was_foreign =
        target.subtype == b"Stamp" && stamp_recovered.is_none() && current.contains_key(b"AP");

    // `multiline` has no key (§12.5.6.6), so it is measured against the
    // appearance on disk; `None` means neither layout reproduces it (a
    // foreign appearance), reported rather than treated as `false`.
    let measured = markup_ap::measure_free_text_multiline(core, current, &original);
    let is_free_text = matches!(original, annot_author::TextAnnotSpec::FreeText { .. });
    let foreign_appearance = is_free_text && measured.is_none() && current.contains_key(b"AP");
    let rich_text = is_free_text && current.contains_key(b"RC");
    if rich_text && !style.redraw_as_plain {
        return Err(MarkupStyleError::FreeTextIsRichText { id: annot_id });
    }
    if foreign_appearance && !style.redraw_as_plain {
        return Err(MarkupStyleError::FreeTextAppearanceForeign { id: annot_id });
    }
    // Unmeasurable wrapping (foreign or absent `/AP`) redraws wrapped:
    // a box that fitted on one line is unchanged by it, and one that did
    // not stays inside its rectangle.
    Ok(TextSpecRead {
        original,
        is_free_text,
        rich_text,
        foreign_appearance,
        stamp_appearance_was_foreign,
        multiline: measured.or(is_free_text.then_some(true)),
    })
}

/// Restyle a sticky note, stamp or free-text box and re-bake its appearance,
/// refusing properties the subtype lacks. One undoable command.
pub fn set_text_annot_style<H: SessionHost + ?Sized>(
    host: &mut H,
    annot_id: ObjId,
    style: &TextAnnotStyle,
) -> Result<TextAnnotStyleChange, MarkupStyleError> {
    let (target, current) = restyle_target(host, annot_id)?;
    let subtype = target.subtype_label();
    refuse_inapplicable_text_style(annot_id, &target.subtype, &subtype, style)?;
    let read = read_text_spec(host.core(), annot_id, &target, &current, style)?;

    let amended = apply_text_annot_style(read.original, style, read.multiline);
    let authored = annot_author::build_text_annotation(&amended)?;
    let stamp_label_fit = authored.stamp_label_fit;
    let rect_after = authored.rect;

    let mut regen = regenerate_markup_appearance(
        host,
        annot_id,
        &current,
        annot_author::AuthoredAppearance {
            annot: authored.annot,
            ap_dict: authored.ap_dict,
            ap_content: authored.ap_content,
            rect: authored.rect,
        },
    )?;
    let kept = if read.is_free_text {
        keep_free_text_source_keys(host.core(), &current, &mut regen.updated, style)
    } else {
        FreeTextKeysKept::default()
    };
    let mut rich_text_dropped = Vec::new();
    if read.rich_text {
        for key in [&b"RC"[..], b"DS"] {
            if regen.updated.remove(key).is_some() {
                rich_text_dropped.push(String::from_utf8_lossy(key).into_owned());
            }
        }
    }
    write_opacity(&mut regen.updated, style.opacity.as_ref(), false);
    let appearance = regen.appearance;
    commit_regenerated_markup(host, annot_id, regen, CommandKind::SetTextAnnotStyle)?;

    Ok(TextAnnotStyleChange {
        annot_id,
        subtype,
        icon_written: style.icon.is_some(),
        color_written: style.color.is_some(),
        font_size_written: style.font_size.is_some(),
        rect_after,
        stamp_label_fit,
        appearance,
        appearance_was_foreign: read.foreign_appearance || read.stamp_appearance_was_foreign,
        rich_text_dropped,
        opacity_written: style.opacity.is_some(),
        frame_written: style.fill.is_some() || style.border_width.is_some() || style.dash.is_some(),
        text_style_written: style.text_color.is_some() || style.font.is_some(),
        label_written: style.label.is_some(),
        border_style_added: kept.border_style_added,
        keys_not_drawn: kept.keys_not_drawn,
    })
}

/// Refuse a property this subtype does not have before anything is
/// regenerated (see `MarkupStyleError::StylePropertyNotApplicable`).
fn refuse_inapplicable_markup_style(
    annot_id: ObjId,
    style: &MarkupStyle,
    subtype_name: &[u8],
) -> Result<(), MarkupStyleError> {
    let support = MarkupStyleSupport::for_subtype(subtype_name);
    let refuse = |property: &'static str| MarkupStyleError::StylePropertyNotApplicable {
        id: annot_id,
        subtype: String::from_utf8_lossy(subtype_name).into_owned(),
        property,
    };
    if !support.takes_border {
        if style.width.is_some() {
            return Err(refuse("border width"));
        }
        if style.dash.is_some() {
            return Err(refuse("border dash"));
        }
    }
    if style.endings.is_some() && !support.takes_endings {
        return Err(refuse("line endings"));
    }
    if style.border_effect.is_some() && !support.takes_border_effect {
        return Err(refuse("border effect"));
    }
    if let Some(StyleEdit::Set(i)) = style.border_effect
        && (!i.is_finite() || !(0.0..=2.0).contains(&i))
    {
        return Err(MarkupStyleError::BorderEffectIntensityOutOfRange { given: i });
    }
    Ok(())
}

/// Was the appearance on disk one pdfcer would have drawn from these same
/// properties? Answered by rebuilding from the UNMODIFIED spec and comparing
/// bytes, BEFORE the overrides are applied — applying them first would
/// compare the new look against the old bytes and always disagree.
///
/// The comparison bake uses `dash_before` for the same reason it uses the
/// unmodified spec: a dashed annotation pdfcer authored must compare EQUAL
/// to itself, and it would not if this bake were solid.
fn appearance_was_pdfces(
    core: &SessionCore,
    current: &Dict,
    original: &annot_author::MarkupSpec,
    quad_point_order: QuadPointOrder,
    dash_before: &Option<annot_author::BorderDash>,
) -> bool {
    let expected = annot_author::build_appearance_opts(
        original,
        &annot_author::AppearanceOptions::new(
            quad_point_order,
            dash_before.clone(),
            annot_author::is_highlighter(current),
        ),
    );
    markup_ap::appearance_matches(core, current, &expected.ap_content)
}

/// The dictionary-level edits `build_appearance` does not make, applied to
/// the regenerated `updated` after the bake.
fn write_markup_style_keys(
    core: &SessionCore,
    current: &Dict,
    subtype_name: &[u8],
    style: &MarkupStyle,
    updated: &mut Dict,
) {
    write_opacity(updated, style.opacity.as_ref(), true);

    // `/LE` on the same footing. `build_appearance` writes the array
    // unconditionally for a `/Line`, so REMOVING the key has to happen
    // here, after the bake — the appearance already draws no endings
    // because `apply_markup_style` set both to `None`; this is the
    // dictionary catching up with it. Table 176's default is
    // `[/None /None]`, so the file loses nothing by the key's absence
    // and gains back the shape it had before an operator experimented.
    if matches!(style.endings, Some(StyleEdit::Clear)) {
        updated.remove(b"LE");
    }

    // `/BE` is not on the regeneration's removal list (a `/BE` pdfcer
    // cannot bake survives a restyle), so a cleared cloud leaves here.
    // A cloudy `/Square`'s `/RD` is the bulge the cloud wrote, and goes
    // with it; a straight square's `/RD` is someone else's inset.
    if matches!(style.border_effect, Some(StyleEdit::Clear)) {
        if subtype_name == b"Square" && annot_author::read_border_effect(core, current).is_some() {
            updated.remove(b"RD");
        }
        updated.remove(b"BE");
    }
}

/// Restyle a markup annotation (stroke, interior, width, dash, endings,
/// border effect, opacity) and re-bake its appearance, naming everything the
/// bake cannot reproduce in the returned change. One undoable command.
pub fn set_markup_style<H: SessionHost + ?Sized>(
    host: &mut H,
    quad_point_order: QuadPointOrder,
    annot_id: ObjId,
    style: &MarkupStyle,
) -> Result<MarkupStyleChange, MarkupStyleError> {
    let (target, current) = restyle_target(host, annot_id)?;
    // Clamping cannot repair NaN; it would be written as `/CA NaN`.
    if let Some(StyleEdit::Set(alpha)) = style.opacity
        && !alpha.is_finite()
    {
        return Err(MarkupStyleError::MarkupOpacityOutOfRange { value: alpha });
    }
    // A ce dimension is a /Line and would sail through every test
    // below, regenerating as a bare line with its label and witness
    // lines gone. Checked BEFORE the spec read so the message names
    // the real problem rather than a downstream symptom.
    if is_ce_dimension(host.core(), annot_id, &current) {
        return Err(MarkupStyleError::AnnotationIsCeDimension { id: annot_id });
    }
    let subtype_name = match current.get(b"Subtype").map(|o| host.core().resolve(o)) {
        Some(Object::Name(n)) => n.as_bytes().to_vec(),
        _ => Vec::new(),
    };
    refuse_inapplicable_markup_style(annot_id, style, &subtype_name)?;

    // Read the current geometry + style back out.
    let original = annot_author::spec_from_dict(host.core(), &current)?;

    // The dash lives BESIDE the spec, not in it (see
    // `annot_author::AppearanceOptions`), so it is read separately and
    // travels through both bakes. Reading it from the dictionary, before
    // anything is regenerated, is what makes a dash pdfcer did not author
    // survive a restyle that does not mention it.
    let dash_before = annot_author::read_border_dash(host.core(), &current);
    let dash_after = match &style.dash {
        None => dash_before.clone(),
        Some(StyleEdit::Clear) => None,
        Some(StyleEdit::Set(d)) => Some(d.clone()),
    };
    let was_pdfces = appearance_was_pdfces(
        host.core(),
        &current,
        &original,
        quad_point_order,
        &dash_before,
    );

    let spec = apply_markup_style(original, style);
    let authored = annot_author::build_appearance_opts(
        &spec,
        &annot_author::AppearanceOptions::new(
            quad_point_order,
            dash_after.clone(),
            annot_author::is_highlighter(&current),
        ),
    );
    let mut regen = regenerate_markup_appearance(host, annot_id, &current, authored)?;
    // Only the properties this restyle names are written; a key the
    // source lacked stays absent (a Highlight's `/BM`, a `/Border`-only
    // width), see `markup_rebake_keys`.
    let rewrites = Rewrites {
        stroke: style.stroke.is_some(),
        interior: style.interior.is_some(),
        endings: style.endings.is_some(),
        border_effect: style.border_effect.is_some(),
        dash: (style.dash.is_some() && dash_after != dash_before).then(|| dash_after.clone()),
    };
    keep_markup_source_keys(host.core(), &current, &mut regen.updated, &rewrites);
    write_markup_style_keys(
        host.core(),
        &current,
        &subtype_name,
        style,
        &mut regen.updated,
    );

    let change = MarkupStyleChange {
        annot_id,
        rect_before: target.rect,
        rect_after: regen.rect_after,
        appearance: regen.appearance,
        dropped: dropped_properties(host.core(), &current, was_pdfces, dash_after.is_some()),
    };
    commit_regenerated_markup(host, annot_id, regen, CommandKind::SetMarkupStyle)?;
    Ok(change)
}

/// Refuse, before anything is written, a [`TextAnnotStyle`] property the
/// annotation's subtype does not have (`Pass 258.0`: a swallowed request is
/// worse than a named refusal), and an opacity outside `0.0..=1.0`.
fn refuse_inapplicable_text_style(
    id: ObjId,
    subtype: &[u8],
    label: &str,
    style: &TextAnnotStyle,
) -> Result<(), MarkupStyleError> {
    if let Some(StyleEdit::Set(alpha)) = style.opacity
        && !(0.0..=1.0).contains(&alpha)
    {
        return Err(MarkupStyleError::MarkupOpacityOutOfRange { value: alpha });
    }
    let free_text_only = [
        (style.fill.is_some(), "text-box fill"),
        (style.border_width.is_some(), "border width"),
        (style.dash.is_some(), "border dash"),
        (style.text_color.is_some(), "text colour"),
        (style.font.is_some(), "text face"),
    ];
    if let Some(StyleEdit::Set(text)) = &style.label
        && subtype == b"Stamp"
        && text.trim().is_empty()
    {
        return Err(MarkupStyleError::StampLabelEmpty { id });
    }
    let refused = if style.icon.is_some() && subtype != b"Text" {
        Some("sticky-note icon")
    } else if style.font_size.is_some() && subtype == b"Text" {
        // A `/Text` draws an icon: there is no label to size.
        Some("label font size")
    } else if style.label.is_some() && subtype != b"Stamp" {
        Some("stamp label")
    } else if subtype != b"FreeText" {
        free_text_only.iter().find(|(set, _)| *set).map(|(_, p)| *p)
    } else {
        None
    };
    match refused {
        Some(property) => Err(MarkupStyleError::StylePropertyNotApplicable {
            id,
            subtype: label.to_owned(),
            property,
        }),
        None => Ok(()),
    }
}

/// Everything the original annotation expressed that the regenerated
/// appearance does not reproduce.
///
/// The disclosure half of `set_markup_style`. Each check
/// asks the same question — *did the file say something pdfcer's authoring
/// model has no way to draw?* — and every "yes" is named rather than
/// left for the operator to notice on screen.
///
/// Detected from the **dictionary**, never from the appearance stream's
/// bytes. Interpreting the old stream to see what it drew would be a
/// content-stream analysis pass in the middle of a style edit, and the
/// dictionary is where §12.5.4 and §12.5.6 put the properties that a
/// conforming appearance is supposed to reflect anyway.
///
/// [`DroppedProperty::ForeignAppearance`] is the exception: it is decided
/// by `appearance_was_pdfces`, which the caller computes by rebuilding the
/// appearance from the annotation's UNMODIFIED properties and comparing
/// bytes. See that variant for why a blunt always-on flag was replaced.
/// The pure output of `EditSession::reshape_plan`: everything a reshape
pub fn dropped_properties<G: ObjectGraph + ?Sized>(
    graph: &G,
    annot: &Dict,
    appearance_was_pdfces: bool,
    dash_preserved: bool,
) -> Vec<DroppedProperty> {
    let mut out = Vec::new();

    // `/BE` IS NO LONGER ALWAYS A LOSS (`Pass 98.0`). A cloudy border on
    // a `/Square` or a `/Polygon` is now read back into the spec and
    // re-baked, so disclosing it as dropped would be a FALSE disclosure —
    // and rule 4 cuts both ways: a report of a loss that did not happen
    // trains the operator to discount the ones that did.
    //
    // Still dropped, and still reported: `/BE` on any other subtype
    // (`/Circle`, `/PolyLine`, `/Line`, `/Ink` — pdfcer's specs for those
    // carry no border effect), and a `/BE` whose `/S` is not `/C` (Table
    // 167's solid default, or a name from a future extension), which
    // `read_border_effect` declines to interpret rather than guess at.
    if annot.get(b"BE").is_some() {
        let subtype = annot.get(b"Subtype").map(|o| graph.resolve(o));
        let cloud_capable = matches!(
            subtype,
            Some(Object::Name(n)) if n.as_bytes() == b"Square" || n.as_bytes() == b"Polygon"
        );
        let preserved = cloud_capable && annot_author::read_border_effect(graph, annot).is_some();
        if !preserved {
            out.push(DroppedProperty::BorderEffect);
        }
    }
    // A cloudy square's `/RD` is the cloud's bulge: read back as the
    // square's inset and re-authored with the cloud, or removed with it
    // when the operator clears the cloud. Neither is a loss.
    let square_cloud = matches!(
        annot.get(b"Subtype").map(|o| graph.resolve(o)),
        Some(Object::Name(n)) if n.as_bytes() == b"Square"
    ) && annot_author::read_border_effect(graph, annot).is_some();
    if annot.get(b"RD").is_some() && !square_cloud {
        out.push(DroppedProperty::RectDifferences);
    }
    if let Some(Object::Dict(bs)) = annot.get(b"BS").map(|o| graph.resolve(o)) {
        // A DASH IS NO LONGER ALWAYS A LOSS (`Pass 258.0`) — the same
        // shape as the `/BE` narrowing above, and for the same reason: a
        // report of a loss that did not happen trains the operator to
        // discount the ones that did. `dash_preserved` says the
        // regenerated appearance is dashed, so neither the style nor the
        // pattern went anywhere.
        //
        // Still reported when it is genuinely gone: a `/D` array the
        // regeneration did not carry (an operator explicitly cleared it,
        // or `read_border_dash` could not use it), and `/S` naming a
        // BEVELED, INSET or UNDERLINE border, none of which pdfcer
        // authors and none of which a dash preserves.
        if let Some(Object::Name(n)) = bs.get(b"S").map(|o| graph.resolve(o))
            && n.as_bytes() != b"S"
            && !(dash_preserved && n.as_bytes() == b"D")
        {
            out.push(DroppedProperty::BorderStyle);
        }
        if bs.get(b"D").is_some() && !dash_preserved {
            out.push(DroppedProperty::DashPattern);
        }
    }
    // An /LE naming something outside Table 179. Checked against the FILE
    // rather than against the spec, because `spec_from_dict` has already
    // degraded it to `None` — which is why the loss is detected here.
    if let Some(Object::Array(items)) = annot.get(b"LE").map(|o| graph.resolve(o))
        && items.iter().any(|item| {
            matches!(graph.resolve(item), Object::Name(n)
                if annot_author::LineEnding::from_name(n.as_bytes()).is_none())
        })
    {
        out.push(DroppedProperty::LineEnding);
    }
    // Replacing an appearance whose bytes were NOT what pdfcer would have
    // drawn from these same properties. An appearance pdfcer authored
    // regenerates losslessly and must not be reported — see the variant.
    if annot.get(b"AP").is_some() && !appearance_was_pdfces {
        out.push(DroppedProperty::ForeignAppearance);
    }
    out
}

/// Whether this annotation is a **ce dimension**, asked two ways because
/// they fail in opposite directions: the `/IT` dimension intents (or a
/// `/PCMeasureKind` form) survive a sidecar from a newer build or
/// stripped by another product; the `/PieceInfo` sidecar survives a third
/// party rewriting `/IT`, which is only a hint of intent (§12.5.2).
/// Either "yes" refuses the restyle and signposts
/// `DimensionsMut::set_dimension_style`: a false positive costs a signpost, a
/// false negative a measurement.
pub fn is_ce_dimension(core: &SessionCore, annot_id: ObjId, current: &Dict) -> bool {
    if let Some(Object::Name(n)) = current.get(b"IT").map(|o| core.resolve(o))
        && matches!(
            n.as_bytes(),
            b"LineDimension" | b"PolygonDimension" | b"PolyLineDimension"
        )
    {
        return true;
    }
    if pdfcer_dimension::verbs::is_measure_kind_form(core, current) {
        return true;
    }
    pdfcer_dimension::verbs::read_model(core)
        .dimensions()
        .iter()
        .any(|d| d.annot == Some(annot_id))
}

/// The callout keys (ISO 32000-2 §12.5.6.6 Table 177). The redraw reads and
/// draws them; the dictionary keeps the source's own values, including an
/// `/LE` style pdfcer does not draw.
const CALLOUT_KEYS: [&[u8]; 4] = [b"IT", b"CL", b"LE", b"RD"];

/// What [`keep_free_text_source_keys`] could not keep as it was.
#[derive(Debug, Default)]
pub struct FreeTextKeysKept {
    /// `/BS` was added: the width or dash changed and the source held it in
    /// neither `/BS` nor `/Border`.
    pub border_style_added: bool,
    /// Keys kept in the dictionary that the new appearance does not depict.
    pub keys_not_drawn: Vec<String>,
}

/// Patch a restyled `/FreeText`'s `updated` dictionary back to
/// `current`'s key set, writing only the properties `style` names.
fn keep_free_text_source_keys(
    core: &SessionCore,
    current: &Dict,
    updated: &mut Dict,
    style: &TextAnnotStyle,
) -> FreeTextKeysKept {
    for key in CALLOUT_KEYS {
        match current.get(key) {
            Some(value) => updated.insert(Name::from(key), value.clone()),
            None => {
                updated.remove(key);
            }
        }
    }
    // A border removed to width 0 writes no `/BS`; record the 0 so the
    // width is patched where the source holds it.
    if let Some(w) = style.border_width
        && !updated.contains_key(b"BS")
    {
        let mut bs = Dict::new();
        bs.insert(Name::from(b"W"), Object::Real(w.max(0.0)));
        updated.insert(Name::from(b"BS"), Object::Dict(bs));
    }
    let rewrites = Rewrites {
        stroke: style.color.is_some() || style.border_width.is_some(),
        interior: style.fill.is_some(),
        dash: style.dash.as_ref().map(|d| match d {
            StyleEdit::Set(d) => Some(d.clone()),
            StyleEdit::Clear => None,
        }),
        ..Rewrites::default()
    };
    let added = keep_markup_source_keys(core, current, updated, &rewrites);
    FreeTextKeysKept {
        border_style_added: added == AddedKey::BorderStyle,
        keys_not_drawn: annot_author::free_text_keys_not_drawn(core, current),
    }
}
