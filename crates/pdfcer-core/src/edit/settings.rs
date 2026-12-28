//! The authoring-preference handles of an [`EditSession`]:
//! `session.settings()` reads, `session.settings_mut()` sets. A setting
//! governs what the session authors from now on; it is not an edit and is
//! not on the undo stack.
//!
//! The accessors sit beside the fields they guard, in `authoring.rs`.

use super::*;

/// Read access to the authoring preferences of an [`EditSession`]; from
/// [`EditSession::settings`].
#[derive(Debug, Clone, Copy)]
pub struct SessionSettings<'a> {
    pub(super) session: &'a EditSession,
}

/// Writes to the authoring preferences of an [`EditSession`]; from
/// [`EditSession::settings_mut`].
#[derive(Debug)]
pub struct SessionSettingsMut<'a> {
    pub(super) session: &'a mut EditSession,
}

impl EditSession {
    /// The authoring preferences of this session.
    pub const fn settings(&self) -> SessionSettings<'_> {
        SessionSettings { session: self }
    }

    /// The authoring-preference setters of this session.
    pub const fn settings_mut(&mut self) -> SessionSettingsMut<'_> {
        SessionSettingsMut { session: self }
    }
}

