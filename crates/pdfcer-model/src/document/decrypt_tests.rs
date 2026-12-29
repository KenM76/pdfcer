//! Pass 971.0: a document that encrypts only its attachments (ISO 32000-1
//! §7.6.5, `/StmF` `/StrF` `/Identity`, `/EFF` a real filter) opens without
//! its password and keeps the attachment locked.

use crate::crypto::standard::PermissionBit;
use crate::crypto::test_support::{ATTACHMENT, CONTENT, Shape, attachments_only_pdf};
use crate::crypto::{StreamLocked, check_unlocked};
use crate::document::{DocError, Document, EncryptedRefusal};
use crate::filters::decode_stream;
use crate::object::{ObjId, Object};
use crate::writer::serialize::stream_data;
use crate::writer::{DirtySet, SaveOptions, WriteError, save_incremental};

const PW: &[u8] = b"pw";
const PAGE_CONTENT: ObjId = ObjId::new(4, 0);
const ATTACHED: ObjId = ObjId::new(5, 0);

fn open(shape: Shape, password: Option<&[u8]>) -> Result<Document, DocError> {
    Document::from_bytes_with_password(attachments_only_pdf(PW, shape).unwrap(), password)
}

/// The decoded bytes of `id`, or the lock that refuses them.
fn read(doc: &Document, id: ObjId) -> Result<Vec<u8>, StreamLocked> {
    let Some(Object::Stream(s)) = doc.get(id).map(|o| &o.value) else {
        panic!("{id} is not a stream");
    };
    check_unlocked(id, &s.dict)?;
    let raw = stream_data(s, doc.bytes()).expect("stream data");
    Ok(decode_stream(&s.dict, raw).expect("decodes"))
}

#[test]
fn opens_without_password_and_pages_read() {
    for shape in [Shape::EffExplicitCrypt, Shape::EffOnly] {
        let doc = open(shape, None).expect("attachments-only file opens");
        assert_eq!(read(&doc, PAGE_CONTENT).unwrap(), CONTENT, "{shape:?}");
        let enc = doc.encryption().expect("still encrypted");
        assert!(!enc.has_key());
        assert_eq!(enc.locked_streams(), &[ATTACHED], "{shape:?}");
    }
}

#[test]
fn attachment_stays_locked_with_typed_error() {
    for shape in [Shape::EffExplicitCrypt, Shape::EffOnly] {
        let doc = open(shape, None).unwrap();
        assert_eq!(
            read(&doc, ATTACHED),
            Err(StreamLocked::new(ATTACHED)),
            "{shape:?}"
        );
        // No decoder hands out the ciphertext either.
        let Some(Object::Stream(s)) = doc.get(ATTACHED).map(|o| &o.value) else {
            panic!()
        };
        assert!(decode_stream(&s.dict, stream_data(s, doc.bytes()).unwrap()).is_err());
    }
}

#[test]
fn correct_password_unlocks_the_attachment() {
    for shape in [Shape::EffExplicitCrypt, Shape::EffOnly] {
        let doc = open(shape, Some(PW)).expect("password opens");
        assert!(doc.encryption().unwrap().has_key());
        assert!(doc.encryption().unwrap().locked_streams().is_empty());
        assert_eq!(read(&doc, ATTACHED).unwrap(), ATTACHMENT, "{shape:?}");
        assert_eq!(read(&doc, PAGE_CONTENT).unwrap(), CONTENT, "{shape:?}");
    }
}

#[test]
fn wrong_password_is_still_refused() {
    let err = open(Shape::EffExplicitCrypt, Some(b"nope")).unwrap_err();
    assert!(matches!(err, DocError::PasswordRequiredR6), "{err:?}");
}

#[test]
fn encrypted_pages_are_still_refused_without_password() {
    for shape in [Shape::Everything, Shape::StreamsToo] {
        let err = open(shape, None).unwrap_err();
        assert!(
            matches!(err, DocError::PasswordRequiredR6),
            "{shape:?}: {err:?}"
        );
    }
    let doc = open(Shape::Everything, Some(PW)).unwrap();
    assert_eq!(read(&doc, PAGE_CONTENT).unwrap(), CONTENT);
}

#[test]
fn keyless_open_refuses_saving_edits_and_clearing() {
    let mut doc = open(Shape::EffOnly, None).unwrap();
    let mut dirty = DirtySet::empty();
    dirty.replace(ObjId::new(8, 0), Object::Integer(1));
    let err = save_incremental(&doc, &dirty, &SaveOptions::default()).unwrap_err();
    assert!(
        matches!(err, WriteError::EncryptionKeyUnavailable),
        "{err:?}"
    );
    assert_eq!(
        doc.encryption()
            .unwrap()
            .edit_refusal(&[PermissionBit::ModifyContents]),
        Some(EncryptedRefusal::KeyUnavailable)
    );
    assert_eq!(doc.clear_encryption(), Err(StreamLocked::new(ATTACHED)));
    assert!(
        doc.encryption().is_some(),
        "a refused clear changes nothing"
    );
}

#[test]
fn keyed_save_refuses_writing_an_embedded_file_under_the_stream_filter() {
    let doc = open(Shape::EffOnly, Some(PW)).unwrap();
    let mut dirty = DirtySet::empty();
    let value = doc.get(ATTACHED).unwrap().value.clone();
    dirty.replace(ATTACHED, value);
    let err = save_incremental(&doc, &dirty, &SaveOptions::default()).unwrap_err();
    assert!(
        matches!(err, WriteError::EmbeddedFileFilterUnsupported),
        "{err:?}"
    );
}
