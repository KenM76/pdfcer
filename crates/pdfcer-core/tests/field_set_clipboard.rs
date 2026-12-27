//! Several form fields copied and pasted as one (`Pass 587.0`): one shared
//! closure, one all-or-nothing undo entry, names and radio states chosen by
//! the verb, calculations re-pointed at the copies.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use pdfcer_core::edit::{EditError, EditSession};
use pdfcer_core::formclip::{FieldClipSet, FieldCopyNaming, FieldSetPastePolicy, PasteTooltip};
use pdfcer_core::pageops::{DocumentView, InsertPosition};
use pdfcer_core::vector::ClipError;
use pdfcer_forms::forms;
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::page_tree;
use std::path::Path;

fn session(rel: &str) -> EditSession {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/forms")
        .join(rel);
    EditSession::new(Document::load(&path).expect("load fixture"))
}

fn reload(s: &EditSession) -> EditSession {
    let (bytes, _) = s.to_full_bytes(&Default::default()).expect("rewrite");
    EditSession::new(Document::from_bytes(bytes).expect("reload"))
}

fn new_fields(copy_actions: bool) -> FieldSetPastePolicy {
    named(None, FieldCopyNaming::ContinueNumber, copy_actions)
}

fn named(
    names: Option<Vec<String>>,
    naming: FieldCopyNaming,
    copy_actions: bool,
) -> FieldSetPastePolicy {
    FieldSetPastePolicy::NewFields {
        names,
        naming,
        tooltip: PasteTooltip::Declined,
        copy_value: false,
        copy_actions,
    }
}

fn field(s: &EditSession, fqn: &str) -> Option<forms::Field> {
    forms::parse_acroform(&s.graph())?
        .fields
        .into_iter()
        .find(|f| f.fully_qualified_name == fqn)
}

fn dr_fonts(s: &EditSession) -> Dict {
    let g = s.graph();
    let catalog = g.catalog_dict().unwrap();
    let acroform = g
        .resolve(catalog.get(b"AcroForm").unwrap())
        .as_dict()
        .unwrap();
    let dr = g.resolve(acroform.get(b"DR").unwrap()).as_dict().unwrap();
    g.resolve(dr.get(b"Font").unwrap())
        .as_dict()
        .unwrap()
        .clone()
}

/// The calculate script on field `id`, decoded.
fn calculate_js(s: &EditSession, id: ObjId) -> String {
    let g = s.graph();
    let Some(Object::Dict(f)) = s.value(id) else {
        panic!("field {id} missing");
    };
    let aa = g.resolve(f.get(b"AA").unwrap()).as_dict().unwrap();
    let c = g.resolve(aa.get(b"C").unwrap()).as_dict().unwrap();
    match g.resolve(c.get(b"JS").unwrap()) {
        Object::String(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        other => panic!("unexpected /JS {other:?}"),
    }
}

#[test]
fn a_set_round_trips_through_bytes_and_shares_its_closure() {
    let s = session("field-set-form.pdf");
    let set = s
        .forms()
        .copy_fields(&["Qty", "Total", "Pick", "Qty"])
        .unwrap();
    assert_eq!(set.source_names(), ["Qty", "Total", "Pick"], "deduplicated");
    assert_eq!(set.widget_count(), 4);
    let separate: usize = ["Qty", "Total", "Pick"]
        .iter()
        .map(|f| s.forms().copy_field(f).unwrap().object_count())
        .sum();
    assert!(
        set.object_count() < separate,
        "the shared /TB font travels once: {} vs {separate}",
        set.object_count()
    );

    let back = FieldClipSet::from_bytes(&set.to_bytes()).unwrap();
    assert_eq!(back, set);
    let single = s.forms().copy_field("Qty").unwrap().to_bytes();
    assert!(matches!(
        FieldClipSet::from_bytes(&single),
        Err(ClipError::NotAClip)
    ));
    let mut cut = set.to_bytes();
    cut.truncate(cut.len() - 3);
    assert!(FieldClipSet::from_bytes(&cut).is_err());
}

#[test]
fn new_fields_get_distinct_free_names_in_one_undo_entry() {
    let mut s = session("field-set-form.pdf");
    let set = s.forms().copy_fields(&["Qty", "Total", "Pick"]).unwrap();
    let depth = s.history().undo_depth();
    let out = s
        .forms_mut()
        .paste_fields(&set, 0, (200.0, 100.0), &new_fields(false))
        .unwrap();
    assert_eq!(out.names, ["Qty2", "Total2", "Pick2"]);
    assert_eq!(out.fields.len(), 3);
    assert!(out.fields.iter().all(|f| f.disclosures.is_empty()));
    assert!(out.disclosures.iter().any(|d| d.contains("\"Qty2\"")));
    let mut unique = out.disclosures.clone();
    unique.dedup();
    assert_eq!(unique.len(), out.disclosures.len(), "each sentence once");
    assert_eq!(s.history().undo_depth(), depth + 1, "one undo entry");

    let r = reload(&s);
    let qty = field(&r, "Qty2").expect("Qty2 exists");
    let total = field(&r, "Total2").expect("Total2 exists");
    let pick = field(&r, "Pick2").expect("Pick2 exists");
    assert_eq!(pick.widgets.len(), 2);
    // Layout kept: the selection's lower-left (Total at 20,200) lands on the
    // origin, and Qty stays 40pt above Total.
    let q = qty.widgets[0].rect.unwrap();
    let t = total.widgets[0].rect.unwrap();
    assert!((t.llx - 200.0).abs() < 1e-6 && (t.lly - 100.0).abs() < 1e-6);
    assert!((q.lly - t.lly - 40.0).abs() < 1e-6);

    s.history_mut().undo();
    assert!(field(&s, "Qty2").is_none() && field(&s, "Pick2").is_none());
}

#[test]
fn a_calculation_naming_a_sibling_names_the_pasted_sibling() {
    let mut s = session("field-set-form.pdf");
    let set = s.forms().copy_fields(&["Qty", "Total"]).unwrap();
    let out = s
        .forms_mut()
        .paste_fields(&set, 0, (200.0, 100.0), &new_fields(true))
        .unwrap();
    let js = calculate_js(&s, out.fields[1].field_id);
    assert!(js.contains("\"Qty2\""), "{js}");
    assert!(!js.contains("\"Qty\""), "{js}");
    assert!(out.disclosures.iter().any(|d| d.contains("calculation")));
    // The source keeps its own script.
    let original = field(&s, "Total").unwrap();
    assert!(calculate_js(&s, original.widgets[0].id).contains("\"Qty\""));
}

#[test]
fn a_calculation_naming_a_field_outside_the_batch_is_left_alone() {
    let mut s = session("field-set-form.pdf");
    let set = s.forms().copy_fields(&["Total"]).unwrap();
    let out = s
        .forms_mut()
        .paste_fields(&set, 0, (200.0, 100.0), &new_fields(true))
        .unwrap();
    assert!(calculate_js(&s, out.fields[0].field_id).contains("\"Qty\""));
}

#[test]
fn two_radio_members_pasted_as_widgets_get_distinct_states() {
    let mut s = session("field-set-form.pdf");
    let set = s.forms().copy_fields(&["Pick"]).unwrap();
    let depth = s.history().undo_depth();
    let out = s
        .forms_mut()
        .paste_fields(
            &set,
            0,
            (200.0, 240.0),
            &FieldSetPastePolicy::AdditionalWidgets,
        )
        .unwrap();
    assert_eq!(s.history().undo_depth(), depth + 1);
    let states: Vec<_> = out
        .fields
        .iter()
        .map(|f| f.radio_on_state.clone().unwrap())
        .collect();
    assert_eq!(states.len(), 2);
    assert_ne!(states[0], states[1]);
    assert!(
        !out.disclosures.iter().any(|d| d.contains("ONE was added")),
        "every widget was added: {:?}",
        out.disclosures
    );

    let r = reload(&s);
    let widgets = field(&r, "Pick").unwrap().widgets;
    assert_eq!(widgets.len(), 4);
    let mut on: Vec<_> = widgets.iter().flat_map(|w| w.on_states.clone()).collect();
    let n = on.len();
    on.sort();
    on.dedup();
    assert_eq!(on.len(), n, "every member's on-state is distinct: {on:?}");
}

#[test]
fn a_refusal_mid_batch_writes_nothing() {
    let source = session("field-set-form.pdf");
    let mut s = session("rival-font-form.pdf");
    // Qty exists here, Total does not: the first step succeeds, the second
    // refuses.
    let qty = source.forms().copy_fields(&["Qty"]).unwrap();
    s.forms_mut()
        .paste_fields(&qty, 0, (20.0, 20.0), &new_fields(false))
        .unwrap();
    let depth = s.history().undo_depth();
    let both = source.forms().copy_fields(&["Qty", "Total"]).unwrap();
    let err = s
        .forms_mut()
        .paste_fields(
            &both,
            0,
            (20.0, 60.0),
            &FieldSetPastePolicy::AdditionalWidgets,
        )
        .unwrap_err();
    assert!(matches!(err, EditError::FieldNotFound { ref name } if name == "Total"));
    assert_eq!(s.history().undo_depth(), depth, "undo depth unchanged");
    assert_eq!(field(&s, "Qty").unwrap().widgets.len(), 1);
}

#[test]
fn a_font_two_fields_share_is_installed_once() {
    let source = session("field-set-form.pdf");
    let mut s = session("rival-font-form.pdf");
    let before = dr_fonts(&s).len();
    let set = source.forms().copy_fields(&["Qty", "Total"]).unwrap();
    s.forms_mut()
        .paste_fields(&set, 0, (20.0, 20.0), &new_fields(false))
        .unwrap();

    let r = reload(&s);
    let fonts = dr_fonts(&r);
    assert_eq!(fonts.len(), before + 1, "one new /DR font: {fonts:?}");
    // The destination's own /TB (Courier) is not the carried Helvetica-Bold,
    // so the copy is installed under a free name both fields' /DA use.
    let qty = field(&r, "Qty").unwrap().default_appearance.unwrap();
    let total = field(&r, "Total").unwrap().default_appearance.unwrap();
    assert_eq!(qty, total);
    assert!(
        !qty.starts_with(b"/TB "),
        "{}",
        String::from_utf8_lossy(&qty)
    );
}

#[test]
fn a_taken_name_continues_its_number_or_takes_an_underscore() {
    let taken: std::collections::BTreeSet<String> =
        ["Text1", "Text2", "Rev2000", "Item09", "Drawn By"]
            .into_iter()
            .map(String::from)
            .collect();
    let next = |base| FieldCopyNaming::ContinueNumber.free_name(base, &taken);
    assert_eq!(next("Text1"), "Text3", "Text2 is taken too");
    assert_eq!(next("Rev2000"), "Rev2001");
    assert_eq!(next("Item09"), "Item10");
    assert_eq!(next("Drawn By"), "Drawn By2");
    assert_eq!(
        FieldCopyNaming::Underscore.free_name("Text1", &taken),
        "Text1_2"
    );
    let huge = "N99999999999999999999999";
    assert_eq!(
        next(huge),
        format!("{huge}2"),
        "a number past u64 is appended to"
    );
}

#[test]
fn underscore_naming_is_still_offered() {
    let mut s = session("field-set-form.pdf");
    let set = s.forms().copy_fields(&["Qty", "Total"]).unwrap();
    let policy = named(None, FieldCopyNaming::Underscore, false);
    let out = s
        .forms_mut()
        .paste_fields(&set, 0, (200.0, 100.0), &policy)
        .unwrap();
    assert_eq!(out.names, ["Qty_2", "Total_2"]);
}

#[test]
fn given_names_are_used_and_calculations_follow_them() {
    let mut s = session("field-set-form.pdf");
    let set = s.forms().copy_fields(&["Qty", "Total"]).unwrap();
    let names = vec!["Amount".to_owned(), "Sum".to_owned()];
    let policy = named(Some(names), FieldCopyNaming::ContinueNumber, true);
    let out = s
        .forms_mut()
        .paste_fields(&set, 0, (200.0, 100.0), &policy)
        .unwrap();
    assert_eq!(out.names, ["Amount", "Sum"]);
    assert!(
        !out.disclosures
            .iter()
            .any(|d| d.contains("already a field name"))
    );
    let js = calculate_js(&s, out.fields[1].field_id);
    assert!(js.contains("\"Amount\""), "{js}");
    assert!(field(&reload(&s), "Sum").is_some());
}

#[test]
fn given_names_that_clash_or_miscount_write_nothing() {
    let mut s = session("field-set-form.pdf");
    let set = s.forms().copy_fields(&["Qty", "Total"]).unwrap();
    let depth = s.history().undo_depth();
    let try_names = |s: &mut EditSession, names: &[&str]| {
        let names = names.iter().map(|n| (*n).to_owned()).collect();
        let policy = named(Some(names), FieldCopyNaming::ContinueNumber, false);
        s.forms_mut()
            .paste_fields(&set, 0, (200.0, 100.0), &policy)
            .unwrap_err()
    };
    assert!(matches!(
        try_names(&mut s, &["A"]),
        EditError::PasteNamesCount {
            fields: 2,
            names: 1
        }
    ));
    assert!(matches!(
        try_names(&mut s, &["A", "Qty"]),
        EditError::FieldNameTaken { ref name } if name == "Qty"
    ));
    assert!(matches!(
        try_names(&mut s, &["A", "A"]),
        EditError::FieldNameTaken { ref name } if name == "A"
    ));
    assert_eq!(s.history().undo_depth(), depth);
}

/// `rel` with two blank pages appended, reloaded so the session starts clean.
fn three_pages(rel: &str) -> EditSession {
    let mut s = session(rel);
    let blank = Document::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/synthetic/minimal.pdf"),
    )
    .expect("load blank");
    let view = DocumentView::new(&blank, blank.bytes(), blank.version());
    s.page_ops_mut()
        .insert_pages(&view, &[0, 0], InsertPosition::End)
        .unwrap();
    let r = reload(&s);
    assert_eq!(page_tree::pages_in(&r.graph()).unwrap().len(), 3);
    r
}

fn page_ids(s: &EditSession) -> Vec<ObjId> {
    page_tree::pages_in(&s.graph())
        .unwrap()
        .into_iter()
        .map(|p| p.id)
        .collect()
}

/// The first widget's page and lower-left corner.
fn landed(s: &EditSession, fqn: &str) -> (Option<ObjId>, (f64, f64)) {
    let w = &field(s, fqn)
        .unwrap_or_else(|| panic!("{fqn} exists"))
        .widgets[0];
    let r = w.rect.unwrap();
    (w.page, (r.llx, r.lly))
}

/// `G340`: each member lands on its own page at its own displacement, in
/// one undo entry.
#[test]
fn each_member_lands_on_its_own_page_in_one_undo_entry() {
    let mut s = three_pages("field-set-form.pdf");
    let (_, qty_at) = landed(&s, "Qty");
    let (_, total_at) = landed(&s, "Total");
    let set = s.forms().copy_fields(&["Qty", "Total"]).unwrap();
    let depth = s.history().undo_depth();
    let out = s
        .forms_mut()
        .paste_fields_each(
            &set,
            &[(0, (10.0, -10.0)), (2, (5.0, 7.0))],
            &new_fields(false),
        )
        .unwrap();
    assert_eq!(out.names, ["Qty2", "Total2"]);
    assert_eq!(s.history().undo_depth(), depth + 1, "one undo entry");

    let r = reload(&s);
    let pages = page_ids(&r);
    let (qty_page, qty) = landed(&r, "Qty2");
    let (total_page, total) = landed(&r, "Total2");
    assert_eq!(qty_page, Some(pages[0]));
    assert_eq!(total_page, Some(pages[2]));
    assert!((qty.0 - qty_at.0 - 10.0).abs() < 1e-6 && (qty.1 - qty_at.1 + 10.0).abs() < 1e-6);
    assert!((total.0 - total_at.0 - 5.0).abs() < 1e-6 && (total.1 - total_at.1 - 7.0).abs() < 1e-6);
    s.history_mut().undo().unwrap();
    assert!(field(&s, "Qty2").is_none() && field(&s, "Total2").is_none());
}

/// The font both members use is installed once though they land on
/// different pages.
#[test]
fn a_shared_font_is_installed_once_across_pages() {
    let source = session("field-set-form.pdf");
    let mut s = three_pages("rival-font-form.pdf");
    let before = dr_fonts(&s).len();
    let set = source.forms().copy_fields(&["Qty", "Total"]).unwrap();
    let out = s
        .forms_mut()
        .paste_fields_each(
            &set,
            &[(1, (0.0, 0.0)), (2, (0.0, 0.0))],
            &new_fields(false),
        )
        .unwrap();
    let r = reload(&s);
    assert_eq!(dr_fonts(&r).len(), before + 1, "one new /DR font");
    let da = |fqn: &str| field(&r, fqn).unwrap().default_appearance.unwrap();
    assert_eq!(da(&out.names[0]), da(&out.names[1]));
}

/// A page out of range for the last member writes nothing; a placement
/// list of the wrong length is refused.
#[test]
fn a_bad_placement_writes_nothing() {
    let mut s = three_pages("field-set-form.pdf");
    let set = s.forms().copy_fields(&["Qty", "Total"]).unwrap();
    let depth = s.history().undo_depth();
    let err = s
        .forms_mut()
        .paste_fields_each(
            &set,
            &[(0, (10.0, 0.0)), (3, (0.0, 0.0))],
            &new_fields(false),
        )
        .unwrap_err();
    assert!(matches!(err, EditError::PageOutOfRange { .. }), "{err:?}");
    assert!(
        field(&s, "Qty2").is_none(),
        "the first member was rolled back"
    );
    let err = s
        .forms_mut()
        .paste_fields_each(&set, &[(0, (0.0, 0.0))], &new_fields(false))
        .unwrap_err();
    assert!(matches!(
        err,
        EditError::PastePlacementsCount {
            fields: 2,
            placements: 1
        }
    ));
    assert_eq!(s.history().undo_depth(), depth);
}

/// Under `AdditionalWidgets` every widget of a member takes its placement.
#[test]
fn additional_widgets_follow_their_members_page() {
    let mut s = three_pages("field-set-form.pdf");
    let set = s.forms().copy_fields(&["Qty", "Pick"]).unwrap();
    s.forms_mut()
        .paste_fields_each(
            &set,
            &[(1, (0.0, 0.0)), (2, (0.0, 0.0))],
            &FieldSetPastePolicy::AdditionalWidgets,
        )
        .unwrap();
    let r = reload(&s);
    let pages = page_ids(&r);
    let on = |fqn: &str| -> Vec<Option<ObjId>> {
        field(&r, fqn)
            .unwrap()
            .widgets
            .iter()
            .map(|w| w.page)
            .collect()
    };
    assert_eq!(on("Qty"), [Some(pages[0]), Some(pages[1])]);
    let pick = on("Pick");
    assert_eq!(pick.len(), 4);
    assert_eq!(pick.iter().filter(|p| **p == Some(pages[2])).count(), 2);
}
