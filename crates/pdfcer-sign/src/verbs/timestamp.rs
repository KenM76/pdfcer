//! Adding an RFC 3161 document time-stamp (PAdES B-LTA's archive stamp) as
//! one incremental update.

use pdfcer_forms::forms;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree;
use pdfcer_model::writer::SaveOptions;
use pdfcer_session::apply as session_apply;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::{SessionCore, encryption_forbids};

use super::sign_dict::new_field_dict;
use super::sign_finish::self_verify;
use super::{SignEditError, SignHost, SignVerbError, alloc, name_object};
use crate::sign::apply::{self, SignApplyError};
use crate::sign::timestamp::{
    self as ts, DocTimestampReport, DocTimestampReportParts, DocTimestampRequest,
    TimestampAuthority, TimestampError,
};
use crate::signature::census;

/// Workspace-internal body of `SigningMut::add_document_timestamp`: see that
/// for the contract.
///
/// # Errors
///
/// As that verb.
pub fn add_document_timestamp<H: SignHost + ?Sized>(
    host: &mut H,
    authority: &dyn TimestampAuthority,
    request: &DocTimestampRequest,
    options: &SaveOptions,
) -> Result<(Vec<u8>, DocTimestampReport), SignVerbError> {
    guards(host)?;
    let prior_signatures = census(host.core()).signatures;
    let dss_present = host
        .core()
        .catalog_dict()
        .is_some_and(|c| c.contains_key(b"DSS"));
    let field_name = pick_field_name(host.core(), request)?;
    let slots = page_tree::page_slots(host.core()).map_err(SignEditError::from)?;
    let page_id = slots
        .first()
        .map(|s| s.id)
        .ok_or(SignApplyError::PageOutOfRange { page: 0, count: 0 })?;

    let reserve = request.reserve.max(1);
    let sig_id = alloc(host)?;
    let field_id = alloc(host)?;
    let objects = stage_objects(
        host,
        &field_name,
        reserve,
        page_id,
        &slots,
        [sig_id, field_id],
    )?;
    session_apply::commit(
        host,
        Command {
            kind: CommandKind::AddSignatureField,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );

    let (mut bytes, save) = host.to_incremental_bytes(options)?;
    let revision_start = host.core().base.bytes().len();
    let hole = apply::locate_hole(&bytes, revision_start, sig_id, reserve)?;
    let byte_range = apply::patch_byte_range(&mut bytes, hole);
    let query = ts::build_request(request.digest.hash(), &covered_bytes(&bytes, hole))?;
    let response = authority
        .time_stamp(&query.der)
        .map_err(TimestampError::Transport)?;
    let (token, info) = ts::accept_response(&response, &query)?;
    apply::back_patch(&mut bytes, hole, &token)?;
    self_verify(
        host.core(),
        &bytes,
        &field_name,
        "the time-stamped bytes did not re-parse",
        &|_| "the verifier found no signature named".to_owned(),
    )?;

    let pades_level = (prior_signatures > 0 && dss_present).then_some("B-LTA");
    Ok((
        bytes,
        DocTimestampReport::from(DocTimestampReportParts {
            field_name,
            signature_id: sig_id,
            byte_range,
            reserved_bytes: reserve,
            timestamp: info,
            prior_signatures,
            dss_present,
            pades_level,
            self_verified: true,
            notes: vec![level_note(prior_signatures, dss_present)],
            rc4_keystream_reused: save.rc4_keystream_reused,
        }),
    ))
}

/// The bytes the time-stamp covers: everything but the `/Contents` hole.
fn covered_bytes(bytes: &[u8], hole: apply::Hole) -> Vec<u8> {
    [
        bytes.get(..hole.start).unwrap_or(&[]),
        bytes.get(hole.end..).unwrap_or(&[]),
    ]
    .concat()
}

/// The refusals that need no allocation.
fn guards<H: SignHost + ?Sized>(host: &H) -> Result<(), SignVerbError> {
    if host.redaction_pending() {
        return Err(SignApplyError::RedactionPending.into());
    }
    if encryption_forbids(&host.core().base, &[PermissionBit::ModifyContents]) {
        return Err(SignApplyError::Encrypted.into());
    }
    if host.core().base.loaded_via_recovery() {
        return Err(SignApplyError::RecoveredBase.into());
    }
    Ok(())
}

/// The writes of the stamp: its signature dictionary, its field, the page's
/// `/Annots`, and the AcroForm registration with `/SigFlags 3`.
fn stage_objects<H: SignHost + ?Sized>(
    host: &mut H,
    field_name: &str,
    reserve: usize,
    page_id: ObjId,
    slots: &[page_tree::PageSlot],
    [sig_id, field_id]: [ObjId; 2],
) -> Result<Vec<ObjectWrite>, SignVerbError> {
    let mut field = new_field_dict(field_name, zero_rect(), page_id, false);
    field.insert(Name::from(b"V"), Object::Reference(sig_id));
    let mut objects = vec![
        ObjectWrite {
            id: sig_id,
            before: None,
            after: Some(Object::Dict(stamp_dict(reserve))),
        },
        ObjectWrite {
            id: field_id,
            before: None,
            after: Some(Object::Dict(field)),
        },
    ];
    objects.extend(pdfcer_annot::verbs::annots_append(
        host.core_mut(),
        page_id,
        &[field_id],
        slots,
    )?);
    let (mut af_write, held) = host.register_field(field_id)?;
    if let Some(Object::Dict(d)) = &mut af_write.after {
        if let Some(Object::Dict(inline)) = d.get(b"AcroForm").cloned() {
            let mut inline = inline;
            inline.insert(Name::from(b"SigFlags"), Object::Integer(3));
            d.insert(Name::from(b"AcroForm"), Object::Dict(inline));
        } else {
            d.insert(Name::from(b"SigFlags"), Object::Integer(3));
        }
    }
    objects.push(af_write);
    objects.extend(held);
    Ok(objects)
}

fn zero_rect() -> page_tree::Rect {
    page_tree::Rect {
        llx: 0.0,
        lly: 0.0,
        urx: 0.0,
        ury: 0.0,
    }
}

/// The requested field name (refused when taken or dotted), else the first
/// free `SignatureN`.
fn pick_field_name(
    core: &SessionCore,
    request: &DocTimestampRequest,
) -> Result<String, SignVerbError> {
    let existing: Vec<String> = forms::parse_acroform(core)
        .map(|f| {
            f.fields
                .into_iter()
                .map(|x| x.fully_qualified_name)
                .collect()
        })
        .unwrap_or_default();
    Ok(match &request.field_name {
        Some(n) if existing.contains(n) => {
            return Err(SignApplyError::FieldNameTaken { name: n.clone() }.into());
        }
        Some(n) => {
            pdfcer_forms::forms_author::validate_partial_name(n)
                .map_err(SignEditError::FieldAuthoring)?;
            n.clone()
        }
        None => (1usize..)
            .map(|i| format!("Signature{i}"))
            .find(|c| !existing.contains(c))
            .unwrap_or_default(),
    })
}

/// The `/Type /DocTimeStamp` dictionary with a zeroed `/Contents` hole.
fn stamp_dict(reserve: usize) -> Dict {
    let mut sig = Dict::new();
    sig.insert(Name::from(b"Type"), name_object(b"DocTimeStamp"));
    sig.insert(Name::from(b"Filter"), name_object(b"Adobe.PPKLite"));
    sig.insert(Name::from(b"SubFilter"), name_object(b"ETSI.RFC3161"));
    sig.insert(
        Name::from(b"ByteRange"),
        Object::Array(vec![
            Object::Integer(0),
            Object::Integer(apply::BYTE_RANGE_SENTINEL),
            Object::Integer(apply::BYTE_RANGE_SENTINEL),
            Object::Integer(apply::BYTE_RANGE_SENTINEL),
        ]),
    );
    sig.insert(Name::from(b"Contents"), Object::String(vec![0u8; reserve]));
    sig
}

fn level_note(prior_signatures: usize, dss_present: bool) -> String {
    match (prior_signatures, dss_present) {
        (0, _) => "the document had no signature, so this stamp archives none; it is a valid document time-stamp, not a PAdES level".to_owned(),
        (_, false) => "no /DSS was present, so the earlier signatures carry no validation material under this stamp; add validation material (PAdES B-LT) before stamping for B-LTA".to_owned(),
        (n, true) => format!("B-LTA: {n} earlier signature(s) and a /DSS are covered; pdfcer did not check the DSS holds every certificate and revocation value they need (EN 319 142-1 requirement x)"),
    }
}
