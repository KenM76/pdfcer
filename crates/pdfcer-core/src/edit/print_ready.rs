//! [`EditSession::to_print_ready_bytes`]: the delegators onto
//! `pdfcer_print_ready::print_ready`, and the host surface it asks of the
//! session.

use std::collections::BTreeSet;

use super::{AnnotBurn, AnnotFlattenOutcome, EditError, EditSession, ObjectWrite, PageSlot};
use crate::edit::LayerOutputState;
use pdfcer_annot::annot::Annotation;
use pdfcer_forms::annot_author::FreeTextC;
use pdfcer_model::document::Document;
use pdfcer_model::object::ObjId;
use pdfcer_print_ready::PrintReadyHost;

pub use pdfcer_print_ready::{PrintReadyCopy, PrintReadyLoss, PrintReadyReport};

use super::AnnotFlattenRefusalReason;

/// Why [`EditSession::to_print_ready_bytes`] gave no copy.
pub type PrintReadyError = pdfcer_print_ready::PrintReadyError<EditError>;

impl PrintReadyHost for EditSession {
    type Error = EditError;
    type Burn = AnnotBurn;

    fn redaction_pending(&self) -> bool {
        self.redaction_pending
    }

    fn fork_for_print(&self) -> Self {
        self.output().fork_for_print()
    }

    fn layers_with_print_setting(&self) -> usize {
        crate::layers::read_layers(&self.graph())
            .layers
            .iter()
            .filter(|l| !matches!(l.print, Some(LayerOutputState::WhenVisible)))
            .count()
    }

    fn bake_missing_appearances(&mut self, free_text_c: FreeTextC) -> Result<usize, EditError> {
        Ok(self
            .annotations_mut()
            .bake_missing_appearances(free_text_c)?
            .baked
            .len())
    }

    fn regenerate_form_appearances(&mut self) -> Option<usize> {
        pdfcer_forms::forms::parse_acroform(&self.graph())?;
        self.forms_mut()
            .regenerate_appearances()
            .ok()
            .map(|r| r.regenerated)
    }

    fn burn_of(&self, a: &Annotation, rotate: u16) -> Result<AnnotBurn, AnnotFlattenRefusalReason> {
        let (ap, cm) = crate::edit::annot_burn::annot_burn_placement(self, a, rotate)?;
        Ok(crate::edit::annot_burn::annot_burn_of(self, a, ap, cm))
    }

    fn burn_overlay(
        &mut self,
        burns: Vec<AnnotBurn>,
        page_id: ObjId,
        slots: &[PageSlot],
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<pdfcer_print_ready::print_ready::BurnOverlay, EditError> {
        let mut unused = AnnotFlattenOutcome::default();
        crate::edit::annot_burn::burn_overlay(self, burns, page_id, slots, objects, &mut unused)
    }
}

impl EditSession {
    /// Deprecated: use `session.output().to_print_ready_bytes(..)`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.output().to_print_ready_bytes(..); forwarder: gui"
    )]
    pub fn to_print_ready_bytes(
        &self,
        free_text_c: FreeTextC,
    ) -> Result<PrintReadyCopy, PrintReadyError> {
        self.output().to_print_ready_bytes(free_text_c)
    }

    /// Deprecated: use `session.output().to_print_ready_bytes_with_layers(..)`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.output().to_print_ready_bytes_with_layers(..); forwarder: gui"
    )]
    pub fn to_print_ready_bytes_with_layers(
        &self,
        free_text_c: FreeTextC,
        current_off: &BTreeSet<ObjId>,
    ) -> Result<PrintReadyCopy, PrintReadyError> {
        self.output()
            .to_print_ready_bytes_with_layers(free_text_c, current_off)
    }
}

/// Table 22, for a document opened with a user password. The owner password
/// allows everything.
///
/// # Errors
///
/// [`PrintReadyError::PrintingForbidden`] or
/// [`PrintReadyError::LowQualityPrintingOnly`].
pub fn check_print_permission(doc: &Document) -> Result<(), PrintReadyError> {
    pdfcer_print_ready::check_print_permission(doc)
}

impl super::Output<'_> {
    /// **Print-ready copy**: the document as it stands now, unsaved edits
    /// included, as one PDF in which every annotation that prints is page
    /// content and everything else interactive is gone.
    ///
    /// By ISO 32000-1 §12.5.3 Table 165, an annotation prints when Hidden is
    /// clear and Print is set, whatever NoView says, unless Invisible applies
    /// to its non-standard type. Those burn in `/Annots` order over the page
    /// content, keeping `/CA` and `/OC`. That covers every type, including a
    /// 3D poster, form fields, media, and locked or action-carrying
    /// annotations. A markup annotation or form field with no look gets the
    /// one pdfcer would draw (`free_text_c` as for
    /// `annotations_mut().bake_missing_appearances`); that is reported.
    ///
    /// The copy has no `/Annots`, `/AcroForm` or `/Perms`, and is rebuilt from
    /// scratch without object streams or anything unreachable, so an embedded
    /// 3D model, a removed annotation and earlier revisions are not in it.
    /// Numbering changes. Decoded page content is otherwise unchanged. `self`
    /// is only borrowed and gains nothing, undo entries included.
    ///
    /// **Encryption.** An encrypted source yields an unencrypted copy, since a
    /// print service cannot take a password. It is for the print job: hand it
    /// over, then drop it. The permissions travelled with the encryption, so
    /// that is disclosed. Permission to print is honoured as the one check.
    ///
    /// **Layers.** The document's default layer state stands, as ISO 32000-1
    /// §8.11.4.5 requires of a printing application that interacts with no
    /// one; layers with a print setting are counted. An interactive viewer
    /// calls [`Self::to_print_ready_bytes_with_layers`].
    ///
    /// # Errors
    ///
    /// [`PrintReadyError::PrintingForbidden`],
    /// [`PrintReadyError::LowQualityPrintingOnly`];
    /// [`PrintReadyError::Edit`] from a step, such as
    /// [`EditError::ObjectCreationWouldExposeHiddenObjects`];
    /// [`PrintReadyError::Write`], including [`WriteError::RedactionPending`](pdfcer_model::writer::WriteError::RedactionPending),
    /// and [`WriteError::HybridFullRewrite`](pdfcer_model::writer::WriteError::HybridFullRewrite) for an encrypted hybrid-reference
    /// file.
    pub fn to_print_ready_bytes(
        &self,
        free_text_c: FreeTextC,
    ) -> Result<PrintReadyCopy, PrintReadyError> {
        pdfcer_print_ready::print_ready::to_print_ready(self.session, free_text_c, None)
    }
}

impl super::Output<'_> {
    /// [`Self::to_print_ready_bytes`] for an interactive viewer: `current_off`
    /// is the set of layers hidden on screen now, the operator's toggles
    /// included, and the document's `Print` usage settings apply over it
    /// (ISO 32000-1 §8.11.4.5, [`apply_print_usage`](pdfcer_model::optional_content::apply_print_usage)). The result is written
    /// as the copy's default state with its `/AS` removed, so a print service
    /// has nothing left to decide. The open document is untouched. Pass
    /// [`optional_content_default_off`](pdfcer_model::optional_content::optional_content_default_off) for a viewer with no layer panel.
    ///
    /// # Errors
    ///
    /// As [`Self::to_print_ready_bytes`].
    pub fn to_print_ready_bytes_with_layers(
        &self,
        free_text_c: FreeTextC,
        current_off: &BTreeSet<ObjId>,
    ) -> Result<PrintReadyCopy, PrintReadyError> {
        pdfcer_print_ready::print_ready::to_print_ready(
            self.session,
            free_text_c,
            Some(current_off),
        )
    }
}
