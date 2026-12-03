//! Checkpoint and rollback through the session crate alone.

use pdfcer_model::document::Document;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_session::apply::{self, MAX_UNDO_DEPTH, SessionHost};
use pdfcer_session::checkpoint::{self, CheckpointError};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use crate::session::tiny_pdf;

/// A host with only the default hooks.
struct Host(SessionCore);

impl SessionHost for Host {
    fn core(&self) -> &SessionCore {
        &self.0
    }
    fn core_mut(&mut self) -> &mut SessionCore {
        &mut self.0
    }
}

fn host() -> Result<Host, Box<dyn std::error::Error>> {
    Ok(Host(SessionCore::new(Document::from_bytes(tiny_pdf())?)))
}

fn set(h: &mut Host, value: i64) {
    let id = ObjId::new(4, 0);
    let before = h.0.state.get(&id).cloned();
    apply::commit(
        h,
        Command {
            kind: CommandKind::MergeDocument { count: 1 },
            objects: vec![ObjectWrite {
                id,
                before,
                after: Some(Object::Integer(value)),
            }],
            removals: Vec::new(),
            trailer: None,
        },
    );
}

#[test]
fn rollback_undoes_the_gesture_and_restores_redo() -> Result<(), Box<dyn std::error::Error>> {
    let mut h = host()?;
    set(&mut h, 1);
    set(&mut h, 2);
    apply::undo(&mut h);
    let before = checkpoint::checkpoint(&h.0);
    set(&mut h, 3);
    set(&mut h, 4);
    let done = checkpoint::rollback(&mut h, before)?;
    assert_eq!(done.undone, 2);
    assert_eq!(done.history_lost, 0);
    assert_eq!(h.0.state.get(&ObjId::new(4, 0)), Some(&Object::Integer(1)));
    assert_eq!(h.0.redo.len(), 1, "the redo the gesture cleared is back");
    Ok(())
}

#[test]
fn a_foreign_checkpoint_is_refused() -> Result<(), Box<dyn std::error::Error>> {
    let other = host()?;
    let mut h = host()?;
    let foreign = checkpoint::checkpoint(&other.0);
    assert_eq!(
        checkpoint::rollback(&mut h, foreign).err(),
        Some(CheckpointError::ForeignSession)
    );
    Ok(())
}

#[test]
fn an_undo_below_the_checkpoint_is_refused() -> Result<(), Box<dyn std::error::Error>> {
    let mut h = host()?;
    set(&mut h, 1);
    let before = checkpoint::checkpoint(&h.0);
    apply::undo(&mut h);
    assert_eq!(
        checkpoint::rollback(&mut h, before).err(),
        Some(CheckpointError::HistoryChanged)
    );
    Ok(())
}

#[test]
fn the_default_eviction_hook_lets_rollback_restore_history()
-> Result<(), Box<dyn std::error::Error>> {
    let mut h = host()?;
    for n in 0..MAX_UNDO_DEPTH {
        set(&mut h, i64::try_from(n)?);
    }
    let before = checkpoint::checkpoint(&h.0);
    set(&mut h, -1);
    assert_eq!(h.0.evictions, 1);
    let done = checkpoint::rollback(&mut h, before)?;
    assert_eq!((done.undone, done.history_lost), (1, 0));
    assert_eq!(h.0.undo.len(), MAX_UNDO_DEPTH);
    Ok(())
}
