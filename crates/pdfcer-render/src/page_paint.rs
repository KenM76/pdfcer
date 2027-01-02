//! The paint side of a page render: content, the page group, ink probes.

use super::*;

/// Run the page's content streams onto `canvas`, or record that `scope`
/// suppressed them.
fn paint_page_content(
    doc: &DocumentView<'_>,
    page: &Page,
    options: &RenderOptions,
    scope: AnnotationScope,
    base_ctm64: gstate::Mat64,
    (page_space, page_space_from): (compositor::BlendSpace, interpret::BlendSpaceFrom),
    canvas: &mut canvas::Canvas<'_>,
) -> Result<Diagnostics, RenderError> {
    Ok(if scope.paints_page_content() {
        // Damaged content draws up to its damage, or nothing if it is
        // damaged from the start (windows.rs discloses either).
        let content =
            pdfcer_model::content::ContentChunks::from_page(doc, page)?.keep_damaged_prefix();
        let initial = gstate::GraphicsState::default_with_ctm64(base_ctm64);
        // §11.4.7 / §11.3.4 — THE PAGE'S BLENDING COLOUR SPACE, read
        // before anything is painted, because every element on the page
        // and every non-isolated group inside it composites in it.
        //
        // This is the number the suite transparency panels turn on:
        // all of them declare `/Group /CS /DeviceCMYK` here, including
        // the one whose own objects are `ICCBased` RGB, so §11.3.4's
        // complement governs every blend on those pages and pdfcer
        // performs none of them that way yet. Counted rather than
        // silently ignored. `Pass 97.1e`'s colorant buffer IS that
        // fix and it shipped; a subtractive page composites in ink.
        let mut diagnostics = interpret::run_on(
            doc,
            content,
            &page.resources,
            &options.fonts,
            initial,
            canvas,
            options.cancel.as_ref(),
            page_policy(options, page, base_ctm64),
            page_space,
        );
        if page_space.is_subtractive() {
            diagnostics.blend_space_subtractive += 1;
        }
        // Set unconditionally, including for an ordinary additive page.
        // Reporting provenance only when it is interesting would make
        // its ABSENCE ambiguous between "not inferred" and "not
        // recorded", which is the shape that makes a disclosure
        // unreadable.
        diagnostics.blend_space_from = page_space_from.token();
        diagnostics.blend_space_from_output_intent =
            usize::from(page_space_from == interpret::BlendSpaceFrom::OutputIntent);
        // Carry the page-level omission into the render diagnostics. The
        // interpreter cannot observe it — the streams it never received
        // leave no trace in the operator stream — so the count is copied
        // from the page here, where the two facts meet. Without this the
        // raster of a page with a dangling `/Contents` would be silently
        // blank, which is exactly the "sneaky" outcome the project forbids.
        diagnostics.contents_streams_unresolved = page.contents_unresolved;
        diagnostics
    } else {
        // Content streams are not merely skipped at paint time — they are
        // never decoded. Two consequences worth stating rather than
        // discovering:
        //
        // - A page whose `/Contents` fails to decode still renders under
        //   this scope, because nothing asked it to. That is correct for
        //   the pre-printed-form workflow (the operator wants the field
        //   values, not the page) and it is the reason this branch cannot
        //   return `RenderError::Content`.
        // - `contents_streams_unresolved` stays 0, because pdfcer did not
        //   look. Reporting a page-level incompleteness it never measured
        //   would be an invented fact; the honest disclosure is the
        //   suppression flag itself.
        Diagnostics {
            page_content_suppressed: true,
            ..Diagnostics::default()
        }
    })
}

/// The page group's blending space (§11.4.7, §11.7.2) and the buffer it
/// composites in: a colorant buffer for a subtractive page, else sRGB.
fn page_group(
    doc: &DocumentView<'_>,
    page: &Page,
    options: &RenderOptions,
    scope: AnnotationScope,
    width: u32,
    height: u32,
) -> PageGroup {
    // §11.4.7 / §11.7.2 — THE PAGE'S BLENDING COLOUR SPACE, read BEFORE the
    // buffer is chosen, because it is what chooses the buffer.
    //
    // This read was already here one block below, feeding a counter. It
    // is hoisted rather than duplicated: two reads of the same catalog
    // entry could disagree after a future change to `page_blend_space`, and
    // the one thing that must not happen is a page counted as subtractive
    // and composited additively, or the reverse.
    let mut page_space_diag = color::ColorDiagnostics::default();
    // Destructured immediately: `page_space` drives behaviour and
    // `page_space_from` drives DISCLOSURE only. Keeping them as one tuple
    // past this point invites a caller to test the pair for equality and
    // accidentally make provenance behavioural.
    let (page_space, page_space_from) = if scope.paints_page_content() {
        interpret::page_blend_space(
            doc,
            page.id,
            &page.resources,
            &mut page_space_diag,
            options.policy().page_blend_space_source,
        )
    } else {
        // No page content means no page group to have a blending space.
        // Annotations composite in sRGB either way.
        (
            compositor::BlendSpace::Additive,
            interpret::BlendSpaceFrom::DeviceNative,
        )
    };

    // THE SWITCH. A colorant buffer is engaged ONLY for a page whose
    // group declares a subtractive blending space -- 13 of 51 files in the
    // print-conformance suite, and 15 of 4,012 in `fixtures/external`, of
    // which every single one is a conformance fixture rather than an
    // organic document. Every other page keeps the sRGB path byte for byte,
    // which is not merely a safety measure: ISO 32000-1 §8.6.6.4 makes it
    // the SPECIFIED behaviour on an additive device, where a `Separation`
    // "never applies a process colorant directly; it always reverts to the
    // alternate colour space". Routing an ordinary page through ink would
    // be a deviation, not an improvement -- and Poppler #1565 is the
    // empirical version of the same warning, where enabling overprint
    // preview visibly shifted unrelated RGB raster content.
    // A separation preview needs plates, so a page that would composite on
    // screen is composited in ink instead, and says so.
    let inks_forced = options.separation_preview.is_some()
        && scope.paints_page_content()
        && !page_space.is_subtractive();
    let page_space = if inks_forced {
        compositor::BlendSpace::Subtractive
    } else {
        page_space
    };
    let cmyk = if page_space.is_subtractive() {
        cmyk_buffer::CmykBuffer::new(
            width,
            height,
            options.policy().cmyk_intent,
            options.policy().max_cmyk_buffer_bytes,
        )
    } else {
        None
    };
    PageGroup {
        space: page_space,
        from: page_space_from,
        inks_forced,
        cmyk,
    }
}

/// What [`page_group`] chose.
struct PageGroup {
    space: compositor::BlendSpace,
    from: interpret::BlendSpaceFrom,
    /// A separation preview forced an additive page into ink.
    inks_forced: bool,
    cmyk: Option<cmyk_buffer::CmykBuffer>,
}

/// Paint the page content, then the annotations over it (§12.5), onto
/// `canvas`.
fn paint_onto(
    doc: &DocumentView<'_>,
    page: &Page,
    options: &RenderOptions,
    scope: AnnotationScope,
    base_ctm64: gstate::Mat64,
    group: (compositor::BlendSpace, interpret::BlendSpaceFrom),
    canvas: &mut canvas::Canvas<'_>,
) -> Result<Diagnostics, RenderError> {
    let mut diagnostics = paint_page_content(doc, page, options, scope, base_ctm64, group, canvas)?;

    // Set on BOTH branches, unlike `contents_streams_unresolved` above:
    // the page-tree walk decides this whether or not page content is
    // painted, so a scope that suppresses content has no excuse for
    // dropping a fact it already holds.
    diagnostics.page_resources_defaulted = page.resources_defaulted;
    diagnostics.page_crop_box = page.crop_box_resolution;

    // Pass 6.0: survey the page's annotations (ISO 32000-1 §12.5;
    // docs/decisions/008) and paint their appearances OVER the page content
    // (their natural z-order). The survey always COUNTS; painting is gated
    // by the effective scope, so `--no-annotations` still discloses how
    // many annotations exist while reproducing the pre-6.0 content-only
    // raster byte-for-byte — and a narrowed scope ("Document", "Document
    // and Stamps") discloses how many annotations it withheld.
    annot::survey_page_annotations(
        doc,
        page,
        base_ctm64,
        &options.fonts,
        scope,
        &mut diagnostics,
        canvas,
        options.cancel.as_ref(),
        page_policy(options, page, base_ctm64),
    );
    Ok(diagnostics)
}

/// `options`' policy for `page` drawn through `ctm`.
fn page_policy<'a>(
    options: &'a RenderOptions,
    page: &Page,
    ctm: gstate::Mat64,
) -> crate::font::RenderPolicy<'a> {
    options.policy_for_page(page.user_unit, [ctm.sx, ctm.ky, ctm.kx, ctm.sy])
}

/// Convert a colorant buffer to sRGB (§11.4.7: convert first, then the
/// white), sampling the ink probe and the separation preview before the
/// colorant state is consumed.
fn collapse_ink(
    options: &RenderOptions,
    mut buffer: cmyk_buffer::CmykBuffer,
    pixmap: &mut Pixmap,
    diagnostics: &mut Diagnostics,
    (width, height): (u32, u32),
) {
    note_buffer(diagnostics, &buffer);
    // The one failure mode here is an allocation the page has already
    // proven possible, so falling back to the transparent pixmap would
    // be a blank page. Keeping the (empty) pixmap and flattening it is
    // the same outcome the additive path would produce for a page that
    // painted nothing, which is at least a white sheet.
    // SAMPLED BEFORE THE COLLAPSE, WHICH IS THE ENTIRE POINT.
    // `to_srgb_over_white` consumes the colorant state into sRGB and
    // the buffer is dropped immediately after; one line later there is
    // nothing left to ask. A probe taken after the collapse could only
    // report the same number a PNG already carries.
    let probe_cmyk = options
        .ink_probe
        .map(|(px, py)| probe_ink_from_buffer(&buffer, px, py, width, height));
    // After the probe, so it still reports every plate.
    if let Some(preview) = &options.separation_preview {
        diagnostics.inks = buffer.ink_names();
        (diagnostics.inks_hidden, diagnostics.inks_unmatched) = buffer.hide_inks(&preview.hidden);
    }
    let measured = match &options.collapse {
        font::Collapse::Plates(names) => {
            diagnostics.inks = buffer.ink_names();
            Some(plates::packed(&buffer, names, options.effective_backdrop()))
        }
        font::Collapse::Readout => Some(tac::readout_pixmap(&buffer)),
        font::Collapse::Warnings(rules) if rules.iter().any(Option::is_some) => {
            Some(coverage_warning::mask_pixmap(&buffer, rules))
        }
        font::Collapse::Warnings(_) | font::Collapse::Colour => None,
    };
    if let Some(measured) = measured {
        if let Some(measured) = measured {
            *pixmap = measured;
        }
        diagnostics.ink_probe = probe_cmyk;
        return;
    }
    // §11.4.7's media composite, or — for an export that keeps the
    // page's transparency (`Pass 248.0`) — the same conversion with the
    // group's own alpha carried through instead of resolved against
    // paper. Two sibling collapses rather than one with a flag, because
    // the transparent one must never contain the `1 − a` term and a
    // shared body with a branch inside its pixel loop is where that
    // term would creep back in.
    let proof = options
        .separation_preview
        .as_ref()
        .and_then(|p| p.soft_proof.as_ref())
        .and_then(SoftProof::transform);
    let collapsed = match (options.effective_backdrop(), proof) {
        (PageBackdrop::White, Some(proof)) => buffer.to_proofed_srgb(|c| proof.to_srgb(c)),
        (PageBackdrop::White, None) => buffer.to_srgb_over_white(),
        (PageBackdrop::Transparent, _) => buffer.to_srgb_transparent(),
    };
    if let Some(collapsed) = collapsed {
        *pixmap = collapsed;
    } else if options.effective_backdrop() == PageBackdrop::White {
        flatten_page_group_over_white(pixmap);
    }
    diagnostics.ink_probe = probe_cmyk;
}

/// The colorant buffer's tallies, into the render's diagnostics.
fn note_buffer(diagnostics: &mut Diagnostics, buffer: &cmyk_buffer::CmykBuffer) {
    diagnostics.cmyk_buffer_engaged = true;
    diagnostics.cmyk_bridged_pixels += buffer.bridged_pixels();
    diagnostics.cmyk_native_image_pixels += buffer.native_image_pixels();
    diagnostics.cmyk_groups_approximated += buffer.groups_approximated();
    diagnostics.cmyk_unbridged_images += buffer.unbridged_images();
    diagnostics.cmyk_spots_flattened += buffer.spots_flattened();
    diagnostics.cmyk_spot_planes += buffer.spot_plane_count() as u64;
    {
        use cmyk_buffer::SpotRefusal;
        diagnostics.cmyk_spots_flattened_roster += buffer.spots_flattened_for(SpotRefusal::Roster);
        diagnostics.cmyk_spots_flattened_ceiling +=
            buffer.spots_flattened_for(SpotRefusal::Ceiling);
        diagnostics.cmyk_spots_flattened_allocation +=
            buffer.spots_flattened_for(SpotRefusal::Allocation);
    }
}

/// Fill the probe's sRGB half from the finished raster, the number the
/// operator's PNG carries.
fn probe_srgb(diagnostics: &mut Diagnostics, pixmap: &Pixmap, width: u32) {
    if let Some(probe) = diagnostics
        .ink_probe
        .as_mut()
        .filter(|p| p.source != InkProbeSource::OutOfRange)
    {
        let idx = (probe.y as usize) * (width as usize) + (probe.x as usize);
        if let Some(px) = pixmap.pixels().get(idx) {
            // `demultiply` because the page is opaque here (alpha 255
            // after the media composite), so the premultiplied bytes
            // already are the colour -- but going through the accessor
            // keeps this correct if that ever stops being true.
            let c = px.demultiply();
            probe.srgb = Some([c.red(), c.green(), c.blue()]);
        }
    }
}

/// §11.4.7's second formula: composite the isolated page group over the
/// medium's white (or keep its alpha), sampling the ink probe first.
fn finish_page_group(
    options: &RenderOptions,
    mut pixmap: Pixmap,
    cmyk: Option<cmyk_buffer::CmykBuffer>,
    mut diagnostics: Diagnostics,
    (cmyk_refused, inks_forced): (usize, bool),
    (width, height): (u32, u32),
) -> RenderedPage {
    // §11.4.7's second formula: composite the isolated page group over the
    // medium's nominally-white backdrop.
    //
    // TWO IMPLEMENTATIONS OF ONE CLAUSE, AND THEY ARE NOT THE SAME
    // ORDER OF OPERATIONS.
    //
    // For an sRGB buffer the group's colour is ALREADY in the device space,
    // so §11.4.7's "convert the result to the device's native colour space
    // BEFORE compositing it with the context-dependent backdrop" is
    // vacuous -- there is nothing to convert -- and the media composite is
    // the only step.
    //
    // For a colorant buffer it is emphatically not vacuous. The conversion
    // comes FIRST and the white comes SECOND, because the conversion is
    // non-affine and the two orders give different pixels. Flattening onto
    // CMYK white (no ink) and converting afterwards is the intuitive order
    // and is wrong; see `CmykBuffer::to_srgb_over_white`, which carries the
    // worked number.
    diagnostics.cmyk_buffer_refused += cmyk_refused;
    diagnostics.inks_forced_subtractive = usize::from(inks_forced);
    if let Some(buffer) = cmyk {
        collapse_ink(
            options,
            buffer,
            &mut pixmap,
            &mut diagnostics,
            (width, height),
        );
    } else {
        // `Transparent` is the ONE-LINE case on the additive path: the
        // group already holds `(Cg·αg, αg)`, so keeping the page's
        // transparency is declining to add the paper. See
        // `RenderOptions::backdrop`.
        if options.effective_backdrop() == PageBackdrop::White {
            flatten_page_group_over_white(&mut pixmap);
        }
        diagnostics.ink_probe = options
            .ink_probe
            .map(|(px, py)| probe_ink_screen(px, py, width, height));
    }
    probe_srgb(&mut diagnostics, &pixmap, width);

    RenderedPage {
        pixmap,
        diagnostics,
    }
}

/// Rasterise into a `width × height` buffer under the resolved base CTM.
///
/// The buffer starts transparent and paper is composited once at the end:
/// §11.4.7 makes the page an isolated group over a white backdrop, and
/// painting straight onto white hands eleven of the fifteen blend modes a
/// backdrop of 1.0 they must not see.
pub(crate) fn rasterize_at(
    doc: &DocumentView<'_>,
    page: &Page,
    scale: f32,
    region: Option<pdfcer_model::page_tree::Rect>,
    band: Option<banding::Band>,
    options: &RenderOptions,
    (width, height, _, base_ctm64): (u32, u32, Transform, gstate::Mat64),
) -> Result<RenderedPage, RenderError> {
    if width == 0 || height == 0 || width > MAX_PIXMAP_EDGE || height > MAX_PIXMAP_EDGE {
        return Err(RenderError::BadRasterSize { width, height });
    }
    let Some(mut pixmap) = crate::page_pool::take(width, height) else {
        return Err(RenderError::BadRasterSize { width, height });
    };
    // The one scope decision that is not about annotations at all:
    // `FormFieldsOnly` (Acrobat's "Form fields only") prints the widget
    // appearances and NOT the page beneath them, because the sourced
    // workflow is printing onto a pre-printed paper form where the page
    // background already physically exists. See `AnnotationScope`.
    let scope = options.effective_annotation_scope();

    let PageGroup {
        space: page_space,
        from: page_space_from,
        inks_forced,
        mut cmyk,
    } = page_group(doc, page, options, scope, width, height);
    // A page that asked for ink and could not have it. Recorded here, where
    // both facts are in scope, and reported rather than failed.
    let cmyk_refused = usize::from(page_space.is_subtractive() && cmyk.is_none());
    // A raster too large for one colorant buffer is composited in row
    // bands that each fit, rather than in sRGB (`banding`).
    if cmyk_refused == 1
        && band.is_none()
        && let Some(bands) = banding::plan(width, height, options, 0)
    {
        drop(cmyk);
        return banding::render_bands(doc, page, scale, region, options, &bands, pixmap);
    }
    // One canvas for content then annotations; scoped so the borrow of
    // `pixmap` ends before the page-group flatten needs it back.
    let diagnostics = {
        let mut canvas = match cmyk.as_mut() {
            Some(buffer) => canvas::Canvas::cmyk(buffer),
            None => canvas::Canvas::paint(&mut pixmap),
        };
        paint_onto(
            doc,
            page,
            options,
            scope,
            base_ctm64,
            (page_space, page_space_from),
            &mut canvas,
        )?
    };

    canvas::release_knockout_planes();
    crate::image_over::release_spare();

    // Cancelled work becomes an error here, so no half-painted raster escapes.
    if options
        .cancel
        .as_ref()
        .is_some_and(cancel::RenderCancel::is_cancelled)
    {
        return Err(RenderError::Cancelled);
    }

    Ok(finish_page_group(
        options,
        pixmap,
        cmyk,
        diagnostics,
        (cmyk_refused, inks_forced),
        (width, height),
    ))
}

/// Composite an isolated page group over an opaque white backdrop —
/// §11.4.7's `C = (1 − αg) × W + αg × Cg`, with `W = 1` (white).
///
/// # Why this is a separate step rather than a white initial fill
///
/// Because §11.4.5 says blend modes inside a group "shall not be influenced
/// by the group's backdrop", and §11.4.7 makes the page group **isolated**,
/// i.e. its initial backdrop is fully transparent. A white initial fill
/// hands every blend function `cb = 1.0`, which is only harmless for the
/// four modes satisfying `B(1.0, cs) = cs`. Doing the white at the END is
/// what the standard actually specifies.
///
/// # The arithmetic, and why it is a plain lerp
///
/// The buffer is **premultiplied** (`Cg × αg` is what is stored), so the
/// formula's `αg × Cg` term is already the stored value and the whole
/// composite reduces to *"add the uncovered fraction of white"*:
///
/// ```text
///     stored  = αg × Cg                     (premultiplied)
///     result  = (1 − αg) × 255 + stored
/// ```
///
/// which is then opaque. No division, no unpremultiply round-trip, and no
/// precision loss on the covered pixels — a fully covered pixel
/// (`αg = 255`) is returned byte-identical, which is what keeps every
/// existing pixel assertion in the test suite stable.
/// Read one pixel's colorants out of the page's four-colorant buffer.
///
/// # Why the range check is here and not at the flag
///
/// Because the raster's dimensions are not known until the page's
/// geometry has been resolved — `--region`, `--scale` and the `/MediaBox`
/// between them decide it — so a coordinate the operator supplies cannot
/// be validated when it is parsed. Validating it here means the report
/// can say *"outside a 1224 × 1584 raster"* rather than *"invalid"*, which
/// is the difference between a usable answer and a rejection.
fn probe_ink_from_buffer(
    buffer: &cmyk_buffer::CmykBuffer,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> InkProbe {
    if x >= width || y >= height {
        return InkProbe {
            x,
            y,
            source: InkProbeSource::OutOfRange,
            cmyk: None,
            spots: Vec::new(),
            alpha: None,
            srgb: None,
        };
    }
    let idx = (y as usize) * (width as usize) + (x as usize);
    let px = buffer.pixel(idx);
    InkProbe {
        x,
        y,
        source: InkProbeSource::CmykBuffer,
        cmyk: Some(px.c),
        // The name comes from the buffer's roster and the tint from the
        // pixel, zipped in plane order -- `PixelCmyk::s` is padded to
        // `MAX_SPOTS`, so zipping against the roster drops the padding
        // rather than reporting phantom colorants.
        spots: buffer.spot_roster_at(idx),
        alpha: Some(px.a),
        // Filled by the caller from the finished raster; see there.
        srgb: None,
    }
}

/// The same question asked of a page that never held ink.
///
/// Returns the classification and nothing else. The temptation is to run
/// the sRGB result back through `rgb_to_cmyk` and report *that* — it would
/// fill four fields, print identically, and be a **different quantity**:
/// a max-GCR reconstruction of the output rather than a reading of a
/// composite that never happened. `PCS3_132`'s green is the standing
/// example of what that substitution costs (decision 098).
fn probe_ink_screen(x: u32, y: u32, width: u32, height: u32) -> InkProbe {
    InkProbe {
        x,
        y,
        source: if x >= width || y >= height {
            InkProbeSource::OutOfRange
        } else {
            InkProbeSource::ScreenSrgb
        },
        cmyk: None,
        // A page that never held ink has no colorant planes either, and
        // the same argument the doc above makes for `cmyk` applies: an
        // empty roster is the truth, not a placeholder.
        spots: Vec::new(),
        alpha: None,
        srgb: None,
    }
}

/// Composite the page group over an opaque white backdrop, in place, so
/// every pixel leaves fully opaque.
pub(crate) fn flatten_page_group_over_white(pixmap: &mut Pixmap) {
    // Sixteen pixels at a time, in two passes the compiler turns into wide
    // integer operations: the white each pixel still needs, spread to its
    // three colour bytes with 255 in the alpha byte, then one saturating
    // byte add. A per-pixel loop that does both at once stays scalar.
    let (blocks, tail) = pixmap.data_mut().as_chunks_mut::<64>();
    for block in blocks {
        let mut add = [0u8; 64];
        for (a, px) in add
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(block.as_chunks::<4>().0)
        {
            let white = !u32::from_le_bytes(*px) >> 24;
            *a = (white | white << 8 | white << 16 | 0xFF00_0000).to_le_bytes();
        }
        for (byte, a) in block.iter_mut().zip(add) {
            *byte = byte.saturating_add(a);
        }
    }
    // Saturating because a malformed premultiplied pixel (`stored > alpha`)
    // must clamp, not wrap.
    for px in tail.as_chunks_mut::<4>().0 {
        let add = 255 - px[3];
        *px = [
            px[0].saturating_add(add),
            px[1].saturating_add(add),
            px[2].saturating_add(add),
            255,
        ];
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    /// The per-pixel definition the vectorised loop must reproduce.
    fn over_white(px: [u8; 4]) -> [u8; 4] {
        let add = 255 - u32::from(px[3]);
        let mix = |c: u8| u8::try_from(u32::from(c) + add).unwrap_or(255);
        [mix(px[0]), mix(px[1]), mix(px[2]), 255]
    }

    #[test]
    fn flattening_over_white_matches_the_per_pixel_definition_for_every_alpha() {
        // Every alpha against channel values below, at and above it (the
        // last is not valid premultiplied data and must clamp).
        let mut cases = Vec::new();
        for a in 0..=255u8 {
            for c in [0, a / 2, a, a.saturating_add(1), 255] {
                cases.push([c, a.min(c), a / 3, a]);
            }
        }
        let mut pixmap = Pixmap::new(u32::try_from(cases.len()).unwrap(), 1).unwrap();
        for (dst, src) in pixmap
            .data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(&cases)
        {
            *dst = *src;
        }
        flatten_page_group_over_white(&mut pixmap);
        let want: Vec<u8> = cases.iter().flat_map(|c| over_white(*c)).collect();
        assert_eq!(pixmap.data(), want);
    }

    #[test]
    fn flattening_over_white_treats_block_and_remainder_pixels_alike() {
        // Widths either side of the sixteen-pixel block, so a pixel lands in
        // the block loop at one width and in the remainder at another.
        for width in 1..=50u32 {
            let mut pixmap = Pixmap::new(width, 3).unwrap();
            let mut seed = width;
            for px in pixmap.data_mut().as_chunks_mut::<4>().0 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *px = seed.to_le_bytes();
            }
            let want: Vec<u8> = pixmap
                .data()
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|px| over_white(*px))
                .collect();
            flatten_page_group_over_white(&mut pixmap);
            assert_eq!(pixmap.data(), want, "width {width}");
        }
    }
}
