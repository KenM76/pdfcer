//! Width, merge and split for a text object inside a form XObject — the
//! `_in_form` twins of the page verbs (pdfcer-gui request G158).

use super::TextEditsMut;
use super::{EditError, FormSurgeryOutcome};
use crate::text_edit::{FormatError as FmtError, FormatReport, MergeOptions, MergeReport};

pub use pdfcer_text_edit::verbs::run_format::FormTextOutcome;

/// The `FormatError` a text verb reports for a session-level refusal.
pub(super) fn to_format_error(e: EditError) -> FmtError {
    match e {
        EditError::PageOutOfRange { index, .. } => FmtError::PageIndex(index),
        EditError::DocumentEncrypted => FmtError::Encrypted,
        EditError::VectorEditContent(c) => FmtError::Content(c),
        EditError::PageTree(t) => FmtError::PageTree(t),
        EditError::VectorEdit(v) => FmtError::TextRun(v),
        EditError::FormLeafOutOfRange { index, count } => {
            FmtError::FormLeafOutOfRange { index, count }
        }
        other => FmtError::Unsupported(other.to_string()),
    }
}

/// [`to_format_error`] over the shared verbs' refusal type.
pub(super) fn map_refusal(e: pdfcer_vector::verbs::ObjectEditError) -> FmtError {
    to_format_error(EditError::from(e))
}

impl TextEditsMut<'_> {
    /// [`Self::set_text_run_width`] for a text object inside a form XObject
    /// (`leaf_index` indexes [`crate::vector::PageObjects::leaves`]).
    ///
    /// `width_pts` is page points along the run's baseline **at this
    /// placement**; the form's stream is shared, so every other place it
    /// is drawn changes by the same horizontal scaling. One undo entry,
    /// `CommandKind::FormatText`.
    ///
    /// # Errors
    ///
    /// As [`Self::set_text_run_width`], plus
    /// [`FormatError::FormLeafOutOfRange`](crate::text_edit::FormatError::FormLeafOutOfRange)
    /// and the certification refusal (as
    /// [`FormatError::Unsupported`](crate::text_edit::FormatError::Unsupported)).
    pub fn set_text_run_width_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        run_index: usize,
        width_pts: f64,
    ) -> Result<FormTextOutcome<FormatReport>, FmtError> {
        pdfcer_text_edit::verbs::run_format::set_text_run_width_in_form(
            &mut *self.session,
            page_index,
            leaf_index,
            run_index,
            width_pts,
            map_refusal,
        )
    }

    /// [`Self::merge_text_runs`] for a text object inside a form XObject
    /// (`leaf_index` indexes [`crate::vector::PageObjects::leaves`]). The
    /// merge shows wherever the form is drawn. One undo entry,
    /// `CommandKind::MergeTextRuns`.
    ///
    /// # Errors
    ///
    /// As [`Self::merge_text_runs`], plus
    /// [`FormatError::FormLeafOutOfRange`](crate::text_edit::FormatError::FormLeafOutOfRange)
    /// and the certification refusal.
    pub fn merge_text_runs_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        runs: &[usize],
        opts: &MergeOptions,
    ) -> Result<FormTextOutcome<MergeReport>, FmtError> {
        pdfcer_text_edit::verbs::run_format::merge_text_runs_in_form(
            &mut *self.session,
            page_index,
            leaf_index,
            runs,
            opts,
            map_refusal,
        )
    }

    /// [`Self::split_text_object`] for a text object inside a form XObject
    /// (`leaf_index` indexes [`crate::vector::PageObjects::leaves`]). One
    /// undo entry, `CommandKind::SplitTextObject`.
    ///
    /// # Errors
    ///
    /// As [`Self::split_text_object`] and [`EditSession::move_node_in_form`].
    pub fn split_text_object_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        before_runs: &[usize],
    ) -> Result<FormSurgeryOutcome, EditError> {
        pdfcer_vector::verbs::text_runs::split_text_object_in_form(
            &mut *self.session,
            page_index,
            leaf_index,
            before_runs,
        )
        .map_err(EditError::from)
    }

    /// [`Self::text_object_split_plan`] for a text object inside a form
    /// XObject (`leaf_index` indexes [`crate::vector::PageObjects::leaves`]):
    /// the cuts to pass to [`Self::split_text_object_in_form`] and the same
    /// disclosures, including the line-inference sentence for
    /// [`SplitGranularity::Line`](crate::vector::SplitGranularity::Line).
    /// Nothing is mutated.
    ///
    /// # Errors
    ///
    /// [`EditError::PageOutOfRange`], [`EditError::FormLeafOutOfRange`], or
    /// [`EditError::VectorEdit`] for a leaf that is not text.
    pub fn text_object_split_plan_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        granularity: crate::vector::SplitGranularity,
    ) -> Result<(Vec<usize>, Vec<String>), EditError> {
        pdfcer_vector::verbs::text_runs::text_object_split_plan_in_form(
            &mut *self.session,
            page_index,
            leaf_index,
            granularity,
        )
        .map_err(EditError::from)
    }
}
