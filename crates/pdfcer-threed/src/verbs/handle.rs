//! The 3D-model feature handle, generic over the session that hosts it
//! (`pdfcer_core::edit::ThreeDMut` is this type over `EditSession`).

use pdfcer_import::image_import::ImportedImage;
use pdfcer_model::object::ObjId;
use pdfcer_vector::markup_options::MarkupOptions;

use super::{
    ThreeDHost, add_3d_annotation, set_3d_opening_view, set_3d_poster, set_3d_view_measurements,
    set_3d_views,
};
#[cfg(doc)]
use crate::{MAX_3D_VIEWS, ThreeDEmbedError};
use crate::{
    ThreeDEmbedOutcome, ThreeDLighting, ThreeDMeasurement, ThreeDOpeningView, ThreeDPosterOutcome,
    ThreeDSavedView, ThreeDSpec, ThreeDViewMeasuresOutcome, ThreeDViewsOutcome,
};

/// Mutating 3D-model verbs over a host session `H`.
#[derive(Debug)]
pub struct ThreeDMut<'a, H> {
    session: &'a mut H,
}

impl<'a, H> ThreeDMut<'a, H> {
    /// The 3D verbs over `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}

impl<H: ThreeDHost> ThreeDMut<'_, H> {
    /// Embed a U3D or PRC model as a **3D annotation** (ISO 32000-1
    /// §13.6.2 Table 298) on page `page_index`. One undo entry.
    ///
    /// - The model goes into a 3D stream (§13.6.3 Table 300: `/Type /3D`,
    ///   `/Subtype /U3D` or `/PRC`), Flate-compressed, referenced directly
    ///   from `/3DD` so the annotation gets its own instance. No `/VA` or
    ///   `/3DV` is written: the reader opens on the artwork's own default
    ///   view.
    /// - `/3DA` carries only `/A` from `spec.activation`; the other Table 299
    ///   entries keep their defaults.
    /// - The `/AP /N` poster §13.6.2 requires — what prints and what a
    ///   reader without 3D support shows — is `spec.poster` fitted inside the
    ///   rectangle; with none, a rendering of the model from pdfcer's default
    ///   view when it is a PRC model that meshes and `spec.render_poster` is
    ///   set (needs the `3d` feature); otherwise pdfcer's placeholder drawing.
    ///   [`ThreeDEmbedOutcome::poster`] says which and why; a rendered poster
    ///   is an inference the caller discloses.
    /// - `options.note` supplies `/Contents`, `/T` and `/M`.
    /// - The header version is not raised; the outcome reports when it is
    ///   below the format's ([`ThreeDEmbedOutcome::below_required_version`]).
    ///
    /// # Errors
    ///
    /// `EditError::ThreeD` when the spec fails [`ThreeDSpec::validate`];
    /// otherwise as `AnnotationsMut::add_file_attachment_annotation`. A model that
    /// cannot be rendered is not an error: it gets the placeholder.
    pub fn add_3d_annotation(
        &mut self,
        page_index: usize,
        spec: &ThreeDSpec,
        options: &MarkupOptions,
    ) -> Result<ThreeDEmbedOutcome, H::Error> {
        add_3d_annotation(&mut *self.session, page_index, spec, options)
    }

    /// Write the view a reader opens the `/3D` annotation `annot_id` on
    /// page `page_index` with, for the model `spec` placed there: one view
    /// named [`crate::OPENING_VIEW_NAME`], made the default, through
    /// [`Self::set_3d_views`] (one undo entry; it replaces any views the
    /// stream held).
    ///
    /// - **Camera:** the one the rendered poster uses, fitted to
    ///   `spec.rect`'s aspect ([`crate::opening_view`]), so the
    ///   model opens where its poster shows it. With no camera (not PRC,
    ///   does not mesh, no `3d` feature) the reader places it.
    /// - **Lighting:** `lighting`, or with `None` (automatic) CAD when the
    ///   model was `converted` from glTF without lights (pass `false` when
    ///   it has lights, so they light it) and **no view at all** otherwise
    ///   ([`crate::opening_lighting`]); then nothing is written and
    ///   `Ok(None)` is returned.
    /// - The returned [`ThreeDOpeningView::disclosure`] states the scheme
    ///   and the framing; a shell shows it with
    ///   [`crate::ThreeDViewsOutcome::disclosures`].
    ///
    /// `spec` must be the spec the annotation was placed with
    /// ([`Self::add_3d_annotation`]); the model is not read back from the
    /// file.
    ///
    /// # Errors
    ///
    /// As [`Self::set_3d_views`].
    pub fn set_3d_opening_view(
        &mut self,
        page_index: usize,
        annot_id: ObjId,
        spec: &ThreeDSpec,
        lighting: Option<ThreeDLighting>,
        converted: bool,
    ) -> Result<Option<ThreeDOpeningView>, H::Error> {
        Ok(set_3d_opening_view(
            &mut *self.session,
            page_index,
            annot_id,
            spec,
            lighting,
            converted,
        )?)
    }

    /// Replace a `/3D` annotation's poster (its `/AP /N`, ISO 32000-1
    /// §13.6.2 Table 298) with `image`, fitted inside the annotation's
    /// `/Rect` preserving its aspect ratio and EXIF orientation, exactly as
    /// [`Self::add_3d_annotation`] fits a supplied poster. One undo entry.
    ///
    /// Writes a new image XObject and a new appearance stream, and rewrites
    /// only `/N` of the annotation's `/AP` (other appearance entries stay).
    /// The 3D stream, its views, `/3DA` and `/C` are untouched, so
    /// [`crate::extract_3d`] returns the same model bytes. The old
    /// appearance stream is left in place, unreferenced by this annotation.
    ///
    /// # Errors
    ///
    /// In order: `EditError::DocumentEncrypted`, the certification gate,
    /// `EditError::PageOutOfRange`,
    /// `EditError::ObjectCreationWouldExposeHiddenObjects`,
    /// `EditError::AnnotationNotFound` when page `page_index`'s `/Annots`
    /// does not list `annot_id`, `EditError::ThreeD` with
    /// [`ThreeDEmbedError::NotA3dAnnotation`] for another subtype,
    /// `EditError::AnnotationLocked` (Table 165 bit 8),
    /// `EditError::AnnotationRectMissing`.
    pub fn set_3d_poster(
        &mut self,
        page_index: usize,
        annot_id: ObjId,
        image: &ImportedImage,
    ) -> Result<ThreeDPosterOutcome, H::Error> {
        set_3d_poster(&mut *self.session, page_index, annot_id, image)
    }

    /// Replace the named views of the `/3D` annotation `annot_id` on page
    /// `page_index` with `views`, and make `default` (an index into
    /// `views`) the one a reader opens on. One undo entry.
    ///
    /// - The views go into the 3D stream's `/VA` (ISO 32000-1 §13.6.3 Table
    ///   300), one Table 304 view dictionary each, in order; `/DV` becomes
    ///   `default` as an integer, or is removed. The stream's data is not
    ///   touched, so [`crate::extract_3d`] returns the same bytes.
    /// - A view from [`crate::saved_3d_views`] keeps its dictionary:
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
    /// `/Rect` is allowed; then `EditError::ThreeD` with
    /// [`ThreeDEmbedError::TooManyViews`] over [`MAX_3D_VIEWS`],
    /// [`ThreeDEmbedError::ViewNameEmpty`] or
    /// [`ThreeDEmbedError::ViewInvalid`] for the first bad view,
    /// [`ThreeDEmbedError::DefaultViewOutOfRange`], and
    /// [`ThreeDEmbedError::NoThreeDStream`] when `/3DD` names no 3D stream.
    pub fn set_3d_views(
        &mut self,
        page_index: usize,
        annot_id: ObjId,
        views: &[ThreeDSavedView],
        default: Option<usize>,
    ) -> Result<ThreeDViewsOutcome, H::Error> {
        Ok(set_3d_views(
            &mut *self.session,
            page_index,
            annot_id,
            views,
            default,
        )?)
    }

    /// Set the `/MA` of the saved view `view_index` of the `/3D` annotation
    /// `annot_id` on page `page_index` to `measurements`, leaving every other
    /// key of that view and every other view as they are (ISO 32000-2
    /// §13.6.4 Table 315, §13.6.7.3). One undo entry.
    ///
    /// `view_index` indexes [`crate::saved_3d_views`]'s `views`, which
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
    /// `EditError::ThreeD` with [`ThreeDEmbedError::ViewIndexOutOfRange`]
    /// or, for too many measurements or a new one missing a key its kind
    /// requires, [`ThreeDEmbedError::ViewInvalid`]. One the view already holds
    /// is not checked, because it is not rewritten.
    pub fn set_3d_view_measurements(
        &mut self,
        page_index: usize,
        annot_id: ObjId,
        view_index: usize,
        measurements: &[ThreeDMeasurement],
    ) -> Result<ThreeDViewMeasuresOutcome, H::Error> {
        Ok(set_3d_view_measurements(
            &mut *self.session,
            page_index,
            annot_id,
            view_index,
            measurements,
        )?)
    }
}
