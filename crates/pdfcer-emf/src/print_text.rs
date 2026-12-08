//! [`crate::EmfText::EmbeddedFonts`]: text in the document's own fonts,
//! for an EMF played on the machine that wrote it.
//!
//! EMF cannot carry a font (`D:\dev\rag\emf\font_embedding_verdict.md`),
//! but a player can load one privately before playing. So each embedded
//! font program a page's fitting runs use is rebuilt once
//! ([`pdfcer_render::writer_seam::print_face`]): subset to the glyphs
//! shown, every `name` record set to a face name derived from the program
//! and the glyphs, so two documents' different subsets of one family
//! never collide in the player's font table. Runs then name that face and
//! write glyph ids (`ETO_GLYPH_INDEX`), valid because the player draws
//! with exactly this program ([MS-EMF] §2.1.11).
//!
//! When the EMF is spooled to a printer, GDI embeds such non-installed
//! fonts in the spool file itself, so the driver receives text and fonts.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use pdfcer_render::font::GlyphSource;
use pdfcer_render::text::FontKind;
use pdfcer_render::writer_seam::{Op, PrintFaceError, TextRunInfo, print_face, single_char};

use crate::text::{EmfFallback, EmfTextRun, placement, plan_run, solid_paint};

/// A font program for the player to load before playing the EMF, named
/// only by [`Self::name`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct EmfFace {
    /// The face name the EMF's font records ask for; at most 31 UTF-16
    /// units.
    pub name: String,
    /// The sfnt bytes (TrueType or CFF-flavoured OpenType).
    pub data: Vec<u8>,
}

/// One rebuilt program: its face name and glyph id remap.
#[derive(Debug)]
struct Loaded {
    name: String,
    remap: BTreeMap<u16, u16>,
    preview_print_only: bool,
}

/// The page's rebuilt fonts, by font identity.
#[derive(Debug, Default)]
pub(crate) struct PrintFonts {
    by_font: HashMap<usize, Result<Loaded, EmfFallback>>,
    /// Installed face names, lowercased.
    installed: BTreeSet<String>,
    pub faces: Vec<EmfFace>,
}

/// What one font's fitting runs show.
#[derive(Default)]
struct Wanted {
    gids: BTreeSet<u16>,
    chars: BTreeMap<char, u16>,
    oversized: bool,
}

fn key(run: &TextRunInfo) -> usize {
    std::sync::Arc::as_ptr(&run.font) as usize
}

/// Whether a run's font is the document's own, non-Type 3 program.
fn embedded(run: &TextRunInfo) -> bool {
    run.font.source == GlyphSource::Embedded && !matches!(run.font.kind, FontKind::Type3(_))
}

impl PrintFonts {
    /// Rebuild every embedded font the top-level runs of `ops` that can be
    /// text use. `installed` names the player's installed faces.
    pub(crate) fn build<'a>(ops: &[Op], installed: impl IntoIterator<Item = &'a String>) -> Self {
        let mut wanted: HashMap<usize, (&TextRunInfo, Wanted)> = HashMap::new();
        for op in ops {
            let Op::Text { run, ops } = op else { continue };
            if !embedded(run) || solid_paint(ops).is_err() {
                continue;
            }
            let (_, w) = wanted.entry(key(run)).or_insert((run, Wanted::default()));
            for g in &run.glyphs {
                let Ok(gid) = u16::try_from(g.gid) else {
                    w.oversized = true;
                    continue;
                };
                w.gids.insert(gid);
                if let Some(c) =
                    single_char(g.unicode.as_deref()).filter(|c| u32::from(*c) <= 0xFFFF)
                {
                    w.chars.entry(c).or_insert(gid);
                }
            }
        }
        let mut fonts = Self {
            installed: installed.into_iter().map(|s| s.to_lowercase()).collect(),
            ..Self::default()
        };
        for (k, (run, w)) in wanted {
            let loaded = fonts.load(run.font.data.bytes(), &w);
            fonts.by_font.insert(k, loaded);
        }
        fonts.faces.sort_by(|a, b| a.name.cmp(&b.name));
        fonts
    }

    fn load(&mut self, program: &[u8], w: &Wanted) -> Result<Loaded, EmfFallback> {
        if w.oversized {
            return Err(EmfFallback::Unloadable);
        }
        let name = face_name(program, &w.gids);
        let face = print_face(program, &w.gids, &w.chars, &name).map_err(|e| match e {
            PrintFaceError::Restricted | PrintFaceError::BitmapOnly => EmfFallback::Restricted,
            _ => EmfFallback::Unloadable,
        })?;
        if !self.faces.iter().any(|f| f.name == name) {
            self.faces.push(EmfFace {
                name: name.clone(),
                data: face.data,
            });
        }
        Ok(Loaded {
            name,
            remap: face.remap,
            preview_print_only: face.preview_print_only,
        })
    }

    /// Decide one run.
    pub(crate) fn plan(&self, run: &TextRunInfo, ops: &[Op]) -> Result<EmfTextRun, EmfFallback> {
        if matches!(run.font.kind, FontKind::Type3(_)) {
            return Err(EmfFallback::Type3);
        }
        if run.font.source != GlyphSource::Embedded {
            let planned = plan_run(run, ops)?;
            return if self.installed.contains(&planned.face.to_lowercase()) {
                Ok(planned)
            } else {
                Err(EmfFallback::NotInstalled)
            };
        }
        let (rgb, clip) = solid_paint(ops)?;
        let loaded = match self.by_font.get(&key(run)) {
            Some(Ok(l)) => l,
            Some(Err(e)) => return Err(*e),
            None => return Err(EmfFallback::Unloadable),
        };
        let chars = run
            .glyphs
            .iter()
            .map(|g| {
                u16::try_from(g.gid)
                    .ok()
                    .and_then(|gid| loaded.remap.get(&gid).copied())
            })
            .collect::<Option<Vec<u16>>>()
            .ok_or(EmfFallback::Unloadable)?;
        let mut planned = placement(run, rgb, clip)?;
        planned.chars = chars;
        planned.glyph_index = true;
        planned.face.clone_from(&loaded.name);
        // FW_DONTCARE, upright: the program is the style; GDI must not
        // simulate bold or italic on top of it.
        planned.weight = 0;
        planned.italic = false;
        planned.preview_print_only = loaded.preview_print_only;
        Ok(planned)
    }
}

/// `pdfcer-` and 16 hex digits of the FNV-1a 64 hash of the program and
/// the glyph ids: 23 characters, within `LOGFONT`'s 31, unique per
/// (program, subset) and the same every time for the same pair.
pub(crate) fn face_name(program: &[u8], gids: &BTreeSet<u16>) -> String {
    const OFFSET: u64 = 0xCBF2_9CE4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01B3;
    let bytes = program
        .iter()
        .copied()
        .chain(gids.iter().flat_map(|g| g.to_le_bytes()));
    let hash = bytes.fold(OFFSET, |h, b| (h ^ u64::from(b)).wrapping_mul(PRIME));
    format!("pdfcer-{hash:016X}")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn face_names_are_unique_per_program_and_subset_and_fit_logfont() {
        let a: BTreeSet<u16> = [1, 2, 3].into();
        let b: BTreeSet<u16> = [1, 2].into();
        let n = face_name(b"program", &a);
        assert_eq!(n, face_name(b"program", &a), "deterministic");
        assert_ne!(n, face_name(b"program", &b), "subset differs");
        assert_ne!(n, face_name(b"other", &a), "program differs");
        assert!(n.starts_with("pdfcer-"));
        assert!(n.encode_utf16().count() <= 31);
    }
}
