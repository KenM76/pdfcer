//! Font re-subsetting in an optimize run ([`crate::resubset`]): planned
//! with the rest of the run, written in its one undo entry.

use std::collections::BTreeSet;

use super::live::live_objects;
use crate::resubset::{
    ResubsetFonts, ResubsetPlan, ResubsetRefusal, ResubsetRefused, ResubsetTarget,
};
use crate::resubset_list::ListEntry;
use crate::{OptimizeError, OptimizePlan, OptimizeSettings};
use pdfcer_fonts::fontinfo::split_subset_tag;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_session::history::{ObjectWrite, Removal};
use pdfcer_session::session::SessionCore;

/// No object number is left for a `/CIDSet` stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the document has no unused object number left")]
pub struct ObjectNumbersExhausted;

/// Plan [`OptimizeSettings::resubset`] into `plan`. A program another
/// step of the run unembeds is left; a cut program is dropped from the
/// stream changes, since the cut replaces it.
pub fn plan_resubset(
    core: &SessionCore,
    plan: &mut OptimizePlan,
    settings: &OptimizeSettings,
    notes: &mut Vec<String>,
) {
    let Some(request) = settings.resubset else {
        return;
    };
    let cut = resubset_preview(core, request, plan);
    let programs: BTreeSet<ObjId> = cut.targets.iter().map(|t| t.program).collect();
    plan.changes.retain(|c| !programs.contains(&c.id));
    plan.writes.retain(|w| !programs.contains(&w.id));
    plan.skipped.retain(|s| !programs.contains(&s.id));
    notes.extend(resubset_notes(&cut));
    plan.resubset = Some(cut);
    plan.resubset_request = Some(request);
}

/// The re-subset `request` plans now, leaving what `plan` unembeds.
fn resubset_preview(
    core: &SessionCore,
    request: ResubsetFonts,
    plan: &OptimizePlan,
) -> ResubsetPlan {
    let live = live_objects(core);
    let mut cut = crate::resubset_plan::plan(&core.view(), &live, request);
    let unembedded: BTreeSet<ObjId> = plan
        .unembed
        .iter()
        .flat_map(|u| u.targets.iter().map(|t| t.id))
        .collect();
    exclude_unembedded(&mut cut, &unembedded);
    cut
}

/// [`OptimizeError::StalePlan`] when the cut would now be planned
/// differently: an object it rewrites changed, or the document draws
/// other glyphs with its fonts.
pub fn check_resubset_fresh(core: &SessionCore, plan: &OptimizePlan) -> Result<(), OptimizeError> {
    let (Some(request), Some(cut)) = (plan.resubset_request, &plan.resubset) else {
        return Ok(());
    };
    if resubset_preview(core, request, plan) == *cut {
        return Ok(());
    }
    let id = cut
        .targets
        .iter()
        .flat_map(|t| &t.before)
        .find(|(id, before)| core.value(*id) != Some(before))
        .or_else(|| cut.targets.first().and_then(|t| t.before.first()))
        .map_or(
            ObjId {
                num: 0,
                generation: 0,
            },
            |(id, _)| *id,
        );
    Err(OptimizeError::StalePlan { id })
}

/// The cut programs, their re-tagged names and any `/CIDSet` stream a
/// descriptor gains, as writes.
///
/// # Errors
///
/// [`ObjectNumbersExhausted`] when a `/CIDSet` stream gets
/// no object number.
pub fn resubset_writes(
    core: &mut SessionCore,
    plan: &OptimizePlan,
) -> Result<Vec<ObjectWrite>, ObjectNumbersExhausted> {
    let Some(cut) = &plan.resubset else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for t in &cut.targets {
        let tag = t.name_after.split_once('+').map_or("", |(tag, _)| tag);
        for (id, before) in &t.before {
            let after = if *id == t.program {
                cut_program(core, t, before)
            } else if t.merged.contains(id) {
                continue;
            } else {
                retagged(before, tag).map(|o| repointed(o, t))
            };
            let after = match t.lists.iter().find(|o| o.descriptor == *id) {
                Some(list) => {
                    let base = after.unwrap_or_else(|| before.clone());
                    Some(listed(core, base, &list.entry, &mut out)?)
                }
                None => after,
            };
            if let Some(after) = after {
                out.push(ObjectWrite {
                    id: *id,
                    before: core.state.get(id).cloned(),
                    after: Some(after),
                });
            }
        }
    }
    Ok(out)
}

/// `descriptor` carrying `entry`; a `/CIDSet` stream is created as a
/// new object, its write pushed to `out`.
fn listed(
    core: &mut SessionCore,
    descriptor: Object,
    entry: &ListEntry,
    out: &mut Vec<ObjectWrite>,
) -> Result<Object, ObjectNumbersExhausted> {
    let Object::Dict(mut dict) = descriptor else {
        return Ok(descriptor);
    };
    match entry {
        ListEntry::CharSet(names) => {
            dict.insert(Name::from(b"CharSet"), Object::String(names.clone()));
        }
        ListEntry::CidSet(bits) => {
            let id = ObjId::new(core.alloc_number().ok_or(ObjectNumbersExhausted)?, 0);
            let data = pdfcer_model::filters::flate::encode_with_level(bits, 9);
            let mut stream = Dict::new();
            stream.insert(
                Name::from(b"Filter"),
                Object::Name(Name::from(b"FlateDecode")),
            );
            stream.insert(
                Name::from(b"Length"),
                Object::Integer(i64::try_from(data.len()).unwrap_or(i64::MAX)),
            );
            let data_span = core.stage_bytes(&data);
            out.push(ObjectWrite {
                id,
                before: None,
                after: Some(Object::Stream(Stream {
                    dict: stream,
                    data_span,
                })),
            });
            dict.insert(Name::from(b"CIDSet"), Object::Reference(id));
        }
    }
    Ok(Object::Dict(dict))
}

/// The programs merged into another, as removals.
pub fn resubset_removals(core: &SessionCore, plan: &OptimizePlan) -> Vec<Removal> {
    plan.resubset
        .iter()
        .flat_map(|cut| &cut.targets)
        .flat_map(|t| &t.merged)
        .filter(|id| !core.deleted.contains(id))
        .map(|&id| Removal {
            id,
            was_deleted: false,
            is_deleted: true,
        })
        .collect()
}

fn cut_program(core: &mut SessionCore, t: &ResubsetTarget, before: &Object) -> Option<Object> {
    let Object::Stream(stream) = before else {
        return None;
    };
    let mut dict = stream.dict.clone();
    for key in [
        b"DecodeParms".as_slice(),
        b"DP",
        b"F",
        b"FFilter",
        b"FDecodeParms",
    ] {
        dict.remove(key);
    }
    let int = |n: usize| Object::Integer(i64::try_from(n).unwrap_or(i64::MAX));
    dict.insert(
        Name::from(b"Filter"),
        Object::Name(Name::from(b"FlateDecode")),
    );
    dict.insert(Name::from(b"Length"), int(t.data.len()));
    if dict.get(b"Length1").is_some() {
        dict.insert(Name::from(b"Length1"), int(t.length1));
    }
    let data_span = core.stage_bytes(&t.data);
    Some(Object::Stream(Stream { dict, data_span }))
}

/// `before`, a font or descriptor dictionary, with its name under `tag`:
/// `/FontName` on a descriptor, `/BaseFont` on a font, and both on a font
/// holding its descriptor directly.
fn retagged(before: &Object, tag: &str) -> Option<Object> {
    let mut out: Dict = before.as_dict()?.clone();
    let is_descriptor = out.get(b"FontName").is_some();
    let key: &[u8] = if is_descriptor {
        b"FontName"
    } else {
        b"BaseFont"
    };
    retag_key(&mut out, key, tag)?;
    if let (false, Some(Object::Dict(d))) = (is_descriptor, out.get(b"FontDescriptor")) {
        let mut d = d.clone();
        retag_key(&mut d, b"FontName", tag);
        out.insert(Name::from(b"FontDescriptor"), Object::Dict(d));
    }
    Some(Object::Dict(out))
}

/// `dict`'s name under `key` with its subset tag replaced by `tag`.
fn retag_key(dict: &mut Dict, key: &[u8], tag: &str) -> Option<()> {
    let name = dict.get(key).and_then(Object::as_name)?;
    let old = String::from_utf8_lossy(name.as_bytes()).into_owned();
    let (_, stem) = split_subset_tag(&old);
    let new = format!("{tag}+{stem}");
    dict.insert(Name::from(key), Object::Name(Name::from(new.as_bytes())));
    Some(())
}

/// `object`, a descriptor naming a program `t` merged away, pointing at
/// `t`'s program instead; any other object unchanged.
fn repointed(object: Object, t: &ResubsetTarget) -> Object {
    let Object::Dict(mut dict) = object else {
        return object;
    };
    let merged = dict
        .get(b"FontFile2")
        .and_then(Object::as_reference)
        .is_some_and(|id| t.merged.contains(&id));
    if merged {
        dict.insert(Name::from(b"FontFile2"), Object::Reference(t.program));
    }
    Object::Dict(dict)
}

/// Move every target with a font in `unembedded` to the refusals.
fn exclude_unembedded(cut: &mut ResubsetPlan, unembedded: &BTreeSet<ObjId>) {
    let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut cut.targets)
        .into_iter()
        .partition(|t| t.fonts.iter().any(|f| unembedded.contains(f)));
    cut.targets = kept;
    for t in gone {
        cut.refused.extend(t.fonts.iter().map(|&f| {
            ResubsetRefused::new(
                Some(f),
                t.name_before.clone(),
                ResubsetRefusal::new(
                    "unembedded-this-run",
                    "the run removes the font program instead",
                ),
            )
        }));
    }
}

/// The disclosures for `cut`.
fn resubset_notes(cut: &ResubsetPlan) -> Vec<String> {
    let mut notes = Vec::new();
    if !cut.targets.is_empty() {
        let kept: u64 = cut.targets.iter().map(|t| u64::from(t.glyphs_kept)).sum();
        let total: u64 = cut.targets.iter().map(|t| u64::from(t.glyphs_total)).sum();
        notes.push(format!(
            "{} font program(s) cut to the glyphs the document draws ({kept} of {total} \
glyphs kept), saving {} B; each gets a new subset tag, and text typed later in these fonts \
needs the missing glyphs embedded again",
            cut.targets.len(),
            cut.saving()
        ));
    }
    let listed: usize = cut.targets.iter().map(|t| t.listed.len()).sum();
    if listed > 0 {
        notes.push(format!(
            "{listed} font(s) given the /CIDSet or /CharSet PDF/A-1 requires of a subset, listing every glyph the font program holds"
        ));
    }
    let merged: usize = cut.targets.iter().map(|t| t.merged.len()).sum();
    if merged > 0 {
        notes.push(format!(
            "{merged} duplicate font program(s) merged into another copy of the same face; every font that used one now uses the merged program"
        ));
    }
    if !cut.unmerged.is_empty() {
        notes.push(format!(
            "{} face(s) embedded more than once not merged; each is listed with why",
            cut.unmerged.len()
        ));
    }
    if !cut.refused.is_empty() {
        notes.push(format!(
            "{} font(s) not re-subset; each is listed with why",
            cut.refused.len()
        ));
    }
    notes
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    /// A descriptor held directly in the font dictionary is re-tagged with
    /// it (ISO 32000-2 §9.6.4).
    #[test]
    fn a_direct_descriptor_is_re_tagged_with_its_font() {
        let name = |n: &[u8]| Object::Name(Name::from(n));
        let mut inner = Dict::new();
        inner.insert(Name::from(b"FontName"), name(b"ABCDEF+Arial"));
        let mut dict = Dict::new();
        dict.insert(Name::from(b"BaseFont"), name(b"ABCDEF+Arial"));
        dict.insert(Name::from(b"FontDescriptor"), Object::Dict(inner));
        let font = Object::Dict(dict);
        let out = retagged(&font, "QWERTY").unwrap();
        let d = out.as_dict().unwrap();
        let inner = d.get(b"FontDescriptor").and_then(Object::as_dict).unwrap();
        for (dict, key) in [(d, b"BaseFont".as_slice()), (inner, b"FontName")] {
            assert_eq!(
                dict.get(key).and_then(Object::as_name).unwrap().as_bytes(),
                b"QWERTY+Arial"
            );
        }
    }
}
