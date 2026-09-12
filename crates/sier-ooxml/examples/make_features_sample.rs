//! よく使う機能を詰め込んだサンプル xlsx（`samples/features-demo.xlsx`）を作る。
//!
//! 保持型の書き換えで壊れやすいもの（入力規則・条件付き書式・オートフィルタ・
//! ハイパーリンク・名前・テーブル・メモ・ウィンドウ枠の固定など）を 1 つのファイルに集める。
//! 実案件のファイルが手元に無い間の、互換回帰セットの代わり（計画書 §10.4 の 8 番）。
//!
//! ```text
//! cargo run -p sier-ooxml --example make_features_sample
//! ```

use rust_xlsxwriter::{
    Color, ConditionalFormatCell, ConditionalFormatCellRule, DataValidation, Format, FormatBorder,
    Note, Table, Workbook, XlsxError,
};

fn main() -> Result<(), XlsxError> {
    let mut workbook = Workbook::new();
    let default = Format::new().set_font_name("游ゴシック").set_font_size(11);
    workbook.set_default_format(&default, 25, 72)?;

    let base = || Format::new().set_font_name("游ゴシック").set_font_size(11);
    let header = base()
        .set_bold()
        .set_background_color(Color::RGB(0x00DC_E6F1))
        .set_border(FormatBorder::Thin);
    let cell = base().set_border(FormatBorder::Thin);
    let warn = base()
        .set_border(FormatBorder::Thin)
        .set_background_color(Color::RGB(0x00FF_C7CE))
        .set_font_color(Color::RGB(0x009C_0006));

    let sheet = workbook.add_worksheet();
    sheet.set_name("機能見本")?;
    sheet.set_column_width_pixels(0, 90)?;
    sheet.set_column_width_pixels(1, 160)?;
    sheet.set_column_width_pixels(2, 90)?;
    sheet.set_column_width_pixels(3, 90)?;
    sheet.set_column_width_pixels(4, 220)?;

    sheet.write_with_format(0, 0, "機能の見本（保持の確認用）", &base().set_bold())?;

    // 表の見出しと中身
    for (col, title) in ["画面ID", "画面名", "区分", "想定件数", "備考"]
        .iter()
        .enumerate()
    {
        sheet.write_with_format(2, col as u16, *title, &header)?;
    }
    let rows = [
        ("SC-001", "ログイン画面", "新規", 1, "認証は SSO"),
        ("SC-002", "検索画面", "新規", 120, "検索条件は 5 項目"),
        ("SC-003", "明細画面", "流用", 40, "印刷は別画面"),
        ("SC-004", "設定画面", "流用", 8, "旧システムから流用"),
    ];
    for (index, (id, name, kind, count, note)) in rows.iter().enumerate() {
        let row = 3 + index as u32;
        sheet.write_with_format(row, 0, *id, &cell)?;
        sheet.write_with_format(row, 1, *name, &cell)?;
        sheet.write_with_format(row, 2, *kind, &cell)?;
        sheet.write_number_with_format(row, 3, f64::from(*count), &cell)?;
        sheet.write_with_format(row, 4, *note, &cell)?;
    }
    sheet.write_with_format(7, 2, "合計", &header)?;
    sheet.write_formula_with_format(7, 3, "=SUM(D4:D7)", &cell)?;

    // オートフィルタ（見出しの行に付ける）
    sheet.autofilter(2, 0, 6, 4)?;

    // 入力規則（区分は 2 つから選ぶ）
    let validation = DataValidation::new().allow_list_strings(&["新規", "流用"])?;
    sheet.add_data_validation(3, 2, 6, 2, &validation)?;

    // 条件付き書式（想定件数が 100 を超えたら目立たせる）
    let rule = ConditionalFormatCell::new()
        .set_rule(ConditionalFormatCellRule::GreaterThan(100))
        .set_format(&warn);
    sheet.add_conditional_format(3, 3, 6, 3, &rule)?;

    // ハイパーリンクとメモ
    sheet.write_url_with_text(9, 0, "https://example.com/spec", "関連資料へのリンク")?;
    sheet.insert_note(
        3,
        1,
        &Note::new("この画面は最優先で作る").set_author("山田"),
    )?;

    // リッチテキスト（1 つのセルの中で書式が変わる）
    let normal = base();
    let strong = base().set_bold().set_font_color(Color::Red);
    sheet.write_rich_string(
        10,
        0,
        &[
            (&normal, "注意: "),
            (&strong, "締切は 9/30"),
            (&normal, " です"),
        ],
    )?;

    // ウィンドウ枠の固定・見出しの色・非表示の行と列
    sheet.set_freeze_panes(3, 1)?;
    sheet.set_tab_color(Color::RGB(0x0000_B050));
    sheet.set_row_hidden(8)?;
    sheet.set_column_hidden(5)?;

    // 印刷の設定（横向き・見出し行の繰り返し）
    sheet.set_landscape();
    sheet.set_repeat_rows(2, 2)?;
    sheet.set_print_area(0, 0, 10, 4)?;

    // もう 1 枚に、Excel の「テーブル」を置く
    let table_sheet = workbook.add_worksheet();
    table_sheet.set_name("テーブル")?;
    table_sheet.set_column_width_pixels(0, 120)?;
    table_sheet.set_column_width_pixels(1, 120)?;
    for (index, (name, count)) in [("要件定義", 12), ("基本設計", 30), ("詳細設計", 45)]
        .iter()
        .enumerate()
    {
        let row = 1 + index as u32;
        table_sheet.write(row, 0, *name)?;
        table_sheet.write_number(row, 1, f64::from(*count))?;
    }
    table_sheet.add_table(0, 0, 3, 1, &Table::new())?;

    // 名前（定義済みの範囲）
    workbook.define_name("想定件数", "=機能見本!$D$4:$D$7")?;

    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../samples/features-demo.xlsx"
    );
    workbook.save(path)?;
    println!("{path} を作りました");
    Ok(())
}
