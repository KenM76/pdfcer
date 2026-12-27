//! Fixture writes for the `xcut` gate test: shape an authored object the way
//! a foreign producer would, through the command log so a save carries it.

#![cfg(test)]

use super::{Command, CommandKind, EditSession, ObjectWrite};
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};

/// Replace object `id`'s value as one command.
pub(crate) fn xcut_put_object(session: &mut EditSession, id: ObjId, value: Object) {
    let before = session.core.state.get(&id).cloned();
    session.revision_mut().commit(Command {
        kind: CommandKind::PasteObjects,
        objects: vec![ObjectWrite {
            id,
            before,
            after: Some(value),
        }],
        removals: Vec::new(),
        trailer: None,
    });
}

/// Add a new stream object holding `data` unfiltered.
pub(crate) fn xcut_add_stream(session: &mut EditSession, mut dict: Dict, data: &[u8]) -> ObjId {
    let id = ObjId::new(
        crate::edit::authoring::alloc_number(session).unwrap_or(0),
        0,
    );
    dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(data.len()).unwrap_or(0)),
    );
    let data_span = crate::edit::authoring::stage_bytes(session, data);
    xcut_put_object(session, id, Object::Stream(Stream { dict, data_span }));
    id
}
