//! Signing INTO a pre-placed empty `/FT /Sig` field (`Pass 10.13`).

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, Rect};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

use super::{SignEditError, SignVerbError};
use crate::sign::apply::{self, FieldLock, SignApplyError, SignRequest};

/// A pre-placed empty signature field the request asked to sign INTO: its
/// dictionary as it stands, where its widget lives, and what its `/Lock` and
/// `/SV` asked for.
pub(super) struct ReusedSigField {
    pub(super) id: ObjId,
    pub(super) dict: Dict,
    pub(super) rect: Rect,
    pub(super) page_id: ObjId,
    pub(super) lock: Option<FieldLock>,
    pub(super) notes: Vec<String>,
}

/// Resolve the existing field `id` named `name` for signing INTO.
///
/// Every refusal that concerns the field happens here, before any object
/// number is allocated.
pub(super) fn reusable_sig_field(
    core: &SessionCore,
    id: ObjId,
    name: &str,
    request: &SignRequest,
) -> Result<ReusedSigField, SignVerbError> {
    let dict = core
        .resolved(id)
        .as_dict()
        .cloned()
        .ok_or(SignEditError::NotADictionary { id, key: "field" })?;
    let ft = dict
        .get(b"FT")
        .map(|o| core.resolve(o))
        .and_then(Object::as_name)
        .map(|n| String::from_utf8_lossy(n.as_bytes()).into_owned())
        .unwrap_or_else(|| "unknown".to_owned());
    if ft != "Sig" {
        return Err(SignApplyError::FieldNotSignature {
            name: name.to_owned(),
            field_type: ft,
        }
        .into());
    }
    if dict.contains_key(b"V") {
        return Err(SignApplyError::FieldAlreadySigned {
            name: name.to_owned(),
        }
        .into());
    }
    if dict.contains_key(b"Kids") {
        return Err(SignApplyError::FieldHasKids {
            name: name.to_owned(),
        }
        .into());
    }
    if request.visible.is_some() {
        return Err(SignApplyError::RectRefusedForExistingField {
            name: name.to_owned(),
        }
        .into());
    }
    let rect = widget_rect(core, &dict);
    let page_id = widget_page(core, &dict, id)?;
    let lock = field_lock(core, &dict, name)?;
    let notes = seed_value_notes(core, &dict, name, request)?;
    Ok(ReusedSigField {
        id,
        dict,
        rect,
        page_id,
        lock,
        notes,
    })
}

fn widget_rect(core: &SessionCore, dict: &Dict) -> Rect {
    dict.get(b"Rect")
        .map(|o| core.resolve(o))
        .and_then(Object::as_array)
        .and_then(|a| {
            let n: Vec<f64> = a
                .iter()
                .filter_map(|o| core.resolve(o).as_number())
                .collect();
            match n[..] {
                [x0, y0, x1, y1] => Some(Rect {
                    llx: x0.min(x1),
                    lly: y0.min(y1),
                    urx: x0.max(x1),
                    ury: y0.max(y1),
                }),
                _ => None,
            }
        })
        .unwrap_or(Rect {
            llx: 0.0,
            lly: 0.0,
            urx: 0.0,
            ury: 0.0,
        })
}

/// The page: `/P` when the widget carries it, else the page whose `/Annots`
/// lists it (§12.5.2 makes `/P` optional).
fn widget_page(core: &SessionCore, dict: &Dict, id: ObjId) -> Result<ObjId, SignVerbError> {
    if let Some(Object::Reference(p)) = dict.get(b"P") {
        return Ok(*p);
    }
    let slots = page_tree::page_slots(core).map_err(SignEditError::from)?;
    slots
        .iter()
        .find(|s| {
            pdfcer_annot::annot::page_annotations(core, s.id)
                .iter()
                .any(|a| a.id == Some(id))
        })
        .map(|s| s.id)
        .or_else(|| slots.first().map(|s| s.id))
        .ok_or_else(|| SignApplyError::PageOutOfRange { page: 0, count: 0 }.into())
}

/// `/Lock` (Table 233): honoured by copying Action/Fields into a /FieldMDP
/// transform at signing time — never ignored.
fn field_lock(
    core: &SessionCore,
    dict: &Dict,
    name: &str,
) -> Result<Option<FieldLock>, SignVerbError> {
    let Some(Object::Dict(l)) = dict.get(b"Lock").map(|o| core.resolve(o)) else {
        return Ok(None);
    };
    let action = l
        .get(b"Action")
        .map(|o| core.resolve(o))
        .and_then(Object::as_name)
        .map(|n| String::from_utf8_lossy(n.as_bytes()).into_owned())
        .unwrap_or_else(|| "All".to_owned());
    if !matches!(action.as_str(), "All" | "Include" | "Exclude") {
        return Err(SignApplyError::SeedValueUnevaluable {
            name: name.to_owned(),
            what: format!("/Lock /Action /{action} is not All, Include or Exclude (Table 233)"),
        }
        .into());
    }
    let fields: Vec<String> = match l.get(b"Fields").map(|o| core.resolve(o)) {
        Some(Object::Array(a)) => a
            .iter()
            .filter_map(|o| match core.resolve(o) {
                Object::String(b) => Some(crate::textstring::decode_text_string(b).text),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    if action != "All" && fields.is_empty() {
        return Err(SignApplyError::SeedValueUnevaluable {
            name: name.to_owned(),
            what: format!("/Lock /Action /{action} names no /Fields (Table 233 requires them)"),
        }
        .into());
    }
    Ok(Some(FieldLock { action, fields }))
}

/// `/SV` (Table 234): every constraint honoured, checked, or refused.
fn seed_value_notes(
    core: &SessionCore,
    dict: &Dict,
    name: &str,
    request: &SignRequest,
) -> Result<Vec<String>, SignVerbError> {
    let Some(Object::Dict(sv)) = dict.get(b"SV").map(|o| core.resolve(o)) else {
        return Ok(Vec::new());
    };
    // Resolve one level so the evaluator sees direct values.
    let mut direct = Dict::new();
    for (k, v) in sv.iter() {
        direct.insert(k.clone(), core.resolve(v).clone());
    }
    let algorithm = request
        .algorithm
        .unwrap_or(crate::sign::SignatureAlgorithm::RsaPkcs1v15Sha256);
    Ok(apply::check_seed_value(name, &direct, request, algorithm)?)
}

/// The AcroForm write that sets `/SigFlags 3` WITHOUT registering a field —
/// for a signature written into a field that is already in `/Fields`. The
/// indirect `/AcroForm` when there is one, else the catalog.
pub(super) fn acroform_sigflags_write(core: &SessionCore) -> Result<ObjectWrite, SignEditError> {
    let catalog_id = core.catalog_id().ok_or(SignEditError::NotADictionary {
        id: ObjId::new(0, 0),
        key: "Root",
    })?;
    let catalog = core
        .resolved(catalog_id)
        .as_dict()
        .ok_or(SignEditError::NotADictionary {
            id: catalog_id,
            key: "AcroForm",
        })?
        .clone();
    match catalog.get(b"AcroForm").cloned() {
        Some(Object::Reference(af_id)) => {
            let mut af = core
                .resolved(af_id)
                .as_dict()
                .ok_or(SignEditError::NotADictionary {
                    id: af_id,
                    key: "AcroForm",
                })?
                .clone();
            af.insert(Name::from(b"SigFlags"), Object::Integer(3));
            Ok(ObjectWrite {
                id: af_id,
                before: core.state.get(&af_id).cloned(),
                after: Some(Object::Dict(af)),
            })
        }
        other => {
            let mut cat = catalog;
            let mut af = match other {
                Some(Object::Dict(d)) => d,
                _ => Dict::new(),
            };
            af.insert(Name::from(b"SigFlags"), Object::Integer(3));
            cat.insert(Name::from(b"AcroForm"), Object::Dict(af));
            Ok(ObjectWrite {
                id: catalog_id,
                before: core.state.get(&catalog_id).cloned(),
                after: Some(Object::Dict(cat)),
            })
        }
    }
}
