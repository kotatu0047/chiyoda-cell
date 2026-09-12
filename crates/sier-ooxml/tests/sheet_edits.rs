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

fn sheet_xml(package: &Package) -> String {
    String::from_utf8(package.read_part("xl/worksheets/sheet1.xml").unwrap()).unwrap()
}

fn hide(axis: Axis, index: u32, hidden: bool) -> SheetEdit {
    SheetEdit::Hide {
        sheet: SHEET.to_owned(),
        axis,
        index,
        hidden,
    }
}

#[test]
fn hiding_and_showing_a_row() {
    let mut package = sample();
    apply_sheet_edits(&mut package, &[hide(Axis::Row, 3, true)]).unwrap();

    // 読み込むと、高さ 0 の行として見える
    let (sheet, _) = sheet_of(&round_trip(&package));
    assert_eq!(
        sheet.row_heights.iter().find(|(r, _)| *r == 3).unwrap().1,
        0.0
    );
    // 値は消えていない
    assert!(sheet.cells.iter().any(|c| c.row == 3 && c.col == 0));

    apply_sheet_edits(&mut package, &[hide(Axis::Row, 3, false)]).unwrap();
    assert!(
        !sheet_xml(&package).contains(r#"hidden="1""#),
        "再表示できていない"
    );
}

#[test]
fn hiding_a_column_keeps_its_width() {
    let mut package = sample();
    apply_sheet_edits(
        &mut package,
        &[
            SheetEdit::Resize {
                sheet: SHEET.to_owned(),
                axis: Axis::Column,
                index: 2,
                size: Some(180.0),
            },
            hide(Axis::Column, 2, true),
        ],
    )
    .unwrap();

    let (sheet, digit_width) = sheet_of(&round_trip(&package));
    let column = sheet.columns.iter().find(|c| c.first == 2).unwrap();
    assert!(column.hidden, "非表示になっていない");
    assert_eq!(
        width_to_px(column.width, digit_width),
        180.0,
        "幅が消えている"
    );
}

/// 非表示のためだけに作った指定は、再表示すると消える。
#[test]
fn showing_a_column_again_removes_the_empty_entry() {
    let mut package = sample();
    // 幅の指定がまだ無い、ずっと右の列を使う
    apply_sheet_edits(&mut package, &[hide(Axis::Column, 30, true)]).unwrap();
    assert!(sheet_xml(&package).contains(r#"min="31""#));

    apply_sheet_edits(&mut package, &[hide(Axis::Column, 30, false)]).unwrap();
    let text = sheet_xml(&package);
    assert!(!text.contains(r#"min="31""#), "空の指定が残っている");
    assert!(
        !sheet_of(&round_trip(&package))
            .0
            .columns
            .iter()
            .any(|c| c.first <= 30 && c.last >= 30)
    );
}

#[test]
fn freezing_rows_and_columns() {
    let mut package = sample();
    apply_sheet_edits(
        &mut package,
        &[SheetEdit::Freeze {
            sheet: SHEET.to_owned(),
            rows: 2,
            columns: 1,
        }],
    )
    .unwrap();

    let text = sheet_xml(&round_trip(&package));
    assert!(
        text.contains(r#"<pane xSplit="1" ySplit="2" topLeftCell="B3" activePane="bottomRight" state="frozen"/>"#),
        "固定できていない: {text:.400}"
    );

    // 解除すると <pane> が消える
    apply_sheet_edits(
        &mut package,
        &[SheetEdit::Freeze {
            sheet: SHEET.to_owned(),
            rows: 0,
            columns: 0,
        }],
    )
    .unwrap();
    assert!(!sheet_xml(&package).contains("<pane"));
}

#[test]
fn freezing_only_rows() {
    let mut package = sample();
    apply_sheet_edits(
        &mut package,
        &[SheetEdit::Freeze {
            sheet: SHEET.to_owned(),
            rows: 1,
            columns: 0,
        }],
    )
    .unwrap();

    let text = sheet_xml(&round_trip(&package));
    assert!(text.contains(r#"ySplit="1""#) && !text.contains("xSplit"));
    assert!(text.contains(r#"activePane="bottomLeft""#));
}

#[test]
fn setting_a_tab_colour() {
    let mut package = sample();
    apply_sheet_edits(
        &mut package,
        &[SheetEdit::TabColor {
            sheet: SHEET.to_owned(),
            color: Some("#ff0000".into()),
        }],
    )
    .unwrap();

    let text = sheet_xml(&round_trip(&package));
    assert!(
        text.contains(r#"<tabColor rgb="FFFF0000"/>"#),
        "色が付いていない"
    );
    // sheetPr は worksheet の最初の子でなければならない
    let start = text.find("<sheetPr>").unwrap();
    assert!(start < text.find("<dimension").unwrap_or(usize::MAX));

    apply_sheet_edits(
        &mut package,
        &[SheetEdit::TabColor {
            sheet: SHEET.to_owned(),
            color: None,
        }],
    )
    .unwrap();
    assert!(!sheet_xml(&package).contains("tabColor"));
}

/// 変えたシート以外のパーツは、1 バイトも変わらない。
#[test]
fn other_parts_are_untouched() {
    let before = sample();
    let mut package = sample();
    apply_sheet_edits(
        &mut package,
        &[
            hide(Axis::Row, 2, true),
            SheetEdit::Freeze {
                sheet: SHEET.to_owned(),
                rows: 1,
                columns: 0,
            },
            SheetEdit::TabColor {
                sheet: SHEET.to_owned(),
                color: Some("#00b050".into()),
            },
        ],
    )
    .unwrap();

    for part in before.part_names() {
        if part == "xl/worksheets/sheet1.xml" {
            continue;
        }
        assert_eq!(
            before.read_part(part).unwrap(),
            package.read_part(part).unwrap(),
            "{part} が変わっている"
        );
    }
}
