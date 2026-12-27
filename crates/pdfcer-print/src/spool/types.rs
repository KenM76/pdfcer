//! What a spool takes and reports: bitmaps, sheets and the job report.

use super::*;

/// One page's pixels, ready to place on a sheet.
///
/// The caller rasterises. This crate does device setup, placement and
/// blitting, and knows nothing about PDF — which is why it does not
/// depend on `pdfcer-render`.
///
/// That split is deliberate rather than incidental: a printing crate
/// that also rendered would need the whole render stack to be testable,
/// and the interesting failures here (a wrong `DEVMODE`, an upside-down
/// DIB, a job left open on an error path) have nothing to do with PDF.
#[derive(Debug, Clone)]
pub struct PageBitmap {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// RGBA8, row-major, top row first — the layout `tiny_skia::Pixmap`
    /// produces, so the caller hands over `pixmap.data().to_vec()`
    /// unchanged.
    pub rgba: Vec<u8>,
    /// Where this page lands on the sheet, from [`place_page`].
    pub placement: Placement,
    /// The page's size in PDF points, for the placement arithmetic.
    pub page_pt: (f64, f64),
}

/// How ONE sheet is fed: which way up, and on what paper.
///
/// # Why these two and not the whole of [`DeviceSettings`]
///
/// They are the two that describe the SHEET's shape, and they are the
/// two a mixed document genuinely varies. Duplex and tray describe how
/// the job is FED — nothing has asked to vary them mid-job, and a
/// `DMDUP_SIMPLEX` asserted part-way would silently cancel a driver's
/// own duplex default, which is a defect this crate has already had
/// once. They stay job-wide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SheetSetup {
    /// Which way up. [`Orientation::Auto`] is resolved by
    /// [`spool_sheets`] against the sheet's own `page_pt` — which is
    /// right for a plain page and WRONG for an imposed one, where
    /// `page_pt` is the printable area rather than a source page, so an
    /// n-up or booklet caller resolves it itself.
    pub orientation: Orientation,
    /// Which sheet to feed.
    pub paper: PaperSelection,
}

/// One sheet of a job: its pixels, and the setup they need.
///
/// # Why the bitmap is borrowed
///
/// A rasterised page is megabytes — an A4 sheet at 300 DPI is about
/// 35 MB of RGBA — and [`spool`] builds one of these per page from a
/// slice it does not own. Owning the bitmap here would make the
/// compatibility path copy the whole job.
///
/// No `PartialEq`: [`PageBitmap`] has none, and deriving one that
/// compared several megabytes of pixels per call would be a trap wearing
/// a common trait's name (`C-COMMON-TRAITS` wants the traits that make
/// sense, not all of them).
#[derive(Debug, Clone, Copy)]
pub struct Sheet<'a> {
    /// The page's pixels and its placement on the sheet, already
    /// computed by the caller against THIS sheet's geometry.
    pub bitmap: &'a PageBitmap,
    /// How this sheet is fed.
    pub setup: SheetSetup,
    /// The page as an Enhanced Metafile, played onto the sheet in place of
    /// the bitmap. When set, `bitmap` supplies only the placement and page
    /// size, and its pixels are not read.
    pub metafile: Option<&'a [u8]>,
}

/// Whether [`spool`] actually starts a print job.
///
/// # Not a testing convenience — the development mode
///
/// [`DryRun::Yes`] performs every step except the four that reach the
/// spooler (`StartDoc`, `StartPage`, `EndPage`, `EndDoc`) and the blit.
/// It opens the device context, reads the real device's resolution and
/// printable area, computes placement for every page, and walks the
/// whole loop.
///
/// So the things that actually go wrong — a printer name that does not
/// resolve, a device that reports a printable area smaller than the
/// caller assumed, a page whose scaled size clips, an arithmetic slip in
/// the DIB header — all surface without a sheet of paper moving.
///
/// This exists because the machine this was written on has one printer
/// and its owner was sitting at it. That constraint produced a better
/// design than unlimited paper would have: the expensive, irreversible
/// step is isolated behind one flag rather than woven through the
/// function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DryRun {
    /// Do everything except start a job. Nothing prints.
    Yes,
    /// Start a real job on a real device. **Consumes paper.**
    No,
}

/// What a spool attempt did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpoolReport {
    /// Pages sent, or that would have been sent under [`DryRun::Yes`].
    pub pages: usize,
    /// Whether a job was actually started.
    pub printed: bool,
    /// The device's reported resolution.
    pub dpi: (i32, i32),
    /// Pages whose placement reported [`Placement::clipped`].
    ///
    /// Reported rather than refused: an operator may legitimately want a
    /// page cropped to the sheet, and Acrobat clips silently. pdfcer
    /// clips and SAYS so — the operator's standing ruling that parity is
    /// a floor.
    pub clipped_pages: usize,
    /// The job's spooler ID, when one was started.
    pub job_id: Option<u32>,
    /// How many DISTINCT sheet setups the job used.
    ///
    /// `1` for an ordinary job. More means the device was reconfigured
    /// mid-job — pages that print a different way up, or on different
    /// paper — which is worth reporting because it is not visible in a
    /// page count and it is the operator's evidence that
    /// [`Orientation::Auto`] did the per-page thing its documentation
    /// promises.
    pub sheet_setups: usize,
    /// Where the `DEVMODE` this job was sent with came from.
    ///
    /// The disclosure that a shell owes the operator under project
    /// rule 4: pdfcer may have had to fall back to a synthesised
    /// configuration, and that changes what a driver-level setting can
    /// mean. Silence about it is exactly the shape the `pick_tray`
    /// defect had — a job that succeeds either way.
    pub settings_source: SettingsSource,
}

/// Where the `DEVMODE` a job was sent with came from.
///
/// # Why this is reported rather than assumed
///
/// pdfcer writes at most four members of a `DEVMODE`. Everything else a
/// device does — media type, quality, stapling, output bin, the whole
/// vendor-private half — lives in the driver's own configuration, which
/// pdfcer carries through untouched *when it has one*. Whether it had one
/// is therefore a fact about what the job could possibly honour, and it
/// is not visible from the printed page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsSource {
    /// No `DEVMODE` was sent at all: nothing pdfcer controls differs from
    /// what the device is already set to, so the device's own defaults
    /// apply in full. The cheapest and most conservative case, and the
    /// common one.
    #[default]
    DeviceDefault,
    /// The driver's own current settings were fetched and amended. The
    /// normal case for a job that changes anything.
    DriverSupplied,
    /// A configuration the CALLER supplied — from
    /// [`edit_printer_configuration`] or a stored file — was amended.
    CallerSupplied,
    /// The driver would not report its settings, so pdfcer sent a
    /// SYNTHESISED `DEVMODE` carrying only what it sets itself.
    ///
    /// The job prints. What is lost is everything the driver holds that
    /// pdfcer does not model, because a synthesised structure has no
    /// driver-private tail to carry it in. A shell must say so: this is
    /// pdfcer having chosen something the operator did not ask for.
    Synthesised,
}
