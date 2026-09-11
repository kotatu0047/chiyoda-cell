//! リレーションシップ（`_rels/*.rels`）。パーツ同士の参照を解決する。

use crate::xml::{self, children};
use crate::{Package, Result};

pub const REL_OFFICE_DOCUMENT: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";

#[derive(Debug, Clone)]
pub struct Relationship {
    pub id: String,
    pub rel_type: String,
    /// 解決済みのパーツ名（外部リンクの場合は元の URL のまま）
    pub target: String,
    pub external: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Relationships {
    pub items: Vec<Relationship>,
}

impl Relationships {
    /// `source` パーツのリレーションシップを読む。`.rels` が無ければ空。
    /// パッケージ全体のリレーションシップは `source` に空文字を渡す。
    pub fn read(package: &Package, source: &str) -> Result<Self> {
        let rels_part = rels_part_for(source);
        if !package.contains(&rels_part) {
            return Ok(Self::default());
        }
        let text = xml::read_text(package, &rels_part)?;
        let doc = xml::parse(&rels_part, &text)?;

        let items = children(doc.root_element(), "Relationship")
            .filter_map(|n| {
                let id = n.attribute("Id")?.to_owned();
                let rel_type = n.attribute("Type")?.to_owned();
                let raw_target = n.attribute("Target")?;
                let external = n.attribute("TargetMode") == Some("External");
                let target = if external {
                    raw_target.to_owned()
                } else {
                    resolve_target(source, raw_target)
                };
                Some(Relationship {
                    id,
                    rel_type,
                    target,
                    external,
                })
            })
            .collect();
        Ok(Self { items })
    }

    pub fn by_id(&self, id: &str) -> Option<&Relationship> {
        self.items.iter().find(|r| r.id == id)
    }

    pub fn by_type(&self, rel_type: &str) -> Option<&Relationship> {
        self.items.iter().find(|r| r.rel_type == rel_type)
    }

    /// 型 URI の末尾（`.../relationships/theme` → `theme`）で探す。
    /// Strict 形式では型 URI の前半が違うため、末尾で比べる。
    pub fn by_type_suffix(&self, suffix: &str) -> Option<&Relationship> {
        self.items
            .iter()
            .find(|r| r.rel_type.rsplit('/').next() == Some(suffix))
    }
}

/// `xl/worksheets/sheet1.xml` → `xl/worksheets/_rels/sheet1.xml.rels`
pub fn rels_part_for(source: &str) -> String {
    match source.rsplit_once('/') {
        Some((dir, file)) => format!("{dir}/_rels/{file}.rels"),
        None => format!("_rels/{source}.rels"),
    }
}

/// `source` パーツから見た相対パス `target` を、パッケージ内のパーツ名に直す。
pub fn resolve_target(source: &str, target: &str) -> String {
    if let Some(absolute) = target.strip_prefix('/') {
        return absolute.to_owned();
    }
    let mut segments: Vec<&str> = match source.rsplit_once('/') {
        Some((dir, _)) => dir.split('/').collect(),
        None => Vec::new(),
    };
    for segment in target.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            s => segments.push(s),
        }
    }
    segments.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rels_part_names() {
        assert_eq!(
            rels_part_for("xl/worksheets/sheet1.xml"),
            "xl/worksheets/_rels/sheet1.xml.rels"
        );
        assert_eq!(rels_part_for(""), "_rels/.rels");
    }

    #[test]
    fn targets_are_resolved_relative_to_the_source() {
        assert_eq!(
            resolve_target("xl/worksheets/sheet1.xml", "../drawings/drawing1.xml"),
            "xl/drawings/drawing1.xml"
        );
        assert_eq!(
            resolve_target("xl/workbook.xml", "worksheets/sheet1.xml"),
            "xl/worksheets/sheet1.xml"
        );
        assert_eq!(
            resolve_target("xl/workbook.xml", "/xl/styles.xml"),
            "xl/styles.xml"
        );
        assert_eq!(resolve_target("", "xl/workbook.xml"), "xl/workbook.xml");
    }
}
