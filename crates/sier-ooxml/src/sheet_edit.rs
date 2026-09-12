//! シートの設定の編集（セルの結合、行の高さ・列の幅、非表示、ウィンドウ枠の固定、見出しの色）。
//!
//! ここも保持型で、変える部分の XML だけを書き換える。

use std::collections::BTreeMap;

use roxmltree::Node;
use serde::{Deserialize, Serialize};

use crate::references::Axis;
use crate::units::{max_digit_width, px_to_pt, px_to_width};
use crate::worksheet::{CellRange, cell_ref, parse_range};
use crate::xml::{self, attr_u32, child, children, escape, insert_first_child, rewrite_attributes};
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
    /// 行・列の非表示（`hidden` が false なら再表示）
    Hide {
        sheet: String,
        axis: Axis,
        index: u32,
        hidden: bool,
    },
    /// ウィンドウ枠の固定。固定する行数・列数で、どちらも 0 なら解除
    Freeze {
        sheet: String,
        rows: u32,
        columns: u32,
    },
    /// シート見出しの色（`#rrggbb`、`None` で色なし）
    TabColor {
        sheet: String,
        color: Option<String>,
    },
}

impl SheetEdit {
    fn sheet(&self) -> &str {
        match self {
            SheetEdit::Merge { sheet, .. }
            | SheetEdit::Unmerge { sheet, .. }
            | SheetEdit::Resize { sheet, .. }
            | SheetEdit::Hide { sheet, .. }
            | SheetEdit::Freeze { sheet, .. }
            | SheetEdit::TabColor { sheet, .. } => sheet,
        }
    }
}

/// 属性の書き換え指示（`None` は消す）。
type Updates<'a> = &'a [(&'a str, Option<String>)];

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
            Axis::Row => {
                let height = size.map(|px| round(px_to_pt(px)).to_string());
                let custom = height.as_ref().map(|_| "1".to_owned());
                update_row(
                    part,
                    text,
                    *index,
                    &[("ht", height), ("customHeight", custom)],
                )
            }
            Axis::Column => {
                let width = size.map(|px| round(px_to_width(px, digit_width)).to_string());
                let custom = width.as_ref().map(|_| "1".to_owned());
                update_column(
                    part,
                    text,
                    *index,
                    &[("width", width), ("customWidth", custom)],
                )
            }
        },
        SheetEdit::Hide {
            axis,
            index,
            hidden,
            ..
        } => {
            let value = hidden.then(|| "1".to_owned());
            match axis {
                Axis::Row => update_row(part, text, *index, &[("hidden", value)]),
                Axis::Column => update_column(part, text, *index, &[("hidden", value)]),
            }
        }
        SheetEdit::Freeze { rows, columns, .. } => freeze(part, text, *rows, *columns),
        SheetEdit::TabColor { color, .. } => tab_color(part, text, color.as_deref()),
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
        let at = insert_position(root, text, "mergeCells");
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

/// 1 つの行の属性を書き換える（無ければ作る）。
fn update_row(part: &str, text: &str, index: u32, updates: Updates) -> Result<String> {
    let document = xml::parse(part, text)?;
    let root = document.root_element();
    let data = child(root, "sheetData").ok_or_else(|| Error::Malformed {
        part: part.to_owned(),
        message: "sheetData がありません".into(),
    })?;

    if let Some(row) = children(data, "row").find(|r| attr_u32(*r, "r") == Some(index + 1)) {
        return Ok(rewrite_attributes(text, row, updates));
    }

    let attributes = added_attributes(updates);
    if attributes.is_empty() {
        return Ok(text.to_owned()); // 消すだけなら、行が無い時点で済んでいる
    }
    let new_row = format!(r#"<row r="{}"{attributes}/>"#, index + 1);

    let mut out = text.to_owned();
    if data.children().next().is_none() {
        // 中身の無い `<sheetData/>` のときは作り直す
        out.replace_range(data.range(), &format!("<sheetData>{new_row}</sheetData>"));
        return Ok(out);
    }
    let next = children(data, "row").find(|r| attr_u32(*r, "r").is_some_and(|r| r > index + 1));
    let at = next.map_or(data.range().end - "</sheetData>".len(), |r| r.range().start);
    out.insert_str(at, &new_row);
    Ok(out)
}

/// 1 つの列の属性を書き換える（範囲が重なっている指定は分割する）。
fn update_column(part: &str, text: &str, index: u32, updates: Updates) -> Result<String> {
    let document = xml::parse(part, text)?;
    let root = document.root_element();
    let number = index + 1;

    let Some(cols) = child(root, "cols") else {
        let attributes = added_attributes(updates);
        if attributes.is_empty() {
            return Ok(text.to_owned());
        }
        let list = format!(r#"<cols><col min="{number}" max="{number}"{attributes}/></cols>"#);
        let mut out = text.to_owned();
        out.insert_str(insert_position(root, text, "cols"), &list);
        return Ok(out);
    };

    // 並び順を保つため、`<cols>` の中身を組み立て直す
    let mut content = String::new();
    let mut placed = false;
    for col in children(cols, "col") {
        let (Some(min), Some(max)) = (attr_u32(col, "min"), attr_u32(col, "max")) else {
            content.push_str(source_of(col));
            continue;
        };
        if !placed && min > number {
            content.push_str(&new_column(number, updates));
            placed = true;
        }
        if number < min || number > max {
            content.push_str(source_of(col));
            continue;
        }
        if min < number {
            content.push_str(&column_with(col, min, number - 1, &[]));
        }
        content.push_str(&column_with(col, number, number, updates));
        placed = true;
        if max > number {
            content.push_str(&column_with(col, number + 1, max, &[]));
        }
    }
    if !placed {
        content.push_str(&new_column(number, updates));
    }

    let mut out = text.to_owned();
    let replacement = if content.is_empty() {
        String::new() // 指定が 1 つも残らないなら、入れ物ごと消す
    } else {
        format!("<cols>{content}</cols>")
    };
    out.replace_range(cols.range(), &replacement);
    Ok(out)
}

/// もとの `<col>` の設定を保ったまま、範囲と属性を変えたもの。
///
/// `min` と `max` しか残らないときは、意味が無いので空文字を返す。
fn column_with(col: Node, min: u32, max: u32, updates: Updates) -> String {
    let mut attributes = String::new();
    for attribute in col.attributes() {
        if matches!(attribute.name(), "min" | "max")
            || updates.iter().any(|(name, _)| *name == attribute.name())
        {
            continue;
        }
        attributes.push_str(&format!(
            r#" {}="{}""#,
            attribute.name(),
            escape(attribute.value())
        ));
    }
    attributes.push_str(&added_attributes(updates));
    if attributes.is_empty() {
        return String::new();
    }
    format!(r#"<col min="{min}" max="{max}"{attributes}/>"#)
}

fn new_column(number: u32, updates: Updates) -> String {
    let attributes = added_attributes(updates);
    if attributes.is_empty() {
        return String::new();
    }
    format!(r#"<col min="{number}" max="{number}"{attributes}/>"#)
}

/// 書き換え指示のうち、実際に書き足すもの。
fn added_attributes(updates: Updates) -> String {
    updates
        .iter()
        .filter_map(|(name, value)| {
            value
                .as_ref()
                .map(|value| format!(r#" {name}="{}""#, escape(value)))
        })
        .collect()
}

/// ウィンドウ枠を固定する（どちらも 0 なら解除）。
fn freeze(part: &str, text: &str, rows: u32, columns: u32) -> Result<String> {
    let document = xml::parse(part, text)?;
    let root = document.root_element();

    let pane = if rows == 0 && columns == 0 {
        String::new()
    } else {
        let mut attributes = String::new();
        if columns > 0 {
            attributes.push_str(&format!(r#" xSplit="{columns}""#));
        }
        if rows > 0 {
            attributes.push_str(&format!(r#" ySplit="{rows}""#));
        }
        // 固定した線の右下（列だけ・行だけのときは、その反対側）が動く枠になる
        let active = match (columns > 0, rows > 0) {
            (true, true) => "bottomRight",
            (true, false) => "topRight",
            _ => "bottomLeft",
        };
        format!(
            r#"<pane{attributes} topLeftCell="{}" activePane="{active}" state="frozen"/>"#,
            cell_ref(rows, columns)
        )
    };

    let Some(view) = child(root, "sheetViews").and_then(|views| child(views, "sheetView")) else {
        if pane.is_empty() {
            return Ok(text.to_owned());
        }
        return Ok(match child(root, "sheetViews") {
            Some(views) => insert_first_child(
                text,
                views,
                &format!(r#"<sheetView workbookViewId="0">{pane}</sheetView>"#),
            ),
            None => {
                let mut out = text.to_owned();
                let list = format!(
                    r#"<sheetViews><sheetView workbookViewId="0">{pane}</sheetView></sheetViews>"#
                );
                out.insert_str(insert_position(root, text, "sheetViews"), &list);
                out
            }
        });
    };

    match child(view, "pane") {
        Some(existing) => {
            let mut out = text.to_owned();
            out.replace_range(existing.range(), &pane);
            Ok(out)
        }
        // `<pane>` は `<sheetView>` の最初の子でなければならない
        None if !pane.is_empty() => Ok(insert_first_child(text, view, &pane)),
        None => Ok(text.to_owned()),
    }
}

/// シート見出しの色を変える。
fn tab_color(part: &str, text: &str, color: Option<&str>) -> Result<String> {
    let document = xml::parse(part, text)?;
    let root = document.root_element();
    // 色は不透明度つきの 8 桁（先頭の FF は「不透明」）
    let element = color.map_or_else(String::new, |color| {
        format!(r#"<tabColor rgb="FF{}"/>"#, rgb(color))
    });

    let Some(properties) = child(root, "sheetPr") else {
        if element.is_empty() {
            return Ok(text.to_owned());
        }
        let mut out = text.to_owned();
        let at = insert_position(root, text, "sheetPr");
        out.insert_str(at, &format!("<sheetPr>{element}</sheetPr>"));
        return Ok(out);
    };

    match child(properties, "tabColor") {
        Some(existing) => {
            let mut out = text.to_owned();
            out.replace_range(existing.range(), &element);
            Ok(out)
        }
        // `<tabColor>` は `<sheetPr>` の最初の子
        None if !element.is_empty() => Ok(insert_first_child(text, properties, &element)),
        None => Ok(text.to_owned()),
    }
}

/// `<worksheet>` の子要素の決まった並び順（この順に出てこないと Excel が開けない）。
const WORKSHEET_ORDER: &[&str] = &[
    "sheetPr",
    "dimension",
    "sheetViews",
    "sheetFormatPr",
    "cols",
    "sheetData",
    "sheetCalcPr",
    "sheetProtection",
    "protectedRanges",
    "scenarios",
    "autoFilter",
    "sortState",
    "dataConsolidate",
    "customSheetViews",
    "mergeCells",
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
    "smartTags",
    "drawing",
    "legacyDrawing",
    "legacyDrawingHF",
    "drawingHF",
    "picture",
    "oleObjects",
    "controls",
    "webPublishItems",
    "tableParts",
    "extLst",
];

/// `element` を差し込んでよい位置（並び順で次に来る要素の手前）。
fn insert_position(root: Node, text: &str, element: &str) -> usize {
    let index = WORKSHEET_ORDER
        .iter()
        .position(|name| *name == element)
        .unwrap_or(0);
    for name in &WORKSHEET_ORDER[index + 1..] {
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

/// もとの XML のその部分の文字列。
fn source_of<'a>(node: Node<'a, 'a>) -> &'a str {
    let range = node.range();
    &node.document().input_text()[range]
}

/// `#rrggbb` → `RRGGBB`
fn rgb(color: &str) -> String {
    color.trim_start_matches('#').to_uppercase()
}

/// 小数点以下を程よく丸める（XML を読みやすくするため）。
fn round(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}
