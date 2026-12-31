//! A widget's `/CA` drawn into its appearance streams (request G360): what
//! the edit writes, what it leaves, and what it reports, read the way a
//! shell outside the workspace reads it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_core::edit::{EditSession, OpacityAppearance, OpacityNotDrawn};
use pdfcer_forms::forms;
use pdfcer_forms::verbs::author_spec::{NewCheckBox, NewTextField};
use pdfcer_forms::verbs::widget_edit_types::{WidgetEdit, WidgetEditOutcome};
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::page_tree::Rect;
use pdfcer_model::writer::SaveOptions;

const BOX: Rect = Rect {
    llx: 20.0,
    lly: 20.0,
    urx: 80.0,
    ury: 80.0,
};

/// A one-page file with `extra` objects numbered from 4 and `annots` as the
/// page's `/Annots`, and an `/AcroForm` naming `fields`.
fn pdf(annots: &str, fields: &str, extra: &[&str]) -> Vec<u8> {
    let mut bodies = vec![
        format!("<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [{fields}] >> >>"),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources << >> \
             /Annots [{annots}] >>"
        ),
    ];
    bodies.extend(extra.iter().map(|b| (*b).to_owned()));
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    let size = bodies.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
            .as_bytes(),
    );
    buf
}

fn stream(content: &str) -> String {
    format!(
        "<< /Type /XObject /Subtype /Form /BBox [0 0 60 60] /Length {} >>\nstream\n{content}\nendstream",
        content.len()
    )
}

fn blank() -> EditSession {
    EditSession::new(Document::from_bytes(pdf("", "", &[])).unwrap())
}

/// `s` saved and reopened, so every object is in the base revision.
fn rebased(s: &EditSession) -> EditSession {
    let bytes = s.to_full_bytes(&SaveOptions::identity()).unwrap().0;
    EditSession::new(Document::from_bytes(bytes).unwrap())
}

fn widget_id(s: &EditSession) -> ObjId {
    forms::parse_acroform(&s.graph()).unwrap().fields[0].widgets[0].id
}

/// Every stream id the widget's `/AP` names, `/N`, `/R`, `/D` and states.
fn ap_streams(s: &EditSession) -> Vec<ObjId> {
    let g = s.graph();
    let widget = g.resolved(widget_id(s)).as_dict().cloned().unwrap();
    let Some(Object::Dict(ap)) = widget.get(b"AP").map(|o| g.resolve(o).clone()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for key in [&b"N"[..], b"R", b"D"] {
        match ap.get(key) {
            Some(Object::Reference(id)) if matches!(g.resolved(*id), Object::Stream(_)) => {
                out.push(*id);
            }
            Some(entry) => {
                if let Object::Dict(states) = g.resolve(entry) {
                    out.extend(states.0.iter().filter_map(|(_, v)| v.as_reference()));
                }
            }
            None => {}
        }
    }
    out
}

/// The stream `id`'s dictionary and decoded bytes.
fn stream_of(s: &EditSession, id: ObjId) -> (pdfcer_model::object::Dict, Vec<u8>) {
    let view = s.view();
    let Object::Stream(st) = view.resolved(id) else {
        panic!("{id:?} is not a stream");
    };
    let data =
        pdfcer_model::filters::decode_stream(&st.dict, view.stream_raw(st).unwrap()).unwrap();
    (st.dict.clone(), data)
}

fn fade(s: &mut EditSession, alpha: f64) -> WidgetEditOutcome {
    s.forms_mut()
        .edit_widget("F", 0, &WidgetEdit::new().with_opacity(alpha))
        .unwrap()
}

fn check_box() -> EditSession {
    let mut s = blank();
    s.forms_mut()
        .add_check_box(&NewCheckBox::new(0, "F", BOX).declining_tooltip())
        .unwrap();
    s
}

/// What a shell outside the workspace does with the outcome: start from the
/// default, read the field, and match with a wildcard, because both enums
/// are `#[non_exhaustive]`.
fn label(outcome: &WidgetEditOutcome) -> &'static str {
    match outcome.opacity_appearance {
        None => "untouched",
        Some(OpacityAppearance::Drawn) => "drawn",
        Some(OpacityAppearance::NoAppearance) => "none",
        Some(OpacityAppearance::NotDrawn(OpacityNotDrawn::ForeignAppearance)) => "foreign",
        Some(OpacityAppearance::NotDrawn(OpacityNotDrawn::SharedAppearance)) => "shared",
        Some(OpacityAppearance::NotDrawn(_)) => "not-drawn",
        Some(_) => "other",
    }
}

#[test]
fn a_shell_reads_the_outcome() {
    assert_eq!(label(&WidgetEditOutcome::default()), "untouched");
    let mut s = check_box();
    let out = fade(&mut s, 0.5);
    assert_eq!(label(&out), "drawn");
    assert_eq!(out.opacity_disclosure, None);
    let other = s
        .forms_mut()
        .edit_widget("F", 0, &WidgetEdit::new().with_caption("x"))
        .unwrap();
    assert_eq!(label(&other), "untouched");
}

/// Every state of every `/AP` entry becomes a wrapper; the same opacity
/// again writes no stream and nests nothing.
#[test]
fn every_state_is_wrapped_once() {
    let mut s = rebased(&check_box());
    let slots = ap_streams(&s);
    assert_eq!(slots.len(), 2, "pdfcer draws an off and an on state");
    fade(&mut s, 0.5);
    let wrapped: Vec<_> = slots.iter().map(|id| stream_of(&s, *id)).collect();
    for (dict, data) in &wrapped {
        assert_eq!(data, b"/pdfceGs1 gs /pdfceGr1 Do");
        let Some(Object::Dict(res)) = dict.get(b"Resources") else {
            panic!("no resources");
        };
        let Some(Object::Dict(gs)) = res.get(b"ExtGState") else {
            panic!("no ExtGState");
        };
        assert_eq!(gs.0.len(), 1);
    }
    let depth = s.revision().dirty_set().len();
    fade(&mut s, 0.5);
    assert_eq!(s.revision().dirty_set().len(), depth, "nothing new written");
    for (id, before) in slots.iter().zip(&wrapped) {
        assert_eq!(&stream_of(&s, *id), before, "twice is once");
    }
}

/// Opacity 1 puts every stream back as it was before the first fade, and
/// the group forms the session created are gone.
#[test]
fn opacity_one_is_the_original_streams() {
    for text in [false, true] {
        let s = if text {
            let mut s = blank();
            s.forms_mut()
                .add_text_field(
                    &NewTextField::new(0, "F", BOX)
                        .with_value("MW")
                        .declining_tooltip(),
                )
                .unwrap();
            s
        } else {
            check_box()
        };
        let mut s = rebased(&s);
        let slots = ap_streams(&s);
        let before: Vec<_> = slots.iter().map(|id| stream_of(&s, *id)).collect();
        fade(&mut s, 0.5);
        fade(&mut s, 1.0);
        let after: Vec<_> = slots.iter().map(|id| stream_of(&s, *id)).collect();
        assert_eq!(after, before, "text={text}");
        let dirty = s.revision().dirty_set();
        let base =
            Document::from_bytes(s.to_full_bytes(&SaveOptions::identity()).unwrap().0).unwrap();
        for id in dirty.iter() {
            assert!(base.get(id).is_some(), "text={text}: no orphan {id:?} left");
        }
    }
}

/// The incremental save writes the widget, its appearance streams and one
/// new group form per stream, and nothing else.
#[test]
fn the_incremental_save_writes_only_what_the_fade_touched() {
    let mut s = rebased(&check_box());
    let widget = widget_id(&s);
    let slots = ap_streams(&s);
    fade(&mut s, 0.5);
    let dirty = s.revision().dirty_set();
    let ids: Vec<ObjId> = dirty.iter().collect();
    assert!(ids.contains(&widget));
    for id in &slots {
        assert!(ids.contains(id), "{id:?} redrawn");
    }
    let base_max = slots.iter().chain([&widget]).map(|i| i.num).max().unwrap();
    let new: Vec<_> = ids
        .iter()
        .filter(|id| **id != widget && !slots.contains(id))
        .collect();
    assert_eq!(new.len(), slots.len(), "one group form each: {ids:?}");
    for id in new {
        assert!(id.num > base_max, "{id:?} is a new object");
    }
}

/// Undo restores `/CA` and every stream; redo restores the wrappers.
#[test]
fn undo_and_redo_restore_ca_and_streams() {
    let mut s = rebased(&check_box());
    let slots = ap_streams(&s);
    let read = |s: &EditSession| -> (Option<f64>, Vec<_>) {
        let g = s.graph();
        let ca = g
            .resolved(widget_id(s))
            .as_dict()
            .and_then(|d| d.get(b"CA"))
            .and_then(Object::as_number);
        (ca, slots.iter().map(|id| stream_of(s, *id)).collect())
    };
    let opaque = read(&s);
    fade(&mut s, 0.5);
    let half = read(&s);
    assert_eq!(half.0, Some(0.5));
    s.history_mut().undo();
    assert_eq!(read(&s), opaque);
    s.history_mut().redo();
    assert_eq!(read(&s), half);
}

/// Artwork another producer drew on a check box and a push button is kept
/// as it is, and the outcome and disclosure say so; a text field's look,
/// which pdfcer redraws on every fill, is wrapped whoever drew it.
#[test]
fn a_foreign_button_is_kept_and_reported() {
    let check = pdf(
        "4 0 R",
        "4 0 R",
        &[
            "<< /Type /Annot /Subtype /Widget /FT /Btn /T (F) /Rect [20 20 80 80] /P 3 0 R \
             /V /Off /AS /Off /AP << /N << /On 5 0 R /Off 6 0 R >> >> >>",
            &stream("0 0 1 rg 0 0 60 60 re f"),
            &stream("1 0 0 rg 0 0 60 60 re f"),
        ],
    );
    let push = pdf(
        "4 0 R",
        "4 0 R",
        &[
            "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 65536 /T (F) /Rect [20 20 80 80] \
             /P 3 0 R /AP << /N 5 0 R >> >>",
            &stream("0 0 1 rg 0 0 60 60 re f"),
        ],
    );
    for (name, bytes) in [("check", check), ("push", push)] {
        let mut s = EditSession::new(Document::from_bytes(bytes).unwrap());
        let slots = ap_streams(&s);
        let before: Vec<_> = slots.iter().map(|id| stream_of(&s, *id)).collect();
        let out = fade(&mut s, 0.5);
        assert_eq!(label(&out), "foreign", "{name}");
        assert!(
            out.opacity_disclosure
                .as_deref()
                .is_some_and(|d| d.contains("did not draw")),
            "{name}: {:?}",
            out.opacity_disclosure
        );
        let after: Vec<_> = slots.iter().map(|id| stream_of(&s, *id)).collect();
        assert_eq!(after, before, "{name}: kept");
        let ids: Vec<ObjId> = s.revision().dirty_set().iter().collect();
        assert_eq!(ids, vec![widget_id(&s)], "{name}: only /CA written");
    }
    let text = pdf(
        "4 0 R",
        "4 0 R",
        &[
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (F) /Rect [20 20 80 80] /P 3 0 R \
             /AP << /N 5 0 R >> >>",
            &stream("0 0 1 rg 0 0 60 60 re f"),
        ],
    );
    let mut s = EditSession::new(Document::from_bytes(text).unwrap());
    assert_eq!(label(&fade(&mut s, 0.5)), "drawn");
}

/// An appearance stream another annotation names, through an `/AP` held as
/// its own object, cannot be repointed without fading the other one too.
#[test]
fn a_shared_appearance_object_is_reported() {
    let bytes = pdf(
        "4 0 R 5 0 R",
        "4 0 R",
        &[
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (F) /Rect [20 20 80 80] /P 3 0 R \
             /AP 6 0 R >>",
            "<< /Type /Annot /Subtype /Square /Rect [20 20 80 80] /P 3 0 R /AP 6 0 R >>",
            "<< /N 7 0 R >>",
            &stream("0 0 1 rg 0 0 60 60 re f"),
        ],
    );
    let mut s = EditSession::new(Document::from_bytes(bytes).unwrap());
    let before = stream_of(&s, ObjId::new(7, 0));
    let out = fade(&mut s, 0.5);
    assert_eq!(label(&out), "shared");
    assert_eq!(stream_of(&s, ObjId::new(7, 0)), before);
}

/// A copied field carries `/CA` and the drawn fade to the paste.
#[test]
fn a_pasted_field_keeps_its_fade() {
    use pdfcer_forms::formclip::{FieldPastePolicy, PasteTooltip};
    let mut s = check_box();
    fade(&mut s, 0.5);
    let clip = s.forms().copy_field("F").unwrap();
    let mut d = blank();
    let policy = FieldPastePolicy::NewField {
        name: "G".to_owned(),
        tooltip: PasteTooltip::Declined,
        copy_value: false,
        copy_actions: false,
    };
    let out = d.forms_mut().paste_field(&clip, 0, BOX, &policy).unwrap();
    let d = rebased(&d);
    let g = d.graph();
    let fields = forms::parse_acroform(&g).unwrap().fields;
    let pasted = fields
        .iter()
        .find(|f| f.fully_qualified_name == "G")
        .expect("pasted");
    let widget = g.resolved(pasted.widgets[0].id).as_dict().cloned().unwrap();
    assert_eq!(widget.get(b"CA").and_then(Object::as_number), Some(0.5));
    let Some(Object::Dict(ap)) = widget.get(b"AP").map(|o| g.resolve(o).clone()) else {
        panic!("no /AP");
    };
    let Some(Object::Dict(states)) = ap.get(b"N").map(|o| g.resolve(o).clone()) else {
        panic!("no /N states");
    };
    for (_, v) in states.0.iter() {
        let (_, data) = stream_of(&d, v.as_reference().unwrap());
        assert_eq!(data, b"/pdfceGs1 gs /pdfceGr1 Do", "{out:?}");
    }
}

/// A copied page carries the faded widget into another document.
#[test]
fn a_pasted_page_keeps_the_fade() {
    let mut s = check_box();
    fade(&mut s, 0.5);
    let page = s.page_ops().copy_pages(&[0]).unwrap();
    let mut d = blank();
    d.page_ops_mut()
        .paste_pages(&page, pdfcer_pageops::InsertPosition::Start)
        .unwrap();
    let d = rebased(&d);
    let slots = ap_streams(&d);
    assert_eq!(slots.len(), 2);
    for id in slots {
        assert_eq!(stream_of(&d, id).1, b"/pdfceGs1 gs /pdfceGr1 Do");
    }
    let g = d.graph();
    let ca = g
        .resolved(widget_id(&d))
        .as_dict()
        .and_then(|w| w.get(b"CA").and_then(Object::as_number));
    assert_eq!(ca, Some(0.5));
}
