//! Commit, undo and redo through the session crate alone, with a host that
//! records which hooks fired.

use pdfcer_model::document::Document;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_session::apply::{self, MAX_UNDO_DEPTH, SessionHost};
use pdfcer_session::fold;
use pdfcer_session::history::{Command, Entry, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use crate::session::tiny_pdf;

struct Host {
    core: SessionCore,
    log: Vec<&'static str>,
    evicted: usize,
}

impl SessionHost for Host {
    fn core(&self) -> &SessionCore {
        &self.core
    }
    fn core_mut(&mut self) -> &mut SessionCore {
        &mut self.core
    }
    fn before_apply(&mut self) {
        self.log.push("before");
    }
    fn on_write(&mut self, _id: ObjId) {
        self.log.push("write");
    }
    fn on_structure_change(&mut self) {
        self.log.push("structure");
    }
    fn after_writes(&mut self, _command: &mut Command) {
        self.log.push("after_writes");
    }
    fn after_push(&mut self) {
        self.log.push("pushed");
    }
    fn on_evict(&mut self, _entry: Entry) {
        self.evicted += 1;
    }
}

fn host() -> Result<Host, Box<dyn std::error::Error>> {
    Ok(Host {
        core: SessionCore::new(Document::from_bytes(tiny_pdf())?),
        log: Vec::new(),
        evicted: 0,
    })
}

fn set(id: ObjId, before: Option<i64>, after: i64) -> Command {
    Command {
        kind: CommandKind::MergeDocument { count: 1 },
        objects: vec![ObjectWrite {
            id,
            before: before.map(Object::Integer),
            after: Some(Object::Integer(after)),
        }],
        removals: Vec::new(),
        trailer: None,
    }
}

#[test]
fn commit_undo_redo_round_trip_the_overlay() -> Result<(), Box<dyn std::error::Error>> {
    let mut h = host()?;
    let id = ObjId::new(4, 0);
    apply::commit(&mut h, set(id, None, 7));
    assert_eq!(h.core.state.get(&id), Some(&Object::Integer(7)));
    assert!(apply::undo(&mut h).is_some());
    assert!(
        !h.core.state.contains_key(&id),
        "a None before removes the slot"
    );
    assert_eq!(h.core.redo.len(), 1);
    assert!(apply::redo(&mut h).is_some());
    assert_eq!(h.core.state.get(&id), Some(&Object::Integer(7)));
    assert!(apply::redo(&mut h).is_none());
    Ok(())
}

#[test]
fn a_new_commit_clears_redo() -> Result<(), Box<dyn std::error::Error>> {
    let mut h = host()?;
    let id = ObjId::new(4, 0);
    apply::commit(&mut h, set(id, None, 1));
    apply::undo(&mut h);
    apply::commit(&mut h, set(id, None, 2));
    assert!(h.core.redo.is_empty());
    Ok(())
}

#[test]
fn hooks_fire_in_the_documented_order() -> Result<(), Box<dyn std::error::Error>> {
    let mut h = host()?;
    let mut command = set(ObjId::new(4, 0), None, 1);
    command.removals.push(Removal {
        id: ObjId::new(3, 0),
        was_deleted: false,
        is_deleted: true,
    });
    apply::commit(&mut h, command);
    assert_eq!(
        h.log,
        ["before", "write", "after_writes", "structure", "pushed"]
    );
    assert!(h.core.deleted.contains(&ObjId::new(3, 0)));
    apply::undo(&mut h);
    assert!(!h.core.deleted.contains(&ObjId::new(3, 0)));
    Ok(())
}

#[test]
fn the_depth_bound_evicts_the_oldest() -> Result<(), Box<dyn std::error::Error>> {
    let mut h = host()?;
    let id = ObjId::new(4, 0);
    for n in 0..=MAX_UNDO_DEPTH {
        apply::commit(&mut h, set(id, None, i64::try_from(n)?));
    }
    assert_eq!(h.core.undo.len(), MAX_UNDO_DEPTH);
    assert_eq!(h.evicted, 1);
    Ok(())
}

#[test]
fn coalesce_folds_to_one_entry_that_undoes_everything() -> Result<(), Box<dyn std::error::Error>> {
    let mut h = host()?;
    let (a, b) = (ObjId::new(4, 0), ObjId::new(5, 0));
    apply::commit(&mut h, set(a, None, 1));
    apply::commit(&mut h, set(b, None, 2));
    apply::commit(&mut h, set(a, Some(1), 3));
    assert!(!fold::coalesce(&mut h, 4, CommandKind::CutSelection));
    assert!(fold::coalesce(&mut h, 3, CommandKind::CutSelection));
    let entry = h.core.undo.last().ok_or("an entry")?;
    assert_eq!(entry.command.kind, CommandKind::CutSelection);
    assert_eq!((h.core.undo.len(), entry.command.objects.len()), (1, 2));
    assert!(apply::undo(&mut h).is_some());
    assert!(h.core.state.is_empty());
    assert!(apply::redo(&mut h).is_some());
    assert_eq!(h.core.state.get(&a), Some(&Object::Integer(3)));
    Ok(())
}
