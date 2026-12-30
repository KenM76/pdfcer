//! Readers over a markup annotation's appearance stream, shared by the
//! resize, restyle and re-bake verbs: whether the stream on disk is the one
//! pdfcer would draw, where a regenerated one may be written, and the
//! parameters a stamp or free-text box was drawn with.

use pdfcer_annot::annot::{StampLabelParameters, stamp_label_parameters_in};
use pdfcer_annot::verbs::{AnnotEditError, ap_opacity, existing_appearance_id};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::page_tree;
use pdfcer_model::view::StreamSource;
use pdfcer_session::session::SessionCore;

use crate::annot_author;

/// Where `EditSession::set_markup_style` may put a regenerated
/// appearance stream. See `EditSession::appearance_slot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearanceSlot {
    /// Rewrite this existing stream object in place — nothing is created.
    Reuse(ObjId),
    /// A new object number is needed: either there was no `/AP`, or the
    /// existing one is shared and must be copied rather than rewritten.
    Allocate,
}

/// Measure a `/FreeText`'s `multiline`, which is **not in the file**.
///
/// # Why this is a measurement and not a field
///
/// §12.5.6.6 gives `/FreeText` no multiline key — `/Ff` is a form-field
/// entry and a `/FreeText` is not a field — so
/// [`annot_author::text_spec_from_dict`] cannot report it and always
/// says `false`. Baking that value back is how a wrapped text box
/// silently un-wraps.
///
/// So it is recovered the only way it can be: bake `spec`'s own text
/// **both ways** and compare each against the appearance already on
/// disk. A match names the layout that produced it.
///
/// # ONE helper, called by BOTH re-bakers, and that is the fix
///
/// `set_markup_note` measured this correctly from the day it shipped;
/// `set_text_annot_style` shipped hours later and did not, and the
/// consequence was that changing a text box's COLOUR could un-wrap it.
/// The defect was never one forgetful call site — it was two re-bakers
/// of the same subtype disagreeing about a value neither could read.
/// A third re-baker that calls this cannot repeat it; one that does not
/// call it will fail the same way, which is why the returned `None`
/// case is documented as "leave the appearance alone" rather than
/// "assume false".
///
/// Returns `None` when neither layout reproduces the bytes on disk —
/// the appearance is then **foreign** (a designer's, with a shadow or a
/// gradient) and a caller must leave it alone and report, exactly as
/// `rebake_free_text_appearance` does. `None` is NOT a licence
/// to guess `false`.
pub fn measure_free_text_multiline(
    core: &SessionCore,
    on_disk: &Dict,
    spec: &annot_author::TextAnnotSpec,
) -> Option<bool> {
    let annot_author::TextAnnotSpec::FreeText {
        rect,
        text,
        font,
        font_size,
        color,
        quadding,
        border,
        border_width,
        frame,
        ..
    } = spec
    else {
        return None;
    };
    [false, true].into_iter().find(|&m| {
        let probe = annot_author::TextAnnotSpec::FreeText {
            rect: *rect,
            text: text.clone(),
            font: *font,
            font_size: *font_size,
            color: *color,
            quadding: *quadding,
            multiline: m,
            border: *border,
            border_width: *border_width,
            frame: frame.clone(),
        };
        annot_author::build_text_annotation(&probe)
            .is_ok_and(|baked| appearance_matches(core, on_disk, &baked.ap_content))
    })
}

/// Whether `annot`'s current `/AP` `/N` stream holds exactly
/// `expected`.
///
/// The measurement behind `DroppedProperty::ForeignAppearance`. A
/// `false` from any of the four ways this can fail to establish
/// equality — no `/AP`, a `/N` that is not a stream, a span that
/// cannot be sliced, differing bytes — all mean the same thing to the
/// caller: pdfcer cannot show that regenerating is lossless, so it
/// says so.
///
/// ## Why raw bytes rather than a decode
///
/// Deliberately compares the stream's RAW payload, not a filtered
/// one. pdfcer authors appearance content unfiltered (WF2), so an
/// appearance it wrote compares equal directly; a `FlateDecode`d one
/// from another producer will not, and reporting that as foreign is
/// the right answer even if the decoded content happened to match —
/// pdfcer is about to replace it with an unfiltered stream, so the
/// file changes either way.
///
/// Uses the same base/staging split `EditSession::view` uses rather
/// than `EditSession::authored_source`, which memcpys the whole file
/// per call.
/// The label and font size a pdfcer-drawn `/Stamp` was authored with,
/// read back out of its own baked appearance (`Pass 287.0`).
///
/// Returns `None` when the annotation has no readable appearance, which
/// means "not a stamp pdfcer can re-author" and sends the caller to the
/// carry-or-refuse paths.
///
/// # Why BOTH values have to come from the appearance
///
/// A stamp stores **neither** in a way `text_spec_from_dict` can see:
///
/// * the **size** now goes to `/DA` (`Pass 287.0`), but every stamp
///   authored before this Pass has none;
/// * the **label** is stored nowhere at all. `/Contents` is a comment
///   *about* the stamp, not its words — `stamp()` never writes it, and
///   `pdfcer-gui` asked explicitly that a note not drive a stamp's face.
///   So `text_spec_from_dict` returns `label: None`, which rebuilds as the
///   stamp name's DEFAULT label.
///
/// That second gap is why a custom-labelled stamp was refused as
/// foreign: pdfcer rebuilt it as `DRAFT`, compared the bytes against
/// `APPROVED FOR CONSTRUCTION`, and concluded it had not drawn it. **The
/// authorship test was correct; the spec it tested against was lossy.**
///
/// The appearance is not only a picture — it is a record of the
/// parameters that drew it, and both values are in it in the open: the
/// size as a `Tf` operand, the label as the string a `Tj` shows. Reading
/// them back is the same move `measure_free_text_multiline` makes for a
/// `/FreeText`'s wrap setting.
pub fn recover_stamp_parameters(core: &SessionCore, annot: &Dict) -> Option<(String, f64)> {
    stamp_parameters_of(core, annot).map(|p| (p.label, p.size))
}

/// The full recovery, including **where the size came from**
/// (`Pass 292.0`).
///
/// Delegates to [`stamp_label_parameters_in`], which is the
/// ONE implementation: a read-only caller (`list-annotations`) reaches the
/// same parse through a plain document's bytes, and two copies of a parse
/// are two chances to disagree about what a stamp says.
pub fn stamp_parameters_of(core: &SessionCore, annot: &Dict) -> Option<StampLabelParameters> {
    stamp_label_parameters_in(
        core,
        StreamSource::Split {
            base: core.base.bytes(),
            staged: &core.staging,
        },
        annot,
    )
}

/// True when the annotation's normal appearance still draws exactly the
/// `expected` bytes, i.e. nothing has edited it since pdfcer baked it. A look
/// painted at the annotation's `/CA` is compared through its opacity group.
pub fn appearance_matches(core: &SessionCore, annot: &Dict, expected: &[u8]) -> bool {
    let Some(ap_id) = existing_appearance_id(annot) else {
        return false;
    };
    let Some(Object::Stream(stream)) = core.value(ap_id) else {
        return false;
    };
    let stream = ap_opacity::look_stream(core, stream);
    StreamSource::Split {
        base: core.base.bytes(),
        staged: &core.staging,
    }
    .slice(stream.data_span)
    .is_some_and(|bytes| bytes == expected)
}

/// Decide where a regenerated appearance stream may be written.
///
/// Three outcomes, and the middle one is the whole reason this is not
/// an inline `if`:
///
/// * **Reuse** — the annotation has an `/AP` `/N` naming a stream that
///   no OTHER annotation in the document references. Rewriting it in
///   place creates nothing and leaves `/Annots`, `/Size` and the
///   annotation's own `/AP` entry alone.
/// * **Allocate (copy-on-write)** — the stream IS referenced
///   elsewhere. §12.5.2 is explicit that the one-page rule "applies
///   only to the annotation dictionary itself, **not to subsidiary
///   objects, which may be shared among multiple annotations**", so a
///   shared appearance is legal input, not corruption. Rewriting it
///   would restyle an annotation the operator never selected.
/// * **Allocate (create)** — there is no `/AP` at all.
///
/// * **Allocate (copy)** — a page's `/Contents` or its own
///   `/Resources` `/XObject` names the same stream. A crafted or
///   careless file can alias page content as an appearance; rewriting
///   it would replace the page's own drawing (§5 round-trip invariant).
///
/// The sharing test walks every page's `/Annots` once. That is a
/// document-wide walk per restyle, which is affordable because a
/// shell calls this on commit rather than per frame, and because
/// getting it wrong is silent: the operator recolours one comment and
/// a different one changes on another page.
///
/// # Errors
///
/// [`AnnotEditError::AppearanceHasStates`] — `/AP` `/N` is a subdictionary
/// of appearance states rather than a single stream (§12.5.5).
/// [`AnnotEditError::PageTree`].
pub fn appearance_slot(
    core: &SessionCore,
    annot_id: ObjId,
    annot: &Dict,
) -> Result<AppearanceSlot, AnnotEditError> {
    let Some(ap_id) = existing_appearance_id(annot) else {
        // Either no /AP at all, or an /AP whose /N is inline. An
        // inline /N cannot be a stream (§7.3.8.1: streams are always
        // indirect), so there is nothing to reuse either way.
        return Ok(match annot.get(b"AP") {
            Some(Object::Dict(ap)) => match ap.get(b"N").map(|o| core.resolve(o)) {
                // A dictionary that is not a stream IS the
                // appearance-state case (Table 168).
                Some(Object::Dict(_)) => {
                    return Err(AnnotEditError::AppearanceHasStates { id: annot_id });
                }
                _ => AppearanceSlot::Allocate,
            },
            _ => AppearanceSlot::Allocate,
        });
    };
    match core.value(ap_id) {
        Some(Object::Dict(_)) => {
            return Err(AnnotEditError::AppearanceHasStates { id: annot_id });
        }
        Some(Object::Stream(_)) => {}
        // A dangling or non-stream /N has nothing to rewrite in place.
        _ => return Ok(AppearanceSlot::Allocate),
    }

    let slots = page_tree::page_slots(core)?;
    let graph = core;
    for slot in &slots {
        let Some(Object::Dict(page)) = core.value(slot.id) else {
            continue;
        };
        if page_references_stream(core, page, ap_id) {
            return Ok(AppearanceSlot::Allocate);
        }
        let Some(Object::Array(annots)) = page.get(b"Annots").map(|o| graph.resolve(o)) else {
            continue;
        };
        for entry in annots {
            let Some(other_id) = entry.as_reference() else {
                continue;
            };
            if other_id == annot_id {
                continue;
            }
            if Some(ap_id)
                == core
                    .value(other_id)
                    .and_then(Object::as_dict)
                    .and_then(existing_appearance_id)
            {
                return Ok(AppearanceSlot::Allocate);
            }
        }
    }
    Ok(AppearanceSlot::Reuse(ap_id))
}

/// Scale a flat `[x y x y …]` coordinate array about `anchor` by `(sx, sy)`.
///
/// The affine sibling of `translate_flat`, shared by `/L`, `/Vertices`,
/// `/QuadPoints`, `/CL` and each stroke of an `/InkList` for the same reason:
/// five keys with one shape want one implementation, or one of them ends up
/// scaled about a different anchor than the box it belongs to.
///
/// Odd-length and non-numeric elements are copied through unchanged — pdfcer
/// does not repair a producer's geometry as a side effect of resizing it.
pub fn scale_flat(items: &[Object], anchor: (f64, f64), sx: f64, sy: f64) -> Vec<Object> {
    items
        .iter()
        .enumerate()
        .map(|(i, o)| match o.as_number() {
            Some(v) => Object::Real(if i % 2 == 0 {
                anchor.0 + (v - anchor.0) * sx
            } else {
                anchor.1 + (v - anchor.1) * sy
            }),
            None => o.clone(),
        })
        .collect()
}

/// Put a recovered label and font size back into a `/Stamp` spec
/// (`Pass 287.0`).
///
/// A free function rather than two copies inline because the authorship test
/// and the re-bake must apply **exactly the same** parameters: a test that
/// compared against one spec while the rebuild used another would report
/// "pdfcer drew this" and then draw something else.
pub fn apply_stamp_parameters(spec: &mut annot_author::TextAnnotSpec, label: &str, size: f64) {
    if let annot_author::TextAnnotSpec::Stamp {
        label: spec_label,
        style,
        ..
    } = spec
    {
        *spec_label = Some(label.to_owned());
        *style = style.with_font_size(Some(size));
    }
}

/// Whether `page`'s `/Contents` (a reference or an array of them) or its own
/// `/Resources` `/XObject` dictionary names `id`. Inherited resources are not
/// consulted: an inherited XObject is still reached through a page's content,
/// which a stream reused as an appearance cannot be without appearing here.
pub fn page_references_stream<G: ObjectGraph + ?Sized>(graph: &G, page: &Dict, id: ObjId) -> bool {
    let names = |o: &Object| o.as_reference() == Some(id);
    match page.get(b"Contents") {
        Some(o) if names(o) => return true,
        Some(o) => {
            if let Object::Array(items) = graph.resolve(o)
                && items.iter().any(names)
            {
                return true;
            }
        }
        None => {}
    }
    let Some(Object::Dict(res)) = page.get(b"Resources").map(|o| graph.resolve(o)) else {
        return false;
    };
    let Some(Object::Dict(xobjects)) = res.get(b"XObject").map(|o| graph.resolve(o)) else {
        return false;
    };
    xobjects.iter().any(|(_, o)| names(o))
}
