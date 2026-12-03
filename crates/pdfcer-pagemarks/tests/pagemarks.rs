//! pdfcer-pagemarks driven on its own, without the core facade.

use pdfcer_model::document::Document;
use pdfcer_pagemarks::bates::BatesNumbering;
use pdfcer_pagemarks::page_labels::{LabelStyle, page_labels};

#[test]
fn bates_labels_pad_and_refuse_overflow() {
    let n = BatesNumbering::new("ABC", 4, "-X");
    assert_eq!(n.label(7).ok().as_deref(), Some("ABC0007-X"));
    assert_eq!(n.max_number(), 9999);
    assert!(n.label(10_000).is_err());
}

#[test]
fn roman_and_letter_numerals_follow_table_159() {
    assert_eq!(LabelStyle::from_name(Some(b"r")).numeral(4), "iv");
    assert_eq!(LabelStyle::from_name(Some(b"A")).numeral(27), "AA");
}

#[test]
fn a_labelled_document_reads_its_labels() {
    let body = [
        "<< /Type /Catalog /Pages 2 0 R /PageLabels << /Nums [0 << /S /r >> 2 << /S /D /P (p-) >>] >> >>",
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 /MediaBox [0 0 100 100] >>",
        "<< /Type /Page /Parent 2 0 R >>",
        "<< /Type /Page /Parent 2 0 R >>",
        "<< /Type /Page /Parent 2 0 R >>",
    ];
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offs = Vec::new();
    for (i, b) in body.iter().enumerate() {
        offs.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{b}\nendobj\n", i + 1).as_bytes());
    }
    let xref = buf.len();
    buf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", body.len() + 1).as_bytes());
    for o in offs {
        buf.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            body.len() + 1
        )
        .as_bytes(),
    );
    let doc = Document::from_bytes(buf).expect("fixture loads");
    let labels = page_labels(&doc).expect("page tree walks");
    assert_eq!(labels, ["i", "ii", "p-1"]);
}
