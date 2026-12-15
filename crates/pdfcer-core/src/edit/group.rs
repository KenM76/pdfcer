//! Grouping page objects into a form XObject and ungrouping a form
//! (pdfcer-gui request G280).

use super::ObjectsMut;
use pdfcer_vector::group_shape::{
    GROUP_PREFIX, GroupOutcome, Merge, UngroupOutcome, fits, form_at, form_shape, group_form_dict,
};
use std::collections::{BTreeMap, HashSet};

use super::restack::ext_gstate;
use super::{CommandKind, EditError, EditSession, ObjectWrite, PendingGraph, PermissionBit};
use crate::content::ContentStream;
use crate::graph::ObjectGraph;
use crate::object::{Dict, Name, ObjId, Object};
use crate::page_tree::Page;
use crate::vector::rename::ResourceUse;
use crate::vector::{
    GroupError, GsResources, Matrix, ResourceKey, inlined, plan_group, used_resources,
};

impl EditSession {
    /// The page and its first content stream, behind the content-edit
    /// guards.
    fn group_target(&mut self, page_index: usize) -> Result<(Page, ObjId), EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.check_certification()?;
        let pages = self.pages()?;
        let count = pages.len();
        let page = pages.get(page_index).ok_or(EditError::PageOutOfRange {
            index: page_index,
            count,
        })?;
        let content_id = *page
            .contents
            .first()
            .ok_or(EditError::VectorEditNoContents { page_index })?;
        Ok((page.clone(), content_id))
    }

    /// The resources a new group's content names, taken from the page's,
    /// plus the reset `/ExtGState`s made for it.
    pub(super) fn group_resources(
        &self,
        page: &Dict,
        form_content: &[u8],
        resets: Vec<(Vec<u8>, Dict)>,
    ) -> Result<Dict, GroupError> {
        let graph = self.graph();
        let mut out: BTreeMap<&'static [u8], Dict> = BTreeMap::new();
        for (category, name) in used_resources(form_content)? {
            let value = resets
                .iter()
                .find(|(n, _)| category == b"ExtGState" && *n == name)
                .map(|(_, d)| Object::Dict(d.clone()))
                .or_else(|| {
                    graph
                        .resolve(page.get(category)?)
                        .as_dict()?
                        .get(&name)
                        .cloned()
                });
            if let Some(value) = value {
                out.entry(category).or_default().insert(Name(name), value);
            }
        }
        let mut resources = Dict::new();
        for (category, d) in out {
            resources.insert(Name(category.to_vec()), Object::Dict(d));
        }
        Ok(resources)
    }

    /// Writes binding each `(category, name)` to its value in the page's
    /// resources.
    fn bind_on_page(&self, page: &Page, binds: Vec<(ResourceKey, Object)>) -> Vec<ObjectWrite> {
        let mut scratch: BTreeMap<ObjId, Object> = BTreeMap::new();
        let removed = HashSet::new();
        for ((category, name), value) in binds {
            let pending = PendingGraph {
                core: &self.core,
                scratch: &scratch,
                removed: &removed,
            };
            let (writes, _) = crate::text_edit::addtext::bind_resource(
                &pending, page.id, true, category, &name, value,
            );
            scratch.extend(writes);
        }
        scratch
            .into_iter()
            .map(|(id, after)| ObjectWrite {
                id,
                before: self.core.state.get(&id).cloned(),
                after: Some(after),
            })
            .collect()
    }
}

impl ObjectsMut<'_> {
    /// Group page objects into **one form XObject** painted by one `Do` —
    /// one command, one undo entry ([`CommandKind::GroupObjects`]). Indices
    /// are into [`Self::page_objects`]`(page_index).objects`; order and
    /// repeats do not matter.
    ///
    /// The group takes the front-most member's place in paint order. Each
    /// member's bytes move into the form wrapped in `q … Q` rebuilding the
    /// graphics state it was painted under, exactly as
    /// [`Self::restack_objects`] moves an object, so the page renders the
    /// same — except that a member which was *behind* an unselected object
    /// the front-most member is in front of now paints over it, as grouping
    /// does in every editor.
    ///
    /// The form has no `/Group` entry (it is not a transparency group), a
    /// `/BBox` enclosing its members' paint, `/Resources` naming only what
    /// its content uses, and a `/PieceInfo` `/pdfcer` marker
    /// ([`crate::vector::is_group_form`]). It is bound in the page's
    /// `/XObject` resources under a free `pdfcerG<n>` name.
    ///
    /// # Errors
    ///
    /// Nothing changes on any error.
    /// - [`GroupError::NoObjects`] for an empty list.
    /// - [`GroupError::MemberCannotJoin`] naming the first object that
    ///   cannot be gathered with the others: one under a different clip or
    ///   marked-content section (an `/OC` layer, a tagged element) than the
    ///   front-most member, or whose own bytes set one.
    /// - [`GroupError::NotInvertible`] under a degenerate transform.
    /// - [`crate::vector::VectorEditError::ObjectOutOfRange`] and
    ///   `OverlappingObjectSpans` (as [`GroupError::Edit`]).
    /// - [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    ///   and the encryption and certification guards.
    pub fn group_objects(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
    ) -> Result<GroupOutcome, EditError> {
        let this = &mut *self.session;
        let (page, content_id) = this.group_target(page_index)?;
        let (stream, model) = this.page_content_and_objects(&page)?;
        let free_names = this.free_names(&page.resources, object_indices.len());
        let name = this.free_name_in(&page.resources, b"XObject", GROUP_PREFIX);
        let plan = {
            let graph = this.graph();
            let lookup = |n: &[u8]| ext_gstate(&graph, &page.resources, n);
            let res = GsResources {
                ext_gstate: &lookup,
                free_names: &free_names,
            };
            plan_group(
                &stream,
                &model.objects,
                model.initial,
                object_indices,
                &res,
                &name,
            )?
        };
        let resources = this.group_resources(&page.resources, &plan.form_content, plan.bind)?;
        let dict = group_form_dict(plan.bbox, resources);
        let mut prior = Vec::new();
        let form = this.new_stream(dict, &plan.form_content, &mut prior)?;
        let binds = vec![((&b"XObject"[..], name), Object::Reference(form))];
        prior.extend(this.bind_on_page(&page, binds));
        let mut disclosures = Vec::new();
        let (command, _) = this.text_edit_command(
            CommandKind::GroupObjects,
            content_id,
            &page,
            plan.content,
            prior,
            &mut disclosures,
        )?;
        this.commit(command);
        Ok(GroupOutcome::new(plan.index, form, plan.members))
    }

    /// **Ungroup**: replace the `Do` painting a form XObject with the form's
    /// content — one command, one undo entry
    /// ([`CommandKind::UngroupForm`]). `object_index` is into
    /// [`Self::page_objects`]`(page_index).objects`.
    ///
    /// The content is written as the `Do` executed it (ISO 32000-1
    /// §8.10.1): inside `q … Q`, under the form's `/Matrix`, clipped to its
    /// `/BBox`, so the page renders the same. The clip is left out
    /// ([`UngroupOutcome::clipped`]) only for a group pdfcer made whose
    /// contents lie inside the box, which leaves the objects free to
    /// restack and regroup.
    ///
    /// Resources the content names are bound on the page: under the same
    /// name when the page has none or the same one, under a free
    /// `pdfcerU<n>` name (and renamed in the content) when the page's means
    /// something else.
    ///
    /// Works on any form, grouped by pdfcer or imported. A form painted
    /// more than once is inlined at this `Do` only and stays as it is
    /// everywhere else. The form object and its page resource entry are
    /// left in place.
    ///
    /// # Errors
    ///
    /// Nothing changes on any error.
    /// - [`GroupError::NotAForm`] when the object is not a `Do` of a form
    ///   XObject held as an indirect object.
    /// - [`GroupError::TransparencyGroup`] for a form with `/Group`.
    /// - [`GroupError::OptionalContent`] for a form with `/OC`.
    /// - [`GroupError::Unportable`] for a reference XObject, a form with no
    ///   `/BBox`, content that does not parse or is unbalanced, or an inline
    ///   image naming a colour space the page binds differently.
    /// - [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    ///   and the encryption and certification guards.
    pub fn ungroup_form(
        &mut self,
        page_index: usize,
        object_index: usize,
    ) -> Result<UngroupOutcome, EditError> {
        let this = &mut *self.session;
        let (page, content_id) = this.group_target(page_index)?;
        let (stream, model) = this.page_content_and_objects(&page)?;
        let (form, do_ctm, span) = form_at(&model, object_index)?;
        let shape = form_shape(&this.graph(), form)?;
        let content =
            ContentStream::from_form(&this.view(), form).map_err(|_| GroupError::Unportable {
                reason: "its content does not parse",
            })?;
        let placed = Matrix::new(
            shape.matrix[0],
            shape.matrix[1],
            shape.matrix[2],
            shape.matrix[3],
            shape.matrix[4],
            shape.matrix[5],
        )
        .post_concat(do_ctm)
        .post_concat(model.initial);
        let clipped = !(shape.group && fits(&model, object_index, placed, shape.bbox));
        let (body, bind, renamed) = {
            let graph = this.graph();
            let mut merge = Merge {
                graph: &graph,
                own: shape.resources,
                page: &page.resources,
                bind: BTreeMap::new(),
                renamed: BTreeMap::new(),
            };
            let body = inlined(
                &content,
                shape.matrix,
                clipped.then_some(shape.bbox),
                &mut |u: ResourceUse<'_>| merge.rename(&u),
            )?;
            (body, merge.bind, merge.renamed.len())
        };
        let buf = &stream.buf;
        let mut out = buf.get(..span.start).unwrap_or_default().to_vec();
        out.extend_from_slice(&body);
        out.extend_from_slice(buf.get(span.start + span.len..).unwrap_or_default());
        let prior = this.bind_on_page(&page, bind.into_iter().collect());
        let before = model.objects.len();
        let mut disclosures = Vec::new();
        let (command, _) = this.text_edit_command(
            CommandKind::UngroupForm,
            content_id,
            &page,
            out,
            prior,
            &mut disclosures,
        )?;
        this.commit(command);
        let after = this.objects_mut().page_objects(page_index)?.objects.len();
        Ok(UngroupOutcome::new(
            object_index..(object_index + after + 1).saturating_sub(before),
            form,
            clipped,
            renamed,
        ))
    }
}
