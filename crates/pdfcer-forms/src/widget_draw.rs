//! Appearances for form-field widgets that carry no `/AP`, built at view
//! time and never written to the file.
//!
//! ISO 32000-1 §12.7.3.3: for a variable-text field without an appearance
//! stream "the conforming reader shall construct an appearance stream
//! dynamically at viewing time"; §12.5.2's `/AP` row lets a handler supply
//! its own appearance for any widget. The obligation is on pixels, not
//! bytes: [`WidgetAppearances`] lays a widget out exactly as
//! `pdfcer_core::edit::EditSession::regenerate_appearances` would, and hands the
//! result to a renderer. The document is untouched.

// Moved from pdfcer-core unchanged (decision 230); its arithmetic predates
// the lint and is baselined debt in tools/panic-allows-baseline.txt.
#![allow(clippy::arithmetic_side_effects)]

use std::borrow::Cow;
use std::collections::HashMap;

use crate::annot_author::{self, CheckStyle, WidgetChrome};
use crate::field_display::choice_display_text;
use crate::field_display::{self, DisplayNotes};
use crate::forms::{self, ButtonKind, Field, FieldFlags, FieldType, FieldValue, Widget};
use pdfcer_annot::annot::AppearanceKind;
use pdfcer_fonts::textstring::decode_text_string;
use pdfcer_fonts::vartext::FontResource;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::view::DocumentView;

pub(crate) mod geometry;
#[doc(hidden)]
pub mod signature;
pub use geometry::{FieldCaret, FieldTextChar, FieldTextGeometry, FieldTextLine, PagePoint};
pub use signature::{
    APPEARANCE_MAX_SIZE, APPEARANCE_MIN_SIZE, SignatureAppearance, SignatureAppearanceBuilder,
    SignatureAppearanceError, SignatureImage, SignatureLabels,
};

/// The `/DA` used when neither the field nor the form states one.
const FALLBACK_DA: &[u8] = b"/Helv 0 Tf 0 g";

/// Which kind of widget an appearance was synthesized for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SynthesizedKind {
    /// A text field (`/FT /Tx`).
    Text,
    /// A list or combo box (`/FT /Ch`).
    Choice,
    /// A check box.
    CheckBox,
    /// A radio button.
    RadioButton,
    /// A push button (its `/MK /CA` caption).
    PushButton,
    /// An unsigned signature field (§12.7.4.5): its `/MK` background and
    /// border and a neutral vector "sign here" mark, no text.
    SignaturePlaceholder,
    /// A signed signature field: its `/MK` chrome and its signature
    /// dictionary's `/Name` and `/M` (§12.8.1 Table 252), nothing else. No
    /// validity is claimed or checked.
    Signature,
}

/// A view-time appearance for one widget: a form XObject's dict and its
/// content, ready to place on the widget's `/Rect` per §12.5.5.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SynthesizedAppearance {
    /// The form dict: `/BBox`, `/Resources`, and `/Matrix` for a
    /// quarter-turned widget (`/MK /R`).
    pub ap_dict: Dict,
    /// The content-stream bytes (unfiltered).
    pub content: Vec<u8>,
    /// What was drawn.
    pub kind: SynthesizedKind,
    /// What was formatted, declined or ignored in drawing it.
    pub notes: DisplayNotes,
}

/// A document's form, parsed once, from which per-widget appearances are
/// synthesized.
#[derive(Debug, Clone)]
pub struct WidgetAppearances {
    fields: Vec<Field>,
    /// Widget id -> (field index, widget index).
    index: HashMap<ObjId, (usize, usize)>,
    fonts: Vec<FontResource>,
    faces: Vec<crate::richtext::draw::DrFace>,
    precedence: crate::richtext::RichStylePrecedence,
    default_da: Vec<u8>,
}

impl WidgetAppearances {
    /// Parse `view`'s interactive form; `None` when it has none.
    #[must_use]
    pub fn read(view: &DocumentView<'_>) -> Option<Self> {
        let form = forms::parse_acroform(view)?;
        let mut index = HashMap::new();
        for (fi, field) in form.fields.iter().enumerate() {
            for (wi, widget) in field.widgets.iter().enumerate() {
                index.insert(widget.id, (fi, wi));
            }
        }
        let fonts = crate::dr_fonts::dr_fonts_of(view, view);
        Some(Self {
            faces: crate::richtext::draw::dr_faces(view, &fonts),
            fonts,
            precedence: crate::richtext::RichStylePrecedence::default(),
            default_da: form
                .default_appearance
                .clone()
                .unwrap_or_else(|| FALLBACK_DA.to_vec()),
            fields: form.fields,
            index,
        })
    }

    /// Draw rich-text fields with `precedence` between `/DS` and `/DA`
    /// (RT-A6) instead of the default, as an editing session set the same
    /// way would.
    #[must_use]
    pub const fn with_rich_style_precedence(
        mut self,
        precedence: crate::richtext::RichStylePrecedence,
    ) -> Self {
        self.precedence = precedence;
        self
    }

    /// The appearance pdfcer would draw for widget `widget_id`, with the
    /// form's `/DR` fonts bound into its resources (a signature field keeps
    /// its own standard-14 `/Helv`). `None` for an unknown widget or one with
    /// no `/Rect`.
    #[must_use]
    pub fn appearance(
        &self,
        view: &DocumentView<'_>,
        widget_id: ObjId,
    ) -> Option<SynthesizedAppearance> {
        self.appearance_in(view, widget_id, AppearanceKind::Normal)
    }

    /// [`Self::appearance`] drawn as its `kind` appearance (§12.5.5 Table
    /// 168). Only a push button differs by state: `Down` draws its `/MK /AC`
    /// caption (else `/CA`) with the bevel inverted
    /// ([`WidgetChrome::with_pressed`]), `Rollover` its `/MK /RC` caption
    /// (else `/CA`). Every other widget draws its normal appearance.
    #[must_use]
    pub fn appearance_in(
        &self,
        view: &DocumentView<'_>,
        widget_id: ObjId,
        kind: AppearanceKind,
    ) -> Option<SynthesizedAppearance> {
        let &(fi, wi) = self.index.get(&widget_id)?;
        let field = self.fields.get(fi)?;
        let widget = field.widgets.get(wi)?;
        let rect = widget.rect?;
        let quarter = widget.rotation.unwrap_or(0).rem_euclid(360);
        let (w, h) = if quarter == 90 || quarter == 270 {
            (rect.height(), rect.width())
        } else {
            (rect.width(), rect.height())
        };
        let mut out = self.draw(view, field, widget, (w, h), kind)?;
        if field.field_type != Some(FieldType::Signature) {
            crate::dr_fonts::bind_dr_fonts_of(view, view, &mut out.ap_dict);
        }
        if let Some(m) = crate::dr_fonts::quarter_turn_matrix(quarter) {
            out.ap_dict.insert(
                Name::from(b"Matrix"),
                Object::Array(m.iter().map(|v| Object::Real(*v)).collect()),
            );
        }
        Some(out)
    }

    fn draw(
        &self,
        view: &DocumentView<'_>,
        field: &Field,
        widget: &Widget,
        (w, h): (f64, f64),
        state: AppearanceKind,
    ) -> Option<SynthesizedAppearance> {
        let chrome = chrome_of(widget);
        let da = field
            .default_appearance
            .as_deref()
            .unwrap_or(&self.default_da);
        let mut notes = DisplayNotes::default();
        let (kind, stored, multiline) = match field.field_type? {
            FieldType::Text => {
                let value = match &field.value {
                    FieldValue::Text(b) => decode_text_string(b).text,
                    _ => String::new(),
                };
                let multiline = field.flags.has(FieldFlags::MULTILINE);
                (SynthesizedKind::Text, value, multiline)
            }
            FieldType::Choice if field_display::is_list_box(field) => {
                let ti = field_display::raw_top_index(view, field);
                let rows = field_display::list_rows(field, None, ti, &mut notes);
                let ap = annot_author::build_list_box_appearance(
                    w,
                    h,
                    &rows,
                    da,
                    field.quadding,
                    &self.fonts,
                    chrome,
                )
                .ok()?;
                return Some(SynthesizedAppearance {
                    ap_dict: ap.ap_dict,
                    content: ap.content,
                    kind: SynthesizedKind::Choice,
                    notes,
                });
            }
            FieldType::Choice => {
                let value = choice_display_text(field).unwrap_or_default();
                (SynthesizedKind::Choice, value, false)
            }
            FieldType::Button => return self.button(field, widget, da, (w, h), chrome, state),
            FieldType::Signature => {
                return Some(signature::synthesized(view, field, &chrome, (w, h)));
            }
        };
        let rich = (kind == SynthesizedKind::Text)
            .then(|| self.rich_plan(view, field, da, &mut notes))
            .flatten();
        if let Some(plan) = rich {
            let ap =
                annot_author::build_field_rich_appearance(w, h, &plan, multiline, chrome).ok()?;
            return Some(SynthesizedAppearance {
                ap_dict: ap.ap_dict,
                content: ap.content,
                kind,
                notes,
            });
        }
        let (shown, red) = field_display::shown_value(view, field, &stored, &mut notes);
        let da = if red {
            Cow::Owned(field_display::red_da(da))
        } else {
            Cow::Borrowed(da)
        };
        let ap = self.text(field, &shown, &da, multiline, w, h, chrome)?;
        Some(SynthesizedAppearance {
            ap_dict: ap.ap_dict,
            content: ap.content,
            kind,
            notes,
        })
    }

    /// The rich-text plan for a text field's stored `/RV`, if it has one.
    fn rich_plan(
        &self,
        view: &DocumentView<'_>,
        field: &Field,
        da: &[u8],
        notes: &mut DisplayNotes,
    ) -> Option<crate::richtext::draw::RichPlan> {
        let rv_error = forms::rich_value_stream_error(view, field.id);
        let env = crate::richtext::draw::RichEnv {
            fonts: &self.fonts,
            faces: &self.faces,
            precedence: self.precedence,
            stored_rv_error: rv_error.as_deref(),
        };
        crate::richtext::draw::plan(field, None, da, &env, notes)
    }

    #[allow(clippy::too_many_arguments)] // the layout inputs, one each.
    fn text(
        &self,
        field: &Field,
        value: &str,
        da: &[u8],
        multiline: bool,
        w: f64,
        h: f64,
        chrome: WidgetChrome,
    ) -> Option<annot_author::FieldAppearance> {
        let shown = displayed_text(field, value);
        annot_author::build_field_text_appearance(
            w,
            h,
            &shown,
            da,
            field.quadding,
            multiline,
            comb_cells(field, multiline),
            &self.fonts,
            chrome,
        )
        .ok()
    }

    fn button(
        &self,
        field: &Field,
        widget: &Widget,
        da: &[u8],
        (w, h): (f64, f64),
        chrome: WidgetChrome,
        state: AppearanceKind,
    ) -> Option<SynthesizedAppearance> {
        let kind = field.button_kind.unwrap_or(ButtonKind::Check);
        if kind == ButtonKind::Push {
            let (caption, chrome) = match state {
                AppearanceKind::Down => (&widget.alternate_caption, chrome.with_pressed(true)),
                AppearanceKind::Rollover => (&widget.rollover_caption, chrome),
                _ => (&None, chrome),
            };
            let caption = caption
                .as_ref()
                .or(widget.caption.as_ref())
                .map(Vec::as_slice)
                .map(|c| decode_text_string(c).text)
                .unwrap_or_default();
            let ap =
                annot_author::build_push_button_appearance(w, h, &caption, da, &self.fonts, chrome)
                    .ok()?;
            return Some(SynthesizedAppearance {
                ap_dict: ap.ap_dict,
                content: ap.content,
                kind: SynthesizedKind::PushButton,
                notes: DisplayNotes::default(),
            });
        }
        let caption_style = widget
            .caption
            .as_deref()
            .and_then(|c| c.first().copied())
            .and_then(CheckStyle::from_mk_caption_char);
        let (on, off, kind) = if kind == ButtonKind::Radio {
            let style = caption_style.unwrap_or(CheckStyle::Circle);
            let (off, on) = annot_author::build_radio_button_appearances(w, h, style, chrome);
            (on, off, SynthesizedKind::RadioButton)
        } else {
            let style = caption_style.unwrap_or(CheckStyle::Check);
            let (off, on) = annot_author::build_check_box_appearances(w, h, style, chrome);
            (on, off, SynthesizedKind::CheckBox)
        };
        let state = if button_is_on(field, widget, kind) {
            on
        } else {
            off
        };
        Some(SynthesizedAppearance {
            ap_dict: state.ap_dict,
            content: state.content,
            kind,
            notes: DisplayNotes::default(),
        })
    }
}

/// Whether a check box or radio button is drawn in its on state: its `/AS`
/// names a state other than `Off`; a check box with no `/AS` falls back to
/// the field's `/V` (§12.7.4.2.3).
fn button_is_on(field: &Field, widget: &Widget, kind: SynthesizedKind) -> bool {
    if let Some(state) = &widget.appearance_state {
        return state.as_slice() != b"Off";
    }
    kind == SynthesizedKind::CheckBox
        && matches!(&field.value, FieldValue::Name(v) if v.as_slice() != b"Off")
}

/// The border and colours `/MK` and `/BS` give a widget.
fn chrome_of(widget: &Widget) -> WidgetChrome {
    let chrome = WidgetChrome::new(widget.background, widget.border_color);
    let chrome = match widget.border {
        Some(border) => chrome.with_border(border),
        None => chrome,
    };
    match &widget.border_dash {
        Some(dash) => chrome.with_border_dash(dash.clone()),
        None => chrome,
    }
}

/// The text a field shows for `text`: a `Password` field's value is
/// "echoed in some unreadable form, such as asterisks" (§12.7.4.3 Table 228,
/// bit 14).
#[doc(hidden)]
pub fn displayed_text<'a>(field: &Field, text: &'a str) -> Cow<'a, str> {
    if field.flags.has(FieldFlags::PASSWORD) {
        Cow::Owned("*".repeat(text.chars().filter(|c| !matches!(c, '\r' | '\n')).count()))
    } else {
        Cow::Borrowed(text)
    }
}

/// The comb cell count, only where Table 228 bit 25 permits a comb: `/MaxLen`
/// present and positive, Multiline/Password/FileSelect clear. An ill-formed
/// comb is drawn as plain text.
#[doc(hidden)]
pub fn comb_cells(field: &Field, multiline: bool) -> Option<usize> {
    let f = field.flags;
    (f.has(FieldFlags::COMB)
        && !multiline
        && !f.has(FieldFlags::MULTILINE)
        && !f.has(FieldFlags::PASSWORD)
        && !f.has(FieldFlags::FILE_SELECT))
    .then_some(field.max_len)
    .flatten()
    .and_then(|n| usize::try_from(n).ok())
    .filter(|&n| n > 0)
}
