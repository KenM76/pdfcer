//! The 3D-model feature handle. Every verb mutates, so there is only
//! [`ThreeDMut`], reached by [`EditSession::three_d_mut`]; the `_mut` name
//! leaves `three_d()` free for a read handle. Behaviour is that of the
//! replaced session verbs; the `#[deprecated]` forwarders go when pdfcer-gui
//! reports the migration (decision 234 item 3a).

mod error;
mod host;
mod opening;
mod poster;
mod view_measures;
mod views;

use crate::edit::*;
use crate::{image_import::ImportedImage, object::ObjId, threed::*};

/// Mutating 3D-model verbs; see the module docs.
#[derive(Debug)]
pub struct ThreeDMut<'a> {
    pub(in crate::edit) session: &'a mut EditSession,
}

impl EditSession {
    /// The 3D-model verbs.
    pub const fn three_d_mut(&mut self) -> ThreeDMut<'_> {
        ThreeDMut { session: self }
    }

    /// Forwarder for [`ThreeDMut::set_3d_opening_view`].
    #[deprecated(
        since = "0.194.0",
        note = "use `three_d_mut().set_3d_opening_view`; forwarder: gui"
    )]
    pub fn set_3d_opening_view(
        &mut self,
        page_index: usize,
        annot_id: ObjId,
        spec: &ThreeDSpec,
        lighting: Option<ThreeDLighting>,
        converted: bool,
    ) -> Result<Option<ThreeDOpeningView>, EditError> {
        self.three_d_mut()
            .set_3d_opening_view(page_index, annot_id, spec, lighting, converted)
    }

    /// Forwarder for [`ThreeDMut::add_3d_annotation`].
    #[deprecated(
        since = "0.194.0",
        note = "use `three_d_mut().add_3d_annotation`; forwarder: gui"
    )]
    pub fn add_3d_annotation(
        &mut self,
        page_index: usize,
        spec: &ThreeDSpec,
        options: &MarkupOptions,
    ) -> Result<ThreeDEmbedOutcome, EditError> {
        self.three_d_mut()
            .add_3d_annotation(page_index, spec, options)
    }

    /// Forwarder for [`ThreeDMut::set_3d_poster`].
    #[deprecated(
        since = "0.194.0",
        note = "use `three_d_mut().set_3d_poster`; forwarder: gui"
    )]
    pub fn set_3d_poster(
        &mut self,
        page_index: usize,
        annot_id: ObjId,
        image: &ImportedImage,
    ) -> Result<ThreeDPosterOutcome, EditError> {
        self.three_d_mut()
            .set_3d_poster(page_index, annot_id, image)
    }

    /// Forwarder for [`ThreeDMut::set_3d_views`].
    #[deprecated(
        since = "0.194.0",
        note = "use `three_d_mut().set_3d_views`; forwarder: gui"
    )]
    pub fn set_3d_views(
        &mut self,
        page_index: usize,
        annot_id: ObjId,
        views: &[ThreeDSavedView],
        default: Option<usize>,
    ) -> Result<ThreeDViewsOutcome, EditError> {
        self.three_d_mut()
            .set_3d_views(page_index, annot_id, views, default)
    }

    /// Forwarder for [`ThreeDMut::set_3d_view_measurements`].
    #[deprecated(
        since = "0.194.0",
        note = "use `three_d_mut().set_3d_view_measurements`; forwarder: gui"
    )]
    pub fn set_3d_view_measurements(
        &mut self,
        page_index: usize,
        annot_id: ObjId,
        view_index: usize,
        measurements: &[ThreeDMeasurement],
    ) -> Result<ThreeDViewMeasuresOutcome, EditError> {
        self.three_d_mut()
            .set_3d_view_measurements(page_index, annot_id, view_index, measurements)
    }
}
