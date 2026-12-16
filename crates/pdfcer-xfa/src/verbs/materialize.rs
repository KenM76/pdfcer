//! Replacing a dynamic XFA form's placeholder pages with painted ones and
//! removing the XFA layer (decision 204).

use std::collections::HashMap;

use super::fields::{WrittenPage, widget_ids, write_fields};
use super::{XfaFault, XfaHost, alloc_number, new_stream};
use crate::{
    BoundValue, FieldOutput, FontProgramKind, ImageStreams, LayoutPage, PaintNote, PaintOptions,
    PaintedFont, PaintedPage, PaintedWidget, Template, XfaFieldNote, XfaFonts, XfaImages,
    form_kind, paint_page_with, plan_fields,
};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;

/// What `EditSession::materialize_xfa` does with a signed form's
/// signatures, which the new pages cannot carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum XfaSignatures {
    /// Refuse with `EditError::XfaSigned`, or
    /// `EditError::CertificationForbidsChange` when a certification
    /// forbids page changes. The default.
    #[default]
    Refuse,
    /// Remove them: the catalog's `/Perms` (certification and usage
    /// rights) and the AcroForm's `/SigFlags` go with the fields. A
    /// signature over the original revision then reports the document
    /// changed after signing, which it was.
    Remove,
}

/// What `EditSession::materialize_xfa` wrote and dropped, for the caller
/// to disclose: every page is inferred content (rule 4).
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct XfaMaterializeOutcome {
    /// Pages written, one per layout page.
    pub pages_written: usize,
    /// Placeholder pages the new ones replaced.
    pub pages_replaced: usize,
    /// What each page drew differently or left out: (0-based page, note).
    pub notes: Vec<(usize, PaintNote)>,
    /// Images written as image XObjects.
    pub images: usize,
    /// Top-level `/AcroForm /Fields` entries removed with the placeholder
    /// pages.
    pub fields_dropped: usize,
    /// Whether a usage-rights signature (`/Perms /UR3`, §12.8.2.3) was
    /// removed: it signed the XFA form, which is gone.
    pub usage_rights_removed: bool,
    /// Signatures removed under [`XfaSignatures::Remove`], certification
    /// included, usage rights not.
    pub signatures_removed: usize,
    /// Each supplied face drawn, once per `/BaseFont`: embedded when its
    /// [`PaintedFont::program`] is set, else referenced by name (see its
    /// [`PaintedFont::refusal`]).
    pub fonts: Vec<PaintedFont>,
    /// Fields written fillable under [`FieldOutput::Fillable`]; `0` when
    /// flat.
    pub fields_written: usize,
    /// What the fillable fields could not carry from their XFA fields.
    pub field_notes: Vec<XfaFieldNote>,
}

/// Replace the placeholder pages with `pages` painted, and strip the XFA layer.
///
/// # Errors
///
/// The host's gate refusals and an [`XfaFault`].
pub fn materialize<H: XfaHost>(
    host: &mut H,
    template: &Template,
    bound: &[BoundValue],
    pages: &[LayoutPage],
    paint: &PaintOptions,
    fonts: &XfaFonts,
    signatures: XfaSignatures,
) -> Result<XfaMaterializeOutcome, H::Error> {
    let (remove, signed) = may_materialize(host, signatures)?;
    let mut painted = paint_xfa_pages(host, template, pages, paint, fonts);
    let widgets: Vec<Vec<PaintedWidget>> = painted
        .iter_mut()
        .map(|p| std::mem::take(&mut p.widgets))
        .collect();
    let fillable = paint.fields == FieldOutput::Fillable;
    let (fields, field_notes) = if fillable {
        let lists: Vec<&[PaintedWidget]> = widgets.iter().map(Vec::as_slice).collect();
        plan_fields(template, pages, &lists, bound)
    } else {
        (Vec::new(), Vec::new())
    };
    let mut out = XfaMaterializeOutcome {
        pages_written: pages.len(),
        pages_replaced: host.page_count(),
        signatures_removed: if remove { signed } else { 0 },
        fields_written: fields.len(),
        field_notes,
        ..XfaMaterializeOutcome::default()
    };
    let mut objects = Vec::new();
    let (catalog_id, root_id) = catalog_and_root(host)?;
    let (ids, annots) = widget_ids(host, &fields, painted.len())?;
    let written = write_pages(
        host,
        pages,
        painted,
        annots,
        root_id,
        &mut out,
        &mut objects,
    )?;
    let form = if fillable {
        Some(write_fields(
            host,
            &fields,
            &widgets,
            &written,
            &ids,
            &mut objects,
        )?)
    } else {
        None
    };
    let kids: Vec<Object> = written.iter().map(|p| Object::Reference(p.id)).collect();
    let mut root = dict_of(host, root_id);
    root.insert(
        Name::from(b"Count"),
        Object::Integer(i64::try_from(kids.len()).unwrap_or(i64::MAX)),
    );
    root.insert(Name::from(b"Kids"), Object::Array(kids));
    push_write(host, root_id, Object::Dict(root), &mut objects);
    strip_xfa(host, catalog_id, remove, form, &mut out, &mut objects);
    pdfcer_session::apply::commit(
        host,
        Command {
            kind: CommandKind::MaterializeXfa {
                pages: out.pages_written,
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(out)
}

/// Write every painted page, sharing supplied fonts across them.
fn write_pages<H: XfaHost>(
    host: &mut H,
    pages: &[LayoutPage],
    painted: Vec<PaintedPage>,
    annots: Vec<Vec<Object>>,
    root_id: ObjId,
    out: &mut XfaMaterializeOutcome,
    objects: &mut Vec<ObjectWrite>,
) -> Result<Vec<WrittenPage>, H::Error> {
    let mut written = Vec::with_capacity(painted.len());
    let mut shared = HashMap::new();
    for (i, ((page, mut p), annots)) in pages.iter().zip(painted).zip(annots).enumerate() {
        out.notes.extend(p.notes.iter().map(|n| (i, n.clone())));
        out.images += p.images.len();
        share_fonts(host, &mut p, &mut shared, out, objects)?;
        written.push(write_xfa_page(
            host,
            page,
            p,
            root_id,
            annots,
            objects,
        )?);
    }
    Ok(written)
}

/// Refuse an encrypted, certified, signed or non-dynamic file; whether
/// signatures are removed, and how many signed the form.
fn may_materialize<H: XfaHost>(
    host: &H,
    signatures: XfaSignatures,
) -> Result<(bool, usize), H::Error> {
    let remove = signatures == XfaSignatures::Remove;
    let census = host.gate_materialize(remove)?;
    if !form_kind(&host.core().view()).is_dynamic() {
        return Err(XfaFault::NotDynamic.into());
    }
    // A usage-rights signature signs the XFA form being removed; it is
    // dropped and disclosed, not refused.
    let signed = census.saturating_sub(usize::from(has_usage_rights(host)));
    if signed > 0 && !remove {
        return Err(XfaFault::Signed { signatures: signed }.into());
    }
    Ok((remove, signed))
}

fn paint_xfa_pages<H: XfaHost>(
    host: &H,
    template: &Template,
    pages: &[LayoutPage],
    paint: &PaintOptions,
    fonts: &XfaFonts,
) -> Vec<PaintedPage> {
    let images = XfaImages::from_view(&host.core().view());
    let opts = paint.with_image_streams(ImageStreams::XObject);
    pages
        .iter()
        .map(|p| paint_page_with(template, p, &opts, &images, fonts))
        .collect()
}

/// Point `painted`'s supplied faces at one indirect font dictionary per
/// `/BaseFont`, writing it, and its program when embedded, on first use.
fn share_fonts<H: XfaHost>(
    host: &mut H,
    painted: &mut PaintedPage,
    shared: &mut HashMap<String, ObjId>,
    out: &mut XfaMaterializeOutcome,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(), H::Error> {
    if !painted.fonts.iter().any(|f| f.supplied) {
        return Ok(());
    }
    let Some(Object::Dict(mut fonts)) = painted.resources.remove(b"Font") else {
        return Ok(());
    };
    for f in painted.fonts.iter().filter(|f| f.supplied) {
        let key = Name::from(f.name.as_bytes());
        let id = if let Some(id) = shared.get(&f.base_font) {
            *id
        } else {
            let Some(Object::Dict(mut dict)) = fonts.get(&key.0).cloned() else {
                continue;
            };
            if let Some(program) = &f.program {
                let file = font_file(host, program.kind, &program.bytes, objects)?;
                if let Some(Object::Dict(mut desc)) = dict.remove(b"FontDescriptor") {
                    let slot = match program.kind {
                        FontProgramKind::TrueType => &b"FontFile2"[..],
                        _ => &b"FontFile3"[..],
                    };
                    desc.insert(Name::from(slot), Object::Reference(file));
                    dict.insert(Name::from(b"FontDescriptor"), Object::Dict(desc));
                }
            }
            let id = ObjId::new(alloc_number(host)?, 0);
            objects.push(ObjectWrite {
                id,
                before: None,
                after: Some(Object::Dict(dict)),
            });
            shared.insert(f.base_font.clone(), id);
            out.fonts.push(f.clone());
            id
        };
        fonts.insert(key, Object::Reference(id));
    }
    painted
        .resources
        .insert(Name::from(b"Font"), Object::Dict(fonts));
    Ok(())
}

/// A font program stream: `/Length1` for TrueType (§9.9 Table 125),
/// `/Subtype /OpenType` for CFF outlines; Flate-compressed.
fn font_file<H: XfaHost>(
    host: &mut H,
    kind: FontProgramKind,
    bytes: &[u8],
    objects: &mut Vec<ObjectWrite>,
) -> Result<ObjId, H::Error> {
    let mut dict = Dict::new();
    match kind {
        FontProgramKind::TrueType => {
            let len = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
            dict.insert(Name::from(b"Length1"), Object::Integer(len));
        }
        _ => {
            dict.insert(
                Name::from(b"Subtype"),
                Object::Name(Name::from(b"OpenType")),
            );
        }
    }
    match pdfcer_import::image_import::flate_encode(bytes) {
        Ok(z) => {
            dict.insert(
                Name::from(b"Filter"),
                Object::Name(Name::from(b"FlateDecode")),
            );
            new_stream(host, dict, &z, objects)
        }
        Err(_) => new_stream(host, dict, bytes, objects),
    }
}

fn catalog_and_root<H: XfaHost>(host: &H) -> Result<(ObjId, ObjId), H::Error> {
    let graph = host.core().view();
    let missing = |id, key| H::Error::from(XfaFault::NotADictionary { id, key });
    let catalog_id = graph
        .catalog_id()
        .ok_or_else(|| missing(ObjId::new(0, 0), "Root"))?;
    let root = graph
        .catalog_dict()
        .and_then(|c| c.get(b"Pages").cloned())
        .ok_or_else(|| missing(catalog_id, "Pages"))?;
    match root {
        Object::Reference(id) if graph.resolved(id).as_dict().is_some() => Ok((catalog_id, id)),
        _ => Err(missing(catalog_id, "Pages")),
    }
}

/// Write one page: its image XObjects, content stream and dictionary.
fn write_xfa_page<H: XfaHost>(
    host: &mut H,
    page: &LayoutPage,
    painted: PaintedPage,
    parent: ObjId,
    annots: Vec<Object>,
    objects: &mut Vec<ObjectWrite>,
) -> Result<WrittenPage, H::Error> {
    let PaintedPage {
        content,
        mut resources,
        images,
        ..
    } = painted;
    if !images.is_empty() {
        let mut xobjects = Dict::new();
        for img in images {
            let id = new_stream(host, img.dict, &img.data, objects)?;
            xobjects.insert(Name::from(img.name.as_bytes()), Object::Reference(id));
        }
        resources.insert(Name::from(b"XObject"), Object::Dict(xobjects));
    }
    let mut dict = Dict::new();
    let (contents, filter) = match pdfcer_import::image_import::flate_encode(&content) {
        Ok(z) => (z, true),
        Err(_) => (content, false),
    };
    if filter {
        dict.insert(
            Name::from(b"Filter"),
            Object::Name(Name::from(b"FlateDecode")),
        );
    }
    let contents = new_stream(host, dict, &contents, objects)?;
    let bbox = Object::Array(
        [0.0, 0.0, page.width, page.height]
            .into_iter()
            .map(Object::Real)
            .collect(),
    );
    let mut d = Dict::new();
    d.insert(Name::from(b"Type"), Object::Name(Name::from(b"Page")));
    d.insert(Name::from(b"Parent"), Object::Reference(parent));
    d.insert(Name::from(b"MediaBox"), bbox.clone());
    d.insert(Name::from(b"CropBox"), bbox);
    d.insert(Name::from(b"Rotate"), Object::Integer(0));
    let fonts = match resources.get(b"Font") {
        Some(Object::Dict(f)) => f.clone(),
        _ => Dict::new(),
    };
    let resources = if annots.is_empty() {
        Object::Dict(resources)
    } else {
        // Shared with every widget appearance on the page.
        let id = ObjId::new(alloc_number(host)?, 0);
        objects.push(ObjectWrite {
            id,
            before: None,
            after: Some(Object::Dict(resources)),
        });
        d.insert(Name::from(b"Tabs"), Object::Name(Name::from(b"S")));
        d.insert(Name::from(b"Annots"), Object::Array(annots));
        Object::Reference(id)
    };
    d.insert(Name::from(b"Resources"), resources.clone());
    d.insert(Name::from(b"Contents"), Object::Reference(contents));
    let id = ObjId::new(alloc_number(host)?, 0);
    objects.push(ObjectWrite {
        id,
        before: None,
        after: Some(Object::Dict(d)),
    });
    Ok(WrittenPage {
        id,
        resources,
        fonts,
    })
}

/// Drop `/NeedsRendering`, `/Perms /UR3` (all of `/Perms` when
/// `remove_signatures`) and the AcroForm's XFA layer and fields; `form`
/// is the fillable fields' `/Fields` and `/DR` fonts.
fn strip_xfa<H: XfaHost>(
    host: &H,
    catalog_id: ObjId,
    remove_signatures: bool,
    form: Option<(Vec<Object>, Dict)>,
    out: &mut XfaMaterializeOutcome,
    objects: &mut Vec<ObjectWrite>,
) {
    let mut catalog = dict_of(host, catalog_id);
    catalog.remove(b"NeedsRendering");
    if remove_signatures {
        out.usage_rights_removed = has_usage_rights(host);
        catalog.remove(b"Perms");
    }
    if let Some(perms) = host.core().deref_dict(catalog.get(b"Perms"))
        && perms.contains_key(b"UR3")
    {
        let mut perms = perms;
        perms.remove(b"UR3");
        out.usage_rights_removed = true;
        if perms.is_empty() {
            catalog.remove(b"Perms");
        } else {
            catalog.insert(Name::from(b"Perms"), Object::Dict(perms));
        }
    }
    let acro_ref = match catalog.get(b"AcroForm") {
        Some(Object::Reference(id)) => Some(*id),
        _ => None,
    };
    if let Some(mut acro) = host.core().deref_dict(catalog.get(b"AcroForm")) {
        out.fields_dropped = deref_array(host, acro.get(b"Fields")).map_or(0, |f| f.len());
        acro.remove(b"XFA");
        acro.remove(b"NeedsRendering");
        if remove_signatures {
            acro.remove(b"SigFlags");
        }
        let (fields, dr_fonts) = form.unwrap_or_default();
        if !dr_fonts.is_empty() {
            let mut dr = host.core().deref_dict(acro.get(b"DR")).unwrap_or_default();
            dr.insert(Name::from(b"Font"), Object::Dict(dr_fonts));
            acro.insert(Name::from(b"DR"), Object::Dict(dr));
        }
        acro.insert(Name::from(b"Fields"), Object::Array(fields));
        match acro_ref {
            Some(id) => push_write(host, id, Object::Dict(acro), objects),
            None => {
                catalog.insert(Name::from(b"AcroForm"), Object::Dict(acro));
            }
        }
    }
    push_write(host, catalog_id, Object::Dict(catalog), objects);
}

fn has_usage_rights<H: XfaHost>(host: &H) -> bool {
    let graph = host.core().view();
    graph
        .catalog_dict()
        .and_then(|c| c.get(b"Perms"))
        .map(|o| graph.resolve(o))
        .and_then(Object::as_dict)
        .is_some_and(|p| p.contains_key(b"UR3"))
}

fn dict_of<H: XfaHost>(host: &H, id: ObjId) -> Dict {
    host.core()
        .view()
        .resolved(id)
        .as_dict()
        .cloned()
        .unwrap_or_default()
}

fn deref_array<H: XfaHost>(host: &H, o: Option<&Object>) -> Option<Vec<Object>> {
    let graph = host.core().view();
    o.map(|o| graph.resolve(o))
        .and_then(Object::as_array)
        .map(<[Object]>::to_vec)
}

fn push_write<H: XfaHost>(host: &H, id: ObjId, after: Object, objects: &mut Vec<ObjectWrite>) {
    objects.push(ObjectWrite {
        id,
        before: host.core().state.get(&id).cloned(),
        after: Some(after),
    });
}
