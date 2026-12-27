//! Compile a hand-edited editable export back into a session as one undo
//! entry ([`CommandKind::ImportEditable`]).

use pdfcer_model::document::Document;
use pdfcer_model::editable::{EditableSource, ImportReport, diff};
use pdfcer_model::object::{Name, Object, Stream};

use crate::apply::{self, SessionHost};
use crate::history::{Command, ObjectWrite, Removal};
use crate::kind::CommandKind;

/// Apply the diff of `edited` against `host`'s current state: changed objects
/// are replaced, added ones created under their exported numbers, dropped
/// ones deleted. The caller has already run its edit gate.
pub fn import_editable<H: SessionHost + EditableSource>(
    host: &mut H,
    edited: &Document,
) -> ImportReport {
    let found = diff(&*host, edited);
    let mut objects = Vec::new();
    for (id, value) in found.writes(edited) {
        let after = stage_imported(host, value, edited);
        objects.push(ObjectWrite {
            id,
            before: host.core().state.get(&id).cloned(),
            after: Some(after),
        });
    }
    let removals: Vec<Removal> = found
        .report
        .removed
        .iter()
        .map(|&id| Removal {
            id,
            was_deleted: host.core().deleted.contains(&id),
            is_deleted: true,
        })
        .collect();
    if let Some(top) = found.report.added.iter().map(|id| id.num).max() {
        let floor = top.checked_add(1);
        let core = host.core_mut();
        if core
            .next_number
            .is_some_and(|n| floor.is_none_or(|f| n < f))
        {
            core.next_number = floor;
        }
    }
    if !objects.is_empty() || !removals.is_empty() {
        apply::commit(
            host,
            Command {
                kind: CommandKind::ImportEditable,
                objects,
                removals,
                trailer: None,
            },
        );
    }
    found.report
}

fn stage_imported<H: SessionHost>(host: &mut H, value: &Object, edited: &Document) -> Object {
    let Object::Stream(s) = value else {
        return value.clone();
    };
    let data = edited.stream_bytes(s).unwrap_or(&[]);
    let mut dict = s.dict.clone();
    dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(data.len()).unwrap_or(0)),
    );
    let data_span = host.core_mut().stage_bytes(data);
    Object::Stream(Stream { dict, data_span })
}
