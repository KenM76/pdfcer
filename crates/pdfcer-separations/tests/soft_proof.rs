//! Soft proof profile acceptance, refusal and the output-intent source.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Tests fail loudly.

use pdfcer_model::document::Document;
use pdfcer_separations::{MAX_SOFT_PROOF_PROFILE_BYTES, SoftProof, SoftProofError};

pub(crate) fn icc(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/../../fixtures/synthetic/icc-rgb/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

/// A one-page 40x20 document with no output intent.
pub(crate) fn blank_doc() -> Document {
    let content = "0 0 0 1 k 0 0 20 20 re f";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 40 20] /Contents 4 0 R >>".to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
    ];
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    buf.extend_from_slice(b"xref\n0 5\n0000000000 65535 f\r\n");
    for off in offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    Document::from_bytes(buf).unwrap()
}

#[test]
fn a_cmyk_output_profile_is_accepted() {
    let proof = SoftProof::from_bytes(icc("dest-cmyk.icc")).unwrap();
    assert!(!proof.simulates_black_ink());
    assert!(proof.clone().with_paper_colour(true).simulates_black_ink());
    assert!(proof.transform().is_some());
}

#[test]
fn profiles_that_cannot_proof_are_refused() {
    assert!(matches!(
        SoftProof::from_bytes(icc("swap-rg.icc")),
        Err(SoftProofError::NotCmyk { .. })
    ));
    assert!(matches!(
        SoftProof::from_bytes(b"not a profile".to_vec()),
        Err(SoftProofError::Unreadable(_))
    ));
    assert!(matches!(
        SoftProof::from_bytes(vec![0; MAX_SOFT_PROOF_PROFILE_BYTES + 1]),
        Err(SoftProofError::TooLarge { .. })
    ));
}

#[test]
fn a_refused_black_compensation_is_reported() {
    let proof = SoftProof::from_bytes(icc("v4-cmyk-mab-lab.icc")).unwrap();
    assert!(!proof.compensates_black());
}

#[test]
fn the_transform_prints_black_darker_than_paper() {
    let proof = SoftProof::from_bytes(icc("v4-cmyk-mab-lab.icc")).unwrap();
    let t = proof.transform().unwrap();
    let black: f32 = t.to_srgb([0.0, 0.0, 0.0, 1.0]).iter().sum();
    let paper: f32 = t.to_srgb([0.0; 4]).iter().sum();
    assert!(black < paper, "{black} vs {paper}");
}

#[test]
fn the_documents_own_output_intent_can_proof() {
    let path = format!(
        "{}/../../fixtures/synthetic/icc-rgb/icc-rgb-four-ways-subtractive.pdf",
        env!("CARGO_MANIFEST_DIR")
    );
    let doc = Document::from_bytes(std::fs::read(path).unwrap()).unwrap();
    let proof = SoftProof::from_output_intent(&doc.view())
        .expect("the fixture has an output intent")
        .unwrap();
    assert!(proof.profile().len() > 128);
    assert!(SoftProof::from_output_intent(&blank_doc().view()).is_none());
}
