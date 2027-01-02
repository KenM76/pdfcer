//! Types 4 and 5 geometry: each vertex stored once, triangles by index or
//! by lattice position, read back in the order the stream defines.
//!
//! ISO 32000-1 §8.7.4.5.6 (type 5): "The vertices are organized into
//! rows, which need not be geometrically linear", and each lattice cell
//! `(V_i,j , V_i,j+1 , V_i+1,j)`, `(V_i,j+1 , V_i+1,j , V_i+1,j+1)` is two
//! triangles, so an interior vertex is a corner of six. §8.7.4.5.5 (type 4)
//! shares two vertices of a triangle with its predecessor under a nonzero
//! edge flag. A vertex stored per corner would multiply memory by that
//! sharing; stored once, a mesh is bounded by its vertex data.

use super::Shade;
use crate::gstate::Rgb;

/// One triangle of a type 4 or type 5 mesh, in the shading's **target
/// coordinate space** (`MSH2` — pattern space under a `PatternType 2`
/// pattern, current user space under `sh`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Triangle {
    /// The three vertices, in the order the state machine emitted them.
    ///
    /// Winding is **not** normalised and must not be: nothing in
    /// §8.7.4.5.5 gives a triangle a facing, the fill test is
    /// orientation-agnostic, and "fixing" the winding would discard the
    /// stream order that `MSH19`'s relabelling depends on.
    pub xy: [[f32; 2]; 3],
    /// Colour at each vertex, positionally matching [`Self::xy`].
    pub shade: [Shade; 3],
}

/// Vertex colours at the width their kind needs; a mesh mixing kinds
/// falls back to full [`Shade`]s. Reading back returns the stored value
/// bit for bit.
#[derive(Debug, Clone)]
enum Shades {
    Rgb(Vec<Rgb>),
    Ink(Vec<(Rgb, [f32; 4])>),
    Parametric(Vec<f32>),
    Any(Vec<Shade>),
}

impl Shades {
    fn len(&self) -> usize {
        match self {
            Self::Rgb(v) => v.len(),
            Self::Ink(v) => v.len(),
            Self::Parametric(v) => v.len(),
            Self::Any(v) => v.len(),
        }
    }

    fn get(&self, i: usize) -> Option<Shade> {
        match self {
            Self::Rgb(v) => v.get(i).map(|&c| Shade::Rgb(c)),
            Self::Ink(v) => v.get(i).map(|&(rgb, cmyk)| Shade::Ink { rgb, cmyk }),
            Self::Parametric(v) => v.get(i).map(|&t| Shade::Parametric(t)),
            Self::Any(v) => v.get(i).copied(),
        }
    }

    fn push(&mut self, s: Shade) {
        if self.len() == 0 {
            *self = match s {
                Shade::Rgb(_) => Self::Rgb(Vec::new()),
                Shade::Ink { .. } => Self::Ink(Vec::new()),
                Shade::Parametric(_) => Self::Parametric(Vec::new()),
                Shade::Spot { .. } => Self::Any(Vec::new()),
            };
        }
        match (&mut *self, s) {
            (Self::Rgb(v), Shade::Rgb(c)) => v.push(c),
            (Self::Ink(v), Shade::Ink { rgb, cmyk }) => v.push((rgb, cmyk)),
            (Self::Parametric(v), Shade::Parametric(t)) => v.push(t),
            (Self::Any(v), s) => v.push(s),
            (_, s) => {
                let mut all: Vec<Shade> = (0..self.len()).filter_map(|i| self.get(i)).collect();
                all.push(s);
                *self = Self::Any(all);
            }
        }
    }
}

/// How the stored vertices form triangles.
#[derive(Debug, Clone)]
enum Corners {
    /// Three vertex indices per triangle, in paint order.
    Indexed(Vec<[u32; 3]>),
    /// A type 5 lattice of `rows` × `width` vertices, stored row by row:
    /// cell `(i, j)` is the triangles `(i,j) (i,j+1) (i+1,j)` then
    /// `(i,j+1) (i+1,j) (i+1,j+1)` (§8.7.4.5.6), cells row by row.
    Lattice { width: usize, rows: usize },
}

/// The triangles of a type 4 or type 5 mesh, in paint order: a later
/// triangle paints over an earlier one.
///
/// Iterating yields each [`Triangle`] by value; two lists are equal when
/// they yield the same triangles, however they are stored.
#[derive(Debug, Clone)]
pub struct TriangleList {
    xy: Vec<[f32; 2]>,
    shades: Shades,
    corners: Corners,
}

impl Default for TriangleList {
    fn default() -> Self {
        Self {
            xy: Vec::new(),
            shades: Shades::Rgb(Vec::new()),
            corners: Corners::Indexed(Vec::new()),
        }
    }
}

impl TriangleList {
    /// An empty list.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Triangles in the list.
    #[must_use]
    pub fn len(&self) -> usize {
        match &self.corners {
            Corners::Indexed(t) => t.len(),
            Corners::Lattice { width, rows } => {
                2 * rows.saturating_sub(1) * width.saturating_sub(1)
            }
        }
    }

    /// Whether the list has no triangle.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The `i`-th triangle in paint order.
    #[must_use]
    pub fn get(&self, i: usize) -> Option<Triangle> {
        let idx = self.corner_ids(i)?;
        let xy = [
            *self.xy.get(idx[0])?,
            *self.xy.get(idx[1])?,
            *self.xy.get(idx[2])?,
        ];
        let shade = [
            self.shades.get(idx[0])?,
            self.shades.get(idx[1])?,
            self.shades.get(idx[2])?,
        ];
        Some(Triangle { xy, shade })
    }

    /// The stored vertices triangle `i` is drawn between.
    fn corner_ids(&self, i: usize) -> Option<[usize; 3]> {
        match &self.corners {
            Corners::Indexed(t) => Some(t.get(i)?.map(|k| k as usize)),
            Corners::Lattice { width, .. } => {
                if i >= self.len() {
                    return None;
                }
                let cell = i / 2;
                let a = (cell / (width - 1)) * width + cell % (width - 1);
                let (b, c) = (a + 1, a + width);
                Some(if i.is_multiple_of(2) {
                    [a, b, c]
                } else {
                    [b, c, c + 1]
                })
            }
        }
    }

    /// The first triangle.
    #[must_use]
    pub fn first(&self) -> Option<Triangle> {
        self.get(0)
    }

    /// The triangles in paint order.
    #[must_use]
    pub fn iter(&self) -> Iter<'_> {
        Iter {
            list: self,
            next: 0,
            end: self.len(),
        }
    }

    /// Append `t` after every triangle already in the list.
    pub fn push(&mut self, t: Triangle) {
        let Some(ids) = self.vertices(t) else {
            return;
        };
        self.push_indexed(ids);
    }

    /// Store `t`'s three vertices; `None` past `u32` vertices.
    fn vertices(&mut self, t: Triangle) -> Option<[u32; 3]> {
        let mut ids = [0; 3];
        for ((id, xy), s) in ids.iter_mut().zip(t.xy).zip(t.shade) {
            *id = self.push_vertex(xy, s)?;
        }
        Some(ids)
    }

    /// Store one vertex and return its index; `None` past `u32` vertices,
    /// which stores nothing.
    pub(super) fn push_vertex(&mut self, xy: [f32; 2], shade: Shade) -> Option<u32> {
        let id = u32::try_from(self.xy.len()).ok()?;
        self.xy.push(xy);
        self.shades.push(shade);
        Some(id)
    }

    /// Append the triangle on three stored vertices.
    pub(super) fn push_indexed(&mut self, ids: [u32; 3]) {
        if let Corners::Lattice { .. } = self.corners {
            let all = (0..self.len())
                .filter_map(|i| self.corner_ids(i))
                .map(|c| c.map(|k| u32::try_from(k).unwrap_or(u32::MAX)))
                .collect();
            self.corners = Corners::Indexed(all);
        }
        if let Corners::Indexed(t) = &mut self.corners {
            t.push(ids);
        }
    }

    /// Stored vertices.
    pub(super) fn vertex_count(&self) -> usize {
        self.xy.len()
    }

    /// The stored vertex `i`.
    pub(super) fn vertex(&self, i: usize) -> Option<([f32; 2], Shade)> {
        Some((*self.xy.get(i)?, self.shades.get(i)?))
    }

    /// Read the stored vertices as a `rows` × `width` lattice (`width` ≥ 2),
    /// replacing any indexed triangles.
    pub(super) fn set_lattice(&mut self, width: usize, rows: usize) {
        self.corners = Corners::Lattice { width, rows };
    }

    /// Release spare capacity once parsing is done.
    pub(super) fn shrink_to_fit(&mut self) {
        self.xy.shrink_to_fit();
        match &mut self.shades {
            Shades::Rgb(v) => v.shrink_to_fit(),
            Shades::Ink(v) => v.shrink_to_fit(),
            Shades::Parametric(v) => v.shrink_to_fit(),
            Shades::Any(v) => v.shrink_to_fit(),
        }
        if let Corners::Indexed(t) = &mut self.corners {
            t.shrink_to_fit();
        }
    }
}

impl PartialEq for TriangleList {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().eq(other.iter())
    }
}

impl From<Vec<Triangle>> for TriangleList {
    fn from(v: Vec<Triangle>) -> Self {
        v.into_iter().collect()
    }
}

impl FromIterator<Triangle> for TriangleList {
    fn from_iter<I: IntoIterator<Item = Triangle>>(iter: I) -> Self {
        let mut out = Self::new();
        for t in iter {
            out.push(t);
        }
        out
    }
}

impl Extend<Triangle> for TriangleList {
    fn extend<I: IntoIterator<Item = Triangle>>(&mut self, iter: I) {
        for t in iter {
            self.push(t);
        }
    }
}

impl<'a> IntoIterator for &'a TriangleList {
    type Item = Triangle;
    type IntoIter = Iter<'a>;
    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}

/// [`TriangleList::iter`]'s iterator: each triangle by value, in paint
/// order.
#[derive(Debug, Clone)]
pub struct Iter<'a> {
    list: &'a TriangleList,
    next: usize,
    end: usize,
}

impl Iterator for Iter<'_> {
    type Item = Triangle;
    fn next(&mut self) -> Option<Triangle> {
        while self.next < self.end {
            let i = self.next;
            self.next += 1;
            if let Some(t) = self.list.get(i) {
                return Some(t);
            }
        }
        None
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.end - self.next))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::float_cmp)]
mod tests {
    use super::*;

    fn tri(k: f32, s: Shade) -> Triangle {
        Triangle {
            xy: [[k, 0.0], [k + 1.0, 0.0], [k, 1.0]],
            shade: [s; 3],
        }
    }

    #[test]
    fn a_mixed_list_reads_back_every_triangle_in_push_order() {
        let rgb = Shade::Rgb(Rgb {
            r: 0.1,
            g: 0.2,
            b: 0.3,
        });
        let ink = Shade::Ink {
            rgb: Rgb {
                r: 0.4,
                g: 0.5,
                b: 0.6,
            },
            cmyk: [0.1, 0.2, 0.3, 0.4],
        };
        let want = vec![tri(0.0, rgb), tri(1.0, rgb), tri(2.0, ink), tri(3.0, rgb)];
        let list = TriangleList::from(want.clone());
        assert_eq!(list.iter().collect::<Vec<_>>(), want);
        assert_eq!(list.len(), 4);
    }

    #[test]
    fn a_lattice_reads_the_cells_row_by_row_two_triangles_each() {
        let mut list = TriangleList::new();
        for i in 0..3u8 {
            for j in 0..4u8 {
                let s = Shade::Parametric(f32::from(i * 4 + j));
                list.push_vertex([f32::from(j), f32::from(i)], s).unwrap();
            }
        }
        list.set_lattice(4, 3);
        assert_eq!(list.len(), 2 * 2 * 3);
        let t = |n: usize| {
            list.get(n).unwrap().shade.map(|s| match s {
                Shade::Parametric(t) => t,
                _ => -1.0,
            })
        };
        assert_eq!(t(0), [0.0, 1.0, 4.0]);
        assert_eq!(t(1), [1.0, 4.0, 5.0]);
        assert_eq!(t(5), [3.0, 6.0, 7.0]);
        assert_eq!(t(6), [4.0, 5.0, 8.0]);
        assert_eq!(list.get(12), None);
        let mut copy = list.clone();
        copy.push_indexed([0, 1, 2]);
        assert_eq!(copy.len(), 13);
        assert_eq!(
            copy.iter().take(12).collect::<Vec<_>>(),
            list.iter().collect::<Vec<_>>()
        );
    }
}
