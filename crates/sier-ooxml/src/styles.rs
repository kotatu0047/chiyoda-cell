//! セルの書式（`xl/styles.xml`）。フォント・塗りつぶし・罫線・配置・表示形式。
//!
//! セルは `s` 属性で `cellXfs` の番号を指し、その中でフォント・塗り・罫線の番号を指す、という
//! 2 段の参照になっている。

use std::collections::HashMap;

use roxmltree::Node;

use crate::color::{BaseColor, Color, ColorMod, Rgba};
use crate::theme::Theme;
use crate::xml::{self, attr_bool, attr_f64, attr_u32, child, children};
use crate::{Package, Result};

#[derive(Debug, Clone, Default)]
pub struct Stylesheet {
    /// ファイル内で定義された表示形式（番号 → 書式文字列）
    pub num_fmts: HashMap<u32, String>,
    pub fonts: Vec<Font>,
    pub fills: Vec<Fill>,
    pub borders: Vec<Border>,
    /// セルが `s` 属性で指す書式の一覧
    pub cell_xfs: Vec<CellXf>,
    /// 独自の色パレット（古い形式の番号付きの色 `indexed` の置き換え）
    pub indexed_colors: Option<Vec<Rgba>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Font {
    pub name: Option<String>,
    /// pt
    pub size: Option<f64>,
    pub bold: bool,
    pub italic: bool,
    pub underline: Option<Underline>,
    pub strike: bool,
    pub color: Option<CellColor>,
    pub vert_align: Option<VertAlign>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Underline {
    Single,
    Double,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VertAlign {
    Superscript,
    Subscript,
}

/// 塗りつぶし。模様やグラデーションは代表の 1 色で近似する。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fill {
    pub color: Option<CellColor>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Border {
    pub left: Option<BorderLine>,
    pub right: Option<BorderLine>,
    pub top: Option<BorderLine>,
    pub bottom: Option<BorderLine>,
    /// 左上から右下への斜線
    pub diagonal_down: Option<BorderLine>,
    /// 左下から右上への斜線
    pub diagonal_up: Option<BorderLine>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BorderLine {
    /// `thin` `medium` `dashed` `double` など（Excel の名前のまま）
    pub style: String,
    pub color: Option<CellColor>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CellXf {
    pub num_fmt_id: u32,
    pub font_id: usize,
    pub fill_id: usize,
    pub border_id: usize,
    pub alignment: Alignment,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Alignment {
    /// `left` `center` `right` `justify` `distributed` など。`None` は標準（文字は左、数値は右）
    pub horizontal: Option<String>,
    /// `top` `center` `bottom` `justify` `distributed`。`None` は下揃え
    pub vertical: Option<String>,
    pub wrap: bool,
    pub shrink: bool,
    pub indent: u32,
    /// 文字の回転。0〜90 は反時計回り、91〜180 は時計回り（90 を引いた角度）、255 は縦書き
    pub rotation: u32,
}

/// SpreadsheetML の色。図形（DrawingML）の色とは書き方が違う。
#[derive(Debug, Clone, PartialEq)]
pub struct CellColor {
    pub base: CellColorBase,
    /// 明るさの補正（-1.0 で黒、1.0 で白に近づく）
    pub tint: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CellColorBase {
    Rgb(u8, u8, u8),
    /// テーマの色の番号（0 = 背景 1、1 = テキスト 1、…、4〜9 = アクセント 1〜6）
    Theme(u32),
    /// 古い形式のパレットの番号
    Indexed(u32),
    /// 自動（通常は黒）
    Auto,
}

impl Stylesheet {
    pub fn read(package: &Package, part: &str) -> Result<Self> {
        let text = xml::read_text(package, part)?;
        let doc = xml::parse(part, &text)?;
        let root = doc.root_element();

        let list = |name: &str| child(root, name);
        let num_fmts = list("numFmts")
            .map(|n| {
                children(n, "numFmt")
                    .filter_map(|f| {
                        Some((
                            attr_u32(f, "numFmtId")?,
                            f.attribute("formatCode")?.to_owned(),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let fonts = list("fonts")
            .map(|n| children(n, "font").map(parse_font).collect())
            .unwrap_or_default();
        let fills = list("fills")
            .map(|n| children(n, "fill").map(parse_fill).collect())
            .unwrap_or_default();
        let borders = list("borders")
            .map(|n| children(n, "border").map(parse_border).collect())
            .unwrap_or_default();
        let cell_xfs = list("cellXfs")
            .map(|n| children(n, "xf").map(parse_xf).collect())
            .unwrap_or_default();
        let indexed_colors = child(root, "colors")
            .and_then(|c| child(c, "indexedColors"))
            .map(|c| {
                children(c, "rgbColor")
                    .map(|n| {
                        n.attribute("rgb")
                            .and_then(parse_argb)
                            .map_or(Rgba::BLACK, |(r, g, b)| Rgba::opaque(r, g, b))
                    })
                    .collect()
            });

        Ok(Self {
            num_fmts,
            fonts,
            fills,
            borders,
            cell_xfs,
            indexed_colors,
        })
    }

    /// 表示形式の番号を書式文字列にする。組み込みの番号は日本語版 Excel の表示に合わせる。
    pub fn number_format(&self, id: u32) -> Option<String> {
        if let Some(code) = self.num_fmts.get(&id) {
            return Some(code.clone());
        }
        builtin_number_format(id).map(str::to_owned)
    }

    /// 色を実際の色にする。`None` は「指定なし（既定の色）」。
    pub fn resolve_color(&self, color: &CellColor, theme: &Theme) -> Option<Rgba> {
        let base = match &color.base {
            CellColorBase::Rgb(r, g, b) => Rgba::opaque(*r, *g, *b),
            CellColorBase::Theme(index) => theme.color(THEME_SLOTS.get(*index as usize)?),
            CellColorBase::Indexed(index) => self.indexed_color(*index)?,
            CellColorBase::Auto => return None,
        };
        Some(apply_tint(base, color.tint, theme))
    }

    fn indexed_color(&self, index: u32) -> Option<Rgba> {
        // 64 = システムの文字色、65 = システムの背景色（どちらも既定色として扱う）
        if index >= 64 {
            return None;
        }
        if let Some(custom) = &self.indexed_colors {
            return custom.get(index as usize).copied();
        }
        let rgb = DEFAULT_PALETTE[index as usize];
        Some(Rgba::opaque((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8))
    }
}

/// SpreadsheetML のテーマ色の番号順。DrawingML の並び（dk1, lt1, …）と前半 2 組が入れ替わっている。
const THEME_SLOTS: [&str; 12] = [
    "lt1", "dk1", "lt2", "dk2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6",
    "hlink", "folHlink",
];

/// tint は HSL の明るさを、負なら黒へ・正なら白へ寄せる。
fn apply_tint(base: Rgba, tint: f64, theme: &Theme) -> Rgba {
    if tint == 0.0 {
        return base;
    }
    let mods = if tint < 0.0 {
        vec![ColorMod::LumMod(1.0 + tint)]
    } else {
        vec![ColorMod::LumMod(1.0 - tint), ColorMod::LumOff(tint)]
    };
    Color {
        base: BaseColor::Rgb(base.r, base.g, base.b),
        mods,
    }
    .resolve(theme, None)
}

fn parse_argb(value: &str) -> Option<(u8, u8, u8)> {
    let hex = match value.len() {
        8 => &value[2..],
        6 => value,
        _ => return None,
    };
    let v = u32::from_str_radix(hex, 16).ok()?;
    Some(((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// `<color>` や `<tabColor>` のような色の要素を読む。
pub fn parse_cell_color(node: Node) -> Option<CellColor> {
    parse_color(node)
}

fn parse_color(node: Node) -> Option<CellColor> {
    let base = if attr_bool(node, "auto") == Some(true) {
        CellColorBase::Auto
    } else if let Some(rgb) = node.attribute("rgb").and_then(parse_argb) {
        CellColorBase::Rgb(rgb.0, rgb.1, rgb.2)
    } else if let Some(theme) = attr_u32(node, "theme") {
        CellColorBase::Theme(theme)
    } else if let Some(indexed) = attr_u32(node, "indexed") {
        CellColorBase::Indexed(indexed)
    } else {
        return None;
    };
    Some(CellColor {
        base,
        tint: attr_f64(node, "tint").unwrap_or(0.0),
    })
}

/// `<b/>` のような真偽値の要素。`val` が無ければ真。
fn flag(node: Node, name: &str) -> bool {
    child(node, name).is_some_and(|n| attr_bool(n, "val").unwrap_or(true))
}

fn parse_font(node: Node) -> Font {
    let val = |name| child(node, name).and_then(|n| n.attribute("val"));
    Font {
        name: val("name").map(str::to_owned),
        size: child(node, "sz").and_then(|n| attr_f64(n, "val")),
        bold: flag(node, "b"),
        italic: flag(node, "i"),
        underline: child(node, "u").and_then(|u| match u.attribute("val").unwrap_or("single") {
            "none" => None,
            "double" | "doubleAccounting" => Some(Underline::Double),
            _ => Some(Underline::Single),
        }),
        strike: flag(node, "strike"),
        color: child(node, "color").and_then(parse_color),
        vert_align: match val("vertAlign") {
            Some("superscript") => Some(VertAlign::Superscript),
            Some("subscript") => Some(VertAlign::Subscript),
            _ => None,
        },
    }
}

fn parse_fill(node: Node) -> Fill {
    if let Some(pattern) = child(node, "patternFill") {
        let kind = pattern.attribute("patternType").unwrap_or("none");
        let color = match kind {
            "none" => None,
            // 既定の塗り（fillId=1）は gray125 だが、実際のセルに使われることはまず無い
            "gray125" | "gray0625" => None,
            _ => child(pattern, "fgColor")
                .and_then(parse_color)
                .or_else(|| child(pattern, "bgColor").and_then(parse_color)),
        };
        return Fill { color };
    }
    if let Some(gradient) = child(node, "gradientFill") {
        let color = children(gradient, "stop")
            .next()
            .and_then(|s| child(s, "color"))
            .and_then(parse_color);
        return Fill { color };
    }
    Fill::default()
}

fn parse_border(node: Node) -> Border {
    let line = |name| {
        let n = child(node, name)?;
        let style = n.attribute("style")?;
        (style != "none").then(|| BorderLine {
            style: style.to_owned(),
            color: child(n, "color").and_then(parse_color),
        })
    };
    let diagonal = line("diagonal");
    Border {
        left: line("left").or_else(|| line("start")),
        right: line("right").or_else(|| line("end")),
        top: line("top"),
        bottom: line("bottom"),
        diagonal_down: diagonal
            .clone()
            .filter(|_| attr_bool(node, "diagonalDown") == Some(true)),
        diagonal_up: diagonal.filter(|_| attr_bool(node, "diagonalUp") == Some(true)),
    }
}

fn parse_xf(node: Node) -> CellXf {
    let id = |name| attr_u32(node, name).unwrap_or(0);
    let alignment = child(node, "alignment").map_or_else(Alignment::default, |a| Alignment {
        horizontal: a
            .attribute("horizontal")
            .filter(|h| *h != "general")
            .map(str::to_owned),
        vertical: a.attribute("vertical").map(str::to_owned),
        wrap: attr_bool(a, "wrapText").unwrap_or(false),
        shrink: attr_bool(a, "shrinkToFit").unwrap_or(false),
        indent: attr_u32(a, "indent").unwrap_or(0),
        rotation: attr_u32(a, "textRotation").unwrap_or(0),
    });
    CellXf {
        num_fmt_id: id("numFmtId"),
        font_id: id("fontId") as usize,
        fill_id: id("fillId") as usize,
        border_id: id("borderId") as usize,
        alignment,
    }
}

/// 組み込みの表示形式（ECMA-376 §18.8.30）。日付・時刻は日本語版 Excel の表示に合わせる。
fn builtin_number_format(id: u32) -> Option<&'static str> {
    Some(match id {
        0 => "General",
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        12 => "# ?/?",
        13 => "# ??/??",
        14 => "yyyy/m/d",
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => "yyyy/m/d h:mm",
        31 => r#"yyyy"年"m"月"d"日""#,
        32 => r#"h"時"mm"分""#,
        33 => r#"h"時"mm"分"ss"秒""#,
        34 | 52 | 55 => r#"yyyy"年"m"月""#,
        35 | 53 | 56 => r#"m"月"d"日""#,
        37 => "#,##0 ;(#,##0)",
        38 => "#,##0 ;[Red](#,##0)",
        39 => "#,##0.00;(#,##0.00)",
        40 => "#,##0.00;[Red](#,##0.00)",
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        47 => "mm:ss.0",
        48 => "##0.0E+0",
        49 => "@",
        // 和暦（令和など）は近似として西暦で表示する
        27..=30 | 36 | 50 | 51 | 54 | 57 | 58 => r#"yyyy"年"m"月"d"日""#,
        _ => return None,
    })
}

/// Excel 97〜2003 からの標準パレット（`indexed` 0〜63）。
const DEFAULT_PALETTE: [u32; 64] = [
    0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF, //
    0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF, //
    0x800000, 0x008000, 0x000080, 0x808000, 0x800080, 0x008080, 0xC0C0C0, 0x808080, //
    0x9999FF, 0x993366, 0xFFFFCC, 0xCCFFFF, 0x660066, 0xFF8080, 0x0066CC, 0xCCCCFF, //
    0x000080, 0xFF00FF, 0xFFFF00, 0x00FFFF, 0x800080, 0x800000, 0x008080, 0x0000FF, //
    0x00CCFF, 0xCCFFFF, 0xCCFFCC, 0xFFFF99, 0x99CCFF, 0xFF99CC, 0xCC99FF, 0xFFCC99, //
    0x3366FF, 0x33CCCC, 0x99CC00, 0xFFCC00, 0xFF9900, 0xFF6600, 0x666699, 0x969696, //
    0x003366, 0x339966, 0x003300, 0x333300, 0x993300, 0x993366, 0x333399, 0x333333, //
];

#[cfg(test)]
mod tests {
    use super::*;

    fn color(base: CellColorBase, tint: f64) -> CellColor {
        CellColor { base, tint }
    }

    #[test]
    fn theme_colors_use_spreadsheet_order() {
        let styles = Stylesheet::default();
        let theme = Theme::office();
        // 0 は背景 1（白）、1 はテキスト 1（黒）
        let white = styles.resolve_color(&color(CellColorBase::Theme(0), 0.0), &theme);
        let black = styles.resolve_color(&color(CellColorBase::Theme(1), 0.0), &theme);
        assert_eq!(white.map(|c| c.hex()), Some("#ffffff".into()));
        assert_eq!(black.map(|c| c.hex()), Some("#000000".into()));
    }

    #[test]
    fn tint_lightens_and_darkens() {
        let styles = Stylesheet::default();
        let theme = Theme::office();
        // 「テーマの色: 白、背景 1、黒 + 基本色 15%」は #d9d9d9
        let gray = styles
            .resolve_color(
                &color(CellColorBase::Theme(0), -0.149_998_474_074_526_2),
                &theme,
            )
            .unwrap();
        assert_eq!(gray.hex(), "#d9d9d9");
        let light = styles
            .resolve_color(&color(CellColorBase::Rgb(0, 0, 0), 0.5), &theme)
            .unwrap();
        assert_eq!(light.hex(), "#808080");
    }

    #[test]
    fn indexed_and_auto() {
        let styles = Stylesheet::default();
        let theme = Theme::office();
        let red = styles.resolve_color(&color(CellColorBase::Indexed(10), 0.0), &theme);
        assert_eq!(red.map(|c| c.hex()), Some("#ff0000".into()));
        assert_eq!(
            styles.resolve_color(&color(CellColorBase::Indexed(64), 0.0), &theme),
            None
        );
        assert_eq!(
            styles.resolve_color(&color(CellColorBase::Auto, 0.0), &theme),
            None
        );
    }

    #[test]
    fn builtin_formats() {
        let styles = Stylesheet::default();
        assert_eq!(styles.number_format(14).as_deref(), Some("yyyy/m/d"));
        assert_eq!(styles.number_format(3).as_deref(), Some("#,##0"));
        assert_eq!(styles.number_format(999), None);
    }
}
