//! An edit that would write over layer data it cannot keep — a stream where a
//! dictionary belongs, or a reference chain too long to follow — is refused
//! before anything is staged, and the saved file is byte-identical. Entries
//! that hold nothing (missing, null, a reference to a missing object) still
//! get a new value, and edits that do not write there still work.

use pdfcer_layers::layer_edit::{LayerContentPolicy, LayerEdit};
use pdfcer_layers::verbs::{layer_delete, layer_folder, layer_props};
use pdfcer_layers::{LayerEditError, LayerOutputState, read_layers};
use pdfcer_model::document::{Document, MAX_RESOLVE_DEPTH};
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::writer::{EditedStreamCompression, SaveOptions, save_incremental};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::save::save_dirty_set;
use pdfcer_session::session::SessionCore;

pub(super) struct Host(pub(super) SessionCore);

impl SessionHost for Host {
    fn core(&self) -> &SessionCore {
        &self.0
    }
    fn core_mut(&mut self) -> &mut SessionCore {
        &mut self.0
    }
}

pub(super) const LAYER: ObjId = ObjId::new(4, 0);

/// A file whose catalog (1) carries `/OCProperties {ocp}`, with a page tree
/// (2), a page (3), the layer `A` (4, `/Usage {usage}` when given) and
/// `objs` from 5. A body starting `stream:` is a stream with that dictionary.
fn pdf(ocp: &str, usage: Option<&str>, objs: &[String]) -> Vec<u8> {
    pdf_page("", ocp, usage, objs)
}

/// [`pdf`] with `extra` added to the page dictionary.
pub(super) fn pdf_page(extra: &str, ocp: &str, usage: Option<&str>, objs: &[String]) -> Vec<u8> {
    let layer = match usage {
        Some(u) => format!("<< /Type /OCG /Name (A) /Usage {u} >>"),
        None => "<< /Type /OCG /Name (A) >>".to_string(),
    };
    let mut bodies = vec![
        format!("<< /Type /Catalog /Pages 2 0 R /OCProperties {ocp} >>"),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] {extra} >>"),
        layer,
    ];
    bodies.extend(objs.iter().map(|b| match b.strip_prefix("stream:") {
        Some(dict) => format!("<< {dict} /Length 2 >>\nstream\nxx\nendstream"),
        None => b.clone(),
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

pub(super) fn host(bytes: &[u8]) -> Host {
    Host(SessionCore::new(
        Document::from_bytes(bytes.to_vec()).unwrap(),
    ))
}

/// What an incremental save of the session writes.
pub(super) fn saved(host: &Host) -> Vec<u8> {
    let dirty = save_dirty_set(&host.0, EditedStreamCompression::default());
    save_incremental(&host.0.base, &dirty, &SaveOptions::identity())
        .unwrap()
        .0
}

fn layer_a(host: &Host) -> pdfcer_layers::Layer {
    let layers = read_layers(&host.0).layers;
    layers.into_iter().find(|l| l.id == LAYER).unwrap()
}

/// `result` is the refusal naming `entry`, nothing is staged, and the save
/// is the input byte for byte.
fn assert_refused<T: std::fmt::Debug>(
    host: &Host,
    bytes: &[u8],
    result: Result<T, LayerEditError>,
    entry: &str,
) {
    match result {
        Err(LayerEditError::LayerDataNotEditable { entry: e, .. }) => assert_eq!(e, entry),
        other => panic!("expected a refusal at {entry}, got {other:?}"),
    }
    assert!(host.0.undo.is_empty() && host.0.state.is_empty());
    assert!(host.0.staging.is_empty());
    assert_eq!(saved(host), bytes);
}

/// Every verb that writes the catalog's layer data, run on `bytes`; each one
/// is refused at `entry`.
fn assert_all_refused(bytes: &[u8], entry: &str) {
    let visible = LayerEdit::new().visible_by_default(true);
    let mut h = host(bytes);
    let r = layer_props::set_layer_properties(&mut h, LAYER, &visible);
    assert_refused(&h, bytes, r, entry);
    let r = layer_props::set_layer_properties(&mut h, LAYER, &LayerEdit::new().locked(true));
    assert_refused(&h, bytes, r, entry);
    let r = layer_props::add_layer(&mut h, "B", &LayerEdit::new());
    assert_refused(&h, bytes, r, entry);
    let r = layer_delete::delete_layer(&mut h, LAYER, LayerContentPolicy::RemoveContent);
    assert_refused(&h, bytes, r, entry);
    let r = layer_delete::merge_layers(&mut h, LAYER, &[LAYER]);
    assert_refused(&h, bytes, r, entry);
    let r = layer_folder::add_layer_folder(&mut h, &[], 0, "F");
    assert_refused(&h, bytes, r, entry);
    let r = layer_folder::move_layer_node(&mut h, &[0], &[], 1);
    assert_refused(&h, bytes, r, entry);
}

fn rename_works(bytes: &[u8]) {
    let mut h = host(bytes);
    layer_props::set_layer_properties(&mut h, LAYER, &LayerEdit::new().name("B")).unwrap();
    assert_eq!(layer_a(&h).name, "B");
    assert!(
        !layer_a(&h).visible_by_default,
        "the stream's /OFF still reads"
    );
}

#[test]
fn a_stream_ocproperties_is_refused() {
    let bytes = pdf(
        "5 0 R",
        None,
        &["stream:/OCGs [4 0 R] /D << /Order [4 0 R] /OFF [4 0 R] >>".into()],
    );
    assert!(!layer_a(&host(&bytes)).visible_by_default);
    assert_all_refused(&bytes, "/OCProperties");
    rename_works(&bytes);
}

#[test]
fn a_stream_default_configuration_is_refused() {
    let bytes = pdf(
        "<< /OCGs [4 0 R] /D 5 0 R >>",
        None,
        &["stream:/Order [4 0 R] /OFF [4 0 R] /Locked [4 0 R]".into()],
    );
    assert!(layer_a(&host(&bytes)).locked);
    assert_all_refused(&bytes, "/OCProperties /D");
    rename_works(&bytes);
}

#[test]
fn a_stream_usage_or_category_is_refused() {
    let never = LayerEdit::new().print(LayerOutputState::Never);
    let ocp = "<< /OCGs [4 0 R] /D << /Order [4 0 R] /OFF [4 0 R] >> >>";
    let usage = ["stream:/Print << /PrintState /ON >>".to_string()];
    let bytes = pdf(ocp, Some("5 0 R"), &usage);
    let mut h = host(&bytes);
    let r = layer_props::set_layer_properties(&mut h, LAYER, &never);
    assert_refused(&h, &bytes, r, "/Usage");
    layer_props::set_layer_properties(&mut h, LAYER, &LayerEdit::new().locked(true)).unwrap();
    assert!(layer_a(&h).locked);

    let category = ["stream:/PrintState /ON".to_string()];
    let bytes = pdf(ocp, Some("<< /Print 5 0 R >>"), &category);
    let mut h = host(&bytes);
    let r = layer_props::set_layer_properties(&mut h, LAYER, &never);
    assert_refused(&h, &bytes, r, "/Usage /Print");
    let export = LayerEdit::new().export(LayerOutputState::Never);
    layer_props::set_layer_properties(&mut h, LAYER, &export).unwrap();
    assert_eq!(layer_a(&h).export, Some(LayerOutputState::Never));
}

#[test]
fn a_stream_alternate_configuration_or_usage_application_is_refused() {
    let bytes = pdf(
        "<< /OCGs [4 0 R] /D << /Order [4 0 R] >> /Configs [5 0 R] >>",
        None,
        &["stream:/OFF [4 0 R]".into()],
    );
    let mut h = host(&bytes);
    let r = layer_delete::delete_layer(&mut h, LAYER, LayerContentPolicy::RemoveContent);
    assert_refused(&h, &bytes, r, "/OCProperties /Configs");

    let bytes = pdf(
        "<< /OCGs [4 0 R] /D << /Order [4 0 R] /AS [5 0 R] >> >>",
        None,
        &["stream:/Event /Print /Category [/Print] /OCGs [4 0 R]".into()],
    );
    let mut h = host(&bytes);
    let never = LayerEdit::new().print(LayerOutputState::Never);
    let r = layer_props::set_layer_properties(&mut h, LAYER, &never);
    assert_refused(&h, &bytes, r, "/OCProperties /D /AS");
}

#[test]
fn an_empty_default_configuration_slot_gets_a_new_one() {
    for d in ["", "/D null", "/D 9 0 R"] {
        let bytes = pdf(&format!("<< /OCGs [4 0 R] {d} >>"), None, &[]);
        let mut h = host(&bytes);
        let hide = LayerEdit::new().visible_by_default(false);
        layer_props::set_layer_properties(&mut h, LAYER, &hide).unwrap();
        assert!(!layer_a(&h).visible_by_default, "{d:?}");
        layer_folder::add_layer_folder(&mut h, &[], 0, "F").unwrap();
        assert_eq!(read_layers(&h.0).order.len(), 1, "{d:?}");
    }
}

/// `/D` reached through `refs` references: the slot names object 5, each of
/// 5.. names the next, and the last names the dictionary.
fn chained_d(refs: usize) -> Vec<u8> {
    let first = 5;
    let mut objs: Vec<String> = (1..refs).map(|i| format!("{} 0 R", first + i)).collect();
    objs.push("<< /Order [4 0 R] /OFF [4 0 R] >>".into());
    pdf(&format!("<< /OCGs [4 0 R] /D {first} 0 R >>"), None, &objs)
}

/// The reader and the edits agree at every chain length: where the reader
/// sees the configuration the edit writes through to it, and where it does
/// not the edit is refused rather than replacing a value that may be there.
#[test]
fn the_edit_and_the_reader_agree_on_chain_length() {
    for refs in [
        MAX_RESOLVE_DEPTH - 1,
        MAX_RESOLVE_DEPTH,
        MAX_RESOLVE_DEPTH + 1,
    ] {
        let bytes = chained_d(refs);
        let mut h = host(&bytes);
        let seen = !layer_a(&h).visible_by_default;
        assert_eq!(seen, refs < MAX_RESOLVE_DEPTH, "{refs} references");
        let show = LayerEdit::new().visible_by_default(true);
        let r = layer_props::set_layer_properties(&mut h, LAYER, &show);
        if seen {
            r.unwrap();
            assert!(layer_a(&h).visible_by_default);
            layer_folder::add_layer_folder(&mut h, &[], 0, "F").unwrap();
            assert_eq!(read_layers(&h.0).order.len(), 2);
        } else {
            assert_refused(&h, &bytes, r, "/OCProperties /D");
            assert_all_refused(&bytes, "/OCProperties /D");
        }
    }
}

#[test]
fn a_cyclic_default_configuration_is_replaced() {
    let bytes = pdf(
        "<< /OCGs [4 0 R] /D 5 0 R >>",
        None,
        &["6 0 R".into(), "5 0 R".into()],
    );
    let mut h = host(&bytes);
    let hide = LayerEdit::new().visible_by_default(false);
    layer_props::set_layer_properties(&mut h, LAYER, &hide).unwrap();
    assert!(!layer_a(&h).visible_by_default);
}

#[test]
fn the_refusal_names_the_entry_and_why() {
    let bytes = pdf(
        "<< /OCGs [4 0 R] /D 5 0 R >>",
        None,
        &["stream:/OFF [4 0 R]".into()],
    );
    let mut h = host(&bytes);
    let show = LayerEdit::new().visible_by_default(true);
    let e = layer_props::set_layer_properties(&mut h, LAYER, &show).unwrap_err();
    assert_eq!(
        e.to_string(),
        "the layer data at /OCProperties /D cannot be edited without losing what it holds: \
         it is a stream, whose dictionary is where the layer data is read from"
    );
}

/// A delete follows a reference chain to the `/Order` array it edits, as the
/// reader does, and removes the layer from the array at its end.
#[test]
fn a_delete_edits_an_order_array_reached_through_a_chain() {
    let ocp = "<< /OCGs [4 0 R] /D << /Order 5 0 R >> >>";
    let bytes = pdf(ocp, None, &["6 0 R".into(), "[4 0 R]".into()]);
    let mut h = host(&bytes);
    layer_delete::delete_layer(&mut h, LAYER, LayerContentPolicy::RemoveContent).unwrap();
    assert_eq!(
        h.0.value(ObjId::new(6, 0)),
        Some(&Object::Array(Vec::new()))
    );
    assert_eq!(
        h.0.value(ObjId::new(5, 0)),
        Some(&Object::Reference(ObjId::new(6, 0)))
    );
}

/// A merge follows a reference chain to a membership's `/OCGs` array and
/// names the target there.
#[test]
fn a_merge_retargets_a_membership_array_reached_through_a_chain() {
    let ocp = "<< /OCGs [4 0 R 5 0 R] /D << /Order [4 0 R 5 0 R] >> >>";
    let objs = [
        "<< /Type /OCG /Name (B) >>".to_string(),
        "<< /Type /OCMD /OCGs 7 0 R >>".into(),
        "8 0 R".into(),
        "[5 0 R]".into(),
    ];
    let page = "/Resources << /Properties << /M 6 0 R >> >>";
    let bytes = pdf_page(page, ocp, None, &objs);
    let mut h = host(&bytes);
    let outcome = layer_delete::merge_layers(&mut h, LAYER, &[ObjId::new(5, 0)]).unwrap();
    assert_eq!(outcome.memberships, 1);
    let target = Object::Array(vec![Object::Reference(LAYER)]);
    assert_eq!(h.0.value(ObjId::new(8, 0)), Some(&target));
}
