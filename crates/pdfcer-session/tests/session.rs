//! The session base opened on a whole file, without the `pdfcer-core` façade.

use pdfcer_model::document::Document;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_session::history::{Command, Entry, ObjectWrite, current_serial, next_serial};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

/// A one-page PDF with a correct cross-reference table.
pub(crate) fn tiny_pdf() -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Resources << >> >>",
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(b"xref\n0 4\n0000000000 65535 f \n");
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    out
}

#[test]
fn a_whole_file_opens_into_an_empty_session() -> Result<(), Box<dyn std::error::Error>> {
    let doc = Document::from_bytes(tiny_pdf())?;
    let core = SessionCore::new(doc);
    assert!(core.state.is_empty() && core.deleted.is_empty());
    assert!(core.undo.is_empty() && core.redo.is_empty());
    assert_eq!(core.next_number, Some(4));
    assert!(core.trailer.get(b"Root").is_some());
    Ok(())
}

#[test]
fn a_snapshot_keeps_the_overlay_and_drops_the_history() -> Result<(), Box<dyn std::error::Error>> {
    let mut core = SessionCore::new(Document::from_bytes(tiny_pdf())?);
    let id = ObjId::new(4, 0);
    core.state.insert(id, Object::Integer(7));
    core.undo.push(Entry::new(Command {
        kind: CommandKind::MergeDocument { count: 1 },
        objects: vec![ObjectWrite {
            id,
            before: None,
            after: Some(Object::Integer(7)),
        }],
        removals: Vec::new(),
        trailer: None,
    }));
    let snap = core.snapshot();
    assert_eq!(snap.state.get(&id), Some(&Object::Integer(7)));
    assert!(snap.undo.is_empty());
    assert_ne!(snap.session_serial, core.session_serial);
    Ok(())
}

#[test]
fn serials_only_increase() {
    let a = next_serial();
    let b = next_serial();
    assert!(b > a && current_serial() >= b);
}

#[test]
fn primitives_read_the_overlay_allocate_and_stage() -> Result<(), Box<dyn std::error::Error>> {
    use pdfcer_model::graph::ObjectGraph;
    let mut core = SessionCore::new(Document::from_bytes(tiny_pdf())?);
    let first = core.alloc_number().ok_or("exhausted")?;
    assert_eq!(core.alloc_number(), first.checked_add(1));
    let id = ObjId::new(first, 0);
    assert!(core.value(id).is_none());
    core.state.insert(id, Object::Integer(9));
    assert_eq!(ObjectGraph::value(&core, id), Some(&Object::Integer(9)));
    core.deleted.insert(id);
    assert!(core.value(id).is_none(), "a deleted object reads as absent");
    let base_len = core.base.bytes().len();
    let span = core.stage_bytes(b"abc");
    assert_eq!(span.range(), base_len..base_len + 3);
    assert_eq!(core.staging, b"abc");
    core.next_number = Some(u32::MAX);
    assert_eq!(core.alloc_number(), Some(u32::MAX));
    assert_eq!(core.alloc_number(), None);
    Ok(())
}
