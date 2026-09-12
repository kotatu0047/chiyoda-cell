//! セルの値の書き換え（保持型の編集）。
//!
//! シートの XML を作り直さず、書き換えるセルの範囲だけを差し替える。こうすると、本アプリが
//! 理解しない設定（条件付き書式・入力規則・印刷設定など）も、そのまま残る。

use std::collections::BTreeMap;

use roxmltree::Node;
use serde::{Deserialize, Serialize};

use crate::worksheet::cell_ref;
use crate::xml::{self, attr_u32, child, children};
use crate::{Error, Package, Result, Workbook};

/// 1 つのセルへの書き換え。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CellEdit {
    pub sheet: String,
    pub row: u32,
    pub col: u32,
    pub value: EditValue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "lowercase")]
pub enum EditValue {
    Text(String),
    Number(f64),
    Bool(bool),
    /// 数式（先頭の `=` は含まない）。`cached` は画面で計算済みの値
    Formula {
        text: String,
        cached: Option<CachedValue>,
    },
    /// 空にする
    Empty,
}

/// 数式の計算結果。次に開いたときに Excel が計算し直すまでの表示に使う。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "lowercase")]
pub enum CachedValue {
    Text(String),
    Number(f64),
    Bool(bool),
}

/// 書き換えをパッケージに反映する。戻り値は実際に書き換えたセルの数。
pub fn apply_edits(package: &mut Package, edits: &[CellEdit]) -> Result<usize> {
    if edits.is_empty() {
        return Ok(0);
    }
    let workbook = Workbook::read(package)?;

    // シートごとにまとめて処理する（XML を 1 回だけ読み書きするため）
    let mut by_sheet: BTreeMap<&str, Vec<&CellEdit>> = BTreeMap::new();
    for edit in edits {
        by_sheet.entry(edit.sheet.as_str()).or_default().push(edit);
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
        let text = xml::read_text(package, &sheet.part)?;
        let updated = apply_to_sheet_xml(&sheet.part, &text, &edits)?;
        package.set_part(&sheet.part, updated.into_bytes());
        changed += edits.len();
    }

    // 数式の計算結果は古いままなので、開いたときに Excel に計算し直してもらう
    drop_calc_chain(package)?;
    request_full_recalculation(package, &workbook.part)?;
    Ok(changed)
}

/// シート 1 枚ぶんの XML に書き換えを反映する。
fn apply_to_sheet_xml(part: &str, text: &str, edits: &[&CellEdit]) -> Result<String> {
    let document = xml::parse(part, text)?;
    let root = document.root_element();
    let sheet_data = child(root, "sheetData").ok_or_else(|| Error::Malformed {
        part: part.to_owned(),
        message: "sheetData がありません".into(),
    })?;

    // 位置がずれないよう、後ろの置き換えから順に適用する
    let mut replacements: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    for edit in edits {
        replacements.push(replacement_for(sheet_data, edit)?);
    }
    replacements.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));

    let mut updated = text.to_owned();
    for (range, xml) in replacements {
        updated.replace_range(range, &xml);
    }
    Ok(updated)
}

/// 1 つの書き換えを、「元の XML のどの範囲を、何に置き換えるか」に変換する。
fn replacement_for(sheet_data: Node, edit: &CellEdit) -> Result<(std::ops::Range<usize>, String)> {
    let row = children(sheet_data, "row").find(|r| attr_u32(*r, "r") == Some(edit.row + 1));

    let Some(row) = row else {
        // 行ごと無い場合は、行番号の順に差し込む
        let new_row = format!("<row r=\"{}\">{}</row>", edit.row + 1, cell_xml(edit, None));
        let next = children(sheet_data, "row")
            .find(|r| attr_u32(*r, "r").is_some_and(|r| r > edit.row + 1));
        return Ok(match next {
            Some(next) => (next.range().start..next.range().start, new_row),
            None => insert_at_end(sheet_data, new_row),
        });
    };

    let existing = children(row, "c").find(|c| {
        c.attribute("r")
            .and_then(crate::worksheet::parse_cell_ref)
            .is_some_and(|(_, col)| col == edit.col)
    });
    if let Some(cell) = existing {
        let style = cell.attribute("s");
        return Ok((cell.range(), cell_xml(edit, style)));
    }

    // 行はあるがセルが無い場合は、列の順に差し込む
    let next = children(row, "c").find(|c| {
        c.attribute("r")
            .and_then(crate::worksheet::parse_cell_ref)
            .is_some_and(|(_, col)| col > edit.col)
    });
    Ok(match next {
        Some(next) => (next.range().start..next.range().start, cell_xml(edit, None)),
        None => insert_at_end(row, cell_xml(edit, None)),
    })
}

/// 要素の中身の末尾（閉じタグの直前）に差し込む。
/// 中身が無い要素（`<row/>`）は、中身を入れられる形に書き直す。
fn insert_at_end(node: Node, inner: String) -> (std::ops::Range<usize>, String) {
    let range = node.range();
    if node.children().next().is_none() {
        return (range, expand_empty(node, &inner));
    }
    // 閉じタグの開始位置（名前空間の接頭辞が付くこともあるので、末尾から探す）
    let close = format!("</{}", node.tag_name().name());
    let start = node.document().input_text()[range.start..range.end]
        .rfind(&close)
        .map_or(range.end, |i| range.start + i);
    (start..start, inner)
}

fn cell_xml(edit: &CellEdit, style: Option<&str>) -> String {
    let reference = cell_ref(edit.row, edit.col);
    let style = style.map_or_else(String::new, |s| format!(" s=\"{s}\""));
    match &edit.value {
        EditValue::Text(text) if !text.is_empty() => format!(
            "<c r=\"{reference}\"{style} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
            escape(text)
        ),
        EditValue::Number(n) => format!("<c r=\"{reference}\"{style}><v>{n}</v></c>"),
        EditValue::Formula { text, cached } => {
            let formula = format!("<f>{}</f>", escape(text.trim_start_matches('=')));
            match cached {
                Some(CachedValue::Number(n)) => {
                    format!("<c r=\"{reference}\"{style}>{formula}<v>{n}</v></c>")
                }
                Some(CachedValue::Text(t)) => format!(
                    "<c r=\"{reference}\"{style} t=\"str\">{formula}<v>{}</v></c>",
                    escape(t)
                ),
                Some(CachedValue::Bool(b)) => format!(
                    "<c r=\"{reference}\"{style} t=\"b\">{formula}<v>{}</v></c>",
                    u8::from(*b)
                ),
                None => format!("<c r=\"{reference}\"{style}>{formula}</c>"),
            }
        }
        EditValue::Bool(b) => format!(
            "<c r=\"{reference}\"{style} t=\"b\"><v>{}</v></c>",
            u8::from(*b)
        ),
        _ => format!("<c r=\"{reference}\"{style}/>"),
    }
}

/// 中身が無い要素（`<sheetData/>` や `<row/>`）を、中身を入れられる形に直す。
fn expand_empty(node: Node, inner: &str) -> String {
    let name = node.tag_name().name();
    let attributes: String = node
        .attributes()
        .map(|a| format!(" {}=\"{}\"", a.name(), escape(a.value())))
        .collect();
    format!("<{name}{attributes}>{inner}</{name}>")
}

/// 数式の計算順の記録は、編集後は合わなくなるので削除する（Excel が作り直す）。
fn drop_calc_chain(package: &mut Package) -> Result<()> {
    let part = "xl/calcChain.xml";
    if !package.contains(part) {
        return Ok(());
    }
    package.remove_part(part);

    let types = "[Content_Types].xml";
    if package.contains(types) {
        let text = xml::read_text(package, types)?;
        let cleaned = remove_element_containing(&text, "<Override", "calcChain.xml");
        package.set_part(types, cleaned.into_bytes());
    }
    let rels = "xl/_rels/workbook.xml.rels";
    if package.contains(rels) {
        let text = xml::read_text(package, rels)?;
        let cleaned = remove_element_containing(&text, "<Relationship", "calcChain.xml");
        package.set_part(rels, cleaned.into_bytes());
    }
    Ok(())
}

/// 開いたときに数式を計算し直すよう、ブックに印を付ける。
fn request_full_recalculation(package: &mut Package, workbook_part: &str) -> Result<()> {
    let text = xml::read_text(package, workbook_part)?;
    if text.contains("fullCalcOnLoad=\"1\"") {
        return Ok(());
    }
    let updated = if let Some(start) = text.find("<calcPr") {
        let end = text[start..].find('>').map_or(text.len(), |i| start + i);
        let mut updated = text.clone();
        updated.insert_str(end, " fullCalcOnLoad=\"1\"");
        updated
    } else {
        text.replace("</workbook>", "<calcPr fullCalcOnLoad=\"1\"/></workbook>")
    };
    package.set_part(workbook_part, updated.into_bytes());
    Ok(())
}

/// `<Override ... calcChain.xml ... />` のような 1 要素を取り除く。
fn remove_element_containing(text: &str, tag: &str, needle: &str) -> String {
    let mut out = text.to_owned();
    let mut from = 0;
    while let Some(start) = out[from..].find(tag).map(|i| from + i) {
        let Some(end) = out[start..].find("/>").map(|i| start + i + 2) else {
            break;
        };
        if out[start..end].contains(needle) {
            out.replace_range(start..end, "");
            return out;
        }
        from = end;
    }
    out
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cell_xml_forms() {
        let edit = |value| CellEdit {
            sheet: "S".into(),
            row: 2,
            col: 1,
            value,
        };
        assert_eq!(
            cell_xml(&edit(EditValue::Number(120.0)), Some("3")),
            "<c r=\"B3\" s=\"3\"><v>120</v></c>"
        );
        assert!(cell_xml(&edit(EditValue::Text("あ&い".into())), None).contains("あ&amp;い"));
        assert_eq!(cell_xml(&edit(EditValue::Empty), None), "<c r=\"B3\"/>");
    }

    #[test]
    fn removes_only_the_matching_element() {
        let text = r#"<Types><Override PartName="/xl/styles.xml"/><Override PartName="/xl/calcChain.xml"/></Types>"#;
        let cleaned = remove_element_containing(text, "<Override", "calcChain.xml");
        assert!(cleaned.contains("styles.xml"));
        assert!(!cleaned.contains("calcChain.xml"));
    }
}
