//! 書式の書き込み。値を壊さず、同じ書式は使い回すか。

use sier_ooxml::style_write::{
    BorderInput, BorderSideInput, CellStyleInput, StyleEdit, apply_style_edits,
};
use sier_ooxml::styles::Stylesheet;
use sier_ooxml::worksheet::Value;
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

fn cell(package: &Package, row: u32, col: u32) -> sier_ooxml::worksheet::Cell {
    let workbook = Workbook::read(package).unwrap();
    let sheet_ref = workbook.sheets.iter().find(|s| s.name == SHEET).unwrap();
    let sheet = Worksheet::read(package, sheet_ref, &workbook.shared_strings).unwrap();
    sheet
        .cells
        .iter()
        .find(|c| c.row == row && c.col == col)
        .unwrap_or_else(|| panic!("({row}, {col}) のセルが無い"))
        .clone()
}

fn styles_of(package: &Package) -> Stylesheet {
    Stylesheet::read(package, "xl/styles.xml").unwrap()
}

fn red_bold() -> CellStyleInput {
    CellStyleInput {
        font_name: Some("游ゴシック".into()),
        font_size: Some(11.0),
        bold: true,
        color: Some("#c00000".into()),
        fill: Some("#fff2cc".into()),
        ..Default::default()
    }
}

fn edit(row: u32, col: u32, style: CellStyleInput) -> StyleEdit {
    StyleEdit {
        sheet: SHEET.to_owned(),
        row,
        col,
        style,
    }
}

#[test]
fn changing_a_style_keeps_the_value() {
    let mut package = sample();
    let before = cell(&package, 3, 1);
    assert_eq!(before.value, Some(Value::Text("ログイン画面".into())));

    apply_style_edits(&mut package, &[edit(3, 1, red_bold())]).unwrap();
    let reopened = round_trip(&package);

    let after = cell(&reopened, 3, 1);
    assert_eq!(after.value, before.value, "値が変わってしまった");
    assert_ne!(after.style, before.style, "書式が変わっていない");

    let styles = styles_of(&reopened);
    let xf = &styles.cell_xfs[after.style as usize];
    let font = &styles.fonts[xf.font_id];
    assert!(font.bold);
    assert_eq!(font.name.as_deref(), Some("游ゴシック"));
    assert!(
        styles.fills[xf.fill_id].color.is_some(),
        "塗りが付いていない"
    );
}

#[test]
fn the_same_style_is_reused() {
    let mut package = sample();
    apply_style_edits(&mut package, &[edit(3, 1, red_bold())]).unwrap();
    let after_first = styles_of(&package).cell_xfs.len();

    // 別のセルに同じ書式を付けても、書式の一覧は増えない
    apply_style_edits(&mut package, &[edit(4, 1, red_bold())]).unwrap();
    assert_eq!(styles_of(&package).cell_xfs.len(), after_first);
    assert_eq!(cell(&package, 3, 1).style, cell(&package, 4, 1).style);
}

#[test]
fn borders_and_number_formats() {
    let mut package = sample();
    let style = CellStyleInput {
        border: BorderInput {
            top: Some(BorderSideInput {
                style: "medium".into(),
                color: "#2f5597".into(),
            }),
            bottom: Some(BorderSideInput {
                style: "double".into(),
                color: "#000000".into(),
            }),
            ..Default::default()
        },
        number_format: Some("#,##0.0".into()),
        h_align: Some("center".into()),
        wrap: true,
        ..Default::default()
    };
    apply_style_edits(&mut package, &[edit(5, 2, style)]).unwrap();

    let reopened = round_trip(&package);
    let styles = styles_of(&reopened);
    let xf = &styles.cell_xfs[cell(&reopened, 5, 2).style as usize];

    let border = &styles.borders[xf.border_id];
    assert_eq!(border.top.as_ref().unwrap().style, "medium");
    assert_eq!(border.bottom.as_ref().unwrap().style, "double");
    assert_eq!(
        styles.number_format(xf.num_fmt_id).as_deref(),
        Some("#,##0.0")
    );
    assert_eq!(xf.alignment.horizontal.as_deref(), Some("center"));
    assert!(xf.alignment.wrap);
}

#[test]
fn styling_an_empty_cell_creates_it() {
    let mut package = sample();
    apply_style_edits(&mut package, &[edit(30, 3, red_bold())]).unwrap();

    let reopened = round_trip(&package);
    let workbook = Workbook::read(&reopened).unwrap();
    let sheet_ref = workbook.sheets.iter().find(|s| s.name == SHEET).unwrap();
    let sheet = Worksheet::read(&reopened, sheet_ref, &workbook.shared_strings).unwrap();
    let created = sheet
        .cells
        .iter()
        .find(|c| c.row == 30 && c.col == 3)
        .expect("セルが作られていない");
    assert!(created.value.is_none());
    assert_ne!(created.style, 0);
}

#[test]
fn other_parts_are_untouched() {
    let original = sample();
    let mut package = sample();
    apply_style_edits(&mut package, &[edit(3, 1, red_bold())]).unwrap();

    for name in original.part_names() {
        if name.contains("styles.xml") || name.contains("worksheets/sheet1.xml") {
            continue;
        }
        assert_eq!(
            original.read_part(name).unwrap(),
            package.read_part(name).unwrap(),
            "{name} が変わっている"
        );
    }
}
