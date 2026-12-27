//! `to-pdfa`: convert a document to one PDF/A level and claim it only when
//! the converted file validates (`EditSession::convert_to_pdfa`).

use super::*;

use pdfcer_core::edit::EditSession;
use pdfcer_core::preflight::{PdfaConversion, PdfaEngines, PdfaLevel};
use pdfcer_fontsub::font_embed_missing::EmbedRequest;

use crate::convert_pdfx_cmd::{ClaimOutcome, ClaimSave, finish_claim};
use crate::fonts::supply_missing_fonts;
use crate::inspect::build_font_environment;

/// What `to-pdfa` converts to and how.
pub(crate) struct PdfaArgs<'a> {
    /// The level.
    pub level: PdfaLevel,
    /// An RGB ICC profile for the output intent when the document has none.
    pub icc: Option<&'a Path>,
    /// Profiles to install as default colour spaces at 2b and 3b.
    pub default_icc: &'a [PathBuf],
    /// Folders searched for the programs of unembedded fonts.
    pub font_dirs: &'a [PathBuf],
    /// Also offer pdfcer's bundled standard-14 substitutes.
    pub use_bundled_fonts: bool,
    /// Convert a signed document, invalidating its signatures.
    pub allow_signed: bool,
    /// Remove every signature first.
    pub remove_signatures: bool,
    /// Remove the attachments the level forbids.
    pub remove_attachments: bool,
    /// Print one JSON object.
    pub json: bool,
    /// Save the conversion without the claim when the claim is refused.
    pub write_partial: bool,
    /// Claim only on a `conforms` verdict.
    pub require_conforms: bool,
    /// Write a dynamic XFA form's computed pages first.
    pub materialize_xfa: bool,
}

fn conversion(session: &EditSession, args: &PdfaArgs<'_>) -> Result<PdfaConversion, u8> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    let mut conversion = PdfaConversion::new()
        .with_time(now)
        .with_allow_signed(args.allow_signed)
        .with_remove_signatures(args.remove_signatures)
        .with_keep_partial(args.write_partial)
        .with_remove_attachments(args.remove_attachments)
        .with_require_conforms(args.require_conforms);
    if let Some(icc) = args.icc {
        let profile = std::fs::read(icc).map_err(|err| {
            eprintln!("pdfcer: {}: --icc: {err}", icc.display());
            exit::EDIT_REFUSED
        })?;
        conversion = conversion.with_output_profile(profile);
    }
    for icc in args.default_icc {
        let profile = std::fs::read(icc).map_err(|err| {
            eprintln!("pdfcer: {}: --default-icc: {err}", icc.display());
            exit::EDIT_REFUSED
        })?;
        conversion = conversion.with_default_profile(profile);
    }
    if !args.font_dirs.is_empty() || args.use_bundled_fonts {
        let (env, _, notes) = build_font_environment(args.font_dirs);
        for note in &notes {
            eprintln!("pdfcer: font-dir: {note}");
        }
        let inventory = pdfcer_fonts::fontinfo::inventory(&session.view());
        let (request, found) = supply_missing_fonts(
            &inventory,
            &env,
            args.use_bundled_fonts,
            EmbedRequest::all_missing(),
        );
        for (base, face, source, matched) in &found {
            eprintln!(
                "pdfcer: font {base:?} <- {face:?} ({source}, match={})",
                matched.token()
            );
        }
        conversion = conversion.with_embed(request);
    }
    Ok(conversion)
}

/// `to-pdfa` — one undo step.
///
/// ## Contract
///
/// - Text: one `step: …` line per step, one `note: …` line per disclosure
///   (each removed action among them), one `preflight`-style line per error
///   finding still standing, then `to-pdfa <input> level=<level>
///   before=<verdict> after=<verdict> claimed=<0|1>`, then the save line
///   when a file was written. Each font resolved for embedding is named on
///   stderr.
/// - `--json`: the same object `convert-pdfx` prints.
/// - The claim is never written for a file that fails. When it is refused
///   nothing is written unless `--write-partial`, and the exit is
///   `PREFLIGHT_FAILED` (18) either way.
/// - A signed input without `--allow-signed` or `--remove-signatures`, a
///   certified one without `--remove-signatures`, or an unreadable `--icc`
///   or `--default-icc`, is refused before anything is written
///   (`EDIT_REFUSED`). `--remove-signatures` lists each signature removed.
/// - The producer is preserved, so `--mode full` keeps the XMP mirror.
/// - At `1b`, every page's transparency is flattened first (300 ppi for
///   anything rasterised), reported as a step; annotations using
///   transparency are left and noted.
/// - `DeviceRGB` beside a CMYK or grey output intent is converted to the
///   intent's profile by icccer (a step line), unless `--default-icc`
///   covers it at 2b/3b. `DeviceCMYK` beside an RGB or grey intent is
///   converted the same way, read as a CMYK `--default-icc` (an inferred
///   source, noted); with no CMYK `--default-icc` it is noted and left.
/// - `--materialize-xfa` on a dynamic XFA form first writes its computed
///   pages as `xfa-materialize` does (flat fields, embedded fonts), a step
///   line plus a note disclosing the layout; a signed form is refused
///   unless `--remove-signatures`. A no-op for any other document.
pub(crate) fn cmd_to_pdfa(
    input: &Path,
    args: &PdfaArgs<'_>,
    output: &Path,
    mode: SaveMode,
    verify_undo: bool,
) -> u8 {
    let (source, mut session) = match open_for_edit(input) {
        Ok(pair) => pair,
        Err(code) => return code,
    };
    let xfa = if args.materialize_xfa {
        match crate::to_pdfa_xfa::materialize_first(
            input,
            &source,
            &mut session,
            args.font_dirs,
            args.remove_signatures,
        ) {
            Ok(x) => x,
            Err(code) => return code,
        }
    } else {
        crate::to_pdfa_xfa::MaterializedXfa::default()
    };
    let conversion = match conversion(&session, args) {
        Ok(c) => c,
        Err(code) => return code,
    };
    let flattener = pdfcer_emf::RecordingFlattener::new();
    let converter = pdfcer_render::convert_colours::IcccerConverter::new();
    let engines = PdfaEngines::new()
        .with_flattener(&flattener)
        .with_converter(&converter);
    let report =
        match session
            .output_mut()
            .pdfa()
            .convert_to_pdfa_using(args.level, &conversion, engines)
        {
            Ok(r) => r,
            Err(err) => return report_edit_error(input, &err),
        };
    let steps: Vec<String> = xfa
        .steps
        .into_iter()
        .chain(report.steps.iter().cloned())
        .collect();
    let notes: Vec<String> = xfa
        .notes
        .into_iter()
        .chain(report.disclosures.iter().cloned())
        .collect();
    let outcome = ClaimOutcome {
        command: "to-pdfa",
        level: report.level.as_str(),
        before: report.before.as_str(),
        after: report.after.as_str(),
        claimed: report.claimed,
        kept_partial: report.kept_partial,
        steps: &steps,
        notes: &notes,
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
