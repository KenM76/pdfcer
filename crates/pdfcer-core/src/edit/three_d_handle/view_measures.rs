//! Writing one saved 3D view's measurements
//! ([`ThreeDMut::set_3d_view_measurements`]).

use super::ThreeDMut;
use crate::edit::EditError;
use crate::object::ObjId;
#[cfg(doc)]
use crate::threed::ThreeDEmbedError;
use crate::threed::{ThreeDMeasurement, ThreeDViewMeasuresOutcome};

impl ThreeDMut<'_> {
    /// Set the `/MA` of the saved view `view_index` of the `/3D` annotation
    /// `annot_id` on page `page_index` to `measurements`, leaving every other
    /// key of that view and every other view as they are (ISO 32000-2
    /// §13.6.4 Table 315, §13.6.7.3). One undo entry.
    ///
    /// `view_index` indexes [`crate::threed::saved_3d_views`]'s `views`, which
    /// skips a `/VA` entry that is not a dictionary. Exactly one object is
    /// written, and the annotation is not: the view when `/VA` refers to it
    /// (and to it only once), else an indirect `/VA` array, else the 3D
    /// stream, whose data does not change.
    ///
    /// A measurement equal to one read from the view keeps its original
    /// entry, so its comment link and any keys pdfcer does not read survive.
    /// An entry pdfcer cannot read is not in the caller's list and stays
    /// where it is. A list equal to what the view already holds writes
    /// nothing and makes no undo entry.
    ///
    /// [`ThreeDViewMeasuresOutcome::disclosures`] states that measurements
    /// are PDF 2.0 when any remain, a new measurement whose comment link is
    /// not written, a removed one that had a link, unreadable entries kept,
    /// and a stream shared through a `/3DRef`.
    ///
    /// # Errors
    ///
    /// As [`Self::set_3d_views`] for the annotation and the stream; then
    /// [`EditError::ThreeD`] with [`ThreeDEmbedError::ViewIndexOutOfRange`]
    /// or, for too many measurements or a new one missing a key its kind
    /// requires, [`ThreeDEmbedError::ViewInvalid`]. One the view already holds
    /// is not checked, because it is not rewritten.
    ///
    /// # Examples
    ///
    /// ```
    /// # use pdfcer_core::{edit::EditSession, object::ObjId};
    /// # use pdfcer_core::threed::ThreeDMeasurement;
    /// # fn demo(session: &mut EditSession, annot: ObjId) -> Result<(), Box<dyn std::error::Error>> {
    /// let m = ThreeDMeasurement::linear([0.0; 3], [3.0, 4.0, 0.0], [0.0, 0.0, 1.0], "mm")
    ///     .expect("a measurement");
    /// let outcome = session.three_d_mut().set_3d_view_measurements(0, annot, 0, &[m])?;
    /// assert_eq!(outcome.measurements_after, 1);
    /// # Ok(())
    /// # }
    /// ```
    pub fn set_3d_view_measurements(
        &mut self,
        page_index: usize,
        annot_id: ObjId,
        view_index: usize,
        measurements: &[ThreeDMeasurement],
    ) -> Result<ThreeDViewMeasuresOutcome, EditError> {
        Ok(pdfcer_threed::verbs::set_3d_view_measurements(
            &mut *self.session,
            page_index,
            annot_id,
            view_index,
            measurements,
        )?)
    }
}
