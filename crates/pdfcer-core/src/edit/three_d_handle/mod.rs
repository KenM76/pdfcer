//! The 3D-model feature handle. Every verb mutates, so there is only
//! [`ThreeDMut`], reached by [`EditSession::three_d_mut`]; the `_mut` name
//! leaves `three_d()` free for a read handle. Behaviour is that of the
//! replaced session verbs; the `#[deprecated]` forwarders go when pdfcer-gui
//! reports the migration (decision 234 item 3a).

mod host;

use crate::edit::*;
use crate::{image_import::ImportedImage, object::ObjId, threed::*};
use pdfcer_threed::verbs;

/// Mutating 3D-model verbs; the type lives in `pdfcer_threed::verbs`.
pub type ThreeDMut<'a> = verbs::ThreeDMut<'a, EditSession>;

impl EditSession {
    /// The 3D-model verbs.
    ///
    /// # Examples
    ///
    /// ```
    /// # use pdfcer_core::{document::Document, edit::{EditSession, MarkupOptions}};
    /// # use pdfcer_core::page_tree::Rect;
    /// # use pdfcer_core::threed::{ThreeDPoster, ThreeDSpec};
    /// # fn demo(doc: Document, prc: Vec<u8>) -> Result<(), Box<dyn std::error::Error>> {
    /// let mut session = EditSession::new(doc);
    /// let rect = Rect { llx: 72.0, lly: 400.0, urx: 372.0, ury: 700.0 };
    /// let outcome =
    ///     session.three_d_mut().add_3d_annotation(0, &ThreeDSpec::new(rect, prc)?, &MarkupOptions::default())?;
    /// if let ThreeDPoster::Placeholder(why) = &outcome.poster {
    ///     println!("placeholder poster: {why}");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// ```
    /// # use pdfcer_core::{edit::EditSession, image_import, object::ObjId};
    /// # fn demo(session: &mut EditSession, annot: ObjId, png: &[u8])
    /// #     -> Result<(), Box<dyn std::error::Error>> {
    /// let image = image_import::import(png)?;
    /// let outcome = session.three_d_mut().set_3d_poster(0, annot, &image)?;
    /// assert_eq!(outcome.annot_id, annot);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// ```
    /// # use pdfcer_core::{edit::EditSession, object::ObjId, threed::ThreeDSpec};
    /// # use pdfcer_core::threed::ThreeDLighting;
    /// # fn demo(session: &mut EditSession, annot: ObjId, spec: &ThreeDSpec) -> Result<(), Box<dyn std::error::Error>> {
    /// if let Some(opened) = session.three_d_mut().set_3d_opening_view(0, annot, spec, None, true)? {
    ///     assert_eq!(opened.lighting, ThreeDLighting::Cad);
    ///     println!("note: {}", opened.disclosure());
    /// }
    /// # Ok(())
    /// # }
    /// ```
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
    pub const fn three_d_mut(&mut self) -> ThreeDMut<'_> {
        ThreeDMut::new(self)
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
