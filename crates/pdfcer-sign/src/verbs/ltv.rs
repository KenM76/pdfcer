//! Adding long-term validation material (PAdES B-LT) to the document
//! security store: ETSI EN 319 142-1 §5.4.2.2; ISO 32000-2 §12.8.4.3.

use std::collections::HashSet;

use pdfcer_forms::forms::{self, FieldType};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::filters::decode_stream;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::view::StreamSource;
use pdfcer_session::apply as session_apply;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::{SessionCore, encryption_forbids};

use super::{SignEditError, SignHost};
use crate::sign::ltv::{self, DssReport, MaterialKind, ValidationMaterial};
use crate::signature::census;
use crate::signature_verify::MAX_DSS_ITEMS;

/// One blob to add: its kind, bytes and whether it came from a signature's CMS.
type Incoming = (MaterialKind, Vec<u8>, bool);
/// One `/DSS` array: its kind, the indirect object holding it (if any), items.
type DssArray = (MaterialKind, Option<ObjId>, Vec<Object>);

/// Every certificate embedded in every signature's CMS.
fn signature_certificates(core: &SessionCore) -> Vec<Vec<u8>> {
    let Some(form) = forms::parse_acroform(core) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for field in &form.fields {
        if field.field_type != Some(FieldType::Signature) {
            continue;
        }
        let Some(Object::String(contents)) = core
            .resolved(field.id)
            .as_dict()
            .and_then(|d| d.get(b"V"))
            .map(|o| core.resolve(o))
            .and_then(Object::as_dict)
            .and_then(|v| v.get(b"Contents"))
            .map(|o| core.resolve(o))
        else {
            continue;
        };
        let Some((outer, _)) = crate::asn1::read(contents) else {
            continue;
        };
        if let Some(sd) = crate::cms::parse_signed_data(outer.raw) {
            out.extend(sd.certificates.iter().map(|c| c.to_vec()));
        }
    }
    out
}

/// The refusals that need no allocation.
fn guard(core: &SessionCore, material: &ValidationMaterial) -> Result<(), SignEditError> {
    if encryption_forbids(&core.base, &[PermissionBit::ModifyContents]) {
        return Err(SignEditError::DocumentEncrypted);
    }
    let suppressed = core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(SignEditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
    }
    let found = census(core);
    if found.signatures == 0 {
        return Err(SignEditError::NoSignatureToValidate);
    }
    if found.certifications > 0
        && found.certification_permission == Some(1)
        && !material.allows_under_no_changes_certification()
    {
        return Err(SignEditError::DssUnderNoChangesCertification);
    }
    Ok(())
}

/// The supplied blobs, validated (nothing is written yet), then the
/// signatures' own certificates.
fn incoming(
    core: &SessionCore,
    material: &ValidationMaterial,
    report: &mut DssReport,
) -> Result<Vec<Incoming>, SignEditError> {
    let mut incoming: Vec<Incoming> = Vec::new();
    for (kind, blobs) in material.supplied() {
        for (index, der) in blobs.iter().enumerate() {
            let (bytes, wrapped) = ltv::check_blob(kind, der).map_err(|reason| {
                SignEditError::ValidationMaterialUnreadable {
                    kind,
                    index,
                    reason,
                }
            })?;
            if wrapped {
                report.ocsps_wrapped = report.ocsps_wrapped.saturating_add(1);
            }
            incoming.push((kind, bytes, false));
        }
    }
    if material.includes_signature_certificates() {
        for der in signature_certificates(core) {
            incoming.push((MaterialKind::Certificate, der, true));
        }
    }
    Ok(incoming)
}

/// The current `/DSS`: where it lives (`None` id when direct or absent) and
/// its entries.
fn current_dss(core: &SessionCore, catalog: &Dict) -> (Option<ObjId>, Dict) {
    match catalog.get(b"DSS") {
        Some(Object::Reference(id)) => match core.resolved(*id).as_dict() {
            Some(d) => (Some(*id), d.clone()),
            None => (None, Dict::new()),
        },
        Some(Object::Dict(d)) => (None, d.clone()),
        _ => (None, Dict::new()),
    }
}

/// What each `/DSS` array holds now, and the decoded bytes of every blob it
/// holds (so duplicates are skipped).
fn existing_arrays(
    core: &SessionCore,
    dss: &Dict,
    report: &mut DssReport,
) -> (Vec<DssArray>, HashSet<Vec<u8>>) {
    let source = StreamSource::Split {
        base: core.base.bytes(),
        staged: &core.staging,
    };
    let mut seen: HashSet<Vec<u8>> = HashSet::new();
    let mut arrays: Vec<DssArray> = Vec::new();
    for kind in [
        MaterialKind::Certificate,
        MaterialKind::Crl,
        MaterialKind::Ocsp,
    ] {
        let (array_id, items) = match dss.get(kind.dss_key()) {
            Some(Object::Reference(id)) => match core.resolved(*id) {
                Object::Array(a) => (Some(*id), a.clone()),
                _ => (None, Vec::new()),
            },
            Some(Object::Array(a)) => (None, a.clone()),
            _ => (None, Vec::new()),
        };
        for item in items.iter().take(MAX_DSS_ITEMS) {
            if let Object::Stream(stream) = core.resolve(item)
                && let Some(raw) = source.slice(stream.data_span)
                && let Ok(bytes) = decode_stream(&stream.dict, raw)
            {
                seen.insert(bytes);
            }
        }
        report.carried_forward = report.carried_forward.saturating_add(items.len());
        arrays.push((kind, array_id, items));
    }
    (arrays, seen)
}

/// Everything `/DSS` needs written once the new blobs are planned.
struct DssPlan {
    catalog_id: ObjId,
    catalog: Dict,
    dss_id: Option<ObjId>,
    new_dss_id: Option<ObjId>,
    dss: Dict,
    arrays: Vec<DssArray>,
}

fn stage_streams(
    core: &mut SessionCore,
    staged: Vec<(ObjId, Vec<u8>)>,
) -> Result<Vec<ObjectWrite>, SignEditError> {
    let mut objects = Vec::new();
    for (id, bytes) in staged {
        core.alloc_number()
            .ok_or(SignEditError::ObjectNumbersExhausted)?;
        let span = core.stage_bytes(&bytes);
        let mut sdict = Dict::new();
        sdict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(bytes.len()).unwrap_or(i64::MAX)),
        );
        objects.push(ObjectWrite {
            id,
            before: None,
            after: Some(Object::Stream(Stream {
                dict: sdict,
                data_span: span,
            })),
        });
    }
    Ok(objects)
}

/// The writes for the grown arrays, the `/DSS` dictionary and (when it is
/// new or direct) the catalog entry that points at it.
fn dss_writes(core: &mut SessionCore, plan: DssPlan) -> Result<Vec<ObjectWrite>, SignEditError> {
    let DssPlan {
        catalog_id,
        catalog,
        dss_id,
        new_dss_id,
        mut dss,
        arrays,
    } = plan;
    let mut objects = Vec::new();
    for (kind, array_id, items) in arrays {
        if items.is_empty() {
            continue;
        }
        match array_id {
            Some(id) => objects.push(ObjectWrite {
                id,
                before: core.state.get(&id).cloned(),
                after: Some(Object::Array(items)),
            }),
            None => {
                dss.insert(Name::from(kind.dss_key()), Object::Array(items));
            }
        }
    }
    let mut updated = catalog;
    match (dss_id, new_dss_id) {
        (Some(id), _) => objects.push(ObjectWrite {
            id,
            before: core.state.get(&id).cloned(),
            after: Some(Object::Dict(dss)),
        }),
        (None, Some(id)) => {
            core.alloc_number()
                .ok_or(SignEditError::ObjectNumbersExhausted)?;
            objects.push(ObjectWrite {
                id,
                before: None,
                after: Some(Object::Dict(dss)),
            });
            updated.insert(Name::from(b"DSS"), Object::Reference(id));
            objects.push(catalog_write(core, catalog_id, updated));
        }
        (None, None) => {
            updated.insert(Name::from(b"DSS"), Object::Dict(dss));
            objects.push(catalog_write(core, catalog_id, updated));
        }
    }
    Ok(objects)
}

fn catalog_write(core: &SessionCore, id: ObjId, catalog: Dict) -> ObjectWrite {
    ObjectWrite {
        id,
        before: core.state.get(&id).cloned(),
        after: Some(Object::Dict(catalog)),
    }
}

/// Workspace-internal body of `SigningMut::add_validation_material`: see that
/// for the contract.
///
/// # Errors
///
/// As that verb.
pub fn add_validation_material<H: SignHost + ?Sized>(
    host: &mut H,
    material: &ValidationMaterial,
) -> Result<DssReport, SignEditError> {
    guard(host.core(), material)?;
    let mut report = DssReport::default();
    let incoming = incoming(host.core(), material, &mut report)?;

    let core = host.core();
    let catalog_id = core.catalog_id().ok_or(SignEditError::NotADictionary {
        id: ObjId::new(0, 0),
        key: "Root",
    })?;
    let catalog = core
        .resolved(catalog_id)
        .as_dict()
        .ok_or(SignEditError::NotADictionary {
            id: catalog_id,
            key: "DSS",
        })?
        .clone();
    let (dss_id, dss) = current_dss(core, &catalog);
    let (mut arrays, mut seen) = existing_arrays(core, &dss, &mut report);

    let mut next = core.next_number;
    let mut staged: Vec<(ObjId, Vec<u8>)> = Vec::new();
    for (kind, bytes, from_signature) in incoming {
        if !seen.insert(bytes.clone()) {
            report.duplicates_skipped = report.duplicates_skipped.saturating_add(1);
            continue;
        }
        let num = next.ok_or(SignEditError::ObjectNumbersExhausted)?;
        next = num.checked_add(1);
        let id = ObjId::new(num, 0);
        if let Some((_, _, items)) = arrays.iter_mut().find(|(k, _, _)| *k == kind) {
            items.push(Object::Reference(id));
        }
        report.record_added(kind, from_signature);
        staged.push((id, bytes));
    }
    if report.is_empty() {
        return Ok(report);
    }
    let new_dss_id = if dss_id.is_none() && !matches!(catalog.get(b"DSS"), Some(Object::Dict(_))) {
        let num = next.ok_or(SignEditError::ObjectNumbersExhausted)?;
        Some(ObjId::new(num, 0))
    } else {
        None
    };

    // Consume the planned numbers and stage the stream bodies.
    let mut objects = stage_streams(host.core_mut(), staged)?;
    let plan = DssPlan {
        catalog_id,
        catalog,
        dss_id,
        new_dss_id,
        dss,
        arrays,
    };
    objects.extend(dss_writes(host.core_mut(), plan)?);
    session_apply::commit(
        host,
        Command {
            kind: CommandKind::AddValidationMaterial,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(report)
}
