//! Keeps underline/strikethrough rules on the glyphs they decorate after any
//! command rewrites a page's content; the body is
//! [`pdfcer_text_edit::verbs::decoration_refresh`].

use super::{Command, EditSession};

impl EditSession {
    /// Recompute the decoration rules in every content stream `command`
    /// rewrote, leaving what the structure tree could not record in
    /// `structure_notes`.
    pub(super) fn refresh_decorations(&mut self, command: &mut Command) {
        let mut notes = std::mem::take(&mut self.structure_notes);
        pdfcer_text_edit::verbs::decoration_refresh::refresh_decorations(self, command, &mut notes);
        self.structure_notes = notes;
    }
}
