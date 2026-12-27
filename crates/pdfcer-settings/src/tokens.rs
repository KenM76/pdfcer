//! The settings-file token each enumerated setting value writes as.

use super::*;

/// The settings-file token for a separation policy.
///
/// Defined once and used by both [`Settings::apply`] (to say what it fell
/// back to) and [`Settings::write_to_string`] (to write it out). Spelling
/// a token in two places is how a writer and a parser come to disagree
/// about the same value — the same failure the `word_gap_ratio` default
/// already demonstrated in this module.
pub(super) const fn separation_token(policy: SeparationPolicy) -> &'static str {
    match policy {
        SeparationPolicy::Repair => "repair",
        SeparationPolicy::Discard => "discard",
        SeparationPolicy::Refuse => "refuse",
    }
}

/// The settings-file token for a CMYK intent. See [`separation_token`].
/// The persisted spelling of a [`StylePolicy`], for the settings file and for
/// the `BadValue` note that names the fallback.
pub(super) const fn acrobat_trust_store_token(v: AcrobatTrustStore) -> &'static str {
    match v {
        AcrobatTrustStore::Off => "off",
        AcrobatTrustStore::AtOwnRisk => "at_own_risk",
    }
}

/// The settings-file token for a style policy.
pub(super) const fn style_policy_token(policy: StylePolicy) -> &'static str {
    match policy {
        StylePolicy::Auto => "auto",
        StylePolicy::Warn => "warn",
        StylePolicy::Refuse => "refuse",
    }
}

/// The settings-file token for a CMYK intent.
pub(super) const fn cmyk_token(intent: CmykIntent) -> &'static str {
    match intent {
        CmykIntent::Calibrated => "calibrated",
        CmykIntent::NeutralBlack => "neutral_black",
    }
}

/// The settings-file token for a page-blend-space source. See
/// [`separation_token`] for why every enum gets one of these.
pub(super) const fn page_blend_space_source_token(src: PageBlendSpaceSource) -> &'static str {
    src.settings_token()
}

/// The settings-file token for a mesh patch-padding reading. See
/// [`separation_token`] for why every enum gets one of these.
pub(super) const fn mesh_patch_padding_token(p: MeshPatchPadding) -> &'static str {
    p.settings_token()
}

/// The settings-file token for a mask resampling filter. See
/// [`separation_token`] for why every enum gets one of these.
pub(super) const fn mask_resample_token(filter: MaskResample) -> &'static str {
    filter.settings_token()
}

/// The settings-file token for a minification filter. See
/// [`separation_token`].
pub(super) const fn minify_token(filter: MinifyFilter) -> &'static str {
    filter.settings_token()
}

/// The settings-file token for a CMYK-JPEG polarity rule. See
/// [`separation_token`].
pub(super) const fn cmyk_jpeg_polarity_token(polarity: CmykJpegPolarity) -> &'static str {
    match polarity {
        CmykJpegPolarity::NeverInvert => "never_invert",
        CmykJpegPolarity::InvertOnApp14 => "invert_on_app14",
    }
}

/// The settings-file token for an unmappable-code sentinel. See
/// [`separation_token`].
pub(super) const fn unmappable_token(sentinel: UnmappableCode) -> &'static str {
    match sentinel {
        UnmappableCode::ReplacementChar => "replacement_char",
        UnmappableCode::QuestionMark => "question_mark",
        UnmappableCode::Omit => "omit",
    }
}

/// The settings-file token for an `/ActualText` precedence rule. See
/// [`separation_token`].
pub(super) const fn actual_text_token(precedence: ActualTextPrecedence) -> &'static str {
    match precedence {
        ActualTextPrecedence::Always => "always",
        ActualTextPrecedence::TaggedOnly => "tagged_only",
        ActualTextPrecedence::Glyphs => "glyphs",
    }
}

/// The settings-file token for a missing-`/AS` policy. See
/// [`separation_token`].
pub(super) const fn missing_as_token(policy: MissingAppearanceState) -> &'static str {
    policy.settings_token()
}

/// The settings-file token for a cross-reference entry terminator. See
/// [`separation_token`].
/// The settings-file token for a [`FreeTextC`].
pub(super) const fn free_text_c_token(c: FreeTextC) -> &'static str {
    c.settings_token()
}

/// The settings-file token for a [`RichStylePrecedence`].
pub(super) const fn rich_style_precedence_token(p: RichStylePrecedence) -> &'static str {
    p.settings_token()
}

/// The settings-file token for a [`QuadPointOrder`].
pub(super) const fn quad_point_order_token(order: QuadPointOrder) -> &'static str {
    order.settings_token()
}

/// The settings-file token for a [`WidgetTabTail`].
pub(super) const fn widget_tab_tail_token(tail: WidgetTabTail) -> &'static str {
    match tail {
        WidgetTabTail::ArrayOrder => "array_order",
        WidgetTabTail::RowOrder => "row_order",
    }
}

/// The settings-file token for an xref entry EOL choice.
pub(super) const fn xref_entry_eol_token(eol: XrefEntryEol) -> &'static str {
    match eol {
        XrefEntryEol::MatchSource => "match_source",
        XrefEntryEol::SpaceLf => "space_lf",
        XrefEntryEol::SpaceCr => "space_cr",
        XrefEntryEol::CrLf => "cr_lf",
    }
}

/// The settings-file token for the trailing-EOL rule. See
/// [`separation_token`].
pub(super) const fn trailing_eol_token(eol: TrailingEol) -> &'static str {
    match eol {
        TrailingEol::Lf => "lf",
        TrailingEol::None => "none",
    }
}

/// The settings-file token for edited-stream compression. See
/// [`separation_token`].
pub(super) const fn edited_stream_compression_token(c: EditedStreamCompression) -> &'static str {
    match c {
        EditedStreamCompression::KeepSourceFilter => "keep_source_filter",
        EditedStreamCompression::AsAuthored => "as_authored",
    }
}
