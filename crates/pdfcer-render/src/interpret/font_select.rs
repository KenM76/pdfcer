//! The text-state font, set by `Tf` and by the ExtGState `/Font` entry,
//! through one memo and one set of diagnostics.

use std::collections::HashMap;
use std::sync::Arc;

use pdfcer_model::content::{ContentTokenKind, Operation};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::source::{ObjectSource, ResourceCategory};
use pdfcer_model::view::DocumentView;

use super::{Diagnostics, Interpreter};
use crate::canvas::Canvas;
use crate::font::{FontEnvironment, GlyphSource};
use crate::gstate::{GraphicsState, LineCap, LineJoin};
use crate::text::{FontKind, LoadedFont};

/// The font memo, keyed by resource name for `Tf` and by object for `gs`.
pub(super) type FontCache = HashMap<Vec<u8>, Option<Arc<LoadedFont>>>;

impl Interpreter<'_> {
    /// `Tf` — "`font` shall be the name of a font resource in the
    /// `Font` subdictionary of the current resource dictionary; `size`
    /// shall be a number representing a scale factor" (Table 105).
    ///
    /// A name that resolves to no font resource leaves `Tf` unset:
    /// §9.3 gives the font no initial value, so the honest behavior is
    /// to skip the text and diagnose, never to quietly pick a face.
    pub(super) fn select_font(&mut self, op: &Operation<'_>, canvas: &mut Canvas<'_>) {
        let mut name: Option<Vec<u8>> = None;
        let mut size: Option<f32> = None;
        for tok in op.operands {
            if let ContentTokenKind::Operand(o) = &tok.kind {
                match o {
                    Object::Name(n) => name = Some(n.as_bytes().to_vec()),
                    other => {
                        if let Some(v) = other.as_number() {
                            size = Some(v as f32);
                        }
                    }
                }
            }
        }
        let (Some(name), Some(size)) = (name, size) else {
            self.diag.tolerated += 1;
            return;
        };
        self.gs.current.text.font_size = size;
        let dict = self
            .doc
            .named_resource(self.resources, ResourceCategory::Font, &name[..])
            .and_then(Object::as_dict);
        if dict.is_none() && !self.font_cache.contains_key(&name) {
            // §7.8.3: the resource is simply not there. Not a font
            // problem — a structural one. Counted once per name.
            self.diag.tolerated += 1;
            self.diag.note(b"Tf(missing resource)");
        }
        let font = load_memoized(
            &mut self.font_cache,
            self.doc,
            self.fonts,
            &mut self.diag,
            name,
            dict,
        );
        register_text_unicode(self.doc, font.as_ref(), dict, canvas);
        self.gs.current.text.font = font;
    }

    /// ExtGState `/Font`: "an array of the form `[font size]`, where `font`
    /// shall be an indirect reference to a font dictionary and `size` shall
    /// be a number expressed in text space units. These two objects
    /// correspond to the operands of the `Tf` operator" (ISO 32000-2
    /// §8.4.5, Table 57).
    ///
    /// The array itself may be indirect (§7.3.10); a direct font
    /// dictionary, a missing size or any other shape is tolerated, noted
    /// and changes nothing.
    pub(super) fn apply_gs_font(&mut self, ext: &Dict, canvas: &mut Canvas<'_>) {
        let doc = self.doc;
        let Some(entry) = ext.get(b"Font") else {
            return;
        };
        let parts = doc
            .resolve(entry)
            .as_array()
            .and_then(|a| <&[Object; 2]>::try_from(a).ok());
        let (Some([Object::Reference(id), _]), Some(size)) =
            (parts, parts.and_then(|[_, s]| doc.resolve(s).as_number()))
        else {
            self.diag.tolerated += 1;
            self.diag.note(b"gs(malformed /Font)");
            return;
        };
        let target = Object::Reference(*id);
        let dict = doc.resolve(&target).as_dict();
        if dict.is_none() {
            self.diag.tolerated += 1;
            self.diag.note(b"gs(/Font not a font dictionary)");
        }
        // §7.3.5 forbids NUL in a name, so this key cannot collide with a
        // resource name `Tf` memoized.
        let key = format!("\0gs {} {}", id.num, id.generation).into_bytes();
        let font = load_memoized(
            &mut self.font_cache,
            doc,
            self.fonts,
            &mut self.diag,
            key,
            dict,
        );
        register_text_unicode(doc, font.as_ref(), dict, canvas);
        self.gs.current.text.font_size = size as f32;
        self.gs.current.text.font = font;
    }
}

/// ExtGState `/LC` and `/LJ` (Table 57), as `J` and `j` set them.
pub(super) fn apply_cap_and_join(gs: &mut GraphicsState, ext: &Dict) {
    if let Some(v) = ext.get(b"LC").and_then(Object::as_int) {
        gs.line_cap = match v {
            1 => LineCap::Round,
            2 => LineCap::Square,
            _ => LineCap::Butt,
        };
    }
    if let Some(v) = ext.get(b"LJ").and_then(Object::as_int) {
        gs.line_join = match v {
            1 => LineJoin::Round,
            2 => LineJoin::Bevel,
            _ => LineJoin::Miter,
        };
    }
}

/// An export keeping text (G033) needs what each code MEANS, which is
/// extraction's §9.10.2 ladder rather than anything rendering resolves.
/// Registered once per loaded font.
fn register_text_unicode(
    doc: &DocumentView<'_>,
    font: Option<&Arc<LoadedFont>>,
    dict: Option<&Dict>,
    canvas: &mut Canvas<'_>,
) {
    if canvas.keeps_text()
        && let Some(font) = font
        && canvas.text_font_unicode(font).is_none()
    {
        let unicode =
            dict.map(|d| Arc::new(pdfcer_text::text_extract::ExtractFont::resolve(doc, d)));
        canvas.register_text_font(font, unicode);
    }
}

/// Load `dict` once per `key`. Every failure is counted exactly once per
/// key, and every substitute is disclosed.
fn load_memoized(
    cache: &mut FontCache,
    doc: &DocumentView<'_>,
    fonts: &FontEnvironment,
    diag: &mut Diagnostics,
    key: Vec<u8>,
    dict: Option<&Dict>,
) -> Option<Arc<LoadedFont>> {
    if let Some(hit) = cache.get(&key) {
        return hit.clone();
    }
    let loaded = match dict.map(|d| crate::font_memo::load(doc, d, fonts)) {
        None => None,
        Some(Ok(font)) => {
            disclose_substitute(diag, &font);
            Some(font)
        }
        Some(Err(reason)) => {
            // The whole font is out of scope: its text is skipped, never
            // approximated. The lump counter AND its by-reason bucket both
            // advance (R20) so a batch report can say *why*, not just *that*.
            diag.fonts_unsupported += 1;
            *diag
                .fonts_unsupported_by_reason
                .entry(reason.reason_key())
                .or_insert(0) += 1;
            None
        }
    };
    cache.insert(key, loaded.clone());
    loaded
}

/// R63: name the substitute in the bucket matching its trust level —
/// bundled and supplied are disclosed separately, never conflated.
/// Embedded fonts name nothing (the document's own program is exact).
/// A substituted composite font is also noted: it is drawn by Unicode.
fn disclose_substitute(diag: &mut Diagnostics, font: &LoadedFont) {
    let list = match font.source {
        GlyphSource::Bundled => &mut diag.substituted_fonts,
        GlyphSource::Supplied => &mut diag.supplied_fonts,
        GlyphSource::Embedded => {
            if font.glyphs_reordered {
                diag.note(b"Tf(embedded TrueType glyphs out of loca order or loca format invalid: rewritten)");
            }
            if matches!(&font.kind, FontKind::Composite(c) if c.cid_map_out_of_place) {
                diag.note(b"Tf(CIDToGIDMap followed on a CIDFontType0 font)");
            }
            return;
        }
    };
    let FontKind::Composite(composite) = &font.kind else {
        push_name(list, font.base_font.clone());
        if matches!(&font.kind, FontKind::Simple(simple) if simple.advances_inferred) {
            diag.note(b"Tf(font without /Widths: advances are the substitute face's)");
        }
        let scale = font.glyph_x_scale();
        if (scale - 1.0).abs() > f32::EPSILON {
            let percent = (scale * 100.0).round();
            diag.note(format!("Tf(substitute face set {percent}% wide to fit /Widths)").as_bytes());
        }
        return;
    };
    // Decision 012 FF2 / decision 240: drawn through Unicode, so the
    // characters are the document's but the glyphs and any unmapped CID
    // are not. A CJK face is named beside the font it stands in for.
    match &composite.substitute {
        Some(face) => {
            push_name(list, format!("{} -> {face}", font.base_font));
            diag.note(format!("Tf(CJK font drawn with substitute {face})").as_bytes());
        }
        None => {
            push_name(list, font.base_font.clone());
            diag.note(b"Tf(composite font drawn via ToUnicode)");
        }
    }
}

/// Add `name` to a disclosure list, at most 32 distinct entries.
fn push_name(list: &mut Vec<String>, name: String) {
    if list.len() < 32 && !list.contains(&name) {
        list.push(name);
    }
}
