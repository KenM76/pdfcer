//! A read-side page-tree walk that skips a damaged kid instead of failing
//! the whole document (`Pass 970.0`).
//!
//! The strict walk ([`super::pages_in`]) refuses a tree with one bad
//! `Kids` element; every other reader shows the rest of the pages. This
//! walk runs the same code, records each kid it skipped as a
//! [`PageTreeRepair`], and returns the rest. The depth and page-count
//! guards still end the walk with an error. Nothing here is written back:
//! editing verbs keep using the strict walks, so a save never acts on a
//! page list that leaves pages out.

use std::fmt;

use std::sync::Arc;

use super::{
    Inherited, Page, PageTreeError, Rect, ResourceShare, Walk, is_pages_node, parse_rect,
    resolve_page, walk,
};
use crate::graph::ObjectGraph;
use crate::object::{Dict, ObjId};

/// One thing [`pages_tolerant`] did that the strict walk would have
/// refused. An inference about a damaged file, to be disclosed.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum PageTreeRepair {
    /// A `Kids` element was left out; the pages around it are kept.
    KidSkipped {
        /// The kid's reference, or `None` for a direct (non-reference)
        /// element.
        kid: Option<ObjId>,
        /// Why the strict walk would have failed on it.
        error: PageTreeError,
    },
    /// The catalog's `/Pages` is a page, not a page tree node (Table 29);
    /// it was read as a one-page tree.
    RootIsPage {
        /// The root's object, when the catalog referenced it.
        root: Option<ObjId>,
    },
    /// A page's `/Resources` was not a dictionary (Table 30). The page is
    /// kept and drawn with the resources it inherits, or with none.
    ResourcesReplaced {
        /// The page.
        page: ObjId,
        /// Whether an ancestor's dictionary is used; `false` means none.
        inherited: bool,
    },
    /// A page's `/MediaBox` was missing, not a rectangle, or had no area
    /// (Table 30 requires it). The page is kept with another box as its
    /// media box.
    MediaBoxReplaced {
        /// The page.
        page: ObjId,
        /// What is used instead: the page's `CropBox`, `TrimBox`,
        /// `BleedBox` or `ArtBox`, or `None` for [`DEFAULT_MEDIA_BOX`].
        source: Option<&'static str>,
    },
}

/// The media box given to a page that has no usable box of its own: US
/// Letter, 612 x 792 points. ISO 32000 names no default; this is the size
/// other readers fall back to.
pub const DEFAULT_MEDIA_BOX: Rect = Rect {
    llx: 0.0,
    lly: 0.0,
    urx: 612.0,
    ury: 792.0,
};

impl PageTreeRepair {
    /// Whether the repair left pages out of [`TolerantPages::pages`], so
    /// page numbers no longer match the file's own count.
    #[must_use]
    pub const fn drops_pages(&self) -> bool {
        matches!(self, Self::KidSkipped { .. })
    }
}

/// The resources for a page whose own or inherited `/Resources` is not a
/// dictionary: the nearest ancestor's dictionary when the page's own entry
/// is the bad one, else the empty dictionary. Recorded in `repairs`.
pub(super) fn fallback_resources<G: ObjectGraph + ?Sized>(
    doc: &G,
    id: ObjId,
    page: &Dict,
    inherited: &Inherited<'_>,
    share: &mut ResourceShare,
    repairs: Option<&mut Vec<PageTreeRepair>>,
) -> Arc<Dict> {
    let from_ancestor = page
        .get(b"Resources")
        .and_then(|_| share.dict_of(doc, inherited.resources));
    if let Some(repairs) = repairs {
        repairs.push(PageTreeRepair::ResourcesReplaced {
            page: id,
            inherited: from_ancestor.is_some(),
        });
    }
    from_ancestor.unwrap_or_default()
}

/// `media_box` when it has area; otherwise the first of the page's
/// `CropBox` (own or inherited), `TrimBox`, `BleedBox` and `ArtBox` that
/// does, else [`DEFAULT_MEDIA_BOX`]. A replacement is recorded in `repairs`.
pub(super) fn usable_media_box<G: ObjectGraph + ?Sized>(
    doc: &G,
    id: ObjId,
    page: &Dict,
    inherited: &Inherited<'_>,
    media_box: Option<Rect>,
    repairs: &mut Vec<PageTreeRepair>,
) -> Rect {
    let has_area = |r: &Rect| r.width().abs() > 0.0 && r.height().abs() > 0.0;
    if let Some(r) = media_box.filter(has_area) {
        return r;
    }
    let candidates = [
        ("CropBox", page.get(b"CropBox").or(inherited.crop_box)),
        ("TrimBox", page.get(b"TrimBox")),
        ("BleedBox", page.get(b"BleedBox")),
        ("ArtBox", page.get(b"ArtBox")),
    ];
    let found = candidates.into_iter().find_map(|(name, entry)| {
        let rect = parse_rect(doc, entry?, name).ok().filter(has_area)?;
        Some((name, rect))
    });
    repairs.push(PageTreeRepair::MediaBoxReplaced {
        page: id,
        source: found.map(|(name, _)| name),
    });
    found.map_or(DEFAULT_MEDIA_BOX, |(_, rect)| rect)
}

impl fmt::Display for PageTreeRepair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KidSkipped {
                kid: Some(id),
                error,
            } => {
                write!(f, "page tree kid {id} skipped: {error}")
            }
            Self::KidSkipped { kid: None, error } => {
                write!(f, "direct page tree kid skipped: {error}")
            }
            Self::RootIsPage { .. } => {
                f.write_str("catalog /Pages is a page, not a page tree node; read as one page")
            }
            Self::ResourcesReplaced {
                page,
                inherited: true,
            } => write!(
                f,
                "page {page}: /Resources is not a dictionary; the inherited resources are used"
            ),
            Self::ResourcesReplaced { page, .. } => write!(
                f,
                "page {page}: /Resources is not a dictionary; the page is drawn with no resources"
            ),
            Self::MediaBoxReplaced {
                page,
                source: Some(name),
            } => write!(
                f,
                "page {page}: /MediaBox is missing or has no area; its /{name} is used instead"
            ),
            Self::MediaBoxReplaced { page, .. } => write!(
                f,
                "page {page}: /MediaBox is missing or has no area; a default 612 x 792 pt page is used"
            ),
        }
    }
}

/// What [`pages_tolerant`] returns.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct TolerantPages {
    /// The pages that resolved, in document order.
    pub pages: Vec<Page>,
    /// What was skipped or read leniently, in walk order. Empty when the
    /// strict walk would have returned the same pages.
    pub repairs: Vec<PageTreeRepair>,
}

/// Walk the page tree like [`super::pages_in`], but skip a kid that is not
/// a dictionary, is not a reference, revisits a node (a cycle), or is a
/// leaf whose attributes do not resolve, and read a root that is a page as
/// a one-page tree.
///
/// Read-side only: for rendering and inspection. Every skip is listed in
/// [`TolerantPages::repairs`]; a caller that shows pages must say so.
///
/// # Errors
///
/// [`PageTreeError::NoPageTreeRoot`] when the catalog has no usable
/// `/Pages`; [`PageTreeError::TooManyNodes`] and [`PageTreeError::TooManyPages`]
/// (the guards are not relaxed); a root page whose own attributes do not
/// resolve; and the first skipped kid's error when every kid was skipped,
/// so a tree with nothing drawable fails as the strict walk does.
pub fn pages_tolerant<G: ObjectGraph + ?Sized>(graph: &G) -> Result<TolerantPages, PageTreeError> {
    let catalog = graph.catalog_dict().ok_or(PageTreeError::NoPageTreeRoot)?;
    let root_ref = catalog.get(b"Pages").ok_or(PageTreeError::NoPageTreeRoot)?;
    let root = graph
        .resolve(root_ref)
        .as_dict()
        .ok_or(PageTreeError::NoPageTreeRoot)?;
    let root_id = root_ref.as_reference();
    let mut repairs = Vec::new();
    if !is_pages_node(graph, root) {
        let id = root_id.unwrap_or(ObjId::new(0, 0));
        let page = resolve_page(
            graph,
            id,
            root,
            &Inherited::default(),
            &mut ResourceShare::default(),
            Some(&mut repairs),
        )?;
        repairs.push(PageTreeRepair::RootIsPage { root: root_id });
        return Ok(TolerantPages {
            pages: vec![page],
            repairs,
        });
    }
    let mut acc = Walk {
        visited: root_id.into_iter().collect(),
        out: Vec::new(),
        repairs: Some(&mut repairs),
        resources: ResourceShare::default(),
    };
    walk(graph, root, &mut acc)?;
    let pages = acc.out;
    if pages.is_empty() {
        // Nothing left to show: the strict walk's error is the truth.
        let first = repairs.into_iter().find_map(|r| match r {
            PageTreeRepair::KidSkipped { error, .. } => Some(error),
            _ => None,
        });
        return first.map_or(Ok(TolerantPages::default()), Err);
    }
    Ok(TolerantPages { pages, repairs })
}

/// Whether one kid's error is local to that kid. The guards are not, and
/// the match is exhaustive so a new error decides which it is.
pub(super) fn is_skippable(error: &PageTreeError) -> bool {
    match error {
        PageTreeError::TooDeep
        | PageTreeError::TooManyPages
        | PageTreeError::TooManyNodes
        | PageTreeError::ContentsTooLarge => false,
        PageTreeError::NoPageTreeRoot
        | PageTreeError::BadKid(_)
        | PageTreeError::Cycle(_)
        | PageTreeError::MissingRequired(_)
        | PageTreeError::BadResources
        | PageTreeError::BadRectangle(_)
        | PageTreeError::BadRotate(_)
        | PageTreeError::BadContents => true,
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::super::pages_in;
    use super::*;
    use crate::document::Document;

    /// A classic-xref file whose objects are numbered 1.. in order.
    fn build(bodies: &[&str]) -> Vec<u8> {
        let mut buf = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (i, body) in bodies.iter().enumerate() {
            offsets.push(buf.len());
            buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
        }
        let xref_at = buf.len();
        buf.extend_from_slice(format!("xref\n0 {}\n", bodies.len() + 1).as_bytes());
        buf.extend_from_slice(b"0000000000 65535 f\r\n");
        for off in offsets {
            buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
        }
        let trailer = format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n",
            bodies.len() + 1
        );
        buf.extend_from_slice(trailer.as_bytes());
        buf
    }

    const PAGE: &str = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>";

    fn ids(t: &TolerantPages) -> Vec<u32> {
        t.pages.iter().map(|p| p.id.num).collect()
    }

    #[test]
    fn a_kid_that_is_not_a_dictionary_is_skipped_and_named() {
        let doc = Document::from_bytes(build(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>",
            PAGE,
            "42",
            PAGE,
        ]))
        .unwrap();
        assert_eq!(
            pages_in(&doc).err(),
            Some(PageTreeError::BadKid(ObjId::new(4, 0)))
        );
        let t = pages_tolerant(&doc).unwrap();
        assert_eq!(ids(&t), [3, 5]);
        assert_eq!(
            t.repairs,
            [PageTreeRepair::KidSkipped {
                kid: Some(ObjId::new(4, 0)),
                error: PageTreeError::BadKid(ObjId::new(4, 0)),
            }]
        );
    }

    #[test]
    fn a_cycle_and_a_direct_kid_are_skipped() {
        let doc = Document::from_bytes(build(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R << /Type /Page >>] /Count 2 >>",
            PAGE,
            "<< /Type /Pages /Parent 2 0 R /Kids [2 0 R 5 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 4 0 R /MediaBox [0 0 50 50] >>",
        ]))
        .unwrap();
        assert!(matches!(pages_in(&doc), Err(PageTreeError::Cycle(_))));
        let t = pages_tolerant(&doc).unwrap();
        assert_eq!(ids(&t), [3, 5]);
        assert_eq!(t.repairs.len(), 2);
        assert!(t.repairs[0].to_string().contains("cycle"));
        assert!(matches!(
            t.repairs[1],
            PageTreeRepair::KidSkipped { kid: None, .. }
        ));
    }

    #[test]
    fn a_leaf_whose_attributes_do_not_resolve_is_skipped() {
        let doc = Document::from_bytes(build(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] /Rotate 45 >>",
            PAGE,
        ]))
        .unwrap();
        let t = pages_tolerant(&doc).unwrap();
        assert_eq!(ids(&t), [4]);
        assert!(matches!(
            &t.repairs[0],
            PageTreeRepair::KidSkipped {
                error: PageTreeError::BadRotate(45),
                ..
            }
        ));
    }

    #[test]
    fn a_tree_whose_every_kid_is_skipped_fails_like_the_strict_walk() {
        let doc = Document::from_bytes(build(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] /Rotate 45 >>",
        ]))
        .unwrap();
        assert_eq!(
            pages_tolerant(&doc).unwrap_err(),
            PageTreeError::BadRotate(45)
        );
    }

    #[test]
    fn resources_that_are_not_a_dictionary_fall_back_and_keep_the_page() {
        let doc = Document::from_bytes(build(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /Resources << /Font << >> >> >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] /Resources 42 >>",
            "<< /Type /Page /Parent 5 0 R /MediaBox [0 0 9 9] /Resources (x) >>",
            "<< /Type /Pages >>",
        ]))
        .unwrap();
        assert_eq!(pages_in(&doc).err(), Some(PageTreeError::BadResources));
        let t = pages_tolerant(&doc).unwrap();
        assert_eq!(ids(&t), [3, 4]);
        assert!(t.pages[0].resources.contains_key(b"Font"));
        assert!(t.pages[0].resources_defaulted);
        let page = ObjId::new(3, 0);
        assert_eq!(
            t.repairs[0],
            PageTreeRepair::ResourcesReplaced {
                page,
                inherited: true
            }
        );
        assert!(t.repairs[0].to_string().contains("inherited resources"));
        assert!(!t.repairs[0].drops_pages());
    }

    #[test]
    fn a_media_box_without_area_falls_back_to_another_box_then_a_default() {
        let doc = Document::from_bytes(build(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 0 0] >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [5 5 5 9] /TrimBox [0 0 20 30] >>",
            "<< /Type /Page /Parent 2 0 R /CropBox [0 0 0 0] /ArtBox [1 1 3 3] >>",
        ]))
        .unwrap();
        assert_eq!(
            pages_in(&doc).err(),
            Some(PageTreeError::MissingRequired("MediaBox"))
        );
        let t = pages_tolerant(&doc).unwrap();
        assert_eq!(ids(&t), [3, 4, 5]);
        assert_eq!(t.pages[0].media_box, DEFAULT_MEDIA_BOX);
        assert_eq!(t.pages[0].crop_box, DEFAULT_MEDIA_BOX);
        assert_eq!(
            t.pages[1].media_box,
            Rect::from_corners(0.0, 0.0, 20.0, 30.0)
        );
        assert_eq!(t.pages[2].media_box, Rect::from_corners(1.0, 1.0, 3.0, 3.0));
        let sources: Vec<_> = t
            .repairs
            .iter()
            .map(|r| match r {
                PageTreeRepair::MediaBoxReplaced { source, .. } => *source,
                other => panic!("{other}"),
            })
            .collect();
        assert_eq!(sources, [None, Some("TrimBox"), Some("ArtBox")]);
        assert!(t.repairs[0].to_string().contains("612 x 792"));
    }

    #[test]
    fn a_root_that_is_a_page_reads_as_one_page() {
        let doc = Document::from_bytes(build(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Page /MediaBox [0 0 100 100] >>",
        ]))
        .unwrap();
        assert_eq!(
            pages_in(&doc).err(),
            Some(PageTreeError::BadKid(ObjId::new(0, 0)))
        );
        let t = pages_tolerant(&doc).unwrap();
        assert_eq!(ids(&t), [2]);
        assert_eq!(
            t.repairs,
            [PageTreeRepair::RootIsPage {
                root: Some(ObjId::new(2, 0))
            }]
        );
    }

    #[test]
    fn a_tree_far_deeper_than_the_slot_depth_cap_opens_with_its_inheritance() {
        // 50 000 nested Pages nodes: a recursive walk would refuse at
        // MAX_TREE_DEPTH or exhaust the stack. The page inherits /Rotate
        // from the root and keeps a sibling page that follows the chain.
        const DEPTH: u32 = 50_000;
        let mut bodies = vec!["<< /Type /Catalog /Pages 2 0 R >>".to_owned()];
        let last = DEPTH + 2;
        let sibling = last + 1;
        for n in 2..last {
            let kids = if n == 2 {
                format!("{} 0 R {sibling} 0 R", n + 1)
            } else {
                format!("{} 0 R", n + 1)
            };
            let rotate = if n == 2 { "/Rotate 90 " } else { "" };
            bodies.push(format!(
                "<< /Type /Pages {rotate}/Kids [{kids}] /Count 1 >>"
            ));
        }
        bodies.push(PAGE.to_owned());
        bodies.push(PAGE.to_owned());
        let refs: Vec<&str> = bodies.iter().map(String::as_str).collect();
        let doc = Document::from_bytes(build(&refs)).unwrap();
        let strict = pages_in(&doc).unwrap();
        assert_eq!(
            strict
                .iter()
                .map(|p| (p.id.num, p.rotate))
                .collect::<Vec<_>>(),
            [(last, 90), (sibling, 90)]
        );
        let tolerant = pages_tolerant(&doc).unwrap();
        assert_eq!(ids(&tolerant), [last, sibling]);
        assert!(tolerant.repairs.is_empty());
    }

    #[test]
    fn the_node_bound_ends_a_walk_that_has_already_visited_its_limit() {
        // White-box: four million real objects is too slow for a unit
        // test, so the visited-set starts full and the next object trips it.
        let doc = Document::from_bytes(build(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            PAGE,
        ]))
        .unwrap();
        let root = doc.catalog_dict().unwrap().get(b"Pages").unwrap();
        let root = doc.resolve(root).as_dict().unwrap();
        let limit = u32::try_from(super::super::MAX_TREE_NODES).unwrap();
        let mut acc = Walk {
            visited: (1_000..1_000 + limit).map(|n| ObjId::new(n, 0)).collect(),
            out: Vec::new(),
            repairs: None,
            resources: ResourceShare::default(),
        };
        assert_eq!(
            walk(&doc, root, &mut acc).err(),
            Some(PageTreeError::TooManyNodes)
        );
        assert!(!is_skippable(&PageTreeError::TooManyNodes));
    }

    #[test]
    fn a_kids_cycle_still_ends_the_walk_and_is_skipped_when_tolerant() {
        let doc = Document::from_bytes(build(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
            "<< /Type /Pages /Kids [5 0 R 3 0 R] /Count 1 >>",
            PAGE,
            PAGE,
        ]))
        .unwrap();
        assert_eq!(
            pages_in(&doc).err(),
            Some(PageTreeError::Cycle(ObjId::new(3, 0)))
        );
        let t = pages_tolerant(&doc).unwrap();
        assert_eq!(ids(&t), [5, 4]);
    }

    #[test]
    fn a_healthy_tree_matches_the_strict_walk_with_no_repairs() {
        let doc = Document::from_bytes(build(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
            PAGE,
            PAGE,
        ]))
        .unwrap();
        let t = pages_tolerant(&doc).unwrap();
        let strict: Vec<u32> = pages_in(&doc).unwrap().iter().map(|p| p.id.num).collect();
        assert_eq!(ids(&t), strict);
        assert!(t.repairs.is_empty());
    }

    /// The walk reads only: an incremental save of the opened file with
    /// nothing dirty is the file itself.
    #[test]
    fn walking_tolerantly_leaves_an_incremental_save_byte_identical() {
        let bytes = build(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
            PAGE,
            "null",
        ]);
        let doc = Document::from_bytes(bytes.clone()).unwrap();
        assert_eq!(pages_tolerant(&doc).unwrap().pages.len(), 1);
        let (out, report) = crate::writer::save_incremental(
            &doc,
            &Default::default(),
            &crate::writer::SaveOptions::identity(),
        )
        .unwrap();
        assert_eq!(out, bytes);
        assert!(report.byte_identical);
    }
}
