//! Line width, dash and constant alpha for chosen page paths (pdfcer-gui
//! request G143).

use super::ObjectsMut;
use super::{
    CommandKind, EditError, EditSession, ObjectWrite, PaintOutcome, PaintRefusal,
    PaintRefusalReason, PermissionBit,
};
use crate::object::{Name, ObjId, Object};
use crate::vector::{StrokeStyle, VectorEditError, VectorObject};
use pdfcer_vector::style_wrap::alpha;
use pdfcer_vector::style_wrap::merge;
use pdfcer_vector::style_wrap::style::{GS_PREFIX, page_scales, style_prefixes, takes_style};

impl EditSession {
    /// Commit the edit and return its disclosures.
    fn commit_stroke_style(
        &mut self,
        page_index: usize,
        targets: &[usize],
        style: &StrokeStyle,
    ) -> Result<Vec<String>, EditError> {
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

        let (stream, model) = self.page_content_and_objects(page)?;
        let objs = targets
            .iter()
            .map(|&i| {
                model
                    .objects
                    .get(i)
                    .ok_or(VectorEditError::ObjectOutOfRange {
                        index: i,
                        count: model.objects.len(),
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let actions = alpha::classify(&self.view(), &page.resources, &stream, &objs, style);
        let mut disclosures = Vec::new();
        let mut prior = Vec::new();
        let gs_name = (style.sets_alpha() && actions.iter().any(|a| a.needs_state()))
            .then(|| self.free_name_in(&page.resources, b"ExtGState", GS_PREFIX));
        let scales = page_scales(&objs, style, &mut disclosures);
        let prefixes = style_prefixes(&objs, style, gs_name.as_deref(), &scales);
        let planned = alpha::plan(&stream, &objs, &actions, &prefixes, gs_name.as_deref())?;
        // Another content stream of the page may still name a dropped state.
        let unused: Vec<Vec<u8>> = alpha::superseded(&stream, &actions)
            .into_iter()
            .filter(|n| page.contents.len() == 1 && !merge::mentions(&planned.content, n))
            .collect();
        self.bind_stroke_gs(
            page,
            style,
            gs_name.as_deref(),
            &unused,
            &mut prior,
            &mut disclosures,
        )?;
        let (command, _) = self.text_edit_command(
            CommandKind::SetObjectStrokeStyle,
            content_id,
            page,
            planned.content,
            prior,
            &mut disclosures,
        )?;
        self.commit(command);
        Ok(disclosures)
    }

    /// Allocate the style's `/ExtGState` and bind it in the page's
    /// `/Resources` under `name`, and unbind the engine states in `unused`
    /// the edit left unreferenced. A shared resource dictionary keeps them:
    /// another page or form may name them.
    fn bind_stroke_gs(
        &mut self,
        page: &crate::page_tree::Page,
        style: &StrokeStyle,
        name: Option<&[u8]>,
        unused: &[Vec<u8>],
        prior: &mut Vec<ObjectWrite>,
        disclosures: &mut Vec<String>,
    ) -> Result<(), EditError> {
        let graph = self.graph();
        let (_, shared) =
            crate::text_edit::addtext::patch_resource(&graph, page.id, true, b"ExtGState", |_| {});
        let unused = if shared { &[][..] } else { unused };
        if name.is_none() && unused.is_empty() {
            return Ok(());
        }
        let gs_id = match name {
            Some(_) => Some(ObjId::new(self.alloc_number()?, 0)),
            None => None,
        };
        let graph = self.graph();
        let (writes, _) =
            crate::text_edit::addtext::patch_resource(&graph, page.id, true, b"ExtGState", |d| {
                for n in unused {
                    d.remove(n.as_slice());
                }
                if let (Some(n), Some(id)) = (name, gs_id) {
                    d.insert(Name::from(n), Object::Reference(id));
                }
            });
        if let Some(id) = gs_id {
            prior.push(ObjectWrite {
                id,
                before: None,
                after: Some(Object::Dict(style.ext_gstate())),
            });
        }
        prior.extend(writes.into_iter().map(|(id, value)| ObjectWrite {
            id,
            before: self.core.state.get(&id).cloned(),
            after: Some(value),
        }));
        if shared && name.is_some() {
            disclosures.push(SHARED_GS_NOTE.to_owned());
        }
        Ok(())
    }
}

const SHARED_GS_NOTE: &str = "stroke style: the /ExtGState entry was added to a /Resources \
     dictionary shared with other pages or forms; it is unreferenced there and changes nothing \
     about how they render";

impl ObjectsMut<'_> {
    /// Set the **line width, dash pattern and/or constant alpha** of page
    /// paths — one command, one undo entry ([`CommandKind::SetObjectStrokeStyle`]).
    ///
    /// Each path's own bytes are wrapped in `q <w> <d> </GS gs> … Q`, exactly
    /// as [`Self::set_object_paint`] wraps colour, so operators shared with
    /// other objects are never rewritten. The alphas go in one new
    /// `/ExtGState` (`/CA`, `/ca`; ISO 32000-2 §8.4.5, §11.6.4.4) bound in the
    /// page's `/Resources` under a free `pdfcerGS<n>` name; when that
    /// dictionary is shared with other pages a disclosure says so (the entry
    /// is inert there).
    ///
    /// `None` fields are left alone; the values set replace (do not combine
    /// with) the ones in force. The current values are on
    /// [`crate::vector::PathObject`]: `line_width`, `dash`, `stroke_alpha`,
    /// `fill_alpha`.
    ///
    /// With [`StrokeUnits::Page`](crate::vector::StrokeUnits::Page) the width
    /// and dash are points: each path gets them divided by its own
    /// [`PathObject::stroke_scale`](crate::vector::PathObject::stroke_scale),
    /// so one call strokes a selection under mixed CTM scales alike, and
    /// `line_width_pt` reads the value back. A path whose CTM scales its axes
    /// differently gets the geometric mean, and
    /// [`PaintOutcome::disclosures`] says how many did.
    ///
    /// **Images and forms take the opacity only** (pdfcer-gui request G155):
    /// an image or form object whose paint [`StrokeStyle::fades`] is wrapped
    /// in `q </GS gs> … Q` around its `Do` (or inline image) — width and dash
    /// are left out, so a form's own content never inherits them. An image
    /// reads `fill_alpha` (`/ca`; §11.6.4.4, `Do` on an image is a
    /// non-stroking operation); a form starts its content from both. The
    /// values in force are [`crate::vector::ImageObject::fill_alpha`] and
    /// `stroke_alpha`.
    ///
    /// **A second fade reuses the first one's wrapper** (request X125): an
    /// image or form directly inside `q … /pdfcerGS<n> gs <obj> Q`, whose state
    /// holds only `/ca` and `/CA`, has that `gs` pointed at the new state; when
    /// the state outside the wrapper already has the target alphas the `gs`
    /// is taken out instead, with its `q` and `Q` when they hold nothing else,
    /// so fading back to 1 restores the bytes before the first fade. The
    /// `/ExtGState` is added only when some object names it. Other `gs`
    /// operators and the user's own operators inside the wrapper are kept.
    ///
    /// All-or-nothing over the objects: every index is resolved first, and a
    /// text object, or an image or form the style would not change (no alpha
    /// it reads), is reported in [`PaintOutcome::refused`] as
    /// [`PaintRefusalReason::NotAPath`] rather than failing the call; one whose
    /// alphas in force already equal the ones set is refused as
    /// [`PaintRefusalReason::Unchanged`]. An empty
    /// `style` changes nothing and returns the refusals only.
    ///
    /// # Errors
    ///
    /// - [`VectorEditError::InvalidStrokeStyle`] for a negative or non-finite
    ///   width, an alpha outside `0..=1`, or a dash array that is negative or
    ///   all zero (§8.4.3.6).
    /// - [`VectorEditError::ObjectOutOfRange`] for a bad index.
    /// - [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    ///   and the encryption and certification guards.
    pub fn set_object_stroke_style(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
        style: &StrokeStyle,
    ) -> Result<PaintOutcome, EditError> {
        let this = &mut *self.session;
        style.validate()?;
        let model = this.objects_mut().page_objects(page_index)?;
        let count = model.objects.len();
        let mut changed = Vec::new();
        let mut refused = Vec::new();
        for &i in object_indices {
            let obj = model
                .objects
                .get(i)
                .ok_or(VectorEditError::ObjectOutOfRange { index: i, count })?;
            let reason = match obj {
                _ if !takes_style(obj, style) => PaintRefusalReason::NotAPath,
                VectorObject::Image(img) if alpha::alpha_unchanged(img, style) => {
                    PaintRefusalReason::Unchanged
                }
                _ => {
                    changed.push(i);
                    continue;
                }
            };
            refused.push(PaintRefusal::from_parts(i, reason, None));
        }
        if changed.is_empty() || style.is_empty() {
            changed.clear();
            return Ok(PaintOutcome::from_parts(changed, refused, Vec::new()));
        }
        let disclosures = this.commit_stroke_style(page_index, &changed, style)?;
        Ok(PaintOutcome::from_parts(changed, refused, disclosures))
    }
}
