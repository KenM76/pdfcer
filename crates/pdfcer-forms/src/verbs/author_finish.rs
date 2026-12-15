//! The prologue and epilogue every `add_*` creation verb shares: id allocation,
//! stream staging, the merge branch and the new-field branch, and the commit.

use super::appearance::bind_dr_fonts;
use super::author_kernel::*;
use super::{FormEditError, FormHost};
use crate::annot_author;
use crate::forms_author::{FieldPath, FieldShape, FormAuthorError};
use pdfcer_fonts::fontdata::Std14;
use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::{self, PageSlot};
use pdfcer_session::apply;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

/// The page a widget lands on and the page slots it was resolved against.
pub(super) struct Landing<'a> {
    pub page_id: ObjId,
    pub slots: &'a [PageSlot],
}

/// What a new top-level field is stamped with: its name, `/FT`, `/Ff` and the
/// font its `/DR` must carry.
pub(super) struct FieldKeys<'a> {
    pub name: &'a str,
    pub ft: &'static [u8],
    pub flags: i64,
    pub needs: Option<Std14>,
}

/// The next object number as a generation-0 id.
pub(super) fn alloc_id(core: &mut SessionCore) -> Result<ObjId, FormEditError> {
    Ok(ObjId::new(
        core.alloc_number()
            .ok_or(FormEditError::ObjectNumbersExhausted)?,
        0,
    ))
}

/// Stages `content` and wraps it as a stream whose `/Length` is written into `dict`.
pub(super) fn stage_stream(core: &mut SessionCore, mut dict: Dict, content: &[u8]) -> Object {
    let data_span = core.stage_bytes(content);
    dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(content.len()).unwrap_or(i64::MAX)),
    );
    Object::Stream(Stream { dict, data_span })
}

/// A creation write: `after` stored under a fresh `id`.
pub(super) const fn new_write(id: ObjId, after: Object) -> ObjectWrite {
    ObjectWrite {
        id,
        before: None,
        after: Some(after),
    }
}

/// Commits `objects` as one `AddFormField` command.
pub(super) fn commit_add_field<H: FormHost + ?Sized>(host: &mut H, objects: Vec<ObjectWrite>) {
    apply::commit(
        host,
        Command {
            kind: CommandKind::AddFormField,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
}

/// The merge branch: `widget` becomes another view of the existing terminal `id`.
pub(super) fn commit_merged<H: FormHost + ?Sized>(
    host: &mut H,
    mut objects: Vec<ObjectWrite>,
    (id, shape): (ObjId, FieldShape),
    widget: Dict,
    at: &Landing<'_>,
) -> Result<(), FormEditError> {
    let (merge_writes, _widget) =
        merge_widget_into_field(host.core_mut(), id, shape, widget, at.page_id, at.slots)?;
    objects.extend(merge_writes);
    commit_add_field(host, objects);
    Ok(())
}

/// The unmatched tail of a vacant path, or the grouping-node refusal.
pub(super) fn vacant_path(
    path: FieldPath,
    name: &str,
) -> Result<(Option<ObjId>, Vec<String>), FormEditError> {
    let FieldPath::Vacant { deepest, remaining } = path else {
        return Err(FormAuthorError::NameIsGroupingNode {
            fqn: name.to_owned(),
        }
        .into());
    };
    Ok((deepest, remaining))
}

/// Appends the parent-chain and page `/Annots` writes to `objects` and commits.
pub(super) fn commit_placed<H: FormHost + ?Sized>(
    host: &mut H,
    mut objects: Vec<ObjectWrite>,
    parent_writes: Vec<ObjectWrite>,
    field_id: ObjId,
    at: &Landing<'_>,
) -> Result<(), FormEditError> {
    objects.extend(parent_writes);
    objects.extend(annots_writes(
        host.core_mut(),
        at.page_id,
        field_id,
        at.slots,
    )?);
    commit_add_field(host, objects);
    Ok(())
}

/// The new-field branch for a button or choice widget `d` that is also its field.
///
/// Places the field in the tree, stamps `/FT`, `/Ff`, `/T` and `/Parent`, and
/// commits `objects` with the field and its placement writes.
pub(super) fn commit_new_field<H: FormHost + ?Sized>(
    host: &mut H,
    keys: &FieldKeys<'_>,
    path: FieldPath,
    (mut d, mut objects): (Dict, Vec<ObjectWrite>),
    at: &Landing<'_>,
) -> Result<ObjId, FormEditError> {
    let (deepest, remaining) = vacant_path(path, keys.name)?;
    let field_id = alloc_id(host.core_mut())?;
    let (parent_writes, parent, partial) =
        place_new_field_needing(host.core_mut(), deepest, &remaining, field_id, keys.needs)?;

    d.insert(Name::from(b"FT"), Object::Name(Name::from(keys.ft)));
    d.insert(Name::from(b"Ff"), Object::Integer(keys.flags));
    d.insert(
        Name::from(b"T"),
        Object::String(encode_text_string(&partial)),
    );
    if let Some(p) = parent {
        d.insert(Name::from(b"Parent"), Object::Reference(p));
    }
    objects.push(new_write(field_id, Object::Dict(d)));
    commit_placed(host, objects, parent_writes, field_id, at)?;
    Ok(field_id)
}

/// What a text-bearing field's appearance shows: the value, whether it wraps and
/// the comb cell count.
pub(super) struct TextLook {
    pub shown: String,
    pub multiline: bool,
    pub comb_len: Option<usize>,
}

/// Draws and stages a text-bearing field's `/AP /N` with the builder a fill uses
/// (R92: one regenerator, never two), binding its fonts to `/DR` when `style` says so.
pub(super) fn stage_text_appearance(
    core: &mut SessionCore,
    style: &CreationDa,
    rect: page_tree::Rect,
    look: &TextLook,
    chrome: annot_author::WidgetChrome,
) -> Result<ObjectWrite, FormEditError> {
    let (w, h) = (rect.urx - rect.llx, rect.ury - rect.lly);
    let appearance = annot_author::build_field_text_appearance(
        w,
        h,
        &look.shown,
        &style.da,
        pdfcer_fonts::vartext::Quadding::Left,
        look.multiline,
        look.comb_len,
        &style.resources,
        chrome,
    )?;
    let ap_id = alloc_id(core)?;
    let mut ap_dict = appearance.ap_dict;
    if style.bind {
        bind_dr_fonts(core, &mut ap_dict);
    }
    let ap_stream = stage_stream(core, ap_dict, &appearance.content);
    Ok(new_write(ap_id, ap_stream))
}
