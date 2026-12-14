//! Signing the document: PAdES B-B, B-T or `adbe.pkcs7.detached`, as one
//! incremental update.

use pdfcer_forms::forms::{self, AcroForm};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, PageSlot, Rect};
use pdfcer_model::writer::SaveOptions;
use pdfcer_session::apply as session_apply;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::{SessionCore, encryption_forbids};

use super::appearance::stage_signature_appearance;
use super::reuse::{ReusedSigField, acroform_sigflags_write, reusable_sig_field};
use super::sign_dict::{new_field_dict, signature_dict};
use super::sign_finish::{Staged, finish};
use super::{SignEditError, SignHost, SignVerbError, alloc};
use crate::sign::Signer;
use crate::sign::apply::{self, SignApplyError, SignReport, SignRequest};
use crate::sign::timestamp::TimestampAuthority;
use crate::signature::census;

/// Workspace-internal body of `SigningMut::sign` and `sign_with_timestamp`
/// (`authority` present): see those for the contract.
///
/// # Errors
///
/// As those verbs.
pub fn sign<H: SignHost + ?Sized>(
    host: &mut H,
    signer: &dyn Signer,
    authority: Option<&dyn TimestampAuthority>,
    request: &SignRequest,
    options: &SaveOptions,
) -> Result<(Vec<u8>, SignReport), SignVerbError> {
    let prior_signatures = guards(host, request)?;
    let (field_name, reuse) = resolve_field(host.core(), request)?;
    let place = place(host.core(), request, reuse.as_ref())?;

    let algorithm = request
        .algorithm
        .unwrap_or_else(|| signer.default_algorithm());
    let sig_id = alloc(host)?;
    let field_id = match &reuse {
        Some(r) => r.id,
        None => alloc(host)?,
    };

    let sig = signature_dict(host.core(), request, reuse.as_ref())?;
    let mut field = field_dict(&field_name, reuse.as_ref(), &place, sig_id);
    let mut objects = vec![added(sig_id, sig)];

    let (appearance_lines, appearance_image_drawn) = match place.visible {
        Some((_, r)) => visible_appearance(host, signer, request, r, &mut field, &mut objects)?,
        None => (Vec::new(), false),
    };
    objects.push(added(field_id, field));
    if reuse.is_none() {
        objects.extend(pdfcer_annot::verbs::annots_append(
            host.core_mut(),
            place.page_id,
            &[field_id],
            &place.slots,
        )?);
    }
    register(
        host,
        request,
        reuse.is_some(),
        field_id,
        sig_id,
        &mut objects,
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

    finish(
        host,
        signer,
        authority,
        request,
        options,
        Staged {
            sig_id,
            field_name,
            algorithm,
            prior_signatures,
            appearance_lines,
            appearance_image_drawn,
            reuse,
        },
    )
}

/// A write that creates `id` as the dictionary `dict`.
fn added(id: ObjId, dict: Dict) -> ObjectWrite {
    ObjectWrite {
        id,
        before: None,
        after: Some(Object::Dict(dict)),
    }
}

/// The signature field, holding `/V` the signature: the author's own field
/// untouched when reused (but for the value it was placed to receive and
/// the appearance added later), else a new one.
fn field_dict(
    field_name: &str,
    reuse: Option<&ReusedSigField>,
    place: &Placement,
    sig_id: ObjId,
) -> Dict {
    let mut field = match reuse {
        Some(r) => r.dict.clone(),
        None => new_field_dict(
            field_name,
            place.rect,
            place.page_id,
            place.visible.is_some(),
        ),
    };
    field.insert(Name::from(b"V"), Object::Reference(sig_id));
    field
}

/// A visible signature's appearance: the thin frame, the composed lines in
/// standard-14 Helvetica shrunk to fit, and the request's image; refused by
/// name when it does not fit, never clipped. Returns the lines and whether
/// the image was drawn, for the report (rule 4).
fn visible_appearance<H: SignHost + ?Sized>(
    host: &mut H,
    signer: &dyn Signer,
    request: &SignRequest,
    r: Rect,
    field: &mut Dict,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(Vec<String>, bool), SignVerbError> {
    let leaf_subject = signer
        .certificate_chain()
        .first()
        .and_then(|der| crate::cms::parse_certificate(der))
        .map(|c| c.subject)
        .unwrap_or_default();
    let size = ((r.urx - r.llx).max(0.0), (r.ury - r.lly).max(0.0));
    let staged = stage_signature_appearance(host, &leaf_subject, request, size, objects)?;
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Reference(staged.ap_id));
    field.insert(Name::from(b"AP"), Object::Dict(ap));
    Ok((staged.lines, staged.image_drawn))
}

/// Step 1: every named refusal that needs no allocation. Returns how many
/// signatures the document already holds.
fn guards<H: SignHost + ?Sized>(host: &H, request: &SignRequest) -> Result<usize, SignVerbError> {
    if !apply::looks_like_pdf_date(&request.signing_time) {
        return Err(SignApplyError::SigningTimeNotPdfDate {
            given: request.signing_time.clone(),
        }
        .into());
    }
    if host.redaction_pending() {
        return Err(SignApplyError::RedactionPending.into());
    }
    let core = host.core();
    if encryption_forbids(&core.base, &[PermissionBit::ModifyContents]) {
        return Err(SignApplyError::Encrypted.into());
    }
    if core.base.loaded_via_recovery() {
        return Err(SignApplyError::RecoveredBase.into());
    }
    let found = census(core);
    // Table 254: P = 1 permits NO changes; 2 permits form fill-in AND
    // signing; 3 adds annotations. Adding a signature is the act P = 2 exists
    // to allow, so only P = 1 refuses here.
    if found.certification_permission == Some(1) {
        return Err(SignApplyError::CertificationForbids { permission: 1 }.into());
    }
    // A certification is ONE per document and the FIRST signature
    // (§12.8.2.2.1) — refused by name before any allocation.
    if request.certify.is_some() {
        if found.certifications > 0 || found.perms_enforced {
            return Err(SignApplyError::AlreadyCertified {
                permission: found.certification_permission.unwrap_or(2),
            }
            .into());
        }
        if found.signatures > 0 {
            return Err(SignApplyError::CertificationNotFirst {
                existing: found.signatures,
            }
            .into());
        }
    }
    Ok(found.signatures)
}

/// Step 2a: the field name, and the existing empty `/FT /Sig` placeholder it
/// is signed INTO (anything else under that name is refused).
fn resolve_field(
    core: &SessionCore,
    request: &SignRequest,
) -> Result<(String, Option<ReusedSigField>), SignVerbError> {
    let form: Option<AcroForm> = forms::parse_acroform(core);
    let existing: Vec<String> = form
        .as_ref()
        .map(|f| {
            f.fields
                .iter()
                .map(|x| x.fully_qualified_name.clone())
                .collect()
        })
        .unwrap_or_default();
    let Some(n) = &request.field_name else {
        // Acrobat's own convention: Signature1, Signature2, …
        let mut i = 1usize;
        let name = loop {
            let candidate = format!("Signature{i}");
            if !existing.contains(&candidate) {
                break candidate;
            }
            i = i.saturating_add(1);
        };
        return Ok((name, None));
    };
    if !existing.contains(n) {
        // Create path only: an existing name is a fully-qualified name
        // (`Approvals.Engineer` is signable), but a new top-level `/T`
        // containing a period would be unaddressable.
        pdfcer_forms::forms_author::validate_partial_name(n)
            .map_err(SignEditError::FieldAuthoring)?;
        return Ok((n.clone(), None));
    }
    let id = form
        .as_ref()
        .and_then(|f| f.fields.iter().find(|x| &x.fully_qualified_name == n))
        .map(|x| x.id)
        .ok_or_else(|| SignApplyError::FieldNameTaken { name: n.clone() })?;
    Ok((n.clone(), Some(reusable_sig_field(core, id, n, request)?)))
}

/// Where the signature goes: the page, its widget rectangle and whether it
/// is drawn.
struct Placement {
    slots: Vec<PageSlot>,
    /// `(page index, rect)` when the signature is visible.
    visible: Option<(usize, Rect)>,
    rect: Rect,
    page_id: ObjId,
}

/// Step 2b: the page. The rectangle the appearance is laid out in is the
/// request's for a created field, the field's own for a reused one (a reused
/// field with a degenerate rect is an invisible signature).
fn place(
    core: &SessionCore,
    request: &SignRequest,
    reuse: Option<&ReusedSigField>,
) -> Result<Placement, SignVerbError> {
    let slots = page_tree::page_slots(core).map_err(SignEditError::from)?;
    let visible = match reuse {
        Some(r) => {
            let page_index = slots.iter().position(|s| s.id == r.page_id).unwrap_or(0);
            let degenerate = (r.rect.urx - r.rect.llx).abs() < f64::EPSILON
                || (r.rect.ury - r.rect.lly).abs() < f64::EPSILON;
            (!degenerate).then_some((page_index, r.rect))
        }
        None => request.visible,
    };
    let (page_index, rect) = visible.unwrap_or((
        0,
        Rect {
            llx: 0.0,
            lly: 0.0,
            urx: 0.0,
            ury: 0.0,
        },
    ));
    let page_id = match reuse {
        Some(r) => r.page_id,
        None => slots
            .get(page_index)
            .map(|s| s.id)
            .ok_or(SignApplyError::PageOutOfRange {
                page: page_index,
                count: slots.len(),
            })?,
    };
    Ok(Placement {
        slots,
        visible,
        rect,
        page_id,
    })
}

/// Register the field and set `/SigFlags 3` on whichever dictionary holds the
/// form; with a certification, also the catalog's `/Perms /DocMDP`.
fn register<H: SignHost + ?Sized>(
    host: &mut H,
    request: &SignRequest,
    reused: bool,
    field_id: ObjId,
    sig_id: ObjId,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(), SignVerbError> {
    let (mut af_write, held) = if reused {
        (acroform_sigflags_write(host.core())?, Vec::new())
    } else {
        host.register_field(field_id)?
    };
    set_sig_flags(&mut af_write);
    // The catalog's `/Perms /DocMDP` (§12.8.4, Table 258), which a reader
    // SHALL enforce, in the SAME update: folded into the catalog write when
    // the AcroForm is inline (one write per object per command); an existing
    // `/Perms` keeps its other keys.
    if request.certify.is_some() {
        add_doc_mdp(host.core(), sig_id, &mut af_write, objects)?;
    }
    objects.push(af_write);
    objects.extend(held);
    Ok(())
}

fn set_sig_flags(af_write: &mut ObjectWrite) {
    if let Some(Object::Dict(d)) = &mut af_write.after {
        if let Some(Object::Dict(inline)) = d.get(b"AcroForm").cloned() {
            let mut inline = inline;
            inline.insert(Name::from(b"SigFlags"), Object::Integer(3));
            d.insert(Name::from(b"AcroForm"), Object::Dict(inline));
        } else {
            d.insert(Name::from(b"SigFlags"), Object::Integer(3));
        }
    }
}

fn add_doc_mdp(
    core: &SessionCore,
    sig_id: ObjId,
    af_write: &mut ObjectWrite,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(), SignEditError> {
    let catalog_id = core.catalog_id().ok_or(SignEditError::NotADictionary {
        id: ObjId::new(0, 0),
        key: "Root",
    })?;
    let with_perms = |catalog: &mut Dict| {
        let mut perms = catalog
            .get(b"Perms")
            .and_then(|o| core.resolve(o).as_dict().cloned())
            .unwrap_or_default();
        perms.insert(Name::from(b"DocMDP"), Object::Reference(sig_id));
        catalog.insert(Name::from(b"Perms"), Object::Dict(perms));
    };
    if af_write.id == catalog_id {
        if let Some(Object::Dict(d)) = &mut af_write.after {
            with_perms(d);
        }
    } else {
        let mut catalog =
            core.resolved(catalog_id)
                .as_dict()
                .cloned()
                .ok_or(SignEditError::NotADictionary {
                    id: catalog_id,
                    key: "Root",
                })?;
        with_perms(&mut catalog);
        objects.push(ObjectWrite {
            id: catalog_id,
            before: core.state.get(&catalog_id).cloned(),
            after: Some(Object::Dict(catalog)),
        });
    }
    Ok(())
}
