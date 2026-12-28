//! `convert-pdfx`: convert a document to one PDF/X level and claim it only
//! when the converted file validates (`PreflightMut::convert_to_pdfx`).

use super::*;

use pdfcer_core::preflight::{Finding, PdfxLevel, Severity};
use pdfcer_core::prepress::{PdfxConversion, PdfxOutputIntent};

use crate::extract::json_escape;
use crate::preflight::finding_line;

/// What `convert-pdfx` converts to and how.
pub(crate) struct PdfxArgs<'a> {
    /// The level.
    pub level: PdfxLevel,
    /// The destination ICC profile, embedded as the output intent.
    pub icc: &'a Path,
    /// `/OutputConditionIdentifier`.
    pub condition: Option<&'a str>,
    /// `/Title` when the document has none; `None` uses the file name.
    pub title: Option<&'a str>,
    /// Print one JSON object.
    pub json: bool,
    /// Save the conversion without the claim when the claim is refused.
    pub write_partial: bool,
    /// Claim only on a `conforms` verdict.
    pub require_conforms: bool,
}

fn conversion(input: &Path, args: &PdfxArgs<'_>) -> Result<PdfxConversion, u8> {
    let profile = std::fs::read(args.icc).map_err(|err| {
        eprintln!("pdfcer: {}: --icc: {err}", args.icc.display());
        exit::EDIT_REFUSED
    })?;
    let mut intent = PdfxOutputIntent::new(profile);
    if let Some(c) = args.condition {
        intent = intent.with_condition(c);
    }
    let title = args.title.map(str::to_owned).unwrap_or_else(|| {
        input.file_stem().map_or_else(
            || "Untitled".to_owned(),
            |s| s.to_string_lossy().into_owned(),
        )
    });
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    Ok(PdfxConversion::new(intent)
        .with_title(title)
        .with_time(now)
        .with_keep_partial(args.write_partial)
        .with_require_conforms(args.require_conforms))
}

/// `convert-pdfx` — one undo step.
///
/// ## Contract
///
/// - Text: one `step: …` line per step, one `note: …` line per disclosure,
///   one `preflight`-style line per error finding still standing, then
///   `convert-pdfx <input> level=<level> before=<verdict> after=<verdict>
///   claimed=<0|1>`, then the save line when a file was written.
/// - `--json`: one object `{input, level, before, after, claimed,
///   kept_partial, written, steps, notes, findings: [{rule, severity,
///   message}]}` instead.
/// - The claim is never written for a file that does not conform. When it
///   is refused nothing is written unless `--write-partial`, and the exit
///   is `PREFLIGHT_FAILED` (18) either way.
/// - An unreadable `--icc` is refused before anything is written
///   (`EDIT_REFUSED`).
pub(crate) fn cmd_convert_pdfx(
    input: &Path,
    args: &PdfxArgs<'_>,
    output: &Path,
    mode: SaveMode,
    verify_undo: bool,
) -> u8 {
    let (source, mut session) = match open_for_edit(input) {
        Ok(pair) => pair,
        Err(code) => return code,
    };
    let conversion = match conversion(input, args) {
        Ok(c) => c,
        Err(code) => return code,
    };
    let flattener = pdfcer_emf::RecordingFlattener::new();
    let converter = pdfcer_render::convert_colours::IcccerConverter::new();
    let report = match session.preflight_mut().convert_to_pdfx(
        args.level,
        &conversion,
        &flattener,
        &converter,
    ) {
        Ok(r) => r,
        Err(err) => return report_edit_error(input, &err),
    };
    let outcome = ClaimOutcome {
        command: "convert-pdfx",
        level: report.level.as_str(),
        before: report.before.as_str(),
        after: report.after.as_str(),
        claimed: report.claimed,
        kept_partial: report.kept_partial,
        steps: &report.steps,
        notes: &report.disclosures,
        findings: &report.validation.preflight.findings,
    };
    let save = ClaimSave {
        source: &source,
        output,
        mode,
        verify_undo,
        json: args.json,
    };
    finish_claim(input, &mut session, &outcome, &save)
}

/// A claiming conversion's result, as `convert-pdfx` and `to-pdfa` print it.
pub(crate) struct ClaimOutcome<'a> {
    /// The subcommand name, which starts the summary line.
    pub command: &'static str,
    /// The level's name.
    pub level: &'static str,
    /// The verdict before the conversion.
    pub before: &'static str,
    /// The verdict of the converted file.
    pub after: &'static str,
    /// Whether the claim was written.
    pub claimed: bool,
    /// Whether the steps were kept without the claim.
    pub kept_partial: bool,
    /// One line per step taken.
    pub steps: &'a [String],
    /// One line per disclosure.
    pub notes: &'a [String],
    /// The converted file's validation findings; errors are printed.
    pub findings: &'a [Finding],
}

/// Where and how a claiming conversion is saved.
pub(crate) struct ClaimSave<'a> {
    /// The input's bytes.
    pub source: &'a [u8],
    /// Output path.
    pub output: &'a Path,
    /// Save mode.
    pub mode: SaveMode,
    /// Reload and verify the edit undoes byte-identically.
    pub verify_undo: bool,
    /// Print one JSON object instead of report lines.
    pub json: bool,
}

/// Print `outcome`, save when the claim or the kept steps allow it, and
/// return the exit code: `PREFLIGHT_FAILED` (18) whenever the claim was
/// refused. The producer is preserved so the XMP mirror of `/Producer`
/// holds under a full rewrite too.
pub(crate) fn finish_claim(
    input: &Path,
    session: &mut pdfcer_core::edit::EditSession,
    outcome: &ClaimOutcome<'_>,
    save: &ClaimSave<'_>,
) -> u8 {
    let write = outcome.claimed || outcome.kept_partial;
    if save.json {
        println!("{}", report_json(input, outcome, write));
    } else {
        print_text(input, outcome);
    }
    if !write {
        return exit::PREFLIGHT_FAILED;
    }
    let saved = match save_edited(
        session,
        save.source,
        save.output,
        save.mode,
        ProducerArg::Preserve,
        save.verify_undo,
    ) {
        Ok(saved) => saved,
        Err(code) => return code,
    };
    if !save.json {
        let r = &saved.report;
        println!(
            "saved mode={} -> {}; changed={} objects={} appended={} out_bytes={} \
undo_verified={} undo_identical={}",
            save.mode.name(),
            save.output.display(),
            saved.changed,
            r.objects_written,
            r.bytes_appended,
            r.bytes_written,
            u32::from(saved.undo_verified),
            u32::from(saved.undo_identical),
        );
    }
    let code = finish_edit(input, &saved);
    if outcome.claimed {
        code
    } else {
        exit::PREFLIGHT_FAILED
    }
}

fn errors<'a>(outcome: &'a ClaimOutcome<'_>) -> impl Iterator<Item = &'a Finding> {
    outcome
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
}

fn print_text(input: &Path, outcome: &ClaimOutcome<'_>) {
    for s in outcome.steps {
        println!("step: {s}");
    }
    for d in outcome.notes {
        println!("note: {d}");
    }
    for f in errors(outcome) {
        println!("{}", finding_line(f));
    }
    println!(
        "{} {} level={} before={} after={} claimed={}",
        outcome.command,
        input.display(),
        outcome.level,
        outcome.before,
        outcome.after,
        u32::from(outcome.claimed)
    );
}

fn report_json(input: &Path, outcome: &ClaimOutcome<'_>, written: bool) -> String {
    let quote = |s: &str| format!("\"{}\"", json_escape(s));
    let list = |v: &[String]| v.iter().map(|s| quote(s)).collect::<Vec<_>>().join(", ");
    let findings: Vec<String> = errors(outcome)
        .map(|f| {
            format!(
                "{{\"rule\": {}, \"severity\": \"{}\", \"message\": {}}}",
                quote(&f.rule_id),
                f.severity.as_str(),
                quote(&f.message)
            )
        })
        .collect();
    format!(
        "{{\"input\": {}, \"level\": \"{}\", \"before\": \"{}\", \"after\": \"{}\", \
         \"claimed\": {}, \"kept_partial\": {}, \"written\": {written}, \"steps\": [{}], \
         \"notes\": [{}], \"findings\": [{}]}}",
        quote(&input.display().to_string()),
        outcome.level,
        outcome.before,
        outcome.after,
        outcome.claimed,
        outcome.kept_partial,
        list(outcome.steps),
        list(outcome.notes),
        findings.join(", ")
    )
}
