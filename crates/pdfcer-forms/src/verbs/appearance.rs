//! The single §12.7.3.3 appearance engine every form fill, reset and property
//! change draws a widget through, so no two paths draw one value differently.

use pdfcer_annot::verbs::ap_opacity;
use pdfcer_fonts::vartext::FontResource;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_session::history::{ObjectWrite, Removal};
use pdfcer_session::session::SessionCore;

use super::{FormEditError, pending::PendingWidgetEdit, turn};
use crate::annot_author;
use crate::forms::{self, Field};
use crate::richtext::draw::RichStylePrecedence;

/// An [`ObjectWrite`] setting a Shape-B widget dict's `/AP` `/N` to
/// `ap_id`, preserving every other key (round-trip; JS carriers, `/MK`,
/// `/DA`, `/Parent` are untouched).
pub fn set_widget_ap(
    core: &SessionCore,
    widget_id: ObjId,
    ap_id: ObjId,
) -> Result<ObjectWrite, FormEditError> {
    let Some(Object::Dict(dict)) = core.value(widget_id) else {
        return Err(FormEditError::NotADictionary {
            id: widget_id,
            key: "AP",
        });
    };
    let before = core.state.get(&widget_id).cloned();
    let mut updated = dict.clone();
    // Preserve /R and /D if the /AP was a dict; overwrite /N only.
    let mut ap = core.deref_dict(updated.get(b"AP")).unwrap_or_default();
    ap.insert(Name::from(b"N"), Object::Reference(ap_id));
    updated.insert(Name::from(b"AP"), Object::Dict(ap));
    Ok(ObjectWrite {
        id: widget_id,
        before,
        after: Some(Object::Dict(updated)),
    })
}

/// Removals for each widget's current `/AP` `/N` stream when this session
/// created it: a regeneration supersedes it, and left in place it is an
/// unreferenced object still written on save. Used for `Password`
/// fields, whose superseded stream draws the plaintext. Base objects are
/// left alone (an incremental save keeps them regardless).
pub fn superseded_session_appearances(core: &SessionCore, field: &Field) -> Vec<Removal> {
    let mut out: Vec<Removal> = Vec::new();
    for w in &field.widgets {
        let Some(Object::Dict(d)) = core.value(w.id) else {
            continue;
        };
        let ap = match d.get(b"AP") {
            Some(Object::Reference(r)) => core.value(*r),
            Some(o) => Some(o),
            None => None,
        };
        let Some(Object::Dict(ap)) = ap else {
            continue;
        };
        if let Some(Object::Reference(n)) = ap.get(b"N")
            && core.base.get(*n).is_none()
            && core.state.contains_key(n)
            && !core.deleted.contains(n)
            && !out.iter().any(|r| r.id == *n)
        {
            out.push(Removal {
                id: *n,
                was_deleted: false,
                is_deleted: true,
            });
            // The group form a wrapper drawing the widget's opacity paints
            // goes with it when this session created it too.
            if let Some(Object::Stream(wrapper)) = core.value(*n)
                && let Some(group) = ap_opacity::opacity_group_of(core, &wrapper.dict)
                && core.base.get(group.look_id).is_none()
                && !core.deleted.contains(&group.look_id)
                && !out.iter().any(|r| r.id == group.look_id)
            {
                out.push(Removal {
                    id: group.look_id,
                    was_deleted: false,
                    is_deleted: true,
                });
            }
        }
    }
    out
}

/// Stage `look` as the new appearance stream `ap_id` of `widget_id`, drawn
/// at the widget's `/CA` as this command leaves it: a reader does not apply
/// `/CA` over an appearance stream (ISO 32000-1 Table 170), so a translucent
/// widget's regenerated look carries its opacity itself, or every fill would
/// stand a faded field back up opaque.
pub(crate) fn stage_at_widget_opacity(
    core: &mut SessionCore,
    widget_id: ObjId,
    ap_id: ObjId,
    look: Stream,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(), FormEditError> {
    let widget = match objects.iter().rev().find(|w| w.id == widget_id) {
        Some(write) => write.after.as_ref().and_then(Object::as_dict).cloned(),
        None => core.value(widget_id).and_then(Object::as_dict).cloned(),
    };
    let alpha = widget.and_then(|w| ap_opacity::translucent_alpha(core, &w));
    match alpha {
        Some(alpha) if !ap_opacity::fades_itself(core, &look.dict) => {
            ap_opacity::stage_stream_at_opacity(core, ap_id, look, alpha, objects)
                .map_err(|e| super::FieldRefusal::Annot(e).into())
        }
        _ => {
            objects.push(ObjectWrite {
                id: ap_id,
                before: None,
                after: Some(Object::Stream(look)),
            });
            Ok(())
        }
    }
}

/// Points `widget` at its regenerated `/AP` `/N`: a merged widget reports the
/// id for the field-dict patch, a staged write is patched in place, else a
/// fresh write is added.
fn attach_ap(
    core: &SessionCore,
    objects: &mut Vec<ObjectWrite>,
    widget: &forms::Widget,
    ap_id: ObjId,
    merged_ap: &mut Option<ObjId>,
) -> Result<(), FormEditError> {
    if widget.merged {
        *merged_ap = Some(ap_id);
    } else if let Some(existing) = objects
        .iter_mut()
        .find(|w| w.id == widget.id)
        .and_then(|w| w.after.as_mut())
        .and_then(|o| match o {
            Object::Dict(d) => Some(d),
            _ => None,
        })
    {
        // PATCH THE WRITE THIS COMMAND HAS ALREADY STAGED, never
        // add a second one (`Pass 187.0`).
        //
        // `set_widget_ap` builds a whole-dictionary write from
        // `core.value(widget_id)` — the PRE-command dictionary — and
        // `commit` applies a command's writes in order, last one
        // winning. So on a Shape-B widget (a separate widget
        // dictionary under a `/Kids` parent) the `/AP` write silently
        // DISCARDED the caller's own `/Rect` or `/MK` write, which is
        // the very thing the regeneration was triggered by.
        //
        // Measured on `forms/multi-widget-form.pdf`: resizing widget
        // 0 of a three-widget text field from 140x22 to 380x100 left
        // `/Rect` at 140x22 and rebuilt the appearance at `/BBox`
        // 380x100 — a widget whose artwork §12.5.5 then squashes, from
        // a call that returned `Ok` with `resized: true` and a
        // `rect_after` naming a box that was never written. The
        // outcome was a lie, and every assertion anyone had written
        // was on the outcome.
        //
        // Nothing caught it because the one-widget field — Shape A,
        // where the field dictionary IS the widget — takes the
        // `merged` branch above, which has always folded correctly.
        // Shape B is the multi-widget case, and multi-widget fields
        // are exactly the ones nobody resizes in a test.
        //
        // The same fold as `merged_ap`'s, one level out: `/AP` `/N`
        // goes into the dictionary that is already on its way, and
        // `/R`, `/D` and every other `/AP` entry survive.
        let mut ap = core.deref_dict(existing.get(b"AP")).unwrap_or_default();
        ap.insert(Name::from(b"N"), Object::Reference(ap_id));
        existing.insert(Name::from(b"AP"), Object::Dict(ap));
    } else {
        objects.push(set_widget_ap(core, widget.id, ap_id)?);
    }
    Ok(())
}

/// Regenerate every widget appearance of `field` to display `text`,
/// pushing the created `/AP` stream writes (and Shape-B widget `/AP`
/// patches) onto `objects`, and returning the merged-widget `/AP` stream
/// id (Shape A) to fold into the field-dictionary patch.
///
/// The single §12.7.3.3 appearance engine (R49) — shared by
/// `EditSession::fill_text_field`, `EditSession::set_choice_value`,
/// `FormsMut::regenerate_appearances`, and form-data import — so
/// every path that authors a widget appearance authors it identically.
#[allow(clippy::too_many_arguments)]
pub fn regen_field_appearance(
    core: &mut SessionCore,
    precedence: RichStylePrecedence,
    field: &Field,
    text: &str,
    default_da: &[u8],
    multiline: bool,
    fonts: &[FontResource],
    objects: &mut Vec<ObjectWrite>,
    applied_autosize: &mut Option<f64>,
    applied_autosize_bound: &mut Option<pdfcer_fonts::vartext::AutoFitBound>,
    da_colour_unmodelled: &mut bool,
    unencodable: &mut usize,
    pending: &PendingWidgetEdit,
    counts: &mut crate::field_display::DisplayCounts,
) -> Result<Option<ObjId>, FormEditError> {
    use crate::field_display as fd;
    let mut notes = fd::DisplayNotes::default();
    let view = core.view();
    let list_rows = fd::is_list_box(field).then(|| {
        let ti = fd::raw_top_index(&view, field);
        fd::list_rows(field, pending.list_selection.as_ref(), ti, &mut notes)
    });
    let da = field
        .default_appearance
        .clone()
        .unwrap_or_else(|| default_da.to_vec());
    let rich_rv = pending.rich_value.as_ref().map(Option::as_deref);
    let faces = if field.is_rich_text() {
        crate::richtext::draw::dr_faces(&*core, fonts)
    } else {
        Vec::new()
    };
    let rv_error = field
        .is_rich_text()
        .then(|| forms::rich_value_stream_error(&*core, field.id))
        .flatten();
    let env = crate::richtext::draw::RichEnv {
        fonts,
        faces: &faces,
        precedence,
        stored_rv_error: rv_error.as_deref(),
    };
    let rich = list_rows
        .is_none()
        .then(|| crate::richtext::draw::plan(field, rich_rv, &da, &env, &mut notes))
        .flatten();
    let (shown, red) = match (&list_rows, &rich) {
        (Some(_), _) | (_, Some(_)) => (String::new(), false),
        (None, None) => fd::shown_value(&view, field, text, &mut notes),
    };
    counts.add(&notes);
    let text = crate::widget_draw::displayed_text(field, &shown);
    let text = text.as_ref();
    let da = if red { fd::red_da(&da) } else { da };
    let quad = field.quadding;
    let comb = crate::widget_draw::comb_cells(field, multiline);
    let mut merged_ap: Option<ObjId> = None;
    for widget in &field.widgets {
        // THE STAGED RECT, NOT THE SNAPSHOT'S (`Pass 187.0`).
        //
        // `field.widgets` was read BEFORE the caller staged its `/Rect`
        // write, so `widget.rect` is the box the operator dragged AWAY
        // from. Building the appearance from it produced a `/BBox` at the
        // OLD size, which §12.5.5 then maps onto the NEW `/Rect` --
        // stretching the very artwork the rebuild existed to keep
        // undistorted.
        //
        // This was silent and it was the general case, not a corner:
        // measured on a text field dragged from 100x24 to 300x100, the
        // regenerated `/AP` came back `/BBox [0 0 100 24]`. `edit_widget`'s
        // own documentation asserted the opposite -- "this verb rebuilds
        // the appearance whenever the extent changes ... which keeps the
        // correct case correct" -- so the claim, the code and the pixels
        // disagreed three ways.
        //
        // Found while scoping `pdfcer-gui`'s check-box report, which named
        // the `/Btn` route (where nothing is rebuilt at all). The text
        // route rebuilds and was wrong in the same direction; nobody had
        // looked because an empty text field's stretched border reads as
        // a border.
        let (rw, rh) = turn::turned_size(core, widget).unwrap_or_else(|| {
            pending
                .rect_for(widget.id)
                .or(widget.rect)
                .map_or((0.0, 0.0), |r| (r.width(), r.height()))
        });

        // THE WIDGET'S ROTATION IS PART OF WHAT "REGENERATE THIS
        // APPEARANCE" MEANS (`Pass 177.0`), and threading it through HERE
        // rather than into a second builder is deliberate.
        //
        // This is the one place a field's appearance is rebuilt, reached
        // by form fill, `edit_widget`'s resize, a border change and now
        // `rotate_widget`. Before this Pass it ignored `/MK /R`
        // unconditionally, so filling a rotated field SILENTLY STOOD IT
        // BACK UP — the operator's rotation survived in `/MK` and vanished
        // from the pixels, which is the half nobody looks at.
        //
        // `pending` exists because `rotate_widget` stages its `/MK` write
        // and regenerates inside the SAME command: the `forms::Widget`
        // snapshot in `field.widgets` was read before that write, so it
        // still carries the OLD rotation. Passing the new value explicitly
        // is honest; reading it back out of half-applied session state
        // would be a second source of truth for one fact.
        let rot = pending
            .rotation_for(widget.id)
            .or(widget.rotation)
            .unwrap_or(0);
        let quarter = rot.rem_euclid(360);

        // The appearance is DRAWN IN THE ROTATED FRAME and turned upright
        // by `/Matrix`, rather than drawn upright and spun.
        //
        // §12.5.5 step (a) takes the `/BBox` corners through `/Matrix` and
        // bounds them; step (b) maps that box onto `/Rect`
        // **anisotropically**. So drawing into `[0 0 w h]` and rotating a
        // quarter turn would present an `h x w` box to be squashed into a
        // `w x h` rectangle — the text would render rotated AND stretched.
        // Swapping the authored box first makes step (b) a 1:1 identity:
        // an `h x w` BBox rotated a quarter turn bounds to `w x h`, which
        // is exactly `/Rect`.
        //
        // Undistorted, and `/Rect` never moves — which is what a rotated
        // field should do. Acrobat rotates the CONTENT inside the box; the
        // box is where the operator put it.
        let (w, h) = if quarter == 90 || quarter == 270 {
            (rh, rw)
        } else {
            (rw, rh)
        };
        // The staged colours if this command is writing any, else the
        // widget's own — the same precedence `rot` above follows, and for
        // the same reason: the `field.widgets` snapshot was read before
        // this command's `/MK` write.
        let chrome = pending
            .chrome_for(widget.id)
            .unwrap_or_else(|| widget_chrome(core, widget));
        let appearance = match (&list_rows, &rich) {
            (Some(rows), _) => {
                annot_author::build_list_box_appearance(w, h, rows, &da, quad, fonts, chrome)?
            }
            (None, Some(plan)) => {
                annot_author::build_field_rich_appearance(w, h, plan, multiline, chrome)?
            }
            (None, None) => annot_author::build_field_text_appearance(
                w, h, text, &da, quad, multiline, comb, fonts, chrome,
            )?,
        };
        if appearance.applied_autosize.is_some() {
            *applied_autosize = appearance.applied_autosize;
            *applied_autosize_bound = appearance.applied_autosize_bound;
        }
        *da_colour_unmodelled |= appearance.da_colour_unmodelled;
        *unencodable = unencodable.saturating_add(appearance.unencodable_chars);

        let ap_id = ObjId::new(
            core.alloc_number()
                .ok_or(FormEditError::ObjectNumbersExhausted)?,
            0,
        );
        let mut ap_dict = appearance.ap_dict;
        bind_dr_fonts(core, &mut ap_dict);
        // `/Matrix` (§8.10.1 Table 95). Written only for a real rotation,
        // so an unrotated widget's appearance dict is byte-identical to
        // what every earlier build produced (R34) -- the identity matrix
        // is the default and emitting it would rewrite every appearance in
        // every form pdfcer touches, for nothing.
        //
        // §8.3.4's counterclockwise rotation matrix, taken at face value:
        // `/MK /R` is counterclockwise too, so there is NO SIGN FLIP here.
        // The instinct to negate comes from the page's `/Rotate`, which is
        // the clockwise outlier.
        if let Some(m) = turn::redraw_matrix(core, widget, quarter) {
            ap_dict.insert(
                Name::from(b"Matrix"),
                Object::Array(m.iter().map(|v| Object::Real(*v)).collect()),
            );
        }
        ap_dict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(appearance.content.len()).unwrap_or(i64::MAX)),
        );
        let span = core.stage_bytes(&appearance.content);
        let look = Stream {
            dict: ap_dict,
            data_span: span,
        };
        stage_at_widget_opacity(core, widget.id, ap_id, look, objects)?;
        attach_ap(core, objects, widget, ap_id, &mut merged_ap)?;
    }
    Ok(merged_ap)
}

/// One widget's `/MK` `/BG` and `/BC` as the file states them
/// (§12.5.6.19 Table 189).
///
/// A thin adapter over the two `forms::Widget` fields, and it exists as a
/// named function rather than a struct literal at each call site so the
/// ownership test and the redraw cannot drift into reading different
/// keys — the failure `build_button_states`'s own doc comment describes
/// for the artwork, applied to the colours that artwork is drawn in.
pub fn widget_chrome(core: &SessionCore, widget: &forms::Widget) -> annot_author::WidgetChrome {
    let chrome = annot_author::WidgetChrome::new(widget.background, widget.border_color);
    let chrome = match widget.border {
        Some(border) => chrome.with_border(border),
        None => chrome,
    };
    match border_dash_of(core, widget.id) {
        Some(dash) => chrome.with_border_dash(dash),
        None => chrome,
    }
}

/// The `/BS` `/D` dash pattern widget `id` is drawn with, if it states a
/// dashed border (§12.5.4 Table 166; see `annot_author::read_border_dash`
/// for the `/D`-without-`/S` case).
pub fn border_dash_of(core: &SessionCore, id: ObjId) -> Option<annot_author::BorderDash> {
    match core.resolve(&Object::Reference(id)) {
        Object::Dict(d) => annot_author::read_border_dash(core, d),
        _ => None,
    }
}

/// `dr_fonts::dr_fonts_of` over this session.
pub fn resolve_dr_fonts(core: &SessionCore) -> Vec<FontResource> {
    crate::dr_fonts::dr_fonts_of(core, &core.view())
}

/// `dr_fonts::bind_dr_fonts_of` over this session.
pub fn bind_dr_fonts(core: &SessionCore, ap_dict: &mut Dict) {
    crate::dr_fonts::bind_dr_fonts_of(core, &core.view(), ap_dict);
}

/// Derive the `/TI` top index that puts a list box's first selected
/// option on screen (§12.7.4.4 Table 231).
///
/// Returns `None` for "leave the key absent", which Table 231 defines as
/// index 0 — the top of the list. That is the answer whenever the
/// selection already fits in the first visible window, whenever nothing
/// matched an option, and whenever the widget geometry cannot be read.
///
/// # The derivation, in full
///
/// 1. `visible` = how many option rows the widget's first `/Rect` can
///    show at the resolved `/DA` size
///    ([`vartext::visible_line_count`](pdfcer_fonts::vartext::visible_line_count)),
///    which uses the same padding and leading the appearance generator
///    lays lines out with.
/// 2. If the lowest selected index is `< visible`, it is already in the
///    first window ⇒ `None`.
/// 3. Otherwise the window scrolls to put it at the top —
///    `min(first, count - visible)`. The clamp is what keeps a selection
///    near the END of the list visible: scrolling to `first` there would
///    place the window past the last option, and the clamp lands it on
///    the last full page, which still contains `first`.
///
/// # Why the `/DA` size is resolved here and not taken from the caller
///
/// The caller has an `applied_autosize` from the appearance generator,
/// and it is the WRONG number to use: it is whatever size the generator
/// chose for the text it was given — the selected values, one per line —
/// while `/TI` counts rows of the OPTION LIST as a viewer would lay them
/// out. The two coincide today because both go through
/// [`auto_size`](pdfcer_fonts::vartext::auto_size) on the same box, and reusing
/// the caller's value would make that coincidence load-bearing.
pub fn derive_top_index(field: &Field, indices: &[i64], default_da: &[u8]) -> Option<i64> {
    let first = *indices.first()?;
    let count = i64::try_from(field.options.len()).ok()?;
    // `/TI` is a FIELD key and `/Rect` a widget one, so a field with
    // several views has to pick one. The first widget, for the same
    // reason `field_defaults` reads the on state from it.
    let rect = field.widgets.first().and_then(|w| w.rect)?;
    let height = rect.ury - rect.lly;
    if height <= 0.0 {
        return None;
    }
    let da = field.default_appearance.as_deref().unwrap_or(default_da);
    // A `/DA` that will not parse is not a reason to refuse the fill —
    // the appearance generator will raise that separately if it matters.
    // Here it simply means the fold cannot be located, so the list is
    // left unscrolled.
    let parsed = pdfcer_fonts::vartext::parse_default_appearance(da).ok()?;
    let size = if parsed.font_size > 0.0 {
        parsed.font_size
    } else {
        pdfcer_fonts::vartext::auto_size(height)
    };
    let visible = i64::try_from(pdfcer_fonts::vartext::visible_line_count(height, size)).ok()?;
    if first < visible {
        return None;
    }
    // `count - visible` is positive here: `first < count` (it indexes
    // `/Opt`) and `first >= visible`, so `count > visible`.
    Some(first.min(count.saturating_sub(visible)))
}

/// What drawing field `id`'s rich value reported, read from the
/// session as it now stands.
pub fn rich_notes(
    core: &SessionCore,
    precedence: RichStylePrecedence,
    id: ObjId,
) -> crate::field_display::DisplayNotes {
    let mut notes = crate::field_display::DisplayNotes::default();
    let Some(form) = forms::parse_acroform(core) else {
        return notes;
    };
    let Some(field) = form.fields.iter().find(|f| f.id == id) else {
        return notes;
    };
    let da = field
        .default_appearance
        .as_deref()
        .or(form.default_appearance.as_deref())
        .unwrap_or(b"/Helv 0 Tf 0 g");
    let fonts = resolve_dr_fonts(core);
    let faces = crate::richtext::draw::dr_faces(core, &fonts);
    let rv_error = forms::rich_value_stream_error(core, field.id);
    let env = crate::richtext::draw::RichEnv {
        fonts: &fonts,
        faces: &faces,
        precedence,
        stored_rv_error: rv_error.as_deref(),
    };
    let _ = crate::richtext::draw::plan(field, None, da, &env, &mut notes);
    notes
}
