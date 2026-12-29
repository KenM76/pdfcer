//! An encrypted file whose cross-reference must be rebuilt by scan opens
//! under the same password rules as an intact one, and decrypts to the same
//! objects (ISO 32000-1 §7.6.1: only strings and streams are encrypted, so
//! the object headers the scan reads are plaintext).
//!
//! Fixtures: `fixtures/synthetic/encryption/` (passwords `userpw` /
//! `ownerpw`), damaged in memory by pointing `startxref` at byte 0.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use pdfcer_model::document::{DocError, Document};
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::writer::{DirtySet, SaveOptions, WriteError, save_incremental};

const FIELD: ObjId = ObjId::new(4, 0);
const FORM: ObjId = ObjId::new(6, 0);

fn fixture(name: &str) -> Vec<u8> {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/encryption")
        .join(name);
    std::fs::read(path).expect("fixture")
}

/// `bytes` with its last `startxref` offset replaced by `0`, so the strict
/// load fails and rebuild-by-scan runs.
fn damaged(bytes: &[u8]) -> Vec<u8> {
    let key = b"startxref";
    let at = bytes
        .windows(key.len())
        .rposition(|w| w == key)
        .expect("startxref");
    let digits = at + key.len() + 1;
    let end = digits
        + bytes[digits..]
            .iter()
            .position(|b| !b.is_ascii_digit())
            .expect("offset");
    [&bytes[..digits], b"0", &bytes[end..]].concat()
}

fn open(bytes: Vec<u8>, password: Option<&[u8]>) -> Result<Document, DocError> {
    Document::from_bytes_with_password(bytes, password)
}

fn stream_data(doc: &Document, id: ObjId) -> Vec<u8> {
    let Object::Stream(s) = &doc.get(id).expect("object").value else {
        panic!("{id:?} is not a stream");
    };
    s.data_span.slice(doc.bytes()).expect("in range").to_vec()
}

/// The field dictionary, strings decrypted (`/T` is one).
fn field_value(doc: &Document) -> Object {
    let field = doc.get(FIELD).expect("field").value.clone();
    let Object::Dict(d) = &field else {
        panic!("field is a dictionary");
    };
    assert!(matches!(d.get(b"T"), Some(Object::String(_))), "{d:?}");
    field
}

#[test]
fn a_recovered_encrypted_file_decrypts_to_the_same_objects_as_the_intact_one() {
    for name in [
        "enc-rc4-40.pdf",
        "enc-rc4-128.pdf",
        "enc-aes-128.pdf",
        "enc-aes-256-r5.pdf",
    ] {
        let intact = open(fixture(name), Some(b"userpw")).expect("intact opens");
        assert!(intact.recovery().is_none(), "{name}: the fixture is intact");
        let rec = open(damaged(&fixture(name)), Some(b"userpw")).expect("recovered opens");
        assert!(rec.recovery().is_some(), "{name}: opened by scan");
        assert!(
            rec.encryption().is_some(),
            "{name}: decrypted, not read raw"
        );
        assert_eq!(field_value(&rec), field_value(&intact), "{name}: string");
        assert_eq!(
            stream_data(&rec, FORM),
            stream_data(&intact, FORM),
            "{name}: stream"
        );
        let pages = |d: &Document| pdfcer_model::page_tree::pages(d).expect("page tree").len();
        assert_eq!(pages(&rec), pages(&intact), "{name}: pages");
    }
}

#[test]
fn a_recovered_file_still_needs_its_password() {
    let bytes = damaged(&fixture("enc-aes-128.pdf"));
    assert!(matches!(
        open(bytes.clone(), None),
        Err(DocError::PasswordRequired)
    ));
    assert!(matches!(
        open(bytes.clone(), Some(b"wrong")),
        Err(DocError::PasswordRequired)
    ));
    open(bytes, Some(b"ownerpw")).expect("the owner password opens it");
}

#[test]
fn a_recovered_empty_user_password_file_opens_without_a_password() {
    let doc = open(damaged(&fixture("enc-emptyuser.pdf")), None).expect("opens");
    assert!(doc.recovery().is_some());
    assert!(doc.encryption().is_some());
}

#[test]
fn a_recovered_encrypted_file_refuses_an_incremental_save() {
    let doc = open(damaged(&fixture("enc-rc4-128.pdf")), Some(b"userpw")).expect("opens");
    let mut dirty = DirtySet::empty();
    dirty.replace(FIELD, doc.get(FIELD).expect("field").value.clone());
    assert!(matches!(
        save_incremental(&doc, &dirty, &SaveOptions::default()),
        Err(WriteError::RecoveredBaseForbidsIncremental)
    ));
}
