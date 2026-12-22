//! A push button's icon in a widget edit: `/MK /I`, `/TP` and `/IF` (ISO 32000-1
//! §12.5.6.19 Table 189, §12.7.7.3.2 Table 247; ISO 32000-2 Tables 192 and 250), and the
//! image XObject an icon is drawn from.

use pdfcer_import::image_import::{self, ImportedImage, Orientation};
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::Rect;
use pdfcer_model::writer::content::ContentBuilder;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

use super::button_look::{icon_from_mk, tp_of};
use super::widget_edit_types::{ButtonIconEdit, WidgetEdit};
use super::{FieldRefusal, FormEditError};
use crate::annot_author::{ButtonIcon, CaptionPosition, IconFit};
use crate::forms;

/// Stage an [`ImportedImage`] as an image XObject, preceded by its `/SMask`
/// image when it has one. Returns the image's id and the soft mask's.
///
/// # Errors
///
/// `FormEditError::ObjectNumbersExhausted`.
pub fn stage_image_xobject(
    core: &mut SessionCore,
    img: &ImportedImage,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(ObjId, Option<ObjId>), FormEditError> {
    let soft_mask_id = match img.soft_mask.as_ref() {
        None => None,
        Some(mask) => {
            let id = next_id(core)?;
            // §11.6.5.3 is a RECORDED GAP in the spec RAG (clause 11 is
            // uningested), so this dictionary is the conservative
            // intersection of what §8.9 Table 89 does say and what every
            // reader is known to accept: a DeviceGray image of identical
            // dimensions, with no mask of its own, no /Matte and no
            // /Decode. Do not relax it without dispatching
            // `pdfcer-spec-librarian` for §11.6.5.3.
            let mut d = Dict::new();
            d.insert(Name::from(b"Type"), Object::Name(Name::from(b"XObject")));
            d.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Image")));
            d.insert(Name::from(b"Width"), Object::Integer(i64::from(mask.width)));
            d.insert(
                Name::from(b"Height"),
                Object::Integer(i64::from(mask.height)),
            );
            d.insert(
                Name::from(b"ColorSpace"),
                Object::Name(Name::from(b"DeviceGray")),
            );
            d.insert(
                Name::from(b"BitsPerComponent"),
                Object::Integer(i64::from(mask.bits_per_component)),
            );
            d.insert(
                Name::from(b"Filter"),
                Object::Name(Name::from(b"FlateDecode")),
            );
            d.insert(
                Name::from(b"Length"),
                Object::Integer(i64::try_from(mask.data.len()).unwrap_or(i64::MAX)),
            );
            stage_stream(core, id, d, &mask.data, objects);
            Some(id)
        }
    };
    let image_id = next_id(core)?;
    let image_dict = image_import::xobject_dict(img, soft_mask_id);
    stage_stream(core, image_id, image_dict, &img.data, objects);
    Ok((image_id, soft_mask_id))
}

fn next_id(core: &mut SessionCore) -> Result<ObjId, FormEditError> {
    let number = core
        .alloc_number()
        .ok_or(FormEditError::ObjectNumbersExhausted)?;
    Ok(ObjId::new(number, 0))
}

fn stage_stream(
    core: &mut SessionCore,
    id: ObjId,
    dict: Dict,
    data: &[u8],
    objects: &mut Vec<ObjectWrite>,
) {
    let span = core.stage_bytes(data);
    objects.push(ObjectWrite {
        id,
        before: None,
        after: Some(Object::Stream(Stream {
            dict,
            data_span: span,
        })),
    });
}

/// The content stream that draws the `/Poster` XObject of `stored` pixels,
/// oriented by `orientation`, centred and fitted into `rect`'s extent.
pub fn poster_content(stored: (u32, u32), orientation: Orientation, rect: Rect) -> Vec<u8> {
    let (w, h) = (rect.urx - rect.llx, rect.ury - rect.lly);
    let (dw, dh) = if orientation.transposes() {
        (stored.1, stored.0)
    } else {
        stored
    };
    let (dw, dh) = (f64::from(dw.max(1)), f64::from(dh.max(1)));
    let scale = (w / dw).min(h / dh);
    let (pw, ph) = (dw * scale, dh * scale);
    let (x0, y0) = ((w - pw) / 2.0, (h - ph) / 2.0);
    let [oa, ob, oc, od, oe, of] = orientation.unit_square_matrix();
    let mut cb = ContentBuilder::new();
    cb.save_state();
    cb.concat_matrix(
        oa * pw,
        ob * ph,
        oc * pw,
        od * ph,
        oe * pw + x0,
        of * ph + y0,
    );
    cb.invoke_xobject(b"Poster");
    cb.restore_state();
    cb.into_bytes()
}

/// Stage `image` as an icon form: a form XObject one point per pixel (EXIF
/// orientation applied) that draws the image XObject.
fn stage_button_icon_form(
    core: &mut SessionCore,
    image: &ImportedImage,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(ObjId, Rect), FormEditError> {
    let (image_id, _) = stage_image_xobject(core, image, objects)?;
    let (w, h) = (f64::from(image.width), f64::from(image.height));
    let (w, h) = if image.orientation.transposes() {
        (h, w)
    } else {
        (w, h)
    };
    let bounds = Rect {
        llx: 0.0,
        lly: 0.0,
        urx: w,
        ury: h,
    };
    let content = poster_content((image.width, image.height), image.orientation, bounds);
    let mut xobjects = Dict::new();
    xobjects.insert(Name::from(b"Poster"), Object::Reference(image_id));
    let mut resources = Dict::new();
    resources.insert(Name::from(b"XObject"), Object::Dict(xobjects));
    let mut dict = Dict::new();
    dict.insert(Name::from(b"Type"), Object::Name(Name::from(b"XObject")));
    dict.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Form")));
    dict.insert(
        Name::from(b"BBox"),
        Object::Array(vec![
            Object::Real(0.0),
            Object::Real(0.0),
            Object::Real(w),
            Object::Real(h),
        ]),
    );
    dict.insert(Name::from(b"Resources"), Object::Dict(resources));
    dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(content.len()).unwrap_or(i64::MAX)),
    );
    let id = next_id(core)?;
    stage_stream(core, id, dict, &content, objects);
    Ok((id, bounds))
}

/// Apply `edit`'s icon and caption position to `mk` (the widget's `/MK`,
/// already patched by the other entries), staging a new icon form into
/// `objects`. Returns the icon the redraw should draw.
///
/// Patch-only: an edit that sets no icon leaves `/I` as it was.
///
/// # Errors
///
/// `NotAPushButton` when the field is not a push button;
/// `ObjectNumbersExhausted`.
pub fn apply_button_icon_edit(
    core: &mut SessionCore,
    field: &forms::Field,
    mk: &mut Dict,
    edit: &WidgetEdit,
    caption_after: &str,
    objects: &mut Vec<ObjectWrite>,
) -> Result<Option<(ButtonIcon, ObjId)>, FormEditError> {
    let push = field.field_type == Some(forms::FieldType::Button)
        && field.button_kind == Some(forms::ButtonKind::Push);
    if edit.touches_button_icon() && !push {
        return Err(FieldRefusal::NotAPushButton {
            name: field.fully_qualified_name.clone(),
        }
        .into());
    }
    let mut staged = None;
    match &edit.button_icon {
        Some(ButtonIconEdit::Set(image)) => {
            let (id, bounds) = stage_button_icon_form(core, image, objects)?;
            mk.insert(Name::from(b"I"), Object::Reference(id));
            if mk.get(b"IF").is_none() {
                mk.insert(
                    Name::from(b"IF"),
                    Object::Dict(IconFit::default().to_dict()),
                );
            }
            let stored = tp_of(core, mk);
            let position = edit.caption_position.unwrap_or(match stored {
                p if p.shows_icon() => p,
                _ if caption_after.is_empty() => CaptionPosition::IconOnly,
                _ => CaptionPosition::CaptionBelow,
            });
            mk.insert(Name::from(b"TP"), Object::Integer(position.to_tp()));
            staged = Some((id, bounds));
        }
        Some(ButtonIconEdit::Clear) => {
            mk.remove(b"I");
            if let Some(p) = edit.caption_position {
                mk.insert(Name::from(b"TP"), Object::Integer(p.to_tp()));
            } else {
                mk.remove(b"TP");
            }
        }
        None => {
            if let Some(p) = edit.caption_position {
                mk.insert(Name::from(b"TP"), Object::Integer(p.to_tp()));
            }
        }
    }
    Ok(icon_from_mk(core, mk, staged))
}

/// The appearance `add_3d_annotation` or `add_image_stamp` would draw for
/// `new_rect`, as `(form dictionary, content)`, when the appearance on disk is
/// byte-identical to what it drew for `old_rect`: a 3D placeholder in `/C`, or
/// a `/Poster` image fitted in one of the eight orientations. `None` for any
/// other appearance.
#[must_use]
pub fn three_d_poster_rebuild(
    core: &SessionCore,
    dict: &Dict,
    old_rect: Rect,
    new_rect: Rect,
) -> Option<(Dict, Vec<u8>)> {
    use super::markup_ap::appearance_matches;
    use crate::annot_author;
    use pdfcer_annot::verbs::existing_appearance_id;
    use pdfcer_model::graph::ObjectGraph;

    let Some(Object::Stream(ap)) = core.value(existing_appearance_id(dict)?) else {
        return None;
    };
    let resources = ap.dict.get(b"Resources").cloned();
    let poster = match resources.as_ref().map(|o| core.resolve(o)) {
        Some(Object::Dict(r)) => match r.get(b"XObject").map(|o| core.resolve(o)) {
            Some(Object::Dict(x)) => x.get(b"Poster").cloned(),
            _ => None,
        },
        _ => None,
    };
    let frame = annot_author::three_d_placeholder(new_rect, annot_author::Color::Gray(0.0));
    match poster {
        Some(Object::Reference(image_id)) => {
            let Some(Object::Stream(img)) = core.value(image_id) else {
                return None;
            };
            let dim = |k: &[u8]| {
                img.dict
                    .get(k)
                    .and_then(|o| core.resolve(o).as_number())
                    .filter(|n| *n >= 1.0 && *n <= f64::from(u32::MAX))
                    .map(|n| n as u32)
            };
            let stored = (dim(b"Width")?, dim(b"Height")?);
            let orientation = (1..=8)
                .map(Orientation::from_exif)
                .find(|&o| appearance_matches(core, dict, &poster_content(stored, o, old_rect)))?;
            let mut ap_dict = frame.ap_dict;
            ap_dict.insert(Name::from(b"Resources"), resources?);
            Some((ap_dict, poster_content(stored, orientation, new_rect)))
        }
        Some(_) => None,
        None if dict
            .get(b"Subtype")
            .and_then(Object::as_name)
            .map(|n| n.0.as_slice())
            != Some(b"3D".as_slice()) =>
        {
            None
        }
        None => {
            let color = annot_author::annotation_color(core, dict)?;
            let before = annot_author::three_d_placeholder(old_rect, color);
            appearance_matches(core, dict, &before.ap_content).then(|| {
                let after = annot_author::three_d_placeholder(new_rect, color);
                (after.ap_dict, after.ap_content)
            })
        }
    }
}
