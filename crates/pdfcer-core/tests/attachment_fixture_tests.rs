//! Synthetic PDFs for the attachment tests, and what they read back.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_attach::{AttachmentKind, attachment_bytes, list_attachments};
use pdfcer_core::edit::EditSession;
use pdfcer_model::document::Document;
use pdfcer_model::writer::{SaveOptions, save_full};

/// The bytes of object 8, the embedded file most fixtures share.
pub(crate) const PAYLOAD: &str = "PAYLOAD-EIGHT";

/// Object 8: an embedded file stream holding [`PAYLOAD`].
pub(crate) const FILE: (u32, &str) = (8, "STREAM:PAYLOAD-EIGHT");

/// Object 6: a file specification shown as `a.txt`, embedding object 8.
pub(crate) const SPEC: (u32, &str) = (
    6,
    "<< /Type /Filespec /F (a.txt) /UF (a.txt) /EF << /F 8 0 R /UF 8 0 R >> >>",
);

/// A one-page PDF (page object 3) from `(number, body)` pairs. A body that
/// starts with `STREAM:` is an embedded file stream holding the rest.
pub(crate) fn pdf(objects: &[(u32, &str)]) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut xref = "xref\n0 1\n0000000000 65535 f\r\n".to_owned();
    for (number, body) in objects {
        xref.push_str(&format!("{number} 1\n{:010} 00000 n\r\n", buf.len()));
        let body = match body.strip_prefix("STREAM:") {
            Some(data) => format!(
                "<< /Type /EmbeddedFile /Length {} >>\nstream\n{data}\nendstream",
                data.len()
            ),
            None => (*body).to_owned(),
        };
        buf.extend_from_slice(format!("{number} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    let size = objects.iter().map(|(n, _)| n + 1).max().unwrap_or(1);
    let at = buf.len();
    buf.extend_from_slice(
        format!("{xref}trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{at}\n%%EOF\n")
            .as_bytes(),
    );
    buf
}

/// A session over [`pdf`] with a catalog whose `/EmbeddedFiles` tree holds
/// `tree`, `catalog` and `page` as further entries of those dictionaries,
/// and `objects` beside them.
pub(crate) fn session(
    tree: &str,
    catalog: &str,
    page: &str,
    objects: &[(u32, &str)],
) -> EditSession {
    EditSession::new(Document::from_bytes(attached(tree, catalog, page, objects)).expect("loads"))
}

/// The bytes [`session`] opens.
pub(crate) fn attached(tree: &str, catalog: &str, page: &str, objects: &[(u32, &str)]) -> Vec<u8> {
    let root = format!(
        "<< /Type /Catalog /Pages 2 0 R \
         /Names << /EmbeddedFiles << /Names [{tree}] >> >> {catalog} >>"
    );
    let leaf = format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 99 99] {page} >>");
    let mut all = vec![
        (1, root.as_str()),
        (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
        (3, leaf.as_str()),
    ];
    all.extend_from_slice(objects);
    pdf(&all)
}

/// Every document-level file as `(key, shown name, bytes)`, in tree order;
/// bytes are `None` when the file does not read.
pub(crate) fn listed(s: &EditSession) -> Vec<(String, String, Option<Vec<u8>>)> {
    let view = s.view();
    list_attachments(&view)
        .iter()
        .filter_map(|a| match &a.kind {
            AttachmentKind::DocumentLevel { tree_key } => Some((
                String::from_utf8_lossy(tree_key).into_owned(),
                a.name.clone(),
                attachment_bytes(&view, a),
            )),
            _ => None,
        })
        .collect()
}

/// The bytes each page's file attachment annotation reads, `None` for one
/// that does not.
pub(crate) fn on_pages(s: &EditSession) -> Vec<Option<Vec<u8>>> {
    let view = s.view();
    list_attachments(&view)
        .iter()
        .filter(|a| matches!(a.kind, AttachmentKind::PageAnnotation { .. }))
        .map(|a| attachment_bytes(&view, a))
        .collect()
}

/// Whether a full rewrite of the session holds `needle` anywhere.
pub(crate) fn saved_holds(s: &EditSession, needle: &str) -> bool {
    let (bytes, _) = save_full(
        s.document(),
        &s.revision().dirty_set(),
        &SaveOptions::identity(),
    )
    .expect("save");
    bytes
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}
