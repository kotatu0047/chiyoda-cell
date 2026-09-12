//! 大きさの単位の行き来。
//!
//! Excel の列幅は「既定フォントの数字 1 文字の幅（最大数字幅）」を単位にしていて、
//! 行の高さはポイント。画面はピクセルなので、その間を変換する。

use crate::workbook::Font;

/// 既定フォントの最大数字幅（px）。実際の字形を測れないので、代表的なフォントの値で近似する。
pub fn max_digit_width(font: &Font) -> f64 {
    let japanese = !font.name.is_ascii()
        || ["Yu Gothic", "Meiryo", "MS PGothic", "MS Gothic"]
            .iter()
            .any(|n| font.name.contains(n));
    let at_11pt = if japanese { 8.0 } else { 7.0 };
    (at_11pt * font.size / 11.0).round().max(5.0)
}

/// ファイル上の列幅（文字数単位）→ ピクセル（ECMA-376 の換算式）。
pub fn width_to_px(width: f64, max_digit_width: f64) -> f64 {
    ((256.0 * width + (128.0 / max_digit_width).trunc()) / 256.0 * max_digit_width).trunc()
}

/// ピクセル → ファイル上の列幅（`width_to_px` の逆）。
///
/// 換算式が切り捨てを含むので、ぴったり戻る値を 1/256 きざみで探す。
pub fn px_to_width(pixels: f64, max_digit_width: f64) -> f64 {
    let estimate = (pixels / max_digit_width * 256.0 - (128.0 / max_digit_width).trunc()) / 256.0;
    let step = 1.0 / 256.0;
    let mut width = (estimate * 256.0).trunc() / 256.0;
    // 足りなければ増やし、行き過ぎていれば減らす
    for _ in 0..8 {
        let current = width_to_px(width, max_digit_width);
        if current == pixels {
            return width;
        }
        width += if current < pixels { step } else { -step };
    }
    estimate.max(0.0)
}

/// 指定が無いときの列幅（px）。Excel の標準は 8.43 文字ぶん＋余白 5px。
pub fn default_column_px(max_digit_width: f64) -> f64 {
    (8.43 * max_digit_width).round() + 5.0
}

pub fn pt_to_px(points: f64) -> f64 {
    (points * 96.0 / 72.0).round()
}

pub fn px_to_pt(pixels: f64) -> f64 {
    pixels * 72.0 / 96.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_width_round_trip() {
        for mdw in [7.0, 8.0] {
            for px in [24.0, 64.0, 72.0, 140.0, 260.0] {
                let width = px_to_width(px, mdw);
                assert_eq!(width_to_px(width, mdw), px, "{px}px（最大数字幅 {mdw}）");
            }
        }
    }

    #[test]
    fn known_values() {
        // Calibri 11pt の標準列幅（ファイル上は 9.140625）は 64px
        assert_eq!(width_to_px(9.140625, 7.0), 64.0);
        assert_eq!(default_column_px(7.0), 64.0);
        assert_eq!(default_column_px(8.0), 72.0);
        assert_eq!(pt_to_px(18.75), 25.0);
        assert_eq!(px_to_pt(25.0), 18.75);
    }
}
