//! `print`'s options that change only the printed copy (colour, a header
//! or footer line) and its several-files loop. The file on disk is never
//! written: stamps go on the in-memory session, colour on the raster.

use std::path::{Path, PathBuf};

use pdfcer_core::edit::{EditError, EditSession, PrintDecoration};
use pdfcer_pagemarks::printer_marks::PrinterMarks;
use pdfcer_pagemarks::running_text::{RunningText, RunningTextAlign, RunningTextKind};
use pdfcer_print::output_color::{OutputColor, apply_output_color};

use crate::exit;
use crate::print::CommentsArg;

/// clap's usage-error code.
pub(crate) const USAGE: u8 = 2;

/// `--color` on `print`.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ColorArg {
    /// As the document is coloured.
    #[default]
    Color,
    /// Composite grey: each colour printed as its brightness.
    Grayscale,
    /// Every mark that is not white prints solid black.
    BlackOnly,
}

/// `--edge-antialiasing` on `print`, `render-page` and `export-image`.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum EdgeAaArg {
    /// Seamless below 300 DPI, hard edges at 300 DPI and above. The
    /// default.
    #[default]
    Auto,
    /// Smooth every edge one shape at a time, as Acrobat does on screen.
    /// Shapes that touch can leave a faint seam where they meet.
    On,
    /// Hard edges at every resolution.
    Off,
    /// Smooth edges with no seam where shapes touch: drawn hard-edged at
    /// four times the resolution and averaged down. About 16x the work.
    Seamless,
}

/// The resolution from which `--edge-antialiasing auto` draws hard edges
/// instead of supersampling: at 300 DPI a stair-step is under a tenth of a
/// millimetre, and supersampling would cost 16x for nothing visible.
pub(crate) const EDGE_AA_AUTO_OFF_DPI: u32 = 300;

impl EdgeAaArg {
    /// The render setting this choice means at `dpi`.
    pub(crate) fn at_dpi(self, dpi: u32) -> pdfcer_render::EdgeAntialiasing {
        use pdfcer_render::EdgeAntialiasing as E;
        match self {
            Self::Auto if dpi < EDGE_AA_AUTO_OFF_DPI => E::Supersampled,
            Self::Auto | Self::Off => E::Off,
            Self::On => E::On,
            Self::Seamless => E::Supersampled,
        }
    }
}

/// `--header-align` / `--footer-align` on `print`.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum AlignArg {
    /// Left end of the edge.
    Left,
    /// Centred.
    #[default]
    Center,
    /// Right end of the edge.
    Right,
}

impl AlignArg {
    const fn core(self) -> RunningTextAlign {
        match self {
            Self::Left => RunningTextAlign::Left,
            Self::Center => RunningTextAlign::Center,
            Self::Right => RunningTextAlign::Right,
        }
    }
}

/// One `--marks` entry on `print`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum MarkArg {
    /// Crop marks at the trim box corners.
    Trim,
    /// Bleed marks at the bleed box corners.
    Bleed,
    /// Registration targets.
    Registration,
    /// Colour bars.
    ColorBars,
    /// File name and page number.
    Info,
    /// Every mark.
    All,
}

/// The printed-copy-only options of one `print` run.
#[derive(Clone, Debug, Default)]
pub(crate) struct PrintOutput {
    pub color: ColorArg,
    /// `--printer-profile` / `--proof-profile`, resolved.
    pub printer_colour: Option<crate::print_icc::IccPrint>,
    pub header: Option<(String, AlignArg)>,
    pub footer: Option<(String, AlignArg)>,
    pub marks: Vec<MarkArg>,
    pub separations: bool,
    pub print_as_image: bool,
    /// `--vector-transparency`: flat transparency printed as vector regions.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub vector_transparency: bool,
    /// `--vector-shadings`: smooth shadings printed as vector triangles.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub vector_shadings: bool,
    /// `--print-text`: how a vector page's text is sent.
    pub print_text: crate::print_vector::PrintTextArg,
    pub finishing: pdfcer_print::finishing::Finishing,
    // Read only by the `#[cfg(windows)]` print path.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub edge_antialiasing: EdgeAaArg,
    /// `route=driver fallback=<reason>` for a `--pdf-direct auto` job that
    /// fell back, appended to the driver's report line.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub route: Option<String>,
}

// Consumed only by the `#[cfg(windows)]` `cmd_print`; pure, so compiled and
// tested everywhere.
#[cfg_attr(not(windows), allow(dead_code))]
impl PrintOutput {
    /// Whether `--print-text outlines` was given.
    pub(crate) fn text_as_outlines(&self) -> bool {
        self.print_text == crate::print_vector::PrintTextArg::Outlines
    }

    /// The core marks request, or `None` when no `--marks` were given.
    /// `label` starts the information line.
    pub(crate) fn printer_marks(&self, label: &str) -> Option<PrinterMarks> {
        if self.marks.is_empty() {
            return None;
        }
        let mut m = PrinterMarks::none(label);
        for mark in &self.marks {
            match mark {
                MarkArg::Trim => m.trim = true,
                MarkArg::Bleed => m.bleed = true,
                MarkArg::Registration => m.registration = true,
                MarkArg::ColorBars => m.color_bars = true,
                MarkArg::Info => m.page_info = true,
                MarkArg::All => m = PrinterMarks::all(label),
            }
        }
        Some(m)
    }

    /// The engine's decoration request: header, footer, then marks.
    fn decoration(&self, label: &str) -> PrintDecoration {
        let mut d = PrintDecoration::default();
        for (kind, line) in [
            (RunningTextKind::Header, &self.header),
            (RunningTextKind::Footer, &self.footer),
        ] {
            if let Some((text, align)) = line {
                let mut stamp = RunningText::new(kind, text.clone());
                stamp.align = align.core();
                d.running_text.push(stamp);
            }
        }
        d.marks = self.printer_marks(label);
        d
    }

    /// The `--comments` scope to render `session` with once it is stamped.
    ///
    /// `fields-only` skips all page content, which would drop the header,
    /// footer and marks with it. So when any of them is asked for, the
    /// copy's pages are emptied first ([`EditSession::clear_page_content`],
    /// keeping only form-field annotations) and the job renders with
    /// `document`: the decoration is then the only page content. Call it
    /// before [`Self::stamp`].
    pub(crate) fn fields_only_scope(
        &self,
        session: &mut EditSession,
        comments: CommentsArg,
    ) -> Result<CommentsArg, EditError> {
        if comments != CommentsArg::FieldsOnly || self.decoration("").is_empty() {
            return Ok(comments);
        }
        let scope = comments.to_scope();
        session.page_ops_mut().clear_page_content(|subtype| {
            scope.paints_class(pdfcer_render::AnnotationClass::of_subtype(subtype))
        })?;
        Ok(CommentsArg::Document)
    }

    /// Stamp the header, footer and printer's marks onto `session` (never
    /// saved) through `session.output_mut().decorate_for_print`. `label` names the
    /// file in the marks' information line. Returns the lines saying what
    /// the printed copy carries.
    pub(crate) fn stamp(
        &self,
        session: &mut EditSession,
        label: &str,
    ) -> Result<Vec<String>, EditError> {
        let decoration = self.decoration(label);
        let report = session.output_mut().decorate_for_print(&decoration)?;
        let mut notes = Vec::new();
        for (stamp, out) in decoration.running_text.iter().zip(&report.running_text) {
            notes.push(format!(
                "printed copy only: {} \"{}\" on {} page(s); the file is unchanged.",
                stamp.kind.subtype().to_ascii_lowercase(),
                out.first_label,
                out.pages.len()
            ));
        }
        if let Some(out) = &report.marks {
            notes.push(format!(
                "printed copy only: printer's marks on {} page(s), each page grown by up to {} pt per side and its content cut to its bleed box.",
                out.pages.len(),
                out.grown_by
            ));
            if !out.trim_assumed.is_empty() {
                notes.push(format!(
                    "{} page(s) have no trim box; their crop box was taken as the trim.",
                    out.trim_assumed.len()
                ));
            }
        }
        Ok(notes)
    }

    /// Recolour the rendered sheets: `--color`, then the ICC conversion.
    /// Returns the lines saying so.
    pub(crate) fn recolor(
        &self,
        sheets: &mut [pdfcer_print::PageBitmap],
    ) -> Result<Vec<String>, pdfcer_print::icc_output::ProfileError> {
        let mut notes = Vec::new();
        let mode = match self.color {
            ColorArg::Color => None,
            ColorArg::Grayscale => Some(OutputColor::Grayscale),
            ColorArg::BlackOnly => Some(OutputColor::BlackOnly),
        };
        if let Some(mode) = mode {
            for sheet in sheets.iter_mut() {
                apply_output_color(&mut sheet.rgba, mode);
            }
            notes.push(match mode {
                OutputColor::BlackOnly => "printed copy only: black-only, every mark that is \
                                           not white prints solid black (tints and light \
                                           colours too)."
                    .to_owned(),
                _ => "printed copy only: grayscale, each colour as its brightness.".to_owned(),
            });
        }
        if let Some(icc) = &self.printer_colour {
            let transform = icc.compile()?;
            for sheet in sheets.iter_mut() {
                transform.apply(&mut sheet.rgba);
            }
            notes.push(icc.disclosure(&transform));
        }
        Ok(notes)
    }
}

/// Print each of `inputs` in order with `print_one`. A failing file is
/// named and the rest still print. Exit code: 0 when every file printed,
/// else the code of the first file that failed. `--to-file` names one
/// output, so it takes one input.
pub(crate) fn print_each(
    inputs: &[PathBuf],
    to_file: Option<&Path>,
    mut print_one: impl FnMut(&Path) -> u8,
) -> u8 {
    if inputs.len() > 1 && to_file.is_some() {
        eprintln!(
            "pdfcer: --to-file writes one file, so print one PDF with it, not {}.",
            inputs.len()
        );
        return USAGE;
    }
    let mut first_failure = exit::SUCCESS;
    let mut failed = Vec::new();
    for (i, input) in inputs.iter().enumerate() {
        if inputs.len() > 1 {
            eprintln!(
                "pdfcer: [{} of {}] {}",
                i + 1,
                inputs.len(),
                input.display()
            );
        }
        let code = print_one(input);
        if code != exit::SUCCESS {
            failed.push(input.display().to_string());
            if first_failure == exit::SUCCESS {
                first_failure = code;
            }
        }
    }
    if inputs.len() > 1 {
        if failed.is_empty() {
            eprintln!("pdfcer: all {} files printed.", inputs.len());
        } else {
            eprintln!(
                "pdfcer: {} of {} files did not print: {}",
                failed.len(),
                inputs.len(),
                failed.join(", ")
            );
        }
    }
    first_failure
}

#[cfg(test)]
mod tests;
