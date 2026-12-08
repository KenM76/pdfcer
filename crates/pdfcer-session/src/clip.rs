//! The clipboard base shared by every pdfcer clip format: the owned
//! closure a clip carries ([`ClipObject`], built by [`Closure`]), the refusal
//! every copy and paste returns ([`ClipError`]), and the byte primitives the
//! object, field and annotation payloads are written with.

use std::collections::BTreeMap;

use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::span::ByteSpan;
use pdfcer_model::view::DocumentView;

/// One object in a clip's owned resource closure.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ClipObject {
    /// The object's value, with references renumbered into clip-local space.
    ///
    /// A [`Object::Stream`]'s `data_span` here is **meaningless** — the bytes
    /// live in [`Self::payload`]. That is the price of owning the graph rather
    /// than pointing at it, and it is why this type exists instead of a bare
    /// `Object`.
    pub value: Object,
    /// A stream object's decoded-or-raw payload, owned.
    pub payload: Option<Vec<u8>>,
}

impl ClipObject {
    /// Cross-crate constructor: the type is `#[non_exhaustive]`.
    #[doc(hidden)]
    #[must_use]
    pub const fn new(value: Object, payload: Option<Vec<u8>>) -> Self {
        Self { value, payload }
    }
}

/// Why a copy or paste was refused, by name.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ClipError {
    /// A resource name the copied bytes consume does not resolve in the source
    /// page's `/Resources`.
    ///
    /// Copied anyway, the paste would draw text in no font, or invoke an
    /// XObject that is not there — a silent nothing rather than an error.
    /// Refused at COPY time, which is the earliest point at which the operator
    /// can be told, and while their selection is still on screen.
    #[error(
        "the selection uses the resource /{name} ({category}), which does not resolve on this page -- copying it would paste content that draws nothing"
    )]
    UnresolvedResource {
        /// The resource category.
        category: String,
        /// The name as written in the content stream.
        name: String,
    },
    /// The clip was written by a newer build of pdfcer.
    ///
    /// Refused rather than partially understood: a format this build does not
    /// know may carry items whose bytes depend on structure it would drop, and
    /// pasting the part it recognises is exactly the silent-subset behaviour
    /// `R168` exists to end.
    #[error(
        "this clipboard payload was written by a newer build of pdfcer (format {found}; this build reads {supported}) -- refusing rather than pasting the part it understands"
    )]
    NewerFormat {
        /// The version found on the payload.
        found: u32,
        /// The highest version this build reads.
        supported: u32,
    },
    /// The payload does not begin with `CLIP_MAGIC` (the object clip's signature).
    ///
    /// Checked **first**, before any length prefix is read, so an unrelated
    /// payload — the OS clipboard handing back something else, a truncated
    /// file, a text file — is refused with a sentence rather than with
    /// whatever a length prefix read out of the wrong bytes.
    #[error("this is not a pdfcer clipboard payload (it does not carry the clip signature)")]
    NotAClip,
    /// The payload ended mid-structure.
    #[error("the clipboard payload is truncated -- it ends in the middle of a value")]
    Truncated,
    /// A clip item names a clip-local object the clip does not carry.
    ///
    /// Impossible from `EditSession::copy_objects`'s
    /// own output; reachable from a hand-built or truncated payload, which is
    /// exactly what `Pass 120.1` will make possible.
    #[error(
        "the clipboard payload is inconsistent: it references object {object}, which it does not carry"
    )]
    DanglingClipObject {
        /// The clip-local object number.
        object: u32,
    },
    /// The item's content bytes could not be parsed.
    #[error("a clipboard item's content could not be parsed: {0}")]
    Content(String),

    /// A payload claims more elements than this build will hold
    /// (`Pass 167.0`).
    ///
    /// Separate from [`Self::Truncated`] because the two mean opposite
    /// things about the sender: a truncated payload was cut short, an
    /// oversized one was built that way. Checked BEFORE any allocation is
    /// sized from the count, so a hostile length prefix cannot make a reader
    /// reserve gigabytes on its way to being refused.
    #[error(
        "the clipboard payload declares {found} element(s), more than this build accepts ({limit}) -- refusing rather than allocating for it"
    )]
    ClipTooLarge {
        /// The count the payload declared, or the count a copy would need.
        found: usize,
        /// The ceiling this build enforces.
        limit: usize,
    },
}

/// A little-endian `u32` appended to `out`.
#[doc(hidden)]
pub fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// A little-endian `f64` appended to `out`.
///
/// Bit-exact rather than decimal: a clip round-trips a CTM, and a matrix that
/// changes in the last place on every copy/paste cycle would drift a shape
/// visibly after enough of them, for no reason the operator caused.
#[doc(hidden)]
pub fn put_f64(out: &mut Vec<u8>, v: f64) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// A length-prefixed byte string appended to `out`.
#[doc(hidden)]
pub fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    put_u32(out, u32::try_from(bytes.len()).unwrap_or(u32::MAX));
    out.extend_from_slice(bytes);
}

/// A carried object as the writer had it: a dictionary plus a payload is a
/// stream (its span is meaningless here, as it was on the way out).
///
/// The writer attaches a payload only to a stream's dictionary, so a payload
/// beside anything else is refused; kept, it would vanish on the next write
/// and the clip would differ from its own round trip.
#[doc(hidden)]
pub fn rebuild_stream(value: Object, payload: Option<&[u8]>) -> Result<Object, ClipError> {
    match (value, payload) {
        (Object::Dict(dict), Some(bytes)) => Ok(Object::Stream(Stream {
            dict,
            data_span: ByteSpan::new(0, bytes.len()),
        })),
        (_, Some(_)) => Err(ClipError::Content(
            "a carried object has stream data but no stream dictionary".to_owned(),
        )),
        (value, None) => Ok(value),
    }
}

/// How many objects a clip's owned closure may hold.
///
/// A form field's closure is small — an appearance stream or two, an `/AA`
/// action dictionary, a font. Four thousand is far above anything legitimate
/// and far below anything that costs memory, which is the shape a ceiling
/// should have: it never fires for real work and it caps a hostile file.
pub const MAX_CLIP_OBJECTS: usize = 4096;

/// How deep the closure walker follows a value tree before giving up.
///
/// Matches the spirit of `pageops`' `MAX_COPY_DEPTH`: a hostile 200-deep array
/// costs the operator one degraded value, not the copy.
const MAX_CLIP_DEPTH: usize = 32;

/// The value of a clip object standing for the copied object itself
/// ([`Closure::pin_self`]). An Annex E third-class name, so no producer's
/// indirect object can collide with it.
#[doc(hidden)]
pub const CLIP_SELF_MARKER: &[u8] = b"XXpdfcerClipSelf";

/// The owned-closure builder: interns every object a carried value reaches,
/// rewriting references into clip-local numbering.
///
/// A worklist would be over-engineering here — a field's closure is shallow
/// and small — but the depth guard is not optional: `/AA` and `/AP` are
/// operator-supplied structures from an untrusted file, and §7.3.7 permits
/// arbitrary nesting.
#[doc(hidden)]
pub struct Closure<'a> {
    view: &'a DocumentView<'a>,
    pub objects: BTreeMap<u32, ClipObject>,
    mapping: BTreeMap<ObjId, u32>,
    next: u32,
}

impl<'a> Closure<'a> {
    /// An empty closure over `view`.
    #[must_use]
    pub fn new(view: &'a DocumentView<'a>) -> Self {
        Self {
            view,
            objects: BTreeMap::new(),
            mapping: BTreeMap::new(),
            next: 1,
        }
    }

    /// Store a value that has no source object behind it, returning its
    /// clip-local number.
    pub fn adopt(&mut self, value: Object) -> Result<u32, ClipError> {
        let number = self.reserve()?;
        self.objects.insert(
            number,
            ClipObject {
                value,
                payload: None,
            },
        );
        Ok(number)
    }

    /// Stand `id` (the object being copied) in for itself: a reference back
    /// to it inside its own value tree interns as a [`CLIP_SELF_MARKER`]
    /// placeholder instead of walking the object, whose `/P` would drag the
    /// source page tree into the clip. Paste binds the placeholder to the
    /// new object. A Screen annotation naming itself through a rendition
    /// action's `/AN` (§12.6.4.13) is the conforming case.
    pub fn pin_self(&mut self, id: ObjId) -> Result<(), ClipError> {
        let number = self.reserve()?;
        self.mapping.insert(id, number);
        self.objects.insert(
            number,
            ClipObject {
                value: Object::Name(Name::from(CLIP_SELF_MARKER)),
                payload: None,
            },
        );
        Ok(())
    }

    fn reserve(&mut self) -> Result<u32, ClipError> {
        if self.objects.len() >= MAX_CLIP_OBJECTS {
            return Err(ClipError::ClipTooLarge {
                found: self.objects.len().saturating_add(1),
                limit: MAX_CLIP_OBJECTS,
            });
        }
        let number = self.next;
        self.next = self.next.saturating_add(1);
        Ok(number)
    }

    /// Copy one value tree into the clip, rewriting references.
    ///
    /// Exceeding `MAX_CLIP_DEPTH` degrades that sub-tree to `null` rather
    /// than failing the copy, matching `pageops`' posture: a hostile nesting
    /// costs the operator one broken value, not the operation.
    pub fn take(&mut self, value: &Object, depth: usize) -> Result<Object, ClipError> {
        if depth > MAX_CLIP_DEPTH {
            return Ok(Object::Null);
        }
        Ok(match value {
            Object::Reference(id) => Object::Reference(ObjId::new(self.intern(*id)?, 0)),
            Object::Array(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(self.take(item, depth.saturating_add(1))?);
                }
                Object::Array(out)
            }
            Object::Dict(dict) => Object::Dict(self.take_dict(dict, depth)?),
            // A stream reached as a DIRECT value cannot occur in a conforming
            // file (§7.3.8.1 — all streams are indirect objects), but a
            // recovered one can, so it is carried by its dictionary rather
            // than dropped.
            Object::Stream(stream) => Object::Dict(self.take_dict(&stream.dict, depth)?),
            other => other.clone(),
        })
    }

    fn take_dict(&mut self, dict: &Dict, depth: usize) -> Result<Dict, ClipError> {
        let mut out = Dict::new();
        for (key, value) in dict.iter() {
            out.insert(key.clone(), self.take(value, depth.saturating_add(1))?);
        }
        Ok(out)
    }

    /// Intern a source object, copying it (and everything it reaches) on
    /// first sighting.
    ///
    /// The mapping entry is written **before** the value is walked, so a
    /// reference cycle — `/Parent` chains and `/AA` action chains both make
    /// them — terminates instead of recursing forever.
    fn intern(&mut self, id: ObjId) -> Result<u32, ClipError> {
        if let Some(existing) = self.mapping.get(&id) {
            return Ok(*existing);
        }
        let number = self.reserve()?;
        self.mapping.insert(id, number);
        // A placeholder so the ceiling counts this object while it is being
        // built, and so a cycle back to it resolves to something.
        self.objects.insert(
            number,
            ClipObject {
                value: Object::Null,
                payload: None,
            },
        );
        let source = self.view.graph().value(id).cloned();
        let entry = match source {
            Some(Object::Stream(stream)) => {
                // RAW bytes, and the dictionary unchanged: `/Filter` and
                // `/Length` still describe them, so the pair stays valid
                // without this module knowing a single codec.
                let payload = self
                    .view
                    .slice(stream.data_span)
                    .map(<[u8]>::to_vec)
                    .unwrap_or_default();
                let dict = self.take_dict(&stream.dict, 0)?;
                ClipObject {
                    value: Object::Stream(Stream {
                        dict,
                        data_span: ByteSpan::new(0, payload.len()),
                    }),
                    payload: Some(payload),
                }
            }
            Some(other) => ClipObject {
                value: self.take(&other, 0)?,
                payload: None,
            },
            // A dangling reference resolves to null (§7.3.10) rather than
            // failing the copy — the source document already renders that way.
            None => ClipObject {
                value: Object::Null,
                payload: None,
            },
        };
        self.objects.insert(number, entry);
        Ok(number)
    }
}
