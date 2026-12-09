//! Deriving the order a reader tabs through a page's annotations
//! (§12.5.1).

use pdfcer_annot::annot::AnnotFlags;
use pdfcer_annot::annot_change::PageTabs;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::page_tree::{self, PageSlot};
use pdfcer_session::session::SessionCore;

use pdfcer_settings::WidgetTabTail;

use super::PageEditError;
use super::boxes::page_dict;
use crate::tab_order::{TabExclusion, TabOrderBasis, TabSequence};

/// `PageOps::page_tab_sequence`. `tolerance` is the session's row tolerance
/// and `tail_reading` its reading of `/Tabs /W`'s second group.
pub fn page_tab_sequence(
    core: &SessionCore,
    page_index: usize,
    tolerance: f64,
    tail_reading: WidgetTabTail,
) -> Result<TabSequence, PageEditError> {
    let slots = page_tree::page_slots(core)?;
    let slot = slots.get(page_index).ok_or(PageEditError::PageOutOfRange {
        index: page_index,
        count: slots.len(),
    })?;
    let page = page_dict(core, slot.id, "Annots")?;

    // `/Tabs` is not inheritable (§7.7.3.3), so this reads the page's own
    // entry. `page_uses_structure_tab_order` walks ancestors on purpose, to
    // over-warn; do not make the two agree.
    let stated = PageTabs::from_entry(page.get(b"Tabs"));

    let entries = annots_entries(core, page, slot.id)?;
    // A dictionary written directly into the array is legal (Table 164) and
    // a reader tabs to it, but it has no identity to name it by.
    let all: Vec<ObjId> = entries.iter().filter_map(Object::as_reference).collect();
    let pinned = entries.len() - all.len();

    // Removed before any geometry is compared: an untabbable annotation
    // between two rows would otherwise decide where the rows divide.
    let mut excluded: Vec<(ObjId, TabExclusion)> = Vec::new();
    let mut array: Vec<ObjId> = Vec::with_capacity(all.len());
    for id in all {
        match tab_exclusion(core, id) {
            Some(why) => excluded.push((id, why)),
            None => array.push(id),
        }
    }

    let mut notes: Vec<String> = Vec::new();
    if pinned > 0 {
        notes.push(pinned_note(pinned, entries.len()));
    }
    if !excluded.is_empty() {
        notes.push(excluded_note(&excluded));
    }

    let derivation = Derivation {
        core,
        page,
        slot,
        tolerance,
        tail_reading,
    };
    let derived = derivation.order(&stated, array, &mut notes);
    Ok(TabSequence {
        order: derived.order,
        stated,
        basis: derived.basis,
        derived: derived.basis.is_computed(),
        rotate: derived.rotate,
        right_to_left: derived.right_to_left,
        pinned,
        excluded,
        notes,
    })
}

/// The page's `/Annots` entries, empty when it has none.
fn annots_entries(
    core: &SessionCore,
    page: &Dict,
    page_id: ObjId,
) -> Result<Vec<Object>, PageEditError> {
    Ok(match page.get(b"Annots") {
        None => Vec::new(),
        Some(Object::Array(arr)) => arr.clone(),
        Some(Object::Reference(array_id)) => match core.value(*array_id) {
            Some(Object::Array(arr)) => arr.clone(),
            // A dangling reference resolves to null (§7.3.10): no
            // annotations, not a malformed array.
            None | Some(Object::Null) => Vec::new(),
            Some(_) => return Err(PageEditError::AnnotsNotAnArray { page: page_id }),
        },
        Some(_) => return Err(PageEditError::AnnotsNotAnArray { page: page_id }),
    })
}

/// The disclosure for `/Annots` entries that are not references.
fn pinned_note(pinned: usize, total: usize) -> String {
    format!(
        "{written} of this page's {total} written straight into /Annots instead of as a reference, so there is no identity to name it by and it is missing from this sequence. A reader still tabs to it; pdfcer cannot say where.",
        written = plural(pinned, "annotation is", "annotations are"),
        total = plural(total, "annotation is", "annotations are")
    )
}

/// The disclosure for annotations a reader does not tab to.
fn excluded_note(excluded: &[(ObjId, TabExclusion)]) -> String {
    let count = |want: TabExclusion| excluded.iter().filter(|(_, why)| *why == want).count();
    let mut parts: Vec<String> = Vec::new();
    for (n, one, many) in [
        (count(TabExclusion::Hidden), "hidden", "hidden"),
        (
            count(TabExclusion::NoView),
            "not shown on screen",
            "not shown on screen",
        ),
        (
            count(TabExclusion::TrapNet),
            "prepress trap network",
            "prepress trap networks",
        ),
        (
            count(TabExclusion::Popup),
            "pop-up note belonging to another annotation",
            "pop-up notes belonging to another annotation",
        ),
    ] {
        if n > 0 {
            parts.push(plural(n, one, many));
        }
    }
    format!(
        "{} on this page {} left out of the sequence because a reader does not tab to {}: {}. They are listed separately, and they took no part in working out the order of the rest.",
        plural(excluded.len(), "annotation", "annotations"),
        if excluded.len() == 1 { "is" } else { "are" },
        if excluded.len() == 1 { "it" } else { "them" },
        parts.join(", "),
    )
}

/// An order and what it was read from.
struct Derived {
    order: Vec<ObjId>,
    basis: TabOrderBasis,
    rotate: u16,
    right_to_left: bool,
}

impl Derived {
    /// An order that no page geometry went into.
    fn unplaced(order: Vec<ObjId>, basis: TabOrderBasis) -> Self {
        Self {
            order,
            basis,
            rotate: 0,
            right_to_left: false,
        }
    }
}

/// One page's inputs to the order.
struct Derivation<'a> {
    core: &'a SessionCore,
    page: &'a Dict,
    slot: &'a PageSlot,
    tolerance: f64,
    tail_reading: WidgetTabTail,
}

impl Derivation<'_> {
    /// The order `stated` gives the tabbable annotations `array`, pushing
    /// its disclosures.
    fn order(&self, stated: &PageTabs, array: Vec<ObjId>, notes: &mut Vec<String>) -> Derived {
        match stated {
            PageTabs::ArrayOrder => Derived::unplaced(array, TabOrderBasis::StatedArrayOrder),
            PageTabs::Structure => {
                notes.push(STRUCTURE_NOTE.to_owned());
                Derived::unplaced(Vec::new(), TabOrderBasis::NotDerivedStructure)
            }
            PageTabs::Row => self.row_or_column(&array, true, notes),
            PageTabs::Column => self.row_or_column(&array, false, notes),
            PageTabs::WidgetOrder => self.widgets_first(&array, notes),
            PageTabs::Absent => {
                notes.push(ABSENT_NOTE.to_owned());
                Derived::unplaced(array, TabOrderBasis::ArrayOrderByConvention)
            }
            PageTabs::Other(name) => {
                notes.push(format!(
                    "This page's /Tabs entry is /{name}, which is not one of the values the standard permits (R, C and S, plus A and W from PDF 2.0). That is a defect in whatever produced the file. The order reported for it is the order /Annots lists the annotations in, which is what readers tend to use when they cannot act on a /Tabs value."
                ));
                Derived::unplaced(array, TabOrderBasis::ArrayOrderByConvention)
            }
            // `PageTabs` is non-exhaustive across crates.
            _ => Derived::unplaced(array, TabOrderBasis::ArrayOrderByConvention),
        }
    }

    /// `ids` grouped into rows or columns: the order, the page's rotation,
    /// whether it reads right to left, and how many had no `/Rect`.
    fn placed(&self, ids: &[ObjId], row: bool) -> (Vec<ObjId>, u16, bool, usize) {
        let rotate = effective_rotate(self.core, self.page, self.slot);
        let r2l = reads_right_to_left(self.core);
        let keyed = display_keys(self.core, ids, rotate, r2l);
        let no_rect = keyed.iter().filter(|k| k.is_none()).count();
        let ordered = group_and_order(&keyed, row, self.tolerance)
            .into_iter()
            .filter_map(|i| ids.get(i).copied())
            .collect();
        (ordered, rotate, r2l, no_rect)
    }

    /// `/Tabs /R` and `/Tabs /C`.
    fn row_or_column(&self, array: &[ObjId], row: bool, notes: &mut Vec<String>) -> Derived {
        let (order, rotate, right_to_left, no_rect) = self.placed(array, row);
        notes.push(grouping_note(row, right_to_left, self.tolerance));
        // §12.5.6.22: a /Watermark's /FixedPrint matrix moves where a reader
        // puts it, and the sort used the raw /Rect.
        let fixed_print = array
            .iter()
            .filter(|&&id| is_fixed_print_watermark(self.core, id))
            .count();
        placement_notes(rotate, right_to_left, fixed_print, no_rect, notes);
        Derived {
            order,
            basis: if row {
                TabOrderBasis::ComputedRowOrder
            } else {
                TabOrderBasis::ComputedColumnOrder
            },
            rotate,
            right_to_left,
        }
    }

    /// `/Tabs /W`: the widgets, then the rest.
    fn widgets_first(&self, array: &[ObjId], notes: &mut Vec<String>) -> Derived {
        let (widgets, rest): (Vec<ObjId>, Vec<ObjId>) = array
            .iter()
            .partition(|&&id| is_widget_annotation(self.core, id));
        let tail_is_row = self.tail_reading == WidgetTabTail::RowOrder;
        let (tail, rotate, right_to_left) = if tail_is_row {
            let (tail, rotate, r2l, _) = self.placed(&rest, true);
            (tail, rotate, r2l)
        } else {
            (rest, 0, false)
        };
        notes.push(format!(
                "This page states widget order (/Tabs /W): its {fields} form fields are visited in the order /Annots lists them, then its {others} other annotations. ISO 32000-2 contradicts itself about that second group — Table 31 says they follow in the same array order, clause 12.5.1 says they follow in row order — and the contradiction is unreported and uncorrected in the errata. pdfcer applied {applied} here.",
                fields = widgets.len(),
                others = tail.len(),
                applied = if tail_is_row {
                    "clause 12.5.1's reading (row order)"
                } else {
                    "Table 31's reading (array order)"
                },
            ));
        let mut order = widgets;
        order.extend(tail);
        Derived {
            order,
            basis: TabOrderBasis::StatedWidgetOrder,
            rotate,
            right_to_left,
        }
    }
}

/// The disclosure for a page that states structure order.
const STRUCTURE_NOTE: &str = "This page states structure order (/Tabs /S): a reader visits its annotations in the order they appear in the document's structure tree. pdfcer does not read the structure tree, so it cannot tell you that order and is not guessing at one. An annotation that is not in the tree has no defined tab position at all under /S — the standard considered the question and handed it to the reader — so it is not \"last\", it is undefined. A page with some annotations in the tree and some outside it therefore has no fully defined order even for a reader that does walk the tree.";

/// The disclosure for a page that states no order.
const ABSENT_NOTE: &str = "This page states no tab order: it carries no /Tabs entry, and the standard does not say what a reader should do then — it does not acknowledge that a tab order exists at all in that case. The order reported for it is the order /Annots lists the annotations in, which is what readers tend to use. That is a convention, not something the file says.";

/// The disclosure of how rows or columns were formed.
fn grouping_note(row: bool, r2l: bool, tolerance: f64) -> String {
    format!(
        "This page states {word} order (/Tabs /{letter}), so the order reported for it was computed from where the annotations sit on the page — the file does not list one. The standard does not say how {plural} are formed; pdfcer sorts on each rectangle's {corner} corner as displayed, and treats an annotation whose {edge} edge is within {tol} of the {word}'s first member as part of that {word}.",
        word = if row { "row" } else { "column" },
        letter = if row { "R" } else { "C" },
        plural = if row { "rows" } else { "columns" },
        corner = if r2l { "upper-right" } else { "upper-left" },
        edge = if row {
            "top"
        } else if r2l {
            "right"
        } else {
            "left"
        },
        tol = if (tolerance - 1.0).abs() < f64::EPSILON {
            "1 point".to_owned()
        } else {
            format!("{} points", tolerance)
        },
    )
}

/// The disclosures a row or column order owes about what placed it.
fn placement_notes(
    rotate: u16,
    r2l: bool,
    fixed_print: usize,
    no_rect: usize,
    notes: &mut Vec<String>,
) {
    if rotate != 0 {
        notes.push(format!(
            "The page is rotated {rotate} degrees for display, and the order follows what is on screen rather than the unrotated coordinates."
        ));
    }
    if r2l {
        notes.push(
            "This document's viewer preferences set /Direction /R2L, so rows run right to left and columns are ordered right to left."
                .to_owned(),
        );
    }
    if fixed_print > 0 {
        // §12.5.6.22: a /Watermark carrying /FixedPrint has its
        // rectangle transformed by that dictionary's /Matrix and
        // the result used "in place of the annotation rectangle".
        // pdfcer sorts on the raw /Rect, so its position here is
        // the one the file states rather than the one a reader
        // computes — the single case in which those differ, and
        // therefore the one that has to be said out loud.
        notes.push(format!(
            "{} on this page {} a /FixedPrint matrix, which moves where a reader actually puts them. pdfcer ordered them by the rectangle the file states, not the moved one.",
            plural(fixed_print, "watermark annotation", "watermark annotations"),
            if fixed_print == 1 { "carries" } else { "carry" },
        ));
    }
    if no_rect > 0 {
        notes.push(format!(
            "{} on this page {} no readable /Rect, which Table 164 requires. There is no position to order by, so they were put last.",
            plural(no_rect, "annotation", "annotations"),
            if no_rect == 1 { "has" } else { "have" },
        ));
    }
}

/// The rotation a page is displayed at, in degrees clockwise, normalised
/// to `0`/`90`/`180`/`270`.
///
/// `/Rotate` is one of §7.7.3.3's four inheritable page attributes, so
/// the page's own entry wins and an ancestor's is used when it has none.
/// *"A multiple of 90"* is **not** the set `{0, 90, 180, 270}`:
/// `-90` and `450` are conforming values, and a reader that matches on
/// the four literals silently treats them as unrotated. Hence the
/// `% 90` test and the `rem_euclid`, in that order.
///
/// A value that is not a multiple of 90 is malformed and the standard
/// states no recovery; treating it as `0` keeps a tab order available on
/// a broken file rather than refusing one, which is the same
/// tolerate-and-model policy `page_tree` applies to every other
/// malformed page attribute.
fn effective_rotate(core: &SessionCore, page: &Dict, slot: &PageSlot) -> u16 {
    let graph = core;
    let raw = page
        .get(b"Rotate")
        .or(slot.inherited.rotate.as_ref())
        .map(|o| graph.resolve(o));
    match raw {
        Some(Object::Integer(v)) if v % 90 == 0 => u16::try_from(v.rem_euclid(360)).unwrap_or(0),
        _ => 0,
    }
}

/// `"1 thing"` / `"2 things"` — for the disclosure sentences, which an
/// operator reads rather than parses.
///
/// Trivial, and it exists as a function because these notes are the
/// whole of rule 4's discharge here: a sentence that says *"1 rows"* is
/// read as machine output and skimmed past, which is the one thing a
/// disclosure cannot afford to be.
fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("{n} {one}")
    } else {
        format!("{n} {many}")
    }
}

/// Whether the document's viewer preferences ask for right-to-left
/// reading (§12.2, `/ViewerPreferences` `/Direction` `/R2L`).
///
/// §12.5.1 makes this a `shall`: the direction within a `/R` row and the
/// sequence of `/C` columns *"shall be determined by the `Direction`
/// entry in the viewer preferences dictionary"*. Absent or anything
/// other than `/R2L` is left-to-right, which is `/Direction`'s own
/// default.
///
/// **Content is never inspected.** A page of Hebrew or Arabic text with
/// no `/Direction` reads left-to-right here, deliberately: the standard
/// names one lever and it is a document-level declaration, not a guess
/// from the glyphs. Acrobat behaves the same way as far as any source
/// records.
fn reads_right_to_left(core: &SessionCore) -> bool {
    let graph = core;
    graph
        .catalog_dict()
        .and_then(|c| c.get(b"ViewerPreferences"))
        .map(|o| graph.resolve(o))
        .and_then(Object::as_dict)
        .and_then(|d| d.get(b"Direction"))
        .map(|o| graph.resolve(o))
        .and_then(Object::as_name)
        .is_some_and(|n| n.as_bytes() == b"R2L")
}

/// Whether `id` is a `/Watermark` carrying a `/FixedPrint` dictionary
/// — §12.5.6.22, the one annotation whose displayed rectangle is **not**
/// its `/Rect`.
///
/// The clause is a `shall`: the rectangle is translated to the origin,
/// transformed by `/FixedPrint`'s `/Matrix`, and the smallest upright
/// rectangle around the result *"shall be used in place of the
/// annotation rectangle"*. pdfcer does not apply that here — a watermark
/// is decoration and is a vanishingly rare thing to tab to — so the fact
/// is **disclosed** instead, which is the same posture rule 4 takes
/// everywhere else: do the simple thing and say that you did.
fn is_fixed_print_watermark(core: &SessionCore, id: ObjId) -> bool {
    let graph = core;
    let Some(dict) = graph
        .value(id)
        .map(|o| graph.resolve(o))
        .and_then(Object::as_dict)
    else {
        return false;
    };
    dict.get(b"Subtype")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_name)
        .is_some_and(|n| n.as_bytes() == b"Watermark")
        && dict.contains_key(b"FixedPrint")
}

/// Why a reader would not tab to `id`, or `None` if it would.
///
/// See [`TabExclusion`] for each rule's source and its strength. The
/// order of the tests is not significant — no annotation can be two of
/// these at once in a conforming file, and on a malformed one the first
/// match is as good an answer as any.
fn tab_exclusion(core: &SessionCore, id: ObjId) -> Option<TabExclusion> {
    let graph = core;
    let dict = graph
        .value(id)
        .map(|o| graph.resolve(o))
        .and_then(Object::as_dict)?;
    let subtype = dict
        .get(b"Subtype")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_name)
        .map(|n| n.as_bytes().to_vec())
        .unwrap_or_default();
    if subtype == b"TrapNet" {
        return Some(TabExclusion::TrapNet);
    }
    if subtype == b"Popup" {
        return Some(TabExclusion::Popup);
    }
    let flags = AnnotFlags(
        dict.get(b"F")
            .map(|o| graph.resolve(o))
            .and_then(Object::as_int)
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or(0),
    );
    if flags.hidden() {
        return Some(TabExclusion::Hidden);
    }
    // ToggleNoView inverts NoView "for annotation selection and mouse
    // hovering" (2.0 Table 167), and tabbing to an annotation selects
    // it — so this pattern is one that appears BECAUSE it was tabbed to.
    if flags.no_view() && !flags.toggle_no_view() {
        return Some(TabExclusion::NoView);
    }
    None
}

/// Whether `id` is a `/Subtype /Widget` annotation — the first pass of
/// `/Tabs /W`.
fn is_widget_annotation(core: &SessionCore, id: ObjId) -> bool {
    let graph = core;
    graph
        .value(id)
        .map(|o| graph.resolve(o))
        .and_then(Object::as_dict)
        .and_then(|d| d.get(b"Subtype"))
        .map(|o| graph.resolve(o))
        .and_then(Object::as_name)
        .is_some_and(|n| n.as_bytes() == b"Widget")
}

/// Each annotation's sort keys in the **displayed** orientation:
/// `(down, across)`, both increasing in the direction a reader moves.
///
/// `None` for an annotation with no readable `/Rect`. Table 164 makes
/// `/Rect` Required, so that is a malformed annotation rather than a
/// case the standard describes; [`page_tab_sequence`] sorts
/// those last and discloses them instead of inventing a position.
///
/// # The transform
///
/// `/Rotate` is a clockwise **display** rotation (§7.7.3.3), so a point
/// `(x, y)` in user space lands at `(across, down)`:
///
/// | `/Rotate` | across | down |
/// |---|---|---|
/// | 0 | `x` | `-y` |
/// | 90 | `y` | `x` |
/// | 180 | `-x` | `y` |
/// | 270 | `-y` | `-x` |
///
/// At 0 the page's y-UP user space is flipped to a y-DOWN screen axis,
/// which is the whole of why `down` is `-y` there. At 90 the user-space
/// `+y` axis has been turned to point right and `+x` to point down, and
/// so on round.
///
/// The returned `across` is the rectangle's **leading** edge — its left
/// edge under `/L2R`, its right edge under `/R2L` — and `down` is its
/// top edge, both after the transform. That is the upper-left corner in
/// the ordinary case, which is what Adobe's own description of row and
/// column order anchors on (*"tabs from the upper left field"*).
fn display_keys(
    core: &SessionCore,
    ids: &[ObjId],
    rotate: u16,
    r2l: bool,
) -> Vec<Option<(f64, f64)>> {
    let graph = core;
    ids.iter()
        .map(|&id| {
            let rect = graph
                .value(id)
                .map(|o| graph.resolve(o))
                .and_then(Object::as_dict)
                .and_then(|d| d.get(b"Rect"))
                .map(|o| graph.resolve(o))
                .and_then(Object::as_array)
                .and_then(|arr| {
                    let n: Vec<f64> = arr
                        .iter()
                        .map(|o| graph.resolve(o))
                        .filter_map(Object::as_number)
                        .collect();
                    // Exactly four numbers, or no geometry at all. A
                    // /Rect of three entries is not a rectangle with a
                    // missing side; it is a malformed annotation, and
                    // inventing the fourth coordinate would place it
                    // somewhere the file never said.
                    let [x1, y1, x2, y2] = <[f64; 4]>::try_from(n).ok()?;
                    // §7.9.5 permits either corner order.
                    Some(page_tree::Rect::from_corners(x1, y1, x2, y2))
                })?;
            // The displayed across-interval and the displayed top edge.
            let (a0, a1, down) = match rotate {
                90 => (rect.lly, rect.ury, rect.llx),
                180 => (-rect.urx, -rect.llx, rect.lly),
                270 => (-rect.ury, -rect.lly, -rect.urx),
                _ => (rect.llx, rect.urx, -rect.ury),
            };
            Some((down, if r2l { -a1 } else { a0 }))
        })
        .collect()
}

/// Group annotations into rows (or columns) and lay them out in visit
/// order, returning positions into `keyed`.
///
/// `row` selects which axis groups: rows group on `down` and scan by
/// `across`; columns group on `across` and scan by `down`. Everything
/// else about the two is identical, which is why they share one
/// function — §12.5.1's `/C` bullet is its `/R` bullet with the axes
/// exchanged.
///
/// # The grouping rule is pdfcer's, and it is anchored, not chained
///
/// §12.5.1 says *"rows running horizontally across the page"* and stops.
/// It names no test for whether two annotations are in the same row, and
/// no source found for Acrobat names one either — practitioners are told
/// to align the tops of a row exactly before relying on row order, which
/// is evidence that the tolerance in the reference implementation is
/// small, not evidence of what it is.
///
/// So: an annotation joins the current row while its top edge is within
/// `tolerance` of the top edge of that row's **first** member. Comparing
/// against each neighbour instead would chain — twenty fields each two
/// points below the last would become one row on a one-point tolerance —
/// and a row's depth would be unbounded. Anchoring bounds it at the
/// tolerance, which is the property that makes the rule explainable to
/// an operator in one sentence.
///
/// Ties break on the other axis and then on position in `/Annots`, so
/// the result is total and stable: two annotations with identical
/// rectangles come out in the order the file lists them.
///
/// Annotations with no key (`None` — no readable `/Rect`) are appended
/// last, in array order. They have no geometry to be placed by, and
/// putting them first would push malformed input in front of the
/// operator's actual form.
fn group_and_order(keyed: &[Option<(f64, f64)>], row: bool, tolerance: f64) -> Vec<usize> {
    // `(group_axis, scan_axis, array_index)` — the two axes swapped for
    // column order, so the sort and the grouping below read identically
    // for both modes.
    let mut placed: Vec<(f64, f64, usize)> = keyed
        .iter()
        .enumerate()
        .filter_map(|(i, k)| {
            k.map(|(down, across)| {
                if row {
                    (down, across, i)
                } else {
                    (across, down, i)
                }
            })
        })
        .collect();
    placed.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then_with(|| a.1.total_cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });

    let mut out: Vec<usize> = Vec::with_capacity(keyed.len());
    let mut group: Vec<(f64, f64, usize)> = Vec::new();
    let mut anchor = f64::NAN;
    let flush = |group: &mut Vec<(f64, f64, usize)>, out: &mut Vec<usize>| {
        group.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.2.cmp(&b.2)));
        out.extend(group.drain(..).map(|(_, _, i)| i));
    };
    for item in placed {
        if group.is_empty() {
            anchor = item.0;
        } else if item.0 - anchor > tolerance {
            flush(&mut group, &mut out);
            anchor = item.0;
        }
        group.push(item);
    }
    flush(&mut group, &mut out);

    out.extend(
        keyed
            .iter()
            .enumerate()
            .filter_map(|(i, k)| k.is_none().then_some(i)),
    );
    out
}
