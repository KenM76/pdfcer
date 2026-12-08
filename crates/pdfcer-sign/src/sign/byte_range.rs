//! The `/ByteRange` placeholder: the sentinel the writer emits, the scan
//! that finds the `/Contents` hole in the appended revision, and the
//! back-patch that fills both (ISO 32000-1 §12.8.1).

use super::SignatureAlgorithm;
use super::apply::SignApplyError;

/// The `/ByteRange` sentinel: ten digits, so a zero-padded real value is
/// the same width. Larger than any file pdfcer will sign (≈ 953 MiB).
pub const BYTE_RANGE_SENTINEL: i64 = 1_000_000_000;

/// Where the placeholder tokens sit in a serialized revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hole {
    /// Offset of `<`.
    pub start: usize,
    /// One past `>`.
    pub end: usize,
    /// Offset of the first sentinel digit inside `/ByteRange [0 ` — the
    /// three sentinels follow, each `1000000000` separated by one space.
    pub byte_range_digits: usize,
}

/// Find the signature object's `/Contents` hole and `/ByteRange` sentinels
/// in `bytes`, searching from `revision_start` (the base file's length —
/// the appended revision begins there, and the base is never scanned so a
/// prior signature's identical tokens cannot be mistaken for ours).
///
/// `reserve` is the request's reservation in bytes; the hole must be
/// exactly `2 × reserve` zeros between the delimiters.
pub fn locate_hole(
    bytes: &[u8],
    revision_start: usize,
    sig_id: crate::object::ObjId,
    reserve: usize,
) -> Result<Hole, SignApplyError> {
    let tail = bytes.get(revision_start..).unwrap_or(&[]);
    let header = format!("{} {} obj", sig_id.num, sig_id.generation).into_bytes();
    let obj_at = find(tail, &header, 0).ok_or(SignApplyError::PlaceholderNotFound {
        what: "object header",
    })?;
    let contents_at = find(tail, b"/Contents <", obj_at)
        .ok_or(SignApplyError::PlaceholderNotFound { what: "/Contents" })?
        + "/Contents ".len();
    let expected_zeros = reserve * 2;
    let close = contents_at + 1 + expected_zeros;
    let hole_ok = tail
        .get(contents_at + 1..close)
        .is_some_and(|z| z.iter().all(|&b| b == b'0'))
        && tail.get(close) == Some(&b'>');
    if !hole_ok {
        return Err(SignApplyError::PlaceholderNotFound {
            what: "/Contents zero hole",
        });
    }
    let br_at = find(tail, b"/ByteRange [0 ", obj_at)
        .ok_or(SignApplyError::PlaceholderNotFound { what: "/ByteRange" })?
        + "/ByteRange [0 ".len();
    let sentinel = BYTE_RANGE_SENTINEL.to_string();
    let expected = format!("{sentinel} {sentinel} {sentinel}]");
    if tail.get(br_at..br_at + expected.len()) != Some(expected.as_bytes()) {
        return Err(SignApplyError::PlaceholderNotFound {
            what: "/ByteRange sentinels",
        });
    }
    Ok(Hole {
        start: revision_start + contents_at,
        end: revision_start + close + 1,
        byte_range_digits: revision_start + br_at,
    })
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() {
        return Some(from);
    }
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// Overwrite the three `/ByteRange` sentinels with the real values as
/// zero-padded ten-digit integers, in place. Returns the `[0 a b c]` written.
pub fn patch_byte_range(bytes: &mut [u8], hole: Hole) -> [u64; 4] {
    let a = hole.start as u64;
    let b = hole.end as u64;
    let c = bytes.len() as u64 - b;
    let text = format!("{a:010} {b:010} {c:010}");
    if let Some(slot) = bytes.get_mut(hole.byte_range_digits..hole.byte_range_digits + text.len()) {
        slot.copy_from_slice(text.as_bytes());
    }
    [0, a, b, c]
}

/// The digest over the two spans — everything except `[hole.start, hole.end)`.
pub fn digest_spans(bytes: &[u8], hole: Hole, algorithm: SignatureAlgorithm) -> Vec<u8> {
    let span1 = bytes.get(..hole.start).unwrap_or(&[]);
    let span2 = bytes.get(hole.end..).unwrap_or(&[]);
    algorithm.digest(&[span1, span2].concat())
}

/// Write `der` into the hole as upper-case hex, zero-padded to the hole's
/// width. Refuses (without touching `bytes`) when it does not fit.
pub fn back_patch(bytes: &mut [u8], hole: Hole, der: &[u8]) -> Result<(), SignApplyError> {
    let capacity = (hole.end - hole.start).saturating_sub(2); // minus < >
    let hex: String = der.iter().map(|b| format!("{b:02X}")).collect();
    if hex.len() > capacity {
        return Err(SignApplyError::ReservationTooSmall {
            needed: der.len(),
            reserved: capacity / 2,
        });
    }
    if let Some(slot) = bytes.get_mut(hole.start + 1..hole.start + 1 + hex.len()) {
        slot.copy_from_slice(hex.as_bytes());
    }
    Ok(())
}
