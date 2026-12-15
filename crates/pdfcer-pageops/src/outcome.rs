//! What a page insert or a document merge did: the counts and disclosures an
//! operator reads afterwards ([`InsertOutcome`], [`MergeOutcome`]).
//!
//! The edit-session verbs that fill them run in `pdfcer-core`.

use std::collections::BTreeMap;

use pdfcer_model::object::ObjId;
use pdfcer_model::view::DocumentView;

use crate::separation::SeparationImpact;

/// What [`PageOpsMut::insert_pages`] brought across, and what it could not
/// claim.
///
/// # Why this is a struct and not a page count
///
/// Because the page count was never the whole answer, and a bare `usize`
/// made the rest of it invisible. `insert_pages` copies everything reachable
/// from a page, and a page's `/Annots` reaches its **widget annotations** —
/// but a form **field** is document-level, in `/AcroForm` `/Fields`, and is
/// not reachable from any page. So the two halves of a form field separate.
///
/// Reported by the `pdfcer-gui` session on 2026-08-18, measured on their side:
///
/// ```text
/// SOURCE  fields=Some(12)
/// TARGET  fields=None   annots=13   widgets=13
/// ```
///
/// **The result is not "the form fields did not come across".** It is
/// **boxes that draw exactly like form fields, that an operator will click
/// on, and that nothing can fill, because no field claims them.** That is
/// worse than absence, and worse in a way this project already has a name
/// for: a visible control that is silently inert.
///
/// They shipped a disclosure derived from a chat reply of mine that said
/// only "the field tree does not come across", and it named the wrong
/// failure — so an operator meeting it goes looking for missing fields
/// rather than at the inert ones in front of them. *A disclosure that names
/// the wrong failure is worse than none, because it is believed.*
///
/// Following [`DeleteOutcome`]'s shape: the verb that can surprise you
/// returns what happened, not just how much.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InsertOutcome {
    /// How many pages arrived.
    pub pages_inserted: usize,
    /// Widget annotations that arrived **without the field that owns them**:
    /// widgets of a field split across inserted and non-inserted pages
    /// ([`Self::fields_split`]), of a field not listed in the source's
    /// `/AcroForm /Fields`, or on a page named twice (the repeat copy).
    ///
    /// Non-zero means the inserted pages carry controls that draw like form
    /// fields and cannot be filled. A shell should say so **specifically** —
    /// naming the count — rather than warning unconditionally that "form
    /// fields may not have come across", which is both vaguer and wrong.
    pub orphaned_widgets: usize,
    /// How many of [`Self::orphaned_widgets`] have no `/T` of their own, and
    /// so lost **every trace** of the field they belonged to.
    ///
    /// The two kinds are different situations for an operator. An orphan
    /// with its own `/T` is a *merged field-widget* carrying its `/FT`,
    /// `/V` and `/DA`; [`EditSession::adopt_widget`] registers it
    /// losslessly — a chore. A bare kid (one widget of a radio group, say)
    /// had its name, type and value only in the parent field, which did not
    /// come; the only copy is in the source file — a decision. A disclosure
    /// built on `orphaned_widgets` alone states the chore and omits the
    /// decision.
    pub orphaned_widgets_unrecoverable: usize,
    /// Terminal form fields (the fillable ones, not top-level roots) carried
    /// into this document's `/AcroForm` because every widget they own
    /// arrived on an inserted page.
    ///
    /// A carried field arrives fillable: its widgets are re-parented to it
    /// and its ancestors come too (pruned to the carried kids), so inherited
    /// `/FT`, `/Ff`, `/V`, `/DV`, `/DA` and `/Q` resolve (§12.7.3.2). Its
    /// widgets are not counted in [`Self::orphaned_widgets`].
    pub fields_carried: usize,
    /// How many carried **top-level** fields were renamed because their name
    /// was already taken here (`Address` → `Address_2`, §12.7.3.1). Same
    /// reasoning as [`MergeOutcome::fields_renamed`]: a script or FDF keyed
    /// on the old name no longer matches, which is better than two fields
    /// sharing one name and filling together.
    pub fields_renamed: usize,
    /// Terminal fields NOT carried because their widgets are split between
    /// inserted and non-inserted pages. Their arrived widgets stay in
    /// [`Self::orphaned_widgets`]; carrying half a field would fracture it.
    pub fields_split: usize,
    /// Whether this document had no `/AcroForm` and the carry created one.
    pub acroform_created: bool,
    /// Whether the SOURCE carried a document outline (§12.3.3) whose
    /// bookmarks did **not** come across with the pages.
    ///
    /// Pure symmetry with [`Self::source_page_labels_dropped`], and requested
    /// for the same reason that one was: `pdfcer-gui`'s insert disclosure said
    /// *"Bookmarks and page labels from that file did not come across"*
    /// **unconditionally**, on every insert. On a CAD drawing with neither,
    /// that is a paragraph about two things that never existed — which is how
    /// an operator learns to stop reading the sentence. The clause was
    /// unconditional only because nothing reported the fact.
    ///
    /// `/Outlines` is a catalog entry, so it is not reachable from any page
    /// and the copy never sees it. The bookmarks are not lost in transit;
    /// they were never in the set of objects being copied. That is why this
    /// is a disclosure rather than a bug. `Self::insert_pages_with_options`
    /// carries the bookmarks aimed at the inserted pages; this is `true`
    /// only when the source has an outline and none of it arrived.
    pub source_outline_dropped: bool,
    /// Bookmarks written by [`crate::InsertedOutline::Append`] or
    /// [`crate::InsertedOutline::UnderParent`] (the heading
    /// included); `0` under the default `Drop`.
    pub outline_items_carried: usize,
    /// Named destinations carried by
    /// [`crate::InsertOptions::named_destinations`].
    pub dests_carried: usize,
    /// How many of [`Self::dests_carried`] were suffixed because the key was
    /// already defined here (`chap1` -> `chap1_2`).
    pub dests_renamed: usize,
    /// Whether the SOURCE carried a `/PageLabels` number tree (§12.4.2)
    /// whose labels did **not** come across: set only under
    /// [`crate::InsertedPageLabels::ContinueRange`]. The default
    /// policy gives each inserted page the label it showed in its source.
    ///
    /// # pdfcer deliberately does NOT match Acrobat here
    ///
    /// `Acrobat_Features/core_ops__page_labels_and_bates_interaction.md`
    /// (three independent Adobe Community threads) establishes that Acrobat
    /// overwrites every inserted page with a static copy of the label on
    /// the target page immediately *preceding* the insertion point, and
    /// leaves the target's later ranges describing the wrong pages: a
    /// twelve-page chapter `10-1`…`10-12` inserted after `9-45` came out
    /// with all twelve pages showing `9-45`. That is a wrong label on every
    /// inserted page, and the threads are complaints about it. Parity with
    /// Acrobat is a floor, not a target; decision 072 records the
    /// divergence.
    ///
    /// Carrying labels onto a subset is safe here because they are computed
    /// per page ([`pdfcer_pagemarks::page_labels`]): each inserted page gets a range
    /// whose `/St` is the number it showed, rather than the source's ranges
    /// re-keyed onto positions they never described.
    pub source_page_labels_dropped: bool,
    /// Always `false`: the target's `/PageLabels` ranges are re-keyed past
    /// the inserted pages, so every target page keeps the label it showed.
    pub page_labels_stale: bool,
    /// Ranges in the `/PageLabels` tree this insert wrote; `0` when it
    /// wrote none (neither document has a tree, or
    /// [`crate::InsertedPageLabels::ContinueRange`] with no target
    /// tree).
    pub page_label_ranges: usize,
    /// References to source pages that were not inserted — a link to one of
    /// them, say. The reference is dropped (a link loses its destination)
    /// rather than followed: following it copied the page as an unreachable
    /// phantom.
    pub links_to_pages_left_behind: usize,
    /// Links whose structure-element target (ISO 32000-2 §12.3.2.3) was
    /// re-pointed at the page that element marks, because the source's tags
    /// do not come across.
    pub structure_links_to_pages: usize,
    /// Of [`Self::structure_links_to_pages`], the ones whose element marks
    /// no page: they now go to the source's first page.
    pub structure_links_to_first_page: usize,
    /// Whether the source was tagged (`/StructTreeRoot`). Its tags do not
    /// come across: the copied pages arrive untagged, their
    /// `/StructParents` dropped so they cannot name an element of this
    /// document's own structure tree.
    pub source_tags_dropped: bool,
    /// ce dimensions on the inserted pages that arrived as plain line
    /// annotations, keeping their look and following no group: their
    /// sidecar record could not be brought across. A shell says so, naming
    /// the count.
    pub ce_dimensions_as_lines: usize,
    /// ce dimensions that arrived with their sidecar record, so they are
    /// still ce dimensions here and follow a dimension group.
    pub ce_dimensions_carried: usize,
    /// Source dimension groups that arrived as groups of their own,
    /// renamed ones included, and the source's default group when this
    /// document had no ce dimension groups and adopted it.
    pub ce_dimension_groups_carried: usize,
    /// Source dimension groups that joined a group already here: same name
    /// and the same scale, number format, drafting standard and style.
    pub ce_dimension_groups_matched: usize,
    /// Of [`Self::ce_dimension_groups_carried`], those whose name was taken
    /// here by a group of other settings, and so carry a ` (2)`-style
    /// suffix. A shell says so.
    pub ce_dimension_groups_renamed: usize,
    /// Anchors of arriving ce dimensions whose target ce dimension did not
    /// arrive: cleared, with the points left where they were last solved.
    /// A shell says so.
    pub ce_dimension_anchors_detached: usize,
    /// Whether [`Self::ce_dimensions_as_lines`] is not zero because the
    /// source's sidecar, or this document's, was written by a newer pdfcer
    /// than this build reads.
    pub ce_dimension_sidecar_newer: bool,
    /// Preseparated sets (ISO 32000-2 §14.11.4) the insert split: an
    /// inserted plate whose sibling plates were not inserted with it, and
    /// what the [`crate::InsertOptions::separations`] policy did to
    /// it. A page inserted twice counts its repeat, whose set names only
    /// that copy. Empty when no inserted page was a plate of a partial set.
    pub separations: SeparationImpact,
}

/// How many of `source`'s ce dimensions `mapping` copied.
#[doc(hidden)]
pub fn ce_dimensions_copied(source: &DocumentView<'_>, mapping: &BTreeMap<ObjId, ObjId>) -> usize {
    crate::dimension_carry::record_annots(source)
        .iter()
        .filter(|id| mapping.contains_key(id))
        .count()
}

/// What [`PageOpsMut::merge_document`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MergeOutcome {
    /// ce dimensions that arrived as plain line annotations, keeping their
    /// look and following no group: their sidecar record could not be
    /// brought across. A shell says so, naming the count.
    pub ce_dimensions_as_lines: usize,
    /// ce dimensions that arrived with their sidecar record, so they are
    /// still ce dimensions here and follow a dimension group.
    pub ce_dimensions_carried: usize,
    /// Source dimension groups that arrived as groups of their own,
    /// renamed ones included, and the source's default group when this
    /// document had no ce dimension groups and adopted it.
    pub ce_dimension_groups_carried: usize,
    /// Source dimension groups that joined a group already here: same name
    /// and the same scale, number format, drafting standard and style.
    pub ce_dimension_groups_matched: usize,
    /// Of [`Self::ce_dimension_groups_carried`], those whose name was taken
    /// here by a group of other settings, and so carry a ` (2)`-style
    /// suffix. A shell says so.
    pub ce_dimension_groups_renamed: usize,
    /// Anchors of arriving ce dimensions whose target ce dimension did not
    /// arrive: cleared, with the points left where they were last solved.
    /// A shell says so.
    pub ce_dimension_anchors_detached: usize,
    /// Whether [`Self::ce_dimensions_as_lines`] is not zero because the
    /// source's sidecar, or this document's, was written by a newer pdfcer
    /// than this build reads.
    pub ce_dimension_sidecar_newer: bool,
    /// Pages brought across. Every page of the source, by definition.
    pub pages_merged: usize,
    /// Top-level form fields carried into this document's `/AcroForm`.
    ///
    /// Unlike [`InsertOutcome::orphaned_widgets`], a merged field arrives
    /// **fillable** — its widgets are re-parented to it, so `/FT`, `/Ff`,
    /// `/V` and `/DA` inherit (§12.7.3.2). That is the whole point of the
    /// verb, and the number to show an operator.
    pub fields_merged: usize,
    /// How many of those were **renamed** because their name was already
    /// taken in this document (§12.7.3.1).
    ///
    /// Worth disclosing rather than counting silently: the operator now has
    /// a field whose name is not the one the source document showed them,
    /// and any script, FDF or calculation keyed on the old name no longer
    /// matches it. Renaming is still better than the alternative — two
    /// fields sharing a fully qualified name are ONE field, and filling
    /// either fills both.
    pub fields_renamed: usize,
    /// Whether this document had no `/AcroForm` and the merge created one.
    pub acroform_created: bool,
    /// Named destinations (§12.3.2.3) carried from the source.
    pub named_destinations_carried: usize,
    /// How many of those were **renamed** because the key was already
    /// defined here.
    ///
    /// Worth surfacing for the same reason as `fields_renamed`, and one more:
    /// pdfcer rewrites the *carried* bookmarks to the new keys, but **cannot
    /// rewrite a link in the source document it did not copy** — and it
    /// copies only what pages reach. An outside reference to the old key,
    /// from a `/GoToR` in a third file, now resolves to this document's own
    /// destination rather than the source's.
    pub named_destinations_renamed: usize,
    /// Outline items (bookmarks) carried from the source, at every level.
    ///
    /// The source's top-level bookmarks are appended after this document's,
    /// as siblings. pdfcer does **not** invent a "merged document" heading to
    /// nest them under: that heading would be a bookmark pdfcer authored,
    /// appearing beside bookmarks the documents' authors wrote.
    pub outline_items_carried: usize,
    /// Label ranges (§12.4.2) in the `/PageLabels` tree the merge wrote;
    /// `0` when neither document had one and none was written.
    ///
    /// Every page keeps the label it displayed in its own document: the
    /// source's ranges are offset to where its pages landed, and when the
    /// merge splits one of this document's ranges, the pages after the
    /// inserted block resume at the number they showed before. A document
    /// without a tree counts as decimal from 1. This deliberately differs
    /// from relabelling the inserted pages to continue this document's
    /// numbering — that would change labels neither author wrote.
    pub page_label_ranges: usize,
    /// Optional content groups (layers, §8.11) carried from the source and
    /// registered in this document's `/OCProperties /OCGs`.
    ///
    /// Each arrives as its own layer even when this document already has one
    /// of the same name: a layer's identity is its object, not its `/Name`,
    /// and folding two same-named layers together would make one toggle hide
    /// content from both documents.
    pub layers_merged: usize,
    /// Alternate optional content configurations (`/OCProperties /Configs`)
    /// in the source that were **not** carried.
    ///
    /// Only the source's default configuration (`/D`) is merged — its
    /// visibility, presentation order, radio-button groups, locks and
    /// automatic-state rules. An alternate configuration names only the
    /// source's layers, so applying it here would leave every layer of this
    /// document at whatever state it happened to be in. Always `0` when this
    /// document had no `/OCProperties`: the source's is then carried whole.
    pub layer_configs_dropped: usize,
    /// Links whose structure-element target (ISO 32000-2 §12.3.2.3) was
    /// re-pointed at the page that element marks, because the source's tags
    /// do not come across.
    pub structure_links_to_pages: usize,
    /// Of [`Self::structure_links_to_pages`], the ones whose element marks
    /// no page: they now go to the source's first page.
    pub structure_links_to_first_page: usize,
    /// Whether the source was tagged (`/StructTreeRoot`). Its tags do not
    /// come across: the copied pages arrive untagged, their
    /// `/StructParents` dropped so they cannot name an element of this
    /// document's own structure tree.
    pub source_tags_dropped: bool,
}
