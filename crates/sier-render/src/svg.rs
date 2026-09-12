//! 図形・画像・グループを SVG にする。
//!
//! 1 つのアンカー（シート上の配置単位）ごとに 1 枚の SVG を作る。SVG 内の座標はシート上の
//! ピクセル座標をそのまま使い、`viewBox` で図形のある範囲だけを切り出す。

use std::fmt::Write as _;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use sier_ooxml::color::{BaseColor, Color, ColorMod, Rgba};
use sier_ooxml::drawing::{
    Anchor, Anchored, EMU_PER_PX, Fill, Geometry, Group, LineEnd, Object, Picture, Shape, Transform,
};
use sier_ooxml::geometry::{self, FillMode, Segment};
use sier_ooxml::{Package, Theme};

use crate::grid::SheetGrid;
use crate::text::{self, Area, opacity_attr};

pub struct Context<'a> {
    pub package: &'a Package,
    pub theme: &'a Theme,
    pub warnings: Vec<String>,
}

/// 1 アンカー分の SVG と、シート上での範囲（px）。
pub struct Rendered {
    /// 図形の番号（xlsx の中での id）。編集のときに指す
    pub id: u32,
    pub name: String,
    /// `shape` `connector` `picture` `group` `unsupported`
    pub kind: &'static str,
    pub svg: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// シート上の図形の位置・大きさ（px）と回転・反転。
#[derive(Debug, Clone, Copy)]
struct Frame {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    rotation: f64,
    flip_h: bool,
    flip_v: bool,
}

impl Frame {
    fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// 図形内の座標（左上原点、反転・回転の前）をシート上の座標にする。
    fn map_point(self, x: f64, y: f64) -> (f64, f64) {
        let x = if self.flip_h { self.w - x } else { x };
        let y = if self.flip_v { self.h - y } else { y };
        let (cx, cy) = self.center();
        let (dx, dy) = (self.x + x - cx, self.y + y - cy);
        let (s, c) = self.rotation.to_radians().sin_cos();
        (cx + dx * c - dy * s, cy + dx * s + dy * c)
    }

    /// 回転後の外接矩形（左, 上, 右, 下）。
    fn bounds(&self) -> (f64, f64, f64, f64) {
        let (cx, cy) = self.center();
        let (s, c) = self.rotation.to_radians().sin_cos();
        let hw = (self.w / 2.0 * c).abs() + (self.h / 2.0 * s).abs();
        let hh = (self.w / 2.0 * s).abs() + (self.h / 2.0 * c).abs();
        (cx - hw, cy - hh, cx + hw, cy + hh)
    }
}

/// SVG に含める範囲（シート上の px）。吹き出しのしっぽなど、枠の外にはみ出す部分も含める。
struct Extent {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Extent {
    fn new(frame: Frame) -> Self {
        let (left, top, right, bottom) = frame.bounds();
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    fn add(&mut self, (x, y): (f64, f64), margin: f64) {
        self.left = self.left.min(x - margin);
        self.top = self.top.min(y - margin);
        self.right = self.right.max(x + margin);
        self.bottom = self.bottom.max(y + margin);
    }

    fn add_frame(&mut self, frame: Frame) {
        let (l, t, r, b) = frame.bounds();
        self.add((l, t), 0.0);
        self.add((r, b), 0.0);
    }
}

#[derive(Default)]
struct Defs {
    markers: Vec<(String, String)>,
}

pub fn render_anchored(anchored: &Anchored, grid: &SheetGrid, ctx: &mut Context) -> Rendered {
    let (id, name, kind, transform) = describe(&anchored.object);
    let frame = frame_for(anchored.anchor, transform, grid);

    let mut body = String::new();
    let mut defs = Defs::default();
    let mut extent = Extent::new(frame);
    render_object(
        &anchored.object,
        frame,
        ctx,
        &mut body,
        &mut defs,
        &mut extent,
    );

    let (l, t) = (
        (extent.left - 1.0).max(0.0).floor(),
        (extent.top - 1.0).max(0.0).floor(),
    );
    let (r, b) = ((extent.right + 1.0).ceil(), (extent.bottom + 1.0).ceil());
    let (width, height) = ((r - l).max(1.0), (b - t).max(1.0));

    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{l} {t} {width} {height}" width="{width}" height="{height}">"#
    );
    if !defs.markers.is_empty() {
        svg.push_str("<defs>");
        for (_, marker) in &defs.markers {
            svg.push_str(marker);
        }
        svg.push_str("</defs>");
    }
    svg.push_str(&body);
    svg.push_str("</svg>");

    Rendered {
        id,
        name,
        kind,
        svg,
        x: l,
        y: t,
        width,
        height,
    }
}

fn describe(object: &Object) -> (u32, String, &'static str, Option<Transform>) {
    match object {
        Object::Shape(s) => (
            s.id,
            s.name.clone(),
            if s.connector { "connector" } else { "shape" },
            s.transform,
        ),
        Object::Picture(p) => (p.id, p.name.clone(), "picture", p.transform),
        Object::Group(g) => (g.id, g.name.clone(), "group", Some(g.transform)),
        Object::Unsupported {
            id,
            name,
            transform,
            ..
        } => (*id, name.clone(), "unsupported", *transform),
    }
}

/// アンカーと `xfrm` から、シート上の枠を決める。
///
/// 位置はアンカー（セル基準）を正とし、大きさは `xfrm` を使う。Excel は 45〜135° 回転した図形の
/// アンカーを縦横入れ替えて保存するので、アンカーの中心に `xfrm` の大きさで置けば両方に対応できる。
fn frame_for(anchor: Anchor, transform: Option<Transform>, grid: &SheetGrid) -> Frame {
    let px = |emu: i64| emu as f64 / EMU_PER_PX;
    let (x, y, w, h) = match anchor {
        Anchor::TwoCell { from, to } => {
            let (x1, y1) = grid.point(from);
            let (x2, y2) = grid.point(to);
            (x1, y1, x2 - x1, y2 - y1)
        }
        Anchor::OneCell { from, ext } => {
            let (x1, y1) = grid.point(from);
            (x1, y1, px(ext.0), px(ext.1))
        }
        Anchor::Absolute { pos, ext } => (px(pos.0), px(pos.1), px(ext.0), px(ext.1)),
    };
    let Some(t) = transform else {
        return Frame {
            x,
            y,
            w,
            h,
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
        };
    };
    let (w2, h2) = (px(t.ext.0), px(t.ext.1));
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    Frame {
        x: cx - w2 / 2.0,
        y: cy - h2 / 2.0,
        w: w2,
        h: h2,
        rotation: t.rotation,
        flip_h: t.flip_h,
        flip_v: t.flip_v,
    }
}

fn render_object(
    object: &Object,
    frame: Frame,
    ctx: &mut Context,
    out: &mut String,
    defs: &mut Defs,
    extent: &mut Extent,
) {
    extent.add_frame(frame);
    match object {
        Object::Shape(shape) => render_shape(shape, frame, ctx, out, defs, extent),
        Object::Picture(picture) => render_picture(picture, frame, ctx, out),
        Object::Group(group) => render_group(group, frame, ctx, out, defs, extent),
        Object::Unsupported { kind, .. } => {
            let label = if kind == "chart" {
                "グラフ（表示未対応・データは保持）".to_owned()
            } else {
                format!("{kind}（表示未対応・データは保持）")
            };
            placeholder(out, frame, &label);
        }
    }
}

fn render_group(
    group: &Group,
    frame: Frame,
    ctx: &mut Context,
    out: &mut String,
    defs: &mut Defs,
    extent: &mut Extent,
) {
    // 子の座標系（chOff / chExt）からシート上のピクセルへの倍率
    let scale = |ext: i64, size: f64| {
        if ext == 0 {
            1.0 / EMU_PER_PX
        } else {
            size / ext as f64
        }
    };
    let sx = scale(group.child_ext.0, frame.w);
    let sy = scale(group.child_ext.1, frame.h);

    let closers = open_transforms(out, frame, true);
    for child in &group.children {
        let (_, _, _, transform) = describe(child);
        let t = transform.unwrap_or_default();
        let child_frame = Frame {
            x: frame.x + (t.off.0 - group.child_off.0) as f64 * sx,
            y: frame.y + (t.off.1 - group.child_off.1) as f64 * sy,
            w: t.ext.0 as f64 * sx,
            h: t.ext.1 as f64 * sy,
            rotation: t.rotation,
            flip_h: t.flip_h,
            flip_v: t.flip_v,
        };
        render_object(child, child_frame, ctx, out, defs, extent);
    }
    close_transforms(out, closers);
}

fn render_shape(
    shape: &Shape,
    frame: Frame,
    ctx: &mut Context,
    out: &mut String,
    defs: &mut Defs,
    extent: &mut Extent,
) {
    let theme = ctx.theme;
    let (def, adjust) = match &shape.geometry {
        Geometry::Preset { name, adjust } => match geometry::preset(name) {
            Some(def) => (def, adjust.as_slice()),
            None => {
                ctx.warnings
                    .push(format!("未知のプリセット形状 {name}（{}）", shape.name));
                (geometry::preset("rect").expect("rect は必ずある"), &[][..])
            }
        },
        Geometry::Custom(def) => (def, &[][..]),
    };
    let evaluated = def.evaluate(frame.w, frame.h, adjust);

    let style = shape.style.as_ref();
    let style_fill = style
        .filter(|s| s.fill.idx > 0)
        .and_then(|s| s.fill.color.as_ref())
        .map(|c| c.resolve(theme, None));
    let fill = match &shape.fill {
        Some(Fill::None) => None,
        Some(Fill::Solid(c)) => Some(c.resolve(theme, style_fill)),
        None => style_fill,
    };

    let style_line = style.filter(|s| s.line.idx > 0).map(|s| {
        (
            s.line.idx,
            s.line.color.as_ref().map(|c| c.resolve(theme, None)),
        )
    });
    let line_color = match &shape.line.fill {
        Some(Fill::None) => None,
        Some(Fill::Solid(c)) => Some(c.resolve(theme, style_line.and_then(|(_, c)| c))),
        None => style_line.and_then(|(_, c)| c),
    };
    let line_width_emu = shape
        .line
        .width
        .or_else(|| style_line.and_then(|(idx, _)| theme.line_width(idx)))
        .unwrap_or(9525);
    let stroke_width = (line_width_emu as f64 / EMU_PER_PX).max(0.5);

    let closers = open_transforms(out, frame, false);
    let flip_closers = open_flip(out, frame);
    for path in &evaluated.paths {
        let d = path_data(&path.segments, frame.x, frame.y);
        if d.is_empty() {
            continue;
        }
        let mut margin = 0.0;
        let _ = write!(out, r#"<path d="{d}""#);
        match fill.filter(|_| path.fill != FillMode::None) {
            Some(color) => {
                let color = adjust_fill(color, path.fill, theme);
                let _ = write!(
                    out,
                    r#" fill="{}"{}"#,
                    color.hex(),
                    opacity_attr("fill-opacity", color.a)
                );
            }
            None => out.push_str(r#" fill="none""#),
        }
        match line_color.filter(|_| path.stroke) {
            Some(color) => {
                let _ = write!(
                    out,
                    r#" stroke="{}" stroke-width="{stroke_width:.2}" stroke-linejoin="round"{}"#,
                    color.hex(),
                    opacity_attr("stroke-opacity", color.a)
                );
                if let Some(dash) = shape.line.dash.as_deref().and_then(dash_array) {
                    let scaled: Vec<String> = dash
                        .iter()
                        .map(|d| format!("{:.2}", d * stroke_width))
                        .collect();
                    let _ = write!(out, r#" stroke-dasharray="{}""#, scaled.join(" "));
                }
                let open = !path.segments.contains(&Segment::Close);
                for (end, attr) in [
                    (&shape.line.head, "marker-start"),
                    (&shape.line.tail, "marker-end"),
                ] {
                    if let (true, Some(end)) = (open, end) {
                        let (id, size) = defs.marker(end, color, stroke_width);
                        let _ = write!(out, r#" {attr}="url(#{id})""#);
                        margin = f64::max(margin, size);
                    }
                }
                margin = f64::max(margin, stroke_width);
            }
            None => out.push_str(r#" stroke="none""#),
        }
        out.push_str("/>");
        for point in segment_points(&path.segments) {
            extent.add(frame.map_point(point.0, point.1), margin);
        }
    }
    close_transforms(out, flip_closers);

    if let Some(body) = shape.text.as_ref().filter(|b| has_text(b)) {
        let r = evaluated.text_rect;
        // 反転した図形でも文字は反転しないが、文字の領域は反転に合わせる
        let (left, right) = if frame.flip_h {
            (frame.w - r.right, frame.w - r.left)
        } else {
            (r.left, r.right)
        };
        let (top, bottom) = if frame.flip_v {
            (frame.h - r.bottom, frame.h - r.top)
        } else {
            (r.top, r.bottom)
        };
        let area = Area {
            left: frame.x + left,
            top: frame.y + top,
            right: frame.x + right,
            bottom: frame.y + bottom,
        };
        let default_color = style
            .and_then(|s| s.font_color.as_ref())
            .map_or(Rgba::BLACK, |c| c.resolve(theme, None));
        let used = text::render(out, body, area, default_color, theme);
        // 文字は反転しないので、回転だけを考えて範囲に含める
        let unflipped = Frame {
            flip_h: false,
            flip_v: false,
            ..frame
        };
        for (x, y) in [
            (used.left, used.top),
            (used.right, used.top),
            (used.left, used.bottom),
            (used.right, used.bottom),
        ] {
            extent.add(unflipped.map_point(x - frame.x, y - frame.y), 4.0);
        }
    }
    close_transforms(out, closers);
}

fn has_text(body: &sier_ooxml::drawing::TextBody) -> bool {
    body.paragraphs
        .iter()
        .flat_map(|p| &p.runs)
        .any(|r| !r.text.trim().is_empty())
}

fn render_picture(picture: &Picture, frame: Frame, ctx: &mut Context, out: &mut String) {
    let data = picture
        .media
        .as_deref()
        .and_then(|part| Some((part, mime_type(part)?, ctx.package.read_part(part).ok()?)));
    let Some((_, mime, bytes)) = data else {
        let what = picture
            .media
            .as_deref()
            .and_then(|p| p.rsplit('.').next())
            .unwrap_or("?")
            .to_ascii_uppercase();
        ctx.warnings.push(format!(
            "画像 {} は形式 {what} のため表示できません",
            picture.name
        ));
        placeholder(
            out,
            frame,
            &format!("{what} 画像（表示未対応・データは保持）"),
        );
        return;
    };
    let closers = open_transforms(out, frame, true);
    let _ = write!(
        out,
        r#"<image x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" preserveAspectRatio="none" href="data:{mime};base64,{}"/>"#,
        frame.x,
        frame.y,
        frame.w,
        frame.h,
        BASE64.encode(bytes)
    );
    close_transforms(out, closers);
}

fn placeholder(out: &mut String, frame: Frame, label: &str) {
    let (cx, cy) = frame.center();
    let _ = write!(
        out,
        r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="#f5f5f5" stroke="#9e9e9e" stroke-dasharray="4 3"/><text x="{cx:.2}" y="{cy:.2}" text-anchor="middle" dominant-baseline="middle" font-size="12" fill="#616161" font-family="sans-serif">{}</text>"##,
        frame.x,
        frame.y,
        frame.w,
        frame.h,
        escape(label)
    );
}

fn mime_type(part: &str) -> Option<&'static str> {
    let ext = part.rsplit('.').next()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        // EMF / WMF（Visio などから貼り付けた図に多い）はブラウザで表示できない
        _ => return None,
    })
}

/// 回転（と、`with_flip` なら反転）の `<g>` を開き、閉じるべき数を返す。
fn open_transforms(out: &mut String, frame: Frame, with_flip: bool) -> usize {
    let mut count = 0;
    if frame.rotation != 0.0 {
        let (cx, cy) = frame.center();
        let _ = write!(
            out,
            r#"<g transform="rotate({:.3} {cx:.2} {cy:.2})">"#,
            frame.rotation
        );
        count += 1;
    }
    if with_flip {
        count += open_flip(out, frame);
    }
    count
}

fn open_flip(out: &mut String, frame: Frame) -> usize {
    if !frame.flip_h && !frame.flip_v {
        return 0;
    }
    let (cx, cy) = frame.center();
    let sx = if frame.flip_h { -1 } else { 1 };
    let sy = if frame.flip_v { -1 } else { 1 };
    let _ = write!(
        out,
        r#"<g transform="translate({cx:.2} {cy:.2}) scale({sx} {sy}) translate({:.2} {:.2})">"#,
        -cx, -cy
    );
    1
}

fn close_transforms(out: &mut String, count: usize) {
    for _ in 0..count {
        out.push_str("</g>");
    }
}

/// パスの頂点と制御点（はみ出し判定用）。
fn segment_points(segments: &[Segment]) -> impl Iterator<Item = (f64, f64)> + '_ {
    segments.iter().flat_map(|s| match *s {
        Segment::Move(x, y) | Segment::Line(x, y) | Segment::Arc { x, y, .. } => vec![(x, y)],
        Segment::Quad(x1, y1, x, y) => vec![(x1, y1), (x, y)],
        Segment::Cubic(x1, y1, x2, y2, x, y) => vec![(x1, y1), (x2, y2), (x, y)],
        Segment::Close => vec![],
    })
}

fn path_data(segments: &[Segment], dx: f64, dy: f64) -> String {
    let mut d = String::new();
    for s in segments {
        let _ = match *s {
            Segment::Move(x, y) => write!(d, "M{:.2} {:.2}", x + dx, y + dy),
            Segment::Line(x, y) => write!(d, "L{:.2} {:.2}", x + dx, y + dy),
            Segment::Arc {
                rx,
                ry,
                large,
                sweep,
                x,
                y,
            } => write!(
                d,
                "A{rx:.2} {ry:.2} 0 {} {} {:.2} {:.2}",
                u8::from(large),
                u8::from(sweep),
                x + dx,
                y + dy
            ),
            Segment::Quad(x1, y1, x, y) => write!(
                d,
                "Q{:.2} {:.2} {:.2} {:.2}",
                x1 + dx,
                y1 + dy,
                x + dx,
                y + dy
            ),
            Segment::Cubic(x1, y1, x2, y2, x, y) => write!(
                d,
                "C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
                x1 + dx,
                y1 + dy,
                x2 + dx,
                y2 + dy,
                x + dx,
                y + dy
            ),
            Segment::Close => write!(d, "Z"),
        };
    }
    d
}

/// 立体風の図形の面の明るさ（円柱の上面など）。
fn adjust_fill(color: Rgba, mode: FillMode, theme: &Theme) -> Rgba {
    let modifier = match mode {
        FillMode::Darken => ColorMod::Shade(0.6),
        FillMode::DarkenLess => ColorMod::Shade(0.8),
        FillMode::Lighten => ColorMod::Tint(0.6),
        FillMode::LightenLess => ColorMod::Tint(0.8),
        FillMode::Norm | FillMode::None => return color,
    };
    let c = Color {
        base: BaseColor::Rgb(color.r, color.g, color.b),
        mods: vec![modifier, ColorMod::Alpha(color.a)],
    };
    c.resolve(theme, None)
}

/// 破線の種類 → 線幅を 1 とした破線パターン。
fn dash_array(kind: &str) -> Option<&'static [f64]> {
    Some(match kind {
        "dash" => &[4.0, 3.0],
        "dot" => &[1.0, 3.0],
        "dashDot" => &[4.0, 3.0, 1.0, 3.0],
        "lgDash" => &[8.0, 3.0],
        "lgDashDot" => &[8.0, 3.0, 1.0, 3.0],
        "lgDashDotDot" => &[8.0, 3.0, 1.0, 3.0, 1.0, 3.0],
        "sysDash" => &[3.0, 1.0],
        "sysDot" => &[1.0, 1.0],
        "sysDashDot" => &[3.0, 1.0, 1.0, 1.0],
        "sysDashDotDot" => &[3.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        _ => return None,
    })
}

impl Defs {
    /// 矢印の `<marker>` を用意して、その ID と大きさ（px）を返す。
    fn marker(&mut self, end: &LineEnd, color: Rgba, stroke_width: f64) -> (String, f64) {
        let factor = |s: &str| match s {
            "sm" => 2.5,
            "lg" => 5.0,
            _ => 3.5,
        };
        let length = (factor(&end.length) * stroke_width).max(6.0);
        let width = (factor(&end.width) * stroke_width).max(6.0);
        let key = format!("{}-{length:.1}-{width:.1}-{}", end.kind, color.hex());
        let id = format!("m{}", key.replace(['.', '#'], "_"));
        if !self.markers.iter().any(|(k, _)| *k == key) {
            let fill = color.hex();
            let (shape, ref_x) = match end.kind.as_str() {
                "arrow" => (
                    format!(
                        r#"<path d="M1 1L10 5L1 9" fill="none" stroke="{fill}" stroke-width="1.5"/>"#
                    ),
                    9.0,
                ),
                "stealth" => (
                    format!(r#"<path d="M0 0L10 5L0 10L3 5Z" fill="{fill}"/>"#),
                    9.0,
                ),
                "diamond" => (
                    format!(r#"<path d="M0 5L5 0L10 5L5 10Z" fill="{fill}"/>"#),
                    5.0,
                ),
                "oval" => (
                    format!(r#"<circle cx="5" cy="5" r="5" fill="{fill}"/>"#),
                    5.0,
                ),
                _ => (format!(r#"<path d="M0 0L10 5L0 10Z" fill="{fill}"/>"#), 9.0),
            };
            self.markers.push((
                key,
                format!(
                    r#"<marker id="{id}" viewBox="0 0 10 10" refX="{ref_x}" refY="5" markerWidth="{length:.2}" markerHeight="{width:.2}" markerUnits="userSpaceOnUse" orient="auto-start-reverse">{shape}</marker>"#
                ),
            ));
        }
        (id, length.max(width))
    }
}

pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
