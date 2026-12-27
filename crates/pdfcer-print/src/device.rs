//! Device settings: orientation, duplex and the device geometry they produce.

use super::*;

/// Which way up the sheet is fed.
///
/// # `Auto` is per-page — and for a while this said so and was not
///
/// Acrobat's default computes orientation **for each page** within one
/// job: a document mixing portrait text with a landscape drawing gets
/// both, from one command. That is the behaviour worth matching, and
/// **it is what [`spool_sheets`] does** — one `DEVMODE` per contiguous
/// run of same-orientation sheets, applied with `ResetDC` between pages.
///
/// Until 2026-08-18 this heading made that claim and the code did not
/// honour it. [`resolve_orientation`] is per-page-capable and was called
/// twice, both times for the whole job, because a `DEVMODE` handed to
/// `CreateDC` applies until something changes it and nothing did. A CAD
/// export — an A4 portrait title sheet followed by A3 landscape
/// drawings — printed every sheet in whichever orientation page 1
/// resolved to. It was reported from outside, by the `pdfcer-gui` shell,
/// which noticed the divergence by reading this comment and then the
/// call sites.
///
/// Which entry point a caller uses decides which behaviour it gets, and
/// that is stated rather than left to be discovered:
///
/// - [`spool_sheets`] — per-sheet. The caller supplies each sheet's
///   resolved orientation, having planned its placement against that
///   sheet's own geometry.
/// - [`spool`] and [`spool_with_config`] — per-job, resolved from the
///   one page the caller nominates. Unchanged, because a caller that
///   imposes several source pages onto one sheet has exactly one
///   orientation by construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Orientation {
    /// Choose per page from its own aspect ratio.
    #[default]
    Auto,
    /// Force portrait.
    Portrait,
    /// Force landscape.
    Landscape,
}

/// Two-sided printing.
///
/// # Driver-gated, never simulated
///
/// Acrobat does not software-simulate duplex, and neither does pdfcer. A
/// printer that cannot do it will not be made to by reordering pages and
/// asking the operator to reinsert the stack: that is a workflow with a
/// documented mis-assembly failure mode, and offering it as though it
/// were duplex would be claiming a capability the hardware does not
/// have.
///
/// [`Duplex::Simplex`] is not "the default" so much as "what a device
/// that cannot duplex does". `supports_duplex` on the capabilities is
/// what a shell must consult before offering the control at all (R83).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Duplex {
    /// One side only.
    #[default]
    Simplex,
    /// Two-sided, flipped on the long edge — the usual "book" binding.
    LongEdge,
    /// Two-sided, flipped on the short edge — "notepad" binding.
    ShortEdge,
}

/// Driver-level settings applied to the device before the job starts.
///
/// # Why these are separate from [`JobSpec`]
///
/// Everything in `JobSpec` is arithmetic pdfcer performs itself — which
/// pages, at what scale, in what order. Everything here is a request to
/// the DRIVER, which may refuse it. The two fail differently: a scale
/// pdfcer computes is exact, and a duplex setting a device declines is a
/// job that silently comes out single-sided.
///
/// Keeping them apart means the shells can report the second kind
/// honestly rather than presenting both as though pdfcer controlled them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeviceSettings {
    /// Sheet orientation.
    pub orientation: Orientation,
    /// Two-sided printing, if the device supports it.
    pub duplex: Duplex,
    /// Ask the driver to pick the input tray from each page's size
    /// rather than using its default tray.
    ///
    /// The operator-facing companion to a document's own
    /// `/PickTrayByPDFSize` viewer preference: this is the per-job
    /// override of the same idea.
    ///
    /// Reaches the driver as `dmDefaultSource = DMBIN_FORMSOURCE`,
    /// which is answered by the driver's own Form-to-Tray Assignment
    /// table. A device that does not list that bin cannot honour it —
    /// [`DeviceFeatures::form_source_bin`] is what a shell
    /// consults before offering the control (R83), because a job that
    /// silently came out of the default tray looks identical to one
    /// where the request was never made.
    pub pick_tray_by_page_size: bool,
    /// Which sheet to feed.
    ///
    /// [`PaperSelection::DeviceDefault`] says nothing, and the device
    /// prints on whatever its own Windows preferences are set to — which
    /// was pdfcer's ONLY behaviour until 2026-08-18, and left an operator
    /// no route to a different sheet but to leave pdfcer, open Devices
    /// and Printers, change the default, and come back.
    ///
    /// [`crate::printer_forms`] enumerates what a device actually
    /// offers; nothing here validates a form id against that list,
    /// deliberately — the driver is the authority on its own forms and a
    /// second opinion in this crate would be one more thing to drift.
    pub paper: PaperSelection,
}

/// The size a page is DISPLAYED at, from its box and its `/Rotate`.
///
/// # Why the print path may not use the media box directly
///
/// `/Rotate` (ISO 32000-1 Table 30) is a clockwise DISPLAY rotation: a
/// 595 x 842 portrait page with `/Rotate 90` is shown, and printed, as
/// an 842 x 595 landscape one. `pdfcer-render` honours it and produces a
/// pixmap with the axes swapped.
///
/// Every consumer of a rasterised page in this crate therefore has to
/// agree with the renderer about which way round the page is, and until
/// 2026-08-18 the shells did not: they took `page_sizes` straight off
/// `media_box` and ignored `/Rotate` entirely. Three things went wrong
/// at once on a rotated page, and only the third is visible:
///
/// 1. [`resolve_orientation`] read the UNROTATED box, so
///    [`Orientation::Auto`] never turned the sheet for a page that
///    displays landscape;
/// 2. [`place_page`] computed a scale and an offset for the wrong aspect
///    ratio, so `clipped` was decided against the wrong rectangle too;
/// 3. the blit stretched a landscape pixmap into a portrait rectangle,
///    which comes out of the printer visibly distorted.
///
/// Measured on a `/Rotate 90` A4: `pdfcer render-page` produced
/// 337 x 238 px while `print-preview` reported `size_pt=595.0x842.0`.
/// The two halves of one program disagreed about the shape of the page.
///
/// A 180-degree rotation swaps nothing, which is exactly why a
/// naive "rotate means transpose" is wrong and this takes the angle
/// rather than a boolean.
///
/// ```
/// use pdfcer_print::displayed_page_size;
///
/// let a4 = (595.0, 842.0);
/// assert_eq!(displayed_page_size(a4, 0), a4);
/// assert_eq!(displayed_page_size(a4, 90), (842.0, 595.0));
/// assert_eq!(displayed_page_size(a4, 180), a4);
/// assert_eq!(displayed_page_size(a4, 270), (842.0, 595.0));
/// // Out-of-range angles are reduced, not trusted: a file may say 450.
/// assert_eq!(displayed_page_size(a4, 450), (842.0, 595.0));
/// // And a value that is not a multiple of 90 cannot be honoured by an
/// // axis swap, so it is treated as no rotation rather than guessed at.
/// assert_eq!(displayed_page_size(a4, 45), a4);
/// ```
#[must_use]
pub fn displayed_page_size(media_box_pt: (f64, f64), rotate_degrees: i32) -> (f64, f64) {
    // `Page::rotate` is normalized to {0, 90, 180, 270} by the parser,
    // but this is a public function and a caller may hand over whatever
    // a file said. Reducing here rather than trusting the caller keeps
    // the two from disagreeing, and costs one modulo.
    let quarter_turns = rotate_degrees.rem_euclid(360) / 90;
    if rotate_degrees.rem_euclid(90) != 0 {
        return media_box_pt;
    }
    if quarter_turns % 2 == 1 {
        (media_box_pt.1, media_box_pt.0)
    } else {
        media_box_pt
    }
}

/// The orientation a page will actually print at.
///
/// Landscape when the page is wider than it is tall — the only sensible
/// reading of `Auto`, and the one that keeps a mixed document upright
/// throughout instead of rotating the drawing to match the text.
#[must_use]
pub fn resolve_orientation(requested: Orientation, page_pt: (f64, f64)) -> Orientation {
    match requested {
        Orientation::Auto => {
            if page_pt.0 > page_pt.1 {
                Orientation::Landscape
            } else {
                Orientation::Portrait
            }
        }
        explicit => explicit,
    }
}

/// The orientation a SHEET is already in, from its own proportions.
///
/// # Why the device's default is derived rather than assumed portrait
///
/// [`printer_caps`] reports whatever the driver's default `DEVMODE`
/// says, and that default is not always portrait: wide-format plotters
/// and label printers ship landscape-default, and an operator can set a
/// landscape default on any printer from the driver's own properties
/// page. Rotation is therefore RELATIVE — the sheet turns only when the
/// job's orientation differs from the one the reported geometry is
/// already in.
///
/// Hard-coding "portrait" here would be right on the common case and
/// silently wrong on the machines whose owners notice, and it would fail
/// in the worse direction: it would turn a sheet that was already turned.
///
/// A square sheet is reported [`Orientation::Portrait`], matching
/// [`resolve_orientation`]'s reading of a square page. The two must
/// agree, or a square page on a square sheet would ask for a rotation
/// that changes nothing but shifts every asymmetric margin.
///
/// ```
/// use pdfcer_print::{Orientation, sheet_orientation};
///
/// assert_eq!(sheet_orientation((612.0, 792.0)), Orientation::Portrait);
/// assert_eq!(sheet_orientation((792.0, 612.0)), Orientation::Landscape);
/// // A square sheet reads upright, matching `resolve_orientation`.
/// assert_eq!(sheet_orientation((612.0, 612.0)), Orientation::Portrait);
/// ```
#[must_use]
pub fn sheet_orientation(physical_pt: (f64, f64)) -> Orientation {
    if physical_pt.0 > physical_pt.1 {
        Orientation::Landscape
    } else {
        Orientation::Portrait
    }
}

impl DeviceGeometry {
    /// The orientation this geometry was reported in.
    ///
    /// See [`sheet_orientation`] for why this is read off the sheet
    /// rather than assumed.
    #[must_use]
    pub fn default_orientation(self) -> Orientation {
        sheet_orientation(self.physical_pt)
    }

    /// This geometry as the DRIVER will present it for a job that
    /// requests `requested` and whose first page is `first_page_pt`.
    ///
    /// # The bug this exists to make unrepresentable
    ///
    /// Orientation reaches the device as `DEVMODE::dmOrientation`, which
    /// turns the SHEET. Everything pdfcer computes about where a page
    /// lands — [`place_page`], [`plan_job`], every `imposition` layout,
    /// and the GUI preview — is computed against a printable area that
    /// [`printer_caps`] read from the device's DEFAULT `DEVMODE`. If the
    /// job's orientation differs from that default and nobody turns the
    /// geometry, the two halves describe different sheets: the driver
    /// prints on 756 × 576 pt while pdfcer planned for 576 × 756 pt. A
    /// Letter page then fits at 0.727 rather than 0.941 — 77% of correct
    /// size, centred, with no clip and nothing to report. It looks like a
    /// scaling preference rather than a defect, which is why it survived.
    ///
    /// This is the ONE place that rotation is written. Every planning
    /// site and the preview take their geometry from here, because two
    /// independently-written rotations eventually disagree and the
    /// disagreement is invisible until it reaches paper.
    ///
    /// # The job has ONE orientation, so it takes ONE page
    ///
    /// A `DEVMODE` applies to the whole job — per-page orientation would
    /// need a `ResetDC` between pages and is not built (see
    /// `build_devmode`). `first_page_pt` is therefore the FIRST page of
    /// the job, the same page `build_devmode` resolves from. Passing a
    /// different one would put the preview and the driver back into
    /// disagreement, which is this bug again in a new place.
    ///
    /// # Why `offset_pt` rotates too, and not by a plain swap
    ///
    /// `offset_pt` is the top-left unprintable margin. The unprintable
    /// margins belong to the PAPER PATH — the gripper edge, the leading
    /// edge — so they stay on the same physical edges of the sheet while
    /// the driver turns the coordinate system around them.
    ///
    /// Win32 landscape puts the drawing origin at what was the sheet's
    /// bottom-left corner, so a sheet point `(x, y)` is addressed as
    /// `(H − y, x)` where `H` is the portrait sheet height. Mapping the
    /// printable rectangle `[ox, ox+w] × [oy, oy+h]` through that gives
    ///
    /// ```text
    /// offset' = (H − oy − h,  ox)      printable' = (h, w)
    /// ```
    ///
    /// — the original BOTTOM margin becomes the new left margin, and the
    /// original LEFT margin becomes the new top margin. The whole ring of
    /// margins turns together (left→top, top→right, right→bottom,
    /// bottom→left), which is the property to check this against.
    ///
    /// A plain component swap `(oy, ox)` is the tempting wrong answer and
    /// is **invisible on a symmetric sheet** — every office printer has
    /// equal margins, so it would pass every test written on one and
    /// misplace every page by the margin difference on a plotter, which
    /// is precisely the hardware this project's operator prints on.
    ///
    /// The inverse mapping is applied when a landscape-default device is
    /// asked for portrait, so `for_orientation` is a true involution
    /// between the two states rather than a one-way turn.
    ///
    /// ```
    /// use pdfcer_print::{DeviceGeometry, Orientation, ScaleMode, place_page};
    ///
    /// // A portrait-default Letter printer, quarter-inch margins.
    /// let device = DeviceGeometry {
    ///     dpi: (600, 600),
    ///     printable_pt: (576.0, 756.0),
    ///     physical_pt: (612.0, 792.0),
    ///     offset_pt: (18.0, 18.0),
    /// };
    /// let landscape_page = (792.0, 612.0);
    ///
    /// // `Auto` on a landscape page turns the sheet. The page then fits
    /// // at 576/612 — the turned sheet's short side over the page's short
    /// // side, which is the binding axis — instead of 576/792, which is
    /// // what the un-turned sheet forced.
    /// let turned = device.for_orientation(Orientation::Auto, landscape_page);
    /// assert_eq!(turned.printable_pt, (756.0, 576.0));
    /// let fitted = place_page(landscape_page, turned.printable_pt, ScaleMode::Fit);
    /// assert!((fitted.scale - 576.0 / 612.0).abs() < 1e-12);
    /// let untouched = place_page(landscape_page, device.printable_pt, ScaleMode::Fit);
    /// assert!((untouched.scale - 576.0 / 792.0).abs() < 1e-12);
    ///
    /// // Forcing portrait leaves the sheet alone, deliberately.
    /// assert_eq!(device.for_orientation(Orientation::Portrait, landscape_page), device);
    /// ```
    #[must_use]
    pub fn for_orientation(self, requested: Orientation, first_page_pt: (f64, f64)) -> Self {
        let target = resolve_orientation(requested, first_page_pt);
        let current = self.default_orientation();
        if target == current {
            return self;
        }
        let (pw, ph) = self.physical_pt;
        let (aw, ah) = self.printable_pt;
        let (ox, oy) = self.offset_pt;
        // Which of the two quarter-turns depends on which way the sheet
        // is going. Both are derived in the doc comment above; each is
        // the other's inverse, so turning a sheet out and back returns
        // the geometry it started with.
        let offset_pt = match target {
            // Portrait-reported sheet, landscape job: origin moves to the
            // portrait bottom-left corner.
            Orientation::Landscape => (ph - oy - ah, ox),
            // Landscape-reported sheet, portrait job: the inverse turn.
            Orientation::Auto | Orientation::Portrait => (oy, pw - ox - aw),
        };
        Self {
            dpi: self.dpi,
            // DPI does NOT swap with the sheet. `LOGPIXELSX`/`LOGPIXELSY`
            // are the device's addressable dot pitch, which is a property
            // of the engine and not of the page's orientation. Swapping
            // them would mis-size every rasterisation on an asymmetric
            // device (600×300 is real on plotters) in a way that only
            // shows up as a stretched print.
            printable_pt: (ah, aw),
            physical_pt: (ph, pw),
            offset_pt,
        }
    }

    /// Build planning geometry from a Win32 device, turned for the job.
    ///
    /// The only route from [`PrinterCaps`] to a `DeviceGeometry`. It
    /// takes the orientation and the job's first page because it must:
    /// see the type docs for what the infallible conversion this replaced
    /// got wrong.
    #[must_use]
    pub fn from_caps(
        caps: &PrinterCaps,
        requested: Orientation,
        first_page_pt: (f64, f64),
    ) -> Self {
        Self {
            dpi: (caps.dpi_x, caps.dpi_y),
            printable_pt: caps.printable_pt,
            physical_pt: caps.physical_pt,
            offset_pt: caps.offset_pt,
        }
        .for_orientation(requested, first_page_pt)
    }
}
