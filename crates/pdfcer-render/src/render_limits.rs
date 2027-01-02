//! The operator's render safety limits (decision 246): every count, time
//! and memory bound that can cut a page short, settable, with one off
//! switch.

use crate::RenderOptions;
use pdfcer_settings::{LimitSetting, RenderLimitSettings};

/// The safety limits one render runs under.
///
/// Each field is a cap; `None` is unlimited. [`RenderLimits::default`] is
/// the regular build's values, and [`RenderLimits::off`] lifts every one.
/// A limit that cuts content says so in the render's notes, naming the
/// limit.
///
/// # What the off switch leaves on
///
/// Only the caps here are lifted. Guards against native-stack exhaustion
/// and cycles stay on whatever the setting, because without them a hostile
/// file crashes the process instead of rendering slowly: form XObject and
/// pattern nesting (bounded by the thread's stack,
/// [`crate::declare_thread_stack`]), `q` nesting, colour-space, function, type 4 `{ }`,
/// `usecmap`, composite-glyph and clip-path depth, the page-tree depth,
/// the parser's nesting depth, indirect-reference resolution depth, and
/// every visited-object cycle check. Fixed format bounds (the type 4 operand
/// stack of ISO 32000-2 Annex C, field widths, the largest image dimension)
/// and the memo caches are not limits on content and are not here either.
/// The image-decode budget is [`crate::RenderOptions::decode_limits`].
///
/// # Examples
///
/// ```
/// use pdfcer_render::{RenderLimits, RenderOptions};
///
/// let raised = RenderLimits::default().with_max_ps_steps(Some(50_000_000));
/// let options = RenderOptions::default().with_render_limits(raised);
/// assert_eq!(options.render_limits.max_ps_steps, Some(50_000_000));
/// assert!(RenderLimits::off().is_off());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct RenderLimits {
    /// Type 4 (PostScript calculator) steps per evaluation in a shading
    /// function or soft-mask transfer function. Time. Default 1,000,000.
    /// A tint transform keeps the default cap.
    pub max_ps_steps: Option<u64>,
    /// Function work all type 1 shadings on a page may spend, in type 4
    /// operators evaluated. Time; past it the shading is sampled coarser.
    /// Default 2^29.
    pub max_function_work: Option<u64>,
    /// Records one type 5, 6 or 7 mesh shading may hold: lattice vertices
    /// or patches. Memory; past it a patch mesh is cut short and a lattice
    /// is thinned. Default unlimited: a mesh always stores at most what
    /// fits in a quarter of the memory budget, which is disclosed the same
    /// way when it binds.
    pub max_mesh_records: Option<u64>,
    /// Triangles one mesh shading may be divided into. Time; past it a
    /// type 4 mesh is cut short, a lattice is thinned and a patch mesh is
    /// subdivided coarser. Default 4,000,000.
    pub max_mesh_triangles: Option<u64>,
    /// Content streams nested two or more forms deep that one page may
    /// run, counted. Default unlimited: [`Self::max_nested_work`] bounds the
    /// same streams by what they cost.
    pub max_nested_paints: Option<u64>,
    /// Decoded content-stream bytes a page may hold at once. Memory.
    /// Default 512 MiB.
    pub max_page_content: Option<u64>,
    /// Painted area a page may cover, in canvases. Time; past it paints are
    /// drawn without anti-aliasing, and past twice it they are dropped.
    /// Default 256.
    pub max_coverage: Option<u64>,
    /// Bytes of one tiling-pattern cell raster (RGBA, four per pixel).
    /// Memory; past it the cell is drawn at lower resolution. Patterns
    /// nested inside one another hold their rasters against
    /// [`crate::RenderOptions::decode_limits`]' memory budget instead.
    /// Default 16 MiB.
    pub max_tile_cell_bytes: Option<u64>,
    /// `/BBox` copies that may overlap one tiling-pattern step. Time; past
    /// it the pattern is not painted. Default 4096.
    pub max_tile_copies: Option<u64>,
    /// Work that content streams nested two or more forms deep (forms,
    /// Type 3 glyphs, pattern cells, soft masks) may spend on one page: one
    /// unit per byte of decoded content plus
    /// [`crate::page_budget::NESTED_STREAM_WORK`] per stream. Time; past it
    /// the rest of the nested content is left out. Default 2^30, about 25 s.
    pub max_nested_work: Option<u64>,
}

impl Default for RenderLimits {
    fn default() -> Self {
        Self {
            max_ps_steps: Some(pdfcer_function::function::MAX_PS_STEPS as u64),
            max_function_work: Some(crate::shading::function_based::MAX_FUNCTION_WORK),
            max_mesh_records: None,
            max_mesh_triangles: Some(crate::mesh::MAX_TRIANGLES as u64),
            max_nested_paints: None,
            max_page_content: Some(crate::page_budget::MAX_PAGE_CONTENT as u64),
            max_coverage: Some(crate::page_budget::COVERAGE_PER_CANVAS),
            max_tile_cell_bytes: Some(crate::tiling::MAX_CELL_PIXELS * 4),
            max_tile_copies: Some(crate::tiling::MAX_CELL_COPIES),
            max_nested_work: Some(crate::page_budget::MAX_NESTED_WORK),
        }
    }
}

impl RenderLimits {
    /// Every limit lifted. The guards listed on the type stay on.
    #[must_use]
    pub const fn off() -> Self {
        Self {
            max_ps_steps: None,
            max_function_work: None,
            max_mesh_records: None,
            max_mesh_triangles: None,
            max_nested_paints: None,
            max_page_content: None,
            max_coverage: None,
            max_tile_cell_bytes: None,
            max_tile_copies: None,
            max_nested_work: None,
        }
    }

    /// Whether every limit is lifted.
    #[must_use]
    pub fn is_off(&self) -> bool {
        *self == Self::off()
    }

    /// Whether every limit is at its default.
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Set [`Self::max_ps_steps`], returning `self` for chaining.
    #[must_use]
    pub const fn with_max_ps_steps(mut self, cap: Option<u64>) -> Self {
        self.max_ps_steps = cap;
        self
    }

    /// Set [`Self::max_function_work`], returning `self` for chaining.
    #[must_use]
    pub const fn with_max_function_work(mut self, cap: Option<u64>) -> Self {
        self.max_function_work = cap;
        self
    }

    /// Set [`Self::max_mesh_records`], returning `self` for chaining.
    #[must_use]
    pub const fn with_max_mesh_records(mut self, cap: Option<u64>) -> Self {
        self.max_mesh_records = cap;
        self
    }

    /// Set [`Self::max_mesh_triangles`], returning `self` for chaining.
    #[must_use]
    pub const fn with_max_mesh_triangles(mut self, cap: Option<u64>) -> Self {
        self.max_mesh_triangles = cap;
        self
    }

    /// Set [`Self::max_nested_paints`], returning `self` for chaining.
    #[must_use]
    pub const fn with_max_nested_paints(mut self, cap: Option<u64>) -> Self {
        self.max_nested_paints = cap;
        self
    }

    /// Set [`Self::max_page_content`], returning `self` for chaining.
    #[must_use]
    pub const fn with_max_page_content(mut self, cap: Option<u64>) -> Self {
        self.max_page_content = cap;
        self
    }

    /// Set [`Self::max_coverage`], returning `self` for chaining.
    #[must_use]
    pub const fn with_max_coverage(mut self, cap: Option<u64>) -> Self {
        self.max_coverage = cap;
        self
    }

    /// Set [`Self::max_tile_cell_bytes`], returning `self` for chaining.
    #[must_use]
    pub const fn with_max_tile_cell_bytes(mut self, cap: Option<u64>) -> Self {
        self.max_tile_cell_bytes = cap;
        self
    }

    /// Set [`Self::max_tile_copies`], returning `self` for chaining.
    #[must_use]
    pub const fn with_max_tile_copies(mut self, cap: Option<u64>) -> Self {
        self.max_tile_copies = cap;
        self
    }

    /// Set [`Self::max_nested_work`], returning `self` for chaining.
    #[must_use]
    pub const fn with_max_nested_work(mut self, cap: Option<u64>) -> Self {
        self.max_nested_work = cap;
        self
    }

    /// The limits one run renders under, lowest precedence first: the
    /// defaults, `saved` (the settings file), `lift_all` (a shell's
    /// lift-every-limit switch for this run), then `overrides`, one per
    /// [`Self::NAMES`] entry in that order (a shell's per-limit switches).
    ///
    /// With `saved.off` every limit is lifted and only a saved number caps
    /// one; a saved `default` leaves its limit lifted, because the file
    /// writes `default` for every key nobody set. An override of `default`
    /// is a choice made for this run, so it restores the built-in cap over
    /// `saved.off` and `lift_all` alike.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_render::RenderLimits;
    /// use pdfcer_settings::{LimitSetting, RenderLimitSettings};
    ///
    /// let mut saved = RenderLimitSettings::default();
    /// assert!(RenderLimits::resolve(&saved, false, &[None; 10]).is_default());
    /// saved.off = true;
    /// assert!(RenderLimits::resolve(&saved, false, &[None; 10]).is_off());
    /// saved.set("max_coverage", LimitSetting::At(8));
    /// let limits = RenderLimits::resolve(&saved, false, &[None; 10]);
    /// assert_eq!(limits, RenderLimits::off().with_max_coverage(Some(8)));
    /// ```
    #[must_use]
    pub fn resolve(
        saved: &RenderLimitSettings,
        lift_all: bool,
        overrides: &[Option<LimitSetting>; 10],
    ) -> Self {
        let defaults = Self::default();
        let mut limits = if saved.off { Self::off() } else { defaults };
        for (name, setting) in saved.iter() {
            match setting {
                LimitSetting::Unlimited => limits.set(name, None),
                LimitSetting::At(n) => limits.set(name, Some(n)),
                // `default`, and any spelling added later: the starting value.
                _ => false,
            };
        }
        if lift_all {
            limits = Self::off();
        }
        for (name, setting) in Self::NAMES.iter().zip(overrides) {
            let cap = match setting {
                None => continue,
                Some(LimitSetting::Unlimited) => None,
                Some(LimitSetting::At(n)) => Some(*n),
                Some(_) => defaults.get(name).flatten(),
            };
            limits.set(name, cap);
        }
        limits
    }

    /// The field names. They are also the settings keys and, with `_`
    /// spelled `-`, the CLI flags.
    pub const NAMES: [&'static str; 10] = [
        "max_ps_steps",
        "max_function_work",
        "max_mesh_records",
        "max_mesh_triangles",
        "max_nested_paints",
        "max_page_content",
        "max_coverage",
        "max_tile_cell_bytes",
        "max_tile_copies",
        "max_nested_work",
    ];

    /// The limit named `name` (one of [`Self::NAMES`]), or `None` for a
    /// name that is not a limit.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<Option<u64>> {
        let mut copy = *self;
        copy.slot(name).map(|cap| *cap)
    }

    /// Set the limit named `name`; `false`, and nothing changed, for a name
    /// that is not a limit.
    pub fn set(&mut self, name: &str, cap: Option<u64>) -> bool {
        self.slot(name).map(|slot| *slot = cap).is_some()
    }

    fn slot(&mut self, name: &str) -> Option<&mut Option<u64>> {
        Some(match name {
            "max_ps_steps" => &mut self.max_ps_steps,
            "max_function_work" => &mut self.max_function_work,
            "max_mesh_records" => &mut self.max_mesh_records,
            "max_mesh_triangles" => &mut self.max_mesh_triangles,
            "max_nested_paints" => &mut self.max_nested_paints,
            "max_page_content" => &mut self.max_page_content,
            "max_coverage" => &mut self.max_coverage,
            "max_tile_cell_bytes" => &mut self.max_tile_cell_bytes,
            "max_tile_copies" => &mut self.max_tile_copies,
            "max_nested_work" => &mut self.max_nested_work,
            _ => return None,
        })
    }

    /// The type 4 step cap as the function crate takes it.
    pub(crate) fn ps_steps(&self) -> Option<usize> {
        self.max_ps_steps.map(as_usize)
    }

    /// The mesh record cap; `usize::MAX` when unlimited.
    pub(crate) fn mesh_records(&self) -> usize {
        self.max_mesh_records.map_or(usize::MAX, as_usize)
    }

    /// The mesh triangle cap; `usize::MAX` when unlimited.
    pub(crate) fn mesh_triangles(&self) -> usize {
        self.max_mesh_triangles.map_or(usize::MAX, as_usize)
    }

    /// The tiling cell cap in pixels; `u64::MAX` when unlimited.
    pub(crate) fn tile_cell_pixels(&self) -> u64 {
        self.max_tile_cell_bytes.map_or(u64::MAX, |b| b / 4)
    }
}

fn as_usize(v: u64) -> usize {
    usize::try_from(v).unwrap_or(usize::MAX)
}

impl RenderOptions {
    /// Set [`Self::render_limits`], returning `self` for chaining.
    #[must_use]
    pub const fn with_render_limits(mut self, limits: RenderLimits) -> Self {
        self.render_limits = limits;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: [Option<LimitSetting>; 10] = [None; 10];

    fn saved(off: bool, set: &[(&str, LimitSetting)]) -> RenderLimitSettings {
        let mut s = RenderLimitSettings::default();
        s.off = off;
        for (key, setting) in set {
            assert!(s.set(key, *setting), "{key}");
        }
        s
    }

    #[test]
    fn saved_off_with_no_key_set_lifts_every_limit() {
        assert!(RenderLimits::resolve(&saved(true, &[]), false, &NONE).is_off());
    }

    #[test]
    fn saved_off_with_one_key_set_caps_that_one_alone() {
        for name in RenderLimits::NAMES {
            let s = saved(true, &[(name, LimitSetting::At(7))]);
            let limits = RenderLimits::resolve(&s, false, &NONE);
            for other in RenderLimits::NAMES {
                let want = (other == name).then_some(7);
                assert_eq!(limits.get(other), Some(want), "{name} set, reading {other}");
            }
        }
    }

    #[test]
    fn saved_on_keeps_the_defaults_and_applies_each_key() {
        assert!(RenderLimits::resolve(&saved(false, &[]), false, &NONE).is_default());
        let s = saved(
            false,
            &[
                ("max_ps_steps", LimitSetting::At(20)),
                ("max_coverage", LimitSetting::Unlimited),
            ],
        );
        let want = RenderLimits::default()
            .with_max_ps_steps(Some(20))
            .with_max_coverage(None);
        assert_eq!(RenderLimits::resolve(&s, false, &NONE), want);
    }

    #[test]
    fn the_run_switches_outrank_the_file() {
        let s = saved(false, &[("max_ps_steps", LimitSetting::At(20))]);
        assert!(RenderLimits::resolve(&s, true, &NONE).is_off());
        let mut flags = NONE;
        flags[0] = Some(LimitSetting::Default);
        flags[8] = Some(LimitSetting::At(3));
        let limits = RenderLimits::resolve(&s, false, &flags);
        let want = RenderLimits::default().with_max_tile_copies(Some(3));
        assert_eq!(limits, want, "a default flag restores the built-in cap");
        let lifted = RenderLimits::resolve(&saved(true, &[]), true, &flags);
        let want = RenderLimits::off()
            .with_max_ps_steps(RenderLimits::default().max_ps_steps)
            .with_max_tile_copies(Some(3));
        assert_eq!(lifted, want, "a per-limit flag outranks lift_all");
    }
}
