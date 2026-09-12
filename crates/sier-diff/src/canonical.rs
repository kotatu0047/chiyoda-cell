//! 正規化テキスト投影（計画書 §6.3）。
//!
//! セルの構造（結合・空白セル・列の位置）を落として、意味のある文字だけを 1 行のテキストにする。
//! これにより、セルを結合しただけの変更は Diff にほとんど出なくなる。
//!
//! **正規化の規約（暫定）:**
//! - 1 行 = シートの 1 行。値のある（空白でない）セルだけを、タブ区切りで左から並べる
//! - 結合されたセルは、左上のセルの値を 1 回だけ出す
//! - セル内の改行は `↵` に置き換える（行の構造を壊さないため）
//! - 日付・時刻の表示形式が付いた数値は、日付として書く
//! - 数式は、計算結果（xlsx に保存されている値）を使う

use std::collections::HashSet;

use sier_ooxml::styles::Stylesheet;
use sier_ooxml::worksheet::Value;
use sier_ooxml::{Package, Result, Workbook, Worksheet};

/// セル内改行の置き換え文字。
pub const NEWLINE_MARK: char = '↵';

#[derive(Debug, Clone, PartialEq)]
pub struct CanonicalSheet {
    pub name: String,
    pub lines: Vec<CanonicalLine>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CanonicalLine {
    /// もとの行番号（0 始まり）
    pub row: u32,
    /// タブ区切りの 1 行
    pub text: String,
    pub cells: Vec<CanonicalCell>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CanonicalCell {
    pub col: u32,
    pub text: String,
}

/// ブック全体を正規化テキストにする。
pub fn canonical_workbook(package: &Package) -> Result<Vec<CanonicalSheet>> {
    let workbook = Workbook::read(package)?;
    let mut sheets = Vec::with_capacity(workbook.sheets.len());
    for sheet_ref in &workbook.sheets {
        let sheet = Worksheet::read(package, sheet_ref, &workbook.shared_strings)?;
        sheets.push(CanonicalSheet {
            name: sheet_ref.name.clone(),
            lines: canonical_sheet(&sheet, &workbook.styles),
        });
    }
    Ok(sheets)
}

pub fn canonical_sheet(sheet: &Worksheet, styles: &Stylesheet) -> Vec<CanonicalLine> {
    // 結合範囲のうち、左上以外のセルは無視する
    let covered: HashSet<(u32, u32)> = sheet
        .merges
        .iter()
        .flat_map(|m| {
            (m.first_row..=m.last_row)
                .flat_map(move |r| (m.first_col..=m.last_col).map(move |c| (r, c)))
        })
        .filter(|(r, c)| {
            !sheet
                .merges
                .iter()
                .any(|m| m.first_row == *r && m.first_col == *c)
        })
        .collect();

    let mut lines: Vec<CanonicalLine> = Vec::new();
    for cell in &sheet.cells {
        if covered.contains(&(cell.row, cell.col)) {
            continue;
        }
        let Some(value) = &cell.value else { continue };
        let text = cell_text(value, cell.style, styles);
        if text.is_empty() {
            continue;
        }
        let line = match lines.last_mut() {
            Some(line) if line.row == cell.row => line,
            _ => {
                lines.push(CanonicalLine {
                    row: cell.row,
                    text: String::new(),
                    cells: Vec::new(),
                });
                lines.last_mut().expect("直前に追加した")
            }
        };
        if !line.cells.is_empty() {
            line.text.push('\t');
        }
        line.text.push_str(&text);
        line.cells.push(CanonicalCell {
            col: cell.col,
            text,
        });
    }
    lines
}

/// セルの値を、人が読む 1 つの文字列にする。
pub fn cell_text(value: &Value, style: u32, styles: &Stylesheet) -> String {
    match value {
        Value::Text(s) => normalize_text(s),
        Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        Value::Error(e) => e.clone(),
        Value::Number(n) => match date_format(style, styles) {
            Some(kind) => format_serial(*n, kind),
            None => format_number(*n),
        },
    }
}

fn normalize_text(text: &str) -> String {
    text.trim_end()
        .replace(['\r', '\n'], &NEWLINE_MARK.to_string())
}

fn format_number(n: f64) -> String {
    if n == n.trunc() && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DateKind {
    Date,
    Time,
    DateTime,
}

/// そのセルの表示形式が日付・時刻なら、どちらを含むかを返す。
fn date_format(style: u32, styles: &Stylesheet) -> Option<DateKind> {
    let xf = styles.cell_xfs.get(style as usize)?;
    let pattern = styles.number_format(xf.num_fmt_id)?;
    let cleaned = strip_literals(&pattern);
    let has_date = cleaned.contains(['y', 'd']) || cleaned.contains("m/") || cleaned.contains("/m");
    let has_time = cleaned.contains(['h', 's']);
    match (has_date, has_time) {
        (true, true) => Some(DateKind::DateTime),
        (true, false) => Some(DateKind::Date),
        (false, true) => Some(DateKind::Time),
        (false, false) => None,
    }
}

/// 表示形式から、引用符で囲まれた文字と `[...]` の部分を取り除く。
fn strip_literals(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut in_quote = false;
    let mut in_bracket = false;
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => in_quote = !in_quote,
            '[' if !in_quote => in_bracket = true,
            ']' if !in_quote => in_bracket = false,
            '\\' => {
                chars.next();
            }
            _ if !in_quote && !in_bracket => out.push(c.to_ascii_lowercase()),
            _ => {}
        }
    }
    out
}

/// Excel の日付の数値（1900 年 1 月 1 日 = 1）を文字列にする。
fn format_serial(serial: f64, kind: DateKind) -> String {
    let days = serial.floor() as i64;
    let seconds = ((serial - serial.floor()) * 86_400.0).round() as i64;
    let (h, mi, s) = (seconds / 3600 % 24, seconds / 60 % 60, seconds % 60);
    let (y, m, d) = civil_date(days);
    match kind {
        DateKind::Date => format!("{y:04}/{m:02}/{d:02}"),
        DateKind::Time => format!("{h:02}:{mi:02}:{s:02}"),
        DateKind::DateTime => format!("{y:04}/{m:02}/{d:02} {h:02}:{mi:02}"),
    }
}

/// Excel の日付の数値を年月日にする。1900 年 2 月 29 日という存在しない日（Excel の仕様）を補正する。
fn civil_date(serial_days: i64) -> (i64, i64, i64) {
    // 1970-01-01 は 25569。60 以下は、Excel が実在しない 1900 年 2 月 29 日を数えるぶんずれる
    let days_from_1970 = if serial_days > 59 {
        serial_days - 25_569
    } else {
        serial_days - 25_568
    };
    let z = days_from_1970 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_numbers() {
        assert_eq!(format_serial(1.0, DateKind::Date), "1900/01/01");
        assert_eq!(format_serial(46_023.0, DateKind::Date), "2026/01/01");
        assert_eq!(format_serial(25_569.0, DateKind::Date), "1970/01/01");
        assert_eq!(
            format_serial(46_023.5, DateKind::DateTime),
            "2026/01/01 12:00"
        );
        assert_eq!(format_number(1234.0), "1234");
        assert_eq!(format_number(0.25), "0.25");
    }

    #[test]
    fn date_patterns_are_detected() {
        assert_eq!(strip_literals(r#"yyyy"年"m"月""#), "yyyym");
        assert_eq!(strip_literals("[Red]#,##0"), "#,##0");
    }

    #[test]
    fn newlines_become_a_mark() {
        assert_eq!(normalize_text("1 行目\n2 行目  "), "1 行目↵2 行目");
    }
}
