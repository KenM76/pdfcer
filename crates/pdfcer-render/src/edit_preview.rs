//! Outlines for a typing preview: [`TextEditPreview`]
//! turned into page-space glyph paths through the same font loading the
//! page renderer uses, so a shell can draw typed text in the run's own font
//! before the edit is committed.
//!
//! Each verb has an `f32` form and a precise one. A page coordinate near
//! 2,384 pt has an `f32` step of 0.000244 pt, which is half a device pixel
//! at 2,000 px per point: past that zoom use [`preview_outlines_at_origin`],
//! [`paint_dimension_preview64`] and [`paint_text_annotation_preview64`].

use pdfcer_model::view::DocumentView;
use pdfcer_text::edit_preview::TextEditPreview;
use tiny_skia::{Path, Transform};

use crate::font::program::FontProgram;
use crate::font::{FontEnvironment, GlyphSource};
use crate::gstate::Mat64;
use crate::text::{self, UnsupportedFont};

/// Why a preview carries no outlines.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum OutlineSkip {
    /// The font's machinery is outside what the renderer draws; the page
    /// renderer skips the same text.
    Unsupported(UnsupportedFont),
    /// A Type 3 font (§9.6.5): its glyphs are content streams, not
    /// outlines. The shell falls back to its own drawing of `preview.bbox`.
    Type3,
    /// The font program (embedded or substitute) could not be parsed.
    ProgramUnreadable,
}

/// The coordinate space of the paths in a [`PreviewOutlines`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum OutlineSpace {
    /// PDF page user space: each path is already at its place on the page.
    /// What [`preview_outlines`] returns.
    #[default]
    Page,
    /// Page user space with the glyph's own origin subtracted: path `i` is
    /// placed by adding `(matrix[4], matrix[5])` of `preview.glyphs[i]`.
    /// What [`preview_outlines_at_origin`] returns.
    GlyphOrigin,
}

/// Outlines for each glyph of a [`TextEditPreview`].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct PreviewOutlines {
    /// One entry per `preview.glyphs`, same order. `None` for a glyph with
    /// no outline (a space) or a GID the font cannot resolve. Coordinates
    /// are in [`Self::space`].
    pub glyphs: Vec<Option<Path>>,
    /// Which space the coordinates of [`Self::glyphs`] are in.
    pub space: OutlineSpace,
    /// Whose shapes these are (decision 012): the document's own program,
    /// a bundled substitute or an operator-supplied face. A substitute is
    /// a disclosure the shell owes the operator, off-canvas (rule 4).
    pub source: Option<GlyphSource>,
    /// Set when there are no outlines at all, and why.
    pub skipped: Option<OutlineSkip>,
}

/// Outlines for `preview`, loaded through [`crate::text::load`] with `env`
/// (the same environment the page is rendered with, so substitutes match).
///
/// Each glyph path is the font program's outline scaled by `1/upem` and
/// then by the glyph's `matrix` (§9.4.4 `Trm`, already including `Tfs`,
/// `Th`, `Trise`, `Tm` and the CTM). Fill with `preview.fill` and stroke
/// with `preview.stroke` per `preview.render_mode` (§9.3.6).
///
/// A glyph with [`PreviewGlyph::fallback`](pdfcer_text::edit_preview::PreviewGlyph::fallback)
/// set is drawn from `preview.fallback`'s face; a fallback face that does
/// not load leaves those glyphs `None` and the rest drawn. `source` and
/// `skipped` describe the run's own font.
///
/// Loads and parses the fonts on every call; the cost is the fonts', not
/// the page's.
#[must_use]
pub fn preview_outlines(
    doc: &DocumentView<'_>,
    preview: &TextEditPreview,
    env: &FontEnvironment,
) -> PreviewOutlines {
    outlines_in(doc, preview, env, OutlineSpace::Page)
}

/// [`preview_outlines`] with each path relative to its glyph's own origin
/// ([`OutlineSpace::GlyphOrigin`]), for drawing at deep zoom.
///
/// Path `i` is the font program's outline through the linear part of
/// `preview.glyphs[i].matrix`, computed in `f64`; its origin on the page is
/// `(matrix[4], matrix[5])`, which the caller maps to the device in `f64`
/// and applies as the fill transform's translation. A coordinate is then at
/// most the glyph's own size, so its `f32` rounding is about `3e-8` of that
/// size instead of `3e-8` of the page.
///
/// `source`, `skipped` and the fallback face are as for
/// [`preview_outlines`].
#[must_use]
pub fn preview_outlines_at_origin(
    doc: &DocumentView<'_>,
    preview: &TextEditPreview,
    env: &FontEnvironment,
) -> PreviewOutlines {
    outlines_in(doc, preview, env, OutlineSpace::GlyphOrigin)
}

fn outlines_in(
    doc: &DocumentView<'_>,
    preview: &TextEditPreview,
    env: &FontEnvironment,
    space: OutlineSpace,
) -> PreviewOutlines {
    let none = |skip| PreviewOutlines {
        glyphs: vec![None; preview.glyphs.len()],
        space,
        source: None,
        skipped: Some(skip),
    };
    let program = (preview.font_program.as_ref(), preview.cid_to_gid.as_ref());
    let own = match load_face(doc, &preview.font, program, env) {
        Ok(loaded) => loaded,
        Err(skip) => return none(skip),
    };
    let source = Some(own.source);
    let own = match Face::parse(&own) {
        Ok(face) => face,
        Err(skip) => {
            return PreviewOutlines {
                source,
                ..none(skip)
            };
        }
    };
    let fallback = preview
        .fallback
        .as_ref()
        .and_then(|f| load_face(doc, &f.font, (f.font_program.as_ref(), None), env).ok());
    let fallback = fallback.as_ref().and_then(|l| Face::parse(l).ok());
    let glyphs = preview
        .glyphs
        .iter()
        .map(|g| {
            let face = if g.fallback { fallback.as_ref()? } else { &own };
            face.outline(g.code, g.matrix, space)
        })
        .collect();
    PreviewOutlines {
        glyphs,
        space,
        source,
        skipped: None,
    }
}

/// A preview face, from `program` when the edit has not embedded it yet.
fn load_face(
    doc: &DocumentView<'_>,
    font: &pdfcer_model::object::Dict,
    (program, map): (Option<&Vec<u8>>, Option<&Vec<u8>>),
    env: &FontEnvironment,
) -> Result<text::LoadedFont, OutlineSkip> {
    match program {
        Some(p) => text::load_with_program(doc, font, env, p.clone(), map.cloned()),
        None => text::load(doc, font, env),
    }
    .map_err(OutlineSkip::Unsupported)
}

/// One loaded, parsed face of a preview.
struct Face<'a> {
    loaded: &'a text::LoadedFont,
    program: FontProgram<'a>,
    upem: f32,
}

impl<'a> Face<'a> {
    fn parse(loaded: &'a text::LoadedFont) -> Result<Self, OutlineSkip> {
        if loaded.is_type3() {
            return Err(OutlineSkip::Type3);
        }
        let program =
            FontProgram::parse(loaded.data.bytes()).map_err(|_| OutlineSkip::ProgramUnreadable)?;
        let upem = match program.upem() {
            u if u > 0.0 => u,
            _ => 1000.0,
        };
        Ok(Self {
            loaded,
            program,
            upem,
        })
    }

    fn outline(&self, code: u32, matrix: [f64; 6], space: OutlineSpace) -> Option<Path> {
        let gid = self.loaded.gid(code, Some(&self.program))?;
        let path = self.program.outline(gid).ok()??;
        match space {
            OutlineSpace::Page => {
                path.transform(to_transform(matrix).pre_scale(1.0 / self.upem, 1.0 / self.upem))
            }
            OutlineSpace::GlyphOrigin => {
                let [a, b, c, d, _, _] = matrix;
                let k = 1.0 / f64::from(self.upem);
                let linear = Mat64::from_row(a * k, b * k, c * k, d * k, 0.0, 0.0);
                crate::deep_zoom::map_path(&path, linear)
            }
        }
    }
}

/// PDF `[a b c d e f]` (x' = ax + cy + e) as a tiny-skia transform.
#[allow(clippy::cast_possible_truncation)] // tiny-skia is f32 throughout.
fn to_transform(m: [f64; 6]) -> Transform {
    Transform::from_row(
        m[0] as f32,
        m[1] as f32,
        m[2] as f32,
        m[3] as f32,
        m[4] as f32,
        m[5] as f32,
    )
}

/// Paint a ce dimension drag preview
/// ([`pdfcer_dimension::DimensionPreview`]) onto `pixmap`.
///
/// `page_to_device` maps PDF page user space to `pixmap` pixels, as for
/// the page render. The appearance is run through the same interpreter,
/// with its own `/Resources`, that paints the committed `/AP` (whose
/// `/BBox` equals `/Rect` under an identity `/Matrix`, so §12.5.5
/// placement is the identity), so the preview's pixels are the commit's.
/// Paints over whatever `pixmap` holds; a shell compositing it over the
/// page passes a transparent pixmap.
///
/// Returns the interpreter's diagnostics. A content stream the baker
/// wrote and the parser refuses paints nothing and is reported as one
/// `sample_ops` entry.
#[must_use]
pub fn paint_dimension_preview(
    doc: &DocumentView<'_>,
    preview: &pdfcer_dimension::DimensionPreview,
    options: &crate::RenderOptions,
    page_to_device: Transform,
    pixmap: &mut tiny_skia::Pixmap,
) -> crate::Diagnostics {
    let to_device = Mat64::from_f32(page_to_device);
    paint_dimension_preview64(doc, preview, options, to_device, pixmap)
}

/// [`paint_dimension_preview`] with the page-to-device transform in `f64`,
/// for a ce dimension drag at deep zoom.
///
/// Pass the transform the page patch under it was rendered with:
/// [`RegionGeometry::ctm64`](crate::RegionGeometry::ctm64) of
/// [`region_base_geometry`](crate::region_base_geometry), or the same six
/// coefficients through [`Mat64::from_row`]. The interpreter starts from it
/// unnarrowed, as [`render_page_region`](crate::render_page_region) does
/// for the committed `/AP`, so the two paint the same pixels at any zoom
/// the region render holds. An `f32` transform rounds a translation of a
/// few million pixels to a step of half a pixel.
#[must_use]
pub fn paint_dimension_preview64(
    doc: &DocumentView<'_>,
    preview: &pdfcer_dimension::DimensionPreview,
    options: &crate::RenderOptions,
    page_to_device: Mat64,
    pixmap: &mut tiny_skia::Pixmap,
) -> crate::Diagnostics {
    let ap = &preview.appearance;
    paint_appearance(
        doc,
        (&ap.ap_dict, &ap.ap_content),
        "ce dimension preview",
        options,
        page_to_device,
        pixmap,
    )
}

/// Paint a text annotation that is not in the document yet, or a text box
/// being retyped, onto `pixmap`: the `authored` field of a
/// [`pdfcer_forms::annot_author::FreeTextPreview`], or any
/// [`build_text_annotation`](pdfcer_forms::annot_author::build_text_annotation)
/// result whose appearance box is the size of its rectangle.
///
/// `page_to_device` maps PDF page user space to `pixmap` pixels, as for the
/// page render, so it carries the page rotation and the scale. The
/// appearance is placed at `authored.rect` (its `/BBox` is the rectangle's
/// size under an identity `/Matrix`, so §12.5.5 placement is a translation)
/// and run through the interpreter that paints the committed `/AP`, with its
/// own `/Resources`, so the preview's pixels are the commit's. Paints over
/// whatever `pixmap` holds.
///
/// Returns the interpreter's diagnostics, as [`paint_dimension_preview`]
/// does.
#[must_use]
pub fn paint_text_annotation_preview(
    doc: &DocumentView<'_>,
    authored: &pdfcer_forms::annot_author::AuthoredTextAnnot,
    options: &crate::RenderOptions,
    page_to_device: Transform,
    pixmap: &mut tiny_skia::Pixmap,
) -> crate::Diagnostics {
    let (bx, by) = bbox_origin(&authored.ap_dict);
    #[allow(clippy::cast_possible_truncation)] // tiny-skia is f32 throughout.
    let placed = page_to_device.pre_translate(
        (authored.rect.llx - bx) as f32,
        (authored.rect.lly - by) as f32,
    );
    paint_appearance(
        doc,
        (&authored.ap_dict, &authored.ap_content),
        "text annotation preview",
        options,
        Mat64::from_f32(placed),
        pixmap,
    )
}

/// [`paint_text_annotation_preview`] with the page-to-device transform in
/// `f64`, for a text annotation typed or moved at deep zoom.
///
/// `page_to_device` is as for [`paint_dimension_preview64`]. The shift to
/// `authored.rect` is composed in `f64` too.
#[must_use]
pub fn paint_text_annotation_preview64(
    doc: &DocumentView<'_>,
    authored: &pdfcer_forms::annot_author::AuthoredTextAnnot,
    options: &crate::RenderOptions,
    page_to_device: Mat64,
    pixmap: &mut tiny_skia::Pixmap,
) -> crate::Diagnostics {
    let (bx, by) = bbox_origin(&authored.ap_dict);
    let shift = Mat64::from_row(
        1.0,
        0.0,
        0.0,
        1.0,
        authored.rect.llx - bx,
        authored.rect.lly - by,
    );
    paint_appearance(
        doc,
        (&authored.ap_dict, &authored.ap_content),
        "text annotation preview",
        options,
        shift.post_concat(page_to_device),
        pixmap,
    )
}

/// The lower-left corner of a form's `/BBox`; the origin when it has none.
fn bbox_origin(ap_dict: &pdfcer_model::object::Dict) -> (f64, f64) {
    use pdfcer_model::object::Object;
    let num = |o: Option<&Object>| match o {
        #[allow(clippy::cast_precision_loss)] // a coordinate, far below 2^53.
        Some(Object::Integer(i)) => *i as f64,
        Some(Object::Real(r)) => *r,
        _ => 0.0,
    };
    let bbox = ap_dict
        .get(b"BBox")
        .and_then(Object::as_array)
        .unwrap_or(&[]);
    let (x0, y0, x1, y1) = (
        num(bbox.first()),
        num(bbox.get(1)),
        num(bbox.get(2)),
        num(bbox.get(3)),
    );
    (x0.min(x1), y0.min(y1))
}

/// Run a baked appearance (`/AP` form dictionary, content bytes) through the
/// page interpreter under `transform`. `what` names it in the diagnostic for
/// content the parser refuses.
fn paint_appearance(
    doc: &DocumentView<'_>,
    (ap_dict, ap_content): (&pdfcer_model::object::Dict, &[u8]),
    what: &str,
    options: &crate::RenderOptions,
    transform: Mat64,
    pixmap: &mut tiny_skia::Pixmap,
) -> crate::Diagnostics {
    let Ok(content) = pdfcer_model::content::ContentStream::parse(ap_content.to_vec()) else {
        let mut diag = crate::Diagnostics::default();
        diag.sample_ops
            .push(format!("{what}: appearance did not parse"));
        return diag;
    };
    let resources = ap_dict
        .get(b"Resources")
        .and_then(pdfcer_model::object::Object::as_dict)
        .cloned()
        .unwrap_or_default();
    crate::interpret::run(
        doc,
        &content,
        &resources,
        &options.fonts,
        crate::gstate::GraphicsState::default_with_ctm64(transform),
        pixmap,
        None,
        options.policy(),
    )
}
