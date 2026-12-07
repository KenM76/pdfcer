//! Adding long-term validation material (PAdES B-LT) to the document security store.

use super::SigningMut;
use crate::edit::*;

impl SigningMut<'_> {
    /// **PAdES B-LT**: write supplied certificates, CRLs and OCSP responses into
    /// the catalog's `/DSS` (ETSI EN 319 142-1 §5.4.2.2; ISO 32000-2 §12.8.4.3).
    /// ONE undoable command; pdfcer-core fetches nothing.
    ///
    /// - Each blob becomes one stream in `/Certs`, `/CRLs` or `/OCSPs`; a bare
    ///   `BasicOCSPResponse` is wrapped ([`DssReport::ocsps_wrapped`]).
    /// - [`ValidationMaterial::include_signature_certificates`] (default) adds
    ///   every certificate in every signature's CMS.
    /// - Existing entries are kept (§5.4.1); duplicates are skipped and counted.
    ///   No `/VRI` is written (§6.3 v).
    ///
    /// Save **incrementally** so existing signatures keep verifying (DocMDP
    /// carve-out §5.4.2.3). Nothing new to write commits nothing.
    ///
    /// # Errors
    ///
    /// [`EditError::ValidationMaterialUnreadable`] (checked before anything is
    /// written), [`EditError::NoSignatureToValidate`],
    /// [`EditError::DssUnderNoChangesCertification`],
    /// [`EditError::DocumentEncrypted`],
    /// [`EditError::ObjectCreationWouldExposeHiddenObjects`],
    /// [`EditError::ObjectNumbersExhausted`], [`EditError::NotADictionary`].
    pub fn add_validation_material(
        &mut self,
        material: &ValidationMaterial,
    ) -> Result<DssReport, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        let suppressed = this.core.base.suppressed_object_count();
        if suppressed > 0 {
            return Err(EditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
        }
        let found = census(&this.graph());
        if found.signatures == 0 {
            return Err(EditError::NoSignatureToValidate);
        }
        if found.certifications > 0
            && found.certification_permission == Some(1)
            && !material.allows_under_no_changes_certification()
        {
            return Err(EditError::DssUnderNoChangesCertification);
        }

        let mut report = DssReport::default();
        // (kind, bytes, from a signature's CMS)
        let mut incoming: Vec<(MaterialKind, Vec<u8>, bool)> = Vec::new();
        for (kind, blobs) in material.supplied() {
            for (index, der) in blobs.iter().enumerate() {
                let (bytes, wrapped) =
                    crate::sign::ltv::check_blob(kind, der).map_err(|reason| {
                        EditError::ValidationMaterialUnreadable {
                            kind,
                            index,
                            reason,
                        }
                    })?;
                if wrapped {
                    report.ocsps_wrapped += 1;
                }
                incoming.push((kind, bytes, false));
            }
        }
        if material.includes_signature_certificates() {
            for der in this.signature_certificates() {
                incoming.push((MaterialKind::Certificate, der, true));
            }
        }

        // The current /DSS: where it lives, and what each array holds.
        let graph = this.graph();
        let catalog_id = graph.catalog_id().ok_or(EditError::NotADictionary {
            id: ObjId::new(0, 0),
            key: "Root",
        })?;
        let catalog = graph
            .resolved(catalog_id)
            .as_dict()
            .ok_or(EditError::NotADictionary {
                id: catalog_id,
                key: "DSS",
            })?
            .clone();
        let (dss_id, mut dss) = match catalog.get(b"DSS") {
            Some(Object::Reference(id)) => match graph.resolved(*id).as_dict() {
                Some(d) => (Some(*id), d.clone()),
                None => (None, Dict::new()),
            },
            Some(Object::Dict(d)) => (None, d.clone()),
            _ => (None, Dict::new()),
        };
        let source = StreamSource::Split {
            base: this.core.base.bytes(),
            staged: &this.core.staging,
        };
        let mut seen: std::collections::HashSet<Vec<u8>> = std::collections::HashSet::new();
        let mut arrays: Vec<(MaterialKind, Option<ObjId>, Vec<Object>)> = Vec::new();
        for kind in [
            MaterialKind::Certificate,
            MaterialKind::Crl,
            MaterialKind::Ocsp,
        ] {
            let (array_id, items) = match dss.get(kind.dss_key()) {
                Some(Object::Reference(id)) => match graph.resolved(*id) {
                    Object::Array(a) => (Some(*id), a.clone()),
                    _ => (None, Vec::new()),
                },
                Some(Object::Array(a)) => (None, a.clone()),
                _ => (None, Vec::new()),
            };
            for item in items.iter().take(crate::signature_verify::MAX_DSS_ITEMS) {
                if let Object::Stream(stream) = graph.resolve(item)
                    && let Some(raw) = source.slice(stream.data_span)
                    && let Ok(bytes) = crate::filters::decode_stream(&stream.dict, raw)
                {
                    seen.insert(bytes);
                }
            }
            report.carried_forward += items.len();
            arrays.push((kind, array_id, items));
        }

        let mut next = this.core.next_number;
        let mut objects: Vec<ObjectWrite> = Vec::new();
        let mut staged: Vec<(ObjId, Vec<u8>)> = Vec::new();
        for (kind, bytes, from_signature) in incoming {
            if !seen.insert(bytes.clone()) {
                report.duplicates_skipped += 1;
                continue;
            }
            let num = next.ok_or(EditError::ObjectNumbersExhausted)?;
            next = num.checked_add(1);
            let id = ObjId::new(num, 0);
            if let Some((_, _, items)) = arrays.iter_mut().find(|(k, _, _)| *k == kind) {
                items.push(Object::Reference(id));
            }
            match kind {
                MaterialKind::Certificate => {
                    report.certs_added += 1;
                    if from_signature {
                        report.signature_certificates_added += 1;
                    }
                }
                MaterialKind::Crl => report.crls_added += 1,
                MaterialKind::Ocsp => report.ocsps_added += 1,
            }
            staged.push((id, bytes));
        }
        if report.is_empty() {
            return Ok(report);
        }
        let new_dss_id =
            if dss_id.is_none() && !matches!(catalog.get(b"DSS"), Some(Object::Dict(_))) {
                let num = next.ok_or(EditError::ObjectNumbersExhausted)?;
                Some(ObjId::new(num, 0))
            } else {
                None
            };

        // Consume the planned numbers and stage the stream bodies.
        for (id, bytes) in staged {
            this.alloc_number()?;
            let span = this.stage_bytes(&bytes);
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
        for (kind, array_id, items) in arrays {
            if items.is_empty() {
                continue;
            }
            match array_id {
                Some(id) => objects.push(ObjectWrite {
                    id,
                    before: this.core.state.get(&id).cloned(),
                    after: Some(Object::Array(items)),
                }),
                None => {
                    dss.insert(Name::from(kind.dss_key()), Object::Array(items));
                }
            }
        }
        match (dss_id, new_dss_id) {
            (Some(id), _) => objects.push(ObjectWrite {
                id,
                before: this.core.state.get(&id).cloned(),
                after: Some(Object::Dict(dss)),
            }),
            (None, Some(id)) => {
                this.alloc_number()?;
                objects.push(ObjectWrite {
                    id,
                    before: None,
                    after: Some(Object::Dict(dss)),
                });
                let mut updated = catalog;
                updated.insert(Name::from(b"DSS"), Object::Reference(id));
                objects.push(ObjectWrite {
                    id: catalog_id,
                    before: this.core.state.get(&catalog_id).cloned(),
                    after: Some(Object::Dict(updated)),
                });
            }
            (None, None) => {
                let mut updated = catalog;
                updated.insert(Name::from(b"DSS"), Object::Dict(dss));
                objects.push(ObjectWrite {
                    id: catalog_id,
                    before: this.core.state.get(&catalog_id).cloned(),
                    after: Some(Object::Dict(updated)),
                });
            }
        }
        this.commit(Command {
            kind: CommandKind::AddValidationMaterial,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(report)
    }
}
