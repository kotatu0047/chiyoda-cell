//! シート上の図形・画像（`xl/drawings/drawingN.xml`、DrawingML）。
//!
//! 表示に必要な情報だけを読み取る。書き戻しはパッケージ層がパーツごと保持するので、
//! ここで読み落とした要素（効果・3D など）も xlsx からは失われない。

use roxmltree::Node;

use crate::color::{Color, parse_color_child};
use crate::geometry::{GeometryDef, Guide, parse_guides};
use crate::rels::Relationships;
use crate::xml::{self, NS_R, attr_bool, attr_f64, attr_i64, attr_u32, child, elements, path};
use crate::{Package, Result};

/// 1 ピクセル（96 DPI）あたりの EMU。
pub const EMU_PER_PX: f64 = 9525.0;

#[derive(Debug, Clone, Default)]
pub struct Drawing {
    pub objects: Vec<Anchored>,
}

/// シートへの配置情報と、配置される図形。
#[derive(Debug, Clone)]
pub struct Anchored {
    pub anchor: Anchor,
    pub object: Object,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anchor {
    /// 左上と右下をセル位置で指定（Excel の既定）
    TwoCell { from: CellPoint, to: CellPoint },
    /// 左上をセル位置、大きさを EMU で指定
    OneCell { from: CellPoint, ext: (i64, i64) },
    /// 位置も大きさも EMU で指定
    Absolute { pos: (i64, i64), ext: (i64, i64) },
}

/// セル位置（0 始まりの行・列）と、そのセルの左上からのずれ（EMU）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellPoint {
    pub col: u32,
    pub col_off: i64,
    pub row: u32,
    pub row_off: i64,
}

/// 位置・大きさ（EMU）と回転（度）・反転。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Transform {
    pub off: (i64, i64),
    pub ext: (i64, i64),
    pub rotation: f64,
    pub flip_h: bool,
    pub flip_v: bool,
}

#[derive(Debug, Clone)]
pub enum Object {
    Shape(Box<Shape>),
    Picture(Picture),
    Group(Group),
    /// グラフなど、表示に対応していないもの
    Unsupported {
        id: u32,
        name: String,
        kind: String,
        transform: Option<Transform>,
    },
}

#[derive(Debug, Clone)]
pub struct Group {
    pub id: u32,
    pub name: String,
    pub transform: Transform,
    /// 子要素の座標系（子の位置はこの座標系で書かれている）
    pub child_off: (i64, i64),
    pub child_ext: (i64, i64),
    pub children: Vec<Object>,
}

#[derive(Debug, Clone)]
pub struct Shape {
    pub id: u32,
    pub name: String,
    /// コネクタ（線・矢印）
    pub connector: bool,
    pub text_box: bool,
    pub transform: Option<Transform>,
    pub geometry: Geometry,
    /// 図形に直接指定された塗り。`None` ならスタイル（テーマ）に従う
    pub fill: Option<Fill>,
    pub line: Line,
    pub style: Option<ShapeStyle>,
    pub text: Option<TextBody>,
}

#[derive(Debug, Clone)]
pub enum Geometry {
    Preset { name: String, adjust: Vec<Guide> },
    Custom(GeometryDef),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Fill {
    None,
    Solid(Color),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Line {
    /// 線幅（EMU）
    pub width: Option<i64>,
    pub fill: Option<Fill>,
    /// `dash` `sysDot` などの破線の種類
    pub dash: Option<String>,
    /// 始点側の矢印
    pub head: Option<LineEnd>,
    /// 終点側の矢印
    pub tail: Option<LineEnd>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LineEnd {
    /// `triangle` `arrow` `stealth` `diamond` `oval`
    pub kind: String,
    /// `sm` `med` `lg`
    pub width: String,
    pub length: String,
}

/// 図形の既定スタイル。テーマの線・塗り・文字色を参照する。
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeStyle {
    pub line: StyleRef,
    pub fill: StyleRef,
    pub font_color: Option<Color>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StyleRef {
    /// テーマのスタイル一覧の番号（0 = なし）
    pub idx: u32,
    pub color: Option<Color>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextBody {
    pub anchor: VerticalAnchor,
    /// 内側の余白（左・上・右・下、EMU）
    pub insets: [i64; 4],
    pub wrap: bool,
    pub paragraphs: Vec<Paragraph>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalAnchor {
    Top,
    Middle,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Paragraph {
    pub align: Align,
    pub runs: Vec<Run>,
    /// 段落末尾の文字サイズ（pt）。空行の高さに使う
    pub end_size: Option<f64>,
}

/// 同じ書式が続く文字の並び。改行（`a:br`）は `"\n"` の Run として表す。
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub text: String,
    /// 文字サイズ（pt）
    pub size: Option<f64>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub color: Option<Color>,
    pub font: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Picture {
    pub id: u32,
    pub name: String,
    pub transform: Option<Transform>,
    /// 画像データのパーツ名（`xl/media/image1.png` など）
    pub media: Option<String>,
    pub line: Line,
}

impl Drawing {
    pub fn read(package: &Package, part: &str) -> Result<Self> {
        let rels = Relationships::read(package, part)?;
        let text = xml::read_text(package, part)?;
        let doc = xml::parse(part, &text)?;

        let objects = elements(doc.root_element())
            .map(unwrap_alternate)
            .filter_map(|n| parse_anchored(n, &rels))
            .collect();
        Ok(Self { objects })
    }
}

/// `mc:AlternateContent` なら、新しい機能向けの中身（`mc:Choice`）を取り出す。
fn unwrap_alternate<'a, 'i>(node: Node<'a, 'i>) -> Node<'a, 'i> {
    if node.tag_name().name() != "AlternateContent" {
        return node;
    }
    child(node, "Choice")
        .or_else(|| child(node, "Fallback"))
        .and_then(|c| elements(c).next())
        .unwrap_or(node)
}

fn parse_anchored(node: Node, rels: &Relationships) -> Option<Anchored> {
    let anchor = match node.tag_name().name() {
        "twoCellAnchor" => Anchor::TwoCell {
            from: parse_cell_point(child(node, "from")?),
            to: parse_cell_point(child(node, "to")?),
        },
        "oneCellAnchor" => Anchor::OneCell {
            from: parse_cell_point(child(node, "from")?),
            ext: parse_ext(child(node, "ext")?),
        },
        "absoluteAnchor" => {
            let pos = child(node, "pos")?;
            Anchor::Absolute {
                pos: (attr_i64(pos, "x")?, attr_i64(pos, "y")?),
                ext: parse_ext(child(node, "ext")?),
            }
        }
        _ => return None,
    };
    let object = elements(node)
        .map(unwrap_alternate)
        .find_map(|n| parse_object(n, rels))?;
    Some(Anchored { anchor, object })
}

fn parse_cell_point(node: Node) -> CellPoint {
    let number = |name| {
        child(node, name)
            .and_then(|n| n.text())
            .and_then(|t| t.trim().parse::<i64>().ok())
            .unwrap_or(0)
    };
    CellPoint {
        col: number("col").max(0) as u32,
        col_off: number("colOff"),
        row: number("row").max(0) as u32,
        row_off: number("rowOff"),
    }
}

fn parse_ext(node: Node) -> (i64, i64) {
    (
        attr_i64(node, "cx").unwrap_or(0),
        attr_i64(node, "cy").unwrap_or(0),
    )
}

fn parse_object(node: Node, rels: &Relationships) -> Option<Object> {
    match node.tag_name().name() {
        "sp" => Some(Object::Shape(Box::new(parse_shape(node, false)))),
        "cxnSp" => Some(Object::Shape(Box::new(parse_shape(node, true)))),
        "pic" => Some(Object::Picture(parse_picture(node, rels))),
        "grpSp" => Some(Object::Group(parse_group(node, rels))),
        "graphicFrame" => {
            let uri = path(node, &["graphic", "graphicData"])
                .and_then(|g| g.attribute("uri"))
                .unwrap_or("");
            let kind = if uri.ends_with("/chart") {
                "chart".to_owned()
            } else {
                uri.rsplit('/').next().unwrap_or("graphicFrame").to_owned()
            };
            Some(Object::Unsupported {
                id: non_visual_id(node),
                name: non_visual_name(node),
                kind,
                transform: child(node, "xfrm").map(parse_transform),
            })
        }
        _ => None,
    }
}

/// `nvSpPr/cNvPr` などにある図形の番号。
fn non_visual_id(node: Node) -> u32 {
    non_visual_props(node)
        .and_then(|n| attr_u32(n, "id"))
        .unwrap_or(0)
}

/// `nvSpPr/cNvPr` などにある図形名。
fn non_visual_name(node: Node) -> String {
    non_visual_props(node)
        .and_then(|n| n.attribute("name"))
        .unwrap_or("")
        .to_owned()
}

fn non_visual_props<'a, 'i>(node: Node<'a, 'i>) -> Option<Node<'a, 'i>> {
    elements(node)
        .find(|n| n.tag_name().name().starts_with("nv"))
        .and_then(|nv| child(nv, "cNvPr"))
}

fn parse_transform(node: Node) -> Transform {
    let off = child(node, "off").map_or((0, 0), |o| {
        (attr_i64(o, "x").unwrap_or(0), attr_i64(o, "y").unwrap_or(0))
    });
    let ext = child(node, "ext").map_or((0, 0), parse_ext);
    Transform {
        off,
        ext,
        rotation: attr_f64(node, "rot").unwrap_or(0.0) / 60_000.0,
        flip_h: attr_bool(node, "flipH").unwrap_or(false),
        flip_v: attr_bool(node, "flipV").unwrap_or(false),
    }
}

fn parse_shape(node: Node, connector: bool) -> Shape {
    let sp_pr = child(node, "spPr");
    let text_box = elements(node)
        .find(|n| n.tag_name().name() == "nvSpPr")
        .and_then(|nv| child(nv, "cNvSpPr"))
        .and_then(|c| attr_bool(c, "txBox"))
        .unwrap_or(false);

    Shape {
        id: non_visual_id(node),
        name: non_visual_name(node),
        connector,
        text_box,
        transform: sp_pr.and_then(|p| child(p, "xfrm")).map(parse_transform),
        geometry: sp_pr.map_or_else(default_geometry, parse_geometry),
        fill: sp_pr.and_then(parse_fill),
        line: sp_pr
            .and_then(|p| child(p, "ln"))
            .map(parse_line)
            .unwrap_or_default(),
        style: child(node, "style").map(parse_style),
        text: child(node, "txBody").map(parse_text_body),
    }
}

fn default_geometry() -> Geometry {
    Geometry::Preset {
        name: "rect".to_owned(),
        adjust: Vec::new(),
    }
}

fn parse_geometry(sp_pr: Node) -> Geometry {
    if let Some(prst) = child(sp_pr, "prstGeom") {
        return Geometry::Preset {
            name: prst.attribute("prst").unwrap_or("rect").to_owned(),
            adjust: child(prst, "avLst").map(parse_guides).unwrap_or_default(),
        };
    }
    if let Some(cust) = child(sp_pr, "custGeom") {
        return Geometry::Custom(GeometryDef::parse(cust));
    }
    default_geometry()
}

/// `spPr` 直下の塗り指定。指定が無ければ `None`。
fn parse_fill(parent: Node) -> Option<Fill> {
    elements(parent).find_map(|n| match n.tag_name().name() {
        "noFill" => Some(Fill::None),
        "solidFill" => parse_color_child(n).map(Fill::Solid),
        // グラデーションは今のところ最初の色で塗る（近似）
        "gradFill" => path(n, &["gsLst", "gs"])
            .and_then(parse_color_child)
            .map(Fill::Solid),
        "pattFill" => child(n, "fgClr")
            .and_then(parse_color_child)
            .map(Fill::Solid),
        // 画像での塗りつぶしなどは未対応
        "blipFill" | "grpFill" => Some(Fill::None),
        _ => None,
    })
}

fn parse_line(ln: Node) -> Line {
    let end = |name| {
        let n = child(ln, name)?;
        let kind = n.attribute("type").unwrap_or("none");
        (kind != "none").then(|| LineEnd {
            kind: kind.to_owned(),
            width: n.attribute("w").unwrap_or("med").to_owned(),
            length: n.attribute("len").unwrap_or("med").to_owned(),
        })
    };
    Line {
        width: attr_i64(ln, "w"),
        fill: parse_fill(ln),
        dash: child(ln, "prstDash")
            .and_then(|d| d.attribute("val"))
            .map(str::to_owned),
        head: end("headEnd"),
        tail: end("tailEnd"),
    }
}

fn parse_style(style: Node) -> ShapeStyle {
    let style_ref = |name| {
        child(style, name).map_or(
            StyleRef {
                idx: 0,
                color: None,
            },
            |n| StyleRef {
                idx: attr_u32(n, "idx").unwrap_or(0),
                color: parse_color_child(n),
            },
        )
    };
    ShapeStyle {
        line: style_ref("lnRef"),
        fill: style_ref("fillRef"),
        font_color: child(style, "fontRef").and_then(parse_color_child),
    }
}

fn parse_text_body(tx: Node) -> TextBody {
    let body = child(tx, "bodyPr");
    let inset = |name, default| body.and_then(|b| attr_i64(b, name)).unwrap_or(default);
    TextBody {
        anchor: match body.and_then(|b| b.attribute("anchor")) {
            Some("ctr") => VerticalAnchor::Middle,
            Some("b") => VerticalAnchor::Bottom,
            _ => VerticalAnchor::Top,
        },
        insets: [
            inset("lIns", 91_440),
            inset("tIns", 45_720),
            inset("rIns", 91_440),
            inset("bIns", 45_720),
        ],
        wrap: body.and_then(|b| b.attribute("wrap")) != Some("none"),
        paragraphs: crate::xml::children(tx, "p").map(parse_paragraph).collect(),
    }
}

fn parse_paragraph(p: Node) -> Paragraph {
    let align = match child(p, "pPr").and_then(|n| n.attribute("algn")) {
        Some("ctr") => Align::Center,
        Some("r") => Align::Right,
        _ => Align::Left,
    };
    let runs = elements(p)
        .filter_map(|n| match n.tag_name().name() {
            "r" | "fld" => Some(parse_run(
                child(n, "rPr"),
                child(n, "t").map(xml::text_content).unwrap_or_default(),
            )),
            "br" => Some(parse_run(child(n, "rPr"), "\n".to_owned())),
            _ => None,
        })
        .collect();
    Paragraph {
        align,
        runs,
        end_size: child(p, "endParaRPr")
            .and_then(|n| attr_f64(n, "sz"))
            .map(|sz| sz / 100.0),
    }
}

fn parse_run(r_pr: Option<Node>, text: String) -> Run {
    let flag = |name| r_pr.and_then(|n| attr_bool(n, name)).unwrap_or(false);
    let font = r_pr.and_then(|n| {
        ["ea", "latin"]
            .iter()
            .filter_map(|name| child(n, name)?.attribute("typeface"))
            .find(|face| !face.starts_with('+'))
            .map(str::to_owned)
    });
    Run {
        text,
        size: r_pr.and_then(|n| attr_f64(n, "sz")).map(|sz| sz / 100.0),
        bold: flag("b"),
        italic: flag("i"),
        underline: r_pr
            .and_then(|n| n.attribute("u"))
            .is_some_and(|u| u != "none"),
        color: r_pr
            .and_then(|n| child(n, "solidFill"))
            .and_then(parse_color_child),
        font,
    }
}

fn parse_picture(node: Node, rels: &Relationships) -> Picture {
    let sp_pr = child(node, "spPr");
    let media = path(node, &["blipFill", "blip"])
        .and_then(|b| b.attribute((NS_R, "embed")))
        .and_then(|id| rels.by_id(id))
        .filter(|r| !r.external)
        .map(|r| r.target.clone());
    Picture {
        id: non_visual_id(node),
        name: non_visual_name(node),
        transform: sp_pr.and_then(|p| child(p, "xfrm")).map(parse_transform),
        media,
        line: sp_pr
            .and_then(|p| child(p, "ln"))
            .map(parse_line)
            .unwrap_or_default(),
    }
}

fn parse_group(node: Node, rels: &Relationships) -> Group {
    let xfrm = child(node, "grpSpPr").and_then(|p| child(p, "xfrm"));
    let transform = xfrm.map(parse_transform).unwrap_or_default();
    let point = |name, default: (i64, i64)| {
        xfrm.and_then(|x| child(x, name))
            .map_or(default, |n| match name {
                "chExt" => parse_ext(n),
                _ => (attr_i64(n, "x").unwrap_or(0), attr_i64(n, "y").unwrap_or(0)),
            })
    };
    Group {
        id: non_visual_id(node),
        name: non_visual_name(node),
        transform,
        child_off: point("chOff", transform.off),
        child_ext: point("chExt", transform.ext),
        children: elements(node)
            .map(unwrap_alternate)
            .filter_map(|n| parse_object(n, rels))
            .collect(),
    }
}
