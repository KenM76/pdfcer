//! `print`'s vector route: a page goes to the printer as an Enhanced
//! Metafile when `pdfcer_emf::print_export_with` says the metafile
//! is the whole page, and as a raster otherwise. Each page's route, how its
//! text printed, and any embedded colour profile that could not be used, is
//! reported on stderr (rule 4).

// Called only by the `#[cfg(windows)]` `cmd_print`; pure, so compiled and
// tested everywhere.
#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::BTreeSet;
use std::sync::Arc;

use pdfcer_emf::{
    EmfExport, EmfOptions, EmfText, EmfTextOutcome, PrintMetafileError, print_export_with,
};
use pdfcer_model::page_tree::Page;
use pdfcer_print::private_fonts::{PrivateFonts, installed_font_families};
use pdfcer_render::{DocumentView, RenderOptions};

/// How `print` sends a vector page's text to the printer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum PrintTextArg {
    /// Send text as text in the document's own fonts, so the printer or a
    /// PDF printer receives real characters. A font that cannot be sent
    /// prints as outlines instead, and stderr says how many and why.
    #[default]
    Fonts,
    /// Send every character as an outline shape, as earlier versions did.
    Outlines,
}

/// The fonts one print job has loaded. Keep it alive until the job has
/// ended: dropping it releases the fonts the spooler reads.
#[derive(Debug, Default)]
pub(crate) struct JobFonts {
    text: EmfText,
    installed: Arc<BTreeSet<String>>,
    loaded: PrivateFonts,
}

impl JobFonts {
    /// The job's fonts for `--print-text mode`; `fonts` lists the installed
    /// families once per job.
    pub(crate) fn new(mode: PrintTextArg) -> Self {
        match mode {
            PrintTextArg::Fonts => Self {
                text: EmfText::EmbeddedFonts,
                installed: Arc::new(installed_font_families()),
                loaded: PrivateFonts::new(),
            },
            PrintTextArg::Outlines => Self::default(),
        }
    }
}

/// The page as a printable metafile at `scale` device pixels per point, or
/// `Err` with the reason it prints as an image. `vector_transparency` is
/// `--vector-transparency`, `vector_shadings` `--vector-shadings`. The
/// page's fonts are loaded into `fonts`; if any will not load, the whole
/// page's text prints as outlines, counted as unloadable.
pub(crate) fn vector_page(
    view: &DocumentView<'_>,
    page: &Page,
    scale: f32,
    options: &RenderOptions,
    vector_transparency: bool,
    vector_shadings: bool,
    fonts: &mut JobFonts,
) -> Result<EmfExport, String> {
    let emf = EmfOptions::default()
        .with_raster_dpi(scale * 72.0)
        .with_vector_transparency(vector_transparency)
        .with_vector_shadings(vector_shadings)
        .with_text(fonts.text)
        .with_installed_faces(Arc::clone(&fonts.installed));
    let export = |emf: &EmfOptions| {
        print_export_with(view, page, options, emf).map_err(|e| match e {
            PrintMetafileError::Raster(why) => why.as_str().to_owned(),
            other => other.to_string(),
        })
    };
    let first = export(&emf)?;
    if first
        .faces
        .iter()
        .all(|f| fonts.loaded.load(&f.name, &f.data))
    {
        return Ok(first);
    }
    // A face the player cannot load would draw glyph ids in a substitute.
    let mut outlines = export(&emf.with_text(EmfText::Outlines))?;
    let t = &first.outcome.text;
    outlines.outcome.text.fallback_unloadable = t.runs_as_text + t.runs_as_outlines();
    Ok(outlines)
}

/// Say how page `index` (0-based) printed its text, when it had any.
fn report_text(index: usize, t: &EmfTextOutcome) {
    let outlines = t.runs_as_outlines();
    if t.runs_as_text + outlines == 0 {
        return;
    }
    let why: Vec<String> = t
        .reasons()
        .iter()
        .map(|(r, n)| format!("{r} {n}"))
        .collect();
    eprintln!(
        "pdfcer: page {}: text: {} run(s) as text in the document's fonts, {outlines} as outlines{}",
        index + 1,
        t.runs_as_text,
        if why.is_empty() {
            String::new()
        } else {
            format!(" ({})", why.join(", "))
        }
    );
    if t.runs_preview_print_only > 0 {
        eprintln!(
            "pdfcer: page {}: text: {} of the text run(s) use fonts licensed for preview & print only; a printer that writes a document (PDF, XPS) may turn them into outlines",
            index + 1,
            t.runs_preview_print_only
        );
    }
}

/// Say how page `index` (0-based) printed: `vector`, or `raster (why)`;
/// with `vector_transparency`, what it wrote as regions and as pixels; with
/// `vector_shadings`, what it wrote as triangles.
pub(crate) fn report_route(
    index: usize,
    route: &Result<EmfExport, String>,
    vector_transparency: bool,
    vector_shadings: bool,
) {
    match route {
        Ok(export) => {
            eprintln!("pdfcer: page {}: vector", index + 1);
            if vector_transparency {
                let o = &export.outcome;
                eprintln!(
                    "pdfcer: page {}: vector-transparency {} pixel_patches={}",
                    index + 1,
                    crate::render_export::emf_vector_fields(&o.vectorised),
                    o.patches.rasters
                );
                eprintln!(
                    "pdfcer: page {}: vector-transparency-not-flat {}",
                    index + 1,
                    crate::render_export::emf_not_flat_fields(&o.vectorised.not_flat)
                );
                if let Some(note) = crate::render_export::vector_note(&o.vectorised) {
                    eprintln!("pdfcer: note: page {}: {note}", index + 1);
                }
            }
            if vector_shadings {
                let s = &export.outcome.shadings;
                eprintln!(
                    "pdfcer: page {}: vector-shadings {}",
                    index + 1,
                    crate::render_export::emf_shading_fields(s)
                );
                if let Some(note) = crate::render_export::shading_note(s) {
                    eprintln!("pdfcer: note: page {}: {note}", index + 1);
                }
            }
            report_text(index, &export.outcome.text);
            report_unmodelled(index, &export.outcome.diagnostics);
            report_image_limits(index, &export.outcome.diagnostics);
        }
        Err(why) => eprintln!("pdfcer: page {}: raster ({why})", index + 1),
    }
}

/// What a raster-printed page `index` (0-based) discloses from its
/// render: spot colorants flattened, and images left out or reduced.
pub(crate) fn page_notes(index: usize, d: &pdfcer_render::Diagnostics) {
    crate::render_export::note_spots_flattened(&format!("page {}: ", index + 1), d);
    report_image_limits(index, d);
}

/// Say when page `index` (0-based) left images out for size or drew them
/// from a reduced decode (rule 4). Printing renders under the library's
/// fallback image budget, so no flag is named.
pub(crate) fn report_image_limits(index: usize, d: &pdfcer_render::Diagnostics) {
    for line in image_limit_lines(d) {
        eprintln!("pdfcer: page {}: {line}", index + 1);
    }
}

fn image_limit_lines(d: &pdfcer_render::Diagnostics) -> Vec<String> {
    let left_out = (d.images_over_limit > 0).then(|| {
        format!(
            "{} image(s) left out: predicted to exceed an image limit",
            d.images_over_limit
        )
    });
    left_out
        .into_iter()
        .chain(crate::image_limits::reduced_line(d))
        .collect()
}

/// Say when page `index` (0-based) used embedded colour profiles that no
/// transform could be built from, and why, so their colours came from the
/// profile's `/Alternate` space instead (ISO 32000-2 §8.6.5.5; rule 4).
pub(crate) fn report_unmodelled(index: usize, d: &pdfcer_render::Diagnostics) {
    let n = d.icc_profiles_unmodelled;
    if n > 0 {
        let s = if n == 1 { "" } else { "s" };
        eprintln!(
            "pdfcer: page {}: {n} embedded colour profile{s} could not be used ({}); \
             those colours print from the profile's alternate colour space",
            index + 1,
            unmodelled_reasons(d)
        );
    }
}

/// The non-zero refusal reasons behind `icc_profiles_unmodelled`, e.g.
/// `1 unreadable, 2 not matching /N`.
fn unmodelled_reasons(d: &pdfcer_render::Diagnostics) -> String {
    [
        (d.icc_profiles_unparsed, "unreadable"),
        (
            d.icc_output_intent_unparsed,
            "output intent profile unreadable",
        ),
        (d.icc_profiles_without_chain, "not convertible"),
        (d.icc_profiles_probe_refused, "not matching /N"),
    ]
    .iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, why)| format!("{count} {why}"))
    .collect::<Vec<_>>()
    .join(", ")
}

/// Why a whole job prints as images: the clause after "every sheet prints
/// as an image".
pub(crate) fn why_all_raster(
    output: &crate::print_output::PrintOutput,
    imposed: bool,
) -> &'static str {
    use crate::print_output::ColorArg;
    if output.print_as_image {
        " (--print-as-image)"
    } else if output.separations {
        " (separation plates)"
    } else if imposed {
        " (imposed sheets)"
    } else if output.color == ColorArg::Grayscale {
        " (--color grayscale)"
    } else if output.color == ColorArg::BlackOnly {
        " (--color black-only)"
    } else if let Some(icc) = &output.printer_colour {
        match icc {
            crate::print_icc::IccPrint::Printer(..) => " (--printer-profile)",
            crate::print_icc::IccPrint::Proof(..) => " (--proof-profile)",
        }
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdfcer_model::document::Document;

    fn one_page(content: &str, resources: &str) -> Document {
        let bodies = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R \
                 /Resources {resources} >>"
            ),
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ),
        ];
        let mut buf = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (i, body) in bodies.iter().enumerate() {
            offsets.push(buf.len());
            buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
        }
        let xref = buf.len();
        buf.extend_from_slice(b"xref\n0 5\n0000000000 65535 f \n");
        for off in offsets {
            buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        buf.extend_from_slice(
            format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
        );
        Document::from_bytes(buf).expect("fixture loads")
    }

    /// A print page says how many images were left out and how many were
    /// reduced, and nothing when neither happened.
    #[test]
    fn a_printed_page_discloses_images_left_out_and_reduced() {
        let mut d = pdfcer_render::Diagnostics::default();
        assert!(image_limit_lines(&d).is_empty());
        d.images_reduced = 2;
        d.largest_reduction = Some(pdfcer_render::image::ReducedDecode {
            declared: (400, 300),
            decoded: (100, 75),
        });
        let reduced = "2 image(s) drawn at reduced size to fit the memory budget; \
                       largest 400x300 decoded at 100x75";
        assert_eq!(image_limit_lines(&d), [reduced]);
        d.images_over_limit = 1;
        let left_out = "1 image(s) left out: predicted to exceed an image limit";
        assert_eq!(image_limit_lines(&d), [left_out, reduced]);
    }

    fn route(doc: &Document) -> Result<Vec<u8>, String> {
        route_with(doc, false, false).map(|e| e.emf)
    }

    fn route_with(doc: &Document, vector: bool, shadings: bool) -> Result<EmfExport, String> {
        let page = pdfcer_model::page_tree::pages(doc)
            .expect("pages")
            .remove(0);
        let view = DocumentView::new(doc, doc.bytes(), doc.version());
        vector_page(
            &view,
            &page,
            2.0,
            &RenderOptions::default(),
            vector,
            shadings,
            &mut JobFonts::new(PrintTextArg::Outlines),
        )
    }

    #[test]
    fn an_opaque_drawing_prints_as_vector() {
        let doc = one_page(
            "1 0 0 rg 10 10 50 50 re f 0 G 2 w 0 0 m 100 100 l S",
            "<< >>",
        );
        let emf = route(&doc).expect("vector");
        // EMR_HEADER (type 1) opens every metafile.
        assert_eq!(&emf[..4], &1u32.to_le_bytes());
    }

    #[test]
    fn a_semi_transparent_fill_falls_back_to_raster() {
        let doc = one_page(
            "/G0 gs 1 0 0 rg 10 10 50 50 re f",
            "<< /ExtGState << /G0 << /ca 0.5 >> >> >>",
        );
        assert_eq!(route(&doc), Err("semi-transparent paint".to_owned()));
    }

    #[test]
    fn a_multiply_blend_falls_back_to_raster() {
        let doc = one_page(
            "0 0 1 rg 0 0 60 60 re f /G0 gs 1 0 0 rg 30 30 60 60 re f",
            "<< /ExtGState << /G0 << /BM /Multiply >> >> >>",
        );
        assert_eq!(route(&doc), Err("blend mode".to_owned()));
    }

    #[test]
    fn with_vector_transparency_a_flat_transparent_page_prints_as_vector() {
        let doc = one_page(
            "0 0 1 rg 0 0 60 60 re f /G0 gs 1 0 0 rg 30 30 60 60 re f",
            "<< /ExtGState << /G0 << /BM /Multiply /ca 0.5 >> >> >>",
        );
        let export = route_with(&doc, true, false).expect("vector");
        let v = export.outcome.vectorised;
        assert_eq!((v.ops, v.blends, v.alpha, v.patched()), (1, 1, 1, 0));
        assert_eq!(export.outcome.patches.rasters, 0);
    }

    #[test]
    fn with_vector_shadings_a_shaded_page_prints_as_vector() {
        let doc = one_page(
            "/Sh0 sh",
            "<< /Shading << /Sh0 << /ShadingType 2 /ColorSpace /DeviceRGB \
             /Coords [0 0 100 0] /Extend [true true] /Function << /FunctionType 2 \
             /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >> >> >> >>",
        );
        assert_eq!(route(&doc), Err("shading".to_owned()));
        let export = route_with(&doc, false, true).expect("vector");
        let s = export.outcome.shadings;
        assert_eq!((s.vector, s.declined()), (1, 0));
        assert!(s.triangles > 0);
    }
}
