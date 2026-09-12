//! 図形の編集（移動・大きさ・文字・削除・追加）。
//!
//! 図形の XML を作り直さず、変えるところだけを書き換える。効果や 3D など、本アプリが
//! 読み取らない設定もそのまま残る。

use std::collections::BTreeMap;

use roxmltree::Node;
use serde::{Deserialize, Serialize};

use crate::rels::{Relationships, rels_part_for};
use crate::xml::{self, attr_u32, child, elements};
use crate::{Error, Package, Result, Workbook};

/// 1 ピクセルあたりの EMU。
const EMU_PER_PX: f64 = 9525.0;

/// 図形への 1 つの指示。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DrawingEdit {
    /// 位置と大きさを変える
    Move {
        sheet: String,
        id: u32,
        anchor: AnchorInput,
    },
    /// 図形の中の文字を書き換える
    SetText {
        sheet: String,
        id: u32,
        text: String,
    },
    /// 塗りと線の色を変える
    SetStyle {
        sheet: String,
        id: u32,
        /// `#rrggbb`、空文字は「なし」、省略は今のまま
        fill: Option<String>,
        line: Option<String>,
        /// 線の太さ（px）
        line_width: Option<f64>,
    },
    Delete {
        sheet: String,
        id: u32,
    },
    /// 新しい図形を足す
    Insert {
        sheet: String,
        shape: NewShape,
    },
}

impl DrawingEdit {
    fn sheet(&self) -> &str {
        match self {
            DrawingEdit::Move { sheet, .. }
            | DrawingEdit::SetText { sheet, .. }
            | DrawingEdit::SetStyle { sheet, .. }
            | DrawingEdit::Delete { sheet, .. }
            | DrawingEdit::Insert { sheet, .. } => sheet,
        }
    }
}

/// セル基準の配置（左上と右下）と、見た目の大きさ。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnchorInput {
    pub from: CellPointInput,
    pub to: CellPointInput,
    /// px
    pub width: f64,
    /// px
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CellPointInput {
    pub col: u32,
    /// そのセルの左からのずれ（px）
    pub col_offset: f64,
    pub row: u32,
    /// そのセルの上からのずれ（px）
    pub row_offset: f64,
}

/// 新しく足す図形。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewShape {
    /// `rect` `roundRect` `ellipse` `rightArrow` などのプリセット名
    pub preset: String,
    pub text: String,
    pub anchor: AnchorInput,
}

/// 図形の編集を反映する。戻り値は変更した図形の数。
pub fn apply_drawing_edits(package: &mut Package, edits: &[DrawingEdit]) -> Result<usize> {
    if edits.is_empty() {
        return Ok(0);
    }
    let workbook = Workbook::read(package)?;

    let mut by_sheet: BTreeMap<&str, Vec<&DrawingEdit>> = BTreeMap::new();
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
        let part = drawing_part(package, &sheet.part)?;
        let text = xml::read_text(package, &part)?;
        let updated = apply_to_drawing(&part, &text, &edits)?;
        package.set_part(&part, updated.into_bytes());
        changed += edits.len();
    }
    Ok(changed)
}

/// シートの図形パーツ。無ければ作る。
fn drawing_part(package: &mut Package, sheet_part: &str) -> Result<String> {
    let rels = Relationships::read(package, sheet_part)?;
    if let Some(drawing) = rels.by_type_suffix("drawing")
        && package.contains(&drawing.target)
    {
        return Ok(drawing.target.clone());
    }

    // 新しい図形パーツを作り、シートから参照する
    let part = next_drawing_part(package);
    package.set_part(
        &part,
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing""#,
            r#" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"></xdr:wsDr>"#
        )
        .as_bytes()
        .to_vec(),
    );

    let relationship_id = add_sheet_relationship(package, sheet_part, &part)?;
    add_drawing_element(package, sheet_part, &relationship_id)?;
    add_content_type(package, &part)?;
    Ok(part)
}

fn next_drawing_part(package: &Package) -> String {
    (1..)
        .map(|n| format!("xl/drawings/drawing{n}.xml"))
        .find(|part| !package.contains(part))
        .expect("空きが必ずある")
}

/// シートのリレーションに図形パーツを足し、その ID を返す。
fn add_sheet_relationship(
    package: &mut Package,
    sheet_part: &str,
    drawing_part: &str,
) -> Result<String> {
    const TYPE: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing";
    let rels_part = rels_part_for(sheet_part);
    let target = relative_target(sheet_part, drawing_part);

    let (text, id) = if package.contains(&rels_part) {
        let text = xml::read_text(package, &rels_part)?;
        let next = (1..)
            .map(|n| format!("rId{n}"))
            .find(|id| !text.contains(&format!("Id=\"{id}\"")))
            .expect("空きが必ずある");
        let entry = format!(r#"<Relationship Id="{next}" Type="{TYPE}" Target="{target}"/>"#);
        (
            text.replace("</Relationships>", &format!("{entry}</Relationships>")),
            next,
        )
    } else {
        let id = "rId1".to_owned();
        let text = format!(
            concat!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
                r#"<Relationship Id="{}" Type="{}" Target="{}"/></Relationships>"#
            ),
            id, TYPE, target
        );
        (text, id)
    };
    package.set_part(&rels_part, text.into_bytes());
    Ok(id)
}

/// `xl/worksheets/sheet1.xml` から見た `xl/drawings/drawing1.xml` → `../drawings/drawing1.xml`
fn relative_target(from: &str, to: &str) -> String {
    let depth = from.matches('/').count();
    let up = "../".repeat(depth.saturating_sub(1));
    let rest = to.split_once('/').map_or(to, |(_, rest)| rest);
    format!("{up}{rest}")
}

/// シートの XML に `<drawing r:id="..."/>` を足す。
fn add_drawing_element(package: &mut Package, sheet_part: &str, id: &str) -> Result<()> {
    let text = xml::read_text(package, sheet_part)?;
    if text.contains("<drawing ") {
        return Ok(());
    }
    let element = format!(
        r#"<drawing xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="{id}"/>"#
    );
    let updated = text.replace("</worksheet>", &format!("{element}</worksheet>"));
    package.set_part(sheet_part, updated.into_bytes());
    Ok(())
}

fn add_content_type(package: &mut Package, part: &str) -> Result<()> {
    let types = "[Content_Types].xml";
    let text = xml::read_text(package, types)?;
    if text.contains(part) {
        return Ok(());
    }
    let entry = format!(
        r#"<Override PartName="/{part}" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/>"#
    );
    let updated = text.replace("</Types>", &format!("{entry}</Types>"));
    package.set_part(types, updated.into_bytes());
    Ok(())
}

fn apply_to_drawing(part: &str, text: &str, edits: &[&DrawingEdit]) -> Result<String> {
    let document = xml::parse(part, text)?;
    let root = document.root_element();
    let mut rewrites: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    let mut next_id = max_id(root) + 1;

    for edit in edits {
        match edit {
            DrawingEdit::Insert { shape, .. } => {
                let xml = new_anchor(shape, next_id);
                next_id += 1;
                // 末尾（`</xdr:wsDr>` の直前）に足す
                let close = text
                    .rfind("</xdr:wsDr>")
                    .or_else(|| text.rfind("</wsDr>"))
                    .ok_or_else(|| Error::Malformed {
                        part: part.to_owned(),
                        message: "wsDr の閉じタグがありません".into(),
                    })?;
                rewrites.push((close..close, xml));
            }
            DrawingEdit::Delete { id, .. } => {
                if let Some(anchor) = anchor_of(root, *id) {
                    rewrites.push((anchor.range(), String::new()));
                }
            }
            DrawingEdit::Move { id, anchor, .. } => {
                let Some(node) = anchor_of(root, *id) else {
                    continue;
                };
                if let Some(from) = child(node, "from") {
                    rewrites.push((from.range(), cell_point_xml("from", &anchor.from)));
                }
                if let Some(to) = child(node, "to") {
                    rewrites.push((to.range(), cell_point_xml("to", &anchor.to)));
                }
                // 大きさは xfrm にも書かれている
                if let Some(object) = object_of(root, *id)
                    && let Some(extent) = find_extent(object)
                {
                    rewrites.push((
                        extent.range(),
                        format!(
                            r#"<a:ext cx="{}" cy="{}"/>"#,
                            emu(anchor.width),
                            emu(anchor.height)
                        ),
                    ));
                }
            }
            DrawingEdit::SetStyle {
                id,
                fill,
                line,
                line_width,
                ..
            } => {
                let Some(object) = object_of(root, *id) else {
                    continue;
                };
                let Some(properties) = child(object, "spPr") else {
                    continue;
                };
                rewrites.extend(style_rewrites(
                    properties,
                    fill.as_deref(),
                    line.as_deref(),
                    *line_width,
                ));
            }
            DrawingEdit::SetText {
                id, text: value, ..
            } => {
                let Some(object) = object_of(root, *id) else {
                    continue;
                };
                let Some(body) = child(object, "txBody") else {
                    continue;
                };
                rewrites.push((body.range(), text_body_xml(body, value)));
            }
        }
    }

    rewrites.sort_by_key(|(range, _)| range.start);
    let mut out = text.to_owned();
    for (range, replacement) in rewrites.into_iter().rev() {
        out.replace_range(range, &replacement);
    }
    Ok(out)
}

/// その図形を含む配置（アンカー）の要素。
fn anchor_of<'a>(root: Node<'a, 'a>, id: u32) -> Option<Node<'a, 'a>> {
    let object = object_of(root, id)?;
    object
        .ancestors()
        .find(|n| n.tag_name().name().ends_with("CellAnchor") || n.has_tag_name("absoluteAnchor"))
}

/// 図形そのもの（`xdr:sp` など）。
fn object_of<'a>(root: Node<'a, 'a>, id: u32) -> Option<Node<'a, 'a>> {
    root.descendants()
        .find(|n| n.has_tag_name("cNvPr") && attr_u32(*n, "id") == Some(id))?
        .ancestors()
        .find(|n| {
            matches!(
                n.tag_name().name(),
                "sp" | "pic" | "grpSp" | "cxnSp" | "graphicFrame"
            )
        })
}

fn max_id(root: Node) -> u32 {
    root.descendants()
        .filter(|n| n.has_tag_name("cNvPr"))
        .filter_map(|n| attr_u32(n, "id"))
        .max()
        .unwrap_or(1)
}

/// `a:ext`（大きさ）。グループの場合は外側のものを使う。
fn find_extent<'a>(object: Node<'a, 'a>) -> Option<Node<'a, 'a>> {
    let properties = elements(object).find(|n| {
        matches!(
            n.tag_name().name(),
            "spPr" | "grpSpPr" | "xfrm" | "graphicFrame"
        )
    })?;
    let xfrm = if properties.has_tag_name("xfrm") {
        properties
    } else {
        child(properties, "xfrm")?
    };
    child(xfrm, "ext")
}

fn cell_point_xml(name: &str, point: &CellPointInput) -> String {
    format!(
        "<xdr:{name}><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:{name}>",
        point.col,
        emu(point.col_offset),
        point.row,
        emu(point.row_offset)
    )
}

/// 文字を入れ替える。見た目の設定（`bodyPr`）と、1 つ目の文字の書式は残す。
fn text_body_xml(body: Node, text: &str) -> String {
    let body_pr = child(body, "bodyPr")
        .map(|n| source_of(n).to_owned())
        .unwrap_or_else(|| r#"<a:bodyPr rtlCol="0" anchor="ctr"/>"#.to_owned());
    let run_properties = body
        .descendants()
        .find(|n| n.has_tag_name("rPr"))
        .map(|n| source_of(n).to_owned())
        .unwrap_or_else(|| r#"<a:rPr lang="ja-JP" sz="1100"/>"#.to_owned());
    let alignment = body
        .descendants()
        .find(|n| n.has_tag_name("pPr"))
        .map(|n| source_of(n).to_owned())
        .unwrap_or_default();

    let paragraphs: String = text
        .split('\n')
        .map(|line| {
            if line.is_empty() {
                format!("<a:p>{alignment}</a:p>")
            } else {
                format!(
                    "<a:p>{alignment}<a:r>{run_properties}<a:t>{}</a:t></a:r></a:p>",
                    escape(line)
                )
            }
        })
        .collect();
    format!("<xdr:txBody>{body_pr}<a:lstStyle/>{paragraphs}</xdr:txBody>")
}

/// 塗りと線の書き換え。`spPr` の中の該当部分だけを差し替える。
fn style_rewrites(
    properties: Node,
    fill: Option<&str>,
    line: Option<&str>,
    line_width: Option<f64>,
) -> Vec<(std::ops::Range<usize>, String)> {
    let mut rewrites = Vec::new();

    // 塗り（既にあるものを差し替え、無ければ図形の形の直後に入れる）
    if let Some(fill) = fill {
        let new_fill = match fill {
            "" => "<a:noFill/>".to_owned(),
            color => format!(
                r#"<a:solidFill><a:srgbClr val="{}"/></a:solidFill>"#,
                hex(color)
            ),
        };
        let existing: Vec<Node> = elements(properties)
            .filter(|n| {
                matches!(
                    n.tag_name().name(),
                    "noFill" | "solidFill" | "gradFill" | "pattFill" | "blipFill" | "grpFill"
                )
            })
            .collect();
        match existing.split_first() {
            Some((first, rest)) => {
                rewrites.push((first.range(), new_fill));
                for node in rest {
                    rewrites.push((node.range(), String::new()));
                }
            }
            None => {
                let at = elements(properties)
                    .find(|n| matches!(n.tag_name().name(), "prstGeom" | "custGeom"))
                    .map_or(properties.range().start, |n| n.range().end);
                rewrites.push((at..at, new_fill));
            }
        }
    }

    // 線
    if line.is_some() || line_width.is_some() {
        let existing = child(properties, "ln");
        let width = line_width
            .map(|px| format!(r#" w="{}""#, (px * EMU_PER_PX).round() as i64))
            .or_else(|| {
                existing
                    .and_then(|n| n.attribute("w"))
                    .map(|w| format!(r#" w="{w}""#))
            })
            .unwrap_or_default();
        let is_fill = |name: &str| matches!(name, "noFill" | "solidFill" | "gradFill" | "pattFill");
        let color = match line {
            Some("") => "<a:noFill/>".to_owned(),
            Some(color) => format!(
                r#"<a:solidFill><a:srgbClr val="{}"/></a:solidFill>"#,
                hex(color)
            ),
            None => String::new(),
        };
        // 破線や矢印など、色以外の設定は残す
        let keep: String = existing
            .map(|n| {
                elements(n)
                    .filter(|c| line.is_none() || !is_fill(c.tag_name().name()))
                    .map(|c| source_of(c).to_owned())
                    .collect()
            })
            .unwrap_or_default();
        let new_line = format!("<a:ln{width}>{color}{keep}</a:ln>");
        match existing {
            Some(node) => rewrites.push((node.range(), new_line)),
            None => {
                let at = elements(properties)
                    .last()
                    .map_or(properties.range().start, |n| n.range().end);
                rewrites.push((at..at, new_line));
            }
        }
    }
    rewrites
}

/// `#rrggbb` → `RRGGBB`
fn hex(color: &str) -> String {
    color.trim_start_matches('#').to_uppercase()
}

/// もとの XML のその部分の文字列。
fn source_of<'a>(node: Node<'a, 'a>) -> &'a str {
    let range = node.range();
    &node.document().input_text()[range]
}

/// 新しい図形（Excel の既定のスタイル）。
fn new_anchor(shape: &NewShape, id: u32) -> String {
    let text = if shape.text.is_empty() {
        String::new()
    } else {
        let paragraphs: String = shape
            .text
            .split('\n')
            .map(|line| {
                format!(
                    r#"<a:p><a:pPr algn="ctr"/><a:r><a:rPr lang="ja-JP" sz="1100"/><a:t>{}</a:t></a:r></a:p>"#,
                    escape(line)
                )
            })
            .collect();
        format!(
            r#"<xdr:txBody><a:bodyPr rtlCol="0" anchor="ctr"/><a:lstStyle/>{paragraphs}</xdr:txBody>"#
        )
    };

    format!(
        concat!(
            "<xdr:twoCellAnchor>{from}{to}",
            r#"<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="{id}" name="図形 {id}"/><xdr:cNvSpPr/></xdr:nvSpPr>"#,
            r#"<xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>"#,
            r#"<a:prstGeom prst="{preset}"><a:avLst/></a:prstGeom></xdr:spPr>"#,
            r#"<xdr:style><a:lnRef idx="2"><a:schemeClr val="accent1"><a:shade val="50000"/></a:schemeClr></a:lnRef>"#,
            r#"<a:fillRef idx="1"><a:schemeClr val="accent1"/></a:fillRef>"#,
            r#"<a:effectRef idx="0"><a:schemeClr val="accent1"/></a:effectRef>"#,
            r#"<a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></xdr:style>"#,
            "{text}</xdr:sp><xdr:clientData/></xdr:twoCellAnchor>"
        ),
        from = cell_point_xml("from", &shape.anchor.from),
        to = cell_point_xml("to", &shape.anchor.to),
        id = id,
        cx = emu(shape.anchor.width),
        cy = emu(shape.anchor.height),
        preset = escape(&shape.preset),
        text = text
    )
}

fn emu(pixels: f64) -> i64 {
    (pixels * EMU_PER_PX).round() as i64
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
