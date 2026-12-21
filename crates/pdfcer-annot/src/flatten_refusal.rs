//! Why an annotation is not burned into page content.

/// Why the edit session's `flatten_annotations` will not burn an annotation.
///
/// Each reason names something a burned appearance cannot keep, or a state
/// in which what would be burned differs from what is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AnnotFlattenRefusalReason {
    /// The annotation is a direct object in `/Annots`, so it cannot be
    /// removed by reference.
    NotIndirect,
    /// A form-field widget; use the session's `flatten_fields`.
    Widget,
    /// A pop-up window (§12.5.6.14). It is removed with its parent instead.
    Popup,
    /// A link; flattening would remove where it goes.
    Link,
    /// A redaction mark; apply or delete it instead.
    Redact,
    /// A file attachment; flattening would drop the attached file.
    FileAttachment,
    /// A media annotation (`Sound`, `Movie`, `Screen`, `RichMedia`, `3D`).
    Media,
    /// `Locked` (§12.5.3 bit 8): the annotation may not be deleted.
    Locked,
    /// It runs an action (`/A`) when activated.
    HasAction,
    /// `Hidden` (bit 2): it is not shown, so burning it would show it.
    Hidden,
    /// `NoView` (bit 6): it is not shown on screen.
    NoView,
    /// No usable normal appearance stream (§12.5.5).
    NoAppearance,
    /// `/N` is a state dictionary and `/AS` does not select a state.
    StateUnresolved,
    /// `/Rect`, or the appearance box through `/Matrix`, has no area.
    DegenerateAppearance,
    /// Never returned: an annotation that stays upright on a rotated page
    /// (`NoRotate`, or any `/Text`) is burned upright, pivoted on its `/Rect`
    /// upper-left corner (§12.5.3). Kept so an existing `match` arm still
    /// compiles; it will be removed.
    NoRotateOnRotatedPage,
}

impl std::fmt::Display for AnnotFlattenRefusalReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotIndirect => "it is not an indirect object",
            Self::Widget => "it is a form-field widget; flatten the field instead",
            Self::Popup => "it is a pop-up window; it goes with the annotation it belongs to",
            Self::Link => "it is a link; flattening would remove where it goes",
            Self::Redact => "it is a redaction mark; apply or delete it instead",
            Self::FileAttachment => "it carries an attached file flattening would drop",
            Self::Media => "it plays media a burned appearance cannot",
            Self::Locked => "it is locked against deletion",
            Self::HasAction => "it runs an action when activated",
            Self::Hidden => "it is hidden",
            Self::NoView => "it is not shown on screen",
            Self::NoAppearance => "it has no appearance to burn",
            Self::StateUnresolved => "its appearance state cannot be selected",
            Self::DegenerateAppearance => "its rectangle or appearance has no area",
            Self::NoRotateOnRotatedPage => "it does not rotate but the page does",
        })
    }
}
