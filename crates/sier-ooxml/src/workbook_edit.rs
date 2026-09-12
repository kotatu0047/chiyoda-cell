//! シートそのものの編集（追加・削除・名前の変更・並べ替え）。

use roxmltree::Node;
use serde::{Deserialize, Serialize};

use crate::references::rename_sheet_in_formula;
use crate::rels::{Relationships, rels_part_for};
use crate::xml::{self, NS_R, attr_u32, child, children};
use crate::{Error, Package, Result, Workbook};

/// シートへの 1 つの指示。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WorkbookEdit {
    AddSheet {
        name: String,
        /// 何枚目に入れるか（0 始まり）。省略すると末尾
        index: Option<usize>,
    },
    RemoveSheet {
        name: String,
    },
    RenameSheet {
        from: String,
        to: String,
    },
    /// 並べ替え（新しい並び順のシート名）
    ReorderSheets {
        names: Vec<String>,
    },
    /// シートの表示・非表示
    SetSheetVisible {
        name: String,
        visible: bool,
    },
}

/// シートの追加・削除などを反映する。戻り値は変更の数。
pub fn apply_workbook_edits(package: &mut Package, edits: &[WorkbookEdit]) -> Result<usize> {
    for edit in edits {
        match edit {
            WorkbookEdit::AddSheet { name, index } => add_sheet(package, name, *index)?,
            WorkbookEdit::RemoveSheet { name } => remove_sheet(package, name)?,
            WorkbookEdit::RenameSheet { from, to } => rename_sheet(package, from, to)?,
            WorkbookEdit::ReorderSheets { names } => reorder_sheets(package, names)?,
            WorkbookEdit::SetSheetVisible { name, visible } => {
                set_sheet_visible(package, name, *visible)?
            }
        }
    }
    Ok(edits.len())
}

const SHEET_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet";

fn add_sheet(package: &mut Package, name: &str, index: Option<usize>) -> Result<()> {
    let workbook = Workbook::read(package)?;
    if workbook.sheets.iter().any(|s| s.name == name) {
        return Err(Error::Malformed {
            part: workbook.part.clone(),
            message: format!("シート {name} は既にあります"),
        });
    }

    // 新しいシートの中身（既定の行の高さは、1 枚目に合わせる）
    let row_height = workbook
        .sheets
        .first()
        .and_then(|s| crate::Worksheet::read(package, s, &[]).ok())
        .map_or(18.75, |s| s.default_row_height);
    let part = next_part(package, "xl/worksheets/sheet", ".xml");
    package.set_part(
        &part,
        format!(
            concat!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main""#,
                r#" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
                r#"<dimension ref="A1"/><sheetViews><sheetView workbookViewId="0"/></sheetViews>"#,
                r#"<sheetFormatPr defaultRowHeight="{height}"/><sheetData/>"#,
                r#"<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/>"#,
                "</worksheet>"
            ),
            height = row_height
        )
        .into_bytes(),
    );

    let relationship = add_relationship(package, &workbook.part, SHEET_TYPE, &part)?;
    add_content_type(
        package,
        &part,
        "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml",
    )?;

    // ブックのシート一覧に足す
    let text = xml::read_text(package, &workbook.part)?;
    let document = xml::parse(&workbook.part, &text)?;
    let sheets = child(document.root_element(), "sheets").ok_or_else(|| Error::Malformed {
        part: workbook.part.clone(),
        message: "sheets 要素がありません".into(),
    })?;
    let sheet_id = children(sheets, "sheet")
        .filter_map(|s| attr_u32(s, "sheetId"))
        .max()
        .unwrap_or(0)
        + 1;
    let entry = format!(
        r#"<sheet name="{}" sheetId="{sheet_id}" r:id="{relationship}"/>"#,
        escape(name)
    );

    let at = match index.and_then(|i| children(sheets, "sheet").nth(i)) {
        Some(node) => node.range().start,
        None => sheets.range().end - "</sheets>".len(),
    };
    let mut updated = text.clone();
    if sheets.children().next().is_none() {
        updated.replace_range(sheets.range(), &format!("<sheets>{entry}</sheets>"));
    } else {
        updated.insert_str(at, &entry);
    }
    package.set_part(&workbook.part, updated.into_bytes());
    Ok(())
}

fn remove_sheet(package: &mut Package, name: &str) -> Result<()> {
    let workbook = Workbook::read(package)?;
    if workbook.sheets.len() <= 1 {
        return Err(Error::Malformed {
            part: workbook.part.clone(),
            message: "最後のシートは削除できません".into(),
        });
    }
    let target = workbook
        .sheets
        .iter()
        .find(|s| s.name == name)
        .ok_or_else(|| Error::Malformed {
            part: workbook.part.clone(),
            message: format!("シート {name} がありません"),
        })?
        .clone();

    // そのシートだけが使っている図形なども消す
    let sheet_rels = rels_part_for(&target.part);
    let related: Vec<String> = Relationships::read(package, &target.part)?
        .items
        .iter()
        .filter(|r| !r.external)
        .map(|r| r.target.clone())
        .collect();
    for part in related {
        if part.contains("/drawings/") {
            remove_part_completely(package, &part)?;
        }
    }
    package.remove_part(&sheet_rels);
    remove_part_completely(package, &target.part)?;

    // ブックのシート一覧と、リレーションから外す
    let text = xml::read_text(package, &workbook.part)?;
    let document = xml::parse(&workbook.part, &text)?;
    let sheets = child(document.root_element(), "sheets").ok_or_else(|| Error::Malformed {
        part: workbook.part.clone(),
        message: "sheets 要素がありません".into(),
    })?;
    let entry = children(sheets, "sheet")
        .find(|s| s.attribute("name") == Some(name))
        .ok_or_else(|| Error::Malformed {
            part: workbook.part.clone(),
            message: format!("シート {name} の登録がありません"),
        })?;
    let relationship = entry.attribute((NS_R, "id")).map(str::to_owned);

    let mut updated = text.clone();
    updated.replace_range(entry.range(), "");
    package.set_part(&workbook.part, updated.into_bytes());

    if let Some(id) = relationship {
        remove_relationship(package, &workbook.part, &id)?;
    }
    Ok(())
}

/// シートを隠す・また見えるようにする。
fn set_sheet_visible(package: &mut Package, name: &str, visible: bool) -> Result<()> {
    let workbook = Workbook::read(package)?;
    // 見えるシートが 1 枚も無いブックは Excel が開けない
    if !visible && !workbook.sheets.iter().any(|s| s.name != name && !s.hidden) {
        return Err(Error::Malformed {
            part: workbook.part.clone(),
            message: "最後に見えているシートは隠せません".into(),
        });
    }

    let text = xml::read_text(package, &workbook.part)?;
    let document = xml::parse(&workbook.part, &text)?;
    let sheets = child(document.root_element(), "sheets").ok_or_else(|| Error::Malformed {
        part: workbook.part.clone(),
        message: "sheets 要素がありません".into(),
    })?;
    let entry = children(sheets, "sheet")
        .find(|s| s.attribute("name") == Some(name))
        .ok_or_else(|| Error::Malformed {
            part: workbook.part.clone(),
            message: format!("シート {name} がありません"),
        })?;

    let state = (!visible).then(|| "hidden".to_owned());
    let updated = xml::rewrite_attributes(&text, entry, &[("state", state)]);
    package.set_part(&workbook.part, updated.into_bytes());
    Ok(())
}

fn rename_sheet(package: &mut Package, from: &str, to: &str) -> Result<()> {
    let workbook = Workbook::read(package)?;
    if workbook.sheets.iter().any(|s| s.name == to) {
        return Err(Error::Malformed {
            part: workbook.part.clone(),
            message: format!("シート {to} は既にあります"),
        });
    }

    // 名前を変える
    let text = xml::read_text(package, &workbook.part)?;
    let document = xml::parse(&workbook.part, &text)?;
    let sheets = child(document.root_element(), "sheets").ok_or_else(|| Error::Malformed {
        part: workbook.part.clone(),
        message: "sheets 要素がありません".into(),
    })?;
    let entry = children(sheets, "sheet")
        .find(|s| s.attribute("name") == Some(from))
        .ok_or_else(|| Error::Malformed {
            part: workbook.part.clone(),
            message: format!("シート {from} がありません"),
        })?;
    let attribute = entry
        .attributes()
        .find(|a| a.name() == "name")
        .expect("name 属性はある");

    let mut updated = text.clone();
    updated.replace_range(attribute.range(), &format!(r#"name="{}""#, escape(to)));

    // 名前付き範囲の中のシート名も変える
    if let Some(names) = child(document.root_element(), "definedNames") {
        let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
        for name in children(names, "definedName") {
            let value = xml::text_content(name);
            let renamed = rename_sheet_in_formula(&value, from, to);
            if renamed != value
                && let Some(text_node) = name.children().find(roxmltree::Node::is_text)
            {
                edits.push((text_node.range(), escape(&renamed)));
            }
        }
        edits.sort_by_key(|(range, _)| range.start);
        for (range, replacement) in edits.into_iter().rev() {
            updated.replace_range(range, &replacement);
        }
    }
    package.set_part(&workbook.part, updated.into_bytes());

    // すべてのシートの数式の中の参照も変える
    for sheet in &workbook.sheets {
        let text = xml::read_text(package, &sheet.part)?;
        let document = xml::parse(&sheet.part, &text)?;
        let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
        for formula in document
            .root_element()
            .descendants()
            .filter(|n| n.has_tag_name("f"))
        {
            let value = xml::text_content(formula);
            let renamed = rename_sheet_in_formula(&value, from, to);
            if renamed != value
                && let Some(text_node) = formula.children().find(roxmltree::Node::is_text)
            {
                edits.push((text_node.range(), escape(&renamed)));
            }
        }
        if edits.is_empty() {
            continue;
        }
        edits.sort_by_key(|(range, _)| range.start);
        let mut updated = text.clone();
        for (range, replacement) in edits.into_iter().rev() {
            updated.replace_range(range, &replacement);
        }
        package.set_part(&sheet.part, updated.into_bytes());
    }
    Ok(())
}

fn reorder_sheets(package: &mut Package, names: &[String]) -> Result<()> {
    let workbook = Workbook::read(package)?;
    let text = xml::read_text(package, &workbook.part)?;
    let document = xml::parse(&workbook.part, &text)?;
    let sheets = child(document.root_element(), "sheets").ok_or_else(|| Error::Malformed {
        part: workbook.part.clone(),
        message: "sheets 要素がありません".into(),
    })?;

    // 指定された順に並べ、指定に無いものは後ろへ
    let entries: Vec<Node> = children(sheets, "sheet").collect();
    let mut ordered: Vec<&Node> = Vec::with_capacity(entries.len());
    for name in names {
        if let Some(entry) = entries
            .iter()
            .find(|e| e.attribute("name") == Some(name.as_str()))
        {
            ordered.push(entry);
        }
    }
    for entry in &entries {
        if !ordered.iter().any(|e| e.range() == entry.range()) {
            ordered.push(entry);
        }
    }

    let inner: String = ordered
        .iter()
        .map(|e| text[e.range()].to_owned())
        .collect::<Vec<_>>()
        .join("");
    let mut updated = text.clone();
    let start = entries
        .first()
        .map_or(sheets.range().end, |e| e.range().start);
    let end = entries.last().map_or(start, |e| e.range().end);
    updated.replace_range(start..end, &inner);
    package.set_part(&workbook.part, updated.into_bytes());
    Ok(())
}

/// パーツと、その種類の登録をまとめて消す。
fn remove_part_completely(package: &mut Package, part: &str) -> Result<()> {
    package.remove_part(part);
    package.remove_part(&rels_part_for(part));

    let types = "[Content_Types].xml";
    if package.contains(types) {
        let text = xml::read_text(package, types)?;
        let needle = format!(r#"PartName="/{part}""#);
        if let Some(start) = text.find(&needle) {
            let open = text[..start].rfind("<Override").unwrap_or(start);
            let close = text[start..].find("/>").map_or(start, |i| start + i + 2);
            let mut updated = text.clone();
            updated.replace_range(open..close, "");
            package.set_part(types, updated.into_bytes());
        }
    }
    Ok(())
}

/// リレーションを足して、その ID を返す。
fn add_relationship(
    package: &mut Package,
    source: &str,
    rel_type: &str,
    target_part: &str,
) -> Result<String> {
    let rels_part = rels_part_for(source);
    let target = relative_target(source, target_part);
    let text = xml::read_text(package, &rels_part)?;
    let id = (1..)
        .map(|n| format!("rId{n}"))
        .find(|id| !text.contains(&format!("Id=\"{id}\"")))
        .expect("空きが必ずある");
    let entry = format!(r#"<Relationship Id="{id}" Type="{rel_type}" Target="{target}"/>"#);
    let updated = text.replace("</Relationships>", &format!("{entry}</Relationships>"));
    package.set_part(&rels_part, updated.into_bytes());
    Ok(id)
}

fn remove_relationship(package: &mut Package, source: &str, id: &str) -> Result<()> {
    let rels_part = rels_part_for(source);
    let text = xml::read_text(package, &rels_part)?;
    let needle = format!(r#"Id="{id}""#);
    let Some(start) = text.find(&needle) else {
        return Ok(());
    };
    let open = text[..start].rfind("<Relationship").unwrap_or(start);
    let close = text[start..].find("/>").map_or(start, |i| start + i + 2);
    let mut updated = text.clone();
    updated.replace_range(open..close, "");
    package.set_part(&rels_part, updated.into_bytes());
    Ok(())
}

fn add_content_type(package: &mut Package, part: &str, content_type: &str) -> Result<()> {
    let types = "[Content_Types].xml";
    let text = xml::read_text(package, types)?;
    if text.contains(&format!(r#"PartName="/{part}""#)) {
        return Ok(());
    }
    let entry = format!(r#"<Override PartName="/{part}" ContentType="{content_type}"/>"#);
    let updated = text.replace("</Types>", &format!("{entry}</Types>"));
    package.set_part(types, updated.into_bytes());
    Ok(())
}

fn next_part(package: &Package, prefix: &str, suffix: &str) -> String {
    (1..)
        .map(|n| format!("{prefix}{n}{suffix}"))
        .find(|part| !package.contains(part))
        .expect("空きが必ずある")
}

/// `xl/workbook.xml` から見た `xl/worksheets/sheet2.xml` → `worksheets/sheet2.xml`
fn relative_target(from: &str, to: &str) -> String {
    let depth = from.matches('/').count();
    let up = "../".repeat(depth.saturating_sub(1));
    let rest = to.split_once('/').map_or(to, |(_, rest)| rest);
    format!("{up}{rest}")
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
