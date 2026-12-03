//! The save diff through the session crate alone.

use pdfcer_model::document::Document;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_session::save::{self, dirty_set, flate_encode_for_save};
use pdfcer_session::session::SessionCore;

use crate::session::tiny_pdf;

fn core() -> Result<SessionCore, Box<dyn std::error::Error>> {
    Ok(SessionCore::new(Document::from_bytes(tiny_pdf())?))
}

#[test]
fn a_fresh_session_writes_nothing() -> Result<(), Box<dyn std::error::Error>> {
    assert!(dirty_set(&core()?).is_empty());
    Ok(())
}

#[test]
fn a_value_equal_to_the_base_is_not_dirty() -> Result<(), Box<dyn std::error::Error>> {
    let mut c = core()?;
    let id = ObjId::new(3, 0);
    let base = c.base.get(id).ok_or("fixture has object 3")?.value.clone();
    c.state.insert(id, base);
    assert!(
        dirty_set(&c).is_empty(),
        "edit then undo saves byte-identical"
    );
    c.state.insert(id, Object::Integer(1));
    assert_eq!(dirty_set(&c).len(), 1);
    Ok(())
}

#[test]
fn only_base_objects_can_be_deleted() -> Result<(), Box<dyn std::error::Error>> {
    let mut c = core()?;
    c.deleted.insert(ObjId::new(3, 0));
    c.deleted.insert(ObjId::new(9, 0));
    c.state.insert(ObjId::new(9, 0), Object::Integer(1));
    let dirty = dirty_set(&c);
    assert!(dirty.is_deleted(ObjId::new(3, 0)));
    assert!(!dirty.is_deleted(ObjId::new(9, 0)), "never in the base");
    assert_eq!(dirty.len(), 1, "a deleted new object is not written either");
    Ok(())
}

#[test]
fn the_save_encoder_writes_zlib() -> Result<(), Box<dyn std::error::Error>> {
    let encoded = flate_encode_for_save(b"BT /F1 12 Tf (x) Tj ET").ok_or("encoder failed")?;
    assert_eq!(encoded.first(), Some(&0x78), "zlib header (RFC 1950)");
    Ok(())
}

#[test]
fn an_unedited_incremental_save_is_the_base_file() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = crate::session::tiny_pdf();
    let core = SessionCore::new(Document::from_bytes(bytes.clone())?);
    let (out, _) =
        save::to_incremental_bytes(&core, &pdfcer_model::writer::SaveOptions::default())?;
    assert_eq!(out, bytes, "nothing touched, nothing appended");
    let (full, _) = save::to_full_bytes(&core, &pdfcer_model::writer::SaveOptions::default())?;
    assert!(Document::from_bytes(full).is_ok());
    Ok(())
}
