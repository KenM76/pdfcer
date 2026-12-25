//! `scale-pages --shared-measure` and `pdfcer matching-measures`: the
//! operator's choice for a measurement scale (`/Measure`, ISO 32000-2 §12.9)
//! that a scaled page shares with a page left alone, and the read-only list
//! of scales that could be reused. The scales are those of pdf dimensions
//! (CAD-exported) or ce dimensions (pdfcer-authored).

use std::path::PathBuf;

use pdfcer_core::pageops::{ScaleReport, SharedMeasure};
use pdfcer_model::object::ObjId;

use super::*;

/// `pdfcer scale-pages`'s arguments.
#[derive(Debug, clap::Args)]
pub(crate) struct ScalePagesArgs {
    /// Input PDF.
    pub input: PathBuf,
    /// Which pages, 1-based: `3`, `1,4,7`, `2-5`, or `all`.
    #[arg(long, default_value = "all", value_name = "SPEC")]
    pub pages: String,
    /// Target sheet: a name (`a4`, `letter`, …) or `WIDTHxHEIGHT` in
    /// points.
    #[arg(long, value_name = "NAME|WxH")]
    pub size: String,
    /// `fit` leaves a margin; `fill` covers the sheet and crops.
    #[arg(long, value_enum, default_value_t = ScaleModeArg::Fit)]
    pub scale_mode: ScaleModeArg,
    /// `match` turns the target to each page's orientation (portrait
    /// stays portrait); `exact` uses it as given.
    #[arg(long, value_enum, default_value_t = ScaleOrientationArg::Match)]
    pub orientation: ScaleOrientationArg,
    /// Output path. Naming the input replaces it; otherwise the input is not modified.
    #[arg(short, long)]
    pub output: PathBuf,
    /// Which save path to use.
    #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
    pub mode: SaveMode,
    /// Also verify that undoing the edit reproduces the input file
    /// byte for byte (ARCHITECTURE.md §11.1). Costs one extra save.
    #[arg(long)]
    pub verify_undo: bool,
    #[command(flatten)]
    pub shared: SharedMeasureArgs,
}

/// What `scale-pages` does with a shared measurement scale.
#[derive(Debug, Clone, Copy, clap::Args)]
pub(crate) struct SharedMeasureArgs {
    /// A scale a scaled page shares with a page that is not scaled:
    /// `new` (default) copies it for the scaled pages, leaving the shared
    /// one alone; `reuse=N` points the scaled pages at existing object N,
    /// whose factor must already equal the new one (see `matching-measures`).
    #[arg(long, value_name = "new|reuse=N", default_value = "new", value_parser = parse_choice)]
    pub shared_measure: SharedMeasure,
}

fn parse_choice(text: &str) -> Result<SharedMeasure, String> {
    if text == "new" {
        return Ok(SharedMeasure::NewCopy);
    }
    let number = text
        .strip_prefix("reuse=")
        .and_then(|n| n.parse::<u32>().ok())
        .filter(|n| *n > 0)
        .ok_or("expected `new` or `reuse=<object number>`")?;
    Ok(SharedMeasure::Reuse(ObjId::new(number, 0)))
}

/// `pdfcer matching-measures`: list the existing scales whose conversion
/// factor equals `--factor`, or (`--shared-measures`) the scales a
/// `scale-pages` run would leave shared with unscaled pages. Read-only.
#[derive(Debug, clap::Args)]
pub(crate) struct MatchingMeasuresArgs {
    /// Input PDF. It is read, never changed.
    pub input: PathBuf,
    /// The conversion factor wanted (units per user-space unit), e.g. the
    /// scale's present factor divided by the page scale.
    #[arg(
        long,
        value_name = "NUMBER",
        required_unless_present = "shared_measures",
        conflicts_with = "shared_measures"
    )]
    pub factor: Option<f64>,
    /// Instead of `--factor`: list the scales that `scale-pages` with the
    /// same `--pages`, `--size`, `--scale-mode` and `--orientation` would
    /// leave shared with pages it does not scale. Each line's `factor` is
    /// the value to give `--factor`; no lines means nothing to decide.
    #[arg(long, requires = "size")]
    pub shared_measures: bool,
    /// With `--shared-measures`: which pages would be scaled, 1-based:
    /// `3`, `1,4,7`, `2-5`, or `all`.
    #[arg(long, default_value = "all", value_name = "SPEC")]
    pub pages: String,
    /// With `--shared-measures`: target sheet, as for `scale-pages`.
    #[arg(long, value_name = "NAME|WxH")]
    pub size: Option<String>,
    /// With `--shared-measures`: `fit` or `fill`, as for `scale-pages`.
    #[arg(long, value_enum, default_value_t = ScaleModeArg::Fit)]
    pub scale_mode: ScaleModeArg,
    /// With `--shared-measures`: `match` or `exact`, as for `scale-pages`.
    #[arg(long, value_enum, default_value_t = ScaleOrientationArg::Match)]
    pub orientation: ScaleOrientationArg,
}

/// Prints one line per matching scale; the exit code is 0 even when none
/// match, so a script can feed the ids straight to `--shared-measure reuse=N`.
pub(crate) fn cmd_matching_measures(args: &MatchingMeasuresArgs) -> u8 {
    let Some(factor) = args.factor else {
        return cmd_shared_measures(args, args.size.as_deref().unwrap_or_default());
    };
    let (_, session) = match open_for_edit(&args.input) {
        Ok(pair) => pair,
        Err(code) => return code,
    };
    let found = match session.page_ops().matching_measures(factor) {
        Ok(found) => found,
        Err(err) => return report_edit_error(&args.input, &err),
    };
    for m in &found {
        let pages: Vec<String> = m.pages.iter().map(|p| (p + 1).to_string()).collect();
        println!(
            "measure {} factor={} unit={} pages={}",
            m.id.num,
            m.factor,
            m.unit.as_deref().unwrap_or("?"),
            pages.join(",")
        );
    }
    println!(
        "matching-measures {} factor={} matches={}",
        args.input.display(),
        factor,
        found.len()
    );
    0
}

/// Prints one line per shared scale, with the factor to hand `--factor`;
/// the exit code is 0 even when none are shared.
fn cmd_shared_measures(args: &MatchingMeasuresArgs, size: &str) -> u8 {
    use pdfcer_core::pageops::{OrientationPolicy, ScaleMode, ScaleRequest};

    let (width, height) = match crate::page_edit::parse_scale_size(size) {
        Ok(wh) => wh,
        Err(msg) => {
            eprintln!("pdfcer: --size: {msg}");
            return exit::EDIT_REFUSED;
        }
    };
    let request = ScaleRequest::new(width, height)
        .with_mode(match args.scale_mode {
            ScaleModeArg::Fit => ScaleMode::Fit,
            ScaleModeArg::Fill => ScaleMode::Fill,
        })
        .with_orientation(match args.orientation {
            ScaleOrientationArg::Match => OrientationPolicy::Match,
            ScaleOrientationArg::Exact => OrientationPolicy::Exact,
        });
    let (_, session) = match open_for_edit(&args.input) {
        Ok(pair) => pair,
        Err(code) => return code,
    };
    let count = match session.pages() {
        Ok(pages) => pages.len(),
        Err(err) => {
            eprintln!("pdfcer: {}: {err}", args.input.display());
            return exit::EDIT_REFUSED;
        }
    };
    let targets = match crate::sign::parse_pages(&args.pages, count) {
        Ok(list) => list,
        Err(msg) => {
            eprintln!("pdfcer: {}: --pages: {msg}", args.input.display());
            return exit::EDIT_REFUSED;
        }
    };
    let found = match session.page_ops().shared_measures(&targets, &request) {
        Ok(found) => found,
        Err(err) => return report_edit_error(&args.input, &err),
    };
    let list = |pages: &[usize]| {
        pages
            .iter()
            .map(|p| (p + 1).to_string())
            .collect::<Vec<_>>()
            .join(",")
    };
    for m in &found {
        println!(
            "measure {} factor={} unit={} scaled={} outside={}",
            m.id.num,
            m.factor,
            m.unit.as_deref().unwrap_or("?"),
            list(&m.scaled_pages),
            list(&m.outside_pages)
        );
    }
    println!(
        "shared-measures {} shared={}",
        args.input.display(),
        found.len()
    );
    0
}

/// The notes `scale-pages` prints to stderr after the per-page lines.
pub(crate) fn print_notes(report: &ScaleReport) {
    if report.patterns_unchanged > 0 {
        eprintln!(
            "pdfcer: note: {} pattern(s) left as they were; their /Matrix could not be read, \
             so their fills keep the old scale and offset",
            report.patterns_unchanged
        );
    }
    if report.geo_measures_unchanged > 0 {
        eprintln!(
            "pdfcer: note: {} geospatial measure dictionar(ies) left unchanged; their \
             registration is not a linear factor pdfcer can rescale",
            report.geo_measures_unchanged
        );
    }
    if report.viewports_copied + report.annotations_copied > 0 {
        eprintln!(
            "pdfcer: note: {} viewport(s) and {} annotation(s) shared with unscaled pages were \
             copied for the scaled pages; the unscaled pages keep the originals (a copied \
             annotation carries no /StructParent or /NM)",
            report.viewports_copied, report.annotations_copied
        );
    }
    if report.annotation_links_repointed > 0 {
        eprintln!(
            "pdfcer: note: {} reply or pop-up link(s) now point at the copy of the annotation \
             made for the scaled page",
            report.annotation_links_repointed
        );
    }
    eprintln!(
        "pdfcer: measurement scales: {} rescaled in place, {} copied for the scaled pages \
         (shared with unscaled pages), {} reused",
        report.measures_rescaled_in_place, report.measures_copied, report.measures_reused
    );
}

/// The `key=value` fields the `scale-pages` summary line carries for scales.
pub(crate) fn summary_fields(report: &ScaleReport) -> String {
    format!(
        "measures_in_place={} measures_copied={} measures_reused={} viewports_copied={} \
         annotations_copied={} annotation_links_repointed={}",
        report.measures_rescaled_in_place,
        report.measures_copied,
        report.measures_reused,
        report.viewports_copied,
        report.annotations_copied,
        report.annotation_links_repointed
    )
}
