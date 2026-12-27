//! # Printing — Windows print-system access for `pdfcer`
//!
//! The Reader-parity sweep's largest gap. Acrobat Reader's most-used
//! function after viewing is printing, and pdfcer had **no print code
//! anywhere in the workspace** before this module.
//!
//! ## Why this lives in the CLI crate and not in `pdfcer-core`
//!
//! Printing is the one genuinely platform-bound capability pdfcer needs.
//! `pdfcer-core` and `pdfcer-render` must never gain a platform or
//! windowing dependency — that invariant (project rule 2,
//! `ARCHITECTURE.md` §3) is what keeps the eventual web/WASM fork a
//! shell-crate swap rather than a rewrite, and a `windows` dependency in
//! core would end it as surely as an `egui` one.
//!
//! So the split is: **core rasterises, the shell spools.**
//! `pdfcer_render::render_page` produces an RGBA pixmap from a page on any
//! platform; this module is the Windows-only half that hands those pixels
//! to a printer. The GUI will call the same code for the same reason.
//!
//! The whole module is `#[cfg(windows)]` at its use site, and the
//! `windows` crate is declared under `[target.'cfg(windows)'.dependencies]`
//! so the Linux and macOS CI jobs still compile this crate — a compile
//! signal that the codebase stays platform-clean (R10), never a support
//! claim (R9).
//!
//! ## Not a new dependency
//!
//! The `windows` crate was ALREADY in the workspace tree at 0.62, pulled
//! transitively by eframe/winit, MIT-OR-Apache-2.0, already listed in the
//! generated `THIRD_PARTY_LICENSES.md`. Verified with `cargo tree` before
//! adding rather than assumed — project rule 13 makes classifying a
//! dependency a precondition, and "it was already there" is a claim that
//! has to be checked like any other.
//!
//! ## What this module does NOT do yet, stated plainly
//!
//! # Its own crate, and why not `pdfcer-core`
//!
//! This began as a module inside `pdfcer`. It moved when the GUI
//! needed it, and it moved OUT rather than DOWN.
//!
//! `pdfcer-core` and `pdfcer-render` must not gain a platform dependency:
//! that is the invariant (`ARCHITECTURE.md` §3) which keeps the eventual
//! web/WASM fork a shell-crate swap instead of a rewrite, and a print
//! spooler is about as platform-bound as code gets. Putting it in either
//! would trade a load-bearing property for the convenience of one fewer
//! manifest.
//!
//! The alternative — a copy in each shell — fails for the ordinary
//! reason: two copies of page-placement arithmetic drift, and the
//! symptom is a GUI print that lands differently from a CLI print of the
//! same document, which nobody would look for.
//!
//! So: one crate, two shells, and `windows` confined to the only place
//! in the workspace that talks to a spooler.
//!
//! # Spooling is an irreversible outward-facing act
//!
//! Printing consumes paper, occupies a device other people may share,
//! and cannot be undone. Nothing in this crate starts a job as a side
//! effect of anything else: [`spool`] is the only function that reaches
//! `StartDoc`, and it is reached only from a control an operator
//! deliberately clicked.
//!
//! [`DryRun::Yes`] exists so that the whole path — device context,
//! `DEVMODE`, capability query, placement, rasterisation, the per-page
//! loop — can be exercised and verified without a sheet of paper moving.
//! That is not a testing convenience bolted on afterwards; it is how this
//! code was developed, because the machine it was written on has one
//! printer and its owner was sitting at it.
//!
//! ## The rendering approach, and how it differs from Reader
//!
//! Reader sends **vector and text natively to the print driver**, which
//! RIPs at print time; "Print as Image" is a separate, explicitly-invoked
//! fallback for driver bugs and damaged content
//! (`Acrobat_Features/printing__rendering_pipeline_and_resolution.md`).
//!
//! pdfcer's planned first slice rasterises — i.e. it makes Reader's
//! *fallback* the default. That is an honest limitation, not a hidden
//! one: a raster print of a vector CAD drawing at 300 DPI is visibly
//! coarser than the driver's own RIP would produce, and an operator
//! printing a drawing needs to be told that rather than discovering it on
//! paper. Emitting vector to a GDI device context means a second
//! rendering backend targeting GDI primitives, which is a substantial
//! piece of work and a later slice.
//!
//! Memory is the constraint that decides the default resolution: an A4
//! page at 600 DPI is 4960×7016 px, which at RGBA is ~139 MB for one
//! page. At 300 DPI it is ~35 MB. So a cap exists, and when it binds it
//! is disclosed — pdfcer chose a resolution the operator did not ask for,
//! which is exactly rule 4's territory.

// Panic-free, as in pdfcer-core: page rasters and printer names arrive from
// outside, so a reachable panic is a crash in the operator's print job. Tests
// opt out per module. `unsafe` is not forbidden: the Win32 print API needs it.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

// NOTE: this module is NOT wholly `cfg(windows)`. The page-placement
// math below is pure geometry with no platform dependency, and it is the
// part most worth unit-testing — so it compiles and its tests run on the
// Linux and macOS CI jobs too. Only the spooler-facing half is gated.

// Imposition — N-up, booklet and poster. Pure geometry, deliberately NOT
// `cfg`-gated, for the reason stated in the note above: it is the part
// most worth testing, and gating it would delete its coverage on two of
// three CI jobs without telling anyone.
pub mod imposition;

/// Print-time colour output (composite grey, black-only). Pure, not gated.
pub mod output_color;

/// Print into a printer's RGB or grey ICC profile (X063). Pure, not gated.
pub mod icc_output;

/// Proof printing: simulate a press (CMYK or other) condition on the
/// printer. Pure, not gated.
pub mod icc_proof;

/// The ICC profiles installed on this machine (X064). Not gated: each OS
/// names its own folders.
pub mod icc_profiles;

mod icc_encode;

/// The IPP message codec for network printers. Pure, not gated.
pub mod ipp;

/// Staple, punch, fold and output bin. Pure, not gated.
pub mod finishing;

/// Why a job goes through the driver instead of to the printer as a PDF.
pub mod pdf_direct;

pub mod service;

/// Compose a job's sheets into a new PDF for a printer that reads PDF.
#[cfg(feature = "compose")]
pub mod compose;

// The `DEVMODE` model — the driver's own settings structure, sourced
// from the driver rather than synthesised. Also deliberately NOT
// `cfg`-gated: the amend-a-DEVMODE logic is where the bugs are, it is
// pure byte arithmetic over a documented ABI, and gating it would delete
// its coverage on two of three CI jobs. Only ACQUIRING and USING a
// configuration is Windows-only. See the module's own docs for the
// three-defects-one-cause history that produced it.
mod devmode;
mod listing;
mod metafile;
pub mod private_fonts;
mod probe;
mod queue_port;
mod sheets;

mod caps;
mod configuration;
mod device;
mod error;
mod features;
mod job;
mod placement;
mod spool;
pub use caps::*;
pub use configuration::*;
pub use device::*;
pub use error::*;
pub use features::*;
pub use job::*;
pub use placement::*;
pub use spool::*;

pub use listing::{PrinterName, list_printer_names, list_printers, printer_detail};
pub use probe::{PrinterProbe, PrinterReport, ReportReader};
pub use queue_port::queue_port;

pub use devmode::{
    ConfigurationError, ConfigurationSummary, MAX_CUSTOM_SHEET_TENTHS_MM, PaperForm,
    PaperSelection, PrinterConfiguration,
};

// Un-gated: `PrintError`'s Display impl needs it on every platform. See
// that type's own note for why the error type is not Windows-only.
use std::fmt;

/// One printer the system knows about.
///
/// Not `cfg(windows)`: it holds four `String`/`bool` fields and no Win32
/// handle. Only the code that FILLS it is Windows-only. See [`PrintError`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printer {
    /// The printer's name, as the spooler reports it. This is the string
    /// a caller passes to `--printer`.
    pub name: String,
    /// The driver's name, for disambiguation. Two printers can share a
    /// human-readable name closely enough that an operator cannot tell
    /// which is which; the driver usually distinguishes them.
    pub driver: String,
    /// The port, for the same reason.
    pub port: String,
    /// Whether this is the system default.
    pub is_default: bool,
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::{
        Collate, DeviceGeometry, JobSpec, Orientation, PageSubset, Placement, ScaleMode,
        job_resolution, place_page, plan_job, resolve_orientation, sheet_orientation,
    };

    /// A4 in points.
    const A4: (f64, f64) = (595.0, 842.0);
    /// A Letter sheet's printable area with a typical 1/4-inch hardware
    /// margin all round.
    const LETTER_PRINTABLE: (f64, f64) = (612.0 - 36.0, 792.0 - 36.0);

    /// A `/Rotate 90` page is planned LANDSCAPE, because that is what
    /// the renderer produces.
    ///
    /// The two halves of the program disagreed about this until
    /// 2026-08-18: `render-page` produced a 337x238 pixmap for an A4
    /// with `/Rotate 90` while `print-preview` reported
    /// `size_pt=595.0x842.0`. The placement was computed for the wrong
    /// aspect, `Auto` never turned the sheet, and the blit stretched a
    /// landscape image into a portrait rectangle.
    ///
    /// The assertions that matter are the NEGATIVE ones: 0 and 180 must
    /// NOT swap. A "rotate means transpose" implementation passes the
    /// 90 case and fails those, which is why they are here.
    #[test]
    fn a_rotated_page_is_planned_at_its_displayed_size() {
        assert_eq!(super::displayed_page_size(A4, 90), (842.0, 595.0));
        assert_eq!(super::displayed_page_size(A4, 270), (842.0, 595.0));
        assert_eq!(super::displayed_page_size(A4, 0), A4);
        assert_eq!(super::displayed_page_size(A4, 180), A4);
        // A rotated page's ORIENTATION follows, which is the whole point:
        // before this, `Auto` read the un-turned box and left the sheet
        // portrait for a page that displays landscape.
        assert_eq!(
            resolve_orientation(Orientation::Auto, super::displayed_page_size(A4, 90)),
            Orientation::Landscape
        );
        assert_eq!(
            resolve_orientation(Orientation::Auto, super::displayed_page_size(A4, 180)),
            Orientation::Portrait
        );
    }

    /// Angles a file may contain but a parser has not normalized.
    ///
    /// `Page::rotate` is normalized to {0, 90, 180, 270}, but this is a
    /// PUBLIC function and its caller may not be that parser. A negative
    /// angle is legal in the wild (`/Rotate -90`), and a value that is
    /// not a multiple of 90 cannot be honoured by an axis swap at all —
    /// so it is treated as no rotation rather than rounded to a guess.
    #[test]
    fn out_of_range_rotations_are_reduced_not_trusted() {
        assert_eq!(super::displayed_page_size(A4, 450), (842.0, 595.0));
        assert_eq!(super::displayed_page_size(A4, -90), (842.0, 595.0));
        assert_eq!(super::displayed_page_size(A4, -180), A4);
        assert_eq!(super::displayed_page_size(A4, 360), A4);
        assert_eq!(super::displayed_page_size(A4, 45), A4);
    }

    /// Fit ENLARGES a small page; ShrinkOversized refuses to.
    ///
    /// The single assertion that keeps the two modes distinct. Collapsing
    /// them is the natural simplification, and it silently blows a
    /// business card up to fill a Letter sheet.
    #[test]
    fn fit_enlarges_where_shrink_oversized_refuses_to() {
        let card = (252.0, 144.0);
        let fit = place_page(card, LETTER_PRINTABLE, ScaleMode::Fit);
        let shrink = place_page(card, LETTER_PRINTABLE, ScaleMode::ShrinkOversized);
        assert!(fit.scale > 1.0, "Fit must enlarge: {fit:?}");
        assert!(
            (shrink.scale - 1.0).abs() < f64::EPSILON,
            "ShrinkOversized must never enlarge: {shrink:?}"
        );
    }

    /// The two modes agree when the page is too big — which is the only
    /// case where Shrink has anything to do.
    #[test]
    fn the_two_modes_agree_on_an_oversized_page() {
        let big = (1190.0, 1684.0);
        let fit = place_page(big, LETTER_PRINTABLE, ScaleMode::Fit);
        let shrink = place_page(big, LETTER_PRINTABLE, ScaleMode::ShrinkOversized);
        assert!(fit.scale < 1.0);
        assert!((fit.scale - shrink.scale).abs() < 1e-12);
        assert!(!fit.clipped, "a fitted page must not clip: {fit:?}");
    }

    /// Actual size CLIPS an oversized page, and says so.
    ///
    /// Acrobat clips here silently. Reporting it is the deliberate
    /// divergence: an operator who is about to lose the right-hand column
    /// of a drawing should learn it before the paper comes out.
    #[test]
    fn actual_size_reports_the_clip_acrobat_stays_quiet_about() {
        let big = (1190.0, 1684.0);
        let p = place_page(big, LETTER_PRINTABLE, ScaleMode::ActualSize);
        assert!((p.scale - 1.0).abs() < f64::EPSILON);
        assert!(p.clipped, "content WILL be lost and must be reported");
        // Offsets clamp at zero: an oversized page starts at the printable
        // edge rather than at a negative offset, which would throw away
        // more of it than the paper requires.
        assert_eq!(p.offset_x_pt, 0.0);
        assert_eq!(p.offset_y_pt, 0.0);
    }

    /// A page that fits is centred in the printable area.
    #[test]
    fn a_fitting_page_is_centred() {
        let small = (288.0, 396.0);
        let p = place_page(small, LETTER_PRINTABLE, ScaleMode::ActualSize);
        assert!(!p.clipped);
        assert!((p.offset_x_pt - (LETTER_PRINTABLE.0 - 288.0) / 2.0).abs() < 1e-9);
        assert!((p.offset_y_pt - (LETTER_PRINTABLE.1 - 396.0) / 2.0).abs() < 1e-9);
    }

    /// A custom multiplier is honoured, and a nonsense one degrades to
    /// actual size rather than poisoning device coordinates with a NaN.
    #[test]
    fn a_custom_scale_is_honoured_and_a_nonsense_one_is_not_propagated() {
        let p = place_page(A4, LETTER_PRINTABLE, ScaleMode::Custom(0.5));
        assert!((p.scale - 0.5).abs() < f64::EPSILON);
        for bad in [f64::NAN, f64::INFINITY, 0.0, -2.0] {
            let q: Placement = place_page(A4, LETTER_PRINTABLE, ScaleMode::Custom(bad));
            assert!(q.scale.is_finite() && q.scale > 0.0, "bad={bad} gave {q:?}");
        }
    }

    /// A degenerate page or sheet yields something renderable rather than
    /// a division by zero — and admits it is not right.
    #[test]
    fn degenerate_input_does_not_produce_a_non_finite_scale() {
        for (page, sheet) in [
            ((0.0, 100.0), LETTER_PRINTABLE),
            ((100.0, 0.0), LETTER_PRINTABLE),
            (A4, (0.0, 100.0)),
            (A4, (100.0, -5.0)),
        ] {
            let p = place_page(page, sheet, ScaleMode::Fit);
            assert!(p.scale.is_finite() && p.scale > 0.0, "{p:?}");
            assert!(p.clipped, "a degenerate placement must not claim to fit");
        }
    }

    // ---- job planning ----

    /// Capabilities standing in for a 600-DPI Letter printer with a
    /// quarter-inch unprintable margin all round.
    fn letter_600() -> DeviceGeometry {
        DeviceGeometry {
            dpi: (600, 600),
            printable_pt: (576.0, 756.0),
            physical_pt: (612.0, 792.0),
            offset_pt: (18.0, 18.0),
        }
    }

    fn spec(pages: Vec<usize>, mode: ScaleMode, max_dpi: u32) -> JobSpec {
        JobSpec {
            pages,
            mode,
            max_dpi,
            subset: PageSubset::All,
            reverse: false,
            copies: 1,
            collate: Collate::Collated,
        }
    }

    /// **The render scale already carries the print scale.**
    ///
    /// This is the property that keeps a printed line as sharp as the
    /// same line on screen: the pixels handed to GDI are the size they
    /// will occupy on paper, so the blit is a copy rather than a
    /// resample. If this ever becomes plain `dpi / 72`, output softens
    /// everywhere and nothing else fails.
    #[test]
    fn the_render_scale_folds_in_the_placement_scale() {
        let caps = letter_600();
        // A Letter page shrunk to the printable area: 576/612 ≈ 0.941.
        let plans = plan_job(
            &caps,
            &[(612.0, 792.0)],
            &spec(vec![0], ScaleMode::Fit, 600),
        );
        let p = plans.first().expect("one page planned");
        assert!(p.placement.scale < 1.0, "Fit shrinks a full-bleed page");
        let expected = (600.0 / 72.0) * p.placement.scale;
        assert!(
            (p.render_scale - expected).abs() < 1e-9,
            "render_scale must be dpi/72 × placement.scale, not dpi/72"
        );
    }

    /// The cap binds, is reported, and changes the render scale with it.
    #[test]
    fn the_dpi_cap_binds_and_is_disclosed() {
        let caps = letter_600();
        let res = job_resolution(&caps, &spec(vec![0], ScaleMode::ActualSize, 300));
        assert_eq!(res.dpi, 300);
        assert_eq!(res.device_dpi, 600);
        assert!(res.capped, "300 < 600, so the operator is told");

        let uncapped = job_resolution(&caps, &spec(vec![0], ScaleMode::ActualSize, 1200));
        assert_eq!(uncapped.dpi, 600, "the cap never RAISES beyond the device");
        assert!(!uncapped.capped);
    }

    /// **An asymmetric device renders at its SMALLER axis.**
    ///
    /// 600×300 is real on plotters. Rendering at 600 for a device that
    /// can only place 300 dots vertically makes the driver resample —
    /// which undoes the entire reason for rendering at device
    /// resolution, silently, and on exactly the machines whose output
    /// people care most about.
    #[test]
    fn an_asymmetric_device_renders_at_its_smaller_axis() {
        let caps = DeviceGeometry {
            dpi: (600, 300),
            ..letter_600()
        };
        assert_eq!(
            job_resolution(&caps, &spec(vec![0], ScaleMode::ActualSize, 2400)).dpi,
            300
        );
    }

    /// **A stale page index is skipped, not fatal.**
    ///
    /// A page range is operator input and can name a page a since-edited
    /// document no longer has. Refusing the whole job because one index
    /// is stale is worse than printing what exists and reporting the
    /// count — the operator wanted paper, and nine of ten pages is
    /// recoverable where zero is not.
    #[test]
    fn an_out_of_range_page_is_skipped_rather_than_failing_the_job() {
        let caps = letter_600();
        let sizes = [(612.0, 792.0), (612.0, 792.0)];
        let plans = plan_job(&caps, &sizes, &spec(vec![0, 7, 1], ScaleMode::Fit, 300));
        assert_eq!(plans.len(), 2, "two real pages survive");
        assert_eq!(plans[0].index, 0);
        assert_eq!(plans[1].index, 1, "and the order given is preserved");
    }

    /// The page ORDER in the spec is the print order, including
    /// duplicates and reversals — the shells build ranges, and reverse
    /// order is an option Acrobat offers.
    #[test]
    fn the_planned_order_is_the_requested_order() {
        let caps = letter_600();
        let sizes = [(612.0, 792.0); 3];
        let plans = plan_job(&caps, &sizes, &spec(vec![2, 0, 2], ScaleMode::Fit, 300));
        assert_eq!(
            plans.iter().map(|p| p.index).collect::<Vec<_>>(),
            vec![2, 0, 2]
        );
    }

    /// Mixed page sizes each get their own placement — a document with a
    /// landscape drawing among portrait pages must not scale them all to
    /// the first page's factor.
    #[test]
    fn each_page_is_placed_on_its_own_size() {
        let caps = letter_600();
        let sizes = [(612.0, 792.0), (792.0, 612.0)];
        let plans = plan_job(&caps, &sizes, &spec(vec![0, 1], ScaleMode::Fit, 300));
        assert!(
            (plans[0].placement.scale - plans[1].placement.scale).abs() > 1e-6,
            "a portrait and a landscape page cannot share a fit scale"
        );
    }

    // ---- page sequencing: subset, reverse, copies, collate ----

    fn seq(
        pages: Vec<usize>,
        subset: PageSubset,
        reverse: bool,
        copies: u16,
        collate: Collate,
    ) -> Vec<usize> {
        JobSpec {
            pages,
            mode: ScaleMode::Fit,
            max_dpi: 300,
            subset,
            reverse,
            copies,
            collate,
        }
        .sequence()
    }

    /// **Odd/even is by DOCUMENT page number, not position in the
    /// range.**
    ///
    /// "Pages 2-9, odd" means the pages numbered 3, 5, 7, 9 — what is
    /// printed on the paper — not the first, third and fifth entries of
    /// the range, which would be 2, 4, 6.
    ///
    /// Both readings produce a plausible page count, and one produces
    /// entirely the wrong sheets. That is why this has a test rather
    /// than a comment.
    #[test]
    fn odd_and_even_are_by_document_page_number() {
        // Zero-based 1..=8 is document pages 2..=9.
        let range: Vec<usize> = (1..=8).collect();
        assert_eq!(
            seq(range.clone(), PageSubset::Odd, false, 1, Collate::Collated),
            vec![2, 4, 6, 8],
            "document pages 3,5,7,9"
        );
        assert_eq!(
            seq(range, PageSubset::Even, false, 1, Collate::Collated),
            vec![1, 3, 5, 7],
            "document pages 2,4,6,8"
        );
    }

    /// **Subset is applied BEFORE reverse.**
    ///
    /// "Even pages, reversed" is the even pages in reverse order.
    /// Reversing first and then taking every other entry yields a
    /// different SET — on an even-length range it yields the odd pages.
    #[test]
    fn the_subset_is_taken_before_the_reverse() {
        let range: Vec<usize> = (0..4).collect(); // document pages 1..=4
        assert_eq!(
            seq(range, PageSubset::Even, true, 1, Collate::Collated),
            vec![3, 1],
            "document pages 4 then 2 — not pages 3 and 1"
        );
    }

    /// Collated repeats the whole sequence; uncollated repeats each page.
    #[test]
    fn collation_decides_where_the_copies_go() {
        let range = vec![0, 1, 2];
        assert_eq!(
            seq(range.clone(), PageSubset::All, false, 2, Collate::Collated),
            vec![0, 1, 2, 0, 1, 2]
        );
        assert_eq!(
            seq(range, PageSubset::All, false, 2, Collate::Uncollated),
            vec![0, 0, 1, 1, 2, 2]
        );
    }

    /// **Copies multiply the FINISHED sequence.**
    ///
    /// If copies were applied before the subset, the filter would run
    /// over duplicated pages and collation would have nothing left to
    /// mean. Pinned with all three options at once, because the order of
    /// operations is the only place a defect can hide in code this
    /// short.
    #[test]
    fn copies_apply_to_the_sequence_after_subset_and_reverse() {
        let range: Vec<usize> = (0..4).collect();
        assert_eq!(
            seq(range, PageSubset::Odd, true, 2, Collate::Collated),
            vec![2, 0, 2, 0],
            "odd document pages 1,3 -> reversed 3,1 -> twice"
        );
    }

    /// Zero copies prints once. A job of nothing is never what was
    /// meant, and erroring would be a dialog fault for a value no UI
    /// should have produced.
    #[test]
    fn zero_copies_is_treated_as_one() {
        assert_eq!(
            seq(vec![0, 1], PageSubset::All, false, 0, Collate::Collated),
            vec![0, 1]
        );
    }

    // ---- orientation and the sheet it turns --------------------------
    //
    // The device in these tests is `letter_600()`: a portrait-default
    // Letter printer reporting a 576 × 756 pt printable area inside a
    // 612 × 792 pt sheet. A landscape LETTER page is 792 × 612 pt.

    /// A landscape Letter page, as a document reports it.
    const LANDSCAPE_LETTER: (f64, f64) = (792.0, 612.0);
    /// A portrait Letter page.
    const PORTRAIT_LETTER: (f64, f64) = (612.0, 792.0);
    /// The scale a landscape page gets when the sheet is CORRECTLY
    /// turned: 576 / 612 — the turned sheet's SHORT side over the page's
    /// short side, which is the axis that binds once the long axis has
    /// room. (Not 756/792; the long axis stops being the constraint, which
    /// is the whole reason turning helps.)
    const SCALE_TURNED: f64 = 0.941_176_470_588_235_3;
    /// The scale it got before the sheet was turned: 576 / 792. About 77%
    /// of correct size, centred, with no clip to report it — which is why
    /// this read as a scaling preference rather than a defect.
    const SCALE_UNTURNED: f64 = 0.727_272_727_272_727_3;

    /// **The regression: a landscape page is planned against the
    /// TURNED sheet.**
    ///
    /// `Auto` on a landscape page resolves to landscape, the driver turns
    /// the sheet, and planning must turn with it. Before the fix this
    /// planned 0.7273 against the un-turned 576 × 756 printable area
    /// while the driver printed on 756 × 576 — the page came out at
    /// 0.7273 / 0.9412 ≈ 77% of correct size with a wide empty margin.
    ///
    /// The exact scale is asserted, not merely "it changed": a fix that
    /// rotated by the wrong amount, or rotated the physical sheet and not
    /// the printable area, would also change it.
    #[test]
    fn a_landscape_page_is_planned_against_the_turned_sheet() {
        let device = letter_600().for_orientation(Orientation::Auto, LANDSCAPE_LETTER);
        let plans = plan_job(
            &device,
            &[LANDSCAPE_LETTER],
            &spec(vec![0], ScaleMode::Fit, 600),
        );
        let p = plans.first().expect("one page planned");
        // The SCALE is asserted before the geometry, deliberately: it is
        // the operator-visible symptom, so an ablation of the rotation
        // reports the number that was on paper (0.7273) rather than a
        // pair of sheet dimensions that has to be re-derived into one.
        assert!(
            (p.placement.scale - SCALE_TURNED).abs() < 1e-12,
            "expected {SCALE_TURNED} (576/612), got {}; \
             {SCALE_UNTURNED} means the sheet was not turned",
            p.placement.scale
        );
        assert_eq!(device.printable_pt, (756.0, 576.0), "the sheet turns");
    }

    /// **Portrait FORCED on a landscape page does not turn the sheet.**
    ///
    /// Without this, "always turn for a landscape page" would pass the
    /// test above and be wrong: the operator who picks Portrait is asking
    /// for a landscape drawing on an upright sheet, and gets the
    /// under-scaled placement on purpose.
    #[test]
    fn forcing_portrait_on_a_landscape_page_leaves_the_sheet_upright() {
        let device = letter_600().for_orientation(Orientation::Portrait, LANDSCAPE_LETTER);
        assert_eq!(device, letter_600(), "nothing about the sheet may move");
        let plans = plan_job(
            &device,
            &[LANDSCAPE_LETTER],
            &spec(vec![0], ScaleMode::Fit, 600),
        );
        let p = plans.first().expect("one page planned");
        assert!(
            (p.placement.scale - SCALE_UNTURNED).abs() < 1e-12,
            "expected {SCALE_UNTURNED} (576/792), got {}",
            p.placement.scale
        );
    }

    /// **The identity case: a portrait page on a portrait device is
    /// untouched.**
    ///
    /// Without this a helper that swapped unconditionally would pass
    /// every other test here — the two above only pin the cases where a
    /// turn is or is not wanted, not the case where the answer is "do
    /// nothing".
    #[test]
    fn a_portrait_page_on_a_portrait_device_changes_nothing() {
        for requested in [Orientation::Auto, Orientation::Portrait] {
            assert_eq!(
                letter_600().for_orientation(requested, PORTRAIT_LETTER),
                letter_600(),
                "{requested:?} on an upright sheet must be the identity"
            );
        }
    }

    /// **Rotation is relative to the DEVICE's default, not to
    /// portrait.**
    ///
    /// Landscape-default devices are real — wide-format plotters and
    /// label printers ship that way, and any driver's properties page can
    /// set it. A helper that turned "whenever the job is landscape" would
    /// turn a sheet that was already turned, producing a PORTRAIT
    /// printable area for a landscape job: the original bug, with the
    /// sign flipped, on exactly the hardware this project's operator uses.
    #[test]
    fn a_landscape_default_device_does_not_turn_for_a_landscape_job() {
        let plotter = DeviceGeometry {
            dpi: (600, 600),
            printable_pt: (756.0, 576.0),
            physical_pt: (792.0, 612.0),
            offset_pt: (18.0, 18.0),
        };
        assert_eq!(plotter.default_orientation(), Orientation::Landscape);
        assert_eq!(
            plotter.for_orientation(Orientation::Landscape, LANDSCAPE_LETTER),
            plotter,
            "already landscape — nothing to turn"
        );
        assert_eq!(
            plotter.for_orientation(Orientation::Auto, LANDSCAPE_LETTER),
            plotter,
            "and Auto resolves to the same thing"
        );
        // The other direction still turns, and turns the other way.
        let upright = plotter.for_orientation(Orientation::Portrait, LANDSCAPE_LETTER);
        assert_eq!(upright.printable_pt, (576.0, 756.0));
        assert_eq!(upright.physical_pt, (612.0, 792.0));
    }

    /// **An ASYMMETRIC margin turns with the sheet, and not by a plain
    /// swap.**
    ///
    /// The margins belong to the paper path, so they stay on the same
    /// physical edges while the coordinate system turns around them:
    /// left→top, top→right, right→bottom, bottom→left. For a 612 × 792
    /// sheet with a 576 × 700 printable area at offset (12, 36) the
    /// bottom margin is 792 − 36 − 700 = 56, so the turned offset is
    /// (56, 12).
    ///
    /// Asserted on an asymmetric offset because every wrong version of
    /// this — a plain component swap `(36, 12)`, or leaving the offset
    /// alone — is INVISIBLE on the symmetric margins every office printer
    /// reports. A test written on a square margin cannot fail.
    #[test]
    fn an_asymmetric_margin_turns_with_the_sheet() {
        let device = DeviceGeometry {
            dpi: (600, 600),
            printable_pt: (576.0, 700.0),
            physical_pt: (612.0, 792.0),
            offset_pt: (12.0, 36.0),
        };
        let turned = device.for_orientation(Orientation::Landscape, PORTRAIT_LETTER);
        assert_eq!(turned.physical_pt, (792.0, 612.0));
        assert_eq!(turned.printable_pt, (700.0, 576.0));
        assert_eq!(
            turned.offset_pt,
            (56.0, 12.0),
            "bottom margin becomes left, left margin becomes top — \
             a plain swap would give (36, 12)"
        );
        // The margin ring is intact: what was the top margin (36) is now
        // the right margin.
        let right = turned.physical_pt.0 - turned.offset_pt.0 - turned.printable_pt.0;
        assert!((right - 36.0).abs() < 1e-12, "top margin must become right");
        // And turning back is the identity, which is what makes this one
        // rotation rather than two independently-guessed ones.
        assert_eq!(
            turned.for_orientation(Orientation::Portrait, PORTRAIT_LETTER),
            device,
            "turning out and back must return the sheet it started on"
        );
    }

    /// The DPI does NOT turn with the sheet.
    ///
    /// `LOGPIXELSX`/`LOGPIXELSY` describe the engine's dot pitch, not the
    /// page. Swapping them on an asymmetric device (600 × 300 is real on
    /// plotters) would mis-size every rasterisation, and the only symptom
    /// would be a stretched print.
    #[test]
    fn the_resolution_does_not_turn_with_the_sheet() {
        let device = DeviceGeometry {
            dpi: (600, 300),
            ..letter_600()
        };
        assert_eq!(
            device
                .for_orientation(Orientation::Landscape, LANDSCAPE_LETTER)
                .dpi,
            (600, 300)
        );
    }

    /// A square sheet reads as portrait, matching `resolve_orientation`'s
    /// reading of a square page — so a square page on a square sheet asks
    /// for no turn.
    #[test]
    fn a_square_sheet_reads_as_portrait() {
        assert_eq!(sheet_orientation((612.0, 612.0)), Orientation::Portrait);
        assert_eq!(sheet_orientation((792.0, 612.0)), Orientation::Landscape);
        assert_eq!(sheet_orientation((612.0, 792.0)), Orientation::Portrait);
    }

    /// **The orientation page is the first page SENT, not `pages[0]`.**
    ///
    /// A reversed job sends its last page first. If the geometry rotation
    /// resolved `Auto` from `pages[0]` while the `DEVMODE` resolved it
    /// from the first page sent, the two would disagree on exactly the
    /// jobs that mix page shapes — the driver turning a sheet pdfcer
    /// planned flat, which is this whole defect by a different route.
    #[test]
    fn the_orientation_page_is_the_first_page_sent() {
        let sizes = [PORTRAIT_LETTER, LANDSCAPE_LETTER];
        let mut s = spec(vec![0, 1], ScaleMode::Fit, 600);
        assert_eq!(s.first_page_pt(&sizes), PORTRAIT_LETTER);
        s.reverse = true;
        assert_eq!(
            s.first_page_pt(&sizes),
            LANDSCAPE_LETTER,
            "reversed, the landscape page is sent first and decides the sheet"
        );
        // An empty job falls back rather than forcing an Option on
        // callers for a case that cannot reach paper.
        assert_eq!(
            spec(vec![], ScaleMode::Fit, 600).first_page_pt(&sizes),
            super::US_LETTER_PORTRAIT_PT
        );
    }
}

// ---------------------------------------------------------------------------
// Job planning — the arithmetic both shells share
// ---------------------------------------------------------------------------

/// The Windows-only half of the settings path, tested WITHOUT a device.
///
/// # Why these tests are worth having even though a printer is not
///
/// Everything that decides WHAT to send is reachable without opening a
/// device: resolving each sheet's setup, deciding whether a `DEVMODE` is
/// needed at all, and amending one are pure. Only the fetch and the
/// `ResetDC` need hardware, and those are verified end-to-end against a
/// real device instead — the substitution is stated here rather than
/// left implicit, because a reader is entitled to know which half a
/// green suite covers.
///
/// The alternative — a test that names a printer and skips when it is
/// absent — reports success while testing nothing, which is the failure
/// mode this project has caught repeatedly.
#[cfg(all(test, windows))]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod windows_settings_tests {
    use super::{
        DMBIN_FORMSOURCE_VALUE, DeviceSettings, Duplex, Orientation, PageBitmap, PaperSelection,
        Placement, PrintError, PrinterConfiguration, SettingsSource, Sheet, SheetSetup, job_base,
        resolve_sheet_setups, setup_is_explicit, setup_needs_devmode,
    };

    /// A4 portrait, in points.
    const A4: (f64, f64) = (595.0, 842.0);
    /// A3 landscape — the drawing sheet behind the title page.
    const A3_LANDSCAPE: (f64, f64) = (1190.0, 842.0);

    /// A one-pixel stand-in. The pixels are irrelevant to every decision
    /// under test; the `page_pt` is not, and that is the point.
    fn bitmap(page_pt: (f64, f64)) -> PageBitmap {
        PageBitmap {
            width: 1,
            height: 1,
            rgba: vec![0, 0, 0, 255],
            placement: Placement {
                scale: 1.0,
                offset_x_pt: 0.0,
                offset_y_pt: 0.0,
                clipped: false,
            },
            page_pt,
        }
    }

    /// The property the `pdfcer-gui` shell reported as missing.
    ///
    /// A CAD export — an A4 portrait title sheet followed by A3
    /// landscape drawings — must resolve to BOTH orientations, in order.
    /// Before 2026-08-18 every sheet took page 1's answer.
    #[test]
    fn auto_resolves_orientation_per_sheet_not_once_for_the_job() {
        let title = bitmap(A4);
        let drawing = bitmap(A3_LANDSCAPE);
        let setup = SheetSetup::default();
        let sheets = [
            Sheet {
                bitmap: &title,
                setup,
                metafile: None,
            },
            Sheet {
                bitmap: &drawing,
                setup,
                metafile: None,
            },
            Sheet {
                bitmap: &drawing,
                setup,
                metafile: None,
            },
        ];
        let resolved = resolve_sheet_setups(&sheets);
        assert_eq!(
            resolved
                .iter()
                .map(|s| s.orientation)
                .collect::<Vec<Orientation>>(),
            vec![
                Orientation::Portrait,
                Orientation::Landscape,
                Orientation::Landscape
            ],
            "Auto must read each sheet's own shape"
        );
        // And the run is collapsed: two distinct setups, not three.
        let mut distinct: Vec<SheetSetup> = Vec::new();
        for setup in &resolved {
            if !distinct.contains(setup) {
                distinct.push(*setup);
            }
        }
        assert_eq!(distinct.len(), 2, "one ResetDC, not two");
    }

    /// An explicit orientation is honoured verbatim on every sheet — a
    /// landscape page does NOT force a turn when the operator said
    /// portrait.
    #[test]
    fn an_explicit_orientation_is_not_second_guessed_per_sheet() {
        let drawing = bitmap(A3_LANDSCAPE);
        let sheets = [Sheet {
            bitmap: &drawing,
            setup: SheetSetup {
                orientation: Orientation::Portrait,
                paper: PaperSelection::DeviceDefault,
            },
            metafile: None,
        }];
        assert_eq!(
            resolve_sheet_setups(&sheets)[0].orientation,
            Orientation::Portrait
        );
    }

    /// The regression guard for the defect written up as
    /// `a_disturb_nothing_by_default_guard_can_silently_disable_the_default_behaviour_it_is_guarding.md`:
    /// at DEFAULT settings, a landscape sheet on a portrait-default
    /// device still needs a `DEVMODE`, because `Auto` resolving to
    /// landscape IS a change even though nothing was "set".
    #[test]
    fn a_landscape_sheet_needs_a_devmode_even_at_default_settings() {
        let landscape = SheetSetup {
            orientation: Orientation::Landscape,
            paper: PaperSelection::DeviceDefault,
        };
        let portrait = SheetSetup::default();
        assert!(setup_needs_devmode(
            DeviceSettings::default(),
            landscape,
            Orientation::Portrait
        ));
        // …and the genuinely-nothing-to-do case still says nothing.
        assert!(!setup_needs_devmode(
            DeviceSettings::default(),
            SheetSetup {
                orientation: Orientation::Portrait,
                ..portrait
            },
            Orientation::Portrait
        ));
        // A landscape-DEFAULT device is the mirror image, and gets the
        // opposite answers. A test written only on a portrait device
        // would pass with the comparison hard-coded to portrait.
        assert!(!setup_needs_devmode(
            DeviceSettings::default(),
            landscape,
            Orientation::Landscape
        ));
        assert!(setup_needs_devmode(
            DeviceSettings::default(),
            portrait,
            Orientation::Landscape
        ));
    }

    /// `DM_DUPLEX` is gated on something actually differing, so an
    /// `Auto` turn cannot cancel a driver's own duplex default.
    #[test]
    fn an_orientation_only_turn_is_not_explicit() {
        assert!(!setup_is_explicit(
            DeviceSettings::default(),
            SheetSetup {
                orientation: Orientation::Landscape,
                paper: PaperSelection::DeviceDefault,
            }
        ));
        // A per-SHEET paper selection makes it explicit even though
        // `settings` is untouched — the case a whole-struct comparison
        // against `settings` alone would miss.
        assert!(setup_is_explicit(
            DeviceSettings::default(),
            SheetSetup {
                orientation: Orientation::Portrait,
                paper: PaperSelection::Form(9),
            }
        ));
        assert!(setup_is_explicit(
            DeviceSettings {
                duplex: Duplex::LongEdge,
                ..DeviceSettings::default()
            },
            SheetSetup::default()
        ));
    }

    /// A caller-supplied configuration is used as the base and reported
    /// as the caller's. Reached with a printer name that does not exist,
    /// which PROVES no driver call happened on this path.
    #[test]
    fn a_caller_supplied_configuration_is_the_base_and_is_reported_as_such() {
        let supplied = PrinterConfiguration::blank("phantom");
        let (base, source) =
            job_base("phantom", Some(&supplied)).expect("a supplied configuration needs no device");
        assert_eq!(source, SettingsSource::CallerSupplied);
        assert_eq!(base, supplied);
    }

    /// A configuration from a different device is refused rather than
    /// sent: its private tail is another driver's private format.
    #[test]
    fn a_configuration_from_another_device_is_refused() {
        let foreign = PrinterConfiguration::blank("some other printer");
        let err = job_base("phantom", Some(&foreign)).expect_err("a foreign one must be refused");
        assert!(matches!(err, PrintError::Configuration(_)));
    }

    /// The amend a sheet actually gets: orientation and paper from the
    /// SHEET, tray from the job.
    #[test]
    fn a_sheet_configuration_carries_the_sheets_own_orientation_and_paper() {
        let settings = DeviceSettings {
            pick_tray_by_page_size: true,
            ..DeviceSettings::default()
        };
        let setup = SheetSetup {
            orientation: Orientation::Landscape,
            paper: PaperSelection::Form(8),
        };
        let mut config = PrinterConfiguration::blank("phantom");
        config.apply(
            setup.orientation,
            setup.paper,
            settings.pick_tray_by_page_size,
            setup_is_explicit(settings, setup).then_some(settings.duplex),
        );
        let summary = config.summary();
        assert_eq!(summary.orientation, Some(Orientation::Landscape));
        assert_eq!(summary.paper_form_id, Some(8));
        assert!(summary.picks_tray_by_size);
    }

    /// `DMBIN_FORMSOURCE` is written into a signed member and compared
    /// against an unsigned capability array, so it exists twice in this
    /// crate. The `devmode` module asserts its copy against the real
    /// constant; this asserts the other one against the same source.
    #[test]
    fn dmbin_formsource_agrees_across_its_two_representations() {
        use windows::Win32::Graphics::Gdi::DMBIN_FORMSOURCE;
        assert_eq!(u32::from(DMBIN_FORMSOURCE_VALUE), DMBIN_FORMSOURCE);
    }
}
