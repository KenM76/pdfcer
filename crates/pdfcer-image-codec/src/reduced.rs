//! Reduced-size decode of an image whose full decode is over the memory
//! budget: [`decode_image_reduced`].
//!
//! An uncoded image (ISO 32000-2 §8.9.5: `height` rows of
//! `ceil(width * components * bits / 8)` bytes) is read a row at a time
//! through [`pdfcer_model::filters::RowReader`] and folded into its reduced
//! samples as the rows arrive, so memory follows the reduced size. A
//! `JPXDecode` image is decoded at a lower resolution level of its own
//! wavelet pyramid.

use pdfcer_model::filters::{self, RowReader};
use pdfcer_model::object::Dict;
use pdfcer_model::view::DocumentView;

use crate::peak::{bits_per_component, dim, sample_components};
use crate::{CodecColorModel, CodecNotes, CodedImage, DecodeOptions, ImageCodecError};

/// The box of source samples one reduced sample stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reduction {
    /// Source columns per reduced column, at least 1.
    pub x: u32,
    /// Source rows per reduced row, at least 1.
    pub y: u32,
    /// Average the box (8- and 16-bit samples only) rather than take its
    /// centre sample. `false` for samples that are not intensities: palette
    /// indices, and samples a colour-key mask compares.
    pub average: bool,
}

/// Decode `dict`/`raw` at `1/reduction` of its declared size.
///
/// The result has `ceil(width / x)` by `ceil(height / y)` samples for an
/// uncoded image. A `JPXDecode` image comes back at the largest resolution
/// level no smaller than that, so its [`CodedImage::width`] and
/// [`CodedImage::height`] are what say how far it was reduced.
///
/// `Ok(None)` when the chain cannot be decoded at a reduced size: a
/// terminal codec other than `JPXDecode`, a last byte filter with no
/// incremental decoder, or geometry the dictionary does not give.
///
/// # Errors
///
/// [`ImageCodecError::LimitExceeded`] when even the reduced decode is over
/// `options.limits`; otherwise as [`crate::decode_image_view_cancellable`].
pub fn decode_image_reduced(
    doc: &DocumentView<'_>,
    dict: &Dict,
    raw: &[u8],
    inline: bool,
    options: DecodeOptions,
    reduction: Reduction,
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<CodedImage>, ImageCodecError> {
    let names = filters::filter_names(dict)?;
    match crate::chain_codec(&names, inline)? {
        None => uncoded(doc, dict, raw, &names, &options, reduction, cancelled),
        #[cfg(feature = "jpx")]
        Some(crate::Codec::Jpx) => {
            let mut filter_notes = filters::FilterNotes::default();
            let data = filters::decode_prefix_polled(
                dict,
                raw,
                names.len() - 1,
                &mut filter_notes,
                cancelled,
            )?;
            let mut notes = CodecNotes::default();
            let target = target_size(doc, dict, reduction);
            let limits = &options.limits;
            let coded = crate::jpx::decode(doc, &data, dict, limits, &mut notes, target)?;
            let pixels = u64::from(coded.width) * u64::from(coded.height);
            let held = (coded.samples.len() as u64)
                .saturating_add(pixels.saturating_mul(limits.downstream_bytes_per_pixel));
            crate::limits::admit(limits, held)?;
            Ok(Some(coded))
        }
        Some(_) => Ok(None),
    }
}

/// The reduced size a `reduction` of the dictionary's geometry asks for.
#[cfg(feature = "jpx")]
fn target_size(doc: &DocumentView<'_>, dict: &Dict, r: Reduction) -> Option<(u32, u32)> {
    let side = |key: &[u8], short: &[u8], by: u32| -> Option<u32> {
        let n = dim(doc, dict, key, short)?;
        u32::try_from(n.div_ceil(u64::from(by.max(1)))).ok()
    };
    Some((side(b"Width", b"W", r.x)?, side(b"Height", b"H", r.y)?))
}

/// Declared geometry of an uncoded image and of its reduction.
struct Shape {
    width: usize,
    components: usize,
    bits: usize,
    row_len: usize,
    out_width: usize,
    out_height: usize,
    out_row: usize,
}

impl Shape {
    fn new(doc: &DocumentView<'_>, dict: &Dict, r: Reduction) -> Option<Self> {
        let size = |v: u64| usize::try_from(v).ok();
        let width = size(dim(doc, dict, b"Width", b"W")?)?;
        let height = size(dim(doc, dict, b"Height", b"H")?)?;
        let components = size(sample_components(doc, dict)?)?;
        let bits = size(bits_per_component(doc, dict)?)?;
        if width == 0 || height == 0 || components == 0 || !matches!(bits, 1 | 2 | 4 | 8 | 16) {
            return None;
        }
        let row = |w: usize| Some(w.checked_mul(components)?.checked_mul(bits)?.div_ceil(8));
        let out_width = width.div_ceil(r.x.max(1) as usize);
        Some(Self {
            width,
            components,
            bits,
            row_len: row(width)?,
            out_width,
            out_height: height.div_ceil(r.y.max(1) as usize),
            out_row: row(out_width)?,
        })
    }

    /// Bytes the reduced decode holds at once, the caller's texels included.
    fn needed(&self, downstream: u64) -> u64 {
        let n = |v: usize| u64::try_from(v).unwrap_or(u64::MAX);
        let pixels = n(self.out_width).saturating_mul(n(self.out_height));
        n(self.out_row)
            .saturating_mul(n(self.out_height))
            .saturating_add(pixels.saturating_mul(downstream))
            .saturating_add(n(self.row_len).saturating_mul(3))
            .saturating_add(n(self.out_width).saturating_mul(n(self.components) * 8))
    }
}

fn uncoded(
    doc: &DocumentView<'_>,
    dict: &Dict,
    raw: &[u8],
    names: &[Vec<u8>],
    options: &DecodeOptions,
    r: Reduction,
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<CodedImage>, ImageCodecError> {
    let Some(shape) = Shape::new(doc, dict, r) else {
        return Ok(None);
    };
    if let Some(expected) = crate::stream_bound::expected_len(doc, dict) {
        crate::stream_bound::check(names, raw, expected)?;
    }
    crate::limits::admit(
        &options.limits,
        shape.needed(options.limits.downstream_bytes_per_pixel),
    )?;
    let Some(mut reader) = RowReader::new(dict, raw)? else {
        return Ok(None);
    };
    let out_len = shape.out_row.saturating_mul(shape.out_height);
    let mut out = crate::zeroed_polled(out_len, cancelled)?;
    let mut row = crate::zeroed_polled(shape.row_len, cancelled)?;
    let average = r.average && shape.bits >= 8;
    let mut sums = vec![0u64; shape.out_width * shape.components];
    let (step_x, step_y) = (r.x.max(1) as usize, r.y.max(1) as usize);
    let height = usize::try_from(dim(doc, dict, b"Height", b"H").unwrap_or(0)).unwrap_or(0);
    let mut whole_rows = 0;
    'bands: for (band, out_row) in out.chunks_exact_mut(shape.out_row.max(1)).enumerate() {
        let rows = step_y.min(height - band * step_y);
        sums.fill(0);
        for j in 0..rows {
            if cancelled() {
                return Err(ImageCodecError::Cancelled);
            }
            if reader.read(&mut row)? < row.len() {
                break 'bands;
            }
            if average {
                add_row(&row, &shape, step_x, &mut sums);
            } else if j == rows / 2 {
                pick_row(&row, &shape, step_x, out_row);
            }
        }
        if average {
            emit_average(&sums, &shape, step_x, rows, out_row);
        }
        whole_rows = band + 1;
    }
    // A stream that ends early gives the rows it holds; the short sample
    // buffer is what tells the caller the image is truncated.
    out.truncate(whole_rows * shape.out_row);
    Ok(Some(reduced_image(&shape, out)))
}

fn reduced_image(shape: &Shape, samples: Vec<u8>) -> CodedImage {
    CodedImage {
        samples,
        codec: None,
        width: u32::try_from(shape.out_width).unwrap_or(0),
        height: u32::try_from(shape.out_height).unwrap_or(0),
        components: 0,
        bits_per_component: u8::try_from(shape.bits).unwrap_or(0),
        color_model: CodecColorModel::Unspecified,
        icc_profile: None,
        embedded_alpha: None,
        notes: CodecNotes::default(),
    }
}

/// Add one source row's 8- or 16-bit samples into the per-column sums.
fn add_row(row: &[u8], shape: &Shape, step_x: usize, sums: &mut [u64]) {
    let nc = shape.components;
    let bytes = shape.bits / 8;
    let boxes = row.chunks(step_x * nc * bytes);
    for (src, sum) in boxes.zip(sums.chunks_exact_mut(nc)) {
        if bytes == 1 {
            for px in src.chunks_exact(nc) {
                for (s, &v) in sum.iter_mut().zip(px) {
                    *s += u64::from(v);
                }
            }
        } else {
            for px in src.chunks_exact(nc * 2) {
                for (s, v) in sum.iter_mut().zip(px.as_chunks::<2>().0) {
                    *s += u64::from(u16::from_be_bytes(*v));
                }
            }
        }
    }
}

/// Write the rounded mean of each box of `rows` source rows.
fn emit_average(sums: &[u64], shape: &Shape, step_x: usize, rows: usize, out_row: &mut [u8]) {
    let nc = shape.components;
    let bytes = shape.bits / 8;
    for (ox, sum) in sums.chunks_exact(nc).enumerate() {
        let cols = step_x.min(shape.width - ox * step_x);
        let count = (cols * rows).max(1) as u64;
        for (c, &s) in sum.iter().enumerate() {
            let mean = (s + count / 2) / count;
            let at = (ox * nc + c) * bytes;
            if bytes == 1 {
                if let Some(o) = out_row.get_mut(at) {
                    *o = mean as u8;
                }
            } else if let Some(o) = out_row.get_mut(at..at + 2) {
                o.copy_from_slice(&(mean as u16).to_be_bytes());
            }
        }
    }
}

/// Copy the centre sample of each box of one source row, at any bit depth.
fn pick_row(row: &[u8], shape: &Shape, step_x: usize, out_row: &mut [u8]) {
    let (nc, bits) = (shape.components, shape.bits);
    for ox in 0..shape.out_width {
        let sx = (ox * step_x + step_x / 2).min(shape.width - 1);
        for c in 0..nc {
            let (from, to) = ((sx * nc + c) * bits, (ox * nc + c) * bits);
            if bits >= 8 {
                let n = bits / 8;
                if let (Some(d), Some(s)) = (
                    out_row.get_mut(to / 8..to / 8 + n),
                    row.get(from / 8..from / 8 + n),
                ) {
                    d.copy_from_slice(s);
                }
            } else {
                let mask = (1u8 << bits) - 1;
                let v = row
                    .get(from / 8)
                    .map_or(0, |b| (b >> (8 - bits - from % 8)) & mask);
                if let Some(o) = out_row.get_mut(to / 8) {
                    *o |= v << (8 - bits - to % 8);
                }
            }
        }
    }
}
