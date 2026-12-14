//! Moving and turning one form-field widget by a quarter turn.

use pdfcer_model::object::{Name, Object};
use pdfcer_model::page_tree::Rect;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::button_look::Redraw;
use super::outcome::{LayoutDisclosure, WidgetMove, WidgetRotation};
use super::pending::PendingWidgetEdit;
use super::property_redraw::{only_widget, regen_after_property_change};
use super::tree::deletion_preflight;
use super::{FormEditError, FormHost, WidgetRefusal, turn};
use crate::forms;

/// Refuse an operation that cannot keep a widget's free angle.
///
/// # Errors
///
/// [`FormEditError::WidgetTurned`] when the widget is at a free angle.
pub fn refuse_if_turned(
    core: &SessionCore,
    fqn: &str,
    index: usize,
    widget: &forms::Widget,
    operation: &'static str,
) -> Result<(), FormEditError> {
    match turn::free_turn(core, widget) {
        Some(t) => Err(FormEditError::Widget(WidgetRefusal::Turned {
            name: fqn.to_owned(),
            index,
            degrees: t.degrees,
            operation,
        })),
        None => Ok(()),
    }
}

/// Translate one widget's `/Rect` by `(dx, dy)` (ISO 32000-1 §12.5.2); see
/// `FormsMut::move_widget` for the contract.
///
/// # Errors
///
/// As that verb.
pub fn move_widget<H: SessionHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    index: usize,
    dx: f64,
    dy: f64,
) -> Result<WidgetMove, FormEditError> {
    let field = deletion_preflight(host.core(), fqn)?;
    let Some(widget) = field.widgets.get(index).cloned() else {
        return Err(FormEditError::WidgetIndexOutOfRange {
            name: fqn.to_owned(),
            index,
            widgets: field.widgets.len(),
        });
    };
    let Some(rect) = widget.rect else {
        return Err(FormEditError::Widget(WidgetRefusal::RectMissing {
            name: fqn.to_owned(),
            index,
        }));
    };

    let Some(Object::Dict(widget_dict)) = host.core().value(widget.id) else {
        return Err(FormEditError::NotADictionary {
            id: widget.id,
            key: "Rect",
        });
    };
    let mut updated = widget_dict.clone();
    let moved = Rect::from_corners(rect.llx + dx, rect.lly + dy, rect.urx + dx, rect.ury + dy);
    updated.insert(
        Name::from(b"Rect"),
        Object::Array(vec![
            Object::Real(moved.llx),
            Object::Real(moved.lly),
            Object::Real(moved.urx),
            Object::Real(moved.ury),
        ]),
    );

    apply::commit(
        host,
        Command {
            kind: CommandKind::MoveWidget,
            objects: vec![ObjectWrite {
                id: widget.id,
                before: host.core().state.get(&widget.id).cloned(),
                after: Some(Object::Dict(updated)),
            }],
            removals: Vec::new(),
            trailer: None,
        },
    );

    Ok(WidgetMove {
        from: rect,
        to: moved,
        siblings_left_behind: field.widgets.len().saturating_sub(1),
    })
}

/// The widget dictionary with `/MK /R` set to `quarter` (removed at 0, and
/// `/MK` with it when that empties it).
///
/// Preserved-and-patched: `/MK` also carries `/BC`, `/BG`, `/RC`, `/AC`, `/I`,
/// `/RI`, `/IX`, `/IF` and `/TP`, none of which pdfcer models, and writing a
/// fresh dictionary would silently delete an operator's border colour.
fn rotated_widget_dict(
    core: &SessionCore,
    widget: &forms::Widget,
    quarter: i64,
) -> Result<pdfcer_model::object::Dict, FormEditError> {
    let Some(Object::Dict(dict)) = core.value(widget.id) else {
        return Err(FormEditError::NotADictionary {
            id: widget.id,
            key: "MK",
        });
    };
    let mut updated = dict.clone();
    let mut mk = core.deref_dict(updated.get(b"MK")).unwrap_or_default();
    if quarter == 0 {
        mk.remove(b"R");
    } else {
        mk.insert(Name::from(b"R"), Object::Integer(quarter));
    }
    if mk.is_empty() {
        updated.remove(b"MK");
    } else {
        updated.insert(Name::from(b"MK"), Object::Dict(mk));
    }
    Ok(updated)
}

/// Rotate one widget by `degrees` counterclockwise (`/MK /R`, ISO 32000-1
/// §12.5.6.19 Table 189) and redraw it; see `FormsMut::rotate_widget`.
///
/// # Errors
///
/// As that verb.
pub fn rotate_widget<H: FormHost + ?Sized>(
    this: &mut H,
    fqn: &str,
    index: usize,
    degrees: i64,
) -> Result<WidgetRotation, FormEditError> {
    // The angle is checked FIRST, before the document is even consulted:
    // a bad argument is not a document problem, and refusing it here keeps
    // the "no mutation on refusal" promise trivially rather than by
    // inspection.
    if degrees % 90 != 0 {
        return Err(FormEditError::Widget(
            WidgetRefusal::RotationNotQuarterTurn { degrees },
        ));
    }
    let quarter = degrees.rem_euclid(360);

    let field = deletion_preflight(this.core(), fqn)?;
    let Some(widget) = field.widgets.get(index).cloned() else {
        return Err(FormEditError::WidgetIndexOutOfRange {
            name: fqn.to_owned(),
            index,
            widgets: field.widgets.len(),
        });
    };
    refuse_if_turned(this.core(), fqn, index, &widget, "rotate_widget")?;
    let was = widget.rotation;

    let updated = rotated_widget_dict(this.core(), &widget, quarter)?;

    let mut objects = vec![ObjectWrite {
        id: widget.id,
        before: this.core().state.get(&widget.id).cloned(),
        after: Some(Object::Dict(updated)),
    }];

    // The redraw, through the ONE regeneration path (R92). `pending`
    // carries the new angle for THIS widget only: `field.widgets` was
    // snapshotted before the `/MK` write above, so its `rotation` is
    // still the old one, and a field's other widgets keep their own.
    let mut appearance_stale = None;
    let mut layout = LayoutDisclosure::default();
    let precedence = this.rich_style_precedence();
    let redraw = regen_after_property_change(
        this.core_mut(),
        precedence,
        &only_widget(&field, widget.id),
        field.flags,
        &mut objects,
        &PendingWidgetEdit {
            id: Some(widget.id),
            rotation: Some(quarter),
            ..PendingWidgetEdit::default()
        },
        // A rotation changes no /DA, so the field's own stays in force.
        None,
        &mut layout,
    )?;
    let appearance_regenerated = redraw == Redraw::Rebuilt;
    if redraw == Redraw::NotRebuilt {
        // THE SENTENCE USED TO ENUMERATE THE WRONG SET, IN BOTH
        // DIRECTIONS, AND `pdfcer-gui` BUILT AN INVENTORY OUT OF IT
        // (`G023`, `Pass 308.5`). It read:
        //
        //   ~~"the stream is a push button's caption artwork, a
        //     signature, or a form built elsewhere"~~
        //
        // A push button pdfcer DREW takes the regenerated path and never
        // sees this sentence — yet the sentence named it first. A foreign
        // CHECK BOX does reach it, and was told it was "a push button's
        // caption artwork". The consuming shell recorded "NO for
        // push-button caption artwork", which is wrong about check boxes
        // and radios in a way the code says plainly and the sentence hid.
        //
        // ⇒ *A refusal sentence is a disclosure, and a disclosure that
        // enumerates the wrong set is a defect in whoever believes it.*
        // The replacement names the PROPERTY that decides — whether the
        // artwork is pdfcer's own — rather than listing kinds, because the
        // list was what went stale and the property cannot.
        appearance_stale = Some(
            "pdfcer set this widget's /MK /R rotation but did NOT redraw its appearance -- \
             the existing stream is not artwork pdfcer recognises as its own (a signature, a \
             form built elsewhere, or a control whose /AP has since been edited by another \
             tool), and redrawing it would destroy work pdfcer did not do. A PDF 2.0 reader \
             ignores /MK when an appearance stream is present (erratum #56), so the field \
             will still LOOK upright there; a processor that regenerates appearances will \
             honour the rotation"
                .to_owned(),
        );
    }

    apply::commit(
        this,
        Command {
            kind: CommandKind::RotateWidget { degrees: quarter },
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );

    Ok(WidgetRotation {
        name: fqn.to_owned(),
        index,
        was,
        now: if quarter == 0 { None } else { Some(quarter) },
        normalised: quarter != degrees,
        appearance_regenerated,
        appearance_stale,
        siblings_untouched: field.widgets.len().saturating_sub(1),
        layout,
    })
}
