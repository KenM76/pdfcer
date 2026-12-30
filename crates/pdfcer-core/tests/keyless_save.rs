//! A document encrypted only for its attachments (ISO 32000-1 §7.6.5 `/EFF`)
//! and opened without the password is edited and saved through a session:
//! what the password protects is carried untouched, and every edit that
//! would need the password is refused by name.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_attach::verbs::AttachmentKeyRefusal;
use pdfcer_attach::{extract_attachment, list_attachments};
use pdfcer_core::edit::{EditError, EditSession};
use pdfcer_model::crypto::test_support::{ATTACHMENT, Algo, Shape, attachments_only_pdf_as};
use pdfcer_model::document::Document;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::writer::{SaveOptions, UnencryptedAttachments, WriteError};
use pdfcer_redact::RedactError;

const PW: &[u8] = b"pw";
const NEW: &[u8] = b"a new attachment";
const PAGE: ObjId = ObjId::new(3, 0);
const ICON: pdfcer_model::page_tree::Rect = pdfcer_model::page_tree::Rect {
    llx: 10.0,
    lly: 10.0,
    urx: 30.0,
    ury: 30.0,
};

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

fn rotation(doc: &Document) -> Option<i64> {
    match doc.get(PAGE).map(|o| &o.value) {
        Some(Object::Dict(d)) => match d.get(b"Rotate") {
            Some(Object::Integer(n)) => Some(*n),
            _ => None,
        },
        _ => None,
    }
}

/// Every attachment `doc` can read, by name.
fn readable(doc: &Document) -> Vec<(String, Vec<u8>)> {
    list_attachments(doc)
        .iter()
        .filter(|a| !a.locked)
        .map(|a| {
            let got = extract_attachment(&doc.view(), a).expect("extracts");
            (a.name.clone(), got.data)
        })
        .collect()
}

#[test]
fn a_page_edit_saves_without_the_password_and_the_attachment_still_decrypts() {
    for case in cases() {
        let base = base(case);
        let mut session = EditSession::new(open(&base, None));
        session
            .page_ops_mut()
            .rotate_page_by(0, 90)
            .expect("rotates");
        let (out, report) = session
            .to_incremental_bytes(&SaveOptions::identity())
            .expect("saves");
        assert!(out.starts_with(&base), "{case:?}");
        assert_eq!(report.keyless.map(|k| k.locked_carried), Some(1));

        let keyless = open(&out, None);
        assert_eq!(rotation(&keyless), Some(90), "{case:?}");
        assert!(list_attachments(&keyless)[0].locked, "{case:?}");
        let keyed = open(&out, Some(PW));
        assert_eq!(rotation(&keyed), Some(90), "{case:?}");
        assert_eq!(
            readable(&keyed),
            vec![("a.txt".to_owned(), ATTACHMENT.to_vec())],
            "{case:?}"
        );
    }
}

/// A file-attachment annotation spec embedding [`NEW`] as `b.txt`.
fn pinned() -> pdfcer_forms::annot_author::FileAttachmentSpec {
    pdfcer_forms::annot_author::FileAttachmentSpec::new(ICON, "b.txt", NEW.to_vec())
}

/// A screen annotation spec embedding [`NEW`] as `b.mp4`.
fn screen() -> pdfcer_forms::annot_author::ScreenSpec {
    pdfcer_forms::annot_author::ScreenSpec::new(ICON, "b.mp4", "video/mp4", NEW.to_vec())
}

/// Embed a new file through verb `which`: 0 the name tree, 1 a
/// file-attachment annotation, 2 a screen annotation.
fn embed(session: &mut EditSession, which: usize) -> Result<ObjId, EditError> {
    let options = pdfcer_core::edit::MarkupOptions::default();
    match which {
        0 => session.attachments_mut().attach_file("b.txt", NEW, None),
        1 => session
            .annotations_mut()
            .add_file_attachment_annotation(0, &pinned(), &options),
        _ => session
            .annotations_mut()
            .add_screen_annotation(0, &screen(), &options),
    }
}

#[test]
fn a_new_attachment_is_stored_unencrypted_by_default_and_the_save_names_it() {
    for case in cases() {
        for which in 0..3 {
            let base = base(case);
            let mut session = EditSession::new(open(&base, None));
            embed(&mut session, which).expect("embeds");
            let (out, report) = session
                .to_incremental_bytes(&SaveOptions::identity())
                .expect("saves");
            let keyless = report.keyless.expect("a keyless save");
            assert_eq!(keyless.unencrypted_attachments.len(), 1, "{case:?} {which}");
            assert_eq!(keyless.locked_carried, 1, "{case:?} {which}");
            // The base is a byte prefix: the locked stream, /Encrypt and
            // ID[0] are as stored.
            assert!(out.starts_with(&base), "{case:?} {which}");
            let appended = String::from_utf8_lossy(&out[base.len()..]).into_owned();
            assert!(appended.contains("/Name /Identity"), "{case:?} {which}");

            let reopened = open(&out, None);
            let locked = reopened.encryption().unwrap().locked_streams().len();
            assert_eq!(locked, 1, "{case:?} {which}");
            let new = keyless.unencrypted_attachments[0];
            assert!(
                matches!(reopened.get(new).map(|o| &o.value), Some(Object::Stream(_))),
                "{case:?} {which}"
            );
            // A screen's clip is not listed as an attachment.
            if which < 2 {
                assert_eq!(
                    readable(&reopened),
                    vec![("b.txt".to_owned(), NEW.to_vec())],
                    "{case:?} {which}"
                );
            }
            let keyed = readable(&open(&out, Some(PW)));
            assert!(
                keyed.contains(&("a.txt".to_owned(), ATTACHMENT.to_vec())),
                "{case:?} {which}"
            );
        }
    }
}

#[test]
fn a_session_that_refuses_unencrypted_attachments_refuses_every_embedding_verb() {
    for case in cases() {
        for which in 0..3 {
            let mut session = EditSession::new(open(&base(case), None));
            session
                .attachments_mut()
                .set_unencrypted_attachments(UnencryptedAttachments::Refuse);
            let err = embed(&mut session, which).unwrap_err();
            assert!(
                matches!(
                    err,
                    EditError::AttachmentKey(AttachmentKeyRefusal::NewAttachment)
                ),
                "{case:?} {which}: {err:?}"
            );
            assert!(
                session.revision().dirty_set().is_empty(),
                "{case:?} {which}"
            );

            session
                .attachments_mut()
                .set_unencrypted_attachments(UnencryptedAttachments::Allow);
            embed(&mut session, which).expect("embeds once allowed");
        }
    }
}

#[test]
fn a_locked_attachment_cannot_be_copied_or_cut_but_can_be_detached() {
    for case in cases() {
        let base = base(case);
        let mut session = EditSession::new(open(&base, None));
        let key = list_attachments(&session.graph())[0].name_bytes.clone();
        let locked = EditError::AttachmentKey(AttachmentKeyRefusal::Locked);
        let err = session.attachments().copy_attachment(&key).unwrap_err();
        assert_eq!(err.to_string(), locked.to_string(), "{case:?}");
        let err = session.attachments_mut().cut_attachment(&key).unwrap_err();
        assert!(
            matches!(err, EditError::AttachmentKey(AttachmentKeyRefusal::Locked)),
            "{case:?}: {err:?}"
        );
        assert_eq!(list_attachments(&session.graph()).len(), 1, "{case:?}");

        session
            .attachments_mut()
            .detach_file(&key)
            .expect("detaches");
        let (out, report) = session
            .to_incremental_bytes(&SaveOptions::identity())
            .expect("saves");
        let keyless = report.keyless.expect("a keyless save");
        assert_eq!(
            (keyless.locked_carried, keyless.locked_removed),
            (0, 1),
            "{case:?}"
        );
        assert!(out.starts_with(&base), "{case:?}");
        assert!(list_attachments(&open(&out, None)).is_empty(), "{case:?}");
        assert!(
            list_attachments(&open(&out, Some(PW))).is_empty(),
            "{case:?}"
        );
    }
}

#[test]
fn redaction_and_a_full_rewrite_stay_refused_without_the_password() {
    for case in cases() {
        let mut session = EditSession::new(open(&base(case), None));
        assert!(
            matches!(
                session.to_full_bytes(&SaveOptions::default()),
                Err(WriteError::KeylessFullRewriteRefused)
            ),
            "{case:?}"
        );
        let spec = pdfcer_forms::annot_author::RedactSpec {
            quads: vec![pdfcer_forms::annot_author::Quad {
                ul: (60.0, 735.0),
                ur: (200.0, 735.0),
                ll: (60.0, 710.0),
                lr: (200.0, 710.0),
            }],
            fill: None,
            overlay_text: None,
            quadding: pdfcer_fonts::vartext::Quadding::default(),
        };
        session
            .redaction_mut()
            .add_redaction(0, &spec)
            .expect("marks");
        let err = session
            .redaction()
            .save_applying_redaction(&SaveOptions::default())
            .unwrap_err();
        assert!(
            matches!(
                err,
                RedactError::Write(WriteError::KeylessFullRewriteRefused)
            ),
            "{case:?}: {err:?}"
        );
        let err = session.redaction_mut().apply_redactions().unwrap_err();
        assert!(
            matches!(
                err,
                RedactError::Write(WriteError::KeylessFullRewriteRefused)
            ),
            "{case:?}: {err:?}"
        );
        // Nor is it staged for a later, appended save: redaction is never
        // downgraded to an incremental update.
        let err = session
            .redaction_mut()
            .apply_redactions_deferred()
            .unwrap_err();
        assert!(
            matches!(
                err,
                RedactError::Write(WriteError::KeylessFullRewriteRefused)
            ),
            "{case:?}: {err:?}"
        );
        assert!(!session.redaction().has_pending_redaction(), "{case:?}");
        assert!(!session.redaction().has_applied_redaction(), "{case:?}");
    }
}

#[test]
fn printing_is_held_to_the_declared_permissions() {
    let doc = open(&base((Algo::Aes256, Shape::EffOnly)), None);
    // The fixture grants low-quality printing only; no password was given,
    // so nothing lifts that (ISO 32000-1 §7.6.3.2, Table 22).
    assert!(matches!(
        pdfcer_core::edit::check_print_permission(&doc),
        Err(pdfcer_core::edit::PrintReadyError::LowQualityPrintingOnly)
    ));
}
