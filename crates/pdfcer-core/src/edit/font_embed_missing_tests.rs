//! `EditSession::embed_preview` / `embed_fonts` over real fixtures; the session-free
//! unit tests live beside `pdfcer_fontsub::font_embed_missing`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)] // tests

use crate::edit::EditSession;
use pdfcer_fonts::fontdata::{self, BaseEncoding, Std14};
use pdfcer_fonts::fontinfo::{EmbeddingPermission, Program, ProgramKey};
use pdfcer_fontsub::font_embed_missing::*;
use pdfcer_fontsub::font_unembed::PdfaClaim;
use pdfcer_model::document::Document;
use pdfcer_model::object::{Dict, Name, Object};
use pdfcer_model::writer::SaveOptions;

/// An edit session over a fixture's bytes; shared with `font_unembed_tests`.
pub(super) fn session(bytes: &[u8]) -> EditSession {
    EditSession::new(Document::from_bytes(bytes.to_vec()).expect("fixture parses"))
}

/// The project's own synthetic TrueType donor, `fsType` = Editable.
const DONOR: &[u8] =
    include_bytes!("../../../../fixtures/synthetic/text/subset-fstype-editable.ttf");
/// The same shape with `fsType` = Restricted (bits 1–3 == 2), which
/// §9.9's opening paragraph says should not be embedded.
const DONOR_RESTRICTED: &[u8] =
    include_bytes!("../../../../fixtures/synthetic/text/subset-fstype-restricted.ttf");

fn donor(matched: FontMatch) -> SuppliedFont {
    SuppliedFont::new(DONOR.to_vec(), "pdfceDonor", "fixtures/donor.ttf", matched)
}

/// The 83 % case, end to end at the planning level: a bare standard-14
/// font gains a descriptor, metrics and an encoding, and is re-declared
/// so a `glyf` donor can lawfully attach.
#[test]
fn a_bare_standard_14_font_is_synthesised() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/embed/embed-std14-bare.pdf"
    ));
    let req = EmbedRequest::all_missing().with_font("Helvetica", donor(FontMatch::Alias));
    let plan = s.fonts().embed_preview(&req);
    assert_eq!(plan.missing_before, 1);
    assert_eq!(plan.targets.len(), 1, "blocked: {:?}", plan.blocked);
    let t = &plan.targets[0];
    assert_eq!(t.shape, EmbedShape::Synthesise);
    assert!(t.descriptor_written, "§9.6.2.2 let the file omit it");
    assert!(t.encoding_written, "the dictionary carried none");
    assert!(t.redeclared_truetype, "a glyf donor under a Type1 dict");
    assert_eq!(t.program_key, ProgramKey::FontFile2);
    assert_eq!(
        t.stream_subtype, None,
        "/FontFile2 carries /Length1, not /Subtype"
    );
    assert!(t.widths_written > 90, "StandardEncoding assigns 149 codes");
    assert_eq!(t.matched, FontMatch::Alias);
    assert!(plan.substitutes_any());
    assert_eq!(
        plan.missing_after(),
        0,
        "the number the operator cares about"
    );
}

/// The widths follow the dictionary's OWN encoding, not the
/// standard-14 built-in one.
///
/// The two fixtures differ in exactly one entry — `/Encoding
/// /WinAnsiEncoding` — and Standard and WinAnsi disagree about more than
/// a dozen codes. If the synthesiser read the built-in encoding
/// unconditionally, both would produce identical arrays and the page
/// would be mis-spaced in a way nothing else here would catch.
#[test]
fn an_explicit_encoding_decides_the_widths_and_is_not_overwritten() {
    let bare = session(include_bytes!(
        "../../../../fixtures/synthetic/embed/embed-std14-bare.pdf"
    ));
    let mut enc = session(include_bytes!(
        "../../../../fixtures/synthetic/embed/embed-std14-encoded.pdf"
    ));
    let req = EmbedRequest::all_missing().with_font("Helvetica", donor(FontMatch::Alias));

    let bare_plan = bare.fonts().embed_preview(&req);
    let enc_plan = enc.fonts().embed_preview(&req);
    assert!(bare_plan.targets[0].encoding_written);
    assert!(
        !enc_plan.targets[0].encoding_written,
        "an /Encoding already in the file is never overwritten"
    );

    // Commit the WinAnsi one and read the widths back.
    enc.fonts_mut().embed_fonts(&req).expect("embeds");
    let font = enc
        .value(enc_plan.targets[0].id)
        .and_then(Object::as_dict)
        .expect("font dict")
        .clone();
    assert_eq!(
        font.get(b"Encoding")
            .and_then(Object::as_name)
            .map(Name::as_bytes),
        Some(b"WinAnsiEncoding".as_slice()),
        "the file's own encoding survived untouched"
    );
    let first = usize::try_from(font.get(b"FirstChar").and_then(Object::as_int).unwrap())
        .expect("in range");
    let Some(Object::Array(widths)) = font.get(b"Widths") else {
        panic!("no /Widths");
    };

    // Every entry checked against the AFM table under WinAnsi — not a
    // single hand-picked code. A spot check would be hostage to whichever
    // code the author happened to remember, and the two encodings differ
    // in more than a dozen places.
    let mut differs_from_standard = 0usize;
    for (i, w) in widths.iter().enumerate() {
        let code = u8::try_from(first + i).expect("range fits a byte");
        let want = fontdata::encoding_glyph_name(BaseEncoding::WinAnsi, code)
            .and_then(|n| fontdata::std14_width(Std14::Helvetica, n))
            .map_or(0, i64::from);
        assert_eq!(
            w.as_int(),
            Some(want),
            "code {code:#04x} must carry its WinAnsi width"
        );
        let under_standard = fontdata::encoding_glyph_name(BaseEncoding::Standard, code)
            .and_then(|n| fontdata::std14_width(Std14::Helvetica, n))
            .map_or(0, i64::from);
        if under_standard != want {
            differs_from_standard += 1;
        }
    }
    // The assertion above is only meaningful if the two encodings
    // actually disagree over this range — otherwise it would pass for a
    // synthesiser that read the wrong table.
    assert!(
        differs_from_standard >= 10,
        "the two encodings must genuinely disagree here, or this test proves nothing \
         (differences found: {differs_from_standard})"
    );
}

/// The drop-in case, and the sharpest round-trip claim in the Pass:
/// exactly ONE key is added to ONE descriptor, one stream object is
/// created, and **nothing else in the file changes**.
#[test]
fn attaching_writes_two_objects_and_touches_nothing_else() {
    let source = include_bytes!("../../../../fixtures/synthetic/embed/embed-attach.pdf");
    let mut s = session(source);
    let req = EmbedRequest::all_missing().with_font("pdfceMissing", donor(FontMatch::Exact));
    let plan = s.fonts_mut().embed_fonts(&req).expect("embeds");
    assert_eq!(plan.targets.len(), 1);
    let t = &plan.targets[0];
    assert_eq!(t.shape, EmbedShape::Attach);
    assert!(!t.descriptor_written);
    assert!(!t.encoding_written);
    assert!(!t.redeclared_truetype);
    assert_eq!(t.widths_written, 0);

    let (bytes, report) = s
        .to_incremental_bytes(&SaveOptions::identity())
        .expect("saves");
    assert_eq!(
        report.objects_written, 2,
        "the descriptor and the new program stream — nothing else"
    );
    // The round-trip claim, checked over the BYTES rather than over
    // the object model: an incremental save appends, so every byte of
    // the input must still be there, in place, unaltered.
    assert!(
        bytes.starts_with(source),
        "an incremental save must leave the original revision byte-identical"
    );

    // And the result really is embedded, from a fresh parse.
    let reopened = Document::from_bytes(bytes).expect("output parses");
    let inv = pdfcer_fonts::fontinfo::inventory(&reopened.view());
    assert_eq!(
        inv.fonts
            .iter()
            .filter(|f| matches!(f.program, Program::NotEmbedded))
            .count(),
        0,
        "not-embedded must reach zero — the operator's actual goal"
    );
}

/// Undo restores the document exactly, including the staged program.
#[test]
fn undo_restores_the_original_document() {
    let source = include_bytes!("../../../../fixtures/synthetic/embed/embed-attach.pdf");
    let mut s = session(source);
    let req = EmbedRequest::all_missing().with_font("pdfceMissing", donor(FontMatch::Exact));
    s.fonts_mut().embed_fonts(&req).expect("embeds");
    assert!(s.history().is_modified());
    s.history_mut().undo();
    let (bytes, report) = s
        .to_incremental_bytes(&SaveOptions::identity())
        .expect("saves");
    assert_eq!(
        report.objects_written, 0,
        "after undo the dirty set is empty — §11.1's save-time diff, not a session counter"
    );
    assert_eq!(
        bytes.as_slice(),
        source.as_slice(),
        "undo must reproduce the input byte for byte"
    );
}

/// The commonest headless outcome. Every missing font is named, with a
/// reason that says what would satisfy it.
#[test]
fn with_no_donor_every_font_is_refused_by_name() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/embed/embed-std14-bare.pdf"
    ));
    let plan = s.fonts().embed_preview(&EmbedRequest::all_missing());
    assert!(plan.targets.is_empty());
    assert_eq!(plan.blocked.len(), 1);
    assert_eq!(plan.blocked[0].blocker, EmbedBlocker::NoSourceFont);
    assert_eq!(plan.blocked[0].base_font.as_deref(), Some("Helvetica"));
    assert_eq!(
        plan.missing_after(),
        1,
        "nothing was solved, and it says so"
    );
}

/// Partial success: some fonts resolve, some refuse, and the report
/// distinguishes every one of them. An all-or-nothing result would be
/// wrong, and a silent partial one would be worse.
#[test]
fn partial_success_is_reported_per_font() {
    let mut s = session(include_bytes!(
        "../../../../fixtures/synthetic/embed/embed-mixed.pdf"
    ));
    let req = EmbedRequest::all_missing()
        .with_font("pdfceAttach", donor(FontMatch::Exact))
        .with_font("Helvetica", donor(FontMatch::Alias));
    let plan = s.fonts().embed_preview(&req);
    assert_eq!(plan.missing_before, 4, "attach, std14, composite, type3");
    assert_eq!(plan.targets.len(), 2);
    let tokens = plan.blocker_counts();
    assert_eq!(tokens.get("composite"), Some(&1));
    assert_eq!(tokens.get("type3"), Some(&1));
    assert_eq!(
        tokens.get("already-embedded"),
        Some(&1),
        "the embedded font is listed too, so no row is unaccounted for"
    );
    assert_eq!(plan.missing_after(), 2);

    // The composite refusal must name Identity — the reason it can never
    // be satisfied by a substitute.
    let composite = plan
        .blocked
        .iter()
        .find(|b| b.blocker.token() == "composite")
        .expect("the composite font is refused BY NAME");
    assert_eq!(
        composite.blocker,
        EmbedBlocker::Composite { identity: true },
        "Identity-H is what makes the codes glyph indices"
    );

    let applied = s
        .fonts_mut()
        .embed_fonts(&req)
        .expect("embeds the two that resolve");
    assert_eq!(applied.targets.len(), 2);
    let (bytes, _) = s
        .to_incremental_bytes(&SaveOptions::identity())
        .expect("saves");
    let reopened = Document::from_bytes(bytes).expect("output parses");
    let inv = pdfcer_fonts::fontinfo::inventory(&reopened.view());
    assert_eq!(
        inv.fonts
            .iter()
            .filter(|f| matches!(f.program, Program::NotEmbedded))
            .count(),
        2,
        "two remain, exactly the two the plan said it could not solve"
    );
}

/// The divergence from the mirror module. Two differently-named fonts
/// through one descriptor block BOTH — unlike unembedding, where the
/// same shape is idempotent.
#[test]
fn a_shared_descriptor_blocks_both_fonts() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/embed/embed-shared-descriptor.pdf"
    ));
    let req = EmbedRequest::all_missing()
        .with_font("pdfceSharedA", donor(FontMatch::Exact))
        .with_font("pdfceSharedB", donor(FontMatch::Exact));
    let plan = s.fonts().embed_preview(&req);
    assert!(
        plan.targets.is_empty(),
        "one descriptor cannot name two different programs"
    );
    assert_eq!(
        plan.blocked
            .iter()
            .filter(|b| b.blocker.token() == "descriptor-shared")
            .count(),
        2,
        "both are blocked, both by name"
    );
}

/// The symbolic guard, in BOTH directions, over two fixtures that
/// differ in how their codes are mapped.
///
/// A rule that refused every symbolic font would pass a
/// refusal-only test on its own, and a rule that allowed every one
/// would pass an acceptance-only test. Neither half is evidence
/// without the other.
///
/// - `embed-symbolic-truetype.pdf` maps codes through **the program's
///   own `(3,0)` cmap** (§9.6.6.4 Branch B, no `/Encoding`, symbolic
///   flag). An inferred donor there draws the wrong symbols silently, so
///   it is refused.
/// - `embed-std14-dingbats.pdf` is a bare standard-14 symbolic face, so
///   pdfcer writes the Annex D.6 name table itself and glyph selection
///   runs **by name** through a Type 1-flavour dictionary. An inferred
///   donor there produces `.notdef` for a name it lacks — a visible
///   hole, not a plausible wrong symbol — so it proceeds.
///
/// The second case uses a stub bare-CFF donor: `pdfcer-core` never parses
/// a donor, so the bytes only have to carry the framing. Whether a real
/// face actually contains `a1`…`a191` is a question for `embed-sweep`,
/// which runs the pixel-identity oracle over real Base-14 faces.
#[test]
fn the_symbolic_guard_fires_on_cmap_mapping_and_stands_aside_for_name_mapping() {
    // -- refused: the mapping runs through the program's own cmap.
    let cmap_mapped =
        include_bytes!("../../../../fixtures/synthetic/embed/embed-symbolic-truetype.pdf");
    for inferred in [FontMatch::Alias, FontMatch::Bundled] {
        let s = session(cmap_mapped);
        let req = EmbedRequest::all_missing().with_font("pdfceSymbolic", donor(inferred));
        let plan = s.fonts().embed_preview(&req);
        assert!(plan.targets.is_empty());
        assert_eq!(
            plan.blocked[0].blocker,
            EmbedBlocker::SymbolicSubstitute { matched: inferred },
            "a symbolic font mapped through its own cmap must refuse a stand-in"
        );
    }
    // The positive control on the SAME fixture: the face it names is
    // accepted, so the guard is about provenance and not about symbolic
    // fonts being unembeddable.
    let s = session(cmap_mapped);
    let req = EmbedRequest::all_missing().with_font("pdfceSymbolic", donor(FontMatch::Exact));
    assert_eq!(s.fonts().embed_preview(&req).targets.len(), 1);

    // -- allowed: pdfcer writes the name table, so selection is by name.
    // A bare-CFF donor keeps the dictionary Type 1-flavour (Table 126's
    // `Type1C` row) rather than forcing the /TrueType re-declaration.
    let name_mapped =
        include_bytes!("../../../../fixtures/synthetic/embed/embed-std14-dingbats.pdf");
    let cff = SuppliedFont::new(
        vec![0x01, 0x00, 0x04, 0x01],
        "FoxitDingbats",
        "bundled: FoxitDingbats",
        FontMatch::Bundled,
    );
    let s = session(name_mapped);
    let req = EmbedRequest::all_missing().with_font("ZapfDingbats", cff);
    let plan = s.fonts().embed_preview(&req);
    assert_eq!(plan.targets.len(), 1, "blocked: {:?}", plan.blocked);
    let t = &plan.targets[0];
    assert_eq!(t.program_key, ProgramKey::FontFile3);
    assert_eq!(t.stream_subtype, Some("Type1C"));
    assert!(!t.redeclared_truetype);
    assert!(t.encoding_written, "the Annex D.6 name table is pdfcer's");

    // -- and the OTHER guard still stands: a `glyf` donor for the same
    // font forces the /TrueType re-declaration, whose §9.6.6.4 Branch A
    // lookup cannot resolve `a1`…`a191` through the Adobe Glyph List.
    let s = session(name_mapped);
    let req = EmbedRequest::all_missing().with_font("ZapfDingbats", donor(FontMatch::Exact));
    assert_eq!(
        s.fonts().embed_preview(&req).blocked[0].blocker,
        EmbedBlocker::EncodingNotSpellable
    );
}

/// §9.9's opening paragraph, enforced. A donor whose own `fsType`
/// says it may not be embedded is refused by name.
///
/// Paired with a permissive donor over the SAME fixture, so the test
/// cannot pass by refusing everything — which is exactly how this guard
/// would look correct while doing nothing.
#[test]
fn a_donor_whose_licence_forbids_embedding_is_refused() {
    let fixture = include_bytes!("../../../../fixtures/synthetic/embed/embed-attach.pdf");
    let s = session(fixture);
    let req = EmbedRequest::all_missing().with_font(
        "pdfceMissing",
        SuppliedFont::new(
            DONOR_RESTRICTED.to_vec(),
            "pdfceRestricted",
            "fixtures/restricted.ttf",
            FontMatch::Exact,
        ),
    );
    let plan = s.fonts().embed_preview(&req);
    assert!(plan.targets.is_empty());
    assert_eq!(
        plan.blocked[0].blocker,
        EmbedBlocker::EmbeddingForbidden {
            permission: EmbeddingPermission::Restricted,
            raw: 2,
        }
    );
    // The positive control.
    let s = session(fixture);
    let ok = EmbedRequest::all_missing().with_font("pdfceMissing", donor(FontMatch::Exact));
    assert_eq!(s.fonts().embed_preview(&ok).targets.len(), 1);
}

/// A font with no width table and no standard-14 identity is refused:
/// taking the advances from the donor would move every glyph on the
/// page, which is the one thing this operation promises not to do.
#[test]
fn a_font_with_no_metric_source_is_refused() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/embed/embed-nometrics.pdf"
    ));
    let req = EmbedRequest::all_missing().with_font("pdfceNoMetrics", donor(FontMatch::Exact));
    let plan = s.fonts().embed_preview(&req);
    assert!(plan.targets.is_empty());
    assert_eq!(plan.blocked[0].blocker, EmbedBlocker::NoMetricSource);
}

/// A donor that is not a font, is a collection, or is oversized: each
/// refused by its own name rather than through one generic failure.
#[test]
fn a_donor_that_is_not_an_embeddable_program_is_refused_by_kind() {
    let fixture = include_bytes!("../../../../fixtures/synthetic/embed/embed-attach.pdf");
    let cases: [(Vec<u8>, EmbedBlocker); 3] = [
        (
            b"this is not a font".to_vec(),
            EmbedBlocker::ProgramUnrecognised,
        ),
        (
            b"ttcf\0\x01\0\0".to_vec(),
            EmbedBlocker::ProgramIsCollection,
        ),
        (
            vec![0u8; MAX_DONOR_BYTES + 1],
            EmbedBlocker::ProgramTooLarge {
                bytes: MAX_DONOR_BYTES + 1,
            },
        ),
    ];
    for (bytes, want) in cases {
        let s = session(fixture);
        let req = EmbedRequest::all_missing().with_font(
            "pdfceMissing",
            SuppliedFont::new(bytes, "x", "x", FontMatch::Exact),
        );
        assert_eq!(s.fonts().embed_preview(&req).blocked[0].blocker, want);
    }
}

/// Table 122's required descriptor entries, the Nonsymbolic flag and
/// `/FontName` = `/BaseFont`, checked on the written objects.
fn assert_table_122_descriptor(font: &Dict, d: &Dict) {
    // Table 122's required entries for a non-Type-3 descriptor.
    for key in [
        b"Type".as_slice(),
        b"FontName",
        b"Flags",
        b"FontBBox",
        b"ItalicAngle",
        b"Ascent",
        b"Descent",
        b"CapHeight",
        b"StemV",
    ] {
        assert!(d.contains_key(key), "Table 122 requires {:?}", key);
    }
    // §9.6.6.4 Branch A only runs for a NONSYMBOLIC font.
    assert_eq!(
        d.get(b"Flags").and_then(Object::as_int),
        Some(32),
        "Helvetica is Nonsymbolic (Table 123 bit 6)"
    );
    // Table 122: /FontName shall equal /BaseFont.
    assert_eq!(
        d.get(b"FontName")
            .and_then(Object::as_name)
            .map(Name::as_bytes),
        font.get(b"BaseFont")
            .and_then(Object::as_name)
            .map(Name::as_bytes),
    );
}

/// The synthesised descriptor and stream dictionary carry exactly what
/// §9.8.1 Table 122 and §9.9 Table 127 require — checked on the written
/// objects, not on the plan, because the plan is what pdfcer *intended*.
#[test]
fn the_written_objects_match_tables_122_and_127() {
    let mut s = session(include_bytes!(
        "../../../../fixtures/synthetic/embed/embed-std14-bare.pdf"
    ));
    let req = EmbedRequest::all_missing().with_font("Helvetica", donor(FontMatch::Alias));
    let plan = s.fonts_mut().embed_fonts(&req).expect("embeds");
    let font = s
        .value(plan.targets[0].id)
        .and_then(Object::as_dict)
        .expect("font dict")
        .clone();
    assert_eq!(
        font.get(b"Subtype")
            .and_then(Object::as_name)
            .map(Name::as_bytes),
        Some(b"TrueType".as_slice()),
        "re-declared so the glyf donor can lawfully attach"
    );
    let descriptor_id = font
        .get(b"FontDescriptor")
        .and_then(Object::as_reference)
        .expect("a NEW indirect descriptor");
    let d = s
        .value(descriptor_id)
        .and_then(Object::as_dict)
        .expect("descriptor")
        .clone();
    assert_table_122_descriptor(&font, &d);

    let program_id = d
        .get(b"FontFile2")
        .and_then(Object::as_reference)
        .expect("the program");
    let Some(Object::Stream(stream)) = s.value(program_id) else {
        panic!("the program is not a stream");
    };
    // Table 127: /FontFile2 carries /Length1 (the DECODED length) and
    // no /Subtype. Getting /Length1 from the compressed buffer is the
    // single easiest mistake here and produces a font no reader loads.
    assert_eq!(
        stream.dict.get(b"Length1").and_then(Object::as_int),
        Some(i64::try_from(DONOR.len()).unwrap()),
        "/Length1 is the length AFTER the filters are applied"
    );
    assert!(!stream.dict.contains_key(b"Subtype"));
    assert_eq!(
        stream
            .dict
            .get(b"Filter")
            .and_then(Object::as_name)
            .map(Name::as_bytes),
        Some(b"FlateDecode".as_slice())
    );
    // And the compressed bytes really do decode back to the donor.
    let raw = s
        .view()
        .slice(stream.data_span)
        .expect("staged bytes are reachable")
        .to_vec();
    let decoded = pdfcer_model::filters::decode_stream(&stream.dict, &raw).expect("decodes");
    assert_eq!(decoded, DONOR, "what was embedded is what was supplied");
}

/// Embedding is offered on a PDF/A document without a gate: it moves the
/// file TOWARD conformance. The exact opposite of the mirror module,
/// and worth an explicit test so a later "consistency" edit does not
/// quietly add a refusal that would be backwards.
#[test]
fn a_pdfa_document_is_not_gated() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/embed/embed-attach.pdf"
    ));
    assert!(s.fonts().embed_refusal().is_none());
    assert_eq!(
        s.fonts().embed_preview(&EmbedRequest::all_missing()).pdfa,
        PdfaClaim::None
    );
}

/// REGRESSION: a created object must not land on the object number the
/// writer reuses for its own cross-reference stream.
///
/// The fixture's xref stream is object 6 while its `/Size` is 6 and its
/// `/Index` omits it, so every source
/// [`Document::next_object_number`](pdfcer_model::document::Document::next_object_number)
/// consulted before this was fixed answered 5 and it handed out **6**.
/// The session wrote the font program there; the writer then wrote its
/// own section over the top, later in the file. The result parsed,
/// opened and rendered — with a 44-byte cross-reference stream sitting
/// where a 16 KB font program should have been, and the text it drew
/// silently skipped.
///
/// The assertion is over the REOPENED bytes, decoded, and compares them
/// to the donor. Checking the object number alone would pass the moment
/// somebody changed the number and left the collision.
///
/// The bug was never specific to embedding — any object-creating command
/// hits it on a file shaped this way — but this is where it was found,
/// so this is where the guard lives until a more general home exists.
#[test]
fn a_created_object_never_collides_with_the_cross_reference_stream() {
    let mut s = session(include_bytes!(
        "../../../../fixtures/synthetic/embed/embed-xrefstream-outside-size.pdf"
    ));
    let req = EmbedRequest::all_missing().with_font("Helvetica", donor(FontMatch::Alias));
    let plan = s.fonts_mut().embed_fonts(&req).expect("embeds");
    assert_eq!(plan.targets.len(), 1);
    let (bytes, _) = s
        .to_incremental_bytes(&SaveOptions::identity())
        .expect("saves");

    let reopened = Document::from_bytes(bytes).expect("output parses");
    let view = reopened.view();
    let inv = pdfcer_fonts::fontinfo::inventory(&view);
    let font = inv.fonts.first().expect("the font is still there");
    let Program::Embedded(program) = &font.program else {
        panic!(
            "the font program did not survive the save: {:?}",
            font.program
        );
    };
    assert_eq!(
        program.decoded_bytes,
        Some(DONOR.len()),
        "the embedded program must be the donor, not whatever object took its number"
    );
}

/// Selecting by name matches both spellings, and a name that matches
/// nothing is reported rather than silently doing nothing.
#[test]
fn a_name_that_matches_nothing_is_reported() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/embed/embed-attach.pdf"
    ));
    let mut req = EmbedRequest::named(["pdfceMissing", "NoSuchFont"]);
    req.supplied
        .insert("pdfceMissing".to_owned(), donor(FontMatch::Exact));
    let plan = s.fonts().embed_preview(&req);
    assert_eq!(plan.targets.len(), 1);
    assert_eq!(plan.unmatched, vec!["NoSuchFont".to_owned()]);
}

/// A font left missing by an explicit selection is counted and
/// **not** explained, and the plan says which of the two it is.
///
/// `missing_after()` counts the whole document; `blocked` lists only what
/// the operation considered. Under [`EmbedSelection::Named`] those two
/// diverge, and a shell that assumed they agreed printed
/// "every one is listed above with its reason" over an empty list. The
/// hazard is made to occur here rather than asserted about in the
/// abstract (R187): three fonts missing, one named and embedded, and the
/// other two reported by NEITHER list.
#[test]
fn fonts_outside_an_explicit_selection_are_counted_but_unexplained() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/embed/embed-mixed.pdf"
    ));
    let req =
        EmbedRequest::named(["pdfceAttach"]).with_font("pdfceAttach", donor(FontMatch::Exact));
    let plan = s.fonts().embed_preview(&req);

    assert_eq!(plan.targets.len(), 1, "the one font named is embedded");
    assert!(
        plan.blocked.is_empty(),
        "an unnamed font is not a refusal, so nothing is listed: {:?}",
        plan.blocked
    );
    assert!(
        plan.missing_after() > 0,
        "the hazard has to occur or the guard is untested"
    );
    assert_eq!(
        plan.explained_missing(),
        0,
        "nothing was listed, so nothing is explained"
    );
    assert_eq!(
        plan.unexplained_missing(),
        plan.missing_after(),
        "every still-missing font here is one the report says nothing about"
    );
}

/// The counterpart: under `AllMissing` every still-missing font DOES get
/// a row, so `unexplained_missing()` is zero and the "listed above"
/// wording is owed.
///
/// Pins the invariant the shell branches on, in the mode the sweep
/// harness runs — the mode in which the bug above was invisible.
#[test]
fn all_missing_leaves_nothing_unexplained() {
    let s = session(include_bytes!(
        "../../../../fixtures/synthetic/embed/embed-mixed.pdf"
    ));
    // No donors at all: every missing font is refused, which is the
    // strongest form of "each one got a reason".
    let plan = s.fonts().embed_preview(&EmbedRequest::all_missing());
    assert!(plan.missing_after() > 0, "nothing can be embedded");
    assert_eq!(plan.unexplained_missing(), 0);
    assert_eq!(plan.explained_missing(), plan.missing_after());
    assert!(
        plan.blocked.iter().any(|b| b.missing_program),
        "and the rows carrying that count are marked as such"
    );
}
