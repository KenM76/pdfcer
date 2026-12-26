//! Certification checks and the fill/flatten/delete/rename refusal guards.

use super::*;

impl EditSession {
    /// Refuse a structural change that an **enforced** certification
    /// signature forbids (§12.8.4 Table 258).
    ///
    /// The distinction this enforces, from `iso32000__s__12.8.md`'s
    /// VALIDATION MODEL: a DocMDP transform in a signature's
    /// `/Reference` is **detection** — pdfcer performs the edit and
    /// reports the invalidation. The catalog's `/Perms → /DocMDP` entry
    /// upgrades it to **prevention**: *"consumer applications shall
    /// enforce the permissions specified by the `P` attribute"*. For an
    /// editor, enforcing means declining, and Table 254's permitted lists
    /// are closed at every `P` value with nothing pdfcer can do inside
    /// them.
    ///
    /// ## What is deliberately **not** gated here, and why
    ///
    /// Document `/Info` metadata edits (Pass 3.1). Table 254's `P=1`
    /// forbids *any* change, so a strict reading gates those too — but
    /// that would silently narrow the `Pass 3.1` contract, on a reading
    /// rather than on a measurement, and the RAG's
    /// permitted-change vocabulary is phrased in document-content terms
    /// that `/Info` sits awkwardly against. This is an open decision.
    pub(super) fn check_certification(&self) -> Result<SignatureCensus, EditError> {
        let found = census(&self.graph());
        match found.structural_refusal() {
            Some(permission) => Err(EditError::CertificationForbidsChange { permission }),
            None => Ok(found),
        }
    }

    /// The certification gate for **annotation** changes — permissive at
    /// `/P 3`, where [`Self::check_certification`] is not.
    ///
    /// §12.8.2.2 Table 254: `P = 3` *"Permitted changes shall be the same
    /// as for 2, as well as **annotation creation, deletion, and
    /// modification**"*. `P = 1` forbids every change; `P = 2` permits form
    /// filling, template instantiation and signing, and annotations are not
    /// on that list.
    ///
    /// Table 254 also makes `/P` **Optional with default 2**
    /// ([`pdfcer_sign::signature`] applies that default), so a certified document
    /// that never states a permission lands here as `P = 2` and is refused —
    /// absence is permissive relative to `P = 1`, not relative to `P = 3`.
    pub(super) fn check_certification_for_annotation(&self) -> Result<(), EditError> {
        match census(&self.graph()).annotation_refusal() {
            Some(permission) => Err(EditError::CertificationForbidsChange { permission }),
            None => Ok(()),
        }
    }

    /// Deprecated: use `session.forms().fill_refusal(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.forms().fill_refusal(..); forwarder: gui"
    )]
    pub fn fill_refusal(&self) -> Option<EditError> {
        self.forms().fill_refusal()
    }

    /// Deprecated: use `session.forms().flatten_refusal(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.forms().flatten_refusal(..); forwarder: gui"
    )]
    pub fn flatten_refusal(&self) -> Option<EditError> {
        self.forms().flatten_refusal()
    }

    /// The shared preamble for [`Self::flatten_fields`]: encryption, the
    /// **strict** certification gate, and the `/Size`-suppression guard.
    ///
    /// Extracted from `flatten_fields`'s body so [`Self::flatten_refusal`] can
    /// be the same expression rather than a second transcription of it.
    pub(super) fn flatten_guards(&self) -> Result<(), EditError> {
        Ok(pdfcer_forms::verbs::flatten::flatten_guards(&self.core)?)
    }

    /// Deprecated: use `session.forms().deletion_refusal(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.forms().deletion_refusal(..); forwarder: gui"
    )]
    pub fn deletion_refusal(&self) -> Option<EditError> {
        self.forms().deletion_refusal()
    }

    /// Deprecated: use `session.forms().rename_refusal(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.forms().rename_refusal(..); forwarder: gui"
    )]
    pub fn rename_refusal(&self) -> Option<EditError> {
        self.forms().rename_refusal()
    }
}
