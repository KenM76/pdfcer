//! Printer's marks: each page grows past its trim box and the marks are drawn
//! in the new band (ISO 32000-1 §14.11.2).

use pdfcer_forms::annot_author::rect_array;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, BoxResolution, Page};
use pdfcer_pagemarks::printer_marks::{
    MarksLayout, PrinterMarks, PrinterMarksError, PrinterMarksOutcome, clip_content, marks_content,
};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::page_overlay::put_resource;
use pdfcer_session::session::SessionCore;

use super::stamp::{check_page_stamp, free_name_in, selected_pages};
use super::{PageEditError, commit_writes};

/// The objects every marked page shares.
struct Shared {
    font: ObjId,
    all: ObjId,
}

/// `PageOpsMut::add_printer_marks`.
pub fn add_printer_marks<H: SessionHost + ?Sized>(
    host: &mut H,
    marks: &PrinterMarks,
) -> Result<PrinterMarksOutcome, PageEditError> {
    check_page_stamp(host.core())?;
    marks.check()?;
    let pages = page_tree::pages_in(host.core())?;
    let selected = selected_pages(marks.pages.as_deref(), pages.len())?;
    if selected.is_empty() {
        return Err(PrinterMarksError::NoPages.into());
    }
    let core = host.core_mut();
    let mut objects = Vec::new();
    let shared = marks_shared(core, &mut objects)?;
    let mut outcome = PrinterMarksOutcome::new(selected.clone());
    for &index in &selected {
        let Some(page) = pages.get(index) else {
            continue;
        };
        if page.trim_box_resolution == BoxResolution::Defaulted {
            outcome.trim_assumed.push(index);
        }
        let info = marks.info_line(index.saturating_add(1), pages.len());
        let grown = mark_page(core, page, marks, &shared, &info, &mut objects)?;
        outcome.grown_by = outcome.grown_by.max(grown);
    }
    commit_writes(host, CommandKind::AddPrinterMarks, objects);
    Ok(outcome)
}

/// Helvetica and the `/Separation /All` colour space array.
fn marks_shared(
    core: &mut SessionCore,
    objects: &mut Vec<ObjectWrite>,
) -> Result<Shared, PageEditError> {
    let exhausted = || PageEditError::ObjectNumbersExhausted;
    let font = ObjId::new(core.alloc_number().ok_or_else(exhausted)?, 0);
    let mut f = Dict::new();
    for (k, v) in [
        (&b"Type"[..], &b"Font"[..]),
        (b"Subtype", b"Type1"),
        (b"BaseFont", b"Helvetica"),
        (b"Encoding", b"WinAnsiEncoding"),
    ] {
        f.insert(Name::from(k), Object::Name(Name::from(v)));
    }
    objects.push(ObjectWrite {
        id: font,
        before: None,
        after: Some(Object::Dict(f)),
    });
    // §8.6.6.4: `/All` still needs a valid alternate and tint transform;
    // full tint maps to all four process inks.
    let mut tint = Dict::new();
    tint.insert(Name::from(b"FunctionType"), Object::Integer(2));
    tint.insert(Name::from(b"N"), Object::Integer(1));
    for (k, v) in [
        (&b"Domain"[..], vec![0.0, 1.0]),
        (b"C0", vec![0.0; 4]),
        (b"C1", vec![1.0; 4]),
    ] {
        tint.insert(
            Name::from(k),
            Object::Array(v.into_iter().map(Object::Real).collect()),
        );
    }
    let all = ObjId::new(core.alloc_number().ok_or_else(exhausted)?, 0);
    objects.push(ObjectWrite {
        id: all,
        before: None,
        after: Some(Object::Array(vec![
            Object::Name(Name::from(b"Separation")),
            Object::Name(Name::from(b"All")),
            Object::Name(Name::from(b"DeviceCMYK")),
            Object::Dict(tint),
        ])),
    });
    Ok(Shared { font, all })
}

/// Write one page's boxes, resources and content; returns the band width it
/// grew by.
fn mark_page(
    core: &mut SessionCore,
    page: &Page,
    marks: &PrinterMarks,
    shared: &Shared,
    info: &str,
    objects: &mut Vec<ObjectWrite>,
) -> Result<f64, PageEditError> {
    let exhausted = || PageEditError::ObjectNumbersExhausted;
    let layout = MarksLayout::new(marks, page.trim_box, page.bleed_box);
    let mut resources = (*page.resources).clone();
    let font = free_name_in(core, &resources, b"Font", "Mk");
    put_resource(
        core,
        &mut resources,
        b"Font",
        &font,
        Object::Reference(shared.font),
    );
    let all = free_name_in(core, &resources, b"ColorSpace", "MkAll");
    put_resource(
        core,
        &mut resources,
        b"ColorSpace",
        &all,
        Object::Reference(shared.all),
    );
    let clip = core
        .new_stream(Dict::new(), &clip_content(layout.bleed), objects)
        .ok_or_else(exhausted)?;
    let content = marks_content(marks, &layout, &all, &font, info);
    let drawn = core
        .new_stream(Dict::new(), &content, objects)
        .ok_or_else(exhausted)?;
    let before = core.value(page.id).cloned();
    let mut updated = core
        .resolved(page.id)
        .as_dict()
        .cloned()
        .unwrap_or_default();
    let mut contents = vec![Object::Reference(clip)];
    contents.extend(content_refs(core, updated.get(b"Contents")));
    contents.push(Object::Reference(drawn));
    updated.insert(Name::from(b"Contents"), Object::Array(contents));
    updated.insert(Name::from(b"Resources"), Object::Dict(resources));
    for (key, rect) in [
        (&b"MediaBox"[..], layout.sheet),
        (b"CropBox", layout.sheet),
        (b"BleedBox", layout.bleed),
        (b"TrimBox", layout.trim),
        (b"ArtBox", page.art_box),
    ] {
        updated.insert(Name::from(key), rect_array(rect));
    }
    objects.push(ObjectWrite {
        id: page.id,
        before,
        after: Some(Object::Dict(updated)),
    });
    Ok(layout.band())
}

/// The page's `/Contents` as a list of entries, an indirect array opened
/// (§7.7.3.3: a stream or an array of streams).
fn content_refs(core: &SessionCore, contents: Option<&Object>) -> Vec<Object> {
    match contents {
        None => Vec::new(),
        Some(Object::Array(items)) => items.clone(),
        Some(Object::Reference(r)) => match core.resolved(*r) {
            Object::Array(items) => items.clone(),
            _ => vec![Object::Reference(*r)],
        },
        Some(other) => vec![other.clone()],
    }
}
