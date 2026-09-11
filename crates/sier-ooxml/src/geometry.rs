//! 図形の形（DrawingML のジオメトリ）。
//!
//! Excel の図形は約 190 種類の「プリセット形状」と、自由に描いた「ユーザー定義形状」から成る。
//! どちらも同じ仕組み（調整値 `avLst` → ガイド数式 `gdLst` → パス `pathLst`）で記述されるので、
//! その記述を解釈する汎用のエンジンを 1 つ持てば全種類を描ける。
//!
//! プリセットの定義は ECMA-376 付属の `presetShapeDefinitions.xml`（`data/` に同梱）を使う。

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};
use std::sync::OnceLock;

use roxmltree::Node;

use crate::xml::{attr_bool, attr_f64, child, children, elements};

/// DrawingML の角度の単位（1 度 = 60000）。
const ANGLE_UNIT: f64 = 60_000.0;

/// ガイド（名前付きの数式）。例: `name="x1" fmla="*/ w adj1 100000"`
#[derive(Debug, Clone, PartialEq)]
pub struct Guide {
    pub name: String,
    pub formula: String,
}

#[derive(Debug, Clone, Default)]
pub struct GeometryDef {
    adjust: Vec<Guide>,
    guides: Vec<Guide>,
    text_rect: Option<[String; 4]>,
    paths: Vec<PathDef>,
}

#[derive(Debug, Clone)]
struct PathDef {
    /// パス独自の座標系の幅・高さ。指定があれば図形の大きさに合わせて拡大縮小する
    size: Option<(f64, f64)>,
    fill: FillMode,
    stroke: bool,
    commands: Vec<CommandDef>,
}

#[derive(Debug, Clone)]
enum CommandDef {
    Move(PointDef),
    Line(PointDef),
    Arc {
        wr: String,
        hr: String,
        start: String,
        sweep: String,
    },
    Quad(PointDef, PointDef),
    Cubic(PointDef, PointDef, PointDef),
    Close,
}

#[derive(Debug, Clone)]
struct PointDef {
    x: String,
    y: String,
}

/// パスの塗り方。立体風の図形（円柱など）は面ごとに明るさを変える。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillMode {
    None,
    Norm,
    Lighten,
    LightenLess,
    Darken,
    DarkenLess,
}

/// 計算済みのパス。座標は図形の左上を原点としたピクセル。
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub fill: FillMode,
    pub stroke: bool,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Segment {
    Move(f64, f64),
    Line(f64, f64),
    /// SVG の円弧コマンドと同じ意味（半径・大円弧フラグ・時計回りフラグ・終点）
    Arc {
        rx: f64,
        ry: f64,
        large: bool,
        sweep: bool,
        x: f64,
        y: f64,
    },
    Quad(f64, f64, f64, f64),
    Cubic(f64, f64, f64, f64, f64, f64),
    Close,
}

/// 図形内の文字を置く領域（図形の左上を原点としたピクセル）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextRect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Evaluated {
    pub paths: Vec<Path>,
    pub text_rect: TextRect,
}

/// プリセット形状の定義を名前で引く（`rect` `wedgeRoundRectCallout` など）。
pub fn preset(name: &str) -> Option<&'static GeometryDef> {
    static PRESETS: OnceLock<HashMap<String, GeometryDef>> = OnceLock::new();
    PRESETS
        .get_or_init(|| {
            let text = include_str!("../data/presetShapeDefinitions.xml");
            let doc = roxmltree::Document::parse(text).expect("同梱のプリセット定義が壊れている");
            elements(doc.root_element())
                .map(|n| (n.tag_name().name().to_owned(), GeometryDef::parse(n)))
                .collect()
        })
        .get(name)
}

pub fn parse_guides(list: Node) -> Vec<Guide> {
    children(list, "gd")
        .filter_map(|gd| {
            Some(Guide {
                name: gd.attribute("name")?.to_owned(),
                formula: gd.attribute("fmla")?.to_owned(),
            })
        })
        .collect()
}

impl GeometryDef {
    /// `avLst` `gdLst` `rect` `pathLst` を子に持つ要素（プリセット定義や `a:custGeom`）を読む。
    pub fn parse(node: Node) -> Self {
        let adjust = child(node, "avLst").map(parse_guides).unwrap_or_default();
        let guides = child(node, "gdLst").map(parse_guides).unwrap_or_default();
        let text_rect = child(node, "rect")
            .map(|r| ["l", "t", "r", "b"].map(|a| r.attribute(a).unwrap_or("0").to_owned()));
        let paths = child(node, "pathLst")
            .map(|list| children(list, "path").map(parse_path).collect())
            .unwrap_or_default();
        Self {
            adjust,
            guides,
            text_rect,
            paths,
        }
    }

    /// 幅 `w`・高さ `h`（ピクセル）の図形としてパスを計算する。
    /// `overrides` は図形側で指定された調整値（`a:prstGeom/a:avLst`）。
    pub fn evaluate(&self, w: f64, h: f64, overrides: &[Guide]) -> Evaluated {
        let mut vars = builtin_variables(w, h);
        for guide in &self.adjust {
            let formula = overrides
                .iter()
                .find(|o| o.name == guide.name)
                .map_or(guide.formula.as_str(), |o| o.formula.as_str());
            let value = evaluate_formula(formula, &vars);
            vars.insert(guide.name.clone(), value);
        }
        for guide in &self.guides {
            let value = evaluate_formula(&guide.formula, &vars);
            vars.insert(guide.name.clone(), value);
        }

        let paths = self
            .paths
            .iter()
            .map(|p| evaluate_path(p, w, h, &vars))
            .collect();

        let text_rect = match &self.text_rect {
            Some([l, t, r, b]) => TextRect {
                left: operand(l, &vars),
                top: operand(t, &vars),
                right: operand(r, &vars),
                bottom: operand(b, &vars),
            },
            None => TextRect {
                left: 0.0,
                top: 0.0,
                right: w,
                bottom: h,
            },
        };

        Evaluated { paths, text_rect }
    }
}

fn parse_path(node: Node) -> PathDef {
    let size = match (attr_f64(node, "w"), attr_f64(node, "h")) {
        (Some(w), Some(h)) if w > 0.0 && h > 0.0 => Some((w, h)),
        _ => None,
    };
    let fill = match node.attribute("fill") {
        Some("none") => FillMode::None,
        Some("lighten") => FillMode::Lighten,
        Some("lightenLess") => FillMode::LightenLess,
        Some("darken") => FillMode::Darken,
        Some("darkenLess") => FillMode::DarkenLess,
        _ => FillMode::Norm,
    };
    let stroke = attr_bool(node, "stroke").unwrap_or(true);

    let point = |n: Node| PointDef {
        x: n.attribute("x").unwrap_or("0").to_owned(),
        y: n.attribute("y").unwrap_or("0").to_owned(),
    };
    let points = |n: Node| children(n, "pt").map(point).collect::<Vec<_>>();

    let commands = elements(node)
        .filter_map(|c| {
            Some(match c.tag_name().name() {
                "moveTo" => CommandDef::Move(points(c).into_iter().next()?),
                "lnTo" => CommandDef::Line(points(c).into_iter().next()?),
                "arcTo" => CommandDef::Arc {
                    wr: c.attribute("wR")?.to_owned(),
                    hr: c.attribute("hR")?.to_owned(),
                    start: c.attribute("stAng")?.to_owned(),
                    sweep: c.attribute("swAng")?.to_owned(),
                },
                "quadBezTo" => {
                    let [a, b] = <[PointDef; 2]>::try_from(points(c)).ok()?;
                    CommandDef::Quad(a, b)
                }
                "cubicBezTo" => {
                    let [a, b, d] = <[PointDef; 3]>::try_from(points(c)).ok()?;
                    CommandDef::Cubic(a, b, d)
                }
                "close" => CommandDef::Close,
                _ => return None,
            })
        })
        .collect();

    PathDef {
        size,
        fill,
        stroke,
        commands,
    }
}

fn builtin_variables(w: f64, h: f64) -> HashMap<String, f64> {
    let ss = w.min(h);
    let angle = |deg: f64| deg * ANGLE_UNIT;
    [
        ("w", w),
        ("h", h),
        ("l", 0.0),
        ("t", 0.0),
        ("r", w),
        ("b", h),
        ("hc", w / 2.0),
        ("vc", h / 2.0),
        ("ss", ss),
        ("ls", w.max(h)),
        ("wd2", w / 2.0),
        ("wd3", w / 3.0),
        ("wd4", w / 4.0),
        ("wd5", w / 5.0),
        ("wd6", w / 6.0),
        ("wd8", w / 8.0),
        ("wd10", w / 10.0),
        ("wd12", w / 12.0),
        ("wd32", w / 32.0),
        ("hd2", h / 2.0),
        ("hd3", h / 3.0),
        ("hd4", h / 4.0),
        ("hd5", h / 5.0),
        ("hd6", h / 6.0),
        ("hd8", h / 8.0),
        ("hd10", h / 10.0),
        ("hd12", h / 12.0),
        ("hd32", h / 32.0),
        ("ssd2", ss / 2.0),
        ("ssd4", ss / 4.0),
        ("ssd6", ss / 6.0),
        ("ssd8", ss / 8.0),
        ("ssd16", ss / 16.0),
        ("ssd32", ss / 32.0),
        ("cd2", angle(180.0)),
        ("cd4", angle(90.0)),
        ("cd8", angle(45.0)),
        ("3cd4", angle(270.0)),
        ("3cd8", angle(135.0)),
        ("5cd8", angle(225.0)),
        ("7cd8", angle(315.0)),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect()
}

/// 数値リテラルか変数名を値にする。未定義の名前は 0。
fn operand(token: &str, vars: &HashMap<String, f64>) -> f64 {
    token
        .parse::<f64>()
        .ok()
        .or_else(|| vars.get(token).copied())
        .unwrap_or(0.0)
}

/// ガイド数式を計算する。角度は DrawingML の単位（1 度 = 60000）で扱う。
fn evaluate_formula(formula: &str, vars: &HashMap<String, f64>) -> f64 {
    let mut tokens = formula.split_whitespace();
    let op = tokens.next().unwrap_or("val");
    let args: Vec<f64> = tokens.map(|t| operand(t, vars)).collect();
    let arg = |i: usize| args.get(i).copied().unwrap_or(0.0);
    let rad = |a: f64| a / ANGLE_UNIT * PI / 180.0;
    let to_angle = |r: f64| r * 180.0 / PI * ANGLE_UNIT;

    match op {
        "val" => arg(0),
        "*/" => {
            if arg(2) == 0.0 {
                0.0
            } else {
                arg(0) * arg(1) / arg(2)
            }
        }
        "+-" => arg(0) + arg(1) - arg(2),
        "+/" => {
            if arg(2) == 0.0 {
                0.0
            } else {
                (arg(0) + arg(1)) / arg(2)
            }
        }
        "?:" => {
            if arg(0) > 0.0 {
                arg(1)
            } else {
                arg(2)
            }
        }
        "abs" => arg(0).abs(),
        "at2" => to_angle(arg(1).atan2(arg(0))),
        "cat2" => arg(0) * arg(2).atan2(arg(1)).cos(),
        "sat2" => arg(0) * arg(2).atan2(arg(1)).sin(),
        "cos" => arg(0) * rad(arg(1)).cos(),
        "sin" => arg(0) * rad(arg(1)).sin(),
        "tan" => arg(0) * rad(arg(1)).tan(),
        "max" => arg(0).max(arg(1)),
        "min" => arg(0).min(arg(1)),
        "mod" => (arg(0) * arg(0) + arg(1) * arg(1) + arg(2) * arg(2)).sqrt(),
        "pin" => arg(1).clamp(arg(0).min(arg(2)), arg(2).max(arg(0))),
        "sqrt" => arg(0).max(0.0).sqrt(),
        _ => 0.0,
    }
}

fn evaluate_path(def: &PathDef, w: f64, h: f64, vars: &HashMap<String, f64>) -> Path {
    let (sx, sy) = match def.size {
        Some((pw, ph)) => (w / pw, h / ph),
        None => (1.0, 1.0),
    };
    let pt = |p: &PointDef| (operand(&p.x, vars) * sx, operand(&p.y, vars) * sy);

    let mut segments = Vec::with_capacity(def.commands.len());
    let mut current = (0.0, 0.0);
    let mut subpath_start = (0.0, 0.0);

    for command in &def.commands {
        match command {
            CommandDef::Move(p) => {
                current = pt(p);
                subpath_start = current;
                segments.push(Segment::Move(current.0, current.1));
            }
            CommandDef::Line(p) => {
                current = pt(p);
                segments.push(Segment::Line(current.0, current.1));
            }
            CommandDef::Quad(a, b) => {
                let (a, b) = (pt(a), pt(b));
                segments.push(Segment::Quad(a.0, a.1, b.0, b.1));
                current = b;
            }
            CommandDef::Cubic(a, b, c) => {
                let (a, b, c) = (pt(a), pt(b), pt(c));
                segments.push(Segment::Cubic(a.0, a.1, b.0, b.1, c.0, c.1));
                current = c;
            }
            CommandDef::Arc {
                wr,
                hr,
                start,
                sweep,
            } => {
                let radii = (operand(wr, vars), operand(hr, vars));
                let start = operand(start, vars) / ANGLE_UNIT;
                let sweep = operand(sweep, vars) / ANGLE_UNIT;
                current = push_arc(&mut segments, current, radii, (sx, sy), start, sweep);
            }
            CommandDef::Close => {
                segments.push(Segment::Close);
                current = subpath_start;
            }
        }
    }

    Path {
        fill: def.fill,
        stroke: def.stroke,
        segments,
    }
}

/// DrawingML の `arcTo` を SVG の円弧に変換して追加し、終点を返す。
///
/// `arcTo` の角度は楕円上の「見た目の角度」なので、楕円の媒介変数に直してから計算する。
/// 角度はパス自身の座標系（拡大縮小の前）で定義されているので、媒介変数は拡大前の半径で求める。
fn push_arc(
    segments: &mut Vec<Segment>,
    from: (f64, f64),
    (wr, hr): (f64, f64),
    (sx, sy): (f64, f64),
    start_deg: f64,
    sweep_deg: f64,
) -> (f64, f64) {
    let t0 = parametric_angle(start_deg.to_radians(), wr, hr);
    let t1 = parametric_angle((start_deg + sweep_deg).to_radians(), wr, hr);
    let (rx, ry) = (wr * sx, hr * sy);
    let center = (from.0 - rx * t0.cos(), from.1 - ry * t0.sin());
    let point_at = |t: f64| (center.0 + rx * t.cos(), center.1 + ry * t.sin());

    if rx.abs() < 1e-9 || ry.abs() < 1e-9 {
        let end = point_at(t1);
        segments.push(Segment::Line(end.0, end.1));
        return end;
    }

    let clockwise = sweep_deg > 0.0;
    let span = (t1 - t0).abs();
    // SVG の円弧は 1 回で一周を描けないので、半周以上は分割する
    let pieces = (span / PI).ceil().max(1.0) as usize;
    for i in 1..=pieces {
        let t = t0 + (t1 - t0) * i as f64 / pieces as f64;
        let (x, y) = point_at(t);
        segments.push(Segment::Arc {
            rx: rx.abs(),
            ry: ry.abs(),
            large: false,
            sweep: clockwise,
            x,
            y,
        });
    }
    point_at(t1)
}

/// 見た目の角度 θ を、楕円 (rx, ry) の媒介変数 t に直す。θ と連続になるよう巻き戻す。
fn parametric_angle(theta: f64, rx: f64, ry: f64) -> f64 {
    let t = (rx * theta.sin()).atan2(ry * theta.cos());
    let mut diff = t - theta;
    while diff > PI {
        diff -= TAU;
    }
    while diff <= -PI {
        diff += TAU;
    }
    theta + diff
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guide(name: &str, formula: &str) -> Guide {
        Guide {
            name: name.into(),
            formula: formula.into(),
        }
    }

    #[test]
    fn all_presets_are_loaded() {
        let names = [
            "rect",
            "roundRect",
            "ellipse",
            "can",
            "cloud",
            "wedgeRoundRectCallout",
            "straightConnector1",
            "bentConnector3",
            "flowChartDecision",
        ];
        for name in names {
            assert!(preset(name).is_some(), "{name} が無い");
        }
    }

    #[test]
    fn rect_is_four_lines() {
        let e = preset("rect").unwrap().evaluate(100.0, 50.0, &[]);
        assert_eq!(
            e.paths[0].segments,
            vec![
                Segment::Move(0.0, 0.0),
                Segment::Line(100.0, 0.0),
                Segment::Line(100.0, 50.0),
                Segment::Line(0.0, 50.0),
                Segment::Close,
            ]
        );
    }

    #[test]
    fn adjust_values_can_be_overridden() {
        // 吹き出しのしっぽの先端（adj1, adj2）を図形の外、左下に動かす
        let def = preset("wedgeRectCallout").unwrap();
        let e = def.evaluate(
            200.0,
            100.0,
            &[guide("adj1", "val -60000"), guide("adj2", "val 90000")],
        );
        let tip = e.paths[0]
            .segments
            .iter()
            .filter_map(|s| match s {
                Segment::Line(x, y) => Some((*x, *y)),
                _ => None,
            })
            .find(|(x, y)| *x < 0.0 && *y > 100.0);
        // しっぽの先端 = 中心 + 幅 × (-0.6), 中心 + 高さ × 0.9
        assert_eq!(tip, Some((100.0 - 120.0, 50.0 + 90.0)));
    }

    #[test]
    fn ellipse_arcs_end_where_they_started() {
        let e = preset("ellipse").unwrap().evaluate(120.0, 60.0, &[]);
        let last_arc_end = e.paths[0].segments.iter().rev().find_map(|s| match s {
            Segment::Arc { x, y, .. } => Some((*x, *y)),
            _ => None,
        });
        let (x, y) = last_arc_end.unwrap();
        assert!((x - 0.0).abs() < 1e-6 && (y - 30.0).abs() < 1e-6, "{x},{y}");
    }

    #[test]
    fn arcs_in_scaled_paths_stay_inside_the_shape() {
        // cloud は 43200x43200 の独自座標系で描かれ、横長の図形では縦横の倍率が違う
        let e = preset("cloud").unwrap().evaluate(150.0, 90.0, &[]);
        for path in &e.paths {
            for s in &path.segments {
                if let Segment::Arc { x, y, .. } = s {
                    assert!(
                        (-1.0..=151.0).contains(x) && (-1.0..=91.0).contains(y),
                        "({x}, {y}) が図形の外"
                    );
                }
            }
        }
    }

    #[test]
    fn formulas() {
        let vars = builtin_variables(200.0, 100.0);
        assert_eq!(evaluate_formula("*/ w 1 4", &vars), 50.0);
        assert_eq!(evaluate_formula("+- w h 50", &vars), 250.0);
        assert_eq!(evaluate_formula("pin 0 150 100", &vars), 100.0);
        assert_eq!(evaluate_formula("?: -1 5 7", &vars), 7.0);
        assert!((evaluate_formula("at2 1 1", &vars) - 45.0 * ANGLE_UNIT).abs() < 1e-6);
        assert!((evaluate_formula("cos 10 cd2", &vars) + 10.0).abs() < 1e-9);
    }
}
