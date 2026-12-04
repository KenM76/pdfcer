//! Page-background fields that keep one value per page instance (Pass
//! 647.3g, decision 229): filled per instance, read back per page, laid
//! onto the right page, and refused where the per-page reading does not
//! apply.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)] // a panic here is the test failing

use pdfcer_core::document::Document;
use pdfcer_core::edit::{EditError, EditSession};
use pdfcer_core::xfa::{
    LayoutOptions, MergeOptions, MergedForm, PageBackgroundData, PaintOptions, XfaFieldRef,
    XfaFillError, layout_template, merge_data, paint_page, read_template, read_xdp,
};

use super::xfa_fill::{pdf, saved, session};

/// A page area `Page` holding `pg`, `hdr.num` and a global `g`, and a body
/// of three 80pt subforms that each take a 100pt content area of their own.
fn xdp(body_extra: &str, area_name: &str, data: &str) -> String {
    let area = if area_name.is_empty() {
        String::new()
    } else {
        format!(" name=\"{area_name}\"")
    };
    format!(
        r#"<xdp:xdp xmlns:xdp="http://ns.adobe.com/xdp/"><template xmlns="http://www.xfa.org/schema/xfa-template/3.3/"><subform name="form1" layout="tb"><pageSet><pageArea{area}><contentArea x="0pt" y="100pt" w="200pt" h="100pt"/><field name="pg" x="0pt" y="0pt" w="50pt" h="10pt"/><subform name="hdr" x="0pt" y="20pt" w="50pt" h="10pt"><field name="num" w="50pt" h="10pt"/></subform><field name="g" x="0pt" y="40pt" w="50pt" h="10pt"><bind match="global"/></field></pageArea></pageSet><subform name="b1" w="100pt" h="80pt"><field name="bf" w="50pt" h="10pt"/></subform><subform name="b2" w="100pt" h="80pt"/><subform name="b3" w="100pt" h="80pt"/>{body_extra}</subform></template>{data}</xdp:xdp>"#
    )
}

fn datasets(record: &str) -> String {
    format!(
        r#"<xfa:datasets xmlns:xfa="http://www.xfa.org/schema/xfa-data/1.0/"><xfa:data><form1>{record}</form1></xfa:data></xfa:datasets>"#
    )
}

fn doc_bytes(xdp: &str) -> Vec<u8> {
    pdf("4 0 R", &[("", xdp.as_bytes().to_vec())])
}

fn merged_with(bytes: Vec<u8>, opts: &MergeOptions) -> MergedForm {
    let doc = Document::from_bytes(bytes).unwrap();
    let xdp = read_xdp(&doc.view()).unwrap().unwrap();
    let template = read_template(&xdp).unwrap().unwrap();
    merge_data(&template, &xdp, opts).unwrap()
}

// Template paths from the `template` element: form1 is 0, pageSet 0.0,
// pageArea 0.0.0; its children are contentArea, pg, hdr, g.
const PG: [usize; 4] = [0, 0, 0, 1];
const NUM: [usize; 5] = [0, 0, 0, 2, 0];
const G: [usize; 4] = [0, 0, 0, 3];
const BF: [usize; 3] = [0, 1, 0];

fn at(path: &[usize], n: usize) -> XfaFieldRef {
    XfaFieldRef::new(path.to_vec()).with_page_instance(n)
}

fn fill(s: &mut EditSession, field: &XfaFieldRef, value: &str) -> Result<Vec<String>, EditError> {
    s.forms_mut()
        .fill_xfa_field_at(field, value, &MergeOptions::new())
        .map(|o| o.created)
}

/// `path`'s value on each laid page, `None` where the page has none.
fn per_page(form: &MergedForm, path: &[usize]) -> Vec<Option<String>> {
    let layout = layout_template(&form.template, &LayoutOptions::new()).unwrap();
    layout
        .pages
        .iter()
        .map(|p| {
            p.values
                .iter()
                .find(|v| v.path == path)
                .map(|v| v.value.clone())
        })
        .collect()
}

#[test]
fn three_page_instances_keep_three_values_through_save() {
    let mut s = session(doc_bytes(&xdp("", "Page", "")));
    for (n, v) in ["1", "2", "3"].iter().enumerate() {
        fill(&mut s, &at(&PG, n), v).unwrap();
    }
    let form = merged_with(saved(&s), &MergeOptions::new());
    let layout = layout_template(&form.template, &LayoutOptions::new()).unwrap();
    let instances: Vec<usize> = layout.pages.iter().map(|p| p.instance).collect();
    assert_eq!(instances, [0, 1, 2]);
    assert_eq!(
        per_page(&form, &PG),
        [Some("1".into()), Some("2".into()), Some("3".into())]
    );
    let datas: Vec<Vec<usize>> = form
        .template
        .page_values()
        .iter()
        .map(|v| v.data.clone())
        .collect();
    assert_eq!(datas.len(), 3, "three distinct data nodes");
    assert!(datas[0] != datas[1] && datas[1] != datas[2]);
    let opts = PaintOptions::new();
    let painted: Vec<Vec<u8>> = layout
        .pages
        .iter()
        .map(|p| paint_page(&form.template, p, &opts).content)
        .collect();
    assert!(
        painted[0] != painted[1] && painted[1] != painted[2],
        "each page paints its own value"
    );
}

#[test]
fn a_later_instance_first_pads_earlier_groups_and_nests_named_subforms() {
    let data = datasets("<b1><bf>b</bf></b1>");
    let mut s = session(doc_bytes(&xdp("", "Page", &data)));
    let created = fill(&mut s, &at(&NUM, 1), "x").unwrap();
    assert_eq!(created, ["Page", "Page", "hdr", "num"]);
    let bytes = saved(&s);
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("</b1><Page/><Page><hdr><num>x</num></hdr></Page></form1>"));
    let form = merged_with(bytes, &MergeOptions::new());
    assert_eq!(per_page(&form, &NUM), [None, Some("x".into()), None]);
}

#[test]
fn no_data_at_all_creates_the_record_named_as_the_root_subform() {
    let mut s = session(doc_bytes(&xdp("", "Page", "")));
    let created = fill(&mut s, &at(&PG, 0), "p").unwrap();
    assert_eq!(created, ["form1", "Page", "pg"]);
}

#[test]
fn an_existing_instance_value_is_rewritten_in_place() {
    let data = datasets("<Page><pg>a</pg></Page><Page><pg>b</pg></Page>");
    let mut s = session(doc_bytes(&xdp("", "Page", &data)));
    let created = fill(&mut s, &at(&PG, 1), "B").unwrap();
    assert!(created.is_empty());
    let bytes = saved(&s);
    let form = merged_with(bytes, &MergeOptions::new());
    assert_eq!(
        per_page(&form, &PG),
        [Some("a".into()), Some("B".into()), None]
    );
}

#[test]
fn a_global_field_on_the_page_background_stays_one_shared_value() {
    let mut s = session(doc_bytes(&xdp("", "Page", &datasets(""))));
    let out = s
        .forms_mut()
        .fill_xfa_field_at(&at(&G, 1), "shared", &MergeOptions::new())
        .unwrap();
    assert_eq!(out.created, ["g"]);
    let form = merged_with(saved(&s), &MergeOptions::new());
    assert_eq!(per_page(&form, &G), [None, None, None]);
    assert_eq!(form.value_at(&G), Some("shared"));
}

#[test]
fn a_per_page_field_needs_an_instance_and_a_body_field_refuses_one() {
    let mut s = session(doc_bytes(&xdp("", "Page", &datasets(""))));
    let none = s
        .forms_mut()
        .fill_xfa_field(&PG, "v", &MergeOptions::new())
        .unwrap_err();
    assert!(matches!(
        none,
        EditError::XfaFill(XfaFillError::PageInstanceRequired)
    ));
    let body = fill(&mut s, &at(&BF, 0), "v").unwrap_err();
    assert!(matches!(
        body,
        EditError::XfaFill(XfaFillError::NotPageBackground)
    ));
}

#[test]
fn a_body_container_named_as_the_page_area_collides() {
    let extra = r#"<subform name="Page"/>"#;
    let mut s = session(doc_bytes(&xdp(extra, "Page", &datasets(""))));
    let err = fill(&mut s, &at(&PG, 0), "v").unwrap_err();
    assert!(matches!(
        err,
        EditError::XfaFill(XfaFillError::PageDataCollision { ref name }) if name == "Page"
    ));
}

#[test]
fn the_unbound_setting_and_an_unnamed_page_area_bind_nothing() {
    let unbound = MergeOptions::new().with_page_background(PageBackgroundData::Unbound);
    let data = datasets("<Page><pg>a</pg></Page>");
    let mut s = session(doc_bytes(&xdp("", "Page", &data)));
    let err = s
        .forms_mut()
        .fill_xfa_field_at(&at(&PG, 0), "v", &unbound)
        .unwrap_err();
    assert!(matches!(err, EditError::XfaFill(XfaFillError::Unbound)));
    let form = merged_with(doc_bytes(&xdp("", "Page", &data)), &unbound);
    assert!(form.template.page_values().is_empty());

    let mut s = session(doc_bytes(&xdp("", "", &data)));
    let err = fill(&mut s, &at(&PG, 0), "v").unwrap_err();
    assert!(matches!(err, EditError::XfaFill(XfaFillError::Unbound)));
}

#[test]
fn filling_a_body_field_creates_no_page_groups() {
    let mut s = session(doc_bytes(&xdp("", "Page", &datasets(""))));
    s.forms_mut()
        .fill_xfa_field(&BF, "v", &MergeOptions::new())
        .unwrap();
    let bytes = saved(&s);
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        !text.contains("<Page"),
        "no per-page group without a per-page fill"
    );
    let form = merged_with(bytes, &MergeOptions::new());
    assert!(form.template.page_values().is_empty());
}

/// Each page instance of a page-background field is its own fillable
/// AcroForm field holding that page's value, through save and reopen
/// (Pass 647.3h); a global field on the page background stays one field.
#[test]
fn a_fillable_materialize_keeps_one_field_per_page_instance() {
    use pdfcer_core::edit::XfaSignatures;
    use pdfcer_core::forms::{FieldValue, parse_acroform};
    use pdfcer_core::writer::SaveOptions;
    use pdfcer_core::xfa::{FieldOutput, XfaFonts};

    let record = "<Page><pg>1</pg><hdr><num>a</num></hdr></Page>\
                  <Page><pg>2</pg><hdr><num>b</num></hdr></Page>\
                  <Page><pg>3</pg><hdr><num>c</num></hdr></Page><g>all</g>";
    let xdp_text = xdp("", "Page", &datasets(record));
    let bytes = crate::xfa_materialize::pdf_with(
        &xdp_text,
        crate::xfa_materialize::DYNAMIC,
        "",
        &["<< >>"],
    );
    let form = merged_with(bytes.clone(), &MergeOptions::new());
    let layout = layout_template(&form.template, &LayoutOptions::new()).unwrap();
    assert_eq!(layout.pages.len(), 3);
    let mut s = EditSession::new(Document::from_bytes(bytes).unwrap());
    let out = s
        .forms_mut()
        .materialize_merged_xfa(
            &form,
            &layout.pages,
            &PaintOptions::new().with_fields(FieldOutput::Fillable),
            &XfaFonts::new(),
            XfaSignatures::Refuse,
        )
        .unwrap();
    let reopened =
        Document::from_bytes(s.to_full_bytes(&SaveOptions::identity()).unwrap().0).unwrap();
    let acro = parse_acroform(&reopened).unwrap();
    let text = |name: &str| {
        let f = acro
            .field_by_name(name)
            .unwrap_or_else(|| panic!("no {name} among {} fields", out.fields_written));
        assert_eq!(f.widgets.len(), 1, "{name} has one widget");
        f.value.clone()
    };
    for (n, (pg, num)) in [("1", "a"), ("2", "b"), ("3", "c")].iter().enumerate() {
        assert_eq!(
            text(&format!("form1[0].Page[{n}].pg[0]")),
            FieldValue::Text(pg.as_bytes().to_vec())
        );
        assert_eq!(
            text(&format!("form1[0].Page[{n}].hdr[0].num[0]")),
            FieldValue::Text(num.as_bytes().to_vec())
        );
    }
    let g = acro.field_by_name("form1[0].g[0]").unwrap();
    assert_eq!(
        g.widgets.len(),
        3,
        "the global field is one field on three pages"
    );
    assert_eq!(g.value, FieldValue::Text(b"all".to_vec()));
}

#[test]
fn a_per_page_value_and_its_padding_are_not_counted_unbound() {
    let mut s = session(doc_bytes(&xdp("", "Page", "")));
    fill(&mut s, &at(&PG, 1), "2").unwrap();
    fill(&mut s, &at(&NUM, 2), "n").unwrap();
    let form = merged_with(saved(&s), &MergeOptions::new());
    assert_eq!(per_page(&form, &PG)[1], Some("2".into()));
    assert_eq!(form.unbound_values, 0);

    // A value no page-background field takes still counts.
    let data = datasets("<Page><stray>v</stray></Page>");
    let form = merged_with(doc_bytes(&xdp("", "Page", &data)), &MergeOptions::new());
    assert_eq!(form.unbound_values, 1);

    // Under the literal reading the per-page data binds nothing.
    let data = datasets("<Page><pg>1</pg></Page>");
    let opts = MergeOptions::new().with_page_background(PageBackgroundData::Unbound);
    let form = merged_with(doc_bytes(&xdp("", "Page", &data)), &opts);
    assert_eq!(form.unbound_values, 1);
}

#[test]
fn an_empty_record_placeholder_is_filled_not_duplicated() {
    // G349: Designer writes `<form1/>` as the data; an empty element is a
    // data value (XFA 3.3 p.150), so a fill must replace it with the record
    // instead of adding a second `form1` beside it.
    let empty = r#"<xfa:datasets xmlns:xfa="http://www.xfa.org/schema/xfa-data/1.0/"><xfa:data><form1/></xfa:data></xfa:datasets>"#;
    for (field, value) in [(at(&PG, 1), "2"), (XfaFieldRef::new(BF.to_vec()), "b")] {
        let mut s = session(doc_bytes(&xdp("", "Page", empty)));
        fill(&mut s, &field, value).unwrap();
        let bytes = saved(&s);
        let doc = Document::from_bytes(bytes.clone()).unwrap();
        let text = read_xdp(&doc.view()).unwrap().unwrap().text().to_owned();
        assert_eq!(text.matches("<form1").count(), 1, "one record: {text}");
        let form = merged_with(bytes, &MergeOptions::new());
        assert_eq!(form.unbound_values, 0, "{field:?} {text}");
    }
}
