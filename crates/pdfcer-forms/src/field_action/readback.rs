//! Reading a push button's `/A` back as a [`ButtonActionState`](crate::field_action::ButtonActionState).

use pdfcer_fonts::textstring::decode_text_string;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::page_tree::pages_in;
use pdfcer_session::session::SessionCore;

use super::submit::submit_flag_word;
use super::{
    ButtonAction, ButtonActionState, FdfOptions, NamedAction, PageView, ResetScope, SubmitFormat,
    SubmitScope, SubmitSpec,
};
use crate::verbs::FormEditError;

/// Workspace-internal body of `Forms::button_action`.
///
/// # Errors
///
/// As that verb.
pub fn button_action(core: &SessionCore, fqn: &str) -> Result<ButtonActionState, FormEditError> {
    let form = crate::forms::parse_acroform(core).ok_or_else(|| FormEditError::FieldNotFound {
        name: fqn.to_owned(),
    })?;
    let field = form
        .fields
        .iter()
        .find(|f| f.fully_qualified_name == fqn)
        .ok_or_else(|| FormEditError::FieldNotFound {
            name: fqn.to_owned(),
        })?;
    if field.field_type != Some(crate::forms::FieldType::Button)
        || !field.flags.has(crate::forms::FieldFlags::PUSHBUTTON)
    {
        return Err(FormEditError::ButtonActionWrongFieldType {
            name: fqn.to_owned(),
        });
    }
    let Some(widget) = field.widgets.first() else {
        return Ok(ButtonActionState::None);
    };
    let Some(Object::Dict(dict)) = core.value(widget.id) else {
        return Ok(ButtonActionState::None);
    };
    let Some(Object::Dict(action)) = dict.get(b"A").map(|a| core.resolve(a)) else {
        return Ok(ButtonActionState::None);
    };
    let Some(subtype) = action.get(b"S").and_then(Object::as_name) else {
        // An `/A` with no `/S` is malformed. Reported as `Unmodelled` with
        // an empty name rather than `None`: there IS something there, and
        // saying "does nothing" would be the sneaky answer.
        return Ok(ButtonActionState::Unmodelled(String::new()));
    };
    let name = String::from_utf8_lossy(subtype.as_bytes()).into_owned();
    let pages: Vec<_> = pages_in(core)?
        .into_iter()
        .map(|p| (p.id, p.crop_box))
        .collect();
    Ok(read_button_action(core, action, &name, &pages))
}

/// The subtypes [`ButtonAction`](crate::field_action::ButtonAction) can author. Anything else is
/// [`ButtonActionState::Foreign`](crate::field_action::ButtonActionState::Foreign).
///
/// Kept as one list rather than spread across match arms so that adding a
/// `ButtonAction` variant without teaching the reader is a visible omission
/// here rather than a silent misclassification there.
const AUTHORABLE_SUBTYPES: &[&str] = &["ResetForm", "SubmitForm", "GoTo", "Named", "Hide"];

/// Classify and decode one `/A` dictionary.
///
/// `Known` only when `EditSession::set_button_action` would write the
/// same action back: every shape it cannot author is `Unmodelled`, never a
/// nearest match. `pages` is the page order as `(object, crop box)`, which
/// a `GoTo` needs to name its page by index and to recognise its view.
fn read_button_action<G: ObjectGraph + ?Sized>(
    g: &G,
    action: &Dict,
    subtype: &str,
    pages: &[(ObjId, pdfcer_model::page_tree::Rect)],
) -> ButtonActionState {
    let decoded = match subtype {
        "GoTo" => read_goto(g, action, pages),
        "SubmitForm" => read_submit(g, action).map(ButtonAction::SubmitForm),
        "Hide" => read_hide(g, action),
        _ => None,
    };
    if let Some(known) = decoded {
        return ButtonActionState::Known(known);
    }
    match subtype {
        "Named" => {
            let named = action
                .get(b"N")
                .map(|o| g.resolve(o))
                .and_then(Object::as_name)
                .and_then(|n| match n.as_bytes() {
                    b"NextPage" => Some(NamedAction::NextPage),
                    b"PrevPage" => Some(NamedAction::PrevPage),
                    b"FirstPage" => Some(NamedAction::FirstPage),
                    b"LastPage" => Some(NamedAction::LastPage),
                    // §12.6.4.11 allows arbitrary named actions; pdfcer authors
                    // only the four predefined ones, so any other name is a
                    // subtype it cannot write back.
                    _ => None,
                });
            match named {
                Some(n) => ButtonActionState::Known(ButtonAction::Named(n)),
                None => ButtonActionState::Unmodelled(subtype.to_owned()),
            }
        }
        "ResetForm" => {
            // Table 239: `/Fields` is the target list and `/Flags` bit 1
            // INVERTS its sense -- set means "all EXCEPT these".
            let names = action
                .get(b"Fields")
                .map(|o| g.resolve(o))
                .and_then(Object::as_array)
                .map(|items| {
                    items
                        .iter()
                        .map(|o| g.resolve(o))
                        .filter_map(|o| match o {
                            Object::String(s) => {
                                Some(String::from_utf8_lossy(s.as_slice()).into_owned())
                            }
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                });
            let exclude = action
                .get(b"Flags")
                .map(|o| g.resolve(o))
                .and_then(Object::as_int)
                .is_some_and(|f| f & 1 != 0);
            let scope = match names {
                None => ResetScope::All,
                Some(v) if v.is_empty() && !exclude => ResetScope::All,
                Some(v) if exclude => ResetScope::Except(v),
                Some(v) => ResetScope::Only(v),
            };
            ButtonActionState::Known(ButtonAction::ResetForm { scope })
        }
        _ if AUTHORABLE_SUBTYPES.contains(&subtype) => {
            ButtonActionState::Unmodelled(subtype.to_owned())
        }
        _ => ButtonActionState::Foreign(subtype.to_owned()),
    }
}

/// A text string, or `None` for any other object (§7.9.2).
fn text_of<G: ObjectGraph + ?Sized>(g: &G, o: &Object) -> Option<String> {
    match g.resolve(o) {
        Object::String(s) => Some(decode_text_string(s.as_slice()).text),
        _ => None,
    }
}

/// A `/Fields` or `/T` array of names; `None` if any entry is not a string
/// (an indirect reference to a field is legal but not what pdfcer writes).
fn names_of<G: ObjectGraph + ?Sized>(g: &G, o: &Object) -> Option<Vec<String>> {
    g.resolve(o)
        .as_array()?
        .iter()
        .map(|item| text_of(g, item))
        .collect()
}

/// `/GoTo` with an explicit destination to a page in this document, in one
/// of the three [`PageView`](crate::field_action::PageView) shapes (Table 151). A named destination, a
/// page given by number, or any other view is `None`.
fn read_goto<G: ObjectGraph + ?Sized>(
    g: &G,
    action: &Dict,
    pages: &[(ObjId, pdfcer_model::page_tree::Rect)],
) -> Option<ButtonAction> {
    let dest = g.resolve(action.get(b"D")?).as_array()?;
    let Some(Object::Reference(target)) = dest.first() else {
        return None;
    };
    let (page_index, crop) = pages
        .iter()
        .enumerate()
        .find(|(_, (id, _))| id == target)
        .map(|(i, (_, crop))| (i, *crop))?;
    // Coordinates are compared to the crop box to a thousandth of a point,
    // the precision a saved real keeps; pdfcer writes them from it.
    let at = |i: usize, want: f64| {
        dest.get(i)
            .map(|o| g.resolve(o))
            .and_then(Object::as_number)
            .is_some_and(|v| (v - want).abs() < 1e-3)
    };
    let kind = g.resolve(dest.get(1)?).as_name()?;
    let view = match (kind.as_bytes(), dest.len()) {
        (b"Fit", 2) => PageView::WholePage,
        (b"FitH", 3) if at(2, crop.ury) => PageView::FullWidth,
        // Table 151: a zoom of 0 means the same as null.
        (b"XYZ", 5)
            if at(2, crop.llx)
                && at(3, crop.ury)
                && dest
                    .get(4)
                    .map(|o| g.resolve(o))
                    .is_some_and(|z| matches!(z, Object::Null | Object::Integer(0))) =>
        {
            PageView::TopLeft
        }
        _ => return None,
    };
    Some(ButtonAction::GoToPage { page_index, view })
}

/// `/SubmitForm` to a URL file specification (§7.11.4, `/FS /URL`) whose
/// `/Flags` word [`SubmitSpec`](crate::field_action::SubmitSpec) can reproduce bit for bit (Table 237). A
/// bare-string `/F` is a file path (`SF-A1`) and is `None`.
fn read_submit<G: ObjectGraph + ?Sized>(g: &G, action: &Dict) -> Option<SubmitSpec> {
    let Object::Dict(fs) = g.resolve(action.get(b"F")?) else {
        return None;
    };
    if fs
        .get(b"FS")
        .map(|o| g.resolve(o))
        .and_then(Object::as_name)?
        .as_bytes()
        != b"URL"
    {
        return None;
    }
    let Object::String(url) = g.resolve(fs.get(b"F")?) else {
        return None;
    };
    let url = String::from_utf8(url.as_slice().to_vec()).ok()?;
    let word = match action.get(b"Flags").map(|o| g.resolve(o)) {
        None => 0,
        Some(o) => u32::try_from(o.as_int()?).ok()?,
    };
    let bit = |n: u32| {
        word.checked_shr(n.saturating_sub(1))
            .is_some_and(|w| w & 1 != 0)
    };
    let format = if bit(9) {
        SubmitFormat::WholeDocument
    } else if bit(6) {
        SubmitFormat::Xfdf
    } else if bit(3) {
        SubmitFormat::Html {
            get: bit(4),
            coordinates: bit(5),
        }
    } else {
        SubmitFormat::Fdf(FdfOptions {
            include_incremental_updates: bit(7),
            include_annotations: bit(8),
            only_current_user_annotations: bit(11),
            exclude_document_path: bit(12),
            embed_form: bit(14),
        })
    };
    let scope = match action.get(b"Fields") {
        None => SubmitScope::All,
        Some(o) if bit(1) => SubmitScope::Except(names_of(g, o)?),
        Some(o) => SubmitScope::Only(names_of(g, o)?),
    };
    let spec = SubmitSpec {
        url,
        format,
        scope,
        include_no_value_fields: bit(2),
        canonical_dates: bit(10),
    };
    // Bits that belong to another format, reserved bits, or bit 1 with no
    // `/Fields` all fail to survive the round trip.
    (submit_flag_word(&spec) == word).then_some(spec)
}

/// `/Hide` naming fields by string (Table 210). `/T` as a reference, or an
/// array holding one, names an annotation pdfcer does not author and is
/// `None`. `/H` defaults to true.
fn read_hide<G: ObjectGraph + ?Sized>(g: &G, action: &Dict) -> Option<ButtonAction> {
    let t = action.get(b"T")?;
    let targets = match g.resolve(t) {
        Object::Array(_) => names_of(g, t)?,
        _ => vec![text_of(g, t)?],
    };
    let hidden = match action.get(b"H").map(|o| g.resolve(o)) {
        None => true,
        Some(Object::Boolean(h)) => *h,
        Some(_) => return None,
    };
    Some(ButtonAction::SetHidden { targets, hidden })
}
