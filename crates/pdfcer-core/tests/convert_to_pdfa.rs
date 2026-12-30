//! `PdfaMut::convert_to_pdfa` over synthetic fixtures. ISO 19005-1/-2/-3;
//! spec RAG `pdfa__req__*.md`.

use pdfcer_core::edit::{CommandKind, EditError, EditSession};
use pdfcer_core::preflight::{
    PdfaConversion, PdfaConversionReport, PdfaEngines, PdfaLevel, PdfaVerdict, Severity,
    validate_pdfa,
};
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::Object;
use pdfcer_model::writer::SaveOptions;

/// The RGB v2.1 monitor profile fixture.
fn srgb() -> Vec<u8> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/synthetic/icc-rgb/swap-rg.icc"
    );
    std::fs::read(path).expect("profile fixture")
}

/// Objects 1 to 4 make one page drawing DeviceRGB; no `/ID`, no Info.
fn build(extra: &[(u32, &str)], catalog: &str, page: &str) -> Vec<u8> {
    let content = "1 0 0 rg 0 0 10 10 re f";
    let mut objects: Vec<(u32, String)> = vec![
        (1, format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>")),
        (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into()),
        (
            3,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R \
                 /Resources << >> {page} >>"
            ),
        ),
        (
            4,
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ),
        ),
        (9, "<< /Note (untouched) >>".into()),
    ];
    objects.extend(extra.iter().map(|(n, b)| (*n, (*b).to_owned())));
    let mut buf = b"%PDF-1.6\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (num, body) in &objects {
        offsets.push((*num, buf.len()));
        buf.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    let xref_at = buf.len();
    let max = objects.iter().map(|(n, _)| *n).max().unwrap_or(0);
    buf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", max + 1).as_bytes());
    for num in 1..=max {
        match offsets.iter().find(|(n, _)| *n == num) {
            Some((_, off)) => buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes()),
            None => buf.extend_from_slice(b"0000000000 65535 f \n"),
        }
    }
    buf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n",
            max + 1
        )
        .as_bytes(),
    );
    buf
}

fn plain() -> Vec<u8> {
    build(&[], "", "")
}

/// JavaScript as the open action, in the name tree, and on the page.
fn scripted() -> Vec<u8> {
    build(
        &[
            (5, "<< /S /JavaScript /JS (app.alert(1)) >>"),
            (6, "<< /Names [(a) 5 0 R] >>"),
        ],
        "/OpenAction 5 0 R /Names << /JavaScript 6 0 R >>",
        "/AA << /O 5 0 R >>",
    )
}

fn session(bytes: Vec<u8>) -> EditSession {
    EditSession::new(Document::from_bytes(bytes).expect("loads"))
}

fn conversion() -> PdfaConversion {
    PdfaConversion::new()
        .with_output_profile(srgb())
        .with_time(1_700_000_000)
}

fn catalog(s: &EditSession) -> pdfcer_model::object::Dict {
    let view = s.view();
    let id = view.trailer_entry(b"Root").and_then(Object::as_reference);
    match id.and_then(|id| view.graph().value(id).cloned()) {
        Some(Object::Dict(d)) => d,
        other => panic!("catalog: {other:?}"),
    }
}

fn packet(s: &EditSession) -> String {
    let id = catalog(s)
        .get(b"Metadata")
        .and_then(Object::as_reference)
        .expect("metadata");
    let view = s.view();
    let Some(Object::Stream(st)) = view.graph().value(id).cloned() else {
        panic!("metadata stream");
    };
    assert!(!st.dict.contains_key(b"Filter"), "MD-2: unfiltered");
    String::from_utf8(view.slice(st.data_span).expect("data").to_vec()).expect("utf-8")
}

fn failures(report: &PdfaConversionReport) -> Vec<String> {
    report
        .validation
        .preflight
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .map(|f| format!("{}: {}", f.rule_id, f.message))
        .collect()
}

#[test]
fn a_plain_document_converts_to_every_level_and_is_claimed() {
    for level in [PdfaLevel::A1b, PdfaLevel::A2b, PdfaLevel::A3b] {
        let mut s = session(plain());
        let before = validate_pdfa(&s.view(), level).verdict();
        assert_eq!(before, PdfaVerdict::Fails);
        let report = s
            .output_mut()
            .pdfa()
            .convert_to_pdfa(level, &conversion())
            .expect("converts");
        assert!(report.claimed, "{level:?}: {:?}", failures(&report));
        assert_ne!(report.after, PdfaVerdict::Fails);
        assert!(s.view().trailer_entry(b"ID").is_some(), "FS-3");
        let xmp = packet(&s);
        assert!(
            xmp.contains(&format!(">{}</pdfaid:part>", level.part())),
            "{xmp}"
        );
        assert!(xmp.contains(">B</pdfaid:conformance>"));
        assert!(
            xmp.contains("2023-11-14T22:13:20"),
            "ModDate mirrored: {xmp}"
        );
        assert!(catalog(&s).get(b"OutputIntents").is_some());
        assert_eq!(s.history_mut().undo(), Some(CommandKind::ConvertToPdfa));
        assert!(!s.history().can_undo(), "one undo step");
        assert_eq!(
            validate_pdfa(&s.view(), level).verdict(),
            PdfaVerdict::Fails
        );
    }
}

#[test]
fn forbidden_actions_are_removed_and_listed() {
    let mut s = session(scripted());
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A2b, &conversion())
        .expect("converts");
    assert!(report.claimed, "{:?}", failures(&report));
    let keys: Vec<&str> = report
        .removed_actions
        .iter()
        .map(|r| r.key.as_str())
        .collect();
    assert!(keys.contains(&"OpenAction"), "{keys:?}");
    assert!(keys.contains(&"AA"), "{keys:?}");
    assert!(keys.contains(&"Names/JavaScript"), "{keys:?}");
    let cat = catalog(&s);
    assert!(cat.get(b"OpenAction").is_none());
    let names = cat.get(b"Names").and_then(Object::as_dict).expect("names");
    assert!(names.get(b"JavaScript").is_none());
}

#[test]
fn a_failing_result_is_not_claimed_and_changes_nothing() {
    // Helvetica, unembedded: FT-11 still fails after the conversion.
    let font = "/Resources << /Font << /F1 << /Type /Font /Subtype /Type1 \
                /BaseFont /Helvetica >> >> >>";
    let bytes = build(&[], "", font);
    let mut s = session(bytes);
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A2b, &conversion())
        .expect("runs");
    assert!(!report.claimed);
    assert_eq!(report.after, PdfaVerdict::Fails);
    assert!(
        !s.history().can_undo(),
        "a refused conversion changes nothing"
    );
    assert!(s.view().trailer_entry(b"ID").is_none());

    let mut s = session(build(&[], "", font));
    let keep = conversion().with_keep_partial(true);
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A2b, &keep)
        .expect("runs");
    assert!(!report.claimed && report.kept_partial);
    assert!(s.view().trailer_entry(b"ID").is_some(), "steps kept");
    assert!(catalog(&s).get(b"Metadata").is_none(), "no claim");
    assert_eq!(s.history_mut().undo(), Some(CommandKind::ConvertToPdfa));
    assert!(!s.history().can_undo());
}

#[test]
fn a_signed_document_is_refused_unless_allowed() {
    let sig = "<< /Type /Sig /Filter /Adobe.PPKLite /ByteRange [0 1 2 3] /Contents <00> >>";
    let field = "<< /FT /Sig /T (s) /V 7 0 R >>";
    let bytes = build(
        &[(7, sig), (8, field)],
        "/AcroForm << /Fields [8 0 R] >>",
        "",
    );
    let mut s = session(bytes.clone());
    let err = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A2b, &conversion())
        .expect_err("refused");
    assert!(matches!(
        err,
        EditError::SignedInputRefused { signatures: 1 }
    ));
    assert!(!s.history().can_undo());

    let mut s = session(bytes);
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A2b, &conversion().with_allow_signed(true))
        .expect("converts");
    assert!(report.disclosures.iter().any(|d| d.contains("signature")));
}

#[test]
fn an_unusable_profile_is_disclosed_and_not_embedded() {
    let mut v4 = srgb();
    v4[8] = 4;
    let mut s = session(plain());
    let c = PdfaConversion::new().with_output_profile(v4);
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A1b, &c)
        .expect("runs");
    assert!(
        report
            .disclosures
            .iter()
            .any(|d| d.contains("ICC version 4")),
        "{:?}",
        report.disclosures
    );
    assert!(!report.claimed, "DeviceRGB with no intent still fails");
}

#[test]
fn an_incremental_save_appends_only_and_holds() {
    let source = plain();
    let mut s = session(source.clone());
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A2b, &conversion())
        .expect("converts");
    assert!(report.claimed);
    let (inc, _) = s
        .to_incremental_bytes(&SaveOptions::identity())
        .expect("saves");
    assert!(inc.starts_with(&source), "incremental save appends only");
    let appended = &inc[source.len()..];
    assert!(
        !appended.windows(8).any(|w| w == b"\n9 0 obj"),
        "untouched object 9 was re-emitted"
    );
    let reopened = Document::from_bytes(inc).expect("reopens");
    let check = validate_pdfa(&reopened.view(), PdfaLevel::A2b);
    assert_ne!(check.verdict(), PdfaVerdict::Fails, "the saved file holds");
}

/// A text field whose AcroForm sets `/NeedAppearances true` (IA-11).
fn needs_appearances() -> Vec<u8> {
    build(
        &[
            (
                5,
                "<< /FT /Tx /T (name) /V (Ada) /Type /Annot /Subtype /Widget \
                 /Rect [10 10 110 30] /P 3 0 R /F 4 /DA (/Helv 10 Tf 0 g) >>",
            ),
            (
                6,
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica \
                 /Encoding /WinAnsiEncoding >>",
            ),
        ],
        "/AcroForm << /Fields [5 0 R] /NeedAppearances true \
         /DR << /Font << /Helv 6 0 R >> >> /DA (/Helv 0 Tf 0 g) >>",
        "/Annots [5 0 R]",
    )
}

#[test]
fn need_appearances_is_resolved_by_generating_and_disclosed() {
    let mut s = session(needs_appearances());
    let before = validate_pdfa(&s.view(), PdfaLevel::A2b);
    assert!(
        before
            .preflight
            .findings
            .iter()
            .any(|f| f.rule_id.contains("IA-11")),
        "the fixture trips IA-11"
    );
    let keep = conversion().with_keep_partial(true);
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A2b, &keep)
        .expect("runs");
    assert!(
        report
            .steps
            .iter()
            .any(|l| l.contains("removed /NeedAppearances")),
        "{:?}",
        report.steps
    );
    assert!(
        report
            .disclosures
            .iter()
            .any(|l| l.contains("generated by pdfcer")),
        "inferred appearances are disclosed: {:?}",
        report.disclosures
    );
    assert!(
        !failures(&report).iter().any(|f| f.contains("IA-11")),
        "{:?}",
        failures(&report)
    );
    let form = catalog(&s)
        .get(b"AcroForm")
        .and_then(Object::as_dict)
        .cloned()
        .expect("acroform");
    assert!(form.get(b"NeedAppearances").is_none());
}

/// A hidden Square with a down appearance, a direct Text annotation whose
/// `/N` is a state dictionary, and a pushbutton whose `/N` is a stream.
fn odd_annotations() -> Vec<u8> {
    build(
        &[
            (
                5,
                "<< /Type /Annot /Subtype /Square /Rect [10 10 50 50] /F 2 \
                 /AP << /N 7 0 R /D 7 0 R >> >>",
            ),
            (
                7,
                "<< /Type /XObject /Subtype /Form /BBox [0 0 40 40] /Length 3 >>\nstream\n0 g\nendstream",
            ),
            (
                8,
                "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 65536 /T (go) \
                 /Rect [100 100 150 120] /P 3 0 R /F 4 /AP << /N 7 0 R >> >>",
            ),
        ],
        "/AcroForm << /Fields [8 0 R] >>",
        "/Annots [5 0 R << /Type /Annot /Subtype /Text /Rect [60 60 80 80] /AS /On \
         /AP << /N << /On 7 0 R /Off 7 0 R >> >> >> 8 0 R]",
    )
}

fn trips(findings: impl IntoIterator<Item = String>, row: &str) -> bool {
    findings
        .into_iter()
        .any(|f| f.split(':').next().is_some_and(|id| id.ends_with(row)))
}

#[test]
fn annotation_flags_and_appearances_are_settled_and_disclosed() {
    for (level, rows) in [
        (
            PdfaLevel::A2b,
            ["IA-5", "IA-6", "IA-8", "IA-9", "IA-10"].as_slice(),
        ),
        (PdfaLevel::A1b, ["IA-4", "IA-8", "IA-9", "IA-10"].as_slice()),
    ] {
        let mut s = session(odd_annotations());
        let before: Vec<String> = validate_pdfa(&s.view(), level)
            .preflight
            .findings
            .iter()
            .map(|f| format!("{}: {}", f.rule_id, f.message))
            .collect();
        for row in rows {
            assert!(
                trips(before.clone(), row),
                "{level:?}: the fixture trips {row}: {before:?}"
            );
        }
        let keep = conversion().with_keep_partial(true);
        let report = s
            .output_mut()
            .pdfa()
            .convert_to_pdfa(level, &keep)
            .expect("runs");
        for row in rows {
            assert!(
                !trips(failures(&report), row),
                "{level:?} {row}: {:?}",
                failures(&report)
            );
        }
        assert!(
            report.disclosures.iter().any(|l| l.contains("now shown")),
            "{:?}",
            report.disclosures
        );
        assert!(
            report
                .disclosures
                .iter()
                .any(|l| l.contains("Rollover and down")),
            "{:?}",
            report.disclosures
        );
        let button = s
            .value(pdfcer_model::object::ObjId::new(8, 0))
            .and_then(Object::as_dict)
            .cloned()
            .expect("button");
        assert_eq!(
            button
                .get(b"AS")
                .and_then(Object::as_name)
                .map(|n| n.as_bytes().to_vec()),
            Some(b"Off".to_vec())
        );
    }
}

/// A printable Polygon (forbidden at 1b only), a Movie (forbidden at every
/// level) and a translucent Square.
fn forbidden_annotations() -> Vec<u8> {
    build(
        &[
            (
                5,
                "<< /Type /Annot /Subtype /Polygon /Rect [10 10 50 50] /F 4 \
                 /Vertices [10 10 50 10 30 50] /AP << /N 7 0 R >> >>",
            ),
            (
                6,
                "<< /Type /Annot /Subtype /Movie /Rect [60 60 90 90] /F 4 /Movie << /F (m.mov) >> >>",
            ),
            (
                7,
                "<< /Type /XObject /Subtype /Form /BBox [0 0 40 40] /Length 3 >>\nstream\n0 g\nendstream",
            ),
            (
                8,
                "<< /Type /Annot /Subtype /Square /Rect [100 100 150 150] /F 4 /CA 0.5 \
                 /AP << /N 7 0 R >> >>",
            ),
        ],
        "",
        "/Annots [5 0 R 6 0 R 8 0 R]",
    )
}

#[test]
fn forbidden_annotations_are_burned_or_deleted_and_translucency_removed_at_1b() {
    let mut s = session(forbidden_annotations());
    let before: Vec<String> = validate_pdfa(&s.view(), PdfaLevel::A1b)
        .preflight
        .findings
        .iter()
        .map(|f| format!("{}: {}", f.rule_id, f.message))
        .collect();
    for row in ["IA-1", "IA-3"] {
        assert!(
            trips(before.clone(), row),
            "the fixture trips {row}: {before:?}"
        );
    }
    let keep = conversion().with_keep_partial(true);
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A1b, &keep)
        .expect("runs");
    for row in ["IA-1", "IA-3"] {
        assert!(
            !trips(failures(&report), row),
            "{row}: {:?}",
            failures(&report)
        );
    }
    let said = |needle: &str| report.disclosures.iter().any(|l| l.contains(needle));
    assert!(said("now page content"), "{:?}", report.disclosures);
    assert!(
        said("/Movie annotation (6 0 R) is forbidden and was deleted"),
        "{:?}",
        report.disclosures
    );
    assert!(said("now drawn opaque"), "{:?}", report.disclosures);
}

#[test]
fn a_subtype_permitted_at_2b_is_kept() {
    let mut s = session(forbidden_annotations());
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A2b, &conversion().with_keep_partial(true))
        .expect("runs");
    assert!(
        !report
            .disclosures
            .iter()
            .any(|l| l.contains("now page content"))
    );
    assert!(!report.disclosures.iter().any(|l| l.contains("opaque")));
    assert!(
        s.value(pdfcer_model::object::ObjId::new(5, 0))
            .is_some_and(|o| o.as_dict().is_some())
    );
}

#[test]
fn a_missing_markup_appearance_is_generated_and_disclosed() {
    let pdf = build(
        &[(
            5,
            "<< /Type /Annot /Subtype /Square /Rect [10 10 60 60] /F 4 /C [1 0 0] /Border [0 0 2] >>",
        )],
        "",
        "/Annots [5 0 R]",
    );
    let mut s = session(pdf);
    let before: Vec<String> = validate_pdfa(&s.view(), PdfaLevel::A2b)
        .preflight
        .findings
        .iter()
        .map(|f| format!("{}: {}", f.rule_id, f.message))
        .collect();
    assert!(
        trips(before.clone(), "IA-7"),
        "the fixture trips IA-7: {before:?}"
    );
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A2b, &conversion().with_keep_partial(true))
        .expect("runs");
    assert!(!trips(failures(&report), "IA-7"), "{:?}", failures(&report));
    assert!(
        report
            .disclosures
            .iter()
            .any(|l| l.contains("had no appearance")),
        "{:?}",
        report.disclosures
    );
}

/// A translucent markup with no appearance: the generated one carries the
/// `/CA` where transparency is allowed, and is opaque at 1b, which forbids it.
#[test]
fn a_generated_appearance_is_opaque_at_1b_and_carries_ca_at_2b() {
    for (level, translucent) in [(PdfaLevel::A1b, false), (PdfaLevel::A2b, true)] {
        let pdf = build(
            &[(
                5,
                "<< /Type /Annot /Subtype /Square /Rect [10 10 60 60] /F 4 /C [1 0 0] \
                 /Border [0 0 2] /CA 0.5 >>",
            )],
            "",
            "/Annots [5 0 R]",
        );
        let mut s = session(pdf);
        s.output_mut()
            .pdfa()
            .convert_to_pdfa(level, &conversion().with_keep_partial(true))
            .expect("runs");
        let saved = s.to_full_bytes(&Default::default()).expect("saves").0;
        let has = |needle: &[u8]| saved.windows(needle.len()).any(|w| w == needle);
        assert!(has(b"/AP"), "{level:?}: an appearance was generated");
        assert_eq!(has(b"/Transparency"), translucent, "{level:?}");
    }
}

/// A look pdfcer drew at its `/CA` is a transparency group: 1b, which forbids
/// one (ISO 19005-1 6.4), gets the opaque look back; 2b keeps the group.
#[test]
fn an_authored_translucent_appearance_is_opaque_at_1b_and_kept_at_2b() {
    use pdfcer_forms::annot_author::{Color, MarkupSpec};
    for (level, translucent) in [(PdfaLevel::A1b, false), (PdfaLevel::A2b, true)] {
        let mut s = session(build(&[], "", ""));
        let spec = MarkupSpec::Square {
            rect: pdfcer_model::page_tree::Rect {
                llx: 10.0,
                lly: 10.0,
                urx: 60.0,
                ury: 60.0,
            },
            border: Some(Color::Rgb(0.0, 0.0, 1.0)),
            interior: None,
            border_width: 2.0,
            border_effect: None,
        };
        let options = pdfcer_core::edit::MarkupOptions {
            opacity: Some(0.5),
            ..Default::default()
        };
        s.annotations_mut()
            .add_markup_with(0, &spec, &options)
            .expect("authors");
        let authored = s.to_full_bytes(&Default::default()).expect("saves").0;
        let has = |bytes: &[u8], needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
        assert!(has(&authored, b"/Transparency"), "authored as a group");
        s.output_mut()
            .pdfa()
            .convert_to_pdfa(level, &conversion().with_keep_partial(true))
            .expect("runs");
        let saved = s.to_full_bytes(&Default::default()).expect("saves").0;
        assert!(has(&saved, b"/AP"), "{level:?}: the appearance is kept");
        assert_eq!(has(&saved, b"/Transparency"), translucent, "{level:?}");
        assert_eq!(has(&saved, b"pdfceGs1"), translucent, "{level:?}");
    }
}

/// One attachment, `data.csv`, with only `/F`, no MIME type, no
/// relationship and no `/AF`.
fn attached() -> Vec<u8> {
    build(
        &[
            (5, "<< /Type /Filespec /F (data.csv) /EF << /F 6 0 R >> >>"),
            (
                6,
                "<< /Type /EmbeddedFile /Length 5 >>\nstream\na,b,c\nendstream",
            ),
        ],
        "/Names << /EmbeddedFiles << /Names [(data.csv) 5 0 R] >> >>",
        "",
    )
}

#[test]
fn attachment_keys_are_supplied_at_3b_and_disclosed() {
    let mut s = session(attached());
    let rows = ["EO-3", "EO-5", "EO-6", "EO-7"];
    let before: Vec<String> = validate_pdfa(&s.view(), PdfaLevel::A3b)
        .preflight
        .findings
        .iter()
        .map(|f| format!("{}: {}", f.rule_id, f.message))
        .collect();
    for row in rows {
        assert!(
            trips(before.clone(), row),
            "the fixture trips {row}: {before:?}"
        );
    }
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A3b, &conversion().with_keep_partial(true))
        .expect("runs");
    for row in rows {
        assert!(
            !trips(failures(&report), row),
            "{row}: {:?}",
            failures(&report)
        );
    }
    assert!(
        report
            .disclosures
            .iter()
            .any(|l| l.contains("6 0 R as text/csv")),
        "{:?}",
        report.disclosures
    );
    let af = catalog(&s).get(b"AF").cloned();
    assert!(
        matches!(&af, Some(Object::Array(a)) if a.contains(&Object::Reference(pdfcer_model::object::ObjId::new(5, 0)))),
        "{af:?}"
    );
}

#[test]
fn at_2b_only_the_file_names_are_supplied() {
    let mut s = session(attached());
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A2b, &conversion().with_keep_partial(true))
        .expect("runs");
    assert!(!trips(failures(&report), "EO-3"), "{:?}", failures(&report));
    assert!(catalog(&s).get(b"AF").is_none());
    assert!(!report.disclosures.iter().any(|l| l.contains("MIME")));
}

#[test]
fn a_1b_attachment_is_kept_and_refused_by_default() {
    let mut s = session(attached());
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A1b, &conversion())
        .expect("runs");
    assert!(!report.claimed);
    assert!(trips(failures(&report), "EO-1"), "{:?}", failures(&report));
    assert!(
        report
            .disclosures
            .iter()
            .any(|l| l.contains("not allowed in PDF/A-1b and were kept")),
        "{:?}",
        report.disclosures
    );
}

#[test]
fn removing_attachments_clears_eo_1_and_2_at_1b() {
    let mut s = session(attached());
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(
            PdfaLevel::A1b,
            &conversion()
                .with_keep_partial(true)
                .with_remove_attachments(true),
        )
        .expect("runs");
    for row in ["EO-1", "EO-2"] {
        assert!(
            !trips(failures(&report), row),
            "{row}: {:?}",
            failures(&report)
        );
    }
    assert!(
        report
            .disclosures
            .iter()
            .any(|l| l.contains("Removed the embedded file of attachment \"data.csv\" (5 0 R)")),
        "{:?}",
        report.disclosures
    );
}

#[test]
fn removing_attachments_at_2b_drops_a_non_pdf_file() {
    let mut s = session(attached());
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(
            PdfaLevel::A2b,
            &conversion()
                .with_keep_partial(true)
                .with_remove_attachments(true),
        )
        .expect("runs");
    assert!(!trips(failures(&report), "EO-4"), "{:?}", failures(&report));
    assert!(
        report
            .disclosures
            .iter()
            .any(|l| l.contains("this is not a PDF")),
        "{:?}",
        report.disclosures
    );
}

/// An AcroForm with one XFA packet; `needs` adds `/NeedsRendering true`.
fn xfa_form(needs: bool) -> Vec<u8> {
    let flag = if needs { "/NeedsRendering true" } else { "" };
    build(
        &[
            (5, "<< /Length 7 >>\nstream\n<xdp/>\nendstream"),
            (6, "<< /Fields [] /XFA 5 0 R >>"),
        ],
        &format!("/AcroForm 6 0 R {flag}"),
        "",
    )
}

#[test]
fn a_static_xfa_form_keeps_its_acroform_and_loses_the_xfa() {
    let mut s = session(xfa_form(false));
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A2b, &conversion())
        .expect("runs");
    for row in ["IA-13", "IA-14"] {
        assert!(
            !trips(failures(&report), row),
            "{row}: {:?}",
            failures(&report)
        );
    }
    assert!(report.claimed, "{:?}", failures(&report));
    let Some(Object::Dict(acro)) = s.value(pdfcer_model::object::ObjId::new(6, 0)).cloned() else {
        panic!("acroform");
    };
    assert!(!acro.contains_key(b"XFA"));
    assert!(
        report
            .disclosures
            .iter()
            .any(|l| l.contains("XFA form data was removed")),
        "{:?}",
        report.disclosures
    );
}

#[test]
fn a_dynamic_xfa_form_is_disclosed_and_left_for_the_validation() {
    let mut s = session(xfa_form(true));
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A2b, &conversion())
        .expect("runs");
    assert!(!report.claimed);
    assert!(trips(failures(&report), "IA-13"), "{:?}", failures(&report));
    assert!(
        report
            .disclosures
            .iter()
            .any(|l| l.contains("dynamic XFA form")),
        "{:?}",
        report.disclosures
    );
}

/// Paints the page opaque, counting its calls.
#[derive(Default)]
struct Opaque {
    calls: std::cell::Cell<usize>,
}

impl pdfcer_preflight::transparency::TransparencyFlattener for Opaque {
    fn flatten_page(
        &self,
        _view: &pdfcer_model::view::DocumentView<'_>,
        _page: usize,
        _options: &pdfcer_preflight::transparency::FlattenOptions,
    ) -> Result<
        pdfcer_preflight::transparency::FlattenedPage,
        pdfcer_preflight::transparency::FlattenFailure,
    > {
        use pdfcer_preflight::transparency::{FlattenMode, FlattenedPage};
        self.calls.set(self.calls.get() + 1);
        let mut page = FlattenedPage::new(FlattenMode::Rebuilt);
        page.content = b"0.5 0.5 1 rg 10 10 50 50 re f".to_vec();
        page.vector_regions = 1;
        Ok(page)
    }
}

/// A page with a transparency group (TG-3 at 1b).
fn translucent() -> Vec<u8> {
    build(&[], "", "/Group << /S /Transparency /CS /DeviceRGB >>")
}

fn transparency_rows(report: &PdfaConversionReport) -> Vec<String> {
    failures(report)
        .into_iter()
        .filter(|f| f.starts_with("PAI-TG-"))
        .collect()
}

#[test]
fn at_1b_transparency_is_flattened_and_the_claim_written() {
    let mut s = session(translucent());
    let before = validate_pdfa(&s.view(), PdfaLevel::A1b);
    assert!(
        before
            .preflight
            .findings
            .iter()
            .any(|f| f.rule_id.starts_with("PAI-TG-") && f.severity == Severity::Error),
        "the fixture uses transparency"
    );
    let flattener = Opaque::default();
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa_using(
            PdfaLevel::A1b,
            &conversion(),
            PdfaEngines::new().with_flattener(&flattener),
        )
        .expect("runs");
    assert_eq!(flattener.calls.get(), 1);
    assert!(
        transparency_rows(&report).is_empty(),
        "{:?}",
        failures(&report)
    );
    assert!(report.claimed, "{:?}", failures(&report));
    let flat = report.flatten.as_ref().expect("flatten report");
    assert_eq!(flat.pages.len(), 1);
    assert!(
        report
            .steps
            .iter()
            .any(|l| l == "Flattened transparency on 1 of 1 page(s)."),
        "{:?}",
        report.steps
    );
    assert_eq!(s.history_mut().undo(), Some(CommandKind::ConvertToPdfa));
}

#[test]
fn at_2b_the_flattener_is_not_used() {
    let mut s = session(translucent());
    let flattener = Opaque::default();
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa_using(
            PdfaLevel::A2b,
            &conversion(),
            PdfaEngines::new().with_flattener(&flattener),
        )
        .expect("runs");
    assert_eq!(flattener.calls.get(), 0);
    assert!(report.flatten.is_none());
    assert!(
        transparency_rows(&report).is_empty(),
        "{:?}",
        failures(&report)
    );
}

#[test]
fn without_a_flattener_1b_transparency_still_fails() {
    let mut s = session(translucent());
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A1b, &conversion())
        .expect("runs");
    assert!(report.flatten.is_none());
    assert!(!report.claimed);
    assert!(!transparency_rows(&report).is_empty());
}

#[test]
fn remove_signatures_strips_a_certified_document_and_claims() {
    let sig = "<< /Type /Sig /Filter /Adobe.PPKLite /ByteRange [0 1 2 3] /Contents <00> \
               /Reference [<< /Type /SigRef /TransformMethod /DocMDP \
               /TransformParams << /P 1 >> >>] >>";
    let field = "<< /FT /Sig /T (s) /V 7 0 R >>";
    let bytes = build(
        &[(7, sig), (8, field)],
        "/AcroForm << /Fields [8 0 R] /SigFlags 3 >> /Perms << /DocMDP 7 0 R >>",
        "",
    );
    let mut s = session(bytes);
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A2b, &conversion().with_remove_signatures(true))
        .expect("converts");
    assert!(report.claimed, "{:?}", report.disclosures);
    assert_eq!(s.signing().signature_census().signatures, 0);
    let cat = catalog(&s);
    assert!(cat.get(b"Perms").is_none());
    let acro = cat
        .get(b"AcroForm")
        .and_then(Object::as_dict)
        .expect("form");
    assert!(acro.get(b"SigFlags").is_none());
    let field_ref = Object::Reference(pdfcer_model::object::ObjId::new(8, 0));
    let graph = s.graph();
    let field = graph.resolve(&field_ref).as_dict().expect("field");
    assert!(field.get(b"V").is_none());
    for want in ["Removed the signature of field s", "certification"] {
        assert!(
            report.disclosures.iter().any(|d| d.contains(want)),
            "{want}: {:?}",
            report.disclosures
        );
    }
    assert!(!report.disclosures.iter().any(|d| d.contains("invalidates")));
    assert_eq!(s.history_mut().undo(), Some(CommandKind::ConvertToPdfa));
    assert_eq!(s.signing().signature_census().signatures, 1);
}

/// Widgets with no `/AP` and no `/NeedAppearances` (IA-12): a filled text
/// field (5), an empty one (7), a ticked check box (8), a push button (10),
/// an unsigned signature box (11) and a radio button with no state (12).
fn bare_widgets() -> Vec<u8> {
    let w = "/Type /Annot /Subtype /Widget /P 3 0 R /F 4";
    build(
        &[
            (
                5,
                &format!(
                    "<< {w} /FT /Tx /T (a) /V (Ada) /Rect [10 10 110 30] /DA (/Helv 10 Tf 0 g) >>"
                ),
            ),
            (
                6,
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica \
                 /Encoding /WinAnsiEncoding >>",
            ),
            (7, &format!("<< {w} /FT /Tx /T (b) /Rect [10 40 110 60] >>")),
            (
                8,
                &format!("<< {w} /FT /Btn /T (c) /V /Yes /Rect [10 70 24 84] >>"),
            ),
            (
                10,
                &format!("<< {w} /FT /Btn /Ff 65536 /T (d) /Rect [40 70 90 90] >>"),
            ),
            (
                11,
                &format!("<< {w} /FT /Sig /T (e) /Rect [10 100 110 130] >>"),
            ),
            (
                12,
                &format!("<< {w} /FT /Btn /Ff 32768 /T (f) /Rect [100 70 114 84] >>"),
            ),
        ],
        "/AcroForm << /Fields [5 0 R 7 0 R 8 0 R 10 0 R 11 0 R 12 0 R] \
         /DR << /Font << /Helv 6 0 R >> >> /DA (/Helv 0 Tf 0 g) >>",
        "/Annots [5 0 R 7 0 R 8 0 R 10 0 R 11 0 R 12 0 R]",
    )
}

#[test]
fn widgets_without_an_appearance_get_one_and_are_disclosed() {
    use pdfcer_model::object::ObjId;
    let mut s = session(bare_widgets());
    let before: Vec<String> = validate_pdfa(&s.view(), PdfaLevel::A1b)
        .preflight
        .findings
        .iter()
        .map(|f| format!("{}: {}", f.rule_id, f.message))
        .collect();
    let ia12_before = before.iter().filter(|f| f.contains("IA-12:")).count();
    assert_eq!(ia12_before, 6, "every widget trips IA-12: {before:?}");
    let keep = conversion().with_keep_partial(true);
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A1b, &keep)
        .expect("runs");
    let widget = |n: u32| {
        s.value(ObjId::new(n, 0))
            .and_then(Object::as_dict)
            .cloned()
            .expect("widget")
    };
    for n in [5, 7, 8, 10, 11] {
        let ap = widget(n).get(b"AP").and_then(Object::as_dict).cloned();
        assert!(
            ap.is_some_and(|ap| ap.contains_key(b"N")),
            "{n} 0 R has /AP /N"
        );
    }
    assert!(
        !widget(12).contains_key(b"AP"),
        "the stateless radio is left"
    );
    let name = |d: &pdfcer_model::object::Dict| {
        d.get(b"AS")
            .and_then(Object::as_name)
            .map(|n| n.as_bytes().to_vec())
    };
    assert_eq!(
        name(&widget(8)),
        Some(b"Yes".to_vec()),
        "/V selects the on state"
    );
    let check_states = widget(8)
        .get(b"AP")
        .and_then(Object::as_dict)
        .and_then(|ap| ap.get(b"N"))
        .and_then(Object::as_dict)
        .cloned()
        .expect("a check box /N is a state dictionary");
    assert!(check_states.contains_key(b"Yes") && check_states.contains_key(b"Off"));
    let push = widget(10);
    let push_n = push
        .get(b"AP")
        .and_then(Object::as_dict)
        .and_then(|ap| ap.get(b"N"))
        .and_then(Object::as_dict)
        .cloned()
        .expect("IA-9: a push button /N is a state dictionary");
    let state = name(&push).expect("/AS");
    assert!(push_n.contains_key(&state[..]), "/AS names a state /N has");
    let lines = report.steps.join("\n") + "\n" + &report.disclosures.join("\n");
    for want in [
        "Generated 1 field appearance(s).",
        "Drew 2 check box or button appearance(s).",
        "Gave 2 widget(s) an empty appearance.",
        "Radio button 12 0 R has no appearance",
    ] {
        assert!(lines.contains(want), "{want}: {lines}");
    }
    let ia12: Vec<String> = failures(&report)
        .into_iter()
        .filter(|f| f.split(':').next().is_some_and(|id| id.ends_with("IA-12")))
        .collect();
    assert_eq!(ia12.len(), 1, "only the radio still trips IA-12: {ia12:?}");
}

/// §12.7.4.2.4: `/V` names the selected kid's on state. A lone radio takes
/// it; a two-kid field cannot say which kid `/V` belongs to, so both stay.
#[test]
fn a_lone_radio_takes_its_on_state_from_the_field_value() {
    use pdfcer_model::object::ObjId;
    let w = "/Type /Annot /Subtype /Widget /P 3 0 R /F 4";
    let bytes = build(
        &[
            (
                5,
                &format!("<< {w} /FT /Btn /Ff 32768 /T (r) /V /Pick /Rect [10 10 24 24] >>"),
            ),
            (
                6,
                "<< /FT /Btn /Ff 32768 /T (g) /V /A /Kids [7 0 R 8 0 R] >>",
            ),
            (7, &format!("<< {w} /Parent 6 0 R /Rect [40 10 54 24] >>")),
            (8, &format!("<< {w} /Parent 6 0 R /Rect [60 10 74 24] >>")),
        ],
        "/AcroForm << /Fields [5 0 R 6 0 R] >>",
        "/Annots [5 0 R 7 0 R 8 0 R]",
    );
    let mut s = session(bytes);
    let keep = conversion().with_keep_partial(true);
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A2b, &keep)
        .expect("runs");
    let widget = |n: u32| {
        s.value(ObjId::new(n, 0))
            .and_then(Object::as_dict)
            .cloned()
            .expect("widget")
    };
    let lone = widget(5);
    let states = lone
        .get(b"AP")
        .and_then(Object::as_dict)
        .and_then(|ap| ap.get(b"N"))
        .and_then(Object::as_dict)
        .cloned()
        .expect("a radio /N is a state dictionary");
    assert!(states.contains_key(b"Pick") && states.contains_key(b"Off"));
    assert_eq!(
        lone.get(b"AS")
            .and_then(Object::as_name)
            .map(|n| n.as_bytes()),
        Some(b"Pick".as_slice()),
        "/V selects it"
    );
    for n in [7, 8] {
        assert!(!widget(n).contains_key(b"AP"), "{n} 0 R is left");
    }
    let lines = report.disclosures.join("\n");
    assert!(
        lines.contains("Radio button 7 0 R has no appearance"),
        "{lines}"
    );
    assert!(
        lines.contains("pdfcer drew its own check box or"),
        "{lines}"
    );
}

#[test]
fn a_direct_widget_is_moved_into_an_object_and_given_an_appearance() {
    let bytes = build(
        &[],
        "",
        "/Annots [<< /Type /Annot /Subtype /Widget /F 4 /Rect [10 10 60 30] >>]",
    );
    let mut s = session(bytes);
    let ia12 = |r: &PdfaConversionReport| {
        failures(r)
            .into_iter()
            .filter(|f| f.split(':').next().is_some_and(|id| id.ends_with("IA-12")))
            .count()
    };
    let keep = conversion().with_keep_partial(true);
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A1b, &keep)
        .expect("runs");
    let page = s
        .value(pdfcer_model::object::ObjId::new(3, 0))
        .and_then(Object::as_dict)
        .cloned()
        .expect("page");
    let annots = page
        .get(b"Annots")
        .and_then(Object::as_array)
        .expect("/Annots");
    let id = annots[0]
        .as_reference()
        .expect("the widget is now indirect");
    let widget = s.value(id).and_then(Object::as_dict).expect("widget");
    let ap = widget.get(b"AP").and_then(Object::as_dict).expect("/AP");
    assert!(ap.contains_key(b"N"), "IA-12: /AP /N");
    let lines = report.steps.join("\n");
    assert!(
        lines.contains("Moved 1 widget(s) stored inline"),
        "the move is reported: {lines}"
    );
    assert!(lines.contains("Gave 1 widget(s) an empty appearance."));
    assert_eq!(ia12(&report), 0, "nothing trips IA-12");
    assert_eq!(s.history_mut().undo(), Some(CommandKind::ConvertToPdfa));
    let restored = s
        .value(pdfcer_model::object::ObjId::new(3, 0))
        .and_then(Object::as_dict)
        .and_then(|p| p.get(b"Annots"))
        .and_then(Object::as_array)
        .map(|a| a[0].as_dict().is_some());
    assert_eq!(restored, Some(true), "undo restores the inline widget");
}

#[test]
fn a_callout_with_a_malformed_cl_gets_its_box_as_an_appearance() {
    let bytes = build(
        &[(
            5,
            "<< /Type /Annot /Subtype /FreeText /F 4 /Rect [20 20 180 80] \
             /IT /FreeTextCallout /CL [30 30 60] /DA (/Helv 10 Tf 0 g) /Contents (Note) >>",
        )],
        "",
        "/Annots [5 0 R]",
    );
    let mut s = session(bytes);
    let keep = conversion().with_keep_partial(true);
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A2b, &keep)
        .expect("runs");
    let annot = s
        .value(pdfcer_model::object::ObjId::new(5, 0))
        .and_then(Object::as_dict)
        .cloned()
        .expect("callout");
    let ap = annot.get(b"AP").and_then(Object::as_dict).expect("/AP");
    assert!(ap.contains_key(b"N"), "IA-7: /AP /N");
    let lines = report.disclosures.join("\n");
    assert!(
        lines.contains("callout line (/CL) not drawn"),
        "the dropped line is disclosed: {lines}"
    );
}

/// `attached()` with the file specification written inline in the name tree.
fn attached_inline() -> Vec<u8> {
    build(
        &[(
            6,
            "<< /Type /EmbeddedFile /Length 5 >>\nstream\na,b,c\nendstream",
        )],
        "/Names << /EmbeddedFiles << /Names [(data.csv) \
         << /Type /Filespec /F (data.csv) /EF << /F 6 0 R >> >>] >> >>",
        "",
    )
}

#[test]
fn an_inline_file_specification_is_moved_and_settled_at_3b() {
    let mut s = session(attached_inline());
    let rows = ["EO-3", "EO-6", "EO-7"];
    let before: Vec<String> = validate_pdfa(&s.view(), PdfaLevel::A3b)
        .preflight
        .findings
        .iter()
        .map(|f| format!("{}: {}", f.rule_id, f.message))
        .collect();
    for row in ["EO-3", "EO-6"] {
        assert!(
            trips(before.clone(), row),
            "the fixture trips {row}: {before:?}"
        );
    }
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(PdfaLevel::A3b, &conversion().with_keep_partial(true))
        .expect("runs");
    for row in rows {
        assert!(
            !trips(failures(&report), row),
            "{row}: {:?}",
            failures(&report)
        );
    }
    assert!(
        report
            .steps
            .iter()
            .any(|l| l.contains("Moved 1 attachment file specification(s) stored inline")),
        "{:?}",
        report.steps
    );
    let af = catalog(&s).get(b"AF").cloned();
    assert!(
        matches!(&af, Some(Object::Array(a)) if a.iter().all(|o| o.as_reference().is_some()) && a.len() == 1),
        "{af:?}"
    );
}

/// An inline specification only the catalog `/AF` holds, which dropping
/// the `/EmbeddedFiles` tree cannot reach.
fn associated_inline() -> Vec<u8> {
    build(
        &[(
            6,
            "<< /Type /EmbeddedFile /Length 5 >>\nstream\na,b,c\nendstream",
        )],
        "/AF [<< /Type /Filespec /F (data.csv) /EF << /F 6 0 R >> >>]",
        "",
    )
}

#[test]
fn an_inline_file_specification_is_removed_at_1b() {
    let mut s = session(associated_inline());
    let report = s
        .output_mut()
        .pdfa()
        .convert_to_pdfa(
            PdfaLevel::A1b,
            &conversion()
                .with_keep_partial(true)
                .with_remove_attachments(true),
        )
        .expect("runs");
    for row in ["EO-1", "EO-2"] {
        assert!(
            !trips(failures(&report), row),
            "{row}: {:?}",
            failures(&report)
        );
    }
}
