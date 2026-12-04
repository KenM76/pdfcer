//! `to-pdfa --materialize-xfa`: write a dynamic XFA form's computed pages
//! before converting, so the conversion archives the form rather than its
//! placeholder (decision 204).

use super::*;

use pdfcer_core::edit::{EditSession, XfaSignatures};
use pdfcer_core::xfa::{FieldOutput, FontEmbedding, PaintOptions, XfaFormKind, form_kind};

use crate::xfa_page::{disclose_fonts, lay_out, xfa_font_env};

/// What the materialize step adds to the conversion report.
#[derive(Default)]
pub(crate) struct MaterializedXfa {
    /// One `step:` line, with the counts.
    pub steps: Vec<String>,
    /// The inference disclosure (rule 4).
    pub notes: Vec<String>,
}

/// Replace a dynamic XFA form's placeholder pages in `session` with
/// pdfcer's layout of the form (flat fields, embedded fonts), as
/// `xfa-materialize` does at its defaults. A no-op for any other document.
/// Signatures are removed only under `remove_signatures`; otherwise a
/// signed form is refused (`EDIT_REFUSED`), before anything is written.
pub(crate) fn materialize_first(
    input: &Path,
    source: &[u8],
    session: &mut EditSession,
    font_dirs: &[PathBuf],
    remove_signatures: bool,
) -> Result<MaterializedXfa, u8> {
    if form_kind(&*session) != XfaFormKind::Dynamic {
        return Ok(MaterializedXfa::default());
    }
    let (_, fonts) = xfa_font_env(font_dirs);
    let laid = open_document_bytes(source.to_vec())
        .map_err(|e| e.to_string())
        .and_then(|doc| lay_out(&doc, &fonts));
    let (merged, layout) = laid.map_err(|e| {
        eprintln!("pdfcer: {}: {e}", input.display());
        exit::RUNTIME_ERROR
    })?;
    let paint = PaintOptions::new()
        .with_font_embedding(FontEmbedding::Embed)
        .with_fields(FieldOutput::Flat);
    let signatures = if remove_signatures {
        XfaSignatures::Remove
    } else {
        XfaSignatures::Refuse
    };
    let out = session
        .forms_mut()
        .materialize_merged_xfa(&merged, &layout.pages, &paint, &fonts, signatures)
        .map_err(|err| report_edit_error(input, &err))?;
    disclose_fonts(input, &fonts, &out.fonts);
    let mut done = MaterializedXfa::default();
    done.steps.push(format!(
        "Wrote the dynamic XFA form's {} computed page(s) over {} placeholder page(s) \
         ({} image(s), {} value(s) merged, {} paint note(s), {} layout warning(s), \
         {} signature(s) removed).",
        out.pages_written,
        out.pages_replaced,
        out.images,
        merged.bound.len(),
        out.notes.len(),
        layout.warnings.len() + merged.warnings.len(),
        out.signatures_removed,
    ));
    done.notes.push(
        "The pages written are pdfcer's layout of the XFA template with the form's data \
         merged; the XFA form was removed, so field values are drawn, not fillable."
            .to_owned(),
    );
    Ok(done)
}
