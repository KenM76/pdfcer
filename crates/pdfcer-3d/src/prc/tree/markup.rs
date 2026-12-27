//! Tree markups (PMI) and views, read past: `MarkupData` [WD 7.3.10.4]
//! and `MKP_View` (501) [WD 7.7.3-7.7.8, 7.4.5; ISS #698 #722 #723;
//! PRCRS]. Field order follows the spec RAG's
//! `threed/prc__8137__markup_view_entities.md`, which records where the
//! published draft is wrong. Only counts are kept; the markups' own
//! drawing is their `TESS_Markup` tessellations.

use crate::PrcError;
use crate::model::light::StoredView;
use crate::prc::tess::{Ctx, malformed};

use super::REFERENCE_ON_PRC_BASE;

const MARKUP_LINKED_ITEM: u32 = 204;
const VIEW: u32 = 501;
const MARKUP: u32 = 502;
const LEADER: u32 = 503;
const ANNOTATION_ITEM: u32 = 504;
const ANNOTATION_SET: u32 = 505;
const ANNOTATION_REFERENCE: u32 = 506;
/// `is_annotation_view` exists from this authoring version, the view's
/// remaining optional fields from [`VIEW_DEFAULT_FROM`]: the dates the
/// writer's own schema program for 501 gives them (spec RAG §6; PRCRS
/// gates all of them at 8137, which differs only for files authored in
/// 7309..8137).
const VIEW_ANNOTATION_FROM: u32 = 7309;
const VIEW_DEFAULT_FROM: u32 = 8016;
/// Annotation sets nest; deeper than this is hostile.
const MAX_ANNOTATION_DEPTH: usize = 32;

impl Ctx<'_, '_> {
    /// `MarkupData`: linked items, leaders, markups, then annotation
    /// entities. Returns the number of markups.
    pub(super) fn markup_data(&mut self) -> Result<usize, PrcError> {
        let n = self.count(8, "markup linked items")?;
        for _ in 0..n {
            markup_linked_item(self)?;
        }
        let n = self.count(8, "markup leaders")?;
        for _ in 0..n {
            leader(self)?;
        }
        let markups = self.count(8, "markups")?;
        for _ in 0..markups {
            mkp_markup(self)?;
        }
        let n = self.count(8, "annotation entities")?;
        for _ in 0..n {
            annotation_entity(self, 0)?;
        }
        Ok(markups)
    }

    /// A list of views; returns how many, and those carrying scene
    /// display parameters.
    pub(super) fn views(&mut self) -> Result<(usize, Vec<StoredView>), PrcError> {
        let n = self.count(8, "views")?;
        let mut lit = Vec::new();
        for _ in 0..n {
            lit.extend(view(self)?);
        }
        Ok((n, lit))
    }
}

/// `MISC_MarkupLinkedItem` (204): a `ContentExtendedEntityReference`
/// (an entity-reference body, then a second optional reference, ISS
/// #722), then the four show/delete flags.
fn markup_linked_item(cx: &mut Ctx<'_, '_>) -> Result<(), PrcError> {
    cx.expect_type(MARKUP_LINKED_ITEM)?;
    cx.entity_reference_body()?;
    cx.reference_data()?;
    for _ in 0..4 {
        cx.r.bit()?; // show/delete markup, show/delete leader
    }
    end_entity(cx, MARKUP_LINKED_ITEM)
}

/// `MKP_Leader` (503) [ISS #698]: two optional references and its
/// tessellation.
fn leader(cx: &mut Ctx<'_, '_>) -> Result<(), PrcError> {
    cx.expect_type(LEADER)?;
    cx.base_with_graphics()?;
    for _ in 0..2 {
        if cx.r.bit()? {
            reference_on_prc_base(cx)?;
        }
    }
    cx.r.unsigned_integer()?; // tessellation index + 1
    end_entity(cx, LEADER)
}

/// `MKP_Markup` (502).
fn mkp_markup(cx: &mut Ctx<'_, '_>) -> Result<(), PrcError> {
    cx.expect_type(MARKUP)?;
    cx.base_with_graphics()?;
    cx.r.unsigned_integer()?; // type
    cx.r.unsigned_integer()?; // subtype
    references(cx, "markup linked-item references")?;
    references(cx, "markup leader references")?;
    cx.r.unsigned_integer()?; // tessellation index + 1
    end_entity(cx, MARKUP)
}

/// An annotation item (504), set (505) or reference (506), type code
/// first. A set holds annotation entities, so `depth` caps nesting.
fn annotation_entity(cx: &mut Ctx<'_, '_>, depth: usize) -> Result<(), PrcError> {
    if depth > MAX_ANNOTATION_DEPTH {
        return Err(malformed("annotation sets nest too deep".into()));
    }
    let t = cx.r.unsigned_integer()?;
    cx.base_with_graphics()?;
    match t {
        ANNOTATION_ITEM => reference_on_prc_base(cx)?,
        ANNOTATION_SET => {
            let n = cx.count(8, "annotation set entities")?;
            for _ in 0..n {
                annotation_entity(cx, depth + 1)?;
            }
        }
        ANNOTATION_REFERENCE => references(cx, "annotation references")?,
        t => return Err(malformed(format!("entity type {t} as an annotation"))),
    }
    end_entity(cx, t)
}

/// `MKP_View` (501): annotations, its plane, optional scene
/// parameters, then the fields later authoring versions add. Returns
/// its scene parameters, if it has them.
fn view(cx: &mut Ctx<'_, '_>) -> Result<Option<StoredView>, PrcError> {
    cx.expect_type(VIEW)?;
    cx.base_with_graphics()?;
    let name = cx.name.clone();
    references(cx, "view annotations")?;
    cx.surface_plane()?;
    let scene = if cx.r.bit()? {
        Some(cx.scene_display_parameters()?)
    } else {
        None
    };
    if cx.version >= VIEW_ANNOTATION_FROM {
        cx.r.bit()?; // is_annotation_view
    }
    let mut default = false;
    if cx.version >= VIEW_DEFAULT_FROM {
        default = cx.r.bit()?;
        cx.r.bit()?; // is_direction
        references(cx, "view linked items")?;
        let n = cx.count(8, "view filters")?;
        for _ in 0..n {
            cx.filter()?;
        }
    }
    end_entity(cx, VIEW)?;
    Ok(scene.map(|scene| StoredView {
        name,
        default,
        scene,
    }))
}

/// A counted list of `ReferenceOnPRCBase`.
fn references(cx: &mut Ctx<'_, '_>, what: &'static str) -> Result<(), PrcError> {
    let n = cx.count(8, what)?;
    for _ in 0..n {
        reference_on_prc_base(cx)?;
    }
    Ok(())
}

/// `ReferenceOnPRCBase` (205) as a standalone entity: type code, the
/// target's type, its file structure, its id. No schema, no user data
/// [PRCRS].
fn reference_on_prc_base(cx: &mut Ctx<'_, '_>) -> Result<(), PrcError> {
    cx.expect_type(REFERENCE_ON_PRC_BASE)?;
    cx.r.unsigned_integer()?; // target type
    cx.file_identifier()?;
    cx.r.unsigned_integer()?; // target unique id
    Ok(())
}

/// Schema additions, then user data.
fn end_entity(cx: &mut Ctx<'_, '_>, t: u32) -> Result<(), PrcError> {
    cx.skip_added(t)?;
    cx.user_data()
}

#[cfg(test)]
pub(super) mod tests;
