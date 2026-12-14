//! The signature dictionary and the signature field a signing stages.

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::Rect;
use pdfcer_session::session::SessionCore;

use super::name_object;
use super::reuse::ReusedSigField;
use super::{SignEditError, SignVerbError};
use crate::sign::apply::{self, SignRequest};
use crate::textstring::encode_text_string;

/// `/Type /TransformParams` plus the reference dictionary around it:
/// `/Type /SigRef /TransformMethod <method> /TransformParams <params>`.
fn sig_ref(method: &[u8], params: Dict) -> Dict {
    let mut sigref = Dict::new();
    sigref.insert(Name::from(b"Type"), name_object(b"SigRef"));
    sigref.insert(Name::from(b"TransformMethod"), name_object(method));
    sigref.insert(Name::from(b"TransformParams"), Object::Dict(params));
    sigref
}

/// The DocMDP transform (§12.8.2.2, Tables 253/254). `/V /1.2` is a NAME, not
/// a number (Table 254's own note); the `DigestMethod`/`DigestValue` entries of
/// the reference dictionary are omitted — deprecated in PDF 2.0 (ISO 32000-2
/// corrigendum #117).
fn doc_mdp_reference(p: u8) -> Dict {
    let mut params = Dict::new();
    params.insert(Name::from(b"Type"), name_object(b"TransformParams"));
    params.insert(Name::from(b"P"), Object::Integer(i64::from(p)));
    params.insert(Name::from(b"V"), name_object(b"1.2"));
    sig_ref(b"DocMDP", params)
}

/// A reused field's `/Lock` (Table 233) as a `/FieldMDP` reference (§12.8.2.4,
/// Table 256): `Action`/`Fields` COPIED from the lock (direct objects: a
/// signature dictionary under a byte-range signature holds no references),
/// `/Data` the catalog, the object the field-value analysis runs on.
fn field_mdp_reference(core: &SessionCore, lock: &apply::FieldLock) -> Result<Dict, SignEditError> {
    let catalog_id = core.catalog_id().ok_or(SignEditError::NotADictionary {
        id: ObjId::new(0, 0),
        key: "Root",
    })?;
    let mut params = Dict::new();
    params.insert(Name::from(b"Type"), name_object(b"TransformParams"));
    params.insert(Name::from(b"Action"), name_object(lock.action.as_bytes()));
    if !lock.fields.is_empty() {
        params.insert(
            Name::from(b"Fields"),
            Object::Array(
                lock.fields
                    .iter()
                    .map(|f| Object::String(encode_text_string(f)))
                    .collect(),
            ),
        );
    }
    params.insert(Name::from(b"V"), name_object(b"1.2"));
    let mut sigref = sig_ref(b"FieldMDP", params);
    sigref.insert(Name::from(b"Data"), Object::Reference(catalog_id));
    Ok(sigref)
}

/// The signature dictionary (Table 252) with a zeroed `/Contents` hole and
/// sentinel `/ByteRange`, and no `/Cert` (PAdES `PB-N1`).
pub(super) fn signature_dict(
    core: &SessionCore,
    request: &SignRequest,
    reuse: Option<&ReusedSigField>,
) -> Result<Dict, SignVerbError> {
    let mut sig = Dict::new();
    sig.insert(Name::from(b"Type"), name_object(b"Sig"));
    sig.insert(Name::from(b"Filter"), name_object(b"Adobe.PPKLite"));
    sig.insert(
        Name::from(b"SubFilter"),
        Object::Name(Name::from(request.sub_filter.name())),
    );
    sig.insert(
        Name::from(b"ByteRange"),
        Object::Array(vec![
            Object::Integer(0),
            Object::Integer(apply::BYTE_RANGE_SENTINEL),
            Object::Integer(apply::BYTE_RANGE_SENTINEL),
            Object::Integer(apply::BYTE_RANGE_SENTINEL),
        ]),
    );
    // All-zero bytes are non-printable, so the serializer emits the
    // hexadecimal form: `<` + 2·reserve zeros + `>` — the hole.
    sig.insert(
        Name::from(b"Contents"),
        Object::String(vec![0u8; request.reserve.max(1)]),
    );
    sig.insert(
        Name::from(b"M"),
        Object::String(request.signing_time.as_bytes().to_vec()),
    );
    let mut references = Vec::new();
    if let Some(level) = request.certify {
        references.push(Object::Dict(doc_mdp_reference(level.p())));
    }
    if let Some(lock) = reuse.and_then(|r| r.lock.as_ref()) {
        references.push(Object::Dict(field_mdp_reference(core, lock)?));
    }
    if !references.is_empty() {
        sig.insert(Name::from(b"Reference"), Object::Array(references));
    }
    for (key, value) in [
        (&b"Name"[..], &request.name),
        (b"Reason", &request.reason),
        (b"Location", &request.location),
        (b"ContactInfo", &request.contact_info),
    ] {
        if let Some(v) = value {
            sig.insert(Name::from(key), Object::String(encode_text_string(v)));
        }
    }
    Ok(sig)
}

/// A created signature widget: a merged `/FT /Sig` field and annotation
/// (`SC-4`), `/Rect [0 0 0 0]` and hidden when the signature is invisible.
pub(super) fn new_field_dict(field_name: &str, rect: Rect, page_id: ObjId, visible: bool) -> Dict {
    let mut field = Dict::new();
    field.insert(Name::from(b"Type"), name_object(b"Annot"));
    field.insert(Name::from(b"Subtype"), name_object(b"Widget"));
    field.insert(Name::from(b"FT"), name_object(b"Sig"));
    field.insert(
        Name::from(b"T"),
        Object::String(encode_text_string(field_name)),
    );
    field.insert(
        Name::from(b"Rect"),
        Object::Array(vec![
            Object::Real(rect.llx),
            Object::Real(rect.lly),
            Object::Real(rect.urx),
            Object::Real(rect.ury),
        ]),
    );
    field.insert(Name::from(b"P"), Object::Reference(page_id));
    field.insert(
        Name::from(b"F"),
        Object::Integer(if visible { 4 } else { 132 }),
    );
    field
}
