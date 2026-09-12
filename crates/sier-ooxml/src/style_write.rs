//! セルの書式の書き込み。
//!
//! `styles.xml` にフォント・塗り・罫線・表示形式を足し（同じものがあれば使い回し）、
//! セルの `s` 属性をその番号に付け替える。セルの中身（値・数式）はそのまま残る。

use std::collections::BTreeMap;
use std::fmt::Write as _;

use roxmltree::Node;
use serde::{Deserialize, Serialize};

use crate::styles::{
    Alignment, Border, BorderLine, CellColor, CellColorBase, CellXf, Fill, Font, Stylesheet,
    Underline, VertAlign,
};
use crate::worksheet::{cell_ref, parse_cell_ref};
use crate::xml::{self, attr_u32, child, children};
use crate::{Error, Package, Result, Workbook};

/// 画面から渡される「そのセルの見た目」。色は `#rrggbb`。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CellStyleInput {
    pub font_name: Option<String>,
    /// pt
    pub font_size: Option<f64>,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    /// `single` / `double`
    pub underline: Option<String>,
    /// `superscript` / `subscript`
    pub vert_align: Option<String>,
    pub color: Option<String>,
    pub fill: Option<String>,
    pub border: BorderInput,
    /// Excel の名前のまま（`center` `right` など）
    pub h_align: Option<String>,
    pub v_align: Option<String>,
    pub wrap: bool,
    pub indent: u32,
    pub rotation: u32,
    pub number_format: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BorderInput {
    pub top: Option<BorderSideInput>,
    pub right: Option<BorderSideInput>,
    pub bottom: Option<BorderSideInput>,
    pub left: Option<BorderSideInput>,
    pub diagonal_down: Option<BorderSideInput>,
    pub diagonal_up: Option<BorderSideInput>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BorderSideInput {
    /// Excel の名前のまま（`thin` `medium` `double` など）
    pub style: String,
    pub color: String,
}

/// 1 つのセルの書式を変える指示。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StyleEdit {
    pub sheet: String,
    pub row: u32,
    pub col: u32,
    pub style: CellStyleInput,
}

/// 書式の変更を反映する。戻り値は書式を変えたセルの数。
pub fn apply_style_edits(package: &mut Package, edits: &[StyleEdit]) -> Result<usize> {
    if edits.is_empty() {
        return Ok(0);
    }
    let workbook = Workbook::read(package)?;
    let styles_part = styles_part(package, &workbook.part)?;
    let mut sheet_styles = Stylesheet::read(package, &styles_part)?;
    let mut appended = Appended::default();

    // まず必要な書式を用意し、セルごとの番号を決める
    let mut by_sheet: BTreeMap<&str, Vec<(u32, u32, u32)>> = BTreeMap::new();
    for edit in edits {
        let index = resolve_xf(&mut sheet_styles, &mut appended, &edit.style);
        by_sheet
            .entry(edit.sheet.as_str())
            .or_default()
            .push((edit.row, edit.col, index));
    }

    if appended.has_changes() {
        let text = xml::read_text(package, &styles_part)?;
        package.set_part(&styles_part, appended.write(&text)?.into_bytes());
    }

    let mut changed = 0;
    for (name, cells) in by_sheet {
        let sheet = workbook
            .sheets
            .iter()
            .find(|s| s.name == name)
            .ok_or_else(|| Error::Malformed {
                part: workbook.part.clone(),
                message: format!("シート {name} がありません"),
            })?;
        let text = xml::read_text(package, &sheet.part)?;
        let updated = set_cell_styles(&sheet.part, &text, &cells)?;
        package.set_part(&sheet.part, updated.into_bytes());
        changed += cells.len();
    }
    Ok(changed)
}

/// `styles.xml` のパーツ名。
fn styles_part(package: &Package, workbook_part: &str) -> Result<String> {
    let rels = crate::rels::Relationships::read(package, workbook_part)?;
    rels.by_type_suffix("styles")
        .map(|r| r.target.clone())
        .filter(|part| package.contains(part))
        .ok_or_else(|| Error::Malformed {
            part: workbook_part.to_owned(),
            message: "styles.xml がありません".into(),
        })
}

/// `styles.xml` に足す分。
#[derive(Default)]
struct Appended {
    fonts: Vec<String>,
    fills: Vec<String>,
    borders: Vec<String>,
    num_fmts: Vec<(u32, String)>,
    cell_xfs: Vec<String>,
}

impl Appended {
    fn has_changes(&self) -> bool {
        !self.fonts.is_empty()
            || !self.fills.is_empty()
            || !self.borders.is_empty()
            || !self.num_fmts.is_empty()
            || !self.cell_xfs.is_empty()
    }

    fn write(&self, text: &str) -> Result<String> {
        let mut out = text.to_owned();
        // 後ろの要素から足していく（前を足すと位置がずれるため、毎回探し直す）
        append_list(
            &mut out,
            "cellXfs",
            &self.cell_xfs.join(""),
            self.cell_xfs.len(),
        )?;
        append_list(
            &mut out,
            "borders",
            &self.borders.join(""),
            self.borders.len(),
        )?;
        append_list(&mut out, "fills", &self.fills.join(""), self.fills.len())?;
        append_list(&mut out, "fonts", &self.fonts.join(""), self.fonts.len())?;

        if !self.num_fmts.is_empty() {
            let added: String = self
                .num_fmts
                .iter()
                .map(|(id, code)| {
                    format!(r#"<numFmt numFmtId="{id}" formatCode="{}"/>"#, escape(code))
                })
                .collect();
            if out.contains("<numFmts") {
                append_list(&mut out, "numFmts", &added, self.num_fmts.len())?;
            } else {
                // numFmts がまだ無いので、いちばん前に作る
                let count = self.num_fmts.len();
                let list = format!(r#"<numFmts count="{count}">{added}</numFmts>"#);
                let at = out
                    .find("<fonts")
                    .ok_or_else(|| malformed("fonts がありません"))?;
                out.insert_str(at, &list);
            }
        }
        Ok(out)
    }
}

/// `<fonts count="3">…</fonts>` のような一覧に足し、`count` を増やす。
fn append_list(text: &mut String, name: &str, added: &str, count: usize) -> Result<()> {
    if added.is_empty() {
        return Ok(());
    }
    let open = format!("<{name}");
    let start = text
        .find(&open)
        .ok_or_else(|| malformed(&format!("{name} がありません")))?;
    let open_end = text[start..]
        .find('>')
        .map(|i| start + i + 1)
        .ok_or_else(|| malformed(&format!("{name} が壊れています")))?;

    // count 属性を増やす
    let header = &text[start..open_end];
    if let Some(at) = header.find("count=\"") {
        let value_start = start + at + "count=\"".len();
        let value_end = value_start
            + text[value_start..]
                .find('"')
                .ok_or_else(|| malformed("count が壊れています"))?;
        let current: usize = text[value_start..value_end].parse().unwrap_or(0);
        text.replace_range(value_start..value_end, &(current + count).to_string());
    }

    // 閉じタグの直前に足す
    let close = format!("</{name}>");
    let at = text
        .find(&close)
        .ok_or_else(|| malformed(&format!("{name} の閉じタグがありません")))?;
    text.insert_str(at, added);
    Ok(())
}

/// 指示された見た目に合う書式番号を探し、無ければ作る。
fn resolve_xf(styles: &mut Stylesheet, appended: &mut Appended, input: &CellStyleInput) -> u32 {
    let font = font_of(input);
    let font_id = find_or_append(
        &mut styles.fonts,
        &mut appended.fonts,
        font.clone(),
        font_xml(&font),
    );

    let fill = Fill {
        color: input.fill.as_deref().and_then(color_of),
    };
    let fill_id = if fill.color.is_none() {
        0
    } else {
        find_or_append(
            &mut styles.fills,
            &mut appended.fills,
            fill.clone(),
            fill_xml(&fill),
        )
    };

    let border = border_of(input);
    let border_id = find_or_append(
        &mut styles.borders,
        &mut appended.borders,
        border.clone(),
        border_xml(&border),
    );

    let num_fmt_id = number_format_id(styles, appended, input);
    let xf = CellXf {
        num_fmt_id,
        font_id,
        fill_id,
        border_id,
        alignment: alignment_of(input),
    };
    find_or_append(
        &mut styles.cell_xfs,
        &mut appended.cell_xfs,
        xf.clone(),
        xf_xml(&xf),
    ) as u32
}

/// 同じものがあればその番号、無ければ末尾に足してその番号。
fn find_or_append<T: PartialEq>(
    existing: &mut Vec<T>,
    appended: &mut Vec<String>,
    value: T,
    xml: String,
) -> usize {
    if let Some(index) = existing.iter().position(|e| *e == value) {
        return index;
    }
    existing.push(value);
    appended.push(xml);
    existing.len() - 1
}

fn number_format_id(
    styles: &mut Stylesheet,
    appended: &mut Appended,
    input: &CellStyleInput,
) -> u32 {
    let Some(code) = input.number_format.as_deref().filter(|c| *c != "General") else {
        return 0;
    };
    // 既にある書式（組み込み・独自）を探す
    for id in 0..400 {
        if styles.number_format(id).as_deref() == Some(code) {
            return id;
        }
    }
    let next = styles
        .num_fmts
        .keys()
        .copied()
        .chain(appended.num_fmts.iter().map(|(id, _)| *id))
        .filter(|id| *id >= 164)
        .max()
        .map_or(164, |id| id + 1);
    styles.num_fmts.insert(next, code.to_owned());
    appended.num_fmts.push((next, code.to_owned()));
    next
}

fn font_of(input: &CellStyleInput) -> Font {
    Font {
        name: input.font_name.clone(),
        size: input.font_size,
        bold: input.bold,
        italic: input.italic,
        underline: match input.underline.as_deref() {
            Some("double") => Some(Underline::Double),
            Some(_) => Some(Underline::Single),
            None => None,
        },
        strike: input.strike,
        color: input.color.as_deref().and_then(color_of),
        vert_align: match input.vert_align.as_deref() {
            Some("superscript") => Some(VertAlign::Superscript),
            Some("subscript") => Some(VertAlign::Subscript),
            _ => None,
        },
    }
}

fn border_of(input: &CellStyleInput) -> Border {
    let side = |side: &Option<BorderSideInput>| {
        side.as_ref().map(|s| BorderLine {
            style: s.style.clone(),
            color: color_of(&s.color),
        })
    };
    Border {
        left: side(&input.border.left),
        right: side(&input.border.right),
        top: side(&input.border.top),
        bottom: side(&input.border.bottom),
        diagonal_down: side(&input.border.diagonal_down),
        diagonal_up: side(&input.border.diagonal_up),
    }
}

fn alignment_of(input: &CellStyleInput) -> Alignment {
    Alignment {
        horizontal: input.h_align.clone(),
        vertical: input.v_align.clone(),
        wrap: input.wrap,
        shrink: false,
        indent: input.indent,
        rotation: input.rotation,
    }
}

fn color_of(hex: &str) -> Option<CellColor> {
    let value = u32::from_str_radix(hex.trim_start_matches('#'), 16).ok()?;
    Some(CellColor {
        base: CellColorBase::Rgb((value >> 16) as u8, (value >> 8) as u8, value as u8),
        tint: 0.0,
    })
}

fn color_xml(tag: &str, color: &Option<CellColor>) -> String {
    match color {
        Some(CellColor {
            base: CellColorBase::Rgb(r, g, b),
            ..
        }) => format!(r#"<{tag} rgb="FF{r:02X}{g:02X}{b:02X}"/>"#),
        _ => String::new(),
    }
}

fn font_xml(font: &Font) -> String {
    let mut out = String::from("<font>");
    if font.bold {
        out.push_str("<b/>");
    }
    if font.italic {
        out.push_str("<i/>");
    }
    if font.strike {
        out.push_str("<strike/>");
    }
    match font.underline {
        Some(Underline::Double) => out.push_str(r#"<u val="double"/>"#),
        Some(Underline::Single) => out.push_str("<u/>"),
        None => {}
    }
    match font.vert_align {
        Some(VertAlign::Superscript) => out.push_str(r#"<vertAlign val="superscript"/>"#),
        Some(VertAlign::Subscript) => out.push_str(r#"<vertAlign val="subscript"/>"#),
        None => {}
    }
    if let Some(size) = font.size {
        let _ = write!(out, r#"<sz val="{size}"/>"#);
    }
    out.push_str(&color_xml("color", &font.color));
    if let Some(name) = &font.name {
        let _ = write!(out, r#"<name val="{}"/>"#, escape(name));
    }
    out.push_str("</font>");
    out
}

fn fill_xml(fill: &Fill) -> String {
    match &fill.color {
        Some(_) => format!(
            r#"<fill><patternFill patternType="solid">{}<bgColor indexed="64"/></patternFill></fill>"#,
            color_xml("fgColor", &fill.color)
        ),
        None => r#"<fill><patternFill patternType="none"/></fill>"#.to_owned(),
    }
}

fn border_xml(border: &Border) -> String {
    let side = |name: &str, line: &Option<BorderLine>| match line {
        Some(line) => format!(
            r#"<{name} style="{}">{}</{name}>"#,
            escape(&line.style),
            color_xml("color", &line.color)
        ),
        None => format!("<{name}/>"),
    };
    let diagonal = border.diagonal_down.clone().or(border.diagonal_up.clone());
    let mut out = String::from("<border");
    if border.diagonal_down.is_some() {
        out.push_str(r#" diagonalDown="1""#);
    }
    if border.diagonal_up.is_some() {
        out.push_str(r#" diagonalUp="1""#);
    }
    out.push('>');
    out.push_str(&side("left", &border.left));
    out.push_str(&side("right", &border.right));
    out.push_str(&side("top", &border.top));
    out.push_str(&side("bottom", &border.bottom));
    out.push_str(&side("diagonal", &diagonal));
    out.push_str("</border>");
    out
}

fn xf_xml(xf: &CellXf) -> String {
    let a = &xf.alignment;
    let mut out = format!(
        r#"<xf numFmtId="{}" fontId="{}" fillId="{}" borderId="{}" xfId="0""#,
        xf.num_fmt_id, xf.font_id, xf.fill_id, xf.border_id
    );
    if xf.num_fmt_id != 0 {
        out.push_str(r#" applyNumberFormat="1""#);
    }
    if xf.font_id != 0 {
        out.push_str(r#" applyFont="1""#);
    }
    if xf.fill_id != 0 {
        out.push_str(r#" applyFill="1""#);
    }
    if xf.border_id != 0 {
        out.push_str(r#" applyBorder="1""#);
    }

    let mut alignment = String::new();
    if let Some(horizontal) = &a.horizontal {
        let _ = write!(alignment, r#" horizontal="{}""#, escape(horizontal));
    }
    if let Some(vertical) = &a.vertical {
        let _ = write!(alignment, r#" vertical="{}""#, escape(vertical));
    }
    if a.wrap {
        alignment.push_str(r#" wrapText="1""#);
    }
    if a.indent > 0 {
        let _ = write!(alignment, r#" indent="{}""#, a.indent);
    }
    if a.rotation > 0 {
        let _ = write!(alignment, r#" textRotation="{}""#, a.rotation);
    }
    if alignment.is_empty() {
        out.push_str("/>");
    } else {
        let _ = write!(out, r#" applyAlignment="1"><alignment{alignment}/></xf>"#);
    }
    out
}

/// セルの `s` 属性を付け替える（無ければセルを作る）。
fn set_cell_styles(part: &str, text: &str, cells: &[(u32, u32, u32)]) -> Result<String> {
    let document = xml::parse(part, text)?;
    let root = document.root_element();
    let data = child(root, "sheetData").ok_or_else(|| malformed("sheetData がありません"))?;

    let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    for (row_index, col_index, style) in cells {
        let row = children(data, "row").find(|r| attr_u32(*r, "r") == Some(row_index + 1));
        let Some(row) = row else {
            // 行ごと無い場合は、行番号の順に差し込む
            let new_row = format!(
                r#"<row r="{}"><c r="{}" s="{style}"/></row>"#,
                row_index + 1,
                cell_ref(*row_index, *col_index)
            );
            let next = children(data, "row")
                .find(|r| attr_u32(*r, "r").is_some_and(|r| r > row_index + 1));
            match next {
                Some(next) => edits.push((next.range().start..next.range().start, new_row)),
                None => edits.push(insert_at_end(data, new_row)),
            }
            continue;
        };

        let existing = children(row, "c").find(|c| {
            c.attribute("r")
                .and_then(parse_cell_ref)
                .is_some_and(|(_, col)| col == *col_index)
        });
        match existing {
            Some(cell) => match cell.attributes().find(|a| a.name() == "s") {
                Some(attribute) => edits.push((attribute.range(), format!(r#"s="{style}""#))),
                None => {
                    // 属性が無いので、`r="B3"` の直後に足す
                    let reference = cell
                        .attributes()
                        .find(|a| a.name() == "r")
                        .ok_or_else(|| malformed("セルに r 属性がありません"))?;
                    let at = reference.range().end;
                    edits.push((at..at, format!(r#" s="{style}""#)));
                }
            },
            None => {
                let new_cell = format!(
                    r#"<c r="{}" s="{style}"/>"#,
                    cell_ref(*row_index, *col_index)
                );
                let next = children(row, "c").find(|c| {
                    c.attribute("r")
                        .and_then(parse_cell_ref)
                        .is_some_and(|(_, col)| col > *col_index)
                });
                match next {
                    Some(next) => edits.push((next.range().start..next.range().start, new_cell)),
                    None => edits.push(insert_at_end(row, new_cell)),
                }
            }
        }
    }

    edits.sort_by_key(|(range, _)| range.start);
    let mut out = text.to_owned();
    for (range, replacement) in edits.into_iter().rev() {
        out.replace_range(range, &replacement);
    }
    Ok(out)
}

/// 要素の中身の末尾に差し込む（中身が無ければ、入れられる形に書き直す）。
fn insert_at_end(node: Node, inner: String) -> (std::ops::Range<usize>, String) {
    let range = node.range();
    if node.children().next().is_none() {
        let name = node.tag_name().name();
        let attributes: String = node
            .attributes()
            .map(|a| format!(" {}=\"{}\"", a.name(), escape(a.value())))
            .collect();
        return (range, format!("<{name}{attributes}>{inner}</{name}>"));
    }
    let close = format!("</{}", node.tag_name().name());
    let start = node.document().input_text()[range.start..range.end]
        .rfind(&close)
        .map_or(range.end, |i| range.start + i);
    (start..start, inner)
}

fn malformed(message: &str) -> Error {
    Error::Malformed {
        part: "xl/styles.xml".to_owned(),
        message: message.to_owned(),
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
