// SPDX-License-Identifier: GPL-3.0-only
//! OCR-15. Align text blocks to the fullest row. Export literal strings only.
use super::*;
#[derive(serde::Deserialize)]
struct Block {
    text: String,
    #[serde(rename = "box")]
    points: [[f64; 2]; 4],
}
pub(super) fn table(blocks: Value) -> Result<Response, String> {
    let mut cells = serde_json::from_value::<Vec<Block>>(blocks)
        .map_err(fail)?
        .into_iter()
        .map(|b| {
            let ys = b.points.map(|p| p[1]);
            let x = b.points.map(|p| p[0]).into_iter().fold(f64::INFINITY, f64::min);
            let height =
                ys.into_iter().fold(f64::NEG_INFINITY, f64::max) - ys.into_iter().fold(f64::INFINITY, f64::min);
            (ys.iter().sum::<f64>() / 4., x, height, b.text)
        })
        .collect::<Vec<_>>();
    cells.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut lines = Vec::<Vec<(f64, String)>>::new();
    let mut center = f64::NEG_INFINITY;
    for (y, x, h, t) in cells {
        if lines.is_empty() || y - center > (h * 0.55).max(3.) {
            lines.push(vec![]);
            center = y;
        }
        lines.last_mut().unwrap().push((x, t));
    }
    for line in &mut lines {
        line.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    let anchors = lines
        .iter()
        .rev()
        .max_by_key(|l| l.len())
        .into_iter()
        .flatten()
        .map(|c| c.0)
        .collect::<Vec<_>>();
    if lines.len().saturating_mul(anchors.len()) > 1_000_000 {
        return Err(L::Large.t().into());
    }
    let mut rows = vec![];
    for line in lines {
        let mut row = vec![String::new(); anchors.len()];
        for (x, t) in line {
            let k = anchors.partition_point(|a| *a < x);
            let i = if k > 0 && (k == anchors.len() || x - anchors[k - 1] <= anchors[k] - x) {
                k - 1
            } else {
                k
            };
            if !row[i].is_empty() {
                row[i].push(' ');
            }
            row[i].push_str(t.trim());
        }
        rows.push(row);
    }
    Ok(Response {
        meta: json!({"rows":rows}),
        blob: vec![],
    })
}
pub(super) fn xlsx(rows: Value) -> Result<Response, String> {
    let mut book = rust_xlsxwriter::Workbook::new();
    let sheet = book.add_worksheet();
    for (i, row) in serde_json::from_value::<Vec<Vec<String>>>(rows)
        .map_err(fail)?
        .into_iter()
        .enumerate()
    {
        for (j, value) in row.into_iter().enumerate() {
            sheet
                .write_string(i.try_into().map_err(fail)?, j.try_into().map_err(fail)?, value)
                .map_err(fail)?;
        }
    }
    Ok(Response {
        meta: json!({}),
        blob: book.save_to_buffer().map_err(fail)?,
    })
}
