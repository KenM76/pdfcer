//! Editing one widget's appearance properties in place (ISO 32000-1 §12.5.2,
//! §12.5.4 Table 166, §12.5.6.19 Table 189).

use pdfcer_annot::style::BorderSpec;
use pdfcer_annot::verbs::ap_opacity::OpacityAppearance;
use pdfcer_fonts::textstring::{decode_text_string, encode_text_string};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::Rect;
use pdfcer_session::apply;
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::author_spec::{border_dict, dash_array};
use super::button_look::Redraw;
use super::outcome::LayoutDisclosure;
use super::pending::PendingWidgetEdit;
use super::property_redraw::{only_widget, regen_after_property_change};
use super::tree::deletion_preflight;
use super::widget_edit_types::{AppearanceOutcome, MkColorEdit, WidgetEdit, WidgetEditOutcome};
use super::widget_icon::apply_button_icon_edit;
use super::widget_opacity::{self, Untouched};
use super::widget_place::refuse_if_turned;
use super::{FieldRefusal, FormEditError, FormHost, WidgetRefusal};
use crate::annot_author::restyle::StyleEdit;
use crate::annot_author::{self};
use crate::forms;

/// The widget's `/Rect` before and after, and whether the extent changed.
struct Geometry {
    before: Option<Rect>,
    after: Option<Rect>,
    resized: bool,
}

/// What a resize did to the properties that travel with it.
#[derive(Default)]
struct ResizeEffects {
    stroke_width: Option<(f64, f64)>,
    rect_differences_scaled: Option<bool>,
}

/// What the redraw step left the appearance as.
struct Redrawn {
    regenerated: bool,
    stale: Option<String>,
    foreign_replaced: bool,
    /// The redraw found the artwork is not pdfcer's to rebuild.
    foreign_kept: bool,
}

/// Change one widget's widget-scope properties; see `FormsMut::edit_widget`
/// for the contract.
///
/// # Errors
///
/// As that verb.
pub fn edit_widget<H: FormHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    index: usize,
    edit: &WidgetEdit,
) -> Result<WidgetEditOutcome, FormEditError> {
    let field = deletion_preflight(host.core(), fqn)?;
    let Some(widget) = field.widgets.get(index).cloned() else {
        return Err(FormEditError::WidgetIndexOutOfRange {
            name: fqn.to_owned(),
            index,
            widgets: field.widgets.len(),
        });
    };
    let geometry = plan_geometry(fqn, index, &widget, edit)?;
    if geometry.resized {
        refuse_if_turned(host.core(), fqn, index, &widget, "a resize")?;
    }
    check_opacity(edit)?;

    let patched = patch_widget(host.core_mut(), &field, &widget, edit, &geometry)?;
    let mut objects = patched.objects;

    // What this command has staged for this widget, so the one shared
    // regenerator draws at the NEW geometry rather than at the snapshot's.
    let pending = PendingWidgetEdit {
        id: Some(widget.id),
        rotation: None,
        rect: geometry.after,
        caption: edit.caption.clone(),
        chrome: Some(patched.chrome),
        replace_foreign: edit.replaces_foreign(),
        icon: patched.staged_icon,
        list_selection: None,
        rich_value: None,
    };
    let mut layout = LayoutDisclosure::default();
    let redrawn = redraw(
        host,
        &field,
        widget.id,
        edit,
        &geometry,
        &mut objects,
        &pending,
        &mut layout,
    )?;

    let (opacity, removals) = draw_opacity(
        host.core_mut(),
        &field,
        widget.id,
        edit,
        &redrawn,
        &mut objects,
    )?;

    let siblings_untouched = field.widgets.len().saturating_sub(1);
    apply::commit(
        host,
        Command {
            kind: CommandKind::EditWidget,
            objects,
            removals,
            trailer: None,
        },
    );

    Ok(outcome_of(
        (fqn, index),
        &geometry,
        &patched.effects,
        redrawn,
        siblings_untouched,
        layout,
        (opacity, matches!(edit.opacity, Some(Some(v)) if v < 1.0)),
    ))
}

/// An opacity outside `0..=1`, or not finite, is refused before anything is staged.
fn check_opacity(edit: &WidgetEdit) -> Result<(), FormEditError> {
    match edit.opacity {
        Some(Some(v)) if !(v.is_finite() && (0.0..=1.0).contains(&v)) => {
            Err(FieldRefusal::WidgetOpacityOutOfRange { value: v }.into())
        }
        _ => Ok(()),
    }
}

/// Draw the widget's `/CA` into its appearance streams (ISO 32000-1 Table
/// 170): every stream this command wrote, and when the edit set the opacity,
/// every other one too unless it is artwork pdfcer keeps as another producer
/// drew it. `None` when the edit did not set the opacity.
fn draw_opacity(
    core: &mut SessionCore,
    field: &forms::Field,
    widget_id: ObjId,
    edit: &WidgetEdit,
    redrawn: &Redrawn,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(Option<OpacityAppearance>, Vec<Removal>), FormEditError> {
    let foreign = redrawn.foreign_kept
        || match field.field_type {
            Some(forms::FieldType::Signature) => field.value.is_present(),
            Some(forms::FieldType::Button) => field.button_kind.is_none(),
            Some(forms::FieldType::Text | forms::FieldType::Choice) => false,
            None => true,
        };
    let untouched = if edit.opacity.is_some() && !foreign {
        Untouched::Redraw
    } else {
        Untouched::Foreign
    };
    let mut removals = Vec::new();
    let drawn =
        widget_opacity::draw_widget_opacity(core, widget_id, untouched, objects, &mut removals)?;
    Ok((edit.opacity.map(|_| drawn), removals))
}

/// What `patch_widget` computed for the redraw and the outcome.
struct Patched {
    objects: Vec<ObjectWrite>,
    chrome: annot_author::WidgetChrome,
    staged_icon: Option<Option<(annot_author::ButtonIcon, ObjId)>>,
    effects: ResizeEffects,
}

/// The widget dictionary as this edit leaves it, plus any staged icon objects.
fn patch_widget(
    core: &mut SessionCore,
    field: &forms::Field,
    widget: &forms::Widget,
    edit: &WidgetEdit,
    geometry: &Geometry,
) -> Result<Patched, FormEditError> {
    let Some(Object::Dict(widget_dict)) = core.value(widget.id) else {
        return Err(FormEditError::NotADictionary {
            id: widget.id,
            key: "Rect",
        });
    };
    let mut updated = widget_dict.clone();
    write_widget_opacity(&mut updated, edit.opacity);
    if let Some(r) = geometry.after {
        updated.insert(Name::from(b"Rect"), rect_array(r));
    }
    patch_border(core, &mut updated, edit);
    let effects = apply_resize(core, &mut updated, edit, geometry);
    patch_visibility(core, &mut updated, edit);
    let chrome = chrome_after(core, widget, edit, effects.stroke_width);
    let mut icon_objects = Vec::new();
    let staged_icon = patch_mk(core, field, widget, &mut updated, edit, &mut icon_objects)?;
    let mut objects = vec![ObjectWrite {
        id: widget.id,
        before: core.state.get(&widget.id).cloned(),
        after: Some(Object::Dict(updated)),
    }];
    objects.append(&mut icon_objects);
    Ok(Patched {
        objects,
        chrome,
        staged_icon,
        effects,
    })
}

fn outcome_of(
    (fqn, index): (&str, usize),
    geometry: &Geometry,
    effects: &ResizeEffects,
    redrawn: Redrawn,
    siblings_untouched: usize,
    layout: LayoutDisclosure,
    (opacity, translucent): (Option<OpacityAppearance>, bool),
) -> WidgetEditOutcome {
    WidgetEditOutcome {
        name: fqn.to_owned(),
        index,
        rect_before: geometry.before,
        rect_after: geometry.after,
        resized: geometry.resized,
        // The three states, from the two facts that produce them. Built
        // here, once, so a caller never has to know that `false` plus
        // `None` is two different answers.
        appearance: match (redrawn.regenerated, &redrawn.stale) {
            (true, _) => AppearanceOutcome::Regenerated,
            (false, Some(why)) => AppearanceOutcome::RecordedNotPainted(why.clone()),
            (false, None) => AppearanceOutcome::NotNeeded,
        },
        appearance_regenerated: redrawn.regenerated,
        stroke_width: effects.stroke_width,
        rect_differences_scaled: effects.rect_differences_scaled,
        siblings_untouched,
        layout,
        appearance_stale: redrawn.stale,
        foreign_appearance_replaced: redrawn.foreign_replaced,
        opacity_appearance: opacity,
        opacity_disclosure: opacity
            .filter(|_| translucent)
            .and_then(widget_opacity::opacity_disclosure),
    }
}

fn rect_array(r: Rect) -> Object {
    Object::Array(vec![
        Object::Real(r.llx),
        Object::Real(r.lly),
        Object::Real(r.urx),
        Object::Real(r.ury),
    ])
}

/// The geometry preflight, before anything is written.
fn plan_geometry(
    fqn: &str,
    index: usize,
    widget: &forms::Widget,
    edit: &WidgetEdit,
) -> Result<Geometry, FormEditError> {
    let Some(target) = edit.rect else {
        return Ok(Geometry {
            before: None,
            after: None,
            resized: false,
        });
    };
    let Some(current) = widget.rect else {
        return Err(FormEditError::Widget(WidgetRefusal::RectMissing {
            name: fqn.to_owned(),
            index,
        }));
    };
    let target = Rect::from_corners(target.llx, target.lly, target.urx, target.ury);
    let (w, h) = (target.width(), target.height());
    if w <= 0.0 || h <= 0.0 {
        // The SAME refusal creation uses. A field resized to nothing is
        // exactly the field creation declines to author: it exists, accepts
        // a value, and can never be seen or clicked.
        return Err(FieldRefusal::FieldRectDegenerate { w, h }.into());
    }
    // THE EXTENT, not the corners. A pure translation keeps the baked
    // artwork exact; a changed extent would have §12.5.5 stretch it.
    // Compared with a tolerance because these are floats that have been
    // through a text serialisation: an operator dragging a box sideways
    // must not be told it was resized because the width came back 1e-13
    // different.
    let same_extent = (w - current.width()).abs() < 1e-6 && (h - current.height()).abs() < 1e-6;
    Ok(Geometry {
        before: Some(current),
        after: Some(target),
        resized: !same_extent,
    })
}

/// Write or remove `/CA` on a widget dictionary.
fn write_widget_opacity(updated: &mut Dict, opacity: Option<Option<f64>>) {
    match opacity {
        Some(None) => {
            updated.remove(b"CA");
        }
        Some(Some(v)) => updated.insert(Name::from(b"CA"), Object::Real(v)),
        None => {}
    }
}

/// PATCHED, not replaced: `/BS` may carry a `/D` dash pattern that
/// `BorderSpec` does not model, and rewriting the dictionary would silently
/// reset a custom dash to Table 166's `[3]`.
fn patch_border(core: &SessionCore, updated: &mut Dict, edit: &WidgetEdit) {
    if let Some(border) = edit.border {
        let mut bs = core.deref_dict(updated.get(b"BS")).unwrap_or_default();
        let fresh = border_dict(border, None);
        for key in [b"S", b"W"] {
            if let Some(v) = fresh.get(key) {
                bs.insert(Name::from(key), v.clone());
            }
        }
        updated.insert(Name::from(b"BS"), Object::Dict(bs));
    }
    if let Some(dash_edit) = &edit.border_dash {
        let mut bs = core.deref_dict(updated.get(b"BS")).unwrap_or_default();
        match dash_edit {
            StyleEdit::Set(dash) => {
                bs.insert(Name::from(b"D"), dash_array(dash));
            }
            StyleEdit::Clear => {
                bs.remove(b"D");
            }
        }
        updated.insert(Name::from(b"BS"), Object::Dict(bs));
    }
}

/// The operator's three resize answers (`Pass 187.0`), applied through the
/// same reasoning `resize_annotation` documents at length: `/RD` scales
/// unless kept, and `/BS /W` scales only when asked.
fn apply_resize(
    core: &SessionCore,
    updated: &mut Dict,
    edit: &WidgetEdit,
    geometry: &Geometry,
) -> ResizeEffects {
    let mut effects = ResizeEffects::default();
    let scale = geometry
        .before
        .zip(geometry.after)
        .filter(|_| geometry.resized)
        .map(|(b, a)| (a.width() / b.width(), a.height() / b.height()));
    let Some((sx, sy)) = scale else {
        return effects;
    };
    effects.rect_differences_scaled = scale_rect_differences(core, updated, edit, (sx, sy));
    // `/BS` `/W` — one scalar, so a non-uniform scale has no exact answer
    // and the area-preserving geometric mean is DISCLOSED rather than picked
    // silently. `edit.border` wins if both were given: an explicit width is
    // an instruction, a scale factor is a policy.
    if edit.resize.scale_stroke_width && edit.border.is_none() {
        let uniform = (sx.abs() - sy.abs()).abs() < f64::EPSILON;
        let factor = if uniform {
            sx.abs()
        } else {
            (sx.abs() * sy.abs()).sqrt()
        };
        let before = annot_author::read_border_width(core, updated);
        let after = before * factor;
        let mut bs = match updated.get(b"BS").map(|o| core.resolve(o).clone()) {
            Some(Object::Dict(d)) => d,
            _ => Dict::new(),
        };
        bs.insert(Name::from(b"W"), Object::Real(after));
        updated.insert(Name::from(b"BS"), Object::Dict(bs));
        effects.stroke_width = Some((before, after));
    }
    effects
}

/// `/RD` — four DISTANCES in Table 175's [left, top, right, bottom] order,
/// so they scale by the factor alone and are not mapped about an anchor. A
/// widget rarely carries one; the branch is here so that the one that does
/// behaves the way the identically named option behaves on a markup
/// annotation.
fn scale_rect_differences(
    core: &SessionCore,
    updated: &mut Dict,
    edit: &WidgetEdit,
    (sx, sy): (f64, f64),
) -> Option<bool> {
    let rd = updated.get(b"RD").map(|o| core.resolve(o).clone());
    let Some(Object::Array(items)) = rd else {
        return None;
    };
    if items.is_empty() {
        return None;
    }
    if edit.resize.keep_rect_differences {
        return Some(false);
    }
    let out: Vec<Object> = items
        .iter()
        .enumerate()
        .map(|(i, o)| match o.as_number() {
            Some(v) => Object::Real(v * if i % 2 == 0 { sx.abs() } else { sy.abs() }),
            None => o.clone(),
        })
        .collect();
    updated.insert(Name::from(b"RD"), Object::Array(out));
    Some(true)
}

/// Only the visibility bits change; `Locked`, `ReadOnly`, `NoZoom` and the
/// rest are the widget's own and survive the edit.
fn patch_visibility(core: &SessionCore, updated: &mut Dict, edit: &WidgetEdit) {
    if let Some(visibility) = edit.visibility {
        let old = match updated.get(b"F").map(|o| core.resolve(o).clone()) {
            Some(Object::Integer(f)) => f,
            _ => 0,
        };
        updated.insert(Name::from(b"F"), Object::Integer(visibility.apply_to(old)));
    }
}

/// The chrome (colours, border, dash) this command LEAVES the widget with:
/// what the edit states, else what the widget already carried. Computed
/// whether or not `/MK` is written at all, because a resize must redraw in
/// the widget's existing colours, not in the builder's defaults.
///
/// `Pass 308.3`: an edit that REMOVES a key resolves to `None`, which is the
/// widget stating nothing — so the builder falls back to its own default and
/// a push button gets its plate back. `map_or_else` rather than `or`, because
/// `MkColorEdit::Remove` must beat the widget's stored colour instead of
/// being absorbed by it.
fn chrome_after(
    core: &SessionCore,
    widget: &forms::Widget,
    edit: &WidgetEdit,
    stroke_width: Option<(f64, f64)>,
) -> annot_author::WidgetChrome {
    let chrome = annot_author::WidgetChrome::new(
        edit.background
            .map_or(widget.background, MkColorEdit::resolved),
        edit.border_color
            .map_or(widget.border_color, MkColorEdit::resolved),
    );
    // The `/BS` this command leaves: the edit's border, else the widget's
    // own, at the scaled width when the resize scaled it.
    let border_after = match (edit.border.or(widget.border), stroke_width) {
        (border, Some((_, width))) => Some(BorderSpec {
            width,
            ..border.unwrap_or_default()
        }),
        (border, None) => border,
    };
    let chrome = match border_after {
        Some(border) => chrome.with_border(border),
        None => chrome,
    };
    // The `/D` survives a border edit (the `/BS` is patched, not replaced),
    // so a dashed border keeps drawing the widget's pattern unless this edit
    // sets or clears it.
    let dash_after = match &edit.border_dash {
        Some(StyleEdit::Set(dash)) => Some(dash.clone()),
        Some(StyleEdit::Clear) => None,
        None => super::appearance::border_dash_of(core, widget.id),
    };
    match dash_after {
        Some(dash) => chrome.with_border_dash(dash),
        None => chrome,
    }
}

/// `/MK` is ONE dictionary of appearance characteristics (Table 189) and
/// this verb can touch several of its entries. They are applied in a single
/// preserve-and-patch block (the `R243` shape): separate blocks each reading
/// `/MK` would each decide independently whether the result is empty enough
/// to remove, and the one that ran last would win silently.
///
/// PRESERVED-AND-PATCHED, not replaced: `/MK` also carries `/R` and six
/// entries pdfcer does not model (R43), and writing a fresh dictionary would
/// silently delete an operator's rotation or their alternate caption.
///
/// Returns the icon the redraw should draw.
fn patch_mk(
    core: &mut SessionCore,
    field: &forms::Field,
    widget: &forms::Widget,
    updated: &mut Dict,
    edit: &WidgetEdit,
    icon_objects: &mut Vec<ObjectWrite>,
) -> Result<
    Option<Option<(crate::annot_author::ButtonIcon, pdfcer_model::object::ObjId)>>,
    FormEditError,
> {
    let touches = edit.caption.is_some()
        || edit.background.is_some()
        || edit.border_color.is_some()
        || edit.touches_button_icon();
    if !touches {
        return Ok(None);
    }
    let mut mk = core.deref_dict(updated.get(b"MK")).unwrap_or_default();
    if let Some(caption) = &edit.caption {
        if caption.is_empty() {
            mk.remove(b"CA");
        } else {
            mk.insert(
                Name::from(b"CA"),
                Object::String(encode_text_string(caption)),
            );
        }
    }
    // `MkColor::None` writes the EMPTY ARRAY -- Table 189's own spelling of
    // "no colour" -- and is deliberately not the same as removing the key.
    // `Pass 308.3`: `MkColorEdit::Remove` takes the key out instead, the
    // third state.
    let apply = |mk: &mut Dict, key: &[u8], e: Option<MkColorEdit>| match e {
        Some(MkColorEdit::Set(c)) => {
            mk.insert(Name::from(key), c.to_array());
        }
        Some(MkColorEdit::Remove) => {
            mk.remove(key);
        }
        None => {}
    };
    apply(&mut mk, b"BG", edit.background);
    apply(&mut mk, b"BC", edit.border_color);
    let mut staged_icon = None;
    if edit.touches_button_icon() {
        let caption_after = edit.caption.clone().unwrap_or_else(|| {
            widget
                .caption
                .as_deref()
                .map(|b| decode_text_string(b).text)
                .unwrap_or_default()
        });
        staged_icon = Some(apply_button_icon_edit(
            core,
            field,
            &mut mk,
            edit,
            &caption_after,
            icon_objects,
        )?);
    }
    if mk.is_empty() {
        updated.remove(b"MK");
    } else {
        updated.insert(Name::from(b"MK"), Object::Dict(mk));
    }
    Ok(staged_icon)
}

/// Redraw the widget when the edit invalidated its baked appearance.
///
/// THE ROUTES THAT INVALIDATE IT: a RESIZE (§12.5.5 would scale the old
/// artwork into the new box); a BORDER change (drawn INTO the stream rather
/// than synthesised from `/BS`, R43); a CAPTION change on a button (drawn
/// into its plate); a BACKGROUND or BORDER-COLOUR change (`Pass 308.0`) —
/// `/MK /BG` records what the artwork should look like, it is not an
/// instruction a reader follows. Adding a flag here WITHOUT the builders
/// reading the colour would be worse than the defect: the redraw would
/// repaint in the hard-coded default and discard what the operator chose.
// Eight inputs: the host, the field snapshot, the widget, the request, the
// geometry, the write list, the pending edit and the disclosure sink are each
// independent and none groups naturally.
#[allow(clippy::too_many_arguments)]
fn redraw<H: FormHost + ?Sized>(
    host: &mut H,
    field: &forms::Field,
    widget_id: pdfcer_model::object::ObjId,
    edit: &WidgetEdit,
    geometry: &Geometry,
    objects: &mut Vec<ObjectWrite>,
    pending: &PendingWidgetEdit,
    layout: &mut LayoutDisclosure,
) -> Result<Redrawn, FormEditError> {
    // Every button draws `/MK /CA`: a push button's label, a check box's or
    // radio button's mark. Table 189 defines it for buttons alone.
    let caption_drawn =
        field.button_kind.is_some() && field.field_type == Some(forms::FieldType::Button);
    let property_changed = geometry.resized
        || edit.border.is_some()
        || edit.border_dash.is_some()
        || (edit.caption.is_some() && caption_drawn)
        || edit.background.is_some()
        || edit.border_color.is_some()
        || edit.touches_button_icon();
    // A button's opacity is drawn into its artwork only when the artwork is
    // pdfcer's, and the redraw is what tells: it writes nothing for pdfcer's
    // own artwork and reports another producer's as such.
    let needs_regen = property_changed || (edit.opacity.is_some() && caption_drawn);
    let caption_not_drawn = || {
        edit.caption.as_ref().filter(|_| !caption_drawn).map(|_| {
            "pdfcer wrote this widget's /MK /CA caption but did NOT redraw its appearance -- \
             pdfcer draws a caption only on a button (a push button's label, a check box's \
             or radio button's mark), so the widget looks exactly as before; a processor \
             that regenerates appearances from /MK may show it"
                .to_owned()
        })
    };
    if !needs_regen {
        return Ok(Redrawn {
            regenerated: false,
            stale: caption_not_drawn(),
            foreign_replaced: false,
            foreign_kept: false,
        });
    }
    let precedence = host.rich_style_precedence();
    let redraw = regen_after_property_change(
        host.core_mut(),
        precedence,
        &only_widget(field, widget_id),
        field.flags,
        objects,
        pending,
        None,
        layout,
    )?;
    let mut stale = None;
    if redraw == Redraw::Unchanged {
        stale = caption_not_drawn();
    }
    if redraw == Redraw::NotRebuilt && property_changed {
        // Nothing here is pdfcer's to rebuild: a signature field, or a
        // button carrying another producer's artwork. Whether that is a
        // refusal or a disclosure depends on whether the geometry actually
        // changed — see the helper.
        stale = appearance_not_rebuilt(field, geometry, edit)?;
    }
    Ok(Redrawn {
        regenerated: matches!(redraw, Redraw::Rebuilt | Redraw::Replaced),
        stale,
        foreign_replaced: redraw == Redraw::Replaced,
        foreign_kept: redraw == Redraw::NotRebuilt,
    })
}

/// What to say, or whether to refuse, when a widget's appearance is not
/// pdfcer's to rebuild.
///
/// A geometry change on artwork pdfcer will not redraw is a resize
/// pdfcer cannot satisfy: §12.5.5 scales the stream, and that scales the
/// drawn stroke whatever `/BS` `/W` says. So it is **refused by name**, the
/// same stance `resize_annotation` takes, unless the operator opted in with
/// `allow_appearance_distortion` — or the resize is uniform with
/// `scale_stroke_width` on, which the matrix satisfies exactly (the
/// uniformity test compares MAGNITUDES, because `sx = -1` is a mirror, an
/// isometry). With no geometry change nothing is stretched, so the kept
/// stream is only disclosed.
///
/// # Errors
///
/// `ResizeAppearanceNotRebuildable` with `subtype: "Widget"`.
fn appearance_not_rebuilt(
    field: &forms::Field,
    geometry: &Geometry,
    edit: &WidgetEdit,
) -> Result<Option<String>, FormEditError> {
    let what = match field.field_type {
        Some(forms::FieldType::Signature) => {
            "a signed signature field's appearance, which belongs to its signer and which \
             pdfcer does not redraw"
        }
        Some(forms::FieldType::Button) if edit.replaces_foreign() => {
            "this button's artwork, which pdfcer did not draw and could not replace \
             (foreign_appearance covers a push button, and a check box or radio \
             button whose /AP /N names exactly one on state)"
        }
        Some(forms::FieldType::Button) => {
            "this button's artwork, which pdfcer did not draw (its /AP does not match what \
             pdfcer would render for these properties, so redrawing it would replace another \
             producer's appearance with pdfcer's)"
        }
        _ => "this field's appearance, which pdfcer cannot author",
    };
    let changed = geometry.after != geometry.before;
    let Some((before, after)) = geometry.before.zip(geometry.after).filter(|_| changed) else {
        return Ok(Some(format!(
            "{what} — the existing appearance stream was kept, so it no longer reflects the \
             property that changed. The geometry did not change, so nothing is stretched."
        )));
    };
    let (sx, sy) = (
        after.width() / before.width(),
        after.height() / before.height(),
    );
    let uniform = (sx.abs() - sy.abs()).abs() < f64::EPSILON;
    if (uniform && edit.resize.scale_stroke_width) || edit.resize.allow_appearance_distortion {
        let shape = if uniform {
            "The scale is uniform, so the artwork keeps its proportions."
        } else {
            "The scale is NON-UNIFORM, so the artwork and its drawn stroke are distorted \
             along one axis."
        };
        return Ok(Some(format!(
            "{what} — the existing appearance stream was kept and a viewer will scale it \
             into the new rectangle. {shape}"
        )));
    }
    Err(FieldRefusal::ResizeAppearanceNotRebuildable {
        subtype: "Widget".to_owned(),
        uniform,
        why: if uniform {
            "the placement matrix will scale the drawn stroke, but scale_stroke_width is \
             off — set it (the resize is then exact) or accept the distortion"
        } else {
            "the scale is non-uniform, so the drawn stroke becomes anisotropic and no \
             scalar /BS /W can describe it in either option state"
        },
    }
    .into())
}
