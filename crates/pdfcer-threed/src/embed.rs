//! The authoring inputs and results of `pdfcer_core`'s `ThreeDMut::add_3d_annotation`:
//! the model to embed, why it cannot be, and what was written.

use pdfcer_import::image_import::ImportedImage;
use pdfcer_model::PdfVersion;
use pdfcer_model::device_color::Color;
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::Rect;

use super::{ThreeDActivation, ThreeDFormat, ThreeDPoster, sniff_3d_format};

/// Why a model cannot be embedded as a `/3D` annotation.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ThreeDEmbedError {
    /// The data is empty.
    #[error("the 3D model is empty")]
    Empty,
    /// The bytes open with neither the U3D nor the PRC signature, and no
    /// format was stated.
    #[error(
        "the data is not a U3D or PRC model (no recognised signature); state the format to embed it anyway"
    )]
    Unrecognised,
    /// The format may not be carried by a `/3D` annotation: only U3D and
    /// PRC may (ISO 32000-2 §13.6.3 Table 311; STEP is prohibited by
    /// erratum #156's Table 323a).
    #[error("{format} cannot be embedded as a 3D annotation; only U3D and PRC can")]
    NotEmbeddable {
        /// The format's label.
        format: String,
    },
    /// The stated format contradicts the signature the bytes carry.
    #[error("the model was stated as {stated} but its bytes are {sniffed}")]
    Mismatch {
        /// The stated format's label.
        stated: String,
        /// The sniffed format's label.
        sniffed: String,
    },
    /// `pdfcer_core`'s `ThreeDMut::set_3d_poster` was pointed at an
    /// annotation that is not `/Subtype /3D`.
    #[error(
        "the {subtype} annotation is not a 3D annotation; only a 3D annotation has a poster or 3D views"
    )]
    NotA3dAnnotation {
        /// The annotation's `/Subtype`.
        subtype: String,
    },
    /// `pdfcer_core`'s `ThreeDMut::set_3d_views`: view `index` has an empty
    /// name; a reader lists views by name (Table 304 `/XN` is required).
    #[error("3D view {index} has no name; a reader lists views by name")]
    ViewNameEmpty {
        /// The view's position in the list.
        index: usize,
    },
    /// `pdfcer_core`'s `ThreeDMut::set_3d_views`: view `index` cannot be
    /// written as a Table 304 view.
    #[error("3D view {index} cannot be written: {why}")]
    ViewInvalid {
        /// The view's position in the list.
        index: usize,
        /// What is wrong with it.
        why: String,
    },
    /// `pdfcer_core`'s `ThreeDMut::set_3d_views`: the default view is not
    /// one of the views given.
    #[error("the default 3D view {index} is not one of the {count} views given")]
    DefaultViewOutOfRange {
        /// The default asked for.
        index: usize,
        /// How many views were given.
        count: usize,
    },
    /// `pdfcer_core`'s `ThreeDMut::set_3d_view_measurements`: the artwork
    /// has no saved view at that index.
    #[error("3D view {index} is not one of the artwork's {count} saved views")]
    ViewIndexOutOfRange {
        /// The view asked for.
        index: usize,
        /// How many saved views there are.
        count: usize,
    },
    /// `pdfcer_core`'s `ThreeDMut::set_3d_views`: more than
    /// [`MAX_3D_VIEWS`](crate::MAX_3D_VIEWS) views.
    #[error("{count} 3D views is more than the {max} pdfcer writes")]
    TooManyViews {
        /// How many views were given.
        count: usize,
        /// [`MAX_3D_VIEWS`](crate::MAX_3D_VIEWS).
        max: usize,
    },
    /// `pdfcer_core`'s `ThreeDMut::set_3d_views`: the annotation's `/3DD`
    /// names no 3D stream to hold views (absent, or not a stream).
    #[error("the 3D annotation has no 3D stream to hold views")]
    NoThreeDStream,
}

/// A U3D or PRC model to embed as a `/3D` annotation with
/// `pdfcer_core`'s `ThreeDMut::add_3d_annotation`.
///
/// Build with [`Self::new`] (format from the bytes' signature) or
/// [`Self::with_format`]. The model is carried as given: nothing decodes it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ThreeDSpec {
    /// The annotation rectangle, in default user space.
    pub rect: Rect,
    /// [`ThreeDFormat::U3d`] or [`ThreeDFormat::Prc`], written as the 3D
    /// stream's `/Subtype`.
    pub format: ThreeDFormat,
    /// The model bytes, stored Flate-compressed in the 3D stream.
    pub data: Vec<u8>,
    /// The poster image, fitted inside the rectangle preserving its aspect
    /// ratio. `None` renders the model from its default view when it is a
    /// PRC model that meshes and [`Self::render_poster`] is set, else draws
    /// pdfcer's placeholder (a frame and a wireframe cube in
    /// [`Self::color`]); [`ThreeDEmbedOutcome::poster`] says which.
    pub poster: Option<ImportedImage>,
    /// With no [`Self::poster`], render one from the model (default `true`);
    /// `false` draws the placeholder.
    pub render_poster: bool,
    /// When the artwork activates.
    pub activation: ThreeDActivation,
    /// The placeholder poster's colour.
    pub color: Color,
}

impl ThreeDSpec {
    /// A spec whose format is read from the bytes' signature.
    ///
    /// # Errors
    ///
    /// [`ThreeDEmbedError::Empty`], [`ThreeDEmbedError::Unrecognised`], or
    /// [`ThreeDEmbedError::NotEmbeddable`] for a STEP file.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_model::page_tree::Rect;
    /// use pdfcer_threed::{ThreeDFormat, ThreeDSpec};
    ///
    /// let rect = Rect { llx: 72.0, lly: 400.0, urx: 372.0, ury: 700.0 };
    /// let spec = ThreeDSpec::new(rect, b"PRC\x08\x00".to_vec())?;
    /// assert_eq!(spec.format, ThreeDFormat::Prc);
    /// assert!(ThreeDSpec::new(rect, b"%PDF".to_vec()).is_err());
    /// # Ok::<(), pdfcer_threed::ThreeDEmbedError>(())
    /// ```
    pub fn new(rect: Rect, data: Vec<u8>) -> Result<Self, ThreeDEmbedError> {
        if data.is_empty() {
            return Err(ThreeDEmbedError::Empty);
        }
        let format = sniff_3d_format(&data).ok_or(ThreeDEmbedError::Unrecognised)?;
        Self::with_format(rect, format, data)
    }

    /// A spec with a stated format. Bytes with no recognised signature are
    /// accepted; bytes whose signature names another format are not.
    ///
    /// # Errors
    ///
    /// [`ThreeDEmbedError::Empty`], [`ThreeDEmbedError::NotEmbeddable`]
    /// unless `format` is U3D or PRC, [`ThreeDEmbedError::Mismatch`].
    pub fn with_format(
        rect: Rect,
        format: ThreeDFormat,
        data: Vec<u8>,
    ) -> Result<Self, ThreeDEmbedError> {
        let spec = Self {
            rect,
            format,
            data,
            poster: None,
            render_poster: true,
            activation: ThreeDActivation::default(),
            color: Color::Rgb(0.25, 0.25, 0.25),
        };
        spec.validate()?;
        Ok(spec)
    }

    /// Check the format and data. The session calls this again, since the
    /// fields are public.
    ///
    /// # Errors
    ///
    /// As [`Self::with_format`].
    pub fn validate(&self) -> Result<(), ThreeDEmbedError> {
        if self.data.is_empty() {
            return Err(ThreeDEmbedError::Empty);
        }
        if !matches!(self.format, ThreeDFormat::U3d | ThreeDFormat::Prc) {
            return Err(ThreeDEmbedError::NotEmbeddable {
                format: self.format.label(),
            });
        }
        match sniff_3d_format(&self.data) {
            Some(sniffed) if sniffed != self.format => Err(ThreeDEmbedError::Mismatch {
                stated: self.format.label(),
                sniffed: sniffed.label(),
            }),
            _ => Ok(()),
        }
    }

    /// The lowest PDF version whose standard defines this format in a 3D
    /// stream: 1.6 for U3D (ISO 32000-1 §13.6), 2.0 for PRC (ISO 32000-2
    /// Table 311; Acrobat also reads PRC in 1.7 files under Adobe
    /// ExtensionLevel 1).
    #[must_use]
    pub fn required_version(&self) -> PdfVersion {
        match self.format {
            ThreeDFormat::Prc => PdfVersion { major: 2, minor: 0 },
            _ => PdfVersion { major: 1, minor: 6 },
        }
    }
}

/// What `pdfcer_core`'s `ThreeDMut::add_3d_annotation` wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ThreeDEmbedOutcome {
    /// The `/3D` annotation.
    pub annot_id: ObjId,
    /// The 3D stream (`/Type /3D`).
    pub stream_id: ObjId,
    /// The poster's image XObject, supplied or rendered; `None` for the
    /// placeholder.
    pub poster_image_id: Option<ObjId>,
    /// Which poster was drawn, and why when it is the placeholder.
    pub poster: ThreeDPoster,
    /// [`ThreeDSpec::required_version`].
    pub required_version: PdfVersion,
    /// The document's version. No pdfcer verb raises it; when it is below
    /// [`Self::required_version`] a reader may ignore the annotation and
    /// show only its poster, and a caller should say so.
    pub document_version: PdfVersion,
}

impl ThreeDEmbedOutcome {
    /// Every field in declaration order, for pdfcer-core, which cannot build
    /// this non_exhaustive type with a struct expression.
    #[doc(hidden)] // workspace-internal: built by pdfcer-core, not API
    #[must_use]
    pub fn new(
        annot_id: ObjId,
        stream_id: ObjId,
        poster_image_id: Option<ObjId>,
        poster: ThreeDPoster,
        required_version: PdfVersion,
        document_version: PdfVersion,
    ) -> Self {
        Self {
            annot_id,
            stream_id,
            poster_image_id,
            poster,
            required_version,
            document_version,
        }
    }
}

impl ThreeDEmbedOutcome {
    /// `true` when the document's version predates the format.
    #[must_use]
    pub fn below_required_version(&self) -> bool {
        self.document_version < self.required_version
    }
}
