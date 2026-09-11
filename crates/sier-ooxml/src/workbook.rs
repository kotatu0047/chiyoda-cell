//! ワークブック全体の情報（シート一覧・共有文字列・テーマ・既定フォント）。

use roxmltree::Node;

use crate::rels::{REL_OFFICE_DOCUMENT, Relationships};
use crate::theme::Theme;
use crate::xml::{self, NS_R, attr_f64, child, children, path};
use crate::{Error, Package, Result};

#[derive(Debug, Clone)]
pub struct Workbook {
    /// ワークブック本体のパーツ名（通常 `xl/workbook.xml`）
    pub part: String,
    pub sheets: Vec<SheetRef>,
    pub shared_strings: Vec<String>,
    pub theme: Theme,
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
        let default_font = match rels.by_type_suffix("styles") {
            Some(r) if package.contains(&r.target) => read_default_font(package, &r.target)?,
            _ => None,
        }
        .unwrap_or(Font {
            name: "Calibri".into(),
            size: 11.0,
        });

        Ok(Self {
            part,
            sheets,
            shared_strings,
            theme,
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

fn read_default_font(package: &Package, part: &str) -> Result<Option<Font>> {
    let text = xml::read_text(package, part)?;
    let doc = xml::parse(part, &text)?;
    let Some(font) = path(doc.root_element(), &["fonts", "font"]) else {
        return Ok(None);
    };
    Ok(Some(Font {
        name: child(font, "name")
            .and_then(|n| n.attribute("val"))
            .unwrap_or("Calibri")
            .to_owned(),
        size: child(font, "sz")
            .and_then(|n| attr_f64(n, "val"))
            .unwrap_or(11.0),
    }))
}
