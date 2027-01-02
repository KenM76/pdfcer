//! Font-unit glyph outlines, kept per font program so a glyph repeated on a
//! page is drawn from its charstring once.
//!
//! An outline depends only on the program bytes and the glyph id (it is
//! drawn at font-unit size, never fitted to the page's raster), so the cache lives beside the
//! bytes in [`FontData`] and is shared by every clone of it. Only successful
//! draws are kept: a failed draw goes back through [`counted_outline`] each
//! time, so its diagnostics are counted per occurrence as before.
//!
//! A parsed Type 1 program is kept too: it owns its eexec-decrypted
//! charstrings, so parsing it again on every text-showing operator is the
//! one program parse that is not cheap.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use skrifa::raw::ps::type1::Type1Font;
use tiny_skia::{Path, Point, Rect, Transform};

use super::hint_reliant::Instructions;
use super::{FontProgram, ProgramError, counted_outline};
use crate::font::FontData;
use crate::interpret::Diagnostics;

/// Points kept per font program before the cache stops growing. Bounds
/// what a hostile font can pin in memory (ARCHITECTURE §10).
const MAX_CACHED_POINTS: usize = 1 << 18;

/// Points [`FontData::placed_bounds`] keeps allocated between glyphs.
const MAX_SCRATCH_POINTS: usize = 4096;

thread_local! {
    static PLACED: std::cell::RefCell<Vec<Point>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The shared program bytes [`FontData`] wraps.
pub(crate) type FontBytes = std::sync::Arc<dyn AsRef<[u8]> + Send + Sync>;

/// See the module docs.
#[derive(Default)]
pub(crate) struct OutlineCache(Mutex<Outlines>);

#[derive(Default)]
struct Outlines {
    paths: HashMap<u32, Option<Path>>,
    points: usize,
    type1: Option<Arc<Type1Font>>,
    instructions: Instructions,
}

impl FontData {
    /// An id equal for every clone of this face and unique among faces
    /// whose [`Self::cache_guard`] is still held.
    pub(crate) fn cache_identity(&self) -> usize {
        Arc::as_ptr(&self.1) as usize
    }

    /// Holds [`Self::cache_identity`] unique without keeping the face alive.
    pub(crate) fn cache_guard(&self) -> std::sync::Weak<OutlineCache> {
        Arc::downgrade(&self.1)
    }

    /// [`FontProgram::parse`] of [`FontData::bytes`], reusing an earlier
    /// Type 1 parse.
    pub(crate) fn program(&self) -> Result<FontProgram<'_>, ProgramError> {
        let cache = &self.1.0;
        if let Some(t1) = cache.lock().ok().and_then(|c| c.type1.clone()) {
            return Ok(FontProgram::Type1(t1));
        }
        let program = FontProgram::parse(self.bytes())?;
        if let (FontProgram::Type1(t1), Ok(mut c)) = (&program, cache.lock()) {
            c.type1 = Some(Arc::clone(t1));
        }
        Ok(program)
    }

    /// `program`'s outline for `gid`, as [`counted_outline`] returns it.
    ///
    /// `program` must be the one parsed from [`FontData::bytes`].
    pub(crate) fn outline(
        &self,
        program: &FontProgram<'_>,
        gid: u32,
        diag: &mut Diagnostics,
    ) -> Option<Path> {
        let cache = &self.1.0;
        if let Some(hit) = cache.lock().ok().and_then(|c| c.paths.get(&gid).cloned()) {
            return hit;
        }
        let taken = cache
            .lock()
            .map(|mut c| std::mem::take(&mut c.instructions));
        let mut instructions = taken.unwrap_or_default();
        let drawn = program.outline_keeping(gid, &mut instructions);
        if let Ok(mut c) = cache.lock() {
            c.instructions = instructions;
        }
        let Ok(path) = drawn else {
            return counted_outline(program, gid, diag);
        };
        if let Ok(mut c) = cache.lock() {
            let points = path.as_ref().map_or(0, Path::len);
            if c.points.saturating_add(points) <= MAX_CACHED_POINTS {
                c.points += points;
                c.paths.insert(gid, path.clone());
            }
        }
        path
    }
    /// The bounds `Path::transform(ts)` gives the cached outline of `gid`,
    /// bit for bit, without building that path. `None` when the outline is
    /// not cached, is empty, or does not survive the transform.
    pub(crate) fn placed_bounds(&self, gid: u32, ts: Transform) -> Option<Rect> {
        let cache = self.1.0.lock().ok()?;
        let path = cache.paths.get(&gid)?.as_ref()?;
        if ts.is_identity() {
            return Some(path.bounds());
        }
        PLACED.with_borrow_mut(|points| {
            points.clear();
            points.extend_from_slice(path.points());
            ts.map_points(points);
            let bounds = Rect::from_points(points);
            if points.capacity() > MAX_SCRATCH_POINTS {
                *points = Vec::new();
            }
            bounds
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::font::FallbackKey;

    fn bits(r: Rect) -> [u32; 4] {
        [r.left(), r.top(), r.right(), r.bottom()].map(f32::to_bits)
    }

    #[test]
    fn placed_bounds_are_the_transformed_outlines_bounds_bit_for_bit() {
        let face = crate::font::bundled::faces()
            .remove(&FallbackKey::Serif)
            .unwrap();
        let program = face.program().unwrap();
        let transforms = [
            Transform::identity(),
            Transform::from_translate(301.37, -12.6),
            Transform::from_scale(0.011, -0.011),
            Transform::from_row(0.0117, 0.0031, -0.0029, 0.0123, 71.9, 640.33),
            Transform::from_row(f32::NAN, 0.0, 0.0, 1.0, 0.0, 0.0),
        ];
        let mut outlined = 0;
        for gid in 0..300 {
            // Not drawn yet, so nothing to read the bounds from.
            assert!(face.placed_bounds(gid, transforms[3]).is_none());
            let outline = face.outline(&program, gid, &mut Diagnostics::default());
            outlined += usize::from(outline.is_some());
            for ts in transforms {
                let want = outline.clone().and_then(|o| o.transform(ts));
                let got = face.placed_bounds(gid, ts);
                assert_eq!(
                    got.map(bits),
                    want.map(|p| bits(p.bounds())),
                    "glyph {gid} under {ts:?}"
                );
            }
        }
        assert!(outlined > 100, "only {outlined} glyphs had outlines");
    }
}
