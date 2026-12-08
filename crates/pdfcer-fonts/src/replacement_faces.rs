//! The seam through which a text edit is offered installed replacement faces
//! (the face ladder's inputs): a face's design class, a candidate face and
//! the provider trait a shell implements.
//!
//! Defined here rather than in `pdfcer-core` so a renderer can implement it
//! without core; core re-exports it under `text_edit`.

use std::fmt;

use crate::font_embed::FontEmbedPlan;
use crate::fontinfo::FsTypeBits;

/// A face's design class, as ISO 32000-2 §9.8.2 Tables 120–121 (ISO
/// 32000-1 Tables 122–123) describe it, and as an installed face's `OS/2`
/// and `post` tables state it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct FaceClass {
    /// `FixedPitch` (flag bit 1); `post.isFixedPitch` for an installed face.
    pub fixed_pitch: bool,
    /// `Serif` (flag bit 2); `None` when the face does not say.
    pub serif: Option<bool>,
    /// `Italic` (flag bit 7) or a non-zero `ItalicAngle`.
    pub italic: bool,
    /// `FontWeight`, 100–900; 400 normal, 700 bold.
    pub weight: u16,
    /// `FontStretch` as a step, 1 (`UltraCondensed`) to 9
    /// (`UltraExpanded`); 5 is `Normal`, as `OS/2.usWidthClass` counts.
    pub width: u8,
}

impl Default for FaceClass {
    fn default() -> Self {
        Self {
            fixed_pitch: false,
            serif: None,
            italic: false,
            weight: 400,
            width: 5,
        }
    }
}

impl FaceClass {
    /// A regular-weight, normal-width, upright proportional face of unknown
    /// serif style.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Set [`Self::fixed_pitch`], returning `self`.
    #[must_use]
    pub const fn with_fixed_pitch(mut self, fixed: bool) -> Self {
        self.fixed_pitch = fixed;
        self
    }

    /// Set [`Self::serif`], returning `self`.
    #[must_use]
    pub const fn with_serif(mut self, serif: Option<bool>) -> Self {
        self.serif = serif;
        self
    }

    /// Set [`Self::italic`], returning `self`.
    #[must_use]
    pub const fn with_italic(mut self, italic: bool) -> Self {
        self.italic = italic;
        self
    }

    /// Set [`Self::weight`], clamped to 100–900, returning `self`.
    #[must_use]
    pub fn with_weight(mut self, weight: u16) -> Self {
        self.weight = weight.clamp(100, 900);
        self
    }

    /// Set [`Self::width`], clamped to 1–9, returning `self`.
    #[must_use]
    pub fn with_width(mut self, width: u8) -> Self {
        self.width = width.clamp(1, 9);
        self
    }

    /// Whether the weight is semibold or heavier (600+), the threshold
    /// `pdfcer_text::text_extract::FontWeight::is_bold` uses.
    #[must_use]
    pub const fn is_bold(&self) -> bool {
        self.weight >= 600
    }

    /// How far `other` is from this class: fixed pitch outweighs serif
    /// style, which outweighs slant, which outweighs weight and width.
    #[must_use]
    pub fn distance(&self, other: &Self) -> u32 {
        let mut d = 0;
        if self.fixed_pitch != other.fixed_pitch {
            d += 100;
        }
        if let (Some(a), Some(b)) = (self.serif, other.serif)
            && a != b
        {
            d += 50;
        }
        if self.italic != other.italic {
            d += 20;
        }
        d += u32::from(self.weight.abs_diff(other.weight)) / 20;
        d + 3 * u32::from(self.width.abs_diff(other.width))
    }
}

/// An installed face the ladder may pick, as its provider describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FaceCandidate {
    /// The provider's own handle; [`ReplacementFaces::plan`] receives it back.
    pub id: usize,
    /// Where the face came from (a file path), for the disclosure.
    pub source: String,
    /// Name ID 6, or the provider's derived name when the face has none
    /// ([`Self::name_derived`]).
    pub postscript_name: String,
    /// Name ID 16, else name ID 1.
    pub family: String,
    /// The face's class.
    pub class: FaceClass,
    /// The requested characters its cmap does not map.
    pub missing: Vec<char>,
    /// `OS/2.fsType`; `None` when the face has no `OS/2` table.
    pub fs_type: Option<FsTypeBits>,
    /// The face has no name ID 6, so [`Self::postscript_name`] was derived
    /// (from the family name); the ladder's disclosure says so.
    pub name_derived: bool,
}

impl FaceCandidate {
    /// A candidate of default class, covering everything, with no `OS/2`.
    #[must_use]
    pub fn new(id: usize, source: &str, postscript_name: &str, family: &str) -> Self {
        Self {
            id,
            source: source.to_owned(),
            postscript_name: postscript_name.to_owned(),
            family: family.to_owned(),
            class: FaceClass::default(),
            missing: Vec::new(),
            fs_type: None,
            name_derived: false,
        }
    }

    /// Set [`Self::class`], returning `self`.
    #[must_use]
    pub const fn with_class(mut self, class: FaceClass) -> Self {
        self.class = class;
        self
    }

    /// Set [`Self::missing`], returning `self`.
    #[must_use]
    pub fn with_missing(mut self, missing: Vec<char>) -> Self {
        self.missing = missing;
        self
    }

    /// Mark [`Self::postscript_name`] as derived, returning `self`.
    #[must_use]
    pub const fn with_derived_name(mut self) -> Self {
        self.name_derived = true;
        self
    }

    /// Set [`Self::fs_type`], returning `self`.
    #[must_use]
    pub const fn with_fs_type(mut self, fs_type: FsTypeBits) -> Self {
        self.fs_type = Some(fs_type);
        self
    }
}

/// `base_font` without a §9.6.4 subset tag (`ABCDEF+`).
#[must_use]
pub fn strip_subset_tag(base_font: &str) -> &str {
    match base_font.split_once('+') {
        Some((tag, rest)) if tag.len() == 6 && tag.bytes().all(|b| b.is_ascii_uppercase()) => rest,
        _ => base_font,
    }
}

/// Rung 1: whether `postscript_name` (name ID 6) is `base_font` with any
/// subset tag removed. Exact, case-sensitive.
#[must_use]
pub fn postscript_name_matches(postscript_name: &str, base_font: &str) -> bool {
    !postscript_name.is_empty() && postscript_name == strip_subset_tag(base_font)
}

/// Installed faces a shell offers the ladder. Core reads no files: the
/// shell describes its faces and cuts the subset of the one picked.
pub trait ReplacementFaces: fmt::Debug + Send + Sync {
    /// Every offered face, its [`FaceCandidate::missing`] taken against
    /// `chars`.
    fn candidates(&self, chars: &[char]) -> Vec<FaceCandidate>;

    /// A subset of `candidate` carrying `chars`, to embed (§9.7.4).
    ///
    /// # Errors
    ///
    /// Why it cannot be cut, in a sentence; the ladder discloses it and
    /// tries the next face.
    fn plan(&self, candidate: &FaceCandidate, chars: &[char]) -> Result<FontEmbedPlan, String>;
}
