//! `/Info` and XMP editing on [`EditSession`]; the bodies live in
//! `pdfcer-metadata` and these are the public delegators.

use super::{EditError, EditSession, InfoEditOutcome, InfoEntry, InfoField, XmpSyncOptions};
use crate::object::{Dict, ObjId, Stream};
use pdfcer_metadata::verbs::{self, InfoError, Metadata};

impl From<InfoError> for EditError {
    fn from(e: InfoError) -> Self {
        match e {
            InfoError::DocumentEncrypted => Self::DocumentEncrypted,
            InfoError::InfoKeyReserved { key } => Self::InfoKeyReserved { key },
            InfoError::InvalidInfoKey { problem } => Self::InvalidInfoKey { problem },
            InfoError::NotADictionary { id, key } => Self::NotADictionary { id, key },
            InfoError::ObjectNumbersExhausted => Self::ObjectNumbersExhausted,
            InfoError::ObjectCreationWouldExposeHiddenObjects { count } => {
                Self::ObjectCreationWouldExposeHiddenObjects { count }
            }
        }
    }
}

impl EditSession {
    /// Set or clear one standard document-information field (§14.3.3),
    /// keeping the XMP packet in step.
    ///
    /// `Some(text)` sets it; `None` removes the entry (see [`Dict::remove`]
    /// for why removal rather than an explicit `null`). Text is encoded by
    /// [`encode_text_string`](super::encode_text_string). When the catalog
    /// has `/Metadata`, the matching XMP property is set or removed in the
    /// **same** undo entry, under [`EditSession::xmp_sync`]; the outcome says
    /// what happened to it, including why it was left alone.
    ///
    /// A file with no `/Info` gets one, with the trailer's `/Info`
    /// reference (Table 15). That is not a fingerprint under R41: the
    /// operator asked, by name, for this dictionary to exist.
    ///
    /// Setting a field to the value it has, or clearing an absent one,
    /// records no undo entry and leaves the redo stack alone, unless the
    /// XMP copy still disagrees, which one entry then fixes.
    ///
    /// # Errors
    ///
    /// [`EditError::DocumentEncrypted`] when permissions forbid editing;
    /// [`EditError::NotADictionary`] if `/Info` points at a non-dictionary
    /// and a value is being set; [`EditError::ObjectNumbersExhausted`] or
    /// [`EditError::ObjectCreationWouldExposeHiddenObjects`] when `/Info`
    /// must be created and cannot be.
    pub fn set_info_field(
        &mut self,
        field: InfoField,
        value: Option<&str>,
    ) -> Result<InfoEditOutcome, EditError> {
        let options = self.xmp_sync;
        Ok(verbs::set_info_field(self, options, field, value)?)
    }

    /// Set or clear any `/Info` entry by key (§14.3.3: *"the dictionary
    /// may contain other keys"*), keeping the XMP packet in step exactly as
    /// [`EditSession::set_info_field`] does. A custom key maps to
    /// `pdfx:<key>`, escaped per XMP Part 3 §2.2.1.
    ///
    /// `key` is the decoded name without `/`. A standard key is recorded as
    /// [`CommandKind::SetInfoField`](super::CommandKind::SetInfoField); any
    /// other as [`CommandKind::SetInfoEntry`](super::CommandKind::SetInfoEntry).
    ///
    /// # Example
    ///
    /// ```no_run
    /// # fn demo(session: &mut pdfcer_core::edit::EditSession) -> Result<(), pdfcer_core::edit::EditError> {
    /// let outcome = session.set_info_entry(b"Department", Some("Tooling"))?;
    /// assert!(outcome.info_changed);
    /// # Ok(()) }
    /// ```
    ///
    /// # Errors
    ///
    /// [`EditError::InfoKeyReserved`] for `Producer`, `CreationDate`,
    /// `ModDate` and `Trapped` (ask first with
    /// [`ReservedInfoKey::from_key`](super::ReservedInfoKey::from_key));
    /// [`EditError::InvalidInfoKey`] for an empty, NUL-holding or over-long
    /// key; otherwise as [`EditSession::set_info_field`].
    pub fn set_info_entry(
        &mut self,
        key: &[u8],
        value: Option<&str>,
    ) -> Result<InfoEditOutcome, EditError> {
        let options = self.xmp_sync;
        Ok(verbs::set_info_entry(self, options, key, value)?)
    }

    /// Every `/Info` entry with its full value, in dictionary order,
    /// unsaved edits included. Empty when there is no `/Info` dictionary.
    /// An indirect value is resolved one level.
    #[must_use]
    pub fn info_entries(&self) -> Vec<InfoEntry> {
        verbs::info_entries(&self.core)
    }

    /// Set how `/Info` edits treat the XMP packet. Session setting; not
    /// saved in the document.
    pub const fn set_xmp_sync(&mut self, options: XmpSyncOptions) {
        self.xmp_sync = options;
    }

    /// How `/Info` edits treat the XMP packet.
    #[must_use]
    pub const fn xmp_sync(&self) -> XmpSyncOptions {
        self.xmp_sync
    }

    /// The `/Info` object id from the **working** trailer, so a
    /// just-created dictionary is visible immediately.
    pub(super) fn info_id(&self) -> Option<ObjId> {
        verbs::info_id(&self.core)
    }

    /// The catalog's `/Metadata` as it is now.
    pub(super) fn metadata(&self) -> Metadata {
        verbs::metadata(&self.core)
    }

    /// `dict`'s stream carrying `data` with no filter (`XP-A3`).
    pub(super) fn unfiltered_stream(&mut self, dict: Dict, data: &[u8]) -> Stream {
        verbs::unfiltered_stream(&mut self.core, dict, data)
    }
}
