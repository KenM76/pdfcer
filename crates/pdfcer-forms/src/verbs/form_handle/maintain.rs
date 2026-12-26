//! Whole-form maintenance on [`FormsMut`]: purging stored passwords and
//! regenerating appearances.

use super::prelude::*;
use super::{FormsHost, FormsMut};

impl<H: FormsHost> FormsMut<'_, H> {
    /// Move every inline font dictionary in `/AcroForm /DR /Font` into its
    /// own indirect object and point the entry at it. Returns how many moved.
    ///
    /// Acrobat draws nothing for a filled text field whose `/DA` font resolves
    /// to an inline `/DR` dictionary (pdfceGUI G068, measured), although
    /// §12.7.3 Table 224 permits one. Fields pdfcer authors get indirect fonts
    /// already; this repairs a form saved before that, or by another producer.
    ///
    /// Only the promoted entries change: each key keeps its name, and each new
    /// object holds exactly the dictionary the entry held, so every `/DA`
    /// resolves to the same font. Entries that are already references are left
    /// alone. The write lands on whichever object holds `/DR /Font` (the font
    /// dictionary itself when indirect, else `/DR`, the `/AcroForm` or the
    /// catalog). ONE undoable command; nothing inline commits nothing and
    /// returns 0.
    ///
    /// # Errors
    ///
    /// The fill guards (encrypted document, an enforced certification,
    /// hidden-object exposure), object-number exhaustion, and a catalog or
    /// `/AcroForm` that is not a dictionary.
    pub fn promote_inline_dr_fonts(&mut self) -> Result<usize, <H as FormsHost>::Error> {
        Ok(crate::verbs::dr_promote::promote_inline_dr_fonts(
            self.session,
        )?)
    }

    /// Remove every stored Password-field value from the document
    /// (ISO 32000-1 §12.7.4.3 Table 228 bit 14: a reader "should never store
    /// the value of the text field in the PDF file").
    ///
    /// For each Password text field whose own dictionary holds a non-empty
    /// `/V`: removes `/V`, redraws every widget appearance empty, and removes
    /// the superseded appearance objects when nothing live references them
    /// (a full rewrite would otherwise keep them). Read-only fields are
    /// purged too and named. One undoable command; a document with nothing
    /// to purge commits nothing.
    ///
    /// This cleans the session only. An incremental save keeps every earlier
    /// revision (§7.5.6), and an ordinary full rewrite copies object streams
    /// verbatim with any stale copy inside them, so save with
    /// `revision().to_full_bytes_decomposing_containers` and re-check the bytes
    /// with [`pdfcer_attach::password_history::scan_stored_password_values`].
    ///
    /// # Errors
    ///
    /// The fill certification/encryption guards; an appearance failure as
    /// `forms_mut().fill_text_field`.
    pub fn purge_password_values(
        &mut self,
    ) -> Result<PasswordPurgeOutcome, <H as FormsHost>::Error> {
        Ok(crate::verbs::password_purge::purge_password_values(
            self.session,
        )?)
    }

    /// Regenerate widget appearances that need it and clear
    /// `/NeedAppearances` on pdfcer's own output (Pass 7.1, R51).
    ///
    /// A save-side operation: for every text/choice field that either has no
    /// usable `/AP` or whose document sets `/NeedAppearances true`, the
    /// widget appearance is rebuilt from the field's current `/V` through the
    /// shared §12.7.3.3 generator, and the AcroForm's `/NeedAppearances` flag
    /// is **removed** — pdfcer never emits a stale "appearances need
    /// regenerating" assertion on a file it just regenerated (R51). Buttons
    /// are untouched (their appearances are pre-authored state selections,
    /// not generated). One undoable command.
    ///
    /// This is the one form operation that touches the `/AcroForm`
    /// dictionary (to clear the flag); the JS carriers it also holds (`/CO`,
    /// `/DR`, `/DA`) re-emit unchanged, and no `/JS` is stripped
    /// (decision 009).
    ///
    /// # Errors
    ///
    /// `EditError::NoInteractiveForm`; the shared fill guards;
    /// `EditError::VariableText`.
    pub fn regenerate_appearances(&mut self) -> Result<RegenOutcome, <H as FormsHost>::Error> {
        Ok(crate::verbs::regen::regenerate_appearances(self.session)?)
    }
}
