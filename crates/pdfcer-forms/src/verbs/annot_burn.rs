//! Burning an annotation's appearance into page content (ISO 32000-1
//! §12.5.5), shared by annotation flattening and the print-ready copy.

use std::collections::BTreeSet;

use pdfcer_annot::annot::{Annotation, Appearance};
use pdfcer_annot::flatten_refusal::AnnotFlattenRefusalReason as R;
use pdfcer_annot::widget_frame::read_rect_array;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{PageSlot, Rect};
use pdfcer_model::writer::content::ContentBuilder;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::page_overlay;
use pdfcer_session::session::SessionCore;

use super::flatten::{fit_matrix_for, read_matrix_entry};
use crate::annot_author::form_dict;
use crate::widget_draw::geometry::concat;

/// `/XObject` resource names and what each resolves to.
type XObjectNames = Vec<(Vec<u8>, ObjId)>;

/// What stops a burn before it writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnnotBurnFault {
    /// No object numbers are left to allocate.
    ObjectNumbersExhausted,
}

/// How many burns needed a transparency group and how many an `/OC` form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BurnTally {
    /// Burns painted inside a transparency group to keep their `/CA`.
    pub grouped: usize,
    /// Burns inside a form carrying their `/OC`.
    pub layered: usize,
}

/// One annotation's burn, read before the first write. Public only because
/// it is the print-ready host's associated type; its fields are private.
#[doc(hidden)]
pub struct AnnotBurn {
    ap: ObjId,
    cm: [f64; 6],
    alpha: Option<f64>,
    oc: Option<ObjId>,
    has_resources: bool,
    rect: [f64; 4],
}

/// The user-space rotation about `(px, py)` that a page `/Rotate` of
/// `rotate` degrees (clockwise on display, §7.7.3.3 Table 31) turns back to
/// upright.
fn counter_rotation_about(px: f64, py: f64, rotate: u16) -> [f64; 6] {
    // Exact for the quarter turns `/Rotate` allows, so a burned appearance
    // lands on the same pixels as the flag-aware render.
    let (c, s) = match rotate % 360 {
        90 => (0.0, 1.0),
        180 => (-1.0, 0.0),
        270 => (0.0, -1.0),
        _ => (1.0, 0.0),
    };
    [c, s, -s, c, px - c * px + s * py, py - s * px - c * py]
}

/// The appearance stream of `a` and its ISO 32000-1 §12.5.5 placement on a
/// page with effective `/Rotate` `rotate`, or why it has none to burn.
///
/// # Errors
///
/// The [`R`] reason: no or unresolved appearance, or a degenerate box.
pub fn annot_burn_placement(
    core: &SessionCore,
    a: &Annotation,
    rotate: u16,
) -> Result<(ObjId, [f64; 6]), R> {
    let ap = match a.appearance {
        Appearance::Normal {
            stream_id: Some(id),
        } => id,
        Appearance::StateUnresolved => return Err(R::StateUnresolved),
        _ => return Err(R::NoAppearance),
    };
    let Some(dict) = core.resolved(ap).as_dict() else {
        return Err(R::NoAppearance);
    };
    let rect = a.rect.ok_or(R::DegenerateAppearance)?;
    let bbox = dict
        .get(b"BBox")
        .and_then(|o| read_rect_array(core, o))
        .ok_or(R::DegenerateAppearance)?;
    let matrix = read_matrix_entry(core, dict);
    // Render refuses the same degenerate transformed box (§12.5.5 step a).
    let [ma, mb, mc, md, _, _] = matrix;
    let (mut minx, mut maxx, mut miny, mut maxy) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for x in [bbox[0], bbox[2]] {
        for y in [bbox[1], bbox[3]] {
            let (tx, ty) = (ma * x + mc * y, mb * x + md * y);
            minx = minx.min(tx);
            maxx = maxx.max(tx);
            miny = miny.min(ty);
            maxy = maxy.max(ty);
        }
    }
    if maxx - minx <= 1e-6 || maxy - miny <= 1e-6 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return Err(R::DegenerateAppearance);
    }
    let placement = fit_matrix_for(bbox, matrix, rect);
    // §12.5.3 NoRotate (and §12.5.6.4's `/Text`, which behaves as if it
    // were set): what a reader shows is the appearance upright about the
    // `/Rect` upper-left corner. Page content turns with `/Rotate`, so
    // burn it pre-turned the other way about that corner.
    let upright = a.subtype == b"Text" || a.flags.no_rotate();
    if upright && !rotate.is_multiple_of(360) {
        let pivot = counter_rotation_about(rect.llx, rect.ury, rotate);
        return Ok((ap, concat(placement, pivot)));
    }
    Ok((ap, placement))
}

/// The appearance stream and §12.5.5 placement to burn `a` with, or why it
/// is refused, checked in [`R`] order.
///
/// # Errors
///
/// The [`R`] reason `a` is not burned.
pub fn annot_burn_plan(
    core: &SessionCore,
    a: &Annotation,
    rotate: u16,
) -> Result<(ObjId, [f64; 6]), R> {
    if a.id.is_none() {
        return Err(R::NotIndirect);
    }
    match a.subtype.as_slice() {
        b"Widget" => return Err(R::Widget),
        b"Popup" => return Err(R::Popup),
        b"Link" => return Err(R::Link),
        b"Redact" => return Err(R::Redact),
        b"FileAttachment" => return Err(R::FileAttachment),
        b"Sound" | b"Movie" | b"Screen" | b"RichMedia" | b"3D" => return Err(R::Media),
        _ if a.is_popup => return Err(R::Popup),
        _ => {}
    }
    if a.flags.locked() {
        return Err(R::Locked);
    }
    if a.action_type.is_some() {
        return Err(R::HasAction);
    }
    if a.flags.hidden() {
        return Err(R::Hidden);
    }
    if a.flags.no_view() {
        return Err(R::NoView);
    }
    annot_burn_placement(core, a, rotate)
}

/// The burn of `a`, whose appearance `ap` goes on the page at `cm`.
#[must_use]
pub fn annot_burn_of(core: &SessionCore, a: &Annotation, ap: ObjId, cm: [f64; 6]) -> AnnotBurn {
    AnnotBurn {
        ap,
        cm,
        alpha: a.constant_alpha.filter(|v| *v < 1.0).map(|v| v.max(0.0)),
        oc: a.oc,
        has_resources: core
            .resolved(ap)
            .as_dict()
            .is_some_and(|d| d.contains_key(b"Resources")),
        rect: a.rect.map_or([0.0; 4], |r| [r.llx, r.lly, r.urx, r.ury]),
    }
}

fn new_stream(
    core: &mut SessionCore,
    dict: Dict,
    content: &[u8],
    objects: &mut Vec<ObjectWrite>,
) -> Result<ObjId, AnnotBurnFault> {
    core.new_stream(dict, content, objects)
        .ok_or(AnnotBurnFault::ObjectNumbersExhausted)
}

fn burn_form_dict(bbox: [f64; 4], resources: Dict) -> Dict {
    let [llx, lly, urx, ury] = bbox;
    form_dict(
        Rect {
            llx,
            lly,
            urx,
            ury,
        },
        resources,
    )
}

/// The form that burns one annotation with `/CA` below 1 or an `/OC`: `W`
/// carries the `/OC` and, for alpha, paints a transparency group `G`
/// (holding the placed appearance) at that alpha, so the appearance
/// composites as one object as it does unflattened. Both `/BBox`es are the
/// annotation's `/Rect` in page space.
fn annot_burn_wrapper(
    core: &mut SessionCore,
    burn: &AnnotBurn,
    page_resources: &Dict,
    objects: &mut Vec<ObjectWrite>,
    tally: &mut BurnTally,
) -> Result<ObjId, AnnotBurnFault> {
    // An appearance with no /Resources draws with its caller's (§7.8.3),
    // so the form around it carries the page's.
    let base = if burn.has_resources {
        Dict::new()
    } else {
        page_resources.clone()
    };
    let inner = page_overlay::free_name_in(core, &base, b"XObject", "pdfceAp");
    let mut res = base;
    page_overlay::put_resource(
        core,
        &mut res,
        b"XObject",
        &inner,
        Object::Reference(burn.ap),
    );
    let mut cb = ContentBuilder::new();
    let cm = burn.cm;
    cb.concat_matrix(cm[0], cm[1], cm[2], cm[3], cm[4], cm[5]);
    cb.invoke_xobject(&inner);
    let (res, content) = if let Some(alpha) = burn.alpha {
        let mut group = Dict::new();
        group.insert(Name::from(b"S"), Object::Name(Name::from(b"Transparency")));
        let mut gdict = burn_form_dict(burn.rect, res);
        gdict.insert(Name::from(b"Group"), Object::Dict(group));
        let gid = new_stream(core, gdict, &cb.into_bytes(), objects)?;
        let mut gs = Dict::new();
        gs.insert(Name::from(b"CA"), Object::Real(alpha));
        gs.insert(Name::from(b"ca"), Object::Real(alpha));
        let mut outer = Dict::new();
        page_overlay::put_resource(
            core,
            &mut outer,
            b"ExtGState",
            b"pdfceGs1",
            Object::Dict(gs),
        );
        page_overlay::put_resource(
            core,
            &mut outer,
            b"XObject",
            b"pdfceGr1",
            Object::Reference(gid),
        );
        let mut ob = ContentBuilder::new();
        ob.set_ext_gstate(b"pdfceGs1");
        ob.invoke_xobject(b"pdfceGr1");
        tally.grouped += 1;
        (outer, ob.into_bytes())
    } else {
        (res, cb.into_bytes())
    };
    let mut wdict = burn_form_dict(burn.rect, res);
    if let Some(oc) = burn.oc {
        wdict.insert(Name::from(b"OC"), Object::Reference(oc));
        tally.layered += 1;
    }
    new_stream(core, wdict, &content, objects)
}

/// Stage the content stream drawing `burns` in order on `page_id`. Returns
/// its id and the `/XObject` names the page must gain.
///
/// # Errors
///
/// [`AnnotBurnFault::ObjectNumbersExhausted`].
pub fn burn_overlay(
    core: &mut SessionCore,
    burns: Vec<AnnotBurn>,
    page_id: ObjId,
    slots: &[PageSlot],
    objects: &mut Vec<ObjectWrite>,
    tally: &mut BurnTally,
) -> Result<(ObjId, XObjectNames), AnnotBurnFault> {
    let page_resources: Dict = page_overlay::effective_resources(core, page_id, slots);
    let mut invocations: Vec<(Vec<u8>, Option<[f64; 6]>)> = Vec::new();
    let mut xobjects: XObjectNames = Vec::new();
    let mut taken: BTreeSet<Vec<u8>> = BTreeSet::new();
    for burn in burns {
        let (target, placement) = if burn.alpha.is_none() && burn.oc.is_none() {
            (burn.ap, Some(burn.cm))
        } else {
            let target = annot_burn_wrapper(core, &burn, &page_resources, objects, tally)?;
            (target, None)
        };
        let name = page_overlay::free_page_resource_name(
            core, page_id, slots, b"XObject", "pdfceAn", &taken,
        );
        taken.insert(name.clone());
        invocations.push((name.clone(), placement));
        xobjects.push((name, target));
    }

    let mut cb = ContentBuilder::new();
    for (name, cm) in &invocations {
        cb.save_state();
        if let Some(cm) = cm {
            cb.concat_matrix(cm[0], cm[1], cm[2], cm[3], cm[4], cm[5]);
        }
        cb.invoke_xobject(name);
        cb.restore_state();
    }
    let overlay_id = new_stream(core, Dict::new(), &cb.into_bytes(), objects)?;
    Ok((overlay_id, xobjects))
}
