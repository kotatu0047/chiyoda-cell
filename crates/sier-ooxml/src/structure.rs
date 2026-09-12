//! 行・列の挿入と削除（保持型）。
//!
//! シートを作り直さず、位置を表している部分（行番号・セル参照・結合範囲・図形の位置など）だけを
//! 書き換える。数式の中の参照も追従させる。本アプリが知らない設定は、そのまま残る。

use roxmltree::{Document, Node};
use serde::{Deserialize, Serialize};

use crate::references::{Axis, Shift, shift_cell_ref, shift_formula, shift_range_ref, shift_sqref};
use crate::rels::Relationships;
use crate::worksheet::parse_cell_ref;
use crate::xml::{self, attr_u32, child, children, elements};
use crate::{Error, Package, Result, Workbook};

/// 行や列の増減。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructuralEdit {
    pub sheet: String,
    pub shift: Shift,
}

impl StructuralEdit {
    pub fn insert_rows(sheet: &str, at: u32, count: u32) -> Self {
        Self {
            sheet: sheet.to_owned(),
            shift: Shift::insert_rows(at, count),
        }
    }

    pub fn delete_rows(sheet: &str, at: u32, count: u32) -> Self {
        Self {
            sheet: sheet.to_owned(),
            shift: Shift::delete_rows(at, count),
        }
    }

    pub fn insert_columns(sheet: &str, at: u32, count: u32) -> Self {
        Self {
            sheet: sheet.to_owned(),
            shift: Shift::insert_columns(at, count),
        }
    }

    pub fn delete_columns(sheet: &str, at: u32, count: u32) -> Self {
        Self {
            sheet: sheet.to_owned(),
            shift: Shift::delete_columns(at, count),
        }
    }
}

/// 行・列の増減をパッケージに反映する。指定した順に 1 つずつ適用する。
pub fn apply_structural(package: &mut Package, edits: &[StructuralEdit]) -> Result<()> {
    for edit in edits {
        apply_one(package, edit)?;
    }
    Ok(())
}

fn apply_one(package: &mut Package, edit: &StructuralEdit) -> Result<()> {
    let workbook = Workbook::read(package)?;
    let target = workbook
        .sheets
        .iter()
        .find(|s| s.name == edit.sheet)
        .ok_or_else(|| Error::Malformed {
            part: workbook.part.clone(),
            message: format!("シート {} がありません", edit.sheet),
        })?
        .clone();

    // どのシートの数式も、対象シートを指していれば書き換える
    for sheet in &workbook.sheets {
        let text = xml::read_text(package, &sheet.part)?;
        let updated = if sheet.part == target.part {
            rewrite_target_sheet(&sheet.part, &text, &sheet.name, &edit.shift)?
        } else {
            rewrite_other_sheet(&sheet.part, &text, &sheet.name, &edit.sheet, &edit.shift)?
        };
        package.set_part(&sheet.part, updated.into_bytes());
    }

    rewrite_defined_names(package, &workbook.part, &edit.sheet, &edit.shift)?;
    rewrite_drawings(package, &target.part, &edit.shift)?;
    rewrite_tables(package, &target.part, &edit.shift)?;
    rewrite_notes(package, &target.part, &edit.shift)?;
    Ok(())
}

/// 書き換えたい場所と、その置き換え後の文字。
struct Rewrites {
    edits: Vec<(std::ops::Range<usize>, String)>,
}

impl Rewrites {
    fn new() -> Self {
        Self { edits: Vec::new() }
    }

    fn attribute(&mut self, node: Node, name: &str, value: &str) {
        if let Some(attribute) = node.attributes().find(|a| a.name() == name) {
            self.edits
                .push((attribute.range(), format!("{name}=\"{value}\"")));
        }
    }

    fn text(&mut self, node: Node, value: &str) {
        if let Some(text) = node.children().find(roxmltree::Node::is_text) {
            self.edits.push((text.range(), value.to_owned()));
        }
    }

    fn remove(&mut self, node: Node) {
        self.edits.push((node.range(), String::new()));
    }

    /// 後ろから順に置き換える（前を書き換えると位置がずれるため）。
    fn apply(mut self, text: &str) -> String {
        self.edits.sort_by_key(|(range, _)| range.start);
        let mut out = text.to_owned();
        for (range, replacement) in self.edits.into_iter().rev() {
            out.replace_range(range, &replacement);
        }
        out
    }
}

/// 増減したシート自身の書き換え。
fn rewrite_target_sheet(part: &str, text: &str, sheet: &str, shift: &Shift) -> Result<String> {
    let document = xml::parse(part, text)?;
    let root = document.root_element();
    let mut rewrites = Rewrites::new();

    if let Some(dimension) = child(root, "dimension") {
        rewrite_range_attribute(&mut rewrites, dimension, "ref", shift);
    }

    if shift.axis == Axis::Column
        && let Some(cols) = child(root, "cols")
    {
        for col in children(cols, "col") {
            rewrite_column_definition(&mut rewrites, col, shift);
        }
    }

    if let Some(data) = child(root, "sheetData") {
        for row in children(data, "row") {
            rewrite_row(&mut rewrites, row, sheet, shift);
        }
    }

    if let Some(merges) = child(root, "mergeCells") {
        let mut removed = 0;
        for merge in children(merges, "mergeCell") {
            if !rewrite_range_attribute(&mut rewrites, merge, "ref", shift) {
                rewrites.remove(merge);
                removed += 1;
            }
        }
        if removed > 0 {
            let count = attr_u32(merges, "count")
                .unwrap_or(0)
                .saturating_sub(removed);
            rewrites.attribute(merges, "count", &count.to_string());
        }
    }

    // 範囲を持つそのほかの設定
    for (element, attribute) in [
        ("hyperlink", "ref"),
        ("autoFilter", "ref"),
        ("sortState", "ref"),
        ("dataValidation", "sqref"),
        ("conditionalFormatting", "sqref"),
        ("selection", "sqref"),
        ("pane", "topLeftCell"),
        ("selection", "activeCell"),
    ] {
        let mut emptied = 0;
        for node in root.descendants().filter(|n| n.has_tag_name(element)) {
            if attribute != "sqref" {
                rewrite_range_attribute(&mut rewrites, node, attribute, shift);
                continue;
            }
            let Some(value) = node.attribute(attribute) else {
                continue;
            };
            let moved = shift_sqref(value, shift);
            match (moved.is_empty(), element) {
                // 範囲がすべて消えた設定は、空のまま残すと Excel が開けない
                (true, "dataValidation" | "conditionalFormatting") => {
                    rewrites.remove(node);
                    emptied += 1;
                }
                // 選択位置は、とりあえず先頭に戻す
                (true, _) => rewrites.attribute(node, attribute, "A1"),
                (false, _) => rewrites.attribute(node, attribute, &moved),
            }
        }
        // 入れ物の個数を直す（`<dataValidations count="2">`）
        if emptied > 0
            && let Some(list) = root
                .descendants()
                .find(|n| n.has_tag_name(format!("{element}s").as_str()))
        {
            let count = attr_u32(list, "count").unwrap_or(0).saturating_sub(emptied);
            if count == 0 {
                rewrites.remove(list);
            } else {
                rewrites.attribute(list, "count", &count.to_string());
            }
        }
    }

    // 改ページの位置
    let breaks = if shift.axis == Axis::Row {
        "rowBreaks"
    } else {
        "colBreaks"
    };
    if let Some(list) = child(root, breaks) {
        for brk in children(list, "brk") {
            match attr_u32(brk, "id").and_then(|id| shift.index(id.saturating_sub(1))) {
                Some(index) => rewrites.attribute(brk, "id", &(index + 1).to_string()),
                None => rewrites.remove(brk),
            }
        }
    }

    Ok(rewrites.apply(text))
}

/// 別のシートの、対象シートを指す数式だけを書き換える。
fn rewrite_other_sheet(
    part: &str,
    text: &str,
    sheet: &str,
    target: &str,
    shift: &Shift,
) -> Result<String> {
    let document = xml::parse(part, text)?;
    let mut rewrites = Rewrites::new();
    rewrite_formulas(&mut rewrites, &document, sheet, target, shift);
    Ok(rewrites.apply(text))
}

fn rewrite_formulas(
    rewrites: &mut Rewrites,
    document: &Document,
    formula_sheet: &str,
    target_sheet: &str,
    shift: &Shift,
) {
    for formula in document
        .root_element()
        .descendants()
        .filter(|n| n.has_tag_name("f"))
    {
        let text = xml::text_content(formula);
        if text.is_empty() {
            continue;
        }
        let shifted = shift_formula(&text, shift, target_sheet, formula_sheet);
        if shifted != text {
            rewrites.text(formula, &escape(&shifted));
        }
        // 共有数式の範囲も動く
        if let Some(reference) = formula.attribute("ref")
            && let Some(moved) = shift_range_ref(reference, shift)
        {
            rewrites.attribute(formula, "ref", &moved);
        }
    }
}

fn rewrite_row(rewrites: &mut Rewrites, row: Node, sheet: &str, shift: &Shift) {
    if shift.axis == Axis::Row {
        let index = attr_u32(row, "r").map(|r| r.saturating_sub(1));
        match index.map(|i| shift.index(i)) {
            Some(None) => {
                // 消える行は、中のセルごと取り除く
                rewrites.remove(row);
                return;
            }
            Some(Some(moved)) => rewrites.attribute(row, "r", &(moved + 1).to_string()),
            None => {}
        }
    }

    for cell in children(row, "c") {
        let Some(reference) = cell.attribute("r") else {
            continue;
        };
        let Some((cell_row, cell_col)) = parse_cell_ref(reference) else {
            continue;
        };
        let index = match shift.axis {
            Axis::Row => cell_row,
            Axis::Column => cell_col,
        };
        if shift.index(index).is_none() {
            rewrites.remove(cell);
            continue;
        }
        rewrite_range_attribute(rewrites, cell, "r", shift);

        // 数式の参照も追従させる
        if let Some(formula) = child(cell, "f") {
            let text = xml::text_content(formula);
            if !text.is_empty() {
                let shifted = shift_formula(&text, shift, sheet, sheet);
                if shifted != text {
                    rewrites.text(formula, &escape(&shifted));
                }
            }
            if let Some(reference) = formula.attribute("ref")
                && let Some(moved) = shift_range_ref(reference, shift)
            {
                rewrites.attribute(formula, "ref", &moved);
            }
        }
    }
}

fn rewrite_column_definition(rewrites: &mut Rewrites, col: Node, shift: &Shift) {
    let (min, max) = (attr_u32(col, "min"), attr_u32(col, "max"));
    let (Some(min), Some(max)) = (min, max) else {
        return;
    };
    let first = shift.index(min.saturating_sub(1));
    let last = shift.index(max.saturating_sub(1));

    match (first, last) {
        (None, None) => rewrites.remove(col),
        _ => {
            // 端が消えた場合は、残っている側に詰める
            let first = first.unwrap_or(shift.at);
            let last = last.unwrap_or_else(|| shift.at.saturating_sub(1));
            if last < first {
                rewrites.remove(col);
                return;
            }
            rewrites.attribute(col, "min", &(first + 1).to_string());
            rewrites.attribute(col, "max", &(last + 1).to_string());
        }
    }
}

/// 範囲を表す属性を書き換える。消えた場合は `false`。
fn rewrite_range_attribute(rewrites: &mut Rewrites, node: Node, name: &str, shift: &Shift) -> bool {
    let Some(value) = node.attribute(name) else {
        return true;
    };
    match shift_range_ref(value, shift) {
        Some(moved) => {
            if moved != value {
                rewrites.attribute(node, name, &moved);
            }
            true
        }
        None => false,
    }
}

/// 名前付き範囲・印刷範囲。
fn rewrite_defined_names(
    package: &mut Package,
    workbook_part: &str,
    target_sheet: &str,
    shift: &Shift,
) -> Result<()> {
    let text = xml::read_text(package, workbook_part)?;
    let document = xml::parse(workbook_part, &text)?;
    let Some(names) = child(document.root_element(), "definedNames") else {
        return Ok(());
    };

    let mut rewrites = Rewrites::new();
    for name in children(names, "definedName") {
        let value = xml::text_content(name);
        if value.is_empty() {
            continue;
        }
        // 名前付き範囲は「シート名!範囲」の形なので、数式と同じ扱いでよい
        let shifted = shift_formula(&value, shift, target_sheet, "");
        if shifted != value {
            rewrites.text(name, &escape(&shifted));
        }
    }
    package.set_part(workbook_part, rewrites.apply(&text).into_bytes());
    Ok(())
}

/// 図形・画像の位置（アンカー）。
fn rewrite_drawings(package: &mut Package, sheet_part: &str, shift: &Shift) -> Result<()> {
    let rels = Relationships::read(package, sheet_part)?;
    let Some(drawing) = rels.by_type_suffix("drawing") else {
        return Ok(());
    };
    if !package.contains(&drawing.target) {
        return Ok(());
    }

    let part = drawing.target.clone();
    let text = xml::read_text(package, &part)?;
    let document = xml::parse(&part, &text)?;
    let element = if shift.axis == Axis::Row {
        "row"
    } else {
        "col"
    };

    let mut rewrites = Rewrites::new();
    for anchor in document.root_element().descendants() {
        if !matches!(anchor.tag_name().name(), "from" | "to") {
            continue;
        }
        for node in elements(anchor).filter(|n| n.tag_name().name() == element) {
            let Some(index) = xml::text_content(node).trim().parse::<u32>().ok() else {
                continue;
            };
            // 消えた行・列に置かれていた図形は、境目に寄せる
            let moved = shift.index(index).unwrap_or(shift.at);
            if moved != index {
                rewrites.text(node, &moved.to_string());
            }
        }
    }
    package.set_part(&part, rewrites.apply(&text).into_bytes());
    Ok(())
}

/// Excel の「テーブル」の範囲（`xl/tables/table1.xml`）をずらす。
fn rewrite_tables(package: &mut Package, sheet_part: &str, shift: &Shift) -> Result<()> {
    let rels = Relationships::read(package, sheet_part)?;
    let tables: Vec<String> = rels
        .items
        .iter()
        .filter(|r| r.rel_type.rsplit('/').next() == Some("table"))
        .map(|r| r.target.clone())
        .filter(|target| package.contains(target))
        .collect();

    for part in tables {
        let text = xml::read_text(package, &part)?;
        let document = xml::parse(&part, &text)?;
        let mut rewrites = Rewrites::new();
        // テーブル自身と、その中のオートフィルタの範囲
        for node in document.root_element().descendants() {
            if !matches!(node.tag_name().name(), "table" | "autoFilter") {
                continue;
            }
            if let Some(reference) = node.attribute("ref")
                && let Some(moved) = shift_range_ref(reference, shift)
                && moved != reference
            {
                rewrites.attribute(node, "ref", &moved);
            }
        }
        package.set_part(&part, rewrites.apply(&text).into_bytes());
    }
    Ok(())
}

/// メモ（コメント）の位置をずらす。本体（`xl/comments1.xml`）と、置き場所の VML の両方。
fn rewrite_notes(package: &mut Package, sheet_part: &str, shift: &Shift) -> Result<()> {
    let rels = Relationships::read(package, sheet_part)?;

    if let Some(comments) = rels.by_type_suffix("comments")
        && package.contains(&comments.target)
    {
        let part = comments.target.clone();
        let text = xml::read_text(package, &part)?;
        let document = xml::parse(&part, &text)?;
        let mut rewrites = Rewrites::new();
        for comment in document
            .root_element()
            .descendants()
            .filter(|n| n.has_tag_name("comment"))
        {
            if let Some(reference) = comment.attribute("ref") {
                match shift_cell_ref(reference, shift) {
                    // 消えた行・列にあったメモは、そのまま残すと別のセルを指してしまう
                    Some(moved) if moved != reference => rewrites.attribute(comment, "ref", &moved),
                    None => rewrites.remove(comment),
                    Some(_) => {}
                }
            }
        }
        package.set_part(&part, rewrites.apply(&text).into_bytes());
    }

    if let Some(vml) = rels.by_type_suffix("vmlDrawing")
        && package.contains(&vml.target)
    {
        let part = vml.target.clone();
        let text = xml::read_text(package, &part)?;
        package.set_part(&part, rewrite_vml(&part, &text, shift)?.into_bytes());
    }
    Ok(())
}

/// メモの吹き出しの置き場所（VML）。`<x:Row>` と `<x:Anchor>` に行・列が書いてある。
fn rewrite_vml(part: &str, text: &str, shift: &Shift) -> Result<String> {
    let document = xml::parse(part, text)?;
    let name = if shift.axis == Axis::Row {
        "Row"
    } else {
        "Column"
    };
    let mut rewrites = Rewrites::new();

    for node in document.root_element().descendants() {
        match node.tag_name().name() {
            tag if tag == name => {
                if let Ok(index) = xml::text_content(node).trim().parse::<u32>() {
                    let moved = shift.index(index).unwrap_or(shift.at);
                    if moved != index {
                        rewrites.text(node, &moved.to_string());
                    }
                }
            }
            // 左の列, 左の余白, 上の行, 上の余白, 右の列, 右の余白, 下の行, 下の余白
            "Anchor" => {
                let numbers: Vec<i64> = xml::text_content(node)
                    .split(',')
                    .filter_map(|n| n.trim().parse().ok())
                    .collect();
                if numbers.len() != 8 {
                    continue;
                }
                let positions: [usize; 2] = if shift.axis == Axis::Row {
                    [2, 6]
                } else {
                    [0, 4]
                };
                let mut moved = numbers.clone();
                for at in positions {
                    if let Ok(index) = u32::try_from(numbers[at]) {
                        moved[at] = i64::from(shift.index(index).unwrap_or(shift.at));
                    }
                }
                if moved != numbers {
                    let joined: Vec<String> = moved.iter().map(i64::to_string).collect();
                    rewrites.text(node, &joined.join(", "));
                }
            }
            _ => {}
        }
    }
    Ok(rewrites.apply(text))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
