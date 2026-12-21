//! The edit-facing layer values and [`OrderNode`]'s workspace-internal
//! constructors.

use pdfcer_model::object::{ObjId, Object};

use super::OrderNode;

impl OrderNode {
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    /// A node with no raw position, as an edit builds the expected tree.
    #[must_use]
    pub fn from_parts(label: Option<String>, group: Option<ObjId>, children: Vec<Self>) -> Self {
        Self {
            label,
            group,
            children,
            position: Vec::new(),
        }
    }

    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    /// [`OrderNode::position`]'s raw `/D /Order` index path.
    #[must_use]
    pub fn position(&self) -> &[usize] {
        &self.position
    }
}

/// Whether a layer is printed or exported (§8.11.4.4, Table 102 `Print` and
/// `Export`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LayerOutputState {
    /// Follows the layer's visibility: no usage entry.
    WhenVisible,
    /// Always, even when hidden: usage state `ON`.
    Always,
    /// Never, even when shown: usage state `OFF`.
    Never,
}

impl LayerOutputState {
    /// Reads a resolved `/PrintState` or `/ExportState`; `None` for a value
    /// other than `/ON` or `/OFF`.
    pub(super) fn from_state(state: Option<&Object>) -> Option<Self> {
        match state {
            None => Some(Self::WhenVisible),
            Some(Object::Name(n)) if n.0 == b"ON" => Some(Self::Always),
            Some(Object::Name(n)) if n.0 == b"OFF" => Some(Self::Never),
            Some(_) => None,
        }
    }

    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    /// The usage-state name this writes, `None` for no entry.
    #[must_use]
    pub const fn as_name(self) -> Option<&'static [u8]> {
        match self {
            Self::WhenVisible => None,
            Self::Always => Some(b"ON"),
            Self::Never => Some(b"OFF"),
        }
    }
}

/// A layer's `/Intent` (Table 98): `View` layers are shown and hidden by
/// the reader; `Design` layers belong to authoring tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LayerIntent {
    /// `/View`, the default.
    View,
    /// `/Design`.
    Design,
    /// `[/View /Design]`.
    Both,
}

impl LayerIntent {
    /// Reads `/Intent`'s names (`None` = absent, the `View` default);
    /// `None` when neither `View` nor `Design` is named.
    pub(super) fn from_names(names: Option<&[String]>) -> Option<Self> {
        let Some(names) = names else {
            return Some(Self::View);
        };
        let has = |x: &str| names.iter().any(|n| n == x);
        match (has("View"), has("Design")) {
            (true, true) => Some(Self::Both),
            (true, false) => Some(Self::View),
            (false, true) => Some(Self::Design),
            (false, false) => None,
        }
    }

    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    /// Whether an `/Intent` naming exactly what `has` reports already says this.
    pub fn is_named_by(self, has: impl Fn(&[u8]) -> bool) -> bool {
        match self {
            Self::View => has(b"View") && !has(b"Design"),
            Self::Design => has(b"Design") && !has(b"View"),
            Self::Both => has(b"View") && has(b"Design"),
        }
    }

    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    /// The `/Intent` value this writes.
    #[must_use]
    pub fn to_object(self) -> Object {
        use pdfcer_model::object::Name;
        match self {
            Self::View => Object::Name(Name::from(b"View")),
            Self::Design => Object::Name(Name::from(b"Design")),
            Self::Both => Object::Array(vec![
                Object::Name(Name::from(b"View")),
                Object::Name(Name::from(b"Design")),
            ]),
        }
    }
}
/// Saturating `+= 1` for the diagnostic counters.
pub(super) fn bump(n: &mut usize) {
    *n = n.saturating_add(1);
}
