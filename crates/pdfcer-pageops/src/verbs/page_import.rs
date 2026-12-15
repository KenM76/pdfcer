//! The page-import verbs over a session host: merge a whole document in, or
//! insert chosen pages, each as one undoable command. The caller ends the
//! import by clearing the host's guard.

use std::collections::BTreeMap;

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::page_tree;
use pdfcer_model::view::DocumentView;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::{SessionCore, encryption_forbids};

use super::dimension_merge::{carry_ce_dimensions, staged_writes};
use super::import::{PageImportHost, page_import_report, page_import_separations};
use super::outline_carry::{carry_inserted_outline, catalog_has};
use super::splice::{
    InsertLabelSpan, PageSplice, copy_and_splice, insert_page_labels, merge_page_labels,
};
use super::{
    PageEditError, carry_inserted_fields, check_certification, commit_writes, import_outline_items,
    merge_acroform, merge_named_destinations, merge_optional_content,
};
use crate::outcome::{InsertOutcome, MergeOutcome};
use crate::separation::SeparationPolicy;
use crate::{InsertOptions, InsertPosition, InsertedPageLabels};
use pdfcer_annot::verbs::outline::append_outline_items;
use pdfcer_forms::verbs::insert_fields::count_orphans;

/// Refuse an import into an encrypted document that withholds assembly, or a
/// certified one.
fn check_import_allowed(core: &SessionCore) -> Result<(), PageEditError> {
    if encryption_forbids(&core.base, &[PermissionBit::Assemble]) {
        return Err(PageEditError::DocumentEncrypted);
    }
    check_certification(core)
}

/// Commit the staged page-import writes as one undo entry.
fn commit_import<H: PageImportHost + ?Sized>(
    host: &mut H,
    kind: CommandKind,
    scratch: BTreeMap<ObjId, Object>,
) {
    let objects = staged_writes(host.core(), scratch);
    commit_writes(host, kind, objects);
}

/// Merge every page of `source` and its document-level structures (form,
/// named destinations, outline, page labels, layers, ce dimensions) in at
/// `position`, as one command.
///
/// # Errors
///
/// [`PageEditError::DocumentEncrypted`],
/// [`PageEditError::CertificationForbidsChange`], [`PageEditError::PageTree`],
/// [`PageEditError::ObjectNumbersExhausted`] and what the carries raise.
pub fn merge_document<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    position: InsertPosition,
) -> Result<MergeOutcome, PageEditError> {
    check_import_allowed(host.core())?;

    let source_count = page_tree::page_slots(source.graph())?.len();
    if source_count == 0 {
        return Ok(MergeOutcome::default());
    }
    let all: Vec<usize> = (0..source_count).collect();
    let target_count = page_tree::page_slots(host.core())?.len();
    let at = position.slot(target_count);

    let Some(PageSplice {
        mut scratch,
        mut mapping,
        new_page_ids,
        ..
    }) = copy_and_splice(host, source, &all, position, SeparationPolicy::default())?
    else {
        return Ok(MergeOutcome::default());
    };
    let pages_merged = new_page_ids.len();

    let form = merge_acroform(host, source, &mut mapping, &mut scratch)?;
    // Destinations BEFORE outlines: only the rename map they return can
    // rewrite a bookmark whose destination key had to be suffixed.
    let dests = merge_named_destinations(host, source, &mut mapping, &mut scratch)?;
    let (new_top, outline_items) =
        import_outline_items(host, source, &dests.renames, &mut mapping, &mut scratch)?;
    append_outline_items(host.core_mut(), &new_top, &mut scratch)?;
    let page_label_ranges = merge_page_labels(
        host.core(),
        source,
        target_count,
        source_count,
        at,
        &mut scratch,
    );
    let layers = merge_optional_content(host, source, &mut mapping, &mut scratch)?;
    let dims = carry_ce_dimensions(host.core(), source, &mapping, &mut scratch);
    let (guard, source_tags_dropped) = page_import_report(host, source);
    commit_import(
        host,
        CommandKind::MergeDocument {
            count: pages_merged,
        },
        scratch,
    );
    let mut out = MergeOutcome {
        pages_merged,
        fields_merged: form.merged,
        fields_renamed: form.renamed,
        acroform_created: form.created,
        named_destinations_carried: dests.carried,
        named_destinations_renamed: dests.renamed,
        outline_items_carried: outline_items,
        page_label_ranges,
        layers_merged: layers.layers,
        layer_configs_dropped: layers.configs_dropped,
        structure_links_to_pages: guard.structure_links_to_pages,
        structure_links_to_first_page: guard.structure_links_to_first_page,
        source_tags_dropped,
        ..Default::default()
    };
    dims.fill_merge(&mut out);
    Ok(out)
}

/// Insert `source_pages` of `source` at `position` with the carries `opts`
/// asks for, as one command.
///
/// # Errors
///
/// [`PageEditError::DocumentEncrypted`],
/// [`PageEditError::CertificationForbidsChange`],
/// [`PageEditError::PageOutOfRange`] and what the copy and carries raise.
pub fn insert_pages<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    source_pages: &[usize],
    position: InsertPosition,
    opts: &InsertOptions,
) -> Result<InsertOutcome, PageEditError> {
    check_import_allowed(host.core())?;
    let target_count = page_tree::page_slots(host.core())?.len();
    let at = position.slot(target_count);
    let Some(PageSplice {
        mut scratch,
        mut mapping,
        source_slots,
        new_page_ids,
    }) = copy_and_splice(host, source, source_pages, position, opts.separations)?
    else {
        return Ok(InsertOutcome::default());
    };
    let added = new_page_ids.len();

    // After the page copy, so `mapping` already holds the widgets and a
    // field's `/Kids` resolve to them rather than to duplicates.
    let carry = carry_inserted_fields(host, source, &mut mapping, &mut scratch)?;
    let (orphaned_widgets, orphaned_widgets_unrecoverable) =
        count_orphans(&new_page_ids, &carry.claimed, &scratch);

    let outline = carry_inserted_outline(
        host,
        source,
        opts,
        &new_page_ids,
        &mut mapping,
        &mut scratch,
    )?;
    let source_outline_dropped = outline.from_source == 0 && catalog_has(source, b"Outlines");
    let source_page_labels_dropped =
        opts.labels == InsertedPageLabels::ContinueRange && catalog_has(source, b"PageLabels");
    let page_label_ranges = insert_page_labels(
        host.core(),
        source,
        InsertLabelSpan {
            source_pages,
            source_count: source_slots.len(),
            target_count,
            at,
        },
        opts.labels,
        &mut scratch,
    );

    let dims = carry_ce_dimensions(host.core(), source, &mapping, &mut scratch);
    let (guard, source_tags_dropped) = page_import_report(host, source);
    commit_import(host, CommandKind::InsertPages { count: added }, scratch);
    let mut out = InsertOutcome {
        pages_inserted: added,
        orphaned_widgets,
        orphaned_widgets_unrecoverable,
        fields_carried: carry.carried,
        fields_renamed: carry.renamed,
        fields_split: carry.split,
        acroform_created: carry.created,
        source_outline_dropped,
        outline_items_carried: outline.items,
        dests_carried: outline.dests,
        dests_renamed: outline.dests_renamed,
        source_page_labels_dropped,
        page_labels_stale: false,
        page_label_ranges,
        links_to_pages_left_behind: guard.links_to_pages_left_behind,
        structure_links_to_pages: guard.structure_links_to_pages,
        structure_links_to_first_page: guard.structure_links_to_first_page,
        source_tags_dropped,
        separations: page_import_separations(host),
        ..Default::default()
    };
    dims.fill_insert(&mut out);
    Ok(out)
}
