//! A detected table as a WordprocessingML `w:tbl`.

use super::*;

/// Append `table` as a `w:tbl`, merged cells as `gridSpan` / `vMerge`.
pub(super) fn table_xml(out: &mut String, table: &Table, report: &mut DocxReport) {
    let (rows, cols) = (table.rows.len(), table.columns.len());
    if rows == 0 || cols == 0 {
        return;
    }
    report.tables += 1;
    let grid = cell_grid(table, rows, cols, report);
    let widths: Vec<i64> = table
        .columns
        .iter()
        .map(|c| twips(c.width()).max(1))
        .collect();

    out.push_str(
        "<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/><w:tblW w:w=\"0\" w:type=\"auto\"/>\
         </w:tblPr><w:tblGrid>",
    );
    for w in &widths {
        let _ = write!(out, "<w:gridCol w:w=\"{w}\"/>");
    }
    out.push_str("</w:tblGrid>");
    for r in 0..rows {
        let header = r < table.header_rows;
        out.push_str("<w:tr>");
        if header {
            out.push_str("<w:trPr><w:tblHeader/></w:trPr>");
        }
        let mut c = 0;
        while c < cols {
            let covering = grid
                .get(r * cols + c)
                .copied()
                .flatten()
                .and_then(|ci| table.cells.get(ci))
                .filter(|cell| cell.col == c);
            let Some(cell) = covering else {
                let w = widths.get(c).copied().unwrap_or(1);
                let _ = write!(
                    out,
                    "<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/></w:tcPr><w:p/></w:tc>"
                );
                c += 1;
                continue;
            };
            let span = cell.col_span.max(1).min(cols - c);
            let w: i64 = widths.iter().skip(c).take(span).sum();
            let _ = write!(out, "<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/>");
            if span > 1 {
                let _ = write!(out, "<w:gridSpan w:val=\"{span}\"/>");
            }
            let origin = cell.row == r;
            if !origin {
                out.push_str("<w:vMerge/>");
            } else if cell.row_span > 1 {
                out.push_str("<w:vMerge w:val=\"restart\"/>");
            }
            out.push_str("</w:tcPr>");
            if origin && !cell.text.is_empty() {
                let rpr = if header { "<w:b/>" } else { "" };
                for line in cell.text.split('\n') {
                    out.push_str("<w:p>");
                    run(out, line, rpr, report);
                    out.push_str("</w:p>");
                }
            } else {
                out.push_str("<w:p/>");
            }
            out.push_str("</w:tc>");
            c += span;
        }
        out.push_str("</w:tr>");
    }
    // Two adjacent tables would merge into one; a paragraph keeps them
    // apart and gives the cursor somewhere to land after the table.
    out.push_str("</w:tbl><w:p/>");
}

/// Which cell covers each grid position, row-major; counts the cells into
/// `report`.
fn cell_grid(
    table: &Table,
    rows: usize,
    cols: usize,
    report: &mut DocxReport,
) -> Vec<Option<usize>> {
    let mut grid: Vec<Option<usize>> = vec![None; rows * cols];
    for (ci, cell) in table.cells.iter().enumerate() {
        if cell.row >= rows || cell.col >= cols {
            continue;
        }
        report.table_cells += 1;
        if cell.row_span > 1 || cell.col_span > 1 {
            report.merged_cells += 1;
        }
        let row_end = (cell.row + cell.row_span.max(1)).min(rows);
        let col_end = (cell.col + cell.col_span.max(1)).min(cols);
        for r in cell.row..row_end {
            for c in cell.col..col_end {
                if let Some(slot) = grid.get_mut(r * cols + c) {
                    *slot = Some(ci);
                }
            }
        }
    }
    grid
}
