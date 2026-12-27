//! `EditSession::unembed_preview` / `unembed_fonts` over real fixtures; the session-free
//! unit tests live beside `pdfcer_fontsub::font_unembed`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)] // tests

use crate::edit::EditSession;
use pdfcer_fonts::fontinfo::{ProgramKey, Removability, RemovabilityUnknown};
use pdfcer_fontsub::font_unembed::*;
use pdfcer_model::document::Document;
use pdfcer_model::object::{Name, Object};

use super::font_embed_missing_tests::session;

/// A plain removable subset: one target, the tag stripped, the program
/// freed. The baseline every other test is a deviation from.
#[test]
fn a_removable_subset_is_a_target_and_is_renamed() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/text/subset-simple-embedded.pdf"
    ));
    let plan = s.fonts().unembed_preview(&UnembedRequest::all_removable());
    assert_eq!(plan.targets.len(), 1);
    let t = &plan.targets[0];
    assert_eq!(t.base_font.as_deref(), Some("SUBSET+pdfceSubsetDemo"));
    assert_eq!(t.rename.as_deref(), Some("pdfceSubsetDemo"));
    assert_eq!(t.program_key, ProgramKey::FontFile2);
    assert!(t.program_freed);
    assert!(t.program_shared_with.is_empty());
    assert!(plan.bytes_reclaimable() > 0);
    assert_eq!(plan.pdfa, PdfaClaim::None);
}

/// The core half of `--keep-subset-tag`: the same plan with the name
/// left exactly as the file spells it.
#[test]
fn keeping_the_subset_tag_leaves_the_name_alone() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/text/subset-simple-embedded.pdf"
    ));
    let plan = s
        .fonts()
        .unembed_preview(&UnembedRequest::all_removable().keeping_subset_tag());
    assert_eq!(plan.targets.len(), 1);
    assert_eq!(plan.targets[0].rename, None);
    assert!(!plan.renames_any());
}

/// The whole reason this Pass diverges from Acrobat. A blocked font is
/// NAMED, with the same reason sentence the report shows — never merely
/// absent from the list.
#[test]
fn a_blocked_font_is_named_with_its_reason() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/text/cidfonttype2-nocmap-embedded.pdf"
    ));
    let plan = s.fonts().unembed_preview(&UnembedRequest::all_removable());
    assert!(plan.targets.is_empty());
    let identity = plan
        .blocked
        .iter()
        .find(|b| b.blocker.token() == "blocked-identity")
        .expect("the Identity-H font is refused BY NAME");
    assert!(identity.base_font.is_some());
    assert_eq!(
        identity.blocker.reason(),
        Removability::BlockedIdentityEncoded { to_unicode: false }.reason(),
        "the refusal must quote the classifier, not restate it"
    );
}

/// An embedded simple font with no `/Widths` is refused by name: after
/// removal its text would take a substitute's advances (§9.6.2.1).
#[test]
fn a_simple_font_without_widths_is_refused() {
    let doc = crate::pageops::tests_support::build_pdf(&[
        (1, "<< /Type /Catalog /Pages 2 0 R >>"),
        (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
        (
            3,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] \
             /Resources << /Font << /F1 4 0 R >> >> >>",
        ),
        (
            4,
            "<< /Type /Font /Subtype /TrueType /BaseFont /pdfceNoWidths \
             /Encoding /WinAnsiEncoding /FontDescriptor 5 0 R >>",
        ),
        (
            5,
            "<< /Type /FontDescriptor /FontName /pdfceNoWidths /Flags 32 \
             /FontFile2 6 0 R >>",
        ),
        (6, "<< /Length 4 >>\nstream\nabcd\nendstream"),
    ]);
    let s = EditSession::new(doc);
    let plan = s.fonts().unembed_preview(&UnembedRequest::all_removable());
    assert!(plan.targets.is_empty());
    let refused = plan
        .blocked
        .iter()
        .find(|b| b.blocker.token() == "unknown-no-widths")
        .expect("the font is refused by name");
    assert_eq!(refused.base_font.as_deref(), Some("pdfceNoWidths"));
}

/// An embedded simple font whose `/Differences` cannot say which code each
/// name takes is kept, by name, with the classifier's reason (§9.6.6.1).
/// The same font with a well-formed array is a target.
#[test]
fn a_simple_font_with_malformed_differences_is_kept() {
    let plan_for = |differences: &str| {
        let font = format!(
            "<< /Type /Font /Subtype /TrueType /BaseFont /pdfceBadDiffs \
             /FirstChar 32 /LastChar 34 /Widths [500 500 500] \
             /Encoding << /BaseEncoding /WinAnsiEncoding /Differences {differences} >> \
             /FontDescriptor 5 0 R >>"
        );
        let doc = crate::pageops::tests_support::build_pdf(&[
            (1, "<< /Type /Catalog /Pages 2 0 R >>"),
            (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
            (
                3,
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] \
                 /Resources << /Font << /F1 4 0 R >> >> >>",
            ),
            (4, &font),
            (
                5,
                "<< /Type /FontDescriptor /FontName /pdfceBadDiffs /Flags 32 \
                 /FontFile2 6 0 R >>",
            ),
            (6, "<< /Length 4 >>\nstream\nabcd\nendstream"),
        ]);
        EditSession::new(doc)
            .fonts()
            .unembed_preview(&UnembedRequest::all_removable())
    };
    assert_eq!(plan_for("[32 /space]").targets.len(), 1);
    for shape in [
        "[256 /A]",
        "[-1 /A]",
        "[/A]",
        "[255 /A /B]",
        "[32 /space 1.5]",
        "7",
    ] {
        let plan = plan_for(shape);
        assert!(plan.targets.is_empty(), "{shape}");
        let kept = plan
            .blocked
            .iter()
            .find(|b| b.blocker.token() == "unknown-malformed-differences")
            .expect("the font is kept by name");
        assert_eq!(kept.base_font.as_deref(), Some("pdfceBadDiffs"));
        assert_eq!(
            kept.blocker.reason(),
            Removability::Unknown(RemovabilityUnknown::MalformedDifferences).reason()
        );
    }
}

/// Every verdict token gates correctly: exactly
/// one proceeds, and the rest each carry a distinct reason sentence.
///
/// A table rather than one fixture per verdict because the gate under test is
/// `Removability::is_removable`, a pure function of the verdict — a
/// document per verdict would be testing the classifier again, which
/// `fontinfo`'s own tests already do.
#[test]
fn exactly_one_verdict_proceeds() {
    let all = [
        Removability::NotEmbedded,
        Removability::Removable,
        Removability::BlockedIdentityEncoded { to_unicode: true },
        Removability::BlockedIdentityEncoded { to_unicode: false },
        Removability::BlockedType3,
        Removability::Unknown(RemovabilityUnknown::SymbolicBuiltinEncoding),
        Removability::Unknown(RemovabilityUnknown::PredefinedCMap),
        Removability::Unknown(RemovabilityUnknown::EmbeddedCMap),
        Removability::Unknown(RemovabilityUnknown::ProgramUnreadable),
        Removability::Unknown(RemovabilityUnknown::NoDescendant),
        Removability::Unknown(RemovabilityUnknown::UnknownSubtype),
        Removability::Unknown(RemovabilityUnknown::NoWidths),
        Removability::Unknown(RemovabilityUnknown::NonstandardGlyphNames),
        Removability::Unknown(RemovabilityUnknown::MalformedDifferences),
    ];
    let proceeds: Vec<_> = all.iter().filter(|v| v.is_removable()).collect();
    assert_eq!(proceeds.len(), 1);
    assert_eq!(*proceeds[0], Removability::Removable);
    for v in &all {
        if v.is_removable() {
            continue;
        }
        let blocker = UnembedBlocker::NotRemovable(v.clone());
        assert_eq!(blocker.token(), v.token());
        assert_eq!(blocker.reason(), v.reason());
        assert!(!blocker.reason().is_empty());
    }
}

/// Two descriptors, one program stream. The removable font unembeds and
/// the stream SURVIVES, because a blocked font still reaches it —
/// freeing it would blank the font pdfcer refused to touch.
#[test]
fn a_shared_program_is_not_freed() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/unembed/unembed-shared-program.pdf"
    ));
    let plan = s.fonts().unembed_preview(&UnembedRequest::all_removable());
    assert_eq!(plan.targets.len(), 1);
    let t = &plan.targets[0];
    assert_eq!(t.base_font.as_deref(), Some("AAAAAA+pdfceShared"));
    assert!(!t.program_freed, "the other font still needs the program");
    assert_eq!(t.program_shared_with.len(), 1);
    // The font IS unembedded; only the bytes stay. Claiming a saving
    // here would be claiming bytes that do not go away.
    assert_eq!(plan.bytes_reclaimable(), 0);
}

/// Two font dictionaries, one descriptor. The removable font is blocked
/// outright, because editing that descriptor would unembed a font whose
/// verdict said no.
#[test]
fn a_shared_descriptor_blocks_the_removable_font() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/unembed/unembed-shared-descriptor.pdf"
    ));
    let plan = s.fonts().unembed_preview(&UnembedRequest::all_removable());
    assert!(plan.targets.is_empty());
    let shared = plan
        .blocked
        .iter()
        .find(|b| b.blocker.token() == "descriptor-shared")
        .expect("the removable font is blocked by its shared descriptor");
    assert!(matches!(
        shared.blocker,
        UnembedBlocker::DescriptorShared { ref with } if with.len() == 1
    ));
}

/// One font object on five pages is ONE target listing five pages — not
/// five targets, and not five times the byte saving.
#[test]
fn a_font_on_many_pages_is_one_target() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/unembed/unembed-many-pages.pdf"
    ));
    let plan = s.fonts().unembed_preview(&UnembedRequest::all_removable());
    assert_eq!(plan.targets.len(), 1);
    assert_eq!(plan.targets[0].pages, vec![1, 2, 3, 4, 5]);
    assert_eq!(
        plan.bytes_reclaimable(),
        plan.targets[0].stored_bytes as u64
    );
}

/// A font reachable only from the AcroForm `/DR` has no page at all, and
/// must still be reachable by the operation.
#[test]
fn a_form_default_resource_font_unembeds() {
    let mut s = session(include_bytes!(
        "../../../../fixtures/synthetic/unembed/unembed-acroform-dr.pdf"
    ));
    let plan = s.fonts().unembed_preview(&UnembedRequest::all_removable());
    assert_eq!(plan.targets.len(), 1);
    assert!(plan.targets[0].pages.is_empty(), "no page names it");
    let done = s
        .fonts_mut()
        .unembed_fonts(&UnembedRequest::all_removable())
        .expect("unembeds");
    assert_eq!(done.targets.len(), 1);
    assert!(s.history().is_modified());
}

/// `/CharSet` and `/CIDSet` describe the program's glyph coverage, so
/// both go with it — and the `/CIDSet` STREAM is freed. Everything
/// §9.8.1 names as substitution input stays.
#[test]
fn charset_and_cidset_go_with_the_program() {
    let mut s = session(include_bytes!(
        "../../../../fixtures/synthetic/unembed/unembed-charset-cidset.pdf"
    ));
    let plan = s
        .fonts_mut()
        .unembed_fonts(&UnembedRequest::all_removable())
        .expect("unembeds");
    let t = &plan.targets[0];
    assert!(t.char_set_removed);
    assert!(t.cid_set_removed);
    assert!(t.cid_set_id.is_some());
    let descriptor_id = t.descriptor_id.expect("indirect descriptor");
    let d = s
        .value(descriptor_id)
        .and_then(Object::as_dict)
        .expect("descriptor is a dict");
    assert!(!d.contains_key(b"FontFile2"));
    assert!(!d.contains_key(b"CharSet"));
    assert!(!d.contains_key(b"CIDSet"));
    for kept in [
        b"Flags".as_slice(),
        b"FontBBox",
        b"ItalicAngle",
        b"Ascent",
        b"Descent",
        b"CapHeight",
        b"StemV",
    ] {
        assert!(d.contains_key(kept), "the descriptor keeps its metrics");
    }
    // Table 122: /FontName tracks /BaseFont, and both lose the tag.
    assert_eq!(
        d.get(b"FontName")
            .and_then(Object::as_name)
            .map(Name::as_bytes),
        Some(b"pdfceCoverage".as_slice())
    );
    let font = s
        .value(t.id)
        .and_then(Object::as_dict)
        .expect("font dict is a dict");
    assert_eq!(
        font.get(b"BaseFont")
            .and_then(Object::as_name)
            .map(Name::as_bytes),
        Some(b"pdfceCoverage".as_slice())
    );
    // The reader positions text from /Widths, so they must not move.
    assert!(font.contains_key(b"Widths"));
    assert!(font.contains_key(b"FirstChar"));
    assert!(font.contains_key(b"LastChar"));
}

/// A direct font dictionary has no identity for the overlay to write, so
/// it is blocked BY NAME rather than silently missing from both lists.
#[test]
fn a_direct_font_dictionary_is_blocked_by_name() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/unembed/unembed-direct-fontdict.pdf"
    ));
    let plan = s.fonts().unembed_preview(&UnembedRequest::all_removable());
    assert!(plan.targets.is_empty());
    assert!(
        plan.blocked
            .iter()
            .any(|b| b.blocker == UnembedBlocker::FontNotIndirect)
    );
}

/// A direct DESCRIPTOR inside an indirect font dictionary is addressable
/// — writing the font dictionary writes it — so it unembeds. The pair
/// with the test above proves the two "direct" cases are not confused.
#[test]
fn an_inline_descriptor_unembeds_through_the_font_dictionary() {
    let mut s = session(include_bytes!(
        "../../../../fixtures/synthetic/unembed/unembed-inline-descriptor.pdf"
    ));
    let plan = s
        .fonts_mut()
        .unembed_fonts(&UnembedRequest::all_removable())
        .expect("unembeds");
    assert_eq!(plan.targets.len(), 1);
    assert_eq!(plan.targets[0].descriptor_id, None);
    let font = s
        .value(plan.targets[0].id)
        .and_then(Object::as_dict)
        .expect("font dict");
    let inline = font
        .get(b"FontDescriptor")
        .and_then(Object::as_dict)
        .expect("descriptor stayed inline");
    assert!(!inline.contains_key(b"FontFile2"));
}

/// PDF/A conformance is detected and reported BEFORE anything happens —
/// and disclosed rather than refused. The core reports; the shells gate.
#[test]
fn a_pdfa_document_is_disclosed_not_refused() {
    let mut s = session(include_bytes!(
        "../../../../fixtures/synthetic/unembed/unembed-pdfa.pdf"
    ));
    let plan = s.fonts().unembed_preview(&UnembedRequest::all_removable());
    assert_eq!(
        plan.pdfa,
        PdfaClaim::Identified {
            part: Some("2".to_owned()),
            conformance: Some("B".to_owned()),
        }
    );
    assert!(plan.pdfa.breaks_conformance());
    assert!(s.fonts().unembed_refusal().is_none());
    assert!(
        s.fonts_mut()
            .unembed_fonts(&UnembedRequest::all_removable())
            .is_ok()
    );
}

/// The shortest name §9.6.4 can tag still renames, to one character.
#[test]
fn the_shortest_tagged_name_still_renames() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/unembed/unembed-shortest-subset-tag.pdf"
    ));
    let plan = s.fonts().unembed_preview(&UnembedRequest::all_removable());
    assert_eq!(plan.targets[0].rename.as_deref(), Some("X"));
}

/// Selection by name accepts BOTH spellings, and a name that matched
/// nothing is reported rather than silently doing nothing.
#[test]
fn selection_by_name_takes_either_spelling_and_reports_a_miss() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/text/subset-simple-embedded.pdf"
    ));
    for spelling in ["SUBSET+pdfceSubsetDemo", "pdfceSubsetDemo"] {
        let plan = s
            .fonts()
            .unembed_preview(&UnembedRequest::named([spelling]));
        assert_eq!(plan.targets.len(), 1, "{spelling} selects the font");
        assert!(plan.unmatched.is_empty());
    }
    let miss = s.fonts().unembed_preview(&UnembedRequest::named(["Arial"]));
    assert!(miss.targets.is_empty());
    assert_eq!(miss.unmatched, vec!["Arial".to_owned()]);
}

/// An explicit selection does NOT list every other font as refused —
/// only "everything removable" does. A font the operator did not name is
/// not a refusal, and listing it as one buries the ones that are.
#[test]
fn an_explicit_selection_does_not_report_unrelated_fonts() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/unembed/unembed-shared-program.pdf"
    ));
    let named = s
        .fonts()
        .unembed_preview(&UnembedRequest::named(["AAAAAA+pdfceShared"]));
    assert!(named.blocked.is_empty());
    let all = s.fonts().unembed_preview(&UnembedRequest::all_removable());
    assert_eq!(all.blocked.len(), 1, "AllRemovable names the other font");
}

/// Selecting a font that cannot go refuses it BY NAME through the
/// explicit path too — the caller asked, so the caller is answered.
#[test]
fn naming_a_blocked_font_refuses_it_by_name() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/unembed/unembed-shared-program.pdf"
    ));
    let plan = s
        .fonts()
        .unembed_preview(&UnembedRequest::named(["BBBBBB+pdfceShared"]));
    assert!(plan.targets.is_empty());
    assert_eq!(plan.blocked.len(), 1);
    assert_eq!(plan.blocked[0].blocker.token(), "unknown-symbolic-builtin");
}

/// "Nothing happened" and "it worked" must not share an exit path.
#[test]
fn a_plan_with_no_target_is_an_error_not_a_silent_success() {
    let mut s = session(include_bytes!(
        "../../../../fixtures/synthetic/text/cidfonttype2-nocmap-embedded.pdf"
    ));
    let err = s
        .fonts_mut()
        .unembed_fonts(&UnembedRequest::all_removable())
        .expect_err("nothing could go");
    assert!(matches!(
        err,
        crate::edit::EditError::NoFontsToUnembed { blocked } if blocked > 0
    ));
    assert!(!s.history().is_modified(), "a refusal changes nothing");
}

/// Undo restores the document exactly, and an unembed-then-undo saves
/// byte-identically — §11.1's diff-not-replay contract applied to the
/// first destructive font operation.
#[test]
fn undo_restores_the_document_byte_for_byte() {
    let source = include_bytes!("../../../../fixtures/synthetic/text/subset-simple-embedded.pdf");
    let mut s = session(source);
    s.fonts_mut()
        .unembed_fonts(&UnembedRequest::all_removable())
        .expect("unembeds");
    assert!(s.history().is_modified());
    assert!(s.history_mut().undo().is_some());
    assert!(!s.history().is_modified(), "undo puts the document back");
    let (bytes, _) = s
        .to_incremental_bytes(&pdfcer_model::writer::SaveOptions::identity())
        .expect("saves");
    assert_eq!(bytes, source, "edit -> undo -> save is byte-identical");
}

/// Round-trip / minimal diff (rule 3): the update section carries the
/// descriptor and the font dictionary and NOTHING else, and the base
/// revision's bytes are untouched.
#[test]
fn only_the_touched_objects_are_written() {
    let source = include_bytes!("../../../../fixtures/synthetic/text/subset-simple-embedded.pdf");
    let mut s = session(source);
    let plan = s
        .fonts_mut()
        .unembed_fonts(&UnembedRequest::all_removable())
        .expect("unembeds");
    // Two rewrites (font dict for /BaseFont, descriptor for the rest)
    // and one free entry (the program).
    assert_eq!(
        s.revision().dirty_set().len(),
        3,
        "font dict + descriptor + freed program"
    );
    let (bytes, report) = s
        .to_incremental_bytes(&pdfcer_model::writer::SaveOptions::identity())
        .expect("saves");
    assert!(
        bytes.starts_with(source),
        "an incremental update APPENDS; the base revision is untouched"
    );
    assert_eq!(report.objects_written, 2);
    // And the bytes are NOT recovered by this save — they are still in
    // the prior revision. The plan's figure is a full-rewrite figure.
    assert!(bytes.len() > source.len());
    assert!(plan.bytes_reclaimable() > 0);
}

/// A full rewrite is where the bytes actually go.
#[test]
fn a_full_rewrite_is_smaller_by_roughly_the_program() {
    let source = include_bytes!("../../../../fixtures/synthetic/text/subset-simple-embedded.pdf");
    let mut s = session(source);
    let plan = s
        .fonts_mut()
        .unembed_fonts(&UnembedRequest::all_removable())
        .expect("unembeds");
    let (bytes, _) = s
        .to_full_bytes(&pdfcer_model::writer::SaveOptions::default())
        .expect("saves");
    assert!(
        bytes.len() < source.len(),
        "a full rewrite drops the freed program"
    );
    let saved = source.len() - bytes.len();
    let claimed = plan.bytes_reclaimable() as usize;
    // Not exact: the cross-reference table loses an entry too, and the
    // producer string may differ. Within a few hundred bytes is the
    // honest assertion.
    assert!(
        saved + 400 >= claimed && claimed + 400 >= saved,
        "claimed {claimed}, actually saved {saved}"
    );
}

/// The encryption refusal fires BEFORE any mutation (rule 4) when the
/// opening password does not grant modification. Reading is not the
/// refused act, so the report still works.
#[test]
fn an_encrypted_document_is_refused_before_anything_changes() {
    let source =
        include_bytes!("../../../../fixtures/synthetic/fontinfo/enc-aes-128-embedded-font.pdf");
    let owner = Document::from_bytes_with_password(source.to_vec(), Some(b"ownerpw"))
        .expect("fixture opens with the corpus owner password");
    let (plain, _) = EditSession::new(owner)
        .output_mut()
        .remove_encryption(&pdfcer_model::writer::SaveOptions::default())
        .expect("decrypts");
    let mut settings =
        crate::edit::EncryptionSettings::new(b"userpw".to_vec(), b"ownerpw".to_vec());
    settings.permissions = vec![pdfcer_model::crypto::PermissionBit::Print];
    let (restricted, _) = EditSession::new(Document::from_bytes(plain).expect("plain"))
        .output()
        .set_encryption(&settings, &pdfcer_model::writer::SaveOptions::default())
        .expect("re-encrypts print-only");
    let doc = Document::from_bytes_with_password(restricted, Some(b"userpw")).expect("opens");
    let mut s = EditSession::new(doc);
    assert!(
        !s.fonts()
            .unembed_preview(&UnembedRequest::all_removable())
            .targets
            .is_empty()
    );
    assert!(matches!(
        s.fonts().unembed_refusal(),
        Some(crate::edit::EditError::DocumentEncrypted)
    ));
    assert!(matches!(
        s.fonts_mut()
            .unembed_fonts(&UnembedRequest::all_removable()),
        Err(crate::edit::EditError::DocumentEncrypted)
    ));
    assert!(
        !s.history().is_modified(),
        "nothing was mutated before the refusal"
    );
}
