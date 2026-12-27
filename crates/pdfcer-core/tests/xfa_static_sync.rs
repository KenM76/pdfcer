//! AcroForm fills on a static-XFA hybrid write the bound XFA data in the
//! same undo step (pdfcer-gui request G343).

#![allow(clippy::unwrap_used, clippy::indexing_slicing)] // a panic here is the test failing

use pdfcer_core::edit::{CommandKind, EditSession, XfaSync};
use pdfcer_model::document::Document;
use pdfcer_model::writer::SaveOptions;
use pdfcer_xfa::{MergeOptions, merge_data, read_template, read_xdp};

const XDP: &str = r#"<xdp:xdp xmlns:xdp="http://ns.adobe.com/xdp/"><template xmlns="http://www.xfa.org/schema/xfa-template/3.3/"><subform name="form1"><subform><field name="Name"/><field name="Agree"><ui><checkButton/></ui><items><integer>1</integer><integer>0</integer></items></field><field name="Pin"/><field name="Size"><ui><choiceList/></ui><items><text>S</text><text>M</text></items></field></subform></subform></template><xfa:datasets xmlns:xfa="http://www.xfa.org/schema/xfa-data/1.0/"><xfa:data><form1><Name>old</Name><Agree>0</Agree><Pin/><Size>S</Size></form1></xfa:data></xfa:datasets></xdp:xdp>"#;

const NAME: &str = "form1[0].#subform[0].Name[0]";
const AGREE: &str = "form1[0].#subform[0].Agree[0]";

/// A one-page hybrid: text fields `Name`, `Pin` (password) and `Other`
/// (no template field), check box `Agree`, and the XDP as object 9.
fn pdf(catalog_extra: &str) -> Vec<u8> {
    let field = |t: &str, extra: &str| {
        format!("<< /FT {t} /Type /Annot /Subtype /Widget /Rect [0 0 50 10] /P 3 0 R {extra} >>")
    };
    let objects: Vec<String> = vec![
        format!(
            "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] /DA (/Helv 0 Tf 0 g) /XFA 9 0 R >> {catalog_extra} >>"
        ),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Annots [5 0 R 6 0 R 7 0 R 8 0 R 12 0 R] >>"
            .into(),
        "<< /T (form1[0]) /Kids [10 0 R] >>".into(),
        field("/Tx", "/T (Name[0]) /Parent 10 0 R /V (old)"),
        field(
            "/Btn",
            "/T (Agree[0]) /Parent 10 0 R /V /Off /AS /Off /AP << /N << /1 11 0 R /Off 11 0 R >> >>",
        ),
        field("/Tx", "/T (Pin[0]) /Parent 10 0 R /Ff 8192"),
        field("/Tx", "/T (Other[0]) /Parent 10 0 R"),
        format!("<< /Length {} >>\nstream\n{XDP}\nendstream", XDP.len()),
        "<< /T (#subform[0]) /Parent 4 0 R /Kids [5 0 R 6 0 R 7 0 R 8 0 R 12 0 R] >>".into(),
        "<< /Type /XObject /Subtype /Form /BBox [0 0 10 10] /Length 0 >>\nstream\n\nendstream"
            .into(),
        field("/Ch", "/T (Size[0]) /Parent 10 0 R /Ff 131072 /Opt [(S) (M)] /V (S)"),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn session(catalog_extra: &str) -> EditSession {
    EditSession::new(Document::from_bytes(pdf(catalog_extra)).unwrap())
}

/// The XFA data values, in template order, of `s` saved and reopened.
fn xfa_values(s: &EditSession) -> Vec<String> {
    let bytes = s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0;
    let doc = Document::from_bytes(bytes).unwrap();
    let xdp = read_xdp(&doc.view()).unwrap().unwrap();
    let template = read_template(&xdp).unwrap().unwrap();
    let merged = merge_data(&template, &xdp, &MergeOptions::new()).unwrap();
    merged.bound.into_iter().map(|b| b.value).collect()
}

#[test]
fn a_text_fill_writes_the_xfa_value_and_one_undo_restores_both() {
    let mut s = session("");
    assert_eq!(xfa_values(&s), ["old", "0", "", "S"]);
    let out = s.forms_mut().fill_text_field(NAME, "Ada").unwrap();
    assert!(matches!(out.xfa, XfaSync::Written(_)), "{:?}", out.xfa);
    assert!(!out.xfa_may_disagree);
    assert_eq!(xfa_values(&s), ["Ada", "0", "", "S"]);

    assert_eq!(s.history_mut().undo(), Some(CommandKind::FillTextField));
    assert_eq!(xfa_values(&s), ["old", "0", "", "S"]);
    assert!(
        s.history_mut().undo().is_none(),
        "the XFA write was part of the same step"
    );
}

#[test]
fn a_check_box_writes_the_check_buttons_on_and_off_values() {
    let mut s = session("");
    let out = s.forms_mut().set_button_state(AGREE, "1").unwrap();
    assert!(matches!(out.xfa, XfaSync::Written(_)), "{:?}", out.xfa);
    assert_eq!(xfa_values(&s), ["old", "1", "", "S"]);
    s.forms_mut().set_button_state(AGREE, "Off").unwrap();
    assert_eq!(xfa_values(&s), ["old", "0", "", "S"]);
}

#[test]
fn what_cannot_be_written_is_reported_and_left_alone() {
    let mut s = session("");
    let out = s
        .forms_mut()
        .fill_text_field("form1[0].#subform[0].Other[0]", "x")
        .unwrap();
    assert_eq!(out.xfa, XfaSync::NoTemplateField);
    assert!(out.xfa_may_disagree);

    let out = s
        .forms_mut()
        .fill_text_field("form1[0].#subform[0].Pin[0]", "1234")
        .unwrap();
    assert_eq!(out.xfa, XfaSync::PasswordWithheld);
    assert_eq!(xfa_values(&s), ["old", "0", "", "S"]);
}

#[test]
fn a_dynamic_form_is_not_kept_in_step() {
    let mut s = session("/NeedsRendering true");
    let out = s.forms_mut().fill_text_field(NAME, "Ada").unwrap();
    assert_eq!(out.xfa, XfaSync::NotApplicable);
    assert!(out.xfa_may_disagree);
    assert_eq!(xfa_values(&s), ["old", "0", "", "S"]);
}

#[test]
fn a_choice_writes_its_export_value() {
    let mut s = session("");
    let out = s
        .forms_mut()
        .set_choice_value("form1[0].#subform[0].Size[0]", &["M"])
        .unwrap();
    assert!(matches!(out.xfa, XfaSync::Written(_)), "{:?}", out.xfa);
    assert_eq!(xfa_values(&s), ["old", "0", "", "M"]);
}
