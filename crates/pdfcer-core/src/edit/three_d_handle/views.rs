//! Writing a 3D annotation's views ([`ThreeDMut::set_3d_views`]).

use super::ThreeDMut;
use crate::edit::EditError;
use crate::object::ObjId;
#[cfg(doc)]
use crate::threed::{MAX_3D_VIEWS, ThreeDEmbedError};
use crate::threed::{ThreeDSavedView, ThreeDViewsOutcome};

impl ThreeDMut<'_> {
    /// Replace the named views of the `/3D` annotation `annot_id` on page
    /// `page_index` with `views`, and make `default` (an index into
    /// `views`) the one a reader opens on. One undo entry.
    ///
    /// - The views go into the 3D stream's `/VA` (ISO 32000-1 §13.6.3 Table
    ///   300), one Table 304 view dictionary each, in order; `/DV` becomes
    ///   `default` as an integer, or is removed. The stream's data is not
    ///   touched, so [`crate::threed::extract_3d`] returns the same bytes.
    /// - A view from [`crate::threed::saved_3d_views`] keeps its dictionary:
    ///   an unchanged one stays exactly as it was, and a changed one has only
    ///   the keys of the changed fields replaced (a changed camera also drops
    ///   `/U3DPath`), in place when `/VA` refers to it. `/BG`, `/SA`, `/NA`,
    ///   `/IN` and anything else pdfcer does not read survive. A view built
    ///   any other way is written whole, and one read from elsewhere is too,
    ///   which is disclosed.
    /// - The annotation's `/3DV` (Table 298, which outranks `/DV`) becomes
    ///   the same integer, or is removed, so an older `/3DV` cannot override
    ///   the new default.
    /// - Empty `views` removes `/VA`, `/DV` and `/3DV`: the reader opens on
    ///   the artwork's own default view.
    /// - Each view's [`ThreeDSavedView::measurements`] become its `/MA`
    ///   (ISO 32000-2 §13.6.7.3), one direct dictionary each, without `/S`,
    ///   except that a measurement a read view already held keeps its entry,
    ///   as [`Self::set_3d_view_measurements`] describes.
    /// - [`ThreeDViewsOutcome::disclosures`] states an orthographic view's
    ///   scale reading, a stream shared through a `/3DRef`, that
    ///   measurements are PDF 2.0, a measurement whose comment link was
    ///   dropped, a removed one that had a link, unreadable entries kept, and
    ///   a view whose other keys were not carried.
    ///
    /// # Errors
    ///
    /// As [`Self::set_3d_poster`] for the annotation, except a missing
    /// `/Rect` is allowed; then [`EditError::ThreeD`] with
    /// [`ThreeDEmbedError::TooManyViews`] over [`MAX_3D_VIEWS`],
    /// [`ThreeDEmbedError::ViewNameEmpty`] or
    /// [`ThreeDEmbedError::ViewInvalid`] for the first bad view,
    /// [`ThreeDEmbedError::DefaultViewOutOfRange`], and
    /// [`ThreeDEmbedError::NoThreeDStream`] when `/3DD` names no 3D stream.
    ///
    /// # Examples
    ///
    /// ```
    /// # use pdfcer_core::{edit::EditSession, object::ObjId};
    /// # use pdfcer_core::threed::ThreeDSavedView;
    /// # fn demo(session: &mut EditSession, annot: ObjId) -> Result<(), Box<dyn std::error::Error>> {
    /// let back = ThreeDSavedView::new("Back", [1., 0., 0., 0., 0., 1., 0., -1., 0., 0., 5., 0.])
    ///     .with_orbit_distance(5.0)
    ///     .with_perspective(30.0);
    /// let outcome = session.three_d_mut().set_3d_views(0, annot, &[back], Some(0))?;
    /// assert_eq!(outcome.views_after, 1);
    /// # Ok(())
    /// # }
    /// ```
    pub fn set_3d_views(
        &mut self,
        page_index: usize,
        annot_id: ObjId,
        views: &[ThreeDSavedView],
        default: Option<usize>,
    ) -> Result<ThreeDViewsOutcome, EditError> {
        Ok(pdfcer_threed::verbs::set_3d_views(
            &mut *self.session,
            page_index,
            annot_id,
            views,
            default,
        )?)
    }
}
