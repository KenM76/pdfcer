//! Which render limits shaped a page, as data a shell reads without
//! matching the wording of a note.

use crate::RenderLimits;

/// One render limit, by its position in [`RenderLimits::NAMES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Limit {
    PsSteps,
    FunctionWork,
    MeshRecords,
    MeshTriangles,
    NestedPaints,
    PageContent,
    Coverage,
    TileCellBytes,
    TileCopies,
    NestedWork,
}

impl Limit {
    /// The limit's name: its [`RenderLimits::NAMES`] entry.
    pub(crate) fn name(self) -> &'static str {
        RenderLimits::NAMES
            .get(self as usize)
            .copied()
            .unwrap_or_default()
    }
}

/// The render limits that cut content from a page or drew part of it
/// coarser. Each is named by its [`RenderLimits::NAMES`] entry, which is
/// also its settings key.
///
/// A limit is in the set whenever it shaped the page, including when the
/// note that words it was dropped because the note list was full.
///
/// # Examples
///
/// ```
/// use pdfcer_render::LimitsReached;
///
/// let mut reached = LimitsReached::default();
/// assert!(reached.is_empty());
/// assert!(reached.insert("max_coverage"));
/// assert!(!reached.insert("max_bogus"));
/// assert!(reached.contains("max_coverage"));
/// assert_eq!(reached.names().collect::<Vec<_>>(), ["max_coverage"]);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct LimitsReached(u16);

impl LimitsReached {
    /// Whether no limit shaped the page.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Whether the limit called `name` shaped the page; `false` for a name
    /// that is not a limit.
    #[must_use]
    pub fn contains(self, name: &str) -> bool {
        bit(name).is_some_and(|b| self.0 & b != 0)
    }

    /// The limits in the set, in [`RenderLimits::NAMES`] order.
    pub fn names(self) -> impl Iterator<Item = &'static str> {
        RenderLimits::NAMES
            .into_iter()
            .enumerate()
            .filter(move |(i, _)| self.0 & (1 << i) != 0)
            .map(|(_, name)| name)
    }

    /// Add the limit called `name`; `false`, changing nothing, when `name`
    /// is not a limit.
    pub fn insert(&mut self, name: &str) -> bool {
        let found = bit(name);
        self.0 |= found.unwrap_or(0);
        found.is_some()
    }

    /// Add `limit`.
    pub(crate) fn mark(&mut self, limit: Limit) {
        self.0 |= 1 << limit as u16;
    }
}

fn bit(name: &str) -> Option<u16> {
    let at = RenderLimits::NAMES.iter().position(|n| *n == name)?;
    Some(1 << at)
}

impl std::ops::BitOr for LimitsReached {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl std::ops::BitOrAssign for LimitsReached {
    fn bitor_assign(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

impl std::fmt::Debug for LimitsReached {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.names()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_limit_marks_its_own_name() {
        let all = [
            Limit::PsSteps,
            Limit::FunctionWork,
            Limit::MeshRecords,
            Limit::MeshTriangles,
            Limit::NestedPaints,
            Limit::PageContent,
            Limit::Coverage,
            Limit::TileCellBytes,
            Limit::TileCopies,
            Limit::NestedWork,
        ];
        let want = [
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
        let mut union = LimitsReached::default();
        for (limit, name) in all.into_iter().zip(want) {
            let mut one = LimitsReached::default();
            one.mark(limit);
            assert_eq!(one.names().collect::<Vec<_>>(), [name]);
            union |= one;
        }
        assert_eq!(union.names().collect::<Vec<_>>(), want);
        assert_eq!(format!("{:?}", LimitsReached::default()), "{}");
    }
}
