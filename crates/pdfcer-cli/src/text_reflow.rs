//! `reflow`: re-wrap one recognised paragraph block.

use super::*;

/// Arguments of `reflow`.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct ReflowArgs {
    /// Input PDF.
    input: PathBuf,
    /// 1-based page number holding the block to reflow.
    #[arg(long, default_value_t = 1)]
    page: usize,
    /// 0-based index of the recognized block (paragraph) to reflow.
    #[arg(long, default_value_t = 0)]
    block: usize,
    /// Wrap width in points (default: a table cell's inner width for a
    /// cell block, else the block's detected box width).
    #[arg(long)]
    width: Option<f64>,
    /// Alignment override: `left`, `right`, `center`, or `justified`
    /// (default: auto-detected from glyph x-positions and preserved).
    #[arg(long)]
    align: Option<String>,
    /// Leading (baseline-to-baseline) in points (default: the block's
    /// measured baseline gap). A value that is not positive and finite is
    /// refused.
    #[arg(long)]
    leading: Option<f64>,
    /// Keep every line's words and x positions and move only the baselines.
    /// Refused with `--width` or `--align`.
    #[arg(long)]
    keep_lines: bool,
    /// Output path.
    #[arg(short, long)]
    output: PathBuf,
}

/// The engine's line-break mode for the `--keep-lines` flag.
pub(crate) fn line_breaks(keep_lines: bool) -> pdfcer_core::text_edit::LineBreaks {
    use pdfcer_core::text_edit::LineBreaks;
    if keep_lines {
        LineBreaks::Keep
    } else {
        LineBreaks::Refill
    }
}

/// Parse an `--align` override, printing the refusal and returning its exit
/// code on a value that names no alignment.
pub(crate) fn parse_align(
    input: &Path,
    align: Option<&str>,
) -> Result<Option<pdfcer_core::text_edit::BlockAlignment>, u8> {
    let Some(s) = align else { return Ok(None) };
    match pdfcer_core::text_edit::BlockAlignment::parse(s) {
        Some(a) => Ok(Some(a)),
        None => {
            eprintln!(
                "pdfcer: {}: --align {s}: expected left|right|center|justified",
                input.display()
            );
            Err(exit::EDIT_REFUSED)
        }
    }
}

/// `reflow`: Pass 15.1 within-block reflow surgery.
///
/// Recognises the block model on `--page` (with first-line-indent splitting
/// relaxed, matching `inspect --reflow-preview`), re-wraps the paragraph
/// `--block` under the requested width/alignment/leading via the 14.1
/// advance-preserving machinery, and saves INCREMENTALLY — only the block's
/// own content-stream object changes. Every gate (a composite/CJK block, a
/// rotated/skewed or shared/non-contiguous block, a missing-provenance or
/// bad-index/width condition) is a clean, named non-zero exit
/// ([`exit::EDIT_REFUSED`]), never a crash. All disclosures (derived-layout,
/// justify, page-overflow-emitted-not-clipped, tagged-stale, incremental/
/// prior-text) are surfaced verbatim.
pub(crate) fn cmd_reflow(args: &ReflowArgs) -> u8 {
    use pdfcer_core::text_edit::{ReflowRequest, apply_reflow};

    let (input, output, page, block) = (&*args.input, &*args.output, args.page, args.block);
    let align_override = match parse_align(input, args.align.as_deref()) {
        Ok(a) => a,
        Err(code) => return code,
    };

    if page == 0 {
        eprintln!("pdfcer: --page is 1-based; 0 is not a valid page number");
        return exit::EDIT_REFUSED;
    }

    let source = match std::fs::read(input) {
        Ok(b) => b,
        Err(err) => {
            eprintln!("pdfcer: {}: {err}", input.display());
            return exit::IO_ERROR;
        }
    };
    let doc = match crate::damaged::open_input_bytes(input, source) {
        Ok(d) => d,
        Err(err) => {
            eprintln!("pdfcer: {}: {err}", input.display());
            return exit_code_for_doc(&err);
        }
    };

    let req = ReflowRequest::new()
        .with_wrap_width_opt(args.width)
        .with_alignment_opt(align_override)
        .with_leading_opt(args.leading)
        .with_line_breaks(line_breaks(args.keep_lines));

    let outcome = match apply_reflow(&doc, page - 1, block, &req) {
        Ok(o) => o,
        Err(err) => {
            eprintln!("pdfcer: reflow refused: {err}");
            return reflow_error_exit(&err);
        }
    };

    if let Err(err) = write_output(output, &outcome.bytes) {
        eprintln!("pdfcer: {}: {err}", output.display());
        return exit::IO_ERROR;
    }
    print_reflow_report(input, output, page, block, &outcome.report);
    exit::SUCCESS
}

/// Print the recoverable-refusal hint and map a reflow error to its exit code.
fn reflow_error_exit(err: &pdfcer_core::text_edit::ReflowApplyError) -> u8 {
    use pdfcer_core::text_edit::ReflowApplyError;
    if matches!(err, ReflowApplyError::Encrypted) {
        crate::edit_common::hint_encrypted_refusal();
    }
    // Rule 4: the invocation IS the commit here, so what pdfcer knows
    // about the operator's options is printed on the way past rather
    // than being available to ask for. `is_recoverable()` is the
    // engine's own answer -- not this shell's reading of the sentence
    // above, which is exactly the coupling `pdfcer-gui` refused.
    if err.is_recoverable() {
        eprintln!(
            "pdfcer: this one you CAN clear -- save the document and reopen it, then reflow. \
             Every other reason reflow declines is a property of how the page was drawn."
        );
    }
    // A refusal is a clean named non-zero; a save/runtime failure is a
    // distinct class. The `_` arm keeps this exhaustive as
    // `ReflowApplyError` grows (it is `#[non_exhaustive]`).
    //
    // `PageEditedThisSession` is listed EXPLICITLY rather than left
    // to the `_` arm, which would have called it a RUNTIME_ERROR. It
    // is a refusal -- the cleanest, most recoverable one there is --
    // and a new variant silently inheriting the catch-all is how a
    // correct engine change becomes a wrong exit code.
    match err {
        ReflowApplyError::Refused(_)
        | ReflowApplyError::Preview(_)
        | ReflowApplyError::NoProvenance
        | ReflowApplyError::Unsupported(_)
        | ReflowApplyError::PageEditedThisSession
        | ReflowApplyError::PageIndex(_)
        | ReflowApplyError::Encrypted => exit::EDIT_REFUSED,
        ReflowApplyError::Write(_) => exit::SAVE_REFUSED,
        ReflowApplyError::Extract(_)
        | ReflowApplyError::Content(_)
        | ReflowApplyError::PageTree(_) => exit::RUNTIME_ERROR,
        _ => exit::RUNTIME_ERROR,
    }
}

/// The alignment keyword, or `kept` when line breaks were kept and no
/// alignment was detected or applied.
fn alignment_label(report: &pdfcer_core::text_edit::ReflowApplyReport) -> &'static str {
    match report.line_breaks {
        pdfcer_core::text_edit::LineBreaks::Keep => "kept",
        _ => report.alignment.as_str(),
    }
}

fn print_reflow_report(
    input: &Path,
    output: &Path,
    page: usize,
    block: usize,
    report: &pdfcer_core::text_edit::ReflowApplyReport,
) {
    println!("reflow {} -> {}", input.display(), output.display());
    println!(
        "  page={page} block={block} line_breaks={} align={} lines_before={} lines_after={} \
justified_lines={} height_delta={:.1}",
        report.line_breaks.as_str(),
        alignment_label(report),
        report.lines_before,
        report.lines_after,
        report.justified_lines,
        report.height_delta,
    );
    println!(
        "  base_font={} glyph_source={} content_object={}",
        report.base_font,
        match report.glyph_source {
            pdfcer_core::text_edit::EditGlyphSource::Embedded => "Embedded",
            _ => "NonEmbedded",
        },
        report.content_object,
    );
    if let Some(ov) = report.overflow {
        println!(
            "  overflow: past_bottom={:.1}pt lines_outside={} (EMITTED off-page, not clipped)",
            ov.past_bottom_pt, ov.lines_outside
        );
    }
    if let Some(co) = report.cell_overflow {
        println!(
            "  cell_overflow: past_bottom={:.1}pt past_right={:.1}pt lines_outside={} (cell not resized)",
            co.past_bottom_pt, co.past_right_pt, co.lines_outside
        );
    }
    if let Some(mcid) = report.tagged_mcid {
        println!("  tagged_mcid={mcid}");
    }
    println!("  disclosures:");
    for d in &report.disclosures {
        println!("    - {d}");
    }
}
