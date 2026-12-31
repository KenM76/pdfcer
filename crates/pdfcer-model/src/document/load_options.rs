//! Load options and the anomalies a lenient load records.

use super::*;

/// How to load a document that contradicts itself (`Pass 283.0`).
///
/// # Why this type exists rather than a global setting
///
/// The operator's ruling has two halves that pull in opposite directions:
/// a file with errors must open **without intervention**, and intervening must
/// **always be possible**. A default plus this struct is how both hold at once
/// — [`Default`] is what every existing caller already gets, and a shell that
/// wants to offer the operator a choice re-loads the same bytes with a
/// different policy and shows the difference.
///
/// Re-loading rather than patching in place is deliberate: a decision made
/// during parsing is not a value that can be edited afterwards, because the
/// discarded one was never built into the document. Carrying both would make
/// every dictionary lookup ambiguous for the life of the session to serve a
/// case that is one keystroke away from being re-read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct LoadOptions {
    /// Which value wins when one dictionary names a key twice (§7.3.7).
    ///
    /// Defaults to [`crate::parser::DuplicateKeyPolicy::KeepLast`] — see that
    /// type for why last, and [`Document::load_anomalies`] for how a caller
    /// learns a choice was made at all.
    pub duplicate_keys: crate::parser::DuplicateKeyPolicy,
    /// What to do when a stream's `/Length` cannot be used (§7.3.8.2).
    ///
    /// Defaults to [`StreamLengthPolicy::RecoverFromEndstream`], which only
    /// acts when the stored value is unusable. Set
    /// [`StreamLengthPolicy::Strict`] to refuse such a file instead.
    pub stream_lengths: StreamLengthPolicy,
    /// What to do when an indirect object's `endobj` is missing (§7.3.10).
    ///
    /// Defaults to [`TerminatorPolicy::RecoverAtNextHeader`].
    pub terminators: TerminatorPolicy,
    /// What to do when one object cannot be loaded at all.
    ///
    /// Defaults to [`UnreadableObjectPolicy::TreatAsUndefined`] — §7.3.10's
    /// own answer for an object that is not there.
    pub unreadable_objects: UnreadableObjectPolicy,
    /// What to do with cross-reference entries numbered at or above an
    /// under-reported trailer `/Size` (§7.5.5 Table 15).
    ///
    /// Defaults to [`crate::xref::size::SizePolicy::KeepListedEntries`].
    pub size: crate::xref::size::SizePolicy,
}

/// What to do when one indirect object cannot be loaded (`Pass 283.0`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum UnreadableObjectPolicy {
    /// Load the document without it, and record a
    /// [`LoadAnomaly::ObjectUnreadable`].
    ///
    /// §7.3.10: an indirect reference to an undefined object *"shall not be
    /// considered an error by a conforming reader; it shall be treated as a
    /// reference to the null object."* An object whose bytes will not parse is
    /// undefined as far as every consumer is concerned, so this is the
    /// standard's own answer applied to the state the file is in — not a
    /// repair, and nothing invented.
    #[default]
    TreatAsUndefined,
    /// Refuse the document, as pdfcer did before `Pass 283.0`.
    Refuse,
}

impl Default for LoadOptions {
    /// NOT the derived default. `DuplicateKeyPolicy`'s own `Default` is
    /// `Refuse`, which is right for a parser and wrong for a loader: deriving
    /// here would make `LoadOptions::default()` refuse the very files this
    /// Pass exists to open, and the two types would silently disagree about
    /// what "default" means.
    fn default() -> Self {
        Self::new()
    }
}

impl LoadOptions {
    /// The defaults: open the file, decide the contradictions, report them.
    #[must_use]
    pub fn new() -> Self {
        Self {
            duplicate_keys: crate::parser::DuplicateKeyPolicy::KeepLast,
            stream_lengths: StreamLengthPolicy::RecoverFromEndstream,
            terminators: TerminatorPolicy::RecoverAtNextHeader,
            unreadable_objects: UnreadableObjectPolicy::TreatAsUndefined,
            size: crate::xref::size::SizePolicy::KeepListedEntries,
        }
    }

    /// Refuse every malformation instead of deciding it — the pre-`Pass 283.0`
    /// behaviour, kept reachable.
    ///
    /// For a caller whose job is to say whether a file is well-formed rather
    /// than to open it: a conformance checker, a fuzz harness, a gate.
    #[must_use]
    pub const fn strict() -> Self {
        Self {
            duplicate_keys: crate::parser::DuplicateKeyPolicy::Refuse,
            stream_lengths: StreamLengthPolicy::Strict,
            terminators: TerminatorPolicy::Strict,
            unreadable_objects: UnreadableObjectPolicy::Refuse,
            size: crate::xref::size::SizePolicy::HideAboveSize,
        }
    }

    /// Take the OTHER value for every duplicated key — the operator's
    /// intervention, applied by re-loading the same bytes.
    #[must_use]
    pub const fn with_duplicate_keys(mut self, policy: crate::parser::DuplicateKeyPolicy) -> Self {
        self.duplicate_keys = policy;
        self
    }

    /// Choose what an under-reported trailer `/Size` hides.
    #[must_use]
    pub const fn with_size_policy(mut self, policy: crate::xref::size::SizePolicy) -> Self {
        self.size = policy;
        self
    }
}

/// One thing the file said that contradicted itself, and what pdfcer decided
/// about it (`Pass 283.0`).
///
/// # The operator ruling this exists to satisfy
///
/// > *"We should be making pdfcer so that it opens pdfs that have errors, and
/// > have a way that it manages those errors such that they aren't fatal, and
/// > if the user can intervene in a decision that should always be an option
/// > along with them not having to intervene."*
///
/// Three obligations in one sentence, and this type carries all three:
///
/// 1. **Not fatal** — the document loads.
/// 2. **Intervention is possible** — the record names the object, the key, the
///    value kept and the value discarded, which is everything a shell needs to
///    offer the operator the other choice and re-load with it
///    ([`crate::parser::DuplicateKeyPolicy`]).
/// 3. **Intervention is not required** — pdfcer already picked, the default is
///    documented, and a caller that never reads this list gets a working
///    document.
///
/// It is a *disclosure*, not a prompt: project rule 4 as narrowed by decision
/// 059 — the inferred value is live document state, and what pdfcer guessed is
/// reported off to the side rather than gating the open.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum LoadAnomaly {
    /// One dictionary named the same key twice (§7.3.7) and pdfcer kept one of
    /// the values.
    ///
    /// Both values are carried, not just the winner. A count would say *that*
    /// pdfcer chose; a shell offering the operator the choice needs to show
    /// **what it chose between**, and a report that cannot answer "what was the
    /// other one?" makes the intervention theoretical.
    DuplicateDictKey {
        /// The object whose dictionary contradicted itself. `None` when the
        /// dictionary is the trailer, which is not an indirect object.
        object: Option<ObjId>,
        /// The repeated key, e.g. `PageMode`.
        key: Vec<u8>,
        /// The value pdfcer KEPT — the last occurrence under the default
        /// policy.
        kept: Object,
        /// The value pdfcer DISCARDED. A caller offering the choice presents
        /// this as the alternative; a caller re-loading under
        /// [`crate::parser::DuplicateKeyPolicy::KeepFirst`] gets it instead.
        discarded: Object,
    },
    /// A stream's `/Length` was absent, non-integer, unresolvable or simply
    /// wrong, and pdfcer re-derived the data extent by scanning to
    /// `endstream` (§7.3.8.1).
    ///
    /// `/Length` is REQUIRED by §7.3.8.2 Table 5, so this is a `shall`
    /// violation — and one every reader recovers from, because the keyword
    /// that ends the data is right there in the file. Refusing costs the whole
    /// document to preserve a number the file itself contradicts.
    ///
    /// There is no operator choice to offer here, and that is not an
    /// oversight: the alternative to the scanned extent is **no object at
    /// all**. The record exists so the operator learns the file is damaged,
    /// not so a decision can be re-taken.
    StreamLengthRecovered {
        /// The object whose stream extent was re-derived.
        object: ObjId,
    },
    /// An indirect object's `endobj` keyword was missing and pdfcer accepted
    /// the definition anyway, ending it at the next object header (§7.3.10).
    ///
    /// Same shape as [`Self::StreamLengthRecovered`]: a required keyword the
    /// file omits, an unambiguous end, and no second reading to choose
    /// between.
    MissingEndobjRecovered {
        /// The object accepted without its terminator.
        object: ObjId,
    },
    /// A stream's `stream` keyword ended in CR alone, which §7.3.8.1
    /// forbids, and pdfcer read the data from the byte after the CR because
    /// the stored `/Length` from there ends exactly at `endstream`.
    ///
    /// Same shape as [`Self::StreamLengthRecovered`]: one reading fits the
    /// file, and the record says the file broke the rule.
    StreamEolRecovered {
        /// The object whose stream was read.
        object: ObjId,
    },
    /// One object could not be loaded at all, and the document was loaded
    /// **without it**.
    ///
    /// # Why this is continuing rather than guessing
    ///
    /// §7.3.10 already defines what a reference to an object that is not
    /// there means: *"An indirect reference to an undefined object shall not
    /// be considered an error by a conforming reader; it shall be treated as
    /// a reference to the null object."* An object whose bytes will not parse
    /// **is** an undefined object as far as every consumer is concerned — so
    /// omitting it is not a liberty pdfcer takes, it is the behaviour the
    /// standard prescribes for the state the file is in.
    ///
    /// That is the whole difference between this and a repair: nothing is
    /// invented, and the resulting document is one the standard describes.
    ///
    /// # What it replaces
    ///
    /// `DocError::BadObject`, `ObjectIdMismatch`, `ObjectStreamMissing`,
    /// `ObjectStream` and `ObjectStreamIdMismatch` — five ways one bad object
    /// used to cost the whole document. They survive as errors under
    /// [`LoadOptions::strict`].
    ///
    /// There is no alternative to offer here either. The choice is between
    /// this object and no document, and `reason` is carried so the operator
    /// can see WHICH object and WHY rather than being told a count.
    ObjectUnreadable {
        /// The object that could not be loaded.
        object: ObjId,
        /// Why, in the loader's own words — the error that would have been
        /// returned.
        reason: String,
    },
    /// The newest trailer's `/Size` is not above every object number the
    /// cross-reference sections list, and pdfcer kept the entries above it
    /// ([`crate::xref::size::SizePolicy::KeepListedEntries`]).
    ///
    /// Table 15 says such entries *"shall be ignored and defined to be
    /// missing"*; every other reader keeps them, and in real files they are
    /// usually the catalog or the page tree. Re-load under
    /// [`crate::xref::size::SizePolicy::HideAboveSize`] for the literal
    /// reading.
    SizeUnderReported {
        /// The trailer's `/Size`.
        size: u32,
        /// The highest object number the cross-reference sections list.
        highest: u32,
        /// How many entries numbered at or above `size` were kept.
        kept: usize,
    },
    /// The trailer's `/Encrypt` named an object the file does not define (or
    /// defines unreadably), and the document was loaded as **not encrypted**.
    ///
    /// §7.3.10 makes a reference to an undefined object the null object, and
    /// §7.3.7 makes a null-valued entry the same as an absent one. No key is
    /// derived and nothing is decrypted: every string and stream the lost
    /// dictionary protected stays ciphertext, and reads as damaged data.
    /// Under [`UnreadableObjectPolicy::Refuse`] the load is refused instead.
    EncryptUndefined {
        /// The object `/Encrypt` named.
        object: ObjId,
    },
    /// A classic cross-reference subsection headed `1 n` whose first entry is
    /// object 0's free entry (`0000000000 65535 f`) was read from object 0,
    /// because the object at its first in-use offset carries the number that
    /// shift predicts (§7.5.4). Other readers read such a section the same way.
    XrefRenumbered {
        /// How many subsections were read from 0.
        subsections: usize,
    },
}

impl LoadAnomaly {
    /// The object this anomaly is about, when it has one.
    #[must_use]
    pub const fn object(&self) -> Option<ObjId> {
        match self {
            Self::DuplicateDictKey { object, .. } => *object,
            Self::StreamLengthRecovered { object }
            | Self::MissingEndobjRecovered { object }
            | Self::StreamEolRecovered { object }
            | Self::ObjectUnreadable { object, .. }
            | Self::EncryptUndefined { object } => Some(*object),
            Self::SizeUnderReported { .. } | Self::XrefRenumbered { .. } => None,
        }
    }

    /// A short stable token for machine-readable output.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::DuplicateDictKey { .. } => "duplicate_dict_key",
            Self::StreamLengthRecovered { .. } => "stream_length_recovered",
            Self::MissingEndobjRecovered { .. } => "missing_endobj_recovered",
            Self::StreamEolRecovered { .. } => "stream_eol_recovered",
            Self::ObjectUnreadable { .. } => "object_unreadable",
            Self::SizeUnderReported { .. } => "size_under_reported",
            Self::EncryptUndefined { .. } => "encrypt_undefined",
            Self::XrefRenumbered { .. } => "xref_renumbered",
        }
    }
}

/// How much repair a single object's parse needed.
///
/// Every field counts a place where the file contradicted itself or
/// omitted something §7.3.10 requires, and pdfcer chose to continue rather
/// than refuse. **All of them are zero under the strict policies**, so a
/// non-zero total is proof the file was damaged — which is why these are
/// carried out to the recovery report and disclosed (R20,
/// fuzzy-never-sneaky) instead of being absorbed silently.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ParseRepairs {
    /// Dictionary keys that appeared twice and were resolved to the LAST
    /// value rather than refusing the object
    /// ([`crate::parser::DuplicateKeyPolicy::KeepLast`], `Pass 283.0`).
    ///
    /// Unlike its two siblings this one is **non-zero on the clean path**,
    /// because the clean loader opts into the tolerant policy — the whole
    /// point of the Pass was that a file every other reader opens must not
    /// cost pdfcer the whole document. It is still a repair and still
    /// disclosed.
    pub duplicate_keys: Vec<crate::parser::DuplicateKeyRecord>,
    /// Stream extents re-derived from `endstream` because `/Length` was
    /// unusable ([`StreamLengthPolicy::RecoverFromEndstream`]).
    pub stream_lengths: usize,
    /// Definitions accepted with no `endobj` keyword
    /// ([`TerminatorPolicy::RecoverAtNextHeader`]).
    pub missing_endobj: usize,
    /// Streams read after a `stream` keyword ended by CR alone (§7.3.8.1).
    pub lone_cr_eols: usize,
}

/// The table and the body disagree about which object lives at `offset`.
/// Neither is more authoritative, so the object the table promised is
/// treated as undefined (§7.3.10); under
/// [`UnreadableObjectPolicy::Refuse`] the load fails instead.
pub(super) fn id_mismatch(
    options: LoadOptions,
    expected: ObjId,
    found: ObjId,
    offset: u64,
) -> Result<LoadAnomaly, DocError> {
    if options.unreadable_objects == UnreadableObjectPolicy::Refuse {
        return Err(DocError::ObjectIdMismatch {
            expected,
            found,
            offset,
        });
    }
    Ok(LoadAnomaly::ObjectUnreadable {
        object: expected,
        reason: format!(
            "the cross-reference table points at offset {offset}, where the file declares {found} instead"
        ),
    })
}

/// Removes a trailer `/Encrypt` that references an undefined object and says
/// so ([`LoadAnomaly::EncryptUndefined`]); a no-op under
/// [`UnreadableObjectPolicy::Refuse`], where the load then fails on it.
pub(super) fn drop_undefined_encrypt(
    trailer: &mut Dict,
    objects: &HashMap<ObjId, IndirectObject>,
    policy: UnreadableObjectPolicy,
) -> Option<LoadAnomaly> {
    let Some(Object::Reference(id)) = trailer.get(b"Encrypt") else {
        return None;
    };
    let object = *id;
    let undefined = objects
        .get(&object)
        .is_none_or(|o| matches!(o.value, Object::Null));
    if !undefined || policy == UnreadableObjectPolicy::Refuse {
        return None;
    }
    trailer.remove(b"Encrypt");
    Some(LoadAnomaly::EncryptUndefined { object })
}

/// The objects a lenient load recorded as unreadable.
pub(super) fn unreadable_objects(anomalies: &[LoadAnomaly]) -> HashSet<ObjId> {
    let unreadable = |a: &LoadAnomaly| match a {
        LoadAnomaly::ObjectUnreadable { object, .. } => Some(*object),
        _ => None,
    };
    anomalies.iter().filter_map(unreadable).collect()
}

/// Parse a catalog `/Version` name (`1.7`, `2.0`) into a version pair.
pub(super) fn parse_version_name(name: &[u8]) -> Option<PdfVersion> {
    let text = std::str::from_utf8(name).ok()?;
    let (major, minor) = text.split_once('.')?;
    Some(PdfVersion {
        major: major.parse().ok()?,
        minor: minor.parse().ok()?,
    })
}
