//! The image size-limit figures in a page's [`Diagnostics`]: images refused
//! for size, and images drawn from a reduced decode.

use std::cmp::Reverse;

use super::Diagnostics;
use crate::image::{LimitRefusal, ReducedDecode};

/// What [`Diagnostics::largest_reduction`] is ordered by: most declared
/// pixels, then fewest decoded pixels, then the sizes themselves, so the
/// kept one does not depend on the order page parts are merged in.
type ReductionRank = (u64, Reverse<u64>, (u32, u32), (u32, u32));

fn reduction_rank(r: &ReducedDecode) -> ReductionRank {
    let area = |(w, h): (u32, u32)| u64::from(w) * u64::from(h);
    (
        area(r.declared),
        Reverse(area(r.decoded)),
        r.declared,
        r.decoded,
    )
}

impl Diagnostics {
    /// Keep `refusal` in [`Diagnostics::largest_over_limit`] if it is the
    /// largest for its limit.
    pub(super) fn note_over_limit(&mut self, refusal: LimitRefusal) {
        match self
            .largest_over_limit
            .iter_mut()
            .find(|r| r.limit == refusal.limit)
        {
            Some(kept) if kept.needed >= refusal.needed => {}
            Some(kept) => *kept = refusal,
            None => self.largest_over_limit.push(refusal),
        }
    }

    /// Count one draw of an image from a reduced decode, with its note.
    pub(super) fn note_reduced(&mut self, reduced: ReducedDecode) {
        self.images_reduced += 1;
        self.keep_largest_reduction(reduced);
        self.note_image(&reduced.to_string());
    }

    fn keep_largest_reduction(&mut self, reduced: ReducedDecode) {
        if self
            .largest_reduction
            .is_none_or(|kept| reduction_rank(&kept) < reduction_rank(&reduced))
        {
            self.largest_reduction = Some(reduced);
        }
    }

    /// Add `other`'s size-limit counts and keep the larger of each largest.
    pub(super) fn merge_image_limits(&mut self, other: &Self) {
        self.images_over_limit += other.images_over_limit;
        for refusal in &other.largest_over_limit {
            self.note_over_limit(*refusal);
        }
        self.images_reduced += other.images_reduced;
        if let Some(reduced) = other.largest_reduction {
            self.keep_largest_reduction(reduced);
        }
    }
}

#[cfg(test)]
mod tests {
    use pdfcer_image_codec::SizeLimit;

    use super::*;

    fn reduced(declared: u32, decoded: u32) -> ReducedDecode {
        ReducedDecode {
            declared: (declared, declared),
            decoded: (decoded, decoded),
        }
    }

    fn part(draws: &[ReducedDecode]) -> Diagnostics {
        let mut d = Diagnostics::default();
        for r in draws {
            d.note_reduced(*r);
        }
        d
    }

    /// A nested part's reductions are summed and the larger largest kept,
    /// whichever side holds it.
    #[test]
    fn a_merge_sums_reductions_and_keeps_the_largest() {
        let (small, big) = (reduced(200, 100), reduced(400, 100));
        for (first, second) in [(small, big), (big, small)] {
            let mut page = part(&[first, first]);
            page.merge(part(&[second]));
            assert_eq!(page.images_reduced, 3);
            assert_eq!(page.largest_reduction, Some(big));
        }
        let mut page = Diagnostics::default();
        page.merge(part(&[small]));
        assert_eq!(
            (page.images_reduced, page.largest_reduction),
            (1, Some(small))
        );
        page.merge(Diagnostics::default());
        assert_eq!(
            (page.images_reduced, page.largest_reduction),
            (1, Some(small))
        );
    }

    /// Between two images of one declared size the coarser decode is the
    /// larger reduction.
    #[test]
    fn equal_declared_sizes_keep_the_coarser_decode() {
        let (fine, coarse) = (reduced(400, 200), reduced(400, 50));
        assert_eq!(part(&[fine, coarse]).largest_reduction, Some(coarse));
        assert_eq!(part(&[coarse, fine]).largest_reduction, Some(coarse));
    }

    #[test]
    fn a_merge_still_carries_the_refusals() {
        let refusal = |needed| LimitRefusal {
            limit: SizeLimit::MemoryBudget,
            needed,
            allowed: 1,
        };
        let mut page = Diagnostics {
            images_over_limit: 1,
            ..Diagnostics::default()
        };
        page.note_over_limit(refusal(10));
        let mut nested = Diagnostics {
            images_over_limit: 2,
            ..Diagnostics::default()
        };
        nested.note_over_limit(refusal(30));
        page.merge(nested);
        assert_eq!(page.images_over_limit, 3);
        assert_eq!(page.largest_over_limit, vec![refusal(30)]);
        assert_eq!(page.images_reduced, 0);
    }
}
