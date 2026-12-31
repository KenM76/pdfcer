//! What a button widget's artwork is drawn from, and the one function that
//! draws it (ISO 32000-1 §12.7.4.2, Table 189 `/MK`).

use pdfcer_annot::verbs::ap_opacity;
use pdfcer_fonts::fontdata::Std14;
use pdfcer_fonts::vartext::{FontResource, TextColor, VarTextError};
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::Rect;
use pdfcer_model::view::StreamSource;
use pdfcer_session::session::SessionCore;

use crate::annot_author::{self, ButtonIcon, CaptionPosition, IconFit};
use crate::dr_fonts;
use crate::forms;

/// The conventional `/AcroForm` `/DR` `/Font` key for a standard-14 face.
///
/// These four-letter keys are Acrobat's own and are what every reader
/// expects to find (`Helv`, `TiRo`, `Cour`, `Symb`, `ZaDb`); using them lets
/// a field pdfcer authors be edited in Acrobat afterwards, and lets a
/// document that already carries `Helv` reuse its resource.
#[must_use]
pub const fn std14_resource_key(font: Std14) -> &'static [u8] {
    match font {
        Std14::Helvetica => b"Helv",
        Std14::HelveticaBold => b"HeBo",
        Std14::HelveticaOblique => b"HeOb",
        Std14::HelveticaBoldOblique => b"HeBO",
        Std14::TimesRoman => b"TiRo",
        Std14::TimesBold => b"TiBo",
        Std14::TimesItalic => b"TiIt",
        Std14::TimesBoldItalic => b"TiBI",
        Std14::Courier => b"Cour",
        Std14::CourierBold => b"CoBo",
        Std14::CourierOblique => b"CoOb",
        Std14::CourierBoldOblique => b"CoBO",
        Std14::Symbol => b"Symb",
        Std14::ZapfDingbats => b"ZaDb",
    }
}

/// A `/DA` this command stages for a button, resolved to the facts the redraw
/// draws with: the `/DR` key, the metrics face, size and colour.
#[derive(Debug, Clone, PartialEq)]
pub struct StagedFont {
    /// The `/DR` `/Font` key the `/DA` names.
    pub key: Vec<u8>,
    /// The face the key is measured with; a face pdfcer cannot measure is
    /// laid out with Helvetica metrics under the caller's key.
    pub metrics: Std14,
    /// The `/DA` font size.
    pub size: f64,
    /// The `/DA` colour.
    pub color: TextColor,
}

impl StagedFont {
    /// The `/DR` font entry this staged `/DA` adds when the document lacks it.
    #[must_use]
    pub fn font_resource(&self) -> FontResource {
        FontResource {
            name: self.key.clone(),
            font: self.metrics,
            widths: None,
            ascent: None,
            descent: None,
            codes: None,
            cid: None,
        }
    }
}

/// What a property-change redraw did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Redraw {
    /// New appearance streams were written.
    Rebuilt,
    /// New appearance streams were written in place of artwork another
    /// producer drew (`WidgetEdit::foreign_appearance`).
    Replaced,
    /// A button's redraw matched its existing artwork byte for byte, so
    /// nothing was written.
    Unchanged,
    /// Not pdfcer's to redraw: a signature, or artwork pdfcer did not author.
    NotRebuilt,
}

/// What pass 2 of `regen_button_appearance` does with one widget.
pub enum ButtonSlot {
    /// pdfcer's own artwork: rewrite these streams in place.
    Own(ButtonApPlan),
    /// Foreign artwork the operator opted to replace: new `Off` and this
    /// on-state, or for a push button (`None`) one new stream.
    Foreign(Option<Vec<u8>>),
}

/// Whether the stream object `id` currently holds exactly `expected`: its
/// look, when it is the wrapper that draws a widget's opacity
/// ([`ap_opacity::look_stream`]), since that look is still pdfcer's artwork.
///
/// A button's states are reached through a sub-dictionary, so this takes the
/// object id directly where the annotation-level test takes a single `/AP`.
#[must_use]
pub fn stream_bytes_match(core: &SessionCore, id: ObjId, expected: &[u8]) -> bool {
    let Some(Object::Stream(stream)) = core.value(id) else {
        return false;
    };
    let stream = ap_opacity::look_stream(core, stream);
    StreamSource::Split {
        base: core.base.bytes(),
        staged: &core.staging,
    }
    .slice(stream.data_span)
    .is_some_and(|bytes| bytes == expected)
}

/// Everything one button widget's artwork is drawn FROM
/// ([`build_button_states`]).
///
/// # Why these five travel together
///
/// Each is read **as stored** by the ownership test and **as staged** by the
/// redraw, and getting that split wrong on any one of them is the same bug
/// with a different name:
///
/// * pass the staged value to the ownership test and it declares pdfcer's own
///   artwork foreign, so the edit is the one that can never take;
/// * pass the stored value to the redraw and it rewrites the stream
///   byte-identical and reports success, so the edit silently does nothing.
///
/// `Pass 308.0` met the first shape on `chrome`; `Pass 308.5` met the second
/// on `quarter`, after a rotation had been reporting success and moving
/// nothing since `/MK` `/R` shipped. **Both were a property the redraw could
/// read and did not** — so the properties are one value now, and adding a
/// sixth means adding it to one struct rather than remembering two call sites.
#[derive(Debug, Clone)]
pub struct ButtonLook<'a> {
    /// The widget's `/Rect` width.
    pub w: f64,
    /// The widget's `/Rect` height.
    pub h: f64,
    /// `/MK` `/CA` — the caption, and for a check box the glyph choice the
    /// style is recovered from.
    pub caption: &'a str,
    /// `/MK` `/BG` and `/BC`.
    pub chrome: annot_author::WidgetChrome,
    /// `/MK` `/R` as a quarter turn, already reduced by
    /// [`quarter_of`].
    pub quarter: i64,
    /// The push-button caption's `/DA`; `None` draws with pdfcer's default.
    pub da: Option<Vec<u8>>,
    /// The `/DR` fonts a push-button `/DA` may name.
    pub fonts: &'a [FontResource],
    /// A push button's icon (`/MK /I`, `/TP`, `/IF`) and its form's id.
    pub icon: Option<(annot_author::ButtonIcon, ObjId)>,
}

/// One button widget's appearance-rebuild plan (`Pass 187.0`).
///
/// Separate from the rebuild itself so that a field's widgets can ALL be
/// checked for ownership before ANY of them is rewritten — see
/// `regen_button_appearance`'s all-or-nothing note.
#[derive(Debug, Clone)]
pub struct ButtonApPlan {
    /// The appearance stream objects to overwrite, in
    /// `build_button_states` order: `[off, on]` for a check box or radio
    /// button, `[plate]` for a push button.
    ///
    /// Existing ids, reused. Allocating fresh ones would mean rewriting the
    /// widget dictionary to point at them, and `edit_widget` has already
    /// staged a whole-dictionary write for that widget.
    pub slots: Vec<ObjId>,
    /// The caption the CURRENT artwork was drawn with (`/MK` `/CA`), used as
    /// the redraw's caption unless the command staged a new one.
    pub caption: String,
}

/// A `/MK` `/R` value as the quarter turn the appearance is authored at.
///
/// `None` and every non-multiple of 90 resolve to `0`: the verb refuses a
/// free angle, so reaching here with one means a FILE stated it, and
/// honouring it with an arbitrary matrix would distort the control rather
/// than report the file's non-conformance. `rem_euclid` so a negative
/// angle a producer wrote lands in `0..360` rather than failing the match.
///
/// Named rather than inlined at its three call sites because two of them
/// are the ownership test and the redraw, and those must not drift — the
/// same argument `widget_chrome` makes for the colour pair.
pub const fn quarter_of(rotation: Option<i64>) -> i64 {
    match rotation {
        Some(r) => r.rem_euclid(360),
        None => 0,
    }
}

/// Draw the appearance states pdfcer authors for one button widget, in the
/// order `button_ap_plan` records their object ids: `[off, on]` for a
/// check box or radio button, `[plate]` for a push button.
///
/// One function for both the ownership test and the redraw, deliberately.
/// Two would be two definitions of "what pdfcer draws for this field", and
/// the day they drifted the ownership test would start declaring pdfcer's
/// own artwork foreign — which fails closed, silently, as a resize that
/// stopped redrawing.
pub fn build_button_states(
    kind: forms::ButtonKind,
    // AS STORED for the ownership test, AS STAGED for the redraw — see
    // [`ButtonLook`], which exists to make that split one decision rather
    // than five.
    look: &ButtonLook<'_>,
) -> Result<Vec<annot_author::CheckBoxStateAppearance>, VarTextError> {
    let &ButtonLook {
        w,
        h,
        caption,
        ref chrome,
        quarter,
        ref da,
        fonts,
        icon,
    } = look;
    // DRAWN IN THE ROTATED FRAME AND TURNED UPRIGHT BY `/Matrix`,
    // which is the same construction `regen_field_appearance` uses for a
    // text field and is correct for the same §12.5.5 reason.
    //
    // Step (a) takes the `/BBox` corners through `/Matrix` and bounds
    // them; step (b) maps that box onto `/Rect` **anisotropically**. So
    // drawing into `[0 0 w h]` and turning a quarter would present an
    // `h x w` box to be squashed into a `w x h` rectangle — the tick would
    // render rotated AND stretched. Swapping the authored box first makes
    // step (b) an identity: an `h x w` BBox turned a quarter bounds to
    // `w x h`, which is exactly `/Rect`.
    //
    // `annot_author`'s module invariant — every appearance authored with
    // an identity `Matrix` and a `BBox` equal to `/Rect` — is kept: the
    // builders still receive a plain box and know nothing about rotation.
    // The turn is applied HERE, in the one function that defines what
    // pdfcer draws for a button, so the ownership test and the redraw
    // cannot disagree about it.
    let (w, h) = if quarter == 90 || quarter == 270 {
        (h, w)
    } else {
        (w, h)
    };
    let mut states = match kind {
        forms::ButtonKind::Check => {
            // The style is recovered from `/MK` `/CA`, which this
            // function already receives — so RESIZING a star check box
            // redraws a star, not a tick. Without this the operator's
            // choice would survive in the file (Table 189 is advisory, so
            // nothing clears it) and vanish from the pixels on the first
            // geometry edit: the worst of both.
            //
            // An unrecognised character falls back to `Check` rather than
            // refusing. `/MK` `/CA` is unconstrained by Table 189, so a
            // producer may legitimately store anything there, and refusing
            // to redraw a box because pdfcer cannot name its glyph would
            // make a foreign field unresizable.
            let style = caption
                .as_bytes()
                .first()
                .copied()
                .and_then(annot_author::CheckStyle::from_mk_caption_char)
                .unwrap_or_default();
            let (off, on) = annot_author::build_check_box_appearances(w, h, style, chrome.clone());
            vec![off, on]
        }
        forms::ButtonKind::Radio => {
            // As the check box: the mark comes back from `/MK` `/CA`, and
            // an absent or unknown one is the dot.
            let style = caption
                .as_bytes()
                .first()
                .copied()
                .and_then(annot_author::CheckStyle::from_mk_caption_char)
                .unwrap_or(annot_author::CheckStyle::Circle);
            let (off, on) =
                annot_author::build_radio_button_appearances(w, h, style, chrome.clone());
            vec![off, on]
        }
        forms::ButtonKind::Push => {
            // The same `/DA` and font resource `add_push_button` used, so
            // the ownership comparison can succeed at all. A field whose
            // `/DA` differs simply fails the byte match and is treated as
            // foreign, which is the honest answer rather than a guess.
            let da = da.clone().unwrap_or_else(|| {
                pdfcer_fonts::vartext::default_appearance_string(
                    b"Helv",
                    0.0,
                    pdfcer_fonts::vartext::TextColor::Gray(0.0),
                )
            });
            let built = match icon {
                Some((icon, form)) => annot_author::push_button_with_icon(
                    (w, h),
                    caption,
                    &da,
                    fonts,
                    chrome,
                    &icon,
                    form,
                )?,
                None => annot_author::build_push_button_appearance(
                    w,
                    h,
                    caption,
                    &da,
                    fonts,
                    chrome.clone(),
                )?,
            };
            vec![annot_author::CheckBoxStateAppearance {
                ap_dict: built.ap_dict,
                content: built.content,
            }]
        }
    };

    // `/Matrix` (§8.10.1 Table 95), written only for a real turn.
    //
    // Emitting the identity for `quarter == 0` would rewrite the
    // appearance dictionary of every button pdfcer has ever authored for
    // nothing (R34) — `quarter_turn_matrix` returns `None` there, which is
    // the same guard the text path relies on.
    //
    // §8.3.4's counterclockwise rotation matrix at face value: `/MK /R` is
    // counterclockwise too, so there is NO sign flip. The instinct to
    // negate comes from the page's `/Rotate`, which is the clockwise
    // outlier.
    if let Some(m) = dr_fonts::quarter_turn_matrix(quarter) {
        for state in &mut states {
            state.ap_dict.insert(
                Name::from(b"Matrix"),
                Object::Array(m.iter().map(|v| Object::Real(*v)).collect()),
            );
        }
    }
    Ok(states)
}

/// The icon a widget's stored `/MK` lays out, if it draws one.
pub fn stored_button_icon(core: &SessionCore, widget: ObjId) -> Option<(ButtonIcon, ObjId)> {
    let Some(Object::Dict(dict)) = core.value(widget) else {
        return None;
    };
    let mk = core.deref_dict(dict.get(b"MK"))?;
    icon_from_mk(core, &mk, None)
}

/// The icon `mk` lays out: `/I` when `/TP` shows one. `staged` supplies
/// the bounds of an icon form this command has not committed yet.
pub fn icon_from_mk(
    core: &SessionCore,
    mk: &Dict,
    staged: Option<(ObjId, Rect)>,
) -> Option<(ButtonIcon, ObjId)> {
    let id = mk.get(b"I")?.as_reference()?;
    let position = tp_of(core, mk);
    if !position.shows_icon() {
        return None;
    }
    let bounds = match staged {
        Some((sid, bounds)) if sid == id => bounds,
        _ => form_bounds(core, id)?,
    };
    let fit = core
        .deref_dict(mk.get(b"IF"))
        .map(|d| IconFit::from_dict(&resolve_icon_fit(core, &d)))
        .unwrap_or_default();
    Some((
        ButtonIcon {
            bounds,
            position,
            fit,
        },
        id,
    ))
}

/// `if_dict` with every value, and every `/A` element, resolved: Table
/// 247 permits indirect values, and [`IconFit::from_dict`] reads direct
/// ones only.
fn resolve_icon_fit(core: &SessionCore, if_dict: &Dict) -> Dict {
    let mut out = Dict::new();
    for (k, v) in if_dict.iter() {
        let mut v = core.deref(Some(v)).cloned().unwrap_or(Object::Null);
        if let Object::Array(a) = &mut v {
            for e in a.iter_mut() {
                *e = core.deref(Some(e)).cloned().unwrap_or(Object::Null);
            }
        }
        out.insert(k.clone(), v);
    }
    out
}

/// `/TP`, defaulting to caption-only when absent or out of range.
pub fn tp_of(core: &SessionCore, mk: &Dict) -> CaptionPosition {
    core.deref(mk.get(b"TP"))
        .and_then(|o| o.as_int())
        .and_then(CaptionPosition::from_tp)
        .unwrap_or_default()
}

/// A form XObject's `/BBox` through its `/Matrix` (§8.10.1), bounded.
fn form_bounds(core: &SessionCore, id: ObjId) -> Option<Rect> {
    let Some(Object::Stream(form)) = core.value(id) else {
        return None;
    };
    let nums = |key: &[u8]| -> Option<Vec<f64>> {
        match core.deref(form.dict.get(key))? {
            Object::Array(a) => a.iter().map(Object::as_number).collect(),
            _ => None,
        }
    };
    let [x0, y0, x1, y1]: [f64; 4] = nums(b"BBox")?.try_into().ok()?;
    let [a, b, c, d, e, f]: [f64; 6] = nums(b"Matrix")
        .and_then(|m| m.try_into().ok())
        .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)]
        .map(|(x, y)| (a * x + c * y + e, b * x + d * y + f));
    let fold = |f: fn(f64, f64) -> f64, init: f64, pick: fn(&(f64, f64)) -> f64| {
        corners.iter().map(pick).fold(init, f)
    };
    let r = Rect {
        llx: fold(f64::min, f64::INFINITY, |c| c.0),
        lly: fold(f64::min, f64::INFINITY, |c| c.1),
        urx: fold(f64::max, f64::NEG_INFINITY, |c| c.0),
        ury: fold(f64::max, f64::NEG_INFINITY, |c| c.1),
    };
    (r.width() > 0.0 && r.height() > 0.0).then_some(r)
}
