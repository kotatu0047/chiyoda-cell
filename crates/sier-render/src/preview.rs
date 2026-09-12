//! Univer を使わずに、シートの見た目をざっくり HTML で確認するための出力。
//!
//! セルの書式は反映しない（図形の位置と、値の確認が目的）。

use std::fmt::Write as _;

use crate::View;

/// 1 枚目のシートを HTML にする。
pub fn render_preview_html(view: &View) -> String {
    let sheet = &view.sheets[0];
    let col_left = |col: u32| -> f64 {
        (0..col)
            .map(|c| {
                sheet
                    .column_widths
                    .get(&c)
                    .copied()
                    .unwrap_or(sheet.default_column_width)
            })
            .sum()
    };
    let row_top = |row: u32| -> f64 {
        (0..row)
            .map(|r| {
                sheet
                    .row_heights
                    .get(&r)
                    .copied()
                    .unwrap_or(sheet.default_row_height)
            })
            .sum()
    };
    let (cols, rows) = (sheet.column_count.min(60), sheet.row_count.min(40));
    let (width, height) = (col_left(cols), row_top(rows));

    let mut html = format!(
        r#"<!doctype html><meta charset="utf-8"><title>{name}</title><style>body{{margin:0;font-family:'Yu Gothic UI',sans-serif}}#sheet{{position:relative;width:{width}px;height:{height}px}}#sheet>*{{position:absolute}}.cell{{font-size:14px;white-space:nowrap;line-height:1}}</style><div id="sheet"><svg width="{width}" height="{height}" style="left:0;top:0">"#,
        name = sheet.name
    );
    for c in 0..=cols {
        let x = col_left(c) + 0.5;
        let _ = write!(
            html,
            r##"<line x1="{x}" y1="0" x2="{x}" y2="{height}" stroke="#e0e0e0"/>"##
        );
    }
    for r in 0..=rows {
        let y = row_top(r) + 0.5;
        let _ = write!(
            html,
            r##"<line x1="0" y1="{y}" x2="{width}" y2="{y}" stroke="#e0e0e0"/>"##
        );
    }
    html.push_str("</svg>");
    for cell in &sheet.cells {
        let text = match &cell.value {
            Some(serde_json::Value::String(s)) => s.clone(),
            Some(v) => v.to_string(),
            None => continue,
        };
        let _ = write!(
            html,
            r#"<div class="cell" style="left:{}px;top:{}px">{}</div>"#,
            col_left(cell.col) + 3.0,
            row_top(cell.row) + 3.0,
            text
        );
    }
    for image in &sheet.images {
        let _ = write!(
            html,
            r#"<img title="{}" src="{}" style="left:{}px;top:{}px;width:{}px;height:{}px">"#,
            image.name, image.src, image.x, image.y, image.width, image.height
        );
    }
    html.push_str("</div>");

    html
}
