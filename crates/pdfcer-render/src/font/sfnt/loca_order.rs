//! Repair of a TrueType program whose `loca` offsets are not ascending.
//!
//! OpenType 1.9.1 `loca`: "the offsets must be in ascending order", and a
//! glyph's length is the distance to the next entry. A subsetter that
//! writes glyphs in another order leaves every glyph description intact at
//! its offset but makes those distances negative, which reads as "no
//! outline". [`rebuild`] rewrites `glyf` in glyph order so the same
//! descriptions are found again.
//!
//! The same rewrite normalizes a `head.indexToLocFormat` other than 0
//! (short) or 1 (long): the offsets are read as long, as FreeType reads any
//! non-zero value, and written back with format 1.

use super::{self as sfnt, Directory};

/// The program with `glyf` and `loca` rewritten in glyph order, or `None`
/// when `data` is not a TrueType-outline sfnt, its `loca` is already
/// ascending under a valid format, or the rewrite would more than double `glyf` (offsets shared
/// by distant glyphs; the program is then left as it is).
///
/// A glyph runs from its offset to the next larger offset any glyph uses,
/// or to the end of `glyf`; two consecutive equal entries stay an empty
/// glyph. `loca` is written in the long format.
pub(crate) fn rebuild(data: &[u8]) -> Option<Vec<u8>> {
    if data.starts_with(b"ttcf") {
        return None;
    }
    let dir = Directory::parse(data)?;
    let (head, loca, glyf) = (
        dir.table(*b"head")?,
        dir.table(*b"loca")?,
        dir.table(*b"glyf")?,
    );
    let format = sfnt::read_i16(head, 50);
    let offsets = offsets(loca, format != 0, glyf.len())?;
    if offsets.is_sorted() && matches!(format, 0 | 1) {
        return None;
    }
    let (new_glyf, new_loca) = relay(glyf, &offsets)?;
    let mut new_head = head.to_vec();
    sfnt::put(&mut new_head, 50, 1u16.to_be_bytes());
    let tables = dir
        .tables
        .iter()
        .map(|(tag, body)| match tag {
            b"head" => (*tag, new_head.clone()),
            b"loca" => (*tag, new_loca.clone()),
            b"glyf" => (*tag, new_glyf.clone()),
            _ => (*tag, body.to_vec()),
        })
        .collect();
    Some(sfnt::assemble(dir.flavor, tables))
}

/// Every `loca` entry as a byte offset into `glyf`; `None` when the table
/// is too short to hold one glyph or an entry points past `glyf`.
fn offsets(loca: &[u8], long: bool, glyf_len: usize) -> Option<Vec<usize>> {
    let out: Vec<usize> = if long {
        (0..loca.len() / 4)
            .filter_map(|i| usize::try_from(sfnt::read_u32(loca, i * 4)?).ok())
            .collect()
    } else {
        (0..loca.len() / 2)
            .filter_map(|i| Some(usize::from(sfnt::read_u16(loca, i * 2)?) * 2))
            .collect()
    };
    (out.len() >= 2 && out.iter().all(|&o| o <= glyf_len)).then_some(out)
}

/// `glyf` laid out in glyph order and its long-format `loca`.
fn relay(glyf: &[u8], offsets: &[usize]) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut starts = offsets.to_vec();
    starts.push(glyf.len());
    starts.sort_unstable();
    starts.dedup();

    let budget = glyf.len().saturating_mul(2);
    let mut new_glyf = Vec::with_capacity(glyf.len());
    let mut new_loca = Vec::with_capacity(offsets.len() * 4);
    for pair in offsets.windows(2) {
        let &[start, next] = pair else { continue };
        new_loca.extend_from_slice(&u32::try_from(new_glyf.len()).ok()?.to_be_bytes());
        if start == next {
            continue;
        }
        let at = starts.partition_point(|&s| s <= start);
        let end = starts.get(at).copied().unwrap_or(start);
        new_glyf.extend_from_slice(glyf.get(start..end)?);
        new_glyf.resize(new_glyf.len().next_multiple_of(4), 0);
        if new_glyf.len() > budget {
            return None;
        }
    }
    new_loca.extend_from_slice(&u32::try_from(new_glyf.len()).ok()?.to_be_bytes());
    Some((new_glyf, new_loca))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    /// A two-table-short sfnt: `head` (54 bytes, given loca format),
    /// `loca` and `glyf`.
    fn font(long: bool, loca: &[u32], glyf: &[u8]) -> Vec<u8> {
        let mut head = vec![0u8; 54];
        head[51] = u8::from(long);
        let loca: Vec<u8> = if long {
            loca.iter().flat_map(|o| o.to_be_bytes()).collect()
        } else {
            loca.iter()
                .flat_map(|o| u16::try_from(o / 2).unwrap().to_be_bytes())
                .collect()
        };
        sfnt::assemble(
            0x0001_0000,
            vec![
                (*b"head", head),
                (*b"loca", loca),
                (*b"glyf", glyf.to_vec()),
            ],
        )
    }

    fn glyph(data: &[u8], gid: usize) -> Vec<u8> {
        let dir = Directory::parse(data).unwrap();
        let loca = dir.table(*b"loca").unwrap();
        let at = |i: usize| sfnt::read_u32(loca, i * 4).unwrap() as usize;
        dir.table(*b"glyf").unwrap()[at(gid)..at(gid + 1)].to_vec()
    }

    #[test]
    fn an_ascending_loca_is_left_alone() {
        assert!(rebuild(&font(true, &[0, 4, 8], &[1; 8])).is_none());
        assert!(rebuild(b"not a font").is_none());
    }

    #[test]
    fn glyphs_stored_out_of_order_are_found_again() {
        // glyph 0 at 8..12, glyph 1 empty, glyph 2 at 0..4, glyph 3 at 4..8.
        let glyf = [1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3];
        for long in [true, false] {
            let fixed = rebuild(&font(long, &[8, 0, 0, 4, 12], &glyf)).unwrap();
            assert_eq!(glyph(&fixed, 0), [3; 4]);
            assert!(glyph(&fixed, 1).is_empty());
            assert_eq!(glyph(&fixed, 2), [1; 4]);
            assert_eq!(glyph(&fixed, 3), [2; 4]);
            let head = Directory::parse(&fixed).unwrap().table(*b"head").unwrap();
            assert_eq!(sfnt::read_i16(head, 50), 1);
        }
    }

    #[test]
    fn an_invalid_loca_format_is_read_long_and_rewritten_as_long() {
        let mut data = font(true, &[0, 4, 8], &[1, 1, 1, 1, 2, 2, 2, 2]);
        let dir = Directory::parse(&data).unwrap();
        let at = dir.table(*b"head").unwrap().as_ptr() as usize - data.as_ptr() as usize;
        data[at + 50] = 1;
        data[at + 51] = 0;
        let fixed = rebuild(&data).unwrap();
        assert_eq!(glyph(&fixed, 0), [1; 4]);
        assert_eq!(glyph(&fixed, 1), [2; 4]);
        let head = Directory::parse(&fixed).unwrap().table(*b"head").unwrap();
        assert_eq!(sfnt::read_i16(head, 50), 1);
    }

    #[test]
    fn an_offset_past_glyf_or_a_runaway_copy_declines() {
        assert!(rebuild(&font(true, &[8, 0, 99], &[0; 12])).is_none());
        // Five distant glyphs all claiming the whole table.
        let loca = [0, 12, 0, 12, 0, 12, 0, 12, 0, 12, 0];
        assert!(rebuild(&font(true, &loca, &[0; 12])).is_none());
    }
}
