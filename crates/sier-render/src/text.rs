//! 図形内の文字のレイアウト（折り返し・揃え）と SVG 出力。
//!
//! SVG 画像の中では文字幅を測れないので、全角 1em・半角 0.55em で近似して折り返す。
//! 文字の見た目（フォント）はブラウザが描くので、折り返し位置が Excel と少しずれることがある。

use std::fmt::Write as _;

use sier_ooxml::Theme;
use sier_ooxml::color::Rgba;
use sier_ooxml::drawing::{Align, EMU_PER_PX, Run, TextBody, VerticalAnchor};

use crate::svg::escape;

const DEFAULT_SIZE_PT: f64 = 11.0;
const LINE_HEIGHT: f64 = 1.2;
const FONT_FAMILY: &str =
    "'Yu Gothic UI','Yu Gothic','Meiryo','Noto Sans CJK JP','Noto Sans JP',sans-serif";

/// 文字を置く領域（シート上のピクセル座標）。
#[derive(Debug, Clone, Copy)]
pub struct Area {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// 1 文字分の書式（Run から必要なものだけ）。
struct Glyph<'a> {
    ch: char,
    run: &'a Run,
    size_px: f64,
    width: f64,
}

struct Line<'a> {
    glyphs: Vec<Glyph<'a>>,
    width: f64,
    height: f64,
    align: Align,
}

/// 文字を描き、実際に文字が置かれた範囲（はみ出しを含む）を返す。
pub fn render(
    out: &mut String,
    body: &TextBody,
    area: Area,
    default_color: Rgba,
    theme: &Theme,
) -> Area {
    let insets = body.insets.map(|v| v as f64 / EMU_PER_PX);
    let inner = Area {
        left: area.left + insets[0],
        top: area.top + insets[1],
        right: area.right - insets[2],
        bottom: area.bottom - insets[3],
    };
    let max_width = (inner.right - inner.left).max(1.0);

    let mut lines: Vec<Line> = Vec::new();
    for paragraph in &body.paragraphs {
        let empty_height = pt_to_px(paragraph.end_size.unwrap_or(DEFAULT_SIZE_PT)) * LINE_HEIGHT;
        let mut line = new_line(paragraph.align, empty_height);
        for run in &paragraph.runs {
            let size_px = pt_to_px(run.size.unwrap_or(DEFAULT_SIZE_PT));
            for ch in run.text.chars() {
                let w = char_width(ch, size_px);
                // 句読点や閉じ括弧は行頭に置かず、前の行にぶら下げる（禁則処理）
                let overflow = body.wrap
                    && !line.glyphs.is_empty()
                    && line.width + w > max_width
                    && !NO_LINE_START.contains(ch);
                if ch == '\n' || overflow {
                    let mut next = new_line(paragraph.align, empty_height);
                    if overflow && is_word_char(ch) {
                        move_trailing_word(&mut line, &mut next);
                    }
                    lines.push(std::mem::replace(&mut line, next));
                    if ch == '\n' {
                        continue;
                    }
                }
                // 行の高さは、その行でいちばん大きい文字に合わせる
                line.height = if line.glyphs.is_empty() {
                    size_px * LINE_HEIGHT
                } else {
                    line.height.max(size_px * LINE_HEIGHT)
                };
                line.width += w;
                line.glyphs.push(Glyph {
                    ch,
                    run,
                    size_px,
                    width: w,
                });
            }
        }
        lines.push(line);
    }

    let total: f64 = lines.iter().map(|l| l.height).sum();
    let mut y = match body.anchor {
        VerticalAnchor::Top => inner.top,
        VerticalAnchor::Middle => (inner.top + inner.bottom - total) / 2.0,
        VerticalAnchor::Bottom => inner.bottom - total,
    };

    let mut used = Area {
        left: inner.left,
        top: y,
        right: inner.right,
        bottom: y + total,
    };
    for line in &lines {
        let baseline = y + line.height * 0.8;
        y += line.height;
        if line.glyphs.is_empty() {
            continue;
        }
        let x = match line.align {
            Align::Left => inner.left,
            Align::Center => (inner.left + inner.right - line.width) / 2.0,
            Align::Right => inner.right - line.width,
        };
        used.left = used.left.min(x);
        used.right = used.right.max(x + line.width);
        let _ = write!(
            out,
            r#"<text x="{x:.2}" y="{baseline:.2}" font-family="{FONT_FAMILY}" xml:space="preserve">"#
        );
        // 同じ書式の文字をまとめて tspan にする
        let mut start = 0;
        while start < line.glyphs.len() {
            let run = line.glyphs[start].run;
            let size_px = line.glyphs[start].size_px;
            let end = line.glyphs[start..]
                .iter()
                .position(|g| !std::ptr::eq(g.run, run))
                .map_or(line.glyphs.len(), |p| start + p);
            let text: String = line.glyphs[start..end].iter().map(|g| g.ch).collect();
            let color = run
                .color
                .as_ref()
                .map_or(default_color, |c| c.resolve(theme, None));
            let _ = write!(
                out,
                r#"<tspan font-size="{size_px:.2}" fill="{}"{}{}{}{}>{}</tspan>"#,
                color.hex(),
                opacity_attr("fill-opacity", color.a),
                if run.bold {
                    r#" font-weight="bold""#
                } else {
                    ""
                },
                if run.italic {
                    r#" font-style="italic""#
                } else {
                    ""
                },
                if run.underline {
                    r#" text-decoration="underline""#
                } else {
                    ""
                },
                escape(&text),
            );
            start = end;
        }
        out.push_str("</text>");
    }
    used
}

const NO_LINE_START: &str =
    "、。，．,.)）」』】〕〉》！？!?ー…ぁぃぅぇぉっゃゅょァィゥェォッャュョ";

/// 英数字（単語の途中で折り返さない文字）。
fn is_word_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
}

/// 行末の英数字の単語を次の行へ送る。行全体が 1 単語なら送らない（はみ出すよりは途中で折る）。
fn move_trailing_word<'a>(line: &mut Line<'a>, next: &mut Line<'a>) {
    let Some(start) = line
        .glyphs
        .iter()
        .rposition(|g| !is_word_char(g.ch))
        .map(|p| p + 1)
    else {
        return;
    };
    let moved: Vec<Glyph> = line.glyphs.drain(start..).collect();
    for g in moved {
        line.width -= g.width;
        next.width += g.width;
        next.height = if next.glyphs.is_empty() {
            g.size_px * LINE_HEIGHT
        } else {
            next.height.max(g.size_px * LINE_HEIGHT)
        };
        next.glyphs.push(g);
    }
}

fn new_line<'a>(align: Align, height: f64) -> Line<'a> {
    Line {
        glyphs: Vec::new(),
        width: 0.0,
        height,
        align,
    }
}

pub(crate) fn opacity_attr(name: &str, alpha: f64) -> String {
    if alpha < 1.0 {
        format!(r#" {name}="{alpha:.3}""#)
    } else {
        String::new()
    }
}

fn pt_to_px(pt: f64) -> f64 {
    pt * 96.0 / 72.0
}

fn char_width(ch: char, size_px: f64) -> f64 {
    let em = if ch.is_ascii() {
        if ch == ' ' { 0.3 } else { 0.55 }
    } else if ('\u{FF61}'..='\u{FF9F}').contains(&ch) {
        // 半角カナ
        0.5
    } else {
        1.0
    };
    em * size_px
}
