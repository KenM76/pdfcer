//! A visibility edit and the layer's `/Usage /View /ViewState`: a view state
//! a View-event usage application applies overrides `/D` in a viewer
//! (ISO 32000-1 §8.11.4.4 Tables 102 and 103, §8.11.4.5), so by default the
//! edit sets it too, and the saved file opens as asked.

use std::collections::BTreeSet;

use pdfcer_layers::layer_edit::{LayerEdit, LayerViewStatePolicy};
use pdfcer_layers::verbs::layer_props;
use pdfcer_layers::{LayerEditError, LayerOutputState};
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::optional_content::{apply_view_usage, optional_content_default_off};
use pdfcer_model::writer::{EditedStreamCompression, SaveOptions, save_incremental};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::save::save_dirty_set;
use pdfcer_session::session::SessionCore;

struct Host(SessionCore);

impl SessionHost for Host {
    fn core(&self) -> &SessionCore {
        &self.0
    }
    fn core_mut(&mut self) -> &mut SessionCore {
        &mut self.0
    }
}

const A: ObjId = ObjId::new(4, 0);
const B: ObjId = ObjId::new(5, 0);

/// The usage application that applies `/ViewState` to both layers.
const VIEW_APP: &str = "<< /Event /View /OCGs [4 0 R 5 0 R] /Category [/View] >>";

/// A file: catalog (1) with `/OCProperties << /OCGs [4 0 R 5 0 R] /D {d} >>`,
/// pages (2), page (3), layers `A` (4) and `B` (5) whose dictionaries add
/// `a` and `b`, then `objs` from 6. A body starting `stream:` is a stream.
fn pdf(d: &str, a: &str, b: &str, objs: &[&str]) -> Vec<u8> {
    let mut bodies = vec![
        format!("<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [4 0 R 5 0 R] /D {d} >> >>"),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>".to_string(),
        format!("<< /Type /OCG /Name (A) {a} >>"),
        format!("<< /Type /OCG /Name (B) {b} >>"),
    ];
    bodies.extend(objs.iter().map(|b| match b.strip_prefix("stream:") {
        Some(dict) => format!("<< {dict} /Length 2 >>\nstream\nxx\nendstream"),
        None => (*b).to_string(),
    }));
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = out.len();
    let size = bodies.len() + 1;
    out.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
            .as_bytes(),
    );
    out
}

/// `/D` with `off` as its `/OFF` array and `apps` as `/AS`.
fn d(off: &str, apps: &str) -> String {
    format!("<< /OFF [{off}] /AS [{apps}] >>")
}

fn host(bytes: &[u8]) -> Host {
    Host(SessionCore::new(
        Document::from_bytes(bytes.to_vec()).unwrap(),
    ))
}

fn saved(host: &Host) -> Vec<u8> {
    let dirty = save_dirty_set(&host.0, EditedStreamCompression::default());
    save_incremental(&host.0.base, &dirty, &SaveOptions::identity())
        .unwrap()
        .0
}

/// The object numbers the incremental save appended.
fn written(host: &Host, input: &[u8]) -> BTreeSet<u32> {
    let out = saved(host);
    String::from_utf8_lossy(&out[input.len()..])
        .lines()
        .filter_map(|l| l.strip_suffix(" 0 obj")?.parse().ok())
        .collect()
}

/// Whether a viewer opening `bytes` at 100% shows `layer`.
fn shown(bytes: &[u8], layer: ObjId) -> bool {
    let doc = Document::from_bytes(bytes.to_vec()).unwrap();
    let mut off = optional_content_default_off(&doc);
    let _notes = apply_view_usage(&doc, &mut off, 1.0);
    !off.contains(&layer)
}

/// `layer`'s `/Usage /{category} /{key}` name, resolved.
fn usage_name<G: ObjectGraph + ?Sized>(
    g: &G,
    layer: ObjId,
    category: &[u8],
    key: &[u8],
) -> Option<String> {
    let group = g.resolved(layer).as_dict()?;
    let usage = g.resolve(group.get(b"Usage")?).as_dict()?;
    let sub = g.resolve(usage.get(category)?).as_dict()?;
    let name = g.resolve(sub.get(key)?).as_name()?;
    Some(String::from_utf8_lossy(name.as_bytes()).into_owned())
}

fn view_state_of(bytes: &[u8], layer: ObjId) -> Option<String> {
    let doc = Document::from_bytes(bytes.to_vec()).unwrap();
    usage_name(&doc, layer, b"View", b"ViewState")
}

fn show(visible: bool) -> LayerEdit {
    LayerEdit::new().visible_by_default(visible)
}

#[test]
fn an_applied_view_state_follows_the_requested_visibility() {
    for visible in [true, false] {
        let (off, state) = if visible {
            ("4 0 R", "OFF")
        } else {
            ("", "ON")
        };
        let usage = format!("/Usage << /View << /ViewState /{state} >> >>");
        let bytes = pdf(&d(off, VIEW_APP), &usage, "", &[]);
        assert_eq!(shown(&bytes, A), !visible, "fixture precondition");
        let mut h = host(&bytes);
        let outcome = layer_props::set_layer_properties(&mut h, A, &show(visible)).unwrap();
        assert!(outcome.changed && !outcome.view_differs);
        let out = saved(&h);
        assert_eq!(shown(&out, A), visible);
        let want = if visible { "ON" } else { "OFF" };
        assert_eq!(view_state_of(&out, A).as_deref(), Some(want));
    }
}

#[test]
fn a_view_state_no_application_applies_is_left_alone() {
    let apps = [
        "",
        "<< /Event /View /OCGs [5 0 R] /Category [/View] >>",
        "<< /Event /View /OCGs [4 0 R] /Category [/Zoom] >>",
        "<< /Event /Print /OCGs [4 0 R] /Category [/View] >>",
        "<< /Event /View /OCGs [4 0 R] >>",
    ];
    for app in apps {
        let usage = "/Usage << /View << /ViewState /OFF >> >>";
        let bytes = pdf(&d("4 0 R", app), usage, "", &[]);
        let mut h = host(&bytes);
        let outcome = layer_props::set_layer_properties(&mut h, A, &show(true)).unwrap();
        assert!(outcome.changed, "{app}");
        assert!(!written(&h, &bytes).contains(&4), "{app}");
        let out = saved(&h);
        assert_eq!(view_state_of(&out, A).as_deref(), Some("OFF"), "{app}");
        assert!(shown(&out, A), "{app}");
    }
}

#[test]
fn a_missing_or_unrecognised_view_state_is_not_created() {
    for usage in [
        "",
        "/Usage << /View << >> >>",
        "/Usage << /View << /ViewState /Maybe >> >>",
    ] {
        let bytes = pdf(&d("4 0 R", VIEW_APP), usage, "", &[]);
        let mut h = host(&bytes);
        let outcome = layer_props::set_layer_properties(&mut h, A, &show(true)).unwrap();
        assert!(outcome.changed && !outcome.view_differs, "{usage}");
        assert_eq!(written(&h, &bytes), BTreeSet::from([1]), "{usage}");
        assert!(shown(&saved(&h), A), "{usage}");
    }
}

#[test]
fn a_layer_already_shown_as_asked_writes_nothing() {
    let usage = "/Usage << /View << /ViewState /ON >> >>";
    let bytes = pdf(&d("", VIEW_APP), usage, "", &[]);
    let mut h = host(&bytes);
    let outcome = layer_props::set_layer_properties(&mut h, A, &show(true)).unwrap();
    assert!(!outcome.changed && !outcome.view_differs);
    assert!(h.0.undo.is_empty());
    assert_eq!(saved(&h), bytes);
}

#[test]
fn only_the_view_state_is_written_when_d_already_agrees() {
    let usage = "/Usage << /View << /ViewState /OFF >> >>";
    let bytes = pdf(&d("", VIEW_APP), usage, "", &[]);
    assert!(!shown(&bytes, A), "fixture precondition");
    let mut h = host(&bytes);
    let outcome = layer_props::set_layer_properties(&mut h, A, &show(true)).unwrap();
    assert!(outcome.changed);
    assert_eq!(written(&h, &bytes), BTreeSet::from([4]));
    assert!(shown(&saved(&h), A));
}

#[test]
fn a_shared_usage_or_view_is_copied_before_the_edit() {
    let cases = [
        ("/Usage 6 0 R", "<< /View << /ViewState /OFF >> >>"),
        ("/Usage << /View 6 0 R >>", "<< /ViewState /OFF >>"),
    ];
    for (usage, shared) in cases {
        let bytes = pdf(&d("", VIEW_APP), usage, usage, &[shared]);
        assert!(
            !shown(&bytes, A) && !shown(&bytes, B),
            "fixture precondition"
        );
        let mut h = host(&bytes);
        layer_props::set_layer_properties(&mut h, A, &show(true)).unwrap();
        assert!(!written(&h, &bytes).contains(&6), "{usage}");
        let out = saved(&h);
        assert!(shown(&out, A), "{usage}");
        assert!(!shown(&out, B), "{usage}");
        assert_eq!(view_state_of(&out, B).as_deref(), Some("OFF"), "{usage}");
    }
}

#[test]
fn a_stream_usage_or_view_is_refused_when_the_view_state_must_change() {
    let cases = [
        (
            "/Usage 6 0 R",
            "stream:/View << /ViewState /OFF >>",
            "/Usage",
        ),
        (
            "/Usage << /View 6 0 R >>",
            "stream:/ViewState /OFF",
            "/Usage /View",
        ),
    ];
    for (usage, body, entry) in cases {
        let bytes = pdf(&d("4 0 R", VIEW_APP), usage, "", &[body]);
        assert!(!shown(&bytes, A), "fixture precondition");
        let mut h = host(&bytes);
        match layer_props::set_layer_properties(&mut h, A, &show(true)) {
            Err(LayerEditError::LayerDataNotEditable { entry: e, .. }) => assert_eq!(e, entry),
            other => panic!("expected a refusal at {entry}, got {other:?}"),
        }
        assert!(h.0.undo.is_empty() && h.0.state.is_empty() && h.0.staging.is_empty());
        assert_eq!(saved(&h), bytes);
        let kept = LayerEdit::new()
            .visible_by_default(true)
            .view_state(LayerViewStatePolicy::Keep);
        let outcome = layer_props::set_layer_properties(&mut h, A, &kept).unwrap();
        assert!(outcome.changed && outcome.view_differs, "{entry}");
    }
}

#[test]
fn print_export_and_zoom_are_kept() {
    let usage = "/Usage << /View << /ViewState /OFF >> /Print << /PrintState /ON >> \
                 /Export << /ExportState /OFF >> /Zoom << /min 0.5 /max 4 >> >>";
    let bytes = pdf(&d("4 0 R", VIEW_APP), usage, "", &[]);
    let mut h = host(&bytes);
    layer_props::set_layer_properties(&mut h, A, &show(true)).unwrap();
    let out = saved(&h);
    let doc = Document::from_bytes(out.clone()).unwrap();
    assert_eq!(
        usage_name(&doc, A, b"View", b"ViewState").as_deref(),
        Some("ON")
    );
    assert_eq!(
        usage_name(&doc, A, b"Print", b"PrintState").as_deref(),
        Some("ON")
    );
    assert_eq!(
        usage_name(&doc, A, b"Export", b"ExportState").as_deref(),
        Some("OFF")
    );
    let group = doc.resolved(A).as_dict().unwrap();
    let usage = doc.resolve(group.get(b"Usage").unwrap()).as_dict().unwrap();
    let zoom = doc.resolve(usage.get(b"Zoom").unwrap()).as_dict().unwrap();
    assert!(zoom.get(b"min").is_some() && zoom.get(b"max").is_some());
}

#[test]
fn the_decision_reads_the_edits_own_usage_application_changes() {
    let apps = format!(
        "<< /Event /Print /OCGs [4 0 R] /Category [/Print] >> {}",
        "<< /Event /View /OCGs 4 0 R /Category [/View] >>"
    );
    let usage = "/Usage << /View << /ViewState /OFF >> /Print << /PrintState /ON >> >>";
    let bytes = pdf(&d("4 0 R", &apps), usage, "", &[]);
    let mut h = host(&bytes);
    let edit = show(true).print(LayerOutputState::WhenVisible);
    let outcome = layer_props::set_layer_properties(&mut h, A, &edit).unwrap();
    assert!(outcome.changed && !outcome.view_differs);
    let out = saved(&h);
    assert!(shown(&out, A));
    assert_eq!(view_state_of(&out, A).as_deref(), Some("ON"));
    let doc = Document::from_bytes(out).unwrap();
    assert_eq!(usage_name(&doc, A, b"Print", b"PrintState"), None);
}

#[test]
fn keep_writes_d_only_and_discloses_the_override() {
    let usage = "/Usage << /View << /ViewState /OFF >> >>";
    let bytes = pdf(&d("4 0 R", VIEW_APP), usage, "", &[]);
    let mut h = host(&bytes);
    let edit = show(true).view_state(LayerViewStatePolicy::Keep);
    let outcome = layer_props::set_layer_properties(&mut h, A, &edit).unwrap();
    assert!(outcome.changed && outcome.view_differs);
    assert_eq!(written(&h, &bytes), BTreeSet::from([1]));
    let out = saved(&h);
    assert!(!shown(&out, A));
    assert_eq!(view_state_of(&out, A).as_deref(), Some("OFF"));
}

#[test]
fn an_applied_zoom_range_is_disclosed() {
    let app = "<< /Event /View /OCGs [4 0 R] /Category [/Zoom] >>";
    let bytes = pdf(&d("4 0 R", app), "/Usage << /Zoom << /min 2 >> >>", "", &[]);
    let mut h = host(&bytes);
    let outcome = layer_props::set_layer_properties(&mut h, A, &show(true)).unwrap();
    assert!(outcome.changed && outcome.view_differs);
    let no_visibility = LayerEdit::new().locked(true);
    let outcome = layer_props::set_layer_properties(&mut h, A, &no_visibility).unwrap();
    assert!(!outcome.view_differs);
}

#[test]
fn undo_and_redo_restore_the_view_state() {
    let usage = "/Usage << /View << /ViewState /OFF >> >>";
    let bytes = pdf(&d("4 0 R", VIEW_APP), usage, "", &[]);
    let mut h = host(&bytes);
    let before = h.0.value(A).cloned();
    layer_props::set_layer_properties(&mut h, A, &show(true)).unwrap();
    assert_eq!(
        usage_name(&h.0, A, b"View", b"ViewState").as_deref(),
        Some("ON")
    );
    apply::undo(&mut h).unwrap();
    assert_eq!(h.0.value(A).cloned(), before);
    assert_eq!(saved(&h), bytes);
    apply::redo(&mut h).unwrap();
    assert_eq!(
        usage_name(&h.0, A, b"View", b"ViewState").as_deref(),
        Some("ON")
    );
    assert!(shown(&saved(&h), A));
    assert!(matches!(h.0.value(A), Some(Object::Dict(_))));
}
