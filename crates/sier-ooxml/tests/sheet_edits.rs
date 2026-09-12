//! セルの結合と、行の高さ・列の幅。

use sier_ooxml::references::Axis;
use sier_ooxml::sheet_edit::{SheetEdit, apply_sheet_edits};
use sier_ooxml::units::{max_digit_width, pt_to_px, width_to_px};
use sier_ooxml::worksheet::CellRange;
use sier_ooxml::{Package, Workbook, Worksheet};

const SHEET: &str = "画面一覧";

fn sample() -> Package {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../samples/diff-before.xlsx"
    );
    Package::from_bytes(std::fs::read(path).unwrap()).unwrap()
}

fn round_trip(package: &Package) -> Package {
    Package::from_bytes(package.to_bytes().unwrap()).unwrap()
}

fn sheet_of(package: &Package) -> (Worksheet, f64) {
    let workbook = Workbook::read(package).unwrap();
    let sheet_ref = workbook.sheets.iter().find(|s| s.name == SHEET).unwrap();
    let sheet = Worksheet::read(package, sheet_ref, &workbook.shared_strings).unwrap();
    (sheet, max_digit_width(&workbook.default_font))
}

fn merge(range: &str) -> SheetEdit {
    SheetEdit::Merge {
        sheet: SHEET.to_owned(),
        range: range.to_owned(),
    }
}

#[test]
fn merging_and_unmerging() {
    let mut package = sample();
    assert!(sheet_of(&package).0.merges.is_empty());

    apply_sheet_edits(&mut package, &[merge("B2:D2"), merge("A10:A12")]).unwrap();
    let (sheet, _) = sheet_of(&round_trip(&package));
    assert_eq!(sheet.merges.len(), 2);
    assert!(sheet.merges.contains(&CellRange {
        first_row: 1,
        first_col: 1,
        last_row: 1,
        last_col: 3
    }));

    // 片方だけ外す
    apply_sheet_edits(
        &mut package,
        &[SheetEdit::Unmerge {
            sheet: SHEET.to_owned(),
            range: "B2:D2".to_owned(),
        }],
    )
    .unwrap();
    let (sheet, _) = sheet_of(&round_trip(&package));
    assert_eq!(sheet.merges.len(), 1);
    assert_eq!(sheet.merges[0].first_row, 9);
}

#[test]
fn merging_twice_does_not_duplicate() {
    let mut package = sample();
    apply_sheet_edits(&mut package, &[merge("B2:D2"), merge("B2:D2")]).unwrap();
    assert_eq!(sheet_of(&round_trip(&package)).0.merges.len(), 1);
}

#[test]
fn unmerging_the_last_one_removes_the_container() {
    let mut package = sample();
    apply_sheet_edits(&mut package, &[merge("B2:D2")]).unwrap();
    apply_sheet_edits(
        &mut package,
        &[SheetEdit::Unmerge {
            sheet: SHEET.to_owned(),
            range: "B2:D2".to_owned(),
        }],
    )
    .unwrap();

    let text = String::from_utf8(package.read_part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(!text.contains("mergeCells"), "入れ物が残っている");
    assert!(sheet_of(&round_trip(&package)).0.merges.is_empty());
}

#[test]
fn changing_a_row_height() {
    let mut package = sample();
    apply_sheet_edits(
        &mut package,
        &[SheetEdit::Resize {
            sheet: SHEET.to_owned(),
            axis: Axis::Row,
            index: 3,
            size: Some(48.0),
        }],
    )
    .unwrap();

    let (sheet, _) = sheet_of(&round_trip(&package));
    let (_, points) = sheet.row_heights.iter().find(|(r, _)| *r == 3).unwrap();
    assert_eq!(pt_to_px(*points), 48.0);
    // 値は消えていない
    assert!(sheet.cells.iter().any(|c| c.row == 3 && c.col == 0));
}

#[test]
fn changing_a_column_width() {
    let mut package = sample();
    apply_sheet_edits(
        &mut package,
        &[SheetEdit::Resize {
            sheet: SHEET.to_owned(),
            axis: Axis::Column,
            index: 2,
            size: Some(180.0),
        }],
    )
    .unwrap();

    let (sheet, digit_width) = sheet_of(&round_trip(&package));
    let column = sheet
        .columns
        .iter()
        .find(|c| c.first <= 2 && c.last >= 2)
        .expect("列の指定が無い");
    assert_eq!(column.first, 2);
    assert_eq!(column.last, 2);
    assert_eq!(width_to_px(column.width, digit_width), 180.0);
}

#[test]
fn changing_a_column_inside_an_existing_range() {
    let mut package = sample();
    // まず 2〜5 列目をまとめて広げ、その真ん中だけを変える
    apply_sheet_edits(
        &mut package,
        &[SheetEdit::Resize {
            sheet: SHEET.to_owned(),
            axis: Axis::Column,
            index: 3,
            size: Some(200.0),
        }],
    )
    .unwrap();

    let (sheet, digit_width) = sheet_of(&round_trip(&package));
    let target = sheet.columns.iter().find(|c| c.first == 3).unwrap();
    assert_eq!(width_to_px(target.width, digit_width), 200.0);
    // 隣の列の指定は残っている（もとの 5 列目は 200px）
    assert!(sheet.columns.iter().any(|c| c.first == 4 || c.last == 4));
}
