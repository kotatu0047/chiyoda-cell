//! ワークシート（`xl/worksheets/sheetN.xml`）。
//!
//! 今のところ、図形を正しい位置に置くのに必要な情報（列幅・行高・結合・セルの値・図形の参照先）だけを読む。

use roxmltree::Node;

use crate::rels::Relationships;
use crate::styles::{CellColor, parse_cell_color};
use crate::workbook::{SheetRef, rich_text};
use crate::xml::{self, NS_R, attr_bool, attr_f64, attr_u32, child, children};
use crate::{Package, Result};

#[derive(Debug, Clone)]
pub struct Worksheet {
    /// 既定の列幅（ファイルに書かれた文字数単位の値）
    pub default_col_width: Option<f64>,
    /// 既定の列幅の元になる文字数（既定 8）
    pub base_col_width: f64,
    /// 既定の行高（pt）
    pub default_row_height: f64,
    pub columns: Vec<ColumnRange>,
    /// 高さが指定された行（0 始まりの行番号, pt）
    pub row_heights: Vec<(u32, f64)>,
    /// 行全体に書式が設定された行（0 始まりの行番号, 書式番号）
    pub row_styles: Vec<(u32, u32)>,
    pub cells: Vec<Cell>,
    pub merges: Vec<CellRange>,
    /// ウィンドウ枠の固定（固定する行数・列数）
    pub freeze: Option<Freeze>,
    /// シート見出しの色
    pub tab_color: Option<CellColor>,
    /// 図形・画像のパーツ名
    pub drawing: Option<String>,
}

/// ウィンドウ枠の固定。左上の、動かない部分の大きさ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Freeze {
    pub rows: u32,
    pub columns: u32,
}

/// 同じ幅が指定された列の範囲（0 始まり、両端を含む）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnRange {
    pub first: u32,
    pub last: u32,
    /// 文字数単位
    pub width: f64,
    pub hidden: bool,
    /// 列全体の書式番号
    pub style: Option<u32>,
}

/// 値か書式のあるセル。罫線だけの空セルも含む。
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub row: u32,
    pub col: u32,
    pub value: Option<Value>,
    /// 数式（先頭の `=` は含まない）。`value` はその計算結果（保存時の値）
    pub formula: Option<String>,
    /// 書式番号（`Stylesheet::cell_xfs` の添字、0 は標準）
    pub style: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    Number(f64),
    Bool(bool),
    Error(String),
}

/// セル範囲（0 始まり、両端を含む）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellRange {
    pub first_row: u32,
    pub first_col: u32,
    pub last_row: u32,
    pub last_col: u32,
}

impl Worksheet {
    pub fn read(package: &Package, sheet: &SheetRef, shared_strings: &[String]) -> Result<Self> {
        let part = &sheet.part;
        let text = xml::read_text(package, part)?;
        let doc = xml::parse(part, &text)?;
        let root = doc.root_element();

        let format = child(root, "sheetFormatPr");
        let columns = child(root, "cols")
            .map(|cols| children(cols, "col").filter_map(parse_column).collect())
            .unwrap_or_default();

        let mut row_heights = Vec::new();
        let mut row_styles = Vec::new();
        let mut cells = Vec::new();
        if let Some(data) = child(root, "sheetData") {
            let mut next_row = 0;
            for row in children(data, "row") {
                let row_index = attr_u32(row, "r").map_or(next_row, |r| r.saturating_sub(1));
                next_row = row_index + 1;
                if attr_bool(row, "hidden") == Some(true) {
                    row_heights.push((row_index, 0.0));
                } else if let Some(ht) = attr_f64(row, "ht") {
                    row_heights.push((row_index, ht));
                }
                if attr_bool(row, "customFormat") == Some(true)
                    && let Some(s) = attr_u32(row, "s")
                {
                    row_styles.push((row_index, s));
                }
                let mut next_col = 0;
                for c in children(row, "c") {
                    let (r, col) = c
                        .attribute("r")
                        .and_then(parse_cell_ref)
                        .unwrap_or((row_index, next_col));
                    next_col = col + 1;
                    let value = parse_value(c, shared_strings);
                    let formula = parse_formula(c);
                    let style = attr_u32(c, "s").unwrap_or(0);
                    if value.is_some() || formula.is_some() || style != 0 {
                        cells.push(Cell {
                            row: r,
                            col,
                            value,
                            formula,
                            style,
                        });
                    }
                }
            }
        }

        let merges = child(root, "mergeCells")
            .map(|m| {
                children(m, "mergeCell")
                    .filter_map(|n| parse_range(n.attribute("ref")?))
                    .collect()
            })
            .unwrap_or_default();

        // ウィンドウ枠の固定（分割しただけの `split` は、固定ではないので読まない）
        let freeze = xml::path(root, &["sheetViews", "sheetView", "pane"])
            .filter(|pane| pane.attribute("state").is_some_and(|s| s != "split"))
            .map(|pane| Freeze {
                rows: attr_u32(pane, "ySplit").unwrap_or(0),
                columns: attr_u32(pane, "xSplit").unwrap_or(0),
            })
            .filter(|freeze| freeze.rows > 0 || freeze.columns > 0);

        let tab_color = xml::path(root, &["sheetPr", "tabColor"]).and_then(parse_cell_color);

        let drawing = match child(root, "drawing").and_then(|d| d.attribute((NS_R, "id"))) {
            Some(id) => Relationships::read(package, part)?
                .by_id(id)
                .map(|r| r.target.clone()),
            None => None,
        };

        Ok(Self {
            default_col_width: format.and_then(|f| attr_f64(f, "defaultColWidth")),
            base_col_width: format
                .and_then(|f| attr_f64(f, "baseColWidth"))
                .unwrap_or(8.0),
            default_row_height: format
                .and_then(|f| attr_f64(f, "defaultRowHeight"))
                .unwrap_or(15.0),
            columns,
            row_heights,
            row_styles,
            cells,
            merges,
            freeze,
            tab_color,
            drawing,
        })
    }
}

fn parse_column(col: Node) -> Option<ColumnRange> {
    Some(ColumnRange {
        first: attr_u32(col, "min")?.checked_sub(1)?,
        last: attr_u32(col, "max")?.checked_sub(1)?,
        width: attr_f64(col, "width").unwrap_or(0.0),
        hidden: attr_bool(col, "hidden").unwrap_or(false),
        style: attr_u32(col, "style"),
    })
}

fn parse_value(c: Node, shared_strings: &[String]) -> Option<Value> {
    let v = || child(c, "v").and_then(|n| n.text());
    Some(match c.attribute("t").unwrap_or("n") {
        "s" => Value::Text(
            shared_strings
                .get(v()?.trim().parse::<usize>().ok()?)?
                .clone(),
        ),
        "inlineStr" => Value::Text(rich_text(child(c, "is")?)),
        "str" => Value::Text(v()?.to_owned()),
        "b" => Value::Bool(v()? == "1"),
        "e" => Value::Error(v()?.to_owned()),
        _ => Value::Number(v()?.trim().parse().ok()?),
    })
}

/// セルの数式。共有数式（`t="shared"` で式を持たないもの）は今のところ読まない。
fn parse_formula(c: Node) -> Option<String> {
    let f = child(c, "f")?;
    let text = xml::text_content(f);
    (!text.is_empty()).then_some(text)
}

/// `B3` → (2, 1)（0 始まりの行, 列）。
pub fn parse_cell_ref(reference: &str) -> Option<(u32, u32)> {
    let reference = reference.replace('$', "");
    let split = reference.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = reference.split_at(split);
    if letters.is_empty() {
        return None;
    }
    let col = letters.chars().try_fold(0u32, |acc, ch| {
        let d = ch.to_ascii_uppercase() as u32;
        (b'A' as u32..=b'Z' as u32)
            .contains(&d)
            .then(|| acc * 26 + (d - b'A' as u32 + 1))
    })?;
    let row: u32 = digits.parse().ok()?;
    Some((row.checked_sub(1)?, col - 1))
}

/// (2, 1) → `B3`（`parse_cell_ref` の逆）。
pub fn cell_ref(row: u32, col: u32) -> String {
    let mut letters = Vec::new();
    let mut n = col + 1;
    while n > 0 {
        let rest = (n - 1) % 26;
        letters.push(b'A' + rest as u8);
        n = (n - 1) / 26;
    }
    letters.reverse();
    format!("{}{}", String::from_utf8_lossy(&letters), row + 1)
}

/// `A1:C3` → 範囲。`A1` のような単一セルも受け付ける。
pub fn parse_range(reference: &str) -> Option<CellRange> {
    let (a, b) = reference.split_once(':').unwrap_or((reference, reference));
    let (r1, c1) = parse_cell_ref(a)?;
    let (r2, c2) = parse_cell_ref(b)?;
    Some(CellRange {
        first_row: r1.min(r2),
        first_col: c1.min(c2),
        last_row: r1.max(r2),
        last_col: c1.max(c2),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cell_reference_round_trip() {
        for (row, col, text) in [(0, 0, "A1"), (2, 1, "B3"), (9, 26, "AA10"), (0, 701, "ZZ1")] {
            assert_eq!(cell_ref(row, col), text);
            assert_eq!(parse_cell_ref(text), Some((row, col)));
        }
    }

    #[test]
    fn cell_references() {
        assert_eq!(parse_cell_ref("A1"), Some((0, 0)));
        assert_eq!(parse_cell_ref("$B$3"), Some((2, 1)));
        assert_eq!(parse_cell_ref("AA10"), Some((9, 26)));
        assert_eq!(parse_cell_ref("10"), None);
        assert_eq!(
            parse_range("B2:D5"),
            Some(CellRange {
                first_row: 1,
                first_col: 1,
                last_row: 4,
                last_col: 3
            })
        );
    }
}
