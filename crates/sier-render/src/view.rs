//! Univer に渡す表示用データ。フロントエンドはこの JSON からワークブックを組み立て、
//! `images` を浮動画像としてシートの上に置く。

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::Serialize;
use sier_ooxml::styles::{BorderLine, CellXf, Stylesheet, Underline, VertAlign};
use sier_ooxml::worksheet::Value;
use sier_ooxml::{Drawing, Package, Result, Theme, Workbook, Worksheet};

use crate::grid::SheetGrid;
use crate::svg::{Context, Rendered, render_anchored};

#[derive(Debug, Serialize)]
pub struct View {
    /// セルの書式の一覧。セル・行・列はこの添字で書式を指す（0 は標準の書式）
    pub styles: Vec<CellStyle>,
    pub sheets: Vec<SheetView>,
}

/// 解決済みのセルの書式（色は `#rrggbb`）。表示エンジンに依存しない形にしておく。
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CellStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_name: Option<String>,
    /// pt
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    #[serde(skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub strike: bool,
    /// `single` / `double`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub underline: Option<&'static str>,
    /// `superscript` / `subscript`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vert_align: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(skip_serializing_if = "Borders::is_empty")]
    pub border: Borders,
    /// Excel の名前のまま（`center` `right` など）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub h_align: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub v_align: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub wrap: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub indent: u32,
    /// 0〜90 は反時計回り、91〜180 は時計回り（90 を引いた角度）、255 は縦書き
    #[serde(skip_serializing_if = "is_zero")]
    pub rotation: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number_format: Option<String>,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Borders {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top: Option<BorderSide>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right: Option<BorderSide>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bottom: Option<BorderSide>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left: Option<BorderSide>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagonal_down: Option<BorderSide>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagonal_up: Option<BorderSide>,
}

impl Borders {
    fn is_empty(&self) -> bool {
        [
            &self.top,
            &self.right,
            &self.bottom,
            &self.left,
            &self.diagonal_down,
            &self.diagonal_up,
        ]
        .iter()
        .all(|b| b.is_none())
    }
}

#[derive(Debug, Serialize)]
pub struct BorderSide {
    /// Excel の名前のまま（`thin` `medium` `double` など）
    pub style: String,
    pub color: String,
}

/// 列全体の書式を展開する上限（最終列まで指定されていても、ここまでで打ち切る）。
const MAX_STYLED_COLUMN: u32 = 1023;

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero(n: &u32) -> bool {
    *n == 0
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
    /// 列全体・行全体の書式（`View::styles` の添字）
    pub column_styles: BTreeMap<u32, u32>,
    pub row_styles: BTreeMap<u32, u32>,
    pub cells: Vec<CellView>,
    /// [先頭行, 先頭列, 最終行, 最終列]（0 始まり、両端を含む）
    pub merges: Vec<[u32; 4]>,
    /// ウィンドウ枠の固定（[固定する行数, 固定する列数]）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub freeze: Option<[u32; 2]>,
    /// シート見出しの色（`#rrggbb`）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab_color: Option<String>,
    pub images: Vec<ImageView>,
    /// 表示できなかったものの一覧（ユーザーへの警告用）
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct CellView {
    pub row: u32,
    pub col: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<serde_json::Value>,
    /// 数式（先頭の `=` は含まない）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    /// 書式（`View::styles` の添字）。標準の書式なら省略
    #[serde(skip_serializing_if = "is_zero")]
    pub style: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageView {
    /// 図形の番号（xlsx の中での id）
    pub id: u32,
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
                value: c.value.as_ref().map(|v| match v {
                    Value::Text(s) | Value::Error(s) => s.clone().into(),
                    Value::Number(n) => (*n).into(),
                    Value::Bool(b) => (*b).into(),
                }),
                formula: c.formula.clone(),
                style: c.style,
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
            column_styles: sheet
                .columns
                .iter()
                // 「以降の全列」のような指定は、表示する範囲だけに絞る
                .filter_map(|c| Some((c.first..=c.last.min(MAX_STYLED_COLUMN), c.style?)))
                .flat_map(|(cols, s)| cols.map(move |c| (c, s)))
                .collect(),
            row_styles: sheet.row_styles.iter().copied().collect(),
            freeze: sheet.freeze.map(|f| [f.rows, f.columns]),
            tab_color: sheet
                .tab_color
                .as_ref()
                .and_then(|c| workbook.styles.resolve_color(c, &workbook.theme))
                .map(|c| c.hex()),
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

    let styles = workbook
        .styles
        .cell_xfs
        .iter()
        .map(|xf| cell_style(xf, &workbook.styles, &workbook.theme))
        .collect();
    Ok(View { styles, sheets })
}

fn cell_style(xf: &CellXf, styles: &Stylesheet, theme: &Theme) -> CellStyle {
    let hex = |c: &sier_ooxml::styles::CellColor| styles.resolve_color(c, theme).map(|c| c.hex());
    let font = styles.fonts.get(xf.font_id).cloned().unwrap_or_default();
    let side = |line: &Option<BorderLine>| {
        line.as_ref().map(|l| BorderSide {
            style: l.style.clone(),
            color: l
                .color
                .as_ref()
                .and_then(hex)
                .unwrap_or_else(|| "#000000".into()),
        })
    };
    let border = styles
        .borders
        .get(xf.border_id)
        .cloned()
        .unwrap_or_default();
    let a = &xf.alignment;

    CellStyle {
        font_name: font.name,
        font_size: font.size,
        bold: font.bold,
        italic: font.italic,
        strike: font.strike,
        underline: font.underline.map(|u| match u {
            Underline::Single => "single",
            Underline::Double => "double",
        }),
        vert_align: font.vert_align.map(|v| match v {
            VertAlign::Superscript => "superscript",
            VertAlign::Subscript => "subscript",
        }),
        color: font.color.as_ref().and_then(hex),
        fill: styles
            .fills
            .get(xf.fill_id)
            .and_then(|f| f.color.as_ref())
            .and_then(hex),
        border: Borders {
            top: side(&border.top),
            right: side(&border.right),
            bottom: side(&border.bottom),
            left: side(&border.left),
            diagonal_down: side(&border.diagonal_down),
            diagonal_up: side(&border.diagonal_up),
        },
        h_align: a.horizontal.clone(),
        v_align: a.vertical.clone(),
        wrap: a.wrap,
        indent: a.indent,
        rotation: a.rotation,
        number_format: styles
            .number_format(xf.num_fmt_id)
            .filter(|f| f != "General"),
    }
}

fn image_view(r: Rendered, grid: &SheetGrid) -> ImageView {
    let (col, col_offset) = grid.locate_x(r.x);
    let (row, row_offset) = grid.locate_y(r.y);
    ImageView {
        id: r.id,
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
