//! よくある機能を詰めたファイル（`samples/features-demo.xlsx`）が、編集しても壊れないか。
//!
//! 実案件のファイルが手元に無い間の、互換回帰セットの代わり（計画書 §10.4 の 8 番）。
//! 入力規則・条件付き書式・オートフィルタ・ハイパーリンク・名前・テーブル・メモなど、
//! 「保持型の書き換えで置き去りにしやすいもの」をまとめて見張る。

use sier_ooxml::edit::{CellEdit, EditValue, apply_edits};
use sier_ooxml::structure::{StructuralEdit, apply_structural};
use sier_ooxml::{Package, Workbook, Worksheet};

const SHEET: &str = "機能見本";

fn sample() -> Package {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../samples/features-demo.xlsx"
    );
    Package::from_bytes(std::fs::read(path).unwrap()).unwrap()
}

fn round_trip(package: &Package) -> Package {
    Package::from_bytes(package.to_bytes().unwrap()).unwrap()
}

fn part(package: &Package, name: &str) -> String {
    String::from_utf8(package.read_part(name).unwrap()).unwrap()
}

fn text(sheet: &str, row: u32, col: u32, value: &str) -> CellEdit {
    CellEdit {
        sheet: sheet.to_owned(),
        row,
        col,
        value: EditValue::Text(value.to_owned()),
    }
}

/// 値を書き換えても、そのシート以外は 1 バイトも変わらない。
#[test]
fn editing_a_cell_leaves_everything_else_alone() {
    let before = sample();
    let mut package = sample();
    apply_edits(&mut package, &[text(SHEET, 3, 4, "認証は SSO（更新）")]).unwrap();

    for name in before.part_names() {
        // 再計算の指示を入れるので、ブックとシートは変わる
        if name == "xl/worksheets/sheet1.xml" || name == "xl/workbook.xml" {
            continue;
        }
        assert_eq!(
            before.read_part(name).unwrap(),
            package.read_part(name).unwrap(),
            "{name} が変わっている"
        );
    }

    // 入力規則などは、そのシートの中にも残っている
    let sheet = part(&round_trip(&package), "xl/worksheets/sheet1.xml");
    for tag in [
        "autoFilter",
        "dataValidation",
        "conditionalFormatting",
        "hyperlink",
        "pane",
        "pageSetup",
        "legacyDrawing",
    ] {
        assert!(sheet.contains(tag), "{tag} が消えている");
    }
}

/// 行を入れると、その下を指していたものが全部ついてくる。
#[test]
fn inserting_a_row_moves_every_reference() {
    let mut package = sample();
    // 表の 1 行目（4 行目）の手前に 1 行入れる
    apply_structural(&mut package, &[StructuralEdit::insert_rows(SHEET, 3, 1)]).unwrap();
    let reopened = round_trip(&package);
    let sheet = part(&reopened, "xl/worksheets/sheet1.xml");

    assert!(
        sheet.contains(r#"<autoFilter ref="A3:E8""#),
        "オートフィルタの範囲がついてきていない"
    );
    assert!(
        sheet.contains(r#"sqref="C5:C8""#),
        "入力規則の範囲がついてきていない"
    );
    assert!(
        sheet.contains(r#"sqref="D5:D8""#),
        "条件付き書式の範囲がついてきていない"
    );
    assert!(
        sheet.contains(r#"ref="A11""#),
        "ハイパーリンクの位置がついてきていない"
    );

    // 名前（定義済みの範囲）もついてくる
    let workbook = part(&reopened, "xl/workbook.xml");
    assert!(
        workbook.contains("$D$5:$D$8"),
        "名前の範囲がついてきていない: {workbook:.600}"
    );

    // 数式の参照もついてくる
    let book = Workbook::read(&reopened).unwrap();
    let reference = book.sheets.iter().find(|s| s.name == SHEET).unwrap();
    let data = Worksheet::read(&reopened, reference, &book.shared_strings).unwrap();
    let total = data
        .cells
        .iter()
        .find(|c| c.row == 8 && c.col == 3)
        .expect("合計のセルが無い");
    assert_eq!(total.formula.as_deref(), Some("SUM(D5:D8)"));
}

/// メモ（コメント）の位置も、行を入れたらついてくる。
#[test]
fn inserting_a_row_moves_notes() {
    let mut package = sample();
    apply_structural(&mut package, &[StructuralEdit::insert_rows(SHEET, 3, 1)]).unwrap();

    let comments = part(&round_trip(&package), "xl/comments1.xml");
    assert!(
        comments.contains(r#"ref="B5""#),
        "メモの位置がついてきていない: {comments:.400}"
    );
}

/// テーブル（Excel の「テーブル」）の範囲も、行を入れたらついてくる。
#[test]
fn inserting_a_row_moves_tables() {
    let mut package = sample();
    apply_structural(
        &mut package,
        &[StructuralEdit::insert_rows("テーブル", 0, 2)],
    )
    .unwrap();

    let table = part(&round_trip(&package), "xl/tables/table1.xml");
    assert!(
        table.contains(r#"ref="A3:B6""#),
        "テーブルの範囲がついてきていない: {table:.300}"
    );
}

/// 列を消したときも、範囲を持つ設定がついてくる（消えた列にあったものは外れる）。
#[test]
fn deleting_a_column_moves_every_reference() {
    let mut package = sample();
    // 3 列目（区分＝入力規則が付いている列）を消す
    apply_structural(&mut package, &[StructuralEdit::delete_columns(SHEET, 2, 1)]).unwrap();
    let sheet = part(&round_trip(&package), "xl/worksheets/sheet1.xml");

    assert!(
        sheet.contains(r#"<autoFilter ref="A3:D7""#),
        "オートフィルタの範囲がついてきていない: {sheet:.600}"
    );
    // 条件付き書式は 1 列左にずれる（D 列 → C 列）
    assert!(
        sheet.contains(r#"sqref="C4:C7""#),
        "条件付き書式の範囲がついてきていない"
    );
    // 消えた列にあった入力規則は、入れ物ごと消える（空のまま残ると Excel が開けない）
    assert!(
        !sheet.contains("<dataValidation"),
        "消えた列の入力規則が残っている: {sheet:.800}"
    );
}

/// 行を消すと、その行にあったメモも消える。
#[test]
fn deleting_a_row_removes_notes_on_it() {
    let mut package = sample();
    // メモが付いている 4 行目を消す
    apply_structural(&mut package, &[StructuralEdit::delete_rows(SHEET, 3, 1)]).unwrap();

    let comments = part(&round_trip(&package), "xl/comments1.xml");
    assert!(
        !comments.contains("<comment "),
        "消した行のメモが残っている: {comments:.400}"
    );
}
