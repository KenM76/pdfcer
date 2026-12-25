//! # `pdfcer edit-field` / `edit-widget` integration tests (`Pass 134.0`)
//!
//! Black-box: they spawn the real binary and assert on its process contract.
//! Every fixture is assembled inline (docs/LEGAL.md §5).
//!
//! What these defend, beyond "the flag is wired":
//!
//! - the standard's producer gates are checked against the RESULTING field,
//!   so an edit that never mentions `comb` can still be refused for breaking
//!   comb's precondition;
//! - a stored value that no longer fits is DISCLOSED and not repaired —
//!   Acrobat does the same edits silently;
//! - and a `--rect` that changes the extent rebuilds the appearance while one
//!   that merely moves does not, which is the difference between a field that
//!   gains room for text and one whose text is stretched.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::process::{Command, Output};

/// Path to the freshly built `pdfcer` binary. Cargo sets this for
/// integration tests, so the test always exercises the binary produced by
/// the same build — never a stale one on `PATH`.
const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");

// ---------------------------------------------------------------------------
// Fixture construction
// ---------------------------------------------------------------------------

/// Assemble a syntactically complete single-generation PDF from a list of
/// `(object number, body)` pairs, appending a classic cross-reference
/// table and a trailer that names `1 0 R` as the catalog.
///
/// The layout follows §7.5: header, body, `xref` section with one
/// subsection covering objects `0..=n`, `trailer`, `startxref`, `%%EOF`.
/// Offsets are recorded as each object is emitted, so the table is
/// correct by construction rather than by hand-counting — which matters,
/// because `pdfcer-core` is strict: a wrong offset is a load failure, not
/// a warning.
///
/// Free entry `0` is emitted as the spec's mandatory
/// `0000000000 65535 f` head-of-free-list. Entries are exactly 20 bytes
/// each including the `\r\n` terminator, as §7.5.4 requires.
fn build_pdf(objects: &[(u32, String)]) -> Vec<u8> {
    let mut buf = b"%PDF-1.4\n".to_vec();
    let mut offsets: Vec<(u32, usize)> = Vec::new();
    for (num, body) in objects {
        offsets.push((*num, buf.len()));
        buf.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    let xref_at = buf.len();
    let size = objects.len() + 1; // +1 for the free object 0
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f\r\n").as_bytes());
    for num in 1..=objects.len() as u32 {
        let (_, off) = offsets
            .iter()
            .find(|(n, _)| *n == num)
            .expect("object numbers must be 1..=n and contiguous");
        buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
            .as_bytes(),
    );
    buf
}

/// A document with `contents.len()` pages, page *i* drawing
/// `contents[i]`, all sharing a 200x100 MediaBox.
///
/// The non-square box is on purpose: it makes the `WxH` half of the
/// stdout line assert something real. A square page would pass even if
/// width and height were transposed somewhere in the geometry chain.
fn multipage_pdf(contents: &[&str]) -> Vec<u8> {
    // Object numbering: 1 = catalog, 2 = page-tree root,
    // then per page i: page dict at 3+2i, content stream at 4+2i.
    let kids: Vec<String> = (0..contents.len())
        .map(|i| format!("{} 0 R", 3 + 2 * i))
        .collect();
    let mut objects: Vec<(u32, String)> = vec![
        (1, "<< /Type /Catalog /Pages 2 0 R >>".into()),
        (
            2,
            format!(
                "<< /Type /Pages /Kids [{}] /Count {} /MediaBox [0 0 200 100] \
                 /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 \
                 /BaseFont /Helvetica >> >> >> >>",
                kids.join(" "),
                contents.len()
            ),
        ),
    ];
    for (i, content) in contents.iter().enumerate() {
        let page_num = 3 + 2 * i as u32;
        let stream_num = page_num + 1;
        objects.push((
            page_num,
            format!("<< /Type /Page /Parent 2 0 R /Contents {stream_num} 0 R >>"),
        ));
        objects.push((
            stream_num,
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ),
        ));
    }
    build_pdf(&objects)
}

// ---------------------------------------------------------------------------
// Temp-directory scaffolding
// ---------------------------------------------------------------------------

/// A uniquely named directory under the system temp dir, removed on drop.
///
/// Uniqueness is process id + nanosecond clock + a per-process counter:
/// the pid separates concurrent `cargo test` invocations, the counter
/// separates tests within one process (Rust runs them on parallel
/// threads, so two could otherwise read the same clock tick), and the
/// clock separates sequential runs that reuse a pid.
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let path = std::env::temp_dir().join(format!(
            "pdfcer-test-{tag}-{}-{}-{nanos}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).expect("could not create temp dir");
        Self(path)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Write `bytes` to `name` inside this directory and return the path.
    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.join(name);
        std::fs::write(&p, bytes).expect("could not write fixture");
        p
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // Best-effort: a failure here must not mask the test's own
        // failure, so the result is deliberately discarded.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// ---------------------------------------------------------------------------
// Process helpers
// ---------------------------------------------------------------------------

/// Run `pdfcer` with `args` and capture the whole process outcome.
fn run(args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .output()
        .expect("could not spawn pdfcer")
}

/// Exit code as `u8`, matching the [`exit`] table's own type. A process
/// killed by a signal (no code) fails the test loudly rather than
/// silently comparing against a default.
fn code(out: &Output) -> i32 {
    out.status
        .code()
        .expect("pdfcer terminated without an exit code (signal?)")
}

fn stdout(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).expect("stdout must be valid UTF-8")
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).expect("stderr must be valid UTF-8")
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

/// A field with a value, ready to be edited. Returns the PDF path.
fn field_to_edit(dir: &TempDir, value: &str) -> PathBuf {
    let src = dir.write("blank.pdf", &multipage_pdf(&["0 0 0 rg 0 0 10 10 re f"]));
    let out = dir.join("withfield.pdf");
    let r = run(&[
        "add-text-field",
        src.to_str().unwrap(),
        "--name",
        "Customer",
        "--page",
        "1",
        "--rect",
        "10,10,110,34",
        "--no-tooltip",
        "--value",
        value,
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
    out
}

/// The headline of `Pass 134.0`: a property set at placing time can be
/// changed afterwards, without deleting and re-placing the field.
#[test]
fn a_fields_properties_can_be_changed_after_it_is_placed() {
    let dir = TempDir::new("edit-field");
    let pdf = field_to_edit(&dir, "Hello");
    let out = dir.join("edited.pdf");

    let r = run(&[
        "edit-field",
        pdf.to_str().unwrap(),
        "--name",
        "Customer",
        "--required",
        "true",
        "--read-only",
        "true",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
    // Bits 1 and 2 of Table 221: ReadOnly | Required.
    assert!(
        stdout(&r).contains("flags=0x0->0x3"),
        "the flag word before and after is the machine-readable half: {}",
        stdout(&r)
    );

    let listed = run(&["list-fields", out.to_str().unwrap()]);
    assert!(
        stdout(&listed).contains("readonly=1"),
        "the change must survive the save and read back: {}",
        stdout(&listed)
    );
}

/// Rule 4, and the case Acrobat performs SILENTLY: shortening the length
/// limit below the stored value leaves the field over its own limit. pdfcer
/// does not truncate the operator's data, and says so.
#[test]
fn shortening_the_length_limit_discloses_and_does_not_truncate() {
    let dir = TempDir::new("edit-maxlen");
    let pdf = field_to_edit(&dir, "Hello");
    let out = dir.join("shorter.pdf");

    let r = run(&[
        "edit-field",
        pdf.to_str().unwrap(),
        "--name",
        "Customer",
        "--max-len",
        "3",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "a legitimate authoring act, not a failure");
    assert!(
        stdout(&r).contains("value_fits=0"),
        "machine-readable: {}",
        stdout(&r)
    );
    assert!(
        stderr(&r).contains("did NOT truncate"),
        "the operator must be told, in words: {}",
        stderr(&r)
    );
    let listed = run(&["list-fields", out.to_str().unwrap()]);
    assert!(
        stdout(&listed).contains("\"Hello\""),
        "the value must still be there: {}",
        stdout(&listed)
    );
}

/// The gate is checked against the RESULT. This request never mentions comb;
/// the FILE says the field is comb, and clearing `/MaxLen` breaks Table 228.
#[test]
fn clearing_the_length_limit_on_a_comb_field_is_refused() {
    let dir = TempDir::new("edit-comb");
    let src = dir.write("blank.pdf", &multipage_pdf(&["0 0 0 rg 0 0 10 10 re f"]));
    let combed = dir.join("comb.pdf");
    let r = run(&[
        "add-text-field",
        src.to_str().unwrap(),
        "--name",
        "Serial",
        "--page",
        "1",
        "--rect",
        "10,10,110,34",
        "--no-tooltip",
        "--comb",
        "--max-len",
        "10",
        "-o",
        combed.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));

    let r = run(&[
        "edit-field",
        combed.to_str().unwrap(),
        "--name",
        "Serial",
        "--max-len",
        "0",
        "-o",
        dir.join("broken.pdf").to_str().unwrap(),
    ]);
    assert_ne!(
        code(&r),
        0,
        "a comb field with no /MaxLen has no defined rendering"
    );
    assert!(
        stderr(&r).to_lowercase().contains("maxlen"),
        "the refusal must name the precondition: {}",
        stderr(&r)
    );
}

/// A property that belongs to another field type is refused BY NAME, not
/// ignored: `/Ff` is one shared word whose bits mean different things per
/// type, so a mis-typed edit does something else rather than nothing.
#[test]
fn a_text_property_on_a_check_box_is_refused_by_name() {
    let dir = TempDir::new("edit-mismatch");
    let src = dir.write("blank.pdf", &multipage_pdf(&["0 0 0 rg 0 0 10 10 re f"]));
    let boxed = dir.join("box.pdf");
    let r = run(&[
        "add-check-box",
        src.to_str().unwrap(),
        "--name",
        "Agree",
        "--page",
        "1",
        "--rect",
        "10,10,30,30",
        "--no-tooltip",
        "-o",
        boxed.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));

    let r = run(&[
        "edit-field",
        boxed.to_str().unwrap(),
        "--name",
        "Agree",
        "--multiline",
        "true",
        "-o",
        dir.join("no.pdf").to_str().unwrap(),
    ]);
    assert_ne!(code(&r), 0);
    assert!(
        stderr(&r).contains("check box"),
        "the error names the type in the OPERATOR's words: {}",
        stderr(&r)
    );
}

/// The geometry distinction the whole widget path turns on: replacing the
/// rectangle with the same extent is a MOVE (no rebuild), and with a
/// different extent is a RESIZE (rebuild, because §12.5.5 would otherwise
/// scale the old artwork into the new box).
#[test]
fn a_resize_rebuilds_the_appearance_and_a_move_does_not() {
    let dir = TempDir::new("edit-widget");
    let pdf = field_to_edit(&dir, "Hello");

    let resized = dir.join("resized.pdf");
    let r = run(&[
        "edit-widget",
        pdf.to_str().unwrap(),
        "--name",
        "Customer",
        "--rect",
        "10,10,310,58",
        "-o",
        resized.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
    assert!(
        stdout(&r).contains("resized=1") && stdout(&r).contains("regenerated=1"),
        "a changed extent must rebuild: {}",
        stdout(&r)
    );

    let moved = dir.join("moved.pdf");
    let r = run(&[
        "edit-widget",
        resized.to_str().unwrap(),
        "--name",
        "Customer",
        "--rect",
        "50,50,350,98",
        "-o",
        moved.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
    assert!(
        stdout(&r).contains("resized=0") && stdout(&r).contains("regenerated=0"),
        "same width and height is a translation, and §12.5.5 makes that exact \
         for free — rebuilding would rewrite a stream for nothing: {}",
        stdout(&r)
    );
}

/// A widget resized to nothing is refused: it would exist, accept a value,
/// and never be visible or clickable.
#[test]
fn a_widget_resized_to_no_area_is_refused() {
    let dir = TempDir::new("edit-degenerate");
    let pdf = field_to_edit(&dir, "Hello");
    let r = run(&[
        "edit-widget",
        pdf.to_str().unwrap(),
        "--name",
        "Customer",
        "--rect",
        "10,10,10,10",
        "-o",
        dir.join("no.pdf").to_str().unwrap(),
    ]);
    assert_ne!(code(&r), 0);
    assert!(stderr(&r).contains("no area"), "{}", stderr(&r));
}

/// A malformed `--rect` is a clear refusal rather than a silently ignored
/// flag — the failure mode that would otherwise save an unchanged file and
/// report success.
#[test]
fn a_malformed_rect_is_refused_rather_than_ignored() {
    let dir = TempDir::new("edit-badrect");
    let pdf = field_to_edit(&dir, "Hello");
    let r = run(&[
        "edit-widget",
        pdf.to_str().unwrap(),
        "--name",
        "Customer",
        "--rect",
        "10,10,110",
        "-o",
        dir.join("no.pdf").to_str().unwrap(),
    ]);
    assert_ne!(code(&r), 0);
    assert!(
        stderr(&r).contains("four comma-separated"),
        "{}",
        stderr(&r)
    );
}

// ---------------------------------------------------------------------------
// `--quadding` REDRAWS, it does not merely record (`Pass 308.4`, `G022`)
// ---------------------------------------------------------------------------

/// `regenerated=1` is the operator-visible half of the fix.
///
/// It reported `0` for the whole life of the property, which was at least
/// honest — and left a caller with a number that changed and no pixels that
/// did. The CLI is where that shows without a viewer.
#[test]
fn setting_the_quadding_reports_a_regenerated_appearance() {
    let dir = TempDir::new("edit-field-q");
    let pdf = field_to_edit(&dir, "AV");
    let out = dir.join("edited.pdf");

    let r = run(&[
        "edit-field",
        pdf.to_str().unwrap(),
        "--name",
        "Customer",
        "--quadding",
        "2",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
    assert!(
        stdout(&r).contains("regenerated=1"),
        "justification is painted into the stream, so a /Q change must \
         rebuild it: {}",
        stdout(&r)
    );
}

/// Clearing redraws too — it is a justification change like any other.
#[test]
fn clearing_the_quadding_reports_a_regenerated_appearance() {
    let dir = TempDir::new("edit-field-qclear");
    let pdf = field_to_edit(&dir, "AV");
    let centred = dir.join("centred.pdf");
    let cleared = dir.join("cleared.pdf");

    let r = run(&[
        "edit-field",
        pdf.to_str().unwrap(),
        "--name",
        "Customer",
        "--quadding",
        "1",
        "-o",
        centred.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));

    let r = run(&[
        "edit-field",
        centred.to_str().unwrap(),
        "--name",
        "Customer",
        "--clear-quadding",
        "-o",
        cleared.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
    assert!(stdout(&r).contains("regenerated=1"), "{}", stdout(&r));
}

/// The refusal names the RIGHT table.
///
/// It cited "§12.7.4.3 Table 233" — which is the signature-field `/Lock`
/// dictionary, not quadding. `/Q` is §12.7.3.3 Table 222, as `vartext.rs`
/// said all along. An operator chasing a refusal into the standard would have
/// landed in the wrong clause.
#[test]
fn a_bad_quadding_is_refused_and_cites_table_222() {
    let dir = TempDir::new("edit-field-qbad");
    let pdf = field_to_edit(&dir, "AV");
    let out = dir.join("edited.pdf");

    let r = run(&[
        "edit-field",
        pdf.to_str().unwrap(),
        "--name",
        "Customer",
        "--quadding",
        "7",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_ne!(
        code(&r),
        0,
        "a fourth justification is not one pdfcer can name"
    );
    let err = stderr(&r);
    assert!(err.contains("12.7.3.3"), "{err}");
    assert!(err.contains("Table 222"), "{err}");
    assert!(!out.exists(), "and nothing was written");
}

// ---------------------------------------------------------------------------
// `set-field-script` (`Pass 308.6`, request `G024`)
// ---------------------------------------------------------------------------

/// The round trip through a real process: write a format, and `list-scripts`
/// reads it back as the helper it was.
#[test]
fn a_format_written_by_the_cli_reads_back_as_that_helper() {
    let dir = TempDir::new("sfs-format");
    let pdf = field_to_edit(&dir, "1234.56");
    let out = dir.join("formatted.pdf");

    let r = run(&[
        "set-field-script",
        pdf.to_str().unwrap(),
        "--name",
        "Customer",
        "--format-number",
        "2,0,0,0,$,true",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
    let line = stdout(&r);
    assert!(line.contains("trigger=format"), "{line}");
    assert!(line.contains("applied=AFNumber_Format"), "{line}");
    assert!(line.contains("replaced=-"), "nothing was displaced: {line}");
    assert!(
        line.contains("keystroke=1"),
        "the paired input filter is written and disclosed: {line}"
    );
}

/// A calculation registers itself in `/CO`, and the line says where.
#[test]
fn a_calculation_reports_its_place_in_the_calculation_order() {
    let dir = TempDir::new("sfs-calc");
    let pdf = field_to_edit(&dir, "");
    let out = dir.join("calc.pdf");

    let r = run(&[
        "set-field-script",
        pdf.to_str().unwrap(),
        "--name",
        "Customer",
        "--calculate",
        "SUM:Customer",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
    let line = stdout(&r);
    assert!(line.contains("applied=AFSimple_Calculate"), "{line}");
    assert!(line.contains("co_position=0"), "{line}");
    assert!(line.contains("co_entries=1"), "{line}");
}

/// A lower-case operation code is REFUSED, not helpfully upcased.
///
/// `SimpleOp::from_code` is case sensitive because Acrobat writes `"SUM"`.
/// Accepting `"sum"` here would let the CLI author a call pdfcer's own
/// classifier reads back as `Custom` — a script it wrote and cannot describe.
#[test]
fn a_lower_case_operation_code_is_refused() {
    let dir = TempDir::new("sfs-case");
    let pdf = field_to_edit(&dir, "");
    let out = dir.join("nope.pdf");

    let r = run(&[
        "set-field-script",
        pdf.to_str().unwrap(),
        "--name",
        "Customer",
        "--calculate",
        "sum:Customer",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_ne!(code(&r), 0);
    assert!(stderr(&r).contains("case sensitive"), "{}", stderr(&r));
    assert!(!out.exists(), "nothing was written");
}

/// Two helper arguments are refused rather than prioritised.
#[test]
fn two_helpers_in_one_run_are_refused() {
    let dir = TempDir::new("sfs-two");
    let pdf = field_to_edit(&dir, "");
    let out = dir.join("nope.pdf");

    let r = run(&[
        "set-field-script",
        pdf.to_str().unwrap(),
        "--name",
        "Customer",
        "--format-date",
        "0",
        "--format-time",
        "1",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_ne!(code(&r), 0);
    assert!(stderr(&r).contains("exactly one"), "{}", stderr(&r));
    assert!(!out.exists());
}

/// `--clear --trigger format` removes the entry and its keystroke twin.
#[test]
fn clearing_a_format_reports_what_it_removed() {
    let dir = TempDir::new("sfs-clear");
    let pdf = field_to_edit(&dir, "");
    let formatted = dir.join("formatted.pdf");
    let cleared = dir.join("cleared.pdf");

    let r = run(&[
        "set-field-script",
        pdf.to_str().unwrap(),
        "--name",
        "Customer",
        "--format-date",
        "0",
        "-o",
        formatted.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));

    let r = run(&[
        "set-field-script",
        formatted.to_str().unwrap(),
        "--name",
        "Customer",
        "--clear",
        "--trigger",
        "format",
        "-o",
        cleared.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
    let line = stdout(&r);
    assert!(line.contains("applied=-"), "{line}");
    assert!(
        line.contains("replaced=AFDate_Format"),
        "it names what it took away: {line}"
    );
}

/// Rule 4 on every command that redraws a field as a side effect: the Ω has
/// no `WinAnsi` code and is drawn as `?`, and each command says so.
#[test]
fn a_side_effect_redraw_discloses_what_it_substituted() {
    let dir = TempDir::new("edit-field-layout");
    let pdf = field_to_edit(&dir, "Ωx");
    let p = |name: &str| dir.join(name).to_str().unwrap().to_owned();
    let src = pdf.to_str().unwrap();
    let runs: [(&str, Vec<&str>); 4] = [
        (
            "edit-field",
            vec!["--quadding", "1", "--default-value", "Ωx"],
        ),
        ("edit-widget", vec!["--index", "0", "--background", "0.5"]),
        ("rotate-widget", vec!["--index", "0", "--degrees", "90"]),
        ("reset-form", vec!["--apply"]),
    ];
    let mut input = src.to_owned();
    for (i, (cmd, extra)) in runs.iter().enumerate() {
        let out = p(&format!("step{i}.pdf"));
        let mut args = vec![*cmd, input.as_str()];
        if *cmd != "reset-form" {
            args.extend(["--name", "Customer"]);
        }
        args.extend(extra.iter().copied());
        args.extend(["-o", out.as_str()]);
        let r = run(&args);
        assert_eq!(code(&r), 0, "{cmd}: {}", stderr(&r));
        assert!(
            stderr(&r).contains("had no WinAnsi code"),
            "{cmd} redrew the field and did not disclose the substitution: {}",
            stderr(&r)
        );
        input = out;
    }
}

/// A property written and not drawn is said, not reported as a redraw: a
/// check box's `/DA` (its artwork is shapes, not text) and a text field's
/// `/MK /CA` (only a push button or check box draws a caption).
#[test]
fn a_property_pdfcer_does_not_draw_is_disclosed_not_reported_redrawn() {
    let dir = TempDir::new("edit-field-not-painted");
    let src = dir.write("blank.pdf", &multipage_pdf(&["0 0 0 rg 0 0 10 10 re f"]));
    let boxed = dir.join("box.pdf");
    let r = run(&[
        "add-check-box",
        src.to_str().unwrap(),
        "--name",
        "Agree",
        "--page",
        "1",
        "--rect",
        "20,20,44,44",
        "--no-tooltip",
        "-o",
        boxed.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
    let out = dir.join("da.pdf");
    let r = run(&[
        "edit-field",
        boxed.to_str().unwrap(),
        "--name",
        "Agree",
        "--font",
        "helvetica",
        "--font-size",
        "10",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
    assert!(stdout(&r).contains("regenerated=0"), "{}", stdout(&r));
    assert!(
        stderr(&r).contains("did NOT redraw"),
        "a /DA written and not drawn went unsaid: {}",
        stderr(&r)
    );

    let text = field_to_edit(&dir, "Hi");
    let out = dir.join("caption.pdf");
    let r = run(&[
        "edit-widget",
        text.to_str().unwrap(),
        "--name",
        "Customer",
        "--index",
        "0",
        "--caption",
        "X",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
    assert!(stdout(&r).contains("regenerated=0"), "{}", stdout(&r));
    assert!(
        stderr(&r).contains("did NOT redraw"),
        "a caption written and not drawn went unsaid: {}",
        stderr(&r)
    );
}

/// `--scale-stroke-width` draws the border at the scaled width, not only
/// records it in `/BS`.
#[test]
fn a_scaled_border_width_is_drawn() {
    let dir = TempDir::new("edit-widget-stroke");
    let src = dir.write("blank.pdf", &multipage_pdf(&["0 0 0 rg 0 0 10 10 re f"]));
    let pdf = dir.join("framed.pdf");
    let r = run(&[
        "add-text-field",
        src.to_str().unwrap(),
        "--name",
        "Customer",
        "--page",
        "1",
        "--rect",
        "10,10,110,34",
        "--no-tooltip",
        "--border-color",
        "0",
        "-o",
        pdf.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
    let out = dir.join("scaled.pdf");
    let r = run(&[
        "edit-widget",
        pdf.to_str().unwrap(),
        "--name",
        "Customer",
        "--rect",
        "10,10,310,82",
        "--scale-stroke-width",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
    assert!(stdout(&r).contains("regenerated=1"), "{}", stdout(&r));
    let bytes = std::fs::read(&out).unwrap();
    assert!(
        bytes.windows(4).any(|w| w == b"\n3 w"),
        "the redraw kept the old border width"
    );
}

/// A field with no `/Q` of its own is filled with the `/AcroForm` `/Q`
/// (Table 218's document-wide default), exactly as if it carried it.
#[test]
fn a_fill_honours_the_forms_default_quadding() {
    let dir = TempDir::new("acroform-q");
    let pdf = |acro_q: &str, field_q: &str| {
        build_pdf(&[
            (
                1,
                format!(
                    "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] {acro_q} \
                     /DA (/Helv 10 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >> >>"
                ),
            ),
            (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned()),
            (
                3,
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [4 0 R] >>"
                    .to_owned(),
            ),
            (
                4,
                format!(
                    "<< /FT /Tx /T (t) /Type /Annot /Subtype /Widget /P 3 0 R \
                     /Rect [20 50 200 72] {field_q} >>"
                ),
            ),
            (
                5,
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica \
                 /Encoding /WinAnsiEncoding >>"
                    .to_owned(),
            ),
        ])
    };
    let text_matrix = |name: &str, bytes: Vec<u8>| {
        let src = dir.write(&format!("{name}.pdf"), &bytes);
        let out = dir.join(&format!("{name}-filled.pdf"));
        let r = run(&[
            "fill-field",
            src.to_str().unwrap(),
            "--set",
            "t=Hi",
            "-o",
            out.to_str().unwrap(),
        ]);
        assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
        let filled = String::from_utf8_lossy(&std::fs::read(&out).unwrap()).into_owned();
        filled
            .lines()
            .find(|l| l.ends_with(" Tm"))
            .expect("a text matrix in the filled appearance")
            .to_owned()
    };
    assert_eq!(
        text_matrix("inherited", pdf("/Q 1", "")),
        text_matrix("own", pdf("", "/Q 1")),
        "the form-wide centring was not drawn"
    );
}

/// Resetting a multi-select list box moves `/I` to the default's position in
/// `/Opt` (Table 231); the filled `[1 2]` would keep the old items selected.
#[test]
fn a_reset_reindexes_a_list_box_selection() {
    let dir = TempDir::new("reset-list-box");
    let src = dir.write("blank.pdf", &multipage_pdf(&["0 0 0 rg 0 0 10 10 re f"]));
    let p = |name: &str| dir.join(name).to_str().unwrap().to_owned();
    let steps: [Vec<&str>; 4] = [
        vec![
            "add-choice-field",
            "--name",
            "L",
            "--page",
            "1",
            "--rect",
            "20,50,200,110",
            "--no-tooltip",
            "--option",
            "a",
            "--option",
            "b",
            "--option",
            "c",
            "--multi-select",
        ],
        vec!["fill-field", "--set", "L=b|c"],
        vec!["edit-field", "--name", "L", "--default-value", "a"],
        vec!["reset-form", "--apply"],
    ];
    let mut input = src.to_str().unwrap().to_owned();
    for (i, step) in steps.iter().enumerate() {
        let out = p(&format!("step{i}.pdf"));
        let mut args = vec![step[0], input.as_str()];
        args.extend(step[1..].iter().copied());
        args.extend(["-o", out.as_str()]);
        let r = run(&args);
        assert_eq!(code(&r), 0, "{}: {}", step[0], stderr(&r));
        input = out;
    }
    let bytes = std::fs::read(&input).unwrap();
    let last = bytes
        .windows(4)
        .rposition(|w| w == b"/V (")
        .expect("a /V string");
    assert!(
        bytes[last..].starts_with(b"/V (a)/I [0]"),
        "the reset left the filled selection indexed: {}",
        String::from_utf8_lossy(&bytes[last..(last + 20).min(bytes.len())])
    );
}

/// `--default-selection`, repeated, gives a multi-select list box a
/// multi-value `/DV`, stored as export values, and a reset restores it.
#[test]
fn a_multi_select_default_is_set_and_restored() {
    let dir = TempDir::new("default-selection");
    let src = dir.write("blank.pdf", &multipage_pdf(&["0 0 0 rg 0 0 10 10 re f"]));
    let p = |name: &str| dir.join(name).to_str().unwrap().to_owned();
    let steps: [Vec<&str>; 4] = [
        vec![
            "add-choice-field",
            "--name",
            "L",
            "--page",
            "1",
            "--rect",
            "20,50,200,110",
            "--no-tooltip",
            "--option",
            "A=Alpha",
            "--option",
            "B=Beta",
            "--option",
            "C=Gamma",
            "--multi-select",
        ],
        vec!["fill-field", "--set", "L=B"],
        vec![
            "edit-field",
            "--name",
            "L",
            "--default-selection",
            "Alpha",
            "--default-selection",
            "C",
        ],
        vec!["reset-form", "--apply"],
    ];
    let mut input = src.to_str().unwrap().to_owned();
    for (i, step) in steps.iter().enumerate() {
        let out = p(&format!("step{i}.pdf"));
        let mut args = vec![step[0], input.as_str()];
        args.extend(step[1..].iter().copied());
        args.extend(["-o", out.as_str()]);
        let r = run(&args);
        assert_eq!(code(&r), 0, "{}: {}", step[0], stderr(&r));
        input = out;
    }
    let text = String::from_utf8_lossy(&std::fs::read(&input).unwrap()).into_owned();
    assert!(
        text.contains("/V [(A) (C)]/I [0 2]/DV [(A) (C)]"),
        "the reset did not restore the multi-value default: {text}"
    );
}

/// A fill that draws with the document's own `/DR` font centres the single
/// line by that font's `/FontDescriptor` `/Ascent` and `/Descent` (Table 122):
/// (22 - 900 x 12 / 1000 + 200 x 12 / 1000) / 2, not Helvetica's 718 / 207.
#[test]
fn a_fill_places_the_baseline_by_the_dr_fonts_own_ascent() {
    let dir = TempDir::new("dr-font-ascent");
    let src = dir.write(
        "ascent.pdf",
        &build_pdf(&[
            (
                1,
                "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] \
                 /DR << /Font << /F1 5 0 R >> >> >> >>"
                    .to_owned(),
            ),
            (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned()),
            (
                3,
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [4 0 R] >>"
                    .to_owned(),
            ),
            (
                4,
                "<< /FT /Tx /T (t) /Type /Annot /Subtype /Widget /P 3 0 R \
                 /Rect [20 50 200 72] /DA (/F1 12 Tf 0 g) >>"
                    .to_owned(),
            ),
            (
                5,
                "<< /Type /Font /Subtype /TrueType /BaseFont /Calibri \
                 /Encoding /WinAnsiEncoding /FirstChar 72 /LastChar 72 /Widths [1000] \
                 /FontDescriptor << /Ascent 900 /Descent -200 >> >>"
                    .to_owned(),
            ),
        ]),
    );
    let out = dir.join("ascent-filled.pdf");
    let r = run(&[
        "fill-field",
        src.to_str().unwrap(),
        "--set",
        "t=Hi",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
    let filled = String::from_utf8_lossy(&std::fs::read(&out).unwrap()).into_owned();
    let tm = filled
        .lines()
        .find(|l| l.ends_with(" Tm"))
        .expect("a text matrix in the filled appearance");
    let y: f64 = tm.split(' ').nth(5).unwrap().parse().unwrap();
    assert!((y - 6.8).abs() < 1e-6, "baseline at {y} in {tm:?}");
}

/// A `/DR` font whose `/Differences` moves glyphs is filled with ITS codes:
/// "HA" is written as `(AH)`, the codes that show H and A in this font
/// (§9.6.6.1), not the WinAnsi `(HA)` that would draw "AH".
#[test]
fn a_fill_writes_a_re_encoded_dr_fonts_own_codes() {
    let dir = TempDir::new("dr-font-differences");
    let src = dir.write(
        "differences.pdf",
        &build_pdf(&[
            (
                1,
                "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] \
                 /DR << /Font << /F1 5 0 R >> >> >> >>"
                    .to_owned(),
            ),
            (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned()),
            (
                3,
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [4 0 R] >>"
                    .to_owned(),
            ),
            (
                4,
                "<< /FT /Tx /T (t) /Type /Annot /Subtype /Widget /P 3 0 R \
                 /Rect [20 50 200 72] /DA (/F1 12 Tf 0 g) >>"
                    .to_owned(),
            ),
            (
                5,
                "<< /Type /Font /Subtype /TrueType /BaseFont /Calibri \
                 /Encoding << /BaseEncoding /WinAnsiEncoding /Differences [65 /H 72 /A] >> \
                 /FirstChar 65 /LastChar 72 /Widths [500 0 0 0 0 0 0 1000] >>"
                    .to_owned(),
            ),
        ]),
    );
    let out = dir.join("differences-filled.pdf");
    let r = run(&[
        "fill-field",
        src.to_str().unwrap(),
        "--set",
        "t=HA",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
    let filled = String::from_utf8_lossy(&std::fs::read(&out).unwrap()).into_owned();
    assert!(
        filled.contains("(AH) Tj"),
        "WinAnsi codes written: {filled}"
    );
}

/// A `/Type0` `/Identity-H` `/DR` font is filled with its own two-byte
/// codes (Â§9.7.5.2), read back through its `/ToUnicode` CMap: "HA" is
/// written as CIDs 0x002B and 0x0024, not the one-byte WinAnsi `(HA)`.
#[test]
fn a_fill_writes_a_composite_dr_fonts_two_byte_codes() {
    let dir = TempDir::new("dr-font-type0");
    let cmap = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
                1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
                3 beginbfchar <0003> <0020> <0024> <0041> <002B> <0048> endbfchar\n\
                endcmap end end";
    let src = dir.write(
        "type0.pdf",
        &build_pdf(&[
            (
                1,
                "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] \
                 /DR << /Font << /F1 5 0 R >> >> >> >>"
                    .to_owned(),
            ),
            (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned()),
            (
                3,
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [4 0 R] >>"
                    .to_owned(),
            ),
            (
                4,
                "<< /FT /Tx /T (t) /Type /Annot /Subtype /Widget /P 3 0 R \
                 /Rect [20 50 200 72] /DA (/F1 12 Tf 0 g) >>"
                    .to_owned(),
            ),
            (
                5,
                "<< /Type /Font /Subtype /Type0 /BaseFont /Calibri /Encoding /Identity-H \
                 /ToUnicode 6 0 R /DescendantFonts [<< /Type /Font /Subtype /CIDFontType2 \
                 /BaseFont /Calibri /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) \
                 /Supplement 0 >> /W [36 [250] 43 [1000]] >>] >>"
                    .to_owned(),
            ),
            (
                6,
                format!(
                    "<< /Length {} >>\nstream\n{cmap}\nendstream",
                    cmap.len() + 1
                ),
            ),
        ]),
    );
    let out = dir.join("type0-filled.pdf");
    let r = run(&[
        "fill-field",
        src.to_str().unwrap(),
        "--set",
        "t=HA",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code(&r), 0, "stderr: {}", stderr(&r));
    let filled = String::from_utf8_lossy(&std::fs::read(&out).unwrap()).into_owned();
    assert!(
        filled.contains("(\\000+\\000$) Tj"),
        "one-byte codes written into a composite font: {filled}"
    );
}

/// `flatten --field A` then `flatten --field B` on the same page: the
/// saved page binds both burned appearances, under different names.
#[test]
fn two_flatten_runs_on_one_page_keep_both_burns() {
    use pdfcer_model::graph::ObjectGraph as _;
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/forms/nested-form.pdf");
    let dir = std::env::temp_dir();
    let tag = std::process::id();
    let regen = dir.join(format!("pdfcer_flat2_regen_{tag}.pdf"));
    let one = dir.join(format!("pdfcer_flat2_one_{tag}.pdf"));
    let two = dir.join(format!("pdfcer_flat2_two_{tag}.pdf"));
    let s = |p: &PathBuf| p.to_str().unwrap().to_owned();
    for args in [
        vec![
            "regenerate-appearances".to_owned(),
            s(&src),
            "-o".into(),
            s(&regen),
        ],
        vec![
            "flatten".into(),
            s(&regen),
            "--field".into(),
            "Personal.Address.Zip".into(),
            "-o".into(),
            s(&one),
        ],
        vec![
            "flatten".into(),
            s(&one),
            "--field".into(),
            "Personal.Address.City".into(),
            "-o".into(),
            s(&two),
        ],
    ] {
        let out = Command::new(BIN).args(&args).output().expect("runs");
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let doc = pdfcer_model::document::Document::load(&two).expect("loads");
    let session = pdfcer_core::edit::EditSession::new(doc);
    let graph = session.graph();
    let page = session.pages().expect("pages")[0].id;
    let xobjects = graph
        .resolved(page)
        .as_dict()
        .and_then(|d| d.get(b"Resources").map(|o| graph.resolve(o).clone()))
        .and_then(|r| r.as_dict().and_then(|r| r.get(b"XObject").cloned()))
        .map(|x| graph.resolve(&x).clone())
        .and_then(|x| x.as_dict().cloned())
        .expect("page has /XObject");
    assert_eq!(xobjects.iter().count(), 2, "{xobjects:?}");
    for p in [regen, one, two] {
        let _ = std::fs::remove_file(p);
    }
}
