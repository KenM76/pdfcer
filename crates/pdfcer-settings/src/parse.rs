//! Loading and parsing the settings file, key by key.

use super::*;

impl Settings {
    /// Load the operator's settings, always successfully.
    ///
    /// Reads from `location`. A missing file, an unreadable one, or a file
    /// full of nonsense all yield usable settings; what went wrong is in
    /// the returned [`LoadReport`]. See the module docs' fail-soft table.
    #[must_use]
    pub fn load(location: StoreLocation) -> (Self, LoadReport) {
        let mut report = LoadReport {
            location,
            existed: false,
            notes: Vec::new(),
            stated: BTreeSet::new(),
        };
        let Some(path) = report.location.path.clone() else {
            return (Self::default(), report);
        };
        if !path.exists() {
            // A first run is the expected state, not a fault.
            return (Self::default(), report);
        }
        report.existed = true;
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                report.notes.push(SettingNote::Unreadable {
                    path,
                    reason: error.to_string(),
                });
                return (Self::default(), report);
            }
        };
        let settings = Self::parse_stating(&text, &mut report.notes, &mut report.stated);
        (settings, report)
    }

    /// Parse settings text, recovering per key.
    ///
    /// Split out from [`Settings::load`] so the whole grammar is testable
    /// without a filesystem — which is also what lets the fail-soft table
    /// in the module docs be pinned by tests rather than merely asserted
    /// in prose.
    #[must_use]
    pub fn parse(text: &str, notes: &mut Vec<SettingNote>) -> Self {
        Self::parse_stating(text, notes, &mut BTreeSet::new())
    }

    /// [`Self::parse`], also collecting the keys that took effect into
    /// `stated` (see [`LoadReport::stated`]).
    pub(super) fn parse_stating(
        text: &str,
        notes: &mut Vec<SettingNote>,
        stated: &mut BTreeSet<String>,
    ) -> Self {
        let mut settings = Self::default();
        let mut seen: Vec<String> = Vec::new();

        for (index, raw) in text.lines().enumerate() {
            let line = index.saturating_add(1);
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some((key, value)) = trimmed.split_once('=') else {
                notes.push(SettingNote::Malformed { line });
                continue;
            };
            let key = key.trim().to_owned();
            let value = value.trim();
            if key.is_empty() {
                notes.push(SettingNote::Malformed { line });
                continue;
            }
            if seen.contains(&key) {
                notes.push(SettingNote::Duplicate {
                    key: key.clone(),
                    line,
                });
            } else {
                seen.push(key.clone());
            }
            let before = notes.len();
            settings.apply(&key, value, line, notes);
            // `apply` either sets the field or pushes exactly one note; only
            // a clamp both sets it and notes it. A later bad duplicate leaves
            // an earlier good value in force, so a key is never un-stated.
            let took = match notes.get(before) {
                None => true,
                Some(note) => matches!(note, SettingNote::Clamped { .. }),
            };
            if took {
                stated.insert(key);
            }
        }
        settings
    }

    /// Apply one `key = value` pair, noting anything that did not take.
    ///
    /// The one place that knows the file's vocabulary. Every arm either
    /// sets a field or pushes a note — an arm that does neither would be a
    /// setting that silently does nothing, which is the failure this
    /// module exists to prevent.
    fn apply(&mut self, key: &str, value: &str, line: usize, notes: &mut Vec<SettingNote>) {
        match key {
            "separations" => match value {
                "repair" => self.separations = SeparationPolicy::Repair,
                "discard" => self.separations = SeparationPolicy::Discard,
                "refuse" => self.separations = SeparationPolicy::Refuse,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: separation_token(Self::default().separations).to_owned(),
                }),
            },
            "style_policy" => match value {
                "auto" => self.style_policy = StylePolicy::Auto,
                "warn" => self.style_policy = StylePolicy::Warn,
                "refuse" => self.style_policy = StylePolicy::Refuse,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: style_policy_token(Self::default().style_policy).to_owned(),
                }),
            },
            "acrobat_trust_store" => match value {
                "off" => self.acrobat_trust_store = AcrobatTrustStore::Off,
                "at_own_risk" => self.acrobat_trust_store = AcrobatTrustStore::AtOwnRisk,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: acrobat_trust_store_token(Self::default().acrobat_trust_store)
                        .to_owned(),
                }),
            },
            "cmyk_intent" => match value {
                "calibrated" => self.cmyk_intent = CmykIntent::Calibrated,
                "neutral_black" => self.cmyk_intent = CmykIntent::NeutralBlack,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: cmyk_token(Self::default().cmyk_intent).to_owned(),
                }),
            },
            "max_cmyk_buffer_bytes" => match parse_byte_size(value) {
                Ok(parsed) => self.max_cmyk_buffer_bytes = parsed,
                Err(_) => notes.push(bad_value(key, value, line, "default")),
            },
            "max_image_memory" => match parse_image_memory(value) {
                Ok(parsed) => self.max_image_memory = parsed,
                Err(_) => notes.push(bad_value(key, value, line, "auto")),
            },
            "max_image_pixels" => match parse_pixel_cap(value) {
                Ok(parsed) => self.max_image_pixels = parsed,
                Err(_) => notes.push(bad_value(key, value, line, "off")),
            },
            key if RenderLimitSettings::owns(key) => {
                notes.extend(self.render_limits.apply(key, value, line));
            }
            key if RasterChoiceSettings::owns(key) => {
                notes.extend(self.raster_choices.apply(key, value, line));
            }
            // Unvalidated on purpose — see the field docs.
            "theme" => self.theme = value.to_owned(),
            "parallel_epsilon_degrees" => match value.parse::<f64>() {
                Ok(parsed) if parsed.is_finite() => {
                    let clamped =
                        parsed.clamp(MIN_PARALLEL_EPSILON_DEGREES, MAX_PARALLEL_EPSILON_DEGREES);
                    if (clamped - parsed).abs() > f64::EPSILON {
                        notes.push(SettingNote::Clamped {
                            key: key.to_owned(),
                            value: value.to_owned(),
                            line,
                            using: clamped.to_string(),
                        });
                    }
                    self.parallel_epsilon_degrees = clamped;
                }
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: Self::default().parallel_epsilon_degrees.to_string(),
                }),
            },
            "word_gap_ratio" => match value.parse::<f32>() {
                Ok(parsed) if parsed.is_finite() => {
                    let clamped = parsed.clamp(MIN_WORD_GAP_RATIO, MAX_WORD_GAP_RATIO);
                    // `!=` on floats is exactly right here: the question is
                    // whether `clamp` returned a different number, not
                    // whether two computed values are near each other.
                    if (clamped - parsed).abs() > f32::EPSILON {
                        notes.push(SettingNote::Clamped {
                            key: key.to_owned(),
                            value: value.to_owned(),
                            line,
                            using: clamped.to_string(),
                        });
                    }
                    self.word_gap_ratio = clamped;
                }
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: Self::default().word_gap_ratio.to_string(),
                }),
            },
            "black_point_compensation" => match value {
                "true" => self.black_point_compensation = true,
                "false" => self.black_point_compensation = false,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: Self::default().black_point_compensation.to_string(),
                }),
            },
            "preserve_calibrated_cmyk" => match value {
                "true" => self.preserve_calibrated_cmyk = true,
                "false" => self.preserve_calibrated_cmyk = false,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: Self::default().preserve_calibrated_cmyk.to_string(),
                }),
            },
            "word_gap_auto" => match value {
                "true" => self.word_gap_auto = true,
                "false" => self.word_gap_auto = false,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: Self::default().word_gap_auto.to_string(),
                }),
            },
            "page_blend_space_source" => match value {
                "device_native" => {
                    self.page_blend_space_source = PageBlendSpaceSource::DeviceNative;
                }
                "output_intent_if_subtractive" => {
                    self.page_blend_space_source = PageBlendSpaceSource::OutputIntentIfSubtractive;
                }
                "output_intent_always" => {
                    self.page_blend_space_source = PageBlendSpaceSource::OutputIntentAlways;
                }
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: page_blend_space_source_token(Self::default().page_blend_space_source)
                        .to_owned(),
                }),
            },
            "spot_colorant_device_model" => match SpotColorantDeviceModel::parse(value) {
                Some(model) => self.spot_colorant_device_model = model,
                // A bad value is a NOTE and the default stands, exactly as
                // every neighbouring arm does it -- a settings file with one
                // typo must still load, and the operator must be told which
                // value is actually in force rather than left to infer it.
                None => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: Self::default()
                        .spot_colorant_device_model
                        .as_str()
                        .to_owned(),
                }),
            },
            "overprint_zero_tint_scope" => match OverprintZeroTintScope::parse(value) {
                Some(scope) => self.overprint_zero_tint_scope = scope,
                None => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: Self::default()
                        .overprint_zero_tint_scope
                        .as_str()
                        .to_owned(),
                }),
            },
            "mesh_patch_padding" => match value {
                "per_record" => self.mesh_patch_padding = MeshPatchPadding::PerRecord,
                "none" => self.mesh_patch_padding = MeshPatchPadding::None,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: mesh_patch_padding_token(Self::default().mesh_patch_padding).to_owned(),
                }),
            },
            "mask_resample" => match value {
                "nearest" => self.mask_resample = MaskResample::Nearest,
                "box_average" => self.mask_resample = MaskResample::BoxAverage,
                "bilinear" => self.mask_resample = MaskResample::Bilinear,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: mask_resample_token(Self::default().mask_resample).to_owned(),
                }),
            },
            "image_minify" => match value {
                "point_sample" => self.image_minify = MinifyFilter::PointSample,
                "smooth" => self.image_minify = MinifyFilter::Smooth,
                "area_average" => self.image_minify = MinifyFilter::AreaAverage,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: minify_token(Self::default().image_minify).to_owned(),
                }),
            },
            "cmyk_jpeg_polarity" => match value {
                "never_invert" => self.cmyk_jpeg_polarity = CmykJpegPolarity::NeverInvert,
                "invert_on_app14" => self.cmyk_jpeg_polarity = CmykJpegPolarity::InvertOnApp14,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: cmyk_jpeg_polarity_token(Self::default().cmyk_jpeg_polarity).to_owned(),
                }),
            },
            "unmappable_code" => match value {
                "replacement_char" => self.unmappable_code = UnmappableCode::ReplacementChar,
                "question_mark" => self.unmappable_code = UnmappableCode::QuestionMark,
                "omit" => self.unmappable_code = UnmappableCode::Omit,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: unmappable_token(Self::default().unmappable_code).to_owned(),
                }),
            },
            "actual_text" => match value {
                "always" => self.actual_text = ActualTextPrecedence::Always,
                "tagged_only" => self.actual_text = ActualTextPrecedence::TaggedOnly,
                "glyphs" => self.actual_text = ActualTextPrecedence::Glyphs,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: actual_text_token(Self::default().actual_text).to_owned(),
                }),
            },
            "free_text_c" => match value {
                "fill" => self.free_text_c = FreeTextC::Fill,
                "border" => self.free_text_c = FreeTextC::Border,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: free_text_c_token(Self::default().free_text_c).to_owned(),
                }),
            },
            "rich_style_precedence" => match value {
                "rich_style_first" => {
                    self.rich_style_precedence = RichStylePrecedence::RichStyleFirst;
                }
                "default_appearance_first" => {
                    self.rich_style_precedence = RichStylePrecedence::DefaultAppearanceFirst;
                }
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: rich_style_precedence_token(Self::default().rich_style_precedence)
                        .to_owned(),
                }),
            },
            "missing_as" => match value {
                "paint_nothing" => self.missing_as = MissingAppearanceState::PaintNothing,
                "first_entry" => self.missing_as = MissingAppearanceState::FirstEntry,
                "off_else_nothing" => self.missing_as = MissingAppearanceState::OffElseNothing,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: missing_as_token(Self::default().missing_as).to_owned(),
                }),
            },
            "widget_tab_tail" => match value {
                "array_order" => self.widget_tab_tail = WidgetTabTail::ArrayOrder,
                "row_order" => self.widget_tab_tail = WidgetTabTail::RowOrder,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: widget_tab_tail_token(self.widget_tab_tail).to_owned(),
                }),
            },
            "tab_row_tolerance" => match value.parse::<f64>() {
                Ok(parsed) if parsed.is_finite() => {
                    let clamped = parsed.clamp(MIN_TAB_ROW_TOLERANCE, MAX_TAB_ROW_TOLERANCE);
                    if (clamped - parsed).abs() > f64::EPSILON {
                        notes.push(SettingNote::Clamped {
                            key: key.to_owned(),
                            value: value.to_owned(),
                            line,
                            using: clamped.to_string(),
                        });
                    }
                    self.tab_row_tolerance = clamped;
                }
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: Self::default().tab_row_tolerance.to_string(),
                }),
            },
            "quad_point_order" => match value {
                "reading_order" => self.quad_point_order = QuadPointOrder::ReadingOrder,
                "counterclockwise" => {
                    self.quad_point_order = QuadPointOrder::Counterclockwise;
                }
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: quad_point_order_token(self.quad_point_order).to_owned(),
                }),
            },
            "xref_entry_eol" => match value {
                "match_source" => self.xref_entry_eol = XrefEntryEol::MatchSource,
                "space_lf" => self.xref_entry_eol = XrefEntryEol::SpaceLf,
                "space_cr" => self.xref_entry_eol = XrefEntryEol::SpaceCr,
                "cr_lf" => self.xref_entry_eol = XrefEntryEol::CrLf,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: xref_entry_eol_token(Self::default().xref_entry_eol).to_owned(),
                }),
            },
            "trailing_eol" => match value {
                "lf" => self.trailing_eol = TrailingEol::Lf,
                "none" => self.trailing_eol = TrailingEol::None,
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: trailing_eol_token(Self::default().trailing_eol).to_owned(),
                }),
            },
            "edited_stream_compression" => match value {
                "keep_source_filter" => {
                    self.edited_stream_compression = EditedStreamCompression::KeepSourceFilter;
                }
                "as_authored" => {
                    self.edited_stream_compression = EditedStreamCompression::AsAuthored;
                }
                _ => notes.push(SettingNote::BadValue {
                    key: key.to_owned(),
                    value: value.to_owned(),
                    line,
                    using: edited_stream_compression_token(
                        Self::default().edited_stream_compression,
                    )
                    .to_owned(),
                }),
            },
            _ => notes.push(SettingNote::UnknownKey {
                key: key.to_owned(),
                line,
            }),
        }
    }
}

/// The note for a value `key` could not take; `using` is what applies instead.
fn bad_value(key: &str, value: &str, line: usize, using: &str) -> SettingNote {
    SettingNote::BadValue {
        key: key.to_owned(),
        value: value.to_owned(),
        line,
        using: using.to_owned(),
    }
}
