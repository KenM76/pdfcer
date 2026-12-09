//! Rendered sheets written as an image-only PDF, one page per sheet, for a
//! print route whose only device takes a PDF (request G352).
//!
//! Each page is a `/MediaBox` of the sheet's physical size (ISO 32000-1
//! §7.7.3.3 Table 30, §14.11.2), a content stream `q w 0 0 h x y cm /Im0 Do Q`
//! that maps the image's unit square onto the whole sheet or its placed
//! rectangle (§8.3.4, §8.8 Table 87, §8.9.4; request G353), and one 8-bit
//! image XObject (§8.9.5 Table 89).

use std::collections::BTreeMap;

use pdfcer_core::image_codec::peak::DecodeLimits;
use pdfcer_core::object::{Dict, Name, ObjId, Object};
use pdfcer_core::writer::serialize::write_object;
use pdfcer_core::writer::xref_out::{write_classic_table, write_classic_tail};
use pdfcer_core::writer::{IdentityEncoder, TrailingEol, XrefEntryEol, fileid};
use pdfcer_core::xref::XrefEntry;

use crate::imposition::Rect;

/// One rendered sheet: premultiplied RGBA8, row-major from the top-left
/// (the layout `pdfcer_render` and `tiny_skia` produce), and the physical
/// size it prints at.
///
/// The colour route is chosen at construction: [`Self::rgb`] writes a
/// `/DeviceRGB` image, [`Self::plate`] a `/DeviceGray` one (§8.6.4.2). A
/// plate is marked rather than detected, so a sheet that happens to be
/// neutral grey stays RGB and a plate stays grey whatever its pixels.
///
/// The image fills the sheet unless [`Self::placed`] puts it in a smaller
/// rectangle, leaving the rest of the sheet white.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RasterSheet<'a> {
    rgba: &'a [u8],
    width_px: u32,
    height_px: u32,
    size_pt: (f64, f64),
    plate: bool,
    placement: Option<Rect>,
}

impl<'a> RasterSheet<'a> {
    /// A colour sheet, written as `/DeviceRGB`. `size_pt` is the sheet's
    /// physical width and height in points (1/72 inch), portrait or
    /// landscape as it should print.
    #[must_use]
    pub const fn rgb(rgba: &'a [u8], width_px: u32, height_px: u32, size_pt: (f64, f64)) -> Self {
        Self {
            rgba,
            width_px,
            height_px,
            size_pt,
            plate: false,
            placement: None,
        }
    }

    /// A colour-separation plate, written as `/DeviceGray`. Each pixel's
    /// grey is its darkest channel over white, which is the plate's own grey
    /// for a plate rendered as `R == G == B` (`pdfcer_render::plates`).
    #[must_use]
    pub const fn plate(rgba: &'a [u8], width_px: u32, height_px: u32, size_pt: (f64, f64)) -> Self {
        Self {
            plate: true,
            ..Self::rgb(rgba, width_px, height_px, size_pt)
        }
    }

    /// The same sheet with its image drawn into `image_rect_pt` instead of
    /// filling the sheet; the rest of the sheet is left white. The
    /// rectangle is in points from the sheet's top-left corner, `y`
    /// increasing downwards — a spooler's printable-area offset plus the
    /// page's placement within it. Any part outside the sheet is clipped
    /// by the page's `/MediaBox` (§14.11.2).
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_print::compose::{RasterOptions, RasterSheet, raster_sheets};
    /// use pdfcer_print::imposition::Rect;
    ///
    /// // A 2x2 page bitmap printed 1 inch square, 18 pt in from the
    /// // top-left of a Letter sheet.
    /// let page = vec![0u8; 2 * 2 * 4];
    /// let sheet =
    ///     RasterSheet::rgb(&page, 2, 2, (612.0, 792.0)).placed(Rect::new(18.0, 18.0, 72.0, 72.0));
    /// let pdf = raster_sheets(&[sheet], &RasterOptions::default())?;
    /// assert!(pdf.starts_with(b"%PDF-1.4"));
    /// # Ok::<(), pdfcer_print::compose::RasterSheetsError>(())
    /// ```
    #[must_use]
    pub const fn placed(self, image_rect_pt: Rect) -> Self {
        Self {
            placement: Some(image_rect_pt),
            ..self
        }
    }

    /// Where the image is drawn, in points from the sheet's top-left
    /// corner, `y` down: the whole sheet unless [`Self::placed`] set it.
    #[must_use]
    pub const fn image_rect_pt(&self) -> Rect {
        match self.placement {
            Some(rect) => rect,
            None => Rect::new(0.0, 0.0, self.size_pt.0, self.size_pt.1),
        }
    }

    /// Width in pixels.
    #[must_use]
    pub const fn width_px(&self) -> u32 {
        self.width_px
    }

    /// Height in pixels.
    #[must_use]
    pub const fn height_px(&self) -> u32 {
        self.height_px
    }

    /// Physical width and height in points.
    #[must_use]
    pub const fn size_pt(&self) -> (f64, f64) {
        self.size_pt
    }

    /// Whether the sheet is written as a `/DeviceGray` plate.
    #[must_use]
    pub const fn is_plate(&self) -> bool {
        self.plate
    }

    const fn components(&self) -> u64 {
        if self.plate { 1 } else { 3 }
    }

    fn samples(&self) -> u64 {
        u64::from(self.width_px) * u64::from(self.height_px) * self.components()
    }
}

/// How each sheet's samples are compressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum RasterCompression {
    /// Lossless `/FlateDecode` (§7.4.4). **The default**: a print is judged
    /// on fine lines and small text, which a lossy codec blurs.
    #[default]
    Flate,
    /// Lossy `/DCTDecode` (§7.4.8) at an encoder quality of 1 to 100, for a
    /// smaller file. Each side is limited to 65 535 pixels by JPEG itself.
    Jpeg {
        /// Encoder quality, 1 to 100.
        quality: u8,
    },
}

/// Settings for [`raster_sheets`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct RasterOptions {
    /// How samples are compressed. Default [`RasterCompression::Flate`].
    pub compression: RasterCompression,
    /// `memory_budget` bounds the predicted peak of the whole job (the
    /// finished PDF plus one sheet's working buffers), checked before any
    /// sheet is encoded; `max_pixels`, when set, caps each sheet.
    /// `downstream_bytes_per_pixel` is not used. Default
    /// [`DecodeLimits::default`].
    pub limits: DecodeLimits,
}

impl RasterOptions {
    /// These options with `compression`.
    #[must_use]
    pub const fn with_compression(mut self, compression: RasterCompression) -> Self {
        self.compression = compression;
        self
    }

    /// These options with `limits`.
    #[must_use]
    pub const fn with_limits(mut self, limits: DecodeLimits) -> Self {
        self.limits = limits;
        self
    }
}

/// Why [`raster_sheets`] wrote nothing. `sheet` is the 0-based index into
/// the slice passed in.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum RasterSheetsError {
    /// The slice was empty; a PDF needs at least one page (§7.7.3.2).
    #[error("no sheets to write")]
    NoSheets,
    /// A sheet has no pixels on one axis.
    #[error("sheet {sheet} is {width_px}x{height_px} pixels; both sides must be at least 1")]
    EmptySheet {
        /// The sheet.
        sheet: usize,
        /// Its width in pixels.
        width_px: u32,
        /// Its height in pixels.
        height_px: u32,
    },
    /// The buffer is not `width_px × height_px × 4` bytes.
    #[error("sheet {sheet} has {actual} bytes; {expected} are needed for its size")]
    BufferLength {
        /// The sheet.
        sheet: usize,
        /// `width_px × height_px × 4`.
        expected: u64,
        /// The buffer's length.
        actual: usize,
    },
    /// The physical size is not a positive, finite number of points.
    #[error("sheet {sheet} is {width_pt} x {height_pt} pt; both sides must be positive")]
    BadSize {
        /// The sheet.
        sheet: usize,
        /// Its width in points.
        width_pt: f64,
        /// Its height in points.
        height_pt: f64,
    },
    /// The rectangle given to [`RasterSheet::placed`] is not finite or has
    /// no area.
    #[error(
        "sheet {sheet} places its image at {x}, {y} sized {width} x {height} pt; the size must be positive"
    )]
    BadPlacement {
        /// The sheet.
        sheet: usize,
        /// Left edge, points from the sheet's left.
        x: f64,
        /// Top edge, points from the sheet's top.
        y: f64,
        /// Width in points.
        width: f64,
        /// Height in points.
        height: f64,
    },
    /// A sheet has more pixels than the operator's cap.
    #[error("sheet {sheet} has {pixels} pixels, over the cap of {cap}")]
    TooManyPixels {
        /// The sheet.
        sheet: usize,
        /// Its pixel count.
        pixels: u64,
        /// [`DecodeLimits::max_pixels`].
        cap: u64,
    },
    /// The job would need more memory than the budget allows.
    #[error("writing these sheets needs about {needed} bytes, over the budget of {budget}")]
    OverBudget {
        /// The predicted peak.
        needed: u64,
        /// [`DecodeLimits::memory_budget`].
        budget: u64,
    },
    /// A JPEG quality outside 1 to 100.
    #[error("JPEG quality {0} is outside 1 to 100")]
    JpegQuality(u8),
    /// A side over JPEG's 65 535-pixel limit with [`RasterCompression::Jpeg`].
    #[error("sheet {sheet} is {width_px}x{height_px} pixels; JPEG allows at most 65535 a side")]
    JpegTooLarge {
        /// The sheet.
        sheet: usize,
        /// Its width in pixels.
        width_px: u32,
        /// Its height in pixels.
        height_px: u32,
    },
    /// The file outgrew the 10-digit offsets of a classic cross-reference
    /// table (§7.5.4); possible only with a budget over 9.3 GiB.
    #[error("the PDF reached {bytes} bytes, past what a cross-reference table can address")]
    FileTooLarge {
        /// The file's size when the table was written.
        bytes: u64,
    },
    /// The encoder failed.
    #[error("sheet {sheet} could not be compressed: {detail}")]
    Encode {
        /// The sheet.
        sheet: usize,
        /// The encoder's message.
        detail: String,
    },
}

/// Write `sheets` as a PDF, one page per sheet in order, each page exactly
/// the sheet's physical size with the sheet's image filling it, or filling
/// its [`RasterSheet::placed`] rectangle on an otherwise white page.
///
/// - **Alpha is composited onto white** (premultiplied: `c + 255 − a`)
///   rather than written as an `/SMask`: paper is white, and an image with
///   no soft mask prints the same on every reader and printer.
/// - A [`RasterSheet::plate`] is a one-component `/DeviceGray` image; any
///   other sheet is `/DeviceRGB`. Both are 8 bits per component.
/// - The pixel grid is stretched to its rectangle: a sheet rendered at
///   different horizontal and vertical resolutions still fills it (§8.9.4:
///   the unit square maps onto the `cm` rectangle with no aspect
///   preservation).
///
/// The file is a fresh, unencrypted PDF 1.4 with a classic cross-reference
/// table (§7.5.4) and a content-derived `/ID` (§14.4), so the same sheets
/// give the same bytes.
///
/// # Errors
///
/// Every input is checked before anything is encoded: [`RasterSheetsError`]
/// names the first sheet refused and why. `Encode` is the only error that
/// can arise once encoding starts.
///
/// # Examples
///
/// ```
/// use pdfcer_print::compose::{RasterOptions, RasterSheet, raster_sheets};
///
/// let white = vec![255u8; 2 * 2 * 4];
/// let pdf = raster_sheets(
///     &[RasterSheet::rgb(&white, 2, 2, (612.0, 792.0))],
///     &RasterOptions::default(),
/// )?;
/// assert!(pdf.starts_with(b"%PDF-1.4"));
/// # Ok::<(), pdfcer_print::compose::RasterSheetsError>(())
/// ```
pub fn raster_sheets(
    sheets: &[RasterSheet<'_>],
    options: &RasterOptions,
) -> Result<Vec<u8>, RasterSheetsError> {
    let capacity = check(sheets, options)?;
    let mut out = Vec::with_capacity(capacity);
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets: BTreeMap<u32, XrefEntry> = BTreeMap::new();
    offsets.insert(
        0,
        XrefEntry::Free {
            next_free: 0,
            generation: 65535,
        },
    );
    let kids = (0..sheets.len())
        .map(|i| Object::Reference(ObjId::new(page_num(i), 0)))
        .collect();
    let catalog = dict(&[("Type", name("Catalog")), ("Pages", reference(2))]);
    put(&mut out, &mut offsets, 1, &Object::Dict(catalog));
    put(
        &mut out,
        &mut offsets,
        2,
        &Object::Dict(dict(&[
            ("Type", name("Pages")),
            ("Kids", Object::Array(kids)),
            ("Count", count(sheets.len())),
        ])),
    );
    for (index, sheet) in sheets.iter().enumerate() {
        write_sheet(&mut out, &mut offsets, index, sheet, options.compression)?;
    }
    finish(&mut out, &offsets)?;
    Ok(out)
}

/// Validate every sheet and the budget; the predicted output size on success.
fn check(sheets: &[RasterSheet<'_>], options: &RasterOptions) -> Result<usize, RasterSheetsError> {
    if sheets.is_empty() {
        return Err(RasterSheetsError::NoSheets);
    }
    if let RasterCompression::Jpeg { quality } = options.compression
        && !(1..=100).contains(&quality)
    {
        return Err(RasterSheetsError::JpegQuality(quality));
    }
    let mut output: u64 = 1024;
    let mut working: u64 = 0;
    for (sheet, s) in sheets.iter().enumerate() {
        check_sheet(sheet, s, options)?;
        let samples = s.samples();
        // §7.4.4.1 NOTE 2: deflate grows its input by at most 0.3 % plus a
        // few bytes; JPEG is taken at the same bound.
        output = output.saturating_add(samples + samples / 256 + 1024);
        // One sheet at a time: its samples and the encoder's growable buffer,
        // which may reach twice the encoded size while it doubles.
        working = working.max(samples.saturating_mul(3));
    }
    let needed = output.saturating_add(working);
    let budget = options.limits.memory_budget;
    if needed > budget {
        return Err(RasterSheetsError::OverBudget { needed, budget });
    }
    Ok(usize::try_from(output).unwrap_or(usize::MAX))
}

fn check_sheet(
    sheet: usize,
    s: &RasterSheet<'_>,
    options: &RasterOptions,
) -> Result<(), RasterSheetsError> {
    let (width_px, height_px) = (s.width_px, s.height_px);
    if width_px == 0 || height_px == 0 {
        return Err(RasterSheetsError::EmptySheet {
            sheet,
            width_px,
            height_px,
        });
    }
    let pixels = u64::from(width_px) * u64::from(height_px);
    let expected = pixels * 4;
    if u64::try_from(s.rgba.len()).ok() != Some(expected) {
        return Err(RasterSheetsError::BufferLength {
            sheet,
            expected,
            actual: s.rgba.len(),
        });
    }
    let (width_pt, height_pt) = s.size_pt;
    if !(width_pt.is_finite() && height_pt.is_finite() && width_pt > 0.0 && height_pt > 0.0) {
        return Err(RasterSheetsError::BadSize {
            sheet,
            width_pt,
            height_pt,
        });
    }
    if let Some(r) = s.placement
        && !(r.x.is_finite()
            && r.y.is_finite()
            && r.width.is_finite()
            && r.height.is_finite()
            && r.width > 0.0
            && r.height > 0.0)
    {
        return Err(RasterSheetsError::BadPlacement {
            sheet,
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        });
    }
    if let Some(cap) = options.limits.max_pixels
        && pixels > cap
    {
        return Err(RasterSheetsError::TooManyPixels { sheet, pixels, cap });
    }
    if matches!(options.compression, RasterCompression::Jpeg { .. })
        && (width_px > u32::from(u16::MAX) || height_px > u32::from(u16::MAX))
    {
        return Err(RasterSheetsError::JpegTooLarge {
            sheet,
            width_px,
            height_px,
        });
    }
    Ok(())
}

/// Sheet `index`'s page, content stream and image, numbered from 3.
fn write_sheet(
    out: &mut Vec<u8>,
    offsets: &mut BTreeMap<u32, XrefEntry>,
    index: usize,
    sheet: &RasterSheet<'_>,
    compression: RasterCompression,
) -> Result<(), RasterSheetsError> {
    let page = page_num(index);
    let (w, h) = sheet.size_pt;
    let samples = flatten(sheet);
    let (data, filter) =
        encode(&samples, sheet, compression).map_err(|detail| RasterSheetsError::Encode {
            sheet: index,
            detail,
        })?;
    drop(samples);
    let media = Object::Array(vec![int(0), int(0), Object::Real(w), Object::Real(h)]);
    let xobjects = dict(&[("Im0", reference(page + 2))]);
    let resources = Object::Dict(dict(&[("XObject", Object::Dict(xobjects))]));
    put(
        out,
        offsets,
        page,
        &Object::Dict(dict(&[
            ("Type", name("Page")),
            ("Parent", reference(2)),
            ("MediaBox", media),
            ("Resources", resources),
            ("Contents", reference(page + 1)),
        ])),
    );
    put_stream(
        out,
        offsets,
        page + 1,
        Dict::new(),
        &placement_content(sheet),
    );
    let space = if sheet.plate {
        "DeviceGray"
    } else {
        "DeviceRGB"
    };
    let image = dict(&[
        ("Type", name("XObject")),
        ("Subtype", name("Image")),
        ("Width", int(u64::from(sheet.width_px))),
        ("Height", int(u64::from(sheet.height_px))),
        ("ColorSpace", name(space)),
        ("BitsPerComponent", int(8)),
        ("Filter", name(filter)),
    ]);
    put_stream(out, offsets, page + 2, image, &data);
    Ok(())
}

/// `q a 0 0 d e f cm /Im0 Do Q`: the image's unit square onto its rectangle,
/// converted from top-left/y-down to PDF user space (§8.3.2.3).
fn placement_content(sheet: &RasterSheet<'_>) -> Vec<u8> {
    use pdfcer_core::writer::content::emit_number;
    let r = sheet.image_rect_pt();
    let bottom = sheet.size_pt.1 - r.y - r.height;
    let mut content = Vec::new();
    content.extend_from_slice(b"q ");
    emit_number(&mut content, r.width);
    content.extend_from_slice(b" 0 0 ");
    emit_number(&mut content, r.height);
    content.push(b' ');
    emit_number(&mut content, r.x);
    content.push(b' ');
    emit_number(&mut content, bottom);
    content.extend_from_slice(b" cm /Im0 Do Q\n");
    content
}

/// The sheet over white: three bytes a pixel, or one for a plate.
fn flatten(sheet: &RasterSheet<'_>) -> Vec<u8> {
    let over = |c: u8, a: u8| c.saturating_add(255 - a);
    let pixels = sheet.rgba.as_chunks::<4>().0;
    let mut samples =
        Vec::with_capacity(pixels.len() * usize::from(!sheet.plate) * 2 + pixels.len());
    for &[r, g, b, a] in pixels {
        let (r, g, b) = (over(r, a), over(g, a), over(b, a));
        if sheet.plate {
            samples.push(r.min(g).min(b));
        } else {
            samples.extend_from_slice(&[r, g, b]);
        }
    }
    samples
}

fn encode(
    samples: &[u8],
    sheet: &RasterSheet<'_>,
    compression: RasterCompression,
) -> Result<(Vec<u8>, &'static str), String> {
    match compression {
        RasterCompression::Flate => pdfcer_import::image_import::flate_encode(samples)
            .map(|d| (d, "FlateDecode"))
            .map_err(|e| e.to_string()),
        RasterCompression::Jpeg { quality } => {
            let opts = pdfcer_import::jpeg_write::JpegOptions {
                quality,
                chroma: pdfcer_import::jpeg_write::Chroma::Auto,
                // Baseline: the form every printer's PDF interpreter reads.
                progressive: false,
                optimize_huffman: true,
            };
            let components = if sheet.plate { 1 } else { 3 };
            pdfcer_import::jpeg_write::encode(
                samples,
                sheet.width_px,
                sheet.height_px,
                components,
                opts,
            )
            .map(|d| (d, "DCTDecode"))
        }
    }
}

/// Page `index`'s object number: catalog 1, page tree 2, then three per sheet.
fn page_num(index: usize) -> u32 {
    u32::try_from(index).map_or(u32::MAX, |i| i.saturating_mul(3).saturating_add(3))
}

fn put(out: &mut Vec<u8>, offsets: &mut BTreeMap<u32, XrefEntry>, num: u32, value: &Object) {
    begin(out, offsets, num);
    write_object(out, value, ObjId::new(num, 0), &[], &IdentityEncoder);
    out.extend_from_slice(b"\nendobj\n");
}

/// A stream object (§7.3.8): `dict` plus a direct `/Length` (Table 5), then
/// the data, with the EOL before `endstream` outside the length.
fn put_stream(
    out: &mut Vec<u8>,
    offsets: &mut BTreeMap<u32, XrefEntry>,
    num: u32,
    mut dict: Dict,
    data: &[u8],
) {
    dict.insert(Name::from(b"Length"), count(data.len()));
    begin(out, offsets, num);
    write_object(
        out,
        &Object::Dict(dict),
        ObjId::new(num, 0),
        &[],
        &IdentityEncoder,
    );
    out.extend_from_slice(b"\nstream\n");
    out.extend_from_slice(data);
    out.extend_from_slice(b"\nendstream\nendobj\n");
}

fn begin(out: &mut Vec<u8>, offsets: &mut BTreeMap<u32, XrefEntry>, num: u32) {
    offsets.insert(
        num,
        XrefEntry::InUse {
            offset: u64::try_from(out.len()).unwrap_or(u64::MAX),
            generation: 0,
        },
    );
    out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
}

/// The cross-reference table and trailer, with an `/ID` taken from the body.
fn finish(out: &mut Vec<u8>, offsets: &BTreeMap<u32, XrefEntry>) -> Result<(), RasterSheetsError> {
    let id = fileid::changing_identifier(b"", 0, out);
    let id = Object::String(id.to_vec());
    let size = offsets.keys().next_back().map_or(1, |n| u64::from(*n) + 1);
    let trailer = dict(&[
        ("Size", int(size)),
        ("Root", reference(1)),
        ("ID", Object::Array(vec![id.clone(), id])),
    ]);
    let at = u64::try_from(out.len()).unwrap_or(u64::MAX);
    write_classic_table(out, offsets, XrefEntryEol::SpaceLf)
        .map_err(|_| RasterSheetsError::FileTooLarge { bytes: at })?;
    write_classic_tail(out, &trailer, at, TrailingEol::Lf);
    Ok(())
}

fn dict(entries: &[(&str, Object)]) -> Dict {
    let mut d = Dict::new();
    for (key, value) in entries {
        d.insert(Name::from(key.as_bytes()), value.clone());
    }
    d
}

fn name(n: &str) -> Object {
    Object::Name(Name::from(n.as_bytes()))
}

fn int(v: u64) -> Object {
    Object::Integer(i64::try_from(v).unwrap_or(i64::MAX))
}

fn count(n: usize) -> Object {
    int(u64::try_from(n).unwrap_or(u64::MAX))
}

fn reference(num: u32) -> Object {
    Object::Reference(ObjId::new(num, 0))
}

#[cfg(test)]
mod tests;
