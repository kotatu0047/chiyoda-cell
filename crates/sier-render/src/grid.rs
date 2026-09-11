//! シートの列幅・行高をピクセルに直し、セル位置とピクセル位置を相互に変換する。
//!
//! Excel の列幅は「既定フォントの数字 1 文字の幅（最大数字幅）」を単位にしているので、
//! ピクセルへの換算には既定フォントが必要になる。

use std::collections::BTreeMap;

use sier_ooxml::Worksheet;
use sier_ooxml::drawing::{CellPoint, EMU_PER_PX};
use sier_ooxml::workbook::Font;

#[derive(Debug, Clone)]
pub struct SheetGrid {
    pub default_col_width: f64,
    pub default_row_height: f64,
    /// 既定と違う幅の列（0 始まり → px）
    pub col_widths: BTreeMap<u32, f64>,
    /// 既定と違う高さの行（0 始まり → px）
    pub row_heights: BTreeMap<u32, f64>,
}

impl SheetGrid {
    pub fn new(sheet: &Worksheet, font: &Font) -> Self {
        let mdw = max_digit_width(font);
        let default_col_width = match sheet.default_col_width {
            Some(w) => width_to_px(w, mdw),
            // 指定が無いときの Excel の標準の列幅は 8.43 文字（+ 余白 5px）
            None => (8.43 * mdw).round() + 5.0,
        };
        let mut col_widths = BTreeMap::new();
        for range in &sheet.columns {
            let px = if range.hidden {
                0.0
            } else {
                width_to_px(range.width, mdw)
            };
            // 最終列まで指定された範囲（max=16384）は既定幅として扱う
            if range.last >= 16_383 && range.first == 0 {
                continue;
            }
            for col in range.first..=range.last.min(range.first + 16_383) {
                col_widths.insert(col, px);
            }
        }
        let row_heights = sheet
            .row_heights
            .iter()
            .map(|&(row, pt)| (row, pt_to_px(pt)))
            .collect();

        Self {
            default_col_width,
            default_row_height: pt_to_px(sheet.default_row_height),
            col_widths,
            row_heights,
        }
    }

    pub fn col_width(&self, col: u32) -> f64 {
        self.col_widths
            .get(&col)
            .copied()
            .unwrap_or(self.default_col_width)
    }

    pub fn row_height(&self, row: u32) -> f64 {
        self.row_heights
            .get(&row)
            .copied()
            .unwrap_or(self.default_row_height)
    }

    /// 列の左端の x 座標（px）。
    pub fn col_left(&self, col: u32) -> f64 {
        let custom: f64 = self.col_widths.range(..col).map(|(_, w)| w).sum();
        let custom_count = self.col_widths.range(..col).count() as f64;
        custom + (f64::from(col) - custom_count) * self.default_col_width
    }

    /// 行の上端の y 座標（px）。
    pub fn row_top(&self, row: u32) -> f64 {
        let custom: f64 = self.row_heights.range(..row).map(|(_, h)| h).sum();
        let custom_count = self.row_heights.range(..row).count() as f64;
        custom + (f64::from(row) - custom_count) * self.default_row_height
    }

    /// セル位置（＋ずれ）をシート上のピクセル座標にする。
    pub fn point(&self, p: CellPoint) -> (f64, f64) {
        (
            self.col_left(p.col) + p.col_off as f64 / EMU_PER_PX,
            self.row_top(p.row) + p.row_off as f64 / EMU_PER_PX,
        )
    }

    /// x 座標（px）を、列番号とその列の左端からのずれ（px）にする。
    pub fn locate_x(&self, x: f64) -> (u32, f64) {
        locate(x.max(0.0), |i| self.col_width(i))
    }

    /// y 座標（px）を、行番号とその行の上端からのずれ（px）にする。
    pub fn locate_y(&self, y: f64) -> (u32, f64) {
        locate(y.max(0.0), |i| self.row_height(i))
    }
}

fn locate(mut pos: f64, size: impl Fn(u32) -> f64) -> (u32, f64) {
    let mut index = 0;
    loop {
        let s = size(index);
        if pos < s || index >= 1_048_575 {
            return (index, pos);
        }
        pos -= s;
        index += 1;
    }
}

/// 既定フォントの最大数字幅（px）。実際の字形を測れないので、代表的なフォントの値で近似する。
fn max_digit_width(font: &Font) -> f64 {
    let japanese = !font.name.is_ascii()
        || ["Yu Gothic", "Meiryo", "MS PGothic", "MS Gothic"]
            .iter()
            .any(|n| font.name.contains(n));
    let at_11pt = if japanese { 8.0 } else { 7.0 };
    (at_11pt * font.size / 11.0).round().max(5.0)
}

/// ファイル上の列幅（文字数単位）をピクセルにする（ECMA-376 の換算式）。
fn width_to_px(width: f64, mdw: f64) -> f64 {
    ((256.0 * width + (128.0 / mdw).trunc()) / 256.0 * mdw).trunc()
}

fn pt_to_px(pt: f64) -> f64 {
    (pt * 96.0 / 72.0).round()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_width_conversion() {
        // Calibri 11pt の標準列幅（ファイル上は 9.140625）は 64px
        assert_eq!(width_to_px(9.140625, 7.0), 64.0);
        let calibri = Font {
            name: "Calibri".into(),
            size: 11.0,
        };
        let yu = Font {
            name: "游ゴシック".into(),
            size: 11.0,
        };
        assert_eq!(max_digit_width(&calibri), 7.0);
        assert_eq!(max_digit_width(&yu), 8.0);
    }

    #[test]
    fn locate_inverts_left() {
        let mut grid = SheetGrid {
            default_col_width: 64.0,
            default_row_height: 20.0,
            col_widths: BTreeMap::new(),
            row_heights: BTreeMap::new(),
        };
        grid.col_widths.insert(1, 10.0);
        assert_eq!(grid.col_left(3), 64.0 + 10.0 + 64.0);
        assert_eq!(grid.locate_x(64.0 + 10.0 + 5.0), (2, 5.0));
        assert_eq!(grid.locate_y(45.0), (2, 5.0));
    }
}
