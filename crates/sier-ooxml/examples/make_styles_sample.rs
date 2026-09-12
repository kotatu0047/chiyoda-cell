//! セルの書式を確かめるサンプル xlsx（`samples/styles-demo.xlsx`）を作る。
//!
//! SIer の設計書によくある「改訂履歴」の表と、書式の見本を 1 枚のシートに並べる。
//!
//! ```text
//! cargo run -p sier-ooxml --example make_styles_sample
//! ```

use rust_xlsxwriter::{
    Color, Format, FormatAlign, FormatBorder, FormatDiagonalBorder, FormatScript, FormatUnderline,
    Workbook, XlsxError,
};

fn main() -> Result<(), XlsxError> {
    let mut workbook = Workbook::new();
    // 日本語版 Excel の既定（游ゴシック 11pt、行 25px、列 72px）
    let default = Format::new().set_font_name("游ゴシック").set_font_size(11);
    workbook.set_default_format(&default, 25, 72)?;

    let sheet = workbook.add_worksheet();
    sheet.set_name("改訂履歴")?;
    sheet.set_column_width_pixels(0, 60)?;
    sheet.set_column_width_pixels(1, 100)?;
    sheet.set_column_width_pixels(2, 70)?;
    sheet.set_column_width_pixels(3, 140)?;
    sheet.set_column_width_pixels(4, 260)?;
    sheet.set_column_width_pixels(5, 90)?;

    let base = || Format::new().set_font_name("游ゴシック").set_font_size(11);
    let cell = || {
        base()
            .set_border(FormatBorder::Thin)
            .set_align(FormatAlign::VerticalCenter)
    };

    // タイトル
    let title = base()
        .set_font_size(18)
        .set_bold()
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter)
        .set_border_bottom(FormatBorder::Double)
        .set_border_bottom_color(Color::Theme(4, 5));
    sheet.set_row_height_pixels(0, 40)?;
    sheet.merge_range(0, 0, 0, 5, "基本設計書　改訂履歴", &title)?;

    // 見出し行（テーマの青を明るくした塗り、太字、中央揃え）
    let header = cell()
        .set_bold()
        .set_background_color(Color::Theme(4, 2))
        .set_align(FormatAlign::Center);
    for (col, text) in ["版数", "日付", "区分", "変更箇所", "変更内容", "作成者"]
        .into_iter()
        .enumerate()
    {
        sheet.write_string_with_format(2, col as u16, text, &header)?;
    }

    let version = cell().set_num_format("0.0").set_align(FormatAlign::Center);
    let date = cell()
        .set_num_format_index(14)
        .set_align(FormatAlign::Center);
    let center = cell().set_align(FormatAlign::Center);
    let wrap = cell().set_text_wrap().set_align(FormatAlign::Top);
    let rows: [(f64, f64, &str, &str, &str, &str); 4] = [
        (0.1, 46_023.0, "新規", "全体", "初版作成", "山田"),
        (
            0.2,
            46_030.0,
            "追加",
            "3.2 画面一覧",
            "画面 ID の採番規則を追加",
            "佐藤",
        ),
        (
            1.0,
            46_045.0,
            "変更",
            "4.1 バッチ",
            "夜間バッチの開始時刻を 22:00 から 23:30 に変更。長い説明は折り返して表示される。",
            "山田",
        ),
        (
            1.1,
            46_060.0,
            "削除",
            "付録 B",
            "旧システムとの比較表を削除",
            "鈴木",
        ),
    ];
    for (i, (ver, day, kind, place, text, author)) in rows.into_iter().enumerate() {
        let row = 3 + i as u32;
        sheet.write_number_with_format(row, 0, ver, &version)?;
        sheet.write_number_with_format(row, 1, day, &date)?;
        let kind_format = if kind == "削除" {
            center.clone().set_font_color(Color::RGB(0xC00000))
        } else {
            center.clone()
        };
        sheet.write_string_with_format(row, 2, kind, &kind_format)?;
        sheet.write_string_with_format(row, 3, place, &cell())?;
        let text_format = if kind == "削除" {
            wrap.clone().set_font_strikethrough()
        } else {
            wrap.clone()
        };
        sheet.write_string_with_format(row, 4, text, &text_format)?;
        sheet.write_string_with_format(row, 5, author, &center)?;
    }
    sheet.set_row_height_pixels(5, 45)?;
    // 罫線だけの空行（値の無いセルも罫線を表示できるか）
    for row in 7..10 {
        for col in 0..6 {
            sheet.write_blank(row, col, &cell())?;
        }
    }

    // 書式の見本
    sheet.write_string_with_format(11, 0, "書式の見本", &base().set_bold().set_font_size(12))?;
    let samples: Vec<(&str, Format, Option<f64>)> = vec![
        (
            "太字・赤",
            base().set_bold().set_font_color(Color::Red),
            None,
        ),
        ("斜体", base().set_italic(), None),
        (
            "二重下線",
            base().set_underline(FormatUnderline::Double),
            None,
        ),
        (
            "x2 上付き",
            base().set_font_script(FormatScript::Superscript),
            None,
        ),
        ("ＭＳ 明朝", base().set_font_name("ＭＳ 明朝"), None),
        (
            "右寄せ・インデント",
            base().set_align(FormatAlign::Right).set_indent(2),
            None,
        ),
        (
            "桁区切り",
            base().set_num_format("#,##0"),
            Some(1_234_567.0),
        ),
        ("パーセント", base().set_num_format("0.0%"), Some(0.256)),
        (
            "通貨・負は赤",
            base().set_num_format("¥#,##0;[Red]-¥#,##0"),
            Some(-48_000.0),
        ),
        (
            "黄色の塗り",
            base().set_background_color(Color::RGB(0xFFF2CC)),
            None,
        ),
        (
            "中太の外枠",
            base()
                .set_border(FormatBorder::Medium)
                .set_border_color(Color::RGB(0x2F5597)),
            None,
        ),
        (
            "破線・点線",
            base()
                .set_border_top(FormatBorder::Dashed)
                .set_border_bottom(FormatBorder::Dotted),
            None,
        ),
        (
            "斜線",
            base()
                .set_border_diagonal(FormatBorder::Thin)
                .set_border_diagonal_type(FormatDiagonalBorder::BorderDown),
            None,
        ),
    ];
    for (i, (label, format, number)) in samples.into_iter().enumerate() {
        let row = 12 + i as u32;
        sheet.write_string(row, 0, label)?;
        match number {
            Some(n) => sheet.write_number_with_format(row, 3, n, &format)?,
            None => sheet.write_string_with_format(row, 3, label, &format)?,
        };
    }

    // 文字の回転と縦書き
    let rotated = base().set_rotation(45).set_border(FormatBorder::Thin);
    let vertical = base().set_rotation(270).set_border(FormatBorder::Thin);
    sheet.set_row_height_pixels(26, 70)?;
    sheet.write_string_with_format(26, 1, "45°回転", &rotated)?;
    sheet.write_string_with_format(26, 2, "縦書き", &vertical)?;

    let out = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../samples/styles-demo.xlsx"
    );
    workbook.save(out)?;
    println!("書き出しました: samples/styles-demo.xlsx");
    Ok(())
}
