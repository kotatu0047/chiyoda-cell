//! roxmltree を使うときの小さな補助関数。
//!
//! OOXML は名前空間の接頭辞（`a:` `xdr:` など）がファイルごとに違いうるので、
//! 要素はローカル名で探す。名前空間が意味を持つ属性（`r:id` など）だけ名前空間付きで読む。

use roxmltree::{Document, Node};

use crate::{Error, Package, Result};

pub(crate) const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// パーツを読み込んで UTF-8 文字列にする（BOM は取り除く）。
pub(crate) fn read_text(package: &Package, part: &str) -> Result<String> {
    let bytes = package.read_part(part)?;
    let text = String::from_utf8(bytes).map_err(|e| Error::Xml {
        part: part.to_owned(),
        message: format!("UTF-8 ではありません: {e}"),
    })?;
    Ok(text
        .strip_prefix('\u{feff}')
        .map(str::to_owned)
        .unwrap_or(text))
}

pub(crate) fn parse<'a>(part: &str, text: &'a str) -> Result<Document<'a>> {
    Document::parse(text).map_err(|e| Error::Xml {
        part: part.to_owned(),
        message: e.to_string(),
    })
}

/// ローカル名が `name` の最初の子要素。
pub(crate) fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children()
        .find(|c| c.is_element() && c.tag_name().name() == name)
}

/// ローカル名が `name` のすべての子要素。
pub(crate) fn children<'a, 'i>(
    node: Node<'a, 'i>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children()
        .filter(move |c| c.is_element() && c.tag_name().name() == name)
}

/// 要素の子要素（テキストやコメントを除く）。
pub(crate) fn elements<'a, 'i>(node: Node<'a, 'i>) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children().filter(|c| c.is_element())
}

/// `a/b/c` のように子要素をたどる。
pub(crate) fn path<'a, 'i>(node: Node<'a, 'i>, names: &[&str]) -> Option<Node<'a, 'i>> {
    names.iter().try_fold(node, |n, name| child(n, name))
}

pub(crate) fn attr_f64(node: Node, name: &str) -> Option<f64> {
    node.attribute(name)?.trim().parse().ok()
}

pub(crate) fn attr_i64(node: Node, name: &str) -> Option<i64> {
    node.attribute(name)?.trim().parse().ok()
}

pub(crate) fn attr_u32(node: Node, name: &str) -> Option<u32> {
    node.attribute(name)?.trim().parse().ok()
}

/// OOXML の真偽値属性（`1` / `true` / `0` / `false`）。
pub(crate) fn attr_bool(node: Node, name: &str) -> Option<bool> {
    match node.attribute(name)? {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}

/// 要素の直下と子孫のテキストをすべて連結する。
pub(crate) fn text_content(node: Node) -> String {
    node.descendants()
        .filter(|n| n.is_text())
        .filter_map(|n| n.text())
        .collect()
}

/// 開始タグの属性だけを書き換える（`None` は削除、無い名前は末尾に追加）。
///
/// 保持型の書き換えなので、ほかの属性は並びも値もそのまま残す。
pub(crate) fn rewrite_attributes(
    text: &str,
    node: Node,
    updates: &[(&str, Option<String>)],
) -> String {
    let start = node.range().start;
    let open_end = text[start..]
        .find('>')
        .map_or(node.range().end, |i| start + i + 1);
    let self_closing = text[start..open_end].ends_with("/>");

    let mut attributes = String::new();
    for attribute in node.attributes() {
        if updates.iter().any(|(name, _)| *name == attribute.name()) {
            continue;
        }
        // もとの書き方（`r:id` のような接頭辞や引用符）をそのまま写す
        attributes.push(' ');
        attributes.push_str(&text[attribute.range()]);
    }
    for (name, value) in updates {
        if let Some(value) = value {
            attributes.push_str(&format!(r#" {name}="{}""#, escape(value)));
        }
    }

    let tag = format!(
        "<{}{attributes}{}>",
        node.tag_name().name(),
        if self_closing { "/" } else { "" }
    );
    let mut out = text.to_owned();
    out.replace_range(start..open_end, &tag);
    out
}

/// 子要素を、その要素の中身の先頭に入れる（`<x/>` のときは開き直す）。
pub(crate) fn insert_first_child(text: &str, node: Node, content: &str) -> String {
    let start = node.range().start;
    let open_end = text[start..]
        .find('>')
        .map_or(node.range().end, |i| start + i + 1);
    let open = &text[start..open_end];

    let mut out = text.to_owned();
    if let Some(without_slash) = open.strip_suffix("/>") {
        let reopened = format!(
            "{}>{content}</{}>",
            without_slash.trim_end(),
            node.tag_name().name()
        );
        out.replace_range(start..open_end, &reopened);
    } else {
        out.insert_str(open_end, content);
    }
    out
}

/// XML の属性値・テキストに入れられる形にする。
pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
