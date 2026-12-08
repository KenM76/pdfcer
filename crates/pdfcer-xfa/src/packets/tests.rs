#![allow(clippy::unwrap_used, clippy::indexing_slicing)] // a panic here is the test failing

use super::*;
use pdfcer_forms::test_support::build_pdf_bytes;

fn build_pdf(objects: &[(u32, &str)]) -> pdfcer_model::document::Document {
    pdfcer_model::document::Document::from_bytes(build_pdf_bytes(objects)).unwrap()
}

fn stream(body: &str) -> String {
    format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len())
}

fn doc_with(xfa: &str, extra: &[(u32, String)]) -> pdfcer_model::document::Document {
    let catalog =
        format!("<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [] /XFA {xfa} >> >>");
    let mut objects: Vec<(u32, String)> = vec![
        (1, catalog),
        (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned()),
        (
            3,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] >>".to_owned(),
        ),
    ];
    objects.extend_from_slice(extra);
    let refs: Vec<(u32, &str)> = objects.iter().map(|(n, b)| (*n, b.as_str())).collect();
    build_pdf(&refs)
}

const XDP: &str = r#"<?xml version="1.0"?><xdp:xdp xmlns:xdp="http://ns.adobe.com/xdp/"><template xmlns="http://www.xfa.org/schema/xfa-template/3.3/"><subform/></template><xfa:datasets xmlns:xfa="http://www.xfa.org/schema/xfa-data/1.0/"/></xdp:xdp>"#;

#[test]
fn a_single_stream_splits_into_its_packets() {
    let doc = doc_with("4 0 R", &[(4, stream(XDP))]);
    let xdp = read_xdp(&doc.view()).unwrap().unwrap();
    let names: Vec<&str> = xdp.packets().iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["template", "datasets"]);
    assert!(
        xdp.packets()[0]
            .namespace
            .as_deref()
            .unwrap()
            .starts_with("http://www.xfa.org/schema/xfa-template/")
    );
    assert_eq!(
        xdp.packet_text("template"),
        Some(
            r#"<template xmlns="http://www.xfa.org/schema/xfa-template/3.3/"><subform/></template>"#
        )
    );
}

#[test]
fn an_array_concatenates_and_trusts_the_element_over_the_label() {
    let (a, rest) = XDP.split_at(XDP.find("<template").unwrap());
    let (b, c) = rest.split_at(rest.find("<xfa:datasets").unwrap());
    let doc = doc_with(
        "[(preamble) 4 0 R (config) 5 0 R (postamble) 6 0 R]",
        &[(4, stream(a)), (5, stream(b)), (6, stream(c))],
    );
    let xdp = read_xdp(&doc.view()).unwrap().unwrap();
    assert!(xdp.packet_text("template").is_some());
    assert!(xdp.packet_text("config").is_none());
}

#[test]
fn each_source_maps_its_stream_to_its_text() {
    let (a, rest) = XDP.split_at(XDP.find("<template").unwrap());
    let (b, c) = rest.split_at(rest.find("<xfa:datasets").unwrap());
    let doc = doc_with(
        "[(preamble) 4 0 R (template) 5 0 R (postamble) 6 0 R]",
        &[(4, stream(a)), (5, stream(b)), (6, stream(c))],
    );
    let (xdp, sources) = read_xdp_sources(&doc.view()).unwrap().unwrap();
    let got: Vec<(u32, &str)> = sources
        .iter()
        .map(|s| (s.id.unwrap().num, &xdp.text()[s.text.clone()]))
        .collect();
    assert_eq!(got, [(4, a), (5, b), (6, c)]);

    // A UTF-8 BOM is not text; the first range starts after it.
    let bom = format!("\u{FEFF}{XDP}");
    let doc = doc_with("4 0 R", &[(4, stream(&bom))]);
    let (xdp, sources) = read_xdp_sources(&doc.view()).unwrap().unwrap();
    assert_eq!(&xdp.text()[sources[0].text.clone()], XDP);

    // UTF-16 text offsets are not stream bytes: no sources.
    let mut hex = String::from("FEFF");
    for u in XDP.encode_utf16() {
        hex.push_str(&format!("{u:04X}"));
    }
    hex.push('>');
    let obj = format!(
        "<< /Length {} /Filter /ASCIIHexDecode >>
stream
{hex}
endstream",
        hex.len()
    );
    let doc = doc_with("4 0 R", &[(4, obj)]);
    let (xdp, sources) = read_xdp_sources(&doc.view()).unwrap().unwrap();
    assert!(xdp.packet_text("template").is_some());
    assert!(sources.is_empty());
}

#[test]
fn no_xfa_layer_reads_as_none() {
    let doc = build_pdf(&[
        (1, "<< /Type /Catalog /Pages 2 0 R >>"),
        (2, "<< /Type /Pages /Kids [] /Count 0 >>"),
    ]);
    assert_eq!(read_xdp(&doc.view()), Ok(None));
}

#[test]
fn a_non_stream_packet_is_malformed() {
    let doc = doc_with("[(template) 42]", &[]);
    assert!(matches!(read_xdp(&doc.view()), Err(XfaError::Malformed(_))));
}

#[test]
fn a_dtd_is_refused() {
    let text = r#"<!DOCTYPE x [<!ENTITY a "aaaa">]><xdp:xdp xmlns:xdp="http://ns.adobe.com/xdp/">&a;</xdp:xdp>"#;
    assert!(matches!(parse_xdp(text.to_owned()), Err(XfaError::Xml(_))));
}

#[test]
fn deep_nesting_is_refused_before_parsing() {
    let n = MAX_XML_DEPTH + 1;
    let text = format!("{}{}", "<a>".repeat(n), "</a>".repeat(n));
    assert_eq!(parse_xdp(text), Err(XfaError::TooDeep));
}

#[test]
fn a_root_that_is_not_xdp_is_one_packet() {
    let xdp = parse_xdp("<template><subform/></template>".to_owned()).unwrap();
    assert_eq!(xdp.packets().len(), 1);
    assert_eq!(xdp.packets()[0].name, "template");
}

#[test]
fn utf16_with_a_bom_decodes() {
    let mut bytes = vec![0xFF, 0xFE];
    for u in "<template/>".encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    assert_eq!(text_of(&bytes).unwrap(), "<template/>");
    assert_eq!(text_of(&[0xC0, 0x80]), Err(XfaError::NotText));
}

#[test]
fn depth_skips_comments_quotes_and_self_closing_tags() {
    assert_eq!(nesting_depth("<a><b/><c x='>'><!-- <d><e> --></c></a>"), 2);
    assert_eq!(nesting_depth("<a><![CDATA[<b><c>]]><?pi <d>?></a>"), 1);
    assert_eq!(nesting_depth(""), 0);
}
