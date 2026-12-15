//! PDF/A colour the output intent does not cover: `DeviceRGB` converted to
//! the intent through a supplied converter, and at PDF/A-2 and -3 default
//! colour spaces. With the latter, a device family the output intent
//! does not cover becomes device-independent through a `/Default*` entry
//! (ISO 19005-2 §6.2.4.3; spec RAG `pdfa__req__output_intent_colour.md`
//! PAI-CS-4 to CS-6). The lookup is per resource dictionary (ISO 32000-2
//! §8.6.5.6, RAG `DEF-4`), so every dictionary gets the entry: pages and
//! page-tree nodes, forms, tiling patterns and Type 3 fonts alike. A
//! dictionary whose content never paints the family is unaffected by it.

use super::{EditError, EditSession};
use crate::editable::EditableSource;
use crate::preflight::{
    PdfaConversion, PdfaConversionReport, PdfaIntent, PdfaLevel, pdfa_intent_space,
};
use crate::prepress::{ColourConversion, ColourConverter, ColourDestination, ConvertScope};
use pdfcer_preflight::verbs::Claims;
use pdfcer_preflight::verbs::pdfa_claim::Log;
use pdfcer_preflight::verbs::pdfa_defaults::{FAMILIES, Family, used_families};

impl EditSession {
    /// Install the conversion's default profiles; see
    /// [`Claims::settle_pdfa_defaults`].
    pub(super) fn settle_pdfa_defaults(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        let ids = self.object_ids();
        let mut log = Log {
            steps: &mut report.steps,
            disclosures: &mut report.disclosures,
        };
        Ok(Claims::new(self).settle_pdfa_defaults(
            level,
            &conversion.default_profiles,
            ids,
            &mut log,
        )?)
    }

    /// Convert painted `DeviceRGB` the PDF/A output intent does not cover
    /// to the intent's profile through `converter`, unless a
    /// [`PdfaConversion::default_profiles`] entry will cover it at 2b/3b.
    /// Uncovered `DeviceCMYK` beside a non-CMYK intent converts the same
    /// way when a CMYK profile was supplied, read as that profile's device
    /// values (PAI-CS-5); without one it is disclosed and left.
    pub(super) fn convert_pdfa_colours(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        converter: Option<&dyn ColourConverter>,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        let (intent, used) = {
            let view = self.view();
            (pdfa_intent_space(&view), used_families(&view))
        };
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
        let done = self.convert_colours(&ConvertScope::All, &colours, converter)?;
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
}
