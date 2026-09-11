//! Univer に渡す表示用データ。フロントエンドはこの JSON からワークブックを組み立て、
//! `images` を浮動画像としてシートの上に置く。

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::Serialize;
use sier_ooxml::worksheet::Value;
use sier_ooxml::{Drawing, Package, Result, Workbook, Worksheet};

use crate::grid::SheetGrid;
use crate::svg::{Context, Rendered, render_anchored};

#[derive(Debug, Serialize)]
pub struct View {
    pub sheets: Vec<SheetView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetView {
    pub name: String,
    pub hidden: bool,
    pub row_count: u32,
    pub column_count: u32,
    /// px
    pub default_column_width: f64,
    /// px
    pub default_row_height: f64,
    pub column_widths: BTreeMap<u32, f64>,
    pub row_heights: BTreeMap<u32, f64>,
    pub cells: Vec<CellView>,
    /// [先頭行, 先頭列, 最終行, 最終列]（0 始まり、両端を含む）
    pub merges: Vec<[u32; 4]>,
    pub images: Vec<ImageView>,
    /// 表示できなかったものの一覧（ユーザーへの警告用）
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct CellView {
    pub row: u32,
    pub col: u32,
    pub value: serde_json::Value,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageView {
    pub name: String,
    pub kind: &'static str,
    /// 左上のセル（0 始まり）と、そのセルの左上からのずれ（px）
    pub col: u32,
    pub row: u32,
    pub col_offset: f64,
    pub row_offset: f64,
    /// シート上の位置（px）
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// `data:image/svg+xml;base64,...`
    pub src: String,
}

pub fn build_view(package: &Package) -> Result<View> {
    let workbook = Workbook::read(package)?;
    let mut sheets = Vec::with_capacity(workbook.sheets.len());

    for sheet_ref in &workbook.sheets {
        let sheet = Worksheet::read(package, sheet_ref, &workbook.shared_strings)?;
        let grid = SheetGrid::new(&sheet, &workbook.default_font);
        let mut ctx = Context {
            package,
            theme: &workbook.theme,
            warnings: Vec::new(),
        };

        let mut images = Vec::new();
        if let Some(part) = &sheet.drawing {
            match Drawing::read(package, part) {
                Ok(drawing) => {
                    for anchored in &drawing.objects {
                        let rendered = render_anchored(anchored, &grid, &mut ctx);
                        images.push(image_view(rendered, &grid));
                    }
                }
                Err(e) => ctx.warnings.push(format!("図形を読めません: {e}")),
            }
        }

        let cells: Vec<CellView> = sheet
            .cells
            .iter()
            .map(|c| CellView {
                row: c.row,
                col: c.col,
                value: match &c.value {
                    Value::Text(s) | Value::Error(s) => s.clone().into(),
                    Value::Number(n) => (*n).into(),
                    Value::Bool(b) => (*b).into(),
                },
            })
            .collect();

        // 表示する行数・列数は、使われている範囲と図形の範囲に余白を足したもの
        let used_rows = cells
            .iter()
            .map(|c| c.row + 1)
            .chain(sheet.merges.iter().map(|m| m.last_row + 1))
            .chain(images.iter().map(|i| grid.locate_y(i.y + i.height).0 + 1))
            .max()
            .unwrap_or(0);
        let used_cols = cells
            .iter()
            .map(|c| c.col + 1)
            .chain(sheet.merges.iter().map(|m| m.last_col + 1))
            .chain(images.iter().map(|i| grid.locate_x(i.x + i.width).0 + 1))
            .max()
            .unwrap_or(0);

        sheets.push(SheetView {
            name: sheet_ref.name.clone(),
            hidden: sheet_ref.hidden,
            row_count: (used_rows + 20).max(100),
            column_count: (used_cols + 10).max(26),
            default_column_width: grid.default_col_width,
            default_row_height: grid.default_row_height,
            column_widths: grid.col_widths.clone(),
            row_heights: grid.row_heights.clone(),
            cells,
            merges: sheet
                .merges
                .iter()
                .map(|m| [m.first_row, m.first_col, m.last_row, m.last_col])
                .collect(),
            images,
            warnings: ctx.warnings,
        });
    }

    Ok(View { sheets })
}

fn image_view(r: Rendered, grid: &SheetGrid) -> ImageView {
    let (col, col_offset) = grid.locate_x(r.x);
    let (row, row_offset) = grid.locate_y(r.y);
    ImageView {
        name: r.name,
        kind: r.kind,
        col,
        row,
        col_offset,
        row_offset,
        x: r.x,
        y: r.y,
        width: r.width,
        height: r.height,
        src: format!("data:image/svg+xml;base64,{}", BASE64.encode(r.svg)),
    }
}
