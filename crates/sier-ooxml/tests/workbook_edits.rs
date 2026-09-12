//! シートの追加・削除・名前の変更・並べ替え。

use sier_ooxml::workbook_edit::{WorkbookEdit, apply_workbook_edits};
use sier_ooxml::{Package, Workbook, Worksheet};

fn sample(name: &str) -> Package {
    let path = format!("{}/../../samples/{name}.xlsx", env!("CARGO_MANIFEST_DIR"));
    Package::from_bytes(std::fs::read(path).unwrap()).unwrap()
}

fn round_trip(package: &Package) -> Package {
    Package::from_bytes(package.to_bytes().unwrap()).unwrap()
}

fn sheet_names(package: &Package) -> Vec<String> {
    Workbook::read(package)
        .unwrap()
        .sheets
        .iter()
        .map(|s| s.name.clone())
        .collect()
}

#[test]
fn adding_a_sheet() {
    let mut package = sample("diff-before");
    apply_workbook_edits(
        &mut package,
        &[WorkbookEdit::AddSheet {
            name: "新しいシート".into(),
            index: Some(1),
        }],
    )
    .unwrap();

    let reopened = round_trip(&package);
    assert_eq!(
        sheet_names(&reopened),
        vec!["画面一覧", "新しいシート", "旧仕様"]
    );

    // 追加したシートは、空のシートとして読める
    let workbook = Workbook::read(&reopened).unwrap();
    let added = workbook
        .sheets
        .iter()
        .find(|s| s.name == "新しいシート")
        .unwrap();
    let sheet = Worksheet::read(&reopened, added, &workbook.shared_strings).unwrap();
    assert!(sheet.cells.is_empty());
}

#[test]
fn adding_a_sheet_with_the_same_name_fails() {
    let mut package = sample("diff-before");
    let result = apply_workbook_edits(
        &mut package,
        &[WorkbookEdit::AddSheet {
            name: "画面一覧".into(),
            index: None,
        }],
    );
    assert!(result.is_err());
}

#[test]
fn removing_a_sheet() {
    let mut package = sample("diff-before");
    apply_workbook_edits(
        &mut package,
        &[WorkbookEdit::RemoveSheet {
            name: "旧仕様".into(),
        }],
    )
    .unwrap();

    let reopened = round_trip(&package);
    assert_eq!(sheet_names(&reopened), vec!["画面一覧"]);
    // 使われなくなったパーツも消える
    assert!(!reopened.contains("xl/worksheets/sheet2.xml"));
    let types = String::from_utf8(reopened.read_part("[Content_Types].xml").unwrap()).unwrap();
    assert!(!types.contains("sheet2.xml"));
}

#[test]
fn removing_the_last_sheet_fails() {
    let mut package = sample("styles-demo");
    let result = apply_workbook_edits(
        &mut package,
        &[WorkbookEdit::RemoveSheet {
            name: "改訂履歴".into(),
        }],
    );
    assert!(result.is_err());
}

#[test]
fn removing_a_sheet_with_shapes_also_removes_them() {
    let mut package = sample("shapes-demo");
    apply_workbook_edits(
        &mut package,
        &[
            WorkbookEdit::AddSheet {
                name: "残すシート".into(),
                index: None,
            },
            WorkbookEdit::RemoveSheet {
                name: "構成図".into(),
            },
        ],
    )
    .unwrap();

    let reopened = round_trip(&package);
    assert_eq!(sheet_names(&reopened), vec!["残すシート"]);
    assert!(!reopened.contains("xl/drawings/drawing1.xml"));
}

#[test]
fn renaming_a_sheet_updates_formulas() {
    use rust_xlsxwriter::{Formula, Workbook as XlsxWorkbook};

    let mut workbook = XlsxWorkbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("計算").unwrap();
    sheet.write_number(0, 0, 5).unwrap();
    let other = workbook.add_worksheet();
    other.set_name("集計").unwrap();
    other
        .write_formula(0, 0, Formula::new("=計算!A1*2").set_result("10"))
        .unwrap();
    let mut package = Package::from_bytes(workbook.save_to_buffer().unwrap()).unwrap();

    apply_workbook_edits(
        &mut package,
        &[WorkbookEdit::RenameSheet {
            from: "計算".into(),
            to: "計算 表".into(),
        }],
    )
    .unwrap();

    let reopened = round_trip(&package);
    assert_eq!(sheet_names(&reopened), vec!["計算 表", "集計"]);

    let book = Workbook::read(&reopened).unwrap();
    let total = book.sheets.iter().find(|s| s.name == "集計").unwrap();
    let sheet = Worksheet::read(&reopened, total, &book.shared_strings).unwrap();
    assert_eq!(
        sheet.cells[0].formula.as_deref(),
        Some("'計算 表'!A1*2"),
        "数式の中のシート名が変わっていない"
    );
}

#[test]
fn reordering_sheets() {
    let mut package = sample("diff-before");
    apply_workbook_edits(
        &mut package,
        &[WorkbookEdit::ReorderSheets {
            names: vec!["旧仕様".into(), "画面一覧".into()],
        }],
    )
    .unwrap();

    assert_eq!(
        sheet_names(&round_trip(&package)),
        vec!["旧仕様", "画面一覧"]
    );
}

#[test]
fn hiding_and_showing_a_sheet() {
    let mut package = sample("diff-before");
    apply_workbook_edits(
        &mut package,
        &[WorkbookEdit::SetSheetVisible {
            name: "旧仕様".into(),
            visible: false,
        }],
    )
    .unwrap();

    let reopened = round_trip(&package);
    let workbook = Workbook::read(&reopened).unwrap();
    assert!(
        workbook
            .sheets
            .iter()
            .find(|s| s.name == "旧仕様")
            .unwrap()
            .hidden
    );
    // 隠しても、中身はそのまま残っている
    assert!(reopened.contains("xl/worksheets/sheet2.xml"));

    apply_workbook_edits(
        &mut package,
        &[WorkbookEdit::SetSheetVisible {
            name: "旧仕様".into(),
            visible: true,
        }],
    )
    .unwrap();
    let workbook = Workbook::read(&round_trip(&package)).unwrap();
    assert!(
        !workbook
            .sheets
            .iter()
            .find(|s| s.name == "旧仕様")
            .unwrap()
            .hidden
    );
}

#[test]
fn hiding_the_last_visible_sheet_fails() {
    let mut package = sample("styles-demo");
    let result = apply_workbook_edits(
        &mut package,
        &[WorkbookEdit::SetSheetVisible {
            name: "改訂履歴".into(),
            visible: false,
        }],
    );
    assert!(result.is_err());
}
