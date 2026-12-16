//! Placing an imported EMF ([`crate::emf_import`]) as vector content: drawn
//! into page content, or as a `/Stamp` annotation's appearance.

use super::place::{
    PlaceGate, PlaceHost, alloc, commit_drawn_form, commit_stamp, created, int, normalised,
    page_at, reals,
};
use crate::emf_import::{EmfImportNotes, ImportedEmf};
use pdfcer_fonts::fontdata::std14_base_font_name;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::{PageSlot, Rect};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;

/// What an EMF placement wrote.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PlacedEmf {
    /// The Form XObject holding the picture (`/BBox [0 0 w h]`, the EMF
    /// frame in points).
    pub form_id: ObjId,
    /// The appended page content stream that invokes the form (a content
    /// placement only).
    pub content_id: Option<ObjId>,
    /// The `/Stamp` annotation (a stamp placement only).
    pub annot_id: Option<ObjId>,
    /// The rectangle the picture fills, normalised.
    pub rect: Rect,
    /// Horizontal stretch: `rect.width / frame width`.
    pub scale_x: f64,
    /// Vertical stretch: `rect.height / frame height`.
    pub scale_y: f64,
    /// The two factors differ: the picture is squashed or stretched.
    pub distorted: bool,
    /// New objects written besides the form: image XObjects and their soft
    /// masks.
    pub objects_written: usize,
    /// What the import skipped, approximated or substituted — the
    /// disclosure a shell shows.
    pub notes: EmfImportNotes,
}

impl PlacedEmf {
    /// One line for a status bar or a CLI report: the placement, then
    /// [`EmfImportNotes::summary`] when there is anything to disclose.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut s = format!(
            "placed EMF in [{:.2} {:.2} {:.2} {:.2}]",
            self.rect.llx, self.rect.lly, self.rect.urx, self.rect.ury
        );
        if self.distorted {
            s.push_str(&format!(
                " (stretched: x {:.4}, y {:.4})",
                self.scale_x, self.scale_y
            ));
        }
        if !self.notes.is_empty() {
            s.push_str("; ");
            s.push_str(&self.notes.summary());
        }
        s
    }
}

/// Draw `emf` on page `page_index`, stretched to fill `rect`, as a Form
/// XObject (ISO 32000-1 §8.10) invoked from a new content stream appended to
/// the page (§7.8.2), as one [`CommandKind::AddEmf`] command.
///
/// # Errors
///
/// A degenerate `rect`, a refused gate, a page out of range or object
/// numbers exhausted, each as the host's error.
pub fn add_emf<H: PlaceHost>(
    host: &mut H,
    page_index: usize,
    rect: Rect,
    emf: &ImportedEmf,
) -> Result<PlacedEmf, H::Error> {
    let rect = normalised(rect)?;
    host.check_gate(PlaceGate::Content)?;
    let (page_id, slots) = emf_page(host, page_index)?;
    let mut objects = Vec::new();
    let form_id = stage_emf_form(host, emf, &mut objects)?;
    let objects_written = objects.len().saturating_sub(1);
    let (sx, sy) = scales(emf, rect);
    let content_id = commit_drawn_form(
        host,
        CommandKind::AddEmf,
        (page_id, &slots),
        form_id,
        [sx, sy, rect.llx, rect.lly],
        objects,
    )?;
    Ok(placed(
        form_id,
        (Some(content_id), None),
        rect,
        objects_written,
        emf,
    ))
}

/// Place `emf` as a `/Stamp` annotation (§12.5.6.12) whose `/AP /N` is the
/// picture's Form XObject; `finish` adds the caller's markup entries to the
/// annotation dictionary.
///
/// # Errors
///
/// As [`add_emf`], with the annotation gate.
pub fn stamp_emf<H: PlaceHost>(
    host: &mut H,
    page_index: usize,
    rect: Rect,
    emf: &ImportedEmf,
    finish: impl FnOnce(&mut Dict),
) -> Result<PlacedEmf, H::Error> {
    let rect = normalised(rect)?;
    host.check_gate(PlaceGate::Stamp)?;
    let (page_id, slots) = emf_page(host, page_index)?;
    let mut objects = Vec::new();
    let form_id = stage_emf_form(host, emf, &mut objects)?;
    let objects_written = objects.len().saturating_sub(1);
    let annot_id = commit_stamp(host, (page_id, &slots), form_id, rect, objects, finish)?;
    Ok(placed(
        form_id,
        (None, Some(annot_id)),
        rect,
        objects_written,
        emf,
    ))
}

fn emf_page<H: PlaceHost>(host: &H, page_index: usize) -> Result<(ObjId, Vec<PageSlot>), H::Error> {
    let slots = host.page_slots()?;
    let page_id = page_at(&slots, page_index)?;
    Ok((page_id, slots))
}

/// Stage the picture's images, then its Form XObject (pushed last, so
/// `objects.len() - 1` counts the rest); returns the form's id.
fn stage_emf_form<H: PlaceHost>(
    host: &mut H,
    emf: &ImportedEmf,
    objects: &mut Vec<ObjectWrite>,
) -> Result<ObjId, H::Error> {
    let mut xobjects = Dict::new();
    for (name, img) in emf.images() {
        let (id, _) = host.stage_image_xobject(img, objects)?;
        xobjects.insert(Name::from(name.as_bytes()), Object::Reference(id));
    }
    let mut fonts = Dict::new();
    for (name, face) in emf.fonts() {
        let mut f = Dict::new();
        f.insert(Name::from(b"Type"), Object::Name(Name::from(b"Font")));
        f.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Type1")));
        let base = std14_base_font_name(*face).as_bytes();
        f.insert(Name::from(b"BaseFont"), Object::Name(Name::from(base)));
        f.insert(
            Name::from(b"Encoding"),
            Object::Name(Name::from(b"WinAnsiEncoding")),
        );
        fonts.insert(Name::from(name.as_bytes()), Object::Dict(f));
    }
    let mut resources = Dict::new();
    if !xobjects.is_empty() {
        resources.insert(Name::from(b"XObject"), Object::Dict(xobjects));
    }
    if !fonts.is_empty() {
        resources.insert(Name::from(b"Font"), Object::Dict(fonts));
    }
    let (w, h) = emf.natural_size_pt();
    let data = pdfcer_model::filters::flate::encode(emf.content());
    let mut dict = Dict::new();
    dict.insert(Name::from(b"Type"), Object::Name(Name::from(b"XObject")));
    dict.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Form")));
    dict.insert(Name::from(b"BBox"), reals(&[0.0, 0.0, w, h]));
    dict.insert(Name::from(b"Resources"), Object::Dict(resources));
    dict.insert(
        Name::from(b"Filter"),
        Object::Name(Name::from(b"FlateDecode")),
    );
    dict.insert(Name::from(b"Length"), int(data.len()));
    let form_id = alloc(host)?;
    objects.push(created(
        form_id,
        Object::Stream(Stream {
            dict,
            data_span: host.core_mut().stage_bytes(&data),
        }),
    ));
    Ok(form_id)
}

fn scales(emf: &ImportedEmf, rect: Rect) -> (f64, f64) {
    let (w, h) = emf.natural_size_pt();
    (rect.width() / w, rect.height() / h)
}

fn placed(
    form_id: ObjId,
    (content_id, annot_id): (Option<ObjId>, Option<ObjId>),
    rect: Rect,
    objects_written: usize,
    emf: &ImportedEmf,
) -> PlacedEmf {
    let (scale_x, scale_y) = scales(emf, rect);
    PlacedEmf {
        form_id,
        content_id,
        annot_id,
        rect,
        scale_x,
        scale_y,
        distorted: (scale_x - scale_y).abs() > 1e-6 * scale_x.abs().max(scale_y.abs()),
        objects_written,
        notes: emf.notes().clone(),
    }
}
