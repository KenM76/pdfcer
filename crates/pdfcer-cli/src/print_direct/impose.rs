//! `print --n-up`, `--booklet` and `--poster` through the driver with the
//! sheets sent as vector graphics.
//!
//! The sheets are composed as a PDF first ([`pdfcer_print::compose`]),
//! sized to the printer's printable area, and that PDF prints through the
//! plain per-page route at fit, which sends each sheet as a metafile when
//! it can and as an image only when it must, naming each sheet's route.
//! Jobs this cannot express keep the image route: see [`vector_sheets_wanted`].

// Only the Windows driver route composes sheets; the pure parts are
// compiled and tested everywhere.
#![cfg_attr(not(windows), allow(dead_code, unused_imports))]

use std::path::{Path, PathBuf};

use pdfcer_print::compose::{Paper, Shape};

use crate::print::CommentsArg;
use crate::print_output::{ColorArg, PrintOutput};

/// Whether an imposed job of `shape` goes to the driver as composed vector
/// sheets: it is imposed, every page is wanted in colour as vectors, and
/// the comment scope is one the composed sheets can carry (a fields-only
/// job prints no page content, which composing cannot express).
pub(crate) fn vector_sheets_wanted(
    shape: Shape,
    output: &PrintOutput,
    comments: CommentsArg,
) -> bool {
    shape != Shape::Pages
        && !output.print_as_image
        && output.color == ColorArg::Color
        && output.printer_colour.is_none()
        && !output.separations
        && comments != CommentsArg::FieldsOnly
}

/// The paper the sheets are composed on: the printable area alone, so a
/// sheet printed at fit lands on it at exactly 100 % with nothing clipped.
pub(crate) fn sheet_paper(printable_pt: (f64, f64)) -> Paper {
    Paper::portrait(printable_pt, printable_pt, (0.0, 0.0))
}

/// The settings the composed sheets print with: the merged job's copies,
/// duplex and tray choice, at fit, every page, with no presets of its own.
pub(crate) fn sheet_request(
    job: &crate::print_presets::Effective,
) -> crate::print_presets::Requested {
    crate::print_presets::Requested {
        scale: Some(crate::print::PrintScaleArg::Fit),
        scale_percent: None,
        pages: None,
        copies: Some(job.copies),
        duplex: Some(job.duplex),
        pick_tray: job.pick_tray,
    }
}

/// The output the composed sheets print with: the header, footer and
/// printer's marks were already stamped onto the source pages.
pub(crate) fn sheet_output(output: &PrintOutput) -> PrintOutput {
    let mut out = output.clone();
    out.header = None;
    out.footer = None;
    out.marks.clear();
    out
}

/// Delete the annotations `comments` does not print from `session` (never
/// saved), so composing burns only the ones the scope paints. Widgets and
/// pop-ups are left: a widget is a field and a pop-up goes with its parent.
pub(crate) fn drop_unprinted_comments(
    session: &mut pdfcer_core::edit::EditSession,
    comments: CommentsArg,
) -> Result<(), pdfcer_core::edit::EditError> {
    let scope = comments.to_scope();
    let pages = session.pages()?;
    let mut ids = Vec::new();
    for page in &pages {
        for a in pdfcer_core::annot::page_annotations(&session.graph(), page.id) {
            let class = pdfcer_render::AnnotationClass::of_subtype(&a.subtype);
            if a.is_widget() || a.subtype == b"Popup" || scope.paints_class(class) {
                continue;
            }
            ids.extend(a.id);
        }
    }
    for id in ids {
        session.annotations_mut().delete_annotation(id)?;
    }
    Ok(())
}

/// A folder holding one composed job, removed when dropped.
pub(crate) struct ComposedFile {
    dir: PathBuf,
    /// The composed PDF, named as the source file was.
    pub path: PathBuf,
}

impl ComposedFile {
    /// Write `pdf` under a fresh temporary folder as `name`.
    pub(crate) fn write(pdf: &[u8], name: &str) -> std::io::Result<Self> {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("pdfcer-sheets-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let file = if name.is_empty() { "sheets.pdf" } else { name };
        let path = dir.join(file);
        std::fs::write(&path, pdf)?;
        Ok(Self { dir, path })
    }
}

impl Drop for ComposedFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.dir);
    }
}

/// Compose `input`'s imposed job as vector sheets for the driver's
/// printable area and hand the composed file to `print`. `None` when the
/// job keeps the image route (the reason is printed).
#[cfg(windows)]
pub(crate) fn print_as_vector_sheets(
    input: &Path,
    job: &crate::print_direct::DirectJob<'_>,
    (paper, paper_size): (Option<&str>, Option<&str>),
    print: &mut dyn FnMut(&Path, &crate::print_presets::Effective, &PrintOutput) -> u8,
) -> Option<u8> {
    use pdfcer_core::edit::{PrintReadyError, check_print_permission};
    let fallback = |why: &str| {
        eprintln!("pdfcer: the imposed sheets print as images: {why}.");
        None
    };
    let doc = crate::cli::open_document(input).ok()?;
    match check_print_permission(&doc) {
        Ok(()) => {}
        Err(PrintReadyError::LowQualityPrintingOnly) => {
            return fallback("this password allows low-quality printing only");
        }
        Err(_) => return None,
    }
    let mut staged = match crate::print_remote::stage(input, &job.remote) {
        Ok(s) => s,
        Err(code) => return Some(code),
    };
    if let Err(err) = drop_unprinted_comments(&mut staged.session, job.comments) {
        return fallback(&format!("the comments left out cannot be removed ({err})"));
    }
    let order = crate::print_direct::sequence(&staged.selected, job.remote.subset, job.reverse);
    let name = crate::print::print_target(job.remote.printer).ok()?;
    let (selection, _) = crate::print::resolve_paper(&name, paper, paper_size).ok()?;
    let caps = pdfcer_print::printer_caps_for(&name, None, selection).ok()?;
    let req = pdfcer_print::compose::Request {
        paper: sheet_paper(caps.printable_pt),
        shape: job.shape,
        mode: pdfcer_print::ScaleMode::Fit,
        orientation: job.remote.orientation.to_orientation(),
        label: &staged.name,
    };
    let composed = match pdfcer_print::compose::compose(&mut staged.session, &order, &req) {
        Ok(c) => c,
        Err(err) => return fallback(&err.to_string()),
    };
    composed.notes.iter().for_each(|n| eprintln!("pdfcer: {n}"));
    let file = match ComposedFile::write(&composed.pdf, &staged.name) {
        Ok(f) => f,
        Err(err) => return fallback(&format!("the composed sheets could not be written ({err})")),
    };
    eprintln!(
        "pdfcer: composed {} sheet side(s) from {}; each prints as vectors where it can.",
        composed.pages,
        input.display()
    );
    Some(print(
        &file.path,
        &staged.job,
        &sheet_output(job.remote.output),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imposed_colour_jobs_want_vector_sheets() {
        let out = PrintOutput::default();
        let n_up = Shape::for_job(Some((2, false)), None, None);
        assert!(vector_sheets_wanted(n_up, &out, CommentsArg::Document));
        assert!(!vector_sheets_wanted(
            Shape::Pages,
            &out,
            CommentsArg::Document
        ));
        assert!(!vector_sheets_wanted(n_up, &out, CommentsArg::FieldsOnly));
        let image = PrintOutput {
            print_as_image: true,
            ..PrintOutput::default()
        };
        assert!(!vector_sheets_wanted(n_up, &image, CommentsArg::Document));
    }

    #[test]
    fn composed_sheets_fill_the_printable_area_exactly() {
        use pdfcer_core::edit::EditSession;
        use pdfcer_core::page_tree::Rect;
        let letter = Rect::from_corners(0.0, 0.0, 612.0, 792.0);
        let doc = pdfcer_core::text_edit::blank_document(letter, 3).expect("blank");
        let mut session = EditSession::new(doc);
        let req = pdfcer_print::compose::Request {
            paper: sheet_paper((576.0, 756.0)),
            shape: Shape::for_job(Some((2, false)), None, None),
            mode: pdfcer_print::ScaleMode::Fit,
            orientation: pdfcer_print::Orientation::Auto,
            label: "x.pdf",
        };
        let composed =
            pdfcer_print::compose::compose(&mut session, &[0, 1, 2], &req).expect("composes");
        let sheets =
            EditSession::new(crate::cli::open_document_bytes(composed.pdf.clone()).expect("opens"));
        let pages = sheets.pages().expect("pages");
        assert_eq!(pages.len(), 2);
        for p in &pages {
            let mut sides = [p.media_box.width(), p.media_box.height()];
            sides.sort_by(f64::total_cmp);
            let fits = (sides[0] - 576.0).abs() < 0.01 && (sides[1] - 756.0).abs() < 0.01;
            assert!(fits, "{sides:?}");
        }
    }

    #[test]
    fn the_composed_file_is_removed_with_its_folder() {
        let file = ComposedFile::write(b"%PDF-1.7", "a.pdf").expect("writes");
        let (path, dir) = (file.path.clone(), file.dir.clone());
        assert!(path.exists());
        drop(file);
        assert!(!path.exists() && !dir.exists());
    }

    #[test]
    fn sheet_output_drops_what_the_source_already_carries() {
        let out = PrintOutput {
            header: Some(("h".into(), crate::print_output::AlignArg::default())),
            ..PrintOutput::default()
        };
        assert!(sheet_output(&out).header.is_none());
    }
}
