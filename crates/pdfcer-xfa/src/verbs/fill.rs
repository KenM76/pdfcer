//! Filling an XFA form field: the `datasets` rewrite, planned against a
//! session base and committed as one undo entry.

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use crate::{
    MergeOptions, XdpDocument, XfaFieldRef, XfaFillError, XfaFillOutcome, merge_data, parse_xdp,
    plan_fill, read_template, read_xdp_sources,
};

/// The UTF-8 byte-order mark a rewritten first packet stream keeps.
const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";

/// A planned fill: the packet stream to rewrite, its new decoded bytes, and
/// what the outcome reports.
pub(crate) struct Rewrite {
    pub(crate) id: ObjId,
    pub(crate) dict: Dict,
    pub(crate) bytes: Vec<u8>,
    pub(crate) outcome: XfaFillOutcome,
}

/// The `datasets` rewrite that puts `value` in the node bound to
/// `field`, planned without committing; shared by [`fill_xfa_field_at`]
/// and the AcroForm fills that keep a static-XFA hybrid in step.
pub(crate) fn plan_xfa_rewrite(
    core: &SessionCore,
    field: &XfaFieldRef,
    value: &str,
    opts: &MergeOptions,
) -> Result<Rewrite, XfaFillError> {
    let view = core.view();
    let (xdp, sources) = read_xdp_sources(&view)?.ok_or(XfaFillError::NoXfa)?;
    if sources.is_empty() {
        return Err(XfaFillError::Utf16);
    }
    let template = read_template(&xdp)?.ok_or(XfaFillError::NoXfa)?;
    let plan = plan_fill(&xdp, &template, field, value, opts)?;
    if plan.new_packet && sources.len() > 1 {
        return Err(XfaFillError::NoDatasetsPacket);
    }
    let edit = &plan.edit;
    let source = sources
        .iter()
        .find(|s| s.text.start <= edit.range.start && edit.range.end <= s.text.end)
        .ok_or(XfaFillError::SplitAcrossStreams)?;
    let id = source.id.ok_or(XfaFillError::DirectStream)?;
    let reference = Object::Reference(id);
    let Object::Stream(stream) = view.resolve(&reference) else {
        return Err(XfaFillError::DirectStream);
    };
    let text = xdp.text();
    let slice = |r: std::ops::Range<usize>| text.get(r).unwrap_or("");
    let mut bytes = Vec::with_capacity(source.text.len() + edit.text.len() + 3);
    if source.bom {
        bytes.extend_from_slice(UTF8_BOM);
    }
    bytes.extend_from_slice(slice(source.text.start..edit.range.start).as_bytes());
    bytes.extend_from_slice(edit.text.as_bytes());
    bytes.extend_from_slice(slice(edit.range.end..source.text.end).as_bytes());
    // The outcome is read back from the edited XDP, which also proves
    // the field now binds to what was written.
    let edited = [
        slice(0..edit.range.start),
        &edit.text,
        slice(edit.range.end..text.len()),
    ];
    let edited = parse_xdp(edited.concat())?;
    let (data, shared_with) = read_back(&edited, field, opts)?;
    let outcome = XfaFillOutcome::new(id, data, shared_with, plan.created);
    Ok(Rewrite {
        id,
        dict: stream.dict.clone(),
        bytes,
        outcome,
    })
}

/// `dict`'s stream carrying `decoded`, FlateDecode if it had any filter.
pub(crate) fn xfa_packet_stream(core: &mut SessionCore, mut dict: Dict, decoded: &[u8]) -> Stream {
    let filtered = dict.get(b"Filter").is_some();
    for key in [&b"Filter"[..], b"DecodeParms", b"DL"] {
        dict.remove(key);
    }
    let encoded = filtered
        .then(|| pdfcer_session::save::flate_encode_for_save(decoded))
        .flatten();
    let data = match &encoded {
        Some(e) => {
            dict.insert(
                Name::from(b"Filter"),
                Object::Name(Name::from(b"FlateDecode")),
            );
            e.as_slice()
        }
        None => decoded,
    };
    dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(data.len()).unwrap_or(i64::MAX)),
    );
    Stream {
        dict,
        data_span: core.stage_bytes(data),
    }
}
/// The data node `field` binds to in `edited`, and the other containers
/// sharing it.
fn read_back(
    edited: &XdpDocument,
    field: &XfaFieldRef,
    opts: &MergeOptions,
) -> Result<(Vec<usize>, Vec<Vec<usize>>), XfaFillError> {
    let template = read_template(edited)?.ok_or(XfaFillError::NoXfa)?;
    let merged = merge_data(&template, edited, opts)?;
    let path = field.template.as_slice();
    let per_page = field.page_instance.and_then(|n| {
        merged
            .template
            .page_values()
            .iter()
            .find(|v| v.path == path && v.instance == n)
    });
    let (data, shared_with) = match per_page {
        Some(v) => (v.data.clone(), Vec::new()),
        None => {
            let data = merged
                .bound
                .iter()
                .find(|b| b.path == path)
                .map(|b| b.data.clone())
                .ok_or(XfaFillError::Unbound)?;
            let shared = merged
                .bound
                .iter()
                .filter(|b| b.data == data && b.path != path)
                .map(|b| b.path.clone())
                .collect();
            (data, shared)
        }
    };
    Ok((data, shared_with))
}


/// Write `value` into the XFA field at `field` as one undo entry
/// ([`CommandKind::FillXfaField`]); `pdfcer_core`'s `fill_xfa_field_at`
/// documents the behaviour and each refusal.
///
/// # Errors
///
/// [`XfaFillError`] when the field cannot be written; nothing changes.
pub fn fill_xfa_field_at<H: SessionHost + ?Sized>(
    host: &mut H,
    field: &XfaFieldRef,
    value: &str,
    opts: &MergeOptions,
) -> Result<XfaFillOutcome, XfaFillError> {
    let Rewrite {
        id,
        dict,
        bytes,
        outcome,
    } = plan_xfa_rewrite(host.core(), field, value, opts)?;
    let after = xfa_packet_stream(host.core_mut(), dict, &bytes);
    let objects = vec![ObjectWrite {
        id,
        before: host.core().state.get(&id).cloned(),
        after: Some(Object::Stream(after)),
    }];
    apply::commit(
        host,
        Command {
            kind: CommandKind::FillXfaField,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(outcome)
}
