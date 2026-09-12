//! ワークブック全体の情報（シート一覧・共有文字列・テーマ・既定フォント）。

use roxmltree::Node;

use crate::rels::{REL_OFFICE_DOCUMENT, Relationships};
use crate::styles::Stylesheet;
use crate::theme::Theme;
use crate::xml::{self, NS_R, child, children};
use crate::{Error, Package, Result};

#[derive(Debug, Clone)]
pub struct Workbook {
    /// ワークブック本体のパーツ名（通常 `xl/workbook.xml`）
    pub part: String,
    pub sheets: Vec<SheetRef>,
    pub shared_strings: Vec<String>,
    pub theme: Theme,
    pub styles: Stylesheet,
    pub default_font: Font,
}

#[derive(Debug, Clone)]
pub struct SheetRef {
    pub name: String,
    pub part: String,
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Font {
    pub name: String,
    /// pt
    pub size: f64,
}

impl Workbook {
    pub fn read(package: &Package) -> Result<Self> {
        let root_rels = Relationships::read(package, "")?;
        let part = root_rels
            .by_type(REL_OFFICE_DOCUMENT)
            .or_else(|| root_rels.by_type_suffix("officeDocument"))
            .map_or_else(|| "xl/workbook.xml".to_owned(), |r| r.target.clone());
        let rels = Relationships::read(package, &part)?;

        let text = xml::read_text(package, &part)?;
        let doc = xml::parse(&part, &text)?;
        let sheets_node = child(doc.root_element(), "sheets").ok_or_else(|| Error::Malformed {
            part: part.clone(),
            message: "sheets 要素がありません".into(),
        })?;
        let sheets = children(sheets_node, "sheet")
            .filter_map(|s| {
                let id = s.attribute((NS_R, "id"))?;
                Some(SheetRef {
                    name: s.attribute("name").unwrap_or("").to_owned(),
                    part: rels.by_id(id)?.target.clone(),
                    hidden: matches!(s.attribute("state"), Some("hidden" | "veryHidden")),
                })
            })
            .collect();

        let shared_strings = match rels.by_type_suffix("sharedStrings") {
            Some(r) if package.contains(&r.target) => read_shared_strings(package, &r.target)?,
            _ => Vec::new(),
        };
        let theme = match rels.by_type_suffix("theme") {
            Some(r) if package.contains(&r.target) => Theme::read(package, &r.target)?,
            _ => Theme::office(),
        };
        let styles = match rels.by_type_suffix("styles") {
            Some(r) if package.contains(&r.target) => Stylesheet::read(package, &r.target)?,
            _ => Stylesheet::default(),
        };
        // 既定のフォントは、フォント一覧の先頭（「標準」スタイルが使うもの）
        let first = styles.fonts.first();
        let default_font = Font {
            name: first
                .and_then(|f| f.name.clone())
                .unwrap_or_else(|| "Calibri".into()),
            size: first.and_then(|f| f.size).unwrap_or(11.0),
        };

        Ok(Self {
            part,
            sheets,
            shared_strings,
            theme,
            styles,
            default_font,
        })
    }
}

fn read_shared_strings(package: &Package, part: &str) -> Result<Vec<String>> {
    let text = xml::read_text(package, part)?;
    let doc = xml::parse(part, &text)?;
    Ok(children(doc.root_element(), "si").map(rich_text).collect())
}

/// `<si>` や `<is>` の文字列。ふりがな（`rPh`）は含めない。
pub(crate) fn rich_text(node: Node) -> String {
    let mut out = String::new();
    for c in node.children().filter(|c| c.is_element()) {
        match c.tag_name().name() {
            "t" => out.push_str(&xml::text_content(c)),
            "r" => {
                if let Some(t) = child(c, "t") {
                    out.push_str(&xml::text_content(t));
                }
            }
            _ => {}
        }
    }
    out
}
