//! セルの書き換えが、ほかの部分を壊さずに反映されるか。

use sier_ooxml::edit::{CellEdit, EditValue, apply_edits};
use sier_ooxml::worksheet::Value;
use sier_ooxml::{Package, Workbook, Worksheet};

fn sample(name: &str) -> Package {
    let path = format!("{}/../../samples/{name}.xlsx", env!("CARGO_MANIFEST_DIR"));
    Package::from_bytes(std::fs::read(path).unwrap()).unwrap()
}

fn edit(sheet: &str, row: u32, col: u32, value: EditValue) -> CellEdit {
    CellEdit {
        sheet: sheet.to_owned(),
        row,
        col,
        value,
    }
}

/// 書き換え後のブックを読み直して、セルの値を引く。
fn value_at(package: &Package, sheet_name: &str, row: u32, col: u32) -> Option<Value> {
    let workbook = Workbook::read(package).unwrap();
    let sheet_ref = workbook
        .sheets
        .iter()
        .find(|s| s.name == sheet_name)
        .unwrap();
    let sheet = Worksheet::read(package, sheet_ref, &workbook.shared_strings).unwrap();
    sheet
        .cells
        .iter()
        .find(|c| c.row == row && c.col == col)
        .and_then(|c| c.value.clone())
}

fn parts(package: &Package) -> Vec<(String, Vec<u8>)> {
    package
        .part_names()
        .map(|n| (n.to_owned(), package.read_part(n).unwrap()))
        .collect()
}

#[test]
fn changing_values_of_existing_cells() {
    let mut package = sample("diff-before");
    let changed = apply_edits(
        &mut package,
        &[
            // 共有文字列を使っているセルを、別の文字に
            edit(
                "画面一覧",
                3,
                1,
                EditValue::Text("ログイン画面（改）".into()),
            ),
            // 数値
            edit("画面一覧", 4, 3, EditValue::Number(250.0)),
        ],
    )
    .unwrap();
    assert_eq!(changed, 2);

    // 書き出して読み直しても同じ
    let reopened = Package::from_bytes(package.to_bytes().unwrap()).unwrap();
    assert_eq!(
        value_at(&reopened, "画面一覧", 3, 1),
        Some(Value::Text("ログイン画面（改）".into()))
    );
    assert_eq!(
        value_at(&reopened, "画面一覧", 4, 3),
        Some(Value::Number(250.0))
    );
    // 別のセルは元のまま
    assert_eq!(
        value_at(&reopened, "画面一覧", 3, 0),
        Some(Value::Text("SC-001".into()))
    );
}

#[test]
fn styles_are_kept_when_the_value_changes() {
    let mut package = sample("diff-before");
    let before = Workbook::read(&package).unwrap();
    let sheet_ref = before.sheets[0].clone();
    let sheet = Worksheet::read(&package, &sheet_ref, &before.shared_strings).unwrap();
    let style_before = sheet
        .cells
        .iter()
        .find(|c| c.row == 3 && c.col == 4)
        .unwrap()
        .style;

    apply_edits(
        &mut package,
        &[edit("画面一覧", 3, 4, EditValue::Number(46_100.0))],
    )
    .unwrap();

    let after = Worksheet::read(&package, &sheet_ref, &before.shared_strings).unwrap();
    let style_after = after
        .cells
        .iter()
        .find(|c| c.row == 3 && c.col == 4)
        .unwrap()
        .style;
    assert_eq!(style_before, style_after, "日付の表示形式が失われている");
}

#[test]
fn adding_cells_and_rows() {
    let mut package = sample("diff-before");
    apply_edits(
        &mut package,
        &[
            // 既にある行の、まだ無い列
            edit("画面一覧", 3, 8, EditValue::Text("追記".into())),
            // まったく無い行
            edit("画面一覧", 40, 2, EditValue::Text("新しい行".into())),
        ],
    )
    .unwrap();

    let reopened = Package::from_bytes(package.to_bytes().unwrap()).unwrap();
    assert_eq!(
        value_at(&reopened, "画面一覧", 3, 8),
        Some(Value::Text("追記".into()))
    );
    assert_eq!(
        value_at(&reopened, "画面一覧", 40, 2),
        Some(Value::Text("新しい行".into()))
    );
}

#[test]
fn clearing_a_cell() {
    let mut package = sample("diff-before");
    apply_edits(&mut package, &[edit("画面一覧", 3, 5, EditValue::Empty)]).unwrap();
    assert_eq!(value_at(&package, "画面一覧", 3, 5), None);
}

#[test]
fn other_parts_are_not_touched() {
    let original = sample("shapes-demo");
    let mut package = sample("shapes-demo");
    apply_edits(
        &mut package,
        &[edit("構成図", 0, 38, EditValue::Text("鈴木".into()))],
    )
    .unwrap();

    let before: Vec<_> = parts(&original);
    let after: Vec<_> = parts(&package);
    assert_eq!(before.len(), after.len(), "パーツが増減している");
    for ((name, old), (_, new)) in before.iter().zip(&after) {
        if name.contains("worksheets/sheet1.xml") || name.contains("workbook.xml") {
            continue;
        }
        assert_eq!(old, new, "{name} が変わっている");
    }
    // 図形はそのまま残っている
    assert!(package.contains("xl/drawings/drawing1.xml"));
}

#[test]
fn recalculation_is_requested() {
    let mut package = sample("diff-before");
    apply_edits(
        &mut package,
        &[edit("画面一覧", 3, 3, EditValue::Number(7.0))],
    )
    .unwrap();

    let workbook = String::from_utf8(package.read_part("xl/workbook.xml").unwrap()).unwrap();
    assert!(
        workbook.contains("fullCalcOnLoad=\"1\""),
        "開いたときに再計算する指定が無い"
    );
    assert!(!package.contains("xl/calcChain.xml"));
}
