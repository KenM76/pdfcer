//! A document opened without its password saves incrementally, and the save
//! leaves everything that password protects exactly as stored.

use crate::authoring::make_raw_stream;
use crate::crypto::standard::PermissionBit;
use crate::crypto::test_support::{ATTACHMENT, Algo, CONTENT, Shape, attachments_only_pdf_as};
use crate::crypto::{StreamLocked, check_unlocked};
use crate::document::{Document, EncryptedRefusal};
use crate::filters::decode_stream;
use crate::object::{Dict, Name, ObjId, Object};
use crate::span::ByteSpan;
use crate::writer::serialize::stream_data;
use crate::writer::{
    DirtySet, KeylessSave, SaveOptions, UnencryptedAttachments, WriteError, save_full,
    save_incremental,
};

const PW: &[u8] = b"pw";
const CATALOG: ObjId = ObjId::new(1, 0);
const PAGE: ObjId = ObjId::new(3, 0);
const PAGE_CONTENT: ObjId = ObjId::new(4, 0);
const ATTACHED: ObjId = ObjId::new(5, 0);
const NAME_TREE: ObjId = ObjId::new(6, 0);
const ENCRYPT: ObjId = ObjId::new(7, 0);
const NEW: ObjId = ObjId::new(8, 0);
const EDIT: &[u8] = b"BT /F1 12 Tf 72 700 Td (Edited) Tj ET";

/// Every fixture the contract is proved on: both `/V` 4 ciphers and `/V` 5,
/// with and without the attachment's own `/Crypt` filter.
fn cases() -> Vec<(Algo, Shape)> {
    let mut out = Vec::new();
    for algo in [Algo::Rc4, Algo::Aes128, Algo::Aes256] {
        for shape in [Shape::EffExplicitCrypt, Shape::EffOnly] {
            out.push((algo, shape));
        }
    }
    out
}

fn base(case: (Algo, Shape)) -> Vec<u8> {
    attachments_only_pdf_as(PW, case.1, case.0).unwrap()
}

fn open(bytes: &[u8], password: Option<&[u8]>) -> Document {
    Document::from_bytes_with_password(bytes.to_vec(), password).expect("opens")
}

fn dict_of(doc: &Document, id: ObjId) -> Dict {
    match doc.get(id).map(|o| &o.value) {
        Some(Object::Dict(d)) => d.clone(),
        other => panic!("{id} is not a dictionary: {other:?}"),
    }
}

/// The stored (still encoded, still encrypted) bytes of stream `id`.
fn raw(doc: &Document, id: ObjId) -> Vec<u8> {
    let Some(Object::Stream(s)) = doc.get(id).map(|o| &o.value) else {
        panic!("{id} is not a stream");
    };
    stream_data(s, doc.bytes()).expect("stream data").to_vec()
}

/// The decoded bytes of `id`, or the lock that refuses them.
fn read(doc: &Document, id: ObjId) -> Result<Vec<u8>, StreamLocked> {
    let Some(Object::Stream(s)) = doc.get(id).map(|o| &o.value) else {
        panic!("{id} is not a stream");
    };
    check_unlocked(id, &s.dict)?;
    Ok(decode_stream(&s.dict, stream_data(s, doc.bytes()).unwrap()).expect("decodes"))
}

/// A page edit: the page's content becomes a new stream, [`EDIT`].
fn page_edit(doc: &Document) -> DirtySet {
    let mut dirty = DirtySet::empty();
    let span = ByteSpan::new(doc.bytes().len(), EDIT.len());
    dirty.set_staging(EDIT.to_vec());
    dirty.replace(NEW, make_raw_stream(span, EDIT.len()));
    let mut page = dict_of(doc, PAGE);
    page.insert(Name::from(b"Contents"), Object::Reference(NEW));
    dirty.replace(PAGE, Object::Dict(page));
    dirty
}

/// A new embedded file stream [`NEW`] holding [`EDIT`], attached as `b.txt`.
fn new_attachment(doc: &Document, typed: bool) -> DirtySet {
    let mut dirty = DirtySet::empty();
    let span = ByteSpan::new(doc.bytes().len(), EDIT.len());
    dirty.set_staging(EDIT.to_vec());
    let mut stream = make_raw_stream(span, EDIT.len());
    if let (true, Object::Stream(s)) = (typed, &mut stream) {
        s.dict.insert(
            Name::from(b"Type"),
            Object::Name(Name::from(b"EmbeddedFile")),
        );
    }
    dirty.replace(NEW, stream);
    let mut ef = Dict::new();
    ef.insert(Name::from(b"F"), Object::Reference(NEW));
    let mut spec = Dict::new();
    spec.insert(Name::from(b"Type"), Object::Name(Name::from(b"Filespec")));
    spec.insert(Name::from(b"F"), Object::String(b"b.txt".to_vec()));
    spec.insert(Name::from(b"EF"), Object::Dict(ef));
    let mut tree = dict_of(doc, NAME_TREE);
    let Some(Object::Array(names)) = tree.get(b"Names").cloned() else {
        panic!("no /Names")
    };
    let mut names = names;
    names.push(Object::String(b"b.txt".to_vec()));
    names.push(Object::Dict(spec));
    tree.insert(Name::from(b"Names"), Object::Array(names));
    dirty.replace(NAME_TREE, Object::Dict(tree));
    dirty
}

fn first_id(doc: &Document) -> Object {
    match doc.trailer().get(b"ID") {
        Some(Object::Array(items)) => items.first().cloned().expect("ID[0]"),
        other => panic!("no /ID: {other:?}"),
    }
}

#[test]
fn a_page_edit_saves_and_the_attachment_survives_untouched() {
    for case in cases() {
        let base = base(case);
        let doc = open(&base, None);
        let (out, report) =
            save_incremental(&doc, &page_edit(&doc), &SaveOptions::default()).expect("saves");
        // §7.5.6: the earlier revision is a prefix, so the locked stream, the
        // /Encrypt dictionary and every object number are as stored.
        assert!(out.starts_with(&base), "{case:?}");
        let carried = KeylessSave {
            locked_carried: 1,
            ..KeylessSave::default()
        };
        assert_eq!(report.keyless, Some(carried), "{case:?}");

        let keyless = open(&out, None);
        let page = dict_of(&keyless, PAGE);
        assert_eq!(page.get(b"Contents"), Some(&Object::Reference(NEW)));
        assert_eq!(read(&keyless, NEW).unwrap(), EDIT, "{case:?}");
        assert_eq!(read(&keyless, PAGE_CONTENT).unwrap(), CONTENT);
        assert_eq!(keyless.encryption().unwrap().locked_streams(), &[ATTACHED]);
        assert_eq!(read(&keyless, ATTACHED), Err(StreamLocked::new(ATTACHED)));

        let before = open(&base, Some(PW));
        let keyed = open(&out, Some(PW));
        assert_eq!(read(&keyed, ATTACHED).unwrap(), ATTACHMENT, "{case:?}");
        assert_eq!(raw(&keyed, ATTACHED), raw(&before, ATTACHED), "{case:?}");
        assert_eq!(read(&keyed, NEW).unwrap(), EDIT, "{case:?}");
        assert_eq!(
            keyed.trailer().get(b"Encrypt"),
            before.trailer().get(b"Encrypt")
        );
        assert_eq!(dict_of(&keyed, ENCRYPT), dict_of(&before, ENCRYPT));
        assert_eq!(first_id(&keyed), first_id(&before), "{case:?}");
    }
}

#[test]
fn a_save_with_no_edit_appends_nothing() {
    for case in cases() {
        let base = base(case);
        let doc = open(&base, None);
        let (out, report) =
            save_incremental(&doc, &DirtySet::empty(), &SaveOptions::default()).unwrap();
        assert_eq!(out, base, "{case:?}");
        assert!(report.byte_identical);
        assert_eq!(report.keyless.map(|k| k.locked_carried), Some(1));
    }
}

#[test]
fn a_locked_stream_cannot_be_rewritten_reemitted_or_unlinked() {
    for case in cases() {
        let base = base(case);
        let doc = open(&base, None);
        let refused = |dirty: &DirtySet| {
            let err = save_incremental(&doc, dirty, &SaveOptions::default()).unwrap_err();
            assert!(
                matches!(err, WriteError::LockedStreamChanged { id } if id == ATTACHED),
                "{case:?}: {err:?}"
            );
        };
        let mut dirty = DirtySet::empty();
        dirty.replace(ATTACHED, doc.get(ATTACHED).unwrap().value.clone());
        refused(&dirty);
        refused(&DirtySet::identity_reemission([ATTACHED]));
        // Referenced, but no longer as an embedded file: a reader would
        // route it away from /EFF.
        let mut dirty = DirtySet::empty();
        let mut tree = dict_of(&doc, NAME_TREE);
        tree.insert(Name::from(b"Names"), Object::Array(Vec::new()));
        dirty.replace(NAME_TREE, Object::Dict(tree));
        let mut catalog = dict_of(&doc, CATALOG);
        catalog.insert(Name::from(b"Kept"), Object::Reference(ATTACHED));
        dirty.replace(CATALOG, Object::Dict(catalog));
        refused(&dirty);
    }
}

#[test]
fn the_encryption_dictionary_and_first_id_cannot_change() {
    let base = base((Algo::Aes128, Shape::EffOnly));
    let doc = open(&base, None);
    let refused = |dirty: &DirtySet| {
        let err = save_incremental(&doc, dirty, &SaveOptions::default()).unwrap_err();
        assert!(
            matches!(err, WriteError::EncryptionKeyUnavailable),
            "{err:?}"
        );
    };
    let mut dirty = DirtySet::empty();
    dirty.replace(ENCRYPT, Object::Dict(Dict::new()));
    refused(&dirty);
    let mut dirty = page_edit(&doc);
    dirty.remove_trailer_key(Name::from(b"Encrypt"));
    refused(&dirty);
    let mut dirty = page_edit(&doc);
    let id = Object::String(vec![1; 16]);
    dirty.patch_trailer(Name::from(b"ID"), Object::Array(vec![id.clone(), id]));
    refused(&dirty);
    // A stored plaintext stream cannot become an embedded file: /EFF would
    // claim bytes that were never encrypted.
    let mut dirty = DirtySet::empty();
    let mut catalog = dict_of(&doc, CATALOG);
    let mut ef = Dict::new();
    ef.insert(Name::from(b"F"), Object::Reference(PAGE_CONTENT));
    catalog.insert(Name::from(b"EF"), Object::Dict(ef));
    dirty.replace(CATALOG, Object::Dict(catalog));
    refused(&dirty);
}

#[test]
fn a_new_attachment_is_stored_in_the_clear_and_reported_unless_refused() {
    assert_eq!(
        UnencryptedAttachments::default(),
        UnencryptedAttachments::Allow
    );
    for case in cases() {
        for typed in [true, false] {
            let base = base(case);
            let mut doc = open(&base, None);
            let dirty = new_attachment(&doc, typed);
            doc.set_unencrypted_attachments(UnencryptedAttachments::Refuse);
            assert!(doc.encryption().unwrap().refuses_new_attachment());
            let err = save_incremental(&doc, &dirty, &SaveOptions::default()).unwrap_err();
            assert!(
                matches!(err, WriteError::AttachmentKeyUnavailable { id } if id == NEW),
                "{case:?}: {err:?}"
            );
            // A fresh open carries the default policy.
            let doc = open(&base, None);
            let (out, report) =
                save_incremental(&doc, &dirty, &SaveOptions::default()).expect("saves");
            assert!(out.starts_with(&base));
            let keyless = report.keyless.expect("a keyless save");
            assert_eq!(keyless.unencrypted_attachments, vec![NEW], "{case:?}");
            assert_eq!(keyless.locked_carried, 1);

            // §7.4.10 / §7.6.5: its own /Identity crypt filter, first in
            // /Filter, exempts the stream from /EFF for every reader.
            let appended = String::from_utf8_lossy(&out[base.len()..]).into_owned();
            assert!(appended.contains("/Filter [/Crypt]"), "{appended}");
            assert!(appended.contains("/Name /Identity"), "{appended}");

            let reopened = open(&out, None);
            assert_eq!(reopened.encryption().unwrap().locked_streams(), &[ATTACHED]);
            assert_eq!(read(&reopened, NEW).unwrap(), EDIT, "{case:?}");
            let keyed = open(&out, Some(PW));
            assert_eq!(read(&keyed, NEW).unwrap(), EDIT, "{case:?}");
            assert_eq!(read(&keyed, ATTACHED).unwrap(), ATTACHMENT, "{case:?}");
        }
    }
}

#[test]
fn a_locked_attachment_can_be_deleted_and_the_save_says_so() {
    for case in cases() {
        let base = base(case);
        let doc = open(&base, None);
        // Deleted outright, or merely left unreferenced.
        for delete in [true, false] {
            let mut dirty = DirtySet::empty();
            if delete {
                dirty.delete(ATTACHED);
            }
            let mut tree = dict_of(&doc, NAME_TREE);
            tree.insert(Name::from(b"Names"), Object::Array(Vec::new()));
            dirty.replace(NAME_TREE, Object::Dict(tree));
            let (out, report) = save_incremental(&doc, &dirty, &SaveOptions::default()).unwrap();
            assert!(out.starts_with(&base));
            let keyless = report.keyless.expect("a keyless save");
            assert_eq!((keyless.locked_carried, keyless.locked_removed), (0, 1));
            let reopened = open(&out, None);
            assert_eq!(reopened.get(ATTACHED).is_none(), delete, "{case:?}");
            assert_eq!(read(&reopened, PAGE_CONTENT).unwrap(), CONTENT);
        }
    }
}

#[test]
fn a_full_rewrite_and_a_security_change_stay_refused() {
    for case in cases() {
        let mut doc = open(&base(case), None);
        let err = save_full(&doc, &page_edit(&doc), &SaveOptions::default()).unwrap_err();
        assert!(
            matches!(err, WriteError::KeylessFullRewriteRefused),
            "{case:?}: {err:?}"
        );
        assert_eq!(doc.clear_encryption(), Err(StreamLocked::new(ATTACHED)));
        assert!(doc.encryption().is_some());
    }
}

#[test]
fn a_keyless_open_is_held_to_the_declared_permissions() {
    // The fixture's /P grants printing, content changes, annotating and
    // assembly; copying is not among them.
    let doc = open(&base((Algo::Aes256, Shape::EffOnly)), None);
    let enc = doc.encryption().unwrap();
    assert_eq!(enc.edit_refusal(&[PermissionBit::ModifyContents]), None);
    assert_eq!(
        enc.edit_refusal(&[PermissionBit::Copy]),
        Some(EncryptedRefusal::PermissionDenied)
    );
    assert!(enc.grants(PermissionBit::Print));
    assert!(!enc.grants(PermissionBit::Copy));
    assert_eq!(enc.refusal_cause(), EncryptedRefusal::PermissionDenied);
    assert_eq!(enc.unencrypted_attachments(), UnencryptedAttachments::Allow);
    assert!(!enc.refuses_new_attachment());
    // RC4 is no obstacle to a save that writes no ciphertext.
    let doc = open(&base((Algo::Rc4, Shape::EffOnly)), None);
    let enc = doc.encryption().unwrap();
    assert_eq!(enc.edit_refusal(&[PermissionBit::ModifyContents]), None);
}
