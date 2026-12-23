//! The signing handle, generic over the session that hosts it
//! (`pdfcer_core::edit::SigningMut` is this over `EditSession`): signing,
//! time-stamping and long-term validation material.

mod ltv;
mod sign;

use super::{SignEditError, SignHost, SignVerbError};
use crate::sign::apply::SignApplyError;
use crate::sign::ltv::{DssReport, ValidationMaterial};
use pdfcer_model::writer::SaveOptions;

/// What the signing handle needs of the session beyond [`SignHost`]: the
/// refusal type, and how a verb's refusal becomes the public
/// [`SignApplyError`] (a session-level refusal rides boxed inside it).
pub trait SigningHost: SignHost {
    /// The host's refusal type for validation material.
    type Error: From<SignEditError>;

    /// A signing verb's refusal as the public [`SignApplyError`].
    fn apply_error(e: SignVerbError) -> SignApplyError;
}

/// Signing edits over a mutable borrow of the host.
#[derive(Debug)]
pub struct SigningMut<'a, H> {
    /// The borrowed host.
    pub session: &'a mut H,
}

impl<'a, H> SigningMut<'a, H> {
    /// The signing edits over `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}
