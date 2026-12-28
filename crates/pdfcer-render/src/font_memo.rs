//! Loaded embedded fonts kept across pages, so a font's parsed program and
//! its outline cache survive a page turn.
//!
//! The key is a 128-bit digest of everything [`crate::text::load`] can read
//! for the font: the font dictionary and every object it reaches, each
//! reference by its object id and its current value, and each stream by its
//! dictionary and raw bytes (decoding is a pure function of the two). An edit
//! that changes any of them, through an `EditSession` view or a new
//! document, changes the key, and an identical font in another document maps
//! to an identical load, so nothing stale or foreign can be served.
//!
//! Only fonts whose glyphs are the document's own program are kept: a
//! substitute also depends on the [`FontEnvironment`], and a Type 3 font's
//! glyphs are content streams the interpreter runs per page. A failed load
//! is not kept, so its diagnostics count per page as before.

use std::cell::RefCell;
use std::collections::hash_map::RandomState;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{BuildHasher, Hasher};
use std::sync::Arc;

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::view::DocumentView;

use crate::font::{FontEnvironment, GlyphSource};
use crate::text::{LoadedFont, UnsupportedFont};

/// Fonts kept per thread.
const MAX_FONTS: usize = 64;
/// Program bytes kept per thread. A kept font's outline cache adds at most
/// its own per-face bound on top.
const BUDGET: usize = 64 << 20;
/// Objects digested per font before it is loaded uncached.
const MAX_OBJECTS: usize = 1 << 14;
/// Raw stream bytes digested per font before it is loaded uncached.
const MAX_STREAM_BYTES: usize = 64 << 20;
/// Nesting depth digested before the font is loaded uncached (§10).
const MAX_DEPTH: usize = 64;

thread_local! {
    static MEMO: RefCell<Memo> = RefCell::new(Memo::default());
}

#[derive(Default)]
struct Memo {
    fonts: HashMap<u128, Arc<LoadedFont>>,
    order: VecDeque<(u128, usize)>,
    bytes: usize,
    seeds: (RandomState, RandomState),
}

/// [`crate::text::load`] of `font_dict`, shared with any earlier load of the
/// same font on this thread.
pub(crate) fn load(
    doc: &DocumentView<'_>,
    font_dict: &Dict,
    env: &FontEnvironment,
) -> Result<Arc<LoadedFont>, UnsupportedFont> {
    let key = MEMO.with(|m| digest(doc, font_dict, &m.borrow().seeds));
    if let Some(hit) = key.and_then(|k| MEMO.with(|m| m.borrow().fonts.get(&k).cloned())) {
        return Ok(hit);
    }
    let font = Arc::new(crate::text::load(doc, font_dict, env)?);
    if let Some(key) = key
        && font.source == GlyphSource::Embedded
        && !font.is_type3()
    {
        MEMO.with(|m| m.borrow_mut().insert(key, Arc::clone(&font)));
    }
    Ok(font)
}

impl Memo {
    fn insert(&mut self, key: u128, font: Arc<LoadedFont>) {
        let size = font.data.bytes().len().saturating_add(1024);
        if size > BUDGET {
            return;
        }
        while self.fonts.len() >= MAX_FONTS || self.bytes.saturating_add(size) > BUDGET {
            let Some((old, n)) = self.order.pop_front() else {
                break;
            };
            self.fonts.remove(&old);
            self.bytes -= n;
        }
        self.fonts.insert(key, font);
        self.order.push_back((key, size));
        self.bytes += size;
    }
}

/// Two independently seeded hashers fed the same bytes.
struct Digest(
    std::collections::hash_map::DefaultHasher,
    std::collections::hash_map::DefaultHasher,
);

impl Digest {
    fn bytes(&mut self, b: &[u8]) {
        self.0.write_usize(b.len());
        self.0.write(b);
        self.1.write_usize(b.len());
        self.1.write(b);
    }
    fn tag(&mut self, t: u8, v: u64) {
        self.bytes(&[t]);
        self.0.write_u64(v);
        self.1.write_u64(v);
    }
}

struct Walk<'d, 'a> {
    doc: &'d DocumentView<'a>,
    seen: HashSet<ObjId>,
    objects: usize,
    stream_bytes: usize,
}

fn digest(
    doc: &DocumentView<'_>,
    font_dict: &Dict,
    seeds: &(RandomState, RandomState),
) -> Option<u128> {
    let mut d = Digest(seeds.0.build_hasher(), seeds.1.build_hasher());
    let mut walk = Walk {
        doc,
        seen: HashSet::new(),
        objects: 0,
        stream_bytes: 0,
    };
    walk.dict(&mut d, font_dict, 0)?;
    Some((u128::from(d.0.finish()) << 64) | u128::from(d.1.finish()))
}

impl Walk<'_, '_> {
    fn dict(&mut self, d: &mut Digest, dict: &Dict, depth: usize) -> Option<()> {
        d.tag(b'd', dict.0.len() as u64);
        for (name, value) in dict.iter() {
            d.bytes(name.as_bytes());
            self.object(d, value, depth + 1)?;
        }
        Some(())
    }

    fn object(&mut self, d: &mut Digest, obj: &Object, depth: usize) -> Option<()> {
        self.objects += 1;
        if depth > MAX_DEPTH || self.objects > MAX_OBJECTS {
            return None;
        }
        match obj {
            Object::Null => d.tag(b'0', 0),
            Object::Boolean(b) => d.tag(b'b', u64::from(*b)),
            Object::Integer(i) => d.tag(b'i', i.cast_unsigned()),
            Object::Real(r) => d.tag(b'r', r.to_bits()),
            Object::String(s) => {
                d.tag(b's', 0);
                d.bytes(s);
            }
            Object::Name(n) => {
                d.tag(b'n', 0);
                d.bytes(n.as_bytes());
            }
            Object::Array(items) => {
                d.tag(b'a', items.len() as u64);
                for item in items {
                    self.object(d, item, depth + 1)?;
                }
            }
            Object::Dict(dict) => self.dict(d, dict, depth)?,
            Object::Stream(stream) => {
                self.dict(d, &stream.dict, depth)?;
                let raw = self.doc.stream_raw(stream);
                self.stream_bytes = self.stream_bytes.saturating_add(raw.map_or(0, <[u8]>::len));
                if self.stream_bytes > MAX_STREAM_BYTES {
                    return None;
                }
                match raw {
                    Some(raw) => {
                        d.tag(b'S', 1);
                        d.bytes(raw);
                    }
                    None => d.tag(b'S', 0),
                }
            }
            Object::Reference(id) => {
                d.tag(b'R', (u64::from(id.num) << 16) | u64::from(id.generation));
                if self.seen.insert(*id) {
                    match self.doc.value(*id) {
                        Some(target) => self.object(d, target, depth + 1)?,
                        None => d.tag(b'm', 0),
                    }
                }
            }
        }
        Some(())
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)] // test assertions
mod tests {
    use super::*;
    use pdfcer_model::document::Document;
    use pdfcer_model::object::Name;

    /// Object 1 is a font dictionary reaching stream 2, which points back at
    /// object 1; `data` is the stream's payload.
    fn doc(data: &str) -> Document {
        let objects = [
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /X 2 0 R >>".to_owned(),
            format!(
                "<< /Back 1 0 R /Length {} >>\nstream\n{data}\nendstream",
                data.len()
            ),
        ];
        let mut buf = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (i, body) in objects.iter().enumerate() {
            offsets.push(buf.len());
            buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
        }
        let xref = buf.len();
        buf.extend_from_slice(b"xref\n0 3\n0000000000 65535 f\r\n");
        for off in offsets {
            buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
        }
        buf.extend_from_slice(
            format!("trailer\n<< /Size 3 >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
        );
        Document::from_bytes(buf).expect("parse")
    }

    fn font_dict() -> Dict {
        Dict(vec![(
            Name(b"F".to_vec()),
            Object::Reference(ObjId {
                num: 1,
                generation: 0,
            }),
        )])
    }

    #[test]
    fn the_digest_follows_references_through_a_cycle_into_stream_bytes() {
        let seeds = (RandomState::new(), RandomState::new());
        let (a, b) = (doc("abc"), doc("abd"));
        let key = |d: &Document| digest(&d.view(), &font_dict(), &seeds).expect("bounded");
        assert_eq!(key(&a), key(&doc("abc")));
        assert_ne!(
            key(&a),
            key(&b),
            "a changed stream byte must change the key"
        );
    }

    #[test]
    fn the_memo_is_bounded_in_fonts() {
        let d = doc("x");
        let view = d.view();
        let Some(Object::Dict(dict)) = view.value(ObjId {
            num: 1,
            generation: 0,
        }) else {
            panic!("object 1 is the font");
        };
        let font =
            Arc::new(crate::text::load(&view, dict, &FontEnvironment::bundled()).expect("loads"));
        let mut memo = Memo::default();
        for key in 0..(MAX_FONTS as u128 * 3) {
            memo.insert(key, Arc::clone(&font));
            assert!(memo.fonts.len() <= MAX_FONTS && memo.bytes <= BUDGET);
        }
        assert_eq!(memo.fonts.len(), MAX_FONTS);
        assert!(
            memo.fonts.contains_key(&(MAX_FONTS as u128 * 3 - 1)),
            "the newest is kept"
        );
    }
}
