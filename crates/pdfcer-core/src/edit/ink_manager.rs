//! The Ink Manager's two document edits: the delegators onto
//! `pdfcer_print_ready::ink_manager`.

use super::{EditError, EditSession, ObjectWrite};
#[cfg(doc)]
use crate::prepress::InkUse;
use crate::prepress::{InkEditReport, InkList, InkSelection, Planned};
use pdfcer_print_ready::InkHost;

impl InkHost for EditSession {
    type Error = EditError;

    fn check_ink_edit(&self) -> Result<(), EditError> {
        crate::edit::pdfua_title::check_content_edit(self)?;
        Ok(())
    }
}

impl EditSession {
    /// Deprecated: use `session.output().inks()`.
    #[must_use]
    #[deprecated(
        since = "0.203.0",
        note = "use session.output().inks(); forwarder: gui"
    )]
    pub fn inks(&self) -> InkList {
        self.output().inks()
    }

    /// Deprecated: use `session.output_mut().alias_ink(..)`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.output_mut().alias_ink(..); forwarder: gui"
    )]
    pub fn alias_ink(&mut self, from: &str, to: &str) -> Result<InkEditReport, EditError> {
        self.output_mut().alias_ink(from, to)
    }

    /// Deprecated: use `session.output_mut().spot_to_process(..)`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.output_mut().spot_to_process(..); forwarder: gui"
    )]
    pub fn spot_to_process(
        &mut self,
        selection: &InkSelection,
    ) -> Result<InkEditReport, EditError> {
        self.output_mut().spot_to_process(selection)
    }
}

/// Stage planned writes: each new stream's data, with its `/Length`.
pub(super) fn planned_writes(
    session: &mut EditSession,
    writes: std::collections::BTreeMap<pdfcer_model::object::ObjId, Planned>,
) -> Vec<ObjectWrite> {
    pdfcer_print_ready::ink_manager::planned_writes(session, writes)
}

impl super::Output<'_> {
    /// Every ink the document names, as [`crate::prepress::inks`] lists
    /// them, with this session's edits applied.
    #[must_use]
    pub fn inks(&self) -> InkList {
        crate::prepress::inks(&self.session.view())
    }
}

impl super::OutputMut<'_> {
    /// Print spot ink `from` as `to`: rename the colorant in every
    /// `Separation` and `DeviceN` space that names it (ISO 32000-2
    /// §8.6.6.4, §8.6.6.5), the `DeviceN` attributes keyed by it
    /// (`/Colorants`, `/MixingHints`) and any `/SeparationInfo
    /// /DeviceColorant`. `to` may be a process ink (`Black`) or another
    /// spot. Each space keeps its own alternate and tint transform, so the
    /// on-screen look is unchanged; the report discloses when the two
    /// names were defined differently.
    ///
    /// Names are spelled as [`InkUse::name`] lists them: `#XX` is one byte
    /// (ISO 32000-1 §7.3.5), so `Spot#80` names byte 0x80 and `No#232` the
    /// literal `No#2`. A reference naming `from` is replaced by the new
    /// name, so no shared name object is rewritten. A `/SeparationInfo
    /// /DeviceColorant` renamed counts in [`InkEditReport::spaces`].
    ///
    /// A `DeviceN` space naming both inks is refused and listed in
    /// [`InkEditReport::refused`]: it would have two components of one
    /// ink. One undo entry; nothing is committed when nothing changes.
    /// Resolves a `SpotNotAllowed` preflight finding for `from`.
    ///
    /// # Errors
    ///
    /// [`EditError::InkNameRefused`] when either name is empty, `All` or
    /// `None`, longer than 127 bytes once decoded (ISO 32000-1 Annex C),
    /// holds a zero byte or a `#` not followed by two hex digits, `from`
    /// is a process ink, or `from == to`;
    /// [`EditError::InkAliasRefused`] when the search was cut short
    /// (nesting past 24 levels, more than 2^22 values, or a `DeviceN` space
    /// naming more than 32 colorants) or a rename would change an object a
    /// refused `DeviceN` space reaches; nothing is changed either way;
    /// [`EditError::DocumentEncrypted`] without the modify permission; the
    /// certification gate.
    pub fn alias_ink(&mut self, from: &str, to: &str) -> Result<InkEditReport, EditError> {
        pdfcer_print_ready::ink_manager::alias_ink(self.session, from, to)
    }
}

impl super::OutputMut<'_> {
    /// Convert the selected spot inks to process: every colour drawn in a
    /// `Separation` or `DeviceN` space naming only selected spots becomes
    /// `DeviceCMYK`, through the space's own tint transform (ISO 32000-2
    /// §8.6.6.4, §8.6.6.5) evaluated at each tint. Content-stream colours
    /// (pages, forms, tiling patterns, annotation appearances), image
    /// samples, `Indexed` lookup tables and axial and radial shadings are
    /// converted; the spaces' own arrays are left in place.
    ///
    /// Refused, and listed in [`InkEditReport::refused`]: a space whose
    /// alternate is not `DeviceCMYK` (that is a colour conversion, which
    /// pdfcer leaves to icccer), one that also names an unselected spot, a
    /// tint transform that cannot be evaluated, an inline image, a
    /// colour-keyed or undecodable image, a mesh or function-based
    /// shading, and an uncoloured pattern painting in the ink.
    ///
    /// Overprint is kept where the result still overprints: a `DeviceCMYK`
    /// paint under overprint mode 1 (§8.6.7). Streams painting a converted
    /// ink under overprint with mode 0, or drawing a converted image or
    /// shading under overprint, are listed in
    /// [`InkEditReport::overprint_lost`]. One undo entry; nothing is
    /// committed when nothing changes.
    ///
    /// # Errors
    ///
    /// [`EditError::DocumentEncrypted`] without the modify permission; the
    /// certification gate.
    pub fn spot_to_process(
        &mut self,
        selection: &InkSelection,
    ) -> Result<InkEditReport, EditError> {
        pdfcer_print_ready::ink_manager::spot_to_process(self.session, selection)
    }
}
