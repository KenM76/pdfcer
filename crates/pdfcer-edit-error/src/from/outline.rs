//! `OutlineEditError` → [`EditError`], variant for variant: the outline verb
//! bodies in `pdfcer_annot::verbs::outline` refuse with the twin, and the
//! public surface reports the original.

use crate::EditError;
use pdfcer_annot::verbs::outline::OutlineEditError as O;

/// `from` as the [`EditError`] variant of the same name and fields.
macro_rules! same_variant {
    ($from:expr, { $($variant:ident { $($field:ident),* }),* $(,)? }) => {
        match $from {
            O::Annot(e) => e.into(),
            $(O::$variant { $($field),* } => EditError::$variant { $($field),* }),*
        }
    };
}

impl From<O> for EditError {
    fn from(e: O) -> Self {
        same_variant!(e, {
            FieldObjectIsInPageTree { name, object },
            OutlineRootIsNotAnItem { id },
            OutlineItemNotFound { id },
            OutlineMoveIntoOwnSubtree { item, target },
            UnsupportedDestination { kind },
            NamedDestinationNotFound { name },
            SelectionTooLargeForOneUndo { targets, limit },
            FieldNameEmpty {},
            NamedDestinationTaken { name },
            NameTreeUnsupported {},
        })
    }
}
