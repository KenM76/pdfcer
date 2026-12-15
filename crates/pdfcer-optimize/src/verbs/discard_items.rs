//! Planning the user-data half of an optimize discard (Pass 616.3): which
//! inventory items go and what each removal discloses.

use pdfcer_attach::doc_metadata::{MetadataItem, MetadataKind, metadata_inventory};
use pdfcer_session::session::SessionCore;
use pdfcer_session::signature_status::census;

use crate::DiscardOptions;

/// Every inventory item of a kind `options` discards, with the
/// disclosures the removal will need.
pub fn plan_discard(
    core: &SessionCore,
    options: DiscardOptions,
    notes: &mut Vec<String>,
) -> Vec<MetadataItem> {
    if options.is_none() {
        return Vec::new();
    }
    if census(core).forbids_structural_change() {
        notes
            .push("a certification signature forbids deletions; no user data was discarded".into());
        return Vec::new();
    }
    let inventory = metadata_inventory(&core.view(), core.base.bytes());
    if inventory.truncated {
        notes.push(
            "the metadata inventory was cut short; only the items listed are discarded".into(),
        );
    }
    let items: Vec<MetadataItem> = inventory
        .items
        .into_iter()
        .filter(|i| options.contains(i.kind))
        .collect();
    let has = |kind| items.iter().any(|i| i.kind == kind);
    if has(MetadataKind::FormData) {
        notes.push(
            "form fields go back to their default values; signature and read-only fields are kept"
                .into(),
        );
    }
    if has(MetadataKind::DocumentId) {
        notes.push("a fresh file identifier is written in place of the old one".into());
    }
    items
}
