//! A page's annotation tab order, and copying pages to a clip.

use super::{PageOps, PageOpsMut};
use crate::edit::*;

impl<'a> PageOps<'a> {
    /// The order in which a reader visits this page's annotations
    /// (ISO 32000-1 §12.5.1; ISO 32000-2 §12.5.1 for `/A` and `/W`).
    ///
    /// Read-only. Nothing is written, nothing is staged, no command is
    /// recorded. See [`TabSequence`] for what comes back and
    /// [`TabOrderBasis`] for which of the six `/Tabs` states produced it.
    ///
    /// # What the standard defines, and what it leaves to pdfcer
    ///
    /// **Defined, and followed here:** `/A` visits every annotation in
    /// `/Annots` order; `/W` visits widgets in `/Annots` order first; `/R`
    /// visits *"rows running horizontally across the page"*, starting with
    /// *"the first annotation in the topmost row"*; `/C` visits *"columns
    /// running vertically up and down the page"*, starting with *"the one at
    /// the top of the first column"*; the direction within a row and the
    /// sequence of columns are determined by `/Direction` in the viewer
    /// preferences dictionary (§12.2), whose **`Default value: L2R`** is
    /// printed in Table 150 (1.7) / Table 147 (2.0) — so left-to-right is
    /// the standard's own default and not pdfcer choosing one; and those
    /// descriptions *"assume the page is being viewed in the orientation
    /// specified by the `Rotate` entry"*, while §12.5.3 says `/Rect`
    /// *"continues to describe the annotation's relationship with the
    /// unscaled, unrotated user space"* — which together are why the
    /// geometry is rotated before it is grouped.
    ///
    /// **Left open, and therefore pdfcer's own rule** — §12.5.1 names no
    /// corner, no grouping test, no tolerance and no tie-break, so what
    /// follows is a choice, disclosed in [`TabSequence::notes`] and not
    /// presented as a reading:
    ///
    /// 1. **The sort key is the rectangle's leading corner in the displayed
    ///    orientation** — its top edge for the down axis, its left edge for
    ///    the across axis (its *right* edge under `/R2L`), the upper-left corner
    ///    in the ordinary case: the only reference point either edition designates
    ///    for an annotation's position (§12.5.3, scoped there to `NoZoom`/`NoRotate`).
    /// 2. **Two annotations share a row when their top edges are within
    ///    [`EditSession::tab_row_tolerance`] of the row's FIRST member** — not of
    ///    each other. See [`EditSession::group_and_order`] for why anchored rather
    ///    than chained.
    /// 3. **Ties break on the other axis, then on `/Annots` index.**
    ///
    /// # `/Rect` is normalised first
    ///
    /// §7.9.5 lets a producer write the corners in either order, so every
    /// rectangle goes through [`page_tree::Rect::from_corners`] before
    /// anything is compared. A `/Rect` of `[500 700 100 600]` sorts where it
    /// is drawn, not where its first coordinate pair says.
    ///
    /// # Every annotation a reader visits, not only the widgets
    ///
    /// §12.5.1 defines the order over the page's annotations and **does not
    /// exclude the non-widgets**, so neither does this: a `/Link` and a
    /// `/Text` note take their places in the rows alongside the form fields.
    /// A caller that wants only the tabbable fields filters a list it has;
    /// it cannot un-filter one it does not. Filtering before ordering would
    /// also change the answer under `/R` and `/C`, because which annotations
    /// fall into which row depends on which annotations are being grouped.
    ///
    /// Four kinds are nonetheless **left out of [`TabSequence::order`] and
    /// reported in [`TabSequence::excluded`]** — `Hidden`, `NoView` without
    /// `ToggleNoView`, `/TrapNet` and `/Popup`. That is not a filter over
    /// the tab order; it is the tab order. §12.5.3 says a `Hidden`
    /// annotation shall not *"interact with the user"*, and tabbing to one
    /// is interacting with it. [`TabExclusion`] carries each rule's source
    /// and its strength, because two of the four are read off a clause and
    /// two are pdfcer's reading. They take no part in forming rows either.
    ///
    /// **A caller building focus navigation owes one more step this verb
    /// cannot take for it:** the widgets of one radio group are several
    /// annotations and **one** tab stop — Acrobat moves between them with
    /// the arrow keys and past the whole group with Tab. That is a grouping
    /// of *fields*, not of annotations; [`forms::Field::widgets`] is what
    /// collapses it.
    ///
    /// # Errors
    ///
    /// [`EditError::PageOutOfRange`] for an index past the end of the page
    /// tree, and [`EditError::AnnotsNotAnArray`] for an `/Annots` that
    /// resolves to something other than an array. A malformed *entry* inside
    /// a well-formed array is never an error — it is counted in
    /// [`TabSequence::pinned`], or sorted last and disclosed, but the call
    /// still answers.
    pub fn page_tab_sequence(&self, page_index: usize) -> Result<TabSequence, EditError> {
        page_tab_sequence(self.session, page_index)
    }

    /// **Copy whole pages onto the clipboard** (`Pass 171.0`).
    ///
    /// # The clip IS a PDF, deliberately
    ///
    /// [`PageClip`](crate::pageops::PageClip) holds a real, openable PDF, not a
    /// private format: [`crate::pageops::extract`] builds it, [`PageOpsMut::insert_pages`]
    /// pastes it with all its disclosures, and a shell can hand it to any program.
    /// The cost is size (it carries a catalog and a page tree).
    ///
    /// # What travels, and what does not
    ///
    /// Everything the pages reach: content, resources, fonts, images,
    /// annotations, and the `/AcroForm` fields whose widgets are **entirely**
    /// on the copied pages. A field straddling a copied and an uncopied page
    /// is dropped and counted, because half a field is not a field.
    ///
    /// The **document-level** structures do not: the outline, named
    /// destinations, page labels, `/OCProperties`. `paste_pages` reports what
    /// that cost on arrival rather than here, because it is the destination
    /// that determines the damage.
    ///
    /// # Errors
    ///
    /// [`EditError::PageOutOfRange`] for an index the document does not have,
    /// and whatever `pageops::extract` raises — an object ceiling, a
    /// preseparated page set under a policy that refuses it.
    pub fn copy_pages(self, indices: &[usize]) -> Result<crate::pageops::PageClip, EditError> {
        let this = self.session;
        let count = this.page_slots()?.len();
        if let Some(&bad) = indices.iter().find(|i| **i >= count) {
            return Err(EditError::PageOutOfRange { index: bad, count });
        }
        let view = this.view();
        let (bytes, report) = crate::pageops::extract(&view, indices).map_err(EditError::PageOp)?;
        Ok(crate::pageops::PageClip::new(
            bytes,
            indices.len(),
            report.form_fields_dropped,
        ))
    }
}

fn page_tab_sequence(this: &EditSession, page_index: usize) -> Result<TabSequence, EditError> {
    let slots = this.page_slots()?;
    let slot = slots.get(page_index).ok_or(EditError::PageOutOfRange {
        index: page_index,
        count: slots.len(),
    })?;
    let page_id = slot.id;
    let Some(Object::Dict(page)) = this.value(page_id) else {
        return Err(EditError::NotADictionary {
            id: page_id,
            key: "Annots",
        });
    };
    let page = page.clone();

    // `/Tabs` is NOT inheritable (§7.7.3.3: "attributes that are not
    // explicitly identified in the table as inheritable shall not be
    // inherited"; the four that are, are /Resources, /MediaBox,
    // /CropBox and /Rotate). So this reads the PAGE's own entry and
    // never walks ancestors — an ancestor's /Tabs states nothing about
    // this page. `page_uses_structure_tab_order` DOES walk the chain,
    // for a different purpose and deliberately over-warning; see its
    // docs, and do not make this agree with it.
    let stated = PageTabs::from_entry(page.get(b"Tabs"));

    let entries: Vec<Object> = match page.get(b"Annots") {
        None => Vec::new(),
        Some(Object::Array(arr)) => arr.clone(),
        Some(Object::Reference(array_id)) => match this.value(*array_id) {
            Some(Object::Array(arr)) => arr.clone(),
            // A dangling reference resolves to null (§7.3.10): no
            // annotations, not a malformed array.
            None | Some(Object::Null) => Vec::new(),
            Some(_) => return Err(EditError::AnnotsNotAnArray { page: page_id }),
        },
        Some(_) => return Err(EditError::AnnotsNotAnArray { page: page_id }),
    };
    // A dictionary written directly into the array is legal (Table 164)
    // and rare. It is a real annotation a reader tabs to, with no
    // identity to name it by, so it is disclosed rather than quietly
    // dropped from the count.
    let all: Vec<ObjId> = entries.iter().filter_map(Object::as_reference).collect();
    let pinned = entries.len() - all.len();

    // Four kinds of annotation a reader does not tab to (§12.5.3, and
    // see `TabExclusion` for which of the four the standard says so
    // about and which are pdfcer reading it). They are removed BEFORE
    // any geometry is compared: one of them sitting between two rows
    // would otherwise decide where the rows divide, and there would be
    // nothing on screen to check that decision against.
    let mut excluded: Vec<(ObjId, TabExclusion)> = Vec::new();
    let mut array: Vec<ObjId> = Vec::with_capacity(all.len());
    for id in all {
        match this.tab_exclusion(id) {
            Some(why) => excluded.push((id, why)),
            None => array.push(id),
        }
    }

    let mut notes: Vec<String> = Vec::new();
    if pinned > 0 {
        notes.push(format!(
            "{written} of this page's {total} written straight into /Annots instead of as a reference, so there is no identity to name it by and it is missing from this sequence. A reader still tabs to it; pdfcer cannot say where.",
            written = EditSession::plural(pinned, "annotation is", "annotations are"),
            total = EditSession::plural(entries.len(), "annotation is", "annotations are")
        ));
    }

    if !excluded.is_empty() {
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
                parts.push(EditSession::plural(n, one, many));
            }
        }
        notes.push(format!(
            "{} on this page {} left out of the sequence because a reader does not tab to {}: {}. They are listed separately, and they took no part in working out the order of the rest.",
            EditSession::plural(excluded.len(), "annotation", "annotations"),
            if excluded.len() == 1 { "is" } else { "are" },
            if excluded.len() == 1 { "it" } else { "them" },
            parts.join(", "),
        ));
    }

    let (order, basis, rotate, right_to_left) = match &stated {
        PageTabs::ArrayOrder => (array, TabOrderBasis::StatedArrayOrder, 0, false),

        PageTabs::Structure => {
            notes.push(
                "This page states structure order (/Tabs /S): a reader visits its annotations in the order they appear in the document's structure tree. pdfcer does not read the structure tree, so it cannot tell you that order and is not guessing at one. An annotation that is not in the tree has no defined tab position at all under /S — the standard considered the question and handed it to the reader — so it is not \"last\", it is undefined. A page with some annotations in the tree and some outside it therefore has no fully defined order even for a reader that does walk the tree."
                    .to_owned(),
            );
            (Vec::new(), TabOrderBasis::NotDerivedStructure, 0, false)
        }

        PageTabs::Row | PageTabs::Column => {
            let row = matches!(stated, PageTabs::Row);
            let rotate = this.effective_rotate(&page, slot);
            let r2l = this.reads_right_to_left();
            let keyed = this.display_keys(&array, rotate, r2l);
            let no_rect = keyed.iter().filter(|k| k.is_none()).count();
            let ordered = EditSession::group_and_order(&keyed, row, this.tab_row_tolerance)
                .into_iter()
                .filter_map(|i| array.get(i).copied())
                .collect();
            notes.push(format!(
                "This page states {word} order (/Tabs /{letter}), so the order reported for it was computed from where the annotations sit on the page — the file does not list one. The standard does not say how {plural} are formed; pdfcer sorts on each rectangle's {corner} corner as displayed, and treats an annotation whose {edge} edge is within {tol} of the {word}'s first member as part of that {word}.",
                word = if row { "row" } else { "column" },
                letter = if row { "R" } else { "C" },
                plural = if row { "rows" } else { "columns" },
                corner = if r2l { "upper-right" } else { "upper-left" },
                edge = if row { "top" } else if r2l { "right" } else { "left" },
                tol = if (this.tab_row_tolerance - 1.0).abs() < f64::EPSILON {
                    "1 point".to_owned()
                } else {
                    format!("{} points", this.tab_row_tolerance)
                },
            ));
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
            let fixed_print = array
                .iter()
                .filter(|&&id| this.is_fixed_print_watermark(id))
                .count();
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
                    EditSession::plural(fixed_print, "watermark annotation", "watermark annotations"),
                    if fixed_print == 1 { "carries" } else { "carry" },
                ));
            }
            if no_rect > 0 {
                notes.push(format!(
                    "{} on this page {} no readable /Rect, which Table 164 requires. There is no position to order by, so they were put last.",
                    EditSession::plural(no_rect, "annotation", "annotations"),
                    if no_rect == 1 { "has" } else { "have" },
                ));
            }
            let basis = if row {
                TabOrderBasis::ComputedRowOrder
            } else {
                TabOrderBasis::ComputedColumnOrder
            };
            (ordered, basis, rotate, r2l)
        }

        PageTabs::WidgetOrder => {
            let (widgets, rest): (Vec<ObjId>, Vec<ObjId>) =
                array.iter().partition(|&&id| this.is_widget_annotation(id));
            let tail_is_row = this.widget_tab_tail == WidgetTabTail::RowOrder;
            let (rotate, r2l, tail) = if tail_is_row {
                let rotate = this.effective_rotate(&page, slot);
                let r2l = this.reads_right_to_left();
                let keyed = this.display_keys(&rest, rotate, r2l);
                let tail = EditSession::group_and_order(&keyed, true, this.tab_row_tolerance)
                    .into_iter()
                    .filter_map(|i| rest.get(i).copied())
                    .collect();
                (rotate, r2l, tail)
            } else {
                (0, false, rest)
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
            (order, TabOrderBasis::StatedWidgetOrder, rotate, r2l)
        }

        PageTabs::Absent => {
            notes.push(
                "This page states no tab order: it carries no /Tabs entry, and the standard does not say what a reader should do then — it does not acknowledge that a tab order exists at all in that case. The order reported for it is the order /Annots lists the annotations in, which is what readers tend to use. That is a convention, not something the file says."
                    .to_owned(),
            );
            (array, TabOrderBasis::ArrayOrderByConvention, 0, false)
        }
        PageTabs::Other(name) => {
            notes.push(format!(
                "This page's /Tabs entry is /{name}, which is not one of the values the standard permits (R, C and S, plus A and W from PDF 2.0). That is a defect in whatever produced the file. The order reported for it is the order /Annots lists the annotations in, which is what readers tend to use when they cannot act on a /Tabs value."
            ));
            (array, TabOrderBasis::ArrayOrderByConvention, 0, false)
        }
        _ => (array, TabOrderBasis::ArrayOrderByConvention, 0, false), // non-exhaustive
    };

    Ok(TabSequence {
        order,
        stated,
        basis,
        derived: basis.is_computed(),
        rotate,
        right_to_left,
        pinned,
        excluded,
        notes,
    })
}

/// The refusal for a `/Tabs` value `set_page_tabs` cannot write: `Other`,
/// or a variant added later (`PageTabs` is non-exhaustive across crates).
fn tabs_value_undefined(tabs: &PageTabs) -> EditError {
    let value = match tabs {
        PageTabs::Other(v) => v.clone(),
        other => format!("{other:?}"),
    };
    EditError::TabsValueUndefined { value }
}

impl PageOpsMut<'_> {
    /// Write (or remove) a page's `/Tabs` entry — the tab order the file
    /// states (ISO 32000-1 §7.7.3.3 Table 30; ISO 32000-2 Table 31 adds `A`
    /// and `W`). [`PageTabs::Absent`] removes the entry. Returns what the
    /// page stated before; an unchanged value records nothing.
    ///
    /// This is the explicit act [`EditSession::reorder_annotations`] deliberately
    /// does not perform: a reorder never writes `/Tabs`.
    ///
    /// # Refusals
    ///
    /// - `A`/`W` in a document below PDF 2.0: syntax the file's version does
    ///   not define.
    /// - A document declaring PDF/UA (XMP `pdfuaid:part`): part 1 permits
    ///   only `S`, part 2 `A`, `W` or `S` (ISO 14289-1 §7.18.3, ISO 14289-2
    ///   §8.9.3.3). `R`/`C` are refused on any page; removing the entry is
    ///   refused only on a page that has annotations, which is where the
    ///   rule applies. Detection is a byte scan of the metadata packet, as
    ///   for PDF/A; an undecodable packet counts as no claim.
    ///
    /// `/W` is legal but its tail is contested inside ISO 32000-2 (Table 31
    /// vs §12.5.1); [`PageTabs::array_order_governs`] reports `Widgets` for
    /// it so a caller can disclose that. `/Tabs` is not inheritable
    /// (§7.7.3.3), so only the page's own dictionary is written.
    ///
    /// # Errors
    ///
    /// - [`EditError::CertificationForbidsChange`].
    /// - [`EditError::PageOutOfRange`].
    /// - [`EditError::NotADictionary`] — the page object is not a dictionary.
    /// - [`EditError::TabsNeedPdf20`], [`EditError::TabsBreakPdfUa`],
    ///   [`EditError::TabsValueUndefined`].
    pub fn set_page_tabs(
        &mut self,
        page_index: usize,
        tabs: PageTabs,
    ) -> Result<PageTabs, EditError> {
        set_page_tabs(self.session, page_index, tabs)
    }
}

fn set_page_tabs(
    this: &mut EditSession,
    page_index: usize,
    tabs: PageTabs,
) -> Result<PageTabs, EditError> {
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
        return Err(EditError::DocumentEncrypted);
    }
    this.check_certification()?;
    let slots = this.page_slots()?;
    let page_id = slots
        .get(page_index)
        .ok_or(EditError::PageOutOfRange {
            index: page_index,
            count: slots.len(),
        })?
        .id;
    let Some(Object::Dict(page)) = this.value(page_id) else {
        return Err(EditError::NotADictionary {
            id: page_id,
            key: "Tabs",
        });
    };
    let page = page.clone();
    let previous = PageTabs::from_entry(page.get(b"Tabs"));

    let name: Option<&'static str> = match &tabs {
        PageTabs::Absent => None,
        PageTabs::Row => Some("R"),
        PageTabs::Column => Some("C"),
        PageTabs::Structure => Some("S"),
        PageTabs::ArrayOrder => Some("A"),
        PageTabs::WidgetOrder => Some("W"),
        other => return Err(tabs_value_undefined(other)),
    };

    if let Some(value @ ("A" | "W")) = name {
        let version = this.core.base.version();
        if version < (crate::PdfVersion { major: 2, minor: 0 }) {
            return Err(EditError::TabsNeedPdf20 {
                page: page_id,
                value,
                version,
            });
        }
    }

    if let Some(part) = pdfcer_preflight::claim::declared_pdfua_part(&this.view()) {
        let (permitted, allowed): (&'static str, &[&str]) = match part.as_deref() {
            Some("2") => ("/A, /W or /S", &["A", "W", "S"]),
            _ => ("/S", &["S"]),
        };
        let offends = match name {
            Some(n) => !allowed.contains(&n),
            None => this.page_has_annotations(&page),
        };
        if offends {
            return Err(EditError::TabsBreakPdfUa {
                page: page_id,
                value: name.map_or_else(|| "no /Tabs entry".to_owned(), |n| format!("/{n}")),
                part: part.unwrap_or_else(|| "?".to_owned()),
                permitted,
            });
        }
    }

    if previous == tabs {
        return Ok(previous);
    }
    let mut updated = page;
    match name {
        Some(n) => {
            updated.insert(Name::from(b"Tabs"), Object::Name(Name::from(n.as_bytes())));
        }
        None => {
            updated.remove(b"Tabs");
        }
    }
    this.commit(Command {
        kind: CommandKind::SetPageTabs,
        objects: vec![ObjectWrite {
            id: page_id,
            before: this.core.state.get(&page_id).cloned(),
            after: Some(Object::Dict(updated)),
        }],
        removals: Vec::new(),
        trailer: None,
    });
    Ok(previous)
}
