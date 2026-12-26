//! What a page keeps whole that may show content outside a rectangle.
//!
//! The surgery cuts page, form-XObject and soft-mask-group content. What it
//! does not cut can still show text or images anywhere: a soft-mask group
//! it cannot read (ISO 32000-1 §11.6.5.2), a tiling-pattern cell (§8.7.3)
//! and a Type 3 glyph procedure (§9.6.5). [`census`] counts them, so a
//! region export can report a residual instead of claiming the area outside
//! is empty.

use crate::content::{ContentStream, ContentTokenKind};
use crate::document::Document;
use crate::geom::RegionBox;
use crate::object::{Dict, Object};
use crate::page_tree::{Page, Rect};
use crate::{Surgeon, form::MAX_FORM_DEPTH};
use std::collections::BTreeSet;

/// Kept-whole content on one page that may show text or images outside a
/// rectangle. Each count is a residual: pdfcer did not cut it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct OutsideCensus {
    /// `gs` operations whose soft-mask group (`/ExtGState /SMask /G`) still
    /// shows text, images or paths outside the rectangle, or that the walk
    /// could not reach.
    pub soft_masks: u64,
    /// Tiling patterns (`/PatternType 1`) reachable from the page whose cell
    /// shows text or images. A cell repeats across the area it paints, so
    /// any such cell is counted, wherever it is painted.
    pub pattern_cells: u64,
    /// Type 3 fonts reachable from the page with a glyph procedure
    /// (`/CharProcs` entry) that shows text or images. An inline image mask
    /// (`/ImageMask true`) is a glyph shape and does not count.
    pub type3_procs: u64,
}

impl OutsideCensus {
    /// Whether anything was counted.
    #[must_use]
    pub fn any(&self) -> bool {
        self.soft_masks + self.pattern_cells + self.type3_procs > 0
    }
}

/// Count what `page` of `doc` keeps whole that may show text or images
/// outside `keep` (default user space).
///
/// Soft masks are found by walking the page and its form XObjects with the
/// four unbounded half-planes outside `keep` as regions. Patterns and Type 3
/// fonts are found by walking the resources reachable from the page (forms,
/// patterns, fonts and soft-mask groups, nested), each object once and at
/// most [`crate::content::MAX_FORM_DEPTH`] levels deep.
/// A content stream that cannot be decoded counts as showing nothing.
#[must_use]
pub fn census(doc: &Document, p: &Page, keep: Rect) -> OutsideCensus {
    let mut out = OutsideCensus::default();
    let view = doc.view();
    if let Ok(stream) = ContentStream::from_page(&view, p) {
        let regions = outside(keep);
        let mut surgeon = Surgeon::new(doc, &p.resources, &regions);
        surgeon.forms.descend = true;
        for op in stream.operations() {
            surgeon.operation(&op, &stream.buf);
        }
        out.soft_masks = surgeon.gaps.soft_masks + surgeon.gaps.soft_masks_redacted;
    }
    let mut walk = Walk {
        doc,
        seen: BTreeSet::new(),
        active: Vec::new(),
        out,
    };
    walk.resources(&p.resources, 0);
    walk.out
}

/// The page-space area every soft-mask group on `p` can paint (§11.6.5.2:
/// the group's `/BBox` under its `/Matrix` and the CTM at the `gs`, within
/// the clip), unioned; `None` when the page sets none with a finite area.
///
/// Region export grows its redaction bands to cover it: the page scan that
/// sizes them does not see inside soft-mask groups.
#[must_use]
pub fn soft_mask_reach(doc: &Document, p: &Page) -> Option<Rect> {
    let stream = ContentStream::from_page(&doc.view(), p).ok()?;
    let (ni, pi) = (f64::NEG_INFINITY, f64::INFINITY);
    let everywhere = [RegionBox {
        min_x: ni,
        min_y: ni,
        max_x: pi,
        max_y: pi,
    }];
    let mut surgeon = Surgeon::new(doc, &p.resources, &everywhere);
    surgeon.forms.descend = true;
    for op in stream.operations() {
        surgeon.operation(&op, &stream.buf);
    }
    surgeon
        .gaps
        .mask_reach
        .map(|(llx, lly, urx, ury)| Rect::from_corners(llx, lly, urx, ury))
}

/// The four half-planes outside `keep`, as regions. Left and right span the
/// full height; bottom and top only `keep`'s width, so none overlap.
fn outside(keep: Rect) -> [RegionBox; 4] {
    let (ni, pi) = (f64::NEG_INFINITY, f64::INFINITY);
    let b = |min_x, min_y, max_x, max_y| RegionBox {
        min_x,
        min_y,
        max_x,
        max_y,
    };
    [
        b(ni, ni, keep.llx, pi),
        b(keep.urx, ni, pi, pi),
        b(keep.llx, ni, keep.urx, keep.lly),
        b(keep.llx, keep.ury, keep.urx, pi),
    ]
}

struct Walk<'a> {
    doc: &'a Document,
    seen: BTreeSet<u32>,
    active: Vec<u32>,
    out: OutsideCensus,
}

impl<'a> Walk<'a> {
    fn dict(&self, o: Option<&'a Object>) -> Option<&'a Dict> {
        match self.doc.resolve(o?) {
            Object::Dict(d) => Some(d),
            Object::Stream(s) => Some(&s.dict),
            _ => None,
        }
    }

    /// Whether to visit `o`: not too deep, and an indirect object not seen
    /// before.
    fn enter(&mut self, o: &Object, depth: usize) -> bool {
        depth < MAX_FORM_DEPTH && o.as_reference().is_none_or(|id| self.seen.insert(id.num))
    }

    fn resources(&mut self, res: &'a Dict, depth: usize) {
        for (key, nested) in [(&b"XObject"[..], 0u8), (b"Pattern", 1), (b"Font", 2)] {
            let Some(entries) = self.dict(res.get(key)) else {
                continue;
            };
            for (_, o) in entries.iter() {
                if self.enter(o, depth) {
                    self.object(o, nested, depth, res);
                }
            }
        }
        if let Some(states) = self.dict(res.get(b"ExtGState")) {
            for (_, s) in states.iter() {
                let g = self
                    .dict(Some(s))
                    .and_then(|s| self.dict(s.get(b"SMask")))
                    .and_then(|m| m.get(b"G"));
                if let Some(g) = g
                    && self.enter(g, depth)
                {
                    self.object(g, 0, depth, res);
                }
            }
        }
    }

    /// A form or group (`kind` 0), pattern (1) or font (2) entry of
    /// `parent`. A Type 3 font without `/Resources` reads its user's
    /// (§9.6.5), taken here as `parent`.
    fn object(&mut self, o: &'a Object, kind: u8, depth: usize, parent: &'a Dict) {
        let Some(dict) = self.dict(Some(o)) else {
            return;
        };
        let own = self.dict(dict.get(b"Resources"));
        match kind {
            1 if dict.get(b"PatternType").and_then(Object::as_int) == Some(1) => {
                if self.shows(o, own, depth) {
                    self.out.pattern_cells += 1;
                }
            }
            2 if dict
                .get(b"Subtype")
                .and_then(Object::as_name)
                .map(|n| n.as_bytes())
                == Some(b"Type3") =>
            {
                let res = own.or(Some(parent));
                let procs = self.dict(dict.get(b"CharProcs"));
                if procs
                    .into_iter()
                    .flat_map(Dict::iter)
                    .any(|(_, proc_)| self.shows(proc_, res, depth))
                {
                    self.out.type3_procs += 1;
                }
            }
            _ => {}
        }
        if let Some(own) = own {
            self.resources(own, depth + 1);
        }
    }

    /// Whether the content stream `o` (read against `res`) shows text or a
    /// non-mask image, directly or through a form it draws. `active` holds
    /// the streams being read, so a form drawing itself is read once.
    fn shows(&mut self, o: &Object, res: Option<&'a Dict>, depth: usize) -> bool {
        let Some(id) = o.as_reference() else {
            return false;
        };
        if depth >= MAX_FORM_DEPTH || self.active.contains(&id.num) {
            return false;
        }
        let Ok(stream) = ContentStream::from_form(&self.doc.view(), id) else {
            return false;
        };
        self.active.push(id.num);
        let found = stream.operations().any(|op| match &op.operator.kind {
            ContentTokenKind::InlineImage { params, .. } => {
                !matches!(params.get(b"ImageMask"), Some(Object::Boolean(true)))
            }
            _ => match op.operator_name(&stream.buf) {
                Some(b"Tj" | b"TJ" | b"'" | b"\"") => true,
                Some(b"Do") => self.draws(op.operands, res, depth),
                _ => false,
            },
        });
        self.active.pop();
        found
    }

    /// Whether a `Do` operand names an image, or a form that shows.
    fn draws(
        &mut self,
        operands: &[crate::content::ContentToken],
        res: Option<&'a Dict>,
        depth: usize,
    ) -> bool {
        let Some(name) = operands.first().and_then(|t| match &t.kind {
            ContentTokenKind::Operand(o) => o.as_name(),
            _ => None,
        }) else {
            return false;
        };
        let xobjects = res.and_then(|r| self.dict(r.get(b"XObject")));
        let Some(entry) = xobjects.and_then(|x| x.get(name.as_bytes())) else {
            return false;
        };
        let Some(dict) = self.dict(Some(entry)) else {
            return false;
        };
        match dict
            .get(b"Subtype")
            .and_then(Object::as_name)
            .map(|n| n.as_bytes())
        {
            Some(b"Image") => true,
            Some(b"Form") => {
                let own = self.dict(dict.get(b"Resources")).or(res);
                self.shows(entry, own, depth + 1)
            }
            _ => false,
        }
    }
}
