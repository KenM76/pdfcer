//! The history codec round-trips command labels and COS objects on its own,
//! without `pdfcer-core`.

use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::history_codec::{Reader, Writer};
use pdfcer_session::history_kind::{ReadKind, read_kind, write_kind};
use pdfcer_session::kind::{CommandKind, InfoField};

#[test]
fn every_info_field_has_a_text_key() {
    for f in InfoField::all() {
        assert_eq!(f.as_str().as_bytes(), f.key());
    }
}

#[test]
fn a_command_kind_round_trips_by_name() {
    let mut w = Writer::default();
    write_kind(&mut w, CommandKind::MergeDocument { count: 3 });
    let mut r = Reader::new(&w.out);
    assert!(matches!(
        read_kind(&mut r),
        Ok(ReadKind::Known(CommandKind::MergeDocument { count: 3 }))
    ));
}

#[test]
fn an_unknown_kind_name_is_reported_not_guessed() {
    let mut w = Writer::default();
    w.bytes(b"NoSuchKind");
    let mut r = Reader::new(&w.out);
    assert!(matches!(read_kind(&mut r), Ok(ReadKind::Unknown(n)) if n == "NoSuchKind"));
}

#[test]
fn an_object_round_trips() {
    let mut d = Dict::new();
    d.insert(Name::from(b"Type"), Object::Name(Name::from(b"Page")));
    d.insert(Name::from(b"Parent"), Object::Reference(ObjId::new(3, 0)));
    let obj = Object::Array(vec![Object::Integer(-7), Object::Dict(d)]);
    let mut w = Writer::default();
    w.object(&obj);
    assert_eq!(Reader::new(&w.out).object().ok(), Some(obj));
}

#[test]
fn a_hostile_count_is_refused_before_allocating() {
    let mut w = Writer::default();
    w.uint(u64::MAX);
    assert!(Reader::new(&w.out).count().is_err());
}
