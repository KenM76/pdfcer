//! Writing a dynamic XFA form's computed pages into the file
//! ([`EditSession::materialize_xfa`]; decision 204). The body is
//! [`pdfcer_xfa::verbs::materialize`].

use super::FormsMut;
use super::{EditError, EditSession};
use pdfcer_xfa::{BoundValue, LayoutPage, MergedForm, PaintOptions, Template, XfaFonts};

pub use pdfcer_xfa::verbs::materialize::{XfaMaterializeOutcome, XfaSignatures};

fn materialize(
    session: &mut EditSession,
    template: &Template,
    bound: &[BoundValue],
    pages: &[LayoutPage],
    paint: &PaintOptions,
    fonts: &XfaFonts,
    signatures: XfaSignatures,
) -> Result<XfaMaterializeOutcome, EditError> {
    pdfcer_xfa::verbs::materialize::materialize(
        session, template, bound, pages, paint, fonts, signatures,
    )
}

impl FormsMut<'_> {
    /// Replace a dynamic XFA form's placeholder pages with `pages`, laid out
    /// from `template` (as [`pdfcer_xfa::layout_template_with`] returns them
    /// for `fonts`) and drawn per `paint` in `fonts`, and remove the XFA
    /// layer. A signed form is refused
    /// unless `signatures` is [`XfaSignatures::Remove`]. One undo entry; committed at
    /// Save, never on open.
    ///
    /// Each page is drawn by [`pdfcer_xfa::paint_page_with`] with
    /// images as XObjects (ISO 32000-1 §8.9.7 limits inline images to
    /// 4 KB) and the document's `/XFAImages` resolved. It gets its own
    /// `/MediaBox`, `/CropBox`, `/Rotate 0` and `/Resources`, so nothing is
    /// inherited from the page tree. The root `/Pages` node's `/Kids` become
    /// the new pages; the catalog loses `/NeedsRendering` and `/Perms
    /// /UR3`; the AcroForm loses `/XFA` and `/NeedsRendering` and gets an
    /// empty `/Fields`. Under `FieldOutput::Flat` (the default) the pages
    /// are flat: field values are drawn, not fillable. Under
    /// `FieldOutput::Fillable` each laid-out field's value region is a
    /// widget whose appearance is what the flat page draws there, under an
    /// AcroForm field named from its template path (see
    /// [`Self::materialize_merged_xfa`] to share fields bound to one data
    /// node). A supplied face is written once as an indirect simple font
    /// shared by every page, its whole program embedded per
    /// [`PaintOptions::font_embedding`] (`/FontFile2` for TrueType outlines,
    /// `/FontFile3 /OpenType` for CFF; ISO 32000-1 §9.9). Everything is
    /// reported in [`XfaMaterializeOutcome`].
    ///
    /// # Errors
    ///
    /// - [`EditError::DocumentEncrypted`]: the permissions forbid assembly
    ///   or modification.
    /// - [`EditError::CertificationForbidsChange`]: a certification
    ///   forbids it, under [`XfaSignatures::Refuse`].
    /// - [`EditError::XfaNotDynamic`]: not a dynamic XFA form (a static
    ///   one's pages are already the document; decision 020).
    /// - [`EditError::XfaSigned`]: the file carries signatures, which
    ///   replacing the pages would orphan, under [`XfaSignatures::Refuse`].
    /// - [`EditError::NotADictionary`]: no catalog or root `/Pages`.
    /// - [`EditError::ObjectNumbersExhausted`].
    pub fn materialize_xfa(
        &mut self,
        template: &Template,
        pages: &[LayoutPage],
        paint: &PaintOptions,
        fonts: &XfaFonts,
        signatures: XfaSignatures,
    ) -> Result<XfaMaterializeOutcome, EditError> {
        materialize(self.session, template, &[], pages, paint, fonts, signatures)
    }

    /// [`Self::materialize_xfa`] for a merged form: under
    /// `FieldOutput::Fillable`, fields bound to one data node (same kind)
    /// become one AcroForm field with a widget each, so a value typed in
    /// one shows in all.
    ///
    /// # Errors
    ///
    /// As [`Self::materialize_xfa`].
    pub fn materialize_merged_xfa(
        &mut self,
        merged: &MergedForm,
        pages: &[LayoutPage],
        paint: &PaintOptions,
        fonts: &XfaFonts,
        signatures: XfaSignatures,
    ) -> Result<XfaMaterializeOutcome, EditError> {
        let template = &merged.template;
        materialize(
            self.session,
            template,
            &merged.bound,
            pages,
            paint,
            fonts,
            signatures,
        )
    }
}
