//! # SVG export — a page written as vector graphics (`Pass 248.1`)
//!
//! Turns one page into an SVG 1.1 document (plus the one CSS Compositing
//! property, `mix-blend-mode`) that drawing program, Word/PowerPoint, LibreOffice
//! and every browser open — **from the renderer's own recording**, so the
//! SVG contains exactly the geometry the raster painted, in the same device
//! space, at the same scale.
//!
//! ## 1. The one design decision
//!
//! Two routes were available (`docs/export-and-copy-out-plan.md` §1):
//! walk the editing model (`pdfcer_vector::decompose::PageObjects`, the way DXF
//! export does), or consume the display list ([`crate::display_list`]).
//! The editing model carries no images, clips, transparency, blend modes,
//! shadings or Type 3 glyphs, and writing an SVG from it would have been a
//! **second interpreter** of the content stream — the trap this project has
//! now written down more than three times. So this module consumes
//! [`crate::display_list::Op`]s: one interpreter, no drift, and the SVG
//! renders identically to `pdfcer export-image --format png` of the same
//! page (the oracle test in `tests/export_svg.rs` rasterises the SVG with
//! `resvg` and compares).
//!
//! The cost of that route is the display list's refusal list — shadings,
//! soft masks, overprint, non-separable per-paint blends, non-isolated
//! groups — and it is paid **without weakening the cache's posture**
//! (`R211`): the recorder has an *export* mode ([`crate::display_list::ExportState`])
//! in which every site that would refuse instead rasterises that ONE
//! operator at the recording scale and records it as an image fill (or,
//! since `Pass 248.3`, records an axial / focal-radial shading as a NATIVE
//! gradient brush), keeps
//! a soft mask with its layer, or records the isolated / `Normal`
//! approximation — and COUNTS it, so [`SvgOutcome::tally`] can say what is
//! raster inside the file and what was approximated. Rule 4 (fuzzy, never
//! sneaky): the SVG never refuses, and never pretends.
//!
//! ## 2. Coordinate system, units, resolution
//!
//! The recording scale is `raster_dpi / 72` ([`SvgOptions::raster_dpi`],
//! default 300). Every vector coordinate is written in **device pixels at
//! that scale**, and the root element carries `width`/`height` in **points**
//! plus a `viewBox` in device pixels, so a consumer places the page at its
//! physical size while the vectors keep full precision. Recording at the
//! raster DPI rather than at 72 is what makes an embedded raster (a
//! shading, a soft mask) print-grade instead of screen-grade, and it also
//! makes every device-dependent decision the interpreter takes — hairline
//! width, image minification filter — the right one for that resolution.
//!
//! `page_device_geometry` bakes `/MediaBox`/`/CropBox` origin, the y-flip
//! and `/Rotate` into the recording CTM, so SVG's y-down space is the
//! device space with no further transform.
//!
//! ## 3. What each op becomes
//!
//! | recorded | SVG |
//! |---|---|
//! | `Op::Fill` with a solid brush | `<path d="…" fill="rgb()" fill-opacity fill-rule>` — the path is pre-transformed into device space |
//! | `Op::Fill` with an image brush | `<clipPath>` of the fill path, then `<image>` with `transform="matrix(ctm ∘ image_to_user)"` and a PNG-with-alpha data URI |
//! | `Op::Fill` with a gradient brush (`Pass 248.3`: an axial or focal-radial shading) | `<linearGradient>` / `<radialGradient gradientUnits="userSpaceOnUse" gradientTransform=…>` with the ramp thinned to its informative stops, `spreadMethod="pad"`; an `/Extend` = false end becomes a `<clipPath>` (the band between the end perpendiculars, or the outer circle) |
//! | `Op::Stroke` | `<path transform="matrix(ctm)" fill="none" stroke=… stroke-width=…>` — path space kept so a non-uniform CTM scales the width the way §8.4.3.2 says; a hairline gets `vector-effect="non-scaling-stroke"`; a dash array is **pre-applied** with `Path::dash` (tiny-skia exposes no accessor for the array) and counted |
//! | `Op::Layer` | `<g opacity style="mix-blend-mode:…" mask="url(#m)">` — group opacity in SVG *is* isolated-group compositing, which is the semantics the layer recorded |
//! | a clip | `<clipPath id clip-path="url(#parent)">` — intersection with the enclosing clip is expressed on the `<clipPath>` element itself, so a leaf reference carries the whole chain |
//! | a kept soft mask | `<mask maskUnits="userSpaceOnUse" style="color-interpolation:sRGB"><image …grey PNG…>` — luminance from the coverage bytes, 1:1 |
//!
//! Text is glyph outlines by default. That is what "renders identically
//! everywhere" costs, and what every PDF→SVG converter people trust does by
//! default; the CLI says so once per export.
//!
//! [`SvgText::KeepText`] writes each run it can as one `<text>` element
//! (selectable, searchable) in a subset web font embedded as an
//! `@font-face` data URI inside a `<style>` — see `svg_text` for which runs
//! qualify and `font::webfont` for the font rebuild. Each character gets its
//! own `x` from the PDF's own positions, and kerning, ligatures and
//! contextual alternates are switched off in CSS, so the consumer's shaper
//! cannot move a glyph. Runs that do not qualify stay outlines and are
//! counted per reason in [`SvgTextOutcome`]. Consumers that ignore
//! `<style>` (Word's importer) or data-URI fonts (a drawing program) show kept text
//! in a substitute font; that is why outlines stay the default.
//!
//! ## 4. What Word's importer needs, and why the file is shaped this way
//!
//! Word/PowerPoint's SVG importer is not a browser: no `<style>` blocks,
//! no CSS classes, no external references, `<image>` must be a data URI,
//! `mix-blend-mode` is ignored (shown `Normal`). So everything is a
//! presentation attribute, every raster is inline, and the disclosure —
//! not the file — carries the fact that a blend mode will not survive
//! there. A drawing program and browsers honour all of it.
//!
//! ## Failure modes
//!
//! [`crate::RenderError`] — the same set a render produces. `BadRasterSize`
//! if the page has no extent or the scale would exceed the guard;
//! `Content` for an undecodable stream; `Cancelled`. A page whose
//! resolution would put the CTM past `f32` precision is refused as
//! `BadRasterSize` too, since an export cannot fall back the way the cache
//! does.

use std::fmt::Write as _;
use std::sync::Arc;

use pdfcer_model::document::Document;
use pdfcer_model::page_tree::Page;
use pdfcer_model::view::DocumentView;
use tiny_skia::{
    BlendMode, FillRule, LineCap, LineJoin, Mask, Path, PathSegment, Pixmap, Transform,
};

use crate::RenderError;
use crate::canvas::{Brush, BrushSpec, LayerPaint};
use crate::display_list::{ClipDef, ClipId, ExportTally, Op, record_page_for_export};
use crate::export::Rgb;
use crate::font::RenderOptions;
use crate::interpret::Diagnostics;

pub use crate::display_list::ExportTally as SvgTally;

/// How an SVG is written.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SvgOptions {
    /// The recording resolution — the DPI at which anything that has to
    /// be embedded as raster (a shading, a soft mask, an image the file
    /// carried) is sampled, and the scale every coordinate is written at.
    /// Vectors are exact at any value; **300** (print grade) is the
    /// default because an embedded raster cannot be re-sampled later.
    pub raster_dpi: f32,
    /// An opaque background rectangle under the page, or `None` for a
    /// transparent page — the default, because SVG carries transparency
    /// natively and painting paper into a vector file is a choice.
    pub background: Option<Rgb>,
    /// Whether text is written as glyph outlines or as `<text>` with its
    /// fonts embedded. Outlines by default: they render identically
    /// everywhere, including Word's importer, which ignores `<style>`.
    pub text: SvgText,
    /// Composite every top-level blended op (a `/Multiply` highlight)
    /// against what lies under it and write the resulting pixels, instead
    /// of `mix-blend-mode`. Off by default: browsers blend natively. On
    /// for a consumer that ignores the property (Word, the clipboard),
    /// where an unflattened highlight paints opaque over its text.
    pub flatten_blends: bool,
    /// Where a blend is flattened, first try keeping it a vector: the mark,
    /// made source-over, moved beneath the page, taken only where that
    /// looks the same as the blend (a highlight over black text on white).
    /// The rest become pixels. On by default; off writes every flattened
    /// blend as pixels.
    pub underlay_blends: bool,
}

/// How an SVG writes text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum SvgText {
    /// Every glyph is a filled path. Renders the same everywhere; the text
    /// is not selectable or searchable.
    #[default]
    Outlines,
    /// Each run that can be kept renders as one `<text>` element, its
    /// font subset and embedded as an `@font-face` data URI. A run that
    /// cannot be kept is written as outlines and counted in
    /// [`SvgTextOutcome`].
    KeepText,
}

/// What [`SvgText::KeepText`] did. All zero under [`SvgText::Outlines`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct SvgTextOutcome {
    /// Runs written as `<text>`.
    pub runs_as_text: usize,
    /// Fonts embedded as `@font-face`.
    pub fonts_embedded: usize,
    /// Runs left as outlines: the font program is not one the export can
    /// rebuild (neither an sfnt, bare CFF nor Type 1).
    pub fallback_not_sfnt: usize,
    /// Runs left as outlines: stroked, clipping, pattern, shading or
    /// soft-masked text, or colour/blend/clip changing within the run.
    pub fallback_paint: usize,
    /// Runs left as outlines: a glyph with no single known character (a
    /// ligature, an unmapped code, a character outside the BMP).
    pub fallback_unmapped: usize,
    /// Runs left as outlines: a character already shown with a different
    /// glyph of the same font.
    pub fallback_conflict: usize,
    /// Runs left as outlines: glyphs not on one baseline at one size (a
    /// vertical font, per-glyph rotation, a rise change mid-run).
    pub fallback_geometry: usize,
    /// Runs left as outlines: the font could not be rebuilt for the web.
    pub fallback_font_build: usize,
    /// Runs left as outlines: the font's licence forbids embedding
    /// (`OS/2.fsType` restricted).
    pub fallback_restricted: usize,
}

impl SvgTextOutcome {
    /// Runs left as outlines, every reason summed.
    #[must_use]
    pub fn runs_as_outlines(&self) -> usize {
        self.fallback_not_sfnt
            + self.fallback_paint
            + self.fallback_unmapped
            + self.fallback_conflict
            + self.fallback_geometry
            + self.fallback_font_build
            + self.fallback_restricted
    }
}

impl Default for SvgOptions {
    fn default() -> Self {
        Self {
            raster_dpi: 300.0,
            background: None,
            text: SvgText::Outlines,
            flatten_blends: false,
            underlay_blends: true,
        }
    }
}

impl SvgOptions {
    /// Set the raster/recording resolution.
    #[must_use]
    pub fn with_raster_dpi(mut self, dpi: f32) -> Self {
        self.raster_dpi = dpi;
        self
    }

    /// Set (or clear) the background rectangle.
    #[must_use]
    pub fn with_background(mut self, background: Option<Rgb>) -> Self {
        self.background = background;
        self
    }

    /// Choose outlines or kept text.
    #[must_use]
    pub fn with_text(mut self, text: SvgText) -> Self {
        self.text = text;
        self
    }

    /// Flatten blend modes into pixels; see [`Self::flatten_blends`].
    #[must_use]
    pub fn with_flatten_blends(mut self, flatten: bool) -> Self {
        self.flatten_blends = flatten;
        self
    }

    /// Keep flattened blends vector where they look the same; see
    /// [`Self::underlay_blends`].
    #[must_use]
    pub fn with_underlay_blends(mut self, underlay: bool) -> Self {
        self.underlay_blends = underlay;
        self
    }
}

/// What an export produced beside the bytes — the disclosure.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct SvgOutcome {
    /// The page's physical size, points.
    pub width_pt: f32,
    /// The page's physical size, points.
    pub height_pt: f32,
    /// The recording scale (`raster_dpi / 72`) every coordinate is in.
    pub scale: f32,
    /// Drawing ops written (fills, strokes and groups, recursively).
    pub ops: usize,
    /// `<image>` elements — the file's own images plus every rasterised
    /// fallback in [`Self::tally`].
    pub images_embedded: usize,
    /// Strokes whose dash pattern was pre-applied to the geometry. The
    /// picture is exact; what is lost is the pattern's editability.
    pub dashed_strokes_pre_applied: usize,
    /// Elements written with a `mix-blend-mode` other than normal — the
    /// property Word's importer ignores.
    pub blend_modes_used: usize,
    /// Blended ops written as composited pixels under
    /// [`SvgOptions::flatten_blends`].
    pub blends_flattened: usize,
    /// Of [`Self::blends_flattened`], how many stayed vector: moved beneath
    /// the page as a source-over shape that looks the same. The rest were
    /// written as pixels.
    pub blends_underlaid: usize,
    /// What had to be rasterised or approximated. `is_exact()` when the
    /// whole page went out as geometry.
    pub tally: ExportTally,
    /// The interpreter's honesty report for the walk that produced this
    /// file — the same counters a render returns.
    pub diagnostics: Diagnostics,
    /// What [`SvgText::KeepText`] kept and what it left as outlines.
    pub text: SvgTextOutcome,
}

/// An exported page.
#[derive(Debug, Clone)]
pub struct SvgExport {
    /// The SVG document, UTF-8, no XML declaration (a consumer pasting it
    /// onto a clipboard or into an HTML page does not want one; a file
    /// writer may prepend it).
    pub svg: String,
    /// The disclosure.
    pub outcome: SvgOutcome,
}

/// Export one page of a loaded document as SVG.
///
/// `render` carries every render-affecting choice — fonts, annotation
/// scope, layer visibility, the overprint and spot settings — exactly as
/// for a raster; `svg` carries the two SVG-specific ones. The backdrop
/// field of `render` is ignored: an SVG's background is
/// [`SvgOptions::background`].
///
/// # Errors
///
/// [`RenderError`], as for a render — see the module docs.
///
/// # Example
///
/// ```no_run
/// use pdfcer_model::document::Document;
/// use pdfcer_render::svg::{SvgOptions, export_svg};
/// use pdfcer_render::RenderOptions;
///
/// let doc = Document::from_bytes(std::fs::read("page.pdf")?)?;
/// let page = pdfcer_model::page_tree::pages(&doc)?.remove(0);
/// let out = export_svg(&doc, &page, &RenderOptions::default(), &SvgOptions::default())?;
/// std::fs::write("page.svg", out.svg)?;
/// println!("{} ops, exact: {}", out.outcome.ops, out.outcome.tally.is_exact());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn export_svg(
    doc: &Document,
    page: &Page,
    render: &RenderOptions,
    svg: &SvgOptions,
) -> Result<SvgExport, RenderError> {
    export_svg_view(&doc.view(), page, render, svg)
}

/// [`export_svg`] over a [`DocumentView`] — an edit session's live view,
/// so the SVG shows what the canvas shows.
///
/// # Errors
///
/// As [`export_svg`].
pub fn export_svg_view(
    view: &DocumentView<'_>,
    page: &Page,
    render: &RenderOptions,
    svg: &SvgOptions,
) -> Result<SvgExport, RenderError> {
    let scale = if svg.raster_dpi.is_finite() && svg.raster_dpi > 0.0 {
        svg.raster_dpi / 72.0
    } else {
        300.0 / 72.0
    };
    let keep_text = svg.text == SvgText::KeepText;
    let mut recording = record_page_for_export(view, page, scale, render, keep_text)?;
    let (w, h) = recording.page_size;
    let flattened = if svg.flatten_blends {
        crate::blend_flatten::flatten_blends(
            &mut recording.ops,
            &recording.clips,
            w,
            h,
            svg.underlay_blends,
        )
    } else {
        crate::blend_flatten::Flattened::default()
    };
    let text_plan = keep_text.then(|| crate::svg_text::plan(&recording.ops));

    let mut writer = Writer {
        clips: &recording.clips,
        clip_written: vec![false; recording.clips.len()],
        defs: String::new(),
        body: String::new(),
        next_id: 0,
        masks_written: std::collections::HashMap::new(),
        page_w: w,
        page_h: h,
        ops: 0,
        images: 0,
        dashed: 0,
        blends: 0,
        text_plan: text_plan.as_ref(),
        text_cursor: 0,
    };
    writer.write_font_faces();
    if let Some(bg) = svg.background {
        let _ = writeln!(
            writer.body,
            r#"<rect x="0" y="0" width="{w}" height="{h}" fill="{}"/>"#,
            bg.to_hex()
        );
    }
    writer.write_ops(&recording.ops, 0);

    #[allow(clippy::cast_precision_loss)]
    let (width_pt, height_pt) = (w as f32 / scale, h as f32 / scale);
    Ok(SvgExport {
        svg: assemble(&writer, (w, h), (width_pt, height_pt)),
        outcome: SvgOutcome {
            width_pt,
            height_pt,
            scale,
            ops: writer.ops,
            images_embedded: writer.images,
            dashed_strokes_pre_applied: writer.dashed,
            blend_modes_used: writer.blends,
            blends_flattened: flattened.total(),
            blends_underlaid: flattened.underlaid,
            tally: recording.tally,
            diagnostics: recording.diagnostics,
            text: text_plan
                .as_ref()
                .map(crate::svg_text::TextPlan::outcome)
                .unwrap_or_default(),
        },
    })
}

/// The `<svg>` document around the writer's defs and body.
fn assemble(writer: &Writer<'_>, (w, h): (u32, u32), (width_pt, height_pt): (f32, f32)) -> String {
    let mut out = String::with_capacity(writer.defs.len() + writer.body.len() + 512);
    let _ = write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{}pt" height="{}pt" viewBox="0 0 {w} {h}">"#,
        num(width_pt),
        num(height_pt)
    );
    out.push('\n');
    if !writer.defs.is_empty() {
        out.push_str("<defs>\n");
        out.push_str(&writer.defs);
        out.push_str("</defs>\n");
    }
    out.push_str(&writer.body);
    out.push_str("</svg>\n");
    out
}

// ---------------------------------------------------------------------------
// The writer
// ---------------------------------------------------------------------------

struct Writer<'a> {
    clips: &'a [ClipDef],
    clip_written: Vec<bool>,
    defs: String,
    body: String,
    next_id: usize,
    /// `<mask>` ids already written, by the `Arc<Mask>`'s address — a
    /// run of glyphs under one soft mask shares one definition.
    masks_written: std::collections::HashMap<usize, String>,
    page_w: u32,
    page_h: u32,
    ops: usize,
    images: usize,
    dashed: usize,
    blends: usize,
    /// The kept-text plan, `None` under [`SvgText::Outlines`].
    text_plan: Option<&'a crate::svg_text::TextPlan>,
    /// The next [`Op::Text`]'s index into the plan; the plan was made in
    /// this writer's traversal order.
    text_cursor: usize,
}

impl Writer<'_> {
    fn fresh_id(&mut self, prefix: &str) -> String {
        self.next_id += 1;
        format!("{prefix}{}", self.next_id)
    }

    fn indent(&mut self, depth: usize) {
        for _ in 0..depth {
            self.body.push(' ');
        }
    }

    /// The `clip-path="url(#cN)"` attribute for a recorded clip, writing
    /// the definition (and, recursively, its parents) on first use.
    fn clip_attr(&mut self, clip: Option<ClipId>) -> String {
        let Some(id) = clip else {
            return String::new();
        };
        self.ensure_clip(id);
        format!(r#" clip-path="url(#c{})""#, id.index())
    }

    fn ensure_clip(&mut self, id: ClipId) {
        let i = id.index();
        match self.clip_written.get_mut(i) {
            Some(written) if !*written => *written = true,
            _ => return,
        }
        let Some(parent) = self.clips.get(i).map(|def| def.parent) else {
            return;
        };
        let parent_attr = match parent {
            Some(p) => {
                self.ensure_clip(p);
                format!(r#" clip-path="url(#c{})""#, p.index())
            }
            None => String::new(),
        };
        let Some(def) = self.clips.get(i) else {
            return;
        };
        let mut d = String::new();
        let _ = write!(d, r#"<clipPath id="c{i}"{parent_attr}>"#);
        match def
            .path
            .as_deref()
            .and_then(|p| p.clone().transform(def.ctm))
        {
            Some(path) => {
                let _ = write!(
                    d,
                    r#"<path d="{}" clip-rule="{}"/>"#,
                    path_data(&path),
                    rule_name(def.rule)
                );
            }
            // §8.5.4's empty clip admits nothing: a degenerate rectangle.
            None => d.push_str(r#"<rect x="0" y="0" width="0" height="0"/>"#),
        }
        d.push_str("</clipPath>\n");
        self.defs.push_str(&d);
    }

    fn write_ops(&mut self, ops: &[Op], depth: usize) {
        for op in ops {
            match op {
                Op::Fill {
                    path,
                    brush,
                    rule,
                    ctm,
                    clip,
                    ..
                } => self.write_fill(path, brush, *rule, *ctm, *clip, depth),
                Op::Stroke {
                    path,
                    brush,
                    stroke,
                    ctm,
                    clip,
                    ..
                } => self.write_stroke(path, brush, stroke, *ctm, *clip, depth),
                Op::Layer {
                    paint, ops, mask, ..
                } => {
                    self.write_layer(*paint, ops, mask.as_ref(), depth);
                }
                Op::Text { ops, .. } => {
                    let index = self.text_cursor;
                    self.text_cursor += 1;
                    let planned = self.text_plan.and_then(|p| p.resolved(index).ok());
                    match planned {
                        Some(run) => self.write_text(run, depth),
                        None => self.write_ops(ops, depth),
                    }
                }
                // Cache recordings only; an export never records one.
                Op::Shading(_) => {}
            }
        }
    }

    fn write_fill(
        &mut self,
        path: &Path,
        brush: &BrushSpec,
        rule: FillRule,
        ctm: Transform,
        clip: Option<ClipId>,
        depth: usize,
    ) {
        self.ops += 1;
        let clip_attr = self.clip_attr(clip);
        let blend_attr = self.blend_attr(brush.blend);
        match &brush.brush {
            Brush::Solid { rgba } => {
                // Pre-transformed into device space: a fill has no width to
                // scale, so the transform can be folded into the numbers.
                let Some(device) = path.clone().transform(ctm) else {
                    return;
                };
                self.indent(depth);
                let _ = write!(
                    self.body,
                    r#"<path d="{}" fill="{}"{}{}{}{}{}/>"#,
                    path_data(&device),
                    rgb_css(rgba),
                    opacity_attr("fill-opacity", rgba[3]),
                    if rule == FillRule::EvenOdd {
                        r#" fill-rule="evenodd""#
                    } else {
                        ""
                    },
                    if brush.anti_alias {
                        ""
                    } else {
                        r#" shape-rendering="crispEdges""#
                    },
                    clip_attr,
                    blend_attr
                );
                self.body.push('\n');
            }
            Brush::Gradient(g) => {
                use crate::shading::GradientKind;
                // The path is pre-transformed to device space like any
                // fill; the gradient's own space reaches device through
                // ctm ∘ spec.transform, written as `gradientTransform`
                // with userSpaceOnUse units.
                let Some(device) = path.clone().transform(ctm) else {
                    return;
                };
                let to_device = ctm.pre_concat(g.transform);
                let id = self.fresh_id("g");
                let mut def = String::new();
                match g.kind {
                    GradientKind::Linear { x0, y0, x1, y1 } => {
                        let _ = write!(
                            def,
                            r#"<linearGradient id="{id}" gradientUnits="userSpaceOnUse" x1="{}" y1="{}" x2="{}" y2="{}" gradientTransform="{}" spreadMethod="pad">"#,
                            num(x0),
                            num(y0),
                            num(x1),
                            num(y1),
                            matrix(to_device)
                        );
                    }
                    GradientKind::Radial { cx, cy, r, fx, fy } => {
                        let _ = write!(
                            def,
                            r#"<radialGradient id="{id}" gradientUnits="userSpaceOnUse" cx="{}" cy="{}" r="{}" fx="{}" fy="{}" gradientTransform="{}" spreadMethod="pad">"#,
                            num(cx),
                            num(cy),
                            num(r),
                            num(fx),
                            num(fy),
                            matrix(to_device)
                        );
                    }
                }
                for (offset, c) in &g.stops {
                    let _ = write!(
                        def,
                        r#"<stop offset="{}" stop-color="rgb({},{},{})"{}/>"#,
                        num(*offset),
                        c[0],
                        c[1],
                        c[2],
                        if g.alpha < 1.0 {
                            format!(r#" stop-opacity="{}""#, num(g.alpha))
                        } else {
                            String::new()
                        }
                    );
                }
                def.push_str(match g.kind {
                    GradientKind::Linear { .. } => "</linearGradient>\n",
                    GradientKind::Radial { .. } => "</radialGradient>\n",
                });
                self.defs.push_str(&def);

                // `/Extend` false: SVG pads past the ends, PDF paints nothing
                // there. A clip in gradient space, carried to device by the
                // same transform: the band between the end perpendiculars
                // for linear, the outer circle for radial.
                let extent_clip =
                    extent_clip_path(&g.kind, g.extend).and_then(|p| p.transform(to_device));
                let extent_attr = match extent_clip {
                    Some(p) => {
                        let eid = self.fresh_id("e");
                        let _ = writeln!(
                            self.defs,
                            r#"<clipPath id="{eid}"><path d="{}"/></clipPath>"#,
                            path_data(&p)
                        );
                        format!(r#" clip-path="url(#{eid})""#)
                    }
                    None => String::new(),
                };
                self.indent(depth);
                let _ = write!(
                    self.body,
                    r#"<g{clip_attr}{blend_attr}><path d="{}" fill="url(#{id})"{}{}/></g>"#,
                    path_data(&device),
                    if rule == FillRule::EvenOdd {
                        r#" fill-rule="evenodd""#
                    } else {
                        ""
                    },
                    extent_attr
                );
                self.body.push('\n');
            }
            Brush::Image {
                texels,
                quality,
                transform,
                opacity,
            } => {
                self.images += 1;
                // The fill path clips the image (the paint's pattern shader
                // pads outward; the path is what bounds it).
                let Some(device) = path.clone().transform(ctm) else {
                    return;
                };
                let img_clip = self.fresh_id("i");
                let _ = writeln!(
                    self.defs,
                    r#"<clipPath id="{img_clip}"><path d="{}" clip-rule="{}"/></clipPath>"#,
                    path_data(&device),
                    rule_name(rule)
                );
                // device = ctm ∘ image_to_user ∘ texel.
                let placement = ctm.pre_concat(*transform);
                let Ok(png) = crate::export::encode_png(texels, None) else {
                    return;
                };
                self.indent(depth);
                let _ = write!(
                    self.body,
                    // The clip goes on a WRAPPING group, never on the
                    // `<image>` itself: `clip-path` on an element that also
                    // carries `transform` is evaluated in the element's
                    // post-transform user space, i.e. in texel coordinates,
                    // where a device-space clip excludes everything. Found
                    // by rendering the first shading export in a drawing program:
                    // two harvested rasters, both invisible.
                    r#"<g{clip_attr}{blend_attr}><g clip-path="url(#{img_clip})"><image x="0" y="0" width="{}" height="{}" transform="{}"{}{} preserveAspectRatio="none" xlink:href="data:image/png;base64,{}"/></g></g>"#,
                    texels.width(),
                    texels.height(),
                    matrix(placement),
                    // `Nearest` is how the recorder placed a harvested raster
                    // 1:1 and how the interpreter draws a magnified image
                    // whose file asked for no interpolation.
                    if matches!(quality, tiny_skia::FilterQuality::Nearest) {
                        r#" style="image-rendering:pixelated""#
                    } else {
                        ""
                    },
                    opacity_attr("opacity", (opacity.clamp(0.0, 1.0) * 255.0).round() as u8),
                    base64(&png)
                );
                self.body.push('\n');
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn write_stroke(
        &mut self,
        path: &Path,
        brush: &BrushSpec,
        stroke: &tiny_skia::Stroke,
        ctm: Transform,
        clip: Option<ClipId>,
        depth: usize,
    ) {
        self.ops += 1;
        let Brush::Solid { rgba } = &brush.brush else {
            // An image-brushed stroke does not occur: the interpreter only
            // strokes with a colour. Written as its outline if it ever did.
            return;
        };
        let clip_attr = self.clip_attr(clip);
        let blend_attr = self.blend_attr(brush.blend);
        // Dash: pre-applied. tiny-skia's `StrokeDash` exposes no accessor
        // for its array, and re-deriving it from the graphics state would
        // be a second reader of a value the recorder already consumed. The
        // dashed geometry is exactly what the rasteriser strokes.
        let dashed;
        let geometry: &Path = match &stroke.dash {
            Some(d) => {
                self.dashed += 1;
                match path.dash(d, 1.0) {
                    Some(p) => {
                        dashed = p;
                        &dashed
                    }
                    // Nothing survives the dash (a pattern of pure gaps);
                    // the rasteriser draws nothing either.
                    None => return,
                }
            }
            None => path,
        };
        let hairline = stroke.width <= 0.0;
        self.indent(depth);
        let _ = write!(
            self.body,
            r#"<g{clip_attr}{blend_attr}><path d="{}" transform="{}" fill="none" stroke="{}"{} stroke-width="{}"{} stroke-linecap="{}" stroke-linejoin="{}" stroke-miterlimit="{}"{}/></g>"#,
            path_data(geometry),
            matrix(ctm),
            rgb_css(rgba),
            opacity_attr("stroke-opacity", rgba[3]),
            if hairline {
                "1".to_owned()
            } else {
                num(stroke.width)
            },
            if hairline {
                r#" vector-effect="non-scaling-stroke""#
            } else {
                ""
            },
            match stroke.line_cap {
                LineCap::Butt => "butt",
                LineCap::Round => "round",
                LineCap::Square => "square",
            },
            match stroke.line_join {
                LineJoin::Miter | LineJoin::MiterClip => "miter",
                LineJoin::Round => "round",
                LineJoin::Bevel => "bevel",
            },
            num(stroke.miter_limit.max(1.0)),
            if brush.anti_alias {
                ""
            } else {
                r#" shape-rendering="crispEdges""#
            }
        );
        self.body.push('\n');
    }

    fn write_layer(
        &mut self,
        paint: LayerPaint,
        ops: &[Op],
        mask: Option<&Arc<Mask>>,
        depth: usize,
    ) {
        self.ops += 1;
        let mode = paint
            .nonseparable
            .map(|ns| match ns {
                crate::blend_nonsep::NonSeparableBlend::Hue => "hue",
                crate::blend_nonsep::NonSeparableBlend::Saturation => "saturation",
                crate::blend_nonsep::NonSeparableBlend::Color => "color",
                crate::blend_nonsep::NonSeparableBlend::Luminosity => "luminosity",
            })
            .or_else(|| blend_css(paint.blend));
        let blend_attr = match mode {
            Some(m) => {
                self.blends += 1;
                format!(r#" style="mix-blend-mode:{m}""#)
            }
            None => String::new(),
        };
        let mask_attr = match mask {
            Some(m) if self.masks_written.contains_key(&(Arc::as_ptr(m) as usize)) => {
                format!(
                    r#" mask="url(#{})""#,
                    self.masks_written
                        .get(&(Arc::as_ptr(m) as usize))
                        .map_or("", String::as_str)
                )
            }
            Some(m) => {
                let id = self.fresh_id("m");
                self.masks_written
                    .insert(Arc::as_ptr(m) as usize, id.clone());
                match mask_png(m) {
                    Some(png) => {
                        self.images += 1;
                        let _ = writeln!(
                            self.defs,
                            r#"<mask id="{id}" maskUnits="userSpaceOnUse" x="0" y="0" width="{}" height="{}" style="color-interpolation:sRGB"><image x="0" y="0" width="{}" height="{}" xlink:href="data:image/png;base64,{}"/></mask>"#,
                            self.page_w,
                            self.page_h,
                            m.width(),
                            m.height(),
                            base64(&png)
                        );
                        format!(r#" mask="url(#{id})""#)
                    }
                    None => String::new(),
                }
            }
            None => String::new(),
        };
        let opacity = paint.opacity.clamp(0.0, 1.0);
        self.indent(depth);
        let _ = write!(
            self.body,
            "<g{}{}{}>",
            if opacity < 1.0 {
                format!(r#" opacity="{}""#, num(opacity))
            } else {
                String::new()
            },
            blend_attr,
            mask_attr
        );
        self.body.push('\n');
        self.write_ops(ops, depth + 1);
        self.indent(depth);
        self.body.push_str("</g>\n");
    }

    /// One `@font-face` per font some run is written with, in a `<style>`.
    fn write_font_faces(&mut self) {
        let Some(plan) = self.text_plan else {
            return;
        };
        let mut used = vec![false; plan.fonts.len()];
        for i in 0..plan.runs.len() {
            if let Ok(run) = plan.resolved(i)
                && let Some(u) = used.get_mut(run.font)
            {
                *u = true;
            }
        }
        let mut css = String::new();
        for (font, _) in plan.fonts.iter().zip(&used).filter(|(_, u)| **u) {
            let Ok(web) = &font.font else { continue };
            let (mime, format) = if web.cff {
                ("font/otf", "opentype")
            } else {
                ("font/ttf", "truetype")
            };
            let _ = writeln!(
                css,
                "@font-face{{font-family:'{}';src:url(data:{mime};base64,{}) format('{format}');}}",
                font.css_name,
                base64(&web.data)
            );
        }
        if !css.is_empty() {
            self.defs.push_str("<style>\n");
            self.defs.push_str(&css);
            self.defs.push_str("</style>\n");
        }
    }

    /// One run as `<text>`: the first glyph's space flipped to y-down, the
    /// font size one em in font units, each character at its own `x`.
    fn write_text(&mut self, run: &crate::svg_text::TextRunPlan, depth: usize) {
        let Some(plan) = self.text_plan else {
            return;
        };
        self.ops += 1;
        let Some(font) = plan.fonts.get(run.font) else {
            return;
        };
        let clip_attr = self.clip_attr(run.clip);
        let blend_attr = self.blend_attr(run.blend);
        let wrapped = !clip_attr.is_empty() || !blend_attr.is_empty();
        self.indent(depth);
        if wrapped {
            let _ = write!(self.body, "<g{clip_attr}{blend_attr}>");
        }
        let xs: Vec<String> = run.xs.iter().map(|x| num(*x)).collect();
        let mut text = String::with_capacity(run.chars.len());
        for c in &run.chars {
            match c {
                '&' => text.push_str("&amp;"),
                '<' => text.push_str("&lt;"),
                '>' => text.push_str("&gt;"),
                c => text.push(*c),
            }
        }
        let _ = write!(
            self.body,
            r#"<text xml:space="preserve" transform="{}" x="{}" y="0" font-family="{}, '{}'" font-size="{}" fill="{}"{} style="white-space:pre;font-kerning:none;font-variant-ligatures:none;font-feature-settings:'liga' 0,'clig' 0,'calt' 0,'kern' 0">{text}</text>"#,
            matrix_precise(run.origin.pre_scale(1.0, -1.0)),
            xs.join(" "),
            font.css_name,
            font.family,
            num(run.upem),
            rgb_css(&run.rgba),
            opacity_attr("fill-opacity", run.rgba[3]),
        );
        if wrapped {
            self.body.push_str("</g>");
        }
        self.body.push('\n');
    }

    fn blend_attr(&mut self, blend: BlendMode) -> String {
        match blend_css(blend) {
            Some(m) => {
                self.blends += 1;
                format!(r#" style="mix-blend-mode:{m}""#)
            }
            None => String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Encoding helpers
// ---------------------------------------------------------------------------

/// The region a gradient with an `/Extend` = false end may paint, as a
/// path in GRADIENT space (`Pass 248.3`); `None` when both ends extend
/// (SVG's `pad` then matches PDF exactly).
///
/// Linear: the strip between the perpendiculars through the two end points,
/// extended `FAR` along the axis on any end that DOES extend and `FAR` to
/// either side. Radial (focal form): the outer circle when the outer end
/// does not extend; the inner "circle" is the focal point, so its end has
/// no area to withhold.
fn extent_clip_path(kind: &crate::shading::GradientKind, extend: [bool; 2]) -> Option<Path> {
    use crate::shading::GradientKind;
    const FAR: f32 = 1.0e5;
    match *kind {
        GradientKind::Linear { x0, y0, x1, y1 } => {
            if extend[0] && extend[1] {
                return None;
            }
            let (dx, dy) = (x1 - x0, y1 - y0);
            let len = (dx * dx + dy * dy).sqrt();
            if len <= 0.0 || !len.is_finite() {
                return None;
            }
            let (ux, uy) = (dx / len, dy / len);
            let (px, py) = (-uy * FAR, ux * FAR);
            let back = if extend[0] { FAR } else { 0.0 };
            let fwd = if extend[1] { FAR } else { 0.0 };
            let (sx, sy) = (x0 - ux * back, y0 - uy * back);
            let (ex, ey) = (x1 + ux * fwd, y1 + uy * fwd);
            let mut pb = tiny_skia::PathBuilder::new();
            pb.move_to(sx + px, sy + py);
            pb.line_to(ex + px, ey + py);
            pb.line_to(ex - px, ey - py);
            pb.line_to(sx - px, sy - py);
            pb.close();
            pb.finish()
        }
        GradientKind::Radial { cx, cy, r, .. } => {
            if extend[1] {
                return None;
            }
            tiny_skia::PathBuilder::from_circle(cx, cy, r)
        }
    }
}

/// A number with at most three decimals and no trailing zeros — a device
/// pixel at 300 DPI is 0.24 pt, so three decimals of a pixel is far below
/// anything a consumer can render.
fn num(v: f32) -> String {
    if !v.is_finite() {
        return "0".to_owned();
    }
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}

fn rgb_css(rgba: &[u8; 4]) -> String {
    format!("rgb({},{},{})", rgba[0], rgba[1], rgba[2])
}

/// ` name="0.5"` for a non-opaque alpha, nothing for opaque.
fn opacity_attr(name: &str, alpha: u8) -> String {
    if alpha == 255 {
        String::new()
    } else {
        format!(r#" {name}="{}""#, num(f32::from(alpha) / 255.0))
    }
}

fn rule_name(rule: FillRule) -> &'static str {
    match rule {
        FillRule::Winding => "nonzero",
        FillRule::EvenOdd => "evenodd",
    }
}

/// `matrix(a b c d e f)` from tiny-skia's row layout: `x' = sx·x + kx·y +
/// tx`, `y' = ky·x + sy·y + ty`, so `a=sx b=ky c=kx d=sy e=tx f=ty`.
fn matrix(t: Transform) -> String {
    format!(
        "matrix({} {} {} {} {} {})",
        num(t.sx),
        num(t.ky),
        num(t.kx),
        num(t.sy),
        num(t.tx),
        num(t.ty)
    )
}

/// [`matrix`] at full `f32` precision (shortest round-trip form): a text
/// transform scales font units (thousands per em) down to pixels, so its
/// linear part is small and three decimals would distort glyph size.
fn matrix_precise(t: Transform) -> String {
    let n = |v: f32| {
        if v.is_finite() && v != 0.0 {
            format!("{v}")
        } else {
            "0".to_owned()
        }
    };
    format!(
        "matrix({} {} {} {} {} {})",
        n(t.sx),
        n(t.ky),
        n(t.kx),
        n(t.sy),
        n(t.tx),
        n(t.ty)
    )
}

/// The `d` attribute. Absolute commands only; SVG's path grammar is a
/// superset of tiny-skia's five verbs.
fn path_data(path: &Path) -> String {
    let mut d = String::with_capacity(path.len() * 16);
    for seg in path.segments() {
        match seg {
            PathSegment::MoveTo(p) => {
                let _ = write!(d, "M{} {}", num(p.x), num(p.y));
            }
            PathSegment::LineTo(p) => {
                let _ = write!(d, "L{} {}", num(p.x), num(p.y));
            }
            PathSegment::QuadTo(c, p) => {
                let _ = write!(d, "Q{} {} {} {}", num(c.x), num(c.y), num(p.x), num(p.y));
            }
            PathSegment::CubicTo(c1, c2, p) => {
                let _ = write!(
                    d,
                    "C{} {} {} {} {} {}",
                    num(c1.x),
                    num(c1.y),
                    num(c2.x),
                    num(c2.y),
                    num(p.x),
                    num(p.y)
                );
            }
            PathSegment::Close => d.push('Z'),
        }
    }
    d
}

/// The CSS `mix-blend-mode` keyword for a separable mode, or `None` for
/// normal. Every mode of ISO 32000-1 Tables 136/137 has a keyword.
fn blend_css(blend: BlendMode) -> Option<&'static str> {
    Some(match blend {
        BlendMode::SourceOver => return None,
        BlendMode::Multiply => "multiply",
        BlendMode::Screen => "screen",
        BlendMode::Overlay => "overlay",
        BlendMode::Darken => "darken",
        BlendMode::Lighten => "lighten",
        BlendMode::ColorDodge => "color-dodge",
        BlendMode::ColorBurn => "color-burn",
        BlendMode::HardLight => "hard-light",
        BlendMode::SoftLight => "soft-light",
        BlendMode::Difference => "difference",
        BlendMode::Exclusion => "exclusion",
        BlendMode::Hue => "hue",
        BlendMode::Saturation => "saturation",
        BlendMode::Color => "color",
        BlendMode::Luminosity => "luminosity",
        // Porter-Duff operators the interpreter never records for a paint.
        _ => return None,
    })
}

/// A coverage mask as an 8-bit greyscale PNG — the luminance an SVG
/// `<mask>` reads, 1:1 with the coverage bytes under `color-interpolation:
/// sRGB`.
fn mask_png(mask: &Mask) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, mask.width(), mask.height());
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().ok()?;
        w.write_image_data(mask.data()).ok()?;
    }
    Some(out)
}

/// Standard base64 (RFC 4648 §4), padded. Twenty lines beats a dependency
/// for one data-URI writer.
#[allow(clippy::indexing_slicing)] // `chunks(3)` never yields an empty chunk; every `T` index is masked to 0..64
fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).map_or(0, |&b| u32::from(b));
        let b2 = chunk.get(2).map_or(0, |&b| u32::from(b));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            T[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

// Keep `Arc` and `Pixmap` referenced for the image arm's types.
#[allow(dead_code)]
fn _types(_: Arc<Pixmap>) {}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc_4648_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foob"), "Zm9vYg==");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn numbers_are_short_and_never_negative_zero() {
        assert_eq!(num(1.0), "1");
        assert_eq!(num(0.5), "0.5");
        assert_eq!(num(-0.0001), "0");
        assert_eq!(num(12.3456), "12.346");
        assert_eq!(num(f32::NAN), "0");
    }

    #[test]
    fn matrix_uses_svg_column_order() {
        let t = Transform::from_row(2.0, 3.0, 4.0, 5.0, 6.0, 7.0);
        // sx=2 ky=3 kx=4 sy=5 tx=6 ty=7 → a=2 b=3 c=4 d=5 e=6 f=7
        assert_eq!(matrix(t), "matrix(2 3 4 5 6 7)");
    }

    #[test]
    fn every_pdf_blend_mode_has_a_css_keyword() {
        for m in [
            BlendMode::Multiply,
            BlendMode::Screen,
            BlendMode::Overlay,
            BlendMode::Darken,
            BlendMode::Lighten,
            BlendMode::ColorDodge,
            BlendMode::ColorBurn,
            BlendMode::HardLight,
            BlendMode::SoftLight,
            BlendMode::Difference,
            BlendMode::Exclusion,
            BlendMode::Hue,
            BlendMode::Saturation,
            BlendMode::Color,
            BlendMode::Luminosity,
        ] {
            assert!(blend_css(m).is_some(), "{m:?}");
        }
        assert_eq!(blend_css(BlendMode::SourceOver), None);
    }
}
