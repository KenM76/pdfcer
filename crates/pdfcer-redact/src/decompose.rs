//! Object-stream container decomposition (§7.5.7): the step that keeps an
//! edited compressed object's previous value out of a full rewrite.

use std::collections::BTreeSet;

use crate::document::Document;
use crate::object::ObjId;
use crate::writer::DirtySet;

/// What a decomposing full rewrite did to the §7.5.7 object streams beyond
/// an ordinary full rewrite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct ContainerDecomposition {
    /// Object streams dropped because they held an edited or removed object.
    pub containers: usize,
    /// Untouched objects promoted out of those streams to file level.
    pub objects_promoted: usize,
}

/// Drop every object stream (§7.5.7) holding an object `dirty` names,
/// promoting that stream's other objects to file level so none is lost.
/// `save_full` copies a container verbatim, so without this the previous
/// value of an edited compressed object survives in the output.
pub fn decompose_object_stream_containers(
    doc: &Document,
    dirty: &mut DirtySet,
) -> ContainerDecomposition {
    let touched: BTreeSet<ObjId> = dirty.iter().collect();
    let containers: BTreeSet<ObjId> = touched
        .iter()
        .filter_map(|id| doc.get(*id).and_then(|io| io.provenance.container()))
        .collect();
    let mut objects_promoted = 0;
    for container in &containers {
        for io in doc.objects() {
            if io.provenance.container() == Some(*container) && !touched.contains(&io.id) {
                dirty.replace(io.id, io.value.clone());
                objects_promoted += 1;
            }
        }
        dirty.delete(*container);
    }
    ContainerDecomposition {
        containers: containers.len(),
        objects_promoted,
    }
}
