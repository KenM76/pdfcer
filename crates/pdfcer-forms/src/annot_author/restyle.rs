//! Partial style overrides for an existing annotation, and the pure
//! spec rewrites that apply them.

use super::{
    BorderDash, Color, FreeTextFrame, LineEnding, MarkupSpec, StampFit, StampStyle, StickyIcon,
    TextAnnotSpec,
};
use pdfcer_fonts::fontdata::Std14;

/// A change to one optional style property: set it, or remove it.
///
/// `Option<StyleEdit<T>>` gives the three states a partial style override
/// genuinely has, without the unreadable `Option<Option<T>>`:
///
/// | value | meaning |
/// |---|---|
/// | `None` | leave this property exactly as the file has it |
/// | `Some(StyleEdit::Set(v))` | make it `v` |
/// | `Some(StyleEdit::Clear)` | remove it — no stroke, transparent interior, fully opaque |
///
/// The third state has to exist and cannot be folded into the second.
/// "No border colour" is a real markup style (a filled rectangle with no
/// outline), and §12.5.6 spells it as an **absent** `/C`, not as a
/// colour — there is no "transparent" value in a DeviceRGB array. Exactly
/// the same argument the ce-dimension
/// `pdfcer_dimension::style::StyleOverrides` makes for its `tolerance`
/// field: inherit and explicitly-none are different requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleEdit<T> {
    /// Set the property to this value.
    Set(T),
    /// Remove the property, restoring the standard's default for it.
    Clear,
}

/// A partial style override for an existing markup annotation, applied by
/// `pdfcer_core::edit::EditSession::set_markup_style`.
///
/// Every field is `None` by default, so `MarkupStyle { width: Some(3.0),
/// ..Default::default() }` changes the border width and nothing else.
/// That shape is deliberate: a Format tab whose colour picker also had to
/// restate the current width would overwrite whatever the operator had
/// set from the other control.
/// Deliberately **not** `#[non_exhaustive]`, unlike the report types this
/// module returns. `#[non_exhaustive]` on an INPUT struct makes it
/// unbuildable from another crate — `pdfcer` cannot write
/// `MarkupStyle { .. }` at all — so it belongs on the outputs a consumer
/// `match`es, not on the ones it constructs. The house precedent is
/// `pdfcer_dimension::style::StyleOverrides`, which is the same kind of
/// thing and is likewise plain. Adding a field here is a breaking change;
/// that is the honest cost of a struct callers build.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MarkupStyle {
    /// `/C` — the stroke/border colour (§12.5.6).
    pub stroke: Option<StyleEdit<Color>>,
    /// `/IC` — the interior (fill) colour. Meaningful for `Square`,
    /// `Circle` and `Polygon`, and for `Line`, where it fills the closed
    /// line endings (§12.5.6.7 Table 175); ignored by the subtypes that have no
    /// interior, which is a property of the shape and not an error.
    pub interior: Option<StyleEdit<Color>>,
    /// `/BS` `/W` — the stroke width in points.
    ///
    /// ⚠️ For every subtype except `Square` and `Circle` this **moves
    /// `/Rect`**: the rectangle is derived from the geometry plus a margin
    /// that contains the stroke and any arrowheads, so a wider pen needs a
    /// bigger box. Reported in `pdfcer_vector::annot_outcome::MarkupStyleChange::rect_after`.
    pub width: Option<f64>,
    /// `/CA` — the annotation's constant opacity, `0.0`–`1.0`
    /// (§12.5.2, Table 164).
    ///
    /// Applied to the annotation **as composited onto the page**, not
    /// inside its appearance stream — so it does not compound with
    /// anything, because pdfcer's generated appearances leave their own
    /// graphics-state alpha at 1.0. See
    /// [`pdfcer_annot::annot::Annotation::constant_alpha`].
    pub opacity: Option<StyleEdit<f64>>,
    /// `/LE` — the line-ending styles (§12.5.6.7, Table 176). `Line`
    /// only.
    ///
    /// **`Clear` REMOVES the key; it does not write `[/None /None]`**
    /// (`Pass 258.0`, `pdfcer-gui` request 2026-09-06). This field was a
    /// bare `Option<(LineEnding, LineEnding)>` until then, which made
    /// *"draw no arrowheads"* expressible and *"have no `/LE` at all"*
    /// not — so an operator who turned an arrow's heads off got a file
    /// that no longer matched the one they opened, differing in a key
    /// neither UI shows. Table 176's default for both ends **is**
    /// `/None`, so the written array said exactly what its absence would
    /// have said: the least informative option available.
    ///
    /// `Set((None, None))` still writes the explicit array, for a caller
    /// that wants the key present and empty-handed. The two are different
    /// bytes and this project does not treat different bytes as the same
    /// document.
    pub endings: Option<StyleEdit<(LineEnding, LineEnding)>>,
    /// `/BS` `/S` + `/D` — the border **line style**: dashed, or solid
    /// (§12.5.4, Table 166).
    ///
    /// `Set(dash)` makes the border dashed with that pattern; `Clear`
    /// makes it solid; `None` leaves whatever the annotation already has,
    /// **including a dash pdfcer did not author** — which is the whole
    /// point of the field's existence.
    ///
    /// A restyle that does not mention `dash` preserves the existing one.
    ///
    /// Ignored by the text-markup family, which has no border; ask
    /// `pdfcer_annot::markup_note::MarkupStyleSupport::takes_border` rather than assuming.
    pub dash: Option<StyleEdit<BorderDash>>,
    /// `/BE` — the cloudy border effect (§12.5.4, Table 167), `Pass 264.3`.
    ///
    /// `Set(i)` makes the border cloudy at intensity `i` (`0.0..=2.0`,
    /// Table 167's continuous range — out of range or non-finite is
    /// `pdfcer_core::edit::EditError::BorderEffectIntensityOutOfRange`); on a cloud it
    /// changes the intensity. `Clear` makes the border straight and removes
    /// `/BE` (and, on a `/Square`, the `/RD` inset the cloud's bulge
    /// wrote). `None` leaves the effect as it is.
    ///
    /// `/Square` and `/Polygon` only — the subtypes pdfcer bakes a cloud
    /// for. A `/Polygon` made cloudy becomes a [`MarkupSpec::Cloud`] and
    /// a cloud made straight becomes a plain `/Polygon`; the subtype is
    /// `/Polygon` either way. Anything else is
    /// `pdfcer_core::edit::EditError::StylePropertyNotApplicable`; ask
    /// `pdfcer_annot::markup_note::MarkupStyleSupport::takes_border_effect`.
    pub border_effect: Option<StyleEdit<f64>>,
}

impl MarkupStyle {
    /// Whether this override changes nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// What to change about an existing text-bearing annotation's appearance —
/// `pdfcer_core::edit::EditSession::set_text_annot_style`.
///
/// # Why this is not `MarkupStyle`
///
/// `MarkupStyle` reaches its annotation through
/// [`super::spec_from_dict`], whose arms are the geometric family and
/// the four text markups. **There is no `/Text` arm**, and its own
/// `SpecReadError::UnsupportedSubtype` names `Text` explicitly. So the two
/// verbs are not a split anyone chose for tidiness — they read through
/// different functions because the two families are modelled by different
/// spec types, and `TextAnnotSpec` only became readable in `Pass 258.1`.
///
/// # A field left `None` is left alone
///
/// Same contract as `MarkupStyle`: this is an override set, not a
/// replacement. A call that names only the icon does not touch the colour.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextAnnotStyle {
    /// `/Name` — which icon a `/Text` sticky note displays (§12.5.6.4).
    ///
    /// **`/Text` only.** Refused by name on any other subtype
    /// (`pdfcer_core::edit::EditError::StylePropertyNotApplicable`): a `/Stamp`'s face comes
    /// from its own `/Name` vocabulary and a `/FreeText` has no icon at all,
    /// so silently ignoring this would be the swallowed-`width` defect
    /// `Pass 258.0` closed, one family along.
    pub icon: Option<StickyIcon>,
    /// `/C` — the annotation's colour (§12.5.2, Table 164).
    ///
    /// # Why this cannot CLEAR the colour, unlike `MarkupStyle::stroke`
    ///
    /// `TextAnnotSpec`'s three variants all carry a **required** `Color`:
    /// a sticky note's icon, a stamp's face and a free text's frame are
    /// drawn in one, and "no colour" is not a state the authoring type can
    /// express. A `StyleEdit::Clear` here would have to invent a fallback —
    /// silently picking yellow for a note whose colour an operator asked to
    /// remove — so the option is not offered rather than offered and faked.
    ///
    /// The read half reports the file's truth either way:
    /// [`pdfcer_annot::annot::Annotation::color`] distinguishes an absent `/C`
    /// from an explicitly empty one.
    pub color: Option<Color>,
    /// A new label size in points, for a `/Stamp` or a `/FreeText`
    /// (`Pass 292.0`).
    ///
    /// # The gap this closes
    ///
    /// `Pass 287.0` made a stamp's label size a property and let an operator
    /// choose it **when placing the stamp**. Afterwards there was no verb at
    /// all — not a refusal, nothing to call — so a stamp already on the page
    /// had a size that could be neither read nor changed. The consuming shell
    /// declined to work around it by deleting and re-authoring the
    /// annotation, and was right to: that changes the object id, drops any
    /// reply thread hanging off it, and turns one undo step into two.
    ///
    /// # Refused by name on a sticky note
    ///
    /// A `/Text` annotation draws an ICON, not text, so there is no label to
    /// size — `pdfcer_core::edit::EditError::StylePropertyNotApplicable`, the same treatment
    /// [`Self::icon`] gets on the other two subtypes and for the same reason
    /// (`Pass 258.0`: a silently swallowed request is worse than a named
    /// refusal).
    ///
    /// # What it does to the box
    ///
    /// Re-sizing a label can make it stop fitting the rectangle it is in, so
    /// the re-bake runs the SAME fit policy the authoring path runs (see
    /// [`Self::stamp_fit`]) and reports the outcome in
    /// `pdfcer_vector::annot_review::TextAnnotStyleChange::stamp_label_fit`. Writing `/DA` without
    /// touching `/Rect` would re-open the clipped-stamp trap `Pass 287.0`
    /// closed, through a different route.
    pub font_size: Option<f64>,
    /// Which fit policy the re-bake uses when a resized label no longer fits
    /// its box (`Pass 292.0`). Ignored unless [`Self::font_size`] or
    /// [`Self::label`] is set, and meaningless on a `/FreeText`.
    ///
    /// `None` means [`crate::annot_author::StampFit::GrowToText`], the
    /// authoring default — the box widens and the operator can SEE that it
    /// did, which is the least surprising thing to do to a rectangle nobody
    /// asked to change.
    ///
    /// It is a caller's choice rather than a recovered one because **nothing
    /// in the file records the author's fit intent**, and a guess from the
    /// current geometry would invent a decision nobody made. Same reason
    /// `text_spec_from_dict` does not recover it.
    pub stamp_fit: Option<StampFit>,
    /// On a `/FreeText` pdfcer cannot redraw faithfully, redraw it anyway as
    /// pdfcer's plain-text rendering instead of refusing (pdfcer-gui request
    /// G148). Default `false`: refuse.
    ///
    /// Two cases. A **foreign** appearance (one no pdfcer layout reproduces)
    /// is replaced and wrapped within its box, since its wrapping cannot be
    /// measured and wrapping keeps the text inside the rectangle. **Rich
    /// text**: `/RC` and `/DS` are removed and `/Contents` is drawn, reported
    /// in `pdfcer_vector::annot_review::TextAnnotStyleChange::rich_text_dropped`. Ignored on the other
    /// subtypes.
    pub redraw_as_plain: bool,
    /// `/CA`, the annotation's constant opacity `0.0`–`1.0` (§12.5.2 Table
    /// 170), composited onto the page with the whole appearance. `Clear`
    /// removes the key (opaque). Any of the three subtypes.
    pub opacity: Option<StyleEdit<f64>>,
    /// A `/FreeText`'s background (written as `/IC`, painted under the text
    /// across its rectangle). `Clear` makes it transparent. `/FreeText`
    /// only, like every field below.
    pub fill: Option<StyleEdit<Color>>,
    /// The border width in points (`/BS /W`); `0.0` removes the border. A
    /// width given to a box with no border draws one in [`Self::color`],
    /// else black.
    pub border_width: Option<f64>,
    /// `/BS /D`: `Set` dashes the border, `Clear` makes it solid.
    pub dash: Option<StyleEdit<BorderDash>>,
    /// The text colour, the colour operator of `/DA`.
    pub text_color: Option<pdfcer_fonts::vartext::TextColor>,
    /// The text face, the font of `/DA` (a standard-14 face; symbolic faces
    /// are refused by the re-bake).
    pub font: Option<Std14>,
    /// A `/Stamp`'s label, the words on its face. `Set` replaces them (an
    /// empty or blank label is `pdfcer_core::edit::EditError::StampLabelEmpty`); `Clear`
    /// returns to the default words of the stamp's `/Name`. The recovered
    /// size is kept and [`Self::stamp_fit`] decides a label that no longer
    /// fits. `/Contents`, the comment about the stamp, is not touched.
    /// `/Stamp` only.
    pub label: Option<StyleEdit<String>>,
}

/// Apply a [`MarkupStyle`] to a [`MarkupSpec`], leaving
/// every property the override did not mention exactly as the file had
/// it.
///
/// A free function taking and returning the spec by value rather than a
/// method mutating one: the spec came out of a dictionary read and goes
/// straight into `build_appearance`, so there is no state to keep, and a
/// pure transformation is what the tests want to exercise without a
/// document.
///
/// # The two shapes that look like bugs and are not
///
/// **`interior` on a subtype with no interior is ignored, not an error.**
/// `PolyLine` and `Ink` have no `/IC` and nothing to fill. A
/// Format tab that shows one set of controls for every markup type will
/// send `interior` along with everything else; refusing would make the
/// colour change fail because an unrelated control had a value.
///
/// **`endings` applies only to `Line`.** §12.5.6.7 defines `/LE` for
/// `Line`, and §12.5.6.13 for `PolyLine` — but pdfcer's `PolyLine`
/// authoring does not emit endings, so accepting them here would set a
/// field `build_appearance` then ignores, which is worse than not
/// accepting them. Named rather than silently dropped: it is a real
/// remainder, not a decision.
/// Apply a [`TextAnnotStyle`] to a spec, leaving every field the caller did
/// not name exactly as it was.
///
/// A free function beside [`apply_markup_style`], and shaped like it, so the
/// two override models stay legible as the same idea applied to two spec
/// families rather than drifting into two conventions.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn apply_text_annot_style(
    spec: TextAnnotSpec,
    style: &TextAnnotStyle,
    // The MEASURED `multiline` for a `/FreeText` -- see
    // `EditSession::measure_free_text_multiline`. `None` keeps whatever the
    // spec carries, which for a spec straight out of the reader is `false`;
    // the caller is expected to have decided by then whether re-baking at
    // all is safe.
    measured_multiline: Option<bool>,
) -> TextAnnotSpec {
    match spec {
        TextAnnotSpec::Sticky {
            rect,
            icon,
            contents,
            color,
            open,
        } => TextAnnotSpec::Sticky {
            rect,
            icon: style.icon.clone().unwrap_or(icon),
            contents,
            color: style.color.unwrap_or(color),
            open,
        },
        TextAnnotSpec::Stamp {
            rect,
            name,
            label,
            color,
            style: stamp_style,
        } => TextAnnotSpec::Stamp {
            rect,
            name,
            // `Clear` returns the face to the `/Name`'s default words.
            label: match &style.label {
                Some(StyleEdit::Set(text)) => Some(text.clone()),
                Some(StyleEdit::Clear) => None,
                None => label,
            },
            color: style.color.unwrap_or(color),
            style: restyled_stamp_style(stamp_style, style),
        },
        // A `/FreeText`'s `/C` is its FRAME colour, and the spec models it
        // as `Option<Color>` because a frameless text box is a real thing.
        // `Some` sets it; `None` leaves it, which means this verb cannot
        // REMOVE a frame -- the same limit `TextAnnotStyle::color` documents
        // for the other two, and for the same reason: there is no way to
        // say "remove" that is distinguishable from "do not touch".
        TextAnnotSpec::FreeText {
            rect,
            text,
            font,
            font_size,
            color,
            quadding,
            multiline,
            border,
            border_width,
            frame,
        } => {
            let (border, border_width, frame) =
                restyled_free_text_frame(style, border, border_width, frame);
            TextAnnotSpec::FreeText {
                rect,
                text,
                font: style.font.unwrap_or(font),
                // Written through `/DA`'s `Tf` by the re-bake (G148).
                font_size: style.font_size.unwrap_or(font_size),
                color: style.text_color.unwrap_or(color),
                quadding,
                // The measured value wins over the reader's placeholder.
                multiline: measured_multiline.unwrap_or(multiline),
                border,
                border_width,
                frame,
            }
        }
    }
}

/// A `/FreeText`'s border colour, width and frame after `style`. A width on
/// a borderless box gives it a border, in `style.color` else black; a zero
/// width removes it.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn restyled_free_text_frame(
    style: &TextAnnotStyle,
    border: Option<Color>,
    border_width: f64,
    mut frame: FreeTextFrame,
) -> (Option<Color>, f64, FreeTextFrame) {
    let mut border = style.color.or(border);
    let mut border_width = border_width;
    if let Some(w) = style.border_width {
        border_width = w.max(0.0);
        border = (border_width > 0.0).then(|| border.unwrap_or(Color::Gray(0.0)));
    }
    match &style.fill {
        Some(StyleEdit::Set(c)) => frame.fill = Some(*c),
        Some(StyleEdit::Clear) => frame.fill = None,
        None => {}
    }
    match &style.dash {
        Some(StyleEdit::Set(d)) => frame.dash = Some(d.clone()),
        Some(StyleEdit::Clear) => frame.dash = None,
        None => {}
    }
    (border, border_width, frame)
}

/// A stamp's label style after `style`: the size and fit policy when a size
/// was named, otherwise untouched.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn restyled_stamp_style(stamp_style: StampStyle, style: &TextAnnotStyle) -> StampStyle {
    // The stamp's own sizing survives a colour restyle untouched —
    // a restyle that quietly resized the label would be the same
    // class of surprise `Pass 287.0` exists to remove. `Pass 292.0`
    // adds the OTHER half: when the caller asks for a size, it is
    // applied here, and the fit policy comes with it because a new
    // size can stop fitting the old box.
    let fit = style.stamp_fit.unwrap_or_default();
    match (style.font_size, &style.label) {
        (Some(size), _) => stamp_style.with_font_size(Some(size)).with_fit(fit),
        (None, Some(_)) => stamp_style.with_fit(fit),
        (None, None) => stamp_style,
    }
}

/// `Clear` draws no endings; dropping the `/LE` key is `set_markup_style`'s
/// business, since a `MarkupSpec` cannot say "absent".
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn restyled_endings(
    current: (LineEnding, LineEnding),
    edit: Option<StyleEdit<(LineEnding, LineEnding)>>,
) -> (LineEnding, LineEnding) {
    match edit {
        None => current,
        Some(StyleEdit::Clear) => (LineEnding::None, LineEnding::None),
        Some(StyleEdit::Set(e)) => e,
    }
}

/// Returns `spec` with every field `style` names overridden and the rest
/// kept, so a partial restyle never resets what the operator left alone.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn apply_markup_style(spec: MarkupSpec, style: &MarkupStyle) -> MarkupSpec {
    // `None` = leave alone; `Some(Clear)` = remove; `Some(Set(c))` = set.
    fn colour(current: Option<Color>, edit: Option<StyleEdit<Color>>) -> Option<Color> {
        match edit {
            None => current,
            Some(StyleEdit::Clear) => None,
            Some(StyleEdit::Set(c)) => Some(c),
        }
    }
    // A required (non-optional) colour cannot be cleared — §12.5.6.7's
    // `/Line` and §12.5.6.10's text markup draw a stroke unconditionally,
    // so "no colour" there means black rather than an invisible
    // annotation the operator cannot find again.
    fn required(current: Color, edit: Option<StyleEdit<Color>>) -> Color {
        match edit {
            None => current,
            Some(StyleEdit::Clear) => Color::Gray(0.0),
            Some(StyleEdit::Set(c)) => c,
        }
    }
    // Widths are clamped non-negative: §12.5.4's `/W` is the border width
    // in points, and a negative pen has no meaning, while
    // `build_appearance` would happily inset a rectangle by it and
    // produce a shape larger than its own BBox.
    let width = |current: f64| style.width.map_or(current, |w| w.max(0.0));
    let cloud_before = match &spec {
        MarkupSpec::Cloud { intensity, .. } => Some(*intensity),
        _ => None,
    };

    match spec {
        MarkupSpec::Square {
            rect,
            border,
            interior,
            border_width,
            border_effect,
        } => MarkupSpec::Square {
            rect,
            border: colour(border, style.stroke),
            interior: colour(interior, style.interior),
            border_width: width(border_width),
            // Kept unless `border_effect` names it: restyling a cloudy box's
            // colour keeps it cloudy.
            border_effect: match style.border_effect {
                None => border_effect,
                Some(StyleEdit::Clear) => None,
                Some(StyleEdit::Set(i)) => Some(i),
            },
        },
        MarkupSpec::Circle {
            rect,
            border,
            interior,
            border_width,
        } => MarkupSpec::Circle {
            rect,
            border: colour(border, style.stroke),
            interior: colour(interior, style.interior),
            border_width: width(border_width),
        },
        MarkupSpec::Line {
            start,
            end,
            color,
            width: w,
            endings,
            interior,
        } => MarkupSpec::Line {
            start,
            end,
            interior: colour(interior, style.interior),
            color: required(color, style.stroke),
            width: width(w),
            // `Clear` draws no endings AND drops the key; the
            // key-dropping half is the dictionary's business and is done
            // by `set_markup_style`, since `MarkupSpec` has no way to say
            // "absent" — see `MarkupStyle::endings`.
            endings: restyled_endings(endings, style.endings),
        },
        MarkupSpec::Ink {
            strokes,
            color,
            width: w,
        } => MarkupSpec::Ink {
            strokes,
            color: required(color, style.stroke),
            width: width(w),
        },
        // A cloud is a `/Polygon` with `/BE`, so `border_effect` moves a
        // polygon between the two variants.
        MarkupSpec::Polygon {
            vertices,
            border,
            interior,
            width: w,
        }
        | MarkupSpec::Cloud {
            vertices,
            border,
            interior,
            width: w,
            ..
        } => {
            let border = colour(border, style.stroke);
            let interior = colour(interior, style.interior);
            let width = width(w);
            let intensity = match style.border_effect {
                None => cloud_before,
                Some(StyleEdit::Clear) => None,
                Some(StyleEdit::Set(i)) => Some(i),
            };
            match intensity {
                Some(intensity) => MarkupSpec::Cloud {
                    vertices,
                    border,
                    interior,
                    width,
                    intensity,
                },
                None => MarkupSpec::Polygon {
                    vertices,
                    border,
                    interior,
                    width,
                },
            }
        }
        MarkupSpec::PolyLine {
            vertices,
            color,
            width: w,
            endings,
            interior,
        } => MarkupSpec::PolyLine {
            vertices,
            color: required(color, style.stroke),
            width: width(w),
            interior: colour(interior, style.interior),
            endings: restyled_endings(endings, style.endings),
        },
        MarkupSpec::TextMarkup { kind, quads, color } => MarkupSpec::TextMarkup {
            kind,
            quads,
            color: required(color, style.stroke),
        },
    }
}
