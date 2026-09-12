//! シートの設定の編集（セルの結合、行の高さ、列の幅）。
//!
//! ここも保持型で、変える部分の XML だけを書き換える。

use std::collections::BTreeMap;

use roxmltree::Node;
use serde::{Deserialize, Serialize};

use crate::references::Axis;
use crate::units::{max_digit_width, px_to_pt, px_to_width};
use crate::worksheet::{CellRange, cell_ref, parse_range};
use crate::xml::{self, attr_u32, child, children};
use crate::{Error, Package, Result, Workbook};

/// シートの設定への 1 つの指示。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SheetEdit {
    /// セルを結合する
    Merge {
        sheet: String,
        /// `A1:C3`
        range: String,
    },
    /// 結合を解除する
    Unmerge { sheet: String, range: String },
    /// 行の高さ・列の幅（px）。`None` は既定に戻す
    Resize {
        sheet: String,
        axis: Axis,
        /// 0 始まり
        index: u32,
        size: Option<f64>,
    },
}

impl SheetEdit {
    fn sheet(&self) -> &str {
        match self {
            SheetEdit::Merge { sheet, .. }
            | SheetEdit::Unmerge { sheet, .. }
            | SheetEdit::Resize { sheet, .. } => sheet,
        }
    }
}

/// シートの設定の変更を反映する。戻り値は変更の数。
pub fn apply_sheet_edits(package: &mut Package, edits: &[SheetEdit]) -> Result<usize> {
    if edits.is_empty() {
        return Ok(0);
    }
    let workbook = Workbook::read(package)?;
    let digit_width = max_digit_width(&workbook.default_font);

    let mut by_sheet: BTreeMap<&str, Vec<&SheetEdit>> = BTreeMap::new();
    for edit in edits {
        by_sheet.entry(edit.sheet()).or_default().push(edit);
    }

    let mut changed = 0;
    for (name, edits) in by_sheet {
        let sheet = workbook
            .sheets
            .iter()
            .find(|s| s.name == name)
            .ok_or_else(|| Error::Malformed {
                part: workbook.part.clone(),
                message: format!("シート {name} がありません"),
            })?;
        // 1 つずつ反映する（前の変更を見てから次を決めるものがあるため）
        for edit in edits {
            let text = xml::read_text(package, &sheet.part)?;
            let updated = apply_one(&sheet.part, &text, edit, digit_width)?;
            package.set_part(&sheet.part, updated.into_bytes());
            changed += 1;
        }
    }
    Ok(changed)
}

fn apply_one(part: &str, text: &str, edit: &SheetEdit, digit_width: f64) -> Result<String> {
    match edit {
        SheetEdit::Merge { range, .. } => merge(part, text, range),
        SheetEdit::Unmerge { range, .. } => unmerge(part, text, range),
        SheetEdit::Resize {
            axis, index, size, ..
        } => match axis {
            Axis::Row => resize_row(part, text, *index, *size),
            Axis::Column => resize_column(part, text, *index, *size, digit_width),
        },
    }
}

/// 結合を足す。
fn merge(part: &str, text: &str, range: &str) -> Result<String> {
    let document = xml::parse(part, text)?;
    let root = document.root_element();
    let normalized = normalize_range(range)?;
    let entry = format!(r#"<mergeCell ref="{normalized}"/>"#);

    let Some(merges) = child(root, "mergeCells") else {
        // まだ 1 つも無いので、正しい位置に作る
        let list = format!(r#"<mergeCells count="1">{entry}</mergeCells>"#);
        let at = insert_position(root, text, MERGE_CELLS_FOLLOWERS);
        let mut out = text.to_owned();
        out.insert_str(at, &list);
        return Ok(out);
    };

    if children(merges, "mergeCell").any(|m| m.attribute("ref") == Some(normalized.as_str())) {
        return Ok(text.to_owned()); // 既に結合されている
    }

    let count = attr_u32(merges, "count").unwrap_or(0) + 1;
    let mut out = text.to_owned();
    // 閉じタグの直前に足してから、個数を直す
    let close = merges.range().end - "</mergeCells>".len();
    out.insert_str(close, &entry);
    Ok(set_count(&out, merges, count))
}

/// 結合を外す。
fn unmerge(part: &str, text: &str, range: &str) -> Result<String> {
    let document = xml::parse(part, text)?;
    let root = document.root_element();
    let normalized = normalize_range(range)?;
    let Some(merges) = child(root, "mergeCells") else {
        return Ok(text.to_owned());
    };

    let target =
        children(merges, "mergeCell").find(|m| m.attribute("ref") == Some(normalized.as_str()));
    let Some(target) = target else {
        return Ok(text.to_owned());
    };

    let count = attr_u32(merges, "count").unwrap_or(1).saturating_sub(1);
    let mut out = text.to_owned();
    if count == 0 {
        // 最後の 1 つなら、入れ物ごと消す
        out.replace_range(merges.range(), "");
        return Ok(out);
    }
    out.replace_range(target.range(), "");
    Ok(set_count(&out, merges, count))
}

fn resize_row(part: &str, text: &str, index: u32, size: Option<f64>) -> Result<String> {
    let document = xml::parse(part, text)?;
    let root = document.root_element();
    let data = child(root, "sheetData").ok_or_else(|| Error::Malformed {
        part: part.to_owned(),
        message: "sheetData がありません".into(),
    })?;

    let attributes = match size {
        Some(px) => format!(r#" ht="{}" customHeight="1""#, round(px_to_pt(px))),
        None => String::new(),
    };

    let row = children(data, "row").find(|r| attr_u32(*r, "r") == Some(index + 1));
    let mut out = text.to_owned();
    match row {
        Some(row) => {
            // 開始タグを作り直す（中身はそのまま）
            let start = row.range().start;
            let open_end = text[start..]
                .find('>')
                .map(|i| start + i + 1)
                .unwrap_or(row.range().end);
            let others: String = row
                .attributes()
                .filter(|a| !matches!(a.name(), "ht" | "customHeight"))
                .map(|a| format!(r#" {}="{}""#, a.name(), escape(a.value())))
                .collect();
            let empty = row.children().next().is_none();
            let tag = format!("<row{others}{attributes}{}>", if empty { "/" } else { "" });
            out.replace_range(start..open_end, &tag);
        }
        None => {
            let new_row = format!(r#"<row r="{}"{attributes}/>"#, index + 1);
            let next =
                children(data, "row").find(|r| attr_u32(*r, "r").is_some_and(|r| r > index + 1));
            let at = match next {
                Some(next) => next.range().start,
                None => data.range().end - "</sheetData>".len(),
            };
            // 中身の無い `<sheetData/>` のときは作り直す
            if data.children().next().is_none() {
                out.replace_range(data.range(), &format!("<sheetData>{new_row}</sheetData>"));
            } else {
                out.insert_str(at, &new_row);
            }
        }
    }
    Ok(out)
}

fn resize_column(
    part: &str,
    text: &str,
    index: u32,
    size: Option<f64>,
    digit_width: f64,
) -> Result<String> {
    let document = xml::parse(part, text)?;
    let root = document.root_element();
    let number = index + 1;

    let entry = match size {
        Some(px) => format!(
            r#"<col min="{number}" max="{number}" width="{}" customWidth="1"/>"#,
            round(px_to_width(px, digit_width))
        ),
        None => String::new(),
    };

    let Some(cols) = child(root, "cols") else {
        if entry.is_empty() {
            return Ok(text.to_owned());
        }
        let list = format!("<cols>{entry}</cols>");
        // cols は sheetData の直前に置く
        let at = child(root, "sheetData").map_or_else(
            || insert_position(root, text, MERGE_CELLS_FOLLOWERS),
            |data| data.range().start,
        );
        let mut out = text.to_owned();
        out.insert_str(at, &list);
        return Ok(out);
    };

    // その列だけを取り出すため、重なっている指定を分割する
    let mut out = text.to_owned();
    let mut replacements: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    let mut placed = false;
    for col in children(cols, "col") {
        let (Some(min), Some(max)) = (attr_u32(col, "min"), attr_u32(col, "max")) else {
            continue;
        };
        if number < min || number > max {
            continue;
        }
        let mut pieces = String::new();
        if min < number {
            pieces.push_str(&with_range(col, min, number - 1));
        }
        pieces.push_str(&entry);
        placed = true;
        if max > number {
            pieces.push_str(&with_range(col, number + 1, max));
        }
        replacements.push((col.range(), pieces));
    }

    if !placed && !entry.is_empty() {
        // どの指定にも入っていないので、列番号の順に差し込む
        let next = children(cols, "col").find(|c| attr_u32(*c, "min").is_some_and(|m| m > number));
        let at = next.map_or(cols.range().end - "</cols>".len(), |c| c.range().start);
        replacements.push((at..at, entry));
    }

    replacements.sort_by_key(|(range, _)| range.start);
    for (range, replacement) in replacements.into_iter().rev() {
        out.replace_range(range, &replacement);
    }
    Ok(out)
}

/// もとの `<col>` の設定を保ったまま、範囲だけ変えたもの。
fn with_range(col: Node, min: u32, max: u32) -> String {
    let attributes: String = col
        .attributes()
        .filter(|a| !matches!(a.name(), "min" | "max"))
        .map(|a| format!(r#" {}="{}""#, a.name(), escape(a.value())))
        .collect();
    format!(r#"<col min="{min}" max="{max}"{attributes}/>"#)
}

/// `mergeCells` より後ろに来る要素（この直前に差し込む）。
const MERGE_CELLS_FOLLOWERS: &[&str] = &[
    "phoneticPr",
    "conditionalFormatting",
    "dataValidations",
    "hyperlinks",
    "printOptions",
    "pageMargins",
    "pageSetup",
    "headerFooter",
    "rowBreaks",
    "colBreaks",
    "customProperties",
    "cellWatches",
    "ignoredErrors",
    "drawing",
    "legacyDrawing",
    "tableParts",
    "extLst",
];

/// XML の決まった並び順を守って差し込める位置を探す。
fn insert_position(root: Node, text: &str, followers: &[&str]) -> usize {
    for name in followers {
        if let Some(node) = child(root, name) {
            return node.range().start;
        }
    }
    text.rfind("</worksheet>").unwrap_or(text.len())
}

/// `<mergeCells count="3">` の個数を書き換える。
fn set_count(text: &str, node: Node, count: u32) -> String {
    let Some(attribute) = node.attributes().find(|a| a.name() == "count") else {
        return text.to_owned();
    };
    let mut out = text.to_owned();
    out.replace_range(attribute.range(), &format!(r#"count="{count}""#));
    out
}

/// `A1:C3` の形にそろえる（単一セルも `A1:A1` にする）。
fn normalize_range(range: &str) -> Result<String> {
    let CellRange {
        first_row,
        first_col,
        last_row,
        last_col,
    } = parse_range(range).ok_or_else(|| Error::Malformed {
        part: "range".to_owned(),
        message: format!("範囲として読めません: {range}"),
    })?;
    Ok(format!(
        "{}:{}",
        cell_ref(first_row, first_col),
        cell_ref(last_row, last_col)
    ))
}

/// 小数点以下を程よく丸める（XML を読みやすくするため）。
fn round(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
