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

impl EditSession {
    /// Deprecated: use `session.settings().quad_point_order(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.settings().quad_point_order(..); forwarder: gui"
    )]
    pub const fn quad_point_order(&self) -> QuadPointOrder {
        self.settings().quad_point_order()
    }

    /// Deprecated: use `session.settings().widget_tab_tail(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.settings().widget_tab_tail(..); forwarder: gui"
    )]
    pub const fn widget_tab_tail(&self) -> WidgetTabTail {
        self.settings().widget_tab_tail()
    }

    /// Deprecated: use `session.settings().rich_style_precedence(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.settings().rich_style_precedence(..); forwarder: gui"
    )]
    pub const fn rich_style_precedence(&self) -> RichStylePrecedence {
        self.settings().rich_style_precedence()
    }

    /// Deprecated: use `session.settings().tab_row_tolerance(..)`.
    #[must_use]
    #[deprecated(
        since = "0.202.0",
        note = "use session.settings().tab_row_tolerance(..); forwarder: engine"
    )]
    pub const fn tab_row_tolerance(&self) -> f64 {
        self.settings().tab_row_tolerance()
    }

    /// Deprecated: use `session.settings_mut().set_quad_point_order(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.settings_mut().set_quad_point_order(..); forwarder: gui"
    )]
    pub const fn set_quad_point_order(&mut self, order: QuadPointOrder) {
        self.settings_mut().set_quad_point_order(order)
    }

    /// Deprecated: use `session.settings_mut().set_widget_tab_tail(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.settings_mut().set_widget_tab_tail(..); forwarder: gui"
    )]
    pub const fn set_widget_tab_tail(&mut self, tail: WidgetTabTail) {
        self.settings_mut().set_widget_tab_tail(tail)
    }

    /// Deprecated: use `session.settings_mut().set_rich_style_precedence(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.settings_mut().set_rich_style_precedence(..); forwarder: gui"
    )]
    pub const fn set_rich_style_precedence(&mut self, precedence: RichStylePrecedence) {
        self.settings_mut().set_rich_style_precedence(precedence)
    }

    /// Deprecated: use `session.settings_mut().set_tab_row_tolerance(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.settings_mut().set_tab_row_tolerance(..); forwarder: gui"
    )]
    pub const fn set_tab_row_tolerance(&mut self, points: f64) {
        self.settings_mut().set_tab_row_tolerance(points)
    }
}
