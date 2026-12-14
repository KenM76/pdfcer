//! Read-only style, font and repertoire previews for a text edit.

use pdfcer_model::content::ContentStream;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::page_tree::{self, Page};
use pdfcer_model::span::ByteSpan;
use pdfcer_session::session::{SessionCore, encryption_forbids};

use crate::edit::EditOptions;
use crate::format::RunRepertoire;
use crate::format::{
    FontPreflight, FormatError, FormatOptions, StyleLadder, StyleResolution, StyleTarget,
    preview_font_resources, preview_font_resources_for, preview_style_ladder,
    preview_style_resolution,
};
use crate::repertoire::run_repertoire;
use crate::synth::StyleSynthesis;

/// The page and its current whole-page content a preview reads, after the
/// gate every text verb applies: encrypted documents are refused, the page
/// must exist and must have a `/Contents` to edit.
fn page_and_content(
    core: &SessionCore,
    page_index: usize,
) -> Result<(Page, ContentStream), FormatError> {
    if encryption_forbids(&core.base, &[PermissionBit::ModifyContents]) {
        return Err(FormatError::Encrypted);
    }
    let pages = page_tree::pages_in(core)?;
    let page = pages
        .get(page_index)
        .ok_or(FormatError::PageIndex(page_index))?;
    if page.contents.is_empty() {
        return Err(FormatError::Unsupported(
            "the page has no /Contents to edit".to_owned(),
        ));
    }
    let stream = ContentStream::from_page(&core.view(), page).map_err(FormatError::Content)?;
    Ok((page.clone(), stream))
}

/// See `TextEdits::preview_style_resolution`.
pub fn style_resolution(
    core: &SessionCore,
    page_index: usize,
    find: &str,
    pinned_span: Option<ByteSpan>,
    want: StyleSynthesis,
) -> Result<StyleResolution, FormatError> {
    let (page, stream) = page_and_content(core, page_index)?;
    preview_style_resolution(&core.view(), &page, &stream, find, pinned_span, want)
}

/// See `TextEdits::preview_style_ladder_with_donors`; the plain ladder passes
/// no donors.
pub fn style_ladder(
    core: &SessionCore,
    page_index: usize,
    find: &str,
    pinned_span: Option<ByteSpan>,
    want: StyleTarget,
    options: &FormatOptions,
    donors: &[pdfcer_fonts::font_embed::FontEmbedPlan],
) -> Result<StyleLadder, FormatError> {
    let (page, stream) = page_and_content(core, page_index)?;
    preview_style_ladder(
        &core.view(),
        &page,
        &stream,
        find,
        pinned_span,
        want,
        options,
        donors,
    )
}

/// See `TextEdits::preview_font_resources`.
pub fn font_resources(
    core: &SessionCore,
    page_index: usize,
    find: &str,
    pinned_span: Option<ByteSpan>,
) -> Result<FontPreflight, FormatError> {
    let (page, stream) = page_and_content(core, page_index)?;
    preview_font_resources(&core.view(), &page, &stream, find, pinned_span)
}

/// See `TextEdits::preview_font_resources_for`.
pub fn font_resources_for(
    core: &SessionCore,
    page_index: usize,
    find: &str,
    pinned_span: Option<ByteSpan>,
    candidate: &str,
) -> Result<FontPreflight, FormatError> {
    let (page, stream) = page_and_content(core, page_index)?;
    preview_font_resources_for(
        &core.view(),
        &page,
        &stream,
        find,
        pinned_span,
        Some(candidate),
    )
}

/// See `TextEdits::run_repertoire_with`.
pub fn repertoire(
    core: &SessionCore,
    page_index: usize,
    find: &str,
    pinned_span: Option<ByteSpan>,
    opts: &EditOptions,
) -> Result<RunRepertoire, FormatError> {
    let (page, stream) = page_and_content(core, page_index)?;
    run_repertoire(&core.view(), &page, &stream, find, pinned_span, opts)
}
