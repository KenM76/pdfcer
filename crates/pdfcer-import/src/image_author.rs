//! The value types of placing an imported image on a page: the request
//! ([`NewImage`], [`ImageFit`]) and what the placement did ([`ImageAuthorOutcome`],
//! [`ImageAuthorDisclosures`]).
//!
//! The page edit that writes the image runs in `pdfcer-core`'s edit session.

use pdfcer_model::PdfVersion;
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree;

use crate::image_import::{ImageCompression, ImportedImage, PdfFeature, RecompressReason};

/// How an image is fitted into the rectangle the operator gave.
///
/// # Why there are exactly two, and why `Contain` is the default
///
/// §8.9.4 is blunt about what PDF itself does: the image is mapped onto the
/// **unit square**, and the `cm` matrix scales that square to whatever size
/// the content stream asks for. The spec's own worked example carries the
/// warning *"if the aspect ratio of the original image … is different from
/// 150:80, the result will be distorted."* There is no aspect preservation
/// anywhere in the format — it is entirely the author's problem.
///
/// So pdfcer has to choose, and the choice is disclosed either way:
///
/// - [`Contain`](Self::Contain) — the image keeps its shape and is centred
///   in the rectangle, so one axis may be smaller than asked. This is the
///   default because a distorted photograph is a defect the operator did
///   not ask for and may not notice on a small placement, while
///   letterboxing is visible immediately and is what every drag-a-picture
///   gesture in every other tool does.
/// - [`Stretch`](Self::Stretch) — the rectangle is honoured exactly. The
///   right answer when the rectangle came from a measurement (fitting a
///   scan to a known paper size, replacing a stamp of fixed extent) rather
///   than from a freehand drag.
///
/// **Both are reachable**, which is the point: whichever pdfcer defaulted
/// to, the operator who meant the other one must be able to say so.
///
/// A third mode — *cover*, filling the rectangle and cropping the overflow —
/// is deliberately absent rather than half-built: it needs a clipping path
/// (`W n`, §8.5.4) around the `Do`, which is a different content-stream
/// shape and a different undo story. It is a scoped-out follow-up, not an
/// oversight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum ImageFit {
    /// Preserve the aspect ratio; centre the image inside the rectangle.
    #[default]
    Contain,
    /// Fill the rectangle exactly, distorting the aspect ratio if needed.
    Stretch,
}

/// An image to be placed on a page by [`EditSession::add_image`].
///
/// # Why this borrows an [`ImportedImage`] instead of taking file bytes
///
/// Placement is the second of two steps, and the split is a rule-4
/// requirement rather than an API preference.
/// [`image_import::import`](crate::image_import::import) is pure: it parses
/// the file, decides every branch, and returns every disclosure — a
/// re-compression, a dropped colour profile, an EXIF rotation, an
/// unverifiable CMYK polarity — **before any document state changes**. A
/// front end can therefore show the operator what is about to happen and
/// let them back out, which a disclosure delivered alongside the finished
/// edit cannot do.
///
/// It also means a single import can be placed on several pages without
/// re-parsing, and that a refusal (an interlaced PNG, a TIFF) is reported
/// without an [`EditSession`] existing at all.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct NewImage<'a> {
    /// 0-based page index the image is placed on.
    pub page_index: usize,
    /// The rectangle, in default user space, the image is fitted into.
    pub rect: page_tree::Rect,
    /// How the image is fitted into [`Self::rect`].
    pub fit: ImageFit,
    /// The parsed image.
    pub image: &'a ImportedImage,
    /// The optional-content group (layer) the image is placed on, or `None`
    /// for no layer (`Pass 358.5`).
    pub layer: Option<ObjId>,
    /// The signature field this image is the hand signature for, or `None`
    /// for an ordinary image. See [`crate::hand_sig`].
    pub hand_signature: Option<String>,
}

impl<'a> NewImage<'a> {
    /// A placement that preserves the image's aspect ratio inside `rect`.
    #[must_use]
    pub const fn new(page_index: usize, rect: page_tree::Rect, image: &'a ImportedImage) -> Self {
        Self {
            page_index,
            rect,
            fit: ImageFit::Contain,
            image,
            layer: None,
            hand_signature: None,
        }
    }

    /// Mark the image as the hand signature for signature field `field`
    /// ([`crate::hand_sig`]): it is written inside a `/pdfc_HandSig`
    /// marked-content sequence that [`EditSession::hand_signatures`] finds
    /// again after save and reopen. The field itself is not touched.
    #[must_use]
    pub fn as_hand_signature(mut self, field: impl Into<String>) -> Self {
        self.hand_signature = Some(field.into());
        self
    }

    /// Place the image on `layer`, an optional-content group registered in
    /// `/OCProperties /OCGs` (`Pass 358.5`).
    #[must_use]
    pub const fn on_layer(mut self, layer: ObjId) -> Self {
        self.layer = Some(layer);
        self
    }

    /// Fill `rect` exactly, distorting the aspect ratio if it differs.
    #[must_use]
    pub const fn stretching(mut self) -> Self {
        self.fit = ImageFit::Stretch;
        self
    }

    /// The resolution this placement implies — **image pixels per inch of
    /// page**, horizontally and vertically.
    ///
    /// Pure, `&self`, no session: the same relationship
    /// [`Self::placed_rect`] has to the placement, and
    /// `preview_group_scale` has to `set_group_scale`. A front end can put
    /// this beside the size spinner that decides it.
    ///
    /// # Why this exists, in the requester's words
    ///
    /// [`ImageAuthorDisclosures::effective_dpi`] reports the same number,
    /// but only on the **outcome** — so an operator learned their logo would
    /// plot soft *after* placing it, and the corrective was undo plus a
    /// second guess at the size. The `pdfcer-gui` session filed this on
    /// 2026-08-19 rather than computing it themselves, and quoted
    /// [`Self::placed_rect`]'s own doc back at me to explain why:
    /// *"re-deriving the arithmetic in the GUI is how a preview and a result
    /// drift apart."*
    ///
    /// **So the important property is not the arithmetic — it is that
    /// [`ImageAuthorDisclosures`] is now computed BY CALLING THIS**, not by
    /// repeating it. A pure preview that a shell trusts and an outcome that
    /// disagrees with it would be the same defect one layer down, and worse
    /// for having been introduced by the request that meant to prevent it.
    /// `03-capabilities.md` §1.6 trap (b) records what that costs: a pane
    /// reading `77.5°` while the `/AP` read `77.47 pt`, from two independent
    /// derivations of one display value.
    ///
    /// # The number, and what a zero means
    ///
    /// `pixels ÷ (points ÷ 72)`, on the **placed** rectangle rather than the
    /// requested one — under [`ImageFit::Contain`] those differ, and the
    /// resolution an operator gets is the one over the area the picture
    /// actually covers.
    ///
    /// A degenerate placement (zero width or height) yields `0.0` on that
    /// axis rather than an infinity. Zero is not a resolution, and it is the
    /// value the outcome has always reported for the same case; a `NaN` or
    /// an `inf` reaching a spinner label is a worse answer than an obviously
    /// impossible one.
    ///
    /// The size used is the **displayed** pixel count, so an EXIF-rotated
    /// photograph is measured by the shape it will appear as — matching
    /// [`Self::placed_rect`], which fits by the same shape.
    #[must_use]
    pub fn effective_dpi(&self) -> (f64, f64) {
        let placed = self.placed_rect();
        let (pw, ph) = (placed.urx - placed.llx, placed.ury - placed.lly);
        let (px_w, px_h) = self.image.display_size_px();
        // Pixels per inch = pixels / (points / 72).
        let dpi_x = if pw > 0.0 {
            f64::from(px_w) * 72.0 / pw
        } else {
            0.0
        };
        let dpi_y = if ph > 0.0 {
            f64::from(px_h) * 72.0 / ph
        } else {
            0.0
        };
        (dpi_x, dpi_y)
    }

    /// Whether [`Self::effective_dpi`] is below **one image pixel per
    /// point** on either axis (72 dpi).
    ///
    /// A stated boundary with a number beside it, not a refusal: a 12 dpi
    /// placement is a legitimate thing to do deliberately, and the
    /// requesting shell asked explicitly for the number rather than a
    /// threshold that stops them.
    ///
    /// 72 is the boundary because below it the page has fewer image pixels
    /// than PDF points, so the placement cannot be sharp at 100 % zoom on
    /// any device — it is a property of the geometry, not a taste.
    #[must_use]
    pub fn below_screen_resolution(&self) -> bool {
        let (x, y) = self.effective_dpi();
        x < 72.0 || y < 72.0
    }

    /// Where the image will actually land — equal to
    /// [`rect`](Self::rect) under [`ImageFit::Stretch`], and the largest
    /// centred sub-rectangle of the same aspect ratio under
    /// [`ImageFit::Contain`].
    ///
    /// Public because a front end drawing a preview must draw the same
    /// rectangle the edit will produce, and re-deriving the arithmetic in
    /// the GUI is how a preview and a result drift apart.
    ///
    /// The aspect ratio used is the **displayed** one — an EXIF-rotated
    /// photograph is fitted by the shape it will appear as, not by the
    /// shape it is stored as, because the stored shape is not on screen
    /// anywhere.
    #[must_use]
    pub fn placed_rect(&self) -> page_tree::Rect {
        let rect = self.rect;
        let (rw, rh) = (rect.urx - rect.llx, rect.ury - rect.lly);
        if self.fit == ImageFit::Stretch {
            return rect;
        }
        let (px_w, px_h) = self.image.display_size_px();
        let (aw, ah) = (f64::from(px_w), f64::from(px_h));
        if aw <= 0.0 || ah <= 0.0 || rw <= 0.0 || rh <= 0.0 {
            return rect;
        }
        let scale = (rw / aw).min(rh / ah);
        let (w, h) = (aw * scale, ah * scale);
        // Centred: half the slack on each side, on whichever axis has any.
        let dx = (rw - w) / 2.0;
        let dy = (rh - h) / 2.0;
        page_tree::Rect {
            llx: rect.llx + dx,
            lly: rect.lly + dy,
            urx: rect.llx + dx + w,
            ury: rect.lly + dy + h,
        }
    }
}

/// What image placement did, and everything about it the operator must be
/// told.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageAuthorOutcome {
    /// The created image XObject's object id.
    pub image_id: ObjId,
    /// The created `/SMask` image's object id, when one was written.
    pub soft_mask_id: Option<ObjId>,
    /// The created content stream that invokes the image.
    pub content_id: ObjId,
    /// The name the image was given in the page's `/Resources` `/XObject`
    /// subdictionary — the operand of the `Do` operator.
    pub resource_name: Vec<u8>,
    /// Where the image actually landed. Equal to the requested rectangle
    /// under [`ImageFit::Stretch`]; a centred sub-rectangle under
    /// [`ImageFit::Contain`].
    pub placed_rect: page_tree::Rect,
    /// Everything about the result the operator cannot see.
    pub disclosures: ImageAuthorDisclosures,
}

/// The disclosures image placement owes the operator (rule 4).
///
/// Every field here is something pdfcer **decided or inferred** and the
/// operator cannot discover by looking at the page: a conversion that
/// happened inside the file, a resolution the placement implies, a feature
/// the document's own version predates, or a capability pdfcer's preview
/// does not yet have. None of them is an error; each is a true statement
/// about a placement that was made exactly as asked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageAuthorDisclosures {
    /// [`ImageFit::Contain`] shrank one axis, so the image does not fill the
    /// requested rectangle.
    pub letterboxed: bool,
    /// [`ImageFit::Stretch`] changed the aspect ratio — the image is
    /// distorted, as asked.
    pub aspect_distorted: bool,
    /// The resolution the placement implies: image pixels per inch of page,
    /// horizontally and vertically.
    ///
    /// Not a warning — a number. An operator dragging a 4000-pixel photo
    /// into a 2-inch box gets 2000 dpi (wasted bytes) and one dragging a
    /// 100-pixel logo across a page gets 12 (visibly soft), and neither is
    /// visible on screen at editing zoom.
    pub effective_dpi: (f64, f64),
    /// The effective resolution is below 72 dpi — coarser than one image
    /// pixel per point, so the image is being enlarged past its own
    /// resolution and will look soft in print.
    pub below_screen_resolution: bool,
    /// pdfcer decoded and re-compressed the source rather than embedding its
    /// bytes, for this reason. `None` means the source bytes are in the
    /// document unchanged.
    pub recompressed: Option<RecompressReason>,
    /// The compression policy the caller asked for.
    pub requested_compression: ImageCompression,
    /// The compression policy that actually ran.
    ///
    /// Reported beside the requested one, not instead of it, because the two
    /// legitimately differ — a BMP asked to pass through has no compressed
    /// bytes to keep, and a PNG asked to be stored losslessly already was.
    /// *"I chose passthrough and got a re-encode"* must not be a thing an
    /// operator discovers by diffing bytes.
    pub applied_compression: ImageCompression,
    /// A LOSSY source was decoded and stored losslessly at the operator's
    /// request. See
    /// [`ImportNotes::lossless_from_lossy`](crate::image_import::ImportNotes::lossless_from_lossy)
    /// — the short version is that it recovers nothing and costs a great
    /// deal of size, and someone who chose it expecting a better picture
    /// needs telling.
    pub lossless_from_lossy: bool,
    /// An **already-lossy** source was re-encoded as JPEG, so the DCT ran a
    /// second time over artefacts the first one left. See
    /// [`ImportNotes::jpeg_from_lossy`](crate::image_import::ImportNotes::jpeg_from_lossy)
    /// — the damage compounds, is invisible at editing zoom, and is not
    /// recoverable by raising the quality.
    pub jpeg_from_lossy: bool,
    /// The quality the JPEG encoder ran at, when one ran.
    pub jpeg_quality: Option<u8>,
    /// Bytes of the source image **file**.
    ///
    /// Paired with [`Self::stored_bytes`] so the size effect of a
    /// compression policy is a number the operator can read, not a diff they
    /// have to run. Counts the whole container (EXIF, ancillary chunks),
    /// which is why a *verbatim* passthrough can still shrink.
    pub source_bytes: usize,
    /// Bytes of the image stream(s) actually written — the image XObject's
    /// payload plus its `/SMask`'s, if any.
    pub stored_bytes: usize,
    /// An `/SMask` was written for the image's transparency.
    pub soft_mask_written: bool,
    /// **RETIRED — always `false`.** Kept as a field, not deleted, because
    /// removing it from a `#[non_exhaustive]` public struct would break
    /// every caller that names it, and the honest value is now simply "no".
    ///
    /// It meant *"pdfcer's own renderer does not composite transparency yet"*,
    /// and it was true: `pdfcer-render` recognised `/SMask` and `/Mask`,
    /// counted them, and painted the base image fully opaque — so a
    /// correctly-transparent PNG looked right in Acrobat and solid here.
    ///
    /// The transparency Pass closed that. **Both mechanisms this placement
    /// can write are now composited**: `/SMask` (including 8- and 16-bit,
    /// mismatched dimensions, and over an `Indexed` base) and colour-key
    /// `/Mask`. So there is nothing left for this to warn about, and a
    /// warning that fires when nothing is wrong trains an operator to
    /// discount the channel it arrives on.
    ///
    /// ⚠ **Three transparency cases remain unpreviewed, and none is
    /// reachable from `add_image`** — which is why they do not keep this
    /// field alive: the ExtGState soft-mask *dictionary* (§11.6.5.2, needs
    /// transparency groups), constant alpha `/ca` and `/CA` (§11.6.4, not
    /// modelled in the graphics state at all — the largest remaining gap,
    /// and it affects any document using `gs`), and JPX `/SMaskInData 2`
    /// (a decoder gap, not a spec one). Named here so they are a known
    /// remainder rather than something rediscovered as a regression.
    pub transparency_not_previewed: bool,
    /// A colour-key `/Mask` was written from a single transparent colour.
    pub colour_key_mask_written: bool,
    /// The source carried embedded colour-management data that pdfcer did
    /// not carry over; the image is in a device colour space and colours may
    /// shift. See
    /// [`ImportNotes::colour_profile_dropped`](crate::image_import::ImportNotes::colour_profile_dropped).
    pub colour_profile_dropped: bool,
    /// R30: a four-component JPEG whose polarity nothing in the file
    /// declares. Passed through unchanged (R29) and named.
    pub cmyk_polarity_unverifiable: bool,
    /// The JPEG is progressive — legal from PDF 1.3, but §7.4.8 NOTE 5 says
    /// it decodes slower and uses more memory inside a PDF.
    pub progressive_jpeg: bool,
    /// An EXIF orientation was applied to the placement matrix rather than
    /// to the pixels.
    pub exif_orientation_applied: Option<u8>,
    /// A 32-bit BMP's fourth byte per pixel was ignored (it is padding, not
    /// alpha).
    pub bmp_fourth_byte_ignored: bool,
    /// A BMP pixel offset pointing inside the headers, or at their end ahead
    /// of a colour table or masks, was replaced by a computed one, `(declared, used)`. See
    /// [`ImportNotes::bmp_pixel_offset_repaired`](crate::image_import::ImportNotes::bmp_pixel_offset_repaired).
    pub bmp_pixel_offset_repaired: Option<(u32, u32)>,
    /// The image uses a feature newer than the document's declared version,
    /// with the document's version alongside.
    ///
    /// pdfcer does **not** rewrite `%PDF-x.y` to accommodate it: that is a
    /// structural change to a file the operator only asked to add a picture
    /// to, and every real producer leaves the header alone. Readers are
    /// overwhelmingly version-tolerant, so the image will almost certainly
    /// display — but "almost certainly" is exactly the kind of thing an
    /// operator is entitled to be told rather than to discover.
    pub version_ahead_of_document: Option<(PdfFeature, PdfVersion)>,
    /// The document carries `/StructTreeRoot` (§14.7, Tagged PDF) and the
    /// new image is **not** in its structure tree, so it has no alternate
    /// text and assistive technology cannot describe it.
    ///
    /// The same posture form-field creation takes, and for the same reason:
    /// pdfcer has no structure-tree writer, and a half-written tag tree
    /// claims a completeness the document does not have. An image is the
    /// case where this bites hardest — a picture with no `/Alt` is the
    /// canonical accessibility failure — so it is stated rather than
    /// implied.
    pub tagged_document: bool,
    /// Pages after the first that a multi-page TIFF carried and pdfcer did
    /// not place. See
    /// [`ImportNotes::tiff_pages_ignored`](crate::image_import::ImportNotes::tiff_pages_ignored).
    pub tiff_pages_ignored: u32,
    /// Animation frames after the first that a GIF carried and pdfcer did
    /// not place. See
    /// [`ImportNotes::gif_frames_ignored`](crate::image_import::ImportNotes::gif_frames_ignored).
    pub gif_frames_ignored: u32,
    /// A TIFF's premultiplied colour was un-premultiplied for the `/SMask`,
    /// lossy in the low-alpha tail. See
    /// [`ImportNotes::tiff_associated_alpha_unpremultiplied`](crate::image_import::ImportNotes::tiff_associated_alpha_unpremultiplied).
    pub tiff_associated_alpha_unpremultiplied: bool,
    /// A `WhiteIsZero` TIFF was complemented into `/DeviceGray` polarity. See
    /// [`ImportNotes::tiff_white_is_zero_inverted`](crate::image_import::ImportNotes::tiff_white_is_zero_inverted).
    pub tiff_white_is_zero_inverted: bool,
    /// Unspecified TIFF extra samples dropped rather than read as opacity.
    /// See
    /// [`ImportNotes::tiff_extra_samples_dropped`](crate::image_import::ImportNotes::tiff_extra_samples_dropped).
    pub tiff_extra_samples_dropped: u32,
    /// A TIFF palette whose values all fit 0–255 was read as 8-bit. See
    /// [`ImportNotes::tiff_palette_assumed_8bit`](crate::image_import::ImportNotes::tiff_palette_assumed_8bit).
    pub tiff_palette_assumed_8bit: bool,
}

impl ImageAuthorDisclosures {
    /// Whether anything at all needs saying.
    ///
    /// A front end that shows disclosures only when there are any needs one
    /// question to ask, not fourteen — and a fifteenth field added later
    /// must not silently fall out of that question, which is why this lives
    /// beside the struct rather than in each caller.
    #[must_use]
    pub fn any(&self) -> bool {
        self.letterboxed
            || self.aspect_distorted
            || self.below_screen_resolution
            || self.recompressed.is_some()
            || self.requested_compression != self.applied_compression
            || self.lossless_from_lossy
            || self.jpeg_from_lossy
            || self.soft_mask_written
            || self.colour_key_mask_written
            || self.colour_profile_dropped
            || self.cmyk_polarity_unverifiable
            || self.progressive_jpeg
            || self.exif_orientation_applied.is_some()
            || self.bmp_fourth_byte_ignored
            || self.bmp_pixel_offset_repaired.is_some()
            || self.version_ahead_of_document.is_some()
            || self.tagged_document
            || self.tiff_pages_ignored > 0
            || self.gif_frames_ignored > 0
            || self.tiff_associated_alpha_unpremultiplied
            || self.tiff_white_is_zero_inverted
            || self.tiff_extra_samples_dropped > 0
            || self.tiff_palette_assumed_8bit
    }
}
