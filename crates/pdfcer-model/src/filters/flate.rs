//! # FlateDecode (ISO 32000-1 §7.4.4) — inflate + un-predict
//!
//! §7.4.4.1 delegates entirely to RFC 1950/1951: stream data is a
//! **zlib stream** (2-byte header, deflate body, Adler-32 trailer),
//! not raw deflate. Decoding is two stages when `/Predictor > 1`:
//! inflate first, then un-predict the inflated bytes
//! (`crate::filters::predictor`). Spec source: `filter__flate.md` in
//! the PDF-spec RAG (incl. Table 8 parameter defaults).
//!
//! ## Bomb guard
//!
//! Inflation is **incremental**: fixed-size chunks accumulate against
//! [`super::MAX_DECODED_LEN`] and the decode aborts the moment the
//! ceiling is crossed — a hostile 1 MB stream claiming ~1 GB of output
//! (deflate's ~1032:1 worst case) costs pdfcer at most the ceiling, not
//! the claim. This is the concrete §10.1 obligation ROADMAP Pass 1
//! names for this filter.
//!
//! ## Failure semantics
//!
//! Corrupt zlib data and truncated streams both `Err` — see the
//! fail-clean contract in `super`. A zlib Adler-32 mismatch surfaces
//! however `miniz_oxide` reports it; pdfcer does not add a
//! tolerate-bad-checksum path in Pass 1 (real-world checksum sloppiness
//! is a documented candidate for a *labeled* tolerance later,
//! `filter__flate.md` gotchas → `C:\personal_rag\pdf\`).
//!
//! ## Two inflaters
//!
//! With the `fast-inflate` feature (default) a whole-stream decode tries
//! `zlib-rs` first and keeps its bytes only when the zlib stream ends
//! cleanly (final block seen, Adler-32 verified) within the bound. Every
//! other outcome discards that attempt and decodes again with
//! `miniz_oxide`, so a damaged stream's bytes, error kind and error text
//! are `miniz_oxide`'s with the feature on or off. A clean stream has one
//! decoding (RFC 1951), which is why the two may be interchanged there;
//! [`decode_miniz_only`] is the reference the tests compare against.
//! [`super::StreamDecoder`] hands bytes out before the stream's end is
//! known, so it always uses `miniz_oxide`.

use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};

use super::FilterError;
use crate::object::Dict;

/// Inflate `data` and apply any predictor from `parms` (Table 8:
/// `Predictor`/`Colors`/`BitsPerComponent`/`Columns`; `EarlyChange` is
/// LZW-only and ignored here).
///
/// # Errors
///
/// [`FilterError`] — corrupt/truncated zlib data, ceiling crossed, or
/// invalid/inconsistent predictor parameters.
pub fn decode(data: &[u8], parms: Option<&Dict>) -> Result<Vec<u8>, FilterError> {
    decode_polled(data, parms, super::Bound::Ceiling, &super::never_cancelled)
}

/// [`decode`] under a cancel poll ([`super::decode_stream_cancellable`]).
pub(super) fn decode_polled(
    data: &[u8],
    parms: Option<&Dict>,
    bound: super::Bound,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, FilterError> {
    #[cfg(feature = "fast-inflate")]
    {
        // Parsed first so a bad `/DecodeParms` is reported before any
        // inflating, as the reference path does.
        let params = super::predictor::Params::from_dict(parms)?;
        match fast::inflate(data, bound.before(params.as_ref()), cancelled) {
            fast::Outcome::Clean(raw) => {
                let out = match params {
                    None => raw,
                    Some(p) => super::predictor::unpredict_polled(raw, &p, cancelled)?,
                };
                return Ok(bound.clip(out));
            }
            fast::Outcome::Cancelled => return Err(FilterError::Cancelled),
            fast::Outcome::Unclean => {}
        }
    }
    decode_reference(data, parms, bound, cancelled)
}

/// [`decode`] by `miniz_oxide` alone, whatever the `fast-inflate` feature
/// says: the reference result. [`decode`] returns exactly this for every
/// input, clean or damaged; the differential tests and the
/// `flate_differential` fuzz target hold it to that.
///
/// # Errors
///
/// As [`decode`].
pub fn decode_miniz_only(data: &[u8], parms: Option<&Dict>) -> Result<Vec<u8>, FilterError> {
    decode_reference(data, parms, super::Bound::Ceiling, &super::never_cancelled)
}

/// The `miniz_oxide` decode: every damaged stream's result comes from here.
fn decode_reference(
    data: &[u8],
    parms: Option<&Dict>,
    bound: super::Bound,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, FilterError> {
    super::drain_predicted(
        &mut Inflate::new(std::borrow::Cow::Borrowed(data)),
        parms,
        bound,
        cancelled,
    )
}

/// One zlib stream inflated a chunk at a time ([`super::Pull`]).
///
/// Uses the raw [`Decompress`] state machine rather than the
/// `std::io::Read` wrapper deliberately: the wrapper reports a
/// truncated stream as a clean `Ok(0)` EOF, which is indistinguishable
/// from success — the exact silent-partial-data failure mode the
/// fail-clean contract forbids. With the raw API, completeness is
/// explicit: only [`Status::StreamEnd`] (the deflate final block seen
/// and checksum consumed) is success; input exhaustion before that is
/// [`FilterError::Truncated`].
pub(super) struct Inflate<'a> {
    data: std::borrow::Cow<'a, [u8]>,
    inflater: Decompress,
    chunk: Vec<u8>,
}

impl<'a> Inflate<'a> {
    /// Start inflating `data`, one zlib stream.
    pub(super) fn new(data: std::borrow::Cow<'a, [u8]>) -> Self {
        Self {
            data,
            inflater: Decompress::new(true), // true = expect zlib wrapper (RFC 1950)
            chunk: vec![0u8; super::CHUNK],
        }
    }
}

impl super::Pull for Inflate<'_> {
    fn pull(&mut self, out: &mut Vec<u8>) -> Result<bool, FilterError> {
        let inflater = &mut self.inflater;
        let before_in = inflater.total_in();
        let before_out = inflater.total_out();
        let remaining = usize::try_from(before_in)
            .ok()
            .and_then(|n| self.data.get(n..))
            .unwrap_or(&[]);
        // FlushDecompress::None, NOT Finish: Finish demands the whole
        // output fit the provided buffer in one call (flate2 contract)
        // and errors otherwise — incompatible with chunked decoding.
        // Stream completion is detected via Status::StreamEnd instead.
        let status = inflater
            .decompress(remaining, &mut self.chunk, FlushDecompress::None)
            .map_err(|e| FilterError::Corrupt {
                filter: "FlateDecode",
                detail: e.to_string(),
            })?;
        let produced = usize::try_from(inflater.total_out() - before_out).unwrap_or(0);
        out.extend_from_slice(self.chunk.get(..produced).unwrap_or(&[]));
        match status {
            Status::StreamEnd => Ok(true),
            Status::Ok | Status::BufError => {
                let consumed = inflater.total_in() - before_in;
                if consumed == 0 && produced == 0 {
                    // No progress possible and the stream never
                    // reached its end marker: the input is truncated.
                    return Err(FilterError::Truncated {
                        filter: "FlateDecode",
                    });
                }
                Ok(false)
            }
        }
    }
}

/// The `zlib-rs` attempt at a whole zlib stream.
#[cfg(feature = "fast-inflate")]
mod fast {
    use super::super::{Bound, CHUNK, MAX_DECODED_LEN};
    use zlib_rs::{Inflate, InflateFlush, Status};

    /// What the attempt established.
    pub(super) enum Outcome {
        /// The stream ended cleanly; these are its bytes, cut to the bound.
        Clean(Vec<u8>),
        /// The poll asked to stop.
        Cancelled,
        /// Anything else: an error, no end marker, output past the bound's
        /// reach. The caller decodes again with the reference inflater.
        Unclean,
    }

    /// One `decompress` call: `Some((produced, ended))`, or `None` when the
    /// stream is damaged or cannot make progress (truncated).
    fn step(inf: &mut Inflate, data: &[u8], dst: &mut [u8]) -> Option<(usize, bool)> {
        let (before_in, before_out) = (inf.total_in(), inf.total_out());
        let rest = usize::try_from(before_in)
            .ok()
            .and_then(|n| data.get(n..))
            .unwrap_or(&[]);
        let status = inf.decompress(rest, dst, InflateFlush::NoFlush).ok()?;
        let produced = usize::try_from(inf.total_out() - before_out).ok()?;
        match status {
            Status::StreamEnd => Some((produced, true)),
            Status::Ok | Status::BufError => {
                (produced != 0 || inf.total_in() != before_in).then_some((produced, false))
            }
        }
    }

    /// Inflate `data` to its end marker under `bound`, polling `cancelled`
    /// before every [`CHUNK`] of output.
    ///
    /// `Bound::Ceiling`: clean only if the whole output fits
    /// [`MAX_DECODED_LEN`]. `Bound::StopAt(n)`: output stops at `n`, and
    /// the end marker must then arrive within one more [`CHUNK`] of
    /// (discarded) output, so no more of a hostile tail is decoded than
    /// the reference path's one pull.
    pub(super) fn inflate(data: &[u8], bound: Bound, cancelled: &dyn Fn() -> bool) -> Outcome {
        let mut inf = Inflate::new(true, 15); // zlib wrapper, 32 KiB window (RFC 1950)
        let mut out: Vec<u8> = Vec::new();
        loop {
            if cancelled() {
                return Outcome::Cancelled;
            }
            let room = match bound {
                Bound::StopAt(n) => n.saturating_sub(out.len()).min(CHUNK),
                Bound::Ceiling if out.len() > MAX_DECODED_LEN => return Outcome::Unclean,
                Bound::Ceiling => CHUNK,
            };
            if room == 0 {
                let mut tail = vec![0u8; CHUNK];
                return match step(&mut inf, data, &mut tail) {
                    Some((_, true)) => Outcome::Clean(out),
                    _ => Outcome::Unclean,
                };
            }
            let len = out.len();
            out.resize(len + room, 0);
            let Some((produced, ended)) =
                step(&mut inf, data, out.get_mut(len..).unwrap_or(&mut []))
            else {
                return Outcome::Unclean;
            };
            out.truncate(len + produced);
            if ended {
                let fits = !matches!(bound, Bound::Ceiling if out.len() > MAX_DECODED_LEN);
                return if fits {
                    Outcome::Clean(out)
                } else {
                    Outcome::Unclean
                };
            }
        }
    }
}

/// Deflate `data` into a zlib stream suitable for a `/Filter /FlateDecode`
/// entry (§7.4.4.1: RFC 1950, i.e. **zlib-framed**, not raw deflate).
///
/// # Why pdfcer compresses what it authors
///
/// This is the encode half of §7.4.4, and it exists for exactly one caller
/// family: objects pdfcer **creates**. It is never applied to an object the
/// document already carried — re-compressing one of those would rewrite
/// bytes pdfcer did not logically touch, which is the round-trip invariant
/// (`ARCHITECTURE.md` §5) rather than a size preference.
///
/// The concrete driver is font embedding
/// ([`crate::font_embed_missing`]): a full Latin face is 0.1–1 MB and a CJK
/// face 15–20 MB, and an operator embedding fonts so a print service will
/// accept a book is the operator least able to absorb a file that doubled.
/// Font programs are sfnt containers of tables, which deflate well —
/// typically to a little under half.
///
/// # Determinism
///
/// [`Compression::default`] (level 6) with no dictionary and no tuning, so
/// one input always produces one output. That matters beyond tidiness: two
/// runs of the same command over the same document must produce
/// byte-identical files, or every round-trip and diff test in this project
/// becomes non-reproducible (R19).
///
/// # Never fails
///
/// Deflate cannot fail on well-formed input, and the output buffer grows to
/// fit. A compressor that somehow made no progress and consumed nothing
/// would loop, so the loop breaks on that condition and returns the bytes
/// produced so far — a truncated zlib stream would be caught by the
/// round-trip assertion in this module's tests rather than shipped, and the
/// alternative (an `unreachable!`) is a panic in a crate that must not
/// panic.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn encode(data: &[u8]) -> Vec<u8> {
    encode_with_level(data, 6)
}

/// [`encode`] at zlib `level` (0 stores, 1 is fastest, 9 is smallest;
/// values above 9 are clamped to 9). Deterministic for a given level.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
#[must_use]
pub fn encode_with_level(data: &[u8], level: u32) -> Vec<u8> {
    // A modest headroom guess. Deflate output for font data runs ~40-60% of
    // input; the buffer grows if that is wrong, so the guess costs nothing
    // when it is.
    let mut out: Vec<u8> = Vec::with_capacity(data.len() / 2 + 64);
    let mut enc = Compress::new(Compression::new(level.min(9)), true);
    let mut buf = [0u8; 32 * 1024];
    let mut consumed = 0usize;
    loop {
        let before_in = enc.total_in();
        let before_out = enc.total_out();
        let flush = if consumed >= data.len() {
            FlushCompress::Finish
        } else {
            FlushCompress::None
        };
        let input = data.get(consumed..).unwrap_or(&[]);
        let status = enc.compress(input, &mut buf, flush);
        let produced = usize::try_from(enc.total_out().saturating_sub(before_out)).unwrap_or(0);
        out.extend_from_slice(buf.get(..produced).unwrap_or(&[]));
        consumed = consumed
            .saturating_add(usize::try_from(enc.total_in().saturating_sub(before_in)).unwrap_or(0));
        match status {
            Ok(Status::StreamEnd) => break,
            Ok(_) => {
                if produced == 0 && enc.total_in() == before_in && consumed >= data.len() {
                    // No progress and nothing left to feed: stop rather than
                    // spin. See the "never fails" note above.
                    break;
                }
            }
            Err(_) => break,
        }
    }
    out
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]
#[path = "flate_differential.rs"]
mod differential;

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
    use flate2::Compression;
    use flate2::write::ZlibEncoder;
    use std::io::Write as _;

    fn deflate(data: &[u8]) -> Vec<u8> {
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(data).unwrap();
        enc.finish().unwrap()
    }

    #[test]
    fn roundtrip_no_predictor() {
        let original = b"q 1 0 0 1 72 712 cm BT ET Q".repeat(100);
        assert_eq!(decode(&deflate(&original), None).unwrap(), original);
    }

    #[test]
    fn corrupt_zlib_errs_never_passes_raw_bytes() {
        // THE regression test for the fail-clean contract (decision
        // 001 §6.1 item 4): corrupt input must produce Err — the
        // documented upstream antipattern returned the raw bytes as if
        // decoded.
        let garbage = b"this is not zlib data at all";
        let result = decode(garbage, None);
        assert!(matches!(result, Err(FilterError::Corrupt { .. })));
    }

    #[test]
    fn truncated_stream_errs() {
        let full = deflate(&b"some reasonable content ".repeat(50));
        let cut = &full[..full.len() / 2];
        let result = decode(cut, None);
        assert!(matches!(
            result,
            Err(FilterError::Truncated { .. } | FilterError::Corrupt { .. })
        ));
    }

    #[test]
    fn decompression_bomb_is_aborted_at_ceiling() {
        // ~300 MiB of zeros compresses to well under 1 MiB; decoding
        // must abort at MAX_DECODED_LEN, not allocate the full claim.
        let bomb_plain = vec![0u8; crate::filters::MAX_DECODED_LEN + 1024];
        let bomb = deflate(&bomb_plain);
        assert!(bomb.len() < 1024 * 1024, "bomb should compress tiny");
        assert_eq!(
            decode(&bomb, None).unwrap_err(),
            FilterError::OutputTooLarge
        );
    }

    #[test]
    fn predictor_params_flow_through() {
        // PNG Up (tag 2) over two 4-byte rows — the xref-stream shape
        // (Predictor 12, Columns 4, defaults elsewhere).
        // Reconstructed rows: [1,2,3,4] then [11,22,33,44].
        // Up-filtered:        [1,2,3,4] then [10,20,30,40], each row
        // prefixed by tag 2.
        let filtered: Vec<u8> = [&[2u8][..], &[1, 2, 3, 4], &[2], &[10, 20, 30, 40]].concat();
        let mut parms = Dict::new();
        parms.insert(Name::from(b"Predictor"), Object::Integer(12));
        parms.insert(Name::from(b"Columns"), Object::Integer(4));
        let out = decode(&deflate(&filtered), Some(&parms)).unwrap();
        assert_eq!(out, vec![1, 2, 3, 4, 11, 22, 33, 44]);
    }
}
