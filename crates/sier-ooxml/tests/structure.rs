//! 行・列の挿入と削除。位置を表すものが、まとめて追従するかを見る。

use rust_xlsxwriter::{Formula, Workbook as XlsxWorkbook};
use sier_ooxml::drawing::Anchor;
use sier_ooxml::structure::{StructuralEdit, apply_structural};
use sier_ooxml::worksheet::{CellRange, Value};
use sier_ooxml::{Drawing, Package, Workbook, Worksheet};

const SHEET: &str = "画面一覧";

fn sample(name: &str) -> Package {
    let path = format!("{}/../../samples/{name}.xlsx", env!("CARGO_MANIFEST_DIR"));
    Package::from_bytes(std::fs::read(path).unwrap()).unwrap()
}

fn sheet_of(package: &Package, name: &str) -> Worksheet {
    let workbook = Workbook::read(package).unwrap();
    let sheet_ref = workbook.sheets.iter().find(|s| s.name == name).unwrap();
    Worksheet::read(package, sheet_ref, &workbook.shared_strings).unwrap()
}

fn value_at(package: &Package, sheet: &str, row: u32, col: u32) -> Option<Value> {
    sheet_of(package, sheet)
        .cells
        .iter()
        .find(|c| c.row == row && c.col == col)
        .and_then(|c| c.value.clone())
}

/// 書き出して読み直す（XML として壊れていないことの確認も兼ねる）。
fn round_trip(package: &Package) -> Package {
    Package::from_bytes(package.to_bytes().unwrap()).unwrap()
}

#[test]
fn inserting_a_row_moves_the_rows_below() {
    let mut package = sample("diff-before");
    // SC-001 は 4 行目（0 始まりで 3）にある
    assert_eq!(
        value_at(&package, SHEET, 3, 0),
        Some(Value::Text("SC-001".into()))
    );

    apply_structural(&mut package, &[StructuralEdit::insert_rows(SHEET, 3, 1)]).unwrap();
    let reopened = round_trip(&package);

    assert_eq!(value_at(&reopened, SHEET, 3, 0), None, "挿入した行は空");
    assert_eq!(
        value_at(&reopened, SHEET, 4, 0),
        Some(Value::Text("SC-001".into())),
        "1 行ぶん下がる"
    );
}

#[test]
fn deleting_a_row_pulls_the_rows_below_up() {
    let mut package = sample("diff-before");
    apply_structural(&mut package, &[StructuralEdit::delete_rows(SHEET, 3, 1)]).unwrap();
    let reopened = round_trip(&package);

    // SC-001 の行が消えて、SC-002 が繰り上がる
    assert_eq!(
        value_at(&reopened, SHEET, 3, 0),
        Some(Value::Text("SC-002".into()))
    );
}

#[test]
fn inserting_a_column_moves_the_cells_to_the_right() {
    let mut package = sample("diff-before");
    apply_structural(&mut package, &[StructuralEdit::insert_columns(SHEET, 1, 1)]).unwrap();
    let reopened = round_trip(&package);

    assert_eq!(
        value_at(&reopened, SHEET, 3, 0),
        Some(Value::Text("SC-001".into())),
        "左の列はそのまま"
    );
    assert_eq!(value_at(&reopened, SHEET, 3, 1), None, "挿入した列は空");
    assert_eq!(
        value_at(&reopened, SHEET, 3, 2),
        Some(Value::Text("ログイン画面".into())),
        "1 列ぶん右へ"
    );
    // 列幅の指定も付いてくる（もとは 2 列目が 140px）
    let sheet = sheet_of(&reopened, SHEET);
    assert!(
        sheet.columns.iter().any(|c| c.first == 2 && c.width > 0.0),
        "列幅がずれていない: {:?}",
        sheet.columns
    );
}

#[test]
fn merged_cells_follow() {
    let mut package = sample("styles-demo");
    let before = sheet_of(&package, "改訂履歴");
    assert!(before.merges.contains(&CellRange {
        first_row: 0,
        first_col: 0,
        last_row: 0,
        last_col: 5
    }));

    apply_structural(
        &mut package,
        &[StructuralEdit::insert_rows("改訂履歴", 0, 2)],
    )
    .unwrap();
    let after = sheet_of(&round_trip(&package), "改訂履歴");
    assert!(
        after.merges.contains(&CellRange {
            first_row: 2,
            first_col: 0,
            last_row: 2,
            last_col: 5
        }),
        "結合が付いてきていない: {:?}",
        after.merges
    );
}

#[test]
fn shapes_follow_the_rows() {
    let mut package = sample("shapes-demo");
    let drawing = Drawing::read(&package, "xl/drawings/drawing1.xml").unwrap();
    let Anchor::TwoCell { from, .. } = drawing.objects[0].anchor else {
        panic!("セル基準の配置のはず");
    };

    apply_structural(&mut package, &[StructuralEdit::insert_rows("構成図", 1, 3)]).unwrap();
    let after = Drawing::read(&round_trip(&package), "xl/drawings/drawing1.xml").unwrap();
    let Anchor::TwoCell { from: moved, .. } = after.objects[0].anchor else {
        panic!("セル基準の配置のはず");
    };
    assert_eq!(moved.row, from.row + 3, "図形が 3 行ぶん下がっていない");
}

/// A1=2、A2=3、A3 に `=A1+A2` を持つブック。
fn workbook_with_formula() -> Package {
    let mut workbook = XlsxWorkbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("計算").unwrap();
    sheet.write_number(0, 0, 2).unwrap();
    sheet.write_number(1, 0, 3).unwrap();
    sheet
        .write_formula(2, 0, Formula::new("=A1+A2").set_result("5"))
        .unwrap();
    let other = workbook.add_worksheet();
    other.set_name("集計").unwrap();
    other
        .write_formula(0, 0, Formula::new("=計算!A3*2").set_result("10"))
        .unwrap();
    Package::from_bytes(workbook.save_to_buffer().unwrap()).unwrap()
}

#[test]
fn formulas_follow_on_the_same_sheet_and_others() {
    let mut package = workbook_with_formula();
    // 2 行目に 1 行挿入（A2 が A3 へ）
    apply_structural(&mut package, &[StructuralEdit::insert_rows("計算", 1, 1)]).unwrap();
    let reopened = round_trip(&package);

    let calculation = sheet_of(&reopened, "計算");
    let formula_cell = calculation
        .cells
        .iter()
        .find(|c| c.formula.is_some())
        .unwrap();
    assert_eq!(formula_cell.row, 3, "数式のセルが 1 行下がる");
    assert_eq!(formula_cell.formula.as_deref(), Some("A1+A3"));

    let total = sheet_of(&reopened, "集計");
    assert_eq!(
        total.cells[0].formula.as_deref(),
        Some("計算!A4*2"),
        "別シートからの参照も追従する"
    );
}

#[test]
fn deleted_rows_make_formulas_show_an_error() {
    let mut package = workbook_with_formula();
    apply_structural(&mut package, &[StructuralEdit::delete_rows("計算", 1, 1)]).unwrap();

    let calculation = sheet_of(&round_trip(&package), "計算");
    let formula_cell = calculation
        .cells
        .iter()
        .find(|c| c.formula.is_some())
        .unwrap();
    assert_eq!(formula_cell.formula.as_deref(), Some("A1+#REF!"));
}
