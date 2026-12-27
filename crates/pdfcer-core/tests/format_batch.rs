//! `EditSession::format_texts` (request G227): many restyles as one command.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::time::Instant;

use pdfcer_core::edit::{CommandKind, EditSession};
use pdfcer_core::text_edit::{FormatBatchError, FormatOptions, FormatRequest};
use pdfcer_model::document::Document;
use pdfcer_model::span::ByteSpan;
use pdfcer_model::writer::SaveOptions;
use pdfcer_text::text_extract::{ExtractOptions, extract_page};

use crate::helvetica_page::build_pdf;

/// One line of three absolutely positioned pieces (so reflow shifts of
/// different requests land on the same `Tm`), then `rows` single-word lines.
fn content(rows: usize) -> String {
    let mut s = String::from(
        "BT /F1 12 Tf 1 0 0 1 72 760 Tm (Alpha) Tj 1 0 0 1 120 760 Tm (Beta) Tj \
         1 0 0 1 160 760 Tm (Gamma) Tj ET\n",
    );
    for i in 0..rows {
        let y = 740.0 - 3.0 * i as f64;
        s.push_str(&format!("BT /F1 10 Tf 1 0 0 1 72 {y} Tm (row{i}) Tj ET\n"));
    }
    s
}

fn spans(doc: &Document) -> Vec<ByteSpan> {
    let pages = pdfcer_model::page_tree::pages(doc).unwrap();
    let opts = ExtractOptions::default().with_provenance(true);
    let page = extract_page(doc, &pages[0], 0, &opts).unwrap();
    let mut out: Vec<ByteSpan> = Vec::new();
    for g in page.runs.iter().flat_map(|r| r.glyphs.iter()) {
        if let Some(p) = &g.provenance
            && !out.contains(&p.operator_span)
        {
            out.push(p.operator_span);
        }
    }
    out
}

fn session(rows: usize) -> EditSession {
    EditSession::new(Document::from_bytes(build_pdf(&content(rows))).unwrap())
}

fn saved(s: &EditSession) -> Vec<u8> {
    s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0
}

fn requests(rows: usize) -> Vec<FormatRequest> {
    spans(&Document::from_bytes(build_pdf(&content(rows))).unwrap())
        .into_iter()
        .map(|sp| FormatRequest::whole_operator(0, sp).drawn_size(6.0))
        .collect()
}

/// The result of `format_text` per request in descending span order.
fn sequential(rows: usize) -> (Vec<u8>, u128) {
    let mut s = session(rows);
    let mut reqs = requests(rows);
    reqs.sort_by_key(|r| std::cmp::Reverse(r.pinned_span.unwrap().start));
    let t = Instant::now();
    for (k, r) in reqs.iter().enumerate() {
        s.text_mut()
            .format_text(r, &FormatOptions::default())
            .unwrap();
        if k > 0 {
            assert!(s.history_mut().coalesce_last(2, CommandKind::FormatText));
        }
    }
    (saved(&s), t.elapsed().as_micros())
}

#[test]
fn batch_equals_sequential_and_undoes_in_one_step() {
    let mut s = session(4);
    let base = saved(&s);
    let reqs = requests(4);
    assert_eq!(reqs.len(), 7);
    let batch = s
        .text_mut()
        .format_texts(&reqs, &FormatOptions::default())
        .unwrap();
    assert!(batch.planned_once);
    assert_eq!(batch.reports.len(), 7);
    assert_eq!(batch.reports[1].size_change.map(|c| c.1), Some(6.0));
    assert_eq!(saved(&s), sequential(4).0);
    assert_eq!(s.history_mut().undo(), Some(CommandKind::FormatText));
    assert_eq!(saved(&s), base);
    assert_eq!(s.history_mut().undo(), None);
}

#[test]
fn refusal_names_the_request_and_applies_nothing() {
    let mut s = session(3);
    let base = saved(&s);
    let mut reqs = requests(3);
    // A pin on the leading `BT`, which shows no text.
    reqs.insert(
        2,
        FormatRequest::whole_operator(0, ByteSpan { start: 0, len: 2 }).drawn_size(6.0),
    );
    let err = s
        .text_mut()
        .format_texts(&reqs, &FormatOptions::default())
        .unwrap_err();
    assert_eq!(err.index(), Some(2), "{err}");
    assert!(matches!(err, FormatBatchError::Request { index: 2, .. }));
    assert_eq!(saved(&s), base);
    assert_eq!(s.history_mut().undo(), None);
}

#[test]
fn empty_and_no_op_requests() {
    let mut s = session(1);
    let batch = s
        .text_mut()
        .format_texts(&[], &FormatOptions::default())
        .unwrap();
    assert!(batch.reports.is_empty());
    assert_eq!(s.history_mut().undo(), None);
    let mut reqs = requests(1);
    reqs.push(FormatRequest::whole_operator(
        0,
        ByteSpan { start: 0, len: 2 },
    ));
    let err = s
        .text_mut()
        .format_texts(&reqs, &FormatOptions::default())
        .unwrap_err();
    assert_eq!(err.index(), Some(reqs.len() - 1));
}

#[test]
fn a_resource_creating_request_falls_back_to_one_undo_entry() {
    let mut s = session(2);
    let base = saved(&s);
    let mut reqs = requests(2);
    reqs[0] = reqs[0].clone().fill_alpha(0.5);
    let batch = s
        .text_mut()
        .format_texts(&reqs, &FormatOptions::default())
        .unwrap();
    assert!(!batch.planned_once);
    assert_eq!(batch.reports.len(), reqs.len());
    assert_eq!(s.history_mut().undo(), Some(CommandKind::FormatText));
    assert_eq!(saved(&s), base);
    assert_eq!(s.history_mut().undo(), None);
}

#[test]
fn two_hundred_operators_cost_far_less_than_one_call_each() {
    let rows = 220;
    let (seq_bytes, seq_us) = sequential(rows);
    let mut s = session(rows);
    let reqs = requests(rows);
    let t = Instant::now();
    let batch = s
        .text_mut()
        .format_texts(&reqs, &FormatOptions::default())
        .unwrap();
    let batch_us = t.elapsed().as_micros();
    assert!(batch.planned_once);
    assert_eq!(saved(&s), seq_bytes);
    assert!(
        batch_us * 5 < seq_us,
        "batch {batch_us} us vs sequential {seq_us} us"
    );
}
