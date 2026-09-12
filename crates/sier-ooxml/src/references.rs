//! 行や列を入れたり消したりしたときの、参照のずらし方。
//!
//! `B5` のようなセル参照、`A1:C3` のような範囲、数式の中の参照をまとめて面倒を見る。
//! 消えた行や列を指していた参照は `#REF!` になる（Excel と同じ）。

use serde::{Deserialize, Serialize};

use crate::worksheet::{cell_ref, parse_cell_ref};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    Row,
    Column,
}

/// 行や列の増減。`at` は 0 始まりの位置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shift {
    pub axis: Axis,
    pub at: u32,
    pub count: u32,
    /// `true` なら挿入、`false` なら削除
    pub insert: bool,
}

impl Shift {
    pub fn insert_rows(at: u32, count: u32) -> Self {
        Self {
            axis: Axis::Row,
            at,
            count,
            insert: true,
        }
    }

    pub fn delete_rows(at: u32, count: u32) -> Self {
        Self {
            axis: Axis::Row,
            at,
            count,
            insert: false,
        }
    }

    pub fn insert_columns(at: u32, count: u32) -> Self {
        Self {
            axis: Axis::Column,
            at,
            count,
            insert: true,
        }
    }

    pub fn delete_columns(at: u32, count: u32) -> Self {
        Self {
            axis: Axis::Column,
            at,
            count,
            insert: false,
        }
    }

    /// ずらした後の位置。消えた場合は `None`。
    pub fn index(&self, index: u32) -> Option<u32> {
        if self.insert {
            return Some(if index >= self.at {
                index + self.count
            } else {
                index
            });
        }
        if index < self.at {
            Some(index)
        } else if index < self.at + self.count {
            None
        } else {
            Some(index - self.count)
        }
    }

    /// 範囲の端をずらす。削除で消えた端は、範囲を縮めるために境目に寄せる。
    fn edge(&self, index: u32, upper: bool) -> Option<u32> {
        if let Some(moved) = self.index(index) {
            return Some(moved);
        }
        // 消えた行・列を端にしていた範囲は、残っている側に詰める
        if upper {
            self.at.checked_sub(1)
        } else {
            Some(self.at)
        }
    }

    fn applies_to(&self, axis: Axis) -> bool {
        self.axis == axis
    }
}

/// `B5` や `$B$5` をずらす。行や列ごと消えた場合は `None`。
pub fn shift_cell_ref(reference: &str, shift: &Shift) -> Option<String> {
    let parsed = CellRef::parse(reference)?;
    parsed.shifted(shift).map(CellRef::text)
}

/// `A1:C3` や `B2` をずらす。範囲全体が消えた場合は `None`。
pub fn shift_range_ref(range: &str, shift: &Shift) -> Option<String> {
    let Some((start, end)) = range.split_once(':') else {
        return shift_cell_ref(range, shift);
    };
    let (start, end) = (CellRef::parse(start)?, CellRef::parse(end)?);

    // 範囲がすっかり消えたかどうか
    if !shift.insert {
        let (low, high) = match shift.axis {
            Axis::Row => (start.row, end.row),
            Axis::Column => (start.col, end.col),
        };
        if low >= shift.at && high < shift.at + shift.count {
            return None;
        }
    }

    let start = start.shifted_edge(shift, false)?;
    let end = end.shifted_edge(shift, true)?;
    Some(format!("{}:{}", start.text(), end.text()))
}

/// `A1:C3 E5` のような、空白区切りの複数範囲。
pub fn shift_sqref(sqref: &str, shift: &Shift) -> String {
    sqref
        .split_whitespace()
        .filter_map(|range| shift_range_ref(range, shift))
        .collect::<Vec<_>>()
        .join(" ")
}

/// 数式の中の参照をずらす。
///
/// `target_sheet` は行や列を増減したシート。`formula_sheet` はその数式が書かれているシート。
/// 別のシートを指している参照（`他!A1`）は、そのシートが対象のときだけずらす。
pub fn shift_formula(
    formula: &str,
    shift: &Shift,
    target_sheet: &str,
    formula_sheet: &str,
) -> String {
    let chars: Vec<char> = formula.chars().collect();
    let mut out = String::with_capacity(formula.len());
    let mut i = 0;

    while i < chars.len() {
        // 文字列リテラルはそのまま
        if chars[i] == '"' {
            out.push('"');
            i += 1;
            while i < chars.len() {
                out.push(chars[i]);
                let done = chars[i] == '"';
                i += 1;
                if done {
                    break;
                }
            }
            continue;
        }

        // シート名（`'名前'!` か `名前!`）を読む
        if let Some((sheet, length)) = read_sheet_prefix(&chars, i) {
            out.push_str(&chars[i..i + length].iter().collect::<String>());
            i += length;
            let qualified_target = sheet == target_sheet;
            i += copy_reference(&chars, i, &mut out, shift, qualified_target);
            continue;
        }

        // シート名の付かない参照
        if let Some(length) = reference_length(&chars, i) {
            let same_sheet = target_sheet == formula_sheet;
            i += copy_reference(&chars, i, &mut out, shift, same_sheet);
            let _ = length;
            continue;
        }

        out.push(chars[i]);
        i += 1;
    }
    out
}

/// 数式の中のシート名を置き換える（シート名を変えたとき用）。
pub fn rename_sheet_in_formula(formula: &str, old: &str, new: &str) -> String {
    let chars: Vec<char> = formula.chars().collect();
    let mut out = String::with_capacity(formula.len());
    let mut i = 0;

    while i < chars.len() {
        // 文字列リテラルはそのまま
        if chars[i] == '"' {
            out.push('"');
            i += 1;
            while i < chars.len() {
                out.push(chars[i]);
                let done = chars[i] == '"';
                i += 1;
                if done {
                    break;
                }
            }
            continue;
        }

        if let Some((sheet, length)) = read_sheet_prefix(&chars, i) {
            if sheet == old {
                out.push_str(&quote_sheet_name(new));
                out.push('!');
            } else {
                out.push_str(&chars[i..i + length].iter().collect::<String>());
            }
            i += length;
            continue;
        }

        out.push(chars[i]);
        i += 1;
    }
    out
}

/// 数式の中で使えるシート名（空白や記号があれば `'` で囲む）。
pub fn quote_sheet_name(name: &str) -> String {
    let plain = !name.is_empty()
        && !name.chars().next().is_some_and(|c| c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '.');
    if plain {
        name.to_owned()
    } else {
        format!("'{}'", name.replace('\'', "''"))
    }
}

/// 参照を 1 つ書き出して、進んだ文字数を返す。
fn copy_reference(
    chars: &[char],
    start: usize,
    out: &mut String,
    shift: &Shift,
    shift_it: bool,
) -> usize {
    let Some(length) = reference_length(chars, start) else {
        return 0;
    };
    let text: String = chars[start..start + length].iter().collect();
    if !shift_it {
        out.push_str(&text);
        return length;
    }
    match shift_range_ref(&text, shift) {
        Some(shifted) => out.push_str(&shifted),
        None => out.push_str("#REF!"),
    }
    length
}

/// `'名前'!` や `名前!` の長さと、その名前。
fn read_sheet_prefix(chars: &[char], start: usize) -> Option<(String, usize)> {
    if chars.get(start) == Some(&'\'') {
        let mut i = start + 1;
        let mut name = String::new();
        while i < chars.len() {
            if chars[i] == '\'' {
                // '' はシート名の中の ' を表す
                if chars.get(i + 1) == Some(&'\'') {
                    name.push('\'');
                    i += 2;
                    continue;
                }
                break;
            }
            name.push(chars[i]);
            i += 1;
        }
        if chars.get(i) == Some(&'\'') && chars.get(i + 1) == Some(&'!') {
            return Some((name, i + 2 - start));
        }
        return None;
    }

    // 引用符なしのシート名（英数字・かな漢字・`_`）
    let mut i = start;
    let mut name = String::new();
    while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
        name.push(chars[i]);
        i += 1;
    }
    if !name.is_empty() && chars.get(i) == Some(&'!') {
        // `A1!` のようにセル参照に見えるものは、シート名ではない
        return Some((name, i + 1 - start));
    }
    None
}

/// その位置から始まる参照（`B5` や `A1:C3`）の長さ。
fn reference_length(chars: &[char], start: usize) -> Option<usize> {
    // 直前が英数字なら、関数名などの途中
    if start > 0 && (chars[start - 1].is_alphanumeric() || chars[start - 1] == '_') {
        return None;
    }
    let first = single_reference_length(chars, start)?;
    let mut length = first;
    if chars.get(start + length) == Some(&':')
        && let Some(second) = single_reference_length(chars, start + length + 1)
    {
        length += 1 + second;
    }
    // 参照の直後が `(` なら関数名（`LOG10(` など）
    if chars.get(start + length) == Some(&'(') {
        return None;
    }
    Some(length)
}

fn single_reference_length(chars: &[char], start: usize) -> Option<usize> {
    let mut i = start;
    if chars.get(i) == Some(&'$') {
        i += 1;
    }
    let letters_start = i;
    while i < chars.len() && chars[i].is_ascii_alphabetic() && i - letters_start < 3 {
        i += 1;
    }
    if i == letters_start {
        return None;
    }
    if chars.get(i) == Some(&'$') {
        i += 1;
    }
    let digits_start = i;
    while i < chars.len() && chars[i].is_ascii_digit() {
        i += 1;
    }
    if i == digits_start {
        return None;
    }
    // 後ろに英数字が続くなら参照ではない（`A1B` など）
    if chars
        .get(i)
        .is_some_and(|c| c.is_alphanumeric() || *c == '_')
    {
        return None;
    }
    Some(i - start)
}

/// `$B$5` のようなセル参照。
#[derive(Debug, Clone, Copy)]
struct CellRef {
    row: u32,
    col: u32,
    absolute_col: bool,
    absolute_row: bool,
}

impl CellRef {
    fn parse(text: &str) -> Option<Self> {
        let absolute_col = text.starts_with('$');
        let rest = text.trim_start_matches('$');
        let split = rest.find(|c: char| c.is_ascii_digit() || c == '$')?;
        let absolute_row = rest[split..].starts_with('$');
        let (row, col) = parse_cell_ref(text)?;
        Some(Self {
            row,
            col,
            absolute_col,
            absolute_row,
        })
    }

    fn shifted(mut self, shift: &Shift) -> Option<Self> {
        match shift.axis {
            Axis::Row => self.row = shift.index(self.row)?,
            Axis::Column => self.col = shift.index(self.col)?,
        }
        Some(self)
    }

    /// 範囲の端としてずらす（消えた端は範囲を縮める）。
    fn shifted_edge(mut self, shift: &Shift, upper: bool) -> Option<Self> {
        if !shift.applies_to(shift.axis) {
            return Some(self);
        }
        match shift.axis {
            Axis::Row => self.row = shift.edge(self.row, upper)?,
            Axis::Column => self.col = shift.edge(self.col, upper)?,
        }
        Some(self)
    }

    fn text(self) -> String {
        let plain = cell_ref(self.row, self.col);
        let split = plain
            .find(|c: char| c.is_ascii_digit())
            .unwrap_or(plain.len());
        format!(
            "{}{}{}{}",
            if self.absolute_col { "$" } else { "" },
            &plain[..split],
            if self.absolute_row { "$" } else { "" },
            &plain[split..]
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inserting_rows_moves_references_below() {
        let shift = Shift::insert_rows(2, 1); // 3 行目に 1 行挿入
        assert_eq!(shift_cell_ref("B2", &shift).as_deref(), Some("B2"));
        assert_eq!(shift_cell_ref("B3", &shift).as_deref(), Some("B4"));
        assert_eq!(shift_cell_ref("$B$10", &shift).as_deref(), Some("$B$11"));
        assert_eq!(shift_range_ref("A1:C5", &shift).as_deref(), Some("A1:C6"));
    }

    #[test]
    fn deleting_rows_removes_or_moves_references() {
        let shift = Shift::delete_rows(2, 2); // 3〜4 行目を削除
        assert_eq!(shift_cell_ref("B2", &shift).as_deref(), Some("B2"));
        assert_eq!(shift_cell_ref("B3", &shift), None);
        assert_eq!(shift_cell_ref("B5", &shift).as_deref(), Some("B3"));
        // 範囲は縮む
        assert_eq!(shift_range_ref("A1:C5", &shift).as_deref(), Some("A1:C3"));
        // まるごと消えた範囲
        assert_eq!(shift_range_ref("A3:C4", &shift), None);
    }

    #[test]
    fn columns_work_the_same_way() {
        let shift = Shift::insert_columns(1, 2); // B 列に 2 列挿入
        assert_eq!(shift_cell_ref("A1", &shift).as_deref(), Some("A1"));
        assert_eq!(shift_cell_ref("B1", &shift).as_deref(), Some("D1"));
        assert_eq!(shift_sqref("A1:B2 D5", &shift), "A1:D2 F5");
    }

    #[test]
    fn formulas_are_rewritten() {
        let shift = Shift::insert_rows(2, 1);
        assert_eq!(shift_formula("SUM(A1:A5)", &shift, "S", "S"), "SUM(A1:A6)");
        assert_eq!(shift_formula("A3+B10*2", &shift, "S", "S"), "A4+B11*2");
        // 文字列の中はそのまま
        assert_eq!(
            shift_formula(r#"IF(A3>0,"A3 は正","")"#, &shift, "S", "S"),
            r#"IF(A4>0,"A3 は正","")"#
        );
        // 関数名は参照ではない
        assert_eq!(shift_formula("LOG10(A3)", &shift, "S", "S"), "LOG10(A4)");
    }

    #[test]
    fn references_to_other_sheets() {
        let shift = Shift::insert_rows(2, 1);
        // 対象のシートを指す参照だけずれる
        assert_eq!(
            shift_formula("計算!A3+他!A3", &shift, "計算", "表紙"),
            "計算!A4+他!A3"
        );
        assert_eq!(
            shift_formula("'名前 付き'!A3", &shift, "名前 付き", "表紙"),
            "'名前 付き'!A4"
        );
        // 数式があるシート自身への参照（シート名なし）は、そのシートが対象のときだけ
        assert_eq!(shift_formula("A3", &shift, "計算", "表紙"), "A3");
        assert_eq!(shift_formula("A3", &shift, "表紙", "表紙"), "A4");
    }

    #[test]
    fn sheet_names_can_be_renamed() {
        assert_eq!(
            rename_sheet_in_formula("計算!A3+他!A3", "計算", "新計算"),
            "新計算!A3+他!A3"
        );
        // 空白のある名前は引用符で囲む
        assert_eq!(
            rename_sheet_in_formula("計算!A3", "計算", "新 計算"),
            "'新 計算'!A3"
        );
        assert_eq!(
            rename_sheet_in_formula("'古い 名前'!A3*2", "古い 名前", "新名"),
            "新名!A3*2"
        );
        // 文字列の中はそのまま
        assert_eq!(
            rename_sheet_in_formula(r#"IF(A1>0,"計算!A3","")"#, "計算", "新"),
            r#"IF(A1>0,"計算!A3","")"#
        );
    }

    #[test]
    fn deleted_references_become_ref_error() {
        let shift = Shift::delete_rows(2, 1);
        assert_eq!(shift_formula("A3*2", &shift, "S", "S"), "#REF!*2");
    }
}
