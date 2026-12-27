//! A print job: what to print, and its resolution into sheets.

use super::*;

/// What to print, in the caller's terms.
///
/// # Why planning is separate from rendering
///
/// Both shells need the same answer to "at what scale, and where on the
/// sheet, does page N land, and what resolution should it be rendered
/// at" — and that arithmetic is the part that drifts when it is written
/// twice. The symptom of drift here is a GUI print landing differently
/// from a CLI print of the same document at the same settings, which
/// nobody would think to compare.
///
/// So the arithmetic lives here and the RENDERING stays in the shells.
/// That keeps this crate free of `pdfcer-render` — see the crate docs on
/// why a printing crate that also rendered would need the whole render
/// stack to be testable, when the failures worth testing here (a wrong
/// `DEVMODE`, an upside-down DIB, a job left open) have nothing to do
/// with PDF.
#[derive(Debug, Clone, PartialEq)]
pub struct JobSpec {
    /// Zero-based page indices, in the order they should print.
    pub pages: Vec<usize>,
    /// How each page is sized onto the sheet.
    pub mode: ScaleMode,
    /// Upper bound on rendering resolution, in DPI.
    ///
    /// A MEMORY bound, not a quality preference: an A4 page at 600 DPI is
    /// 4960×7016 px, about 139 MB at RGBA for one page. Whoever sets it
    /// is choosing a number the operator did not, so both shells disclose
    /// it when it binds (rule 4).
    pub max_dpi: u32,
    /// Odd/even filtering, applied over [`Self::pages`].
    pub subset: PageSubset,
    /// Print the sequence back to front.
    pub reverse: bool,
    /// How many copies. Zero is treated as one — a job of nothing is
    /// never what an operator meant, and refusing it would be a dialog
    /// error for a value no UI should have allowed.
    pub copies: u16,
    /// Copy ordering.
    pub collate: Collate,
}

/// Which of the selected pages actually print (Acrobat's odd/even
/// subset filter).
///
/// Applied AFTER the range, and composing with it rather than replacing
/// it — "pages 1-10, even only" is a thing an operator asks for, and a
/// design where the subset replaced the range would make that
/// unexpressible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageSubset {
    /// Every page in the range.
    #[default]
    All,
    /// Odd pages by their 1-based DOCUMENT number, not their position in
    /// the range.
    ///
    /// This distinction is the whole reason the field is documented: an
    /// operator printing "2-9, odd" means document pages 3, 5, 7, 9 —
    /// the numbers printed on the paper — not the first, third and fifth
    /// entries of the range. Getting it wrong produces a plausible page
    /// count and the wrong sheets, which is the hardest kind of wrong to
    /// notice.
    Odd,
    /// Even pages, by document number, same reasoning.
    Even,
}

/// How multiple copies are ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Collate {
    /// 1,2,3, 1,2,3 — whole documents, in order.
    #[default]
    Collated,
    /// 1,1, 2,2, 3,3 — all copies of each page together.
    ///
    /// Faster on most hardware because the page is rasterised once per
    /// position rather than once per copy, and the order a stapler
    /// wants.
    Uncollated,
}

impl JobSpec {
    /// Expand `pages` into the actual print sequence: subset filtered,
    /// reversed if asked, then multiplied by copies in the chosen order.
    ///
    /// # Order of operations, and why it is this one
    ///
    /// Subset, then reverse, then copies. Each step is defined on the
    /// result of the previous, and the order is not arbitrary:
    ///
    /// - **Subset before reverse**, because "even pages, reversed" means
    ///   the even pages in reverse order. Reversing first and then taking
    ///   every other entry would yield a different set entirely — odd
    ///   pages, on an even-length range.
    /// - **Copies last**, because a copy is a copy of the finished
    ///   sequence. Multiplying first would let the subset filter run over
    ///   duplicated pages, and `Collate` would have nothing left to mean.
    ///
    /// Written down because all three steps are one-liners and the ORDER
    /// is the only place a defect can hide.
    #[must_use]
    pub fn sequence(&self) -> Vec<usize> {
        let mut seq: Vec<usize> = self
            .pages
            .iter()
            .copied()
            .filter(|&i| match self.subset {
                PageSubset::All => true,
                // `i` is zero-based; the operator's page number is `i+1`.
                PageSubset::Odd => (i + 1) % 2 == 1,
                PageSubset::Even => (i + 1) % 2 == 0,
            })
            .collect();
        if self.reverse {
            seq.reverse();
        }
        let copies = self.copies.max(1);
        match self.collate {
            Collate::Collated => seq
                .iter()
                .copied()
                .cycle()
                .take(seq.len() * copies as usize)
                .collect(),
            Collate::Uncollated => seq
                .iter()
                .flat_map(|&i| std::iter::repeat_n(i, copies as usize))
                .collect(),
        }
    }

    /// The page whose shape decides the whole job's orientation.
    ///
    /// # Why this is a method and not "just index page 0"
    ///
    /// A `DEVMODE` applies to the entire job, so exactly one page can
    /// decide [`Orientation::Auto`], and `build_devmode` has already
    /// chosen which: the first page SENT. That is not `pages[0]` — the
    /// sequence may be subset-filtered, reversed, or repeated for
    /// copies, so the first page sent is `sequence()[0]`.
    ///
    /// Both shells call this rather than reaching for an index of their
    /// own, because the geometry rotation ([`DeviceGeometry::for_orientation`])
    /// and the `DEVMODE` must resolve `Auto` from the SAME page. If they
    /// disagree — a reversed job of a portrait first page and a landscape
    /// last one is enough — the driver turns a sheet pdfcer planned flat,
    /// which is the defect the rotation was added to fix, reintroduced by
    /// a different route.
    ///
    /// `page_sizes` is in DOCUMENT order, indexed by the values in
    /// [`Self::pages`].
    ///
    /// Falls back to US Letter portrait for a job with no pages, matching
    /// `build_devmode`'s own fallback. Such a job spools nothing, so the
    /// value is never printed against; it exists so neither caller has to
    /// carry an `Option` for a case that cannot reach paper.
    ///
    /// ```
    /// use pdfcer_print::{Collate, JobSpec, PageSubset, ScaleMode};
    ///
    /// let sizes = [(612.0, 792.0), (792.0, 612.0)];
    /// let mut spec = JobSpec {
    ///     pages: vec![0, 1],
    ///     mode: ScaleMode::Fit,
    ///     max_dpi: 300,
    ///     subset: PageSubset::All,
    ///     reverse: false,
    ///     copies: 1,
    ///     collate: Collate::Collated,
    /// };
    /// assert_eq!(spec.first_page_pt(&sizes), (612.0, 792.0));
    ///
    /// // Reversed, the LAST page is sent first and decides the sheet.
    /// spec.reverse = true;
    /// assert_eq!(spec.first_page_pt(&sizes), (792.0, 612.0));
    /// ```
    #[must_use]
    pub fn first_page_pt(&self, page_sizes: &[(f64, f64)]) -> (f64, f64) {
        self.sequence()
            .first()
            .and_then(|&i| page_sizes.get(i).copied())
            .unwrap_or(US_LETTER_PORTRAIT_PT)
    }
}

/// The page size assumed when a job names none.
///
/// Shared by [`JobSpec::first_page_pt`] and `build_devmode` so the two
/// cannot fall back differently — a divergence that would only ever
/// appear on an empty job, i.e. never in a way anyone could observe, and
/// would then be inherited by whatever asked next.
pub const US_LETTER_PORTRAIT_PT: (f64, f64) = (612.0, 792.0);

/// Where one page lands, and how big to render it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PagePlan {
    /// The page this describes, as given in [`JobSpec::pages`].
    pub index: usize,
    /// Placement on the sheet.
    pub placement: Placement,
    /// The scale to rasterise at, in device pixels per PDF point.
    ///
    /// # It already carries the print scale, deliberately
    ///
    /// This is `dpi / 72 × placement.scale`, so the pixels handed to the
    /// spooler are already the size they will occupy on paper and the
    /// blit is a 1:1 copy.
    ///
    /// The alternative — render at device resolution and let
    /// `StretchDIBits` scale — resamples twice, once in the renderer's
    /// own transform and once in GDI's, and the visible result is a
    /// printed line softer than the same line on screen. On a CAD
    /// drawing, whose value is thin lines, that is the difference the
    /// operator would notice first.
    pub render_scale: f64,
}

/// The resolution a job will render at, and whether the cap bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobResolution {
    /// The DPI actually used.
    pub dpi: u32,
    /// The device's own resolution, before the cap.
    pub device_dpi: u32,
    /// Whether [`JobSpec::max_dpi`] reduced it — the case that must be
    /// disclosed, because pdfcer chose a number the operator did not.
    pub capped: bool,
}

impl JobResolution {
    /// Rough memory cost of ONE page at the DEVICE's resolution, in
    /// megabytes, for a US-Letter sheet at RGBA.
    ///
    /// Approximate on purpose, and the figure a disclosure quotes: an
    /// operator deciding whether to raise the cap needs an order of
    /// magnitude, not a precise number for a page size they may not be
    /// printing.
    #[must_use]
    pub const fn uncapped_page_mb(self) -> u64 {
        (self.device_dpi as u64 * self.device_dpi as u64 * 8 * 11 * 4) / 1_000_000
    }
}

/// The device geometry planning needs, with no platform type in it.
///
/// # Why not just take `PrinterCaps`
///
/// `PrinterCaps` is `cfg(windows)` — it is what a Win32 driver reported.
/// The planning arithmetic is pure geometry, and this module's own note
/// says that half stays un-gated so it compiles and TESTS on the Linux
/// and macOS CI jobs.
///
/// Taking `PrinterCaps` here would have quietly moved the most
/// test-worthy code in the crate behind a `cfg` that CI does not build —
/// the tests would still pass on Windows and simply stop existing
/// elsewhere, which is the kind of coverage loss nothing reports.
///
/// # It carries the WHOLE sheet, not only the printable area
///
/// `physical_pt` and `offset_pt` are here even though `plan_job` reads
/// neither, and that is deliberate. They are what a preview needs to
/// draw the sheet and the margin inside it, and — more importantly —
/// they are what [`Self::for_orientation`] needs in order to turn the
/// sheet correctly. A type holding only `printable_pt` cannot rotate
/// itself: the unprintable margins are not recoverable from the
/// printable size alone, so the rotation would have to be written a
/// second time by whoever holds the rest, which is exactly the drift
/// this type exists to prevent.
///
/// # Orientation is not optional here, and that is the whole point
///
/// This used to be reachable through an infallible
/// `From<&PrinterCaps>`, which copied `printable_pt` verbatim. That
/// conversion was a trap: [`printer_caps`] reads the device's DEFAULT
/// `DEVMODE`, so on a portrait-default printer it reports a PORTRAIT
/// printable area — and a job whose `DEVMODE` sets landscape prints on a
/// sheet that has been turned. Planning against the un-turned area
/// under-scales every page (a Letter page on a Letter sheet planned at
/// 0.727 instead of 0.941, about 77% of correct size, with a wide empty
/// margin and no clip to report it).
///
/// The `From` impl is gone rather than documented, because a wrong
/// answer that is one `.into()` away will be reached again. The only
/// route from a `PrinterCaps` to a `DeviceGeometry` is
/// [`Self::from_caps`], which cannot be called without stating the
/// job's orientation and its first page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeviceGeometry {
    /// Resolution in dots per inch, horizontal and vertical.
    pub dpi: (u32, u32),
    /// The printable area in points — smaller than the sheet by the
    /// unprintable margins the driver reports.
    pub printable_pt: (f64, f64),
    /// The full sheet in points.
    pub physical_pt: (f64, f64),
    /// Where the printable area begins relative to the sheet corner, in
    /// points — the top-left unprintable margin.
    pub offset_pt: (f64, f64),
}

/// Resolve the rendering resolution for a job.
#[must_use]
pub fn job_resolution(device: &DeviceGeometry, spec: &JobSpec) -> JobResolution {
    // The SMALLER axis, not an average: a device with asymmetric
    // resolution (600×300 is real on some plotters) must not be rendered
    // at a resolution one axis cannot reproduce, because the driver then
    // resamples and undoes the point of rendering at device resolution.
    let smaller = device.dpi.0.min(device.dpi.1);
    let dpi = smaller.min(spec.max_dpi);
    JobResolution {
        dpi,
        device_dpi: smaller,
        capped: dpi < smaller,
    }
}

/// Plan every page of a job.
///
/// `page_sizes` is indexed by the document's page order, in PDF points.
/// Indices in [`JobSpec::pages`] that fall outside it are SKIPPED rather
/// than erroring: a page range is operator input, and a job that refuses
/// wholesale because one index is stale is worse than one that prints
/// what it can and reports the count.
#[must_use]
pub fn plan_job(
    device: &DeviceGeometry,
    page_sizes: &[(f64, f64)],
    spec: &JobSpec,
) -> Vec<PagePlan> {
    let resolution = job_resolution(device, spec);
    spec.sequence()
        .into_iter()
        .filter_map(|index| {
            let size = *page_sizes.get(index)?;
            let placement = place_page(size, device.printable_pt, spec.mode);
            Some(PagePlan {
                index,
                placement,
                render_scale: (f64::from(resolution.dpi) / 72.0) * placement.scale,
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Driver settings (DEVMODE)
// ---------------------------------------------------------------------------
