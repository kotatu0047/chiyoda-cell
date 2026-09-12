//! 数式の読み書き。

use rust_xlsxwriter::{Formula, Workbook as XlsxWorkbook};
use sier_ooxml::edit::{CachedValue, CellEdit, EditValue, apply_edits};
use sier_ooxml::worksheet::Value;
use sier_ooxml::{Package, Workbook, Worksheet};

/// A1=2、A2=3、A3 に `=A1+A2`（計算結果 5）を持つブックを作る。
fn workbook_with_formula() -> Package {
    let mut workbook = XlsxWorkbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("計算").unwrap();
    sheet.write_number(0, 0, 2).unwrap();
    sheet.write_number(1, 0, 3).unwrap();
    sheet
        .write_formula(2, 0, Formula::new("=A1+A2").set_result("5"))
        .unwrap();
    Package::from_bytes(workbook.save_to_buffer().unwrap()).unwrap()
}

fn cell(package: &Package, row: u32, col: u32) -> sier_ooxml::worksheet::Cell {
    let workbook = Workbook::read(package).unwrap();
    let sheet = Worksheet::read(package, &workbook.sheets[0], &workbook.shared_strings).unwrap();
    sheet
        .cells
        .iter()
        .find(|c| c.row == row && c.col == col)
        .unwrap_or_else(|| panic!("({row}, {col}) のセルが無い"))
        .clone()
}

fn edit(row: u32, col: u32, value: EditValue) -> CellEdit {
    CellEdit {
        sheet: "計算".to_owned(),
        row,
        col,
        value,
    }
}

#[test]
fn a_formula_is_read_with_its_last_result() {
    let package = workbook_with_formula();
    let formula_cell = cell(&package, 2, 0);
    assert_eq!(formula_cell.formula.as_deref(), Some("A1+A2"));
    assert_eq!(formula_cell.value, Some(Value::Number(5.0)));
}

#[test]
fn writing_a_formula_keeps_the_calculated_value_for_display() {
    let mut package = workbook_with_formula();
    apply_edits(
        &mut package,
        &[edit(
            2,
            0,
            EditValue::Formula {
                text: "A1*A2".to_owned(),
                cached: Some(CachedValue::Number(6.0)),
            },
        )],
    )
    .unwrap();

    let reopened = Package::from_bytes(package.to_bytes().unwrap()).unwrap();
    let formula_cell = cell(&reopened, 2, 0);
    assert_eq!(formula_cell.formula.as_deref(), Some("A1*A2"));
    assert_eq!(formula_cell.value, Some(Value::Number(6.0)));
}

#[test]
fn replacing_a_formula_with_a_value_removes_the_formula() {
    let mut package = workbook_with_formula();
    apply_edits(&mut package, &[edit(2, 0, EditValue::Number(10.0))]).unwrap();

    let formula_cell = cell(&package, 2, 0);
    assert_eq!(formula_cell.formula, None);
    assert_eq!(formula_cell.value, Some(Value::Number(10.0)));
}

#[test]
fn a_formula_that_results_in_text() {
    let mut package = workbook_with_formula();
    apply_edits(
        &mut package,
        &[edit(
            2,
            0,
            EditValue::Formula {
                text: r#"CONCATENATE(A1,"件")"#.to_owned(),
                cached: Some(CachedValue::Text("2件".to_owned())),
            },
        )],
    )
    .unwrap();

    let reopened = Package::from_bytes(package.to_bytes().unwrap()).unwrap();
    let formula_cell = cell(&reopened, 2, 0);
    assert_eq!(formula_cell.value, Some(Value::Text("2件".into())));
    assert!(
        formula_cell.formula.as_deref().unwrap().contains("件"),
        "{:?}",
        formula_cell.formula
    );
}
