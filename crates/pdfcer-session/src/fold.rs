//! Folding the newest undo entries into one, so a gesture built from several
//! verbs undoes as a single step.

use std::collections::BTreeMap;

use pdfcer_model::object::{Dict, ObjId};

use crate::apply::SessionHost;
use crate::history::{Command, Entry, ObjectWrite, Removal};
use crate::kind::CommandKind;

/// Fold the last `count` undo entries into one entry of `kind`, unless the
/// host is already folding every commit into an undo group.
///
/// Returns `false`, folding nothing, when the stack holds fewer than `count`
/// entries: every change was applied and only the grouping was declined.
pub fn coalesce<H: SessionHost + ?Sized>(host: &mut H, count: usize, kind: CommandKind) -> bool {
    host.in_undo_group() || coalesce_top(&mut host.core_mut().undo, count, kind)
}

/// [`coalesce`] over a bare undo stack, with no undo-group check.
///
/// An object several entries wrote keeps one write, from the earliest
/// `before` to the latest `after`: applying a command walks its writes
/// forward, which is correct only while each object appears once. Removals
/// and the trailer collapse the same way; first-sighting order is kept.
pub fn coalesce_top(undo: &mut Vec<Entry>, count: usize, kind: CommandKind) -> bool {
    if count == 0 {
        return true;
    }
    let Some(at) = undo.len().checked_sub(count) else {
        return false;
    };
    if count == 1 {
        // Already one entry, but labelled with the verb's kind: relabel it
        // so undo names the gesture.
        if let Some(last) = undo.last_mut() {
            last.kind = kind;
        }
        return true;
    }
    let mut merged = Merged::default();
    for Entry { command, .. } in undo.split_off(at) {
        merged.absorb(command);
    }
    undo.push(Entry::new(Command {
        kind,
        objects: merged.objects,
        removals: merged.removals,
        trailer: merged.trailer,
    }));
    true
}

/// Several commands' changes, collapsed as [`coalesce_top`] describes.
#[derive(Default)]
struct Merged {
    objects: Vec<ObjectWrite>,
    object_at: BTreeMap<ObjId, usize>,
    removals: Vec<Removal>,
    removal_at: BTreeMap<ObjId, usize>,
    trailer: Option<(Dict, Dict)>,
}

impl Merged {
    fn absorb(&mut self, command: Command) {
        for write in command.objects {
            let seen = self.object_at.get(&write.id);
            match seen.and_then(|&slot| self.objects.get_mut(slot)) {
                Some(existing) => existing.after = write.after,
                None => {
                    self.object_at.insert(write.id, self.objects.len());
                    self.objects.push(write);
                }
            }
        }
        for removal in command.removals {
            let seen = self.removal_at.get(&removal.id);
            match seen.and_then(|&slot| self.removals.get_mut(slot)) {
                Some(existing) => existing.is_deleted = removal.is_deleted,
                None => {
                    self.removal_at.insert(removal.id, self.removals.len());
                    self.removals.push(removal);
                }
            }
        }
        if let Some((before, after)) = command.trailer {
            self.trailer = Some(match self.trailer.take() {
                Some((first, _)) => (first, after),
                None => (before, after),
            });
        }
    }
}
