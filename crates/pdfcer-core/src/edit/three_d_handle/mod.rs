//! The 3D-model feature handle. Every verb mutates, so there is only
//! [`ThreeDMut`], reached by [`EditSession::three_d_mut`]; the `_mut` name
//! leaves `three_d()` free for a read handle.

mod host;

use crate::edit::*;
use pdfcer_threed::verbs;

/// Mutating 3D-model verbs; the type lives in `pdfcer_threed::verbs`.
pub type ThreeDMut<'a> = verbs::ThreeDMut<'a, EditSession>;

impl<'a> AnnotationsMut<'a> {
    /// The 3D-model verbs.
    ///
    /// # Examples
    ///
    /// ```
    /// # use pdfcer_core::{edit::{EditSession, MarkupOptions}};
    /// # use pdfcer_model::document::Document;
    /// # use pdfcer_model::page_tree::Rect;
    /// # use pdfcer_threed::{ThreeDPoster, ThreeDSpec};
    /// # fn demo(doc: Document, prc: Vec<u8>) -> Result<(), Box<dyn std::error::Error>> {
    /// let mut session = EditSession::new(doc);
    /// let rect = Rect { llx: 72.0, lly: 400.0, urx: 372.0, ury: 700.0 };
    /// let outcome =
    ///     session.annotations_mut().three_d().add_3d_annotation(0, &ThreeDSpec::new(rect, prc)?, &MarkupOptions::default())?;
    /// if let ThreeDPoster::Placeholder(why) = &outcome.poster {
    ///     println!("placeholder poster: {why}");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// ```
    /// # use pdfcer_core::{edit::EditSession};
    /// # use pdfcer_import::image_import;
    /// # use pdfcer_model::object::ObjId;
    /// # fn demo(session: &mut EditSession, annot: ObjId, png: &[u8])
    /// #     -> Result<(), Box<dyn std::error::Error>> {
    /// let image = image_import::import(png)?;
    /// let outcome = session.annotations_mut().three_d().set_3d_poster(0, annot, &image)?;
    /// assert_eq!(outcome.annot_id, annot);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// ```
    /// # use pdfcer_core::{edit::EditSession};
    /// # use pdfcer_model::object::ObjId;
    /// # use pdfcer_threed::ThreeDSpec;
    /// # use pdfcer_threed::ThreeDLighting;
    /// # fn demo(session: &mut EditSession, annot: ObjId, spec: &ThreeDSpec) -> Result<(), Box<dyn std::error::Error>> {
    /// if let Some(opened) = session.annotations_mut().three_d().set_3d_opening_view(0, annot, spec, None, true)? {
    ///     assert_eq!(opened.lighting, ThreeDLighting::Cad);
    ///     println!("note: {}", opened.disclosure());
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// ```
    /// # use pdfcer_core::{edit::EditSession};
    /// # use pdfcer_model::object::ObjId;
    /// # use pdfcer_threed::ThreeDSavedView;
    /// # fn demo(session: &mut EditSession, annot: ObjId) -> Result<(), Box<dyn std::error::Error>> {
    /// let back = ThreeDSavedView::new("Back", [1., 0., 0., 0., 0., 1., 0., -1., 0., 0., 5., 0.])
    ///     .with_orbit_distance(5.0)
    ///     .with_perspective(30.0);
    /// let outcome = session.annotations_mut().three_d().set_3d_views(0, annot, &[back], Some(0))?;
    /// assert_eq!(outcome.views_after, 1);
    /// # Ok(())
    /// # }
    /// ```
    pub const fn three_d(self) -> ThreeDMut<'a> {
        ThreeDMut::new(self.inner.session)
    }
}

impl EditSession {
    /// Deprecated: use `session.annotations_mut().three_d()`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.annotations_mut().three_d(); forwarder: gui"
    )]
    pub fn three_d_mut(&mut self) -> ThreeDMut<'_> {
        self.annotations_mut().three_d()
    }
}
