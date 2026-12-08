//! A font program rebuilt for loading privately into a print job, so text
//! prints as text in the document's own font.

use std::collections::{BTreeMap, BTreeSet};

use crate::font::webfont::{self, Naming, WebFontError};

/// `OS/2.fsType` bits (OpenType `OS/2` table, `fsType` field).
const FS_RESTRICTED_MASK: u16 = 0x000F;
const FS_RESTRICTED: u16 = 0x0002;
const FS_PREVIEW_PRINT: u16 = 0x0004;
const FS_NO_SUBSETTING: u16 = 0x0100;
const FS_BITMAP_ONLY: u16 = 0x0200;

/// A font program ready to load for one print job.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PrintFace {
    /// The sfnt bytes. Every `name` record is the requested face name.
    pub data: Vec<u8>,
    /// Source glyph id → glyph id in `data`, for every requested id.
    pub remap: BTreeMap<u16, u16>,
    /// `OS/2.fsType` is Preview & Print and nothing less restrictive.
    /// Printing may use it, but a driver whose output is a document (a PDF
    /// or XPS printer) may draw its text as outlines.
    pub preview_print_only: bool,
}

/// Why a program cannot be printed as a font.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PrintFaceError {
    /// `OS/2.fsType` is Restricted License: the font may not be embedded.
    #[error("the font's licence forbids embedding it")]
    Restricted,
    /// `OS/2.fsType` allows embedding bitmaps only; the outlines may not be
    /// sent.
    #[error("the font's licence allows embedding its bitmaps only")]
    BitmapOnly,
    /// Not an sfnt, bare CFF or Type 1 program that could be rebuilt.
    #[error("the font program could not be rebuilt for loading")]
    Unbuildable,
}

/// Rebuild `program` (an embedded sfnt, bare CFF or Type 1 program) as an
/// sfnt holding `gids` plus glyph 0, mapping `chars` in its `cmap`, with
/// every `name` record set to `face`.
///
/// `OS/2.fsType` is honoured: Restricted (low nibble 0x0002) and
/// Bitmap-only (0x0200) are refused; No-subsetting (0x0100) keeps every
/// glyph, so ids are unchanged. Preview & Print (0x0004) is exactly the
/// permission printing needs.
///
/// # Errors
///
/// [`PrintFaceError`] as above.
pub fn print_face(
    program: &[u8],
    gids: &BTreeSet<u16>,
    chars: &BTreeMap<char, u16>,
    face: &str,
) -> Result<PrintFace, PrintFaceError> {
    let fs = webfont::fs_type(program).unwrap_or(0);
    if fs & FS_RESTRICTED_MASK == FS_RESTRICTED {
        return Err(PrintFaceError::Restricted);
    }
    if fs & FS_BITMAP_ONLY != 0 {
        return Err(PrintFaceError::BitmapOnly);
    }
    let all;
    let gids = match webfont::glyph_count(program) {
        Some(n) if fs & FS_NO_SUBSETTING != 0 => {
            all = (0..n).collect::<BTreeSet<u16>>();
            &all
        }
        _ => gids,
    };
    match webfont::subset_face(program, gids, chars, Naming::Replace(face)) {
        Ok(s) => Ok(PrintFace {
            data: s.font.data,
            remap: s.remap,
            preview_print_only: fs & FS_RESTRICTED_MASK == FS_PREVIEW_PRINT,
        }),
        Err(WebFontError::Restricted) => Err(PrintFaceError::Restricted),
        Err(_) => Err(PrintFaceError::Unbuildable),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Vec<u8> {
        let path = format!(
            "{}/../../fixtures/synthetic/text/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::read(path).expect("fixture")
    }

    fn build(name: &str) -> Result<PrintFace, PrintFaceError> {
        print_face(
            &fixture(name),
            &[0, 1].into(),
            &BTreeMap::new(),
            "pdfcer-test",
        )
    }

    #[test]
    fn fs_type_decides_what_may_be_sent() {
        assert_eq!(
            build("subset-fstype-restricted.ttf"),
            Err(PrintFaceError::Restricted)
        );
        assert_eq!(
            build("subset-fstype-bitmaponly.ttf"),
            Err(PrintFaceError::BitmapOnly)
        );
        for (allowed, preview_print_only) in [
            ("subset-fstype-installable.ttf", false),
            ("subset-fstype-editable.ttf", false),
            ("subset-fstype-preview-print.ttf", true),
        ] {
            let face = build(allowed).expect(allowed);
            assert_eq!(face.preview_print_only, preview_print_only, "{allowed}");
        }
    }

    #[test]
    fn no_subsetting_keeps_every_glyph_id() {
        let face = build("subset-fstype-nosubset.ttf").expect("builds");
        assert!(
            face.remap.iter().all(|(from, to)| from == to),
            "{:?}",
            face.remap
        );
        assert_eq!(
            webfont::glyph_count(&face.data),
            webfont::glyph_count(&fixture("subset-fstype-nosubset.ttf"))
        );
    }

    #[test]
    fn a_subset_maps_every_requested_glyph() {
        let face = build("subset-donor.ttf").expect("builds");
        assert_eq!(face.remap.keys().copied().collect::<Vec<_>>(), [0, 1]);
    }

    #[test]
    fn a_non_font_is_unbuildable() {
        assert_eq!(
            print_face(b"not a font", &[0].into(), &BTreeMap::new(), "x"),
            Err(PrintFaceError::Unbuildable)
        );
    }
}
