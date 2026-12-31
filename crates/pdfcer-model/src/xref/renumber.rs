//! A classic section numbered one too high (ISO 32000-2 §7.5.4).
//!
//! Some producers write the first subsection header as `1 n` while its
//! first entry is object 0's `0000000000 65535 f`, so every entry is read
//! as the object after the one it describes. pdf.js, pdfium and MuPDF read
//! such a section from 0. pdfcer does so only when the object found at the
//! first in-use entry's offset carries the number the shift predicts.

use super::{XrefEntry, parse_entry};
use crate::lexer::{Lexer, TokenKind};

/// The record a free-list head (object 0) carries.
const OBJECT_ZERO: &[u8] = b"0000000000 65535 f";

/// The object number the subsection at `entries` really starts at, given
/// its header's `first` and `count`; a renumbering adds one to `shifted`.
pub(super) fn start(
    buf: &[u8],
    first: u32,
    entries: usize,
    count: usize,
    shifted: &mut usize,
) -> u32 {
    if first != 1 || buf.get(entries..entries + OBJECT_ZERO.len()) != Some(OBJECT_ZERO) {
        return first;
    }
    let in_use = (1..count).find_map(|k| {
        let record = buf.get(entries + 20 * k..entries + 20 * (k + 1))?;
        match parse_entry(record)? {
            XrefEntry::InUse { offset, .. } => Some((k, offset)),
            _ => None,
        }
    });
    let Some((k, offset)) = in_use else {
        return first;
    };
    let number = usize::try_from(offset)
        .ok()
        .and_then(|at| Lexer::at(buf, at).next_token().ok().flatten())
        .and_then(|t| match t.kind {
            TokenKind::Integer(n) => u32::try_from(n).ok(),
            _ => None,
        });
    if number == u32::try_from(k).ok() {
        *shifted += 1;
        0
    } else {
        first
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)] // a panic fails the test
mod tests {
    use crate::xref::{XrefEntry, load_xref_chain};

    /// Objects 1 and 2, then a section headed `first 3` whose entries are
    /// those of objects 0, 1 and 2.
    fn file(first: u32) -> Vec<u8> {
        let mut buf = b"%PDF-1.7\n".to_vec();
        let one = buf.len();
        buf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
        let two = buf.len();
        buf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n");
        let xref = buf.len();
        buf.extend_from_slice(format!("xref\n{first} 3\n0000000000 65535 f \n").as_bytes());
        for at in [one, two] {
            buf.extend_from_slice(format!("{at:010} 00000 n \n").as_bytes());
        }
        let tail = format!("trailer\n<< /Size 3 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n");
        buf.extend_from_slice(tail.as_bytes());
        buf
    }

    fn offset_of(buf: &[u8], num: u32) -> Option<u64> {
        match load_xref_chain(buf).unwrap().table.get(num)? {
            XrefEntry::InUse { offset, .. } => Some(offset),
            _ => None,
        }
    }

    #[test]
    fn a_section_numbered_one_too_high_is_read_from_zero() {
        let buf = file(1);
        assert_eq!(offset_of(&buf, 1), Some(9));
        assert!(offset_of(&buf, 3).is_none());
        assert_eq!(offset_of(&buf, 1), offset_of(&file(0), 1));
        assert_eq!(load_xref_chain(&buf).unwrap().shifted_subsections, 1);
    }

    #[test]
    fn a_section_whose_objects_agree_with_its_header_is_left_alone() {
        // `1 3` honestly: object 1 free, objects 2 and 3 at the offsets
        // of the objects numbered 1 and 2 — the shift's check fails.
        let mut buf = file(1);
        let at = buf.windows(7).position(|w| w == b"1 0 obj").unwrap();
        buf[at] = b'2';
        assert_eq!(offset_of(&buf, 2), Some(9));
        assert_eq!(load_xref_chain(&buf).unwrap().shifted_subsections, 0);
    }
}
