//! Writing one saved 3D view's measurements
//! (`ThreeDMut::set_3d_view_measurements`).

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::views::{
    COMMENT_DISCLOSURE, MEASURE_DISCLOSURE, REMOVED_COMMENT_DISCLOSURE, SHARED_DISCLOSURE,
    UNREAD_MEASURES_DISCLOSURE,
};
use super::{ThreeDEditError, three_d_annot, three_d_stream_id};
use crate::{
    MeasureMerge, ThreeDEmbedError, ThreeDMeasurement, ThreeDViewMeasuresOutcome,
    check_new_measurements, merge_measurements, put_measurements, view_slots,
};

/// Workspace-internal body of `ThreeDMut::set_3d_view_measurements`.
///
/// # Errors
///
/// As that verb.
pub fn set_3d_view_measurements<H: SessionHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    annot_id: ObjId,
    view_index: usize,
    measurements: &[ThreeDMeasurement],
) -> Result<ThreeDViewMeasuresOutcome, ThreeDEditError> {
    let core = host.core();
    let (_target, annot) = three_d_annot(core, page_index, annot_id)?;
    let (stream_id, shared_stream) = three_d_stream_id(core, &annot)?;
    let (write, merge) = view_measures_write(core, stream_id, view_index, measurements)?;
    let written = write.as_ref().map(|w| w.id);
    if let Some(write) = write {
        apply::commit(
            host,
            Command {
                kind: CommandKind::SetThreeDViews,
                objects: vec![write],
                removals: Vec::new(),
                trailer: None,
            },
        );
    }
    Ok(ThreeDViewMeasuresOutcome::new(
        annot_id,
        stream_id,
        view_index,
        written,
        merge.before,
        measurements.len(),
        merge.unread,
        shared_stream,
        disclosures(written.is_some(), &merge, shared_stream),
    ))
}

/// The one write that gives view `view_index` these measurements, `None`
/// when it already holds them, and how the `/MA` was merged.
fn view_measures_write(
    core: &SessionCore,
    stream_id: ObjId,
    view_index: usize,
    measurements: &[ThreeDMeasurement],
) -> Result<(Option<ObjectWrite>, MeasureMerge), ThreeDEditError> {
    let Some(Object::Stream(stream)) = core.value(stream_id) else {
        return Err(ThreeDEmbedError::NoThreeDStream.into());
    };
    let va = stream.dict.get(b"VA");
    let list = va
        .map(|o| core.resolve(o))
        .and_then(Object::as_array)
        .unwrap_or_default();
    let slots = view_slots(core, list);
    let found = slots.get(view_index).and_then(|slot| {
        let entry = list.get(*slot)?;
        Some((*slot, entry, core.resolve(entry).as_dict()?))
    });
    let Some((slot, entry, view)) = found else {
        return Err(ThreeDEmbedError::ViewIndexOutOfRange {
            index: view_index,
            count: slots.len(),
        }
        .into());
    };
    let merge = merge_measurements(core, view, measurements);
    check_new_measurements(view_index, measurements, &merge.new)?;
    let current = view
        .get(b"MA")
        .map(|o| core.resolve(o))
        .and_then(Object::as_array)
        .unwrap_or_default();
    if merge.entries == current {
        return Ok((None, merge));
    }
    let mut new_view: Dict = view.clone();
    put_measurements(&mut new_view, merge.entries.clone());
    let only_once = list.iter().filter(|e| *e == entry).count() == 1;
    let (id, after) = match (entry, va) {
        (Object::Reference(id), _) if only_once => (*id, Object::Dict(new_view)),
        (_, Some(Object::Reference(array_id))) => {
            (*array_id, Object::Array(replaced(list, slot, new_view)))
        }
        _ => {
            let mut stream = stream.clone();
            let array = Object::Array(replaced(list, slot, new_view));
            stream.dict.insert(Name::from(b"VA"), array);
            (stream_id, Object::Stream(stream))
        }
    };
    let write = ObjectWrite {
        id,
        before: core.state.get(&id).cloned(),
        after: Some(after),
    };
    Ok((Some(write), merge))
}

fn replaced(list: &[Object], slot: usize, view: Dict) -> Vec<Object> {
    let mut out = list.to_vec();
    if let Some(entry) = out.get_mut(slot) {
        *entry = Object::Dict(view);
    }
    out
}

fn disclosures(written: bool, merge: &MeasureMerge, shared: bool) -> Vec<String> {
    let says = [
        (!merge.entries.is_empty(), MEASURE_DISCLOSURE),
        (merge.lost_comment, COMMENT_DISCLOSURE),
        (merge.removed_comment, REMOVED_COMMENT_DISCLOSURE),
        (merge.unread > 0, UNREAD_MEASURES_DISCLOSURE),
        (shared, SHARED_DISCLOSURE),
    ];
    says.iter()
        .filter(|(applies, _)| written && *applies)
        .map(|(_, text)| (*text).to_owned())
        .collect()
}
