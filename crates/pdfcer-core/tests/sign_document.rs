//! `Pass 10.8` + `Pass 10.9` — signing a document end to end, and proving
//! it with TWO independent verifiers.
//!
//! - **pdfcer's own** (`signature_verify`): a separate implementation of the
//!   arithmetic (decision 129) reading the file the way any other reader
//!   would — `/ByteRange`, `/Contents`, the CMS, the `0x31` retag.
//! - **OpenSSL** (`openssl cms -verify`): a third party's CMS parser and
//!   verifier, fed the exact `/ByteRange` spans as detached content. This is
//!   the check a home-grown DER writer most needs — X.690 §11.6 `SET OF`
//!   ordering and the `signing-certificate-v2` shape are judged by strangers.
//!
//! Plus the invariant that makes signing worth having: **a second signature
//! appends after the first and the first still verifies**, byte for byte.

// The whole file needs the `signing` feature (default on); a
// `--no-default-features` build compiles it to nothing rather than failing.
#![cfg(feature = "signing")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};

use pdfcer_core::edit::EditSession;
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph as _;
use pdfcer_model::object::Object;
use pdfcer_model::writer::SaveOptions;
use pdfcer_sign::sign::apply::{SignApplyError, SignRequest};
use pdfcer_sign::sign::cms_build::SubFilter;
use pdfcer_sign::sign::pkcs12::Pkcs12Signer;
use pdfcer_sign::sign::{SignatureAlgorithm, Signer};
use pdfcer_sign::signature_verify::{Integrity, verify_all};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/synthetic")
}

fn pfx(name: &str) -> Pkcs12Signer {
    let bytes = std::fs::read(fixtures().join("signing").join(name)).unwrap();
    Pkcs12Signer::from_der(&bytes, "pdfcer").unwrap()
}

fn session(rel: &str) -> EditSession {
    EditSession::new(Document::load(&fixtures().join(rel)).unwrap())
}

const T0: &str = "D:20260905120000Z";

/// Sign `hello.pdf` with `signer`, return the bytes and report.
fn sign_hello(
    signer: &dyn Signer,
    request: &SignRequest,
) -> (Vec<u8>, pdfcer_sign::sign::apply::SignReport) {
    let mut s = session("hello.pdf");
    s.signing_mut()
        .sign(signer, request, &SaveOptions::identity())
        .expect("sign")
}

/// The signature's DER `/Contents`, with the zero padding removed (the outer
/// SEQUENCE's own length says where the blob ends), and the two `/ByteRange`
/// spans concatenated — what an external verifier needs.
fn cms_and_content(bytes: &[u8], field_name: &str) -> (Vec<u8>, Vec<u8>) {
    let doc = Document::from_bytes(bytes.to_vec()).unwrap();
    let v = verify_all(&doc.view(), bytes)
        .into_iter()
        .find(|v| v.field_name.as_deref() == Some(field_name))
        .expect("verdict for the field");
    let ranges = &v.coverage.ranges;
    let mut content = Vec::new();
    for (start, len) in ranges {
        let (s, l) = (*start as usize, *len as usize);
        content.extend_from_slice(&bytes[s..s + l]);
    }
    // /Contents: find the sig dict through the AcroForm field.
    let form = pdfcer_forms::forms::parse_acroform(&doc.view()).unwrap();
    let field = form
        .fields
        .iter()
        .find(|f| f.fully_qualified_name == field_name)
        .unwrap();
    let sig_dict = doc
        .view()
        .resolve(&Object::Reference(field.id))
        .as_dict()
        .and_then(|d| d.get(b"V").cloned())
        .map(|v| doc.view().resolve(&v).clone())
        .unwrap();
    let contents = match sig_dict.as_dict().and_then(|d| d.get(b"Contents")) {
        Some(Object::String(s)) => s.clone(),
        other => panic!("no /Contents: {other:?}"),
    };
    // Trim the hex-zero padding: the DER ContentInfo's outer length.
    let (tlv_len, hdr) = der_outer_len(&contents);
    (contents[..hdr + tlv_len].to_vec(), content)
}

fn der_outer_len(der: &[u8]) -> (usize, usize) {
    assert_eq!(der[0], 0x30);
    let first = der[1] as usize;
    if first < 0x80 {
        (first, 2)
    } else {
        let n = first & 0x7F;
        let mut len = 0usize;
        for i in 0..n {
            len = (len << 8) | der[2 + i] as usize;
        }
        (len, 2 + n)
    }
}

fn openssl_verifies(cms_der: &[u8], content: &[u8], cert_der: &[u8]) -> Result<(), String> {
    // One directory PER CALL: the tests in this file run in parallel threads
    // of one process, so a pid-keyed directory made two of them overwrite
    // each other's `sig.der`/`content.bin` mid-verify — an intermittent
    // "verification failure" that was the harness, not the signature.
    static CALL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = CALL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "pdfcer-sign-oracle-{}-{n}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let sig = dir.join("sig.der");
    let data = dir.join("content.bin");
    std::fs::write(&sig, cms_der).unwrap();
    std::fs::write(&data, content).unwrap();
    // -noverify: check the SIGNATURE and digest, not the (self-signed, untrusted)
    // chain — this test is about the bytes pdfcer wrote, not about trust. The
    // signer certificate comes from the SignedData itself (PAdES a), which is
    // also what proves pdfcer embedded it; `cert_der` is kept for the message.
    let _ = cert_der;
    let out = std::process::Command::new("openssl")
        .args(["cms", "-verify", "-noverify", "-binary", "-inform", "DER"])
        .arg("-in")
        .arg(&sig)
        .arg("-content")
        .arg(&data)
        .arg("-out")
        .arg(dir.join("out.bin"))
        .output()
        .map_err(|e| format!("openssl not runnable: {e} — the oracle needs OpenSSL on PATH"))?;
    let _ = std::fs::remove_dir_all(&dir);
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).into_owned())
    }
}

fn verified(bytes: &[u8], field: &str) -> pdfcer_sign::signature_verify::SignatureVerdict {
    let doc = Document::from_bytes(bytes.to_vec()).unwrap();
    verify_all(&doc.view(), bytes)
        .into_iter()
        .find(|v| v.field_name.as_deref() == Some(field))
        .expect("the field's verdict")
}

// ---------------------------------------------------------------------------

#[test]
fn rsa_pkcs1_signs_hello_and_both_verifiers_accept_it() {
    let signer = pfx("rsa2048-modern.pfx");
    let (bytes, report) = sign_hello(&signer, &SignRequest::at(T0));
    assert_eq!(report.field_name, "Signature1");
    assert_eq!(report.algorithm, SignatureAlgorithm::RsaPkcs1v15Sha256);
    assert_eq!(report.sub_filter, SubFilter::EtsiCadesDetached);
    assert_eq!(report.pades_level, "B-B");
    assert!(report.self_verified);
    assert_eq!(report.prior_signatures, 0);
    assert_eq!(report.certificates, 1);
    assert!(
        report
            .signer_subject
            .contains("pdfcer synthetic RSA signer"),
        "{}",
        report.signer_subject
    );
    assert!(
        report.cms_bytes < report.reserved_bytes,
        "{} < {}",
        report.cms_bytes,
        report.reserved_bytes
    );
    assert_eq!(
        report.byte_range[2] + report.byte_range[3],
        bytes.len() as u64,
        "ByteRange reaches EOF"
    );

    // The original file is an untouched prefix — incremental update.
    let original = std::fs::read(fixtures().join("hello.pdf")).unwrap();
    assert_eq!(
        &bytes[..original.len()],
        &original[..],
        "the base file is byte-identical"
    );

    let v = verified(&bytes, "Signature1");
    assert!(
        matches!(v.integrity, Integrity::Verified { .. }),
        "{:?}",
        v.integrity
    );
    assert!(v.coverage.covers_to_eof());
    assert_eq!(v.sub_filter.as_deref(), Some("ETSI.CAdES.detached"));
    assert_eq!(
        v.date.as_deref(),
        Some(T0),
        "/M is the verdict's `date`; PAdES writes no CMS signing-time"
    );
    assert_eq!(v.signing_time, None, "no CMS signing-time attribute (PC-3)");

    let (cms, content) = cms_and_content(&bytes, "Signature1");
    assert_eq!(cms.len(), report.cms_bytes);
    openssl_verifies(&cms, &content, &signer.certificate_chain()[0])
        .expect("OpenSSL accepts the CMS");
}

/// The verdict carries where the signer's certificate says revocation can be
/// checked — read from the CMS, never fetched.
#[test]
fn a_verdict_names_the_signers_revocation_locations() {
    let (bytes, _) = sign_hello(&pfx("revocation-ecp256-modern.pfx"), &SignRequest::at(T0));
    let v = verified(&bytes, "Signature1");
    assert!(
        matches!(v.integrity, Integrity::Verified { .. }),
        "{:?}",
        v.integrity
    );
    // Named through `signature`, beside `SignatureVerdict` — the path a
    // consumer reaches for.
    let sources: &[pdfcer_sign::signature::RevocationSources] = &v.revocation_sources;
    let [source] = sources else {
        panic!("one certificate, one source: {:?}", v.revocation_sources);
    };
    assert!(
        source.subject.contains("pdfcer revocation signer"),
        "{}",
        source.subject
    );
    assert_eq!(source.ocsp, ["http://ocsp.example.invalid/"]);
    assert_eq!(source.ca_issuers, ["http://ca.example.invalid/issuer.cer"]);
    assert_eq!(
        source.crl,
        [
            "http://crl.example.invalid/a.crl",
            "ldap://ldap.example.invalid/cn=CA?certificateRevocationList",
        ]
    );
    assert_eq!(source.unreadable, 1, "the directoryName distribution point");

    let (bytes, _) = sign_hello(&pfx("rsa2048-modern.pfx"), &SignRequest::at(T0));
    assert!(verified(&bytes, "Signature1").revocation_sources.is_empty());
}

#[test]
fn rsa_pss_and_ecdsa_also_round_trip_through_both_verifiers() {
    let rsa = pfx("rsa2048-modern.pfx");
    let ec = pfx("ecp256-modern.pfx");
    for (signer, alg) in [
        (&rsa as &dyn Signer, Some(SignatureAlgorithm::RsaPssSha256)),
        (&ec as &dyn Signer, None),
    ] {
        let mut req = SignRequest::at(T0);
        req.algorithm = alg;
        req.sub_filter = SubFilter::AdbePkcs7Detached;
        req.reason = Some("round trip".to_owned());
        req.location = Some("the test suite".to_owned());
        let (bytes, report) = sign_hello(signer, &req);
        let v = verified(&bytes, "Signature1");
        assert!(
            matches!(v.integrity, Integrity::Verified { .. }),
            "{:?}: {:?}",
            report.algorithm,
            v.integrity
        );
        assert_eq!(v.sub_filter.as_deref(), Some("adbe.pkcs7.detached"));
        assert_eq!(v.reason.as_deref(), Some("round trip"));
        assert_eq!(v.location.as_deref(), Some("the test suite"));
        let (cms, content) = cms_and_content(&bytes, "Signature1");
        openssl_verifies(&cms, &content, &signer.certificate_chain()[0])
            .unwrap_or_else(|e| panic!("{:?}: OpenSSL rejected the CMS: {e}", report.algorithm));
    }
    // ECDSA picked its own default.
    let (_, report) = sign_hello(&ec, &SignRequest::at(T0));
    assert_eq!(report.algorithm, SignatureAlgorithm::EcdsaP256Sha256);
}

#[test]
fn a_second_signature_appends_and_the_first_still_verifies() {
    let rsa = pfx("rsa2048-modern.pfx");
    let ec = pfx("ecp256-modern.pfx");
    let (first, r1) = sign_hello(&rsa, &SignRequest::at(T0));

    let mut s2 = EditSession::new(Document::from_bytes(first.clone()).unwrap());
    let (second, r2) = s2
        .signing_mut()
        .sign(
            &ec,
            &SignRequest::at("D:20260905130000Z"),
            &SaveOptions::identity(),
        )
        .unwrap();
    assert_eq!(r2.field_name, "Signature2", "the name does not collide");
    assert_eq!(r2.prior_signatures, 1);
    assert_eq!(
        &second[..first.len()],
        &first[..],
        "the first signed file is an untouched prefix"
    );

    let doc = Document::from_bytes(second.clone()).unwrap();
    let verdicts = verify_all(&doc.view(), &second);
    assert_eq!(verdicts.len(), 2);
    for v in &verdicts {
        assert!(
            matches!(v.integrity, Integrity::Verified { .. }),
            "{:?}: {:?}",
            v.field_name,
            v.integrity
        );
    }
    let v1 = verdicts
        .iter()
        .find(|v| v.field_name.as_deref() == Some("Signature1"))
        .unwrap();
    let v2 = verdicts
        .iter()
        .find(|v| v.field_name.as_deref() == Some("Signature2"))
        .unwrap();
    assert!(
        !v1.coverage.covers_to_eof(),
        "the first signature covers only its own revision now"
    );
    assert!(v2.coverage.covers_to_eof());
    assert_eq!(v1.coverage.file_len, v2.coverage.file_len);
    let _ = r1;
}

#[test]
fn refusals_are_named_and_write_nothing() {
    let rsa = pfx("rsa2048-modern.pfx");
    let mut s = session("hello.pdf");
    let depth = s.history().undo_depth();
    let err = s
        .signing_mut()
        .sign(
            &rsa,
            &SignRequest::at("2026-09-05"),
            &SaveOptions::identity(),
        )
        .expect_err("not a PDF date");
    assert!(
        matches!(err, SignApplyError::SigningTimeNotPdfDate { .. }),
        "{err:?}"
    );
    assert_eq!(s.history().undo_depth(), depth, "a refusal stages nothing");

    // A too-small reservation is refused by name with both numbers, and the
    // staged command is the only trace (the bytes are not returned).
    let mut req = SignRequest::at(T0);
    req.reserve = 64;
    let err = s
        .signing_mut()
        .sign(&rsa, &req, &SaveOptions::identity())
        .expect_err("64 bytes cannot hold an RSA-2048 CMS");
    assert!(
        matches!(
            err,
            SignApplyError::ReservationTooSmall { reserved: 64, .. }
        ),
        "{err:?}"
    );

    // Field-name collision with a SIGNED field: since `Pass 10.13` an
    // existing name is resolved (an empty /Sig field would be signed into);
    // a field that already carries a signature is refused as such.
    let (first, _) = sign_hello(&rsa, &SignRequest::at(T0));
    let mut s2 = EditSession::new(Document::from_bytes(first).unwrap());
    let mut req = SignRequest::at(T0);
    req.field_name = Some("Signature1".to_owned());
    let err = s2
        .signing_mut()
        .sign(&rsa, &req, &SaveOptions::identity())
        .expect_err("taken");
    assert!(
        matches!(err, SignApplyError::FieldAlreadySigned { .. }),
        "{err:?}"
    );

    // Page out of range for a visible signature.
    let mut req = SignRequest::at(T0);
    req.visible = Some((
        7,
        pdfcer_model::page_tree::Rect {
            llx: 10.0,
            lly: 10.0,
            urx: 200.0,
            ury: 60.0,
        },
    ));
    let mut s3 = session("hello.pdf");
    let err = s3
        .signing_mut()
        .sign(&rsa, &req, &SaveOptions::identity())
        .expect_err("no page 8");
    assert!(
        matches!(err, SignApplyError::PageOutOfRange { page: 7, .. }),
        "{err:?}"
    );
}

#[test]
fn a_visible_signature_gets_a_widget_with_a_rect_and_an_appearance() {
    let rsa = pfx("rsa2048-modern.pfx");
    let mut req = SignRequest::at(T0);
    req.visible = Some((
        0,
        pdfcer_model::page_tree::Rect {
            llx: 100.0,
            lly: 100.0,
            urx: 300.0,
            ury: 160.0,
        },
    ));
    req.name = Some("Ken".to_owned());
    let (bytes, report) = sign_hello(&rsa, &req);
    let v = verified(&bytes, "Signature1");
    assert!(
        matches!(v.integrity, Integrity::Verified { .. }),
        "{:?}",
        v.integrity
    );
    assert_eq!(v.name.as_deref(), Some("Ken"));
    let doc = Document::from_bytes(bytes).unwrap();
    let slots = pdfcer_model::page_tree::page_slots(&doc.view()).unwrap();
    let annots = pdfcer_annot::annot::page_annotations(&doc.view(), slots[0].id);
    let widget = annots
        .iter()
        .find(|a| a.subtype == b"Widget")
        .expect("the signature widget is on page 1");
    let r = widget.rect.unwrap();
    assert_eq!((r.llx, r.lly, r.urx, r.ury), (100.0, 100.0, 300.0, 160.0));
    assert!(
        matches!(
            widget.appearance,
            pdfcer_annot::annot::Appearance::Normal { .. }
        ),
        "a visible signature has an /AP: {:?}",
        widget.appearance
    );
    assert_eq!(report.field_name, "Signature1");
}

/// An AES-encrypted document opened with the owner password signs by an
/// incremental append under its own key; the signature's `/Contents` is
/// written in clear (ISO 32000-2 §7.6.2) and verifies after a user reopen.
/// Decision 190: an RC4 document refuses an edit by default; opted in, it
/// signs under its own RC4 handler, a later edit appends, and the signature
/// still verifies.
#[test]
fn an_opted_in_rc4_document_signs_and_a_later_edit_keeps_the_signature() {
    use pdfcer_model::writer::Rc4Append;
    let text = || pdfcer_core::text_edit::AddTextRequest::new(0, (72.0, 72.0), "later");
    for name in ["enc-rc4-128.pdf", "enc-rc4-128-v4.pdf"] {
        let original = std::fs::read(fixtures().join("encryption").join(name)).unwrap();
        let open =
            |b: &[u8]| Document::from_bytes_with_password(b.to_vec(), Some(b"ownerpw")).unwrap();
        let mut refused = EditSession::new(open(&original));
        assert!(
            refused.text_mut().add_text(&text()).is_err(),
            "{name}: refused by default"
        );

        let mut s = EditSession::new(open(&original));
        s.output_mut().set_rc4_append(Rc4Append::Preserve);
        let (signed, report) = s
            .signing_mut()
            .sign(
                &pfx("rsa2048-modern.pfx"),
                &SignRequest::at(T0),
                &SaveOptions::identity(),
            )
            .expect("signs");
        assert!(report.self_verified, "{name}");
        assert_eq!(&signed[..original.len()], &original[..], "{name}: appends");

        let mut s = EditSession::new(open(&signed));
        s.output_mut().set_rc4_append(Rc4Append::Preserve);
        s.text_mut().add_text(&text()).expect("opted in");
        let (edited, save) = s.to_incremental_bytes(&SaveOptions::default()).unwrap();
        assert!(save.rc4_keystream_reused.is_some(), "{name}: disclosed");
        assert_eq!(&edited[..signed.len()], &signed[..], "{name}: appends");
        let doc = open(&edited);
        assert!(doc.encryption().unwrap().uses_rc4(), "{name}: still RC4");
        let v = verify_all(&doc.view(), &edited)
            .into_iter()
            .find(|v| v.field_name.as_deref() == Some("Signature1"))
            .expect("verdict after the edit");
        assert!(
            matches!(v.integrity, Integrity::Verified { .. }),
            "{name}: {:?}",
            v.integrity
        );
    }
}

#[test]
fn an_owner_opened_aes_document_signs_and_verifies() {
    for name in ["enc-aes-128.pdf", "enc-aes-256-r6.pdf"] {
        let original = std::fs::read(fixtures().join("encryption").join(name)).unwrap();
        let doc = Document::from_bytes_with_password(original.clone(), Some(b"ownerpw")).unwrap();
        let signer = pfx("rsa2048-modern.pfx");
        let (bytes, report) = EditSession::new(doc)
            .signing_mut()
            .sign(&signer, &SignRequest::at(T0), &SaveOptions::identity())
            .expect("signs");
        assert!(report.self_verified, "{name}");
        assert_eq!(&bytes[..original.len()], &original[..], "{name}: appends");
        let reopened = Document::from_bytes_with_password(bytes.clone(), Some(b"userpw")).unwrap();
        assert!(reopened.encryption().is_some(), "{name}: still encrypted");
        let v = verify_all(&reopened.view(), &bytes)
            .into_iter()
            .find(|v| v.field_name.as_deref() == Some("Signature1"))
            .expect("verdict");
        assert!(
            matches!(v.integrity, Integrity::Verified { .. }),
            "{name}: {:?}",
            v.integrity
        );
        assert!(v.coverage.covers_to_eof(), "{name}");

        // A later user-password edit appends; the signed revision stays intact.
        let mut s = EditSession::new(reopened);
        s.text_mut()
            .add_text(&pdfcer_core::text_edit::AddTextRequest::new(
                0,
                (72.0, 72.0),
                "later",
            ))
            .expect("the user password grants modification");
        let (edited, _) = s.to_incremental_bytes(&SaveOptions::default()).unwrap();
        assert_eq!(&edited[..bytes.len()], &bytes[..], "{name}: appends");
        let doc = Document::from_bytes_with_password(edited.clone(), Some(b"userpw")).unwrap();
        let v = verify_all(&doc.view(), &edited)
            .into_iter()
            .find(|v| v.field_name.as_deref() == Some("Signature1"))
            .expect("verdict after the edit");
        assert!(
            matches!(v.integrity, Integrity::Verified { .. }),
            "{name}: {:?}",
            v.integrity
        );
        assert!(!v.coverage.covers_to_eof(), "{name}: a later revision");
    }
}
