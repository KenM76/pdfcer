//! The order the command log runs its `SessionHost` hooks in, pinned.
//!
//! The kernel's hook order is pinned here with a recording host and the
//! observable consequences on a real `EditSession`. What `EditSession` wires
//! onto each hook (anchor-report clear, page memo, decoration refresh,
//! undo-group fold, page-tree postcondition) touches private fields and is
//! pinned in the crate, by `edit::session_host_wiring_tests`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::{Cell, RefCell};
use std::path::Path;

use pdfcer_annot::annot::page_annotations;
use pdfcer_core::edit::EditSession;
use pdfcer_core::vector::Matrix;
use pdfcer_model::document::Document;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_session::apply::{self, MAX_UNDO_DEPTH, SessionHost};
use pdfcer_session::history::{Command, Entry, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

fn fixture(rel: &str) -> Document {
    Document::load(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/synthetic")
            .join(rel),
    )
    .expect("load fixture")
}

/// A host that appends each hook it receives to a log.
struct Recorder {
    core: SessionCore,
    log: RefCell<Vec<String>>,
    redo_len_at_push: Option<usize>,
    redo_len_at_postcondition: Cell<Option<usize>>,
}

impl Recorder {
    fn note(&self, entry: impl Into<String>) {
        self.log.borrow_mut().push(entry.into());
    }
    fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
}

impl SessionHost for Recorder {
    fn core(&self) -> &SessionCore {
        &self.core
    }
    fn core_mut(&mut self) -> &mut SessionCore {
        &mut self.core
    }
    fn before_apply(&mut self) {
        self.note("before_apply");
    }
    fn on_write(&mut self, id: ObjId) {
        self.note(format!("on_write {}", id.num));
    }
    fn on_structure_change(&mut self) {
        self.note("on_structure_change");
    }
    fn after_writes(&mut self, _command: &mut Command) {
        self.note("after_writes");
    }
    fn after_push(&mut self) {
        self.redo_len_at_push = Some(self.core.redo.len());
        self.note(format!("after_push undo={}", self.core.undo.len()));
    }
    fn on_evict(&mut self, entry: Entry) {
        self.note(format!("on_evict kind={:?}", entry.kind));
    }
    fn postcondition(&self) {
        self.redo_len_at_postcondition
            .set(Some(self.core.redo.len()));
        self.note(format!("postcondition undo={}", self.core.undo.len()));
    }
}

fn recorder() -> Recorder {
    Recorder {
        core: SessionCore::new(fixture("hello.pdf")),
        log: RefCell::new(Vec::new()),
        redo_len_at_push: None,
        redo_len_at_postcondition: Cell::new(None),
    }
}

fn two_writes_and_a_removal(a: ObjId, b: ObjId, gone: ObjId) -> Command {
    Command {
        kind: CommandKind::PasteObjects,
        objects: vec![
            ObjectWrite {
                id: a,
                before: None,
                after: Some(Object::Null),
            },
            ObjectWrite {
                id: b,
                before: None,
                after: Some(Object::Null),
            },
        ],
        removals: vec![Removal {
            id: gone,
            was_deleted: false,
            is_deleted: true,
        }],
        trailer: None,
    }
}

#[test]
fn commit_runs_hooks_in_the_pinned_order() {
    let mut h = recorder();
    let (a, b, gone) = (
        ObjId::new(9001, 0),
        ObjId::new(9002, 0),
        ObjId::new(9003, 0),
    );
    apply::commit(&mut h, two_writes_and_a_removal(a, b, gone));
    assert_eq!(
        h.log(),
        [
            "before_apply",
            "on_write 9001",
            "on_write 9002",
            "after_writes",
            "on_structure_change",
            "after_push undo=1",
            "postcondition undo=1",
        ],
        "before, each write, after_writes, existence changes, push, after_push, postcondition"
    );
}

/// Redo must be gone by `after_push` (moving the clear after the hook fails
/// this). The clear and the push are adjacent statements with no hook between
/// them, so no host can see which of the two comes first; that order is not
/// observable and is not claimed.
#[test]
fn redo_is_already_empty_when_the_push_hook_runs() {
    let mut h = recorder();
    let (a, b, gone) = (
        ObjId::new(9001, 0),
        ObjId::new(9002, 0),
        ObjId::new(9003, 0),
    );
    apply::commit(&mut h, two_writes_and_a_removal(a, b, gone));
    assert!(apply::undo(&mut h).is_some());
    assert_eq!(h.core.redo.len(), 1);
    apply::commit(&mut h, two_writes_and_a_removal(a, b, gone));
    assert_eq!(h.redo_len_at_push, Some(0), "after_push sees an empty redo");
    assert_eq!(h.redo_len_at_postcondition.get(), Some(0));
}

/// The trailer change is its own `on_structure_change`, after the writes and
/// the existence changes and before the push.
#[test]
fn a_trailer_change_notifies_structure_after_the_existence_changes() {
    let mut h = recorder();
    let mut command = two_writes_and_a_removal(
        ObjId::new(9001, 0),
        ObjId::new(9002, 0),
        ObjId::new(9003, 0),
    );
    command.trailer = Some((Dict::default(), Dict::default()));
    apply::commit(&mut h, command);
    let log = h.log();
    let structure: Vec<usize> = log
        .iter()
        .enumerate()
        .filter(|(_, e)| *e == "on_structure_change")
        .map(|(i, _)| i)
        .collect();
    assert_eq!(
        structure.len(),
        2,
        "one for the removal, one for the trailer"
    );
    assert!(structure[1] == structure[0] + 1);
    assert_eq!(log.last().map(String::as_str), Some("postcondition undo=1"));
}

/// Past the depth bound the oldest entry is handed to `on_evict` after
/// `after_push` and before `postcondition`.
#[test]
fn eviction_runs_after_the_push_and_before_the_postcondition() {
    let mut h = recorder();
    for n in 0..=MAX_UNDO_DEPTH {
        let id = ObjId::new(9000 + u32::try_from(n).unwrap(), 0);
        let command = Command {
            kind: CommandKind::PasteObjects,
            objects: vec![ObjectWrite {
                id,
                before: None,
                after: Some(Object::Null),
            }],
            removals: Vec::new(),
            trailer: None,
        };
        h.log.borrow_mut().clear();
        apply::commit(&mut h, command);
    }
    let tail: Vec<String> = h.log().into_iter().skip(3).collect();
    assert_eq!(
        tail,
        [
            format!("after_push undo={}", MAX_UNDO_DEPTH + 1),
            "on_evict kind=PasteObjects".to_string(),
            format!("postcondition undo={}", MAX_UNDO_DEPTH),
        ]
    );
}

#[test]
fn undo_notifies_before_apply_then_each_write_then_structure() {
    let mut h = recorder();
    let (a, b, gone) = (
        ObjId::new(9001, 0),
        ObjId::new(9002, 0),
        ObjId::new(9003, 0),
    );
    apply::commit(&mut h, two_writes_and_a_removal(a, b, gone));
    h.log.borrow_mut().clear();
    apply::undo(&mut h).expect("undo");
    assert_eq!(
        h.log(),
        [
            "before_apply",
            "on_write 9001",
            "on_write 9002",
            "on_structure_change"
        ],
        "undo runs no after_writes and no after_push"
    );
}

/// On a real session, the fold hook leaves one undo entry per commit and the
/// commit clears redo; undo and redo round-trip through the same hooks.
#[test]
fn an_edit_session_commit_pushes_one_entry_and_clears_redo() {
    let mut s = EditSession::new(fixture("annot/blend-mode-square.pdf"));
    let slot = s.revision().page_slots().expect("slots")[0].id;
    assert!(!page_annotations(&s.graph(), slot).is_empty());
    let clip = s.annotations().copy_annotations(0, &[0]).expect("copy");
    let paste = |s: &mut EditSession| {
        s.objects_mut()
            .paste_objects(0, &clip, Matrix::translate(50.0, 0.0))
            .expect("paste");
    };
    paste(&mut s);
    assert_eq!(s.history().undo_depth(), 1);
    s.history_mut().undo();
    assert_eq!(
        (s.history().undo_depth(), s.history().can_redo()),
        (0, true)
    );
    paste(&mut s);
    assert_eq!(s.history().undo_depth(), 1);
    assert!(!s.history().can_redo(), "a new commit clears redo");
}
