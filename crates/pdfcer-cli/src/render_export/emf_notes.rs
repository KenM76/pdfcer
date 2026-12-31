//! The stderr disclosure lines an EMF export prints (`emf-*:` counters and their notes).

/// `--patch-approximations`' stable `emf-patches:` line and its note.
pub(super) fn print_emf_patches(o: &pdfcer_emf::EmfOutcome, page_number: usize) {
    let p = &o.patches;
    println!(
        "emf-patches: rasters={} overprint={} non_isolated_groups={} blends={} blending_space={} transparency={}",
        p.rasters, p.overprint, p.non_isolated_groups, p.blends, p.blending_space, p.transparency
    );
    if p.rasters > 0 {
        eprintln!(
            "pdfcer: note: page {page_number}: {} region(s) the metafile could only approximate are written as the page raster's own pixels ({} bitmap(s)); the rest of the page stays vector",
            p.cases(),
            p.rasters
        );
    }
}

/// The fields of `--vector-transparency`'s stable line, shared by
/// `export-image`'s `emf-vector:` and `print`'s per-page report.
pub(crate) fn emf_vector_fields(v: &pdfcer_emf::EmfVectorised) -> String {
    format!(
        "ops={} regions={} alpha={} groups={} overprint={} blends={} patched_not_flat={} patched_too_complex={} patched_unrecorded={} split={}",
        v.ops,
        v.regions,
        v.alpha,
        v.groups,
        v.overprint,
        v.blends,
        v.patched_not_flat,
        v.patched_too_complex,
        v.patched_unrecorded,
        v.split
    )
}

/// The fields of `--vector-transparency`'s `emf-vector-not-flat:` line:
/// why each `patched_not_flat` op was not flat.
pub(crate) fn emf_not_flat_fields(n: &pdfcer_emf::EmfNotFlat) -> String {
    format!(
        "soft_mask_flat={} soft_mask_varying={} soft_mask_image={} soft_mask_unrecorded={} image={} shading={} spot={} spot_roster={} spot_all_group={} cmyk={} blend={} knockout={} geometry={} beneath={}",
        n.soft_mask_flat,
        n.soft_mask_varying,
        n.soft_mask_image,
        n.soft_mask_unrecorded,
        n.image,
        n.shading,
        n.spot,
        n.spot_roster,
        n.spot_all_group,
        n.cmyk,
        n.blend,
        n.knockout,
        n.geometry,
        n.beneath
    )
}

/// `--vector-transparency`'s note: what was computed rather than copied
/// (rule 4).
pub(crate) fn vector_note(v: &pdfcer_emf::EmfVectorised) -> Option<String> {
    (v.ops + v.patched() > 0).then(|| {
        format!(
            "{} transparent object(s) written as {} opaque shape(s) in the colour the page shows over the paper; {} left as pixels",
            v.ops,
            v.regions,
            v.patched()
        )
    })
}

/// The fields of `--vector-shadings`' stable line, shared by
/// `export-image`'s `emf-shadings:` and `print`'s per-page report.
pub(crate) fn emf_shading_fields(s: &pdfcer_emf::EmfShadings) -> String {
    format!(
        "vector={} triangles={} declined_translucent={} declined_too_many={} declined_other={}",
        s.vector, s.triangles, s.declined_translucent, s.declined_too_many, s.declined_other
    )
}

/// `--vector-shadings`' note: the triangles approximate the raster's ramp
/// (rule 4).
pub(crate) fn shading_note(s: &pdfcer_emf::EmfShadings) -> Option<String> {
    (s.vector + s.declined() > 0).then(|| {
        format!(
            "{} shading(s) written as {} triangle(s) within 1/255 of the raster's colours; {} left as bitmaps",
            s.vector,
            s.triangles,
            s.declined()
        )
    })
}

/// `--vector-shadings`' stable `emf-shadings:` line and its note.
pub(super) fn print_emf_shadings(o: &pdfcer_emf::EmfOutcome, page_number: usize) {
    println!("emf-shadings: {}", emf_shading_fields(&o.shadings));
    if let Some(note) = shading_note(&o.shadings) {
        eprintln!("pdfcer: note: page {page_number}: {note}");
    }
}

/// `--vector-transparency`'s stable `emf-vector:` line and its note.
pub(super) fn print_emf_vector(o: &pdfcer_emf::EmfOutcome, page_number: usize) {
    println!("emf-vector: {}", emf_vector_fields(&o.vectorised));
    println!(
        "emf-vector-not-flat: {}",
        emf_not_flat_fields(&o.vectorised.not_flat)
    );
    if let Some(note) = vector_note(&o.vectorised) {
        eprintln!("pdfcer: note: page {page_number}: {note}");
    }
}

/// The `emf:` stable line and the per-page notes for a metafile export or
/// copy (`Pass 248.4`) — one function, so `export-image` and `copy-page`
/// disclose the same facts in the same words.
pub(crate) fn print_emf_disclosure(
    o: &pdfcer_emf::EmfOutcome,
    page_number: impl std::fmt::Display,
    keep_text: bool,
) {
    println!(
        "emf: ops={} rasters={} alpha_rasterised={} blend_modes_dropped={} blends_flattened={} gradients_rasterised={} \
images={} layers_rasterised={} dashed_pre_applied={} nonzero_multi_subpath={} blends_underlaid={}",
        o.ops,
        o.rasters_embedded,
        o.ops_rasterised_for_alpha,
        o.blend_modes_dropped,
        o.blends_flattened,
        o.gradients_rasterised,
        o.images_embedded,
        o.layers_rasterised,
        o.dashed_strokes_pre_applied,
        o.nonzero_fills_multi_subpath,
        o.blends_underlaid
    );
    if keep_text {
        let k = &o.text;
        println!(
            "emf-text: kept={} outlines={} paint={} unmapped={} geometry={} symbol_face={}",
            k.runs_as_text,
            k.runs_as_outlines(),
            k.fallback_paint,
            k.fallback_unmapped,
            k.fallback_geometry,
            k.fallback_symbol_face
        );
        eprintln!(
            "pdfcer: note: page {page_number}: {} text run(s) kept as text, each character at its PDF position; an EMF cannot carry a font, so each is drawn in the INSTALLED font of the recorded name, and a machine without it substitutes one. The characters come from the PDF's /ToUnicode and encoding. {} run(s) stay glyph OUTLINES",
            k.runs_as_text,
            k.runs_as_outlines()
        );
    } else {
        eprintln!(
            "pdfcer: note: page {page_number}: the metafile carries text as glyph OUTLINES; it is the format for LibreOffice 24.x and legacy Win32 consumers -- Word, PowerPoint and a drawing program take the SVG instead"
        );
    }
    if o.rasters_embedded > 0 {
        eprintln!(
            "pdfcer: note: page {page_number}: {} element(s) are embedded as alpha bitmaps because EMF cannot express them as vectors ({} for transparency, {} for blend modes, {} gradients, {} images, {} transparency groups); a drawing program's EMF import draws none of those",
            o.rasters_embedded,
            o.ops_rasterised_for_alpha,
            o.blend_modes_dropped,
            o.gradients_rasterised,
            o.images_embedded,
            o.layers_rasterised
        );
    }
    if o.nonzero_fills_multi_subpath > 0 {
        eprintln!(
            "pdfcer: note: page {page_number}: {} nonzero-rule fill(s) have several subpaths; LibreOffice 24.x ignores the fill rule and may show holes where they overlap",
            o.nonzero_fills_multi_subpath
        );
    }
}
