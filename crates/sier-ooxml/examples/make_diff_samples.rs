//! 差分を確かめるサンプル xlsx を 2 つ作る（`samples/diff-before.xlsx` / `samples/diff-after.xlsx`）。
//!
//! 同じ設計書の 2 つの版を想定し、文字の修正・行の追加と削除・数値の変更・セルの結合・
//! シートの追加と削除を入れてある。
//!
//! ```text
//! cargo run -p sier-ooxml --example make_diff_samples
//! ```

use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook, XlsxError};

/// 画面一覧の 1 行（画面 ID, 画面名, 区分, 想定件数, 更新日, 備考）
type Screen = (
    &'static str,
    &'static str,
    &'static str,
    f64,
    f64,
    &'static str,
);

const BEFORE: &[Screen] = &[
    (
        "SC-001",
        "ログイン画面",
        "新規",
        1.0,
        46_023.0,
        "認証は SSO",
    ),
    (
        "SC-002",
        "検索画面",
        "新規",
        100.0,
        46_023.0,
        "検索条件は 5 項目",
    ),
    (
        "SC-003",
        "明細画面",
        "新規",
        100.0,
        46_023.0,
        "印刷は別画面",
    ),
    (
        "SC-004",
        "設定画面",
        "流用",
        10.0,
        46_023.0,
        "旧システムから流用",
    ),
];

const AFTER: &[Screen] = &[
    (
        "SC-001",
        "ログイン画面",
        "新規",
        1.0,
        46_023.0,
        "認証は SSO",
    ),
    // 画面名と想定件数を変更
    (
        "SC-002",
        "検索画面（一覧）",
        "新規",
        120.0,
        46_060.0,
        "検索条件は 5 項目",
    ),
    // SC-003 は削除
    (
        "SC-004",
        "設定画面",
        "流用",
        10.0,
        46_023.0,
        "旧システムから流用",
    ),
    // SC-005 を追加
    ("SC-005", "エラー画面", "新規", 1.0, 46_060.0, "共通部品"),
];

fn main() -> Result<(), XlsxError> {
    write(
        "diff-before",
        BEFORE,
        &[("お菓子", "100円")],
        Some("旧仕様"),
        None,
        "バッチは 22:00 に開始する。\n異常時はメールで通知する。",
    )?;
    write(
        "diff-after",
        AFTER,
        // 2 つのセルを 1 つに結合して「：」でつないだ（結合が差分に出ないことの確認）
        &[("お菓子：100円", "")],
        None,
        Some("備考"),
        "バッチは 23:30 に開始する。\n異常時はメールで通知する。",
    )?;
    println!("書き出しました: samples/diff-before.xlsx, samples/diff-after.xlsx");
    Ok(())
}

fn write(
    name: &str,
    screens: &[Screen],
    price: &[(&str, &str)],
    only_before: Option<&str>,
    only_after: Option<&str>,
    note: &str,
) -> Result<(), XlsxError> {
    let mut workbook = Workbook::new();
    let default = Format::new().set_font_name("游ゴシック").set_font_size(11);
    workbook.set_default_format(&default, 25, 72)?;

    let base = || Format::new().set_font_name("游ゴシック").set_font_size(11);
    let cell = || base().set_border(FormatBorder::Thin);
    let header = cell()
        .set_bold()
        .set_background_color(Color::RGB(0xDDEBF7))
        .set_align(FormatAlign::Center);
    let date = cell().set_num_format_index(14);
    let wrap = cell().set_text_wrap().set_align(FormatAlign::Top);

    let sheet = workbook.add_worksheet();
    sheet.set_name("画面一覧")?;
    sheet.set_column_width_pixels(1, 140)?;
    sheet.set_column_width_pixels(4, 90)?;
    sheet.set_column_width_pixels(5, 200)?;
    sheet.write_string_with_format(0, 0, "画面一覧", &base().set_bold().set_font_size(14))?;
    for (col, text) in ["画面ID", "画面名", "区分", "想定件数", "更新日", "備考"]
        .into_iter()
        .enumerate()
    {
        sheet.write_string_with_format(2, col as u16, text, &header)?;
    }
    for (i, (id, screen_name, kind, count, day, note)) in screens.iter().enumerate() {
        let row = 3 + i as u32;
        sheet.write_string_with_format(row, 0, *id, &cell())?;
        sheet.write_string_with_format(row, 1, *screen_name, &cell())?;
        sheet.write_string_with_format(row, 2, *kind, &cell())?;
        sheet.write_number_with_format(row, 3, *count, &cell())?;
        sheet.write_number_with_format(row, 4, *day, &date)?;
        sheet.write_string_with_format(row, 5, *note, &cell())?;
    }

    // 結合の例
    let price_row = 9;
    sheet.write_string_with_format(price_row, 0, "販売価格", &base().set_bold())?;
    for (i, (left, right)) in price.iter().enumerate() {
        let row = price_row + 1 + i as u32;
        if right.is_empty() {
            sheet.merge_range(row, 0, row, 1, left, &cell())?;
        } else {
            sheet.write_string_with_format(row, 0, *left, &cell())?;
            sheet.write_string_with_format(row, 1, *right, &cell())?;
        }
    }

    // セル内で改行している注記
    sheet.set_row_height_pixels(13, 45)?;
    sheet.write_string_with_format(13, 0, "運用メモ", &base().set_bold())?;
    sheet.write_string_with_format(13, 1, note, &wrap)?;

    if let Some(sheet_name) = only_before.or(only_after) {
        let extra = workbook.add_worksheet();
        extra.set_name(sheet_name)?;
        extra.write_string(0, 0, format!("{sheet_name}シートの内容"))?;
        extra.write_string(1, 0, "この版にだけあるシート")?;
    }

    let out = format!("{}/../../samples/{name}.xlsx", env!("CARGO_MANIFEST_DIR"));
    workbook.save(out)?;
    Ok(())
}
