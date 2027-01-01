//! A membership dictionary (ISO 32000-2 §8.11.2.2) is recognised whether its
//! `/Type` is direct or an indirect reference (§7.3.10), and whether it is
//! referenced or written in place in an `/OC` entry or a `/Properties` value.
//! Layer delete refuses a layer one names; layer merge retargets inside it and
//! leaves its indirect values indirect; the reader lists the groups behind it.

use pdfcer_layers::layer_edit::LayerContentPolicy;
use pdfcer_layers::verbs::layer_delete;
use pdfcer_layers::{LayerEditError, read_layers};
use pdfcer_model::object::{ObjId, Object};

use super::writable::{Host, LAYER, host, pdf_page, saved};

const B: ObjId = ObjId::new(6, 0);
const OCPROPERTIES_AB: &str = "<< /OCGs [4 0 R 6 0 R] /D << /Order [4 0 R 6 0 R] >> >>";
const OCG_B: &str = "<< /Type /OCG /Name (B) >>";

fn delete_refusal(bytes: &[u8]) -> ObjId {
    let mut h = host(bytes);
    match layer_delete::delete_layer(&mut h, LAYER, LayerContentPolicy::KeepUnlayered) {
        Err(LayerEditError::LayerInMembership { layer, ocmd }) => {
            assert_eq!(layer, LAYER);
            assert!(h.0.undo.is_empty() && h.0.staging.is_empty());
            assert_eq!(saved(&h), bytes);
            ocmd
        }
        other => panic!("expected a membership refusal, got {other:?}"),
    }
}

fn dict_of(h: &Host, id: ObjId) -> pdfcer_model::object::Dict {
    h.0.value(id).and_then(Object::as_dict).unwrap().clone()
}

fn ocgs(d: &pdfcer_model::object::Dict) -> Option<&Object> {
    d.get(b"OCGs")
}

/// **Catches:** a membership test that reads `/Type` without resolving it, so
/// an OCMD whose `/Type` is `6 0 R` passes for a group and the delete goes
/// ahead, leaving the membership naming a deleted layer.
#[test]
fn delete_refuses_a_membership_with_an_indirect_type() {
    let bytes = pdf_page(
        "/Resources << /Properties << /M 5 0 R >> >>",
        "<< /OCGs [4 0 R] /D << /Order [4 0 R] >> >>",
        None,
        &["<< /Type 6 0 R /OCGs [4 0 R] >>".into(), "/OCMD".into()],
    );
    assert_eq!(delete_refusal(&bytes), ObjId::new(5, 0));
}

/// **Catches:** an `/OC` read that only accepts a reference, so a membership
/// dictionary written in place on an annotation is never checked.
#[test]
fn delete_refuses_a_membership_written_in_place() {
    let annot = "<< /Type /Annot /Subtype /Square /Rect [0 0 10 10] \
                 /OC << /Type /OCMD /OCGs [4 0 R] >> >>";
    let bytes = pdf_page(
        "/Annots [5 0 R]",
        "<< /OCGs [4 0 R] /D << /Order [4 0 R] >> >>",
        None,
        &[annot.into()],
    );
    assert_eq!(delete_refusal(&bytes), ObjId::new(5, 0), "the holder");
}

/// **Catches:** a merge that skips a referenced membership whose `/Type` is
/// indirect, or one that rewrites the `/Type` reference as a direct name.
#[test]
fn merge_retargets_a_membership_with_an_indirect_type() {
    let bytes = pdf_page(
        "/Resources << /Properties << /M 5 0 R >> >>",
        OCPROPERTIES_AB,
        None,
        &[
            "<< /Type 7 0 R /OCGs [6 0 R] >>".into(),
            OCG_B.into(),
            "/OCMD".into(),
        ],
    );
    let mut h = host(&bytes);
    let outcome = layer_delete::merge_layers(&mut h, LAYER, &[B]).unwrap();
    assert_eq!(outcome.memberships, 1);
    let m = dict_of(&h, ObjId::new(5, 0));
    assert_eq!(
        ocgs(&m),
        Some(&Object::Array(vec![Object::Reference(LAYER)]))
    );
    assert_eq!(m.get(b"Type"), Some(&Object::Reference(ObjId::new(7, 0))));
    let out = saved(&h);
    let tail = String::from_utf8_lossy(&out[bytes.len()..]);
    assert!(!tail.contains("\n7 0 obj"), "the /Type object is untouched");
}

/// **Catches:** a merge that leaves a membership written in place (on an
/// annotation, and as a `/Properties` value) naming the merged-away group.
#[test]
fn merge_retargets_memberships_written_in_place() {
    let annot = "<< /Type /Annot /Subtype /Square /Rect [0 0 10 10] \
                 /OC << /Type /OCMD /OCGs [6 0 R] >> >>";
    let bytes = pdf_page(
        "/Annots [5 0 R] /Resources << /Properties << /M << /Type 7 0 R /OCGs 8 0 R >> >> >>",
        OCPROPERTIES_AB,
        None,
        &[annot.into(), OCG_B.into(), "/OCMD".into(), "[6 0 R]".into()],
    );
    let mut h = host(&bytes);
    let outcome = layer_delete::merge_layers(&mut h, LAYER, &[B]).unwrap();
    assert_eq!(outcome.memberships, 2);
    let to_a = Object::Array(vec![Object::Reference(LAYER)]);
    let oc = dict_of(&h, ObjId::new(5, 0));
    let oc = oc.get(b"OC").and_then(Object::as_dict).unwrap();
    assert_eq!(ocgs(oc), Some(&to_a));
    let page = dict_of(&h, ObjId::new(3, 0));
    let m = page
        .get(b"Resources")
        .and_then(Object::as_dict)
        .and_then(|r| r.get(b"Properties"))
        .and_then(Object::as_dict)
        .and_then(|p| p.get(b"M"))
        .and_then(Object::as_dict)
        .unwrap();
    assert_eq!(m.get(b"Type"), Some(&Object::Reference(ObjId::new(7, 0))));
    assert_eq!(
        ocgs(m),
        Some(&Object::Reference(ObjId::new(8, 0))),
        "kept indirect"
    );
    assert_eq!(h.0.value(ObjId::new(8, 0)), Some(&to_a));
}

/// **Catches:** a reader that lists only referenced `/OC` targets, so a group
/// reachable only through a membership written in place has no row; and one
/// that misses a group behind an OCMD whose `/Type` is indirect.
#[test]
fn reader_lists_groups_behind_every_membership_form() {
    let annot = "<< /Type /Annot /Subtype /Square /Rect [0 0 10 10] \
                 /OC << /Type /OCMD /OCGs [6 0 R] >> >>";
    let bytes = pdf_page(
        "/Annots [5 0 R] /Resources << /Properties << /M 7 0 R >> >>",
        "<< /OCGs [4 0 R] /D << /Order [4 0 R] >> >>",
        None,
        &[
            annot.into(),
            OCG_B.into(),
            "<< /Type 8 0 R /OCGs [9 0 R] >>".into(),
            "/OCMD".into(),
            "<< /Type /OCG /Name (C) >>".into(),
        ],
    );
    let ids: Vec<ObjId> = read_layers(&host(&bytes).0)
        .layers
        .iter()
        .map(|l| l.id)
        .collect();
    assert!(ids.contains(&B), "{ids:?}");
    assert!(ids.contains(&ObjId::new(9, 0)), "{ids:?}");
    assert!(!ids.contains(&ObjId::new(7, 0)), "{ids:?}");
}

/// **Catches:** a discovery walk that reads a membership's `/OCGs` but not
/// its `/VE`, so a group named only in a visibility expression, including
/// one inside a nested referenced membership, is missing from the panel.
#[test]
fn reader_lists_groups_named_only_in_a_visibility_expression() {
    let annot = "<< /Type /Annot /Subtype /Square /Rect [0 0 10 10] \
                 /OC << /Type /OCMD /VE [/And [/Not 6 0 R] 7 0 R] >> >>";
    let bytes = pdf_page(
        "/Annots [5 0 R]",
        "<< /OCGs [4 0 R] /D << /Order [4 0 R] >> >>",
        None,
        &[
            annot.into(),
            OCG_B.into(),
            "<< /Type /OCMD /OCGs 8 0 R >>".into(),
            "<< /Type /OCG /Name (C) >>".into(),
        ],
    );
    let ids: Vec<ObjId> = read_layers(&host(&bytes).0)
        .layers
        .iter()
        .map(|l| l.id)
        .collect();
    assert!(ids.contains(&B), "{ids:?}");
    assert!(ids.contains(&ObjId::new(8, 0)), "{ids:?}");
    assert!(!ids.contains(&ObjId::new(7, 0)), "{ids:?}");
}
