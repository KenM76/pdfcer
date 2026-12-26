//! `unshare-form`.

use super::*;

/// `unshare-form`: copy-on-write a shared form XObject onto one page.
///
/// The "option" half of the shared-form edit default — see the subcommand's
/// own documentation for why breaking the sharing is a separate act rather
/// than a mode of the edit verbs.
pub(crate) fn cmd_unshare_form(
    input: &Path,
    page: u32,
    form: u32,
    output: &Path,
    mode: SaveMode,
    verify_undo: bool,
) -> u8 {
    let (source, mut session) = match open_for_edit(input) {
        Ok(pair) => pair,
        Err(code) => return code,
    };
    let id = pdfcer_model::object::ObjId::new(form, 0);
    let report = match session
        .objects_mut()
        .unshare_form((page.max(1) - 1) as usize, id)
    {
        Ok(report) => report,
        Err(err) => return report_edit_error(input, &err),
    };
    let outcome = match save_edited(
        &mut session,
        &source,
        output,
        mode,
        ProducerArg::Preserve,
        verify_undo,
    ) {
        Ok(outcome) => outcome,
        Err(code) => return code,
    };
    let r = &outcome.report;
    println!(
        "unshare-form {} page {page} form={form} copy={} refs_moved={} mode={} -> {}; \
changed={} objects={} appended={} out_bytes={} undo_verified={} undo_identical={}",
        input.display(),
        report.copy.num,
        report.references_moved,
        mode.name(),
        output.display(),
        outcome.changed,
        r.objects_written,
        r.bytes_appended,
        r.bytes_written,
        outcome.undo_verified,
        outcome.undo_identical,
    );
    // Rule 4: the operator asked for ONE page to stop sharing, and what he
    // cannot see from the output is that the other invocation sites are still
    // sharing the original. Said on the way past rather than left to be
    // inferred from an object number.
    eprintln!(
        "pdfcer: unshare-form: page {page} now names object {} — a private copy. Every OTHER \
page or invocation that used object {form} still names object {form} and is unchanged. An edit \
to the copy from here on affects this page only; an edit to {form} still affects all of them.",
        report.copy.num
    );
    finish_edit(input, &outcome)
}
