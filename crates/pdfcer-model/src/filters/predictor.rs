//! # Predictor functions (ISO 32000-1 §7.4.4.4; RFC 2083 §6; TIFF 6.0 §14)
//!
//! Un-prediction stage for LZW/Flate-decoded data. Spec source:
//! `filter__predictors.md` in the PDF-spec RAG — which sources the PNG
//! formulas from RFC 2083 §6.2–6.6 (ISO 32000-1 cites but does not
//! reproduce them) and TIFF Predictor 2 from TIFF 6.0 §14 (including
//! the sub-byte expand→difference→repack rule).
//!
//! ## The decoder rule that shapes this API (§7.4.4.4 Table 10)
//!
//! For decoding, **`Predictor` values 10–15 are all identical**: they
//! mean "PNG prediction; the per-row algorithm tag byte in the data is
//! authoritative." Implementations that dispatch on the exact value
//! (applying one fixed algorithm to every row) are wrong for
//! `Predictor 15` and, strictly, for all of 10–14. pdfcer branches on
//! `>= 10` only and reads each row's tag.
//!
//! ## Row arithmetic (`filter__predictors.md`)
//!
//! ```text
//! bits_per_sample = Colors × BitsPerComponent
//! row_data_bytes  = ceil(Columns × bits_per_sample / 8)   (rows are byte-padded)
//! bpp             = max(1, ceil(bits_per_sample / 8))     (PNG left-neighbor distance, BYTES)
//! png_row_bytes   = 1 + row_data_bytes                    (the tag byte)
//! ```
//!
//! Data whose length is not a whole number of rows is refused
//! ([`FilterError::RaggedRows`]) — wrong parameters or truncation,
//! never silently trimmed (fail-clean, see `super`).
//!
//! ## The two classic implementation bugs, pinned by tests here
//!
//! - **Average's inner sum is NOT modulo 256** (RFC 2083 §6.4):
//!   `left + prior` can reach 510 and must be computed wide before the
//!   floor-divide; only the final add to the filtered byte wraps.
//! - **Paeth's tie-break order (a, then b, then c) is normative**
//!   (RFC 2083 §6.6 pseudocode, reproduced exactly below): a different
//!   order yields subtly wrong pixels on only some inputs.

use super::FilterError;
use crate::object::Dict;

/// Validated predictor parameters (Table 8 with defaults applied).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Params {
    /// Table 10 value. Guaranteed `2` or `10..=15` here (1 = "no
    /// prediction" never constructs a `Params`; 3–9 and >15 are
    /// refused as undefined).
    pub predictor: u8,
    /// Interleaved color components per sample (≥ 1; may exceed 4 in
    /// PDF 1.3+ — not hardcoded).
    pub colors: u32,
    /// Bits per component: 1, 2, 4, 8, or 16.
    pub bits_per_component: u32,
    /// Samples per row (≥ 1).
    pub columns: u32,
}

impl Params {
    /// Read `Predictor`/`Colors`/`BitsPerComponent`/`Columns` from a
    /// `DecodeParms` dictionary (Table 8 defaults: 1/1/8/1).
    /// Returns `Ok(None)` when no prediction applies (absent parms or
    /// `Predictor` ≤ 1 — including the "producer set `/Columns` with
    /// no `/Predictor`" case, whose parameters are meaningless and
    /// ignored per the RAG's gotcha).
    ///
    /// # Errors
    ///
    /// [`FilterError::BadParams`] for undefined `Predictor` values
    /// (3–9, >15), zero `Colors`/`Columns`, or a `BitsPerComponent`
    /// outside {1, 2, 4, 8, 16}.
    pub fn from_dict(parms: Option<&Dict>) -> Result<Option<Self>, FilterError> {
        let Some(d) = parms else { return Ok(None) };
        let int = |key: &[u8], default: i64| -> i64 {
            d.get(key)
                .and_then(crate::object::Object::as_int)
                .unwrap_or(default)
        };
        let predictor = int(b"Predictor", 1);
        if predictor <= 1 {
            return Ok(None);
        }
        let Ok(predictor) = u8::try_from(predictor) else {
            return Err(FilterError::BadParams("Predictor out of range"));
        };
        if predictor != 2 && !(10..=15).contains(&predictor) {
            return Err(FilterError::BadParams(
                "Predictor must be 1, 2, or 10..=15 (Table 10)",
            ));
        }
        let colors = u32::try_from(int(b"Colors", 1))
            .ok()
            .filter(|&c| c >= 1)
            .ok_or(FilterError::BadParams("Colors must be >= 1"))?;
        let bits_per_component = u32::try_from(int(b"BitsPerComponent", 8))
            .ok()
            .filter(|b| matches!(b, 1 | 2 | 4 | 8 | 16))
            .ok_or(FilterError::BadParams(
                "BitsPerComponent must be 1, 2, 4, 8, or 16",
            ))?;
        let columns = u32::try_from(int(b"Columns", 1))
            .ok()
            .filter(|&c| c >= 1)
            .ok_or(FilterError::BadParams("Columns must be >= 1"))?;
        Ok(Some(Self {
            predictor,
            colors,
            bits_per_component,
            columns,
        }))
    }

    /// `row_data_bytes` (module docs) — the byte-padded row length,
    /// EXCLUDING any PNG tag byte.
    pub(super) fn row_data_bytes(self) -> usize {
        let bits = self.columns as u64 * self.colors as u64 * self.bits_per_component as u64;
        usize::try_from(bits.div_ceil(8)).unwrap_or(usize::MAX)
    }

    /// `bpp` — the PNG left-neighbor distance in whole bytes,
    /// `max(1, ceil(bits_per_sample / 8))` (RFC 2083 §6.1).
    pub(super) fn bpp(self) -> usize {
        let bits = self.colors as u64 * self.bits_per_component as u64;
        usize::try_from(bits.div_ceil(8).max(1)).unwrap_or(usize::MAX)
    }
}

/// Un-predict `data` in place (consumed and returned) according to
/// `params`.
///
/// # Errors
///
/// [`FilterError::RaggedRows`] if the length isn't a whole number of
/// rows; [`FilterError::UnknownPngTag`] for a PNG row tag outside 0–4.
pub fn unpredict(data: Vec<u8>, params: &Params) -> Result<Vec<u8>, FilterError> {
    unpredict_polled(data, params, &super::never_cancelled)
}

/// [`unpredict`], asking `cancelled` once per row
/// ([`super::decode_stream_cancellable`]).
pub(super) fn unpredict_polled(
    data: Vec<u8>,
    params: &Params,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, FilterError> {
    if params.predictor >= 10 {
        unpredict_png(data, params, cancelled)
    } else {
        unpredict_tiff(data, params, cancelled)
    }
}

/// [`FilterError::Cancelled`] once `cancelled` answers `true`.
fn poll(cancelled: &dyn Fn() -> bool) -> Result<(), FilterError> {
    if cancelled() {
        Err(FilterError::Cancelled)
    } else {
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// PNG group (RFC 2083 §6, decode direction)
// ---------------------------------------------------------------------------

/// Reconstruct PNG-predicted rows. Input rows are
/// `tag + row_data_bytes`; output rows drop the tag. `Prior` of the
/// first row is all zeros; `Raw(x < 0)` is 0 (RFC 2083 §6.1 boundary
/// rules).
fn unpredict_png(
    data: Vec<u8>,
    params: &Params,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, FilterError> {
    let row_len = params.row_data_bytes();
    let png_row = row_len
        .checked_add(1)
        .ok_or(FilterError::BadParams("row length overflow"))?;
    if row_len == 0 || !data.len().is_multiple_of(png_row) {
        return Err(FilterError::RaggedRows);
    }
    let bpp = params.bpp();

    let mut out: Vec<u8> = Vec::with_capacity(data.len() / png_row * row_len);
    let first_prior: Vec<u8> = vec![0; row_len];

    for chunk in data.chunks_exact(png_row) {
        poll(cancelled)?;
        let (tag, filt) = chunk.split_first().ok_or(FilterError::RaggedRows)?;
        let start = out.len();
        out.extend_from_slice(filt);
        let (done, row) = out.split_at_mut(start);
        let prior = start
            .checked_sub(row_len)
            .and_then(|at| done.get(at..))
            .unwrap_or(&first_prior);
        unfilter_png_row(*tag, row, prior, bpp)?;
    }
    Ok(out)
}

/// Reverses one PNG row filter in place (RFC 2083 §6), `prior` being the
/// previous decoded row.
pub(super) fn unfilter_png_row(
    tag: u8,
    row: &mut [u8],
    prior: &[u8],
    bpp: usize,
) -> Result<(), FilterError> {
    match tag {
        0 => {} // None: Raw(x) = Filt(x)
        // Sub: Raw(x) = Filt(x) + Raw(x − bpp)
        1 => reconstruct(row, prior, bpp, |left, _, _| left),
        2 => {
            // Up: Raw(x) = Filt(x) + Prior(x)
            for (v, &p) in row.iter_mut().zip(prior.iter()) {
                *v = v.wrapping_add(p);
            }
        }
        // Average: inner sum computed WIDE, not mod 256
        // (module docs / RFC 2083 §6.4).
        3 => reconstruct(row, prior, bpp, |left, above, _| {
            ((u16::from(left) + u16::from(above)) / 2) as u8
        }),
        // Paeth: Raw(x) = Filt(x) + Paeth(left, above, upper-left)
        4 => reconstruct(row, prior, bpp, paeth_predictor),
        t => return Err(FilterError::UnknownPngTag(t)),
    }
    Ok(())
}

/// `Raw(x) = Filt(x) + predict(Raw(x − bpp), Prior(x), Prior(x − bpp))` over
/// one row, both left-hand terms being 0 where `x < bpp`.
fn reconstruct(row: &mut [u8], prior: &[u8], bpp: usize, predict: impl Fn(u8, u8, u8) -> u8) {
    let whole_pixels = row.len().is_multiple_of(bpp.max(1));
    match bpp {
        1 if whole_pixels => reconstruct_pixels::<1>(row, prior, predict),
        2 if whole_pixels => reconstruct_pixels::<2>(row, prior, predict),
        3 if whole_pixels => reconstruct_pixels::<3>(row, prior, predict),
        4 if whole_pixels => reconstruct_pixels::<4>(row, prior, predict),
        _ => reconstruct_bytes(row, prior, bpp, predict),
    }
}

/// [`reconstruct`] for a row of whole `N`-byte pixels: the left and
/// upper-left pixels are carried in locals instead of re-read from the rows.
fn reconstruct_pixels<const N: usize>(
    row: &mut [u8],
    prior: &[u8],
    predict: impl Fn(u8, u8, u8) -> u8,
) {
    let (mut left, mut upleft) = ([0u8; N], [0u8; N]);
    let pixels = row.as_chunks_mut::<N>().0.iter_mut();
    for (pixel, above) in pixels.zip(prior.as_chunks::<N>().0) {
        let terms = above.iter().zip(&left).zip(&upleft);
        for (v, ((&b, &a), &c)) in pixel.iter_mut().zip(terms) {
            *v = v.wrapping_add(predict(a, b, c));
        }
        left = *pixel;
        upleft = *above;
    }
}

/// [`reconstruct`] for any `bpp` and any row length.
fn reconstruct_bytes(row: &mut [u8], prior: &[u8], bpp: usize, predict: impl Fn(u8, u8, u8) -> u8) {
    let cells = std::cell::Cell::from_mut(row).as_slice_of_cells();
    for (v, &above) in cells.iter().zip(prior).take(bpp) {
        v.set(v.get().wrapping_add(predict(0, above, 0)));
    }
    let behind = cells.iter().zip(prior);
    for ((v, &above), (left, &upleft)) in cells.iter().zip(prior).skip(bpp).zip(behind) {
        v.set(v.get().wrapping_add(predict(left.get(), above, upleft)));
    }
}

/// RFC 2083 §6.6 `PaethPredictor`, transcribed exactly — including the
/// normative tie-break order (a, then b, then c). `p`/`pa`/`pb`/`pc`
/// are signed (i16), never u8 (module docs).
fn paeth_predictor(a: u8, b: u8, c: u8) -> u8 {
    let (a, b, c) = (i16::from(a), i16::from(b), i16::from(c));
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)] // a/b/c originated as u8
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

/// PNG-predict `data` (whole unpadded-row samples, rows byte-padded to
/// `row_data_bytes`) for writing under `/Predictor 15`: each output row is
/// a tag byte and that row filtered by whichever of the five RFC 2083 §6
/// filters gives the smallest sum of the filtered bytes read as signed
/// (the RFC 2083 §9.6 heuristic). The inverse of [`unpredict`] for any
/// `params.predictor` in 10 to 15.
///
/// # Errors
///
/// [`FilterError::RaggedRows`] if the length isn't a whole number of rows.
pub fn predict_png(data: &[u8], params: &Params) -> Result<Vec<u8>, FilterError> {
    let row_len = params.row_data_bytes();
    if row_len == 0 || !data.len().is_multiple_of(row_len) {
        return Err(FilterError::RaggedRows);
    }
    let bpp = params.bpp();
    let zero = vec![0u8; row_len];
    let mut out = Vec::with_capacity(data.len() + data.len() / row_len);
    let mut prior: &[u8] = &zero;
    let mut best = vec![0u8; row_len];
    let mut trial = vec![0u8; row_len];
    for row in data.chunks_exact(row_len) {
        let mut best_tag = 0u8;
        let mut best_cost = u64::MAX;
        for tag in 0..=4u8 {
            filter_row(tag, row, prior, bpp, &mut trial);
            let cost: u64 = trial
                .iter()
                .map(|&b| u64::from(b.min(b.wrapping_neg())))
                .sum();
            if cost < best_cost {
                best_cost = cost;
                best_tag = tag;
                std::mem::swap(&mut best, &mut trial);
            }
        }
        out.push(best_tag);
        out.extend_from_slice(&best);
        prior = row;
    }
    Ok(out)
}

/// `Filt(x)` of RFC 2083 §6.2 to §6.6 for one row into `out`.
fn filter_row(tag: u8, row: &[u8], prior: &[u8], bpp: usize, out: &mut [u8]) {
    for (x, slot) in out.iter_mut().enumerate() {
        let raw = row.get(x).copied().unwrap_or(0);
        let left = x
            .checked_sub(bpp)
            .and_then(|i| row.get(i))
            .copied()
            .unwrap_or(0);
        let above = prior.get(x).copied().unwrap_or(0);
        let upleft = x
            .checked_sub(bpp)
            .and_then(|i| prior.get(i))
            .copied()
            .unwrap_or(0);
        let predicted = match tag {
            1 => left,
            2 => above,
            #[allow(clippy::cast_possible_truncation)] // a mean of two bytes
            3 => ((u16::from(left) + u16::from(above)) / 2) as u8,
            4 => paeth_predictor(left, above, upleft),
            _ => 0,
        };
        *slot = raw.wrapping_sub(predicted);
    }
}

// ---------------------------------------------------------------------------
// TIFF Predictor 2 (TIFF 6.0 §14, decode direction)
// ---------------------------------------------------------------------------

/// Reconstruct TIFF-2 horizontally-differenced rows: no tag byte, the
/// same algorithm on every row, per **component** (not per byte),
/// arithmetic modulo 2^BitsPerComponent (TIFF 6.0 §14's "normal two's
/// complement arithmetic does just what we want").
pub(super) fn unpredict_tiff(
    mut data: Vec<u8>,
    params: &Params,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, FilterError> {
    let row_len = params.row_data_bytes();
    if row_len == 0 || !data.len().is_multiple_of(row_len) {
        return Err(FilterError::RaggedRows);
    }
    let colors = params.colors as usize;

    match params.bits_per_component {
        8 => {
            // One byte per component; left neighbor is `colors` bytes
            // back ("subtract red from red, green from green…").
            for row in data.chunks_exact_mut(row_len) {
                poll(cancelled)?;
                for x in colors..row_len {
                    let left = row.get(x - colors).copied().unwrap_or(0);
                    if let Some(v) = row.get_mut(x) {
                        *v = v.wrapping_add(left);
                    }
                }
            }
        }
        16 => {
            // Big-endian 2-byte components (§7.4.4.4 rule 3:
            // high-order first); add modulo 2^16.
            let stride = colors * 2;
            for row in data.chunks_exact_mut(row_len) {
                poll(cancelled)?;
                for x in (stride..row_len.saturating_sub(1)).step_by(2) {
                    let left_hi = row.get(x - stride).copied().unwrap_or(0);
                    let left_lo = row.get(x - stride + 1).copied().unwrap_or(0);
                    let cur_hi = row.get(x).copied().unwrap_or(0);
                    let cur_lo = row.get(x + 1).copied().unwrap_or(0);
                    let left = u16::from_be_bytes([left_hi, left_lo]);
                    let cur = u16::from_be_bytes([cur_hi, cur_lo]);
                    let sum = cur.wrapping_add(left).to_be_bytes();
                    if let Some(v) = row.get_mut(x) {
                        *v = sum[0];
                    }
                    if let Some(v) = row.get_mut(x + 1) {
                        *v = sum[1];
                    }
                }
            }
        }
        n @ (1 | 2 | 4) => {
            // Sub-byte: TIFF 6.0 §14's stated procedure, run in
            // reverse — unpack each component into a byte (low-order
            // justified), accumulate modulo 2^n, repack high-order
            // first. Row padding bits do not participate (they are not
            // samples — §7.4.4.4 rule 4; residual open question noted
            // in the RAG).
            let comps_per_row = params.columns as usize * colors;
            let mask = (1u16 << n) as u8 - 1;
            for row in data.chunks_exact_mut(row_len) {
                poll(cancelled)?;
                let mut comps = unpack_bits(row, n, comps_per_row);
                for i in colors..comps.len() {
                    let left = comps.get(i - colors).copied().unwrap_or(0);
                    if let Some(v) = comps.get_mut(i) {
                        *v = v.wrapping_add(left) & mask;
                    }
                }
                pack_bits(&comps, n, row);
            }
        }
        _ => return Err(FilterError::BadParams("BitsPerComponent")),
    }
    Ok(data)
}

/// Unpack the first `count` `n`-bit components of `row` (packed
/// high-order-to-low-order per §7.4.4.4 rule 3) into one byte each,
/// low-order justified (TIFF 6.0 §14's expansion step).
fn unpack_bits(row: &[u8], n: u32, count: usize) -> Vec<u8> {
    let per_byte = (8 / n) as usize;
    let mask = ((1u16 << n) - 1) as u8;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let byte = row.get(i / per_byte).copied().unwrap_or(0);
        let shift = 8 - n as usize * (i % per_byte + 1);
        out.push((byte >> shift) & mask);
    }
    out
}

/// Repack `n`-bit components into `row` high-order first (the reverse
/// of [`unpack_bits`]; trailing padding bits are zeroed).
fn pack_bits(comps: &[u8], n: u32, row: &mut [u8]) {
    let per_byte = (8 / n) as usize;
    row.fill(0);
    for (i, &c) in comps.iter().enumerate() {
        let shift = 8 - n as usize * (i % per_byte + 1);
        if let Some(b) = row.get_mut(i / per_byte) {
            *b |= c << shift;
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;
    use crate::object::{Name, Object};

    fn params(predictor: u8, colors: u32, bpc: u32, columns: u32) -> Params {
        Params {
            predictor,
            colors,
            bits_per_component: bpc,
            columns,
        }
    }

    fn parms_dict(entries: &[(&[u8], i64)]) -> Dict {
        let mut d = Dict::new();
        for (k, v) in entries {
            d.insert(Name::from(*k), Object::Integer(*v));
        }
        d
    }

    // ---- Params validation ----

    #[test]
    fn predictor_1_or_absent_is_none() {
        assert_eq!(Params::from_dict(None).unwrap(), None);
        let d = parms_dict(&[(b"Predictor", 1), (b"Columns", 5)]);
        // /Columns with no active predictor: meaningless, ignored.
        assert_eq!(Params::from_dict(Some(&d)).unwrap(), None);
    }

    #[test]
    fn undefined_predictor_values_are_errors() {
        for bad in [3, 9, 16] {
            let d = parms_dict(&[(b"Predictor", bad)]);
            assert!(
                matches!(Params::from_dict(Some(&d)), Err(FilterError::BadParams(_))),
                "Predictor {bad} must be refused (Table 10 undefined)"
            );
        }
    }

    #[test]
    fn decode_side_10_through_15_all_accepted() {
        for p in 10..=15 {
            let d = parms_dict(&[(b"Predictor", p)]);
            let params = Params::from_dict(Some(&d)).unwrap().unwrap();
            assert!(params.predictor >= 10);
        }
    }

    // ---- PNG group ----

    #[test]
    fn png_tag_is_authoritative_per_row_not_the_predictor_value() {
        // Declared Predictor 12 (Up) but rows tagged None then Sub —
        // the TAG governs (§7.4.4.4's decoder rule).
        let data = vec![
            0, 10, 20, 30, // row 1: None
            1, 5, 5, 5, // row 2: Sub → 5, 10, 15
        ];
        let out = unpredict(data, &params(12, 1, 8, 3)).unwrap();
        assert_eq!(out, vec![10, 20, 30, 5, 10, 15]);
    }

    #[test]
    fn png_up_uses_prior_reconstructed_row() {
        let data = vec![2, 1, 2, 3, 2, 1, 1, 1];
        let out = unpredict(data, &params(12, 1, 8, 3)).unwrap();
        assert_eq!(out, vec![1, 2, 3, 2, 3, 4]);
    }

    #[test]
    fn png_sub_respects_bpp_distance() {
        // 3 components/sample, 8 bpc → bpp = 3: the left neighbor is
        // three bytes back (same component of the previous SAMPLE).
        let data = vec![1, 10, 20, 30, 5, 5, 5];
        let out = unpredict(data, &params(11, 3, 8, 2)).unwrap();
        assert_eq!(out, vec![10, 20, 30, 15, 25, 35]);
    }

    #[test]
    fn png_average_inner_sum_is_not_mod_256() {
        // left = 200, above = 200 → avg = 200 (not (144)/2 = 72,
        // which a u8 inner sum would produce). Filt = 0 → Raw = 200.
        let data = vec![
            0, 200, // row 1: None → left/above seed
            3, 100, // row 2: Average, x=0: left=0, above=200 → +100
        ];
        let out = unpredict(data, &params(13, 1, 8, 1)).unwrap();
        // Row 2: avg(0, 200) = 100 → 100 + 100 = 200.
        assert_eq!(out, vec![200, 200]);

        // The overflow-critical case inside a row: bpp=1, row [255, x]
        // with above=255: avg(255, 255) = 255 wide, 127 if wrapped.
        let data = vec![0, 255, 255, 3, 0, 0];
        let out = unpredict(data, &params(13, 1, 8, 2)).unwrap();
        // Row 2 x=0: avg(0, 255)=127 → 127; x=1: avg(127, 255)=191.
        assert_eq!(out, vec![255, 255, 127, 191]);
    }

    #[test]
    fn png_paeth_tie_break_order_is_normative() {
        // Construct a tie: a == b (pa == pb) → must pick a (left),
        // not b. left=10 (via row 1 None + row 2 Sub base), above=10.
        // Simpler: direct predictor check.
        assert_eq!(paeth_predictor(10, 10, 10), 10);
        // pa == pb < pc → a wins over b:
        // a=4, b=6, c=5: p=5, pa=1, pb=1, pc=0 → pc smallest → c.
        assert_eq!(paeth_predictor(4, 6, 5), 5);
        // a=5, b=7, c=6: p=6, pa=1, pb=1, pc=0 → c. Need a genuine
        // a/b tie with pc larger: a=3, b=5, c=1: p=7, pa=4, pb=2,
        // pc=6 → b.
        assert_eq!(paeth_predictor(3, 5, 1), 5);
        // a=5, b=3, c=1: p=7, pa=2, pb=4, pc=6 → a.
        assert_eq!(paeth_predictor(5, 3, 1), 5);
        // Exact tie pa==pb==pc: a wins (first branch, <=).
        assert_eq!(paeth_predictor(2, 2, 2), 2);
    }

    /// Rows of pseudo-random samples, each filtered with `tag`.
    fn filtered(tag: u8, p: &Params, rows: usize) -> (Vec<u8>, Vec<u8>) {
        let row_len = p.row_data_bytes();
        let mut seed = 0x2545_F491u32;
        let raw: Vec<u8> = (0..rows * row_len)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed.to_le_bytes()[2]
            })
            .collect();
        let mut prior = vec![0u8; row_len];
        let mut coded = Vec::new();
        for row in raw.chunks_exact(row_len) {
            let mut out = vec![0u8; row_len];
            filter_row(tag, row, &prior, p.bpp(), &mut out);
            coded.push(tag);
            coded.extend_from_slice(&out);
            prior.copy_from_slice(row);
        }
        (raw, coded)
    }

    #[test]
    fn every_png_filter_reverses_at_every_pixel_width() {
        // bpp 1 to 4 take the whole-pixel route; 6, 8 and 9 the byte route;
        // 3 columns of 3 four-bit samples is a row that ends mid-pixel.
        let shapes = [
            (1, 8, 17),
            (1, 1, 21),
            (1, 16, 9),
            (3, 8, 11),
            (4, 8, 7),
            (3, 16, 5),
            (4, 16, 5),
            (9, 8, 4),
            (3, 4, 3),
            (3, 8, 1),
        ];
        for (colors, bpc, columns) in shapes {
            let p = params(15, colors, bpc, columns);
            for tag in 0..=4u8 {
                let (raw, coded) = filtered(tag, &p, 5);
                assert_eq!(
                    unpredict(coded, &p).unwrap(),
                    raw,
                    "tag {tag} colors {colors} bpc {bpc} columns {columns}"
                );
            }
        }
    }

    #[test]
    fn png_unknown_tag_is_error() {
        let data = vec![7, 1, 2, 3];
        assert_eq!(
            unpredict(data, &params(12, 1, 8, 3)).unwrap_err(),
            FilterError::UnknownPngTag(7)
        );
    }

    #[test]
    fn ragged_rows_refused() {
        // 3-column rows are 4 bytes with tag; 6 bytes = 1.5 rows.
        let data = vec![0, 1, 2, 3, 0, 9];
        assert_eq!(
            unpredict(data, &params(12, 1, 8, 3)).unwrap_err(),
            FilterError::RaggedRows
        );
    }

    #[test]
    fn png_sub_byte_bpp_is_one_not_zero() {
        // 1 bpc, 1 color: bits_per_sample = 1 → bpp must clamp to 1
        // (RFC 2083 "rounding up to one"), not 0 (division/offset by
        // zero). Columns 16 → row_data_bytes = 2.
        let data = vec![1, 0b1010_1010, 0b0000_0000];
        let out = unpredict(data, &params(12, 1, 1, 16)).unwrap();
        // Sub with bpp=1: byte 2 += byte 1.
        assert_eq!(out, vec![0b1010_1010, 0b1010_1010]);
    }

    // ---- TIFF Predictor 2 ----

    #[test]
    fn tiff2_8bit_per_component_stride() {
        // 2 samples × RGB: second sample stored as differences.
        let data = vec![100, 110, 120, 10, 250, 20];
        let out = unpredict(data, &params(2, 3, 8, 2)).unwrap();
        // red: 100+10=110; green: 110+250 mod 256 = 104; blue: 140.
        assert_eq!(out, vec![100, 110, 120, 110, 104, 140]);
    }

    #[test]
    fn tiff2_16bit_big_endian() {
        // 1 color, 16 bpc, 2 columns: [0x0100, +0x0203] → 0x0303.
        let data = vec![0x01, 0x00, 0x02, 0x03];
        let out = unpredict(data, &params(2, 1, 16, 2)).unwrap();
        assert_eq!(out, vec![0x01, 0x00, 0x03, 0x03]);
    }

    #[test]
    fn tiff2_4bit_unpack_accumulate_repack() {
        // TIFF 6.0 §14's sub-byte procedure. 4 components of 4 bits,
        // 1 color, columns 4 → row = 2 bytes. Stored: 5, +3, +2, +9
        // → 5, 8, 10, 3 (mod 16). Packed high-order first.
        let data = vec![0x53, 0x29];
        let out = unpredict(data, &params(2, 1, 4, 4)).unwrap();
        assert_eq!(out, vec![0x58, 0xA3]);
    }

    #[test]
    fn tiff2_rows_are_independent() {
        // Two rows, 8 bpc: differencing never crosses a row boundary.
        let data = vec![10, 5, 20, 7];
        let out = unpredict(data, &params(2, 1, 8, 2)).unwrap();
        assert_eq!(out, vec![10, 15, 20, 27]);
    }

    // ---- PNG encode direction ----

    fn sample_rows(p: &Params, rows: usize, seed: u32) -> Vec<u8> {
        let mut s = seed;
        (0..p.row_data_bytes() * rows)
            .map(|i| {
                s = s.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                // smooth ramp plus noise, so every filter gets chosen somewhere
                (i as u32 / 3).wrapping_add((s >> 16) % 7) as u8
            })
            .collect()
    }

    #[test]
    fn predict_png_round_trips_through_unpredict() {
        for &(colors, bpc, columns) in &[
            (1, 1, 13),
            (1, 2, 7),
            (1, 4, 9),
            (1, 8, 31),
            (3, 8, 17),
            (4, 8, 5),
            (1, 16, 11),
            (3, 16, 6),
            (2, 8, 1),
        ] {
            let p = params(15, colors, bpc, columns);
            let raw = sample_rows(&p, 9, colors * 31 + bpc);
            let enc = predict_png(&raw, &p).unwrap();
            assert_eq!(enc.len(), raw.len() + 9);
            assert_eq!(unpredict(enc, &p).unwrap(), raw, "{colors}x{bpc}x{columns}");
        }
    }

    #[test]
    fn predict_png_picks_up_for_repeated_rows_and_sub_for_a_ramp() {
        let p = params(15, 1, 8, 64);
        let row: Vec<u8> = (0..64).map(|i| (i * 37 % 251) as u8).collect();
        let raw = [row.clone(), row].concat();
        let enc = predict_png(&raw, &p).unwrap();
        assert_eq!(enc[65], 2, "second identical row is Up");
        assert!(enc[66..].iter().all(|&b| b == 0));
        let ramp: Vec<u8> = (0..64).map(|i| (i * 3) as u8).collect();
        let enc = predict_png(&ramp, &p).unwrap();
        assert_eq!(enc[0], 1, "a ramp is Sub");
    }

    #[test]
    fn predict_png_refuses_ragged_input() {
        let p = params(15, 3, 8, 4);
        assert!(matches!(
            predict_png(&[0; 13], &p),
            Err(FilterError::RaggedRows)
        ));
    }
}
