//! The PDF/A conversion steps that need only a handful of session
//! primitives: colour conversion to the intent, annotation appearances,
//! forbidden annotations and field appearances.

use crate::{PdfaConversion, PdfaConversionReport, PdfaHost};
use pdfcer_edit_error::EditError;
use pdfcer_forms::annot_author::FreeTextC;
use pdfcer_forms::verbs::RegenOutcome;
use pdfcer_model::object::ObjId;
use pdfcer_preflight::verbs::pdfa_defaults::{FAMILIES, Family};
use pdfcer_preflight::{PdfaIntent, PdfaLevel, annotation_subtype_permitted};
use pdfcer_prepress::{ColourConversion, ColourConverter, ColourDestination, ConvertScope};
use pdfcer_vector::annot_outcome::AnnotFlattenOutcome;
use pdfcer_vector::verbs::bake_appearances::{
    BakeAppearancesOutcome, bake_missing_appearances_opaque,
};

/// One annotation of a page: its object number when it is an indirect
/// object, and its `/Subtype`.
pub type PageAnnotation = (Option<ObjId>, Vec<u8>);

/// Convert the `DeviceRGB` and `DeviceCMYK` the output intent does not
/// cover to the intent's profile, disclosing what was left.
pub(crate) fn convert_pdfa_colours<H: PdfaHost>(
    host: &mut H,
    level: PdfaLevel,
    conversion: &PdfaConversion,
    converter: Option<&dyn ColourConverter>,
    report: &mut PdfaConversionReport,
) -> Result<(), EditError> {
    let (intent, used) = host.pdfa_colour_state();
    let PdfaIntent::Space(space) = intent else {
        return Ok(());
    };
    let supplied = |f: &Family| {
        conversion
            .default_profiles
            .iter()
            .find(|p| p.get(16..20) == Some(f.space.as_slice()))
    };
    let defaulted = |f: &Family| level != PdfaLevel::A1b && supplied(f).is_some();
    let [rgb, cmyk, _] = &FAMILIES;
    let rgb_due = used.contains(&rgb.family) && &space != rgb.space && !defaulted(rgb);
    let cmyk_due = used.contains(&cmyk.family) && &space != cmyk.space && !defaulted(cmyk);
    let cmyk_source = supplied(cmyk).filter(|_| cmyk_due).cloned();
    if cmyk_due && cmyk_source.is_none() {
        report.disclosures.push(
            "DeviceCMYK is painted and the output intent is not CMYK; no CMYK profile \
             was supplied to read it through, so it was left."
                .to_owned(),
        );
    }
    if !rgb_due && cmyk_source.is_none() {
        return Ok(());
    }
    let Some(converter) = converter else {
        report.disclosures.push(
            "Device colour is painted that the output intent does not cover; no colour \
             converter was supplied, so it was left."
                .to_owned(),
        );
        return Ok(());
    };
    let inferred_cmyk = cmyk_source.is_some();
    let mut colours = ColourConversion::new(ColourDestination::OutputIntent);
    colours.icc_rgb = false;
    colours.cal_rgb = false;
    colours.lab = false;
    colours.device_rgb = rgb_due;
    colours.device_cmyk = cmyk_source;
    let done = host.convert_colours(&ConvertScope::All, &colours, converter)?;
    let what = match (rgb_due, inferred_cmyk) {
        (true, true) => "DeviceRGB and DeviceCMYK",
        (false, _) => "DeviceCMYK",
        (true, false) => "DeviceRGB",
    };
    report.steps.push(format!(
        "Converted {what} to the output intent's profile ({} object(s) changed).",
        done.changed.len()
    ));
    for u in &done.unconverted {
        report.disclosures.push(match u.object {
            Some(id) => format!("Not converted, {id} R: {}", u.reason),
            None => format!("Not converted: {}", u.reason),
        });
    }
    report.disclosures.extend(done.disclosures.iter().cloned());
    report.colours = Some(done);
    Ok(())
}

/// Generate the missing annotation appearances, disclosed as inferred. At
/// part 1 each is opaque: transparency is forbidden there and the `/CA` it
/// would carry is set to 1 by the annotation step.
pub(crate) fn bake_pdfa_appearances<H: PdfaHost>(
    host: &mut H,
    level: PdfaLevel,
    report: &mut PdfaConversionReport,
) -> Result<(), EditError> {
    let outcome: BakeAppearancesOutcome = if level.part() == 1 {
        bake_missing_appearances_opaque(host, FreeTextC::default())?
    } else {
        host.bake_missing_appearances()?
    };
    if outcome.baked.is_empty() {
        return Ok(());
    }
    let n = outcome.baked.len();
    report
        .steps
        .push(format!("Generated {n} missing annotation appearance(s)."));
    report.disclosures.push(format!(
        "{n} annotation(s) had no appearance; pdfcer generated one from the annotation's \
         own geometry and colours, the look it already drew on screen."
    ));
    for b in &outcome.baked {
        if b.rect_changed {
            report.disclosures.push(format!(
                "The /Rect of /{} {} R was widened to hold its generated appearance.",
                b.subtype, b.annot_id
            ));
        }
        for note in &b.notes {
            report
                .disclosures
                .push(format!("/{} {} R: {note}", b.subtype, b.annot_id));
        }
    }
    Ok(())
}

/// Burn into the page, or delete, every annotation of a subtype `level`
/// forbids; each is disclosed.
pub(crate) fn remove_forbidden_annotations<H: PdfaHost>(
    host: &mut H,
    level: PdfaLevel,
    report: &mut PdfaConversionReport,
) -> Result<(), EditError> {
    let mut burned: usize = 0;
    let mut popups: usize = 0;
    for (index, annots) in host.page_annotations()?.into_iter().enumerate() {
        let forbidden = annots
            .into_iter()
            .filter(|(_, subtype)| !annotation_subtype_permitted(level.part(), subtype));
        for (id, subtype) in forbidden {
            let what = format!("A /{} annotation", String::from_utf8_lossy(&subtype));
            let Some(id) = id else {
                report.disclosures.push(format!(
                    "{what} on page {} is forbidden but is a direct object; it was left.",
                    index.saturating_add(1)
                ));
                continue;
            };
            match host.flatten_page_annotation(index, id) {
                Ok(outcome) => {
                    let outcome: AnnotFlattenOutcome = outcome;
                    burned = burned.saturating_add(outcome.flattened);
                    popups = popups.saturating_add(outcome.popups_removed);
                }
                Err(EditError::AnnotationNotFlattenable { reason, .. }) => {
                    let line = match host.delete_annotation(id) {
                        Ok(()) => format!(
                            "{what} ({id} R) is forbidden and was deleted: it could not be \
                             burned into the page because {reason}."
                        ),
                        Err(e) => format!("{what} ({id} R) is forbidden and was left: {e}."),
                    };
                    report.disclosures.push(line);
                }
                Err(e) => report
                    .disclosures
                    .push(format!("{what} ({id} R) is forbidden and was left: {e}.")),
            }
        }
    }
    if burned > 0 {
        report.steps.push(format!(
            "Burned {burned} annotation(s) of a subtype PDF/A forbids into the page."
        ));
        report.disclosures.push(format!(
            "{burned} annotation(s) of a forbidden subtype are now page content, no \
             longer annotations; {popups} pop-up(s) went with them."
        ));
    }
    Ok(())
}

/// IA-11, IA-12: regenerate every variable-text appearance from its value
/// and drop `/NeedAppearances`; without the flag, only fields with no
/// appearance are drawn. The appearances are inferred, so they are
/// disclosed (rule 4); a form the generator refuses is disclosed and left
/// for the validation to report.
pub(crate) fn resolve_need_appearances<H: PdfaHost>(
    host: &mut H,
    report: &mut PdfaConversionReport,
) {
    if !host.needs_appearance_regeneration() {
        return;
    }
    match host.regenerate_appearances() {
        Ok(regen) => disclose_regenerated(&regen, report),
        Err(e) => report.disclosures.push(format!(
            "The field appearances could not be generated: {e}."
        )),
    }
}

fn disclose_regenerated(regen: &RegenOutcome, report: &mut PdfaConversionReport) {
    let cleared = if regen.need_appearances_cleared {
        " and removed /NeedAppearances"
    } else {
        ""
    };
    report.steps.push(format!(
        "Generated {} field appearance(s){cleared}.",
        regen.regenerated
    ));
    report.disclosures.push(
        "Field appearances were generated by pdfcer from the field values, not drawn \
         by the document's author."
            .to_owned(),
    );
    if regen.unencodable_chars > 0 {
        report.disclosures.push(format!(
            "{} character(s) in field values had no WinAnsi code and are not drawn.",
            regen.unencodable_chars
        ));
    }
    if regen.da_colour_unmodelled {
        report.disclosures.push(
            "A field's text colour uses an unmodelled colour space; it was drawn black.".to_owned(),
        );
    }
}
