//! An edit-session error carried inside this module's error types.

use std::error::Error;
use std::fmt;

use super::refusal_kind::{RefusalClass, RefusalKind};

/// An error raised by an edit session (`pdfcer_core::edit::EditError`) and
/// carried by [`AddTextError::Layer`](super::AddTextError::Layer),
/// [`AddTextError::HandSignature`](super::AddTextError::HandSignature) and
/// [`PlaceTextError::Insert`](super::PlaceTextError::Insert).
///
/// The session's error type lives above the text-editing code, so it is held
/// type-erased. `Display` and `source` are the carried error's own;
/// [`Self::downcast_ref`] recovers it, and [`RefusalClass::refusal_kind`]
/// returns the bucket the session assigned when it raised it.
#[derive(Debug)]
pub struct SessionError {
    inner: Box<dyn Error + Send + Sync + 'static>,
    kind: RefusalKind,
}

impl SessionError {
    /// Carry `inner`, classified as `kind`. Workspace-internal: `pdfcer-core`'s
    /// edit session raises these.
    #[doc(hidden)]
    pub fn new(inner: impl Error + Send + Sync + 'static, kind: RefusalKind) -> Self {
        Self {
            inner: Box::new(inner),
            kind,
        }
    }

    /// The carried error as a `T`, or `None` when it is another type.
    #[must_use]
    pub fn downcast_ref<T: Error + 'static>(&self) -> Option<&T> {
        self.inner.downcast_ref::<T>()
    }
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.inner, f)
    }
}

impl Error for SessionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.inner.source()
    }
}

impl RefusalClass for SessionError {
    fn refusal_kind(&self) -> RefusalKind {
        self.kind
    }
}
