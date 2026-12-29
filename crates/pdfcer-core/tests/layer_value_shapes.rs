//! Layer property and add-layer edits over the value shapes real files use:
//! chained references, shared values, a layer in both `/ON` and `/OFF`,
//! usage applications, no-op edits, an unusable `/Order` and a nameless
//! layer (ISO 32000-1 §7.3.10, §8.11.2.1, §8.11.4.3–§8.11.4.5).

use pdfcer_attach::layer_edit::LayerEdit;
use pdfcer_attach::layers::LayerOutputState;
use pdfcer_core::edit::EditSession;
use pdfcer_core::layers::{Layer, Layers, read_layers};
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph as _;
use pdfcer_model::object::{Dict, ObjId, Object};

fn session(bodies: &[&str]) -> EditSession {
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
    EditSession::new(Document::from_bytes(buf).expect("parses"))
}

fn id(num: u32) -> ObjId {
    ObjId::new(num, 0)
}

fn layer(read: &Layers, num: u32) -> &Layer {
    read.layers
        .iter()
        .find(|l| l.id == id(num))
        .expect("layer listed")
}

/// Object `num` as stored, without following a reference it holds.
fn stored(s: &EditSession, num: u32) -> Object {
    s.graph().value(id(num)).cloned().unwrap_or(Object::Null)
}

fn resolved(s: &EditSession, obj: &Object) -> Object {
    s.graph().resolve(obj).clone()
}

fn refs(s: &EditSession, obj: &Object) -> Vec<ObjId> {
    match resolved(s, obj) {
        Object::Array(a) => a.iter().filter_map(Object::as_reference).collect(),
        _ => Vec::new(),
    }
}

fn default_config(s: &EditSession) -> Dict {
    let g = s.graph();
    let cat = g.catalog_dict().expect("catalog").clone();
    let ocp = resolved(s, cat.get(b"OCProperties").expect("ocp"));
    let d = ocp.as_dict().and_then(|o| o.get(b"D")).expect("/D").clone();
    resolved(s, &d).as_dict().expect("/D dict").clone()
}

fn dirty(s: &EditSession) -> Vec<u32> {
    s.revision().dirty_set().iter().map(|i| i.num).collect()
}

/// Every link of a chain stays a link; the edit lands at the chain's end and
/// leaves the members it did not change.
#[test]
fn chained_values_are_edited_at_the_chain_end() {
    let mut s = session(&[
        "<< /Type /Catalog /Pages 2 0 R /OCProperties 3 0 R >>",
        "<< /Type /Pages /Kids [] /Count 0 >>",
        "4 0 R",
        "<< /OCGs 5 0 R /D 6 0 R >>",
        "14 0 R",
        "7 0 R",
        "<< /Order 8 0 R /OFF 9 0 R /ON 10 0 R /Locked 11 0 R >>",
        "15 0 R",
        "16 0 R",
        "17 0 R",
        "18 0 R",
        "<< /Type /OCG /Name (A) >>",
        "<< /Type /OCG /Name (B) >>",
        "[12 0 R 13 0 R]",
        "[12 0 R 13 0 R]",
        "[13 0 R]",
        "[]",
        "[]",
    ]);
    let links: Vec<Object> = (3..=11).map(|n| stored(&s, n)).collect();
    let out = s
        .layers_mut()
        .set_layer_properties(
            id(12),
            &LayerEdit::new().visible_by_default(false).locked(true),
        )
        .unwrap();
    assert!(out.changed);
    let read = read_layers(&s.graph());
    assert!(!layer(&read, 12).visible_by_default && layer(&read, 12).locked);
    assert!(!layer(&read, 13).visible_by_default && !layer(&read, 13).locked);
    assert_eq!(dirty(&s), vec![16, 18]);
    assert_eq!((3..=11).map(|n| stored(&s, n)).collect::<Vec<_>>(), links);

    let new = s.layers_mut().add_layer("C", &LayerEdit::new()).unwrap();
    assert_eq!(read_layers(&s.graph()).layers.len(), 3);
    assert_eq!(refs(&s, &stored(&s, 14)), vec![id(12), id(13), new]);
    assert_eq!(refs(&s, &stored(&s, 15)), vec![id(12), id(13), new]);
    assert_eq!((3..=11).map(|n| stored(&s, n)).collect::<Vec<_>>(), links);
}

/// A reference cycle is an absent value: the edit replaces the slot holding
/// it and the cycle's objects are left as they are.
#[test]
fn a_cyclic_chain_reads_as_absent() {
    let mut s = session(&[
        "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R] /D << /OFF 3 0 R >> >> >>",
        "<< /Type /Pages /Kids [] /Count 0 >>",
        "4 0 R",
        "3 0 R",
        "<< /Type /OCG /Name (A) >>",
    ]);
    assert!(layer(&read_layers(&s.graph()), 5).visible_by_default);
    s.layers_mut()
        .set_layer_properties(id(5), &LayerEdit::new().visible_by_default(false))
        .unwrap();
    assert!(!layer(&read_layers(&s.graph()), 5).visible_by_default);
    assert_eq!(stored(&s, 3), Object::Reference(id(4)));
    assert_eq!(stored(&s, 4), Object::Reference(id(3)));
}

/// One array serving as both `/ON` and `/Locked`: locking a layer changes
/// `/Locked` only.
#[test]
fn a_shared_array_is_copied_before_a_change() {
    let mut s = session(&[
        "<< /Type /Catalog /Pages 2 0 R /OCProperties 3 0 R >>",
        "<< /Type /Pages /Kids [] /Count 0 >>",
        "<< /OCGs [5 0 R 6 0 R] /D << /BaseState /OFF /ON 4 0 R /Locked 4 0 R >> >>",
        "[5 0 R]",
        "<< /Type /OCG /Name (A) >>",
        "<< /Type /OCG /Name (B) >>",
    ]);
    s.layers_mut()
        .set_layer_properties(id(6), &LayerEdit::new().locked(true))
        .unwrap();
    let read = read_layers(&s.graph());
    assert!(layer(&read, 6).locked && !layer(&read, 6).visible_by_default);
    assert!(layer(&read, 5).locked && layer(&read, 5).visible_by_default);
    assert_eq!(stored(&s, 4), Object::Array(vec![Object::Reference(id(5))]));
}

/// A `/Usage` dictionary shared by two layers, and a `/Print` dictionary
/// shared by two `/Usage` dictionaries: the edited layer gets its own copy.
#[test]
fn shared_usage_dictionaries_are_copied_before_a_change() {
    let mut s = session(&[
        "<< /Type /Catalog /Pages 2 0 R /OCProperties 3 0 R >>",
        "<< /Type /Pages /Kids [] /Count 0 >>",
        "<< /OCGs [6 0 R 7 0 R 8 0 R] /D << /AS [<< /Event /Print /Category [/Print] \
         /OCGs [6 0 R 7 0 R 8 0 R] >>] >> >>",
        "<< /Print 5 0 R >>",
        "<< /PrintState /ON >>",
        "<< /Type /OCG /Name (A) /Usage 4 0 R >>",
        "<< /Type /OCG /Name (B) /Usage 4 0 R >>",
        "<< /Type /OCG /Name (C) /Usage << /Print 5 0 R >> >>",
    ]);
    let (usage, print) = (stored(&s, 4), stored(&s, 5));
    s.layers_mut()
        .set_layer_properties(id(6), &LayerEdit::new().print(LayerOutputState::Never))
        .unwrap();
    s.layers_mut()
        .set_layer_properties(id(8), &LayerEdit::new().print(LayerOutputState::Never))
        .unwrap();
    let read = read_layers(&s.graph());
    assert_eq!(layer(&read, 6).print, Some(LayerOutputState::Never));
    assert_eq!(layer(&read, 7).print, Some(LayerOutputState::Always));
    assert_eq!(layer(&read, 8).print, Some(LayerOutputState::Never));
    assert_eq!((stored(&s, 4), stored(&s, 5)), (usage, print));
}

/// A layer in both `/ON` and `/OFF` takes the array opposite `/BaseState`
/// (§8.11.4.5 b): hidden under `/BaseState /ON`, shown under `/OFF`. An
/// edit to the state it already has writes nothing; a change is read back
/// as written.
#[test]
fn a_layer_in_both_arrays_follows_the_base_state() {
    for (base, shown) in [("/ON", false), ("/OFF", true)] {
        let mut s = session(&[
            "<< /Type /Catalog /Pages 2 0 R /OCProperties 3 0 R >>",
            "<< /Type /Pages /Kids [] /Count 0 >>",
            &format!("<< /OCGs [4 0 R] /D << /BaseState {base} /ON [4 0 R] /OFF [4 0 R] >> >>"),
            "<< /Type /OCG /Name (A) >>",
        ]);
        assert_eq!(layer(&read_layers(&s.graph()), 4).visible_by_default, shown);
        let same = s
            .layers_mut()
            .set_layer_properties(id(4), &LayerEdit::new().visible_by_default(shown))
            .unwrap();
        assert!(!same.changed, "{base}: a no-op wrote");
        assert!(s.revision().dirty_set().is_empty());
        s.layers_mut()
            .set_layer_properties(id(4), &LayerEdit::new().visible_by_default(!shown))
            .unwrap();
        assert_eq!(
            layer(&read_layers(&s.graph()), 4).visible_by_default,
            !shown
        );
        let d = default_config(&s);
        let listed = |k: &[u8]| d.get(k).is_some_and(|a| refs(&s, a).contains(&id(4)));
        assert_eq!((listed(b"ON"), listed(b"OFF")), (!shown, shown), "{base}");
    }
}

/// `/PrintState` and `/ExportState` apply only where an `/AS` application
/// with the matching `/Event` and `/Category` lists the layer (§8.11.4.4,
/// Table 103); the `View` auto-managed count is of distinct groups.
#[test]
fn output_states_apply_only_under_a_matching_application() {
    let s = session(&[
        "<< /Type /Catalog /Pages 2 0 R /OCProperties 3 0 R >>",
        "<< /Type /Pages /Kids [] /Count 0 >>",
        "<< /OCGs [5 0 R 6 0 R 7 0 R] /D << /AS 4 0 R >> >>",
        "[<< /Event /Print /Category [/Print] /OCGs [5 0 R] >> \
         << /Event /Print /Category [/View] /OCGs [7 0 R] >> \
         << /Event /Export /Category [/Export] /OCGs [5 0 R 6 0 R] >> \
         << /Event /View /Category [/Zoom] /OCGs [5 0 R 6 0 R] >> \
         << /Event /View /Category [/View] /OCGs [5 0 R 6 0 R] >>]",
        "<< /Type /OCG /Name (A) /Usage << /Print << /PrintState /OFF >> \
         /Export << /ExportState /OFF >> >> >>",
        "<< /Type /OCG /Name (B) /Usage << /Print << /PrintState /OFF >> >> >>",
        "<< /Type /OCG /Name (C) /Usage << /Print << /PrintState /OFF >> \
         /Export << /ExportState /ON >> >> >>",
    ]);
    let read = read_layers(&s.graph());
    assert_eq!(layer(&read, 5).print, Some(LayerOutputState::Never));
    assert_eq!(layer(&read, 5).export, Some(LayerOutputState::Never));
    assert_eq!(layer(&read, 6).print, Some(LayerOutputState::WhenVisible));
    assert_eq!(layer(&read, 7).print, Some(LayerOutputState::WhenVisible));
    assert_eq!(layer(&read, 7).export, Some(LayerOutputState::WhenVisible));
    assert_eq!(read.diagnostics.auto_managed_groups, 2);
}

/// Setting a print state lists the layer under an application whose
/// `/Category` names `Print`, not one that merely has `/Event /Print`.
#[test]
fn a_print_edit_lists_the_layer_under_a_matching_application() {
    let mut s = session(&[
        "<< /Type /Catalog /Pages 2 0 R /OCProperties 3 0 R >>",
        "<< /Type /Pages /Kids [] /Count 0 >>",
        "<< /OCGs [5 0 R] /D << /AS [4 0 R] >> >>",
        "<< /Event /Print /Category [/View] /OCGs [] >>",
        "<< /Type /OCG /Name (A) >>",
    ]);
    s.layers_mut()
        .set_layer_properties(id(5), &LayerEdit::new().print(LayerOutputState::Never))
        .unwrap();
    assert_eq!(
        layer(&read_layers(&s.graph()), 5).print,
        Some(LayerOutputState::Never)
    );
    let app = stored(&s, 4);
    assert!(refs(&s, app.as_dict().and_then(|a| a.get(b"OCGs")).unwrap()).is_empty());
}

fn has_null(o: &Object) -> bool {
    match o {
        Object::Null => true,
        Object::Array(a) => a.iter().any(has_null),
        Object::Dict(d) => d.iter().any(|(_, v)| has_null(v)),
        _ => false,
    }
}

/// An edit asking for what the layer already has writes nothing, even
/// through a dangling `/Locked`; a real change leaves no null-valued key and
/// does not re-add a layer an array already holds.
#[test]
fn no_nulls_and_no_churn() {
    let mut s = session(&[
        "<< /Type /Catalog /Pages 2 0 R /OCProperties 3 0 R >>",
        "<< /Type /Pages /Kids [] /Count 0 >>",
        "<< /OCGs [4 0 R 5 0 R] /D << /OFF [4 0 R] /Locked 99 0 R /AS [<< /Event /Print \
         /Category [/Print] /OCGs [4 0 R] >>] >> >>",
        "<< /Type /OCG /Name (A) /Usage << /Print << /PrintState /OFF >> >> >>",
        "<< /Type /OCG /Name (B) >>",
    ]);
    let same = LayerEdit::new()
        .name("A")
        .visible_by_default(false)
        .locked(false)
        .print(LayerOutputState::Never)
        .export(LayerOutputState::WhenVisible);
    assert!(
        !s.layers_mut()
            .set_layer_properties(id(4), &same)
            .unwrap()
            .changed
    );
    let b_same = LayerEdit::new()
        .print(LayerOutputState::WhenVisible)
        .locked(false);
    assert!(
        !s.layers_mut()
            .set_layer_properties(id(5), &b_same)
            .unwrap()
            .changed
    );
    assert!(s.revision().dirty_set().is_empty());
    assert_eq!(s.history().undo_depth(), 0);

    s.layers_mut()
        .set_layer_properties(
            id(4),
            &LayerEdit::new().print(LayerOutputState::WhenVisible),
        )
        .unwrap();
    s.layers_mut()
        .set_layer_properties(id(5), &LayerEdit::new().visible_by_default(false))
        .unwrap();
    assert_eq!(dirty(&s), vec![3, 4]);
    for n in [3, 4] {
        assert!(!has_null(&stored(&s, n)), "object {n} holds a null");
    }
    let d = default_config(&s);
    assert_eq!(refs(&s, d.get(b"OFF").unwrap()), vec![id(4), id(5)]);
}

/// With `/Order` absent, empty, or a reference to a non-array, a new layer
/// gets `/Order [new]` — the other layers stay unpresented, as they were
/// (Table 101: groups `/Order` does not list are not presented) — and the
/// referenced non-array is left alone.
#[test]
fn add_layer_with_no_usable_order() {
    for order in ["", "/Order []", "/Order 4 0 R"] {
        let mut s = session(&[
            "<< /Type /Catalog /Pages 2 0 R /OCProperties 3 0 R >>",
            "<< /Type /Pages /Kids [] /Count 0 >>",
            &format!("<< /OCGs [5 0 R 5 0 R] /D << {order} >> >>"),
            "/NotAnArray",
            "<< /Type /OCG /Name (A) >>",
        ]);
        let new = s.layers_mut().add_layer("B", &LayerEdit::new()).unwrap();
        let d = default_config(&s);
        assert_eq!(refs(&s, d.get(b"Order").unwrap()), vec![new], "{order}");
        assert!(
            stored(&s, 4)
                .as_name()
                .is_some_and(|n| n.as_bytes() == b"NotAnArray")
        );
        assert_eq!(read_layers(&s.graph()).layers.len(), 2);
    }
}

/// A layer with no usable `/Name` is reported with `name_declared` false,
/// and an edit that does not rename it does not give it one (rule 4: a name
/// is never synthesised).
#[test]
fn a_nameless_layer_is_not_given_a_name() {
    let mut s = session(&[
        "<< /Type /Catalog /Pages 2 0 R /OCProperties 3 0 R >>",
        "<< /Type /Pages /Kids [] /Count 0 >>",
        "<< /OCGs [4 0 R 5 0 R] /D << >> >>",
        "<< /Type /OCG >>",
        "<< /Type /OCG /Name 7 >>",
    ]);
    for n in [4, 5] {
        let read = read_layers(&s.graph());
        let l = layer(&read, n);
        assert!(!l.name_declared && l.name.is_empty(), "{n}");
        let before = stored(&s, n);
        s.layers_mut()
            .set_layer_properties(id(n), &LayerEdit::new().locked(true))
            .unwrap();
        assert_eq!(stored(&s, n), before);
        assert!(layer(&read_layers(&s.graph()), n).locked);
    }
}
