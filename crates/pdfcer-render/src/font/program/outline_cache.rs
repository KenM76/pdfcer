//! Font-unit glyph outlines, kept per font program so a glyph repeated on a
//! page is drawn from its charstring once.
//!
//! An outline depends only on the program bytes and the glyph id (it is
//! drawn unhinted at `Size::unscaled()`), so the cache lives beside the
//! bytes in [`FontData`] and is shared by every clone of it. Only successful
//! draws are kept: a failed draw goes back through [`counted_outline`] each
//! time, so its diagnostics are counted per occurrence as before.

use std::collections::HashMap;
use std::sync::Mutex;

use tiny_skia::Path;

use super::{FontProgram, counted_outline};
use crate::font::FontData;
use crate::interpret::Diagnostics;

/// Points kept per font program before the cache stops growing. Bounds
/// what a hostile font can pin in memory (ARCHITECTURE §10).
const MAX_CACHED_POINTS: usize = 1 << 18;

/// The shared program bytes [`FontData`] wraps.
pub(crate) type FontBytes = std::sync::Arc<dyn AsRef<[u8]> + Send + Sync>;

/// See the module docs.
#[derive(Default)]
pub(crate) struct OutlineCache(Mutex<Outlines>);

#[derive(Default)]
struct Outlines {
    paths: HashMap<u32, Option<Path>>,
    points: usize,
}

impl FontData {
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
        let Ok(path) = program.outline(gid) else {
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
}
