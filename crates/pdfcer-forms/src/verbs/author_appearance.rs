//! The font and appearance an authored field is created with.

/// Which font a field's variable text is drawn in (`/DA`, ISO 32000-1
/// §12.7.3.3), for [`FieldAppearance`].
///
/// # Why two variants rather than a font name string
///
/// `/DA` names a font by a **resource key**, and that key has to resolve in
/// the `/AcroForm` `/DR` `/Font` dictionary or the field draws with whatever
/// the reader falls back to — which is not an error anyone sees, just text in
/// the wrong face. A bare `Vec<u8>` API would let a caller write a `/DA` that
/// names nothing, and nothing would say so.
///
/// So the two cases are separated: one pdfcer can GUARANTEE by authoring the
/// resource, and one it can only CHECK.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum FieldFont {
    /// One of the standard 14 (§9.6.2.2). pdfcer **ensures the resource
    /// exists** in `/AcroForm` `/DR` `/Font`, authoring the program-free
    /// dictionary §9.6.2.1 permits if it is not already there, and uses the
    /// conventional short key — `Helv`, `TiRo`, `Cour`, `ZaDb`, `Symb` — that
    /// Acrobat writes and every reader expects.
    ///
    /// This variant cannot fail for want of a resource, which is why it is
    /// the one a shell should offer by default.
    Standard(pdfcer_fonts::fontdata::Std14),
    /// A resource key **already present** in `/AcroForm` `/DR` `/Font` — an
    /// embedded face the document's own author put there.
    ///
    /// ⚠️ **Refused by name if it is not there**
    /// (`EditError::FieldFontNotInResources`). pdfcer will not author a
    /// `/DA` naming a font that does not resolve: the field would render in a
    /// substituted face, look plausible, and be wrong in a way the operator
    /// has no way to see.
    Resource(Vec<u8>),
}

/// How a field's **variable text** is drawn — the `/DA` string (ISO 32000-1
/// §12.7.3.3, Table 224/228).
///
/// # `size` of `0.0` means AUTO, and that is the standard's own convention
///
/// §12.7.3.3: a size of zero tells the reader to choose one that fits the
/// box. pdfcer honours it the same way its filler already does, so a field
/// set to `0.0` re-fits as its value changes rather than clipping. Acrobat
/// spells this "Auto" and it is the default for a new text field.
///
/// # Colour is the TEXT colour, not the box
///
/// `/DA`'s colour operator sets the **non-stroking** colour used for the
/// value's glyphs. The box's own fill and border are `/MK` `/BG` and `/BC`
/// (`WidgetEdit::background`, `WidgetEdit::border_color`) — a different
/// dictionary, set by a different verb, and conflating them is the single
/// most likely way to produce a field that looks nothing like intended.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FieldAppearance {
    /// The face.
    pub font: FieldFont,
    /// Points; `0.0` is Table 224's **auto-size**.
    pub size: f64,
    /// The colour of the drawn text.
    pub color: pdfcer_fonts::vartext::TextColor,
}

impl FieldAppearance {
    /// A `/DA` in one of the standard 14, at `size` points (`0.0` = auto),
    /// in `color`.
    #[must_use]
    pub fn standard(
        font: pdfcer_fonts::fontdata::Std14,
        size: f64,
        color: pdfcer_fonts::vartext::TextColor,
    ) -> Self {
        Self {
            font: FieldFont::Standard(font),
            size,
            color,
        }
    }

    /// A `/DA` naming a font resource **already in** `/AcroForm` `/DR`
    /// `/Font`, at `size` points (`0.0` = auto), in `color`.
    ///
    /// ⚠️ Refused with `EditError::FieldFontNotInResources` if the key is
    /// not there — see [`FieldFont::Resource`].
    ///
    /// # Why this constructor exists at all
    ///
    /// [`FieldAppearance`] is `#[non_exhaustive]`, so a caller **outside this
    /// crate cannot build one with a struct literal** — and this variant had
    /// no other route. An in-crate test would never have noticed: it can use
    /// the literal freely. The out-of-crate integration test could not
    /// compile, which is the only place that constraint is felt.
    #[must_use]
    pub fn resource(
        name: impl Into<Vec<u8>>,
        size: f64,
        color: pdfcer_fonts::vartext::TextColor,
    ) -> Self {
        Self {
            font: FieldFont::Resource(name.into()),
            size,
            color,
        }
    }
}

impl FieldFont {
    /// The `/DR /Font` key this face is drawn under and the standard face
    /// whose metrics lay it out; a `Resource` pdfcer cannot measure borrows
    /// Helvetica's metrics under the caller's name.
    #[must_use]
    pub fn staged_key(&self) -> (Vec<u8>, pdfcer_fonts::fontdata::Std14) {
        match self {
            Self::Standard(f) => (super::button_look::std14_resource_key(*f).to_vec(), *f),
            Self::Resource(name) => (name.clone(), pdfcer_fonts::fontdata::Std14::Helvetica),
        }
    }
}
