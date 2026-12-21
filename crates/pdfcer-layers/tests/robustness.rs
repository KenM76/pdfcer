//! Hostile input: truncated files, reference cycles and oversized counts
//! must yield an `Err` or a bounded result, never a panic, from the reader
//! and from every layer verb.

use pdfcer_layers::layer_edit::{HiddenLayerPolicy, LayerContentPolicy, LayerEdit};
use pdfcer_layers::verbs::{layer_delete, layer_folder, layer_props};
use pdfcer_layers::{LayerScan, list_layers, read_layers, read_layers_with};
use pdfcer_model::document::Document;
use pdfcer_model::object::ObjId;
use pdfcer_session::apply::SessionHost;
use pdfcer_session::session::SessionCore;

/// A host with no hooks: the default no-op commit hooks are all a verb needs.
struct Host(SessionCore);

impl SessionHost for Host {
    fn core(&self) -> &SessionCore {
        &self.0
    }
    fn core_mut(&mut self) -> &mut SessionCore {
        &mut self.0
    }
}

/// A well-formed file whose body objects are `objs` (numbered from 4; 1 is
/// the catalog carrying `ocp`, 2 the page tree, 3 a page).
fn pdf(ocp: &str, objs: &[String]) -> Vec<u8> {
    let mut bodies = vec![
        format!("<< /Type /Catalog /Pages 2 0 R /OCProperties {ocp} >>"),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>".to_string(),
    ];
    bodies.extend(objs.iter().cloned());
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", bodies.len() + 1).as_bytes(),
    );
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n",
            bodies.len() + 1
        )
        .as_bytes(),
    );
    out
}

/// Run the reader and every verb over `bytes`; the point is only that none
/// of it panics.
fn exercise(bytes: Vec<u8>) {
    let Ok(doc) = Document::from_bytes(bytes) else {
        return;
    };
    let _ = list_layers(&doc);
    let read = read_layers(&doc);
    let _ = read_layers_with(&doc, LayerScan::CatalogOnly);
    let first = ObjId::new(4, 0);
    let mut host = Host(SessionCore::new(doc));
    let _ = layer_props::set_layer_properties(&mut host, first, &LayerEdit::new().name("x"));
    let _ = layer_props::add_layer(&mut host, "new", &LayerEdit::new());
    let _ = layer_delete::delete_layer(&mut host, first, LayerContentPolicy::RemoveContent);
    let _ = layer_delete::flatten_layers(&mut host, HiddenLayerPolicy::Refuse);
    let _ = layer_folder::add_layer_folder(&mut host, &[], usize::MAX, "f");
    let _ = layer_folder::move_layer_node(&mut host, &[0], &[], usize::MAX);
    let _ = layer_folder::delete_layer_folder(&mut host, &[0]);
    let _ = read;
}

#[test]
fn truncated_files_never_panic() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/synthetic/layers/nested-order.pdf"
    );
    let full = std::fs::read(path).unwrap_or_default();
    assert!(!full.is_empty(), "fixture missing");
    for cut in (0..full.len()).step_by(7) {
        exercise(full.get(..cut).unwrap_or_default().to_vec());
    }
}

#[test]
fn cyclic_order_and_self_referencing_groups_terminate() {
    let objs = vec![
        "<< /Type /OCG /Name (A) >>".to_string(),
        "[ 4 0 R 6 0 R ]".to_string(),
        "[ 5 0 R 5 0 R ]".to_string(),
    ];
    let bytes = pdf(
        "<< /OCGs [4 0 R 5 0 R 5 0 R] /D << /Order 5 0 R /ON 5 0 R /RBGroups [5 0 R] >> >>",
        &objs,
    );
    let doc = Document::from_bytes(bytes.clone()).expect("fixture parses");
    let read = read_layers(&doc);
    assert!(read.layers.len() <= 4096);
    exercise(bytes);
}

#[test]
fn an_oversized_group_count_is_capped() {
    let refs = "4 0 R ".repeat(20_000);
    let bytes = pdf(
        &format!("<< /OCGs [{refs}] /D << /Order [{refs}] >> >>"),
        &["<< /Type /OCG /Name (A) >>".to_string()],
    );
    let doc = Document::from_bytes(bytes.clone()).expect("fixture parses");
    let read = read_layers(&doc);
    assert!(read.layers.len() <= 4096, "{} layers", read.layers.len());
    exercise(bytes);
}

#[test]
fn a_deeply_nested_order_is_depth_bounded() {
    let depth = 5_000;
    let order = format!("{}4 0 R{}", "[".repeat(depth), "]".repeat(depth));
    let bytes = pdf(
        &format!("<< /OCGs [4 0 R] /D << /Order {order} >> >>"),
        &["<< /Type /OCG /Name (A) >>".to_string()],
    );
    exercise(bytes);
}

#[test]
fn malformed_properties_yield_an_empty_result() {
    for ocp in ["null", "42", "[1 2 3]", "<< /OCGs 7 /D 9 >>", "(text)"] {
        let doc = Document::from_bytes(pdf(ocp, &[])).expect("fixture parses");
        assert!(read_layers(&doc).layers.is_empty(), "{ocp}");
        exercise(pdf(ocp, &[]));
    }
}
