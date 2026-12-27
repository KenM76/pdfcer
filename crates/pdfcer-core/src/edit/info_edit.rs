//! `/Info` and XMP editing on [`EditSession`]; the bodies live in
//! `pdfcer-metadata` and these are the public delegators.

use super::{EditError, EditSession, InfoEditOutcome, InfoEntry, InfoField, XmpSyncOptions};
use pdfcer_metadata::verbs::{self};
use pdfcer_model::object::ObjId;

impl EditSession {
    /// Deprecated: use `session.output_mut().set_info_field(..)`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.output_mut().set_info_field(..); forwarder: gui"
    )]
    pub fn set_info_field(
        &mut self,
        field: InfoField,
        value: Option<&str>,
    ) -> Result<InfoEditOutcome, EditError> {
        self.output_mut().set_info_field(field, value)
    }

    /// Deprecated: use `session.output_mut().set_info_entry(..)`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.output_mut().set_info_entry(..); forwarder: gui"
    )]
    pub fn set_info_entry(
        &mut self,
        key: &[u8],
        value: Option<&str>,
    ) -> Result<InfoEditOutcome, EditError> {
        self.output_mut().set_info_entry(key, value)
    }

    /// Deprecated: use `session.revision().info_entries()`.
    #[must_use]
    #[deprecated(
        since = "0.203.0",
        note = "use session.revision().info_entries(); forwarder: gui"
    )]
    pub fn info_entries(&self) -> Vec<InfoEntry> {
        self.revision().info_entries()
    }

    /// Moved: `session.settings_mut().set_xmp_sync(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.settings_mut().set_xmp_sync(..); forwarder: gui"
    )]
    pub const fn set_xmp_sync(&mut self, options: XmpSyncOptions) {
        self.settings_mut().set_xmp_sync(options)
    }

    /// Moved: `session.settings().xmp_sync()`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.settings().xmp_sync(); forwarder: gui"
    )]
    pub const fn xmp_sync(&self) -> XmpSyncOptions {
        self.settings().xmp_sync()
    }

    /// The `/Info` object id from the **working** trailer, so a
    /// just-created dictionary is visible immediately.
    pub(super) fn info_id(&self) -> Option<ObjId> {
        verbs::info_id(&self.core)
    }
}

impl super::SessionSettings<'_> {
    /// How `/Info` edits treat the XMP packet.
    #[must_use]
    pub const fn xmp_sync(&self) -> XmpSyncOptions {
        self.session.xmp_sync
    }
}

impl super::SessionSettingsMut<'_> {
    /// Set how `/Info` edits treat the XMP packet. Session setting; not
    /// saved in the document.
    pub const fn set_xmp_sync(&mut self, options: XmpSyncOptions) {
        self.session.xmp_sync = options;
    }
}

impl super::OutputMut<'_> {
    /// Set or clear one standard document-information field (§14.3.3),
    /// keeping the XMP packet in step.
    ///
    /// `Some(text)` sets it; `None` removes the entry (see [`Dict::remove`](pdfcer_model::object::Dict::remove)
    /// for why removal rather than an explicit `null`). Text is encoded by
    /// [`encode_text_string`](super::encode_text_string). When the catalog
    /// has `/Metadata`, the matching XMP property is set or removed in the
    /// **same** undo entry, under [`SessionSettings::xmp_sync`](super::SessionSettings::xmp_sync); the outcome says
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
        let options = self.session.xmp_sync;
        Ok(verbs::set_info_field(self.session, options, field, value)?)
    }

    /// Set or clear any `/Info` entry by key (§14.3.3: *"the dictionary
    /// may contain other keys"*), keeping the XMP packet in step exactly as
    /// [`Self::set_info_field`] does. A custom key maps to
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
    /// let outcome = session.output_mut().set_info_entry(b"Department", Some("Tooling"))?;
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
    /// key; otherwise as [`Self::set_info_field`].
    pub fn set_info_entry(
        &mut self,
        key: &[u8],
        value: Option<&str>,
    ) -> Result<InfoEditOutcome, EditError> {
        let options = self.session.xmp_sync;
        Ok(verbs::set_info_entry(self.session, options, key, value)?)
    }
}

impl super::Revision<'_> {
    /// Every `/Info` entry with its full value, in dictionary order,
    /// unsaved edits included. Empty when there is no `/Info` dictionary.
    /// An indirect value is resolved one level.
    #[must_use]
    pub fn info_entries(&self) -> Vec<InfoEntry> {
        verbs::info_entries(&self.session.core)
    }
}
