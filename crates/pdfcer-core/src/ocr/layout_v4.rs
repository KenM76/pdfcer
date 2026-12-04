//! PP-DocLayoutV4's outputs reshaped into PP-DocLayoutV3's `[n, 7]` rows, so
//! [`decode_rows`](super::layout::decode_rows) reads both models.
//!
//! V4's interface (measured against onnxruntime 1.20 on the official
//! `PaddlePaddle/PP-DocLayoutV4_onnx` export): the inputs are V3's; the
//! outputs used are `fetch_name_0` f32 `[300,10]` = class, score, then the
//! box's four corners as x, y pairs; `fetch_name_2` `[1,300]` = each row's
//! query index; `fetch_name_3` f32 `[1,300,300]` = pairwise reading-order
//! logits between queries, `m[a][b] > 0` when `a` reads before `b`. Ranking
//! the kept rows by their summed logits against each other reproduces the
//! page's reading order; the corners are reduced to their bounding box.

use super::layout::MAX_ROWS;

/// The width of one V4 row.
pub(crate) const V4_ROW: usize = 10;

/// V3 rows for the V4 rows scoring at least `threshold`. `order` is the
/// square query-by-query matrix; a query index outside it adds nothing to
/// a row's order key.
pub(crate) fn v3_rows(rows: &[f32], queries: &[i32], order: &[f32], threshold: f32) -> Vec<f32> {
    let side = order.len().isqrt();
    let kept: Vec<(&[f32; V4_ROW], usize)> = rows
        .as_chunks::<V4_ROW>()
        .0
        .iter()
        .zip(queries)
        .take(MAX_ROWS)
        .filter(|(r, _)| r.iter().all(|v| v.is_finite()) && r[1] >= threshold)
        .map(|(r, &q)| (r, usize::try_from(q).unwrap_or(usize::MAX)))
        .collect();
    let logit = |a: usize, b: usize| {
        if a < side && b < side {
            a.checked_mul(side)
                .and_then(|i| i.checked_add(b))
                .and_then(|i| order.get(i))
                .copied()
                .unwrap_or(0.0)
        } else {
            0.0
        }
    };
    let mut out = Vec::with_capacity(kept.len() * 7);
    for &(r, q) in &kept {
        let [class, score, x0, y0, x1, y1, x2, y2, x3, y3] = *r;
        let before: f32 = kept
            .iter()
            .filter(|&&(_, p)| p != q)
            .map(|&(_, p)| logit(q, p))
            .sum();
        out.extend_from_slice(&[
            class,
            score,
            x0.min(x1).min(x2).min(x3),
            y0.min(y1).min(y2).min(y3),
            x0.max(x1).max(x2).max(x3),
            y0.max(y1).max(y2).max(y3),
            -before,
        ]);
    }
    out
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::ocr::layout::{LayoutClass, decode_rows};

    /// Rows and logits from the real model on a synthetic page (a title over
    /// four paragraphs, then a figure), measured with onnxruntime: row order
    /// is not reading order, and the queries are not the row indices.
    #[test]
    fn the_measured_page_reads_title_paragraphs_figure() {
        let rows: Vec<f32> = [
            [
                22.0, 0.99, 54.3, 108.9, 563.4, 109.3, 563.5, 230.4, 54.3, 230.1,
            ],
            [
                22.0, 0.99, 54.8, 246.8, 563.6, 247.0, 563.5, 368.6, 54.8, 368.6,
            ],
            [
                22.0, 0.98, 55.0, 385.0, 563.7, 385.3, 563.7, 506.5, 55.0, 506.3,
            ],
            [17.0, 0.97, 56.0, 41.6, 385.7, 41.6, 385.8, 77.6, 56.0, 77.6],
            [
                22.0, 0.95, 54.8, 523.1, 562.4, 523.3, 562.9, 644.6, 55.4, 644.5,
            ],
            [
                14.0, 0.68, 457.5, 599.8, 742.3, 599.8, 742.5, 762.3, 457.7, 761.8,
            ],
            [22.0, 0.10, 0.0, 0.0, 9.0, 0.0, 9.0, 9.0, 0.0, 9.0],
        ]
        .concat();
        let queries = [1, 0, 4, 2, 8, 6, 3];
        let side = 9;
        // m[q][p] for the six kept rows, in row order (from fetch_name_3).
        let m = [
            [0.0, 44.2, 44.2, -41.2, 44.0, 41.2],
            [-44.2, 0.0, 35.8, -54.6, 50.2, 49.2],
            [-44.2, -35.8, 0.0, -45.0, 34.8, 45.6],
            [41.2, 54.6, 45.0, 0.0, 46.7, 38.6],
            [-44.0, -50.2, -34.8, -46.7, 0.0, 34.8],
            [-41.2, -49.2, -45.6, -38.6, -34.8, 0.0],
        ];
        let mut order = vec![0.0f32; side * side];
        for (i, &a) in queries[..6].iter().enumerate() {
            for (j, &b) in queries[..6].iter().enumerate() {
                order[a as usize * side + b as usize] = m[i][j];
            }
        }
        let v3 = v3_rows(&rows, &queries, &order, 0.3);
        assert_eq!(v3.len(), 6 * 7, "the 0.10 row is not kept");
        let got = decode_rows(&v3, 800.0, 800.0, 0.3);
        let tops: Vec<f32> = got.iter().map(|r| r.bbox[1].round()).collect();
        assert_eq!(tops, [42.0, 109.0, 247.0, 385.0, 523.0, 600.0]);
        assert_eq!(got[0].class, LayoutClass::ParagraphTitle);
        assert_eq!(got[5].class, LayoutClass::Image);
        assert_eq!(got[5].bbox.map(f32::round), [458.0, 600.0, 743.0, 762.0]);
    }

    #[test]
    fn a_query_outside_the_matrix_and_a_short_matrix_are_harmless() {
        let rows = [3.0, 0.9, 10.0, 10.0, 20.0, 10.0, 20.0, 20.0, 10.0, 20.0];
        for (queries, order) in [([-1], vec![1.0; 4]), ([7], vec![1.0; 4]), ([0], vec![])] {
            let v3 = v3_rows(&rows, &queries, &order, 0.3);
            assert_eq!(v3, [3.0, 0.9, 10.0, 10.0, 20.0, 20.0, -0.0]);
        }
    }
}
