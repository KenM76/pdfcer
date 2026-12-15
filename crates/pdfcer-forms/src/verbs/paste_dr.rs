//! What a field paste reads off the destination before it writes: the `/DR`
//! fonts, annotation names on the page, widget placement, and the
//! accessibility-name decision (ISO 32000-1 §12.7.3.3, §12.5.2 Table 164).

use std::collections::BTreeSet;

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::page_tree;
use pdfcer_session::session::SessionCore;

use super::author_outcome::FieldAuthorDisclosures;
use super::author_spec::TooltipChoice;
use crate::formclip::{FieldClip, FieldClipWidget, FieldPastePolicy, PasteTooltip};
use pdfcer_fonts::textstring::decode_text_string;

/// The `/AcroForm /DR /Font /<name>` object in THIS document, if any.
pub fn dr_font_object(core: &SessionCore, name: &[u8]) -> Option<Object> {
    let catalog = core.catalog_dict()?;
    let acroform = core.resolve(catalog.get(b"AcroForm")?).as_dict()?;
    let dr = core.resolve(acroform.get(b"DR")?).as_dict()?;
    let fonts = core.resolve(dr.get(b"Font")?).as_dict()?;
    fonts.get(name).cloned()
}

/// The `/AcroForm /DR /Font` name already bound to object `font`, if any.
pub fn dr_font_name_of(core: &SessionCore, font: ObjId) -> Option<Vec<u8>> {
    let catalog = core.catalog_dict()?;
    let acroform = core.resolve(catalog.get(b"AcroForm")?).as_dict()?;
    let dr = core.resolve(acroform.get(b"DR")?).as_dict()?;
    let fonts = core.resolve(dr.get(b"Font")?).as_dict()?;
    fonts
        .iter()
        .find(|(_, v)| matches!(v, Object::Reference(id) if *id == font))
        .map(|(k, _)| k.as_bytes().to_vec())
}

/// Whether an existing `/DR` font entry is the same font the clip carries.
///
/// It compares against the CLIP, not the materialised object: that is still a
/// pending write, which the committed state resolves to `null`, so pasting a
/// field back into its own document would otherwise rename `/TB` to `/TB_1`.
/// It compares by VALUE, not identity: ids never match across documents, and
/// a standard-14 font dictionary is byte-identical everywhere. A font whose
/// dictionary holds references (an embedded program's `/FontDescriptor`)
/// compares unequal, the conservative direction: a needless rename is
/// visible, a wrong match silently restyles the destination's own fields.
pub fn same_font_object(
    core: &SessionCore,
    existing: &Object,
    clip: &FieldClip,
    clip_object: u32,
) -> bool {
    let Some(carried) = clip.objects().get(&clip_object) else {
        return false;
    };
    core.resolve(existing) == &carried.value
}

/// A `/DR /Font` name free in this document and not in `avoid`: `Helv`
/// becomes `Helv_1`, then `Helv_2`, derived from what is present.
pub fn free_dr_font_name(core: &SessionCore, wanted: &[u8], avoid: &BTreeSet<Vec<u8>>) -> Vec<u8> {
    for n in 1..=9999u32 {
        let mut candidate = wanted.to_vec();
        candidate.extend_from_slice(format!("_{n}").as_bytes());
        if dr_font_object(core, &candidate).is_none() && !avoid.contains(&candidate) {
            return candidate;
        }
    }
    wanted.to_vec()
}

/// Every `/NM` among `page_id`'s annotations (§12.5.2 Table 164).
pub fn page_annotation_names(core: &SessionCore, page_id: ObjId) -> Vec<Vec<u8>> {
    pdfcer_annot::annot::page_annotations(core, page_id)
        .iter()
        .filter_map(|a| a.id)
        .filter_map(|id| match core.value(id) {
            Some(Object::Dict(d)) => match d.get(b"NM").map(|o| core.resolve(o)) {
                Some(Object::String(nm)) => Some(nm.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// The accessibility-name decision (R105) for a paste. `AdditionalWidget`
/// declines for the widget itself: the FIELD already carries the answer and a
/// widget kid is not what a screen reader announces.
pub fn paste_tooltip_choice(
    clip: &FieldClip,
    policy: &FieldPastePolicy,
    disclosures: &mut Vec<String>,
) -> TooltipChoice {
    match policy.new_field_options() {
        None => TooltipChoice::Declined,
        Some((tooltip, ..)) => match tooltip {
            PasteTooltip::Undecided => TooltipChoice::Undecided,
            PasteTooltip::Declined => TooltipChoice::Declined,
            PasteTooltip::Text(t) => TooltipChoice::Text(t.clone()),
            PasteTooltip::Carry => match clip.tooltip() {
                Some(bytes) => {
                    disclosures.push(format!(
                        "paste: the accessibility name {:?} was reused from the copied field. Two form fields announcing themselves identically is a real difficulty for a screen-reader user and is invisible on screen -- give the copy its own name if the two mean different things.",
                        decode_text_string(bytes).text
                    ));
                    TooltipChoice::Text(decode_text_string(bytes).text)
                }
                None => {
                    disclosures.push(
                        "paste: the copied field carried no accessibility name (/TU), so the pasted one has none either. A screen reader will announce nothing for it."
                            .to_owned(),
                    );
                    TooltipChoice::Declined
                }
            },
        },
    }
}

/// The two disclosures every paste owes about where the widget lands.
pub fn paste_placement_disclosures(
    author_disclosures: &FieldAuthorDisclosures,
    disclosures: &mut Vec<String>,
) {
    if author_disclosures.tagged_document {
        disclosures.push(
            "paste: this document is tagged (/StructTreeRoot), and the pasted field is NOT in its structure tree -- pdfcer has no structure-tree writer. The source widget's /StructParent was dropped rather than carried, because it indexed the SOURCE document's parent tree and would have pointed at an unrelated element here."
                .to_owned(),
        );
    }
    if author_disclosures.structure_tab_order {
        disclosures.push(
            "paste: this page declares a structure-derived tab order (/Tabs /S), so where the pasted field lands in the tab sequence is computed from a tag tree it is not in."
                .to_owned(),
        );
    } else {
        disclosures.push(
            "paste: the pasted widget is APPENDED to the page's /Annots, so under an explicit tab order it is last. pdfcer does not re-sort /Annots to place it (R104) -- that would rewrite references it did not logically change, and would restack annotation paint order as a side effect."
                .to_owned(),
        );
    }
}

/// Where each of a clip's widgets lands.
///
/// One widget takes the caller's rectangle verbatim -- it is the rectangle the
/// operator drew. Several are TRANSLATED as a rigid group so widget 0's
/// lower-left corner lands on the caller's, because a radio group's geometry
/// is part of its meaning and a best-fit rescale into a hand-drawn box is a
/// guess that looks deliberate.
pub fn placed_rects(
    clip: &FieldClip,
    rect: page_tree::Rect,
    disclosures: &mut Vec<String>,
) -> Vec<page_tree::Rect> {
    let widgets = clip.widgets();
    if widgets.len() <= 1 {
        return vec![rect];
    }
    let Some(first) = widgets.first().map(FieldClipWidget::rect) else {
        return vec![rect];
    };
    let (dx, dy) = (rect.llx - first.llx, rect.lly - first.lly);
    disclosures.push(format!(
        "paste: this field has {} widgets, so the group was MOVED as a unit rather than fitted to the rectangle you drew -- each button keeps its own size and its distance from the others. The rectangle's position was used; its size was not.",
        widgets.len()
    ));
    widgets
        .iter()
        .map(|w| {
            let r = w.rect();
            page_tree::Rect {
                llx: r.llx + dx,
                lly: r.lly + dy,
                urx: r.urx + dx,
                ury: r.ury + dy,
            }
        })
        .collect()
}
