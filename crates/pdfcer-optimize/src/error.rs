//! Why an optimize run is refused, and its error type.

use super::*;

/// Why a plan was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Refusal {
    /// The document is signed and [`OptimizeSettings::allow_signed`] is not
    /// set. A full rewrite invalidates every signature.
    Signed {
        /// Signature dictionaries found.
        signatures: usize,
        /// Of those, certification signatures.
        certifications: usize,
    },
    /// The document is encrypted. pdfcer's full rewrite does not re-encrypt,
    /// so there is no override: decrypt, optimize, then encrypt again.
    Encrypted,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Signed {
                signatures,
                certifications,
            } => write!(
                f,
                "the document has {signatures} signature(s) ({certifications} certification); \
                 optimizing invalidates all of them. Allow it explicitly to proceed"
            ),
            Self::Encrypted => f.write_str(
                "the document is encrypted and an optimized rewrite cannot be re-encrypted; \
                 decrypt it, optimize, then encrypt the result",
            ),
        }
    }
}

/// Why an optimize plan or apply failed.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum OptimizeError {
    /// The document is refused; nothing was planned.
    #[error("optimize refused: {}", join(.0))]
    Refused(Vec<Refusal>),
    /// A clean-up deletion failed; everything the apply had committed was
    /// undone.
    #[error("clean-up of object {id} failed: {reason}; nothing was changed")]
    CleanupFailed {
        /// The link, bookmark or catalog being changed.
        id: ObjId,
        /// The deletion's error.
        reason: String,
    },
    /// A discarded item could not be removed; everything the apply had
    /// committed was undone.
    #[error("discarding {item} failed: {reason}; nothing was changed")]
    DiscardFailed {
        /// The metadata item.
        item: MetadataItemId,
        /// Why it was not removed.
        reason: String,
    },
    /// A document object could not be discarded; everything the apply had
    /// committed was undone.
    #[error("discarding {object} from object {owner} failed: {reason}; nothing was changed")]
    ObjectDiscardFailed {
        /// The class.
        object: DiscardObject,
        /// The object holding it.
        owner: ObjId,
        /// Why it was not removed.
        reason: String,
    },
    /// Removing embedded fonts failed; everything the apply had committed
    /// was undone.
    #[error("unembedding fonts failed: {reason}; nothing was changed")]
    UnembedFailed {
        /// The unembed error.
        reason: String,
    },
    /// Writing a re-subset program or its fonts failed; everything the
    /// apply had committed was undone.
    #[error("re-subsetting fonts failed: {reason}; nothing was changed")]
    ResubsetFailed {
        /// The write's error.
        reason: String,
    },
    /// The session changed after the plan was made.
    #[error("object {id} changed after the optimize plan was made; plan again")]
    StalePlan {
        /// The first object found changed.
        id: ObjId,
    },
}

fn join(refusals: &[Refusal]) -> String {
    refusals
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("; ")
}
