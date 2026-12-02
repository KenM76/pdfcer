//! # LZWDecode (ISO 32000-1 §7.4.4 + TIFF 6.0 §13) — decompress + un-predict
//!
//! Spec source: `filter__lzw.md` in the PDF-spec RAG, which sources the
//! algorithm from **TIFF 6.0 §13** verbatim (ISO 32000-1's own
//! §7.4.4.2 is two sentences long and describes only the clear-table
//! code, delegating everything else to "the LZW method as adopted by
//! TIFF"). The facts that matter here, all quoted in that file:
//!
//! | Fact | Source |
//! |---|---|
//! | Code 256 = `ClearCode`, 257 = `EndOfInformation`, 258+ = table | TIFF 6.0 §13 |
//! | Characters are **bytes**; initial code width **9 bits** | TIFF 6.0 §13 |
//! | Maximum code width **12 bits** (4096 entries) | TIFF 6.0 §13 |
//! | Packing is **MSB-first**, byte-oriented, endianness-independent | TIFF 6.0 §13 ("`FillOrder` is assumed to be 1") |
//! | Decoder widens at table size 510 / 1022 / 2046 | TIFF 6.0 §13 decoder text |
//! | A stream **begins with `ClearCode`** and **ends with `EndOfInformation`** | TIFF 6.0 §13 + ISO 32000-1 §7.4.4.2 |
//!
//! ## Why a crate rather than the ~200 in-house lines
//!
//! `docs/decisions/005-image-codecs.md` §3.4/§5.3 decided this
//! explicitly and it was the closest call in that record: the spec is
//! fully sourced and the code is small, so in-house was genuinely
//! plausible. `weezl` won on three counts — `#![forbid(unsafe_code)]`
//! plus five cargo-fuzz targets plus 114M downloads is a fuzz history
//! no new implementation has on day one; weezl 0.2.1's own release note
//! is a fixed LZW correctness bug ("overflow into low codes in burst
//! derive") that an in-house decoder would have had to rediscover; and
//! `decode_bytes(inp, out)` is what makes [`super::MAX_DECODED_LEN`]
//! enforceable **incrementally** rather than as an afterthought.
//!
//! ## `/EarlyChange` is the constructor choice and nothing else
//!
//! Table 8's `EarlyChange` (**default 1**) selects when the decoder
//! widens its code length. Two independently-sourced documents agree on
//! the mapping (`filter__lzw.md` §"`EarlyChange`" derives it from TIFF
//! 6.0 §13's decoder text; weezl's own documentation states it):
//!
//! | `/EarlyChange` | Widens at table size | `weezl` constructor |
//! |---|---|---|
//! | **1 (default)** | 510 / 1022 / 2046 | [`Decoder::with_tiff_size_switch`] — "It switches one symbol sooner" |
//! | 0 | 511 / 1023 / 2047 | [`Decoder::new`] — "compatible with the original specification" |
//!
//! [`BitOrder::Msb`] is **mandatory**: GIF's LZW is LSB-packed and is a
//! structurally different codec (`filter__lzw.md` gotchas). Getting
//! either of these backwards desynchronizes the decoder partway through
//! and produces plausible-looking output that degenerates into garbage —
//! which is why both modes are round-trip tested below.
//!
//! ## Fail-clean, and the two sourced recoveries
//!
//! The module contract in [`super`] applies unchanged: corrupt in →
//! `Err` out, never plausible-looking garbage. Two **non-conformant but
//! recoverable** framings are exceptions, both sourced from
//! `filter__lzw.md`'s gotchas, and both are *counted* rather than
//! silently absorbed (`fuzzy, never sneaky`; decision 005 §4.2):
//!
//! 1. **A stream that does not begin with `ClearCode`.** Non-conformant
//!    per TIFF 6.0 §13 and §7.4.4.2. Recovery: the table is initialized
//!    anyway (which is what `weezl` does regardless) and decoding
//!    proceeds. Counted in [`super::FilterNotes::lzw_framing_anomalies`].
//! 2. **A stream with no `EndOfInformation`.** Common in the wild.
//!    Recovery: terminate on input exhaustion, do not error. Also
//!    counted.
//!
//! Anything else — an invalid code, a code past the end of the table —
//! is [`FilterError::Corrupt`].
//!
//! ## Bomb guard
//!
//! §7.4.4.1 NOTE 2: LZW's best case "approach\[es\] **1365:1** for long
//! files", so it is a decompression-bomb vector comparable to Flate.
//! Output accumulates in 64 KiB chunks and the decode aborts the moment
//! [`super::MAX_DECODED_LEN`] is crossed — never decompress-then-check.
//!
//! ## Encoder: written only on request (rule R28, decision 193)
//!
//! [`encode`] writes `/EarlyChange 1` LZW, so the key is omitted. pdfcer
//! never *chooses* it: §7.4.4.1 NOTE 1 makes Flate more compact, and
//! `pdfcer optimize` writes LZW only for an explicit `encode=lzw`.
//!
//! [`Decoder::with_tiff_size_switch`]: weezl::decode::Decoder::with_tiff_size_switch
//! [`Decoder::new`]: weezl::decode::Decoder::new
//! [`BitOrder::Msb`]: weezl::BitOrder::Msb

use weezl::BitOrder;
use weezl::decode::Decoder;
use weezl::{LzwError, LzwStatus};

use super::{FilterError, FilterNotes};
use crate::object::Dict;

/// The LZW code width a PDF/TIFF stream starts at, in bits, expressed
/// the way `weezl` wants it: the width of a *character*, not of a code.
///
/// TIFF 6.0 §13: "The 'characters' that make up the LZW strings are
/// **bytes**", and the first code is 9 bits wide (8-bit alphabet + the
/// two reserved codes). `weezl` derives the 9-bit initial code width
/// from this 8. It is fixed for PDF — unlike GIF, where the initial
/// code size varies with the image's bit depth.
const LZW_CHARACTER_BITS: u8 = 8;

/// Encode `data` as LZW with `/EarlyChange 1` (the default, so a writer
/// omits the key), MSB-first, 8-bit characters (§7.4.4.2).
///
/// # Errors
///
/// [`FilterError::Corrupt`] if `weezl` reports an encoder failure; it
/// never does for in-memory input, but an empty `Ok` would read as
/// "smaller" to a size guard, so the failure is not swallowed.
///
/// # Examples
///
/// ```
/// use pdfcer_model::filters::lzw;
///
/// let data = b"-----A---B".repeat(50);
/// let encoded = lzw::encode(&data).unwrap();
/// assert!(encoded.len() < data.len());
/// let mut notes = pdfcer_model::filters::FilterNotes::default();
/// assert_eq!(lzw::decode(&encoded, None, &mut notes).unwrap(), data);
/// ```
pub fn encode(data: &[u8]) -> Result<Vec<u8>, FilterError> {
    weezl::encode::Encoder::with_tiff_size_switch(BitOrder::Msb, LZW_CHARACTER_BITS)
        .encode(data)
        .map_err(|e| FilterError::Corrupt {
            filter: "LZWDecode",
            detail: e.to_string(),
        })
}

/// Decode `data` as LZW and apply any predictor from `parms`.
///
/// Table 8 parameters: `EarlyChange` (LZW-only, default 1) selects the
/// code-width switch point; `Predictor`/`Colors`/`BitsPerComponent`/
/// `Columns` are handled by the one shared [`super::predictor`] implementation,
/// identically to FlateDecode.
///
/// `notes` accumulates the two recoverable framing anomalies described
/// in the module docs. It is a `&mut` out-parameter rather than part of
/// the return type so that [`super::decode_stream`]'s
/// bytes-in-bytes-out shape — which every other byte-stream filter
/// shares — is preserved (decision 005 R23: LZW *is* a byte-stream
/// filter, not an image codec).
///
/// # Errors
///
/// [`FilterError::Corrupt`] for an invalid code, [`FilterError::OutputTooLarge`]
/// when [`super::MAX_DECODED_LEN`] is crossed mid-decode, and whatever
/// [`super::predictor::unpredict`] reports for inconsistent predictor
/// parameters or ragged rows.
pub fn decode(
    data: &[u8],
    parms: Option<&Dict>,
    notes: &mut FilterNotes,
) -> Result<Vec<u8>, FilterError> {
    decode_polled(
        data,
        parms,
        super::Bound::Ceiling,
        notes,
        &super::never_cancelled,
    )
}

/// [`decode`] under a cancel poll ([`super::decode_stream_cancellable`]).
pub(super) fn decode_polled(
    data: &[u8],
    parms: Option<&Dict>,
    bound: super::Bound,
    notes: &mut FilterNotes,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, FilterError> {
    let mut lzw = Lzw::new(std::borrow::Cow::Borrowed(data), early_change(parms));
    let out = super::drain_predicted(&mut lzw, parms, bound, cancelled);
    notes.lzw_framing_anomalies += lzw.anomalies;
    out
}

/// Read Table 8's `EarlyChange`, defaulting to **1**.
///
/// The default matters more than most: §7.4.4.3 says the parameter
/// "is included because LZW sample code distributed by some vendors
/// increases the code length one code earlier than necessary", and
/// `filter__lzw.md` records the consequence — an implementation
/// supporting only `EarlyChange 0` "will fail on almost every real LZW
/// stream."
///
/// Table 8 defines only the values 0 and 1. Any other value is
/// undefined by the spec; pdfcer treats it as the default (1) rather
/// than refusing the stream, because a producer typo in a parameter
/// with a well-known default is not a reason to drop an otherwise
/// decodable image. Only an explicit `0` selects the postponed mode.
pub(super) fn early_change(parms: Option<&Dict>) -> bool {
    parms
        .and_then(|d| d.get(b"EarlyChange"))
        .and_then(crate::object::Object::as_int)
        .is_none_or(|v| v != 0)
}

/// One LZW stream decoded a chunk at a time ([`super::Pull`]).
///
/// [`Lzw::anomalies`] counts the non-conformant framings seen (module
/// docs); the caller folds it into [`FilterNotes`].
pub(super) struct Lzw<'a> {
    data: std::borrow::Cow<'a, [u8]>,
    decoder: Decoder,
    chunk: Vec<u8>,
    consumed: usize,
    pub(super) anomalies: usize,
}

impl<'a> Lzw<'a> {
    /// Start decoding `data`; `early_change` is the `/EarlyChange` reading.
    pub(super) fn new(data: std::borrow::Cow<'a, [u8]>, early_change: bool) -> Self {
        // Non-conformant framing #1 (module docs). weezl initializes its
        // table on construction regardless, so decoding proceeds; the
        // divergence is reported, not hidden.
        let anomalies = usize::from(!begins_with_clear_code(&data));
        let decoder = if early_change {
            Decoder::with_tiff_size_switch(BitOrder::Msb, LZW_CHARACTER_BITS)
        } else {
            Decoder::new(BitOrder::Msb, LZW_CHARACTER_BITS)
        };
        Self {
            data,
            decoder,
            chunk: vec![0u8; super::CHUNK],
            consumed: 0,
            anomalies,
        }
    }
}

impl super::Pull for Lzw<'_> {
    fn pull(&mut self, out: &mut Vec<u8>) -> Result<bool, FilterError> {
        let remaining = self.data.get(self.consumed..).unwrap_or(&[]);
        let result = self.decoder.decode_bytes(remaining, &mut self.chunk);
        let status = match result.status {
            Ok(status) => status,
            Err(LzwError::InvalidCode) => {
                return Err(FilterError::Corrupt {
                    filter: "LZWDecode",
                    detail: "invalid code in LZW stream".to_owned(),
                });
            }
        };
        out.extend_from_slice(self.chunk.get(..result.consumed_out).unwrap_or(&[]));
        self.consumed = self.consumed.saturating_add(result.consumed_in);
        match status {
            // `EndOfInformation` reached — the conformant end.
            LzwStatus::Done => Ok(true),
            // Input exhausted with no end marker, or the decoder cannot
            // advance. Non-conformant framing #2 (module docs): the
            // sourced recovery is to terminate on input exhaustion
            // WITHOUT erroring, because a missing EOI is common in real
            // files and the bytes already produced are correct.
            LzwStatus::NoProgress => {
                self.anomalies += 1;
                Ok(true)
            }
            // `Ok` with zero movement would spin. weezl reports that as
            // `NoProgress`, so this is unreachable in practice, but the
            // guard is not left to the vendor's promise (§10).
            LzwStatus::Ok if result.consumed_in == 0 && result.consumed_out == 0 => {
                self.anomalies += 1;
                Ok(true)
            }
            LzwStatus::Ok => Ok(false),
        }
    }
}

/// Does the stream begin with the 9-bit `ClearCode` (256)?
///
/// TIFF 6.0 §13: "each strip begins with a `ClearCode`"; ISO 32000-1
/// §7.4.4.2: "The encoder shall **begin by issuing a clear-table
/// code**." Packing is MSB-first, so code 256 as a 9-bit value
/// (`1_0000_0000`) occupies the whole first byte as `0x80` plus one
/// clear high bit of the second byte.
///
/// A stream too short to hold a 9-bit code cannot begin with one, so it
/// reports `false` — which is the honest answer and costs only a
/// counted diagnostic.
fn begins_with_clear_code(data: &[u8]) -> bool {
    match (data.first(), data.get(1)) {
        (Some(0x80), Some(second)) => second & 0x80 == 0,
        _ => false,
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

    /// Build an LZW stream with weezl's own encoder.
    ///
    /// Builds both `EarlyChange` variants; the constructors mirror the
    /// decoder's, so a wrong `BitOrder` or constructor choice on pdfcer's
    /// side still fails these tests.
    fn lzw_encode(data: &[u8], early_change: bool) -> Vec<u8> {
        use weezl::encode::Encoder;
        let mut enc = if early_change {
            Encoder::with_tiff_size_switch(BitOrder::Msb, LZW_CHARACTER_BITS)
        } else {
            Encoder::new(BitOrder::Msb, LZW_CHARACTER_BITS)
        };
        enc.encode(data).unwrap()
    }

    #[test]
    fn the_shipping_encoder_round_trips_with_early_change_omitted() {
        let original: Vec<u8> = (0..40_000u32).map(|i| ((i * 7) ^ (i >> 5)) as u8).collect();
        for input in [Vec::new(), b"a".to_vec(), original] {
            let encoded = encode(&input).unwrap();
            let mut notes = FilterNotes::default();
            assert_eq!(decode(&encoded, None, &mut notes).unwrap(), input);
            assert_eq!(encoded, lzw_encode(&input, true));
        }
    }

    fn parms_with(entries: &[(&[u8], i64)]) -> Dict {
        let mut d = Dict::new();
        for (k, v) in entries {
            d.insert(Name::from(*k), Object::Integer(*v));
        }
        d
    }

    #[test]
    fn roundtrip_early_change_default() {
        // Table 8: EarlyChange defaults to 1, so ABSENT parms must
        // select the tiff-size-switch decoder. Long enough (>510
        // distinct table entries' worth of input) that the 9→10 bit
        // widening actually happens — a short fixture would pass with
        // either constructor and prove nothing.
        let original: Vec<u8> = (0..40_000u32)
            .map(|i| (i.wrapping_mul(37) >> 3) as u8)
            .collect();
        let encoded = lzw_encode(&original, true);
        let mut notes = FilterNotes::default();
        assert_eq!(decode(&encoded, None, &mut notes).unwrap(), original);
        assert_eq!(
            notes.lzw_framing_anomalies, 0,
            "weezl emits a conformant ClearCode + EndOfInformation framing"
        );
    }

    #[test]
    fn roundtrip_early_change_one_explicit() {
        let original = b"the quick brown fox jumps over the lazy dog. ".repeat(400);
        let encoded = lzw_encode(&original, true);
        let parms = parms_with(&[(b"EarlyChange", 1)]);
        let mut notes = FilterNotes::default();
        assert_eq!(
            decode(&encoded, Some(&parms), &mut notes).unwrap(),
            original
        );
    }

    #[test]
    fn roundtrip_early_change_zero() {
        // "postponed as long as possible" — the OTHER constructor.
        let original = b"the quick brown fox jumps over the lazy dog. ".repeat(400);
        let encoded = lzw_encode(&original, false);
        let parms = parms_with(&[(b"EarlyChange", 0)]);
        let mut notes = FilterNotes::default();
        assert_eq!(
            decode(&encoded, Some(&parms), &mut notes).unwrap(),
            original
        );
    }

    #[test]
    fn early_change_modes_are_not_interchangeable() {
        // THE regression test for the mapping in the module table. A
        // stream long enough to cross the first widening threshold
        // decodes to something DIFFERENT (or fails) under the wrong
        // mode — if this ever passes, the two constructors have been
        // wired to the same thing.
        let original: Vec<u8> = (0..40_000u32)
            .map(|i| (i.wrapping_mul(37) >> 3) as u8)
            .collect();
        let encoded = lzw_encode(&original, false);
        let wrong = parms_with(&[(b"EarlyChange", 1)]);
        let mut notes = FilterNotes::default();
        let got = decode(&encoded, Some(&wrong), &mut notes);
        assert!(
            got.map(|v| v != original).unwrap_or(true),
            "EarlyChange 1 must NOT decode an EarlyChange-0 stream correctly"
        );
    }

    #[test]
    fn corrupt_stream_errs_never_passes_raw_bytes() {
        // The fail-clean contract (decision 001 §6.1 item 4). 0xFF bytes
        // decode to high codes that cannot exist in a freshly cleared
        // table.
        let garbage = vec![0xFFu8; 64];
        let mut notes = FilterNotes::default();
        let result = decode(&garbage, None, &mut notes);
        assert!(
            matches!(result, Err(FilterError::Corrupt { .. })),
            "got {result:?}"
        );
    }

    #[test]
    fn missing_clear_code_is_recovered_and_counted() {
        // filter__lzw.md gotcha: non-conformant per TIFF 6.0 §13, but
        // recoverable. Strip weezl's leading ClearCode by re-encoding
        // the payload and hand-building a stream that starts straight
        // at a literal: a single 9-bit code 0x41 ('A') then EOI (257).
        //   0 0100 0001  1 0000 0001  -> 0x20 0xC0 0x40 (zero-padded)
        let stream = [0x20u8, 0xC0, 0x40];
        let mut notes = FilterNotes::default();
        let out = decode(&stream, None, &mut notes).unwrap();
        assert_eq!(out, b"A");
        assert_eq!(notes.lzw_framing_anomalies, 1);
    }

    #[test]
    fn missing_end_of_information_terminates_without_error() {
        // filter__lzw.md gotcha: "A missing EndOfInformation at end of
        // stream is common. Terminate on input exhaustion; do not
        // error."  ClearCode (256) then 'A' (0x41), no EOI:
        //   1 0000 0000  0 0100 0001  -> 0x80 0x10 0x40 (padded)
        let stream = [0x80u8, 0x10, 0x40];
        let mut notes = FilterNotes::default();
        let out = decode(&stream, None, &mut notes).unwrap();
        assert_eq!(out, b"A");
        assert_eq!(notes.lzw_framing_anomalies, 1, "no EOI is one anomaly");
    }

    #[test]
    fn empty_stream_is_empty_output_and_an_anomaly() {
        let mut notes = FilterNotes::default();
        assert!(decode(&[], None, &mut notes).unwrap().is_empty());
        assert!(notes.lzw_framing_anomalies > 0);
    }

    #[test]
    fn decompression_bomb_is_aborted_at_ceiling() {
        // LZW's best case is ~1365:1 (§7.4.4.1 NOTE 2). A long run of
        // one byte compresses to a fraction of the ceiling and must
        // abort mid-decode rather than allocate the full claim.
        let bomb_plain = vec![0u8; crate::filters::MAX_DECODED_LEN + 1024];
        let bomb = lzw_encode(&bomb_plain, true);
        assert!(bomb.len() < 4 * 1024 * 1024, "bomb should compress tiny");
        let mut notes = FilterNotes::default();
        assert_eq!(
            decode(&bomb, None, &mut notes).unwrap_err(),
            FilterError::OutputTooLarge
        );
    }

    /// The worst case `stream_bound`'s 2560 rests on: after a clear, grow
    /// the table by KwKwK codes (code == next entry, one byte longer each)
    /// to entry 4095, then repeat 4095 (3839 bytes per 12-bit code)
    /// without ever clearing.
    #[test]
    fn the_worst_case_expansion_stays_under_2560_per_input_byte() {
        let (mut acc, mut bits, mut out) = (0u64, 0u32, Vec::new());
        let mut put = |code: u64, width: u32| {
            acc = (acc << width) | code;
            bits += width;
            while bits >= 8 {
                bits -= 8;
                out.push((acc >> bits) as u8);
            }
        };
        // EarlyChange 1: the width covers next + 1 (TIFF 6.0 §13).
        let width = |next: u64| (64 - (next + 1).leading_zeros()).max(9);
        put(256, 9);
        put(0, 9);
        let mut next = 258u64;
        while next < 4096 {
            put(next, width(next));
            next += 1;
        }
        for _ in 0..4000 {
            put(4095, 12);
        }
        put(257, 12);
        put(0, 7);
        let mut notes = FilterNotes::default();
        let decoded = decode(&out, None, &mut notes).unwrap();
        let ratio = decoded.len() as f64 / out.len() as f64;
        assert!(decoded.iter().all(|&b| b == 0));
        assert!(ratio < 2560.0, "ratio {ratio}");
        // The table build-up dilutes the 2559 steady state; 4000 repeats give ~1990.
        assert!(
            ratio > 1900.0,
            "the stream should approach the bound: {ratio}"
        );
    }

    #[test]
    fn predictor_applies_over_lzw_output() {
        // §7.4.4.4: predictors apply identically to LZW and Flate
        // output. PNG Up (tag 2) over two 4-byte rows, exactly the
        // shape flate.rs's twin test uses.
        let filtered: Vec<u8> = [&[2u8][..], &[1, 2, 3, 4], &[2], &[10, 20, 30, 40]].concat();
        let encoded = lzw_encode(&filtered, true);
        let parms = parms_with(&[(b"Predictor", 12), (b"Columns", 4)]);
        let mut notes = FilterNotes::default();
        let out = decode(&encoded, Some(&parms), &mut notes).unwrap();
        assert_eq!(out, vec![1, 2, 3, 4, 11, 22, 33, 44]);
    }

    #[test]
    fn undefined_early_change_value_falls_back_to_the_default() {
        let original = b"abcabcabcabc".repeat(50);
        let encoded = lzw_encode(&original, true);
        let parms = parms_with(&[(b"EarlyChange", 7)]);
        let mut notes = FilterNotes::default();
        assert_eq!(
            decode(&encoded, Some(&parms), &mut notes).unwrap(),
            original
        );
    }

    #[test]
    fn clear_code_detection_matches_msb_packing() {
        assert!(begins_with_clear_code(&[0x80, 0x00]));
        assert!(begins_with_clear_code(&[0x80, 0x7F]));
        assert!(!begins_with_clear_code(&[0x80, 0x80]));
        assert!(!begins_with_clear_code(&[0x00, 0x00]));
        assert!(!begins_with_clear_code(&[0x80]));
        assert!(!begins_with_clear_code(&[]));
    }
}
