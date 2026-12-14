//! `/Info` and XMP verb bodies over the session base (decision 230).
//!
//! Workspace-internal: `pdfcer_core::edit::EditSession` keeps the public
//! methods and each is a one-line delegator mapping [`InfoError`] onto
//! `pdfcer_core::edit::EditError` variant for variant. A verb takes any
//! [`SessionHost`], so the wrapper's commit hooks run exactly as when the
//! body lived in core.

use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::{CommandKind, InfoField};
use pdfcer_session::session::{SessionCore, encryption_forbids};
use pdfcer_session::signature_status::census;

use crate::info::{
    InfoEditOutcome, InfoEntry, InfoKeyProblem, InfoText, InfoValue, MAX_KEY_BYTES,
    ReservedInfoKey, SignedPacket, XmpMirror, XmpSkip, XmpSync, XmpSyncOptions, property_for,
    standard_field,
};
use crate::xmp_rewrite::{self, Change, Failure, Packet, Policy, Property};

/// A refusal from a verb in this module, one variant per
/// `pdfcer_core::edit::EditError` variant of the same name and shape; the
/// meaning and the operator-facing message live on that type.
///
/// Workspace-internal. Exhaustive on purpose, so core's `From` impl fails to
/// compile when a variant is added here without its counterpart.
#[derive(Debug, Clone)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum InfoError {
    DocumentEncrypted,
    InfoKeyReserved { key: ReservedInfoKey },
    InvalidInfoKey { problem: InfoKeyProblem },
    NotADictionary { id: ObjId, key: &'static str },
    ObjectNumbersExhausted,
    ObjectCreationWouldExposeHiddenObjects { count: usize },
}

/// The catalog's `/Metadata`, as far as it resolves.
pub enum Metadata {
    /// No packet.
    Absent,
    /// `/Metadata` is not a stream.
    Malformed,
    /// The packet stream.
    Stream(ObjId, Stream),
}

/// The planned `/Info` write, and the trailer change when it creates one.
struct InfoWrite {
    write: ObjectWrite,
    trailer: Option<(Dict, Dict)>,
}

/// The `/Info` object id from the **working** trailer, so a just-created
/// dictionary is visible immediately.
#[must_use]
pub fn info_id(core: &SessionCore) -> Option<ObjId> {
    core.trailer.get(b"Info").and_then(Object::as_reference)
}

/// The catalog's `/Metadata` as it is now.
#[must_use]
pub fn metadata(core: &SessionCore) -> Metadata {
    let catalog = core
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .and_then(|id| core.value(id))
        .and_then(Object::as_dict);
    let Some(entry) = catalog.and_then(|c| c.get(b"Metadata")) else {
        return Metadata::Absent;
    };
    match entry.as_reference().map(|id| (id, core.value(id))) {
        Some((id, Some(Object::Stream(s)))) => Metadata::Stream(id, s.clone()),
        // §7.3.10: a reference to nothing is null, i.e. no packet.
        Some((_, None | Some(Object::Null))) => Metadata::Absent,
        _ => Metadata::Malformed,
    }
}

/// `dict`'s stream carrying `data` with no filter (`XP-A3`: a packet should
/// be readable by a tool that only scans bytes).
pub fn unfiltered_stream(core: &mut SessionCore, mut dict: Dict, data: &[u8]) -> Stream {
    for key in [&b"Filter"[..], b"DecodeParms", b"DL"] {
        dict.remove(key);
    }
    dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(data.len()).unwrap_or(i64::MAX)),
    );
    Stream {
        dict,
        data_span: core.stage_bytes(data),
    }
}

/// Set or clear one standard `/Info` field, keeping the XMP packet in step.
///
/// # Errors
///
/// See `EditSession::set_info_field`.
pub fn set_info_field<H: SessionHost + ?Sized>(
    host: &mut H,
    options: XmpSyncOptions,
    field: InfoField,
    value: Option<&str>,
) -> Result<InfoEditOutcome, InfoError> {
    let kind = match value {
        Some(_) => CommandKind::SetInfoField(field),
        None => CommandKind::ClearInfoField(field),
    };
    edit_info(host, options, field.key(), value, kind)
}

/// Set or clear any `/Info` entry by key.
///
/// # Errors
///
/// See `EditSession::set_info_entry`.
pub fn set_info_entry<H: SessionHost + ?Sized>(
    host: &mut H,
    options: XmpSyncOptions,
    key: &[u8],
    value: Option<&str>,
) -> Result<InfoEditOutcome, InfoError> {
    if let Some(key) = ReservedInfoKey::from_key(key) {
        return Err(InfoError::InfoKeyReserved { key });
    }
    let problem = if key.is_empty() {
        Some(InfoKeyProblem::Empty)
    } else if key.contains(&0) {
        Some(InfoKeyProblem::ContainsNul)
    } else if key.len() > MAX_KEY_BYTES {
        Some(InfoKeyProblem::TooLong)
    } else {
        None
    };
    if let Some(problem) = problem {
        return Err(InfoError::InvalidInfoKey { problem });
    }
    let kind = match (standard_field(key), value) {
        (Some(f), Some(_)) => CommandKind::SetInfoField(f),
        (Some(f), None) => CommandKind::ClearInfoField(f),
        (None, Some(_)) => CommandKind::SetInfoEntry,
        (None, None) => CommandKind::ClearInfoEntry,
    };
    edit_info(host, options, key, value, kind)
}

/// Every `/Info` entry with its full value, in dictionary order. An
/// indirect value is resolved one level.
#[must_use]
pub fn info_entries(core: &SessionCore) -> Vec<InfoEntry> {
    let Some(Object::Dict(dict)) = info_id(core).and_then(|id| core.value(id)) else {
        return Vec::new();
    };
    dict.iter()
        .map(|(key, value)| {
            let value = match value {
                Object::Reference(id) => core.value(*id).unwrap_or(&Object::Null),
                v => v,
            };
            let value = match value {
                Object::String(bytes) => InfoValue::Text(InfoText::decode(bytes)),
                Object::Name(name) => InfoValue::Name(name.as_bytes().to_vec()),
                _ => InfoValue::Other,
            };
            InfoEntry {
                key: key.as_bytes().to_vec(),
                value,
            }
        })
        .collect()
}

fn edit_info<H: SessionHost + ?Sized>(
    host: &mut H,
    options: XmpSyncOptions,
    key: &[u8],
    value: Option<&str>,
    kind: CommandKind,
) -> Result<InfoEditOutcome, InfoError> {
    if encryption_forbids(&host.core().base, &[PermissionBit::ModifyContents]) {
        return Err(InfoError::DocumentEncrypted);
    }
    let info = plan_info_write(host.core(), key, value)?;
    let (xmp, xmp_write) = plan_xmp_write(host.core_mut(), options, key, value);
    let outcome = InfoEditOutcome {
        info_changed: info.is_some(),
        xmp,
    };
    if info.is_none() && xmp_write.is_none() {
        return Ok(outcome);
    }
    let mut objects = Vec::with_capacity(2);
    let mut trailer = None;
    if let Some(info) = info {
        if info.trailer.is_some() {
            let core = host.core_mut();
            core.next_number = core.next_number.and_then(|n| n.checked_add(1));
        }
        objects.push(info.write);
        trailer = info.trailer;
    }
    objects.extend(xmp_write);
    apply::commit(
        host,
        Command {
            kind,
            objects,
            removals: Vec::new(),
            trailer,
        },
    );
    Ok(outcome)
}

/// The `/Info` write for this edit, or `None` when `/Info` already says it.
fn plan_info_write(
    core: &SessionCore,
    key: &[u8],
    value: Option<&str>,
) -> Result<Option<InfoWrite>, InfoError> {
    let Some(id) = info_id(core) else {
        return value.map(|text| plan_new_info(core, key, text)).transpose();
    };
    let Some(Object::Dict(current)) = core.value(id) else {
        // Clearing on a malformed /Info is already true; setting must
        // refuse rather than overwrite whatever is really there.
        return match value {
            None => Ok(None),
            Some(_) => Err(InfoError::NotADictionary {
                id,
                key: standard_field(key).map_or("Info", InfoField::as_str),
            }),
        };
    };
    let mut updated = current.clone();
    match value {
        Some(text) => updated.insert(Name::from(key), Object::String(encode_text_string(text))),
        None => {
            updated.remove(key);
        }
    }
    if updated == *current {
        return Ok(None);
    }
    Ok(Some(InfoWrite {
        write: ObjectWrite {
            id,
            before: core.state.get(&id).cloned(),
            after: Some(Object::Dict(updated)),
        },
        trailer: None,
    }))
}

/// A new `/Info` holding one entry, and the trailer reference to it.
fn plan_new_info(core: &SessionCore, key: &[u8], text: &str) -> Result<InfoWrite, InfoError> {
    // Creating an object raises /Size, which would expose every entry this
    // file's /Size suppresses; see `Document::suppressed_object_count`.
    let suppressed = core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(InfoError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
    }
    let id = ObjId::new(
        core.next_number.ok_or(InfoError::ObjectNumbersExhausted)?,
        0,
    );
    let mut info = Dict::new();
    info.insert(Name::from(key), Object::String(encode_text_string(text)));
    let mut trailer_after = core.trailer.clone();
    trailer_after.insert(Name::from(b"Info"), Object::Reference(id));
    Ok(InfoWrite {
        write: ObjectWrite {
            id,
            before: None,
            after: Some(Object::Dict(info)),
        },
        trailer: Some((core.trailer.clone(), trailer_after)),
    })
}

/// What happens to the XMP copy, and the metadata stream write when it
/// changes. Stages the new packet bytes only when it returns a write.
fn plan_xmp_write(
    core: &mut SessionCore,
    options: XmpSyncOptions,
    key: &[u8],
    value: Option<&str>,
) -> (XmpSync, Option<ObjectWrite>) {
    let property = property_for(key);
    let name = property.as_ref().map(Property::qualified);
    let skip = |reason| XmpSync::Skipped {
        property: name.clone(),
        reason,
    };
    let (id, stream) = match metadata(core) {
        Metadata::Absent => return (XmpSync::NoPacket, None),
        Metadata::Malformed => return (skip(XmpSkip::Unreadable), None),
        Metadata::Stream(id, stream) => (id, stream),
    };
    let Some(property) = property else {
        return (skip(XmpSkip::Unrepresentable), None);
    };
    if options.mirror == XmpMirror::Never {
        return (skip(XmpSkip::Off), None);
    }
    if options.signed == SignedPacket::Leave && census(&*core).any() {
        return (skip(XmpSkip::Signed), None);
    }
    let decoded = core
        .view()
        .slice(stream.data_span)
        .and_then(|raw| pdfcer_model::filters::decode_stream(&stream.dict, raw).ok());
    let custom = standard_field(key).is_none();
    let rewritten = match decoded {
        Some(bytes) => rewrite_packet(&bytes, &property, value, options, custom),
        None => Err(XmpSkip::Unreadable),
    };
    let property = property.qualified();
    match rewritten {
        Err(reason) => (skip(reason), None),
        Ok(None) => (XmpSync::InStep { property }, None),
        Ok(Some(bytes)) => {
            let write = ObjectWrite {
                id,
                before: core.state.get(&id).cloned(),
                after: Some(Object::Stream(unfiltered_stream(core, stream.dict, &bytes))),
            };
            (XmpSync::Updated { property }, Some(write))
        }
    }
}

/// The packet's new bytes, `None` when it already says this, or why it
/// cannot be updated.
fn rewrite_packet(
    bytes: &[u8],
    property: &Property,
    value: Option<&str>,
    options: XmpSyncOptions,
    custom: bool,
) -> Result<Option<Vec<u8>>, XmpSkip> {
    let unreadable = |_: Failure| XmpSkip::Unreadable;
    let packet = Packet::read(bytes).map_err(unreadable)?;
    let part = xmp_rewrite::pdfa_part(packet.text).map_err(unreadable)?;
    if let Some(part @ 1..=3) = part.filter(|_| custom) {
        return Err(XmpSkip::PdfaCustomKey { part });
    }
    let authors = match part {
        Some(1) => crate::info::AuthorItems::Whole,
        _ => options.authors,
    };
    let policy = Policy {
        languages: options.languages,
        authors,
    };
    match xmp_rewrite::rewrite(packet.text, property, value, policy) {
        Ok(Change::InStep) => Ok(None),
        Ok(Change::Rewritten(text)) => Ok(Some(packet.encode(&text))),
        Err(Failure::Unreadable) => Err(XmpSkip::Unreadable),
        Err(Failure::Unrepresentable) => Err(XmpSkip::Unrepresentable),
    }
}
