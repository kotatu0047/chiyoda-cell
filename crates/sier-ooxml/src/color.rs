//! DrawingML の色（`a:srgbClr` `a:schemeClr` など）と、その補正（明るさ・透過など）。

use roxmltree::Node;

use crate::theme::Theme;
use crate::xml::{attr_f64, elements};

#[derive(Debug, Clone, PartialEq)]
pub struct Color {
    pub base: BaseColor,
    pub mods: Vec<ColorMod>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BaseColor {
    Rgb(u8, u8, u8),
    /// テーマの色（`accent1` `tx1` など）
    Scheme(String),
    /// 図形スタイル内の「参照元の色で置き換える」目印（`phClr`）
    Placeholder,
}

/// 色の補正。値は割合（`lumMod val="75000"` → 0.75）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ColorMod {
    LumMod(f64),
    LumOff(f64),
    SatMod(f64),
    Tint(f64),
    Shade(f64),
    Alpha(f64),
}

/// 解決済みの色。`a` は不透明度（0.0〜1.0）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f64,
}

impl Rgba {
    pub const BLACK: Rgba = Rgba::opaque(0, 0, 0);
    pub const WHITE: Rgba = Rgba::opaque(255, 255, 255);

    pub const fn opaque(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    /// `#rrggbb` 形式（不透明度は含まない）。
    pub fn hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// 色要素（`a:srgbClr` など）そのものを読む。色要素でなければ `None`。
pub fn parse_color(node: Node) -> Option<Color> {
    let base = match node.tag_name().name() {
        "srgbClr" => parse_hex(node.attribute("val")?)?,
        "sysClr" => parse_hex(node.attribute("lastClr").unwrap_or("000000"))?,
        "schemeClr" => match node.attribute("val")? {
            "phClr" => BaseColor::Placeholder,
            name => BaseColor::Scheme(name.to_owned()),
        },
        "prstClr" => preset_color(node.attribute("val")?)?,
        "scrgbClr" => {
            let channel = |name| {
                let linear = attr_f64(node, name).unwrap_or(0.0) / 100_000.0;
                (linear_to_srgb(linear) * 255.0).round() as u8
            };
            BaseColor::Rgb(channel("r"), channel("g"), channel("b"))
        }
        _ => return None,
    };

    let mods = elements(node)
        .filter_map(|m| {
            let value = attr_f64(m, "val")? / 100_000.0;
            Some(match m.tag_name().name() {
                "lumMod" => ColorMod::LumMod(value),
                "lumOff" => ColorMod::LumOff(value),
                "satMod" => ColorMod::SatMod(value),
                "tint" => ColorMod::Tint(value),
                "shade" => ColorMod::Shade(value),
                "alpha" => ColorMod::Alpha(value),
                _ => return None,
            })
        })
        .collect();

    Some(Color { base, mods })
}

/// 子要素のうち最初の色要素を読む（`a:solidFill` の中身など）。
pub fn parse_color_child(parent: Node) -> Option<Color> {
    elements(parent).find_map(parse_color)
}

impl Color {
    pub fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self {
            base: BaseColor::Rgb(r, g, b),
            mods: Vec::new(),
        }
    }

    pub fn scheme(name: &str) -> Self {
        Self {
            base: BaseColor::Scheme(name.to_owned()),
            mods: Vec::new(),
        }
    }

    /// テーマを使って実際の色にする。`placeholder` は `phClr` の置き換え先。
    pub fn resolve(&self, theme: &Theme, placeholder: Option<Rgba>) -> Rgba {
        let base = match &self.base {
            BaseColor::Rgb(r, g, b) => Rgba::opaque(*r, *g, *b),
            BaseColor::Scheme(name) => theme.color(name),
            BaseColor::Placeholder => placeholder.unwrap_or(Rgba::BLACK),
        };
        self.mods.iter().fold(base, |c, m| apply(c, *m))
    }
}

fn parse_hex(hex: &str) -> Option<BaseColor> {
    if hex.len() != 6 {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    Some(BaseColor::Rgb(
        (value >> 16) as u8,
        (value >> 8) as u8,
        value as u8,
    ))
}

/// よく使われる名前付き色だけ対応する（全 140 色は必要になったら足す）。
fn preset_color(name: &str) -> Option<BaseColor> {
    let (r, g, b) = match name {
        "black" => (0, 0, 0),
        "white" => (255, 255, 255),
        "red" => (255, 0, 0),
        "green" => (0, 128, 0),
        "blue" => (0, 0, 255),
        "yellow" => (255, 255, 0),
        "gray" => (128, 128, 128),
        _ => return None,
    };
    Some(BaseColor::Rgb(r, g, b))
}

fn apply(c: Rgba, m: ColorMod) -> Rgba {
    match m {
        ColorMod::Alpha(a) => Rgba { a, ..c },
        ColorMod::LumMod(v) => map_hsl(c, |h, s, l| (h, s, l * v)),
        ColorMod::LumOff(v) => map_hsl(c, |h, s, l| (h, s, l + v)),
        ColorMod::SatMod(v) => map_hsl(c, |h, s, l| (h, s * v, l)),
        // tint / shade は仕様上リニア RGB で白・黒と混ぜる
        ColorMod::Tint(v) => map_linear(c, |x| x * v + (1.0 - v)),
        ColorMod::Shade(v) => map_linear(c, |x| x * v),
    }
}

fn map_linear(c: Rgba, f: impl Fn(f64) -> f64) -> Rgba {
    let channel = |x: u8| {
        let linear = srgb_to_linear(f64::from(x) / 255.0);
        (linear_to_srgb(f(linear).clamp(0.0, 1.0)) * 255.0).round() as u8
    };
    Rgba {
        r: channel(c.r),
        g: channel(c.g),
        b: channel(c.b),
        a: c.a,
    }
}

fn srgb_to_linear(x: f64) -> f64 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(x: f64) -> f64 {
    if x <= 0.003_130_8 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

fn map_hsl(c: Rgba, f: impl Fn(f64, f64, f64) -> (f64, f64, f64)) -> Rgba {
    let (h, s, l) = rgb_to_hsl(c);
    let (h, s, l) = f(h, s, l);
    let (r, g, b) = hsl_to_rgb(h, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0));
    Rgba { r, g, b, a: c.a }
}

fn rgb_to_hsl(c: Rgba) -> (f64, f64, f64) {
    let (r, g, b) = (
        f64::from(c.r) / 255.0,
        f64::from(c.g) / 255.0,
        f64::from(c.b) / 255.0,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if max == min {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (u8, u8, u8) {
    let to_u8 = |x: f64| (x * 255.0).round() as u8;
    if s == 0.0 {
        return (to_u8(l), to_u8(l), to_u8(l));
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue = |mut t: f64| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    (
        to_u8(hue(h + 1.0 / 3.0)),
        to_u8(hue(h)),
        to_u8(hue(h - 1.0 / 3.0)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color(xml: &str) -> Color {
        let doc = roxmltree::Document::parse(xml).unwrap();
        parse_color(doc.root_element()).unwrap()
    }

    #[test]
    fn scheme_color_with_luminance_mods() {
        // Excel の「テーマの色: 青, アクセント 1, 白 + 基本色 40%」
        let c = color(
            r#"<a:schemeClr xmlns:a="a" val="accent1"><a:lumMod val="60000"/><a:lumOff val="40000"/></a:schemeClr>"#,
        );
        // Excel の表示値は #8FAADC。Excel は HSL を整数で丸めるため ±1 の差は許容する
        let r = c.resolve(&Theme::office(), None);
        let expected = [0x8f, 0xaa, 0xdc];
        for (got, want) in [r.r, r.g, r.b].into_iter().zip(expected) {
            assert!(got.abs_diff(want) <= 1, "{} != #8faadc", r.hex());
        }
    }

    #[test]
    fn placeholder_and_alpha() {
        let c =
            color(r#"<a:schemeClr xmlns:a="a" val="phClr"><a:alpha val="50000"/></a:schemeClr>"#);
        let resolved = c.resolve(&Theme::office(), Some(Rgba::opaque(1, 2, 3)));
        assert_eq!((resolved.hex().as_str(), resolved.a), ("#010203", 0.5));
    }

    #[test]
    fn shade_darkens() {
        let c = color(r#"<a:srgbClr xmlns:a="a" val="FFFFFF"><a:shade val="50000"/></a:srgbClr>"#);
        let resolved = c.resolve(&Theme::office(), None);
        assert!(resolved.r < 255 && resolved.r > 100);
    }
}
